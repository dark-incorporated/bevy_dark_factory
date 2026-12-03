//! **The family panel draws `bevy_elements`' own settings types, and names none of their fields** (UX-18, #746).
//!
//! The panel used to edit a hand-written mirror of twelve fields of the crate's settings, plus a table
//! from each of them to the dot-path `family_set` writes. Every field the mirror did not name was
//! reachable only through the typed `family_set` line, and a field the crate added later needed a change
//! here before anyone could see it. The crate's settings types are `Reflect` now
//! (`bevy_elements#57`), with the ranges the crate puts on them, so the panel points gooey's inspector at
//! the types themselves and the crate owns its schema.
//!
//! What these tests hold the panel to:
//!
//! - **every field the crate's reflected settings carry is an inspector row**, found by walking the
//!   types through reflection, never from a list of names here;
//! - **a field added to a settings type shows with no change to the panel**, which is what makes "the
//!   crate owns its schema" true rather than a claim;
//! - **an edit still goes through `family_set`** — the file's atomic write, its refusal, its inverse —
//!   and the hour is still a scrub that writes nothing;
//! - **nothing in `crates/` names the mirror any more**.

#![cfg(feature = "bevy_elements")]

use std::collections::HashSet;

use bevy::prelude::*;
use bevy::reflect::{GetPath, PartialReflect, ReflectRef};
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::family_panel::{FamilyFile, FamilyPanel, FamilyRoot, FamilyRoots};
use bevy_elements::{EnvironmentSetup, SurfaceSetup, TerrainSetup, WorldClock};
use bevy_gooey::{InspectRow, InspectTarget, Inspector, InspectorChange};

use crate::fixtures;
use crate::settle_support;

/// How many frames a headless editor is stepped before it is asked what it shows.
const SETTLE_FRAMES: usize = 6;

/// The crate whose settings are drawn.
const CRATE: &str = "bevy_elements";

/// **A project that uses `bevy_elements`**, with the settings an author's project carries, and the editor
/// running `bevy_elements`' own plugins so the preview's sky is the crate's sky (what `main.rs` adds).
fn editor(tag: &str, hour: f64) -> (App, std::path::PathBuf) {
    editor_with(tag, hour, |_| {})
}

/// [`editor`], with `before` run on the app before its first frame: where a test adds a settings type of
/// its own to the panel.
fn editor_with(tag: &str, hour: f64, before: impl FnOnce(&mut App)) -> (App, std::path::PathBuf) {
    let root = fixtures::Fixture::new(&format!("reflected_family_panel_{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .build("m");
    std::fs::create_dir_all(root.join("family")).unwrap();
    std::fs::write(root.join("family.yaml"), "version: 1\ncrates: [bevy_elements]\n").unwrap();
    let mut settings = bevy_dark_factory::environment::ElementsSettings::defaults();
    settings.clock.hour = hour;
    let file = root.join("family/bevy_elements.yaml");
    std::fs::write(&file, settings.to_yaml()).unwrap();

    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_elements::ElementsPlugins);
    before(&mut app);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    (app, file)
}

/// The path of a field inside its parent, as gooey writes it.
fn join(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}

/// Whether gooey draws `value` as one row of its own (a number, a toggle, a vector, a colour, a text) rather
/// than as a section of rows: the kinds a walk must stop at.
fn one_row(value: &dyn PartialReflect) -> bool {
    macro_rules! is_any {
        ($($t:ty),*) => { $(value.try_downcast_ref::<$t>().is_some())||* };
    }
    is_any!(bool, f32, f64, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, Vec2, Vec3, Vec4, Srgba, Color, String)
}

/// **Every path a person could be shown a row for**, walked through reflection: the leaves of the value's
/// structs. The walk knows nothing about the crate; it is what "every field the type carries" means.
fn leaves(value: &dyn PartialReflect, path: &str, out: &mut Vec<String>) {
    if one_row(value) {
        out.push(path.to_owned());
        return;
    }
    match value.reflect_ref() {
        ReflectRef::Struct(s) => {
            for i in 0..s.field_len() {
                if let (Some(name), Some(field)) = (s.name_at(i), s.field_at(i)) {
                    leaves(field, &join(path, name), out);
                }
            }
        }
        ReflectRef::TupleStruct(t) => {
            for i in 0..t.field_len() {
                if let Some(field) = t.field(i) {
                    leaves(field, &join(path, &i.to_string()), out);
                }
            }
        }
        _ => out.push(path.to_owned()),
    }
}

/// The leaves of a settings type's default value, and the inspector target that draws it.
fn leaves_of<T: Resource + Reflect + Default>() -> (InspectTarget, Vec<String>) {
    let mut out = Vec::new();
    leaves(T::default().as_partial_reflect(), "", &mut out);
    (InspectTarget::resource::<T>(), out)
}

/// Every `(target, path)` the screen has a row for.
fn rows(app: &mut App) -> HashSet<(InspectTarget, String)> {
    let found: Vec<(Entity, String)> = app.world_mut().query::<&InspectRow>().iter(app.world()).map(|r| (r.inspector, r.path.clone())).collect();
    found
        .into_iter()
        .filter_map(|(inspector, path)| app.world().get::<Inspector>(inspector).map(|i| (i.target, path)))
        .collect()
}

/// The inspector over `T`.
fn inspector_of<T: Resource + Reflect>(app: &mut App) -> Entity {
    app.world_mut()
        .query::<(Entity, &Inspector)>()
        .iter(app.world())
        .find(|(_, i)| i.target == InspectTarget::resource::<T>())
        .map(|(e, _)| e)
        .unwrap_or_else(|| panic!("gooey's inspector over {} is in the panel", std::any::type_name::<T>()))
}

/// **What gooey does after a person edits a number field**: it writes the field, then triggers the change
/// on the inspector with the field's reflect path.
fn edit_number<T: Resource<Mutability = bevy::ecs::component::Mutable> + Reflect>(app: &mut App, path: &str, value: f64) {
    {
        let mut setup = app.world_mut().get_resource_mut::<T>().unwrap_or_else(|| panic!("{} is in the world", std::any::type_name::<T>()));
        let field = setup.reflect_path_mut(format!(".{path}").as_str()).unwrap_or_else(|e| panic!("{path}: {e}"));
        if let Some(f) = field.try_downcast_mut::<f32>() {
            *f = value as f32;
        } else if let Some(f) = field.try_downcast_mut::<f64>() {
            *f = value;
        } else {
            panic!("{path} is not a float field");
        }
    }
    let inspector = inspector_of::<T>(app);
    app.world_mut().trigger(InspectorChange { entity: inspector, path: path.to_owned() });
}

/// The `f32` at `path` of a setup in the world.
fn f32_at<T: Resource + Reflect>(app: &App, path: &str) -> f32 {
    let setup = app.world().get_resource::<T>().unwrap_or_else(|| panic!("{} is in the world", std::any::type_name::<T>()));
    *setup.path::<f32>(format!(".{path}").as_str()).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The sun's true altitude above the horizon, degrees: the sky's own answer to "what time is it".
fn sun_altitude(app: &App) -> f32 {
    app.world().get_resource::<bevy_elements::SunState>().map_or(f32::NAN, |s| s.altitude_deg)
}

/// **Every field the crate's reflected settings types carry is an inspector row.**
///
/// The three setups, walked through reflection, are the whole of what the crate lets a host configure; the
/// old mirror drew twelve of their fields. The paths are the types' own, so a row that is missing is a field
/// a person cannot see.
#[test]
fn every_field_the_crates_settings_carry_is_an_inspector_row() {
    let (mut app, _file) = editor("rows", 12.0);
    settle_support::settle(&mut app);
    let drawn = rows(&mut app);

    let mut wanted: Vec<(InspectTarget, String)> = Vec::new();
    for (target, paths) in [leaves_of::<EnvironmentSetup>(), leaves_of::<SurfaceSetup>(), leaves_of::<TerrainSetup>()] {
        assert!(!paths.is_empty(), "a setup with no field would make this test pass for the wrong reason");
        wanted.extend(paths.into_iter().map(|p| (target, p)));
    }
    let missing: Vec<&str> = wanted.iter().filter(|w| !drawn.contains(*w)).map(|(_, p)| p.as_str()).collect();
    assert!(
        missing.is_empty(),
        "the panel draws the crate's settings from their reflected fields, so each of them is a row; \
         {} of {} have none: {missing:?}",
        missing.len(),
        wanted.len()
    );
    // The fields the old mirror never named are among them, or the walk above found something else.
    for path in ["snow.settle_days", "wetness.puddle_full_m", "rocks.talus_cover", "dust.talus_deg", "clock.hour"] {
        assert!(
            drawn.iter().any(|(_, p)| p == path),
            "`{path}` is a row of the panel: {:?}",
            drawn.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>()
        );
    }
}

/// **`git grep` finds the mirror nowhere under `crates/`.** The name is built from two halves so this file
/// is not what the search finds.
#[test]
fn nothing_in_the_crates_names_the_mirror() {
    let needle = concat!("Family", "View");
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    let mut stack = vec![crates];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if name != "target" {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs" || e == "md" || e == "toml" || e == "yaml")
                && std::fs::read_to_string(&path).is_ok_and(|text| text.contains(needle))
            {
                found.push(path.display().to_string());
            }
        }
    }
    assert!(found.is_empty(), "the mirror of the crate's settings is gone, and these files still name it: {found:?}");
}

/// **An edit of a field the old mirror never named is `family_set`**: one undo step, the file a game reads
/// changed, and the preview's resources the file's.
#[test]
fn a_snow_field_edit_writes_the_crates_file_and_is_one_undo_step() {
    let (mut app, file) = editor("snow", 12.0);
    settle_support::settle(&mut app);
    let before = app.world().resource::<EditorState>().undo_depth();
    edit_number::<SurfaceSetup>(&mut app, "snow.settle_days", 7.0);
    app.update();
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), before + 1, "one edit in the panel is one undo step, as the typed line is");
    let written = std::fs::read_to_string(&file).expect("the settings file");
    assert!(written.contains("settle_days: 7.0"), "the edit is in the file a game reads:\n{written}");
    settle_support::settle(&mut app);
    assert_eq!(f32_at::<SurfaceSetup>(&app, "snow.settle_days"), 7.0, "and the panel shows the file's value once it settles");
}

/// **The hour stays a scrub**: the sky follows within one frame, the file is untouched, and the panel keeps
/// the hour the person set rather than the file's.
#[test]
fn the_hour_is_a_scrub_and_the_panel_keeps_it() {
    let (mut app, file) = editor("hour", 12.0);
    settle_support::settle(&mut app);
    let noon_altitude = sun_altitude(&app);
    assert!(noon_altitude > 30.0, "noon's sun is high, or this test cannot tell the two skies apart: {noon_altitude}");
    let before = std::fs::read_to_string(&file).expect("the settings file");
    let undo = app.world().resource::<EditorState>().undo_depth();

    edit_number::<EnvironmentSetup>(&mut app, "clock.hour", 0.0);
    app.update();
    assert!(sun_altitude(&app) < 0.0, "the edit is midnight's sky: {} degrees (noon was {noon_altitude})", sun_altitude(&app));
    assert_eq!(std::fs::read_to_string(&file).expect("the settings file"), before, "looking at midnight is not an edit to the project");
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), undo, "and it leaves no undo step");

    settle_support::settle(&mut app);
    let hour = app.world().resource::<EnvironmentSetup>().clock.hour;
    assert_eq!(hour, 0.0, "the panel shows the hour the person set, not the file's 12");
    let running = app.world().get_resource::<WorldClock>().map_or(f64::NAN, |c| c.hour);
    assert!((running - 0.0).abs() < 1e-6, "and the preview is still at that hour: {running}");
}

/// **A field the file does not hold is refused, and the panel goes back to the file.** `erosion.strength`
/// is a field of the crate's `SurfaceSetup` that `family/bevy_elements.yaml` does not carry; the file is the
/// editor's truth, so the edit writes nothing and the row shows the file's (default) value again.
#[test]
fn a_field_the_file_does_not_hold_is_refused_and_the_row_returns_to_the_file() {
    let (mut app, file) = editor("refused", 12.0);
    settle_support::settle(&mut app);
    let before = std::fs::read_to_string(&file).expect("the settings file");
    let undo = app.world().resource::<EditorState>().undo_depth();
    let default = SurfaceSetup::default().erosion.strength;

    edit_number::<SurfaceSetup>(&mut app, "erosion.strength", default as f64 + 0.25);
    app.update();
    settle_support::settle(&mut app);

    assert_eq!(std::fs::read_to_string(&file).expect("the settings file"), before, "a refused edit writes nothing");
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), undo, "and leaves no undo step");
    assert_eq!(f32_at::<SurfaceSetup>(&app, "erosion.strength"), default, "the row shows what the file says again");
    assert!(app.world().resource::<FamilyPanel>().has_fields(CRATE), "the panel still draws the crate's fields");
}

/// A settings type with one field, as a crate ships it.
#[derive(Resource, Reflect, Default, Clone)]
#[reflect(Resource)]
struct ProbeBefore {
    /// A gain.
    gain: f32,
}

/// The same settings type a release later: one field more, and nothing else changed.
#[derive(Resource, Reflect, Default, Clone)]
#[reflect(Resource)]
struct ProbeAfter {
    /// A gain.
    gain: f32,
    /// A field the crate added in its next release.
    added_later: f32,
}

/// What a crate's fill does for a type of its own: put the type in the world.
fn fill_probe<T: Resource + Default>(_text: &str, _hour: Option<f64>, world: &mut World) -> Result<(), String> {
    world.init_resource::<T>();
    Ok(())
}

/// The paths the screen has rows for under `T`.
fn paths_under<T: Resource + Reflect>(app: &mut App) -> Vec<String> {
    let mut paths: Vec<String> = rows(app).into_iter().filter(|(t, _)| *t == InspectTarget::resource::<T>()).map(|(_, p)| p).collect();
    paths.sort();
    paths
}

/// **A field added to a settings type shows in the panel with no change to the panel.** The same panel code
/// draws `ProbeBefore` (one field) and `ProbeAfter` (two): the second row is the crate's new field, and the
/// only thing that differs between the two runs is the type.
#[test]
fn a_field_added_to_a_settings_type_shows_with_no_change_to_the_editor() {
    let (mut before, _) = editor_with("probe-before", 12.0, |app| {
        app.register_type::<ProbeBefore>();
        app.world_mut().resource_mut::<FamilyRoots>().add(FamilyRoot::new::<ProbeBefore>(CRATE, fill_probe::<ProbeBefore>));
    });
    settle_support::settle(&mut before);
    assert_eq!(paths_under::<ProbeBefore>(&mut before), ["gain"], "the type's one field is the one row");

    let (mut after, _) = editor_with("probe-after", 12.0, |app| {
        app.register_type::<ProbeAfter>();
        app.world_mut().resource_mut::<FamilyRoots>().add(FamilyRoot::new::<ProbeAfter>(CRATE, fill_probe::<ProbeAfter>));
    });
    settle_support::settle(&mut after);
    assert_eq!(
        paths_under::<ProbeAfter>(&mut after),
        ["added_later", "gain"],
        "the field the crate added is a row, and the editor was not told its name"
    );
}

/// A fill that refuses the file, as a crate's type does when it cannot read it.
fn fill_refuses(_text: &str, _hour: Option<f64>, _world: &mut World) -> Result<(), String> {
    Err("this type will not read the file".to_owned())
}

/// **A crate whose type will not read the file is drawn as the file's text**, not as fields that say
/// something the game will not read.
#[test]
fn a_crate_one_of_whose_types_refuses_the_file_is_drawn_as_its_text() {
    let (mut app, _file) = editor_with("refuses", 12.0, |app| {
        app.world_mut().resource_mut::<FamilyRoots>().add(FamilyRoot::new::<ProbeBefore>(CRATE, fill_refuses));
    });
    settle_support::settle(&mut app);
    assert!(!app.world().resource::<FamilyPanel>().has_fields(CRATE), "a crate with a type that refuses its file has no fields to draw");
    let files = app.world_mut().query::<&FamilyFile>().iter(app.world()).filter(|f| f.krate == CRATE).count();
    assert_eq!(files, 1, "and its block shows the file's text instead");
}
