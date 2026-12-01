//! **The art's share of the window, net of what floats over it** (NS-25, #727).
//!
//! `rects.art_share` is the viewport region's area over the window's (#669), so a chip drawn *over* the map
//! costs the report nothing: the Art control once Look floats it out of the folded band, the one Night Shift
//! cue, a note's pill and its card. `rects.art_share_net` is the same number with those chips taken out, by
//! their exact union.
//!
//! **The label is unchanged.** `Art NN%` stays the region's share, which
//! `the_art_share_control_gives_the_art_the_window.rs` pins; the net number is a second reading an agent
//! quotes, because "how much of the window does the art have" and "how much of it can I see" are two
//! questions once a chip stands on it.
//!
//! Sources: Jiang, Du, Lutteroth and Stuerzlinger 2019 (`10.1145/3290605.3300643`) give a layout the order in
//! which its widgets are given up, and Gajos, Weld and Wobbrock 2010 (`10.1016/j.artint.2010.05.005`) show
//! the sizes are chosen rather than generated — so the number reports what those choices cost the art.
//! Caroux et al. 2023 (`10.1080/0144929x.2022.2081609`) found a HUD's *size* made no measured difference to
//! play while removing the readouts did: the net share corrects what the editor says about the art, and is
//! not a measure of that chip's cost.

use std::time::Duration;

use bevy::camera::{ImageRenderTarget, NormalizedRenderTarget};
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use bevy_dark_factory::follow::{FOLLOW_IDLE_S, LookChip, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::project::Project;
use bevy_dark_factory::settings::EditorSettings;
use bevy_dark_factory::shell_view::{ArtShare, ShellView};

use crate::fixtures;
use crate::settle_support;

/// The window every number here is measured at: the issue's own size, in physical texels (the harness's
/// `UiScale` of 1.2 turns them into design px).
const WINDOW: (u32, u32) = (1600, 1000);

/// One frame of the test clock, seconds: 60 Hz.
const FRAME: f32 = 1.0 / 60.0;

/// How close two shares must be, which is the acceptance's own tolerance: a chip's rect is rounded to the
/// physical pixel by the layout, and a 1600 x 1000 window makes that rounding about 1e-5.
const SHARE_EPSILON: f64 = 0.001;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(64.0)
        .descriptor("bed", "alpha")
        .place("bed", (-28.0, -28.0))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// `blueprint/state`'s `rects`, as an agent reads them.
fn state_rects(app: &mut App) -> serde_json::Value {
    call(app, "blueprint/state", serde_json::json!({}))["rects"].clone()
}

fn number(rects: &serde_json::Value, key: &str) -> Option<f64> {
    rects[key].as_f64()
}

/// A rect from the state section, `[x, y, w, h]`, in the units the section reports.
fn rect_of(section: &serde_json::Value) -> Rect {
    let n = |i: usize| section[i].as_f64().unwrap_or_else(|| panic!("{section} is a rect")) as f32;
    Rect::from_corners(Vec2::new(n(0), n(1)), Vec2::new(n(0) + n(2), n(1) + n(3)))
}

/// **A laid-out node's rect in the layout's own units**, the ones `rects` reports: `ComputedNode::size` is
/// physical px and `inverse_scale_factor` takes it back.
fn node_rect(app: &App, entity: Entity) -> Option<Rect> {
    let node = app.world().get::<ComputedNode>(entity)?;
    let at = app.world().get::<UiGlobalTransform>(entity)?;
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    (size.x > 0.0 && size.y > 0.0)
        .then(|| Rect::from_center_size(at.translation * scale, size))
}

/// The one entity carrying `marker`.
fn the_one<T: Component>(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<T>>();
    let found: Vec<Entity> = q.iter(world).collect();
    assert!(found.len() <= 1, "one node carries the marker, and {found:?} do");
    found.first().copied()
}

/// **Enter Look through the Art control**, as a person does, so the control is floated by its own system
/// rather than by a hand-written `zen` bit.
fn look(app: &mut App) {
    let control = the_one::<ArtShare>(app).expect("the status band carries the Art control");
    let at = app.world().get::<UiGlobalTransform>(control).expect("the control is laid out").translation;
    let handle = app.world().get_resource::<bevy_dark_factory::surface::Surface>().map(|s| s.image.clone()).unwrap_or_default();
    for action in [PointerAction::Move { delta: Vec2::ZERO }, PointerAction::Press(PointerButton::Primary), PointerAction::Release(PointerButton::Primary)] {
        let location = Location { target: NormalizedRenderTarget::Image(ImageRenderTarget { handle: handle.clone(), scale_factor: 1.0 }), position: at };
        app.world_mut().write_message(PointerInput::new(PointerId::Mouse, location, action));
        app.update();
    }
    for _ in 0..frames_of(0.3) {
        app.update();
    }
    assert!(app.world().resource::<ShellView>().zen, "a click on the Art control is Look");
}

/// **A change waiting on the Night Shift**, so the cue stands: the follow is switched off in the project's own
/// settings file (so nothing moves the camera onto the change and takes the cue down), and a piece is placed.
fn a_change_waits(app: &mut App) {
    // **The person's setting, written where the editor reads it** — the recipe `the_look_command_frames_the_change`
    // uses, because with the follow on it frames the change and the chip has nothing left to say.
    let settings = app.world().resource::<Project>().project_dir.join("editor.yaml");
    std::fs::write(&settings, "{version: 1, follow_agent: false}").expect("editor.yaml");
    settle_support::until(app, "the editor to read Follow the agent off", |app| {
        !app.world().resource::<EditorSettings>().follow_agent
    });
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "bed", "at": [20.0, 18.0]}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert!(
        app.world().resource::<LookChip>().sentence().is_some(),
        "the test needs the one cue to be saying something"
    );
}

/// **The union of the rects, clipped to `within`**, in logical px — the same measure `art_share_net` takes,
/// written out here so the test does not agree with the implementation by calling it.
fn covered(within: Rect, rects: &[Rect]) -> f32 {
    let clipped: Vec<Rect> = rects
        .iter()
        .map(|r| Rect { min: r.min.max(within.min), max: r.max.min(within.max) })
        .filter(|r| r.width() > 0.0 && r.height() > 0.0)
        .collect();
    if clipped.is_empty() {
        return 0.0;
    }
    let mut xs: Vec<f32> = clipped.iter().flat_map(|r| [r.min.x, r.max.x]).collect();
    let mut ys: Vec<f32> = clipped.iter().flat_map(|r| [r.min.y, r.max.y]).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    ys.sort_by(f32::total_cmp);
    let mut area = 0.0;
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        for row in ys.windows(2) {
            let (y0, y1) = (row[0], row[1]);
            let centre = Vec2::new((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            if clipped.iter().any(|r| r.contains(centre)) {
                area += (x1 - x0) * (y1 - y0);
            }
        }
    }
    area
}

/// **In Look, the net share is the region share less the chips over the art** — the Art control floated out of
/// the band and the cue, which is exactly the case #727 names.
#[test]
fn in_look_the_net_share_is_the_region_share_less_the_two_chips() {
    let root = room("net_look");
    let mut app = editor(&root);
    a_change_waits(&mut app);
    look(&mut app);

    let rects = state_rects(&mut app);
    let region = number(&rects, "art_share").unwrap_or_else(|| panic!("`art_share` is a number once laid out: {rects}"));
    let net = number(&rects, "art_share_net").unwrap_or_else(|| panic!("`art_share_net` is a number with it: {rects}"));

    let viewport = rect_of(&rects["viewport"]);
    let window = rect_of(&rects["window"]);
    let art = the_one::<ArtShare>(&mut app).expect("the Art control stands in Look");
    let cue = the_one::<LookChipNode>(&mut app).expect("the cue stands with a change waiting");
    let chips: Vec<Rect> = [art, cue].into_iter().filter_map(|entity| node_rect(&app, entity)).collect();
    assert_eq!(chips.len(), 2, "both chips are laid out: the Art control and the cue");
    for chip in &chips {
        assert!(
            {
                let cut = viewport.intersect(*chip);
                cut.width() > 0.0 && cut.height() > 0.0
            },
            "a chip over the art is inside the viewport: {chip:?} in {viewport:?}"
        );
    }

    let net_expected = (f64::from(viewport.width() * viewport.height()) - f64::from(covered(viewport, &chips)))
        / f64::from(window.width() * window.height());
    assert!(
        (net - net_expected).abs() < SHARE_EPSILON,
        "`art_share_net` is {net} and the art less the two chips' own area is {net_expected} \
         (region {region}, chips {chips:?}, viewport {viewport:?}, window {window:?}): {rects}"
    );
    assert!(
        net < region - SHARE_EPSILON,
        "the chips cover some of the art, so the net share is below the region's: {net} against {region}"
    );
}

/// **In Work with nothing floating, the two shares are equal** — the net is the region when the frame's flow
/// holds everything, which is what makes the number a measurement of the chips and not a second opinion on
/// the layout.
#[test]
fn in_work_with_nothing_floating_the_two_shares_are_equal() {
    let root = room("net_work");
    let mut app = editor(&root);
    for _ in 0..6 {
        app.update();
    }
    assert!(!app.world().resource::<ShellView>().zen, "the editor opens in Work");

    let rects = state_rects(&mut app);
    let region = number(&rects, "art_share").unwrap_or_else(|| panic!("`art_share` is a number: {rects}"));
    let net = number(&rects, "art_share_net").unwrap_or_else(|| panic!("`art_share_net` is a number: {rects}"));
    assert_eq!(net, region, "nothing floats over the art in Work, so the two shares are one number: {rects}");

    // **And nothing carries the marker**, which is the fact the equality rests on.
    let world = app.world_mut();
    let mut floats = world.query_filtered::<Entity, With<bevy_dark_factory::chrome::Floats>>();
    let floating: Vec<Entity> = floats.iter(world).collect();
    assert!(floating.is_empty(), "Work floats nothing over the art, and {floating:?} say it does");
}

/// **The net number is `None` exactly when the region's is**: the two readings are missing together, so a
/// caller never reads a `0` that means "not laid out".
#[test]
fn the_two_shares_are_missing_together() {
    use bevy_dark_factory::ops_brp::{NodeRect, art_share, art_share_net};
    assert_eq!(art_share(None, None), None);
    assert_eq!(art_share_net(None, None, &[]), None);
    let viewport = NodeRect { x: 10.0, y: 20.0, w: 100.0, h: 50.0 };
    assert_eq!(art_share(Some(viewport), None), None);
    assert_eq!(art_share_net(Some(viewport), None, &[viewport]), None);
    // A window of no area is no share, either way.
    let empty = NodeRect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    assert_eq!(art_share(Some(viewport), Some(empty)), None);
    assert_eq!(art_share_net(Some(viewport), Some(empty), &[viewport]), None);
    // **And a chip over the whole viewport leaves no art**, never a negative share.
    let window = NodeRect { x: 0.0, y: 0.0, w: 200.0, h: 100.0 };
    assert_eq!(art_share_net(Some(viewport), Some(window), &[viewport, viewport]), Some(0.0));
}

