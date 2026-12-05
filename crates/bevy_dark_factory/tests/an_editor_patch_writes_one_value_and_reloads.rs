//! **An `editor/patch` writes one value and the editor reloads it** (HC-11, #778; `docs/design/hot-chrome.md` C7).
//!
//! `set` on `words.title` of the RELOAD panel's words file in a temporary checkout: the handler answers `pending` with the new
//! revision, every other byte of the file is as it was, and the readers' verdict of that revision is `applied` with the word
//! drawn as the file now says it, without the follower's sweep (the patch hands its bytes over).
#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use serde_json::json;

use crate::patch_support::{WORDS_FILE, changed_lines, dev_editor, patch, read, revision_of, verdict_on, word};

#[test]
fn an_editor_patch_writes_one_value_and_reloads() {
    let mut probe = dev_editor("an_editor_patch_writes_one_value");
    let before = read(&probe, WORDS_FILE);
    assert_eq!(word(&probe, "reload.title"), "RELOAD", "the shipped word");

    let answer = patch(&mut probe, json!({"file": WORDS_FILE, "edits": [{"op": "set", "at": "words.title", "value": "RELOADED"}]})).expect("a patch");
    assert_eq!(answer["verdict"], "pending", "a handler cannot wait for the frame that reads the file: {answer}");
    assert_eq!(answer["file"], WORDS_FILE);
    assert_eq!(answer["line"], 3, "the line of the word in the text written: {answer}");
    assert!(answer["patch_id"].as_u64().is_some(), "a patch has an id: {answer}");

    let after = read(&probe, WORDS_FILE);
    let moved = changed_lines(&before, &after);
    assert_eq!(moved.len(), 1, "every other byte of the file is as it was: {moved:?}");
    assert_eq!(moved[0].0, 3, "the title's line moved: {moved:?}");
    assert_eq!((moved[0].1, moved[0].2), ("  title: \"RELOAD\"", "  title: RELOADED"), "the one value changed: {moved:?}");

    let verdict = verdict_on(&mut probe, WORDS_FILE, revision_of(&answer, WORDS_FILE));
    assert_eq!(verdict["outcome"], "applied", "{verdict}");
    assert_eq!(word(&probe, "reload.title"), "RELOADED", "the word is drawn as the file says it");
}
