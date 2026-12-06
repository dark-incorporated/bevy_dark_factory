//! **The Projects home is a view, and saving its files in the checkout redraws it** (HC-23, #790; `docs/design/hot-chrome.md` C4, C5, C6, C8).
//!
//! The home is `src/views/launcher.yaml` (its sidebar and page) and `src/views/launcher_home.yaml` (its pages), its words are
//! `src/words/launcher.yaml`, and the sheet's rules for its cards and pages are `src/style/editor.yaml`'s `.launcher-*`. In development mode an
//! agent changes one word and one class while the home is up: within the follow sweep the panel is drawn again with the new word and the new
//! class, and the person's place in it stays, a scroll position and a chosen card, because gooey carries what a person entered by the node's
//! `id` (and a card's by its path). A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.
//!
//! **The loading screen is the same** (HC-24, #791): its report card is `src/views/loading.yaml` with its words in `src/words/loading.yaml`, and a word saved while a
//! project that did not open is on screen draws the card again, with the reason and the way back still held (`LoadFailed` is the host's, not the view's).

use bevy::prelude::*;
use bevy::input_focus::InputFocus;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::launcher::{ClipboardOff, LauncherPlugin, ProjectCard};
use bevy_dark_factory::loading::{LoadFailed, LoadRequest, LoadingPlugin};
use bevy_dark_factory::recent::RecentProjects;
use bevy_dark_factory::screen::Screen;
use bevy_dark_factory::update::{Offer, UpdateState, Updater};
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
    node_of(app, "launcher_home", id)
}

/// The node of the view `view` that has `id`, once the view is drawn.
fn node_of(app: &mut App, view: &str, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == view && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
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

const LOADING_WORDS_FILE: &str = "src/words/loading.yaml";
const SHIPPED_BACK_WORD: &str = "back: \"Back\"";
const SAVED_BACK_WORD: &str = "back: \"Return\"";
const SHIPPED_BACK_TEXT: &str = "Back";
const SAVED_BACK_TEXT: &str = "Return";

/// **An editor whose open of a project that is not there was refused**, its loading screen showing the reason and the way back, with the checkout in development mode.
fn on_a_refused_open(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    let nowhere = root.join("no_such_project");
    app.insert_resource(ClipboardOff).add_plugins((LauncherPlugin, LoadingPlugin)).insert_resource(LoadRequest(vec![nowhere.to_string_lossy().into_owned(), "--door".to_owned(), "kit".to_owned()]));
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    app.finish();
    app.cleanup();
    app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Loading);
    let mut editor = Editor { app, checkout };
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| app.world().get_resource::<LoadFailed>().is_some() && node_of(app, "loading", "back").is_some());
    assert!(drawn.is_some(), "the loading screen never drew the refusal and its way back: back {:?}", node_of(&mut editor.app, "loading", "back"));
    editor
}

#[test]
fn a_word_saved_in_the_checkout_redraws_the_loading_screens_report_and_keeps_the_refusal() {
    let mut editor = on_a_refused_open("loading_view_reloads_live");
    let back = node_of(&mut editor.app, "loading", "back").expect("the way back");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_BACK_TEXT), "the card says `{SHIPPED_BACK_TEXT}` before the edit");
    let why = editor.app.world().resource::<LoadFailed>().0.clone();
    assert!(texts(&mut editor.app).contains(&why), "the card says why the project did not open");
    editor.app.world_mut().resource_mut::<InputFocus>().set(back, bevy::input_focus::FocusCause::Navigated);
    editor.app.update();

    let words = std::fs::read_to_string(file_in(&editor, LOADING_WORDS_FILE)).expect("the copied words file");
    assert!(words.contains(SHIPPED_BACK_WORD), "the fixture edits the word the file holds");
    let saved = words.replacen(SHIPPED_BACK_WORD, SAVED_BACK_WORD, 1);
    std::fs::write(file_in(&editor, LOADING_WORDS_FILE), &saved).expect("a saved words file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_BACK_TEXT));
    assert!(redrawn.is_some(), "the saved word never redrew the loading screen");
    assert!(!texts(&mut editor.app).iter().any(|t| t == SHIPPED_BACK_TEXT), "the shipped word is gone from the card");
    assert!(texts(&mut editor.app).contains(&why), "the reason is still on the card: it is the host's, not the view's");
    assert_eq!(editor.app.world().resource::<LoadFailed>().0, why, "and the refusal is still held");
    let back_now = node_of(&mut editor.app, "loading", "back").expect("the way back again");
    for _ in 0..3 {
        editor.app.update();
    }
    assert_eq!(editor.app.world().resource::<InputFocus>().get(), Some(back_now), "the redraw kept focus on the way back");

    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(LOADING_WORDS_FILE);
    assert_eq!(files.text(LOADING_WORDS_FILE).expect("the chrome file"), &saved, "the table holds what was saved");
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(LOADING_WORDS_FILE, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the words file is applied");

    bevy_gooey::testing::click(&mut editor.app, back_now);
    for _ in 0..4 {
        editor.app.update();
    }
    assert_eq!(*editor.app.world().resource::<State<Screen>>().get(), Screen::Launcher, "and the way back, now worded anew, goes back");
}

const UPDATE_VIEW_FILE: &str = "src/views/update_chrome.yaml";
const SHIPPED_UPDATE_CLASS: &str = "class: chrome-update-row";
const SAVED_UPDATE_CLASS: &str = "class: chrome-gap-row";

/// **An editor with an update on offer**, its checkout in development mode: the chrome bar shows the update button.
fn with_an_update_on_offer(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    let mut updater = Updater::new("http://127.0.0.1:9/none".into(), "/nonexistent/Dark Factory.app".into());
    updater.state = UpdateState::Available(Offer {
        version: semver::Version::new(9, 9, 9),
        zip_url: "http://127.0.0.1:9/zip".into(),
        sums_url: "http://127.0.0.1:9/sums".into(),
    });
    updater.blocked = None;
    app.insert_resource(updater);
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    let mut editor = Editor { app, checkout };
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node_of(app, "update_chrome", "controls").is_some() && node_of(app, "update_chrome", "update").is_some());
    assert!(drawn.is_some(), "the chrome bar never drew the update's controls from their view");
    editor
}

#[test]
fn a_class_saved_in_the_checkout_redraws_the_chrome_bars_update_controls_and_the_button_still_works() {
    let mut editor = with_an_update_on_offer("update_chrome_reloads_live");
    let controls = node_of(&mut editor.app, "update_chrome", "controls").expect("the controls");
    assert!(texts(&mut editor.app).iter().any(|t| t == "Update to v9.9.9"), "the button names the version on offer");
    let view = std::fs::read_to_string(file_in(&editor, UPDATE_VIEW_FILE)).expect("the copied view file");
    assert!(view.contains(SHIPPED_UPDATE_CLASS), "the fixture edits the class the view holds");
    std::fs::write(file_in(&editor, UPDATE_VIEW_FILE), view.replacen(SHIPPED_UPDATE_CLASS, SAVED_UPDATE_CLASS, 1)).expect("a saved view file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node_of(app, "update_chrome", "controls").is_some_and(|now| now != controls));
    assert!(redrawn.is_some(), "the saved class never redrew the update controls");
    let now = node_of(&mut editor.app, "update_chrome", "controls").expect("the controls again");
    let class = editor.app.world().get::<StyleClass>(now).expect("the controls wear a class");
    assert!(class.has("chrome-gap-row") && !class.has("chrome-update-row"), "the controls wear the saved class: {class:?}");
    let buttons = editor.app.world_mut().query_filtered::<Entity, With<bevy_dark_factory::update::UpdateButton>>().iter(editor.app.world()).count();
    assert_eq!(buttons, 1, "one update button, the redraw's");
    assert!(texts(&mut editor.app).iter().any(|t| t == "Update to v9.9.9"), "and it still names the version on offer, which is the updater's and not the view's");
}
