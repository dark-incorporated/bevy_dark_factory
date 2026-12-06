//! **The mount an overlay's view stands on** (`docs/design/hot-chrome.md` C4, HC-28, #795).
//!
//! A balloon, a look chip, a note's pill and a badge are `placed` nodes: each is set at a left and a top (or a bottom) that a system reads off the
//! camera or the layout. A `placed` node measures its edges from its parent, and a view's `ViewRoot` is that parent, so the root must be the box the
//! overlay is placed in: the width of its parent, drawing nothing and answering no pointer. That is the one thing this file says.

use bevy::prelude::*;

use super::HostReason;

/// Why this file is written in Rust (C4): a mount is the box a view's overlays are placed in, and a view carries no box of its own to place them in.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **A mount as wide as its parent and no tall, on its top edge**: absolute, no fill, and `Pickable::IGNORE` so the map under it still takes the pointer.
///
/// A `placed` node measures its left and top from the mount, so they are the parent's own left and top, and its width has the parent's width to fit in. **No height**:
/// a mount with an area over the art is a node the overlay audit (`every_overlay_over_the_viewport_carries_floats`) must count against it, and a mount draws nothing.
pub fn mount() -> impl Bundle {
    (bevy_gooey::placed(UiRect { left: Val::Px(0.0), top: Val::Px(0.0), ..UiRect::all(Val::Auto) }), across())
}

/// **The same mount on its bottom edge**, for an overlay placed by its `bottom` (a balloon that stands above the point it points at).
pub fn mount_from_bottom() -> impl Bundle {
    (bevy_gooey::placed(UiRect { left: Val::Px(0.0), bottom: Val::Px(0.0), ..UiRect::all(Val::Auto) }), across())
}

/// The mount's size: all of its parent's width, none of its height.
fn across() -> bevy_gooey::Sizing {
    bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), height: Some(bevy_gooey::Extent::Px(0.0)), ..default() }
}
