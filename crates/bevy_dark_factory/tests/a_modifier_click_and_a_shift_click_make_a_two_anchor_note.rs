//! **A modifier click and a Shift modifier click make a two-anchor note** (#709, NS-13).
//!
//! Pointing for an agent used to go through an armed Note tool: a mode the person entered and left,
//! and it could only pick pieces and cells. A note now starts from whatever the person has their hands
//! on. With the select tool:
//!
//! - a **modifier-click** on a piece opens the note box at that pick with a `Change` anchor;
//! - a **Shift+modifier-click** on a second piece adds it, as a `Change` anchor too;
//! - a click on that anchor's chip **flips its role** to `Like`;
//! - text and Send leave one note whose anchors are `[Placement(p1) Change, Placement(p2) Like]`;
//! - a **modifier-drag on open ground** makes a note with one `Region` anchor in map metres.
//!
//! The modifier is `Option` (Alt elsewhere). In the Map workspace it already means "free placement",
//! which is the Place tool's own, so with the select tool it is free — and the note is opened by the
//! pick rather than by a mode the person had to arm.
//!
//! DOIs this test stands on:
//! - 10.1145/3613904.3642462 (DirectGPT): referring to an object directly beats describing it.
//! - 10.1145/3772318.3790505 (Interaction-Augmented Instruction): interaction carries the reference
//!   and never generates by itself.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonInput, ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use blueprint_model::notes::{self, Anchor, Notes, Role, Subject};
use bevy_dark_factory::editor::{EditorState, NoteBox, Tool};
use bevy_dark_factory::harness;
use bevy_dark_factory::keys;
use bevy_dark_factory::project::OpenMap;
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

/// Where on the screen a person would point to hit the ground at a map-space spot.
fn pixel_over(app: &mut App, at: (f32, f32)) -> Vec2 {
    let origin = app.world().resource::<OpenMap>().map.origin;
    let world = Vec3::new(origin.0 + at.0, 0.0, origin.2 + at.1);
    let mut cameras = app.world_mut().query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>();
    let (camera, transform) = cameras.single(app.world()).expect("the editor has one main camera");
    camera.world_to_viewport(transform, world).unwrap_or_else(|e| panic!("the spot is not on screen: {e:?}"))
}

/// The modifier the note gesture is on, from the one place the crate names it.
fn modifier() -> KeyCode {
    keys::ALT_KEYS[0]
}

fn click_with(app: &mut App, extra: &[KeyCode], at: Vec2) {
    let mut held = vec![modifier()];
    held.extend_from_slice(extra);
    for mouse in [true, false] {
        step(app, Frame { keys: held.clone(), pointer: Some(at), mouse: Some(mouse) });
    }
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

/// **A click on the anchor at `at`'s chip**: the real node the box draws, through the `Activate` a
/// person's press sends. A chip with no such anchor is a failure, not a no-op.
fn click_chip(app: &mut App, at: usize) {
    let mut chips = app.world_mut().query::<(Entity, &bevy_dark_factory::editor::AnchorChip)>();
    let entity = chips
        .iter(app.world())
        .find(|(_, chip)| chip.0 == at)
        .map(|(e, _)| e)
        .unwrap_or_else(|| panic!("no chip for anchor {at}"));
    app.world_mut().trigger(bevy::ui_widgets::Activate { entity });
    app.update();
}

/// **Send every draft**, the operation the NOTES panel's Send button dispatches.
fn send_drafts(app: &mut App) {
    let open = app.world().resource::<OpenMap>().clone();
    let mut ctx = bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
        open: Some(open),
        session: "test".to_owned(),
        ..bevy_dark_factory::ops::Ctx::default()
    };
    bevy_dark_factory::ops::dispatch(&mut ctx, "note_send", &serde_json::json!({}))
        .unwrap_or_else(|e| panic!("note_send was refused: {}", e.0));
}

/// The notes file's text, so a Send that wrote nothing is caught.
fn state_of(app: &App) -> String {
    let path = notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    std::fs::read_to_string(&path).unwrap_or_default()
}

fn draft(app: &App) -> Option<blueprint_model::notes::Note> {
    app.world().resource::<NoteBox>().draft.as_ref().map(|d| blueprint_model::notes::Note {
        id: String::new(),
        anchors: d.anchors.clone(),
        text: d.text.clone(),
        state: blueprint_model::notes::State::Draft,
        site: None,
        picture: None,
        history: Vec::new(),
        auto: false,
    })
}

#[test]
fn a_modifier_click_and_a_shift_click_make_a_two_anchor_note() {
    let root = fixtures::Fixture::new("modifier_click_two_anchors")
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .place("site/wall", (6.0, 0.0))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    for _ in 0..8 {
        app.update();
    }
    // **The select tool is what is in hand**: the Note tool is gone from `Tool` altogether (#709), so
    // nothing arms and the gesture is the pointer's own.
    app.world_mut().resource_mut::<EditorState>().tool = Tool::Place;

    let p1 = app.world().resource::<OpenMap>().map.placements[0].id.clone();
    let p2 = app.world().resource::<OpenMap>().map.placements[1].id.clone();

    // **Nothing is placed by the note gesture.** The select tool is the placing tool, and Option also
    // means free placement there; an Option press that opens a note places no piece (the issue's item
    // that one press answers once).
    let pieces_before = app.world().resource::<OpenMap>().map.placements.len();

    let first = pixel_over(&mut app, (0.0, 0.0));
    click_with(&mut app, &[], first);
    let after_first = draft(&app).expect("a modifier-click opens the note box");
    assert_eq!(
        after_first.anchors,
        [Anchor { subject: Subject::Placement(p1.clone()), role: Role::Change }],
        "the pick is the note's first anchor, a Change"
    );
    assert_eq!(
        app.world().resource::<OpenMap>().map.placements.len(),
        pieces_before,
        "a modifier-click that opens a note places no piece"
    );

    let second = pixel_over(&mut app, (6.0, 0.0));
    click_with(&mut app, &[KeyCode::ShiftLeft], second);
    let two = draft(&app).expect("a Shift modifier-click keeps the box open");
    assert_eq!(two.anchors.len(), 2, "the second pick is added, not replacing the first");

    // **Clicking p2's chip flips it to Like**: the second thing is the model to match. The chip is a
    // real node in the note box, so the click goes through the same `Activate` a person's does.
    click_chip(&mut app, 1);
    let want = vec![
        Anchor { subject: Subject::Placement(p1), role: Role::Change },
        Anchor { subject: Subject::Placement(p2), role: Role::Like },
    ];
    assert_eq!(draft(&app).expect("the box is open").anchors, want, "p1 is the Change, p2 the Like");

    for (ch, code) in [('s', KeyCode::KeyS), ('w', KeyCode::KeyW), ('a', KeyCode::KeyA), ('p', KeyCode::KeyP)] {
        tap(&mut app, Key::Character(ch.to_string().into()), code);
    }
    // **Enter saves the box as a draft; Send sends every draft**, which is the operation the issue's
    // "text and Send" names.
    tap(&mut app, Key::Enter, KeyCode::Enter);
    assert!(app.world().resource::<NoteBox>().draft.is_none(), "Enter saves and closes the box");
    let before = state_of(&app);
    send_drafts(&mut app);
    assert_ne!(state_of(&app), before, "Send wrote a line: the note is sent");

    let path = notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let saved = Notes::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(saved.notes.len(), 1, "one note: {:?}", saved.notes);
    assert_eq!(saved.notes[0].anchors, want, "the saved note holds both anchors with their roles");
}

#[test]
fn a_modifier_drag_on_open_ground_makes_a_region_anchor() {
    let root = fixtures::Fixture::new("modifier_drag_region")
        .descriptor("site/wall", "alpha")
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    for _ in 0..8 {
        app.update();
    }
    app.world_mut().resource_mut::<EditorState>().tool = Tool::Place;

    let from = pixel_over(&mut app, (2.0, 3.0));
    let to = pixel_over(&mut app, (6.0, 7.0));
    // Press, move well past the drag slop, release: a rectangle, not a click.
    step(&mut app, Frame { keys: vec![modifier()], pointer: Some(from), mouse: Some(true) });
    step(&mut app, Frame { keys: vec![modifier()], pointer: Some(to), mouse: None });
    step(&mut app, Frame { keys: vec![modifier()], pointer: Some(to), mouse: Some(false) });

    assert_eq!(
        app.world().resource::<OpenMap>().map.placements.len(),
        0,
        "a modifier-drag that opens a note places no piece"
    );
    let draft = draft(&app).expect("a modifier-drag on open ground opens a note box");
    assert_eq!(draft.anchors.len(), 1, "one anchor: the rectangle");
    let Subject::Region { rect } = draft.anchors[0].subject else {
        panic!("a drag makes a Region anchor, not {:?}", draft.anchors[0].subject);
    };
    assert_eq!(draft.anchors[0].role, Role::Change, "a drag says what to work");
    assert!(
        (rect[0] - 2.0).abs() < 1.0 && (rect[1] - 3.0).abs() < 1.0 && (rect[2] - 6.0).abs() < 1.0 && (rect[3] - 7.0).abs() < 1.0,
        "the rectangle is the one drawn, in map metres: {rect:?}"
    );
}
