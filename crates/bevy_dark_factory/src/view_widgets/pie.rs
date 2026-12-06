//! **The pie's holder placement** (`docs/design/hot-chrome.md` C5).
//!
//! The pie is a gesture's popup: its zero-size holder stands where the pointer was pressed. That is a runtime position a view cannot
//! say, so the placement is the host's, as the navigation gizmo's is (`compass::mount`).

use bevy::prelude::*;

use super::HostReason;

/// Why the pie's holder is written in Rust (C5): it is placed at the pointer's press, a run-time position a view cannot say.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **The pie's holder at the press**: a zero-size box at `origin` in logical pixels, which `surface_per_px` (the UI scale) divides.
pub fn holder_at(origin: Vec2, surface_per_px: f32) -> impl Bundle {
    // PLACES-ITSELF-OK: the pie is not a panel but a gesture's popup: a zero-size holder at the press, and `chrome::Frame` cannot know where the pointer was pressed.
    bevy_gooey::placed_at(origin.x / surface_per_px, origin.y / surface_per_px)
}
