//! **`Enter` with a note box open saves the note, and never also sends every draft** (#269).
//!
//! `type_note` used to read `Enter` two ways: with a draft open it saved that draft; with no draft open
//! and the Note tool armed it sent every draft (`send_notes`). The two were one key in one frame, so the
//! question this file answered was whether a press could be read as both — which would save the note
//! *and* run `note_send`, and the person would see `cannot send the drafts` over the receipt for a note
//! that did save, or the reverse.
//!
//! **The Note tool is gone (#709)**, and the no-box `Enter` with it: a note box now opens from the
//! select tool's modifier pick, and Send is the Notes panel's own button. So this file keeps the half
//! the bug was about — a press that saves a note raises no refusal — and drops the send-with-no-box
//! case, a gesture nothing dispatches any more.
//!
//! The bug was reported from a recording (#269): two takes of the note clip turned `Enter` into
//! `cannot send the drafts: notes: there are no drafts to send` while a box was open. This file is the
//! headless statement of what that key must do, so the reason is a failing test rather than a
//! screenshot.
//!
//! **The second half is the one a capture cannot see.** A refused `note_send` raises a *problem*,
//! which sticks on the status line until Esc; a saved note is a *note*. So the assertion is on both:
//! the note reached the file, and no problem was raised.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use blueprint_model::notes::{self, Notes};
use bevy_dark_factory::editor::{EditorState, NoteBox, NoteDraft};
use bevy_dark_factory::harness;
use bevy_dark_factory::project::OpenMap;

use crate::fixtures;

/// A key's press and release, as the window sends them.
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

/// **A draft open on a rectangle: one `Enter` saves it, and no send is raised.**
///
/// The draft is put in place directly rather than by dragging, because the drag needs a camera ray
/// through a window and this file is about the key, not the pointer.
#[test]
fn enter_with_a_note_box_open_saves_it_and_never_sends_every_draft() {
    let root = fixtures::Fixture::new("note_enter_collision")
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    for _ in 0..6 {
        app.update();
    }

    // **A draft open on a rectangle of ground** (#705): one Region anchor in map metres, as the select
    // tool's modifier-drag leaves it. No tool is armed: the Note tool is gone (#709).
    app.world_mut().resource_mut::<NoteBox>().draft = Some(NoteDraft {
        anchors: vec![blueprint_model::notes::Anchor::change(blueprint_model::notes::Subject::Region {
            rect: [0.0, 0.0, 2.0, 1.0],
        })],
        editing: None,
        text: "a reading corner here".to_owned(),
        auto: false,
    });
    app.update();

    tap(&mut app, Key::Enter, KeyCode::Enter);

    assert!(
        app.world().resource::<NoteBox>().draft.is_none(),
        "Enter saves the draft and closes the box"
    );
    assert!(
        app.world().resource::<EditorState>().status.problems().is_empty(),
        "saving a note is a receipt, not a refusal: the status holds {:?}",
        app.world().resource::<EditorState>().status.problems()
    );

    let open = app.world().resource::<OpenMap>().clone();
    let path = notes::path_for_map(&open.map_path);
    let saved = Notes::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(saved.notes.len(), 1, "the note reached the map's notes file");
    assert_eq!(saved.notes[0].text, "a reading corner here");
    assert!(
        saved.notes[0].is_draft(),
        "a new note is a draft until Send, so one Enter did not also run note_send"
    );
}
