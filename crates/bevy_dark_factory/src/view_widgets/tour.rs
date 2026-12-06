//! **The mount the tour's pointer view stands on** (`docs/design/hot-chrome.md` C4).
//!
//! The pointer is a click-through layer over the whole window: its outline and arrow are `placed` on it, so the layer is the window's box. That is the
//! one thing this file says: the cover, and nothing else. `tour::mount_the_pointer` adds its marker and its visibility.

use super::HostReason;

/// Why this file is written in Rust (C4): a view carries no box of its own, and the pointer's boxes are placed on the window's box.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **The window's box**: covers the window so a child may be placed anywhere in it, and answers no pointer, so the press the step asks for
/// reaches the control under the pointer.
pub fn layer() -> impl bevy::prelude::Bundle {
    bevy_gooey::cover()
}
