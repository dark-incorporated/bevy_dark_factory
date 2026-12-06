//! **The Design workspace is drawn from views, and a word or a class saved in the checkout redraws its panels, with the person's place kept** (HC-30, #797;
//! `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the Design workspace is open on a level's page, with the board scrolled and the tree's row for that level chosen. One word of
//! `src/words/design_page.yaml` is saved with other text, and the page's header says the new text. One class of `src/views/design_tree.yaml` and one
//! of `src/views/design_board.yaml` are each saved as another, and the tree and the board are new nodes, with the row still chosen, the page still the
//! level's and the board still where the person scrolled it to. A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::design_view::{DesignTree, DesignView, show_file};
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::project::Project;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{TableSelection, ViewNodeOrigin};
use blueprint_model::board::{self, Board, Entry};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const PAGE_WORDS: &str = "src/words/design_page.yaml";
const TREE_VIEW: &str = "src/views/design_tree.yaml";
const BOARD_VIEW: &str = "src/views/design_board.yaml";
const SHIPPED_WORD: &str = "As an agent reads it";
const SAVED_WORD: &str = "Read it as an agent would";
const SHIPPED_TREE_CLASS: &str = "id: tree_holder\n      class: chrome-gap-tight";
const SAVED_TREE_CLASS: &str = "id: tree_holder\n      class: chrome-gap-group";
const SHIPPED_BOARD_CLASS: &str = "id: body\n          class: chrome-gap-tight";
const SAVED_BOARD_CLASS: &str = "id: body\n          class: chrome-gap-group";
const LEVEL: &str = "design/levels/m/style.md";
const LEVEL_FOLDER: &str = "design/levels/m";
/// Where the person has scrolled the board to, in logical px.
const SCROLLED_TO: f32 = 11.0;
/// How many pictures the level's board holds, enough that it is taller than the panel.
const PICTURES: usize = 12;
/// The frames a workspace switch is given to settle.
const SWITCH_FRAMES: usize = 12;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The level has a page and a board of [`PICTURES`] pictures, written before the workspace is opened.
fn give_the_level_a_page_and_a_board(editor: &mut Editor) {
    let root = editor.app.world().resource::<Project>().root.clone();
    std::fs::create_dir_all(root.join("design/levels/m/board")).expect("a level folder");
    std::fs::write(root.join(LEVEL), "# Yard\n\nSodium light.\n").expect("a style page");
    std::fs::write(root.join("design/style.md"), "# The game\n").expect("the game's page");
    let mut level = Board::default();
    for n in 0..PICTURES {
        let rel = format!("design/levels/m/board/p{n}.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 120, 40, 255])).save(root.join(&rel)).expect("a picture");
        level.add(Entry::new(&rel, &format!("picture {n}")), None).expect("a board entry");
    }
    level.save(&root.join(board::file_of(LEVEL_FOLDER))).expect("a board");
    editor.app.world().resource::<bevy_dark_factory::project_index::ProjectIndex>().set_sweep(bevy_dark_factory::project_index::MIN_SWEEP);
}

fn open_the_design_workspace(app: &mut App) {
    let id = format!("workspace.{}", Workspace::Design.id());
    let command = commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    for _ in 0..SWITCH_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<Workspace>(), &Workspace::Design, "`{id}` did not open the Design workspace");
}

/// The one node a design view drew under `id`.
fn node(app: &mut App, view: &str, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query::<(Entity, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == view && origin.id.as_deref() == Some(id)).map(|(e, _)| e).collect();
    found.first().copied()
}

fn says(app: &mut App, words: &str) -> bool {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).any(|text| text.0 == words)
}

fn gap_of(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).expect("the holder is a node").row_gap
}

fn chosen_row(app: &mut App) -> Option<TableSelection> {
    let world = app.world_mut();
    let tree = world.query_filtered::<Entity, With<DesignTree>>().single(world).ok()?;
    world.get::<TableSelection>(tree).cloned()
}

fn save_a_class(editor: &mut Editor, file: &str, shipped: &str, saved: &str) -> String {
    let view = std::fs::read_to_string(file_in(editor, file)).expect("the copied view file");
    assert!(view.contains(shipped), "the fixture edits the class {file} holds: {view}");
    let saved_view = view.replace(shipped, saved);
    std::fs::write(file_in(editor, file), &saved_view).expect("a saved view file");
    saved_view
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_design_panels() {
    let mut editor = editor("design_view_reloads_live", true, None);
    give_the_level_a_page_and_a_board(&mut editor);
    open_the_design_workspace(&mut editor.app);
    show_file(editor.app.world_mut(), LEVEL, None);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node(app, "design_tree", "tree_holder").is_some() && node(app, "design_board", "scroll").is_some() && says(app, SHIPPED_WORD) && says(app, "picture 11"));
    assert!(drawn.is_some(), "the Design workspace never drew its three panels from their views");
    let chosen = chosen_row(&mut editor.app).expect("the level's row is chosen");
    let holder_before = node(&mut editor.app, "design_tree", "tree_holder").expect("the tree's holder");
    let shipped_tree_gap = gap_of(&editor.app, holder_before);
    let scroll = node(&mut editor.app, "design_board", "scroll").expect("the board's scroll");
    editor.app.world_mut().entity_mut(scroll).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    let body_before = node(&mut editor.app, "design_board", "body").expect("the board's body");
    let shipped_board_gap = gap_of(&editor.app, body_before);

    // One word.
    let words = std::fs::read_to_string(file_in(&editor, PAGE_WORDS)).expect("the copied words file");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds: {words}");
    let saved_words = words.replace(SHIPPED_WORD, SAVED_WORD);
    std::fs::write(file_in(&editor, PAGE_WORDS), &saved_words).expect("a saved words file");
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(said.is_some(), "the saved word never reached the page's header");
    assert!(!says(&mut editor.app, SHIPPED_WORD), "the header still says the word it shipped with");

    // One class in the tree's view and one in the board's.
    let saved_tree = save_a_class(&mut editor, TREE_VIEW, SHIPPED_TREE_CLASS, SAVED_TREE_CLASS);
    let saved_board = save_a_class(&mut editor, BOARD_VIEW, SHIPPED_BOARD_CLASS, SAVED_BOARD_CLASS);
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        node(app, "design_tree", "tree_holder").is_some_and(|now| now != holder_before) && node(app, "design_board", "body").is_some_and(|now| now != body_before)
    });
    assert!(respawned.is_some(), "the saved classes never respawned the tree's holder and the board's body");
    let holder = node(&mut editor.app, "design_tree", "tree_holder").expect("the holder again");
    let body = node(&mut editor.app, "design_board", "body").expect("the body again");
    assert_ne!(gap_of(&editor.app, holder), shipped_tree_gap, "the new holder stands its children the saved gap apart");
    assert_ne!(gap_of(&editor.app, body), shipped_board_gap, "the new body stands its children the saved gap apart");
    let again = pump_until(&mut editor.app, SHOWN_WITHIN, |app| chosen_row(app).is_some() && says(app, SAVED_WORD));
    assert!(again.is_some(), "the redrawn tree never chose a row again, or the page lost the saved word");
    assert_eq!(chosen_row(&mut editor.app).map(|c| c.iter().next()), Some(chosen.iter().next()), "the redraw kept the row the person had chosen");
    assert_eq!(editor.app.world().resource::<DesignView>().selected(), Some(LEVEL), "the page is still the level's");
    let scroll_after = node(&mut editor.app, "design_board", "scroll").expect("the board's scroll again");
    assert_eq!(editor.app.world().get::<ScrollPosition>(scroll_after).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the redraw kept where the person had scrolled the board to");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(PAGE_WORDS, &saved_words), (TREE_VIEW, &saved_tree), (BOARD_VIEW, &saved_board)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the file"), saved.as_str(), "the table holds the saved bytes of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the file in use");
    }
}

#[test]
fn a_release_draws_the_compiled_design_words_and_not_the_checkouts() {
    let mut editor = editor("design_view_release", false, None);
    give_the_level_a_page_and_a_board(&mut editor);
    open_the_design_workspace(&mut editor.app);
    show_file(editor.app.world_mut(), LEVEL, None);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SHIPPED_WORD));
    assert!(drawn.is_some(), "the Design workspace never drew its header from its view");
    let words = std::fs::read_to_string(file_in(&editor, PAGE_WORDS)).expect("the copied words file");
    std::fs::write(file_in(&editor, PAGE_WORDS), words.replace(SHIPPED_WORD, SAVED_WORD)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| says(app, SAVED_WORD));
    assert!(moved.is_none(), "a release read the checkout's words");
}
