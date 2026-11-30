//! **`blueprint_state` says when the agent's writes are paused, and how many were refused** (NS-09, #721).
//!
//! **An agent learned its writes were off only by being refused**, and nothing it could read counted the
//! refusals — so it could not tell "the person paused me one call ago" from "I have been refused every
//! call for ten minutes". Yang et al. 2024 (10.48550/arxiv.2405.15793) state the rule this closes: the
//! interface's feedback should be informative but concise. Horvitz 1999 (10.1145/302979.303030) is the
//! other half — an agent considers the cost of deferring, which it can only weigh if it can see that
//! the person asked it to wait.
//!
//! **The pause stays a person's switch.** Nothing here turns it on through an operation or a command;
//! it is the View ▸ Pause agent writes row, and the refusals are those two writes.

use bevy::prelude::*;
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::PauseItem;
use serde_json::{Value, json};
use bevy_gooey::ValueChange;

use crate::fixtures;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{name}{}", std::process::id()))
        .descriptor("table", "alpha")
        .place_as("table@0", "table", (6.0, 6.0))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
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
    let answer = app
        .world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"));
    for _ in 0..3 {
        app.update();
    }
    answer
}

/// The `agent_writes` section of the state, as an agent reads it.
fn agent_writes(app: &mut App) -> Value {
    let state = call(app, "blueprint/state", json!({}));
    state
        .get("agent_writes")
        .cloned()
        .unwrap_or_else(|| panic!("the state has no `agent_writes` key: {state}"))
}

/// The person chose View ▸ Pause agent writes (or chose it again).
fn pause(app: &mut App, on: bool) {
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<PauseItem>>().single(world).expect("the View menu carries one Pause agent writes row")
    };
    app.world_mut().commands().trigger(ValueChange { source: row, value: on, is_final: true });
    for _ in 0..4 {
        app.update();
    }
}

/// An agent's write, refused while the pause is on.
fn write(app: &mut App, at: (f32, f32)) -> Value {
    call(
        app,
        "blueprint/operation_apply",
        json!({"operation": "placement_add", "parameters": {"piece": "table", "at": [at.0, at.1]}, "dry_run": false}),
    )
}

#[test]
fn the_state_says_agent_writes_are_paused_and_counts_what_it_refused() {
    let mut app = editor("agent_writes_state");

    // **At start**: unpaused, and nothing refused.
    assert_eq!(
        agent_writes(&mut app),
        json!({"paused": false, "refused": 0}),
        "a fresh editor's writes are not paused and nothing has been refused"
    );

    // **Two refused writes while it is on** are two, and the state says so before either is retried.
    pause(&mut app, true);
    let first = write(&mut app, (2.0, 2.0));
    assert_eq!(first["outcome"], "refused", "{first}");
    assert_eq!(agent_writes(&mut app), json!({"paused": true, "refused": 1}), "one refusal is counted");
    let second = write(&mut app, (3.0, 3.0));
    assert_eq!(second["outcome"], "refused", "{second}");
    assert_eq!(agent_writes(&mut app), json!({"paused": true, "refused": 2}), "two refusals are two");

    // **Off and on again**: the count belongs to this pause, not to the session, so it starts at nothing.
    pause(&mut app, false);
    assert_eq!(agent_writes(&mut app), json!({"paused": false, "refused": 2}), "off, the count is what that pause refused");
    pause(&mut app, true);
    assert_eq!(
        agent_writes(&mut app),
        json!({"paused": true, "refused": 0}),
        "the pause turned on again counts its own refusals, so the person's new request reads as new"
    );
}
