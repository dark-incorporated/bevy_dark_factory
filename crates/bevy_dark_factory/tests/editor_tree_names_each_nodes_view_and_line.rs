//! **`editor/tree` names each node's view, path, line and word** (HC-10, #777; `docs/design/hot-chrome.md` C7).
//!
//! An agent that reads the editor's interface as a tree is told, for every node a view spawned, which view file and which line wrote
//! it, and which word it draws. The lines are checked against the view files' own text, read here: the RELOAD panel's view (shipped)
//! and a small view of this test's own that draws a word. A truncated answer says what it cut and gives the cursor that continues it.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::editor_tree_support::{PROBE_FILE, Probe, call, editor, line_holding};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const RELOAD_FILE: &str = "src/views/reload.yaml";

/// A view that draws the RELOAD panel's own word, under a classed column.
const PROBE: &str = "version: 1
root:
  widget: column
  id: probe_root
  class: chrome-panel
  children:
    - id: probe_title
      widget: label
      text: !Word reload.title
";

fn shipped(file: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn tree(app: &mut App, params: Value) -> Result<Value, String> {
    call(app, "editor/tree", params)
}

fn nodes(answer: &Value) -> &Vec<Value> {
    answer["nodes"].as_array().unwrap_or_else(|| panic!("a detailed answer lists its nodes: {answer}"))
}

#[test]
fn the_reload_view_names_its_path_its_line_and_its_binding() {
    let mut probe: Probe = editor("tree_names_reload", None);
    let lines = pump_until(&mut probe.app, SHOWN_WITHIN, |app| {
        tree(app, json!({"view": "reload", "format": "detailed", "include": "all"})).is_ok_and(|a| a["nodes"].as_array().is_some_and(|n| n.len() >= 2))
    });
    assert!(lines.is_some(), "the reload panel never drew a line from its view");
    let answer = tree(&mut probe.app, json!({"view": "reload", "format": "detailed", "include": "all"})).unwrap_or_else(|e| panic!("{e}"));
    let listed = nodes(&answer);
    let text = shipped(RELOAD_FILE);

    let list = &listed[0];
    assert_eq!(list["ref"], "reload/list", "{list}");
    assert_eq!(list["view"], "reload", "{list}");
    assert_eq!(list["path"], "root", "{list}");
    assert_eq!(list["id"], "list", "{list}");
    assert_eq!(list["widget"], "column", "{list}");
    assert_eq!(list["file"], RELOAD_FILE, "{list}");
    assert_eq!(list["line"], line_holding(&text, "widget: column"), "the list stands on the line its widget is written on: {list}");
    assert_eq!(list["marks"], json!(["reload_list"]), "{list}");
    assert!(list.get("hand_built").is_none(), "a node a view spawned is not hand-built: {list}");

    let line = &listed[1];
    assert!(line["ref"].as_str().is_some_and(|r| r.starts_with("reload/line[")), "a line a `for` repeats is named by its key: {line}");
    assert_eq!(line["path"], "root.children[0]", "{line}");
    assert_eq!(line["widget"], "label", "{line}");
    assert_eq!(line["line"], line_holding(&text, "- widget: label"), "{line}");
    assert_eq!(line["text"]["kind"], "bind", "{line}");
    assert_eq!(line["text"]["key"], "item.text", "the source the text is bound to is its key: {line}");
}

#[test]
fn a_node_that_draws_a_word_names_the_word_and_a_view_node_is_not_hand_built() {
    let mut probe = editor("tree_names_word", Some(PROBE));
    let answer = tree(&mut probe.app, json!({"view": "reload_probe", "format": "detailed", "include": "all", "find": {"word": "reload.title"}}))
        .unwrap_or_else(|e| panic!("{e}"));
    let found = nodes(&answer);
    assert_eq!(found.len(), 1, "one node draws the word: {answer}");
    let label = &found[0];
    assert_eq!(label["ref"], "reload_probe/probe_title", "{label}");
    assert_eq!(label["text"]["kind"], "word", "{label}");
    assert_eq!(label["text"]["key"], "reload.title", "the word's key is its full name: {label}");
    assert_eq!(label["text"]["value"], "RELOAD", "what is drawn now: {label}");
    assert_eq!(label["file"], PROBE_FILE, "{label}");
    assert_eq!(label["line"], line_holding(PROBE, "id: probe_title"), "{label}");
    let from_root: Vec<&str> = label["from_root"].as_array().expect("a match has its path from the root").iter().filter_map(Value::as_str).collect();
    assert!(from_root.len() >= 3, "the mount, the column and the label: {from_root:?}");
    assert_eq!(from_root[from_root.len() - 2..], ["reload_probe/probe_root", "reload_probe/probe_title"], "the path from the root ends at the match");
    assert!(from_root[0].starts_with("hand:"), "the mount the view hangs from is hand-built: {from_root:?}");

    let mount = tree(&mut probe.app, json!({"ref": from_root[0], "format": "detailed", "include": "all", "depth": 0})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(nodes(&mount)[0]["hand_built"], true, "a node no view spawned says so: {mount}");
    assert_eq!(nodes(&mount)[0]["mounts"], "reload_probe", "{mount}");
}

#[test]
fn a_concise_answer_is_one_line_a_node_and_ends_by_saying_how_many_it_shows() {
    let mut probe = editor("tree_concise_lines", Some(PROBE));
    let answer = tree(&mut probe.app, json!({"view": "reload_probe", "include": "all"})).unwrap_or_else(|e| panic!("{e}"));
    let text = answer["text"].as_str().unwrap_or_else(|| panic!("a concise answer is text: {answer}"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "two nodes and the footer: {text}");
    let column = line_holding(PROBE, "widget: column");
    assert!(lines[0].starts_with("reload_probe/probe_root  column .chrome-panel  ["), "ref, widget, classes, rect: {}", lines[0]);
    assert!(lines[0].ends_with(&format!("  {PROBE_FILE}:{column}")), "and the file and line: {}", lines[0]);
    assert!(lines[1].starts_with("  reload_probe/probe_title  label  \"RELOAD\"  ["), "a child is indented, with its text: {}", lines[1]);
    assert_eq!(lines[2], "shown 2 of 2 nodes", "the last line says what it shows");
    assert_eq!(answer["truncated"], false);
    assert!(answer["next"].is_null());
}

#[test]
fn a_truncated_answer_gives_the_cursor_that_continues_it() {
    let mut probe = editor("tree_cursor", Some(PROBE));
    let first = tree(&mut probe.app, json!({"view": "reload_probe", "format": "detailed", "include": "all", "max_nodes": 1})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(nodes(&first).len(), 1, "{first}");
    assert_eq!(first["truncated"], true, "the answer says it cut: {first}");
    assert_eq!(first["next"], "reload_probe/probe_root", "the cursor is the last node shown: {first}");
    assert_eq!(first["total"], 2, "{first}");
    assert!(first["summary"].as_str().is_some_and(|s| s.starts_with("shown 1 of 2 nodes") && s.contains("after=reload_probe/probe_root")), "{first}");

    let rest = tree(&mut probe.app, json!({"view": "reload_probe", "format": "detailed", "include": "all", "max_nodes": 1, "after": first["next"]}))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(nodes(&rest)[0]["ref"], "reload_probe/probe_title", "the cursor continues after the node it names: {rest}");
    assert_eq!(rest["truncated"], false, "{rest}");
    assert!(rest["next"].is_null(), "{rest}");
}

#[test]
fn a_ref_that_names_nothing_says_to_read_the_tree_again() {
    let mut probe = editor("tree_stale_ref", Some(PROBE));
    let refused = tree(&mut probe.app, json!({"ref": "reload_probe/not_a_node"})).expect_err("no node has that id");
    assert!(refused.contains("call editor_tree again"), "a stale ref is answered with what to do: {refused}");
    let two = tree(&mut probe.app, json!({"view": "reload_probe", "ref": "reload_probe/probe_root"})).expect_err("two scopes");
    assert!(two.contains("at most one"), "{two}");
}
