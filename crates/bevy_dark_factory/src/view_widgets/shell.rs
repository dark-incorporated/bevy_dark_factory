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

use std::sync::Arc;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::relationship::RelatedSpawner;
use bevy::ecs::spawn::{SpawnIter, SpawnWith};
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy_gooey::{FocusRegion, IconSource, SideTab, Tooltip, ViewRegistry};
use serde::Deserialize;


use super::HostReason;
use crate::app_verbs::AppVerb;
use crate::commands;
use crate::keys::Live;
use bevy_gooey::view::NoProps;
use crate::icons;
use crate::one_line::OneLineMount;
use crate::toolbar::{LABELLED_BUTTON, ModeTip, ModeTips, PLACE_ICON, ToolModes, Toolbar, ToolbarAtlas, ToolbarCommand, shown, tools};
use crate::menu_bar::{self, ActivityBarItem, DrawnWith, EditorMenuBar, LineMenu, LineTitle, MenuCommand, NothingToChoose, RowWord, RowWords, Slot, StatisticsItem};
use crate::words::Words;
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
    r.text_widget("shell_line_word", |e, p: &LineWordProps, ctx| {
        e.insert((
            Text::new(ctx.text().to_owned()),
            TextColor(p.ink.color()),
            chrome::typed(chrome::text::LABEL),
            TextLayout::no_wrap(),
            bevy_gooey::Role::Sized,
            bevy_gooey::Sizing { clip: Some(true), ..default() },
            bevy_gooey::TextFlow { shrink: Some(p.shrink), min_width: Some(bevy_gooey::Extent::Px(0.0)), ..default() },
            bevy::picking::Pickable::IGNORE,
        ));
    });
    r.widget("shell_line_row", |e, _: &NoProps, _| {
        e.insert(bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), shrink: Some(0.0), ..default() }));
        // **The row's own first child**, so it stays the line's first whatever a host moves in beside the view's nodes (gooey puts those first, ahead of the view's).
        let mut menu = Entity::PLACEHOLDER;
        e.with_children(|row| {
            menu = row.spawn(bevy_gooey::StyleClass::of("one-line-menu")).id();
        });
        e.commands().queue(move |world: &mut World| make_the_menu_bar(world, menu, MenuBarKind::Line));
    });
    r.widget("shell_toolbar", |e, _: &NoProps, _| {
        let id = e.id();
        e.commands().queue(move |world: &mut World| make_the_toolbar(world, id));
    });
    r.widget("shell_menu_bar", |e, p: &MenuBarProps, _| {
        let (id, kind) = (e.id(), p.menu);
        e.commands().queue(move |world: &mut World| make_the_menu_bar(world, id, kind));
    });
    r.widget("shell_icon_button", |e, p: &IconProps, _| {
        let (id, icon) = (e.id(), p.icon.clone());
        e.commands().queue(move |world: &mut World| make_the_icon_button(world, id, &icon));
    });
}

// ── the menu bar (HC-27, #794) ──────────────────────────────────────────────────────────────────────────────

/// **The mount of the full menu bar**: the node the editor and its tests find the bar by ([`EditorMenuBar`]), the chords and arrangements its rows were
/// drawn with ([`DrawnWith`]), and the frame's width. A bar folded to `Display::None` is hidden too (`ShownFollow`: `Visibility::Hidden`, so its
/// `InheritedVisibility` is false), because gooey's F10 and Alt take the keyboard to the first *visible* bar, and without this the folded full bar still
/// counted as visible and won the pick over the line's menu.
pub(crate) fn menu_bar_mount(drawn: DrawnWith) -> impl Bundle {
    (
        EditorMenuBar,
        drawn,
        bevy_gooey::ShownFollow,
        bevy_gooey::column(0.0),
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
    )
}

/// **Which menu bar `shell_menu_bar` is**: the full bar, or the one line's first control (UX-46, #768), whose one title opens every menu of the full bar as a
/// submenu of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MenuBarKind {
    Full,
    Line,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MenuBarProps {
    /// Which bar the node is.
    menu: MenuBarKind,
}

/// **The two settings the bar's ticks say**, read when it is drawn: `follow_the_statistics_setting` and `follow_the_activity_bar_setting` keep them true after.
#[derive(Clone, Copy)]
struct Ticks {
    statistics: bool,
    activity_bar: bool,
}

/// **Everything a bar is drawn from**, read once from the world when the widget is built, because the spawners are closures the relationship machinery
/// calls later and they hold no world.
struct MenuBarState {
    live: Live,
    ticks: Ticks,
    menus: Vec<(&'static str, Vec<Slot>)>,
    arrangements: Vec<String>,
    words: Arc<RowWords>,
}

fn read_the_menu_bar(world: &World) -> Option<MenuBarState> {
    let Some(words) = world.get_resource::<Words>() else {
        warn!("a menu bar was asked for before the words were read: it is not drawn");
        return None;
    };
    let live = world.get_resource::<Live>().copied().unwrap_or_default();
    let settings = world.get_resource::<crate::settings::EditorSettings>();
    let ticks = Ticks { statistics: settings.is_some_and(|s| s.show_statistics), activity_bar: settings.is_none_or(|s| s.show_activity_bar) };
    let arrangements = menu_bar::arrangements_shown(settings, world.get_resource::<Workspace>());
    let recent = menu_bar::recent_projects(world.get_resource::<crate::recent::RecentProjects>());
    let menus = menu_bar::menus_for(&recent, &arrangements, world.contains_resource::<crate::dev_mode::DevMode>());
    Some(MenuBarState { live, ticks, menus, arrangements, words: Arc::new(RowWords::read(words)) })
}

/// **The full bar's titles**, each with its menu's rows.
fn full_titles(state: MenuBarState) -> impl Bundle {
    let MenuBarState { live, ticks, menus, words, .. } = state;
    Children::spawn(SpawnWith(move |parent: &mut RelatedSpawner<ChildOf>| {
        for (title, slots) in menus {
            let words = words.clone();
            parent.spawn(bevy_gooey::menu_title(
                title,
                Children::spawn(SpawnWith(move |menu: &mut RelatedSpawner<ChildOf>| {
                    for slot in slots {
                        menu_slot(menu, slot, live, ticks, &words);
                    }
                })),
            ));
        }
    }))
}

/// **The one line's one title**, [`menu_bar::LINE_MENU_TITLE`], whose menu holds every menu of the full bar as a submenu.
fn line_titles(state: MenuBarState) -> impl Bundle {
    let MenuBarState { live, ticks, menus, words, .. } = state;
    Children::spawn(SpawnWith(move |parent: &mut RelatedSpawner<ChildOf>| {
        let tip = Tooltip::new(words.line_tip.clone());
        parent.spawn((
            LineTitle,
            tip,
            bevy_gooey::menu_title(
                menu_bar::LINE_MENU_TITLE,
                Children::spawn(SpawnWith(move |menu: &mut RelatedSpawner<ChildOf>| {
                    for (title, slots) in menus {
                        let words = words.clone();
                        menu.spawn(bevy_gooey::submenu(
                            title,
                            Children::spawn(SpawnWith(move |rows: &mut RelatedSpawner<ChildOf>| {
                                for slot in slots {
                                    menu_slot(rows, slot, live, ticks, &words);
                                }
                            })),
                        ));
                    }
                })),
            ),
        ));
    }))
}

/// **Make `id` a menu bar**: gooey's bar, with the menus the editor's own data lays out (`menu_bar::layout`: a menu is a category and its rows are the commands
/// whose id starts with it).
fn make_the_menu_bar(world: &mut World, id: Entity, kind: MenuBarKind) {
    let Some(state) = read_the_menu_bar(world) else { return };
    let (rebound, arrangements) = (state.live.3, state.arrangements.clone());
    let Ok(mut node) = world.get_entity_mut(id) else { return };
    match kind {
        MenuBarKind::Full => {
            node.insert(bevy_gooey::menu_bar(full_titles(state)));
        }
        MenuBarKind::Line => {
            node.insert((LineMenu, DrawnWith { rebound, arrangements }, bevy_gooey::menu_bar(line_titles(state))));
        }
    }
}

/// **Draw the line's menu again in place**, when a rebound key or a kept arrangement moved what its rows were drawn from. The bar's own node, its observer
/// and its place in the line stay: only its titles are new.
pub(crate) fn rebuild_the_line_menu(world: &mut World, bar: Entity) {
    let Some(state) = read_the_menu_bar(world) else { return };
    let drawn = DrawnWith { rebound: state.live.3, arrangements: state.arrangements.clone() };
    let Ok(mut node) = world.get_entity_mut(bar) else { return };
    node.despawn_related::<Children>();
    node.insert((drawn, line_titles(state)));
}

/// **A tick row**: a check item with its marker and the observer that acts on it.
fn tick(menu: &mut RelatedSpawner<ChildOf>, marker: impl Bundle, word: RowWord, label: &str, on: bool, observer: impl Bundle) {
    menu.spawn((marker, word, bevy_gooey::check_item(label, on), observer));
}

/// **A setting's tick** (#302): choosing it writes `key` to the user's settings file, which the editor reads back as it reads an edit made by hand.
fn setting_tick(menu: &mut RelatedSpawner<ChildOf>, marker: impl Bundle, word: RowWord, label: &str, on: bool, key: &'static str) {
    tick(
        menu,
        marker,
        word,
        label,
        on,
        bevy_gooey::observe(move |change: On<bevy_gooey::ValueChange<bool>>, file: Option<Res<crate::settings::UserSettingsFile>>| {
            if let Some(file) = file
                && let Err(why) = crate::setting_catalogue::write_key(&file.0, key, Some(crate::setting_catalogue::Value::On(change.value)))
            {
                bevy::log::warn!("could not save {key}: {why}");
            }
        }),
    );
}

/// One row of a menu.
fn menu_slot(menu: &mut RelatedSpawner<ChildOf>, slot: Slot, live: Live, ticks: Ticks, words: &RowWords) {
    match slot {
        Slot::Command(action) => {
            let command = commands::command(action);
            menu.spawn((MenuCommand(action), bevy_gooey::menu_item(words.title_of(&command)).with_shortcut(command.shortcut_in(live))));
        }
        Slot::Guide => {
            for page in crate::help::PAGES {
                menu.spawn((AppVerb::GuidePage(page.id), bevy_gooey::menu_item(page.title)));
            }
        }
        Slot::Verb(verb) => {
            let mut item = bevy_gooey::menu_item(verb.title());
            if let Some(shortcut) = verb.shortcut() {
                item = item.with_shortcut(shortcut);
            }
            menu.spawn((verb, item));
        }
        Slot::Recent(projects) => {
            let rows: Vec<_> = projects
                .into_iter()
                .map(|path| {
                    let verb = AppVerb::OpenRecent(path);
                    let item = bevy_gooey::menu_item(verb.title());
                    (verb, item)
                })
                .collect();
            menu.spawn((RowWord(|words| &words.open_recent), bevy_gooey::submenu(words.open_recent.as_str(), Children::spawn(SpawnIter(rows.into_iter())))));
        }
        Slot::Separator => {
            menu.spawn(bevy_gooey::separator());
        }
        Slot::ResetLayout => {
            menu.spawn((AppVerb::ResetLayout, bevy_gooey::menu_item(AppVerb::ResetLayout.title())));
        }
        Slot::SaveArrangement => {
            let item = bevy_gooey::menu_item(AppVerb::SaveArrangement.title()).with_shortcut(crate::chords::chord(crate::chords::Fixed::SaveArrangement));
            menu.spawn((AppVerb::SaveArrangement, item));
        }
        Slot::SwapBackArrangement => {
            let item = bevy_gooey::menu_item(AppVerb::SwapBackArrangement.title()).with_shortcut(crate::chords::chord(crate::chords::Fixed::SwapBackArrangement));
            menu.spawn((AppVerb::SwapBackArrangement, item));
        }
        Slot::Arrangements(names) => {
            // **An empty list is a sentence, not an empty submenu.** A person who has kept none reads
            // what the verb above does instead of opening a menu with nothing in it.
            if names.is_empty() {
                menu.spawn((NothingToChoose, RowWord(|words| &words.no_arrangements), bevy_gooey::menu_item(words.no_arrangements.as_str())));
            } else {
                let rows: Vec<_> = names
                    .into_iter()
                    .map(|name| {
                        let verb = AppVerb::ChooseArrangement(name.clone());
                        (verb, bevy_gooey::menu_item(name))
                    })
                    .collect();
                menu.spawn((RowWord(|words| &words.arrangements), bevy_gooey::submenu(words.arrangements.as_str(), Children::spawn(SpawnIter(rows.into_iter())))));
            }
        }
        Slot::NightShift => tick(menu, crate::night_shift::NightShiftItem, RowWord(|words| &words.show_agent), &words.show_agent, false, bevy_gooey::observe(crate::night_shift::toggle_the_night_shift)),
        Slot::PauseAgent => tick(menu, crate::night_shift::PauseItem, RowWord(|words| &words.pause_agent), &words.pause_agent, false, bevy_gooey::observe(crate::night_shift::toggle_the_pause)),
        Slot::FollowAgent => tick(menu, crate::night_shift::FollowItem, RowWord(|words| &words.follow_agent), &words.follow_agent, true, bevy_gooey::observe(crate::night_shift::toggle_the_follow)),
        Slot::LeftPanel => tick(menu, crate::shell_view::LeftPanelItem, RowWord(|words| &words.show_left_panel), &words.show_left_panel, true, bevy_gooey::observe(crate::shell_view::toggle_the_left_panel)),
        Slot::Zen => tick(menu, crate::shell_view::ZenItem, RowWord(|words| &words.zen_mode), &words.zen_mode, false, bevy_gooey::observe(crate::shell_view::toggle_zen)),
        Slot::ReloadPanel => tick(menu, crate::shell_view::ReloadPanelItem, RowWord(|words| &words.show_reload_panel), &words.show_reload_panel, false, bevy_gooey::observe(crate::shell_view::toggle_the_reload_panel)),
        Slot::Outliner => tick(menu, crate::outliner::OutlinerItem, RowWord(|words| &words.show_outliner), &words.show_outliner, false, bevy_gooey::observe(crate::outliner::toggle_the_outliner)),
        // **View ▸ Show outline** (SG-04, #403): spawned on demand, for the outliner's reason.
        Slot::FileOutline => tick(menu, crate::file_outline::OutlineItem, RowWord(|words| &words.show_outline), &words.show_outline, false, bevy_gooey::observe(crate::file_outline::toggle_the_outline)),
        // **View ▸ Show library** (UI-52, #238): the library as a grid of portraits, with its own search and a tag row.
        Slot::Library => tick(menu, crate::library_browser::LibraryItem, RowWord(|words| &words.show_library), &words.show_library, false, bevy_gooey::observe(crate::library_browser::toggle_the_library)),
        // **View ▸ Game UI preview** (UI-03, #211): the one place a project's game skin is drawn.
        Slot::GameUi => tick(menu, crate::game_ui_preview::GameUiPreviewItem, RowWord(|words| &words.game_ui_preview), &words.game_ui_preview, false, bevy_gooey::observe(crate::game_ui_preview::toggle_the_preview)),
        // **View ▸ Light map** (UI-80, #254). Gated with the slot: a build without the overlay has no row that looks live and does nothing.
        #[cfg(feature = "bevy_light_grid")]
        Slot::LightMap => tick(menu, crate::light_overlay::LightMapItem, RowWord(|words| &words.light_map), &words.light_map, false, bevy_gooey::observe(crate::light_overlay::on_light_map_item)),
        // **View ▸ Show style areas** (SG-06, #405): a tick for the overlay that outlines the open map's areas. Off by default.
        Slot::StyleAreas => tick(menu, crate::design_areas::StyleAreasItem, RowWord(|words| &words.show_style_areas), &words.show_style_areas, false, bevy_gooey::observe(crate::design_areas::on_style_areas_item)),
        Slot::ActivityBar => setting_tick(menu, ActivityBarItem, RowWord(|words| &words.show_activity_bar), &words.show_activity_bar, ticks.activity_bar, "show_activity_bar"),
        Slot::Statistics => setting_tick(menu, StatisticsItem, RowWord(|words| &words.show_statistics), &words.show_statistics, ticks.statistics, "show_statistics"),
    }
}

// ── the one line (HC-27, #794) ──────────────────────────────────────────────────────────────────────────────

/// **The mount of the one line**: the node that stands in the frame while the bands are folded, the window wide and never squeezed, with the line's view on it.
pub fn one_line_mount() -> impl Bundle {
    (
        OneLineMount,
        bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }),
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
    )
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineWordProps {
    /// The word's ink.
    ink: super::InkName,
    /// How much of the row's squeeze the word takes: **one line of words, never two**, a word is not wrapped and, when the window is narrow, the long ones (the
    /// project's name, the cue's sentence) are clipped at the row's end while the short ones keep their width.
    shrink: f32,
}

// ── the shell's two runtime marks (HC-27, #794) ─────────────────────────────────────────────────────────────

/// **The Art control, spawned at the status band's end** by `chrome::spawn_status_band`.
///
/// A chip, as the band's `Terminal` label is: one click is its gesture. **It may be squeezed, and its own word may not wrap** (NS-25, #727): at 1024 x 640 a shrinking chip wrapped
/// `Art NN%` onto two lines and hung 3.7 px below the window, so the chip gives way (`TextFlow { shrink: 1.0 }`) **and** its word stays on one line, clipping at the chip's own width.
/// The band is itself hand-built (`chrome.rs`), so the chip is made here, as one host widget's worth, until the band is a view.
pub fn spawn_the_art_share_chip(band: &mut ChildSpawnerCommands, marker: impl Bundle, words: &str, tip: String) -> Entity {
    let ink = chrome::ink();
    let mut chip = chrome::chip(band, marker, words, chrome::text::CONTROL, ink.text, ink.bar_bg, ink.panel_edge);
    // Queued after `chrome::chip`'s own command, so the word it rewrote exists by the time this runs.
    let id = chip.id();
    chip.commands().queue(move |world: &mut World| {
        let kids: Vec<Entity> = world.get::<Children>(id).map(|kids| kids.iter().collect()).unwrap_or_default();
        if let Some(words) = kids.into_iter().find(|kid| world.get::<Text>(*kid).is_some())
            && let Ok(mut words) = world.get_entity_mut(words)
        {
            words.insert(TextLayout::default().with_no_wrap());
        }
    });
    chip.insert((Name::new("art share"), bevy_gooey::TextFlow { shrink: Some(1.0), ..default() }, bevy_gooey::Tooltip::new(tip)));
    id
}

/// **The workspace mark's box**: placed in the viewport's bottom-left corner, a pad in and one pad above the compass's square (`compass_px`), drawn over the art and counted against it
/// (NS-25, #727); the cue's own backing is the sheet's opaque float surface, with the chip's inset and corner and the tight gap between the icon and the words.
pub fn workspace_mark(inset_px: f32, compass_px: f32, z: i32) -> impl Bundle {
    (
        bevy_gooey::placed(UiRect { left: Val::Px(inset_px), bottom: Val::Px(inset_px + compass_px + inset_px), ..UiRect::all(Val::Auto) }),
        bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), align: Some(AlignItems::Center), ..default() },
        bevy_gooey::StyleClass::of("chrome-chip chrome-float chrome-gap-tight"),
        GlobalZIndex(z),
        chrome::Floats,
        Name::new("workspace mark"),
    )
}

/// **The mark's three words**: the workspace's icon (when the atlas is loaded), its title and its chord.
pub fn fill_the_workspace_mark(row: &mut ChildSpawnerCommands, icon: &str, title: &str, chord: &str, atlas: Option<&crate::toolbar::ToolbarAtlas>) {
    let ink = chrome::ink();
    if let Some(atlas) = atlas
        && let Some(index) = crate::icons::index(icon)
    {
        row.spawn(bevy_gooey::icon(bevy_gooey::IconSource::Atlas { image: atlas.image.clone(), layout: atlas.layout.clone(), index }));
    }
    row.spawn((Text::new(title.to_owned()), TextColor(ink.text), chrome::typed(chrome::text::CONTROL), bevy::picking::Pickable::IGNORE));
    if !chord.is_empty() {
        row.spawn((Text::new(chord.to_owned()), TextColor(ink.text), chrome::typed(chrome::text::HINT), bevy::picking::Pickable::IGNORE));
    }
}

// ── the toolbar (HC-27, #794) ───────────────────────────────────────────────────────────────────────────────

/// **The mount of the toolbar**: the node that stands in the frame after the chrome bar while the workspace has the map's tools, with the toolbar's view on it. It is the [`Toolbar`]: the view
/// (`shell_toolbar`) gives it its buttons.
pub fn toolbar_mount() -> impl Bundle {
    (Toolbar, bevy_gooey::column(0.0), bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() })
}

/// **The words under an icon of the primary group** (#302): the control's node turns to a column and this goes under the picture, one line, centred.
pub fn the_label_under_an_icon(words: &'static str, role: bevy_gooey::Role) -> impl Bundle {
    (
        Text::new(words),
        role,
        bevy::text::TextLayout::new(bevy::text::Justify::Center, bevy::text::LineBreak::NoWrap),
        bevy::picking::Pickable::IGNORE,
    )
}

/// **The toolbar's body**, from the icon sheet and the command registry: one gooey toggle group of the tool modes (which is the armed tool), the labelled Fill, a separator, and
/// every other command that has a picture as a one-shot button. Which commands those are, their titles and their keys are the registry's (`commands`); the place, the words and
/// the classes are the view's.
fn make_the_toolbar(world: &mut World, id: Entity) {
    let Some(atlas) = world.get_resource::<ToolbarAtlas>() else { return };
    let (image, layout) = (atlas.image.clone(), atlas.layout.clone());
    // **The first button stands off the window's edge by a skin gap** (#290). gooey keeps a tooltip `gap` clear of the window, and a box that cannot sit centred under a
    // button at the bar's left end slides along the button's edge; a button nearer the edge than that margin makes every below-the-button place count as clipped, so the
    // box was put *beside* the button, over its neighbours.
    let edge = world.resource::<bevy_gooey::GooeySkin>().gap;
    // **The words are read as they stand now**, and `crate::toolbar::redraw_the_toolbar_words` keeps them equal to the files after: a bar drawn again after a saved word says it.
    let (place_title, titles) = {
        let words = world.resource::<Words>();
        (words.text(crate::toolbar::PLACE_TITLE).to_owned(), commands::titles_in(words))
    };
    // **The bar is the mount's own node**: the tests, the fold and a switch that keeps the bar all know the `Toolbar` as the frame's child that holds the buttons, so the buttons are
    // the mount's children and this view node, which is the mount's first, stays an empty one that takes no room.
    let Some(mount) = world.get::<ChildOf>(id).map(ChildOf::parent) else { return };
    if let Ok(mut here) = world.get_entity_mut(id) {
        here.insert(bevy_gooey::ShownFollow::closed());
    }
    let Ok(mut node) = world.get_entity_mut(mount) else { return };
    // **The buttons are added to the mount's children, never in place of them**: the view's own node is one, and a mount that lost it would have its view built again.
    node.insert((Toolbar, bevy_gooey::toolbar(())));
    node.with_related_entities::<ChildOf>(move |parent: &mut RelatedSpawner<ChildOf>| {
                let title_of = |command: &commands::Command| titles.get(command.id).map_or(command.title, String::as_str).to_owned();
                let source = |index: usize| bevy_gooey::IconSource::Atlas { image: image.clone(), layout: layout.clone(), index };
                // **The tool modes are one gooey toggle group** (UI-37, #231): a group of options of
                // which exactly one is on, which is a tool mode exactly. Its value is written from
                // `EditorState` every frame by [`the_group_follows_the_armed_tool`], and a choice it
                // reports is handed to the same chord queue every other button uses.
                //
                // Each option's tooltip is recorded beside it ([`ModeTips`]), so a saved word reaches it in place.
                let mut options = Vec::new();
                let mut mode_tips = Vec::new();
                if let Some(index) = icons::index(PLACE_ICON) {
                    options.push(bevy_gooey::GroupOption::icon(source(index), bevy_gooey::Tooltip::new(place_title.clone())));
                    mode_tips.push(ModeTip::Place);
                }
                for (id, _) in tools().iter() {
                    let Some(command) = commands::by_id(id) else { continue };
                    let Some(index) = icons::index(command.id) else { continue };
                    options.push(bevy_gooey::GroupOption::icon(source(index), bevy_gooey::Tooltip::new(title_of(&command)).with_shortcut(command.shortcut)));
                    mode_tips.push(ModeTip::Command(command.id));
                }
                let mut modes = parent.spawn((ToolModes, ModeTips(mode_tips), bevy_gooey::toggle_group(options, 0)));
                // The group stands off the window's edge by that gap, in logical px (`Space::Px`).
                modes.insert(bevy_gooey::Spacing { margin: chrome::margin_left(bevy_gooey::Space::Px(edge)), ..default() });
                // **The one labelled button that is not a mode stands with the modes**, before the
                // separator: `LABELLED_BUTTON`'s own doc says Fill is "which the brush's own row of
                // tools stands beside". Spawning it in the command loop below put a 46.7-px worded
                // button in a run of 30.8-px pictures — `feedback-1793927698061`, *"Why is the fill
                // button larger here? It looks out of place."* — because that loop is where the
                // pictures live and Fill is not one of them.
                //
                // It stays a one-shot command and not a group option: `toolbar.rs`'s header says Fill
                // is "a one-shot flood from the cursor, not a mode", and a lit Fill would claim a mode
                // the editor does not have.
                if let Some(command) = commands::by_id(LABELLED_BUTTON.0)
                    && let Some(index) = icons::index(command.id)
                {
                    parent.spawn((
                        ToolbarCommand(command.id),
                        bevy_gooey::ButtonVariant::Ghost,
                        bevy_gooey::icon_button(source(index), bevy_gooey::Tooltip::new(title_of(&command)).with_shortcut(command.shortcut)),
                    ));
                }
                parent.spawn(bevy_gooey::toolbar_separator());
                // **Everything else is a one-shot command**, so it is a button and never a member of a
                // group: a lit "Undo" would be lying about what `Ctrl+Z` did.
                for command in shown() {
                    // The modes are the group above, and Fill is the labelled button above it: this loop
                    // is the pictures, and neither belongs in it.
                    if tools().iter().any(|(id, _)| *id == command.id) || command.id == LABELLED_BUTTON.0 {
                        continue;
                    }
                    let Some(index) = icons::index(command.id) else {
                        continue;
                    };
                    parent.spawn((
                        ToolbarCommand(command.id),
                        bevy_gooey::ButtonVariant::Ghost,
                        bevy_gooey::icon_button(source(index), bevy_gooey::Tooltip::new(title_of(&command)).with_shortcut(command.shortcut)),
                    ));
                    if command.id == "file.save" {
                        parent.spawn(bevy_gooey::toolbar_separator());
                    }
                }
    });
}
