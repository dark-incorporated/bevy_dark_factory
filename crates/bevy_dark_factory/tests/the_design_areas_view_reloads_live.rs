//! **The Style link and the style areas' names are drawn from views, and a word or a class saved in the checkout redraws them, with the link kept in its
//! place** (HC-30, #797; `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the Map inspector carries the Style link once the level has a style page, as the first block of its column. One word of
//! `src/words/design_areas.yaml` is saved with other text, and the button says the new text. One class of `src/views/design_areas.yaml` is saved as
//! another, and the block is a new node with the saved gap, still the inspector's first child, still naming the level. A release (no `DevModePlugin`)
//! reads the compiled files and nothing the checkout says.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::design_areas::StyleBlock;
use bevy_dark_factory::editor::MapControlsPane;
use bevy_dark_factory::project::Project;
use bevy_dark_factory::project_index::{MIN_SWEEP, ProjectIndex};
use bevy_gooey::ViewNodeOrigin;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/design_areas.yaml";
const VIEW_FILE: &str = "src/views/design_areas.yaml";
const VIEW: &str = "design_areas";
const SHIPPED_WORD: &str = "Open style of this level";
const SAVED_WORD: &str = "Read the style of this level";
const SHIPPED_WORDS: &str = "open: \"Open style of {what}\"";
const SAVED_WORDS: &str = "open: \"Read the style of {what}\"";
const SHIPPED_CLASS: &str = "class: chrome-gap-tight";
const SAVED_CLASS: &str = "class: chrome-gap-group";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The level has a style page: the link's whole reason to be there.
fn give_the_level_a_style_page(editor: &mut Editor) {
    let root = editor.app.world().resource::<Project>().root.clone();
    std::fs::create_dir_all(root.join("design/levels/m")).expect("a level folder");
    std::fs::write(root.join("design/levels/m/style.md"), "# Yard\n").expect("a style page");
    editor.app.world().resource::<ProjectIndex>().set_sweep(MIN_SWEEP);
}

fn block(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &ViewNodeOrigin)>()
        .iter(world)
        .find(|(_, origin)| origin.view == VIEW && origin.id.as_deref() == Some("block"))
        .map(|(entity, _)| entity)
}

fn says(app: &mut App, words: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).any(|text| text.0 == words)
}

fn first_in_the_inspector(app: &mut App, mount: Entity) -> bool {
    let world = app.world_mut();
    let Ok(pane) = world.query_filtered::<Entity, With<MapControlsPane>>().single(world) else { return false };
    world.get::<Children>(pane).and_then(|children| children.first().copied()) == Some(mount)
}

fn mount_of(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<StyleBlock>>().single(world).ok()
}

fn gap_of(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).expect("the block is a node").row_gap
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_style_link() {
    let mut editor = editor("design_areas_reloads_live", true, None);
    give_the_level_a_style_page(&mut editor);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| block(app).is_some() && says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the inspector never drew the Style link from its view");
    let mount = mount_of(&mut editor.app).expect("the link's mount");
    assert!(first_in_the_inspector(&mut editor.app, mount), "the link is the inspector's first block");
    let before = block(&mut editor.app).expect("the block");
    let shipped_gap = gap_of(&editor.app, before);

    // One word.
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_WORDS), "the fixture edits the word the file holds: {words}");
    let saved_words = words.replace(SHIPPED_WORDS, SAVED_WORDS);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(said.is_some(), "the saved word never reached the link");
    assert!(!says(&mut editor.app, SHIPPED_WORD), "the link still says the word it shipped with");

    // One class.
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the file holds: {view}");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| block(app).is_some_and(|now| now != before));
    assert!(respawned.is_some(), "the saved class never respawned the block");
    let after = block(&mut editor.app).expect("the block again");
    assert_ne!(gap_of(&editor.app, after), shipped_gap, "the new block stands its children the saved gap apart");
    assert!(says(&mut editor.app, SAVED_WORD), "the redrawn link kept the saved word");
    let mount_after = mount_of(&mut editor.app).expect("the link's mount again");
    assert!(first_in_the_inspector(&mut editor.app, mount_after), "the redraw kept the link where it was in the inspector");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(WORDS_FILE, &saved_words), (VIEW_FILE, &saved_view)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the file"), saved.as_str(), "the table holds the saved bytes of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the file in use");
    }
}

#[test]
fn a_release_draws_the_compiled_style_link_and_not_the_checkouts() {
    let mut editor = editor("design_areas_release", false, None);
    give_the_level_a_style_page(&mut editor);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the inspector never drew the Style link from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(SHIPPED_WORDS, SAVED_WORDS)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(moved.is_none(), "a release read the checkout's words");
}

#[test]
fn an_areas_name_is_written_while_the_outlines_are_shown_and_taken_away_with_them() {
    let mut editor = editor("design_areas_names", false, None);
    let docks = blueprint_model::design::AreaOnMap { name: "docks".to_owned(), path: "design/levels/m/areas/docks".to_owned(), rect: [0.0, 0.0, 2.0, 2.0], has_style: false };
    {
        let mut areas = editor.app.world_mut().resource_mut::<bevy_dark_factory::design_areas::StyleAreas>();
        areas.areas = vec![docks];
        areas.on = true;
    }
    let written = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, "docks"));
    assert!(written.is_some(), "the name of the area never reached the screen");
    let world = editor.app.world_mut();
    let labels = world.query::<&bevy_dark_factory::design_areas::AreaLabel>().iter(world).count();
    assert_eq!(labels, 1, "one label for the one area");
    editor.app.world_mut().resource_mut::<bevy_dark_factory::design_areas::StyleAreas>().on = false;
    let gone = pump_until(&mut editor.app, SHOWN_WITHIN, |app| !says(app, "docks"));
    assert!(gone.is_some(), "the name stayed on the screen after the outlines went");
}
