//! **The Settings screen is drawn from a view, and a word or a class saved in the checkout redraws it, with the person's place kept** (HC-29, #796;
//! `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the Settings screen is open with a scroll position on its list and a selection on one of its rows. One word of
//! `src/words/settings.yaml` is saved with other text, and the screen says the new text. One class of `src/views/settings.yaml` is saved as another,
//! and every row is a new node, standing its children the saved gap apart, with the scroll position and the selection the person
//! left. A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::settings_screen::OpenSettings;
use bevy_gooey::{Role, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/settings.yaml";
const VIEW_FILE: &str = "src/views/settings.yaml";
const VIEW: &str = "settings";
const SHIPPED_WORD: &str = "Project configuration";
const SAVED_WORD: &str = "Project set-up";
const SHIPPED_CLASS: &str = "id: row\n                      class: settings-row";
const SAVED_CLASS: &str = "id: row\n                      class: chrome-gap-group";
/// Where the person has scrolled the list to, in logical px.
const SCROLLED_TO: f32 = 17.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// Whether `entity` stands on a page of the tabs that is not shown. The screen draws every row once per page (the first page holds them
/// all, each category page its own), so a setting's key names several rows and only the one on the shown page is the person's. A hidden
/// page is `Visibility::Hidden` or `Display::None`.
fn on_a_hidden_page(world: &World, entity: Entity) -> bool {
    let mut at = Some(entity);
    while let Some(current) = at {
        let invisible = world.get::<Visibility>(current) == Some(&Visibility::Hidden);
        let absent = world.get::<Node>(current).is_some_and(|node| node.display == Display::None);
        if invisible || absent {
            return true;
        }
        at = world.get::<ChildOf>(current).map(ChildOf::parent);
    }
    false
}

/// The first node the settings view drew under `id` on the page that is shown, by the key of the setting it is the row of.
fn first_of(app: &mut App, id: &str) -> Option<(Entity, String)> {
    let world = app.world_mut();
    let mut found: Vec<(Entity, String)> = world
        .query::<(Entity, &ViewNodeOrigin)>()
        .iter(world)
        .filter(|(entity, origin)| origin.view == VIEW && origin.id.as_deref() == Some(id) && !on_a_hidden_page(world, *entity))
        .map(|(entity, origin)| (entity, origin.item_key.clone().unwrap_or_default()))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found.into_iter().next()
}

/// The list a row stands in: the nearest `Role::ListView` above it. The scroll the person leaves is on that list and no other, so the test
/// reads it from the row it follows and never by query order.
fn list_above(app: &mut App, row: Entity) -> Option<Entity> {
    let world = app.world();
    let mut at = world.get::<ChildOf>(row).map(ChildOf::parent);
    while let Some(current) = at {
        if world.get::<Role>(current) == Some(&Role::ListView) {
            return Some(current);
        }
        at = world.get::<ChildOf>(current).map(ChildOf::parent);
    }
    None
}

fn says(app: &mut App, words: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).any(|text| text.0 == words)
}

fn gap_of(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).expect("the line is a node").row_gap
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_settings_screen() {
    let mut editor = editor("settings_view_reloads_live", true, None);
    editor.app.world_mut().write_message(OpenSettings);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| first_of(app, "row").and_then(|(row, _)| list_above(app, row)).is_some() && says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the Settings screen never drew its rows from its view");
    let (line_before, key) = first_of(&mut editor.app, "row").expect("a row's line");
    let list = list_above(&mut editor.app, line_before).expect("the list the row stands in");
    let shipped_gap = gap_of(&editor.app, line_before);
    editor.app.world_mut().entity_mut(list).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    editor.app.world_mut().entity_mut(line_before).insert(Selected);

    // One word.
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds: {words}");
    let saved_words = words.replace(SHIPPED_WORD, SAVED_WORD);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(said.is_some(), "the saved word never reached the screen");
    assert!(!says(&mut editor.app, SHIPPED_WORD), "the screen still says the word it shipped with");

    // One class.
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the file holds: {view}");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| first_of(app, "row").is_some_and(|(now, _)| now != line_before));
    assert!(respawned.is_some(), "the saved class never respawned the row");
    let (line_after, key_after) = first_of(&mut editor.app, "row").expect("the line again");
    assert_eq!(key_after, key, "the same setting's row is the first");
    let list_after = list_above(&mut editor.app, line_after).expect("the list the row stands in again");
    assert_ne!(gap_of(&editor.app, line_after), shipped_gap, "the new line stands its children the saved gap apart");
    assert!(says(&mut editor.app, SAVED_WORD), "the redrawn screen kept the saved word");
    assert_eq!(
        editor.app.world().get::<ScrollPosition>(list_after).map(|p| p.0),
        Some(Vec2::new(0.0, SCROLLED_TO)),
        "the redraw kept where the person had scrolled the list to"
    );
    assert!(editor.app.world().get::<Selected>(line_after).is_some(), "the redraw kept what the person had selected");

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
fn a_release_draws_the_compiled_settings_view_and_not_the_checkouts() {
    let mut editor = editor("settings_view_release", false, None);
    editor.app.world_mut().write_message(OpenSettings);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the Settings screen never drew its buttons from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(SHIPPED_WORD, SAVED_WORD)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(moved.is_none(), "a release read the checkout's words");
}
