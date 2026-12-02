//! **A workspace switch keeps the camera the person left, per workspace and per map** (UX-36, #757).
//!
//! `view::Rig` is the door's own state (`screen::door_state!`), so every switch reset it and a person
//! who zoomed into the bedroom on Map, pressed `Cmd+4` and then `Cmd+2` came back to the whole-map
//! frame. `nav::History` can restore the camera, but only by walking `Cmd+[` backwards; a switch is
//! not a walk and has no place to go back to.
//!
//! **Two workspaces hold a person's camera: Map and World.** Kit and Animation own a stage camera
//! that rewrites the rig on a tab change (`tiles::stage_camera`), so nothing is kept for them and
//! nothing they frame is put back. A first arrival at Map or World still frames the whole map once —
//! there is no camera to put back yet — and the held cameras are keyed to the open map, because the
//! same metres are another room in another map.
//!
//! Prior art: the current workspace remembering its scene (Blender's Workspaces manual: *"the
//! current workspace will remember the currently selected scene"*), and per-desktop view bookmarks
//! in Maya and Houdini.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;

use bevy_dark_factory::harness;
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::view::{MainCamera, Rig};
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;
use crate::settle_support;

/// **How near two cameras must be for the switch to have kept it**: the issue's own figure, a
/// millimetre of focus and height.
const SAME_CAMERA_M: f32 = 1e-3;

/// Frames the editor is given to settle after a switch: the transition runs in the frame after the
/// key, and the panels are spawned on the frame after that.
const SETTLE_FRAMES: usize = 10;

/// A 64 m map `m` with two pieces on it, and a second map `n` of 200 m that no switch has visited.
fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("cam_{tag}_{}", std::process::id()))
        .sized_descriptor("bed", "alpha", 2.0, 1.0)
        .sized_descriptor("lamp", "alpha", 0.3, 0.3)
        .place_as("bed@0", "bed", (2.0, 2.0))
        .place_as("lamp@7", "lamp", (12.0, -6.0))
        .side(64.0)
        .build("m");
    fixtures::Fixture::write_map(&root, "n", 200.0, &[]);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    app
}

fn primary() -> KeyCode {
    if cfg!(target_os = "macos") { KeyCode::SuperLeft } else { KeyCode::ControlLeft }
}

/// Press a chord the way `chord` does in `back_and_forward_across_workspaces`: the modifier and the
/// key together, held for two frames and let go.
fn chord(app: &mut App, key: KeyCode) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for code in [primary(), key] {
            app.world_mut().write_message(KeyboardInput {
                key_code: code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        app.update();
    }
    settle_support::settle(app);
}

/// **The close-up the test aims the rig at**: a corner of the map, zoomed in past the whole-map frame.
fn a_close_up() -> (Vec3, f32) {
    (Vec3::new(6.0, 0.0, 6.0), 7.5)
}

fn aim_at(a_close_up: (Vec3, f32), app: &mut App) {
    let mut rig = app.world_mut().resource_mut::<Rig>();
    rig.focus = a_close_up.0;
    rig.height = a_close_up.1;
}

fn camera(app: &App) -> (Vec3, f32) {
    let rig = app.world().resource::<Rig>();
    (rig.focus, rig.height)
}

fn assert_the_close_up(app: &App, where_: &str) {
    let (focus, height) = camera(app);
    let (want_focus, want_height) = a_close_up();
    assert!(
        focus.distance(want_focus) <= SAME_CAMERA_M && (height - want_height).abs() <= SAME_CAMERA_M,
        "{where_}: the rig is at {focus:?} {height} m and the person left it at {want_focus:?} \
         {want_height} m, so the switch put the whole map back over the view they had"
    );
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

/// Whether every corner of a box is inside the MainCamera's orthographic area.
fn the_whole_box_is_seen(app: &mut App, centre: Vec3, size: Vec3) -> bool {
    let world = app.world_mut();
    let mut q = world.query_filtered::<(&GlobalTransform, &Projection), With<MainCamera>>();
    let Ok((tf, proj)) = q.single(world) else { return false };
    let Projection::Orthographic(ortho) = proj else { return false };
    let area = ortho.area;
    let inverse = tf.affine().inverse();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for corner in corners(centre, size) {
        let local = inverse.transform_point3(corner);
        lo = lo.min(local.xy());
        hi = hi.max(local.xy());
    }
    lo.x >= area.min.x && hi.x <= area.max.x && lo.y >= area.min.y && hi.y <= area.max.y
}

/// **Map → Kit → Map keeps the camera the person had on Map.**
///
/// The route the issue names: a close-up on Map, `Cmd+4` (Kit, whose stage camera owns the rig), and
/// `Cmd+2` back to Map. Fails today: the rig returns to the whole-map frame.
#[test]
fn kit_and_back_keeps_the_map_camera() {
    let mut app = editor("kit_and_back");
    aim_at(a_close_up(), &mut app);
    settle_support::settle(&mut app);

    chord(&mut app, KeyCode::Digit4);
    assert_eq!(*app.world().resource::<Workspace>(), Workspace::Kit, "Cmd/Ctrl+4 is the Kit workspace");

    chord(&mut app, KeyCode::Digit2);
    assert_eq!(*app.world().resource::<Workspace>(), Workspace::Map, "Cmd/Ctrl+2 is the Map workspace");

    assert_the_close_up(&app, "after Map → Kit → Map");
}

/// **Map → World → Map keeps each workspace's own camera**, and World's first arrival frames the map.
///
/// World holds a camera of its own: it is the same viewport over the same map, so a person who pans
/// there and comes back finds it where they left it, and the Map's camera is untouched by that.
#[test]
fn world_and_back_keeps_each_workspaces_own_camera() {
    let mut app = editor("world_and_back");
    let (centre, size) = bevy_dark_factory::editor::map_bounds(app.world().resource::<OpenMap>());
    aim_at(a_close_up(), &mut app);
    settle_support::settle(&mut app);

    chord(&mut app, KeyCode::Digit3);
    assert_eq!(*app.world().resource::<Workspace>(), Workspace::World, "Cmd/Ctrl+3 is the World workspace");
    assert!(
        the_whole_box_is_seen(&mut app, centre, size),
        "a first arrival at World has no camera to put back, so the whole map is framed once — and \
         the rig is at {:?}",
        camera(&app)
    );

    // **World's own view**, panned away from where the first arrival left it.
    let world_view = (Vec3::new(-9.0, 0.0, 4.0), 30.0);
    aim_at(world_view, &mut app);
    settle_support::settle(&mut app);

    chord(&mut app, KeyCode::Digit2);
    assert_eq!(*app.world().resource::<Workspace>(), Workspace::Map, "Cmd/Ctrl+2 is the Map workspace");
    assert_the_close_up(&app, "after Map → World → Map");

    chord(&mut app, KeyCode::Digit3);
    let (focus, height) = camera(&app);
    assert!(
        focus.distance(world_view.0) <= SAME_CAMERA_M && (height - world_view.1).abs() <= SAME_CAMERA_M,
        "after Map → World → Map → World the rig is at {focus:?} {height} m, and the person left \
         World at {:?} {} m",
        world_view.0,
        world_view.1
    );
}

/// **A held camera is the open map's**: opening another map starts at that map's own framing.
///
/// The same metres are another room in another map, so a camera kept on `m` must not be put over
/// `n` — and `n` has never been looked at, so it is framed once, whole.
#[test]
fn another_map_starts_at_its_own_framing() {
    let mut app = editor("another_map");
    aim_at(a_close_up(), &mut app);
    settle_support::settle(&mut app);

    // A switch away and back, so a camera really is held for `m` before the second map opens.
    chord(&mut app, KeyCode::Digit3);
    chord(&mut app, KeyCode::Digit2);
    assert_the_close_up(&app, "before the second map opens");

    let mut ctx = bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        source: bevy_dark_factory::ops::Source::Human,
        session: bevy_dark_factory::ops::session_id(),
        ..bevy_dark_factory::ops::Ctx::default()
    };
    let opened = bevy_dark_factory::ops::dispatch(&mut ctx, "map_open", &serde_json::json!({"name": "n"}));
    assert!(
        matches!(opened, Ok(bevy_dark_factory::ops::Applied::Done { .. })),
        "the second map opens"
    );
    let fresh = ctx.open.take().expect("map_open gives the map back");
    assert_eq!(fresh.map.name, "n", "the open map is the second one");
    app.insert_resource(fresh);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }

    let (centre, size) = bevy_dark_factory::editor::map_bounds(app.world().resource::<OpenMap>());
    assert!(
        the_whole_box_is_seen(&mut app, centre, size),
        "opening `n` put `m`'s held camera (or `m`'s frame) over it: the rig is at {:?} and a \
         corner of the 200 m map is outside the view",
        camera(&app)
    );

    // And `m`'s camera is still `m`'s: going back to it finds the close-up again.
    let mut ctx = bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        source: bevy_dark_factory::ops::Source::Human,
        session: bevy_dark_factory::ops::session_id(),
        ..bevy_dark_factory::ops::Ctx::default()
    };
    let back = bevy_dark_factory::ops::dispatch(&mut ctx, "map_open", &serde_json::json!({"name": "m"}));
    assert!(matches!(back, Ok(bevy_dark_factory::ops::Applied::Done { .. })), "`m` opens again");
    let fresh = ctx.open.take().expect("map_open gives the map back");
    app.insert_resource(fresh);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    chord(&mut app, KeyCode::Digit3);
    chord(&mut app, KeyCode::Digit2);
    assert_the_close_up(&app, "back on `m` after `n` was open");
}
