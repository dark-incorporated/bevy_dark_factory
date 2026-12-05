//! **A toast's linger comes from the style file** (HC-08, #775; `docs/design/hot-chrome.md` C6).
//!
//! Gooey's `ToastSettings` has four fields that are a number of seconds (`base_seconds`, `action_seconds`, `fade_seconds`,
//! `merge_seconds`); each is a key of `metrics.timing` (`toast.base_s`, `toast.action_s`, `toast.fade_s`, `toast.merge_s`). The
//! shipped sheet says what gooey's defaults said, so nothing moves; a sheet saved in the checkout moves each field in the running
//! editor with no rebuild, and the toast's linger (gooey's `toast_hold`) with it. A sheet that says a delay is negative, or whose key
//! is not `<area>.<name>_s|ms`, is refused by the field's name and the last good delays stay.

#[allow(unused_imports)] // the shape every test file starts with.
use crate::fixtures;

use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::style::{self, Timing};
use bevy_gooey::ToastSettings;

use crate::chrome_checkout_support::{base_sheet, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const BASE: &str = "src/style/editor.yaml";

/// What the editor's toasts did before the sheet owned them: gooey's defaults.
const SHIPPED: [(&str, f32); 4] = [("toast.base_s", 2.0), ("toast.action_s", 6.0), ("toast.fade_s", 0.3), ("toast.merge_s", 2.0)];

/// The sheet's four toast delays, moved to values no default has.
const EDITED: [(&str, f32); 4] = [("toast.base_s", 7.5), ("toast.action_s", 11.0), ("toast.fade_s", 0.9), ("toast.merge_s", 4.5)];

/// A message of this many characters, and gooey's default reading speed, make the linger arithmetic concrete.
const MESSAGE_CHARS: usize = 10;

/// The shipped sheet with each of `values` written as its key's value.
fn sheet_with(values: &[(&str, f32)]) -> String {
    let mut sheet = include_str!("../src/style/editor.yaml").to_owned();
    for (key, value) in values {
        let line = sheet.lines().find(|l| l.trim_start().starts_with(&format!("{key}:"))).unwrap_or_else(|| panic!("the sheet states {key}"));
        let comment = line.find('#').map_or(String::new(), |at| format!("  {}", &line[at..]));
        sheet = sheet.replacen(line, &format!("    {key}: {value:?}{comment}"), 1);
    }
    sheet
}

fn settings(app: &bevy::prelude::App) -> ToastSettings {
    app.world().resource::<ToastSettings>().clone()
}

/// How long gooey stands a toast of [`MESSAGE_CHARS`] characters with no action, under `settings`.
fn linger(settings: &ToastSettings) -> f32 {
    bevy_gooey::toast_hold(MESSAGE_CHARS, settings.base_seconds, settings.chars_per_second, settings.duration_scale)
}

fn fields(settings: &ToastSettings) -> [f32; 4] {
    [settings.base_seconds, settings.action_seconds, settings.fade_seconds, settings.merge_seconds]
}

#[test]
fn the_shipped_sheet_says_what_the_toasts_always_did() {
    let app = editor("toast_timings_shipped", true, None).app;
    for (key, seconds) in SHIPPED {
        assert_eq!(style::metrics().timing.get(key).copied(), Some(seconds), "the sheet's {key}");
    }
    assert_eq!(fields(&settings(&app)), SHIPPED.map(|(_, seconds)| seconds), "the toasts keep their delays");
    assert_eq!(settings(&app).anchor, bevy_gooey::ToastAnchor::TopCenter, "and their place");
}

#[test]
fn every_seconds_field_of_the_toast_settings_is_a_key_of_the_sheet() {
    // gooey's own defaults are the four numbers the sheet ships: a field the sheet does not carry would keep a number nobody can edit.
    let gooey = ToastSettings::default();
    assert_eq!(fields(&gooey), SHIPPED.map(|(_, seconds)| seconds), "a new seconds field in ToastSettings needs a key");
    for (key, _) in SHIPPED {
        assert!(style::compiled_default().metrics.timing.contains_key(key), "{key} is in the compiled sheet");
    }
}

#[test]
fn a_sheet_saved_in_the_checkout_moves_the_toasts_delays() {
    let mut editor = editor("toast_timings_saved", true, None);
    let before = linger(&settings(&editor.app));
    assert_eq!(before, 2.5, "a ten-character toast stood 2.5 s");

    std::fs::write(base_sheet(&editor.checkout), sheet_with(&EDITED)).expect("a saved sheet");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| fields(&settings(app)) == EDITED.map(|(_, seconds)| seconds));
    assert!(seen.is_some(), "the delays never moved: {:?}", fields(&settings(&editor.app)));
    assert_eq!(linger(&settings(&editor.app)), 8.0, "a ten-character toast now stands 7.5 s + 0.5 s");
    assert_eq!(settings(&editor.app).anchor, bevy_gooey::ToastAnchor::TopCenter, "the place is not the sheet's");
    let verdict = editor.app.world().resource::<ChromeVerdicts>().latest(BASE).expect("a verdict").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied);
    assert_eq!(style::timing(Timing("toast.base_s")), 7.5, "and the reader of a timing sees it");

    // Putting the shipped sheet back puts the delays back.
    std::fs::write(base_sheet(&editor.checkout), include_str!("../src/style/editor.yaml")).expect("the shipped sheet");
    let back = pump_until(&mut editor.app, SHOWN_WITHIN, |app| fields(&settings(app)) == SHIPPED.map(|(_, seconds)| seconds));
    assert!(back.is_some(), "the shipped delays never came back: {:?}", fields(&settings(&editor.app)));
}

#[test]
fn a_timing_that_is_not_a_delay_is_refused_by_name_and_the_last_good_delays_stay() {
    let mut editor = editor("toast_timings_refused", true, None);
    for (why, key, value, named) in [
        ("a negative delay", "toast.base_s", "-1.0", "metrics.timing.toast.base_s"),
        ("a delay that is not a number", "toast.fade_s", "slow", "toast.fade_s"),
    ] {
        let sheet = sheet_with(&EDITED).lines().map(|l| if l.trim_start().starts_with(&format!("{key}:")) { format!("    {key}: {value}") } else { l.to_owned() }).collect::<Vec<_>>().join("\n");
        let revision_before = editor.app.world().resource::<ChromeFiles>().revision(BASE);
        std::fs::write(base_sheet(&editor.checkout), format!("{sheet}\n")).expect("a saved sheet");
        // The refusal of **this** save: a verdict on a revision past the one the previous case left.
        let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
            app.world().resource::<ChromeVerdicts>().latest(BASE).is_some_and(|v| v.revision > revision_before && matches!(v.outcome, ChromeOutcome::Refused { .. }))
        });
        assert!(refused.is_some(), "{why} was never refused");
        let ChromeOutcome::Refused { reason, .. } = editor.app.world().resource::<ChromeVerdicts>().latest(BASE).expect("a verdict").outcome.clone() else { panic!("refused") };
        assert!(reason.contains(named), "{why}: the refusal names the field: {reason}");
        assert_eq!(fields(&settings(&editor.app)), SHIPPED.map(|(_, seconds)| seconds), "{why}: the last good delays stay");
    }

    // A key whose unit is not in its name is not a timing.
    let sheet = include_str!("../src/style/editor.yaml").replacen("toast.fade_s:", "toast.fade:", 1);
    std::fs::write(base_sheet(&editor.checkout), sheet).expect("a saved sheet");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(BASE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("toast.fade")))
    });
    assert!(refused.is_some(), "a key with no unit was never refused");
}
