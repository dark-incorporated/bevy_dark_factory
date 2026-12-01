//! **The pill's box is tested in the viewport slot's own space, and the note's help example is a call
//! the reader accepts** (verifier review, 2026-11-30).
//!
//! 1. **One space, or the test is wrong by the dock's width.** `place_note_markers` builds the pill's
//!    position in *UI logical pixels from the viewport slot's origin*, then compared that box with
//!    `Camera::logical_viewport_rect()`, which is the *window's* rect and whose min is the slot's corner
//!    once the Inspector is docked. A note in the slot's left `rect.min.x` band or its top `rect.min.y`
//!    band was hidden as "outside" — a live note no person can see, the defect the pill exists to fix —
//!    and a second pill pushed just past the right edge by less than `rect.min.x` was not caught.
//! 2. **The help's example.** With no top-level `required`, `blueprint_list_operations operation=`
//!    reported every `note_widen` parameter as optional and built `{}` as its example, which the reader
//!    refuses. The schema's `required` is the ordinary call's now, so the example names `id` and
//!    `pieces`.
//!
//! The numbers here are the viewport's own, read from the camera after the dock is laid out: the test
//! asserts its fixture is the case at issue (`rect.min.x > 0` and `rect.min.y > 0`) before it asserts
//! anything about a pill.

use bevy::prelude::*;
use bevy_dark_factory::ops::{self, Applied, Ctx};
use bevy_dark_factory::note_card::NotePill;
use bevy_dark_factory::ops_help;
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::view::{MainCamera, Rig};

use crate::fixtures;

/// **The least a pill may be**, logical px: WCAG 2.2 SC 2.5.8's target, and the number its box is
/// measured by (`note_card::PILL_PX`).
const PILL_PX: f32 = 24.0;

/// **How far inside the slot's edge a note is put**, logical pixels: the box's own half plus a margin a
/// person can see, and **well inside the band `rect.min` would have hidden** (the dock is 259 px wide at
/// this window), so the case at issue is the one measured.
const NEAR_THE_EDGE_PX: f32 = PILL_PX * 0.5 + 2.0;

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_space_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    bevy_dark_factory::harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..16 {
        app.update();
    }
    app
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, params: serde_json::Value) -> serde_json::Value {
    match ops::dispatch(ctx, op, &params) {
        Ok(Applied::Done { outcome, .. }) => serde_json::to_value(&outcome).unwrap_or_default(),
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// A note on the wall, in the notes file.
fn a_note(app: &mut App) {
    let mut c = ctx(app);
    run(
        &mut c,
        "note_add",
        serde_json::json!({
            "anchors": [{"subject": {"placement": "site/wall@0"}, "role": "change"}],
            "text": "make the wall taller",
        }),
    );
    run(&mut c, "note_send", serde_json::json!({}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
}

fn visible(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut q = world.query::<(&NotePill, &Visibility)>();
    q.iter(world).any(|(_, v)| *v != Visibility::Hidden)
}

/// **The pill's box is tested against the slot, not the window.** A note is put 10 px inside the
/// viewport slot's left edge and then 10 px inside its top edge, with the Inspector docked; both keep a
/// visible pill. The same note a slot-width outside hides.
#[test]
fn a_note_in_the_band_the_dock_offsets_keeps_its_pill() {
    let root = root("edges");
    let mut app = editor(&root);
    a_note(&mut app);
    for _ in 0..8 {
        app.update();
    }

    // **The fixture is the case at issue**: the Map's viewport starts at a corner, not the origin.
    let rect = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Camera, With<MainCamera>>();
        let cam = q.iter(world).next().expect("a camera");
        cam.logical_viewport_rect().expect("the camera has a viewport")
    };
    let scale = app.world().resource::<bevy::ui::UiScale>().0.max(f32::EPSILON);
    let slot_px = rect.size() / scale;
    assert!(
        rect.min.x > 1.0 && rect.min.y > 1.0,
        "the fixture is the case at issue: the viewport's min is not the origin (it is {rect:?})"
    );
    assert!(slot_px.x > 4.0 * NEAR_THE_EDGE_PX && slot_px.y > 4.0 * NEAR_THE_EDGE_PX, "the slot is roomy: {slot_px:?}");

    // **A note in the near half of the slot, then of its top**: the rig's focus moves so the wall projects
    // there. `world_to_viewport` answers in the window's own pixels, so the target is the slot's corner
    // plus the margin a person sees.
    let wall = {
        let open = app.world().resource::<OpenMap>();
        let placed = open.map.placements.iter().find(|p| p.id == "site/wall@0").expect("the fixture places the wall").at;
        Vec3::new(open.map.origin.0 + placed.0, open.map.origin.1 + 0.25, open.map.origin.2 + placed.1)
    };
    // **Where the wall lands now**, in the slot's own pixels: `world_to_viewport` answers in the
    // window's, so the slot's corner comes off and the scale divides.
    let slot_px_of = |app: &mut App, at: Vec3| -> Vec2 {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>();
        let (cam, tf) = q.iter(world).next().expect("a camera");
        (cam.world_to_viewport(tf, at).expect("the anchor is in front of the camera") - rect.min) / scale
    };
    // **The rig moved by `shift`, settled.** A helper so the search below is about a number, not about
    // which of the camera's axes means what.
    let nudge = |app: &mut App, shift: Vec3| {
        app.world_mut().resource_mut::<Rig>().focus += shift;
        for _ in 0..6 {
            app.update();
        }
    };
    // **Where the wall lands, and how far to slide the rig to put it at `target` on one screen axis.**
    //
    // A slide of `d` metres along one direction moves the projected coordinate linearly, so one
    // measurement gives the rate and the answer: `d = (target - now) / rate`; three passes make it exact
    // to the pixel. The direction is the **camera's own right** for x and **up** for y, and its sign is
    // measured rather than assumed — that is the whole of why this cannot drift.
    let slide_to = |app: &mut App, axis: usize, target: f32| {
        let read = |app: &mut App| -> f32 { let p = slot_px_of(app, wall); if axis == 0 { p.x } else { p.y } };
        let axis_vec = |app: &mut App| -> Vec3 {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&GlobalTransform, With<MainCamera>>();
            let tf = q.iter(world).next().expect("a camera");
            if axis == 0 { tf.right().as_vec3() } else { tf.up().as_vec3() }
        };
        // **One metre along the camera's axis, and which way it moved the reading.**
        let base = axis_vec(app);
        let before = read(app);
        nudge(app, base);
        let rate = read(app) - before;
        nudge(app, -base);
        assert!(rate.abs() > 1e-3, "axis {axis}: a metre along the camera's own axis moves the projection");
        for _ in 0..3 {
            let now = read(app);
            nudge(app, base * ((target - now) / rate));
        }
    };
    // **Both coordinates, each solve moving only its own axis of the view** (the camera's right for x, its
    // up for y), so the second pass cannot walk the first one off the slot.
    for (axis, want) in [(0usize, NEAR_THE_EDGE_PX), (1usize, NEAR_THE_EDGE_PX)] {
        let target = want;
        slide_to(&mut app, axis, target);
        let in_slot = slot_px_of(&mut app, wall);
        let band = if axis == 0 { rect.min.x / scale } else { rect.min.y / scale };
        let inside_the_band = if axis == 0 { in_slot.x < band } else { in_slot.y < band };
        assert!(
            inside_the_band && (if axis == 0 { in_slot.x } else { in_slot.y }) <= target + 1.0,
            "the fixture is the case at issue: on axis {axis} the note is at {in_slot:?}, inside the slot's first {band} px band"
        );
        assert!(
            visible(&mut app),
            "on axis {axis} a note {NEAR_THE_EDGE_PX} px inside the slot's edge is on the map and on screen, so its pill stands ({in_slot:?})"
        );
    }

    slide_to(&mut app, 0, slot_px.x * 3.0);
    for _ in 0..8 {
        app.update();
    }
    assert!(!visible(&mut app), "a note a slot away from the viewport draws no pill");
}

/// **The help's example for `note_widen` is a call the reader accepts**: its parameters name `id` and
/// `pieces`, because the schema's `required` is the ordinary call's.
#[test]
fn the_widen_help_example_names_the_parameters_a_widening_needs() {
    let widen = ops::find("note_widen").expect("`note_widen` is registered");
    let help = ops_help::help(widen.as_ref());
    let parameters = help["example"]["parameters"].as_object().unwrap_or_else(|| panic!("the example has parameters: {help}"));
    for required in ["id", "pieces"] {
        assert!(
            parameters.contains_key(required),
            "the help's example is a call the operation accepts, so it names `{required}`: {help}"
        );
    }
    // **And the schema itself says the same**, so a reader other than the help cannot disagree: the top
    // level's `required` is the widening's two, and every parameter's row agrees with it.
    let listed: Vec<&str> = help["parameters"]
        .as_array()
        .unwrap_or_else(|| panic!("the help lists its parameters: {help}"))
        .iter()
        .filter(|p| p["required"] == serde_json::json!(true))
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert_eq!(listed, vec!["id", "pieces"], "the two a widening names are required, and `restore` is the undo's: {help}");
}
