//! **An object's history, asked four ways** (#712, NS-22; director's review of #712).
//!
//! The first cut promised more than it did: the module doc and the guide said a terrain stroke's ground
//! and the files a line wrote were part of a thing's history, and neither could be asked for. The cache
//! was keyed by the log alone while the answer baked in the open map's placement cells, so the same log
//! and another open map would answer with the first map's cells. And a placement id that is not on the
//! map answered with no lines, which cannot be told from a real thing nothing touched.
//!
//! This file holds the four corrections the review asked for:
//!
//! - **the ground a terrain stroke took** is a cell query's answer (`a_strokes_ground_is_found_by_its_cell`);
//! - **the open map is an input** to the answer (`the_same_log_answers_differently_on_another_map`);
//! - **a file a line wrote** is a query of its own (`a_file_names_the_lines_that_wrote_it`);
//! - **an id the map lacks is refused by name** (`an_id_the_map_lacks_is_refused_not_answered_empty`).

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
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

fn history(app: &mut App, object: Value) -> Value {
    call(app, "blueprint/oplog_read", json!({"object": object}))
}

#[test]
fn a_strokes_ground_is_found_by_its_cell() {
    let mut app = editor("a_strokes_ground");
    // **A terrain and a stroke inside the note's cells.** `terrain_stroke` creates the field and raises
    // one point; its inverse names the cells it moved, and the query must turn those into cells.
    let created = apply(
        &mut app,
        "terrain_stroke",
        json!({"map": "m", "create": {"origin": [0.0, 0.0], "cell_m": 1.0, "width": 10, "depth": 10, "height_m": 0.0}, "stroke": {"brush": "Raise", "radius_m": 1.0, "strength": 0.5, "points": [[5.5, 5.5]]}}),
    );
    assert_eq!(created["outcome"], "applied", "{created}");

    // **The cell the stroke raised** answers with the stroke's line; a far cell answers none.
    let raised = history(&mut app, json!([5, 5]));
    let ops: Vec<&str> = raised["entries"].as_array().unwrap_or_else(|| panic!("{raised}")).iter().filter_map(|e| e["op"].as_str()).collect();
    assert!(ops.contains(&"terrain_stroke"), "the stroke is the history of the cell it raised: {raised}");
    let far = history(&mut app, json!([11, 0]));
    assert_eq!(far["total"], json!(0), "a corner cell the stroke never reached has no history: {far}");

    // **A region over the raised ground finds it too**, not only the exact cell.
    let region = history(&mut app, json!([5.0, 5.0, 6.0, 6.0]));
    let ops: Vec<&str> = region["entries"].as_array().unwrap_or_else(|| panic!("{region}")).iter().filter_map(|e| e["op"].as_str()).collect();
    assert!(ops.contains(&"terrain_stroke"), "a region over the raised cell finds the stroke: {region}");
}

#[test]
fn the_same_log_answers_differently_on_another_map() {
    let mut app = editor("the_same_log_another_map");
    let id = app.world().resource::<bevy_dark_factory::project::OpenMap>().map.placements[0].id.clone();
    // **The agent moves the wall off cell 2,2 to 3,2**, so a cell query has a line to find.
    {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut agent = Ctx {
            project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
            open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
            session: "agent".to_owned(),
            source: Source::Human,
            ..Ctx::default()
        };
        match ops::dispatch(&mut agent, "placement_move", &json!({"id": id, "by": [0.5, 0.0]})) {
            Ok(Applied::Done { .. }) => {}
            other => panic!("the move: {other:?}"),
        }
    }

    // **`site/wall@0` now stands on cell 3,2 of `m`**, so that cell's history is the move.
    let on_m = history(&mut app, json!([3, 2]));
    let ops: Vec<&str> = on_m["entries"].as_array().unwrap_or_else(|| panic!("{on_m}")).iter().filter_map(|e| e["op"].as_str()).collect();
    assert!(ops.contains(&"placement_move"), "the cell the id stands on carries its move on m: {on_m}");

    // **The same log, with another map open.** The answer must not be served from `m`'s cells: the
    // cache is keyed by the open map too, so opening `other` — where the same id stands at 20,20 — makes
    // cell 3,2 name nothing.
    let root = app.world().resource::<bevy_dark_factory::project::Project>().root.clone();
    let blueprint = root.join("assets/blueprint");
    std::fs::write(
        blueprint.join("maps/other.map.yaml"),
        "version: 9\nname: other\norigin: [0.0, 0.0, 0.0]\nbounds: [32.0, 3.0, 32.0]\nplacements:\n- {id: \"site/wall@0\", descriptor: \"site/wall\", at: [20.0, 20.0], yaw: 0.0}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // **The map resource the answer reads**, swapped the way `open_door` swaps it.
    let text = std::fs::read_to_string(blueprint.join("maps/other.map.yaml")).unwrap_or_else(|e| panic!("{e}"));
    let mut map = blueprint_model::map::Map::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    map.name = "other".to_owned();
    app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map_path = blueprint.join("maps/other.map.yaml");
    app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map = map;
    app.world_mut().resource_mut::<bevy_dark_factory::project::Project>().open_map_name = Some("other".to_owned());

    let on_other = history(&mut app, json!([3, 2]));
    let ops: Vec<&str> = on_other["entries"].as_array().unwrap_or_else(|| panic!("{on_other}")).iter().filter_map(|e| e["op"].as_str()).collect();
    assert!(!ops.contains(&"placement_move"), "on another map the id stands at 20,20, so cell 3,2 names no move of its: {on_other}");

    // **And the id itself still answers**, because a placement id is the log's own fact, not the map's.
    let by_id = history(&mut app, json!(id));
    assert!(by_id["total"].as_u64().is_some_and(|n| n > 0), "the id's own history does not depend on which map is open: {by_id}");
}

#[test]
fn a_file_names_the_lines_that_wrote_it() {
    let mut app = editor("a_file_names_the_lines");
    // **The terrain, created before any note is held** — a `create` touches the whole field, which the
    // fence would hold to a note's margin, so the person makes the ground first and the agent writes
    // under the note after. `terrain_stroke` names its own path in the line's record, which is what the
    // history of a path reads.
    let created = apply(
        &mut app,
        "terrain_stroke",
        json!({"map": "m", "create": {"origin": [0.0, 0.0], "cell_m": 1.0, "width": 10, "depth": 10, "height_m": 0.0}, "stroke": {"brush": "Raise", "radius_m": 1.0, "strength": 0.5, "points": [[5.5, 5.5]]}}),
    );
    assert_eq!(created["outcome"], "applied", "{created}");

    let project = app.world().resource::<bevy_dark_factory::project::Project>().clone();
    let relative = project
        .blueprint_dir
        .join("terrain/m.yaml")
        .strip_prefix(&project.root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| panic!("the terrain file is under the project root"));
    let answer = history(&mut app, json!(relative));
    let ops: Vec<&str> = answer["entries"].as_array().unwrap_or_else(|| panic!("{answer}")).iter().filter_map(|e| e["op"].as_str()).collect();
    assert!(ops.contains(&"terrain_stroke"), "the path names the line that wrote it: {answer}");
    let other = history(&mut app, json!("assets/blueprint/terrain/nothing.yaml"));
    assert_eq!(other["total"], json!(0), "a path no line wrote has an empty history: {other}");
}

#[test]
fn an_id_the_map_lacks_is_refused_not_answered_empty() {
    let mut app = editor("an_id_the_map_lacks");
    let refused = history(&mut app, json!("site/nothing@99"));
    assert_eq!(refused["outcome"], json!("refused"), "an id the map lacks is refused, not answered with nothing: {refused}");
    let why = refused["refusal"].as_str().unwrap_or_else(|| panic!("{refused}"));
    assert!(why.contains("site/nothing@99"), "the refusal names the id: {why}");
}

/// **A removed piece keeps its history** (#712's review, item 1).
///
/// The query refused a placement id that was not on the open map — but a removal is exactly the line a
/// person wants after a piece is gone, and the log still names it: the placement, the move, the removal,
/// the put-back. So an id is refused only when it is on neither the map nor any line. An id that exists
/// only through a stamp's expansion is on the map, so it is known here too.
#[test]
fn a_removed_piece_answers_its_history_and_an_id_nothing_named_is_refused() {
    let mut app = editor("a_removed_piece_keeps_its_history");
    let a = app.world().resource::<bevy_dark_factory::project::OpenMap>().map.placements[0].id.clone();
    let (placed, removed) = {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut run = |op: &str, params: serde_json::Value| {
            let mut agent = Ctx {
                project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
                open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
                session: "agent".to_owned(),
                source: Source::Human,
                ..Ctx::default()
            };
            let done = match ops::dispatch(&mut agent, op, &params) {
                Ok(Applied::Done { operation_id, .. }) => operation_id,
                other => panic!("{op}: {other:?}"),
            };
            app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map = agent.open.expect("the map").map;
            done
        };
        let placed = run("placement_move", json!({"id": a, "by": [0.5, 0.0]}));
        let removed = run("placement_remove", json!({"id": a}));
        (placed, removed)
    };
    assert!(!app.world().resource::<bevy_dark_factory::project::OpenMap>().map.placements.iter().any(|p| p.id == a), "the piece is gone from the map");

    // **Its history is still its own**: the move, then the removal, in order.
    let answer = history(&mut app, json!(a));
    assert_eq!(answer["outcome"], serde_json::Value::Null, "a removed piece is answered, not refused: {answer}");
    let ops: Vec<(&str, &str)> = answer["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .filter_map(|e| Some((e["operation_id"].as_str()?, e["op"].as_str()?)))
        .collect();
    let ids: Vec<&str> = ops.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, vec![placed.as_str(), removed.as_str()], "the move and the removal, in order: {answer}");
    assert_eq!(ops.iter().map(|(_, op)| *op).collect::<Vec<_>>(), vec!["placement_move", "placement_remove"]);

    // **An id nothing ever named is refused, with its name.**
    let refused = history(&mut app, json!("site/wall@404"));
    assert_eq!(refused["outcome"], json!("refused"), "an id on neither the map nor any line is refused: {refused}");
    assert!(refused["refusal"].as_str().is_some_and(|w| w.contains("site/wall@404")), "{refused}");
}
