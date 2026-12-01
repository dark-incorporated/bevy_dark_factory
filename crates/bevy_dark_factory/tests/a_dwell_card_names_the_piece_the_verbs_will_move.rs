//! **The card that names the piece the verbs will move, after the pointer rests on it** (UX-11, #740).
//!
//! Which piece `R`, `T`, `Y` and `U` act on is shown today only by the Inspector's UNDER CURSOR row,
//! which Zen folds, and the gold marker is drawn for a *locked* target only — so a person with three
//! pieces under the pointer cannot see which one the next keypress turns. After [`DWELL_MS`] of a
//! still pointer the piece's own box carries a card: its name, its place in the stack, and the keys.
//!
//! **Every case is the resolver's own**, because a card that named a different piece than `R` turned
//! would be worse than no card — it would be believed. So each case below reads the name off the card
//! and then presses `R` and checks that the piece the card named is the piece whose yaw moved:
//!
//! 1. **Unlocked**: the ray's nearest pick, which over three stacked boxes is the top one.
//! 2. **`H` once**: the bottom of the stack, `1 of 3`.
//! 3. **`H` twice**: the middle, `2 of 3`.
//! 4. **The pointer moves**: the card goes, because a card left standing names a piece nobody is
//!    pointing at.
//!
//! The dwell is counted on the editor's own clock (`Time<Virtual>`), so this steps frames rather than
//! sleeping: ToolClips' 400 ms is a number of frames a test can give it (Grossman & Fitzmaurice 2010,
//! [10.1145/1753326.1753552](https://doi.org/10.1145/1753326.1753552) — *"ToolClips fade in when the
//! cursor dwells over an associated visual user interface component for 400ms, providing a low
//! transaction cost"*).

use bevy::input::{ButtonInput, InputSystems};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, Window};
use bevy_dark_factory::editor::{EditorState, TargetLock};
use bevy_dark_factory::harness;
use bevy_dark_factory::note_card::{DwellAnchor, DwellCard, DWELL_MS};
use blueprint_model::descriptor::Mount;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::view::MainCamera;

use crate::fixtures;

/// One frame of the editor's clock, seconds: 60 Hz, so [`DWELL_MS`] is 24 frames and the waits below
/// are a handful of frames more than that.
const FRAME_S: f32 = 1.0 / 60.0;

/// The window the card is measured in, physical texels (the harness's `UiScale` turns them into
/// design px).
const WINDOW: (u32, u32) = (1600, 1000);

/// **How still the pointer must be for the card to stand**, frames: over the dwell with room for the
/// frame the clock is written on.
const RESTED: usize = 32;

/// The three descriptors a stack is made of: a floor, a wall and the header over the wall — the three
/// layers `blueprint_model::stack` lets share one cell, so every footprint covers the cursor.
const FLOOR: &str = "site/floor";
const WALL: &str = "site/wall";
const HEADER: &str = "site/header";

/// **A map holding a stack of three at its origin**, one per layer: a tiled floor, a wall standing on
/// it and a header fixed to the wall's face. They pass the overlap rule because their mounts contest
/// different layers, and all three footprints cover the cursor point — which is what makes `H` have a
/// stack to walk and the card have a place to count.
///
/// **The mounts are written after the fixture builds**, because `Fixture` states only `OnFloor`: the
/// three-layer stack is a fact about mounts, and a fixture helper for it would be a second way to say
/// what `descriptor::Mount` says.
fn room(tag: &str) -> std::path::PathBuf {
    let root = fixtures::Fixture::new(&format!("dwell_card_{tag}_{}", std::process::id()))
        .side(16.0)
        .flat_descriptor(FLOOR, 1.0, 1.0)
        .tall_descriptor(WALL, "alpha", 2.4)
        .tall_descriptor(HEADER, "alpha", 0.2)
        .place(FLOOR, (0.0, 0.0))
        .place(WALL, (0.0, 0.0))
        .place(HEADER, (0.0, 0.0))
        .build("m");
    fixtures::edit_library(&root.join("assets/blueprint/furniture/library.yaml"), |library| {
        for d in library.descriptors.iter_mut() {
            d.mount = Some(match d.id.as_str() {
                FLOOR => Mount::Tiled,
                WALL => Mount::OnFloor,
                HEADER => Mount::OnWall { height: 2.4 },
                _ => continue,
            });
        }
    });
    root
}

/// One frame's worth of person: the keys held down and where the pointer is.
#[derive(Default)]
struct Frame {
    keys: Vec<KeyCode>,
    pointer: Option<Vec2>,
}

/// The next frame to play. A key is released at the start of the frame after the one that pressed it,
/// so nothing repeats: `R` held is a turn every repeat tick.
#[derive(Resource, Default)]
struct Script {
    next: Option<Frame>,
    held: Vec<KeyCode>,
}

/// Runs in `PreUpdate` after `InputSystems`, so the press survives into `Update` and the window's
/// cursor is already where the person put it when the pointer is sensed.
fn drive(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let frame = script.next.take();
    for key in script.held.drain(..) {
        keys.release(key);
    }
    let Some(frame) = frame else {
        return;
    };
    for key in &frame.keys {
        keys.press(*key);
    }
    script.held = frame.keys;
    if let Ok(mut window) = windows.single_mut() {
        window.set_cursor_position(frame.pointer);
    }
}

fn step(app: &mut App, frame: Frame) {
    app.world_mut().resource_mut::<Script>().next = Some(frame);
    app.update();
}

fn editor(tag: &str) -> App {
    let root = room(tag);
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    // Headless, nothing moves the OS pointer: this entity is only read, so
    // `window.set_cursor_position` is the pointer the editor sees.
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(FRAME_S)));
    for _ in 0..12 {
        app.update();
    }
    app
}

/// The pixel a person would point at to hit the ground at a map-space spot.
fn pixel_over(app: &mut App, at: (f32, f32)) -> Vec2 {
    let origin = app.world().resource::<OpenMap>().map.origin;
    let world = Vec3::new(origin.0 + at.0, 0.0, origin.2 + at.1);
    let mut cameras = app
        .world_mut()
        .query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>();
    let (camera, transform) = cameras.single(app.world()).expect("the editor has one main camera");
    camera.world_to_viewport(transform, world).unwrap_or_else(|e| panic!("the piece is not on screen: {e:?}"))
}

/// **The editor's own answer** to "which piece do the verbs act on", read rather than recomputed: the
/// card is right exactly when it agrees with this, because every verb comes through it.
fn target(app: &App) -> Option<String> {
    app.world().resource::<TargetLock>().placement_id().map(str::to_owned)
}

/// **Put the brush down**, as a person does before turning a placed piece: with a brush in hand `R`
/// steers the ghost instead.
fn put_the_brush_down(app: &mut App, over: Vec2) {
    step(app, Frame { keys: vec![KeyCode::Escape], pointer: Some(over) });
    step(app, Frame { pointer: Some(over), ..default() });
    assert!(app.world().resource::<EditorState>().brush.is_none(), "Esc must put the brush down");
}

/// Hold the pointer still over `over` for longer than the dwell, so the card has its chance to appear.
fn rest(app: &mut App, over: Vec2) {
    for _ in 0..RESTED {
        step(app, Frame { pointer: Some(over), ..default() });
    }
}

/// **The words the card draws**, oldest node first, walked down `Children` from the card.
fn card_words(app: &mut App) -> Option<(Entity, String)> {
    let (card, _marker) = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &DwellCard)>();
        q.iter(world).next()?
    };
    let mut stack = vec![card];
    let mut said = Vec::new();
    while let Some(at) = stack.pop() {
        let world = app.world_mut();
        if let Some(text) = world.get::<Text>(at) {
            said.push(text.0.clone());
        }
        let mut children = world.query::<&Children>();
        if let Ok(list) = children.get(world, at) {
            stack.extend(list.iter());
        }
    }
    Some((card, said.join(" \u{00b7} ")))
}

/// **The piece the card names**, by the words a person reads: the card says the display name of the
/// placement it is about.
fn named_piece(words: &str) -> Option<&'static str> {
    [
        ("Floor", FLOOR),
        ("Wall", WALL),
        ("Header", HEADER),
    ]
    .into_iter()
    .find(|(words_of, _)| words.contains(words_of))
    .map(|(_, id)| id)
}

/// The yaw of the placement whose descriptor is `descriptor`.
fn yaw_of(app: &App, descriptor: &str) -> f32 {
    app.world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.descriptor == descriptor)
        .unwrap_or_else(|| panic!("the map holds a `{descriptor}`"))
        .yaw
}

/// **Press `R` once, over `over`**, and answer which placement's yaw moved.
fn press_r(app: &mut App, over: Vec2) -> &'static str {
    let before: Vec<f32> = [FLOOR, WALL, HEADER].iter().map(|d| yaw_of(app, d)).collect();
    step(app, Frame { keys: vec![KeyCode::KeyR], pointer: Some(over) });
    step(app, Frame { pointer: Some(over), ..default() });
    let after: Vec<f32> = [FLOOR, WALL, HEADER].iter().map(|d| yaw_of(app, d)).collect();
    let turned: Vec<usize> = (0..3).filter(|i| before[*i] != after[*i]).collect();
    assert_eq!(turned.len(), 1, "`R` turned {} pieces: {before:?} became {after:?}", turned.len());
    [FLOOR, WALL, HEADER][turned[0]]
}

/// **The card names the piece `R` turns, with the keys, over an unlocked stack.**
///
/// Over a floor, a wall and a header at one spot the ray's nearest pick is the wall's own volume, so the
/// card must say what the resolver says — and `R` must turn exactly the piece the card named. The name
/// and the count are read off the card; the assertion is that the card and the resolver agree, because
/// a card that named a different piece would be believed.
#[test]
fn the_card_names_the_unlocked_piece_and_r_turns_it() {
    let mut app = editor("unlocked");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    rest(&mut app, over);

    let (_, words) = card_words(&mut app).unwrap_or_else(|| {
        panic!(
            "no card stands after {} ms of a still pointer over the stack: the card is what #740 asks \
             for and it is not drawn",
            DWELL_MS
        )
    });
    let named = named_piece(&words).unwrap_or_else(|| panic!("the card names no piece of the stack: {words:?}"));
    // **Nothing is locked here**, so the unlocked answer is the resolver's own and lives in no resource
    // a test can read — what `R` turns is the answer, and the assertion below is that it is the piece
    // the card named.
    let place = ["1 of 3", "2 of 3", "3 of 3"].into_iter().find(|said| words.contains(said));
    assert!(place.is_some(), "the card says where in the stack the piece is: {words:?}");
    // **The keys are the census's own words**, never retyped here.
    for key in ["R", "T", "Y", "U", "[", "]"] {
        assert!(words.contains(key), "the card names the `{key}` key: {words:?}");
    }
    assert_eq!(press_r(&mut app, over), named, "`R` turns the piece the card named");
}

/// **`H` targets the bottom of the stack, and the card follows it.**
#[test]
fn the_card_follows_h_to_the_bottom_of_the_stack() {
    let mut app = editor("h_once");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    step(&mut app, Frame { keys: vec![KeyCode::KeyH], pointer: Some(over) });
    step(&mut app, Frame { pointer: Some(over), ..default() });
    let locked = target(&app).unwrap_or_else(|| panic!("`H` holds a target over the stack"));
    assert_eq!(locked, "site/floor@0", "`H` takes the stack's bottom first");

    rest(&mut app, over);
    let (_, words) = card_words(&mut app).unwrap_or_else(|| panic!("no card after the dwell over a locked target"));
    assert_eq!(named_piece(&words), Some(FLOOR), "the card names the locked piece: {words:?}");
    assert!(words.contains("1 of 3"), "the locked bottom is one of three: {words:?}");
    assert_eq!(press_r(&mut app, over), FLOOR, "`R` turns the piece the card named");
}

/// **`H` steps up the stack, and the card names the middle one on the second press.**
#[test]
fn the_card_names_the_middle_piece_after_two_presses_of_h() {
    let mut app = editor("h_twice");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    for _ in 0..2 {
        step(&mut app, Frame { keys: vec![KeyCode::KeyH], pointer: Some(over) });
        step(&mut app, Frame { pointer: Some(over), ..default() });
    }
    assert_eq!(target(&app).as_deref(), Some("site/wall@1"), "the second `H` steps to the wall, the middle of the three");

    rest(&mut app, over);
    let (_, words) = card_words(&mut app).unwrap_or_else(|| panic!("no card after the dwell over a locked target"));
    assert_eq!(named_piece(&words), Some(WALL), "the card names the piece `H` locked: {words:?}");
    assert!(words.contains("2 of 3"), "the middle of three: {words:?}");
    assert_eq!(press_r(&mut app, over), WALL, "`R` turns the piece the card named");
}

/// **A card names a piece nobody is pointing at nowhere**: the pointer moving takes it away.
///
/// `a_note_the_camera_pans_away_from_keeps_no_live_target`'s argument, one overlay over: a card left
/// standing after the pointer walked off names a piece the next keypress will not touch.
#[test]
fn the_card_goes_when_the_pointer_moves() {
    let mut app = editor("moves");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    rest(&mut app, over);
    assert!(card_words(&mut app).is_some(), "the card stands before the pointer moves");

    // Off the stack, and off the map's own ground: a corner of the viewport no piece is under.
    step(&mut app, Frame { pointer: Some(over + Vec2::new(220.0, 0.0)), ..default() });
    // **One frame, not a dwell**: the card is a transient overlay, and what ends it is the pointer.
    assert!(card_words(&mut app).is_none(), "a card left standing names a piece nobody points at");
}

/// **A card the person has not earned is not drawn**: nothing at a third of the dwell.
#[test]
fn nothing_stands_before_the_dwell_is_paid() {
    let mut app = editor("early");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    let frames = ((f32::from(u16::try_from(DWELL_MS).unwrap_or(u16::MAX)) / (FRAME_S * 1000.0)).floor() as usize) / 3;
    for _ in 0..frames {
        step(&mut app, Frame { pointer: Some(over), ..default() });
    }
    assert!(
        card_words(&mut app).is_none(),
        "a card stood after {} of the {DWELL_MS} ms a still pointer owes first: the dwell is the \
         transaction cost ToolClips measured, and drawing early is a card that chases the mouse",
        frames as f32 * FRAME_S * 1000.0
    );
}

/// **What the drawn card is, and how big**, so the director's still has the numbers a reader reads:
/// the anchor stands on the piece's own box, and the card hangs under it.
#[test]
fn the_card_stands_on_the_pieces_box_and_hangs_under_it() {
    let mut app = editor("drawn");
    let over = pixel_over(&mut app, (0.0, 0.0));
    put_the_brush_down(&mut app, over);
    rest(&mut app, over);
    // **A frame more than the spawn**: a popover is born hidden and gooey reveals it the frame after it
    // is styled and laid out, so the card is drawn on the next frame rather than the one it is spawned.
    step(&mut app, Frame { pointer: Some(over), ..default() });
    step(&mut app, Frame { pointer: Some(over), ..default() });

    let (anchor, anchor_size) = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(Entity, &ComputedNode), With<DwellAnchor>>();
        let found: Vec<(Entity, Vec2)> = q.iter(world).map(|(e, n)| (e, n.size() * n.inverse_scale_factor())).collect();
        assert_eq!(found.len(), 1, "one anchor stands on the piece's box: {found:?}");
        found[0]
    };
    let card = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(Entity, &ComputedNode), With<DwellCard>>();
        let found: Vec<(Entity, Vec2)> = q.iter(world).map(|(e, n)| (e, n.size() * n.inverse_scale_factor())).collect();
        assert_eq!(found.len(), 1, "one card stands: {found:?}");
        found[0]
    };
    assert!(card.1.x > 1.0 && card.1.y > 1.0, "the card is laid out: {:?}", card.1);
    let under = {
        let world = app.world_mut();
        let mut q = world.query::<&ChildOf>();
        q.get(world, card.0).map(|p| p.parent()).ok()
    };
    assert_eq!(under, Some(anchor), "the card is the piece's box's own popover, not a free-floating panel");
    let words = card_words(&mut app).expect("the card stands").1;
    eprintln!(
        "dwell card: anchor {:.0} x {:.0} px, card {:.0} x {:.0} px, words {words:?}",
        anchor_size.x,
        anchor_size.y,
        card.1.x,
        card.1.y
    );
}
