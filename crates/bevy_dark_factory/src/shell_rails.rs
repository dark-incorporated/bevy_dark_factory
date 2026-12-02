//! **The rails: what a folded dock leaves at the window's edge** (UX-42, #764).
//!
//! Compact opens with both docks folded, and a hiding with no way back is a defect, not a layout: *"A hidden region
//! leaves a little arrow sign"* (Blender manual, `abe52834aeb957cad9a3fcf6cb7b5936`), and Adobe's hidden panels come
//! back when the pointer rests at the edge of the window (`e2054894fe203ebfe26a568eefb6dd4c`). A **rail** is that sign:
//! a narrow column at the window's edge, [`RAIL_W_PX`] wide, holding the icon of what is behind it. Resting the
//! pointer on it floats the dock over the room, and a click on its icon docks it.
//!
//! # The two sides are one idea and two mechanisms
//!
//! - **The left rail stands in the shell split's first pane.** That pane is gooey's: collapsing it leaves
//!   [`SplitMin::first`](bevy_gooey::SplitMin) of room, and `shell_view` sets that floor to [`RAIL_W_PX`] where the docks
//!   fold to rails, so the pane shuts to a rail and not to a seam. gooey's own peek (`SplitPeek`, #69) then does what
//!   it does for `Cmd+B`: the pointer resting on the pane floats it over the room at the width a restore would give it,
//!   with the room's rect where it was. The rail is shown while the pane is shut and the dock is not, and the dock
//!   while the pane floats, so the pane holds one of the two at any time.
//! - **The right rail stands in the body, after the right dock**, which is not in a split and so has no gooey peek.
//!   [`peek_the_right_dock`] is the same peek for it, on the same [`SplitPeekSettings`] (the pointer rests for the same
//!   delay, goes for the same grace, Escape closes it): the dock goes `Absolute` at the body's right edge beside the
//!   rail, so the room's rect does not move, and carries [`Floats`] so `rects.art_share_net` takes it off the art.
//!
//! **Neither rail takes room it has not been given**: both are `Display::None` unless the view says the dock they stand
//! for is folded and the layout is Compact (`ShellView::rails`). In Classic nothing here is drawn, which is why the
//! layout Classic gives is byte-identical to the one the editor opened with before this change.
//!
//! # Sources
//!
//! - **McGrenere, Baecker & Booth 2002** (`10.1145/503376.503406`): 14 of 19 participants lived in the small layer,
//!   and the toggle between the two rated 4.5 of 5 — the rails and the Classic chord are that toggle's two ends.
//! - **Cockburn, Gutwin, Scarr & Malacia 2014** (`10.1145/2659796`): "the corollary of making novice functionality
//!   visible is that expert functions are often suppressed" — the cost of folding is what is behind the rail not being
//!   found, which is why a rail carries the icon of its dock and a tooltip that says the way in.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::time::Real;
use bevy_gooey::{Activate, IconSource, Role, SplitPeek, SplitPeekSettings, SplitSaved, Tooltip};

use crate::chrome::{Floats, Frame, PanelWidth, ShellSplit, Side};
use crate::dock_float::FloatingDock;
use crate::shell_view::ShellView;

/// **How wide a rail is**, design px. The brief's ceiling is 48 and the target audit's floor for one icon is 24, so
/// 36 holds a 28-px button with 4 px of air each side, and is 43 px at the interface scale of 1.2.
pub const RAIL_W_PX: f32 = 36.0;

/// **How big a rail's icon button is**, design px: a target above the audit's 24-px floor (`every_target_is_big_enough_or_spaced`).
const RAIL_BUTTON_PX: f32 = 28.0;

/// How far the first icon stands below the rail's top edge, design px.
const RAIL_TOP_PAD_PX: f32 = 8.0;

/// The icon a dock's rail draws, from the editor's own atlas (`icons::ICONS`): the library for the left dock, where a
/// workspace puts what it places, and the inspector for the right, where it puts what it edits.
const LEFT_ICON: &str = "panel.library";
const RIGHT_ICON: &str = "panel.inspector";

/// **A rail**, and the dock it stands for.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockRail(pub Side);

/// **The rail's icon button**: a click on it docks the dock the rail stands for ([`open_the_dock_a_rail_stands_for`]).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailButton(pub Side);

/// **Which frame a rail belongs to** (the root's entity), so a rail of a frame a door change has despawned is never
/// mistaken for the current one's.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailOf(pub Entity);

/// **The right dock is floating over the room, on its rail's peek.** On the dock's own node, for as long as it floats.
#[derive(Component, Debug)]
pub struct RightPeeking;

/// **Spawn the two rails of a frame, once**, hidden: [`show_the_rails`] decides in the same frame whether either is
/// drawn, so nothing is on screen that the view did not ask for.
///
/// The left rail goes into the split's first pane and the right one at the end of the body. Neither can be spawned by
/// `chrome::spawn_frame`, which holds none of the panes gooey's `split` makes (`adopt_the_shell_split` finds them).
pub fn keep_the_rails(
    frame: Option<Res<Frame>>,
    atlas: Option<Res<crate::toolbar::ToolbarAtlas>>,
    rails: Query<&RailOf>,
    splits: Query<&Children, With<ShellSplit>>,
    roles: Query<&Role>,
    mut commands: Commands,
) {
    let (Some(frame), Some(atlas)) = (frame, atlas) else { return };
    if rails.iter().any(|rail| rail.0 == frame.root) {
        return;
    }
    let Some(pane) = splits
        .iter()
        .flat_map(|kids| kids.iter())
        .find(|kid| roles.get(*kid).is_ok_and(|role| matches!(role, Role::SplitPane)))
    else {
        return;
    };
    let left = spawn_rail(&mut commands, Side::Left, frame.root, &atlas);
    commands.entity(pane).add_child(left);
    let right = spawn_rail(&mut commands, Side::Right, frame.root, &atlas);
    commands.entity(frame.body).add_child(right);
}

/// One rail: a column [`RAIL_W_PX`] wide in the bands' own ground, holding one icon button.
fn spawn_rail(commands: &mut Commands, side: Side, root: Entity, atlas: &crate::toolbar::ToolbarAtlas) -> Entity {
    let ink = crate::chrome::ink();
    let (name, icon, tip, edge) = match side {
        Side::Left => ("Left rail", LEFT_ICON, "Show the left panel — rest the pointer here to peek", bevy_gooey::Sides { right: Some(1.0), ..default() }),
        Side::Right => ("Right rail", RIGHT_ICON, "Show the right panel — rest the pointer here to peek", bevy_gooey::Sides { left: Some(1.0), ..default() }),
    };
    let rail = commands
        .spawn((
            Name::new(name),
            AccessibleLabel::new(name),
            DockRail(side),
            RailOf(root),
            bevy_gooey::column_with(0.5, bevy_gooey::RowLayout { align: Some(AlignItems::Center), shrink: Some(0.0), ..default() }),
            bevy_gooey::Sizing {
                width: Some(bevy_gooey::Extent::Px(RAIL_W_PX)),
                height: Some(bevy_gooey::Extent::Percent(100.0)),
                ..default()
            },
            bevy_gooey::Spacing {
                padding: bevy_gooey::Sides { top: Some(bevy_gooey::Space::Px(RAIL_TOP_PAD_PX)), ..default() },
                ..default()
            },
            bevy_gooey::BorderPx(edge),
            BackgroundColor(ink.bar_bg),
            crate::chrome::Ground(ink.bar_bg),
            crate::chrome::BandGround,
            BorderColor::all(ink.panel_edge),
            bevy_gooey::InkFollow,
            // **A rail is interface**: the pointer on it is not on the map, and the pointer resting on it is what
            // opens the dock (`Hovered` is true for the entity and everything under it).
            Hovered::default(),
            bevy::picking::Pickable::default(),
        ))
        .id();
    if let Some(index) = crate::icons::index(icon) {
        commands.entity(rail).with_child((
            RailButton(side),
            Name::new(format!("{name} button")),
            bevy_gooey::Sizing {
                width: Some(bevy_gooey::Extent::Px(RAIL_BUTTON_PX)),
                height: Some(bevy_gooey::Extent::Px(RAIL_BUTTON_PX)),
                ..default()
            },
            bevy_gooey::icon_button(IconSource::Atlas { image: atlas.image.clone(), layout: atlas.layout.clone(), index }, Tooltip::new(tip)),
        ));
    }
    rail
}

/// **A click on a rail's icon docks the dock behind it.** The same thing `Cmd+B` does for the left, and the View menu's
/// `Show right panel` does for the right: the view says the dock is not folded, and what the view says is what draws.
pub fn open_the_dock_a_rail_stands_for(activate: On<Activate>, buttons: Query<&RailButton>, mut view: ResMut<ShellView>) {
    let Ok(RailButton(side)) = buttons.get(activate.entity) else { return };
    match side {
        Side::Left => view.left_hidden = false,
        Side::Right => view.right_hidden = false,
    }
}

/// **Does a dock have anything to show?** A workspace with no panel on a side (the Files page has none on the right)
/// has nothing to put behind a rail, and a rail in front of nothing is a control that does nothing.
fn dock_has_panels(panels: &Query<(&PanelWidth, &Node)>, side: Side) -> bool {
    panels.iter().any(|(panel, node)| panel.side == side && node.display != Display::None)
}

/// **Show each rail while its dock is folded, and only then.** The one writer of a rail's `display`.
///
/// - The **left** rail is shown when the pane is shut and landed with nothing peeking: the view says the left panel is
///   folded, gooey's split holds the collapse (`SplitSaved`), no glide is on its way and no peek floats the pane. The
///   pane floats while it peeks, and then it holds the dock, so the rail steps out of it.
/// - The **right** rail is shown when the view folds the right dock, **peeking or not**: the peeking dock stands beside it, so the
///   room it leaves is the room it had.
///
/// **And the floating left pane is marked [`Floats`]** while it peeks, so the share the art reports is net of it, as it
/// is of the right dock when that peeks.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn show_the_rails(
    view: Res<ShellView>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    splits: Query<(&Children, Has<SplitSaved>, Has<bevy_gooey::SplitGlide>, &SplitPeek), With<ShellSplit>>,
    roles: Query<&Role>,
    panels: Query<(&PanelWidth, &Node)>,
    floating: Query<(), With<Floats>>,
    mut rails: Query<(&DockRail, &mut Node), Without<PanelWidth>>,
    mut commands: Commands,
) {
    let centred = workspace.is_some_and(|w| w.panel_takes_the_centre());
    let mut left_shut = false;
    for (kids, collapsed, gliding, peek) in &splits {
        left_shut |= collapsed && !gliding && !peek.is_open();
        if let Some(pane) = kids.iter().find(|kid| roles.get(*kid).is_ok_and(|role| matches!(role, Role::SplitPane))) {
            match (peek.is_open(), floating.contains(pane)) {
                (true, false) => {
                    commands.entity(pane).insert((Floats, FloatingDock { side: Side::Left, peek: true }));
                }
                (false, true) => {
                    commands.entity(pane).remove::<(Floats, FloatingDock)>();
                }
                _ => {}
            }
        }
    }
    let on = view.rails && !view.zen && !centred;
    let want_left = on && view.left_hidden && left_shut && dock_has_panels(&panels, Side::Left);
    // **The rail stays beside a dock the selection opened** (UX-44, #766): that dock floats at the rail's inner edge, as a peek does, so
    // the room's rect does not move when a piece is selected; the rail is the sign of where it goes back to.
    let want_right = on && (view.right_hidden || view.right_follows) && dock_has_panels(&panels, Side::Right);
    for (DockRail(side), mut node) in &mut rails {
        let want = match side {
            Side::Left => want_left,
            Side::Right => want_right,
        };
        let display = if want { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Where the right dock's peek stands: the pointer on the rail, and how long.
#[derive(Default)]
pub struct RightPeekClock {
    /// Seconds in the phase that counts: resting on the rail, or off the dock and the rail.
    seconds: f32,
    /// Escape closed the peek and the pointer has not left since.
    dismissed: bool,
}

/// **The right dock's peek** (the left one is gooey's): the pointer resting on the rail floats the dock over the room,
/// and it goes when the pointer has been off the dock and the rail for the grace.
///
/// **The room does not move.** The dock leaves the flow (`Absolute`, at the rail's inner edge, the body's height) and
/// takes [`Floats`], so the viewport has the rect it had and `rects.art_share_net` is net of it.
///
/// **The same clock as the left's** ([`SplitPeekSettings`], real time), so the two docks answer one pointer the same
/// way. A peek is **only for a rail**: a right dock that is docked, or folded without rails, has none.
#[allow(clippy::too_many_arguments)]
pub fn peek_the_right_dock(
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    settings: Option<Res<SplitPeekSettings>>,
    time: Option<Res<Time<Real>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    rails: Query<(&DockRail, &Hovered, &Node), Without<PanelWidth>>,
    panels: Query<(&PanelWidth, &Hovered)>,
    open: Query<(), With<RightPeeking>>,
    mut nodes: Query<&mut Node, Without<DockRail>>,
    mut clock: Local<RightPeekClock>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    let settings = settings.map_or_else(SplitPeekSettings::default, |s| *s);
    let delta = time.as_ref().map_or(f32::INFINITY, |t| t.delta_secs());
    let escaped = keys.is_some_and(|k| k.just_pressed(KeyCode::Escape));
    let floating = !open.is_empty();
    let wanted = settings.enabled && view.rails && view.right_hidden && !view.zen;
    let on_the_rail = rails.iter().any(|(DockRail(side), hovered, node)| *side == Side::Right && hovered.get() && node.display != Display::None);
    let on_the_dock = panels.iter().any(|(panel, hovered)| panel.side == Side::Right && hovered.get());
    let over = (on_the_rail || (floating && on_the_dock)) && !clock.dismissed;
    if !on_the_rail && !(floating && on_the_dock) {
        clock.dismissed = false;
    }
    let mut set_floating = |float: bool, commands: &mut Commands| {
        let Ok(mut node) = nodes.get_mut(frame.right) else { return };
        if float {
            // PLACES-ITSELF-OK: not a panel; the right dock's peek (UX-42, #764) leaves the flow at the rail's inner edge so the room's rect does not move, as gooey's own peek leaves the left pane's.
            node.position_type = PositionType::Absolute;
            node.right = Val::Px(RAIL_W_PX);
            node.top = Val::Px(0.0);
            node.bottom = Val::Px(0.0);
            commands.entity(frame.right).insert((RightPeeking, Floats, FloatingDock { side: Side::Right, peek: true }));
        } else {
            node.position_type = PositionType::Relative;
            node.right = Val::Auto;
            node.top = Val::Auto;
            node.bottom = Val::Auto;
            commands.entity(frame.right).remove::<(RightPeeking, Floats, FloatingDock)>();
        }
    };
    if !wanted {
        if floating {
            set_floating(false, &mut commands);
        }
        *clock = RightPeekClock::default();
        return;
    }
    if floating {
        if escaped {
            clock.dismissed = on_the_rail || on_the_dock;
            clock.seconds = 0.0;
            set_floating(false, &mut commands);
        } else if over {
            clock.seconds = 0.0;
        } else {
            clock.seconds += delta;
            if clock.seconds >= settings.grace_seconds {
                clock.seconds = 0.0;
                set_floating(false, &mut commands);
            }
        }
    } else if over {
        clock.seconds += delta;
        if clock.seconds >= settings.delay_seconds {
            *clock = RightPeekClock::default();
            set_floating(true, &mut commands);
        }
    } else {
        clock.seconds = 0.0;
    }
}
