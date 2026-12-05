//! **The Tiles and Meshes tabs' host widgets** (HC-21, #788; `docs/design/hot-chrome.md` C4).
//!
//! The tabs' panels are views (`src/views/tiles_*.yaml`). What a view cannot say is here, and it is one leaf:
//!
//! - **`tiles_filter_box`** is the candidate list's filter box: a field that owns the keyboard and a readout inside it, whose components
//!   (`FilterBox`, `FilterText`, the census control) are `filter.rs`'s and are put on the node by the one builder that module keeps, so the
//!   box a view draws and the box the tag filter draws cannot differ. It is the list panel's one host widget, and holds no words of its own
//!   beyond the box's placeholder, which `filter.rs` names.

use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::HostReason;

/// Why this file's widget is written in Rust (C4): a text field that takes the keyboard.
pub const HOST_REASON: HostReason = HostReason::Input;

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    r.widget("tiles_filter_box", |e, _: &NoProps, _| {
        crate::filter::fill_box(e, crate::filter::Pane::Candidates, None);
    });
}
