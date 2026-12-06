//! **The marks of the key badges** (`docs/design/hot-chrome.md` C5, HC-28, #795).
//!
//! Every key the editor answers to is drawn on the thing it acts on while the shortcut key is held (`src/views/badges.yaml`): one box
//! for each anchor, a row for each badge in it, and the hairlines that tie a box to its control. What a view cannot say is what a *node is*.
//! A row stands for the actions a chord fires (`keys::Action` has no serde), a cluster for a [`Home`] and a leader segment for one of the
//! three lines of a leader, and `place_badges` reads those components every frame the key is down. A view carries words and numbers, never
//! those types, so each is a data mark: the view names it with the value, and its hook inserts the real component. A mark that holds a
//! colour reads it from the editor's skin (`BadgeInk::of`), as the layer always did. No host widget is registered here, and the file
//! spawns no node: [`layer`] is the one mount, the box the view stands in.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::HostReason;
use crate::badges::{Badge, BadgeCluster, BadgeInk, BadgeLayer, BadgeRest, LeadSeg, LeadSlot};
use crate::chrome;
use crate::keys::{self, Home};

/// Why this file's marks are written in Rust (C4): they insert components a view's patch would lose, and ones a view cannot name.
pub const HOST_REASON: HostReason = HostReason::State;

/// **An anchor, as a view names it**: the legend, or the control that stands at this place of [`keys::ControlId::ALL`] (an index, because
/// a control id has no serde and the list is generated with the enum, so an index into it is stable inside one build).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum HomeSpec {
    /// The column over empty ground.
    Legend,
    /// A control, by its place in [`keys::ControlId::ALL`].
    Control(usize),
}

impl HomeSpec {
    /// The name a view gives `home`.
    pub fn of(home: Home) -> HomeSpec {
        match home {
            Home::Legend => HomeSpec::Legend,
            Home::Control(id) => HomeSpec::Control(id as usize),
        }
    }

    /// The anchor this names, or `None` for a control the build does not have (a view written by hand can say any number).
    fn home(self) -> Option<Home> {
        match self {
            HomeSpec::Legend => Some(Home::Legend),
            HomeSpec::Control(at) => keys::ControlId::ALL.get(at).copied().map(Home::Control),
        }
    }

    /// The identity of an anchor's box and of its leader's lines in a keyed `for`.
    pub fn key(self) -> String {
        match self {
            HomeSpec::Legend => "legend".to_owned(),
            HomeSpec::Control(at) => format!("control_{at}"),
        }
    }
}

/// **The box the badge layer stands in**: the whole window, hidden until the key is down, above the panels and below a question you have to
/// answer, wearing the veil the interface stands back behind. It is gooey's `cover` (placed on the window, which the pointer goes through).
/// The view's root is its only child, and its clusters are that root's descendants.
pub fn layer(ink: BadgeInk) -> impl Bundle {
    (
        BadgeLayer,
        bevy_gooey::cover(),
        bevy_gooey::Shown(false),
        // **A full-screen container without this eats every world click. It must also never carry `Hovered`**: `view::over_ui` and
        // `view::drive` ask "is the pointer on the interface" by looking for any true one, and a layer covering the window would answer yes
        // everywhere. Above the panels (0), the compass (100), the tab strip (101) and the name box (400); below `confirm`'s 900.
        GlobalZIndex(crate::style::metrics().z.badge),
        BackgroundColor(ink.veil),
    )
}

/// The skin's ink, or the shipped palette where a harness has none: read when a mark is added.
fn ink_of(world: &DeferredWorld) -> BadgeInk {
    BadgeInk::of(world.get_resource::<bevy_gooey::GooeySkin>())
}

/// **One anchor's box**: which anchor, and whether it is a box of labelled rows (a dock's control and the legend) or a row of bare chords (a
/// control in a band). `place_badges` positions the node every frame from a rect or a projection, which flow has no opinion about
/// (`HostGeometry`).
#[derive(Component, Deserialize)]
#[component(on_add = stand_a_cluster, on_insert = name_the_cluster)]
pub struct ClusterSpec {
    home: HomeSpec,
    labelled: bool,
}

/// **The cluster's box**: a column with a box (the chip's inset and a 1 px edge) and `Stretch`, so the rows are one width, when it is labelled; a row of
/// bare chords that each hug their own, with no box, when it is not. **A cluster never wraps** (`NoWrap`): a band cannot hang a second row
/// below its control (B-035). Its colours are the editor's (`InkFollow`); `flash_live_badges` and the theme move them. **Hidden, not `Display::None`**:
/// a node that is not displayed is never laid out, so it could never acquire the size `place_badges` needs to position it.
fn stand_a_cluster(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(labelled) = world.get::<ClusterSpec>(entity).map(|spec| spec.labelled) else { return };
    let ink = ink_of(&world);
    world.commands().entity(entity).insert((
        bevy_gooey::HostGeometry,
        bevy_gooey::RowLayout {
            direction: Some(if labelled { FlexDirection::Column } else { FlexDirection::Row }),
            align: Some(if labelled { AlignItems::Stretch } else { AlignItems::Start }),
            wrap: Some(FlexWrap::NoWrap),
            ..default()
        },
        bevy_gooey::BorderPx(if labelled { bevy_gooey::Sides::all(crate::style::metrics().layout.edge_w) } else { bevy_gooey::Sides::default() }),
        bevy_gooey::InkFollow,
        BackgroundColor(if labelled { ink.panel } else { Color::NONE }),
        BorderColor::all(if labelled { ink.key } else { Color::NONE }),
        Visibility::Hidden,
    ));
}

/// **The anchor the box stands at**, again whenever the view names another.
fn name_the_cluster(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<ClusterSpec>(entity) else { return };
    let Some(home) = spec.home.home() else {
        warn!("a badge cluster named the anchor {:?}, which this build has no control for: it is not a cluster", spec.home);
        return;
    };
    world.commands().entity(entity).insert(BadgeCluster(home));
}

/// **One segment of a cluster's leader**: which anchor it ties and which of the three lines it is (the reach, the run, the landing). A
/// hairline `placed` node in the badge-border ink, laid against its anchor and its box by `place_badges`, which writes its left, top, width
/// and height (`HostGeometry`).
#[derive(Component, Deserialize)]
#[component(on_add = draw_a_segment)]
pub struct LeadSpec {
    home: HomeSpec,
    seg: usize,
}

fn draw_a_segment(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some((spec_home, seg)) = world.get::<LeadSpec>(entity).map(|spec| (spec.home, spec.seg)) else { return };
    let Some(home) = spec_home.home() else {
        warn!("a leader segment named the anchor {spec_home:?}, which this build has no control for: it is not drawn");
        return;
    };
    world.commands().entity(entity).insert((
        LeadSeg,
        LeadSlot { home, seg },
        bevy_gooey::HostGeometry,
        BackgroundColor(chrome::ink().key),
        Visibility::Hidden,
    ));
}

/// **One badge's row**: the actions its chord fires (as places in [`keys::Action::ALL`]) and whether it stands in a labelled box. A row inside
/// a box needs no box of its own; a bare chord in a band is its own object and carries its own (a 1 px edge and the panel's ground, opaque,
/// which is what makes a standalone badge legible over both the bright viewport and a panel).
#[derive(Component, Deserialize)]
#[component(on_add = stand_a_row, on_insert = hold_the_actions)]
pub struct RowSpec {
    actions: Vec<usize>,
    boxed: bool,
}

fn stand_a_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(boxed) = world.get::<RowSpec>(entity).map(|spec| spec.boxed) else { return };
    let ink = ink_of(&world);
    let (fill, edge) = if boxed { (Color::NONE, Color::NONE) } else { (ink.panel, ink.key) };
    world.commands().entity(entity).insert((
        bevy_gooey::BorderPx(if boxed { bevy_gooey::Sides::default() } else { bevy_gooey::Sides::all(crate::style::metrics().layout.edge_w) }),
        bevy_gooey::InkFollow,
        BackgroundColor(fill),
        BorderColor::all(edge),
        // The rest state a lit chord returns to: transparent inside a box, which is what lets `flash_live_badges` still read.
        BadgeRest(fill, edge),
        bevy::picking::Pickable::IGNORE,
    ));
}

/// **The actions a badge stands for**, again whenever the census names others. The actions rather than the chord's text, because asking
/// "is `Shift+Cmd+Z` held" of a string would be a second parser for something [`keys::pressed`] already answers.
fn hold_the_actions(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<RowSpec>(entity) else { return };
    let actions: Vec<keys::Action> = spec.actions.iter().filter_map(|at| keys::Action::ALL.get(*at).copied()).collect();
    if actions.len() != spec.actions.len() {
        warn!("a badge row named an action this build does not have: it keeps the {} it knows", actions.len());
    }
    world.commands().entity(entity).insert(Badge(actions));
}

/// **How wide a column of a badge's row stands**, in logical px: a floor, a cap, and whether it gives way when the row is squeezed. The
/// chord's column is `chord_col` wide inside a box and never squeezed; the description's wrapper is a cap and not a width (it hugs its words
/// and wraps only past the cap), and answers the pointer too, or the whole layer does.
#[derive(Component, Deserialize)]
#[component(on_add = size_a_column)]
pub struct ColumnSpec {
    #[serde(default)]
    min: Option<f32>,
    #[serde(default)]
    max: Option<f32>,
    #[serde(default)]
    rigid: bool,
}

fn size_a_column(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<ColumnSpec>(entity) else { return };
    let sizing = bevy_gooey::Sizing {
        min_width: spec.min.map(bevy_gooey::Extent::Px),
        max_width: spec.max.map(bevy_gooey::Extent::Px),
        ..default()
    };
    let rigid = spec.rigid;
    let mut commands = world.commands();
    let mut column = commands.entity(entity);
    column.insert((sizing, bevy::picking::Pickable::IGNORE));
    if rigid {
        column.insert(bevy_gooey::TextFlow { shrink: Some(0.0), ..default() });
    }
}

/// **The chord's words**: in the skin's `key` ink, which the badge's border shares.
#[derive(Component, Default)]
#[component(on_add = ink_the_chord)]
pub struct ChordText;

fn ink_the_chord(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let ink = ink_of(&world);
    world.commands().entity(entity).insert((TextColor(ink.key), bevy::picking::Pickable::IGNORE));
}

/// **What a chord does, in words**: one step quieter than the chord, in the skin's `text_muted`. The chord is what the eye scans for, the
/// words are what tell it whether to stop.
#[derive(Component, Default)]
#[component(on_add = ink_the_description)]
pub struct DoesText;

fn ink_the_description(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let ink = ink_of(&world);
    world.commands().entity(entity).insert((TextColor(ink.dim), bevy::picking::Pickable::IGNORE));
}

/// **A node of the layer the pointer goes through.** The layer's containers are as wide as the window (a box takes the width it can fit in from its parent), and a
/// full-window node that answers the pointer kills map zoom and click-to-place with nothing on screen to point at.
#[derive(Component, Default)]
#[component(on_add = let_the_pointer_through)]
pub struct PassThrough;

fn let_the_pointer_through(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy::picking::Pickable::IGNORE);
}
