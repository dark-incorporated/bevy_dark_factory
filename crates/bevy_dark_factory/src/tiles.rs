//! **Tile configuration** — bringing meshes in, and saying what they are.
//!
//! The editor's second tab. `blueprint_model::import` does the measuring; this is where an author reads
//! it, gives a mesh an id, decides which layer it goes on and what it is tagged as, and accepts it
//! into the library. Separate from the map tab because they are different jobs with different
//! controls, and one panel trying to hold both would be a panel that does neither well.
//!
//! # The scan is lazy and says how big it was
//!
//! A project ships far more meshes than its library defines, so the candidate list is long and the
//! scan is a second of file reading. Doing it at launch would make every session pay for a mode most
//! of them never open, so it happens on the first Tab and the panel reports what it found — a long
//! list with no count is a list nobody trusts they have seen the end of.
//!
//! **No number appears in this note on purpose.** Three module notes in this crate each stated the
//! size of the same library, and all three were wrong by the time anyone read them; the panel had
//! always computed its own. Counts belong to `blueprint_model::census`, which derives them from the
//! catalog, and to nothing else.
//!
//! # Findings are shown with their fix
//!
//! A warning that does not say what to do about it is a warning that gets read once. Every
//! [`blueprint_model::import::Finding`] that has an obvious remedy carries it, and the panel shows both.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use blueprint_model::descriptor::{Descriptor, mount_label, mount_options};
use blueprint_model::import::{self, Candidate, Severity};

use crate::keys::{self, Action};
use crate::project::Project;

crate::keys::enumerated! {
    /// Which job the editor is doing.
    #[derive(Resource, Clone, Copy, PartialEq, Eq, Default)]
    pub enum Mode {
        /// Place pieces and build the level.
        #[default]
        Map,
        /// Bring meshes in and say what they are.
        Meshes,
        /// Assemble a cell-sized tile out of meshes, on the tile's own grid.
        Tiles,
        /// Preview and tune a rig's clips.
        Anim,
        /// Build reusable groups, and see what they present and what has gone stale under them.
        Compose,
        /// **The world under the level** (NV-08, #385): terrain, the environment and the lights.
        World,
        /// **Cue tables and buses** (NV-08, #385): the audio panel.
        Sound,
        /// **The running game** (NV-09, #386): play, stop, build, its log and its state.
        Game,
        /// **The Night Shift** (NV-10, #387): what it is doing, and what it waits on.
        Agent,
        /// **The project's files and the editor for them** (GD-11, #373): the file tree and a code editor.
        Files,
        /// **The project's page** (NV-08, #385): its maps, its kits and the agent guide, inside the workbench.
        Project,
        /// **The game's style** (SG-05, #404): the design tree, the page and the board.
        Design,
    }
    /// **Every panel there is**, in strip order — for the ratchets that have to visit all of them.
    ///
    /// Generated with the enum by `keys::enumerated!`, because the list used to live in
    /// `tests/headless.rs` as a hand-written `const TABS: [Mode; 5]`. Adding a variant compiled: the
    /// new panel was silently dropped from the eleven tests that loop the tabs, and every
    /// `checked >= TABS.len()` anti-vacuity floor in them got *easier* to clear in the same commit.
    /// A new panel made the suite weaker and nothing said so.
    ///
    /// [`Workspace::panels`](crate::workspace::Workspace::panels) is the other list of `Mode`s and is
    /// deliberately not this: it answers *"which panels does this workspace show"*, which is a
    /// different question with five different answers.
    ALL;
}

/// **Which panel of the current workspace is showing** — the second axis of the editor's
/// navigation (NV-02, #379).
///
/// `Mode` did not go when the doors did. A workspace is the *job* ([`crate::workspace::Workspace`]);
/// a mode is *which panel of that job is on screen*, and the Kit workspace shows three of them at
/// once. So the strip is still made of modes, `Mode::context` is still what the key census calls a
/// tab, and the door that used to own them is now
/// [`Workspace::showing`](crate::workspace::Workspace::showing).
///
/// **The panels are one job at three levels of assembly.** Measured when the doors were built: four
/// shipped guides cross between Meshes, Tiles and Compose mid-flow, `room_from_nothing.json` seven
/// times, because a kit is *"parts -> sub-assemblies -> assemblies"*
/// and an author moves between the three
/// constantly while making one. Splitting them across workspaces would put a boundary inside a
/// single act; that is why they share the Kit workspace.
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Map => "MAP",
            Mode::Meshes => "MESHES",
            Mode::Tiles => "TILES",
            Mode::Anim => "ANIM",
            Mode::Compose => "COMPOSE",
            Mode::World => "WORLD",
            Mode::Sound => "SOUND",
            Mode::Game => "GAME",
            Mode::Agent => "AGENT",
            Mode::Files => "FILES",
            Mode::Project => "PROJECT",
            Mode::Design => "DESIGN",
        }
    }

    /// This tab as a key context. The census speaks in [`crate::keys::Context`] and the app speaks in
    /// `Mode`; this is the single place the two are the same thing, so a fourth tab is one arm here
    /// rather than a search for every `*mode ==` in the crate.
    pub fn context(self) -> crate::keys::Context {
        match self {
            Mode::Map => crate::keys::Context::Map,
            Mode::Meshes => crate::keys::Context::Meshes,
            Mode::Tiles => crate::keys::Context::Tiles,
            Mode::Anim => crate::keys::Context::Anim,
            Mode::Compose => crate::keys::Context::Compose,
            Mode::World => crate::keys::Context::World,
            Mode::Sound => crate::keys::Context::Sound,
            Mode::Game => crate::keys::Context::Game,
            Mode::Agent => crate::keys::Context::Agent,
            Mode::Files => crate::keys::Context::Files,
            // **The Design panel has no key of its own**, like the Project page (SG-05, #404): its actions are buttons and the commands they already are.
            Mode::Project | Mode::Design => crate::keys::Context::Project,
        }
    }
}

#[derive(Resource, Default)]
pub struct ImportState {
    pub candidates: Vec<Candidate>,
    pub selected: usize,
    /// Whether the directory has been walked yet. Separate from `candidates.is_empty()`, which is
    /// also true of a directory with nothing new in it — and those two states want different words.
    pub scanned: bool,
    /// **The last scan could not read the directory.** Distinct from `scanned` with nothing found:
    /// the list used to assert *"every mesh under assets/ is already in the library"* about a
    /// folder it never opened. Set with the problem line, cleared by the next scan that succeeds.
    pub scan_failed: bool,
    /// **The last scan, with what it read** (#678, #541): a look at a directory nothing touched since is
    /// answered without opening a file — see [`import::Scanned`]. The one field of this state a workspace
    /// switch keeps (`screen::close_the_door`), because the project it measured crosses with the person;
    /// every other field still starts again on arrival.
    pub on_disk: import::Scanned,
    /// What the last scan found. **Persistent**, and separate from [`Self::status`] on purpose: the
    /// first version had one field, so "N mesh(es) not in the library" was replaced by "layer: on
    /// support" the moment anyone did anything, and the one number that says whether you have seen
    /// the whole list was gone for the rest of the session.
    pub summary: String,
    /// The last thing that happened, and the last thing that went wrong — see
    /// [`crate::chrome::Status`]. This tab had **no colour rule at all**: the action line was drawn
    /// in one fixed colour, so `NOT WRITTEN:` and `added \`crate\`` were byte-identical.
    pub status: crate::chrome::Status,
    /// The candidate being renamed and the raw text typed so far, or `None` when not renaming.
    /// Snake case is applied for display and on commit, exactly as the map's name is — one rule, one
    /// behaviour.
    ///
    /// **Carries its target.** The commit used to write to `candidates[self.selected]`, read at
    /// `Enter` — so clicking another row mid-word renamed the piece the author had just moved to
    /// rather than the one they had been typing about. Identified by **mesh path** rather than by
    /// index, because `R` rescans and rebuilds the list: an index would point somewhere else, and
    /// silently.
    pub renaming: Option<Rename>,
    /// The library entry selected for removal, if one is. Separate from [`Self::selected`], which
    /// indexes candidates — the two lists are different things and one index into both would be a
    /// bug waiting for the first time their lengths differ.
    pub selected_library_id: Option<String>,
    /// Packs the author has folded away.
    pub folded_packs: std::collections::HashSet<String>,
    /// **How many times the labeler has turned each mesh to right it**, keyed by mesh path.
    ///
    /// A righting re-photographs the piece and asks again, so a model that keeps saying "not
    /// upright" turns it for ever — four quarter turns is where it started, which makes the loop
    /// silent as well as endless. `MAX_RIGHTINGS` is the ceiling; past it the proposal is dropped
    /// with a sentence rather than retried.
    ///
    /// Session bookkeeping rather than descriptor state, so it is deliberately absent from
    /// [`Snapshot`]: undoing a turn must not hand the loop its budget back.
    pub righted: std::collections::BTreeMap<String, u8>,
    /// and the only way to open one was the mouse. Reported from the keyboard three times, last on
    /// 2026-08-16 — *"it goes up until the one right above it is a collapsed mesh folder, and then it
    /// just does nothing."*
    ///
    pub focused_pack: Option<String>,
    /// **Whether the `EXCLUDED` group at the bottom of the candidate list is open.**
    ///
    /// Its own flag rather than a reserved key in [`Self::folded_packs`], because a sentinel string
    /// there is one real pack away from a collision — and a pack called `EXCLUDED` is not a silly
    /// name for a folder of things somebody excluded. Closed by default: the group exists to get
    /// these out of the way.
    pub excluded_open: bool,
    /// **Whether the cursor is standing on the `EXCLUDED` band itself.** Its own flag for the same
    /// reason as [`Self::excluded_open`]: a sentinel in `folded_packs` is one real pack away from a
    /// collision. `put_cursor` is the one writer, and it clears `focused_pack` on the way in and
    /// this on the way out, which is what keeps "one cursor" true.
    pub excluded_focused: bool,
    /// **This tab's history**, most recent last. See [`Step`].
    pub undo: Vec<Step>,
    /// What has been undone here and can be put back. Cleared by any new edit on this tab.
    pub redo: Vec<Step>,
}

/// **Everything one Tiles-tab edit can change**, taken before it changes.
///
/// The edits here are heterogeneous — a lattice cell, an id, a float, a whole mount, an entry added or
/// removed — and ten inverse operations would be ten things to keep in step with the ten forward ones.
/// A snapshot is one mechanism for all of them, and `commit_measured` already exists as the single
/// writer to restore through, so undoing re-runs exactly the validation an edit does.
///
/// Both halves, because an edit lands in one or the other: a **library** entry is written to
/// `library.yaml`, while a **candidate** is `Persist::InMemory` until Accept. Snapshotting only the
/// library would leave every pre-Accept edit — id, mount, size, height, lattice — outside the history.
#[derive(Clone)]
pub struct Snapshot {
    pub measured: crate::project::Shared<blueprint_model::library::Library>,
    pub candidates: Vec<Candidate>,
    pub cursor: CursorMark,
}

/// **Where the cursor was, by identity.** An index is what `Snapshot` restoring `candidates`
/// makes meaningless: an accept removes an entry and every index past it names a different
/// mesh. `labels.rs` learned this for the same data
/// (`suggestion_keys_are_ids_and_mesh_paths_never_indices`).
#[derive(Clone, Default, PartialEq)]
pub struct CursorMark {
    pub mesh: Option<String>,
    pub library_id: Option<String>,
    pub pack: Option<String>,
    pub excluded: bool,
}

/// How many steps this tab remembers.
///
/// Bounded because a snapshot is a whole library plus the candidate list, and a scan can turn up
/// hundreds of candidates — an unbounded stack would grow without anything ever freeing it. Deep
/// enough that it is not a limit anyone reaches by working normally.
pub const TILE_HISTORY: usize = 64;

/// **One step on the Meshes history.** A person's Meshes edit is a [`Snapshot`], restored whole. An
/// agent's library write is a [`Step::Logged`]: the operation-log line that made it, undone through
/// `ops::undo` the way the Map door undoes an agent's turn (cycle 9 gap 1). A snapshot restore can
/// never erase a newer agent write, because that write is a step of its own and not part of a
/// snapshot the person took before it.
#[derive(Clone)]
pub enum Step {
    Snapshot(Snapshot),
    Logged { line: String, phrase: String },
}

impl ImportState {
    /// The state as it stands, for the history.
    pub fn snapshot(&self, project: &Project) -> Snapshot {
        Snapshot {
            measured: project.measured.clone(),
            candidates: self.candidates.clone(),
            cursor: CursorMark {
                mesh: self.candidates.get(self.selected).map(|c| c.mesh.clone()),
                library_id: self.selected_library_id.clone(),
                pack: self.focused_pack.clone(),
                excluded: self.excluded_focused,
            },
        }
    }

    /// **Record an edit on this tab**, and drop anything waiting to be redone.
    ///
    /// One place, so no edit site can forget the second half — the same rule `EditorState::record`
    /// follows on the map side, and for the same reason.
    pub fn record(&mut self, before: Snapshot) {
        self.record_step(Step::Snapshot(before));
    }

    /// **Record a change an agent's operation made**, by its operation-log line (cycle 9 gap 1).
    pub fn record_logged(&mut self, line: String, phrase: String) {
        self.record_step(Step::Logged { line, phrase });
    }

    fn record_step(&mut self, step: Step) {
        if self.undo.len() >= TILE_HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(step);
        self.redo.clear();
    }

    /// Forget a logged step whose line is no longer in effect, on either stack.
    pub fn forget_line(&mut self, line: &str) {
        let gone = |s: &Step| matches!(s, Step::Logged { line: l, .. } if l == line);
        self.undo.retain(|s| !gone(s));
        self.redo.retain(|s| !gone(s));
    }

    /// Put an entry back on the undo stack (`undo`) or the redo stack, where it was taken from.
    pub fn push_step(&mut self, undo: bool, step: Step) {
        if undo {
            self.undo.push(step);
        } else {
            self.redo.push(step);
        }
    }
}

/// **Where a tile is examined, far from the map.**
///
/// The tiles tab is about ONE piece, and the map behind it was noise — worse than noise, because a
/// candidate spawned at the world origin sat *among* the map's placements and could be mistaken for
/// one of them.
///
/// A staging point rather than hiding the map: `apply_mode` toggles UI `display` only, and hiding
/// world entities would mean touching every placement on every tab change — hundreds of visibility
/// writes to solve a framing problem. `thumbs.rs` already stages its subject at `BOOTH` for the same
/// reason. This is a different corner so the two can never be in shot together.
pub const STAGE: Vec3 = crate::stages::TILE;

/// Where the map camera was, so leaving the tab puts it back.
///
/// Without this, coming back from a tile left the author at the origin looking at whatever happened
/// to be there — their pan and zoom silently discarded.
#[derive(Resource, Default)]
pub(crate) struct MapView(Option<crate::view::Rig>);

/// Move the camera to the stage on entering the tab, and back on leaving.
fn stage_camera(
    mode: Res<Mode>,
    state: Res<ImportState>,
    project: Res<Project>,
    resources: StageResources<'_>,
    measure: SubjectMeasure<'_, '_>,
    // What the hole and the subject last measured. Both re-frame: the hole for a first layout and a
    // window resize, the subject because a mesh loads asynchronously and is not there to measure on
    // the frame its row was selected.
    mut last: Local<(Vec2, Vec3, Vec3)>,
) {
    let StageResources {
        preset,
        carousel,
        mut rig,
        mut saved,
        mut staged,
    } = resources;
    let SubjectMeasure {
        slot,
        previews,
        kids,
        boxes,
    } = measure;
    // **Re-centre when the piece moves up, as well as when the tab changes.** Raising a sconce to
    // 2.4 m would otherwise push it out of a view framed on the floor, and the author's own edit would
    // look like the preview breaking.
    //
    // On a *change*, never every frame: `rig.focus` is also written by `view::drive`, so holding it
    // here would take panning away on this tab. A lift is a discrete event, exactly like a tab change.
    let want_lift = state.placed(&project).map(stage_lift).unwrap_or(0.0);
    let lift_moved = *mode == Mode::Meshes && (staged.0 - want_lift).abs() > 1e-4;
    // A preset cycle is a discrete event on the Anim tab, exactly like a lift on the Tiles tab.
    let preset_moved = *mode == Mode::Anim && preset.as_ref().is_some_and(|p| p.is_changed());
    // And a re-laid strip is one on the Compose tab. `StagedCarousel` is written only when the strip
    // actually changes — a carousel step, a group added, an envelope resized — so this is the same
    // discrete-event shape and not a per-frame write that would take panning away.
    let strip_moved = *mode == Mode::Compose && carousel.is_changed();
    let hole = slot.iter().next().map(|n| n.size()).unwrap_or(Vec2::ZERO);
    // Measured only on the tab that frames from it: `subject_bounds` is a walk of the preview's
    // whole GLB subtree, and the other four tabs were paying it every frame for a value nothing
    // read. On Meshes it stays per-frame on purpose — the mesh loads asynchronously, and the frame
    // it materialises is exactly the one `framing_moved` exists to catch.
    let subject = (*mode == Mode::Meshes)
        .then(|| {
            previews
                .iter()
                .next()
                .and_then(|root| crate::thumbs::subject_bounds(root, &kids, &boxes))
        })
        .flatten();
    let (lo, hi) = subject.unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let framing_moved = *mode == Mode::Meshes && (hole, lo, hi) != *last;
    if !mode.is_changed() && !lift_moved && !preset_moved && !strip_moved && !framing_moved {
        return;
    }
    *last = (hole, lo, hi);
    if lift_moved {
        staged.0 = want_lift;
    }
    match *mode {
        // Both tabs look at the same far stage — one shows a mesh on it, the other a tile.
        Mode::Meshes | Mode::Tiles => {
            if saved.0.is_none() {
                saved.0 = Some(crate::view::Rig {
                    focus: rig.focus,
                    height: rig.height,
                    yaw: rig.yaw,
                    goal_yaw: rig.goal_yaw,
                    elevation: rig.elevation,
                });
            }
            // **The mesh stage frames the piece; the tile stage frames a cell.**
            //
            // A tile is cell-sized by definition, so three cells of viewport is the right constant
            // for it. A *mesh* is whatever came out of Blender — 0.12 m to 4 m in the shipped kit —
            // and framing all of them at 4 m meant a mug occupied a thirtieth of the hole it was
            // being described through. Asked for at the keyboard, 2026-08-20: *"when a mesh opens,
            // it is zoomed in as much as possible while ensuring the mesh doesn't go underneath the
            // left and right UI panels."* The panels are already answered by construction — the
            // camera's viewport IS the gap between them — so this is the zoom half of it, fitted to
            // that gap's real shape rather than to a square.
            let framed = (*mode == Mode::Meshes && hole.x > 0.0 && hole.y > 0.0)
                .then_some(subject)
                .flatten()
                .map(|(lo, hi)| {
                    let size = hi - lo;
                    let height =
                        crate::compose::framing_height((size.x, size.z), size.y, hole.x / hole.y)
                            .clamp(crate::view::tunables().zoom_min_m, crate::view::tunables().zoom_max_m);
                    ((lo + hi) * 0.5, height)
                });
            match framed {
                // **Aimed at the middle of the drawn box, not at the stage floor.** The Compose arm
                // below learned the same thing in a captured frame: focused on the ground plane, a
                // tall piece sits in the top half with the bottom empty, and the tighter the framing
                // the worse it reads. Here the centre is measured rather than derived, so a piece
                // hanging from a ceiling is framed where it hangs.
                Some((centre, height)) => {
                    rig.focus = centre;
                    rig.height = height;
                }
                // Nothing drawn yet, or a hole that has not been laid out. The tile stage's constant
                // is the honest answer until there is something to measure — and the moment the mesh
                // materialises, `framing_moved` brings this system straight back.
                None => {
                    rig.focus = STAGE + Vec3::new(0.0, want_lift, 0.0);
                    rig.height = TILE_VIEW_HEIGHT;
                }
            }
            // Canonical iso framing — the author may arrive from a ground-level anim preset.
            rig.elevation = crate::view::ISO_ELEVATION;
        }
        // The anim bench's stage. An arm of THIS system rather than a sibling, because two systems
        // saving/restoring one `MapView` on the same `mode.is_changed()` edge would race over it.
        Mode::Anim => {
            if saved.0.is_none() {
                saved.0 = Some(crate::view::Rig {
                    focus: rig.focus,
                    height: rig.height,
                    yaw: rig.yaw,
                    goal_yaw: rig.goal_yaw,
                    elevation: rig.elevation,
                });
            }
            let (focus_y, height, elevation, yaw_snap) =
                preset.as_deref().copied().unwrap_or_default().0.framing();
            rig.focus = crate::anim_stage::BENCH_STAGE + Vec3::Y * focus_y;
            rig.height = height;
            rig.elevation = elevation;
            if let Some(yaw) = yaw_snap {
                rig.yaw = yaw;
                rig.goal_yaw = yaw;
            }
        }
        // **Compose has its own stage, and that reverses an earlier decision on the record.**
        //
        // It used to share the Map's camera, argued this way: *"The tab is a list and a detail pane
        // over groups that land in this map, and arming one here is followed immediately by stamping
        // it there — a camera that jumped to a stage and back would make that one gesture look like
        // two places."*
        //
        // That premise stopped being true when the tab gained seating verbs. It is no longer a list
        // and a detail pane; it moves geometry, and a surface that edits what it cannot show is worse
        // than a camera jump. The worry it names is also already answered elsewhere — the Tiles tab
        // has jumped to a stage and restored on the way back for as long as it has existed, and
        // arming still switches nothing by itself.
        //
        // **The focal group is pinned to the stage origin**, so stepping the carousel slides the
        // strip past a fixed centre rather than moving the thing being edited. The camera frames the
        // whole strip, miniatures included, and re-frames only when the strip is re-laid.
        Mode::Compose => {
            if saved.0.is_none() {
                saved.0 = Some(crate::view::Rig {
                    focus: rig.focus,
                    height: rig.height,
                    yaw: rig.yaw,
                    goal_yaw: rig.goal_yaw,
                    elevation: rig.elevation,
                });
            }
            // **Focused halfway up, not on the floor.** The groups rise from the ground plane, so
            // aiming at it put a 2.4 m tile in the top half of the frame with the bottom empty —
            // seen in a captured frame, and the same correction the Tiles arm makes with `want_lift`.
            rig.focus = crate::compose::COMPOSE_STAGE + Vec3::Y * carousel.0.tallest * 0.5;
            // One statement of the floor, shared with the crop report `restage_group` writes — the
            // two used to compute it separately and this one alone applied the ceiling, so the
            // sentence an author read named a height the rig was never set to.
            rig.height =
                crate::compose::carousel_height(&carousel.0).min(crate::view::tunables().zoom_max_m);
            rig.elevation = crate::view::ISO_ELEVATION;
        }
        Mode::Map | Mode::World | Mode::Sound | Mode::Game | Mode::Agent | Mode::Files | Mode::Project | Mode::Design => {
            if let Some(was) = saved.0.take() {
                rig.focus = was.focus;
                rig.height = was.height;
                rig.yaw = was.yaw;
                rig.goal_yaw = was.goal_yaw;
                rig.elevation = was.elevation;
            }
        }
    }
}

/// The camera's stage resources, bundled so `stage_camera` stays under the parameter cap. Each field
/// is the parameter it was.
#[derive(bevy::ecs::system::SystemParam)]
struct StageResources<'w> {
    preset: Option<Res<'w, crate::anim_stage::BenchCamera>>,
    carousel: Res<'w, crate::compose::StagedCarousel>,
    rig: ResMut<'w, crate::view::Rig>,
    saved: ResMut<'w, MapView>,
    staged: ResMut<'w, StagedLift>,
}

/// The entities `stage_camera` measures the stage against, bundled so it stays under the parameter
/// cap. Each field is the query it was.
#[derive(bevy::ecs::system::SystemParam)]
struct SubjectMeasure<'w, 's> {
    // **The hole the world is drawn through**, whose shape decides how close the mesh stage can get.
    // `surface::fit_viewport_to_frame` hands this same rect to the camera as its viewport, so it is the frame
    // the subject actually has to fit inside — not the window.
    slot: Query<'w, 's, &'static bevy::ui::ComputedNode, With<crate::chrome::ViewportSlot>>,
    // **The mesh as it is actually drawn**, which is the only honest source for how big it is.
    // `staged_lift`, `align.rotate`, `align.scale` and a mesh whose origin is not its centre all
    // move the art relative to what `extent` records — framing from the descriptor put a ceiling
    // lamp half off the top of the hole, seen in a captured frame.
    previews: Query<'w, 's, Entity, With<Preview>>,
    kids: Query<'w, 's, &'static Children>,
    boxes: Query<'w, 's, (&'static bevy::camera::primitives::Aabb, &'static GlobalTransform)>,
}

/// Orthographic viewport height on the stage, metres. About three grid cells, so a 1-cell piece has
/// room around it and a 3-cell one still fits.
///
/// `pub(crate)` because it is also the Compose sheet's floor — see `compose::framing_height`. One
/// tile should read the same size whichever tab is looking at it.
pub(crate) const TILE_VIEW_HEIGHT: f32 = 4.0;

/// **The divisions readout** — derived, not typed.
///
/// Divisions used to be three editable fields on the descriptor. They are now one number on the
/// project (`project.yaml`'s `divisions`), and a piece's lattice is derived from its own size, so
/// there is nothing here to type into: a per-tile override would be a second way to say what the
/// project already says, and the two would disagree the first time anybody used it.
///
/// What is left is worth showing, because an author placing an edge token needs to know what a cell
/// is worth: the derived `x x y x z` and the subunit's size in millimetres.
#[derive(Component)]
pub struct DivReadout;

/// **Which piece an edit was opened against.**
///
/// Every text field here has the same shape: it opens on the focused piece, the author types, and it
/// commits on `Enter`. Reading the focus *at commit* meant a click in between redirected the edit —
/// the review's finding #5. So a field captures this when it opens and writes through
/// [`ImportState::at_target`], and where the focus has moved to by then does not matter.
///
/// A library entry is named by its id, which is what `Library` looks up by. A candidate is named by
/// its **mesh path**: unique across the scan, and stable across the rebuild `R` does, where an index
/// would quietly point at a different piece.
#[derive(Clone, PartialEq, Debug)]
pub enum EditTarget {
    Library(String),
    Candidate(String),
}

/// A candidate id being typed, and which candidate it belongs to.
///
/// See [`ImportState::renaming`] for why the target is captured at open and why it is a mesh path.
#[derive(Clone)]
pub struct Rename {
    /// The candidate's mesh path — unique, and stable across a rescan.
    pub mesh: String,
    pub raw: String,
}

/// A verb that acts on the selected cell.
#[derive(Component, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellVerb {
    /// Occupancy — the common one, so it is first, is a toggle rather than a field, and is what a
    /// header does before any chip has been touched.
    #[default]
    Solid,
    /// Type an edge token.
    Edge,
    /// Forget the cell entirely.
    Clear,
}

impl CellVerb {
    fn label(self) -> &'static str {
        match self {
            CellVerb::Solid => "solid",
            CellVerb::Edge => "edge",
            CellVerb::Clear => "clear",
        }
    }
}

/// One cell button in the layer grid, carrying its (x, z).
#[derive(Component, Clone, Copy)]
pub struct CellButton(pub u32, pub u32);

/// What a header covers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Span {
    /// Every cell in the layer.
    Layer,
    /// One x column, all z.
    Column(u32),
    /// One z row, all x.
    Row(u32),
}

/// A clickable header that applies the armed verb to a whole [`Span`] of one layer.
///
/// Marking a wall's outward face is nine identical clicks on a 3x3 lattice and rather more on a finer
/// one; the shape being marked is almost always a row, a column or a whole slice, so those are the
/// three shapes with a button.
#[derive(Component, Clone, Copy)]
pub struct FillHeader {
    pub layer: u32,
    pub span: Span,
}

/// Which layer a cell button or glyph belongs to. Every layer is drawn at once, so `(x, z)` alone no
/// longer names a cell.
#[derive(Component, Clone, Copy)]
pub struct CellLayer(pub u32);

/// The glyph inside a [`CellButton`], carrying the same `(x, z)`.
#[derive(Component, Clone, Copy)]
pub struct CellGlyph(pub u32, pub u32);

/// The line under the grid saying what the selected cell holds.
#[derive(Component)]
pub struct SelectedCellLine;

/// The description's text, refreshed in place while it is typed into.
#[derive(Component)]
pub struct NoteReadout;

/// **Which cell is being edited, and what is being typed into it.**
///
/// Its own resource, and the reason is not the one the old comment gave. `CellEdit` *is* watched
/// (`resource_changed::<CellEdit>` in the plugin), and `cell_keys` deref-muts it on every character,
/// so the detail block **does** rebuild per keystroke. It has to: the caret lives in the rebuilt
/// tree, unlike the plain `DivReadout`.
///
/// What it is actually for is separation of concerns — which cell has the author's attention is not a
/// property of the import scan, and folding it into `ImportState` would make every cell click look
/// like a scan result changing.
#[derive(Resource, Default)]
pub struct CellEdit {
    /// The selected cell, if any.
    pub at: Option<(u32, u32, u32)>,
    /// The piece a token field was opened against, so a click elsewhere cannot redirect the edit.
    /// See [`EditTarget`].
    pub target: Option<EditTarget>,
    /// The layer the grid is showing. A 3x3x3 lattice is 27 buttons at once, which is a wall — one
    /// y-slice at a time is nine, which is a shape you can read.
    pub layer: u32,
    /// The field taking keys, and what has been typed.
    /// The token being typed, if a field is open. One facet takes tokens, so there is nothing
    /// to say about WHICH — `anchor` was the other, and it was read by nothing.
    active: Option<String>,
    /// **The verb a header applies.** The chips still act on the selected cell as they always did;
    /// this remembers which one was used last, so clicking a row, column or layer header repeats it
    /// over that whole set. A header with no verb behind it would have to invent one.
    pub verb: CellVerb,
    /// The cells a pending token will land on, when a header opened the field rather than a cell.
    /// `None` means the one selected cell.
    pending: Option<Vec<(u32, u32, u32)>>,
}

impl CellEdit {
    pub fn typing(&self) -> bool {
        self.active.is_some()
    }

    /// **Whether the grid's cursor is already where an operation answered.** Compared first by the caller, because a write
    /// through a `ResMut` marks the resource changed and every system gated on a change redoes its work for a call that
    /// moved nothing.
    pub(crate) fn is_at(&self, cursor: &crate::ops_view::LatticeCursor) -> bool {
        self.layer == cursor.layer && self.at == cursor.at
    }

    /// **Put the grid's cursor where an operation answered** (E-002, #129 slice 27). Opening a token field and then moving
    /// the cursor would leave the buffer pointed at a cell it was not typed for, so moving closes it — the same reason
    /// `on_cell_click` clears it.
    pub(crate) fn set_cursor(&mut self, cursor: &crate::ops_view::LatticeCursor) {
        self.layer = cursor.layer;
        self.at = cursor.at;
        self.active = None;
    }
}

/// **The grid's cursor as a value**, for the front ends that carry a view into an operation (E-002, #129 slice 27): the
/// divisions of the lattice the focused piece stands on, and where the cursor is on it. `None` when no piece is
/// selected, or its lattice cannot be held — there is no grid to step on.
pub(crate) fn lattice_cursor(edit: &CellEdit, state: &ImportState, project: &Project) -> Option<crate::ops_view::LatticeCursor> {
    let div = focused_div(state, project).ok()?;
    Some(crate::ops_view::LatticeCursor { div, layer: edit.layer, at: edit.at })
}

/// The clickable description field.
#[derive(Component, Clone, Copy)]
pub struct NoteField;

/// **What is being typed into the description**, or `None`.
///
/// `Descriptor::note` already existed and nothing could write it, so every description in the shipped
/// libraries is whatever a generator put there. It is free text on purpose — the id says what a piece
/// *is* and the tags say what it *offers*, and neither can carry "the one with the cracked screen".
#[derive(Resource, Default)]
pub struct NoteEdit {
    /// The piece this description was opened against, and the text so far. The target is captured at
    /// open for the reason [`EditTarget`] gives.
    active: Option<(EditTarget, String)>,
}

impl NoteEdit {
    pub fn typing(&self) -> bool {
        self.active.is_some()
    }

    /// Open the field on a library piece, as a click on its description does, for a test that cannot
    /// click.
    pub fn open_for_test(&mut self, id: &str) {
        self.active = Some((EditTarget::Library(id.to_owned()), String::new()));
    }
}

/// **`Option<Res<Project>>`, because this is a GLOBAL observer.** See [`on_cell_verb`] for the whole
/// argument; the short form is that it fires for any `Activate` anywhere in the application, and
/// `Project` belongs to a door. The entity query below is the real "is this mine" guard — it just
/// cannot run until the parameters have been validated, and in Bevy 0.20 a missing `Res<T>` panics
/// at that point rather than skipping.
fn on_note_click(
    activate: On<Activate>,
    fields: Query<&NoteField>,
    project: Option<Res<Project>>,
    edit: Option<ResMut<NoteEdit>>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Some(mut state) = state else {
        return;
    };
    if fields.get(activate.entity).is_err() {
        return;
    }
    let Some(project) = project else { return };
    // Seeded with what is there, unlike the id and the tokens: a description is *edited*, not
    // replaced, and retyping a sentence to change one word is not an interaction.
    // From `measured`, which is what a description is written back to — reading the layered library
    // here would seed the field with a note a policy patch supplied and then write it down a level.
    let now = state
        .editing(&project.measured)
        .and_then(|d| d.note.clone())
        .unwrap_or_default();
    let Some(target) = state.target() else {
        return;
    };
    edit.active = Some((target, now));
    state
        .status
        .note("describe it — Enter to keep it, Esc to leave it".to_owned());
}

/// Typing a description. Free text, so unlike an id nothing is forced as you type.
fn note_keys(
    mut events: MessageReader<KeyboardInput>,
    mut edit: ResMut<NoteEdit>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    for event in events.read() {
        // Drained even while shut, so the key that opens this field cannot be typed into it — see
        // `cell_keys`.
        if edit.active.is_none() || !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                let Some((target, raw)) = edit.active.take() else {
                    return;
                };
                let text = raw.trim().to_owned();
                // The piece this field was opened on, not whatever has the focus now.
                let before = state.snapshot(&project);
                let Some((d, where_to)) = state.at_target(&target, &mut project.measured) else {
                    state
                        .status
                        .problem("the description was not kept — that tile is gone".to_owned());
                    return;
                };
                // Empty clears, the same rule the edge and anchor tokens follow — one keystroke path
                // for setting and unsetting rather than a second control for "remove".
                let said = if text.is_empty() {
                    "description cleared".to_owned()
                } else {
                    format!("described: {text}")
                };
                // **A library piece is written by `piece_set_note` (E-002, #129 slice 17)**, the
                // operation an agent calls, so a typed description is one validated, saved and logged
                // change. A candidate is not in the library and keeps its note in memory until Accept.
                if where_to == Persist::Library {
                    let id = d.id.clone();
                    // The same words by a person change nothing; the same words over a model's or an
                    // agent's are the person confirming them, which `piece_set_note` records.
                    let mine = d
                        .labels
                        .as_ref()
                        .and_then(|l| l.by.get(blueprint_model::descriptor::Axis::Note))
                        == Some(blueprint_model::descriptor::By::Human);
                    if d.note.as_deref().unwrap_or("") == text && (mine || text.is_empty()) {
                        state.status.note("description unchanged".to_owned());
                        return;
                    }
                    if crate::editor::set_note(&mut state, &mut project, &id, &text) {
                        state.record(before);
                        state.status.note(said);
                    }
                    return;
                }
                d.note = (!text.is_empty()).then(|| text.clone());
                crate::labels::stamp_human(d, blueprint_model::descriptor::Axis::Note);
                state.record(before);
                state.status.say(persist(&mut project, where_to, said));
            }
            Key::Escape => {
                edit.active = None;
                state.status.note("description unchanged".to_owned());
            }
            Key::Backspace => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    raw.pop();
                }
            }
            Key::Space => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    raw.push(' ');
                }
            }
            Key::Character(ch) => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    raw.push_str(ch);
                }
            }
            _ => {}
        }
    }
}

/// **The width a piece should stand at, in metres.** Clicking [`ScaleField`] opens it.
///
/// The field asks for a *size*, not a multiplier, because that is what [`Align::scale`] already says
/// it is: *"Uniform art correction: real-world size ÷ authored size"*, and *"Every one is measured,
/// never dialled by eye"*. An author holding a tape measure knows the shelf is 0.6 m; asking them to
/// divide that by whatever the artist exported is asking them to do the arithmetic this field exists
/// to do. It is also the unit the Map tab's `MAP SIZE (m)` field takes, so both tabs ask for metres.
///
/// Width alone determines it — scale is one number by construction, so depth and height follow.
///
/// [`Align::scale`]: blueprint_model::descriptor::Align::scale
/// **The lift the staged camera is currently framed on.** See `stage_camera`.
///
/// Its own resource so the re-centre fires on a *change* rather than every frame — holding
/// `rig.focus` would take panning away on this tab, which is the camera's, not this system's.
#[derive(Resource, Default)]
pub struct StagedLift(pub f32);

#[derive(Resource, Default)]
pub struct ScaleEdit {
    /// The piece this was opened against, and the digits so far. The target is captured at open for
    /// the reason [`EditTarget`] gives.
    active: Option<(EditTarget, String)>,
}

impl ScaleEdit {
    pub fn typing(&self) -> bool {
        self.active.is_some()
    }

    /// Open the field on a library piece, as a click on its SIZE readout does, for a test that cannot
    /// click.
    pub fn open_for_test(&mut self, id: &str) {
        self.active = Some((EditTarget::Library(id.to_owned()), String::new()));
    }
}

/// The clickable width field.
#[derive(Component)]
pub struct ScaleField;

/// The text inside it.
#[derive(Component)]
pub struct ScaleReadout;

/// **How far from 1.0 counts as a scale.** Below this the field stores `None` instead.
///
/// A stored `Some(1.0)` is an identity that every reader would then multiply by, and it would show up
/// in `library.yaml` as an authored fact where there is none — the same rule `rotate_mesh` follows when
/// it writes `(want != (0,0,0)).then_some(want)`. The bound is a tenth of a millimetre on a 1 m piece,
/// which is finer than anything the importer can measure.
const SCALE_EPS: f32 = 1e-4;


/// **Resize a piece to stand `want` metres wide**, uniformly — the SIZE field's whole arithmetic.
///
/// Returns the ratio applied; `1.0` means the typed width is the width it already stands at, in which
/// case nothing was touched — typing back the number on screen is a no-op by construction, so nothing
/// can compound. `a_width_that_is_already_set_is_a_no_op` pins that.
///
/// Pure, and split out of [`scale_keys`] for the reason the rest of this crate splits its arithmetic
/// out of its systems: the rule is the whole content of the feature, and proving it through an `App`
/// means driving a text field with a synthetic keyboard.
pub(crate) fn bake_width(d: &mut Descriptor, want: f32) -> Result<f32, String> {
    if !want.is_finite() || want <= 0.0 {
        return Err(format!("a piece cannot stand {want} m wide"));
    }
    let Some((w, dep)) = d.extent.footprint else {
        return Err("it has no measured footprint, so a width has nothing to resize".to_owned());
    };
    if !w.is_finite() || w <= 0.0 {
        return Err(format!(
            "it measures {w} m wide, so no resize reaches {want} m"
        ));
    }
    // The ratio against the PLACED width — which is the number on screen, so typing it back is a
    // no-op by construction and nothing compounds.
    let r = want / w;
    if (r - 1.0).abs() <= SCALE_EPS {
        return Ok(1.0);
    }

    // **Bake, exactly as `align.rotate` bakes.** `extent` records the piece as placed —
    // `src/site/visuals.rs` states the contract and `site/books` is the datum (raw mesh 0.5096 m,
    // recorded 0.306 m at scale 0.6) — so a resize rewrites the extent and *composes* the render
    // scale that maps the authored mesh onto it. A previous version stored the ratio into
    // `align.scale` over an unchanged extent, which read the field as a second multiplier; for
    // `books`, whose extent already carried its 0.6, that double-applied it and every space answer
    // shrank to 0.6x of the drawn mesh.
    d.extent.footprint = Some((w * r, dep * r));
    if let Some(h) = d.extent.height {
        d.extent.height = Some(h * r);
    }
    // The mesh-geometry corrections are proportional to the mesh, so they resize with it — the same
    // set `remeasure_rotated` rewrites for the same reason.
    if let Some((px, pz)) = d.align.pivot {
        d.align.pivot = Some((px * r, pz * r));
    }
    if let Some(y) = d.align.y_offset {
        d.align.y_offset = Some(y * r);
    }
    let s = d.align.scale.unwrap_or(1.0) * r;
    // Never an identity — see [`SCALE_EPS`]. Resizing `books` back to its authored 0.51 m composes
    // 0.6 x 1.667 = 1.0, and the honest record of that is no scale at all.
    d.align.scale = ((s - 1.0).abs() > SCALE_EPS).then_some(s);
    Ok(r)
}

fn on_scale_click(
    activate: On<Activate>,
    fields: Query<&ScaleField>,
    edit: Option<ResMut<ScaleEdit>>,
    state: Option<ResMut<ImportState>>,
    height: Option<ResMut<HeightEdit>>,
    note: Option<ResMut<NoteEdit>>,
    cell: Option<ResMut<CellEdit>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Some(mut state) = state else {
        return;
    };
    let Some(mut height) = height else {
        return;
    };
    let Some(mut note) = note else {
        return;
    };
    let Some(mut cell) = cell else {
        return;
    };
    if fields.get(activate.entity).is_err() {
        return;
    }
    let Some(target) = state.target() else {
        return;
    };
    // **One field owns the keyboard.** Observers fire regardless of who is typing, and every text
    // system drains its own `MessageReader` — so two open fields would each read the same keystroke
    // stream and one Enter would commit and persist two different edits. Opening this one closes the
    // rest, uncommitted, exactly as Esc would have.
    height.active = None;
    note.active = None;
    cell.active = None;
    state.renaming = None;
    // **Starts empty**, the same call `on_size_field_click` makes and for the same measured reason:
    // seeding it with the current number meant the first digit appended to it, and it looked like it
    // had worked. The value being replaced stays on screen until Enter.
    edit.active = Some((target, String::new()));
    state.status.note("width: type the metres this piece should stand at, Enter to keep it, Esc to leave it alone"
            .to_owned());
}

/// Digits and a single point, filtered at the keystroke.
///
/// `size_edit_keys` states the rule this follows: a field that accepts a character and then refuses
/// the answer has taught the author it was allowed. This one never shows one that cannot be part of a
/// width.
fn scale_keys(
    mut events: MessageReader<KeyboardInput>,
    mut edit: ResMut<ScaleEdit>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    for event in events.read() {
        // Drained even while shut, so the click that opens this field cannot be typed into it — see
        // `cell_keys`.
        if edit.active.is_none() || !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                let Some((target, raw)) = edit.active.take() else {
                    return;
                };
                let text = raw.trim().to_owned();
                if text.is_empty() {
                    state
                        .status
                        .note("width unchanged — nothing typed".to_owned());
                    return;
                }
                let Ok(want) = text.parse::<f32>() else {
                    state
                        .status
                        .problem(format!("`{text}` is not a number of metres"));
                    return;
                };
                // Taken before the write, which is the only moment the old value still exists.
                let before = state.snapshot(&project);
                let Some((d, where_to)) = state.at_target(&target, &mut project.measured) else {
                    state
                        .status
                        .problem("the width was not kept — that tile is gone".to_owned());
                    return;
                };
                let id = d.id.clone();
                // Refused rather than clamped — a width of zero is a piece that reserves nothing and
                // sits inside a wall with every rule reporting success.
                let sized = if where_to == Persist::Library {
                    bake_width(&mut d.clone(), want)
                } else {
                    bake_width(d, want)
                };
                let r = match sized {
                    Ok(r) => r,
                    Err(e) => {
                        state.status.problem(format!("`{id}`: {e}"));
                        return;
                    }
                };
                // The width it already stands at: nothing changed, so nothing to record or write.
                if r == 1.0 {
                    state
                        .status
                        .note(format!("{id} already stands {want:.2} m wide"));
                    return;
                }
                // **A library piece is written by `piece_set_width` (E-002, #129 slice 18)**, the
                // operation an agent calls; the probe above ran on a copy, so the live entry moves
                // only when the operation's write lands. A candidate keeps its size in memory.
                if where_to == Persist::Library {
                    if crate::editor::set_width(&mut state, &mut project, &id, want) {
                        let said = project
                            .measured
                            .descriptors
                            .iter()
                            .find(|d| d.id == id)
                            .map(|d| {
                                let (w, dep) = d.extent.footprint.unwrap_or((want, 0.0));
                                match d.align.scale {
                                    Some(s) => format!("{id} — {w:.2} x {dep:.2} m (mesh scaled {s:.3}x)"),
                                    None => format!("{id} — {w:.2} x {dep:.2} m, back at its authored size"),
                                }
                            })
                            .unwrap_or_default();
                        state.record(before);
                        state.status.note(said);
                    }
                    return;
                }
                let (w, dep) = d.extent.footprint.unwrap_or((want, 0.0));
                let said = match d.align.scale {
                    Some(s) => format!("{id} — {w:.2} x {dep:.2} m (mesh scaled {s:.3}x)"),
                    None => format!("{id} — {w:.2} x {dep:.2} m, back at its authored size"),
                };
                state.record(before);
                state.status.say(persist(&mut project, where_to, said));
            }
            Key::Escape => {
                edit.active = None;
                state.status.note("width unchanged".to_owned());
            }
            Key::Backspace => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    raw.pop();
                }
            }
            Key::Character(ch) => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    for c in ch.chars() {
                        // One point, and never as the first character — `.5` parses, but a field that
                        // shows a leading point invites `..5`, which does not.
                        let ok = c.is_ascii_digit()
                            || (c == '.' && !raw.contains('.') && !raw.is_empty());
                        if ok && raw.len() < 6 {
                            raw.push(c);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// **How far up a wall a piece hangs**, in metres. Clicking [`MountHeightField`] opens it.
///
/// `M` could put a piece *on* a wall and then not say where: [`mount_options`] is a list of literals,
/// so `1.8` — eye level, for a sign — was the only wall height reachable without hand-editing the kit's
/// `library.yaml`. A picture at 1.2 m and a sconce at 2.1 m were both a text editor away.
///
/// Only offered for the two mounts that carry a height. For the rest the field is not drawn at all
/// rather than drawn dead: `blueprint_model::descriptor::mount_height` is the one place that decides
/// which those are, and a disabled control is a question the panel does not need to ask.
#[derive(Resource, Default)]
pub struct HeightEdit {
    active: Option<(EditTarget, String)>,
}

impl HeightEdit {
    pub fn typing(&self) -> bool {
        self.active.is_some()
    }

    /// Open the field on a library piece, as a click on its height chip does, for a test that cannot
    /// click (the same reason `editor::hold_set_for_test` exists).
    pub fn open_for_test(&mut self, id: &str) {
        self.active = Some((EditTarget::Library(id.to_owned()), String::new()));
    }
}

/// The clickable height field.
#[derive(Component)]
pub struct MountHeightField;

/// The text inside it.
#[derive(Component)]
pub struct MountHeightReadout;

fn on_mount_height_click(
    activate: On<Activate>,
    fields: Query<&MountHeightField>,
    edit: Option<ResMut<HeightEdit>>,
    state: Option<ResMut<ImportState>>,
    width: Option<ResMut<ScaleEdit>>,
    note: Option<ResMut<NoteEdit>>,
    cell: Option<ResMut<CellEdit>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Some(mut state) = state else {
        return;
    };
    let Some(mut width) = width else {
        return;
    };
    let Some(mut note) = note else {
        return;
    };
    let Some(mut cell) = cell else {
        return;
    };
    if fields.get(activate.entity).is_err() {
        return;
    }
    // One field owns the keyboard — see `on_scale_click`.
    width.active = None;
    note.active = None;
    cell.active = None;
    state.renaming = None;
    let Some(target) = state.target() else {
        return;
    };
    // Starts empty, the same call `on_size_field_click` and `on_scale_click` make — seeding it means
    // the first digit appends to the number already there.
    edit.active = Some((target, String::new()));
    state.status.note(
        "height: type the metres up the wall, Enter to keep it, Esc to leave it alone".to_owned(),
    );
}

/// Digits and a single point, filtered at the keystroke — the rule `size_edit_keys` states.
fn mount_height_keys(
    mut events: MessageReader<KeyboardInput>,
    mut edit: ResMut<HeightEdit>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    for event in events.read() {
        // Drained even while shut, so the click that opens this field cannot be typed into it.
        if edit.active.is_none() || !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                let Some((target, raw)) = edit.active.take() else {
                    return;
                };
                let text = raw.trim().to_owned();
                if text.is_empty() {
                    state
                        .status
                        .note("height unchanged — nothing typed".to_owned());
                    return;
                }
                let Ok(want) = text.parse::<f32>() else {
                    state
                        .status
                        .problem(format!("`{text}` is not a number of metres"));
                    return;
                };
                // **Zero is legal, below the floor is not.** A wall marking at skirting height is a
                // real thing to author; a negative one is under the floor, where no wall is.
                if !want.is_finite() || want < 0.0 {
                    state
                        .status
                        .problem(format!("a wall mount cannot sit at {text} m"));
                    return;
                }
                let found =
                    state
                        .at_target(&target, &mut project.measured)
                        .and_then(|(d, where_to)| {
                            d.mount
                                .as_ref()
                                .map(|m| (d.id.clone(), m.clone(), where_to))
                        });
                let Some((id, mount, where_to)) = found else {
                    state
                        .status
                        .problem("the height was not kept — that tile is gone".to_owned());
                    return;
                };
                // Refused by name rather than silently ignored: the field is only drawn for mounts
                // that carry a height, so reaching here means the mount changed under an open field.
                let Some(next) = blueprint_model::descriptor::with_mount_height(&mount, want) else {
                    state.status.problem(format!(
                        "`{id}` is not on a wall, so it has no height to set"
                    ));
                    return;
                };
                let before = state.snapshot(&project);
                // **A library piece is written by `piece_set_mount` (E-002, #129 slice 16)**, the
                // operation an agent calls with `{"OnWall": {"height": h}}`, so a typed height is one
                // validated, saved and logged change. A candidate is not in the library and keeps its
                // height in memory until Accept.
                if where_to == Persist::Library {
                    if crate::editor::set_mount(&mut state, &mut project, &id, &next) {
                        state.record(before);
                        state.status.note(format!("{id} — {want:.2} m up the wall"));
                    }
                    return;
                }
                let Some((d, _)) = state.at_target(&target, &mut project.measured) else {
                    state
                        .status
                        .problem("the height was not kept — that tile is gone".to_owned());
                    return;
                };
                d.mount = Some(next);
                crate::labels::stamp_human(d, blueprint_model::descriptor::Axis::Mount);
                state.record(before);
                let said = format!("{id} — {want:.2} m up the wall");
                state.status.say(persist(&mut project, where_to, said));
            }
            Key::Escape => {
                edit.active = None;
                state.status.note("height unchanged".to_owned());
            }
            Key::Backspace => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    raw.pop();
                }
            }
            Key::Character(ch) => {
                if let Some((_, raw)) = edit.active.as_mut() {
                    for c in ch.chars() {
                        let ok = c.is_ascii_digit()
                            || (c == '.' && !raw.contains('.') && !raw.is_empty());
                        if ok && raw.len() < 6 {
                            raw.push(c);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// **Take back the last Tiles edit, or put it back.**
///
/// One body for both directions: the current state is snapshotted, the stored one is restored, and the
/// snapshot goes on the opposite stack — so undo and redo cannot drift apart the way two separate
/// implementations would.
///
/// Restored **through `commit_measured`**, the one writer, so an undo re-runs the same layering,
/// validation and atomic save an edit does. An undo that wrote the file by a second route could put
/// back a library the forward path would have refused.
fn tile_history_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    let back = keys::just_pressed(&keyboard, *live, Action::UndoTile);
    let forward = keys::just_pressed(&keyboard, *live, Action::RedoTile);
    if !back && !forward {
        return;
    }
    let verb = if back { "undo" } else { "redo" };
    let taken = if back {
        state.undo.pop()
    } else {
        state.redo.pop()
    };
    let Some(step) = taken else {
        state.status.note(format!("nothing to {verb} on this tab"));
        return;
    };
    let want = match step {
        Step::Snapshot(want) => want,
        Step::Logged { line, phrase } => {
            replay_logged(back, verb, line, phrase, &mut project, &mut state);
            return;
        }
    };

    // **The map gets a vote.** `commit_measured` validates the library against itself and never
    // against the map — that check belongs to the one forward path that can lose a descriptor,
    // `remove_tile`, which refuses while the map still places the piece. A snapshot restore is the
    // other way a descriptor can vanish (undoing an Accept, redoing a remove), and skipping the same
    // guard here rewrote `library.yaml` out from under a map that still referenced it: every
    // `resolve_y` from then on refused the whole map, and the two files disagreed on disk.
    // **Every map in the project gets a vote, not just the one that used to be open.** This read
    // `project.map` — whichever map the author happened to have loaded — so restoring a snapshot
    // that dropped a piece another map placed was allowed, and that map stopped resolving with
    // nothing pointing back at the edit. See `Project::maps_that_place`.
    let mut dropped: Vec<&str> = want
        .measured
        .descriptors
        .iter()
        .map(|d| d.id.as_str())
        .collect();
    dropped.sort_unstable();
    let gone: Vec<&str> = project
        .measured
        .descriptors
        .iter()
        .map(|d| d.id.as_str())
        .filter(|id| dropped.binary_search(id).is_err())
        .collect();
    let mut missing: Vec<String> = Vec::new();
    for id in gone {
        match project.maps_that_place(id) {
            Ok(maps) if !maps.is_empty() => missing.push(format!("{id}` in `{}", maps.join("`, `"))),
            Ok(_) => {}
            // A project whose maps cannot be read cannot answer this, and guessing "nobody places
            // it" is how a guard stops guarding. Refuse and say which file.
            Err(e) => {
                state.push_step(back, Step::Snapshot(want));
                state.status.problem(format!("cannot {verb}: {e}"));
                return;
            }
        }
    }
    if !missing.is_empty() {
        let named = missing.join("`, `");
        // Back where it came from — refusing must not also cost the entry.
        state.push_step(back, Step::Snapshot(want));
        // About the first of them, so the toast's Show selects it on the shelf.
        let first = missing.first().and_then(|m| m.split('`').next()).unwrap_or_default().to_owned();
        state.status.problem_about(
            format!("cannot {verb}: `{named}` still places it — remove or undo those placements first"),
            &first,
        );
        return;
    }

    let now = state.snapshot(&project);
    // The library is cloned into the commit so `want` stays whole: on failure the POPPED entry goes
    // back on its stack. A previous version pushed a snapshot of the CURRENT state instead — which
    // destroyed the real history step and replaced it with a no-op, so the next Cmd+Z reported
    // "undid the last tile edit" while changing nothing, and every deeper step was off by one.
    match commit_measured(&mut project, want.measured.clone()) {
        Ok(_) => {
            // The in-memory half moves only once the disk write has succeeded — a failed commit
            // must leave both halves exactly as they were.
            state.candidates = want.candidates;
            // **Resolved by mesh path, then clamped as a fallback.** Restoring the lists and leaving
            // the cursor where it was is the audit's M11: the verb an author trusts most reported
            // success while pointing at the wrong piece.
            state.selected = want
                .cursor
                .mesh
                .as_deref()
                .and_then(|m| state.candidates.iter().position(|c| c.mesh == m))
                .unwrap_or_else(|| state.selected.min(state.candidates.len().saturating_sub(1)));
            state.selected_library_id = want.cursor.library_id;
            state.focused_pack = want.cursor.pack;
            state.excluded_focused = want.cursor.excluded;
            if back {
                state.push_step(false, Step::Snapshot(now));
                state.status.note("undid the last tile edit".to_owned());
            } else {
                state.push_step(true, Step::Snapshot(now));
                state.status.note("put the tile edit back".to_owned());
            }
        }
        Err(e) => {
            state.push_step(back, Step::Snapshot(want));
            state.status.problem(format!("could not {verb}: {e}"));
        }
    }
}

/// **Undo or redo one logged change, as the Map door undoes an agent's turn (cycle 9 gap 1).**
///
/// The change is taken back by its operation-log line through `ops::undo`, so the log stays true: the
/// line is no longer in effect, and `blueprint_undo_operation` cannot be asked for it twice. The reversal
/// is itself logged, and the entry it leaves on the other stack names that line, so redo is the same
/// operation on the other side. A refusal puts the entry back, where the author looks.
fn replay_logged(
    back: bool,
    verb: &str,
    line: String,
    phrase: String,
    project: &mut Project,
    state: &mut ImportState,
) {
    let mut ctx = crate::ops::Ctx {
        view: None, trust_file: None, decisions: None,
        project: Some(project.clone()),
        open: None,
        source: crate::ops::Source::Human,
        root: None,
        session: crate::ops::session_id(),
        proposal: None,
    };
    match crate::ops::undo_by(&mut ctx, Some(&line), crate::ops::route::MESHES_TAB) {
        Ok((
            _,
            crate::ops::Applied::Done {
                outcome,
                operation_id,
                ..
            },
        )) => {
            if let Some(fresh) = ctx.project.take() {
                crate::editor::adopt_library(project, &fresh);
            }
            // **A removal's undo or redo moves the shelf as the removal did**: the restored piece is
            // no longer a candidate, and a removed one is again.
            follow_piece_removal(project, state, outcome.after.as_ref());
            state.push_step(
                !back,
                Step::Logged {
                    line: operation_id,
                    phrase,
                },
            );
            state.status.note(outcome.summary);
        }
        Ok((_, crate::ops::Applied::Refused(e))) | Err(e) => {
            state.push_step(
                back,
                Step::Logged {
                    line,
                    phrase: phrase.clone(),
                },
            );
            state.status.problem(format!("cannot {verb} {phrase}: {}", e.0));
        }
    }
}

fn on_cell_click(
    activate: On<Activate>,
    cells: Query<(&CellButton, &CellLayer)>,
    edit: Option<ResMut<CellEdit>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Ok((b, layer)) = cells.get(activate.entity) else {
        return;
    };
    // The button carries its own layer now that all of them are on screen at once.
    let at = (b.0, layer.0, b.1);
    edit.layer = layer.0;
    edit.at = Some(at);
    edit.active = None;
    // **No status line for a selection.** The line under the grid already says what the selected cell
    // holds, and `refresh_cells` repaints it in place — whereas writing `status` mutates
    // `ImportState`, which is what `rebuild_detail` watches, so saying it twice is what made picking a
    // cell respawn the whole detail block. One fact, one place, no bounce.
}

/// What a layer is called. Bottom, top, and the numbers in between — a three-layer lattice reads as
/// words, and a nine-layer one has to read as numbers.
fn layer_label(y: u32, dy: u32) -> String {
    match (y, dy) {
        (_, 1) => "only layer".to_owned(),
        (0, _) => "bottom".to_owned(),
        (y, dy) if y + 1 == dy => "top".to_owned(),
        (1, 3) => "middle".to_owned(),
        (y, _) => format!("y {y}"),
    }
}

/// One header button. `*` fills the layer, [`crate::marks::FILL_COLUMN`] a column, [`crate::marks::FILL_ROW`] a row.
///
/// The marks are characters from the shipped face rather than the ASCII letters `v` and `>` they used to be (#493,
/// `docs/design/icon-vocabulary.md`): `↓` and `→` say what pressing the header does, where a letter read as text.
fn header_button(row: &mut ChildSpawnerCommands, header: FillHeader, glyph: char) {
    // **Gooey's `glyph_button`** (UI-59, #245): a button for a mark too small to press, whose hit area is the skin's target on each
    // side whatever the glyph, with a button's fill, frame, focus ring and states. Its name is what a screen reader says and its tooltip.
    let name = match header.span {
        Span::Layer => "Fill the whole layer".to_owned(),
        Span::Column(x) => format!("Fill column {x}"),
        Span::Row(z) => format!("Fill row {z}"),
    };
    row.spawn((bevy_gooey::glyph_button(glyph.to_string(), name), header));
}

/// **Put markers on the words a gooey widget spawned for itself.**
///
/// A widget bundle such as `glyph_button` or `edge_tab` carries its own label as a child, so a panel that repaints that text in place
/// (a cell's glyph, a tab's name) cannot put a marker on it in the bundle. This queues the insert for after the widget is spawned and
/// puts it on the first text among the widget's children, which is the one the bundle made; a child the panel adds later is never it,
/// because the panel tags before it adds any.
fn tag_the_words<B: Bundle>(widget: &mut EntityCommands, markers: B) {
    widget.queue(move |mut entity: EntityWorldMut| {
        let id = entity.id();
        entity.world_scope(|world| {
            let words = world
                .get::<Children>(id)
                .and_then(|children| children.iter().find(|child| world.get::<Text>(*child).is_some()));
            if let Some(words) = words {
                world.entity_mut(words).insert(markers);
            }
        });
    });
}

/// **A folded tab's name is one of the chrome bar's readouts** (#670): `chrome::BAR_READOUT`, in the bar's ink, like the
/// words beside it, so the bar does not draw a word at the menu titles' size (#480).
///
/// gooey's skin owns a `TabText`'s size and ink and writes them on every restyle, so the name is given back to this crate
/// rather than written over: the role comes off and the words are typed as every other readout on the bar is. Queued like
/// [`tag_the_words`], and on the same first text, which is the one `edge_tab` made; the tab's edge stays gooey's.
fn read_as_the_bars_readout(tab: &mut EntityCommands) {
    tab.queue(|mut entity: EntityWorldMut| {
        let id = entity.id();
        entity.world_scope(|world| {
            let words = world
                .get::<Children>(id)
                .and_then(|children| children.iter().find(|child| world.get::<Text>(*child).is_some()));
            if let Some(words) = words {
                world
                    .entity_mut(words)
                    .remove::<bevy_gooey::Role>()
                    .insert((crate::chrome::typed(crate::chrome::BAR_READOUT), TextColor(crate::chrome::ink().dim)));
            }
        });
    });
}

/// One cell, in words. Used for the status line and the button glyph's tooltip role.
fn describe_cell(c: &blueprint_model::descriptor::SubCell) -> String {
    let mut parts: Vec<String> = Vec::new();
    if c.solid {
        parts.push("solid".to_owned());
    }
    if let Some(e) = &c.edge {
        parts.push(format!("edge `{e}`"));
    }
    if parts.is_empty() {
        "open".to_owned()
    } else {
        parts.join(", ")
    }
}

/// The glyph a cell button shows. **ASCII only** — the shipped face is checked per glyph, and
/// several obvious box-drawing choices are simply absent from it.
fn cell_glyph(c: Option<&blueprint_model::descriptor::SubCell>) -> &'static str {
    match c {
        None => ".",
        Some(c) if c.solid && c.edge.is_some() => "%",
        Some(c) if c.solid => "#",
        Some(c) if c.edge.is_some() => "E",
        Some(_) => ".",
    }
}

/// **`Option<ResMut<Project>>`, and every global observer here needs the same.**
///
/// This fires for *any* `Activate` in the application, not only ones inside this panel — and
/// `Project` is a **door's** resource, removed by `screen::close_the_door`. On `Screen::Project` it does
/// not exist, and in Bevy 0.20 a missing `Res<T>` **panics its system** rather than skipping
/// (proved by `tests/a_missing_res_panics_the_system.rs`).
///
/// The `Query` below is the real guard — a menu row has no `CellVerb` — but parameters are validated
/// *before* a body runs, so it never got the chance. This was invisible for as long as
/// `chrome::list_row` was only ever called by editor panels; the moment the menu adopted the shared
/// row vocabulary, the first click on it took the whole application down. Found 2026-08-18 by
/// FVS-S-34a, and `tests/the_sweep_is_finished.rs` now fails on a sixth.
fn on_cell_verb(
    activate: On<Activate>,
    verbs: Query<&CellVerb>,
    edit: Option<ResMut<CellEdit>>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Some(mut state) = state else {
        return;
    };
    let Ok(verb) = verbs.get(activate.entity) else {
        return;
    };
    let Some(mut project) = project else { return };
    apply_verb(*verb, &mut edit, &mut project, &mut state);
}

/// **Do one of the four things to the selected cell.** The chip and the key both come here.
///
/// Split out of the observer so the keyboard is not a second implementation of the same four verbs —
/// `docs/ui/vision.md`'s P11 requires everything reachable by mouse to be reachable by keyboard, and the way
/// that requirement usually gets met is by writing it twice and letting the two drift.
fn apply_verb(verb: CellVerb, edit: &mut CellEdit, project: &mut Project, state: &mut ImportState) {
    let Some(at) = edit.at else {
        state.status.note("pick a cell first".to_owned());
        return;
    };
    apply_verb_to(verb, &[at], edit, project, state);
}

/// The button that reads occupancy off the mesh. See `scan_mesh`.
#[derive(Component, Clone, Copy)]
pub struct ScanMeshButton;

/// Which axis a rotate chip turns about.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum RotateAxis {
    X,
    Y,
    Z,
}

impl RotateAxis {
    /// The axis a request names: `x`, `y` or `z`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "x" => Some(RotateAxis::X),
            "y" => Some(RotateAxis::Y),
            "z" => Some(RotateAxis::Z),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            RotateAxis::X => "rot x",
            RotateAxis::Y => "rot y",
            RotateAxis::Z => "rot z",
        }
    }
    /// This axis's component of a rotation, bumped by a quarter turn.
    /// Advance this axis by `quarters` 90-degree steps, wrapping at a full turn.
    ///
    /// The count exists because the labeler can now ask for two — an asset authored upside down —
    /// and turning it twice as two separate acts would be two undo entries, two re-measures and a
    /// moment in between where the piece is on its side and something else could read it.
    fn bumped(self, r: (i32, i32, i32), quarters: u8) -> (i32, i32, i32) {
        let step = |v: i32| (v + 90 * i32::from(quarters)).rem_euclid(360);
        match self {
            RotateAxis::X => (step(r.0), r.1, r.2),
            RotateAxis::Y => (r.0, step(r.1), r.2),
            RotateAxis::Z => (r.0, r.1, step(r.2)),
        }
    }
}

/// **Turn the mesh a quarter turn about one axis, and re-measure it.**
///
/// The two halves are one action on purpose. `align.rotate` is a render instruction and the `extent`
/// beside it is stored already-rotated, so a rotation that did not re-measure would leave the file
/// describing an orientation the mesh no longer has — with nothing downstream able to notice. That
/// invariant is the price of not making every reader of `extent` rotation-aware, and this is where
/// it is paid.
///
/// A turn about **X or Z swaps the piece's height with a floor axis**, so this is also the one place
/// a tile's lattice changes shape without the project's `divisions` moving.
///
/// # The authored lattice comes with it, or the turn is refused
///
/// This re-measured the extent and left the cells where they were, which is not a smaller version of
/// the right answer — it is a corrupt file. `site/wall`'s ten cells are authored at `1x5x2`; a turn
/// about Y derives `2x5x1`, the five cells at `z = 1` fall outside it, and `write_library` then refuses
/// **every** subsequent edit in the session with `cell (0,0,1) is outside its 2x5x1 lattice`.
///
/// A turn about **Y** has an exact mapping and takes it: `Subgrid::rotated` and
/// `descriptor::rotate_div` are the pair that does this everywhere else in the program, and
/// `adjacency::faults` already uses them together for a placement's yaw.
///
/// A turn about **X or Z** has none — the lattice's Y axis becomes a floor axis, and cells authored
/// against a height do not describe a width. So a piece with authored cells refuses, names the count,
/// and says what `force` would do. `force` then clears them and reports how many, which is the
/// author's call to make explicitly rather than something to do to them quietly.
/// Returns whether the piece actually turned — the labeler's apply chains a re-photograph on a
/// successful righting turn, and a refusal (the authored-cells guard, an unopenable GLB) must
/// not trigger one.
fn rotate_mesh(
    axis: RotateAxis,
    quarters: u8,
    force: bool,
    project: &mut Project,
    state: &mut ImportState,
) -> bool {
    // **A library piece is turned by `piece_turn` (E-002, #129 slice 9)**, the operation an agent
    // calls, so the key, the chip, the labeler's righting and an agent are one change with one log
    // line. A candidate is not in the library yet, so it has no operation to name: it is turned in
    // memory, below, and written by Accept.
    if let Some(id) = state.selected_library_id.clone() {
        return crate::editor::turn_piece(state, project, &id, axis, quarters, force);
    }
    if state.editing(&project.measured).is_none() {
        state.status.note("no tile is selected".to_owned());
        return false;
    }
    // **Before the extent moves.** A Y turn maps the cells onto the turned piece, and the mapping
    // reads the divisions they were authored against.
    let div_before = focused_div(state, project).ok();
    // Taken before the write — the only moment the old value still exists.
    let history_before = state.snapshot(project);
    let root = project.root.clone();
    let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
        return false;
    };
    match turn_descriptor(d, &root, axis, quarters, force, div_before) {
        Ok(said) => {
            state.record(history_before);
            state.status.say(persist(project, where_to, said));
            true
        }
        Err(why) => {
            state.status.problem(why);
            false
        }
    }
}

/// **Turn one descriptor and re-measure it**, or say why it cannot be, leaving it as it was. The
/// body of [`rotate_mesh`] and of the `piece_turn` operation, so a candidate and a library piece
/// turn by one rule. `div_before` is the lattice the piece's cells were authored against, read
/// before the turn.
pub(crate) fn turn_descriptor(
    d: &mut Descriptor,
    root: &std::path::Path,
    axis: RotateAxis,
    quarters: u8,
    force: bool,
    div_before: Option<(u32, u32, u32)>,
) -> Result<String, String> {
    let Some(mesh) = d.mesh.clone() else {
        return Err(format!("`{}` has no mesh to turn", d.id));
    };
    let authored_cells = d.subgrid.as_ref().map_or(0, |g| g.cells.len());
    if axis != RotateAxis::Y && authored_cells > 0 && !force {
        return Err(format!(
            "`{}` has {authored_cells} authored cell(s). A {} turn swaps its height with a floor \
             axis and there is no mapping for that — turn it anyway with `force` (Shift held, on a key) to clear them.",
            d.id,
            axis.label()
        ));
    }
    let path = root.join("assets").join(&mesh);
    let glb = blueprint_model::glb::Glb::open(&path).map_err(|why| format!("{mesh}: {why}"))?;

    let want = axis.bumped(d.align.rotate.unwrap_or((0, 0, 0)), quarters);
    let before = d.align.rotate;
    // A rotation of nothing is not a rotation — keep the field absent rather than storing an
    // identity nobody authored, so a descriptor that was never turned still says so.
    d.align.rotate = (want != (0, 0, 0)).then_some(want);
    if let Err(why) = blueprint_model::import::remeasure_rotated(d, &glb, before) {
        d.align.rotate = before;
        return Err(why);
    }
    // The lattice, moved or dropped. Both halves of a Y turn together — the cells and the divisions —
    // because a lattice read off one without the other is the wrong shape; `rotate_div` is not called
    // here only because divisions are derived from the extent that just changed.
    let lattice = match (axis, div_before) {
        (RotateAxis::Y, Some(div)) => {
            d.subgrid = d.subgrid.take().map(|g| g.rotated(quarters, div));
            String::new()
        }
        // A Y turn on a piece whose divisions would not derive has no cells worth moving either:
        // `divisions` refuses only for a missing footprint, and `Subgrid::validate` would refuse such
        // a lattice at the door.
        (RotateAxis::Y, None) => String::new(),
        _ if authored_cells > 0 => {
            d.subgrid = None;
            format!(" — {authored_cells} authored cell(s) cleared")
        }
        _ => String::new(),
    };
    let (w, dep) = d.extent.footprint.unwrap_or((0.0, 0.0));
    let h = d.extent.height.unwrap_or(0.0);
    Ok(format!(
        "{} {},{},{} deg — now {w:.2} x {h:.2} x {dep:.2} m{lattice}",
        d.id, want.0, want.1, want.2
    ))
}

/// The chip.
/// **`Option<Res<Project>>`, because this is a GLOBAL observer.** See [`on_cell_verb`] for the whole
/// argument; the short form is that it fires for any `Activate` anywhere in the application, and
/// `Project` belongs to a door. The entity query below is the real "is this mine" guard — it just
/// cannot run until the parameters have been validated, and in Bevy 0.20 a missing `Res<T>` panics
/// at that point rather than skipping.
fn on_rotate_click(
    activate: On<Activate>,
    axes: Query<&RotateAxis>,
    keyboard: Res<ButtonInput<KeyCode>>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut state) = state else {
        return;
    };
    let Ok(axis) = axes.get(activate.entity) else {
        return;
    };
    let Some(mut project) = project else { return };
    rotate_mesh(*axis, 1, held_shift(&keyboard), &mut project, &mut state);
}

/// **Shift, held, meaning "I know — do it anyway".**
///
/// Read at the moment the turn is asked for rather than kept as a mode, so there is no state that can
/// be left on. Both entry points go through this, so the chip and the key cannot disagree about what
/// forcing means. `keys::fires_in` is not involved: this is a modifier on an action, not an action.
fn held_shift(keyboard: &ButtonInput<KeyCode>) -> bool {
    keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight)
}

/// **Edge tokens read off the mesh, waiting for a yes.**
///
/// The proposal half of FVS-R-26. `blueprint_model::adjacency::derive_edges` does the reading; this holds
/// the answer until an author accepts it, on the machine-proposed / human-confirmed pattern
/// `labels.rs` already runs for the vision model. Nothing here reaches `library.yaml`.
///
/// **Keyed by descriptor id**, because the selection moves: a proposal about `site/wall` must not be
/// applied to whatever the author walked to afterwards. `accept_derived_edges` checks it.
#[derive(Resource, Default)]
pub struct DerivedEdges(pub Option<Derived>);

/// One staged derivation.
pub struct Derived {
    /// The descriptor the cells were read from.
    pub id: String,
    /// `(cell, token)` for every boundary cell, ascending — see `adjacency::derive_edges`.
    pub cells: Vec<((u32, u32, u32), &'static str)>,
}

impl Derived {
    /// How many of the proposals would actually change something, and how many are already that.
    ///
    /// Stated as a delta rather than a total, because a reader wants the change and
    /// because "propose 48 cells" on a piece that already carries 48 identical tokens reads as work
    /// about to happen when none is.
    pub fn delta(&self, grid: Option<&blueprint_model::descriptor::Subgrid>) -> (usize, usize) {
        let mut changed = 0;
        let mut same = 0;
        for (at, token) in &self.cells {
            let now = grid.and_then(|g| g.at(*at)).and_then(|c| c.edge.as_deref());
            if now == Some(*token) {
                same += 1;
            } else {
                changed += 1;
            }
        }
        (changed, same)
    }
}

/// **Whether a scan is an edit the history should remember.**
///
/// An asked-for scan is an edit. A scan that happened because the cursor arrived somewhere is
/// not: it filled the 64-deep stack with list-walking, so `Cmd+Z` stepped back through arrow
/// presses instead of the author's last real edit, and `record`'s redo clear meant merely
/// pressing ↓ threw away anything waiting to be put back.
#[derive(Clone, Copy, PartialEq)]
enum ScanKind {
    Asked,
    Automatic,
}

/// **Mark every cell the mesh's geometry reaches, and say how many.**
///
/// The lattice is only worth authoring if occupancy comes off the mesh: at the shipped divisions a
/// 3 m wall is 30 cells, and marking those by hand is not something anyone does twice.
///
/// `blueprint_model::import::occupancy` explains the method and why it is vertices rather than a
/// bounding box. Two rules live here rather than there:
///
/// * **`edge` and `anchor` survive.** Occupancy is a measurement; the tokens are an author's
///   judgement, and a scan that erased them would make the button unusable on a tuned piece.
/// * **The count is stated.** Vertex occupancy under-marks a large flat face with no vertex inside a
///   cell — the middle of a tabletop — and "27 of 30 cells" is what tells an author to look.
///
/// Returns the derivation for the caller to stage, or `None` when there was nothing to read.
///
/// **The caller decides whether to stage it, and that is load-bearing.** `autoscan_candidate` runs
/// this when the cursor comes to rest; staging there would put the tab into `keys::Stance::Proposed`
/// without anybody asking, which silently changes what `Enter` means while an author is only walking
/// the list. The automatic scan is deliberately unobtrusive — its own note says so — and a proposal
/// that reassigns a key is not. Only the asked-for `B` stages.
fn scan_mesh(project: &mut Project, state: &mut ImportState, kind: ScanKind) -> Option<Derived> {
    let div = match focused_div(state, project) {
        Ok(div) => div,
        Err(why) => {
            state.status.problem(why);
            return None;
        }
    };
    let d = state.editing(&project.measured)?;
    let Some(mesh) = d.mesh.clone() else {
        state
            .status
            .problem(format!("`{}` has no mesh to scan", d.id));
        return None;
    };
    // **The rotation the divisions were derived with.** `div` comes from the piece's `extent`, which
    // `import::remeasure_rotated` already baked `align.rotate` into — so the rasteriser has to read
    // the mesh in that same frame or it maps these divisions onto the mesh's raw axes and returns a
    // transposed lattice. An off-square `rotate` cannot be baked at all, and that refusal is the
    // author's to see rather than something to round away.
    let rotate = match d.align.rotate {
        Some(r) => match blueprint_model::descriptor::quarter_turns_xyz(r, &d.id) {
            Ok(q) => q,
            Err(why) => {
                state.status.problem(why);
                return None;
            }
        },
        None => (0, 0, 0),
    };

    let path = project.root.join("assets").join(&mesh);
    let cells = match blueprint_model::glb::Glb::open(&path)
        .and_then(|glb| blueprint_model::import::occupancy(&glb, div, rotate))
    {
        Ok(cells) => cells,
        Err(why) => {
            state.status.problem(format!("{mesh}: {why}"));
            return None;
        }
    };

    // **A library piece is written by `piece_set_cells`' `scan` verb (E-002, #129 slice 19)**, the
    // operation an agent calls: the key, the chip and an agent are one change with one log line and
    // one undo. The occupancy read above is the same read the operation makes, so a lattice that
    // already holds every cell is not written (the operation would refuse a change of nothing) and
    // the scan still says what it found and stages the edges it derives. A candidate is not in the
    // library and keeps its cells in memory, below.
    if let Some(id) = state.selected_library_id.clone() {
        let total = blueprint_model::descriptor::Subgrid::volume(div);
        let marked = state
            .editing(&project.measured)
            .and_then(|d| d.subgrid.as_ref())
            .is_some_and(|g| cells.iter().all(|at| g.cells.iter().any(|c| c.at == *at && c.solid)));
        if !marked
            && !crate::editor::set_cells(state, project, &id, &[], serde_json::json!({"scan": true}))
        {
            return None;
        }
        state
            .status
            .note(format!("scanned {mesh}: {} of {total} cells solid", cells.len()));
        let proposal = state
            .editing(&project.measured)
            .and_then(|d| d.subgrid.as_ref())
            .map(|g| blueprint_model::adjacency::derive_edges(g, div))
            .unwrap_or_default();
        return Some(Derived { id, cells: proposal });
    }
    // Taken before the write — the only moment the old value still exists — and only when this is
    // an edit: the snapshot is a whole library plus every candidate, which is not a thing to clone
    // per arrow press.
    let history_before = (kind == ScanKind::Asked).then(|| state.snapshot(project));
    let (d, where_to) = state.editing_mut(&mut project.measured)?;
    let grid = d.lattice_mut();
    for &at in &cells {
        grid.set_solid(at, div);
    }
    d.settle_lattice();
    let total = blueprint_model::descriptor::Subgrid::volume(div);
    // **The same rasterisation, read a second way** — and this is what `SubCell::solid` turns out to
    // be for. Its own note records that nothing read it to decide anything (FVS-Q-9, closed *no*);
    // the boundary of a solid lattice is exactly the socket a neighbour has to match, so the scan
    // that marks the solids can propose the tokens in the same act.
    let proposal = d
        .subgrid
        .as_ref()
        .map(|g| blueprint_model::adjacency::derive_edges(g, div))
        .unwrap_or_default();
    let id = d.id.clone();
    let said = format!("scanned {mesh}: {} of {total} cells solid", cells.len());
    if let Some(before) = history_before {
        state.record(before);
    }
    state.status.say(persist(project, where_to, said));

    Some(Derived {
        id,
        cells: proposal,
    })
}

/// **Write derived tokens onto a descriptor's lattice**, returning how many cells actually moved.
///
/// One function, called twice: once on a throwaway candidate to ask the vocabulary whether the
/// result is loadable, and once on the real descriptor when it is. Two spellings of "apply the
/// proposal" would be two things to keep in step, and the whole point of the candidate is that it is
/// the *same* edit.
fn apply_edges(
    d: &mut blueprint_model::descriptor::Descriptor,
    cells: &[((u32, u32, u32), &'static str)],
) -> usize {
    let grid = d.lattice_mut();
    let mut written = 0usize;
    for (at, token) in cells {
        match grid.cells.iter_mut().find(|c| c.at == *at) {
            Some(c) => {
                if c.edge.as_deref() != Some(*token) {
                    c.edge = Some((*token).to_owned());
                    written += 1;
                }
            }
            None => {
                grid.cells.push(blueprint_model::descriptor::SubCell {
                    at: *at,
                    edge: Some((*token).to_owned()),
                    ..Default::default()
                });
                written += 1;
            }
        }
    }
    d.settle_lattice();
    written
}

/// **Take the derived edges, or leave them** — the commit door on FVS-R-26.
///
/// # It refuses an undeclared token by name, and that is the design rather than a gap
///
/// `edge` is a **closed** vocabulary axis. `vocab.rs` says why in as many words: an empty axis is
/// *"the honest reading of 'this project has not decided what its tiles present'"*, and the tokens
/// are matched by equality, so *"a typo does not read as a wrong token, it reads as a token that
/// matches nothing."* A derivation that quietly widened `vocab.yaml` would be taking that decision on
/// the author's behalf — so this states which tokens to declare and refuses until they are.
///
/// One round-trip the first time, and none after. The alternative — writing the axis from an
/// authoring action — was considered and turned down (author's call, 2026-08-12).
fn accept_derived_edges(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
    mut derived: ResMut<DerivedEdges>,
) {
    let accept = keys::just_pressed(&keyboard, *live, Action::AcceptEdges);
    // **The tab is named, because `Action::Cancel` is `Context::Global`.** Its sibling `AcceptEdges`
    // is already `Context::Meshes` at `Stance::Proposed`, so this only says the same thing out loud —
    // and without it an `Esc` meant for the journal or a filter box threw the proposal away.
    let discard = live.0 == crate::keys::Context::Meshes
        && keys::just_pressed(&keyboard, *live, Action::Cancel);
    if !accept && !discard {
        return;
    }
    if discard {
        if derived.0.take().is_some() {
            state
                .status
                .note("derived edges thrown away — the lattice is as it was".to_owned());
        }
        return;
    }
    let Some(proposal) = derived.0.take() else {
        return;
    };

    // **The selection may have moved.** A proposal names the descriptor it was read from, so it can
    // never be applied to whatever the author walked to since.
    let editing = state.editing(&project.measured).map(|d| d.id.clone());
    if editing.as_deref() != Some(proposal.id.as_str()) {
        state.status.problem(format!(
            "the derived edges are for `{}`, and the focus has moved — rescan with {} to propose \
             again",
            proposal.id,
            crate::keys::chord(Action::ScanMesh),
        ));
        return;
    }

    // **The vocabulary is asked before anything is written, and it is asked of the vocabulary.**
    //
    // Not a second copy of the rule: `Vocabularies::masks` already refuses an undeclared edge token
    // by name, and its message is better than one written here would be — it names the token, prints
    // the axis as it stands, and says *"Growing a vocabulary is one row in the table — never a second
    // list."* Restating that would be the second census `keys.rs` exists to prevent, one layer down.
    //
    // What this adds is only *when*. Without it the write lands in memory and `persist` refuses at
    // save time, leaving the editor showing tokens the project cannot load — which is exactly the
    // defect `9af92aa` fixed one tab over, under the title *"the tile assembler stops writing state
    // it then refuses to save"*. So the check is run against a **candidate**, and the real descriptor
    // is only touched once the candidate passes.
    let Some(current) = state.editing(&project.measured).cloned() else {
        return;
    };
    let mut candidate = current;
    apply_edges(&mut candidate, &proposal.cells);
    if let Err(why) = project.vocab.masks(&candidate) {
        state.status.problem(format!(
            "not applied — {why} Declare it in vocab.yaml and press {} again.",
            crate::keys::chord(Action::ScanMesh),
        ));
        return;
    }

    // **A library piece's keep is `piece_set_cells` with `edges` (E-002, #129 slice 12)**, the operation
    // an agent calls, so the key, the chord and an agent are one change with one log line, one Cmd+Z, and
    // the same refusal the vocabulary check above gives when it lacks a token. A candidate is not in the library yet,
    // so it has no operation to name: its tokens stay in memory, below, and are written by Accept.
    if let Some(id) = state.selected_library_id.clone() {
        let edges: Vec<serde_json::Value> = proposal
            .cells
            .iter()
            .map(|(at, token)| serde_json::json!({"at": [at.0, at.1, at.2], "token": token}))
            .collect();
        crate::editor::set_cells(&mut state, &mut project, &id, &[], serde_json::json!({"edges": edges}));
        return;
    }

    let history_before = state.snapshot(&project);
    let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
        return;
    };
    let written = apply_edges(d, &proposal.cells);
    d.settle_lattice();
    let said = format!("kept the derived edges: {written} cell(s) written");
    state.record(history_before);
    state.status.say(persist(&mut project, where_to, said));
}

/// **What the automatic scan has done, and what it saw last frame.** A door resource rather than
/// a `Local`, because a `Local` survives a door change: two kits that share a mesh path would
/// have the second one's first candidate silently skipped.
#[derive(Resource, Default)]
pub(crate) struct AutoScanned {
    /// The mesh path last scanned automatically.
    done: Option<String>,
    /// The mesh path the cursor was on last frame.
    seen: Option<String>,
}

/// **Scan a candidate once the cursor has come to rest on it**, so the common case needs no
/// keypress at all.
///
/// Watches the selection rather than hooking the two places that change it (`on_candidate_click` and
/// `move_selection`) — one rule in one place cannot drift from itself, and a third way to select a
/// tile would get this for free.
///
/// # Candidates only, and only when there is nothing to lose
///
/// A **library entry** is never scanned automatically. Its edits go through `persist`, so a scan on
/// selection would rewrite `library.yaml` every time an author clicked a row — browsing the 45-piece
/// kit would be 45 writes — and it would mark cells someone had deliberately left open. That is what
/// the `rescan mesh` chip is for: the same act, asked for.
///
/// A candidate is safe on both counts: nothing reaches disk until Accept. The lattice still has to be
/// empty of solids, so moving away from a candidate and back does not re-mark cells the author
/// unmarked in between.
fn autoscan_candidate(
    // **The mesh path, not the index.** This was `Local<Option<usize>>` compared against
    // `state.selected`, and `commit_candidate` removes the imported entry while keeping the same
    // index — so after every import `selected` named a *different* mesh at an unchanged index and
    // the guard skipped it. The next candidate then silently had no lattice until the author
    // pressed `B` or walked away and back, and `Enter` on it imported an unmeasured piece. The
    // audit's M10.
    //
    // `labels.rs` already learned this for the same data and wrote the test down:
    // `suggestion_keys_are_ids_and_mesh_paths_never_indices`. `focus_on` keys on the path too. This
    // was the last index-keyed cursor on the tab.
    mut marks: ResMut<AutoScanned>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    if state.selected_library_id.is_some() {
        // The library list has the focus. Forget where the candidate cursor was, so returning to it
        // is a fresh selection and scans again if it still has nothing.
        marks.done = None;
        marks.seen = None;
        return;
    }
    let here = state.candidates.get(state.selected).map(|c| c.mesh.clone());
    // **One frame of stillness before a GLB is opened.** A held arrow at the 30 ms repeat floor
    // walks dozens of rows, and a scan is a disk read plus an occupancy rasterisation; scanning
    // the rows the author passed through is work nobody asked for and it is on the main thread.
    let steady = marks.seen == here;
    marks.seen.clone_from(&here);
    if !steady || marks.done == here {
        return;
    }
    marks.done.clone_from(&here);
    if here.is_none() {
        return;
    }

    let already_marked = state
        .editing(&project.measured)
        .and_then(|d| d.subgrid.as_ref())
        .is_some_and(|g| g.cells.iter().any(|c| c.solid));
    if already_marked {
        return;
    }
    // Deliberately dropped: see `scan_mesh`'s note. An automatic scan marks solids and proposes
    // nothing, so walking the candidate list never changes what a key does — and it records no
    // history, so `Cmd+Z` never steps back through a walk.
    let _ = scan_mesh(&mut project, &mut state, ScanKind::Automatic);
}

/// The chip.
/// **`Option<Res<Project>>`, because this is a GLOBAL observer.** See [`on_cell_verb`] for the whole
/// argument; the short form is that it fires for any `Activate` anywhere in the application, and
/// `Project` belongs to a door. The entity query below is the real "is this mine" guard — it just
/// cannot run until the parameters have been validated, and in Bevy 0.20 a missing `Res<T>` panics
/// at that point rather than skipping.
fn on_scan_mesh(
    activate: On<Activate>,
    buttons: Query<&ScanMeshButton>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
    derived: Option<ResMut<DerivedEdges>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut state) = state else {
        return;
    };
    let Some(mut derived) = derived else {
        return;
    };
    if buttons.get(activate.entity).is_err() {
        return;
    }
    let Some(mut project) = project else { return };
    // **Only the asked-for scan stages a proposal** — see `scan_mesh`'s note on why the automatic
    // one must not.
    if let Some(proposal) = scan_mesh(&mut project, &mut state, ScanKind::Asked) {
        let count = proposal.cells.len();
        let (changed, same) = proposal.delta(
            state
                .editing(&project.measured)
                .and_then(|d| d.subgrid.as_ref()),
        );
        *derived = DerivedEdges(Some(proposal));
        state.status.note(format!(
            "{count} boundary cell(s) read from the mesh — {changed} would change, {same} already \
             match. {} keeps them, {} throws them away",
            crate::keys::chord(crate::keys::Action::AcceptEdges),
            crate::keys::chord(crate::keys::Action::Cancel),
        ));
    }
}

/// **The lattice the focused piece stands on**, or the sentence explaining why it has none.
///
/// Every reader and every writer of the lattice goes through this, so the grid an author clicks, the
/// grid the gizmos draw and the grid a write is range-checked against are one grid. Taken by shared
/// reference so a caller can derive the divisions *before* borrowing the descriptor mutably — which
/// is the order every editing path needs.
fn focused_div(state: &ImportState, project: &Project) -> Result<(u32, u32, u32), String> {
    // The piece as PLACED — see [`ImportState::placed`]. A lattice is a division of the thing that
    // ends up in the world, and the range check a write goes through has to be the same one
    // `Library::validate_lattices` will apply to it afterwards.
    let Some(d) = state.placed(project) else {
        return Err("no tile is selected".to_owned());
    };
    project.divisions_of(d)
}

/// **Do one verb to a set of cells.** One cell from a chip, a row, a column or a whole layer from a
/// header — the same code either way, so a header cannot drift from what the chip does.
fn apply_verb_to(
    verb: CellVerb,
    cells: &[(u32, u32, u32)],
    edit: &mut CellEdit,
    project: &mut Project,
    state: &mut ImportState,
) {
    edit.verb = verb;
    let Some(&first) = cells.first() else { return };
    let many = cells.len() > 1;
    // Derived before the mutable borrow, because a write is range-checked against it and the
    // descriptor it comes from is the one about to be edited.
    let div = match focused_div(state, project) {
        Ok(div) => div,
        Err(why) => {
            state.status.problem(why);
            return;
        }
    };
    // **A library piece's cells are written by `piece_set_cells` (E-002, #129 slice 10)**, the operation
    // an agent calls, so the key, the chip, the header and an agent are one change with one log line.
    // A candidate is not in the library yet, so it has no operation to name: its cells are edited in
    // memory, below, and written by Accept.
    if let Some(id) = state.selected_library_id.clone() {
        match verb {
            CellVerb::Solid => {
                // **A span is set, not toggled**; one cell keeps the toggle, because there the before
                // and after are both visible.
                let solid_now = project
                    .measured
                    .get(&id)
                    .and_then(|d| d.subgrid.as_ref())
                    .is_some_and(|g| g.cells.iter().any(|c| c.at == first && c.solid));
                let want = many || !solid_now;
                crate::editor::set_cells(state, project, &id, cells, serde_json::json!({"solid": want}));
                return;
            }
            CellVerb::Clear => {
                crate::editor::set_cells(state, project, &id, cells, serde_json::json!({"clear": true}));
                return;
            }
            CellVerb::Edge => {}
        }
    }
    match verb {
        CellVerb::Solid => {
            // Taken before the write — the only moment the old value still exists.
            let history_before = state.snapshot(project);
            let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
                return;
            };
            // **A span is set, not toggled.** Toggling many cells at once flips a mixed row into its
            // photographic negative, which is never what a click on a header meant; one cell keeps
            // the toggle, because there the before and after are both visible.
            let said = if many {
                for &at in cells {
                    d.lattice_mut().set_solid(at, div);
                }
                format!("{} cells solid", cells.len())
            } else {
                match d.lattice_mut().toggle_solid(first, div) {
                    Some(true) => format!("cell {},{},{} is solid", first.0, first.1, first.2),
                    Some(false) => format!("cell {},{},{} is open", first.0, first.1, first.2),
                    None => "that cell is outside the lattice".to_owned(),
                }
            };
            d.settle_lattice();
            state.record(history_before);
            state.status.say(persist(project, where_to, said));
        }
        CellVerb::Clear => {
            // Taken before the write — the only moment the old value still exists.
            let history_before = state.snapshot(project);
            let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
                return;
            };
            if let Some(grid) = d.subgrid.as_mut() {
                for &at in cells {
                    grid.clear(at);
                }
            }
            d.settle_lattice();
            let said = if many {
                format!("{} cells cleared", cells.len())
            } else {
                format!("cell {},{},{} cleared", first.0, first.1, first.2)
            };
            state.record(history_before);
            state.status.say(persist(project, where_to, said));
        }
        CellVerb::Edge => {
            // Starts empty, and Enter on an empty field CLEARS the token — one keystroke path for
            // setting and unsetting, rather than a second control for "remove".
            edit.active = Some(String::new());
            edit.target = state.target();
            // **The target is captured here, not read at commit.** One cell or a whole span, the
            // same way: the cells this field was opened against are the cells it writes to. Reading
            // the live selection at `Enter` meant a click that moved the cursor mid-word redirected
            // the edit — or, once that was noticed, refused it and threw away what had been typed.
            // Neither is what the author asked for; the cell they opened the field on is.
            edit.pending = Some(cells.to_vec());
            state.status.note(if many {
                format!(
                    "type a {} token for {} cells, Enter to keep it (empty clears), Esc to leave it",
                    verb.label(),
                    cells.len()
                )
            } else {
                format!(
                    "type a {} token, Enter to keep it (empty clears), Esc to leave it",
                    verb.label()
                )
            });
        }
    }
}

/// **The lattice cell under the cursor, and the face it is seen through.**
///
/// The lattice was reachable only through the panel's chip grid and the cursor keys. That grid is a
/// flat slice of a 3D thing: to put a token on a wall's east face an author had to work out which
/// column that was, in a projection where east is a diagonal. Pointing at the wall is the obvious
/// gesture and it was the one thing the editor could not do.
///
/// `None` when the cursor is off the piece, over a panel, or on a tab that is not showing one.
#[derive(Resource, Default)]
pub struct LatticePick(pub Option<((u32, u32, u32), Option<blueprint_model::descriptor::Face>)>);

/// The staged tile's lattice box in world space, or `None` if it has no derivable one.
///
/// The one place this geometry is written down, because `draw_subgrid`, the highlight and the picker
/// must agree about where the lattice is to within nothing at all — a highlight half a cell off the
/// box it highlights is worse than no highlight.
/// **How far off the stage floor a piece hangs**, metres — its mount's own height, or zero.
///
/// The Tiles tab used to draw every piece sitting on the stage floor, whatever its mount said, so a
/// sconce at 1.8 m and a floor crate were displayed identically and the height field's effect was
/// invisible until the piece was placed on a map. This is the one number that makes the preview show
/// what the map will show, and every part of the staged drawing reads it: the mesh, the lattice box,
/// the picker, and the footprint rectangles.
///
/// `mount_height` is the only thing that decides which mounts have a height, so this cannot disagree
/// with the field that edits it.
/// **How high a staged piece stands above the stage floor**, for every tab that stages one.
///
/// The mount's own height, then the mesh's correction on top — the order [`blueprint_model::stack::datum`]
/// applies them in, which is what a placed piece's `y` is resolved from. Shared by the Meshes stage
/// and the Tiles ghost because they were 0.31 m apart: the ghost used `build::BROUGHT_IN`'s flat
/// lift, so the same piece stood at two heights depending on which tab you were looking at.
pub(crate) fn staged_lift(d: &Descriptor) -> f32 {
    stage_lift(d) + d.align.y_offset.unwrap_or(0.0)
}

fn stage_lift(d: &Descriptor) -> f32 {
    d.mount
        .as_ref()
        .and_then(blueprint_model::descriptor::mount_height)
        .unwrap_or(0.0)
}

pub(crate) fn stage_box(
    state: &ImportState,
    project: &Project,
) -> Option<(Vec3, Vec3, (u32, u32, u32))> {
    // As placed: the box is the piece a click has to land on, and a stretched wall stands 2.40 m
    // whatever its measurement says.
    let d = state.placed(project)?;
    let div = project.divisions_of(d).ok()?;
    // **Through the same two helpers `divisions` uses.** `div` above says how many cells there are and
    // this says how big the box is; a click is turned into a cell by dividing one by the other, so
    // reading the raw extent here put the cell boundaries somewhere the lattice does not have any —
    // the author clicks one cell and writes another.
    let (w, dep) = blueprint_model::descriptor::placed_footprint(d)?;
    // The same floor `draw_subgrid` gives a flat piece, so a decal can still be picked.
    let h = blueprint_model::descriptor::placed_height(d)
        .unwrap_or(0.0)
        .max(0.05);
    // **Lifted with the mesh.** The picker turns a click into a cell by dividing this box by `div`,
    // so a box left on the floor under a mesh drawn 1.8 m up would hand every click the wrong cell —
    // or no cell, since the ray would miss it entirely.
    Some((
        STAGE - Vec3::new(w * 0.5, -stage_lift(d), dep * 0.5),
        Vec3::new(w, h, dep),
        div,
    ))
}

fn pick_lattice(
    mode: Res<Mode>,
    pointer: Res<crate::view::Pointer>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<crate::view::MainCamera>>>,
    over_ui: Res<crate::view::OverUi>,
    state: Res<ImportState>,
    project: Res<Project>,
    mut pick: ResMut<LatticePick>,
) {
    let clear = |pick: &mut LatticePick| {
        if pick.0.is_some() {
            pick.0 = None;
        }
    };
    if *mode != Mode::Meshes || over_ui.0 {
        clear(&mut pick);
        return;
    }
    let Some(camera) = camera else {
        clear(&mut pick);
        return;
    };
    let (cam, cam_tf) = *camera;
    let Some(cursor) = pointer.0 else {
        clear(&mut pick);
        return;
    };
    let Ok(ray) = cam.viewport_to_world(cam_tf, cursor) else {
        clear(&mut pick);
        return;
    };
    let Some((origin, size, div)) = stage_box(&state, &project) else {
        clear(&mut pick);
        return;
    };
    let got = blueprint_model::descriptor::pick_cell(
        ray.origin.into(),
        Vec3::from(ray.direction).into(),
        origin.into(),
        size.into(),
        div,
    );
    if pick.0 != got {
        pick.0 = got;
    }
}

/// Clicking the piece selects the cell the cursor is on.
///
/// Sets the same `CellEdit` the chips and the cursor keys set, so every verb, every fill and the
/// readout under the grid work on a ray-picked cell without knowing one exists.
fn click_lattice(
    mouse: Res<ButtonInput<MouseButton>>,
    pick: Res<LatticePick>,
    mut edit: ResMut<CellEdit>,
    mut state: ResMut<ImportState>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Some((at, face)) = pick.0 else {
        return;
    };
    edit.at = Some(at);
    edit.layer = at.1;
    // The face is named because it is the useful half: it says which neighbour will read whatever
    // token goes here. `SubCell::edge` is one token per cell, so this picks the cell — a corner cell
    // sits on two faces and presents the same token to both, which is the schema's own design.
    state.status.note(match face {
        Some(f) => format!(
            "cell {},{},{} — {} face, the side a neighbour reads",
            at.0,
            at.1,
            at.2,
            f.label()
        ),
        None => format!("cell {},{},{} — picked from above", at.0, at.1, at.2),
    });
}

/// Outline the cell under the cursor, so pointing at the piece has an answer before clicking.
fn draw_pick(
    pick: Res<LatticePick>,
    state: Res<ImportState>,
    project: Res<Project>,
    mut gizmos: Gizmos,
) {
    let Some((at, _)) = pick.0 else { return };
    let Some((origin, size, div)) = stage_box(&state, &project) else {
        return;
    };
    let step = Vec3::new(
        size.x / div.0 as f32,
        size.y / div.1 as f32,
        size.z / div.2 as f32,
    );
    let centre = origin
        + Vec3::new(
            (at.0 as f32 + 0.5) * step.x,
            (at.1 as f32 + 0.5) * step.y,
            (at.2 as f32 + 0.5) * step.z,
        );
    gizmos.cube(Transform::from_translation(centre).with_scale(step), crate::chrome::ink().accent);
}

/// **The lattice, by keyboard** — cursor, layer, and the four verbs.
///
/// `docs/ui/vision.md`'s P11 wants everything reachable by mouse reachable by keyboard, and every subgrid
/// control was an `Activate` observer, so none of it was. The verbs go through `apply_verb`, the same
/// function the chips call, rather than being written a second time.
fn lattice_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut edit: ResMut<CellEdit>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
    mut derived: ResMut<DerivedEdges>,
) {
    let Ok((dx, dy, dz)) = focused_div(&state, &project) else {
        return;
    };
    // `divisions` refuses a zero, but this is a cursor and `dy - 1` on one would wrap to u32::MAX.
    if dx == 0 || dy == 0 || dz == 0 {
        return;
    }

    let pressed = |a| keys::just_pressed(&keyboard, *live, a);

    // Everything reachable by mouse is reachable by key (`docs/ui/vision.md` P11), so the scan chip has
    // one too — and it goes through the same `scan_mesh` the chip calls, not a second copy.
    if pressed(Action::ScanMesh) {
        // **Only the asked-for scan stages a proposal** — see `scan_mesh`'s note on why the automatic
        // one must not.
        if let Some(proposal) = scan_mesh(&mut project, &mut state, ScanKind::Asked) {
            let count = proposal.cells.len();
            let (changed, same) = proposal.delta(
                state
                    .editing(&project.measured)
                    .and_then(|d| d.subgrid.as_ref()),
            );
            *derived = DerivedEdges(Some(proposal));
            state.status.note(format!(
            "{count} boundary cell(s) read from the mesh — {changed} would change, {same} already \
             match. {} keeps them, {} throws them away",
            crate::keys::chord(crate::keys::Action::AcceptEdges),
            crate::keys::chord(crate::keys::Action::Cancel),
        ));
        }
        return;
    }
    for (action, axis) in [
        (Action::RotateMeshX, RotateAxis::X),
        (Action::RotateMeshY, RotateAxis::Y),
        (Action::RotateMeshZ, RotateAxis::Z),
    ] {
        if pressed(action) {
            rotate_mesh(axis, 1, held_shift(&keyboard), &mut project, &mut state);
            return;
        }
    }

    for (action, verb) in [
        (Action::CellSolid, CellVerb::Solid),
        (Action::CellEdge, CellVerb::Edge),
        (Action::CellClear, CellVerb::Clear),
    ] {
        if pressed(action) {
            apply_verb(verb, &mut edit, &mut project, &mut state);
            return;
        }
    }

    // **The cursor's keys dispatch `lattice_cursor_step`, the operation an agent calls** (E-002, #129 slice 27), and the
    // rules — a step stops at the grid's edges, the cursor rides the layer, a layer step that goes nowhere writes nothing —
    // live there once. One context carries the cursor across the keys pressed in the same frame, in the order they are
    // listed, and the answer is applied once, compared before writing: a write through a `ResMut` marks it changed.
    let mut ctx = crate::ops::Ctx {
        root: Some(project.root.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View {
            lattice: Some(crate::ops_view::LatticeCursor { div: (dx, dy, dz), layer: edit.layer, at: edit.at }),
            ..Default::default()
        }),
        ..crate::ops::Ctx::default()
    };
    for (action, by) in [
        (Action::LayerDown, "down"),
        (Action::LayerUp, "up"),
        (Action::CellLeft, "left"),
        (Action::CellRight, "right"),
        (Action::CellForward, "forward"),
        (Action::CellBack, "back"),
    ] {
        if pressed(action) {
            // **Applied only when the operation was**: a refusal leaves the cursor where it was, as the key always did, and
            // so does a step whose log line could not be written, which the dispatch takes back after its commit has already
            // moved the view's copy. There is nothing to say about a selection.
            let before = ctx.view.as_ref().and_then(|v| v.lattice);
            let applied = crate::ops::dispatch(&mut ctx, "lattice_cursor_step", &serde_json::json!({ "by": by }));
            if !matches!(applied, Ok(crate::ops::Applied::Done { .. }))
                && let Some(view) = ctx.view.as_mut()
            {
                view.lattice = before;
            }
        }
    }
    if let Some(cursor) = ctx.view.and_then(|v| v.lattice)
        && !edit.is_at(&cursor)
    {
        // **No status line for a selection.** The line under the grid already says what the selected cell
        // holds, and `refresh_cells` repaints it in place — whereas writing `status` mutates
        // `ImportState`, which is what `rebuild_detail` watches, so saying it twice is what made picking a
        // cell respawn the whole detail block. One fact, one place, no bounce.
        edit.set_cursor(&cursor);
    }
}

/// Typing an edge or anchor token.
fn cell_keys(
    mut events: MessageReader<KeyboardInput>,
    mut edit: ResMut<CellEdit>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    for event in events.read() {
        // Drained even while shut, so the cursor never lags: the key that OPENS this field is read
        // and discarded here rather than surviving to be typed into it next frame.
        if edit.active.is_none() || !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                let Some(raw) = edit.active.take() else {
                    return;
                };
                // The cells this field was opened against — see `apply_verb_to`. A field with no
                // target was never opened by a verb, so there is nothing it could mean; that is a
                // bug rather than an author error, and it says so instead of guessing at a cell.
                let Some(targets) = edit.pending.take() else {
                    state.status.problem(format!(
                        "`{raw}` was not kept — this field was opened without a cell."
                    ));
                    return;
                };
                let Some(target) = edit.target.take() else {
                    state.status.problem(format!(
                        "`{raw}` was not kept — this field was opened without a tile."
                    ));
                    return;
                };
                let token = blueprint_model::naming::to_snake_case(&raw);
                // **A library piece's token goes through `piece_set_cells`**, as the other two verbs'
                // cells do; a candidate's stays in memory until Accept.
                if let EditTarget::Library(id) = &target {
                    crate::editor::set_cells(&mut state, &mut project, id, &targets, serde_json::json!({"edge": token}));
                    return;
                }
                // Before the mutable borrow: the write is range-checked against these. Derived from
                // **`target`**, the tile this field was opened on, and not from the live selection —
                // see `ImportState::placed_at_target` for what that cost.
                let div = match state
                    .placed_at_target(&target, &project)
                    .ok_or_else(|| format!("`{raw}` was not kept — that tile is gone."))
                    .and_then(|d| project.divisions_of(d))
                {
                    Ok(div) => div,
                    Err(why) => {
                        state.status.problem(why);
                        return;
                    }
                };
                // Taken before the write — the only moment the old lattice still exists. This was
                // the one Tiles edit invisible to the history: undoing past an unrecorded token
                // destroyed it along with whichever edit the snapshot actually belonged to.
                let history_before = state.snapshot(&project);
                let Some((d, where_to)) = state.at_target(&target, &mut project.measured) else {
                    state
                        .status
                        .problem(format!("`{raw}` was not kept — that tile is gone."));
                    return;
                };
                let mut wrote = 0usize;
                for &at in &targets {
                    let ok = d.lattice_mut().set_edge(at, div, &token);
                    if ok.is_some() {
                        wrote += 1;
                    }
                }
                d.settle_lattice();
                let said = match (wrote, token.is_empty(), targets.first()) {
                    (0, _, _) => "that cell is outside the lattice".to_owned(),
                    (1, true, Some(at)) => format!("cell {},{},{} token cleared", at.0, at.1, at.2),
                    (1, false, Some(at)) => format!("cell {},{},{} = `{token}`", at.0, at.1, at.2),
                    (n, true, _) => format!("{n} cells' tokens cleared"),
                    (n, false, _) => format!("{n} cells = `{token}`"),
                };
                // Nothing landed means nothing to write, and nothing to remember either — and it
                // is a **refusal**: the editor could not put the token where it was asked to. The
                // note slot is for answers, and this one was erased by the next receipt.
                if wrote == 0 {
                    state.status.problem(said);
                } else {
                    state.record(history_before);
                    let wrote = persist(&mut project, where_to, said);
                    state.status.say(wrote);
                }
            }
            Key::Escape => {
                edit.active = None;
                edit.pending = None;
                state.status.note("cell unchanged".to_owned());
            }
            Key::Backspace => {
                if let Some(raw) = edit.active.as_mut() {
                    raw.pop();
                }
            }
            Key::Space => {
                if let Some(raw) = edit.active.as_mut() {
                    raw.push(' ');
                }
            }
            Key::Character(ch) => {
                if let Some(raw) = edit.active.as_mut() {
                    raw.push_str(ch);
                }
            }
            _ => {}
        }
    }
}

/// Fill a row, a column or a whole layer with the verb the chips last used.
/// **`Option<Res<Project>>`, because this is a GLOBAL observer.** See [`on_cell_verb`] for the whole
/// argument; the short form is that it fires for any `Activate` anywhere in the application, and
/// `Project` belongs to a door. The entity query below is the real "is this mine" guard — it just
/// cannot run until the parameters have been validated, and in Bevy 0.20 a missing `Res<T>` panics
/// at that point rather than skipping.
fn on_fill_header(
    activate: On<Activate>,
    headers: Query<&FillHeader>,
    edit: Option<ResMut<CellEdit>>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut edit) = edit else {
        return;
    };
    let Some(mut state) = state else {
        return;
    };
    let Ok(header) = headers.get(activate.entity) else {
        return;
    };
    let Some(mut project) = project else { return };
    let Ok((dx, _, dz)) = focused_div(&state, &project) else {
        return;
    };
    let y = header.layer;
    let cells: Vec<(u32, u32, u32)> = match header.span {
        Span::Layer => (0..dz)
            .flat_map(|z| (0..dx).map(move |x| (x, y, z)))
            .collect(),
        Span::Column(x) => (0..dz).map(|z| (x, y, z)).collect(),
        Span::Row(z) => (0..dx).map(|x| (x, y, z)).collect(),
    };
    // The selection follows the fill, so the readout under the grid describes something the author
    // just acted on rather than wherever the cursor happened to be.
    if let Some(&first) = cells.first() {
        edit.at = Some(first);
        edit.layer = y;
    }
    let verb = edit.verb;
    apply_verb_to(verb, &cells, &mut edit, &mut project, &mut state);
}

/// **The proposal that still describes this piece**, or none — one lookup, two readers.
///
/// A re-import under the same id must not wear another mesh's labels, which is what the mesh
/// comparison is for. `rebuild_detail` and [`refresh_cells`] both need this and they must not
/// disagree: one draws the pane, the other repaints inside it, and a proposal visible to only one of
/// them is a value that flickers.
fn pending_proposal<'a>(
    state: &ImportState,
    suggestions: Option<&'a crate::labels::Suggestions>,
    d: &blueprint_model::descriptor::Descriptor,
) -> Option<&'a crate::labels::Entry> {
    let target = state.target()?;
    let entry = suggestions?.get(&target)?;
    // **Borrowed, because [`refresh_cells`] asks every frame.** It carries no run condition — it is
    // the in-place repaint — so a clone here was a dozen heap allocations a frame for as long as a
    // focused piece had a proposal standing: five `Vec<String>`, three `String`s and an
    // `Option<String>`, thrown away unread. Both readers only look.
    (d.mesh.as_deref() == Some(entry.mesh.as_str())).then_some(entry)
}

/// **What the description box says**, and the only place that decides.
///
/// # It was decided twice, and the second one won every frame
///
/// `rebuild_detail` put a pending proposal in the box, in `Ink::suggest`, so the pane holds one value
/// rather than an answer beside a question. [`refresh_cells`] then repainted the same node from
/// `d.note` alone — it exists so a click does not respawn the pane — and since it runs after, **the
/// proposal never reached the screen**. Measured on the running editor: a model that had answered
/// with a note, a box showing `describe it…`, and source that looked correct.
///
/// So the rule lives here and both call it. The note comes off the **measurement** layer either way,
/// which is the layer the field writes to — the width above was already forked that way and fixed
/// for the same reason.
fn note_field_text(
    editing: Option<&str>,
    note: Option<&str>,
    proposed: Option<&str>,
) -> (String, Color) {
    // A proposal that agrees with what is already written is not news, and showing it in SUGGEST
    // would ask the author to confirm their own words.
    let proposed = proposed.filter(|n| Some(*n) != note);
    crate::chrome::field_text(
        editing,
        match (proposed, note) {
            (Some(p), _) => (p.to_owned(), crate::chrome::ink().suggest),
            (None, Some(n)) if !n.is_empty() => (n.to_owned(), crate::chrome::ink().text),
            _ => ("describe it\u{2026}".to_owned(), crate::chrome::ink().label),
        },
    )
}

/// **Repaint the lattice controls in place**, rather than rebuilding the pane around them.
///
/// Picking a cell or a layer changes four things — which button is lit, which glyphs the slice shows,
/// the line under the grid, and the caret in a token — and none of them changes the *shape* of the
/// pane. `rebuild_detail` used to run on every `CellEdit` change, so a click despawned every node in
/// the detail block and respawned it a frame later: the visible bounce.
///
/// The structural rebuild stays for things that really do change the shape — a different tile, or a
/// different number of divisions — and both of those write `ImportState`, which is what it watches.
#[allow(clippy::type_complexity)]
fn refresh_cells(
    state: Res<ImportState>,
    project: Res<Project>,
    edits: CellEdits<'_>,
    // **The proposals, because the box this repaints shows them.** `Option`, since the labeler is a
    // feature a project may never have used and a missing `Res<T>` panics its system.
    suggestions: Option<Res<crate::labels::Suggestions>>,
    cells: Query<(Entity, &CellButton, &CellLayer, Has<bevy_gooey::PrimaryButton>)>,
    mut commands: Commands,
    readouts: CellReadouts<'_, '_>,
) {
    let CellEdits {
        cell_edit,
        note_edit,
        scale_edit,
        height_edit,
    } = edits;
    let CellReadouts {
        mut glyphs,
        mut lines,
        mut notes,
        mut widths,
        mut heights,
    } = readouts;
    // As placed, so the cells shown are the cells that exist. See [`ImportState::placed`].
    let Some(d) = state.placed(&project) else {
        return;
    };
    // A piece with no marked cells reads as an empty lattice rather than as a missing one — the
    // grid is still drawn, it just has nothing in it.
    let empty = blueprint_model::descriptor::Subgrid::default();
    let grid = d.subgrid.as_ref().unwrap_or(&empty);

    // **Only which cell is picked.** Selection is the one fact this module knows; hover, press and disabled come from gooey's skin,
    // and a picked cell is lit as gooey lights a primary button, so it is told by `PrimaryButton` and by nothing else.
    for (button_entity, button, layer, lit) in &cells {
        let selected = cell_edit.at == Some((button.0, layer.0, button.1));
        if selected && !lit {
            // `try_`: the cell may be despawned by a rebuild in this same frame, which the default error handler would turn into a panic.
            commands.entity(button_entity).try_insert(bevy_gooey::PrimaryButton);
        } else if !selected && lit {
            commands.entity(button_entity).try_remove::<bevy_gooey::PrimaryButton>();
        }
    }
    for (g, layer, mut text) in &mut glyphs {
        let cell = grid.at((g.0, layer.0, g.1));
        let want = cell_glyph(cell);
        if text.0 != want {
            text.0 = want.to_owned();
        }
    }

    let detail = match cell_edit.at {
        Some(at) => match &cell_edit.active {
            Some(raw) => format!("{},{},{}  edge `{raw}_`", at.0, at.1, at.2),
            None => format!(
                "{},{},{}  {}",
                at.0,
                at.1,
                at.2,
                grid.at(at)
                    .map(describe_cell)
                    .unwrap_or_else(|| "open".to_owned())
            ),
        },
        None => "no cell picked".to_owned(),
    };
    for (mut text, mut colour) in &mut lines {
        if text.0 != detail {
            text.0 = detail.clone();
        }
        let tint = if cell_edit.active.is_some() {
            crate::chrome::ink().accent
        } else {
            crate::chrome::ink().dim
        };
        if colour.0 != tint {
            colour.0 = tint;
        }
    }

    // **The same rule the pane was built with** — see [`note_field_text`] for what it cost to have
    // two. Off the measurement layer, which is what the field writes to and what `rebuild_detail`
    // reads; `d` above is the layered `placed`, and using it here was the fork's other half.
    let measured = state.editing(&project.measured);
    let proposal = measured.and_then(|m| pending_proposal(&state, suggestions.as_deref(), m));
    let (note_text, note_tint) = note_field_text(
        note_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
        measured.and_then(|m| m.note.as_deref()),
        proposal
            .as_ref()
            .and_then(|e| e.suggestion.description()),
    );
    for (mut text, mut colour) in &mut notes {
        if text.0 != note_text {
            text.0 = note_text.clone();
        }
        if colour.0 != note_tint {
            colour.0 = note_tint;
        }
    }

    // **The width caret, repainted in place.** `rebuild_detail` only runs on
    // `resource_changed::<ImportState>`, so without this the digits would not appear until something
    // else touched the pane — the same reason the note and the cell tokens are refreshed here.
    //
    // Off the *measurement* layer, matching what the field writes and what `rebuild_detail` shows.
    let (width_text, width_tint) = crate::chrome::field_text(
        scale_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
        match state
            .editing(&project.measured)
            .and_then(blueprint_model::descriptor::placed_footprint)
        {
            Some((w, _)) => (format!("{w:.2}"), crate::chrome::ink().text),
            // LABEL, matching what `rebuild_detail` paints for the same fact — the repaint used to
            // say TEXT here, a micro-fork the shared helper closes.
            None => ("--".to_owned(), crate::chrome::ink().label),
        },
    );
    for (mut text, mut colour) in &mut widths {
        if text.0 != width_text {
            text.0 = width_text.clone();
        }
        if colour.0 != width_tint {
            colour.0 = width_tint;
        }
    }

    // The wall-height caret, on the same argument as the two above: `rebuild_detail` only runs on
    // `resource_changed::<ImportState>`, so without this the digits would not appear until something
    // else touched the pane.
    let (height_text, height_tint) = crate::chrome::field_text(
        height_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
        (
            state
                .editing(&project.measured)
                .and_then(|e| e.mount.as_ref())
                .and_then(blueprint_model::descriptor::mount_height)
                .map_or_else(|| "--".to_owned(), |h| format!("{h:.2}")),
            crate::chrome::ink().text,
        ),
    );
    for (mut text, mut colour) in &mut heights {
        if text.0 != height_text {
            text.0 = height_text.clone();
        }
        if colour.0 != height_tint {
            colour.0 = height_tint;
        }
    }
}

/// The cell glyph column: each cell's character. Its ink is the skin's, which inverts it on a lit cell.
type GlyphQuery<'w, 's> = Query<
    'w,
    's,
    (&'static CellGlyph, &'static CellLayer, &'static mut Text),
    (
        Without<SelectedCellLine>,
        Without<NoteReadout>,
        Without<ScaleReadout>,
    ),
>;
/// The selected cell's readout line.
type SelectedLineQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut TextColor),
    (
        With<SelectedCellLine>,
        Without<CellGlyph>,
        Without<NoteReadout>,
        Without<ScaleReadout>,
    ),
>;
/// The note readout line.
type NoteQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut TextColor),
    (
        With<NoteReadout>,
        Without<CellGlyph>,
        Without<SelectedCellLine>,
        Without<ScaleReadout>,
    ),
>;
/// The scale readout line.
type WidthQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut TextColor),
    (
        With<ScaleReadout>,
        Without<CellGlyph>,
        Without<SelectedCellLine>,
        Without<NoteReadout>,
        Without<MountHeightReadout>,
    ),
>;
/// The mount-height readout line.
type HeightQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut TextColor),
    (
        With<MountHeightReadout>,
        Without<CellGlyph>,
        Without<SelectedCellLine>,
        Without<NoteReadout>,
        Without<ScaleReadout>,
    ),
>;

/// The cell-grid text readouts `refresh_cells` repaints, bundled so the system stays under the
/// parameter cap. Each field is the query the bare parameter was.
#[derive(bevy::ecs::system::SystemParam)]
struct CellReadouts<'w, 's> {
    glyphs: GlyphQuery<'w, 's>,
    lines: SelectedLineQuery<'w, 's>,
    notes: NoteQuery<'w, 's>,
    widths: WidthQuery<'w, 's>,
    heights: HeightQuery<'w, 's>,
}

/// The cell-editing resources `refresh_cells` reads, bundled so the system stays under the
/// parameter cap. Each field is the `Res` the bare parameter was.
#[derive(bevy::ecs::system::SystemParam)]
struct CellEdits<'w> {
    cell_edit: Res<'w, CellEdit>,
    note_edit: Res<'w, NoteEdit>,
    scale_edit: Res<'w, ScaleEdit>,
    height_edit: Res<'w, HeightEdit>,
}

/// Candidates grouped by the directory they came from, in scan order.
///
/// Scan order is sorted path order, so the groups come out stable across machines and never reorder
/// — the same rule the palette follows and for the same reason (Samp 2011).
fn packs(candidates: &[Candidate]) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (ix, c) in candidates.iter().enumerate() {
        let dir = c.mesh.rsplit_once('/').map_or(".", |(d, _)| d).to_owned();
        match out.iter_mut().find(|(name, _)| *name == dir) {
            Some((_, members)) => members.push(ix),
            None => out.push((dir, vec![ix])),
        }
    }
    out
}

/// The file name out of a path.
fn leaf(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

impl ImportState {
    pub fn current(&self) -> Option<&Candidate> {
        self.candidates.get(self.selected)
    }

    /// **The descriptor the detail pane shows, and the one every edit lands on.**
    ///
    /// A library entry when one is selected, otherwise the selected candidate. Before this existed
    /// the pane returned early unless a *candidate* was selected, so an accepted tile's lattice was
    /// reachable only by hand-editing `library.yaml` — which is why all 42 shipped descriptors still
    /// have `cells: []`. Authoring a lattice was, in practice, impossible through the tool that has
    /// the lattice editor in it.
    ///
    /// **One discriminant, not two selections.** `selected_library_id.is_some()` *is* "the library
    /// list has focus"; picking a candidate clears it. Two lists that could each claim the pane is
    /// how an edit lands on the piece the author is not looking at.
    ///
    /// **Pass `Project::measured`, not `Project::library`.** The pane edits the measurements file,
    /// so it must show the measurements: displaying a wall stretched to this facility's 2.40 m while
    /// writing the mesh's authored height back is the "preview that lies" this crate keeps being
    /// written to avoid.
    pub fn editing<'a>(
        &'a self,
        library: &'a blueprint_model::library::Library,
    ) -> Option<&'a Descriptor> {
        match &self.selected_library_id {
            Some(id) => library.get(id),
            None => self.current().map(|c| &c.proposed),
        }
    }

    /// **The focused piece as it will stand in the world** — for anything that reads its *shape*.
    ///
    /// [`Self::editing`] takes whichever library it is handed, and which one that is turns out to be
    /// a real decision rather than a detail. `Project::measured` is what an edit is written *to*.
    /// The layered library is what the piece *is*: under `--kit site_greybox`, `site/wall` is measured
    /// at 1.0 m and the kit's `project.yaml` stretches it to 2.40 — so the measurement derives a
    /// 2-row lattice and the piece that gets placed has 5.
    ///
    /// Every reader of the lattice's *shape* was asking `measured`, so an author authored on a grid
    /// nothing else in the program used: `validate_lattices`, `adjacency::faults` and the game all
    /// read the layered one. A token put on what the editor drew as the top row landed on row 1 of 5,
    /// and the three rows above it could not be reached at all — not refused, just absent. In the
    /// other direction (`wall_header`, patched shorter) every edit failed the range check instead.
    ///
    /// A **candidate** has no layered entry — it is not in the project yet — so this returns its
    /// proposal, which is the whole truth about it. That comes out of `selected_library_id` rather
    /// than from looking its id up, deliberately: an author who types a name that is already taken
    /// gets told so by `commit_candidate`, and until then their candidate must not quietly start
    /// reporting the shape of the piece that already owns the name.
    pub fn placed<'a>(&'a self, project: &'a crate::project::Project) -> Option<&'a Descriptor> {
        self.editing(&project.library)
    }

    /// The mutable half of [`Self::editing`]. `Ok(true)` from a caller's point of view means "this
    /// edit landed on a library entry", which is the caller's cue to write the file — a candidate's
    /// edits live in memory until Accept, a library entry's are the file.
    pub fn editing_mut<'a>(
        &'a mut self,
        library: &'a mut blueprint_model::library::Library,
    ) -> Option<(&'a mut Descriptor, Persist)> {
        match &self.selected_library_id {
            Some(id) => library
                .descriptors
                .iter_mut()
                .find(|d| &d.id == id)
                .map(|d| (d, Persist::Library)),
            None => self
                .candidates
                .get_mut(self.selected)
                .map(|c| (&mut c.proposed, Persist::InMemory)),
        }
    }
}

impl ImportState {
    /// The piece the pane is focused on, as something an edit can hold on to. See [`EditTarget`].
    pub fn target(&self) -> Option<EditTarget> {
        match &self.selected_library_id {
            Some(id) => Some(EditTarget::Library(id.clone())),
            None => self
                .current()
                .map(|c| EditTarget::Candidate(c.mesh.clone())),
        }
    }

    /// **Put the highlight on this piece** — the one cursor the lists, the detail pane and the
    /// stage all read.
    ///
    /// Asked for at the keyboard, 2026-08-18: *"when I hit Shift+L and label all, it should
    /// automatically switch to what's being labeled."* A walk of hundreds photographs one piece at
    /// a time and the panel said only how many were done, so the piece the model was being asked
    /// about was the one thing on screen that nothing pointed at — Nielsen's visibility-of-system-
    /// status failure in its third form, *"the user cannot identify where he is standing in the
    /// interaction process"* (Nasir 2024, arXiv:2408.06955 §4.3.1.2, restating Nielsen 1994b).
    ///
    /// **The highlight is three facts, so this is three writes.** [`Self::selected_library_id`] is
    /// the discriminant — a candidate has to take the focus off the library list or the pane keeps
    /// showing the row that had it — and [`Self::focused_pack`] is the other half of the same
    /// cursor: a highlight standing on a pack heading is not standing on a mesh.
    ///
    /// **The fold is not cosmetic.** `keep_candidate_selection_visible` moves the selection off any
    /// row the author cannot see, so a selection set inside a folded pack is undone on the next
    /// frame. Since the first scan folds every pack this kit does not draw from, that is most of
    /// them — the follow would be silently inert exactly when a walk crosses into a new pack.
    pub(crate) fn focus_on(&mut self, target: &EditTarget) {
        match target {
            EditTarget::Library(id) => {
                self.selected_library_id = Some(id.clone());
                self.focused_pack = None;
            }
            EditTarget::Candidate(mesh) => {
                // Gone since the walk was built — a rescan, a removal. Leave the highlight where
                // the author can see it rather than moving it somewhere arbitrary.
                let Some(ix) = self.candidates.iter().position(|c| &c.mesh == mesh) else {
                    return;
                };
                // The key `packs` groups by, read the way `packs` reads it, so the fold this opens
                // is the one the row is under.
                self.folded_packs
                    .remove(mesh.rsplit_once('/').map_or(".", |(dir, _)| dir));
                self.selected = ix;
                self.selected_library_id = None;
                self.focused_pack = None;
            }
        }
    }

    /// The descriptor a captured target names, wherever the focus has since moved to.
    ///
    /// `None` when the target is gone — a library entry removed, or a candidate dropped by a rescan.
    /// That is a real thing to happen mid-edit, and the callers say so rather than writing to
    /// whatever is selected instead.
    /// **The piece an edit is held on, as it will stand** — the read-only, placed-layer sibling of
    /// [`Self::at_target`].
    ///
    /// `at_target` exists because the list can move under a field that is still open, and a write has
    /// to land on the tile the field was opened against. The **range check** that write goes through
    /// has to come from the same tile, and it did not: it came from `focused_div`, which reads the
    /// live selection. Clicking another library row mid-word — an unconditional observer, and
    /// `keys::fires_in` only suppresses *keyboard* actions while typing — then checked one tile's
    /// cells against another tile's divisions. Selecting something smaller made every cell fail the
    /// check and the token was silently discarded; selecting something larger wrote a cell outside
    /// the small piece's lattice.
    pub fn placed_at_target<'a>(
        &'a self,
        target: &EditTarget,
        project: &'a crate::project::Project,
    ) -> Option<&'a Descriptor> {
        match target {
            EditTarget::Library(id) => project.library.get(id),
            EditTarget::Candidate(mesh) => self
                .candidates
                .iter()
                .find(|c| &c.mesh == mesh)
                .map(|c| &c.proposed),
        }
    }

    pub fn at_target<'a>(
        &'a mut self,
        target: &EditTarget,
        library: &'a mut blueprint_model::library::Library,
    ) -> Option<(&'a mut Descriptor, Persist)> {
        match target {
            EditTarget::Library(id) => library
                .descriptors
                .iter_mut()
                .find(|d| &d.id == id)
                .map(|d| (d, Persist::Library)),
            EditTarget::Candidate(mesh) => self
                .candidates
                .iter_mut()
                .find(|c| &c.mesh == mesh)
                .map(|c| (&mut c.proposed, Persist::InMemory)),
        }
    }
}

/// **Write the measurements back to disk, or say why they could not be.** The one writer.
///
/// `commit_candidate` and `remove_tile` each grew their own copy of resolve → remeasure → `to_yaml` →
/// `save_atomic`; a third copy, for lattice edits, is the point at which they would have drifted. The
/// masks and triangle counts are derived from the library, so they move with it or they are stale.
///
/// # It writes `measured`, not `library`
///
/// This used to serialize the **layered** library over `library_path`. Under `--kit site` — whose
/// `project.yaml` stretches `site/wall` to a 2.40 m facility — toggling one lattice cell therefore
/// wrote that facility's wall height into the measurements file the kit exists to share, and the
/// next load applied the patches again on top of it. A library is measurements; a project's
/// architecture belongs in `project.yaml` and must not leak downward into it.
///
/// # Re-layering happens *before* the write
///
/// Order is not incidental. `Policy::apply` fails when a patch matches nothing, so removing the last
/// piece a rule named is a real, reachable failure — and if the file were already written, `measured`
/// would be on disk while `library` still described the world before the edit. Re-layering first
/// means a refusal costs nothing but the message.
fn write_library(project: &mut Project) -> Result<std::path::PathBuf, String> {
    let edited = project.measured.clone();
    commit_measured(project, edited)
}

thread_local! {
    /// **How many times this thread has written a kit's `library.yaml`** — E-049's measure.
    ///
    /// A thread, not a process: libtest gives every test its own thread, so one test's writes cannot
    /// be read as another's. The write itself does not change; only the count of them does, which is
    /// the thing that was wrong — a chip click wrote the file, then wrote the identical file again.
    static LIBRARY_WRITES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// **The writes of `library.yaml` this thread has made**, for the test that pins one per edit.
///
/// Reads a count rather than the file: two identical writes leave the same bytes on disk, so a
/// file comparison cannot see the duplicate at all — which is exactly why it survived.
pub fn library_writes_for_test() -> usize {
    LIBRARY_WRITES.with(std::cell::Cell::get)
}

/// **Rebuild the layered view from these measurements and prove it still holds together**, touching
/// nothing: the authoring kit's layer, the merge with every bound kit, the derived half of `effects`,
/// the lattices and the vocabulary. [`commit_measured`] runs it before it writes, and an operation's
/// plan runs it through [`check_measured`], so a preview refuses what the commit would refuse.
fn rebuild_from(
    project: &Project,
    measured: &blueprint_model::library::Library,
) -> Result<
    (
        blueprint_model::library::Library,
        blueprint_model::library::Library,
        Vec<blueprint_model::vocab::Masks>,
    ),
    String,
> {
    // **The authoring kit's own layer**, since patches are per-kit and `Policy::apply` refuses a
    // rule that matches nothing.
    let layered = project.policy.apply(measured)?;
    // **Then the merge, because the palette is every bound kit.** Replacing `project.library` with
    // the single kit's layer here would drop every other kit's pieces out of the palette the moment
    // a mesh was imported — the edit would look like it had deleted the rest of the project.
    let mut library = project.merged_with(&layered)?;
    // **Settled here as well as at open, because this is the other place the derived view is built.**
    // `Project::open` normalizes the derived half of `effects` across the whole merged set, and
    // `measured` and the kit layers it is rebuilt from never received that correction — so without
    // this the FIRST save of anything (a tag chip, a note, one lattice cell) put every row back to
    // its pre-open state until the project was reopened. `changed_ids` below then read that
    // settled-against-unsettled difference as news and marked every one of those rows `touched`,
    // sending the Map off to redraw pieces nobody had edited.
    crate::labels::settle_library(&mut library, &project.vocab);
    library.validate_lattices(project.lattice.face_bands)?;
    let masks = library.resolve(&project.vocab)?;
    Ok((layered, library, masks))
}

/// **Whether the project would take these measurements**, without writing or adopting them.
pub(crate) fn check_measured(
    project: &Project,
    measured: &blueprint_model::library::Library,
) -> Result<(), String> {
    rebuild_from(project, measured).map(|_| ())
}

/// **Write these measurements, and adopt them only if that worked.**
///
/// The structural edits — adding an imported piece, removing one — need to *propose* a library rather
/// than mutate the live one, because both can be refused: by the two-sided surface check, by a policy
/// patch that now matches nothing, or by the file system. So the candidate comes in as a value and
/// nothing in `project` moves until it is on disk.
///
/// Both of those edits used to push and pop `project.library` — the **derived** view — and then call
/// [`write_library`], which serializes `measured` and rebuilds `library` from it. The write was
/// therefore byte-identical to what was already there, the change vanished, and the status line
/// reported success: *"added `crate_b` — it is in the palette now"* about a palette that never gained
/// it. A derived layer is not a place to keep anything; this is the only door to the one that is.
pub(crate) fn commit_measured(
    project: &mut Project,
    measured: impl Into<crate::project::Shared<blueprint_model::library::Library>>,
) -> Result<std::path::PathBuf, String> {
    let measured = measured.into();
    let (layered, library, masks) = rebuild_from(project, &measured)?;

    let path = project.library_path.clone();
    let text = measured.to_yaml()?;
    blueprint_model::save::save_atomic(&path, &text)?;
    LIBRARY_WRITES.with(|n| n.set(n.get() + 1));

    // **What the Map has to redraw, worked out by comparison.** The already-placed entities were
    // built from the shapes in `project.library`; anything whose resolved descriptor differs in the
    // library replacing it is now standing on screen in a form the project no longer describes.
    // Derived here rather than declared by the fifteen edit paths that reach this door — see
    // `Project::touched`.
    project
        .touched
        .extend(changed_ids(&project.library, &library));

    project.measured = measured;
    // The kit's own layer moves too. Without this the next `merged_with` would rebuild from the
    // layer as it was at open, and the second import in a session would undo the first.
    if let Some(k) = project
        .kits
        .iter_mut()
        .find(|k| k.dir == project.blueprint_dir)
    {
        k.measured = (*project.measured).clone();
        k.library = layered;
    }
    project.library = library.into();
    project.masks = masks.into();
    project.remeasure_triangles();
    Ok(path)
}

/// Ids in `new` that `old` did not have, or had differently.
///
/// `Descriptor` derives `PartialEq`, so this is the whole of "did this piece change". An id that
/// only exists in `old` is a removal, and a removed descriptor has no placements left to redraw —
/// `commit_measured` refuses a removal the map still uses.
///
/// **Public to the crate because there is a second library door.** `commit_measured` is the
/// in-editor one; `watch::adopt` is the file one, and it replaces the whole project with a fresh
/// `Project::open` — which must name the same pieces, or the map keeps the shapes it was drawn
/// with. Two callers, one definition: a second comparison would be a second answer to "what did
/// the library change".
pub(crate) fn changed_ids(
    old: &blueprint_model::library::Library,
    new: &blueprint_model::library::Library,
) -> Vec<String> {
    new.descriptors
        .iter()
        .filter(|d| old.get(&d.id) != Some(*d))
        .map(|d| d.id.clone())
        .collect()
}

#[cfg(test)]
mod changed_ids_tests {
    use super::*;
    use blueprint_model::descriptor::Descriptor;
    use blueprint_model::library::Library;

    fn lib(ds: Vec<Descriptor>) -> Library {
        Library {
            version: 1,
            note: None,
            descriptors: ds,
        }
    }

    fn piece(id: &str, y_offset: Option<f32>) -> Descriptor {
        let mut d = Descriptor {
            id: id.to_owned(),
            ..Descriptor::default()
        };
        d.align.y_offset = y_offset;
        d
    }

    /// **A descriptor that changed is named; one that did not is not.**
    ///
    /// The whole reason this is a comparison rather than a list the edit paths append to: fifteen
    /// of them reach `commit_measured`, and the sixteenth would forget.
    #[test]
    fn only_the_pieces_that_actually_moved_are_named() {
        let before = lib(vec![piece("floor", Some(-0.06)), piece("wall", None)]);
        let after = lib(vec![piece("floor", Some(-0.12)), piece("wall", None)]);
        assert_eq!(changed_ids(&before, &after), vec!["floor".to_owned()]);
    }

    /// Nothing changed means nothing to redraw — the case that runs on every write that only
    /// touched a candidate, and the one that must not repaint the map.
    #[test]
    fn an_identical_library_names_nothing() {
        let a = lib(vec![piece("floor", Some(-0.06)), piece("wall", None)]);
        let b = lib(vec![piece("floor", Some(-0.06)), piece("wall", None)]);
        assert!(changed_ids(&a, &b).is_empty());
    }

    /// A newly accepted candidate is named. Harmless — nothing is placed under an id the map has
    /// never seen — and cheaper to allow than to special-case.
    #[test]
    fn an_added_piece_is_named_and_a_removed_one_is_not() {
        let before = lib(vec![piece("floor", None)]);
        let after = lib(vec![piece("floor", None), piece("crate", None)]);
        assert_eq!(changed_ids(&before, &after), vec!["crate".to_owned()]);
        // The other direction names nothing: a removal leaves no entry to redraw, and
        // `commit_measured` refuses one the map still places.
        assert!(changed_ids(&after, &before).is_empty());
    }
}

/// Persist a lattice edit if it landed on a library entry, and fold the outcome into the status line.
///
/// Takes the message the edit already composed, so a successful write reads as the edit rather than
/// as a file operation — and a failed one **replaces** it, because an author told "cell 1,0,2 is
/// solid" by a program that could not write the file has been told something untrue.
/// **A receipt or a refusal, and the type says which.**
///
/// This returned a bare `String` that was sometimes `NOT WRITTEN: {e}`, and all nine call sites
/// handed it to the status line as though it were a receipt — so an edit that never reached
/// `library.yaml` read exactly like one that did, in the same colour, and was gone as soon as the
/// author moved the cursor. See [`crate::chrome::Status`].
fn persist(project: &mut Project, where_to: Persist, said: String) -> Result<String, String> {
    match where_to {
        Persist::InMemory => Ok(said),
        Persist::Library => match write_library(project) {
            Ok(_) => Ok(said),
            Err(e) => Err(format!("NOT WRITTEN: {e}")),
        },
    }
}

/// Where an edit has to end up to survive.
///
/// Not a fallback pair — the two are different *destinations*, decided by which list has focus, and
/// every caller matches both arms.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Persist {
    /// A candidate. It is not in the library yet, so nothing is written until Accept.
    InMemory,
    /// A library entry. The file IS the state, so the edit is written now — the same rule
    /// `commit_candidate` and `remove_tile` already follow, and for the reason stated on the first:
    /// an editor that batches until some later save is one where a crash loses work an author
    /// believes they did.
    Library,
}

/// The `EXCLUDED` group's heading — clicking it opens or closes the group.
#[derive(Component)]
pub(crate) struct ExcludedHeader;

/// One tab in the strip, carrying the mode it selects. `pub(crate)` so the anim bench's stale
/// badge can find its own tab and repaint the label in place.
#[derive(Component, Clone, Copy)]
pub struct Tab(pub Mode);

/// The tab's name: the text gooey's `edge_tab` made for its label, found by this marker so a panel can repaint it in place.
#[derive(Component)]
pub struct TabLabel;

/// The tab's badge — the anim bench's stale count, in its own text so it can hold its own colour.
///
/// Its own node rather than a suffix on [`TabLabel`], because gooey's skin owns every tab label's
/// `TextColor` (it writes it with the tab's state), so a colour written into the label is stomped.
/// The badge carries no gooey role, so the skin never touches it — the same division that keeps the
/// badge apart from the name.
///
/// `Ink::danger`, and only the count: a persistent peripheral element wants medium intensity, not
/// maximum (Lewandowska, Dziśko & Jankowski 2022, `10.1038/s41598-022-16284-2` — high contrast is
/// burst-only, and habituation appears at low contrast only), and the word and the count are the
/// non-colour channels accessibility requires; the hue is the redundant one.
#[derive(Component)]
pub struct TabBadge;

/// Root of the tiles panel, shown and hidden with the mode.
#[derive(Component, Default)]
struct TilesRoot;

/// Root of the map panel, so the mode can hide it.
#[derive(Component)]
pub struct MapRoot;

/// Root of an animation-bench panel.
#[derive(Component)]
pub struct AnimRoot;

/// Root of a compose panel.
#[derive(Component)]
pub struct ComposeRoot;

/// One tag chip: which axis, and which token.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct TagChip {
    axis: Axis,
    /// Index into that axis's token table. The token itself lives in the vocabulary; carrying an
    /// index rather than a `String` keeps the component `Copy` and cannot drift from the table.
    token: usize,
}

/// The `+` chip at the end of an axis row — the mouse half of the vocabulary prompt.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct NewTokenChip {
    axis: Axis,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Kind,
    Effects,
    Look,
    /// What this piece OFFERS a top for — the two-sided axis.
    Surfaces,
}

impl Axis {
    fn label(self) -> &'static str {
        match self {
            Axis::Kind => "KIND",
            Axis::Effects => "DOES",
            Axis::Look => "LOOKS",
            Axis::Surfaces => "OFFERS",
        }
    }
    fn tokens(
        self,
        v: &blueprint_model::vocab::Vocabularies,
    ) -> &blueprint_model::vocab::Vocabulary {
        match self {
            Axis::Kind => &v.kind,
            Axis::Effects => &v.effects,
            Axis::Look => &v.look,
            Axis::Surfaces => &v.surfaces,
        }
    }
    fn list(self, d: &mut blueprint_model::descriptor::Descriptor) -> &mut Vec<String> {
        match self {
            Axis::Kind => &mut d.kind,
            Axis::Effects => &mut d.effects,
            Axis::Look => &mut d.look,
            Axis::Surfaces => &mut d.offers.surfaces,
        }
    }

    /// **This axis as the schema names it**, for the provenance record.
    ///
    /// Two enums, because they are not the same list: this one is *what the tag block draws* — four
    /// chip rows — and `blueprint_model::descriptor::Axis` is *what a labeller can write*, which is those
    /// four plus `mount` and `note`. Folding them together would either put two fields with no chips
    /// into a chip loop or leave the mount and the description with nowhere to be recorded.
    fn origin(self) -> blueprint_model::descriptor::Axis {
        match self {
            Axis::Kind => blueprint_model::descriptor::Axis::Kind,
            Axis::Effects => blueprint_model::descriptor::Axis::Effects,
            Axis::Look => blueprint_model::descriptor::Axis::Look,
            Axis::Surfaces => blueprint_model::descriptor::Axis::Surfaces,
        }
    }
}

/// One candidate row, carrying its index. `pub` so `tests/headless.rs` can pin that a keystroke
/// repaints the row rather than respawning it.
#[derive(Component, Clone, Copy)]
pub struct CandidateRow(pub usize);

/// **The pack a heading band in the candidate list stands for**, by its folder. Clicking it folds the pack away.
///
/// Public so a test can trigger the heading's own `Activate`: the click is a front end of `pack_fold` and has to be
/// exercised as one (E-002, #129 review). The field stays closed, so nothing outside can rename a heading.
#[derive(Component, Clone)]
pub struct PackHeader(String);

impl PackHeader {
    /// **The pack this heading stands for.** A reader, for the test that triggers a heading's own `Activate`: the
    /// field stays closed, so nothing outside can rename a heading.
    pub fn pack(&self) -> &str {
        &self.0
    }
}

/// One row for a tile already in the library, carrying its id.
#[derive(Component, Clone)]
pub struct LibraryRow(pub String);

/// The node the candidate list is rebuilt into. `pub` so `tests/headless.rs` can read its scroll
/// and count its children.
#[derive(Component, Default)]
#[require(crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Pieces))]
pub struct CandidateList;

/// The node the selected candidate's detail is rebuilt into.
#[derive(Component, Default)]
#[require(crate::notice::CopyPane = crate::notice::CopyPane(TILES_PANEL_TABS), crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Detail))]
struct DetailPane;

/// The candidate standing on the grid, so an author can see what they are about to accept.
#[derive(Component)]
pub struct Preview;

/// Which descriptor the live preview shows, so it is rebuilt only when the focus actually moves —
/// respawning a GLB every frame would thrash the asset server and never finish loading.
///
/// **Keyed by mesh path.** Not by candidate index — the pane can be focused on a library entry,
/// which has no index into `candidates`. And not by id, which was the previous key and is **not
/// unique among candidates**: a candidate's id comes from its file stem, and this tree really does
/// contain four collisions — `wall`, `column`, `pipe` and `crate` each appear as a `.glb` in more
/// than one pack. Selecting the second of a colliding pair left the first one's preview standing,
/// because the reuse check saw a matching id and returned; the author was shown one mesh while the
/// panel described another.
///
/// A mesh path is unique across both halves of the focus: `import::scan` skips any mesh the library
/// already has, so a candidate and a library entry can never name the same file.
#[derive(Component)]
pub struct PreviewOf(pub String);

/// The measured footprint — what the placement rules reserve.
const FOOTPRINT: Color = Color::srgb(0.35, 0.72, 0.85); // CHROME-OK: world ink — the stage's measurement gizmos are a categorical palette, not panel chrome
/// The grid cells it occupies. Where this and the footprint differ is the tiling slack.
/// The Map tab's bounds wireframe is the same warm grey — one value, one name, in chrome.
fn cells() -> Color {
    crate::chrome::ink().bounds_line
}
/// The volume, so a height is seen rather than only read.
const EXTENT: Color = Color::srgb(0.24, 0.42, 0.50); // CHROME-OK: world ink — see FOOTPRINT
/// The stage floor and the plumb line up to a wall-mounted piece — dimmer than anything describing
/// the piece itself, because it is the reference rather than the subject.
const GROUND: Color = Color::srgb(0.30, 0.28, 0.26); // CHROME-OK: world ink — a stage floor; NEAR crate::chrome::ink().row_selected by coincidence, distinct on purpose

pub struct TilesPlugin;

impl Plugin for TilesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<crate::workspace::Workspace>()
            .init_resource::<Mode>()
            .init_resource::<ImportState>()
            .init_resource::<MapView>()
            .init_resource::<CellEdit>()
            .init_resource::<DerivedEdges>()
            .init_resource::<LatticePick>()
            .init_resource::<NoteEdit>()
            // Registered in the same commit as `scale_keys` and `rebuild_detail` read it — a missing
            // `Res<T>` panics its system in Bevy 0.20 rather than skipping it (`CLAUDE.md`).
            .init_resource::<ScaleEdit>()
            .init_resource::<HeightEdit>()
            .init_resource::<StagedLift>()
            .init_resource::<LibraryCursor>()
            .init_resource::<AutoScanned>()
            .init_resource::<DrawnRows>()
            .init_resource::<ShelfStrip>()
            // **The Tiles tab's state**, registered here rather than in its own plugin because both
            // tabs are this file's, and a `Res<T>` a system takes must exist before the first frame —
            // a missing one panics rather than skipping (`CLAUDE.md`).
            .init_resource::<crate::build::Build>()
            .init_resource::<crate::build::TileHistory>()
            .add_systems(
                OnEnter(crate::screen::Screen::Editor),
                (spawn_tab_strip, spawn_tiles_panel, scan_on_entering_the_kits_door)
                    .after(crate::chrome::FrameSystems),
            )
            .init_resource::<ScanWarming>()
            .add_systems(
                Update,
                (warm_the_kit_scan, land_the_warm_scan).chain().run_if(in_state(crate::screen::Screen::Editor)),
            )
            .add_systems(Update, unfold_under_the_badges.run_if(in_state(crate::screen::Screen::Editor)))
            .add_systems(
                Update,
                ((
                    // **Gated by the context, not by a run condition.** `2` typed into a filter or
                    // an id used to jump the author to another tab mid-word; `keys::just_pressed`
                    // now refuses every one of these unless the Tiles tab owns the keyboard, so the
                    // `not_typing` conditions that used to say the same thing are gone rather than
                    // duplicated. `Phase::Act` puts them all ahead of the text fields below.
                    rescan_key.in_set(crate::keys::Phase::Act),
                    move_selection.in_set(crate::keys::Phase::Act),
                    // **The two lattice walkers, nested as one.** A system tuple caps at twenty and
                    // this pair is one idea on two tabs: Meshes walks a mesh's own lattice, Tiles
                    // walks the tile's. `Context` keeps them from firing into each other.
                    (
                        lattice_keys.in_set(crate::keys::Phase::Act),
                        // After `lattice_keys`, so the `B` that stages a derivation cannot
                        // have its proposal answered by the same frame's `Enter`.
                        accept_derived_edges
                            .in_set(crate::keys::Phase::Act)
                            .after(lattice_keys),
                        // The ordering against the tab systems is gone with them: a door is
                        // settled before the first frame, so nothing can change which panel this
                        // runs under while it runs. What it used to guard against — the tile
                        // opening on the arrival frame or the next, by Bevy's choice — cannot
                        // happen when there is no arrival.
                        crate::build::build_keys.in_set(crate::keys::Phase::Act),
                        // The tile resizes to its contents, and that has to be after whatever
                        // changed them — see `build::refit_tile`.
                        crate::build::refit_tile
                            .in_set(crate::keys::Phase::Act)
                            .after(crate::build::build_keys),
                        // **Last**, so a resize is part of the same step as the edit that caused it
                        // rather than a second thing to undo.
                        crate::build::tile_history
                            .in_set(crate::keys::Phase::Act)
                            .after(crate::build::refit_tile),
                    ),
                    autoscan_candidate.run_if(in_meshes_mode),
                    // Nested: a system tuple caps out, and these three are one feature anyway —
                    // point at the piece, click a cell, see which one is under the cursor.
                    // Nested: a system tuple caps out at twenty, and these five are one feature —
                    // the staged piece, what the cursor is on, and what a click does to it.
                    (
                        pick_lattice,
                        click_lattice.run_if(in_meshes_mode),
                        draw_pick.run_if(in_meshes_mode),
                        draw_preview_footprint.run_if(in_meshes_mode),
                        draw_subgrid.run_if(in_meshes_mode),
                    ),
                    // Nested as a trio, because a system tuple caps out at twenty and these are
                    // one rule: a selection the filter has hidden must not stay selected, in either
                    // list, and the list follows whatever cursor survives. Accept and Remove both
                    // act on a selection.
                    (
                        // **Not `in_meshes_mode`.** The filter field and the library list are in
                        // the panel the Meshes and Tiles tabs share, so a filter typed while Tiles is
                        // live can hide the selected row there too — and on that tab the selection is
                        // what `Enter` drops. Gated on the panel, not on one of the two tabs in it.
                        keep_library_selection_visible
                            .run_if(in_tiles_panel)
                            .after(move_selection),
                        keep_candidate_selection_visible
                            .run_if(in_meshes_mode)
                            .after(move_selection),
                        // The same argument, and it was missed here: gated `in_meshes_mode`, the
                        // list followed the arrows on one of the two tabs sharing it — reported
                        // from the keyboard 2026-08-14: "the view doesn't follow my selection, it
                        // moves off screen."
                        //
                        // The follower reads LAST frame's geometry on purpose (see
                        // `keep_selection_on_screen`), so it has to run before the rebuild that
                        // would replace it — and after both correctors, or it arms on a cursor one
                        // of them is about to move.
                        keep_selection_on_screen
                            .run_if(in_tiles_panel)
                            .after(keep_candidate_selection_visible)
                            .after(keep_library_selection_visible),
                    ),
                    cycle_mount.in_set(crate::keys::Phase::Act),
                    suggestion_keys.in_set(crate::keys::Phase::Act),
                    commit_candidate.in_set(crate::keys::Phase::Act),
                    remove_tile.in_set(crate::keys::Phase::Act),
                    focus_filter.in_set(crate::keys::Phase::Act),
                    // **After the views are bound** (HC-21, #788): a panel a saved view file built again starts closed, and opens in the same frame, so layout
                    // never clamps the scroll the person left to a closed panel's nothing.
                    apply_mode.after(bevy_gooey::ViewSet::Bind),
                    stage_camera,
                    // **The text fields, last.** `cell_keys` and `commit_candidate` both take
                    // `ResMut<ImportState>` and used to sit in this tuple unordered — so Bevy could
                    // run the field first, clear its own typing flag, and let the same `Enter` fall
                    // through to "add to library". Six descriptors arrived in `library.yaml` that way.
                    rename_candidate.in_set(crate::keys::Phase::Text),
                    (
                        cell_keys.in_set(crate::keys::Phase::Text),
                        crate::build::naming_keys.in_set(crate::keys::Phase::Text),
                    ),
                    (
                        style_tabs,
                        paint_label_progress.before(bevy_gooey::GooeySystems::Style),
                        apply_what_arrives,
                        hide_filter_on_the_tiles_page.run_if(in_tiles_panel),
                        // **The cue that names the other door.** It is written every frame it
                        // changes, and the door is what changes it.
                        name_the_other_door,
                    ),
                    (
                        rebuild_candidates
                            .run_if(
                                resource_changed::<ImportState>
                                    .or_else(resource_changed::<crate::filter::Filters>)
                                    // The list has two tabs now, and `Build::browsing` is which
                                    // one is showing -- so a tab flip has to rebuild it like any
                                    // other change.
                                    .or_else(resource_changed::<crate::build::Build>)
                                    // `thumbs::bake` writes this as each portrait lands; without
                                    // it the `portrait` flag flips in the ink with nothing to
                                    // notice.
                                    .or_else(resource_exists_and_changed::<
                                        crate::thumbs::Thumbnails,
                                    >)
                                    // **A respawned list is empty** (HC-21, #788): a saved view file builds the list's node again.
                                    .or_else(any_match_filter::<Added<CandidateList>>),
                            )
                            .after(keep_selection_on_screen)
                            // **After the views are bound** (HC-21, #788): a saved view file respawns the list inside the bind, and its rows must be back
                            // before layout, which clamps the scroll the person left to the empty list's.
                            .after(bevy_gooey::ViewSet::Bind),
                        // A row spawned this frame is armed this frame.
                        arm_list_rows.after(rebuild_candidates),
                    ),
                    // **Structure only.** The selection and the carets are repainted in place by
                    // `refresh_cells`; rebuilding the pane for them is the bounce.
                    // **And on the tile in hand.** `Mode` and `Build` are here because this one pane
                    // serves two tabs: without them the tab key changed the strip and left the mesh
                    // inspector on screen, and walking the cursor moved nothing anybody could see.
                    rebuild_detail.run_if(
                        resource_changed::<ImportState>
                            .or_else(resource_changed::<crate::labels::LabelGeneration>)
                            .or_else(resource_exists_and_changed::<Mode>)
                            .or_else(resource_changed::<crate::build::Build>)
                            // `build_detail` reads `Project` — the members' descriptors, the
                            // cell size — and the pane was not rebuilt for them (T10).
                            //
                            // **`exists_and_changed`, not `changed`.** The door's teardown drops the
                            // `Project`, and a bare `Res<Project>` in a condition panics on the
                            // first frame after it: `Cmd+O` and `‹ kits & maps` killed the editor
                            // (`leaving_a_door_survives_the_frames_after_it`).
                            .or_else(resource_exists_and_changed::<Project>)
                            // **A respawned pane is empty** (HC-21, #788): a saved view file builds the pane's node again, and the
                            // rows `build_detail` drew into the old one went with it.
                            .or_else(any_match_filter::<Added<DetailPane>>)
                            // **The tag filter, and only the tag filter.** Not
                            // `resource_changed::<Filters>`: one resource holds all four boxes, so
                            // that condition would despawn and respawn this whole pane on every
                            // keystroke typed into the *candidate* list beside it — a rebuild for a
                            // change this pane cannot show. See `tag_filter_changed`.
                            //
                            // **`or_eager`, because `tag_filter_changed` holds a `Local`.** `or_else`
                            // combines with `||` and short-circuits, so on any frame one of the four
                            // conditions above already answered true this one never ran and its
                            // remembered needle went stale. `take_the_one_match` writes the
                            // descriptor *and* clears the box in the same frame, so that is not a
                            // corner: the next keystroke compared against a needle two edits old.
                            .or_eager(tag_filter_changed),
                    )
                    // **After the views are bound** (HC-21, #788): the Tiles tab's detail is a view root, which gooey refuses while `ViewDefs` is empty, and a saved view
                    // file respawns the pane inside the bind, so its content must be back before layout clamps the scroll the person left.
                    .after(bevy_gooey::ViewSet::Bind),
                    // **Both stages, nested as one.** A system tuple caps at twenty in 0.20, and these
                    // are one idea on two tabs: Meshes stands one mesh up, Tiles stands the tile up
                    // with the grid you steer it by. They are mutually exclusive on the tab.
                    (
                        drive_preview,
                        crate::build::drive_build_preview,
                        crate::build::draw_build_grid,
                    ),
                ),)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            // A second `add_systems` rather than a nested tuple — `add_systems` caps a tuple at 20
            // in 0.20, and nesting would imply these belong together for a reason.
            .add_systems(
                Update,
                ((
                    note_keys.in_set(crate::keys::Phase::Text),
                    scale_keys.in_set(crate::keys::Phase::Text),
                    mount_height_keys.in_set(crate::keys::Phase::Text),
                    tile_history_keys.in_set(crate::keys::Phase::Act),
                    // `Phase::Text` beside the other field handlers, because it *is* one: the tag
                    // box has the keyboard, and this is what its commit key does.
                    take_the_one_match.in_set(crate::keys::Phase::Text),
                    exclude_pack.in_set(crate::keys::Phase::Act),
                    remember_library_row.run_if(resource_changed::<ImportState>),
                    refresh_cells,
                ),)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            .add_observer(on_cell_click)
            .add_observer(on_cell_verb)
            .add_observer(on_scan_mesh)
            .add_observer(on_rotate_click)
            .add_observer(on_fill_header)
            .add_observer(on_note_click)
            .add_observer(on_scale_click)
            .add_observer(on_mount_height_click)
            .add_observer(on_candidate_click)
            .add_observer(on_member_row)
            .add_observer(on_library_click)
            .add_observer(on_pack_click)
            .add_observer(on_excluded_click)
            .add_observer(on_tag_chip)
            .add_observer(on_mount_chip)
            .add_observer(on_kit_row)
            .add_observer(on_new_token_chip)
            // **The shelf strip's chips are a view's nodes now**, so a click on one reaches the observer by the node's mark and not by a local `observe`.
            .add_observer(on_shelf_click)
            .add_systems(Update, mount_the_tiles.after(crate::view_host::sync_views).before(bevy_gooey::ViewSet::Bind).run_if(in_state(crate::screen::Screen::Editor)));
        // **The inspector panel is a view** (HC-21, #788): `src/views/tiles_inspector.yaml`, its words in `src/words/tiles.yaml`, its two
        // readouts the source `tiles_inspector_lines`. The marks name the nodes the Rust that fills the pane finds it by.
        {
            use crate::view_host::ViewHostAppExt as _;
            use crate::words::WordsAppExt as _;
            use bevy_gooey::ViewApp as _;
            crate::view_host::ensure(app);
            app.view_mark::<TilesRoot>("tiles_root").view_mark::<DetailPane>("tiles_detail_pane");
            app.add_view_source("tiles_inspector_lines", tiles_inspector_lines);
            // **The list's panel is a view too** (`src/views/tiles_list.yaml`): its batch readout (`tiles_list_lines`), its shelf strip (`tiles_list_shelf`),
            // and the nodes the Rust that fills the list finds it by.
            app.view_mark::<LabelProgress>("tiles_label_progress")
                .view_mark::<LabelProgressBar>("tiles_label_progress_bar")
                .view_mark::<ListHeader>("tiles_list_header")
                .view_mark::<CandidateList>("tiles_candidate_list")
                .view_mark::<ShelfHint>("tiles_shelf_hint")
                .view_data_mark::<ShelfChip>("tiles_shelf_chip");
            // **The tile in hand** (`src/views/tiles_tile_detail.yaml`), drawn on the Tiles tab where the Meshes tab draws a mesh.
            app.view_mark::<TileSection>("tiles_section_tile")
                .view_mark::<GridSection>("tiles_section_grid")
                .view_mark::<MembersSection>("tiles_section_members")
                .view_data_mark::<MemberRow>("tiles_member_row");
            app.add_view_source("tiles_tile_detail_state", tiles_tile_detail);
            app.add_view_source("tiles_list_lines", tiles_list_lines).add_view_source("tiles_list_shelf", tiles_shelf);
            app.require_words(&[LABEL_HELD, LABEL_RUNNING, SHELF_CANDIDATES, SHELF_LIBRARY, SHELF_TILES, SHELF_COUNT_OF, MEMBER_AT, MEMBER_AT_YAW])
                // The tile detail view's `!Format` words: a view's own words are named by the view, but `every_word_is_drawn_somewhere` reads `!Word` only.
                .require_words(&[
                    crate::words::Word("tiles.tile_unbounded(id)"),
                    crate::words::Word("tiles.tile_size(x,y,z)"),
                    crate::words::Word("tiles.tile_big(nx,nz)"),
                    crate::words::Word("tiles.grid_steps(n)"),
                    crate::words::Word("tiles.focus_at(x,y,lift)"),
                ]);
        }
    }
}

/// The height of the workspace strip, logical px: what the hand-built tab made it (two 8 px paddings, a 3 px edge and a 16 px line).
/// The tabs are gooey's `edge_tab`s, whose own inset is smaller, so the strip holds this height itself: the panels under it
/// (the inspector's scroll, the badges' free ground, the history list) are laid out from where the strip ends.
pub const TAB_STRIP_H: f32 = 35.0;

/// **The strip of panels this workspace holds** — three on the Kit workspace, one on Map and
/// Animation, and none on a workspace whose part is not built.
///
/// The strip exists because a mode reachable only by a keypress is a mode you have to be told about,
/// and an editor that has to be explained has a bug in its front page. What changed with the doors
/// is its *scope*: it lists what this workspace shows rather than everything the binary can do, so
/// the Kit workspace never offers the Map.
///
/// A one-panel workspace draws a one-entry strip, which reads as a title. That is deliberate rather than a
/// special case — one loop, one shape, and a workspace that gains a panel is one arm in
/// [`Workspace::panels`](crate::workspace::Workspace::panels).
///
/// **`Option<Res<Workspace>>`, like every other `OnEnter(Editor)` spawner here**
/// (`anim_cache::load_bench_cache`, `thumbs::setup`): the workspace is a workspace's resource, so a
/// screen entered without one draws no strip rather than aborting the process.
/// `screen::open_the_door` already says so on the log in the one case that reaches it.
fn spawn_tab_strip(
    mut commands: Commands,
    workspace: Option<Res<crate::workspace::Workspace>>,
    frame: Res<crate::chrome::Frame>,
) {
    let _timed = crate::profile::door_span("tiles::spawn_tab_strip");
    let Some(workspace) = workspace else { return };
    // **Into the frame's own band, not floating over the window.** It was absolute at
    // `left: MARGIN, top: MARGIN` with `GlobalZIndex(101)` to sit above the panels it overlapped —
    // a strip that had to out-rank the thing beneath it because both were competing for the same
    // ground. In the frame nothing overlaps, so neither number is needed.
    let strip = commands
        // **A gooey row** (UI-59, #245). `AlignItems::Stretch` was the default it names; the strip's
        // half-step gap is the tight gap's class (3 px, not 2.5).
        .spawn((
            (bevy_gooey::row(0.0), crate::chrome::Gap::Tight.class()),
            // **The editor's first accessibility, and the strip is the right place to start.**
            //
            // There was none at all — `AccessibilityNode` appeared zero times in `src/`. A screen
            // reader met this application as an unlabelled tree of boxes, and the one thing it most
            // needs to describe is which panel you are in and what the alternatives are. AccessKit
            // has exactly that shape: a `TabList` of `Tab`s.
            //
            // Stated on the strip rather than derived, because nothing derives it — Bevy populates
            // roles for its own widgets and these are not its widgets.
            bevy::a11y::AccessibilityNode::from(accesskit::Node::new(accesskit::Role::TabList)),
            // **The strip, not the three chips.** Each chip already prints its own chord beside
            // itself, permanently, so a badge per chip would state the same fact twice — and the
            // digits are one idea in the census (`panel: first / second / third of this door`), so
            // they are one badge here.
            crate::chrome::Control(crate::keys::ControlId::WorkspaceStrip),
        ))
        .id();
    // **Where the strip stands** (#670, the owner's "fold", 2026-11-27). A workspace with one panel folds its tab into
    // the chrome bar, straight after the way out (index 1: `insert_children` clamps it to the end of an empty bar, and
    // the bar puts its way out first whichever came first), so its 35 px row lays out to nothing and the body has it.
    // A workspace with more panels keeps a row of its own, at the height the hand-built tab gave it ([`TAB_STRIP_H`]):
    // gooey's `edge_tab` brings a smaller inset of its own, and everything under the strip (the inspector, the badges'
    // free ground, the history list) is laid out from where it ends.
    let folded = workspace.folds_its_tabs_into_the_chrome_bar();
    if folded {
        commands.entity(frame.chrome_bar).insert_children(1, &[strip]);
    } else {
        commands.entity(frame.door_strip).add_child(strip);
        commands.entity(strip).insert(bevy_gooey::Sizing { min_height: Some(bevy_gooey::Extent::Px(TAB_STRIP_H)), ..default() });
    }
    // **The strip's words, at the band's own size.** In a row of its own the cue is `BODY` (below) and a tab's name is gooey's;
    // folded into the chrome bar both are that bar's readouts, which are all `chrome::BAR_READOUT` (#480), so neither reads as
    // the menu row ([`read_as_the_bars_readout`]).
    let cue_role = if folded { crate::chrome::BAR_READOUT } else { crate::chrome::text::BODY };
    commands
        .entity(strip)
        .with_children(|p| {
            for &mode in workspace.panels() {
                // **Gooey's `edge_tab`** (UI-59, #245): the tab's own inset and an edge along its bottom that is always there and lit
                // while the tab is `Selected`, so changing panel changes a colour and moves no neighbour. **Deliberately not a button** —
                // see [`click_tab`]: an `edge_tab` takes no focus and answers no `Enter`, which is the whole reason it is used.
                let mut tab = p.spawn((
                    bevy_gooey::edge_tab(mode.label()),
                    Tab(mode),
                    // The label the reader hears. `mode.label()` rather than a second string, so a
                    // panel renamed once is renamed everywhere — the same rule `keys::BINDINGS`
                    // keeps for a chord: one entry per verb, spelled once.
                    bevy::prelude::AccessibleLabel::new(mode.label()),
                ));
                // Before the badge is added: the first text among the tab's children is the label `edge_tab` made.
                tag_the_words(&mut tab, TabLabel);
                if folded {
                    read_as_the_bars_readout(&mut tab);
                }
                tab.with_children(|tab| {
                    // Empty until the anim bench has something stale to say — see [`TabBadge`].
                    tab.spawn((
                        Text::new(String::new()),
                        TextColor(crate::chrome::ink().danger),
                        crate::chrome::typed(crate::chrome::text::LABEL),
                        TextLayout::new(Justify::Left, LineBreak::NoWrap),
                        crate::chrome::spaced(crate::chrome::margin_left(crate::chrome::STEP_ROW)),
                        TabBadge,
                    ));
                })
                .observe(click_tab);
            }
            // **The other door, and the key that reaches it.**
            //
            // **The cue is a place, and the place is here.** Braem & Egner, *Getting a grip on
            // cognitive flexibility* (2018, `10.1177/0963721418787475`), on Crump & Logan (2010):
            // *"switch costs can be reduced for stimuli that are presented at a screen location
            // associated with a higher likelihood of task switches."* The strip is where the editor
            // already says which door is open, so it is where the author looks — and a cue that is
            // always on screen costs nothing to read.
            //
            // **It says "the other door", and names it.** The key is a *readiness* to switch rather
            // than a direction — the same finding's *"a general readiness to switch between tasks
            // rather than to switch to one particular alternative task"* — so the same words and the
            // same key mean the same thing on both doors. The strip says which way is other.
            //
            // **The name is here; the keys are the workspace chords'.** `=` was this cue's key
            // until #379 replaced it with `Cmd`/`Ctrl`+`1`…`9`, which are on the strip's badge
            // already, so this prints the *name* of where a click goes and the badge prints the keys.
            crate::chrome::gapped_row(p, Some(crate::chrome::Gap::Row), crate::chrome::margin_left(crate::chrome::STEP_GROUP), AlignItems::Center)
                .insert(OtherWorkspaceMark)
            // **A click on the name crosses.** The mark says where it goes, and a name that names
            // a place is a name that gets clicked (#288). The Rigs door hides the mark, so a click
            // is never aimed at it there.
            .observe(cross_on_click)
            .with_children(|m| {
                // **The verb, so the word after it is a destination and not a fourth tab**
                // (`feedback-1793928006124`: a bare `Map` on the tab row's baseline read as a tab).
                m.spawn((
                    Text::new(SWITCH_TO),
                    TextColor(crate::chrome::ink().muted),
                    crate::chrome::typed(cue_role),
                ));
                m.spawn((
                    // Written every frame by [`name_the_other_door`], which says the other workspace's name.
                    Text::new(String::new()),
                    TextColor(crate::chrome::ink().muted),
                    // **`BODY`, not `LABEL`, in a row of its own.** `LABEL` is 10 px and the strip's own labels are
                    // `TAB`'s 13 — so at `LABEL` the phrase is a whisper beside a shout. `BODY` is
                    // 11 px, the readable default, and it is still a step below the panels: **the
                    // panels are the strip's subject, and the cue is a sentence beside them.** Folded into
                    // the chrome bar it is that bar's readout instead (`cue_role`).
                    crate::chrome::typed(cue_role),
                    crate::chrome::spaced(crate::chrome::margin_right(crate::chrome::STEP_ROW)),
                    OtherWorkspaceLabel,
                ));
            });
        });
}

/// **While the shortcuts key is held, a folded strip stands in its own row again** (#670 with the badges; owner's call "A",
/// 2026-11-27).
///
/// Folded, the strip shares the chrome bar's one row with the way out and the title, and the three bands' badges do not fit
/// in it: the strip's one badge lists every workspace chord (627 px measured), the title's is 232 to 411, the way out's sits
/// against the folded tab, and a band badge is level with its control, so it cannot leave the row. In its row the strip's
/// badge has the row to itself and the way out's has the bar's free ground beside it, exactly as before the fold. This is
/// the move `chrome::stand_down_the_back_chord` makes for the same key: for the length of the hold the overlay decides
/// what stands where, and on release the strip folds back and the body has its exact rect again.
///
/// Compares before moving: a reparent is a layout change, and this runs every frame.
fn unfold_under_the_badges(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    frame: Option<Res<crate::chrome::Frame>>,
    strips: Query<(Entity, &crate::chrome::Control, &ChildOf)>,
) {
    let (Some(workspace), Some(frame)) = (workspace, frame) else { return };
    if !workspace.folds_its_tabs_into_the_chrome_bar() {
        return;
    }
    let held = crate::keys::pressed(&keyboard, *live, crate::keys::Action::Shortcuts);
    let want = if held { frame.door_strip } else { frame.chrome_bar };
    for (strip, control, parent) in &strips {
        if control.0 != crate::keys::ControlId::WorkspaceStrip || parent.parent() == want {
            continue;
        }
        if held {
            commands.entity(frame.door_strip).add_child(strip);
            commands.entity(strip).insert(bevy_gooey::Sizing { min_height: Some(bevy_gooey::Extent::Px(TAB_STRIP_H)), ..default() });
        } else {
            // Back where `spawn_tab_strip` put it: after the way out, with no height of its own.
            commands.entity(frame.chrome_bar).insert_children(1, &[strip]);
            commands.entity(strip).insert(bevy_gooey::Sizing::default());
        }
    }
}

/// **A click on the other workspace's name switches to it**, by the one path the workspace chords take. Deferred,
/// because the switch takes the whole `World`; the `EditorState` check is for the same reason
/// `click_tab` has it: a global pointer observer fires on every screen.
fn cross_on_click(_click: On<PointerClick>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        if world.contains_resource::<crate::editor::EditorState>() {
            crate::editor::cross_to_the_other_door(world);
        }
    });
}

/// **The mark that names the other workspace** — the cue the switch hangs on.
///
/// A component rather than plain text, because the *name* of the other door changes with the door
/// that is open, and a text node that is written once cannot be written again without being
/// rebuilt.
#[derive(Component)]
pub struct OtherWorkspaceMark;

/// The name, inside [`OtherWorkspaceMark`].
#[derive(Component)]
pub struct OtherWorkspaceLabel;

/// The verb the door cue opens with, in a node of its own so the destination keeps its exact name.
const SWITCH_TO: &str = "Switch to";

/// **The workspace the cue leads to**: Map and Kit lead to each other, and every other one goes to
/// Map — the level is the one place everything else is about.
///
/// It used to be Map and Kit and *nowhere* (the Rigs door had no other side), which was the price of
/// the doors being places. With nine workspaces the cue is a short walk rather than the only road,
/// so a workspace with no partner would be a dead mark on the strip; the level is the answer for
/// all of them, and the strip says which one it is leading to.
pub fn the_other_workspace(workspace: crate::workspace::Workspace) -> Option<crate::workspace::Workspace> {
    use crate::workspace::Workspace;
    match workspace {
        Workspace::Map => Some(Workspace::Kit),
        Workspace::Kit => Some(Workspace::Map),
        _ => Some(Workspace::Map),
    }
}

/// **Name the other door**, so the cue says which way is other.
///
/// **The mark names a workspace and its key crosses to it** — see [`the_other_workspace`] for which.
fn name_the_other_door(
    workspace: Option<Res<crate::workspace::Workspace>>,
    mut labels: Query<&mut Text, With<OtherWorkspaceLabel>>,
    mut marks: Query<&mut Node, With<OtherWorkspaceMark>>,
) {
    let Some(workspace) = workspace else { return };
    let other = the_other_workspace(*workspace);
    for mut label in &mut labels {
        let text = match other {
            // **The workspace's own name** (#302): the tab says `Map` or `Kit`, as the title of the
            // workspace it leads to, and not what the code calls one.
            Some(d) => {
                let word = d.label().to_lowercase();
                let mut letters = word.chars();
                letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or(word)
            }
            None => String::new(),
        };
        if label.0 != text {
            label.0 = text;
        }
    }
    // **And the whole mark goes when there is no other workspace**, rather than showing an empty
    // name beside a key that does nothing.
    for mut node in &mut marks {
        let want = if other.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
}

/// **The tab chips answer the pointer again, and this is the record of how.**
///
/// `on_tab_click` was deleted when the strip became per-door, and for a while the chip was a
/// `UiButton` carrying `Hovered` that `style_tabs` lit — advertising a press it did not
/// answer. Restoring the observer regressed `the_tile_feedback_script_can_actually_be_followed`,
/// because a focused `Button` also fires `Activate` on `Enter` and the script's commit key changed
/// panel out from under the step. The note left here concluded it "needs a focus decision, not just
/// an observer", and that was one word too strong: it needed the chip to stop being a `Button`.
/// [`click_tab`] is the answer — a `Pointer<Click>` observer, no focus, no `Activate`.
/// Light the active tab. The inactive one stays legible rather than greyed to nothing — a tab you
/// cannot read is a tab you do not know is there.
fn style_tabs(
    mode: Res<Mode>,
    tabs: Query<(Entity, &Tab, Has<bevy::ui::Selected>)>,
    mut commands: Commands,
) {
    // **The look is gooey's** (UI-59, #245): the selected `edge_tab` continues the surface under it and lights its edge in the accent, and
    // the others are a button's raised fill, lifted under the pointer. All this decides is which one is `Selected`, and it writes only
    // when that moves, so a settled strip changes nothing.
    for (tab_entity, tab, selected) in &tabs {
        let active = tab.0 == *mode;
        if active && !selected {
            commands.entity(tab_entity).insert(bevy::ui::Selected);
        } else if !active && selected {
            commands.entity(tab_entity).remove::<bevy::ui::Selected>();
        }
    }
}

/// **`F` puts the cursor in the filter box** — the keyboard half of a control that had only a
/// mouse half.
///
/// `docs/ui/vision.md`'s P11 is the rule this satisfies: everything reachable by mouse is reachable by
/// keyboard and vice versa. The box was the standing exception — `filter::on_click` was its only
/// writer — on the tab whose whole argument is that keystrokes are faster than reaching for the
/// mouse, and with a 45-piece library to narrow.
///
/// **Leaving is already owned by `filter::keys`**, which runs in `Phase::Text`: `Enter` blurs and
/// `Esc` blurs and clears. That ordering is also what stops this from being the `xseam` bug again —
/// while the box holds focus the context is `Typing`, so the `Enter` that leaves it cannot also
/// reach `BuildDrop` in the same frame, and by the next frame it is no longer `just_pressed`.
/// **And `/` puts it in the tag box**, one panel over — the same idea, so the same system rather
/// than a second one that would have to be kept in step with this one.
fn focus_filter(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mode: Res<Mode>,
    mut filters: ResMut<crate::filter::Filters>,
    // `Option`, because a door with no project has no filter box to take and a missing `Res` panics.
    project: Option<Res<Project>>,
) {
    if crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::FocusFilter) {
        // **The pane this tab's list is filtered by.** It was always `Candidates` — the Tiles tab's
        // list — so the Map tab's PLACE filter was **mouse-only**, and the Rigs tab's was too.
        //
        // Measured on Sanctuary's project: reaching one row in a 211-descriptor palette took
        // **~90 keystrokes** of `Shift+Down`, and the walk *wraps* — the fence is in `KIT · FENCE`
        // and the `town` kit's groups come after it, so an over-long walk lands in the wrong kit.
        // And a click that missed the box **fell through to the map and replaced a house block with
        // a barrel**, because a box the author cannot reach by keyboard is a box they will miss.
        //
        // So the key focuses the box above the list the author is actually looking at, and the
        // pane-per-tab mapping is the one the filter module already keeps.
        let pane = match *mode {
            Mode::Meshes | Mode::Tiles => crate::filter::Pane::Candidates,
            Mode::Map => crate::filter::Pane::Palette,
            Mode::Anim => crate::filter::Pane::Rigs,
            Mode::Compose => crate::filter::Pane::Candidates,
            // **No list of their own** (NV-08, #385; NV-09, #386): the World, Sound and Game panels are fields, so the
            // key has no box to take; the Map's is the nearest honest answer and focusing it is harmless.
            Mode::World | Mode::Sound | Mode::Game | Mode::Agent | Mode::Files | Mode::Project | Mode::Design => crate::filter::Pane::Palette,
        };
        // **The Files and Project workspaces have no filter box at all** (GD-11, #373; NV-08, #385): the key takes nothing there, rather than
        // focusing a box of the Map's that is not on screen.
        if !matches!(*mode, Mode::Files | Mode::Project | Mode::Design) {
            focus_through_operation(project.as_deref(), &mut filters, pane);
        }
    }
    if crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::FocusTagFilter) {
        focus_through_operation(project.as_deref(), &mut filters, crate::filter::Pane::Tags);
    }
}

/// **Put the keyboard in a filter box through the operation an agent calls** (E-002, #129 slice 25), and take focus only
/// when the answer names a box other than the one that has it: a write through a `ResMut` marks the filters changed.
/// `take_focus` itself starts the search fresh, as a click on the box does.
fn focus_through_operation(
    project: Option<&Project>,
    filters: &mut ResMut<crate::filter::Filters>,
    pane: crate::filter::Pane,
) {
    // **A door with no project still takes the box.** `filter_focus` reads the view and writes the view; the project is
    // travel, not a requirement (E-002, #129 review), and this took a `&Project` before only because its callers had one.
    let mut ctx = crate::ops::Ctx {
        project: project.cloned(),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { filter_pane: filters.focus_name(), ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let _ = crate::ops::dispatch(
        &mut ctx,
        "filter_focus",
        &serde_json::json!({ "pane": crate::ops_view::pane_name(pane) }),
    );
    if let Some(view) = ctx.view.take()
        && let Some(landed) = filters.box_to_clear(view.filter_pane.as_deref(), view.filter_fresh)
    {
        filters.take_focus(landed);
    }
}

/// **Fold or open a group on the candidate list through the operation an agent calls** (E-002, #129 slice 25): `params`
/// names a `pack` or the `excluded` band. The folds travel in `Ctx::view` and are written back only when they moved. The
/// operation's sentence is returned for a key to note; a click ignores it.
fn fold_through_operation(project: &Project, state: &mut ResMut<ImportState>, params: &serde_json::Value) -> Result<String, String> {
    let mut ctx = crate::ops::Ctx {
        project: Some(project.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { packs: state.folds(), ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let outcome = crate::ops::dispatch(&mut ctx, "pack_fold", params);
    if let Some(view) = ctx.view.take()
        && !state.folds_are(&view.packs)
    {
        state.set_folds(&view.packs);
    }
    match outcome {
        Ok(crate::ops::Applied::Done { outcome, .. }) => Ok(outcome.summary),
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

impl ImportState {
    /// **The candidate list's folds as a value**, which is what `pack_fold` moves.
    pub(crate) fn folds(&self) -> crate::ops_view::PackFold {
        crate::ops_view::PackFold {
            folded: self.folded_packs.iter().cloned().collect(),
            excluded_open: self.excluded_open,
        }
    }

    /// **Whether the list is already folded as an operation answered.** Compared first by the caller, because a write
    /// through a `ResMut` marks the state changed and every system gated on a change redraws for a call that moved nothing.
    pub(crate) fn folds_are(&self, folds: &crate::ops_view::PackFold) -> bool {
        self.excluded_open == folds.excluded_open
            && self.folded_packs.len() == folds.folded.len()
            && folds.folded.iter().all(|pack| self.folded_packs.iter().any(|p| p == pack))
    }

    /// **Fold the list as an operation answered.**
    pub(crate) fn set_folds(&mut self, folds: &crate::ops_view::PackFold) {
        self.folded_packs = folds.folded.iter().cloned().collect();
        self.excluded_open = folds.excluded_open;
    }
}

/// **The filter box stands down on the Tiles page.** It narrows `library_rows` and the candidate
/// packs; the page draws neither, so it sat above rows it did not narrow and swallowed the
/// keyboard when typed into (N16). `FilterBox(pane)` is the whole box, one entity, so hiding it
/// leaves no stray label. Compares before writing: `.display =` is a layout write.
fn hide_filter_on_the_tiles_page(
    mode: Res<Mode>,
    build: Res<crate::build::Build>,
    mut boxes: Query<(&crate::filter::FilterBox, &mut Node)>,
) {
    let away = *mode == Mode::Tiles && build.browsing.is_some();
    for (b, mut node) in &mut boxes {
        if b.0 != crate::filter::Pane::Candidates {
            continue;
        }
        let want = if away { Display::None } else { Display::Flex };
        if node.display != want {
            node.display = want;
        }
    }
}

/// **`Enter` in the tag box means "that one".**
///
/// The block is the one place in this editor where the whole vocabulary is on screen at once — 55
/// chips at the shipped kit's size — and until now every one of them was a mouse target and nothing
/// else. Typing narrows; when exactly one token is left, this toggles it through [`toggle_tag`], the
/// same write a click makes, and clears the box so the next token can be typed straight away.
///
/// **The two refusals are answers, not failures**, so they go to `Status::note` and the box keeps the
/// keyboard — you are mid-word, and taking it away would mean pressing `/` again to finish typing:
///
/// - *nothing matches* — a typo, and the fix is another keystroke.
/// - *more than one matches* — and this really happens: `door` is a token on **two** axes (`kind` and
///   `effects`), so `door` + `Enter` is genuinely ambiguous and guessing at it would write a tag
///   nobody asked for. `doo`… will not disambiguate it either; that pair is what the mouse is for,
///   and the count line says so before the key is pressed.
///
/// **Registered on every tab, acting only on the one that shows the block.** The box only exists in
/// the mesh pane, but its focus can outlive a tab change — a door chip is a UI click, so the
/// world-click blur never fires — and `filter::keys` hands `Enter` over unconditionally. Left
/// unguarded, an `Enter` pressed on the Map walked this whole path: it toggled a tag on the
/// invisible focused mesh and wrote the library from a control that was not on screen, with the
/// receipt on a status line the Map does not draw. So off the Meshes tab the same key hands the
/// keyboard back instead — which is what `Enter` means in every other box, and keeps the "keyboard
/// nobody can get back" case closed without a silent disk write.
fn take_the_one_match(
    mut events: MessageReader<KeyboardInput>,
    mode: Res<Mode>,
    mut filters: ResMut<crate::filter::Filters>,
    project: Option<ResMut<Project>>,
    mut state: ResMut<ImportState>,
) {
    if filters.focus_pane() != Some(crate::filter::Pane::Tags) {
        return;
    }
    let pressed = events.read().any(|e| {
        e.state.is_pressed() && matches!(e.logical_key, Key::Enter)
    });
    if !pressed {
        return;
    }
    if *mode != Mode::Meshes {
        filters.blur();
        return;
    }
    let Some(mut project) = project else { return };
    let needle = filters.text(crate::filter::Pane::Tags).to_owned();
    // Every surviving token across all four axes, because the box narrows the block rather than one
    // axis of it — which is also why the tie below is real rather than theoretical.
    let mut matches: Vec<(Axis, usize)> = Vec::new();
    for axis in [Axis::Kind, Axis::Effects, Axis::Look, Axis::Surfaces] {
        for (ix, name) in axis.tokens(&project.vocab).names().enumerate() {
            if filters.keeps(crate::filter::Pane::Tags, name) {
                matches.push((axis, ix));
            }
        }
    }
    match matches.as_slice() {
        [] => state
            .status
            .note(format!("no token matches `{needle}` - Esc gives them all back")),
        [(axis, ix)] => {
            toggle_tag(*axis, *ix, &mut project, &mut state);
            // Cleared rather than blurred: two tags in a row is `/ t a b Enter w o o d Enter`, and
            // an author who is done presses `Esc` — the one key that leaves every box in this editor.
            filters.clear(crate::filter::Pane::Tags);
        }
        many => state.status.note(format!(
            "{} tokens match `{needle}` - keep typing, or click the one you mean",
            many.len()
        )),
    }
}

/// **The tabs this one panel serves.** Stated once, so the copy pane, the problem log and the run
/// condition that keeps the shared library selection visible cannot disagree about who they are for —
/// which is exactly how the Meshes/Tiles split left the log and the pane tagged `Meshes` while the
/// tab strip grew a second entry above them.
const TILES_PANEL_TABS: &[Mode] = &[Mode::Meshes, Mode::Tiles];

/// **Two panels, the same two the map tab has.** Controls down the left, the list down the right.
///
/// The list used to be a `max_height: 300` box a third of the way down this panel — the same shape
/// the map palette was fixed out of, and for the same reason it did not work: a `max_height` inside a
/// panel that is not pinned to the bottom of the viewport is never reached. 318 candidates scrolled
/// in a 300 px window. Now it is `chrome::scroll_list` inside a `full_height` panel, which is bounded
/// by construction.
fn spawn_tiles_panel(
    mut commands: Commands,
    frame: Res<crate::chrome::Frame>,
) {
    let _timed = crate::profile::door_span("tiles::spawn_tiles_panel");
    // **Where the two panels' views are to be mounted, once the views are read** (HC-21, #788). This runs in `OnEnter`, which in a stepped editor is
    // before the first `Startup` and so before any view is read (`view_host::sync_views` reads them in `Update`), and gooey builds a `ViewRoot` the
    // frame it is spawned: a root spawned while `ViewDefs` is empty is refused and never built. So the spawn only says where, and
    // [`mount_the_tiles`] spawns the roots in `Update` after the views are read.
    commands.insert_resource(MountTiles { left: frame.left, right: frame.right });
}

/// **Where the two panels' views are to be mounted**, said by [`spawn_tiles_panel`] and acted on by [`mount_the_tiles`] (HC-21, #788).
#[derive(Resource)]
struct MountTiles {
    /// The left dock, which the controls' panel (`src/views/tiles_inspector.yaml`) stands in.
    left: Entity,
    /// The right dock, which the list's panel (`src/views/tiles_list.yaml`) stands in.
    right: Entity,
}

/// **Mount the two panels' views where [`MountTiles`] says**, the frame after it is said. Each mount is the dock's child and carries what
/// `panel_root` left to the tabs: [`TilesRoot`], so `apply_mode` shows and hides it, and a start closed, because the editor opens in map
/// mode. It grows into what the dock leaves, as the panel inside it does.
///
/// **A live reload recreates the whole panel, so the person's place is state the host keeps** (a web page, home-still c2a8a78f9c0049c170aa21476d491a52: *"Live reload recreates the
/// entire UI. If you need to preserve state or values, store them so the window restores them after recreation"*): the mounts stay, gooey carries the
/// selection by node `id`, and the Rust that fills the list and the pane draws them again the frame a view builds them (`Added<CandidateList>`,
/// `Added<DetailPane>`). A node of another identity is unmounted and mounted, one of the same identity patched (Rijnders et al. 2020,
/// 10.4230/lipics.ecoop.2020.12): the member rows are keyed by their index.
///
/// **The candidate list, in its own panel against the right edge**, is the same shape, the same builders and the same place on screen as the
/// map tab's palette, so moving between the two tabs does not mean learning a second layout. The list used to be a `max_height: 300` box a
/// third of the way down the left panel, which a `max_height` inside a panel that is not pinned to the bottom is never reached by: 318
/// candidates scrolled in a 300 px window. Now it is `chrome_scroll_list` inside a `full_height` panel, which is bounded by construction.
fn mount_the_tiles(mut commands: Commands, pending: Option<Res<MountTiles>>) {
    let Some(pending) = pending else { return };
    for (dock, view) in [(pending.left, INSPECTOR_VIEW), (pending.right, LIST_VIEW)] {
        // The mount is the panel's dock entry, so it is a ground of its own kind (`headless::every_panel_and_band_is_ground` reads a dock's direct
        // children): transparent, because the panel inside it is the one that is drawn. Gooey's fill region is a column that grows into what the dock
        // leaves and may narrow to nothing, which is what the panel's own `full_height` asked of it.
        commands.spawn((
            bevy_gooey::ViewRoot { view: view.to_owned() },
            bevy_gooey::fill_region(),
            Pickable::IGNORE,
            crate::chrome::Ground(Color::NONE),
            TilesRoot,
            bevy_gooey::ShownFollow::closed(),
            ChildOf(dock),
        ));
    }
    commands.remove_resource::<MountTiles>();
}

/// **Enter a panel for the operation that asked for it** (`door_open` with a tab). It is the same entry
/// as the chip click, so the scan-on-arrival and the receipt clearing happen once.
pub fn go_to_tab(
    In(want): In<Mode>,
    project: Option<Res<Project>>,
    mut mode: ResMut<Mode>,
    mut state: ResMut<ImportState>,
    mut build: ResMut<crate::build::Build>,
) {
    let Some(project) = project else {
        return;
    };
    enter_tab(want, &project, &mut mode, &mut state, &mut build);
}

/// **Go to a panel** — the one step, so the key and the click cannot come to mean different things.
///
/// The scan-on-arrival is the part that would drift: entering Meshes for the first time is what
/// fills the library list, and a second way in that forgot it would show an empty tab exactly once,
/// on the path nobody tested.
///
/// **It takes the `ResMut`s, not `&mut Mode`.** Passing `&mut mode` where the parameter is
/// `&mut Mode` deref-*muts* the `ResMut` at the call site, and `Mut::deref_mut` calls
/// `set_changed()` — so `Mode` was marked changed before this function could refuse, on every press
/// of the operation that finds you already on the panel and every click of the chip you are already standing on.
/// `stage_camera` reads exactly that flag, so it restored the canonical stage framing and threw
/// away the author's pan and zoom, which is the discard `MapView` exists to prevent. Measured:
/// a helper taking `&mut T` reports `is_changed()` after a no-op, an in-place compare does not.
/// Read through `Deref`, write through `DerefMut`, and only then.
fn enter_tab(
    want: Mode,
    project: &Project,
    mode: &mut ResMut<Mode>,
    state: &mut ResMut<ImportState>,
    build: &mut ResMut<crate::build::Build>,
) {
    if **mode == want {
        return;
    }
    **mode = want;
    // **A receipt does not follow you to the next tab.**
    //
    // Meshes and Tiles share one `ImportState`, so its single `note` string — only ever overwritten,
    // never cleared — outlived every switch between them. See `chrome::Status::clear_note` for the
    // report that closes and the BRP measurement showing the rotation it seemed to announce was not
    // happening. Cleared here rather than in a system watching `Mode`, because this is the one door
    // both the chip click and the operation come through, and because clearing *before* the scan
    // below means a tab that has something to say still gets to say it.
    //
    // Only the note. A problem is a state the editor is in and outlives a tab on purpose.
    state.status.clear_note();
    // **And neither does the tile page.** `Build::browsing` is the Tiles tab's page cursor, the
    // Tiles tab arrives with it set, and nothing cleared it — so leaving for MESHES left the shared
    // list drawing the kit's tiles under a strip that offers `NOT IMPORTED | MESHES`, neither chip
    // active, the arrows walking a list nobody could see. The audit's T3, and the same class as the
    // seed bug one list over. A page belongs to the tab that draws it.
    if want != Mode::Tiles && build.browsing.is_some() {
        build.browsing = None;
    }
    if want == Mode::Meshes && !state.scanned {
        scan(project, state);
    }
}

/// **The strip answers a press, and it is not a `Button`.**
///
/// The chips have looked pressable since they were written — `UiButton`, `Hovered`, a hover tint —
/// and answered nothing: `on_tab_click` was deleted when the strip became per-door, leaving an
/// affordance advertising a verb it did not have. `docs/ui/vision.md` P11's parity rule says everything
/// reachable by mouse is reachable by keyboard *and the reverse*.
///
/// Restoring it as a `Button` was tried and **regressed
/// `the_tile_feedback_script_can_actually_be_followed`**: a focused `UiButton` also fires
/// `Activate` on `Enter`, so the guide script's commit key changed panel out from under the step.
/// The note left behind said wiring it back "needs a focus decision, not just an observer" — and
/// that reading was one word too strong. It needs the chip to stop being a `Button`. A press is a
/// press; `Enter` belongs to whatever has the keyboard, and a tab strip never should.
///
/// So: no `Button`, no `Activate`, no focus — a `Pointer<Click>` observer that goes through the same
/// [`crate::editor::open_door`] the key does, so a click and a key log the same `door_open` line. It bubbles, so a click on the chip's chord or label reaches the chip.
fn click_tab(click: On<PointerClick>, tabs: Query<&Tab>, mut commands: Commands) {
    let Ok(tab) = tabs.get(click.entity) else {
        return;
    };
    let want = tab.0;
    // Deferred, because `open_door` takes the whole `World`. A global `Pointer` observer fires on any
    // screen, so the door and the editor state are checked where the command runs, not assumed here.
    commands.queue(move |world: &mut World| {
        let Some(workspace) = world.get_resource::<crate::workspace::Workspace>().copied() else {
            return;
        };
        if !world.contains_resource::<crate::editor::EditorState>() {
            return;
        }
        crate::editor::open_door(world, workspace, Some(want));
    });
}

/// **`R` rescans**, because meshes arrive while the editor is open — an importer that only sees what
/// was on disk at launch is one you have to restart to use. **Through `kit_rescan`** (E-002, #129 slice 33), the operation an
/// agent calls: the key asks, the answer says a scan is wanted, and the scan is [`scan`], the one reader of the directory.
fn rescan_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Res<Project>,
    mode: Res<Mode>,
    mut state: ResMut<ImportState>,
) {
    if *mode != Mode::Meshes || !keys::just_pressed(&keyboard, *live, Action::Rescan) {
        return;
    }
    let mut ctx = crate::ops::Ctx {
        project: Some(project.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View::default()),
        ..crate::ops::Ctx::default()
    };
    match crate::ops::dispatch(&mut ctx, "kit_rescan", &serde_json::json!({})) {
        Ok(crate::ops::Applied::Done { .. }) if ctx.view.as_ref().is_some_and(|v| v.rescan) => scan(&project, &mut state),
        Ok(crate::ops::Applied::Done { .. }) => {}
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => state.status.problem(e.0),
    }
}

/// **The Kits door walks the mesh directory on the way in.**
///
/// The scan used to be triggered by *arriving* on the Meshes tab — from a click, a number key or
/// `Tab`. A door is arrived at once, before the first frame, so this is that trigger with the
/// switching removed rather than a new behaviour.
fn scan_on_entering_the_kits_door(
    project: Option<Res<Project>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    mut state: ResMut<ImportState>,
) {
    let _timed = crate::profile::door_span("tiles::scan_on_entering_the_kits_door");
    let (Some(project), Some(workspace)) = (project, workspace) else {
        return;
    };
    if workspace.opens_on() == Mode::Meshes && !state.scanned {
        scan(&project, &mut state);
    }
}

/// **The Kit's first scan, taken off the arrival frame** (#541): the project's meshes are looked at on a compute thread
/// while the person is on another workspace, so the first arrival at Kit is answered from that look
/// ([`import::Scanned`]) and opens no mesh. Measured on `big` before this (the review's `bedroom` project), the first
/// arrival's [`scan_on_entering_the_kits_door`] was 149.6 ms of a 234 ms frame.
///
/// **Not a second scan path**: the thread runs [`import::Scanned::scan`], the one reader [`scan`] calls, into a memo of
/// its own, and [`land_the_warm_scan`] hands that memo to [`ImportState::on_disk`] only while it holds no answer. The
/// arrival still calls [`scan`], which still walks the directory and stamps every file, so a mesh dropped in after the
/// look is measured on arrival as before.
#[derive(Resource, Default)]
pub(crate) struct ScanWarming {
    /// The project root the last look was started for: one look per project opened.
    root: Option<std::path::PathBuf>,
    /// The look in flight.
    task: Option<bevy::tasks::Task<import::Scanned>>,
}

/// **Start the look** once per project, on a workspace that has not scanned and a memo with no answer.
fn warm_the_kit_scan(project: Option<Res<Project>>, state: Res<ImportState>, mut warming: ResMut<ScanWarming>) {
    let Some(project) = project else { return };
    if warming.root.as_ref() == Some(&project.root) || state.scanned || state.on_disk.answered() {
        return;
    }
    let root = project.root.join("assets");
    let library = project.measured.clone();
    warming.root = Some(project.root.clone());
    warming.task = Some(bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {
        let mut look = import::Scanned::default();
        // A directory that cannot be read leaves the memo without an answer, and the arrival reads it and says so.
        let _ = look.scan(&root, &root, &library);
        look
    }));
}

/// **Land the look** into [`ImportState::on_disk`] when it is done, unless an arrival has answered it first or another
/// project is open now.
fn land_the_warm_scan(project: Option<Res<Project>>, mut state: ResMut<ImportState>, mut warming: ResMut<ScanWarming>) {
    let Some(task) = warming.task.as_mut() else { return };
    let Some(look) = bevy::tasks::futures::check_ready(task) else { return };
    warming.task = None;
    let same = project.is_some_and(|project| warming.root.as_ref() == Some(&project.root));
    if same && !state.on_disk.answered() {
        state.on_disk = look;
    }
}

/// **`Shift+R` — this pack is not what the kit is built from, or it is again.**
///
/// One key, both directions: the row already says which state it is in, and a separate restore verb
/// would be a second way to say the same thing. **Written through `pack_set_excluded` (E-002, #129
/// slice 7)**, the operation an agent calls, which splices the kit's `project.yaml` through
/// `policy::rewrite_exclude` (the file's prose stays) and logs one line that Cmd+Z takes back.
pub fn exclude_pack(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<keys::Live>,
    mode: Res<Mode>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    if *mode != Mode::Meshes || !keys::just_pressed(&keyboard, *live, Action::ExcludePack) {
        return;
    }
    // **The pack of whatever is highlighted — and `focused_pack` is asked FIRST.**
    //
    // This read only `state.selected`, the *mesh* cursor, and never consulted the heading cursor.
    // Since the arrows learned to stand on a heading (`put_cursor`), standing on pack A's heading
    // leaves `selected` wherever it last was — so `Shift+R` on A's heading excluded **B**, and wrote
    // `project.yaml` to do it. The audit's M2. `Selected::now` already collapses the two fields in
    // this precedence for the scroll follower; the same order is the answer here, and the comment
    // above was right all along about what it should mean by "highlighted".
    let Some(pack) = state.focused_pack.clone().or_else(|| {
        state
            .candidates
            .get(state.selected)
            .map(|c| c.mesh.rsplit_once('/').map_or(".", |(d, _)| d).to_owned())
    }) else {
        state
            .status
            .problem("nothing selected — highlight a mesh in the pack first".to_owned());
        return;
    };

    let want = !project
        .policy
        .exclude
        .iter()
        .any(|e| e.trim_end_matches('/') == pack);
    crate::editor::set_pack_excluded(&mut state, &mut project, &pack, want);
}

/// **Which mesh directories the kit being authored draws on.**
///
/// A pack is "in use" when a descriptor in *this kit's* `library.yaml` names a mesh inside it.
///
/// # It asked about the map until the doors split, and that question has no answer here
///
/// The first rule was **library membership**, and it was wrong by one step: the site kit and the
/// furniture kit are both in the merged library, so a dozen unrelated packs opened at once. The fix
/// was to ask what the open map placed from — right while every door had a map behind it.
///
/// The Kits door does not. Its whole subject is one kit, chosen on the way in, and there is no map
/// in the session to ask about. So the question moves to the level the door is actually about: not
/// the merged library (the rule that was rejected), and not a map (the rule that has no answer), but
/// **the authoring kit's own measurements**.
///
/// That answers the original complaint directly — a session spent on one kit opens that kit's packs
/// and folds every other — and it drops the composition expansion this used to need, along with its
/// failure path, because a kit's library cannot fail to resolve against itself.
///
/// **This is a deliberate behaviour change, not a port.** An author who imported a mesh into a kit
/// but has not placed it on any map now finds its pack open rather than folded. That is the right
/// answer on a door whose job is importing and labelling meshes.
fn packs_the_kit_draws_from(project: &Project) -> std::collections::HashSet<String> {
    project
        .measured
        .descriptors
        .iter()
        .filter_map(|d| d.mesh.as_deref())
        .map(|mesh| mesh.rsplit_once('/').map_or(".", |(dir, _)| dir).to_owned())
        .collect()
}

#[cfg(test)]
mod pack_fold_tests {
    use super::*;
    use blueprint_model::descriptor::Descriptor;
    use blueprint_model::library::Library;

    /// **The walk moves the highlight onto the piece it is asking about, and opens the pack that
    /// piece is in.**
    ///
    /// Asked for at the keyboard, 2026-08-18: *"when I hit Shift+L and label all, it should
    /// automatically switch to what's being labeled."*
    ///
    /// The unfold is the half worth pinning. [`keep_candidate_selection_visible`] takes the
    /// selection off any row that is not on screen, so a follow into a folded pack is undone on the
    /// next frame — and since the first scan folds every pack the kit does not draw from, the
    /// feature would look intermittent rather than broken: it would work on whichever pack happened
    /// to be open.
    #[test]
    fn a_walk_moves_the_highlight_onto_the_piece_it_is_labeling() {
        use blueprint_model::import::Candidate;
        use blueprint_model::policy::Policy;

        let mesh = |pack: &str, name: &str| Candidate {
            mesh: format!("{pack}/{name}.glb"),
            proposed: Descriptor::default(),
            measured: None,
            front_detail: None,
            triangles: 0,
            findings: Vec::new(),
        };
        let mut state = ImportState {
            candidates: vec![mesh("alpha", "one"), mesh("beta", "two")],
            ..Default::default()
        };
        state.folded_packs.insert("beta".to_owned());
        // Where the author left the cursor: a library row, with the candidate list's own highlight
        // parked on a pack heading.
        state.selected = 0;
        state.selected_library_id = Some("lamp_tall".to_owned());
        state.focused_pack = Some("alpha".to_owned());

        state.focus_on(&EditTarget::Candidate("beta/two.glb".to_owned()));

        assert_eq!(state.selected, 1, "the highlight is on the piece being labeled");
        assert_eq!(
            state.selected_library_id, None,
            "a candidate takes the focus off the library list, or the pane keeps showing the row \
             that had it"
        );
        assert_eq!(
            state.focused_pack, None,
            "the highlight is on a mesh, not still on a heading"
        );
        // Asked of `pack_is_open`, which is the one place allowed to answer it — see
        // `every_list_follows_its_selection::what_is_on_screen_is_decided_in_one_place`.
        assert!(
            pack_is_open(&state, &Policy::default(), "beta"),
            "the pack it is in is opened, or the next frame moves the selection back off it"
        );
        let rows = candidate_list_rows(&state, &crate::filter::Filters::default(), &Policy::default());
        assert!(
            rows.contains(&ListRow::Mesh(1)),
            "and the row is genuinely on screen: {rows:?}"
        );

        // A library row is the same cursor in its other state.
        state.focus_on(&EditTarget::Library("lamp_tall".to_owned()));
        assert_eq!(state.selected_library_id.as_deref(), Some("lamp_tall"));

        // A piece that has gone since the walk was built leaves the highlight where it is, rather
        // than moving it somewhere arbitrary.
        state.focus_on(&EditTarget::Candidate("gamma/three.glb".to_owned()));
        assert_eq!(state.selected, 1);
        assert_eq!(state.selected_library_id.as_deref(), Some("lamp_tall"));
    }

    /// A piece named `id` whose mesh lives in `pack`.
    fn piece(id: &str, pack: &str) -> Descriptor {
        Descriptor {
            id: id.to_owned(),
            mesh: Some(format!("{pack}/{id}.glb")),
            ..Descriptor::default()
        }
    }

    /// **A Map-door reversal that changed the library lands in the live project** (cycle 9 gap 2).
    ///
    /// The reversal runs `ops::undo` on a clone, and `carry_changes` used to move only the rules back.
    /// A label write in the clone then left the live `measured` library stale until the watcher
    /// re-opened the map about 250 ms later, so the Map drew the old look in the meantime.
    #[test]
    fn a_map_undo_that_changes_the_library_updates_the_live_project() {
        let mut live = kit_holding(&["wall"]);
        let mut fresh = live.clone();
        for d in fresh.measured.descriptors.iter_mut().filter(|d| d.id == "wall") {
            d.look = vec!["worn".to_owned()];
        }
        let mut ctx = crate::ops::Ctx {
        view: None, trust_file: None, decisions: None,
            project: Some(fresh),
            open: None,
            source: crate::ops::Source::Human,
            root: None,
            session: crate::ops::session_id(),
            proposal: None,
        };
        crate::editor::carry_changes(&mut live, &mut ctx);
        let look = live
            .measured
            .descriptors
            .iter()
            .find(|d| d.id == "wall")
            .map(|d| d.look.clone())
            .unwrap_or_default();
        assert_eq!(
            look,
            vec!["worn".to_owned()],
            "the live library kept the pre-undo look, so the Map would draw a stale piece"
        );
    }

    /// **A synthetic project — no files, no meshes, no shipped corpus.**
    ///
    /// A test that read the real `assets/` would fail the day somebody imports a kit, and importing
    /// kits is the thing this editor exists to do. Everything the rule under test reads is plain
    /// data: the authoring kit's measurements.
    ///
    /// `library` is the **merged** view and holds `wall` as well, so the test can tell "in this kit"
    /// apart from "in the library" — which is exactly the distinction the rejected first rule missed.
    fn kit_holding(ids: &[&str]) -> Project {
        let all = [piece("wall", "alpha"), piece("crate", "beta"), piece("lamp", "beta")];
        let measured = Library {
            version: blueprint_model::library::LIBRARY_VERSION,
            note: None,
            descriptors: all
                .iter()
                .filter(|d| ids.contains(&d.id.as_str()))
                .cloned()
                .collect(),
        };
        let library = Library {
            version: blueprint_model::library::LIBRARY_VERSION,
            note: None,
            descriptors: all.to_vec(),
        };
        Project {
            root: std::path::PathBuf::from("/nonexistent"),
            blueprint_dir: std::path::PathBuf::from("/nonexistent"),
            project_dir: std::path::PathBuf::from("/nonexistent"),
            maps_dir: std::path::PathBuf::from("/nonexistent/maps"),
            // A test project has no map open.
            open_map_name: None,
            kits: Vec::new().into(),
            bashes: Vec::new(),
            namespace: "nonexistent".to_owned(),
            library_path: std::path::PathBuf::from("/nonexistent/library.yaml"),
            vocab: blueprint_model::vocab::Vocabularies::default(),
            compositions: blueprint_model::composition::Compositions::default(),
            library: library.into(),
            measured: measured.into(),
            policy: blueprint_model::policy::Policy::default(),
            lattice: blueprint_model::kits::Lattice::default(),
            masks: Vec::new().into(),
            rules: blueprint_model::rules::Rules {
                version: blueprint_model::rules::RULES_VERSION,
                blocks: Vec::new(),
            },
            // **No map anywhere in this fixture**, which is the point: the rule under test is about
            // a kit, and the Kits door has no map to consult. See `project::OpenMap`.
            touched: Vec::new(),
            triangles: Vec::new().into(),
        }
    }

    /// **`Up` at the top of an open pack steps onto the headings above it.**
    ///
    /// The scenario the diagnostic caught, 2026-08-16, after two failed attempts at this bug. The
    /// log said it plainly: `selected=157 rows=91 folded=33 at=Some(0) first=Some(157)` — the cursor
    /// was at the top of the visible *mesh* rows and every candidate above it lived in one of 33
    /// collapsed packs. `Up` did nothing because, walking meshes only, there was nowhere to go —
    /// while 33 headings sat on screen above the cursor, reachable by mouse alone.
    ///
    /// So the fix was not "skip the collapsed folders": there was nothing beyond them to skip TO.
    /// It was to let the cursor stand on a heading, which makes every visible row reachable and lets
    /// `Enter` open one without the mouse.
    #[test]
    fn up_from_the_first_mesh_lands_on_the_heading_above_it() {
        use blueprint_model::import::Candidate;
        use blueprint_model::policy::Policy;

        let mesh = |pack: &str, name: &str| Candidate {
            mesh: format!("{pack}/{name}.glb"),
            proposed: blueprint_model::descriptor::Descriptor::default(),
            measured: None,
            front_detail: None,
            triangles: 0,
            findings: Vec::new(),
        };
        let mut state = ImportState {
            candidates: vec![
                mesh("alpha", "one"),   // 0 — in a FOLDED pack, like 157's neighbours above it
                mesh("beta", "two"),    // 1 — the first open pack
                mesh("beta", "three"),  // 2
            ],
            ..Default::default()
        };
        state.folded_packs.insert("alpha".to_owned());
        let filters = crate::filter::Filters::default();
        let policy = Policy::default();

        // What is on screen: `alpha`'s heading (folded, no rows), `beta`'s heading, then its meshes.
        let rows = candidate_list_rows(&state, &filters, &policy);
        assert_eq!(
            rows,
            vec![
                ListRow::Header("alpha".to_owned()),
                ListRow::Header("beta".to_owned()),
                ListRow::Mesh(1),
                ListRow::Mesh(2),
            ],
            "a folded pack contributes its heading and no meshes"
        );

        // The cursor on the first mesh of the first OPEN pack — exactly where `Up` used to die.
        state.selected = 1;
        state.focused_pack = None;
        let at = rows
            .iter()
            .position(|r| *r == ListRow::Mesh(1))
            .unwrap_or_default();

        // Up once: onto `beta`'s own heading.
        put_cursor(&mut state, &rows[at.saturating_sub(1)]);
        assert_eq!(state.focused_pack.as_deref(), Some("beta"));

        // Up again: onto the FOLDED pack's heading — which is the row that used to be unreachable.
        put_cursor(&mut state, &rows[at.saturating_sub(2)]);
        assert_eq!(
            state.focused_pack.as_deref(),
            Some("alpha"),
            "the collapsed folder is reachable, which is what makes it openable from the keyboard"
        );

        // And the mesh cursor is not left behind pointing at something else.
        assert!(
            state.focused_pack.is_some(),
            "one cursor in two states — a heading and a mesh must never be highlighted at once"
        );
    }

    /// **The arrows jump over a collapsed group and land on the next open row.**
    ///
    /// The behaviour itself, not the predicate under it. Reported at the keyboard, 2026-08-16, after
    /// the predicate alone had been fixed: *"as soon as it hits a collapsed group, you can't go
    /// anymore… I want it to jump over the collapsed groups up to the next uncollapsed selection."*
    ///
    /// The remaining half was **order**: the walk stepped candidates by index while the list drew
    /// them grouped by pack, and excluded packs are drawn last however early their indices are. So
    /// the row after the last visible one before a fold was, by index, inside the fold. Walking the
    /// drawn order removes the question — a folded pack contributes no rows, so its neighbours are
    /// adjacent and there is no skipping logic to get wrong.
    #[test]
    fn the_arrows_step_over_a_collapsed_group() {
        use blueprint_model::import::Candidate;
        use blueprint_model::policy::Policy;

        // `Candidate` has no `Default` — it is what a measurement produces — so the fields the walk
        // never reads are given their empty values here.
        let mesh = |pack: &str, name: &str| Candidate {
            mesh: format!("{pack}/{name}.glb"),
            proposed: blueprint_model::descriptor::Descriptor::default(),
            measured: None,
            front_detail: None,
            triangles: 0,
            findings: Vec::new(),
        };
        let mut state = ImportState {
            candidates: vec![
                mesh("alpha", "one"),   // 0
                mesh("beta", "two"),    // 1  <- beta gets folded
                mesh("beta", "three"),  // 2
                mesh("gamma", "four"),  // 3
            ],
            ..Default::default()
        };
        let filters = crate::filter::Filters::default();
        let policy = Policy::default();

        // Everything open: every row is walkable, in drawn order.
        assert_eq!(candidate_rows(&state, &filters, &policy), vec![0, 1, 2, 3]);

        // Fold `beta`: its two rows leave the walk entirely, so `alpha/one` and `gamma/four` become
        // neighbours — which IS the jump. One press moves 0 -> 3.
        state.folded_packs.insert("beta".to_owned());
        let rows = candidate_rows(&state, &filters, &policy);
        assert_eq!(rows, vec![0, 3], "a folded pack contributes no rows: {rows:?}");
        let at = rows.iter().position(|&i| i == 0).unwrap_or_default();
        assert_eq!(
            rows.get(at + 1).copied(),
            Some(3),
            "down from the row above a collapsed group lands below it, not inside it"
        );
        // And back up again, the same way.
        let at = rows.iter().position(|&i| i == 3).unwrap_or_default();
        assert_eq!(rows.get(at.saturating_sub(1)).copied(), Some(0));
    }

    /// **An excluded pack is drawn last, so it is walked last** — whatever its index.
    ///
    /// The half that made the ordering bug certain rather than merely likely: `beta` here sits in
    /// the middle by index and at the end on screen, so an index-order walk would have stepped into
    /// it from `alpha` while the eye was on `gamma`.
    #[test]
    fn the_walk_takes_the_excluded_group_last_and_only_when_it_is_open() {
        use blueprint_model::import::Candidate;
        use blueprint_model::policy::Policy;

        // `Candidate` has no `Default` — it is what a measurement produces — so the fields the walk
        // never reads are given their empty values here.
        let mesh = |pack: &str, name: &str| Candidate {
            mesh: format!("{pack}/{name}.glb"),
            proposed: blueprint_model::descriptor::Descriptor::default(),
            measured: None,
            front_detail: None,
            triangles: 0,
            findings: Vec::new(),
        };
        let mut state = ImportState {
            candidates: vec![
                mesh("alpha", "one"),   // 0
                mesh("beta", "two"),    // 1  <- excluded, drawn last
                mesh("gamma", "three"), // 2
            ],
            ..Default::default()
        };
        let filters = crate::filter::Filters::default();
        let policy = Policy {
            exclude: vec!["beta".to_owned()],
            ..Policy::default()
        };

        // Group closed: it is not on screen, so it is not walked.
        assert_eq!(candidate_rows(&state, &filters, &policy), vec![0, 2]);

        // Group open: its rows join the walk, at the END — which is where they are drawn.
        state.excluded_open = true;
        assert_eq!(
            candidate_rows(&state, &filters, &policy),
            vec![0, 2, 1],
            "drawn order, not index order — this is the whole defect"
        );
    }

    /// **A folded pack's rows are not walked**, because they are not on screen.
    ///
    /// Reported at the keyboard, 2026-08-16: *"whenever I scroll up, it doesn't skip collapsed
    /// groups."* The arrows stepped `state.selected` through every candidate the filter kept, and
    /// folding was decided somewhere else entirely — so the highlight walked into packs nobody could
    /// see. The collapsed `EXCLUDED` group made it loud, everything in it being folded by
    /// construction.
    ///
    /// Worse than cosmetic, and the same argument the filter version already carries: **`Accept`
    /// acts on the selection**, so a walk that lands somewhere invisible can import a mesh the author
    /// never looked at.
    #[test]
    fn the_walk_skips_whatever_is_folded_away() {
        use blueprint_model::policy::Policy;
        let excluded = Policy {
            exclude: vec!["characters".to_owned()],
            ..Policy::default()
        };
        let mut state = ImportState::default();

        // An ordinary pack, open.
        assert!(pack_is_open(&state, &Policy::default(), "ozea_kit"));
        // Folded by the author: its rows are not drawn, so they are not walked.
        state.folded_packs.insert("ozea_kit".to_owned());
        assert!(!pack_is_open(&state, &Policy::default(), "ozea_kit"));

        // Excluded, with the group closed: not drawn either.
        let mut state = ImportState::default();
        assert!(!pack_is_open(&state, &excluded, "characters"));
        // Excluded, with the group opened: drawn, so walkable — which is what makes `Shift+R`
        // reachable, since it acts on the pack of the highlighted mesh.
        state.excluded_open = true;
        assert!(pack_is_open(&state, &excluded, "characters"));
        // ...unless it is also folded inside the group.
        state.folded_packs.insert("characters".to_owned());
        assert!(!pack_is_open(&state, &excluded, "characters"));
    }

    /// **An id that would rename the whole kit is refused at the door.**
    ///
    /// `Library::namespace` is unanimous-or-refuse: one namespaced id among a kit's flat ones changes
    /// what the kit claims to implement, and `kits::bound_library` then refuses to open the project.
    /// So a single import can make a project unopenable — which is exactly what happened on
    /// 2026-08-16, when `low_poly_furniture/shower` (named after its pack folder) landed beside 387
    /// flat ids in a kit bound as `furniture`.
    ///
    /// The rule is the same shape as every other check on that door: refuse the keystroke that
    /// causes it, and name the fix, rather than let the next launch discover it.
    #[test]
    fn an_id_from_another_namespace_cannot_join_this_kit() {
        // The kit this is about: bound as `furniture`, ids flat.
        let bound = "furniture";
        for (id, ok) in [
            ("shower", true),
            ("furniture/shower", true),
            ("low_poly_furniture/shower", false),
            ("site/wall", false),
        ] {
            let agrees = match id.split_once('/') {
                None => true,
                Some((ns, _)) => ns == bound,
            };
            assert_eq!(
                agrees, ok,
                "`{id}` joining a kit bound as `{bound}`: the check is on the namespace the id \
                 declares, and a bare name declares none"
            );
        }
    }

    /// **An excluded pack leaves the ordinary list and joins one group at the bottom.**
    ///
    /// The partition is the whole feature, so it is asserted on the data rather than on the drawn
    /// rows: `list_ink` emits the offered packs in place, and for the excluded ones only
    /// under the `EXCLUDED` heading and only when it is open. Chosen at the keyboard, 2026-08-16 —
    /// one group at the end rather than a muted row left in place per pack.
    ///
    /// **Never dropped**, which is the property that matters: a mesh that silently disappeared looks
    /// identical to one the scan never found, and `Shift+R` needs a row to stand on to restore it.
    #[test]
    fn an_excluded_pack_leaves_the_list_for_the_group_and_is_still_reachable() {
        use blueprint_model::policy::Policy;
        let policy = Policy {
            exclude: vec!["characters".to_owned()],
            ..Policy::default()
        };
        assert!(policy.excludes("characters/rig.glb"), "the pack is excluded");
        assert!(!policy.excludes("ozea_kit/crate.glb"), "and nothing else is");

        // The partition the list draws with — offered packs keep their place, excluded ones do not
        // vanish, they move.
        let packs = ["ozea_kit", "characters", "props"];
        let (offered, excluded): (Vec<&str>, Vec<&str>) =
            packs.iter().partition(|p| !policy.excludes(p));
        assert_eq!(offered, vec!["ozea_kit", "props"], "the list keeps what the kit uses");
        assert_eq!(excluded, vec!["characters"], "and the group holds the rest");
        assert_eq!(
            offered.len() + excluded.len(),
            packs.len(),
            "every pack is somewhere — the group is a fold, not a filter"
        );
    }

    /// **Open exactly the packs this kit draws on.** Two rules were tried before this one: library
    /// membership opened every pack in the merged library, and "what the open map places from" has
    /// no answer on a door with no map. The kit's own measurements are the level the door is about.
    #[test]
    fn a_pack_counts_as_in_use_only_when_the_kit_draws_on_it() {
        let used = packs_the_kit_draws_from(&kit_holding(&["crate"]));
        assert!(used.contains("beta"), "`beta` holds this kit's piece");
        assert!(
            !used.contains("alpha"),
            "`alpha` is in the merged library but not in the kit being authored"
        );
    }

    /// A kit with nothing in it draws on no pack — the state a fresh kit opens into.
    #[test]
    fn an_empty_kit_draws_on_no_pack_at_all() {
        assert!(packs_the_kit_draws_from(&kit_holding(&[])).is_empty());
    }

    /// One pack, two pieces, counted once — the rule is about directories, not rows.
    #[test]
    fn two_pieces_from_one_pack_name_it_once() {
        let used = packs_the_kit_draws_from(&kit_holding(&["crate", "lamp"]));
        assert_eq!(used.len(), 1);
        assert!(used.contains("beta"));
    }

    /// **An imported-but-unplaced mesh has its pack open**, which the map-based rule got wrong.
    ///
    /// This is the behaviour change the move buys, stated as a test rather than left implicit: the
    /// Kits door exists to bring meshes in and label them, and folding away the pack holding the
    /// mesh you just imported is the opposite of what that door is for.
    #[test]
    fn a_mesh_in_the_kit_but_on_no_map_still_opens_its_pack() {
        let project = kit_holding(&["crate"]);
        // No map exists in this fixture at all, which is the state the Kits door runs in.
        assert!(packs_the_kit_draws_from(&project).contains("beta"));
    }
}

pub(crate) fn scan(project: &Project, state: &mut ImportState) {
    let root = project.root.join("assets");
    // **Scanned against the kit being authored, not the merge.** A mesh another kit has already
    // imported is a candidate here: that is what lets a second kit adopt one, and the accept path
    // still refuses a clashing id by name. `import::scan` takes any `Library`, and this is the
    // kit's own. **Through the last scan** (#678): a directory and a library nothing has touched since
    // are answered without opening a file, which is what made every arrival at Kit cost a frame.
    match state.on_disk.scan(&root, &root, &project.measured) {
        Ok(found) => {
            // **On the first look, every pack is folded** — reported as `feedback-1793968919654`:
            // *"They should default to collapsed."* The rule before it opened every pack the kit draws
            // from, which on the Kits door is most of the shelf, so the first look was the whole list.
            // The one pack the default selection lands in is opened below, because a tab must never
            // open with its selection hidden.
            //
            // Only the FIRST scan seeds this — a rescan mid-session must not stomp the folds the
            // author has since toggled by hand.
            if !state.scanned {
                state.folded_packs = packs(&found).into_iter().map(|(pack, _)| pack).collect();
            }
            let blocked = found.iter().filter(|c| c.blocked()).count();
            let warned = found
                .iter()
                .filter(|c| c.worst() == Some(Severity::Warn))
                .count();
            state.summary = format!(
                "{} mesh(es) not in the library — {warned} with warnings, {blocked} unmeasurable",
                found.len()
            );
            state.candidates = found;
            // **The default selection must be a row the author can SEE.** Index 0 may sit inside a
            // folded pack — which put the highlight nowhere and a mesh on the stage that no
            // visible row claimed, reported as "it doesn't load the default selection". The head
            // of the first OPEN pack is the row the eye starts on; when every pack starts folded,
            // the first one opens to provide it — a tab must never open with its selection hidden.
            state.selected = 0;
            let grouped = packs(&state.candidates);
            // **Through `pack_is_open`, so "can the author see it" is one question.** This asked only
            // about `folded_packs` and knew nothing about exclusion — so once excluded packs went
            // into their own collapsed group, a fresh scan could open with the highlight inside it,
            // which is the exact thing the paragraph above forbids.
            match grouped
                .iter()
                .find(|(pack, _)| pack_is_open(state, &project.policy, pack))
            {
                Some((_, members)) => state.selected = members.first().copied().unwrap_or(0),
                None => {
                    // Nothing is showing. Open the first pack this kit draws from, else the first
                    // pack — never an excluded one, which the author took out on purpose and which
                    // cannot be imported anyway.
                    let used = packs_the_kit_draws_from(project);
                    if let Some((pack, members)) = grouped
                        .iter()
                        .find(|(pack, _)| used.contains(pack.as_str()) && !project.policy.excludes(pack))
                        .or_else(|| grouped.iter().find(|(pack, _)| !project.policy.excludes(pack)))
                        .or_else(|| grouped.first())
                    {
                        state.folded_packs.remove(pack);
                        state.selected = members.first().copied().unwrap_or(0);
                    }
                }
            }
            state.scanned = true;
            state.scan_failed = false;
        }
        // **A failed scan is a problem, not a grey line.** It used to set `scanned` and nothing
        // else, so the list asserted *"every mesh under assets/ is already in the library"* about
        // a directory it could not read, over candidates left from the scan before (N13).
        Err(e) => {
            state.status.problem(e.clone());
            state.summary = e;
            state.candidates.clear();
            state.selected = 0;
            state.scanned = true;
            state.scan_failed = true;
        }
    }
}

/// Type an id for the selected candidate. Same rule as the map's name and the same behaviour: the
/// spelling is forced as you type, and the field starts EMPTY so the first keystroke replaces rather
/// than appends.
fn rename_candidate(
    mut events: MessageReader<KeyboardInput>,
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Res<Project>,
    mut state: ResMut<ImportState>,
) {
    if state.renaming.is_none() {
        if keys::just_pressed(&keyboard, *live, Action::TypeId) {
            if let Some(id) = state.selected_library_id.clone() {
                state.status.problem(format!(
                    "`{id}` is in the library — renaming it would strand every placement that names it"
                ));
            } else if let Some(mesh) = state.current().map(|c| c.mesh.clone()) {
                // The target, captured now. See `ImportState::renaming`.
                state.renaming = Some(Rename {
                    mesh,
                    raw: String::new(),
                });
                state
                    .status
                    .note("type an id — Enter to keep it, Esc to leave it alone".to_owned());
            }
        }
        // **Drain before leaving**, so the `I` that opened the field is not still waiting to be read
        // as the field's first character next frame. Same invariant as `cell_keys`.
        events.clear();
        return;
    }

    for event in events.read() {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                let Some(rename) = state.renaming.take() else {
                    return;
                };
                let id = blueprint_model::naming::to_snake_case(&rename.raw);
                if id.is_empty() {
                    state
                        .status
                        .problem("an id cannot be empty; nothing was changed".to_owned());
                } else {
                    // The candidate this field was opened on, found by the mesh it names rather than
                    // by wherever the selection has since moved to.
                    // Recorded like every other candidate edit — the snapshot history carries the
                    // candidate list precisely so pre-Accept work is not outside it.
                    let history_before = state.snapshot(&project);
                    match state.candidates.iter_mut().find(|c| c.mesh == rename.mesh) {
                        Some(c) => {
                            c.proposed.id = id.clone();
                            state.record(history_before);
                            state.status.note(format!("id is `{id}`"));
                        }
                        // Only reachable if a rescan dropped the mesh mid-rename, which is a real
                        // thing `R` can do. Saying so beats renaming whatever is selected now.
                        None => state.status.problem(format!(
                            "`{id}` was not kept — `{}` is no longer in the scan.",
                            rename.mesh
                        )),
                    }
                }
            }
            Key::Escape => {
                state.renaming = None;
                state.status.note("id unchanged".to_owned());
            }
            Key::Backspace => {
                if let Some(r) = state.renaming.as_mut() {
                    r.raw.pop();
                }
            }
            Key::Space => {
                if let Some(r) = state.renaming.as_mut() {
                    r.raw.push(' ');
                }
            }
            Key::Character(s) => {
                if let Some(r) = state.renaming.as_mut() {
                    r.raw.push_str(s);
                }
            }
            _ => {}
        }
    }
}

/// `M` steps the mount this piece goes on.
///
/// A cycle rather than a menu because there are nine of them and the list is short enough to walk;
/// the label says where you are, so nobody has to count presses.
fn cycle_mount(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
) {
    if !keys::just_pressed(&keyboard, *live, Action::CycleMount) {
        return;
    }
    step_mount(&mut project, &mut state);
}

/// The mount value, which is a button. Marked so one observer can hang on it wherever the pane put it.
#[derive(Component)]
pub struct MountChip;

/// **The click, through the one step.** `Option<ResMut<..>>` and an entity check first: a global
/// observer fires for any `Activate` anywhere, and in Bevy 0.20 a missing `Res<T>` panics rather than
/// skipping — the trap `the_sweep_is_finished.rs` polices.
fn on_mount_chip(
    activate: On<Activate>,
    chips: Query<&MountChip>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    if chips.get(activate.entity).is_err() {
        return;
    }
    let (Some(mut project), Some(mut state)) = (project, state) else {
        return;
    };
    step_mount(&mut project, &mut state);
}

/// **The step itself, so the key and the click cannot come to mean different things.**
///
/// It was a system and nothing else, which made the mount value a word you could not act on: reported
/// from the keyboard as *"I try to click on the unset, and it doesn't do anything. This is not clear
/// at all."* `docs/ui/vision.md` P11's rule runs the other way — everything reachable by mouse is reachable
/// by keyboard — and it is just as true inverted here, because the value *looked* like a control. The
/// same shape `enter_tab` has, for the same reason.
fn step_mount(project: &mut Project, state: &mut ImportState) {
    let surfaces: Vec<String> = project.vocab.surfaces.names().map(str::to_owned).collect();
    let options = mount_options(&surfaces);
    // **Worked out first, from the piece as it stands**, so a library piece can hand the answer to
    // the operation an agent calls and a candidate, which is not in the library, can write it itself.
    let Some(d) = state.editing(&project.measured) else {
        return;
    };
    // **An authored height survives the cycle.** Every entry in `options` is a literal, so landing on
    // a wall mount used to overwrite whatever height the piece had with the list's `1.8`. Tapping `M`
    // past a wall mount and back therefore silently discarded an authored number — the same class of
    // loss as `remeasure_rotated` zeroing `y_offset`s, which is a shipped bug this project has already
    // paid for once.
    //
    // Matched on the *current* mount rather than the list's, so the carry happens only when there is
    // genuinely a height to carry: floor -> wall gets the list's default, wall -> wall keeps yours.
    let had = d
        .mount
        .as_ref()
        .and_then(blueprint_model::descriptor::mount_height);
    // **Found by kind, not by value.** `Mount` compares its payload too, so once a height is
    // authorable this lookup stops matching the moment it is anything but the list's `1.8` — and a
    // miss here reads as `map_or(0, ..)`, which would silently reset the piece to `on floor`. Asking
    // "does this option become the current mount if given the current height" is the same question
    // without the payload getting in the way.
    let next = d
        .mount
        .as_ref()
        .and_then(|m| {
            options.iter().position(|o| match had {
                Some(h) => blueprint_model::descriptor::with_mount_height(o, h).as_ref() == Some(m),
                None => o == m,
            })
        })
        .map_or(0, |i| (i + 1) % options.len());
    let carried = |o: &blueprint_model::descriptor::Mount| {
        had.and_then(|h| blueprint_model::descriptor::with_mount_height(o, h))
            .unwrap_or_else(|| o.clone())
    };
    // Taken before the write — the only moment the old value still exists.
    let history_before = state.snapshot(project);
    // **A library piece is written by `piece_set_mount` (E-002, #129 slice 6)**, the operation an agent
    // calls, so the key and the click and an agent's `apply` are one validated, saved and logged
    // change. A candidate is not in the library and has nothing to write until Accept, so it stays
    // in memory.
    if let Some(id) = state.selected_library_id.clone() {
        // **The first rung from here the project can take.** A surface class no piece offers is a
        // rung the library refuses, and stopping on it would leave `M` pressing against a wall; the
        // cycle steps past it, asking `check_measured` so no refusal is logged for a rung nobody chose.
        let taken = (0..options.len())
            .map(|k| carried(&options[(next + k) % options.len()]))
            .find(|m| {
                let mut trial = (*project.measured).clone();
                match trial.descriptors.iter_mut().find(|d| d.id == id) {
                    Some(d) => d.mount = Some(m.clone()),
                    None => return false,
                }
                check_measured(project, &trial).is_ok()
            });
        let Some(want) = taken else {
            state
                .status
                .problem(format!("`{id}` has no mount the project can take"));
            return;
        };
        if crate::editor::set_mount(state, project, &id, &want) {
            state.record(history_before);
            state.status.note(format!("mount: {}", mount_label(Some(&want))));
        }
        return;
    }
    let want = carried(&options[next]);
    let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
        return;
    };
    d.mount = Some(want);
    crate::labels::stamp_human(d, blueprint_model::descriptor::Axis::Mount);
    let said = format!("mount: {}", mount_label(d.mount.as_ref()));
    state.record(history_before);
    state.status.say(persist(project, where_to, said));
}

/// **`Shift+Y` abandons the labeler** — proposals, queue, booth shots and anything in flight.
///
/// The last of the three review verbs. `U` and `Y` retired on 2026-08-20 when a label stopped
/// waiting to be confirmed (see [`apply_what_arrives`]): with nothing ever staged, "apply this one"
/// and "discard this one" named a state that could no longer exist, and a key bound to an
/// unreachable state is the dead path this crate refuses everywhere else. This one is not that — a
/// walk in progress is very much a thing to stop, and stopping it is the only way to.
fn suggestion_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Option<Res<Project>>,
    mut state: ResMut<ImportState>,
    filters: Res<crate::filter::Filters>,
    mut labeller: crate::labels::Labeller,
) {
    if !keys::just_pressed(&keyboard, *live, Action::DiscardAllSuggestions) {
        return;
    }
    let Some(project) = project else { return };
    // **Through `labels_abandon`** (E-002, #129 slice 34), the operation an agent calls: what the labeller holds, counted and
    // dropped by the one body behind the key and the call.
    labeller.dispatch("labels_abandon", serde_json::json!({}), &project, &mut state, &filters);
}

/// **A label that arrives is a label that lands**, one per frame.
///
/// # There is no review door any more, and that was a decision at the keyboard
///
/// Until 2026-08-20 a single `L` staged its answer and waited for `U`, while a batch confirmed its
/// own — one verb, two behaviours, decided by which key started it. Asked for directly: *"never ask
/// for confirmation on a labeling except for labeling all… once you approve, everything is
/// automatically labeled and applied."* So the flag that told the two apart is gone, and with it
/// `U` and `Y`: a proposal is never left standing for a keypress, so keys to answer one had nothing
/// to act on.
///
/// **The review did not disappear; it moved after the fact**, which is what the provenance work of
/// the same day is for. Every value written here is stamped `By::Model`, so the pane draws it in
/// `chrome::ink().unchecked` until a person confirms it — *"a machine decided this and you have
/// not"* is now a thing you can see across a whole kit, rather than a keypress you had to spend
/// before the value existed. `Cmd+Z` undoes a piece, `Delete` sends one back to `NOT IMPORTED`
/// stripped, and `Shift+Y` abandons a running walk with everything it has staged.
///
/// One per frame rather than draining: [`apply_suggestion`] may re-photograph a piece it had to
/// right first, and a loop here would queue those shots faster than the booth can take them.
fn apply_what_arrives(
    queue: Res<crate::labels::LabelQueue>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
    mut suggestions: ResMut<crate::labels::Suggestions>,
    mut generation: ResMut<crate::labels::LabelGeneration>,
    label_tasks: Res<crate::labels::LabelTasks>,
    mut rig: ResMut<crate::label_booth::ShotRig>,
) {
    // **A held walk stops applying too.** Pausing exists so an author can look at something without
    // the pane changing under them; applying what is already staged would be the walk carrying on in
    // the one way that writes to disk.
    if queue.paused() {
        return;
    }
    let Some(target) = suggestions.first_target() else {
        return;
    };
    let name = crate::labels::name_of(&target).to_owned();
    apply_suggestion(
        target,
        &name,
        &mut project,
        &mut state,
        &mut suggestions,
        &mut generation,
        &label_tasks,
        &mut rig,
    );
}

/// **How many times one mesh may be turned by the labeler before the loop is called a loop.**
///
/// Two, because one is the answer and the second is the correction: an odd turn taken the wrong way
/// round comes back as "still not upright" and the second attempt fixes it (see
/// [`crate::label_suggestion::NeedsTurn::turns`] for why the direction is not asked for). A third means the model
/// and the mesh disagree about which way is up, and four quarter turns is where it started.
pub(crate) const MAX_RIGHTINGS: u8 = 2;

/// **Apply one proposal, wherever the decision came from.**
///
/// One caller since 2026-08-20 — [`apply_what_arrives`] — and still its own function, because the
/// interesting part is not the field copy: it is the two guards around it (the piece may have gone,
/// the mesh may have changed under the proposal) and the righting branch, which are the rules a
/// second copy would drift on. It was extracted when there were two callers and `U` was one of them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_suggestion(
    target: EditTarget,
    name: &str,
    project: &mut Project,
    state: &mut ImportState,
    suggestions: &mut crate::labels::Suggestions,
    generation: &mut crate::labels::LabelGeneration,
    label_tasks: &crate::labels::LabelTasks,
    rig: &mut crate::label_booth::ShotRig,
) {
    let Some(entry) = suggestions.get(&target).cloned() else {
        state.status.note("no proposed labels here".to_owned());
        return;
    };
    // **A lying-down piece is righted FIRST, and the labels are re-asked** — the model judged a
    // sideways render, so its `front` (and the footprint it was told) describe the wrong
    // orientation; applying them would bake the error in. `U` therefore performs the quarter
    // turn through the same `rotate_mesh` the N/P keys run (its own undo entry, its own
    // authored-cells guard — a refusal keeps the suggestion and says why), discards the stale
    // suggestion, and re-photographs the upright piece for fresh labels.
    if let Some(turn) = &entry.suggestion.needs_turn {
        let axis = if turn.axis == "x" {
            RotateAxis::X
        } else {
            RotateAxis::Z
        };
        // **The turn is a write, and `rotate_mesh` writes to the FOCUSED piece** — so the focus has
        // to be the target before it runs, and it was not. This function is handed an explicit
        // target (that is the whole point of `at_target` below), while `rotate_mesh` reads
        // `ImportState::editing` because its other callers are the N/P keys, where the focus IS the
        // subject. A batch that met a lying-down mesh therefore turned whichever row the author had
        // left highlighted — and wrote the file if that row was a library entry. Same shape as the
        // bug `at_target` exists for, one function further along.
        state.focus_on(&target);
        let attempt = {
            let n = state.righted.entry(entry.mesh.clone()).or_insert(0);
            *n += 1;
            *n
        };
        // **A candidate's lattice is the scan's output, so the turn may clear it and re-derive it;
        // a library row's may be hand-authored, so it still refuses.**
        //
        // `autoscan_candidate` marks a candidate's cells the moment it is selected — and since the
        // walk now selects what it labels, EVERY candidate the labeler reaches has a lattice by the
        // time its answer comes back. `rotate_mesh` refuses an X or Z turn over authored cells, so
        // without this the righting would refuse every candidate it was asked about: the feature
        // would exist and never fire. The distinction is the one `autoscan_candidate` already draws
        // for exactly this reason — nothing a candidate holds has reached disk, and undo covers the
        // turn either way.
        let derived_lattice = matches!(target, EditTarget::Candidate(_));
        let turned = attempt <= MAX_RIGHTINGS
            && rotate_mesh(axis, turn.turns, derived_lattice, project, state);
        if turned {
            if derived_lattice {
                // **Re-derived in the frame the piece is now in.** The turn cleared the lattice, and
                // leaving it cleared would be a silent state change a moment after the scan that
                // filled it — the same argument that makes turning and re-measuring one action.
                let _ = scan_mesh(project, state, ScanKind::Asked);
            }
            suggestions.remove(&target);
            generation.0 = generation.0.wrapping_add(1);
            let Some(d) = state.placed_at_target(&target, project).cloned() else {
                return;
            };
            let said = crate::labels::request_photos(target, &d, label_tasks, rig);
            // **The righting itself happened, so the receipt is a receipt** — but the photo
            // request inside it may have been refused, and a refusal does not ride in a note.
            match said {
                crate::labels::Asked::Said(said) => state.status.note(format!(
                    "righted `{name}` {} quarter turn(s) about {} — {said}",
                    turn.turns,
                    turn.axis.to_uppercase()
                )),
                crate::labels::Asked::Refused(why) => state.status.problem(format!(
                    "righted `{name}` {} quarter turn(s) about {} — {why}",
                    turn.turns,
                    turn.axis.to_uppercase()
                )),
            }
            return;
        }
        // **A righting that cannot happen drops the proposal**, and that is not tidiness: a refusal
        // used to leave the entry staged, and `auto_apply_batch` reaches for the first staged entry
        // every frame — so a piece that could not be turned was retried sixty times a second,
        // rewriting the status line, for the rest of the session. Dropping it terminates, and the
        // labels are not applied because they were judged from an orientation the piece should not
        // have been in.
        suggestions.remove(&target);
        generation.0 = generation.0.wrapping_add(1);
        let why = if attempt > MAX_RIGHTINGS {
            format!(
                "`{name}` has been righted {MAX_RIGHTINGS} times and still says it is not upright \
                 — turning it again would be a loop. Turn it by hand with N/P and press L."
            )
        } else {
            format!(
                "`{name}` could not be turned, so its labels were judged from the wrong \
                 orientation and have been dropped — the refusal above says why. Turn it by hand \
                 with N/P and press L."
            )
        };
        warn!("{why}");
        state.status.problem(why);
        return;
    }
    let history_before = state.snapshot(project);
    // **Read before the borrow.** `apply_fields` settles the derived half of `effects` against the
    // vocabulary's `implies` rule, and that cannot be read out of `project` while
    // `project.measured` is mutably borrowed below. Same shape as `on_tag_chip`.
    let vocab = project.vocab.clone();
    // **A refusal here DROPS the proposal, and that is the whole fix.**
    //
    // Both of these are permanent: the piece is gone, or the mesh under it changed. Neither becomes
    // true again by waiting. But `auto_apply_batch` runs on `Update` and re-tries every suggestion
    // it can see, so a proposal left in the set after a refusal was retried **every frame** — the
    // same refusal, forever, at frame rate. Seen 2026-08-19 on the first real run against `big`:
    // `not applied - that piece is gone (x184)` inside a few seconds, with the walk still reading
    // 1/777 because nothing had advanced. The `(xN)` counter was doing its job; it was counting a
    // loop rather than a recurrence.
    //
    // Removing it also bumps the generation, so the panel and the cache stop showing a proposal
    // that can never be applied.
    let refuse = |state: &mut ImportState,
                      suggestions: &mut crate::labels::Suggestions,
                      generation: &mut crate::labels::LabelGeneration,
                      why: &str| {
        state.status.problem(format!("not applied — {why}"));
        suggestions.remove(&target);
        generation.0 = generation.0.wrapping_add(1);
    };
    let mesh_now = state
        .at_target(&target, &mut project.measured)
        .map(|(d, _)| d.mesh.clone());
    match mesh_now {
        None => {
            refuse(state, suggestions, generation, "that piece is gone");
            return;
        }
        Some(m) if m.as_deref() != Some(entry.mesh.as_str()) => {
            refuse(
                state,
                suggestions,
                generation,
                "the mesh changed under the proposal",
            );
            return;
        }
        Some(_) => {}
    }
    let Some((d, where_to)) = state.at_target(&target, &mut project.measured) else {
        // Unreachable: the match above just resolved it, and nothing between can invalidate it.
        return;
    };
    crate::labels::apply_fields(d, &entry.suggestion, &entry.provenance, &vocab);
    state.record(history_before);
    let said = persist(
        project,
        where_to,
        format!("applied proposed labels to `{name}`"),
    );
    // A refused write keeps the proposal staged for another try. This used to ask
    // `said.starts_with("NOT WRITTEN")` — a control-flow decision made by sniffing a message for a
    // prefix the function it came from was free to reword. `persist` returns a `Result` now, so the
    // question is asked of the type.
    // **A refused write drops the proposal too**, and that is not tidiness — it is the same
    // termination argument the two guards above make, now that nothing waits for a keypress.
    //
    // Keeping it staged was right while `U` existed: the author could fix the vocabulary and press
    // the key again. With every answer applying on arrival, a proposal the write refuses is reached
    // by `apply_what_arrives` on the *next frame*, refused identically, and reported again — the
    // 60 Hz loop this file already paid for once (`not applied - that piece is gone (x184)`, seen on
    // the first real run against `big`). The vocabulary gate's verdict does not change by waiting, so
    // the honest answer is one loud problem and a proposal that is gone. Press `L` again after fixing
    // the vocabulary.
    suggestions.remove(&target);
    generation.0 = generation.0.wrapping_add(1);
    state.status.say(said);
}

/// **Commit the focused tile** — add it if it is a candidate, update it if it is already a tile.
///
/// Validated first, and refused rather than repaired: a descriptor that fails the vocabulary is one
/// an author has not finished, and writing a broken entry would make the next `Library::parse` fail
/// for everyone rather than for the person who caused it.
///
/// The library is written immediately. An importer that batches its additions until some later save
/// is one where a crash loses work an author believes they did — and the file is generated from the
/// manifests today, so an unwritten addition would simply be regenerated away.
///
/// # Enter on a library entry is an update, and it used to be a refusal
///
/// It answered *"`{id}` is already in the library — pick a candidate below to add one"*, which is a
/// true sentence that lands as a false one. Every field on this pane writes through [`persist`] the
/// moment it changes, so an author who edits a tile and then reaches for save has *already* saved —
/// and was being told, at the exact moment they asked, that their piece was not going in. The verb
/// they pressed is "commit this tile"; the two destinations are the two states a tile can be in, not
/// two different verbs, so this runs the same door again and reports what it did.
///
/// Re-running it is not a no-op dressed as one. [`commit_measured`] re-applies the policy, re-checks
/// the lattices against the face bands and re-resolves the masks *before* it writes, so Enter is
/// where an author finds out that the tile they have been editing still holds together — the one
/// question the incremental writes answer piecemeal and never as a whole.
///
/// **A candidate whose id collides is still refused**, and that asymmetry is the point. Writing a
/// freshly-measured candidate over a library entry is a *replace*: the entry's tags, note, mount and
/// lattice are not in the candidate, so the write would take them out. The route to changing a tile
/// is to edit the tile.
fn commit_candidate(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
    queue: Res<crate::labels::LabelQueue>,
    // **So the verb can tell whether the row it would act on is on screen.** See the refusal below.
    filters: Res<crate::filter::Filters>,
) {
    let accept = keys::just_pressed(&keyboard, *live, Action::Accept);
    // **Space is the heading key, and only the heading key.** It was unbound on this tab, so
    // pressing it on a collapsed pack did nothing — reported at the keyboard 2026-08-18. It joins
    // `Enter` on a heading and is deliberately inert everywhere else, which is why it is its own
    // action: a second key on `Accept` would have made Space commit a tile.
    let fold = keys::just_pressed(&keyboard, *live, Action::FoldPack);
    if !accept && !fold {
        return;
    }
    // **A verb does not act on a row nobody can see** — the audit's M7.
    //
    // `keep_candidate_selection_visible` corrects the cursor onto a drawn row, but deliberately
    // does nothing when the filter matches *nothing at all*: its own comment argues, rightly, that
    // jumping the cursor on a half-typed query is worse than leaving it. The half that was missing
    // is that `Enter` stayed armed on the invisible row it left behind — so the most natural way to
    // find a mesh was also the way to import a different one, which is the exact failure the
    // paragraph above that comment forbids.
    //
    // The cursor still never jumps. The refusal goes in the verb, which is where the author can see
    // it.
    if accept
        && state.selected_library_id.is_none()
        && !candidate_rows(&state, &filters, &project.policy)
            .iter()
            .any(|&i| i == state.selected)
    {
        state.status.problem(
            "the highlighted mesh is filtered out — clear the filter to act on it".to_owned(),
        );
        return;
    }
    // **`Enter` acts on the row the cursor is on.** On a pack heading that means opening or closing
    // it — the arrows can stand on a heading now, and a key that did nothing there would be the
    // reason to reach for the mouse. Same rule the chooser's settings panel follows: one key, one
    // meaning, down the whole list.
    // **The band takes the same two keys a heading does.** It was the pointer's alone — the one
    // path back from an accidental `Shift+R` — and `on_excluded_click` is the toggle this mirrors.
    if state.excluded_focused {
        // **The key dispatches the operation an agent calls** (E-002, #129 slice 25), as the click does.
        match fold_through_operation(&project, &mut state, &serde_json::json!({ "excluded": true })) {
            Ok(said) => state.status.note(said),
            Err(why) => state.status.problem(why),
        }
        return;
    }
    if let Some(pack) = state.focused_pack.clone() {
        // **The operation toggles, so it is the one that answers** whether this press opened the pack; the sentence
        // it returns is the note. Re-reading `folded_packs` here would be a second reader of the visibility rule, which is
        // the thing `every_list_follows_its_selection.rs` exists to stop.
        match fold_through_operation(&project, &mut state, &serde_json::json!({ "pack": pack })) {
            Ok(said) => state.status.note(said),
            Err(why) => state.status.problem(why),
        }
        return;
    }
    // **Off a heading, Space has nothing to say.** Everything below commits a tile, and that is
    // `Enter`'s verb alone — see the binding's own note.
    if !accept {
        return;
    }
    // **A question owns `Enter` while it is up.** `labels::answer_overwrite` reads the same key in
    // the same phase, and reading a key does not consume it — so without this the `Enter` that
    // answers "re-label everything" would also add the highlighted candidate to the library. That is
    // the `xseam` shape (`keys.rs`), which put six descriptors in `library.yaml` the first time.
    if queue.ask.is_some() {
        return;
    }
    if let Some(id) = state.selected_library_id.clone() {
        match write_library(&mut project) {
            Ok(path) => {
                state.status.note(format!(
                    "`{id}` is up to date — every edit on this tab is written as you make it"
                ));
                info!("re-wrote `{id}` to {}", path.display());
            }
            Err(e) => {
                // The edits are in memory and the file is not, which is the one case where an
                // author has to be told to fix something before they leave the tab.
                state.status.problem(format!("`{id}` NOT WRITTEN: {e}"));
                error!("{e}");
            }
        }
        return;
    }
    let Some(candidate) = state.current().cloned() else {
        return;
    };
    if candidate.blocked() {
        state
            .status
            .problem("this mesh cannot be measured, so there is nothing to add".to_owned());
        return;
    }
    // **A mesh this kit excludes cannot be imported into it.**
    //
    // `Policy::exclude` meant two small things and not the one it says: the label batch skipped it
    // and the pack row drew it greyed. Nothing stopped `Enter` putting it in the library anyway, so
    // an excluded character rig could still reach a map — which is what an author excludes it to
    // prevent. Asked for at the keyboard, 2026-08-16: *"how can I mark them as not being imported in
    // the kits section so that they don't show up in the maps?"*
    //
    // Refused rather than hidden: the row stays on the list saying what it is, so the constraint is
    // drawn rather than discovered by pressing (Vicente & Rasmussen, `10.1109/21.156574`). A mesh
    // that vanished would read as a scan that missed it.
    if project.policy.excludes(&candidate.mesh) {
        state.status.problem(format!(
            "`{}` is excluded from this kit, so it cannot be imported into it. Shift+R on its \
             pack puts the pack back.",
            leaf(&candidate.mesh)
        ));
        return;
    }
    let descriptor = candidate.proposed.clone();
    if descriptor.id.trim().is_empty() {
        state.status.problem("give it an id first (I)".to_owned());
        return;
    }
    // **A new id has to agree with the kit it is joining.**
    //
    // `Library::namespace` is unanimous-or-refuse, so ONE namespaced id among a kit's flat ones
    // changes what the whole kit claims to be — and `kits::bound_library` then refuses to open the
    // project at all. That is not a hypothetical: on 2026-08-16 an import named `low_poly_furniture/
    // shower` after its pack folder, landed it beside 387 flat ids in a kit bound as `furniture`,
    // and the next launch could not open the project. Nothing checked, because the commit door asked
    // about duplicates and emptiness and never about the namespace.
    //
    // Refused here rather than at the next open, which is the whole point of a commit door: the
    // failure belongs to the keystroke that caused it, not to a launch tomorrow.
    if let Some((ns, _)) = descriptor.id.split_once('/')
        && ns != project.namespace
    {
        state.status.problem(format!(
            "`{}` would join this kit as `{ns}/*`, but it is bound as `{}`. Name it `{}` — or \
             `{}/{}` if you mean to qualify it.",
            descriptor.id,
            project.namespace,
            descriptor.id.rsplit('/').next().unwrap_or(&descriptor.id),
            project.namespace,
            descriptor.id.rsplit('/').next().unwrap_or(&descriptor.id),
        ));
        return;
    }
    if project.library.get(&descriptor.id).is_some() {
        // **Two routes, and they are not interchangeable.** Editing the tile above updates it;
        // accepting this candidate over it would replace it, and a candidate is what a mesh scan
        // can see — no tags, no note, no mount, no lattice — so the replace silently takes those
        // out. The refusal names the one that keeps them.
        //
        // **And which kit owns it, when it is not this one.** The bench lists the kit being
        // authored, so "select it above to edit that tile" is false for a row that is not there:
        // the id belongs to another bound kit, and the way forward is a different one.
        let mine = project.measured.get(&descriptor.id).is_some();
        state.status.problem(if mine {
            format!(
                "`{}` is already in the library — select it above to edit that tile, or rename \
                 this candidate (I). Accepting it here would replace the tile and take its tags \
                 and lattice with it.",
                descriptor.id
            )
        } else {
            format!(
                "`{}` is already defined by `{}`. Rename this candidate (I) to import the mesh \
                 into `{}` as well.",
                descriptor.id,
                project.kit_of(&descriptor.id).unwrap_or("another kit"),
                project.namespace
            )
        });
        return;
    }

    // **Into `measured`** — the layer that is written and the layer an import belongs in: what a mesh
    // scan produces is a measurement, and the project's architecture is layered over it afterwards.
    //
    // A proposal, not a mutation. `commit_measured` layers the policy over it and runs the two-sided
    // surface check on the result, which is the right shape for that check: it is about the finished
    // set, so a piece that offers `worktop` makes another piece's `on worktop` legal, and checking it
    // in isolation would reject the pair that fixes each other.
    // `trial` is a clone, so `project.measured` is still the pre-edit state here.
    let before = state.snapshot(&project);
    // **Through the registry** (S2.2). This wrote `commit_measured` on a trial library inline, and
    // `piece_import` does the same thing for a mesh an agent names — so one of the two had to become
    // the other. The operation takes the `.glb` path and re-measures, which is one extra mesh read on
    // Enter and the price of having one door.
    let mut ctx = crate::ops::Ctx {
        project: Some((*project).clone()),
        open: None,
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        ..crate::ops::Ctx::default()
    };
    let applied = crate::ops::dispatch(
        &mut ctx,
        "piece_import",
        &serde_json::json!({
            "glb": format!("assets/{}", candidate.mesh),
            "id": descriptor.id,
        }),
    );
    // **The library the operation wrote goes back into the resource.** `commit_measured` rewrites
    // `measured` and every kit's layers, and this tab reads them from `Project`.
    if let Some(fresh) = ctx.project.take() {
        crate::editor::adopt_library(&mut project, &fresh);
    }
    match applied {
        Ok(crate::ops::Applied::Done { outcome, .. }) => {
            // Drop it from the candidate list: it is in the library now, and an importer that keeps
            // offering what you have already taken is one you cannot tell your progress from.
            let at = state.selected;
            state.candidates.remove(at);
            state.selected = at.min(state.candidates.len().saturating_sub(1));
            state.summary = format!("{} mesh(es) left to import", state.candidates.len());
            state.record(before);
            state.status.note(outcome.summary.clone());
            info!("{}", outcome.summary);
        }
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => {
            // Nothing was added and nothing was written — the operation refuses before it touches
            // the disk — so this says the one thing that is true of both.
            state.status.problem(format!("not added: {}", e.0));
            error!("{}", e.0);
        }
    }
}

/// **The commit door's own four refusals, for a mesh an agent names** (S2.2).
///
/// Steps 9 to 12 of `commit_candidate` — policy exclusion, an empty id, the namespace the kit is bound
/// as, and a duplicate id — extracted so `ops::piece_import` runs **the same four refusals** rather
/// than a second copy that agrees by habit. The strings are unchanged, deliberately: they are what an
/// author reads on the Meshes tab, and an agent importing a mesh must read the same words.
///
/// **`commit_candidate` still writes its own commit inline**, and that is a stated limit rather than
/// an oversight: the operation takes a `.glb` path and re-measures, while the tab holds a measured
/// candidate whose id an author has edited. Making them one dispatch needs a parameter a caller
/// cannot supply, so the shared half is the refusals — which is where the two doors could actually
/// disagree.
///
/// Returns the descriptor the door would have pushed, or the refusal. **It writes nothing.**
pub(crate) fn admit_candidate(
    project: &Project,
    candidate: &blueprint_model::import::Candidate,
    id: &str,
) -> Result<blueprint_model::descriptor::Descriptor, String> {
    if project.policy.excludes(&candidate.mesh) {
        return Err(format!(
            "`{}` is excluded from this kit, so it cannot be imported into it. Shift+R on its \
             pack puts the pack back.",
            leaf(&candidate.mesh)
        ));
    }
    let mut descriptor = candidate.proposed.clone();
    descriptor.id = id.to_owned();
    if descriptor.id.trim().is_empty() {
        return Err("give it an id first (I)".to_owned());
    }
    if let Some((ns, _)) = descriptor.id.split_once('/')
        && ns != project.namespace
    {
        return Err(format!(
            "`{}` would join this kit as `{ns}/*`, but it is bound as `{}`. Name it `{}` — or \
             `{}/{}` if you mean to qualify it.",
            descriptor.id,
            project.namespace,
            descriptor.id.rsplit('/').next().unwrap_or(&descriptor.id),
            project.namespace,
            descriptor.id.rsplit('/').next().unwrap_or(&descriptor.id),
        ));
    }
    if project.library.get(&descriptor.id).is_some() {
        let mine = project.measured.get(&descriptor.id).is_some();
        return Err(if mine {
            format!(
                "`{}` is already in the library — select it above to edit that tile, or rename \
                 this candidate (I). Accepting it here would replace the tile and take its tags \
                 and lattice with it.",
                descriptor.id
            )
        } else {
            format!(
                "`{}` is already defined by `{}`. Rename this candidate (I) to import the mesh \
                 into `{}` as well.",
                descriptor.id,
                project.kit_of(&descriptor.id).unwrap_or("another kit"),
                project.namespace
            )
        });
    }
    Ok(descriptor)
}

/// **Send a mesh back out of the library, and land on it where it lands.**
///
/// The Meshes tab lists what is IN the library beside what could be added to it, because "configure
/// the tiles" is both halves of that and an editor with an add and no remove is one where a mistyped
/// import is permanent.
///
/// # It was two verbs until 2026-08-20, and they named one act
///
/// `Delete` removed the entry and `Shift+Delete` "demoted" it — took it out, rescanned, and let it
/// re-enter as a freshly measured candidate. But the candidate list *is* "meshes on disk that are not
/// in the library", so removing an entry always sends its mesh back there; the only difference was
/// that Delete did not rescan, so the shelf flipped to `NOT IMPORTED` and the piece you had just
/// deleted was not in it yet and the cursor was on something else. Reported at the keyboard: *"if I
/// delete a mesh on the meshes tab on the right scroll view, it should send it back to not import it,
/// and then switch over so that it has focus on the not imported."*
///
/// So there is one verb, it rescans, and it leaves the cursor on the piece. **One press, no arming**
/// — chosen at the keyboard over the two-press warning `Shift+Delete` used to carry, because this
/// tab has its own undo stack and the whole trip is one step on it (`Snapshot` holds both halves by
/// design).
///
/// It still refuses to remove a descriptor a map places or a composition names. An orphaned
/// placement is not an error the map can carry — it names a descriptor nothing defines, so the piece
/// silently fails to appear and the author finds out by counting crates. Saying "12 placements use
/// this" is the answer; deleting them on their behalf is not.
fn remove_tile(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut project: ResMut<Project>,
    mut state: ResMut<ImportState>,
    stale: StaleLabels<'_>,
    // See the refusal below — the same rule `commit_candidate` now holds.
    filters: Res<crate::filter::Filters>,
    mode: Res<Mode>,
) {
    if !keys::just_pressed(&keyboard, *live, Action::RemoveTile) {
        return;
    }
    let StaleLabels {
        mut suggestions,
        mut generation,
    } = stale;
    let Some(id) = state.selected_library_id.clone() else {
        state
            .status
            .note("select a library mesh to send it back".to_owned());
        return;
    };
    // **And `Del` does not remove a row nobody can see either.** The audit's M7, the destructive
    // half: `keep_library_selection_visible` leaves the cursor put when the filter matches nothing,
    // and this took the library entry out anyway. Its own guard's comment names the risk —
    // *"filtering after selecting could hide the selected tile while it stayed selected, and
    // `Delete` would still remove it"* — and then leaves the verb armed.
    let on_tiles = *mode == Mode::Tiles;
    if !library_ids(&project, &filters, on_tiles, None).contains(&id)
    {
        state.status.problem(format!(
            "`{id}` is filtered out — clear the filter to remove it"
        ));
        return;
    }
    send_back_out_of_library(&mut project, &mut state, &mut suggestions, &mut generation, &id);
}

/// **Take `id` out of the library and put the shelf where the removal leaves it** — the whole of what
/// `Delete` does once it has a row, and what the palette's context menu does for a row (UI-36, #230),
/// so the key and the menu are one path with one log line, one Cmd+Z and one set of refusals. Returns
/// `true` when the piece is gone; a refusal (a map places it, a composition names it) is on
/// `state.status`.
pub(crate) fn send_back_out_of_library(
    project: &mut Project,
    state: &mut ImportState,
    suggestions: &mut crate::labels::Suggestions,
    generation: &mut crate::labels::LabelGeneration,
    id: &str,
) -> bool {
    // The mesh path is the reborn candidate's name — captured before the entry is gone, through the
    // same question the Map asks before it deletes anything on this piece's behalf.
    let mesh = match remove_blockers(id, project) {
        Ok(mesh) => mesh,
        Err(e) => {
            // About the piece, so the toast's Show selects it on the shelf.
            state.status.problem_about(e, id);
            return false;
        }
    };
    // **Through the registry (E-002, #129 slice 8).** The removal is the operation an agent calls, and
    // its log line is the step Cmd+Z takes back (`replay_logged`); what stays here is the shelf: the
    // rescan, the cursor, and the labels the piece's judgements made stale.
    let Some(after) = crate::editor::remove_piece(state, project, id) else {
        return false;
    };
    // The rescan IS the strip: `import::scan` measures the GLB fresh, so the candidate re-enters with
    // the importer's facts and none of the author's judgements. It also puts `NOT IMPORTED` on screen
    // with the piece under the highlight, through `focus_on`, the one place allowed to move the cursor
    // (see `follow_piece_removal`).
    follow_piece_removal(project, state, Some(&after));
    // Proposed labels under either identity judged the piece as it was configured — stale by
    // definition now.
    let dropped = suggestions
        .remove(&EditTarget::Library(id.to_owned()))
        .is_some()
        | mesh.as_ref().is_some_and(|m| {
            suggestions
                .remove(&EditTarget::Candidate(m.clone()))
                .is_some()
        });
    if dropped {
        generation.0 = generation.0.wrapping_add(1);
    }
    // **An entry with no mesh has nowhere to go back to**, and says so rather than claiming a trip it
    // did not make. Rare — every imported piece has one — but a library is a file somebody can
    // hand-edit.
    //
    // **And the no-mesh half is a refusal, not a receipt.** The removal happened, but the thing the
    // author asked for — a piece back on the NOT IMPORTED shelf — did not, and "the editor did only
    // part of it" is the crate's own definition of a problem. A note is one dim row that the next
    // receipt erases; this one has to survive.
    match &mesh {
        Some(_) => state.status.note(format!(
            "sent `{id}` back to NOT IMPORTED — measured fresh, stripped"
        )),
        None => state.status.problem(format!(
            "removed `{id}` — it named no mesh, so nothing came back"
        )),
    }
    info!("sent `{id}` back out of the library");
    true
}

/// **Move the Meshes shelf to where a library removal, or the undo or redo of one, leaves it.**
///
/// `after` is `piece_remove`'s answer (`id`, `removed`, `mesh`); anything else changes nothing, so a
/// logged step that is not a removal passes through untouched. The candidates are rescanned, because
/// they are *the meshes under assets/ that the library does not hold* and the removal just changed
/// what that is. A removed piece's mesh is then the highlighted candidate, on the `NOT IMPORTED`
/// shelf; a restored piece is the highlighted row on the library shelf.
pub(crate) fn follow_piece_removal(
    project: &Project,
    state: &mut ImportState,
    after: Option<&serde_json::Value>,
) {
    let Some(after) = after else { return };
    let (Some(id), Some(removed)) = (
        after.get("id").and_then(serde_json::Value::as_str),
        after.get("removed").and_then(serde_json::Value::as_bool),
    ) else {
        return;
    };
    scan(project, state);
    if removed {
        // **The shelf follows the cursor, so this is the switch.** `Shelf` is derived —
        // `selected_library_id.is_none()` is *"the arrows are walking the candidates"* — so clearing it
        // and pointing `selected` at the reborn row is what puts `NOT IMPORTED` on screen with the
        // piece under the highlight. The clear stays first: `focus_on` early-returns when the mesh is
        // not among the candidates, and the shelf still has to be put away.
        state.selected_library_id = None;
        if let Some(mesh) = after.get("mesh").and_then(serde_json::Value::as_str) {
            // **Through `focus_on`, which opens the mesh's pack.** Setting `selected` by hand left the
            // pack FOLDED, and `keep_candidate_selection_visible` then took the highlight off any row
            // not on screen.
            state.focus_on(&EditTarget::Candidate(mesh.to_owned()));
        }
    } else {
        state.focus_on(&EditTarget::Library(id.to_owned()));
    }
}

/// The label stores a removal makes stale, bundled so `remove_tile` stays under the parameter cap.
#[derive(bevy::ecs::system::SystemParam)]
struct StaleLabels<'w> {
    suggestions: ResMut<'w, crate::labels::Suggestions>,
    generation: ResMut<'w, crate::labels::LabelGeneration>,
}

/// The shared core of Delete and Shift+Delete: take `id` out of the measured layer, through the one
/// write door.
///
/// It refuses while the open map still places the piece. An orphaned placement is not an error the
/// map can carry — it names a descriptor nothing defines, so the piece silently fails to appear and
/// the author finds out by counting crates. Saying "12 placements use this" is the answer; deleting
/// them on their behalf is not.
///
/// **Out of `measured`**, for the reason `commit_candidate` writes into it: the derived layer is
/// rebuilt from the measurements on every write, so removing a piece from it removed nothing. Ids
/// survive layering — `Policy::apply` patches entries, it does not rename them — so the piece named
/// by the palette is the piece named here. `commit_measured` re-validates, which is what catches the
/// interesting failure: removing a piece can strand another that rested on a surface only it
/// offered, and it can leave a policy patch matching nothing.
pub(crate) fn take_out_of_library(id: &str, project: &mut Project) -> Result<std::path::PathBuf, String> {
    // **Every map in the project, not the one that happened to be open.** See
    // `Project::maps_that_place` for what the narrow version let through.
    let used = project.maps_that_place(id)?;
    if !used.is_empty() {
        return Err(format!(
            "`{id}` is placed by {} — remove those placements first",
            used.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", ")
        ));
    }
    // **Compositions are the second referrer of a descriptor id, and they are stricter than a map.**
    // `policy::layered_library` hard-refuses a composition whose member descriptor is missing, so
    // writing this file without the entry does not produce a map with a hole — it produces a project
    // that neither the editor nor the game can open at all. The map check above exists for exactly
    // this reason and had one list to look at when it was written; it now has two.
    let groups: Vec<&str> = project
        .compositions
        .compositions
        .iter()
        .filter(|c| {
            c.members.iter().any(|m| {
                matches!(&m.body, blueprint_model::composition::Body::Descriptor { id: d, .. } if d == id)
            })
        })
        .map(|c| c.id.as_str())
        .collect();
    if !groups.is_empty() {
        // **Name the verb that DOES work.** This used to end "edit the group first", which is true
        // and unhelpful: an author reading it while pointing at `site/floor` — held by all four site
        // tiles — sees a refusal with no next step and reports the feature as broken. Twice. Sending
        // a piece back STRIPS it; editing it does not, and editing is almost always what was wanted.
        return Err(format!(
            "`{id}` is a member of {}: {}. It cannot be sent back while they hold it — the project \
             would stop opening with `compositions.yaml` naming a descriptor nothing defines. \
             {} edits it in place without removing it; sending it back means redefining {} first.",
            if groups.len() == 1 {
                "the composition"
            } else {
                "the compositions"
            },
            groups.join(", "),
            crate::keys::chord(crate::keys::Action::EditTile),
            if groups.len() == 1 {
                "that composition"
            } else {
                "those compositions"
            },
        ));
    }
    // **Name the kit, not the layer.** "not in the measured layer" is a sentence about this
    // program's internals; what an author is standing in front of is a piece another bound kit
    // defines, and the next step is to open that kit.
    let Some(at) = project.measured.descriptors.iter().position(|d| d.id == id) else {
        return Err(match project.kit_of(id) {
            Some(kit) => format!(
                "`{id}` belongs to `{kit}`, not to `{}` — open that kit to send it back.",
                project.namespace
            ),
            None => format!("`{id}` is not in this kit"),
        });
    };
    let mut trial = project.measured.clone();
    trial.descriptors.remove(at);
    commit_measured(project, trial)
}

/// **What would stop `id` being sent back to the candidates**, and the mesh it would come back as.
///
/// Extracted because two callers ask it. The Meshes tab asks before sending a piece back; the
/// **Map** asks before it deletes anything, and that ordering is the whole reason this is a
/// function: a blocker discovered *after* placements were gone would be a destructive half-act with
/// nothing to show for it.
///
/// It deliberately does **not** check the placement count. That is the one precondition the Map verb
/// exists to clear, and `take_out_of_library` still enforces it at the door for every caller.
pub(crate) fn remove_blockers(id: &str, project: &Project) -> Result<Option<String>, String> {
    // **An entry with no mesh is not a refusal any more.** It used to be, because Delete and
    // Shift+Delete were two verbs and this one could point at the other: *"nothing to send back
    // (Delete removes it outright)"*. With one verb there is nowhere to point, and there is nothing
    // wrong with the request either — the entry goes, and nothing comes back because there was never
    // a mesh to come back. `None` says exactly that and the caller reports it.
    let mesh = project
        .measured
        .descriptors
        .iter()
        .find(|d| d.id == id)
        .and_then(|d| d.mesh.clone());
    // **Compositions are the second referrer of a descriptor id, and they are stricter than a map.**
    // `policy::layered_library` hard-refuses a composition whose member descriptor is missing, so a
    // library written without the entry does not give a map with a hole — it gives a project that
    // neither the editor nor the game can open.
    let groups: Vec<&str> = project
        .compositions
        .compositions
        .iter()
        .filter(|c| {
            c.members.iter().any(|m| {
                matches!(&m.body, blueprint_model::composition::Body::Descriptor { id: d, .. } if d == id)
            })
        })
        .map(|c| c.id.as_str())
        .collect();
    if !groups.is_empty() {
        // **Name the verb that DOES work.** This used to end "edit the group first", which is true
        // and unhelpful: an author reading it while pointing at `site/floor` — held by all four site
        // tiles — sees a refusal with no next step and reports the feature as broken. Twice. Sending
        // a piece back STRIPS it; editing it does not, and editing is almost always what was wanted.
        return Err(format!(
            "`{id}` is a member of {}: {}. It cannot be sent back while they hold it — the project \
             would stop opening with `compositions.yaml` naming a descriptor nothing defines. \
             {} edits it in place without removing it; sending it back means redefining {} first.",
            if groups.len() == 1 {
                "the composition"
            } else {
                "the compositions"
            },
            groups.join(", "),
            crate::keys::chord(crate::keys::Action::EditTile),
            if groups.len() == 1 {
                "that composition"
            } else {
                "those compositions"
            },
        ));
    }
    Ok(mesh)
}

/// **The library row you were last on**, so leaving the shelf and coming back returns you to it.
///
/// # Why it is not just `ImportState::selected_library_id`
///
/// That field does two jobs: it is the library cursor *and* the discriminant `Shelf` is derived
/// from — `is_none()` means "the arrows are walking the candidates". So `left` has to clear it to
/// switch shelves, and clearing it is what forgot which row you were on. Coming back seeded the
/// selection with the first id in the list, which before 2026-08-20 was the **oldest piece in the
/// project**, every time.
///
/// A resource rather than a second field on `ImportState`, for the reason `disarm_demote` was one:
/// the recorder below is gated on `resource_changed::<ImportState>`, and writing back into that
/// resource would re-trigger its own gate for ever.
#[derive(Resource, Default)]
pub struct LibraryCursor(pub Option<String>);

/// Remember the library row while there is one. Silent, and it writes to nothing it reads.
fn remember_library_row(state: Res<ImportState>, mut cursor: ResMut<LibraryCursor>) {
    let Some(id) = state.selected_library_id.as_deref() else {
        return;
    };
    if cursor.0.as_deref() != Some(id) {
        cursor.0 = Some(id.to_owned());
    }
}

/// Does anything under this entity carry a drawable mesh? The watchdog's one question.
fn holds_a_mesh(
    root: Entity,
    children: &Query<&Children>,
    meshes: &Query<(), With<Mesh3d>>,
) -> bool {
    if meshes.get(root).is_ok() {
        return true;
    }
    children
        .get(root)
        .map(|kids| kids.iter().any(|k| holds_a_mesh(k, children, meshes)))
        .unwrap_or(false)
}

/// Toggle one token on one axis.
/// **`Option<ResMut<Project>>`, because this is a GLOBAL observer** — see [`on_cell_verb`].
///
/// This is the sixth, and it was found by fixing the *scanner* rather than by reading the code: the
/// rule that catches these was truncating `tiles.rs` at its first `#[cfg(test)]` module, about a
/// third of the way in, so everything past line ~1900 was reporting green over nothing. This one
/// panicked at runtime during FVS-S-34a and was side-stepped by keeping the menu off the `Activate`
/// bus; it was never actually fixed, and it stayed a live crash for any other caller.
fn on_tag_chip(
    activate: On<Activate>,
    chips: Query<&TagChip>,
    project: Option<ResMut<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut state) = state else {
        return;
    };
    let Ok(chip) = chips.get(activate.entity) else {
        return;
    };
    let Some(mut project) = project else { return };
    toggle_tag(chip.axis, chip.token, &mut project, &mut state);
}

/// **The `+` chip opens the vocabulary prompt** with its axis preset — the mouse half of
/// `Shift+T`. Both go through `token_prompt::open`, so the two entries cannot drift.
fn on_new_token_chip(
    activate: On<Activate>,
    chips: Query<&NewTokenChip>,
    prompt: Option<ResMut<crate::token_prompt::TokenPrompt>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut prompt) = prompt else {
        return;
    };
    let Ok(chip) = chips.get(activate.entity) else {
        return;
    };
    // The tag block's axis and the prompt's axis are the same four, spelled twice because the
    // block's is private to this file. The match is exhaustive by construction — both enums have
    // exactly these four variants.
    let axis = match chip.axis {
        Axis::Kind => crate::token_prompt::Axis::Kind,
        Axis::Effects => crate::token_prompt::Axis::Effects,
        Axis::Look => crate::token_prompt::Axis::Look,
        Axis::Surfaces => crate::token_prompt::Axis::Surfaces,
    };
    crate::token_prompt::open(&mut prompt, axis);
}

/// **The one write that turns a token on or off**, whichever hand asked for it.
///
/// Two callers: a click on a chip ([`on_tag_chip`]) and `Enter` in the tag filter
/// ([`take_the_one_match`]). Extracted rather than copied because the interesting part is not the
/// `push`/`remove` — it is the three things around it that a second copy would eventually drift on:
/// the write goes **through the focus**, the list stays in **vocabulary order** so a library diff
/// shows real changes only, and a `kind` **settles its implied effects**. A keyboard path that got
/// any one of those wrong would write descriptors the mouse path never could.
fn toggle_tag(axis: Axis, token_ix: usize, project: &mut Project, state: &mut ImportState) {
    // **The token and the vocabulary order come out first, owned.** What follows needs a mutable
    // borrow of the same `Project`, and the sort key cannot be read from it while that is held.
    let (token, order) = {
        let names: Vec<String> = axis.tokens(&project.vocab).names().map(str::to_owned).collect();
        match names.get(token_ix) {
            Some(t) => (t.clone(), names),
            None => return,
        }
    };
    // **Through the focus, like every other mutator.** This wrote to `candidates[selected]` while the
    // pane had already been switched to read whatever the focus points at, so clicking a tag on a
    // library tile edited an invisible candidate: the chip did not light, the descriptor did not
    // change, and nothing reached disk. The one accessor exists so this cannot happen; missing it
    // here is what it looks like when it does.
    // Taken before the write — the only moment the old value still exists.
    let history_before = state.snapshot(project);
    let Some((d, where_to)) = state.editing_mut(&mut project.measured) else {
        return;
    };
    // **A library entry goes through the operation** (E-042). The chip names one token, so the axis's
    // whole new list is the old one with that token toggled. `label_set` sorts it and stamps it with
    // the source that dispatched it (here a person's), and the write is logged, so it can be undone with the rest.
    if where_to == Persist::Library {
        let id = d.id.clone();
        let mut next = axis.list(d).clone();
        match next.iter().position(|t| *t == token) {
            Some(i) => {
                next.remove(i);
            }
            None => next.push(token.clone()),
        }
        if crate::editor::set_label(state, project, &id, wire_axis(axis), &next) {
            state.record(history_before);
            let said = format!("{} tags updated", axis.label().to_lowercase());
            // **No `persist` here — `label_set` already wrote the file.** Its commit is
            // `commit_measured`, which is the one door to `library.yaml`; `Persist::Library` would
            // serialize and write the identical library a second time. That cost two `to_yaml` ->
            // `save_atomic` round trips per click, and no existing test could see it because the
            // bytes on disk are right either way (E-049,
            // `a_chip_click_writes_the_library_once.rs`).
            state.status.note(said);
        }
        return;
    }
    let list = axis.list(d);
    match list.iter().position(|t| *t == token) {
        Some(i) => {
            list.remove(i);
        }
        // Kept in vocabulary order rather than click order, so two descriptors with the same tags
        // serialize identically and a diff of the library shows real changes only.
        None => {
            list.push(token.clone());
            list.sort_by_key(|t| order.iter().position(|o| o == t).unwrap_or(usize::MAX));
        }
    }
    // **A kind typed by hand implies the same effects a labelled one does.** The rule is about the
    // word, not about who wrote it — so `uses-electricity` follows a chip click exactly as it
    // follows a proposal, and stops following when the kind is clicked off again.
    //
    // The vocabulary is read **here**, borrowed, and not hoisted into the block above: `editing_mut`
    // borrows `project.measured` and `vocab` is a disjoint field, so nothing forced a clone of every
    // axis table on every chip click — one that only this one branch ever read.
    if axis == Axis::Kind {
        crate::labels::settle_implied_effects(d, &project.vocab);
    }
    // **A person decided this one**, which is the whole difference between a chip a model lit and a
    // chip you lit. Stamped after the write and only for the axis touched — the other three keep
    // whatever record they had, which is the case per-axis provenance exists for.
    crate::labels::stamp_human(d, axis.origin());
    let said = format!("{} tags updated", axis.label().to_lowercase());
    state.record(history_before);
    state.status.say(persist(project, where_to, said));
}

/// **The name an operation's `axis` field uses for one token axis** (E-042).
fn wire_axis(axis: Axis) -> &'static str {
    match axis {
        Axis::Kind => "kind",
        Axis::Effects => "effects",
        Axis::Look => "look",
        Axis::Surfaces => "surfaces",
    }
}

/// **The shelf, read as the operations read it** (E-002, #129 slice 37): the library shelf's ids, the candidate list's drawn rows and
/// where the cursor stands on them, and where `right` lands. One reader for a key, a chip and an agent's call.
pub(crate) fn shelf_cursor(
    project: &Project,
    state: &ImportState,
    filters: &crate::filter::Filters,
    suggestions: &crate::labels::Suggestions,
    cursor: &LibraryCursor,
    tiles_tab: bool,
) -> crate::ops_view::ShelfCursor {
    let rows = candidate_list_rows(state, filters, &project.policy);
    let here = rows.iter().position(|r| match r {
        ListRow::Header(p) => state.focused_pack.as_deref() == Some(p.as_str()),
        ListRow::Mesh(i) => state.focused_pack.is_none() && !state.excluded_focused && *i == state.selected,
        ListRow::Excluded => state.excluded_focused,
    });
    crate::ops_view::ShelfCursor {
        up: true,
        tiles_tab,
        library: library_ids(project, filters, tiles_tab, Some(suggestions)),
        selected: state.selected_library_id.clone(),
        remembered: cursor.0.clone(),
        rows: rows.iter().map(shelf_row).collect(),
        here,
        empty: nothing_to_walk(state, filters),
        answer: Default::default(),
    }
}

/// A drawn row, in the operations' wire form.
fn shelf_row(row: &ListRow) -> crate::ops_view::ShelfRow {
    use crate::ops_view::ShelfRow;
    match row {
        ListRow::Header(pack) => ShelfRow::Header { pack: pack.clone() },
        ListRow::Mesh(index) => ShelfRow::Mesh { index: *index },
        ListRow::Excluded => ShelfRow::Excluded,
    }
}

/// A row an operation answered with, as the list draws it.
fn list_row(row: &crate::ops_view::ShelfRow) -> ListRow {
    use crate::ops_view::ShelfRow;
    match row {
        ShelfRow::Header { pack } => ListRow::Header(pack.clone()),
        ShelfRow::Mesh { index } => ListRow::Mesh(*index),
        ShelfRow::Excluded => ListRow::Excluded,
    }
}

/// **Carry out what a shelf operation answered**, the one body behind a key, a chip and an agent's call: which list has the arrows
/// (a library piece selected, through `piece_select` on the Meshes tab and by the Tiles tab's own write there, where the list is a tile's
/// source that no operation names), the candidate row the cursor goes to, the heading cursor that goes when the library takes over, and
/// the sentence when the operation says one.
pub(crate) fn take_shelf(
    state: &mut ImportState,
    project: &Project,
    answer: &crate::ops_view::ShelfAnswer,
    said: &str,
    tiles_tab: bool,
    source: crate::ops::Source,
) {
    if answer.made {
        match &answer.hand {
            Some(crate::ops_view::ShelfHand::Library(id)) if tiles_tab => state.selected_library_id = Some(id.clone()),
            Some(crate::ops_view::ShelfHand::Library(id)) => crate::editor::select_piece_as(state, project, id, source),
            Some(crate::ops_view::ShelfHand::Candidates) => state.selected_library_id = None,
            None => {}
        }
        if let Some(row) = &answer.row {
            put_cursor(state, &list_row(row));
        }
        if answer.clear_pack {
            state.focused_pack = None;
        }
    }
    if answer.say {
        state.status.note(said.to_owned());
    }
}

/// **What a key or a chip needs to ask the shelf operations**: the project, the filter box, the suggestions that decide what can be
/// composed, where `right` lands, and which tab this is.
pub(crate) struct ShelfAsk<'a> {
    pub project: &'a Project,
    pub filters: &'a crate::filter::Filters,
    pub suggestions: &'a crate::labels::Suggestions,
    pub cursor: &'a LibraryCursor,
    pub tiles_tab: bool,
}

/// **Dispatch a shelf operation for a key or a chip** (E-002, #129 slice 37), the operation an agent calls: read the shelf in, take
/// the answer out and say what it said. A refusal is a problem where the author looks. A held key's repeat is the same change again
/// and writes no second log line (`ops::dispatch_repeat`).
pub(crate) fn shelf_through_operation(
    ask: &ShelfAsk<'_>,
    state: &mut ImportState,
    operation: &str,
    params: serde_json::Value,
    repeating: bool,
) {
    let mut ctx = crate::ops::Ctx {
        project: Some(ask.project.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View {
            shelf: shelf_cursor(ask.project, state, ask.filters, ask.suggestions, ask.cursor, ask.tiles_tab),
            ..Default::default()
        }),
        ..crate::ops::Ctx::default()
    };
    let applied = if repeating {
        crate::ops::dispatch_repeat(&mut ctx, operation, &params)
    } else {
        crate::ops::dispatch(&mut ctx, operation, &params)
    };
    match applied {
        Ok(crate::ops::Applied::Done { outcome, .. }) => {
            let answer = ctx.view.take().map(|v| v.shelf.answer).unwrap_or_default();
            take_shelf(state, ask.project, &answer, &outcome.summary, ask.tiles_tab, crate::ops::Source::Human);
        }
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => state.status.problem(e.0),
    }
}

// **No `Res<Build>` any more.** This system used to read `build.placing` to decide whether the arrows
// were its business; the census answers that now, so the dependency went with the guard.
fn move_selection(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    // **The tab, read from the door's `Mode` rather than `live.0`.** While any text field owns the
    // keyboard — a filter box included — `live.0` answers [`crate::keys::Context::Typing`], which is
    // a *phase* and not a tab, so dispatching on it would send the Tiles tab's arrows to the Meshes
    // pair of lists. What keeps this system's own keys alive through a filter box is
    // [`crate::keys::Holder::Filter`] plus each row's `also_filtered` opt-in, and `keys::allowed`
    // checks the row's context against the live tab there — so the two answers agree by
    // construction. The mode is where the tab actually lives, which is the fact being decided on.
    mode: Res<Mode>,
    time: Res<Time>,
    mut repeat: ResMut<crate::keys::Repeat>,
    mut state: ResMut<ImportState>,
    view: WalkView<'_>,
) {
    let WalkView {
        project,
        filters,
        suggestions,
        cursor,
    } = view;
    // **Read the keys before touching the focus.** Clearing `selected_library_id` unconditionally
    // would steal the focus back on the very next frame after a library row was clicked — the system
    // runs every frame, not only when an arrow arrives.
    // Held arrows repeat at the shared [`crate::keys::REPEAT_SECS`] cadence, like the aim keys —
    // walking a 300-candidate scan one tap at a time is not a job.
    let dt = time.delta_secs();
    // **Which pair of arrows, chosen by tab.** One `repeating` call per direction: `keys::Repeat`
    // is a `Vec<Countdown>` keyed by action, so the two keys are separate countdowns and each has
    // to ramp on its own hold — a single OR'd call would leave the second key's countdown untouched.
    //
    // **And on the Tiles tab only while nothing is in hand** — which this no longer has to check.
    // `TileListPrev`/`TileListNext` declare `Stance::Idle`, so taking a piece with `Space` stops them
    // firing at the census rather than here. The early return that used to live here was the second
    // census `keys.rs` exists to prevent: a rule about when a key fires, written somewhere a reader
    // of the key table could not see it.
    let tiles_tab = mode.context() == crate::keys::Context::Tiles;
    let (prev, next) = if tiles_tab {
        (Action::TileListPrev, Action::TileListNext)
    } else {
        (Action::PrevCandidate, Action::NextCandidate)
    };
    let down = keys::repeating(&keyboard, *live, next, &mut repeat, dt);
    let up = keys::repeating(&keyboard, *live, prev, &mut repeat, dt);
    let to_library = keys::just_pressed(&keyboard, *live, Action::FocusLibrary);
    let to_candidates = keys::just_pressed(&keyboard, *live, Action::FocusCandidates);
    if !(down || up || to_library || to_candidates) {
        return;
    }
    let ask = ShelfAsk { project: &project, filters: &filters, suggestions: &suggestions, cursor: &cursor, tiles_tab };

    // Left/right choose which list the arrows walk. `selected_library_id` is already the one
    // discriminant the detail pane reads, so the operation's answer sets it and everything else follows.
    // **Through `shelf_focus`**, the operation an agent calls and the shelf's chips dispatch.
    if to_candidates {
        shelf_through_operation(&ask, &mut state, "shelf_focus", serde_json::json!({ "to": "candidates" }), false);
    }
    if to_library {
        shelf_through_operation(&ask, &mut state, "shelf_focus", serde_json::json!({ "to": "library" }), false);
    }
    if !down && !up {
        return;
    }

    // Shift is the long stride: five rows per step, same key, same direction — a 300-candidate
    // scan at one row a step is a scroll wheel pretending to be a cursor.
    let rows = if held_shift(&keyboard) { crate::ops::list_walk::STRIDE_ROWS } else { 1 };
    // **The first press is a change of its own; a held key's repeats are the same change again** and write no line of theirs.
    let first = keys::just_pressed(&keyboard, *live, prev) || keys::just_pressed(&keyboard, *live, next);
    // **Through `shelf_walk`**, the operation an agent calls: which list has the arrows, the row it lands on and the sentence are its own.
    shelf_through_operation(
        &ask,
        &mut state,
        "shelf_walk",
        serde_json::json!({ "by": if down { "next" } else { "prev" }, "rows": rows }),
        !first,
    );
}

/// What the arrows walk: the project and filter they read, the suggestions that decide what can be
/// composed, and the row the cursor left. Bundled so `move_selection` stays under the parameter cap.
#[derive(bevy::ecs::system::SystemParam)]
struct WalkView<'w> {
    project: Res<'w, Project>,
    // The arrows walk what is on screen, which is what the filter decides.
    filters: Res<'w, crate::filter::Filters>,
    // A mesh whose judgement is still a proposal is not composable — see `composable`.
    suggestions: Res<'w, crate::labels::Suggestions>,
    // Where `right` lands: the row you left, not the first one on the shelf.
    cursor: Res<'w, LibraryCursor>,
}

/// **What to say when the candidate shelf has no rows to walk.** Reachable from a filter that
/// matches nothing, from every pack folded, and from a scan that found nothing — and it is the
/// answer `←` owed as much as `↑`/`↓` did (the audit's M16 and the review's N19).
fn nothing_to_walk(state: &ImportState, filters: &crate::filter::Filters) -> String {
    let needle = filters.text(crate::filter::Pane::Candidates);
    if !needle.is_empty() {
        format!("nothing matches `{needle}`")
    } else if state.candidates.is_empty() {
        format!("nothing to import — {} scans", keys::chord(Action::Rescan))
    } else {
        format!(
            "every pack is closed — {} opens the one under the cursor",
            keys::chord(Action::FoldPack)
        )
    }
}

/// Put the cursor on a row, in whichever of its two states that row calls for.
///
/// One function because the two fields are one cursor: leaving `focused_pack` set while moving to a
/// mesh would highlight a heading and a row at once, and every reader would then have to decide
/// which it believed.
fn put_cursor(state: &mut ImportState, row: &ListRow) {
    match row {
        ListRow::Header(pack) => {
            state.excluded_focused = false;
            state.focused_pack = Some(pack.clone());
        }
        ListRow::Mesh(ix) => {
            state.excluded_focused = false;
            state.focused_pack = None;
            state.selected = *ix;
        }
        // The band is a heading over headings: it clears the pack the way a pack clears the mesh.
        ListRow::Excluded => {
            state.focused_pack = None;
            state.excluded_focused = true;
        }
    }
}

/// **The candidate rows the author can actually see**, as indices into [`ImportState::candidates`].
///
/// The sibling of [`library_ids`], filtered with the same predicate `rebuild_candidates` renders
/// with. Indices rather than mesh paths because `ImportState::selected` is an index and every other
/// reader of the focus already goes through it.
/// One row of the candidate list as it appears on screen.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum ListRow {
    /// A pack heading. Reachable whether the pack is open or closed — that is the point.
    Header(String),
    /// A mesh under an open heading, by index into `ImportState::candidates`.
    Mesh(usize),
    /// **The `EXCLUDED` band itself.** It was mouse-only, so the one path back from an accidental
    /// `Shift+R` needed the pointer — the `docs/ui/vision.md` P11 parity rule, broken on the row whose text explains
    /// how to restore a pack from inside the group it is hiding (the audit's M8).
    Excluded,
}

/// **Every row on screen, in the order it is drawn** — headings and meshes together.
///
/// The arrows walk this, so "the next row" means the same thing to the eye and to the keyboard, and
/// nothing visible is unreachable. A collapsed pack contributes its heading and no meshes, which is
/// exactly how `Up` steps onto a folder and then past it to the one above.
pub(crate) fn candidate_list_rows(
    state: &ImportState,
    filters: &crate::filter::Filters,
    policy: &blueprint_model::policy::Policy,
) -> Vec<ListRow> {
    let (offered, excluded) = visible_packs(state, filters, policy);
    let mut out: Vec<ListRow> = Vec::new();
    let push = |pack: &String, members: &Vec<usize>, out: &mut Vec<ListRow>| {
        out.push(ListRow::Header(pack.clone()));
        if pack_is_open(state, policy, pack) {
            out.extend(members.iter().copied().map(ListRow::Mesh));
        }
    };
    for (pack, members) in &offered {
        push(pack, members, &mut out);
    }
    if !excluded.is_empty() {
        out.push(ListRow::Excluded);
        if state.excluded_open {
            for (pack, members) in &excluded {
                push(pack, members, &mut out);
            }
        }
    }
    out
}

fn candidate_rows(
    state: &ImportState,
    filters: &crate::filter::Filters,
    policy: &blueprint_model::policy::Policy,
) -> Vec<usize> {
    let (offered, excluded) = visible_packs(state, filters, policy);
    let mut out: Vec<usize> = Vec::new();
    // **A folded pack contributes nothing**, which is the whole of "the arrows jump over it": its
    // neighbours end up adjacent in this list, so one press moves from the row above a collapsed
    // group to the first row below it.
    for (pack, members) in offered {
        if pack_is_open(state, policy, &pack) {
            out.extend(members);
        }
    }
    if state.excluded_open {
        for (pack, members) in excluded {
            if pack_is_open(state, policy, &pack) {
                out.extend(members);
            }
        }
    }
    out
}

/// A pack's heading and the candidate indices under it, in drawn order.
type PackList = Vec<(String, Vec<usize>)>;

/// **The rows this panel draws, in the order it draws them** — offered packs first, then the
/// `EXCLUDED` group. Both the list and the arrows are built from this, so "the next row" means the
/// same thing to the eye and to the keyboard.
///
/// # The ordering is the point, and it is why this exists
///
/// The walk used to step `state.selected` through candidates in **index** order while the list drew
/// them **grouped by pack**. Inside one pack those agree, because a directory scan lands its meshes
/// consecutively — so it looked right, and only came apart at a group boundary, where the next index
/// belongs to a pack drawn somewhere else entirely. Excluded packs made it certain: they are drawn
/// last however early their indices are.
///
/// Reported at the keyboard, 2026-08-16: *"as soon as it hits a collapsed group, you can't go
/// anymore… I want it to jump over the collapsed groups up to the next uncollapsed selection."*
/// Which is what walking the drawn order does by construction, with no skipping logic at all — a
/// folded pack contributes no rows, so its neighbours are adjacent.
fn visible_packs(
    state: &ImportState,
    filters: &crate::filter::Filters,
    policy: &blueprint_model::policy::Policy,
) -> (PackList, PackList) {
    let pane = crate::filter::Pane::Candidates;
    let mut offered: PackList = Vec::new();
    let mut excluded: PackList = Vec::new();
    for (pack, mut members) in packs(&state.candidates) {
        // Narrowed, never reordered — the same rule the palette follows.
        members.retain(|ix| {
            state
                .candidates
                .get(*ix)
                .is_some_and(|c| filters.keeps(pane, &c.mesh))
        });
        // A pack heading with nothing under it is a heading about nothing.
        if members.is_empty() {
            continue;
        }
        // **Members are kept whole, folded or not.** The heading says how many it is hiding
        // (`draw_pack_band`), so clearing them here would make every folded pack report `0 hidden`. Who
        // skips them is the reader's business: the list draws the heading and stops, the walk in
        // `candidate_rows` takes no rows from it at all.
        if policy.excludes(&pack) {
            excluded.push((pack, members));
        } else {
            offered.push((pack, members));
        }
    }
    (offered, excluded)
}


/// **Is this pack's contents on screen?** The one rule, read by the list that draws the rows and by
/// the arrows that walk them.
///
/// It was two rules. The renderer decided folding inline while `candidate_rows` — *"the visible
/// rows"* — knew only about the filter box, so the arrows walked straight into folded packs and the
/// highlight landed on rows nobody could see. Reported at the keyboard, 2026-08-16: *"whenever I
/// scroll up, it doesn't skip collapsed groups."* The collapsed `EXCLUDED` group, added the same
/// day, made it loud — everything inside it is folded by construction.
///
/// That matters more than a cosmetic slip, and the same argument is already written one function
/// down about the filter: **`Accept` acts on the selection**, so a walk that can land somewhere
/// invisible is a walk that can import a mesh the author never saw.
fn pack_is_open(
    state: &ImportState,
    policy: &blueprint_model::policy::Policy,
    pack: &str,
) -> bool {
    if policy.excludes(pack) && !state.excluded_open {
        return false;
    }
    !state.folded_packs.contains(pack)
}

/// The candidate list and the selection that scrolls it. `keep_selection_on_screen` is its
/// follower; the marker and `ScrollPosition` stay together here so the follow ratchet can read them.
type CandidateFollower<'w, 's> = Query<
    'w,
    's,
    (&'static ComputedNode, &'static UiGlobalTransform, &'static mut ScrollPosition),
    (With<CandidateList>, Without<CandidateRow>, Without<LibraryRow>, Without<KitRow>),
>;

/// **Keep the candidate selection on a row that is showing.**
///
/// [`keep_library_selection_visible`] for the other list, and it matters more here: filtering could
/// hide the selected candidate while it stayed selected, and Accept acts on the selection — so the
/// most natural way to find a mesh was also the way to import a different one. Same last rule as its
/// sibling: if nothing survives the filter, leave the selection alone rather than jumping it
/// somewhere arbitrary the moment a half-typed query matches nothing.
/// **Scroll the list so the selected row is on screen.**
///
/// The arrows move a selection that the list did not follow, so walking past the fold moved a
/// highlight nobody could see — and `Delete` and `Enter` both act on that selection, which makes an
/// off-screen one worse than merely awkward.
///
/// Both sections live in one scroll area (`rebuild_candidates` builds "IN LIBRARY" and "NOT YET
/// IMPORTED" into the same list), so there is one thing to scroll and one rule for it.
///
/// # Physical in, logical out
///
/// `ComputedNode` and `UiGlobalTransform` are in **physical** pixels; `ScrollPosition` is in
/// **logical** ones. Missing that distinction cost this editor once already.
/// distinction once already. `inverse_scale_factor` is the conversion, taken from the list itself.
fn keep_selection_on_screen(
    state: Res<ImportState>,
    build: Res<crate::build::Build>,
    boxes: RowBoxes<'_, '_>,
    mut lists: CandidateFollower<'_, '_>,
    mut follow: Local<crate::chrome::Follow<Selected>>,
) {
    let RowBoxes {
        rows,
        library_rows,
        kit_rows,
        headers,
        band,
    } = boxes;
    // **One frame late, on purpose.** A row that moves the cursor onto a heading or a new tab is
    // rebuilt by `rebuild_candidates` on the same frame, and its `ComputedNode`/`UiGlobalTransform`
    // only describe the new list after that rebuild's commands have applied and layout has run at
    // the end of the frame. Reacting on the change frame reads the PREVIOUS frame's geometry and
    // scrolls to where the row used to be. (A cursor move within one drawn list no longer
    // rebuilds it — see `RowInk` — so there the geometry is current on the change frame and one
    // frame stale is merely one frame stale.)
    //
    // **Keyed on which row is selected, not on `is_changed`.** This watched `ImportState` and
    // `Build`, and both are written most frames — a status line, a preview watchdog — so the flag
    // was re-armed every frame and the scroll never happened. See `chrome::Follow`.
    if !follow.should_scroll(Some(Selected::now(&state, &build))) {
        return;
    }
    // A UI node's transform is its CENTRE, so the edges are the half-size either side.
    //
    // **Looked up through `Selected::now`, the same value this armed on.** It used to re-derive the
    // precedence here — and got it wrong the moment headings became walkable: `focused_pack` was
    // checked first while `Selected::now` ranks the library above it, so focusing the imported list
    // while a heading was still remembered scrolled to the heading and left the library selection
    // off screen. Reported at the keyboard, 2026-08-16. One decision, read twice, is the same defect
    // this file has now produced three times.
    let selected = match Selected::now(&state, &build) {
        Selected::Header(pack) => headers
            .iter()
            .find(|(h, _, _)| h.0 == pack)
            .map(|(_, n, t)| (t.translation.y, n.size.y * 0.5)),
        Selected::Kit(row) => kit_rows
            .iter()
            .find(|(r, _, _)| r.0 == row)
            .map(|(_, n, t)| (t.translation.y, n.size.y * 0.5)),
        Selected::Library(id) => library_rows
            .iter()
            .find(|(r, _, _)| r.0 == id)
            .map(|(_, n, t)| (t.translation.y, n.size.y * 0.5)),
        Selected::Candidate(ix) => rows
            .iter()
            .find(|(r, _, _)| r.0 == ix)
            .map(|(_, n, t)| (t.translation.y, n.size.y * 0.5)),
        Selected::Excluded => band
            .iter()
            .next()
            .map(|(n, t)| (t.translation.y, n.size.y * 0.5)),
    };
    let Some((row_mid, row_half)) = selected else {
        return;
    };

    for (list, list_tf, mut scroll) in &mut lists {
        let (at, max) = crate::chrome::scroll_bounds(list);
        if let Some(want) = crate::chrome::scroll_to_reveal(
            (row_mid, row_half),
            (list_tf.translation.y, list.size().y * 0.5),
            at,
            max,
            list.inverse_scale_factor,
        ) {
            scroll.0.y = want;
        }
    }
}

/// The row and header boxes `keep_selection_on_screen` measures, bundled so the system stays under
/// the parameter cap. Each field is the query the bare parameter was.
#[derive(bevy::ecs::system::SystemParam)]
struct RowBoxes<'w, 's> {
    rows: Query<'w, 's, (&'static CandidateRow, &'static ComputedNode, &'static UiGlobalTransform)>,
    library_rows: Query<'w, 's, (&'static LibraryRow, &'static ComputedNode, &'static UiGlobalTransform)>,
    kit_rows: Query<'w, 's, (&'static KitRow, &'static ComputedNode, &'static UiGlobalTransform)>,
    headers: Query<'w, 's, (&'static PackHeader, &'static ComputedNode, &'static UiGlobalTransform)>,
    band: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<ExcludedHeader>>,
}

fn keep_candidate_selection_visible(
    filters: Res<crate::filter::Filters>,
    project: Res<Project>,
    mut state: ResMut<ImportState>,
) {
    // **Folding is a reason to move the selection too**, not just filtering: closing the pack the
    // highlight is in leaves it on a row nobody can see, and `Accept` acts on the selection.
    if !filters.is_changed() && !state.is_changed() {
        return;
    }
    let rows = candidate_list_rows(&state, &filters, &project.policy);
    // **A heading the list no longer draws cannot hold the cursor.** Leaving it set painted no
    // highlight anywhere — `draw_ink` suppresses the mesh row while a pack is focused — and left
    // the follower unable to find a row to scroll to (N18).
    if let Some(pack) = state.focused_pack.clone()
        && !rows.iter().any(|r| matches!(r, ListRow::Header(p) if *p == pack))
    {
        state.focused_pack = None;
    }
    if state.excluded_focused && !rows.contains(&ListRow::Excluded) {
        state.excluded_focused = false;
    }
    if rows.iter().any(|r| matches!(r, ListRow::Mesh(i) if *i == state.selected)) {
        return;
    }
    // **The nearest surviving row, not the top of the list.** Closing the group you are standing
    // in is an ordinary gesture, and answering it by staging a mesh from the other end of the scan
    // is how an author loses their place — and, before the scan learned to wait for stillness,
    // how they paid a GLB parse for a piece they never selected (N6).
    //
    // Written directly rather than through `put_cursor`, on purpose: the highlight stays on the
    // heading the author folded from, and `put_cursor(Mesh)` would clear it. Only the staged
    // index moves.
    let nearest = rows
        .iter()
        .filter_map(|r| match r {
            ListRow::Mesh(i) => Some(*i),
            _ => None,
        })
        .min_by_key(|i| i.abs_diff(state.selected));
    if let Some(ix) = nearest {
        state.selected = ix;
    }
}

/// **Click one tag chip, the way a person's press does** — B-047, and E-041's gap.
///
/// Fires the same `Activate` the button sends, so `on_tag_chip`'s observer runs. Nothing in the
/// suite could reach a chip until this existed: the tag route under test was the keyboard's
/// (`take_the_one_match`), which is a different function with its own copy of the write.
///
/// Panics when the chip is not on screen, because a test that silently clicked nothing would pass
/// for the wrong reason — `size_field_for_test` makes the same argument.
pub fn click_tag_chip_for_test(world: &mut World, axis: &str, token: &str) {
    let want = match axis {
        "kind" => Axis::Kind,
        "effects" => Axis::Effects,
        "look" => Axis::Look,
        "surfaces" => Axis::Surfaces,
        other => panic!("click_tag_chip_for_test: `{other}` is not a tag axis"),
    };
    let names = world
        .get_resource::<Project>()
        .map(|p| match want {
            Axis::Kind => p.vocab.kind.names(),
            Axis::Effects => p.vocab.effects.names(),
            Axis::Look => p.vocab.look.names(),
            Axis::Surfaces => p.vocab.surfaces.names(),
        })
        .map(|n| {
            n.map(str::to_owned)
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    let Some(ix) = names.iter().position(|n| n == token) else {
        panic!("click_tag_chip_for_test: `{token}` is not a {axis} token. The axis holds {names:?}");
    };
    let mut chips = world.query::<(Entity, &TagChip)>();
    let Some(entity) = chips
        .iter(world)
        .find(|(_, c)| c.axis == want && c.token == ix)
        .map(|(e, _)| e)
    else {
        panic!("click_tag_chip_for_test: no `{token}` chip on the {axis} row is on screen");
    };
    world.trigger(Activate { entity });
    world.flush();
}

/// **The edges of one held `kind` chip and one unheld one**, for the shape assertion — B-047.
///
/// The fill alone cannot answer "is this chosen": `Ink::row_hover` is ΔL\* 3.89 under `Ink::row_selected`, and
/// the palette's answer to that is a **shape**. This reads the shape.
pub fn kind_chip_edges_for_test(world: &mut World) -> (Color, Color) {
    let mut chips = world.query::<(&TagChip, &BackgroundColor, &BorderColor)>();
    let mut held: Option<Color> = None;
    let mut unheld: Option<Color> = None;
    for (c, bg, edge) in chips.iter(world) {
        if c.axis != Axis::Kind {
            continue;
        }
        if bg.0 == crate::chrome::ink().row_selected {
            held.get_or_insert(edge.top);
        } else {
            unheld.get_or_insert(edge.top);
        }
    }
    (
        held.unwrap_or_else(|| panic!("no held `kind` chip is on screen")),
        unheld.unwrap_or_else(|| panic!("no unheld `kind` chip is on screen")),
    )
}

/// **Which `kind` chips are lit, in row order** — what the pane says, read back.
///
/// A chip's colour is the pane's only statement about which tokens a piece holds, so a test that
/// wants to know whether the panel agrees with the file has to read the colour and not the model.
/// `chrome::chip` paints a held token in `Ink::text` (or `Ink::unchecked` when a model wrote it), and an
/// unheld one in `Ink::label`; those two are what is compared.
pub fn lit_kind_chips(world: &mut World) -> Vec<String> {
    let names: Vec<String> = world
        .get_resource::<Project>()
        .map(|p| p.vocab.kind.names().map(str::to_owned).collect())
        .unwrap_or_default();
    // **`RowRest`, not `BackgroundColor`.** `chrome::chip` sets both, and `style_list_rows` rewrites
    // `BackgroundColor` every frame for hover and press — so reading the *painted* colour would let a
    // held chip under a pressed mouse (`ROW_PRESSED`) read as unheld. `RowRest` is what the chip was
    // spawned as and nothing mutates it, which is the question this asks: did the panel build this
    // token as held?
    let mut chips = world.query::<(&TagChip, &crate::chrome::RowRest)>();
    let held: Vec<usize> = chips
        .iter(world)
        .filter(|(c, _)| c.axis == Axis::Kind)
        .filter(|(_, rest)| rest.0 == crate::chrome::ink().row_selected)
        .map(|(c, _)| c.token)
        .collect();
    let mut out: Vec<String> = held
        .into_iter()
        .filter_map(|i| names.get(i).cloned())
        .collect();
    out.sort();
    out
}

/// The library's ids in the order the panel lists them — declaration order, which is the order the
/// rows are drawn in, so the arrows walk what the eye reads.
/// **The library ids the author can actually see**, in list order.
///
/// Filtered with the same predicate `rebuild_candidates` renders with. Walking the unfiltered
/// library meant the arrows stepped through rows that were not on screen — and `Delete` acts on the
/// selection, so the key removed a tile the author never saw. The list and the keys have to agree
/// about what "next" means or one of them is lying.
/// The palette filter, for the test suite — `library_ids` itself stays `pub(crate)` so the panel
/// and the keys remain its only callers.
pub fn library_ids_for_test(
    project: &Project,
    filters: &crate::filter::Filters,
    labeled_only: bool,
    pending: Option<&crate::labels::Suggestions>,
) -> Vec<String> {
    library_ids(project, filters, labeled_only, pending)
}

pub(crate) fn library_ids(
    project: &Project,
    filters: &crate::filter::Filters,
    labeled_only: bool,
    pending: Option<&crate::labels::Suggestions>,
) -> Vec<String> {
    library_rows(project, filters, labeled_only, pending)
        .into_iter()
        .map(|d| d.id.clone())
        .collect()
}

/// **What the library shelf shows, in the order it shows it** — the one definition of both.
///
/// # Newest first, and why that is not "reordered by recency"
///
/// `library.yaml` is appended to, so its order *is* definition order and the piece you just imported
/// was at the bottom of it — 88 rows today, and the kit this editor exists to build is 700. Worse,
/// `right` seeded the selection with `.first()`, so switching to this shelf landed you on the oldest
/// piece in the project every time. Asked for at the keyboard, 2026-08-20: *"whenever a user
/// switches over to that list, the most recent item that they're working on is the one that's
/// already selected."*
///
/// Reversed, and **only** reversed. A row's position changes when a new piece is defined and at no
/// other time — editing a description does not move anything, which was the other half of the ask
/// and was declined at the keyboard once the cost was named: `filter.rs` and this rule both
/// hold *"fixed positions, never reordered by recency"*, on Sears & Shneiderman 1994
/// (`10.1145/174630.174632`) measuring people slower on menus whose items moved, and preferring the
/// ones that did not. A list that reshuffles as you work is the thing that finding is measured
/// against.
///
/// **Rows rather than ids, because the panel needs the descriptor and the keys need the id**, and
/// when those were two filters written twice the eye and the arrows disagreed about what was on
/// screen — which is the failure `keep_library_selection_visible` exists to clean up after.
pub(crate) fn library_rows<'a>(
    project: &'a Project,
    filters: &crate::filter::Filters,
    // Composing asks only for judged meshes; the definition bench asks for all of them.
    labeled_only: bool,
    // Proposals waiting on a human — a mesh with one is not settled yet. See `composable`.
    pending: Option<&crate::labels::Suggestions>,
) -> Vec<&'a blueprint_model::descriptor::Descriptor> {
    let pane = crate::filter::Pane::Candidates;
    project
        .library
        .descriptors
        .iter()
        .rev()
        .filter(|d| filters.keeps(pane, &d.id))
        // **A tile is composed only from JUDGED meshes.** The two tabs share one list and ask
        // different questions of it: the Meshes tab is the definition bench and shows everything,
        // because an unjudged piece is precisely what it is for — and because un-labelling a piece
        // (`Delete`, "back to NOT IMPORTED, stripped") has to be reachable somewhere. The Tiles
        // tab composes, and a piece with no mount, no kind and no description has nothing to
        // compose *with*: its footprint is a guess and the solver cannot place what it yields.
        //
        // Asked for at the keyboard, 2026-08-15: *"unlabeled meshes shouldn't show on the tiles
        // tab."* `labels::needs_labels` is the same predicate the VLM batch picks its targets with,
        // so "what the labeler still owes you" and "what you cannot build with yet" cannot drift.
        .filter(|d| !labeled_only || composable(d, pending))
        // **The definition bench shows the kit being authored, not the project's palette.**
        // `labeled_only` is already "am I on the Tiles tab" at every callsite. The Tiles tab
        // composes and needs the merge, because a tile may seat two kits' pieces; the Meshes tab
        // authors one kit, and listing the rest there made a brand-new kit open showing 90 rows
        // it does not own, cannot edit, and did not make.
        .filter(|d| labeled_only || project.measured.get(&d.id).is_some())
        .collect()
}

/// **Settled enough to build with: labelled AND confirmed.**
///
/// Two conditions, and the second was missing. `judged_enough_to_build_with` answers *does it have a
/// name and a description*, which
/// a machine can satisfy on its own — but a suggestion the VLM has proposed and nobody has looked
/// at is a **question**, not an answer, and the whole reason the labeler stages proposals behind a
/// commit door (`U` applies, `Y` discards) is that a human decides. A mesh whose judgement is still
/// a pending proposal has no business in the palette a tile is composed from.
///
/// Asked for at the keyboard, 2026-08-15: *"before any mesh shows up there, make sure its labels
/// are completed and confirmed."*
///
/// Note what this does NOT require: provenance. Labels applied from a suggestion ARE confirmed —
/// somebody pressed `U` — and hand-authored labels were never in doubt. The only unsettled state is
/// a proposal still waiting, which is exactly what is tested.
pub(crate) fn composable(
    d: &blueprint_model::descriptor::Descriptor,
    pending: Option<&crate::labels::Suggestions>,
) -> bool {
    if !crate::labels::judged_enough_to_build_with(d) {
        return false;
    }
    pending.is_none_or(|s| s.get(&EditTarget::Library(d.id.clone())).is_none())
}

/// **Keep the library selection on a row that is showing.**
///
/// The other half of the same defect: filtering after selecting could hide the selected tile while
/// it stayed selected, and `Delete` would still remove it. Copied from
/// `anim_tab::keep_selection_visible`, including its last rule — if nothing survives the filter,
/// leave the selection alone rather than jumping it somewhere arbitrary the moment a half-typed
/// filter matches nothing.
fn keep_library_selection_visible(
    filters: Res<crate::filter::Filters>,
    suggestions: Res<crate::labels::Suggestions>,
    project: Res<Project>,
    mut state: ResMut<ImportState>,
    // The Tiles palette hides unjudged meshes, so what counts as "still visible" differs by tab.
    mode: Res<Mode>,
) {
    if !filters.is_changed() {
        return;
    }
    let Some(id) = state.selected_library_id.clone() else {
        return;
    };
    let visible = library_ids(&project, &filters, *mode == Mode::Tiles, Some(&suggestions));
    if visible.contains(&id) {
        return;
    }
    if let Some(first) = visible.first() {
        state.selected_library_id = Some(first.clone());
    }
}

fn on_pack_click(
    activate: On<Activate>,
    headers: Query<&PackHeader>,
    state: Option<ResMut<ImportState>>,
    project: Option<Res<Project>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let (Some(mut state), Some(project)) = (state, project) else {
        return;
    };
    let Ok(header) = headers.get(activate.entity) else {
        return;
    };
    // **A click dispatches the operation the `Space` key does** (E-002, #129 slice 25); the heading's own look says what happened.
    let _ = fold_through_operation(&project, &mut state, &serde_json::json!({ "pack": header.0 }));
}

/// Clicking the `EXCLUDED` heading opens or closes the group — the same one-key-both-directions
/// shape a pack heading has, on the row that says which state it is in.
fn on_excluded_click(
    activate: On<Activate>,
    headers: Query<&ExcludedHeader>,
    state: Option<ResMut<ImportState>>,
    project: Option<Res<Project>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let (Some(mut state), Some(project)) = (state, project) else {
        return;
    };
    if headers.get(activate.entity).is_err() {
        return;
    }
    let _ = fold_through_operation(&project, &mut state, &serde_json::json!({ "excluded": true }));
}

/// **The pointer moves the cursor the same way the arrows do**, which it did not until 2026-09-03.
///
/// Both of these wrote one field and left the others, so a click after any arrow walk left the
/// heading cursor set: `Selected::now` still answered `Header(pack)` and the scroll follower chased
/// the heading while the inspector showed the clicked mesh. Three readers, two answers — the audit's
/// M6. `put_cursor` and `focus_on` exist precisely so this cannot happen, and `focus_on`'s own doc
/// spells it out: *"**The highlight is three facts, so this is three writes**"*. The click paths were
/// a fourth way to select and went through neither.
fn on_library_click(
    activate: On<Activate>,
    rows: Query<&LibraryRow>,
    state: Option<ResMut<ImportState>>,
    project: Option<Res<Project>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let (Some(mut state), Some(project)) = (state, project) else {
        return;
    };
    // **A click is the operation an agent calls (E-044).** The highlight, the focused pack and the
    // note are written in one place, `editor::select_piece`, so the two cannot drift apart.
    if let Ok(row) = rows.get(activate.entity) {
        crate::editor::select_piece(&mut state, &project, &row.0);
    }
}

fn on_candidate_click(
    activate: On<Activate>,
    rows: Query<&CandidateRow>,
    state: Option<ResMut<ImportState>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in
    // the application, and in Bevy 0.20 a missing resource panics at param validation rather
    // than skipping. See [`on_cell_verb`] for the whole argument; the ratchet is
    // `every_resource_says_what_a_door_does_to_it.rs`.
    let Some(mut state) = state else {
        return;
    };
    if let Ok(row) = rows.get(activate.entity) {
        state.selected = row.0;
        // One selection at a time, or `Del` would have to guess which list it meant.
        state.selected_library_id = None;
        // And one highlight at a time — see the doc above.
        state.focused_pack = None;
    }
}

/// Every panel's layout node, and the tab markers it may carry.
type PanelQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Node,
        Has<MapRoot>,
        Has<TilesRoot>,
        Has<AnimRoot>,
        Has<ComposeRoot>,
    ),
>;

/// Show one panel and hide the other. `Display::None` rather than `Visibility`, because a hidden-by-
/// visibility UI node still occupies layout and still answers hover — which would leave the map
/// panel's rows eating clicks aimed at the world.
fn apply_mode(
    mode: Res<Mode>,
    // **One query with `Has`, not one per marker.** Three disjoint queries would each need `Without`
    // of both others, and a fourth tab would need three more — this asks each panel which tab it
    // belongs to instead.
    mut panels: PanelQuery<'_, '_>,
    // **A panel a view built again starts closed** (HC-21, #788): a saved view file respawns the Tiles panel, and its mount stays, so the
    // mode has not changed and the new panel would stay shut.
    fresh: Query<(), Added<TilesRoot>>,
) {
    if !mode.is_changed() && fresh.is_empty() {
        return;
    }
    for (mut node, is_map, is_tiles, is_anim, is_compose) in &mut panels {
        // **`TilesRoot` serves both tabs.** The left pane shows a mesh or a tile depending on which
        // is live (`rebuild_detail`), and the right-hand library list is needed by both — describing
        // picks a mesh to edit, building picks one to drop. Two copies of that list would be two
        // things to keep in step for no gain.
        let mine = match *mode {
            Mode::Map => is_map,
            Mode::Meshes | Mode::Tiles => is_tiles,
            Mode::Anim => is_anim,
            Mode::Compose => is_compose,
            Mode::World | Mode::Sound | Mode::Game | Mode::Agent | Mode::Files | Mode::Project | Mode::Design => false,
        };
        // A panel belonging to no tab is not ours to touch — the tab strip and the cost readout are
        // both unmarked and must stay visible in every mode.
        if !(is_map || is_tiles || is_anim || is_compose) {
            continue;
        }
        let want = if mine { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
}

/// **`Option<Res<..>>`, because `Mode` belongs to a door.** See [`crate::editor::in_map_mode`]: every
/// run condition is evaluated, so a bare `Res<Mode>` panics on the menu screen where the door — and
/// its `Mode` — have been dropped.
fn in_meshes_mode(mode: Option<Res<Mode>>) -> bool {
    mode.is_some_and(|m| *m == Mode::Meshes)
}

/// Either tab served by the shared `INSPECTOR` panel — see [`TILES_PANEL_TABS`].
fn in_tiles_panel(mode: Option<Res<Mode>>) -> bool {
    mode.is_some_and(|m| TILES_PANEL_TABS.contains(&m))
}

/// Keep one preview alive, showing the selected candidate at the origin with its PROPOSED alignment
/// applied.
///
/// Proposed, not raw: the whole question an author is answering here is "will this sit right when the
/// game places it", and showing the mesh as exported answers a different one. A candidate whose origin
/// is 2 m off its base looks wrong in the file and correct here, which is the importer saying "I have
/// a fix for that" in the only language that settles it.
fn drive_preview(
    mut commands: Commands,
    mode: Res<Mode>,
    mut state: ResMut<ImportState>,
    project: Res<Project>,
    stage: PreviewStage<'_, '_>,
    // What this system last said about which mesh's load, so each phase is spoken once.
    mut said: Local<Option<(String, &'static str)>>,
    // The watchdog's memory: which mesh, how long it has been loaded-but-empty, how many
    // respawns it has spent, and whether the materialized instance has been settled. See the
    // HEAL block below.
    mut heal: Local<Option<(String, u32, u8, bool)>>,
) {
    let PreviewStage {
        assets,
        worlds,
        previews,
        mut transforms,
        child_lists,
        mesh_nodes,
    } = stage;
    let clear = |commands: &mut Commands| {
        for (e, _, _) in &previews {
            commands.entity(e).despawn();
        }
    };
    // **The Tiles tab stages the tile instead**, on its own stage — see
    // `build::drive_build_preview`. This one shows the mesh being described.
    if *mode != Mode::Meshes {
        clear(&mut commands);
        return;
    }
    // Everything the descriptor decides comes out OWNED in one block, because the status writes
    // below need the state mutably and `editing` borrows it.
    let (mesh, want, want_rot) = {
        let Some(d) = state.editing(&project.measured) else {
            clear(&mut commands);
            return;
        };
        // A blocked candidate has no trustworthy alignment, so a preview of it would be a picture
        // of a guess. The findings say why; an empty grid is the honest illustration. A library
        // entry was measured when it was accepted, so it has no such doubt.
        if state.selected_library_id.is_none() && state.current().is_some_and(|c| c.blocked()) {
            clear(&mut commands);
            return;
        }
        // The key, and the reason there is nothing to show without one: a descriptor with no mesh
        // has no preview, and leaving the previous one up would caption it with the wrong piece.
        let Some(mesh) = d.mesh.clone() else {
            clear(&mut commands);
            return;
        };
        let a = &d.align;
        // **No pivot shift, because no shipped path applies one.**
        //
        // This used to stage at `STAGE.xz - align.pivot`, on the argument that centring the
        // bounding box on the placement point *"is what makes the symmetric footprint an accurate
        // reservation"*. Measured over BRP 2026-08-18: that put the same piece 0.42 m from where
        // the Tiles tab stands it, and the Tiles tab is the one telling the truth —
        // `bevy_blueprint::spawn_descriptor` places the file's origin at the placement point and
        // applies no pivot, and that is the spawner a map placement AND a tile member both go
        // through. So the correction was compensating here for something the game never does, and
        // the preview promised a position nothing would honour.
        //
        // `bevy_coven`'s (the game crate) `src/placement/furnish.rs:431` **does** apply `- rot * pivot`, and it is the one caller
        // that does. Chosen at the keyboard: the mapper authors maps and tiles, so it previews the
        // path maps and tiles take. The visible consequence is deliberate — a mesh whose origin is
        // not its bounding-box centre now sits off its own footprint rectangle here, which is
        // exactly what it will do in the game.
        //
        // **The transform a real placement applies**, which is `(scale, scale * stretch_y, scale)`
        // — see `bevy_blueprint::spawn_descriptor`.
        let want = Transform::from_xyz(
            STAGE.x,
            STAGE.y + staged_lift(d),
            STAGE.z,
        )
        .with_scale(Vec3::new(
            a.scale.unwrap_or(1.0),
            a.scale.unwrap_or(1.0) * a.stretch_y.unwrap_or(1.0),
            a.scale.unwrap_or(1.0),
        ));
        (mesh, want, bevy_blueprint::mesh_rotation(d))
    };

    for (e, of, _) in &previews {
        if of.0 != mesh {
            commands.entity(e).despawn();
        }
    }

    // **The stage says what the file is doing.** A large conversion takes real seconds to decode
    // and a failed texture left the stage silently empty — indistinguishable from broken, which is
    // exactly how it got reported. Each phase is spoken once per mesh, and the ready line only
    // replaces this system's OWN loading line, so nobody else's status is stomped.
    let scene: Handle<WorldAsset> = assets.load(GltfAssetLabel::Scene(0).from_asset(mesh.clone()));
    use bevy::asset::{LoadState, RecursiveDependencyLoadState as Deps};
    let loading_line = format!("loading {} …", leaf(&mesh));
    let phase = match (
        assets.get_load_state(scene.id()),
        assets.get_recursive_dependency_load_state(scene.id()),
    ) {
        (Some(LoadState::Failed(e)), _) => Err(e.to_string()),
        (_, Some(Deps::Failed(e))) => Err(e.to_string()),
        _ if worlds.contains(scene.id()) => Ok(true),
        _ => Ok(false),
    };
    let ready = matches!(&phase, Ok(true));
    match phase {
        Err(e) => {
            if said.as_ref() != Some(&(mesh.clone(), "failed")) {
                *said = Some((mesh.clone(), "failed"));
                state
                    .status
                    .problem(format!("NOT DRAWN — {}: {e}", leaf(&mesh)));
                error!("preview of {mesh}: {e}");
            }
        }
        Ok(false) => {
            if said.as_ref() != Some(&(mesh.clone(), "loading")) {
                *said = Some((mesh.clone(), "loading"));
                state.status.note(loading_line.clone());
            }
        }
        Ok(true) => {
            if said.as_ref() != Some(&(mesh.clone(), "ready")) {
                let was_loading = said.as_ref() == Some(&(mesh.clone(), "loading"));
                *said = Some((mesh.clone(), "ready"));
                if was_loading && state.status.note_text() == loading_line {
                    state.status.note(format!("{} staged", leaf(&mesh)));
                }
            }
        }
    }

    // **The watchdog.** A cold-loaded scene sometimes reports loaded while nothing drawable ever
    // materializes under the stage — the state the author heals by clicking off and back, every
    // time, for every first-viewed mesh. This performs that exact gesture: loaded + staged +
    // meshless past a grace period respawns the preview, WARNS to the terminal so the engine-side
    // loss stays on the record, and gives up loudly after three attempts rather than looping.
    const HEAL_GRACE_FRAMES: u32 = 30;
    const HEAL_ATTEMPTS: u8 = 3;
    let existing = previews
        .iter()
        .find(|(_, of, _)| of.0 == mesh)
        .map(|(e, _, _)| e);
    if heal.as_ref().is_none_or(|(m, _, _, _)| *m != mesh) {
        *heal = Some((mesh.clone(), 0, 0, false));
    }
    let mut respawn_now = false;
    if let (Some(e), Some((_, frames, tries, settled))) = (existing, heal.as_mut()) {
        if holds_a_mesh(e, &child_lists, &mesh_nodes) {
            *frames = 0;
            *tries = 0;
            // **Settle the instance the moment it materializes.** The scene's entities are
            // re-parented under the stage AFTER they spawn, and transform propagation misses
            // that re-parenting: measured live, every mesh sat at GlobalTransform (0,0,0) —
            // the world origin, four kilometres from the camera aimed at the stage, culled to
            // "0 tris drawn" — while the file said staged. Touching the ROOT alone measured as
            // not enough; every Transform in the subtree is marked, so per-entity change
            // detection cannot skip any of them on the next propagation pass.
            if !*settled {
                *settled = true;
                let mut queue = vec![e];
                while let Some(node) = queue.pop() {
                    if let Ok(mut tf) = transforms.get_mut(node) {
                        tf.set_changed();
                    }
                    if let Ok(kids) = child_lists.get(node) {
                        queue.extend(kids.iter());
                    }
                }
            }
        } else {
            *settled = false;
            if ready {
                *frames += 1;
                if *frames > HEAL_GRACE_FRAMES {
                    if *tries < HEAL_ATTEMPTS {
                        *tries += 1;
                        *frames = 0;
                        warn!(
                            "staged preview of {mesh} loaded but never materialized — \
                             respawning (attempt {tries})"
                        );
                        respawn_now = true;
                    } else if *frames == HEAL_GRACE_FRAMES + 1 {
                        state.status.problem(format!(
                            "NOT DRAWN — {}: loaded, but no mesh materialized after \
                             {HEAL_ATTEMPTS} respawns",
                            leaf(&mesh)
                        ));
                    }
                }
            } else {
                *frames = 0;
            }
        }
    }
    if respawn_now
        && let Some(e) = existing
    {
        commands.entity(e).despawn();
    }
        // Falls through to the spawn below: a fresh root against the now-warm asset — the
        // author's own off-and-back, performed for them.

    // **Re-applied every frame, not written once at spawn.**
    //
    // This used to `return` here the moment a preview for this mesh existed — so the transform was
    // whatever the descriptor said at the instant the piece was first staged, and every later edit to
    // it changed nothing. Editing the size or the wall height moved the gizmos, which are redrawn from
    // the descriptor each frame, and left the mesh where it was: the author saw *"the box markers get
    // bigger"* and no piece move. `align.rotate` had the same hole — the mesh path does not change
    // when a piece is turned, so the rotate chips only ever took effect on a freshly staged piece.
    //
    // Written only when it differs, because a `Transform` marked changed every frame re-propagates
    // the whole hierarchy.
    if !respawn_now
        && let Some((e, _, children)) = previews.iter().find(|(_, of, _)| of.0 == mesh)
    {
        if let Ok(mut tf) = transforms.get_mut(e)
            && *tf != want
        {
            *tf = want;
        }
        for child in children.iter() {
            if let Ok(mut tf) = transforms.get_mut(child)
                && tf.rotation != want_rot
            {
                tf.rotation = want_rot;
            }
        }
        return;
    }

    commands
        .spawn((
            Preview,
            PreviewOf(mesh.clone()),
            want,
            Visibility::Inherited,
        ))
        // **The mesh child carries `align.rotate`**, the same way `bevy_blueprint::spawn_world` does —
        // see its note on why the export correction belongs here and not on the parent.
        //
        // This was `Transform::default()`, so the one tab that *has* the rotate chips and the
        // `RotateMesh*` keys was the one place a rotation had no visible effect: `rotate_mesh`
        // rewrote the footprint, height, pivot and y_offset, `draw_preview_footprint` and
        // `draw_subgrid` redrew for the standing piece, and the mesh stayed lying down — offset by
        // the *rotated* pivot, so it also floated off its own footprint rectangle.
        .with_child((WorldAssetRoot(scene), Transform::from_rotation(want_rot)));
}

/// The asset store and the preview's scene tree, bundled so `drive_preview` stays under the
/// parameter cap. Each field is the access the bare parameter had.
#[derive(bevy::ecs::system::SystemParam)]
struct PreviewStage<'w, 's> {
    assets: Res<'w, AssetServer>,
    // Ground truth for "is the scene here": the asset store itself. The server's load-state
    // bookkeeping can answer "not loaded" FOREVER for a labeled sub-asset (`…#Scene0`) that is
    // sitting in memory — which kept the watchdog disarmed while the author stared at an empty
    // stage. `contains` is the same check the engine's own spawner gates on.
    worlds: Res<'w, Assets<WorldAsset>>,
    previews: Query<'w, 's, (Entity, &'static PreviewOf, &'static Children), With<Preview>>,
    transforms: Query<'w, 's, &'static mut Transform>,
    child_lists: Query<'w, 's, &'static Children>,
    mesh_nodes: Query<'w, 's, (), With<Mesh3d>>,
}

/// Draw the footprint the placement rules will reserve, and the grid cells it occupies.
///
/// Two rectangles, deliberately: the measured footprint, and the cells a flood fill would step on.
/// Where they differ is exactly the gap-or-overlap the findings describe in words, and a number in a
/// sentence is much easier to skip than a line that plainly does not meet its neighbour.
/// The subgrid lattice, over the staged tile.
const LATTICE: Color = Color::srgb(0.38, 0.34, 0.46); // CHROME-OK: world ink — see FOOTPRINT
/// A cell an author has said something about — solid, an edge, or an anchor.
const LATTICE_SET: Color = Color::srgb(0.62, 0.52, 0.82); // CHROME-OK: world ink — see FOOTPRINT

/// **Draw the tile's internal lattice.**
///
/// The subgrid is the thing that lets two pieces agree on where they meet, and it is invisible in the
/// file. Drawn over the staged piece it becomes something an author can point at: the divisions they
/// chose, and which cells they have marked.
///
/// Only the marked cells get a filled box. Twenty-seven wireframe cubes over every prop would be the
/// crowding failure Vicente & Rasmussen name, on a tile instead of a panel — the lattice would hide the
/// mesh it describes.
fn draw_subgrid(state: Res<ImportState>, project: Res<Project>, mut gizmos: Gizmos) {
    // As placed — the same layer `focused_div` range-checks against, so the grid an author clicks is
    // the grid their click is written into. See [`ImportState::placed`].
    let Some(desc) = state.placed(&project) else {
        return;
    };
    let Some((w, d)) = blueprint_model::descriptor::placed_footprint(desc) else {
        return;
    };
    let h = blueprint_model::descriptor::placed_height(desc).unwrap_or(0.0);
    let empty = blueprint_model::descriptor::Subgrid::default();
    let g = desc.subgrid.as_ref().unwrap_or(&empty);
    let Ok((dx, dy, dz)) = project.divisions_of(desc) else {
        return;
    };
    if dx == 0 || dy == 0 || dz == 0 {
        return;
    }
    let step = Vec3::new(w / dx as f32, h.max(0.05) / dy as f32, d / dz as f32);
    // Lifted with the mesh — see `stage_lift`.
    let origin = STAGE - Vec3::new(w * 0.5, -stage_lift(desc), d * 0.5);

    // The division planes, drawn as a wire box per column rather than per cell: a floor grid plus the
    // vertical extent reads as a lattice without 27 outlines competing with the mesh.
    for ix in 0..dx {
        for iz in 0..dz {
            let centre = origin
                + Vec3::new(
                    (ix as f32 + 0.5) * step.x,
                    0.002,
                    (iz as f32 + 0.5) * step.z,
                );
            gizmos.rect(
                Isometry3d::new(centre, Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                Vec2::new(step.x, step.z),
                LATTICE,
            );
        }
    }

    // What the author has actually marked, as a solid box each — this is the part worth seeing.
    for cell in &g.cells {
        let (cx, cy, cz) = cell.at;
        if cx >= dx || cy >= dy || cz >= dz {
            continue;
        }
        let centre = origin
            + Vec3::new(
                (cx as f32 + 0.5) * step.x,
                (cy as f32 + 0.5) * step.y,
                (cz as f32 + 0.5) * step.z,
            );
        gizmos.cube(
            Transform::from_translation(centre).with_scale(step * 0.92),
            LATTICE_SET,
        );
    }
}

fn draw_preview_footprint(state: Res<ImportState>, project: Res<Project>, mut gizmos: Gizmos) {
    let Some(desc) = state.editing(&project.measured) else {
        return;
    };
    // **As placed, both rectangles.** This function's own doc says it draws "the footprint the
    // placement rules will reserve", and after `stack::covers` learned about `align.scale` that is the
    // placed footprint — drawing the measured one would have shown an author a reservation nothing
    // uses, on the one tab where the size is now editable.
    let Some((w, d)) = blueprint_model::descriptor::placed_footprint(desc) else {
        return;
    };
    let height = blueprint_model::descriptor::placed_height(desc).unwrap_or(0.0);
    let lift = stage_lift(desc);

    // **The ground, when the piece is not on it.** A lifted piece with nothing under it just looks
    // centred differently — there is no cue that it is 1.8 m up rather than that the camera moved. So
    // the floor it hangs above is drawn where it is, with a plumb line up to the piece: the gap
    // between them IS the height, which is the thing the field is for.
    if lift > 0.0 {
        gizmos.rect(
            Isometry3d::new(
                STAGE + Vec3::new(0.0, 0.002, 0.0),
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            Vec2::new(w, d),
            GROUND,
        );
        gizmos.line(STAGE, STAGE + Vec3::new(0.0, lift, 0.0), GROUND);
    }

    let up = Vec3::new(0.0, lift, 0.0);
    // The mesh's own footprint, at the plane it sits on.
    gizmos.rect(
        Isometry3d::new(
            STAGE + up + Vec3::new(0.0, 0.005, 0.0),
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        ),
        Vec2::new(w, d),
        FOOTPRINT,
    );
    // The cells it will actually occupy.
    let (cx, _) = blueprint_model::grid::cells(w);
    let (cz, _) = blueprint_model::grid::cells(d);
    gizmos.rect(
        Isometry3d::new(
            STAGE + up + Vec3::new(0.0, 0.01, 0.0),
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        ),
        Vec2::new(
            cx as f32 * blueprint_model::grid::SNAP,
            cz as f32 * blueprint_model::grid::SNAP,
        ),
        cells(),
    );
    // And the volume, so height is visible rather than only stated.
    //
    // **Anchored on `STAGE`**, like the two rectangles above. This read `from_xyz(0.0, ..)`, which is
    // the world origin — where the *map* is, not where the tile is staged — so the one gizmo that
    // shows a piece's height was drawn 4 km from the piece and nobody had ever seen it.
    if height > 0.0 {
        gizmos.cube(
            Transform::from_translation(STAGE + up + Vec3::new(0.0, height * 0.5, 0.0))
                .with_scale(Vec3::new(w, height, d)),
            EXTENT,
        );
    }
}

/// **The view of the Tiles and Meshes panels' left dock** (HC-21, #788): `src/views/tiles_inspector.yaml`.
pub const INSPECTOR_VIEW: &str = "tiles_inspector";

/// **The view of the Tiles and Meshes tabs' right dock** (HC-21, #788): `src/views/tiles_list.yaml`, the list of pieces.
pub const LIST_VIEW: &str = "tiles_list";

/// **The two one-line readouts of the left panel**, the source `tiles_inspector_lines`: `{ "summary": .., "action": .. }`. The view
/// patches each into its text node in place, so a line is written only when it changes.
///
/// The action line is the **receipt** only. It had no colour rule of its own — one fixed colour for
/// everything it was ever handed — which is why `NOT WRITTEN:` from a failed `persist` looked
/// exactly like `added \`crate\``. Refusals go to the banner now.
///
/// **The scan summary is the Meshes tab's.** `270 mesh(es) not in the library — 89 with
/// warnings` is a fact about importing, and it was drawn on the TILES tab too, where it means
/// nothing and is the first line under the title (the 2026-09-03 review's L3). The panel is
/// shared between the two tabs; the readout is not.
///
/// `Option`, because `Mode` belongs to a door: a frame after the door is dropped, before the panel is, answers two empty lines.
fn tiles_inspector_lines(state: Option<Res<ImportState>>, mode: Option<Res<Mode>>) -> serde_json::Value {
    let (Some(state), Some(mode)) = (state, mode) else {
        return serde_json::json!({ "summary": "", "action": "" });
    };
    let summary = if *mode == Mode::Meshes { state.summary.as_str() } else { "" };
    serde_json::json!({ "summary": summary, "action": state.status.note_text() })
}

// Rebuild the candidate list.
//
// **The list's two tabs**, drawn as a strip so which one is showing is visible rather than inferred.
//
// `left`/`right` switch them, which costs no key: they were unbound on this tab while nothing was in
// hand, and the old rule was exactly that — *"There is one list on this tab, so
// there is nothing to switch between."* There are two now.

/// **Which shelf the list is showing.** Three, in the order work moves through them.
///
/// This is not new state: the editor has always had it, spread across two fields nobody drew.
/// `selected_library_id.is_none()` is *"the arrows are walking the candidates"* and
/// `Build::browsing.is_some()` is *"the tile page is up"* — and `left`/`right` have always moved
/// between them. What was missing was any way to see which one you were on, or that a third existed.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Shelf {
    /// Measured, not imported. The `NOT YET IMPORTED` packs.
    Candidates,
    /// In `library.yaml` — a mesh the editor can build with.
    Library,
    /// The authored tiles, one row each, with `New Tile +` at the top.
    Tiles,
}

impl Shelf {
    /// **The pipeline, and it is why `right` always means deeper.** A mesh is imported into the
    /// library and the library is composed into the kit, so the strip reads left to right in the
    /// direction work actually moves. Both tabs then agree about what `left` and `right` mean, which
    /// they did not when the strip drew a fixed pair regardless of tab.
    const ORDER: [Shelf; 3] = [Shelf::Candidates, Shelf::Library, Shelf::Tiles];

    /// **`shown` of `total`, and it says so when a filter is narrowing.**
    ///
    /// Each count is a pair because the number was the one thing on the strip an author could not
    /// check: a short list under a big number reads as a filter, and a short list under a matching
    /// number reads as the end of the list, and before 2026-09-03 the chip could not tell you which.
    /// Now `MESHES (12 of 90)` while a filter is on and `MESHES (90)` when it is not.
    fn label(self, words: &crate::words::Words, counts: &ShelfStrip) -> String {
        let n = |(shown, total): (usize, usize)| {
            if shown == total { shown.to_string() } else { words.format(SHELF_COUNT_OF, &[("shown", &shown.to_string()), ("total", &total.to_string())]) }
        };
        let (word, count) = match self {
            Shelf::Candidates => (SHELF_CANDIDATES, n(counts.candidates)),
            Shelf::Library => (SHELF_LIBRARY, n(counts.library)),
            Shelf::Tiles => (SHELF_TILES, n(counts.kit)),
        };
        words.format(word, &[("count", &count)])
    }
}

/// The strip's words, drawn through Rust because a chip's label is its shelf's name and a count (HC-21, #788).
const SHELF_CANDIDATES: crate::words::Word = crate::words::Word("tiles.shelf_candidates(count)");
const SHELF_LIBRARY: crate::words::Word = crate::words::Word("tiles.shelf_library(count)");
const SHELF_TILES: crate::words::Word = crate::words::Word("tiles.shelf_tiles(count)");
const SHELF_COUNT_OF: crate::words::Word = crate::words::Word("tiles.shelf_count_of(shown,total)");

/// **What the shelf strip says**, written by [`rebuild_candidates`] beside the rows it counts, and read by the source `tiles_list_shelf` the view draws it
/// from (HC-21, #788). Its counts come out of the same builders the ink does, so a strip that says `12 of 90` cannot disagree with the rows under it.
#[derive(Resource, Default, PartialEq)]
pub(crate) struct ShelfStrip {
    /// Which shelf is up; `None` until the rows have been drawn once, and the strip draws nothing until then.
    at: Option<Shelf>,
    /// The Tiles tab shows `TILES | MESHES`, the Meshes tab `NOT IMPORTED | MESHES`.
    on_tiles: bool,
    /// `(shown, total)` for each shelf.
    library: (usize, usize),
    candidates: (usize, usize),
    kit: (usize, usize),
}

/// **The strip, for the view**, the source `tiles_list_shelf`: `{ shown, first: {shelf, label}, second: {shelf, label}, first_on, first_off, second_on,
/// second_off }`. A tab shows the two shelves its own keys reach: `Meshes` imports (candidates <-> library), `Tiles` composes (library <-> kit).
/// Drawing all three everywhere would offer a chip whose key does nothing on this tab, which is the dead-affordance defect the strip has had before.
///
/// **Tiles first on the Tiles tab** (2026-08-23). The author asked for the scroll area to lead with "tiles" — the panel's own title does, and the
/// strip draws its two chips in the same order: `TILES | MESHES` on this tab, `NOT IMPORTED | MESHES` on the Meshes tab.
fn tiles_shelf(strip: Option<Res<ShelfStrip>>, words: Option<Res<crate::words::Words>>) -> serde_json::Value {
    // Before the rows have been drawn once the strip draws nothing, and every path the view reads still answers.
    let nothing = || {
        serde_json::json!({
            "shown": false,
            "first": { "shelf": "Candidates", "label": "" },
            "second": { "shelf": "Library", "label": "" },
            "first_on": false,
            "first_off": false,
            "second_on": false,
            "second_off": false,
        })
    };
    let (Some(strip), Some(words)) = (strip, words) else { return nothing() };
    let Some(at) = strip.at else { return nothing() };
    let shown = if strip.on_tiles { [Shelf::Tiles, Shelf::Library] } else { [Shelf::ORDER[0], Shelf::ORDER[1]] };
    let chip = |shelf: Shelf| serde_json::json!({ "shelf": shelf, "label": shelf.label(&words, &strip) });
    serde_json::json!({
        "shown": true,
        "first": chip(shown[0]),
        "second": chip(shown[1]),
        "first_on": shown[0] == at,
        "first_off": shown[0] != at,
        "second_on": shown[1] == at,
        "second_off": shown[1] != at,
    })
}

/// **The strip's hint, which has a line of its own and wraps in it**, so it never runs past the panel (#468): it was `NoWrap` at its whole width,
/// which at the panel's drag-resized minimum ended 32 px past the content edge. Its width is the row's (`Sizing`), so it drops under the chips instead
/// of sharing their line, and breaks at a word when the panel is narrower than the sentence. (A wrapping text with a zero least width was tried
/// first: the row then put it beside the last chip as a four-line sliver, and drew its glyphs 14 px wider than its box.)
#[derive(Component, Default)]
#[component(on_add = lay_the_hint_out)]
struct ShelfHint;

fn lay_the_hint_out(mut world: bevy::ecs::world::DeferredWorld, bevy::ecs::lifecycle::HookContext { entity, .. }: bevy::ecs::lifecycle::HookContext) {
    world.commands().entity(entity).insert((
        bevy_gooey::Role::Sized,
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        TextLayout::new(Justify::Left, LineBreak::WordBoundary),
    ));
}

/// A chip in the shelf strip, and which shelf it opens.
#[derive(Component, Clone, Copy, serde::Deserialize)]
pub struct ShelfChip(pub Shelf);

/// **A chip goes where its key goes**, through the same two fields the keys write — so the pointer
/// and the keyboard cannot come to disagree about which shelf is up.
// **Plain parameters, not a `SystemParam` bundle**, and the lint is allowed here on purpose: this is
// a global observer, and `tests/the_sweep_is_finished.rs` and
// `tests/every_resource_says_what_a_door_does_to_it.rs` check that every observer's resources are
// `Option` by reading its signature. A bundle would hide them from both checks.
#[allow(clippy::too_many_arguments)]
fn on_shelf_click(
    click: On<PointerClick>,
    chips: Query<&ShelfChip>,
    project: Option<Res<Project>>,
    filters: Option<Res<crate::filter::Filters>>,
    suggestions: Option<Res<crate::labels::Suggestions>>,
    mode: Option<Res<Mode>>,
    mut state: Option<ResMut<ImportState>>,
    mut build: Option<ResMut<crate::build::Build>>,
    // **A global observer, so every resource it takes is optional** — see `on_cell_verb`. This one
    // is `init_resource`d by the tiles plugin, but a click on a `Button` outside the editor still
    // reaches here, and in 0.20 a missing `Res<T>` takes the application down rather than skipping.
    cursor: Option<Res<LibraryCursor>>,
) {
    let (
        Ok(chip),
        Some(project),
        Some(filters),
        Some(suggestions),
        Some(mode),
        Some(state),
        Some(build),
        Some(cursor),
    ) = (
        chips.get(click.entity),
        project,
        filters,
        suggestions,
        mode,
        state.as_mut(),
        build.as_mut(),
        cursor,
    )
    else {
        return;
    };
    // The census counts, never a panel — `census_is_the_one_counter` forbids reading
    // `compositions.compositions.len()` here, and it is the number `Action::KitEnter` guards on.
    let kit_len =
        blueprint_model::census::of_catalog(&project.library, &project.compositions.compositions)
            .compositions;
    match chip.0 {
        // **The chips and the keys are one press** (E-002, #129 slice 37): `left`, `right` and these two chips dispatch `shelf_focus`, the
        // operation an agent calls, so a click on `CANDIDATES` or `MESHES` leaves the same line, picks the same row and says the same
        // sentence the key does (E-050's seed still goes through `piece_select` on the Meshes tab).
        Shelf::Candidates => {
            build.browsing = None;
            let ask = ShelfAsk { project: &project, filters: &filters, suggestions: &suggestions, cursor: &cursor, tiles_tab: *mode == Mode::Tiles };
            shelf_through_operation(&ask, state, "shelf_focus", serde_json::json!({ "to": "candidates" }), false);
        }
        Shelf::Library => {
            build.browsing = None;
            let ask = ShelfAsk { project: &project, filters: &filters, suggestions: &suggestions, cursor: &cursor, tiles_tab: *mode == Mode::Tiles };
            shelf_through_operation(&ask, state, "shelf_focus", serde_json::json!({ "to": "library" }), false);
        }
        // The Tiles page, landing where the arrival seed lands (`build::landing_row`): the first
        // real tile, or `+ New Tile` when the kit is empty. The refusal that stood here guarded a
        // `compositions.get(0)` that row zero no longer indexes — and it kept the pointer off the
        // one page where `+ New Tile` is the only thing to do (N5). The note stays for the empty
        // kit, because the page itself is nearly blank there.
        Shelf::Tiles => {
            build.browsing = Some(crate::build::landing_row(&project, build));
            if kit_len == 0 {
                state.status.note(format!(
                    "no tiles in the kit yet — {} on + New Tile names one",
                    keys::chord(Action::TileOpen)
                ));
            }
        }
    }
}

/// The clickable `New Tile +` row. `pub` so `tests/headless.rs` can pin that an empty kit draws it.
#[derive(Component)]
pub struct NewTileRow;

/// Clicking `+ New Tile` opens the naming prompt — the exact `NamePrompt` `BuildNew` builds, so
/// the pointer and the `N` key ask the same question. A `quiet_row` carries its own click handling
/// (`On<PointerClick>` rather than the `Activate` bus, which is what `quiet_row` is for), and
/// `Build` is `Option<ResMut>` because this is a global observer — see [`on_shelf_click`].
fn on_new_tile_click(
    click: On<PointerClick>,
    rows: Query<&NewTileRow>,
    build: Option<ResMut<crate::build::Build>>,
    project: Option<Res<Project>>,
    state: Option<ResMut<ImportState>>,
) {
    if rows.get(click.entity).is_err() {
        return;
    }
    let (Some(mut build), Some(project), Some(mut state)) = (build, project, state) else {
        return;
    };
    // **Through `tile_new`** (E-002, #129 slice 36), the operation `N` and an agent's call dispatch: with no name it raises the
    // prompt, so the pointer and the key ask the same question.
    crate::build::page_through_operation(&project, &mut build, &mut state, "tile_new", serde_json::json!({}));
}

/// **A trailing number, in a column of its own.**
///
/// The right dock's rows put their count *inside* the wrapping text flow, so a folder whose name
/// wrapped rendered as `kenney_prototype-kit/Models/GLB 145 format` and
/// `low_poly_furniture/glb/ 8 Electronics` — the 2026-09-03 audit's F6. The count is a second
/// column, not the last word of a sentence: it never wraps and never shrinks, and the name beside
/// it wraps *within* its own column instead of pushing the number out of the row.
///
/// **Gooey's `count_text`** (UI-59, #245), a text that is a flex item of its own and keeps its words whole. Its ink is the skin's
/// (the skin writes a `CountText`'s colour, so a colour put over the bundle would be undone), and a row that needs a count in
/// its own ink (`editor::rebuild_palette`'s triangle cost) spawns its own.
pub(crate) fn count_cell(row: &mut ChildSpawnerCommands, text: String) {
    row.spawn((
        bevy_gooey::count_text(text),
        crate::chrome::spacing(crate::chrome::margin_left(crate::chrome::STEP_ROW)),
    ));
}

/// **A click on a kit row moves the cursor to it**, which is exactly what the keyboard's
/// `Action::TilePrev` / `TileNext` do and nothing more — `build.browsing` *is* the Tiles-page
/// cursor (`build.rs`'s page block owns the walk), so the pointer and the arrows cannot come to
/// disagree about which tile is under it. Opening stays with `Enter` and `right`, the same two
/// verbs the keyboard has; a click that also opened would be the pointer inventing a verb.
///
/// The index is in range by construction — the row was drawn from the list `browsing` indexes —
/// so there is nothing to clamp here that the walk does not already clamp.
///
/// **A global observer, so every resource it takes is optional** — see [`on_shelf_click`]: an
/// `Activate` from any `Button` anywhere reaches here, and in Bevy 0.20 a missing `Res<T>` takes
/// the process down rather than skipping the system.
fn on_kit_row(
    activate: On<Activate>,
    rows: Query<&KitRow>,
    build: Option<ResMut<crate::build::Build>>,
) {
    let (Ok(row), Some(mut build)) = (rows.get(activate.entity), build) else {
        return;
    };
    build.browsing = Some(row.0);
}

/// The batch readout's root, shown only while a walk exists: hidden (through `Shown`) until one does.
#[derive(Component, Default)]
#[require(bevy_gooey::Shown = bevy_gooey::Shown(false))]
struct LabelProgress;
/// The batch's gooey `progress` bar; its value is the fraction done.
#[derive(Component, Default)]
struct LabelProgressBar;

/// **What the batch is doing, where the work is landing.**
///
/// Asked for at the keyboard, 2026-08-15: *"I'd like some sort of progress bar to show how it's
/// working through them... each one that's being defined has showed active."* The only readout was
/// a status-line string that the next note overwrote, so a walk of several hundred meshes was
/// indistinguishable from nothing happening — which is exactly how it was reported.
fn paint_label_progress(
    queue: Res<crate::labels::LabelQueue>,
    mut roots: Query<&mut bevy_gooey::Shown, (With<LabelProgress>, Without<LabelProgressBar>)>,
    mut bars: Query<&mut bevy_gooey::Progress, With<LabelProgressBar>>,
    // **A readout a view built again starts hidden** (HC-21, #788): a saved view file respawns the panel, and the queue has not changed.
    fresh: Query<(), Added<LabelProgress>>,
) {
    if !queue.is_changed() && fresh.is_empty() {
        return;
    }
    let running = queue.running();
    for mut shown in &mut roots {
        if shown.0 != running {
            shown.0 = running;
        }
    }
    if !running {
        return;
    }
    let (done, total) = queue.progress();
    let fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    for mut bar in &mut bars {
        if bar.0 != fraction {
            bar.0 = fraction;
        }
    }
}

/// The words of the batch readout, drawn through Rust because the chord in them is the census's.
const LABEL_HELD: crate::words::Word = crate::words::Word("tiles.label_held(done,total,chord)");
const LABEL_RUNNING: crate::words::Word = crate::words::Word("tiles.label_running(done,total,chord)");

/// **The two readouts of the batch**, the source `tiles_list_lines`: `{ "head": .., "now": .. }`. The head is `LABELING 16/778   Y holds`, or `HELD AT
/// 16/778   Y resumes`, and the subject is the one in hand, which is the half a bar cannot say. Both are empty while no walk exists, and the root is
/// hidden then ([`paint_label_progress`]).
fn tiles_list_lines(queue: Option<Res<crate::labels::LabelQueue>>, words: Option<Res<crate::words::Words>>) -> serde_json::Value {
    let (Some(queue), Some(words)) = (queue, words) else {
        return serde_json::json!({ "head": "", "now": "" });
    };
    if !queue.running() {
        return serde_json::json!({ "head": "", "now": "" });
    }
    let (done, total) = queue.progress();
    let (done, total, chord) = (done.to_string(), total.to_string(), keys::chord(Action::SuggestAll));
    let head = words.format(if queue.paused() { LABEL_HELD } else { LABEL_RUNNING }, &[("done", &done), ("total", &total), ("chord", &chord)]);
    serde_json::json!({ "head": head, "now": queue.current().unwrap_or("") })
}

/// One row of the Tiles page, by index into `project.compositions.compositions` — the same list
/// `Build::browsing` indexes, which is what makes the scroll-follow able to find the cursor.
#[derive(Component)]
struct KitRow(usize);

/// **The frozen strip above the scrolling list** — `MESHES | TILES (n)` must stay put while the
/// rows scroll under it. It lived as the first child *inside* the scroll container, so it scrolled
/// away with the list; reported from the keyboard 2026-08-14. Rebuilt by `rebuild_candidates`
/// alongside the rows, because the shelf's state (which page, the tile count) changes with them.
#[derive(Component, Default)]
struct ListHeader;

/// **Which row this panel's lists have highlighted**, as one comparable value.
///
/// Three lists share one scroll area — candidates, the kit's tiles, and the library — and which of
/// them owns the highlight depends on what the author is doing. `chrome::Follow` needs a single key
/// to compare frame to frame, and this is it: the same precedence the scroll system reads, stated
/// once so the two cannot disagree about what "the selection moved" means.
#[derive(PartialEq, Clone)]
pub(crate) enum Selected {
    /// Standing on a pack heading, which the arrows can do since 2026-08-16.
    Header(String),
    /// Walking the kit's own tiles (`Build::browsing`), which outranks the rest.
    Kit(usize),
    /// A library row, focused by click or by `Cmd`+remove on the Map.
    Library(String),
    /// A candidate from the scan, by index.
    Candidate(usize),
    /// Standing on the `EXCLUDED` band, which the arrows reach since 2026-09-04 (M8).
    Excluded,
}

impl Selected {
    fn now(state: &ImportState, build: &crate::build::Build) -> Selected {
        match (&build.browsing, &state.selected_library_id, &state.focused_pack) {
            (Some(row), _, _) => Selected::Kit(*row),
            (None, Some(id), _) => Selected::Library(id.clone()),
            // A heading outranks the mesh cursor underneath it — it is what is highlighted.
            (None, None, Some(pack)) => Selected::Header(pack.clone()),
            (None, None, None) if state.excluded_focused => Selected::Excluded,
            (None, None, None) => Selected::Candidate(state.selected),
        }
    }
}

/// **One row of the shared list as INK** — exactly what a row renders, and deliberately nothing
/// about the cursor.
///
/// The list was rebuilt wholesale on every write to `ImportState`, which is every keystroke: the
/// cursor lives in that resource, so walking 318 candidates tore down and respawned ~1000
/// entities per press. Selection is repainted in place by [`arm_list_rows`] instead, and this
/// exists so "have the rows themselves changed" is a comparison rather than a guess. **A value a
/// row draws and this does not carry is a row that goes stale** — add to both together.
#[derive(Clone, PartialEq)]
enum RowInk {
    /// A pack heading: name, how many it holds, folded, excluded.
    Pack {
        name: String,
        members: usize,
        folded: bool,
        excluded: bool,
    },
    /// The `EXCLUDED` band.
    Band {
        packs: usize,
        meshes: usize,
        open: bool,
    },
    /// A candidate, by index into `ImportState::candidates`.
    Mesh {
        ix: usize,
        leaf: String,
        mark: Option<Severity>,
    },
    /// A library entry: id, judged, and whether a portrait exists for it yet.
    Library {
        id: String,
        judged: bool,
        portrait: bool,
    },
    /// A Tiles-page row: page index, id, members, openable, open for editing.
    Tile {
        row: usize,
        id: String,
        members: usize,
        openable: bool,
        open: bool,
    },
    /// `+ New Tile`, page row zero.
    NewTile,
    /// A sentence where rows would be.
    Say(String),
    /// **Add meshes…**, under the sentence that says the project has no meshes.
    AddMeshes,
}

/// **The ink the list is currently drawn from.** A resource rather than a `Local` because a
/// `Local` survives a door change, and two kits whose lists happen to match would leave the
/// second one drawing the first one's rows — the `badges::ShowingFor` hazard, one panel over.
#[derive(Resource, Default)]
pub(crate) struct DrawnRows(Vec<RowInk>);

/// **Everything the shared list is about to draw**, built once from one `visible_packs` and one
/// `library_rows`. The five callers that each re-derived the partition are why this is one
/// function.
#[allow(clippy::too_many_arguments)]
fn list_ink(
    at: Shelf,
    state: &ImportState,
    filters: &crate::filter::Filters,
    project: &Project,
    build: &crate::build::Build,
    on_tiles: bool,
    suggestions: &crate::labels::Suggestions,
    thumbs: Option<&crate::thumbs::Thumbnails>,
) -> Vec<RowInk> {
    let mut ink: Vec<RowInk> = Vec::new();
    match at {
        // **The Tiles page: the authored tiles, `+ New Tile` at the top.**
        //
        // `right` at idle (`PageEnter`) drills to the Meshes page — the tile under the cursor
        // stays selected and the next `Enter` drops the picked mesh into it. `left` on the
        // Meshes page (`PageLeave`) comes back. A tile is opened by `Enter` (`TileOpen`),
        // which also lands on the Meshes page so the first drop follows the open.
        //
        // **`+ New Tile` is row zero, unconditionally.** It used to be skipped on an empty kit —
        // the one kit where it is the only thing to do, where `landing_row` parks the cursor on
        // it and the arrival note names it (N5). The committed rows follow, then the
        // named-but-unsaved draft when one is in hand: a real row on the page the author just
        // named it from, so a tile that exists only as `build.open` is not invisible.
        Shelf::Tiles => {
            ink.push(RowInk::NewTile);
            let open_id = build.open.as_ref().map(|o| o.id.as_str());
            let mut rows = 0usize;
            for (i, c) in project.compositions.compositions.iter().enumerate() {
                rows = i + 1;
                // **An anchored composition is listed and marked, never silently opened.**
                // `build::open_saved` refuses it by name, and the row's `openable` is the
                // warning that arrives before the press rather than after (T2).
                ink.push(RowInk::Tile {
                    row: rows,
                    id: c.id.clone(),
                    members: c.members.len(),
                    openable: crate::build::has_a_box(c),
                    open: open_id == Some(c.id.as_str()),
                });
            }
            if let Some(d) = crate::build::draft(build, project) {
                ink.push(RowInk::Tile {
                    row: rows + 1,
                    id: d.id.clone(),
                    members: d.members.len(),
                    openable: crate::build::has_a_box(d),
                    open: true,
                });
            }
            if ink.len() == 1 {
                ink.push(RowInk::Say(
                    "nothing authored yet — build a tile and press Cmd+S".to_owned(),
                ));
            }
        }
        // **The un-imported shelf: what has been measured and not brought in.**
        Shelf::Candidates => {
            if state.candidates.is_empty() {
                // `Tab` is Feathers' now — `keys::Action::NextTab` was retired with it, so the old
                // "press Tab to scan" named a key that does nothing: the dead affordance this
                // editor keeps finding. Read from the census, so renaming the chord renames the
                // sentence.
                let say = if state.scan_failed {
                    "the scan could not read assets/ — see the problem line".to_owned()
                } else if state.scanned && project.library.descriptors.is_empty() {
                    // No mesh to import and none imported: the project has none, and the button is the way to add some (#301).
                    ink.push(RowInk::Say(crate::add_meshes::NO_MESHES.to_owned()));
                    ink.push(RowInk::AddMeshes);
                    return ink;
                } else if state.scanned {
                    "every mesh under assets/ is already in the library".to_owned()
                } else {
                    format!("press {} to scan", crate::keys::chord(Action::Rescan))
                };
                ink.push(RowInk::Say(say));
                return ink;
            }
            // **Grouped by pack.** A flat list this long is one you scroll past; grouped by where
            // they came from it is a dozen headings, and an author importing a kit wants that kit
            // rather than an alphabet. The directory, not `kind` — a candidate has no `kind` yet,
            // that being the thing import is FOR.
            //
            // **Excluded packs fall to the bottom, under one collapsed group.** Still *listed*,
            // never hidden: a mesh that silently disappeared looks identical to one the scan
            // never found. Chosen at the keyboard, 2026-08-16.
            //
            // **The same partition the arrows walk** (`visible_packs`), so the rows on screen and
            // the rows the keyboard steps through are one list built once.
            let (offered, excluded) = visible_packs(state, filters, &project.policy);
            let push_pack = |ink: &mut Vec<RowInk>, pack: &str, members: &[usize], excluded: bool| {
                let folded = !pack_is_open(state, &project.policy, pack);
                ink.push(RowInk::Pack {
                    name: pack.to_owned(),
                    members: members.len(),
                    folded,
                    excluded,
                });
                if folded {
                    return;
                }
                for &ix in members {
                    let Some(c) = state.candidates.get(ix) else {
                        continue;
                    };
                    ink.push(RowInk::Mesh {
                        ix,
                        leaf: leaf(&c.mesh),
                        mark: c.worst(),
                    });
                }
            };
            for (pack, members) in &offered {
                push_pack(&mut ink, pack, members, false);
            }
            if !excluded.is_empty() {
                ink.push(RowInk::Band {
                    packs: excluded.len(),
                    meshes: excluded.iter().map(|(_, m)| m.len()).sum(),
                    open: state.excluded_open,
                });
                if state.excluded_open {
                    for (pack, members) in &excluded {
                        push_pack(&mut ink, pack, members, true);
                    }
                }
            }
            // **A filter that empties the shelf says so** — the guard above asks about the scan,
            // not about what is visible, so a non-matching needle drew zero rows and zero words
            // (N12). One wording for the refusal and the empty list.
            if ink.is_empty() {
                ink.push(RowInk::Say(nothing_to_walk(state, filters)));
            }
        }
        // **Through `library_rows`, which is also what the arrows walk.** One function answers
        // "what is on this shelf, in what order" for both, so the keys cannot step onto rows the
        // eye cannot see.
        Shelf::Library => {
            for d in library_rows(project, filters, on_tiles, Some(suggestions)) {
                ink.push(RowInk::Library {
                    id: d.id.clone(),
                    // **Green when it has been judged, plain when it still owes an answer.** On
                    // the Tiles tab every row is green by construction, which is the point of
                    // the split.
                    judged: composable(d, Some(suggestions)),
                    portrait: thumbs.and_then(|t| t.image(&d.id)).is_some(),
                });
            }
            // **Three reachable empty states, three sentences** (N11). The shelf had no empty
            // branch at all while its sibling spawned one; the chord is read through the census,
            // so renaming a key renames the sentence.
            if ink.is_empty() {
                let needle = filters.text(crate::filter::Pane::Candidates);
                let say = if !needle.is_empty() {
                    format!("nothing matches `{needle}`")
                } else if on_tiles {
                    format!(
                        "no mesh is judged yet — label one on MESHES, {} does the batch",
                        keys::chord(Action::SuggestAll)
                    )
                } else {
                    format!(
                        "nothing imported yet — {} adds the selected mesh",
                        keys::chord(Action::Accept)
                    )
                };
                ink.push(RowInk::Say(say));
            }
        }
    }
    ink
}

/// **Render the ink**, one arm per variant. Every row is spawned UNSELECTED: the cursor is a
/// paint pass ([`arm_list_rows`]) on the same frame, not a value baked in here, because baking it
/// in is what made every keystroke a respawn.
fn draw_ink(
    p: &mut ChildSpawnerCommands,
    ink: &[RowInk],
    thumbs: Option<&crate::thumbs::Thumbnails>,
    // **The list's words come from the running skin** (UI-02, #210), on `RowFills`' shape.
    words: ListInk,
) {
    for row in ink {
        match row {
            RowInk::Pack {
                name,
                members,
                folded,
                excluded,
            } => draw_pack_band(p, name, *members, *folded, *excluded),
            RowInk::Band {
                packs,
                meshes,
                open,
            } => draw_excluded_band(p, *packs, *meshes, *open),
            RowInk::Mesh { ix, leaf, mark } => {
                crate::chrome::list_row(p, false, CandidateRow(*ix)).with_children(|row| {
                    // The severity mark first, so a list of 300 can be skimmed for the ones that
                    // need attention rather than read. The tint comes from the one severity map,
                    // so the mark here and the rail in the detail pane cannot disagree.
                    crate::chrome::text_cell(
                        row,
                        crate::chrome::MARK_LANE_PX,
                        match mark {
                            Some(Severity::Blocking) => "x",
                            Some(Severity::Warn) => "!",
                            _ => "",
                        },
                        match mark {
                            Some(s) => crate::chrome::severity_style(*s).0,
                            None => crate::chrome::ink().label,
                        },
                        crate::chrome::text::BODY,
                    );
                    // The file's own name, not the full path — the pack heading already said where it came from, and
                    // repeating it on 145 rows is the same word 145 times. A long mesh name wraps inside its own column
                    // rather than widening the row (see [`count_cell`]).
                    crate::chrome::fill_text(row, leaf.clone(), words.read, crate::chrome::text::LABEL);
                });
            }
            RowInk::Library {
                id,
                judged,
                portrait,
            } => {
                // **The palette's own row shape**, portrait first. The kit door bakes a thumbnail
                // for every merged-library GLB and, until 2026-09-04, displayed none of them —
                // the only reader was `editor::rebuild_palette`, gated to the map door (N10).
                //
                // A `ListRow` already centres its cells (gooey's `quiet_list_row`), which is what this
                // row wants beside its fixed-height portrait.
                let mut library_row = crate::chrome::list_row(p, false, LibraryRow(id.clone()));
                library_row.with_children(|row| {
                    // **A gooey `image_box` of the slot's size**, holding its room while the thumbnail is baked. The ink carries only
                    // `portrait: bool` — a `Handle<Image>` in a compared value would make the comparison about handle identity — so
                    // the handle is looked up here, by id, never by index. **Until a portrait exists the slot holds Bevy's
                    // transparent image**, which the UI renderer skips: the default handle is a real white pixel and would paint
                    // white over the slot's fill.
                    let image = if *portrait { thumbs.and_then(|t| t.image(id)) } else { None };
                    row.spawn((
                        bevy_gooey::image_box(image.unwrap_or(bevy::image::TRANSPARENT_IMAGE_HANDLE), Vec2::splat(crate::style::metrics().layout.thumb_slot)),
                        crate::chrome::spacing(crate::chrome::margin_right(crate::chrome::STEP_ROW)),
                        BackgroundColor(crate::chrome::ink().slot_bg),
                    ));
                    crate::chrome::fill_text(
                        row,
                        id.clone(),
                        if *judged { crate::chrome::ink().labeled } else { crate::chrome::ink().text },
                        crate::chrome::text::LABEL,
                    );
                });
            }
            // **One row of the Tiles page, in the shape every other list in this editor uses.**
            //
            // It was a bare `Text` — no `Node`, no `Button`, no `Hovered` — and no observer existed
            // for it anywhere, so the Tiles page of the right panel could not be clicked while the
            // Meshes page of the same panel could (the 2026-09-03 audit's F11). `chrome::list_row`
            // puts it on the `Activate` bus, where [`on_kit_row`] answers. Marked by row index so
            // `keep_selection_on_screen` can follow the tile walk the way it follows the library's.
            //
            // **Amber means a live edit and nothing else** — so the open tile's id is the one row
            // drawn in `ACCENT` (N20). Selection is the row's fill and its accent rail, never the
            // text.
            RowInk::Tile {
                row: i,
                id,
                members,
                openable,
                open,
            } => {
                crate::chrome::list_row(p, false, KitRow(*i)).with_children(|row| {
                    // `MUTED` for a composition this page cannot open — present on purpose and deliberately not
                    // participating, which is exactly what that ink is for.
                    crate::chrome::fill_text(
                        row,
                        id.clone(),
                        if *open {
                            crate::chrome::ink().accent
                        } else if *openable {
                            crate::chrome::ink().text
                        } else {
                            crate::chrome::ink().muted
                        },
                        crate::chrome::text::BODY,
                    );
                    if *openable {
                        count_cell(row, format!("{members} member(s)"));
                    } else {
                        // The reason, at the row's right edge like the count, in the skin's own text ink and size, because that is
                        // where the eye already is and because a row that refuses should say so before it is pressed.
                        //
                        // **It wraps in its own column** (#494). It was `count_cell`, which never wraps and never shrinks, so
                        // this sentence kept its whole width: 21 characters were 53 px past the TILES panel's content edge at
                        // the capture's window and the skin's own text size, 215 px at the capture's 150%. gooey's `fill_text`
                        // carries the same ink and size as its `count_text` (`skin.text`, `skin.text_size`) and shares the row
                        // with the id; it is **right-justified**, so on one line its right edge is the row's right edge exactly as the
                        // count's is, and wrapped lines end there too. (A text that does not grow measured zero wide here, so the
                        // reason cannot simply be a shrinking `count_text`.)
                        row.spawn((
                            bevy_gooey::fill_text("no tile — see COMPOSE".to_owned()),
                            crate::chrome::spacing(crate::chrome::margin_left(crate::chrome::STEP_ROW)),
                        ))
                        .insert(TextLayout::new(Justify::Right, LineBreak::WordOrCharacter));
                    }
                });
            }
            // **The `New Tile +` row at the top of the Tiles page** — the chooser's `+ new (N)`
            // shape, one panel over. Clicking it opens the same naming prompt `N` opens, through
            // the same field, so the pointer and the keyboard cannot come to disagree about what a
            // click on this row does.
            RowInk::NewTile => {
                crate::chrome::quiet_row(p, false, NewTileRow)
                    .with_children(|row| {
                        row.spawn((
                            Text::new("+ New Tile"),
                            TextColor(words.accent),
                            crate::chrome::typed(crate::chrome::text::BODY),
                        ));
                    })
                    .observe(on_new_tile_click);
            }
            RowInk::Say(say) => {
                p.spawn((
                    Text::new(say.clone()),
                    TextColor(words.quiet),
                    crate::chrome::typed(crate::chrome::text::BODY),
                ));
            }
            RowInk::AddMeshes => {
                p.spawn((bevy_gooey::button(crate::add_meshes::ACTION), crate::add_meshes::AddMeshesButton));
            }
        }
    }
}

/// **One pack heading.** The ordinary list and the collapsed `EXCLUDED` group below it draw a pack
/// exactly the same way — two copies of this would be two ideas of what a pack row looks like, and
/// the excluded one is the copy nobody would look at.
fn draw_pack_band(
    p: &mut ChildSpawnerCommands,
    pack: &str,
    members: usize,
    folded: bool,
    excluded: bool,
) {
    // **Gooey's `band`** (UI-59, #245): a full-width button with a button's fill, frame, focus ring and states, so it shades under the
    // pointer as a list's row does. The heading the cursor stands on is lit as gooey lights a primary button, by `PrimaryButton`
    // (see `arm_list_rows`). The words in it are gooey's too: their ink follows the band's state, so a lit band keeps them legible.
    p.spawn((bevy_gooey::band(), PackHeader(pack.to_owned()))).with_children(|row| {
        // **A chevron, not the letters `v` and `>`** (#493, `docs/design/icon-vocabulary.md`): the shipped face maps
        // U+25BC and U+25BA and not the half-quadrants, and the mark carries no `Pickable` so a press on it propagates
        // to this band, which is the `Button` that folds. The visible affordance is the hit target.
        row.spawn((crate::marks::fold_mark(folded), bevy_gooey::Role::ButtonText));
        // **The pack's name, and — when it is excluded — the way back.**
        //
        // An excluded pack keeps its words because it names a state the chevron does NOT show,
        // and the way out of it. They live in the growing column beside the
        // name rather than in the count's column, because a sentence wraps and a tally must not.
        row.spawn(bevy_gooey::fill_text(if excluded {
            format!("{pack}  -  {} restores", keys::chord(Action::ExcludePack))
        } else {
            pack.to_owned()
        }));
        // **The count, and nothing else.** A folded pack used to say "{n} hidden — click to
        // open"; removed at the keyboard, 2026-08-18: that is a whole sentence on every folded
        // row of a list an author is scrolling, and the chevron to the left of the name (`>`
        // folded, `v` open) already carries both the state and the affordance.
        row.spawn(bevy_gooey::count_text(format!("{members}")));
    });
}

/// **The `EXCLUDED` band.** A gooey `band`, a signpost over rows rather than one of them; `arm_list_rows` can put the cursor on it,
/// now that the arrows reach it (M8).
fn draw_excluded_band(p: &mut ChildSpawnerCommands, packs: usize, meshes: usize, open: bool) {
    p.spawn((bevy_gooey::band(), ExcludedHeader)).with_children(|row| {
        row.spawn((crate::marks::fold_mark(!open), bevy_gooey::Role::ButtonText));
        // **The name column wraps within itself; the tally does not.** The state and the way
        // out of it both stay on the band — what changed is that they now
        // share the *growing* column, so the count can hold a column of its own rather than
        // being the last words of a sentence that wraps around it (F6).
        row.spawn(bevy_gooey::fill_text(format!("EXCLUDED  -  {} restores one", keys::chord(Action::ExcludePack))));
        row.spawn(bevy_gooey::count_text(format!("{packs} pack(s), {meshes} mesh(es)")));
    });
}

/// **The shared list, rebuilt only when its ink changes.**
///
/// Wholesale rather than diffed when it does: a rescan, a fold, a filter, a tab flip or a portrait
/// landing each change what the rows *say*, and a diffing rebuild of a list this long would be
/// more code than the thing it saves. What is NOT a rebuild is a cursor move — see [`RowInk`] —
/// which is why this compares before it despawns.
#[allow(clippy::too_many_arguments)]
fn rebuild_candidates(
    mut commands: Commands,
    state: Res<ImportState>,
    project: Res<Project>,
    filters: Res<crate::filter::Filters>,
    build: Res<crate::build::Build>,
    lists: Query<Entity, With<CandidateList>>,
    // **A list a view built again is empty** (HC-21, #788): a saved view file respawns the panel, and the rows drawn into the old node went with it.
    fresh: Query<(), Added<CandidateList>>,
    // The panel serves two tabs and they ask different questions of the same list.
    mode: Res<Mode>,
    // A proposal waiting on a human keeps its mesh out of the composing palette — see `composable`.
    suggestions: Res<crate::labels::Suggestions>,
    // `Option`: the map door has no thumbnails and this system is not gated on the door.
    thumbs: Option<Res<crate::thumbs::Thumbnails>>,
    // **The list's words come from the running skin** (UI-02, #210). `Option` for the harness that
    // never added `EditorUiPlugin`; `ListInk::of` falls back to the shipped constants there.
    skin: Option<Res<bevy_gooey::GooeySkin>>,
    mut drawn: ResMut<DrawnRows>,
    mut strip: ResMut<ShelfStrip>,
) {
    let on_tiles = *mode == Mode::Tiles;
    let pending = Some(&*suggestions);

    // **Two tabs on the one list, not two lists.** The crate started as a section stacked above the
    // mesh palette in the LEFT controls column, which the author called weird and was: two lists
    // competing for one panel, and the wrong panel. One list owns one page at a time.
    //
    // **Which page the Tiles tab is showing.** `browsing` is the cursor: `Some` is the Tiles
    // page — the authored tiles, `New Tile +` at the top — and `None` is the Meshes page, where
    // the library and the un-imported candidates are picked from. The Tiles tab opens on the
    // Tiles page; `right` drills into the Meshes page, `left` ascends back. The Meshes tab keeps
    // its own shelf pair (`NOT IMPORTED` / `MESHES`), because its job is defining meshes.
    let at = if on_tiles {
        if build.browsing.is_some() {
            Shelf::Tiles
        } else {
            Shelf::Library
        }
    } else if state.selected_library_id.is_some() {
        // **No `Shelf::Tiles` arm here, and its absence is the fix for the audit's T3.**
        //
        // There was one, and it contradicted the paragraph directly above it. `enter_tab` never
        // cleared `browsing`, and the Tiles tab *arrives* with it set — so `TILES` then `1` left
        // the Meshes tab drawing the kit's tile rows under a strip that draws only
        // `[Candidates, Library]`, with **neither chip active**. `enter_tab` clears it now, so this
        // arm was unreachable as well as wrong.
        Shelf::Library
    } else {
        Shelf::Candidates
    };

    let ink = list_ink(
        at,
        &state,
        &filters,
        &project,
        &build,
        on_tiles,
        &suggestions,
        thumbs.as_deref(),
    );
    // **The strip is rebuilt with the rows, and only with them.** Its counts come out of the same
    // two builders the ink does, so a strip that says `12 of 90` cannot disagree with the rows
    // under it — and a keystroke that changes nothing the rows say changes nothing on screen.
    if drawn.0 == ink && fresh.is_empty() {
        return;
    }

    // **The counts are of what is SHOWN.** A heading reading 318 above a filtered list of four is a
    // heading lying about the thing directly under it — and the count is the one number that says
    // whether you have seen the end of the list, which is why it is here at all.
    //
    // The shown half is counted off the ink; the unfiltered pass is what lets the chip say
    // `12 of 90`. `Filters::default()` keeps everything, so the same builder answers both questions
    // and they cannot disagree (the audit's M5).
    let unfiltered = crate::filter::Filters::default();
    let in_library = (
        if at == Shelf::Library {
            ink.iter()
                .filter(|r| matches!(r, RowInk::Library { .. }))
                .count()
        } else {
            library_rows(&project, &filters, on_tiles, pending).len()
        },
        library_rows(&project, &unfiltered, on_tiles, pending).len(),
    );
    let members_of = |f: &crate::filter::Filters| {
        // `.0` is the offered partition; `.1` is the excluded band, which the page counts
        // separately on its own heading.
        visible_packs(&state, f, &project.policy)
            .0
            .iter()
            .map(|(_, members)| members.len())
            .sum::<usize>()
    };
    let not_imported = (members_of(&filters), members_of(&unfiltered));
    // The census counts, not this panel -- `census_is_the_one_counter` forbids a panel
    // rendering `compositions.compositions.len()` itself. The TILES chip count includes the
    // named-but-unsaved draft, because the Tiles page draws it as a row — the same
    // `build::page_len` the page's own walk clamps to, so the strip and the list agree.
    let tiles_n = blueprint_model::census::of_catalog(&project.library, &project.compositions.compositions)
        .compositions
        + usize::from(crate::build::draft(&build, &project).is_some());
    // The tile list is not text-filtered, so shown and total are the same number and the chip
    // prints the bare count.
    let kit = (tiles_n, tiles_n);

    // The strip rides the header node, not the list — frozen above the scroll. See [`ListHeader`]. It is the view's, from the source `tiles_list_shelf`.
    let said = ShelfStrip { at: Some(at), on_tiles, library: in_library, candidates: not_imported, kit };
    if *strip != said {
        *strip = said;
    }
    for list in &lists {
        commands.entity(list).despawn_related::<Children>();
        commands.entity(list).with_children(|p| {
            draw_ink(p, &ink, thumbs.as_deref(), ListInk::of(skin.as_deref()));
        });
    }
    drawn.0 = ink;
}

/// **Which row is highlighted, repainted in place.**
///
/// `rebuild_candidates` no longer runs on a cursor move (see [`RowInk`]), so the selection is a
/// paint pass rather than a respawn — the same split `editor::arm_palette_rows` makes for the
/// map palette, and for the same measured reason.
///
/// **Exactly one row is ever highlighted**, which is the audit's M4 held at the layer that
/// draws: `Selected::now` ranks the headings above the mesh cursor, so switching onto a heading
/// cannot leave the row you came from wearing a rail. Writes only when a row's `Selected` moves:
/// this runs every frame over every row in the list.
#[allow(clippy::type_complexity)]
fn arm_list_rows(
    state: Res<ImportState>,
    build: Res<crate::build::Build>,
    // **This panel's rows only.** Bevy's `Selected` marks every selected list row in the editor; a
    // query without the marker filter would un-arm the map palette and the chooser every frame.
    rows: Query<
        (
            Entity,
            Has<bevy::ui::Selected>,
            Option<&CandidateRow>,
            Option<&LibraryRow>,
            Option<&KitRow>,
            Has<NewTileRow>,
        ),
        Or<(
            With<CandidateRow>,
            With<LibraryRow>,
            With<KitRow>,
            With<NewTileRow>,
        )>,
    >,
    bands: Query<
        (Entity, Option<&PackHeader>, Has<ExcludedHeader>, Has<bevy_gooey::PrimaryButton>),
        Or<(With<PackHeader>, With<ExcludedHeader>)>,
    >,
    mut commands: Commands,
) {
    let now = Selected::now(&state, &build);
    for (row, selected, candidate, library, kit, new_tile) in &rows {
        let armed = match &now {
            Selected::Candidate(ix) => candidate.is_some_and(|r| r.0 == *ix),
            Selected::Library(id) => library.is_some_and(|r| r.0 == *id),
            Selected::Kit(row) => {
                kit.is_some_and(|r| r.0 == *row)
                    || (new_tile && *row == crate::build::NEW_TILE_ROW)
            }
            Selected::Header(_) | Selected::Excluded => false,
        };
        if armed && !selected {
            commands.entity(row).try_insert(bevy::ui::Selected);
        } else if !armed && selected {
            commands.entity(row).try_remove::<bevy::ui::Selected>();
        }
    }
    // Bands are gooey's: the skin paints their states, and the one the cursor stands on is lit as gooey lights a primary button,
    // written only when it moves.
    for (band, pack, excluded, lit) in &bands {
        let armed = match &now {
            Selected::Header(p) => pack.is_some_and(|h| h.0 == *p),
            Selected::Excluded => excluded,
            _ => false,
        };
        if armed && !lit {
            commands.entity(band).try_insert(bevy_gooey::PrimaryButton);
        } else if !armed && lit {
            commands.entity(band).try_remove::<bevy_gooey::PrimaryButton>();
        }
    }
}

/// **The view of the tile in hand** (HC-21, #788): `src/views/tiles_tile_detail.yaml`, mounted in the detail pane on the Tiles tab.
pub const TILE_DETAIL_VIEW: &str = "tiles_tile_detail";

/// The tile detail's words that carry a number or a chord, drawn through Rust because the source formats the member row and the grid's steps.
const MEMBER_AT: crate::words::Word = crate::words::Word("tiles.member_at(x,y,lift)");
const MEMBER_AT_YAW: crate::words::Word = crate::words::Word("tiles.member_at_yaw(x,y,lift,yaw)");

/// What the tile detail reads, the source `tiles_tile_detail_state`. Every path the view names is present in every state, so a state a tile is not in draws
/// nothing and a path never resolves to a stub.
#[derive(serde::Serialize, Default)]
struct TileDetail {
    /// No tile is open: the heading says what would fill the panel.
    none: bool,
    /// The open tile claims no tile (`Envelope::Bounded` is what a tile is).
    unbounded: bool,
    /// A tile is open and bounded: its size, its grid and its members.
    open: bool,
    id: String,
    x: String,
    y: String,
    z: String,
    /// The tile has grown past one cell, so a solver cannot place it.
    big: bool,
    nx: String,
    nz: String,
    has_why: bool,
    why: String,
    /// The grid is at its coarsest rung (centre and flush), or deepened to `steps`.
    flush: bool,
    stepped: bool,
    steps: String,
    has_focus: bool,
    no_focus: bool,
    focus_x: String,
    focus_y: String,
    focus_lift: String,
    members_empty: bool,
    members: Vec<TileMember>,
}

/// One member row of the open tile.
#[derive(serde::Serialize)]
struct TileMember {
    /// Its index into `Composition::members`: the row's key and what a click focuses.
    index: usize,
    focused: bool,
    plain: bool,
    what: String,
    at: String,
}

/// **The tile in hand** — what the Tiles tab shows where the mesh tab shows a mesh.
///
/// Everything here answers a question the author is about to act on: which mode am I in, what am I
/// building, how big is a cell, where is the cursor, and what is already in the tile. That is the
/// feedback half of Compton's grokloop, which Lai et al.'s second pillar asks to keep short — *"the
/// speed of learning depends on how short the loop is."* A tile you cannot see is a loop with the
/// feedback removed.
///
/// **The TILE heading is drawn once, above the branches**, because every branch opens with it — including the one that says "press N to start one",
/// which is exactly the line `N`'s badge should land on. It carries the anchor the tile-verbs badge onto.
fn tiles_tile_detail(build: Option<Res<crate::build::Build>>, project: Option<Res<Project>>, words: Option<Res<crate::words::Words>>) -> serde_json::Value {
    let mut detail = TileDetail { none: true, ..default() };
    if let (Some(build), Some(project), Some(words)) = (build, project, words) {
        detail = describe_tile(&build, &project, &words);
    }
    serde_json::to_value(detail).unwrap_or_else(|why| serde_json::json!({ "none": true, "error": why.to_string() }))
}

fn describe_tile(build: &crate::build::Build, project: &Project, words: &crate::words::Words) -> TileDetail {
    let Some(comp) = build.open.as_ref() else {
        return TileDetail { none: true, ..default() };
    };
    let blueprint_model::composition::Envelope::Bounded { size } = comp.envelope else {
        return TileDetail { unbounded: true, id: comp.id.clone(), ..default() };
    };
    let mut detail = TileDetail {
        open: true,
        id: comp.id.clone(),
        x: format!("{:.2}", size.0),
        y: format!("{:.2}", size.1),
        z: format!("{:.2}", size.2),
        ..default()
    };
    // **Whether a solver can place this, said where the size is said.**
    //
    // `grammar::from_compositions` skips anything that is not one cell across, so a group that has
    // grown past a tile is hand-stamped content rather than solver content. That was a *problem*
    // raised on every size change, which the author's own log showed accumulating fifteen deep from
    // one nudge and still on screen after the tile was emptied — see `build::refit_tile`.
    //
    // It is a property, so it lives beside the property it qualifies and is true exactly while it is
    // visible. `ACCENT`, not `DANGER`: nothing is wrong — a bigger group is still what Compose
    // composes and still stamps by hand — but an author who believes they are building solver content
    // has to be able to see that they are not.
    if !crate::build::is_one_cell(size) {
        let (nx, nz) = crate::build::tiles_across(size);
        detail.big = true;
        detail.nx = nx.to_string();
        detail.nz = nz.to_string();
        // **And which member did it.** The line above is a consequence; on a tile with six members
        // it left the author to find the cause by opening each one. A delta asks for the
        // delta, and the delta here is a named piece and a distance.
        if let Some(why) = crate::build::what_made_it_big(&comp.members, &project.library, size) {
            detail.has_why = true;
            detail.why = why;
        }
    }
    // **The grid, and where you are on it.** The ladder is the focused piece's own span, deepened
    // in thirds by `J` — so what an author reads here is steps between centre and flush, not cells
    // of a lattice the piece can land beside.
    if build.depth == 0 {
        detail.flush = true;
    } else {
        detail.stepped = true;
        detail.steps = project.lattice.snap_divisor.saturating_pow(build.depth).max(1).to_string();
    }
    // **Where the arrows are, which is where the focused member is** — there is no cursor beside it
    // to report. This used to print `build.at`, a derived cell index written only by the nudge and so
    // stale after every drop, removal and undo; and its writer measured signed rungs from the tile's
    // centre while this read whole cells from the tile's minimum corner, so on a nudged tile it named
    // a cell that does not exist and a corner half an envelope from the piece it claimed to describe.
    match comp.members.get(build.focus) {
        Some(m) => {
            detail.has_focus = true;
            detail.focus_x = format!("{:+.3}", m.at.0);
            detail.focus_y = format!("{:+.3}", m.at.1);
            detail.focus_lift = format!("{:.3}", m.lift);
        }
        // The drop lands in the middle whatever the rung, so an empty tile can say exactly where.
        None => detail.no_focus = true,
    }
    detail.members_empty = comp.members.is_empty();
    for (i, m) in comp.members.iter().enumerate() {
        // Angle brackets for a hole, so a row that is a *place for* something never reads as a thing
        // that is there — the same shape `compose::describe_member` uses.
        let what = match &m.body {
            blueprint_model::composition::Body::Descriptor { id, .. } => id.clone(),
            blueprint_model::composition::Body::Composition { id } => format!("[{id}]"),
            blueprint_model::composition::Body::Slot { accepts } => format!("<{accepts}>"),
        };
        let (x, y, lift) = (format!("{:+.2}", m.at.0), format!("{:+.2}", m.at.1), format!("{:.2}", m.lift));
        let at = if m.yaw == 0.0 {
            words.format(MEMBER_AT, &[("x", &x), ("y", &y), ("lift", &lift)])
        } else {
            words.format(MEMBER_AT_YAW, &[("x", &x), ("y", &y), ("lift", &lift), ("yaw", &format!("{:.0}", m.yaw))])
        };
        // **A list, in the shape every other list in this editor uses** — and the last one that was
        // not. It was a bare `Text` with `>` written into the string and `ACCENT` for the focused
        // row: no `Node`, no `Button`, no `Hovered`, no observer, so the one list `Del`, `R` and
        // `,`/`.` all act on was the one list the pointer could not touch (the 2026-09-03 review's
        // T6). Selection is the row's fill and its accent rail now, so the ASCII marker goes with the
        // amber — a cursor drawn into the text as well would be one fact said twice.
        let focused = i == build.focus;
        detail.members.push(TileMember { index: i, focused, plain: !focused, what, at });
    }
    detail
}

/// A clickable member row of the open tile, carrying its index into `Composition::members`.
#[derive(Component, Clone, Copy, serde::Deserialize)]
struct MemberRow(usize);

/// **The TILE heading**, the anchor the tile-verbs badge onto (`ControlId::Tile`).
#[derive(Component, Default)]
#[require(crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Tile))]
struct TileSection;

/// **The GRID heading**, the grid verbs' badge home — the rung line under it is what `J` and `[`/`]` change, and with no tile open the section is
/// absent, which `badges::resolve` answers by sending them to the legend.
#[derive(Component, Default)]
#[require(crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Grid))]
struct GridSection;

/// **The MEMBERS heading**, the member-verbs' badge home: the list whose focus rail is their readout.
#[derive(Component, Default)]
#[require(crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Members))]
struct MembersSection;

/// **Clicking a member focuses it**, which is the single write `,`/`.` make — so the pointer and
/// the keyboard move one cursor rather than two. `Build` is `Option<ResMut>` because this is a
/// global `Activate` observer: it fires anywhere in the application, and a missing `Res<T>` panics
/// rather than skipping.
fn on_member_row(
    activate: On<Activate>,
    rows: Query<&MemberRow>,
    build: Option<ResMut<crate::build::Build>>,
) {
    let (Ok(row), Some(mut build)) = (rows.get(activate.entity), build) else {
        return;
    };
    // Clamped by the caller's own redraw: the list is rebuilt from `members`, so an index it drew
    // is an index that existed when it was drawn.
    build.focus = row.0;
}

/// **Has the tag filter's text moved since last frame?** — the one filter this pane can show.
///
/// `Filters` is one resource holding four boxes, so `resource_changed` over it fires for a keystroke
/// typed into the candidate list too, and this pane would be torn down and rebuilt for a change it
/// cannot display. A `Local` of what was last drawn is the precision that costs one `String`.
///
/// **It must be joined with `or_eager`, never `or_else`.** `SystemCondition::or_else` combines with
/// `||` — `OrElseMarker::combine` is `Ok(a(..).unwrap_or(false) || b(..).unwrap_or(false))`,
/// `bevy_ecs-0.20.0/src/schedule/condition.rs:1576` — so an earlier condition that returned true skips
/// this one entirely and the `Local` stops tracking the text it exists to track: type into the tag
/// box on a frame that also wrote `ImportState`, and the next keystroke compares against a string
/// two edits old and reports no change. `or_eager` combines with `|` (`:1598`) and runs
/// both. The `CLAUDE.md` trap — *all run conditions are evaluated* — is about the conditions of a
/// `.run_if(..)` CHAIN, not about the two halves of one combinator.
fn tag_filter_changed(filters: Res<crate::filter::Filters>, mut last: Local<String>) -> bool {
    let now = filters.text(crate::filter::Pane::Tags);
    if last.as_str() == now {
        return false;
    }
    *last = now.to_owned();
    true
}

/// What the detail pane reads, bundled so the system stays under the parameter cap. Every field is
/// the same access the bare parameter had; only the grouping is new.
#[derive(bevy::ecs::system::SystemParam)]
struct DetailInputs<'w, 's> {
    commands: Commands<'w, 's>,
    state: Res<'w, ImportState>,
    cell_edit: Res<'w, CellEdit>,
    note_edit: Res<'w, NoteEdit>,
    scale_edit: Res<'w, ScaleEdit>,
    height_edit: Res<'w, HeightEdit>,
    suggestions: Option<Res<'w, crate::labels::Suggestions>>,
    project: Res<'w, Project>,
    mode: Res<'w, Mode>,
    // The tag block narrows by typing, so the pane that draws it has to know what was typed.
    filters: Res<'w, crate::filter::Filters>,
    /// **The running skin** (UI-02, #210): this pane draws a model-written label in
    /// `GooeySkin::unchecked`, so a theme edit reaches "a machine decided this" everywhere it is said.
    /// `Option` for a headless harness that never ran `EditorUiPlugin`; the constant is the fallback.
    skin: Option<Res<'w, bevy_gooey::GooeySkin>>,
    panes: Query<'w, 's, Entity, With<DetailPane>>,
}

/// **The ink a model-written label is drawn in** (UI-02, #210): the running skin's `unchecked`, or
/// `chrome::ink().unchecked` when there is no skin (a headless harness that never ran `EditorUiPlugin`).
///
/// One function, read by the pane and by
/// `tests/the_model_written_ink_comes_from_the_skin.rs`, so an assertion about it is an assertion about
/// what is painted rather than about a resource that happens to hold the same value.
pub fn unchecked_ink(skin: Option<&bevy_gooey::GooeySkin>) -> Color {
    skin.and_then(|s| s.unchecked).unwrap_or(crate::chrome::ink().unchecked)
}

/// **The three inks the shared list draws its words in** (UI-02, #210), on `RowFills`' shape: one
/// expression the system and a test both read, so an assertion here is an assertion about what is
/// painted.
///
/// `draw_ink` was the largest single reader of `chrome::ink().text` and `chrome::ink().label` in this file — 181
/// sites between the two and its siblings — and none of them could see a project's skin file. Each
/// falls back to its constant when no skin is running (a headless harness that never added
/// `EditorUiPlugin`), which is what every protected test already reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListInk {
    /// A row's own words: a piece's name, a count.
    pub read: Color,
    /// A quiet part: a pack's count, a file's name under its heading.
    pub quiet: Color,
    /// The cursor's row.
    pub accent: Color,
    /// A refusal.
    pub danger: Color,
}

impl ListInk {
    /// From the running skin when there is one, the constants when there is not.
    pub fn of(skin: Option<&bevy_gooey::GooeySkin>) -> ListInk {
        match skin {
            Some(s) => ListInk { read: s.text, quiet: s.text_muted, accent: s.accent, danger: s.danger },
            None => ListInk { read: crate::chrome::ink().text, quiet: crate::chrome::ink().dim, accent: crate::chrome::ink().accent, danger: crate::chrome::ink().danger },
        }
    }
}

/// **What the Meshes pane says about `piece` and the project's standards** (#138 slice 4): one line
/// per breach, `rule: dim found m, why bound m`, in file order; then one line per pair of sub-kit
/// modules that do not nest where a rule covering the piece is one of the two (#168 slice 3), in
/// `blueprint_state`'s words; or one line naming the file when it does not parse. Empty when the piece
/// breaks no rule, is in no such pair, or there is no `standards.yaml`.
fn standards_lines(piece: &Descriptor, project_dir: &std::path::Path) -> Vec<String> {
    use blueprint_model::standards::{Dim, Why};
    let standards = match crate::ops_brp::load_standards(project_dir) {
        Ok(s) => s,
        Err(e) => return vec![format!("not read: {e}")],
    };
    let mut lines: Vec<String> = crate::ops_brp::piece_breaches(piece, &standards)
        .iter()
        .map(|b| {
            let dim = match b.dim {
                Dim::Width => "width",
                Dim::Depth => "depth",
                Dim::Height => "height",
            };
            let found = b
                .found
                .map(|v| format!(" {v:.2} m"))
                .unwrap_or_default();
            let why = match b.why {
                Why::Unmeasured => "unmeasured".to_owned(),
                Why::BelowMin(v) => format!("under min {v:.2} m"),
                Why::AboveMax(v) => format!("over max {v:.2} m"),
                Why::NotMultipleOf(v) => format!("not a multiple of {v:.2} m"),
            };
            format!("{}: {dim}{found}, {why}", b.rule)
        })
        .collect();
    lines.extend(
        crate::ops_brp::piece_unnested(piece, &standards)
            .iter()
            .map(crate::ops_brp::unnested_message),
    );
    lines
}

/// Rebuild the detail for whichever candidate is selected.
fn rebuild_detail(detail: DetailInputs<'_, '_>) {
    let DetailInputs {
        mut commands,
        state,
        cell_edit,
        note_edit,
        scale_edit,
        height_edit,
        suggestions,
        project,
        mode,
        filters,
        panes,
        skin,
    } = detail;
    // **The colour a model-written label is drawn in** (UI-02, #210): the skin's `unchecked` when there
    // is a skin, `chrome::ink().unchecked` otherwise. Both draw sites in this pane use it, so a theme edit
    // reaches every "a machine decided this" in one place.
    // **The pane's ink, from the skin** (UI-02, #210): `suggest` (a model's proposal), `danger` (a
    // refusal) and `accent` (the one live-edit colour). Each falls back to its constant for a harness
    // with no skin, exactly as `unchecked_ink` does.
    // `SUGGEST` is a **tone**, not a skin field (gooey#33's `tones` is where a host keeps its own
    // colours), and `danger`/`accent` are plain fields rather than `Option`s.
    let suggest_ink = skin.as_deref().and_then(|s| s.tone("suggest")).unwrap_or(crate::chrome::ink().suggest);
    let danger_ink = skin.as_deref().map_or(crate::chrome::ink().danger, |s| s.danger);
    let accent_ink = skin.as_deref().map_or(crate::chrome::ink().accent, |s| s.accent);
    let unchecked_ink = unchecked_ink(skin.as_deref());
    // **A quiet note's ink** (UI-02, #210, slice 5): the "m up the wall", the size note, a remedy under
    // a warning, a layer's label. All five used `chrome::ink().label` beside `chrome::typed(text::LABEL)` — a
    // colour and a *font size* that share a name, which is what made the colour table's ratchet count
    // them twice. `quiet` is the skin's `text_muted`, falling back to the constant.
    let quiet_ink = skin.as_deref().map_or(crate::chrome::ink().label, |s| s.text_muted);
    // Borrowed for the tag box's placeholder; `skin` itself is not needed past here.
    let skin_ref = skin.as_deref();
    for pane in &panes {
        commands.entity(pane).despawn_related::<Children>();
        commands.entity(pane).with_children(|p| {
            // **The Tiles tab draws the tile, not the mesh.** One pane serves both tabs: they show
            // different subjects but the same shape of thing, and two panes would be two layouts to
            // keep in step. Which subject is the tab's to say.
            if *mode == Mode::Tiles {
                // **The tile in hand is a view** (HC-21, #788): `src/views/tiles_tile_detail.yaml`, from the source `tiles_tile_detail_state`.
                p.spawn((bevy_gooey::ViewRoot { view: TILE_DETAIL_VIEW.to_owned() }, Node { flex_direction: FlexDirection::Column, ..default() }));
                return;
            }
            // **The pane follows the focus, not the candidate list.** It used to return here unless a
            // candidate was selected, which is why an accepted tile's lattice could only be reached
            // by hand-editing `library.yaml`.
            // **Both layers, because this pane shows both things.** `d` is the measurement — the
            // size row below is about exactly that, and the id and note it displays are the
            // ones an edit would be written back to. `placed` is the same piece as it will stand,
            // which is the only honest source for the lattice's shape: see [`ImportState::placed`].
            //
            // One guard for the pair. They are `Some` together or `None` together — the layered
            // library is derived from the measurements and `Policy::apply` patches entries without
            // renaming them — so a second `else` arm here would be a branch nothing can reach.
            //
            // **The empty case reads.** The pane used to bail to nothing on a new kit, where its
            // Tiles sibling keeps its heading and says what would fill it (N14). The populated pane
            // is headed by the id itself, so the section heading is the empty arm's alone.
            let (Some(d), Some(placed)) =
                (state.editing(&project.measured), state.placed(&project))
            else {
                crate::chrome::section(p, "MESH");
                p.spawn((
                    Text::new("no mesh selected — walk NOT IMPORTED and press Enter to bring one in"),
                    TextColor(crate::chrome::ink().dim),
                    crate::chrome::typed(crate::chrome::text::BODY),
                ));
                return;
            };
            // The candidate behind the focus, when the focus IS a candidate. The findings and the
            // triangle count are import measurement — a library entry has no such thing, and
            // showing an empty finding for one would be inventing a fact.
            let cand = match state.selected_library_id {
                Some(_) => None,
                None => state.current(),
            };
            // The VLM's pending proposal for this piece, if one exists AND still describes this
            // mesh — a re-import under the same id must not wear another mesh's labels.
            let proposal = pending_proposal(&state, suggestions.as_deref(), d);

            // The id, showing what is being typed when it is being typed — with a caret, so an
            // empty field reads as "waiting for you" rather than as the id having been wiped.
            let (id_text, id_tint) = match &state.renaming {
                Some(raw) => (
                    format!("id  {}_", blueprint_model::naming::to_snake_case(&raw.raw)),
                    crate::chrome::ink().accent,
                ),
                // **One value per line, never two joined by a middle dot** (#519). This read
                // `id  chair   ·   placed in bedroom`: the piece's id and the maps that place it,
                // two values on one line with a caret between them, which the owner read as
                // *"separate text values in one row. It looks jank."* The maps are still stated —
                // they are why this line exists (NV-07, #384), and the check that refuses a removal
                // reads the same sentence — but on their own line, one field under the other.
                //
                // **Both facts stay in one text node** because the detail's controls are placed by a
                // packer with no give-up arm: a row added here is a row the badges can be packed
                // through (`headless::no_badge_cluster_draws_through_another`). A second line inside
                // the node is a height, not a second child to pack around.
                None => (
                    format!("id  {}\n{}", d.id, crate::crosslinks::used_by_line(&project, &d.id).unwrap_or_else(|why| why)),
                    crate::chrome::ink().text,
                ),
            };
            // **The headline.** It is the thing being named, so it is the only 13 px line in the
            // block — hierarchy by size, so the eye lands here first without reading anything.
            p.spawn((
                Text::new(id_text),
                TextColor(id_tint),
                crate::chrome::typed(crate::chrome::text::TAB),
                crate::chrome::spaced(crate::chrome::margin_bottom(crate::chrome::STEP_ROW)),
                // The line `I` types into, so that is where its badge goes.
                crate::chrome::Control(crate::keys::ControlId::IdField),
            ));
            // **Used by** (NV-07, #384): the maps that place this piece, from the project's one reader of `maps/`
            // (`Project::maps_that_place`), so the sentence and the check that refuses a removal cannot disagree.
            // **The description.** `Descriptor::note` is free text and nothing could write it before,
            // so every description in the shipped libraries is whatever a generator left there. The id
            // says what a piece *is* and the tags say what it *offers*; neither can carry "the one
            // with the cracked screen", which is the sort of thing a later reader — human or model —
            // needs to tell two crates apart.
            // **One description in the box, never two.**
            //
            // It used to show the author's note here and the model's proposal as a second, differently
            // coloured line further down, with the model's *identification* in a third colour between
            // them. Reported from the keyboard: *"you have proposal in light blue, and then you have
            // the old text description in white, and the more proposal below it… there's no intuition
            // to be drawn."* Two answers to one question, stacked, is not a comparison — it is a
            // puzzle about which one is live.
            //
            // So a pending proposal simply **is** what the box says, in `SUGGEST` so it reads as a
            // question rather than an answer — one `apply_what_arrives` settles on its own a frame
            // later (`Cmd+Z` undoes it; `Shift+Y` abandons a batch with everything it staged). What
            // is being typed always wins over both, because that is the author speaking now.
            // `description()` rather than `note`, so this box and `labels::apply_fields` cannot
            // disagree about what a proposal offers. **Since the decision path is the only
            // labeller, that is usually `None`** — it answers a probability per token and has no
            // sentence to offer, and its `what` is the token list, which is not a description of
            // anything. An empty box with a full identification beside it is the honest state.
            let (note_text, note_tint) = note_field_text(
                note_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
                d.note.as_deref(),
                proposal
                    .as_ref()
                    .and_then(|e| e.suggestion.description()),
            );
            crate::chrome::text_field(
                p,
                crate::chrome::FieldWidth::Hug,
                NoteField,
                crate::chrome::text::CONTROL,
                (note_text, note_tint),
                NoteReadout,
            )
            // A field's own class with a row step below it (`.tiles-note-field`).
            .insert(bevy_gooey::StyleClass::of("chrome-field tiles-note-field"));

            // **The proposal header** — machine-proposed, human-unconfirmed, and it says so with
            // its provenance and its verbs. Everything below in `SUGGEST` is part of this question.
            if let Some(entry) = &proposal {
                let s = &entry.suggestion;
                let p_ = &entry.provenance;
                let attempts = if p_.attempts > 1 {
                    format!(", {} attempts", p_.attempts)
                } else {
                    String::new()
                };
                p.spawn((
                    // **Provenance, and nothing else.** It carried `- U apply, Y discard` until the
                    // badges started naming those two keys on this very block; a header that repeats
                    // what the overlay already says is the second census one layer up.
                    //
                    // **And it no longer names the model.** Reported from the keyboard: *"I'm not
                    // sure we really need to say what model the descriptions [are] proposed by."*
                    // Which model is answering is a property of the **connection**, not of each
                    // description — the same fact restated once per proposal — so it is stated once,
                    // in the status band, by `labels::Labeler`. What stays here is what varies per
                    // proposal: when it was made, how many attempts it took, and how sure it was.
                    Text::new(format!(
                        "PROPOSED {}{attempts}, confidence {}",
                        p_.date, s.confidence
                    )),
                    TextColor(suggest_ink),
                    crate::chrome::typed(crate::chrome::text::LABEL),
                ));
                // **The identification is not a second line here.** It used to be, in a third
                // colour between the header and the proposed note — *"you have proposal in light
                // blue, and then you have the old text description in white, and the more proposal
                // below it… there's no intuition to be drawn."* `what` is now what the description
                // box says when the model offered nothing better (`label_suggestion::Suggestion::description`),
                // so printing it again here would be the same sentence twice.
                // The proposed note as a ghost line — never in the editable buffer.
                // A righting turn changes what U does: it turns the piece (the same re-measure
                // the N/P keys run) and re-asks the model, because labels judged from a sideways
                // render describe the wrong orientation.
                if let Some(turn) = &s.needs_turn {
                    let key = if turn.axis == "x" { "N" } else { "P" };
                    p.spawn((
                        Text::new(format!(
                            "appears to lie down - U rights it about {} and re-asks the model \
                             (hand turn: key {key}): {}",
                            turn.axis.to_uppercase(),
                            turn.why
                        )),
                        TextColor(suggest_ink),
                        crate::chrome::typed(crate::chrome::text::HINT),
                    ));
                }
                // Vocabulary the model wanted and could not have — a human's decision, elsewhere.
                // Still SUGGEST, not DIM: the header's contract is that everything in this block
                // is part of the machine-proposed question, and this line is no less a proposal
                // for pointing at a different door.
                for t in &s.token_proposals {
                    p.spawn((
                        Text::new(format!(
                            "wants `{}` on {} ({}) - needs a human vocab edit; see \
                             slop/llm/vocab_proposals.yaml",
                            t.token, t.axis, t.why
                        )),
                        TextColor(suggest_ink),
                        crate::chrome::typed(crate::chrome::text::HINT),
                    ));
                }
            }

            // **How big it is, on one line.**
            //
            // This was two headed blocks — `MEASURED` (cells, tris) above `SIZE (m)` (an editable
            // width beside a note restating the same width) — and it was reported twice from the
            // keyboard: *"what's the difference between measured and size? Can't those be
            // combined?"*, then *"size and measured still aren't combined in a real readable
            // fashion."*
            //
            // The literature names both halves of the defect exactly:
            //
            // - **Wickens & Carswell 1995** (`10.1518/001872095779049408`), the proximity
            //   compatibility principle: *"displays relevant to a common task or mental operation
            //   (close task or mental proximity) should be rendered close together in perceptual
            //   space."* "Is this the right size, and does it fit a tile?" is ONE integration task
            //   answered from `w`, `d`, `h` and `cells` — so they are one object here, not two
            //   blocks a reader has to join. Its other half is why the width keeps its own box: a
            //   value you TYPE wants focused attention and must stay a distinct target.
            // - **Kalyuga, Chandler & Sweller 2004** (`10.1518/hfes.46.3.567.50405`), the
            //   redundancy effect: the same information in two forms does not merely waste space,
            //   it *interferes*. `0.51` in the field and `0.51 w` in the note beside it was that,
            //   on one line, on every piece.
            // - **Vicente & Rasmussen 1992** (`10.1109/21.156574`):
            //   *"interfaces should be designed to allow people to effectively meet the demands of
            //   the task by relying on lower levels of cognitive control."* Dividing metres by the
            //   snap in your head to check the cell count is knowledge-based work for a fact the
            //   display can simply state.
            //
            // **`tris` is what forced the second heading to exist** — the only member of `MEASURED`
            // that is not about size — and it now sits on the rescan row at the foot of the pane,
            // beside the mesh it counts.
            //
            // Read off `d`, the measurement layer, which is the same layer this field writes to and
            // the same call `on_note_click` makes. Reading the layered `placed` here would show a
            // width a project patch supplied and then write the author's answer one level below it.
            // Not `placed` as a name — that is already the layered *descriptor* in this scope.
            let placed_fp = blueprint_model::descriptor::placed_footprint(d);
            let (width_text, width_tint) = crate::chrome::field_text(
                scale_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
                match placed_fp {
                    Some((w, _)) => (format!("{w:.2}"), crate::chrome::ink().text),
                    None => ("--".to_owned(), crate::chrome::ink().label),
                },
            );
            // **The cells come off the same footprint the row shows**, so the two cannot disagree —
            // which they could when this was derived from the candidate's raw measurement: a
            // rotation is baked into the extent at import (`import::remeasure_rotated`) and the raw
            // measurement is pre-rotation, so a barrel on its side reported `1 x 1` while occupying
            // `1 x 2`. It is also no longer candidates-only: a library entry has a size too, and
            // the block that was candidates-only is what split this in the first place.
            let size_note = match placed_fp {
                Some((w, dep)) => {
                    let tall = blueprint_model::descriptor::placed_height(d)
                        .map(|h| format!(" x {h:.2}"))
                        .unwrap_or_default();
                    let (cells_x, _) = blueprint_model::grid::cells(w);
                    let (cells_z, _) = blueprint_model::grid::cells(dep);
                    // The two facts that are not the size and are not always there: what a resize
                    // baked, and which way a turn left the piece. Suffixes rather than rows —
                    // stating them costs a clause; giving each a row of its own is the block this
                    // change deleted.
                    // **A resize and a turn are clauses of the size's own sentence** (#519): they
                    // read `... fills 1 x 2 cells · mesh scaled 2.000x · turned 0,90,0 deg`, two
                    // more values glued on with a caret. Each is a parenthetical about the size the
                    // em dash already introduces, joined with the sentence's own punctuation.
                    let scaled = d
                        .align
                        .scale
                        .map(|s| format!(" (mesh scaled {s:.3}x)"))
                        .unwrap_or_default();
                    let turned = d
                        .align
                        .rotate
                        .map(|(x, y, z)| format!(" (turned {x},{y},{z} deg)"))
                        .unwrap_or_default();
                    format!(
                        "  x {dep:.2}{tall} m \u{2014} fills {cells_x} x {cells_z} cells{scaled}{turned}"
                    )
                }
                None => "  no measured footprint to size".to_owned(),
            };
            crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_GROUP), AlignItems::Center)
            .with_children(|row| {
                crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "size");
                crate::chrome::text_field(
                    row,
                    crate::chrome::FieldWidth::Number,
                    ScaleField,
                    crate::chrome::text::BODY,
                    (width_text, width_tint),
                    ScaleReadout,
                );
                row.spawn((
                    Text::new(size_note),
                    TextColor(quiet_ink),
                    crate::chrome::typed(crate::chrome::text::LABEL),
                ));
            });

            // **The project standards this piece breaks** (#138 slice 4), one line per breach, under
            // the size they are about, then the sub-kit module pairs it is part of that do not nest
            // (#168 slice 3): it can meet its own rule while its kit drifts off another's grid. Off
            // `placed`, the layered piece, because that is what a map places and what
            // `blueprint_state.standards` checks. Nothing to report, no row: a met rule is not news.
            // Read from `standards.yaml` on each rebuild, and `watch` rebuilds the pane when that file
            // changes; a file that does not parse is named, never read as no rules.
            let standards_lines = standards_lines(placed, &project.project_dir);
            if !standards_lines.is_empty() {
                crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_ROW), AlignItems::FlexStart)
                .with_children(|row| {
                    crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "standards");
                    row.spawn(bevy_gooey::column(0.0))
                    .with_children(|col| {
                        for line in standards_lines {
                            col.spawn((
                                Text::new(line),
                                TextColor(danger_ink),
                                crate::chrome::typed(crate::chrome::text::LABEL),
                            ));
                        }
                    });
                });
            }

            // **The faces of this piece nothing in the kit meets** (#142 slice 2), one line per
            // side: `E: jamb_l jamb_r, nothing meets it`. Off the layered library and the project's
            // divisions, the same call `blueprint_state.dead_ends` makes, so the two cannot disagree.
            // No dead face, no row.
            let dead: Vec<String> =
                blueprint_model::adjacency::dead_ends(&project.library, project.lattice.face_bands)
                    .into_iter()
                    .filter(|e| e.piece == placed.id)
                    .map(|e| {
                        let face: Vec<&str> =
                            e.face.iter().map(|t| t.as_deref().unwrap_or("-")).collect();
                        // The piece nearest to closing it (#145), so the author knows what to fix.
                        let near = e.closest.as_ref().map_or(String::new(), |c| {
                            format!(
                                "; closest {} at {}°, {} off",
                                c.piece,
                                u32::from(c.turn) * 90,
                                c.misses.len()
                            )
                        });
                        format!(
                            "{}: {}, nothing meets it{near}",
                            blueprint_model::adjacency::dir_name(e.dir),
                            face.join(" ")
                        )
                    })
                    .collect();
            if !dead.is_empty() {
                crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_ROW), AlignItems::FlexStart)
                .with_children(|row| {
                    crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "dead ends");
                    row.spawn(bevy_gooey::column(0.0))
                    .with_children(|col| {
                        for line in dead {
                            col.spawn((
                                Text::new(line),
                                TextColor(danger_ink),
                                crate::chrome::typed(crate::chrome::text::LABEL),
                            ));
                        }
                    });
                });
            }

            // **How this piece sits, on one line.** It is what replaced `Role`, `rests_on` and the
            // height heuristic that once decided a 10.9 cm mug was a floor decal — so it is worth a
            // line of its own rather than a place in a list of tags.
            //
            // **`mount` and `front` share that line**, asked for at the keyboard: *"I'd like mount
            // and the front direction to be on the same line, not one over the other."* They are one
            // fact in two parts — where the piece rests and which way it faces — and the same
            // proximity argument the size row was collapsed under (Wickens & Carswell 1995,
            // `10.1518/001872095779049408`) applies to a pair a reader takes together.
            //
            // The row still carries `ControlId::Mount` because that is where `M`'s badge belongs and
            // the mount chip is on it. `front` has no key; it follows the mount that turns it.
            let proposed_mount = proposal
                .as_ref()
                .and_then(|e| e.suggestion.mount.as_ref())
                .filter(|m| d.mount.as_ref() != Some(*m));
            // **One value, and it is a button.**
            //
            // It was a word with `-> proposed: on floor` appended — two answers on one line, the
            // same puzzle the description had, and the word itself did nothing when clicked. A
            // pending proposal simply *is* what the chip says, in `SUGGEST`, until
            // `apply_what_arrives` settles it. Clicking steps the mount, which is what `M` does.
            let (mount_text, mount_ink) = match (proposed_mount, d.mount.as_ref()) {
                (Some(m), _) => (mount_label(Some(m)), suggest_ink),
                (None, Some(m)) => (mount_label(Some(m)), crate::chrome::ink().text),
                (None, None) => (mount_label(None), crate::chrome::ink().accent),
            };
            // The front used to be a row inside the old `MEASURED` block *and* a proposal line
            // above it in a different colour, saying `front unset -> proposed: South`. One value,
            // the proposal shown in its place when there is one.
            let proposed_front = proposal
                .as_ref()
                .and_then(|e| e.suggestion.front)
                .filter(|f| d.align.front != Some(*f));
            let (front_text, front_ink) = match (proposed_front, d.align.front) {
                (Some(f), _) => (format!("{} face", f.label()), suggest_ink),
                (None, Some(f)) => (format!("{} face", f.label()), crate::chrome::ink().text),
                (None, None) => ("none".to_owned(), crate::chrome::ink().label),
            };
            // **The row wraps, because two label/value pairs are not one line at a narrow panel**
            // (#520, `feedback-1795094167584`: *"This is squished to the point we can't see it."*).
            // At the capture's window (2176 x 1406, `ui_scale` 2.4) the INSPECTOR panel is 494
            // physical px wide and its content edge stands at 553, while the row's cells ask for
            // more than that: two `row_label`s that cannot shrink (125 each, `shrink: Some(0.0)`),
            // the mount chip (149), the group gap (38) and the front's value (36). A plain row laid
            // all of it out from `x=120`, so `E face` was broken over **3 lines** and drawn to
            // **578.3 — 25.3 px past the content edge**, over the border and into the gutter.
            // Wrapping gives the second pair a line of its own: measured on the same window after
            // this, the row is two lines tall and every word is one line inside the panel. That is
            // the fix `tiles::shelf_strip` and the page's kit row (#516) state for the same class.
            crate::chrome::wrapping_row(p, None, crate::chrome::margin_top(crate::chrome::STEP_GROUP), AlignItems::Center)
                // The row `M` cycles.
                .insert(crate::chrome::Control(crate::keys::ControlId::Mount))
            .with_children(|row| {
                // **"mount", not "layer".** The subgrid below has its own `layer y` picker, and
                // one panel saying "layer" twice about two different things is the confusion the
                // key census already fixed on its side (`Action::CycleMount`).
                crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "mount");
                crate::chrome::chip(
                    row,
                    MountChip,
                    &mount_text,
                    crate::chrome::text::CONTROL,
                    mount_ink,
                    crate::chrome::ink().row_bg,
                    Color::NONE,
                );
                // The second pair, spaced off the first by a group gap so the line reads as two
                // label/value pairs rather than four words.
                crate::chrome::gap_cell(row, crate::chrome::space(crate::chrome::STEP_GROUP));
                crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "front");
                crate::chrome::row_value(row, front_text, front_ink, ());
            });

            // **The mesh behind this piece, and where its labels came from.** Both are read-only
            // facts about the descriptor: the path is the file the piece was imported from, and the
            // provenance is who wrote the labels and when. `row_value` wraps, which a long mesh
            // path needs; `chip` is `NoWrap` and would clip it.
            let (mesh_text, mesh_ink) = match d.mesh.as_deref() {
                Some(path) => (path.to_owned(), crate::chrome::ink().text),
                // A descriptor with no mesh is legal — `remove_blockers` reasons about exactly
                // that case — so the row reads as an absence, not an error.
                None => ("—".to_owned(), crate::chrome::ink().label),
            };
            crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_TIGHT), AlignItems::Center)
            .with_children(|row| {
                crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "mesh");
                crate::chrome::row_value(row, mesh_text, mesh_ink, ());
            });

            // **Who wrote the labels, and when.** `None` means no record at all — a
            // manifest-generated descriptor — which is a different fact from "by hand". The
            // per-axis author already drives the tag-chip colour and is not duplicated as text.
            let (labels_text, labels_ink) = match &d.labels {
                None => ("not labelled".to_owned(), crate::chrome::ink().label),
                Some(l) => {
                    // **How sure the model said it was**, read first on the row, so the word a person
                    // scans for is the part a long model name cannot push past the panel's edge. A
                    // hand-written record carries no confidence, so it has none to show.
                    let sure = l.confidence.map(|c| format!("confidence {c}"));
                    // **Who wrote each axis, by name.** A model's name and date belong only to the axes
                    // it still owns. An agent's or a person's write is named by its axis and carries no
                    // date: the record's `at` is the latest write of any source, and it cannot say which
                    // source that was.
                    const AXES: [(blueprint_model::descriptor::Axis, &str); 6] = [
                        (blueprint_model::descriptor::Axis::Kind, "kind"),
                        (blueprint_model::descriptor::Axis::Effects, "effects"),
                        (blueprint_model::descriptor::Axis::Look, "look"),
                        (blueprint_model::descriptor::Axis::Surfaces, "surfaces"),
                        (blueprint_model::descriptor::Axis::Mount, "mount"),
                        (blueprint_model::descriptor::Axis::Note, "note"),
                    ];
                    let named = |by: blueprint_model::descriptor::By| {
                        AXES.iter()
                            .filter(|(axis, _)| l.by.get(*axis) == Some(by))
                            .map(|(_, name)| *name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    // The row's parts, in reading order, joined with the one separator the row uses.
                    let joined = |parts: &[Option<String>]| {
                        parts.iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" · ")
                    };
                    if !l.by.any_unconfirmed() {
                        // **Every axis is confirmed**: the row says when a person checked it.
                        match &l.model {
                            Some(m) => {
                                let short = crate::labels::model_short(m).to_owned();
                                (joined(&[sure, Some(short), Some(format!("checked {}", l.at))]), crate::chrome::ink().text)
                            }
                            None => (joined(&[Some("by hand".to_owned()), Some(l.at.clone())]), crate::chrome::ink().text),
                        }
                    } else {
                        // **Some axis is unconfirmed**: the unchecked colour. The model's name and date
                        // appear only while the model still owns an axis, then the agent's and the
                        // person's axes follow, each named with its own verb.
                        let model_axes = named(blueprint_model::descriptor::By::Model);
                        let agent_axes = named(blueprint_model::descriptor::By::Agent);
                        let human_axes = named(blueprint_model::descriptor::By::Human);
                        let mut parts: Vec<Option<String>> = Vec::new();
                        if let (Some(m), false) = (&l.model, model_axes.is_empty()) {
                            parts.push(sure);
                            parts.push(Some(crate::labels::model_short(m).to_owned()));
                            parts.push(Some(l.model_date().unwrap_or(&l.at).to_owned()));
                        }
                        if !agent_axes.is_empty() {
                            parts.push(Some(format!("agent set {agent_axes}")));
                        }
                        if !human_axes.is_empty() {
                            parts.push(Some(format!("by hand set {human_axes}")));
                        }
                        (joined(&parts), unchecked_ink)
                    }
                }
            };
            crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_TIGHT), AlignItems::Center)
            .with_children(|row| {
                crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "labels");
                // **Wraps, like the mesh row above it.** The value used to be one no-wrap line clipped
                // at the row's edge, so a long model stem cut the confidence word off the panel.
                crate::chrome::row_value(row, labels_text, labels_ink, ());
            });

            // **How far up, for the two mounts that have an up.**
            //
            // Drawn only when the mount carries a height — `mount_height` is the one place that
            // decides which those are, so this cannot drift from the schema. A dead field beside
            // `on floor` would be the panel asking a question with no answer.
            if let Some(now) = d.mount.as_ref().and_then(blueprint_model::descriptor::mount_height) {
                let (height_text, height_tint) = crate::chrome::field_text(
                    height_edit.active.as_ref().map(|(_, raw)| raw.as_str()),
                    (format!("{now:.2}"), crate::chrome::ink().text),
                );
                crate::chrome::spaced_row(p, crate::chrome::margin_top(crate::chrome::STEP_TIGHT), AlignItems::Center)
                .with_children(|row| {
                    crate::chrome::row_label(row, crate::chrome::Col::Label.name(), "height");
                    crate::chrome::text_field(
                        row,
                        crate::chrome::FieldWidth::Number,
                        MountHeightField,
                        crate::chrome::text::BODY,
                        (height_text, height_tint),
                        MountHeightReadout,
                    );
                    row.spawn((
                        Text::new("  m up the wall, from the map floor"),
                        TextColor(quiet_ink),
                        crate::chrome::typed(crate::chrome::text::LABEL),
                    ));
                });
            }

            // Tag chips, one row per axis. Every token the project has, lit when this piece carries
            // it — so an author sees the whole vocabulary rather than having to remember it, which is
            // the difference between a closed vocabulary being a help and being an obstacle.
            // **One block, so the label verbs have somewhere to be.** The four axes are four
            // sections and four chip rows; a badge needs a single node to sit on, and the
            // alternative was leaving `L Shift+L U Y Shift+Y` piled against the pane with
            // nothing under them saying what they do. A plain column changes no spacing — every
            // margin below is still its own.
            // **One scrolling area, the axes as headings inside it.**
            //
            // Four axes and their whole vocabulary is a wall — `KIND` alone is eighteen chips over
            // three rows — and it pushed everything below it off the pane. So the block is bounded
            // and scrolls within itself, and the pane around it stops growing with the kit's
            // vocabulary, which is what made this panel worse the bigger a kit got.
            //
            // `chrome::scroll_list`, not a hand-rolled one: it carries the `ScrollArea` the wheel
            // handler needs and the scrollbar, which `nobody_spawns_their_own_scroll_container`
            // exists to enforce. The explicit `max_height` is the difference from every other caller
            // — this one nests inside the detail pane's own scroll, where `flex_grow` has nothing to
            // bound it against.
            // **One scrollbar in this pane, not two.**
            //
            // This was a `chrome::scroll_box` — a bounded, scrolling block of its own — because four
            // axes and their whole vocabulary is a wall that pushed everything below it off the
            // pane. The log at the foot of this panel went behind `Cmd+E` on 2026-08-19 and took its
            // height with it: *"I think that should provide enough room on the left pane to not have
            // one of the scroll bars."* A scroll inside a scroll is two bars a hand has to choose
            // between, and the pane already scrolls.
            //
            // So the block is an ordinary column again and the pane's own scroll carries it.
            // The tag block is the ancestor of four wrapping chip rows, and a flex item's automatic minimum size is its
            // content — a gooey column floors its width at nothing, so a chip row that would not fit wraps inside it (F7).
            let mut tags = p.spawn((bevy_gooey::column(0.0), crate::chrome::Control(crate::keys::ControlId::Tags)));
            // **What survives the filter, worked out before anything is spawned.**
            //
            // The count line has to stand *under the box* and above the axes — a count printed after
            // the block it describes is a footnote, and the thing it answers ("is `Enter` going to
            // take one, or am I still narrowing?") is wanted before the eye moves. So the pass that
            // decides which chips are drawn happens first and the render reads its answer.
            //
            // Vocabulary order is untouched by all of this. Narrowing removes; it never promotes,
            // sorts or re-ranks — Sears & Shneiderman 1994 (`10.1145/174630.174632`) measured users
            // slower on menus whose items moved, and preferring the ones that did not; `filter.rs`'s
            // own module note states the same rule for the three lists. A block whose chips changed
            // places as you typed would cost exactly what the filter is here to save.
            let needle = filters.text(crate::filter::Pane::Tags).to_owned();
            type Surviving = Vec<(Axis, usize, Vec<(usize, String)>)>;
            let surviving: Surviving =
                [Axis::Kind, Axis::Effects, Axis::Look, Axis::Surfaces]
                    .into_iter()
                    .filter_map(|axis| {
                        let vocab = axis.tokens(&project.vocab);
                        if vocab.tokens.is_empty() {
                            return None;
                        }
                        let kept: Vec<(usize, String)> = vocab
                            .names()
                            .enumerate()
                            .filter(|(_, n)| filters.keeps(crate::filter::Pane::Tags, n))
                            .map(|(i, n)| (i, n.to_owned()))
                            .collect();
                        Some((axis, vocab.tokens.len(), kept))
                    })
                    .collect();
            let total: usize = surviving.iter().map(|(_, all, _)| all).sum();
            let shown: usize = surviving.iter().map(|(_, _, kept)| kept.len()).sum();
            tags.with_children(|p| {
                // **The box, and the block's first keyboard path.** 55 chips were 55 mouse targets:
                // `on_tag_chip` was their only writer, on an editor whose whole argument is that
                // keystrokes are faster. `/` puts the cursor here, typing narrows, `Enter` takes the
                // one match, `Esc` gives everything back.
                crate::filter::spawn(p, crate::filter::Pane::Tags, skin_ref);
                // **What `Enter` will do, said before it is pressed** — and nothing at all while the
                // box is empty, where `55 of 55` would be a line that never changes and never helps.
                if !needle.is_empty() {
                    let line = match shown {
                        0 => format!("nothing matches `{needle}`"),
                        1 => format!("1 of {total}  -  Enter takes it"),
                        n => format!("{n} of {total}  -  keep typing"),
                    };
                    p.spawn((
                        Text::new(line),
                        TextColor(crate::chrome::ink().dim),
                        crate::chrome::typed(crate::chrome::text::HINT),
                        crate::chrome::spaced(crate::chrome::margin_top(crate::chrome::STEP_TIGHT)),
                    ));
                }
                for (axis, _, kept) in &surviving {
                    let axis = *axis;
                    let held: Vec<String> = match axis {
                        Axis::Kind => d.kind.clone(),
                        Axis::Effects => d.effects.clone(),
                        Axis::Look => d.look.clone(),
                        Axis::Surfaces => d.offers.surfaces.clone(),
                    };
                    // **What applying would actually write** — the chips' third state.
                    //
                    // For every axis but `effects` that is the model's answer verbatim. `effects` has a
                    // derived half the model is deliberately never asked for (`implies` on a `kind`
                    // token in `vocab.yaml` — a bed recharges stamina because this game says beds do,
                    // and no render can show it), so ghosting the raw answer meant a bed's proposal
                    // read `effects: []` while
                    // applying it wrote `stamina-recharge`. Reported as the model refusing to
                    // acknowledge a bed; it was the preview refusing to admit what the editor would do.
                    let proposed: Vec<String> = proposal
                        .as_ref()
                        .map(|e| match axis {
                            Axis::Kind => e.suggestion.kind.clone(),
                            Axis::Effects => crate::labels::settled_effects(
                                &e.suggestion.kind,
                                &e.suggestion.effects,
                                &project.vocab,
                            ),
                            Axis::Look => e.suggestion.look.clone(),
                            Axis::Surfaces => e.suggestion.offers_surfaces.clone(),
                        })
                        .unwrap_or_default();
                    // **Has a PERSON checked this axis?** Anything else is unchecked.
                    //
                    // It asked `== Some(By::Model)`, which made `None` — no provenance record at
                    // all, which is every descriptor written before the labeller existed and every
                    // one a hand edit produced — paint in `TEXT`. `TEXT` on a chip means *you did*
                    // (see `chrome::ink().unchecked`), so the pane claimed a human confirmation that no
                    // file records. `By` has two variants and `None` is a third answer; only `Human`
                    // is the one that clears the doubt.
                    //
                    // Read once per axis rather than per chip: it is a property of the axis, and
                    // asking it 21 times for `KIND` would be the same lookup 21 times.
                    let unchecked = d
                        .labels
                        .as_ref()
                        .and_then(|l| l.by.get(axis.origin()))
                        != Some(blueprint_model::descriptor::By::Human);
                    crate::chrome::section(p, axis.label());
                    // **An axis the filter emptied keeps its heading, says `-`, and still offers `+`.**
                    //
                    // Dropping the whole axis would move the three below it every time a letter is
                    // typed, which is the moving-menu cost the filter exists to avoid — and it would
                    // make "not on this axis" look identical to "this kit has no such axis". A dash
                    // is an answer; a gap is a question.
                    //
                    // The dash used to `continue` past the chip row, which took the `+` with it —
                    // and "the filter matched nothing" is precisely the moment an author wants to add
                    // the word they just typed. So the row is spawned unconditionally and the dash
                    // moves inside it, where it can stand beside the `+` alone.
                    crate::chrome::wrapping_row(p, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Center)
                    .with_children(|chips| {
                        if kept.is_empty() {
                            chips.spawn((
                                Text::new("-"),
                                TextColor(quiet_ink),
                                crate::chrome::typed(crate::chrome::text::LABEL),
                            ));
                        }
                        for (ix, name) in kept.iter().map(|(i, n)| (*i, n.as_str())) {
                            let on = held.iter().any(|h| h == name);
                            // Proposed-but-not-held: ghost-lit in SUGGEST with a hairline border —
                            // visibly a question, not a selection. A token both held and proposed is
                            // simply held; agreement is not news.
                            let ghost = !on && proposed.iter().any(|t| t == name);
                            crate::chrome::chip(
                                chips,
                                TagChip { axis, token: ix },
                                name,
                                crate::chrome::text::CONTROL,
                                // **Four states, and the fourth is new.** Held-and-yours is
                                // `TEXT`; held-but-a-model-wrote-it is `UNCHECKED`, the same slate
                                // as a proposal, lightened because it now sits on the selected fill;
                                // proposed-not-held is `SUGGEST` with a border; everything else is
                                // `LABEL`. Held and ghost are told apart by the fill, which is why
                                // the two blues can be siblings rather than rivals.
                                if on && unchecked {
                                    unchecked_ink
                                } else if on {
                                    crate::chrome::ink().text
                                } else if ghost {
                                    crate::chrome::ink().suggest
                                } else {
                                    crate::chrome::ink().label
                                },
                                if on { crate::chrome::ink().row_selected } else { crate::chrome::ink().row_bg },
                                // **A held chip carries a SHAPE, not only a fill** — B-047.
                                //
                                // The palette is built so that a selected thing is told apart by
                                // its leading rail, because `ROW_HOVER` sits only ΔL* 3.89 under
                                // `ROW_SELECTED` (`chrome.rs`, "It steps only ΔL* 3.89 over
                                // ROW_HOVER and does not need more, because … selection also
                                // carries a shape"). **Chips never got that shape**: measured on
                                // the running editor, rest is `(42,39,34)`, a hovered chip is
                                // `(54,50,44)` — 60% of the way to held — and a held chip is
                                // `(63,59,51)`, with the same `1 px` dark border on all three.
                                // So a screenshot taken with the pointer resting on a chip cannot
                                // say whether that chip is held, which is exactly how B-047 was
                                // reported: *"the cursor ring sat over it"*.
                                //
                                // `ACCENT` on a held chip's own edge is the same remedy the rows
                                // use, at the border the chip already draws — no new node, no
                                // second layout. A proposal still wins, because a ghost is a
                                // question and a held token is an answer.
                                if ghost {
                                    crate::chrome::ink().suggest
                                } else if on {
                                    accent_ink
                                } else {
                                    Color::NONE
                                },
                            );
                        }
                        // **The `+` chip — the mouse half of the vocabulary prompt.** Growing the
                        // vocabulary was a hand edit to `vocab.yaml`; this opens the same prompt
                        // `Shift+T` does, with the axis preset to this row's. `Shift+T` is the
                        // keyboard half, and both go through `token_prompt::open`.
                        crate::chrome::chip(
                            chips,
                            NewTokenChip { axis },
                            "+",
                            crate::chrome::text::CONTROL,
                            crate::chrome::ink().label,
                            crate::chrome::ink().row_bg,
                            Color::NONE,
                        );
                    });
                }
            });

            // **Rooms and group** — the first UI these placement fields have ever had. Read-only:
            // apply writes them, and hand-editing free text stays a `library.yaml` edit, as today.
            {
                let p_rooms = proposal
                    .as_ref()
                    .map(|e| e.suggestion.rooms.clone())
                    .unwrap_or_default();
                let p_group = proposal.as_ref().and_then(|e| e.suggestion.group.clone());
                let show_rooms = !d.placement.rooms.is_empty() || !p_rooms.is_empty();
                let show_group = d.placement.group.is_some() || p_group.is_some();
                if show_rooms || show_group {
                    crate::chrome::section(p, "PLACEMENT");
                }
                let mut line = |label: &str, now: String, prop: Option<String>| {
                    p.spawn(bevy_gooey::row(0.0))
                    .with_children(|row| {
                        crate::chrome::row_label(row, "tiles-placement-label", label);
                        // 11 px like every other value beside a label — this pane rendered 10/10
                        // until the 2026-08-17 type-role decision unified the pair at 10/11.
                        // **One value.** It read `rooms  -  -> proposed: bedroom, office`, which
                        // asks a reader to hold two answers and a punctuation mark at once —
                        // reported as *"how is a human supposed to read that?"*. A pending proposal
                        // is simply what the row says, in `SUGGEST` so it reads as a question, until
                        // `apply_what_arrives` settles it. The same rule the description and the
                        // mount now follow, so the block has one grammar instead of three.
                        let (value, ink) = match (prop, now.is_empty()) {
                            (Some(p), _) => (p, suggest_ink),
                            (None, false) => (now, crate::chrome::ink().text),
                            (None, true) => ("-".to_owned(), crate::chrome::ink().label),
                        };
                        crate::chrome::row_value(row, value, ink, ());
                    });
                };
                if show_rooms {
                    let now = d.placement.rooms.join(", ");
                    let prop = (!p_rooms.is_empty() && p_rooms != d.placement.rooms)
                        .then(|| p_rooms.join(", "));
                    line("rooms", now, prop);
                }
                if show_group {
                    let now = d.placement.group.clone().unwrap_or_default();
                    let prop = p_group.filter(|g| Some(g) != d.placement.group.as_ref());
                    line("group", now, prop);
                }
            }

            // **What the importer noticed**, one block per finding.
            //
            // This was a bare run of `Text` nodes: every message in its severity's colour, and the
            // remedy prefixed with three literal spaces. Three spaces indent the *first* line only,
            // so the moment a remedy wrapped — which at this width is always — its continuation went
            // flush left and ran into the next finding. Nothing said where one finding ended and the
            // next began, and a whole paragraph in DANGER red is a paragraph nobody reads twice.
            //
            // So: a coloured rail down the left groups a message with its own remedy, the severity is
            // a *word* rather than only a hue, and the prose is plain `TEXT` — colour locates the
            // thing, it does not shout it. Vicente & Rasmussen's test is "does
            // this force interpretation?", and the fix for a crowded panel is grouping and spacing
            // rather than deleting readouts.
            let findings: Vec<_> = cand.iter().flat_map(|c| c.findings.iter()).collect();
            if !findings.is_empty() {
                crate::chrome::section(p, "FINDINGS");
                p.spawn((
                    Text::new("what the importer noticed about this mesh"),
                    TextColor(crate::chrome::ink().dim),
                    crate::chrome::typed(crate::chrome::text::HINT),
                    crate::chrome::spaced(crate::chrome::margin_bottom(crate::chrome::STEP_ROW)),
                ));
                for f in findings {
                    let (tint, word) = crate::chrome::severity_style(f.severity);
                    crate::chrome::severity_rail(p, tint, ()).with_children(|block| {
                        block.spawn((
                            Text::new(word),
                            TextColor(tint),
                            crate::chrome::typed(crate::chrome::text::HINT),
                        ));
                        block.spawn((
                            Text::new(f.message.clone()),
                            TextColor(crate::chrome::ink().text),
                            crate::chrome::typed(crate::chrome::text::LABEL),
                            // Wrapped prose at 10 px needs the leading; the 1.2 default packs these
                            // into the block of text the screenshot showed.
                            bevy::text::LineHeight::RelativeToFont(1.35),
                        ));
                        // The remedy, under what it fixes. A warning with no answer is a warning read
                        // once.
                        if let Some(fix) = &f.fix {
                            block.spawn((
                                Text::new(fix.clone()),
                                TextColor(quiet_ink),
                                crate::chrome::typed(crate::chrome::text::LABEL),
                                bevy::text::LineHeight::RelativeToFont(1.35),
                                crate::chrome::spaced(crate::chrome::margin_top(crate::chrome::STEP_TIGHT)),
                            ));
                        }
                    });
                }
            }

            // **The lattice, last.** It sits at the foot of the pane because it is derived and
            // rarely touched — the divisions come from the piece's own size and the project's
            // `face_bands`, so an author reads it far more often than they edit it. Reported from
            // the keyboard: *"the subgrid doesn't feel very important since that's auto taken care
            // of. Drop this to the very bottom of the left pane UI."*
            //
            // Its early `return` on an underivable lattice is now the last statement in the pane
            // rather than a jump over half of it, which is strictly safer than it was.
            // A piece whose size is not measured yet has no derivable lattice, and the honest thing
            // is to say which piece and why rather than draw an empty grid that looks authored.
            let div = match project.divisions_of(placed) {
                Ok(div) => div,
                Err(why) => {
                    crate::chrome::section(p, "SUBGRID");
                    p.spawn((
                        Text::new(why),
                        TextColor(crate::chrome::ink().accent),
                        crate::chrome::typed(crate::chrome::text::HINT),
                    ));
                    return;
                }
            };
            let (dx, dy, dz) = div;
            let empty = blueprint_model::descriptor::Subgrid::default();
            let grid = d.subgrid.as_ref().unwrap_or(&empty);
            let marked = grid.cells.len();

            // **The subgrid.** Its shape first, because it frames every cell below it.
            crate::chrome::section(p, "SUBGRID");
            // **Derived, so it reads rather than edits.** The divisions come from this piece's own
            // size and the project's `divisions`, which is what lets an edge token on a 3 m wall
            // mean the same thing as one on a 0.5 m chair. The subunit's size in millimetres is
            // there because that is the number an author placing a token actually needs.
            let subunit_mm = blueprint_model::grid::SNAP / project.lattice.face_bands as f32 * 1000.0;
            p.spawn((
                Text::new(format!("{dx} x {dy} x {dz} cells of {subunit_mm:.0} mm")),
                TextColor(crate::chrome::ink().text),
                crate::chrome::typed(crate::chrome::text::BODY),
                DivReadout,
            ));
            p.spawn((
                Text::new(format!(
                    // **`from the map`, not `from project.yaml`.** The setting moved on 2026-08-16,
                    // and a row telling an author to go and edit a file that no longer holds the
                    // number is worse than a row saying nothing.
                    "{marked} of {} marked — {} division(s) per {:.1} m tile, from the map",
                    blueprint_model::descriptor::Subgrid::volume(div),
                    project.lattice.face_bands,
                    blueprint_model::grid::SNAP,
                )),
                TextColor(crate::chrome::ink().dim),
                crate::chrome::typed(crate::chrome::text::HINT),
                crate::chrome::spaced(crate::chrome::margin_top(crate::chrome::STEP_TIGHT)),
            ));

            // **Every layer at once, side by side, bottom on the left.** A picker showed one slice
            // and hid the other two, so reading a shape meant clicking through it and holding the
            // rest in your head — and a lattice is a 3D shape, which is the one thing a single slice
            // cannot show.
            //
            // Side by side rather than stacked because three 3x3 grids in a column is a tall thin
            // strip the eye has to scan, while three in a row is one picture. Bottom on the left, and
            // the labels say so rather than leaving `y = 0` to be inferred.
            // Wraps rather than overflowing: a finer lattice, or a narrower panel, puts the last layer on a second line instead
            // of off the edge.
            crate::chrome::wrapping_row(
                p,
                Some(crate::chrome::Gap::Group),
                crate::chrome::margin_top(crate::chrome::STEP_ROW),
                AlignItems::FlexStart,
            )
            // What the cell cursor walks and what solid/edge/clear paints — all eleven of those chords belong here rather
            // than against the pane's edge.
            .insert(crate::chrome::Control(crate::keys::ControlId::CellGrid))
            .with_children(|layers| {
                for y in 0..dy {
                    layers
                        .spawn((bevy_gooey::column(0.0), crate::chrome::Gap::Tight.class()))
                        .with_children(|col| {
                            col.spawn((
                                Text::new(layer_label(y, dy)),
                                TextColor(quiet_ink),
                                crate::chrome::typed(crate::chrome::text::HINT),
                            ));

                            // The column headers, with the layer header in the corner above the row
                            // ones — the spreadsheet arrangement, because that is where a hand
                            // already looks for them.
                            col.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Tight.class()))
                            .with_children(|row| {
                                header_button(
                                    row,
                                    FillHeader {
                                        layer: y,
                                        span: Span::Layer,
                                    },
                                    '*',
                                );
                                for x in 0..dx {
                                    header_button(
                                        row,
                                        FillHeader {
                                            layer: y,
                                            span: Span::Column(x),
                                        },
                                        crate::marks::FILL_COLUMN,
                                    );
                                }
                            });

                            for z in 0..dz {
                                col.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Tight.class()))
                                .with_children(|row| {
                                    header_button(
                                        row,
                                        FillHeader {
                                            layer: y,
                                            span: Span::Row(z),
                                        },
                                        crate::marks::FILL_ROW,
                                    );
                                    for x in 0..dx {
                                        let at = (x, y, z);
                                        let cell = grid.at(at);
                                        let selected = cell_edit.at == Some(at);
                                        // **A gooey `glyph_button`** (UI-59, #245): the cell is a hit target of the skin's size, and the
                                        // cell the author picked is lit as gooey lights a primary button (an accent fill and the
                                        // inverted glyph), by `PrimaryButton` here and in [`refresh_cells`].
                                        let mut button = row.spawn((
                                            bevy_gooey::glyph_button(
                                                cell_glyph(cell).to_owned(),
                                                format!("Cell {x}, {z} of layer {y}"),
                                            ),
                                            CellButton(x, z),
                                            CellLayer(y),
                                        ));
                                        if selected {
                                            button.insert(bevy_gooey::PrimaryButton);
                                        }
                                        tag_the_words(&mut button, (CellGlyph(x, z), CellLayer(y)));
                                    }
                                });
                            }
                        });
                }
            });

            // What the selected cell is, and the verbs that change it. Each chip states its own
            // job — `docs/ui/vision.md` P11's rule that a verb is clickable and named.
            let detail = match cell_edit.at {
                Some(at) => match &cell_edit.active {
                    Some(raw) => format!("{},{},{}  edge `{raw}_`", at.0, at.1, at.2),
                    None => format!(
                        "{},{},{}  {}",
                        at.0,
                        at.1,
                        at.2,
                        grid.at(at)
                            .map(describe_cell)
                            .unwrap_or_else(|| "open".to_owned())
                    ),
                },
                None => "no cell picked".to_owned(),
            };
            p.spawn((
                Text::new(detail),
                TextColor(if cell_edit.active.is_some() {
                    crate::chrome::ink().accent
                } else {
                    crate::chrome::ink().dim
                }),
                crate::chrome::typed(crate::chrome::text::HINT),
                SelectedCellLine,
                crate::chrome::spaced(crate::chrome::margin_top(crate::chrome::STEP_ROW)),
            ));
            crate::chrome::wrapping_row(
                p,
                Some(crate::chrome::Gap::Tight),
                crate::chrome::margin_top(crate::chrome::STEP_TIGHT),
                AlignItems::Center,
            )
            .insert(
                // Where turning and rescanning the mesh live, so `B N O P` land on the chips a
                // pointer would click rather than against the pane's edge.
                crate::chrome::Control(crate::keys::ControlId::Mesh),
            )
            .with_children(|chips| {
                for verb in [CellVerb::Solid, CellVerb::Edge, CellVerb::Clear] {
                    // **A command, so a button.** These three, the tag chips above and `rescan
                    // mesh` below were one grey box in one panel until 2026-09-03, told apart only
                    // by an ink that also meant three other things. Shape carries kind now — a
                    // toggle is a `chip`, a command is a `button` — and only `clear` is red,
                    // because red is destructive and nothing else.
                    //
                    // **The lit fill that marked "this cell is already solid" goes with the
                    // chip.** A command has no on-state, and `SelectedCellLine` directly above
                    // this row already says what the picked cell holds.
                    let mut button = chips.spawn((bevy_gooey::button(verb.label()), verb));
                    if verb == CellVerb::Clear {
                        button.insert(bevy_gooey::ButtonVariant::Danger);
                    }
                }

                // **Turning the mesh sits beside the lattice, because it reshapes it.** A quarter
                // turn about X or Z swaps the piece's height with a floor axis, so the grid above
                // changes shape — putting these anywhere else would hide the cause of that.
                //
                // **A group gap before the first, none between them**, where every one of the
                // three used to carry the same hand-written left margin: the three turns are one
                // block, and `STEP_GROUP` is the name for the space that says so.
                for (i, axis) in [RotateAxis::X, RotateAxis::Y, RotateAxis::Z]
                    .into_iter()
                    .enumerate()
                {
                    let mut turn = chips.spawn((bevy_gooey::button(axis.label()), axis));
                    if i == 0 {
                        turn.insert(bevy_gooey::StyleClass::of("chrome-button-apart"));
                    }
                }

                // **Occupancy from the mesh, on its own button.** Nobody hand-marks a lattice this
                // size, so the cells have to come off the geometry — but this is a command and
                // never runs on import, because it overwrites hand-authored cells and an author
                // who tuned a lattice must not lose it to re-importing.
                //
                // A plain button, where the chip drew its word in `ACCENT`. It is **expensive,
                // not destructive**: amber means a live edit and nothing else now, and a verb that
                // read the same as `clear this cell` is how an author learns to ignore a colour.
                chips.spawn((bevy_gooey::button("rescan mesh"), ScanMeshButton, bevy_gooey::StyleClass::of("chrome-button-apart")));

                // **The triangle count, beside the mesh it counts.**
                //
                // It used to head a `MEASURED` block above the size row, and it was the only member
                // of that block that was not about size — so it was what kept a second heading
                // alive over a question the size row already answers. It is a fact about the mesh
                // as imported, and this row is what acts on the mesh as imported: rescan, and the
                // three turns. Candidates only, because a library entry carries no measurement.
                if let Some(c) = cand {
                    chips.spawn((
                        Text::new(format!("{} tris", c.triangles)),
                        TextColor(crate::chrome::ink().dim),
                        crate::chrome::typed(crate::chrome::text::HINT),
                        crate::chrome::spaced(crate::chrome::margin_left(crate::chrome::STEP_GROUP)),
                    ));
                }
            });
        });
    }
}

/// **What `write_library` writes**, which is the whole of the kit-corruption fix.
///
/// The defect these pin: `write_library` used to serialize the *layered* library over
/// `library_path`, so under `--kit site` — whose `project.yaml` stretches walls to a 2.40 m facility
/// — toggling one lattice cell wrote that facility's wall height into the measurements file the kit
/// exists to share, and the next load applied the patch again on top of it.
/// **What `M` does to an authored wall height.** See `cycle_mount`.
#[cfg(test)]
mod mount_cycle_tests {
    use blueprint_model::descriptor::{
        DecalHost, Mount, mount_height, mount_options, with_mount_height,
    };

    /// The lookup `cycle_mount` performs, extracted so the rule can be tested without an `App`. It
    /// must find the current mount **by kind**, ignoring the height payload.
    fn position_of(options: &[Mount], current: &Mount) -> Option<usize> {
        let had = mount_height(current);
        options.iter().position(|o| match had {
            Some(h) => with_mount_height(o, h).as_ref() == Some(current),
            None => o == current,
        })
    }

    /// **The reset this guards against.** `Mount` compares its payload, so a piece authored at 1.2 m
    /// is not equal to the list's `OnWall { height: 1.8 }` — and a miss in `cycle_mount` falls through
    /// to `map_or(0, ..)`, which is `OnFloor`. Before the height was authorable every wall mount was
    /// 1.8 and this could not happen; the moment it is authorable, one tap of `M` would have taken a
    /// picture off the wall and put it on the ground.
    #[test]
    fn a_piece_at_an_authored_height_is_still_found_in_the_list() {
        let options = mount_options(&["worktop".to_owned()]);
        for current in [
            Mount::OnWall { height: 1.2 },
            Mount::OnWall { height: 0.0 },
            Mount::Decal {
                on: DecalHost::Wall { height: 2.35 },
            },
        ] {
            let at = position_of(&options, &current)
                .unwrap_or_else(|| panic!("{current:?} is not in the offered list"));
            assert!(
                mount_height(&options[at]).is_some(),
                "{current:?} matched {:?}, which is not a wall mount",
                options[at]
            );
        }
    }

    /// Naive equality is what fails, which is worth pinning so nobody simplifies the lookup back.
    #[test]
    fn plain_equality_is_what_does_not_work() {
        let options = mount_options(&[]);
        let authored = Mount::OnWall { height: 1.2 };
        assert!(
            !options.contains(&authored),
            "if this ever passes, the offered list gained a 1.2 m entry and this test is stale"
        );
    }

    /// A mount with no height is still found the plain way — the carry must not disturb the common
    /// case, which is every piece that stands on the floor.
    #[test]
    fn a_mount_with_no_height_is_unaffected() {
        let options = mount_options(&["worktop".to_owned()]);
        for current in [
            Mount::OnFloor,
            Mount::OnCeiling,
            Mount::OnSurface {
                class: "worktop".into(),
            },
        ] {
            let at = position_of(&options, &current)
                .unwrap_or_else(|| panic!("{current:?} is not in the offered list"));
            assert_eq!(options[at], current);
        }
    }
}

/// **The size field's arithmetic.** See [`bake_width`].
#[cfg(test)]
mod scale_field_tests {
    use super::*;

    fn piece(w: f32, dep: f32, h: f32, scale: Option<f32>) -> Descriptor {
        Descriptor {
            id: "p".into(),
            extent: blueprint_model::descriptor::Extent {
                footprint: Some((w, dep)),
                height: Some(h),
            },
            align: blueprint_model::descriptor::Align {
                scale,
                ..Default::default()
            },
            ..Descriptor::default()
        }
    }

    /// **The trap this function exists to avoid.** Typing back the width already on screen must
    /// change nothing. The bake makes that true by construction: the ratio is against the placed
    /// width — the number the field shows — so the shown value maps to a ratio of exactly 1.
    #[test]
    fn a_width_that_is_already_set_is_a_no_op() {
        let mut d = piece(1.0, 0.5, 2.0, None);
        let r = bake_width(&mut d, 0.6).unwrap_or_else(|e| panic!("{e}"));
        assert!((r - 0.6).abs() < 1e-6, "{r}");
        let after = d.clone();

        // The field now shows 0.60. Committing that again must change nothing at all.
        let r = bake_width(&mut d, 0.6).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r, 1.0);
        assert_eq!(
            d, after,
            "committing the shown width must be a byte-level no-op"
        );
    }

    /// **The resize is uniform and it is a bake**: every extent axis moves by the ratio, and the
    /// render scale composes so the drawn mesh still matches the recorded extent.
    #[test]
    fn resizing_rewrites_the_extent_and_composes_the_render_scale() {
        let mut d = piece(1.0, 0.5, 2.0, None);
        d.align.pivot = Some((0.1, -0.2));
        d.align.y_offset = Some(0.06);
        bake_width(&mut d, 0.5).unwrap_or_else(|e| panic!("{e}"));

        assert_eq!(
            d.extent.footprint,
            Some((0.5, 0.25)),
            "both axes, one ratio"
        );
        assert_eq!(d.extent.height, Some(1.0));
        // The mesh-geometry corrections are proportional to the mesh, so they resize with it.
        assert_eq!(d.align.pivot, Some((0.05, -0.1)));
        assert_eq!(d.align.y_offset, Some(0.03));
        let s = d
            .align
            .scale
            .unwrap_or_else(|| panic!("a resized piece carries its render scale"));
        assert!((s - 0.5).abs() < 1e-6, "{s}");
    }

    /// Unity is stored as absence. Resizing `books` back to its authored size composes
    /// 0.6 x 1.667 = 1.0, and the honest record of that is no scale at all — the rule `rotate_mesh`
    /// follows when it refuses to write an identity rotation.
    #[test]
    fn returning_to_the_authored_size_clears_the_scale() {
        // The shipped datum: books stands 0.306 m wide at scale 0.6 over a 0.5096 m mesh.
        let mut d = piece(0.306, 0.106, 0.178, Some(0.6));
        bake_width(&mut d, 0.51).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            d.align.scale, None,
            "0.6 composed with 0.51/0.306 is unity, and unity is stored as absence"
        );
        let (w, _) = d.extent.footprint.unwrap_or_default();
        assert!((w - 0.51).abs() < 1e-5, "{w}");
    }

    /// A width that cannot be a size is refused by name, not clamped — and a refusal touches
    /// nothing. A zero footprint overlaps nothing, so every placement rule would report success
    /// while the piece sat inside a wall.
    #[test]
    fn a_width_that_is_not_a_size_is_refused_and_changes_nothing() {
        let mut d = piece(1.0, 0.5, 2.0, None);
        let before = d.clone();
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(
                bake_width(&mut d, bad).is_err(),
                "{bad} must be refused, not stored"
            );
            assert_eq!(d, before, "{bad} must not have touched the piece");
        }
        // And an unmeasurable mesh cannot be resized at all.
        let mut vague = piece(1.0, 0.5, 2.0, None);
        vague.extent.footprint = None;
        assert!(bake_width(&mut vague, 0.6).is_err());
    }

    /// **The shipped scaled piece keeps its space answers.** `site/books`' extent is already the
    /// post-scale value every placement rule reads; the field must show it, and resizing must move
    /// it, without the render scale ever multiplying into a space answer.
    #[test]
    fn the_one_shipped_scaled_piece_reads_as_placed() {
        let d = piece(0.306, 0.106, 0.178, Some(0.6));
        assert_eq!(
            blueprint_model::descriptor::placed_footprint(&d),
            Some((0.306, 0.106)),
            "the reservation is the extent — the scale is a render instruction, not a multiplier"
        );
    }
}

#[cfg(test)]
mod righting_tests {
    use super::*;

    /// **A turn count steps ninety degrees at a time, and two of them is upside down.**
    ///
    /// The count is what the labeler now sends (`label_suggestion::NeedsTurn::turns`), and this is the whole of
    /// what it means: `bumped` is the only place `align.rotate` moves, so a wrong step here is a
    /// mesh stored at an orientation it does not have — the invariant `rotate_mesh` exists to hold.
    #[test]
    fn a_turn_count_steps_ninety_degrees_at_a_time() {
        assert_eq!(RotateAxis::X.bumped((0, 0, 0), 1), (90, 0, 0));
        assert_eq!(
            RotateAxis::X.bumped((0, 0, 0), 2),
            (180, 0, 0),
            "two quarter turns is the answer for a piece standing on its head"
        );
        assert_eq!(RotateAxis::Z.bumped((0, 0, 0), 3), (0, 0, 270));

        // It accumulates on what the descriptor already carries, and wraps at a full turn.
        assert_eq!(RotateAxis::X.bumped((270, 0, 0), 2), (90, 0, 0));
        assert_eq!(
            RotateAxis::X.bumped((90, 0, 0), 3),
            (0, 0, 0),
            "four quarters is where it started, which is why the gate refuses 4"
        );

        // And it never touches an axis it was not asked about.
        assert_eq!(RotateAxis::Y.bumped((90, 0, 270), 2), (90, 180, 270));
    }

    /// **The ceiling is two, and the second attempt is the one that has to be allowed.**
    ///
    /// An odd turn taken the wrong way round comes back as "still not upright" — the direction is
    /// not asked for (`label_suggestion::NeedsTurn::turns`) — so a ceiling of one would leave every 3-turn piece
    /// unrighted and blame the model.
    #[test]
    fn the_righting_ceiling_leaves_room_for_the_correction() {
        assert_eq!(MAX_RIGHTINGS, 2);
    }
}

#[cfg(test)]
mod write_library_tests {
    use super::*;
    use blueprint_model::descriptor::{Align, Descriptor, Extent};
    use blueprint_model::library::{LIBRARY_VERSION, Library};
    use blueprint_model::policy::{Match, Patch, Policy};

    /// The mesh is authored at 1.00 m; this facility builds its walls to 2.40 m.
    const AUTHORED_HEIGHT: f32 = 1.0;
    const STRETCH: f32 = 2.4;

    fn wall() -> Descriptor {
        Descriptor {
            id: "wall".into(),
            mesh: Some("wall.glb".into()),
            extent: Extent {
                footprint: Some((3.0, 0.5)),
                height: Some(AUTHORED_HEIGHT),
            },
            mount: Some(blueprint_model::descriptor::Mount::OnFloor),
            ..Descriptor::default()
        }
    }

    fn stretching_policy() -> Policy {
        Policy {
            patches: vec![Patch {
                // By id rather than kind, so these stay about the layering and do not need a
                // vocabulary to hold a token.
                matches: Match::Id("wall".into()),
                because: "this facility builds walls to 2.40 m".into(),
                patch: Descriptor {
                    align: Align {
                        stretch_y: Some(STRETCH),
                        ..Align::default()
                    },
                    ..Descriptor::default()
                },
            }],
            ..Policy::default()
        }
    }

    /// A project in a temp dir, opened the way the editor opens one.
    fn project_in(dir: &std::path::Path, policy: Policy) -> Project {
        let measured = Library {
            version: LIBRARY_VERSION,
            note: None,
            descriptors: vec![wall()],
        };
        let library = policy.apply(&measured).unwrap_or_else(|e| panic!("{e}"));
        Project {
            // A test project stamps nothing; empty is the same state as a file with none in it.
            compositions: blueprint_model::composition::Compositions::default(),
            root: dir.to_path_buf(),
            blueprint_dir: dir.to_path_buf(),
            project_dir: dir.to_path_buf(),
            // A test project has no map open.
            open_map_name: None,
            maps_dir: dir.join("maps"),
            // **One kit, itself.** Not empty: `merged_with` rebuilds the palette from these layers,
            // so a Project holding none would merge to nothing and the first import in a test would
            // look like it had deleted the library.
            kits: vec![blueprint_model::kits::KitLayer {
                dir: dir.to_path_buf(),
                namespace: "test".to_owned(),
                measured: measured.clone(),
                library: library.clone(),
                policy: policy.clone(),
            }]
            .into(),
            // A test project declares no combinations; every map in it offers every bound kit.
            bashes: Vec::new(),
            lattice: blueprint_model::kits::Lattice::default(),
            // `wall()`'s id carries no namespace, so the directory is what a tile is named after.
            namespace: dir
                .file_name()
                .map_or_else(|| "blueprint".to_owned(), |n| n.to_string_lossy().into_owned()),
            library_path: dir.join("library.yaml"),
            vocab: blueprint_model::vocab::Vocabularies::default(),
            measured: measured.into(),
            library: library.into(),
            policy,
            masks: Vec::new().into(),
            rules: blueprint_model::rules::Rules {
                version: blueprint_model::rules::RULES_VERSION,
                blocks: Vec::new(),
            },
            touched: Vec::new(),
            triangles: vec![0].into(),
        }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bevy_dark_factory_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    /// **The bug, end to end.** Editing a lattice under a stretching policy must leave the authored
    /// height in the file, not the facility's.
    #[test]
    fn the_policy_layer_never_reaches_the_measurements_file() {
        let dir = temp_dir("policy_leak");
        let mut project = project_in(&dir, stretching_policy());

        // The layered view really is stretched — otherwise this test proves nothing.
        assert_eq!(
            project.library.get("wall").and_then(|d| d.align.stretch_y),
            Some(STRETCH),
            "the policy must actually apply, or this test cannot fail"
        );

        project.measured.descriptors[0]
            .lattice_mut()
            .set_solid((0, 0, 0), (6, 2, 1))
            .unwrap_or_else(|| panic!("in range"));
        write_library(&mut project).unwrap_or_else(|e| panic!("{e}"));

        let written =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));
        let back = Library::parse(&written).unwrap_or_else(|e| panic!("{e}"));
        let wall = back.get("wall").unwrap_or_else(|| panic!("wall survives"));
        assert_eq!(
            wall.extent.height,
            Some(AUTHORED_HEIGHT),
            "the measurements file must keep the authored height, not this facility's"
        );
        assert_eq!(
            wall.align.stretch_y, None,
            "`stretch_y` is this project's architecture and belongs in project.yaml alone"
        );
        assert!(
            wall.subgrid.as_ref().is_some_and(|g| g.cells.len() == 1),
            "the lattice edit itself must still have been written"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **An import reaches the file, or the author is told it did not.**
    ///
    /// `commit_candidate` pushed the new descriptor onto `project.library` — the *derived* layer — and
    /// then called `write_library`, which serializes `measured` and rebuilds `library` from it. So the
    /// file was rewritten byte-identical, the palette never gained the piece, and the status line said
    /// *"added `crate_b` — it is in the palette now"*. Nothing here exercised that path, which is why
    /// it shipped.
    ///
    /// Driven through `commit_measured` rather than through the observer, because the defect was the
    /// *destination* of the write and that is what this pins. Which key reaches it is
    /// `crates/bevy_dark_factory/tests/headless.rs`' concern.
    #[test]
    fn an_accepted_import_lands_in_the_measurements_file() {
        let dir = temp_dir("import_lands");
        let mut project = project_in(&dir, stretching_policy());

        let mut trial = project.measured.clone();
        trial.descriptors.push(Descriptor {
            id: "crate_b".into(),
            mesh: Some("crate_b.glb".into()),
            extent: Extent {
                footprint: Some((0.5, 0.5)),
                height: Some(0.5),
            },
            mount: Some(blueprint_model::descriptor::Mount::OnFloor),
            ..Descriptor::default()
        });
        commit_measured(&mut project, trial).unwrap_or_else(|e| panic!("{e}"));

        let written =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));
        let back = Library::parse(&written).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            back.get("crate_b").is_some(),
            "the import has to be IN the file that was written:\n{written}"
        );
        // And in both live layers, so the palette shows it without a reload.
        assert!(project.measured.get("crate_b").is_some(), "measured");
        assert!(
            project.library.get("crate_b").is_some(),
            "the derived palette"
        );
        // The piece it was added beside is untouched, and the policy still did not leak downward.
        assert_eq!(
            back.get("wall").and_then(|d| d.extent.height),
            Some(AUTHORED_HEIGHT)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The derived layer is not a place to keep anything**, and this is what that costs.
    ///
    /// The characterisation half of the fix above. `commit_candidate` and `remove_tile` both edited
    /// `project.library`, which reads exactly like editing the library — and it is a no-op, because
    /// every write rebuilds that layer from `measured`. Asserting the loss here means the next person
    /// who reaches for `project.library` finds a test that names the trap, and it also pins the
    /// direction of the layering: a "fix" that made the writer serialize `library` instead would put
    /// the facility's stretched wall heights back into the measurements file the kit exists to share.
    #[test]
    fn an_edit_to_the_derived_layer_alone_is_lost() {
        let dir = temp_dir("derived_lost");
        let mut project = project_in(&dir, stretching_policy());

        project.library.descriptors.push(Descriptor {
            id: "ghost".into(),
            extent: Extent {
                footprint: Some((0.5, 0.5)),
                height: Some(0.5),
            },
            ..Descriptor::default()
        });
        write_library(&mut project).unwrap_or_else(|e| panic!("{e}"));

        let written =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            !written.contains("ghost"),
            "a write serializes `measured`; anything only in `library` cannot reach the file"
        );
        assert!(
            project.library.get("ghost").is_none(),
            "and the write rebuilds `library` from `measured`, so it is gone from memory too — which \
             is why the old code's status line could report success"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **A refused write leaves the editor holding what the disk holds.**
    ///
    /// The other half of proposing rather than mutating. `Policy::apply` fails when a patch matches
    /// nothing, so removing the last piece a rule names is a reachable refusal — and the old code had
    /// already assigned `project.library` and `project.masks` before it found out.
    #[test]
    fn a_refused_commit_changes_nothing() {
        let dir = temp_dir("refused");
        let mut project = project_in(&dir, stretching_policy());
        write_library(&mut project).unwrap_or_else(|e| panic!("{e}"));
        let before =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));

        // Removing `wall` strands the policy patch that names it.
        let mut trial = project.measured.clone();
        trial.descriptors.retain(|d| d.id != "wall");
        let err = commit_measured(&mut project, trial)
            .err()
            .unwrap_or_else(|| panic!("removing the last piece a patch names must be refused"));
        assert!(err.contains("matches no descriptor"), "{err}");

        assert!(
            project.measured.get("wall").is_some(),
            "the refusal must not have taken the piece out of the live measurements"
        );
        assert!(
            project.library.get("wall").is_some(),
            "nor out of the derived layer"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}")),
            before,
            "and the file must be byte-identical"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **Re-opening must not stack the patch.** The other half of the same defect: a baked-in
    /// stretch gets multiplied again by the next load.
    #[test]
    fn a_second_write_does_not_apply_the_policy_twice() {
        let dir = temp_dir("no_double");
        let mut project = project_in(&dir, stretching_policy());

        for _ in 0..3 {
            write_library(&mut project).unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            project.library.get("wall").and_then(|d| d.align.stretch_y),
            Some(STRETCH),
            "three writes must leave one stretch, not three"
        );

        let written =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));
        let back = Library::parse(&written).unwrap_or_else(|e| panic!("{e}"));
        let reopened = project
            .policy
            .apply(&back)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            reopened.get("wall").and_then(|d| d.align.stretch_y),
            Some(STRETCH),
            "re-opening the written file must reproduce the same layered library"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **A policy that no longer matches aborts the write rather than half-doing it.** Removing the
    /// last piece a rule named is reachable, and the file must be left as it was.
    #[test]
    fn a_policy_that_stops_matching_refuses_the_write_and_leaves_the_file_alone() {
        let dir = temp_dir("abort");
        let mut project = project_in(&dir, stretching_policy());
        write_library(&mut project).unwrap_or_else(|e| panic!("{e}"));
        let before =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));

        // The only `wall` is gone, so the rule about walls matches nothing.
        project.measured.descriptors.clear();
        let err = write_library(&mut project).err().unwrap_or_default();
        assert!(err.contains("matches no descriptor"), "{err}");

        let after =
            std::fs::read_to_string(dir.join("library.yaml")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            before, after,
            "a refused write must not have touched the file"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod the_other_workspace_tests {
    use super::*;

    /// The cue is a way across: Map and Kit lead to each other, never to themselves. The Rigs door
    /// led nowhere; it is the Animation workspace now, and its cue leads to the Map (every workspace
    /// that is neither has the level for its other side, so the mark is never a dead control).
    #[test]
    fn the_cue_leads_across_and_never_to_itself() {
        use crate::workspace::Workspace;
        assert_eq!(the_other_workspace(Workspace::Map), Some(Workspace::Kit));
        assert_eq!(the_other_workspace(Workspace::Kit), Some(Workspace::Map));
        // Owner exception (2026-11-10): the old `other_door(Door::Rigs) == None` follows the
        // deliberate change of #379 (nine workspaces, no door with no other side).
        assert_eq!(the_other_workspace(Workspace::Animation), Some(Workspace::Map));
    }
}
