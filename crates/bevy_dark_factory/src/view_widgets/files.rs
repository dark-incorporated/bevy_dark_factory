//! **The Files workspace's mounts and host widgets** (`docs/design/hot-chrome.md` C4, HC-33, #800).
//!
//! The Files panel, the page over the code editor, the search block and the outline block are views (`src/views/files_panel.yaml`, `files_page.yaml`,
//! `files_search.yaml`, `file_outline.yaml`), with their words in `src/words/`. What a view cannot say stays here, each as small as it can be:
//!
//! - **`files_tree`, `files_outline_tree` and `files_search_results`** are the three trees: gooey's `tree` takes its rows from a Rust value and an observer of the row
//!   picked, and a view carries neither. Each is a leaf: the tree, its mark and the observer of its pick. The rows are drawn by the module that owns the tree
//!   (`files::keep_the_tree`, `file_outline::keep_the_outline`, `files_panel::drain_the_search`).
//! - **Mounts** are the node a `ViewRoot` stands on where the part meets the frame: the page's own card (`files_page_mount`: the ground, the edge and the name the
//!   code editor stands in) and the search block's column (`search_mount`). The view is the one child of the mount, as every view is.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{SelectMode, TextFlow, TreeNode, ViewRegistry, tree};

use super::HostReason;
use crate::chrome;

/// Why this file's widgets are written in Rust (C4): a tree is drawn from rows a Rust value holds, and a pick on it is an observer of the tree.
pub const HOST_REASON: HostReason = HostReason::Input;

/// **How much room the search block takes against its siblings in the Files panel**: twice the tree's share of what the panel leaves, and it may shrink to
/// nothing (a fill region that stands a row gap between its parts).
pub const SEARCH_GROW: f32 = 2.0;

/// **The node a workspace's central page stands in**: one card of the editor's panel look (padding, margin, edge, rounded corners) that fills what the
/// docks leave. The Files workspace and the Design workspace both build their page host on it, so there is one such node and no second copy of it.
pub(crate) fn page_host() -> impl Bundle {
    (
        // A gooey fill column (it grows into what the docks leave, with no least width of its own), with a panel's gap, inset, margin and corner (the sheet's
        // `.chrome-panel`) and a hairline edge. Its fill and edge are the editor's (`InkFollow`: `Ground`, `PanelEdge` lit by focus, and the theme move them).
        bevy_gooey::fill_column(0.0),
        bevy_gooey::Sizing { min_height: Some(bevy_gooey::Extent::Px(0.0)), ..default() },
        bevy_gooey::StyleClass::of("chrome-panel chrome-page-host"),
        bevy_gooey::BorderPx(bevy_gooey::Sides::all(crate::style::metrics().layout.edge_w)),
        bevy_gooey::InkFollow,
    )
}

/// **The page's own node**: the card the code editor stands in, with its ground, its edge, the name a screen reader reads it by and the focus ring's hover.
/// `label` is the page's name, a word.
pub fn files_page_mount(label: &str) -> impl Bundle {
    let ink = chrome::ink();
    (
        crate::files::FilesHost,
        page_host(),
        BackgroundColor(ink.panel_bg),
        chrome::Ground(ink.panel_bg),
        chrome::PanelGround,
        BorderColor::all(ink.panel_edge),
        chrome::PanelEdge,
        Hovered::default(),
        AccessibleLabel::new(label),
    )
}

/// **The search block's own node**: a fill region that stands a row gap between its parts and takes twice the room of its siblings ([`SEARCH_GROW`]).
pub fn search_mount() -> impl Bundle {
    (bevy_gooey::fill_region_with(0.0), chrome::Gap::Row.class(), TextFlow { grow: Some(SEARCH_GROW), ..default() })
}

/// **The code buffer**: gooey's `code_editor` on `rel`'s `text`, with the minimap down its right edge. It is spawned and taken away by `files::keep_the_editor` as a file is opened
/// and closed (a view cannot say a node that comes and goes with the person's tabs), beside the page's own view.
pub fn code_buffer(rel: &str, text: String) -> impl Bundle {
    (bevy_gooey::code_editor(rel.to_owned(), text), bevy_gooey::CodeMinimap)
}

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    r.widget("files_tree", |e, _: &NoProps, _| {
        e.insert((tree(Vec::<TreeNode>::new()), crate::files::FilesTree, SelectMode::Single));
        e.observe(crate::files::open_the_picked_file);
    });
    r.widget("files_outline_tree", |e, _: &NoProps, _| {
        e.insert((tree(Vec::<TreeNode>::new()), crate::file_outline::OutlineTree, SelectMode::Single));
        e.observe(crate::file_outline::jump_to_the_picked_heading);
    });
    r.widget("files_search_results", |e, _: &NoProps, _| {
        e.insert((tree(Vec::<TreeNode>::new()), crate::files_panel::SearchResults, SelectMode::Single));
        e.observe(crate::files_panel::on_result);
    });
}
