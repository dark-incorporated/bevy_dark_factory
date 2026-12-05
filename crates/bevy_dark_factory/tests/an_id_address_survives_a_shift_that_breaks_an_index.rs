//! **An id address survives a shift that breaks an index** (HC-10, #777; `docs/design/hot-chrome.md` C7).
//!
//! A node of a view is named by its `id` (`reload_probe/probe_title`), not by where it stands in the file. An edit that adds a node
//! in front of it moves its path (`root.children[0]` to `root.children[1]`) and its line, and the ref still names it. A node with no
//! `id` can only be named by its path, and that name is refused after the shift with the instruction to read the tree again, rather
//! than silently naming whatever stands there now.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::editor_tree_support::{PROBE_FILE, call, editor, line_holding};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// The view as the test first saves it: a titled label, then a label with no id.
const BEFORE: &str = "version: 1
root:
  widget: column
  id: probe_root
  children:
    - id: probe_title
      widget: label
      text: !Word reload.title
    - widget: label
      text: !Word reload.title
";

/// The same view with a node added in front of the others, which moves every path after it.
const AFTER: &str = "version: 1
root:
  widget: column
  id: probe_root
  children:
    - widget: label
      text: !Word reload.title
    - id: probe_title
      widget: label
      text: !Word reload.title
    - widget: label
      text: !Word reload.title
";

const TITLE: &str = "reload_probe/probe_title";
/// The second label's name before the shift: its path, since it has no id.
const BY_INDEX: &str = "reload_probe@root.children[1]";

fn node(app: &mut App, reference: &str) -> Result<Value, String> {
    let answer = call(app, "editor/tree", json!({"ref": reference, "format": "detailed", "include": "all", "depth": 0}))?;
    Ok(answer["nodes"][0].clone())
}

#[test]
fn an_id_names_the_same_node_after_an_edit_moves_it() {
    let mut probe = editor("id_survives_shift", Some(BEFORE));
    let before = node(&mut probe.app, TITLE).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(before["path"], "root.children[0]", "{before}");
    assert_eq!(before["line"], line_holding(BEFORE, "id: probe_title"), "{before}");
    let by_index = node(&mut probe.app, BY_INDEX).unwrap_or_else(|e| panic!("the index address names the unnamed label before the edit: {e}"));
    assert_eq!(by_index["path"], "root.children[1]", "{by_index}");

    std::fs::write(probe.probe_path(), AFTER).expect("the edited view");
    let moved = pump_until(&mut probe.app, SHOWN_WITHIN, |app| node(app, TITLE).is_ok_and(|n| n["path"] == "root.children[1]"));
    assert!(moved.is_some(), "the saved view never moved the titled label to its new place");

    let after = node(&mut probe.app, TITLE).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(after["ref"], TITLE, "the same name, a different place: {after}");
    assert_eq!(after["path"], "root.children[1]", "{after}");
    assert_eq!(after["line"], line_holding(AFTER, "id: probe_title"), "its line moved with it: {after}");
    assert_eq!(after["file"], PROBE_FILE, "{after}");
    assert_eq!(after["text"]["key"], "reload.title", "and it is the labelled node it was: {after}");

    let stale = node(&mut probe.app, BY_INDEX).expect_err("the index now stands on the titled label, which has a name of its own");
    assert!(stale.contains("call editor_tree again"), "an index that no longer names its node is refused with what to do: {stale}");
}

#[test]
fn a_node_with_no_id_is_named_by_its_path_and_the_path_is_checked() {
    let mut probe = editor("id_less_node", Some(BEFORE));
    let unnamed = node(&mut probe.app, BY_INDEX).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(unnamed["ref"], BY_INDEX, "a node with no id is named by its view and path: {unnamed}");
    assert!(unnamed.get("id").is_none(), "{unnamed}");
    let past = node(&mut probe.app, "reload_probe@root.children[7]").expect_err("no node stands there");
    assert!(past.contains("names no node now"), "{past}");
}
