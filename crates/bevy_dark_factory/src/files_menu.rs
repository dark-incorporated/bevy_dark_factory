//! **The Files tree's right-click menu**: New file, New folder, Rename, Duplicate, Delete (#507).
//!
//! The tree had no right-click at all: a person who wanted a `notes/` folder or a second copy of a YAML file did it in their
//! file manager and the tree redrew a poll later. This is the menu, and **every item is a front end for an operation**
//! ([`crate::ops_files_verbs`]), so a menu choice is one log line and one `Cmd+Z`, the same as an agent's call:
//!
//! | item | dispatches |
//! |---|---|
//! | New file | `file_create` with the typed name |
//! | New folder | `file_create` of `<folder>/.gitkeep`, which is how a folder is made (a folder has no operation of its own) |
//! | Rename | `file_rename` with the typed name; the extension is kept |
//! | Duplicate | `file_create` with `copy_from` the file's own path |
//! | Delete | `file_delete` |
//!
//! # Delete is last
//!
//! The issue's own argument: leading with the creates pushes Delete below a fixed menu's height, so the thing a person
//! right-clicked a file to do ends up behind a scroll. One row each, Delete last.
//!
//! # The folder is the target of a right-click on empty space
//!
//! gooey opens a menu at the entity the click reached, and the tree's own node carries this menu, so a right-click that hits
//! no row reaches the tree — the folder. A row of the tree names the same menu, so a right-click on a file reaches that row,
//! and `row_of` reads which file it was from [`crate::files::TreeNames`] — the tree's own record of what each row key
//! names, so the menu cannot disagree with the row it is drawn on.
//!
//! # A name is typed on the menu row, not in a second dialog
//!
//! `bevy_gooey` has no prompt widget, and a modal for one word is heavier than the row that asks for it. Each naming item is
//! a row carrying a [`text_input`]: typing keeps the name on the row ([`PendingName`]) and the row's own click runs it. A
//! menu that closes loses the draft, which is what closing a menu means.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ContextMenu, ContextTarget, ViewApp as _, ViewCall, ViewRoot};
use serde_json::Value;

use crate::editor::EditorState;
use crate::files::{FilesTree, TreeNames};
use crate::project::Project;
use crate::view_host::ViewHostAppExt as _;

/// **The menu's view** (`src/views/files_menu.yaml`, HC-33, #800): a context menu of three naming rows, a separator and two items.
const VIEW: &str = "files_menu";

/// **The menu's items, top to bottom**, as the words a person reads (`src/words/files_menu.yaml`, which `tests/the_files_words_are_the_constants.rs` holds equal to this
/// table). One table, so the menu and its test read the same list.
pub const ITEMS: [&str; 5] = ["New file", "New folder", "Rename", "Duplicate", "Delete"];

/// What a naming row is for: the operation it runs and the thing it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Naming {
    /// Make this file. `dir` makes a folder (by the `.gitkeep` inside it); `dir_of` is the folder it goes in, empty for the
    /// project's root.
    Create { dir: bool, dir_of: String },
    /// Rename the file at this path.
    Rename(String),
}

/// **The name typed on a naming row**, and what the row is for. A component and not a resource: it is one row's own draft,
/// and the menu closing takes it with it.
#[derive(Component, Clone, Debug)]
pub struct PendingName {
    pub what: Naming,
    pub text: String,
}

/// The menu's panel.
#[derive(Component, Default)]
pub struct FilesMenu;

/// **The naming rows' marks**: each puts the row's own [`PendingName`], with what the row is for, on the row the moment it is built.
#[derive(Component, Default)]
#[component(on_add = pending_new_file)]
pub struct NewFileRow;
#[derive(Component, Default)]
#[component(on_add = pending_new_folder)]
pub struct NewFolderRow;
#[derive(Component, Default)]
#[component(on_add = pending_rename)]
pub struct RenameRow;

fn pending_row(mut world: DeferredWorld, entity: Entity, what: Naming) {
    world.commands().entity(entity).insert(PendingName { what, text: String::new() });
}

fn pending_new_file(world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    pending_row(world, entity, Naming::Create { dir: false, dir_of: String::new() });
}

fn pending_new_folder(world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    pending_row(world, entity, Naming::Create { dir: true, dir_of: String::new() });
}

fn pending_rename(world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    pending_row(world, entity, Naming::Rename(String::new()));
}

/// The menu's entity, so the tree and its rows can name it.
#[derive(Resource, Default, Clone, Copy)]
pub struct FilesMenuHandle(pub Option<Entity>);

/// **The menu is to be mounted once the views are read**: said when the editor is entered, acted on by [`mount_the_menu`].
#[derive(Resource)]
struct MountMenu;

pub struct FilesMenuPlugin;

impl Plugin for FilesMenuPlugin {
    fn build(&self, app: &mut App) {
        crate::view_host::ensure(app);
        app.view_mark::<FilesMenu>("files_menu_root")
            .view_mark::<NewFileRow>("files_menu_new_file")
            .view_mark::<NewFolderRow>("files_menu_new_folder")
            .view_mark::<RenameRow>("files_menu_rename");
        app.add_view_verb("files_menu_typed", files_menu_typed)
            .add_view_verb("files_menu_naming", files_menu_naming)
            .add_view_verb("files_menu_duplicate", files_menu_duplicate)
            .add_view_verb("files_menu_delete", files_menu_delete);
        app.init_resource::<FilesMenuHandle>()
            .add_systems(OnEnter(crate::screen::Screen::Editor), ask_for_the_menu)
            // **Mounted from `Update`, after the views are read**: a view mounted before them is refused and never built.
            .add_systems(
                Update,
                (mount_the_menu.after(crate::view_host::sync_views).before(bevy_gooey::ViewSet::Bind), keep_the_handle, name_the_menu_on_the_tree, name_the_menu_on_rows)
                    .chain()
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}

fn ask_for_the_menu(mut commands: Commands) {
    let _timed = crate::profile::door_span("files_menu::ask_for_the_menu");
    commands.insert_resource(MountMenu);
}

/// **Mount the one menu** the tree and every row of it name, the frame after the editor is entered: the screen's sweep takes it when the door closes, so the next
/// door needs its own.
fn mount_the_menu(mut commands: Commands, pending: Option<Res<MountMenu>>) {
    if pending.is_none() {
        return;
    }
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, crate::view_widgets::overlays::mount(), Name::new("files menu"), DespawnOnExit(crate::screen::Screen::Editor)));
    commands.remove_resource::<MountMenu>();
}

/// **The handle follows the menu**: a menu built again (a saved view respawns it) is the one the tree names from then on.
fn keep_the_handle(menus: Query<Entity, Added<FilesMenu>>, mut handle: ResMut<FilesMenuHandle>) {
    if let Some(menu) = menus.iter().last() {
        handle.0 = Some(menu);
    }
}

/// **The tree's own node names the menu**, so a right-click on the tree's empty space targets the folder.
fn name_the_menu_on_the_tree(handle: Res<FilesMenuHandle>, trees: Query<(Entity, Option<&ContextMenu>), With<FilesTree>>, mut commands: Commands) {
    let Some(menu) = handle.0 else { return };
    for (tree, named) in &trees {
        if named.is_some_and(|c| c.0 == menu) {
            continue;
        }
        commands.entity(tree).try_insert(ContextMenu(menu));
    }
}

/// **Every row of the tree names the same menu.** The rows are a pool — the entity showing a file now may show a folder the
/// next frame — so the menu is put on each row and never taken off: what an item does is decided from the row's own key at
/// the click, not from which row it was when the menu was named.
fn name_the_menu_on_rows(handle: Res<FilesMenuHandle>, trees: Query<Entity, With<FilesTree>>, rows: Query<(Entity, &bevy_gooey::TableRow, Option<&ContextMenu>)>, mut commands: Commands) {
    let Some(menu) = handle.0 else { return };
    let Ok(tree) = trees.single() else { return };
    for (row, table_row, named) in &rows {
        if table_row.table != tree || named.is_some_and(|c| c.0 == menu) {
            continue;
        }
        commands.entity(row).try_insert(ContextMenu(menu));
    }
}

/// **What the menu was opened for**: the path under the project and whether it is a folder. `None` is the tree's empty space,
/// which is the project's root folder.
fn row_of(entity: Entity, parents: &Query<&ChildOf>, targets: &Query<&ContextTarget>, rows: Query<&bevy_gooey::TableRow>, trees: Query<&TreeNames>) -> Option<(String, bool)> {
    let target = ContextTarget::of(entity, parents, targets)?;
    // **Only a `TableRow` names a file**: the tree's own node, and anything above a row, is the folder.
    let row = rows.get(target).ok()?;
    trees.iter().next()?.names.get(&row.key).cloned()
}

/// **The person typed a name into a naming row.** Kept on the row, so the item that runs knows what to make.
fn files_menu_typed(In(call): In<ViewCall>, mut pending: Query<&mut PendingName>) -> Result<(), String> {
    let value = call.args.get("value").and_then(Value::as_str).ok_or("a naming row's value is a string")?;
    if let Ok(mut pending) = pending.get_mut(call.node) {
        pending.text = value.to_owned();
    }
    Ok(())
}

/// **Run a naming row**: New file, New folder or Rename, through its operation.
fn files_menu_naming(
    In(call): In<ViewCall>,
    mut names: Query<&mut PendingName>,
    parents: Query<&ChildOf>,
    targets: Query<&ContextTarget>,
    rows: Query<&bevy_gooey::TableRow>,
    trees: Query<&TreeNames>,
    mut commands: Commands,
) -> Result<(), String> {
    let Ok(pending) = names.get_mut(call.node) else { return Ok(()) };
    let typed = pending.text.trim().to_owned();
    if typed.is_empty() {
        return Ok(());
    }
    let what = pending.what.clone();
    // **The folder the new file goes in**: the right-clicked row when it is a folder, its parent when it is a file, and the
    // project's root when the click reached no row at all.
    let target = row_of(call.node, &parents, &targets, rows, trees);
    let (dir_of, on_a_folder) = match &target {
        Some((rel, true)) => (rel.clone(), true),
        Some((rel, false)) => (folder_of(rel), false),
        None => (String::new(), true),
    };
    commands.queue(move |world: &mut World| {
        let dispatched = match &what {
            Naming::Create { dir, .. } => {
                let rel = join(&dir_of, &typed);
                // **A folder is made by the file inside it**: `file_create` makes one file, and a `.gitkeep` is the file that
                // keeps an otherwise empty folder in a project under version control.
                let path = if *dir { join(&rel, GITKEEP) } else { rel };
                ("file_create", serde_json::json!({"path": path, "text": ""}))
            }
            // **Rename acts on a file row**, and its own operation says so when the row is not one.
            Naming::Rename(_) => match &target {
                Some((rel, false)) => ("file_rename", serde_json::json!({"path": rel, "to": typed})),
                _ => ("file_rename", serde_json::json!({"path": typed, "to": typed})),
            },
        };
        let _ = on_a_folder;
        dispatch_and_say(world, dispatched.0, dispatched.1);
    });
    Ok(())
}

/// **Run Duplicate**: the file under the right-click, made again beside itself.
fn files_menu_duplicate(
    In(call): In<ViewCall>,
    parents: Query<&ChildOf>,
    targets: Query<&ContextTarget>,
    rows: Query<&bevy_gooey::TableRow>,
    trees: Query<&TreeNames>,
    mut commands: Commands,
) -> Result<(), String> {
    let Some((rel, is_dir)) = row_of(call.node, &parents, &targets, rows, trees) else { return Ok(()) };
    if is_dir {
        return Ok(());
    }
    // **Beside itself, with ` copy` in the name.** `file_create` refuses a path already there rather than overwriting, so a
    // second Duplicate is refused naming the copy: that refusal is the honest answer, where a number in the name would be the
    // editor guessing how many copies a person wants.
    let copy = copy_name(&rel);
    commands.queue(move |world: &mut World| {
        dispatch_and_say(world, "file_create", serde_json::json!({"path": copy, "copy_from": rel}));
    });
    Ok(())
}

/// **Run Delete**: the file under the right-click, through its operation, which is where the guards are.
fn files_menu_delete(
    In(call): In<ViewCall>,
    parents: Query<&ChildOf>,
    targets: Query<&ContextTarget>,
    rows: Query<&bevy_gooey::TableRow>,
    trees: Query<&TreeNames>,
    mut commands: Commands,
) -> Result<(), String> {
    let Some((rel, is_dir)) = row_of(call.node, &parents, &targets, rows, trees) else { return Ok(()) };
    if is_dir {
        return Ok(());
    }
    commands.queue(move |world: &mut World| {
        dispatch_and_say(world, "file_delete", serde_json::json!({"path": rel}));
    });
    Ok(())
}

/// The file that makes an otherwise empty folder a folder a project keeps.
pub const GITKEEP: &str = ".gitkeep";

/// **`path copy`**, in the same folder and with the extension kept: `notes/a.md` becomes `notes/a copy.md`.
pub fn copy_name(rel: &str) -> String {
    let (folder, name) = match rel.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, rel),
    };
    let made = match name.split_once('.') {
        Some((stem, extension)) => format!("{stem} copy.{extension}"),
        None => format!("{name} copy"),
    };
    match folder {
        Some(folder) => format!("{folder}/{made}"),
        None => made,
    }
}

/// **The folder a path is in**, or empty for the project's root.
fn folder_of(rel: &str) -> String {
    rel.rsplit_once('/').map(|(folder, _)| folder.to_owned()).unwrap_or_default()
}

/// **`folder/name`**, or `name` at the root: one join, so a folder never becomes `//name`.
fn join(folder: &str, name: &str) -> String {
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}

/// **Dispatch an operation from the menu and say what it said**, on the status line — the same two lines every other menu of
/// the editor ends with, so a refusal is read where a refusal is always read.
fn dispatch_and_say(world: &mut World, operation: &str, params: serde_json::Value) {
    let Some(project) = world.get_resource::<Project>().cloned() else { return };
    let mut ctx = crate::ops::Ctx { project: Some(project), source: crate::ops::Source::Human, session: crate::ops::session_id(), ..crate::ops::Ctx::default() };
    let said = match crate::ops::dispatch(&mut ctx, operation, &params) {
        Ok(crate::ops::Applied::Done { outcome, operation_id, .. }) => Ok((outcome.summary.clone(), operation_id)),
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => Err(e.0),
    };
    if let Some(mut state) = world.get_resource_mut::<EditorState>() {
        match said {
            Ok((summary, id)) => {
                state.status.note(summary.clone());
                state.record_logged(id, summary, false);
            }
            Err(why) => state.status.problem(why),
        }
    }
}

/// **The menu and its New-file row, for a test.** `(panel, new_file_row)`: the menu the editor mounted, or one mounted here when the world has none (the view builds as it
/// is spawned). A world with no views read has neither, and the pair is `Entity::PLACEHOLDER` twice, which a test reads as a failure of its own.
#[doc(hidden)]
pub fn spawn_for_test(world: &mut World) -> (Entity, Entity) {
    if world.query_filtered::<Entity, With<FilesMenu>>().iter(world).next().is_none() {
        world.spawn((ViewRoot { view: VIEW.to_owned() }, crate::view_widgets::overlays::mount(), Name::new("files menu")));
    }
    let panel = world.query_filtered::<Entity, With<FilesMenu>>().iter(world).next();
    let item = world.query::<(Entity, &PendingName)>().iter(world).find(|(_, pending)| pending.what == Naming::Create { dir: false, dir_of: String::new() }).map(|(entity, _)| entity);
    (panel.unwrap_or(Entity::PLACEHOLDER), item.unwrap_or(Entity::PLACEHOLDER))
}
