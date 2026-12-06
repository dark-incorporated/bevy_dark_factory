//! **The Design workspace's host widgets and marks** (HC-30, #797; `docs/design/hot-chrome.md` C4, C5).
//!
//! The workspace's three panels are views (`src/views/design_tree.yaml`, `design_page.yaml`, `design_board.yaml`): their layout, headers, words and classes are the
//! views', and so are the buttons, the toggle and the problem lines of the page's header. What a view cannot say is one interaction each, three host widgets:
//!
//! - **`design_tree`** is gooey's `tree` (not in the registry) with the chosen row's selection and the place each row opens. Its rows are `design_view::keep_the_tree`'s.
//! - **`design_page`** is gooey's `markdown_view`: the page's text with its pictures in place, its headings' outline, its links and its scroll. A page is a text and a
//!   [`bevy_gooey::MarkdownBase`] that resolves its pictures, which a prop cannot carry, so it is filled from what the workspace holds (`design_view::fill_the_page`).
//! - **`design_cards`** is gooey's `card_grid` over the board's pictures, which are textures, filled the same way (`design_view::fill_the_cards`).
//!
//! **The file editor is not a host widget here**: the Files workspace's editor driver (`files::keep_the_design_editor`) puts the code editor into the view's `editor_slot`, a
//! `fill_region` the view marks [`crate::design_view::DesignEditorSlot`]. Each host widget is a leaf and holds no word, class or layout of its own.
//!
//! The marks below put on a node the pieces of the page host's look that are components and not widgets (an ink, a ground, an edge), as the hand-built host carried them.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{Card, CardSelection, MarkdownBase, SelectMode, TreeNode, ViewRegistry, card_grid, markdown_view, observe, tree};

use super::HostReason;
use crate::chrome;
use crate::design_view::{DesignCards, DesignPage, DesignTree};

/// Why this file's widgets are written in Rust (C4): the tree keeps its rows' fold and its chosen row, the page its scroll and its pictures, and the board its lit card,
/// from one frame to the next, which a view's patch would lose.
pub const HOST_REASON: HostReason = HostReason::State;

/// **What the middle of the workspace shows for the selected file.**
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Page {
    /// Nothing is selected, or no project is open.
    #[default]
    None,
    /// The file is not there: its place has no such page yet.
    Missing,
    /// The file is there and cannot be read whole: the reason.
    Unread(String),
    /// The file's text.
    Text(String),
    /// The place's whole chain as an agent reading `blueprint_style` for it is served it.
    Agent(String),
}

impl Page {
    /// **The page of a file's text.**
    pub fn written(text: &str) -> Page {
        Page::Text(text.to_owned())
    }

    /// **The file's text**, when this is the page of one.
    pub fn written_text(&self) -> Option<&str> {
        match self {
            Page::Text(text) => Some(text),
            _ => None,
        }
    }

    /// **Whether this is the page of a file's text**, the one Edit can take.
    pub fn is_written(&self) -> bool {
        self.written_text().is_some()
    }

    /// **The text a page draws**, and whether the page's folder is what its pictures are read against (a file's own page) or the project's root (the chain's): `None` for a sentence.
    pub fn markdown(&self) -> Option<(&str, bool)> {
        match self {
            Page::Text(text) => Some((text, true)),
            Page::Agent(text) => Some((text, false)),
            _ => None,
        }
    }
}

/// **The page's rendered Markdown**, with the component the workspace finds it by and the observer of its links.
pub fn page_bundle(text: &str, base: MarkdownBase) -> impl Bundle {
    (markdown_view(text, base), DesignPage, observe(crate::design_view::on_link))
}

/// **The board's card grid**, with the picture each card is for, the card lit and the observer of a card chosen.
pub fn cards_bundle(cards: Vec<Card>, paths: Vec<String>, lit: Option<usize>) -> impl Bundle {
    (card_grid(cards), DesignCards(paths), CardSelection(lit), observe(crate::design_view::on_card_chosen))
}

/// **The page host's ground, edge and ink**: the card of the editor's panel look the page stands in, with its fill and edge the editor's (`InkFollow`: `Ground`, `PanelEdge` lit by
/// focus, and the theme move them), and a hairline edge. Put on the node by naming `design_host` in `mark`.
pub fn ground_the_host(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let ink = chrome::ink();
    let edge = crate::style::metrics().layout.edge_w;
    world.commands().entity(entity).insert((
        bevy_gooey::Sizing { min_height: Some(bevy_gooey::Extent::Px(0.0)), ..default() },
        bevy_gooey::BorderPx(bevy_gooey::Sides::all(edge)),
        bevy_gooey::InkFollow,
        BackgroundColor(ink.panel_bg),
        chrome::Ground(ink.panel_bg),
        chrome::PanelGround,
        BorderColor::all(ink.panel_edge),
        chrome::PanelEdge,
        Hovered::default(),
    ));
}

/// **The body may narrow to nothing**: gooey's fill region with a least width of nought, which keeps a wide picture or a long line of code from holding the column open.
pub fn let_the_body_narrow(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::Sizing { min_width: Some(bevy_gooey::Extent::Px(0.0)), ..default() });
}

/// **A screen reader's name for the page host**, again whenever the word is saved.
pub fn name_the_host(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(label) = world.get::<crate::design_view::DesignHostLabel>(entity) else { return };
    let name = label.0.clone();
    world.commands().entity(entity).insert(AccessibleLabel::new(name));
}

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    r.widget("design_tree", |e, _: &NoProps, _| {
        e.insert((tree(Vec::<TreeNode>::new()), DesignTree::default(), SelectMode::Single, observe(crate::design_view::on_tree_pick)));
    });
    r.widget("design_page", |e, _: &NoProps, _| {
        let id = e.id();
        e.commands().queue(move |world: &mut World| crate::design_view::fill_the_page(world, id));
    });
    r.widget("design_cards", |e, _: &NoProps, _| {
        let id = e.id();
        e.commands().queue(move |world: &mut World| crate::design_view::fill_the_cards(world, id));
    });
}
