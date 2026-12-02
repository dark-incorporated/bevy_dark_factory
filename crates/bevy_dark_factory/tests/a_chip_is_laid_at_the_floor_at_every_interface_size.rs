//! **A chip the layout actually draws is at the floor at an interface size that rounds badly, and at the design's own** (#731).
//!
//! The arithmetic is proved in `the_sweep_of_layout_scales_keeps_the_floor`; this is the same floor read off a
//! running editor, because a swept number that the layout never applies is worth nothing. Two interface sizes:
//!
//! - **`s = 0.64`**, which is the band where asking `floor + 1` logical px laid 23.46 px — the case the lane's
//!   first fix got wrong. `24 * 0.64 = 15.36`, so the floor asks 16 device px, `16 / 0.64 = 25.0` logical px.
//! - **the design's own**, `s = 1.2`: `24 * 1.2 = 28.8`, 29 device px, `29 / 1.2 = 24.1667` logical px.
//!
//! `s` is the layout scale: the interface size the settings state, times the design's `metrics.layout.ui_scale`
//! (1.2), times the window's scale factor — pinned to 1.0 here so the interface size sets `s` directly.

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy_dark_factory::harness;

use crate::fixtures;
use crate::settle_support;

/// The window every case is measured in: wide enough that the interface size is not limited by the window.
const WIDE: (u32, u32) = (1600, 1000);

/// The window's own scale factor, pinned so `s` is the interface size times the design's density alone.
const DISPLAY_FACTOR: f32 = 1.0;

/// **How far under the floor a laid height may read and still be the floor**, logical px: a node's height and
/// its parent's are two roundings of one number, and the floor's own `f32` carries a hair.
const FLOOR_SLACK_PX: f32 = 0.05;

/// **The interface sizes measured, and the layout scale each is expected to produce** (interface size x the
/// design's `ui_scale`, 1.2, x [`DISPLAY_FACTOR`]). The first is the band where `floor + 1` laid 23.46 px; the
/// second is the design's own.
const SIZES: [(f32, f32); 2] = [(0.5333, 0.64), (1.0, 1.2)];

/// A project opened at [`WIDE`], at the display factor, with `interface_scale` written to the user's settings.
fn editor(tag: &str, interface_scale: f32) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or(&root)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&user, format!("version: 1\ninterface_scale: {interface_scale}\n")).unwrap_or_else(|e| panic!("{e}"));
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(user));
    let window = app
        .world_mut()
        .spawn((Window { resolution: WindowResolution::new(WIDE.0, WIDE.1), ..default() }, PrimaryWindow))
        .id();
    app.world_mut()
        .get_mut::<Window>(window)
        .expect("the window just spawned")
        .resolution
        .set_scale_factor_override(Some(DISPLAY_FACTOR));
    harness::resize_surface(&mut app, WIDE.0, WIDE.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app
}

/// **Every chip the status band draws, and the layout scale each was laid at**, logical px.
fn the_bands_chips(app: &mut App) -> Vec<(f32, f32)> {
    let world = app.world_mut();
    let band = world.resource::<bevy_dark_factory::chrome::Frame>().status;
    let parent_of: std::collections::BTreeMap<Entity, Entity> =
        world.query::<(Entity, &ChildOf)>().iter(world).map(|(c, p)| (c, p.parent())).collect();
    let chips: Vec<Entity> = world
        .query_filtered::<(Entity, &bevy_gooey::Role), With<bevy_dark_factory::chrome::RowRest>>()
        .iter(world)
        .filter(|(_, role)| **role == bevy_gooey::Role::Chip)
        .map(|(e, _)| e)
        .filter(|e| {
            let mut cur = *e;
            for _ in 0..64 {
                if cur == band {
                    return true;
                }
                match parent_of.get(&cur) {
                    Some(parent) => cur = *parent,
                    None => return false,
                }
            }
            false
        })
        .collect();
    chips
        .into_iter()
        .filter_map(|e| {
            let node = *world.get::<ComputedNode>(e)?;
            (node.size().y > 0.0).then(|| (node.size().y * node.inverse_scale_factor(), node.inverse_scale_factor().recip()))
        })
        .collect()
}

/// **A chip lays at the floor at `s = 0.64` and at the design's own `s = 1.2`.**
#[test]
fn a_chip_is_laid_at_the_floor_at_every_interface_size() {
    let floor = bevy_dark_factory::style::target_px();
    for (interface_scale, expected_scale) in SIZES {
        let mut app = editor("chip_laid", interface_scale);
        let chips = the_bands_chips(&mut app);
        assert!(!chips.is_empty(), "the status band drew no chip at interface size {interface_scale}, so this rule checks nothing");
        let mut scales: Vec<f32> = chips.iter().map(|(_, scale)| *scale).collect();
        scales.sort_by(f32::total_cmp);
        let scale = scales[0];
        assert!(
            (scale - expected_scale).abs() < 0.01,
            "interface size {interface_scale} should be laid at s = {expected_scale}, and the chips read s = {scale}"
        );
        let ask = bevy_dark_factory::style::target_floor_at(scale);
        for (height, _) in &chips {
            assert!(
                *height >= floor - FLOOR_SLACK_PX,
                "a chip is {height} px tall at interface size {interface_scale} (s = {scale}, ask {ask}): under the {floor} px floor"
            );
            assert!(
                *height <= ask + 1.0 / scale + FLOOR_SLACK_PX,
                "a chip is {height} px tall at interface size {interface_scale} (s = {scale}), more than the {ask} px it is asked: the floor grew"
            );
        }
        drop(app);
    }
}
