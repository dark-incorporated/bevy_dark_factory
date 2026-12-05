//! **`editor/state` lists each chrome file's verdict** (HC-11, #778; `docs/design/hot-chrome.md` C7).
//!
//! The files the readers decided, each with the revision, the outcome, and for a refusal the reason and the line; the source and
//! digest; whether the binary on disk is newer; and, with `list`, the registry's names with the argument names a widget takes and the
//! placeholders a word has.
#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use serde_json::json;

use crate::editor_tree_support::call;
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::patch_support::{WORDS_FILE, dev_editor, entry, on_disk, read};

const BASE_SHEET: &str = "src/style/editor.yaml";

#[test]
fn editor_state_lists_each_chrome_files_verdict() {
    let mut probe = dev_editor("editor_state_lists_verdicts");
    let state = call(&mut probe.app, "editor/state", json!({})).expect("a state");
    assert_eq!(state["source"], "checkout", "{state}");
    assert!(state["digest"].as_str().is_some_and(|d| d.len() == 64), "a SHA-256 digest: {state}");
    assert!(state["relaunch"]["binary_newer"].is_boolean(), "{state}");
    let files = state["files"].as_array().expect("files");
    for path in [BASE_SHEET, WORDS_FILE, "src/views/reload.yaml", "src/defaults/settings.yaml"] {
        let entry = files.iter().find(|e| e["path"] == path).unwrap_or_else(|| panic!("no verdict for {path}: {state}"));
        assert!(entry["revision"].as_u64().is_some_and(|r| r > 0) && entry["at_ms"].as_u64().is_some(), "{entry}");
        assert!(matches!(entry["outcome"].as_str(), Some("applied" | "unchanged")), "{path} reads clean: {entry}");
    }

    // A words file that does not read is refused by its line, and the state says so.
    let broken = format!("version: 1\nwords: [\n{}", read(&probe, WORDS_FILE));
    std::fs::write(on_disk(&probe, WORDS_FILE), broken).expect("a broken words file");
    let refused = pump_until(&mut probe.app, SHOWN_WITHIN, |app| {
        call(app, "editor/state", json!({})).is_ok_and(|s| s["files"].as_array().is_some_and(|f| f.iter().any(|e| e["path"] == WORDS_FILE && e["outcome"] == "refused")))
    });
    assert!(refused.is_some(), "the state never showed the broken words file refused");
    let entry = entry(&mut probe, WORDS_FILE).expect("an entry");
    assert!(entry["reason"].as_str().is_some_and(|r| !r.is_empty()) && entry["line"].as_u64().is_some(), "a refusal has its reason and line: {entry}");

    // The registry's names, with their argument names.
    let widgets = call(&mut probe.app, "editor/state", json!({"list": "widgets"})).expect("widgets");
    let column = widgets["names"].as_array().expect("names").iter().find(|n| n["name"] == "column").expect("column is registered");
    assert!(column["arguments"].as_array().is_some_and(|a| a.iter().any(|a| a == "gap")), "a widget's arguments: {column}");
    let words = call(&mut probe.app, "editor/state", json!({"list": "words", "area": "reload"})).expect("words");
    assert!(words["names"].as_array().is_some_and(|n| n.iter().any(|n| n["name"] == "reload.title")), "{words}");
    let sources = call(&mut probe.app, "editor/state", json!({"list": "sources", "area": "reload"})).expect("sources");
    assert!(sources["names"].as_array().is_some_and(|n| n.iter().any(|n| n["name"] == "reload_rows")), "{sources}");
    assert!(call(&mut probe.app, "editor/state", json!({"list": "nonsense"})).is_err(), "an unknown list is refused");
}
