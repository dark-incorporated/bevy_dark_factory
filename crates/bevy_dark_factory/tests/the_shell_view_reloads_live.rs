//! **The shell's side panels are views, and saving their files in the checkout redraws them** (HC-27, #794; `docs/design/hot-chrome.md` C4 to C8).
//!
//! The Map door's outliner is `src/views/outliner.yaml`, its words `src/words/outliner.yaml`. In development mode an agent changes one word and one class
//! in it while the Map door is up with a piece selected: within the follow sweep the section is drawn again with the new word and the new class, and the
//! person's place stays: the panel's scroll position, the piece that is selected and the row that shows it, and the query typed into the search box.

use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::editor::MapControlsPane;
use bevy_dark_factory::outliner::{Outliner, OutlinerItem, OutlinerTree, placement_key};
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::selection::Selection;
use bevy_gooey::{StyleClass, TableSelection, ValueChange, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, WINDOW, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/outliner.yaml";
const WORDS_FILE: &str = "src/words/outliner.yaml";

/// The word and the class the agent changes, as the shipped files write them and as the agent writes them.
const SHIPPED_WORD: &str = "heading: \"OUTLINER\"";
const SAVED_WORD: &str = "heading: \"OUTLINE\"";
const SHIPPED_HEADING: &str = "OUTLINER";
const SAVED_HEADING: &str = "OUTLINE";
const SHIPPED_CLASS: &str = "class: chrome-gap-tight";
const SAVED_CLASS: &str = "class: chrome-gap-row";
const SHIPPED_CLASS_NAME: &str = "chrome-gap-tight";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// Where the person has scrolled the Map door's panel to, in logical px.
const SCROLLED_TO: f32 = 12.0;

/// The window's height, short enough that the panel has more than it shows.
const SHORT_WINDOW_PX: u32 = 420;

/// What the person typed into the search box.
const QUERY: &str = "wall";

/// The piece the map holds and the person selects.
const PIECE: &str = "site/wall";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The node of `view` that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "outliner" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Every text the outliner's view draws.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == "outliner").map(|(text, _)| text.0.clone()).collect()
}

/// **An editor on a map with one piece**, in development mode on a copy of the chrome, with View ▸ Show outliner asked for.
fn on_the_map(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor(PIECE, "alpha").place(PIECE, (1.0, 1.0)).build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, SHORT_WINDOW_PX).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    let mut editor = Editor { app, checkout };

    let row = {
        let world = editor.app.world_mut();
        world.query_filtered::<Entity, With<OutlinerItem>>().single(world).expect("the View menu carries one Show outliner row")
    };
    editor.app.world_mut().commands().trigger(ValueChange { source: row, value: true, is_final: true });
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node(app, "heading").is_some() && node(app, "tree").is_some());
    assert!(drawn.is_some(), "the outliner never drew its section from its view");
    editor
}

/// Whether the Map door's panel has more to scroll than it shows.
fn pane_scrolls(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query_filtered::<&ComputedNode, With<MapControlsPane>>().iter(world).next().is_some_and(|n| n.content_size().y > n.size().y + SCROLLED_TO / n.inverse_scale_factor().max(f32::EPSILON))
}

fn the_pane(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<MapControlsPane>>().single(world).expect("one Map door panel")
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_panel_and_keep_its_place() {
    let mut editor = on_the_map("shell_view_reloads_live");

    // The person's place: a piece selected through its row, a query in the search box, the panel scrolled.
    let id = editor.app.world().resource::<OpenMap>().map.placements.first().map(|p| p.id.clone()).expect("the map holds the piece");
    let tree = {
        let world = editor.app.world_mut();
        world.query_filtered::<Entity, With<OutlinerTree>>().single(world).expect("one outliner tree")
    };
    editor.app.world_mut().commands().trigger(ValueChange { source: tree, value: TableSelection::of(placement_key(&id)), is_final: true });
    let search = node(&mut editor.app, "search").expect("the search box");
    editor.app.world_mut().commands().trigger(ValueChange { source: search, value: QUERY.to_owned(), is_final: false });
    settle_support::settle(&mut editor.app);
    assert_eq!(editor.app.world().resource::<Selection>().ids(), std::slice::from_ref(&id), "the row selected its piece");
    let scrolls = pump_until(&mut editor.app, SHOWN_WITHIN, pane_scrolls);
    assert!(scrolls.is_some(), "the Map door's panel never had more than a window's worth to show");
    let pane = the_pane(&mut editor.app);
    editor.app.world_mut().entity_mut(pane).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    let block = node(&mut editor.app, "block").expect("the outliner's block");
    let before = texts(&mut editor.app);
    assert!(before.iter().any(|t| t == SHIPPED_HEADING), "the section says `{SHIPPED_HEADING}` before the edit: {before:?}");

    for (file, shipped, edited) in [(VIEW_FILE, SHIPPED_CLASS, SAVED_CLASS), (WORDS_FILE, SHIPPED_WORD, SAVED_WORD)] {
        let text = std::fs::read_to_string(file_in(&editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        std::fs::write(file_in(&editor, file), text.replacen(shipped, edited, 1)).expect("a saved file");
    }

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_HEADING) && node(app, "block").is_some_and(|now| now != block));
    assert!(redrawn.is_some(), "the saved word and class never redrew the section");
    assert!(!texts(&mut editor.app).iter().any(|t| t == SHIPPED_HEADING), "the shipped word is gone from the section");
    let block_now = node(&mut editor.app, "block").expect("the block again");
    let class = editor.app.world().get::<StyleClass>(block_now).expect("the block has a class");
    assert!(class.has(SAVED_CLASS_NAME) && !class.has(SHIPPED_CLASS_NAME), "the block wears the saved class: {class:?}");

    // The person's place is where they left it.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let pane = the_pane(app);
        app.world().get::<ScrollPosition>(pane).map(|p| p.0) == Some(Vec2::new(0.0, SCROLLED_TO))
    });
    let pane_now = the_pane(&mut editor.app);
    assert!(kept.is_some(), "the respawn kept where the person had scrolled to: {:?}", editor.app.world().get::<ScrollPosition>(pane_now));
    assert_eq!(editor.app.world().resource::<Selection>().ids(), std::slice::from_ref(&id), "the same piece is still selected");
    let query = {
        let world = editor.app.world_mut();
        world.query::<&Outliner>().single(world).expect("one outliner").query.clone()
    };
    assert_eq!(query, QUERY, "the search the person typed is still the outliner's query");
    let shown = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let world = app.world_mut();
        let tree = world.query_filtered::<Entity, With<OutlinerTree>>().single(world);
        tree.ok().and_then(|tree| world.get::<TableSelection>(tree)).is_some_and(|selected| selected.contains(placement_key(&id)))
    });
    assert!(shown.is_some(), "the redrawn tree does not show the selected piece's row as selected");
}
