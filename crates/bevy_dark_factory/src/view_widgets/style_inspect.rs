//! **The mount the style inspector's view stands on** (`docs/design/hot-chrome.md` C4).
//!
//! The inspector is a panel at the window's top right, inset by the theme's step, so the inset is a number the theme gives and the view cannot
//! carry. That is the one thing this file says: the box that places the view, and nothing else.

use bevy::prelude::*;

use super::HostReason;

/// Why this file is written in Rust (C4): the panel's inset comes from the theme, and a view has no theme to read it from.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **A mount at the window's top right**, `inset` in from the top and the right edge: absolute, so the panel stands where the hand-built one stood.
pub fn mount(inset: f32) -> impl Bundle {
    bevy_gooey::placed(UiRect { top: Val::Px(inset), right: Val::Px(inset), ..UiRect::all(Val::Auto) })
}
