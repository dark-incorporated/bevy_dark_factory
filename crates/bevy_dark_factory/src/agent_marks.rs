//! **The text marks the Agent workspace's views share** (HC-25, #792).
//!
//! A view says a node's words, ink and class; three things about a line of text are components and not widgets, and the AGENT block, the
//! wish rows and the history bar each need them: how the line breaks, and the label column's class.
//! One plugin-side call, [`ensure`], registers them once however many of those plugins are built.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy::text::{Justify, LineBreak, TextLayout};
use bevy::ui::InteractionDisabled;
use bevy_gooey::{StyleClass, Tooltip};
use serde::Deserialize;

use crate::view_host::ViewHostAppExt as _;

/// **The node a view is mounted in, when the mount takes a place in the layout** (Bevy's `Display` has no `contents`): a column that is never
/// squeezed, so the view's root, which is stretched across it, is laid out as it would be if it stood where the mount does.
pub fn mount_node() -> Node {
    Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, ..default() }
}

/// **A line that never wraps**: a label in a `LABEL  value` row, which keeps its words' width.
#[derive(Component, Default)]
#[component(on_add = never_wrap)]
pub struct NoWrap;

fn never_wrap(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextLayout::new(Justify::Left, LineBreak::NoWrap));
}

/// **A line that breaks at a letter when a word is longer than the box** (#535): a value can carry a name, and a 50-character id must not run past the panel.
#[derive(Component, Default)]
#[component(on_add = wrap_anywhere)]
pub struct WrapsAnywhere;

fn wrap_anywhere(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextLayout::new(Justify::Left, LineBreak::WordOrCharacter));
}

/// **The class of the AGENT block's label column** (`chrome-row-label` stands the value off the label, `editor-readout-label` gives the column its width).
/// A mark and not a class in the view, because a view's classes are `chrome-*` or its own area's.
#[derive(Component, Default)]
#[component(on_add = readout_label)]
pub struct ReadoutLabel;

fn readout_label(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let class = format!("chrome-row-label {}", crate::editor::READOUT_LABEL);
    world.commands().entity(entity).insert(StyleClass::of(&class));
}

/// **A button's tooltip**, set from a source: the line the box shows, or nothing for none. A view has no tooltip of its own.
#[derive(Component, Deserialize, Default)]
#[serde(transparent)]
#[component(on_insert = set_the_tip)]
pub struct Tip(pub String);

fn set_the_tip(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let text = world.get::<Tip>(entity).map(|tip| tip.0.clone()).unwrap_or_default();
    let mut commands = world.commands();
    if text.is_empty() {
        commands.entity(entity).remove::<Tooltip>();
    } else {
        commands.entity(entity).insert(Tooltip { text, shortcut: None });
    }
}

/// **Whether a control is greyed**, set from a source. A view has no disabled state of its own.
#[derive(Component, Deserialize, Default)]
#[serde(transparent)]
#[component(on_insert = set_the_disabled)]
pub struct Disabled(pub bool);

fn set_the_disabled(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let off = world.get::<Disabled>(entity).is_some_and(|d| d.0);
    let mut commands = world.commands();
    if off {
        commands.entity(entity).insert(InteractionDisabled);
    } else {
        commands.entity(entity).remove::<InteractionDisabled>();
    }
}

/// Registers the marks once. Called by each plugin whose views use them.
pub fn ensure(app: &mut App) {
    #[derive(Resource)]
    struct Registered;
    if app.world().contains_resource::<Registered>() {
        return;
    }
    app.insert_resource(Registered);
    crate::chrome_files::ensure(app);
    crate::view_host::ensure(app);
    app.view_mark::<NoWrap>("agent_no_wrap").view_mark::<WrapsAnywhere>("agent_wraps_anywhere").view_mark::<ReadoutLabel>("agent_readout_label");
    app.view_data_mark::<Tip>("agent_tip").view_data_mark::<Disabled>("agent_disabled");
}
