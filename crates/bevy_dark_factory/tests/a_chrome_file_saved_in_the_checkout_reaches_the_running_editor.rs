//! **A chrome file saved in the checkout reaches the running editor** (HC-04, #771; `docs/design/hot-chrome.md` C2).
//!
//! In development mode (`DevModePlugin`) the editor reads every chrome file from its source checkout and follows the folders.
//! The `editor_source` setting names a temporary copy of the chrome directories (which holds the checkout's `SOURCE_MARK`
//! file); `metrics.layout.bar_h` is edited there and the running editor draws the bar at its new height within the follow
//! sweep, and the file's verdict is `Applied`. A file that does not read is refused by line and the last good height stays.

use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts};

use crate::chrome_checkout_support::{SLACK_PX, WIDE_BAR_H, bar_height, base_sheet, editor, sheet_with_bar_h, state_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const BASE: &str = "src/style/editor.yaml";

#[test]
fn a_chrome_file_saved_in_the_checkout_reaches_the_running_editor() {
    let mut editor = editor("chrome_saved_in_checkout", true, None);
    let shipped = bevy_dark_factory::style::metrics().layout.bar_h;
    assert!((bar_height(&editor.app) - shipped).abs() < SLACK_PX, "the unedited copy draws the shipped bar");
    assert_eq!(state_chrome(&mut editor.app)["source"], "checkout", "development mode reads the checkout");
    let digest_before = state_chrome(&mut editor.app)["digest"].clone();

    let sheet = sheet_with_bar_h(WIDE_BAR_H);
    std::fs::write(base_sheet(&editor.checkout), &sheet).expect("a saved sheet");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| (bar_height(app) - WIDE_BAR_H).abs() < SLACK_PX);
    assert!(seen.is_some(), "never saw the bar drawn at {WIDE_BAR_H}: it is {}", bar_height(&editor.app));

    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(BASE);
    assert_eq!(files.text(BASE).expect("the base sheet"), sheet, "the table holds the saved bytes");
    let verdicts = editor.app.world().resource::<ChromeVerdicts>();
    let verdict = verdicts.of_revision(BASE, revision).unwrap_or_else(|| panic!("no verdict on revision {revision}"));
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved sheet is applied");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(sheet.as_bytes()), "the verdict names the content in use");
    assert_ne!(state_chrome(&mut editor.app)["digest"], digest_before, "the digest moved with the bytes");

    // A sheet that does not read is refused by its line, and the last good bar stays.
    std::fs::write(base_sheet(&editor.checkout), format!("version: 1\nmetrics: [\n{sheet}")).expect("a broken sheet");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(BASE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(refused.is_some(), "never saw the broken sheet refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(BASE).expect("a verdict").clone();
    let ChromeOutcome::Refused { line, reason, .. } = &latest.outcome else { panic!("refused") };
    assert!(line.is_some(), "a refusal names the line: {reason}");
    assert_eq!(latest.live_sha, bevy_dark_factory::chrome_files::sha256_hex(sheet.as_bytes()), "the content in use is the last good sheet");
    assert!((bar_height(&editor.app) - WIDE_BAR_H).abs() < SLACK_PX, "the last good bar stays");
    assert!(editor.app.world().resource::<ChromeVerdicts>().ring(BASE).count() >= 3, "every revision has its verdict in the ring");
}
