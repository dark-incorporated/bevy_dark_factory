//! **What the tests of `editor/patch`, `editor/undo` and `editor/state` share** (HC-11, #778): a development-mode editor over a copy of
//! the chrome, with the two calls an agent's tool makes: the patch, and the wait for the readers' verdict of the patched revision.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use serde_json::{Value, json};

use crate::editor_tree_support::{Probe, call, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// The RELOAD panel's words file.
pub const WORDS_FILE: &str = "src/words/reload.yaml";
/// The RELOAD panel's view file.
pub const VIEW_FILE: &str = "src/views/reload.yaml";

/// A development-mode editor over a copy of the chrome. `name` is the test's.
pub fn dev_editor(name: &str) -> Probe {
    editor(name, None)
}

/// A chrome file's path on disk, in the editor's checkout.
pub fn on_disk(probe: &Probe, file: &str) -> PathBuf {
    probe.checkout.join(CRATE_DIR).join(file)
}

/// A chrome file's text on disk.
pub fn read(probe: &Probe, file: &str) -> String {
    std::fs::read_to_string(on_disk(probe, file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// `editor/patch` with `params`; the answer, or the BRP refusal.
pub fn patch(probe: &mut Probe, params: Value) -> Result<Value, String> {
    call(&mut probe.app, "editor/patch", params)
}

/// **The state's entry for `file`**, from `editor/state`.
pub fn entry(probe: &mut Probe, file: &str) -> Option<Value> {
    let state = call(&mut probe.app, "editor/state", json!({})).unwrap_or_else(|e| panic!("editor/state: {e}"));
    state["files"].as_array()?.iter().find(|entry| entry["path"] == file).cloned()
}

/// **Step frames until the readers have decided revision `revision` of `file`**, as the tool polls for it, and answer the entry.
pub fn verdict_on(probe: &mut Probe, file: &str, revision: u64) -> Value {
    let mut found = None;
    let within = pump_until(&mut probe.app, SHOWN_WITHIN, |app| {
        let state = call(app, "editor/state", json!({})).unwrap_or_else(|e| panic!("editor/state: {e}"));
        found = state["files"].as_array().and_then(|files| files.iter().find(|e| e["path"] == file && e["revision"].as_u64() >= Some(revision)).cloned());
        found.is_some()
    });
    assert!(within.is_some(), "no reader decided revision {revision} of {file}");
    found.unwrap_or_default()
}

/// A word as the editor draws it now.
pub fn word(probe: &Probe, name: &str) -> String {
    probe.app.world().resource::<bevy_dark_factory::words::Words>().get(name).unwrap_or_default().to_owned()
}

/// The first revision of `file` in an answer's `files`.
pub fn revision_of(answer: &Value, file: &str) -> u64 {
    answer["files"].as_array().and_then(|files| files.iter().find(|f| f["file"] == file)).and_then(|f| f["revision"].as_u64()).unwrap_or_else(|| panic!("no revision of {file} in {answer}"))
}

/// **The lines of `after` that are not the lines of `before`**, by position: both texts must have as many lines.
pub fn changed_lines<'a>(before: &'a str, after: &'a str) -> Vec<(usize, &'a str, &'a str)> {
    assert_eq!(before.lines().count(), after.lines().count(), "the line count moved:\n{before}\n---\n{after}");
    before.lines().zip(after.lines()).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| (i + 1, a, b)).collect()
}
