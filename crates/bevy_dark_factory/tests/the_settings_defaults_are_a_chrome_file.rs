//! **The settings defaults are a chrome file** (HC-16, #783; `docs/design/hot-chrome.md` C2).
//!
//! What `EditorSettings` holds before a settings file is laid over it was `impl Default` in Rust. It is now
//! `src/defaults/settings.yaml`, which states every field, is compiled in like every chrome file and, in development mode, is
//! read from the checkout and followed. Three claims:
//!
//! - **the file is the defaults**: it states each field of `EditorSettings`, and what it says is what the editor shipped with
//!   (`shipped_defaults` below is the old `impl Default`, written out, so a number moved in the file is a number moved on purpose);
//! - **a saved default reaches the running editor**: the setting the person never chose changes, the file's verdict is `Applied`,
//!   a file that does not read is refused by its line, and a value the person's own file states still wins;
//! - **a release reads none of it from disk**: without `DevModePlugin` an edited checkout changes nothing.

use std::collections::BTreeMap;
use std::path::Path;

use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::settings::{EditorSettings, ExternalEdits, SyntaxTheme, TerminalAgent, TerminalCursor, Theme, ViewSettings};

use crate::chrome_checkout_support::editor;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const SETTINGS_FILE: &str = "src/defaults/settings.yaml";

/// **The defaults the editor shipped with before they were a file**: the old `impl Default for EditorSettings`, field by field.
fn shipped_defaults() -> EditorSettings {
    EditorSettings {
        theme: Theme::ToolDark,
        syntax_theme: SyntaxTheme::Skin,
        text_scale: 1.0,
        interface_scale: 1.0,
        reduced_motion: false,
        follow_agent: true,
        mark_agent_changes: true,
        inspector_follows: true,
        show_grid: true,
        grid_strength: 1.0,
        show_statistics: false,
        show_activity_bar: true,
        collect_labels: true,
        keymap: BTreeMap::new(),
        terminal_text_scale: 1.0,
        terminal_cursor: TerminalCursor::Block,
        terminal_cursor_blink: true,
        terminal_scrollback: bevy_dark_factory::terminal::SCROLLBACK,
        terminal_agent: TerminalAgent::Off,
        terminal_agent_command: None,
        terminal_agent_model: None,
        terminal_collapsed: None,
        terminal_shell: None,
        terminal_shell_args: Vec::new(),
        workspace_layout: BTreeMap::new(),
        arrangements: BTreeMap::new(),
        dock_floats: BTreeMap::new(),
        decision_model: bevy_oracle::DecisionModel::Local,
        capture_issue: false,
        capture_issue_repo: String::new(),
        external_edits: ExternalEdits::Prompt,
        auto_save_interval_s: 0.0,
        editor_source: None,
        view: ViewSettings { zoom_min_m: 0.25, zoom_max_m: 80.0, zoom_step: 1.2, pan_speed: 16.0 / 18.0, yaw_step_deg: 15.0 },
    }
}

/// **Every key of `EditorSettings`, as the file spells it** (`auto_save_interval` is the catalogue's own name for
/// `auto_save_interval_s`).
const FIELDS: [&str; 34] = [
    "theme",
    "syntax_theme",
    "text_scale",
    "interface_scale",
    "reduced_motion",
    "follow_agent",
    "mark_agent_changes",
    "inspector_follows",
    "show_grid",
    "grid_strength",
    "show_statistics",
    "show_activity_bar",
    "collect_labels",
    "keymap",
    "terminal_text_scale",
    "terminal_cursor",
    "terminal_cursor_blink",
    "terminal_scrollback",
    "terminal_agent",
    "terminal_agent_command",
    "terminal_agent_model",
    "terminal_collapsed",
    "terminal_shell",
    "terminal_shell_args",
    "workspace_layout",
    "arrangements",
    "dock_floats",
    "decision_model",
    "capture_issue",
    "capture_issue_repo",
    "external_edits",
    "auto_save_interval",
    "editor_source",
    "view",
];

fn shipped_file() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SETTINGS_FILE);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("the settings defaults are a file: {}: {e}", path.display()))
}

#[test]
fn the_file_states_every_field_and_the_editor_ships_what_it_says() {
    let json = blueprint_model::yaml::to_json(&shipped_file(), SETTINGS_FILE).unwrap_or_else(|p| panic!("{}", p.line()));
    let settings = json["settings"].as_object().expect("the file holds `settings:`");
    let mut stated: Vec<&str> = settings.keys().map(String::as_str).collect();
    stated.sort_unstable();
    let mut wanted = FIELDS.to_vec();
    wanted.sort_unstable();
    assert_eq!(stated, wanted, "the file states each field of EditorSettings once");
    assert_eq!(json["version"], 1, "the file states its version");

    assert_eq!(EditorSettings::default(), shipped_defaults(), "the compiled file says what the editor always shipped with");
    assert_eq!(ViewSettings::default(), shipped_defaults().view, "and the camera's tunables too");
}

#[test]
fn a_saved_default_reaches_the_running_editor_and_the_persons_own_value_still_wins() {
    let mut editor = editor("settings_default_saved", true, None);
    let user_file = editor.checkout.parent().expect("the checkout sits in the test's folder").join("user_config/settings.yaml");
    let settings = |app: &bevy::prelude::App| app.world().resource::<EditorSettings>().clone();
    assert_eq!(settings(&editor.app).grid_strength, 1.0, "the unedited editor has the shipped default");
    assert!(!settings(&editor.app).show_statistics, "and the shipped default");

    let file = editor.checkout.join(CRATE_DIR).join(SETTINGS_FILE);
    let shipped = std::fs::read_to_string(&file).expect("the copied defaults");
    let saved = shipped.replacen("grid_strength: 1.0", "grid_strength: 0.5", 1).replacen("show_statistics: false", "show_statistics: true", 1);
    assert_ne!(saved, shipped, "the file states both defaults");
    std::fs::write(&file, &saved).expect("saved defaults");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| settings(app).grid_strength == 0.5 && settings(app).show_statistics);
    assert!(seen.is_some(), "never saw the saved defaults: {:?}", settings(&editor.app));
    let revision = editor.app.world().resource::<bevy_dark_factory::chrome_files::ChromeFiles>().revision(SETTINGS_FILE);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(SETTINGS_FILE, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved defaults are applied");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the verdict names the content in use");

    // The person's own file lays over the default, key by key: it states `grid_strength`, not `show_statistics`.
    bevy_dark_factory::setting_catalogue::edit_layer(&user_file, |layer| {
        layer.grid_strength = Some(0.8);
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let own = pump_until(&mut editor.app, SHOWN_WITHIN, |app| settings(app).grid_strength == 0.8);
    assert!(own.is_some(), "the person's own value never won: {:?}", settings(&editor.app));
    assert!(settings(&editor.app).show_statistics, "while the key the person never stated follows the saved default");

    // A file that does not read is refused by its line, and the last good defaults stay.
    std::fs::write(&file, format!("version: 1\nsettings: [\n{saved}")).expect("a broken file");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SETTINGS_FILE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(refused.is_some(), "never saw the broken defaults refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(SETTINGS_FILE).expect("a verdict").clone();
    let ChromeOutcome::Refused { line, reason, .. } = &latest.outcome else { panic!("refused") };
    assert!(line.is_some(), "a refusal names the line: {reason}");
    assert_eq!(latest.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the content in use is the last good file");
    assert!(settings(&editor.app).show_statistics, "the last good defaults stay in use");

    // A default no person could set is refused as a person's own file would be, naming the key.
    std::fs::write(&file, shipped.replacen("text_scale: 1.0", "text_scale: 9.0", 1)).expect("an out of range default");
    let range = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SETTINGS_FILE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("text_scale")))
    });
    assert!(range.is_some(), "never saw text_scale 9.0 refused");

    // A field the file leaves out is refused by its name: it has no default to fall back on.
    std::fs::write(&file, shipped.replacen("  show_grid: true\n", "", 1)).expect("a file without a field");
    let missing = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SETTINGS_FILE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("show_grid")))
    });
    assert!(missing.is_some(), "never saw the missing show_grid refused");
}

#[test]
fn a_release_reads_no_saved_default() {
    let mut editor = editor("settings_default_release", false, None);
    let file = editor.checkout.join(CRATE_DIR).join(SETTINGS_FILE);
    std::fs::write(&file, shipped_file().replacen("grid_strength: 1.0", "grid_strength: 0.5", 1)).expect("saved defaults");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| app.world().resource::<EditorSettings>().grid_strength != 1.0);
    assert!(moved.is_none(), "a release read a default from a checkout");
}
