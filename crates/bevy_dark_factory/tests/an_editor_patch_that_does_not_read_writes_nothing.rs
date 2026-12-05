//! **An `editor/patch` that does not read writes nothing** (HC-11, #778; `docs/design/hot-chrome.md` C7).
//!
//! `root.widget` of the RELOAD view set to `colum`: the view's own reader refuses the text before any write, the refusal names the
//! kind, the path and the line, the nearest valid widget names, and what to call next, and the file's SHA-256 is the same before and
//! after.
#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy_dark_factory::chrome_files::sha256_hex;
use serde_json::json;

use crate::patch_support::{VIEW_FILE, dev_editor, patch, read};

#[test]
fn an_editor_patch_that_does_not_read_writes_nothing() {
    let mut probe = dev_editor("an_editor_patch_that_does_not_read");
    let before = read(&probe, VIEW_FILE);
    let sha = sha256_hex(before.as_bytes());

    let answer = patch(&mut probe, json!({"file": VIEW_FILE, "edits": [{"op": "set", "at": "root.widget", "value": "colum"}]})).expect("an answer, not a transport error");
    assert_eq!(answer["verdict"], "refused", "{answer}");
    assert_eq!(answer["written"], false, "{answer}");
    assert_eq!(answer["kind"], "unknown_widget", "{answer}");
    assert_eq!(answer["file"], VIEW_FILE);
    assert_eq!(answer["path"], "root.widget", "the refusal names the path: {answer}");
    assert_eq!(answer["line"], 3, "and the line of the widget in the text it would have written: {answer}");
    let candidates: Vec<&str> = answer["candidates"].as_array().expect("candidates").iter().filter_map(|c| c.as_str()).collect();
    assert!(candidates.len() <= 5 && candidates.contains(&"column"), "the nearest valid names, `column` first: {candidates:?}");
    assert_eq!(candidates[0], "column");
    assert_eq!(answer["file_sha256"], sha, "the answer carries the file's SHA-256");
    assert!(answer["next"].as_str().is_some_and(|next| next.contains("editor_state")), "and the next call: {answer}");

    assert_eq!(sha256_hex(read(&probe, VIEW_FILE).as_bytes()), sha, "the file on disk is byte for byte what it was");
    assert_eq!(read(&probe, VIEW_FILE), before);
}
