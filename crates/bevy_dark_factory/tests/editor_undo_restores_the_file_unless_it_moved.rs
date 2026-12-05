//! **`editor/undo` restores the file unless the value moved** (HC-11, #778; `docs/design/hot-chrome.md` C7).
//!
//! A patch is undone, byte for byte, and the undo survives a relaunch (the journal is a file beside the settings). When something
//! else has written the value the patch wrote, undo refuses and the file keeps that value: the guard is the value at the path, and a
//! stale `if_revision` refuses too.
#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy_dark_factory::chrome_files::ChromeFiles;
use serde_json::json;

use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::patch_support::{WORDS_FILE, dev_editor, on_disk, patch, read, revision_of, verdict_on, word};

const TITLE: &str = "words.title";

fn set_title(probe: &mut crate::editor_tree_support::Probe, to: &str) -> serde_json::Value {
    patch(probe, json!({"file": WORDS_FILE, "edits": [{"op": "set", "at": TITLE, "value": to}]})).expect("a patch")
}

#[test]
fn editor_undo_restores_the_file_unless_it_moved() {
    let mut probe = dev_editor("editor_undo_restores");
    let original = read(&probe, WORDS_FILE);

    // A patch and its undo put the bytes back.
    let first = set_title(&mut probe, "ONE");
    assert_eq!(first["verdict"], "pending", "{first}");
    let undone = crate::editor_tree_support::call(&mut probe.app, "editor/undo", json!({})).expect("an undo");
    assert_eq!(undone["restored"], WORDS_FILE, "{undone}");
    assert_eq!(read(&probe, WORDS_FILE), original, "the file is byte for byte what it was before the patch");
    verdict_on(&mut probe, WORDS_FILE, revision_of(&undone, WORDS_FILE));
    assert_eq!(word(&probe, "reload.title"), "RELOAD", "and the word is back");

    // The journal is a file: an editor that forgets it in memory (a relaunch) still undoes.
    let second = set_title(&mut probe, "TWO");
    let patch_id = second["patch_id"].as_u64().expect("a patch id");
    probe.app.world_mut().remove_resource::<bevy_dark_factory::chrome_patch::PatchJournal>();
    let undone = crate::editor_tree_support::call(&mut probe.app, "editor/undo", json!({"patch_id": patch_id})).expect("an undo after a relaunch");
    assert_eq!(undone["restored"], WORDS_FILE, "{undone}");
    assert_eq!(read(&probe, WORDS_FILE), original);
    verdict_on(&mut probe, WORDS_FILE, revision_of(&undone, WORDS_FILE));

    // A person writes the value the patch wrote: undo refuses, and the file keeps what they wrote.
    let third = set_title(&mut probe, "THREE");
    let revision = revision_of(&third, WORDS_FILE);
    verdict_on(&mut probe, WORDS_FILE, revision);
    let by_hand = read(&probe, WORDS_FILE).replacen("THREE", "BY HAND", 1);
    std::fs::write(on_disk(&probe, WORDS_FILE), &by_hand).expect("a hand edit");
    let seen = pump_until(&mut probe.app, SHOWN_WITHIN, |app| app.world().resource::<ChromeFiles>().revision(WORDS_FILE) > revision);
    assert!(seen.is_some(), "the follower never read the hand edit");
    let refused = crate::editor_tree_support::call(&mut probe.app, "editor/undo", json!({})).expect("an answer");
    assert_eq!(refused["verdict"], "refused", "{refused}");
    assert_eq!(refused["kind"], "stale_expect", "{refused}");
    assert_eq!(refused["path"], TITLE, "the refusal names the value that moved: {refused}");
    assert_eq!(read(&probe, WORDS_FILE), by_hand, "the person's value is untouched");

    // A stale revision refuses before the value is looked at.
    let current = probe.app.world().resource::<ChromeFiles>().revision(WORDS_FILE);
    let stale = crate::editor_tree_support::call(&mut probe.app, "editor/undo", json!({"if_revision": current - 1})).expect("an answer");
    assert_eq!(stale["kind"], "stale_expect", "{stale}");
    assert_eq!(read(&probe, WORDS_FILE), by_hand);
}
