//! **The one line and the menu bar are views, and saving their files in the checkout redraws them** (HC-27, #794; `docs/design/hot-chrome.md` C3 to C8).
//!
//! The line the bands fold into is `src/views/one_line.yaml`, the full menu bar `src/views/menu_bar.yaml`. In development mode an agent changes one class in the line's file
//! while the bands are folded: within the follow sweep the line is drawn again with the new class, its menu is the line's first child again, and the
//! person's place stays: the line still says the project's name.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::menu_bar::LineMenu;
use bevy_dark_factory::one_line::{LineWords, OneLine};
use bevy_dark_factory::shell_view::ShellView;
use bevy_gooey::StyleClass;

use crate::chrome_checkout_support::{Editor, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/one_line.yaml";

/// The class the agent adds to the line's row, as the shipped file writes it and as the agent writes it.
const SHIPPED_CLASS: &str = "class: chrome-bar one-line-row";
const SAVED_CLASS: &str = "class: chrome-bar one-line-row chrome-gap-row";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// The piece the map holds and the person selects.
const PIECE: &str = "site/wall";

fn one<T: Component>(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<Entity, With<T>>();
    let mut all = found.iter(world);
    let first = all.next()?;
    all.next().is_none().then_some(first)
}

fn said(app: &mut App, which: LineWords) -> String {
    let world = app.world_mut();
    world.query::<(&LineWords, &Text)>().iter(world).find(|(w, _)| **w == which).map(|(_, text)| text.0.clone()).unwrap_or_default()
}

#[test]
fn a_class_saved_in_the_checkout_redraws_the_line_and_keeps_its_place() {
    let root = fixtures::Fixture::new(&format!("shell_bars_reload_live_{}", std::process::id())).descriptor(PIECE, "alpha").place(PIECE, (1.0, 1.0)).build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    settle_support::settle(&mut app);
    let mut editor = Editor { app, checkout };

    editor.app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle_support::settle(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| one::<OneLine>(app).is_some() && one::<LineMenu>(app).is_some());
    assert!(drawn.is_some(), "the folded bands never drew the line from its view");
    let line = one::<OneLine>(&mut editor.app).expect("the line");
    let project = said(&mut editor.app, LineWords::Project);
    assert!(!project.is_empty(), "the line says the project's name");

    let file = editor.checkout.join(CRATE_DIR).join(VIEW_FILE);
    let text = std::fs::read_to_string(&file).expect("the copied file");
    assert!(text.contains(SHIPPED_CLASS), "{VIEW_FILE} holds what the fixture edits: {SHIPPED_CLASS:?}");
    std::fs::write(&file, text.replacen(SHIPPED_CLASS, SAVED_CLASS, 1)).expect("a saved file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| one::<OneLine>(app).is_some_and(|now| now != line && app.world().get::<StyleClass>(now).is_some_and(|c| c.has(SAVED_CLASS_NAME))));
    assert!(redrawn.is_some(), "the saved class never redrew the line");

    // The person's place is where they left it, and the line is whole.
    let shown = pump_until(&mut editor.app, SHOWN_WITHIN, |app| said(app, LineWords::Project) == project);
    assert!(shown.is_some(), "the redrawn line says the project's name again");
    let line = one::<OneLine>(&mut editor.app).expect("the line again");
    let menu = one::<LineMenu>(&mut editor.app).expect("one menu on the redrawn line");
    let kids: Vec<Entity> = editor.app.world().get::<Children>(line).map(|k| k.to_vec()).unwrap_or_default();
    assert_eq!(kids.first(), Some(&menu), "the menu is the redrawn line's first child");
}
