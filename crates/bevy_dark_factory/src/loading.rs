//! **The loading screen: a project opened as named stages** (UI-20, #221).
//!
//! `bevy_dark_factory <root> --door kit` used to open the project on the main thread before the window existed, so
//! a big project was a window that did not answer. [`Screen::Loading`] opens it on a thread
//! ([`crate::args::open_staged`], which tells each [`Stage`] as it starts) while the screen answers:
//!
//! * **under [`LoadTiming::spinner_after`] (1 s) nothing shows**: a project that opens at once is never flashed;
//! * **from then, a spinner and the stage's name**;
//! * **from [`LoadTiming::progress_after`] (10 s), a percent-done bar** with "N of M: stage", the stages being
//!   known from the start ([`Stage::ALL`]).
//!
//! **When it ends, a report card** (UI-21, #222) lists every file of the project that does not read, one row each
//! with the file, the field and why ([`report`]: [`blueprint_model::reload_check`] over the files the reload
//! contract names), with **Open anyway** and **Back**. A project whose files all read goes straight to the editor
//! (by way of the hand-over below).
//!
//! Cancel returns to the launcher. An open only reads, so there is nothing to undo: the thread is left to finish
//! and its answer is dropped, and a test pins that the project's files are byte-identical afterwards. A project that
//! will not open stays on this screen with the reason and a Back button, and the reason is on the terminal too.
//!
//! The chooser's own open (a kit and a map picked on the menu) is still synchronous: it is one frame of a project
//! already chosen, and it moves into the workbench (UI-30) rather than through here.
//!
//! # The hand-over is a stage too (#430)
//!
//! The editor builds its panels, strip and map on the main thread in the frames after this screen hands over, and
//! that holds the window for longer than a frame (measured headless on an empty project: 105 ms and 27 ms for the first
//! two frames, against 3 ms once idle; a real window adds drawing). It cannot move to a thread, so it is told before it
//! starts: [`Stage::BuildEditor`], "Building the editor", is on screen for [`HANDOFF_FRAMES`] drawn frames
//! ([`Entering`]) and **always shows**, past the 1 s threshold, because the stall is certain. **Open anyway** hands
//! over the same way.
//!
//! # What is not a stage yet
//!
//! The issue names six stages. The five here are the ones an open runs; the thumbnails and the family crates are
//! built after the editor's screen is up, by systems that do not run in the loader, so naming them here would be a
//! stage with nothing in it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy_gooey::{Progress, ProgressText, ViewApp as _, ViewCall, ViewRoot, toast, toast_alert};
use serde_json::{Value, json};

use blueprint_model::problem::{Detail, Location, Problem};
use blueprint_model::reload::{self, Base};
use blueprint_model::reload_check::{self, Check};

use crate::args::Opened;
use crate::project::Stage;
use crate::screen::Screen;
use crate::style::{Timing, TimingAppExt, TimingsSeen, timing_duration};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// What to open: the argv [`crate::args::open`] reads. Inserted by `main` for a command line that names a door.
#[derive(Resource, Clone, Debug)]
pub struct LoadRequest(pub Vec<String>);

/// A pause as each stage starts, before its work, so a project that opens at once can be watched; the same pause for every
/// stage. `main` sets it from `BLUEPRINT_LOAD_STAGE_DELAY_MS`; a test sets it to make the phases visible.
#[derive(Resource, Clone, Copy, Debug)]
pub struct StageDelay(pub Duration);

/// **How long a project may take to open before the screen shows a spinner** (HC-08, #775; `metrics.timing`).
pub const SPINNER_AFTER: Timing = Timing("loading.spinner_after_s");
/// **How long before the spinner becomes a percent-done bar** (`metrics.timing`).
pub const PROGRESS_AFTER: Timing = Timing("loading.progress_after_s");
/// **The most the "Preparing the view" band stays** after the editor is entered (`metrics.timing`): a window that has not settled by then
/// is not going to, and a band that stays is worse.
pub const SETTLE_CAP: Timing = Timing("loading.settle_cap_s");
/// Every perceptible delay of the loading screen, in the order [`follow_the_loading_timings`] writes them.
const LOADING_TIMINGS: [Timing; 3] = [SPINNER_AFTER, PROGRESS_AFTER, SETTLE_CAP];

/// When the screen shows what: nothing, a spinner, a bar. Its `Default` is the style sheet's (`loading.spinner_after_s`,
/// `loading.progress_after_s`), and `follow_the_loading_timings` moves it when the sheet does.
#[derive(Resource, Clone, Copy, Debug)]
pub struct LoadTiming {
    pub spinner_after: Duration,
    pub progress_after: Duration,
}

impl Default for LoadTiming {
    fn default() -> Self {
        LoadTiming { spinner_after: timing_duration(SPINNER_AFTER), progress_after: timing_duration(PROGRESS_AFTER) }
    }
}

/// What the screen is showing.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadPhase {
    /// Nothing yet: under the spinner's threshold, or not loading.
    #[default]
    Quiet,
    Spinner,
    Progress,
}

/// What the thread hands back: the door, and every file of the project that did not read.
struct Loaded {
    opened: Opened,
    problems: Vec<Problem>,
}

/// **The files of an opened project that do not read**, while the report card is up. Each is one [`Problem`]
/// whose location is the file and the field.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct LoadReport(pub Vec<Problem>);

/// Every file of the project at `root` that its kind's parser refuses, in file order: the ones the open itself
/// does not need (a terrain, a water plan, a map not opened, the notes) and so cannot have failed it.
pub fn report(root: &Path) -> Vec<Problem> {
    let project_dir = root.join(crate::catalog::BLUEPRINT_DIR);
    let mut out = Vec::new();
    for file in crate::reload_files::files(&project_dir, root, None, &[]) {
        let Some(kind) = reload::kind_by_id(&file.kind) else { continue };
        let base = if kind.base == Base::Root { root } else { project_dir.as_path() };
        let Ok(text) = std::fs::read_to_string(base.join(&file.file)) else { continue };
        if let Check::Refused(refusal) = reload_check::check(kind, &file.file, &text) {
            out.push(Problem::with(
                format!("a {} file did not read", kind.id),
                Detail::default()
                    .at(Location::file(&file.file).field(refusal.field.clone()))
                    .because(refusal.reason.clone())
                    .fix(format!("save a {} that reads", kind.id)),
            ));
        }
    }
    out
}

/// The open in flight.
#[derive(Resource)]
pub struct LoadJob {
    result: Mutex<Receiver<Result<Loaded, String>>>,
    stage: Arc<Mutex<Option<Stage>>>,
    cancel: Arc<AtomicBool>,
    started: Duration,
    /// What the project was asked to open, for the heading.
    pub name: String,
}

/// Why a project did not open, while the screen says so.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct LoadFailed(pub String);

/// The window of the loading screen: gooey's `screen`, which the view of `loading.yaml` is built in, with the terminal docked across the bottom (#314).
#[derive(Component)]
struct LoadingRoot;

/// **A screen root whose view is not mounted yet**: [`mount_the_screen`] puts the view on it once the views are read.
#[derive(Component)]
struct LoadingPending;

/// **The button a refused project offers** (GD-03, #365): it runs `bevy_dark_factory migrate` on the project this screen was asked
/// to open, then opens it again. The same three words the refusal names, so a person reading the sentence finds the button. It is the text of the word
/// `loading.migrate`, which a test of the report names.
pub const MIGRATE_LABEL: &str = "Migrate it";

/// What a hidden part of the card starts as: `Shown(false)`, moved by [`show_the_phase`].
fn start_hidden(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::Shown(false));
}

/// The card, shown from [`LoadTiming::spinner_after`] while the project opens.
#[derive(Component, Default)]
#[component(on_add = start_hidden)]
struct LoadingPanel;

/// The spinner of the card.
#[derive(Component, Default)]
#[component(on_add = start_hidden)]
struct SpinnerRow;

/// The stage's line of the card.
#[derive(Component, Default)]
struct StageLine;

/// The bar of the card, shown from [`LoadTiming::progress_after`].
#[derive(Component, Default)]
#[component(on_add = start_hidden)]
struct ProgressRow;

/// **The cell the card is centred in**: a region that takes the room the terminal leaves, as wide as the window, which centres its card across and along.
#[derive(Component, Default)]
#[component(on_add = be_the_cell)]
struct LoadingCell;

fn be_the_cell(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        bevy_gooey::RowLayout { align: Some(AlignItems::Center), justify: Some(JustifyContent::Center), ..default() },
        Pickable::IGNORE,
    ));
}

pub struct LoadingPlugin;

impl Plugin for LoadingPlugin {
    fn build(&self, app: &mut App) {
        ensure_the_view(app);
        app.require_timings(&LOADING_TIMINGS)
            .init_resource::<LoadTiming>()
            .init_resource::<LoadPhase>()
            .init_resource::<StageSaid>()
            .init_resource::<SettleBudget>()
            .add_systems(OnEnter(Screen::Loading), (start_the_load, build_the_screen).chain())
            .add_systems(OnExit(Screen::Loading), |mut commands: Commands| {
                commands.remove_resource::<LoadJob>();
                commands.remove_resource::<LoadFailed>();
                commands.remove_resource::<LoadReport>();
                commands.remove_resource::<Entering>();
                commands.insert_resource(LoadPhase::Quiet);
                commands.insert_resource(StageSaid::default());
            })
            .add_systems(OnExit(Screen::Editor), |mut commands: Commands| commands.remove_resource::<Settling>())
            .add_systems(Update, follow_the_loading_timings.after(crate::style::apply_style))
            .add_systems(Update, settle_the_view.run_if(in_state(Screen::Editor)).run_if(resource_exists::<Settling>))
            .add_systems(
                Update,
                lift_the_band_over_the_status_bar.before(bevy_gooey::GooeySystems::Style).run_if(in_state(Screen::Editor)).run_if(resource_exists::<Settling>),
            )
            .add_systems(
                Update,
                (poll_the_load, show_the_phase, enter_the_editor).chain().before(bevy_gooey::GooeySystems::Style).run_if(in_state(Screen::Loading)),
            )
            // **The screen is a view, mounted from `Update`** (HC-24, #791): a root spawned while `ViewDefs` is empty is refused and never built, and an `OnEnter` of a stepped
            // editor runs before any view is read. So the spawn only says what to mount.
            .add_systems(Update, mount_the_screen.after(crate::view_host::sync_views).before(bevy_gooey::ViewSet::Bind).run_if(in_state(Screen::Loading)));
    }
}

/// **The loading screen's delays follow the sheet** (HC-08, #775): when a timing differs from the one last written, [`LoadTiming`] and
/// [`SettleBudget::cap`] are written from it, so a delay edited in `editor.yaml` is the next screen's.
fn follow_the_loading_timings(mut seen: Local<TimingsSeen>, mut load: ResMut<LoadTiming>, mut budget: ResMut<SettleBudget>) {
    if seen.moved(&LOADING_TIMINGS).is_none() {
        return;
    }
    load.spinner_after = timing_duration(SPINNER_AFTER);
    load.progress_after = timing_duration(PROGRESS_AFTER);
    budget.cap = timing_duration(SETTLE_CAP);
}

/// Starts the open on a thread. Without a [`LoadRequest`] there is nothing to open, and the screen says so.
fn start_the_load(mut commands: Commands, request: Option<Res<LoadRequest>>, delay: Option<Res<StageDelay>>, time: Res<Time<Real>>) {
    let Some(request) = request else {
        commands.insert_resource(LoadFailed("nothing was asked to be opened".to_owned()));
        return;
    };
    let argv = request.0.clone();
    let pause = delay.map_or(Duration::ZERO, |d| d.0);
    let (send, receive) = std::sync::mpsc::channel();
    let stage = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let (seen, stopped) = (stage.clone(), cancel.clone());
    let name = crate::args::root_of(&argv).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    std::thread::spawn(move || {
        let opened = crate::args::open_staged(&argv, &mut |entering| {
            if let Ok(mut at) = seen.lock() {
                *at = Some(entering);
            }
            if !pause.is_zero() && !stopped.load(Ordering::Relaxed) {
                std::thread::sleep(pause);
            }
        });
        let loaded = opened.map(|opened| {
            let problems = report(&opened.project.root);
            Loaded { opened, problems }
        });
        // The screen may be gone (cancelled); an answer nobody reads is dropped with the channel.
        let _ = send.send(loaded);
    });
    commands.insert_resource(LoadJob { result: Mutex::new(receive), stage, cancel, started: time.elapsed(), name });
}

/// The view of the loading screen and its report card.
const SCREEN_VIEW: &str = "loading";
/// The view of the band over the editor's first frames.
const BAND_VIEW: &str = "loading_band";

fn build_the_screen(mut commands: Commands) {
    // **The card is centred in what the terminal leaves** (#314): the screen's root is a column whose last row is the docked terminal (`TerminalDock`), so the card
    // sits in a growing cell above it rather than being centred together with a 320 px pane, which would put the terminal mid-window.
    commands.spawn((crate::view_widgets::home::shell_mount(), DespawnOnExit(Screen::Loading), LoadingRoot, LoadingPending, Name::new("loading"), crate::terminal_pane::TerminalDock));
}

/// **Put the screen's view on the root that waits for it**, after the views are read.
fn mount_the_screen(mut commands: Commands, roots: Query<Entity, With<LoadingPending>>) {
    for root in &roots {
        commands.entity(root).remove::<LoadingPending>().insert(ViewRoot { view: SCREEN_VIEW.to_owned() });
    }
}

/// Takes the answer when the thread has one: into the editor on a door, or onto the screen as the reason.
fn poll_the_load(mut commands: Commands, job: Option<Res<LoadJob>>) {
    let Some(job) = job else { return };
    let answer = match job.result.lock() {
        Ok(rx) => rx.try_recv(),
        Err(_) => Err(TryRecvError::Disconnected),
    };
    match answer {
        Ok(Ok(Loaded { opened, problems })) => {
            commands.insert_resource(crate::screen::Chosen(opened));
            commands.remove_resource::<LoadJob>();
            if problems.is_empty() {
                commands.insert_resource(Entering::new(job.name.clone()));
            } else {
                commands.insert_resource(LoadReport(problems));
            }
        }
        Ok(Err(reason)) => fail(&mut commands, reason),
        Err(TryRecvError::Disconnected) => fail(&mut commands, "the project's opening stopped without an answer".to_owned()),
        Err(TryRecvError::Empty) => {}
    }
}

/// How many drawn frames the screen says [`Stage::BuildEditor`] before it hands over: one for the words to be built and
/// laid out, one for them to be drawn, one to be sure of it. The hand-over then runs the editor's first frames on the
/// main thread, and the last thing on screen is the card that says why the window is not answering.
pub const HANDOFF_FRAMES: u8 = 3;

/// **The project is open and the screen is saying so before it hands over to the editor** (#430).
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct Entering {
    frames_left: u8,
    /// What the project was asked to open, for the line under the heading.
    name: String,
}

impl Entering {
    fn new(name: String) -> Entering {
        Entering { frames_left: HANDOFF_FRAMES, name }
    }
}

/// **The editor's frames are watched until they settle** (#430). The editor's own first frames, and what follows them (the
/// GPU compiling its pipelines, thumbnails, the first frame's asset work), hold the window in frames the loading screen no longer
/// owns, and a headless test cannot see the GPU's. So the hand-over leaves a quiet band, "Preparing the view", that stays
/// until [`SettleBudget::quiet_frames`] frames in a row take under [`SettleBudget::frame`], and that can never stay for
/// longer than [`SettleBudget::cap`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettleBudget {
    /// The slowest a frame may take and count as quiet: a frame at 20 fps.
    pub frame: Duration,
    /// How many quiet frames in a row end the wait.
    pub quiet_frames: u32,
    /// The longest the band stays whatever the frames do, so it can never stick.
    pub cap: Duration,
}

impl Default for SettleBudget {
    fn default() -> Self {
        SettleBudget { frame: Duration::from_millis(SETTLE_FRAME_MS), quiet_frames: SETTLE_QUIET_FRAMES, cap: timing_duration(SETTLE_CAP) }
    }
}

/// The slowest frame that counts as quiet, in milliseconds.
pub const SETTLE_FRAME_MS: u64 = 50;

/// How many quiet frames in a row the editor needs before the band goes: half a second at 20 fps or better.
pub const SETTLE_QUIET_FRAMES: u32 = 10;

/// How far the band is from the window's left and bottom edges, in logical px.
const BAND_INSET_PX: f32 = 16.0;

/// What the band says: the text of the word `loading.preparing`, which tests of the band name.
pub const PREPARING_WORDS: &str = "Preparing the view";

/// **The editor has been entered and its frames have not settled yet.**
#[derive(Resource, Clone, Copy, Debug)]
struct Settling {
    /// Real time when the hand-over happened.
    since: Duration,
    /// Frames in a row under the budget so far.
    quiet: u32,
}

/// The quiet band that says the view is being prepared.
#[derive(Component)]
pub struct PreparingBand;

/// Counts the frames [`Stage::BuildEditor`] has been on screen, then enters the editor and leaves the [`PreparingBand`] up.
/// **A Cancel in the meantime wins**: it takes the chosen door away, and a hand-over with no door is dropped instead of
/// entering an editor with no project.
fn enter_the_editor(
    mut commands: Commands,
    entering: Option<ResMut<Entering>>,
    chosen: Option<Res<crate::screen::Chosen>>,
    time: Res<Time<Real>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let Some(mut entering) = entering else { return };
    if chosen.is_none() {
        commands.remove_resource::<Entering>();
        return;
    }
    entering.frames_left = entering.frames_left.saturating_sub(1);
    if entering.frames_left == 0 {
        commands.remove_resource::<Entering>();
        commands.insert_resource(Settling { since: time.elapsed(), quiet: 0 });
        commands.spawn((
            ViewRoot { view: BAND_VIEW.to_owned() },
            crate::view_widgets::placed_mount(UiRect { left: Val::Px(BAND_INSET_PX), bottom: Val::Px(BAND_INSET_PX), ..UiRect::all(Val::Auto) }),
            PreparingBand,
            GlobalZIndex(crate::style::metrics().z.modal),
            DespawnOnExit(Screen::Editor),
            Name::new("preparing the view"),
        ));
        next.set(Screen::Editor);
    }
}

/// **The band stands above the status bar, never over it** (#440). It is a corner of the window, and the corner is where the status bar is: the band covered
/// the bar's "Baking previews" text. Its bottom inset is the bar's height and [`BAND_INSET_PX`] more, read from the bar as laid out, so the bar's own
/// height (the text scale, a wrapped line) is what the band clears.
fn lift_the_band_over_the_status_bar(
    frame: Option<Res<crate::chrome::Frame>>,
    nodes: Query<&bevy::ui::ComputedNode>,
    mut bands: Query<&mut bevy_gooey::PlacedAt, With<PreparingBand>>,
) {
    let Some(bar) = frame.and_then(|frame| nodes.get(frame.status).ok()) else { return };
    let height = bar.size().y * bar.inverse_scale_factor();
    let want = UiRect { left: Val::Px(BAND_INSET_PX), bottom: Val::Px(height + BAND_INSET_PX), ..UiRect::all(Val::Auto) };
    for mut at in &mut bands {
        if at.0 != want {
            at.0 = want;
        }
    }
}

/// Takes the band down once the editor's frames have settled, or at the cap.
fn settle_the_view(
    time: Res<Time<Real>>,
    budget: Res<SettleBudget>,
    mut settling: ResMut<Settling>,
    bands: Query<Entity, With<PreparingBand>>,
    mut commands: Commands,
) {
    if time.delta() > budget.frame {
        settling.quiet = 0;
    } else {
        settling.quiet += 1;
    }
    let capped = time.elapsed().saturating_sub(settling.since) >= budget.cap;
    if settling.quiet >= budget.quiet_frames || capped {
        if capped && settling.quiet < budget.quiet_frames {
            warn!("the editor's frames did not settle in {:?}; taking the preparing band down anyway", budget.cap);
        }
        for band in &bands {
            commands.entity(band).despawn();
        }
        commands.remove_resource::<Settling>();
    }
}

fn fail(commands: &mut Commands, reason: String) {
    eprintln!("bevy_dark_factory: {reason}");
    commands.remove_resource::<LoadJob>();
    commands.insert_resource(LoadFailed(reason));
}

/// The three nodes `show_the_phase` changes the display of, told apart so their queries cannot overlap.
type PanelNode = (With<LoadingPanel>, Without<SpinnerRow>, Without<ProgressRow>);
type SpinnerNode = (With<SpinnerRow>, Without<LoadingPanel>, Without<ProgressRow>);
type BarNode = (With<ProgressRow>, Without<LoadingPanel>, Without<SpinnerRow>);

/// **What the screen is at**: the phase it shows and the stage it names. Nothing under the spinner's threshold, then the stage with a spinner, then a bar; nothing
/// once a project did not open. The hand-over is always said (#430): the editor's first frames follow and hold the window, so a project that opened at once shows
/// the stage too, as a spinner (a bar, when it was one already). One function for [`show_the_phase`] and for the source `loading_state`, so the line and the parts
/// that follow it cannot disagree about a frame.
fn phase_of(job: Option<&LoadJob>, failed: bool, entering: bool, timing: &LoadTiming, now: Duration, before: LoadPhase) -> (LoadPhase, Option<Stage>) {
    match (job, failed, entering) {
        (_, true, _) => (LoadPhase::Quiet, None),
        (_, false, true) => (if before == LoadPhase::Progress { LoadPhase::Progress } else { LoadPhase::Spinner }, Some(Stage::BuildEditor)),
        (Some(job), false, false) => {
            let elapsed = now.saturating_sub(job.started);
            let phase = if elapsed >= timing.progress_after {
                LoadPhase::Progress
            } else if elapsed >= timing.spinner_after {
                LoadPhase::Spinner
            } else {
                LoadPhase::Quiet
            };
            (phase, job.stage.lock().ok().and_then(|s| *s))
        }
        (None, false, false) => (before, None),
    }
}

/// The stage's line: the stage, and the project's name beside it until the bar says the stage itself.
fn stage_line(failed: bool, want: LoadPhase, stage: Option<Stage>, name: &str) -> String {
    match (failed, stage) {
        (true, _) => String::new(),
        (false, Some(stage)) if want != LoadPhase::Progress && name.is_empty() => stage.label().to_owned(),
        (false, Some(stage)) if want != LoadPhase::Progress => format!("{} ({name})", stage.label()),
        _ => String::new(),
    }
}

/// **The stage's line the card says now**, written by [`show_the_phase`] and read by the source `loading_state`.
#[derive(Resource, Default, Debug, PartialEq)]
struct StageSaid(String);

/// What the screen shows now: the parts of the card that are components a view cannot bind (`Shown`, `Progress`, `ProgressText`).
#[allow(clippy::too_many_arguments)]
fn show_the_phase(
    job: Option<Res<LoadJob>>,
    failed: Option<Res<LoadFailed>>,
    report: Option<Res<LoadReport>>,
    entering: Option<Res<Entering>>,
    timing: Res<LoadTiming>,
    time: Res<Time<Real>>,
    mut phase: ResMut<LoadPhase>,
    mut panels: Query<&mut bevy_gooey::Shown, PanelNode>,
    mut spinners: Query<&mut bevy_gooey::Shown, SpinnerNode>,
    mut bars: Query<(&mut bevy_gooey::Shown, &mut Progress, &mut ProgressText), BarNode>,
    mut said: ResMut<StageSaid>,
) {
    let (want, stage) = phase_of(job.as_deref(), failed.is_some(), entering.is_some(), &timing, time.elapsed(), *phase);
    if *phase != want {
        *phase = want;
    }
    // **The line is said here, with the hand-over still on the table**: `enter_the_editor` takes [`Entering`] away on the last frame, and the view reads the line after it.
    let name = job.as_ref().map(|j| j.name.clone()).or_else(|| entering.as_ref().map(|e| e.name.clone())).unwrap_or_default();
    let line = stage_line(failed.is_some(), want, stage, &name);
    if said.0 != line {
        said.0 = line;
    }
    let showing = report.is_none() && failed.is_none() && want != LoadPhase::Quiet;
    let set = |shown: &mut bevy_gooey::Shown, on: bool| {
        if shown.0 != on {
            shown.0 = on;
        }
    };
    for mut node in &mut panels {
        set(&mut node, showing);
    }
    for mut node in &mut spinners {
        set(&mut node, failed.is_none() && want == LoadPhase::Spinner);
    }
    for (mut node, mut bar, mut words) in bars.iter_mut() {
        set(&mut node, failed.is_none() && want == LoadPhase::Progress);
        if let Some(stage) = stage {
            let total = Stage::ALL.len();
            let fraction = stage.index() as f32 / total as f32;
            if bar.0 != fraction {
                bar.0 = fraction;
            }
            let step = Some((stage.index() as u32 + 1, total as u32, stage.label().to_owned()));
            if words.step != step {
                words.step = step;
            }
        }
    }
}

// ── the words ────────────────────────────────────────────────────────────────────────────────────

/// The words the screen says from Rust: `src/words/loading.yaml`. The plural of the report's heading is two words, read as `files_unread.one` and `.other`.
const FILES_UNREAD_ONE: Word = Word("loading.files_unread.one(count)");
const FILES_UNREAD_OTHER: Word = Word("loading.files_unread.other(count)");
const DID_NOT_OPEN: Word = Word("loading.did_not_open");
const MIGRATED: Word = Word("loading.migrated(root,count)");

const REQUIRED_WORDS: &[Word] = &[FILES_UNREAD_ONE, FILES_UNREAD_OTHER, DID_NOT_OPEN, MIGRATED];

// ── the view ─────────────────────────────────────────────────────────────────────────────────────

/// **What the migration offer was last asked about**, so the source reads the project's folder once and not once a frame: the request's arguments, whether the
/// open was refused, and the answer.
type OfferAsked = Option<(Vec<String>, bool, Option<std::path::PathBuf>)>;

/// **`loading_state`**: the card's stage line and the report card.
///
/// ```text
/// { stage, report, head, rows: [{ key, text }], open_anyway, migrate }
/// ```
///
/// `report` is true while there is a report or a refusal to show: a report lists each file that does not read and offers Open anyway; a refusal is its reason and the
/// way back. `migrate` is [`migrate_offer`]'s answer, asked once per request.
fn loading_state(
    failed: Option<Res<LoadFailed>>,
    report: Option<Res<LoadReport>>,
    request: Option<Res<LoadRequest>>,
    said: Option<Res<StageSaid>>,
    words: Res<Words>,
    mut asked: Local<OfferAsked>,
) -> Value {
    let (head, rows, open_anyway) = match (&report, &failed) {
        (Some(report), _) => {
            let count = report.0.len().to_string();
            let head = words.format(if report.0.len() == 1 { FILES_UNREAD_ONE } else { FILES_UNREAD_OTHER }, &[("count", count.as_str())]);
            (head, report.0.iter().map(Problem::line).collect::<Vec<_>>(), true)
        }
        (None, Some(failed)) => (words.text(DID_NOT_OPEN).to_owned(), vec![failed.0.clone()], false),
        (None, None) => (String::new(), Vec::new(), false),
    };
    let argv = request.as_ref().map(|r| r.0.clone()).unwrap_or_default();
    let refused = failed.is_some();
    if !matches!(&*asked, Some((was, was_refused, _)) if *was == argv && *was_refused == refused) {
        *asked = Some((argv.clone(), refused, migrate_offer(request.as_deref(), refused)));
    }
    let migrate = matches!(&*asked, Some((_, _, Some(_))));
    json!({
        "stage": said.as_ref().map_or("", |said| said.0.as_str()),
        "report": report.is_some() || failed.is_some(),
        "head": head,
        "rows": rows.into_iter().enumerate().map(|(key, text)| json!({ "key": key, "text": text })).collect::<Vec<_>>(),
        "open_anyway": open_anyway,
        "migrate": migrate,
    })
}

/// **One file of the report** (or the reason a project did not open): a line of the report card.
#[derive(Component, Default)]
pub struct ReportRow;

/// **Register the screen's marks, source, verbs and words**, so its views can draw it. Added by [`LoadingPlugin`] and by the editor's own plugin, once, whether or not
/// the screen's systems are: a compiled view must find every name it uses.
pub struct LoadingViewPlugin;

impl Plugin for LoadingViewPlugin {
    fn build(&self, app: &mut App) {
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<LoadingCell>("loading_cell")
            .view_mark::<LoadingPanel>("loading_panel")
            .view_mark::<StageLine>("loading_stage")
            .view_mark::<SpinnerRow>("loading_spinner")
            .view_mark::<ProgressRow>("loading_bar")
            .view_mark::<ReportRow>("loading_report_row");
        app.add_view_source("loading_state", loading_state);
        app.add_view_verb(
            "loading_cancel",
            |_: In<ViewCall>, mut commands: Commands, job: Option<Res<LoadJob>>, mut next: ResMut<NextState<Screen>>| {
                if let Some(job) = job {
                    job.cancel.store(true, Ordering::Relaxed);
                }
                commands.remove_resource::<LoadJob>();
                // An answer already taken this frame left the opened project waiting as `Chosen`; cancelling lets it go.
                commands.remove_resource::<crate::screen::Chosen>();
                next.set(Screen::Launcher);
                Ok(())
            },
        );
        // **Open anyway hands over the way a clean open does** (#430): the card goes, and the screen says "Building the editor" for the frames before the editor's own
        // first frames hold the window.
        app.add_view_verb("loading_open_anyway", |_: In<ViewCall>, mut commands: Commands, request: Option<Res<LoadRequest>>| {
            commands.remove_resource::<LoadReport>();
            let name = request.map_or_else(String::new, |r| crate::args::root_of(&r.0).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
            commands.insert_resource(Entering::new(name));
            Ok(())
        });
        // **The way out of the one refusal the editor can fix itself** (GD-03, #365): a project holding `.ron` files is refused by name and by command, and until now a
        // person had to leave the window to run it. The button runs the same library call the `migrate` subcommand does, then opens the project again — it never runs
        // anything else, and a migration that refuses says why in a toast and leaves the card up.
        app.add_view_verb(
            "loading_migrate",
            |_: In<ViewCall>,
             mut commands: Commands,
             request: Option<Res<LoadRequest>>,
             failed: Option<Res<LoadFailed>>,
             words: Res<Words>,
             mut out: MessageWriter<crate::launcher::OpenRequest>,
             mut next: ResMut<NextState<Screen>>| {
                let Some(root) = migrate_offer(request.as_deref(), failed.is_some()) else { return Err("this project has nothing to migrate".to_owned()) };
                match migrate_now(&root) {
                    Ok(lines) => {
                        // **One line per file it converted, then the project opens again** — the same words the subcommand prints, so the button and the command are one behaviour.
                        let (shown, count) = (root.display().to_string(), lines.len().to_string());
                        commands.spawn(toast(words.format(MIGRATED, &[("root", shown.as_str()), ("count", count.as_str())])));
                        for line in lines {
                            commands.spawn(toast(line));
                        }
                        // `OpenRequest` is read on the Projects home, so the card takes a person there and the home opens the project: the same road the editor's own
                        // open takes, no second one.
                        commands.remove_resource::<LoadFailed>();
                        next.set(Screen::Launcher);
                        out.write(crate::launcher::OpenRequest(root));
                    }
                    // **A migration that refuses says why and leaves the card up**: the project is byte for byte as it was, so the person can look at the file it named.
                    Err(problem) => {
                        commands.spawn(toast_alert(problem.line()).sticky());
                    }
                }
                Ok(())
            },
        );
        app.add_view_verb("loading_back", |_: In<ViewCall>, mut commands: Commands, mut next: ResMut<NextState<Screen>>| {
            commands.remove_resource::<crate::screen::Chosen>();
            next.set(Screen::Launcher);
            Ok(())
        });
    }
}

/// **Add [`LoadingViewPlugin`] once.**
pub fn ensure_the_view(app: &mut App) {
    if !app.is_plugin_added::<LoadingViewPlugin>() {
        app.add_plugins(LoadingViewPlugin);
    }
}

/// **The project a refused screen offers to migrate**, or `None` when there is nothing to offer.
///
/// Only a refusal offers anything, and only a project the migration library has work for: `migrate::plan_all` is the same list
/// `leftover` refuses on and `migrate_as` converts, so the button appears for exactly the projects `bevy_dark_factory migrate` would
/// convert and never on a project the migration would have nothing to do with. **`plan_all`, not `plan`**: a project refused only
/// because its `data.yaml` names `mob.ron` is one the command has work for, and `plan` alone (which walks kind patterns only)
/// found nothing there and offered no button. A project folder that cannot be listed is not offered either — the open that
/// refused it is where that is said.
pub fn migrate_offer(request: Option<&LoadRequest>, refused: bool) -> Option<std::path::PathBuf> {
    if !refused {
        return None;
    }
    let root = crate::args::root_of(&request?.0);
    bevy_blueprint_migrate::plan_all(&root).ok().filter(|(planned, _)| !planned.is_empty()).map(|_| root)
}

/// **Run the migration on `root` and answer the sentences to say**, or the refusal that stopped it.
///
/// The same library call `bevy_dark_factory migrate` makes, with the same words, so the button and the subcommand cannot give
/// different answers. It changes files on disk before it answers: a caller says the result, it does not retry.
#[allow(clippy::result_large_err)]
pub fn migrate_now(root: &std::path::Path) -> Result<Vec<String>, blueprint_model::problem::Problem> {
    let command = format!("{} migrate {}", crate::args::PROGRAM, root.display());
    bevy_blueprint_migrate::migrate_as(root, &command).map(|report| report.lines())
}
