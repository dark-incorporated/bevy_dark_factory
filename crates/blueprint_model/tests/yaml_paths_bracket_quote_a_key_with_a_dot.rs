//! **A key that holds a `.` has a path of its own** (HC-11, #778; `docs/design/hot-chrome.md` C7).
//!
//! The editor's style sheet keys its rules by selector (`.chrome-chip`), and its words files key a word by a dotted name
//! (`commands.view.inspect_style`). A path joined with `.` cannot say which `.` is a key's: `rules..chrome-chip.fill` reads as an empty
//! key under `rules`. The walk therefore spells such a key in brackets, `rules['.chrome-chip'].fill`, and the surgery edits by the same
//! spelling: one reading for the walk, the edit and the tool that sends the edit.

use blueprint_model::yaml::{self, Segment};
use blueprint_model::yaml_surgery::{self, Value};

const SHEET: &str = "\
version: 1
rules:
  # a person's note on the first rule
  '.chrome-chip': {fill: 1, gap: 2}
  \".chrome-bar\":
    gap: 3
    padding: 4
  plain: {gap: 5}
";

#[test]
fn the_walk_spells_a_dotted_key_in_brackets() {
    let lines = yaml::lines(SHEET);
    assert_eq!(lines.get("rules['.chrome-chip']"), Some(&4), "the rule's own line; paths: {:?}", lines.keys().collect::<Vec<_>>());
    assert_eq!(lines.get("rules['.chrome-chip'].fill"), Some(&4));
    assert_eq!(lines.get("rules['.chrome-bar'].gap"), Some(&6));
    assert_eq!(lines.get("rules.plain.gap"), Some(&8), "a key with no dot keeps the bare spelling");
    assert_eq!(yaml::key_path("rules", ".chrome-chip"), "rules['.chrome-chip']");
    assert_eq!(yaml::key_path("rules", "it's"), "rules['it\\'s']", "a quote in a key is escaped");
}

#[test]
fn a_path_is_read_back_into_its_steps() {
    let steps = |path: &str| yaml::segments(path).map(|s| s.into_iter().map(|(_, step)| step).collect::<Vec<_>>());
    assert_eq!(
        steps("root.children[2].class"),
        Some(vec![
            Segment::Key("root".into()),
            Segment::Key("children".into()),
            Segment::Index(2),
            Segment::Key("class".into())
        ])
    );
    assert_eq!(steps("rules['.chrome-chip'].fill"), Some(vec![Segment::Key("rules".into()), Segment::Key(".chrome-chip".into()), Segment::Key("fill".into())]));
    assert_eq!(steps("rules['it\\'s']"), Some(vec![Segment::Key("rules".into()), Segment::Key("it's".into())]));
    assert_eq!(steps(""), Some(vec![]), "the root has no steps");
    assert_eq!(steps("rules['.a'"), None, "an unclosed bracket is not a path");
    assert_eq!(steps("rules..a"), None, "an empty key is not a step");
    assert_eq!(yaml::parent_path("rules['.chrome-chip'].fill"), Some("rules['.chrome-chip']"));
    assert_eq!(yaml::parent_path("rules"), Some(""));
}

#[test]
fn a_value_under_a_dotted_key_is_set_and_nothing_else_moves() {
    let edited = yaml_surgery::set(SHEET, "rules['.chrome-chip'].fill", Value::Int(9), None).expect("a dotted key is addressed in brackets");
    assert_eq!(edited, SHEET.replacen("fill: 1", "fill: 9", 1), "one value changed and every other byte stayed");
    let nested = yaml_surgery::set(SHEET, "rules['.chrome-bar'].padding", Value::Int(8), None).expect("a block mapping under a dotted key");
    assert_eq!(nested, SHEET.replacen("padding: 4", "padding: 8", 1));
}

#[test]
fn an_entry_is_added_to_and_removed_from_a_dotted_key() {
    let added = yaml_surgery::add_entry(SHEET, "rules['.chrome-bar']", "margin: 6").expect("an entry under a dotted key");
    assert!(added.contains("    padding: 4\n    margin: 6\n"), "the new entry lands after the last one:\n{added}");
    let removed = yaml_surgery::remove_entry(SHEET, "rules", ".chrome-bar").expect("a dotted key is removed by its name");
    assert_eq!(removed, SHEET.replacen("  \".chrome-bar\":\n    gap: 3\n    padding: 4\n", "", 1));
    let set = yaml_surgery::set_entry(SHEET, "rules", "'.chrome-new': {gap: 1}").expect("a dotted key is added by set_entry");
    assert!(set.contains("'.chrome-new': {gap: 1}"), "{set}");
}

#[test]
fn a_dotted_path_that_is_not_there_is_refused_with_its_nearest_neighbours() {
    let refused = yaml_surgery::set(SHEET, "rules['.chrome-chp'].fill", Value::Int(9), None).expect_err("a misspelt selector is refused");
    let said = refused.line();
    assert!(said.contains("rules['.chrome-chp'].fill"), "{said}");
    assert!(said.contains("rules['.chrome-chip']"), "the nearest path is named: {said}");
}
