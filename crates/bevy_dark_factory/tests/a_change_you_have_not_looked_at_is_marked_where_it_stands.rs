//! **A piece the Night Shift changed, and the person has not looked at, is marked where it stands**
//! (UX-31, #752, the viewport-first shell's idea I1).
//!
//! With the chrome receded, a piece the Night Shift changed looked like one the person changed: the
//! only authorship surfaces were the Inspector's strip of a selected piece's last seven changes, the
//! AGENT block and the oplog, and Look folds the strip's dock. What survived Look was a count in the
//! corner and a ring that lasts 1.5 s. Molina et al. 2024 (10.1016/j.jss.2024.112276) measured
//! authorship — "who edited which part" — as the worst-rated awareness dimension at 2.95 of 5, and
//! Park et al. 2026 (10.1145/3772318.3790793) found that cues drawn at the locus of manipulation
//! improved the shared model at the price of clutter, which is why the mark is one line and can be
//! switched off.
//!
//! **What is proved**
//!
//! 1. An agent places a piece and a person moves another: `Marked` names exactly the agent's.
//! 2. `blueprint_state.attention.marked` lists the same ids, so an agent can read what the person has
//!    not seen.
//! 3. A person's own later edit of the agent's piece clears its mark.
//! 4. `rects.art_share_net` is identical with and without marks: nothing is a UI node.

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use serde_json::{Value, json};

use bevy_dark_factory::marked::Marked;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::project::Project;

use crate::fixtures;

/// **How long a settings edit takes to reach the running editor**, as `the_look_command_frames_the_change`
/// counts it: the project index follows the file on its own thread, so the wait is real seconds and
/// not frames.
const HEARD_WITHIN: (usize, std::time::Duration) = (120, std::time::Duration::from_millis(25));
const HEARD_PAUSE: std::time::Duration = std::time::Duration::from_millis(25);

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("marked_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("bed", "alpha")
        .place("bed", (2.5, 2.5))
        .place("bed", (5.5, 5.5))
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
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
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

/// **A person's edit, through the one dispatch both front ends call**, with the human source a click's
/// own path uses — the same shape `the_follow_never_moves_a_persons_camera` places with.
fn move_as_a_person(app: &mut App, id: &str, to: (f32, f32)) {
    let mut ctx = bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        source: bevy_dark_factory::ops::Source::Human,
        session: bevy_dark_factory::ops::session_id(),
        ..bevy_dark_factory::ops::Ctx::default()
    };
    let applied = bevy_dark_factory::ops::dispatch(
        &mut ctx,
        "placement_move",
        &json!({"id": id, "at": [to.0, to.1]}),
    );
    assert!(
        matches!(applied, Ok(bevy_dark_factory::ops::Applied::Done { .. })),
        "a person moving `{id}` applies: {applied:?}"
    );
    let open = ctx.open.clone().expect("the dispatch leaves the map it made");
    app.world_mut().insert_resource(open);
    app.update();
    app.update();
}

/// The marked ids, from the resource the gizmo draws from, sorted.
fn marked(app: &App) -> Vec<String> {
    let mut ids: Vec<String> = app.world().resource::<Marked>().ids().to_vec();
    ids.sort();
    ids
}

/// `blueprint_state.attention.marked`.
fn marked_in_the_state(app: &mut App) -> Vec<String> {
    let state = call(app, "blueprint/state", json!({}));
    let mut ids: Vec<String> = state["attention"]["marked"]
        .as_array()
        .unwrap_or_else(|| panic!("attention names no marked list: {state}"))
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    ids.sort();
    ids
}

/// **1-2. An agent's placement is marked and a person's move is not; the state names the same ids.**
#[test]
fn an_agents_change_is_marked_and_a_persons_is_not() {
    let mut app = editor("authorship");
    let (a, b) = (id_at(&app, (2.5, 2.5)), id_at(&app, (5.5, 5.5)));

    // **An agent adds a placement**, through the agent's own door.
    let added = apply(&mut app, "placement_add", json!({"piece": "bed", "at": [-4.0, -4.0]}));
    assert_eq!(added["outcome"], json!("applied"), "{added}");
    app.update();
    let placed = id_at(&app, (-4.0, -4.0));

    // **And a person moves another.**
    move_as_a_person(&mut app, &b, (6.5, 6.5));

    assert_eq!(
        marked(&app),
        vec![placed.clone()],
        "the marked set is not exactly the Night Shift's placement; a piece is `{a}`, `{b}`, the agent's is `{placed}`"
    );
    assert_eq!(
        marked_in_the_state(&mut app),
        vec![placed.clone()],
        "blueprint_state.attention.marked does not name what the gizmo underlines, so an agent cannot read what the person has not seen"
    );
}

/// **3. A person's own later edit of the agent's piece clears its mark.**
#[test]
fn a_persons_later_edit_clears_the_mark() {
    let mut app = editor("cleared");
    let added = apply(&mut app, "placement_add", json!({"piece": "bed", "at": [-4.0, -4.0]}));
    assert_eq!(added["outcome"], json!("applied"), "{added}");
    app.update();
    let placed = id_at(&app, (-4.0, -4.0));
    assert_eq!(marked(&app), vec![placed.clone()], "the agent's placement is marked");

    move_as_a_person(&mut app, &placed, (-5.0, -5.0));

    assert!(
        marked(&app).is_empty(),
        "the person moved the agent's piece themselves and it is still marked: {:?}",
        marked(&app)
    );
    assert!(marked_in_the_state(&mut app).is_empty(), "the state still names it");
}

/// **5. A Look that lands on the piece clears its mark**, and the mark does not come back on the next
/// pass over a log that has not moved.
///
/// **The Look is the editor's own command**, run through the agent's door as its chord would run it
/// (`view.look_at_agent_change`): one route, so the mark's rule is not tested twice.
#[test]
fn a_look_that_lands_clears_the_mark() {
    let mut app = editor("looked");
    // **View ▸ Follow the agent off**, written where the editor reads it: with the follow on, the follow
    // has already framed the change and there is nothing left for a Look to land on, so the case would
    // prove nothing about Look.
    let settings = app.world().resource::<Project>().project_dir.join("editor.yaml");
    std::fs::write(&settings, "{version: 1, follow_agent: false}").expect("editor.yaml");
    // **The project index is what carries a settings edit to the running editor**, and it runs on its
    // own thread: the wait is real seconds, as `the_look_command_frames_the_change` waits.
    for _ in 0..HEARD_WITHIN.0 {
        if !app.world().resource::<bevy_dark_factory::settings::EditorSettings>().follow_agent {
            break;
        }
        app.update();
        std::thread::sleep(HEARD_PAUSE);
    }
    assert!(
        !app.world().resource::<bevy_dark_factory::settings::EditorSettings>().follow_agent,
        "the setting did not reach the running editor, so this would prove nothing about Look"
    );
    let added = apply(&mut app, "placement_add", json!({"piece": "bed", "at": [-4.0, -4.0]}));
    assert_eq!(added["outcome"], json!("applied"), "{added}");
    for _ in 0..4 {
        app.update();
    }
    let placed = id_at(&app, (-4.0, -4.0));
    assert_eq!(marked(&app), vec![placed.clone()], "the agent's placement is marked");

    let ran = call(&mut app, "blueprint/run_command", json!({"id": "view.look_at_agent_change"}));
    assert_eq!(ran["outcome"], json!("ran"), "the Look did not run: {ran}");
    for _ in 0..240 {
        app.update();
    }
    assert!(
        marked(&app).is_empty(),
        "the person looked at what the Night Shift did and the mark still stands: {:?}",
        marked(&app)
    );
    let read = marked_in_the_state(&mut app);
    assert!(read.is_empty(), "the state still names a piece the person has looked at: {read:?}");
}

/// **4. Nothing is a UI node**: `rects.art_share_net` is the same with and without marks.
#[test]
fn the_marks_change_no_rect() {
    let mut app = editor("rects");
    // **Before any mark exists**: the editor as it opens.
    let bare = call(&mut app, "blueprint/state", json!({}))["rects"].clone();
    let added = apply(&mut app, "placement_add", json!({"piece": "bed", "at": [-4.0, -4.0]}));
    assert_eq!(added["outcome"], json!("applied"), "{added}");
    app.update();
    assert!(!marked(&app).is_empty(), "nothing is marked, so this case would prove nothing");
    let marked_shot = call(&mut app, "blueprint/state", json!({}))["rects"].clone();

    assert_eq!(
        bare["art_share_net"], marked_shot["art_share_net"],
        "a mark moved the art's share of the window, so it is drawn as a node: bare {bare}, marked {marked_shot}"
    );
    assert_eq!(
        bare["viewport"], marked_shot["viewport"],
        "a mark changed the viewport's rect: bare {bare}, marked {marked_shot}"
    );
}
