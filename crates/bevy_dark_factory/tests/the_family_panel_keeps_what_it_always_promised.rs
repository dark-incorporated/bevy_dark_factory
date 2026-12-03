//! **What the family panel promised before it drew the crates' own reflected settings, and still does** (UX-18, #746).
//!
//! The rewrite deleted `a_family_panel_is_the_crates_own_settings.rs` and the `#[cfg(test)]` block of
//! `family_panel.rs`, because they named the editor's hand-written mirror of the crate's settings. Most of what they held
//! was not the mirror's: it was the panel's promise, and the panel still makes it. This file holds the panel
//! to those promises again, through the panel's own API and gooey's own rows:
//!
//! - a listed crate gets a panel of its own settings, drawn from its file;
//! - a crate this build does not have gets no panel, and a crate with no settings type gets its file as text;
//! - a field edit is `family_set`: one undo step, the crate's file written, the preview drawn in the same frame;
//! - the hour is a scrub: the sky follows within one frame, no file is written, and the panel keeps the hour;
//! - a settled panel reads its files once and then not again, and reads again when an input moves;
//! - the read-only block follows its file;
//! - a number typed past the range gooey's row carries is written as the range's end.
//!
//! **Edits are made the way a person makes them**: the text is typed into the row's number field, which is
//! `bevy_gooey`'s `ValueChange<String>` on the row, and gooey holds it to the row's range, writes the field and
//! says so (`InspectorChange`) — so the clamp and the float's point are the real ones, not a test's.

#![cfg(feature = "bevy_elements")]

use bevy::prelude::*;
use bevy::ui_widgets::ValueChange;
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::family_host::FamilySettings;
use bevy_dark_factory::family_panel::{FamilyFile, FamilyPanel, FamilyRoots};
use bevy_elements::{EnvironmentSetup, SurfaceSetup, TerrainSetup, WorldClock};
use bevy_gooey::{InspectRow, InspectTarget, Inspector, NumberRange};

use crate::fixtures;
use crate::settle_support;

/// How many frames a headless editor is stepped before it is asked what it shows.
const SETTLE_FRAMES: usize = 6;

/// How many frames a settled panel is watched for a read it should not make.
const IDLE_FRAMES: usize = 20;

/// The crate whose settings the panel draws as fields.
const CRATE: &str = "bevy_elements";

/// The crate the read-only half of the panel is exercised on: always built, always listable, and never a
/// crate the panel holds a settings type for, so its block is its file as text.
const TEXT_CRATE: &str = "bevy_gooey";

/// A partial skin file, which the crate's `#[serde(default)]` reads: the default skin with one field.
const SKIN_BLUE: &str = "{accent: !Srgba {red: 0.2, green: 0.6, blue: 0.9, alpha: 1.0}}";

/// The same skin with the accent moved, for the block to follow.
const SKIN_VERMILION: &str = "{accent: !Srgba {red: 0.9, green: 0.3, blue: 0.2, alpha: 1.0}}";

/// **A project that lists `crates`**, each with the settings file given, and a headless editor over it
/// running `bevy_elements`' own plugins so the preview's sky is the crate's sky (what `main.rs` adds).
fn editor(tag: &str, crates: &[(&str, String)]) -> (App, std::path::PathBuf) {
    let root = fixtures::Fixture::new(&format!("famtests_{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .build("m");
    std::fs::create_dir_all(root.join("family")).unwrap();
    let names: Vec<&str> = crates.iter().map(|(name, _)| *name).collect();
    std::fs::write(root.join("family.yaml"), format!("version: 1\ncrates: [{}]\n", names.join(", "))).unwrap();
    for (name, text) in crates {
        std::fs::write(root.join(format!("family/{name}.yaml")), text).unwrap();
    }
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_elements::ElementsPlugins);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    (app, root)
}

/// **A project that uses `bevy_elements`** with its clock at `hour`; the file is returned with the app.
fn elements_editor(tag: &str, hour: f64) -> (App, std::path::PathBuf) {
    let mut settings = bevy_dark_factory::environment::ElementsSettings::defaults();
    settings.clock.hour = hour;
    let (app, root) = editor(tag, &[(CRATE, settings.to_yaml())]);
    (app, root.join(format!("family/{CRATE}.yaml")))
}

/// The row of `path` in the inspector over `T`: the widget a person types into.
fn row_of<T: Resource + Reflect>(app: &mut App, path: &str) -> Entity {
    let rows: Vec<(Entity, Entity, String)> =
        app.world_mut().query::<(Entity, &InspectRow)>().iter(app.world()).map(|(e, r)| (e, r.inspector, r.path.clone())).collect();
    rows.into_iter()
        .find(|(_, inspector, p)| {
            p == path && app.world().get::<Inspector>(*inspector).is_some_and(|i| i.target == InspectTarget::resource::<T>())
        })
        .map(|(row, ..)| row)
        .unwrap_or_else(|| panic!("the panel has a row for `{path}` of {}", std::any::type_name::<T>()))
}

/// **What a person does to a number field**: types `text` and ends the edit. gooey holds the number to the
/// row's range, writes the field and tells the game with the field's path.
fn type_into<T: Resource + Reflect>(app: &mut App, path: &str, text: &str) {
    let row = row_of::<T>(app, path);
    app.world_mut().trigger(ValueChange { source: row, value: text.to_owned(), is_final: true });
}

/// The sun's true altitude above the horizon, degrees: the sky's own answer to "what time is it".
fn sun_altitude(app: &App) -> f32 {
    app.world().get_resource::<bevy_elements::SunState>().map_or(f32::NAN, |s| s.altitude_deg)
}

/// The hour the preview's clock is at.
fn clock_hour(app: &App) -> f64 {
    app.world().get_resource::<WorldClock>().map_or(f64::NAN, |c| c.hour)
}

/// The settings file as it is on disk.
fn file_text(file: &std::path::Path) -> String {
    std::fs::read_to_string(file).expect("the settings file")
}

/// **The text a person reads under a crate's heading** when the block is its file.
fn shown(app: &mut App, krate: &str) -> String {
    let files: Vec<(Entity, String)> = app.world_mut().query::<(Entity, &FamilyFile)>().iter(app.world()).map(|(e, f)| (e, f.krate.clone())).collect();
    let (entity, _) = files.into_iter().find(|(_, k)| k == krate).unwrap_or_else(|| panic!("the panel draws {krate}'s settings as its file"));
    app.world().get::<Text>(entity).map(|t| t.0.clone()).unwrap_or_else(|| panic!("{krate}'s file block is a text"))
}

/// **The panel exists for a crate the project lists, and it draws that crate's file's settings.**
///
/// The heading names the crate, each of the crate's three settings types has an inspector, and the clock's
/// hour is the file's — not the editor's clock, not a default: the file an author's project ships.
#[test]
fn a_listed_crate_gets_a_panel_of_its_own_settings() {
    let (mut app, _file) = elements_editor("shows", 6.5);
    settle_support::settle(&mut app);
    let panel = app.world().resource::<FamilyPanel>().clone();
    assert!(
        panel.crates().any(|c| c == CRATE),
        "`family.yaml` lists {CRATE}, so the panel must offer it: {:?}",
        panel.crates().collect::<Vec<_>>()
    );
    assert!(panel.has_fields(CRATE), "this build holds the crate's settings types, so it draws their fields");
    assert_eq!(
        app.world().resource::<EnvironmentSetup>().clock.hour,
        6.5,
        "the panel's clock is the file's hour, not the editor's clock"
    );
    let targets: Vec<InspectTarget> = app.world_mut().query::<&Inspector>().iter(app.world()).map(|i| i.target).collect();
    for target in [
        InspectTarget::resource::<EnvironmentSetup>(),
        InspectTarget::resource::<SurfaceSetup>(),
        InspectTarget::resource::<TerrainSetup>(),
    ] {
        assert!(targets.contains(&target), "the crate's settings type has an inspector in the panel: {target:?}");
    }
    let headings: Vec<String> = app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect();
    assert!(
        headings.iter().any(|h| h == "BEVY_ELEMENTS"),
        "the panel names the crate it shows, as every section in this editor does: {headings:?}"
    );
}

/// **The acceptance: editing the time of day in the panel changes the sky within one frame.**
///
/// One frame, not a settle. The file holds noon; the hour is typed as midnight; the sun is below the horizon
/// where noon's sun was 68 degrees up. And the hour is a scrub: no file written, no undo step.
#[test]
fn editing_the_hour_in_the_panel_moves_the_sky_in_one_frame() {
    let (mut app, file) = elements_editor("sky", 12.0);
    settle_support::settle(&mut app);
    let noon_altitude = sun_altitude(&app);
    assert!(noon_altitude > 30.0, "noon's sun is high, or this test cannot tell the two skies apart: {noon_altitude}");
    let before = file_text(&file);
    let undo = app.world().resource::<EditorState>().undo_depth();

    type_into::<EnvironmentSetup>(&mut app, "clock.hour", "0");
    // **One frame**, not a settle: the acceptance is "within one frame".
    app.update();

    let night_altitude = sun_altitude(&app);
    assert!(
        night_altitude < 0.0,
        "the edit is midnight's sky, and the sun is below the horizon there: {night_altitude} degrees (noon was {noon_altitude})"
    );
    assert!(clock_hour(&app).abs() < 1e-6, "the preview's clock is at the hour the panel was set to: {}", clock_hour(&app));
    assert_eq!(file_text(&file), before, "looking at midnight is not an edit to the project");
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), undo, "and it leaves no undo step");
}

/// **The hour the panel shows is the hour it was edited to, and stays there.**
///
/// The hour is a scrub, so the file never learns it — and a panel that refilled its resource from the file
/// after the edit would put the file's noon back on the next frame, undoing the person's own edit with no
/// word said. Read after a settle: the file still says 12, the preview is at midnight, and the field agrees
/// with the preview.
#[test]
fn the_hour_a_person_set_stays_set_after_the_panel_settles() {
    let (mut app, file) = elements_editor("hour-sticks", 12.0);
    settle_support::settle(&mut app);

    type_into::<EnvironmentSetup>(&mut app, "clock.hour", "0");
    app.update();
    settle_support::settle(&mut app);

    assert_eq!(
        app.world().resource::<EnvironmentSetup>().clock.hour,
        0.0,
        "the panel shows the hour the person set, not the file's 12: a field that snaps back is one the person cannot use"
    );
    assert!(clock_hour(&app).abs() < 1e-6, "and the preview is still at that hour: {}", clock_hour(&app));
    assert!(file_text(&file).contains("hour: 12"), "while the file, which a scrub never writes, still says noon:\n{}", file_text(&file));
}

/// **A settled panel reads nothing.**
///
/// The panel is derived from `family.yaml`, `FamilySettings`, the preview's held hour, the roots and the
/// project root; a frame in which none of them moved must not load `family.yaml`, read a settings file or
/// parse YAML. The first cut did all three sixty times a second on a panel that was not looking at anything.
#[test]
fn a_settled_panel_reads_its_files_once_and_then_not_again() {
    let (mut app, _file) = elements_editor("settled-reads", 9.0);
    settle_support::settle(&mut app);
    let reads = app.world().resource::<FamilyPanel>().reads();
    assert!(reads >= 1, "the panel read its files at least once while it was being built");

    for _ in 0..IDLE_FRAMES {
        app.update();
    }
    assert_eq!(
        app.world().resource::<FamilyPanel>().reads(),
        reads,
        "{IDLE_FRAMES} frames in which the project, `family.yaml`, the settings text and the held hour all stayed put \
         cost the panel no read at all; {reads} reads before, {} after",
        app.world().resource::<FamilyPanel>().reads()
    );

    // **And it reads again the moment an input moves**, or the gate above would be satisfied by a panel that
    // never reads at all.
    app.world_mut()
        .resource_mut::<FamilySettings>()
        .text
        .insert(CRATE.to_owned(), bevy_dark_factory::environment::ElementsSettings::defaults().to_yaml());
    app.update();
    assert!(
        app.world().resource::<FamilyPanel>().reads() > reads,
        "a settings text that changed is a read: {} reads, and it was {reads}",
        app.world().resource::<FamilyPanel>().reads()
    );
}

/// **A crate the panel holds no settings type for shows its settings file, and that text follows the file.**
///
/// `bevy_gooey`'s skin is previewed through `ui_skin` rather than drawn as fields, so its block is its file
/// — the answer the panel gives for any crate with no reflected root. The block was spawned with the file's
/// text once, so a `family_set` line left it showing the settings from before the edit; the text a person
/// reads has to be the text a game would.
#[test]
fn the_read_only_block_follows_its_crates_file() {
    let defaults = bevy_dark_factory::environment::ElementsSettings::defaults().to_yaml();
    let (mut app, root) = editor("file-block", &[(CRATE, defaults), (TEXT_CRATE, SKIN_BLUE.to_owned())]);
    settle_support::settle(&mut app);
    assert!(!app.world().resource::<FamilyPanel>().has_fields(TEXT_CRATE), "the skin has no fields in this panel");
    assert_eq!(shown(&mut app, TEXT_CRATE), SKIN_BLUE, "the block opens on the file as it is on disk");

    // The edit arrives the way a `family_set` line's does: the text the watch took as good.
    app.world_mut().resource_mut::<FamilySettings>().text.insert(TEXT_CRATE.to_owned(), SKIN_VERMILION.to_owned());
    assert_eq!(file_text(&root.join(format!("family/{TEXT_CRATE}.yaml"))), SKIN_BLUE, "the file itself is untouched by the panel");
    app.update();
    assert_eq!(
        shown(&mut app, TEXT_CRATE),
        SKIN_VERMILION,
        "the block shows the settings the editor now holds, not the ones it was spawned with"
    );
}

/// **Every field that is not the hour is the project's, written to the file a game reads**: one dispatch
/// through `family_set`, one undo step, and the preview drawn at the new value in the same frame.
#[test]
fn a_field_edit_writes_the_crates_file_and_is_one_undo_step() {
    let (mut app, file) = elements_editor("write", 12.0);
    settle_support::settle(&mut app);
    let before = app.world().resource::<EditorState>().undo_depth();

    type_into::<EnvironmentSetup>(&mut app, "climate.mean_temperature_c", "-4");
    app.update();

    assert_eq!(app.world().resource::<EditorState>().undo_depth(), before + 1, "one edit in the panel is one undo step, as the typed line is");
    let written = file_text(&file);
    assert!(written.contains("mean_temperature_c: -4.0"), "the edit is in the file a game reads:\n{written}");
    let preview = app.world().get_resource::<bevy_elements::Climate>().map(|c| c.mean_temperature_c);
    assert_eq!(preview, Some(-4.0), "and the preview's climate is the file's, in the same frame");
}

/// **A float the panel writes keeps its point**, so the file keeps the field's type: `30.0`, never `30`.
///
/// The clock's `time_scale` is an `f32` whose default is 60; an edit to 30 must be written as the float.
#[test]
fn a_float_the_panel_writes_keeps_its_point() {
    let (mut app, file) = elements_editor("float", 12.0);
    settle_support::settle(&mut app);

    type_into::<EnvironmentSetup>(&mut app, "clock.time_scale", "30");
    app.update();

    let written = file_text(&file);
    assert!(written.contains("time_scale: 30.0"), "the file keeps the field's type:\n{written}");
    assert!(!written.lines().any(|l| l.trim() == "time_scale: 30"), "and not as an integer:\n{written}");
}

/// **A month typed past December is written as December, and one typed below January as January.**
///
/// The range is the crate's own, put on the field as a reflect attribute; gooey's row carries it as its
/// `NumberRange` and holds a typed number to it. The panel then writes what gooey wrote, so a person scrubbing
/// past the year's end writes a month the crate's type accepts rather than a date the file's reader refuses.
#[test]
fn a_month_typed_past_december_writes_december() {
    let (mut app, file) = elements_editor("month", 12.0);
    settle_support::settle(&mut app);
    let month = row_of::<EnvironmentSetup>(&mut app, "clock.date.month");
    assert_eq!(
        app.world().get::<NumberRange>(month).map(|r| (r.min, r.max)),
        Some((1.0, 12.0)),
        "the crate's own range for the month reaches the row a person types in"
    );
    assert!(!file_text(&file).contains("month: 12"), "the project does not start in December, or this test cannot tell");

    type_into::<EnvironmentSetup>(&mut app, "clock.date.month", "40");
    app.update();
    settle_support::settle(&mut app);
    let written = file_text(&file);
    assert!(written.contains("month: 12"), "a month of 40 is kept inside the year:\n{written}");

    type_into::<EnvironmentSetup>(&mut app, "clock.date.month", "0");
    app.update();
    settle_support::settle(&mut app);
    let written = file_text(&file);
    assert!(written.contains("month: 1\n"), "and a month of 0 is January:\n{written}");
}

/// **A crate this build was compiled without has no panel**: it has no type to draw a field from, and
/// `family_host::problems_with` is where an author is told why. **A crate this build has but holds no settings
/// type for has no root, so its block is its file as text** and not an empty panel.
#[test]
fn a_crate_this_build_does_not_have_gets_no_panel() {
    let (mut app, root) = editor("absent", &[("bevy_carnage", "{hitstop_seconds: 0.05}".to_owned())]);
    settle_support::settle(&mut app);
    let built = bevy_dark_factory::family_host::built();
    let panel = app.world().resource::<FamilyPanel>().clone();
    if built.contains(&"bevy_carnage") {
        assert!(panel.crates().any(|c| c == "bevy_carnage"), "{:?}", panel.crates().collect::<Vec<_>>());
        assert!(!panel.has_fields("bevy_carnage"), "the panel holds no reflected type for bevy_carnage's settings");
        assert!(
            app.world().resource::<FamilyRoots>().of("bevy_carnage").next().is_none(),
            "and so no root: nothing to put an inspector over"
        );
        assert!(panel.text_of("bevy_carnage").is_some_and(|t| t.contains("hitstop_seconds")));
        assert!(shown(&mut app, "bevy_carnage").contains("hitstop_seconds"), "its block is its file, as a game reads it");
    } else {
        assert!(
            !panel.crates().any(|c| c == "bevy_carnage"),
            "a crate this build was compiled without has no panel: {:?}",
            panel.crates().collect::<Vec<_>>()
        );
        let problems = bevy_dark_factory::family_host::problems_with(&root, &built);
        assert!(
            problems.iter().any(|p| p.contains("bevy_carnage")),
            "and the author is told in the file's own words why: {problems:?}"
        );
    }
}
