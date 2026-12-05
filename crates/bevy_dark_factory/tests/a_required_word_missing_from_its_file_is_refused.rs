//! **A required word missing from its file is refused** (HC-07, #774; `docs/design/hot-chrome.md` C5).
//!
//! A module that draws a word through Rust names it with `require_words`. A word its file lacks, a file that does not exist, a
//! placeholder the site does not fill and a file that does not read each refuse the load **naming the word or the line**, and
//! never draw a default text (the SEKE 2015 failure, `10.18293_seke2015-018`). At start that is a build that cannot be made; in
//! development mode a saved file that lacks the word is refused with its verdict, and the last good words stay on the label.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR, sha256_hex};
use bevy_dark_factory::confirm::{Asked, Confirm, KEYS_NO_ONLY, KEYS_PRESENTATION, KEYS_WITH_ALT, KEYS_YES_OR_NO};
use bevy_dark_factory::words::{Word, Words, WordsAppExt, WordsRefusal};
use bevy_gooey::Role;

use crate::chrome_checkout_support::editor;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/confirm.yaml";
const ALL_FOUR: [Word; 4] = [KEYS_PRESENTATION, KEYS_WITH_ALT, KEYS_YES_OR_NO, KEYS_NO_ONLY];

/// The shipped confirm words as a table that holds `text` in their place.
fn files_with(path: &str, text: &str) -> ChromeFiles {
    let mut files = ChromeFiles::default();
    files.replace(path, text.as_bytes().to_vec()).expect("the bytes differ from the compiled ones");
    files
}

fn refused(files: &ChromeFiles, required: &[Word]) -> Vec<WordsRefusal> {
    match Words::load(files, required) {
        Ok(_) => panic!("the load was not refused"),
        Err(refusals) => refusals,
    }
}

#[test]
fn the_shipped_words_hold_every_required_word() {
    let words = Words::load(&ChromeFiles::default(), &ALL_FOUR).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(words.text(KEYS_NO_ONLY), "N stops");
    assert_eq!(words.format(KEYS_WITH_ALT, &[("yes", "Save"), ("key", "D"), ("alt", "Discard"), ("no", "Stay")]), "Y Save  ·  D Discard  ·  N Stay");
}

#[test]
fn a_word_its_file_lacks_is_refused_by_name_and_line() {
    let files = files_with(WORDS_FILE, "version: 1\nwords:\n  keys_presentation: \"p\"\n  keys_yes_or_no: \"y\"\n  keys_with_alt: \"{yes} {key} {alt} {no}\"\n");
    let refusals = refused(&files, &ALL_FOUR);
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].path, WORDS_FILE);
    assert!(refusals[0].reason.contains("confirm.keys_no_only"), "the refusal names the word: {}", refusals[0].reason);
    assert_eq!(refusals[0].line, Some(2), "the refusal stands at the `words:` line");
    assert_eq!(refusals[0].sentence(), format!("{WORDS_FILE}:2 refused: {}", refusals[0].reason));
}

#[test]
fn a_word_of_an_area_with_no_file_is_refused_by_name() {
    let refusals = refused(&ChromeFiles::default(), &[Word("nowhere.title")]);
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].path, "src/words/nowhere.yaml");
    assert!(refusals[0].reason.contains("nowhere.title") && refusals[0].reason.contains("does not exist"), "{}", refusals[0].reason);
}

#[test]
fn a_site_that_fills_other_names_than_the_placeholders_is_refused() {
    let refusals = refused(&ChromeFiles::default(), &[Word("confirm.keys_with_alt(yes,alt)")]);
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert!(refusals[0].reason.contains("confirm.keys_with_alt") && refusals[0].reason.contains("\"key\""), "{}", refusals[0].reason);
    assert!(Words::load(&ChromeFiles::default(), &[Word("confirm.keys_with_alt(yes,key,alt,no)")]).is_ok(), "the right names pass, in any order");
    assert!(Words::load(&ChromeFiles::default(), &[Word("confirm.keys_with_alt(no,alt,key,yes)")]).is_ok());
}

#[test]
fn a_file_that_does_not_read_is_refused_at_its_line() {
    for (why, text, line) in [
        ("an unknown field", "version: 1\nwords:\n  a: \"x\"\nextra: 1\n", 4),
        ("a version this build does not read", "version: 2\nwords: {}\n", 1),
        ("a key that is not a key", "version: 1\nwords:\n  Bad: \"x\"\n", 3),
        ("a brace that is no placeholder", "version: 1\nwords:\n  a: \"x\"\n  b: \"{Yes}\"\n", 4),
        ("a plural word with only one form", "version: 1\nwords:\n  a: {one: \"x\"}\n", 3),
    ] {
        let refusals = refused(&files_with(WORDS_FILE, text), &[]);
        assert_eq!(refusals.len(), 1, "{why}: {refusals:?}");
        assert_eq!(refusals[0].line, Some(line), "{why}: {}", refusals[0].sentence());
    }
}

#[test]
fn a_plural_word_is_read_as_its_two_forms() {
    let files = files_with(WORDS_FILE, "version: 1\nwords:\n  files: {one: \"{n} file\", other: \"{n} files\"}\n");
    let words = Words::load(&files, &[Word("confirm.files.one(n)"), Word("confirm.files.other(n)")]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(words.format(Word("confirm.files.one"), &[("n", "1")]), "1 file");
    assert_eq!(words.format(Word("confirm.files.other"), &[("n", "3")]), "3 files");
}

#[test]
fn a_missing_argument_stays_visible() {
    let words = Words::load(&ChromeFiles::default(), &[]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(words.format(KEYS_WITH_ALT, &[("yes", "Save")]), "Y Save  ·  {key} {alt}  ·  N {no}");
}

#[test]
fn a_compiled_build_that_lacks_a_required_word_cannot_start() {
    let mut app = App::new();
    app.add_plugins(bevy_dark_factory::words::WordsPlugin);
    app.require_words(&[Word("confirm.keys_never_written")]);
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.finish()));
    let said = match started {
        Ok(()) => panic!("the app started with a required word missing"),
        Err(payload) => payload.downcast_ref::<String>().cloned().unwrap_or_default(),
    };
    assert!(said.contains("confirm.keys_never_written"), "the panic names the word: {said}");
}

fn key_line(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let mut labels = world.query::<(&Role, &Text)>();
    labels.iter(world).filter(|(role, _)| **role == Role::Label).map(|(_, text)| text.0.clone()).find(|text| text.starts_with("Y ") && text.contains(" N "))
}

#[test]
fn a_saved_file_that_lacks_a_required_word_is_refused_and_the_last_good_words_stay() {
    let mut editor = editor("word_missing_refused", true, None);
    editor.app.world_mut().resource_mut::<Confirm>().ask(Asked::DeleteEntry, "Delete the map?", "", "Delete", "Keep");
    assert!(pump_until(&mut editor.app, SHOWN_WITHIN, |app| key_line(app).is_some()).is_some(), "the question never drew its key line");
    let path = editor.checkout.join(CRATE_DIR).join(WORDS_FILE);
    let shipped = std::fs::read_to_string(&path).expect("the copied words file");

    let lacking: String = shipped.lines().filter(|line| !line.trim_start().starts_with("keys_yes_or_no:")).map(|l| format!("{l}\n")).collect();
    std::fs::write(&path, &lacking).expect("a saved words file");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(seen.is_some(), "the file that lacks a required word was never refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).expect("a verdict").clone();
    let ChromeOutcome::Refused { reason, line, .. } = &latest.outcome else { panic!("refused") };
    assert!(reason.contains("confirm.keys_yes_or_no"), "the refusal names the word: {reason}");
    assert_eq!(*line, Some(2), "and the `words:` line");
    assert_eq!(latest.live_sha, sha256_hex(shipped.as_bytes()), "the words in use are the last good ones");
    assert_eq!(key_line(&mut editor.app).as_deref(), Some("Y proceeds  ·  N stops"), "the label keeps its last good words");
    assert_eq!(
        editor.app.world().resource::<ChromeFiles>().text(WORDS_FILE).expect("the table"),
        lacking,
        "the table holds the saved bytes, which the words refused"
    );

    // Putting the word back mends it.
    std::fs::write(&path, &shipped).expect("the words file put back");
    let mended = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(WORDS_FILE).is_some_and(|v| !matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(mended.is_some(), "the words file put back was never taken");
}
