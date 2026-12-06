//! **The menu bar, the toolbar and the one line keep their words and the Art control live** (HC-27, #794; `docs/design/hot-chrome.md` C3 to C8).
//!
//! The menu bar and the toolbar are host widgets that read the words once, when they are built, and a live edit of `src/views/one_line.yaml` respawns the line's
//! row with the Art control on it. In development mode:
//!
//! - an agent saves a word in `src/words/menu_bar.yaml`, `src/words/toolbar.yaml` or `src/words/commands.yaml`: within the follow sweep the menu row and the
//!   toolbar tooltip say it, and they are the same nodes they were (an open menu is not drawn again, so it is not closed);
//! - an agent saves a class in `src/views/one_line.yaml` while the bands are folded: the line is drawn again and the Art control is still a child of its row.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::menu_bar::LineTitle;
use bevy_dark_factory::one_line::OneLine;
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_dark_factory::toolbar::ToolbarCommand;
use bevy_gooey::{MenuTitle, Role, StyleClass, Tooltip};

use crate::chrome_checkout_support::{Editor, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const MENU_WORDS_FILE: &str = "src/words/menu_bar.yaml";
const TOOLBAR_WORDS_FILE: &str = "src/words/toolbar.yaml";
const COMMAND_WORDS_FILE: &str = "src/words/commands.yaml";
const VIEW_FILE: &str = "src/views/one_line.yaml";

/// The words an agent changes, as the shipped files write them and as the agent writes them.
const SHIPPED_TICK: &str = "show_statistics: \"Show statistics\"";
const SAVED_TICK: &str = "show_statistics: \"Show the counters\"";
const SAVED_TICK_WORDS: &str = "Show the counters";
const SHIPPED_PLACE: &str = "place_title: \"Place pieces\"";
const SAVED_PLACE: &str = "place_title: \"Put pieces down\"";
const SAVED_PLACE_WORDS: &str = "Put pieces down";
const SHIPPED_SAVE: &str = "file.save: \"Save\"";
const SAVED_SAVE: &str = "file.save: \"Save this map\"";
const SAVED_SAVE_WORDS: &str = "Save this map";
const SHIPPED_LINE_TIP: &str = "line_tip: \"Every menu: File, Edit, View, Map and the rest\"";
const SAVED_LINE_TIP: &str = "line_tip: \"All the menus\"";
const SAVED_LINE_TIP_WORDS: &str = "All the menus";

const SHIPPED_CLASS: &str = "class: chrome-bar one-line-row";
const SAVED_CLASS: &str = "class: chrome-bar one-line-row chrome-gap-row";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// The piece the map holds.
const PIECE: &str = "site/wall";

fn editor(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor(PIECE, "alpha").place(PIECE, (1.0, 1.0)).build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    settle_support::settle(&mut app);
    Editor { app, checkout }
}

/// Save `file` in the checkout with `shipped` written as `saved`.
fn save(editor: &Editor, file: &str, shipped: &str, saved: &str) {
    let path = editor.checkout.join(CRATE_DIR).join(file);
    let text = std::fs::read_to_string(&path).expect("the copied file");
    assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
    std::fs::write(&path, text.replacen(shipped, saved, 1)).expect("a saved file");
}

fn one<T: Component>(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<Entity, With<T>>();
    let mut all = found.iter(world);
    let first = all.next()?;
    all.next().is_none().then_some(first)
}

/// Every menu row that says `words`.
fn menu_rows(app: &mut App, words: &str) -> Vec<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &Text, &Role)>().iter(world).filter(|(_, text, role)| text.0 == words && matches!(role, Role::MenuText)).map(|(e, ..)| e).collect()
}

/// Every tooltip that says `words`, with its widget.
fn tooltips(app: &mut App, words: &str) -> Vec<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &Tooltip)>().iter(world).filter(|(_, tip)| tip.text == words).map(|(e, _)| e).collect()
}

/// A toolbar button's tooltip.
fn button_tooltip(app: &mut App, command: &str) -> Option<String> {
    let world = app.world_mut();
    world.query::<(&ToolbarCommand, &Tooltip)>().iter(world).find(|(button, _)| button.0 == command).map(|(_, tip)| tip.text.clone())
}

#[test]
fn a_word_saved_in_the_checkout_redraws_a_menu_row_and_a_toolbar_tooltip_in_place() {
    let mut editor = editor("shell_bars_keep_words_live");
    let titles_before = editor.app.world_mut().query_filtered::<Entity, With<MenuTitle>>().iter(editor.app.world()).count();
    assert!(titles_before > 0, "the menu bar stands with its titles");
    let tick = menu_rows(&mut editor.app, "Show statistics");
    assert_eq!(tick.len(), 1, "the View menu's Show statistics tick is drawn once");
    assert_eq!(button_tooltip(&mut editor.app, "file.save").as_deref(), Some("Save"), "the toolbar's Save button says what the words file says");
    assert_eq!(tooltips(&mut editor.app, "Place pieces").len(), 1, "the Place option says what toolbar.yaml says");

    save(&editor, MENU_WORDS_FILE, SHIPPED_TICK, SAVED_TICK);
    save(&editor, TOOLBAR_WORDS_FILE, SHIPPED_PLACE, SAVED_PLACE);
    save(&editor, COMMAND_WORDS_FILE, SHIPPED_SAVE, SAVED_SAVE);

    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        menu_rows(app, SAVED_TICK_WORDS).len() == 1
            && menu_rows(app, SAVED_SAVE_WORDS).len() == 1
            && tooltips(app, SAVED_PLACE_WORDS).len() == 1
            && button_tooltip(app, "file.save").as_deref() == Some(SAVED_SAVE_WORDS)
    });
    assert!(
        drawn.is_some(),
        "the saved words never reached the bars: tick {:?}, save row {:?}, place {:?}, save button {:?}",
        menu_rows(&mut editor.app, SAVED_TICK_WORDS),
        menu_rows(&mut editor.app, SAVED_SAVE_WORDS),
        tooltips(&mut editor.app, SAVED_PLACE_WORDS),
        button_tooltip(&mut editor.app, "file.save"),
    );
    // **The same rows and the same buttons**: nothing was drawn again, so a menu a person has open stays open.
    assert!(menu_rows(&mut editor.app, "Show statistics").is_empty(), "the old word is gone");
    assert_eq!(menu_rows(&mut editor.app, SAVED_TICK_WORDS), tick, "the tick row is the node it was");
    let titles_after = editor.app.world_mut().query_filtered::<Entity, With<MenuTitle>>().iter(editor.app.world()).count();
    assert_eq!(titles_after, titles_before, "no title was drawn again");
}

#[test]
fn a_word_saved_in_the_checkout_redraws_the_lines_menu_tip() {
    let mut editor = editor("shell_bars_keep_line_tip_live");
    editor.app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle_support::settle(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| one::<LineTitle>(app).is_some());
    assert!(drawn.is_some(), "the folded bands never drew the line's menu");
    let title = one::<LineTitle>(&mut editor.app).expect("the line's one title");

    save(&editor, MENU_WORDS_FILE, SHIPPED_LINE_TIP, SAVED_LINE_TIP);
    let said = pump_until(&mut editor.app, SHOWN_WITHIN, |app| app.world().get::<Tooltip>(title).is_some_and(|tip| tip.text == SAVED_LINE_TIP_WORDS));
    assert!(said.is_some(), "the saved tip never reached the line's title: {:?}", editor.app.world().get::<Tooltip>(title).map(|tip| tip.text.clone()));
    assert_eq!(one::<LineTitle>(&mut editor.app), Some(title), "the title is the node it was");
}

#[test]
fn a_class_saved_in_the_checkout_keeps_the_art_control_on_the_redrawn_line() {
    let mut editor = editor("shell_bars_keep_art_live");
    editor.app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle_support::settle(&mut editor.app);
    let on_the_line = |app: &mut App| {
        let (line, art) = (one::<OneLine>(app)?, one::<ArtShare>(app)?);
        (app.world().get::<ChildOf>(art).map(ChildOf::parent) == Some(line)).then_some((line, art))
    };
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| on_the_line(app).is_some());
    assert!(drawn.is_some(), "the folded bands never put the Art control on the line");
    let (line, _) = on_the_line(&mut editor.app).expect("the line and its control");

    save(&editor, VIEW_FILE, SHIPPED_CLASS, SAVED_CLASS);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| one::<OneLine>(app).is_some_and(|now| now != line && app.world().get::<StyleClass>(now).is_some_and(|c| c.has(SAVED_CLASS_NAME))));
    assert!(redrawn.is_some(), "the saved class never redrew the line");

    // **The control is on the redrawn row** in the frame after the row is drawn, not when the editor's frame is next built.
    let kept = pump_until(&mut editor.app, crate::index_waits::AFTER_AN_UNRELATED_CHANGE, |app| on_the_line(app).is_some_and(|(now, _)| now != line));
    assert!(kept.is_some(), "the redrawn line has no Art control");
}
