//! **Without development mode the editor reads only compiled chrome** (HC-04, #771; `docs/design/hot-chrome.md` C1).
//!
//! The same edited copy of the chrome as `a_chrome_file_saved_in_the_checkout_reaches_the_running_editor`, named by the same
//! `editor_source` setting, with no `DevModePlugin`: the editor draws the compiled value, before and after the copy is edited
//! again, its table is the compiled one and its digest says so.

use bevy_dark_factory::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdicts};

use crate::chrome_checkout_support::{SLACK_PX, WIDE_BAR_H, bar_height, base_sheet, editor, sheet_with_bar_h, state_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_for};

const BASE: &str = "src/style/editor.yaml";

#[test]
fn without_development_mode_the_editor_reads_only_compiled_chrome() {
    let mut editor = editor("chrome_compiled_only", false, Some(sheet_with_bar_h(WIDE_BAR_H)));
    let shipped = bevy_dark_factory::style::compiled_default().metrics.layout.bar_h;
    assert!((shipped - WIDE_BAR_H).abs() > 1.0, "the edit is not the shipped value");
    assert!((bar_height(&editor.app) - shipped).abs() < SLACK_PX, "the edited copy is not read: the bar is the compiled {shipped}");

    let state = state_chrome(&mut editor.app);
    assert_eq!(state["source"], "compiled");
    assert_eq!(state["digest"], ChromeFiles::default().digest(), "the digest is the compiled table's: nothing was read from disk");
    let files = editor.app.world().resource::<ChromeFiles>();
    assert_eq!(files.bytes(BASE), chrome_files::compiled(BASE), "the table holds the compiled bytes");
    assert_eq!(files.revision(BASE), chrome_files::COMPILED_REVISION);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().latest(BASE).expect("the base sheet was decided");
    assert_eq!(verdict.outcome, ChromeOutcome::Applied);

    // A save after start is not followed either.
    std::fs::write(base_sheet(&editor.checkout), sheet_with_bar_h(WIDE_BAR_H + 4.0)).expect("a saved sheet");
    pump_for(&mut editor.app, SHOWN_WITHIN);
    assert!((bar_height(&editor.app) - shipped).abs() < SLACK_PX, "a save is not followed without development mode");
    assert_eq!(state_chrome(&mut editor.app)["source"], "compiled");
}
