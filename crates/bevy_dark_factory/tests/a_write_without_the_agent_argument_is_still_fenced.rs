//! **A write an agent makes while it holds a note is fenced by the lease, not by a field it can leave
//! out** (#706).
//!
//! Before this, `fence_refusal` ran only when the apply carried an optional `agent` name, so an agent
//! that omitted the field wrote anywhere on the map: the fence was the caller's own claim about itself,
//! and a claim omitted is a claim not made. The name now comes from the note the agent holds on the open
//! map, so a write cannot escape the fence by forgetting a field.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1109/vr59515.2025.00045 (Chen et al. 2025), p5 l178: "change book to purple, but the system changed
//!   all the books" — a word that widens the pointer past the thing pointed at is the failure.
//! - 10.1145/302979.303030 (Horvitz 1999), p1 l29: "Agents should employ models of the attention of users
//!   and consider the costs and benefits of deferring action" — an agent should ask, or hold, on ground
//!   it was not given.

use bevy::prelude::*;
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

fn map_bytes(app: &App) -> Vec<u8> {
    let path = app.world().resource::<bevy_dark_factory::project::OpenMap>().map_path.clone();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

#[test]
fn a_write_without_the_agent_argument_is_still_fenced() {
    let mut app = editor("fenced_without_agent");
    // The person writes a note on the ground 0,0..2,2 m and sends it; the agent claims it under its
    // name. **A rectangle of ground is one Change anchor in map metres** (#705), which is the cells it covers.
    let anchor = json!({"anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 2.0, 2.0]}}, "role": "change"}], "text": "tidy the wall"});
    assert_eq!(apply(&mut app, "note_add", anchor).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));

    // **The write names no agent and reaches ten cells past the note**, which the lease fences.
    let bytes = map_bytes(&app);
    let placed = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [10.5, 10.5]}));
    assert_eq!(placed["outcome"], "refused", "the lease fences a write that names no agent: {placed}");
    assert!(placed["refusal"].as_str().is_some_and(|why| why.contains("note n1")), "the refusal names the note: {placed}");
    assert_eq!(map_bytes(&app), bytes, "the map file is byte for byte what it was");

    // **The same write inside the note's reach applies**, so the fence narrowed rather than closed.
    let inside = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [0.5, 0.5]}));
    assert_eq!(inside["outcome"], "applied", "inside the note's reach the write goes ahead: {inside}");
}

/// **Every name the fence refuses to try is an operation this editor registers.** `UNTRIALLED` says a
/// write the trial cannot measure is refused rather than waved through, so a name that no longer
/// exists silently stops protecting anything: the list has to keep step with the registry.
#[test]
fn every_untrialled_name_is_a_registered_operation() {
    let known: Vec<&str> = bevy_dark_factory::ops::registry().iter().map(|op| op.name()).collect();
    let stale: Vec<&str> = bevy_dark_factory::ops_notes::untrialled()
        .iter()
        .copied()
        .filter(|name| !known.contains(name))
        .collect();
    assert!(stale.is_empty(), "UNTRIALLED names operations this build does not register: {stale:?}");
}
