//! **The map keeps its reserve at the smallest window** (#733, from NS-25 #727).
//!
//! `chrome::fit_docks_to_the_window` squeezed both docks by **one fraction** whose floor was
//! `dock_min_w / min(preferred)`, so the wider dock kept room its own floor did not need and the map was
//! left 381.7 px (Map, Kit, Animation) and 409.2 px (Design) of the sheet's 420-px `viewport_min_w` at
//! 1024 x 640 — the smallest window the sheet is built for. The four cells were named in
//! `the_shell_keeps_its_floors_at_every_window.rs`'s `NOT_PAID` rather than hidden; this file is the
//! assertion that pays them, and it reads the same fact at the same window for exactly those doors.
//!
//! **Why a second file and not that sweep**: the sweep is protected (its `NOT_PAID` rows are deleted by
//! the director's own commit once this lands), and a defect that has its own issue deserves an assertion
//! that fails for only that defect — the sweep's sentence covers three floors and four windows at once.
//!
//! Sources: Jiang, Du, Lutteroth and Stuerzlinger 2019 (`10.1145/3290605.3300643`) — a widget's weight
//! is what decides whether it keeps its room as the window shrinks, which is what `viewport_min_w` is.

use bevy::prelude::*;
use bevy::ui::UiScale;
use bevy::window::{PrimaryWindow, Window, WindowResolution};

use bevy_dark_factory::chrome::Frame;
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::style::metrics;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;
use crate::settle_support;

/// The smallest window the sheet is built for, logical px at scale factor 1.0 (`LayoutMetrics::window_min_w`/`window_min_h`).
const SMALLEST_WINDOW: (u32, u32) = (1024, 640);

/// **The doors whose map is a dock beside a viewport and misses the reserve** — the four `NOT_PAID` rows,
/// named here as workspaces rather than as their titles so a renamed door fails to compile.
const DOORS: [Workspace; 4] = [Workspace::Map, Workspace::Kit, Workspace::Animation, Workspace::Design];

/// **How far a measured edge may sit inside the sheet's number**, design px: the layout rounds to the device pixel.
const SLACK_PX: f32 = 1.0;

/// How many frames a door is given to lay out.
const SETTLE_FRAMES: usize = 14;

/// The map the fixture opens.
const MAP: &str = "m";

/// **The editor in the smallest window**, at the person's own interface size, stepped until it is settled.
fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("reserve_{tag}"))
        .descriptor("alpha/reserve", "alpha")
        .place_as("reserve@0", "alpha/reserve", (0.0, 0.0))
        .build(MAP);
    let config = root.join(format!("cfg_{tag}"));
    std::fs::create_dir_all(&config).expect("a settings folder");
    let settings = config.join("settings.yaml");
    std::fs::write(&settings, "version: 1\ninterface_scale: 1.0\n").expect("a settings file");
    let mut app =
        harness::build_headless(&root, MAP, None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(UserSettingsFile(settings));
    let mut spawned = app.world_mut().spawn((
        Window { resolution: WindowResolution::new(SMALLEST_WINDOW.0, SMALLEST_WINDOW.1), ..default() },
        PrimaryWindow,
    ));
    spawned
        .get_mut::<Window>()
        .expect("the window just spawned")
        .resolution
        .set_scale_factor_override(Some(1.0));
    harness::resize_surface(&mut app, SMALLEST_WINDOW.0, SMALLEST_WINDOW.1)
        .unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app
}

/// A laid-out node's rect in the layout's own px — the units the sheet's floor is stated in.
fn rect(app: &App, entity: Entity) -> Option<Rect> {
    let node = app.world().get::<ComputedNode>(entity)?;
    let at = app.world().get::<UiGlobalTransform>(entity)?;
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    (size.x > 0.0 && size.y > 0.0).then(|| Rect::from_center_size(at.translation * scale, size))
}

/// **A door, opened the way the palette and an agent open one**: the `workspace.<id>` command's chord queued,
/// then the frames the frame and its panels take.
fn open(app: &mut App, workspace: Workspace) {
    let id = format!("workspace.{}", workspace.id());
    let command = bevy_dark_factory::commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<Workspace>(), &workspace, "`{id}` did not open the {} workspace", workspace.title());
}

/// **The map is owed `viewport_min_w` at the smallest window, on each of the four doors that missed it.**
///
/// The floor is the sheet's, read from the running metrics rather than restated, and the window is the one
/// the frame laid out as: at 1024 x 640 the sheet's `ui_scale` of 1.2 draws 853 x 533 design px.
#[test]
fn the_map_keeps_its_reserve_at_the_smallest_window() {
    let mut app = editor("smallest");
    // The window the assertions are about is the one the frame laid out, read back rather than assumed.
    let root = app.world().resource::<Frame>().root;
    let design = rect(&app, root).expect("the frame's root is laid out");
    let ui = app.world().resource::<UiScale>().0;
    assert!(
        (design.width() - SMALLEST_WINDOW.0 as f32 / ui).abs() <= SLACK_PX,
        "the frame laid out {:.1} px wide, not the {:.1} px the {SMALLEST_WINDOW:?} window draws at interface {ui}",
        design.width(),
        SMALLEST_WINDOW.0 as f32 / ui
    );
    let mut misses: Vec<String> = Vec::new();
    for workspace in DOORS {
        open(&mut app, workspace);
        let viewport = app.world().resource::<Frame>().viewport;
        let width = rect(&app, viewport)
            .unwrap_or_else(|| panic!("{}: the map's viewport is laid out", workspace.title()))
            .width();
        let floor = metrics().layout.viewport_min_w;
        if width < floor - SLACK_PX {
            misses.push(format!("{}: the map is {width:.1} px wide of a {floor:.0} px reserve", workspace.title()));
        }
    }
    assert!(
        misses.is_empty(),
        "at {:?} the map keeps its reserve on every one of the four doors: {}",
        SMALLEST_WINDOW,
        misses.join("; ")
    );
}
