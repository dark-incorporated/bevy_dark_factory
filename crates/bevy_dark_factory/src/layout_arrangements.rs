//! **Arrangements: the shell's layout, kept by name, with one swap-back slot** (NS-27, #729).
//!
//! A workspace has one saved layout ([`crate::settings::EditorSettings::workspace_layout`]) and
//! Window ▸ Reset layout returns that workspace's *default*: a person who drops the docks to read a
//! document and comes back has nothing to return to but the shape they started with. This module
//! keeps the ones they make, by name, and makes bringing one back reversible.
//!
//! # What a person does
//!
//! - **Save arrangement** opens [`crate::chrome::NameBox`], prefilled `<Workspace> <n>`; Enter stores
//!   a full copy of the tree on screen under that name. A name that already stands is replaced, and
//!   the status line says so.
//! - **View ▸ Arrangements** lists the open workspace's arrangements; choosing one puts the tree
//!   that was on screen into the swap-back slot and applies the chosen one.
//! - **Swap back** trades the tree on screen with the slot. An empty slot is refused in one
//!   sentence, never silently ignored.
//!
//! # Why these are fixed chords and not census actions
//!
//! Every [`crate::keys::Action`] must name a `Ctx` operation (`tests/operations_have_two_front_ends.rs`
//! refuses an action on neither list), and proving a migrated action's UI path needs a row in that
//! file's `UI_ENTRY_POINTS` table, which this lane may not edit. So the two verbs are
//! [`crate::chords::CHORDS`] rows — the same shape Zen mode, the left panel and the terminal's own
//! keys have — which reach the key, the menu, the keymap screen and an agent
//! (`blueprint/run_command` resolves both registries through `commands::registered`).
//!
//! # Where the arrangements live, and who may state them
//!
//! **Only the person's file.** A project's `editor.yaml` that states one is a settings problem naming
//! the field, as `decision_model` is: a project cannot rearrange somebody's workspace behind their
//! back.
//!
//! # The slot is the session's
//!
//! [`SwapBack`] is a `Resource` and is never written: it is *where you were*, not a setting. Opening
//! the project again starts with nothing to swap to, which is what a slot means.
//!
//! # Sources
//!
//! - **McGrenere, Baecker & Booth 2002** (`10.1145/503376.503406`): 14 of 19 participants spent 50%
//!   or more of their word-processing time in their Personal Interface, and the switch between the
//!   two rated 4.5 of 5 — a person's own arrangement is where the work happens, so choosing another
//!   must not throw it away. That is the swap-back slot.
//! - **Park, Han, Park & Cho 2007** (`10.1016/j.ergon.2007.04.006`): the adaptable menu beat both
//!   adaptive ones on performance and satisfaction — the arrangement is the person's to make, and
//!   this module offers the making and the returning, never a guess.
//! - **Shneiderman 2002** (`10.1145/957205.957206`): machine-initiated changes to interface features
//!   trouble users — which is why a project layer may not state an arrangement.
//! - **Bunt, Conati & McGrenere 2004** (`10.1145/964442.964465`): users never removed functions from
//!   their Personal Interfaces — so saving is one chord and one name, and nothing is deleted for
//!   tidiness.

use std::collections::BTreeMap;

use bevy::prelude::*;

use bevy_gooey::DockLayout;

use crate::app_verbs::{self, AppVerb};
use crate::chrome::ArrangementDock;
use crate::editor::EditorState;
use crate::keys;
use crate::settings::{EditorSettings, UserSettingsFile};
use crate::workspace::Workspace;
use crate::words::{Word, Words, WordsAppExt as _};

/// A layout kept for this run only: there is no settings file to keep it in.
const KEPT_RUN_ONLY: Word = Word("layout_arrangements.kept_run_only(name)");
/// An arrangement's name that already stood, replaced by the tree on screen.
const REPLACED: Word = Word("layout_arrangements.replaced(name)");
/// A new arrangement kept under its name.
const KEPT: Word = Word("layout_arrangements.kept(name)");
/// An arrangement put on screen; the tree it displaced is in the swap-back slot.
const SWAP_BACK_RETURNS: Word = Word("layout_arrangements.swap_back_returns(name)");
/// The swap-back trade, done.
const SWAPPED_BACK: Word = Word("layout_arrangements.swapped_back");
/// The name box closed without a name: the layout stays as it was.
const NOT_NAMED: Word = Word("layout_arrangements.not_named");

/// Every word this file's plugin requires.
const REQUIRED_WORDS: &[Word] = &[KEPT_RUN_ONLY, REPLACED, KEPT, SWAP_BACK_RETURNS, SWAPPED_BACK, NOT_NAMED];

/// **What Swap back says when there is nothing in the slot** — one sentence, the same every time, so
/// a person who presses it twice reads the same answer rather than two different refusals.
pub const NOTHING_TO_SWAP_BACK: &str =
    "nothing to swap back to yet: choosing an arrangement keeps the one on screen here, and Swap back trades the two";

/// **The tree that was on screen when the person last chose an arrangement**, by workspace id.
///
/// Session state, never written: see the module note. A workspace with no key has nothing to swap
/// back to, and Swap back says so.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct SwapBack(pub BTreeMap<String, DockLayout>);

/// **The name being typed for an arrangement**, or `None` when the name box is closed.
///
/// Raw, like `EditorState::grouping`: a backspace undoes a keystroke rather than the underscore a
/// transform inserted.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ArrangementName(pub Option<String>);

impl ArrangementName {
    /// Is the box open, and so is it taking the keys?
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }
}

/// **The prefill a new arrangement starts from**: `<Workspace> <n>`, where `n` is one past the highest
/// number already standing for that workspace. A person who has never saved one starts at `Map 1`.
///
/// Counted by the *number* in the name, not by how many arrangements there are, so a name that goes
/// missing can never make the next one collide with a higher one that still stands.
pub fn suggested_name(workspace: Workspace, taken: &BTreeMap<String, BTreeMap<String, DockLayout>>) -> String {
    let prefix = workspace.title();
    let mut highest = 0usize;
    if let Some(names) = taken.get(workspace.id()) {
        for name in names.keys() {
            if let Some(number) = name.strip_prefix(prefix).and_then(|rest| rest.trim().parse::<usize>().ok()) {
                highest = highest.max(number);
            }
        }
    }
    format!("{prefix} {}", highest + 1)
}

/// **The tree gooey is showing**, which is what an arrangement copies and what the slot holds.
fn the_tree_showing(world: &mut World) -> Option<DockLayout> {
    let mut docks = world.query_filtered::<&bevy_gooey::Dock, With<ArrangementDock>>();
    docks.iter(world).next().map(|dock| dock.0.clone())
}

/// **Put `layout` on screen without pretending a person dragged it.** The `Dock` is written here
/// rather than by triggering `DockLayoutChanged`, which would run the drag's own save and record the
/// change as the person's.
fn show_on_screen(world: &mut World, layout: &DockLayout) {
    let mut docks = world.query_filtered::<&mut bevy_gooey::Dock, With<ArrangementDock>>();
    for mut dock in docks.iter_mut(world) {
        if dock.0 != *layout {
            dock.0 = layout.clone();
        }
    }
}

/// **Remember `layout` as the workspace's layout** — on screen, in the running settings and in the
/// person's file, the same three places a drag writes, so a restart and an arrangement agree.
///
/// A file that will not write leaves the screen changed and says why, which is what a drag in the
/// same state does: the arrangement is still the one the person is looking at.
fn keep_as_the_workspace_layout(world: &mut World, workspace: Workspace, layout: &DockLayout) {
    show_on_screen(world, layout);
    if let Some(mut settings) = world.get_resource_mut::<EditorSettings>() {
        settings.workspace_layout.insert(workspace.id().to_owned(), layout.clone());
    }
    let Some(file) = world.get_resource::<UserSettingsFile>().map(|file| file.0.clone()) else { return };
    let key = workspace.id().to_owned();
    let kept = layout.clone();
    if let Err(why) = crate::setting_catalogue::edit_layer(&file, move |layer| {
        layer.workspace_layout.insert(key, kept);
        Ok(())
    }) {
        world.resource_mut::<EditorState>().status.problem(format!("the arrangement was not saved: {why}"));
    }
}

/// **Open the name box on a fresh suggested name**, which Enter keeps and Esc abandons.
pub fn open_the_name_box(world: &mut World) {
    if world.get_resource::<ArrangementName>().is_some_and(ArrangementName::is_open) {
        return;
    }
    let workspace = world.get_resource::<Workspace>().copied().unwrap_or_default();
    let taken = world.get_resource::<EditorSettings>().map(|settings| settings.arrangements.clone()).unwrap_or_default();
    world.resource_mut::<ArrangementName>().0 = Some(suggested_name(workspace, &taken));
}

/// **Store the tree on screen under `name`.** Replacing a name that stands says so — the second save
/// under one name is a replacement, and a person who meant a new one learns it here.
pub fn save(world: &mut World, name: &str) {
    let workspace = world.get_resource::<Workspace>().copied().unwrap_or_default();
    let name = name.trim().to_owned();
    if name.is_empty() {
        world.resource_mut::<EditorState>().status.problem("an arrangement needs a name: Esc leaves the layout as it is");
        return;
    }
    let Some(layout) = the_tree_showing(world) else {
        world.resource_mut::<EditorState>().status.problem("the shell has no layout to keep");
        return;
    };
    let replaced = world
        .get_resource::<EditorSettings>()
        .is_some_and(|settings| settings.arrangements.get(workspace.id()).is_some_and(|names| names.contains_key(&name)));
    if let Some(mut settings) = world.get_resource_mut::<EditorSettings>() {
        settings.arrangements.entry(workspace.id().to_owned()).or_default().insert(name.clone(), layout.clone());
    }
    // **The workspace's own layout is the arrangement too**, so a restart shows it whether or not the
    // person picks it again.
    keep_as_the_workspace_layout(world, workspace, &layout);
    let Some(file) = world.get_resource::<UserSettingsFile>().map(|file| file.0.clone()) else {
        let said = world.get_resource::<Words>().unwrap_or(Words::compiled()).format(KEPT_RUN_ONLY, &[("name", name.as_str())]);
        world.resource_mut::<EditorState>().status.note(said);
        return;
    };
    let key = workspace.id().to_owned();
    let written = name.clone();
    let kept = layout.clone();
    if let Err(why) = crate::setting_catalogue::edit_layer(&file, move |layer| {
        layer.arrangements.entry(key).or_default().insert(written, kept);
        Ok(())
    }) {
        world.resource_mut::<EditorState>().status.problem(format!("`{name}` was not saved: {why}"));
        return;
    }
    let said = world.get_resource::<Words>().unwrap_or(Words::compiled()).format(
        if replaced { REPLACED } else { KEPT },
        &[("name", name.as_str())],
    );
    world.resource_mut::<EditorState>().status.note(said);
}

/// **Put `name`'s tree on screen, keeping the one that was there in the slot.**
pub fn choose(world: &mut World, name: &str) {
    let workspace = world.get_resource::<Workspace>().copied().unwrap_or_default();
    let wanted = world
        .get_resource::<EditorSettings>()
        .and_then(|settings| settings.arrangements.get(workspace.id()).and_then(|names| names.get(name)).cloned());
    let Some(wanted) = wanted else {
        world.resource_mut::<EditorState>().status.problem(format!("there is no arrangement called `{name}` here"));
        return;
    };
    if let Some(showing) = the_tree_showing(world)
        && let Some(mut slot) = world.get_resource_mut::<SwapBack>()
    {
        slot.0.insert(workspace.id().to_owned(), showing);
    }
    keep_as_the_workspace_layout(world, workspace, &wanted);
    let said = world.get_resource::<Words>().unwrap_or(Words::compiled()).format(SWAP_BACK_RETURNS, &[("name", name)]);
    world.resource_mut::<EditorState>().status.note(said);
}

/// **Trade the tree on screen with the slot's.** An empty slot is refused in [`NOTHING_TO_SWAP_BACK`].
pub fn swap_back(world: &mut World) {
    let workspace = world.get_resource::<Workspace>().copied().unwrap_or_default();
    let slot = world.get_resource::<SwapBack>().and_then(|slot| slot.0.get(workspace.id()).cloned());
    let Some(slot) = slot else {
        world.resource_mut::<EditorState>().status.problem(NOTHING_TO_SWAP_BACK);
        return;
    };
    let showing = the_tree_showing(world);
    keep_as_the_workspace_layout(world, workspace, &slot);
    if let (Some(mut slot), Some(showing)) = (world.get_resource_mut::<SwapBack>(), showing) {
        slot.0.insert(workspace.id().to_owned(), showing);
    }
    let said = world.get_resource::<Words>().unwrap_or(Words::compiled()).text(SWAPPED_BACK).to_owned();
    world.resource_mut::<EditorState>().status.note(said);
}

/// **The two fixed chords, read here**: `layout.save_arrangement` opens the name box and
/// `layout.swap_back` trades with the slot. Both go through [`crate::chords::chord`], so a person who
/// rebinds them gets the key they chose.
///
/// **Guarded the way every other fixed-chord reader is** (`shell_view`'s left panel and Zen, the palette,
/// the console): a field taking the keys owns `Enter` and `Esc`, so `Option+Cmd+A` while a filter box, the
/// journal or the terminal has them would open the name box and eat the next keypress that was meant for
/// the thing the person was typing in.
#[allow(clippy::too_many_arguments)]
fn arrangement_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<keys::Live>,
    naming: Res<ArrangementName>,
    confirm: Option<Res<crate::confirm::Confirm>>,
    mut commands: Commands,
) {
    // **The terminal's own hold is not a refusal** (#667); a field's is, and `Context::Typing` is both.
    // The difference is the holder, so the gate asks the holder, as `shell_view` does.
    let field_has_the_keys = live.0 == keys::Context::Typing && live.2 != keys::Holder::Terminal;
    let asked = crate::chords::chord(crate::chords::Fixed::SaveArrangement).just_pressed(&keyboard)
        || crate::chords::chord(crate::chords::Fixed::SwapBackArrangement).just_pressed(&keyboard);
    if !asked || field_has_the_keys || naming.is_open() || confirm.is_some_and(|confirm| confirm.is_open()) {
        return;
    }
    if crate::chords::chord(crate::chords::Fixed::SaveArrangement).just_pressed(&keyboard) {
        commands.queue(|world: &mut World| app_verbs::run(world, AppVerb::SaveArrangement));
    } else {
        commands.queue(|world: &mut World| app_verbs::run(world, AppVerb::SwapBackArrangement));
    }
}

/// **The name box's own keys**, while [`ArrangementName`] holds a name.
///
/// While it is open [`crate::editor::sense_context`] answers `Typing`, so every census verb is quiet
/// and the letters below are the box's alone — and `Enter` and `Esc` never also mean "arm a
/// composition" or "put the piece down", the defect that guard exists to close.
fn name_the_arrangement_keys(
    mut events: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut naming: ResMut<ArrangementName>,
    mut commands: Commands,
) {
    let Some(raw) = naming.0.clone() else {
        // Drain, or the keystroke that opened the box is read as its first character next frame.
        events.clear();
        return;
    };
    for event in events.read() {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            bevy::input::keyboard::Key::Enter => {
                naming.0 = None;
                commands.queue(move |world: &mut World| save(world, &raw));
                return;
            }
            bevy::input::keyboard::Key::Escape => {
                naming.0 = None;
                commands.queue(|world: &mut World| {
                    let said = world.get_resource::<Words>().unwrap_or(Words::compiled()).text(NOT_NAMED).to_owned();
                    world.resource_mut::<EditorState>().status.note(said);
                });
                return;
            }
            bevy::input::keyboard::Key::Backspace => {
                if let Some(text) = naming.0.as_mut() {
                    text.pop();
                }
            }
            bevy::input::keyboard::Key::Character(text) => {
                if let Some(name) = naming.0.as_mut() {
                    name.push_str(text);
                }
            }
            bevy::input::keyboard::Key::Space => {
                if let Some(name) = naming.0.as_mut() {
                    name.push(' ');
                }
            }
            _ => {}
        }
    }
}

pub struct LayoutArrangementsPlugin;

impl Plugin for LayoutArrangementsPlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.init_resource::<SwapBack>().init_resource::<ArrangementName>().add_systems(
            Update,
            (arrangement_keys, name_the_arrangement_keys.after(arrangement_keys)).in_set(keys::Phase::Act),
        );
    }
}
