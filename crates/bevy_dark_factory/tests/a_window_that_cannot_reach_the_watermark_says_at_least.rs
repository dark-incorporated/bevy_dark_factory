//! **A tail that does not reach back to the watermark says `at least N`** (NS-16, #724).
//!
//! The count is read from the log's last `TAIL_BYTES` (64 KiB). A person who has looked at nothing on a
//! project with a very long log has more unseen changes behind that window than it can count, so the cue
//! must say a floor rather than a number it does not have: `at least 40 changes since you looked — Look`.
//!
//! The raw reader's `complete: false` was tested; the words were not, so `LookChip::since(n, true)` could
//! have been dropped or written as a number and nothing would have failed. This reads the drawn chip.
//!
//! Research, quoted in the series' tracking issue (#730): task-relevant information plus change detection is
//! what a glanceable display is worth (Matthews 2006, `10.1145/1142405.1142457`), and a report that
//! understates what the other party did makes a person miss it (Gutwin and Greenberg 2002,
//! `10.1023/a:1021271517844`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::agent_view::TAIL_BYTES;
use bevy_dark_factory::follow::LookChipNode;
use bevy_dark_factory::harness;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> (PathBuf, PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .build("m");
    let data = root.join(format!("data_{}", std::process::id()));
    (root, data)
}

fn editor(root: &std::path::Path, data: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    app.insert_resource(SessionStore(data.to_owned()));
    let settings = data.join("settings.yaml");
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(settings.clone()));
    bevy_dark_factory::setting_catalogue::write_key(
        &settings,
        "follow_agent",
        Some(bevy_dark_factory::setting_catalogue::Value::On(false)),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn drawn(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let node = {
        let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
        q.iter(world).next()?
    };
    let kids = world.entity(node).get::<Children>()?.to_vec();
    for kid in kids {
        if let Some(text) = world.entity(kid).get::<Text>() {
            return Some(text.0.clone());
        }
    }
    Some(String::new())
}

#[test]
fn a_window_that_cannot_reach_the_watermark_says_at_least() {
    let (root, data) = room("at_least_floor");
    // **The log is written before the editor opens**, so the first count it draws is already past the
    // window: more than `TAIL_BYTES` of agent lines, with the watermark at zero (nothing looked at).
    let oplog = root.join("assets/blueprint/oplog.jsonl");
    std::fs::create_dir_all(oplog.parent().expect("a path")).unwrap_or_else(|e| panic!("{e}"));
    let mut lines = String::new();
    let mut seq = 0u64;
    while (lines.len() as u64) <= TAIL_BYTES * 2 {
        lines.push_str(&format!(
            "{{\"version\":1,\"seq\":{seq},\"operation_id\":\"op{seq}\",\"at\":\"2026-12-01T00:00:00Z\",\"source\":\"agent\",\"session\":\"s\",\"op\":\"placement_add\",\"params\":{{\"piece\":\"site/wall\",\"at\":[1.0,1.0]}},\"outcome\":\"applied\",\"result\":\"the Night Shift placed site/wall at (1.00, 1.00)\"}}\n"
        ));
        seq += 1;
    }
    let written = seq;
    std::fs::write(&oplog, lines).unwrap_or_else(|e| panic!("{e}"));

    let mut app = editor(&root, &data);
    for _ in 0..frames_of(0.5) {
        app.update();
    }
    let said = drawn(&mut app).unwrap_or_else(|| panic!("the cue says nothing over a log longer than its window"));
    assert!(
        said.starts_with("at least ") && said.contains(" changes since you looked — Look"),
        "a read that cannot reach the watermark must say a floor, not a number the window does not hold: {said:?}"
    );
    let floor: usize = said
        .trim_start_matches("at least ")
        .split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("the floor is a number: {said:?}"));
    assert!(floor > 0 && floor < written as usize, "the floor is the window's own count, below the log's {written}: {said:?}");
}
