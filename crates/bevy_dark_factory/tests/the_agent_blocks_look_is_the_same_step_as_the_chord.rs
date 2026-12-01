//! **The AGENT block's Look is the same step as the chord's** (NS-16, #724).
//!
//! Every Look went through `follow::look_at_what_is_unseen` except the block's: its button called
//! `Following::look_now` on its own, so after a press named a change with nothing on the map to frame, the
//! name stood until the chip or the chord was pressed — and a change the agent made afterwards was not
//! reported meanwhile, because `follow_the_chip` gives the named step priority over the count. Three buttons
//! saying "show me" is one act; this file holds the block's to the same walk.
//!
//! The block's Look now carries `night_shift::AgentLookButton` and `follow::look_at_the_change` answers it,
//! so a press there is one step forward exactly as the chip's is.
//!
//! Research, quoted in the series' tracking issue (#730): a peripheral display's report of change is what a
//! person working alongside an agent misses without it (Matthews 2006, `10.1145/1142405.1142457`; Gutwin and
//! Greenberg 2002, `10.1023/a:1021271517844`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::follow::{FOLLOW_IDLE_S, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::looked::Looked;
use bevy_dark_factory::night_shift::AgentLookButton;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

/// **A project with a second bound kit**, so `kit_set_authoring` has somewhere to move authoring to and is a
/// real change whose `shows` is a page rather than a box — the change a Look must name for one step.
fn room(tag: &str) -> (PathBuf, PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .kit("other", "second", &["second/plank"])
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
    // **The follow is paused**, so nothing but a Look press moves the cursor.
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
    // **The AGENT block, opened by its own menu row**, which is the block a person has: the observer that
    // spawns it answers View ▸ Show agent.
    let row = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<bevy_dark_factory::night_shift::NightShiftItem>>();
        q.iter(world).next().expect("the View menu has a Show agent row")
    };
    app.world_mut().trigger(bevy_gooey::ValueChange { source: row, value: true, is_final: true });
    for _ in 0..frames_of(0.3) {
        app.update();
    }
    app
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

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) -> serde_json::Value {
    call(app, "blueprint/operation_apply", serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// **The drawn words**, off the one chip node's `Text` child — what a person reads.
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

fn the_blocks_look(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<AgentLookButton>>()
        .iter(world)
        .next()
        .expect("the AGENT block draws its Look button")
}

fn press(app: &mut App, button: Entity) {
    app.world_mut().trigger(bevy_gooey::Activate { entity: button });
    for _ in 0..frames_of(FRAME * 6.0) {
        app.update();
    }
}

#[test]
fn the_blocks_look_takes_the_named_step_down_and_the_next_change_counts() {
    let (root, data) = room("agent_block_look_step");
    let mut app = editor(&root, &data);
    let look = the_blocks_look(&mut app);

    // **A change with nothing on the map to frame**: a kit binding's `shows` is a page.
    assert_eq!(
        apply(&mut app, "kit_set_authoring", serde_json::json!({"kit": "other"})).get("outcome"),
        Some(&serde_json::json!("applied"))
    );
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert_eq!(drawn(&mut app).as_deref(), Some("1 change since you looked — Look"));

    // **The block's Look is one step**: it names the change for that step, as the chord does.
    press(&mut app, look);
    let named = drawn(&mut app).unwrap_or_else(|| panic!("the block's Look neither framed nor named the change"));
    assert!(named.starts_with("kit_set_authoring"), "the block's Look does not name an unframed change: {named:?}");
    assert_eq!(app.world().resource::<Looked>().seq(), 1, "the block's Look did not pass the change");

    // **A change the agent makes afterwards is reported**, because the next press is the one that takes the
    // name down: the count is not held behind a name left standing by a button nobody pressed again.
    assert_eq!(
        apply(&mut app, "kit_set_authoring", serde_json::json!({"kit": "furniture"})).get("outcome"),
        Some(&serde_json::json!("applied"))
    );
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    let look_again = the_blocks_look(&mut app);
    press(&mut app, look_again);
    let after = drawn(&mut app);
    assert!(
        after.as_deref() != Some(named.as_str()),
        "the block's Look left the first step's name standing, so the change after it is unreported: {after:?}"
    );
    assert_eq!(app.world().resource::<Looked>().seq(), 2, "the second press did not pass the second change");
}
