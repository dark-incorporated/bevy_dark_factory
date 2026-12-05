//! **A throwaway checkout and an editor that names it**, for the tests of development mode (HC-04, #771): the chrome folders
//! copied from this crate into `<root>/checkout/crates/bevy_dark_factory/`, so a test edits a file there and never one of the
//! repository's own.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CHROME_DIRS, CHROME_FILES, CRATE_DIR};
use serde_json::{Value, json};

use crate::fixtures;
use crate::settle_support;

/// The window every measure here is taken at.
pub const WINDOW: (u32, u32) = (1600, 1000);

/// A bar tall enough that the change cannot be a rounding: 40 px against the shipped 26.
pub const WIDE_BAR_H: f32 = 40.0;

/// Layout rounds to whole device pixels; two measurements of one number may differ by this.
pub const SLACK_PX: f32 = 0.6;

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("{to:?}: {e}"));
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("{from:?}: {e}")).flatten() {
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        }
    }
}

/// **This crate's chrome, copied into a checkout** under `root`: every chrome directory that exists, and each single chrome
/// file. The copy holds the `SOURCE_MARK` file, so it is a checkout.
pub fn copy_chrome(root: &Path) -> PathBuf {
    let checkout = root.join("checkout");
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = checkout.join(CRATE_DIR);
    for dir in CHROME_DIRS {
        if crate_dir.join(dir).is_dir() {
            copy_tree(&crate_dir.join(dir), &target.join(dir));
        }
    }
    for file in CHROME_FILES {
        let to = target.join(file);
        std::fs::create_dir_all(to.parent().expect("a file has a folder")).expect("a folder");
        std::fs::copy(crate_dir.join(file), &to).unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    checkout
}

/// The base sheet inside a checkout.
pub fn base_sheet(checkout: &Path) -> PathBuf {
    checkout.join(CRATE_DIR).join("src/style/editor.yaml")
}

/// **The shipped base sheet with `bar_h` written as `bar_h`**.
pub fn sheet_with_bar_h(bar_h: f32) -> String {
    let shipped = include_str!("../src/style/editor.yaml");
    let line = shipped.lines().find(|l| l.trim_start().starts_with("bar_h:")).expect("the sheet states bar_h");
    shipped.replacen(line, &format!("    bar_h: {bar_h:.1}"), 1)
}

/// What a test holds of the editor it built.
pub struct Editor {
    pub app: App,
    pub checkout: PathBuf,
}

/// **An editor whose settings name a copy of the chrome as `editor_source`**, with `before` written into the copy's base
/// sheet when it is given. `development_mode` adds `DevModePlugin`; without it the editor is a release's.
pub fn editor(name: &str, development_mode: bool, sheet: Option<String>) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    if let Some(sheet) = sheet {
        std::fs::write(base_sheet(&checkout), sheet).expect("an edited sheet");
    }
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    Editor { app, checkout }
}

/// A node's laid-out height in logical px.
pub fn height_of(app: &App, entity: Entity) -> f32 {
    app.world().get::<bevy::ui::ComputedNode>(entity).map_or(0.0, |n| n.size().y * n.inverse_scale_factor())
}

/// **The chrome bar's height as drawn**.
pub fn bar_height(app: &App) -> f32 {
    height_of(app, app.world().resource::<bevy_dark_factory::chrome::Frame>().chrome_bar)
}

/// Call a BRP method of the editor.
pub fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// `blueprint_state.chrome`.
pub fn state_chrome(app: &mut App) -> Value {
    call(app, "blueprint/state", json!({}))["chrome"].clone()
}
