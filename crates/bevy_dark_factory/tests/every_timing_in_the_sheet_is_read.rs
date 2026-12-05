//! **Every timing in the sheet is read** (HC-08, #775; `docs/design/hot-chrome.md` C6, the full-app ratchet).
//!
//! A key of `metrics.timing` that no site names with `require_timings` is a number nothing reads: an agent would edit it and nothing
//! would change. The check is `style::unread_timings`; this test runs it over the shipped editor, in every theme's sum, and over a sheet
//! with a key added that nothing reads, which it names. It also holds the other direction: the compiled sheet states each key the
//! editor requires, and each is a finite delay.

#[allow(unused_imports)] // the shape every test file starts with.
use crate::fixtures;

use bevy_dark_factory::settings::Theme;
use bevy_dark_factory::style::{self, RequiredTimings, unread_timings};

use crate::settle_support;

fn editor(name: &str) -> bevy::prelude::App {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app
}

#[test]
fn every_timing_in_the_sheet_is_read() {
    let app = editor("every_timing_is_read");
    // The plugins `main` adds that the harness does not: the loading screen's.
    let mut loading = bevy::prelude::App::new();
    loading.add_plugins(bevy_dark_factory::loading::LoadingPlugin);
    let mut all = app.world().resource::<RequiredTimings>().clone();
    all.0.extend(loading.world().resource::<RequiredTimings>().0.iter().copied());
    let required = &all;
    assert!(!required.0.is_empty(), "the shipped editor names the delays it reads");
    for theme in [Theme::ToolDark, Theme::Parchment, Theme::HighContrast] {
        let sheet = style::compiled_for(theme).metrics;
        assert!(!sheet.timing.is_empty(), "{theme:?}: the sheet has timings");
        assert_eq!(unread_timings(&sheet, required), Vec::<String>::new(), "{theme:?}: a timing nothing reads");
        assert!(sheet.timing.values().all(|seconds| seconds.is_finite() && *seconds >= 0.0), "{theme:?}: a delay is a finite number of at least 0");
    }
    // The running sheet is the compiled one, and it states every timing the editor requires.
    assert_eq!(style::check_timings(&style::metrics(), required), Ok(()), "a required timing the live sheet lacks");

    // A key nothing reads is named.
    let mut sheet = style::compiled_default().metrics;
    sheet.timing.insert("toast.orphan_ms".to_owned(), 250.0);
    assert_eq!(unread_timings(&sheet, required), vec!["toast.orphan_ms".to_owned()], "the key nothing reads is named");
}

#[test]
fn the_loading_screens_defaults_are_the_sheets() {
    use bevy_dark_factory::loading::{LoadTiming, SettleBudget};
    use std::time::Duration;
    let sheet = style::compiled_default().metrics.timing;
    let seconds = |key: &str| Duration::from_secs_f32(sheet[key]);
    assert_eq!(LoadTiming::default().spinner_after, seconds("loading.spinner_after_s"));
    assert_eq!(LoadTiming::default().progress_after, seconds("loading.progress_after_s"));
    assert_eq!(SettleBudget::default().cap, seconds("loading.settle_cap_s"));
    // What the screen did before the sheet owned it.
    assert_eq!((LoadTiming::default().spinner_after, LoadTiming::default().progress_after), (Duration::from_secs(1), Duration::from_secs(10)));
    assert_eq!(SettleBudget::default().cap, Duration::from_secs(10));
}
