//! **The console, the frame profile and the terminal's chrome are drawn from views, and a word or a class saved in the checkout redraws them, with the person's place kept**
//! (HC-35, #802; `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the console is open on lines the ring holds, with one of them open for reading: one word of `src/words/console.yaml` is saved with other text and the panel says
//! the new text, one class of `src/views/console.yaml` is saved as another and the panel is drawn again, a new row column under the saved class, and the open line is the one
//! that is still selected. The frame profile is redrawn the same way, and the numbers its writer keeps (the tally of the newest whole frame) are there again in the new nodes.
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts, ChromeFiles};
use bevy_dark_factory::console::{Console, ConsoleOverlay, ConsoleRow, Level};
use bevy_dark_factory::profile::{ProfileOverlay, ProfileTally, Profiler};
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const CONSOLE_WORDS: &str = "src/words/console.yaml";
const CONSOLE_VIEW: &str = "src/views/console.yaml";
const PROFILE_WORDS: &str = "src/words/profile.yaml";
const PROFILE_VIEW: &str = "src/views/profile.yaml";

/// The word the person's agent changes in the console, as the shipped file writes it and as the agent writes it.
const SHIPPED_CONSOLE_WORD: &str = "title: \"CONSOLE\"";
const SAVED_CONSOLE_WORD: &str = "title: \"THE CONSOLE\"";
const SHIPPED_CONSOLE_TITLE: &str = "CONSOLE";
const SAVED_CONSOLE_TITLE: &str = "THE CONSOLE";
/// The class the agent adds to the row column.
const SHIPPED_CONSOLE_CLASS: &str = "      id: rows\n";
const SAVED_CONSOLE_CLASS: &str = "      id: rows\n      class: chrome-gap-group\n";

/// The same two edits in the frame profile.
const SHIPPED_PROFILE_WORD: &str = "title: \"FRAME PROFILE\"";
const SAVED_PROFILE_WORD: &str = "title: \"THE FRAME PROFILE\"";
const SAVED_PROFILE_TITLE: &str = "THE FRAME PROFILE";
const SHIPPED_PROFILE_CLASS: &str = "      id: spans\n";
const SAVED_PROFILE_CLASS: &str = "      id: spans\n      class: chrome-gap-group\n";

const SAVED_CLASS_NAME: &str = "chrome-gap-group";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// Every text the view `view` draws.
fn texts_of(app: &mut App, view: &str) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == view).map(|(text, _)| text.0.clone()).collect()
}

/// The node of `view` that has `id`.
fn node(app: &mut App, view: &str, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == view && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Save `edits` of `(file, shipped, saved)` into the checkout.
fn save(editor: &Editor, edits: &[(&'static str, &str, &str)]) {
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        std::fs::write(file_in(editor, file), text.replacen(shipped, edited, 1)).expect("a saved file");
    }
}

/// **Raise a panel the way its chord does**: its box is shown.
fn raise<M: Component>(app: &mut App) {
    let world = app.world_mut();
    let boxes: Vec<Entity> = world.query_filtered::<Entity, With<M>>().iter(world).collect();
    assert!(!boxes.is_empty(), "the panel's box stands in the frame");
    for entity in boxes {
        world.get_mut::<Node>(entity).expect("a box is a node").display = Display::Flex;
    }
}

/// The rows of the console that are selected.
fn selected_rows(app: &mut App) -> Vec<u64> {
    let world = app.world_mut();
    world.query_filtered::<&ConsoleRow, With<bevy::ui::Selected>>().iter(world).map(|row| row.0).collect()
}

fn verdict_applied(editor: &Editor, file: &str) {
    let files = editor.app.world().resource::<ChromeFiles>();
    let revision = files.revision(file);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_console_and_keep_the_open_line() {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor("term_console_reloads_live", true, None);
    let sink = editor.app.world().resource::<Console>().sink().clone();
    sink.push(Level::Warn, "dark_factory::test", "a fill was refused".to_owned(), None);
    sink.push(Level::Info, "dark_factory::test", "a map was saved".to_owned(), None);
    let open = sink.read().lines().next().map(|line| line.id).expect("a line the ring holds");
    editor.app.world_mut().resource_mut::<Console>().open = Some(open);
    raise::<ConsoleOverlay>(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts_of(app, "console").iter().any(|t| t == SHIPPED_CONSOLE_TITLE) && selected_rows(app) == vec![open]);
    assert!(drawn.is_some(), "the console never drew its title and its open line from its view: {:?}", texts_of(&mut editor.app, "console"));
    let rows = node(&mut editor.app, "console", "rows").expect("the row column");

    save(&editor, &[(CONSOLE_WORDS, SHIPPED_CONSOLE_WORD, SAVED_CONSOLE_WORD), (CONSOLE_VIEW, SHIPPED_CONSOLE_CLASS, SAVED_CONSOLE_CLASS)]);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts_of(app, "console").iter().any(|t| t == SAVED_CONSOLE_TITLE) && node(app, "console", "rows").is_some_and(|now| now != rows)
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the console: {:?}", texts_of(&mut editor.app, "console"));
    assert!(!texts_of(&mut editor.app, "console").iter().any(|t| t == SHIPPED_CONSOLE_TITLE), "the shipped word is gone from the panel");
    let rows = node(&mut editor.app, "console", "rows").expect("the new row column");
    let class = editor.app.world().get::<StyleClass>(rows).expect("the column has a class");
    assert!(class.has(SAVED_CLASS_NAME), "the row column wears the saved class: {class:?}");

    // The person's place: the line they had open is the one that is open in the new rows, and the box is still up.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| selected_rows(app) == vec![open]);
    assert!(kept.is_some(), "the redrawn console lost the open line: {:?}", selected_rows(&mut editor.app));
    let world = editor.app.world_mut();
    assert!(world.query_filtered::<&Node, With<ConsoleOverlay>>().iter(world).all(|node| node.display != Display::None), "the console is still up");
    for file in [CONSOLE_WORDS, CONSOLE_VIEW] {
        verdict_applied(&editor, file);
    }
}

/// What the profile's tally says.
fn tally(app: &mut App) -> String {
    let world = app.world_mut();
    world.query_filtered::<&Text, With<ProfileTally>>().iter(world).map(|text| text.0.clone()).collect::<Vec<_>>().join("")
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_profile_and_its_writer_fills_it_again() {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor("term_profile_reloads_live", true, None);
    editor.app.world_mut().resource_mut::<Profiler>().set_recording(true);
    raise::<ProfileOverlay>(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| node(app, "profile", "spans").is_some() && tally(app).starts_with("frame "));
    assert!(drawn.is_some(), "the profile never drew from its view, or its writer never filled the tally: {:?}", texts_of(&mut editor.app, "profile"));
    let spans = node(&mut editor.app, "profile", "spans").expect("the list of spans");

    save(&editor, &[(PROFILE_WORDS, SHIPPED_PROFILE_WORD, SAVED_PROFILE_WORD), (PROFILE_VIEW, SHIPPED_PROFILE_CLASS, SAVED_PROFILE_CLASS)]);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts_of(app, "profile").iter().any(|t| t == SAVED_PROFILE_TITLE) && node(app, "profile", "spans").is_some_and(|now| now != spans)
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the profile: {:?}", texts_of(&mut editor.app, "profile"));
    let spans = node(&mut editor.app, "profile", "spans").expect("the new list");
    let class = editor.app.world().get::<StyleClass>(spans).expect("the list has a class");
    assert!(class.has(SAVED_CLASS_NAME), "the list wears the saved class: {class:?}");
    let filled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| tally(app).starts_with("frame "));
    assert!(filled.is_some(), "the new tally was never written by its writer: {:?}", tally(&mut editor.app));
    for file in [PROFILE_WORDS, PROFILE_VIEW] {
        verdict_applied(&editor, file);
    }
}

#[test]
fn a_release_draws_the_compiled_console_and_not_the_checkouts() {
    let _ = fixtures::DEFAULT_KIT;
    let mut editor = editor("term_console_release", false, None);
    raise::<ConsoleOverlay>(&mut editor.app);
    let words = std::fs::read_to_string(file_in(&editor, CONSOLE_WORDS)).expect("the copied words file");
    std::fs::write(file_in(&editor, CONSOLE_WORDS), words.replacen(SHIPPED_CONSOLE_WORD, SAVED_CONSOLE_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts_of(app, "console").iter().any(|t| t == SAVED_CONSOLE_TITLE));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts_of(&mut editor.app, "console").iter().any(|t| t == SHIPPED_CONSOLE_TITLE), "and the panel still says what it was compiled to say");
}
