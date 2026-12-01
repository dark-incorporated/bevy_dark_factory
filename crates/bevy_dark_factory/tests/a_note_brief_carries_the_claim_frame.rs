//! **The brief's `before` picture is the one the turn ledger took at the claim** (#715 review, item 2).
//!
//! `open_turn_before` matched only `Slot::Settled`, and an open turn's slot is always `Slot::Asked(..)` until the
//! hand-back moves it into a finishing draft. So `before` was null on every note, while `guide.md` told the agent
//! to read the frame it was shown there. A landed picture sits in the ledger's `landed` map, keyed by its ticket
//! (`deliver_shot`), until a draft takes it, so the open turn reads it from there.
//!
//! What this proves: after the readback has landed, the brief carries the picture under `before`; before it
//! lands, `null`, which is the honest answer rather than a guess.
//!
//! DOIs this test stands on:
//! - 10.48550/arxiv.2404.17672 (Huang et al. 2024), p3 l24: a vision-aware edit generator works from a picture of
//!   the state, which is what the ledger's before picture is.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy_dark_factory::harness;
use bevy_dark_factory::turn_ledger::{LabelsDir, ShotImage, TurnLedger};
use serde_json::Value;

use crate::fixtures;

/// One frame of the test clock, seconds: the same duration the turn tests step, so the ledger's own frames move.
const FRAME: f32 = 1.0 / 60.0;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(tag).descriptor("site/wall", "alpha").side(64.0).place_as("the-wall", "site/wall", (2.0, 2.0)).build("m");
    let labels = std::env::temp_dir().join(format!("brief_before_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&labels);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    // **Collecting**, which is off by default in a headless editor: a turn is only opened, and a before picture
    // only asked for, when a folder is named and the setting is on.
    app.insert_resource(LabelsDir(labels));
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered")
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

#[test]
fn the_brief_carries_the_frame_the_claim_was_shown() {
    let mut app = editor(&format!("before_{}", std::process::id()));
    let added = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "note_add", "parameters": {"anchors": [{"subject": {"placement": "the-wall"}, "role": "change"}], "text": "tidy the wall"}, "dry_run": false}),
    );
    assert_eq!(added["outcome"], "applied", "the note was left: {added}");
    call(&mut app, "blueprint/operation_apply", serde_json::json!({"operation": "note_send", "parameters": {}, "dry_run": false}));
    // **The claim is the agent's first write of the turn**, so it asks for the before picture. The note's id is read
    // from the sent list rather than guessed, because the id is minted when it is left.
    let listed = call(&mut app, "blueprint/state", serde_json::json!({}));
    let id = listed["notes"]["sent"]
        .as_array()
        .and_then(|list| list.first())
        .and_then(|n| n["id"].as_str())
        .unwrap_or_else(|| panic!("the note is sent: {listed}"))
        .to_owned();
    let claimed = call(&mut app, "blueprint/operation_apply", serde_json::json!({"operation": "note_claim", "parameters": {"id": id, "agent": "omp", "at": 1000}, "dry_run": false}));
    assert_eq!(claimed["outcome"], "applied", "the claim applied: {claimed}");
    let tickets = app.world().resource::<TurnLedger>().pending_shots();
    assert_eq!(tickets.len(), 1, "the claim asked the ledger for one picture");

    // **Before the readback lands**, the brief says null rather than guessing at what the picture will hold.
    let early = call(&mut app, "blueprint/state", serde_json::json!({"note": id}));
    assert!(early["notes"]["brief"]["before"].is_null(), "before the picture lands, before is null: {early}");

    // **Play the renderer**: a picture for the ticket the ledger is waiting on, which is the door the running
    // editor's readback uses.
    let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| (i as u8).wrapping_mul(3).wrapping_add(7)).collect();
    assert!(
        app.world_mut().resource_mut::<TurnLedger>().deliver_shot(tickets[0], Ok(ShotImage { width: 4, height: 4, rgba })),
        "the ticket was one the ledger asked for"
    );

    let landed = call(&mut app, "blueprint/state", serde_json::json!({"note": id}));
    let before = &landed["notes"]["brief"]["before"];
    let image = &before["image"];
    assert!(image.is_object(), "once the picture has landed, before carries it: {landed}");
    let path = before["path"].as_str().unwrap_or_else(|| panic!("the picture is named by its file, which an agent can open: {before}"));
    assert!(std::path::Path::new(path).is_file(), "and the file is there: {path}");
    assert!(image["sha256"].as_str().is_some_and(|s| s.len() == 64), "and by its digest: {before}");
    assert!(image["bytes"].as_u64().is_some_and(|b| b > 0), "and by its size on disk: {before}");
}
