//! **The menu of a placed piece** (UI-36, #230): the pie's *More* slice (UX-45, #767) opens its verbs at the pointer.
//!
//! The menu is `bevy_gooey`'s own `context_menu`, drawn once from `src/views/piece_menu.yaml` (HC-32, #799) and named on the pieces with
//! `ContextMenu`; this module builds nothing of its own. Two things are the editor's:
//!
//! - **Finding the piece.** The editor's pieces are scenes with no colliders, so no picking backend
//!   can hit one. The right-press is resolved by [`crate::pie`] the way the keys resolve "the piece under
//!   the cursor" (`editor::under_cursor_target`: the ray's first volume, then the `H` lock), and its *More*
//!   slice hands the piece to `open_menu_on`, the secondary `PointerClick` gooey's guide says a host
//!   sends when it does its own picking.
//! - **What the items do.** Each item is the verb a key already has (`editor::piece_verb`), by the
//!   piece's id and through the operation registry, so a menu choice is one log line and one `Cmd+Z`,
//!   the same as the key. Move arms the move tool with this piece in hand (`editor::carry_piece`); Note
//!   opens the note box on this piece (`editor::note_pick_piece`, shared with the select tool's
//!   Option-click). The chord each item shows is the command's own, read from `commands`.
//!
//! The keyboard way in (Shift+F10 on a focused widget) is gooey's and needs nothing here.

use bevy::camera::NormalizedRenderTarget;
use bevy::input::ButtonInput;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::*;
use bevy::window::WindowRef;
use bevy_gooey::{ContextMenu, ViewApp as _, ViewCall, ViewRoot};

use crate::editor::{
    CloneDrag, EditorState, MoveDrag, NoteBox, PieceVerb, Placement, Rung, carry_piece, note_pick_piece, piece_verb,
    snap_level,
};
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::view_widgets::kit::OpenedFor;
use crate::words::Words;

/// On the one menu every placed piece names. A component and not a resource: `every_resource_is_classified`
/// asks what a door does to each resource, and this is one entity's identity, not editor state. It is the mark `piece_menu` of
/// `src/views/piece_menu.yaml`'s root.
#[derive(Component, Default)]
pub struct PieceMenu;

/// What one item does to the piece the menu is for: a one-shot verb the registry runs, or one of the two
/// tools, entered with this piece already chosen.
#[derive(Clone, Copy)]
enum Act {
    Verb(PieceVerb),
    /// The move tool, with this piece in hand: the next click on the map puts it down.
    Move,
    /// The note box, open on this piece with a Change anchor.
    Note,
}

/// The view the menu is drawn from: its items are the words `piece_menu.turn_left` to `piece_menu.remove`, in the order the file lists them (a gap is a
/// separator), and each runs the verb of the same name. The chord an item shows is the command's own, read when the item is built
/// (`view_widgets::kit::kit_menu_item`), so a rebind shows here with no second table. `Remove` has none: its key arms the removal *mode*, which is not
/// what this item does.
const VIEW: &str = "piece_menu";

/// Spawns the menu and watches for the right-click that opens it.
pub struct PieceMenuPlugin;

impl Plugin for PieceMenuPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::view_widgets::kit::ensure_opened_for(app);
        app.view_mark::<PieceMenu>("piece_menu")
            .add_view_verb("piece_menu_turn_left", turn_left)
            .add_view_verb("piece_menu_turn_right", turn_right)
            .add_view_verb("piece_menu_tip_x", tip_x)
            .add_view_verb("piece_menu_tip_z", tip_z)
            .add_view_verb("piece_menu_lift", lift)
            .add_view_verb("piece_menu_lower", lower)
            .add_view_verb("piece_menu_move", move_it)
            .add_view_verb("piece_menu_note", note_it)
            .add_view_verb("piece_menu_remove", remove);
        // **Mounted once the editor's views are read, in the editor and not at start-up**: leaving a door despawns everything it made
        // (`screen::close_the_door`), the menu with it, and the next door needs its own.
        app.add_systems(Update, mount_the_menu.after(crate::view_host::sync_views).run_if(in_state(Screen::Editor)));
    }
}

/// **The menu's mount**, so it is mounted once and the editor's exit takes it away with its menu.
#[derive(Component)]
struct PieceMenuMount;

/// **Mount the menu once, after the views are read**: gooey's `context_menu` in a mount that takes no room.
fn mount_the_menu(mut commands: Commands, menus: Query<(), With<PieceMenu>>, mounted: Query<(), With<PieceMenuMount>>) {
    if !menus.is_empty() || !mounted.is_empty() {
        return;
    }
    let _timed = crate::profile::door_span("piece_menu::mount_the_menu");
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, PieceMenuMount, DespawnOnExit(Screen::Editor), crate::view_widgets::project_page::menu_mount()));
}

/// **What a menu item needs to act on the piece the menu was opened for.**
#[derive(bevy::ecs::system::SystemParam)]
struct Item<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    opened: Query<'w, 's, &'static OpenedFor>,
    placements: Query<'w, 's, &'static Placement>,
    placed: Query<'w, 's, (Entity, &'static Placement)>,
    assets: Res<'w, AssetServer>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    rung: Res<'w, Rung>,
    move_drag: ResMut<'w, MoveDrag>,
    clone_drag: ResMut<'w, CloneDrag>,
    note_box: ResMut<'w, NoteBox>,
    project: Option<Res<'w, Project>>,
    open: Option<ResMut<'w, OpenMap>>,
    state: Option<ResMut<'w, EditorState>>,
    commands: Commands<'w, 's>,
    words: Res<'w, Words>,
}

impl Item<'_, '_> {
    /// What `act` does to the piece the menu was opened for, from the item at `node`.
    fn run(&mut self, node: Entity, act: Act) {
        let (Some(project), Some(open), Some(state)) = (self.project.as_deref(), self.open.as_deref_mut(), self.state.as_deref_mut()) else {
            return;
        };
        let Some(piece) = OpenedFor::of(node, &self.parents, &self.opened) else {
            return;
        };
        let Ok(Placement(id)) = self.placements.get(piece) else {
            return;
        };
        match act {
            Act::Verb(verb) => piece_verb(&mut self.commands, &self.assets, project, open, state, &self.placed, id, verb, snap_level(&self.keyboard, self.rung.0), &self.words),
            Act::Move => carry_piece(open, state, &mut self.move_drag, &mut self.clone_drag, id, &self.words),
            Act::Note => note_pick_piece(state, &mut self.note_box, id.clone(), false, &self.words),
        }
    }
}

fn turn_left(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::TurnLeft));
    Ok(())
}

fn turn_right(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::TurnRight));
    Ok(())
}

fn tip_x(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::TipX));
    Ok(())
}

fn tip_z(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::TipZ));
    Ok(())
}

fn lift(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::Lift));
    Ok(())
}

fn lower(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::Lower));
    Ok(())
}

fn move_it(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Move);
    Ok(())
}

fn note_it(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Note);
    Ok(())
}

fn remove(call: In<ViewCall>, mut item: Item) -> Result<(), String> {
    item.run(call.node, Act::Verb(PieceVerb::Remove));
    Ok(())
}

/// **Open `menu` on `target` at `at`**, the secondary `PointerClick` gooey's guide says a host sends when it
/// does its own picking (UX-45, #767: the pie's *More* slice).
///
/// The menu is named on the target first, because gooey opens the menu a clicked entity names. `at` is the
/// window's logical pixels, where the menu's corner goes; `window` is the primary window's entity.
pub(crate) fn open_menu_on(commands: &mut Commands, target: Entity, menu: Entity, window: Entity, at: Vec2) {
    let Some(render_target) = WindowRef::Primary.normalize(Some(window)) else {
        return;
    };
    commands.entity(target).insert(ContextMenu(menu));
    commands.trigger(PointerClick {
        entity: target,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::Window(render_target),
                position: at,
            },
        ),
        button: PointerButton::Secondary,
        hit: HitData::new(window, 0.0, None, None),
        duration: std::time::Duration::ZERO,
        count: 1,
    });
}
