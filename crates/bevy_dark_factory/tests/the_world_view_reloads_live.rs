//! **The World workspace's panel is drawn from a view, and a word or a class saved in the checkout redraws it, with the person's place kept** (HC-31, #798;
//! `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the World workspace is up with a scroll position on its pane and a selection on its WATER list. One word of
//! `src/words/workspace_panels.yaml` is saved with other text, and the panel says the new text. One class of `src/views/world_panel.yaml` is saved as
//! another, and the WATER list is a new node, standing its rows the saved gap apart, with the scroll position and the selection the person left.
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.
//!
//! The Sound workspace's panel is the same: the word it shares with the World's heads it too.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::workspace::Workspace;
use bevy_dark_factory::workspace_panels::{SoundRoot, WorldPane};
use bevy_dark_factory::world_lists::WaterList;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/workspace_panels.yaml";
const VIEW_FILE: &str = "src/views/world_panel.yaml";
const SHIPPED_WORD: &str = "WATER";
const SAVED_WORD: &str = "WATER BODIES";
const SHIPPED_CLASS: &str = "class: chrome-gap-tight\n              mark: [world_lists_water]";
const SAVED_CLASS: &str = "class: chrome-gap-group\n              mark: [world_lists_water]";
/// Where the person has scrolled the pane to, in logical px.
const SCROLLED_TO: f32 = 23.0;
/// The frames a workspace switch is given to settle.
const SWITCH_FRAMES: usize = 12;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

fn open(app: &mut App, workspace: Workspace) {
    let id = format!("workspace.{}", workspace.id());
    let command = commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    for _ in 0..SWITCH_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<Workspace>(), &workspace, "`{id}` did not open the {workspace:?} workspace");
}

fn water(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<WaterList>>().single(world).ok()
}

fn pane(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<WorldPane>>().single(world).ok()
}

fn says(app: &mut App, words: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).any(|text| text.0 == words)
}

fn gap_of(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).expect("the water list is a node").row_gap
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_world_panel() {
    let mut editor = editor("world_view_reloads_live", true, None);
    open(&mut editor.app, Workspace::World);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| water(app).is_some() && pane(app).is_some() && says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the World workspace never drew its WATER list from its view");
    let pane_before = pane(&mut editor.app).expect("the pane");
    let before = water(&mut editor.app).expect("the water list");
    let shipped_gap = gap_of(&editor.app, before);
    editor.app.world_mut().entity_mut(pane_before).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    editor.app.world_mut().entity_mut(before).insert(Selected);

    // One word.
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(&format!("water: \"{SHIPPED_WORD}\"")), "the fixture edits the word the file holds: {words}");
    let saved_words = words.replace(&format!("water: \"{SHIPPED_WORD}\""), &format!("water: \"{SAVED_WORD}\""));
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(said.is_some(), "the saved word never reached the panel");
    assert!(!says(&mut editor.app, SHIPPED_WORD), "the panel still says the word it shipped with");

    // One class.
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the file holds: {view}");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| water(app).is_some_and(|now| now != before));
    assert!(respawned.is_some(), "the saved class never respawned the water list");
    let after = water(&mut editor.app).expect("the water list again");
    let pane_after = pane(&mut editor.app).expect("the pane again");
    assert_ne!(gap_of(&editor.app, after), shipped_gap, "the new list stands its rows the saved gap apart");
    assert!(says(&mut editor.app, SAVED_WORD), "the redrawn panel kept the saved word");
    assert_eq!(
        editor.app.world().get::<ScrollPosition>(pane_after).map(|p| p.0),
        Some(Vec2::new(0.0, SCROLLED_TO)),
        "the redraw kept where the person had scrolled the pane to"
    );
    assert!(editor.app.world().get::<Selected>(after).is_some(), "the redraw kept what the person had selected");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(WORDS_FILE, &saved_words), (VIEW_FILE, &saved_view)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the file"), saved.as_str(), "the table holds the saved bytes of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the file in use");
    }
}

/// The Sound workspace's panel is a view of the same words file: a word saved in the checkout is its heading too.
#[test]
fn a_word_the_two_panels_share_redraws_the_sound_panel_too() {
    let mut editor = editor("world_view_sound", true, None);
    open(&mut editor.app, Workspace::Sound);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<SoundRoot>>().single(world).is_ok() && says(app, "INSPECTOR")
    });
    assert!(drawn.is_some(), "the Sound workspace never drew its panel from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace("inspector: \"INSPECTOR\"", "inspector: \"SOUND DESK\"")).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, "SOUND DESK"));
    assert!(said.is_some(), "the saved word never reached the Sound panel");
}

#[test]
fn a_release_draws_the_compiled_world_view_and_not_the_checkouts() {
    let mut editor = editor("world_view_release", false, None);
    open(&mut editor.app, Workspace::World);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the World workspace never drew its WATER list from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(&format!("water: \"{SHIPPED_WORD}\""), &format!("water: \"{SAVED_WORD}\""))).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(moved.is_none(), "a release read the checkout's words");
}
