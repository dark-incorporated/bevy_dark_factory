//! **Docks float over the room: a dock is Docked, Floating or Folded, and never under half opaque** (UX-43, #765).
//!
//! The shell used to hold that regions do not overlap (`docs/ui/vision.md` P2). The research it was redesigned against
//! says otherwise for chrome the person controls: Blender ships *"This makes regions overlap the viewport."* (Blender
//! manual, Region Overlap, `95b10d309ba391978ff2895bb5069c6d`), and *"In most cases transparency levels of 50% and 0%
//! (opaque) seem to work about equally well, independent of icon type or background."* (Harrison et al. 1995,
//! `10.1145/215585.215669`), while 90 per cent transparent was unusable. A floating dock here is **never under half
//! opaque**: its fill's alpha is the sheet's `metrics.layout.float_alpha` (0.88), and a style file giving a value under
//! 0.5 is refused naming that field ([`crate::style::read_layer`]).
//!
//! # The three states
//!
//! | State | What it does to the room | How it is drawn |
//! |---|---|---|
//! | **Docked** | takes its width from the room (Classic) | in the flow |
//! | **Floating** | takes nothing: the room is the whole body | out of the flow over the room, at the width it had, carrying [`Floats`] so `rects.art_share_net` takes it off the art |
//! | **Folded** | takes nothing | a rail at the window's edge ([`crate::shell_rails`]); resting the pointer on it floats the dock for as long as the pointer stays — a **peek**, which is a moment and not a state |
//!
//! The state is per dock and per workspace ([`crate::shell_view::ShellView::dock_state`]). **What is saved is the pin**:
//! `EditorSettings::dock_floats`, kept in the person's file as a dock's width is. The fold is the session's, as it was
//! (`shell_view`: *nothing moves by itself*). **Only the Compact layout floats**: Classic is the full layout and in it
//! nothing overlaps, so a person who asks for it gets today's layout whatever they pinned.
//!
//! # The gestures
//!
//! A dock carries two buttons at its top corner, [`PinButton`] and [`FoldButton`] (24 px or more: the target audit's
//! floor). **Pinned is Docked, unpinned is Floating.** `Unpin` floats a Docked dock; `Pin` docks a Floating one, and docks a
//! peeking one too, since a peek is a Folded dock shown for a moment. `Fold` folds it to its rail. The pointer resting on a
//! Folded dock's rail peeks it, and the pointer leaving, or Escape, folds it again (`shell_rails`, gooey's `SplitPeek`).
//!
//! # How a dock is made to float
//!
//! - **The right dock** is a child of the body already: it goes `Absolute` at the body's right edge, the body's height.
//! - **The left dock** stands in the shell split's first pane, which is gooey's and takes room. A Floating left dock is
//!   moved onto the body, `Absolute` beside the activity bar, and the pane it left is shut to the rail's width by the same
//!   collapse a Folded dock's is (`shell_view::collapse_the_left_pane`), so the room is what the split has left and the dock
//!   is over it. It goes home to its pane at index 0 when it docks or folds. [`crate::chrome`]'s `adopt_the_shell_split` and
//!   `the_left_panel_follows_its_pane` leave a Floating left dock alone, and `fit_docks_to_the_window` leaves a floating
//!   dock's width as it was and stops paying for it.
//!
//! With both docks Floating, the room is the body less the activity bar and the left rail's width, and both docks are over it.
//!
//! # Framing a request against the room the docks leave
//!
//! A request to frame something (`blueprint/frame_view`, Home, the follow, a problem's Go to) targets **the part of the room
//! the Floating docks do not cover**: [`RoomCover`] is the share of the viewport's width each side's Floating dock covers,
//! measured from their laid-out rects, and [`crate::editor::apply_frame`] fits the box to the uncovered share of the width and
//! moves the focus so the box's centre is the uncovered part's centre. A peek covers the room for a moment and is not
//! counted: the camera does not move under a glance.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_gooey::{Activate, Role, SplitPeek, Tooltip};

use crate::chrome::{Floats, Frame, ShellSplit, Side};
use crate::shell_rails::RightPeeking;
use crate::shell_view::{DockState, ShellView};

/// How far a dock's two buttons stand in from its top and right edges, design px.
const PINS_INSET_PX: f32 = 4.0;

/// The gap between a dock's two buttons, design px.
const PINS_GAP_PX: f32 = 4.0;

/// **The stack order of a dock's buttons among the dock's own children**: above every panel, which is spawned later.
const PINS_Z: i32 = 10;

/// **The least share of the viewport's width a framing request keeps**: two docks that cover nearly everything leave a
/// sliver, and a box fitted to a sliver would zoom to nothing. The covers are scaled down together until this much is left.
pub const MIN_UNCOVERED_SHARE: f32 = 0.2;

/// How much two measured shares may differ before the cover is written again: layout rounds to the device pixel.
const COVER_EPSILON: f32 = 1.0e-4;

/// **This dock node is drawn over the room** (UX-43, #765): a Floating dock (`peek` false) or a Folded one shown for a moment
/// by the pointer on its rail (`peek` true). Always together with [`Floats`]; it is what says *which side* and *which kind*.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatingDock {
    pub side: Side,
    /// A peek, not a state: the pointer is on the rail or the dock.
    pub peek: bool,
}

/// **Where a left dock lives when it is Docked**: the shell split's first pane, to which it returns.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomePane(pub Entity);

/// How a dock is drawn over the room right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Over {
    /// In the flow, or folded.
    #[default]
    Not,
    /// Shown for a moment by the pointer on its rail.
    Peeking,
    /// The person's Floating state.
    Floating,
}

/// **Which docks are drawn over the room, and how**, so what is painted from them (a panel's fill, the Art control's
/// label) and what is laid out for them have one answer. Written by [`float_the_docks`], and only on a change.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatingDocks {
    pub left: Over,
    pub right: Over,
}

impl FloatingDocks {
    /// The side's answer.
    pub fn of(self, side: Side) -> Over {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }
}

/// **How much of the viewport's width the Floating docks cover**, each side as a share (0 to 1) of the viewport's own width.
/// A peek is not counted ([the module](self)).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct RoomCover {
    /// The share of the viewport's width the left side covers, from its left edge.
    pub left: f32,
    /// The share of the viewport's width the right side covers, from its right edge.
    pub right: f32,
}

impl RoomCover {
    /// **The share of the viewport's width left uncovered**: never under [`MIN_UNCOVERED_SHARE`].
    pub fn uncovered(self) -> f32 {
        (1.0 - self.left - self.right).max(MIN_UNCOVERED_SHARE)
    }

    /// **Where the uncovered part's centre is, from the viewport's centre**, as a share of the viewport's width: positive to
    /// the right of centre, which is what a left cover alone makes it.
    pub fn centre_offset(self) -> f32 {
        (self.left - self.right) / 2.0
    }
}

/// **A dock's pair of buttons**, at its top corner: absolutely placed in the dock, over its first panel's corner.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockPins(pub Side);

/// Which frame a pair belongs to (the root's entity), so one of a frame a door change has despawned is not taken for the
/// current one's.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockPinsOf(pub Entity);

/// **The pin button**: `Unpin` on a Docked dock floats it, `Pin` on a Floating (or peeking) one docks it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinButton(pub Side);

/// **The fold button**: the dock goes to its rail.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldButton(pub Side);

/// What the pin button says and does for a dock in this state: unpinning a Docked dock, pinning anything else.
fn pin_words(state: DockState) -> (&'static str, &'static str) {
    match state {
        DockState::Docked => ("Unpin", "Unpin: float this panel over the room, and give the room its width"),
        DockState::Floating | DockState::Folded => ("Pin", "Pin: dock this panel and take its width from the room"),
    }
}

/// The fold button's words.
const FOLD_WORDS: (&str, &str) = ("Fold", "Fold this panel to the rail at the window's edge");

/// **Spawn each dock's two buttons, once per frame**, hidden: [`show_the_dock_pins`] decides in the same frame whether they
/// are drawn, so nothing is on screen that the view did not ask for.
pub fn keep_the_dock_pins(frame: Option<Res<Frame>>, pins: Query<&DockPinsOf>, mut commands: Commands) {
    let Some(frame) = frame else { return };
    if pins.iter().any(|pair| pair.0 == frame.root) {
        return;
    }
    for (side, dock, name) in [(Side::Left, frame.left, "Left dock buttons"), (Side::Right, frame.right, "Right dock buttons")] {
        let pair = commands
            .spawn((
                Name::new(name),
                DockPins(side),
                DockPinsOf(frame.root),
                // PLACES-ITSELF-OK: not a panel; a dock's two buttons stand at its corner over the panel's own margin, so they take no room from the dock and Classic's layout is the one it was.
                // gooey's `placed` pins the pair PINS_INSET_PX in from the dock's top right corner (absolute, so it takes no room and the
                // pointer goes through it to what is under it); `RowLayout` turns it into a line of buttons PINS_GAP_PX apart. The
                // pair starts closed (`ShownFollow::closed`): `show_the_dock_pins` owns its `display` and opens it when the view asks.
                bevy_gooey::placed(UiRect { top: Val::Px(PINS_INSET_PX), right: Val::Px(PINS_INSET_PX), ..UiRect::all(Val::Auto) }),
                bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), ..default() },
                bevy_gooey::GapPx(PINS_GAP_PX),
                bevy_gooey::ShownFollow::closed(),
                ZIndex(PINS_Z),
            ))
            .id();
        let (pin_label, pin_tip) = pin_words(DockState::Docked);
        commands.spawn((
            Name::new(format!("{name} pin")),
            PinButton(side),
            bevy_gooey::button(pin_label),
            Tooltip::new(pin_tip),
            ChildOf(pair),
        ));
        commands.spawn((
            Name::new(format!("{name} fold")),
            FoldButton(side),
            bevy_gooey::button(FOLD_WORDS.0),
            Tooltip::new(FOLD_WORDS.1),
            ChildOf(pair),
        ));
        commands.entity(dock).add_child(pair);
    }
}

/// **Float the docks the view says float, and give the others back to the flow.** The one writer of a Floating dock's
/// position, its [`Floats`] marker and its [`FloatingDock`]; and of [`FloatingDocks`].
///
/// A peek has its own: gooey's for the left pane and [`crate::shell_rails::peek_the_right_dock`] for the right dock, each of
/// which puts [`FloatingDock`] with `peek: true` on what it floats. This system leaves those alone and only reads them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn float_the_docks(
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    splits: Query<(&Children, &SplitPeek), With<ShellSplit>>,
    roles: Query<&Role>,
    parents: Query<&ChildOf>,
    marks: Query<&FloatingDock>,
    homes: Query<&HomePane>,
    peeking_right: Query<(), With<RightPeeking>>,
    bars: Query<&ComputedNode, With<crate::activity_bar::ActivityBar>>,
    mut nodes: Query<&mut Node>,
    mut floating: ResMut<FloatingDocks>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    // **The activity bar stays where it is**: it is the body's first child and the dock docks beside it, so a Floating left
    // dock starts at the bar's right edge. Measured, in the design px a `Val::Px` is written in.
    let bar_px: f32 = bars.iter().map(|n| n.size().x * n.inverse_scale_factor()).sum();
    let centred = workspace.is_some_and(|w| w.panel_takes_the_centre());
    let mine = |dock: Entity| marks.get(dock).ok().is_some_and(|mark| !mark.peek);

    // The left dock: out of the pane onto the body, or home again.
    let want_left = view.dock_state(Side::Left) == DockState::Floating && !centred;
    if want_left {
        if !mine(frame.left) {
            let pane = parents.get(frame.left).map(ChildOf::parent).ok().filter(|pane| roles.get(*pane).is_ok_and(|role| matches!(role, Role::SplitPane)));
            if let Some(pane) = pane {
                commands.entity(frame.left).insert((HomePane(pane), FloatingDock { side: Side::Left, peek: false }, Floats));
                commands.entity(frame.body).add_child(frame.left);
            }
        }
        place(&mut nodes, frame.left, Side::Left, bar_px);
    } else if mine(frame.left) {
        if let Ok(HomePane(pane)) = homes.get(frame.left) {
            commands.entity(*pane).insert_children(0, &[frame.left]);
        }
        commands.entity(frame.left).remove::<(HomePane, FloatingDock, Floats)>();
        unplace(&mut nodes, frame.left);
    }

    // The right dock: already the body's, so it only leaves the flow.
    let want_right = view.dock_state(Side::Right) == DockState::Floating;
    if want_right {
        if !mine(frame.right) {
            commands.entity(frame.right).insert((FloatingDock { side: Side::Right, peek: false }, Floats));
        }
        // **A dock the selection opened stands beside its rail** (UX-44, #766), so the room keeps its rect when a piece is selected.
        place(&mut nodes, frame.right, Side::Right, if view.right_follows { crate::shell_rails::RAIL_W_PX } else { 0.0 });
    } else if mine(frame.right) {
        commands.entity(frame.right).remove::<(FloatingDock, Floats)>();
        unplace(&mut nodes, frame.right);
    }

    // What is over the room, read once for everything that paints or measures from it.
    let left_peeks = splits.iter().any(|(kids, peek)| {
        peek.is_open() && kids.iter().any(|kid| roles.get(kid).is_ok_and(|role| matches!(role, Role::SplitPane)))
    });
    let next = FloatingDocks {
        left: if want_left {
            Over::Floating
        } else if left_peeks {
            Over::Peeking
        } else {
            Over::Not
        },
        right: if want_right {
            Over::Floating
        } else if !peeking_right.is_empty() {
            Over::Peeking
        } else {
            Over::Not
        },
    };
    if *floating != next {
        *floating = next;
    }
}

/// **A Floating dock at its edge of the body, `inset_px` in from it, as tall as the body**: `Absolute`, and only written when it differs.
fn place(nodes: &mut Query<&mut Node>, dock: Entity, side: Side, inset_px: f32) {
    let Ok(mut node) = nodes.get_mut(dock) else { return };
    let (left, right) = match side {
        Side::Left => (Val::Px(inset_px), Val::Auto),
        Side::Right => (Val::Auto, Val::Px(inset_px)),
    };
    // PLACES-ITSELF-OK: not a panel; a Floating dock (UX-43, #765) leaves the flow at its edge of the body so the room has the body's rect and the dock keeps the width it had.
    if node.position_type != PositionType::Absolute || node.left != left || node.right != right || node.top != Val::Px(0.0) || node.bottom != Val::Px(0.0) {
        node.position_type = PositionType::Absolute;
        node.left = left;
        node.right = right;
        node.top = Val::Px(0.0);
        node.bottom = Val::Px(0.0);
    }
}

/// A dock that is back in the flow.
fn unplace(nodes: &mut Query<&mut Node>, dock: Entity) {
    let Ok(mut node) = nodes.get_mut(dock) else { return };
    if node.position_type != PositionType::Relative {
        node.position_type = PositionType::Relative;
        node.left = Val::Auto;
        node.right = Val::Auto;
        node.top = Val::Auto;
        node.bottom = Val::Auto;
    }
}

/// **Show each dock's buttons when the dock has a gesture to offer, and say what each does.**
///
/// - A **Floating** dock shows `Pin` and `Fold`; a **Docked** one shows `Unpin` and `Fold` where the layout floats (Compact:
///   Classic is the full layout and shows none); a **peeking** one shows `Pin`, since it is already as folded as it can get.
/// - Written only on a change: a settled shell costs a comparison per button.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn show_the_dock_pins(
    view: Res<ShellView>,
    floating: Res<FloatingDocks>,
    mut pairs: Query<(&DockPins, &mut Node, &Children)>,
    pins: Query<(&PinButton, &Children)>,
    folds: Query<(&FoldButton, Entity)>,
    mut texts: Query<&mut Text>,
    mut tips: Query<&mut Tooltip>,
    mut nodes: Query<&mut Node, Without<DockPins>>,
    mut commands: Commands,
) {
    for (DockPins(side), mut pair, kids) in &mut pairs {
        let state = view.dock_state(*side);
        let peeking = floating.of(*side) == Over::Peeking;
        let shown = match state {
            DockState::Floating => true,
            DockState::Docked => view.rails,
            DockState::Folded => peeking,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if pair.display != display {
            pair.display = display;
        }
        let words = pin_words(state);
        for kid in kids.iter() {
            if let Ok((_, pin_kids)) = pins.get(kid) {
                set_words(pin_kids, words, &mut texts, &mut tips, kid, &mut commands);
            }
            // **A Folded dock has nothing to fold**: only the peek's pin is offered.
            if folds.get(kid).is_ok()
                && let Ok(mut node) = nodes.get_mut(kid)
            {
                let display = if state == DockState::Folded { Display::None } else { Display::Flex };
                if node.display != display {
                    node.display = display;
                }
            }
        }
    }
}

/// Writes a button's label and tooltip when they differ.
fn set_words(
    kids: &Children,
    (label, tip): (&str, &str),
    texts: &mut Query<&mut Text>,
    tips: &mut Query<&mut Tooltip>,
    button: Entity,
    commands: &mut Commands,
) {
    for kid in kids.iter() {
        if let Ok(mut text) = texts.get_mut(kid)
            && text.0 != label
        {
            label.clone_into(&mut text.0);
            commands.entity(button).insert(AccessibleLabel::new(label));
        }
    }
    if let Ok(mut tooltip) = tips.get_mut(button)
        && tooltip.text != tip
    {
        tip.clone_into(&mut tooltip.text);
    }
}

/// **Measure how much of the viewport the Floating docks cover**, from their laid-out rects. A peek is not counted.
pub fn measure_the_cover(
    frame: Option<Res<Frame>>,
    docks: Query<(&FloatingDock, &ComputedNode, &UiGlobalTransform)>,
    laid: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut cover: ResMut<RoomCover>,
) {
    let Some(frame) = frame else { return };
    let Ok((node, at)) = laid.get(frame.viewport) else { return };
    let viewport = crate::ops_brp::node_rect(node, at);
    let mut next = RoomCover::default();
    if viewport.w > 0.0 {
        for (mark, node, at) in &docks {
            if mark.peek {
                continue;
            }
            let rect = crate::ops_brp::node_rect(node, at);
            if rect.w <= 0.0 {
                continue;
            }
            match mark.side {
                Side::Left => next.left = next.left.max(((rect.x + rect.w - viewport.x) / viewport.w).clamp(0.0, 1.0)),
                Side::Right => next.right = next.right.max(((viewport.x + viewport.w - rect.x) / viewport.w).clamp(0.0, 1.0)),
            }
        }
        // Two covers that leave less than the floor are scaled down together, so neither side vanishes.
        let room = 1.0 - MIN_UNCOVERED_SHARE;
        let sum = next.left + next.right;
        if sum > room {
            next.left *= room / sum;
            next.right *= room / sum;
        }
    }
    if (cover.left - next.left).abs() > COVER_EPSILON || (cover.right - next.right).abs() > COVER_EPSILON {
        *cover = next;
    }
}

/// **A press on a dock's button.** Pin docks a Floating or a peeking dock and floats a Docked one; Fold folds it.
///
/// The pin is the person's setting, kept per workspace in their file; a fold is the session's.
#[allow(clippy::too_many_arguments)]
pub fn press_a_dock_control(
    activate: On<Activate>,
    pins: Query<&PinButton>,
    folds: Query<&FoldButton>,
    mut view: ResMut<ShellView>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    settings: Option<ResMut<crate::settings::EditorSettings>>,
    file: Option<Res<crate::settings::UserSettingsFile>>,
    state: Option<ResMut<crate::editor::EditorState>>,
) {
    let now: ShellView = *view;
    let mut next = now;
    if let Ok(FoldButton(side)) = folds.get(activate.entity) {
        match side {
            Side::Left => next.left_hidden = true,
            Side::Right => {
                next.right_hidden = true;
                next.right_follows = false;
            }
        }
        if next != now {
            *view = next;
        }
        return;
    }
    let Ok(PinButton(side)) = pins.get(activate.entity) else { return };
    match now.dock_state(*side) {
        DockState::Docked => set_floats(&mut next, *side, true),
        DockState::Floating => set_floats(&mut next, *side, false),
        // A peek is a Folded dock shown for a moment: pinning it docks it.
        DockState::Folded => {
            set_floats(&mut next, *side, false);
            match side {
                Side::Left => next.left_hidden = false,
                Side::Right => next.right_hidden = false,
            }
        }
    }
    if next != now {
        *view = next;
    }
    let Some(workspace) = workspace.as_deref().copied() else { return };
    keep_the_pins(workspace, next, settings, file, state);
}

fn set_floats(view: &mut ShellView, side: Side, floats: bool) {
    match side {
        Side::Left => view.left_floats = floats,
        // **A pin is the person's, and ends what the selection opened** (UX-44, #766): the dock is no longer one the follower may close.
        Side::Right => {
            view.right_floats = floats;
            view.right_follows = false;
        }
    }
}

/// **Keep the person's pins: in the settings the editor is running on, and in their file** (`dock_floats`). A workspace whose
/// docks are both pinned has no key.
fn keep_the_pins(
    workspace: crate::workspace::Workspace,
    view: ShellView,
    settings: Option<ResMut<crate::settings::EditorSettings>>,
    file: Option<Res<crate::settings::UserSettingsFile>>,
    state: Option<ResMut<crate::editor::EditorState>>,
) {
    let entry = crate::settings::DockFloats { left: view.left_floats, right: view.right_floats };
    let key = workspace.id().to_owned();
    if let Some(mut settings) = settings {
        let kept = settings.dock_floats.get(&key).copied().unwrap_or_default();
        if kept != entry {
            if entry == crate::settings::DockFloats::default() {
                settings.dock_floats.remove(&key);
            } else {
                settings.dock_floats.insert(key.clone(), entry);
            }
        }
    }
    // **Nothing is written to a test or to a run with no file**: no `UserSettingsFile` is no place the person asked the editor
    // to keep anything.
    let Some(file) = file else { return };
    if let Err(why) = crate::setting_catalogue::edit_layer(&file.0, move |layer| {
        if entry == crate::settings::DockFloats::default() {
            layer.dock_floats.remove(&key);
        } else {
            layer.dock_floats.insert(key, entry);
        }
        Ok(())
    }) && let Some(mut state) = state
    {
        state.status.problem(format!("the pin was not saved: {why}"));
    }
}
