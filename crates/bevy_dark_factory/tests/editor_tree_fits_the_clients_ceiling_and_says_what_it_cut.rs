//! **`editor/tree` fits the client's ceiling and says what it cut** (HC-10, #777; `docs/design/hot-chrome.md` C7).
//!
//! A client saves a tool result longer than 50,000 characters to a file, so an answer that long is one an agent cannot read in
//! place. The tree is bounded by `max_chars` (cap 45,000), `max_nodes` and `depth`, the whole serialised answer stays inside
//! `max_chars`, and every cut is named: a node cut by depth leaves a line with its parent ref, the count and its first children,
//! the last line says `shown N of M`, and the cursor of a truncated answer pages through the rest without a gap or a repeat.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::editor_tree_support::{Probe, call, editor, editor_rows};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// How many rows the probe view is made to repeat: far more than a 45,000-character answer holds in full records.
const ROWS: usize = 500;
/// The most characters a client keeps in place, and the cap the tree refuses above.
const CAP: usize = 45_000;
/// The characters at which a client saves a result to a file instead.
const CLIENT_CEILING: usize = 50_000;
/// The most pages a walk of the whole tree may take before the test calls the cursor stuck.
const PAGES_AT_MOST: usize = 60;

/// A column that repeats a label for each row its source answers, as the RELOAD panel does.
const ROWS_VIEW: &str = "version: 1
root:
  widget: column
  id: rows
  for: reload_probe_rows.rows
  key: item.n
  children:
    - widget: label
      id: row
      text: !Bind item.text
";

fn tree(app: &mut App, params: Value) -> Result<Value, String> {
    call(app, "editor/tree", params)
}

/// An editor whose probe view has drawn all `ROWS` rows.
fn a_view_of_many_rows(tag: &str) -> Probe {
    let mut probe = editor_rows(tag, Some(ROWS_VIEW), ROWS);
    let drawn = pump_until(&mut probe.app, SHOWN_WITHIN, |app| {
        tree(app, json!({"view": "reload_probe", "include": "all", "depth": 0})).is_ok_and(|a| a["total"].as_u64() == Some(ROWS as u64 + 1))
    });
    assert!(drawn.is_some(), "the probe view never drew {ROWS} rows");
    probe
}

fn refs(answer: &Value) -> Vec<String> {
    answer["nodes"].as_array().expect("a detailed answer lists its nodes").iter().filter_map(|n| n["ref"].as_str().map(str::to_owned)).collect()
}

#[test]
fn an_answer_never_exceeds_max_chars_and_a_cursor_pages_through_the_rest() {
    let mut probe = a_view_of_many_rows("tree_ceiling_pages");
    let ask = |after: Option<&Value>| {
        json!({"view": "reload_probe", "include": "all", "depth": 64, "format": "detailed", "max_chars": CAP, "max_nodes": 1000, "after": after})
    };
    let mut seen: Vec<String> = Vec::new();
    let mut after: Option<Value> = None;
    let mut pages = 0;
    loop {
        pages += 1;
        assert!(pages <= PAGES_AT_MOST, "the cursor never reached the end after {PAGES_AT_MOST} pages");
        let page = tree(&mut probe.app, ask(after.as_ref())).unwrap_or_else(|e| panic!("{e}"));
        let size = serde_json::to_string(&page).expect("an answer serialises").len();
        assert!(size <= CAP, "a page of {size} characters is over max_chars {CAP}");
        assert!(size < CLIENT_CEILING, "a page of {size} characters is one the client saves to a file");
        seen.extend(refs(&page));
        assert_eq!(page["total"], ROWS + 1, "{}", page["summary"]);
        if page["truncated"] == true {
            assert!(page["next"].is_string(), "a truncated page gives its cursor: {}", page["summary"]);
            assert!(page["summary"].as_str().is_some_and(|s| s.contains("continue with after=")), "and says so: {}", page["summary"]);
            after = Some(page["next"].clone());
        } else {
            assert!(page["next"].is_null(), "the last page has no cursor");
            break;
        }
    }
    assert!(pages >= 2, "{ROWS} detailed rows are not one page of {CAP} characters");
    let expected: Vec<String> = std::iter::once("reload_probe/rows".to_owned()).chain((0..ROWS).map(|n| format!("reload_probe/row[{n}]"))).collect();
    assert_eq!(seen, expected, "the pages are the whole tree in order, with no gap and no repeat");
}

#[test]
fn a_concise_answer_says_what_a_cut_left_out() {
    let mut probe = a_view_of_many_rows("tree_ceiling_concise");
    let cut = tree(&mut probe.app, json!({"view": "reload_probe", "include": "all", "depth": 0})).unwrap_or_else(|e| panic!("{e}"));
    let lines: Vec<&str> = cut["text"].as_str().expect("a concise answer is text").lines().collect();
    assert_eq!(lines.len(), 3, "the node, the line for what depth cut, and the footer: {lines:?}");
    assert!(
        lines[1].contains(&format!("reload_probe/rows: {ROWS} children cut by depth"))
            && lines[1].ends_with("reload_probe/row[0], reload_probe/row[1], reload_probe/row[2], …"),
        "a cut subtree names its parent ref, the count and its first three children: {}",
        lines[1]
    );
    assert_eq!(lines[2], format!("shown 1 of {} nodes", ROWS + 1), "and the footer counts what the cut hid too");

    let small = tree(&mut probe.app, json!({"view": "reload_probe", "include": "all", "depth": 64, "max_chars": 1_000})).unwrap_or_else(|e| panic!("{e}"));
    let size = serde_json::to_string(&small).expect("an answer serialises").len();
    assert!(size <= 1_000, "a concise answer of {size} characters is over max_chars 1000");
    assert_eq!(small["truncated"], true, "{small}");
    let footer = small["text"].as_str().and_then(|t| t.lines().last()).expect("a footer");
    assert!(footer.starts_with("shown ") && footer.contains(&format!(" of {} nodes", ROWS + 1)) && footer.contains("after="), "{footer}");
}

/// **A hand-built subtree with no view in it is one line, and the way to the view below a hand-built node stays on screen** (owner-approved contract change,
/// 2026-12-05, HC-19/HC-20). The question is about the shape of the answer, not about the whole interface: every panel that moves to a view puts nodes ahead
/// of the probe in the whole tree's order, so a request for the whole tree cuts the probe at `max_nodes`'s own upper limit and the test would be about what the
/// other panels weigh. The test therefore builds its own small scope, a hand-built node holding a hand-built subtree and the probe view's mount, and asks for
/// that node by its ref.
#[test]
fn a_hand_built_subtree_with_no_view_in_it_is_one_line() {
    /// How many nodes the hand-built subtree holds below its top: far more than the one line that says them.
    const HAND_BUILT_BELOW: usize = 12;
    let mut probe = editor("tree_ceiling_hand_built", Some(ROWS_VIEW));
    let holder = {
        let world = probe.app.world_mut();
        let holder = world.spawn(Node::default()).id();
        let hand_built = world.spawn((Node::default(), ChildOf(holder))).id();
        for _ in 0..HAND_BUILT_BELOW {
            world.spawn((Node::default(), ChildOf(hand_built)));
        }
        world.spawn((bevy_gooey::ViewRoot { view: "reload_probe".to_owned() }, Node::default(), ChildOf(holder)));
        holder
    };
    for _ in 0..4 {
        probe.app.update();
    }
    let scoped = tree(&mut probe.app, json!({"ref": format!("hand:{holder}"), "include": "all", "depth": 64, "max_nodes": 1000})).unwrap_or_else(|e| panic!("{e}"));
    let text = scoped["text"].as_str().expect("a concise answer is text");
    assert!(
        text.lines().any(|l| l.contains("hand-built") && l.contains(&format!("+{HAND_BUILT_BELOW} nodes"))),
        "a hand-built subtree is a line with its node count:\n{text}"
    );
    assert!(
        text.lines().any(|l| l.trim_start().starts_with("reload_probe/rows")),
        "a hand-built node with a view below it is listed, so the way to the view stays on screen:\n{text}"
    );
    let size = serde_json::to_string(&scoped).expect("an answer serialises").len();
    assert!(size <= 20_000, "the default budget holds the scope's answer: {size}");
}

#[test]
fn a_limit_over_the_cap_is_refused_naming_it() {
    let mut probe = editor("tree_ceiling_caps", None);
    let chars = tree(&mut probe.app, json!({"max_chars": CAP + 1})).expect_err("over the cap");
    assert!(chars.contains("45000") && chars.contains("50,000"), "the refusal names the cap and why: {chars}");
    let nodes = tree(&mut probe.app, json!({"max_nodes": 1001})).expect_err("over the cap");
    assert!(nodes.contains("1000"), "{nodes}");
    let deep = tree(&mut probe.app, json!({"depth": 65})).expect_err("over the cap");
    assert!(deep.contains("64"), "{deep}");
}
