//! **Docks float over the room: a dock is Docked, Floating or Folded, and never under half opaque** (UX-43, #765).
//!
//! Compact (UX-42) gave the room to the art and put the docks on rails. A person who wants a dock open still paid for it
//! out of the room, because an open dock was Docked. This change adds the state between: **Floating**, a dock drawn over
//! the room at the width it had, so the art is not made narrower for a panel that is open, and a floating dock is never
//! under half opaque.
//!
//! What each test reads is what a person sees: the laid-out rects of the frame's own nodes, the fill of the panels, and
//! `rects.art_share_net`, the number an agent reads.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use serde_json::{Value, json};

use bevy_dark_factory::chrome::{Frame, PanelGround, PanelWidth, Side, ViewportSlot};
use bevy_dark_factory::dock_float::{FloatingDock, FloatingDocks, FoldButton, Over, PinButton};
use bevy_dark_factory::harness::{self, Device};
use bevy_dark_factory::settings::{DockFloats, EditorSettings, UserSettingsFile};
use bevy_dark_factory::shell_rails::{DockRail, RAIL_W_PX, RailButton};
use bevy_dark_factory::shell_view::{ArtShare, DockState, OpeningView, ShellView};
use bevy_dark_factory::tiles::Mode;
use bevy_gooey::{Activate, MotionSettings};

use crate::fixtures;

/// One frame of the test clock, seconds.
const FRAME_S: f32 = 1.0 / 60.0;
/// Frames that settle any glide or peek of this file on the clock above.
const SETTLE_FRAMES: usize = 90;
/// Frames after a press that the layout has had to answer it.
const PRESS_FRAMES: usize = 3;
/// The window the acceptance reads, physical texels.
const WINDOW: (u32, u32) = (1280, 720);
/// A layout's rounding, logical px.
const SLACK_PX: f32 = 2.0;
/// The target audit's floor, logical px.
const TARGET_FLOOR_PX: f32 = 24.0;
/// The fewest alpha a floating dock's fill may have, and the sheet's own value.
const FLOOR_ALPHA: f32 = 0.5;
const SHEET_ALPHA: f32 = 0.88;
/// What a share of the window is read to, as a fraction.
const SHARE_SLACK: f32 = 0.01;
/// How close the framed piece's centre is to the centre of the uncovered part, as a share of the viewport's width.
const CENTRE_SLACK: f32 = 0.04;
/// The workspace these tests open.
const MAP: &str = "map";

struct Rig {
    app: App,
    user: std::path::PathBuf,
}

fn rig(tag: &str, mode: Mode, device: Device, motion: bool, saved: Option<DockFloats>) -> Rig {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = harness::build_stepped_at(&root, "m", None, mode, device).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(OpeningView::shipped());
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or_else(|| panic!("a parent"))).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&user, "version: 1\n").unwrap_or_else(|e| panic!("{e}"));
    if let Some(floats) = saved {
        bevy_dark_factory::setting_catalogue::edit_layer(&user, |layer| {
            layer.dock_floats.insert(MAP.to_owned(), floats);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{e}"));
    }
    app.insert_resource(UserSettingsFile(user.clone()));
    if device == Device::None {
        app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
        app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    }
    app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(WINDOW.0, WINDOW.1), ..default() }, PrimaryWindow));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME_S)));
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    frames(&mut app, 8);
    if motion {
        app.insert_resource(MotionSettings::default());
    }
    frames(&mut app, if motion { SETTLE_FRAMES } else { 12 });
    Rig { app, user }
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

fn state_rects(app: &mut App) -> Value {
    call(app, "blueprint/state", json!({}))["rects"].clone()
}

/// A node's laid-out box in logical px: its top-left corner and its size.
fn box_of(app: &App, entity: Entity) -> (Vec2, Vec2) {
    let Some(node) = app.world().get::<ComputedNode>(entity) else { return (Vec2::ZERO, Vec2::ZERO) };
    let Some(at) = app.world().get::<UiGlobalTransform>(entity) else { return (Vec2::ZERO, Vec2::ZERO) };
    let scale = node.inverse_scale_factor();
    (at.translation * scale - node.size() * scale / 2.0, node.size() * scale)
}

fn rect_of(app: &App, entity: Entity) -> Rect {
    let (at, size) = box_of(app, entity);
    Rect::from_corners(at, at + size)
}

fn area(rect: Rect) -> f32 {
    rect.width().max(0.0) * rect.height().max(0.0)
}

fn overlap(a: Rect, b: Rect) -> f32 {
    area(a.intersect(b))
}

fn shown(app: &App, entity: Entity) -> bool {
    let in_layout = app.world().get::<Node>(entity).is_some_and(|n| n.display != Display::None);
    in_layout && box_of(app, entity).1.x > 0.5 && box_of(app, entity).1.y > 0.5
}

fn frame_node(app: &App, pick: impl Fn(&Frame) -> Entity) -> Entity {
    pick(app.world().resource::<Frame>())
}

fn dock(app: &App, side: Side) -> Entity {
    frame_node(app, |f| if side == Side::Left { f.left } else { f.right })
}

fn viewport(app: &mut App) -> Rect {
    let world = app.world_mut();
    let entity = world.query_filtered::<Entity, With<ViewportSlot>>().single(world).unwrap_or_else(|_| panic!("one viewport slot"));
    rect_of(app, entity)
}

fn view(app: &App) -> ShellView {
    *app.world().resource::<ShellView>()
}

fn set_view(app: &mut App, change: impl FnOnce(&mut ShellView)) {
    change(&mut app.world_mut().resource_mut::<ShellView>());
}

fn floating(app: &App) -> FloatingDocks {
    *app.world().resource::<FloatingDocks>()
}

fn press(app: &mut App, entity: Entity) {
    app.world_mut().commands().trigger(Activate { entity });
    frames(app, PRESS_FRAMES);
}

fn pin(app: &mut App, side: Side) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &PinButton)>().iter(world).find(|(_, p)| p.0 == side).map(|(e, _)| e).unwrap_or_else(|| panic!("the {side:?} dock carries a pin"))
}

fn fold_button(app: &mut App, side: Side) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &FoldButton)>().iter(world).find(|(_, p)| p.0 == side).map(|(e, _)| e).unwrap_or_else(|| panic!("the {side:?} dock carries a fold button"))
}

fn rail_button(app: &mut App, side: Side) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &RailButton)>().iter(world).find(|(_, p)| p.0 == side).map(|(e, _)| e).unwrap_or_else(|| panic!("the {side:?} rail has a button"))
}

fn rail(app: &mut App, side: Side) -> Entity {
    let world = app.world_mut();
    world.query::<(Entity, &DockRail)>().iter(world).find(|(_, r)| r.0 == side).map(|(e, _)| e).unwrap_or_else(|| panic!("the frame keeps a {side:?} rail"))
}

/// What a button says: the first text under it.
fn words(app: &App, button: Entity) -> String {
    let Some(kids) = app.world().get::<Children>(button) else { return String::new() };
    kids.iter().find_map(|kid| app.world().get::<Text>(kid).map(|t| t.0.clone())).unwrap_or_default()
}

fn cursor(app: &mut App, to: Option<Vec2>) {
    app.world_mut().resource_mut::<bevy_debugger_bevy::DebugCursor>().0 = to;
}

fn centre(app: &App, entity: Entity) -> Vec2 {
    app.world().get::<UiGlobalTransform>(entity).expect("placed").translation
}

/// Both docks shown, Docked: what Compact is once the person has opened them.
fn open_both_docks(app: &mut App) {
    set_view(app, |v| {
        v.left_hidden = false;
        v.right_hidden = false;
        v.left_floats = false;
        v.right_floats = false;
    });
    frames(app, 12);
}

/// **Acceptance: a Floating dock takes no room, keeps its width, and the room is the body's.**
#[test]
fn a_floating_dock_takes_no_room_and_keeps_the_width_it_had() {
    let mut rig = rig("float_room", Mode::Map, Device::None, false, None);
    let app = &mut rig.app;
    open_both_docks(app);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Docked);
    assert_eq!(view(app).dock_state(Side::Right), DockState::Docked);
    let docked_room = viewport(app);
    let left_docked = rect_of(app, dock(app, Side::Left));
    let right_docked = rect_of(app, dock(app, Side::Right));
    assert!(left_docked.width() > TARGET_FLOOR_PX && right_docked.width() > TARGET_FLOOR_PX, "both docks are open: {left_docked:?} {right_docked:?}");

    let (left_pin, right_pin) = (pin(app, Side::Left), pin(app, Side::Right));
    assert_eq!(words(app, left_pin), "Unpin", "a Docked dock offers to be unpinned");
    press(app, left_pin);
    press(app, right_pin);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Floating);
    assert_eq!(view(app).dock_state(Side::Right), DockState::Floating);
    assert_eq!(floating(app), FloatingDocks { left: Over::Floating, right: Over::Floating }, "the shell says what floats");
    assert_eq!(words(app, left_pin), "Pin", "and a Floating dock offers to be pinned");

    let room = viewport(app);
    let (left, right) = (rect_of(app, dock(app, Side::Left)), rect_of(app, dock(app, Side::Right)));
    assert!(
        (left.width() - left_docked.width()).abs() <= SLACK_PX && (right.width() - right_docked.width()).abs() <= SLACK_PX,
        "a dock keeps its width when it floats: left {} to {}, right {} to {}",
        left_docked.width(),
        left.width(),
        right_docked.width(),
        right.width()
    );
    // The left pane is shut to its rail's width, as a Folded dock's is, under the dock: the room starts at the rail's edge.
    assert!(
        (room.min.x - (docked_room.min.x - left_docked.width() + RAIL_W_PX)).abs() <= SLACK_PX * 4.0,
        "the room is given back the left dock's width less the rail's: {docked_room:?} to {room:?}"
    );
    assert!((room.max.x - (docked_room.max.x + right_docked.width())).abs() <= SLACK_PX, "and the right dock's: {docked_room:?} to {room:?}");
    assert!(overlap(right, room) >= 0.95 * area(right), "the right dock is drawn over the room, inside it: {right:?} over {room:?}");
    // The strip the shut pane and its divider keep under the dock is not the room; the rest of the dock is over it.
    assert!(overlap(left, room) >= 0.5 * area(left), "the left dock is drawn over the room: {left:?} over {room:?}");
    assert!(left.min.x < room.min.x + SLACK_PX && left.max.x > room.min.x + TARGET_FLOOR_PX, "and reaches into it: {left:?} over {room:?}");
    for (side, entity) in [(Side::Left, left_pin), (Side::Right, right_pin)] {
        assert!(shown(app, entity), "the {side:?} pin is drawn");
        let (_, size) = box_of(app, entity);
        assert!(size.min_element() >= TARGET_FLOOR_PX, "the {side:?} pin is a target of at least {TARGET_FLOOR_PX} px: {size:?}");
    }
    for (side, entity) in [(Side::Left, fold_button(app, Side::Left)), (Side::Right, fold_button(app, Side::Right))] {
        let (_, size) = box_of(app, entity);
        assert!(size.min_element() >= TARGET_FLOOR_PX, "the {side:?} fold button is a target of at least {TARGET_FLOOR_PX} px: {size:?}");
    }

    press(app, left_pin);
    press(app, right_pin);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Docked, "Pin docks it again");
    let again = viewport(app);
    assert!((again.width() - docked_room.width()).abs() <= SLACK_PX, "and the room pays for it again: {docked_room:?} to {again:?}");
}

/// **Acceptance: the share the agent reads, and the label the person reads, are net of what floats over the art.**
#[test]
fn the_art_share_is_net_of_a_floating_dock() {
    let mut rig = rig("float_share", Mode::Map, Device::None, false, None);
    let app = &mut rig.app;
    open_both_docks(app);
    set_view(app, |v| v.bands_hidden = false);
    frames(app, 12);
    let left_pin = pin(app, Side::Left);
    press(app, left_pin);
    let right_pin = pin(app, Side::Right);
    press(app, right_pin);
    frames(app, 6);

    let room = viewport(app);
    let covered: f32 = [Side::Left, Side::Right].into_iter().map(|s| overlap(rect_of(app, dock(app, s)), room)).sum();
    assert!(covered > 0.0, "the docks cover part of the room");
    let window = {
        let scale = app.world().resource::<bevy::ui::UiScale>().0;
        Vec2::new(WINDOW.0 as f32, WINDOW.1 as f32) / scale
    };
    let rects = state_rects(app);
    let (share, net) = (rects["art_share"].as_f64().expect("the share") as f32, rects["art_share_net"].as_f64().expect("the net share") as f32);
    assert!(share > net, "what a dock covers is not art: {share} then {net}");
    // The agent's net takes off everything that floats over the art, the docks and the compass; the docks alone are the least it takes.
    let expected = covered / (window.x * window.y);
    assert!((share - net) >= expected - SHARE_SLACK, "the net is the share less at least the docks' rects: {share} - {net} against {expected}");

    let world = app.world_mut();
    let label = {
        let mut query = world.query_filtered::<&Children, With<ArtShare>>();
        let kids = query.iter(world).next().expect("the Art control is in the status band").to_vec();
        kids.iter().find_map(|kid| world.get::<Text>(*kid).map(|t| t.0.clone())).expect("the control says something")
    };
    assert_eq!(label, format!("Art {:.0}%", (share - expected) * 100.0), "the control reads the room net of the docks, not the room: {label}");
}

/// **Acceptance: a floating dock is never under half opaque, and the sheet's own opacity is what it is drawn at.**
#[test]
fn a_floating_docks_fill_is_the_sheets_and_never_under_half() {
    let mut rig = rig("float_alpha", Mode::Map, Device::None, false, None);
    let app = &mut rig.app;
    open_both_docks(app);
    let alphas = |app: &mut App, side: Side| -> Vec<f32> {
        let world = app.world_mut();
        let mut query = world.query_filtered::<(&PanelWidth, &Node, &BackgroundColor), With<PanelGround>>();
        query.iter(world).filter(|(w, n, _)| w.side == side && n.display != Display::None).map(|(_, _, bg)| bg.0.alpha()).collect()
    };
    let docked = [alphas(app, Side::Left), alphas(app, Side::Right)];
    assert!(docked.iter().all(|a| !a.is_empty()), "both docks have a panel to read: {docked:?}");
    let (left_pin, right_pin) = (pin(app, Side::Left), pin(app, Side::Right));
    press(app, left_pin);
    press(app, right_pin);
    for (side, before) in [(Side::Left, &docked[0]), (Side::Right, &docked[1])] {
        let now = alphas(app, side);
        assert_eq!(now.len(), before.len(), "the same panels");
        for (was, is) in before.iter().zip(&now) {
            assert!(*is >= FLOOR_ALPHA, "a floating {side:?} panel is never under half opaque: {is}");
            assert!((*is - was * SHEET_ALPHA).abs() < 1.0e-3, "its fill is the sheet's {SHEET_ALPHA} of the docked one: {was} to {is}");
        }
    }
    press(app, left_pin);
    assert_eq!(alphas(app, Side::Left), docked[0], "pinned, it is as opaque as it was");
}

/// **Acceptance: a style that would make a dock see-through is refused by the field's name, and the sheet keeps its last good value.**
#[test]
fn a_style_under_half_opaque_is_refused_by_name_and_the_last_good_value_stays() {
    use bevy_dark_factory::live::EditorReloads;
    use bevy_dark_factory::style;
    use blueprint_model::live::Outcome;
    let root = fixtures::Fixture::new(&format!("float_style_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = root.join("checkout");
    let style_dir = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style_dir).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n").expect("a manifest");
    std::fs::write(style_dir.join("editor.yaml"), include_str!("../src/style/editor.yaml")).expect("the base sheet");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let user_style = config.join("style.yaml");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(config.join("settings.yaml")));
    app.insert_resource(style::UserStyleFile(user_style.clone()));
    crate::settle_support::settle(&mut app);
    assert!((style::metrics().layout.float_alpha - SHEET_ALPHA).abs() < 1.0e-6, "the sheet ships {SHEET_ALPHA}");

    let refused = |app: &App| {
        app.world().resource::<EditorReloads>().kinds().iter().find(|k| k.kind == style::KIND && k.outcome == Outcome::Refused).cloned()
    };
    std::fs::write(&user_style, "version: 1\nmetrics:\n  layout:\n    float_alpha: 0.4\n").expect("the person's layer");
    let seen = crate::index_waits::pump_until(&mut app, crate::index_waits::SHOWN_WITHIN, |app| refused(app).is_some());
    assert!(seen.is_some(), "a float_alpha of 0.4 is refused");
    let verdict = refused(&app).expect("a verdict");
    assert!(verdict.reason.contains("float_alpha"), "**the refusal names the field**: {}", verdict.reason);
    assert!((style::metrics().layout.float_alpha - SHEET_ALPHA).abs() < 1.0e-6, "**the sheet keeps its last good value**: {}", style::metrics().layout.float_alpha);

    std::fs::write(&user_style, "version: 1\nmetrics:\n  layout:\n    float_alpha: 0.7\n").expect("the person's layer");
    let seen = crate::index_waits::pump_until(&mut app, crate::index_waits::SHOWN_WITHIN, |_| (style::metrics().layout.float_alpha - 0.7).abs() < 1.0e-6);
    assert!(seen.is_some(), "a float_alpha of 0.7 is a style and is drawn");
}

/// **Acceptance: pin, unpin, fold and the peek are each one press; the pin is the person's and is kept.**
#[test]
fn pin_unpin_fold_and_the_peek_are_one_press_each_and_the_pin_is_kept() {
    let mut rig = rig("float_gestures", Mode::Map, Device::None, true, None);
    let app = &mut rig.app;
    for side in [Side::Left, Side::Right] {
        assert_eq!(view(app).dock_state(side), DockState::Folded, "Compact opens with {side:?} folded");
        let button = pin(app, side);
        assert!(!shown(app, button), "a Folded dock has no buttons to show");
    }

    // A rail click docks it, and the dock offers to be unpinned.
    let rail_click = rail_button(app, Side::Left);
    press(app, rail_click);
    frames(app, SETTLE_FRAMES);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Docked);
    let left_pin = pin(app, Side::Left);
    assert_eq!(words(app, left_pin), "Unpin");
    assert!(shown(app, left_pin), "Compact shows the buttons of a dock that is open");

    // Unpinned: Floating, saved in the person's file.
    press(app, left_pin);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Floating);
    assert_eq!(app.world().resource::<EditorSettings>().dock_floats.get(MAP), Some(&DockFloats { left: true, right: false }));
    let saved = std::fs::read_to_string(&rig.user).expect("the person's file");
    assert!(saved.contains("dock_floats") && saved.contains("left: true"), "the pin is kept in the file: {saved}");
    assert!(!saved.contains("left_hidden"), "and the fold is not: {saved}");

    // Folded and shown again, it is still the person's Floating dock.
    let fold = fold_button(app, Side::Left);
    press(app, fold);
    frames(app, SETTLE_FRAMES);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Folded);
    assert!(view(app).left_floats, "a fold forgets nothing about the pin");
    let rail_click = rail_button(app, Side::Left);
    press(app, rail_click);
    frames(app, SETTLE_FRAMES);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Floating, "the rail brings back the Floating dock");
    let left_pin = pin(app, Side::Left);

    // Pinned again: Docked, and a workspace with nothing unpinned has no key.
    press(app, left_pin);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Docked);
    assert!(app.world().resource::<EditorSettings>().dock_floats.is_empty(), "nothing unpinned, no entry");
    let saved = std::fs::read_to_string(&rig.user).expect("the person's file");
    assert!(!saved.contains("dock_floats"), "and no key in the file: {saved}");

    // The peek: the pointer on the right rail floats the dock, and its pin docks it.
    let right_rail = rail(app, Side::Right);
    let at = centre(app, right_rail);
    cursor(app, Some(at));
    frames(app, SETTLE_FRAMES);
    assert_eq!(floating(app).right, Over::Peeking, "the pointer on the rail peeks the dock");
    assert_eq!(view(app).dock_state(Side::Right), DockState::Folded, "a peek is a moment, not a state");
    let right_pin = pin(app, Side::Right);
    assert_eq!(words(app, right_pin), "Pin", "a peek offers to dock");
    assert!(shown(app, right_pin));
    let right_fold = fold_button(app, Side::Right);
    assert!(!shown(app, right_fold), "and has nothing to fold");
    cursor(app, None);
    press(app, right_pin);
    frames(app, SETTLE_FRAMES);
    assert_eq!(view(app).dock_state(Side::Right), DockState::Docked, "Pin on a peek docks the dock");
    assert_eq!(floating(app).right, Over::Not);
}

/// **Acceptance: a person's unpinned dock is Floating when they open it on the next run.**
#[test]
fn an_unpinned_dock_is_floating_when_the_editor_next_opens() {
    let mut rig = rig("float_saved", Mode::Map, Device::None, false, Some(DockFloats { left: true, right: false }));
    let app = &mut rig.app;
    assert!(view(app).left_floats && !view(app).right_floats, "the file's pin is the view's: {:?}", view(app));
    assert_eq!(view(app).dock_state(Side::Left), DockState::Folded, "Compact opens folded");
    let rail_click = rail_button(app, Side::Left);
    press(app, rail_click);
    frames(app, 12);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Floating);
    assert!(floating(app).left == Over::Floating);
    let room = viewport(app);
    let left = rect_of(app, dock(app, Side::Left));
    assert!(left.max.x > room.min.x + TARGET_FLOOR_PX, "and it is drawn over the room: {left:?} over {room:?}");
}

/// **Classic is today's layout: nothing floats in it, whatever the person unpinned.**
#[test]
fn classic_never_floats() {
    let mut rig = rig("float_classic", Mode::Map, Device::None, false, Some(DockFloats { left: true, right: true }));
    let app = &mut rig.app;
    open_both_docks(app);
    set_view(app, |v| {
        v.left_floats = true;
        v.right_floats = true;
    });
    frames(app, 8);
    assert_eq!(view(app).dock_state(Side::Left), DockState::Floating);
    let compact_room = viewport(app);
    let classic = view(app).into_classic();
    *app.world_mut().resource_mut::<ShellView>() = classic;
    frames(app, 20);
    for side in [Side::Left, Side::Right] {
        assert_eq!(view(app).dock_state(side), DockState::Docked, "Classic docks {side:?}");
    }
    let marked = {
        let world = app.world_mut();
        world.query::<&FloatingDock>().iter(world).filter(|d| !d.peek).count()
    };
    assert_eq!(marked, 0, "nothing is drawn over the room in Classic");
    let room = viewport(app);
    assert!(room.width() < compact_room.width() - TARGET_FLOOR_PX, "and the docks take their room again: {compact_room:?} to {room:?}");
    let buttons = pin(app, Side::Left);
    assert!(!shown(app, buttons), "Classic offers no pin: it has nothing to float");
}

/// **Acceptance: the pointer over a floating dock is over the interface, and over the room beside it is not.**
#[test]
fn the_pointer_over_a_floating_dock_is_over_the_interface_and_beside_it_is_not() {
    let mut rig = rig("float_pointer", Mode::Map, Device::None, false, None);
    let app = &mut rig.app;
    open_both_docks(app);
    let left_pin = pin(app, Side::Left);
    press(app, left_pin);
    let room = viewport(app);
    let left = rect_of(app, dock(app, Side::Left));
    let scale = app.world().get::<ComputedNode>(dock(app, Side::Left)).map_or(1.0, ComputedNode::inverse_scale_factor).recip();
    let inside = (left.min + left.size() * Vec2::new(0.5, 0.6)) * scale;
    let beside = Vec2::new(left.max.x + (room.max.x - left.max.x) * 0.5, room.center().y) * scale;
    cursor(app, Some(inside));
    frames(app, 4);
    assert!(app.world().resource::<bevy_dark_factory::view::OverUi>().0, "over the floating dock is over the interface");
    cursor(app, Some(beside));
    frames(app, 4);
    assert!(!app.world().resource::<bevy_dark_factory::view::OverUi>().0, "over the room beside it is not");
}

/// **Acceptance: a request to frame puts the box in the part of the room the floating docks leave.**
///
/// The left dock floats over a share of the room, so the middle of the room is not the middle of what the person sees. Framing
/// the map before this change put it at the middle of the viewport, under the dock's edge.
#[test]
fn framing_lands_in_the_uncovered_part_of_the_room() {
    let mut rig = rig("float_frame", Mode::Map, Device::None, false, None);
    let app = &mut rig.app;
    open_both_docks(app);
    let left_pin = pin(app, Side::Left);
    press(app, left_pin);
    frames(app, 12);
    let room = viewport(app);
    let left = rect_of(app, dock(app, Side::Left));
    let covered = (left.max.x - room.min.x) / room.width();
    assert!(covered > 0.1, "the left dock covers a share of the room: {covered}");
    let cover = *app.world().resource::<bevy_dark_factory::dock_float::RoomCover>();
    assert!((cover.left - covered).abs() < 0.02 && cover.right == 0.0, "the shell measured it: {cover:?} against {covered}");

    let (centre, size) = bevy_dark_factory::editor::map_bounds(app.world().resource::<bevy_dark_factory::project::OpenMap>());
    let answer = call(app, "blueprint/frame_view", json!({"target": "map"}));
    assert_eq!(answer["outcome"], "framed", "{answer}");
    frames(app, 6);

    let world = app.world_mut();
    let mut query = world.query_filtered::<(&GlobalTransform, &Projection), With<bevy_dark_factory::view::MainCamera>>();
    let (at, projection) = query.single(world).expect("the editor has one main camera");
    let Projection::Orthographic(ortho) = projection else { panic!("the Map's camera is orthographic") };
    let inverse = at.affine().inverse();
    let across = |corner: Vec3| {
        let local = inverse.transform_point3(corner);
        (local.x - ortho.area.min.x) / ortho.area.width()
    };
    let wanted = (cover.left + 1.0 - cover.right) / 2.0;
    let here = across(centre);
    assert!((here - wanted).abs() <= CENTRE_SLACK, "the box stands at {here} of the room's width, the uncovered part's centre is {wanted}");
    let half = size * 0.5;
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            let corner = across(centre + Vec3::new(half.x * sx, 0.0, half.z * sz));
            assert!(corner >= cover.left - 1.0e-3 && corner <= 1.0 + 1.0e-3, "every corner of the box is in the uncovered part: {corner} past {}", cover.left);
        }
    }
}

/// **The drawn row**: the running editor on Map and Kit at 1280 x 720 with a dock Docked, Floating and Folded, written to
/// `/tmp/fleet/uxfloat-<workspace>-<state>-1280x720.png` for a person to open. Skipped, and said so, on a host with no GPU.
#[test]
fn the_drawn_row() {
    if !harness::real_device_available() {
        eprintln!("the_drawn_row: no real device on this host; the pictures were not drawn");
        return;
    }
    for (mode, what) in [(Mode::Map, "map"), (Mode::Tiles, "kit")] {
        let mut rig = rig(&format!("float_draw_{what}"), mode, Device::Real, false, None);
        let app = &mut rig.app;
        for state in ["folded", "docked", "floating"] {
            match state {
                "folded" => set_view(app, |v| *v = ShellView { reload_shown: v.reload_shown, ..ShellView::COMPACT }),
                "docked" => set_view(app, |v| {
                    v.left_hidden = false;
                    v.right_hidden = false;
                    v.left_floats = false;
                    v.right_floats = false;
                }),
                _ => set_view(app, |v| {
                    v.left_floats = true;
                    v.right_floats = true;
                }),
            }
            frames(app, 16);
            let image = harness::capture(app).unwrap_or_else(|e| panic!("{e}"));
            let path = format!("/tmp/fleet/uxfloat-{what}-{state}-{}x{}.png", WINDOW.0, WINDOW.1);
            let picture = image.try_into_dynamic().unwrap_or_else(|e| panic!("{e}"));
            picture.to_rgba8().save(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
    }
}
