//! **The completeness hold: the editor's chrome is built from views, and no production file draws a thing by hand** (HC-09, #776; HC-37, #804;
//! `docs/design/hot-chrome.md` C8).
//!
//! A panel is a view file (`src/views/<view>.yaml`), and what a view cannot say is a host widget (`src/view_widgets/`). Every other
//! way of drawing a thing is hand-built: a call of a gooey widget the registry names, a `chrome::<fn>(` helper that has a `chrome_<fn>` host
//! widget, a `Text::new(`, a `Tooltip::new(`, a `.note("` and a `.note(format!(`. `tests/chrome_scan_support.rs` is the scanner and
//! documents what it counts and skips; it skips comments and test modules, and `chrome.rs`, `view_widgets/**`, `surface.rs` and
//! `view.rs` are the vocabulary and are not counted.
//!
//! # The table is gone
//!
//! The series began with a ratchet: a table of the files that still held hand-built units, each count lowered by the row that converted
//! the file and never raised. Every row converted its files, the table reached zero with the dialogs, reports and overlays (HC-36, #803),
//! and the table was deleted with this test made total: **every production file outside the vocabulary counts 0**. A new hand-built
//! unit is therefore a failure its author removes, by a view or, for what a view cannot say, a host widget, which
//! `the_host_widgets_stay_small.rs` holds small.

use crate::fixtures;

use crate::chrome_scan_support as scan;

#[test]
fn the_editor_holds_no_hand_built_units() {
    let _ = fixtures::DEFAULT_KIT;
    let (widgets, chrome_fns) = scan::registry_names();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut report = Vec::new();
    for file in scan::sources(&root) {
        if scan::is_exempt(&file) {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let found = scan::hand_built(&text, &widgets, &chrome_fns);
        if found > 0 {
            report.push(format!("{file} holds {found} hand-built units"));
        }
    }
    assert!(
        report.is_empty(),
        "the chrome is built from views: draw each of these from a view (`src/views/<view>.yaml`), and what a view cannot say as a host widget (`src/view_widgets/`), never by hand.\n{}",
        report.join("\n")
    );
}

#[test]
fn the_registry_names_the_furniture_of_chrome_as_host_widgets() {
    let (widgets, chrome_fns) = scan::registry_names();
    assert!(widgets.iter().any(|name| name == "label"), "the registry carries gooey's catalogue");
    for name in ["section", "wrapping_row", "fill_text", "rigid_row", "gapped_row", "spaced_row", "end_row"] {
        assert!(chrome_fns.iter().any(|f| f == name), "`chrome::{name}` returns the entity commands of a spawn and has its host widget `chrome_{name}`");
    }
}
