//! **A required timing missing from the sheet is refused** (HC-08, #775; `docs/design/hot-chrome.md` C6).
//!
//! A module that reads a delay names it with `require_timings`. A sheet that lacks the key is refused **naming the key**, and no
//! default delay stands in for it (SEKE 2015, `10.18293_seke2015-018`: an untranslated string falls back to the default locale, and
//! the fallback hides the gap). At build that is an editor that cannot be made; in development mode a saved sheet that lacks the key
//! is refused with its verdict and the last good delays stay.

#[allow(unused_imports)] // the shape every test file starts with.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::style::{self, EditorMetrics, RequiredTimings, Timing, TimingAppExt, check_timings, timing_key_problem, unread_timings};

use crate::chrome_checkout_support::{base_sheet, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const BASE: &str = "src/style/editor.yaml";
const MERGE_LINE: &str = "toast.merge_s:";

fn metrics_with(keys: &[&str]) -> EditorMetrics {
    let mut metrics = EditorMetrics::default();
    for key in keys {
        metrics.timing.insert((*key).to_owned(), 1.0);
    }
    metrics
}

fn required(keys: &[&'static str]) -> RequiredTimings {
    RequiredTimings(keys.iter().map(|key| Timing(key)).collect())
}

#[test]
fn a_missing_key_is_named_and_a_present_one_passes() {
    let refusal = check_timings(&metrics_with(&["a.one_s"]), &required(&["a.one_s", "a.two_ms", "b.three_s"])).expect_err("two keys are missing");
    assert!(refusal.contains("a.two_ms") && refusal.contains("b.three_s") && !refusal.contains("a.one_s"), "the refusal names exactly what is missing: {refusal}");
    assert!(check_timings(&metrics_with(&["a.one_s", "extra.key_s"]), &required(&["a.one_s"])).is_ok(), "an extra key is not a missing one");
    assert!(check_timings(&EditorMetrics::default(), &RequiredTimings::default()).is_ok(), "nothing required, nothing missing");
}

#[test]
fn a_key_nothing_requires_is_unread() {
    assert_eq!(unread_timings(&metrics_with(&["a.one_s", "a.stale_s"]), &required(&["a.one_s"])), vec!["a.stale_s".to_owned()]);
}

#[test]
fn the_unit_is_in_the_name() {
    for good in ["toast.base_s", "loading.settle_cap_s", "a_b.c9_ms", "x.y_z_s"] {
        assert_eq!(timing_key_problem(good), None, "{good}");
    }
    for bad in ["toast.base", "toast_base_s", "Toast.base_s", "toast.Base_s", "toast.base_m", ".base_s", "toast._s", "toast.base_ss", "toast.a.b_s", "9.base_s", ""] {
        assert!(timing_key_problem(bad).is_some(), "`{bad}` is not a timing key");
    }
}

/// The timings the editor requires: those of the plugins the harness builds, and of the loading screen's plugin, which only `main` adds.
fn the_editors_required_timings(app: &App) -> RequiredTimings {
    let mut loading = App::new();
    loading.add_plugins(bevy_dark_factory::loading::LoadingPlugin);
    let mut all = app.world().resource::<RequiredTimings>().clone();
    all.0.extend(loading.world().resource::<RequiredTimings>().0.iter().copied());
    all
}

#[test]
fn the_shipped_sheets_hold_every_timing_the_editor_requires() {
    let app = editor("timing_shipped_holds", true, None).app;
    let required = the_editors_required_timings(&app);
    assert!(required.0.contains(&Timing("toast.merge_s")) && required.0.contains(&Timing("loading.settle_cap_s")), "the editor names its delays: {required:?}");
    for theme in [bevy_dark_factory::settings::Theme::ToolDark, bevy_dark_factory::settings::Theme::Parchment, bevy_dark_factory::settings::Theme::HighContrast] {
        check_timings(&style::compiled_for(theme).metrics, &required).unwrap_or_else(|e| panic!("{theme:?}: {e}"));
    }
}

#[test]
fn a_build_whose_compiled_sheets_lack_a_required_timing_cannot_start() {
    let mut app = App::new();
    app.add_plugins(style::StylePlugin);
    app.require_timings(&[Timing("nowhere.never_written_s")]);
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.finish()));
    let said = match started {
        Ok(()) => panic!("the app started with a required timing missing"),
        Err(payload) => payload.downcast_ref::<String>().cloned().unwrap_or_default(),
    };
    assert!(said.contains("nowhere.never_written_s"), "the panic names the timing: {said}");
}

#[test]
fn a_saved_sheet_that_lacks_a_required_timing_is_refused_and_the_last_good_delays_stay() {
    let mut editor = editor("timing_missing_refused", true, None);
    let shipped = include_str!("../src/style/editor.yaml");
    let lacking: String = shipped.lines().filter(|line| !line.trim_start().starts_with(MERGE_LINE)).map(|l| format!("{l}\n")).collect();
    assert_ne!(lacking, shipped, "the sheet states {MERGE_LINE}");
    std::fs::write(base_sheet(&editor.checkout), &lacking).expect("a saved sheet");

    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(BASE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(seen.is_some(), "the sheet that lacks a required timing was never refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(BASE).expect("a verdict").clone();
    let ChromeOutcome::Refused { reason, .. } = &latest.outcome else { panic!("refused") };
    assert!(reason.contains("toast.merge_s"), "the refusal names the timing: {reason}");
    assert_eq!(latest.live_sha, sha256_hex(shipped.as_bytes()), "the sheet in use is the last good one");
    assert_eq!(bevy_dark_factory::style::timing(Timing("toast.merge_s")), 2.0, "no default stands in: the last good delay is read");
    assert_eq!(editor.app.world().resource::<bevy_gooey::ToastSettings>().merge_seconds, 2.0, "the toasts keep their delay");

    // Putting the key back mends it.
    std::fs::write(base_sheet(&editor.checkout), shipped).expect("the sheet put back");
    let mended = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(BASE).is_some_and(|v| !matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(mended.is_some(), "the sheet put back was never taken");
}
