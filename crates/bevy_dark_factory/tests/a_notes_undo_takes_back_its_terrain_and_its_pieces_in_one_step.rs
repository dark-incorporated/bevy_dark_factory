//! **Undo this note takes back everything the note did, terrain included, as one step** (#704).
//!
//! The old `note_undo_work` replayed only placement and stamp rows, so a note that sculpted the ground
//! could not be undone at all — it refused, and the person had to unwind a stroke cell by cell with no
//! way to say where the note began. The walk is now the log's own undo, one stamped line at a time, the
//! same path Cmd+Z and the hand-back's Undo all take, and the one `note_undo_work` line it writes records
//! its redo as the whole walk's inverse, so one Cmd+Z puts every line back.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3613904.3642462 (Masson et al. 2023), p7 l175: "if the user selects five elements and applies
//!   a prompt to them all at once, then this whole interaction is considered as one revertible operation".
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — the note's work must be takable back without losing what came before it.

use bevy::prelude::*;
use blueprint_model::heightfield::Heightfield;
use blueprint_model::notes::{self, Notes, State};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name).descriptor("site/wall", "alpha").place("site/wall", (30.5, 30.5)).build("m");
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

fn terrain(app: &App) -> String {
    let project = app.world().resource::<Project>();
    let path = project.blueprint_dir.join("terrain").join("m.yaml");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn map_text(app: &App) -> String {
    let path = app.world().resource::<OpenMap>().map_path.clone();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

#[test]
fn a_notes_undo_takes_back_its_terrain_and_its_pieces_in_one_step() {
    let mut app = editor("notes_undo_terrain");
    // **The map starts with a terrain**, so the note's stroke has ground to sculpt and the walk has a
    // file to put back.
    let started = apply(&mut app, "terrain_stroke", json!({"map": "m", "create": {"origin": [0.0, 0.0], "cell_m": 1.0, "width": 11, "depth": 11, "height_m": 0.0}, "stroke": {"brush": "Raise", "radius_m": 1.0, "strength": 0.5, "points": [[9.5, 9.5]]}}));
    assert_eq!(started["outcome"], "applied", "{started}");
    let terrain_before = terrain(&app);
    let map_before = map_text(&app);

    // The person writes a note on the ground 0,0..2,2 m and sends it; an agent claims it. **The area is
    // one Change anchor in map metres** (#705), which is the same ground the cells named.
    let anchor = json!({"anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 2.0, 2.0]}}, "role": "change"}], "text": "raise the ground and put a wall"});
    assert_eq!(apply(&mut app, "note_add", anchor).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));

    // One terrain stroke and one placement, both inside the note's reach.
    let stroke = apply(
        &mut app,
        "terrain_stroke",
        json!({"map": "m", "stroke": {"brush": "Raise", "radius_m": 1.0, "strength": 0.5, "points": [[1.0, 1.0]]}}),
    );
    assert_eq!(stroke["outcome"], "applied", "{stroke}");
    let placed = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [0.5, 0.5]}));
    assert_eq!(placed["outcome"], "applied", "{placed}");

    // The agent finishes, naming no operations: the record is the stamps (#703).
    let resolved = apply(&mut app, "note_resolve", json!({"id": "n1", "agent": "omp", "summary": "raised and walled", "captures": ["b.png", "a.png"]}));
    assert_eq!(resolved["outcome"], "applied", "{resolved}");
    let n = Notes::load(&notes::path_for_map(&app.world().resource::<OpenMap>().map_path)).unwrap_or_else(|e| panic!("{e}"));
    let State::Resolved { ops, .. } = &n.get("n1").unwrap().state else { panic!("done") };
    assert_eq!(ops.len(), 2, "the stroke and the wall, read from the log: {ops:?}");

    // **The walk takes both back, and the ground is exactly what it was.**
    let undone = apply(&mut app, "note_undo_work", json!({"id": "n1"}));
    assert_eq!(undone["outcome"], "applied", "the terrain stroke no longer blocks the undo: {undone}");
    assert_eq!(terrain(&app), terrain_before, "every cell is back");
    assert_eq!(Heightfield::parse(&terrain(&app)).map(|f| f.height_at(1.0, 1.0)), Heightfield::parse(&terrain_before).map(|f| f.height_at(1.0, 1.0)));
    assert_eq!(map_text(&app), map_before, "the wall is gone and the map is byte for byte what it was");
    let n = Notes::load(&notes::path_for_map(&app.world().resource::<OpenMap>().map_path)).unwrap_or_else(|e| panic!("{e}"));
    assert!(n.get("n1").unwrap().stands(), "the note is sent again");

    // **And the history holds that undo as one step**: one Cmd+Z puts the whole note's work back.
    let mut person = {
        let project = app.world().resource::<Project>().clone();
        let open = app.world().resource::<OpenMap>().clone();
        Ctx { project: Some(project), open: Some(open), session: "person".to_owned(), source: Source::Human, ..Ctx::default() }
    };
    let walk = ops::read_entries(&ops::oplog_path(person.project.as_ref().unwrap()))
        .into_iter()
        .filter(|e| e.undoes.is_some() && e.note.as_deref() == Some("n1"))
        .count();
    assert_eq!(walk, 2, "the walk wrote one undo line per stamped line");
    assert!(matches!(ops::undo(&mut person, None), Ok((_, Applied::Done { .. }))), "one undo");
    let after = person.open.as_ref().unwrap();
    assert!(after.map.placements.iter().any(|p| p.at == (0.5, 0.5)), "the wall is back");
    let terrain_now = person
        .project
        .as_ref()
        .map(|p| p.blueprint_dir.join("terrain").join("m.yaml"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    assert_ne!(terrain_now, terrain_before, "the ground is raised again");
}
