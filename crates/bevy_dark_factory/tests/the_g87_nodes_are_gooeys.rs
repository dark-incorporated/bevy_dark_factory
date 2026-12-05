//! **The frame, the chips, the cards and the placed layers are gooey's, and look as they did** (#260, UI-99, round 8: bevy_gooey G-87).
//!
//! The bars, strips and docks of the frame, a chip's box, a text field, the cards of the home, the name box and the toast strip were raw `Node`s. They are rows, columns, panels,
//! surfaces and placed nodes now (`InkFollow` for the colours the editor paints, `GapPx` for gaps in px, `Shown` for what hides). This file asks a running editor what they are and what
//! they measure: every number below is the raw node's own.

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy_dark_factory::chrome::{self, Frame, RowRest};
use bevy_dark_factory::harness;
use bevy_dark_factory::tiles::Mode;
use bevy_gooey::{Role, Shown};

use crate::fixtures;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("g87_{tag}_{}", std::process::id())).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let mut app = harness::build_headless_at(&root, "m", None, Mode::Map).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..10 {
        app.update();
    }
    app
}

fn px(v: Val) -> f32 {
    match v {
        Val::Px(p) => p,
        other => panic!("expected px, got {other:?}"),
    }
}

/// **The frame's bars, strip, docks, viewport and body are gooey rows and columns with the raw nodes' numbers.**
#[test]
fn the_frame_is_gooey_rows_and_columns_with_the_numbers_it_had() {
    let app = editor("frame");
    let frame = app.world().resource::<Frame>();
    let node = |e: Entity| app.world().get::<Node>(e).unwrap_or_else(|| panic!("{e:?} has a Node"));
    let role = |e: Entity| app.world().get::<Role>(e).copied();
    for (bar, border_bottom, border_top, what) in [(frame.chrome_bar, 1.0, 0.0, "the chrome bar"), (frame.status, 0.0, 1.0, "the status bar")] {
        assert_eq!(role(bar), Some(Role::Row), "{what} is a gooey row");
        let n = node(bar);
        assert_eq!((n.width, n.height), (Val::Percent(100.0), Val::Px(26.0)), "{what} is the window wide and 26 px tall");
        assert_eq!((n.column_gap, n.flex_shrink, n.align_items), (Val::Px(16.0), 0.0, AlignItems::Center), "{what}: 16 px between its parts, never shrinking, centred");
        assert_eq!((px(n.padding.left), px(n.padding.right), n.padding.top), (12.0, 12.0, Val::ZERO), "{what} is 12 px in from each end");
        assert_eq!((px(n.border.bottom), px(n.border.top)), (border_bottom, border_top), "{what} has its 1 px edge on one side");
        assert!(app.world().get::<bevy_gooey::InkFollow>(bar).is_some(), "{what}'s colours are the editor's");
    }
    let strip = node(frame.door_strip);
    assert_eq!(role(frame.door_strip), Some(Role::Row));
    assert_eq!((strip.column_gap, px(strip.padding.left), strip.align_items, strip.flex_shrink), (Val::Px(2.0), 12.0, AlignItems::Stretch, 0.0), "the door strip: tabs 2 px apart, 12 px in, stretched");
    for (dock, what) in [(frame.left, "the left dock"), (frame.right, "the right dock")] {
        let n = node(dock);
        assert_eq!(role(dock), Some(Role::Sized), "{what} is a gooey sized box (a column has a least width of 0, a dock's width is its widest panel)");
        assert_eq!(n.min_width, Val::Auto, "{what} keeps its automatic least width");
        assert_eq!((n.flex_direction, n.align_items, n.flex_shrink), (FlexDirection::Column, AlignItems::FlexStart, 0.0), "{what}: a column of its panels, to the start, never shrinking");
    }
    let view = node(frame.viewport);
    assert_eq!((view.flex_grow, view.min_width, view.min_height, view.flex_direction), (1.0, Val::ZERO, Val::ZERO, FlexDirection::Row), "the viewport is what is left, and a row");
    let body = node(frame.body);
    assert_eq!((body.width, body.flex_grow, body.min_height, body.flex_direction, body.align_items), (Val::Percent(100.0), 1.0, Val::ZERO, FlexDirection::Row, AlignItems::Stretch), "the body is a row of what the bars leave");
}

/// **A chip is gooey's chip, and the editor still paints it**: rest, hover and its own edge colour (a held tag chip's accent), and its words are not a button's.
///
/// **#551 moved the role assertion, and nothing else.** It read `Role::Sized` while `chrome::chip` was a `bevy_gooey::sized` box; #551's
/// acceptance is that the node carries `Role::Chip`, asserted on the component, and a node has one `Role`. The check is the same `assert_eq!`
/// on the same component; every colour and every measure below is unchanged.
#[test]
fn a_chip_is_a_row_the_editor_paints_by_state() {
    let mut app = editor("chip");
    let holder = app.world_mut().spawn(Node::default()).id();
    let (rest, edge) = (chrome::ink().row_bg, chrome::ink().accent);
    let mut chip = Entity::PLACEHOLDER;
    app.world_mut().commands().entity(holder).with_children(|p| {
        chip = chrome::chip(p, (), "held", chrome::text::BODY, chrome::ink().text, rest, edge).id();
    });
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().get::<Role>(chip), Some(&Role::Chip), "a chip is gooey's chip (#551)");
    assert!(app.world().get::<bevy_gooey::InkFollow>(chip).is_some());
    assert_eq!(app.world().get::<BackgroundColor>(chip).map(|b| b.0), Some(rest), "at rest it is its fill");
    assert_eq!(app.world().get::<BorderColor>(chip).map(|b| b.top), Some(edge), "and its edge is the colour it was given, not the skin's outline");
    let n = app.world().get::<Node>(chip).expect("a Node");
    // **It narrows, and it never cuts its word** (#526): the owner's rule is that a chip shrinks before
    // the row wraps it to a new line, and the label's `LineBreak::WordOrCharacter` is what keeps the word
    // whole while it does. This line used to hold `0.0` under #494's fixed-target rule, which #526
    // supersedes; `the_terminal_bar_keeps_every_chip_whole` proves the word survives.
    assert_eq!(
        (px(n.padding.left), px(n.padding.top), px(n.border.left), n.flex_shrink),
        (6.0, 3.0, 1.0, 1.0),
        "6 x 3 px in, a 1 px edge, narrowing rather than wrapping (#526)"
    );
    // Hover and press are `style_list_rows`' (it reads `Hovered`, which the picking backend owns, so a test cannot set it): a chip whose rest fill is the selected colour stays that colour.
    let mut selected = Entity::PLACEHOLDER;
    app.world_mut().commands().entity(holder).with_children(|p| {
        selected = chrome::chip(p, (), "on", chrome::text::BODY, chrome::ink().text, chrome::ink().row_selected, edge).id();
    });
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(app.world().get::<BackgroundColor>(selected).map(|b| b.0), Some(chrome::ink().row_selected), "a held chip is drawn in the selected fill");
    let kids: Vec<Entity> = app.world().get::<Children>(chip).expect("a chip holds its word").iter().collect();
    assert!(kids.iter().all(|k| app.world().get::<Role>(*k) != Some(&Role::ButtonText)), "a chip's word is not `ButtonText`: protected tests count those");
    assert!(app.world().get::<RowRest>(chip).is_some());
}

/// **A text field is a row with its inset, its floor and its width** — the number field's class, `.chrome-field-number`.
#[test]
fn a_text_field_keeps_its_inset_its_floor_and_its_width() {
    let mut app = editor("field");
    let holder = app.world_mut().spawn(Node::default()).id();
    let mut field = Entity::PLACEHOLDER;
    app.world_mut().commands().entity(holder).with_children(|p| {
        field = chrome::text_field(p, chrome::FieldWidth::Number, (), chrome::text::BODY, ("1".to_owned(), Color::WHITE), ()).id();
    });
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().get::<Role>(field), Some(&Role::Sized));
    let n = app.world().get::<Node>(field).expect("a Node");
    assert_eq!((n.width, n.min_height, n.flex_shrink), (Val::Px(62.0), Val::Px(18.0), 0.0), "62 px wide, 18 px at least, never shrinking");
    assert_eq!((px(n.padding.left), px(n.padding.top)), (4.0, 2.0), "4 x 2 px in");
    assert_eq!(app.world().get::<BackgroundColor>(field).map(|b| b.0), Some(chrome::ink().row_bg), "in the editor's field colour");
}

/// **The name box is hidden through `Shown`, click-through, with a 360 px card 10 px between its lines.**
#[test]
fn the_name_box_is_a_cover_hidden_through_shown_with_its_card() {
    let app = editor("name");
    let world = app.world();
    let boxes: Vec<Entity> = world.iter_entities().filter(|e| e.contains::<chrome::NameBox>()).map(|e| e.id()).collect();
    assert_eq!(boxes.len(), 1, "one name box");
    let layer = boxes[0];
    assert_eq!(world.get::<Shown>(layer).map(|s| s.0), Some(false), "nobody is being asked a name");
    let n = world.get::<Node>(layer).expect("a Node");
    assert_eq!((n.display, n.position_type), (Display::None, PositionType::Absolute), "hidden, and out of the flow");
    assert_eq!((n.left, n.top, n.right, n.bottom), (Val::ZERO, Val::ZERO, Val::ZERO, Val::ZERO), "pinned to every edge of the window (`cover`), which is the window's rectangle the raw node's 100% x 100% was");
    assert_eq!((n.align_items, n.justify_content), (AlignItems::Center, JustifyContent::Center), "its card is centred");
    assert_eq!(world.get::<Pickable>(layer), Some(&Pickable::IGNORE), "and a click falls through it");
    let card = world.get::<Children>(layer).and_then(|k| k.iter().next()).expect("the card");
    let c = world.get::<Node>(card).expect("a Node");
    assert_eq!((c.row_gap, c.min_width, px(c.padding.left), c.flex_direction), (Val::Px(10.0), Val::Px(360.0), 18.0, FlexDirection::Column), "10 px between lines, 360 px at least, 18 px in");
}

/// **The toast strip is hidden through `Shown`, placed 16 px down and the viewport wide.**
#[test]
fn the_toast_strip_is_placed_and_hidden_through_shown() {
    let app = editor("toast");
    let world = app.world();
    let layer = world.iter_entities().find(|e| e.contains::<chrome::ToastLayer>()).map(|e| e.id()).expect("the toast strip");
    assert_eq!(world.get::<Shown>(layer).map(|s| s.0), Some(false), "no toast stands");
    let n = world.get::<Node>(layer).expect("a Node");
    assert_eq!((n.display, n.position_type, n.top, n.left, n.width, n.justify_content), (Display::None, PositionType::Absolute, Val::Px(16.0), Val::Px(0.0), Val::Percent(100.0), JustifyContent::Center));
}

/// **The toolbar's tool group stands off the window's edge by the skin's gap**, now a `Space::Px` margin.
#[test]
fn the_tool_group_stands_off_the_edge_by_a_px_margin() {
    let mut app = editor("toolbar");
    let world = app.world_mut();
    let modes = world.query_filtered::<Entity, With<bevy_dark_factory::toolbar::ToolModes>>().iter(world).next().expect("the toolbar's tool group");
    let n = world.get::<Node>(modes).expect("a Node");
    assert_eq!(n.margin.left, Val::Px(5.0), "5 px (the editor skin's gap) in from the window's edge");
}

/// **The home's missing-project card and its page grounds keep their boxes.**
#[test]
fn the_launchers_cards_and_grounds_keep_their_boxes() {
    use bevy_dark_factory::launcher::{HomeContent, LauncherPlugin, MissingCard, SidebarRoot};
    use bevy_dark_factory::recent;
    use bevy_dark_factory::screen::Screen;
    let root = fixtures::Fixture::new(&format!("g87_launcher_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let gone = fixtures::Fixture::new(&format!("g87_gone_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let dir = std::env::temp_dir().join(format!("blueprint_g87_launcher_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let file = dir.join("recent.yaml");
    recent::record(&file, &gone).expect("recorded");
    recent::record(&file, &root).expect("recorded");
    std::fs::remove_dir_all(&gone).expect("the second project goes");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(recent::RecentProjects(file)).add_plugins(LauncherPlugin);
    app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Launcher);
    for _ in 0..6 {
        app.update();
    }
    let world = app.world_mut();
    let side = world.query_filtered::<Entity, With<SidebarRoot>>().iter(world).next().expect("the sidebar");
    let home = world.query_filtered::<Entity, With<HomeContent>>().iter(world).next().expect("the page");
    for (e, level, what) in [(side, 1, "the sidebar"), (home, 0, "the page")] {
        assert_eq!(world.get::<Role>(e), Some(&Role::Surface(level)), "{what} is a gooey surface");
        let n = world.get::<Node>(e).expect("a Node");
        assert_eq!((n.flex_direction, n.row_gap, px(n.padding.left)), (FlexDirection::Column, Val::Px(16.0), 12.0), "{what}: a column, 16 px between, 12 px in");
    }
    let card = world.query_filtered::<Entity, With<MissingCard>>().iter(world).next().expect("the vanished project has a card");
    assert_eq!(world.get::<Role>(card), Some(&Role::Card), "a missing project's card is a card");
    let n = world.get::<Node>(card).expect("a Node");
    assert_eq!((n.width, n.row_gap, px(n.padding.top), n.flex_direction), (Val::Px(184.0), Val::Px(3.0), 12.0, FlexDirection::Column), "184 px wide, 3 px between lines, 12 px in");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Every chip and row the Map door draws is at least the 24 px target floor tall, and a chip is no more than the floor's own ask.**
///
/// **Why these numbers changed (#731).** This test pinned the heights as they were drawn — 20 px chips, a 36.67 px
/// palette row — and the owner ruled on 2026-12-01 that WCAG 2.2 SC 2.5.8's 24 px floor *is* the skin's control
/// height rather than a rule the rows are allow-listed around. `style::floor_every_control` now writes the floor into
/// every control's `Sizing`, so a chip that laid at 20 px lays at the floor and the palette row grows by the same few
/// pixels. This is not a regenerated baseline: a chip laid under 24 px fails, and a chip laid a whole logical pixel
/// over the floor fails too.
///
/// **What each assertion covers, and why:**
///
/// - **The floor, on every box.** A chip, a row and the palette's row are all at least [`style::target_px`] tall; the
///   palette row is taller than that because its thumbnail slot is content, not because the floor moved.
/// - **A chip's ceiling, the floor's own ask plus one device pixel of layout rounding.** The ask is
///   `style::target_floor_at(s)` — the floor as a whole number of device pixels at the layout scale `s` — and
///   taffy's whole-pixel edge rounding cannot carry a laid edge past the pixel the ask names, so one device
///   pixel (`1 / s` logical px) is the most float noise adds. Anything more means the floor grew, which #731
///   forbids. Only chips are held to it: a `ListRow`'s height is its content's.
/// - **`0.0`, counted and left out**: a control laid to nothing — the terminal's chips, in a pane collapsed by
///   default (#421) — is not a height the floor is about.
/// - **The palette's group band, counted and left out** (`Role::Row` under `.map-palette-band`, which the Map's palette view gives the rules `.editor-category-header` had, a view using only `chrome-*` or its own area's classes; a `UiButton`
///   that folds a category). It is a signpost over the rows rather than one of them, and carries `RowRest` only so
///   `chrome::style_list_rows` colours it with the rows it names. `style::is_a_control` leaves `Role::Row` out on
///   purpose: gooey gives every bar, panel and spacer that role, and flooring them all would rewrite the frame.
///
/// The heights are read as `size().y * inverse_scale_factor()` (logical px), the way every laid-height test reads
/// them. The layout scale `s` is read from the nodes themselves rather than restated, so a change to the editor's
/// density moves the ceiling with it.
#[test]
fn the_chips_buttons_and_rows_keep_their_drawn_heights() {
    /// One box the Map door drew: its laid height and layout scale in logical px, and what it is.
    struct Box {
        height: f32,
        scale: f32,
        chip: bool,
        band: bool,
    }
    let mut app = editor("sizes");
    let world = app.world_mut();
    // A list row is gooey's `Role::ListRow` and carries no `RowRest` since #552; it is still one of the boxes measured here.
    let measured: Vec<Box> = world
        .query::<(&ComputedNode, Has<RowRest>, Option<&bevy_gooey::Role>, Option<&bevy_gooey::StyleClass>)>()
        .iter(world)
        .filter(|(_, chip, role, ..)| *chip || matches!(role, Some(bevy_gooey::Role::ListRow)))
        .map(|(c, _chip, role, class)| Box {
            height: c.size().y * c.inverse_scale_factor(),
            scale: c.inverse_scale_factor().recip(),
            chip: role.is_some_and(|role| *role == Role::Chip),
            band: class.is_some_and(|class| class.0.iter().any(|name| name == "map-palette-band")),
        })
        .collect();
    let mut drawn: Vec<f32> = measured.iter().map(|b| b.height).filter(|height| *height > 0.0).collect();
    drawn.sort_by(f32::total_cmp);
    // The Map door still carries twelve boxes: eight laid to nothing (the collapsed terminal's), one group band,
    // two chips and the palette row.
    assert_eq!(measured.len(), 12, "the Map door carries twelve chips and rows: {drawn:?}");
    let mut scales: Vec<f32> = measured.iter().map(|b| b.scale).collect();
    scales.sort_by(f32::total_cmp);
    let scale = scales[0];
    assert!(scales.iter().all(|other| (*other - scale).abs() < 1e-4), "every box is laid at one layout scale: {scales:?}");
    let floor = bevy_dark_factory::style::target_px();
    let ceiling = bevy_dark_factory::style::target_floor_at(scale) + 1.0 / scale;
    // **Four control boxes, the band the shortest**: the band (20.0), the two chips (24.17) and the palette row (35.83), as the heights the door draws.
    const DRAWN_HEIGHTS: [f32; 4] = [20.0, 24.17, 24.17, 35.83];
    assert_eq!(drawn.len(), DRAWN_HEIGHTS.len(), "the Map door draws four control boxes: {drawn:?}");
    for (height, want) in drawn.iter().zip(DRAWN_HEIGHTS) {
        assert!((height - want).abs() < 0.01, "the Map door's control heights are {DRAWN_HEIGHTS:?}: {drawn:?}");
    }
    assert_eq!(measured.iter().filter(|b| b.band && b.height > 0.0).map(|b| b.height).collect::<Vec<_>>(), vec![drawn[0]], "the 20.0 box is the palette's group band");
    let controls: Vec<&Box> = measured.iter().filter(|b| b.height > 0.0 && !b.band).collect();
    assert_eq!(controls.len(), 3, "the Map door draws two chips and a row beside its group band: {drawn:?}");
    for box_ in &controls {
        assert!(
            box_.height >= floor - 1e-4,
            "a box is {} px tall, under the {floor} px target floor (#731): {drawn:?}",
            box_.height
        );
        if box_.chip {
            assert!(
                box_.height <= ceiling + 1e-3,
                "a chip is {} px tall, more than the {ceiling} px the floor asks at layout scale {scale}: {drawn:?}",
                box_.height
            );
        }
    }
}

/// **The bar's Back button is a chip-sized row, and its spacers are gooey's.**
#[test]
fn the_back_button_is_a_row_and_the_bars_spacers_are_gooeys() {
    let mut app = editor("back");
    let world = app.world_mut();
    let back = world.query_filtered::<Entity, With<chrome::BackButton>>().iter(world).next().expect("the chrome bar's back button");
    assert_eq!(world.get::<Role>(back), Some(&Role::Row), "the back button is a gooey row");
    let n = world.get::<Node>(back).expect("a Node");
    assert_eq!((n.column_gap, px(n.padding.left), px(n.padding.top), n.align_items, n.flex_shrink), (Val::Px(5.0), 6.0, 3.0, AlignItems::Center, 0.0), "5 px between its words, a chip's inset, centred, never shrinking");
    assert_eq!(world.get::<BackgroundColor>(back).map(|b| b.0), Some(chrome::ink().slot_bg), "in the editor's own fill");
    let frame = world.resource::<Frame>();
    let bar = frame.chrome_bar;
    let spacers = world.get::<Children>(bar).into_iter().flat_map(|k| k.iter()).filter(|k| world.get::<Role>(*k) == Some(&Role::Spacer)).count();
    assert_eq!(spacers, 1, "the bar's one spacer pushes the subject to the far end");
}

/// **The receipt row keeps its two lines of room, rounded up, at the editor's text size** (G-88 `Extent::LinesCeil`): `2 x BODY_LINE_H x scale`, rounded up, is what the row asks for.
#[test]
fn the_receipt_row_reserves_its_two_lines_rounded_up() {
    let mut app = editor("receipt");
    let want = (2.0 * bevy_dark_factory::chrome::body_line() * chrome::text_scale()).ceil();
    let world = app.world_mut();
    let mut found = Vec::new();
    for (sizing, node) in world.query::<(&bevy_gooey::Sizing, &Node)>().iter(world) {
        if sizing.min_height == Some(bevy_gooey::Extent::LinesCeil(2.0)) {
            found.push(px(node.min_height));
        }
    }
    assert_eq!(found.len(), 1, "one receipt row in the Map door: {found:?}");
    // Two lines rounded up to a whole logical px (27); `LinesCeil` rounds up to a whole device px (26.67 at the editor's 1.2 scale = 32 physical), which is never short of the text's own box.
    assert!((found[0] - want).abs() < 1.0 && found[0] >= want - 0.5, "the row reserves about {want} px (two lines rounded up), not {}", found[0]);
}
