//! **`editor/inspect` names the view, the line, the rule and the word** (HC-10, #777; `docs/design/hot-chrome.md` C7).
//!
//! Asked about a point of the picture, or about a node's ref, the inspector answers every source of what is drawn there: the style
//! rules that apply (with the line each was written on), and, for a node a view spawned, which view file and line drew it, the word it
//! draws and the line of the words file that writes it, the route an edit takes, and the places an edit could go. Every line is
//! checked against the files' own text, read here.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use serde_json::{Value, json};

use crate::editor_tree_support::{PROBE_FILE, Probe, call, editor, line_holding};

const WORDS_FILE: &str = "src/words/reload.yaml";
const SHEET_FILE: &str = "src/style/editor.yaml";

/// A classed column holding a label that draws the RELOAD panel's word.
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

fn read_in_checkout(probe: &Probe, file: &str) -> String {
    std::fs::read_to_string(probe.checkout.join(CRATE_DIR).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The label's centre, in surface pixels, as the tree reports its rect.
fn centre_of_the_label(probe: &mut Probe) -> Vec2 {
    let answer = call(&mut probe.app, "editor/tree", json!({"ref": "reload_probe/probe_title", "format": "detailed", "include": "all", "depth": 0}))
        .unwrap_or_else(|e| panic!("{e}"));
    let rect: Vec<f32> = answer["nodes"][0]["rect"].as_array().expect("a rect").iter().filter_map(|v| v.as_f64().map(|n| n as f32)).collect();
    assert!(rect[2] > 0.0 && rect[3] > 0.0, "the label has a size once laid out: {rect:?}");
    Vec2::new(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
}

fn candidate<'a>(answer: &'a Value, kind: &str) -> &'a Value {
    answer["candidates"].as_array().and_then(|all| all.iter().find(|c| c["kind"] == kind)).unwrap_or_else(|| panic!("no `{kind}` candidate in {answer}"))
}

#[test]
fn a_point_on_a_label_names_its_view_line_word_rule_and_route() {
    let mut probe = editor("inspect_names_sources", Some(PROBE));
    let at = centre_of_the_label(&mut probe);
    let answer = call(&mut probe.app, "editor/inspect", json!({"x": at.x, "y": at.y, "art": false})).unwrap_or_else(|e| panic!("{e}"));
    let line = line_holding(PROBE, "id: probe_title");

    assert_eq!(answer["ref"], "reload_probe/probe_title", "what drew the pixel: {answer}");
    assert_eq!(answer["hand_built"], false, "{answer}");
    assert_eq!(answer["view"], "reload_probe", "{answer}");
    assert_eq!(answer["path"], "root.children[0]", "{answer}");
    assert_eq!(answer["id"], "probe_title", "{answer}");
    assert_eq!(answer["widget"], "label", "{answer}");
    assert_eq!(answer["file"], PROBE_FILE, "{answer}");
    assert_eq!(answer["line"], line, "{answer}");
    let words = read_in_checkout(&probe, WORDS_FILE);
    assert_eq!(answer["word"], json!({"key": "reload.title", "file": WORDS_FILE, "line": line_holding(&words, "title:")}), "the word and its line: {answer}");
    assert_eq!(answer["route"], format!("{PROBE_FILE}:{line}, about 1 s in development mode"), "{answer}");

    // The style is the topmost classed node's: the column the label sits in.
    assert!(answer["classes"].as_array().is_some_and(|c| c.iter().any(|c| c == "chrome-panel")), "the classed node under the label is its column: {answer}");
    let sheet = read_in_checkout(&probe, SHEET_FILE);
    let rule = answer["rules"].as_array().and_then(|r| r.iter().find(|r| r["selector"] == ".chrome-panel")).unwrap_or_else(|| panic!("the panel's rule: {answer}"));
    assert_eq!(rule["line"], line_holding(&sheet, "\".chrome-panel\":"), "the line the rule was written on: {rule}");

    let node = candidate(&answer, "view_node");
    assert_eq!((node["file"].as_str(), node["line"].as_u64()), (Some(PROBE_FILE), Some(line as u64)), "{node}");
    assert_eq!(node["edit"]["at"], "root.children[0]", "the edit's place in the file: {node}");
    assert_eq!(node["edit"]["value_now"]["widget"], "label", "and what stands there now: {node}");
    let word = candidate(&answer, "word");
    assert_eq!((word["file"].as_str(), word["line"].as_u64()), (Some(WORDS_FILE), Some(line_holding(&words, "title:") as u64)), "{word}");
    assert_eq!(word["edit"]["at"], "words.title", "{word}");
    assert_eq!(word["edit"]["value_now"], "RELOAD", "{word}");
    assert!(word["shared_by"].as_u64().is_some_and(|n| n >= 1), "the nodes that draw the same word: {word}");
    let styled = candidate(&answer, "rule");
    assert_eq!(styled["file"], SHEET_FILE, "{styled}");
    assert_eq!(styled["edit"]["at"], "rules['.chrome-panel']", "a selector with a dot is bracket-quoted: {styled}");
    assert!(styled["shared_by"].as_u64().is_some_and(|n| n >= 1), "{styled}");
}

#[test]
fn a_ref_with_no_class_answers_with_its_nearest_classed_ancestor() {
    let mut probe = editor("inspect_unclassed_ref", Some(PROBE));
    let answer = call(&mut probe.app, "editor/inspect", json!({"ref": "reload_probe/probe_title", "art": false})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(answer["unclassed"], true, "{answer}");
    assert_eq!(answer["rules"], json!([]), "an unclassed node has no rules of its own: {answer}");
    assert_eq!(answer["nearest_classed_ancestor"]["ref"], "reload_probe/probe_root", "{answer}");
    assert!(answer["nearest_classed_ancestor"]["rules"].as_array().is_some_and(|r| !r.is_empty()), "with the rules that style it: {answer}");
    assert_eq!(answer["line"], line_holding(PROBE, "id: probe_title"), "the view's line is still named: {answer}");
}

#[test]
fn a_hand_built_node_routes_an_edit_through_rust() {
    let mut probe = editor("inspect_hand_built", Some(PROBE));
    // The mount a view hangs from is a node no view spawned: ask for it by its own ref.
    let from_root = call(
        &mut probe.app,
        "editor/tree",
        json!({"view": "reload_probe", "find": {"widget": "column"}, "format": "detailed", "include": "all"}),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mount = from_root["nodes"][0]["from_root"][0].as_str().unwrap_or_else(|| panic!("a match has its path from the root: {from_root}")).to_owned();
    let answer = call(&mut probe.app, "editor/inspect", json!({"ref": mount, "art": false})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(answer["hand_built"], true, "{answer}");
    assert_eq!(answer["route"], "Rust: build and relaunch", "{answer}");
    assert!(answer.get("view").is_none(), "no view spawned it: {answer}");
    assert_eq!(candidate(&answer, "hand_built")["file"], Value::Null, "{answer}");
}

#[test]
fn a_point_with_no_node_is_refused_saying_so() {
    let mut probe = editor("inspect_no_node", Some(PROBE));
    let refused = call(&mut probe.app, "editor/inspect", json!({"x": -50.0, "y": -50.0})).expect_err("nothing is there");
    assert!(refused.contains("no node with a style class"), "the refusal says why: {refused}");
    let both = call(&mut probe.app, "editor/inspect", json!({"ref": "reload_probe/probe_root", "x": 1.0, "y": 1.0})).expect_err("a ref and a point");
    assert!(both.contains("not both"), "{both}");
}
