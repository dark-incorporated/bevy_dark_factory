//! **The Projects home is a view, and saving its files in the checkout redraws it** (HC-23, #790; `docs/design/hot-chrome.md` C4, C5, C6, C8).
//!
//! The home is `src/views/launcher.yaml` (its sidebar and page) and `src/views/launcher_home.yaml` (its pages), its words are
//! `src/words/launcher.yaml`, and the sheet's rules for its cards and pages are `src/style/editor.yaml`'s `.launcher-*`. In development mode an
//! agent changes one word and one class while the home is up: within the follow sweep the panel is drawn again with the new word and the new
//! class, and the person's place in it stays, a scroll position and a chosen card, because gooey carries what a person entered by the node's
//! `id` (and a card's by its path). A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use bevy::prelude::*;
use bevy::input_focus::InputFocus;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::launcher::{ClipboardOff, LauncherPlugin, ProjectCard};
use bevy_dark_factory::recent::RecentProjects;
use bevy_dark_factory::screen::Screen;
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, WINDOW, copy_chrome};
use crate::fixtures;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const HOME_VIEW_FILE: &str = "src/views/launcher_home.yaml";
const WORDS_FILE: &str = "src/words/launcher.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it: the sidebar's Settings button.
const SHIPPED_WORD: &str = "settings: \"Settings\"";
const SAVED_WORD: &str = "settings: \"Preferences\"";
const SHIPPED_TEXT: &str = "Settings";
const SAVED_TEXT: &str = "Preferences";

/// The class the agent changes: the gap the Projects page stands its header, filter and cards apart by.
const SHIPPED_CLASS: &str = "class: chrome-gap-group launcher-home-body";
const SAVED_CLASS: &str = "class: chrome-gap-row launcher-home-body";
const SHIPPED_CLASS_NAME: &str = "chrome-gap-group";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// Where the person has scrolled the cards to, in logical px.
const SCROLLED_TO: f32 = 37.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The node of the home's page view that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "launcher_home" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

fn cards(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<ProjectCard>>().iter(world).collect()
}

/// Every text on screen.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).map(|text| text.0.clone()).collect()
}

/// **An editor on the Projects home** whose settings name a copy of the chrome as `editor_source`, with one recent project and so one card.
fn on_the_home(name: &str, development_mode: bool) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let recent = root.join("recent.yaml");
    bevy_dark_factory::recent::record(&recent, &root).expect("the project is recorded");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    app.insert_resource(RecentProjects(recent)).insert_resource(ClipboardOff).add_plugins(LauncherPlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Launcher);
    let mut editor = Editor { app, checkout };
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| cards(app).len() == 1 && node(app, "grid_scroll").is_some());
    assert!(drawn.is_some(), "the Projects home never drew its card from its view: {} card(s), the cards' scroll {:?}", cards(&mut editor.app).len(), node(&mut editor.app, "grid_scroll"));
    editor
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_home_and_keep_its_place() {
    let mut editor = on_the_home("home_view_reloads_live", true);
    let (card, scroll) = (cards(&mut editor.app)[0], node(&mut editor.app, "grid_scroll").expect("the cards' scroll"));
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the sidebar says `{SHIPPED_TEXT}` before the edit");
    editor.app.world_mut().entity_mut(scroll).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    // **The person chose the card by focusing it**: the home marks the card with input focus or the pointer as selected (`launcher::mark_the_focus`), so focus is the state a respawn must carry.
    editor.app.world_mut().resource_mut::<InputFocus>().set(card, bevy::input_focus::FocusCause::Navigated);
    editor.app.update();
    assert!(editor.app.world().get::<Selected>(card).is_some(), "the focused card is marked before the edit");

    let view = std::fs::read_to_string(file_in(&editor, HOME_VIEW_FILE)).expect("the copied view file");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the view holds");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds");
    let (saved_view, saved_words) = (view.replacen(SHIPPED_CLASS, SAVED_CLASS, 1), words.replacen(SHIPPED_WORD, SAVED_WORD, 1));
    std::fs::write(file_in(&editor, HOME_VIEW_FILE), &saved_view).expect("a saved view file");
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts(app).iter().any(|t| t == SAVED_TEXT) && node(app, "grid_scroll").is_some_and(|now| now != scroll) && cards(app).len() == 1
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the home");
    assert!(!texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the shipped word is gone from the home");

    let (card_now, scroll_now) = (cards(&mut editor.app)[0], node(&mut editor.app, "grid_scroll").expect("the cards' scroll again"));
    assert_ne!(scroll_now, scroll, "the view's nodes were drawn again");
    let body = node(&mut editor.app, "projects_body").expect("the Projects page's body");
    let class = editor.app.world().get::<StyleClass>(body).expect("the body has a class");
    assert!(class.has(SAVED_CLASS_NAME) && !class.has(SHIPPED_CLASS_NAME), "the body wears the saved class: {class:?}");
    assert_eq!(editor.app.world().get::<ScrollPosition>(scroll_now).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the respawn kept where the person had scrolled to");
    for _ in 0..3 {
        editor.app.update();
    }
    assert_eq!(editor.app.world().resource::<InputFocus>().get(), Some(card_now), "the respawn kept focus on the card the person had chosen");
    assert!(editor.app.world().get::<Selected>(card_now).is_some(), "the respawn kept the card the person had chosen");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(HOME_VIEW_FILE, &saved_view), (WORDS_FILE, &saved_words)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), saved, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
}

#[test]
fn a_release_draws_the_compiled_home_and_not_the_checkouts() {
    let mut editor = on_the_home("home_view_release", false);
    let scroll = node(&mut editor.app, "grid_scroll").expect("the cards' scroll");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_TEXT) || node(app, "grid_scroll") != Some(scroll));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "and the home still says what it was compiled to say");
}
