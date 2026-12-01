//! **A line an agent writes names the note it was written under** (#703; research I1's prerequisite P1).
//!
//! The log is the only record of what an agent did, and a note's `Resolved.ops` was the list the agent typed
//! at `note_resolve`. So nothing said *which note caused a write*: one note's stop, one note's undo and one
//! object's own history had no way to ask. The stamp is the editor's own record, taken at the agent's door
//! from the note the calling agent holds on its lease, never from a call parameter — so a claim it never
//! made cannot put a line under a note, and `note_resolve` reads the stamped lines instead of believing a list.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are prompted" —
//!   a record of what one prompt caused is what keeps its earlier result findable.
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: CAD tools branch "an entire project file" where users need
//!   to branch a subset — so the subset, not the file, is the unit every change must name.

use bevy::prelude::*;
use blueprint_model::map::Map;
use blueprint_model::notes::{self, Notes, State};
use serde_json::{Value, json};

use crate::fixtures;

/// **The editor's agent door, as an MCP server reaches it**: the registered methods the other operation
/// tests add. A write goes through `blueprint/operation_apply`, which is the only door that stamps.
fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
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
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// One apply through the door, exactly as the MCP server sends it: the operation and its parameters.
/// **No identity field**, because the door reads the note from the lease (#706).
fn apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(
        app,
        "blueprint/operation_apply",
        json!({"operation": operation, "parameters": parameters, "dry_run": false}),
    )
}

fn log(app: &App) -> Vec<bevy_dark_factory::ops::Entry> {
    let path = bevy_dark_factory::ops::oplog_path(app.world().resource::<bevy_dark_factory::project::Project>());
    bevy_dark_factory::ops::read_entries(&path)
}

fn notes_now(app: &App) -> Notes {
    let map = app.world().resource::<bevy_dark_factory::project::OpenMap>().map_path.clone();
    Notes::load(&notes::path_for_map(&map)).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn an_agent_line_names_the_note_it_was_written_under() {
    let mut app = editor("agent_line_names_note");

    // The person: a note on cells 0,0..2,2, sent. Both go through the door's human-shaped calls because
    // a note is the person's to write and send; the source of a line is the context's, not the door's.
    // **A rectangle of ground is one Change anchor in map metres** (#705), which is the cells it covers.
    let note = json!({"anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 2.0, 2.0]}}, "role": "change"}], "text": "tidy the wall"});
    let added = apply(&mut app, "note_add", note);
    assert_eq!(added["outcome"], "applied", "{added}");
    let sent = apply(&mut app, "note_send", json!({}));
    assert_eq!(sent["outcome"], "applied", "{sent}");

    // The agent claims it, then writes one piece inside the note's reach.
    let claimed = apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"}));
    assert_eq!(claimed["outcome"], "applied", "{claimed}");
    let placed = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [0.5, 0.5]}));
    assert_eq!(placed["outcome"], "applied", "{placed}");
    let newest = log(&app).pop().expect("the agent's placement is in the log");
    assert_eq!(newest.op, "placement_add");
    assert_eq!(newest.note.as_deref(), Some("n1"), "an agent's line names the note it was written under");

    // **A person's write carries no note**, whatever note an agent holds: the person's door is its own
    // context, and the stamp is only ever the agent door's.
    let mut person = {
        let project = app.world().resource::<bevy_dark_factory::project::Project>().clone();
        let open = app.world().resource::<bevy_dark_factory::project::OpenMap>().clone();
        bevy_dark_factory::ops::Ctx {
            project: Some(project),
            open: Some(open),
            session: "person".to_owned(),
            source: bevy_dark_factory::ops::Source::Human,
            ..bevy_dark_factory::ops::Ctx::default()
        }
    };
    let theirs = bevy_dark_factory::ops::dispatch(&mut person, "placement_add", &json!({"piece": "site/wall", "at": [6.5, 6.5]}));
    assert!(theirs.is_ok(), "the person's placement applies: {theirs:?}");
    let person_line = log(&app).pop().expect("the person's line is in the log");
    assert_eq!(person_line.source, bevy_dark_factory::ops::Source::Human);
    assert_eq!(person_line.note, None, "a person's line carries no note");

    // **`note_resolve` records the stamped lines, not a list the agent typed.**
    let resolved = apply(
        &mut app,
        "note_resolve",
        json!({"id": "n1", "agent": "omp", "summary": "a wall", "captures": ["b.png", "a.png"]}),
    );
    assert_eq!(resolved["outcome"], "applied", "{resolved}");
    let n = notes_now(&app);
    let State::Resolved { ops, .. } = &n.get("n1").expect("n1 stands").state else {
        panic!("n1 is resolved: {:?}", n.get("n1"));
    };
    assert_eq!(ops.len(), 1, "exactly the one line the agent wrote under n1: {ops:?}");
    assert_eq!(ops[0], newest.operation_id, "the id of the agent's own line");
    assert!(
        !ops.contains(&person_line.operation_id),
        "the person's line is not part of the note's work: {ops:?}"
    );

    // A resolve that names `ops` is refused, so there is one source of a note's operations.
    let named = apply(
        &mut app,
        "note_resolve",
        json!({"id": "n1", "agent": "omp", "summary": "x", "ops": ["made-up"], "captures": ["b.png", "a.png"]}),
    );
    assert_eq!(named["outcome"], "refused", "a resolve may not name its own ops: {named}");

    // Nothing above left a half-write.
    let map_path = app.world().resource::<bevy_dark_factory::project::OpenMap>().map_path.clone();
    Map::parse(&std::fs::read_to_string(map_path).expect("the map file is there")).expect("the map still reads");
}
