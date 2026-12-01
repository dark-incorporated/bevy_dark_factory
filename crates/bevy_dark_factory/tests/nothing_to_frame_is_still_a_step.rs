//! **A change with nothing to frame is still counted, still walked, and the cursor still passes it**
//! (NS-16, #724).
//!
//! The Proposal's rule is "a change with nothing to frame (terrain, carve, style) is named in the cue for
//! one step, and the watermark passes it". This file holds that rule for a real change of that kind: an
//! agent's `kit_set_authoring`, whose `shows` is a page and never a box on the map, must
//!
//! 1. be **counted** by the cue (`1 change since you looked`), not dropped because no camera can land on
//!    it;
//! 2. be **named** in the cue for the step a Look takes, in the log's own words;
//! 3. have its `seq` **passed by the cursor**, so the count falls and the cue goes — a press is one step
//!    forward, not a step that never moves.
//!
//! A terrain stroke, a carve and a style page are the same shape; `kit_set_authoring` is used here
//! because it is registered in every build and writes its own file, so the test does not need a feature
//! turned on. It fails before the change: the count was filtered to the changes a camera can frame, so a
//! change of this shape was invisible to the cue and no press could ever clear it.
//!
//! Research, quoted in the series' tracking issue (#730): a peripheral display that reports change is
//! worth more than one that only reports state (Matthews 2006, `10.1145/1142405.1142457`), and a person
//! working alongside an agent misses that agent's work without workspace awareness (Gutwin and Greenberg
//! 2002, `10.1023/a:1021271517844`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::follow::{FOLLOW_IDLE_S, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::looked::Looked;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

/// **A project with two bound kits**, the second named by its own namespace, so `kit_set_authoring` has
/// somewhere to move authoring *to* and is a real change (switching to the kit already authoring is
/// refused as "nothing was changed", which is a different test's subject).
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
    // **The follow is paused**, so the chord and the cue's Look are the only things that move anything:
    // the follow's own drain would lower the count without a press, which is right for the editor and
    // wrong for a test measuring the press.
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

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **The drawn words**, read off the one chip node's `Text` child, as a person sees them — not the
/// resource's sentence. A cue that wrote its words to the node and not the child would pass the resource
/// check and show nothing (the defect #723's review fixed).
fn drawn(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    let node = q.iter(world).next()?;
    let kids = world.entity(node).get::<Children>()?.to_vec();
    for kid in kids {
        if let Some(text) = world.entity(kid).get::<Text>() {
            return Some(text.0.clone());
        }
    }
    Some(String::new())
}

/// **The person's Look chord**: Shift+Cmd/Ctrl+L, pressed and released, one frame each.
fn press_the_look_chord(app: &mut App) {
    let chord = [bevy_dark_factory::keys::MOD_KEYS[0], KeyCode::ShiftLeft, KeyCode::KeyL];
    for key in chord {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: key,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: bevy::input::ButtonState::Pressed,
            text: None,
            window: Entity::PLACEHOLDER,
            repeat: false,
        });
    }
    app.update();
    for key in chord {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: key,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: bevy::input::ButtonState::Released,
            text: None,
            window: Entity::PLACEHOLDER,
            repeat: false,
        });
    }
    app.update();
}

#[test]
fn a_change_with_no_box_is_counted_named_for_one_step_and_the_cursor_passes_it() {
    let (root, data) = room("no_box_step");
    let mut app = editor(&root, &data);
    assert_eq!(app.world().resource::<Looked>().seq(), 0, "nothing has been looked at yet");

    // **An agent's change with no box on the map**: `kit_set_authoring` writes `kits.yaml`, and its `shows`
    // is the project chooser's kit list, so `follow::request_of` answers `None` for it. It is a real
    // change in the log, of the shape terrain, a carve and a style page share.
    let answer = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({
            "operation": "kit_set_authoring",
            "parameters": {"kit": "other"},
            "dry_run": false,
        }),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }

    // **Counted**, not dropped for want of a box.
    let counting = drawn(&mut app).unwrap_or_else(|| panic!("the cue says nothing after a change the person has not been shown"));
    assert_eq!(counting, "1 change since you looked — Look", "a change with nothing to frame is still a change");

    // **Named for the one step a press takes**, in the log's own words, and the cursor passes it.
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(FRAME * 4.0) {
        app.update();
    }
    let named = drawn(&mut app).unwrap_or_else(|| panic!("the press neither framed nor named the change"));
    assert!(
        named.starts_with("kit_set_authoring"),
        "the step does not name the change in the log's own words: {named:?}"
    );
    assert!(named.ends_with("— Look"), "the step keeps the Look affordance for the next press: {named:?}");
    assert_eq!(
        app.world().resource::<Looked>().seq(),
        1,
        "the cursor did not pass the change, so the next press would land on it for ever"
    );

    // **The count is gone**, because the one change is now past the cursor and the step's name is spent on
    // the next press.
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(FRAME * 4.0) {
        app.update();
    }
    assert!(
        drawn(&mut app).is_none(),
        "after the one change is passed, the cue still says {:?}",
        drawn(&mut app)
    );
    assert_eq!(app.world().resource::<Looked>().seq(), 1, "nothing else was counted, so the cursor stays");
}

/// **A framed change and an unframed one in the same walk**: the press takes them one at a time, oldest
/// first, whichever kind comes next — a piece (framed) then a change with no box (named), and both pass
/// the cursor. That is what makes a press "one step" rather than "one press per kind of change".
#[test]
fn a_piece_then_a_change_with_no_box_are_two_steps_in_the_order_the_agent_made_them() {
    let (root, data) = room("mixed_steps");
    let mut app = editor(&root, &data);

    let piece = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": [10.0, 10.0]}, "dry_run": false}),
    );
    assert_eq!(piece["outcome"], "applied", "{piece}");
    let no_box = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({
            "operation": "kit_set_authoring",
            "parameters": {"kit": "other"},
            "dry_run": false,
        }),
    );
    assert_eq!(no_box["outcome"], "applied", "{no_box}");
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert_eq!(drawn(&mut app).as_deref(), Some("2 changes since you looked — Look"));

    // **The oldest is the piece**: the press frames it, and the cursor moves past it.
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(1.0) {
        app.update();
    }
    assert_eq!(app.world().resource::<Looked>().seq(), 1, "the first press did not pass the piece");
    assert_eq!(drawn(&mut app).as_deref(), Some("1 change since you looked — Look"));

    // **Then the change with no box**: named, and the cursor passes it.
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(FRAME * 4.0) {
        app.update();
    }
    let named = drawn(&mut app).unwrap_or_else(|| panic!("the second press neither framed nor named anything"));
    assert!(named.starts_with("kit_set_authoring"), "the second step does not name the change: {named:?}");
    assert_eq!(app.world().resource::<Looked>().seq(), 2);
}
