//! **The workspace strip and the candidate list's rows are views, and a word and a class saved in the checkout redraw them while the person's place stays**
//! (HC-21, #788; `docs/design/hot-chrome.md` C4).
//!
//! The strip (`src/views/tiles_workspace_strip.yaml`, a tab to each panel and the cue that names the other workspace) and the rows of the Tiles tab's list
//! (`src/views/tiles_list.yaml`, drawn from the source `tiles_list_rows`) are built by gooey from the view files, and their words are `src/words/tiles.yaml`.
//! With `DevModePlugin` on a copy of the checkout, one word of the words file and one class of the view file are saved: the strip's cue says the saved word,
//! the tabs row wears the saved class and still has its one `Selected` tab; the list's `+ New Tile` row says the saved word, and the page the person is on
//! is the one they were on.
//!
//! Without the checkout's words and views the strip says the compiled `Switch to`: the shipped view is what a release draws.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::build::Build;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::tiles::{self, CandidateList, Mode, NewTileRow, OtherWorkspaceMark, Tab};
use bevy_gooey::StyleClass;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const STRIP_VIEW_FILE: &str = "src/views/tiles_workspace_strip.yaml";
const LIST_VIEW_FILE: &str = "src/views/tiles_list.yaml";
const WORDS_FILE: &str = "src/words/tiles.yaml";
const SHIPPED_CUE: &str = "Switch to";
const SAVED_CUE: &str = "Cross to";
const SHIPPED_NEW_TILE: &str = "+ New Tile";
const SAVED_NEW_TILE: &str = "+ Another Tile";
const TABS_CLASS_LINE: &str = "      class: chrome-gap-tight\n      props: {gap: 0.0}\n      for: tiles_workspace_strip_state.tabs";
const SAVED_CLASS: &str = "tiles-workspace-strip-wide";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

fn children_of(app: &App, entity: Entity) -> Vec<Entity> {
    app.world().get::<Children>(entity).map(|children| children.iter().collect()).unwrap_or_default()
}

fn descendants(app: &App, root: Entity) -> Vec<Entity> {
    let mut found = vec![root];
    let mut at = 0;
    while at < found.len() {
        let next = children_of(app, found[at]);
        found.extend(next);
        at += 1;
    }
    found
}

/// Every text under `root`, in tree order.
fn texts_under(app: &App, root: Entity) -> Vec<String> {
    descendants(app, root).into_iter().filter_map(|entity| app.world().get::<Text>(entity).map(|text| text.0.clone())).collect()
}

/// The strip's cue, once it is drawn: the one node the strip's view marks as the other workspace's name.
fn cue(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<OtherWorkspaceMark>>().iter(world).collect();
    (found.len() == 1).then(|| found[0])
}

/// The row of tabs: the parent of the first tab.
fn tabs_row(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let tab = world.query_filtered::<Entity, With<Tab>>().iter(world).next()?;
    world.get::<ChildOf>(tab).map(ChildOf::parent)
}

/// The one `+ New Tile` row of the list.
fn new_tile_row(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<NewTileRow>>().iter(world).collect();
    (found.len() == 1).then(|| found[0])
}

fn list_entity(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<CandidateList>>().iter(world).collect();
    (found.len() == 1).then(|| found[0])
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_strip_and_keep_its_selected_tab() {
    let mut editor = editor("tiles_strip_reloads", true, None);
    let up = pump_until(&mut editor.app, SHOWN_WITHIN, |app| cue(app).is_some_and(|cue| texts_under(app, cue).iter().any(|text| text == SHIPPED_CUE)));
    assert!(up.is_some(), "the strip never drew its cue `{SHIPPED_CUE}` from its view");
    let before = tabs_row(&mut editor.app).expect("the strip has tabs");
    assert!(!editor.app.world().get::<StyleClass>(before).is_some_and(|classes| classes.has(SAVED_CLASS)), "the shipped tabs row does not wear the saved class");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(&format!("\"{SHIPPED_CUE}\"")), "the fixture edits the word the file holds: {words}");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(&format!("\"{SHIPPED_CUE}\""), &format!("\"{SAVED_CUE}\""))).expect("a saved words file");
    let view = std::fs::read_to_string(file_in(&editor, STRIP_VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(TABS_CLASS_LINE), "the fixture edits the class the file holds: {view}");
    std::fs::write(file_in(&editor, STRIP_VIEW_FILE), view.replace(TABS_CLASS_LINE, &TABS_CLASS_LINE.replace("chrome-gap-tight", &format!("chrome-gap-tight {SAVED_CLASS}")))).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let cue_says = cue(app).is_some_and(|cue| texts_under(app, cue).iter().any(|text| text == SAVED_CUE));
        let row_wears = tabs_row(app).is_some_and(|row| app.world().get::<StyleClass>(row).is_some_and(|classes| classes.has(SAVED_CLASS)));
        cue_says && row_wears
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the strip; the cue now reads {:?}", cue(&mut editor.app).map(|cue| texts_under(&editor.app, cue)));

    let mode = *editor.app.world().resource::<Mode>();
    let settled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let world = app.world_mut();
        let selected: Vec<Mode> = world.query_filtered::<&Tab, With<bevy::ui::Selected>>().iter(world).map(|tab| tab.0).collect();
        selected == vec![mode]
    });
    assert!(settled.is_some(), "the redrawn strip never lit the one tab of the panel the person is on ({} of the tabs)", mode.label());
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_lists_rows_and_keep_the_page() {
    let mut editor = editor("tiles_rows_reload", true, None);
    editor.app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Tiles).expect("the Tiles tab opens");
    let up = pump_until(&mut editor.app, SHOWN_WITHIN, |app| new_tile_row(app).is_some_and(|row| texts_under(app, row).iter().any(|text| text == SHIPPED_NEW_TILE)));
    assert!(up.is_some(), "the Tiles page never drew its `{SHIPPED_NEW_TILE}` row from the list's view");
    let page = editor.app.world().resource::<Build>().browsing;
    assert!(page.is_some(), "the Tiles tab opens on the Tiles page");
    let list_before = list_entity(&mut editor.app).expect("the candidate list");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(&format!("\"{SHIPPED_NEW_TILE}\"")), "the fixture edits the word the file holds: {words}");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(&format!("\"{SHIPPED_NEW_TILE}\""), &format!("\"{SAVED_NEW_TILE}\""))).expect("a saved words file");
    let view = std::fs::read_to_string(file_in(&editor, LIST_VIEW_FILE)).expect("the copied view file");
    let shipped_line = "              props: {ink: accent, role: body}\n              text: !Word tiles.row_new_tile";
    assert!(view.contains(shipped_line), "the fixture edits the node the file holds: {view}");
    std::fs::write(file_in(&editor, LIST_VIEW_FILE), view.replace(shipped_line, &shipped_line.replace("ink: accent", "ink: dim"))).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        list_entity(app).is_some_and(|list| list != list_before) && new_tile_row(app).is_some_and(|row| texts_under(app, row).iter().any(|text| text == SAVED_NEW_TILE))
    });
    assert!(
        redrawn.is_some(),
        "the saved word and view never redrew the list's rows; the `+ New Tile` row now reads {:?}",
        new_tile_row(&mut editor.app).map(|row| texts_under(&editor.app, row))
    );
    assert_eq!(editor.app.world().resource::<Build>().browsing, page, "the page the person is on is theirs, and the redraw left it");
}

#[test]
fn a_release_draws_the_compiled_strip_and_not_the_checkouts() {
    let mut editor = editor("tiles_strip_release", false, None);
    let up = pump_until(&mut editor.app, SHOWN_WITHIN, |app| cue(app).is_some_and(|cue| texts_under(app, cue).iter().any(|text| text == SHIPPED_CUE)));
    assert!(up.is_some(), "the strip never drew its cue `{SHIPPED_CUE}` from its view");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(&format!("\"{SHIPPED_CUE}\""), &format!("\"{SAVED_CUE}\""))).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| cue(app).is_some_and(|cue| texts_under(app, cue).iter().any(|text| text == SAVED_CUE)));
    assert!(moved.is_none(), "a release read the checkout's words");
}
