//! **A settings file that names a path with no checkout still reads** (HC-04, #771; `docs/design/hot-chrome.md` C2).
//!
//! `SettingsLayer` is `deny_unknown_fields` and keeps `editor_source` parseable in every build. Naming a path that holds no
//! checkout used to refuse the whole file in every build, which dropped a person's other settings at first start. It is now
//! development mode's question: `editor_source: /gone/checkout` beside `theme: Parchment` applies Parchment with and without
//! `DevModePlugin`, and the chrome stays the compiled copy.

use bevy_dark_factory::settings::Theme;
use bevy_gooey::GooeySkin;

use crate::chrome_checkout_support::state_chrome;
use crate::fixtures;
use crate::settle_support;

fn applies_parchment(name: &str, development_mode: bool) {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let gone = root.join("no_such_checkout");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\ntheme: Parchment\n", gone.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<bevy_dark_factory::settings::EditorSettings>().theme, Theme::Parchment, "the settings file read");
    let parchment = bevy_dark_factory::style::compiled_for(Theme::Parchment).skin;
    assert_eq!(app.world().resource::<GooeySkin>().background, parchment.background, "Parchment is drawn");
    assert_eq!(state_chrome(&mut app)["source"], "compiled", "with no checkout the chrome is the compiled copy");
}

#[test]
fn a_settings_file_naming_no_checkout_still_reads_in_a_release() {
    applies_parchment("no_checkout_release", false);
}

#[test]
fn a_settings_file_naming_no_checkout_still_reads_in_development_mode() {
    applies_parchment("no_checkout_development", true);
}
