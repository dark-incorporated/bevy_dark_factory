//! **The key census is a chrome file** (HC-18, #785; `docs/design/hot-chrome.md` C2).
//!
//! Which key does what was `keys::BINDINGS`, a table of Rust constants, and `chords::CHORDS`' defaults beside it. It is now
//! `src/defaults/keys.yaml`, compiled in like every chrome file and, in development mode, read from the checkout and followed.
//! Four claims:
//!
//! - **the file is the census**: it states one row for every command and one chord for every fixed chord, and what it says is what the
//!   editor shipped with (`SHIPPED` below is a few rows of the old table, written out, so a key moved in the file is a key moved on
//!   purpose);
//! - **a saved key reaches the running editor**: the command answers to its new key, the file's verdict is `Applied`, and the census
//!   in use is the whole file or nothing;
//! - **a file that would break the keys is refused by its line**: two commands on one chord, a command that is none, a command
//!   missing, and the last good census stays in use;
//! - **a release reads none of it from disk**.

use std::collections::BTreeSet;

use bevy::prelude::*;
use bevy_dark_factory::chords::{self, Fixed};
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::commands;
use bevy_dark_factory::keys::{self, Action};
use bevy_gooey::{Modifiers, Shortcut};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const KEYS_FILE: &str = "src/defaults/keys.yaml";

/// A key no row of the census holds, so moving a command onto it cannot collide.
const FREE_KEY: &str = "F24";

/// **Rows of the table the editor shipped with before it was a file**: `(command id, key, the platform modifier, Shift)`.
const SHIPPED: [(&str, KeyCode, bool, Option<bool>); 7] = [
    ("edit.undo", KeyCode::KeyZ, true, Some(false)),
    ("edit.redo", KeyCode::KeyZ, true, Some(true)),
    ("file.save", KeyCode::KeyS, true, None),
    ("edit.cancel", KeyCode::Escape, false, None),
    ("workspace.project", KeyCode::Digit1, true, None),
    ("workspace.agent", KeyCode::Digit9, true, None),
    ("rigs.play_pause", KeyCode::Space, false, None),
];

/// **Fixed chords the editor shipped with**: `(id, modifiers, key)`; `Ctrl` is the platform's own where the id says `primary`.
const SHIPPED_CHORDS: [(&str, &[&str], KeyCode); 4] = [
    ("app.quit", &["primary"], KeyCode::KeyQ),
    ("palette.open", &["primary", "shift"], KeyCode::KeyP),
    ("session.next_tab", &["ctrl"], KeyCode::Tab),
    ("layout.swap_back", &["primary", "alt", "shift"], KeyCode::KeyA),
];

fn shipped_file() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(KEYS_FILE);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("the key census is a file: {}: {e}", path.display()))
}

fn modifiers(names: &[&str]) -> Modifiers {
    names.iter().fold(Modifiers::NONE, |held, name| {
        held | match *name {
            "primary" => Modifiers::PRIMARY,
            "ctrl" => Modifiers::CTRL,
            "shift" => Modifiers::SHIFT,
            "alt" => Modifiers::ALT,
            other => panic!("no modifier `{other}`"),
        }
    })
}

#[test]
fn the_file_states_every_command_and_every_fixed_chord_and_the_editor_ships_what_it_says() {
    let json = blueprint_model::yaml::to_json(&shipped_file(), KEYS_FILE).unwrap_or_else(|p| panic!("{}", p.line()));
    assert_eq!(json["version"], 1, "the file states its version");

    let rows = json["bindings"].as_array().expect("the file holds `bindings:`");
    let stated: Vec<&str> = rows.iter().map(|row| row["action"].as_str().expect("a row names its command")).collect();
    let mut sorted = stated.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), stated.len(), "no command has two rows");
    let ids: BTreeSet<&str> = Action::ALL.into_iter().map(commands::id_of).collect();
    assert_eq!(stated.iter().copied().collect::<BTreeSet<_>>(), ids, "one row per command, and no row for anything that is not one");
    assert_eq!(keys::bindings().len(), rows.len(), "the census in use has the file's rows");

    // The census in use is the file's, row by row, in the file's order.
    for (row, binding) in rows.iter().zip(keys::bindings()) {
        let id = commands::id_of(binding.action);
        assert_eq!(row["action"], id, "the census lists commands in the file's order");
        if !cfg!(target_os = "macos") || row.get("on_macos").is_none() {
            assert_eq!(format!("{:?}", binding.key), row["key"].as_str().expect("a key"), "`{id}`'s key");
            assert_eq!(binding.chord, row["chord"].as_str().expect("a chord"), "`{id}`'s chord");
        }
        assert_eq!(binding.needs_mod, row["needs_mod"].as_bool().unwrap_or(false), "`{id}`'s modifier");
        assert_eq!(binding.needs_shift, row["needs_shift"].as_bool(), "`{id}`'s Shift");
        assert_eq!(binding.needs_alt, row["needs_alt"].as_bool().unwrap_or(false), "`{id}`'s Alt");
        assert_eq!(binding.does, row["does"].as_str().expect("a description"), "`{id}`'s description");
        assert_eq!(binding.while_filtering, row["while_filtering"].as_bool().unwrap_or(false), "`{id}` while a filter box has the keys");
        assert_eq!(binding.while_journal, row["while_journal"].as_bool().unwrap_or(false), "`{id}` while the journal is up");
    }
    for (id, key, needs_mod, needs_shift) in SHIPPED {
        let action = Action::ALL.into_iter().find(|a| commands::id_of(*a) == id).unwrap_or_else(|| panic!("`{id}` is a command"));
        let row = keys::binding(action);
        assert_eq!((row.key, row.needs_mod, row.needs_shift), (key, needs_mod, needs_shift), "`{id}` keeps the key it shipped with");
    }
    assert!(commands::conflicts().is_empty(), "the shipped census has no two commands on one chord: {:?}", commands::conflicts());

    let chord_rows = json["chords"].as_array().expect("the file holds `chords:`");
    assert_eq!(chord_rows.len(), chords::CHORDS.len(), "one chord per fixed chord");
    for (row, named) in chord_rows.iter().zip(chords::CHORDS) {
        assert_eq!(row["id"], named.id, "the chords are listed in the table's order");
    }
    for (id, held, key) in SHIPPED_CHORDS {
        let named = chords::by_id(id).unwrap_or_else(|| panic!("`{id}` is a fixed chord"));
        assert_eq!((named.default)(), Shortcut::new(modifiers(held), key), "`{id}` keeps the chord it shipped with");
    }
    assert_eq!(chords::default_of(Fixed::Quit), (chords::CHORDS[Fixed::Quit as usize].default)(), "an unrebound chord is its default");
}

/// The shipped file with `edit.undo` moved onto `key`.
fn with_undo_on(key: &str) -> String {
    let shipped = shipped_file();
    let at = shipped.find("  - action: edit.undo\n    key: KeyZ\n").expect("the file states edit.undo");
    let moved = shipped[at..].replacen("key: KeyZ", &format!("key: {key}"), 1);
    format!("{}{moved}", &shipped[..at])
}

fn keys_path(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(KEYS_FILE)
}

fn undo_key() -> KeyCode {
    keys::binding(Action::Undo).key
}

fn latest(app: &App) -> Option<bevy_dark_factory::chrome_files::ChromeVerdict> {
    app.world().resource::<ChromeVerdicts>().latest(KEYS_FILE).cloned()
}

fn refused_with(app: &App, needle: &str) -> bool {
    latest(app).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains(needle)))
}

#[test]
fn a_saved_key_reaches_the_running_editor_and_a_broken_file_is_refused_by_line() {
    let mut editor = editor("key_census_saved", true, None);
    assert_eq!(undo_key(), KeyCode::KeyZ, "the unedited editor has the shipped key");

    let saved = with_undo_on(FREE_KEY);
    std::fs::write(keys_path(&editor), &saved).expect("a saved key");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |_| undo_key() == KeyCode::F24);
    assert!(seen.is_some(), "never saw undo on {FREE_KEY}: it is on {:?}", undo_key());
    assert_eq!(latest(&editor.app).map(|v| v.outcome), Some(ChromeOutcome::Applied), "the saved census is applied");
    assert_eq!(commands::command(Action::Undo).shortcut.key, KeyCode::F24, "the command's chord is the saved key");
    assert!(keys::bindings().iter().filter(|b| b.action != Action::Undo).all(|b| b.key != KeyCode::F24), "and only undo moved");

    // Two commands that would fire on one chord are refused by the line, and the last good census stays.
    let shipped = shipped_file();
    let clash = shipped.replacen("  - action: file.save\n    key: KeyS\n", "  - action: file.save\n    key: KeyZ\n", 1);
    assert_ne!(clash, shipped, "the file states save's key");
    std::fs::write(keys_path(&editor), &clash).expect("a clashing file");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| refused_with(app, "would both fire"));
    assert!(refused.is_some(), "never saw the clash refused: {:?}", latest(&editor.app));
    let verdict = latest(&editor.app).expect("a verdict");
    let ChromeOutcome::Refused { line, reason, .. } = &verdict.outcome else { panic!("refused") };
    assert!(line.is_some(), "a refusal names the line: {reason}");
    assert!(reason.contains("edit.undo") || reason.contains("file.save"), "and names a command of the clash: {reason}");
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(saved.as_bytes()), "the content in use is the last good file");
    assert_eq!(undo_key(), KeyCode::F24, "the last good census stays");
    assert_eq!(keys::binding(Action::Save).key, KeyCode::KeyS, "and nothing of the refused file is in it");

    // A row for something that is no command, and a command with no row, are each refused by name.
    std::fs::write(keys_path(&editor), shipped.replacen("  - action: edit.redo\n", "  - action: edit.redone\n", 1)).expect("a typo");
    let typo = pump_until(&mut editor.app, SHOWN_WITHIN, |app| refused_with(app, "`edit.redone` is not a command id"));
    assert!(typo.is_some(), "never saw the unknown command refused: {:?}", latest(&editor.app));

    let at = shipped.find("  - action: edit.redo\n").expect("the file states edit.redo");
    let end = at + shipped[at..].find("  - action: map.cycle_target\n").expect("the row after redo");
    std::fs::write(keys_path(&editor), format!("{}{}", &shipped[..at], &shipped[end..])).expect("a file without a row");
    let missing = pump_until(&mut editor.app, SHOWN_WITHIN, |app| refused_with(app, "no row for edit.redo"));
    assert!(missing.is_some(), "never saw the missing row refused: {:?}", latest(&editor.app));

    // Put the shipped file back: the keys return, and the process-wide census is as every other test expects it.
    std::fs::write(keys_path(&editor), &shipped).expect("the shipped file");
    let back = pump_until(&mut editor.app, SHOWN_WITHIN, |_| undo_key() == KeyCode::KeyZ);
    assert!(back.is_some(), "never saw undo back on its shipped key: it is on {:?}", undo_key());
}

#[test]
fn a_fixed_chord_saved_in_the_file_is_the_default_the_editor_answers_to() {
    let mut editor = editor("key_census_chord", true, None);
    let shipped = shipped_file();
    assert_eq!(chords::default_of(Fixed::Quit), Shortcut::new(Modifiers::PRIMARY, KeyCode::KeyQ), "the unedited editor quits on its shipped chord");

    let saved = shipped.replacen("  - id: app.quit\n    key: KeyQ\n", &format!("  - id: app.quit\n    key: {FREE_KEY}\n"), 1);
    assert_ne!(saved, shipped, "the file states quit's chord");
    std::fs::write(keys_path(&editor), &saved).expect("a saved chord");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |_| chords::default_of(Fixed::Quit).key == KeyCode::F24);
    assert!(seen.is_some(), "never saw quit on {FREE_KEY}");
    assert_eq!(chords::default_of(Fixed::Quit), Shortcut::new(Modifiers::PRIMARY, KeyCode::F24), "its modifiers are the file's, which the edit left");

    // Two fixed chords on one key are refused naming both.
    let twice = shipped.replacen(
        "  - id: app.quit\n    key: KeyQ\n    modifiers: [primary]\n",
        "  - id: app.quit\n    key: KeyP\n    modifiers: [primary, shift]\n",
        1,
    );
    assert_ne!(twice, shipped, "the file states quit's chord");
    std::fs::write(keys_path(&editor), &twice).expect("two chords on one key");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| refused_with(app, "app.quit") && refused_with(app, "palette.open"));
    assert!(refused.is_some(), "never saw the shared chord refused naming both: {:?}", latest(&editor.app));
    assert_eq!(chords::default_of(Fixed::Quit).key, KeyCode::F24, "the last good chord stays");

    std::fs::write(keys_path(&editor), &shipped).expect("the shipped file");
    let back = pump_until(&mut editor.app, SHOWN_WITHIN, |_| chords::default_of(Fixed::Quit).key == KeyCode::KeyQ);
    assert!(back.is_some(), "never saw quit back on its shipped chord");
}

#[test]
fn a_release_reads_no_saved_key() {
    let mut editor = editor("key_census_release", false, None);
    std::fs::write(keys_path(&editor), with_undo_on(FREE_KEY)).expect("a saved key");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |_| undo_key() != KeyCode::KeyZ);
    assert!(moved.is_none(), "a release read a key from a checkout");
}
