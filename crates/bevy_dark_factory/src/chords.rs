//! **The chords that are not rows of the key census, and a person may rebind them all the same.**
//!
//! Some chords are read by their own systems, outside [`crate::keys`]' census: the application's quit, the
//! palette's three, the console and the frame profile, the two reports, the interface's size, the session's tab
//! keys, the shell's left panel and Zen mode, and the terminal's own, which the pane reads before the shell hears
//! anything. They work on every screen and in no tab, which is why they are not census rows. Each was a constant
//! or a function in its own module; [`CHORDS`] is the one table of them now, so the keymap screen can list them as
//! rows a person rebinds and a settings file can name them in `keymap:` by id, as it names a command.
//!
//! [`chord`] is what a reader asks: the person's chord for one, or its default. It reads a process-wide table
//! published by `settings::sync_settings` whenever the settings change, the pattern of [`crate::chrome::ink`] and
//! [`crate::view::tunables`], because several of these are read where no system parameter reaches (a menu label, a
//! tooltip, a pure function building the palette's rows).

use std::collections::BTreeMap;
use std::sync::{LazyLock, PoisonError, RwLock};

use bevy::prelude::KeyCode;
use bevy_gooey::{Modifiers, Shortcut};
use serde::Deserialize;

/// **Which fixed chord.** A type rather than a string, so a reader cannot ask for one that is not in [`CHORDS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fixed {
    Quit,
    SettingsOpen,
    GotoOpen,
    PaletteOpen,
    PaletteOpenAlt,
    ConsoleToggle,
    ProfileToggle,
    ProblemsShow,
    IssueCompose,
    ReportDevelopers,
    ReportProject,
    ScaleUp,
    ScaleDown,
    ScaleReset,
    SessionCloseTab,
    SessionReopenTab,
    SessionNextTab,
    SessionPreviousTab,
    ShellLeftPanel,
    ShellZen,
    /// **The bands scope** (UX-26, #747): the menu bar, the chrome bar, the status band and the toolbar fold, and both
    /// docks, the workspace strip and the divider stay exactly where they were. A level between Work and Look, as
    /// Blender's window-filling area keeps its menu bar and status bar while the deeper level keeps nothing.
    ShellBands,
    /// **Classic, or back to Compact** (UX-42, #764): the shipped default layout folds the bands and puts both docks on
    /// their rails, and this chord is the way to today's full layout and the same way back.
    ShellClassic,
    TerminalFind,
    TerminalClear,
    TerminalCloseTab,
    TerminalCollapse,
    TerminalMaximise,
    /// **Raise or lower the pane** with `primary + Backquote` (#640). It lived only as a `Shortcut::new` in
    /// `terminal_pane.rs`, so it could not be rebound, the collision test could not see it, and the guard in
    /// `terminal_view.rs` had to restate the chord to know what to swallow.
    TerminalRaise,
    EditorDevAgent,
    /// **Comment or uncomment the lines under the caret** in the file editor, in the file's own comment syntax (#612). The code
    /// editor's own key, read by `files` while the editor has the keyboard, the way `TerminalFind` is the terminal's.
    FilesToggleComment,
    /// **Keep the shell's layout under a name** (NS-27, #729): `Cmd`/`Ctrl`+`Option`+`A` opens the name box.
    ///
    /// A fixed chord rather than a census row because every `keys::Action` must name a `Ctx` operation,
    /// and the table proving a migrated verb's UI path is in a protected test. See `layout_arrangements`.
    SaveArrangement,
    /// **Trade the shell's layout with the swap-back slot** (NS-27, #729): `Cmd`/`Ctrl`+`Shift`+`Option`+`A`.
    SwapBackArrangement,
}

/// **One fixed chord**: its id in a settings file's `keymap:`, what it does in words, and its chord when no file
/// rebinds it. The default is a function because it is read from `src/defaults/keys.yaml` (`chords:`), which is not a constant
/// (HC-18, #785): `file_default`.
pub struct NamedChord {
    pub fixed: Fixed,
    pub id: &'static str,
    pub title: &'static str,
    pub default: fn() -> Shortcut,
}

/// **One fixed chord's default as `src/defaults/keys.yaml` writes it** (`chords:`): the id of its row in [`CHORDS`], its key by
/// `KeyCode` name, and the modifiers held with it, each one of [`MODIFIER_NAMES`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChordSpec {
    pub id: String,
    pub key: KeyCode,
    #[serde(default)]
    pub modifiers: Vec<String>,
}

/// **The names a chord's `modifiers` may use.** `primary` is the platform's own (`Cmd` on a mac, `Ctrl` elsewhere); `ctrl` is
/// `Ctrl` on every platform, for a chord that must not move with it (`session.next_tab`).
pub const MODIFIER_NAMES: [&str; 5] = ["primary", "ctrl", "shift", "alt", "meta"];

fn modifier(name: &str) -> Option<Modifiers> {
    Some(match name {
        "primary" => Modifiers::PRIMARY,
        "ctrl" => Modifiers::CTRL,
        "shift" => Modifiers::SHIFT,
        "alt" => Modifiers::ALT,
        "meta" => Modifiers::META,
        _ => return None,
    })
}

/// **Every fixed chord's default, in [`CHORDS`]' order**, from the rows of the keys file, or the reason and the line of the first
/// that is refused. `line_of(i)` is the line of `chords[i]`.
///
/// A chord for an id that is no fixed chord, two for one id, one missing, a modifier that is none of [`MODIFIER_NAMES`], and two
/// fixed chords on one key are each refused: the table is a census, and a key that two controls answer to is a defect.
pub(crate) fn resolve(specs: &[ChordSpec], line_of: impl Fn(usize) -> Option<usize>) -> Result<Vec<Shortcut>, (String, Option<usize>)> {
    let mut found: Vec<Option<(usize, Shortcut)>> = vec![None; CHORDS.len()];
    for (at, spec) in specs.iter().enumerate() {
        let Some(row) = CHORDS.iter().position(|named| named.id == spec.id) else {
            return Err((format!("`{}` is not a fixed chord", spec.id), line_of(at)));
        };
        if let Some((first, _)) = found[row] {
            return Err((format!("`{}` has a chord at chords[{first}] and another at chords[{at}]", spec.id), line_of(at)));
        }
        let mut modifiers = Modifiers::NONE;
        for name in &spec.modifiers {
            let Some(held) = modifier(name) else {
                return Err((format!("`{name}` is not a modifier: it is one of {}", MODIFIER_NAMES.join(", ")), line_of(at)));
            };
            modifiers = modifiers | held;
        }
        found[row] = Some((at, Shortcut::new(modifiers, spec.key)));
    }
    let missing: Vec<&str> = CHORDS.iter().zip(&found).filter(|(_, held)| held.is_none()).map(|(named, _)| named.id).collect();
    if !missing.is_empty() {
        return Err((format!("no chord for {}: every fixed chord has exactly one", missing.join(", ")), None));
    }
    let defaults: Vec<(usize, Shortcut)> = found.into_iter().flatten().collect();
    for (row, (at, chord)) in defaults.iter().enumerate() {
        if let Some(other) = defaults[..row].iter().position(|(_, earlier)| earlier == chord) {
            return Err((format!("`{}` and `{}` are on one chord", CHORDS[other].id, CHORDS[row].id), line_of(*at)));
        }
    }
    Ok(defaults.into_iter().map(|(_, chord)| chord).collect())
}

/// **The chord `fixed` has when no settings file rebinds it**: its row in `src/defaults/keys.yaml`, as the compiled file says it
/// or, in development mode, as the checkout's does ([`crate::chrome_keys`]).
fn file_default(fixed: Fixed) -> Shortcut {
    crate::chrome_keys::live_chords()[fixed as usize]
}

/// **The fixed chords that exist only in development mode** (`docs/design/hot-chrome.md` C1; HC-06, #773), by their ids in [`CHORDS`].
/// The row stays in the table, because a settings file may rebind it by id and a release reads that file the same way; without
/// [`crate::dev_mode::DevMode`] nothing reads the chord, and the keymap screen, the palette and the agent's door leave it out
/// ([`crate::commands::is_dev_only`]).
pub const DEV_ONLY_CHORDS: &[&str] = &["agent.editor_dev"];

/// **Every fixed chord**, in the order the keymap screen lists them.
pub const CHORDS: &[NamedChord] = &[
    NamedChord { fixed: Fixed::Quit, id: "app.quit", title: "Quit Dark Factory", default: || file_default(Fixed::Quit) },
    NamedChord { fixed: Fixed::SettingsOpen, id: "settings.open", title: "Open the settings", default: || file_default(Fixed::SettingsOpen) },
    // **`Cmd+P` to go somewhere, `Cmd+Shift+P` (and `Cmd+K`) to run something** (NV-05, #382), what the chords mean in every
    // editor a person already uses.
    NamedChord { fixed: Fixed::GotoOpen, id: "goto.open", title: "Go to anything", default: || file_default(Fixed::GotoOpen) },
    NamedChord { fixed: Fixed::PaletteOpen, id: "palette.open", title: "Open the command palette", default: || file_default(Fixed::PaletteOpen) },
    NamedChord {
        fixed: Fixed::PaletteOpenAlt,
        id: "palette.open_alt",
        title: "Open the command palette (second chord)",
        default: || file_default(Fixed::PaletteOpenAlt),
    },
    // **The console beside the journal's `Cmd+E`** (#509).
    NamedChord { fixed: Fixed::ConsoleToggle, id: "console.open", title: "Show or hide the log", default: || file_default(Fixed::ConsoleToggle) },
    // **The frame profile** (#504, moved by #560): it shared `Cmd+Shift+D` with `report.project`, and both
    // handlers run in `Phase::Act` on one press, so a press opened both panels. `Cmd+Shift+D` is the project
    // report — what `agents.md` tells a person, and what `Cmd+D`'s family means — so the profile takes `F`,
    // free because it is only the unshifted find chord.
    NamedChord {
        fixed: Fixed::ProfileToggle,
        id: "profile.open",
        title: "Show or hide the frame profile",
        default: || file_default(Fixed::ProfileToggle),
    },
    NamedChord { fixed: Fixed::ProblemsShow, id: "problems.show", title: "Show the map's problems", default: || file_default(Fixed::ProblemsShow) },
    NamedChord { fixed: Fixed::IssueCompose, id: "issue.compose", title: "Write an issue", default: || file_default(Fixed::IssueCompose) },
    // **`Cmd+D`: report to the people who make Dark Factory**, from every screen, no project needed.
    NamedChord {
        fixed: Fixed::ReportDevelopers,
        id: "report.developers",
        title: "Report to the developers",
        default: || file_default(Fixed::ReportDevelopers),
    },
    NamedChord {
        fixed: Fixed::ReportProject,
        id: "report.project",
        title: "Report about this project",
        default: || file_default(Fixed::ReportProject),
    },
    // **The interface's size** (`feedback-1794783912982`): `Cmd+=` (the unshifted key a browser binds), `Cmd+-`, `Cmd+Shift+0`.
    NamedChord {
        fixed: Fixed::ScaleUp,
        id: "interface_scale.up",
        title: "Make the whole interface larger",
        default: || file_default(Fixed::ScaleUp),
    },
    NamedChord {
        fixed: Fixed::ScaleDown,
        id: "interface_scale.down",
        title: "Make the whole interface smaller",
        default: || file_default(Fixed::ScaleDown),
    },
    NamedChord {
        fixed: Fixed::ScaleReset,
        id: "interface_scale.reset",
        title: "Put the interface size back to 100%",
        default: || file_default(Fixed::ScaleReset),
    },
    NamedChord { fixed: Fixed::SessionCloseTab, id: "session.close_tab", title: "Close the tab", default: || file_default(Fixed::SessionCloseTab) },
    NamedChord {
        fixed: Fixed::SessionReopenTab,
        id: "session.reopen_tab",
        title: "Reopen the last closed tab",
        default: || file_default(Fixed::SessionReopenTab),
    },
    NamedChord {
        fixed: Fixed::SessionNextTab,
        id: "session.next_tab",
        title: "Next tab",
        default: || file_default(Fixed::SessionNextTab),
    },
    NamedChord {
        fixed: Fixed::SessionPreviousTab,
        id: "session.previous_tab",
        title: "Previous tab",
        default: || file_default(Fixed::SessionPreviousTab),
    },
    // **VS Code's Toggle Primary Side Bar.** `Run` used to hold it (`keys.rs`); it is `Shift+Cmd+B` now.
    NamedChord { fixed: Fixed::ShellLeftPanel, id: "shell.left_panel", title: "Show or hide the left panel", default: || file_default(Fixed::ShellLeftPanel) },
    NamedChord { fixed: Fixed::ShellZen, id: "shell.zen", title: "Begin or end Zen mode", default: || file_default(Fixed::ShellZen) },
    // **The bands scope** (UX-26, #747): `Cmd`/`Ctrl`+`Option`+`B`. `B` because it is the side-bar chord's letter, a
    // level of the same shell; `Alt` because `Cmd+B` is the left panel, `Shift+Cmd+B` is the Map's run tool and
    // `Ctrl+B` must stay the terminal's byte. Alt is the third chord on the key by the rule `keys::Binding::needs_alt`
    // states, and nothing else in the table or the census holds it.
    NamedChord { fixed: Fixed::ShellBands, id: "shell.bands", title: "Fold the bands, or bring them back", default: || file_default(Fixed::ShellBands) },
    // **The Classic layout** (UX-42, #764): `Cmd`/`Ctrl`+`Option`+`L`. `L` for layout, and `Alt` on the same rule the bands
    // chord states: `Cmd+L` is the editors' go-to-line, `Ctrl+L` must stay the terminal's clear-screen byte, and nothing
    // else in the table or the census holds `Alt+L`.
    NamedChord { fixed: Fixed::ShellClassic, id: "shell.classic", title: "Open the Classic layout, or return to Compact", default: || file_default(Fixed::ShellClassic) },
    // **The terminal's own, read before the shell hears anything** (#326, #426): a shell never sees them from this pane.
    NamedChord { fixed: Fixed::TerminalFind, id: "terminal.find", title: "Find in the terminal", default: || file_default(Fixed::TerminalFind) },
    // **`Shift`+`Ctrl`+`K`, because plain `Ctrl+K` is taken on one platform or the other** (#637, #680).
    //
    // This was `Modifiers::META`, which *is* `Modifiers::PRIMARY` on macOS, so it collided with
    // `palette.open_alt` (`primary(KeyK)`) there. Moving it to plain `CTRL` fixed macOS and **created the same
    // collision on Linux**, where `PRIMARY` *is* `CTRL` — which the Linux gate caught at once:
    //
    //     Modifiers { ctrl: true, …, meta: false } KeyK -> ["palette.open_alt", "terminal.clear"]
    //
    // `PRIMARY + SHIFT + K` is free on both, and Shift for a deliberate action matches `terminal.close_tab`
    // (`primary_shift(Backquote)`) beside it.
    NamedChord {
        fixed: Fixed::TerminalClear,
        id: "terminal.clear",
        title: "Clear the terminal",
        default: || file_default(Fixed::TerminalClear),
    },
    NamedChord {
        fixed: Fixed::TerminalCloseTab,
        id: "terminal.close_tab",
        title: "Close the terminal's tab",
        default: || file_default(Fixed::TerminalCloseTab),
    },
    // **The owner's chord (2026-11-06) and VS Code's Toggle Panel** (#315).
    NamedChord {
        fixed: Fixed::TerminalCollapse,
        id: "terminal.collapse",
        title: "Collapse or raise the terminal",
        default: || file_default(Fixed::TerminalCollapse),
    },
    NamedChord {
        fixed: Fixed::TerminalMaximise,
        id: "terminal.maximise",
        title: "Maximise the terminal",
        default: || file_default(Fixed::TerminalMaximise),
    },
    // **The chord a person uses most and could not find** (#640): `primary + Backquote` raises or lowers the pane.
    // It was built inline in `terminal_pane.rs` and restated in `terminal_view.rs`, so it was invisible to
    // the keymap screen, to `keys.md` and to `no_two_fixed_chords_are_the_same_key`.
    NamedChord {
        fixed: Fixed::TerminalRaise,
        id: "terminal.raise",
        title: "Raise or lower the terminal",
        default: || file_default(Fixed::TerminalRaise),
    },
    // **The editor development agent** (`.omp/commands/editor-dev.md`): `D` for developers, beside `Cmd+D`'s report to them, with Alt
    // so it is neither the report nor the project report. A fixed chord rather than a census verb: what it opens is a terminal tab,
    // which no operation of the editor's `Ctx` can, and a new census verb owes one.
    NamedChord {
        fixed: Fixed::EditorDevAgent,
        id: "agent.editor_dev",
        title: "Open the editor development agent",
        default: || file_default(Fixed::EditorDevAgent),
    },
    // **VS Code's Toggle Line Comment** (#612): `Cmd+/`, read only while a file editor has the keyboard. Free everywhere: the one
    // census row on `/` is the Meshes tab's tag filter, which has no modifier.
    NamedChord {
        fixed: Fixed::FilesToggleComment,
        id: "files.toggle_comment",
        title: "Comment or uncomment the lines",
        default: || file_default(Fixed::FilesToggleComment),
    },
    // **The shell's arrangements** (NS-27, #729): `Cmd`/`Ctrl`+`Option`+`A` keeps the tree on screen under a name, and
    // Shift with it trades the tree with the swap-back slot. Alt rather than nothing because `Cmd+A` is "select all"
    // in every code editor the Files workspace holds, and these two are about the shell rather than the text.
    NamedChord {
        fixed: Fixed::SaveArrangement,
        id: "layout.save_arrangement",
        title: "Save this layout as an arrangement",
        default: || file_default(Fixed::SaveArrangement),
    },
    NamedChord {
        fixed: Fixed::SwapBackArrangement,
        id: "layout.swap_back",
        title: "Swap back to the layout you had",
        default: || file_default(Fixed::SwapBackArrangement),
    },
];

/// The fixed chord with settings id `id`.
pub fn by_id(id: &str) -> Option<&'static NamedChord> {
    CHORDS.iter().find(|named| named.id == id)
}

/// How many fixed chords there are: one per [`Fixed`] variant.
const FIXED_COUNT: usize = Fixed::SwapBackArrangement as usize + 1;

/// **[`CHORDS`] holds one row per [`Fixed`], in the enum's order**, checked when the crate compiles, so a row is found
/// by indexing and a lookup cannot miss.
const _: () = {
    assert!(CHORDS.len() == FIXED_COUNT, "CHORDS has one row per Fixed variant");
    let mut at = 0;
    while at < CHORDS.len() {
        assert!(CHORDS[at].fixed as usize == at, "CHORDS is in Fixed's order");
        at += 1;
    }
};

fn named(fixed: Fixed) -> &'static NamedChord {
    &CHORDS[fixed as usize]
}

/// The chord `fixed` answers to when no file rebinds it.
pub fn default_of(fixed: Fixed) -> Shortcut {
    (named(fixed).default)()
}

/// The settings id of `fixed`.
pub fn id_of(fixed: Fixed) -> &'static str {
    named(fixed).id
}

/// **The chord `fixed` answers to now**: the person's or the project's rebinding, else its default.
pub fn chord(fixed: Fixed) -> Shortcut {
    let rebound = LIVE_CHORDS.read().unwrap_or_else(PoisonError::into_inner).get(id_of(fixed)).copied();
    rebound.unwrap_or_else(|| default_of(fixed))
}

/// **Does a shell read `fixed` as bytes, or does the window keep it?** (#667)
///
/// A shell reads every key it is given, so a chord that reached it would be a control code or a
/// literal — which is why `terminal_view::type_keys` drops the pane's own chords before forwarding
/// anything. That list is this answer, and it is **one list in one place**: the pane's swallow and
/// the shell's own readers both ask it, so they cannot drift apart.
///
/// Three kinds, of which two are the window's:
///
/// - **the pane's own** — read by `terminal_pane` or `terminal_view` before the shell sees anything,
///   so forwarding one would also run a line (on Linux `Ctrl+J` is a newline);
/// - **the shell's own two, [`SKIPPED_BY_THE_SHELL`]** — the ones a person presses *because* the
///   terminal is in the way. Every terminal keeps a skip list like it, for this reason: VS Code's
///   terminal sends `Ctrl+B` on to fold its side bar.
/// - **everything else** — the shell's to read as bytes.
pub fn reaches_the_shell(fixed: Fixed) -> bool {
    !matches!(
        fixed,
        Fixed::TerminalFind
            | Fixed::TerminalClear
            | Fixed::TerminalCloseTab
            | Fixed::TerminalCollapse
            | Fixed::TerminalMaximise
            | Fixed::TerminalRaise
            | Fixed::EditorDevAgent
    ) && !SKIPPED_BY_THE_SHELL.contains(&fixed)
}

/// **The shell's own chords, which a terminal hands back to the window** (#667, #747).
///
/// They are here rather than in `shell_view` because two systems need the same answer: the shell
/// reads them, and `terminal_view` must not also send them to the child. A second copy is the
/// failure this table exists to prevent.
///
/// **A slice, not an array**: a new shell chord is a new rung of the same shell, and the count is not a
/// fact any caller reads. A `[Fixed; N]` made every addition a type change, so a test pinning the list
/// failed to *compile* rather than failing on the chord it names (#747).
pub const SKIPPED_BY_THE_SHELL: &[Fixed] = &[Fixed::ShellLeftPanel, Fixed::ShellZen, Fixed::ShellBands, Fixed::ShellClassic];

static LIVE_CHORDS: LazyLock<RwLock<BTreeMap<String, Shortcut>>> = LazyLock::new(|| RwLock::new(BTreeMap::new()));

/// **Keep the fixed chords the resolved keymap's**: only its entries that name one. Only `settings::sync_settings` calls it.
pub(crate) fn publish(keymap: &BTreeMap<String, Shortcut>) {
    let next: BTreeMap<String, Shortcut> = keymap.iter().filter(|(id, _)| by_id(id).is_some()).map(|(id, chord)| (id.clone(), *chord)).collect();
    let mut held = LIVE_CHORDS.write().unwrap_or_else(PoisonError::into_inner);
    if *held != next {
        *held = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **One row per variant, and one variant per row**, so [`chord`] can never be asked for a chord the table lacks.
    #[test]
    fn every_fixed_chord_has_one_row() {
        let mut ids: Vec<&str> = CHORDS.iter().map(|named| named.id).collect();
        let fixed: Vec<Fixed> = CHORDS.iter().map(|named| named.fixed).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CHORDS.len(), "an id is listed twice");
        let mut unique = fixed.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), CHORDS.len(), "a variant is listed twice");
        for id in &ids {
            assert!(crate::commands::by_id(id).is_none(), "`{id}` is a command's id as well");
        }
    }
}
