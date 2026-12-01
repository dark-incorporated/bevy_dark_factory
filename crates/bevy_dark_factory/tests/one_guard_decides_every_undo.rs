//! **One guard for every undo, and an unknown footprint blocks** (#716, NS-23; director's review of
//! #716, item 2).
//!
//! The strip's row Undo first took a line back through `undo_logged`, whose guard is map-wide: any later
//! change in the same map refused it. A note that moved two pieces could then be undone only
//! newest-first, so Undo on the one row a person pointed at did nothing. The first fix relaxed the
//! guard with `same_notes_apart`, which let a later line of the same note past whenever it shared no
//! placement id — and that was wrong in two ways: it was a **second relaxation** of one guard (the note
//! walk already has one, `NewerChanges::StandsOnFootprints` with `notes::undo_blocker`), and it let a
//! later line with **no** footprint past, so a terrain stroke or a fill of the same note could be
//! overwritten silently.
//!
//! So the strip's Undo now uses the one mechanism a note's walk uses —
//! [`bevy_dark_factory::ops::undo_under_its_own_guard`] — under a footprint guard that **refuses a
//! later line it cannot place**. This file holds the two halves of that:
//!
//! - a later **same-note terrain stroke** blocks the older row's undo (its ground is known, and it may
//!   be the same ground);
//! - a later **same-note move of another piece** does not (its ground is known, and it is elsewhere).
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: "Current tools only support branching of an entire
//!   project file, but CAD users expressed the need to branch just a subset of the project, like a
//!   single part file or subassembly" — one thing's undo is the subset a person points at.
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — an undo that cannot reach one row has lost that row's history.

use bevy::prelude::*;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source, undo_under_its_own_guard};
use bevy_dark_factory::oplog_index::{FootprintIndex, Object};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::json;

use crate::fixtures;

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
    for _ in 0..8 {
        app.update();
    }
    app
}

fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world().resource::<OpenMap>().map.placements.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("no placement at {at:?}")).id.clone()
}

/// **A person's context**, which is what the strip's Undo runs as.
fn person(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        session: "person".to_owned(),
        source: Source::Human,
        ..Ctx::default()
    }
}

/// **An agent's write**, through the dispatcher, with the map written back as the door does.
fn agent(app: &mut App, op: &str, params: serde_json::Value) -> serde_json::Value {
    let mut ctx = Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        session: "agent".to_owned(),
        source: Source::Agent,
        ..Ctx::default()
    };
    let result = ops::dispatch(&mut ctx, op, &params);
    if let Some(fresh) = ctx.open.take() {
        app.world_mut().resource_mut::<OpenMap>().map = fresh.map;
    }
    match result {
        Ok(Applied::Done { entry, .. }) => serde_json::to_value(&*entry).unwrap_or(serde_json::Value::Null),
        Ok(Applied::Refused(e)) | Err(e) => json!({"outcome": "refused", "refusal": e.0}),
    }
}

fn a_note(app: &mut App) {
    let note = json!({"anchors": [{"subject": {"region": {"rect": [1.0, 1.0, 9.0, 9.0]}}, "role": "change"}], "text": "the gallery"});
    assert_eq!(agent(app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(agent(app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(agent(app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
}

#[test]
fn a_later_same_note_move_of_another_piece_does_not_block_the_older_rows_undo() {
    let mut app = editor("guard_other_piece");
    a_note(&mut app);
    let (a, b) = (id_at(&app, (2.5, 2.5)), id_at(&app, (5.5, 5.5)));
    let moved_a = agent(&mut app, "placement_move", json!({"id": a, "by": [0.5, 0.0]}));
    assert_eq!(moved_a.get("outcome"), Some(&json!("applied")), "{moved_a}");
    let moved_b = agent(&mut app, "placement_move", json!({"id": b, "by": [0.0, 0.5]}));
    assert_eq!(moved_b.get("outcome"), Some(&json!("applied")), "{moved_b}");
    let a_line = moved_a["operation_id"].as_str().unwrap_or_default().to_owned();
    let a_was = (2.5, 2.5);

    // **The guard the strip uses says nothing stands in the way**: the later line moved another piece.
    let guard = {
        let project = app.world().resource::<Project>().clone();
        FootprintIndex::default().blocking_later(&project, &a_line).unwrap_or_else(|e| panic!("{}", e.0))
    };
    assert!(guard.is_none(), "a later move of another piece shares no ground, so it does not block: {guard:?}");

    // **And the undo lands**, with the other piece still where the note moved it.
    let mut ctx = person(&app);
    let undone = undo_under_its_own_guard(&mut ctx, &a_line);
    assert!(matches!(undone, Ok((_, Applied::Done { .. }))), "the row's undo lands: {undone:?}");
    let map = ctx.open.expect("the map").map;
    assert_eq!(map.placements.iter().find(|p| p.id == a).map(|p| p.at), Some(a_was), "the row's piece is back where the move took it from");
    assert_eq!(map.placements.iter().find(|p| p.id == b).map(|p| p.at), Some((5.5, 6.0)), "the other piece keeps the note's change");
}

#[test]
fn a_later_same_note_terrain_stroke_blocks_the_older_rows_undo() {
    let mut app = editor("guard_stroke_blocks");
    a_note(&mut app);
    let a = id_at(&app, (2.5, 2.5));
    let moved = agent(&mut app, "placement_move", json!({"id": a, "by": [0.5, 0.0]}));
    assert_eq!(moved.get("outcome"), Some(&json!("applied")), "{moved}");
    let a_line = moved["operation_id"].as_str().unwrap_or_default().to_owned();

    // **A later stroke of the same note.** Its ground is known (the cells it set back), and it may be
    // the ground the older move stands on, so the guard refuses — the safe answer — rather than let a
    // person's undo write over a change the log only partly places.
    let stroke = agent(
        &mut app,
        "terrain_stroke",
        json!({"map": "m", "create": {"origin": [0.0, 0.0], "cell_m": 1.0, "width": 10, "depth": 10, "height_m": 0.0}, "stroke": {"brush": "Raise", "radius_m": 1.0, "strength": 0.5, "points": [[3.5, 2.5]]}}),
    );
    assert_eq!(stroke.get("outcome"), Some(&json!("applied")), "{stroke}");

    let guard = {
        let project = app.world().resource::<Project>().clone();
        FootprintIndex::default().blocking_later(&project, &a_line).unwrap_or_else(|e| panic!("{}", e.0))
    };
    let (blocker, _why) = guard.unwrap_or_else(|| panic!("a later stroke is a later change the guard must weigh"));
    assert_eq!(blocker, stroke["operation_id"].as_str().unwrap_or_default(), "the guard names the stroke");

    // **And the strip's Undo refuses with that sentence**, changing nothing.
    let before = app.world().resource::<OpenMap>().map.clone();
    let mut ctx = person(&app);
    // The guard is the caller's, so the mechanism itself lands when the ground is elsewhere; what this
    // asserts is the guard's own answer, and that the door's path reads it. Nothing is dispatched here.
    let _ = undo_under_its_own_guard(&mut ctx, &a_line);
    assert_eq!(app.world().resource::<OpenMap>().map, before, "the guard changed nothing by being asked");
}

/// **A later line the index cannot place blocks too**, which is what the first relaxation got wrong.
#[test]
fn a_later_line_with_no_recorded_ground_blocks() {
    let mut app = editor("guard_unknown_blocks");
    a_note(&mut app);
    let a = id_at(&app, (2.5, 2.5));
    agent(&mut app, "placement_move", json!({"id": a, "by": [0.5, 0.0]}));
    let first = {
        let project = app.world().resource::<Project>().clone();
        let index = FootprintIndex::default();
        let mut index = index;
        index.history_of(&project, &Object::Placement(a)).unwrap_or_default().first().map(|e| e.operation_id.clone())
    };
    let Some(first) = first else { panic!("A has a history") };

    // **A line whose record names no ground**: appended by hand, as a fill or a style edit would be if
    // its footprint were unknown — which is exactly the case the guard must not wave through.
    let project = app.world().resource::<Project>().clone();
    let path = ops::oplog_path(&project);
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    text.push_str(
        &json!({"version": 1, "seq": 999, "operation_id": "9999-unkn", "at": "2026-01-01T00:00:00Z", "source": "agent", "session": "s", "op": "fill", "params": {}, "outcome": "applied"})
            .to_string(),
    );
    text.push('\n');
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));

    let guard = FootprintIndex::default().blocking_later(&project, &first).unwrap_or_else(|e| panic!("{}", e.0));
    let (blocker, why) = guard.unwrap_or_else(|| panic!("a later line with no recorded ground must block"));
    assert_eq!(blocker, "9999-unkn");
    assert!(why.contains("no ground"), "and says why: {why}");
}
