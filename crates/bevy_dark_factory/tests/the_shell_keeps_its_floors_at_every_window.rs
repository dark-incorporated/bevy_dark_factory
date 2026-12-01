//! **The shell keeps its floors at every window size** (NS-25, #727).
//!
//! The editor's floors exist as data — `viewport_min_w` and `workbench_floor_h` in `src/style/editor.yaml` — and
//! nothing walked window sizes against them: the four fold rules (`Workspace::folds_its_tabs_into_the_chrome_bar`,
//! `Workspace::panel_takes_the_centre`, the bottom dock's room rule and the interface fit) were each pinned by a
//! test at one window. This sweep walks the windows the issue names, on every workspace in Work and on the Map in
//! Look, and holds three things at each:
//!
//! 1. the viewport, where the workspace has one, is at least `viewport_min_w` wide;
//! 2. when the bottom dock shows, the body above it keeps `workbench_floor_h`;
//! 3. the controls that must stay reachable are inside the window — the menu bar and the Art control in Work,
//!    and the Art control and the Night Shift cue's anchor in Look.
//!
//! Sources: Jiang, Du, Lutteroth and Stuerzlinger 2019 (`10.1145/3290605.3300643`) — as a window shrinks, widgets
//! with lower weights disappear before those with higher weights, which is what a floor is: the weight below which
//! a widget is given its room or the window stops shrinking it. Gajos, Weld and Wobbrock 2010
//! (`10.1016/j.artint.2010.05.005`) — the Ribbon's size adaptation was designed by hand for each width, so a
//! layout that answers widths by itself has to be walked at those widths. Caroux et al. 2023
//! (`10.1080/0144929x.2022.2081609`) — a HUD's size made no measured difference to play, so a floor here is about
//! the person reading a panel, not about the art's score on a chart.
//!
//! **The lever**: `the_floor_is_the_sheets_and_the_sweep_can_see_it_broken` builds a copied sheet stating
//! `viewport_min_w: 2000` and shows the viewport narrower than that floor at the same window — the case the sweep
//! above would report. Without it the sweep's green could be a green that could never have been red.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::{PrimaryWindow, Window, WindowResolution};

use bevy_dark_factory::chrome::{Frame, PanelWidth};
use bevy_dark_factory::follow::CHIP_INSET;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::menu_bar::EditorMenuBar;
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_dark_factory::style::metrics;
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;
use crate::settle_support;

/// **The windows the issue names**, logical px: the sheet's smallest, the reference laptop's, the capture's, and a
/// large display. The person's interface size is [`INTERFACES`]'s first for each.
const WINDOWS: [(u32, u32); 4] = [(1024, 640), (1280, 720), (1600, 1000), (2560, 1600)];

/// **The interface sizes the sweep walks**: the person's own 100%, and 200% at the reference window, where the two
/// docks and the map have to share a window the design half-fills.
const INTERFACES: [f32; 2] = [1.0, 2.0];

/// The window the interface's second size is measured at.
const ZOOMED_WINDOW: (u32, u32) = (1600, 1000);

/// **How far a measured edge may sit inside the sheet's number**, design px: the layout rounds to the device pixel,
/// so a 420-px floor reads 419.3 or 420.5 depending on the interface's scale.
const SLACK_PX: f32 = 1.0;

/// How many frames a door or a fold is given to lay out.
const SETTLE_FRAMES: usize = 14;

/// The map the fixture opens.
const MAP: &str = "m";

/// The editor at one window and one interface size, with a `PrimaryWindow` so the fit system has a window to fit
/// (`surface::fit_surface_to_window` returns without one, and the interface size is the window's business).
fn editor(tag: &str, window: (u32, u32), interface_scale: f32, checkout: Option<&Path>) -> App {
    // **The test's own token, and the process id `Fixture` adds** — the rule's uniqueness. The name is kept short
    // on purpose: the fixture's directory name is the project's name, which the status band's hint draws, and a
    // 60-character one wraps that hint and squeezes the Art control onto two lines. A wrapped chip is the band's
    // business, not this sweep's, and a window size should not decide whether the test measures floors or copy.
    let root = fixtures::Fixture::new(&format!("floors_{tag}"))
        .descriptor("alpha/floor", "alpha")
        .place_as("floor@0", "alpha/floor", (0.0, 0.0))
        .build(MAP);
    let config = root.join(format!("cfg_{tag}"));
    std::fs::create_dir_all(&config).expect("a settings folder");
    let settings = config.join("settings.yaml");
    let source = checkout.map_or_else(String::new, |checkout| format!("editor_source: {}\n", checkout.display()));
    std::fs::write(&settings, format!("version: 1\ninterface_scale: {interface_scale}\n{source}")).expect("a settings file");
    let mut app = harness::build_headless(&root, MAP, None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(UserSettingsFile(settings));
    // **The window the issue names is in design px**, the units the sheet's floors are stated in: `UiScale`
    // multiplies every `Val::Px`, so a surface of `width * ui_scale` physical texels lays out as `width` design
    // px. `WindowResolution::new` takes physical pixels, and getting that wrong is #535's half-size trap.
    let scale = bevy_dark_factory::style::metrics().layout.ui_scale;
    let physical = ((window.0 as f32 * scale).round() as u32, (window.1 as f32 * scale).round() as u32);
    harness::resize_surface(&mut app, physical.0, physical.1).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().spawn((
        Window { resolution: WindowResolution::new(physical.0, physical.1), ..default() },
        PrimaryWindow,
    ));
    settle_support::settle(&mut app);
    app
}

/// A laid-out node's rect in the layout's own px — the units the sheet's floors are stated in — or `None` when it
/// has no size.
fn rect(app: &App, entity: Entity) -> Option<Rect> {
    let node = app.world().get::<ComputedNode>(entity)?;
    let at = app.world().get::<UiGlobalTransform>(entity)?;
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    (size.x > 0.0 && size.y > 0.0).then(|| Rect::from_center_size(at.translation * scale, size))
}

fn shown(app: &App, entity: Entity) -> bool {
    app.world().get::<Node>(entity).is_some_and(|node| node.display != Display::None)
}

/// The one entity carrying `marker`.
fn the_one<T: Component>(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<T>>();
    let found: Vec<Entity> = q.iter(world).collect();
    assert!(found.len() <= 1, "one node carries the marker, and {found:?} do");
    found.first().copied()
}

/// **A door, opened the way the palette and an agent open one**: the `workspace.<id>` command's chord queued, then
/// the frames the frame and its panels take.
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

/// **Look**, the state the Art control's press sets (`ShellView::zen`). The press itself is pinned by
/// `the_art_share_control_gives_the_art_the_window.rs`; here the question is what the shell lays out in that state.
fn look(app: &mut App) {
    app.world_mut().resource_mut::<ShellView>().zen = true;
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **One window's three facts, as the sweep reads them**: the viewport's width and height, the body's height, the
/// dock's display, and the rects that must be inside the window.
struct Cell {
    workspace: Workspace,
    look: bool,
    window: Rect,
    viewport: Option<Rect>,
    body: Rect,
    dock_shows: bool,
    /// The rects that must be inside the window: the menu bar and the Art control in Work; the Art control in Look.
    must_be_inside: Vec<(&'static str, Rect)>,
    /// The cue's anchor in Look (viewport top-left plus [`CHIP_INSET`]).
    anchor: Option<Vec2>,
}

fn measure(app: &mut App, workspace: Workspace, look_now: bool) -> Cell {
    let Frame { root, viewport, body, bottom, .. } = *app.world().resource::<Frame>();
    let window = rect(app, root).unwrap_or_else(|| panic!("{}: the frame's root is laid out", workspace.title()));
    let viewport = rect(app, viewport);
    let body = rect(app, body).unwrap_or_else(|| panic!("{}: the body is laid out", workspace.title()));
    let dock_shows = shown(app, bottom);
    let mut must_be_inside: Vec<(&'static str, Rect)> = Vec::new();
    let art = the_one::<ArtShare>(app).unwrap_or_else(|| panic!("{}: the Art control stands", workspace.title()));
    must_be_inside.push(("the Art control", rect(app, art).unwrap_or_else(|| panic!("{}: the Art control lays out", workspace.title()))));
    if !look_now {
        let bar = the_one::<EditorMenuBar>(app).unwrap_or_else(|| panic!("{}: the menu bar stands", workspace.title()));
        must_be_inside.push(("the menu bar", rect(app, bar).unwrap_or_else(|| panic!("{}: the menu bar lays out", workspace.title()))));
    }
    let anchor = look_now.then(|| viewport.map(|v| v.min + Vec2::splat(CHIP_INSET))).flatten();
    Cell { workspace, look: look_now, window, viewport, body, dock_shows, must_be_inside, anchor }
}

/// **Does the cell keep the three floors?** Each failure names the workspace, the view, the number measured and the
/// floor it missed, so a red run says which window broke which rule.
fn check(cell: &Cell) {
    let layout = &metrics().layout;
    let workspace = cell.workspace;
    // **1. The viewport is owed its floor, where the window can pay it** — unless the workspace's panel takes the
    // centre, which has no viewport.
    //
    // **"Where the window can pay it" is the sheet's own rule** (`LayoutMetrics::viewport_min_w`: *"A reserve, not a
    // guarantee: a window too narrow for it and two floors gives the docks their floors and the viewport the
    // remainder"*). At 1600 x 1000 with the interface at 200% the room is about 667 design px, and two dock floors
    // (158 px each) plus the 420-px reserve do not fit in it: the map gets the remainder, which is what the shell
    // does and what this sweep must read rather than refuse. The floor is asserted wherever it is affordable, which
    // is every cell of the 100% sweep and the 1024-wide lever.
    if !workspace.panel_takes_the_centre()
        && let Some(viewport) = cell.viewport
    {
        let floors = 2.0 * layout.dock_min_w();
        let affordable = cell.window.width() - floors >= layout.viewport_min_w;
        if affordable {
            assert!(
                viewport.width() >= layout.viewport_min_w - SLACK_PX,
                "{} in {}: the viewport is {:.1} px wide of a {:.0} px floor, in a {:.1} px window that can pay it \
                 ({:.0} px of dock floors leave {:.0} px)",
                workspace.title(),
                if cell.look { "Look" } else { "Work" },
                viewport.width(),
                layout.viewport_min_w,
                cell.window.width(),
                floors,
                cell.window.width() - floors
            );
        } else {
            assert!(
                viewport.width() > 0.0,
                "{} in {}: the window is {:.1} px and two dock floors take {:.0} px, so the map keeps the \
                 remainder — and it kept {:.1} px",
                workspace.title(),
                if cell.look { "Look" } else { "Work" },
                cell.window.width(),
                floors,
                viewport.width()
            );
        }
    }
    // **2. The body above a shown dock keeps the workbench floor.**
    if cell.dock_shows {
        assert!(
            cell.body.height() >= layout.workbench_floor_h - SLACK_PX,
            "{} in Work: the bottom dock shows and the body above it is {:.1} px tall of a {:.0} px floor, in a {:.1} px window",
            workspace.title(),
            cell.body.height(),
            layout.workbench_floor_h,
            cell.window.height()
        );
    }
    // **3. What must stay reachable is inside the window.**
    for (what, r) in &cell.must_be_inside {
        assert!(
            r.min.x >= cell.window.min.x - SLACK_PX
                && r.min.y >= cell.window.min.y - SLACK_PX
                && r.max.x <= cell.window.max.x + SLACK_PX
                && r.max.y <= cell.window.max.y + SLACK_PX,
            "{} in {}: {what} spans {:?}..{:?}, outside the {:?} window",
            workspace.title(),
            if cell.look { "Look" } else { "Work" },
            r.min,
            r.max,
            cell.window.max
        );
    }
    if let Some(anchor) = cell.anchor {
        let chip = Rect::from_corners(anchor, anchor + Vec2::splat(bevy_gooey::MIN_TARGET_PX));
        assert!(
            chip.min.x >= cell.window.min.x - SLACK_PX
                && chip.min.y >= cell.window.min.y - SLACK_PX
                && chip.max.x <= cell.window.max.x + SLACK_PX
                && chip.max.y <= cell.window.max.y + SLACK_PX,
            "{} in Look: the cue's anchor {anchor:?} puts a {:.0} px chip outside the {:?} window",
            workspace.title(),
            bevy_gooey::MIN_TARGET_PX,
            cell.window.max
        );
    }
}

/// **The sweep**: every workspace in Work at each window, and the Map in Look at each window.
#[test]
fn the_shell_keeps_its_floors_at_every_window() {
    let mut table: Vec<String> = Vec::new();
    for (index, window) in WINDOWS.iter().copied().enumerate() {
        let interface = INTERFACES[0];
        let mut app = editor(&format!("f{index}"), window, interface, None);
        for workspace in Workspace::ALL {
            open(&mut app, workspace);
            let cell = measure(&mut app, workspace, false);
            table.push(format!(
                "{window:?} @{interface}: {} Work: viewport {:?} body {:.1} dock {}", 
                cell.workspace.title(),
                cell.viewport.map(|v| v.width()),
                cell.body.height(),
                cell.dock_shows
            ));
            check(&cell);
        }
        open(&mut app, Workspace::Map);
        look(&mut app);
        let cell = measure(&mut app, Workspace::Map, true);
        table.push(format!("{window:?} @{interface}: {} Look: viewport {:?}", cell.workspace.title(), cell.viewport.map(|v| v.width())));
        check(&cell);
    }
    // **And the reference window at 200%**, where the design half-fills the window.
    let mut app = editor("fz", ZOOMED_WINDOW, INTERFACES[1], None);
    for workspace in Workspace::ALL {
        open(&mut app, workspace);
        let cell = measure(&mut app, workspace, false);
        table.push(format!(
            "{ZOOMED_WINDOW:?} @{}: {} Work: viewport {:?} body {:.1} dock {}",
            INTERFACES[1],
            cell.workspace.title(),
            cell.viewport.map(|v| v.width()),
            cell.body.height(),
            cell.dock_shows
        ));
        check(&cell);
    }
    open(&mut app, Workspace::Map);
    look(&mut app);
    let cell = measure(&mut app, Workspace::Map, true);
    table.push(format!("{ZOOMED_WINDOW:?} @{}: {} Look: viewport {:?}", INTERFACES[1], cell.workspace.title(), cell.viewport.map(|v| v.width())));
    check(&cell);
    for line in &table {
        eprintln!("CELL {line}");
    }
}

/// **The floor is the sheet's, and raising it past the window is a failure the sweep can see** — the lever.
///
/// A copied checkout's `editor.yaml` states `viewport_min_w: 2000`; the same window at the same interface size then
/// gives the viewport less than that floor, which is exactly what `check` refuses above. The shipped sheet at the
/// same window meets it, so the difference is the sheet and not the window.
#[test]
fn the_floor_is_the_sheets_and_the_sweep_can_see_it_broken() {
    let window = WINDOWS[0];
    // The shipped sheet's number, measured at this window.
    let mut shipped = editor("fs", window, 1.0, None);
    open(&mut shipped, Workspace::Map);
    let shipped_width = rect(&shipped, shipped.world().resource::<Frame>().viewport)
        .map(|v| v.width())
        .expect("the Map's viewport is laid out");
    assert!(
        shipped_width >= metrics().layout.viewport_min_w - SLACK_PX,
        "the shipped sheet's floor is met at {window:?}: {shipped_width:.1} px"
    );

    // A checkout whose sheet states a floor the window cannot pay.
    let checkout = lever_checkout(&shipped, window);
    let mut raised = editor("fr", window, 1.0, Some(&checkout));
    settle_support::until(&mut raised, "the copied sheet's floor to reach the running metrics", |_app| {
        (metrics().layout.viewport_min_w - 2000.0).abs() < f32::EPSILON
    });
    open(&mut raised, Workspace::Map);
    let width = rect(&raised, raised.world().resource::<Frame>().viewport)
        .map(|v| v.width())
        .expect("the Map's viewport is laid out");
    assert_eq!(metrics().layout.viewport_min_w, 2000.0, "the copied sheet is the running floor");
    assert!(
        width < 2000.0 - SLACK_PX,
        "the sweep's first rule is false here and the test must say so: the viewport is {width:.1} px of a 2000 px floor"
    );
    // **The floor is owed before the docks**, so raising it takes the room from the panels: the map is at least as
    // wide as the shipped sheet's, and still short of the stated floor. Both halves say the lever bit.
    assert!(
        width >= shipped_width - SLACK_PX,
        "the raised floor took room from the docks and never from the map: {width:.1} px against the shipped \
         sheet's {shipped_width:.1} px"
    );
    eprintln!("LEVER at {window:?}: shipped viewport {shipped_width:.1} px, floor 2000 gives {width:.1} px");
}

/// **A checkout as `editor_source` must name one**, holding this repository's shipped sheet with one number changed.
fn lever_checkout(app: &App, window: (u32, u32)) -> PathBuf {
    let checkout = app
        .world()
        .resource::<bevy_dark_factory::project::Project>()
        .project_dir
        .join(format!("lever_checkout_{window:?}_{}", std::process::id()));
    let style = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n")
        .expect("a manifest");
    let shipped = include_str!("../src/style/editor.yaml");
    assert!(
        shipped.contains("viewport_min_w: 420.0"),
        "this lever edits the floor, so it must find it as written"
    );
    std::fs::write(style.join("editor.yaml"), shipped.replace("viewport_min_w: 420.0", "viewport_min_w: 2000.0"))
        .expect("the base sheet, with the floor raised");
    checkout
}

/// **Every panel the sweep sees is a dock panel**, so a future workspace whose panel is somewhere else is a test
/// failure rather than a window the sweep never looked at. A read of the frame, not of a list.
#[test]
fn the_sweep_sees_every_panel_the_frame_holds() {
    let mut app = editor("fp", WINDOWS[1], 1.0, None);
    let mut panels = 0;
    for workspace in Workspace::ALL {
        open(&mut app, workspace);
        let panels_here: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<PanelWidth>>();
            q.iter(world).collect()
        };
        let shown: Vec<Entity> = panels_here.into_iter().filter(|e| shown(&app, *e)).collect();
        assert!(!shown.is_empty(), "{} shows no panel", workspace.title());
        panels += shown.len();
    }
    assert!(panels >= Workspace::ALL.len(), "every workspace draws at least one panel: {panels} over ten doors");
}
