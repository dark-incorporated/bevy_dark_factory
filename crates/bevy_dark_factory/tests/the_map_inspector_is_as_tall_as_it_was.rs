//! **The Map's INSPECTOR scrolls over exactly the content it scrolled over before its blocks were views** (#786, HC-19, HC-31).
//!
//! A scroll thumb is the viewport over the content, so a block that stands in a different place, or a row that measures taller than it is laid out, moves
//! the thumb of a panel whose every visible pixel is the same. The content's height is what this file pins, for the empty selection and for a selected
//! piece, as `ComputedNode::content_size` of the INSPECTOR's scroll area.
//!
//! **Measured on main (`8bb62705`, 2026-12-05 07:28)**, the editor stepped on the Map at the capture's window (2560 x 1406 physical px, `UiScale` 2.4), in UI
//! px (`content_size` times `inverse_scale_factor`), with the project below: the project lists `bevy_carnage` (a family block that is its settings file's
//! text) and holds two compositions whose names are longer than the panel's rows are wide. The compositions' rows measure taller than they are laid out
//! (a name a letter wide, one letter a line), so what stands **after** the COMPOSITIONS covers the overhang and what stands **last** is scrolled over it:
//! main has the family block last, and a build that put the block at the head of the pane grew the content by the overhang (33.33 UI px here, for names of
//! 12 and 4 letters: 1014.67 against 981.33 with nothing selected, 1248.67 against 1215.33 with the chair selected).

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy::window::{PrimaryWindow, Window, WindowResolution};
use bevy_dark_factory::editor::{lock_on_placement, MapControlsPane};
use bevy_dark_factory::harness;
use bevy_dark_factory::selection::Selection;
use bevy_dark_factory::tiles::Mode;

use crate::fixtures;

/// The capture's window, physical px (1088 x 703 logical at the display's 2x), and its interface scale.
const CAPTURE_SURFACE: (u32, u32) = (2560, 1406);
const CAPTURE_UI_SCALE: f32 = 2.4;
/// Frames the editor is stepped for before and after the selection, each with a short real pause: the Map's lists look at their files twice a second.
const SETTLE_FRAMES: usize = 60;
const FRAME_PAUSE_MS: u64 = 50;
/// A layout's rounding, UI px.
const SLACK_PX: f32 = 0.5;

/// **What main's INSPECTOR scrolled over with nothing selected**, UI px.
const CONTENT_EMPTY_PX: f32 = 981.3334;
/// **What main's INSPECTOR scrolled over with the chair selected** (the pose block above the sections), UI px.
const CONTENT_SELECTED_PX: f32 = 1215.3334;

/// The chair's name, the one placement the selected case locks.
const SELECTED_PIECE: &str = "chair";

fn editor(tag: &str, select: bool) -> App {
    let root = fixtures::Fixture::new(&format!("inspector_height_{tag}_{}", std::process::id()))
        .descriptor("site/chair", "alpha")
        .descriptor("site/table", "alpha")
        .place_as(SELECTED_PIECE, "site/chair", (2.0, 2.0))
        .place_as("table", "site/table", (2.0, 0.0))
        .composition("reading_nook", &[("a", "site/chair", (0.0, 0.0)), ("b", "site/table", (1.0, 0.0))])
        .composition("hall", &[("a", "site/chair", (0.0, 0.0)), ("b", "site/table", (2.0, 0.0))])
        .build("m");
    std::fs::create_dir_all(root.join("family")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(root.join("family.yaml"), "{version: 1, crates: [\"bevy_carnage\"]}").unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(root.join("family/bevy_carnage.yaml"), "{trauma_per_wound: 0.4, hitstop_seconds: 0.055}").unwrap_or_else(|e| panic!("{e}"));
    let mut app = harness::build_headless_at(&root, "m", None, Mode::Map).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().spawn((Window { resolution: WindowResolution::new(CAPTURE_SURFACE.0, CAPTURE_SURFACE.1), ..default() }, PrimaryWindow));
    harness::resize_surface(&mut app, CAPTURE_SURFACE.0, CAPTURE_SURFACE.1).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().resource_mut::<UiScale>().0 = CAPTURE_UI_SCALE;
    let step = |app: &mut App| {
        for _ in 0..SETTLE_FRAMES {
            std::thread::sleep(std::time::Duration::from_millis(FRAME_PAUSE_MS));
            app.update();
        }
    };
    step(&mut app);
    if select {
        assert!(lock_on_placement(app.world_mut(), SELECTED_PIECE), "the chair locks");
        app.update();
        app.world_mut().resource_mut::<Selection>().set(vec![SELECTED_PIECE.to_owned()]);
        step(&mut app);
    }
    app
}

/// The INSPECTOR's content height, UI px.
fn content_px(app: &mut App) -> f32 {
    let world = app.world_mut();
    let mut panes = world.query_filtered::<&ComputedNode, With<MapControlsPane>>();
    let pane = panes.single(world).expect("the Map has one INSPECTOR scroll area");
    pane.content_size().y * pane.inverse_scale_factor()
}

#[test]
fn the_inspector_with_nothing_selected_scrolls_over_what_it_did() {
    let mut app = editor("empty", false);
    let content = content_px(&mut app);
    assert!((content - CONTENT_EMPTY_PX).abs() <= SLACK_PX, "the INSPECTOR's content is {content} UI px tall with nothing selected; main's is {CONTENT_EMPTY_PX}");
}

#[test]
fn the_inspector_with_a_piece_selected_scrolls_over_what_it_did() {
    let mut app = editor("selected", true);
    let content = content_px(&mut app);
    assert!((content - CONTENT_SELECTED_PX).abs() <= SLACK_PX, "the INSPECTOR's content is {content} UI px tall with the chair selected; main's is {CONTENT_SELECTED_PX}");
}
