//! **A command's title is a word** (HC-18, #785; `docs/design/hot-chrome.md` C5).
//!
//! What a menu, the palette and the keymap screen call a command was a tuple in `commands.rs`: `("edit.undo", "Undo")`. It is now the
//! word `commands.<id>` of `src/words/commands.yaml`, so a person or an agent changes the wording by editing a file. Three claims:
//!
//! - **the file is the titles**: it holds one word for every command and no word for anything else, and each is what the command
//!   reports as its title (the expected texts below are a few the editor shipped with before the file existed);
//! - **a saved title reaches the palette**: in development mode an edit to the checkout's file changes the row the palette lists, and
//!   a file that no longer holds a command's word is refused naming it, the last good title staying;
//! - **a release reads none of it from disk**.

use std::collections::BTreeSet;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::commands;
use bevy_dark_factory::keys::Action;
use bevy_gooey::{CommandList, CommandPalette};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const WORDS_FILE: &str = "src/words/commands.yaml";

/// **Titles the editor shipped with before they were a file**, from the tuples of `commands.rs` as they stood: one of each category
/// and the two that read most like each other.
const SHIPPED_TITLES: [(&str, &str); 6] = [
    ("edit.undo", "Undo"),
    ("file.save", "Save"),
    ("workspace.project", "Go to the Project workspace"),
    ("meshes.undo", "Undo a mesh edit"),
    ("rigs.undo", "Undo a rig edit"),
    ("view.inspect_style", "Inspect the style under the pointer"),
];

fn shipped_file() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(WORDS_FILE);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("the command titles are a file: {}: {e}", path.display()))
}

#[test]
fn the_file_holds_a_title_for_every_command_and_nothing_else() {
    let json = blueprint_model::yaml::to_json(&shipped_file(), WORDS_FILE).unwrap_or_else(|p| panic!("{}", p.line()));
    assert_eq!(json["version"], 1, "the file states its version");
    let words = json["words"].as_object().expect("the file holds `words:`");

    let ids: BTreeSet<&str> = Action::ALL.into_iter().map(commands::id_of).collect();
    let stated: BTreeSet<&str> = words.keys().map(String::as_str).collect();
    assert_eq!(stated, ids, "one word per command id, and no word for anything that is not a command");

    for action in Action::ALL {
        let (id, title) = commands::identity(action);
        assert_eq!(words[id].as_str(), Some(title), "`{id}`'s title is its word");
        assert_eq!(commands::command(action).title, title, "and the registry's command says it");
    }
    for (id, title) in SHIPPED_TITLES {
        assert_eq!(commands::by_id(id).map(|command| command.title), Some(title), "`{id}` keeps the title it shipped with");
    }
}

fn window(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(app.world()).expect("one primary window")
}

/// **A chord as a hand makes it**: every key down together, a frame, every key up, a frame.
fn press(app: &mut App, keys: &[KeyCode]) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in keys {
            let window = window(app);
            app.world_mut().write_message(KeyboardInput {
                key_code: *key,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window,
            });
        }
        app.update();
    }
    settle_support::settle(app);
}

/// The palette's row for `id`, as the open palette lists it: opened by its chord, read, and closed by the same chord.
fn palette_title(app: &mut App, id: &str) -> String {
    let primary = if cfg!(target_os = "macos") { KeyCode::SuperLeft } else { KeyCode::ControlLeft };
    press(app, &[primary, KeyCode::ShiftLeft, KeyCode::KeyP]);
    let mut open = app.world_mut().query_filtered::<Entity, With<CommandPalette>>();
    assert!(open.iter(app.world()).next().is_some(), "the palette's chord opens it");
    let title = app
        .world()
        .resource::<CommandList>()
        .0
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.title.clone())
        .unwrap_or_else(|| panic!("the palette lists no `{id}`"));
    press(app, &[primary, KeyCode::ShiftLeft, KeyCode::KeyP]);
    title
}

fn open_editor(name: &str, development: bool) -> Editor {
    let mut editor = editor(name, development, None);
    editor.app.world_mut().spawn((Window::default(), PrimaryWindow));
    settle_support::settle(&mut editor.app);
    editor
}

/// **The revision of the newest verdict on the words file**, `0` when none: taken before a write, so a wait can tell a verdict on the
/// write from the one every chrome file gets at start-up (HC-11).
fn verdict_revision(app: &App) -> u64 {
    app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).map_or(0, |v| v.revision)
}

fn words_path(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(WORDS_FILE)
}

#[test]
fn a_saved_title_reaches_the_palette_and_a_missing_one_is_refused_by_name() {
    let mut editor = open_editor("a_commands_title_saved", true);
    assert_eq!(palette_title(&mut editor.app, "edit.undo"), "Undo", "the unedited checkout lists the shipped title");

    let shipped = shipped_file();
    let saved = shipped.replacen("edit.undo: \"Undo\"", "edit.undo: \"Take the last step back\"", 1);
    assert_ne!(saved, shipped, "the file states the title it is edited at");
    let before = verdict_revision(&editor.app);
    std::fs::write(words_path(&editor), &saved).expect("a saved title");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).is_some_and(|v| v.revision > before && v.outcome == ChromeOutcome::Applied)
    });
    assert!(seen.is_some(), "never saw the saved titles applied");
    assert_eq!(palette_title(&mut editor.app, "edit.undo"), "Take the last step back", "the palette lists the title as saved");
    assert_eq!(palette_title(&mut editor.app, "edit.redo"), "Redo", "and the others are as they were");

    // A file that lacks a command's word is refused naming the word, and the last good titles stay.
    let without = saved.replacen("  edit.redo: \"Redo\"\n", "", 1);
    assert_ne!(without, saved, "the file states the title it drops");
    let before = verdict_revision(&editor.app);
    std::fs::write(words_path(&editor), &without).expect("a file without a title");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).is_some_and(|v| {
            v.revision > before && matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("commands.edit.redo"))
        })
    });
    assert!(refused.is_some(), "never saw the missing `commands.edit.redo` refused by name");
    assert_eq!(palette_title(&mut editor.app, "edit.redo"), "Redo", "the last good title stays in use");
    assert_eq!(palette_title(&mut editor.app, "edit.undo"), "Take the last step back", "with the last good file's others");
}

#[test]
fn a_release_reads_no_saved_title() {
    let mut editor = open_editor("a_commands_title_release", false);
    let saved = shipped_file().replacen("edit.undo: \"Undo\"", "edit.undo: \"Take the last step back\"", 1);
    let start_up = verdict_revision(&editor.app);
    std::fs::write(words_path(&editor), saved).expect("a saved title");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| verdict_revision(app) > start_up);
    assert!(moved.is_none(), "a release read a title from a checkout");
    assert_eq!(palette_title(&mut editor.app, "edit.undo"), "Undo", "the palette lists the compiled title");
}
