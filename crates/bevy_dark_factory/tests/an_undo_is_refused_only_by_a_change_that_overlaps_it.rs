//! **An undo is refused only by a change that overlaps it** (UX-06, #737).
//!
//! The guard refused an undo whenever any newer change existed anywhere on the map, and named only
//! the newest one. DistEdit's rule of that shape "turned out to be too restrictive in practice, even
//! though it always gave correct results" (Prakash & Knister 1994, 10.1145/198425.198427, p29 l1939).
//! Causality gives each command a *Targets* set — "the elements to which the command is applied or
//! that will be modified by it" (Nancel & Cockburn 2014, 10.1145/2556288.2556990, p6 l209) — and a
//! conflict after a history edit is computable from it. So every operation declares its footprint,
//! and the refusal is the overlap of two footprints, naming **every** blocker: Azurite's selective
//! undo made backtracking roughly twice as fast only because the conflict was shown, once per
//! blocker (Yoon & Myers 2015, 10.1109/icse.2015.43, p8 l612).
//!
//! # What is proved here
//!
//! 1. A nudge of a lamp far from an agent's fence does not block undoing the fence.
//! 2. A nudge of a piece the fence touched does, and the refusal names the nudge.
//! 3. A second overlapping change is named too — every blocker, not only the newest.
//! 4. A `plan_set` line blocks nothing: it changes no map data and declares an empty footprint.
//! 5. `layout_accept`: adding a placement elsewhere no longer refuses the undo of a keep;
//!    consuming one of its laid rows does.

use bevy::prelude::*;
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::Entry;
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::json;

use crate::fixtures;

/// **A fence and a lamp, with the lamp far from where the fence goes.**
fn project(name: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(name)
        .descriptor("fence", "alpha")
        .descriptor("lamp", "beta")
        .place("lamp", (14.5, 14.5))
        .side(32.0)
        .build("m")
}

fn editor(name: &str) -> App {
    let root = project(name);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) =
        app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered, so an agent cannot reach it");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) -> serde_json::Value {
    call(
        app,
        "blueprint/operation_apply",
        json!({"operation": operation, "parameters": parameters, "dry_run": false}),
    )
}

fn undo(app: &mut App, id: &str) -> serde_json::Value {
    call(app, "blueprint/operation_undo", json!({"operation_id": id, "dry_run": false}))
}

fn op_id(applied: &serde_json::Value) -> String {
    applied["operation_id"].as_str().unwrap_or_else(|| panic!("an apply returns its id: {applied}")).to_owned()
}

fn fence_ids(app: &App) -> Vec<String> {
    app.world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .filter(|p| p.descriptor == "fence")
        .map(|p| p.id.clone())
        .collect()
}

/// **A fence the agent laid**: a fill of one piece from the corner, recorded as one change.
fn a_fence(app: &mut App) -> (String, Vec<String>) {
    let laid = apply(app, "fill", json!({"piece": "fence", "at": [0.5, 0.5]}));
    assert_eq!(laid["outcome"], "applied", "the fill did not apply: {laid}");
    let ids = fence_ids(app);
    assert!(ids.len() > 1, "the fill laid {} piece(s), which is a placement rather than a fence", ids.len());
    (op_id(&laid), ids)
}

/// **1. A nudge of a lamp far from the fence does not block undoing the fence.**
#[test]
fn a_nudge_far_from_the_change_does_not_block_its_undo() {
    let mut app = editor("overlap_far");
    let (fence, _) = a_fence(&mut app);
    let lamp = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.descriptor == "lamp")
        .map(|p| p.id.clone())
        .expect("the fixture places a lamp");
    let nudged = apply(&mut app, "placement_move", json!({"id": lamp, "by": [0.5, 0.0]}));
    assert_eq!(nudged["outcome"], "applied", "{nudged}");

    let back = undo(&mut app, &fence);
    assert_eq!(
        back["outcome"], "applied",
        "a change 14 m away refused the undo of the fence, which it never touched: {back}"
    );
    assert!(fence_ids(&app).is_empty(), "the fence's undo left pieces standing");
    let lamp_at = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.id == lamp)
        .map(|p| p.at);
    assert_eq!(lamp_at, Some((15.0, 14.5)), "the nudge must survive the fence's undo");
}

/// **2. A nudge of a piece the fence touched refuses it, and the refusal names the nudge.**
#[test]
fn a_nudge_of_a_piece_the_change_touched_refuses_the_undo_and_is_named() {
    let mut app = editor("overlap_near");
    let (fence, ids) = a_fence(&mut app);
    let one = ids.first().expect("the fence laid rows").clone();
    let nudged = apply(&mut app, "placement_move", json!({"id": one, "by": [0.5, 0.0]}));
    assert_eq!(nudged["outcome"], "applied", "{nudged}");
    let nudge = op_id(&nudged);

    let back = undo(&mut app, &fence);
    assert_eq!(back["outcome"], "refused", "a nudge of a fence piece did not refuse the fence's undo: {back}");
    let why = back["refusal"].as_str().unwrap_or_default();
    assert!(why.contains(&nudge), "the refusal does not name the nudge in the way: {why}");
    assert_eq!(fence_ids(&app).len(), ids.len(), "a refused undo changed the map");
}

/// **3. Every overlapping change is named, not only the newest.**
#[test]
fn every_overlapping_change_is_named() {
    let mut app = editor("overlap_two");
    let (fence, ids) = a_fence(&mut app);
    let first = ids.first().expect("rows").clone();
    let second = ids.last().expect("rows").clone();
    let mut nudges = Vec::new();
    for id in [first, second] {
        let nudged = apply(&mut app, "placement_move", json!({"id": id, "by": [0.5, 0.0]}));
        assert_eq!(nudged["outcome"], "applied", "{nudged}");
        nudges.push(op_id(&nudged));
    }

    let back = undo(&mut app, &fence);
    assert_eq!(back["outcome"], "refused", "{back}");
    let why = back["refusal"].as_str().unwrap_or_default();
    for nudge in &nudges {
        assert!(why.contains(nudge.as_str()), "the refusal names only one blocker, and not `{nudge}`: {why}");
    }
}

/// **4. A `plan_set` line blocks nothing**: it changes the plan, not the map.
#[test]
fn a_plan_set_blocks_nothing() {
    let mut app = editor("overlap_plan");
    let (fence, _) = a_fence(&mut app);
    let planned = apply(
        &mut app,
        "plan_set",
        json!({"items": [{"text": "raise the fence", "state": "pending"}]}),
    );
    assert_eq!(planned["outcome"], "applied", "{planned}");

    let back = undo(&mut app, &fence);
    assert_eq!(back["outcome"], "applied", "a plan entry refused the fence's undo: {back}");
    assert!(fence_ids(&app).is_empty(), "the fence stands");
}

/// **A project the layout generator has something to lay on**, as `an_agent_can_generate_a_layout`
/// builds one: two one-cell compositions.
fn layout_project(name: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(name)
        .descriptor("floor", "alpha")
        .descriptor("rug", "alpha")
        .bounded_composition("tile_floor", (1.0, 1.0, 1.0), &[("floor", "floor", (0.0, 0.0))])
        .bounded_composition("tile_rug", (1.0, 1.0, 1.0), &[("rug", "rug", (0.0, 0.0))])
        .place("rug", (8.5, 8.5))
        .build("m")
}

fn layout_editor(name: &str) -> App {
    let root = layout_project(name);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn kept_layout(app: &mut App, seed: u64) -> (String, Vec<String>) {
    let proposed = apply(
        app,
        "layout_propose",
        json!({"source": "declared", "seed": seed, "area": [0.0, 0.0, 6.0, 6.0]}),
    );
    assert_eq!(proposed["outcome"], "applied", "{proposed}");
    let before: Vec<String> = app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).collect();
    let kept = apply(app, "layout_accept", json!({}));
    assert_eq!(kept["outcome"], "applied", "the keep did not apply: {kept}");
    let laid: Vec<String> = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .map(|p| p.id.clone())
        .filter(|id| !before.contains(id))
        .collect();
    assert!(!laid.is_empty(), "the keep laid nothing");
    (op_id(&kept), laid)
}

/// **5a. Adding a placement elsewhere does not refuse the undo of a keep.**
#[test]
fn a_placement_elsewhere_does_not_refuse_the_undo_of_a_keep() {
    let mut app = layout_editor("overlap_keep_far");
    let (kept, laid) = kept_layout(&mut app, 11);
    let added = apply(&mut app, "placement_add", json!({"piece": "rug", "at": [14.5, 14.5]}));
    assert_eq!(added["outcome"], "applied", "{added}");

    let back = undo(&mut app, &kept);
    assert_eq!(back["outcome"], "applied", "a placement 8 m away refused the keep's undo: {back}");
    let left: Vec<String> = app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).collect();
    for id in &laid {
        assert!(!left.contains(id), "the keep's undo left {id} standing");
    }
}

/// **5b. Consuming one of the keep's laid rows refuses its undo.**
#[test]
fn consuming_a_laid_row_refuses_the_undo_of_a_keep() {
    let mut app = layout_editor("overlap_keep_row");
    let (kept, laid) = kept_layout(&mut app, 13);
    let one = laid.first().expect("the keep laid rows").clone();
    let taken = apply(&mut app, "placement_remove", json!({"id": one}));
    assert_eq!(taken["outcome"], "applied", "{taken}");
    let remove = op_id(&taken);

    let back = undo(&mut app, &kept);
    assert_eq!(back["outcome"], "refused", "a laid row the keep made was consumed and the undo landed: {back}");
    let why = back["refusal"].as_str().unwrap_or_default();
    assert!(why.contains(&remove), "the refusal does not name the removal: {why}");
}

/// **A declared footprint is what the log holds, not what a caller says.** This pins the two the
/// guards read: a fill's rows, and a plan's nothing.
#[test]
fn a_line_declares_its_footprint_from_its_own_record() {
    let mut app = editor("overlap_declares");
    let (fence, ids) = a_fence(&mut app);
    let plan = apply(&mut app, "plan_set", json!({"items": [{"text": "x", "state": "pending"}]}));

    let project = app.world().resource::<Project>().clone();
    let lines: Vec<Entry> = bevy_dark_factory::ops::read_entries(&bevy_dark_factory::ops::oplog_path(&project));
    let map = app.world().resource::<OpenMap>().map.clone();
    let find = |id: &str| lines.iter().find(|l| l.operation_id == id).cloned().expect("the line is logged");

    let fill = bevy_dark_factory::ops::find("fill").expect("fill is registered");
    let declared = fill.footprint(&find(&fence), &map);
    let mut declared_rows = declared.rows().to_vec();
    declared_rows.sort();
    let mut expected = ids.clone();
    expected.sort();
    assert_eq!(declared_rows, expected, "a fill declares the rows it laid");

    let plan_set = bevy_dark_factory::ops::find("plan_set").expect("plan_set is registered");
    let empty = plan_set.footprint(&find(&op_id(&plan)), &map);
    assert!(empty.is_nothing(), "a plan entry declares an empty footprint, and declares {empty:?}");
}
