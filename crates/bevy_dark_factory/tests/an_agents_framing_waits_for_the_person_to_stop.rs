//! **An agent's framing waits for the person's hands, and the state says whose hands they are**
//! (UX-30, #751, the viewport-first shell's idea I5).
//!
//! `blueprint/frame_view` used to move the camera in the answering call, so an agent could yank the
//! view out from under a drag, and `blueprint_state` published no camera, lock, selection or hands
//! value, so an agent could not tell that the person was working. Lehmann et al. 2026
//! (10.1145/3772318.3790648) measured what that costs: agent-initiated work was accepted far less
//! often than user-initiated work, and the authors name a presence indicator as their next step.
//! Fairy Cursor's participants asked for the closest published form of waiting — an agent that
//! "only follow[s] when the primary cursor pauses".
//!
//! **What is proved**
//!
//! 1. With a pan key held, `blueprint/frame_view {"target":"map"}` moves the rig by nothing and its
//!    answer says it deferred, naming the wait; `blueprint_state.attention.hands` reads
//!    `on_the_view`.
//! 2. Two seconds after the key is let go, the camera is at the framed focus: every corner of the map
//!    is inside the camera's own orthographic area, read the way the projection reads it, and
//!    `attention.hands` reads `still`.
//! 3. With no gesture the same call lands in the answering call, so the wait is never general.
//! 4. `attention` carries the camera, the lock, the selection, the hands and whether the chrome has
//!    receded.

use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::follow::FOLLOW_IDLE_S;
use bevy_dark_factory::harness;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::view::Rig;

use crate::fixtures;

/// **One frame of the test clock**, seconds: 60 Hz, so a count of frames is a count of the wait's own
/// seconds. A headless frame is about a millisecond of real time, so a loop counts frames only with
/// this clock behind it.
const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

/// **A 1120 m map with one piece near the middle**, so framing the whole map is plainly a move.
fn big_map(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("frame_waits_{tag}_{}", std::process::id()))
        .side(1120.0)
        .descriptor("floor", "alpha")
        .place("floor", (300.0, 200.0))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) =
        app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered, so an agent cannot reach it");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **A key the way a keyboard sends it.**
fn send(app: &mut App, key: KeyCode, state: ButtonState) {
    app.world_mut().write_message(KeyboardInput {
        key_code: key,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

fn rig(app: &App) -> (Vec3, f32) {
    let rig = app.world().resource::<Rig>();
    (rig.focus, rig.height)
}

/// **Where the camera is pointed**, so a wait that did nothing cannot pass for one that landed.
fn point_away(app: &mut App) {
    app.world_mut().resource_mut::<Rig>().focus = Vec3::new(0.0, 0.0, 0.0);
    app.world_mut().resource_mut::<Rig>().height = 18.0;
    for _ in 0..3 {
        app.update();
    }
}

/// The eight corners of a world-space box.
fn corners(centre: Vec3, size: Vec3) -> [Vec3; 8] {
    let half = size * 0.5;
    let mut out = [Vec3::ZERO; 8];
    let mut i = 0;
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                out[i] = centre + half * Vec3::new(sx, sy, sz);
                i += 1;
            }
        }
    }
    out
}

/// **Where a box lands in the MainCamera's own orthographic area**, whether every corner is inside
/// it, and the fraction of the area's limiting dimension the box fills.
///
/// **Read the way the projection reads it**, never from the framing code's own arithmetic: this is
/// the independent measurement the owner's rules ask for.
struct Seen {
    inside: bool,
    fill: f32,
}

fn seen(app: &mut App, centre: Vec3, size: Vec3) -> Seen {
    let world = app.world_mut();
    let mut q = world.query_filtered::<(&GlobalTransform, &Projection), With<bevy_dark_factory::view::MainCamera>>();
    let (tf, proj) = q.single(world).expect("the editor has one main camera");
    let Projection::Orthographic(ortho) = proj else {
        panic!("the Map's camera is orthographic")
    };
    let area = ortho.area;
    assert!(
        area.width() > 0.0 && area.height() > 0.0,
        "the camera reports an empty orthographic area {area:?}, so nothing can be framed"
    );
    let inverse = tf.affine().inverse();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for corner in corners(centre, size) {
        let local = inverse.transform_point3(corner);
        lo = lo.min(local.xy());
        hi = hi.max(local.xy());
    }
    let inside = lo.x >= area.min.x && hi.x <= area.max.x && lo.y >= area.min.y && hi.y <= area.max.y;
    let fill = ((hi.x - lo.x) / area.width()).max((hi.y - lo.y) / area.height());
    Seen { inside, fill }
}

/// The map's own box, from the map, and never from the frame's answer.
fn the_map(app: &App) -> (Vec3, Vec3) {
    bevy_dark_factory::editor::map_bounds(app.world().resource::<OpenMap>())
}

fn attention(app: &mut App) -> serde_json::Value {
    let state = call(app, "blueprint/state", serde_json::json!({}));
    state["attention"].clone()
}

/// **1-2. A held pan holds the frame back, and letting go lands it.**
#[test]
fn a_frame_asked_for_while_the_person_pans_waits_and_then_lands() {
    let root = big_map("held");
    let mut app = editor(&root);
    let (centre, size) = the_map(&app);
    point_away(&mut app);

    // **The person takes the view**: W held, so the camera is the person's from this frame.
    send(&mut app, KeyCode::KeyW, ButtonState::Pressed);
    app.update();
    app.update();
    assert_eq!(
        attention(&mut app)["hands"],
        serde_json::json!("on_the_view"),
        "the state does not say the person has their hand on the view, so an agent cannot know to wait"
    );

    let before = rig(&app);
    let answer = call(&mut app, "blueprint/frame_view", serde_json::json!({"target": "map"}));
    let after = rig(&app);
    assert_eq!(
        before, after,
        "the frame moved the camera in the answering call while the person held a pan: {answer}"
    );
    assert_eq!(
        answer["outcome"],
        serde_json::json!("deferred"),
        "the answer does not say the frame waits, so the agent reads a move that did not happen: {answer}"
    );
    assert_eq!(answer["attention"]["hands"], serde_json::json!("on_the_view"), "{answer}");
    let wait = answer["deferred"]["wait_s"].as_f64();
    assert!(
        wait.is_some_and(|w| w > 0.0),
        "the answer does not say how long the frame waits: {answer}"
    );
    assert!(
        answer["deferred"]["what"].as_str().is_some_and(|w| w.contains("whole map")),
        "the deferred answer does not say what it will frame: {answer}"
    );

    // **The person lets go**, and `FOLLOW_IDLE_S` later the camera is at the framed focus.
    send(&mut app, KeyCode::KeyW, ButtonState::Released);
    for _ in 0..frames_of(FOLLOW_IDLE_S + FRAME * 4.0) {
        app.update();
    }
    let landed = seen(&mut app, centre, size);
    assert!(
        landed.inside,
        "the deferred frame never landed: a corner of the 1120 m map is outside the camera's view \
         (focus {:?}, height {})",
        rig(&app).0,
        rig(&app).1
    );
    assert!(
        landed.fill >= 0.6,
        "the map fills only {:.0}% of the view, so it is visible but not framed",
        landed.fill * 100.0
    );
    assert_eq!(
        attention(&mut app)["hands"],
        serde_json::json!("still"),
        "the state still says the person is working after they stopped"
    );
}

/// **3. With no gesture the call lands in the answering call** — the wait is never general.
#[test]
fn a_frame_asked_for_with_still_hands_lands_at_once() {
    let root = big_map("still");
    let mut app = editor(&root);
    let (centre, size) = the_map(&app);
    point_away(&mut app);
    assert_eq!(attention(&mut app)["hands"], serde_json::json!("still"), "nobody is working the view");

    let before = rig(&app);
    let answer = call(&mut app, "blueprint/frame_view", serde_json::json!({"target": "map"}));
    assert_eq!(answer["outcome"], serde_json::json!("framed"), "{answer}");
    assert!(answer["deferred"].is_null(), "a frame with no gesture ahead of it deferred: {answer}");
    assert_ne!(before, rig(&app), "the answering call moved nothing, so this case would prove nothing");
    app.update();
    app.update();
    assert!(
        seen(&mut app, centre, size).inside,
        "the frame is not in view on the frame after it was asked for"
    );
}

/// **4. `attention` says where the camera is, what is locked and selected, and whether the chrome has
/// receded.**
#[test]
fn attention_names_the_camera_the_lock_the_selection_and_the_receded_chrome() {
    let root = big_map("attention");
    let mut app = editor(&root);

    let read = attention(&mut app);
    assert!(read["camera"].is_object(), "attention names no camera: {read}");
    assert!(read["camera"]["focus"].is_array(), "the camera has no focus: {read}");
    assert!(read["camera"]["height_m"].is_number(), "the camera has no height: {read}");
    assert_eq!(read["lock"], serde_json::Value::Null, "nothing is locked on a fresh editor: {read}");
    assert_eq!(read["selection"], serde_json::json!([]), "nothing is selected on a fresh editor: {read}");
    assert_eq!(read["hands"], serde_json::json!("still"), "{read}");
    assert_eq!(read["receded"], serde_json::json!(false), "Work is the layout the editor opens in: {read}");

    // **The person presses a piece's lock through the editor's own door**, then Look folds the chrome.
    let id = app.world().resource::<OpenMap>().map.placements[0].id.clone();
    assert!(
        bevy_dark_factory::editor::lock_on_placement(app.world_mut(), &id),
        "the fixture places `{id}`, so it can be locked"
    );
    app.update();
    app.update();
    let read = attention(&mut app);
    assert_eq!(read["lock"], serde_json::json!(id), "attention does not say what is locked: {read}");
    assert!(
        read["selection"].as_array().is_some_and(|ids| ids.len() == 1),
        "attention does not say what is selected: {read}"
    );

    let ran = call(&mut app, "blueprint/run_command", serde_json::json!({"id": "shell.zen"}));
    assert_eq!(ran["outcome"], serde_json::json!("ran"), "{ran}");
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(
        attention(&mut app)["receded"],
        serde_json::json!(true),
        "Look has folded the shell and attention does not say so"
    );
}
