//! **A result row is auditioned through the crate's own buses** (dark-incorporated/bevy_siren#33).
//!
//! Comparing three tracks means hearing each in the mix it will sit in. A row's Audition is therefore not a second way to play
//! a sound: it puts the row's cue into the crate's cue table and writes the crate's `Play`, the path the Sound panel's own
//! Audition button takes (`audio_panel::start_audition`), so the bus, its gain and the voice budget decide and the crate's log
//! answers. The panel shows the bus against the budget and the log entry, and shows a refusal — the library's, or the crate's —
//! in words instead of swallowing it.
#![cfg(feature = "bevy_siren")]

use std::sync::Arc;

use bevy::audio::AudioSource;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ValueChange};
use bevy_dark_factory::harness;
use bevy_dark_factory::semantic_panel::{
    AssetId, Asked, DescriptionField, EFFECTS_BUS, Found, Library, LibraryRefused, Listing, MUSIC_BUS, MusicLibrary, PickButton,
    Provenance, ResultsList, RowAuditionButton, ScorePart, SemanticPanel, Track,
};
use bevy_siren::{CueTable, SirenLog, SirenSounds};

use crate::fixtures;
use crate::settle_support;

/// The mix the project declares: both buses the rows play on, and a budget a person can see.
const MIX: &str = r#"{settings: {max_voices: 4, buses: [{name: "Music"}, {name: "Effects"}], ducks: []}}"#;

/// The asset whose file the library cannot find.
const LOST: AssetId = AssetId(0x2222_bbbb_0000_0002);

/// The one sound every audition of the library plays: the key the crate's `SirenSounds` holds.
const SOUND: &str = "rain.wav";

/// What the crate holds for the sound: some bytes. **This workspace enables none of Bevy's audio formats** (`harness.rs` says
/// so), so no bytes decode here and the crate's answer to a play is its own decision about them, which is what the panel shows;
/// the panel is tested on what it shows of that answer and not on whether a codec is built.
const SOUND_BYTES: [u8; 64] = [0; 64];

struct Fake;

fn track(id: u64, name: &str, score: f32) -> Track {
    Track {
        asset: AssetId(id),
        name: name.to_owned(),
        score,
        similarity: score,
        parts: vec![ScorePart { signal: "semantic".to_owned(), raw: Some(score), weight: 1.0, contribution: score }],
        provenance: Provenance::default(),
    }
}

impl MusicLibrary for Fake {
    fn search_music(&self, _description: &str, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: vec![track(0x1111_aaaa_0000_0001, "rain.ogg", 0.8), track(LOST.0, "lost.ogg", 0.6)], summary: String::new() })
    }

    fn compatible_music(&self, _anchor: AssetId, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: vec![track(0x3333_cccc_0000_0003, "pad.ogg", 0.5)], summary: String::new() })
    }

    fn compatible_sfx(&self, _anchor: AssetId, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: vec![track(0x4444_dddd_0000_0004, "drip.ogg", 0.5)], summary: String::new() })
    }

    fn audition(&self, asset: AssetId) -> Result<String, LibraryRefused> {
        if asset == LOST {
            return Err(LibraryRefused(format!("asset {asset} is indexed but no file on disk holds it: the library changed since the index was built, so rebuild it")));
        }
        Ok(SOUND.to_owned())
    }
}

/// The Sound workspace with `library` open. With `sound_held`, the crate's map already holds the sound's bytes, as a project's
/// sounds are once the asset server has them; without, the asset server is asked for a file the project does not ship.
fn editor(tag: &str, mix: &str, sound_held: bool) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("floor", "alpha").build("m");
    let family = root.join("family");
    std::fs::create_dir_all(&family).unwrap_or_else(|e| panic!("{family:?}: {e}"));
    std::fs::write(family.join(bevy_dark_factory::audio_panel::FILE), mix).unwrap_or_else(|e| panic!("{e}"));
    let mut app = harness::build_headless_at(&root, "m", None, bevy_dark_factory::tiles::Mode::Sound).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    if sound_held {
        let handle = app.world_mut().resource_mut::<Assets<AudioSource>>().add(AudioSource { bytes: Arc::from(SOUND_BYTES.as_slice()) });
        app.world_mut().resource_mut::<SirenSounds>().insert(SOUND, handle);
    }
    app.world_mut().resource_mut::<SemanticPanel>().library_opened(Library::of(Fake));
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

fn search(app: &mut App) {
    let field = one_of::<DescriptionField>(app);
    app.world_mut().commands().trigger(ValueChange { source: field, value: "rain".to_owned(), is_final: true });
    settle_support::until(app, "the results are drawn", |app| matches!(app.world().resource::<SemanticPanel>().results, Listing::Ready(_)));
    settle_support::settle(app);
}

fn audition_button(app: &mut App, asset: AssetId) -> (Entity, &'static str) {
    let world = app.world_mut();
    world
        .query::<(Entity, &RowAuditionButton)>()
        .iter(world)
        .find(|(_, button)| button.0 == asset)
        .map(|(entity, button)| (entity, button.1))
        .unwrap_or_else(|| panic!("a row for {asset} has an Audition button"))
}

fn results_lines(app: &mut App) -> Vec<String> {
    let list = one_of::<ResultsList>(app);
    words(app, list)
}

fn cue_for(asset: AssetId) -> String {
    format!("audition.{asset}")
}

/// **Auditioning a row plays it through the crate** — the cue is in the crate's table on the row's bus, the crate answers in its
/// log (`Played`, or the refusal its decoder gives for the bytes it is handed), and the panel shows the bus against the budget and that log entry under the row. A music row plays on `Music`; an
/// effect row of the compatibility view plays on `Effects`.
#[test]
fn auditioning_a_row_plays_it_and_the_panel_shows_the_log_entry() {
    let mut app = editor("audition_row", MIX, true);
    search(&mut app);
    let rain = AssetId(0x1111_aaaa_0000_0001);
    let (button, bus) = audition_button(&mut app, rain);
    assert_eq!(bus, MUSIC_BUS, "a result row is music, so it plays on the Music bus");
    activate(&mut app, button);

    let cue = cue_for(rain);
    {
        let table = app.world().resource::<CueTable>();
        let held = table.get(&cue).unwrap_or_else(|| panic!("the row's cue `{cue}` is in the crate's cue table"));
        assert_eq!((held.bus.as_str(), held.max_instances), ("Music", 1), "the cue plays on the row's bus, one instance at a time");
        assert_eq!(held.sounds.iter().map(|slot| slot.sound.as_str()).collect::<Vec<_>>(), vec![SOUND], "and plays the sound the library named");
    }
    settle_support::until(&mut app, "the crate logs what it did with the play", |app| {
        app.world().resource::<SirenLog>().recent(SirenLog::CAPACITY).any(|entry| entry.cue() == cue)
    });
    settle_support::settle(&mut app);

    let logged = app.world().resource::<SirenLog>().recent(SirenLog::CAPACITY).find(|entry| entry.cue() == cue).expect("logged").clone();
    assert!(
        matches!(logged, bevy_siren::Entry::Played { .. } | bevy_siren::Entry::Refused { .. }),
        "the crate answered the play, one way or the other: {}",
        logged.line()
    );
    let entry = logged.line();
    let lines = results_lines(&mut app);
    assert!(lines.iter().any(|line| line == &entry), "the panel shows the crate's own log entry under the row: `{entry}` in {lines:?}");
    assert!(
        lines.iter().any(|line| line.starts_with("bus Music") && line.ends_with("of 4 voices")),
        "the panel shows the bus the audition is on and its voices against the project's budget: {lines:?}"
    );
    assert!(matches!(app.world().resource::<SemanticPanel>().auditions.get(&rain), Some(Asked::Started { bus, .. }) if bus == "Music"));

    // **The compatibility view's effect rows play on the Effects bus**, through the same path.
    let pick = {
        let world = app.world_mut();
        world.query::<(Entity, &PickButton)>().iter(world).find(|(_, button)| button.0 == rain).map(|(entity, _)| entity).expect("a Pick on the row")
    };
    activate(&mut app, pick);
    settle_support::until(&mut app, "the effects are listed", |app| matches!(app.world().resource::<SemanticPanel>().effects, Listing::Ready(_)));
    settle_support::settle(&mut app);
    let drip = AssetId(0x4444_dddd_0000_0004);
    let (drip_button, bus) = audition_button(&mut app, drip);
    assert_eq!(bus, EFFECTS_BUS, "an effect row plays on the Effects bus");
    activate(&mut app, drip_button);
    assert_eq!(app.world().resource::<CueTable>().get(&cue_for(drip)).map(|cue| cue.bus.clone()), Some("Effects".to_owned()));
}

/// **A refusal is shown, not swallowed**, whoever makes it: the library, before the crate is asked (no file holds the asset), and
/// the crate, after (the sound's file is not in the project). Each reads as a sentence under its row, and the library's refusal
/// starts no voice.
#[test]
fn a_refused_audition_shows_the_reason_in_the_panel() {
    // **The library refuses**: the asset is indexed but nothing on disk holds it.
    let mut app = editor("audition_refused_by_library", MIX, true);
    search(&mut app);
    let (button, _) = audition_button(&mut app, LOST);
    activate(&mut app, button);
    settle_support::settle(&mut app);
    let lines = results_lines(&mut app);
    assert!(
        lines.iter().any(|line| line.starts_with("audition refused: asset ") && line.contains("no file on disk holds it")),
        "the library's reason is the row's own line: {lines:?}"
    );
    assert!(app.world().resource::<CueTable>().get(&cue_for(LOST)).is_none(), "a refused audition puts no cue in the table");
    assert!(
        !app.world().resource::<SirenLog>().recent(SirenLog::CAPACITY).any(|entry| entry.cue() == cue_for(LOST)),
        "and starts no play, so the crate has nothing to answer"
    );

    // **The crate refuses**: the sound's file is not in the project, and the crate's log says so under the row.
    let mut app = editor("audition_refused_by_crate", MIX, false);
    search(&mut app);
    let rain = AssetId(0x1111_aaaa_0000_0001);
    let (button, _) = audition_button(&mut app, rain);
    activate(&mut app, button);
    let cue = cue_for(rain);
    settle_support::until(&mut app, "the crate logs the refusal", |app| {
        app.world().resource::<SirenLog>().recent(SirenLog::CAPACITY).any(|entry| entry.cue() == cue)
    });
    settle_support::settle(&mut app);
    let lines = results_lines(&mut app);
    assert!(
        lines.iter().any(|line| line.contains("refused") && line.contains(&cue) && line.contains(SOUND)),
        "the crate's refusal names the cue and the sound it could not play: {lines:?}"
    );
}

/// **The Sound panel's own Audition still plays** through `start_audition`, the path the rows share: a cue the file names is
/// auditioned with the same call and the same status line, so the shared function did not change what the button does.
#[test]
fn the_sound_panels_audition_button_still_plays_its_cue() {
    let text = format!(r#"{{settings: {{max_voices: 4, buses: [{{name: "Effects"}}], ducks: []}}, cues: {{cues: [{{name: "ui.click", sounds: [{{sound: "{SOUND}"}}]}}]}}}}"#);
    let mut app = editor("audition_button", &text, true);
    let button = one_of::<bevy_dark_factory::audio_panel::AuditionButton>(&mut app);
    app.world_mut().resource_mut::<bevy_dark_factory::world_lists::SelectedCue>().0 = Some("ui.click".to_owned());
    activate(&mut app, button);
    settle_support::until(&mut app, "the crate logs the button's play", |app| {
        app.world().resource::<SirenLog>().recent(SirenLog::CAPACITY).any(|entry| entry.cue() == "ui.click")
    });
}
