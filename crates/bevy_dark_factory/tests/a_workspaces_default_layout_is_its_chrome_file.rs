//! **A workspace's default layout is its chrome file** (HC-16, #783; `docs/design/hot-chrome.md` C2).
//!
//! `Workspace::default_layout` was Rust. It is now `src/defaults/layouts/<workspace id>.yaml`, one file for each of the ten
//! workspaces, compiled in like every chrome file. In development mode the editor reads the checkout's copy and follows it: a
//! saved default lands on the workspace that shows the default within the follow sweep, the file's verdict is `Applied`, and a
//! file that does not read is refused by its line with the last good layout still on screen.
//!
//! The oracle is the dock the editor shows (`ArrangementDock`) and the file on disk, never the reader's own return value: the
//! file is parsed here by a type of this test's own, so a reader that disagreed with the file could not agree with itself.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{DockLayout, SplitAxis};
use serde::Deserialize;

use crate::chrome_checkout_support::editor;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// A layout file as this test reads it.
#[derive(Deserialize)]
struct LayoutFile {
    version: u32,
    layout: DockLayout,
}

fn layout_path(crate_dir: &Path, workspace: Workspace) -> PathBuf {
    crate_dir.join("src/defaults/layouts").join(format!("{}.yaml", workspace.id()))
}

fn read_layout(path: &Path) -> DockLayout {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("the workspace's default layout is a file: {}: {e}", path.display()));
    let file: LayoutFile = blueprint_model::yaml::from_str(&text, &path.to_string_lossy()).unwrap_or_else(|p| panic!("{}", p.line()));
    assert_eq!(file.version, 1, "{} states version 1", path.display());
    file.layout
}

/// The layout the editor is showing.
fn shown(app: &mut App) -> DockLayout {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&bevy_gooey::Dock, With<bevy_dark_factory::chrome::ArrangementDock>>();
    q.iter(world).next().expect("the shell is a gooey Dock").0.clone()
}

/// The Map workspace's default with its inspector given `fraction` of the room.
fn map_with_inspector_share(fraction: f32) -> DockLayout {
    DockLayout::split(
        SplitAxis::Horizontal,
        fraction,
        DockLayout::group(["inspector"]),
        DockLayout::split(SplitAxis::Horizontal, 0.78, DockLayout::group(["viewport"]), DockLayout::group(["place"])),
    )
}

const MAP_FILE: &str = "src/defaults/layouts/map.yaml";

/// The inspector's share the saved Map file gives, against the shipped 0.22: wide enough that no rounding can mistake it.
const WIDER_INSPECTOR: f32 = 0.41;

#[test]
fn every_workspaces_default_layout_is_a_file_the_binary_carries() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    for workspace in Workspace::ALL {
        let from_file = read_layout(&layout_path(crate_dir, workspace));
        assert_eq!(workspace.default_layout(), from_file, "the {} workspace opens on its file", workspace.title());
        assert!(
            is_compiled_in(&format!("src/defaults/layouts/{}.yaml", workspace.id())),
            "the file of the {} workspace is compiled in",
            workspace.title()
        );
    }
}

fn is_compiled_in(path: &str) -> bool {
    bevy_dark_factory::chrome_files::compiled(path).is_some_and(|bytes| !bytes.is_empty())
}

#[test]
fn a_saved_default_layout_reaches_the_workspace_that_shows_it() {
    let mut editor = editor("default_layout_saved", true, None);
    assert_eq!(shown(&mut editor.app), Workspace::Map.default_layout(), "the unedited editor shows the shipped default");

    let file = layout_path(&editor.checkout.join(CRATE_DIR), Workspace::Map);
    let shipped = std::fs::read_to_string(&file).expect("the copied Map layout");
    let wider = shipped.replacen("fraction: 0.22", &format!("fraction: {WIDER_INSPECTOR}"), 1);
    assert_ne!(wider, shipped, "the Map file states the inspector's share as 0.22");
    std::fs::write(&file, &wider).expect("a saved layout");

    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown(app) == map_with_inspector_share(WIDER_INSPECTOR));
    assert!(seen.is_some(), "never saw the inspector at {WIDER_INSPECTOR}: the dock shows {:?}", shown(&mut editor.app));

    let files = editor.app.world().resource::<bevy_dark_factory::chrome_files::ChromeFiles>();
    let revision = files.revision(MAP_FILE);
    let verdicts = editor.app.world().resource::<ChromeVerdicts>();
    let verdict = verdicts.of_revision(MAP_FILE, revision).unwrap_or_else(|| panic!("no verdict on revision {revision} of {MAP_FILE}"));
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved layout is applied");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(wider.as_bytes()), "the verdict names the content in use");

    // A layout that does not read is refused by its line, and the last good one stays on screen.
    std::fs::write(&file, format!("version: 1\nlayout: [\n{wider}")).expect("a broken layout");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(MAP_FILE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(refused.is_some(), "never saw the broken layout refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(MAP_FILE).expect("a verdict").clone();
    let ChromeOutcome::Refused { line, reason, .. } = &latest.outcome else { panic!("refused") };
    assert!(line.is_some(), "a refusal names the line: {reason}");
    assert_eq!(latest.live_sha, bevy_dark_factory::chrome_files::sha256_hex(wider.as_bytes()), "the content in use is the last good layout");
    assert_eq!(shown(&mut editor.app), map_with_inspector_share(WIDER_INSPECTOR), "the last good layout stays on screen");

    // A divider outside its room is refused too, and says which.
    std::fs::write(&file, shipped.replacen("fraction: 0.22", "fraction: 1.5", 1)).expect("a layout with a divider outside its room");
    let outside = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(MAP_FILE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("1.5")))
    });
    assert!(outside.is_some(), "never saw a divider at 1.5 refused");
    assert_eq!(shown(&mut editor.app), map_with_inspector_share(WIDER_INSPECTOR), "and the last good layout stays");
}
