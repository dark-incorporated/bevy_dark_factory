//! **The menu of a placed piece** (UI-36, #230): the pie's *More* slice (UX-45, #767) opens its verbs at the pointer.
//!
//! The menu is `bevy_gooey`'s own `context_menu`, spawned once and named on the pieces with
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
use bevy::ui_widgets::Activate;
use bevy::window::WindowRef;
use bevy_gooey::{ContextMenu, ContextTarget, context_menu, menu_item, separator};

use crate::commands;
use crate::editor::{
    CloneDrag, EditorState, MoveDrag, NoteBox, PieceVerb, Placement, Rung, carry_piece, note_pick_piece, piece_verb,
    snap_level,
};
use crate::keys::Action;
use crate::project::{OpenMap, Project};

/// On the one menu every placed piece names. A component and not a resource: `every_resource_is_classified`
/// asks what a door does to each resource, and this is one entity's identity, not editor state.
#[derive(Component)]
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

/// What is in the menu, top to bottom: the words, what it does, and the key it already has. A gap
/// is a separator. One table, so the menu and its test read the same list.
const ITEMS: [Option<(&str, Act, Option<Action>)>; 11] = [
    Some(("Turn left", Act::Verb(PieceVerb::TurnLeft), Some(Action::TurnPieceLeft))),
    Some(("Turn right", Act::Verb(PieceVerb::TurnRight), Some(Action::TurnPieceRight))),
    Some(("Tip about x", Act::Verb(PieceVerb::TipX), Some(Action::TipX))),
    Some(("Tip about z", Act::Verb(PieceVerb::TipZ), Some(Action::TipZ))),
    Some(("Lift", Act::Verb(PieceVerb::Lift), Some(Action::LiftUp))),
    Some(("Lower", Act::Verb(PieceVerb::Lower), Some(Action::LiftDown))),
    None,
    Some(("Move", Act::Move, Some(Action::MoveMode))),
    Some(("Note", Act::Note, None)),
    None,
    Some(("Remove", Act::Verb(PieceVerb::Remove), None)),
];

/// Spawns the menu and watches for the right-click that opens it.
pub struct PieceMenuPlugin;

impl Plugin for PieceMenuPlugin {
    fn build(&self, app: &mut App) {
        // **On entering the editor, not at startup**: leaving a door despawns everything it made
        // (`screen::close_the_door`), the menu with it, and the next door needs its own.
        app.add_systems(OnEnter(crate::screen::Screen::Editor), spawn_menu);
    }
}

fn spawn_menu(mut commands: Commands) {
    let _timed = crate::profile::door_span("piece_menu::spawn_menu");
    let menu = commands.spawn((context_menu(()), PieceMenu)).id();
    for entry in ITEMS {
        match entry {
            Some((label, act, action)) => {
                // The chord is the command's own, so a rebind shows here with no second table. `Remove`
                // has none: its key arms the removal *mode*, which is not what this item does.
                let item = match action {
                    Some(action) => menu_item(label).with_shortcut(commands::command(action).shortcut),
                    None => menu_item(label),
                };
                commands
                    .spawn((item, ChildOf(menu)))
                    .observe(move |activate: On<Activate>,
                                   parents: Query<&ChildOf>,
                                   targets: Query<&ContextTarget>,
                                   placements: Query<&Placement>,
                                   placed: Query<(Entity, &Placement)>,
                                   assets: Res<AssetServer>,
                                   keyboard: Res<ButtonInput<KeyCode>>,
                                   rung: Res<Rung>,
                                   mut move_drag: ResMut<MoveDrag>,
                                   mut clone_drag: ResMut<CloneDrag>,
                                   mut note_box: ResMut<NoteBox>,
                                   project: Option<Res<Project>>,
                                   open: Option<ResMut<OpenMap>>,
                                   state: Option<ResMut<EditorState>>,
                                   mut commands: Commands,
                                   words: Res<crate::words::Words>| {
                        let (Some(project), Some(mut open), Some(mut state)) = (project, open, state)
                        else {
                            return;
                        };
                        let Some(piece) = ContextTarget::of(activate.entity, &parents, &targets)
                        else {
                            return;
                        };
                        let Ok(Placement(id)) = placements.get(piece) else {
                            return;
                        };
                        match act {
                            Act::Verb(verb) => piece_verb(
                                &mut commands,
                                &assets,
                                &project,
                                &mut open,
                                &mut state,
                                &placed,
                                id,
                                verb,
                                snap_level(&keyboard, rung.0),
                                &words,
                            ),
                            Act::Move => carry_piece(&open, &mut state, &mut move_drag, &mut clone_drag, id, &words),
                            Act::Note => note_pick_piece(&mut state, &mut note_box, id.clone(), false, &words),
                        }
                    });
            }
            None => {
                commands.spawn((separator(), ChildOf(menu)));
            }
        }
    }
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
