//! **A project never restyles the editor** (HC-05, #772; owner, 2026-12-04). A project that still holds
//! `assets/blueprint/editor_style.yaml` draws the compiled sheet, and the list where the project's other refused files appear
//! (`blueprint_state.reloads`, [`bevy_dark_factory::live::EditorReloads`]) says the file is no longer read. The file stays on disk,
//! untouched. There is no `editor_style` kind in the reload registry any more.
//!
//! Through the files, the way a person works: the editor is built first, the file is written afterwards, and only what the editor
//! draws and says is read back.

use bevy::prelude::*;
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::live::EditorReloads;
use bevy_gooey::GooeySkin;
use blueprint_model::live::Outcome;

use crate::fixtures;
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

/// The sentence the list and the status line carry for the project's old style file.
const NOTICE: &str = "assets/blueprint/editor_style.yaml is no longer read: a project cannot restyle the editor";

/// A skin gap no sheet of the editor has: the file would draw it if the file were read.
const PROJECT_GAP: f32 = 9.0;

/// A padding no rule of the editor has, in logical px.
const PROJECT_PADDING_PX: f32 = 13.0;

/// The verdict on the project's old style file, in the list of the project's refused files.
fn verdict(app: &App) -> Option<(Outcome, String)> {
    app.world()
        .resource::<EditorReloads>()
        .kinds()
        .iter()
        .find(|k| k.file.ends_with("editor_style.yaml"))
        .map(|k| (k.outcome, k.reason.clone()))
}

fn said_on_the_status_line(app: &App) -> bool {
    app.world().resource::<EditorState>().status.problems().iter().any(|p| p.text == NOTICE)
}

#[test]
fn a_project_that_holds_an_editor_style_file_draws_the_compiled_sheet_and_is_told_it_is_not_read() {
    let root = fixtures::Fixture::new(&format!("project_cannot_restyle_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    let compiled_gap = bevy_dark_factory::style::compiled_default().skin.gap;
    assert_ne!(compiled_gap, PROJECT_GAP, "the file must say something the sheet does not");
    assert_eq!(verdict(&app), None, "a project with no such file hears nothing");

    let card = app.world_mut().spawn((bevy_gooey::panel(), bevy_gooey::StyleClass::of("test-card"))).id();
    app.world_mut().spawn(bevy_gooey::screen()).add_child(card);
    settle_support::settle(&mut app);

    let file = app.world().resource::<bevy_dark_factory::project::Project>().project_dir.join("editor_style.yaml");
    let text = format!("version: 1\nskin: {{gap: {PROJECT_GAP}}}\nrules:\n  \".test-card\": {{padding: !Px {PROJECT_PADDING_PX}}}\n");
    std::fs::write(&file, &text).expect("a project style file");

    let heard = pump_until(&mut app, SHOWN_WITHIN, |app| verdict(app).is_some());
    assert!(heard.is_some(), "the project is told its file is not read");
    let (outcome, reason) = verdict(&app).expect("a verdict");
    assert_eq!(outcome, Outcome::Refused, "a file nothing reads is refused, not applied: {reason}");
    assert_eq!(reason, NOTICE);
    assert!(said_on_the_status_line(&app), "the status line says it too: {}", app.world().resource::<EditorState>().status.problem_text());

    // Frames after the verdict: the compiled sheet is still what is drawn.
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<GooeySkin>().gap, compiled_gap, "the project's gap is not drawn");
    let padded = app.world().get::<Node>(card).is_some_and(|node| node.padding.left == Val::Px(PROJECT_PADDING_PX));
    assert!(!padded, "the project's rule does not style the classed node");
    assert_eq!(std::fs::read_to_string(&file).expect("the file stays"), text, "the file is left on disk, untouched");

    // Said once, not once a frame, however long the file stands.
    let said = app.world().resource::<EditorState>().status.problems().iter().filter(|p| p.text == NOTICE).count();
    assert_eq!(said, 1, "the status line says it once");

    std::fs::remove_file(&file).expect("the file removed");
    let gone = pump_until(&mut app, SHOWN_WITHIN, |app| verdict(app).is_none());
    assert!(gone.is_some(), "a file that is gone is no longer reported");
}

#[test]
fn the_reload_registry_has_no_editor_style_kind() {
    assert!(blueprint_model::reload::KINDS.iter().all(|kind| kind.id != "editor_style"), "a project file kind for the editor's style is gone");
    let root = fixtures::Fixture::new(&format!("project_cannot_restyle_kinds_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    let state = app.world().resource::<EditorReloads>().state_json().to_string();
    assert!(!state.contains("editor_style\""), "blueprint_state.reloads names no editor_style kind: {state}");
}
