//! **A view saved in the checkout respawns its panel, and the person's place in it stays** (HC-09, #776; `docs/design/hot-chrome.md` C4).
//!
//! The pilot is the RELOAD dock panel: `src/views/reload.yaml` is the column of its lines, drawn from the source `reload_rows`. In
//! development mode the panel is up with a scroll position on its list; the file is saved with another gap between its lines, and
//! within the follow sweep the list is a new node, with the new gap, the same lines and the scroll position the person left, with an
//! `Applied` verdict on the file. A release (no `DevModePlugin`) reads the compiled view and nothing the checkout says.
//!
//! Gooey carries a node's person-entered state by its `id` across a respawn, so this is also the proof that the pilot's list has one.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR};
use bevy_dark_factory::editor::ReloadList;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const VIEW_FILE: &str = "src/views/reload.yaml";
const SHIPPED_GAP: &str = "gap: 0.5";
const SAVED_GAP: &str = "gap: 3.0";
/// Where the person has scrolled the list to, in logical px.
const SCROLLED_TO: f32 = 37.0;

fn view_in(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(VIEW_FILE)
}

/// The list of lines, once the panel has mounted its view.
fn list(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<ReloadList>>().single(world).ok()
}

/// The gap between the list's lines, in px, as its node says it.
fn row_gap(app: &App, list: Entity) -> Val {
    app.world().get::<Node>(list).expect("the list is a node").row_gap
}

/// The texts of the list's lines, in order.
fn lines(app: &mut App, list: Entity) -> Vec<String> {
    let world = app.world_mut();
    let mut texts = world.query::<(&Text, &ChildOf)>();
    texts.iter(world).filter(|(_, parent)| parent.parent() == list).map(|(text, _)| text.0.clone()).collect()
}

#[test]
fn a_view_saved_in_the_checkout_respawns_its_panel() {
    let mut editor = editor("view_saved_respawns_panel", true, None);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|list| !lines(app, list).is_empty()));
    assert!(first.is_some(), "the reload panel never drew a line from its view");
    let before = list(&mut editor.app).expect("the panel's list");
    let shipped_gap = row_gap(&editor.app, before);
    let shipped_lines = lines(&mut editor.app, before);
    editor.app.world_mut().entity_mut(before).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));

    let shipped = std::fs::read_to_string(view_in(&editor)).expect("the copied view file");
    assert!(shipped.contains(SHIPPED_GAP), "the fixture edits the gap the file holds: {shipped}");
    let saved = shipped.replace(SHIPPED_GAP, SAVED_GAP);
    std::fs::write(view_in(&editor), &saved).expect("a saved view file");

    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|now| now != before));
    assert!(respawned.is_some(), "the saved view never respawned the panel's list");
    let after = list(&mut editor.app).expect("the panel's list again");
    assert_ne!(row_gap(&editor.app, after), shipped_gap, "the new list stands its lines the saved gap apart");
    assert_eq!(lines(&mut editor.app, after), shipped_lines, "the same lines, drawn again");
    assert_eq!(
        editor.app.world().get::<ScrollPosition>(after).map(|p| p.0),
        Some(Vec2::new(0.0, SCROLLED_TO)),
        "the respawn kept where the person had scrolled the list to"
    );

    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(VIEW_FILE);
    assert_eq!(files.text(VIEW_FILE).expect("the view file"), saved, "the table holds the saved bytes");
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(VIEW_FILE, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved view is applied");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the view in use");
}

#[test]
fn a_release_draws_the_compiled_view_and_not_the_checkouts() {
    let mut editor = editor("view_saved_release", false, None);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|list| !lines(app, list).is_empty()));
    assert!(first.is_some(), "the reload panel never drew a line from its view");
    let before = list(&mut editor.app).expect("the panel's list");
    let shipped = std::fs::read_to_string(view_in(&editor)).expect("the copied view file");
    std::fs::write(view_in(&editor), shipped.replace(SHIPPED_GAP, SAVED_GAP)).expect("a saved view file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|now| now != before));
    assert!(moved.is_none(), "a release read the checkout's view");
}
