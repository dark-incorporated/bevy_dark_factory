//! **A committed press lands the shell in its own frame** (UX-27, #748).
//!
//! Look folds the shell in the press frame, but the way back took 18 to 29 frames: the bars returned at once and
//! the left pane glided in on gooey's 0.3 s spring, with the `Art NN%` label counting up through shares the editor
//! never rests at. A committed stroke is not a drag: an animation after one cost 19 s and 18% of completion time in
//! a measured study (Declé et al. 2009, 10.1145/1613858.1613899), and reduced motion already lands a press in its
//! own frame.
//!
//! So a press on `shell.zen` or on the `Art NN%` chip sets the split's fraction and floor **without** a
//! `SplitGlide`. What keeps its slide is what is not a committed press on the shell's scope: `Cmd+B` (the left panel
//! alone, pinned by `the_left_dock_slides_and_peeks_under_the_pointer`), a drag on the divider, the peek under the
//! pointer and a person's Enter on the divider.
//!
//! The headless harness runs with motion off, so this file turns it back on and steps a clock it sets: a frame is a
//! known 1/60 s. **The rect is read in the press frame itself** — the update the click's release or the chord's key
//! up was made in — and compared with the rect the shell settles at, so a press that glided there reads as the
//! difference it is.

use std::time::Duration;

use bevy::camera::{ImageRenderTarget, NormalizedRenderTarget};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_dark_factory::chrome::{ShellSplit, ViewportSlot};
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_gooey::{MotionSettings, Role, SplitGlide, SplitMin};

use crate::fixtures;

/// One frame of the test clock, seconds.
const FRAME: f32 = 1.0 / 60.0;
/// The window every rect here is measured at, physical texels (the art-share test's own size).
const WINDOW: (u32, u32) = (1600, 1000);
/// Frames that settle any glide of this file on the clock above (the spring takes a quarter of a second).
const SETTLE_FRAMES: usize = 90;
/// How far a drag moves the divider, logical px: enough that the fraction changes measurably.
const DRAG_PX: f32 = 60.0;
/// A frame's slack in a laid-out rect, logical px: layout is physical and rounds to whole device pixels.
const SLACK_PX: f32 = 2.0;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    for _ in 0..8 {
        app.update();
    }
    // The motion back on, as a person has it: the glide this file is about exists only with it, and the harness
    // starts with it off so every other test reads a result in the frame it is made.
    app.insert_resource(MotionSettings::default());
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    app
}

/// A laid-out box, logical px: its two corners.
fn rect(app: &App, entity: Entity) -> Rect {
    let node = app.world().get::<ComputedNode>(entity).expect("laid out");
    let at = app.world().get::<UiGlobalTransform>(entity).expect("placed").translation * node.inverse_scale_factor();
    let half = node.size() * node.inverse_scale_factor() * 0.5;
    Rect::from_corners(at - half, at + half)
}

fn split(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<ShellSplit>>().single(world).expect("one shell split")
}

fn viewport(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<ViewportSlot>>().single(world).expect("one viewport")
}

fn art_chip(app: &mut App) -> Entity {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<ArtShare>>().iter(world).collect();
    assert_eq!(found.len(), 1, "one `Art` control, and it is {found:?}");
    found[0]
}

/// The centre of a node in the physical px the injected pointer is in.
fn centre(app: &App, entity: Entity) -> Vec2 {
    app.world().get::<UiGlobalTransform>(entity).expect("placed").translation
}

/// A pointer action on the surface the editor draws into, one update per action.
fn pointer(app: &mut App, at: Vec2, action: PointerAction) {
    let handle = app.world().get_resource::<bevy_dark_factory::surface::Surface>().map(|s| s.image.clone()).unwrap_or_default();
    let location = Location { target: NormalizedRenderTarget::Image(ImageRenderTarget { handle, scale_factor: 1.0 }), position: at };
    app.world_mut().write_message(PointerInput::new(PointerId::Mouse, location, action));
    app.update();
}

/// **A press on the chip, and the frame it was made in**: move, press, release. The release is the click, so its
/// update is the press frame and it is returned without settling.
fn click_the_chip(app: &mut App) {
    let chip = art_chip(app);
    let at = centre(app, chip);
    pointer(app, at, PointerAction::Move { delta: Vec2::ZERO });
    pointer(app, at, PointerAction::Press(PointerButton::Primary));
    pointer(app, at, PointerAction::Release(PointerButton::Primary));
}

/// **The Zen chord, pressed and let go**: a frame down, a frame up, so the key-up's update is the press frame.
fn press_the_zen_chord(app: &mut App) {
    // **The chord as `chords.rs` spells it**: `primary_shift(KeyM)` is Command+Shift+M, so Shift held as
    // well as the platform's modifier. `Shortcut::just_pressed` asks for exactly its modifiers, so a press
    // without Shift is not the chord at all.
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in [bevy_dark_factory::keys::MOD_KEYS[0], bevy_dark_factory::keys::SHIFT_KEYS[0], KeyCode::KeyM] {
            let logical_key = if key == KeyCode::KeyM { Key::Character("m".into()) } else { Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified) };
            app.world_mut().write_message(KeyboardInput { key_code: key, logical_key, state, text: None, repeat: false, window: Entity::PLACEHOLDER });
        }
        app.update();
    }
}

fn settle(app: &mut App) {
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

fn dump(app: &mut App, shell_split: Entity, when: &str) {
    let kids: Vec<Entity> = app.world().get::<Children>(shell_split).expect("children").iter().collect();
    let roles: Vec<String> = kids.iter().map(|k| format!("{:?}/{:?}", app.world().get::<Role>(*k), app.world().get::<Node>(*k).map(|n| n.display))).collect();
    let f = app.world().resource::<bevy_dark_factory::chrome::Frame>();
    let (bottom, viewport) = (f.bottom, f.viewport);
    eprintln!("D {when} split={:?} kids={roles:?} split_rect={:?} pane0={:?} pane1={:?} dock={:?} dock_rect={:?} view={:?}",
        when,
        rect(app, shell_split),
        kids.first().map(|k| rect(app, *k)),
        kids.last().map(|k| rect(app, *k)),
        app.world().get::<Node>(bottom).map(|n| n.display),
        rect(app, bottom),
        rect(app, viewport));
}

fn close(a: Rect, b: Rect) -> bool {
    (a.min - b.min).abs().max_element() <= SLACK_PX && (a.max - b.max).abs().max_element() <= SLACK_PX
}

/// **One door's two presses**: Look lands in the press frame, and Work comes back in the press frame, whichever
/// door was used. Settles after each press, so the rect a press is held to is the one the shell rests at.
fn one_frame_both_ways(app: &mut App, press: fn(&mut App), door: &str) {
    let view = viewport(app);
    let work = rect(app, view);
    let root = app.world().resource::<bevy_dark_factory::chrome::Frame>().root;
    let body = app.world().resource::<bevy_dark_factory::chrome::Frame>().body;
    eprintln!("PROBE root={:?} body={:?} work={:?}", rect(app, root), rect(app, body), work);
    assert!(!app.world().resource::<ShellView>().zen, "{door}: the editor opens in Work");

    press(app);

    assert!(app.world().resource::<ShellView>().zen, "{door}: the press is Look");
    let shell_split = split(app);
    eprintln!("PROBE {door} look press: glide={} frac={:?} min={:?} saved={} rect={:?}",
        app.world().get::<SplitGlide>(shell_split).is_some(),
        app.world().get::<bevy_gooey::SplitFraction>(shell_split),
        app.world().get::<SplitMin>(shell_split),
        app.world().get::<bevy_gooey::SplitSaved>(shell_split).is_some(),
        rect(app, view));
    eprintln!("PROBE look press root={:?} body={:?}", rect(app, root), rect(app, body));
    dump(app, shell_split, "look press");
    assert!(!app.world().get::<SplitGlide>(shell_split).is_some(), "{door}: Look left a glide to run, so the shell is still moving in the press frame");
    let look_at_press = rect(app, view);
    settle(app);
    let look = rect(app, view);
    eprintln!("PROBE look settled root={:?} body={:?} view={:?}", rect(app, root), rect(app, body), look);
    assert!(close(look_at_press, look), "{door}: Look lands in the press frame: the viewport is {look_at_press:?} there and {look:?} once settled");

    press(app);

    eprintln!("PROBE {door} look settled: glide={} frac={:?} min={:?} rect={:?}",
        app.world().get::<SplitGlide>(shell_split).is_some(),
        app.world().get::<bevy_gooey::SplitFraction>(shell_split),
        app.world().get::<SplitMin>(shell_split),
        rect(app, view));
    assert!(!app.world().resource::<ShellView>().zen, "{door}: the second press is Work");
    assert!(!app.world().get::<SplitGlide>(shell_split).is_some(), "{door}: the way back left a glide to run (min {:?}), so the shell is still moving in the press frame", app.world().get::<SplitMin>(shell_split));
    let work_at_press = rect(app, view);
    eprintln!("PROBE {door} work press: glide={} frac={:?} min={:?} saved={} rect={:?}",
        app.world().get::<SplitGlide>(shell_split).is_some(),
        app.world().get::<bevy_gooey::SplitFraction>(shell_split),
        app.world().get::<SplitMin>(shell_split),
        app.world().get::<bevy_gooey::SplitSaved>(shell_split).is_some(),
        work_at_press);
    settle(app);
    let back = rect(app, view);
    eprintln!("PROBE {door} work settled: glide={} frac={:?} min={:?} rect={:?} work={:?}",
        app.world().get::<SplitGlide>(shell_split).is_some(),
        app.world().get::<bevy_gooey::SplitFraction>(shell_split),
        app.world().get::<SplitMin>(shell_split),
        back, work);
    assert!(close(back, work), "{door}: Work settles where it was: {back:?} against {work:?}");
    assert!(close(work_at_press, back), "{door}: Work lands in the press frame: the viewport is {work_at_press:?} there and {back:?} once settled");
}

/// **The chip gives Look and Work in the frame each was pressed** (#748's first acceptance item).
#[test]
fn the_art_chip_gives_look_and_work_in_one_frame() {
    let mut app = editor("look_one_frame_chip");
    one_frame_both_ways(&mut app, click_the_chip, "the chip");
}

/// **The chord is the same press**, so it lands in its own frame too.
#[test]
fn the_zen_chord_gives_look_and_work_in_one_frame() {
    let mut app = editor("look_one_frame_chord");
    one_frame_both_ways(&mut app, press_the_zen_chord, "the chord");
}

/// **The person's own hand on the divider is untouched** (#748's second item): only a committed press on the
/// shell's scope lands in its frame; a drag moves the pane by the pointer's distance in the drag's own frame, the
/// way it did before, and the shell's scope does not move.
///
/// **What gooey does with a drag is not what it does with a collapse, and this reads the truth of it**: `SplitGlide`
/// is made only by `slide_split` (a collapse or a restore — `bevy_gooey`'s `split.rs`, the one
/// `SplitGlide::new`), while the drag writes `SplitFraction` straight from the pointer (`divider_on_drag`). So the
/// drag's own check is the one that matters here — the fraction and the laid-out pane moved in the frame the
/// pointer moved, with no glide in the way — rather than a glide the crate never made for it. The issue's wording
/// ("a drag still creates a `SplitGlide`") is the one thing it gets wrong about the crate; recorded as an assumed
/// decision in the result file.
#[test]
fn a_drag_on_the_divider_still_moves_the_pane() {
    let mut app = editor("look_one_frame_drag");
    let shell_split = split(&mut app);
    let kids: Vec<Entity> = app.world().get::<Children>(shell_split).expect("children").iter().collect();
    let divider = kids.iter().copied().find(|kid| app.world().get::<Role>(*kid) == Some(&Role::SplitDivider)).expect("a divider");
    let pane = kids.iter().copied().find(|kid| app.world().get::<Role>(*kid) == Some(&Role::SplitPane)).expect("the pane");
    let at = centre(&app, divider);
    let before = (app.world().get::<bevy_gooey::SplitFraction>(shell_split).expect("a fraction").0, rect(&app, pane).width());

    pointer(&mut app, at, PointerAction::Move { delta: Vec2::ZERO });
    pointer(&mut app, at, PointerAction::Press(PointerButton::Primary));
    pointer(&mut app, at + Vec2::new(DRAG_PX, 0.0), PointerAction::Move { delta: Vec2::new(DRAG_PX, 0.0) });

    let after = (app.world().get::<bevy_gooey::SplitFraction>(shell_split).expect("a fraction").0, rect(&app, pane).width());
    assert!(!app.world().resource::<ShellView>().zen, "a drag is not a press on the scope");
    assert!(after.0 > before.0 + 0.01, "the pointer's own drag moves the split's fraction: {before:?} to {after:?}");
    assert!(after.1 > before.1 + DRAG_PX * 0.5, "and the pane followed it in the drag's frame: {before:?} to {after:?}");
    assert!(app.world().get::<SplitGlide>(shell_split).is_none(), "the drag is the pointer's, so the split is where it was put and nothing is left gliding after it");
}
