//! **A word saved in the checkout redraws its label** (HC-07, #774; `docs/design/hot-chrome.md` C5).
//!
//! The pilot is the confirm dialog's key line: `src/words/confirm.yaml` holds its four words. In development mode a question is
//! up, its line says what the file said; the file is saved with other wording and the same label, still open, says the new one
//! within the follow sweep, with an `Applied` verdict on the file. A release (no `DevModePlugin`) reads the compiled words and
//! nothing the checkout says.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR};
use bevy_dark_factory::confirm::{Asked, Confirm};
use bevy_gooey::Role;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/confirm.yaml";
const SHIPPED_LINE: &str = "Y proceeds  ·  N stops";
const SAVED_LINE: &str = "Y goes ahead  ·  N holds";

fn words_in(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(WORDS_FILE)
}

/// The key line of the open question: the one label of the dialog that names `Esc` or `N`.
fn key_line(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let mut dialogs = world.query_filtered::<Entity, With<bevy_gooey::Dialog>>();
    let inside: Vec<Entity> = dialogs.iter(world).collect();
    let mut labels = world.query::<(Entity, &Role, &Text)>();
    let under = |world: &World, mut at: Entity| loop {
        if inside.contains(&at) {
            return true;
        }
        match world.get::<ChildOf>(at) {
            Some(parent) => at = parent.parent(),
            None => return false,
        }
    };
    labels
        .iter(world)
        .filter(|(_, role, _)| **role == Role::Label)
        .filter(|(entity, _, _)| under(world, *entity))
        .map(|(_, _, text)| text.0.clone())
        .find(|text| text.contains("N "))
}

fn ask(app: &mut App) {
    app.world_mut().resource_mut::<Confirm>().ask(Asked::DeleteEntry, "Delete the map?", "It cannot be undone.", "Delete", "Keep");
}

#[test]
fn a_word_saved_in_the_checkout_redraws_its_label() {
    let mut editor = editor("word_saved_redraws_label", true, None);
    ask(&mut editor.app);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| key_line(app).is_some());
    assert!(first.is_some(), "the question never drew its key line");
    assert_eq!(key_line(&mut editor.app).as_deref(), Some(SHIPPED_LINE), "the unedited copy says the shipped words");

    let shipped = std::fs::read_to_string(words_in(&editor)).expect("the copied words file");
    assert!(shipped.contains("Y proceeds  ·  N stops"), "the fixture edits the line the file holds: {shipped}");
    let saved = shipped.replace(SHIPPED_LINE, SAVED_LINE);
    std::fs::write(words_in(&editor), &saved).expect("a saved words file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| key_line(app).as_deref() == Some(SAVED_LINE));
    assert!(redrawn.is_some(), "the open label never said the saved words: it says {:?}", key_line(&mut editor.app));

    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(WORDS_FILE);
    assert_eq!(files.text(WORDS_FILE).expect("the words file"), saved, "the table holds the saved bytes");
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(WORDS_FILE, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved words are applied");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the words in use");
}

#[test]
fn a_release_draws_the_compiled_words_and_not_the_checkouts() {
    let mut editor = editor("word_saved_release", false, None);
    ask(&mut editor.app);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| key_line(app).is_some());
    assert!(first.is_some(), "the question never drew its key line");
    let shipped = std::fs::read_to_string(words_in(&editor)).expect("the copied words file");
    std::fs::write(words_in(&editor), shipped.replace(SHIPPED_LINE, SAVED_LINE)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| key_line(app).as_deref() == Some(SAVED_LINE));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert_eq!(key_line(&mut editor.app).as_deref(), Some(SHIPPED_LINE), "a release says the compiled words");
}
