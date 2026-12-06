//! **Which half of the editor is live** — the menu, or a door.
//!
//! # One application, two screens
//!
//! These were two processes. The menu built its own `App`, ran to completion, launched the editor
//! as a child, and a supervisor spawned a fresh menu per lap — because **winit builds at most one
//! event loop per process**, so a second `App::run` in one process dies on `RecreationAttempt`.
//!
//! That shape was chosen for a second reason which is the one that actually mattered: `Project` is
//! inserted before the editor's plugins, and in Bevy 0.20 a **missing `Res<T>` panics its system**
//! rather than skipping it. Around a hundred parameter positions take `Res<Project>`, so a menu
//! living inside the editor's `App` meant gating every one of them — *"Gating is feasible… it is the
//! **cost** that is the argument"* (the chooser, which the project page replaced).
//!
//! Asked for at the keyboard, 2026-08-16: *"can we not open a whole another editing window? I'd like
//! to keep the same bevy application running across whether it's the UI or the editor."* So the cost
//! gets paid. This state is what pays it: every editor system runs `in_state(Screen::Editor)`, so in
//! [`Screen::Project`] none of them run and none of them fetch a `Project` that is not there.
//!
//! # A door change is a full teardown
//!
//! Chosen at the keyboard on the same day, over keeping the project loaded between doors: leaving a
//! door despawns everything it made and drops the project; entering the next one loads it fresh.
//!
//! That is exactly what the two processes did, minus the process. The alternative — keep the library,
//! vocabulary and thumbnails warm and swap only the map — is faster and is the whole point of one
//! window, but it makes every entity, resource and history stack I forget to clear a stale value
//! that survives into the next door. A reload cannot be wrong; a partial teardown can be, silently,
//! and the bug lands weeks later looking like something else.
//!
//! **Two exceptions, named in one place**: a switch to a workspace that shows the map keeps the map's
//! scene — the camera, its key light and what the map draws — because Map, World, Kit and Animation share
//! one viewport (#695); and every switch keeps the menu bar, the activity bar and the toolbar, which are the same
//! on every workspace that draws them (#678). `TheMapsScene` and `TheKeptChrome` are the whole list; everything else
//! is still swept and spawned again, and the spawners that would draw a kept thing twice skip what stands.
//!
//! # Doors are reached through the menu — and now also through a key
//!
//! **The menu is still the way a door is _opened_**, and it is still the only one. A key does not
//! open a door; it **changes** which door is open, from inside one.
//!
//! It was declined once, on a premise that has expired. The note said: *"It became affordable once
//! the process boundary went — the design doc had rejected it when it meant a relaunch — and it was
//! declined anyway: with full teardown the saving is the menu round-trip rather than the reload."*
//! **The relaunch is gone** — the menu and the editor are one application — and so is the reload it
//! was weighed against: a switching **keeps the project** (see [`cross`]), which is what the
//! [`Ownership`] table has always said a same-kit door change should do.
//!
//! Measured on 2026-10-21: the round trip was **three keystrokes and a full project reload** each
//! way — `Cmd+O`, walk a column, `Enter` — re-reading `kits.yaml`, `vocab.yaml` and `rules.yaml`,
//! re-validating 332 library descriptors and 16 compositions, and **re-measuring every GLB's
//! triangle count** from its JSON chunk. None of that changes when the author walks from one door
//! to the other to look at the thing they just made.
//!
//! **And the two are different acts**, which is why they are different actions: the menu *opens* a
//! door, and the switching *changes* one. A second way to do one thing is the pattern this crate
//! spends its refusals on; this is not that.

use bevy::prelude::*;

/// The menu, or a door.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    /// The launcher: the projects opened before, and a way to open another (`launcher.rs`). `main` starts here
    /// when no project is named; a bare `ROOT` starts at [`Screen::Project`] and a door or a map at [`Screen::Loading`].
    #[default]
    Launcher,
    /// A project being opened as named stages, with a spinner and a progress bar when it takes long
    /// (`loading.rs`). `main` starts here when the command line names a door; it ends in [`Screen::Editor`],
    /// or back in [`Screen::Launcher`] when it is cancelled or the project will not open.
    Loading,
    /// The project page: a project's maps and kits (`project_page.rs`), where a project opened from the home lands before a door opens.
    Project,
    /// A door, with a [`crate::project::Project`] loaded and a [`crate::workspace::Workspace`] chosen.
    Editor,
}

/// **The plugin that owns the transitions into and out of a door** (the menu's exit, the loader's, and the editor's).
///
/// The project page's exit to the editor opens the project, because a state transition runs every `OnExit` before any
/// `OnEnter` — so by the time the editor's own spawns run, `Project` is already in the World and the
/// hundred systems that take it are not looking at an empty slot.
///
/// `OnExit(Editor)` puts everything back: entities despawned, resources dropped. See the module note
/// on why that is a full reload rather than a swap.
pub struct ScreenPlugin;

impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        // `main` starts a bare `bevy_dark_factory` on the launcher by inserting the state first; leave that one alone.
        if !app.world().contains_resource::<State<Screen>>() {
            app.init_state::<Screen>();
        }
        app.add_systems(OnTransition { exited: Screen::Project, entered: Screen::Editor }, open_the_door)
            // The loader leaves for the editor only with a door in hand; leaving for the launcher (cancelled,
            // or a project that would not open) has nothing to open, so it is the one exit that is not
            // `OnExit(Loading)`.
            .add_systems(OnTransition { exited: Screen::Loading, entered: Screen::Editor }, open_the_door)
            .add_systems(OnExit(Screen::Editor), close_the_door)
            // A project opened from inside the editor is pointed at once its door is closed.
            .add_systems(OnExit(Screen::Editor), crate::project_assets::apply_pending_open.after(close_the_door))
            // A style edit that moved a spawn-time measure rebuilds the open door (`crate::style::RebuildPanels`).
            .add_message::<crate::style::RebuildPanels>()
            .add_systems(Update, rebuild_on_new_measures.after(crate::style::apply_style));
    }
}

/// **The door the project page, the loader or an agent chose, already opened.**
///
/// Still one parser: the argv `[root, map?, --door, d, --kit, k]` goes to `args::open`. The *opening* happens **before** the state moves,
/// not after: the transition into the editor used to carry the argv and let `open_the_door` open it, whose failure branch could not work —
/// Bevy runs `ExitSchedules` and `EnterSchedules` in one `StateTransition` pass, so a `NextState` written during `OnExit` is not read until
/// the *next* pass and `OnEnter(Editor)` ran anyway, against a world with no `Project`. Opening first means the only way into
/// `Screen::Editor` is with a door in hand, and a door that will not open is refused where a person is looking.
#[derive(Resource)]
pub struct Chosen(pub crate::args::Opened);

/// Put what the project page opened into the World. An exclusive system, so the resources exist the instant
/// this returns rather than whenever a command queue is next flushed — `OnEnter(Editor)` is the very
/// next schedule and every system in it assumes a loaded project.
///
/// **This cannot fail, and that is the point.** It used to call `args::open` here and, on an error,
/// write the reason onto the page and set `NextState(Project)`. That never worked: a
/// `StateTransition` runs `ExitSchedules` then `EnterSchedules` in one pass, so the `NextState` was
/// not read until the following pass and `OnEnter(Editor)` ran regardless — against a world with no
/// `Project` and no `Door`, which panics rather than returning. The open moved to
/// the loading screen (`loading.rs`) and an agent's `map_open`, both of which can refuse in place; what arrives here is a
/// door already open. See [`Chosen`].
fn open_the_door(world: &mut World) {
    let Some(chosen) = world.remove_resource::<Chosen>() else {
        // Reached only when something set the state directly. Loud, because the alternative is an
        // editor with no project and a hundred systems finding out one at a time.
        error!("entering a door with nothing chosen — staying on the project page");
        if let Some(mut next) = world.get_resource_mut::<NextState<Screen>>() {
            next.set(Screen::Project);
        }
        return;
    };
    // **One place records an opening**, because this is the one way into the editor: the menu, the
    // command line and an agent's `map_open` all arrive as a `Chosen`. Only where a file is named
    // (`main` names it), and a list that cannot be written never stops the project opening.
    if let Some(file) = world.get_resource::<crate::recent::RecentProjects>().map(|r| r.0.clone())
        && let Err(e) = crate::recent::record(&file, &chosen.0.project.root)
    {
        warn!("recent projects not updated: {e}");
    }
    chosen.0.insert_into(world);
}

/// Everything the door made, gone.
///
/// The entity sweep is by root — everything the editor spawns hangs off one, and a teardown naming
/// each marker is a list that goes stale the first time somebody adds a camera. The resources are
/// named, because there is no such reachability rule for them and a stale `Project` is precisely the
/// thing that must not survive into the next door.
///
/// **`pub` so a test can drive the teardown.** The headless harness does **not** register
/// [`ScreenPlugin`] — it inserts the state directly, because a harness that stands up a door is not
/// a harness that changes one — so `OnExit(Editor)` never runs in a test, and this teardown had
/// **no test at all** until 2026-10-21. That is the crate's most delicate machinery: it is what
/// keeps a stale value from surviving into the next door, and it was the one thing a test could not
/// reach. `tests/the_arm_crosses_the_door.rs` calls it directly, which is the only way to ask *"what
/// does a door change do to this resource?"* without standing up a second application.
pub fn close_the_door(world: &mut World) {
    let _timed = crate::profile::door_span("screen::close_the_door");
    // **A switch to a workspace that shows the map spares the map's scene** (#695): `scene_roots` says which
    // roots, so this stays one sweep with one rule.
    despawn_scene(world);
    // **A switch is in flight: the project, the map and the workspace stay.**
    //
    // [`cross`] has *already* put the new workspace and (when the panel had to follow) the new mode
    // into the world, and it deliberately leaves `Project` and `OpenMap` alone — see its note. So
    // the teardown must not take them away, or it would undo the switch.
    //
    // **What the teardown still does, unchanged:** the entity sweep and the workspace's own working
    // state. The teardown is a teardown; only the resources that now belong to the *next* workspace
    // are spared.
    if world.remove_resource::<Crossing>().is_some() {
        // **The receipt is carried over the reset (cycle 8, gap 7).** The reset puts `EditorState`
        // back empty, which erased the receipt of whoever asked for this door: the window changed
        // doors with no word of who did it. The receipt is what the person reads on arrival, so it is
        // kept. A problem is not: the journal already holds it.
        let receipt = world
            .get_resource::<crate::editor::EditorState>()
            .map(|state| state.status.note_text().to_owned());
        // **The lock crosses with the map it points into.** `TargetLock` is `Ownership::Workspace`
        // for a *leave*, which empties it with the rest; a *switch* keeps the map open (NV-02,
        // #379), and the selection follows the lock (`selection::follow_the_lock`), so emptying it
        // here would drop the selection the decision says a switch never drops.
        let lock = world.remove_resource::<crate::editor::TargetLock>();
        // **And the last scan crosses with the project it measured** (#678, #541). `ImportState` is
        // `Ownership::Workspace` and starts again, so Kit still looks at the directory on arrival — but a
        // directory and a library nothing has touched since are answered without opening a file. Reset
        // with the rest, every arrival at Kit re-measured every `.glb` under `assets/` the kit does not
        // hold: most of a Kit switch's 94–232 ms `StateTransition` on the review's `bedroom` project.
        let on_disk = world
            .get_resource_mut::<crate::tiles::ImportState>()
            .map(|mut state| std::mem::take(&mut state.on_disk));
        reset_door_state(world);
        if let Some(lock) = lock {
            world.insert_resource(lock);
        }
        if let Some(on_disk) = on_disk
            && let Some(mut state) = world.get_resource_mut::<crate::tiles::ImportState>()
        {
            state.on_disk = on_disk;
        }
        // **The camera the person left in this workspace, back over the reset** (UX-36, #757): `Rig` is
        // a door resource, so the reset above put it at its opening value and the reset's own framing
        // flag (`MapFraming`) would then frame the whole map over the person's view. A first arrival at
        // a workspace — or at a map — has no camera held, so nothing is written and the Map is framed
        // once, exactly as it was.
        let landed = world.get_resource_mut::<crate::nav::PlacesHeld>().and_then(|mut held| held.landed());
        if let Some(workspace) = landed {
            let map = world.get_resource::<crate::project::OpenMap>().map(|open| open.map_path.clone());
            let held_camera =
                world.get_resource::<crate::nav::PlacesHeld>().and_then(|held| held.camera(workspace, map.as_deref()));
            if let Some(camera) = held_camera {
                if let Some(mut rig) = world.get_resource_mut::<crate::view::Rig>() {
                    camera.restore(&mut rig);
                }
                // **The one-shot entry frame must not take the camera back**: it runs a frame or two
                // after the door lands, once the viewport has stopped changing size, and would put the
                // whole map over the view just restored — the same `MapFraming::settle` the follow and
                // a walk make.
                if let (Some(mut framing), Some(map)) =
                    (world.get_resource_mut::<crate::editor::MapFraming>(), map.as_deref())
                {
                    framing.settle_for(map);
                }
            }
        }
        if let Some(receipt) = receipt.filter(|r| !r.is_empty())
            && let Some(mut state) = world.get_resource_mut::<crate::editor::EditorState>()
        {
            state.status.note(receipt);
        }
        return;
    }
    crate::args::Opened::remove_from(world);
    reset_door_state(world);
}

/// **A door change is in flight** — the teardown is part of a switching, not of a leave.
///
/// The mark is what tells [`close_the_door`] that the `Project` and the `OpenMap` in the world are
/// already the **new** door's, and must survive the teardown that is about to run.
#[derive(Resource)]
pub struct Crossing;

/// **Cross to the other door, keeping the project.**
///
/// # What it replaces
///
/// The round trip. Measured on 2026-10-21: **`Cmd+O`, `right`, `Enter`** each way — three
/// keystrokes and a **full project reload**, to move between two halves of one project. The reload
/// re-reads `kits.yaml`, `vocab.yaml` and `rules.yaml`, re-validates every bound kit's
/// `library.yaml`, and **re-measures the triangle count of every GLB** by reading its JSON chunk.
/// Nothing in any of that changes when the author walks from one door to the other.
///
/// The [`crate::screen::Ownership`] table already says so: `Project` is *"reloaded when the kit is
/// not"*. **This is the switching that obeys the table.**
///
/// # How it crosses
///
/// **`NextState::set(Screen::Editor)`, while already in `Screen::Editor`.** Bevy 0.20 runs
/// `OnExit` and `OnEnter` for a same-state transition — `NextState::set` is `Pending`, and only
/// `PendingIfDifferent` suppresses the schedules. So `OnExit(Editor)` runs [`close_the_door`] — the
/// teardown, unchanged — and `OnEnter(Editor)` runs the spawns.
///
/// **And the project page never appears.** A same-state transition runs neither `OnExit(Project)` nor
/// `OnEnter(Project)`, so the project page's `build_page` / `fill_page` never
/// run. The author sees the editor tear down and the other door build, in one frame.
///
/// The alternative — hopping through `Screen::Project` — would build the whole page's UI and tear it
/// down, which is a flash of the wrong screen on every switching.
///
/// # The `Project` never leaves the world
///
/// **The first version of this took the `Project` out of the world** and put it back in
/// `Chosen` — which is what `close_the_door` removes and `open_the_door` restores. **And the live
/// test found it in one frame:** twenty editor systems ran with no `Project` to read, and Bevy 0.20
/// **panics a system whose `Res<T>` is missing** rather than skipping it. The switching tore the
/// door down and left the editor without a project for the rest of the frame.
///
/// So the `Project` is **moved, not copied** — it is not `Clone` — and it is moved **into the new
/// door's place**: the switching takes it out and puts it straight back, so the world holds a
/// project at every moment of the switching, and the *teardown* is what removes it, exactly as it
/// does today.
///
/// The switching therefore does the swap itself, rather than letting `close_the_door` and
/// `open_the_door` do it in two schedules with a gap between them.
pub fn cross(world: &mut World, to: crate::workspace::Workspace) -> Result<(), String> {
    let Some(workspace) = world.get_resource::<crate::workspace::Workspace>().copied() else {
        return Err("there is no workspace to switch from".to_owned());
    };
    if workspace == to {
        return Ok(());
    }
    // **The Map workspace needs a map**: the one already open, or the one the project last had.
    // A switch that has neither would show an empty level and say nothing, so it is refused here
    // and the screen stays where it was.
    if to == crate::workspace::Workspace::Map && world.get_resource::<crate::project::OpenMap>().is_none() {
        let Some(project) = world.get_resource::<crate::project::Project>() else {
            return Err("there is no project open to carry across".to_owned());
        };
        let Some(name) = project.open_map_name.clone() else {
            return Err("the Map workspace needs a map, and none has been open".to_owned());
        };
        // **Through the `map_open` operation**, as the project page and an agent open a map: the same
        // read and refusal, and the project remembers which map it is on.
        crate::session::open_map_now(world, &name)?;
    }
    // **The map stays open in every workspace that shows the world** (NV-02, #379,
    // `docs/ui/vision.md` §4). It used to be taken away when the Kit door was entered, because a
    // door that did not show the Map had no map. Now Map, World, Kit and Animation share one
    // viewport, so the map and the selection cross with the person — and the *only* thing a switch
    // changes is which panels are on screen.
    //
    // **The panel follows the workspace** when the one that was open is not shown there: Kit shows
    // Meshes/Tiles/Compose, Animation shows `ANIM`, Map and World show `MAP`. A panel the workspace
    // does not show would draw no strip entry and no content.
    let mode = world.get_resource::<crate::tiles::Mode>().copied().unwrap_or_default();
    if !to.shows(mode) {
        world.insert_resource(to.opens_on());
    }
    // **The camera the person is leaving** (UX-36, #757): recorded here, before the door rebuilds and
    // resets `Rig`, and put back by `close_the_door` once the door has landed. `PlacesHeld` is a
    // `Session` resource, so it survives the reset the switch runs.
    let leaving_rig = world.get_resource::<crate::view::Rig>().map(crate::nav::Camera::of);
    let leaving_map = world.get_resource::<crate::project::OpenMap>().map(|open| open.map_path.clone());
    if let Some(mut held) = world.get_resource_mut::<crate::nav::PlacesHeld>() {
        if let Some(camera) = leaving_rig {
            held.keep(workspace, leaving_map.as_deref(), camera);
        }
        held.arriving(to);
    }
    world.insert_resource(to);
    rebuild_the_door(world);
    Ok(())
}

/// **Tear the door down and build it again on the workspace now in the world** — a switch's second half,
/// and the whole of a rebuild in place. `Crossing` marks the transition as a switch rather than a leave:
/// `close_the_door` reads it and spares the workspace's own resources — the project, the map, the
/// selection — while still sweeping every entity the old door made and resetting its working panels. The
/// transition is what rebuilds the frame and the strip, so a switch is one frame rather than a reload.
///
/// **The picture is the exception** (#695): when the new workspace shows the map, the sweep spares the map's
/// scene (`scene_roots`), so World, Kit and Animation draw the room Map drew rather than an empty viewport.
pub fn rebuild_the_door(world: &mut World) {
    world.insert_resource(Crossing);
    if let Some(mut next) = world.get_resource_mut::<NextState<Screen>>() {
        next.set(Screen::Editor);
    }
}

/// **A style sheet edit moved a measure panels read where they are spawned** (`crate::style::RebuildPanels`):
/// the open door is rebuilt in place, so the edit is seen without a restart. Off the editor screen there is no
/// door, and the next one is spawned with the new measures anyway.
pub fn rebuild_on_new_measures(mut asked: MessageReader<crate::style::RebuildPanels>, screen: Option<Res<State<Screen>>>, mut commands: Commands) {
    if asked.read().count() == 0 {
        return;
    }
    if screen.is_some_and(|screen| *screen.get() == Screen::Editor) {
        commands.queue(rebuild_the_door);
    }
}

/// **Put every [`Ownership::Workspace`] resource back to its opening value.**
///
/// # This is the fix for the worst bug on the 2026-09-03 list
///
/// [`OWNERSHIP`] classifies fifty-odd resources as [`Ownership::Workspace`] and, until this, **nothing acted
/// on it** — the table was a declaration, and `close_the_door` removed exactly four resources. The
/// test beside it says so in as many words: *"The door change is **already** the partial teardown
/// the comment is spent avoiding, and the bug class it warns about is already open."*
///
/// Reproduced on camera: open `furniture`, `Ctrl+O`, open `scp` — a kit with **zero** pieces — and
/// the chrome bar reads `KIT · scp` while the inspector shows `hoover`, the shelf chips read
/// `NOT IMPORTED (270) / MESHES (90)`, the list shows the other kit's tile and the other kit's mesh
/// is on the stage. `ImportState.scanned` is what pins it: both scan entrances are gated on
/// `!state.scanned`, which means "first look", and a door change is a first look.
///
/// # Reset, not remove, and the difference is a panic
///
/// A missing `Res<T>` **panics its system** in Bevy 0.20, and these are `init_resource`d once at
/// plugin build — so removing them would take the next door down rather than clean it. Each is
/// removed and immediately re-initialised, which is the same value the application started with and
/// costs nothing a fresh boot does not.
///
/// # The list is checked against the table
///
/// A hand-written list of forty types is exactly the thing that goes stale, which is the failure
/// this whole file is about. `the_door_resets_what_it_says_it_owns` compares this macro's types
/// against every `Ownership::Workspace` row in [`OWNERSHIP`] and fails on either half of a drift — a type
/// classified `Door` and not reset, or reset and not classified.
///
/// A type only one cargo feature registers carries that feature's `#[cfg]`, here and on its
/// [`OWNERSHIP`] row, so either build compares the list and the table it actually has.
macro_rules! door_state {
    ($($(#[$attr:meta])* $t:ty),* $(,)?) => {
        /// **The same reset, for a test** that opens a door and asks whether a resource went back.
        pub fn reset_door_state_for_test(world: &mut World) {
            reset_door_state(world);
        }

        pub(crate) fn reset_door_state(world: &mut World) {
            $(
                $(#[$attr])*
                {
                    world.remove_resource::<$t>();
                    world.init_resource::<$t>();
                }
            )*
        }

        /// The types `reset_door_state` puts back, by type path, for the ratchet.
        pub fn door_state_type_paths() -> Vec<&'static str> {
            vec![$( $(#[$attr])* std::any::type_name::<$t>() ),*]
        }
    };
}

door_state![
    // **A build is this door's project's work** (GD-09, #371): its record names a map and a camera of
    // the project the build was started for, and a build carried across a door would relaunch a game
    // in a project nobody is looking at. The building child is ended by `build_view::BuildPlugin`'s
    // `OnExit(Editor)`, so no compiler outlives the project it was started for.
    crate::build_view::BuildState,
    crate::build::TileHistory,
    crate::build::Build,
    crate::editor::EditorState,
    crate::editor::MapFraming,
    crate::editor::CloneDrag,
    crate::editor::MoveDrag,
    crate::editor::PlaceDrag,
    crate::editor::RemovalDrag,
    crate::editor::MarqueeDrag,
    crate::editor::NoteBox,
    // **A half-typed arrangement name** (NS-27, #729): it is the workspace's question, and a door change
    // puts the box down rather than carrying `Map 1` into the next workspace's menu.
    crate::layout_arrangements::ArrangementName,
    // **The note a reveal selected** (AF-03, #359): it names a row of *this map's* `.notes.yaml`, so a
    // selection carried across a door would name a note the next map does not have.
    crate::editor::SelectedNote,
    crate::editor::NotesFilter,
    // **Which note's card is open, and which the person shut** (#708): both are ids of *this map's*
    // `.notes.yaml`, so another map must not inherit them.
    crate::note_card::NoteCards,
    // **The dwell card's clock** (#740): it is where *this map's* pointer has rested, over *this map's*
    // piece, so another map must not inherit a half-paid dwell.
    crate::note_card::Dwell,
    // **The outliner's eye** (UI-51, #237): it holds ids of *this map's* placements, so another map's rows
    // must not inherit them.
    crate::outliner::Eyes,
    // **The marks on the pieces the Night Shift changed** (UX-31, #752): they are *this map's* ids, read
    // from *this map's* log, so the next workspace fills them from its own log rather than inheriting
    // underlines for pieces it does not have.
    crate::marked::Marked,
    crate::outliner::Locks,
    crate::editor::RunDrag,
    crate::editor::RunGhostDrag,
    crate::editor::FineAnchor,
    crate::editor::Proposal,
    crate::editor::Rung,
    crate::snip::SnipEdit,
    crate::report::ReportEdit,
    crate::editor::SizeEdit,
    crate::editor::FamilyEdit,
    crate::editor::DataEdit,
    crate::editor::TerrainEdit,
    crate::editor::CrowdEdit,
    crate::editor::map_view::NoteBeingEdited,
    crate::editor::map_view::CellBeingEdited,
    crate::balloon::BalloonPreview,
    crate::editor::Folded,
    crate::editor::StampPicture,
    crate::editor::TargetLock,
    crate::editor::UnderCursor,
    crate::thumbs::ThumbOrder,
    crate::jobs::Jobs,
    crate::editor::EdgeFaults,
    crate::tiles::ImportState,
    crate::tiles::CellEdit,
    crate::tiles::DerivedEdges,
    crate::tiles::HeightEdit,
    crate::tiles::LatticePick,
    // **A question belongs to the door it was asked on.** A presentation names the operations it
    // covers, and the undo it offers walks them on the *open* map — so carried across a door
    // change it would answer about a map the person never saw, which is the stale-value class
    // this list exists for.
    crate::present::Presenting,
    // **The answer to that question goes with it**: a button pressed on one door and not yet taken must not answer the next door's question.
    crate::present::PresentationReply,
    // **A held hand-back is the door's too, and for `Presenting`'s exact reason** (NS-08, #720): its operations name the open map, so carried
    // across a door change the question would be asked about a map the person never saw.
    crate::present::HeldHandBack,
    // **A blocker table is about this door's history** (UX-09, #743): its rows name the open map's changes and its
    // question is a press the person made on that map, so a door change takes it down rather than answering it here.
    crate::history_blockers::Asked,
    // **The picked step is the question's twin** (UX-09, #743): it names a position of this door's history.
    crate::history_blockers::Picked,
    crate::tiles::MapView,
    crate::tiles::NoteEdit,
    crate::tiles::ScaleEdit,
    crate::tiles::StagedLift,
    crate::tiles::LibraryCursor,
    crate::tiles::AutoScanned,
    crate::tiles::DrawnRows,
    crate::tiles::ShelfStrip,
    crate::tiles::mesh_detail::MeshDetail,
    crate::compose::ComposeState,
    crate::compose::Budget,
    crate::compose::StagedCarousel,
    crate::anim_tab::BenchState,
    crate::anim_tab::AdoptExclude,
    crate::anim_tab::RigBenchOpen,
    crate::anim_stage::BenchAb,
    crate::anim_stage::BenchCamera,
    crate::anim_stage::BenchScrub,
    crate::anim_watch::MeasureQueue,
    crate::labels::LabelQueue,
    crate::filter::Filters,
    crate::notice::Showing,
    crate::notice::Toast,
    crate::badges::ShowingFor,
    crate::badges::BadgeCensus,
    crate::view::Rig,
    crate::token_prompt::TokenPrompt,
    // The Environment panel's held hour (#98): what this door's preview is showing, released with it.
    #[cfg(feature = "bevy_elements")]
    crate::environment::ClockScrub,
    // The light map's shown/hidden and its last bake (#103): a view of this door's map, released with it.
    #[cfg(feature = "bevy_light_grid")]
    crate::light_overlay::LightOverlay,
    // The inspector's pose view (UI-50, #236): which entity gooey's reflect inspector edits, which is
    // this door's selection, so a door change starts afresh.
    crate::inspector_view::PoseInspector,
    // The style areas of this door's map, whether they are drawn, and where the cursor last was on it (SG-06, #405).
    crate::design_areas::StyleAreas,
    // The audio panel's buses, cues and selection (S-01): a view of this door's project's sound.
    #[cfg(feature = "bevy_siren")]
    crate::audio_panel::AudioPanel,
    // The semantic panel's description, lists, anchor and palette (bevy_siren#32): read back from this door's project file.
    #[cfg(feature = "bevy_siren")]
    crate::semantic_panel::SemanticPanel,
];

/// **Despawn every root a screen could have spawned.** The one implementation, called by both
/// screens' teardowns.
///
/// It was two: this and the page's own teardown, which spelled the same reachability rule as its
/// own query — and the copies drifted the first time the rule gained a clause. `crate::surface` was
/// excluded from [`scene_roots`] and swept away by the other one anyway, which left the editor with
/// no camera for its interface, seventy-six UI nodes computing a target of nothing, and a window
/// that still drew the world because the map camera holds the image handle directly. Nothing logged.
///
/// So the rule lives in [`scene_roots`] and nobody writes it a second time.
pub(crate) fn despawn_scene(world: &mut World) {
    lift_the_kept_chrome(world);
    for e in scene_roots(world) {
        if let Ok(entity) = world.get_entity_mut(e) {
            entity.despawn();
        }
    }
}

/// **A switch keeps the menu bar, the activity bar and the toolbar** (#678, #541): they are lifted off the frame here, so
/// the frame's sweep does not take them, and their keepers (`menu_bar::keep_the_menu_bar`,
/// `activity_bar::keep_the_activity_bar`, `toolbar::the_bar_follows_the_workspace`) put them back in the next frame, in
/// the switch's own frame, or sweep one the workspace it lands on does not draw.
///
/// The menu bar is every command of the registry in eleven menus — about 900 nodes and 420 texts, measured headless, which
/// was two thirds of what a switch built and laid out again, and it is the same bar on every workspace: its rows are the
/// registry's, a row's greying follows the stance every frame (`refresh_the_rows`), and each tick follows what it says
/// (`tick_the_menu_rows` and the others). The activity bar is the registered workspaces' tabs: which tab is lit follows
/// the workspace (`follow_the_workspace`), and a badge that moves draws it again. The toolbar is the map's tools on every
/// workspace that has them: the lit mode and the quiet buttons follow the editor every frame. A leave sweeps all three
/// with the frame, as before.
fn lift_the_kept_chrome(world: &mut World) {
    if !world.contains_resource::<Crossing>() {
        return;
    }
    let bars: Vec<Entity> = world.query_filtered::<Entity, (TheKeptChrome, With<ChildOf>)>().iter(world).collect();
    for bar in bars {
        if let Ok(mut bar) = world.get_entity_mut(bar) {
            bar.remove::<ChildOf>();
        }
    }
}

/// **Every root a screen could have spawned** — and nothing else.
///
/// `Or<(With<Transform>, With<Node>)>` rather than "everything without a parent", and the difference
/// is a crash: the broad version despawned Bevy's own bookkeeping entities — observers and the like —
/// and the next command touching one panicked with *"the entity with ID 0v0 is invalid; its index
/// now has generation 1"*. A screen only ever spawns things in the world or things on the screen, so
/// those two components are the whole surface, and anything the engine keeps for itself has neither.
///
/// Windows and monitors are excluded because they outlive both screens; that is the one thing here
/// that is genuinely shared.
///
/// **And the map's scene, during a switch to a workspace that shows the map** (#695): see [`TheMapsScene`]. **And the
/// kept chrome, during any switch** (#678): see [`TheKeptChrome`].
pub(crate) fn scene_roots(world: &mut World) -> Vec<Entity> {
    // **Gathered first, then filtered**: the filter reads entities the root query is iterating.
    let mut kept: std::collections::HashSet<Entity> = if keeps_the_scene(world) {
        world.query_filtered::<Entity, TheMapsScene>().iter(world).collect()
    } else {
        std::collections::HashSet::new()
    };
    if world.contains_resource::<Crossing>() {
        kept.extend(world.query_filtered::<Entity, TheKeptChrome>().iter(world));
    }
    world
        .query_filtered::<Entity, (
            Or<(With<Transform>, With<Node>)>,
            Without<ChildOf>,
            Without<Window>,
            Without<bevy::window::Monitor>,
            // **And the surface, for the same reason.** It is not something a screen made — it is
            // how this application draws at all, spawned once at `Startup` and shared by both
            // screens. Sweeping it away on a door change left the next screen with no camera to
            // render into and no clue why.
            Without<crate::surface::SurfaceRig>,
            // **And the guide card, which is the same shape and the same mistake.** It is spawned
            // once in `Startup` by `bevy_debugger_bevy::GuideOverlayPlugin` and never respawned, so
            // one sweep took the agent-to-human channel down for the rest of the process:
            // `paint_guide` then iterates nothing, `tick_guide` goes on scoring checkpoints, and
            // `guide` answers OK over a card that is not on screen. Every launch reached it —
            // `--door` transitions out of the menu on the first frame.
            NotTheGuideCard,
        )>()
        .iter(world)
        .filter(|e| !kept.contains(e))
        .collect()
}

/// The guide overlay's exclusion from [`scene_roots`], in the one shape that survives the feature
/// being off: an empty filter matches everything, which is what "there is no card" means.
#[cfg(feature = "debugger")]
type NotTheGuideCard = Without<bevy_debugger_bevy::GuideOverlay>;
#[cfg(not(feature = "debugger"))]
type NotTheGuideCard = ();

/// **The map's scene: the picture a switch between the workspaces that show the map leaves standing** (#695).
///
/// `docs/ui/vision.md` §4 says Map, World, Kit and Animation share one viewport, and the door sweep took the
/// picture out of it: after a switch to World, Kit or Animation the map's meshes were gone and the viewport was
/// black. The scene is the camera and its key light, and what the map draws — its pieces, the stamped and run
/// sets, and its ground and water. **Nothing else is kept**: the frame, its panels, the Map's own tool tiles and
/// whatever a workspace stages of its own are swept and spawned again, as on every door change, so a switch cannot
/// leave a duplicate or a stale node behind. What would draw the scene a second time skips what stands:
/// `view::setup` (one main camera), `editor::spawn_existing` (one entity per placement), and the stamp, run and
/// terrain redraws, which redraw on a change to the map and take down what they drew.
type TheMapsScene = Or<(
    With<crate::view::MainCamera>,
    With<crate::view::EditorKeyLight>,
    With<crate::editor::Placement>,
    With<crate::editor::StampInstance>,
    With<crate::editor::RunInstance>,
    With<crate::terrain_view::TerrainView>,
)>;

/// **The chrome every switch leaves standing** (#678, #541): the menu bar, the activity bar and the toolbar, lifted off the
/// frame by `lift_the_kept_chrome` and put back on the next one by their keepers, which also draw a bar when none stands.
type TheKeptChrome = Or<(
    With<crate::menu_bar::EditorMenuBar>,
    With<crate::activity_bar::ActivityBar>,
    With<crate::toolbar::Toolbar>,
)>;

/// **Whether this teardown keeps [`TheMapsScene`]**: a switch, to a workspace that shows the map. A leave sweeps
/// it, because the next door is another project; a switch to a workspace whose middle is not the world sweeps it
/// too, so no scene stands behind a page that does not draw it and those switches are the full rebuild they were.
/// `cross` puts the new workspace in before this runs, so the workspace read here is the one being entered.
fn keeps_the_scene(world: &World) -> bool {
    world.contains_resource::<Crossing>()
        && world
            .get_resource::<crate::workspace::Workspace>()
            .is_some_and(|workspace| workspace.shows_the_map())
}

/// **What a door change does to a resource** — the answer, for every one of them, in one place.
///
/// # Why this exists
///
/// `screen.rs` used to claim, a few lines up, that *"leaving a door despawns everything it made and
/// drops the project"*, and defend it: *"A reload cannot be wrong; a partial teardown can be,
/// silently, and the bug lands weeks later looking like something else."*
///
/// **That is not what the code does**, measured on 2026-08-17 and unchanged since: entities are
/// swept by reachability and four resources are named, and the other **fifty-six are not touched at
/// all**. Nothing resets them on entry either — every `OnEnter(Editor)` system is a spawn. So the
/// door change is *already* the partial teardown the comment is spent avoiding, unnamed and
/// unchecked, and the bug class it warns about is already open: edit a tile in kit A, leave, open
/// kit B, and A's undo stack is there to be replayed into B.
///
/// So the list is the deliverable. **This changes no behaviour** — it is step 1 of the one-application
/// design, the step that makes the rest safe and that stands alone if the rest is dropped. What
/// it buys today is that a new resource is a deliberate answer to "what happens to this when the
/// door changes", asked when it is added rather than three weeks later when its stale value
/// surfaces as something else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ownership {
    /// Derived from files on disk. Kept while the kit is unchanged, reloaded when it is not.
    Project,
    /// This workspace's own working state — selections, drags, edit buffers, undo stacks. **Reset.**
    Workspace,
    /// True for as long as the application runs: caches, generations, input, the surface. Kept.
    Session,
}

/// **Every resource the editor's own plugins register, and what a door does to it.**
///
/// Keyed by the full type path, because two crates may name a type alike and the ratchet compares
/// against what the world reports. Unsure cases are classified [`Ownership::Workspace`] on purpose: it is
/// the class that matches what a full teardown would do, so a wrong guess here is conservative
/// rather than a stale value nobody looks for.
pub const OWNERSHIP: &[(&str, Ownership)] = &[
    // ── What was opened, and what was read off disk for it ──────────────────────────────────────
    ("bevy_dark_factory::project::Project", Ownership::Project),
    // **What the PROBLEMS list says for the open map** (HC-27, #794): said again whenever the open map or the words change, which a door change does, so it is kept.
    ("bevy_dark_factory::problems_view::ProblemsSaid", Ownership::Session),
    // **What the activity bar was last spawned with** (HC-27, #794): written the frame the bar is spawned and read by its strip in the same frame, so it is the session's.
    ("bevy_dark_factory::activity_bar::ActivityTabs", Ownership::Session),
    // **Whether the rig bench is open** (HC-26, #793, the anim lane): the person's own toggle, kept across doors like the bench's chord state.
    ("bevy_dark_factory::anim_tab::RigBenchOpen", Ownership::Session),
    // **`Session`: it is the one thing that says which project the asset server reads**, moved by
    // `project_assets::open_project` and by nothing a door change does.
    // **The wish queue is the editor session's, not a door's** (#353, review M4). A wish is what the
    // editor has learned about its own tools in this sitting, and a hand-back it cites can be on any
    // door — carried across, both stay readable, which is the rule the issue states: "the queue lives
    // in the editor session and nothing is lost".
    //
    // **What a door change used to break was the ids**, and that is fixed at the source:
    // `HandBacks::asked` numbers presentations for the whole session, and a note's key carries the
    // map it is on, so the one-wish rule cannot read two hand-backs as one.
    ("bevy_dark_factory::present::HandBacks", Ownership::Session),
    // **The periodic save's clock and its record** (#508): a timer that survived a door change
    // would fire on the new kit with the old kit's interval, so both are the session's.
    ("bevy_dark_factory::autosave::AutoSave", Ownership::Session),
    // **A never-saved buffer's draft clock and the offers it feeds** (#508): both name files of *this*
    // kit, so a door change must drop them -- `Workspace` state is deliberately NOT reset, which is what
    // `the_door_resets_what_it_says_it_owns` caught on the first answer.
    ("bevy_dark_factory::draft::DraftClock", Ownership::Project),
    ("bevy_dark_factory::draft::DraftOffers", Ownership::Project),
    // **The Files workspace's open menu** (#507): a handle while a menu is up, so it is the workspace's.
    ("bevy_dark_factory::files_menu::FilesMenuHandle", Ownership::Project),
    // **The map cards' pictures, queued for a repaint** (#506): a render of the current map, so a
    // door change drops the queue rather than repainting the old kit into a new card.
    ("bevy_dark_factory::map_thumbs::PaintAfterSave", Ownership::Project),
    // **Which step the tour last pointed at** (#510): a step belongs to the tour that is running in
    // this workspace, so the record goes when the workspace's map does.
    ("bevy_dark_factory::tour::PointedAt", Ownership::Project),
    // **A composed issue in progress** (#499): the six fields, the preview and the one filing in
    // flight. `Project`, not `Workspace`: the composer names files and line numbers of *this* kit, so
    // carrying a half-written report across a door change would file against the wrong one.
    ("bevy_dark_factory::issue_compose_panel::Composer", Ownership::Project),
    ("bevy_dark_factory::issue_compose_panel::Filing", Ownership::Project),
    ("bevy_dark_factory::issue_compose_panel::Pending", Ownership::Project),
    // **What the issue composer's labels field holds, as typed** (HC-36, #803): the composer's own text, which goes with the issue it belongs to.
    ("bevy_dark_factory::issue_compose_panel::ComposerFields", Ownership::Project),
    // **The pictures of the AGENT block's question** (HC-36, #803): decoded for the question on screen, kept as `Audit` and `Answers` are.
    ("bevy_dark_factory::audit_view::AuditShown", Ownership::Session),
    // **A composed issue in progress** (#499): the six fields, the preview and the one filing in
    // flight. `Project`, not `Workspace`: the composer names files and line numbers of *this* kit, so
    // carrying a half-written report across a door change would file a report about the wrong one.
    // The door test is what caught the first answer -- `Workspace` state is deliberately not reset.
    ("bevy_dark_factory::issue_compose_panel::Composer", Ownership::Project),
    ("bevy_dark_factory::issue_compose_panel::Filing", Ownership::Project),
    ("bevy_dark_factory::issue_compose_panel::Pending", Ownership::Project),
    // A filed issue's answer and its in-flight step: this door's working state.
    ("bevy_dark_factory::report_issue::Filed", Ownership::Session),
    ("bevy_dark_factory::report_issue::Pending", Ownership::Session),
    // What the viewport drew, so a still can be cropped to it: this door's view, not the map's.
    // The section plane a still may ask for (#472): a view state, put back after the picture and
    // never written to the map.
    ("bevy_dark_factory::view::SectionCut", Ownership::Session),
    ("bevy_dark_factory::view::DrawnExtent", Ownership::Session),
    ("bevy_dark_factory::present::Wishes", Ownership::Session),
    // A lesson cites a hand-back, so it lives as long as the hand-backs do (#351).
    ("bevy_dark_factory::present::Lessons", Ownership::Session),
    // **The turn ledger is the session's** (DL-01, #460): a turn opens on one door and is handed back from another, and what the ledger has
    // written is the person's for good.
    ("bevy_dark_factory::turn_ledger::TurnLedger", Ownership::Session),
    // **The audit's questions and the answers waiting to be written** (DL-07, #466): read off the ledger, which is the person's for good.
    ("bevy_dark_factory::audit_view::Audit", Ownership::Session),
    ("bevy_dark_factory::audit_view::Answers", Ownership::Session),
    // **A proposal to a style page is the design's, which no door change moves** (SG-07, #406): it waits for the person in the AGENT block until answered.
    ("bevy_dark_factory::style_proposals::StyleProposals", Ownership::Session),
    // **`Session`: the style pages `blueprint_style` has served this sitting** (SG-09, #408), which a hand-back may cite lines of: a door change does not make an agent forget what it was told.
    ("bevy_dark_factory::style_followed::StyleServed", Ownership::Session),
    // The prose face (#469): loaded once and true for as long as the app runs, whichever door is open.
    ("bevy_dark_factory::prose::ProseFont", Ownership::Session),
    ("bevy_dark_factory::ui_budget::UiFrame", Ownership::Session),
    ("bevy_dark_factory::ui_budget::GooeySpan", Ownership::Session),
    // **`Session`: the editor's own style sheet** (`crate::style`): its layers' watch, the revision every restyle compares
    // against and the lines the inspector names are the process's look, whichever door is open; a door change rebuilds
    // panels under the same sheet.
    ("bevy_dark_factory::style::StyleWatch", Ownership::Session),
    ("bevy_dark_factory::style::StyleRevision", Ownership::Session),
    ("bevy_dark_factory::style::StyleLines", Ownership::Session),
    // **`Session`: the chrome files and their verdicts** (`crate::chrome_files`, HC-04, #771): the bytes the editor's own interface is
    // read from and what each reader made of every revision are the process's, whichever door is open; a door change rebuilds panels
    // from the same files.
    ("bevy_dark_factory::chrome_files::ChromeFiles", Ownership::Session),
    ("bevy_dark_factory::chrome_files::ChromeVerdicts", Ownership::Session),
    // **`Session`: the reports handed to the editor development agent's tabs** (`crate::report_inbox`, HC-13, #780): which report each tab was handed
    // and has not acknowledged. The tabs are the terminal's, which outlives a door, so a door change must not hand the same report again.
    ("bevy_dark_factory::report_inbox::ReportInbox", Ownership::Session),
    // **`Session`: the agent's chrome writes waiting for the editor's verdict** (`crate::loop_clock`, HC-14, #781): each is timed from the write to the
    // verdict on its own revision, which the chrome files (`Session`) hold whichever door is open.
    ("bevy_dark_factory::loop_clock::PendingWrites", Ownership::Session),
    // **`Session`: the defaults the editor opens on** (`crate::chrome_defaults`, HC-16, #783): the settings and the dock layouts as the
    // defaults files say them, and the defaults they replaced this session. The files are the process's, whichever door is open.
    ("bevy_dark_factory::chrome_defaults::ChromeDefaults", Ownership::Session),
    // **`Session`: the words** (`crate::words`, HC-07, #774): read from the chrome files, so they are the process's, whichever door is
    // open; a door change redraws from the same words.
    ("bevy_dark_factory::words::Words", Ownership::Session),
    ("bevy_dark_factory::words::RequiredWords", Ownership::Session),
    // **`Session`: what the view host decided about each view file** (`crate::view_host`, HC-09, #776): the revision each verdict was
    // made on and the file in use, the same kind of fact as the chrome verdicts, so the process's whichever door is open.
    ("bevy_dark_factory::view_host::ViewHost", Ownership::Session),
    // **`Session`: the project page's drawn pictures** (`crate::project_page`, HC-22, #789): the textures each map card wears, drawn again
    // from the same caches whenever the page redraws, so a door change has nothing to put back.
    ("bevy_dark_factory::project_page::PagePictures", Ownership::Session),
    // **`Session`: the project configuration screen's lines** (`crate::project_config`, HC-22, #789): read from `family.yaml` and the
    // policy while the screen is open and dropped by the screen's own refresh the frame none is, so a door change leaves nothing stale.
    ("bevy_dark_factory::project_config::ConfigShown", Ownership::Session),
    // **`Workspace`: what the Map's Notes list and DATA table are being corrected to** (`crate::editor::map_view`, HC-19, #786): the Map's working state, dropped with the workspace.
    ("bevy_dark_factory::editor::map_view::NoteBeingEdited", Ownership::Workspace),
    ("bevy_dark_factory::editor::map_view::CellBeingEdited", Ownership::Workspace),
    // **`Session`: the settings and keymap screens' answers** (`crate::settings_screen`, `crate::keymap_screen`, HC-29, #796): what each view's source says, the
    // readouts that follow the window, and where the focus was before a patch; made from the two settings files while the screen is open and dropped by
    // its own refresh the frame none is, so a door change leaves nothing stale.
    ("bevy_dark_factory::settings_screen::Shown", Ownership::Session),
    ("bevy_dark_factory::settings_screen::Readouts", Ownership::Session),
    ("bevy_dark_factory::settings_screen::HeldFocus", Ownership::Session),
    ("bevy_dark_factory::keymap_screen::Shown", Ownership::Session),
    // **`Session`: the names written beside the style areas' outlines** (`crate::design_areas`, HC-30, #797): worked out each frame from the areas and the camera
    // and dropped, with the view that draws them, the frame the overlay is off.
    ("bevy_dark_factory::design_areas::AreaNames", Ownership::Session),
    // **`Session`: the lines the Reload panel's view draws** (`crate::editor`, HC-09, #776): decided from `EditorReloads`, which is
    // `Session`, and redecided every frame the panel is open.
    ("bevy_dark_factory::editor::ReloadLines", Ownership::Session),
    // **`Project`: what the Map's DATA list last read of the registered files** (`crate::editor::map_view`, HC-19, #786): read off disk twice a second.
    ("bevy_dark_factory::editor::map_view::DataListed", Ownership::Project),
    // **`Session`: the timings the editor reads** (`crate::style`, HC-08, #775): named by the modules that read a delay, so they are the
    // process's, whichever door is open.
    ("bevy_dark_factory::style::RequiredTimings", Ownership::Session),
    // **`Session`**: which seed the running skin derives from, and the pairs the last refused one named (#754). The
    // sheet is the process's look, whichever door is open, and a door change rebuilds panels under the same skin.
    ("bevy_dark_factory::style::SeedState", Ownership::Session),
    // **`Session`**: whether the style inspector is open is a person's tool over the whole window, kept across doors.
    ("bevy_dark_factory::style_inspect::StyleInspector", Ownership::Session),
    // **`Session`**: which view the compact default opens on (UX-42) is decided once per process, true for as long as the app runs.
    ("bevy_dark_factory::shell_view::OpeningView", Ownership::Session),
    // **`Session`**: the art-under-the-words reading in flight (`crate::art_under`) is a tool's, over the whole window: it hides one
    // chip for a few frames and puts it back, whichever door is open, and a door change must not strand the hidden chip.
    ("bevy_dark_factory::art_under::ArtUnder", Ownership::Session),
    // **`Session`**: whether this run is a development-mode run (`crate::dev_mode`, HC-04, #771) is decided at boot, true for as long as the app runs.
    ("bevy_dark_factory::dev_mode::DevMode", Ownership::Session),
    // **`Session`**: when this editor started (`crate::relaunch`, HC-06, #773), so a relaunch can tell a new build from this one; the process's own fact.
    ("bevy_dark_factory::relaunch::StartedAt", Ownership::Session),
    // **`Session`**: whether this run opens no addresses (it records them instead) is the run's own fact, true for as long as the app runs.
    // **`Session`**: whether this run opens a browser is the run's own fact, true for as long as the
    // app runs. The harness inserts it so a stepped editor records an address instead of launching
    // one (#354), and a test may insert its own.
    ("bevy_dark_factory::app_verbs::LinksOff", Ownership::Session),
    // **`Session`, for the queue's own reason**: which rows the person has unfolded, and what GitHub
    // said about the wishes in them, are facts about this sitting's wishes — the queue outlives a door
    // change, so the rows that read it must too or a wish would be folded again on every switching.
    ("bevy_dark_factory::wish_view::WishOpenRows", Ownership::Session),
    ("bevy_dark_factory::wish_view::WishSearches", Ownership::Session),
    // **`Session`**: whether this run asks GitHub nothing is the run's own fact, true for as long as
    // the app runs (a test inserts it once and every row reads it).
    ("bevy_dark_factory::wish_view::WishSearchOff", Ownership::Session),
    // **`Door`, like the job it reports** (UI-22): a build is this door's project's work, and its
    // record names a map and a camera of a project nobody is looking at after a switching.
    ("bevy_dark_factory::build_view::BuildState", Ownership::Workspace),
    // **`Project`, because the game runs on while a person changes workspace** (NV-09, #386): the process is
    // process-global and its record names the project's root, so a switch keeps it and another project's game is
    // never shown (`game_view::watch_the_game` starts again when the root differs).
    ("bevy_dark_factory::game_view::GameView", Ownership::Project),
    // **`Project`, as the game view it follows**: the Open file rows of the chosen entity (HC-34, #801), read from the project's entity files.
    ("bevy_dark_factory::game_view::FieldRows", Ownership::Project),
    // **`Session`: a Look is carried out on the Map after the switch it asked for**, and a switch resets every workspace's own state
    // (NV-10, #387, `agent_view::PendingLook`).
    ("bevy_dark_factory::agent_view::PendingLook", Ownership::Session),
    // **`Session`: the cue the Sound list marks** (NV-07, #384) is where the person is looking, kept across a switch so a Back to Sound finds it
    // (`nav` restores it), and a cue the next project does not hold is simply not marked.
    ("bevy_dark_factory::world_lists::SelectedCue", Ownership::Session),
    ("bevy_dark_factory::project_assets::ProjectRoot", Ownership::Session),
    // The editor's face is installed over the default font id once and lives as long as the app does (`harness::install_font_in`).
    ("bevy_dark_factory::harness::EditorFont", Ownership::Session),
    ("bevy_dark_factory::project::OpenMap", Ownership::Project),
    ("bevy_dark_factory::workspace::Workspace", Ownership::Project),
    ("bevy_dark_factory::tiles::Mode", Ownership::Project),
    // **The documents each workspace has open** (NV-04, #381) are the person's tabs *for this project*:
    // a switch between workspaces keeps them, and another project reads its own session file.
    //
    // **The store and the file record are not listed**, for the reason `RecentProjects` and
    // `UserSettingsFile` are not: only the binary names the data directory, so a stepped editor has no
    // `SessionStore`, and `SessionFile` exists only once `session::restore` has one to read from. The
    // table lists what a boot of this editor registers — `every_resource_is_classified` compares it
    // against a booted World in both directions — so a type that only a real launch ever inserts
    // belongs beside the other launch-only resources, not here.
    ("bevy_dark_factory::session::Session", Ownership::Project),
    // **The files open in the Files workspace** (GD-11, #373): a project's own text, with what a person typed and has not
    // saved yet, so a switch to the Map and back keeps it. Dropped with the project (`files::keep_the_open_files`).
    // **`Session`: where the pointer last was** (NV-07, #384) is a fact about the window, not about this door — a door change does
    // not move the mouse, and the first pointer event after one sets it again.
    ("bevy_dark_factory::files::PointerAt", Ownership::Session),
    ("bevy_dark_factory::files::Files", Ownership::Project),
    // **The Design workspace's selection and what it last read** (SG-05, #404): the page the person is on, whether Edit is open and the toggle, read off
    // the project's `design/` folder, so a switch to another workspace and back finds the same page and another project starts with none.
    ("bevy_dark_factory::design_view::DesignView", Ownership::Project),
    // **The decoded pictures of the page and the board**, keyed by file and its size and modification time: derived from the project's files.
    ("bevy_dark_factory::design_view::DesignPictures", Ownership::Project),
    // Derived from the kit's meshes: a different kit means different thumbnails.
    ("bevy_dark_factory::thumbs::Thumbnails", Ownership::Project),
    // **The cached portraits already read**, keyed by cache path, which names the mesh's size and modification time (#678): derived
    // from the project's files, and what lets a switch hand the palette its pictures without decoding them again.
    ("bevy_dark_factory::thumbs::Portraits", Ownership::Project),
    (
        "bevy_dark_factory::thumbs::ThumbGeneration",
        Ownership::Project,
    ),
    (
        "bevy_dark_factory::labels::Suggestions",
        Ownership::Project,
    ),
    // **`Project`, because the model is read off the project's own `.env`.** A different project may
    // configure a different endpoint, and the resource latches that it has read one — so carrying it
    // across would leave the band naming a model this project never asked for. The link state goes
    // with it, which is right: it is evidence about a round trip that was made for that project.
    ("bevy_dark_factory::labels::Labeler", Ownership::Project),
    // **The decision model's endpoints, the key from the environment and the last round trip's light** (DM-03, #454): true for as long
    // as the app runs, and the choice itself is the person's setting. The light is kept per choice, so a door change cannot make it
    // name a model nobody asked.
    ("bevy_dark_factory::decision_model::DecisionState", Ownership::Session),
    (
        "bevy_dark_factory::anim_watch::BenchReports",
        Ownership::Project,
    ),
    (
        "bevy_dark_factory::anim_watch::RigWatch",
        Ownership::Project,
    ),
    // **The file watcher's stamps, and they are `Project` because the files are the project's.**
    // A door change can land on a different project — the chooser's own door is a different
    // project — and the stamps are the watcher's memory of *those* files. Carried across, the
    // watcher's first tick on the new project would compare the new files' stamps against the
    // old project's and see every one of them as changed.
    ("bevy_dark_factory::watch::Watched", Ownership::Project),
    // **And the tick's own scratch, for the same reason** — it names the files that changed
    // since the last tick, and those are the previous project's files.
    ("bevy_dark_factory::watch::Due", Ownership::Project),
    // **`Session`, and that is the whole point of it.** Every other problem list in this editor is a
    // tab's working state, capped and cleared by `Esc`; this one answers *"what has gone wrong since
    // the application started"*, which a value thrown away with the door cannot.
    ("bevy_dark_factory::chrome::Journal", Ownership::Session),
    // Chords an agent or the command palette has asked to press: a key one frame from going down belongs to
    // whoever is at the keyboard, not to the map the door is leaving.
    ("bevy_dark_factory::command_run::Chords", Ownership::Session),
    // **`Session`: it is recomputed from the pointer every frame.** `OverUi` answers "is a panel under
    // the cursor" for the gesture drivers, and the cursor belongs to whoever is at the machine rather
    // than to the map a door is leaving. Deriving it again costs one `contains_point` per hovered node.
    ("bevy_dark_factory::view::OverUi", Ownership::Session),
    // The agent operations whose checks are owed: a fact about this project's log.
    (
        "bevy_dark_factory::after_edit::AfterEditQueue",
        Ownership::Project,
    ),
    // **What each owed line's note declared** (#714, NS-19): read from the notes file of the project the
    // line was written in, so it is that project's fact and a door change clears it with the queue.
    (
        "bevy_dark_factory::declared_turns::DeclaredForTurns",
        Ownership::Project,
    ),
    // The channels the check threads and screenshots answer on, and operations waiting for a picture:
    // plumbing true for as long as the app runs, never a value read off a project.
    ("bevy_dark_factory::after_edit::Reports", Ownership::Session),
    ("bevy_dark_factory::after_edit::Shots", Ownership::Session),
    ("bevy_dark_factory::after_edit::ShotWait", Ownership::Session),
    ("bevy_dark_factory::after_edit::PictureMemory", Ownership::Session),
    // ── The door's own working state ────────────────────────────────────────────────────────────
    // The undo stack is the one this list was written for: it is the value that survives into the
    // next kit today.
    ("bevy_dark_factory::build::TileHistory", Ownership::Workspace),
    ("bevy_dark_factory::build::Build", Ownership::Workspace),
    ("bevy_dark_factory::editor::EditorState", Ownership::Workspace),
    ("bevy_dark_factory::editor::MapFraming", Ownership::Workspace),
    ("bevy_dark_factory::editor::CloneDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::MoveDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::PlaceDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::RemovalDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::MarqueeDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::NoteBox", Ownership::Workspace),
    ("bevy_dark_factory::editor::SelectedNote", Ownership::Workspace),
    ("bevy_dark_factory::editor::NotesFilter", Ownership::Workspace),
    // **The open and shut cards name rows of this map's notes file** (#708), like the selection beside it.
    ("bevy_dark_factory::note_card::NoteCards", Ownership::Workspace),
    // **`Workspace`, like `NoteCards`**: a dwell on one map's piece is not a dwell on another's.
    ("bevy_dark_factory::note_card::Dwell", Ownership::Workspace),
    // **The eye of the outliner** (UI-51, #237): the pieces a person hid are rows of the map that was open.
    ("bevy_dark_factory::outliner::Eyes", Ownership::Workspace),
    // **The outliner's locks** (UI-51, #237): ids of this map's placements, like the eye.
    ("bevy_dark_factory::outliner::Locks", Ownership::Workspace),
    ("bevy_dark_factory::editor::RunDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::RunGhostDrag", Ownership::Workspace),
    ("bevy_dark_factory::editor::FineAnchor", Ownership::Workspace),
    ("bevy_dark_factory::editor::Proposal", Ownership::Workspace),
    // **`Session`, and that is the entire reason the resource exists.** `EditorState` — where the
    // counter used to live as `seed` — is rebuilt on every door switching, while the thing comparing
    // against it (`sync_proposal_ghosts`' `Local`) is not. A counter that a door can reset is a
    // counter that eventually reports a proposal as already drawn. See `ProposalClock`'s own doc.
    ("bevy_dark_factory::editor::ProposalClock", Ownership::Session),
    ("bevy_dark_factory::editor::Rung", Ownership::Workspace),
    ("bevy_dark_factory::editor::SizeEdit", Ownership::Workspace),
    ("bevy_dark_factory::editor::FamilyEdit", Ownership::Workspace),
    ("bevy_dark_factory::editor::DataEdit", Ownership::Workspace),
    ("bevy_dark_factory::editor::TerrainEdit", Ownership::Workspace),
    ("bevy_dark_factory::editor::CrowdEdit", Ownership::Workspace),
    ("bevy_dark_factory::balloon::BalloonPreview", Ownership::Workspace),
    // The game's newest verdict on a reload, read from `.live/game.yaml`: true for as long as the app runs.
    ("bevy_dark_factory::live::LiveGame", Ownership::Session),
    // **The editor's own verdicts on the files it draws from** (#200): true for as long as the app runs, like the
    // game's; `sync_terrain_view` forgets and re-decides them whenever one of its files or its map changes.
    ("bevy_dark_factory::live::EditorReloads", Ownership::Session),
    // **Derived from the open map's notes file**: the last good notes the signs and the panel draw (#200). Another map's file starts it afresh.
    ("bevy_dark_factory::notes_view::NotesView", Ownership::Project),
    // **Derived from the open project's `checks.yaml`**: the last good checks the after-edit run asks (#200). Another project's file starts it afresh.
    ("bevy_dark_factory::checks_view::ChecksView", Ownership::Project),
    // **Derived from the open project's `oplog.jsonl`**: what the editor last found when it read the log (#200). Another project's log starts it afresh.
    ("bevy_dark_factory::oplog_view::OplogView", Ownership::Project),
    // **Derived from the open project's `oplog.jsonl`**: the agent's standing undo questions (#744) are read off the log and keyed by its stamp, so another project's log starts them afresh.
    ("bevy_dark_factory::undo_ask_view::UndoAsks", Ownership::Project),
    // **The footprint index of #712** is the log and the open map read off disk, so a door change may
    // drop it: its key names both files, and a rebuild costs one read of the log.
    ("bevy_dark_factory::oplog_index::FootprintIndex", Ownership::Project),
    // **Derived from the open project's `data.yaml` and the files it lists**: what the editor last found when it read them (#200). Another project's registry starts it afresh.
    ("bevy_dark_factory::data_view::DataView", Ownership::Project),
    // **Derived from every board's `board.yaml` and the pictures they list**: what the editor last found when it read their headers (#200). Another map or project starts it afresh.
    ("bevy_dark_factory::reference_view::ReferenceView", Ownership::Project),
    ("bevy_dark_factory::family_host::FamilySettings", Ownership::Session),
    // **`Session`, for `FamilySettings`' reason**: the project's `family/bevy_gooey.yaml` read as the game
    // skin the Game UI preview draws (UI-03, #211). It is a fact about the open project that the panel
    // reads, never the door's working state; a switching keeps it and the file watch fills it again.
    ("bevy_dark_factory::ui_skin::GameSkin", Ownership::Session),
    // **The editor's settings** (UI-70): the defaults, the user's file and the project's laid over them. The user's layer is the app's and the project's layer follows the open project's path (`sync_settings` starts afresh when it moves), so both are true for as long as the app runs.
    ("bevy_dark_factory::settings::EditorSettings", Ownership::Session),
    ("bevy_dark_factory::settings::SettingsView", Ownership::Session),
    // **`Door`, like the camera it sits beside**: the hour the Environment panel's clock buttons
    // hold the preview at (#98). It is a view of the open project, never written to its file, so a
    // door change lets the next project's own clock run.
    #[cfg(feature = "bevy_elements")]
    ("bevy_dark_factory::environment::ClockScrub", Ownership::Workspace),
    #[cfg(feature = "bevy_light_grid")]
    ("bevy_dark_factory::light_overlay::LightOverlay", Ownership::Workspace),
    // **`Project`: the walk to the hour the settings file asks for** (#271), started by a read of that file. A door reset
    // would stop a walk between two hours and leave the preview's clock at neither; carried, it ends at the hour the file
    // it was read from said.
    #[cfg(feature = "bevy_elements")]
    ("bevy_dark_factory::environment::ClockRamp", Ownership::Project),
    // **`Project`: which family crates this project draws a block for, read off its `family.yaml` and settings files**
    // (`family_panel::read_the_files`, which reads again when the project's root moves).
    #[cfg(feature = "bevy_elements")]
    ("bevy_dark_factory::family_panel::FamilyPanel", Ownership::Project),
    // **`Session`: the reflected resources the panel draws for each crate** (UX-18, #746), set up when the plugin is
    // added and true for as long as the app runs. It names which settings types a crate is drawn from, never what an
    // open project holds, so a door change has nothing of its own to reset in it.
    #[cfg(feature = "bevy_elements")]
    ("bevy_dark_factory::family_panel::FamilyRoots", Ownership::Session),
    // **`Project`: whether the Reload panel has news** (#662), the summary of the reload verdicts its walk reads off disk
    // every half second. Reset by a door, the bottom dock would fold for a walk on every switch and open again.
    ("bevy_dark_factory::editor::ReloadNews", Ownership::Project),
    // **`Project`: the project's rust-analyzer** (#611), one server per open Cargo project, killed when the project closes or
    // another opens. A door reset would kill and restart it on every switch, and its first diagnostics take seconds.
    ("bevy_dark_factory::files_lsp::RustAnalyzer", Ownership::Project),
    // **`Door`, like the selection it mirrors**: the entity the inspector edits belongs to the open
    // project's map, and another door's map is another selection.
    ("bevy_dark_factory::inspector_view::PoseInspector", Ownership::Workspace),
    // **`Door`, like the light map beside it**: the areas are those of the open map's level and the outline is a view of that map, so a door
    // change starts afresh (SG-06, #405).
    ("bevy_dark_factory::design_areas::StyleAreas", Ownership::Workspace),
    // **`Session`**: where the person is looking, not this door's state. A door change keeps it, and the
    // pieces that are not on the new map are dropped the next frame.
    // **`Session`**: whether the agent may write is the person's call about the whole sitting, not a door's.
    ("bevy_dark_factory::night_shift::AgentPause", Ownership::Session),
    // **`Session`, with the switch it counts for**: what one pause refused belongs to that pause, and a pause
    // is the person's call about the whole sitting, not a door's. Reset by the switch itself (NS-09, #721).
    ("bevy_dark_factory::night_shift::PauseRefusals", Ownership::Session),
    ("bevy_dark_factory::night_shift::AgentActivity", Ownership::Session),
    // **`Session`**: which client is talking is true for the whole sitting, not for one door — the
    // agent that made a wish about the last map is still the agent after a switching.
    ("bevy_dark_factory::present::AgentClient", Ownership::Session),
    // **`Session`**: whether hand-backs are answered in the AGENT block is the person's choice for the sitting, like the pause.
    ("bevy_dark_factory::night_shift::HandBackHere", Ownership::Session),
    // **`Session`, and it has to be**: a follow raised while the Kit door is open asks for the Map,
    // and the switching that answers it resets the door's own state — so a request kept in a `Door`
    // resource would be erased by the very switching it asked for. `Camera state only`, like `Rig`,
    // but it outlives the door for that one reason.
    ("bevy_dark_factory::follow::Following", Ownership::Session),
    // **`Session`, and for `Following`'s exact reason**: a reveal raised on the Kit door asks the
    // editor to open the Map, and the switching that answers it resets the door's own state — so a
    // request kept in a `Door` resource would be erased by the very switching it asked for. AF-03, #359.
    ("bevy_dark_factory::reveal::Revealing", Ownership::Session),
    // **The finder's index is the session's** (NV-05, #382): it is built from the project's files and
    // from the open map, both of which are read off disk, so a door change keeps it rather than
    // empties it — and a rebuild on the next frame costs one comparison.
    ("bevy_dark_factory::goto::GotoIndex", Ownership::Session),
    // **Which finder is open is this session's too**: the palette is a modal over every workspace, as
    // `confirm` is, and a switch made with it open must not be forgotten while it is still drawn.
    ("bevy_dark_factory::goto::Finder", Ownership::Session),
    // **The project's file index is the session's** (#501): one background thread follows the project's files for every workspace, so a
    // door change keeps it (a reset would stop the thread and walk the project again). It follows the project's root on its own
    // (`project_index::follow_the_project`), which a door change does not move, so it is not `Project` either.
    ("bevy_dark_factory::project_index::ProjectIndex", Ownership::Session),
    // **A harness marker, the session's**: the stepped editor asks the index to finish its first listing before it runs a frame.
    ("bevy_dark_factory::project_index::WaitsForFirstListing", Ownership::Session),
    // **The folders outside the project that panels read are the session's** (#501 item 18): the person's settings folder and the turn
    // ledger's. One thread for each folder follows it for every workspace, so a door change keeps it (a reset would stop the threads and
    // list the folders again). The folders are the person's, not a project's, so it is not `Project`.
    ("bevy_dark_factory::project_index::OutsideFiles", Ownership::Session),
    // **The Back history is the session's** (NV-06, #383): it is the places this sitting has stood in,
    // bounded at `nav::NAV_HISTORY_MAX` and deliberately not saved. A door change is one of the moves a
    // person wants back, so carrying it across is the whole point.
    ("bevy_dark_factory::nav::History", Ownership::Session),
    // **`Session`: the camera each workspace was left at** (UX-36, #757). A door change is exactly the
    // move that reads this value, so a `Door` classification would clear the very thing it exists to
    // carry — and a workspace's view is where this sitting was looking, not one door's documents.
    ("bevy_dark_factory::nav::PlacesHeld", Ownership::Session),
    // **`Session`**: which inspector heading was last brought into view is where the person's eye
    // was sent, not a fact about this door's documents.
    ("bevy_dark_factory::reveal::InspectorReveal", Ownership::Session),
    // **`Session`**, derived from `Following` every frame: a chip's sentence is about the sitting's
    // agents, not about this door's documents, and it is rebuilt on the next frame from a queue that
    // is itself `Session` — a `Door` classification would blank it for one frame for no reason.
    ("bevy_dark_factory::follow::LookChip", Ownership::Session),
    // **`Session`**: how far the person has put the Refused state away is their call for the sitting —
    // a door change does not make the next refusal news again, and the count it is compared with
    // (`night_shift::PauseRefusals`) is the one pause's, not a door's.
    ("bevy_dark_factory::follow::HiddenRefusal", Ownership::Session),
    // **The view lease store is the session's** (UX-13, #742): the eye it leases is the workspace's and
    // the section cut is the session's, and `view_lease::prune_the_leases` is what ends a surface lease
    // when the workspace's eye goes. Making this `Workspace` would end the cut's lease with a door
    // change, which is not what its owner does.
    ("bevy_dark_factory::view_lease::ViewLeases", Ownership::Session),
    // **How far the ViewChanged state was put away**, by the store's serial: the same rule the Refused
    // state's Hide follows (`follow::HiddenRefusal`), so it is the session's too.
    ("bevy_dark_factory::view_lease::PutAwayView", Ownership::Session),
    // **`Session`, and by the chip's own rule**: the cursor it is measured from is where this sitting's
    // person has read to, in the log of the project they have open. It is keyed by the project root and
    // read off disk when that root changes, so a door change neither empties it nor points it at the
    // next kit's log.
    ("bevy_dark_factory::looked::Looked", Ownership::Session),
    // **`Session`, and derived for `LookChip`'s reason**: the cue's count is read through it every frame,
    // and a door change that blanked it would make the count say nothing for the frame the new door
    // draws. It is keyed by the log's own file, so a project change re-reads rather than reports the old
    // one's changes.
    ("bevy_dark_factory::agent_view::UnseenCache", Ownership::Session),
    // **`Workspace`, and it has to be**: the marked ids are *this map's* placements, read from this
    // map's log against this map's rows (UX-31, #752). Carried across a door they would underline
    // pieces the next map does not have, and the next map's own pass fills them from its own log on
    // the first frame.
    ("bevy_dark_factory::marked::Marked", Ownership::Workspace),
    // **`Session`**: a note's lease is a conversation's, not a door's — the agent holding it goes on
    // holding it while the person works on another workspace, so the ring must be there when they come
    // back to the Map (UX-32, #753). Its ids are re-checked against whichever map is open on the first
    // frame, so carrying them costs nothing and a door change does not blink the ring out.
    ("bevy_dark_factory::declared_hold::DeclaredHold", Ownership::Session),
    ("bevy_dark_factory::declared_hold::HolderChip", Ownership::Session),
    // **`Session`**: a change with nothing on the map to frame is named in the cue for one step when the
    // person's Look passes it, which is about this sitting's reading, not this door's documents.
    ("bevy_dark_factory::follow::ShownChange", Ownership::Session),
    // **`Session`, the drawn overlays' own bookkeeping** (HC-28, #795): each is rebuilt from the frame's other state every frame (the balloon's place, the dwell card's body, the Used by line, the notes' decoded
    // captures), so none says anything about a map.
    ("bevy_dark_factory::balloon::BalloonShown", Ownership::Session),
    ("bevy_dark_factory::crosslinks::UsedBy", Ownership::Session),
    ("bevy_dark_factory::note_card::DwellBox", Ownership::Session),
    ("bevy_dark_factory::note_card::NoteCaptures", Ownership::Session),
    // **`Session`**: what the person has hidden of the shell (the left panel, Zen mode) is their call for the sitting, not a door's;
    // the next door's frame is folded the same way the frame of this one was.
    ("bevy_dark_factory::shell_view::ShellView", Ownership::Session),
    // **`Session`, and derived**: which docks are drawn over the room and how much of the viewport they cover are read off the
    // frame every frame (UX-43, #765), so a door change recomputes them in its first frame and has nothing of its own to carry.
    ("bevy_dark_factory::dock_float::FloatingDocks", Ownership::Session),
    ("bevy_dark_factory::dock_float::RoomCover", Ownership::Session),
    ("bevy_dark_factory::selection::Selection", Ownership::Session),
    ("bevy_dark_factory::inspector_follow::InspectorFollow", Ownership::Session),
    // **The console's ring is the session's** (#509): the first lines of a run are written before `DefaultPlugins` and
    // before there is a project to be about (`log_file` opens at `main`'s first instruction), so a door change must not
    // empty the panel a person opened to read them. Its `hidden` filters and its open line are the same session's.
    ("bevy_dark_factory::console::Console", Ownership::Session),
    // **The frame profile's ring is the session's too** (#504): a frame history is a fact about this process, not about
    // the project it happens to have open, and a door change that emptied it would erase the stutter a person opened the
    // panel to find.
    ("bevy_dark_factory::profile::Profiler", Ownership::Session),
    // **And the layout's mark** (#678): the instant the layout span began, read in the same frame's `PostUpdate`.
    ("bevy_dark_factory::profile::LayoutMark", Ownership::Session),
    // **The Kit's warmed scan is the session's** (#541): it is keyed on the project's root and lands only into a memo
    // with no answer, so a door change neither stops it nor lets another project's answer in.
    ("bevy_dark_factory::tiles::ScanWarming", Ownership::Session),
    // **`Door`, like the light map**: the audio panel's buses, cue names and selection are read from
    // this door's `family/bevy_siren.yaml`, and another project's sound is another file.
    #[cfg(feature = "bevy_siren")]
    ("bevy_dark_factory::audio_panel::AudioPanel", Ownership::Workspace),
    // **`Workspace`, like the audio panel it sits beside**: the anchor and the palette are read from this door's
    // `family/bevy_siren.yaml`, and the lists and the library are this project's.
    #[cfg(feature = "bevy_siren")]
    ("bevy_dark_factory::semantic_panel::SemanticPanel", Ownership::Workspace),
    // **`Session`, not `Door`**: the icon sheet is decoded from the chrome file `assets/ui/icons.png` (`ChromeFiles`) once and
    // its handles live in `Assets`, which outlives a door switching. Decoding it again on every door
    // would leak one image per switching; a sheet saved in the checkout replaces the image under the same handle.
    ("bevy_dark_factory::toolbar::ToolbarAtlas", Ownership::Session),
    // **`Session`: the faces waiting to replace a face a chrome file changed, and the revision of each face's file the store holds**
    // (`crate::chrome_fonts`, HC-17, #784). The faces are the process's, whichever door is open.
    ("bevy_dark_factory::chrome_fonts::FontSwaps", Ownership::Session),
    ("bevy_dark_factory::editor::Folded", Ownership::Workspace),
    ("bevy_dark_factory::editor::StampPicture", Ownership::Workspace),
    // **`Workspace`, except across a switch**: a leave empties the lock, but `close_the_door` keeps it
    // when a workspace switch is in flight (NV-02, #379), because the selection follows the lock and a
    // switch never drops the selection.
    ("bevy_dark_factory::editor::TargetLock", Ownership::Workspace),
    ("bevy_dark_factory::editor::UnderCursor", Ownership::Workspace),
    // The palette's own order, rewritten whenever it rebuilds: what the booth bakes first is a fact
    // about what this door is showing, not about the kit.
    ("bevy_dark_factory::thumbs::ThumbOrder", Ownership::Workspace),
    // **`Door`, because a job is this door's work** (UI-22, #223). A bake carried across a door change
    // would name a portrait of a project nobody is looking at, and a stop request would land on a job
    // that is no longer the one holding the booth.
    ("bevy_dark_factory::jobs::Jobs", Ownership::Workspace),
    ("bevy_dark_factory::editor::EdgeFaults", Ownership::Workspace),
    ("bevy_dark_factory::tiles::ImportState", Ownership::Workspace),
    ("bevy_dark_factory::tiles::CellEdit", Ownership::Workspace),
    ("bevy_dark_factory::tiles::DerivedEdges", Ownership::Workspace),
    ("bevy_dark_factory::tiles::HeightEdit", Ownership::Workspace),
    ("bevy_dark_factory::tiles::LatticePick", Ownership::Workspace),
    ("bevy_dark_factory::present::Presenting", Ownership::Workspace),
    // **A held hand-back is the door's, for `Presenting`'s reason** (NS-08, #720): the operations it names are the open map's.
    ("bevy_dark_factory::present::HeldHandBack", Ownership::Workspace),
    ("bevy_dark_factory::present::PresentationReply", Ownership::Workspace),
    // **A blocker table is the door's, for `Presenting`'s reason** (UX-09, #743): every row it shows is a line of the open map's log.
    ("bevy_dark_factory::history_blockers::Asked", Ownership::Workspace),
    ("bevy_dark_factory::history_blockers::Picked", Ownership::Workspace),
    ("bevy_dark_factory::tiles::MapView", Ownership::Workspace),
    ("bevy_dark_factory::tiles::NoteEdit", Ownership::Workspace),
    ("bevy_dark_factory::tiles::ScaleEdit", Ownership::Workspace),
    ("bevy_dark_factory::tiles::StagedLift", Ownership::Workspace),
    // The library row you were last on. `Door`, because a different kit's ids mean nothing here —
    // a remembered `furniture/sofa` pointing into `site` would land the cursor on nothing.
    ("bevy_dark_factory::tiles::LibraryCursor", Ownership::Workspace),
    // What the automatic scan has done and what the list is drawn from: both keyed by mesh path
    // or row text, and two kits sharing either would have the second one's first frame silently
    // skipped — the `badges::ShowingFor` hazard, one panel over.
    ("bevy_dark_factory::tiles::AutoScanned", Ownership::Workspace),
    ("bevy_dark_factory::tiles::DrawnRows", Ownership::Workspace),
    // What the shelf strip says: counts of this kit's own rows, so a second kit would draw the first one's until its rows were drawn.
    ("bevy_dark_factory::tiles::ShelfStrip", Ownership::Workspace),
    ("bevy_dark_factory::compose::ComposeState", Ownership::Workspace),
    ("bevy_dark_factory::compose::Budget", Ownership::Workspace),
    (
        "bevy_dark_factory::compose::StagedCarousel",
        Ownership::Workspace,
    ),
    ("bevy_dark_factory::anim_tab::BenchState", Ownership::Workspace),
    (
        "bevy_dark_factory::anim_tab::AdoptExclude",
        Ownership::Workspace,
    ),
    ("bevy_dark_factory::anim_stage::BenchAb", Ownership::Workspace),
    (
        "bevy_dark_factory::anim_stage::BenchCamera",
        Ownership::Workspace,
    ),
    (
        "bevy_dark_factory::anim_stage::BenchScrub",
        Ownership::Workspace,
    ),
    (
        "bevy_dark_factory::anim_watch::MeasureQueue",
        Ownership::Workspace,
    ),
    ("bevy_dark_factory::labels::LabelQueue", Ownership::Workspace),
    ("bevy_dark_factory::filter::Filters", Ownership::Workspace),
    ("bevy_dark_factory::snip::SnipEdit", Ownership::Workspace),
    // **A report cannot survive the door change it may be reporting on.** It holds a frozen frame
    // of the old door and entity ids from its layout, so carrying it across would record the screen
    // a person has already left.
    ("bevy_dark_factory::report::ReportEdit", Ownership::Workspace),
    ("bevy_dark_factory::notice::Showing", Ownership::Workspace),
    // **`Door`, because it is what is on screen right now.** A toast is an event's tail — carrying
    // one into the next kit would announce a refusal about a door the author has already left.
    ("bevy_dark_factory::notice::Toast", Ownership::Workspace),
    // Holds entity ids from the frame this screen spawned, so it is meaningless the moment those
    // are despawned — and `chrome::spawn_frame` replaces it on every entry.
    ("bevy_dark_factory::chrome::Frame", Ownership::Workspace),
    // The badge layer's entities go with the door, so the key that says which tab they were
    // built for has to go with them — a stale key would suppress the first rebuild on the next
    // kit and the badges would simply never appear.
    ("bevy_dark_factory::badges::ShowingFor", Ownership::Workspace),
    // **What the layer draws is the key's answer**, so it goes with the key: a census that outlived its door would draw the old kit's boxes on the next one.
    ("bevy_dark_factory::badges::BadgeCensus", Ownership::Workspace),
    // What the live tab is drawing into the viewport, re-derived every frame in `Phase::Sense` —
    // so a stale value survives no frame and this classification changes nothing. `Door` all the
    // same: it describes the door's own world, and a resource that says "the Map's cube is here"
    // while the Kit door is open would be a lie for exactly as long as it took to notice.
    ("bevy_dark_factory::view::Rig", Ownership::Workspace),
    // A half-typed token draft is the door's working state — a draft naming a token for one
    // kit's vocabulary is meaningless standing in another.
    (
        "bevy_dark_factory::token_prompt::TokenPrompt",
        Ownership::Workspace,
    ),
    // ── True for as long as the application runs ────────────────────────────────────────────────
    // The surface is how this application DRAWS — see `crate::surface`, and `scene_roots`, which
    // excludes its entities for the same reason.
    ("bevy_dark_factory::surface::Surface", Ownership::Session),
    // **The sequencer's own state is `Session`, and the reason is the same as the surface's.**
    // A capture in flight is bound to *this* application — to the renderer that can read the
    // pixels back and to the clock that is counting the frames. **A door change does not
    // invalidate it**: the run carries on, and the frames it takes are of the editor as it is,
    // which is the point of the run. The run's *work* — the operation it applies — is dispatched
    // through the operation registry against the map that is open, and the map is `Project`, so
    // the map it acts on is the one the door change reloads.
    (
        "bevy_dark_factory::sequencer::Sequencer",
        Ownership::Session,
    ),
    // **And whether this application can write a frame at all** — settled once, at startup, from
    // the render world's presence. It cannot change while the application runs, so it is
    // `Session` for the same reason: a door change does not make a headless editor able to
    // render.
    (
        "bevy_dark_factory::sequencer::CanRender",
        Ownership::Session,
    ),
    ("bevy_dark_factory::keys::Live", Ownership::Session),
    // **`Session`: this frame's input is nobody's workspace** (DL-02, #470). It is reset every frame by `hands::count_the_frame`, so it carries no
    // state across a door change — the frame after one is the person's, as every frame with no agent driving it is.
    ("bevy_dark_factory::hands::Hands", Ownership::Session),
    ("bevy_dark_factory::keys::Repeat", Ownership::Session),
    // **The one prompt outlives a door on purpose**, because it is asked on both sides of one:
    // `chooser` raises delete and quit on the menu, `editor` raises the leaving question from
    // inside a door, and the resource that carries them cannot belong to either. Its *panel* is
    // per-screen (`ConfirmPlugin` spawns on both `OnEnter`s) because `scene_roots` sweeps roots on
    // a screen change — the state is session-wide, the pixels are not.
    ("bevy_dark_factory::confirm::Confirm", Ownership::Session),
    ("bevy_dark_factory::confirm::PictureWithoutTheQuestion", Ownership::Session),
    ("bevy_dark_factory::view::Pointer", Ownership::Session),
    // Persisted to disk under `target/`, so that STALE is truthful at startup rather than after the
    // bench's first audit.
    (
        "bevy_dark_factory::anim_cache::BenchCache",
        Ownership::Session,
    ),
    (
        "bevy_dark_factory::anim_watch::BenchGeneration",
        Ownership::Session,
    ),
    (
        "bevy_dark_factory::anim_plots::BenchPlots",
        Ownership::Session,
    ),
    (
        "bevy_dark_factory::anim_stage::GhostMaterial",
        Ownership::Session,
    ),
    (
        "bevy_dark_factory::label_booth::ShotRig",
        Ownership::Session,
    ),
    (
        "bevy_dark_factory::labels::LabelGeneration",
        Ownership::Session,
    ),
    // In-flight vision-model work. Dropping it mid-request would strand the task, not cancel it.
    ("bevy_dark_factory::labels::LabelTasks", Ownership::Session),
    // **The armed composition, and the same answer.** It is the author's intent — *which
    // composition the next click stamps* — and it is a name, not a cursor. Measured on 2026-10-21:
    // the COMPOSE tab armed a house and said *"the map tab stamps it"*, and there was no map tab
    // in that process, because the door is chosen at startup. The author's only route to a stamp
    // was to leave, come back through the menu, re-open the map, and **re-arm the composition by
    // hand** — the arm had been reset with the rest of the door's working state. Sixteen house
    // compositions were defined in Sanctuary's project and not one was stamped on either map.
    //
    // `Door` here would be the class that matches what a full teardown does, and the teardown is
    // right about everything *except* this: a door change is not a new author. See
    // `compose::Armed`.
    ("bevy_dark_factory::compose::Armed", Ownership::Session),
    // **The composition picker's cursor, and the same answer.** It is the author's cursor in the
    // author's list, and it is where the arm is going to be taken from — so it belongs with the arm
    // rather than with the door's own working state.
    (
        "bevy_dark_factory::compose::picker::Picker",
        Ownership::Session,
    ),
    // **The terminal's shells, and this is the one resource the whole feature turns on.**
    //
    // `Session`, and it is the reason the terminal survives a door at all: a person starts
    // `cargo build` on the Map door, crosses to Kit, and the build is still running with its
    // scrollback intact. `Door` here would kill the child (`TerminalSession`'s `Drop` hangs it up), and
    // the cost of that is somebody's twenty-minute build.
    //
    // It is also *not* a `Node`, so [`scene_roots`]' sweep cannot reach it — a fact this table states
    // rather than leaves to be discovered by a `cargo build` that vanished.
    ("bevy_dark_factory::terminal::Terminal", Ownership::Session),
    // **`Session`, because it says who is at the keyboard.** A door change does not change who is
    // sitting there; and a `Door` classification would clear the flag on the way out, which is exactly
    // what `OnExit(Editor)` already does deliberately (`give_the_keyboard_back`). Two things resetting
    // it is not a bug, but the second one is the one that means something.
    (
        "bevy_dark_factory::terminal_pane::TerminalFocus",
        Ownership::Session,
    ),
    // **`Session`: the cell count the pane last asked for, the caret's blink, a drag in progress.**
    // Not `Door`, because none of it is per-project and all of it is re-derived: the resize system
    // recomputes the cells from the body's layout on the first frame of the next door, and a stale
    // count is one frame that asks the shell for the size it already has — which `resize` refuses.
    (
        "bevy_dark_factory::terminal_pane::TerminalPane",
        Ownership::Session,
    ),
    // **`Session`, like the focus it refines** (#321): it says whether the terminal's find box is open
    // and has the keys. The box is a child of the pane's body, so the door's sweep takes it, and
    // `forget_a_find_box_that_went` closes the flag on the next frame; a `Door` reset would be a second
    // thing closing it.
    (
        "bevy_dark_factory::terminal_pane::TerminalFind",
        Ownership::Session,
    ),
    // **`Session`: the measured advance of one glyph in the shipped face.** It is a fact about the
    // font, not about a door, and re-measuring it costs a frame of `TextLayoutInfo`.
    (
        "bevy_dark_factory::terminal_view::CellMetrics",
        Ownership::Session,
    ),
    // **`Session`, and the reason is that this is a drawing cache rather than a value.**
    //
    // `Door` would mean `reset_door_state` removes and re-initialises it — one more type in a
    // forty-type macro whose list and table are compared by a ratchet, for a `Vec` that the draw
    // system overwrites the first time it finds a row whose cells differ. What the row *says* is that
    // the cache is not a fact about a project, which is the question the table asks.
    ("bevy_dark_factory::terminal_view::Drawn", Ownership::Session),
    // **The shell's arrangements** (NS-27, #729). The swap-back slot is *where you were*, so it is the session's:
    // opening another door and coming back starts with nothing to swap to, which is what a slot means. The name
    // box's field is the workspace's the person opened it in — a half-typed name is that workspace's question,
    // not the next one's.
    ("bevy_dark_factory::layout_arrangements::SwapBack", Ownership::Session),
    ("bevy_dark_factory::layout_arrangements::ArrangementName", Ownership::Workspace),
    // **The Agent workspace's views (HC-25, #792).** `Session`: a once-only flag saying the shared text marks are registered, true for as long as the app runs.
    ("bevy_dark_factory::agent_marks::ensure::Registered", Ownership::Session),
    // `Workspace`: whether the rig list is shown is the bench's own working state, kept beside its node so a list drawn again comes back as it stood.
    ("bevy_dark_factory::anim_tab::RigBenchOpen", Ownership::Workspace),
    // `Project`: the words the PLAN row says are read off the project's plan file.
    ("bevy_dark_factory::night_shift::PlanSaid", Ownership::Project),
    // `Project`: the card's two pictures are read off the project's ledger and files, and read again when the project is.
    ("bevy_dark_factory::night_shift::Shots", Ownership::Project),
    // `Session`: a harness switch that makes a run report no file chooser, inserted by a test and true for the whole run.
    ("bevy_dark_factory::picker::PickerOff", Ownership::Session),
    // `Workspace`: what the Meshes tab's detail view reads is the open mesh's own working state, reset with the door that shows it.
    ("bevy_dark_factory::tiles::mesh_detail::MeshDetail", Ownership::Workspace),
];

/// What a door change does to this resource, or `None` if nobody has said.
pub fn ownership(type_path: &str) -> Option<Ownership> {
    OWNERSHIP
        .iter()
        .find(|(name, _)| *name == type_path)
        .map(|(_, class)| *class)
}
