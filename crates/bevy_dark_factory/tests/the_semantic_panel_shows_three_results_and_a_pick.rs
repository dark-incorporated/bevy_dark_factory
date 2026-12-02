//! **Describe a sound, see three tracks, pick one** (dark-incorporated/bevy_siren#32).
//!
//! The Sound workspace's SEMANTIC section is a description field, a Search button, the three tracks the crate's `search_music`
//! returns (each with its score, the breakdown of that score and where the track came from), and a Pick on each row. The picked
//! track is the anchor of the compatibility view, which lists the music and the effects that fit beside it. Each of the three
//! lists is empty, loading or failed in words a person reads; an index that is missing or was refused shows its reason and is
//! never an empty list.
//!
//! The crate's search needs the ONNX Runtime, so the panel asks a [`MusicLibrary`]; these tests supply one that answers from a
//! table, which is exactly what the panel's own adapter over the crate's tool surface is held to.
#![cfg(feature = "bevy_siren")]

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::ui_widgets::{Activate, ValueChange};
use bevy_dark_factory::harness;
use bevy_dark_factory::semantic_panel::{
    AssetId, DescriptionField, EffectsList, Found, Library, LibraryRefused, Listing, MusicLibrary, MusicList,
    PaletteList, PickButton, Provenance, ResultsList, ScorePart, SearchButton, SemanticPanel, Track,
};

use crate::fixtures;
use crate::settle_support;

/// The two window shapes the issue names, physical texels.
const WINDOWS: [(u32, u32); 2] = [(1280, 720), (1920, 1080)];

/// A track the fake library holds: id, name, score, and whether its provenance was recorded.
const LIBRARY: [(u64, &str, f32, bool); 5] = [
    (0x1111_aaaa_0000_0001, "rain_on_a_tin_roof.ogg", 0.81, true),
    (0x2222_bbbb_0000_0002, "drizzle_on_leaves.ogg", 0.64, true),
    (0x3333_cccc_0000_0003, "kitchen_tap.ogg", 0.42, false),
    (0x4444_dddd_0000_0004, "distant_thunder.ogg", 0.40, true),
    (0x5555_eeee_0000_0005, "wind_in_pines.ogg", 0.31, true),
];

fn track(row: (u64, &str, f32, bool)) -> Track {
    let (id, name, score, recorded) = row;
    Track {
        asset: AssetId(id),
        name: name.to_owned(),
        score,
        similarity: score + 0.1,
        parts: vec![
            ScorePart { signal: "semantic".to_owned(), raw: Some(score + 0.1), weight: 0.7, contribution: score * 0.7 },
            ScorePart { signal: "acoustic".to_owned(), raw: Some(0.5), weight: 0.3, contribution: 0.15 },
            ScorePart { signal: "tempo".to_owned(), raw: None, weight: 0.0, contribution: 0.0 },
        ],
        provenance: if recorded {
            Provenance {
                licence: Some("CC0-1.0".to_owned()),
                source: Some("freesound.org/pack/rain".to_owned()),
                author: Some("A. Recordist".to_owned()),
            }
        } else {
            Provenance::default()
        },
    }
}

/// What the fake was asked, so a test reads what the panel sent and not only what it drew.
#[derive(Default)]
struct Asked {
    searches: Vec<(String, usize)>,
    music: Vec<(AssetId, usize)>,
    sfx: Vec<(AssetId, usize)>,
}

/// A library that answers from [`LIBRARY`]; one that `refuses` says why to every call; one with a `gate` holds a search until the
/// test lets it go, so the loading state can be seen.
struct Fake {
    asked: Arc<Mutex<Asked>>,
    refuses: Option<String>,
    gate: Option<Mutex<Receiver<()>>>,
}

impl Fake {
    fn new() -> (Fake, Arc<Mutex<Asked>>) {
        let asked = Arc::new(Mutex::new(Asked::default()));
        (Fake { asked: asked.clone(), refuses: None, gate: None }, asked)
    }

    fn refusing(why: &str) -> Fake {
        Fake { asked: Arc::default(), refuses: Some(why.to_owned()), gate: None }
    }

    fn gated() -> (Fake, Sender<()>) {
        let (sender, receiver) = channel();
        (Fake { asked: Arc::default(), refuses: None, gate: Some(Mutex::new(receiver)) }, sender)
    }

    fn answer(&self, rows: impl Iterator<Item = (u64, &'static str, f32, bool)>, k: usize) -> Result<Found, LibraryRefused> {
        if let Some(why) = &self.refuses {
            return Err(LibraryRefused(why.clone()));
        }
        let tracks: Vec<Track> = rows.take(k).map(track).collect();
        Ok(Found { tracks, summary: "2 below the floor".to_owned() })
    }
}

impl MusicLibrary for Fake {
    fn search_music(&self, description: &str, k: usize) -> Result<Found, LibraryRefused> {
        if let Some(gate) = &self.gate {
            let _ = gate.lock().map(|gate| gate.recv());
        }
        self.asked.lock().expect("the test's own lock").searches.push((description.to_owned(), k));
        self.answer(LIBRARY.into_iter(), k)
    }

    fn compatible_music(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused> {
        self.asked.lock().expect("the test's own lock").music.push((anchor, k));
        self.answer(LIBRARY.into_iter().filter(|row| AssetId(row.0) != anchor).rev(), k)
    }

    fn compatible_sfx(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused> {
        self.asked.lock().expect("the test's own lock").sfx.push((anchor, k));
        self.answer(LIBRARY.into_iter().filter(|row| AssetId(row.0) != anchor), k)
    }

    fn audition(&self, _asset: AssetId) -> Result<String, LibraryRefused> {
        Ok("rain".to_owned())
    }
}

/// The Sound workspace of a project that has never chosen anything, with `library` open.
fn editor(tag: &str, library: Library) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("floor", "alpha").build("m");
    let mut app = harness::build_headless_at(&root, "m", None, bevy_dark_factory::tiles::Mode::Sound).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app.world_mut().resource_mut::<SemanticPanel>().library_opened(library);
    settle_support::settle(&mut app);
    app
}

fn one_of<T: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<T>>().iter(world).collect();
    assert_eq!(found.len(), 1, "the Sound workspace draws exactly one `{}`", std::any::type_name::<T>());
    found[0]
}

fn activate(app: &mut App, entity: Entity) {
    app.world_mut().commands().trigger(Activate { entity });
    app.update();
}

/// Every word under `root`, in spawn order.
fn words(app: &App, root: Entity) -> Vec<String> {
    fn walk(world: &World, entity: Entity, out: &mut Vec<String>) {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(kids) = world.get::<Children>(entity) {
            for kid in kids.iter() {
                walk(world, kid, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(app.world(), root, &mut out);
    out
}

fn drawn<T: Component>(app: &mut App) -> Vec<String> {
    let list = one_of::<T>(app);
    words(app, list)
}

/// Describe `what` in the field, the way a person does: the value, and Enter.
fn describe(app: &mut App, what: &str) {
    let field = one_of::<DescriptionField>(app);
    app.world_mut().commands().trigger(ValueChange { source: field, value: what.to_owned(), is_final: true });
    app.update();
}

fn search_until_ready(app: &mut App, what: &str) {
    describe(app, what);
    settle_support::until(app, "the three results are drawn", |app| matches!(app.world().resource::<SemanticPanel>().results, Listing::Ready(_)));
    settle_support::settle(app);
}

fn pick_buttons(app: &mut App) -> Vec<(AssetId, Entity)> {
    let world = app.world_mut();
    let mut found: Vec<(AssetId, Entity)> = world.query::<(Entity, &PickButton)>().iter(world).map(|(e, b)| (b.0, e)).collect();
    found.sort();
    found
}

/// **A description returns three rows, each with its provenance and its score** — and the breakdown of that score, so a person
/// chooses without another round trip. The library holds five tracks and the panel asks for three.
#[test]
fn a_description_returns_three_rows_each_with_its_score_and_provenance() {
    let (fake, asked) = Fake::new();
    let mut app = editor("semantic_three", Library::of(fake));

    let before = drawn::<ResultsList>(&mut app);
    assert!(
        before.iter().any(|line| line.contains("Describe a sound")),
        "nothing asked yet says what to do, instead of drawing nothing: {before:?}"
    );

    search_until_ready(&mut app, "  rain on a tin roof  ");
    assert_eq!(
        asked.lock().expect("the test's own lock").searches,
        vec![("rain on a tin roof".to_owned(), 3)],
        "the panel asks the crate's `search_music` for the trimmed description and at most three tracks"
    );

    let lines = drawn::<ResultsList>(&mut app);
    for (number, row) in LIBRARY.iter().take(3).enumerate() {
        let (id, name, score, recorded) = *row;
        let headline = lines
            .iter()
            .find(|line| line.starts_with(&format!("{}. {name}", number + 1)))
            .unwrap_or_else(|| panic!("row {} names `{name}`: {lines:?}", number + 1));
        assert!(headline.contains(&format!("score {score:.2}")), "the row shows its score: {headline}");
        assert!(headline.contains(&AssetId(id).to_string()[..8]), "the row shows the id it is chosen by: {headline}");
        let provenance = if recorded { "CC0-1.0 · freesound.org/pack/rain · by A. Recordist" } else { "provenance not recorded" };
        assert!(lines.iter().any(|line| line == provenance), "row {} shows where it came from, `{provenance}`: {lines:?}", number + 1);
    }
    assert!(
        lines.iter().any(|line| line == &format!("semantic {:.2} · acoustic 0.15 · tempo n/a", 0.81 * 0.7)),
        "the score is broken down by signal, and a signal that was not measured says n/a and not zero: {lines:?}"
    );
    assert!(!lines.iter().any(|line| line.contains("distant_thunder") || line.contains("wind_in_pines")), "a fourth and fifth track are not drawn: {lines:?}");
}

/// **Picking a row makes it the anchor, and the compatibility view shows its music and its effects**, each as the same kind of
/// row, asked of the crate about that anchor and no other.
#[test]
fn picking_a_row_shows_its_compatible_music_and_effects() {
    let (fake, asked) = Fake::new();
    let mut app = editor("semantic_pick", Library::of(fake));

    let compatible = drawn::<MusicList>(&mut app);
    assert!(compatible.iter().any(|line| line.contains("Pick a track")), "before a pick the view says what to do: {compatible:?}");

    search_until_ready(&mut app, "rain on a tin roof");
    let second = AssetId(LIBRARY[1].0);
    let button = pick_buttons(&mut app).into_iter().find(|(id, _)| *id == second).expect("a Pick on the second row").1;
    activate(&mut app, button);

    assert_eq!(app.world().resource::<SemanticPanel>().anchor, Some(second), "the pick is the anchor");
    settle_support::until(&mut app, "the compatible music and effects are listed", |app| {
        let panel = app.world().resource::<SemanticPanel>();
        matches!(panel.music, Listing::Ready(_)) && matches!(panel.effects, Listing::Ready(_))
    });
    settle_support::settle(&mut app);
    {
        let asked = asked.lock().expect("the test's own lock");
        assert_eq!(asked.music, vec![(second, 3)], "the crate is asked for three pieces of music beside the anchor");
        assert_eq!(asked.sfx, vec![(second, 6)], "and for six effects beside it");
    }

    let music = drawn::<MusicList>(&mut app);
    assert!(music.iter().any(|line| line.starts_with("1. wind_in_pines.ogg")), "the music rows are the crate's answer, best first: {music:?}");
    assert!(!music.iter().any(|line| line.contains("drizzle_on_leaves")), "the anchor is not offered as its own neighbour: {music:?}");
    let effects = drawn::<EffectsList>(&mut app);
    assert!(effects.iter().any(|line| line.starts_with("1. rain_on_a_tin_roof.ogg")), "the effect rows are the crate's answer: {effects:?}");
    assert!(
        drawn::<ResultsList>(&mut app).iter().any(|line| line.contains(&format!("anchor {second}"))),
        "the results say which track is the anchor"
    );
    let rows: Vec<Entity> = pick_buttons(&mut app).into_iter().map(|(_, entity)| entity).collect();
    let marked: Vec<String> = rows.into_iter().flat_map(|row| words(&app, row)).collect();
    assert_eq!(marked.iter().filter(|label| label.as_str() == "Picked").count(), 1, "exactly one row reads Picked: {marked:?}");
    let _ = one_of::<PaletteList>(&mut app);
}

/// **Each of the three lists has an empty, a loading and a failed state**, and a library that is missing or refused says why in
/// its own words: an empty list is a fact about the library, and a failure is never drawn as one.
#[test]
fn each_list_has_an_empty_a_loading_and_a_failed_state() {
    // **Loading**: the library is working, and the list says so until it answers.
    let (gated, release) = Fake::gated();
    let mut app = editor("semantic_loading", Library::of(gated));
    // The Search button, not Enter: the field's value is typed, and the button is what asks.
    let field = one_of::<DescriptionField>(&mut app);
    app.world_mut().commands().trigger(ValueChange { source: field, value: "rain".to_owned(), is_final: false });
    app.update();
    assert_eq!(app.world().resource::<SemanticPanel>().results, Listing::Empty, "typing alone asks nothing of the library");
    let search = one_of::<SearchButton>(&mut app);
    activate(&mut app, search);
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<SemanticPanel>().results, Listing::Loading);
    assert_eq!(drawn::<ResultsList>(&mut app), vec!["Searching…".to_owned()], "a search that has not answered says it is working");
    release.send(()).expect("the search is waiting on its gate");
    settle_support::until(&mut app, "the gated search answers", |app| matches!(app.world().resource::<SemanticPanel>().results, Listing::Ready(_)));
    settle_support::settle(&mut app);
    assert_eq!(drawn::<ResultsList>(&mut app).iter().filter(|line| line.contains(" score ")).count(), 3, "and then three rows replace the note");

    // **Failed, the index is missing**: the library could not be opened, so every list says why.
    let missing = "the index in assets/audio is missing: build it with `siren-index assets/audio`";
    let mut app = editor("semantic_missing", Library::Unavailable(missing.to_owned()));
    describe(&mut app, "rain");
    settle_support::settle(&mut app);
    assert_eq!(drawn::<ResultsList>(&mut app), vec![format!("failed: {missing}")], "a missing index shows the reason, not an empty list");
    let pick_free = pick_buttons(&mut app);
    assert!(pick_free.is_empty(), "a failure draws no row to pick: {pick_free:?}");

    // **Failed, the index is refused**: opened, and the crate says the search cannot be answered.
    let refused = "the index was built by another model (clap-v1), and this build reads clap-v2";
    let mut app = editor("semantic_refused", Library::of(Fake::refusing(refused)));
    describe(&mut app, "rain");
    settle_support::until(&mut app, "the refusal arrives", |app| matches!(app.world().resource::<SemanticPanel>().results, Listing::Failed(_)));
    settle_support::settle(&mut app);
    assert_eq!(drawn::<ResultsList>(&mut app), vec![format!("failed: {refused}")], "a refused index shows the crate's own reason");
    // The compatibility view fails the same way when an anchor restored from the project's file meets a refused library.
    app.world_mut().resource_mut::<SemanticPanel>().pick(AssetId(LIBRARY[0].0));
    settle_support::until(&mut app, "the compatible lists fail with the reason", |app| {
        let panel = app.world().resource::<SemanticPanel>();
        matches!(panel.music, Listing::Failed(_)) && matches!(panel.effects, Listing::Failed(_))
    });
    settle_support::settle(&mut app);
    assert_eq!(drawn::<MusicList>(&mut app), vec![format!("failed: {refused}")]);
    assert_eq!(drawn::<EffectsList>(&mut app), vec![format!("failed: {refused}")]);

    // **Empty**: a description with no words is refused by name and is not sent.
    let (fake, asked) = Fake::new();
    let mut app = editor("semantic_blank", Library::of(fake));
    describe(&mut app, "   ");
    settle_support::settle(&mut app);
    let blank = drawn::<ResultsList>(&mut app);
    assert!(blank.iter().any(|line| line.starts_with("failed: the description is empty")), "an empty description is named: {blank:?}");
    assert!(asked.lock().expect("the test's own lock").searches.is_empty(), "and nothing was asked of the library");

    // **A build or project with no library at all** says what is missing and not that nothing matched.
    let root = fixtures::Fixture::new(&format!("semantic_nolibrary_{}", std::process::id())).descriptor("floor", "alpha").build("m");
    let mut app = harness::build_headless_at(&root, "m", None, bevy_dark_factory::tiles::Mode::Sound).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    describe(&mut app, "rain");
    settle_support::settle(&mut app);
    let none = drawn::<ResultsList>(&mut app);
    assert!(none.len() == 1 && none[0].starts_with("failed: "), "no library is a failure with a reason: {none:?}");
}

/// **The rows are drawn, inside the panel, at 1280 x 720 and at 1920 x 1080** (the issue's "screenshot-verified" sizes, read as
/// laid-out nodes): every line of every list has a width and sits between the panel's own left and right edges, so the row is not
/// clipped by the window and the panel is not wider than the window.
#[test]
fn the_rows_are_laid_inside_the_panel_at_both_window_sizes() {
    for (width, height) in WINDOWS {
        let (fake, _asked) = Fake::new();
        let mut app = editor(&format!("semantic_size_{width}"), Library::of(fake));
        harness::resize_surface(&mut app, width, height).unwrap_or_else(|e| panic!("{e}"));
        settle_support::settle(&mut app);
        search_until_ready(&mut app, "rain on a tin roof");
        let button = pick_buttons(&mut app).first().expect("a Pick on the first row").1;
        activate(&mut app, button);
        settle_support::until(&mut app, "the compatible lists are listed", |app| {
            let panel = app.world().resource::<SemanticPanel>();
            matches!(panel.music, Listing::Ready(_)) && matches!(panel.effects, Listing::Ready(_))
        });
        settle_support::settle(&mut app);

        let rect = |app: &App, entity: Entity| -> (f32, f32, f32, f32) {
            let node = app.world().get::<ComputedNode>(entity).unwrap_or_else(|| panic!("{entity} is not laid out"));
            let centre = app.world().get::<UiGlobalTransform>(entity).map_or(Vec2::ZERO, |t| t.translation);
            let (size, centre) = (node.size() * node.inverse_scale_factor(), centre * node.inverse_scale_factor());
            (centre.x - size.x / 2.0, centre.y - size.y / 2.0, size.x, size.y)
        };
        let panel = one_of::<bevy_dark_factory::workspace_panels::SoundRoot>(&mut app);
        let (panel_x, _, panel_w, _) = rect(&app, panel);
        let window_logical_w = width as f32 / 1.2;
        assert!(panel_w > 0.0 && panel_x >= -0.5 && panel_x + panel_w <= window_logical_w + 0.5, "{width}x{height}: the panel is inside the window: {:?}", rect(&app, panel));

        let lines: Vec<Entity> = {
            let world = app.world_mut();
            let mut texts = world.query::<(Entity, &Text, &ChildOf)>();
            let in_a_list: Vec<Entity> = [one_of_in(world, 0), one_of_in(world, 1), one_of_in(world, 2)].into_iter().flatten().collect();
            texts.iter(world).filter(|(entity, _, _)| is_under(world, *entity, &in_a_list)).map(|(entity, _, _)| entity).collect()
        };
        assert!(lines.len() >= 3 * 3 + 2 * 3, "{width}x{height}: the results and both compatible lists drew their lines: {}", lines.len());
        for line in lines {
            let (x, _, w, h) = rect(&app, line);
            assert!(w > 0.0 && h > 0.0, "{width}x{height}: a line has a size: {:?}", rect(&app, line));
            assert!(
                x >= panel_x - 0.5 && x + w <= panel_x + panel_w + 0.5,
                "{width}x{height}: a line `{:?}` stays between the panel's edges ({panel_x}..{}): x {x}, width {w}",
                app.world().get::<Text>(line).map(|t| t.0.clone()),
                panel_x + panel_w
            );
        }
    }
}

fn one_of_in(world: &mut World, which: usize) -> Option<Entity> {
    match which {
        0 => world.query_filtered::<Entity, With<ResultsList>>().iter(world).next(),
        1 => world.query_filtered::<Entity, With<MusicList>>().iter(world).next(),
        _ => world.query_filtered::<Entity, With<EffectsList>>().iter(world).next(),
    }
}

fn is_under(world: &World, mut entity: Entity, roots: &[Entity]) -> bool {
    loop {
        if roots.contains(&entity) {
            return true;
        }
        match world.get::<ChildOf>(entity) {
            Some(parent) => entity = parent.parent(),
            None => return false,
        }
    }
}
