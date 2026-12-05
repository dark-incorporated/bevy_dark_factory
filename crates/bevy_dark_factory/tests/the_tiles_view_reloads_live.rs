//! **The Kit tiles tab's panel is a view, and a word and a class saved in the checkout redraw it while the person's place stays** (HC-21, #788;
//! `docs/design/hot-chrome.md` C4).
//!
//! The Tiles and Meshes tabs share the left panel `src/views/tiles_inspector.yaml` (its words are `src/words/tiles.yaml`). With
//! `DevModePlugin` on a copy of the checkout, the panel is up on the Meshes tab with the detail pane scrolled and a library entry selected.
//! One word of the words file and one class of the view file are saved; within the follow sweep the panel is a new node, titled with the
//! saved word, its summary line wearing the saved class, the detail pane at the scroll the person left it at and drawing the same entry, and
//! still showing: a panel a view builds again does not start shut.
//!
//! The right panel (`src/views/tiles_list.yaml`, the list of pieces and its shelf strip) and the tile in hand (`src/views/tiles_tile_detail.yaml`, the
//! Tiles tab's detail) are the same: a word and a class saved redraw each, and the rows the Rust fills into the list come back.
//!
//! Without the checkout's words and view the title is the compiled `INSPECTOR`: the shipped view is what a release draws.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR, sha256_hex};
use bevy_dark_factory::project::Project;
use bevy_dark_factory::tiles::{self, ImportState, Mode};
use bevy_gooey::StyleClass;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const VIEW_FILE: &str = "src/views/tiles_inspector.yaml";
const WORDS_FILE: &str = "src/words/tiles.yaml";
/// What the panel calls itself to a screen reader: the one string of the panel that is not drawn.
const PANEL_LABEL: &str = "CONTROLS";
const SHIPPED_TITLE: &str = "INSPECTOR";
const SAVED_TITLE: &str = "WORKBENCH";
const SHIPPED_CLASS: &str = "tiles-inspector-summary";
const SAVED_CLASS: &str = "tiles-inspector-quiet";
/// Where the person has scrolled the detail pane to, in logical px.
const SCROLLED_TO: f32 = 37.0;
/// **A window short enough that the detail pane scrolls**: layout clamps a scroll position to what the content overflows by, so a pane that fits its window
/// cannot keep a scroll the person made, and the test could not tell a carried scroll from a clamped one.
const SHORT_WINDOW_H: u32 = 300;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The left panel of the Tiles and Meshes tabs, once it is showing: the one laid-out node that names itself `CONTROLS`.
fn panel(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut nodes = world.query::<(Entity, &AccessibleLabel, &Node)>();
    let shown: Vec<Entity> = nodes.iter(world).filter(|(_, label, node)| label.0 == PANEL_LABEL && node.display != Display::None).map(|(entity, ..)| entity).collect();
    (shown.len() == 1).then(|| shown[0])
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

/// The panel's child that scrolls: the detail pane.
fn detail_of(app: &App, panel: Entity) -> Option<Entity> {
    children_of(app, panel).into_iter().find(|child| app.world().get::<ScrollPosition>(*child).is_some())
}

/// The panel's child that wears `class`: the summary line.
fn child_with_class(app: &App, panel: Entity, class: &str) -> Option<Entity> {
    children_of(app, panel).into_iter().find(|child| app.world().get::<StyleClass>(*child).is_some_and(|classes| classes.has(class)))
}

/// Every text under `root`, in tree order.
fn texts_under(app: &App, root: Entity) -> Vec<String> {
    descendants(app, root).into_iter().filter_map(|entity| app.world().get::<Text>(entity).map(|text| text.0.clone())).collect()
}

/// The panel with a library entry selected on the Meshes tab, its detail pane drawn.
fn ready(editor: &mut Editor) -> (Entity, Vec<String>, String) {
    let app = &mut editor.app;
    app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Meshes).expect("the Meshes tab opens");
    let id = app.world().resource::<Project>().library.descriptors.first().map(|d| d.id.clone()).expect("the fixture carries a descriptor");
    app.world_mut().resource_mut::<ImportState>().selected_library_id = Some(id.clone());
    let up = pump_until(app, SHOWN_WITHIN, |app| {
        panel(app).is_some_and(|panel| texts_under(app, panel).iter().any(|text| text.contains(&id)) && detail_of(app, panel).is_some())
    });
    assert!(up.is_some(), "the Meshes tab never drew the selected entry `{id}` in the left panel from its view");
    let before = panel(app).expect("the left panel");
    (before, texts_under(app, before), id)
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_tiles_panel_and_keep_its_place() {
    let mut editor = editor("tiles_view_reloads", true, None);
    let (before, shipped_texts, id) = ready(&mut editor);
    bevy_dark_factory::harness::resize_surface(&mut editor.app, crate::chrome_checkout_support::WINDOW.0, SHORT_WINDOW_H).expect("the window shrinks");
    crate::settle_support::settle(&mut editor.app);
    assert!(shipped_texts.iter().any(|text| text == SHIPPED_TITLE), "the compiled view titles the panel {SHIPPED_TITLE}: {shipped_texts:?}");
    let detail = detail_of(&editor.app, before).expect("the detail pane");
    editor.app.world_mut().entity_mut(detail).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    crate::settle_support::settle(&mut editor.app);
    assert_eq!(editor.app.world().get::<ScrollPosition>(detail).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the detail pane overflows its short window, so layout keeps the scroll the person made");
    assert!(child_with_class(&editor.app, before, SHIPPED_CLASS).is_some(), "the shipped summary line wears `{SHIPPED_CLASS}`");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_TITLE), "the fixture edits the title the file holds: {words}");
    let saved_words = words.replace(&format!("\"{SHIPPED_TITLE}\""), &format!("\"{SAVED_TITLE}\""));
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the file holds: {view}");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        panel(app).is_some_and(|now| now != before && texts_under(app, now).iter().any(|text| text == SAVED_TITLE) && child_with_class(app, now, SAVED_CLASS).is_some())
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the panel; the title now reads {:?}", panel(&mut editor.app).map(|panel| texts_under(&editor.app, panel)));
    let after = panel(&mut editor.app).expect("the panel again");
    assert!(child_with_class(&editor.app, after, SHIPPED_CLASS).is_none(), "the old class is gone from the new panel");

    let scrolled = detail_of(&editor.app, after).expect("the new detail pane");
    assert_eq!(editor.app.world().get::<ScrollPosition>(scrolled).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the respawn kept where the person had scrolled the pane to");
    let settled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        panel(app).is_some_and(|now| texts_under(app, now).iter().any(|text| text.contains(&id)))
    });
    assert!(settled.is_some(), "the new pane never drew the selected entry `{id}` again");
    assert_eq!(editor.app.world().resource::<ImportState>().selected_library_id.as_deref(), Some(id.as_str()), "the selection is the person's, and the redraw left it");

    for (file, saved) in [(WORDS_FILE, &saved_words), (VIEW_FILE, &saved_view)] {
        let files = editor.app.world().resource::<ChromeFiles>();
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the saved file"), saved.as_str(), "the table holds the saved bytes of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).unwrap_or_else(|| panic!("a verdict on the saved {file}")).clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, sha256_hex(saved.as_bytes()), "the verdict of {file} names the bytes in use");
    }
}

#[test]
fn a_release_draws_the_compiled_panel_and_not_the_checkouts() {
    let mut editor = editor("tiles_view_release", false, None);
    let (before, ..) = ready(&mut editor);
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replace(&format!("\"{SHIPPED_TITLE}\""), &format!("\"{SAVED_TITLE}\""))).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| panel(app).is_some_and(|now| now != before || texts_under(app, now).iter().any(|text| text == SAVED_TITLE)));
    assert!(moved.is_none(), "a release read the checkout's words");
}

const LIST_VIEW_FILE: &str = "src/views/tiles_list.yaml";
/// What the right panel calls itself to a screen reader. The Tiles tab's chip is called `TILES` too, so the panel is the one of these that is as wide as a
/// list panel.
const LIST_LABEL: &str = "TILES";
const LIST_WIDTH_PX: f32 = 264.0;
const SHIPPED_LIST_HEADING: &str = "PIECES";
const SAVED_LIST_HEADING: &str = "SHELF";
const SHIPPED_BATCH_CLASS: &str = "tiles-list-batch";
const SAVED_BATCH_CLASS: &str = "tiles-list-batch-quiet";

const DETAIL_VIEW_FILE: &str = "src/views/tiles_tile_detail.yaml";
const SHIPPED_NONE_WORD: &str = "no tile open — press N to start one";
const SAVED_NONE_WORD: &str = "nothing open yet";
const SHIPPED_DETAIL_CLASS: &str = "class: chrome-scroll\n  props";
const SAVED_DETAIL_CLASS: &str = "class: chrome-scroll tiles-detail-quiet\n  props";
const SAVED_DETAIL_CLASS_NAME: &str = "tiles-detail-quiet";

/// The right panel of the Tiles and Meshes tabs, once it is showing: the one laid-out node that names itself `TILES`.
fn list_panel(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut nodes = world.query::<(Entity, &AccessibleLabel, &Node)>();
    let shown: Vec<Entity> = nodes.iter(world).filter(|(_, label, node)| label.0 == LIST_LABEL && node.width == Val::Px(LIST_WIDTH_PX) && node.display != Display::None).map(|(entity, ..)| entity).collect();
    (shown.len() == 1).then(|| shown[0])
}

/// A node under `root` that wears `class`.
fn under_with_class(app: &App, root: Entity, class: &str) -> Option<Entity> {
    descendants(app, root).into_iter().find(|entity| app.world().get::<StyleClass>(*entity).is_some_and(|classes| classes.has(class)))
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_list_panel_and_bring_its_rows_back() {
    let mut editor = editor("tiles_list_view_reloads", true, None);
    let app = &mut editor.app;
    app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Meshes).expect("the Meshes tab opens");
    let id = app.world().resource::<Project>().library.descriptors.first().map(|d| d.id.clone()).expect("the fixture carries a descriptor");
    app.world_mut().resource_mut::<ImportState>().selected_library_id = Some(id.clone());
    let up = pump_until(app, SHOWN_WITHIN, |app| list_panel(app).is_some_and(|panel| texts_under(app, panel).iter().any(|text| text == &id) && texts_under(app, panel).iter().any(|text| text.starts_with("MESHES ("))));
    assert!(up.is_some(), "the Meshes tab never drew the library row `{id}` and the shelf strip in the right panel from its view: {:?}", list_panel(app).map(|panel| texts_under(app, panel)));
    let before = list_panel(app).expect("the right panel");
    let shipped = texts_under(app, before);
    assert!(shipped.iter().any(|text| text == SHIPPED_LIST_HEADING), "the compiled view heads the list {SHIPPED_LIST_HEADING}: {shipped:?}");
    assert!(shipped.iter().any(|text| text.starts_with("NOT IMPORTED (")), "the strip names the shelf the Meshes tab imports from: {shipped:?}");
    assert!(under_with_class(app, before, SHIPPED_BATCH_CLASS).is_some(), "the shipped batch readout wears `{SHIPPED_BATCH_CLASS}`");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(&format!("\"{SHIPPED_LIST_HEADING}\"")), "the fixture edits the heading the file holds: {words}");
    let saved_words = words.replace(&format!("\"{SHIPPED_LIST_HEADING}\""), &format!("\"{SAVED_LIST_HEADING}\""));
    let view = std::fs::read_to_string(file_in(&editor, LIST_VIEW_FILE)).expect("the copied view file");
    let saved_view = view.replacen(&format!("class: chrome-gap-tight {SHIPPED_BATCH_CLASS}"), &format!("class: chrome-gap-tight {SAVED_BATCH_CLASS}"), 1);
    assert_ne!(saved_view, view, "the fixture edits the class the view holds");
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    std::fs::write(file_in(&editor, LIST_VIEW_FILE), &saved_view).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        list_panel(app).is_some_and(|now| {
            let texts = texts_under(app, now);
            now != before && texts.iter().any(|text| text == SAVED_LIST_HEADING) && texts.iter().any(|text| text == &id) && texts.iter().any(|text| text.starts_with("MESHES ("))
                && under_with_class(app, now, SAVED_BATCH_CLASS).is_some()
        })
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the list panel with its rows and strip; it reads {:?}", list_panel(&mut editor.app).map(|panel| texts_under(&editor.app, panel)));
    assert_eq!(editor.app.world().resource::<ImportState>().selected_library_id.as_deref(), Some(id.as_str()), "the selection is the person's, and the redraw left it");
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_tile_in_hand() {
    let mut editor = editor("tiles_detail_view_reloads", true, None);
    let app = &mut editor.app;
    app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Tiles).expect("the Tiles tab opens");
    let drawn = pump_until(app, SHOWN_WITHIN, |app| panel(app).is_some_and(|panel| texts_under(app, panel).iter().any(|text| text == SHIPPED_NONE_WORD)));
    assert!(drawn.is_some(), "the Tiles tab never said `{SHIPPED_NONE_WORD}` from its view: {:?}", panel(app).map(|panel| texts_under(app, panel)));
    let before = panel(app).expect("the left panel");
    let detail_before = detail_of(app, before).expect("the detail pane");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_NONE_WORD), "the fixture edits the sentence the file holds: {words}");
    let saved_words = words.replace(SHIPPED_NONE_WORD, SAVED_NONE_WORD);
    let view = std::fs::read_to_string(file_in(&editor, DETAIL_VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_DETAIL_CLASS), "the fixture edits the class the view holds");
    let saved_view = view.replacen(SHIPPED_DETAIL_CLASS, SAVED_DETAIL_CLASS, 1);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    std::fs::write(file_in(&editor, DETAIL_VIEW_FILE), &saved_view).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        panel(app).is_some_and(|now| {
            let texts = texts_under(app, now);
            texts.iter().any(|text| text == SAVED_NONE_WORD) && !texts.iter().any(|text| text == SHIPPED_NONE_WORD) && under_with_class(app, now, SAVED_DETAIL_CLASS_NAME).is_some()
        })
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the tile in hand; it reads {:?}", panel(&mut editor.app).map(|panel| texts_under(&editor.app, panel)));
    let now = panel(&mut editor.app).expect("the left panel again");
    let detail_now = detail_of(&editor.app, now).expect("the detail pane again");
    assert_ne!(detail_now, detail_before, "the view's nodes were drawn again");
}
