//! **The Agent workspace's panel is drawn from a view, and a word or a class saved in the checkout redraws it, with the person's place kept** (HC-25, #792;
//! `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the Agent workspace is up with a scroll position on its pane and a selection on its history column. One word of
//! `src/words/agent_view.yaml` is saved with other text, and the panel says the new text. One class of `src/views/agent_view.yaml` is saved
//! as another, and the history column is a new node, standing its rows the saved gap apart, with the scroll position and the selection the person left.
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_dark_factory::agent_view::{AgentHistory, AgentPane};
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR};
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::workspace::Workspace;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/agent_view.yaml";
const VIEW_FILE: &str = "src/views/agent_view.yaml";
const SHIPPED_WORD: &str = "The agent has made no changes yet";
const SAVED_WORD: &str = "Nothing changed by the agent so far";
const SHIPPED_CLASS: &str = "class: chrome-gap-tight\n              mark: [agent_view_history]";
const SAVED_CLASS: &str = "class: chrome-gap-group\n              mark: [agent_view_history]";
/// Where the person has scrolled the pane to, in logical px.
const SCROLLED_TO: f32 = 29.0;
/// The frames a workspace switch is given to settle.
const SWITCH_FRAMES: usize = 12;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

fn open_the_agent_workspace(app: &mut App) {
    let id = format!("workspace.{}", Workspace::Agent.id());
    let command = commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    for _ in 0..SWITCH_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<Workspace>(), &Workspace::Agent, "`{id}` did not open the Agent workspace");
}

fn history(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<AgentHistory>>().single(world).ok()
}

fn pane(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<AgentPane>>().single(world).ok()
}

fn says(app: &mut App, words: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).any(|text| text.0 == words)
}

fn gap_of(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).expect("the history column is a node").row_gap
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_agent_panel() {
    let mut editor = editor("agent_view_reloads_live", true, None);
    open_the_agent_workspace(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| history(app).is_some() && pane(app).is_some() && says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the Agent workspace never drew its history from its view");
    let pane_before = pane(&mut editor.app).expect("the pane");
    let before = history(&mut editor.app).expect("the history column");
    let shipped_gap = gap_of(&editor.app, before);
    editor.app.world_mut().entity_mut(pane_before).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    editor.app.world_mut().entity_mut(before).insert(Selected);

    // One word.
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds: {words}");
    let saved_words = words.replace(SHIPPED_WORD, SAVED_WORD);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(said.is_some(), "the saved word never reached the panel");
    assert!(!says(&mut editor.app, SHIPPED_WORD), "the panel still says the word it shipped with");

    // One class.
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the file holds: {view}");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| history(app).is_some_and(|now| now != before));
    assert!(respawned.is_some(), "the saved class never respawned the history column");
    let after = history(&mut editor.app).expect("the history column again");
    let pane_after = pane(&mut editor.app).expect("the pane again");
    assert_ne!(gap_of(&editor.app, after), shipped_gap, "the new column stands its rows the saved gap apart");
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

#[test]
fn a_release_draws_the_compiled_agent_view_and_not_the_checkouts() {
    let mut editor = editor("agent_view_release", false, None);
    open_the_agent_workspace(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the Agent workspace never drew its history from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(SHIPPED_WORD, SAVED_WORD)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(moved.is_none(), "a release read the checkout's words");
}
