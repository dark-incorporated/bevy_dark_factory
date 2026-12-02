//! **The editor opens Compact** (UX-42, #764).
//!
//! The shipped default was the layout of a person who has everything open: a menu bar, a chrome bar, a toolbar, a
//! status band, a left dock, a right dock, and the art in what was left of the window. Compact is the same editor
//! with the four bands folded (the lighter scope of #747) and both docks on **rails**, so the room is most of the
//! window, and Classic, today's layout, is one chord away (`shell.classic`).
//!
//! What each test reads is what a person sees: the laid-out rects of the frame's own nodes, and `rects.art_share`, the
//! number an agent reads. A rail is "there" when the node is laid out wider than nothing, and "out of the layout"
//! when its `display` is `None`.

use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use serde_json::{Value, json};

use bevy_dark_factory::app_verbs::{self, AppVerb};
use bevy_dark_factory::chrome::{Frame, PanelWidth, ShellSplit, Side, ViewportSlot};
use bevy_dark_factory::harness::{self, Device};
use bevy_dark_factory::recent::RecentProjects;
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::shell_rails::{DockRail, RAIL_W_PX, RightPeeking};
use bevy_dark_factory::shell_view::{OpeningView, ShellView};
use bevy_dark_factory::tiles::Mode;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{MotionSettings, SplitPeek, Toast};

use crate::fixtures;

/// One frame of the test clock, seconds.
const FRAME_S: f32 = 1.0 / 60.0;
/// Frames that settle any glide or peek of this file on the clock above.
const SETTLE_FRAMES: usize = 90;
/// What the brief asks of the room: its share of the window, at 1280 x 720 on Map.
const ART_SHARE_FLOOR: f32 = 0.85;
/// What the brief allows a rail: window px.
const RAIL_CEILING_PX: f32 = 48.0;
/// The window the acceptance reads, physical texels.
const WINDOW: (u32, u32) = (1280, 720);
/// The four windows the editor's floors are checked at.
const SWEEP: [(u32, u32); 4] = [(1024, 640), (1280, 720), (1600, 1000), (2560, 1600)];
/// A layout's rounding, logical px.
const SLACK_PX: f32 = 1.0;
/// A node narrower than this is not laid out, logical px.
const SHUT_PX: f32 = 0.5;

/// **A stepped editor opened as the binary opens one**: the shipped opening view, no layout of the person's, motion off so
/// every result is read in the frame it is made. `saved` puts a layout for the workspace in a person's settings file.
struct Rig {
    app: App,
}

fn rig(tag: &str, size: (u32, u32), mode: Mode, saved: bool, device: Device, motion: bool) -> Rig {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = harness::build_stepped_at(&root, "m", None, mode, device).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(OpeningView::shipped());
    if saved {
        let user = root.join(format!("user_config_{tag}/settings.yaml"));
        std::fs::create_dir_all(user.parent().unwrap_or_else(|| panic!("a parent"))).unwrap_or_else(|e| panic!("{e}"));
        let workspace = Workspace::showing(mode);
        bevy_dark_factory::setting_catalogue::edit_layer(&user, |layer| {
            layer.workspace_layout.insert(workspace.id().to_owned(), bevy_dark_factory::ui::shell_layout(workspace));
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(UserSettingsFile(user));
    }
    // A real device is finished at build and takes no more plugins; its tests read pixels, not `blueprint/state`.
    if device == Device::None {
        app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
        app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    }
    app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(size.0, size.1), ..default() }, PrimaryWindow));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME_S)));
    harness::resize_surface(&mut app, size.0, size.1).unwrap_or_else(|e| panic!("{e}"));
    frames(&mut app, 8);
    if motion {
        app.insert_resource(MotionSettings::default());
    }
    frames(&mut app, if motion { SETTLE_FRAMES } else { 12 });
    Rig { app }
}

/// **The editor as it opened before this change**: a stepped one, Classic. `windowed` gives it the window a person has, which is
/// what makes the shell size its left pane to its panel (`chrome::size_the_shell_split` does nothing without one), so the
/// layout read is the one on a screen and not the one a bare stepped editor falls back to.
fn classic(tag: &str, size: (u32, u32), mode: Mode, windowed: bool) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = harness::build_headless_at(&root, "m", None, mode).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    if windowed {
        app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(size.0, size.1), ..default() }, PrimaryWindow));
    }
    harness::resize_surface(&mut app, size.0, size.1).unwrap_or_else(|e| panic!("{e}"));
    frames(&mut app, 12);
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

/// `blueprint/state`'s `rects`, as an agent reads them.
fn state_rects(app: &mut App) -> Value {
    call(app, "blueprint/state", json!({}))["rects"].clone()
}

fn art_share(app: &mut App) -> f32 {
    state_rects(app)["art_share"].as_f64().unwrap_or_else(|| panic!("the state names an art_share")) as f32
}

/// A node's laid-out box in logical px: its top-left corner and its size.
fn box_of(app: &App, entity: Entity) -> (Vec2, Vec2) {
    let Some(node) = app.world().get::<ComputedNode>(entity) else { return (Vec2::ZERO, Vec2::ZERO) };
    let Some(at) = app.world().get::<UiGlobalTransform>(entity) else { return (Vec2::ZERO, Vec2::ZERO) };
    let scale = node.inverse_scale_factor();
    (at.translation * scale - node.size() * scale / 2.0, node.size() * scale)
}

/// Is this node in the layout and laid out wider and taller than nothing?
fn shown(app: &App, entity: Entity) -> bool {
    let in_layout = app.world().get::<Node>(entity).is_some_and(|n| n.display != Display::None);
    in_layout && box_of(app, entity).1.x > SHUT_PX && box_of(app, entity).1.y > SHUT_PX
}

fn frame_node(app: &App, pick: impl Fn(&Frame) -> Entity) -> Entity {
    pick(app.world().resource::<Frame>())
}

fn the_one<T: Component>(app: &mut App, what: &str) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<T>>().iter(world).next().unwrap_or_else(|| panic!("the frame draws one {what}"))
}

fn rail(app: &mut App, side: Side) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &DockRail)>().iter(world).find(|(_, r)| r.0 == side).map(|(e, _)| e).unwrap_or_else(|| panic!("the frame keeps a {side:?} rail"))
}

/// The four bands: the menu bar, the chrome bar, the toolbar and the status band, by what they are.
fn bands(app: &mut App) -> [(&'static str, Entity); 4] {
    [
        ("menu bar", the_one::<bevy_dark_factory::menu_bar::EditorMenuBar>(app, "menu bar")),
        ("chrome bar", frame_node(app, |f| f.chrome_bar)),
        ("toolbar", the_one::<bevy_dark_factory::toolbar::Toolbar>(app, "toolbar")),
        ("status band", frame_node(app, |f| f.status)),
    ]
}

fn ui_scale(app: &App) -> f32 {
    app.world().resource::<bevy::ui::UiScale>().0
}

fn viewport_box(app: &mut App) -> (Vec2, Vec2) {
    let viewport = the_one::<ViewportSlot>(app, "viewport");
    box_of(app, viewport)
}

fn cursor(app: &mut App, to: Option<Vec2>) {
    app.world_mut().resource_mut::<bevy_debugger_bevy::DebugCursor>().0 = to;
}

/// The centre of a node in the physical px the injected cursor is in.
fn centre(app: &App, entity: Entity) -> Vec2 {
    app.world().get::<UiGlobalTransform>(entity).expect("placed").translation
}

fn primary() -> KeyCode {
    bevy_dark_factory::keys::MOD_KEYS[0]
}

/// **The Classic chord, pressed and let go**: every key down in one frame, then up.
fn classic_chord(app: &mut App) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in [primary(), KeyCode::AltLeft, KeyCode::KeyL] {
            let logical_key = if key == KeyCode::KeyL { Key::Character("l".into()) } else { Key::Unidentified(NativeKey::Unidentified) };
            app.world_mut().write_message(KeyboardInput { key_code: key, logical_key, state, text: None, repeat: false, window: Entity::PLACEHOLDER });
        }
        frames(app, 4);
    }
    frames(app, 12);
}

/// **What a layout is, in numbers**: the room and every part Compact folds or rails, at the window it was read at.
fn the_layout(app: &mut App) -> Vec<(&'static str, [f32; 4])> {
    let bands = bands(app);
    let pairs = [
        ("viewport", the_one::<ViewportSlot>(app, "viewport")),
        ("left dock", frame_node(app, |f| f.left)),
        ("right dock", frame_node(app, |f| f.right)),
        ("door strip", frame_node(app, |f| f.door_strip)),
        bands[0],
        bands[1],
        bands[2],
        bands[3],
    ];
    pairs
        .into_iter()
        .map(|(name, entity)| {
            let (at, size) = box_of(app, entity);
            let shown = app.world().get::<Node>(entity).is_some_and(|n| n.display != Display::None);
            (name, if shown { [at.x, at.y, size.x, size.y] } else { [0.0; 4] })
        })
        .collect()
}

/// **Acceptance 1 and 2: the room is most of the window, and what is folded is out of the layout.**
#[test]
fn the_editor_opens_compact_and_the_room_is_most_of_the_window() {
    let mut rig = rig("compact_opens", WINDOW, Mode::Map, false, Device::None, false);
    let app = &mut rig.app;
    assert_eq!(*app.world().resource::<ShellView>(), ShellView::COMPACT, "the shipped editor opens Compact");

    let share = art_share(app);
    assert!(share >= ART_SHARE_FLOOR, "the room is {share} of the window at {WINDOW:?} on Map, against {ART_SHARE_FLOOR}: {:?}", the_layout(app));
    for (what, entity) in bands(app) {
        assert!(!shown(app, entity), "the {what} is out of the layout in Compact");
    }
    for (what, entity) in [("left dock", frame_node(app, |f| f.left)), ("right dock", frame_node(app, |f| f.right))] {
        assert!(!shown(app, entity), "the {what} is folded: it is on its rail");
    }
    let scale = ui_scale(app);
    for side in [Side::Left, Side::Right] {
        let r = rail(app, side);
        assert!(shown(app, r), "the {side:?} rail is drawn: a folded dock leaves the way back to it");
        let width = box_of(app, r).1.x * scale;
        assert!(width > 0.0 && width <= RAIL_CEILING_PX, "the {side:?} rail is {width} px wide against {RAIL_CEILING_PX}");
        let (at, size) = box_of(app, r);
        assert!(size.y > size.x, "the {side:?} rail is a column down the window, not a square: {size:?}");
        let window = Vec2::new(WINDOW.0 as f32, WINDOW.1 as f32) / scale;
        assert!(at.x >= -SLACK_PX && at.x + size.x <= window.x + SLACK_PX, "the {side:?} rail is inside the window: {at:?} {size:?} in {window:?}");
    }
    assert!(RAIL_W_PX * scale <= RAIL_CEILING_PX, "the rail's own constant is under the ceiling");
}

/// **Acceptance 3: resting the pointer on a rail floats its dock, and the room does not move.**
#[test]
fn the_pointer_on_a_rail_floats_its_dock_and_the_room_does_not_move() {
    let mut rig = rig("compact_peeks", WINDOW, Mode::Map, false, Device::None, true);
    let app = &mut rig.app;
    let before = viewport_box(app);
    let band = 1.0 / ui_scale(app) + 1.0e-3;
    let split = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<ShellSplit>>().single(world).expect("one shell split")
    };

    let left = rail(app, Side::Left);
    let at = centre(app, left);
    cursor(app, Some(at));
    frames(app, SETTLE_FRAMES);
    assert!(app.world().get::<SplitPeek>(split).expect("a peek").is_open(), "the pointer resting on the left rail opens the left dock");
    assert!(shown(app, frame_node(app, |f| f.left)), "and its dock is there to be read");
    let during = viewport_box(app);
    assert!(
        (during.0 - before.0).abs().max_element() <= band && (during.1 - before.1).abs().max_element() <= band,
        "the room did not move under the left peek: {before:?} to {during:?}"
    );
    cursor(app, Some(Vec2::new(WINDOW.0 as f32 / 2.0, WINDOW.1 as f32 / 2.0)));
    frames(app, SETTLE_FRAMES);
    assert!(!app.world().get::<SplitPeek>(split).expect("a peek").is_open(), "the pointer leaving closes it");
    assert!(!shown(app, frame_node(app, |f| f.left)));

    let right = rail(app, Side::Right);
    let at = centre(app, right);
    cursor(app, Some(at));
    frames(app, SETTLE_FRAMES);
    let right_dock = frame_node(app, |f| f.right);
    assert!(app.world().get::<RightPeeking>(right_dock).is_some(), "the pointer resting on the right rail opens the right dock");
    assert!(shown(app, right_dock), "and its dock is there to be read");
    let during = viewport_box(app);
    assert!(
        (during.0 - before.0).abs().max_element() <= band && (during.1 - before.1).abs().max_element() <= band,
        "the room did not move under the right peek: {before:?} to {during:?}"
    );
    let panels_on_the_right = {
        let world = app.world_mut();
        world.query::<&PanelWidth>().iter(world).filter(|p| p.side == Side::Right).count()
    };
    assert!(panels_on_the_right > 0, "the right dock has panels to read");
    cursor(app, Some(Vec2::new(WINDOW.0 as f32 / 2.0, WINDOW.1 as f32 / 2.0)));
    frames(app, SETTLE_FRAMES);
    assert!(app.world().get::<RightPeeking>(right_dock).is_none(), "the pointer leaving closes the right dock");
    assert!(!shown(app, right_dock));
}

/// **Acceptance 4: the Classic chord is today's layout, and the same chord is Compact again.**
#[test]
fn the_classic_chord_is_todays_layout_and_the_same_chord_returns_compact() {
    let mut rig = rig("compact_classic", WINDOW, Mode::Map, false, Device::None, false);
    let compact = the_layout(&mut rig.app);
    let mut stepped = classic("compact_classic_base", WINDOW, Mode::Map, true);
    let today = the_layout(&mut stepped);

    classic_chord(&mut rig.app);

    assert_eq!(*rig.app.world().resource::<ShellView>(), ShellView::CLASSIC, "the chord is Classic");
    assert_eq!(the_layout(&mut rig.app), today, "and Classic is the layout the editor had before Compact, rect for rect");
    assert_eq!(state_rects(&mut rig.app), state_rects(&mut stepped), "and the numbers an agent reads are the same");
    for side in [Side::Left, Side::Right] {
        let r = rail(&mut rig.app, side);
        assert!(!shown(&rig.app, r), "the {side:?} rail is out of the layout in Classic");
    }

    classic_chord(&mut rig.app);

    assert_eq!(*rig.app.world().resource::<ShellView>(), ShellView::COMPACT, "the same chord is Compact");
    assert_eq!(the_layout(&mut rig.app), compact, "and Compact's rects come back exactly");
}

/// **Classic is today's layout at a fixed point too**: the rects of the layout the editor opened with at 1280 x 720 on Map,
/// so a drift in Classic is seen even if the chord and the stepped editor drifted together. The layout's rounding is a
/// device pixel at most, so the comparison is to a thousandth of a logical px, which is the f32 noise and nothing else.
#[test]
fn classic_is_the_layout_the_editor_had_before_compact() {
    let mut stepped = classic("compact_classic_fixed", WINDOW, Mode::Map, false);
    let layout = the_layout(&mut stepped);
    assert_eq!(layout.len(), CLASSIC_AT_THE_BASE_COMMIT.len());
    for ((name, got), (want_name, want)) in layout.iter().zip(CLASSIC_AT_THE_BASE_COMMIT) {
        assert_eq!(*name, want_name);
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1.0e-3, "{name}: Classic's rect is {got:?} against the recorded {want:?}");
        }
    }
}

/// **The table, x / y / width / height in logical px at 1280 x 720 on Map**, as `the_layout` reads `classic()`: the stepped
/// editor of `harness::build_headless_at`, which is the editor as it opened before this change (`OpeningView` is Classic
/// unless a test inserts the shipped one, so no part of this path knows Compact exists). Read with
/// `cargo nextest run -p bevy_dark_factory --features bevy_dark_factory/family_all --test editor -E 'test(classic_is_the_layout)' --no-capture`
/// after printing `the_layout`; the viewport's area over the window's is 0.4208, the 41 per cent the issue names.
const CLASSIC_AT_THE_BASE_COMMIT: [(&str, [f32; 4]); 8] = [
    ("viewport", [219.16669, 92.499985, 559.1666, 481.66666]),
    ("left dock", [25.0, 92.499985, 182.5, 481.66666]),
    ("right dock", [778.3334, 92.499985, 288.3333, 481.66666]),
    ("door strip", [0.0, 92.5, 1066.6666, 0.0]),
    ("menu bar", [0.0, 0.0, 1066.6666, 28.333332]),
    ("chrome bar", [0.0, 28.333334, 1066.6666, 25.833332]),
    ("toolbar", [0.0, 54.166664, 1066.6666, 38.333332]),
    ("status band", [0.0, 574.1666, 1066.6666, 25.833332]),
];

/// **Acceptance 5: a person's saved layout opens unchanged, and Reset layout returns Compact.**
#[test]
fn a_saved_layout_opens_unchanged_and_reset_layout_returns_compact() {
    let mut rig = rig("compact_saved", WINDOW, Mode::Map, true, Device::None, false);
    let app = &mut rig.app;
    assert_eq!(*app.world().resource::<ShellView>(), ShellView::CLASSIC, "a person with a layout of their own opens in it");
    for (what, entity) in bands(app) {
        assert!(shown(app, entity), "the {what} is where the person left it");
    }
    assert!(shown(app, frame_node(app, |f| f.left)) && shown(app, frame_node(app, |f| f.right)), "and both docks");

    app.world_mut().commands().queue(|world: &mut World| app_verbs::run(world, AppVerb::ResetLayout));
    frames(app, 12);

    assert_eq!(*app.world().resource::<ShellView>(), ShellView::COMPACT, "Window ▸ Reset layout is the layout the editor opens in");
    assert!(art_share(app) >= ART_SHARE_FLOOR, "and the room is the room Compact gives");
}

/// **Acceptance 6: the Classic chord is said once, the first time Compact opens, and never again.**
#[test]
fn the_classic_chord_is_said_once() {
    let said = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&Toast>().iter(world).filter(|t| t.text().contains("Compact layout")).count()
    };
    let tag = format!("compact_toast_{}", std::process::id());
    let recent = std::env::temp_dir().join(format!("{tag}.yaml"));
    let _ = std::fs::remove_file(&recent);
    let mut app = rig_with_recent("compact_toast_a", &recent);
    frames(&mut app, 4);
    assert_eq!(said(&mut app), 1, "the first Compact an editor opens says where Classic is");
    assert!(std::fs::read_to_string(&recent).is_ok_and(|text| text.contains("classic_told")), "and the file remembers that it did");
    drop(app);
    let mut again = rig_with_recent("compact_toast_b", &recent);
    frames(&mut again, 4);
    assert_eq!(said(&mut again), 0, "the second never does");
    let _ = std::fs::remove_file(&recent);
}

/// A shipped editor whose `RecentProjects` file is `file`, stopped before its first frame so the toast is read as it opens.
fn rig_with_recent(tag: &str, file: &std::path::Path) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = harness::build_headless_at(&root, "m", None, Mode::Map).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(OpeningView::shipped());
    app.insert_resource(RecentProjects(file.to_path_buf()));
    app.insert_resource(MotionSettings::default());
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    app
}

/// **Acceptance 7: Kit and World open Compact as well, and the room fills the window on all of them.**
#[test]
fn kit_and_world_open_compact_too() {
    for (mode, what) in [(Mode::Map, "Map"), (Mode::Tiles, "Kit"), (Mode::World, "World")] {
        let mut rig = rig(&format!("compact_{what}"), WINDOW, mode, false, Device::None, false);
        let app = &mut rig.app;
        assert_eq!(*app.world().resource::<ShellView>(), ShellView::COMPACT, "{what} opens Compact");
        for (band, entity) in bands(app) {
            assert!(!shown(app, entity), "{what}: the {band} is out of the layout");
        }
        let share = art_share(app);
        assert!(share >= ART_SHARE_FLOOR - 0.05, "{what}: the room is {share} of the window");
    }
}

/// **The floors hold at every window**: Compact's room is never under the editor's floor, and the rails stay inside.
#[test]
fn compact_keeps_the_floors_at_every_window() {
    for size in SWEEP {
        let mut rig = rig("compact_sweep", size, Mode::Map, false, Device::None, false);
        let app = &mut rig.app;
        let window = Vec2::new(size.0 as f32, size.1 as f32) / ui_scale(app);
        let (at, room) = viewport_box(app);
        assert!(room.x >= window.x * 0.7 && room.y >= window.y * 0.8, "{size:?}: the room is {room:?} in {window:?}");
        assert!(at.x + room.x <= window.x + SLACK_PX && at.y + room.y <= window.y + SLACK_PX, "{size:?}: the room is inside the window: {at:?} {room:?} in {window:?}: {:?}", the_layout(app));
        for side in [Side::Left, Side::Right] {
            let r = rail(app, side);
            let (rat, rsize) = box_of(app, r);
            assert!(shown(app, r), "{size:?}: the {side:?} rail is drawn");
            assert!(rat.x >= -SLACK_PX && rat.x + rsize.x <= window.x + SLACK_PX, "{size:?}: the {side:?} rail is inside the window: {rat:?} {rsize:?}");
        }
        let control = frame_node(app, |f| f.status);
        let _ = control;
    }
}

/// **The drawn row**: the running editor on Map, Kit and World, Classic and Compact, at 1280 x 720 and 1920 x 1080, written to
/// `/tmp/fleet/uxcompact-<workspace>-<layout>-<w>x<h>.png` for a person to open. Skipped, and said so, on a host with no GPU.
#[test]
fn the_drawn_row() {
    if !harness::real_device_available() {
        eprintln!("the_drawn_row: no real device on this host; the pictures were not drawn");
        return;
    }
    for (mode, what) in [(Mode::Map, "map"), (Mode::Tiles, "kit"), (Mode::World, "world")] {
        for size in [(1280u32, 720u32), (1920, 1080)] {
            let mut rig = rig(&format!("compact_draw_{what}"), size, mode, false, Device::Real, false);
            for layout in ["compact", "classic"] {
                if layout == "classic" {
                    classic_chord(&mut rig.app);
                }
                frames(&mut rig.app, 8);
                let image = harness::capture(&mut rig.app).unwrap_or_else(|e| panic!("{e}"));
                let path = format!("/tmp/fleet/uxcompact-{what}-{layout}-{}x{}.png", size.0, size.1);
                let picture = image.try_into_dynamic().unwrap_or_else(|e| panic!("{e}"));
                picture.to_rgba8().save(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            }
        }
    }
}
