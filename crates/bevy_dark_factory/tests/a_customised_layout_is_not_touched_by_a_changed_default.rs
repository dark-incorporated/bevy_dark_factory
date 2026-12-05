//! **A customised layout is not touched by a changed default, and says so** (HC-16, #783; research refinement of
//! `docs/design/hot-chrome.md` C2).
//!
//! In development mode a changed default layout applies to each workspace whose layout equals the old default. Any other
//! workspace keeps the person's arrangement, and the status line says `Window > Reset layout shows the new default`, so the
//! rule cannot strand a layout silently. Nothing is written to the person's file: a developer's edit to a default never rewrites
//! somebody's settings.
//!
//! Three people stand in one editor, all on the Map workspace in turn:
//! - **one who never moved anything** has no saved layout, and sees the new default;
//! - **one whose saved layout is the old default** (they saved it by dragging back) sees the new default too;
//! - **one who arranged it themselves** keeps it, is told, and gets the new default from Window ▸ Reset layout.

use bevy::prelude::*;
use bevy_dark_factory::app_verbs::{self, AppVerb};
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{DockLayout, SplitAxis};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WIDER_INSPECTOR: f32 = 0.41;

/// What the status line says when a changed default leaves a person's layout where it is.
const KEPT: &str = "Window > Reset layout shows the new default";

fn shown(app: &mut App) -> DockLayout {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&bevy_gooey::Dock, With<bevy_dark_factory::chrome::ArrangementDock>>();
    q.iter(world).next().expect("the shell is a gooey Dock").0.clone()
}

fn map_with_inspector_share(fraction: f32) -> DockLayout {
    DockLayout::split(
        SplitAxis::Horizontal,
        fraction,
        DockLayout::group(["inspector"]),
        DockLayout::split(SplitAxis::Horizontal, 0.78, DockLayout::group(["viewport"]), DockLayout::group(["place"])),
    )
}

/// An arrangement no default has: the docks and the viewport swap sides.
fn moved() -> DockLayout {
    DockLayout::split(
        SplitAxis::Horizontal,
        0.78,
        DockLayout::group(["place"]),
        DockLayout::split(SplitAxis::Horizontal, 0.22, DockLayout::group(["viewport"]), DockLayout::group(["inspector"])),
    )
}

fn user_file(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.parent().expect("the checkout sits in the test's folder").join("user_config/settings.yaml")
}

fn save_the_wider_default(editor: &mut Editor) {
    let file = editor.checkout.join(CRATE_DIR).join("src/defaults/layouts/map.yaml");
    let shipped = std::fs::read_to_string(&file).expect("the copied Map layout");
    std::fs::write(&file, shipped.replacen("fraction: 0.22", &format!("fraction: {WIDER_INSPECTOR}"), 1)).expect("a saved default");
}

fn saved_map_layout(file: &std::path::Path) -> Option<DockLayout> {
    let text = std::fs::read_to_string(file).ok()?;
    bevy_dark_factory::settings::SettingsLayer::read(&file.to_string_lossy(), &text).unwrap_or_else(|r| panic!("{}: {}", r.field.unwrap_or_default(), r.reason)).workspace_layout.remove("map")
}

fn status_note(app: &App) -> String {
    app.world().resource::<bevy_dark_factory::editor::EditorState>().status.note_text().to_owned()
}

#[test]
fn a_customised_layout_is_kept_told_and_reset_to_the_new_default() {
    let mut editor = editor("customised_layout_kept", true, None);
    let file = user_file(&editor);
    bevy_dark_factory::setting_catalogue::edit_layer(&file, |layer| {
        layer.workspace_layout.insert("map".to_owned(), moved());
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let arranged = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown(app) == moved());
    assert!(arranged.is_some(), "the person's arrangement never reached the dock");

    save_the_wider_default(&mut editor);
    let told = pump_until(&mut editor.app, SHOWN_WITHIN, |app| status_note(app).contains(KEPT));
    assert!(told.is_some(), "the status line never said the layout was kept: `{}`", status_note(&editor.app));
    assert!(status_note(&editor.app).contains(Workspace::Map.title()), "and it names the workspace: `{}`", status_note(&editor.app));
    assert_eq!(shown(&mut editor.app), moved(), "the customised layout is where the person left it");
    assert_eq!(saved_map_layout(&file), Some(moved()), "and their file is not rewritten");

    // Window ▸ Reset layout shows the new default, as the note says.
    editor.app.world_mut().run_system_cached_with(run_the_verb, AppVerb::ResetLayout).unwrap_or_else(|e| panic!("{e}"));
    let reset = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown(app) == map_with_inspector_share(WIDER_INSPECTOR));
    assert!(reset.is_some(), "Reset layout never showed the new default: {:?}", shown(&mut editor.app));
    assert_eq!(saved_map_layout(&file), None, "and the person's key is gone");
}

#[test]
fn a_layout_that_is_the_old_default_follows_the_new_one() {
    let mut editor = editor("old_default_follows", true, None);
    let file = user_file(&editor);
    // The person's file holds the default as it was: a copy a drag back to the default left behind.
    bevy_dark_factory::setting_catalogue::edit_layer(&file, |layer| {
        layer.workspace_layout.insert("map".to_owned(), Workspace::Map.default_layout());
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    pump_until(&mut editor.app, SHOWN_WITHIN, |app| app.world().resource::<bevy_dark_factory::settings::EditorSettings>().workspace_layout.contains_key("map"));
    assert_eq!(shown(&mut editor.app), Workspace::Map.default_layout(), "the saved copy shows the default");

    save_the_wider_default(&mut editor);
    let followed = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown(app) == map_with_inspector_share(WIDER_INSPECTOR));
    assert!(followed.is_some(), "a layout equal to the old default never followed the new one: {:?}", shown(&mut editor.app));
    assert!(!status_note(&editor.app).contains(KEPT), "nothing was kept, so nothing is said: `{}`", status_note(&editor.app));
}

#[test]
fn a_workspace_that_never_saved_a_layout_follows_the_new_default() {
    let mut editor = editor("never_saved_follows", true, None);
    save_the_wider_default(&mut editor);
    let followed = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown(app) == map_with_inspector_share(WIDER_INSPECTOR));
    assert!(followed.is_some(), "the default never reached a workspace with no saved layout: {:?}", shown(&mut editor.app));
    assert!(!status_note(&editor.app).contains(KEPT), "nothing was kept, so nothing is said: `{}`", status_note(&editor.app));
}

fn run_the_verb(In(verb): In<AppVerb>, mut commands: Commands) {
    commands.queue(move |world: &mut World| app_verbs::run(world, verb));
}
