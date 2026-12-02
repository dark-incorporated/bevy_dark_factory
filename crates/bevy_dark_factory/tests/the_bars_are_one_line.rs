//! **The three bars become one 24 px line while the bands are folded** (UX-46, #768).
//!
//! The menu bar, the chrome bar and the status band were three rows of 26 px, each saying part of one thing. The lighter scope of
//! #747 (`ShellView::bands_hidden`) folds them; what it now shows in their place is one line at the top of the window, the target
//! floor tall, carrying the editor's name (whose menu holds every menu of the full bar), the project, the map, the workspace, the
//! selection, the Night Shift's cue, the Art control, the problems and jobs counts and one overflow glyph. **Classic, the bands
//! standing, is the three bars as they were.**
//!
//! What each test reads is what a person sees: a laid-out node's rect, the words a node holds, the rows of a menu.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy_dark_factory::chrome::{Frame, ProblemsCount};
use bevy_dark_factory::harness::{self, Device};
use bevy_dark_factory::jobs::{Jobs, JobsItem};
use bevy_dark_factory::menu_bar::{EditorMenuBar, LineMenu, LineTitle, MenuCommand};
use bevy_dark_factory::one_line::{self, LineJobs, LineOverflow, LineProblems, LineWords, OneLine};
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_dark_factory::toolbar::Toolbar;
use bevy_dark_factory::{commands, live::EditorReloads};
use bevy_gooey::testing::{click, find_by_label, label_of};
use bevy_gooey::{MenuItem, MenuOpen, MenuTitle};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use blueprint_model::live::KindVerdict;
use blueprint_model::notes::{Anchor, Subject};

use crate::fixtures;
use crate::settle_support;

/// The reference window: the issue's own size.
const WINDOW: (u32, u32) = (1280, 720);

/// The window the interface-size sweep is laid in: wide enough that no interface size is limited by the window (the chip test's).
const WIDE: (u32, u32) = (1600, 1000);

/// The display's scale factor, pinned so the layout scale is the interface size times the design's density alone.
const DISPLAY_FACTOR: f32 = 1.0;

/// The design's own density, `metrics.layout.ui_scale`: the layout scale is the interface size times this times [`DISPLAY_FACTOR`].
const DESIGN_DENSITY: f32 = 1.2;

/// **The interface sizes the sweep lays the line at**: the one where `floor + 1` laid 23.46 px (#731), a size under and over the
/// design's own, and two larger ones.
const INTERFACE_SIZES: [f32; 5] = [0.5333, 0.7, 1.0, 1.3333, 2.0];

/// How far under the floor a laid height may read and still be the floor, logical px: a node's height and its parent's are two
/// roundings of one number (the chip test's allowance).
const FLOOR_SLACK_PX: f32 = 0.05;

/// **The rects the four bars have in Classic at [`WINDOW`], as the base commit (`0446dca0`) draws them**, `(x, y, width, height)` in
/// logical px to a hundredth. Recorded by a probe that laid the same fixture out at the same size on that commit and printed each node's rect (the window is 1280 px at the design's 1.2 density, so 1066.67 logical px); the line changes none of them.
const BASE_MENU_BAR: (f32, f32, f32, f32) = (0.0, 0.0, 1066.67, 28.33);
const BASE_CHROME_BAR: (f32, f32, f32, f32) = (0.0, 28.33, 1066.67, 25.83);
const BASE_TOOLBAR: (f32, f32, f32, f32) = (0.0, 54.17, 1066.67, 38.33);
const BASE_STATUS_BAND: (f32, f32, f32, f32) = (0.0, 574.17, 1066.67, 25.83);

/// A project opened at `size`, at the display factor, with `interface_scale` written to the user's settings when it is asked for.
fn editor(tag: &str, size: (u32, u32), interface_scale: Option<f32>) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).side(32.0).descriptor("site/wall", "alpha").place("site/wall", (8.5, 8.5)).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    if let Some(interface_scale) = interface_scale {
        let user = root.join(format!("user_config_{tag}/settings.yaml"));
        std::fs::create_dir_all(user.parent().unwrap_or(&root)).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&user, format!("version: 1\ninterface_scale: {interface_scale}\n")).unwrap_or_else(|e| panic!("{e}"));
        app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(user));
        let window = app
            .world_mut()
            .spawn((Window { resolution: WindowResolution::new(size.0, size.1), ..default() }, PrimaryWindow))
            .id();
        app.world_mut()
            .get_mut::<Window>(window)
            .expect("the window just spawned")
            .resolution
            .set_scale_factor_override(Some(DISPLAY_FACTOR));
    }
    harness::resize_surface(&mut app, size.0, size.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app
}

/// The question an agent asks, so the one cue stands in its Asks state.
const QUESTION: &str = "Shall I widen the wall by one cell?";

/// **A note on the wall, sent, claimed by `omp`, which then asks a question** — the agent's own path, so the cue is the one an agent
/// raises, with nothing written to the cue by hand.
fn ask_a_question(app: &mut App) {
    let run = |app: &mut App, op: &str, params: serde_json::Value, source: Source| {
        let mut ctx = Ctx {
            project: Some(app.world().resource::<Project>().clone()),
            open: app.world().get_resource::<OpenMap>().cloned(),
            session: "test".to_owned(),
            source,
            ..Ctx::default()
        };
        match ops::dispatch(&mut ctx, op, &params) {
            Ok(Applied::Done { .. }) => {}
            Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
        }
        if let Some(open) = ctx.open.take() {
            *app.world_mut().resource_mut::<OpenMap>() = open;
        }
    };
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(app, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}), Source::Human);
    run(app, "note_send", serde_json::json!({}), Source::Human);
    run(app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}), Source::Agent);
    run(app, "note_ask", serde_json::json!({"id": "n1", "agent": "omp", "question": QUESTION}), Source::Agent);
    settle_support::settle(app);
}

/// **The bands folded**, the way the chord does it: the scope's own flag, and the frames its layout needs.
fn fold_the_bands(app: &mut App) {
    app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle_support::settle(app);
}

/// The chrome bar and the status band, the two bars the frame names.
fn slots(app: &App) -> (Entity, Entity) {
    let frame = app.world().resource::<Frame>();
    (frame.chrome_bar, frame.status)
}

/// A node's rect in logical px, to a hundredth: `(x, y, width, height)`.
fn rect_of(app: &App, entity: Entity) -> (f32, f32, f32, f32) {
    let world = app.world();
    let Some(node) = world.get::<ComputedNode>(entity) else { return (0.0, 0.0, 0.0, 0.0) };
    let at = world.get::<UiGlobalTransform>(entity).map_or(Vec2::ZERO, |t| t.translation);
    let (size, centre) = (node.size() * node.inverse_scale_factor(), at * node.inverse_scale_factor());
    let hundredth = |v: f32| (v * 100.0).round() / 100.0;
    (hundredth(centre.x - size.x / 2.0), hundredth(centre.y - size.y / 2.0), hundredth(size.x), hundredth(size.y))
}

fn one_of<T: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<T>>().iter(world).collect();
    assert_eq!(found.len(), 1, "exactly one {}: {found:?}", std::any::type_name::<T>());
    found[0]
}

fn all_of<T: Component>(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<T>>().iter(world).collect()
}

/// Every entity at or under `root`, in tree order.
fn under(world: &World, root: Entity) -> Vec<Entity> {
    let mut found = vec![root];
    let mut next = 0;
    while next < found.len() {
        if let Some(children) = world.get::<Children>(found[next]) {
            found.extend(children.iter());
        }
        next += 1;
    }
    found
}

/// Whether a bar draws nothing: it is out of the layout and lays out to no height.
fn has_no_rect(app: &App, entity: Entity) -> bool {
    rect_of(app, entity).3 == 0.0
}

/// The words of a quiet status item: its first text child.
fn item_words(app: &App, item: Entity) -> String {
    let world = app.world();
    world
        .get::<Children>(item)
        .and_then(|kids| kids.iter().find_map(|kid| world.get::<Text>(kid).map(|t| t.0.clone())))
        .unwrap_or_default()
}

/// **In Compact the top line is 24 px tall at every interface scale, and no other bar has a rect.**
///
/// The sweep is the exact-floor one (#731): at layout scale `s` the line asks `ceil(24 * s) / s`, so it lays no shorter than 24 px and no
/// more than a device pixel over it. It stands at the top of the window, the window wide, and the menu bar, the chrome bar, the toolbar and
/// the status band are out of the layout.
#[test]
fn in_compact_the_top_line_is_24_px_tall_at_every_interface_scale() {
    let floor = bevy_dark_factory::style::target_px();
    for interface_scale in INTERFACE_SIZES {
        let mut app = editor("one_line_sweep", WIDE, Some(interface_scale));
        fold_the_bands(&mut app);
        let line = one_of::<OneLine>(&mut app);
        let (x, y, width, height) = rect_of(&app, line);
        let scale = app.world().get::<ComputedNode>(line).map_or(1.0, |n| n.inverse_scale_factor().recip());
        let expected = interface_scale * DESIGN_DENSITY * DISPLAY_FACTOR;
        assert!((scale - expected).abs() < 0.01, "interface size {interface_scale} lays at s = {expected}, and the line reads s = {scale}");
        let ask = bevy_dark_factory::style::target_floor_at(scale);
        assert!(
            height >= floor - FLOOR_SLACK_PX,
            "at interface size {interface_scale} (s = {scale}) the line is {height} px tall, under the {floor} px floor"
        );
        assert!(
            height <= ask + 1.0 / scale + FLOOR_SLACK_PX,
            "at interface size {interface_scale} (s = {scale}) the line is {height} px tall, more than the {ask} px it asks: it grew past one line"
        );
        assert_eq!((x, y), (0.0, 0.0), "the line stands at the top left of the window at interface size {interface_scale}");
        // **As wide as the frame the bars stood in**, which is the window until an interface size makes the shell's own floors wider than it.
        let root = app.world().resource::<Frame>().root;
        let root_width = rect_of(&app, root).2;
        assert!(
            (width - root_width).abs() <= 1.0,
            "the line is the frame wide at interface size {interface_scale}: {width} of {root_width} (the window is {} px)",
            WIDE.0 as f32 / scale
        );

        let frame = slots(&app);
        let menu = one_of::<EditorMenuBar>(&mut app);
        let toolbar = one_of::<Toolbar>(&mut app);
        for (what, entity) in [("menu bar", menu), ("chrome bar", frame.0), ("toolbar", toolbar), ("status band", frame.1)] {
            assert!(has_no_rect(&app, entity), "at interface size {interface_scale} the {what} has a rect: {:?}", rect_of(&app, entity));
        }
        drop(app);
    }
}

/// **Every item of the old menu bar is reachable from the line's first control, and the registry lists the same commands before and
/// after.**
///
/// The old bar's rows (its commands, the application's verbs, every tick) and its titles are read in Classic; the line's menu holds the
/// same rows, and each of the old titles is a submenu of it. Pressing the first control opens its menu.
#[test]
fn every_item_of_the_old_menu_bar_is_reachable_from_the_lines_first_control() {
    let mut app = editor("one_line_menu", WINDOW, None);
    let registered_before = commands::registered_ids();
    let commands_before = commands::all().len();

    // **What the full bar holds**: one label per row, and one per title (a title is a submenu of the line's menu).
    let bar = one_of::<EditorMenuBar>(&mut app);
    let labelled = |app: &App, root: Entity, with: fn(&World, Entity) -> bool| -> Vec<String> {
        under(app.world(), root)
            .into_iter()
            .filter(|entity| with(app.world(), *entity))
            .filter_map(|entity| label_of(app, entity))
            .collect()
    };
    let is_row = |world: &World, e: Entity| world.get::<MenuItem>(e).is_some();
    let is_title = |world: &World, e: Entity| world.get::<MenuTitle>(e).is_some();
    let mut want = labelled(&app, bar, is_row);
    want.extend(labelled(&app, bar, is_title));
    want.sort();
    let rows_in_the_bar = want.len();
    assert!(rows_in_the_bar > 100, "the full bar has a hundred rows and more, and this read {rows_in_the_bar}: it read the wrong thing");
    let command_rows = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&MenuCommand>().iter(world).count()
    };
    let commands_in_the_bar = command_rows(&mut app);

    fold_the_bands(&mut app);

    let menu = one_of::<LineMenu>(&mut app);
    let mut got = labelled(&app, menu, is_row);
    got.sort();
    assert_eq!(
        got, want,
        "the line's menu holds the rows of the full bar, and its titles as submenus: nothing lost a path in the fold"
    );
    assert_eq!(commands::registered_ids(), registered_before, "the registry lists the same ids after the fold");
    assert_eq!(commands::all().len(), commands_before, "and the same commands");
    // The full bar is still the one `EditorMenuBar`, hidden; the line's menu adds its own rows, so every command is in the world twice
    // while the line stands: once in the hidden bar and once under the first control.
    assert_eq!(command_rows(&mut app), 2 * commands_in_the_bar, "each command has a row under the line's menu as it has one in the full bar");

    let first = one_of::<LineTitle>(&mut app);
    let line = one_of::<OneLine>(&mut app);
    let kids = |world: &World, e: Entity| world.get::<Children>(e).map(|k| k.to_vec()).unwrap_or_default();
    assert_eq!(kids(app.world(), line).first(), Some(&menu), "the menu is the line's first child");
    assert_eq!(kids(app.world(), menu).first(), Some(&first), "and its one title is the first control");

    // **Wait for the state F10 reads**: the full bar's `Display::None` becomes `Visibility::Hidden` a frame later and its
    // `InheritedVisibility` one after that, and gooey's pick is the first bar that is visible. A fixed count of frames is what a
    // loaded host starves.
    settle_support::until(&mut app, "the folded full bar is not visible", |app| {
        let world = app.world_mut();
        let mut bars = world.query_filtered::<&InheritedVisibility, With<EditorMenuBar>>();
        bars.iter(world).all(|seen| !seen.get())
    });

    // **From nowhere**: the keyboard is on nothing, as it is when a person has not touched a control yet.
    app.world_mut().resource_mut::<bevy::input_focus::InputFocus>().clear();
    bevy_gooey::testing::press(&mut app, KeyCode::F10);
    assert_eq!(bevy_gooey::testing::focused(&app), Some(first), "F10 puts the keyboard on the line's first control, the full bar being hidden");
    let title = find_by_label(&mut app, bevy_dark_factory::menu_bar::LINE_MENU_TITLE).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(title, first, "a person finds the first control by the editor's name");
    click(&mut app, title);
    let open = all_of::<MenuOpen>(&mut app).len();
    assert!(open >= 1, "pressing the first control opens its menu");
}

/// **The problems and jobs counts on the line equal the status band's in Classic for the same project state.**
#[test]
fn the_lines_problems_and_jobs_equal_the_status_bands() {
    let mut app = editor("one_line_counts", WINDOW, None);
    app.world_mut().resource_mut::<EditorReloads>().decide(vec![
        KindVerdict::refused("kit", "kit.yaml", Some("pieces[3].yaw".to_owned()), "not a number"),
        KindVerdict::applied("map", "m.yaml"),
    ]);
    app.world().resource::<Jobs>().set("bake", "Baking", "3 of 40", Some(0.075));
    app.world().resource::<Jobs>().set("index", "Indexing", "", None);
    settle_support::settle(&mut app);

    // **The status band, in Classic**: the only items there are.
    assert!(all_of::<OneLine>(&mut app).is_empty(), "Classic has no line");
    let (problems, jobs) = (one_of::<ProblemsCount>(&mut app), one_of::<JobsItem>(&mut app));
    let band = (
        item_words(&app, problems),
        app.world().get::<bevy_gooey::StatusKind>(problems).copied(),
        app.world().get::<bevy_gooey::Shown>(problems).map(|s| s.0),
        item_words(&app, jobs),
        app.world().get::<bevy_gooey::Shown>(jobs).map(|s| s.0),
    );
    assert_eq!(band.0, "1 refused", "the band counts the refused file");
    assert_eq!(band.1, Some(bevy_gooey::StatusKind::Warning), "as a warning");
    assert!(band.3.starts_with("Baking 3 of 40 +"), "and says the first job and how many others there are: {:?}", band.3);
    assert_eq!((band.2, band.4), (Some(true), Some(true)), "and both are open");

    fold_the_bands(&mut app);

    let line_problems = one_of::<LineProblems>(&mut app);
    let line_jobs = one_of::<LineJobs>(&mut app);
    let line = (
        item_words(&app, line_problems),
        app.world().get::<bevy_gooey::StatusKind>(line_problems).copied(),
        app.world().get::<bevy_gooey::Shown>(line_problems).map(|s| s.0),
        item_words(&app, line_jobs),
        app.world().get::<bevy_gooey::Shown>(line_jobs).map(|s| s.0),
    );
    assert_eq!((&line.0, line.1, line.2), (&band.0, band.1, band.2), "the line's problems are the band's, word for word, kind for kind");
    assert!(line.3.starts_with("Baking 3 of 40 +") && line.4 == Some(true), "and its jobs say the first job: {:?}", line.3);
    // **The band's own items stay written while it is folded**, and the line's say what they say in the same frame.
    let band_items = {
        let world = app.world_mut();
        let problems = world.query_filtered::<Entity, (With<ProblemsCount>, Without<LineProblems>)>().single(world).expect("the band's problems item stands");
        let jobs = world.query_filtered::<Entity, (With<JobsItem>, Without<LineJobs>)>().single(world).expect("the band's jobs item stands");
        (problems, jobs)
    };
    assert_eq!(item_words(&app, band_items.0), line.0, "the folded band's problems are the line's");
    assert_eq!(item_words(&app, band_items.1), line.3, "the folded band's jobs are the line's");
    let (width, height) = {
        let (_, _, w, h) = rect_of(&app, line_problems);
        (w, h)
    };
    assert!(width > 0.0 && height > 0.0, "and the problems count is drawn on the line, not behind the overflow: {width} x {height}");
    let overflow = one_of::<LineOverflow>(&mut app);
    assert!(
        !under(app.world(), overflow).contains(&line_problems),
        "the problems count is never in the overflow control"
    );

    // **Unfolded, the line is gone and the band is the band.**
    app.world_mut().resource_mut::<ShellView>().bands_hidden = false;
    settle_support::settle(&mut app);
    assert!(all_of::<OneLine>(&mut app).is_empty(), "Classic has no line");
    let again = one_of::<ProblemsCount>(&mut app);
    assert_eq!(item_words(&app, again), band.0, "the band says what it said");
}

/// **What the line carries**: the project, the map, the workspace, the selection, the Night Shift's cue, the Art control and the overflow
/// glyph with its tooltip.
#[test]
fn the_line_carries_where_you_are_and_what_is_going_on() {
    let mut app = editor("one_line_words", WINDOW, None);
    fold_the_bands(&mut app);

    let words = |app: &mut App, which: LineWords| -> (String, Display) {
        let world = app.world_mut();
        let mut q = world.query::<(&LineWords, &Text, &Node)>();
        q.iter(world).find(|(w, _, _)| **w == which).map(|(_, t, n)| (t.0.clone(), n.display)).unwrap_or_default()
    };
    let project = app.world().resource::<bevy_dark_factory::project::Project>().root.file_name().map(|n| n.to_string_lossy().into_owned());
    assert_eq!(Some(words(&mut app, LineWords::Project).0), project, "the project is the folder's name, as the back button says it");
    assert_eq!(words(&mut app, LineWords::Map).0, "m", "the map is the open map's name");
    assert_eq!(words(&mut app, LineWords::Workspace).0, bevy_dark_factory::workspace::Workspace::Map.label(), "the workspace is the door's label");
    assert_eq!(words(&mut app, LineWords::Selection), (String::new(), Display::None), "nothing selected says nothing, and takes no room");
    assert_eq!(words(&mut app, LineWords::Cue), (String::new(), Display::None), "no cue says nothing");

    ask_a_question(&mut app);
    let said = words(&mut app, LineWords::Cue).0;
    assert!(said.starts_with("Asks:") && said.contains(QUESTION), "the cue's sentence is on the line: {said:?}");
    let chips = all_of::<bevy_dark_factory::follow::LookChipNode>(&mut app).len();
    assert_eq!(chips, 1, "and the one cue over the map is still the one chip, with its buttons: the line's words are not a second one");

    // **The Art control moved up from the status band**, before the counts.
    let line = one_of::<OneLine>(&mut app);
    let art = one_of::<ArtShare>(&mut app);
    let kids: Vec<Entity> = app.world().get::<Children>(line).map(|k| k.to_vec()).unwrap_or_default();
    assert!(kids.contains(&art), "the Art control stands on the line while the bands are folded");
    assert!(
        kids.iter().position(|k| *k == art) < kids.iter().position(|k| app.world().get::<LineProblems>(*k).is_some()),
        "and before the problems count"
    );
    assert!(rect_of(&app, art).3 > 0.0, "and it is drawn");

    // **The overflow is one glyph, and its tooltip says the live link, the reloads and the key hint.**
    let overflow = one_of::<LineOverflow>(&mut app);
    let glyph = |app: &App| item_words(app, overflow);
    let tip = |app: &App| app.world().get::<bevy_gooey::Tooltip>(overflow).map(|t| t.text.clone()).unwrap_or_default();
    assert_eq!(glyph(&app), one_line::GLYPH_QUIET.to_string(), "no game has answered: the quiet glyph");
    for part in ["Live link:", "Reloads: every file applied", "Hold "] {
        assert!(tip(&app).contains(part), "the overflow's tooltip says {part:?}: {:?}", tip(&app));
    }
    app.world_mut().resource_mut::<EditorReloads>().decide(vec![KindVerdict::refused("kit", "kit.yaml", None, "no")]);
    settle_support::settle(&mut app);
    assert_eq!(glyph(&app), one_line::GLYPH_WARN.to_string(), "a refused reload turns the glyph");
    assert!(tip(&app).contains("Reloads: 1 refused"), "and the tooltip says which: {:?}", tip(&app));

    // **Unfolded, the Art control is back in the status band where it stood.**
    app.world_mut().resource_mut::<ShellView>().bands_hidden = false;
    settle_support::settle(&mut app);
    let status = slots(&app).1;
    let parent = app.world().get::<ChildOf>(art).map(ChildOf::parent);
    assert_eq!(parent, Some(status), "the Art control goes back to the status band");
}

/// **In Classic the three bars are as they were**: their rects are the base commit's, to a hundredth of a pixel.
#[test]
fn in_classic_the_three_bars_are_as_they_were() {
    let mut app = editor("one_line_classic", WINDOW, None);
    let frame = slots(&app);
    let menu = one_of::<EditorMenuBar>(&mut app);
    let toolbar = one_of::<Toolbar>(&mut app);
    assert!(all_of::<OneLine>(&mut app).is_empty(), "Classic has no line");
    let now: BTreeMap<&str, (f32, f32, f32, f32)> = [
        ("menu bar", rect_of(&app, menu)),
        ("chrome bar", rect_of(&app, frame.0)),
        ("toolbar", rect_of(&app, toolbar)),
        ("status band", rect_of(&app, frame.1)),
    ]
    .into_iter()
    .collect();
    let base: BTreeMap<&str, (f32, f32, f32, f32)> =
        [("menu bar", BASE_MENU_BAR), ("chrome bar", BASE_CHROME_BAR), ("toolbar", BASE_TOOLBAR), ("status band", BASE_STATUS_BAND)]
            .into_iter()
            .collect();
    assert_eq!(now, base, "Classic's bars are the rects the base commit drew");
}

/// **A picture of Classic and of Compact at 1280 x 720**, the editor on a real device read back through `harness::capture`, written
/// to `/tmp/fleet/uxline-<what>-1280x720.png` for the director to look at. The assertion is the one a person would make from the picture:
/// the top row of Compact is the line, 24 px of the window, and Classic's is the menu bar at the height it always was.
#[test]
fn a_picture_of_classic_and_of_compact_at_1280_by_720() {
    if !harness::real_device_available() {
        eprintln!("SKIPPED: no wgpu adapter on this host, so no frame can be rendered or read back");
        return;
    }
    let root = fixtures::Fixture::new(&format!("one_line_picture_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (8.5, 8.5))
        .build("m");
    let mut app = harness::build_stepped_at(&root, "m", None, bevy_dark_factory::tiles::Mode::default(), Device::Real)
        .unwrap_or_else(|e| panic!("{e}"));
    let window = app.world_mut().spawn((Window { resolution: WindowResolution::new(WINDOW.0, WINDOW.1), ..default() }, PrimaryWindow)).id();
    app.world_mut().get_mut::<Window>(window).expect("the window just spawned").resolution.set_scale_factor_override(Some(DISPLAY_FACTOR));
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);

    let keep = |app: &mut App, what: &str| {
        let picture = harness::capture(app).unwrap_or_else(|e| panic!("{e}"));
        let frame = picture.try_into_dynamic().unwrap_or_else(|e| panic!("the capture is a picture: {e:?}")).to_rgba8();
        let path = std::path::PathBuf::from(format!("/tmp/fleet/uxline-{what}-{}x{}.png", WINDOW.0, WINDOW.1));
        std::fs::create_dir_all("/tmp/fleet").unwrap_or_else(|e| panic!("{e}"));
        frame.save(&path).unwrap_or_else(|e| panic!("the frame is kept at {}: {e}", path.display()));
        eprintln!("the captured frame: {}", path.display());
        (frame.width(), frame.as_raw().clone())
    };
    let classic = keep(&mut app, "classic");
    fold_the_bands(&mut app);
    let compact = keep(&mut app, "compact");

    let line = one_of::<OneLine>(&mut app);
    let height = rect_of(&app, line).3;
    assert!((height - bevy_dark_factory::style::target_px()).abs() <= 1.0, "the line is the floor tall in the picture's window: {height}");
    let ground = |frame: &(u32, Vec<u8>), y: u32| {
        let at = ((y * frame.0 + WINDOW.0 / 2) * 4) as usize;
        frame.1[at..at + 4].to_vec()
    };
    // The room starts under the line: the pixel row just under it is not the line's ground.
    assert_ne!(ground(&compact, 2), ground(&compact, height.ceil() as u32 + 8), "the line is a row of its own over the room");
    assert_ne!(classic.1, compact.1, "Compact is not Classic");
}

/// **The shipped editor opens with the line at its top** (UX-42 + UX-46): the opening view the binary inserts is Compact, so on Map, Kit and
/// World, at 1280 x 720 and 1920 x 1080, the top of the window is the one 24 px line and none of the old three bars has a rect. Each
/// frame is written to `/tmp/fleet/uxline-compact-<workspace>-<w>x<h>.png` for a person to open; skipped, and said so, with no GPU.
#[test]
fn the_shipped_compact_has_the_line_at_the_top_of_every_workspace() {
    if !harness::real_device_available() {
        eprintln!("SKIPPED: no wgpu adapter on this host, so no frame can be rendered or read back");
        return;
    }
    for (mode, what) in [(bevy_dark_factory::tiles::Mode::Map, "map"), (bevy_dark_factory::tiles::Mode::Tiles, "kit"), (bevy_dark_factory::tiles::Mode::World, "world")] {
        for size in [(1280u32, 720u32), (1920, 1080)] {
            let root = fixtures::Fixture::new(&format!("one_line_shipped_{what}_{}_{}", size.0, std::process::id()))
                .side(32.0)
                .descriptor("site/wall", "alpha")
                .place("site/wall", (8.5, 8.5))
                .build("m");
            let mut app = harness::build_stepped_at(&root, "m", None, mode, Device::Real).unwrap_or_else(|e| panic!("{e}"));
            app.insert_resource(bevy_dark_factory::shell_view::OpeningView::shipped());
            let window = app.world_mut().spawn((Window { resolution: WindowResolution::new(size.0, size.1), ..default() }, PrimaryWindow)).id();
            app.world_mut().get_mut::<Window>(window).expect("the window just spawned").resolution.set_scale_factor_override(Some(DISPLAY_FACTOR));
            harness::resize_surface(&mut app, size.0, size.1).unwrap_or_else(|e| panic!("{e}"));
            settle_support::settle(&mut app);

            let view = *app.world().resource::<ShellView>();
            assert!(view.bands_hidden && !view.zen, "{what} {size:?}: the shipped editor opens with the bands folded: {view:?}");
            let line = one_of::<OneLine>(&mut app);
            let (x, y, width, height) = rect_of(&app, line);
            let floor = bevy_dark_factory::style::target_px();
            assert!(
                (x, y) == (0.0, 0.0) && height >= floor - FLOOR_SLACK_PX && height <= floor + 1.0,
                "{what} {size:?}: the line is the top of the window, 24 px tall: {:?}",
                (x, y, width, height)
            );
            let frame = slots(&app);
            let menu = one_of::<EditorMenuBar>(&mut app);
            let toolbar = one_of::<Toolbar>(&mut app);
            for (name, entity) in [("menu bar", menu), ("chrome bar", frame.0), ("toolbar", toolbar), ("status band", frame.1)] {
                assert!(has_no_rect(&app, entity), "{what} {size:?}: the {name} of the old three bars has a rect: {:?}", rect_of(&app, entity));
            }

            let picture = harness::capture(&mut app).unwrap_or_else(|e| panic!("{e}"));
            let path = format!("/tmp/fleet/uxline-compact-{what}-{}x{}.png", size.0, size.1);
            std::fs::create_dir_all("/tmp/fleet").unwrap_or_else(|e| panic!("{e}"));
            picture.try_into_dynamic().unwrap_or_else(|e| panic!("the capture is a picture: {e:?}")).to_rgba8().save(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            eprintln!("the captured frame: {path}");
        }
    }
}
