//! **The right dock follows the selection** (UX-44, #766).
//!
//! In Compact the right dock rests on its rail. *"Once all objects are deselected, the right sidebar minimizes again."*
//! (Figma UI3.) A person's selection floats it open over the room in the frame after the selection; an empty selection sends it
//! back to its rail, unless the person pinned it; a dock the person folded stays folded; a selection the Night Shift makes moves
//! nothing; and with `Inspector follows the selection` off nothing moves.
//!
//! What each test reads is what a person sees: the dock's laid-out rect and the rail, as the float tests of UX-43 read them.

use std::time::Duration;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use serde_json::{Value, json};

use bevy_dark_factory::chrome::{Frame, Side, ViewportSlot};
use bevy_dark_factory::dock_float::{FloatingDocks, FoldButton, Over, PinButton};
use bevy_dark_factory::editor::{TargetLock, lock_on_placement};
use bevy_dark_factory::harness::{self, Device};
use bevy_dark_factory::settings::{EditorSettings, UserSettingsFile};
use bevy_dark_factory::shell_rails::{DockRail, RailButton};
use bevy_dark_factory::shell_view::{DockState, OpeningView, ShellView};
use bevy_dark_factory::tiles::Mode;

use crate::fixtures;

/// One frame of the test clock, seconds.
const FRAME_S: f32 = 1.0 / 60.0;
/// Frames the editor needs to settle after it opens.
const SETTLE_FRAMES: usize = 12;
/// Frames after a press that the layout has had to answer it.
const PRESS_FRAMES: usize = 3;
/// Frames long enough for an agent's mark to have expired (`Hands` holds one for the frame and the next).
const HANDS_EXPIRE_FRAMES: usize = 4;
/// The window the acceptance reads, physical texels.
const WINDOW: (u32, u32) = (1280, 720);
/// A layout's rounding, logical px.
const SLACK_PX: f32 = 2.0;
/// The most frames a settings file's change may take to reach the running settings.
const FILE_FOLLOW_FRAMES: usize = 240;
/// How many pixels of the right edge a picture must have changed for the dock to be drawn there, as a share of the strip.
const DRAWN_SHARE: f32 = 0.2;
/// The two pieces the fixture places.
const FIRST: (f32, f32) = (2.5, 2.5);
const SECOND: (f32, f32) = (5.5, 5.5);

fn rig(tag: &str, mode: Mode, device: Device) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag)
        .sized_descriptor("fence", "alpha", 2.064, 0.12)
        .place("fence", FIRST)
        .place("fence", SECOND)
        .side(32.0)
        .build("m");
    let mut app = harness::build_stepped_at(&root, "m", None, mode, device).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(OpeningView::shipped());
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or_else(|| panic!("a parent"))).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&user, "version: 1\n").unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(user));
    if device == Device::None {
        app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
        app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    }
    app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(WINDOW.0, WINDOW.1), ..default() }, PrimaryWindow));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME_S)));
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    frames(&mut app, SETTLE_FRAMES);
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// A node's laid-out rect in logical px.
fn rect_of(app: &App, entity: Entity) -> Rect {
    let (Some(node), Some(at)) = (app.world().get::<ComputedNode>(entity), app.world().get::<UiGlobalTransform>(entity)) else { return Rect::default() };
    let scale = node.inverse_scale_factor();
    let corner = at.translation * scale - node.size() * scale / 2.0;
    Rect::from_corners(corner, corner + node.size() * scale)
}

fn shown(app: &App, entity: Entity) -> bool {
    app.world().get::<Node>(entity).is_some_and(|n| n.display != Display::None) && {
        let rect = rect_of(app, entity);
        rect.width() > 0.5 && rect.height() > 0.5
    }
}

fn right_dock(app: &App) -> Entity {
    app.world().resource::<Frame>().right
}

fn view(app: &App) -> ShellView {
    *app.world().resource::<ShellView>()
}

fn state(app: &App) -> DockState {
    view(app).dock_state(Side::Right)
}

fn room(app: &mut App) -> Rect {
    let world = app.world_mut();
    let entity = world.query_filtered::<Entity, With<ViewportSlot>>().single(world).unwrap_or_else(|_| panic!("one viewport slot"));
    rect_of(app, entity)
}

fn the_rail_is_shown(app: &mut App) -> bool {
    let world = app.world_mut();
    let rail = world.query::<(Entity, &DockRail)>().iter(world).find(|(_, r)| r.0 == Side::Right).map(|(e, _)| e).unwrap_or_else(|| panic!("a right rail"));
    shown(app, rail)
}

fn press(app: &mut App, entity: Entity) {
    app.world_mut().commands().trigger(bevy_gooey::Activate { entity });
    frames(app, PRESS_FRAMES);
}

fn pin_button(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &PinButton)>().iter(world).find(|(_, p)| p.0 == Side::Right).map(|(e, _)| e).unwrap_or_else(|| panic!("the right dock carries a pin"))
}

fn fold_button(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &FoldButton)>().iter(world).find(|(_, p)| p.0 == Side::Right).map(|(e, _)| e).unwrap_or_else(|| panic!("the right dock carries a fold button"))
}

fn rail_button(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &RailButton)>().iter(world).find(|(_, p)| p.0 == Side::Right).map(|(e, _)| e).unwrap_or_else(|| panic!("the right rail has a button"))
}

fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world().resource::<bevy_dark_factory::project::OpenMap>().map.placements.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("no placement at {at:?}")).id.clone()
}

/// **The person's setting, through their file**, which is where the editor reads it from every frame: written, and waited for.
fn set_follows(app: &mut App, on: bool) {
    let file = app.world().resource::<UserSettingsFile>().0.clone();
    bevy_dark_factory::setting_catalogue::write_key(&file, "inspector_follows", Some(bevy_dark_factory::setting_catalogue::Value::On(on))).unwrap_or_else(|e| panic!("{e}"));
    let mut waited = 0;
    while app.world().resource::<EditorSettings>().inspector_follows != on && waited < FILE_FOLLOW_FRAMES {
        frames(app, 1);
        waited += 1;
    }
    assert_eq!(app.world().resource::<EditorSettings>().inspector_follows, on, "the editor followed the file's `inspector_follows`");
}

/// **A key goes down and up**: input in the frame, which is what makes a selection a gesture. A modifier does nothing by itself.
fn a_key(app: &mut App) {
    let window = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).unwrap_or_else(|_| panic!("one primary window"))
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput { key_code: KeyCode::ShiftLeft, logical_key: Key::Shift, state, text: None, repeat: false, window });
    }
}

/// **A person's selection**: the click's own effect, the lock on a piece, and one frame for the shell to answer it.
fn select(app: &mut App, at: (f32, f32)) {
    a_key(app);
    let id = id_at(app, at);
    assert!(lock_on_placement(app.world_mut(), &id), "the piece `{id}` is on the map");
    frames(app, 1);
}

/// **A person's deselect** (Esc): the lock is let go, and one frame later the selection is empty.
fn deselect(app: &mut App) {
    a_key(app);
    *app.world_mut().resource_mut::<TargetLock>() = TargetLock::default();
    frames(app, 1);
}

/// The dock is open over the room: laid out, over it, and the shell says it floats.
fn assert_floats_open(app: &mut App, when: &str) {
    assert_eq!(state(app), DockState::Floating, "{when}: the view says the right dock floats");
    assert_eq!(app.world().resource::<FloatingDocks>().right, Over::Floating, "{when}: the shell says what floats");
    let dock = rect_of(app, right_dock(app));
    assert!(shown(app, right_dock(app)) && dock.width() > SLACK_PX, "{when}: the dock is drawn: {dock:?}");
    let room = room(app);
    assert!(dock.min.x >= room.min.x && dock.max.x <= room.max.x + SLACK_PX, "{when}: and over the room: {dock:?} over {room:?}");
    assert!(the_rail_is_shown(app), "{when}: the rail stands beside it, the sign of where it goes back to");
}

/// The dock is on its rail: folded, not drawn, and the rail stands where it was.
fn assert_on_its_rail(app: &mut App, when: &str) {
    assert_eq!(state(app), DockState::Folded, "{when}: the view says the right dock is folded");
    assert!(!shown(app, right_dock(app)), "{when}: the dock is not drawn");
    assert!(the_rail_is_shown(app), "{when}: its rail is");
}

/// **Acceptance: with nothing selected the right dock is on its rail; selecting a piece floats it open in the first frame, the
/// room does not move, and deselecting returns it to the rail.**
#[test]
fn a_selection_floats_the_dock_open_in_the_first_frame_and_none_returns_it_to_the_rail() {
    let mut app = rig("follow_basic", Mode::Map, Device::None);
    assert_on_its_rail(&mut app, "nothing selected, at opening");
    let resting_room = room(&mut app);

    select(&mut app, FIRST);
    assert_floats_open(&mut app, "the frame after the selection");
    let open_room = room(&mut app);
    assert!(
        (open_room.width() - resting_room.width()).abs() <= SLACK_PX && (open_room.min.x - resting_room.min.x).abs() <= SLACK_PX,
        "the room keeps its place when the inspector opens over it: {resting_room:?} to {open_room:?}"
    );

    // Another piece is no new opening and no flicker: the dock stays as it is.
    select(&mut app, SECOND);
    frames(&mut app, PRESS_FRAMES);
    assert_floats_open(&mut app, "a second piece selected");

    deselect(&mut app);
    assert_on_its_rail(&mut app, "the frame after nothing is selected");
    let back = room(&mut app);
    assert!((back.width() - resting_room.width()).abs() <= SLACK_PX, "the room is as it was: {resting_room:?} to {back:?}");

    // And it comes again for the next selection.
    select(&mut app, FIRST);
    assert_floats_open(&mut app, "the next selection");
}

/// **Acceptance: a pinned dock stays open on deselect; a dock the person folded stays folded on select.**
#[test]
fn a_pinned_dock_stays_open_and_a_folded_one_stays_folded() {
    let mut app = rig("follow_person", Mode::Map, Device::None);
    select(&mut app, FIRST);
    assert_floats_open(&mut app, "selected");
    let pin = pin_button(&mut app);
    assert!(shown(&app, pin), "a floating dock offers its pin");
    press(&mut app, pin);
    assert_eq!(state(&app), DockState::Docked, "Pin docks it");

    deselect(&mut app);
    frames(&mut app, PRESS_FRAMES);
    assert_eq!(state(&app), DockState::Docked, "a pinned dock stays open when nothing is selected");
    assert!(shown(&app, right_dock(&app)), "and is drawn");

    // The person folds it with its own button: a fold is theirs, and a selection does not undo it.
    let fold = fold_button(&mut app);
    press(&mut app, fold);
    assert_eq!(state(&app), DockState::Folded, "the fold button folds it");
    select(&mut app, FIRST);
    frames(&mut app, PRESS_FRAMES);
    assert_on_its_rail(&mut app, "a dock the person folded, with a piece selected");
    deselect(&mut app);
    select(&mut app, SECOND);
    frames(&mut app, PRESS_FRAMES);
    assert_on_its_rail(&mut app, "and again, on the next selection");

    // Opening it themselves from its rail is theirs too: it stays open, selected or not, and is the person's to fold.
    let button = rail_button(&mut app);
    press(&mut app, button);
    assert!(state(&app) != DockState::Folded, "a press on the rail opens the dock");
    deselect(&mut app);
    frames(&mut app, PRESS_FRAMES);
    assert!(state(&app) != DockState::Folded, "a dock the person opened from its rail stays open when nothing is selected: {:?}", view(&app));
    assert!(shown(&app, right_dock(&app)), "and is drawn");
}

/// **Acceptance: a selection made by an agent does not open it, and one it clears does not close it.**
///
/// The agent's `piece_select` operation (the one that selects, which only the Meshes shelf answers) and the pointer an agent
/// forwards (`Hands`, which marks the frame a press went down in and the next) are the two ways an agent selects; a person's
/// selection, made after the mark has expired, moves the dock as it did.
#[test]
fn a_selection_an_agent_makes_does_not_open_it() {
    // The operation: on the Kit door, on the Meshes shelf, where `piece_select` is answered.
    let mut kit = rig("follow_agent_op", Mode::Meshes, Device::None);
    assert_eq!(state(&kit), DockState::Folded, "Compact opens on its rail");
    // A key is down in the same frame, so it is the agent's hands that are told apart and not the want of a gesture.
    a_key(&mut kit);
    let answer = call(&mut kit, "blueprint/operation_apply", json!({"operation": "piece_select", "parameters": {"id": "fence"}, "dry_run": false}));
    assert_ne!(answer["outcome"], "refused", "the agent's selection landed: {answer}");
    assert_eq!(
        kit.world().resource::<bevy_dark_factory::tiles::ImportState>().selected_library_id.as_deref(),
        Some("fence"),
        "the shelf holds the agent's selection"
    );
    frames(&mut kit, PRESS_FRAMES);
    assert_eq!(state(&kit), DockState::Folded, "an agent's operation selected a library piece and the dock did not open: {:?}", view(&kit));
    assert_eq!(*kit.world().resource::<FloatingDocks>(), FloatingDocks::default(), "nothing floats");

    // The pointer: an agent's press moves the lock; nothing opens, and nothing closes when the agent lets go.
    let mut map = rig("follow_agent_pointer", Mode::Map, Device::None);
    a_key(&mut map);
    map.world_mut().resource_mut::<bevy_dark_factory::hands::Hands>().say_an_agent();
    select(&mut map, FIRST);
    frames(&mut map, PRESS_FRAMES);
    assert_on_its_rail(&mut map, "an agent selected a piece");

    frames(&mut map, HANDS_EXPIRE_FRAMES);
    select(&mut map, SECOND);
    assert_floats_open(&mut map, "then the person selected one");
    frames(&mut map, HANDS_EXPIRE_FRAMES);
    map.world_mut().resource_mut::<bevy_dark_factory::hands::Hands>().say_an_agent();
    deselect(&mut map);
    frames(&mut map, PRESS_FRAMES);
    assert_floats_open(&mut map, "an agent cleared the selection and the shell did not move for it");
}

/// **A selection nobody made by hand does not open it**: the Kit door selects its first library piece when it opens, an undo
/// restores a selection, and none of those is a gesture. The next selection a person makes does.
#[test]
fn a_selection_no_hand_made_does_not_open_it() {
    let mut app = rig("follow_no_hand", Mode::Map, Device::None);
    let id = id_at(&app, FIRST);
    assert!(lock_on_placement(app.world_mut(), &id), "the piece is on the map");
    frames(&mut app, PRESS_FRAMES);
    assert_on_its_rail(&mut app, "a selection with no key or button down in the frame");
    select(&mut app, SECOND);
    assert_floats_open(&mut app, "the next selection, which a person made");
}

/// **Acceptance: with the setting off nothing moves.**
#[test]
fn with_the_setting_off_nothing_moves() {
    let mut app = rig("follow_off", Mode::Map, Device::None);
    assert!(app.world().resource::<EditorSettings>().inspector_follows, "it is on by default");
    set_follows(&mut app, false);
    select(&mut app, FIRST);
    frames(&mut app, PRESS_FRAMES);
    assert_on_its_rail(&mut app, "the setting off, a piece selected");
    deselect(&mut app);

    // Open while it is on, then turn it off: the dock keeps the state the person left, and nothing sends it home.
    set_follows(&mut app, true);
    select(&mut app, FIRST);
    assert_floats_open(&mut app, "the setting back on");
    set_follows(&mut app, false);
    deselect(&mut app);
    frames(&mut app, PRESS_FRAMES);
    assert_floats_open(&mut app, "the setting off, nothing selected");
}

/// **The setting is the person's, in their file**: the catalogue names it, and a value written there reaches the editor.
#[test]
fn the_setting_is_kept_in_the_persons_file() {
    let row = bevy_dark_factory::setting_catalogue::CATALOGUE.iter().find(|s| s.key == "inspector_follows").unwrap_or_else(|| panic!("Settings lists it"));
    assert_eq!(row.label, "Inspector follows the selection");
    let mut app = rig("follow_file", Mode::Map, Device::None);
    set_follows(&mut app, false);
    select(&mut app, FIRST);
    frames(&mut app, PRESS_FRAMES);
    assert_on_its_rail(&mut app, "the file says the inspector does not follow");
}

/// **The drawn row**: the running editor on Map at 1280 x 720 with nothing selected and with a piece selected, written to
/// `/tmp/fleet/uxfollow-map-<state>-1280x720.png` for a person to open, and compared: the right edge is the room's art in the
/// first and the floating dock in the second. Skipped, and said so, on a host
/// with no GPU.
#[test]
fn the_drawn_row() {
    if !harness::real_device_available() {
        eprintln!("the_drawn_row: no real device on this host; the pictures were not drawn");
        return;
    }
    let mut app = rig("follow_draw", Mode::Map, Device::Real);
    frames(&mut app, SETTLE_FRAMES);
    let mut pictures = Vec::new();
    for what in ["nothing-selected", "piece-selected"] {
        if what == "piece-selected" {
            select(&mut app, FIRST);
            assert_floats_open(&mut app, "the picture with a piece selected");
        }
        frames(&mut app, SETTLE_FRAMES);
        let image = harness::capture(&mut app).unwrap_or_else(|e| panic!("{e}"));
        let picture = image.try_into_dynamic().unwrap_or_else(|e| panic!("{e}")).to_rgba8();
        let path = format!("/tmp/fleet/uxfollow-map-{what}-{}x{}.png", WINDOW.0, WINDOW.1);
        picture.save(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        pictures.push(picture);
    }
    let (empty, open) = (&pictures[0], &pictures[1]);
    assert_eq!(empty.dimensions(), open.dimensions(), "both pictures are one size");
    let (width, height) = empty.dimensions();
    let dock = rect_of(&app, right_dock(&app));
    let scale = width as f32 / WINDOW.0 as f32 * app.world().resource::<bevy::ui::UiScale>().0;
    let from = ((dock.min.x * scale) as u32).clamp(0, width.saturating_sub(1));
    let (mut changed, mut total) = (0u32, 0u32);
    for y in 0..height {
        for x in from..width {
            total += 1;
            if empty.get_pixel(x, y) != open.get_pixel(x, y) {
                changed += 1;
            }
        }
    }
    assert!(changed as f32 >= DRAWN_SHARE * total as f32, "the dock is visibly drawn over the right edge: {changed} of {total} pixels from x={from} differ");
}
