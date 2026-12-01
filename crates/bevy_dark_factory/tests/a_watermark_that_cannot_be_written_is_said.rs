//! **A watermark that cannot be written is said on the status line, once, in the session's own words**
//! (NS-16, #724).
//!
//! `looked.yaml` lives in the project's session directory, which a person can make read-only, or which can
//! be full. Before this, a failed write was a `debug!` and nothing else: the count silently became this
//! sitting's only, and nothing told the person their "since you looked" would start again next launch. Its
//! sibling, `session.rs`, reports its own failed write as `NOT SAVED: your open tabs: {e}` on the status
//! line, so this is one shape for one class of failure:
//!
//!     NOT SAVED: what you have looked at: {e}
//!
//! **The failure is made by the path, not by permissions**: the session store is pointed at a directory
//! whose own parent is a *file*, so `create_dir_all` fails for every user including root, and the test does
//! not depend on the `chmod` a root-run CI would ignore.

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::harness;
use bevy_dark_factory::looked::Looked;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

#[test]
fn a_watermark_that_cannot_be_written_is_a_status_problem_and_is_said_once() {
    let root = fixtures::Fixture::new(&format!("watermark_not_saved_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .build("m");

    // **A store whose parent is a file**, so the directory the watermark goes in cannot be made: the one
    // failure a test can cause without depending on the user it runs as.
    let blocker = root.join(format!("a_file_{}", std::process::id()));
    std::fs::write(&blocker, b"not a directory").unwrap_or_else(|e| panic!("{e}"));
    let store: PathBuf = blocker.join("data");

    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    app.insert_resource(SessionStore(store.clone()));
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }

    // **An agent's change**, and the follow lands on it (it is on by default here), which moves the cursor
    // and therefore asks for a write into the directory that cannot be made.
    let answer = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": [12.0, 12.0]}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    for _ in 0..frames_of(2.0) {
        app.update();
    }
    assert!(app.world().resource::<Looked>().seq() > 0, "the cursor never moved, so no write was asked for");

    // **Said, in the sibling's shape**, naming what could not be written and why.
    let problems: Vec<String> = app.world().resource::<EditorState>().status.problems().iter().map(|p| p.text.clone()).collect();
    assert!(
        problems.iter().any(|t| t.starts_with("NOT SAVED: what you have looked at:")),
        "a failed watermark write said nothing on the status line; the problems were {problems:#?}"
    );

    // **Once**, not once a frame: the attempt moves `written`, so a later frame has nothing to write and
    // raises nothing further.
    let raised = app.world().resource::<EditorState>().status.raised();
    for _ in 0..frames_of(2.0) {
        app.update();
    }
    assert_eq!(
        app.world().resource::<EditorState>().status.raised(),
        raised,
        "the failed write is said again on a later frame, which is a wall of the same problem"
    );
}
