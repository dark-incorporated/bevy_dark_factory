//! **The Files workspace's words files say what its public constants say** (HC-33, #800).
//!
//! The field line's name and hint, the menu's items and the panel's width are read by code with no world and by tests of the modules, so they stay constants beside the
//! words and views the editor draws. One edit to either side alone would draw two things, so this holds them equal.

use crate::fixtures;

use bevy_dark_factory::files;
use bevy_dark_factory::files_menu;
use bevy_dark_factory::words::Words;

/// A word of the words the editor started with.
fn word(name: &str) -> String {
    Words::compiled().get(name).unwrap_or_else(|| panic!("no word `{name}`")).to_owned()
}

#[test]
fn the_field_lines_name_and_hint_are_its_constants() {
    let _ = fixtures::DEFAULT_KIT;
    assert_eq!(word("files_page.field_line_label"), files::FIELD_LINE_LABEL);
    assert_eq!(word("files_page.field_line_hint"), files::FIELD_LINE_HINT);
}

#[test]
fn the_menus_items_are_its_words_in_order() {
    let _ = fixtures::DEFAULT_KIT;
    let words: Vec<String> = ["new_file", "new_folder", "rename", "duplicate", "delete"].iter().map(|key| word(&format!("files_menu.{key}"))).collect();
    assert_eq!(words, files_menu::ITEMS, "the menu's rows say what the table says, Delete last");
}

#[test]
fn the_panels_width_is_the_views() {
    let _ = fixtures::DEFAULT_KIT;
    let view = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views/files_panel.yaml")).expect("the panel's view");
    assert!(view.contains(&format!("width_px: {:.1}", files::TREE_PANEL_W)), "the panel's view is TREE_PANEL_W wide: {view}");
}

#[test]
fn the_diagnose_idle_is_the_sheets_and_the_constant_is_its_shipped_number() {
    let _ = fixtures::DEFAULT_KIT;
    let sheet = f64::from(bevy_dark_factory::style::timing(files::DIAGNOSE_IDLE));
    assert!((sheet - files::DIAGNOSE_IDLE_S).abs() < 1e-6, "the shipped sheet says {sheet} s and the constant {} s", files::DIAGNOSE_IDLE_S);
}
