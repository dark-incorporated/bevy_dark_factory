//! **The settings screen: every setting, searchable, with its default and a Reset** (UI-71, #249).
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
//! # Settings are files, and the screen only writes them
//!
//! A change is one key written into `settings.yaml` or `editor.yaml` ([`setting_catalogue::write_key`],
//! atomic, and a file that does not read is refused and left as it is). The editor's watcher
//! ([`crate::settings::sync_settings`]) reads the file back as it reads an edit made by hand, so the screen
//! has no second path to the running settings. The screen reads the two files when it is built, when one of its own
//! controls writes, and when the file's index says it changed (an edit made elsewhere shows here too): it polls nothing.

use std::path::PathBuf;

use bevy::ecs::spawn::{SpawnIter, SpawnWith};
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::ui::{Checked, ComputedNode, ScrollPosition};
use bevy::ecs::relationship::RelatedSpawner;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::picking::events::PointerRelease;
use bevy::ui_widgets::{SliderPrecision, SliderStep, SliderValue};
use bevy_gooey::{
    Activate, Cancel, ChoiceValue, TextHint, ValueChange, button, choice, dialog, heading, label, list, menu, observe, slider, tab_page, tabs, text_input,
    toggle,
};

use crate::project::Project;
use crate::setting_catalogue::{self, CATEGORIES, Kind, SCALE_STEP, Setting, Value};
use crate::settings::{AgentFile, FileNews, Heard, PROJECT_FILE, SettingsLayer, TerminalAgent, UserSettingsFile};

/// How many button-heights of settings the list shows before it scrolls.
const LIST_ROWS: f32 = 9.5;

/// Which file a change is written to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// `<config_dir>/Blueprint/settings.yaml`: the person's, for every project.
    #[default]
    User,
    /// `<project>/assets/blueprint/editor.yaml`: this project's, for everyone who opens it.
    Project,
}

/// Ask for the settings screen. Written by the chord and by the launcher's Settings button.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct OpenSettings;

/// The open screen's choices: which file, which tab, what was searched, and the last refusal.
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
    /// **The Terminal agent row is asking for a command** (#425): `Custom command` is not a choice until one is set, so the row spawns
    /// a field for it on demand and a final value saves the command and the choice together.
    pub command_editing: bool,
}

/// What the rows were last built from, so they are brought up to date only when it changes.
#[derive(Component, Default)]
struct Built {
    snapshot: Option<Snapshot>,
    /// The search the pages were built for: the settings listed follow from it alone.
    query: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    dialog: SettingsDialog,
    user: Layer,
    project: Layer,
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

/// A slider whose readout is a percentage: `1.25` reads `125%`. gooey draws a percentage only for a range
/// of 0 to 1, and a size runs from 75% to 200%, so the readout is written here, after gooey has written
/// the number ([`say_the_percentage`]).
#[derive(Component)]
struct PercentReadout;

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

/// The page of the tabs a [`Rows`] column lists: `0` is *All*.
#[derive(Component)]
struct Rows(usize);

/// The line that says why the screen cannot write, or what is wrong with a file.
#[derive(Component)]
struct ProblemLine;

/// **The line a Decision model row says what needs saying in** (DM-03, #454): that Remote is chosen with no key, or that this project's
/// file cannot choose it. Empty when there is nothing to say; kept current in place.
#[derive(Component)]
struct DecisionNote;

/// **The line under the Interface size row that says the window limits it** (#537): *Limited to 190% by this window.* Empty when the window holds
/// the choice. The choice itself is the stored one and is never rewritten; a bigger window gives it back.
#[derive(Component)]
struct InterfaceNote;

/// **The line under the Interface size row that states the smallest type's angle** (UX-34, #755): *The smallest
/// text is 20.0 arc minutes at 600 mm, under 25.* Drawn in the chrome's amber while it falls short, and in the quiet
/// label ink once it clears; the number follows the window and the interface size, because the same window on a 2x
/// display draws larger words and the row must say what is drawn.
#[derive(Component)]
struct TypeAngleNote;

/// The text of the dialog's problem line, which is neither a row's default nor the Decision model's note.
type ProblemText = (With<ProblemLine>, Without<LineDefault>, Without<DecisionNote>);
/// The text of the Decision model row's note.
type DecisionText = (With<DecisionNote>, Without<ProblemLine>, Without<LineDefault>);

/// **The screen's two kinds of line, as one parameter**: the dialog's problem line and the Decision model row's note.
#[derive(SystemParam)]
struct Notes<'w, 's> {
    problem: Query<'w, 's, &'static mut Text, ProblemText>,
    decision: Query<'w, 's, &'static mut Text, DecisionText>,
}

/// **Why a write of the decision model into the project's file is refused** (DM-03, #454).
const PROJECT_CANNOT_CHOOSE_THE_MODEL: &str =
    "Which decision model is used is your own choice: this project's file cannot make it, so nothing was written. Set Applies to Just me";

/// **What the Decision model row says on the project's tab**, where it cannot be changed.
const PROJECT_TAB_NOTE: &str = "This is the project's file, which cannot choose the decision model: it is set only in your own file (Applies to Just me).";

/// **What the Decision model row says under its description**: the sentence a decision is refused with when Remote is chosen and no key is set,
/// or, on the project's tab, that it cannot be set there. `shown` is what the row shows.
fn decision_note(shown: Value, scope: Scope, key_set: bool) -> String {
    if scope == Scope::Project {
        return PROJECT_TAB_NOTE.to_owned();
    }
    if shown == Value::Option(setting_catalogue::decision_index(bevy_oracle::DecisionModel::Remote)) && !key_set {
        return bevy_oracle::REMOTE_WITHOUT_KEY.to_owned();
    }
    String::new()
}

/// The control of a setting's row and the value the row shows it with, so a change moves it in place
/// and a click on a slider's rail is compared with what the row shows now.
#[derive(Component)]
struct SettingControl {
    key: &'static str,
    shown: Value,
}

/// A row built as "unreadable value": it has no control to move, so a change builds the rows again.
#[derive(Component)]
struct SettingUnreadable;

/// **The development-only row that names the editor's source checkout** (HC-06, #773): drawn in development mode and never in a release.
#[derive(Component)]
pub struct EditorSourceRow;

/// The line under a row's description, and what it holds now: the default, whether the file being edited
/// sets the key (the *Modified* mark and its Reset), and what the project says when it overrides it.
#[derive(Component, PartialEq)]
struct SettingLine {
    key: &'static str,
    own: bool,
    overridden: Option<Value>,
    default: Option<Value>,
}

/// The words of a row's line that are always there: *Default: ...*.
#[derive(Component)]
struct LineDefault;

/// **What the turn ledger holds now, under the "Learn from my use" row** (DL-01, #460): how many turns and how much disk, against the budget.
#[derive(Component)]
struct CollectionReadout;

/// A word or button of a row's line that comes and goes with the file: *Modified*, its Reset, or what the project says.
#[derive(Component)]
struct LineMark;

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
}

/// **The one way a control writes**: the key into the file of the scope being edited.
#[derive(SystemParam)]
struct Writer<'w, 's> {
    dialog: Query<'w, 's, &'static mut SettingsDialog>,
    files: Files<'w>,
}

impl Writer<'_, '_> {
    /// Sets `key` in the edited file, or takes it out with `None`; a refusal is kept for the screen to say.
    fn set(&mut self, key: &'static str, value: Option<Value>) {
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        // **The decision model is the person's own choice** (DM-03, #454): the project's file cannot make it, so a project-scope write
        // is refused here and says why, and nothing is written.
        if key == "decision_model" && dialog.scope == Scope::Project {
            dialog.problem = Some(PROJECT_CANNOT_CHOOSE_THE_MODEL.to_owned());
            dialog.writes += 1;
            return;
        }
        let outcome = match self.files.path(dialog.scope) {
            Some(path) => setting_catalogue::write_key(&path, key, value),
            None => Err("there is no file to write this to".to_owned()),
        };
        dialog.problem = outcome.err();
        dialog.writes += 1;
    }

    /// **Sets `key` in the file of `scope`**, whichever one the screen is editing (#425): the fix for a file that chose Custom with
    /// no command is written to that file, not to the one on screen.
    fn set_in(&mut self, scope: Scope, key: &'static str, value: Option<Value>) {
        let Ok(mut dialog) = self.dialog.single_mut() else { return };
        let outcome = match self.files.path(scope) {
            Some(path) => setting_catalogue::write_key(&path, key, value),
            None => Err("there is no file to write this to".to_owned()),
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
            None => Err("there is no file to write this to".to_owned()),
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
            None => Err("there is no file to write this to".to_owned()),
        };
        dialog.problem = outcome.err();
    }
}

pub struct SettingsScreenPlugin;

impl Plugin for SettingsScreenPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::project_index::ensure_outside(app);
        app.add_message::<OpenSettings>()
            .add_systems(Update, (chord, open, refresh, land_the_focus, clamp_the_scroll).chain())
            .add_systems(Update, (say_the_collection, say_the_interface_limit, say_the_smallest_types_angle))
            .add_systems(
                Update,
                // After gooey has written its own readout (the number), so the percentage is the last word.
                say_the_percentage.after(bevy_gooey::GooeySystems::Style),
            );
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

/// **The sentence the smallest type's angle is stated in** (UX-34, #755): the angle to a tenth of a minute and the
/// distance it was measured from, and, when it is short of [`LEAST_TYPE_ARCMINUTES`], how far short.
pub fn type_angle_sentence(arc_minutes: f32, distance_mm: f32) -> String {
    let short = LEAST_TYPE_ARCMINUTES - arc_minutes;
    if short > 0.0 {
        format!(
            "The smallest text is {arc_minutes:.1} arc minutes at {} mm, under {}: {short:.1} short.",
            distance_mm.round(),
            LEAST_TYPE_ARCMINUTES as u32
        )
    } else {
        format!("The smallest text is {arc_minutes:.1} arc minutes at {} mm.", distance_mm.round())
    }
}

/// **Keep the line under the Interface size row true** (UX-34, #755): the smallest role's angle, from the window as it
/// is laid out now and the sheet's stated viewing distance, in the chrome's amber while it falls short of
/// [`LEAST_TYPE_ARCMINUTES`] and the quiet ink once it clears. Nothing is written when neither the words nor the ink
/// moved.
fn say_the_smallest_types_angle(
    ui_scale: Option<Res<UiScale>>,
    mut notes: Query<(&mut Text, &mut TextColor), With<TypeAngleNote>>,
) {
    let Some(ui_scale) = ui_scale else { return };
    let metrics = crate::style::metrics();
    let said = type_angle_sentence(smallest_type_arc_minutes(metrics.r#type.hint, ui_scale.0, metrics.r#type.viewing_distance_mm), metrics.r#type.viewing_distance_mm);
    let short = smallest_type_arc_minutes(metrics.r#type.hint, ui_scale.0, metrics.r#type.viewing_distance_mm) < LEAST_TYPE_ARCMINUTES;
    // **Amber means a value you are changing right now, and a value under the bar is that** (#755): the row is not
    // an alarm (a file that does not read) and not the quiet label ink (a readout at rest).
    let ink = if short { crate::chrome::ink().accent } else { crate::chrome::ink().text };
    for (mut text, mut colour) in &mut notes {
        if text.0 != said {
            text.0.clone_from(&said);
        }
        if colour.0 != ink {
            colour.0 = ink;
        }
    }
}

/// **What the Interface size row says when the window cuts the choice down** (#537). A literal sentence, in the quiet label role like the rest of the row's lines.
pub fn interface_limit_sentence(effective: f32) -> String {
    // Rounded down, so the line never promises more than the window holds.
    format!("Limited to {}% by this window.", (effective * 100.0 + 0.001).floor())
}

/// **Keep the line under the Interface size row true**: the sentence while the window limits the choice, and nothing once it does not (a taller
/// window, a smaller text size, a smaller choice). It reads the window and the settings the fit system reads, through the same function, and
/// writes only when the words change.
fn say_the_interface_limit(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    mut notes: Query<&mut Text, With<InterfaceNote>>,
) {
    let (Ok(window), Some(settings)) = (windows.single(), settings) else { return };
    let fit = crate::surface::fit_interface_scale(window.width(), window.height(), settings.text_scale, settings.interface_scale);
    let said = if fit.limited { interface_limit_sentence(fit.effective) } else { String::new() };
    for mut text in &mut notes {
        if text.0 != said {
            text.0.clone_from(&said);
        }
    }
}

/// The ledger's collecting flag, the reason it stopped, its folder and its budget: what the readout's first sentence is made from.
type LedgerState = (bool, Option<String>, Option<PathBuf>, Option<u64>);

/// **What the collection readout last said it for**: the ledger's state and folder (what [`crate::turn_ledger::collection_sentence`] says first),
/// its budget, and the index generation of the folder it follows, so a frame where none of them moved reads nothing.
#[derive(Default)]
struct ReadoutSeen {
    shown: bool,
    state: Option<LedgerState>,
    generation: u64,
}

/// **Keep the readout under the collection row true**: the turns written, the disk they take and the budget, or why nothing is kept. Only
/// runs while the Settings screen has the row on screen. **It is recomputed when the ledger file's stamp moves** (#538; `COLLECTION_READOUT_EVERY`
/// retired): the labels folder is outside the project, so `OutsideFiles` follows `turns.jsonl` there, and the readout is made again (a read of
/// the ledger and a sum of the bytes under the folder, which `TurnLedger::usage` says is not for a frame) when that stamp, the ledger's state or its
/// budget changes, and when the row first appears. **A picture written without a ledger line is not seen until the ledger moves, so the byte count can
/// lag it.** That the ledger's stamp is enough was assumed, not measured, and the readout can lag the ledger by the index's sweep and debounce.
fn say_the_collection(
    ledger: Option<Res<crate::turn_ledger::TurnLedger>>,
    mut outside: ResMut<crate::project_index::OutsideFiles>,
    mut texts: Query<&mut Text, With<CollectionReadout>>,
    mut seen: Local<ReadoutSeen>,
) {
    if texts.is_empty() {
        seen.shown = false;
        return;
    }
    let dir = ledger.as_deref().and_then(crate::turn_ledger::TurnLedger::dir).map(std::path::Path::to_path_buf);
    // Idempotent: the audit row follows the same folder and unfollows it when collection goes off, so the readout asks again while it shows.
    if let Some(dir) = &dir {
        outside.follow(dir, &[crate::turn_store::LEDGER_FILE]);
    }
    let generation = dir.as_deref().map_or(0, |d| outside.generation(d));
    let state = ledger.as_deref().map(|l| (l.collecting(), l.stopped().map(str::to_owned), dir.clone(), l.budget()));
    if seen.shown && seen.state == state && seen.generation == generation {
        return;
    }
    seen.shown = true;
    seen.state = state;
    seen.generation = generation;
    let said = crate::turn_ledger::collection_sentence(ledger.as_deref());
    for mut text in &mut texts {
        if text.0 != said {
            text.0 = said.clone();
        }
    }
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

fn open(
    mut asks: MessageReader<OpenSettings>,
    existing: Query<(), With<SettingsDialog>>,
    files: Files,
    dev: Option<Res<crate::dev_mode::DevMode>>,
    mut commands: Commands,
) {
    if asks.read().count() == 0 || !existing.is_empty() {
        return;
    }
    let available = scopes(&files);
    let has_project = files.project().is_some();
    let state = SettingsDialog { scope: available.first().copied().unwrap_or_default(), ..default() };
    // The text the development-only row opens with: the person's file's `editor_source`, or empty.
    let editor_source: Option<String> = dev.is_some().then(|| {
        Layer::of(files.user().as_ref())
            .layer()
            .and_then(|layer| layer.editor_source.as_ref())
            .map_or_else(String::new, |path| path.display().to_string())
    });
    let tab_names: Vec<String> = std::iter::once("All".to_owned()).chain(CATEGORIES.iter().map(|c| (*c).to_owned())).collect();
    let pages: Vec<usize> = (0..tab_names.len()).collect();

    commands
        .spawn((dialog(), Name::new("settings"), state, Built::default()))
        .observe(|cancel: On<Cancel>, mut keyboard: ResMut<ButtonInput<KeyCode>>, mut commands: Commands| {
            // **The `Esc` that closes this is this dialog's alone** (#286): taken, so the editor's
            // own `Esc` (back out, ask to leave) does not also read it in the same frame.
            crate::confirm::take(&mut keyboard, KeyCode::Escape);
            commands.entity(cancel.entity).insert(bevy_gooey::Leave);
        })
        .with_children(|dialog| {
            dialog
                .spawn(bevy_gooey::sized_panel(bevy_gooey::CardWidth::Text(crate::launcher::DIALOG_CARD_TEXT_SIZES)))
                .with_children(|card| {
                    card.spawn(heading("Settings"));
                    if available.len() > 1 {
                        card.spawn((
                            choice("Applies to", ["Just me", "This project"], 0),
                            observe(|c: On<ValueChange<usize>>, mut dialogs: Query<&mut SettingsDialog>| {
                                if let Ok(mut d) = dialogs.single_mut() {
                                    d.scope = if c.value == 0 { Scope::User } else { Scope::Project };
                                    d.problem = None;
                                }
                            }),
                        ));
                    }
                    card.spawn((
                        text_input("Search settings", ""),
                        TextHint("a word, like grid".into()),
                        observe(|c: On<ValueChange<String>>, mut dialogs: Query<&mut SettingsDialog>| {
                            if let Ok(mut d) = dialogs.single_mut()
                                && d.query != c.value
                            {
                                d.query = c.value.clone();
                            }
                        }),
                    ));
                    card.spawn((label(""), ProblemLine));
                    // **The editor's own source checkout is a row in development mode only** (HC-06, #773): the person's file names it, and a
                    // release ignores the key (`SettingsLayer` still reads it, so one file reads the same in every build).
                    if let Some(checkout) = &editor_source {
                        card.spawn((
                            text_input("Editor source checkout", checkout.clone()),
                            TextHint("an absolute path to a bevy_dark_factory checkout".into()),
                            EditorSourceRow,
                            observe(|c: On<ValueChange<String>>, mut w: Writer| {
                                if c.is_final {
                                    w.finish_editor_source(&c.value);
                                }
                            }),
                        ));
                    }
                    card.spawn((
                        tabs(
                            tab_names,
                            0,
                            Children::spawn(SpawnIter(pages.into_iter().map(|page| (tab_page(()), Rows(page))))),
                        ),
                        observe(|c: On<ValueChange<usize>>, mut dialogs: Query<&mut SettingsDialog>| {
                            if let Ok(mut d) = dialogs.single_mut() {
                                d.tab = c.value;
                            }
                        }),
                    ));
                    card.spawn(menu()).with_children(|actions| {
                        if has_project {
                            actions.spawn((
                                button("Project configuration"),
                                observe(
                                    |_: On<Activate>,
                                     dialogs: Query<Entity, With<SettingsDialog>>,
                                     mut asks: MessageWriter<crate::project_config::OpenProjectConfig>,
                                     mut commands: Commands| {
                                        for dialog in &dialogs {
                                            commands.entity(dialog).despawn();
                                        }
                                        asks.write(crate::project_config::OpenProjectConfig);
                                    },
                                ),
                            ));
                        }
                        actions.spawn((
                            button("Keymap"),
                            observe(
                                |_: On<Activate>,
                                 dialogs: Query<Entity, With<SettingsDialog>>,
                                 mut asks: MessageWriter<crate::keymap_screen::OpenKeymap>,
                                 mut commands: Commands| {
                                    for dialog in &dialogs {
                                        commands.entity(dialog).despawn();
                                    }
                                    asks.write(crate::keymap_screen::OpenKeymap);
                                },
                            ),
                        ));
                        actions.spawn((
                            button("Close"),
                            observe(|_: On<Activate>, dialogs: Query<Entity, With<SettingsDialog>>, mut commands: Commands| {
                                for dialog in &dialogs {
                                    commands.entity(dialog).insert(bevy_gooey::Leave);
                                }
                            }),
                        ));
                    });
                });
        });
}

/// A setting's control and what it shows: a switch is `Checked`, a slider has a value, a choice has an option.
type ControlState = (Entity, &'static mut SettingControl, Option<&'static mut ChoiceValue>, Option<&'static SliderValue>, Has<Checked>);

/// **Follow what the rows are built from**: a choice, a search, or either file.
///
/// A search changes which settings are listed, so it builds the pages again. The **Terminal agent row** (#425) holds more than its
/// choice: a problem line, a `Use Oh My Pi` button, its command and the field `command_editing` opens, in an [`AgentSlot`] under the
/// control, and the choices it offers. When what they were built from changes, the slot's children are replaced where they stand,
/// and the control is replaced only if the choices it offers changed: the row, its siblings, the list's scroll offset and the focus
/// stay. Anything
/// else (a write from a control, a Reset, an edit made by hand, the Applies-to choice) changes only what a row shows: the
/// control's value and the line's *Modified* mark, Reset and project note are updated where they stand, so
/// the list keeps its scroll offset, its focus and its layout (#429).
#[allow(clippy::too_many_arguments)]
fn refresh(
    mut news: FileNews,
    files: Files,
    mut dialogs: Query<(Ref<SettingsDialog>, &mut Built)>,
    pages: Query<(Entity, &Rows)>,
    mut notes: Notes,
    mut controls: Query<ControlState>,
    mut lines: Query<(Entity, &mut SettingLine, &Children)>,
    mut defaults: Query<&mut Text, (With<LineDefault>, Without<ProblemLine>)>,
    marks: Query<(), With<LineMark>>,
    unreadable: Query<(), With<SettingUnreadable>>,
    mut heard: Local<Heard>,
    mut focus: Option<ResMut<InputFocus>>,
    parents: Query<&ChildOf>,
    mut slots: Query<(Entity, &mut AgentSlot, &ChildOf)>,
    children: Query<&Children>,
    mut commands: Commands,
) {
    // **Read before the dialog is looked for**, so the cursor over the messages moves on while the screen is closed.
    let moved = news.moved(&mut heard, files.user().as_deref(), files.project().as_deref());
    let Ok((dialog, mut built)) = dialogs.single_mut() else { return };
    if !moved.any() && !dialog.is_changed() && built.snapshot.is_some() {
        return;
    }
    // The tab is not part of what the rows are built from (every tab's page is built), so turning one rebuilds nothing.
    // **Only the file that moved is read again**; the screen's own build and write (`dialog.is_changed()`) read both.
    let previous = built.snapshot.as_ref().filter(|_| !dialog.is_changed());
    let user = Layer::follow(files.user().as_ref(), previous.map(|s| &s.user), moved.user);
    let project = Layer::follow(files.project().as_ref(), previous.map(|s| &s.project), moved.project);
    let snapshot = Snapshot { dialog: SettingsDialog { tab: 0, ..(*dialog).clone() }, user, project };
    if built.snapshot.as_ref() == Some(&snapshot) {
        return;
    }

    // What is wrong, said once at the top: a refused write, or the file being edited not reading.
    let edited = match dialog.scope {
        Scope::User => &snapshot.user,
        Scope::Project => &snapshot.project,
    };
    let said = dialog
        .problem
        .clone()
        .or_else(|| match edited {
            Layer::Unreadable(why) => Some(format!("{why}; nothing is written until it reads")),
            Layer::Unavailable => Some("there is no file to edit here: no project is open".to_owned()),
            _ => None,
        })
        .unwrap_or_default();
    for mut text in &mut notes.problem {
        if text.0 != said {
            text.0 = said.clone();
        }
    }

    // What each row shows: the value the edited layer sets, else the one it inherits.
    //
    // **The inherited value is this machine's default for the terminal's agent** (#341), because that
    // is the value the terminal is using: a machine with `omp` installed starts with it chosen, and a
    // screen saying `Off` beside a pane offering `Invoke Agent` would be two answers to one question.
    // Every other key's default is the built-in one, which no machine answers.
    let default_of = |key: &str| match key {
        "terminal_agent" => Some(Value::Option(crate::setting_catalogue::agent_index(files.machine_agent()))),
        _ => setting_catalogue::default_value(key),
    };
    // One setting as a row shows it: what the edited file sets, what it shows, what the project overrides, the default.
    let view = |setting: &'static Setting| {
        let own = edited.get(setting.key);
        let below = match dialog.scope {
            Scope::User => default_of(setting.key),
            Scope::Project => snapshot.user.get(setting.key).or_else(|| default_of(setting.key)),
        };
        let overridden = match dialog.scope {
            Scope::User => snapshot.project.get(setting.key),
            Scope::Project => None,
        };
        (own, below.unwrap_or(Value::On(false)), overridden.filter(|_| setting.key != "decision_model"), default_of(setting.key))
    };
    // **The Decision model row's note**, from what the row shows, the tab, and whether a key is set.
    let key_set = files.decisions.as_deref().is_some_and(|d| d.endpoints.key.is_some());
    let note_of = |setting: &'static Setting, shown: Value| -> String {
        if setting.key == "decision_model" { decision_note(shown, dialog.scope, key_set) } else { String::new() }
    };

    // **The Terminal agent row's extras** (#425): a problem line, a `Use Oh My Pi` button, the command and its field, and a choice
    // list that offers `Custom command` only with a command set. They are spawned with the row, and replaced where they stand (below)
    // when what they are built from changes.
    let agent_problem = crate::settings::custom_agent_without_command(snapshot.user.layer(), snapshot.project.layer()).map(|file| match file {
        AgentFile::User => (Scope::User, "your settings file".to_owned()),
        AgentFile::Project => (Scope::Project, "this project's settings file".to_owned()),
    });
    let agent_of = |setting: &'static Setting| {
        (setting.key == "terminal_agent").then(|| {
            let (own, below, ..) = view(setting);
            AgentRow {
                has_command: edited.command().is_some(),
                command: edited.command().map(str::to_owned),
                editing: dialog.command_editing,
                problem: agent_problem.clone(),
                omp_installed: files.machine_agent() == TerminalAgent::OhMyPi,
                offered: edited.command().is_some() || own.unwrap_or(below) == Value::Option(setting_catalogue::agent_index(TerminalAgent::Custom)),
            }
        })
    };
    let agent_setting = setting_catalogue::find("terminal_agent");
    let agent = agent_setting.and_then(agent_of);

    // The rows stand when the same settings are listed; they are built again when a search lists others, or
    // when a control cannot show what its row now holds (a row built as "unreadable value", or a kind that
    // does not match).
    let mut rebuild = built.query.as_deref() != Some(dialog.query.as_str()) || !unreadable.is_empty();
    let mut switches: Vec<(Entity, bool)> = Vec::new();
    let mut sliders: Vec<(Entity, f32)> = Vec::new();
    if !rebuild {
        for (entity, mut control, choice, slider, checked) in &mut controls {
            let Some(setting) = setting_catalogue::find(control.key) else {
                rebuild = true;
                break;
            };
            let (own, below, _, _) = view(setting);
            let shown = own.unwrap_or(below);
            let matched = match (setting.kind, shown) {
                (Kind::Switch, Value::On(on)) => {
                    if on != checked {
                        switches.push((entity, on));
                    }
                    true
                }
                (Kind::Scale { .. }, Value::Number(n)) => slider.is_some_and(|s| {
                    if s.0 != n {
                        sliders.push((entity, n));
                    }
                    true
                }),
                (Kind::Options(_), Value::Option(i)) => choice.is_some_and(|mut c| {
                    if c.0 != i {
                        c.0 = i;
                    }
                    true
                }),
                _ => false,
            };
            if !matched {
                rebuild = true;
                break;
            }
            if control.shown != shown {
                control.shown = shown;
            }
        }
    }

    if rebuild {
        for (page, Rows(tab)) in &pages {
            commands.entity(page).despawn_children();
            let category = tab.checked_sub(1).and_then(|i| CATEGORIES.get(i)).copied();
            let found = setting_catalogue::search(&dialog.query, category);
            if found.is_empty() {
                commands.entity(page).with_children(|rows| {
                    rows.spawn(label(format!("No setting matches \"{}\".", dialog.query.trim())));
                });
                continue;
            }
            let rows: Vec<_> = found
                .into_iter()
                .map(|setting| {
                    let (own, below, overridden, default_value) = view(setting);
                    setting_row(setting, own, below, overridden, default_value, agent_of(setting), note_of(setting, own.unwrap_or(below)))
                })
                .collect();
            // A list, so a tab with more settings than the window is tall scrolls instead of running off it.
            commands.entity(page).with_children(|p| {
                p.spawn(list(LIST_ROWS, Children::spawn(SpawnIter(rows.into_iter()))));
            });
        }
        built.query = Some(dialog.query.clone());
    } else {
        if let Some(setting) = setting_catalogue::find("decision_model") {
            let (own, below, ..) = view(setting);
            let want = note_of(setting, own.unwrap_or(below));
            for mut text in &mut notes.decision {
                if text.0 != want {
                    text.0.clone_from(&want);
                }
            }
        }
        for (entity, n) in sliders {
            commands.entity(entity).insert(SliderValue(n));
        }
        for (entity, on) in switches {
            if on {
                commands.entity(entity).insert(Checked);
            } else {
                commands.entity(entity).remove::<Checked>();
            }
        }
        for (entity, mut line, kids) in &mut lines {
            let Some(setting) = setting_catalogue::find(line.key) else { continue };
            let (own, _, overridden, default_value) = view(setting);
            if line.default != default_value {
                line.default = default_value;
                for kid in kids.iter() {
                    if let Ok(mut text) = defaults.get_mut(kid) {
                        text.0 = default_text(setting, default_value);
                    }
                }
            }
            // Only the marks come and go: the default's label, the line and the row stay where they are.
            if line.own != own.is_some() || line.overridden != overridden {
                line.own = own.is_some();
                line.overridden = overridden;
                // **Focus never stays on a mark that is about to go** (#429): a keyboard Reset takes its own button away,
                // and the focus would be left on a despawned entity. It moves to the row's own control.
                let going: Vec<Entity> = kids.iter().filter(|kid| marks.contains(*kid)).collect();
                if let Some(focus) = focus.as_deref_mut()
                    && focus.get().is_some_and(|held| going.contains(&held))
                {
                    let key = line.key;
                    // **The control under this row**, not the first with the key: every tab's page is built, and the All page and a
                    // category page share keys, so a global find could land the focus on a control on a tab that is not shown.
                    let row = parents.get(entity).ok().map(ChildOf::parent);
                    let mine = controls.iter().find(|(control, held, ..)| held.key == key && parents.get(*control).ok().map(ChildOf::parent) == row);
                    match mine {
                        Some((control, ..)) => focus.set(control, FocusCause::Navigated),
                        None => focus.clear(),
                    }
                }
                for kid in going {
                    commands.entity(kid).despawn();
                }
                commands.entity(entity).with_children(|line| {
                    if own.is_some() {
                        line.spawn(modified_mark());
                        line.spawn(reset_button(setting));
                    }
                    if let Some(over) = overridden {
                        line.spawn(project_note(setting, over));
                    }
                });
            }
        }
        // **The Terminal agent row follows its state where it stands** (#425): the slot's children are replaced, and the choice only
        // when the choices it offers changed (`Custom command` appears with a command). The row and the other rows are untouched, so
        // the list keeps its scroll offset. Focus that was on something that goes is not set on a control that is not laid out yet
        // (gooey scrolls a list to follow a focus, and a node with no layout is at the list's top): it is cleared, and
        // [`land_the_focus`] sets it once the new control, or the command field the row has just opened, has its place. A control that
        // stays takes the focus at once.
        if let (Some(agent), Some(setting)) = (&agent, agent_setting) {
            for (slot, mut built_with, slot_of) in &mut slots {
                if built_with.0 == *agent {
                    continue;
                }
                let row = slot_of.parent();
                let old_control = controls.iter().find(|(control, held, ..)| held.key == setting.key && parents.get(*control).ok().map(ChildOf::parent) == Some(row)).map(|(control, ..)| control);
                let mut going: Vec<Entity> = children.iter_descendants(slot).collect();
                let mut control = old_control;
                if built_with.0.offered != agent.offered
                    && let Some(old) = old_control
                {
                    let (own, below, ..) = view(setting);
                    let shown = own.unwrap_or(below);
                    if let Value::Option(i) = shown {
                        let new = commands.spawn(choice_control(setting, agent_choices_of(agent), i, shown)).id();
                        commands.entity(row).insert_children(0, &[new]);
                        commands.entity(old).despawn();
                        going.push(old);
                        control = Some(new);
                    }
                }
                if let Some(focus) = focus.as_deref_mut()
                    && focus.get().is_some_and(|held| going.contains(&held))
                {
                    match control {
                        Some(control) if !agent.editing && Some(control) == old_control && !going.contains(&control) => focus.set(control, FocusCause::Navigated),
                        Some(control) if !agent.editing => {
                            focus.clear();
                            commands.entity(control).insert(FocusWhenLaidOut);
                        }
                        _ => focus.clear(),
                    }
                }
                built_with.0 = agent.clone();
                let extras = agent.clone();
                commands.entity(slot).despawn_children().insert(Children::spawn(SpawnWith(move |slot: &mut RelatedSpawner<ChildOf>| spawn_agent_extras(slot, &extras))));
            }
        }
    }
    built.snapshot = Some(snapshot);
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

/// **What the Terminal agent row shows beyond its choice** (#425).
#[derive(Clone, Debug, PartialEq)]
struct AgentRow {
    /// The file being edited sets a command, so `Custom command` is a choice.
    has_command: bool,
    /// That command, shown so it can be read and changed.
    command: Option<String>,
    /// The row's command field is open.
    editing: bool,
    /// The scope and the words for a file that chose Custom with no command.
    problem: Option<(Scope, String)>,
    /// The agent is installed on this machine, so the problem has a one-press fix.
    omp_installed: bool,
    /// `Custom command` is among the choices: a command is set, or it is the choice the file holds (so the row never misreports what
    /// is in use). The one thing about the choices that changes the control's structure.
    offered: bool,
}

/// **What the Terminal agent row's extras were built from**, kept on the container they are children of, so a change to it replaces
/// those children where they stand (#425, #429).
#[derive(Component)]
struct AgentSlot(AgentRow);

/// The choices the Terminal agent row offers.
fn agent_choices_of(agent: &AgentRow) -> Vec<&'static str> {
    setting_catalogue::agent_choices(agent.offered, TerminalAgent::Off).to_vec()
}

/// One setting's choice and what it carries: the control [`refresh`] keeps current, and the write a step of it makes.
fn choice_control(setting: &'static Setting, offered: Vec<&'static str>, i: usize, shown: Value) -> impl Bundle {
    let key = setting.key;
    (
        choice(setting.label, offered, i),
        SettingControl { key, shown },
        observe(move |c: On<ValueChange<usize>>, mut w: Writer| w.set(key, Some(Value::Option(c.value)))),
    )
}

/// **A control that takes the focus once it has its place** (#429): the Terminal agent row's command field, and its choice when the
/// field's Enter replaced it. Focus set on a node before layout has placed it makes a list scroll to its top.
#[derive(Component)]
struct FocusWhenLaidOut;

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

/// **The Terminal agent row's extras**: the problem with its one-press fix, the command and the way to set it.
fn spawn_agent_extras(row: &mut RelatedSpawner<ChildOf>, agent: &AgentRow) {
    if let Some((scope, file)) = &agent.problem {
        row.spawn(label(format!("Problem: {file} chooses a Custom agent but sets no terminal_agent_command, so no agent can start.")));
        if agent.omp_installed {
            let scope = *scope;
            row.spawn((
                button("Use Oh My Pi, which is installed"),
                observe(move |_: On<Activate>, mut w: Writer| {
                    w.set_in(scope, "terminal_agent", Some(Value::Option(setting_catalogue::agent_index(TerminalAgent::OhMyPi))));
                }),
            ));
        }
    }
    if agent.editing {
        row.spawn((
            text_input("Custom command", agent.command.clone().unwrap_or_default()),
            TextHint("a program, like claude --mcp-config $DARK_FACTORY_MCP_CONFIG".into()),
            FocusWhenLaidOut,
            observe(|c: On<ValueChange<String>>, mut w: Writer| {
                if c.is_final {
                    w.finish_command(&c.value);
                }
            }),
        ));
    } else {
        if let Some(command) = &agent.command {
            row.spawn(label(format!("Command: {command}")));
        }
        let words = if agent.has_command { "Change command" } else { "Custom command…" };
        row.spawn((button(words), observe(|_: On<Activate>, mut w: Writer| w.edit_command(true))));
    }
}

/// One setting: its control, what it does, its default, whether it is modified and the Reset.
///
/// **The row is built once and then kept up to date in place** ([`refresh`]): the control carries
/// [`SettingControl`] and the line under the description [`SettingLine`], so a change to the file moves the
/// control's value and swaps the line's marks without the list being built again (#429).
fn setting_row(
    setting: &'static Setting,
    own: Option<Value>,
    below: Value,
    overridden: Option<Value>,
    default_value: Option<Value>,
    agent: Option<AgentRow>,
    note: String,
) -> impl Bundle {
    let shown = own.unwrap_or(below);
    let key = setting.key;
    let has_own = own.is_some();
    (
        bevy_gooey::column(0.0),
        bevy_gooey::Spacing { margin: crate::chrome::margin_bottom(crate::chrome::STEP_GROUP), ..default() },
        Children::spawn(SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
            match (setting.kind, shown) {
                (Kind::Switch, Value::On(on)) => {
                    row.spawn((
                        toggle(setting.label, on),
                        SettingControl { key, shown },
                        observe(move |c: On<ValueChange<bool>>, mut w: Writer| w.set(key, Some(Value::On(c.value)))),
                    ));
                }
                (Kind::Scale { min, max }, Value::Number(n)) => {
                    let mut control = row.spawn((
                        slider(setting.label, n, min..=max),
                        PercentReadout,
                        SettingControl { key, shown },
                        // **A write is the end of a move, never the middle of one.** A write on every frame of
                        // a drag would move the slider under the pointer. A key press and the end of a drag are final.
                        observe(move |c: On<ValueChange<f32>>, mut w: Writer| {
                            if c.is_final {
                                w.set(key, Some(Value::Number(on_the_step(c.value))));
                            }
                        }),
                        // **And a click on the rail is final too**, though gooey calls it a change in
                        // progress: it sends no end, so the release is where the click is done. The landing is
                        // compared with what the row shows now, which the screen keeps current.
                        observe(move |release: On<PointerRelease>, sliders: Query<(&SliderValue, &SettingControl)>, mut w: Writer| {
                            if let Ok((value, control)) = sliders.get(release.entity) {
                                let landed = on_the_step(value.0);
                                let shown_now = match control.shown {
                                    Value::Number(shown_now) => shown_now,
                                    _ => n,
                                };
                                if (landed - shown_now).abs() > f32::EPSILON {
                                    w.set(key, Some(Value::Number(landed)));
                                }
                            }
                        }),
                    ));
                    // Inserted over the slider's own step (a twentieth of its range) rather than named in the
                    // bundle, which would hold the component twice.
                    control.insert((SliderStep(SCALE_STEP), SliderPrecision(SLIDER_DECIMALS)));
                }
                (Kind::Options(names), Value::Option(i)) => {
                    // **`Custom command` is a choice only once a command is set** (#425), so no step of the row can save it without one.
                    let offered = match &agent {
                        Some(agent) => agent_choices_of(agent),
                        None => names.to_vec(),
                    };
                    row.spawn(choice_control(setting, offered, i, shown));
                }
                _ => {
                    row.spawn((label(format!("{}: unreadable value", setting.label)), SettingUnreadable));
                }
            }
            if let Some(agent) = agent {
                row.spawn((
                    bevy_gooey::column(0.0),
                    AgentSlot(agent.clone()),
                    Children::spawn(SpawnWith(move |slot: &mut RelatedSpawner<ChildOf>| spawn_agent_extras(slot, &agent))),
                ));
            }
            row.spawn(label(setting.description));
            if key == "collect_labels" {
                row.spawn((label(crate::turn_ledger::collection_sentence(None)), CollectionReadout));
            }
            if key == "decision_model" {
                row.spawn((label(note), DecisionNote));
            }
            if key == "interface_scale" {
                row.spawn((label(String::new()), InterfaceNote));
                // **The smallest type, stated in arc minutes** (UX-34, #755), under the row that moves it: the angle
                // follows the interface size, and amber says it is under the 25' target.
                row.spawn((label(String::new()), TextColor(crate::chrome::ink().accent), TypeAngleNote));
            }
            row.spawn((
                (bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), wrap: Some(FlexWrap::Wrap), ..default() }), crate::chrome::Gap::Group.class()),
                SettingLine { key, own: has_own, overridden, default: default_value },
                line_children(setting, has_own, overridden, default_value),
            ));
        })),
    )
}

/// What is on a row's line: the default, then, when the file being edited sets the key, *Modified* and its
/// Reset, and, when the project overrides it, what the project says.
fn line_children(setting: &'static Setting, own: bool, overridden: Option<Value>, default_value: Option<Value>) -> impl Bundle {
    Children::spawn(SpawnWith(move |line: &mut RelatedSpawner<ChildOf>| {
        line.spawn(default_label(setting, default_value));
        if own {
            line.spawn(modified_mark());
            line.spawn(reset_button(setting));
        }
        if let Some(over) = overridden {
            line.spawn(project_note(setting, over));
        }
    }))
}

fn default_label(setting: &'static Setting, default_value: Option<Value>) -> impl Bundle {
    (label(default_text(setting, default_value)), LineDefault)
}

fn default_text(setting: &'static Setting, default_value: Option<Value>) -> String {
    default_value.map_or_else(String::new, |d| format!("Default: {}", setting_catalogue::say(setting, d)))
}

fn modified_mark() -> impl Bundle {
    (label("Modified"), LineMark)
}

fn reset_button(setting: &'static Setting) -> impl Bundle {
    let key = setting.key;
    (button(format!("Reset {}", setting.label)), LineMark, observe(move |_: On<Activate>, mut w: Writer| w.set(key, None)))
}

fn project_note(setting: &'static Setting, over: Value) -> impl Bundle {
    (label(format!("This project sets it to {}", setting_catalogue::say(setting, over))), LineMark)
}
