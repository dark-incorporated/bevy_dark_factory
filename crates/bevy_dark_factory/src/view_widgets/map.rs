//! **The Map inspector's host widgets** (HC-19, #786; `docs/design/hot-chrome.md` C4).
//!
//! One interaction of the inspector is not a node tree a view can say: the history list is gooey's virtualised `tree`, a pool of about eight
//! rows rebound as it scrolls over a session of thousands of lines, with its selection kept by `refresh_history` and its observer for a
//! click that jumps. It is one widget, a wrapper of a gooey section around that tree, and it holds no word and no layout of the panel: the
//! section's header is gooey's, and where the list stands in the panel is the view's.

use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::HostReason;

/// **Why the history list is written in Rust**: the tree keeps its rows, its scroll and its selection from one frame to the next, and a
/// view's patch would rebuild them.
pub const HOST_REASON: HostReason = HostReason::State;

/// The history list, under REDO in the inspector's readout (`map_history`).
pub fn register(r: &mut ViewRegistry) {
    r.widget("map_history", |e, _: &NoProps, _| {
        e.insert(crate::editor::history_block_bundle());
    });
}
