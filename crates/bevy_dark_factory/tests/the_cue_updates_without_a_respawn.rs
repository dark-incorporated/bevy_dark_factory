//! **The cue's words follow while it stays in one state** (NS-15, #723; director's review of #723, item 1).
//!
//! The first version wrote the sentence onto the node that carries `LookChipNode`, which holds no `Text`
//! — the words are a child, because the row also holds the state's buttons. So a cue that stayed in one
//! state kept its first sentence for ever: a second refused write still read `Refused: 1 write while
//! paused`, and a Changed cue that gained a queued change never said how many changes wait.
//!
//! The acceptance test only read the words after a spawn, which is why the defect passed it. These read
//! the **drawn** `Text`, found through `ChildOf` from the cue's root, and never respawn in between.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::follow::{Cue, HideRefusalButton, LookChip, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::PauseItem;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (8.5, 8.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **The cue's root**, when it stands.
fn cue(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    let found: Vec<Entity> = q.iter(world).collect();
    assert!(found.len() <= 1, "the window holds {} Night Shift cues, and there is to be one", found.len());
    found.first().copied()
}

/// **The words actually drawn under the cue**, found through `ChildOf` — what the person reads, rather
/// than the sentence in the resource that feeds it.
fn drawn(app: &mut App, root: Entity) -> Option<String> {
    let world = app.world_mut();
    let mut q = world.query::<(&Text, &ChildOf)>();
    q.iter(world).find(|(_, parent)| parent.parent() == root).map(|(text, _)| text.0.clone())
}

/// **An agent's change on the map, through the BRP method**: that handler is where the follow request is
/// raised (`dispatch` never raises one, or a person's own key would move the camera).
fn agent_add(app: &mut App, at: [f32; 2]) {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": at}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

fn pause(app: &mut App, on: bool) {
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<PauseItem>>().single(world).expect("the View menu carries one Pause agent writes row")
    };
    app.world_mut().commands().trigger(bevy_gooey::ValueChange { source: row, value: on, is_final: true });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

/// **An agent's write, refused by the pause.**
fn refused_write(app: &mut App, at: [f32; 2]) -> serde_json::Value {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": at}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "refused", "{answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    answer
}

#[test]
fn a_second_refusal_rewrites_the_cue_where_it_stands() {
    let root = room("cue_words_refused");
    let mut app = editor(&root);
    pause(&mut app, true);
    refused_write(&mut app, [20.0, 20.0]);
    let first = cue(&mut app).expect("the first refusal puts the cue up");
    assert_eq!(drawn(&mut app, first).as_deref(), Some("Refused: 1 write while paused"), "the first refusal's words");

    // **The second refusal keeps the Refused state**, so the cue is the same node — and its words must
    // follow it. A cue written only on spawn still reads `Refused: 1 write while paused`.
    refused_write(&mut app, [22.0, 22.0]);
    let second = cue(&mut app).expect("the cue is still up");
    assert_eq!(second, first, "the test needs the cue to stay the one node so the words are the only thing that can move");
    assert_eq!(
        drawn(&mut app, second).as_deref(),
        Some("Refused: 2 writes while paused"),
        "the drawn words did not follow the second refusal"
    );
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::Refused, "the state is still Refused");
}

#[test]
fn a_queued_change_rewrites_the_cues_counted_words() {
    let root = room("cue_words_changed");
    let mut app = editor(&root);
    // **The person is holding the view**, so each change waits in the queue and the cue names it.
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    agent_add(&mut app, [12.0, 12.0]);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    let first = cue(&mut app).expect("a held change puts the cue up");
    let before = drawn(&mut app, first).expect("the cue draws its sentence");
    assert_eq!(before, "1 change since you looked — Look", "one change waiting names the count: {before:?}");

    // **A second change arrives behind it**: same state, same node, and the words must say how many wait.
    agent_add(&mut app, [14.0, 12.0]);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    let second = cue(&mut app).expect("the cue is still up");
    assert_eq!(second, first, "the test needs one node across both changes");
    let after = drawn(&mut app, second).expect("the cue draws its sentence");
    assert_eq!(
        after, "2 changes since you looked — Look",
        "the drawn words did not follow the second change: {after:?}"
    );
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::Changed, "the state is still Changed");
}

#[test]
fn hide_takes_the_refused_cue_away() {
    let root = room("cue_hide");
    let mut app = editor(&root);
    pause(&mut app, true);
    refused_write(&mut app, [20.0, 20.0]);
    let shown = cue(&mut app).expect("the refusal puts the cue up");
    let hide = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<HideRefusalButton>>();
        q.iter(world).next().expect("the Refused state carries a Hide button")
    };
    assert_ne!(hide, shown, "Hide is a button inside the cue");
    app.world_mut().trigger(bevy_gooey::Activate { entity: hide });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(cue(&mut app), None, "Hide did not put the cue away: {:?}", app.world().resource::<LookChip>().sentence());
}
