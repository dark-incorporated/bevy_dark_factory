//! **A view with a letter in a literal is refused, at its line, and the panel keeps the last good view** (HC-09, #776;
//! `docs/design/hot-chrome.md` C4 (a)).
//!
//! A view holds no literal text: a node's `text` is a `!Word`, `!Bind`, `!Format` or `!Glyph`, and a glyph is at most two
//! characters with no letter in it, so the interface's wording stays in the words files where every word is one change. The pilot
//! view is saved with a `!Glyph "Reload"` for a line's text: the verdict is a refusal that names that line and says why, the status
//! line carries it, the panel goes on drawing the old view, and a later good save is applied.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeFiles, ChromeOutcome, ChromeVerdicts, CRATE_DIR};
use bevy_dark_factory::editor::{EditorState, ReloadList};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const VIEW_FILE: &str = "src/views/reload.yaml";
const SHIPPED_TEXT: &str = "text: !Bind item.text";
const LETTERS: &str = "text: !Glyph \"Reload\"";
const NO_LETTER: &str = "text: !Glyph \"▸\"";

fn view_in(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(VIEW_FILE)
}

fn list(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<ReloadList>>().single(world).ok()
}

fn lines(app: &mut App, list: Entity) -> Vec<String> {
    let world = app.world_mut();
    let mut texts = world.query::<(&Text, &ChildOf)>();
    texts.iter(world).filter(|(_, parent)| parent.parent() == list).map(|(text, _)| text.0.clone()).collect()
}

fn latest_refusal(app: &App) -> Option<(Option<usize>, String)> {
    match &app.world().resource::<ChromeVerdicts>().latest(VIEW_FILE)?.outcome {
        ChromeOutcome::Refused { reason, line, .. } => Some((*line, reason.clone())),
        _ => None,
    }
}

#[test]
fn a_view_with_a_letter_in_a_literal_is_refused() {
    let mut editor = editor("view_letter_literal", true, None);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|list| !lines(app, list).is_empty()));
    assert!(first.is_some(), "the reload panel never drew a line from its view");
    let before = list(&mut editor.app).expect("the panel's list");
    let shipped_lines = lines(&mut editor.app, before);

    let shipped = std::fs::read_to_string(view_in(&editor)).expect("the copied view file");
    assert!(shipped.contains(SHIPPED_TEXT), "the fixture edits the text the file holds: {shipped}");
    let saved = shipped.replace(SHIPPED_TEXT, LETTERS);
    let literal_line = saved.lines().position(|line| line.contains(LETTERS)).expect("the literal is in the saved file") + 1;
    std::fs::write(view_in(&editor), &saved).expect("a saved view file");

    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| latest_refusal(app).is_some());
    assert!(refused.is_some(), "the view with a letter in a literal was never refused");
    let (line, reason) = latest_refusal(&editor.app).expect("a refusal");
    assert_eq!(line, Some(literal_line), "the refusal names the line of the literal: {reason}");
    assert!(reason.contains("literal text") && reason.contains("Reload"), "the refusal says what is wrong with it: {reason}");
    let state = editor.app.world().resource::<EditorState>();
    let said: Vec<String> = state.status.problems().iter().map(|p| p.text.clone()).collect();
    assert!(said.iter().any(|text| text.contains(&format!("{VIEW_FILE}:{literal_line} refused"))), "the status line says it: {said:?}");

    // The last good view is the one in use: no respawn, the same lines.
    for _ in 0..30 {
        editor.app.update();
    }
    assert_eq!(list(&mut editor.app), Some(before), "a refused view leaves the panel as it was");
    assert_eq!(lines(&mut editor.app, before), shipped_lines, "and says what it said");
    let files = editor.app.world().resource::<ChromeFiles>();
    let verdict = editor.app.world().resource::<ChromeVerdicts>().latest(VIEW_FILE).expect("a verdict").clone();
    assert_eq!(verdict.live_sha, bevy_dark_factory::chrome_files::sha256_hex(shipped.as_bytes()), "the verdict names the view still in use, not the refused one");
    assert_eq!(files.text(VIEW_FILE).expect("the view file"), saved, "the table holds what was saved");
}

#[test]
fn a_glyph_with_no_letter_is_a_glyph_and_is_applied() {
    let mut editor = editor("view_glyph_no_letter", true, None);
    let first = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|list| !lines(app, list).is_empty()));
    assert!(first.is_some(), "the reload panel never drew a line from its view");
    let before = list(&mut editor.app).expect("the panel's list");
    let shipped = std::fs::read_to_string(view_in(&editor)).expect("the copied view file");
    std::fs::write(view_in(&editor), shipped.replace(SHIPPED_TEXT, NO_LETTER)).expect("a saved view file");
    let respawned = pump_until(&mut editor.app, SHOWN_WITHIN, |app| list(app).is_some_and(|now| now != before));
    assert!(respawned.is_some(), "a glyph with no letter in it was refused: {:?}", latest_refusal(&editor.app));
    let after = list(&mut editor.app).expect("the list");
    assert!(lines(&mut editor.app, after).iter().all(|line| line == "▸"), "every line is the glyph the view says");
}
