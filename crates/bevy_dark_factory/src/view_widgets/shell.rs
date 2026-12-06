//! **The shell's mounts, marks and host widget** (`docs/design/hot-chrome.md` C4, HC-27, #794).
//!
//! The shell's small parts (the dock rails, the dock buttons, the activity bar, the one line) are views (`src/views/`). What a view cannot say is
//! kept here, each as small as it can be:
//!
//! - **Mounts** are the node a `ViewRoot` stands on where the part meets the frame: a rail's column with its edge and ground, the pair of dock
//!   buttons placed at a dock's corner. The view is the one child of the mount, as every view is, and holds the part's words and its controls.
//! - **`shell_icon_button`** is the one host widget: a button drawn by an icon of the editor's own atlas. A view carries words and numbers, never a
//!   `Handle<Image>`, so the atlas is read when the node is built, and the icon is named by the view (`icon`).
//! - **`shell_tip`** is a mark that is a tooltip: the words a source says, written to the node's `Tooltip` whenever they change. A tooltip is a
//!   component, and a view says only the words.
//! - **`shell_rails_button`**, **`dock_float_pin`** and **`dock_float_fold`** are the data marks the shell's own systems and tests find a control by.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy_gooey::{FocusRegion, IconSource, SideTab, Tooltip, ViewRegistry};
use serde::Deserialize;

use bevy_gooey::view::NoProps;

use super::HostReason;
use crate::activity_bar::{ActivityBar, ActivityStrip, ActivityTabs, BAR_NAME};
use crate::chrome::{self, Side};
use crate::inspector_view::{PoseBlock, PoseInspector, PoseView, PoseWidget};
use crate::outliner::{Outliner, OutlinerTree, select_the_pieces};
use crate::session::{DocumentName, DocumentStrip};
use crate::workspace::Workspace;
use crate::dock_float::{DockPins, DockPinsOf, FoldButton, PinButton};
use crate::shell_rails::{DockRail, RAIL_TOP_PAD_PX, RAIL_W_PX, RailButton, RailOf};

/// Why this file's widget is written in Rust (C4): an icon is a cell of an atlas image, and a view holds no handle.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// How far a dock's two buttons stand in from its top and right edges, design px.
pub const PINS_INSET_PX: f32 = 4.0;

/// **The stack order of a dock's buttons among the dock's own children**: above every panel, which is spawned later.
pub const PINS_Z: i32 = 10;

/// **A tooltip's words**, from a source: the node's `Tooltip` says them.
#[derive(Component, Clone, Debug, Deserialize)]
#[serde(transparent)]
#[component(on_insert = say_the_tip)]
pub struct TipWords(pub String);

fn say_the_tip(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(words) = world.get::<TipWords>(entity).map(|tip| tip.0.clone()) else { return };
    if let Some(mut tip) = world.get_mut::<Tooltip>(entity) {
        if tip.text != words {
            tip.text = words;
        }
    } else {
        world.commands().entity(entity).insert(Tooltip::new(words));
    }
}

/// **A tab's name is its label**: the mark queues [`DocumentName`] onto the first text among the tab's children, which is the one `edge_tab` spawned, because the
/// widget's own label is a child and a marker cannot go in its bundle (a tab that drew its name twice would measure twice).
#[derive(Component, Default)]
#[component(on_add = name_the_label)]
pub struct TabName;

fn name_the_label(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).queue(|mut entity: EntityWorldMut| {
        let id = entity.id();
        entity.world_scope(|world| {
            let words = world.get::<Children>(id).and_then(|children| children.iter().find(|child| world.get::<Text>(*child).is_some()));
            if let Some(words) = words {
                world.entity_mut(words).insert(DocumentName);
            }
        });
    });
}

/// **The document strip's own node**: the row of tabs, the tab list a screen reader walks, a group apart from what comes before it.
pub fn session_strip_mount() -> impl Bundle {
    (
        DocumentStrip,
        bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Stretch), ..default() }),
        chrome::Gap::Tight.class(),
        bevy_gooey::Spacing { margin: chrome::margin_left(chrome::STEP_GROUP), ..default() },
        bevy::a11y::AccessibilityNode::from(accesskit::Node::new(accesskit::Role::TabList)),
    )
}

/// **The outliner block's own node**: a column in the Map door's INSPECTOR panel that holds the block's view and names it for the outliner's queries.
pub fn outliner_mount() -> impl Bundle {
    (Outliner::default(), Name::new("outliner"), bevy_gooey::column(0.0), chrome::Gap::Tight.class())
}

/// **The pose block's own node**: a column in the Map door's INSPECTOR panel, which holds the block's view and, under it, the references block's mount.
///
/// **A tight gap, as the block was built before it was a view**: the gap is what stands between the history row and the references block, two views' roots in one
/// column, and without it the INSPECTOR's content was one gap shorter than main's.
pub fn pose_block_mount() -> impl Bundle {
    (PoseBlock, Name::new("pose block"), bevy_gooey::column(0.0), chrome::Gap::Tight.class())
}

/// **Make `id` gooey's reflect inspector over the selection's pose** ([`PoseView`], on the entity [`PoseInspector`] names): an edit made in it arrives as an
/// `InspectorChange` on this node, and `inspector_view::pose_edits_are_operations` turns it into the operation that owns the field.
fn make_the_pose_inspector(world: &mut World, id: Entity) {
    let Some(view) = world.get_resource::<PoseInspector>().and_then(|slot| slot.0) else {
        warn!("the pose inspector was asked for before the editor spawned the pose it edits: it is not drawn");
        return;
    };
    let Ok(mut node) = world.get_entity_mut(id) else { return };
    node.insert((
        PoseWidget,
        Name::new("pose inspector"),
        bevy_gooey::inspector(bevy_gooey::InspectTarget::component::<PoseView>(view)),
        bevy_gooey::InspectMixed::default(),
    ));
}

/// **A rail's own node**: a column [`RAIL_W_PX`] wide in the bands' own ground, with the edge it shares with the room, which holds one icon button.
///
/// **A rail is interface**: the pointer on it is not on the map, and the pointer resting on it is what opens the dock (`Hovered` is true for the
/// entity and everything under it).
pub fn rail_mount(side: Side, root: Entity) -> impl Bundle {
    let ink = chrome::ink();
    let (name, edge) = match side {
        Side::Left => ("Left rail", bevy_gooey::Sides { right: Some(1.0), ..default() }),
        Side::Right => ("Right rail", bevy_gooey::Sides { left: Some(1.0), ..default() }),
    };
    (
        Name::new(name),
        AccessibleLabel::new(name),
        DockRail(side),
        RailOf(root),
        bevy_gooey::column_with(0.5, bevy_gooey::RowLayout { align: Some(AlignItems::Center), shrink: Some(0.0), ..default() }),
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(RAIL_W_PX)), height: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        bevy_gooey::Spacing { padding: bevy_gooey::Sides { top: Some(bevy_gooey::Space::Px(RAIL_TOP_PAD_PX)), ..default() }, ..default() },
        bevy_gooey::BorderPx(edge),
        BackgroundColor(ink.bar_bg),
        chrome::Ground(ink.bar_bg),
        chrome::BandGround,
        BorderColor::all(ink.panel_edge),
        bevy_gooey::InkFollow,
        Hovered::default(),
        bevy::picking::Pickable::default(),
    )
}

/// **A dock's two buttons, at its top corner**: absolutely placed in the dock, over its first panel's corner. gooey's `placed` pins the pair
/// [`PINS_INSET_PX`] in from the dock's top right corner (absolute, so it takes no room and the pointer goes through it to what is under it);
/// the view's row is the line of buttons, a gap apart (`.dock-float-pair`). The pair starts closed (`ShownFollow::closed`): `show_the_dock_pins`
/// owns its `display` and opens it when the view asks.
// PLACES-ITSELF-OK: not a panel; a dock's two buttons stand at its corner over the panel's own margin, so they take no room from the dock and Classic's layout is the one it was.
pub fn pins_mount(side: Side, root: Entity) -> impl Bundle {
    let name = match side {
        Side::Left => "Left dock buttons",
        Side::Right => "Right dock buttons",
    };
    (
        Name::new(name),
        DockPins(side),
        DockPinsOf(root),
        bevy_gooey::placed(UiRect { top: Val::Px(PINS_INSET_PX), right: Val::Px(PINS_INSET_PX), ..UiRect::all(Val::Auto) }),
        bevy_gooey::ShownFollow::closed(),
        ZIndex(PINS_Z),
    )
}

/// **The activity bar's own node**: a column of the tabs, as tall as the frame, that never gives way, with the edge it shares with the docks
/// along its right.
///
/// **A focus region of its own, so F6 reaches it** (UI-35, #229): viewport, bar, docks and back. The arrows move between its tabs, which is what
/// `ArrowPolicy::Navigate` is.
pub fn activity_bar_mount(frame: Entity, shown: Vec<(Workspace, usize)>) -> impl Bundle {
    let ink = chrome::ink();
    (
        ActivityBar { frame, shown },
        bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Stretch), shrink: Some(0.0), ..default() }),
        bevy_gooey::Sizing { height: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        bevy_gooey::BorderPx(bevy_gooey::Sides { right: Some(crate::style::metrics().layout.edge_w), ..default() }),
        bevy_gooey::InkOverride { edge: Some(ink.panel_edge), ..default() },
        BackgroundColor(ink.bar_bg),
        BorderColor::all(ink.panel_edge),
        FocusRegion::navigate(),
        AccessibleLabel::new(BAR_NAME),
    )
}

/// **A tab's tooltip**: the words, and the chord on a keycap beside them.
pub fn tab_tooltip(words: String, shortcut: bevy_gooey::Shortcut) -> Tooltip {
    Tooltip::new(words).with_shortcut(shortcut)
}

/// **Make `id` the activity bar's strip**: gooey's vertical tab list, one icon tab per workspace in [`ActivityTabs`] (the sliding selection indicator, the
/// arrows, Enter and the roving focus are gooey's), and a pick goes to that workspace.
fn make_the_activity_strip(world: &mut World, id: Entity) {
    let Some(tabs) = world.get_resource::<ActivityTabs>().cloned() else { return };
    let atlas = world.get_resource::<crate::toolbar::ToolbarAtlas>();
    let side_tabs: Vec<SideTab> = tabs
        .shown
        .iter()
        .map(|(workspace, count)| {
            let tab = SideTab::new(workspace.title()).count(*count);
            match atlas.and_then(|atlas| {
                crate::icons::index(workspace.icon()).map(|index| IconSource::Atlas { image: atlas.image.clone(), layout: atlas.layout.clone(), index })
            }) {
                Some(source) => tab.icon(source),
                None => tab,
            }
        })
        .collect();
    let strip = ActivityStrip(tabs.shown.iter().map(|(w, _)| *w).collect());
    let Ok(mut node) = world.get_entity_mut(id) else { return };
    node.insert((bevy_gooey::side_tabs_icons(side_tabs, tabs.selected), strip)).observe(crate::activity_bar::go_to_the_workspace);
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IconProps {
    /// The icon's name in the editor's own set (`icons.yaml`).
    icon: String,
}

/// **Make `id` the icon button of `icon`**, drawn from the editor's atlas. A name the set does not hold, or an atlas not yet decoded, draws nothing and says so.
fn make_the_icon_button(world: &mut World, id: Entity, icon: &str) {
    let Some(atlas) = world.get_resource::<crate::toolbar::ToolbarAtlas>() else {
        warn!("an icon button `{icon}` was asked for before the icon sheet was decoded: it is not drawn");
        return;
    };
    let Some(index) = crate::icons::index(icon) else {
        warn!("an icon button names `{icon}`, which the icon set does not hold: it is not drawn");
        return;
    };
    let source = IconSource::Atlas { image: atlas.image.clone(), layout: atlas.layout.clone(), index };
    let words = world.get::<TipWords>(id).map(|tip| tip.0.clone()).unwrap_or_default();
    let Ok(mut node) = world.get_entity_mut(id) else { return };
    node.insert(bevy_gooey::icon_button(source, Tooltip::new(words)));
}

/// **Register this file's widget and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<TabName>("session_tab_name").data_mark::<TipWords>("shell_tip").data_mark::<RailButton>("shell_rails_button").data_mark::<PinButton>("dock_float_pin").data_mark::<FoldButton>("dock_float_fold").data_mark::<bevy_gooey::Shown>("shell_shown");
    r.widget("shell_outliner_tree", |e, _: &NoProps, _| {
        e.insert((
            bevy_gooey::tree(Vec::<bevy_gooey::TreeNode>::new()),
            OutlinerTree,
            bevy_gooey::SelectMode::Multi,
            bevy_gooey::observe(select_the_pieces),
        ));
    });
    r.widget("shell_pose_inspector", |e, _: &NoProps, _| {
        let id = e.id();
        e.commands().queue(move |world: &mut World| make_the_pose_inspector(world, id));
    });
    r.widget("shell_activity_strip", |e, _: &NoProps, _| {
        let id = e.id();
        e.commands().queue(move |world: &mut World| make_the_activity_strip(world, id));
    });
    r.widget("shell_icon_button", |e, p: &IconProps, _| {
        let (id, icon) = (e.id(), p.icon.clone());
        e.commands().queue(move |world: &mut World| make_the_icon_button(world, id, &icon));
    });
}
