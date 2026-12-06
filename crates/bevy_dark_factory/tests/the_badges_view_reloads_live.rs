//! **The key badges are a view, and saving the view's file in the checkout redraws them while the key is held** (HC-28, #795; `docs/design/hot-chrome.md` C4 to C8).
//!
//! Every live key drawn on the thing it acts on is `src/views/badges.yaml`. This area has no words file of its own: a chord is spelled by the
//! person's bindings and what it does is the census's (`keys.rs`), so the badges draw only what the census hands them. In development mode an
//! agent changes the class of a badge's row while the shortcut key is held: within the follow sweep every row is drawn again wearing the new
//! class, the key is still down, and the same boxes stand with the same chords, which is that the person's place stays. A release (no
//! `DevModePlugin`) reads the compiled file and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::badges::{Badge, BadgeCluster, BadgeLayer};
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::keys::{self, Action};
use bevy_gooey::{Shown, StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/badges.yaml";

/// The class the agent changes: a badge's row, as the shipped file writes it and as the agent writes it.
const SHIPPED_CLASS: &str = "class: badges-row\n";
const SAVED_CLASS: &str = "class: badges-row chrome-gap-row\n";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

fn file_in(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(VIEW_FILE)
}

/// Every row the badges' view has drawn, by entity.
fn rows(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == "badges" && origin.id.as_deref() == Some("badge")).map(|(entity, _)| entity).collect()
}

/// What the held key draws: the number of boxes, and the number of rows, with every chord, sorted.
fn drawn(app: &mut App) -> (usize, Vec<String>) {
    let world = app.world_mut();
    let clusters = world.query::<&BadgeCluster>().iter(world).count();
    let mut chords: Vec<String> = world
        .query::<(&Text, &ViewNodeOrigin)>()
        .iter(world)
        .filter(|(_, origin)| origin.view == "badges" && matches!(origin.id.as_deref(), Some("chord_boxed" | "chord_bare")))
        .map(|(text, _)| text.0.clone())
        .collect();
    chords.sort();
    (clusters, chords)
}

/// **An editor with the shortcut key held**, and every badge drawn from the view.
fn with_the_key_held(name: &str, development_mode: bool) -> Editor {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor(name, development_mode, None);
    let key = keys::binding(Action::Shortcuts).key;
    editor.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    let up = pump_until(&mut editor.app, SHOWN_WITHIN, |app| !rows(app).is_empty() && drawn(app).0 > 0);
    assert!(up.is_some(), "the held key drew no badge from the view: {:?}", drawn(&mut editor.app));
    editor
}

#[test]
fn a_class_saved_in_the_checkout_redraws_every_row_and_keeps_the_held_key() {
    let mut editor = with_the_key_held("badges_view_reloads_live", true);
    let before = drawn(&mut editor.app);
    let first = rows(&mut editor.app);
    assert!(!before.1.is_empty(), "the held key draws chords");

    let text = std::fs::read_to_string(file_in(&editor)).expect("the copied file");
    assert!(text.contains(SHIPPED_CLASS), "{VIEW_FILE} holds what the fixture edits: {SHIPPED_CLASS:?}");
    let saved = text.replacen(SHIPPED_CLASS, SAVED_CLASS, 1);
    std::fs::write(file_in(&editor), &saved).expect("a saved file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let now = rows(app);
        !now.is_empty() && now.iter().all(|row| app.world().get::<StyleClass>(*row).is_some_and(|class| class.has(SAVED_CLASS_NAME) && class.has("badges-row")))
    });
    assert!(redrawn.is_some(), "the saved class never redrew the rows: {:?}", drawn(&mut editor.app));
    assert!(!rows(&mut editor.app).iter().any(|row| first.contains(row)), "a changed view is drawn again, not patched");

    // The person's place: the key is still down, the layer still shows, and the same boxes stand with the same chords.
    let shown = {
        let world = editor.app.world_mut();
        world.query_filtered::<&Shown, With<BadgeLayer>>().iter(world).all(|shown| shown.0)
    };
    assert!(shown, "the layer is still up while the key is held");
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| drawn(app) == before);
    assert!(kept.is_some(), "the redrawn badges are not the same boxes and chords: {:?} against {before:?}", drawn(&mut editor.app));
    assert!(editor.app.world_mut().query::<&Badge>().iter(editor.app.world()).all(|badge| !badge.0.is_empty()), "every row still stands for the actions it fires");

    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(VIEW_FILE);
    assert_eq!(files.text(VIEW_FILE).expect("the chrome file"), saved, "the table holds what was saved");
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(VIEW_FILE, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{VIEW_FILE} is applied");
    settle_support::settle(&mut editor.app);
}

#[test]
fn a_release_draws_the_compiled_badges_and_not_the_checkouts() {
    let mut editor = with_the_key_held("badges_view_release", false);
    let first = rows(&mut editor.app);
    let text = std::fs::read_to_string(file_in(&editor)).expect("the copied file");
    std::fs::write(file_in(&editor), text.replacen(SHIPPED_CLASS, SAVED_CLASS, 1)).expect("a saved file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let now = rows(app);
        now != first || now.iter().any(|row| app.world().get::<StyleClass>(*row).is_some_and(|class| class.has(SAVED_CLASS_NAME)))
    });
    assert!(moved.is_none(), "a release read the checkout's view");
}
