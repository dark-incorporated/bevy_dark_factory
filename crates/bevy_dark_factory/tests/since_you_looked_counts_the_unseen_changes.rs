//! **Since you looked**: the cue counts the agent's changes that the person has not been shown, and
//! three presses of the Look chord walk them oldest first (NS-16, #724).
//!
//! **The chip's queue cannot carry this count.** `a_persons_input_takes_the_camera_back` clears it on the
//! first frame of a gesture, so three pieces placed during a drag are three views the person is never
//! told about: the cue says nothing while the log holds three changes. The count therefore comes from
//! `oplog.jsonl` past a **watermark** (`looked.yaml`, beside the project's `session.yaml`), and the
//! watermark moves only when a Look **lands**.
//!
//! The three acceptance items, in order: three changes during a held drag are `3 changes since you
//! looked` within `FOLLOW_IDLE_S` of the release; three shifts of the Look chord frame them oldest first
//! and leave nothing counted; and one more change, then the app rebuilt on the same data directory, reads
//! `1 change since you looked` — the watermark survives the restart, not just the gesture.
//!
//! Research, quoted in the series' tracking issue (#730):
//! - 10.1145/1142405.1142457 (Matthews 2006, glanceable peripheral displays): "task-relevant information
//!   plus change detection adds slightly more benefit."
//! - 10.1023/a:1021271517844 (Gutwin and Greenberg 2002, workspace awareness): "without workspace
//!   awareness information, people will miss opportunities to collaborate."

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::follow::{FOLLOW_EASE_S, FOLLOW_IDLE_S, LookChip, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::looked::{self, Looked};
use bevy_dark_factory::night_shift::AgentPause;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

/// **A project, and a data directory of its own** for its `looked.yaml` and `session.yaml`: the same
/// directory across two apps is what the restart half needs.
struct Room {
    root: PathBuf,
    data: PathBuf,
}

fn room(tag: &str) -> Room {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .build("m");
    let data = root.join(format!("data_{}", std::process::id()));
    Room { root, data }
}

fn editor(room: &Room) -> App {
    let mut app = harness::build_headless(&room.root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    app.insert_resource(SessionStore(room.data.clone()));
    // **The follow is paused, so the chord is the only thing that moves the camera.** The follow would
    // otherwise drain its queue once the idle ran out, and then the count falls without a Look — which is
    // right for the editor and wrong for a test measuring the chord. `look_now` goes through whatever
    // this setting says, which is the rule the setting states for Look.
    let settings = room.data.join("settings.yaml");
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
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **An agent's change on the map**, through the BRP method: the handler that raises the follow.
fn agent_places(app: &mut App, at: [f32; 2]) {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": at}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
}

/// **The cue's words**, from the one resource the drawing reads, or `None` when nothing is up.
fn said(app: &App) -> Option<String> {
    app.world().resource::<LookChip>().sentence().map(str::to_owned)
}

fn cues(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    q.iter(world).count()
}

/// **The camera's focus**, which is what "framed a piece" reads: the piece's own centre.
fn focus(app: &App) -> Vec3 {
    app.world().resource::<bevy_dark_factory::view::Rig>().focus
}

/// **Where each placed piece stands**, by id, in map order: a Look frames one of these.
fn placed_centres(app: &App) -> Vec<Vec3> {
    let open = app.world().resource::<OpenMap>().clone();
    let project = app.world().resource::<bevy_dark_factory::project::Project>().clone();
    (0..open.map.placements.len())
        .filter_map(|index| bevy_dark_factory::editor::placement_bounds(&project, &open, index).map(|(centre, _)| centre))
        .collect()
}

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
fn three_changes_during_a_drag_are_three_since_you_looked_and_three_looks_clear_them() {
    let room = room("since_looked");
    let mut app = editor(&room);
    assert!(!app.world().resource::<AgentPause>().0, "the pause is off, so nothing here is a refusal");

    // **A drag held while the agent writes three pieces.** The gesture takes the chip's queue on its
    // first frame, which is the defect: three views are lost and the cue must still know.
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    let first = [10.0, 10.0];
    let second = [16.0, 10.0];
    let third = [22.0, 10.0];
    for at in [first, second, third] {
        agent_places(&mut app, at);
    }
    // **The person lets go**, and the idle wait runs out — what the issue's first item times.
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    let counting = said(&app).unwrap_or_else(|| panic!("the cue says nothing after three changes the person has not been shown"));
    assert_eq!(counting, "3 changes since you looked — Look", "the cue counts what the log holds after the watermark");
    assert_eq!(cues(&mut app), 1, "the count is one cue, not one per change");
    assert!(app.world().resource::<Looked>().seq() == 0, "nothing has been looked at yet, so the watermark is still zero");

    // **Three presses of the chord frame them oldest first**, and each lands its own watermark: the count
    // falls by exactly one per press, in the order the agent placed them.
    let centres = placed_centres(&app);
    assert_eq!(centres.len(), 3, "three pieces are on the map");
    let words = ["2 changes since you looked", "1 change since you looked"];
    let mut framed = Vec::new();
    for (press, left) in words.iter().enumerate() {
        press_the_look_chord(&mut app);
        for _ in 0..frames_of(FOLLOW_EASE_S + FRAME) {
            app.update();
        }
        framed.push(focus(&app));
        let said_now = said(&app).unwrap_or_default();
        assert!(
            said_now.starts_with(left),
            "after press {} the cue says {said_now:?}, not {left:?}",
            press + 1
        );
    }
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(FOLLOW_EASE_S + FRAME) {
        app.update();
    }
    framed.push(focus(&app));
    // **Oldest first**: each press lands on the next piece in the order the agent placed them.
    for (index, at) in framed.iter().enumerate() {
        let want = centres[index];
        assert!(
            (*at - want).length() < 1.0,
            "press {} framed {at:?}, not the {}th change (oldest first) at {want:?}",
            index + 1,
            index + 1
        );
    }
    assert!(said(&app).is_none(), "after three looks nothing is unseen, and the cue says nothing: {:?}", said(&app));
    assert_eq!(cues(&mut app), 0, "the cue goes when the count is zero");

    // **One more change, then the app rebuilt on the same data directory**: the watermark is on disk, so
    // the count is exactly one and not four.
    agent_places(&mut app, [28.0, 10.0]);
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    drop(app);

    let mut again = editor(&room);
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        again.update();
    }
    assert_eq!(
        said(&again).as_deref(),
        Some("1 change since you looked — Look"),
        "the watermark did not survive the rebuild, so a change the person saw is counted again"
    );
    assert_eq!(loaded_watermark(&room), Some(3), "the file holds the third change's seq: {:?}", loaded_watermark(&room));
}

/// **The watermark the project's `looked.yaml` holds**, read the way the editor reads it.
fn loaded_watermark(room: &Room) -> Option<u64> {
    let path = looked::path_for(&room.data, &room.root);
    if !path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let seq = text.lines().find_map(|line| line.trim().strip_prefix("seq:").map(|n| n.trim().to_owned()));
    seq.and_then(|n| n.parse().ok())
}
