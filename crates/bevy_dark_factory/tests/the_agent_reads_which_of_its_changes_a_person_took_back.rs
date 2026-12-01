//! **An agent reads which of its own changes a person took back** (#738, UX-07, research I4).
//!
//! After a person's Cmd+Z the agent saw only a changed `undo_next`, and a later `blueprint_present`
//! still listed the undone id on its card, because the card's steps are each cited id's logged result.
//! An agent that resumes without knowing what was rewound builds on work that is gone: Zhuang et al.
//! (2026, 10.48550/arXiv.2608.14380) found that removing environment rewind caused the largest
//! degradation, because the changes a discarded suffix introduced stay in place unless the agent is
//! told; and Yoon & Myers (2014, 10.1109/VLHCC.2014.6883030) measured that 9.5% of backtracking is
//! selective, which is the undo an agent resuming after a turn has to see.
//!
//! Three things say it, all from one pure rule (`ops::standing`):
//!
//! - **`blueprint_state.standing.undone_by_person`** names the ids a person took back, among the ids the
//!   agent wrote in its open turn and the last turn it presented;
//! - **the card keeps an undone id in its step, marked `, taken back`** (#739 made the card's Steps the plan's
//!   level, so an operation sits under its step rather than standing as one), and the agent's answer says who
//!   took it back and through which route;
//! - **an id the agent itself undid is not the person's**, so the agent is not told its own undo was
//!   done to it.

use bevy::prelude::*;
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Entry, Source};
use serde_json::{Value, json};

use crate::fixtures;

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// An editor with the BRP door open, nothing else: these three facts are the map, the log and the door.
fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    updates(&mut app, 8);
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Result<Value, String> {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => return Err(format!("no method `{method}` is registered")),
    };
    let answer = app
        .world_mut()
        .run_system_with(id, Some(params))
        .map_err(|e| format!("{method}: {e:?}"))?
        .map_err(|e| format!("{method}: {e:?}"))?;
    updates(app, 4);
    Ok(answer)
}

/// One agent's `placement_add`, whose id the answers name.
fn add(app: &mut App, at: [f32; 2]) -> String {
    let answer = call(
        app,
        "blueprint/operation_apply",
        json!({"operation": "placement_add", "parameters": {"piece": "crate", "at": at}, "dry_run": false}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(answer["outcome"], "applied", "{answer}");
    answer["operation_id"].as_str().expect("an operation id").to_owned()
}

fn present(app: &mut App, ids: &[&str]) -> Value {
    call(app, "blueprint/present", json!({"title": "the yard", "summary": "Laid three crates.", "operation_ids": ids}))
        .unwrap_or_else(|e| panic!("{e}"))
}

/// The one log line whose change is in effect but whose chain a person has since taken back.
fn log(app: &App) -> Vec<Entry> {
    let path = ops::oplog_path(app.world().resource::<bevy_dark_factory::project::Project>());
    ops::read_entries(&path)
}

/// **A person's Cmd+Z on one of three agent operations**: `blueprint_state` reports that id as undone by a person, through Cmd+Z.
#[test]
fn a_person_undoing_one_agent_change_is_reported_by_the_state() {
    let root = fixtures::Fixture::new(&format!("standing_state_{}", std::process::id()))
        .descriptor("crate", "alpha")
        .build("m");
    let mut app = editor(&root);
    let first = add(&mut app, [2.0, 2.0]);
    let second = add(&mut app, [4.0, 4.0]);
    let third = add(&mut app, [6.0, 6.0]);
    // **The person's own Cmd+Z**, the real stack, not the agent's undo by id. Before the hand-back, because
    // presenting a turn makes it one Cmd+Z (`group_turn`, E-071), and the case this answers is the person
    // taking one change back rather than the whole turn.
    bevy_dark_factory::editor::undo_for_test(app.world_mut());
    updates(&mut app, 4);
    present(&mut app, &[&first, &second, &third]);
    let state = call(&mut app, "blueprint/state", json!({})).unwrap_or_else(|e| panic!("{e}"));
    let standing = &state["standing"];
    assert_eq!(
        standing["undone_by_person"],
        json!([third]),
        "the state names the change the person took back: {standing}"
    );
    assert!(
        standing["why"].as_str().is_some_and(|why| why.contains("Cmd+Z")),
        "the state says which route the person used: {standing}"
    );
    // **The person's press wrote an undo line, never the change itself**: the undo names the third's id in `undoes`.
    assert!(
        log(&app).iter().any(|e| e.undoes.as_deref() == Some(third.as_str()) && e.source == Source::Human),
        "the person's Cmd+Z is the undo line that names the third: {:?}",
        log(&app).iter().map(|e| (&e.operation_id, &e.source, &e.undoes)).collect::<Vec<_>>()
    );
}

/// **Presenting all three ids after the person's Cmd+Z** lists all three operations under the card's steps, the
/// third marked `, taken back`, and names it under Taken back too.
///
/// Since #739 the card's Steps are the plan's level, so an operation a person took back stays in its step and says
/// so on its own line — the shape #738 drew (an undone change left off the steps entirely) is gone — and the
/// answer's `steps` count is the standing changes, which is still two of three.
#[test]
fn the_card_leaves_out_what_a_person_took_back_and_says_so() {
    let root = fixtures::Fixture::new(&format!("standing_card_{}", std::process::id()))
        .descriptor("crate", "alpha")
        .build("m");
    let mut app = editor(&root);
    let first = add(&mut app, [2.0, 2.0]);
    let second = add(&mut app, [4.0, 4.0]);
    let third = add(&mut app, [6.0, 6.0]);
    bevy_dark_factory::editor::undo_for_test(app.world_mut());
    updates(&mut app, 4);
    let made = present(&mut app, &[&first, &second, &third]);
    assert_eq!(made["steps"], json!(2), "two of the three changes still stand: {made}");
    let taken = made["taken_back"].clone();
    assert!(
        taken.as_array().is_some_and(|list| list.iter().any(|t| t["id"] == json!(third) && t["by"] == json!("a person") && t["route"] == json!("Cmd+Z"))),
        "the answer names the third as taken back by a person through Cmd+Z: {made}"
    );
    let presented = app.world().resource::<bevy_dark_factory::present::Presenting>().0.clone().expect("a presentation");
    // **Every operation of the turn is a line under its step, and the one a person took back says so on its own
    // line** (#739): the card's Steps are the plan's level, so the operations are one level down, each in the log's
    // own sentence; the third keeps its place there carrying `, taken back`, and no change that still stands
    // carries the mark — the block a person checks must not say a change is there when it is gone, nor say it is
    // gone when it is there.
    let steps = presented.body.split("Taken back:").next().unwrap_or_default();
    let operations: Vec<&str> = steps
        .lines()
        .filter(|line| {
            line.starts_with(bevy_dark_factory::present::STEP_LINE_PREFIX)
                && line.contains("placed crate@")
        })
        .collect();
    assert_eq!(
        operations.len(),
        3,
        "all three operations are lines under a step: {}",
        presented.body
    );
    // The card's line is the log's own sentence, which names the placed piece and its cell rather than the operation
    // id, so the third's line is found by the sentence the log wrote for it, read past the line's mark and the
    // taken-back mark when it carries one.
    let third_sentence = log(&app)
        .into_iter()
        .find(|entry| entry.operation_id == third)
        .and_then(|entry| entry.result)
        .unwrap_or_else(|| panic!("the log holds a result sentence for `{third}`"));
    let sentence_of = |line: &str| {
        let under_mark = line
            .strip_prefix(bevy_dark_factory::present::STEP_LINE_PREFIX)
            .unwrap_or_default();
        under_mark
            .strip_suffix(", taken back")
            .unwrap_or(under_mark)
            .to_owned()
    };
    let third_line = operations
        .iter()
        .copied()
        .find(|line| sentence_of(line) == third_sentence)
        .unwrap_or_else(|| {
            panic!(
                "the third placement is a line under its step: {}",
                presented.body
            )
        });
    assert!(
        third_line.ends_with(", taken back"),
        "the change a person took back says so on its own line: {third_line}"
    );
    for line in operations
        .iter()
        .copied()
        .filter(|line| *line != third_line)
    {
        assert!(
            !line.contains("taken back"),
            "a change that still stands carries no taken-back mark: {line}"
        );
    }
    let taken = presented.body.split("Taken back:").nth(1).unwrap_or_default();
    assert!(taken.contains(&third), "the card names the undone id as taken back: {}", presented.body);
    assert!(taken.contains("taken back by a person, Cmd+Z"), "the card says who took it back, and how: {}", presented.body);
}

/// **An id the agent undid itself is not reported as the person's**: the agent is not told its own undo was done to it.
#[test]
fn an_agents_own_undo_is_not_the_persons() {
    let root = fixtures::Fixture::new(&format!("standing_agent_{}", std::process::id()))
        .descriptor("crate", "alpha")
        .build("m");
    let mut app = editor(&root);
    let first = add(&mut app, [2.0, 2.0]);
    let second = add(&mut app, [4.0, 4.0]);
    call(&mut app, "blueprint/operation_undo", json!({"operation_id": second, "dry_run": false})).unwrap_or_else(|e| panic!("{e}"));
    let made = present(&mut app, &[&first, &second]);
    let state = call(&mut app, "blueprint/state", json!({})).unwrap_or_else(|e| panic!("{e}"));
    let standing = &state["standing"];
    assert_eq!(standing["undone_by_person"], json!([]), "the agent's own undo is not a person's: {standing}");
    let taken = made["taken_back"].clone();
    assert!(
        taken.as_array().is_some_and(|list| list.iter().any(|t| t["id"] == json!(second) && t["by"] == json!("an agent"))),
        "the answer says the agent itself took it back: {made}"
    );
}

/// **One pure function, tested without an editor**: a list of log lines and the ids to judge.
#[test]
fn standing_reads_a_log_and_says_who_took_each_change_back() {
    let line = |seq: u64, id: &str, source: Source, undoes: Option<&str>, undo_route: Option<&str>| Entry {
        version: ops::OPLOG_VERSION,
        seq,
        operation_id: id.to_owned(),
        at: "2026-12-01T00:00:00Z".to_owned(),
        source,
        session: "s".to_owned(),
        op: "placement_add".to_owned(),
        params: json!({}),
        outcome: "applied".to_owned(),
        refusal: None,
        result: Some(format!("placed {id}")),
        rng_seed: None,
        rules_hash: None,
        undoes: undoes.map(str::to_owned),
        inverse: None,
        after: None,
        undo_route: undo_route.map(str::to_owned),
        note: None,
    };
    let lines = vec![
        line(1, "a", Source::Agent, None, None),
        line(2, "b", Source::Agent, None, None),
        line(3, "c", Source::Agent, None, None),
        line(4, "u1", Source::Human, Some("b"), Some("Cmd+Z")),
        line(5, "u2", Source::Agent, Some("a"), Some("an agent's undo by id")),
    ];
    let standing = ops::standing(&lines, &["a", "b", "u1", "u2", "missing"]);
    assert_eq!(standing[0].id, "a");
    assert!(!standing[0].stands);
    assert_eq!(standing[0].by, Some(Source::Agent), "the agent took its own change back");
    assert_eq!(standing[0].route.as_deref(), Some("an agent's undo by id"));
    assert_eq!(standing[1].id, "b");
    assert!(!standing[1].stands);
    assert_eq!(standing[1].by, Some(Source::Human), "a person took this one back");
    assert_eq!(standing[1].route.as_deref(), Some("Cmd+Z"));
    // **An undo line belongs to the chain it flipped** (`chains_of`), so it does not stand on its own.
    assert_eq!(standing[2].id, "u1");
    assert!(!standing[2].stands);
    assert_eq!(standing[2].by, Some(Source::Human));
    assert_eq!(standing[3].by, Some(Source::Agent));
    assert_eq!(standing[3].route.as_deref(), Some("an agent's undo by id"));
    assert_eq!(standing[4].id, "missing");
    assert!(!standing[4].stands, "an id no line in the log holds is not a change that stands");
    assert_eq!(standing[4].by, None, "and nobody is credited with taking it back");
    // **A change nobody took back stands, and names nobody.**
    let stands = ops::standing(&lines, &["c"]);
    assert!(stands[0].stands);
    assert_eq!(stands[0].by, None);
    assert_eq!(stands[0].route, None);
}
