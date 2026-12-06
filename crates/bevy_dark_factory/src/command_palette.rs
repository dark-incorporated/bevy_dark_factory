//! **The command palette: every command the editor has, found by a few letters** (UI-32, issue #226).
//!
//! Ctrl+Shift+P (Cmd+Shift+P on a mac) and Ctrl+K (Cmd+K) open `bevy_gooey`'s `command_palette`, one
//! modal field over a searchable list of [`crate::commands::all`], each row with its chord and, when it
//! cannot run, the registry's own reason ([`crate::commands::Command::enabled`]). Typing narrows the
//! list, recents come first, Enter or a click runs the lit row, Escape leaves.
//!
//! # Running is pressing the chord
//!
//! A chosen command runs the way `blueprint/run_command` runs one ([`crate::command_run`]): its chord is
//! queued and the editor's one key dispatcher answers. So "Undo" in the palette is Cmd+Z with the same
//! receipt, the same undo stack and the same refusals, and the palette is a third front end onto a verb
//! rather than a second implementation of it.
//!
//! # The list is judged when the palette opens, not while it is open
//!
//! While the palette's field has focus the editor's [`Live`] context is `Typing` and every binding is
//! refused, so a list refreshed under it would grey every row with "A text field is taking the keys".
//! The list is written once, in the frame the palette opens, from the context the author was in.
//!
//! # Two chords, outside the key census
//!
//! The two chords are not in [`crate::keys::BINDINGS`]: the census is the table of what a *tab* does,
//! the palette is a modal over every tab (as `confirm.rs` is), and both chords carry the primary
//! modifier, which no census row without `needs_mod` can answer to.

use bevy::prelude::*;
use bevy_gooey::{CommandList, CommandPalette, PaletteCommand, RunCommand, Shortcut, ViewRoot};

use crate::command_run::{Chords, CommandRunPlugin};
use crate::commands::{self, Command};
use crate::goto::{Finder, Source};
use crate::keys::{Context, Live};
use crate::words::{Word, Words, WordsAppExt as _};

/// **The status line's sentence when a palette row is chosen** (`words/command_palette.yaml`).
const ASKED_FOR: Word = Word("command_palette.asked_for(title)");

/// The chords that open (and, while it is open, close) the palette.
///
/// **`Cmd`/`Ctrl`+`P` is the odd one out, and it opens the finder over everything the project names**
/// (NV-05, #382): `goto.rs` is the same widget with a second source, and the `>` in front of a query
/// swaps between them. One chord for "go somewhere", one for "run something", which is what
/// `Cmd`+`P` means in every editor a person already uses.
///
/// Each chord is paired with the source it opens the palette on; the chords are the person's ([`crate::chords`]).
pub fn chords() -> [(Source, Shortcut); 3] {
    use crate::chords::{Fixed, chord};
    [
        (Source::Commands, chord(Fixed::PaletteOpen)),
        (Source::Everything, chord(Fixed::GotoOpen)),
        (Source::Commands, chord(Fixed::PaletteOpenAlt)),
    ]
}

/// One command as a palette row: `Category: Title`, its chord, and the reason it cannot run now.
pub fn row(command: &Command, live: Live) -> PaletteCommand {
    row_titled(command, live, command.title)
}

/// **[`row`] with `title` as its title**: the word `commands.<id>` as the running editor's [`Words`] say it now ([`commands::title_in`]).
fn row_titled(command: &Command, live: Live, title: &str) -> PaletteCommand {
    let row = PaletteCommand::new(command.id, title)
        .category(capitalised(command.category()))
        .shortcut(command.shortcut_in(live));
    match command.enabled(live) {
        Ok(()) => row,
        Err(why) => row.disabled(why),
    }
}

/// Every command as the palette lists it in development mode, judged by the rules the key dispatcher uses in `live`. A release's
/// palette is [`list_in`] with `false`.
pub fn list(live: Live) -> Vec<PaletteCommand> {
    list_in(live, true)
}

/// **The palette's commands in one mode** (HC-06, #773): every command of the registry, less the development-only ones when
/// `development` is false.
pub fn list_in(live: Live, development: bool) -> Vec<PaletteCommand> {
    commands::all_in(development).iter().map(|c| row(c, live)).collect()
}

/// **[`list_in`] with each title as `words` says it now** (HC-18, #785): what the running editor opens, so an edit to
/// `src/words/commands.yaml` in development mode is the next list's wording.
pub fn list_in_words(live: Live, development: bool, words: &Words) -> Vec<PaletteCommand> {
    commands::all_in(development).iter().map(|c| row_titled(c, live, commands::title_in(words, c))).collect()
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// **Open the palette, or close it when it is open.** Not while a text field has the keys: Ctrl+K in a
/// field is the field's.
#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    live: Res<Live>,
    confirm: Res<crate::confirm::Confirm>,
    open: Query<(Entity, Option<&bevy_gooey::Leaving>), With<CommandPalette>>,
    mut commands_list: ResMut<CommandList>,
    mut finder: ResMut<Finder>,
    index: Res<crate::goto::GotoIndex>,
    history: Res<bevy_gooey::PaletteHistory>,
    dev: Option<Res<crate::dev_mode::DevMode>>,
    words: Res<Words>,
    mut commands: Commands,
) {
    // **Which source the chord asks for**: `Cmd`+`P` is everything, the other two are the command
    // palette (NV-05, #382). One widget, one spawn, two lists.
    let Some((ask, _)) = chords().into_iter().find(|(_, chord)| chord.just_pressed(&keys)) else { return };
    if let Some((palette, leaving)) = open.iter().next() {
        // It leaves on gooey's presence (a fade, then despawned), not in one frame; asked again while it
        // is leaving, it comes back from where it is drawn.
        match leaving {
            Some(leaving) if !leaving.returning() => commands.entity(palette).insert(bevy_gooey::Stay),
            _ => commands.entity(palette).insert(bevy_gooey::Leave),
        };
        return;
    }
    // Not over a text field, a filter box or the journal (each takes the keys on its own terms), and
    // not over a question on screen: `confirm` reads raw Y, N and Esc, so the first `y` typed into
    // the palette's field would answer it.
    if live.0 == Context::Typing || live.2 != crate::keys::Holder::Tab || confirm.is_open() {
        return;
    }
    commands_list.0 = match ask {
        Source::Commands => list_in_words(*live, dev.is_some(), &words),
        Source::Everything => {
            // **The index is rebuilt by its own system**, on `Update`; this frame's list is the one
            // the person sees first, so it is read from whatever the index holds now and the source
            // swap takes over on the next change of the query.
            crate::goto::rows(&index, &history.0)
        }
    };
    // **Only the everything-finder swaps its list** when a `>` is typed: the command palette's own
    // chords open the same widget on the command list and keep it. The context the chord was pressed
    // in is kept with it, because the list a `>` swaps in is judged by it (see [`Finder`]).
    if ask == Source::Everything {
        finder.opened(*live);
    }
    commands.spawn((ViewRoot { view: "command_palette".to_owned() }, PaletteMount::default()));
}

/// **The mount of one opening of the palette.** The palette is gooey's `command_palette`, which leaves over a fade and is despawned; the mount it was built in is not
/// the palette's to take down, and a mount left standing is rebuilt (an open palette nobody asked for) whenever its view or the words are read again, so
/// [`clear_the_spent_mounts`] takes it away once its palette is gone, as the palette itself was spawned and despawned when it was hand-built.
#[derive(Component, Default)]
struct PaletteMount {
    /// Whether the palette has been seen standing, so that a mount whose palette is not built yet is not taken for a spent one.
    seen: bool,
}

/// **Take down a mount whose palette has gone.**
fn clear_the_spent_mounts(mut mounts: Query<(Entity, &mut PaletteMount)>, palettes: Query<(), With<CommandPalette>>, mut commands: Commands) {
    let standing = !palettes.is_empty();
    for (mount, mut state) in &mut mounts {
        if standing {
            state.seen = true;
        } else if state.seen {
            commands.entity(mount).try_despawn();
        }
    }
}

/// **A chosen command runs through its chord**, the way an agent's `run_command` does. The palette is
/// leaving (it has given the keys back, see `editor::palette_is_open`) and focus is back, so the dispatcher sees the tab's own context when the chord lands.
fn run(
    chosen: On<RunCommand>,
    mut chords: ResMut<Chords>,
    live: Res<Live>,
    words: Res<Words>,
    state: Option<ResMut<crate::editor::EditorState>>,
) {
    // **A goto row is `goto.rs`'s choice, not a command** (NV-05, #382): its observer opens what the
    // row names. Both observers are registered, and each ignores the other's ids.
    let Some(command) = commands::by_id(&chosen.id) else {
        return;
    };
    chords.queue(&command, *live);
    if let Some(mut state) = state {
        // "Asked for", not "ran": the chord goes down a frame or two from now and the dispatcher
        // judges it then.
        let title = commands::title_in(&words, &command);
        state.status.note(words.format(ASKED_FOR, &[("title", title)]));
    }
}

/// **The finder is open only while its palette is.** The palette leaves over a fade
/// (`bevy_gooey::Leaving`) and is despawned some frames later, so the finder is told on the frame it is
/// gone rather than on the frame Enter was pressed — a source swap running into a departing palette
/// would rewrite a list nobody can see, and the next `Cmd`+`P` would open on the wrong one.
fn note_the_finder_closing(
    open: Query<(), With<CommandPalette>>,
    mut finder: ResMut<crate::goto::Finder>,
) {
    if finder.is_open() && open.is_empty() {
        finder.closed();
    }
}

/// The palette: its chords, its list and its dispatch.
pub struct CommandPalettePlugin;

impl Plugin for CommandPalettePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<CommandRunPlugin>() {
            app.add_plugins(CommandRunPlugin);
        }
        // The rows' titles are words (HC-18, #785).
        crate::words::ensure(app);
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(&[ASKED_FOR]);
        app.add_systems(
            Update,
            // **The close is read *before* the open**, and that order is the whole of it: the palette
            // is spawned by a command and does not exist as an entity until the next frame, so a close
            // that ran after the toggle saw an empty query on the very frame the finder opened and shut
            // it again — measured, `Cmd`+`P` then a query left the list on commands and Enter ran
            // nothing. Reading the frame that is already past cannot see this frame's spawn.
            (note_the_finder_closing, toggle)
                .chain()
                .run_if(in_state(crate::screen::Screen::Editor)),
        )
        .add_observer(run)
        .add_systems(Update, clear_the_spent_mounts.after(toggle).run_if(in_state(crate::screen::Screen::Editor)));
    }
}
