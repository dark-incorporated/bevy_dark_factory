//! **Selecting a thing shows who changed it, why, and how to take one change back** (#716, NS-23).
//!
//! A person who selects a wall could not see its past. #712 gave an agent `blueprint_read_oplog
//! {object}` — the lines whose footprint touched that thing — but the Inspector a person looks at
//! showed only the selection's pose. So a change nobody could find afterwards was, to the person, a
//! change lost.
//!
//! The Inspector now carries a **strip of at most seven rows** under POSE: for each of the newest lines
//! that touched the selected piece, the actor, a one-line result, the note that caused it, **Look**
//! (which frames what that line touched) and **Undo**, which takes that one row back through the log.
//!
//! This test is headless: it drives the scenario of #712's own test — a note on `A` whose work moves `A`
//! and `B` — selects `A`, and checks that the strip's rows are the newest seven of
//! `blueprint_read_oplog {object: A}`. It then presses Undo on the agent's row and asserts that `A` is
//! back where it was while `B` keeps the note's change: one row is one change, not the whole note.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: "Current tools only support branching of an entire
//!   project file, but CAD users expressed the need to branch just a subset of the project, like a
//!   single part file or subassembly" — a person acts on one thing, and its own past is the subset.
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — a selectable thing that cannot show its edits has lost them.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::editor::lock_on_placement;
use bevy_dark_factory::inspector_view::{HISTORY_STRIP_ROWS, HistoryStripRow, InspectorHistoryLook, InspectorHistoryUndo};
use bevy_dark_factory::project::OpenMap;
use serde_json::{Value, json};

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;
const SETTLE: usize = 90;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
        .place("site/wall", (5.5, 5.5))
        .side(32.0)
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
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

fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.at == at)
        .unwrap_or_else(|| panic!("no placement at {at:?}"))
        .id
        .clone()
}

fn at_of(app: &App, id: &str) -> (f32, f32) {
    app.world().resource::<OpenMap>().map.placements.iter().find(|p| p.id == id).unwrap_or_else(|| panic!("no {id}")).at
}

/// **`blueprint_read_oplog {object}`**, through the editor's door, so the strip is compared with the
/// same query an agent reads rather than with a copy of its reasoning.
fn history(app: &mut App, object: &str) -> Vec<Value> {
    let answer = call(app, "blueprint/oplog_read", json!({"object": object}));
    answer["entries"].as_array().unwrap_or_else(|| panic!("an entries list: {answer}")).clone()
}

fn select(app: &mut App, id: &str) {
    assert!(lock_on_placement(app.world_mut(), id), "the piece is on the map");
    for _ in 0..SETTLE {
        app.update();
    }
}

/// **The rows the strip drew**, top to bottom, read from the nodes themselves: the one reader of what a
/// person sees, so a strip that spawned the buttons and not the words fails the test above.
///
/// **The order is the block's own child order**: a row's place is where its own top-level entry under
/// `PoseBlock` stands, so the list is what the eye reads and not what the entity allocator happened to
/// hand out.
fn drawn_rows(app: &mut App) -> Vec<String> {
    let block = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<bevy_dark_factory::inspector_view::PoseBlock>>();
        q.iter(world).next()
    };
    let Some(block) = block else { return Vec::new() };
    let mut found: Vec<(usize, String)> = Vec::new();
    let world = app.world_mut();
    let mut rows = world.query::<(Entity, &HistoryStripRow)>();
    for (e, _) in rows.iter(world) {
        let Some(text) = world.get::<Text>(e) else { continue };
        // Walk up until the ancestor whose parent is the block, then take that ancestor's place.
        let mut at = e;
        let mut place = usize::MAX;
        while let Some(parent) = world.get::<ChildOf>(at).map(|p| p.parent()) {
            if parent == block {
                place = world.get::<Children>(block).and_then(|c| c.iter().position(|x| x == at)).unwrap_or(usize::MAX);
                break;
            }
            at = parent;
        }
        found.push((place, text.0.clone()));
    }
    found.sort_by_key(|(place, _)| *place);
    found.into_iter().map(|(_, t)| t).collect()
}

#[test]
fn a_selected_objects_strip_lists_its_own_changes() {
    let mut app = editor("a_selected_objects_strip");
    let (a, b) = (id_at(&app, (2.5, 2.5)), id_at(&app, (5.5, 5.5)));
    let (a_before, b_before) = (at_of(&app, &a), at_of(&app, &b));

    // **The scenario of #712's test**: a note on `A` whose work moves `A` and `B`.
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

    // **Select `A`**, and the strip's drawn rows are the newest rows of `A`'s own history, from the one
    // query. The rows are read from the **nodes the strip spawned**, not from a second reader: a strip
    // that drew the buttons and no words would fail here.
    select(&mut app, &a);
    let drawn = drawn_rows(&mut app);
    let expected: Vec<Value> = history(&mut app, &a).into_iter().rev().take(HISTORY_STRIP_ROWS).collect();
    assert_eq!(drawn.len(), expected.len().min(HISTORY_STRIP_ROWS), "the strip draws one row per line: {drawn:#?}");
    for (text, line) in drawn.iter().zip(&expected) {
        let actor = line["source"].as_str().unwrap_or_default();
        assert!(text.starts_with(actor), "each row begins with the line's own actor (`{actor}`): {text}");
        let result = line["result"].as_str().unwrap_or_default();
        assert!(text.contains(result), "each row carries the line's own one-line result (`{result}`): {text}");
        match line["note"].as_str() {
            Some(note) => assert!(text.contains(&format!("under note {note}")), "the note the line was written under: {text}"),
            None => assert!(!text.contains("under note"), "a line under no note names none: {text}"),
        }
    }
    // **The agent's move is a row, and it names the note that caused it.**
    let newest = drawn.first().unwrap_or_else(|| panic!("A has a history"));
    assert!(newest.contains("placement_move") && newest.contains("under note n1"), "the agent's move names the note: {newest}");

    // **Undo on the agent's move takes exactly that one change back**: `A` is where it was, and `B`
    // keeps the note's change.
    let undo = app
        .world_mut()
        .query::<(Entity, &InspectorHistoryUndo)>()
        .iter(app.world())
        .map(|(e, u)| (e, u.clone()))
        .find(|(_, u)| u.operation_id == moved_a["operation_id"].as_str().unwrap_or_default())
        .unwrap_or_else(|| panic!("the strip draws Undo on the agent's row"));
    app.world_mut().commands().trigger(bevy_gooey::Activate { entity: undo.0 });
    for _ in 0..SETTLE {
        app.update();
    }
    {
        let state = app.world().resource::<bevy_dark_factory::editor::EditorState>();
        eprintln!("STATUS LINE: {}", state.status.clone().line());
    }
    assert_eq!(at_of(&app, &a), a_before, "Undo put A back where it stood");
    assert_ne!(at_of(&app, &b), b_before, "and B keeps the note's change: one row is one change");
    assert_eq!(at_of(&app, &b), (b_before.0, b_before.1 + 0.5), "B is exactly where the note moved it");

    // **The strip redraws with the undo in it**, so the person sees what they did: the undo wrote its
    // own line through the same log, so `A`'s history is one row longer and the newest is the person's.
    for _ in 0..SETTLE {
        app.update();
    }
    let after = drawn_rows(&mut app);
    assert_eq!(after.len(), drawn.len() + 1, "the undo's own line joined A's history: {after:#?}");
    let newest = after.first().unwrap_or_else(|| panic!("A has a history"));
    assert!(newest.starts_with("human"), "the person undid it: {newest}");
    assert!(newest.contains("placement_move"), "and the row names the operation it put back: {newest}");
}

/// **A Look on a row asks for a frame of what that row touched**, the same request the Agent
/// workspace's Look makes, so one change has one way of being shown.
#[test]
fn a_look_on_a_strip_row_frames_that_rows_pieces() {
    let mut app = editor("a_selected_objects_strip_look");
    let a = id_at(&app, (2.5, 2.5));
    // **The note's ground covers the piece's tile and the one it moves into**, so the move is allowed
    // outright and this test measures the Look and not the fence's margin rule.
    let note = json!({
        "anchors": [
            {"subject": {"placement": a}, "role": "change"},
            {"subject": {"region": {"rect": [1.0, 1.0, 5.0, 5.0]}}, "role": "change"},
        ],
        "text": "nudge the wall",
    });
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
    let moved = apply(&mut app, "placement_move", json!({"id": a, "by": [0.5, 0.0]}));
    assert_eq!(moved["outcome"], "applied", "{moved}");

    select(&mut app, &a);
    let row = app
        .world_mut()
        .query::<(Entity, &InspectorHistoryLook)>()
        .iter(app.world())
        .map(|(e, l)| (e, l.clone()))
        .find(|(_, l)| l.operation == "placement_move")
        .unwrap_or_else(|| panic!("the strip draws Look on the agent's row"));
    assert_eq!(row.1.params["id"], json!(a), "the row carries the change's own parameters, so Look does not guess: {}", row.1.params);
    app.world_mut().commands().trigger(bevy_gooey::Activate { entity: row.0 });
    // **Only the command queue is drained**, not a whole frame: the Look is carried out by a system,
    // and this asserts what the click asked for rather than what the camera then did.
    app.world_mut().flush();
    // **The click went to the one Look the Agent workspace also asks**: the row hands its operation and
    // parameters to `PendingLook`, which is what the Map's follow and the reveal read. A Look with its
    // own path would have left this empty.
    let pending = app.world().resource::<bevy_dark_factory::agent_view::PendingLook>();
    assert!(pending.is_some(), "the click asked for the frame the Agent workspace's Look asks for");
}

/// **Seven is the issue's number** (P6's budget), and the strip is bounded by it, so a piece with a long
/// past is a strip and not a second log.
/// **A block rebuilt with the same piece still selected draws its rows** (#716's review, item 3).
///
/// The drawn state was keyed by the piece alone, so a block torn down and respawned — a workspace switch
/// rebuilds the Map door — came back with its HISTORY heading and no rows, because the piece and its
/// lines had not moved. The state is now keyed by the block entity, so a new block is drawn into afresh.
#[test]
fn a_rebuilt_block_draws_the_rows_again() {
    let mut app = editor("a_rebuilt_block");
    let a = id_at(&app, (2.5, 2.5));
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
    select(&mut app, &a);
    let first = drawn_rows(&mut app);
    assert!(!first.is_empty(), "the strip drew the piece's history: {first:#?}");

    // **The block goes** — the selection is released, which despawns it — **and comes back with the same
    // piece selected**, the way a workspace switch leaves it.
    *app.world_mut().resource_mut::<bevy_dark_factory::editor::TargetLock>() = bevy_dark_factory::editor::TargetLock::default();
    for _ in 0..SETTLE {
        app.update();
    }
    assert!(drawn_rows(&mut app).is_empty(), "nothing selected, so no strip");
    select(&mut app, &a);
    let again = drawn_rows(&mut app);
    assert_eq!(again, first, "the rebuilt block drew the same rows, not a heading and nothing: {again:#?}");
}

#[test]
fn the_strip_is_at_most_seven_rows() {
    assert_eq!(HISTORY_STRIP_ROWS, 7, "the issue asks for at most seven rows");
}
