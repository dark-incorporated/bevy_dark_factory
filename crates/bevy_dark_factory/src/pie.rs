//! **A pie at the cursor** (UX-45, #767): right-press on a piece, a note or a library piece, and at most
//! eight verbs open round the pointer, in places that never move.
//!
//! "Contextual menus have a small spatial offset and are therefore more efficient than toolbars and menu
//! bars." (Beaudouin-Lafon 2000, [10.1145/332040.332473](https://doi.org/10.1145/332040.332473));
//! "A user is not delayed by the display of the menu, and a mark obscures very little of the screen."
//! (Kurtenbach and Buxton 1994, [10.1145/191666.191759](https://doi.org/10.1145/191666.191759));
//! "Pie menus should generally be limited to 8 items." and "The same item should always appear at the same
//! position." (Blender's pie guideline). Where the design says what the pie is for, it is
//! `docs/design/shell-redesign.md`, UX-45.
//!
//! # The gesture
//!
//! 1. **The press.** A right-press over a placed piece (found the way the keys find "the piece under the
//!    cursor", `editor::under_cursor_target`), over a note's pill or over a palette row (a library piece;
//!    both are UI, so picking's `PointerPress` says so) begins a `PieGesture`. A press on empty ground, or
//!    on any other panel, begins nothing.
//! 2. **The pie draws after [`PIE_DELAY`]**, `bevy_gooey`'s own [`radial`] centred on where the button
//!    went down, in the first frame after the delay, over every pill, card and toast (`menu_overlay`). Before
//!    that nothing is drawn, so an expert's flick is invisible.
//! 3. **Choosing.** Releasing the button over a slice runs that slice's verb, whether the pie is drawn or
//!    not: a flick toward a slice chooses it. A release within [`PIE_DEAD_ZONE_PX`] of the press, and `Esc`,
//!    choose nothing. `Esc` is the pie's own while a pie gesture is open (the same `confirm::take` rule a menu
//!    follows), so it does not also put a tool away.
//!
//! # The places
//!
//! Clockwise from the top, **always** [`PieVerb::RING`]: move, turn, scale, note, copy, delete, frame, more.
//! The places never change with use, with the kind of thing pointed at or with state; a verb that does not
//! apply to what is pointed at is drawn disabled in its place ([`PieTarget::applies`]), and choosing it
//! does nothing. The pie holds no verb that hides or shows anything except *frame* (camera state) and
//! *more*, and every other verb is one operation and one `Cmd+Z`.
//!
//! # No second set of verbs
//!
//! The pie is a third front end for verbs that already have a key, a menu entry and an operation: *turn* is
//! `editor::piece_verb`'s turn right (`placement_set_yaw`), *delete* its remove, *move* and *note* are what the
//! piece menu's items call (`carry_piece`, `note_pick_piece`), *copy* arms the clone tool with the piece in
//! hand, *frame* is the `Home` key aimed at the piece, and *more* opens the menu the piece or the library row
//! already has. Nothing here adds an operation. *Scale* has a place and no verb: a placed piece has no scale
//! in this schema, so the slice is disabled for everything until one does.

use std::time::Duration;

use bevy::input::ButtonInput;
use bevy::picking::Pickable;
use bevy::picking::events::PointerPress;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::ui::{InteractionDisabled, Selected, UiScale};
use bevy::window::PrimaryWindow;
use bevy_gooey::{GooeySystems, RadialCount, RadialSlot, RadialValue, Role, apply_skin, radial, radial_pick, update_radials};
use blueprint_model::notes::Subject;

use crate::editor::{
    CloneDrag, EditorState, FrameTarget, MoveDrag, NoteBox, PaletteRow, PieceVerb, Placement, Rung, TargetLock, aspect_of,
    apply_frame, carry_piece, copy_piece, note_pick_piece, note_pick_subject, piece_verb, remove_note, resolve_frame,
    snap_level, ui_blocks_gesture, under_cursor_target,
};
use crate::keys::Phase;
use crate::note_card::{NoteCards, NotePillButton, anchor_point};
use crate::notes_view::NotesView;
use crate::palette_menu::PaletteMenu;
use crate::piece_menu::{PieceMenu, open_menu_on};
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::style::{Timing, TimingAppExt as _, timing_duration};
use crate::view::MainCamera;
use crate::words::{Word, Words, WordsAppExt as _};

/// **The status line's sentence when a frame lands** (`words/pie.yaml`).
const FRAMED: Word = Word("pie.framed(what, x, z)");

/// **How long the right button is held before the pie is drawn** (`pie.delay_ms` in `metrics.timing`, the issue's 250 ms).
/// Counted on the editor's own clock (`Time`), like the dwell card's, so a test gives it as frames.
pub const PIE_DELAY: Timing = Timing("pie.delay_ms");

/// **How far the pointer must travel from the press to point at a slice**, surface pixels. Inside it a
/// release chooses nothing (gooey's own dead circle is a quarter of the disc's radius; this is the same
/// idea in a number that does not depend on the text scale, so a flick and a drawn pie agree).
pub const PIE_DEAD_ZONE_PX: f32 = 40.0;

/// **How much ground *frame* shows round a note**, metres from its anchor to each edge of the box.
pub const NOTE_FRAME_HALF_M: f32 = 4.0;

/// One verb of the pie. The discriminant is the verb's place on the ring, from the top, clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieVerb {
    Move = 0,
    Turn = 1,
    Scale = 2,
    Note = 3,
    Copy = 4,
    Delete = 5,
    Frame = 6,
    More = 7,
}

impl PieVerb {
    /// **The eight places, in order**: the pie's one layout, for every target.
    pub const RING: [PieVerb; 8] = [
        PieVerb::Move,
        PieVerb::Turn,
        PieVerb::Scale,
        PieVerb::Note,
        PieVerb::Copy,
        PieVerb::Delete,
        PieVerb::Frame,
        PieVerb::More,
    ];

    /// The words drawn in the verb's place.
    pub const fn label(self) -> &'static str {
        match self {
            PieVerb::Move => "Move",
            PieVerb::Turn => "Turn",
            PieVerb::Scale => "Scale",
            PieVerb::Note => "Note",
            PieVerb::Copy => "Copy",
            PieVerb::Delete => "Delete",
            PieVerb::Frame => "Frame",
            PieVerb::More => "More",
        }
    }
}

/// **What a pie is about.** A placed piece, a note (by its pill) or a library piece (by its palette row).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PieTarget {
    /// A placed piece: the scene entity the menu is named on, and the placement's id.
    Piece { entity: Entity, id: String },
    /// A note, by id.
    Note { id: String },
    /// A library piece: the palette row, and the descriptor's id.
    Library { row: Entity, id: String },
}

impl PieTarget {
    /// **Does `verb` apply to this?** The one table of what is shown disabled: a verb that does not apply
    /// keeps its place and cannot be chosen.
    ///
    /// - A placed piece takes every verb but *scale* (a placement has no scale).
    /// - A note can be opened (*note*), taken off the map (*delete*, `note_remove`) and framed; it has no
    ///   piece to move, turn or copy, and no menu of its own.
    /// - A library piece can be noted (`Subject::LibraryPiece`), sent back out of the kit (*delete*, the
    ///   menu's *Remove from the kit*) and has its menu (*more*); it has no place on the map to frame, turn,
    ///   move or copy.
    pub fn applies(&self, verb: PieVerb) -> bool {
        match (self, verb) {
            (_, PieVerb::Scale) => false,
            (PieTarget::Piece { .. }, _) => true,
            (PieTarget::Note { .. }, PieVerb::Note | PieVerb::Delete | PieVerb::Frame) => true,
            (PieTarget::Library { .. }, PieVerb::Note | PieVerb::Delete | PieVerb::More) => true,
            _ => false,
        }
    }

    /// The name the middle of the pie reads while no slice is lit.
    fn name(&self) -> &str {
        match self {
            PieTarget::Piece { id, .. } | PieTarget::Note { id } | PieTarget::Library { id, .. } => id,
        }
    }
}

/// **The slice a pointer `offset` pixels from the press points at** (`y` down, as the window is), or `None`
/// inside the dead zone.
pub fn slice_toward(offset: Vec2) -> Option<PieVerb> {
    if offset.length() < PIE_DEAD_ZONE_PX {
        return None;
    }
    radial_pick(offset.x, -offset.y, PieVerb::RING.len()).and_then(|i| PieVerb::RING.get(i).copied())
}

/// **An open pie**, the node its disc hangs from: centred on `centre` (surface pixels), about `target`, with
/// the slice the pointer is over in `hot`. Found by a test, and by the capture, by this marker.
#[derive(Component, Clone, Debug)]
pub struct Pie {
    pub target: PieTarget,
    pub centre: Vec2,
    pub hot: Option<PieVerb>,
}

/// **A right-press being held**, from the press until the button comes up. A component on its own entity
/// and not a resource: it is one gesture's state and not editor state (`every_resource_is_classified`).
#[derive(Component)]
struct PieGesture {
    /// Where the button went down, surface pixels.
    origin: Vec2,
    target: PieTarget,
    /// The editor's clock at the press.
    pressed_at: Duration,
    /// The open pie, once the delay is paid.
    pie: Option<Entity>,
    /// `Esc` closed the pie: the release that follows chooses nothing.
    cancelled: bool,
    /// The context menu a palette row had before the press took it off, to give back when the button is up.
    /// gooey opens a menu on the secondary click's release, which would open it under the pie.
    menu: Option<(Entity, Entity)>,
}

/// **A slice was chosen**: the verb, what it is about and where the pie stood (surface pixels).
#[derive(Event, Clone, Debug)]
struct PieChosen {
    verb: PieVerb,
    target: PieTarget,
    origin: Vec2,
}

/// Installs the gesture, the pie's lighting and the observers that run a chosen verb.
pub struct PiePlugin;

impl Plugin for PiePlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.require_words(&[FRAMED]);
        app.require_timings(&[PIE_DELAY]);
        app.add_systems(
            Update,
            (begin_on_the_map.run_if(crate::editor::in_map_mode), follow_the_gesture)
                .chain()
                .after(GooeySystems::Navigate)
                .before(Phase::Act)
                .before(light_the_pie)
                .run_if(in_state(Screen::Editor)),
        )
        .add_systems(Update, light_the_pie.in_set(GooeySystems::Style).after(update_radials).before(apply_skin))
        .add_observer(begin_on_ui)
        .add_observer(on_a_piece_verb)
        .add_observer(on_frame)
        .add_observer(on_more)
        .add_observer(on_a_note_or_library_verb);
    }
}

/// **A right-press over a placed piece begins the gesture.** Not over a panel, and only when no gesture is
/// open already (the press of a pill or a row begins its own, through [`begin_on_ui`], and wins).
#[allow(clippy::too_many_arguments)]
fn begin_on_the_map(
    mouse: Res<ButtonInput<MouseButton>>,
    over_ui: Res<crate::view::OverUi>,
    pointer: Res<crate::view::Pointer>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<MainCamera>>>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut lock: Option<ResMut<TargetLock>>,
    placed: Query<(Entity, &Placement)>,
    gestures: Query<(), With<PieGesture>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    if !mouse.just_pressed(MouseButton::Right) || !gestures.is_empty() {
        return;
    }
    let (Some(project), Some(open), Some(lock), Some(origin)) = (project, open, lock.as_deref_mut(), pointer.0) else {
        return;
    };
    if ui_blocks_gesture(over_ui.0, false) {
        return;
    }
    let Some(index) = under_cursor_target(lock, *pointer, camera, &project, &open) else {
        return;
    };
    let Some(id) = open.map.placements.get(index).map(|p| p.id.as_str()) else {
        return;
    };
    let Some((entity, _)) = placed.iter().find(|(_, p)| p.0 == id) else {
        return;
    };
    commands.spawn((
        PieGesture {
            origin,
            target: PieTarget::Piece { entity, id: id.to_owned() },
            pressed_at: time.elapsed(),
            pie: None,
            cancelled: false,
            menu: None,
        },
        DespawnOnExit(Screen::Editor),
    ));
}

/// **A right-press on a note's pill or a palette row begins the gesture.** Picking sends the press to the
/// entity under the pointer and it bubbles, so this sees the pill's button or the row on the way up.
#[allow(clippy::too_many_arguments)]
fn begin_on_ui(
    press: On<PointerPress>,
    rows: Query<&PaletteRow>,
    pills: Query<&NotePillButton>,
    menus: Query<&bevy_gooey::ContextMenu>,
    gestures: Query<(), With<PieGesture>>,
    mode: Option<Res<crate::tiles::Mode>>,
    project: Option<Res<Project>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    if press.button != PointerButton::Secondary
        || !gestures.is_empty()
        || !mode.is_some_and(|m| *m == crate::tiles::Mode::Map)
    {
        return;
    }
    let surface_per_logical = window.map_or(1.0, |w| w.scale_factor().max(1.0));
    let origin = press.pointer.position * surface_per_logical;
    let (target, menu) = if let Ok(PaletteRow(index)) = rows.get(press.entity) {
        let Some(id) = project.and_then(|p| p.library.descriptors.get(*index).map(|d| d.id.clone())) else {
            return;
        };
        let menu = menus.get(press.entity).ok().map(|m| (press.entity, m.0));
        (PieTarget::Library { row: press.entity, id }, menu)
    } else if let Ok(pill) = pills.get(press.entity) {
        (PieTarget::Note { id: pill.id.clone() }, None)
    } else {
        return;
    };
    if let Some((row, _)) = menu {
        commands.entity(row).try_remove::<bevy_gooey::ContextMenu>();
    }
    commands.spawn((
        PieGesture { origin, target, pressed_at: time.elapsed(), pie: None, cancelled: false, menu },
        DespawnOnExit(Screen::Editor),
    ));
}

/// **Advance the open gesture one frame**: `Esc`, the delay, the lit slice, and the release.
#[allow(clippy::too_many_arguments)]
fn follow_the_gesture(
    mouse: Res<ButtonInput<MouseButton>>,
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
    pointer: Res<crate::view::Pointer>,
    ui_scale: Option<Res<UiScale>>,
    time: Res<Time>,
    mut gestures: Query<(Entity, &mut PieGesture)>,
    mut pies: Query<&mut Pie>,
    mut commands: Commands,
) {
    for (entity, mut gesture) in &mut gestures {
        // **The pie's own `Esc`**: closed first, and the key is not also the editor's back-out.
        if !gesture.cancelled && crate::confirm::take(&mut keyboard, KeyCode::Escape) {
            gesture.cancelled = true;
            if let Some(pie) = gesture.pie.take() {
                commands.entity(pie).try_despawn();
            }
        }
        let offset = pointer.0.map_or(Vec2::ZERO, |at| at - gesture.origin);
        if !mouse.pressed(MouseButton::Right) {
            let chosen = (!gesture.cancelled && mouse.just_released(MouseButton::Right))
                .then(|| slice_toward(offset))
                .flatten()
                .filter(|verb| gesture.target.applies(*verb));
            if let Some(pie) = gesture.pie.take() {
                commands.entity(pie).try_despawn();
            }
            if let Some((row, menu)) = gesture.menu.take() {
                commands.entity(row).try_insert(bevy_gooey::ContextMenu(menu));
            }
            if let Some(verb) = chosen {
                commands.trigger(PieChosen { verb, target: gesture.target.clone(), origin: gesture.origin });
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        if gesture.cancelled {
            continue;
        }
        let hot = slice_toward(offset).filter(|verb| gesture.target.applies(*verb));
        match gesture.pie {
            Some(pie) => {
                if let Ok(mut open) = pies.get_mut(pie) {
                    open.hot = hot;
                }
            }
            None if time.elapsed().saturating_sub(gesture.pressed_at) >= timing_duration(PIE_DELAY) => {
                // A `Val::Px` is the surface's pixel times the interface scale (`UiScale`, the editor's
                // text-size setting): the UI renders into an image at scale factor 1 (`view::sense_pointer`).
                let surface_per_px = ui_scale.as_ref().map_or(1.0, |s| s.0).max(f32::EPSILON);
                gesture.pie = Some(spawn_pie(&mut commands, &gesture, hot, surface_per_px));
            }
            None => {}
        }
    }
}

/// **Draw the pie**: a holder at the press, and gooey's radial pulled back by half its own size so the disc is
/// centred on it. Nothing here takes the pointer (`Pickable::IGNORE`): the gesture reads the pointer itself.
fn spawn_pie(commands: &mut Commands, gesture: &PieGesture, hot: Option<PieVerb>, surface_per_px: f32) -> Entity {
    let holder = commands
        .spawn((
            Pie { target: gesture.target.clone(), centre: gesture.origin, hot },
            crate::view_widgets::pie::holder_at(gesture.origin, surface_per_px),
            bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(0.0)), height: Some(bevy_gooey::Extent::Px(0.0)), ..default() },
            GlobalZIndex(crate::style::metrics().z.menu_overlay),
            DespawnOnExit(Screen::Editor),
            Name::new("pie"),
        ))
        .id();
    commands.spawn((
        radial(PieVerb::RING.map(PieVerb::label), 0),
        UiTransform { translation: Val2::percent(-50.0, -50.0), ..default() },
        Pickable::IGNORE,
        ChildOf(holder),
    ));
    holder
}

/// **The pie a radial hangs from**, if the radial is one of ours: the holder is its parent.
fn pie_entity_of(radial: Entity, radials: &Query<(), With<RadialCount>>, parents: &Query<&ChildOf>) -> Option<Entity> {
    radials.contains(radial).then(|| parents.get(radial).ok().map(ChildOf::parent)).flatten()
}

/// **Light the slice the pointer is over, and refuse the ones that do not apply.** Runs after gooey's own
/// `update_radials`, which lights whatever [`RadialValue`] says (item 0 on a fresh pie) and reads the lit
/// name into the middle: here nothing is lit until the pointer is out of the dead zone and over a slice that
/// applies, and the middle names what the pie is about.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn light_the_pie(
    pies: Query<&Pie>,
    parents: Query<&ChildOf>,
    radials: Query<(), With<RadialCount>>,
    mut values: Query<(Entity, &mut RadialValue), With<RadialCount>>,
    slots: Query<(Entity, &RadialSlot, &ChildOf, Has<Selected>, Has<InteractionDisabled>)>,
    mut centres: Query<(&Role, &ChildOf, &mut Text)>,
    mut commands: Commands,
) {
    for (slot_entity, slot, parent, lit, refused) in &slots {
        let Some(pie) = pie_entity_of(parent.parent(), &radials, &parents).and_then(|e| pies.get(e).ok()) else {
            continue;
        };
        let Some(verb) = PieVerb::RING.get(slot.index()).copied() else {
            continue;
        };
        let want_lit = pie.hot == Some(verb);
        let want_refused = !pie.target.applies(verb);
        match (want_lit, lit) {
            (true, false) => {
                commands.entity(slot_entity).try_insert(Selected);
            }
            (false, true) => {
                commands.entity(slot_entity).try_remove::<Selected>();
            }
            _ => {}
        }
        match (want_refused, refused) {
            (true, false) => {
                commands.entity(slot_entity).try_insert(InteractionDisabled);
            }
            (false, true) => {
                commands.entity(slot_entity).try_remove::<InteractionDisabled>();
            }
            _ => {}
        }
    }
    for (role, parent, mut text) in &mut centres {
        if *role != Role::RadialCentre {
            continue;
        }
        let Some(pie) = pie_entity_of(parent.parent(), &radials, &parents).and_then(|e| pies.get(e).ok()) else {
            continue;
        };
        let words: &str = match pie.hot {
            Some(verb) => verb.label(),
            None => pie.target.name(),
        };
        if text.0 != words {
            text.0 = words.to_owned();
        }
    }
    // Keeps gooey's own state on the lit slice, so a reader of `RadialValue` and the screen agree.
    for (radial, mut value) in &mut values {
        if let Some(verb) = pie_entity_of(radial, &radials, &parents).and_then(|e| pies.get(e).ok()).and_then(|pie| pie.hot) {
            value.set_if_neq(RadialValue(verb as usize));
        }
    }
}

/// **Turn, move, note, copy and delete a placed piece**: the verbs of `editor::piece_verb` and the piece
/// menu's items, run for the piece the pie was opened on.
#[allow(clippy::too_many_arguments)]
fn on_a_piece_verb(
    chosen: On<PieChosen>,
    assets: Res<AssetServer>,
    keyboard: Res<ButtonInput<KeyCode>>,
    rung: Res<Rung>,
    mut move_drag: ResMut<MoveDrag>,
    mut clone_drag: ResMut<CloneDrag>,
    mut note_box: ResMut<NoteBox>,
    placed: Query<(Entity, &Placement)>,
    project: Option<Res<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
    mut commands: Commands,
    words: Res<crate::words::Words>,
) {
    let PieTarget::Piece { id, .. } = &chosen.target else {
        return;
    };
    let (Some(project), Some(mut open), Some(mut state)) = (project, open, state) else {
        return;
    };
    let level = snap_level(&keyboard, rung.0);
    match chosen.verb {
        PieVerb::Move => carry_piece(&open, &mut state, &mut move_drag, &mut clone_drag, id, &words),
        PieVerb::Turn => {
            piece_verb(&mut commands, &assets, &project, &mut open, &mut state, &placed, id, PieceVerb::TurnRight, level, &words)
        }
        PieVerb::Note => note_pick_piece(&mut state, &mut note_box, id.clone(), false, &words),
        PieVerb::Copy => copy_piece(&project, &open, &mut state, &mut move_drag, &mut clone_drag, id, &words),
        PieVerb::Delete => {
            piece_verb(&mut commands, &assets, &project, &mut open, &mut state, &placed, id, PieceVerb::Remove, level, &words)
        }
        PieVerb::Scale | PieVerb::Frame | PieVerb::More => {}
    }
}

/// **Frame**: the Map camera on the piece, or on the ground a note stands on. Camera state: no operation,
/// no log line, nothing to undo (the `Home` key's own rule).
#[allow(clippy::too_many_arguments)]
fn on_frame(
    chosen: On<PieChosen>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    view: Option<Res<NotesView>>,
    rig: Option<ResMut<crate::view::Rig>>,
    cameras: Query<&Camera, With<MainCamera>>,
    state: Option<ResMut<EditorState>>,
    cover: Option<Res<crate::dock_float::RoomCover>>,
    words: Res<Words>,
) {
    if chosen.verb != PieVerb::Frame {
        return;
    }
    let (Some(project), Some(open), Some(mut rig), Some(mut state)) = (project, open, rig, state) else {
        return;
    };
    let target = match &chosen.target {
        PieTarget::Piece { id, .. } => FrameTarget::Placements(vec![id.clone()]),
        PieTarget::Note { id } => {
            let at = view.as_deref().and_then(|v| v.notes().get(id)).and_then(|note| anchor_point(note, &open.map));
            let Some((x, z)) = at else {
                state.status.problem(format!("note {id} stands nowhere on this map, so there is nothing to frame"));
                return;
            };
            FrameTarget::Rect([x - NOTE_FRAME_HALF_M, z - NOTE_FRAME_HALF_M, x + NOTE_FRAME_HALF_M, z + NOTE_FRAME_HALF_M])
        }
        PieTarget::Library { .. } => return,
    };
    let frame = match resolve_frame(&target, &project, &open, None) {
        Ok(frame) => frame,
        Err(why) => {
            state.status.problem(why);
            return;
        }
    };
    let Some(aspect) = cameras.single().ok().and_then(aspect_of) else {
        state.status.problem("the Map camera has no viewport yet, so there is nothing to frame against".to_owned());
        return;
    };
    // **The part of the room the Floating docks leave** (UX-43, #765), as every other framing request fits to it.
    apply_frame(&mut rig, &frame, aspect, &open, crate::view::FRAME_MARGIN, cover.as_deref().copied().unwrap_or_default());
    let (x, z) = (format!("{:.0}", frame.size.x), format!("{:.0}", frame.size.z));
    state.status.note(words.format(FRAMED, &[("what", &frame.what), ("x", &x), ("z", &z)]));
}

/// **More**: the piece's (or the library row's) own context menu, opened where the pie stood.
fn on_more(
    chosen: On<PieChosen>,
    piece_menu: Query<Entity, With<PieceMenu>>,
    palette_menu: Query<Entity, With<PaletteMenu>>,
    alive: Query<Entity>,
    window: Option<Single<(Entity, &Window), With<PrimaryWindow>>>,
    mut commands: Commands,
) {
    if chosen.verb != PieVerb::More {
        return;
    }
    let (target, menu) = match &chosen.target {
        PieTarget::Piece { entity, .. } => (*entity, piece_menu.single()),
        PieTarget::Library { row, .. } => (*row, palette_menu.single()),
        PieTarget::Note { .. } => return,
    };
    let (Ok(menu), Some(window)) = (menu, window) else {
        return;
    };
    let (window_entity, window) = *window;
    if !alive.contains(target) {
        return;
    }
    open_menu_on(&mut commands, target, menu, window_entity, chosen.origin / window.scale_factor().max(1.0));
}

/// **A note's *note* and *delete*, and a library piece's *note* and *delete*.**
#[allow(clippy::too_many_arguments)]
fn on_a_note_or_library_verb(
    chosen: On<PieChosen>,
    project: Option<ResMut<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
    view: Option<Res<NotesView>>,
    cards: Option<ResMut<NoteCards>>,
    mut note_box: ResMut<NoteBox>,
    import: Option<ResMut<crate::tiles::ImportState>>,
    suggestions: Option<ResMut<crate::labels::Suggestions>>,
    generation: Option<ResMut<crate::labels::LabelGeneration>>,
    words: Res<crate::words::Words>,
) {
    let Some(mut state) = state else {
        return;
    };
    match (&chosen.target, chosen.verb) {
        // The note's card, as its pill's press opens it.
        (PieTarget::Note { id }, PieVerb::Note) => {
            if let (Some(view), Some(mut cards)) = (view, cards) {
                cards.toggle(id, view.notes());
            }
        }
        (PieTarget::Note { id }, PieVerb::Delete) => {
            let Some(mut open) = open else {
                return;
            };
            remove_note(project.map(|p| p.into_inner()), &mut open, &mut state, id);
        }
        (PieTarget::Library { id, .. }, PieVerb::Note) => {
            note_pick_subject(&mut state, &mut note_box, Subject::LibraryPiece(id.clone()), false, &words);
        }
        (PieTarget::Library { id, .. }, PieVerb::Delete) => {
            let (Some(mut project), Some(mut import), Some(mut suggestions), Some(mut generation)) =
                (project, import, suggestions, generation)
            else {
                return;
            };
            crate::palette_menu::send_back_out_of_library(
                &mut project,
                &mut import,
                &mut state,
                &mut suggestions,
                &mut generation,
                &words,
                id,
            );
        }
        _ => {}
    }
}
