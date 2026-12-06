//! **The snip's drag rectangle, dressed and placed, and its label risen off the top edge** (C4, C5).
//!
//! The snip's view (`views/snip.yaml`) is a `placed` root with a label. A view cannot say three things: where the rectangle stands
//! in logical px, which the snip reads off the pointer each frame; the rectangle's edge and wash, which no class carries here; and
//! the label's rise above the rectangle's top edge. Those are the marks in this file.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use serde::Deserialize;

use super::HostReason;
use crate::chrome;

/// Why this file's marks are written in Rust (C5): they place a node at logical px, and they insert the rectangle's furniture.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// How far the label rises above the rectangle's top edge, in logical px: the label names the box it sits on.
pub const SNIP_LABEL_RISE_PX: f32 = -22.0;

/// **The rectangle's corner and size**, in logical px: the data mark the view sets from `snip_state.rect` each time it changes.
#[derive(Component, Deserialize)]
#[component(on_insert = place_the_rect)]
pub struct SnipRect {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

fn place_the_rect(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(rect) = world.get::<SnipRect>(entity) else { return };
    let (left, top, width, height) = (rect.left, rect.top, rect.width, rect.height);
    world.commands().entity(entity).insert((
        // PLACES-ITSELF-OK: the drag rectangle stands at the pointer over the whole window, so it is not a panel with a flow to join.
        bevy_gooey::PlacedAt(UiRect { left: Val::Px(left), top: Val::Px(top), ..UiRect::all(Val::Auto) }),
        bevy_gooey::Sizing {
            width: Some(bevy_gooey::Extent::Px(width)),
            height: Some(bevy_gooey::Extent::Px(height)),
            ..default()
        },
    ));
}

/// **The rectangle's dress**: the snip's `Floats` share, its edge and its wash. The mark sits on the overlay's root, so the
/// insert lands with the node it dresses.
pub fn dress_the_rect(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        chrome::Floats,
        bevy_gooey::BorderPx(bevy_gooey::Sides::all(crate::style::metrics().layout.snip_edge_w)),
        bevy_gooey::InkOverride { edge: Some(chrome::ink().accent), ..default() },
        BorderColor::all(chrome::ink().accent),
        BackgroundColor(chrome::ink().snip_wash),
    ));
}

/// **The label's rise and its one line**: the label rides the rectangle's top edge and does not wrap down across it.
#[derive(Component, Default)]
#[component(on_add = rise_the_label)]
pub struct SnipLabel;

fn rise_the_label(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        TextLayout::default().with_no_wrap(),
        // PLACES-ITSELF-OK: the label is placed against the rectangle it names, above its top edge.
        bevy_gooey::placed(UiRect { left: Val::Px(0.0), top: Val::Px(SNIP_LABEL_RISE_PX), ..UiRect::all(Val::Auto) }),
    ));
}
