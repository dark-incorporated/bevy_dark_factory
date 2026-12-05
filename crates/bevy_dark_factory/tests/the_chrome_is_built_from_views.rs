//! **The completeness ratchet: the editor's chrome is built from views, and the count of what is not may only fall** (HC-09, #776;
//! `docs/design/hot-chrome.md` C8).
//!
//! A panel is a view file (`src/views/<view>.yaml`), and what a view cannot say is a host widget (`src/view_widgets/`). Every other
//! way of drawing a thing is hand-built: a call of a gooey widget the registry names, a `chrome::<fn>(` helper that has a `chrome_<fn>` host
//! widget, a `Text::new(`, a `Tooltip::new(`, a `.note("` and a `.note(format!(`. `tests/chrome_scan_support.rs` is the scanner and
//! documents what it counts and skips; it skips comments and test modules, and `chrome.rs`, `view_widgets/**`, `surface.rs` and
//! `view.rs` are the vocabulary and are not counted.
//!
//! # How a number goes down
//!
//! A file's count is in [`HAND_BUILT_LEFT`]. The test asserts exact equality for each file, and a file that is not in the table must
//! count 0. A migration row that converts a file lowers its entry in the same commit that converts it, and a file at 0 leaves the
//! table. A count is never raised: what a view cannot say is a host widget, which `the_host_widgets_stay_small.rs` holds small.
//! There is no total line, so lanes lowering different files merge cleanly. Each entry names the row that owns it.

use crate::fixtures;

use crate::chrome_scan_support as scan;

/// **The files that still hold hand-built units, with the number each holds** (production code only). Sorted by path, one entry a line,
/// each preceded by the row that owns it. Measured on 2026-12-05 by this test over the tree at HC-09.
const HAND_BUILT_LEFT: &[(&str, usize)] = &[
    // HC-27
    ("activity_bar.rs", 2),
    // HC-36
    ("agent_guide.rs", 2),
    // HC-25
    ("agent_view.rs", 16),
    // HC-26
    ("anim_stage.rs", 9),
    // HC-26
    ("anim_tab.rs", 76),
    // HC-36
    ("anim_watch.rs", 1),
    // HC-36
    ("app_verbs.rs", 10),
    // HC-31
    ("audio_panel.rs", 3),
    // HC-36
    ("audit_view.rs", 11),
    // HC-28
    ("badges.rs", 10),
    // HC-28
    ("balloon.rs", 3),
    // HC-36
    ("build.rs", 12),
    // HC-36
    ("build_view.rs", 3),
    // HC-36
    ("checks_view.rs", 3),
    // HC-36
    ("chrome_files.rs", 1),
    // HC-36
    ("command_palette.rs", 2),
    // HC-28
    ("compass.rs", 5),
    // HC-32
    ("compose.rs", 32),
    // HC-36
    ("confirm.rs", 9),
    // HC-35
    ("console.rs", 17),
    // HC-28
    ("crosslinks.rs", 6),
    // HC-36
    ("decision_model.rs", 3),
    // HC-25
    ("declared_hold.rs", 3),
    // HC-30
    ("design_areas.rs", 5),
    // HC-30
    ("design_view.rs", 30),
    // HC-27
    ("dock_float.rs", 5),
    // HC-19
    ("editor.rs", 208),
    // HC-36
    ("empty_state.rs", 4),
    // HC-31
    ("environment.rs", 7),
    // HC-36
    ("family_host.rs", 2),
    // HC-31
    ("family_panel.rs", 3),
    // HC-33
    ("file_outline.rs", 2),
    // HC-33
    ("files.rs", 23),
    // HC-33
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("files_menu.rs", 9),
    // HC-33
    ("files_panel.rs", 18),
    // HC-28
    ("follow.rs", 9),
    // HC-31
    ("game_ui_preview.rs", 10),
    // HC-34
    ("game_view.rs", 16),
    // HC-36
    ("help.rs", 2),
    // HC-25
    ("history_blockers.rs", 9),
    // HC-27
    ("inspector_view.rs", 6),
    // HC-36
    ("issue_compose_panel.rs", 19),
    // HC-25
    ("jobs.rs", 3),
    // HC-29
    ("keymap_screen.rs", 18),
    // HC-32
    ("labels.rs", 6),
    // HC-23
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("launcher.rs", 55),
    // HC-36
    ("layout_arrangements.rs", 4),
    // HC-32
    ("library_browser.rs", 6),
    // HC-36
    ("light_overlay.rs", 3),
    // HC-36
    ("live.rs", 1),
    // HC-24
    ("loading.rs", 19),
    // HC-36
    ("marks.rs", 1),
    // HC-27
    ("menu_bar.rs", 25),
    // HC-23
    ("new_project.rs", 12),
    // HC-25
    ("night_shift.rs", 28),
    // HC-28
    ("note_card.rs", 32),
    // HC-36
    ("notice.rs", 4),
    // HC-27
    ("one_line.rs", 8),
    // HC-36
    ("ops_brp.rs", 4),
    // HC-36
    ("ops_people.rs", 1),
    // HC-34
    ("ops_play.rs", 3),
    // HC-36
    ("ops_pool.rs", 1),
    // HC-27
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("outliner.rs", 6),
    // HC-32
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("palette_menu.rs", 4),
    // HC-36
    ("pie.rs", 2),
    // HC-32
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("piece_menu.rs", 4),
    // HC-36
    ("present.rs", 1),
    // HC-27
    ("problems_view.rs", 10),
    // HC-35
    ("profile.rs", 8),
    // HC-36
    ("report.rs", 18),
    // HC-36
    ("report_issue.rs", 1),
    // HC-36
    ("scale_chords.rs", 1),
    // HC-32
    ("semantic_panel.rs", 8),
    // HC-27
    ("session.rs", 7),
    // HC-29
    // HC-29: 35 since HC-06 added the development-only editor_source row (#773); that row converts with the screen.
    ("settings_screen.rs", 35),
    // HC-27
    ("shell_rails.rs", 2),
    // HC-27
    ("shell_view.rs", 7),
    // HC-36
    ("snip.rs", 6),
    // HC-36
    ("style_inspect.rs", 5),
    // HC-35
    // HC-39: the scanner counts the names bevy_gooey#140 registered; the code did not change.
    ("terminal_pane.rs", 42),
    // HC-35
    ("terminal_view.rs", 4),
    // HC-21
    ("tiles.rs", 151),
    // HC-23
    ("token_prompt.rs", 5),
    // HC-27
    ("toolbar.rs", 9),
    // HC-36
    ("tour.rs", 5),
    // HC-36
    ("trusted.rs", 2),
    // HC-27
    ("ui.rs", 2),
    // HC-25
    ("undo_ask_view.rs", 9),
    // HC-24
    ("update.rs", 3),
    // HC-36
    ("view_lease.rs", 1),
    // HC-25
    ("wish_view.rs", 70),
    // HC-36
    ("words.rs", 2),
    // HC-31
    ("workspace_panels.rs", 9),
    // HC-31
    ("world_lists.rs", 3),
];

#[test]
fn the_editor_holds_no_more_hand_built_units_than_it_is_counted_to() {
    let _ = fixtures::DEFAULT_KIT;
    let (widgets, chrome_fns) = scan::registry_names();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut report = Vec::new();
    let mut measured = Vec::new();
    for file in scan::sources(&root) {
        if scan::is_exempt(&file) {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let found = scan::hand_built(&text, &widgets, &chrome_fns);
        let left = HAND_BUILT_LEFT.iter().find(|(name, _)| *name == file).map_or(0, |(_, left)| *left);
        if found != left {
            report.push(format!("{file} holds {found} hand-built units and is counted at {left}"));
        }
        if found > 0 {
            measured.push(format!("    (\"{file}\", {found}),"));
        }
    }
    assert!(
        report.is_empty(),
        "the chrome's hand-built units moved: lower an entry of HAND_BUILT_LEFT when a row converts a file, and never raise one (what a view cannot say is a host widget).\n{}\n\nmeasured table:\n{}",
        report.join("\n"),
        measured.join("\n")
    );
}

#[test]
fn the_table_is_sorted_and_holds_no_file_at_zero() {
    let names: Vec<&str> = HAND_BUILT_LEFT.iter().map(|(name, _)| *name).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(names, sorted, "HAND_BUILT_LEFT is sorted by path and names each file once");
    assert!(HAND_BUILT_LEFT.iter().all(|(_, left)| *left > 0), "a file at 0 leaves the table: a file the table does not name counts 0");
}

#[test]
fn every_entry_names_a_file_and_a_row_owns_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/the_chrome_is_built_from_views.rs")).expect("this file");
    let lines: Vec<&str> = source.lines().collect();
    for (file, _) in HAND_BUILT_LEFT {
        assert!(root.join(file).is_file(), "{file} is in HAND_BUILT_LEFT and is not a file of src/");
        let at = lines.iter().position(|line| line.trim_start().starts_with(&format!("(\"{file}\","))).unwrap_or_else(|| panic!("{file} has no line"));
        assert!(at > 0 && lines[at - 1].trim_start().starts_with("// HC-"), "{file}'s entry is preceded by a comment naming the row that owns it (`// HC-21`)");
    }
}

#[test]
fn the_registry_names_the_furniture_of_chrome_as_host_widgets() {
    let (widgets, chrome_fns) = scan::registry_names();
    assert!(widgets.iter().any(|name| name == "label"), "the registry carries gooey's catalogue");
    for name in ["section", "wrapping_row", "fill_text", "rigid_row", "gapped_row", "spaced_row", "end_row"] {
        assert!(chrome_fns.iter().any(|f| f == name), "`chrome::{name}` returns the entity commands of a spawn and has its host widget `chrome_{name}`");
    }
}
