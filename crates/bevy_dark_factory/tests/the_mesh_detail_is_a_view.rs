//! **The Meshes tab's mesh detail is a view, and a word and a class saved in the checkout redraw it while the selection stays** (HC-21,
//! #788; `docs/design/hot-chrome.md` C4).
//!
//! The detail pane of the left panel (`src/views/tiles_inspector.yaml`) carries the mesh's detail on the Meshes tab. That detail is drawn by
//! `src/views/tiles_mesh_detail.yaml`, whose words are `src/words/tiles.yaml`: the pane holds one `ViewRoot` naming that view, and nothing
//! of the detail is hand-built beside it. With `DevModePlugin` on a copy of the checkout, one word of the words file and one class of the
//! view file are saved; the view is drawn again with them, and the selection is the person's.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::project::Project;
use bevy_dark_factory::tiles::{self, ImportState, Mode};
use bevy_gooey::{StyleClass, ViewRoot};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const MESH_VIEW: &str = "tiles_mesh_detail";
const VIEW_FILE: &str = "src/views/tiles_mesh_detail.yaml";
const WORDS_FILE: &str = "src/words/tiles.yaml";
/// What the panel calls itself to a screen reader: the one string of the panel that is not drawn.
const PANEL_LABEL: &str = "CONTROLS";
/// The words key `tiles.subgrid_heading` is drawn as this heading, and the fixture edits it.
const SHIPPED_HEADING: &str = "SUBGRID";
const SAVED_HEADING: &str = "LATTICE";
/// The class of the description's box in the view, and the one the fixture gives it.
const SHIPPED_CLASS: &str = "tiles-mesh-detail-note-field";
const SAVED_CLASS: &str = "tiles-mesh-detail-quiet";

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

/// The mesh detail's view root: the `ViewRoot` under the panel that names `tiles_mesh_detail`.
fn mesh_root(app: &App, panel: Entity) -> Option<Entity> {
    descendants(app, panel).into_iter().find(|entity| app.world().get::<ViewRoot>(*entity).is_some_and(|root| root.view == MESH_VIEW))
}

/// Every text under `root`, in tree order.
fn texts_under(app: &App, root: Entity) -> Vec<String> {
    descendants(app, root).into_iter().filter_map(|entity| app.world().get::<Text>(entity).map(|text| text.0.clone())).collect()
}

/// The detail pane with the mesh view drawn in it, once a library entry is selected on the Meshes tab.
fn drawn(app: &mut App) -> Option<(Entity, Entity)> {
    let panel = panel(app)?;
    let root = mesh_root(app, panel)?;
    let pane = app.world().get::<ChildOf>(root)?.parent();
    Some((pane, root))
}

/// The panel with a library entry selected on the Meshes tab, its detail drawn from the view.
fn ready(editor: &mut Editor) -> (Entity, String) {
    let app = &mut editor.app;
    app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Meshes).expect("the Meshes tab opens");
    let id = app.world().resource::<Project>().library.descriptors.first().map(|d| d.id.clone()).expect("the fixture carries a descriptor");
    app.world_mut().resource_mut::<ImportState>().selected_library_id = Some(id.clone());
    let up = pump_until(app, SHOWN_WITHIN, |app| drawn(app).is_some_and(|(_, root)| texts_under(app, root).iter().any(|text| text.contains(&id))));
    assert!(up.is_some(), "the Meshes tab never drew the selected entry `{id}` from `{MESH_VIEW}` in the left panel; its texts: {:?}", panel(app).map(|panel| texts_under(app, panel)));
    (drawn(app).expect("the mesh view under the pane").1, id)
}

#[test]
fn the_meshes_pane_is_drawn_from_the_mesh_detail_view_and_holds_no_text_beside_it() {
    let mut editor = editor("mesh_detail_is_a_view", true, None);
    let (root, _) = ready(&mut editor);
    let app = &mut editor.app;
    let (pane, _) = drawn(app).expect("the view under the detail pane");
    assert_eq!(app.world().get::<ViewRoot>(root).map(|r| r.view.as_str()), Some(MESH_VIEW), "the pane is drawn from `{MESH_VIEW}`");
    assert!(app.world().get::<ViewRoot>(pane).is_none(), "the view root is a child of the pane, not the pane");
    let inside = descendants(app, root);
    let beside: Vec<String> = descendants(app, pane).into_iter().filter(|entity| !inside.contains(entity)).filter_map(|entity| app.world().get::<Text>(entity).map(|text| text.0.clone())).collect();
    assert!(beside.is_empty(), "the pane holds hand-built text beside its view: {beside:?}");
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_mesh_detail_and_keep_its_selection() {
    let mut editor = editor("mesh_detail_reloads", true, None);
    let (before_root, id) = ready(&mut editor);
    let (pane_before, _) = drawn(&mut editor.app).expect("the view under the pane");
    let scroll_before = editor.app.world().get::<ScrollPosition>(pane_before).map(|scroll| scroll.0);
    let shipped = texts_under(&editor.app, before_root);
    assert!(shipped.iter().any(|text| text == SHIPPED_HEADING), "the compiled view draws the heading {SHIPPED_HEADING}: {shipped:?}");

    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    let saved_words = words.replace(&format!("\"{SHIPPED_HEADING}\""), &format!("\"{SAVED_HEADING}\""));
    assert_ne!(saved_words, words, "the fixture edits the heading the words file holds");
    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the view file holds");
    let saved_view = view.replace(SHIPPED_CLASS, SAVED_CLASS);
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        drawn(app).is_some_and(|(_, root)| {
            texts_under(app, root).iter().any(|text| text == SAVED_HEADING)
                && !texts_under(app, root).iter().any(|text| text == SHIPPED_HEADING)
                && descendants(app, root).iter().any(|e| app.world().get::<StyleClass>(*e).is_some_and(|c| c.has(SAVED_CLASS)))
        })
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the mesh detail");
    let (pane, root) = drawn(&mut editor.app).expect("the redrawn view");
    let settled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| drawn(app).is_some_and(|(_, root)| texts_under(app, root).iter().any(|text| text.contains(&id))));
    assert!(settled.is_some(), "the redrawn pane never drew the selected entry `{id}` again");
    assert_eq!(editor.app.world().resource::<ImportState>().selected_library_id.as_deref(), Some(id.as_str()), "the selection is the person's, and the redraw left it");
    assert!(!descendants(&editor.app, root).iter().any(|e| editor.app.world().get::<StyleClass>(*e).is_some_and(|c| c.has(SHIPPED_CLASS))), "the old class is gone from the redrawn view");
    assert_eq!(pane, pane_before, "the detail pane is the same node: the person's place is the pane's, and a saved view redraws what is in it");
    assert_eq!(editor.app.world().get::<ScrollPosition>(pane).map(|scroll| scroll.0), scroll_before, "the pane keeps its scroll");
}
