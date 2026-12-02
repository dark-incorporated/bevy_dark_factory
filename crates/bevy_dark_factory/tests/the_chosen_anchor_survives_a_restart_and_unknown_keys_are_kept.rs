//! **A choice made in the semantic panel survives closing it** (dark-incorporated/bevy_siren#34).
//!
//! The anchor and the palette are a fourth kind of data in the project's `family/bevy_siren.yaml`, beside the mix, the cues and the
//! adaptive score. The file is additive and loses nothing: a file written before the section existed loads with an empty palette, a
//! save of the choice leaves every other section as it was read, and a key the editor does not know is refused by name rather than
//! dropped by the next save (a reader with fewer fields than the writer silently deletes data; this editor has been that reader).
#![cfg(feature = "bevy_siren")]

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ValueChange};
use bevy_dark_factory::audio_panel::{self, SemanticChoice, SirenFile};
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::harness;
use bevy_dark_factory::semantic_panel::{
    AssetId, DescriptionField, Found, KeepButton, Library, LibraryRefused, Listing, MusicLibrary, PickButton,
    Provenance, ScorePart, SemanticPanel, Track,
};

use crate::fixtures;
use crate::settle_support;

const RAIN: AssetId = AssetId(0x1111_aaaa_0000_0001);
const DRIZZLE: AssetId = AssetId(0x2222_bbbb_0000_0002);

/// A file as a project shipped it before the semantic section existed: the mix, the cues and the adaptive score.
const BEFORE: &str = r#"{settings: {max_voices: 8, buses: [{name: "Music"}, {name: "Effects"}], ducks: []}, cues: {cues: [{name: "ui.click", sounds: [{sound: "click"}]}]}, music: {layers: [{name: "base", cue: "ui.click", gain_db: -3.0}], tempo_bpm: 90.0, beats_per_bar: 4.0}}"#;

struct Fake;

fn track(id: AssetId, name: &str) -> Track {
    Track {
        asset: id,
        name: name.to_owned(),
        score: 0.5,
        similarity: 0.5,
        parts: vec![ScorePart { signal: "semantic".to_owned(), raw: Some(0.5), weight: 1.0, contribution: 0.5 }],
        provenance: Provenance::default(),
    }
}

impl MusicLibrary for Fake {
    fn search_music(&self, _description: &str, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: vec![track(RAIN, "rain.ogg"), track(DRIZZLE, "drizzle.ogg")], summary: String::new() })
    }

    fn compatible_music(&self, _anchor: AssetId, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: vec![track(DRIZZLE, "pad.ogg")], summary: String::new() })
    }

    fn compatible_sfx(&self, _anchor: AssetId, _k: usize) -> Result<Found, LibraryRefused> {
        Ok(Found { tracks: Vec::new(), summary: "none".to_owned() })
    }

    fn audition(&self, _asset: AssetId) -> Result<String, LibraryRefused> {
        Ok("rain.ogg".to_owned())
    }
}

fn project(tag: &str, file: Option<&str>) -> std::path::PathBuf {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("floor", "alpha").build("m");
    if let Some(file) = file {
        let family = root.join("family");
        std::fs::create_dir_all(&family).unwrap_or_else(|e| panic!("{family:?}: {e}"));
        std::fs::write(family.join(audio_panel::FILE), file).unwrap_or_else(|e| panic!("{e}"));
    }
    root
}

fn file_of(root: &std::path::Path) -> std::path::PathBuf {
    root.join("family").join(audio_panel::FILE)
}

fn open(root: &std::path::Path) -> App {
    let mut app = harness::build_headless_at(root, "m", None, bevy_dark_factory::tiles::Mode::Sound).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app.world_mut().resource_mut::<SemanticPanel>().library_opened(Library::of(Fake));
    settle_support::settle(&mut app);
    app
}

fn press<T: Component>(app: &mut App, matching: impl Fn(&T) -> bool) {
    let entity = {
        let world = app.world_mut();
        world.query::<(Entity, &T)>().iter(world).find(|(_, component)| matching(component)).map(|(entity, _)| entity).expect("the button is drawn")
    };
    app.world_mut().commands().trigger(Activate { entity });
    app.update();
}

fn problems(app: &App) -> Vec<String> {
    app.world().resource::<EditorState>().status.problems().iter().map(|p| p.text.clone()).collect()
}

/// **A chosen anchor survives a panel restart**: pick one track and keep two, close the editor, open the project again, and the
/// anchor, the palette and the compatibility view built from them are back with nothing typed.
#[test]
fn a_chosen_anchor_and_palette_survive_a_restart() {
    let root = project("restart", Some(BEFORE));
    {
        let mut app = open(&root);
        let field = {
            let world = app.world_mut();
            world.query_filtered::<Entity, With<DescriptionField>>().single(world).expect("the description field")
        };
        app.world_mut().commands().trigger(ValueChange { source: field, value: "rain".to_owned(), is_final: true });
        settle_support::until(&mut app, "the results are drawn", |app| matches!(app.world().resource::<SemanticPanel>().results, Listing::Ready(_)));
        settle_support::settle(&mut app);
        press::<PickButton>(&mut app, |button| button.0 == DRIZZLE);
        press::<KeepButton>(&mut app, |button| button.0 == RAIN);
        press::<KeepButton>(&mut app, |button| button.0 == DRIZZLE);
        settle_support::until(&mut app, "the choice is written into the project's file", |_| {
            std::fs::read_to_string(file_of(&root)).is_ok_and(|text| text.contains(&DRIZZLE.to_string()))
        });
    }

    let written = std::fs::read_to_string(file_of(&root)).unwrap_or_else(|e| panic!("{e}"));
    let file = audio_panel::read_sections(&written).unwrap_or_else(|e| panic!("the file the panel wrote reads back: {e}"));
    assert_eq!(
        file.semantic,
        Some(SemanticChoice { anchor: Some(DRIZZLE), palette: vec![RAIN, DRIZZLE] }),
        "the file holds the anchor and the palette in the order they were kept"
    );

    // **The restart**: a new editor on the same project, nothing typed.
    let mut app = open(&root);
    settle_support::until(&mut app, "the project's choice is back in the panel", |app| app.world().resource::<SemanticPanel>().anchor == Some(DRIZZLE));
    let panel = app.world().resource::<SemanticPanel>();
    assert_eq!(panel.palette, vec![RAIN, DRIZZLE], "the palette is the one that was kept");
    settle_support::until(&mut app, "the compatibility view is asked about the restored anchor", |app| {
        matches!(app.world().resource::<SemanticPanel>().music, Listing::Ready(_))
    });
    assert!(problems(&app).is_empty(), "a file the panel wrote is no problem on reopening: {:?}", problems(&app));
}

/// **A file written before this feature loads with an empty palette, not an error**, and so does a project with no sound file
/// at all.
#[test]
fn a_file_from_before_the_feature_loads_with_an_empty_palette() {
    let root = project("before", Some(BEFORE));
    let mut app = open(&root);
    settle_support::settle(&mut app);
    let panel = app.world().resource::<SemanticPanel>();
    assert_eq!((panel.anchor, panel.palette.clone()), (None, Vec::new()), "nothing chosen is the default, not a refusal");
    assert!(problems(&app).is_empty(), "an older file is not a problem: {:?}", problems(&app));
    assert_eq!(app.world().resource::<bevy_siren::SirenSettings>().max_voices, 8, "and its mix is in force as it was");

    let none = project("no_file", None);
    let mut app = open(&none);
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<SemanticPanel>().palette, Vec::<AssetId>::new());
    assert!(problems(&app).is_empty(), "a project with no sound file loads with an empty palette: {:?}", problems(&app));

    // The section itself is additive, too: one that names an anchor and no palette loads with an empty palette.
    let partial = audio_panel::read_sections(&format!("{{semantic: {{anchor: \"{RAIN}\"}}}}")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(partial.semantic, Some(SemanticChoice { anchor: Some(RAIN), palette: Vec::new() }));
}

/// **The round trip is lossless for every section**, the adaptive score included: a save of the choice changes the `semantic`
/// section and nothing else, and a section the file never had is not added by a save of another.
#[test]
fn a_save_of_the_choice_loses_no_other_section() {
    let root = project("lossless", Some(BEFORE));
    let before = audio_panel::read_sections(BEFORE).unwrap_or_else(|e| panic!("{e}"));
    assert!(before.settings.is_some() && before.cues.is_some() && before.music.is_some(), "the fixture has all three crate sections");

    let choice = SemanticChoice { anchor: Some(RAIN), palette: vec![DRIZZLE, RAIN] };
    audio_panel::save_choice(&root, &choice).unwrap_or_else(|e| panic!("{e}"));
    let after = audio_panel::read_sections(&std::fs::read_to_string(file_of(&root)).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(after, SirenFile { semantic: Some(choice.clone()), ..before.clone() }, "every section but `semantic` is exactly as it was read");
    assert_eq!(after.music, before.music, "and the adaptive score in particular survives");

    // A second save, and a save of nothing: the choice is taken back out, and the other sections are still whole.
    audio_panel::save_choice(&root, &SemanticChoice::default()).unwrap_or_else(|e| panic!("{e}"));
    let emptied = audio_panel::read_sections(&std::fs::read_to_string(file_of(&root)).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(emptied, before, "an empty choice is no section, so the file reads as it did before the feature");

    // A file with only the crate's mix gets no music or cues invented by the save.
    let only_mix = project("lossless_mix_only", Some(r#"{settings: {max_voices: 3, buses: [{name: "Effects"}], ducks: []}}"#));
    audio_panel::save_choice(&only_mix, &choice).unwrap_or_else(|e| panic!("{e}"));
    let kept = audio_panel::read_sections(&std::fs::read_to_string(file_of(&only_mix)).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
    assert!(kept.cues.is_none() && kept.music.is_none(), "a save adds only the section it saves: {kept:?}");
    assert_eq!(kept.settings.as_ref().map(|s| s.max_voices), Some(3));
}

/// **An unknown key is not silently discarded**, at the top of the file or inside the section: both are refused by name, a save
/// refuses to rewrite a file it cannot read whole, and the file on disk is the bytes it was.
#[test]
fn an_unknown_key_is_refused_by_name_and_never_dropped_by_a_save() {
    for (what, text, key) in [
        ("a section a later editor wrote", format!("{}, lyrics: {{verse: 1}}}}", BEFORE.strip_suffix('}').expect("the fixture is one mapping")), "lyrics"),
        ("a field of the semantic section a later editor wrote", format!("{{semantic: {{anchor: \"{RAIN}\", palette: [], mood: \"calm\"}}}}"), "mood"),
    ] {
        let why = audio_panel::read_sections(&text).expect_err(&format!("{what} is refused, not read without it"));
        assert!(why.contains(key), "{what}: the refusal names the key `{key}`: {why}");

        let root = project(&format!("unknown_{key}"), Some(&text));
        let saved = audio_panel::save_choice(&root, &SemanticChoice { anchor: Some(RAIN), palette: vec![RAIN] });
        let why = saved.expect_err(&format!("{what}: a save does not overwrite a file it cannot read whole"));
        assert!(why.contains(key) && why.contains("not saved"), "{what}: the save says it did not happen, and why: {why}");
        assert_eq!(std::fs::read_to_string(file_of(&root)).unwrap_or_else(|e| panic!("{e}")), text, "{what}: the file is byte for byte what it was");
    }

    // **In the running panel**: the unreadable file is a problem on the status line, the choice stays in memory, and the file is whole.
    let text = format!("{}, lyrics: {{verse: 1}}}}", BEFORE.strip_suffix('}').expect("the fixture is one mapping"));
    let root = project("unknown_panel", Some(&text));
    let mut app = open(&root);
    app.world_mut().resource_mut::<SemanticPanel>().keep(RAIN);
    settle_support::until(&mut app, "the refusal to save reaches the status line", |app| problems(app).iter().any(|p| p.contains("lyrics") && p.contains("not saved")));
    assert_eq!(app.world().resource::<SemanticPanel>().palette, vec![RAIN], "the choice stays in the panel for this sitting");
    assert_eq!(std::fs::read_to_string(file_of(&root)).unwrap_or_else(|e| panic!("{e}")), text, "and the file on disk is untouched");
}
