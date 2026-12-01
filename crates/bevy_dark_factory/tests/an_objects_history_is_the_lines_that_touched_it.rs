//! **An object's own history is the lines that touched it** (#712, NS-22).
//!
//! `blueprint_read_oplog` was a flat list: each line named the operation and its parameters, and
//! nothing said **which thing** it changed. A person asking "who moved this wall, and why" had to page
//! a log that is one line per operation and read the parameters of each. One read of a 50,000-line log
//! is a 431 ms frame (`oplog_view.rs`), and there was no way to ask for a slice of it.
//!
//! So the log gains a **footprint index**: one in-memory reading of the file, keyed by the placements,
//! cells, carve boxes and files each line touched, invalidated by the file's size and modification
//! time. `blueprint_read_oplog {object: …}` answers the lines whose footprint touches that object, each
//! with its source, the note it was written under (#703) and that note's text; a question about
//! something no line touched is empty, which is an answer and not a refusal.
//!
//! The test is the person-and-agent route headless: a note on `A` whose work touches `A` and `B`, a
//! question about a third piece `C`, the history of `A` read through the agent's door, and the person's
//! later nudge of `A` appearing in it tagged as the person's.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: "Current tools only support branching of an entire
//!   project file, but CAD users expressed the need to branch just a subset of the project, like a
//!   single part file or subassembly" — a thing's own history is the subset a person works on, and a
//!   whole-project log is the file they said they did not want.
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — an edit that cannot be found afterwards is lost, so each one is filed where the thing
//!   it changed can be asked for it.

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    // **Three pieces on one gallery's ground**: `A` and `B` inside the note's cells and `C` well
    // outside them, so the fence lets the note's work touch `A` and `B` and this test's question about
    // `C` has an honest empty answer.
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
        .place("site/wall", (5.5, 5.5))
        .place("site/wall", (20.5, 20.5))
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered");
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(app, "blueprint/operation_apply", json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// **The id of the piece standing at `at`**, so a call names what it moves rather than an index.
fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world()
        .resource::<bevy_dark_factory::project::OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.at == at)
        .unwrap_or_else(|| panic!("no placement at {at:?}"))
        .id
        .clone()
}

/// **`blueprint_read_oplog {object}`, through the editor's door**, as the agent's door does.
fn history(app: &mut App, object: &str) -> Vec<Value> {
    let answer = call(app, "blueprint/oplog_read", json!({"object": object}));
    answer["entries"].as_array().unwrap_or_else(|| panic!("the answer has an entries list: {answer}")).clone()
}

#[test]
fn an_objects_history_is_the_lines_that_touched_it() {
    let mut app = editor("an_objects_history");
    let (a, b, c) = (id_at(&app, (2.5, 2.5)), id_at(&app, (5.5, 5.5)), id_at(&app, (20.5, 20.5)));

    // **A note on `A` whose work touches `A` and `B`.** `A` is the Change anchor and the note's ground
    // covers both walls, so the two moves are the note's work and neither names the other.
    let note = json!({
        "anchors": [
            {"subject": {"placement": a}, "role": "change"},
            {"subject": {"region": {"rect": [1.0, 1.0, 7.0, 7.0]}}, "role": "change"},
        ],
        "text": "move both walls off the gallery floor",
    });
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
    let moved_a = apply(&mut app, "placement_move", json!({"id": a, "by": [0.5, 0.0]}));
    assert_eq!(moved_a["outcome"], "applied", "{moved_a}");
    let moved_b = apply(&mut app, "placement_move", json!({"id": b, "by": [0.0, 0.5]}));
    assert_eq!(moved_b["outcome"], "applied", "{moved_b}");

    // **A question about a piece no line touched is empty**, and that is an answer.
    let about_c = history(&mut app, &c);
    assert!(about_c.is_empty(), "no line touched C, so its history is empty: {about_c:?}");

    // **The history of `A` is exactly the lines that touched it**, each naming its source and the note.
    let about_a = history(&mut app, &a);
    let ops: Vec<&str> = about_a.iter().filter_map(|e| e["op"].as_str()).collect();
    assert_eq!(ops, vec!["note_add", "placement_move"], "A's history is the note that named it and the move that touched it: {about_a:?}");
    // **The note that named `A` and the agent's move of it are both the agent's**, and the move says
    // which note it was written under and what that note asked for. The note's own line carries no
    // note: a note is not written under one.
    for line in &about_a {
        assert_eq!(line["source"], "agent", "every line of the note's work is the agent's: {line}");
    }
    let a_move = about_a.iter().find(|e| e["op"] == "placement_move").unwrap_or_else(|| panic!("A's move is in its history: {about_a:?}"));
    assert_eq!(a_move["note"], "n1", "the move names the note it was written under: {a_move}");
    assert_eq!(a_move["note_text"], "move both walls off the gallery floor", "and the note's text: {a_move}");

    // **`B` carries its own move and not `A`'s**: two walls, two histories. The note named `A` and a
    // rectangle of ground, not `B`, so `B`'s history is the one line that moved it — the note's own
    // line is `A`'s, which is the distinction a flat list could not draw.
    let about_b = history(&mut app, &b);
    let b_ops: Vec<&str> = about_b.iter().filter_map(|e| e["op"].as_str()).collect();
    assert_eq!(b_ops, vec!["placement_move"], "B's history is its own move: {about_b:?}");
    let b_moves: Vec<&str> = about_b.iter().filter(|e| e["op"] == "placement_move").filter_map(|e| e["operation_id"].as_str()).collect();
    assert_eq!(b_moves, vec![moved_b["operation_id"].as_str().unwrap_or_default()], "B's move, not A's: {b_moves:?}");
    let a_moves: Vec<&str> = about_a.iter().filter(|e| e["op"] == "placement_move").filter_map(|e| e["operation_id"].as_str()).collect();
    assert_eq!(a_moves, vec![moved_a["operation_id"].as_str().unwrap_or_default()], "A's move, not B's: {a_moves:?}");

    // **The person nudges `A` later**, and their line is in A's history tagged as the person's. The
    // person's own edits go through the same dispatcher from the editor's side, which is the only
    // difference between their line and the agent's: the source is the editor's, not a call's claim.
    let nudged = {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut person = Ctx {
            project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
            open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
            session: "person".to_owned(),
            source: Source::Human,
            ..Ctx::default()
        };
        match ops::dispatch(&mut person, "placement_move", &json!({"id": a, "by": [0.0, 0.5]})) {
            Ok(Applied::Done { outcome, .. }) => outcome.summary,
            Ok(Applied::Refused(e)) | Err(e) => panic!("the person's nudge: {}", e.0),
        }
    };
    assert!(nudged.contains("site/wall@0"), "{nudged}");
    let after = history(&mut app, &a);
    assert_eq!(after.len(), about_a.len() + 1, "the person's nudge joined A's history: {after:?}");
    let last = after.last().unwrap_or_else(|| panic!("a history has a newest line"));
    assert_eq!(last["source"], "human", "the person's own nudge is theirs: {last}");
    assert_eq!(last["op"], "placement_move", "{last}");
    assert!(last.get("note").is_none_or(Value::is_null), "a person holds no note, so their line carries none: {last}");
}

/// **A line that touched two objects is in each one's history once, and an undone line's order says
/// which way round it stands** (#712's review, item 7).
///
/// **One line, two histories.** `placement_move` carries pieces riding on the one that was dragged, so
/// one line names two ids; both pieces' histories hold that one line, once each — not twice, and not
/// only the dragged one.
///
/// **What an undone line is.** The issue does not say whether an undone line is left out or shown with
/// its undo, so this picks the one the editor's undo stack already keeps (E-076): **both lines are
/// shown, in the order they were written** — the change, then the undo that took it back — because a
/// history that hid the undo would say a piece is where the change put it when it is not, and the pair
/// is what lets a person read what happened. That is this test's decision, and the code says it.
#[test]
fn a_line_that_touched_two_objects_is_in_both_histories_and_an_undo_keeps_its_order() {
    // **A desk and a lamp riding on it**, so one `placement_move` of the desk carries both.
    // **The host is the first placement, `bed@0`**, so the lamp rides on the id the fixture minted.
    let root = fixtures::Fixture::new("a_line_touching_two")
        .descriptor("bed", "alpha")
        .descriptor("lamp_tall", "alpha")
        .place("bed", (20.5, 20.5))
        .place_on("lamp_tall", "bed@0", (0.5, 0.0))
        .side(32.0)
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    let (a, b) = {
        let open = app.world().resource::<bevy_dark_factory::project::OpenMap>();
        let mut ids: Vec<String> = open.map.placements.iter().map(|p| p.id.clone()).collect();
        ids.sort();
        let host = open.map.placements.iter().find(|p| p.descriptor.ends_with("bed")).map(|p| p.id.clone()).unwrap_or_else(|| ids[0].clone());
        let rider = open.map.placements.iter().find(|p| p.id != host).map(|p| p.id.clone()).unwrap_or_else(|| ids[1].clone());
        (host, rider)
    };

    // **One move of the host**, which names both pieces in its own record.
    {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut agent = Ctx {
            project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
            open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
            session: "agent".to_owned(),
            source: Source::Human,
            ..Ctx::default()
        };
        match ops::dispatch(&mut agent, "placement_move", &json!({"id": a, "by": [0.5, 0.0]})) {
            Ok(Applied::Done { .. }) => {}
            other => panic!("the move: {other:?}"),
        }
        app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map = agent.open.expect("the map").map;
    }
    let moved = app.world().resource::<bevy_dark_factory::project::OpenMap>().map.placements.iter().find(|p| p.id == b).map(|p| p.at);
    assert!(moved.is_some(), "the rider is on the map");

    // **The one move is in both histories, once each.**
    let on_a: Vec<Value> = history(&mut app, &a);
    let on_b: Vec<Value> = history(&mut app, &b);
    let a_moves: Vec<&str> = on_a.iter().filter(|e| e["op"] == "placement_move").filter_map(|e| e["operation_id"].as_str()).collect();
    let b_moves: Vec<&str> = on_b.iter().filter(|e| e["op"] == "placement_move").filter_map(|e| e["operation_id"].as_str()).collect();
    assert_eq!(a_moves.len(), 1, "the host's history holds the move once: {on_a:?}");
    assert_eq!(b_moves, a_moves, "and the rider's history holds the same one line: {on_b:?}");

    // **An undo of it**, written by the person, and both histories show the pair in order: the change,
    // then the undo that took it back.
    {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut person = Ctx {
            project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
            open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
            session: "person".to_owned(),
            source: Source::Human,
            ..Ctx::default()
        };
        let line = a_moves[0].to_owned();
        match ops::undo(&mut person, Some(&line)) {
            Ok((_, Applied::Done { .. })) => {}
            other => panic!("the undo: {other:?}"),
        }
        app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map = person.open.expect("the map").map;
    }
    let after: Vec<Value> = history(&mut app, &a);
    let last_two: Vec<(&str, &str)> = after
        .iter()
        .filter(|e| e["op"] == "placement_move")
        .filter_map(|e| Some((e["operation_id"].as_str()?, e["undoes"].as_str().unwrap_or(""))))
        .collect();
    assert_eq!(last_two.len(), 2, "the change and its undo are both in the history: {after:?}");
    assert!(last_two[0].1.is_empty(), "the change comes first, and undoes nothing");
    assert_eq!(last_two[1].1, a_moves[0], "the undo comes after it, and names the line it took back");
}
