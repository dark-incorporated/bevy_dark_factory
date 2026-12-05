//! **The Map's host widgets and mounts** (HC-19, #786; `docs/design/hot-chrome.md` C4).
//!
//! What a view cannot say is here, and it is small:
//!
//! - **`map_history`** is the inspector's history list: gooey's virtualised `tree`, a pool of about eight rows rebound as it scrolls over a session of thousands
//!   of lines, with its selection kept by `refresh_history` and its observer for a click that jumps, under a section's header that is the node's `text`. It is one
//!   wrapper of a gooey section around that tree and the step bar of the history's blockers, and it holds no word and no layout of the panel: the header's words are
//!   the view's, and where the list stands in the panel is the view's. **It is the inspector's one host widget.**
//! - **`map_palette_filter`** is the PLACE palette's filter box: the box owns the keyboard (`FilterBox`) and its readout is the text the filter draws what is typed in
//!   (`FilterText`). It is the palette's one host widget.
//!
//! Two editors are not widgets a view names: the note body's text area and the data cell's text input open on demand over the list that was pressed, in a slot of
//! the view, and end their edit on the *final* change of the value (the focus leaving the box or a chord), which a view's `on_change` does not say (`bevy_gooey#138`
//! gives it an `is_final`). [`text_input_box`] and [`text_area_box`] are the bundles those two observers spawn, so the editor's own file holds no constructor.
//!
//! The mounts ([`panel_mount`], [`bar_mount`], [`slot_mount`]) are the boxes a view is mounted in: the room a dock leaves, the chrome bar's cell, and a column.

use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::ViewRegistry;

use super::HostReason;

/// Why this file's widgets are written in Rust: the history list keeps its rows, its scroll and its selection from one frame to the next, which a view's patch
/// would rebuild, and the filter box owns the keyboard.
pub const HOST_REASON: HostReason = HostReason::State;

/// **A panel's own box, which a view is mounted in**: the dock's child, opaque and as tall as the dock lets it be, with its width the sheet's (`controls_w` for a left
/// dock and `list_w` for a right one), named for what a reader of the screen hears (`label`), and shown. The view draws what is inside it. The box is the panel,
/// and not a wrapper around one, so the frame still has a `chrome::panel_root`'s shape for every direct child of a dock.
pub fn panel_mount(side: crate::chrome::Side, label: &str) -> impl Bundle {
    let width = match side {
        crate::chrome::Side::Left => crate::style::metrics().layout.controls_w,
        crate::chrome::Side::Right => crate::style::metrics().layout.list_w,
    };
    (crate::chrome::panel_bundle(side, width, true, label), bevy_gooey::ShownFollow)
}

/// **The cell of the chrome bar a readout's view is mounted in**: as wide and as tall as what the view draws.
pub fn bar_mount() -> impl Bundle {
    (bevy_gooey::row(0.0), Pickable::IGNORE)
}

/// **A column a section's view is mounted in**, in a panel the section is added to.
pub fn slot_mount() -> impl Bundle {
    bevy_gooey::column(0.0)
}

/// **A text field that opens over a data cell**: gooey's `text_input`, holding the cell's value under the cell's own name.
pub fn text_input_box(label: String, value: String) -> impl Bundle {
    bevy_gooey::text_input(label, value)
}

/// **A text area that opens over a note**: gooey's `text_area`, `rows` high before it scrolls.
pub fn text_area_box(label: String, value: String, rows: usize) -> impl Bundle {
    bevy_gooey::text_area(label, value, rows)
}

/// **The history section** (E-018, UI-53, #691): gooey's own collapsible section, whose header is `title`, around the virtualised tree, then the step bar.
///
/// **The tree is the section's body, so it is spawned into the section's own `SectionBody`**: `section` lays a `Node` and a `Role` on its body already, and nesting
/// another `Node`+`Role` pair through `with_children` is a duplicate-component panic. `children![..]` is gooey's own way to hand a bundle in. **The section is named**, so
/// a respawn keeps its state (`SectionStates`): a person's open history is theirs to keep.
pub fn history_block(title: &str) -> impl Bundle {
    (
        bevy_gooey::section(
            title,
            crate::editor::HISTORY_OPEN_AT_START,
            children![
                (
                    bevy_gooey::tree(Vec::<bevy_gooey::TreeNode>::new()),
                    crate::editor::HistoryTree,
                    crate::editor::HistoryBuilt::default(),
                    bevy_gooey::TableRows(crate::editor::HISTORY_LIST_ROWS),
                    // The selection stays on the line the editor stands on, whoever moved it.
                    bevy_gooey::observe(crate::editor::history_selection_moved),
                ),
                crate::history_blockers::step_bar()
            ],
        ),
        bevy_gooey::SectionId::new(crate::editor::HISTORY_SECTION),
    )
}

/// **The palette's filter box**, with `text` for its placeholder: the box and the text a person's typing is drawn in, in the ink of an empty field.
fn filter_box(e: &mut bevy::ecs::system::EntityCommands, text: &str) {
    e.insert((
        crate::chrome::text_field_box(crate::chrome::FieldWidth::Fill),
        crate::filter::FilterBox(crate::filter::Pane::Palette),
        crate::chrome::Control(crate::keys::ControlId::Filter),
    ));
    let words = text.to_owned();
    e.with_children(|field| {
        field.spawn((Text::new(words), TextColor(crate::chrome::ink().dim), crate::chrome::typed(crate::chrome::text::BODY), crate::filter::FilterText(crate::filter::Pane::Palette)));
    });
}

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    r.text_widget("map_history", |e, _: &NoProps, ctx| {
        e.insert(history_block(ctx.text()));
    });
    r.text_widget("map_palette_filter", |e, _: &NoProps, ctx| filter_box(e, ctx.text()));
}
