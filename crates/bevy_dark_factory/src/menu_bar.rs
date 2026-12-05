//! **The menu bar: every command, in exactly one menu** (UI-31, #225).
//!
//! `docs/ui/vision.md` §4 puts a menu bar above the toolbar and §5 says what it holds: the categories
//! the registry already names (`file`, `edit`, `view`, `map`, `meshes`, `tiles`, `compose`, `rigs`,
//! `tools`, `help`), every command in exactly one of them. Nothing here declares a menu's contents: a
//! menu is a category, and its rows are the commands whose id starts with it. That is the one rule
//! that keeps the bar honest — a command added to the registry appears, and no command appears twice.
//!
//! **The bar is gooey's** (`menu_bar`, `menu_title`, `menu_item`), so Down, Enter, Space, a pad's south
//! button, Left and Right, F10/Alt and Escape are the crate's own, and the shortcut each row shows is
//! [`Command::shortcut_in`] — the chord the **settings** gave it, not the default, so a rebound key is
//! what the menu says.
//!
//! **A command that cannot run is `Disabled` with the registry's own reason** ([`Command::enabled`]).
//! The reason is the tooltip, which is also what a person sees walking onto the row by keyboard: a
//! greyed row that says nothing is the failure this guards. It is judged every frame the stance
//! changes and written only on a difference, because a menu is closed almost all the time.
//!
//! **Activating a row presses its chord**, through the same [`crate::command_run::Chords`] queue the
//! toolbar and the empty-map prompt use, so a menu item and its key are one dispatcher and one undo
//! step.

use std::path::PathBuf;

use bevy::ecs::spawn::{SpawnIter, SpawnWith};
use bevy::prelude::*;

use crate::app_verbs::AppVerb;
use crate::chrome::{Frame, FrameSystems};
use crate::command_run::Chords;
use crate::commands::{self, Command};
use crate::keys::{Action, Live};
use crate::screen::Screen;

/// **The order the menus read in** — `docs/ui/vision.md` §5's list, plus the three categories the
/// registry has that the vision's sentence does not name: `meshes` and `tiles` are the Kit door's
/// panels and `compose` is its composition tool. A command in no menu would be a command with no door
/// a person can find, so every category the registry declares is here, and
/// `every_category_has_a_menu` fails until a new one is.
///
/// It is a list rather than a sort so the bar does not move when a category is added: a new one is
/// appended.
pub const MENUS: [(&str, &str); 11] = [
    ("file", "File"),
    ("edit", "Edit"),
    ("view", "View"),
    ("workspace", "Workspace"),
    ("map", "Map"),
    ("meshes", "Meshes"),
    ("tiles", "Tiles"),
    ("compose", "Compose"),
    ("rigs", "Rigs"),
    ("tools", "Tools"),
    ("help", "Help"),
];

/// One row of a menu: the command it stands for, so a click resolves back to it and a test finds the
/// row by its words.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuCommand(pub crate::keys::Action);

/// **View → Show statistics** (#302): the one row of the bar that is a setting and not a command. It is a
/// tick, and choosing it writes `show_statistics` to the user's settings file, which the editor reads back
/// as it reads an edit made by hand; `follow_the_statistics_setting` keeps the tick on what the settings say.
#[derive(Component)]
pub struct StatisticsItem;

/// **View → Show activity bar** (NV-03, #380): a tick on the `show_activity_bar` setting, written to the user's settings file
/// like Show statistics, so the bar can be collapsed away and the choice is kept. `follow_the_activity_bar_setting` keeps the
/// tick on what the settings say.
#[derive(Component)]
pub struct ActivityBarItem;

/// The bar itself, so a test can find it and nothing else claims to be one.
#[derive(Component)]
pub struct EditorMenuBar;

/// **What the bar's rows were drawn from**: the settings' chords a row's shortcut is written with
/// ([`Command::shortcut_in`]), and the arrangement names `View ▸ Arrangements` lists.
///
/// A switch keeps the bar (#678), so either can change under a standing bar and the rows cannot follow it:
/// a rebinding is drawn by a new bar rather than by the next door, and so is a **newly kept arrangement**
/// (NS-27, #729) — without this the menu read "No arrangements yet" until the next door, which is the one
/// way the issue gives a person to choose one.
#[derive(Component)]
struct DrawnWith {
    rebound: crate::keys::Rebound,
    arrangements: Vec<String>,
}

/// **The editor's name, which is the one line's first control** (UX-46, #768): the title that opens every menu of the full bar, one
/// submenu each, while the bands are folded.
pub const LINE_MENU_TITLE: &str = "Dark Factory";

/// **The menu bar the one line carries** (UX-46, #768): a gooey bar with one title ([`LINE_MENU_TITLE`]) whose menu holds the full bar's
/// menus as submenus. It is spawned with the line, so it exists only while the bands are folded and the full bar stands, hidden, under
/// its own marker ([`EditorMenuBar`]). It is built by the same `layout` the full bar is, so a command is in the same menu in both.
#[derive(Component)]
pub struct LineMenu;

/// **The line's first control**: the title the menus open from. A marker so the line's floor reaches it
/// (`one_line::floor_the_line`) and a test finds it.
#[derive(Component)]
pub struct LineTitle;

pub struct MenuBarPlugin;

impl Plugin for MenuBarPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::command_run::CommandRunPlugin>() {
            app.add_plugins(crate::command_run::CommandRunPlugin);
        }
        app.add_systems(
            Update,
            (keep_the_menu_bar, read_the_titles_as_controls, refresh_the_rows, follow_the_statistics_setting, follow_the_activity_bar_setting)
                .chain()
                .after(FrameSystems)
                .run_if(in_state(Screen::Editor)),
        )
        .add_systems(
            Update,
            take_the_escape_that_closed_a_menu
                .after(bevy_gooey::GooeySystems::Navigate)
                .before(crate::keys::Phase::Act)
                .run_if(in_state(Screen::Editor)),
        )
        .add_systems(Update, restock_the_line_menu.after(FrameSystems).run_if(in_state(Screen::Editor)))
        .add_observer(on_menu_item_activate);
    }
}

/// **`Esc` that closes a menu is the menu's, not also the editor's back-out** (#287).
///
/// gooey closes an open menu on `Esc` in its `Navigate` set, and `Esc` is the editor's own `Cancel`,
/// which peels the armed piece: one press put the menu away *and* the brush down. gooey does not say
/// that it took the key, but it does take `MenuOpen` off the title when it closes the menu, so a press
/// of `Esc` in the frame a menu closed is the press that closed it, and it is taken ([`take`]) before
/// the verbs run. A menu closed by choosing a row or by a click elsewhere has no `Esc` in its frame, so
/// nothing is taken from it.
///
/// [`take`]: crate::confirm::take
fn take_the_escape_that_closed_a_menu(
    mut closed: RemovedComponents<bevy_gooey::MenuOpen>,
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
) {
    // Drained every frame, so a menu closed by a click does not leave its removal waiting for a later
    // `Esc`.
    let a_menu_closed = closed.read().count() > 0;
    if a_menu_closed {
        crate::confirm::take(&mut keyboard, KeyCode::Escape);
    }
}

/// The menu bars standing: each one's entity, the node it hangs from, and the chords its rows were drawn with.
type MenuBars<'w, 's> = Query<'w, 's, (Entity, Option<&'static ChildOf>, Option<&'static DrawnWith>), With<EditorMenuBar>>;

/// **The bar is there while the workbench is, a question or not** (#299).
///
/// It used to be taken down while the editor's own question was up, because the interface's tests count `Role::ButtonText`
/// over the whole world to say what a dialog's answers are. That made the layout jump by the bar's height (34 px) every
/// time a question opened and closed. The bar's titles are retagged ([`read_the_titles_as_controls`]) and a menu's rows are
/// not buttons, so the count is the dialog's alone, and the dialog's scrim covers the bar: nothing is reachable through it.
///
/// It is a system rather than `OnEnter` for one more reason: the bar is a child of the frame's root, which the frame
/// respawns on every door, so "there is a frame and no bar" is the condition that covers both a new screen and a new door.
///
/// **A switch keeps the bar** (#678, #541): `screen::close_the_door` lifts it off the frame it sweeps, and this puts it
/// back at the top of the new frame, in the switch's own frame, so it is never laid out anywhere else. A leave sweeps it
/// with the frame, and the next door draws it again. Respawned, the bar was two thirds of a switch's new nodes.
#[allow(clippy::too_many_arguments)]
fn keep_the_menu_bar(
    mut commands: Commands,
    frame: Option<Res<Frame>>,
    live: Option<Res<Live>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    recents: Option<Res<crate::recent::RecentProjects>>,
    workspaces: Option<Res<crate::workspace::Workspace>>,
    dev: Option<Res<crate::dev_mode::DevMode>>,
    bars: MenuBars<'_, '_>,
) {
    let Some(frame) = frame else { return };
    let live = live.as_deref().copied();
    let rebound = live.unwrap_or_default().3;
    // **The rows the bar must show now**, compared against what it drew: a kept arrangement, a switch to a
    // workspace with its own, or a rebound key each draws a new bar.
    let arrangements = arrangements_shown(settings.as_deref(), workspaces.as_deref());
    let mut standing = false;
    for (bar, parent, drawn) in &bars {
        let stale = drawn.is_none_or(|drawn| drawn.rebound != rebound || drawn.arrangements != arrangements);
        if stale {
            commands.entity(bar).despawn();
            continue;
        }
        standing = true;
        if parent.map(ChildOf::parent) != Some(frame.root) {
            commands.entity(frame.root).insert_children(0, &[bar]);
        }
    }
    if standing {
        return;
    }
    spawn_menu_bar(
        &mut commands,
        &frame,
        live,
        settings.as_deref().is_some_and(|s| s.show_statistics),
        settings.as_deref().is_none_or(|s| s.show_activity_bar),
        recent_projects(recents.as_deref()),
        arrangements,
        dev.is_some(),
    );
}

/// **The last [`RECENT_SHOWN`] projects that are still there**, as File → Open recent lists them.
///
/// [`RECENT_SHOWN`]: crate::app_verbs::RECENT_SHOWN
fn recent_projects(recents: Option<&crate::recent::RecentProjects>) -> Vec<PathBuf> {
    let Some(Ok(recent)) = recents.map(|r| crate::recent::Recent::load(&r.0)) else { return Vec::new() };
    recent
        .listing()
        .into_iter()
        .filter(|row| !row.missing)
        .map(|row| row.project.path)
        .take(crate::app_verbs::RECENT_SHOWN)
        .collect()
}

/// **A row that stands in for a list with nothing in it.** Not a button and not a command: a sentence
/// saying what would fill the list, which is what `Slot::Arrangements` draws when the person has kept
/// none. A marker rather than plain text so a test can find it.
#[derive(Component)]
pub struct NothingToChoose;

/// **The open workspace's arrangements, by name, in the order the person's file spells them.**
///
/// The rows are the workspace's own: an arrangement kept on Map is not a row on Kit, because a layout
/// is a shape for a set of panels and the two workspaces do not draw the same ones.
fn arrangements_shown(
    settings: Option<&crate::settings::EditorSettings>,
    workspace: Option<&crate::workspace::Workspace>,
) -> Vec<String> {
    let workspace = workspace.copied().unwrap_or_default();
    settings
        .and_then(|settings| settings.arrangements.get(workspace.id()))
        .map(|names| names.keys().cloned().collect())
        .unwrap_or_default()
}

/// **A bar title's words are `ControlText`, not `ButtonText`** — the same retag
/// `empty_state::read_as_a_control` makes, for the same reason: this editor's tests count
/// `Role::ButtonText` over the whole world to say what a **dialog's answers** are, and
/// `the_bands_item_does_not_call_itself_a_button` requires that nothing outside a dialog reads as one.
/// A menu title is a bar control, not an answer to a question. The title is still gooey's (its button,
/// its `Activate`, its focus, its skin), and `bevy_gooey` has a request for a role of its own:
/// `dark-incorporated/bevy_gooey#39` (G-35).
fn read_the_titles_as_controls(
    mut commands: Commands,
    titles: Query<&Children, Added<bevy_gooey::MenuTitle>>,
    words: Query<(), With<Text>>,
) {
    for kids in &titles {
        for kid in kids.iter().filter(|k| words.contains(*k)) {
            commands.entity(kid).insert(bevy_gooey::Role::ControlText);
        }
    }
}

/// **One row of a menu**: a command of the registry, a verb of the application, the recent projects as a submenu, a line
/// between two groups, or the one setting the bar carries.
#[derive(Clone, Debug)]
enum Slot {
    Command(Action),
    Verb(AppVerb),
    /// **Every page of the written guide, in the guide's own order** (UI-91, #257): one row each, so
    /// Help finds every page and no page is named twice.
    Guide,
    Recent(Vec<PathBuf>),
    Separator,
    Statistics,
    /// View ▸ Show activity bar (NV-03, #380).
    ActivityBar,
    /// View ▸ Show outliner (UI-51, #237).
    Outliner,
    /// View ▸ Show outline (SG-04, #403): the open Markdown page's headings, in the Files panel.
    FileOutline,
    /// View ▸ Show library (UI-52, #238): the same library as a grid of portraits.
    Library,
    /// View ▸ Game UI preview (UI-03, #211): the project's game skin, drawn only inside that panel.
    GameUi,
    /// View ▸ Show agent (UI-60, #246).
    NightShift,
    /// View ▸ Pause agent writes (UI-60, #246).
    PauseAgent,
    /// View ▸ Follow the agent (AF-04, #360).
    FollowAgent,
    /// View ▸ Show left panel (feedback-1794146831022): the tick is the panel shown.
    LeftPanel,
    /// View ▸ Zen mode (feedback-1794146831022).
    Zen,
    /// View ▸ Show reload panel (UI-61, #247): the bottom dock, shown whatever the window's room.
    ReloadPanel,
    /// Window ▸ Reset layout (UI-33, #227).
    ResetLayout,
    /// **View ▸ Save arrangement** and **Window ▸ Swap back** (NS-27, #729), as app verbs.
    SaveArrangement,
    SwapBackArrangement,
    /// **View ▸ Arrangements ▸ `<name>`** (NS-27, #729): the open workspace's own, one row each, in the
    /// file's order. A submenu, like Open recent, because the rows are the person's data.
    Arrangements(Vec<String>),
    /// View ▸ Light map (UI-80, #254): a tick that shows or hides the viewport overlay. Only built in a
    /// build that has the overlay; `layout` adds it under the same `cfg` the row's spawn is under.
    #[cfg(feature = "bevy_light_grid")]
    LightMap,
    /// View ▸ Show style areas (SG-06, #405): outlines each area of the open map, with its name.
    StyleAreas,
}

/// **The Map menu, in the groups its keys fall into**: choosing and tools, turning and tipping, filling, and the map itself.
/// A map command in none of them is appended after the last, and `the_map_menu_names_every_map_command` fails until it is
/// placed, so the groups cannot go stale.
pub const MAP_GROUPS: [&[Action]; 4] = [
    // Place: what is in hand, and the tools that act on the pieces already down.
    &[
        Action::CycleTarget,
        Action::PalettePrev,
        Action::PaletteNext,
        Action::PickComposition,
        Action::CompositionPrev,
        Action::CompositionNext,
        Action::ArmComposition,
        Action::Remove,
        Action::MoveMode,
        Action::CloneMode,
        Action::RunMode,
    ],
    // Turn and tip: the pose of the piece in hand or under the cursor.
    &[Action::TurnPieceLeft, Action::TurnPieceRight, Action::TipX, Action::TipZ, Action::Straighten, Action::LiftDown, Action::LiftUp],
    // Fill: what the solvers lay down, and keeping or leaving it.
    &[Action::Fill, Action::Generate, Action::GenerateDeclared, Action::GenerateComposed, Action::AcceptProposal],
    // Map: the map's own settings. A note is the select tool's modifier-click now (#709), not a mode
    // the menus arm.
    &[Action::GroupFromSet, Action::RenameMap, Action::SetRule, Action::OwnToggle, Action::CycleGrid],
];

/// What `category`'s menu holds, in order. Every command of the category is in it exactly once: the ones the layout names where
/// it names them, and any it does not after them.
fn layout(category: &str, registry: &[Command], recent: Vec<PathBuf>, arrangements: Vec<String>) -> Vec<Slot> {
    let named: Vec<Slot> = match category {
        "file" => vec![
            Slot::Verb(AppVerb::NewProject),
            Slot::Verb(AppVerb::OpenProject),
            Slot::Recent(recent),
            Slot::Separator,
            Slot::Verb(AppVerb::AddMeshes),
            Slot::Separator,
            Slot::Command(Action::Save),
            Slot::Command(Action::MainMenu),
            Slot::Separator,
            Slot::Verb(AppVerb::Quit),
        ],
        "map" => MAP_GROUPS
            .iter()
            .enumerate()
            .flat_map(|(i, group)| {
                let rows = group.iter().copied().map(Slot::Command);
                let line = (i > 0).then_some(Slot::Separator);
                line.into_iter().chain(rows)
            })
            .collect(),
        "help" => vec![
            // The tour is the agent's guide channel, which the `debugger` feature builds (it is on by default, and in the app).
            #[cfg(feature = "debugger")]
            Slot::Verb(AppVerb::TakeTour),
            Slot::Verb(AppVerb::KeyboardShortcuts),
            Slot::Command(Action::Shortcuts),
            Slot::Separator,
            // The written guide, page by page (UI-91, #257). The rows are the catalog's, so a page
            // added to `docs/guide` appears here the frame it is listed, and one removed goes.
            Slot::Guide,
            Slot::Separator,
            Slot::Verb(AppVerb::GettingStarted),
            Slot::Verb(AppVerb::WhatsNew),
            Slot::Separator,
            Slot::Verb(AppVerb::ReportProblem),
            Slot::Verb(AppVerb::About),
        ],
        _ => Vec::new(),
    };
    let left_over: Vec<Slot> = registry
        .iter()
        .filter(|c| c.category() == category)
        .filter(|c| !named.iter().any(|s| matches!(s, Slot::Command(a) if *a == c.action)))
        .map(|c| Slot::Command(c.action))
        .collect();
    let mut slots: Vec<Slot> = named.into_iter().chain(left_over).collect();
    if category == "view" {
        slots.push(Slot::Separator);
        slots.push(Slot::Statistics);
        slots.push(Slot::ActivityBar);
        slots.push(Slot::LeftPanel);
        slots.push(Slot::Zen);
        slots.push(Slot::Verb(AppVerb::ClassicLayout));
        slots.push(Slot::Verb(AppVerb::FoldRightPanel));
        slots.push(Slot::Verb(AppVerb::ShowProblems));
        slots.push(Slot::Verb(AppVerb::MaximiseTerminal));
        slots.push(Slot::ReloadPanel);
        slots.push(Slot::Outliner);
        slots.push(Slot::FileOutline);
        slots.push(Slot::Library);
        slots.push(Slot::GameUi);
        #[cfg(feature = "bevy_light_grid")]
        slots.push(Slot::LightMap);
        slots.push(Slot::StyleAreas);
        slots.push(Slot::NightShift);
        slots.push(Slot::PauseAgent);
        slots.push(Slot::FollowAgent);
        slots.push(Slot::Separator);
        slots.push(Slot::SaveArrangement);
        slots.push(Slot::Arrangements(arrangements));
        slots.push(Slot::ResetLayout);
        slots.push(Slot::SwapBackArrangement);
    }
    slots
}

/// **The bar itself, at the top of the window.** The chrome bar was index 0 of the frame's root, so the
/// menu bar goes above it: index 0, and the chrome bar moves to 1.
#[allow(clippy::too_many_arguments)]
fn spawn_menu_bar(
    commands: &mut Commands,
    frame: &Frame,
    live: Option<Live>,
    show_statistics: bool,
    show_activity_bar: bool,
    recent: Vec<PathBuf>,
    arrangements: Vec<String>,
    development: bool,
) {
    let live = live.unwrap_or_default();
    // **What the bar is about to draw, put on it** so the next frame's comparison is against the same list
    // the rows came from. Taken before `arrangements` is moved into the menus.
    let arrangements_drawn = arrangements.clone();
    // One `Vec` per menu, built here rather than inside the spawner: the spawners are closures the
    // relationship machinery calls later, and a registry read inside one would be the second place
    // that decides what a menu holds.
    let menus = menus_for(&recent, &arrangements, development);
    let bar = commands
        .spawn((
            // **`ShownFollow`: a bar folded to `Display::None` is hidden too** (`Visibility::Hidden`, so its `InheritedVisibility` is
            // false). gooey's F10 and Alt take the keyboard to the first *visible* bar, and without this the folded full bar still
            // counted as visible and won the pick over the line's menu whenever the query met it first.
            (EditorMenuBar, DrawnWith { rebound: live.3, arrangements: arrangements_drawn.clone() }, bevy_gooey::ShownFollow),
            bevy_gooey::menu_bar(Children::spawn(SpawnWith(move |parent: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                for (title, slots) in menus {
                    parent.spawn(bevy_gooey::menu_title(
                        title,
                        Children::spawn(SpawnWith(move |menu: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                            for slot in slots {
                                spawn_slot(menu, slot, live, show_statistics, show_activity_bar);
                            }
                        })),
                    ));
                }
            }))),
        ))
        .id();
    commands.entity(frame.root).insert_children(0, &[bar]);
}

/// **Every menu of the bar, in order, with the rows it holds** — the one answer both the full bar and the one line's menu are drawn from
/// (UX-46, #768), so a command cannot be in a menu of one and not of the other.
fn menus_for(recent: &[PathBuf], arrangements: &[String], development: bool) -> Vec<(&'static str, Vec<Slot>)> {
    // **Only the commands this mode has** (HC-06, #773): a release's View menu does not list the style inspector.
    let registry = commands::all_in(development);
    MENUS.iter().map(|(category, title)| (*title, layout(category, &registry, recent.to_vec(), arrangements.to_vec()))).collect()
}

/// **The one line's menu: [`LINE_MENU_TITLE`], with every menu of the full bar as a submenu of it** (UX-46, #768).
///
/// A person who has folded the bands still has every command a path: the title opens the same menus the hidden bar holds, and the
/// chords that open them (F10, Alt) take focus to the first bar that is drawn, which is this one while the full bar is folded. Spawned
/// as the line's first child, so `line` is the node it hangs from.
pub(crate) fn spawn_line_menu(
    commands: &mut Commands,
    line: Entity,
    live: Option<Live>,
    settings: Option<&crate::settings::EditorSettings>,
    recents: Option<&crate::recent::RecentProjects>,
    workspace: Option<&crate::workspace::Workspace>,
    development: bool,
) {
    let live = live.unwrap_or_default();
    let show_statistics = settings.is_some_and(|s| s.show_statistics);
    let show_activity_bar = settings.is_none_or(|s| s.show_activity_bar);
    let arrangements = arrangements_shown(settings, workspace);
    let arrangements_drawn = arrangements.clone();
    let menus = menus_for(&recent_projects(recents), &arrangements, development);
    let bar = commands
        .spawn((
            (LineMenu, DrawnWith { rebound: live.3, arrangements: arrangements_drawn }, bevy_gooey::StyleClass::of("line-menu")),
            bevy_gooey::menu_bar(Children::spawn(SpawnWith(move |parent: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                parent.spawn((
                    LineTitle,
                    bevy_gooey::Tooltip::new("Every menu: File, Edit, View, Map and the rest"),
                    bevy_gooey::menu_title(
                        LINE_MENU_TITLE,
                        Children::spawn(SpawnWith(move |menu: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                            for (title, slots) in menus {
                                menu.spawn(bevy_gooey::submenu(
                                    title,
                                    Children::spawn(SpawnWith(move |rows: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                                        for slot in slots {
                                            spawn_slot(rows, slot, live, show_statistics, show_activity_bar);
                                        }
                                    })),
                                ));
                            }
                        })),
                    ),
                ));
            }))),
        ))
        .id();
    // **The menu is as wide as its one title**, not the row: gooey's bar is the parent's width, which would push the project's words to
    // the row's middle.
    commands.entity(bar).insert(bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Auto), ..default() });
    commands.entity(line).insert_children(0, &[bar]);
}

/// **The line's menu is drawn again when what its rows were drawn from moved**: a rebound key or a kept arrangement, as the full bar is
/// ([`keep_the_menu_bar`]). Costs a comparison per frame while the line stands and nothing when it does not.
fn restock_the_line_menu(
    mut commands: Commands,
    live: Option<Res<Live>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    recents: Option<Res<crate::recent::RecentProjects>>,
    workspaces: Option<Res<crate::workspace::Workspace>>,
    dev: Option<Res<crate::dev_mode::DevMode>>,
    bars: Query<(Entity, &DrawnWith, Option<&ChildOf>), With<LineMenu>>,
) {
    if bars.is_empty() {
        return;
    }
    let live = live.as_deref().copied();
    let rebound = live.unwrap_or_default().3;
    let arrangements = arrangements_shown(settings.as_deref(), workspaces.as_deref());
    for (bar, drawn, parent) in &bars {
        if drawn.rebound == rebound && drawn.arrangements == arrangements {
            continue;
        }
        commands.entity(bar).despawn();
        if let Some(parent) = parent {
            spawn_line_menu(&mut commands, parent.parent(), live, settings.as_deref(), recents.as_deref(), workspaces.as_deref(), dev.is_some());
        }
    }
}

/// One row of a menu.
fn spawn_slot(
    menu: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>,
    slot: Slot,
    live: Live,
    show_statistics: bool,
    show_activity_bar: bool,
) {
    match slot {
        Slot::Command(action) => {
            let command = commands::command(action);
            menu.spawn((MenuCommand(action), bevy_gooey::menu_item(command.title).with_shortcut(command.shortcut_in(live))));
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
            menu.spawn(bevy_gooey::submenu("Open recent", Children::spawn(SpawnIter(rows.into_iter()))));
        }
        Slot::Separator => {
            menu.spawn(bevy_gooey::separator());
        }
        Slot::ResetLayout => {
            menu.spawn((AppVerb::ResetLayout, bevy_gooey::menu_item(AppVerb::ResetLayout.title())));
        }
        Slot::SaveArrangement => {
            let mut item = bevy_gooey::menu_item(AppVerb::SaveArrangement.title());
            item = item.with_shortcut(crate::chords::chord(crate::chords::Fixed::SaveArrangement));
            menu.spawn((AppVerb::SaveArrangement, item));
        }
        Slot::SwapBackArrangement => {
            let mut item = bevy_gooey::menu_item(AppVerb::SwapBackArrangement.title());
            item = item.with_shortcut(crate::chords::chord(crate::chords::Fixed::SwapBackArrangement));
            menu.spawn((AppVerb::SwapBackArrangement, item));
        }
        Slot::Arrangements(names) => {
            // **An empty list is a sentence, not an empty submenu.** A person who has kept none reads
            // what the verb above does instead of opening a menu with nothing in it.
            if names.is_empty() {
                menu.spawn((crate::menu_bar::NothingToChoose, bevy_gooey::menu_item("No arrangements yet — Save arrangement… keeps one")));
            } else {
                let rows: Vec<_> = names
                    .into_iter()
                    .map(|name| {
                        let verb = AppVerb::ChooseArrangement(name.clone());
                        (verb, bevy_gooey::menu_item(name))
                    })
                    .collect();
                menu.spawn(bevy_gooey::submenu("Arrangements", Children::spawn(SpawnIter(rows.into_iter()))));
            }
        }
        Slot::NightShift => {
            menu.spawn((
                crate::night_shift::NightShiftItem,
                bevy_gooey::check_item("Show agent", false),
                bevy_gooey::observe(crate::night_shift::toggle_the_night_shift),
            ));
        }
        Slot::PauseAgent => {
            menu.spawn((
                crate::night_shift::PauseItem,
                bevy_gooey::check_item("Pause agent writes", false),
                bevy_gooey::observe(crate::night_shift::toggle_the_pause),
            ));
        }
        Slot::FollowAgent => {
            menu.spawn((
                crate::night_shift::FollowItem,
                bevy_gooey::check_item("Follow the agent", true),
                bevy_gooey::observe(crate::night_shift::toggle_the_follow),
            ));
        }
        Slot::LeftPanel => {
            menu.spawn((
                crate::shell_view::LeftPanelItem,
                bevy_gooey::check_item("Show left panel", true),
                bevy_gooey::observe(crate::shell_view::toggle_the_left_panel),
            ));
        }
        Slot::Zen => {
            menu.spawn((
                crate::shell_view::ZenItem,
                bevy_gooey::check_item("Zen mode", false),
                bevy_gooey::observe(crate::shell_view::toggle_zen),
            ));
        }
        Slot::ReloadPanel => {
            menu.spawn((
                crate::shell_view::ReloadPanelItem,
                bevy_gooey::check_item("Show reload panel", false),
                bevy_gooey::observe(crate::shell_view::toggle_the_reload_panel),
            ));
        }
        Slot::Outliner => {
            menu.spawn((
                crate::outliner::OutlinerItem,
                bevy_gooey::check_item("Show outliner", false),
                bevy_gooey::observe(crate::outliner::toggle_the_outliner),
            ));
        }
        // **View ▸ Show outline** (SG-04, #403): spawned on demand, for the outliner's reason.
        Slot::FileOutline => {
            menu.spawn((
                crate::file_outline::OutlineItem,
                bevy_gooey::check_item("Show outline", false),
                bevy_gooey::observe(crate::file_outline::toggle_the_outline),
            ));
        }
        // **View ▸ Show library** (UI-52, #238): the library as a grid of portraits, with its own search and
        // a tag row. Asked for here for the outliner's reason: a text box and a grid of cards are entities
        // that the screens counting every button in the world would find.
        Slot::Library => {
            menu.spawn((
                crate::library_browser::LibraryItem,
                bevy_gooey::check_item("Show library", false),
                bevy_gooey::observe(crate::library_browser::toggle_the_library),
            ));
        }
        // **View ▸ Game UI preview** (UI-03, #211): the one place a project's game skin is drawn. Asked
        // for here for the outliner's reason — the sample screen's buttons are entities the screens
        // counting every button in the world would find — so the panel is spawned on demand.
        Slot::GameUi => {
            menu.spawn((
                crate::game_ui_preview::GameUiPreviewItem,
                bevy_gooey::check_item("Game UI preview", false),
                bevy_gooey::observe(crate::game_ui_preview::toggle_the_preview),
            ));
        }
        // **View ▸ Light map** (UI-80, #254). Gated with the slot: a build without the overlay has no
        // row that looks live and does nothing, which is what `commands::enabled` exists to prevent.
        #[cfg(feature = "bevy_light_grid")]
        Slot::LightMap => {
            menu.spawn((
                crate::light_overlay::LightMapItem,
                bevy_gooey::check_item("Light map", false),
                bevy_gooey::observe(crate::light_overlay::on_light_map_item),
            ));
        }
        // **View ▸ Show style areas** (SG-06, #405): a tick for the overlay that outlines the open map's areas. Off by default.
        Slot::StyleAreas => {
            menu.spawn((
                crate::design_areas::StyleAreasItem,
                bevy_gooey::check_item("Show style areas", false),
                bevy_gooey::observe(crate::design_areas::on_style_areas_item),
            ));
        }
        Slot::ActivityBar => {
            menu.spawn((
                ActivityBarItem,
                bevy_gooey::check_item("Show activity bar", show_activity_bar),
                bevy_gooey::observe(|change: On<bevy_gooey::ValueChange<bool>>, file: Option<Res<crate::settings::UserSettingsFile>>| {
                    if let Some(file) = file
                        && let Err(why) = crate::setting_catalogue::write_key(&file.0, "show_activity_bar", Some(crate::setting_catalogue::Value::On(change.value)))
                    {
                        bevy::log::warn!("could not save Show activity bar: {why}");
                    }
                }),
            ));
        }
        Slot::Statistics => {
            menu.spawn((
                StatisticsItem,
                bevy_gooey::check_item("Show statistics", show_statistics),
                bevy_gooey::observe(|change: On<bevy_gooey::ValueChange<bool>>, file: Option<Res<crate::settings::UserSettingsFile>>| {
                    if let Some(file) = file
                        && let Err(why) = crate::setting_catalogue::write_key(&file.0, "show_statistics", Some(crate::setting_catalogue::Value::On(change.value)))
                    {
                        bevy::log::warn!("could not save Show statistics: {why}");
                    }
                }),
            ));
        }
    }
}

/// **A row says the settings' chord, and why it cannot run when it cannot.**
///
/// The comparison is against the `Disabled` component the row carries **now**, not against a record
/// kept beside it: the first version kept one and was wrong in the one way that matters — the spawn
/// filled the record and never put `Disabled` on the row, so every frame agreed there was nothing to
/// do and no row was ever greyed. Reading the component back is the only check that cannot disagree
/// with what the menu shows.
///
/// Nothing is written unless the answer changed: a menu is closed almost all the time, and an
/// unconditional write every frame would dirty the whole cascade sixty times a second
/// (`no_system_writes_every_frame.rs`; `light_the_focused_panel` and `hide_idle_scrollbars` are the
/// same shape). `Disabled`'s own hooks read the reason, so a row that already says the right thing
/// costs one comparison.
fn refresh_the_rows(
    mut commands: Commands,
    live: Option<Res<Live>>,
    rows: Query<(Entity, &MenuCommand, Option<&bevy_gooey::Disabled>)>,
) {
    let Some(live) = live else { return };
    for (entity, row, disabled) in &rows {
        let Some(command) = commands::by_id(commands::identity(row.0).0) else {
            continue;
        };
        let want = command.enabled(*live).err();
        if disabled.map(|d| d.0.as_str()) == want {
            continue;
        }
        match want {
            Some(reason) => {
                commands.entity(entity).insert(bevy_gooey::Disabled::new(reason));
            }
            None => {
                commands.entity(entity).remove::<bevy_gooey::Disabled>();
            }
        }
    }
}

/// The tick on View → Show activity bar says what the settings say, whichever way they were changed.
fn follow_the_activity_bar_setting(
    settings: Option<Res<crate::settings::EditorSettings>>,
    items: Query<(Entity, Has<bevy_gooey::Checked>), With<ActivityBarItem>>,
    mut commands: Commands,
) {
    let Some(settings) = settings else { return };
    for (item, ticked) in &items {
        match (settings.show_activity_bar, ticked) {
            (true, false) => {
                commands.entity(item).insert(bevy_gooey::Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<bevy_gooey::Checked>();
            }
            _ => {}
        }
    }
}

/// The tick on View → Show statistics says what the settings say, whichever way they were changed.
fn follow_the_statistics_setting(
    settings: Option<Res<crate::settings::EditorSettings>>,
    items: Query<(Entity, Has<bevy_gooey::Checked>), With<StatisticsItem>>,
    mut commands: Commands,
) {
    let Some(settings) = settings else { return };
    for (item, ticked) in &items {
        match (settings.show_statistics, ticked) {
            (true, false) => {
                commands.entity(item).insert(bevy_gooey::Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<bevy_gooey::Checked>();
            }
            _ => {}
        }
    }
}

/// **A row chosen is its command's chord pressed**, the same move the toolbar makes: one dispatcher,
/// one judge, one undo step.
fn on_menu_item_activate(
    activate: On<bevy_gooey::Activate>,
    rows: Query<&MenuCommand>,
    mut chords: ResMut<Chords>,
    live: Option<Res<Live>>,
) {
    let Ok(row) = rows.get(activate.entity) else {
        return;
    };
    let Some(command) = commands::by_id(commands::identity(row.0).0) else {
        return;
    };
    let live = live.map(|l| *l).unwrap_or_default();
    chords.queue(&command, live);
}
