//! **The issue composer is a view, and a word and a class saved in the checkout redraw it while the person's text, focus and scroll stay** (HC-36, #803;
//! `docs/design/hot-chrome.md` C4 to C8).
//!
//! The dialog is `src/views/issue_compose_panel.yaml` and its words are `src/words/issue_compose_panel.yaml`. With `DevModePlugin` on a copy of the checkout, the composer
//! is open with a title typed, a node of it holds the keyboard and the card is scrolled. One word of the words file and one class of the view file are
//! saved; within the follow sweep the dialog is a new node, its heading drawn with the saved word and its card wearing the saved class, the title field still showing the
//! typed title and the keyboard still on the node that held it, and the card scrolled where it was. A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.
//!
//! *"Live reload recreates the entire UI. If you need to preserve state or values, store them so the window restores them after recreation"* (home-still
//! `c2a8a78f9c0049c170aa21476d491a52`): the typed title is `Composer`, the editor's own, which no redraw touches; the focus and the scroll are carried by the node's `id`.

use crate::fixtures;

use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::issue_compose_panel::Composer;
use bevy_gooey::{StyleClass, TextInputValue, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, WINDOW, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW: &str = "issue_compose_panel";
const VIEW_FILE: &str = "src/views/issue_compose_panel.yaml";
const WORDS_FILE: &str = "src/words/issue_compose_panel.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it.
const SHIPPED_WORD: &str = "title: \"COMPOSE AN ISSUE\"";
const SAVED_WORD: &str = "title: \"FILE AN ISSUE\"";
const SHIPPED_HEADING: &str = "COMPOSE AN ISSUE";
const SAVED_HEADING: &str = "FILE AN ISSUE";

/// The class the agent adds to the card.
const SHIPPED_CARD: &str = "      id: card\n";
const SAVED_CARD: &str = "      id: card\n      class: chrome-gap-row\n";
const SAVED_CLASS: &str = "chrome-gap-row";

/// What the person typed into the title field.
const TYPED_TITLE: &str = "The pie opens off screen";
/// How far the card is scrolled, logical px.
const SCROLLED_PX: f32 = 40.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// **An editor whose settings name a copy of the chrome as `editor_source`**, with `DevModePlugin` when `development_mode`.
fn composer_editor(name: &str, development_mode: bool) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    Editor { app, checkout }
}

/// The node of the composer's view that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == VIEW && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Every text the composer's view draws.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == VIEW).map(|(text, _)| text.0.clone()).collect()
}

/// **The composer open with a title typed, a node holding the keyboard and its card scrolled**, and its view drawn.
fn with_the_composer_open(name: &str, development_mode: bool) -> Editor {
    let mut editor = composer_editor(name, development_mode);
    let app = &mut editor.app;
    {
        let mut composer = app.world_mut().resource_mut::<Composer>();
        composer.issue.title = TYPED_TITLE.to_owned();
        composer.weave();
        composer.open = true;
    }
    let drawn = pump_until(app, SHOWN_WITHIN, |app| node(app, "issue_title").is_some() && texts(app).iter().any(|text| text == SHIPPED_HEADING));
    assert!(drawn.is_some(), "the composer never drew its view: {:?}", texts(app));
    let title = node(app, "issue_title").expect("the title field");
    app.world_mut().resource_mut::<InputFocus>().set(title, FocusCause::Navigated);
    let card = node(app, "card").expect("the card");
    app.world_mut().entity_mut(card).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_PX)));
    settle_support::settle(app);
    editor
}

/// The card's scroll, logical px.
fn scrolled(app: &mut App) -> f32 {
    let card = node(app, "card").expect("the card");
    app.world().get::<ScrollPosition>(card).map_or(0.0, |scroll| scroll.0.y)
}

/// What the title field shows.
fn shown_title(app: &mut App) -> Option<String> {
    let title = node(app, "issue_title")?;
    app.world().get::<TextInputValue>(title).map(|value| value.0.clone())
}

/// **The `id` of the composer's node that holds the keyboard**, the nearest one at or above the focused entity, as gooey's carry finds it.
fn focused_id(app: &mut App) -> Option<String> {
    let mut at = app.world().resource::<InputFocus>().get();
    while let Some(entity) = at {
        if let Some(origin) = app.world().get::<ViewNodeOrigin>(entity).filter(|origin| origin.view == VIEW && origin.id.is_some()) {
            return origin.id.clone();
        }
        at = app.world().get::<ChildOf>(entity).map(ChildOf::parent);
    }
    None
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_issue_composer_and_keep_its_text_focus_and_scroll() {
    let mut editor = with_the_composer_open("dialogs_view_reloads_live", true);
    let card = node(&mut editor.app, "card").expect("the card");
    assert_eq!(shown_title(&mut editor.app).as_deref(), Some(TYPED_TITLE), "the title field shows what was typed before the edit");
    let before = scrolled(&mut editor.app);
    assert!(before > 0.0, "the card is scrolled before the edit: {before}");
    let held = focused_id(&mut editor.app);
    assert!(held.is_some(), "a node of the composer holds the keyboard before the edit");

    let edits = [(WORDS_FILE, SHIPPED_WORD, SAVED_WORD), (VIEW_FILE, SHIPPED_CARD, SAVED_CARD)];
    let mut saved = Vec::new();
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(&editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        let text = text.replacen(shipped, edited, 1);
        std::fs::write(file_in(&editor, file), &text).expect("a saved file");
        saved.push((file, text));
    }

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|text| text == SAVED_HEADING) && node(app, "card").is_some_and(|now| now != card));
    assert!(redrawn.is_some(), "the saved word and class never redrew the composer: {:?}", texts(&mut editor.app));
    let now = texts(&mut editor.app);
    assert!(!now.iter().any(|text| text == SHIPPED_HEADING), "the shipped word is gone from the dialog: {now:?}");

    let card = node(&mut editor.app, "card").expect("the card again");
    let class = editor.app.world().get::<StyleClass>(card).expect("the card has a class");
    assert!(class.has(SAVED_CLASS), "the card wears the saved class: {class:?}");

    // The person's place: the typed title is shown, the node that held the keyboard holds it, and the card is scrolled where it was.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| shown_title(app).as_deref() == Some(TYPED_TITLE));
    assert!(kept.is_some(), "the redrawn title field does not show what was typed: {:?}", shown_title(&mut editor.app));
    assert_eq!(editor.app.world().resource::<Composer>().issue.title, TYPED_TITLE, "the typed title is the person's, and the redraw left it");
    let focused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| focused_id(app) == held);
    assert!(focused.is_some(), "the node that held the keyboard ({held:?}) still holds it: {:?}", focused_id(&mut editor.app));
    let after = scrolled(&mut editor.app);
    assert!((after - before).abs() <= 1.0, "the card keeps its scroll: {before} before, {after} after");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, text) in &saved {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), text, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, sha256_hex(text.as_bytes()), "the verdict of {file} names the bytes in use");
    }
    settle_support::settle(&mut editor.app);
}

#[test]
fn a_release_draws_the_compiled_issue_composer_and_not_the_checkouts() {
    let mut editor = with_the_composer_open("dialogs_view_release", false);
    let card = node(&mut editor.app, "card").expect("the card");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|text| text == SAVED_HEADING) || node(app, "card") != Some(card));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|text| text == SHIPPED_HEADING), "and the dialog still says what it was compiled to say");
}
