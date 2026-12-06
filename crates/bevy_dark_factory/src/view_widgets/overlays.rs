//! **The mount an overlay's view stands on** (`docs/design/hot-chrome.md` C4, HC-28, #795).
//!
//! A balloon, a look chip, a note's pill and a badge are `placed` nodes: each is set at a left and a top (or a bottom) that a system reads off the
//! camera or the layout. A `placed` node measures its edges from its parent, and a view's `ViewRoot` is that parent, so the root must be the box the
//! overlay is placed in: the width of its parent, drawing nothing and answering no pointer. That is the one thing this file says.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy_gooey::ViewRoot;

use super::HostReason;
use crate::chrome;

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

/// **Where an overlay box stands over the viewport, and how big it may be** (HC-35, #802): each side is a share of the viewport, which is the box's parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayBox {
    /// The left edge, as a share (0 to 100) of the viewport's width.
    pub left_percent: f32,
    /// The top edge, as a share (0 to 100) of the viewport's height.
    pub top_percent: f32,
    /// The width: a share of the viewport's width, or logical px.
    pub width: bevy_gooey::Extent,
    /// The tallest the box grows, as a share (0 to 100) of the viewport's height.
    pub max_height_percent: f32,
}

/// **Spawn the box a hidden-until-its-chord overlay stands in, and mount `view` on it** (the console and the frame profile, HC-35, #802).
///
/// The box is what the journal's overlay (`chrome::notifications_overlay`) is: absolute at a share of the viewport, a column with the sheet's `.chrome-overlay` inset, a
/// hairline edge, the panel's ground, closed until its chord, over the art and counted against it (`Floats`), and opaque to the pointer so a click does not reach the map
/// behind it. **It is a mount and not a node of the view**, because a percentage places a node against its parent's box and a `ViewRoot` parent that took no area would
/// measure every share against nothing; the view's root is its one child, as every view's is. The caller's `marker` names the box (the chord's system reads its `display`).
pub fn spawn_overlay_box(commands: &mut Commands, view: &str, spec: OverlayBox, parent: Entity, marker: impl Bundle) -> Entity {
    commands
        .spawn((
            ViewRoot { view: view.to_owned() },
            bevy_gooey::placed(UiRect { left: Val::Percent(spec.left_percent), top: Val::Percent(spec.top_percent), ..UiRect::all(Val::Auto) }),
            bevy_gooey::Sizing { width: Some(spec.width), max_height: Some(bevy_gooey::Extent::Percent(spec.max_height_percent)), ..default() },
            bevy_gooey::RowLayout { direction: Some(FlexDirection::Column), ..default() },
            // Its gap and inset are the sheet's `.chrome-overlay`, the journal's.
            bevy_gooey::StyleClass::of("chrome-overlay"),
            bevy_gooey::BorderPx(bevy_gooey::Sides::all(crate::style::metrics().layout.edge_w)),
            bevy_gooey::InkFollow,
            bevy_gooey::ShownFollow::closed(),
            BackgroundColor(chrome::ink().panel_bg),
            BorderColor::all(chrome::ink().key),
            // **Over the art, and counted against it** (NS-25, #727): the overlay stands over the viewport, laid out to nothing while it is closed.
            chrome::Floats,
            Hovered::default(),
            marker,
            ChildOf(parent),
        ))
        // `placed` is `Pickable::IGNORE`; an overlay is the opposite (an opaque box under the pointer), so it is put back over it.
        .insert(Pickable::default())
        .id()
}

/// **A line of words that never wraps and is cut at the edge**: one text line tall, clipped. The console's rows are this, because the whole line is one click away in the details pane and
/// a long message must not wrap into a wall (the journal draws its own lines the same way); the clip is on the text rather than a raw `Node` on the row (gooey has no clipping row yet:
/// bevy-gooey#113).
pub fn one_line() -> impl Bundle {
    (TextLayout::new(Justify::Left, LineBreak::NoWrap), chrome::clipped_one_line())
}
