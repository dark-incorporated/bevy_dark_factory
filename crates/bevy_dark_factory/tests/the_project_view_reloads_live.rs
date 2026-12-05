//! **The project page is a view, and saving its files in the checkout redraws it** (HC-22, #789; `docs/design/hot-chrome.md` C4, C5, C6, C8).
//!
//! The Project workspace's page is `src/views/project_page.yaml`, its words are `src/words/project_page.yaml`, and the sheet's rules for
//! its blocks, cards and lines are `src/style/editor.yaml`'s `.project-page-*`. In development mode an agent changes one word and one class
//! while the page is up: within the follow sweep the panel is drawn again with the new word and the new class, and the person's place in it
//! stays, a scroll position and a chosen card, because gooey carries what a person entered by the node's `id` (and a card's by its map's name).
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::project_page::MapCard;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/project_page.yaml";
const WORDS_FILE: &str = "src/words/project_page.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it.
const SHIPPED_WORD: &str = "new_map: \"+ New map\"";
const SAVED_WORD: &str = "new_map: \"+ Add a map\"";
const SHIPPED_TEXT: &str = "+ New map";
const SAVED_TEXT: &str = "+ Add a map";

/// The class the agent changes: the kits' list, which the shipped view stands a tight step apart. The first of two nodes that carry the string.
const SHIPPED_CLASS: &str = "class: chrome-gap-tight project-page-block";
const SAVED_CLASS: &str = "class: chrome-gap-row project-page-block";
const SHIPPED_CLASS_NAME: &str = "chrome-gap-tight";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// Where the person has scrolled the kits' list to, in logical px.
const SCROLLED_TO: f32 = 37.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The node of the page's view that has `id`, once the view is drawn (the first of them: a node in a `for` is drawn once per item).
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "project_page" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

fn cards(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<MapCard>>().iter(world).collect()
}

/// Every text on screen.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).map(|text| text.0.clone()).collect()
}

/// **An editor on the Project workspace**, with the page's card drawn.
fn on_the_page(name: &str, development_mode: bool) -> Editor {
    let mut editor = editor(name, development_mode, None);
    bevy_dark_factory::screen::cross(editor.app.world_mut(), Workspace::Project).expect("the editor switches to the Project workspace");
    settle_support::settle(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| cards(app).len() == 1 && node(app, "kit_list").is_some());
    assert!(drawn.is_some(), "the Project workspace never drew its page's card from its view: {} card(s), the kits' list {:?}, view nodes {}", cards(&mut editor.app).len(), node(&mut editor.app, "kit_list"), {
        let world = editor.app.world_mut();
        world.query::<&ViewNodeOrigin>().iter(world).filter(|origin| origin.view == "project_page").count()
    });
    editor
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_page_and_keep_its_place() {
    let mut editor = on_the_page("project_view_reloads_live", true);
    let (card, kits) = (cards(&mut editor.app)[0], node(&mut editor.app, "kit_list").expect("the kits' list"));
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the page says `{SHIPPED_TEXT}` before the edit");
    editor.app.world_mut().entity_mut(kits).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    editor.app.world_mut().entity_mut(card).insert(Selected);

    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the view holds");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds");
    let (saved_view, saved_words) = (view.replacen(SHIPPED_CLASS, SAVED_CLASS, 1), words.replacen(SHIPPED_WORD, SAVED_WORD, 1));
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts(app).iter().any(|t| t == SAVED_TEXT) && node(app, "kit_list").is_some_and(|now| now != kits) && cards(app).len() == 1
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the page");
    assert!(!texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the shipped word is gone from the page");

    let (card_now, kits_now) = (cards(&mut editor.app)[0], node(&mut editor.app, "kit_list").expect("the kits' list again"));
    assert_ne!(kits_now, kits, "the view's nodes were drawn again");
    let class = editor.app.world().get::<StyleClass>(kits_now).expect("the list has a class");
    assert!(class.has(SAVED_CLASS_NAME) && !class.has(SHIPPED_CLASS_NAME), "the list wears the saved class: {class:?}");
    assert_eq!(editor.app.world().get::<ScrollPosition>(kits_now).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the respawn kept where the person had scrolled to");
    assert!(editor.app.world().get::<Selected>(card_now).is_some(), "the respawn kept the card the person had chosen");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(VIEW_FILE, &saved_view), (WORDS_FILE, &saved_words)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), saved, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
}

#[test]
fn a_release_draws_the_compiled_page_and_not_the_checkouts() {
    let mut editor = on_the_page("project_view_release", false);
    let kits = node(&mut editor.app, "kit_list").expect("the kits' list");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_TEXT) || node(app, "kit_list") != Some(kits));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "and the page still says what it was compiled to say");
}

/// **The numbers a view states are the numbers the module names**: the guide's text area is `GUIDE_ROWS` tall and the configuration card is
/// `DIALOG_CARD_TEXT_SIZES` wide, and the module decides what fits from them. A view is data and a constant is code; this holds the two together.
#[test]
fn the_views_state_the_numbers_the_module_names() {
    let _ = fixtures::DEFAULT_KIT;
    let read = |file: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let page = read("src/views/project_page.yaml");
    let rows = format!("props: {{rows: {}}}", bevy_dark_factory::project_page::GUIDE_ROWS);
    assert!(page.contains(&rows), "the guide's text area is `{rows}` in project_page.yaml");
    let config = read("src/views/project_config.yaml");
    let width = format!("props: {{width: {{Text: {:?}}}}}", bevy_dark_factory::launcher::DIALOG_CARD_TEXT_SIZES);
    assert!(config.contains(&width), "the configuration card is `{width}` in project_config.yaml");
}
