//! **The settings screen: every setting, searchable, with its default and a Reset** (UI-71, #249; HC-29, #796).
//!
//! Cmd/Ctrl+, opens it over whatever is on screen (the launcher, the loader, a door) and the launcher's
//! Settings button opens it too; Escape or Close takes it down. It is a modal like the command palette
//! (`command_palette.rs`), so its chord is outside the key census for the same reason: it is not a thing
//! a tab does.
//!
//! # What it shows
//!
//! - **A search field and the categories as tabs** ([`setting_catalogue::CATEGORIES`], with *All* first).
//!   A query is the words a setting is found by (its label, key, category and description); the tab the
//!   person is on keeps only its own category's matches, so *All* is where a query looks everywhere.
//! - **One row per setting**: its control (a switch, a number, a choice), what it does, its default, a
//!   *Modified* marker while the file being edited sets it, and a *Reset* that takes the key out of that
//!   file, so the layer below decides it again.
//! - **A User and Project switch** when both can be edited: the layer a change is written to. A row's
//!   control shows the value the layer being edited gives, or the one it inherits when it sets none.
//!
//! # It is a view
//!
//! The screen is drawn from `src/views/settings.yaml` and its words from `src/words/settings.yaml` (HC-29, #796). This module owns what a view
//! cannot say: the state the view reads (`settings_state`, one row of data per setting, and `settings_readouts`, the three lines that follow
//! the ledger and the window), the verbs its controls call, and the marks that put a slider's percentage, a page's place and the keyboard focus
//! on a node. The row is a keyed `for`, so a change to a file moves the value of its row where it stands and nothing else is built again.
//!
//! # Settings are files, and the screen only writes them
//!
//! A change is one key written into `settings.yaml` or `editor.yaml` ([`setting_catalogue::write_key`],
//! atomic, and a file that does not read is refused and left as it is). The editor's watcher
//! ([`crate::settings::sync_settings`]) reads the file back as it reads an edit made by hand, so the screen
//! has no second path to the running settings. The screen reads the two files when it is built, when one of its own
//! controls writes, and when the file's index says it changed (an edit made elsewhere shows here too): it polls nothing.

use std::collections::HashMap;
use std::path::PathBuf;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::SystemParam;
use bevy::ecs::world::DeferredWorld;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::picking::events::PointerRelease;
use bevy::prelude::*;
use bevy::ui::{Checked, ComputedNode, ScrollPosition};
use bevy::ui_widgets::{SliderPrecision, SliderStep, SliderValue};
use bevy_gooey::{Cancel, ChoiceValue, ViewApp as _, ViewCall, ViewRoot, ViewSet};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::project::Project;
use crate::setting_catalogue::{self, CATEGORIES, Kind, SCALE_STEP, SIZE_SLIDER, Setting, Value};
use crate::settings::{AgentFile, FileNews, GRID_STRENGTH_RANGE, Heard, PROJECT_FILE, SettingsLayer, TerminalAgent, UserSettingsFile};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// The view this screen is drawn from, by its file's stem.
const VIEW: &str = "settings";

/// **The words the view and this module draw through a `!Format` or a `format`**, each with the arguments it is filled with: named here because
/// `tests/every_word_is_drawn_somewhere.rs` reads `!Word` in a view and no other form, and the load checks each against its placeholders.
const FORMAT_WORDS: &[Word] = &[
    Word("settings.no_match(query)"),
    Word("settings.unreadable(label)"),
    Word("settings.default_line(value)"),
    Word("settings.reset(label)"),
    Word("settings.project_sets(value)"),
    Word("settings.command_line(command)"),
    Word("settings.problem_unreadable(why)"),
    Word("settings.interface_limit(percent)"),
    Word("settings.type_angle_short(minutes,distance,least,short)"),
    Word("settings.type_angle_clear(minutes,distance)"),
];

/// **The words this module reads by name** (the options of the *Applies to* choice, the tabs, the sentences of a refused write, the fields' hints); the
/// view's own `!Word`s need no listing.
const PLAIN_WORDS: &[Word] = &[
    Word("settings.scope_user"),
    Word("settings.scope_project"),
    Word("settings.tab_all"),
    Word("settings.problem_unavailable"),
    Word("settings.problem_no_file"),
    Word("settings.project_cannot_choose_the_model"),
    Word("settings.project_tab_note"),
    // The hints of the three fields, which a view names by a prop.
    Word("settings.search_hint"),
    Word("settings.editor_source_hint"),
    Word("settings.command_hint"),
];

const SCOPE_USER: Word = Word("settings.scope_user");
const SCOPE_PROJECT: Word = Word("settings.scope_project");
const TAB_ALL: Word = Word("settings.tab_all");
const PROBLEM_UNREADABLE: Word = Word("settings.problem_unreadable(why)");
const PROBLEM_UNAVAILABLE: Word = Word("settings.problem_unavailable");
pub(crate) const PROBLEM_NO_FILE: Word = Word("settings.problem_no_file");
const PROJECT_CANNOT_CHOOSE_THE_MODEL: Word = Word("settings.project_cannot_choose_the_model");
const PROJECT_TAB_NOTE: Word = Word("settings.project_tab_note");
const INTERFACE_LIMIT: Word = Word("settings.interface_limit(percent)");
const TYPE_ANGLE_SHORT: Word = Word("settings.type_angle_short(minutes,distance,least,short)");
const TYPE_ANGLE_CLEAR: Word = Word("settings.type_angle_clear(minutes,distance)");

/// Which file a change is written to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// `<config_dir>/Blueprint/settings.yaml`: the person's, for every project.
    #[default]
    User,
    /// `<project>/assets/blueprint/editor.yaml`: this project's, for everyone who opens it.
    Project,
}

impl Scope {
    /// Where the scope sits in the *Applies to* choice, and in a verb's argument.
    pub(crate) fn index(self) -> usize {
        match self {
            Scope::User => 0,
            Scope::Project => 1,
        }
    }

    pub(crate) fn at(index: u64) -> Scope {
        if index == 0 { Scope::User } else { Scope::Project }
    }
}

/// Ask for the settings screen. Written by the chord and by the launcher's Settings button.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct OpenSettings;

/// The open screen's choices: which file, which tab, what was searched, and the last refusal. It is on the mount of the screen's view.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct SettingsDialog {
    pub scope: Scope,
    /// The tab: `0` is *All*, `n` is `CATEGORIES[n - 1]`.
    pub tab: usize,
    pub query: String,
    /// A write the screen could not make, said at the top until the next one works.
    pub problem: Option<String>,
    /// How many writes the screen has made, so the rows are built again at once and not at the next look at the files.
    pub writes: u32,
    /// **The Terminal agent row is asking for a command** (#425): `Custom command` is not a choice until one is set, so the row shows
    /// a field for it on demand and a final value saves the command and the choice together.
    pub command_editing: bool,
}

/// What the rows were last built from, so they are brought up to date only when it changes.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    dialog: SettingsDialog,
    user: Layer,
    project: Layer,
    /// The words the rows were said in.
    words: u64,
    /// Whether a key is set for the Remote decision model, which the Decision model row's note says.
    key_set: bool,
    /// The agent this machine's terminal uses when no file states one.
    machine: TerminalAgent,
    /// The editor runs in development mode, which adds the Editor source checkout row.
    dev: bool,
}

/// One file as the screen read it: absent, a layer, or the reason it does not read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Layer {
    /// This build cannot name the file (no user settings folder, or no project open).
    Unavailable,
    Missing,
    /// The file's keys. **Boxed**: a layer holds every key a settings file may set, and the model id this screen cannot edit
    /// (#477) put the whole enum over clippy's size budget beside a two-word reason, which is a stack copy per snapshot for
    /// no gain.
    /// **Boxed**: a `SettingsLayer` holds every key, so it is the large variant of a value this
    /// screen copies per look, and `large_enum_variant` is right that the two small ones pay for it.
    Read(Box<SettingsLayer>),
    Unreadable(String),
}

impl Layer {
    pub(crate) fn of(path: Option<&PathBuf>) -> Layer {
        let Some(path) = path else { return Layer::Unavailable };
        let file = path.to_string_lossy().replace('\\', "/");
        match crate::settings::read_settings_file(path) {
            Ok(text) => match SettingsLayer::read(&file, &text) {
                Ok(layer) => Layer::Read(Box::new(layer)),
                Err(r) => Layer::Unreadable(format!("{file} does not read ({}): {}", r.field.as_deref().unwrap_or("file"), r.reason)),
            },
            Err(e) if crate::settings::is_absent(&e) => Layer::Missing,
            Err(e) => Layer::Unreadable(format!("{file}: {e}")),
        }
    }

    /// **The file as the screen last saw it, read again only when its index said it moved** (or when there is nothing to reuse: the
    /// screen's own build or write, which asks for both files). A file no one changed is not read.
    pub(crate) fn follow(path: Option<&PathBuf>, previous: Option<&Layer>, moved: bool) -> Layer {
        match previous {
            Some(previous) if !moved => previous.clone(),
            _ => Layer::of(path),
        }
    }

    /// The value this file sets for `key`.
    pub(crate) fn get(&self, key: &str) -> Option<Value> {
        match self {
            Layer::Read(layer) => layer.get(key),
            _ => None,
        }
    }

    /// The shell line this file gives `TerminalAgent::Custom`, when it gives one.
    pub(crate) fn command(&self) -> Option<&str> {
        match self {
            Layer::Read(layer) => layer.terminal_agent_command.as_deref(),
            _ => None,
        }
    }

    /// The layer this file read as, when it read.
    pub(crate) fn layer(&self) -> Option<&SettingsLayer> {
        match self {
            Layer::Read(layer) => Some(layer),
            _ => None,
        }
    }
}

/// How many decimals a dragged slider keeps: hundredths, so the readout never shows a fraction of a percent.
const SLIDER_DECIMALS: i32 = 2;

/// A value to the nearest [`SCALE_STEP`], as a number a file reads back exactly (`1.25`, not
/// `1.2500001`): counted in hundredths, which a step of 5% divides.
fn on_the_step(value: f32) -> f32 {
    let hundredths = (value / SCALE_STEP).round() * (SCALE_STEP * 100.0);
    hundredths.round() / 100.0
}

/// A scale as a percentage: `1.25` is `125%`.
fn percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round())
}

/// **A slider whose readout is a percentage**: `1.25` reads `125%`. gooey draws a percentage only for a range of 0 to 1, and a size runs from
/// 75% to 200%, so the readout is written here, after gooey has written the number ([`say_the_percentage`]). The mark also gives the slider the
/// step of a twentieth and the decimals of a hundredth, over its own step of a twentieth of its range.
#[derive(Component, Default)]
#[component(on_add = step_in_twentieths)]
struct PercentReadout;

fn step_in_twentieths(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((SliderStep(SCALE_STEP), SliderPrecision(SLIDER_DECIMALS)));
}

/// **The key of the setting a control sets**, kept on the control so a click on a slider's rail, which gooey calls a change in progress and sends
/// no end for, can be compared with what the row shows now.
#[derive(Component, Default, Deserialize)]
#[serde(transparent)]
struct SettingKey(String);

/// **A node that is a page of the tabs** (`tab_page`): a column in the one grid cell every page shares, hidden until its tab is the turned one.
/// A mark and not a widget, because the node is a column of the view and what it lacks is a role and a place.
#[derive(Component, Default)]
#[component(on_add = become_a_page)]
struct TabPage;

fn become_a_page(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some(mut node) = world.get_mut::<Node>(entity) {
        node.flex_direction = FlexDirection::Column;
        node.grid_row = GridPlacement::start(1);
        node.grid_column = GridPlacement::start(1);
    }
    world.commands().entity(entity).remove::<bevy_gooey::LayoutGap>().insert((bevy_gooey::Role::TabPage, Visibility::Hidden));
}

/// **The development-only row that names the editor's source checkout** (HC-06, #773): drawn in development mode and never in a release.
#[derive(Component, Default)]
pub struct EditorSourceRow;

/// **A control that takes the focus once it has its place** (#429): the Terminal agent row's command field. Focus set on a node before layout
/// has placed it makes a list scroll to its top.
#[derive(Component, Default)]
struct FocusWhenLaidOut;

/// The dialog's two files, as this app names them — and, beside them, **what this machine has** (#341).
#[derive(SystemParam)]
pub(crate) struct Files<'w> {
    pub(crate) user: Option<Res<'w, UserSettingsFile>>,
    pub(crate) project: Option<Res<'w, Project>>,
    /// What the binary asked this machine's login shell at start-up. Absent in a test, and absent is
    /// `Off` — the same answer the terminal's own resolution gives for an app that never asked.
    pub(crate) machine: Option<Res<'w, crate::settings::MachineAgent>>,
    /// Where each choice of the decision model goes, and the key Remote needs (DM-03, #454). Absent in a test, and absent is no key.
    pub(crate) decisions: Option<Res<'w, crate::decision_model::DecisionState>>,
}

impl Files<'_> {
    /// **The agent this machine's terminal is using when no file states one** (#341). The row a file
    /// does not set shows this, so the screen and the pane cannot say two things about one setting.
    pub(crate) fn machine_agent(&self) -> TerminalAgent {
        crate::settings::MachineAgent::resolved(self.machine.as_deref())
    }

    pub(crate) fn user(&self) -> Option<PathBuf> {
        self.user.as_ref().map(|f| f.0.clone())
    }

    pub(crate) fn project(&self) -> Option<PathBuf> {
        self.project.as_ref().map(|p| p.project_dir.join(PROJECT_FILE))
    }

    pub(crate) fn path(&self, scope: Scope) -> Option<PathBuf> {
        match scope {
            Scope::User => self.user(),
            Scope::Project => self.project(),
        }
    }

    /// Whether a key is set for the Remote decision model.
    fn key_set(&self) -> bool {
        self.decisions.as_deref().is_some_and(|d| d.endpoints.key.is_some())
    }
}

/// **The one way a control writes**: the key into the file of the scope being edited.
#[derive(SystemParam)]
struct Writer<'w, 's> {
    dialog: Query<'w, 's, &'static mut SettingsDialog>,
    files: Files<'w>,
    words: Res<'w, Words>,
}

impl Writer<'_, '_> {
    /// Sets `key` in the edited file, or takes it out with `None`; a refusal is kept for the screen to say. Whether it was written.
    fn set(&mut self, key: &str, value: Option<Value>) -> bool {
        let Ok(mut dialog) = self.dialog.single_mut() else { return false };
        // **The decision model is the person's own choice** (DM-03, #454): the project's file cannot make it, so a project-scope write
        // is refused here and says why, and nothing is written.
        if key == "decision_model" && dialog.scope == Scope::Project {
            dialog.problem = Some(self.words.text(PROJECT_CANNOT_CHOOSE_THE_MODEL).to_owned());
            dialog.writes += 1;
            return false;
        }
        let outcome = match self.files.path(dialog.scope) {
            Some(path) => setting_catalogue::write_key(&path, key, value),
            None => Err(self.words.text(PROBLEM_NO_FILE).to_owned()),
        };
        let written = outcome.is_ok();
        dialog.problem = outcome.err();
        dialog.writes += 1;
        written
    }

    /// **Sets `key` in the file of `scope`**, whichever one the screen is editing (#425): the fix for a file that chose Custom with
    /// no command is written to that file, not to the one on screen.
    fn set_in(&mut self, scope: Scope, key: &str, value: Option<Value>) {
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        let outcome = match self.files.path(scope) {
            Some(path) => setting_catalogue::write_key(&path, key, value),
            None => Err(self.words.text(PROBLEM_NO_FILE).to_owned()),
        };
        dialog.problem = outcome.err();
        dialog.writes += 1;
    }

    /// **A checkout path typed into the development-only Editor source checkout row**: written to the person's own file (only that
    /// file names the checkout), and a blank path takes the key out. A path the file would not read back (a relative one) is
    /// refused by the write and said at the top.
    fn finish_editor_source(&mut self, typed: &str) {
        let typed = typed.trim().to_owned();
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        dialog.writes += 1;
        let outcome = match self.files.user() {
            Some(path) => setting_catalogue::edit_layer(&path, |layer| {
                layer.editor_source = (!typed.is_empty()).then(|| PathBuf::from(&typed));
                Ok(())
            }),
            None => Err(self.words.text(PROBLEM_NO_FILE).to_owned()),
        };
        dialog.problem = outcome.err();
    }

    /// **Opens or closes the row's command field** (#425).
    fn edit_command(&mut self, editing: bool) {
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        dialog.command_editing = editing;
        dialog.writes += 1;
    }

    /// **A command typed into the Terminal agent row**: saved with `terminal_agent: Custom` in one write, so a file never holds the
    /// choice without it. A blank command saves nothing and closes the field.
    fn finish_command(&mut self, typed: &str) {
        let command = typed.trim().to_owned();
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        dialog.command_editing = false;
        dialog.writes += 1;
        if command.is_empty() {
            return;
        }
        let outcome = match self.files.path(dialog.scope) {
            Some(path) => setting_catalogue::edit_layer(&path, |layer| {
                layer.terminal_agent_command = Some(command);
                layer.terminal_agent = Some(TerminalAgent::Custom);
                Ok(())
            }),
            None => Err(self.words.text(PROBLEM_NO_FILE).to_owned()),
        };
        dialog.problem = outcome.err();
    }
}

/// **What the view reads, and what a verb compares with**: the answer of `settings_state`, and each setting's value as the screen shows it now.
#[derive(Resource, Default)]
struct Shown {
    snapshot: Option<Snapshot>,
    /// The answer of `settings_state` but for the tab, which the dialog holds and the source adds.
    state: Json,
    /// Each setting's value as its row shows it, by key.
    shown: HashMap<&'static str, Value>,
}

/// **The three lines under the rows that follow the window and the ledger, not the files**: the collection readout, the interface size's limit and
/// the smallest type's angle with the tone it is drawn in.
#[derive(Resource, Default)]
struct Readouts {
    collection: String,
    interface_limit: String,
    type_angle: String,
    /// `short` while the smallest text is under [`LEAST_TYPE_ARCMINUTES`], `clear` once it clears.
    type_angle_tone: &'static str,
}

pub struct SettingsScreenPlugin;

impl Plugin for SettingsScreenPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::project_index::ensure_outside(app);
        crate::view_host::ensure(app);
        app.require_words(FORMAT_WORDS).require_words(PLAIN_WORDS).require_words(&setting_catalogue::words());
        app.init_resource::<Shown>().init_resource::<Readouts>().init_resource::<HeldFocus>();
        app.add_message::<OpenSettings>()
            .add_observer(close_on_cancel)
            .add_observer(a_click_on_the_rail_is_final)
            .add_systems(Update, (chord, open, refresh, note_the_focus).chain().before(ViewSet::Bind))
            .add_systems(Update, (say_the_collection, say_the_interface_limit, say_the_smallest_types_angle).before(ViewSet::Bind))
            .add_systems(Update, (keep_the_focus, land_the_focus, clamp_the_scroll).chain().after(ViewSet::Bind))
            .add_systems(
                Update,
                // After gooey has written its own readout (the number), so the percentage is the last word.
                say_the_percentage.after(bevy_gooey::GooeySystems::Style),
            );
        app.view_mark::<PercentReadout>("settings_percent")
            .view_mark::<TabPage>("settings_page")
            .view_mark::<EditorSourceRow>("settings_editor_source")
            .view_mark::<FocusWhenLaidOut>("settings_focus_when_laid_out")
            .view_data_mark::<SettingKey>("settings_key");
        app.add_view_source("settings_state", state_source).add_view_source("settings_readouts", readouts_source);
        add_verbs(app);
    }
}

/// **The least letter height that is legible, in arc minutes** (UX-34, #755): the display-specific target Ayama et
/// al. 2007 (`10.1007/s10043-007-0048-7`) states for a character at a contrast of at least 3 and 35 cd/m², calling 23
/// arc minutes slightly deficient. ISO 9241-303 states 16 to 22; the editor measures against the stricter one.
pub const LEAST_TYPE_ARCMINUTES: f32 = 25.0;

/// **A CSS pixel in millimetres**: the physical size a logical pixel is read at, 1/96 inch. `UiScale` is a
/// multiple of it, so a role drawn at `px` logical pixels is `px * ui_scale` CSS pixels on the glass.
const MM_PER_CSS_PX: f32 = 25.4 / 96.0;

/// **The angle one role's letter height is seen at, in arc minutes**, from a distance in millimetres (UX-34, #755).
///
/// `size_px` is the role's logical size at 100% text (`metrics.type`), `ui_scale` the running `UiScale` (the design's
/// density times the window's growth times the display's scale factor, so a 2x display draws larger words), and
/// `distance_mm` how far the person sits. The subtended angle of a height `h` at a distance `d` is `2 atan(h / 2d)`,
/// in radians, and 1 radian is `180/60π` arc minutes.
pub fn smallest_type_arc_minutes(size_px: f32, ui_scale: f32, distance_mm: f32) -> f32 {
    let height_mm = size_px * ui_scale * MM_PER_CSS_PX;
    let radians = 2.0 * (height_mm / (2.0 * distance_mm.max(1.0))).atan();
    radians.to_degrees() * 60.0
}

/// **The sentence the smallest type's angle is stated in**, in `words` as they stand now (UX-34, #755): the angle to a tenth of a minute and the
/// distance it was measured from, and, when it is short of [`LEAST_TYPE_ARCMINUTES`], how far short.
fn type_angle_in(words: &Words, arc_minutes: f32, distance_mm: f32) -> String {
    let short = LEAST_TYPE_ARCMINUTES - arc_minutes;
    let minutes = format!("{arc_minutes:.1}");
    let distance = format!("{}", distance_mm.round());
    if short > 0.0 {
        words.format(
            TYPE_ANGLE_SHORT,
            &[("minutes", &minutes), ("distance", &distance), ("least", &(LEAST_TYPE_ARCMINUTES as u32).to_string()), ("short", &format!("{short:.1}"))],
        )
    } else {
        words.format(TYPE_ANGLE_CLEAR, &[("minutes", &minutes), ("distance", &distance)])
    }
}

/// **The sentence the smallest type's angle is stated in** (UX-34, #755): the angle to a tenth of a minute and the
/// distance it was measured from, and, when it is short of [`LEAST_TYPE_ARCMINUTES`], how far short. In the words the editor was built with.
pub fn type_angle_sentence(arc_minutes: f32, distance_mm: f32) -> String {
    type_angle_in(&crate::commands::COMPILED_WORDS, arc_minutes, distance_mm)
}

/// **Keep the line under the Interface size row true** (UX-34, #755): the smallest role's angle, from the window as it
/// is laid out now and the sheet's stated viewing distance, in the chrome's amber while it falls short of
/// [`LEAST_TYPE_ARCMINUTES`] and the quiet ink once it clears. The ink is the view's (`settings-angle-short`, `settings-angle-clear`).
fn say_the_smallest_types_angle(ui_scale: Option<Res<UiScale>>, words: Res<Words>, dialogs: Query<(), With<SettingsDialog>>, mut readouts: ResMut<Readouts>) {
    let Some(ui_scale) = ui_scale else { return };
    if dialogs.is_empty() {
        return;
    }
    let metrics = crate::style::metrics();
    let angle = smallest_type_arc_minutes(metrics.r#type.hint, ui_scale.0, metrics.r#type.viewing_distance_mm);
    let said = type_angle_in(&words, angle, metrics.r#type.viewing_distance_mm);
    // **Amber means a value you are changing right now, and a value under the bar is that** (#755): the row is not
    // an alarm (a file that does not read) and not the quiet label ink (a readout at rest).
    let tone = if angle < LEAST_TYPE_ARCMINUTES { "short" } else { "clear" };
    if readouts.type_angle != said {
        readouts.type_angle = said;
    }
    if readouts.type_angle_tone != tone {
        readouts.type_angle_tone = tone;
    }
}

/// **What the Interface size row says when the window cuts the choice down** (#537), in `words` as they stand now. Rounded down, so the line never
/// promises more than the window holds.
fn interface_limit_in(words: &Words, effective: f32) -> String {
    words.format(INTERFACE_LIMIT, &[("percent", &format!("{}", (effective * 100.0 + 0.001).floor()))])
}

/// **What the Interface size row says when the window cuts the choice down** (#537), in the words the editor was built with.
pub fn interface_limit_sentence(effective: f32) -> String {
    interface_limit_in(&crate::commands::COMPILED_WORDS, effective)
}

/// **Keep the line under the Interface size row true**: the sentence while the window limits the choice, and nothing once it does not (a taller
/// window, a smaller text size, a smaller choice). It reads the window and the settings the fit system reads, through the same function, and
/// writes only when the words change.
fn say_the_interface_limit(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    words: Res<Words>,
    dialogs: Query<(), With<SettingsDialog>>,
    mut readouts: ResMut<Readouts>,
) {
    let (Ok(window), Some(settings)) = (windows.single(), settings) else { return };
    if dialogs.is_empty() {
        return;
    }
    let fit = crate::surface::fit_interface_scale(window.width(), window.height(), settings.text_scale, settings.interface_scale);
    let said = if fit.limited { interface_limit_in(&words, fit.effective) } else { String::new() };
    if readouts.interface_limit != said {
        readouts.interface_limit = said;
    }
}

/// The ledger's collecting flag, the reason it stopped, its folder and its budget: what the readout's first sentence is made from.
type LedgerState = (bool, Option<String>, Option<PathBuf>, Option<u64>);

/// **What the collection readout last said it for**: the ledger's state and folder (what [`crate::turn_ledger::collection_sentence`] says first),
/// its budget, and the index generation of the folder it follows, so a frame where none of them moved reads nothing.
#[derive(Default)]
struct ReadoutSeen {
    /// The dialog the readout was said for: a screen opened again says it again.
    dialog: Option<Entity>,
    state: Option<LedgerState>,
    generation: u64,
}

/// **Keep the readout under the collection row true**: the turns written, the disk they take and the budget, or why nothing is kept. Only
/// runs while the Settings screen is open. **It is recomputed when the ledger file's stamp moves** (#538; `COLLECTION_READOUT_EVERY`
/// retired): the labels folder is outside the project, so `OutsideFiles` follows `turns.jsonl` there, and the readout is made again (a read of
/// the ledger and a sum of the bytes under the folder, which `TurnLedger::usage` says is not for a frame) when that stamp, the ledger's state or its
/// budget changes, and when the screen first opens. **A picture written without a ledger line is not seen until the ledger moves, so the byte count can
/// lag it.** That the ledger's stamp is enough was assumed, not measured, and the readout can lag the ledger by the index's sweep and debounce.
fn say_the_collection(
    ledger: Option<Res<crate::turn_ledger::TurnLedger>>,
    mut outside: ResMut<crate::project_index::OutsideFiles>,
    dialogs: Query<Entity, With<SettingsDialog>>,
    mut readouts: ResMut<Readouts>,
    mut seen: Local<ReadoutSeen>,
) {
    let Ok(dialog) = dialogs.single() else {
        seen.dialog = None;
        return;
    };
    let dir = ledger.as_deref().and_then(crate::turn_ledger::TurnLedger::dir).map(std::path::Path::to_path_buf);
    // Idempotent: the audit row follows the same folder and unfollows it when collection goes off, so the readout asks again while it shows.
    if let Some(dir) = &dir {
        outside.follow(dir, &[crate::turn_store::LEDGER_FILE]);
    }
    let generation = dir.as_deref().map_or(0, |d| outside.generation(d));
    let state = ledger.as_deref().map(|l| (l.collecting(), l.stopped().map(str::to_owned), dir.clone(), l.budget()));
    if seen.dialog == Some(dialog) && seen.state == state && seen.generation == generation {
        return;
    }
    seen.dialog = Some(dialog);
    seen.state = state;
    seen.generation = generation;
    readouts.collection = crate::turn_ledger::collection_sentence(ledger.as_deref());
}

/// **The scroll a list is stored at is the one it is drawn at** (#429). Layout clamps what is drawn to the content, but leaves
/// the stored [`ScrollPosition`] where it was, so a list that got shorter (a Reset took a mark off its last row) kept a stale
/// offset that came back, as a jump, the next time it grew. Only this dialog's lists are held to it.
fn clamp_the_scroll(
    dialogs: Query<Entity, With<SettingsDialog>>,
    mut lists: Query<(Entity, &mut ScrollPosition, &ComputedNode), With<bevy_gooey::ListView>>,
    parents: Query<&ChildOf>,
) {
    let Ok(dialog) = dialogs.single() else { return };
    for (list, mut scroll, node) in &mut lists {
        // **A list that is not shown has no layout to be held to** (#429): a tab's page that is `Display::None` has a zero-size node,
        // whose drawn offset is clamped to 0, and pulling the stored offset down to it would send the list to the top when the
        // tab is shown again.
        if node.size().y <= 0.0 {
            continue;
        }
        let drawn = node.scroll_position.y * node.inverse_scale_factor();
        // **Stale means nobody moved it this frame**: a wheel or a glide writes the offset before layout has seen it, and
        // would be cut back to last frame's if it were looked at here.
        if !scroll.is_changed() && scroll.y > drawn + SCROLL_SLACK_PX && parents.iter_ancestors(list).any(|ancestor| ancestor == dialog) {
            scroll.y = drawn;
        }
    }
}

/// How far the stored scroll may be past the drawn one before it is pulled back, in logical px: layout floors the drawn one.
const SCROLL_SLACK_PX: f32 = 1.0;

/// Cmd/Ctrl+, : open the screen, or take it down when it is open. Not from a text field, where the
/// comma is a comma.
fn chord(
    keys: Res<ButtonInput<KeyCode>>,
    open_now: Query<Entity, With<SettingsDialog>>,
    editing: Query<(), With<bevy_gooey::TextEditing>>,
    mut asks: MessageWriter<OpenSettings>,
    mut commands: Commands,
) {
    if !crate::chords::chord(crate::chords::Fixed::SettingsOpen).just_pressed(&keys) {
        return;
    }
    if let Some(dialog) = open_now.iter().next() {
        commands.entity(dialog).insert(bevy_gooey::Leave);
    } else if editing.is_empty() {
        asks.write(OpenSettings);
    }
}

/// The scopes this app can write: the user's file when it has one, the project's when one is open.
pub(crate) fn scopes(files: &Files) -> Vec<Scope> {
    let mut out = Vec::new();
    if files.user().is_some() {
        out.push(Scope::User);
    }
    if files.project().is_some() {
        out.push(Scope::Project);
    }
    out
}

fn open(mut asks: MessageReader<OpenSettings>, existing: Query<(), With<SettingsDialog>>, files: Files, mut commands: Commands) {
    if asks.read().count() == 0 || !existing.is_empty() {
        return;
    }
    let state = SettingsDialog { scope: scopes(&files).first().copied().unwrap_or_default(), ..default() };
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, Name::new("settings"), state, crate::project_page::dialog_mount()));
}

/// **Esc, or the pad's B, closes the screen**: the mount of the view the cancelled dialog is in leaves, as the dialog itself did.
fn close_on_cancel(cancel: On<Cancel>, parents: Query<&ChildOf>, dialogs: Query<(), With<SettingsDialog>>, mut keyboard: ResMut<ButtonInput<KeyCode>>, mut commands: Commands) {
    let Some(dialog) = std::iter::once(cancel.entity).chain(parents.iter_ancestors(cancel.entity)).find(|entity| dialogs.contains(*entity)) else { return };
    // **The `Esc` that closes this is this dialog's alone** (#286): taken, so the editor's
    // own `Esc` (back out, ask to leave) does not also read it in the same frame.
    crate::confirm::take(&mut keyboard, KeyCode::Escape);
    commands.entity(dialog).insert(bevy_gooey::Leave);
}

/// **Follow what the rows are built from**: a choice, a search, or either file.
///
/// The answer is made again only when something it is made of changed, and the view is patched in place from it: the control's value, the
/// line's *Modified* mark, Reset and project note come and go where they stand, so the list keeps its scroll offset, its focus and its layout
/// (#429). A search lists other settings, and the rows of a setting that stays are the same rows.
#[allow(clippy::too_many_arguments)]
fn refresh(
    mut news: FileNews,
    files: Files,
    words: Res<Words>,
    dev: Option<Res<crate::dev_mode::DevMode>>,
    dialogs: Query<Ref<SettingsDialog>>,
    mut shown: ResMut<Shown>,
    mut heard: Local<Heard>,
) {
    // **Read before the dialog is looked for**, so the cursor over the messages moves on while the screen is closed.
    let moved = news.moved(&mut heard, files.user().as_deref(), files.project().as_deref());
    let Ok(dialog) = dialogs.single() else {
        shown.snapshot = None;
        return;
    };
    let decisions_moved = files.decisions.as_ref().is_some_and(|d| d.is_changed());
    if !moved.any() && !dialog.is_changed() && !words.is_changed() && !decisions_moved && shown.snapshot.is_some() {
        return;
    }
    // The tab is not part of what the rows are made of (every tab's page is drawn), so turning one remakes nothing.
    // **Only the file that moved is read again**; the screen's own build and write (`dialog.is_changed()`) read both.
    let previous = shown.snapshot.as_ref().filter(|_| !dialog.is_changed());
    let snapshot = Snapshot {
        dialog: SettingsDialog { tab: 0, ..(*dialog).clone() },
        user: Layer::follow(files.user().as_ref(), previous.map(|s| &s.user), moved.user),
        project: Layer::follow(files.project().as_ref(), previous.map(|s| &s.project), moved.project),
        words: words.revision(),
        key_set: files.key_set(),
        machine: files.machine_agent(),
        dev: dev.is_some(),
    };
    if shown.snapshot.as_ref() == Some(&snapshot) {
        return;
    }
    let (state, values) = state_of(&words, &snapshot, scopes(&files).len() > 1, files.project().is_some());
    shown.state = state;
    shown.shown = values;
    shown.snapshot = Some(snapshot);
}

/// The answer of `settings_state`: the made one, with the tab the dialog holds now.
fn state_source(shown: Res<Shown>, dialogs: Query<&SettingsDialog>) -> Json {
    let mut state = shown.state.clone();
    if let (Json::Object(map), Ok(dialog)) = (&mut state, dialogs.single()) {
        map.insert("tab".to_owned(), json!(dialog.tab));
    }
    state
}

/// The answer of `settings_readouts`.
fn readouts_source(readouts: Res<Readouts>) -> Json {
    json!({
        "collection": readouts.collection,
        "interface_limit": readouts.interface_limit,
        "type_angle": readouts.type_angle,
        "type_angle_tone": readouts.type_angle_tone,
    })
}

/// **What is wrong, said once at the top**: a refused write, or the file being edited not reading.
fn problem_of(words: &Words, snapshot: &Snapshot) -> String {
    let edited = match snapshot.dialog.scope {
        Scope::User => &snapshot.user,
        Scope::Project => &snapshot.project,
    };
    problem_sentence(words, snapshot.dialog.problem.as_deref(), edited)
}

/// **The sentence at the top of a screen that edits one settings file**: the refusal it was given, else why the file being edited cannot be (the
/// settings screen's and the keymap screen's alike).
pub(crate) fn problem_sentence(words: &Words, refused: Option<&str>, edited: &Layer) -> String {
    refused
        .map(str::to_owned)
        .or_else(|| match edited {
            Layer::Unreadable(why) => Some(words.format(PROBLEM_UNREADABLE, &[("why", why)])),
            Layer::Unavailable => Some(words.text(PROBLEM_UNAVAILABLE).to_owned()),
            _ => None,
        })
        .unwrap_or_default()
}

/// **The screen as data**: what the view's `settings_state` answers, and each setting's value as its row shows it.
fn state_of(words: &Words, snapshot: &Snapshot, has_scopes: bool, has_project: bool) -> (Json, HashMap<&'static str, Value>) {
    let dialog = &snapshot.dialog;
    let context = RowContext::of(words, snapshot);
    let mut values = HashMap::new();
    let rows: Vec<(&'static Setting, Json)> = setting_catalogue::search_in(words, &dialog.query, None)
        .into_iter()
        .map(|setting| {
            let (row, shown) = context.row(setting);
            values.insert(setting.key, shown);
            (setting, row)
        })
        .collect();
    // Every tab's page is drawn: *All* and one per category, each of the settings the search finds.
    let pages: Vec<Json> = (0..=CATEGORIES.len())
        .map(|tab| {
            let category = tab.checked_sub(1);
            let listed: Vec<&Json> = rows.iter().filter(|(setting, _)| category.is_none_or(|c| setting_catalogue::category_of(setting) == Some(c))).map(|(_, row)| row).collect();
            json!({ "key": format!("page_{tab}"), "has_rows": !listed.is_empty(), "is_empty": listed.is_empty(), "rows": listed })
        })
        .collect();
    let tabs: Vec<&str> = std::iter::once(words.text(TAB_ALL)).chain((0..CATEGORIES.len()).map(|at| setting_catalogue::category_name_in(words, at))).collect();
    // The text the development-only row opens with: the person's file's `editor_source`, or empty.
    let editor_source = snapshot.user.layer().and_then(|layer| layer.editor_source.as_ref()).map_or_else(String::new, |path| path.display().to_string());
    let state = json!({
        "has_scopes": has_scopes,
        "scope_options": [words.text(SCOPE_USER), words.text(SCOPE_PROJECT)],
        "scope": dialog.scope.index(),
        "query": dialog.query.trim(),
        "problem": problem_of(words, snapshot),
        "has_editor_source": snapshot.dev,
        "editor_source": editor_source,
        "tabs": tabs,
        "tab": dialog.tab,
        "pages": pages,
        "has_project": has_project,
    });
    (state, values)
}

/// What a row is made from: the words, the two files, the scope being edited and what this machine has.
struct RowContext<'a> {
    words: &'a Words,
    dialog: &'a SettingsDialog,
    user: &'a Layer,
    project: &'a Layer,
    edited: &'a Layer,
    machine: TerminalAgent,
    key_set: bool,
    /// The file that chooses a Custom agent with no command, with the scope it is edited at.
    agent_problem: Option<Scope>,
}

impl<'a> RowContext<'a> {
    fn of(words: &'a Words, snapshot: &'a Snapshot) -> Self {
        RowContext {
            words,
            dialog: &snapshot.dialog,
            user: &snapshot.user,
            project: &snapshot.project,
            edited: match snapshot.dialog.scope {
                Scope::User => &snapshot.user,
                Scope::Project => &snapshot.project,
            },
            machine: snapshot.machine,
            key_set: snapshot.key_set,
            agent_problem: crate::settings::custom_agent_without_command(snapshot.user.layer(), snapshot.project.layer()).map(|file| match file {
                AgentFile::User => Scope::User,
                AgentFile::Project => Scope::Project,
            }),
        }
    }

    /// The value a key has when no file sets it: this machine's agent for the terminal's, the built-in one for the rest (#341).
    fn default_of(&self, key: &str) -> Option<Value> {
        match key {
            "terminal_agent" => Some(Value::Option(setting_catalogue::agent_index(self.machine))),
            _ => setting_catalogue::default_value(key),
        }
    }

    /// **What the Decision model row says under its description**: the sentence a decision is refused with when Remote is chosen and no key is set,
    /// or, on the project's tab, that it cannot be set there. `shown` is what the row shows.
    fn decision_note(&self, shown: Value) -> String {
        if self.dialog.scope == Scope::Project {
            return self.words.text(PROJECT_TAB_NOTE).to_owned();
        }
        if shown == Value::Option(setting_catalogue::decision_index(bevy_oracle::DecisionModel::Remote)) && !self.key_set {
            return bevy_oracle::REMOTE_WITHOUT_KEY.to_owned();
        }
        String::new()
    }

    /// **One setting as its row shows it**: the data the view's flags and texts read, and the value the control shows.
    fn row(&self, setting: &'static Setting) -> (Json, Value) {
        let words = self.words;
        let key = setting.key;
        let own = self.edited.get(key);
        let below = match self.dialog.scope {
            Scope::User => self.default_of(key),
            Scope::Project => self.user.get(key).or_else(|| self.default_of(key)),
        };
        let overridden = match self.dialog.scope {
            Scope::User => self.project.get(key),
            Scope::Project => None,
        }
        .filter(|_| key != "decision_model");
        let default_value = self.default_of(key);
        let shown = own.unwrap_or(below.unwrap_or(Value::On(false)));

        // **The Terminal agent row's extras** (#425): a problem line, a `Use Oh My Pi` button, the command and its field, and a choice
        // list that offers `Custom command` only with a command set.
        let is_agent = key == "terminal_agent";
        let command = self.edited.command();
        let editing = is_agent && self.dialog.command_editing;
        let offered = command.is_some() || shown == Value::Option(setting_catalogue::agent_index(TerminalAgent::Custom));
        let names = setting_catalogue::option_names_in(words, setting);
        let offered_names: Vec<&str> = if is_agent { names.iter().take(setting_catalogue::agent_choices(offered, TerminalAgent::Off).len()).copied().collect() } else { names };

        let (is_switch, is_size, is_grid, is_options, is_unreadable, on, number, selected) = match (setting.kind, shown) {
            (Kind::Switch, Value::On(on)) => (true, false, false, false, false, on, 0.0, 0),
            (Kind::Scale { min, max }, Value::Number(n)) if (min, max) == SIZE_SLIDER => (false, true, false, false, false, false, n, 0),
            (Kind::Scale { min, max }, Value::Number(n)) if (min, max) == GRID_STRENGTH_RANGE => (false, false, true, false, false, false, n, 0),
            (Kind::Options(_), Value::Option(i)) => (false, false, false, true, false, false, 0.0, i),
            _ => (false, false, false, false, true, false, 0.0, 0),
        };
        let row = json!({
            "key": key,
            "label": setting_catalogue::label_in(words, setting),
            "description": setting_catalogue::description_in(words, setting),
            "is_switch": is_switch,
            "is_size": is_size,
            "is_grid": is_grid,
            "is_options": is_options,
            "is_unreadable": is_unreadable,
            "on": on,
            "number": number,
            "selected": selected,
            "options": offered_names,
            "is_agent": is_agent,
            "agent_problem_user": is_agent && self.agent_problem == Some(Scope::User),
            "agent_problem_project": is_agent && self.agent_problem == Some(Scope::Project),
            "agent_problem_scope": self.agent_problem.map_or(0, Scope::index),
            "agent_can_fix": is_agent && self.agent_problem.is_some() && self.machine == TerminalAgent::OhMyPi,
            "agent_editing": editing,
            "agent_command": command.unwrap_or(""),
            "agent_shows_command": is_agent && !editing && command.is_some(),
            "agent_can_change": is_agent && !editing && command.is_some(),
            "agent_can_set": is_agent && !editing && command.is_none(),
            "is_collect": key == "collect_labels",
            "is_decision": key == "decision_model",
            "note": if key == "decision_model" { self.decision_note(shown) } else { String::new() },
            "is_interface": key == "interface_scale",
            "has_default": default_value.is_some(),
            "default": default_value.map_or_else(String::new, |d| setting_catalogue::say_in(words, setting, d)),
            "is_modified": own.is_some(),
            "is_overridden": overridden.is_some(),
            "overridden": overridden.map_or_else(String::new, |over| setting_catalogue::say_in(words, setting, over)),
        });
        (row, shown)
    }
}

/// **A write is the end of a move, never the middle of one**: a number from a slider counts only when it is final.
fn value_of(setting: &Setting, call: &ViewCall) -> Result<Option<Value>, String> {
    let value = call.args.get("value").ok_or("the control carried no value")?;
    let is_final = call.args.get("is_final").and_then(Json::as_bool).unwrap_or(true);
    Ok(match setting.kind {
        Kind::Switch => Some(Value::On(value.as_bool().ok_or("a switch carries true or false")?)),
        Kind::Scale { .. } => {
            if !is_final {
                return Ok(None);
            }
            Some(Value::Number(on_the_step(value.as_f64().ok_or("a slider carries a number")? as f32)))
        }
        Kind::Options(_) => Some(Value::Option(usize::try_from(value.as_u64().ok_or("a choice carries an option's place")?).map_err(|e| e.to_string())?)),
    })
}

/// **Put a control back to what its row shows**: a write the file refused leaves the control where the click moved it, and the source answers the
/// same value, so nothing would draw it again.
fn restore(commands: &mut Commands, control: Entity, shown: Option<Value>) {
    match shown {
        Some(Value::On(true)) => {
            commands.entity(control).insert(Checked);
        }
        Some(Value::On(false)) => {
            commands.entity(control).remove::<Checked>();
        }
        Some(Value::Number(n)) => {
            commands.entity(control).insert(SliderValue(n));
        }
        Some(Value::Option(i)) => {
            commands.entity(control).insert(ChoiceValue(i));
        }
        None => {}
    }
}

fn text_of<'a>(call: &'a ViewCall, name: &str) -> Result<&'a str, String> {
    call.args.get(name).and_then(Json::as_str).ok_or_else(|| format!("the call carried no `{name}`"))
}

fn add_verbs(app: &mut App) {
    app.add_view_verb("settings_set", |call: In<ViewCall>, mut writer: Writer, shown: Res<Shown>, mut commands: Commands| {
        let key = text_of(&call, "key")?;
        let setting = setting_catalogue::find(key).ok_or_else(|| format!("`{key}` is not a setting"))?;
        let Some(value) = value_of(setting, &call)? else { return Ok(()) };
        if !writer.set(key, Some(value)) {
            restore(&mut commands, call.node, shown.shown.get(key).copied());
        }
        Ok(())
    });
    app.add_view_verb("settings_reset", |call: In<ViewCall>, mut writer: Writer| {
        let key = text_of(&call, "key")?;
        let setting = setting_catalogue::find(key).ok_or_else(|| format!("`{key}` is not a setting"))?;
        writer.set(setting.key, None);
        Ok(())
    });
    app.add_view_verb("settings_scope", |call: In<ViewCall>, mut dialogs: Query<&mut SettingsDialog>| {
        let at = call.args.get("value").and_then(Json::as_u64).ok_or("the choice carried no place")?;
        if let Ok(mut dialog) = dialogs.single_mut() {
            dialog.scope = Scope::at(at);
            dialog.problem = None;
        }
        Ok(())
    });
    app.add_view_verb("settings_search", |call: In<ViewCall>, mut dialogs: Query<&mut SettingsDialog>| {
        let query = text_of(&call, "value")?;
        if let Ok(mut dialog) = dialogs.single_mut()
            && dialog.query != query
        {
            dialog.query = query.to_owned();
        }
        Ok(())
    });
    app.add_view_verb("settings_tab", |call: In<ViewCall>, mut dialogs: Query<&mut SettingsDialog>| {
        let tab = call.args.get("value").and_then(Json::as_u64).ok_or("the tabs carried no place")?;
        if let Ok(mut dialog) = dialogs.single_mut() {
            let tab = usize::try_from(tab).map_err(|e| e.to_string())?;
            if dialog.tab != tab {
                dialog.tab = tab;
            }
        }
        Ok(())
    });
    app.add_view_verb("settings_use_omp", |call: In<ViewCall>, mut writer: Writer| {
        let at = call.args.get("scope").and_then(Json::as_u64).ok_or("the button named no file")?;
        writer.set_in(Scope::at(at), "terminal_agent", Some(Value::Option(setting_catalogue::agent_index(TerminalAgent::OhMyPi))));
        Ok(())
    });
    app.add_view_verb("settings_edit_command", |_: In<ViewCall>, mut writer: Writer| {
        writer.edit_command(true);
        Ok(())
    });
    app.add_view_verb("settings_command", |call: In<ViewCall>, mut writer: Writer| {
        if call.args.get("is_final").and_then(Json::as_bool).unwrap_or(false) {
            writer.finish_command(text_of(&call, "value")?);
        }
        Ok(())
    });
    app.add_view_verb("settings_editor_source", |call: In<ViewCall>, mut writer: Writer| {
        if call.args.get("is_final").and_then(Json::as_bool).unwrap_or(false) {
            writer.finish_editor_source(text_of(&call, "value")?);
        }
        Ok(())
    });
    app.add_view_verb(
        "settings_project_config",
        |_: In<ViewCall>, dialogs: Query<Entity, With<SettingsDialog>>, mut asks: MessageWriter<crate::project_config::OpenProjectConfig>, mut commands: Commands| {
            for dialog in &dialogs {
                commands.entity(dialog).despawn();
            }
            asks.write(crate::project_config::OpenProjectConfig);
            Ok(())
        },
    );
    app.add_view_verb(
        "settings_keymap",
        |_: In<ViewCall>, dialogs: Query<Entity, With<SettingsDialog>>, mut asks: MessageWriter<crate::keymap_screen::OpenKeymap>, mut commands: Commands| {
            for dialog in &dialogs {
                commands.entity(dialog).despawn();
            }
            asks.write(crate::keymap_screen::OpenKeymap);
            Ok(())
        },
    );
    app.add_view_verb("settings_close", |_: In<ViewCall>, dialogs: Query<Entity, With<SettingsDialog>>, mut commands: Commands| {
        for dialog in &dialogs {
            commands.entity(dialog).insert(bevy_gooey::Leave);
        }
        Ok(())
    });
}

/// **And a click on the rail is final too**, though gooey calls it a change in progress: it sends no end, so the release is where the click is done.
/// The landing is compared with what the row shows now, which the screen keeps current.
fn a_click_on_the_rail_is_final(release: On<PointerRelease>, sliders: Query<(&SliderValue, &SettingKey), With<PercentReadout>>, shown: Res<Shown>, mut writer: Writer) {
    let Ok((value, key)) = sliders.get(release.entity) else { return };
    let landed = on_the_step(value.0);
    let shown_now = match shown.shown.get(key.0.as_str()) {
        Some(Value::Number(shown_now)) => *shown_now,
        _ => return,
    };
    if (landed - shown_now).abs() > f32::EPSILON {
        writer.set(&key.0, Some(Value::Number(landed)));
    }
}

/// A scale slider that was just built or whose value moved.
type PercentSlider = (With<PercentReadout>, Or<(Added<PercentReadout>, Changed<SliderValue>)>);

/// **Write each scale slider's readout as a percentage**, once it is built and whenever its value moves.
fn say_the_percentage(
    sliders: Query<(Entity, &SliderValue), PercentSlider>,
    children: Query<&Children>,
    mut readouts: Query<(&bevy_gooey::Role, &mut Text)>,
) {
    for (slider, value) in &sliders {
        let said = percent(value.0);
        for part in children.iter_descendants(slider) {
            if let Ok((role, mut text)) = readouts.get_mut(part)
                && *role == bevy_gooey::Role::SliderReadout
                && text.0 != said
            {
                text.0 = said.clone();
            }
        }
    }
}

/// **Where the keyboard focus was, in which row**, before the views were patched: the focused entity and the row it is in, so that a control that
/// goes can be followed by the row's own.
#[derive(Resource, Default)]
struct HeldFocus {
    focus: Option<(Entity, Entity)>,
}

/// **Note where the focus is**: inside which row of the screen, before the view is patched.
fn note_the_focus(focus: Option<Res<InputFocus>>, origins: Query<&bevy_gooey::ViewNodeOrigin>, parents: Query<&ChildOf>, mut held: ResMut<HeldFocus>) {
    held.focus = focus.as_deref().and_then(InputFocus::get).and_then(|focused| {
        let row = std::iter::once(focused).chain(parents.iter_ancestors(focused)).find(|entity| origins.get(*entity).is_ok_and(|o| o.view == VIEW && o.item_key.is_some()))?;
        Some((focused, row))
    });
}

/// **Focus never stays on a mark that is about to go** (#429): a keyboard Reset takes its own button away, and the focus would be left on a
/// despawned entity. It moves to the row's own control. Focus that was on something that goes is not set on a control that is not laid out yet
/// (gooey scrolls a list to follow a focus, and a node with no layout is at the list's top): [`land_the_focus`] sets it once it has its place. A
/// row that is asking for a command has its own field take the focus, so nothing is set here.
fn keep_the_focus(
    mut held: ResMut<HeldFocus>,
    mut focus: Option<ResMut<InputFocus>>,
    alive: Query<()>,
    dialogs: Query<&SettingsDialog>,
    children: Query<&Children>,
    controls: Query<&ComputedNode, With<SettingKey>>,
    mut commands: Commands,
) {
    let Some((was, row)) = held.focus.take() else { return };
    let Some(focus) = focus.as_deref_mut() else { return };
    if alive.contains(was) || focus.get() != Some(was) || !alive.contains(row) {
        return;
    }
    let control = children.iter_descendants(row).find(|part| controls.contains(*part));
    let editing = dialogs.single().is_ok_and(|dialog| dialog.command_editing);
    match control {
        Some(control) if !editing && controls.get(control).is_ok_and(|node| node.size().y > 0.0) => focus.set(control, FocusCause::Navigated),
        Some(control) if !editing => {
            focus.clear();
            commands.entity(control).insert(FocusWhenLaidOut);
        }
        _ => focus.clear(),
    }
}

/// Gives the keyboard focus to each [`FocusWhenLaidOut`] control the frame after layout placed it, if it is shown; one on a page that
/// is not shown never takes it.
fn land_the_focus(
    waiting: Query<(Entity, &ComputedNode, &InheritedVisibility), With<FocusWhenLaidOut>>,
    mut focus: Option<ResMut<InputFocus>>,
    mut commands: Commands,
) {
    for (entity, node, shown) in &waiting {
        if node.size().y <= 0.0 {
            continue;
        }
        if shown.get()
            && let Some(focus) = focus.as_deref_mut()
        {
            focus.set(entity, FocusCause::Navigated);
        }
        commands.entity(entity).remove::<FocusWhenLaidOut>();
    }
}
