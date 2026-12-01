//! **The person's layout wins over the project's** (NS-27, #729; owner, 2026-11-30).
//!
//! `EditorSettings::resolve_with` laid the project's `workspace_layout` over the person's, so a
//! project's `editor.yaml` replaced the arrangement its author had made for Map — every time they
//! opened that project. The owner decided on 2026-11-30 that the **person's layout sits on top**:
//! a project's entry applies only to a workspace the person's own file does not state.
//!
//! - **Before Reset**, the person's Map layout is the one on screen.
//! - **After Reset layout**, that workspace's key is gone from the person's file, so the project's
//!   entry is now the only statement left and it is what the editor shows.
//!
//! Sources: Shneiderman 2002, `10.1145/957205.957206` — machine-initiated changes to interface
//! features trouble users; Bunt, Conati & McGrenere 2004, `10.1145/964442.964465` — the person's own
//! arrangement is the one worth keeping.

use std::path::PathBuf;

use bevy::prelude::*;

use bevy_dark_factory::app_verbs::{self, AppVerb};
use bevy_dark_factory::settings::{EditorSettings, SettingsLayer, UserSettingsFile};
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{DockLayout, SplitAxis};

use crate::fixtures;

/// The person's Map arrangement: the docks on the left.
fn the_persons() -> DockLayout {
    DockLayout::split(
        SplitAxis::Horizontal,
        0.71,
        DockLayout::group(["place"]),
        DockLayout::split(SplitAxis::Horizontal, 0.29, DockLayout::group(["viewport"]), DockLayout::group(["inspector"])),
    )
}

/// The project's Map arrangement: the inspector under the viewport.
fn the_projects() -> DockLayout {
    DockLayout::split(
        SplitAxis::Vertical,
        0.55,
        DockLayout::group(["place"]),
        DockLayout::split(SplitAxis::Vertical, 0.44, DockLayout::group(["viewport"]), DockLayout::group(["inspector"])),
    )
}

struct Rig {
    app: App,
    user: PathBuf,
}

/// A project whose `editor.yaml` states [`the_projects`] for Map, and a person's file that states
/// [`the_persons`] for Map.
fn rig(tag: &str) -> Rig {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("alpha/floor", "alpha").place("alpha/floor", (0.0, 0.0)).build("m");
    // **The project's words, written as a person would write them.** One layout under the
    // workspace's id, which is what `workspace_layout:` holds.
    let layout = blueprint_model::yaml::to_string(&the_projects()).unwrap_or_else(|p| panic!("{}", p.line()));
    let project = root.join("assets/blueprint/editor.yaml");
    std::fs::write(&project, format!("version: 1\nworkspace_layout:\n  map: {}", indent(&layout))).unwrap_or_else(|e| panic!("{}: {e}", project.display()));
    // **The person's**, written through the editor's own writer so the file is the one the editor writes.
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap()).unwrap();
    bevy_dark_factory::setting_catalogue::edit_layer(&user, |layer| {
        layer.workspace_layout.insert(Workspace::Map.id().to_owned(), the_persons());
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(user.clone()));
    for _ in 0..12 {
        app.update();
    }
    Rig { app, user }
}

/// `text` as the body of a mapping value: every line but the first gets four more spaces.
fn indent(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str("    ");
        }
        out.push_str(line);
    }
    out
}

/// The arrangement the editor is showing.
fn shown(app: &mut App) -> DockLayout {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&bevy_gooey::Dock, With<bevy_dark_factory::chrome::ArrangementDock>>();
    q.iter(world).next().expect("the shell is a gooey Dock").0.clone()
}

fn run_the_verb(In(verb): In<AppVerb>, mut commands: Commands) {
    commands.queue(move |world: &mut World| app_verbs::run(world, verb));
}

/// What the next start would read out of the person's file: Map's layout, if it states one.
fn the_persons_file(path: &std::path::Path) -> Option<DockLayout> {
    let text = std::fs::read_to_string(path).ok()?;
    SettingsLayer::read(&path.to_string_lossy(), &text)
        .unwrap_or_else(|r| panic!("the editor's own write must read back: {}: {}", r.field.unwrap_or_default(), r.reason))
        .workspace_layout
        .remove(Workspace::Map.id())
}

/// **The person's arrangement for Map is the one on screen while their file states one**, though the
/// project states one too.
#[test]
fn the_persons_layout_wins_over_the_projects() {
    let Rig { mut app, user } = rig("wins");
    let settings = app.world().resource::<EditorSettings>();
    assert_eq!(settings.workspace_layout.get(Workspace::Map.id()).cloned(), Some(the_persons()), "the resolved settings hold the person's layout");
    assert_eq!(shown(&mut app), the_persons(), "and it is the one the shell is drawn with");

    // **After Reset**, the person's key is gone — and the project's statement is now the only one, so
    // it is what the editor shows.
    app.world_mut().run_system_cached_with(run_the_verb, AppVerb::ResetLayout).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..6 {
        app.update();
    }
    assert_eq!(the_persons_file(&user), None, "Reset took the person's Map layout out of their file");
    assert_eq!(shown(&mut app), the_projects(), "and the project's now applies, because nothing above it states Map");
}

/// **A project states a layout for a workspace the person's file leaves alone**: that one is the
/// project's, and the person's other workspaces are untouched — the precedence is per workspace, not
/// per file.
#[test]
fn a_project_still_states_a_workspace_the_person_leaves_alone() {
    let Rig { mut app, .. } = rig("alone");
    let settings = app.world().resource::<EditorSettings>();
    assert_eq!(settings.workspace_layout.get(Workspace::Map.id()).cloned(), Some(the_persons()), "Map is the person's");
    let kit = settings.workspace_layout.get(Workspace::Kit.id()).cloned();
    assert_eq!(kit, None, "the project states nothing for Kit, so Kit has no entry and opens on its default");
    assert_eq!(shown(&mut app), the_persons());
}
