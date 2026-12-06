//! **A note's pill and its card are a view, and saving the view's files in the checkout redraws them** (HC-28, #795; `docs/design/hot-chrome.md` C4 to C8).
//!
//! The pills over the map and the card that opens at one are `src/views/note_cards.yaml`; their words are `src/words/note_card.yaml`, and the
//! pill wears a class the sheet styles. In development mode an agent changes one word and one class while the card is open: within the follow
//! sweep the pill and its card are drawn again with the new word and the new class, and the person's place stays, which is that the same
//! note's card is still open, with its question still standing. A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::note_card::{NoteCard, NoteCards, NotePill, NoteQuestion};
use bevy_dark_factory::ops::{self, Applied, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/note_cards.yaml";
const WORDS_FILE: &str = "src/words/note_card.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it, and what each draws for the statement below.
const SHIPPED_WORD: &str = "statement: \"will hold: {statement}\"";
const SAVED_WORD: &str = "statement: \"must hold: {statement}\"";
const STATEMENT: &str = "the wall runs the full length of the gallery";
const SHIPPED_LINE: &str = "will hold: the wall runs the full length of the gallery";
const SAVED_LINE: &str = "must hold: the wall runs the full length of the gallery";

/// The class the agent changes: the pill's backing.
const SHIPPED_CLASS: &str = "class: chrome-float\n";
const SAVED_CLASS: &str = "class: chrome-float chrome-gap-row\n";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// The note the card is about, and the question it stands on.
const NOTE: &str = "n1";
const QUESTION: &str = "which end of the gallery does the wall start from?";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

fn run(ctx: &mut Ctx, op: &str, params: serde_json::Value) {
    match ops::dispatch(ctx, op, &params) {
        Ok(Applied::Done { .. }) => {}
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// The node of the notes' view that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "note_cards" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Every text the notes' view draws.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == "note_cards").map(|(text, _)| text.0.clone()).collect()
}

/// **An editor with one claimed note holding a statement and a question**, its card opened as the person opens it, and both drawn.
fn with_the_card_open(name: &str, development_mode: bool) -> Editor {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor(name, development_mode, None);
    let mut ctx = Ctx {
        project: Some(editor.app.world().resource::<Project>().clone()),
        open: editor.app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    };
    run(&mut ctx, "note_add", serde_json::json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}));
    run(&mut ctx, "note_send", serde_json::json!({}));
    run(&mut ctx, "note_claim", serde_json::json!({"id": NOTE, "agent": "omp", "writes": [], "statements": [STATEMENT]}));
    run(&mut ctx, "note_ask", serde_json::json!({"id": NOTE, "agent": "omp", "question": QUESTION}));
    if let Some(open) = ctx.open.take() {
        *editor.app.world_mut().resource_mut::<OpenMap>() = open;
    }
    editor.app.world_mut().resource_mut::<NoteCards>().open(NOTE);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node(app, "pill").is_some() && texts(app).iter().any(|t| t == SHIPPED_LINE));
    assert!(drawn.is_some(), "the note's pill and its card never drew from the view: {:?}", texts(&mut editor.app));
    editor
}

/// Whether the card of `NOTE` is standing, with its question drawn.
fn the_card_asks(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&NoteCard>().iter(world).any(|card| card.0 == NOTE) && world.query::<&NoteQuestion>().iter(world).any(|q| q.0 == QUESTION)
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_pill_and_keep_the_open_card() {
    let mut editor = with_the_card_open("notes_view_reloads_live", true);
    let pill = node(&mut editor.app, "pill").expect("the note's pill");
    assert!(editor.app.world().entity(pill).contains::<NotePill>(), "the pill is the note's");
    assert!(the_card_asks(&mut editor.app), "the card stands with the agent's question before the edit");

    let edits = [(VIEW_FILE, SHIPPED_CLASS, SAVED_CLASS), (WORDS_FILE, SHIPPED_WORD, SAVED_WORD)];
    let mut saved = Vec::new();
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(&editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        let text = text.replacen(shipped, edited, 1);
        std::fs::write(file_in(&editor, file), &text).expect("a saved file");
        saved.push((file, text));
    }

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_LINE) && node(app, "pill").is_some_and(|now| now != pill));
    assert!(redrawn.is_some(), "the saved word and class never redrew the pill: {:?}", texts(&mut editor.app));
    let now = texts(&mut editor.app);
    assert!(!now.iter().any(|t| t == SHIPPED_LINE), "the shipped word is gone from the card: {now:?}");

    // The person's place: the same note's card is open, and its question still stands, drawn again.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, the_card_asks);
    assert!(kept.is_some(), "the redrawn card is not the note's, asking its question");
    let pill_now = node(&mut editor.app, "pill").expect("the pill again");
    let class = editor.app.world().get::<StyleClass>(pill_now).expect("the pill has a class");
    assert!(class.has(SAVED_CLASS_NAME) && class.has("chrome-float"), "the pill wears the saved class: {class:?}");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, text) in &saved {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), text, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
    settle_support::settle(&mut editor.app);
}

#[test]
fn a_release_draws_the_compiled_card_and_not_the_checkouts() {
    let mut editor = with_the_card_open("notes_view_release", false);
    let pill = node(&mut editor.app, "pill").expect("the note's pill");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_LINE) || node(app, "pill") != Some(pill));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_LINE), "and the card still says what it was compiled to say");
}
