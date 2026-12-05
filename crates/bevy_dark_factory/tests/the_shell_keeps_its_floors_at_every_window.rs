//! **The shell keeps its floors at every window size** (NS-25, #727).
//!
//! The editor's floors exist as data — `viewport_min_w` and `workbench_floor_h` in `src/style/editor.yaml` — and
//! nothing walked window sizes against them: the four fold rules (`Workspace::folds_its_tabs_into_the_chrome_bar`,
//! `Workspace::panel_takes_the_centre`, the bottom dock's room rule and the interface fit) were each pinned by a
//! test at one window. This sweep walks the windows the issue names, on every workspace in Work and on the Map in
//! Look, and holds three things at each:
//!
//! 1. the viewport, where the workspace has one, is at least `viewport_min_w` wide, wherever the window can pay that
//!    reserve beside the docks' own demand;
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
//! `viewport_min_w: 2000` and runs this file's own `check` on the cell, which must return the viewport failure —
//! read from the failure value, never by redoing the arithmetic.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::ui::UiScale;
use bevy::window::{PrimaryWindow, Window, WindowResolution};

use bevy_dark_factory::chrome::{Frame, PanelWidth, Side};
use bevy_dark_factory::follow::CHIP_INSET;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::menu_bar::EditorMenuBar;
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_dark_factory::style::metrics;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;
use crate::settle_support;

/// **The windows the issue names**, logical px at scale factor 1.0: the sheet's smallest, the reference laptop's, the
/// capture's, and a large display. The person's interface size is [`INTERFACES`]'s first for each.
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

/// **The editor in a window a person names**, in logical px at scale factor 1.0, with the design px the frame actually
/// laid out as.
///
/// **The named size is the window, not a surface.** `surface::fit_surface_to_window` sets
/// `UiScale = layout.ui_scale * growth * scale_factor * interface`, where
/// `growth = (logical_w / 1600).clamp(1.0, 1.25)`, so at 1024 x 640 the interface draws at 1.2 and the frame lays out
/// 853 x 533 design px; at 1600 x 1000 it draws at 1.44 and lays out 1333 x 833; at 2560 x 1600 growth is capped at
/// 1.25, so 1.2 x 1.25 = 1.5 on the surface and 1707 x 1067 design px. Scaling the surface by 1.2 here measured a
/// *different* window than the one named, so this spawns the window the person sees, lets the app's own fit answer,
/// and reads the answer back.
fn editor(tag: &str, window: (u32, u32), interface_scale: f32, checkout: Option<&Path>) -> (App, Vec2) {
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
    if checkout.is_some() {
        // A checkout's sheet is read only in development mode (HC-04, #771).
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    // **Scale factor 1.0, so the window's logical size is the one the issue names.** `WindowResolution::new` takes
    // physical pixels, and at factor 1.0 they are the logical ones.
    let mut spawned = app.world_mut().spawn((
        Window { resolution: WindowResolution::new(window.0, window.1), ..default() },
        PrimaryWindow,
    ));
    spawned
        .get_mut::<Window>()
        .expect("the window just spawned")
        .resolution
        .set_scale_factor_override(Some(1.0));
    harness::resize_surface(&mut app, window.0, window.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);

    // **The window the cell names is the window the frame laid out as**, read back rather than assumed (#535): at
    // scale factor 1.0 the root's physical extent is the window the person named, and its *design* extent is that
    // over the running `UiScale` — the units the sheet's floors are stated in.
    let root_node = app
        .world()
        .get::<ComputedNode>(app.world().resource::<Frame>().root)
        .copied()
        .expect("the frame's root is laid out");
    let ui = app.world().resource::<UiScale>().0;
    let physical = root_node.size();
    let design = physical * root_node.inverse_scale_factor();
    assert!(
        (physical.x - window.0 as f32).abs() <= 1.0 && (physical.y - window.1 as f32).abs() <= 1.0,
        "this cell names a {window:?} logical window and the frame's root is {physical:?} physical px: the cell is \
         not the window it names"
    );
    assert!(
        (design.x - physical.x / ui).abs() <= 1.0 && (design.y - physical.y / ui).abs() <= 1.0,
        "the root's design extent {design:?} is not its physical {physical:?} over UiScale {ui}"
    );
    (app, design)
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
    /// The logical window size the sweep asked for, which is the key [`NOT_PAID`] names.
    asked: (u32, u32),
    look: bool,
    /// The interface sizes' index this cell was drawn at, for the failure sentences.
    interface: f32,
    /// The design px the window laid out as, read back from the frame's own root.
    window: Rect,
    viewport: Option<Rect>,
    body: Rect,
    dock_shows: bool,
    /// **What the two docks ask for**, in design px: the widest visible panel on each side. This is the demand the
    /// map's reserve is paid beside, and it is read from the panels rather than restated as a constant, because a
    /// workspace's own panels ask for different widths.
    dock_demand: f32,
    /// The rects that must be inside the window: the menu bar and the Art control in Work; the Art control in Look.
    must_be_inside: Vec<(&'static str, Rect)>,
    /// The cue's anchor in Look (viewport top-left plus [`CHIP_INSET`]).
    anchor: Option<Vec2>,
}

fn measure(app: &mut App, asked: (u32, u32), workspace: Workspace, look_now: bool, interface: f32) -> Cell {
    let Frame { root, viewport, body, bottom, .. } = *app.world().resource::<Frame>();
    let window = rect(app, root).unwrap_or_else(|| panic!("{}: the frame's root is laid out", workspace.title()));
    let viewport = rect(app, viewport);
    let body = rect(app, body).unwrap_or_else(|| panic!("{}: the body is laid out", workspace.title()));
    let dock_shows = shown(app, bottom);
    // **A workspace with a centre has one laid out.** A viewport that laid out to nothing would otherwise slip past
    // rule 1 silently (`if ... && let Some(viewport)` is a hole when the answer is `None`).
    if !workspace.panel_takes_the_centre() {
        assert!(
            viewport.is_some(),
            "{} in {} draws a centre and its viewport laid out to nothing, in the {window:?} design window",
            workspace.title(),
            if look_now { "Look" } else { "Work" }
        );
    }
    let mut must_be_inside: Vec<(&'static str, Rect)> = Vec::new();
    let art = the_one::<ArtShare>(app).unwrap_or_else(|| panic!("{}: the Art control stands", workspace.title()));
    must_be_inside.push(("the Art control", rect(app, art).unwrap_or_else(|| panic!("{}: the Art control lays out", workspace.title()))));
    if !look_now {
        let bar = the_one::<EditorMenuBar>(app).unwrap_or_else(|| panic!("{}: the menu bar stands", workspace.title()));
        must_be_inside.push(("the menu bar", rect(app, bar).unwrap_or_else(|| panic!("{}: the menu bar lays out", workspace.title()))));
    }
    let anchor = look_now.then(|| viewport.map(|v| v.min + Vec2::splat(CHIP_INSET))).flatten();
    // **What the docks ask for, read from the panels**: the widest visible panel on each side, which is the room the
    // map's reserve comes out of (`chrome::fit_docks_to_the_window`).
    let dock_demand = {
        let panels: Vec<(Side, f32)> = {
            let world = app.world_mut();
            let mut q = world.query::<(&PanelWidth, &Node)>();
            q.iter(world).filter(|(_, node)| node.display != Display::None).map(|(want, _)| (want.side, want.preferred)).collect()
        };
        let widest = |side: Side| panels.iter().filter(|(s, _)| *s == side).map(|(_, w)| *w).fold(0.0_f32, f32::max);
        widest(Side::Left) + widest(Side::Right)
    };
    Cell { workspace, asked, look: look_now, interface, window, viewport, body, dock_shows, dock_demand, must_be_inside, anchor }
}

/// **The cells where the shipped sheet does not pay `viewport_min_w`, measured — empty since #733.** Each entry is (the
/// logical window, interface size, viewport the cell measured, the workspace), and [`not_paid`] matches a cell exactly,
/// so a window that stops paying the reserve fails the sweep instead of joining this list.
///
/// **The four rows #733 deleted**: `chrome::fit_docks_to_the_window` used to scale both panels by one fraction whose
/// floor was `dock_min_w / min(preferred)`. The left panel preferred 380 px and the right 264, so the fraction was 0.6
/// for both: the left dock kept 228 px where its own floor was 158, and the map was left 381.7 px (Map, Kit,
/// Animation) and 409.2 px (Design) of the 420 px reserve at 1024 x 640. Each dock now gives way to its own floor, and
/// the sweep holds the reserve at every cell — `the_map_keeps_its_reserve_at_the_smallest_window.rs` reads the same
/// four doors at the same window.
///
/// The table stays, and so does [`not_paid`], so a cell the sweep cannot pay is named the same way next time, with its
/// measured width, rather than a clause that hides it.
const NOT_PAID: &[((u32, u32), f32, &str, f32)] = &[];

/// **Is this the cell [`NOT_PAID`] names?** The logical window, the interface size, the workspace and the measured
/// viewport all have to match, so a cell that drifts fails rather than hiding. Empty since #733, so today no cell is
/// excused; kept so the next unpaid cell is named by measurement.
fn not_paid(cell: &Cell) -> bool {
    NOT_PAID.iter().any(|(window, interface, workspace, viewport)| {
        (cell.interface - interface).abs() < f32::EPSILON
            && cell.asked == *window
            && cell.workspace.title() == *workspace
            && !cell.look
            && (cell.viewport.map_or(0.0, |v| v.width()) - viewport).abs() <= SLACK_PX
    })
}

/// **Does the cell keep the three floors?** `Err` is the sentence naming the workspace, the view, the number measured
/// and the floor it missed, so one sweep reports every window and the lever can read the failure rather than redo the
/// arithmetic.
fn check(cell: &Cell) -> Result<(), String> {
    let layout = &metrics().layout;
    let workspace = cell.workspace;
    let view = if cell.look { "Look" } else { "Work" };
    // **1. The viewport is owed its floor** — the sheet's `viewport_min_w`, in the design px every rect here is in,
    // **unless the workspace's panel takes the centre** (that panel is the body and there is no viewport).
    //
    // **Unconditional at interface 1.0.** The sheet states the reserve the map is owed before either dock gets more
    // than its floor, and at 100% a person has asked for nothing that would let the shell spend it elsewhere. Since
    // #733 every 1.0 cell pays the reserve: each dock gives way to its own floor, so [`NOT_PAID`] names nothing and a
    // cell that misses the reserve fails the sweep.
    //
    // **At 200% the sheet's own sentence holds**: *"A reserve, not a guarantee: a window too narrow for it and two
    // floors gives the docks their floors and the viewport the remainder"* (`LayoutMetrics::viewport_min_w`). There the
    // person has doubled the interface inside one window, and the rule is the remainder: a real viewport, whatever is
    // left of it.
    if !workspace.panel_takes_the_centre()
        && let Some(viewport) = cell.viewport
    {
        if cell.interface <= INTERFACES[0] + f32::EPSILON {
            if viewport.width() < layout.viewport_min_w - SLACK_PX && !not_paid(cell) {
                return Err(format!(
                    "{0} in {1}: the viewport is {2:.1} px wide of a {3:.0} px floor, in the {4:.1} x {5:.1} px design \
                     window the interface {6} draws, where the docks ask {7:.1} px",
                    workspace.title(),
                    view,
                    viewport.width(),
                    layout.viewport_min_w,
                    cell.window.width(),
                    cell.window.height(),
                    cell.interface,
                    cell.dock_demand
                ));
            }
        } else if viewport.width() <= 0.0 {
            return Err(format!(
                "{} in {}: the window is {:.1} px and the docks ask {:.1} px, and the map kept {:.1} px",
                workspace.title(),
                view,
                cell.window.width(),
                cell.dock_demand,
                viewport.width()
            ));
        }
    }
    // **2. The body above a shown dock keeps the workbench floor.**
    if cell.dock_shows && cell.body.height() < layout.workbench_floor_h - SLACK_PX {
        return Err(format!(
            "{} in {view}: the bottom dock shows and the body above it is {:.1} px tall of a {:.0} px floor, in the \
             {:.1} px design window the interface {} draws",
            workspace.title(),
            cell.body.height(),
            layout.workbench_floor_h,
            cell.window.height(),
            cell.interface
        ));
    }
    // **3. What must stay reachable is inside the window.**
    for (what, r) in &cell.must_be_inside {
        if r.min.x < cell.window.min.x - SLACK_PX
            || r.min.y < cell.window.min.y - SLACK_PX
            || r.max.x > cell.window.max.x + SLACK_PX
            || r.max.y > cell.window.max.y + SLACK_PX
        {
            return Err(format!(
                "{} in {view}: {what} spans {:?}..{:?}, outside the {:?} window",
                workspace.title(),
                r.min,
                r.max,
                cell.window.max
            ));
        }
    }
    if let Some(anchor) = cell.anchor {
        let chip = Rect::from_corners(anchor, anchor + Vec2::splat(bevy_gooey::MIN_TARGET_PX));
        if chip.min.x < cell.window.min.x - SLACK_PX
            || chip.min.y < cell.window.min.y - SLACK_PX
            || chip.max.x > cell.window.max.x + SLACK_PX
            || chip.max.y > cell.window.max.y + SLACK_PX
        {
            return Err(format!(
                "{} in Look: the cue's anchor {anchor:?} puts a {:.0} px chip outside the {:?} window",
                workspace.title(),
                bevy_gooey::MIN_TARGET_PX,
                cell.window.max
            ));
        }
    }
    Ok(())
}

/// **The sweep**: every workspace in Work at each window, and the Map in Look at each window, then the reference
/// window at 200%. **Every cell the sweep names is counted**, so a sweep that quietly visited fewer windows fails.
/// **No cell is excused**: [`NOT_PAID`] is empty since #733, so the 420-px reserve holds at every cell at 100%.
#[test]
fn the_shell_keeps_its_floors_at_every_window() {
    let mut table: Vec<String> = Vec::new();
    let mut cells = 0usize;
    for (index, window) in WINDOWS.iter().copied().enumerate() {
        let interface = INTERFACES[0];
        let (mut app, design) = editor(&format!("f{index}"), window, interface, None);
        for workspace in Workspace::ALL {
            open(&mut app, workspace);
            let cell = measure(&mut app, window, workspace, false, interface);
            table.push(format!(
                "{window:?} @{interface} = {design:?} design: {} Work: viewport {:?} body {:.1} docks ask {:.1} dock {}",
                cell.workspace.title(),
                cell.viewport.map(|v| v.width()),
                cell.body.height(),
                cell.dock_demand,
                cell.dock_shows
            ));
            check(&cell).unwrap_or_else(|why| panic!("{why}"));
            cells += 1;
        }
        open(&mut app, Workspace::Map);
        look(&mut app);
        let cell = measure(&mut app, window, Workspace::Map, true, interface);
        table.push(format!(
            "{window:?} @{interface} = {design:?} design: {} Look: viewport {:?}",
            cell.workspace.title(),
            cell.viewport.map(|v| v.width())
        ));
        check(&cell).unwrap_or_else(|why| panic!("{why}"));
        cells += 1;
    }
    // **And the reference window at 200%**, where the design half-fills the window.
    let (mut app, design) = editor("fz", ZOOMED_WINDOW, INTERFACES[1], None);
    for workspace in Workspace::ALL {
        open(&mut app, workspace);
        let cell = measure(&mut app, ZOOMED_WINDOW, workspace, false, INTERFACES[1]);
        table.push(format!(
            "{ZOOMED_WINDOW:?} @{} = {design:?} design: {} Work: viewport {:?} body {:.1} docks ask {:.1} dock {}",
            INTERFACES[1],
            cell.workspace.title(),
            cell.viewport.map(|v| v.width()),
            cell.body.height(),
            cell.dock_demand,
            cell.dock_shows
        ));
        check(&cell).unwrap_or_else(|why| panic!("{why}"));
        cells += 1;
    }
    open(&mut app, Workspace::Map);
    look(&mut app);
    let cell = measure(&mut app, ZOOMED_WINDOW, Workspace::Map, true, INTERFACES[1]);
    table.push(format!(
        "{ZOOMED_WINDOW:?} @{} = {design:?} design: {} Look: viewport {:?}",
        INTERFACES[1],
        cell.workspace.title(),
        cell.viewport.map(|v| v.width())
    ));
    check(&cell).unwrap_or_else(|why| panic!("{why}"));
    cells += 1;
    for line in &table {
        eprintln!("CELL {line}");
    }
    // **The count is the acceptance's own arithmetic**, from the two constants rather than a literal: four windows x
    // (ten workspaces in Work + the Map in Look), plus the 200% window's eleven.
    let want = WINDOWS.len() * (Workspace::ALL.len() + 1) + Workspace::ALL.len() + 1;
    assert_eq!(cells, want, "the sweep visited {cells} cells and its own arithmetic names {want}");
}

/// **The floor is the sheet's, and raising it past the window is a failure the sweep can see** — the lever.
///
/// A copied checkout's `editor.yaml` states `viewport_min_w: 2000`; a 1600 x 1000 window at interface 1.0 then gives
/// the viewport less than that floor (its design width is 1333 px, and 2000 is not paid by it). **This runs the
/// sweep's own [`check`] on the raised-sheet cell and reads the failure it returns**, so what is proved is the rule
/// the sweep asserts and not a second copy of its arithmetic.
///
/// **1600 x 1000 and not the smallest window**: the smallest cell pays the shipped reserve since #733 (it is the one
/// that used not to, named until then by [`NOT_PAID`]), so this lever's window is chosen for being the one the sweep
/// already proves with the shipped sheet, which is what lets the raised floor be the only difference. A window that
/// pays the shipped reserve and not the raised one is the lever.
#[test]
fn the_floor_is_the_sheets_and_the_sweep_can_see_it_broken() {
    let window = WINDOWS[2];
    // The shipped sheet's number, measured at this window, and the cell it passes.
    let (mut shipped, _) = editor("fs", window, 1.0, None);
    open(&mut shipped, Workspace::Map);
    let shipped_cell = measure(&mut shipped, window, Workspace::Map, false, INTERFACES[0]);
    assert_eq!(check(&shipped_cell), Ok(()), "the shipped sheet's floor is met at {window:?}");
    let shipped_width = shipped_cell.viewport.map(|v| v.width()).expect("the Map's viewport is laid out");

    // A checkout whose sheet states a floor the window cannot pay.
    let checkout = lever_checkout(&shipped, window);
    let (mut raised, _) = editor("fr", window, 1.0, Some(&checkout));
    settle_support::until(&mut raised, "the copied sheet's floor to reach the running metrics", |_app| {
        (metrics().layout.viewport_min_w - 2000.0).abs() < f32::EPSILON
    });
    open(&mut raised, Workspace::Map);
    assert_eq!(metrics().layout.viewport_min_w, 2000.0, "the copied sheet is the running floor");
    let raised_cell = measure(&mut raised, window, Workspace::Map, false, INTERFACES[0]);
    let failure = check(&raised_cell).expect_err("a 2000 px floor is not met by a 1024 px window, and the sweep must say so");
    assert!(
        failure.contains("the viewport is") && failure.contains("2000 px floor"),
        "the failure names the viewport and the floor it missed: {failure}"
    );
    let width = raised_cell.viewport.map(|v| v.width()).expect("the Map's viewport is laid out");
    assert!(width < 2000.0 - SLACK_PX, "the viewport is {width:.1} px against a 2000 px floor");
    eprintln!("LEVER at {window:?}: shipped viewport {shipped_width:.1} px; floor 2000 gives {width:.1} px and `check` says: {failure}");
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
    let (mut app, _) = editor("fp", WINDOWS[1], 1.0, None);
    let mut panels = 0;
    for workspace in Workspace::ALL {
        open(&mut app, workspace);
        let panels_here: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<PanelWidth>>();
            q.iter(world).collect()
        };
        let drawn: Vec<(Entity, bool)> = panels_here.into_iter().map(|e| (e, shown(&app, e))).collect();
        let shown_here: Vec<Entity> = drawn.into_iter().filter(|(_, drawn)| *drawn).map(|(e, _)| e).collect();
        assert!(!shown_here.is_empty(), "{} shows no panel", workspace.title());
        panels += shown_here.len();
    }
    assert!(panels >= Workspace::ALL.len(), "every workspace draws at least one panel: {panels} over ten doors");
}
