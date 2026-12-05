//! **An editor in development mode that reads a checkout, with a view of the test's own mounted in it**, for the tests of `editor/tree`
//! and `editor/inspect` (HC-10, #777).
//!
//! `chrome_checkout_support::editor` adds development mode before the debugger, which leaves it no `editor/*` command; these tests
//! ask those commands, so the debugger comes first, as the editor binary has it.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_gooey::{ViewApp as _, ViewDefs, ViewRoot};
use serde_json::{Value, json};

use crate::chrome_checkout_support::{WINDOW, copy_chrome};
use crate::fixtures;
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

/// The view the tests mount beside the shipped ones.
pub const PROBE_VIEW: &str = "reload_probe";
/// Its file in the checkout.
pub const PROBE_FILE: &str = "src/views/reload_probe.yaml";
/// The source the probe view reads its rows from: as many rows as the test asked for, each `{n, text}`.
pub const ROWS_SOURCE: &str = "reload_probe_rows";
/// The probe's layer: over the toasts and dialogs the editor itself draws.
const PROBE_Z: i32 = 100_000;

/// What a test holds of the editor it built.
pub struct Probe {
    pub app: App,
    pub checkout: PathBuf,
}

impl Probe {
    /// The probe view's file in the checkout.
    pub fn probe_path(&self) -> PathBuf {
        self.checkout.join(CRATE_DIR).join(PROBE_FILE)
    }
}

/// **A development-mode editor over a copy of this crate's chrome**, with `probe` written as `src/views/reload_probe.yaml` and mounted
/// when it is given.
pub fn editor(name: &str, probe: Option<&str>) -> Probe {
    editor_rows(name, probe, 0)
}

/// **The same editor with `rows` rows behind the source [`ROWS_SOURCE`]**, for a probe view that repeats a node for each.
pub fn editor_rows(name: &str, probe: Option<&str>, rows: usize) -> Probe {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    if let Some(text) = probe {
        std::fs::write(checkout.join(CRATE_DIR).join(PROBE_FILE), text).expect("the probe view");
    }
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    app.add_view_source(ROWS_SOURCE, move || {
        let rows: Vec<Value> = (0..rows).map(|n| json!({"n": n, "text": format!("row {n}: a file that changed and what became of it")})).collect();
        json!({ "rows": rows })
    });
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    if probe.is_some() {
        let defined = pump_until(&mut app, SHOWN_WITHIN, |app| app.world().resource::<ViewDefs>().0.contains_key(PROBE_VIEW));
        assert!(defined.is_some(), "the editor never read the probe view from the checkout");
        // Above every overlay, so a point on the probe's nodes picks the probe's nodes.
        app.world_mut().spawn((ViewRoot { view: PROBE_VIEW.to_owned() }, GlobalZIndex(PROBE_Z)));
        settle_support::settle(&mut app);
    }
    Probe { app, checkout }
}

/// **Call a BRP method of the editor**; a refusal is the `Err`.
pub fn call(app: &mut App, method: &str, params: Value) -> Result<Value, String> {
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).map_err(|e| e.message)
}

/// **The line (from 1) of the first line of `text` that holds `needle`**, read from the file's own text.
pub fn line_holding(text: &str, needle: &str) -> usize {
    text.lines().position(|line| line.contains(needle)).map(|at| at + 1).unwrap_or_else(|| panic!("no line holds `{needle}` in:\n{text}"))
}
