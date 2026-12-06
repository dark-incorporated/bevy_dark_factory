//! **The console, the frame profile and the terminal's chrome are drawn from views, and a word or a class saved in the checkout redraws them, with the person's place kept**
//! (HC-35, #802; `docs/design/hot-chrome.md` C4, C5).
//!
//! In development mode the console is open on lines the ring holds, with one of them open for reading: one word of `src/words/console.yaml` is saved with other text and the panel says
//! the new text, one class of `src/views/console.yaml` is saved as another and the panel is drawn again, a new row column under the saved class, and the open line is the one
//! that is still selected. The frame profile is redrawn the same way, and the numbers its writer keeps (the tally of the newest whole frame) are there again in the new nodes.
//! The terminal's pane (`src/views/terminal_pane.yaml`) is drawn again with a shell running in it, and what the person had done there (the lines they selected and how far they had
//! scrolled back) is the emulator's, so it is still there, drawn again in the new grid. A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts, ChromeFiles};
use bevy_dark_factory::console::{Console, ConsoleOverlay, ConsoleRow, Level};
use bevy_dark_factory::profile::{ProfileOverlay, ProfileTally, Profiler};
use bevy_dark_factory::terminal::Terminal;
use bevy_dark_factory::terminal_pane::{TerminalBody, TerminalRow};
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

/// The same two edits in the terminal's pane.
const PANE_WORDS: &str = "src/words/terminal_pane.yaml";
const PANE_VIEW: &str = "src/views/terminal_pane.yaml";
const SHIPPED_PANE_WORD: &str = "title: \"Terminal\"";
const SAVED_PANE_WORD: &str = "title: \"THE TERMINAL\"";
const SHIPPED_PANE_TITLE: &str = "Terminal";
const SAVED_PANE_TITLE: &str = "THE TERMINAL";
const SHIPPED_PANE_CLASS: &str = "          class: terminal-pane-tabs\n";
const SAVED_PANE_CLASS: &str = "          class: terminal-pane-tabs chrome-gap-group\n";

const SAVED_CLASS_NAME: &str = "chrome-gap-group";

/// **`SHELL` is process-wide**, so the tests of one process that set it take turns.
static SHELL_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct PosixShell(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

/// How many times the test waits for the shell's first prompt, and for it to go quiet, and the pause between two looks.
const PROMPT_TRIES: usize = 80;
const QUIET_CHECKS: usize = 6;
const CHECK_GAP: std::time::Duration = std::time::Duration::from_millis(50);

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

/// The drawn terminal: its spans' words, in row order, as a person reads them.
fn drawn_rows(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let Some(body) = world.query_filtered::<Entity, With<TerminalBody>>().iter(world).next() else { return Vec::new() };
    let mut rows: Vec<(usize, String)> = Vec::new();
    let mut query = world.query::<(&TextSpan, &ChildOf)>();
    for (span, parent) in query.iter(world) {
        let Some(row) = world.get::<TerminalRow>(parent.parent()) else { continue };
        if world.get::<ChildOf>(parent.parent()).is_some_and(|p| p.parent() == body) {
            rows.push((row.0, span.0.clone()));
        }
    }
    rows.sort();
    rows.into_iter().map(|(_, text)| text).collect()
}

/// The screen's stamp, which moves whenever the shell writes something.
fn stamp(app: &App) -> u64 {
    app.world().resource::<Terminal>().tab().map_or(0, |tab| tab.screen().stamp())
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_terminal_pane_and_keep_what_the_person_selected() {
    let _ = fixtures::DEFAULT_KIT;
    let guard = SHELL_ENV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    unsafe { std::env::set_var("SHELL", "/bin/sh") };
    let mut editor = editor("term_pane_reloads_live", true, None);
    editor.app.insert_non_send(PosixShell(guard));
    // The pane is raised on a shell that has drawn its prompt and gone quiet, with a screenful scrolled past and two words selected.
    let cwd = editor.checkout.clone();
    {
        let mut terminal = editor.app.world_mut().resource_mut::<Terminal>();
        terminal.set_collapsed(false);
        terminal.spawn(80, 24, &cwd);
    }
    let mut quiet = 0;
    for _ in 0..PROMPT_TRIES {
        let before = stamp(&editor.app);
        std::thread::sleep(CHECK_GAP);
        for _ in 0..2 {
            editor.app.update();
        }
        quiet = if stamp(&editor.app) == before && !drawn_rows(&mut editor.app).is_empty() { quiet + 1 } else { 0 };
        if quiet >= QUIET_CHECKS {
            break;
        }
    }
    assert!(quiet >= QUIET_CHECKS, "the shell never drew a prompt and went quiet");
    let mut feed = String::new();
    for line in 0..60 {
        feed.push_str(&format!("line {line} of the build\r\n"));
    }
    editor.app.world_mut().resource_mut::<Terminal>().tab_mut().expect("a tab").screen_mut().feed(feed.as_bytes());
    for _ in 0..4 {
        editor.app.update();
    }
    {
        let mut terminal = editor.app.world_mut().resource_mut::<Terminal>();
        let screen = terminal.tab_mut().expect("a tab").screen_mut();
        screen.scroll(3);
        screen.select((2, 0), (2, 8));
    }
    for _ in 0..4 {
        editor.app.update();
    }
    let (selected, scrolled) = {
        let terminal = editor.app.world().resource::<Terminal>();
        let screen = terminal.tab().expect("a tab").screen();
        (screen.selection_text(), screen.scrolled_lines())
    };
    assert!(selected.is_some() && scrolled > 0, "the person has selected something and scrolled back: {selected:?}, {scrolled}");
    assert!(texts_of(&mut editor.app, "terminal_pane").iter().any(|t| t == SHIPPED_PANE_TITLE), "the pane draws its title from its view");
    let body = node(&mut editor.app, "terminal_pane", "body").expect("the grid");
    let tabs = node(&mut editor.app, "terminal_pane", "tabs").expect("the tab strip");

    save(&editor, &[(PANE_WORDS, SHIPPED_PANE_WORD, SAVED_PANE_WORD), (PANE_VIEW, SHIPPED_PANE_CLASS, SAVED_PANE_CLASS)]);
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        texts_of(app, "terminal_pane").iter().any(|t| t == SAVED_PANE_TITLE) && node(app, "terminal_pane", "body").is_some_and(|now| now != body) && !drawn_rows(app).is_empty()
    });
    assert!(redrawn.is_some(), "the saved word and class never redrew the pane, or its grid was never drawn again: {:?}", texts_of(&mut editor.app, "terminal_pane"));
    assert!(!texts_of(&mut editor.app, "terminal_pane").iter().any(|t| t == SHIPPED_PANE_TITLE), "the shipped word is gone from the pane");
    let new_tabs = node(&mut editor.app, "terminal_pane", "tabs").expect("the new tab strip");
    assert_ne!(new_tabs, tabs, "the strip is a new node");
    let class = editor.app.world().get::<StyleClass>(new_tabs).expect("the strip has a class");
    assert!(class.has(SAVED_CLASS_NAME), "the strip wears the saved class: {class:?}");

    // The person's place: the emulator still holds the selection and the scrollback they had, and the grid draws them.
    let terminal = editor.app.world().resource::<Terminal>();
    let screen = terminal.tab().expect("a tab").screen();
    assert_eq!(screen.selection_text(), selected, "the selection is the emulator's and is kept");
    assert_eq!(screen.scrolled_lines(), scrolled, "and so is how far back the person had scrolled");
    for file in [PANE_WORDS, PANE_VIEW] {
        verdict_applied(&editor, file);
    }
}
