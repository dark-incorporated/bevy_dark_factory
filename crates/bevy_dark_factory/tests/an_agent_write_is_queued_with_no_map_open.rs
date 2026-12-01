//! **An agent's write is queued for its after-edit checks on every workspace, not only on Map** (#714
//! review, round four).
//!
//! `OpenMap` exists only on the Map door (`args.rs`: `open_map` is `Some` only when the workspace is
//! `Workspace::Map`). A `queue_after_edit` that required one — the shape a guard written as
//! `let (Some(project), Some(open)) = .. else { return }` takes — quietly stopped owing checks for every
//! agent operation applied from any other door: the Kit workspace, the Agent workspace, a game's own.
//!
//! This is that case, made as small as it can be: the editor's `OpenMap` is taken away exactly as a door
//! that is not Map leaves it, an agent's write is applied through the bridge (which is the only way a line
//! is stamped `agent`), and the queue is read. With no map the write must still be owed; and with the
//! window opened it must still be judged, which is what proves the declaration machinery does not quietly
//! depend on a map either.
//!
//! Research: Yen et al. 2025, 10.1145/3706598.3713822 — a check that never runs is a check nobody
//! benefits from, whatever the reason it was skipped.

use bevy::prelude::*;
use bevy_dark_factory::after_edit::{AfterEditQueue, SHOT_FRAMES};
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("nsdeclare_nomap_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("crate", "alpha")
        .build("m");
    let checks = "version: 1\nchecks:\n- name: floating\n  question: Is any piece in the close-up floating?\n  images: []\n  facts: true\n  threshold: 0.7\n  after_edit: true\n  calibrations: []\n";
    std::fs::write(root.join("assets/blueprint/checks.yaml"), checks).expect("the project's checks");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.update();
    app
}

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get("blueprint/operation_apply").cloned() else {
        panic!("no blueprint/operation_apply");
    };
    let answer = app
        .world_mut()
        .run_system_with(id, Some(serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false})))
        .unwrap_or_else(|e| panic!("{operation}: {e:?}"))
        .unwrap_or_else(|e| panic!("{operation}: {e:?}"));
    assert_eq!(answer["outcome"], "applied", "{operation} did not apply: {answer}");
}

/// **Step frames until the queue has marked the log it can see**, which is what a running editor has after
/// its first look: everything written after this frame is owed its checks.
fn settle(app: &mut App) {
    for _ in 0..60 {
        app.update();
        if app.world().resource::<AfterEditQueue>().seen.is_some() {
            return;
        }
    }
    panic!("the queue never looked at the log");
}

/// **An agent write on a workspace with no map is still queued, and with the window opened it is judged.**
#[test]
fn an_agent_write_is_queued_on_a_workspace_that_has_no_map() {
    let mut app = editor("nochecks");
    // **A line first, so the queue's first look has a log to mark**, then `settle` takes the backlog as
    // history exactly as the editor's own opening does.
    // **A library write**: the kind of change a non-Map workspace is for, and one that needs no map.
    apply(&mut app, "piece_set_cells", serde_json::json!({"id": "crate", "cells": [[0, 0, 0], [1, 0, 0]], "solid": true}));
    settle(&mut app);
    for _ in 0..4 {
        app.update();
    }
    let _ = app.world_mut().resource_mut::<AfterEditQueue>().pending.drain(..).count();

    // **The door as `Opened::insert_into` makes it on `--workspace kit`**: the workspace resource is
    // replaced and `OpenMap` is removed, not left stale. This is the shape the sibling test holds the
    // editor to, so the state is the one a real non-Map session is in.
    {
        let world = app.world_mut();
        world.insert_resource(Workspace::Kit);
        world.remove_resource::<OpenMap>();
    }
    for _ in 0..8 {
        app.update();
    }
    assert!(app.world().get_resource::<OpenMap>().is_none(), "the fixture is the case at issue: no map is open");

    apply(&mut app, "piece_set_cells", serde_json::json!({"id": "crate", "cells": [[0, 0, 1], [1, 0, 1]], "solid": true}));
    let mut owed = false;
    for _ in 0..8 {
        app.update();
        owed = owed || app.world().resource::<AfterEditQueue>().pending.iter().any(|e| e.op == "piece_set_cells");
    }
    assert!(
        owed,
        "with no map open, an agent's write is still owed its checks: {:?}",
        app.world().resource::<AfterEditQueue>().pending
    );

    // **And it is judged**: the window is what `start_checks` waits for, and with it the queue drains.
    bevy_dark_factory::harness::install_a_primary_window(&mut app);
    let mut drained = false;
    for _ in 0..(SHOT_FRAMES as usize + 30) {
        app.update();
        if app.world().resource::<AfterEditQueue>().pending.is_empty() {
            drained = true;
            break;
        }
    }
    assert!(drained, "the run took the queue even with no map, so an unqueued write is the only way a check is lost");
}
