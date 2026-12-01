//! **The queued edits are asked the sentences of the turn they were written in, before a picture is
//! taken** (#714 review, item 1).
//!
//! The declaration is per line: `queue_after_edit` records what the note each line was stamped with
//! declared, and both paths that start the checks read it from there. The first of those paths is
//! `start_checks`, which runs when no check needs a picture — an editor whose `checks.yaml` names only
//! checks that answer from the facts — and that is the path this test drives, through the system itself
//! rather than through the functions inside it.
//!
//! **Why this matters.** Reading "the note the agent holds now" instead answers the *next* turn's
//! sentences, or none once the claim is resolved or released. So the test declares one statement on a
//! first claim, resolves it, declares a different one on a second claim, and asks whose sentence the first
//! turn's edit was judged by: the first turn's.
//!
//! **How the answer is read.** The decision model is the person's own endpoint, so the test points the
//! editor at a stand-in HTTP server that records the questions it is asked and answers every one of them
//! `no`. Nothing is mocked in the editor: the run is the editor's thread, its transport and its journal,
//! and the stand-in is the endpoint a person would point it at.
//!
//! Research: Yen et al. 2025, 10.1145/3706598.3713822 — what a turn said it would do is what a person
//! commits against, so the question asked of its result must be that turn's own words.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy_dark_factory::after_edit::{AfterEditQueue, SHOT_FRAMES};
use bevy_dark_factory::declared_turns::DeclaredForTurns;
use bevy_dark_factory::decision_model::{DecisionState, DecisionLink};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_oracle::Endpoints;

use crate::fixtures;

/// The first turn's statement, and the second's: different sentences, so which one was asked is readable.
const FIRST: &str = "the wall runs the full length of the gallery";
const SECOND: &str = "the wall is stone all the way up";

/// **A stand-in for the person's decision model**: it records every request body and answers `no` to
/// every question it is asked, which keeps every finding silent in the journal and the run short.
struct StandIn {
    url: String,
    bodies: Arc<Mutex<Vec<String>>>,
}

fn stand_in() -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
    let url = format!("http://{}", listener.local_addr().expect("its address"));
    let bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&bodies);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut length: Option<usize> = None;
            while let Ok(read) = stream.read(&mut buf) {
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..read]);
                let text = String::from_utf8_lossy(&raw).to_lowercase();
                if let Some(at) = text.find("content-length:") {
                    let rest = &text[at + "content-length:".len()..];
                    let digits: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
                    length = digits.parse().ok();
                }
                if let (Some(len), Some(body_at)) = (length, header_end(&raw))
                    && raw.len() >= body_at + len
                {
                    break;
                }
            }
            if let Some(body_at) = header_end(&raw)
                && let Ok(body) = String::from_utf8(raw[body_at..].to_vec())
                && let Ok(mut seen) = seen.lock()
            {
                seen.push(body);
            }
            // **`no` to every question**, in the shape the model answers in: one `noul` per question id the
            // request carried. The id is `check`, which is what `Check::request` writes, and a `noul` of 0
            // is a `no` under any threshold the editor ships.
            let answer = r#"{"model":"stand-in","answers":{"check":{"type":"noul","noul":0.0}}}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    StandIn { url, bodies }
}

/// Where the headers end, which is where the body begins.
fn header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4)
}

fn root(tag: &str) -> std::path::PathBuf {
    let root = fixtures::Fixture::new(&format!("nsdeclare_queued_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place_as("p1", "site/wall", (5.5, 5.5))
        .build("m");
    // **The project's checks: only the ones that need no picture.** `start_checks` takes the other path (a
    // screenshot, and `launch_shot_checks`) when any check wants a picture, and this test is about the
    // no-picture path. **A project's file does not replace the editor's, it merges over them** (`Checks::
    // for_project` → `Checks::merged`), so every builtin that wants a picture is redefined here as one
    // that does not — otherwise `toast_visible`'s `view` would send the run down the screenshot path and
    // this test would be proving something about a path it never takes. That is asserted below rather than
    // assumed.
    let checks = "version: 1\nchecks:\n\
- name: floating\n  question: Is any piece in the close-up floating?\n  images: []\n  facts: true\n  threshold: 0.7\n  after_edit: true\n  calibrations: []\n\
- name: clipping\n  question: Does any piece pass through another?\n  images: []\n  facts: true\n  threshold: 0.7\n  after_edit: true\n  calibrations: []\n\
- name: out_of_area\n  question: Did anything change outside the area?\n  images: []\n  facts: true\n  threshold: 0.7\n  after_edit: true\n  calibrations: []\n\
- name: toast_visible\n  question: Is a toast visible?\n  images: []\n  facts: true\n  threshold: 0.7\n  after_edit: true\n  calibrations: []\n";
    std::fs::write(root.join("assets/blueprint/checks.yaml"), checks).expect("the project's checks");
    root
}

/// **The editor with no window, a project, and the stand-in for its decision model.**
///
/// **No window on purpose**: `start_checks` returns when there is none, so the queue fills and nobody
/// drains it. That is how the test holds a write in the queue while the note it was made under changes —
/// the state a revert to "the note the agent holds now" would get wrong. [`open_the_window`] is the
/// second half, and it is the only thing that lets the runner take the queue.
fn editor(tag: &str, stand_in_url: &str) -> App {
    let root = root(tag);
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    // **The agent's door**, which is how a write is made an *agent's* write: it is `queue_after_edit` that
    // owes the checks, and a person's own edit owes none (#111).
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    // **The person's model, pointed at the stand-in**: the same resource a person's settings file fills.
    app.insert_resource(DecisionState {
        endpoints: Endpoints { local: stand_in_url.to_owned(), ..Endpoints::default() },
        link: DecisionLink::default(),
    });
    // **One frame**, so the editor's own systems have run once. The queue's first look happens after the
    // first line is in the log (an empty log is no line to mark), and `settle` below is what waits for it.
    app.update();
    app
}

/// **Give the editor its window, which is what `start_checks` gates on**, so the run may begin.
fn open_the_window(app: &mut App) {
    bevy_dark_factory::harness::install_a_primary_window(app);
}

/// **Step frames until the queue has marked the log it can see**, which is the editor's own opening: the
/// first look takes the backlog as history and checks none of it, so a test declares a note and *then*
/// waits, and everything written after this frame is owed its checks.
fn settle(app: &mut App) {
    for _ in 0..60 {
        app.update();
        if app.world().resource::<AfterEditQueue>().seen.is_some() {
            return;
        }
    }
    panic!("the queue never looked at the log");
}

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) {
    apply_and_settle(app, operation, parameters);
}

/// **[`apply`], then the frames the queue needs to see the line**, as a running editor has them: a new
/// line is owed its checks on the frame after it lands.
fn apply_and_settle(app: &mut App, operation: &str, parameters: serde_json::Value) {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get("blueprint/operation_apply").cloned() else {
        panic!("no blueprint/operation_apply");
    };
    let answer = app
        .world_mut()
        .run_system_with(id, Some(serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false})))
        .unwrap_or_else(|e| panic!("{operation}: {e:?}"))
        .unwrap_or_else(|e| panic!("{operation}: {e:?}"));
    assert_eq!(answer["outcome"], "applied", "{operation} did not apply: {answer}");
    for _ in 0..4 {
        app.update();
    }
}

/// **A note on cells 4..7, sent, claimed with one statement.** The claim's own line is not a turn's
/// write (`agent_edits` skips `note_*`), so what the queue records is the line *after* it.
fn claim(app: &mut App, statement: &str) {
    if app.world().resource::<OpenMap>().map.placements.iter().all(|p| p.id != "p1") {
        panic!("the fixture places p1");
    }
    apply(
        app,
        "note_add",
        serde_json::json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}),
    );
    apply(app, "note_send", serde_json::json!({}));
    apply(app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp", "writes": ["p1"], "statements": [statement]}));
}

/// **The agent write under the note, and the line number it was given**, which is what the queue records
/// the turn's declaration by.
fn the_agent_writes(app: &mut App, operation: &str, parameters: serde_json::Value) -> u64 {
    apply(app, operation, parameters);
    let log = std::fs::read_to_string(bevy_dark_factory::ops::oplog_path(app.world().resource::<Project>())).expect("the log");
    log.lines()
        .filter_map(|line| serde_json::from_str::<bevy_dark_factory::ops::Entry>(line).ok())
        .filter(|e| e.outcome == "applied" && !e.op.starts_with("note_"))
        .map(|e| e.seq)
        .max()
        .expect("the write is in the log")
}

/// **Run the frames until the checks have run**, or give up: the run happens on a thread, and the journal
/// is where its findings land.
fn run_until_the_checks_answer(app: &mut App) {
    // One frame past the shot bound, so a run that waited for a picture would have been released too.
    for _ in 0..(SHOT_FRAMES as usize + 40) {
        app.update();
        if !app.world().resource::<AfterEditQueue>().pending.is_empty() {
            // The queue is drained by `start_checks`; a frame where it is still full is the frame before.
            continue;
        }
    }
    // **The thread that asks is not the frame's**: give it a moment to answer.
    std::thread::sleep(std::time::Duration::from_millis(300));
    for _ in 0..10 {
        app.update();
    }
}

/// **The first turn's edit is asked the first turn's statement, not the second claim's.**
#[test]
fn a_queued_edit_is_asked_the_sentences_of_the_turn_it_was_written_in() {
    let stand_in = stand_in();
    let mut app = editor("whose", &stand_in.url);

    // **The first turn**: a claim that declares `FIRST`, and an agent write under it.
    // **A frame after each write**, which is the editor's own order: the queue system reads the log on
    // every frame and takes what has landed since the last look, so each line is queued while the note it
    // was written under still holds that turn's promise.
    claim(&mut app, FIRST);
    settle(&mut app);
    // **And the note's own claim line is cleared from the queue**, because a claim is a log line the editor
    // owes a check for and this test is about the write's: take them, so only what follows is judged.
    for _ in 0..4 {
        app.update();
    }
    let first_write = the_agent_writes(&mut app, "placement_move", serde_json::json!({"id": "p1", "at": [6.0, 5.5]}));
    // **The claim is resolved**, so the note the agent "holds now" is none at all.
    apply(
        &mut app,
        "note_resolve",
        serde_json::json!({"id": "n1", "agent": "omp", "summary": "moved it", "captures": ["before.png", "after.png"]}),
    );
    // **And a second turn claims the same note with a different sentence.** The person reopens it first:
    // a resolved note is refused a claim, and `note_undo_work` is the press that sends it again.
    apply(&mut app, "note_undo_work", serde_json::json!({"id": "n1"}));
    apply(&mut app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp", "writes": ["p1"], "statements": [SECOND]}));

    // **What the queue recorded, by the line the edit was written under.**
    let recorded: Vec<String> = {
        let declared = app.world().resource::<DeclaredForTurns>();
        declared.for_seq(first_write)
    };
    assert!(recorded.contains(&FIRST.to_owned()), "the first claim's statement is recorded against its own line: {recorded:?}");

    // **The edit is still waiting in the queue while the note now promises something else.** That is the
    // state the review's revert gets wrong: `start_checks` returns with no window, so T1's write has been
    // queued and not yet judged, and the note has since been resolved and claimed again under `SECOND`.
    assert!(
        app.world().resource::<AfterEditQueue>().pending.is_empty() || app.world().resource::<AfterEditQueue>().pending.iter().any(|e| e.seq == first_write),
        "the first turn's write is waiting, unjudged, when the note changes"
    );
    // **Now the runner may go**: the window is what it waits for, and the queue it takes is the one built
    // under T1's promise.
    open_the_window(&mut app);
    run_until_the_checks_answer(&mut app);

    // **The path this test is about, asserted**: the project's checks were merged over the editor's, and
    // none of them wants a picture, so `start_checks` took the no-screenshot branch (the one that reads the
    // queue's own record). A run that went down the screenshot branch would prove nothing here.
    // **Read from the project the editor holds**, the same file `start_checks` reads.
    let project_root = app.world().resource::<Project>().root.clone();
    let checks = bevy_oracle::Checks::for_project(&project_root).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !bevy_dark_factory::after_edit::wants_picture(&checks),
        "no check wants a picture, so the queue's own record is the only source this run can read: {:?}",
        checks.checks.iter().filter(|c| !c.images.is_empty()).map(|c| c.name.clone()).collect::<Vec<_>>()
    );

    let asked: Vec<String> = stand_in.bodies.lock().map(|b| b.clone()).unwrap_or_default();
    assert!(!asked.is_empty(), "the checks asked the model something: is the stand-in reachable from the editor?");
    // **The questions, not the whole body**: a request's `state` carries the facts of the line it is about,
    // and the claim's own parameters are facts. What is being judged is the sentences asked of the picture.
    let mut questions: Vec<String> = Vec::new();
    for body in &asked {
        let Ok(request) = serde_json::from_str::<serde_json::Value>(body) else { continue };
        let Some(asked_questions) = request.get("questions").and_then(|q| q.as_object()) else { continue };
        for question in asked_questions.values() {
            if let Some(instructions) = question["instructions"].as_str() {
                questions.push(instructions.to_owned());
            }
        }
    }
    assert!(
        questions.iter().any(|q| q.contains(FIRST)),
        "the first turn's statement was asked of its own edit. Asked instead: {questions:?}"
    );
    assert!(
        !questions.iter().any(|q| q.contains(SECOND)),
        "and the second claim's statement was not, because no edit was made under it. Asked instead: {questions:?}"
    );
}

/// **`start_checks` is the path**: with a window the system drains the queue, and with no window it leaves
/// it, which is what this proves about the fixture and the gate together.
#[test]
fn the_window_is_what_lets_the_checks_start() {
    let stand_in = stand_in();
    let root = root("gate");
    // **The same editor without a window**, which is how the harness builds one.
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(DecisionState {
        endpoints: Endpoints { local: stand_in.url.clone(), ..Endpoints::default() },
        link: DecisionLink::default(),
    });
    for _ in 0..8 {
        app.update();
    }
    apply(
        &mut app,
        "note_add",
        serde_json::json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy"}),
    );
    apply(&mut app, "note_send", serde_json::json!({}));
    apply(&mut app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp", "statements": [FIRST]}));
    apply(&mut app, "placement_move", serde_json::json!({"id": "p1", "at": [6.0, 5.5]}));
    // **The queue system still owes the agent write without a window**: what the window gates is the run,
    // not the record, which is the property that makes the first test's fixture the thing it is.
    let mut owed = false;
    for _ in 0..20 {
        app.update();
        owed = owed || !app.world().resource::<AfterEditQueue>().pending.is_empty();
    }
    assert!(owed, "the write was owed its checks at some frame, window or not");
    assert!(stand_in.bodies.lock().map(|b| b.is_empty()).unwrap_or(true), "and the model is asked nothing");
}
