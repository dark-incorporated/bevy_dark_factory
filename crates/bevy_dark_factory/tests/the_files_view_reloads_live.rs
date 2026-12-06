//! **The Files and Game workspaces are drawn from views, and a word or a class saved in the checkout redraws them, with the person's place kept** (HC-33, #800; HC-34, #801;
//! `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the Files panel is open on a project with a file active, so the tree's selection stands on that file. One word of
//! `src/words/files_panel.yaml` is saved with other text and the panel says the new text; one class of `src/views/files_panel.yaml` is saved as another and the
//! panel is drawn again, a new tree under the saved class with the same file selected. The Game workspace's panel (`src/views/game_view.yaml`) is drawn again
//! the same way, and the texts its writers keep (the status of a game that is not running) are there again, in the new nodes. A release (no `DevModePlugin`)
//! reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::files::{self, FilesTree, TreeNames};
use bevy_dark_factory::game_view::{GameRootPane, GameStatus};
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::project::Project;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{StyleClass, TableSelection, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const FILES_WORDS: &str = "src/words/files_panel.yaml";
const FILES_VIEW: &str = "src/views/files_panel.yaml";
const GAME_WORDS: &str = "src/words/game_view.yaml";
const GAME_VIEW: &str = "src/views/game_view.yaml";

/// The word the person's agent changes in the Files panel, as the shipped file writes it and as the agent writes it.
const SHIPPED_FILES_WORD: &str = "title: \"FILES\"";
const SAVED_FILES_WORD: &str = "title: \"PROJECT FILES\"";
const SHIPPED_FILES_TITLE: &str = "FILES";
const SAVED_FILES_TITLE: &str = "PROJECT FILES";
/// The class the agent adds to the region the tree stands in.
const SHIPPED_FILES_CLASS: &str = "      id: region\n";
const SAVED_FILES_CLASS: &str = "      id: region\n      class: chrome-gap-group\n";
const SAVED_CLASS_NAME: &str = "chrome-gap-group";

/// The same two edits in the Game panel.
const SHIPPED_GAME_WORD: &str = "title: \"GAME\"";
const SAVED_GAME_WORD: &str = "title: \"THE GAME\"";
const SAVED_GAME_TITLE: &str = "THE GAME";
const SHIPPED_GAME_CLASS: &str = "id: play_block\n          class: chrome-gap-tight";
const SAVED_GAME_CLASS: &str = "id: play_block\n          class: chrome-gap-group";

/// The file the person has open in the Files workspace.
const PAGE: &str = "notes/readme.md";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// Every text the view `view` draws.
fn texts_of(app: &mut App, view: &str) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == view).map(|(text, _)| text.0.clone()).collect()
}

/// The node of `view` that has `id`.
fn node(app: &mut App, view: &str, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == view && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

fn go_to(app: &mut App, command: &str, workspace: Workspace) {
    let command = commands::by_id(command).unwrap_or_else(|| panic!("`{command}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    settle_support::settle(app);
    assert_eq!(*app.world().resource::<Workspace>(), workspace, "the workspace is open");
}

/// Save `edits` of `(file, shipped, saved)` into the checkout, and say what each file holds now.
fn save(editor: &Editor, edits: &[(&'static str, &str, &str)]) -> Vec<(&'static str, String)> {
    let mut saved = Vec::new();
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        let text = text.replacen(shipped, edited, 1);
        std::fs::write(file_in(editor, file), &text).expect("a saved file");
        saved.push((*file, text));
    }
    saved
}

/// **The Files workspace, with the page open and its row the tree's selection.**
fn with_the_page_open(name: &str, development_mode: bool) -> Editor {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor(name, development_mode, None);
    let root = editor.app.world().resource::<Project>().root.clone();
    std::fs::create_dir_all(root.join("notes")).expect("a folder");
    std::fs::write(root.join(PAGE), "# a page\n").expect("a page");
    go_to(&mut editor.app, "workspace.files", Workspace::Files);
    let listed = pump_until(&mut editor.app, SHOWN_WITHIN, |app| selected_row(app).is_some() || tree_lists_the_page(app));
    assert!(listed.is_some(), "the tree never listed the page the project holds");
    files::open_file(editor.app.world_mut(), PAGE).unwrap_or_else(|e| panic!("{e}"));
    let selected = pump_until(&mut editor.app, SHOWN_WITHIN, |app| selected_row(app) == Some(files::key_of(PAGE)));
    assert!(selected.is_some(), "the tree never selected the open page");
    editor
}

fn tree_lists_the_page(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query_filtered::<&TreeNames, With<FilesTree>>().iter(world).any(|names| names.names.contains_key(&files::key_of(PAGE)))
}

/// The key of the row the Files tree has selected.
fn selected_row(app: &mut App) -> Option<u64> {
    let world = app.world_mut();
    world.query_filtered::<&TableSelection, With<FilesTree>>().iter(world).filter_map(|selection| selection.iter().next()).next()
}

fn the_tree(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<FilesTree>>().iter(world).next()
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_files_panel_and_keep_its_selection() {
    let mut editor = with_the_page_open("files_view_reloads_live", true);
    assert!(texts_of(&mut editor.app, "files_panel").iter().any(|t| t == SHIPPED_FILES_TITLE), "the panel draws its title from its view");
    let tree = the_tree(&mut editor.app).expect("the tree");

    let saved = save(&editor, &[(FILES_WORDS, SHIPPED_FILES_WORD, SAVED_FILES_WORD), (FILES_VIEW, SHIPPED_FILES_CLASS, SAVED_FILES_CLASS)]);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts_of(app, "files_panel").iter().any(|t| t == SAVED_FILES_TITLE) && the_tree(app).is_some_and(|now| now != tree)
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the panel: {:?}", texts_of(&mut editor.app, "files_panel"));
    assert!(!texts_of(&mut editor.app, "files_panel").iter().any(|t| t == SHIPPED_FILES_TITLE), "the shipped word is gone from the panel");

    let region = node(&mut editor.app, "files_panel", "region").expect("the region the tree stands in");
    let class = editor.app.world().get::<StyleClass>(region).expect("the region has a class");
    assert!(class.has(SAVED_CLASS_NAME), "the region wears the saved class: {class:?}");

    // The person's place: the same file is selected in the new tree.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| selected_row(app) == Some(files::key_of(PAGE)));
    assert!(kept.is_some(), "the redrawn tree lost the selection of the open page: {:?}", selected_row(&mut editor.app));

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, text) in &saved {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), text, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_game_panel_and_its_writers_fill_it_again() {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor("game_view_reloads_live", true, None);
    go_to(&mut editor.app, "workspace.game", Workspace::Game);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node(app, "game_view", "pane").is_some() && !status_text(app).is_empty());
    assert!(drawn.is_some(), "the Game panel never drew from its view, or its writers never filled the status");
    let pane = node(&mut editor.app, "game_view", "pane").expect("the panel's pane");
    let status = status_text(&mut editor.app);

    save(&editor, &[(GAME_WORDS, SHIPPED_GAME_WORD, SAVED_GAME_WORD), (GAME_VIEW, SHIPPED_GAME_CLASS, SAVED_GAME_CLASS)]);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts_of(app, "game_view").iter().any(|t| t == SAVED_GAME_TITLE) && node(app, "game_view", "pane").is_some_and(|now| now != pane)
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the Game panel: {:?}", texts_of(&mut editor.app, "game_view"));
    let block = node(&mut editor.app, "game_view", "play_block").expect("the PLAY block");
    let class = editor.app.world().get::<StyleClass>(block).expect("the block has a class");
    assert!(class.has(SAVED_CLASS_NAME), "the PLAY block wears the saved class: {class:?}");
    let filled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| status_text(app) == status);
    assert!(filled.is_some(), "the new status node was never written by its writer: {:?} against {status:?}", status_text(&mut editor.app));
    assert!(
        editor.app.world_mut().query_filtered::<Entity, With<GameRootPane>>().iter(editor.app.world()).count() == 1,
        "one pane, the new one"
    );
}

/// What the Game panel's status line says.
fn status_text(app: &mut App) -> String {
    let world = app.world_mut();
    world.query_filtered::<&Text, With<GameStatus>>().iter(world).map(|text| text.0.clone()).collect::<Vec<_>>().join("")
}

#[test]
fn a_release_draws_the_compiled_files_panel_and_not_the_checkouts() {
    let mut editor = with_the_page_open("files_view_release", false);
    let words = std::fs::read_to_string(file_in(&editor, FILES_WORDS)).expect("the copied words file");
    std::fs::write(file_in(&editor, FILES_WORDS), words.replacen(SHIPPED_FILES_WORD, SAVED_FILES_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts_of(app, "files_panel").iter().any(|t| t == SAVED_FILES_TITLE));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts_of(&mut editor.app, "files_panel").iter().any(|t| t == SHIPPED_FILES_TITLE), "and the panel still says what it was compiled to say");
}
