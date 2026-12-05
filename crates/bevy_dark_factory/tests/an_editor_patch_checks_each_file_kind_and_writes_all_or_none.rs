//! **An `editor/patch` checks every file kind with its own reader, and writes a set of files all or none** (HC-11, #778;
//! `docs/design/hot-chrome.md` C7).
//!
//! A style sheet is read as a layer and merged, a view as a view and against the words that would be in use, a defaults file as
//! defaults. A new label is two files (its words and its view) written with one `patch_id`; when one of them is refused neither is
//! written. A node is addressed by its `id`, and `expect` stops an edit that would land on another node. `dry_run` writes nothing.
#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy_dark_factory::chrome_files::{ChromeFiles, sha256_hex};
use bevy_gooey::ViewDefs;
use serde_json::{Value, json};

use crate::editor_tree_support::call;
use crate::patch_support::{VIEW_FILE, WORDS_FILE, dev_editor, on_disk, patch, read, revision_of, verdict_on};

const SHEET: &str = "src/style/editor.yaml";
const SETTINGS: &str = "src/defaults/settings.yaml";
const NEW_WORDS: &str = "src/words/patched.yaml";
const NEW_VIEW: &str = "src/views/patched.yaml";

const WORDS_TEXT: &str = "version: 1\nwords:\n  caption: \"Patched\"\n";
/// A view that names its own area's word, which the other file of the patch creates.
const VIEW_TEXT: &str = "version: 1\nroot:\n  widget: label\n  id: caption\n  text: !Word caption\n";

fn refused(answer: &Value, kind: &str) {
    assert_eq!(answer["verdict"], "refused", "{answer}");
    assert_eq!(answer["kind"], kind, "{answer}");
    assert_eq!(answer["written"], false, "{answer}");
}

#[test]
fn an_editor_patch_checks_each_file_kind_and_writes_all_or_none() {
    let mut probe = dev_editor("an_editor_patch_each_kind");

    // A style sheet: a value the layer reads is applied; a floating dock under half opaque is refused by the layer's own reader.
    let sheet_before = read(&probe, SHEET);
    let bad = patch(&mut probe, json!({"file": SHEET, "edits": [{"op": "set", "at": "metrics.layout.float_alpha", "value": 0.1}]})).expect("an answer");
    refused(&bad, "parse");
    assert!(bad["reason"].as_str().is_some_and(|r| r.contains("float_alpha")), "{bad}");
    assert_eq!(read(&probe, SHEET), sheet_before, "the sheet was not written");
    let good = patch(&mut probe, json!({"file": SHEET, "edits": [{"op": "set", "at": "metrics.layout.bar_h", "value": 30.0}]})).expect("a patch");
    assert_eq!(verdict_on(&mut probe, SHEET, revision_of(&good, SHEET))["outcome"], "applied", "{good}");

    // A defaults file is read as defaults.
    let settings_before = read(&probe, SETTINGS);
    let bad = patch(&mut probe, json!({"file": SETTINGS, "edits": [{"op": "set", "at": "settings.text_scale", "value": 9.0}]})).expect("an answer");
    refused(&bad, "parse");
    assert_eq!(read(&probe, SETTINGS), settings_before);

    // A dry run answers the verdict and writes nothing.
    let words_before = read(&probe, WORDS_FILE);
    let dry = patch(&mut probe, json!({"file": WORDS_FILE, "dry_run": true, "edits": [{"op": "set", "at": "words.title", "value": "DRY"}]})).expect("an answer");
    assert_eq!((dry["verdict"].as_str(), dry["written"].as_bool(), dry["dry_run"].as_bool()), (Some("applied"), Some(false), Some(true)), "{dry}");
    assert_eq!(read(&probe, WORDS_FILE), words_before);
    // A byte-equal edit is `unchanged`, and nothing is written.
    let same = patch(&mut probe, json!({"file": WORDS_FILE, "edits": [{"op": "set", "at": "version", "value": 1}]})).expect("an answer");
    assert_eq!(same["verdict"], "unchanged", "{same}");
    assert_eq!(read(&probe, WORDS_FILE), words_before);

    // A view that names a word no file holds is refused, and with the words file in the same patch it is accepted.
    let alone = patch(&mut probe, json!({"changes": [{"file": NEW_VIEW, "edits": [{"op": "create", "text": VIEW_TEXT}]}]})).expect("an answer");
    refused(&alone, "unknown_word");
    assert!(!on_disk(&probe, NEW_VIEW).exists(), "no view file was made");

    // All or none: the words file is fine and the view is not, so neither is written.
    let broken_view = VIEW_TEXT.replace("label", "lable");
    let none = patch(
        &mut probe,
        json!({"changes": [
            {"file": NEW_WORDS, "edits": [{"op": "create", "text": WORDS_TEXT}]},
            {"file": NEW_VIEW, "edits": [{"op": "create", "text": broken_view}]},
        ]}),
    )
    .expect("an answer");
    refused(&none, "unknown_widget");
    assert_eq!(none["file"], NEW_VIEW);
    assert!(!on_disk(&probe, NEW_WORDS).exists() && !on_disk(&probe, NEW_VIEW).exists(), "neither file was written");

    let both = patch(
        &mut probe,
        json!({"changes": [
            {"file": NEW_WORDS, "edits": [{"op": "create", "text": WORDS_TEXT}]},
            {"file": NEW_VIEW, "edits": [{"op": "create", "text": VIEW_TEXT}]},
        ]}),
    )
    .expect("a patch");
    assert_eq!(both["verdict"], "pending", "{both}");
    assert_eq!(both["files"].as_array().map(Vec::len), Some(2), "{both}");
    for file in [NEW_WORDS, NEW_VIEW] {
        assert_eq!(verdict_on(&mut probe, file, revision_of(&both, file))["outcome"], "applied", "{file}: {both}");
    }
    assert!(probe.app.world().resource::<ViewDefs>().0.contains_key("patched"), "the new view is in use");
    let other = patch(&mut probe, json!({"file": NEW_VIEW, "edits": [{"op": "create", "text": VIEW_TEXT}]})).expect("an answer");
    refused(&other, "path_not_found");
    let outside = patch(&mut probe, json!({"changes": [{"file": "src/style/new.yaml", "edits": [{"op": "create", "text": "version: 1\n"}]}]})).expect("an answer");
    refused(&outside, "path_not_found");
    let binary = patch(&mut probe, json!({"file": "assets/ui/icons.png", "edits": [{"op": "set", "at": "x", "value": 1}]})).expect("an answer");
    refused(&binary, "binary_file");

    // A node is addressed by its id, and `expect` refuses an edit that would land on another node.
    let view_before = read(&probe, VIEW_FILE);
    let wrong = patch(&mut probe, json!({"file": VIEW_FILE, "edits": [{"op": "add_entry", "at": "#line", "key": "class", "value": "reload-dim", "expect": {"widget": "column"}}]}))
        .expect("an answer");
    refused(&wrong, "stale_expect");
    assert_eq!(read(&probe, VIEW_FILE), view_before);
    let gone = patch(&mut probe, json!({"file": VIEW_FILE, "edits": [{"op": "add_entry", "at": "#nothing", "key": "class", "value": "reload-dim"}]})).expect("an answer");
    refused(&gone, "path_not_found");
    assert!(gone["candidates"].as_array().is_some_and(|c| c.iter().any(|c| c == "line")), "the ids there are: {gone}");
    let by_id = patch(&mut probe, json!({"file": VIEW_FILE, "edits": [{"op": "add_entry", "at": "#line", "key": "class", "value": "reload-dim", "expect": {"id": "line", "widget": "label"}}]}))
        .expect("a patch");
    assert_eq!(by_id["verdict"], "pending", "{by_id}");
    assert!(read(&probe, VIEW_FILE).contains("\"class\": \"reload-dim\""), "the entry is under the node with that id:\n{}", read(&probe, VIEW_FILE));
    verdict_on(&mut probe, VIEW_FILE, revision_of(&by_id, VIEW_FILE));

    // A patch is one undo, however many files it wrote.
    let undone = call(&mut probe.app, "editor/undo", json!({"patch_id": both["patch_id"]})).expect("an answer");
    refused(&undone, "stale_expect");
    assert!(on_disk(&probe, NEW_VIEW).exists(), "a created file is removed by hand");
    assert_eq!(probe.app.world().resource::<ChromeFiles>().bytes(SHEET).map(sha256_hex), Some(sha256_hex(read(&probe, SHEET).as_bytes())));
}
