//! **A note's declared write set, kept at the claim and judged against what the turn touched** (#714,
//! NS-19).
//!
//! Research: feedforward of the action a person is about to take raised commits by 32.4% in Code
//! Shaping (Yen et al. 2025, 10.1145/3706598.3713822: *"After viewing the interpretation, participants
//! pressed the 'Commit' button 32.4% more frequently in the third stage compared to that in the
//! second."*), and DirectGPT (Masson et al. 2023, 10.1145/3613904.3642462: *"if the user selects five
//! elements and applies a prompt to them all at once, then this whole interaction is considered as one
//! revertible operation"*) is why the comparison is per turn: one turn is one unit, and what it touched
//! outside what it said it would touch is the thing a person needs to hear about.
//!
//! **The declaration is the agent's, made once; the measurement is the editor's.** `note_claim` takes an
//! optional `writes` (the placements it expects to touch) and up to [`DECLARATIONS_MAX`] declarative
//! `statements` (what the finished result will hold). Nothing refuses a write for going undeclared — the
//! fence already refuses ground the person never gave; this is the second, quieter account, kept so the
//! person can see the difference between *said* and *done*.
//!
//! What this proves:
//!
//! 1. `note_claim` with `writes: [p1]` and one statement, then the agent writing `p1` and `p2` (both
//!    inside the note's reach), leaves the note's record naming **`p2` undeclared**: the declared set
//!    holds `p1`, the measured set holds `p1` and `p2`, and the difference is `p2` alone.
//! 2. The turn record holds **one question for the statement**, worded declaratively, `source:
//!    "declared"`.
//! 3. A claim that declares nothing declares nothing, and nothing is undeclared.
//! 4. The after-edit runner asks the statement as one more question of the turn, and a finding about it
//!    is a finding like any other.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy_oracle::{Answer, Checks, Error, Request, Response, Transport};
use bevy_dark_factory::after_edit::{AgentEdit, run_due_with};
use bevy_dark_factory::harness;
use bevy_dark_factory::turn_ledger::{LabelsDir, ShotImage, TurnLedger};
use bevy_dark_factory::turn_store::{self, LEDGER_FILE};
use serde_json::{Value, json};

use crate::fixtures;

/// **How many declarative statements one claim may carry.** Two statements are a shape and a material;
/// three is the whole of a small change, and the research's "the parts of the action" is a short list.
const DECLARATIONS_MAX: usize = 3;

/// One frame of the test clock, seconds.
const FRAME: f32 = 1.0 / 60.0;

/// The most frames a turn is given to reach its record.
const FRAMES_AT_MOST: usize = 900;

fn editor(tag: &str) -> (App, std::path::PathBuf) {
    let root = fixtures::Fixture::new(&format!("nsdeclare_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place_as("p1", "site/wall", (5.5, 5.5))
        .build("m");
    let labels = std::env::temp_dir().join(format!("nsdeclare_labels_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&labels);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(LabelsDir(labels.clone()));
    for _ in 0..8 {
        app.update();
    }
    (app, labels)
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered");
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(app, "blueprint/operation_apply", json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// Play the renderer: a picture for every ticket the ledger waits on.
fn render_what_is_asked(app: &mut App) {
    let tickets = app.world().resource::<TurnLedger>().pending_shots();
    for ticket in tickets {
        let shade = (ticket * 53 % 251) as u8;
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| (i as u8).wrapping_mul(3).wrapping_add(shade)).collect();
        let _ = app.world_mut().resource_mut::<TurnLedger>().deliver_shot(ticket, Ok(ShotImage { width: 4, height: 4, rgba }));
    }
}

fn until_written(app: &mut App) {
    for _ in 0..FRAMES_AT_MOST {
        app.update();
        render_what_is_asked(app);
        if !app.world().resource::<TurnLedger>().written().is_empty() {
            return;
        }
    }
    panic!("no turn was written in {FRAMES_AT_MOST} frames");
}

/// The note as the file writes it: the record the card and a person read.
fn record_of(app: &App, id: &str) -> blueprint_model::notes::Note {
    let path = blueprint_model::notes::path_for_map(&app.world().resource::<bevy_dark_factory::project::OpenMap>().map_path);
    let notes = blueprint_model::notes::Notes::load(&path).unwrap_or_else(|e| panic!("{e}"));
    notes.get(id).cloned().unwrap_or_else(|| panic!("note {id} stands"))
}

/// **The person's note over cells 4..7, and the agent's claim declaring `p1` and one statement.**
fn a_claimed_note(app: &mut App) -> String {
    let note = json!({
        "anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}],
        "text": "tidy the wall",
    });
    assert_eq!(apply(app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    let claimed = apply(
        app,
        "note_claim",
        json!({
            "id": "n1",
            "agent": "omp",
            "writes": ["p1"],
            "statements": ["the wall runs the full length of the gallery"],
        }),
    );
    assert_eq!(claimed.get("outcome"), Some(&json!("applied")), "a claim declaring its write set applies: {claimed}");
    "n1".to_owned()
}

/// **1 and 2: what it said it would touch, against what it touched, and the statement as a question.**
#[test]
fn a_claim_declares_its_writes_and_the_resolve_says_what_was_undeclared() {
    let (mut app, labels) = editor("undeclared");
    let id = a_claimed_note(&mut app);

    // **The declaration is on the note before the first write**, which is what the card draws.
    let before = record_of(&app, &id).declaration().expect("the claim declared its write set");
    assert_eq!(before.writes, vec!["p1".to_owned()], "the claim's own words: {before:?}");
    assert_eq!(before.statements, vec!["the wall runs the full length of the gallery".to_owned()]);
    assert!(before.touched.is_empty(), "nothing is measured before the work: {before:?}");

    // **The agent writes two pieces**: `p1`, which it said it would touch, and `p2`, which it did not.
    let first = apply(&mut app, "placement_move", json!({"id": "p1", "at": [6.0, 5.5]}));
    assert_eq!(first.get("outcome"), Some(&json!("applied")), "the declared piece moves: {first}");
    let second = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [5.5, 6.5]}));
    assert_eq!(second.get("outcome"), Some(&json!("applied")), "a second piece is placed inside the reach: {second}");
    let p2 = app
        .world()
        .resource::<bevy_dark_factory::project::OpenMap>()
        .map
        .placements
        .iter()
        .map(|p| p.id.clone())
        .find(|p| p != "p1")
        .expect("the agent's own piece is on the map");

    let resolved = apply(
        &mut app,
        "note_resolve",
        json!({"id": id, "agent": "omp", "summary": "tidied the wall", "captures": ["before.png", "after.png"]}),
    );
    assert_eq!(resolved.get("outcome"), Some(&json!("applied")), "the note resolves: {resolved}");

    // **The record names the undeclared piece and nothing else.**
    let after = record_of(&app, &id).declaration().expect("the note keeps its declaration");
    assert_eq!(after.writes, vec!["p1".to_owned()], "the declared set is the claim's own");
    let mut touched = after.touched.clone();
    touched.sort();
    let mut want = vec!["p1".to_owned(), p2.clone()];
    want.sort();
    assert_eq!(touched, want, "the measured set is what the turn wrote under the note");
    assert_eq!(after.undeclared, vec![p2.clone()], "the piece it did not say it would touch is the undeclared one");

    // **The turn record holds one question for the statement**, declarative, in the statement's words.
    until_written(&mut app);
    let read = turn_store::read_file(&labels.join(LEDGER_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let turn = read.turns().next().expect("a turn was written");
    let asked: Vec<&bevy_dark_factory::turn_questions::TurnQuestion> =
        turn.questions.items.iter().filter(|q| q.source == "declared").collect();
    assert_eq!(asked.len(), 1, "one question for the one statement: {:?}", turn.questions.items);
    let said = asked[0].question["instructions"].as_str().unwrap_or_default();
    assert!(!said.ends_with('?'), "the statement is asked declaratively: {said}");
    assert!(said.contains("the wall runs the full length of the gallery"), "the statement's own words: {said}");
}

/// **3: a claim that declares nothing declares nothing.**
#[test]
fn a_claim_without_a_write_set_declares_nothing() {
    let (mut app, _labels) = editor("silent");
    assert_eq!(
        apply(
            &mut app,
            "note_add",
            json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy"}),
        )
        .get("outcome"),
        Some(&json!("applied"))
    );
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "placement_move", json!({"id": "p1", "at": [6.0, 5.5]})).get("outcome"), Some(&json!("applied")));
    assert_eq!(
        apply(
            &mut app,
            "note_resolve",
            json!({"id": "n1", "agent": "omp", "summary": "tidied", "captures": ["before.png", "after.png"]}),
        )
        .get("outcome"),
        Some(&json!("applied"))
    );
    let declared = record_of(&app, "n1").declaration().unwrap_or_default();
    assert!(declared.writes.is_empty(), "nothing was declared: {declared:?}");
    assert!(declared.undeclared.is_empty(), "so nothing can be undeclared: {declared:?}");
    assert!(declared.statements.is_empty());
}

/// **4: the after-edit runner asks the statement, and a finding about it is a finding like any other.**
#[test]
fn a_declared_statement_is_asked_by_the_after_edit_runner() {
    /// A stand-in model: it says yes to the declared statement and no to everything else.
    struct Scene;
    impl Transport for Scene {
        fn endpoint(&self) -> String {
            "scene".into()
        }
        fn send(&self, r: &Request) -> Result<Response, Error> {
            let answers = r
                .questions
                .iter()
                .map(|(id, q)| {
                    let yes = serde_json::to_string(q).is_ok_and(|text| text.contains("full length of the gallery"));
                    (id.clone(), Answer::Noul { noul: if yes { 0.94 } else { 0.02 } })
                })
                .collect();
            Ok(Response { model: None, answers, usage: None })
        }
    }
    let edit = AgentEdit {
        seq: 7,
        op: "placement_move".into(),
        operation_id: "op-7".into(),
        params: json!({"id": "p1", "at": [6.0, 5.5]}),
        result: "moved site/wall".into(),
    };
    let capture = |_: &AgentEdit| -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        out.insert("after".to_string(), "data:after".to_string());
        out
    };
    let statements = vec!["the wall runs the full length of the gallery".to_owned()];
    let reports = run_due_with(&[edit], &Checks::builtin(), &Scene, &capture, &statements);
    assert_eq!(reports.len(), 1);
    let found: Vec<&str> = reports[0].findings.iter().filter(|f| f.found).map(|f| f.check.as_str()).collect();
    assert_eq!(found, vec!["declared-1"], "the statement is judged as its own question: {:?}", reports[0].findings);
    assert!(
        reports[0].journal_lines().iter().any(|l| l.contains("declared-1") && l.contains("0.94")),
        "the finding reaches the journal like any other: {:?}",
        reports[0].journal_lines()
    );
    let _ = DECLARATIONS_MAX;
}
