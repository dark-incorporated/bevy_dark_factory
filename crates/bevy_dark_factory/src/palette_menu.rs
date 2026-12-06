//! **The menu of a library piece** (UI-36, #230): right-click a row of the Map's palette and that
//! piece's verbs open at the pointer: place it, mount it, send it back out of the kit.
//!
//! Like [`crate::piece_menu`] this builds nothing of its own: the menu is `bevy_gooey`'s `context_menu`,
//! spawned once and named on every palette row, and each item is a verb the editor already has, by the
//! piece's id and through the operation registry, so a menu choice is the key's or the click's one log
//! line and the same Cmd+Z:
//!
//! - **Place** is the row's own click (`brush_arm`).
//! - **Mount on floor / wall / ceiling** is `M`'s write (`piece_set_mount`), the mount the piece has now
//!   carrying its authored wall height.
//! - **Remove from the kit** is `Delete` on the Meshes shelf (`piece_remove`): the same refusal while a
//!   map places the piece, the same trip back to NOT IMPORTED.
//!
//! A palette row is a `Button`, and gooey's guide says a right-click on a button also activates it, so a
//! right-click arms the piece too. That is what a person means by choosing a row and asking what can be
//! done with it, and "Place" stays in the menu for the one who opened it by the keyboard.

use bevy::prelude::*;
use bevy_gooey::{ContextMenu, ViewApp as _, ViewCall, ViewRoot};
use blueprint_model::descriptor::{Mount, mount_height};

use crate::editor::{EditorState, PaletteRow, arm_piece, set_mount};
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::tiles::ImportState;
use crate::view_host::ViewHostAppExt as _;
use crate::view_widgets::kit::OpenedFor;
use crate::words::{Word, Words, WordsAppExt as _};

/// On the one menu every palette row names. A component and not a resource, for the reason
/// [`crate::piece_menu::PieceMenu`] gives. It is the mark `palette_menu` of `src/views/palette_menu.yaml`'s root.
#[derive(Component, Default)]
pub struct PaletteMenu;

/// What a menu item does to the piece.
#[derive(Clone, Copy)]
enum Verb {
    Place,
    Mount(MountKind),
    SendBack,
}

/// The mounts the menu offers: the three that need no further answer. A wall mount keeps the height the
/// piece has, or the list's default when it had none (the same carry `M` makes).
#[derive(Clone, Copy)]
enum MountKind {
    Floor,
    Wall,
    Ceiling,
}

/// The height `M` gives a piece that moves onto a wall with none of its own.
const DEFAULT_WALL_HEIGHT: f32 = 1.8;

/// The view the menu is drawn from: `src/views/palette_menu.yaml` (HC-32, #799). Its items are the words `palette_menu.place` to
/// `palette_menu.send_back`, and each runs the verb of the same name.
const VIEW: &str = "palette_menu";

/// The status line a mount's note says: `mount: <what the piece is mounted on>`.
const MOUNT_NOTE: Word = Word("palette_menu.mount_note(mount)");

/// Spawns the menu and names it on every palette row.
pub struct PaletteMenuPlugin;

impl Plugin for PaletteMenuPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::view_widgets::kit::ensure_opened_for(app);
        app.require_words(&[MOUNT_NOTE]);
        app.view_mark::<PaletteMenu>("palette_menu")
            .add_view_verb("palette_menu_place", place_it)
            .add_view_verb("palette_menu_mount_floor", mount_on_the_floor)
            .add_view_verb("palette_menu_mount_wall", mount_on_a_wall)
            .add_view_verb("palette_menu_mount_ceiling", mount_on_the_ceiling)
            .add_view_verb("palette_menu_send_back", send_it_back);
        // **Mounted once the editor's views are read, in the editor and not at start-up**: leaving a door despawns everything it made
        // (`screen::close_the_door`), the menu with it, and the next door needs its own.
        app.add_systems(Update, (mount_the_menu.after(crate::view_host::sync_views), name_on_rows.after(mount_the_menu)).run_if(in_state(Screen::Editor)));
    }
}

/// **The menu's mount**, so it is mounted once and the editor's exit takes it away with its menu.
#[derive(Component)]
struct PaletteMenuMount;

/// **Mount the menu once, after the views are read**: gooey's `context_menu` in a mount that takes no room.
fn mount_the_menu(mut commands: Commands, menus: Query<(), With<PaletteMenu>>, mounted: Query<(), With<PaletteMenuMount>>) {
    if !menus.is_empty() || !mounted.is_empty() {
        return;
    }
    let _timed = crate::profile::door_span("palette_menu::mount_the_menu");
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, PaletteMenuMount, DespawnOnExit(Screen::Editor), crate::view_widgets::project_page::menu_mount()));
}

/// A row is rebuilt whenever the library or the folds change, so the menu is named on the rows that do
/// not have it yet rather than once. The filter is an archetype test: it costs nothing while every row
/// has the menu.
fn name_on_rows(
    menu: Query<Entity, With<PaletteMenu>>,
    rows: Query<Entity, (With<PaletteRow>, Without<ContextMenu>)>,
    mut commands: Commands,
) {
    let Ok(menu) = menu.single() else {
        return;
    };
    for row in &rows {
        // `try_`: the palette rebuild runs in the same frame and may despawn a row this has just seen.
        commands.entity(row).try_insert(ContextMenu(menu));
    }
}

/// **What a menu item needs to act on the piece the menu was opened for.**
#[derive(bevy::ecs::system::SystemParam)]
struct Item<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    opened: Query<'w, 's, &'static OpenedFor>,
    rows: Query<'w, 's, &'static PaletteRow>,
    project: Option<ResMut<'w, Project>>,
    import: Option<ResMut<'w, ImportState>>,
    state: Option<ResMut<'w, EditorState>>,
    suggestions: Option<ResMut<'w, crate::labels::Suggestions>>,
    generation: Option<ResMut<'w, crate::labels::LabelGeneration>>,
    open: Option<Res<'w, OpenMap>>,
    words: Res<'w, Words>,
}

impl Item<'_, '_> {
    /// What `verb` does to the piece the menu was opened for, from the item at `node`.
    fn run(&mut self, node: Entity, verb: Verb) {
        let (Some(project), Some(import), Some(state)) = (self.project.as_deref_mut(), self.import.as_deref_mut(), self.state.as_deref_mut()) else {
            return;
        };
        let Some(row) = OpenedFor::of(node, &self.parents, &self.opened) else {
            return;
        };
        let Ok(PaletteRow(ix)) = self.rows.get(row) else {
            return;
        };
        let Some(id) = project.library.descriptors.get(*ix).map(|d| d.id.clone()) else {
            return;
        };
        let raised = import.status.raised();
        let done = match verb {
            Verb::Place => {
                arm_piece(state, project, self.open.as_deref(), &id);
                return;
            }
            Verb::Mount(kind) => {
                let had = project.measured.descriptors.iter().find(|d| d.id == id).and_then(|d| d.mount.as_ref()).and_then(mount_height);
                let want = match kind {
                    MountKind::Floor => Mount::OnFloor,
                    MountKind::Wall => Mount::OnWall { height: had.unwrap_or(DEFAULT_WALL_HEIGHT) },
                    MountKind::Ceiling => Mount::OnCeiling,
                };
                // Taken before the write, the only moment the old value still exists (`M` does the same).
                let before = import.snapshot(project);
                let landed = set_mount(import, project, &id, &want);
                if landed {
                    import.record(before);
                    let label = blueprint_model::descriptor::mount_label(Some(&want));
                    import.status.note(self.words.format(MOUNT_NOTE, &[("mount", &label)]));
                }
                landed
            }
            Verb::SendBack => {
                let (Some(suggestions), Some(generation)) = (self.suggestions.as_deref_mut(), self.generation.as_deref_mut()) else {
                    return;
                };
                send_back_out_of_library(project, import, state, suggestions, generation, &self.words, &id);
                return;
            }
        };
        hand_across(import, state, raised, done);
    }
}

/// **Place** is the row's own click: the piece is armed.
fn place_it(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Verb::Place);
    Ok(())
}

fn mount_on_the_floor(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Verb::Mount(MountKind::Floor));
    Ok(())
}

fn mount_on_a_wall(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Verb::Mount(MountKind::Wall));
    Ok(())
}

fn mount_on_the_ceiling(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Verb::Mount(MountKind::Ceiling));
    Ok(())
}

fn send_it_back(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Verb::SendBack);
    Ok(())
}

/// **The Map's status row is the editor's, not the Meshes shelf's**: hand the answer across. `raised` is
/// the refusal count before the verb ran, so only a refusal this verb raised is shown as a problem.
fn hand_across(import: &ImportState, state: &mut EditorState, raised: u64, done: bool) {
    if import.status.raised() > raised {
        state.status.problem(import.status.problem_text().to_owned());
    } else if done {
        state.status.note(import.status.note_text().to_owned());
    }
}

/// **Send the library piece `id` back out of the kit** (`Delete` on the Meshes shelf), and say what
/// became of it on the Map's status row. The menu's *Remove from the kit* item and the pie's *Delete*
/// slice (UX-45, #767) both come here, so the same refusal while a map places the piece reads the same.
pub(crate) fn send_back_out_of_library(
    project: &mut Project,
    import: &mut ImportState,
    state: &mut EditorState,
    suggestions: &mut crate::labels::Suggestions,
    generation: &mut crate::labels::LabelGeneration,
    words: &crate::words::Words,
    id: &str,
) {
    let raised = import.status.raised();
    let done = crate::tiles::send_back_out_of_library(project, import, suggestions, generation, words, id);
    hand_across(import, state, raised, done);
}
