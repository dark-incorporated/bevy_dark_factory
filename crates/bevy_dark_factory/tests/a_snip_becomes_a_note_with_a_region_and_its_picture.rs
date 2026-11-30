//! **A snip becomes a note with a Region anchor and its picture** (#710, NS-14).
//!
//! A Cmd+\ snip used to be a second way to point at an agent: a rectangle and a one-line note written
//! under `target/loop/captures/snips/`, read with `blueprint_list_snips`, not logged and not undoable,
//! and apart from notes. Two paths for one act meant two places an agent had to look.
//!
//! Now Cmd+\ and a drag is the Region-anchor gesture of #709 with the picture of the region attached to
//! the note: one note, one anchor (`Region`), one picture, and nothing under `snips/`.
//!
//! **The picture is the window's own capture**, so this test stands a real `ScreenshotCaptured` in for
//! the renderer's readback — the same way `a_capture_sequence_takes_one_frame_at_a_time` counts the
//! screenshots a headless editor would spawn — and the note's picture file is written from it.
//!
//! DOIs this test stands on:
//! - 10.1145/3613904.3642462 (DirectGPT): the person points at the thing, and the tool carries it.
//! - 10.1145/3706598.3713822 (Code Shaping): one act, one referent, with the ambiguity resolved by what
//!   was drawn rather than by what was typed.

use bevy::image::Image;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonInput, ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::render::view::screenshot::ScreenshotCaptured;
use bevy::window::{PrimaryWindow, Window};
use blueprint_model::notes::{self, Notes, Role, Subject};
use bevy_dark_factory::snip::SnipEdit;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::editor::{Placement, StampedPiece};
use bevy_dark_factory::sequencer::CanRender;
use bevy_dark_factory::surface::Surface;
use bevy_dark_factory::view::MainCamera;

use crate::fixtures;

#[derive(Default)]
struct Frame {
    keys: Vec<KeyCode>,
    pointer: Option<Vec2>,
    mouse: Option<bool>,
}

#[derive(Resource, Default)]
struct Script {
    next: Option<Frame>,
    held: Vec<KeyCode>,
}

fn drive(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let frame = script.next.take();
    for key in script.held.drain(..) {
        keys.release(key);
    }
    let Some(frame) = frame else {
        return;
    };
    for key in &frame.keys {
        keys.press(*key);
    }
    script.held = frame.keys;
    if let Ok(mut window) = windows.single_mut() {
        window.set_cursor_position(frame.pointer);
    }
    match frame.mouse {
        Some(true) => mouse.press(MouseButton::Left),
        Some(false) => mouse.release(MouseButton::Left),
        None => {}
    }
}

fn step(app: &mut App, frame: Frame) {
    app.world_mut().resource_mut::<Script>().next = Some(frame);
    app.update();
}

fn pixel_over(app: &mut App, at: (f32, f32)) -> Vec2 {
    let origin = app.world().resource::<OpenMap>().map.origin;
    let world = Vec3::new(origin.0 + at.0, 0.0, origin.2 + at.1);
    let mut cameras = app.world_mut().query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>();
    let (camera, transform) = cameras.single(app.world()).expect("the editor has one main camera");
    camera.world_to_viewport(transform, world).unwrap_or_else(|e| panic!("the spot is not on screen: {e:?}"))
}

fn tap(app: &mut App, logical: Key, code: KeyCode) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: logical.clone(),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.update();
}

/// **The readback the renderer would land**: a `ScreenshotCaptured` of a small grey picture, sent to the
/// observer `snip_commit` spawned. A real one arrives a frame or more after the confirm, so this is
/// exactly what the note's picture is cut from.
fn land_the_picture(app: &mut App) {
    // **The entity `snip_commit` spawned its `Screenshot` on**, which is the one its observer waits for.
    let mut shots = app.world_mut().query::<(Entity, &bevy::render::view::screenshot::Screenshot)>();
    let held: Vec<Entity> = shots.iter(app.world()).map(|(e, _)| e).collect();
    // **The whole window's picture**, which is what the crop is taken from: the rectangle the person
    // dragged is in its pixels, so a smaller picture would cut nothing.
    let (w, h) = (1280u32, 720u32);
    let mut shot = Image::new(
        bevy::render::render_resource::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        vec![128u8; (w * h * 4) as usize],
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );
    shot.texture_descriptor.usage = bevy::render::render_resource::TextureUsages::COPY_SRC;
    for entity in held {
        app.world_mut().trigger(ScreenshotCaptured { entity, image: shot.clone() });
    }
    for _ in 0..4 {
        app.update();
    }
}

#[test]
fn a_snip_becomes_a_note_with_a_region_and_its_picture() {
    let root = fixtures::Fixture::new("snip_becomes_a_note")
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .place("site/wall", (3.0, 0.0))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    // **A headless editor answers "I cannot render", so it can take no picture.** These two stand for the
    // renderer the editor has on screen: `CanRender` says so, and the surface is a handle nothing renders.
    app.insert_resource(CanRender(true));
    app.insert_resource(Surface { image: Handle::default() });
    for _ in 0..8 {
        app.update();
    }

    // **Cmd+\ arms the snip**; the same gesture as the select tool's, with the picture kept.
    step(&mut app, Frame { keys: vec![keys::MOD_KEYS[0], KeyCode::Backslash], ..default() });
    assert!(app.world().resource::<SnipEdit>().armed, "Cmd+\\ arms the snip");

    // **A rectangle wide enough to be a picture**: the camera is zoomed on a small map, so the two
    // corners the drag covers are taken from the far corners of the map with a margin either side.
    let from = pixel_over(&mut app, (0.0, 0.0)) - Vec2::new(60.0, 60.0);
    let to = pixel_over(&mut app, (3.0, 0.0)) + Vec2::new(60.0, 60.0);
    step(&mut app, Frame { pointer: Some(from), mouse: Some(true), ..default() });
    step(&mut app, Frame { pointer: Some(to), ..default() });
    step(&mut app, Frame { pointer: Some(to), mouse: Some(false), ..default() });

    for (ch, code) in [('h', KeyCode::KeyH), ('i', KeyCode::KeyI)] {
        tap(&mut app, Key::Character(ch.to_string().into()), code);
    }
    // **Enter confirms**, which asks the window for its picture; the readback lands a frame later.
    tap(&mut app, Key::Enter, KeyCode::Enter);

    // **The confirm writes the picture and leaves the note a draft on its region.**
    land_the_picture(&mut app);

    let map_path = app.world().resource::<OpenMap>().map_path.clone();
    let notes_path = notes::path_for_map(&map_path);
    let saved = Notes::load(&notes_path).unwrap_or_else(|e| panic!("{}: {e}", notes_path.display()));
    assert_eq!(saved.notes.len(), 1, "one note: {:?}", saved.notes);
    let note = &saved.notes[0];
    assert_eq!(note.anchors.len(), 1, "one anchor: the region");
    assert!(matches!(note.anchors[0].subject, Subject::Region { .. }), "the drag is a Region anchor: {:?}", note.anchors[0].subject);
    assert_eq!(note.anchors[0].role, Role::Change, "the snip says what to work");

    let picture = note.picture.as_ref().expect("the note carries its picture's path");
    // **The path is relative to the project root**, the way every other project path a file holds is.
    let at = root.join(picture);
    assert!(at.is_file(), "the note's picture exists at {}: {picture}", at.display());

    // **One picture and no second record**: the folder holds the PNG the note names, and no `.json`.
    let folder = at.parent().expect("the picture has a folder");
    let beside: Vec<String> =
        std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    assert!(beside.iter().any(|f| *f == format!("{}.png", at.file_stem().unwrap().to_string_lossy())), "the picture is there: {beside:?}");
    assert!(
        !beside.iter().any(|f| f.ends_with(".json") && f.starts_with("note-picture-")),
        "no record is written beside the picture: {beside:?}"
    );

    // **Nothing is written where snips used to go.**
    let snips = root.join("target/loop/captures/snips");
    assert!(!snips.exists() || std::fs::read_dir(&snips).map(|d| d.count()).unwrap_or(0) == 0, "nothing is written under {}", snips.display());

    // **The agent reads the path from the note**, which is the one place a note's picture is.
    let open = app.world().resource::<OpenMap>().clone();
    let lib = app.world().resource::<bevy_dark_factory::project::Project>().library.clone();
    let state = bevy_dark_factory::ops_notes::state_json(&open, Some(&lib), Some(&note.id), 0);
    assert_eq!(
        state["bundle"]["picture_path"].as_str(),
        Some(picture.as_str()),
        "blueprint_state note= returns the picture's path: {state}"
    );

    // **The note is a registered operation**: one `note_add` line in the log, carrying the picture, and
    // one `Cmd+Z` takes the note off.
    let log = std::fs::read_to_string(root.join("assets/blueprint/oplog.jsonl")).unwrap_or_default();
    let line = log
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|e| e["op"] == "note_add" && e["params"]["picture"].as_str() == Some(picture.as_str()))
        .unwrap_or_else(|| panic!("no note_add line carrying the picture in:\n{log}"));
    assert_eq!(line["outcome"], "applied", "the note_add applied: {line}");

    // **Undo takes the note off the map**, and **its picture stays** so the undo of a later resolve can
    // put the note back: a removed note's picture is never deleted (#710).
    let open_now = app.world().resource::<OpenMap>().clone();
    let mut ctx = bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
        open: Some(open_now),
        session: "test".to_owned(),
        ..bevy_dark_factory::ops::Ctx::default()
    };
    bevy_dark_factory::ops::undo(&mut ctx, None).unwrap_or_else(|e| panic!("the undo was refused: {}", e.0));
    let after = Notes::load(&notes_path).unwrap_or_else(|e| panic!("{}: {e}", notes_path.display()));
    assert!(after.notes.is_empty(), "the undo took the note off: {:?}", after.notes);
    assert!(at.is_file(), "the picture stays after the note is undone, so a redo can restore the note");


}

/// **A snip over a stamp names the stamp's rows**, under the stamp's own id (B-031): `snip_taken` used
/// to record them, and `note_pictured` takes its pieces from what the editor gathered through
/// `placements_under`, so a note over a stamped house labels the turn that touched its rows.
#[test]
fn a_snip_over_a_stamp_names_its_rows_under_the_stamp() {
    let root = fixtures::Fixture::new("snip_over_a_stamp")
        .descriptor("site/wall", "alpha")
        .composition("site/room", &[("site/wall", "site/wall", (0.0, 0.0))])
        .build("m");
    let map = root.join("assets/blueprint/maps/m.map.yaml");
    fixtures::add_stamp(
        &map,
        r#"{id: "room@1", of: "site/room", at: [0.0, 0.0], yaw: 0.0, overrides: [], of_fingerprint: null, owned: false, owned_because: null, note: null}"#,
    );
    // **The gathering the snip does, against the editor's own entities**: a readback needs a render
    // world, so this asks `placements_under` where `snip_commit` does, on the same camera and the same
    // two queries.
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    for _ in 0..8 {
        app.update();
    }
    use bevy::ecs::system::RunSystemOnce;
    let found = app
        .world_mut()
        .run_system_once(
            |camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
             placed: Query<(&Placement, &GlobalTransform)>,
             stamped: Query<(&StampedPiece, &GlobalTransform)>,
             window: Single<&Window>| {
                let (cam, tf) = *camera;
                let size = window.resolution.physical_size();
                bevy_dark_factory::snip::placements_under(
                    [0.0, 0.0, size.x as f32, size.y as f32],
                    cam,
                    tf,
                    &placed,
                    &stamped,
                )
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));
    // **A stamped row is listed under its row id, with the stamp it belongs to**, which is what
    // `stamp_remove` takes: `room@1/site/wall` belongs to `room@1`.
    assert!(
        found.iter().any(|p| p.stamp.as_deref() == Some("room@1") && p.id.starts_with("room@1/")),
        "a snip over the stamp records its row under the stamp's id: {found:?}"
    );
}
