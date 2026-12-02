//! **The bands scope: one key folds the bars and the toolbar, and keeps the docks** (UX-26, #747).
//!
//! The editor had two whole-window scopes: `Cmd+B` folds the left panel and Look folds everything. A person
//! could not keep the docks and the terminal and drop the menu bar, the chrome bar, the toolbar and the status
//! band. Blender's window-filling area *"keeping only the editor's menu bar and status bar visible"* (manual,
//! Areas) is the same level in the other direction: the chrome you keep is the set the work needs, and it is a
//! scope of its own rather than a corner of the deeper one.
//!
//! What each test reads is what a person sees: the laid-out height of the viewport and the rects of the two
//! docks, from the frame's own nodes and from `blueprint/state` (the number an agent reads). The docks are the
//! line: a scope that quietly opened the bottom dock would be growing the art by moving the shell under it.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use serde_json::{Value, json};

use bevy_dark_factory::chrome::Frame;
use bevy_dark_factory::chords::{self, Fixed};
use bevy_dark_factory::shell_view::ShellView;
use bevy_dark_factory::terminal::Terminal;
use bevy_dark_factory::terminal_pane::{TerminalFocus, TerminalPlacement};

use crate::fixtures;

/// The window every rect here is measured at: the issue's own size.
const WINDOW: (u32, u32) = (1600, 1000);

/// A layout's rounding, logical px: the frame is laid out in physical px and reports logical.
const SLACK_PX: f32 = 1.0;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app
}

/// Frames for a fold and the layout it makes to land.
fn settle(app: &mut App) {
    for _ in 0..12 {
        app.update();
    }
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
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// `blueprint/state`'s `rects`, as an agent reads them.
fn state_rects(app: &mut App) -> Value {
    call(app, "blueprint/state", json!({}))["rects"].clone()
}

/// The primary modifier's key on this build, as `keys::MOD_KEYS` names it.
fn primary() -> KeyCode {
    bevy_dark_factory::keys::MOD_KEYS[0]
}

/// **The bands chord, pressed and let go**, the way a hand makes it: every key down in one frame so the
/// modifiers are held as the last goes down, then up.
fn bands_chord(app: &mut App) {
    chord(app, &[primary(), KeyCode::AltLeft, KeyCode::KeyB]);
}

/// **A chord of this crate, pressed and let go.**
fn chord(app: &mut App, keys: &[KeyCode]) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in keys {
            let logical_key = match key {
                KeyCode::KeyB => Key::Character("b".into()),
                KeyCode::KeyM => Key::Character("m".into()),
                _ => Key::Unidentified(NativeKey::Unidentified),
            };
            app.world_mut().write_message(KeyboardInput { key_code: *key, logical_key, state, text: None, repeat: false, window: Entity::PLACEHOLDER });
        }
        frames(app, 4);
    }
    settle(app);
}

fn zen_chord(app: &mut App) {
    chord(app, &[primary(), KeyCode::ShiftLeft, KeyCode::KeyM]);
}

/// A node's laid-out size in logical px.
fn size_of(app: &App, entity: Entity) -> Vec2 {
    app.world().get::<ComputedNode>(entity).map_or(Vec2::ZERO, |n| n.size() * n.inverse_scale_factor())
}

/// A node's laid-out box in logical px, its top-left corner and its size: what "byte-identical" means here.
fn box_of(app: &App, entity: Entity) -> (Vec2, Vec2) {
    let node = app.world().get::<ComputedNode>(entity).expect("laid out");
    let at = app.world().get::<UiGlobalTransform>(entity).expect("placed").translation * node.inverse_scale_factor();
    (at - node.size() * node.inverse_scale_factor() / 2.0, node.size() * node.inverse_scale_factor())
}

fn viewport(app: &App) -> Vec2 {
    size_of(app, app.world().resource::<Frame>().viewport)
}

/// One of the frame's nodes, by the field that names it (`Frame` is not `Copy`, so a field at a time).
fn framed(app: &App, pick: impl Fn(&Frame) -> Entity) -> Entity {
    pick(app.world().resource::<Frame>())
}

/// The heights the bands scope folds, read from the frame's own nodes before the press, logical px.
fn folded_heights(app: &mut App) -> (f32, Vec<(&'static str, f32)>) {
    let menu = one_of(app, "menu bar", |world| world.query_filtered::<Entity, With<bevy_dark_factory::menu_bar::EditorMenuBar>>().iter(world).next());
    let toolbar = one_of(app, "toolbar", |world| world.query_filtered::<Entity, With<bevy_dark_factory::toolbar::Toolbar>>().iter(world).next());
    let bars = [
        ("menu bar", size_of(app, menu).y),
        ("chrome bar", size_of(app, framed(app, |f| f.chrome_bar)).y),
        ("toolbar", size_of(app, toolbar).y),
        ("status band", size_of(app, framed(app, |f| f.status)).y),
    ];
    assert!(bars.iter().all(|(_, h)| *h > 0.0), "the bands are on screen in Work: {bars:?}");
    (bars.iter().map(|(_, h)| h).sum(), bars.to_vec())
}

/// **One entity matching `find`**, named in the failure.
fn one_of(app: &mut App, what: &str, find: impl Fn(&mut World) -> Option<Entity>) -> Entity {
    find(app.world_mut()).unwrap_or_else(|| panic!("the frame draws one {what}"))
}

fn hidden(app: &App, entity: Entity) -> bool {
    app.world().get::<Node>(entity).is_none_or(|node| node.display == Display::None)
}

/// **The key folds the four bands and the docks do not move**, and a second press is Work's rects exactly. The four bands' place is not
/// all given back: one 24 px line stands at the top while they are folded (UX-46, #768), so the viewport grows by their sum less the line.
#[test]
fn the_bands_fold_on_one_key_and_the_docks_do_not_move() {
    let mut app = editor("bands_fold");
    let work_rects = state_rects(&mut app);
    let work_viewport = viewport(&app);
    // **What "the docks do not move" means, measured.** The docks are stretched to the body, so a band folded
    // above or below it moves them and grows them by that band's height — that is the scope working. What the
    // scope may not do is change a dock's own reading: its column keeps its width and place across the window,
    // and the bottom dock keeps its row's box (its height is its floor, not the body's).
    let docks = |app: &App| {
        let f = app.world().resource::<Frame>();
        (box_of(app, f.left), box_of(app, f.right), box_of(app, f.bottom))
    };
    let (left, right, bottom) = docks(&app);
    let menu = one_of(&mut app, "menu bar", |world| world.query_filtered::<Entity, With<bevy_dark_factory::menu_bar::EditorMenuBar>>().iter(world).next());
    let toolbar = one_of(&mut app, "toolbar", |world| world.query_filtered::<Entity, With<bevy_dark_factory::toolbar::Toolbar>>().iter(world).next());
    let (sum, heights) = folded_heights(&mut app);
    assert!(!app.world().resource::<ShellView>().bands_hidden, "the editor opens in Work");

    bands_chord(&mut app);

    let view = *app.world().resource::<ShellView>();
    assert!(view.bands_hidden && !view.zen, "the key is the bands scope, not Look: {view:?}");
    for (what, entity) in [("menu bar", menu), ("chrome bar", framed(&app, |f| f.chrome_bar)), ("toolbar", toolbar), ("status band", framed(&app, |f| f.status))] {
        assert!(hidden(&app, entity), "the {what} is out of the layout in the bands scope");
    }
    // **The line stands in the bands' place** (UX-46, #768): the viewport grew by the four bands' sum less the one line, which is the
    // 24 px target floor as the test scales it (at most a device pixel over, the floor being asked in whole device pixels).
    let line = one_of(&mut app, "line", |world| world.query_filtered::<Entity, With<bevy_dark_factory::one_line::OneLine>>().iter(world).next());
    let line_height = size_of(&app, line).y;
    assert!(
        line_height >= bevy_dark_factory::style::target_px() - SLACK_PX && line_height <= bevy_dark_factory::style::target_px() + SLACK_PX,
        "the bands' place is one line of the 24 px floor: {line_height}"
    );
    let grew = viewport(&app).y - work_viewport.y;
    assert!(
        (grew - (sum - line_height)).abs() <= SLACK_PX,
        "the viewport grew by the folded bands less the one line exactly: {grew} against {sum} less {line_height} from {heights:?}"
    );
    // **The docks' own readings are what the scope may not change**: a column's place across the window and its
    // width, and the bottom dock's row. Their heights follow the body, which is the fold working.
    for (what, before, after) in [
        ("left dock", left, box_of(&app, framed(&app, |f| f.left))),
        ("right dock", right, box_of(&app, framed(&app, |f| f.right))),
    ] {
        assert_eq!((before.0.x, before.1.x), (after.0.x, after.1.x), "the {what} keeps its column across the window: {before:?} to {after:?}");
    }
    assert_eq!(bottom.1, box_of(&app, framed(&app, |f| f.bottom)).1, "the bottom dock keeps its row's box: the bands above it did not restretch it");
    for (what, entity) in [
        ("left dock", framed(&app, |f| f.left)),
        ("right dock", framed(&app, |f| f.right)),
        ("bottom dock", framed(&app, |f| f.bottom)),
        ("workspace strip", framed(&app, |f| f.door_strip)),
    ] {
        assert!(!hidden(&app, entity), "the {what} stays: it is the work, not the chrome");
    }

    bands_chord(&mut app);

    assert!(!app.world().resource::<ShellView>().bands_hidden, "the second press is Work");
    assert_eq!(state_rects(&mut app), work_rects, "Work's rects come back exactly");
    assert!((viewport(&app).y - work_viewport.y).abs() <= SLACK_PX, "and the viewport is the height it was");
    for (what, entity) in [("menu bar", menu), ("chrome bar", framed(&app, |f| f.chrome_bar)), ("toolbar", toolbar), ("status band", framed(&app, |f| f.status))] {
        assert!(!hidden(&app, entity), "the {what} is back");
    }
}

/// **Look entered from the bands scope and left again is Work**, not the bands: the deeper scope gives back the
/// layout the person started from.
#[test]
fn look_from_the_bands_is_work_when_it_ends() {
    let mut app = editor("bands_then_look");
    let work_rects = state_rects(&mut app);

    bands_chord(&mut app);
    assert!(app.world().resource::<ShellView>().bands_hidden);
    zen_chord(&mut app);
    let view = *app.world().resource::<ShellView>();
    assert!(view.zen && !view.bands_hidden, "the zen chord is Look, from any scope: {view:?}");

    zen_chord(&mut app);

    assert!(!app.world().resource::<ShellView>().zen, "the second press ends Look");
    assert_eq!(state_rects(&mut app), work_rects, "and the shell is Work's, not the bands scope's");
}

/// **The bands chord reaches the window while a terminal holds the keys**, and the terminal never gets it as
/// bytes: the same rule `Cmd+B` and Zen mode have (#667).
#[test]
fn the_shell_keeps_the_bands_chord_from_the_terminal() {
    let root = fixtures::Fixture::new(&format!("bands_terminal_{}", std::process::id())).descriptor("floor", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app.world_mut().resource_mut::<Terminal>().set_placement(TerminalPlacement::Quarter);
    app.world_mut().resource_mut::<TerminalFocus>().take();
    frames(&mut app, 6);
    assert!(app.world().resource::<TerminalFocus>().holds(), "the terminal holds the keys to begin with");

    assert!(chords::SKIPPED_BY_THE_SHELL.contains(&Fixed::ShellBands), "the bands chord is on the skip list every terminal keeps");
    assert!(!chords::reaches_the_shell(Fixed::ShellBands), "so a terminal hands it back to the window");

    bands_chord(&mut app);

    assert!(
        app.world().resource::<ShellView>().bands_hidden,
        "the chord folded the bands with a terminal holding the keys, rather than being sent to the shell as bytes"
    );
}
