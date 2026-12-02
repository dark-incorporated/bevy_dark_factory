//! **`bar_h` and `divider_w` follow the style file live, with no respawn** (UX-35, #756).
//!
//! Both were read once at spawn, so a person who edited them in `style.yaml` saw every colour and type size change at
//! once and the bands stayed 26 px until a workspace switch, the only thing that respawns the door, at 205 to 275 ms
//! (`docs/loop/iterations/2026-11-27-review.md:106`). The editor's own principle P3 says a file change shows in the UI
//! live, and Linear's small token set regenerates the whole theme when one changes (web
//! `c9b8c0271cc1dfb943cb54f3f438b68a`).
//!
//! What this file holds down:
//!
//! 1. **A `bar_h` written to the person's layer is the height the chrome bar and the status band stand at**, within the
//!    index wait, with the `Frame` entity and the whole scene's entity count unchanged — no respawn — and
//!    `blueprint/state`'s `rects.art_share` equal to the share the frame's own nodes now measure.
//! 2. **The same for `divider_w`**: the shell split's `SplitThickness` is the file's number and the drawn divider is
//!    that wide, with the frame and the scene unchanged.
//! 3. **`bottom_dock_h` still asks for a rebuild**: a measure a panel reads where it is spawned is not one of these two,
//!    and the existing `the_style_sheet_reloads_live::a_layout_measure_asks_for_a_rebuild_and_a_type_size_does_not`
//!    keeps holding that, untouched.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use serde_json::{Value, json};

use bevy_dark_factory::chrome::Frame;
use bevy_dark_factory::live::EditorReloads;
use bevy_dark_factory::style;
use blueprint_model::live::Outcome;
use bevy_gooey::GooeySkin;

use crate::fixtures;
use crate::settle_support;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// The window every size here is measured at: the issue's own.
const WINDOW: (u32, u32) = (1600, 1000);

/// **A bar tall enough that the change cannot be a rounding**: 40 px against the shipped 26.
const WIDE_BAR_H: f32 = 40.0;

/// **A seam half again the shipped 12**: 18 px, so the divider's own width moves by six.
const WIDE_DIVIDER_W: f32 = 18.0;

/// Layout rounds to whole device pixels; two measurements of one number may differ by this.
const SLACK_PX: f32 = 0.6;

struct Editor {
    app: App,
    user_style: PathBuf,
}

fn editor(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = root.join("checkout");
    let style_dir = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style_dir).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n").expect("a manifest");
    std::fs::write(style_dir.join("editor.yaml"), include_str!("../src/style/editor.yaml")).expect("the base sheet");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let user_style = config.join("style.yaml");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.insert_resource(style::UserStyleFile(user_style.clone()));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<bevy_dark_factory::workspace::Workspace>().id(), "map", "the issue's workspace");
    Editor { app, user_style }
}

fn until(app: &mut App, what: &str, done: impl FnMut(&mut App) -> bool) {
    assert!(pump_until(app, SHOWN_WITHIN, done).is_some(), "never saw: {what}");
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// A node's laid-out height in logical px.
fn height_of(app: &App, entity: Entity) -> f32 {
    app.world().get::<ComputedNode>(entity).map_or(0.0, |n| n.size().y * n.inverse_scale_factor())
}

/// **Every entity in the world**, so a respawn is a number rather than a belief: a door rebuild despawns the frame and
/// its panels and spawns them again.
fn scene(app: &App) -> (Entity, u32) {
    let frame = app.world().resource::<Frame>();
    (frame.root, app.world().entities().len())
}

/// The art's share, measured from the frame's own two nodes: the viewport's area over the root's.
fn measured_share(app: &App) -> f32 {
    let frame = app.world().resource::<Frame>();
    let (viewport, window) = (app.world().get::<ComputedNode>(frame.viewport), app.world().get::<ComputedNode>(frame.root));
    let (Some(viewport), Some(window)) = (viewport, window) else { return 0.0 };
    let (v, w) = (viewport.size() * viewport.inverse_scale_factor(), window.size() * window.inverse_scale_factor());
    if w.x * w.y <= 0.0 {
        return 0.0;
    }
    v.x * v.y / (w.x * w.y)
}

/// **The shell split's thickness as it stands**, and the drawn divider's width.
fn split_thickness(app: &mut App) -> f32 {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&bevy_gooey::SplitThickness, With<bevy_dark_factory::chrome::ShellSplit>>();
    query.iter(world).next().map_or(0.0, |t| t.0)
}

fn drawn_divider(app: &mut App) -> f32 {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&ComputedNode, With<bevy_gooey::SplitDivider>>();
    query.iter(world).map(|n| n.size().x * n.inverse_scale_factor()).fold(0.0, f32::max)
}

fn applied(app: &App, file: &str) -> bool {
    app.world().resource::<EditorReloads>().kinds().iter().any(|k| k.kind == style::KIND && k.file.ends_with(file) && k.outcome == Outcome::Applied)
}

/// **A `bar_h` written to the person's layer is the height the bands stand at, with no respawn.**
#[test]
fn a_bar_h_in_the_persons_layer_is_the_bands_height_with_no_respawn() {
    let mut editor = editor("bars_live_bar_h");
    let frame = editor.app.world().resource::<Frame>();
    let (bar, status) = (frame.chrome_bar, frame.status);
    assert!((height_of(&editor.app, bar) - style::metrics().layout.bar_h).abs() < SLACK_PX, "the shipped bar is the sheet's");
    let before = scene(&editor.app);

    std::fs::write(&editor.user_style, format!("version: 1\nmetrics: {{layout: {{bar_h: {WIDE_BAR_H}}}}}\n")).expect("a layer");
    until(&mut editor.app, "the bar measure applied", |_| style::metrics().layout.bar_h == WIDE_BAR_H);
    until(&mut editor.app, "the chrome bar and the status band drawn at the layer's height", |app| {
        (height_of(app, bar) - WIDE_BAR_H).abs() < SLACK_PX && (height_of(app, status) - WIDE_BAR_H).abs() < SLACK_PX
    });
    settle_support::settle(&mut editor.app);
    assert!(applied(&editor.app, "style.yaml"), "and the layer is `applied`, not refused");

    assert_eq!(
        (height_of(&editor.app, bar), height_of(&editor.app, status)),
        (WIDE_BAR_H, WIDE_BAR_H),
        "**the chrome bar and the status band are both the file's `bar_h`**"
    );
    let after = scene(&editor.app);
    assert_eq!(after, before, "**the `Frame` entity and every entity in the scene are the same ones**: no respawn");
    assert_eq!(editor.app.world().resource::<GooeySkin>().gap, style::compiled_default().skin.gap, "and no other skin value moved");

    // **The art's share is what the frame now measures**: the bands took 28 more px in all, and the state answer
    // follows the layout rather than a cached number.
    let measured = measured_share(&editor.app);
    let stated = call(&mut editor.app, "blueprint/state", json!({}))["rects"]["art_share"].as_f64().unwrap_or(0.0) as f32;
    assert!(
        (measured - stated).abs() < 0.001,
        "**`rects.art_share` is the share the laid-out frame measures** ({measured:.4} measured, {stated:.4} stated)"
    );
}

/// **A `divider_w` written to the person's layer is the seam the split draws, with no respawn.**
#[test]
fn a_divider_w_in_the_persons_layer_is_the_seams_width_with_no_respawn() {
    let mut editor = editor("bars_live_divider_w");
    assert!((split_thickness(&mut editor.app) - style::metrics().layout.divider_w).abs() < SLACK_PX, "the shipped seam is the sheet's");
    let before = scene(&editor.app);

    std::fs::write(&editor.user_style, format!("version: 1\nmetrics: {{layout: {{divider_w: {WIDE_DIVIDER_W}}}}}\n")).expect("a layer");
    until(&mut editor.app, "the divider measure applied", |_| style::metrics().layout.divider_w == WIDE_DIVIDER_W);
    until(&mut editor.app, "the split's thickness and its drawn divider at the layer's width", |app| {
        (split_thickness(app) - WIDE_DIVIDER_W).abs() < SLACK_PX && (drawn_divider(app) - WIDE_DIVIDER_W).abs() < SLACK_PX
    });
    settle_support::settle(&mut editor.app);
    assert!(applied(&editor.app, "style.yaml"), "and the layer is `applied`, not refused");

    assert!(
        (split_thickness(&mut editor.app) - WIDE_DIVIDER_W).abs() < SLACK_PX,
        "**the shell split carries the file's `divider_w`**"
    );
    assert!(
        (drawn_divider(&mut editor.app) - WIDE_DIVIDER_W).abs() < SLACK_PX,
        "**and the divider is that wide on screen**, not gooey's 24 px target"
    );
    let after = scene(&editor.app);
    assert_eq!(after, before, "**the `Frame` entity and every entity in the scene are the same ones**: no respawn");
}
