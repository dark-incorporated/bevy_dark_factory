//! **The Map's INSPECTOR is a view, and saving its files in the checkout redraws it** (HC-19, #786, HC-20, #787; `docs/design/hot-chrome.md` C4, C5, C6, C8).
//!
//! The panel is `src/views/map.yaml`, its words are `src/words/map.yaml`, and the PLACE palette beside it is `src/views/map_palette.yaml`. In development
//! mode an agent changes one word and one class while the Map is up: within the follow sweep the panel is drawn again with the new word and the new class, and
//! the person's place in it stays, the scroll of its body and the armed piece of the palette, because gooey carries what a person entered by the node's `id`.
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::editor::{MapControlsPane, PaletteRow};
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const VIEW_FILE: &str = "src/views/map.yaml";
const WORDS_FILE: &str = "src/words/map.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it.
const SHIPPED_WORD: &str = "no_triggers: \"no triggers on this map\"";
const SAVED_WORD: &str = "no_triggers: \"no triggers here\"";
const SHIPPED_TEXT: &str = "no triggers on this map";
const SAVED_TEXT: &str = "no triggers here";

/// The class the agent changes: the readout block's rhythm, the first node of the file that has a class.
const SHIPPED_CLASS: &str = "class: chrome-gap-tight";
const SAVED_CLASS: &str = "class: chrome-gap-row";
const SHIPPED_CLASS_NAME: &str = "chrome-gap-tight";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// Where the person has scrolled the panel's body to, in logical px.
const SCROLLED_TO: f32 = 37.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The node of the INSPECTOR's view that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "map" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

fn palette_rows(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<PaletteRow>>().iter(world).collect()
}

/// Every text on screen.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<&Text>().iter(world).map(|text| text.0.clone()).collect()
}

/// **An editor on the Map**, with the panel's body and the palette's row drawn.
fn on_the_map(name: &str, development_mode: bool) -> Editor {
    let mut editor = editor(name, development_mode, None);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| !palette_rows(app).is_empty() && node(app, "readout").is_some() && node(app, "scroll").is_some());
    assert!(
        drawn.is_some(),
        "the Map never drew its panels from their views: {} palette row(s), the readout {:?}, view nodes {}",
        palette_rows(&mut editor.app).len(),
        node(&mut editor.app, "readout"),
        {
            let world = editor.app.world_mut();
            world.query::<&ViewNodeOrigin>().iter(world).filter(|origin| origin.view == "map").count()
        }
    );
    editor
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_panel_and_keep_its_place() {
    let mut editor = on_the_map("map_view_reloads_live", true);
    let (row, body, readout) = (palette_rows(&mut editor.app)[0], node(&mut editor.app, "scroll").expect("the panel's body"), node(&mut editor.app, "readout").expect("the readout"));
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the panel says `{SHIPPED_TEXT}` before the edit");
    editor.app.world_mut().entity_mut(body).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    editor.app.world_mut().entity_mut(row).insert(Selected);

    let view = std::fs::read_to_string(file_in(&editor, VIEW_FILE)).expect("the copied view file");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    assert!(view.contains(SHIPPED_CLASS), "the fixture edits the class the view holds");
    assert!(words.contains(SHIPPED_WORD), "the fixture edits the word the file holds");
    let (saved_view, saved_words) = (view.replacen(SHIPPED_CLASS, SAVED_CLASS, 1), words.replacen(SHIPPED_WORD, SAVED_WORD, 1));
    std::fs::write(file_in(&editor, VIEW_FILE), &saved_view).expect("a saved view file");
    std::fs::write(file_in(&editor, WORDS_FILE), &saved_words).expect("a saved words file");

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_TEXT) && node(app, "readout").is_some_and(|now| now != readout));
    assert!(redrawn.is_some(), "the saved word and class never redrew the panel");
    assert!(!texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "the shipped word is gone from the panel");

    let (body_now, readout_now) = (node(&mut editor.app, "scroll").expect("the body again"), node(&mut editor.app, "readout").expect("the readout again"));
    assert_ne!(readout_now, readout, "the view's nodes were drawn again");
    let class = editor.app.world().get::<StyleClass>(readout_now).expect("the readout has a class");
    assert!(class.has(SAVED_CLASS_NAME) && !class.has(SHIPPED_CLASS_NAME), "the readout wears the saved class: {class:?}");
    assert!(editor.app.world().get::<MapControlsPane>(body_now).is_some(), "the body is still the pane the keys scroll");
    assert_eq!(editor.app.world().get::<ScrollPosition>(body_now).map(|p| p.0), Some(Vec2::new(0.0, SCROLLED_TO)), "the respawn kept where the person had scrolled to");
    let armed = palette_rows(&mut editor.app).into_iter().filter(|row| editor.app.world().get::<Selected>(*row).is_some()).count();
    assert_eq!(armed, 1, "the palette still shows the one piece the person armed");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, saved) in [(VIEW_FILE, &saved_view), (WORDS_FILE, &saved_words)] {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), saved, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
}

#[test]
fn a_release_draws_the_compiled_panel_and_not_the_checkouts() {
    let mut editor = on_the_map("map_view_release", false);
    let readout = node(&mut editor.app, "readout").expect("the readout");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_TEXT) || node(app, "readout") != Some(readout));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_TEXT), "and the panel still says what it was compiled to say");
}

/// **The numbers a view states are the numbers the module names**: the receipt keeps `RECEIPT_LINES` lines whatever it holds, a review picture is
/// `REVIEW_THUMBNAIL_PX` and the armed mark's lane is `MARK_LANE_PX` body sizes wide. A view is data and a constant is code; this holds the two together.
#[test]
fn the_views_state_the_numbers_the_module_names() {
    let _ = fixtures::DEFAULT_KIT;
    let read = |file: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let inspector = read("src/views/map.yaml");
    let lines = format!("min_height: {{LinesCeil: {:?}}}", bevy_dark_factory::editor::RECEIPT_LINES);
    assert!(inspector.contains(&lines), "the receipt row is `{lines}` in map.yaml");
    let picture = bevy_dark_factory::editor::REVIEW_THUMBNAIL_PX;
    let size = format!("props: {{width: {{Px: {:?}}}, height: {{Px: {:?}}}}}", picture.x, picture.y);
    assert!(inspector.contains(&size), "a review picture is `{size}` in map.yaml");
    let palette = read("src/views/map_palette.yaml");
    let lane = bevy_dark_factory::chrome::MARK_LANE_PX / bevy_dark_factory::chrome::text::BODY.px();
    let width = format!("props: {{width: {lane:?}}}");
    assert!(palette.contains(&width), "the armed mark's lane is `{width}` in map_palette.yaml");
}
