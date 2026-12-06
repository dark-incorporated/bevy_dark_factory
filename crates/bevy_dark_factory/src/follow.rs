//! **The editor follows the Night Shift** (AF-02, #358; series agent follow, #356).
//!
//! An agent works at a speed no person can watch: it places three pieces while they are reading a
//! panel, and by the time they look up the view is somewhere else entirely. So after every change an
//! agent makes **on the map**, the view goes to it — and a person's own key never moves the camera,
//! because their eyes are already where they are working.
//!
//! # Raised where the agent comes in, never inside `dispatch`
//!
//! [`crate::ops::dispatch`] is the one function both front ends call, so a follow raised there would
//! move the camera for every key press and every palette click. The request is raised in the two BRP
//! handlers an agent comes through ([`crate::ops_brp`]'s `operation_apply` and `operation_undo`), and
//! nowhere else. A command an agent runs with `blueprint_run_command` counts as a key press and moves
//! the camera only as that key would, which is the same rule.
//!
//! # One framing computation
//!
//! A request goes through [`crate::editor::resolve_frame`] and [`crate::editor::apply_frame`], exactly
//! as `blueprint_frame_view` does, with [`FOLLOW_MARGIN_FRAC`] as the margin so the change arrives with
//! some of its surroundings in view. There is no second framer: a second one would disagree with the
//! first about what a rectangle means, and the disagreement would be a camera landing somewhere the
//! answer did not name.
//!
//! # The ease, and reduced motion
//!
//! The ease is [`FOLLOW_EASE_S`]. A camera that jumps across a map reads as a glitch; one that eases
//! reads as a hand moving the view. **With reduced motion on it jumps**, because a person who asked
//! for no travel asked for exactly this — and `bevy_gooey::MotionSettings::lands_travel` is the one
//! answer to "does anything travel", so this module asks it rather than keeping a flag of its own.
//!
//! # Requests are a plain FIFO, one per frame
//!
//! An agent applies three operations faster than three frames go by. The queue holds them and the
//! camera takes one a frame, so each change is seen instead of the last one winning. AF-04 (#359)
//! adds the idle wait and the pacing; this slice is deliberately the queue alone.

use std::collections::VecDeque;

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;

use crate::editor::{FrameTarget, MapFraming, apply_frame, resolve_frame};
use crate::project::{OpenMap, Project};
use crate::view::{MainCamera, Rig};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::workspace::Workspace;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};

/// **How long the camera takes to reach a change**, seconds. Long enough to read as one movement,
/// short enough that a person does not wait for it.
pub const FOLLOW_EASE_S: f32 = 0.35;

/// **How much of the surroundings a follow keeps in view**, as a multiplier on the change's own box:
/// `1.25` leaves an eighth of the box each side. The change lands centred with its edges away from
/// the viewport's border, which is what tells a person *where* it is as well as *what* it is — a
/// piece framed edge to edge says nothing about the room it went into.
pub const FOLLOW_MARGIN_FRAC: f32 = 1.25;

/// **How long a person's own use of the view holds the follow back**, seconds (AF-04, #360).
///
/// A person who orbited, panned, dragged, clicked in the viewport or typed is *reading the view*, and
/// moving the camera under them is the yank the whole series exists to prevent. Two seconds is long
/// enough to cover a gesture and the look that follows it, and short enough that a person who stopped
/// is not left wondering why nothing happened.
///
/// **And it is the wait an agent's own frame keeps** (UX-30, #751): the same two seconds, because it is
/// the same fact — the editor already has one answer to *"is the person using the view"*, and a second
/// clock for the camera verb would let the two disagree about it.
pub const FOLLOW_IDLE_S: f32 = 2.0;

/// **How long one change is shown before the next**, seconds (AF-04, #360).
///
/// Twenty changes in one second are twenty views rather than a blur: the queue is what makes them
/// separate arrivals, and this is what makes each one readable. It is the *floor*, so a longer ease
/// (a change far across the map) is never cut short.
pub const FOLLOW_DWELL_S: f32 = 0.6;

/// **How many frames the follow waits for the Map camera's viewport** before it drops the requests it holds and says so (#439): ten seconds at 60 frames a
/// second. A viewport appears in a frame or two after the Map is shown, so this is far past any switch, and it cannot starve the follow for ever.
pub const DEFERRED_FRAMES_MAX: u32 = 600;

/// **How long the changed pieces stay ringed**, seconds. Long enough to catch the eye once the camera
/// has arrived, short enough not to become decoration.
pub const FOLLOW_OUTLINE_S: f32 = 1.5;

/// The in-editor agent's name, spelled once: the Agent panel's title and every history and receipt
/// sentence ("the Night Shift placed bed@1") are built from it, so they cannot name the actor two ways.
/// Two words, as Dark Inc. and the README spell it (owner, 2026-11-27): the panel title `NIGHT SHIFT`
/// wraps between its words. A `&'static str` that names the agent is `concat!` of this macro.
macro_rules! agent_name {
    () => {
        "Night Shift"
    };
}
pub(crate) use agent_name;

pub const AGENT_NAME: &str = agent_name!();

/// [`AGENT_NAME`] as a sentence's subject.
pub const THE_AGENT: &str = concat!("the ", agent_name!());

/// **A change in the history's words**: `the Night Shift placed bed@1`. The receipt the person reads
/// after the camera moves is that sentence, so the row and the receipt cannot describe one change two
/// ways.
pub fn as_the_night_shift(summary: &str) -> String {
    format!("{THE_AGENT} {summary}")
}

/// **A place the camera is asked to go**, and the pieces to ring once it is there.
pub struct FollowRequest {
    /// What to frame: the change's own box, or the whole map when it is too large to frame closer.
    pub target: FrameTarget,
    /// The placements to outline, by the ids the map holds. Empty is an ordinary answer.
    pub ids: Vec<String>,
}

/// **What the follow is showing** (AF-05, #361): a change that happened, or one an agent proposes.
///
/// The only differences a person sees are the outline's colour and the receipt's words, which is the
/// point: a proposal is followed exactly as a change is, so it is not a second mechanism that could
/// disagree with the first about where a thing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Manner {
    /// A change that was applied — or an undo of one. The outline is `chrome::ink().accent`.
    #[default]
    Applied,
    /// **A proposal**, followed before anything is written (AF-05, #361). The outline is
    /// `chrome::ink().suggest`, the ink this editor already uses for what a model suggests, so the
    /// preview reads as a proposal everywhere it is drawn.
    Preview,
}

/// **The request a `Shown` makes**, or `None` when the change is not on the map.
///
/// A library piece, a composition, a rig, a note or a project file is a place on another screen, and
/// a follow is a camera: those are #359's question, not this one. `MapWhole` frames the map, which is
/// what "a change too large to frame any closer" means.
pub fn request_of(shown: &crate::ops::Shown) -> Option<FollowRequest> {
    let (target, ids) = match shown {
        crate::ops::Shown::Map { rect, placements } => {
            (FrameTarget::Rect(*rect), placements.clone())
        }
        crate::ops::Shown::MapWhole => (FrameTarget::Map, Vec::new()),
        _ => return None,
    };
    Some(FollowRequest { target, ids })
}

impl FollowRequest {
    /// **What the request is for, in words** — what the look chip says when the caller gave no
    /// sentence of its own. `a place on the map with 1 piece` reads as what a person will see, not as
    /// the name of a field.
    pub fn words(&self) -> String {
        match &self.target {
            FrameTarget::Map => "the whole map".to_owned(),
            FrameTarget::Selection => "the selected piece".to_owned(),
            FrameTarget::Placements(ids) => match ids.len() {
                1 => format!("`{}`", ids[0]),
                n => format!("{n} pieces"),
            },
            FrameTarget::Rect(_) => "a place on the map".to_owned(),
        }
    }
}

/// **Where the camera is going, and how far it has come.** Taken by the ease a frame at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ease {
    from_focus: Vec3,
    from_height: f32,
    to_focus: Vec3,
    to_height: f32,
    /// Seconds spent so far, against [`FOLLOW_EASE_S`].
    elapsed: f32,
}

/// **The follows waiting, the one being eased, and the pieces still ringed.**
///
/// **A `Session` resource** (`screen::OWNERSHIP`): a follow raised on another door opens the Map and
/// is carried out there, and a door change resets the door's own state — a request kept there would
/// be erased by the very switching it asked for.
#[derive(Resource, Default)]
pub struct Following {
    /// Each request with the words the chip says it in (`None` for one raised without a sentence) and
    /// how it is drawn — a **preview** is followed exactly as a change is, in a colour that says it is
    /// not one yet (AF-05, #361).
    queue: VecDeque<(FollowRequest, Option<String>, Manner, Option<u64>)>,
    /// **The requests that were due while the Map camera had no viewport** (#439), in the order they were due: held here, off the queue, and put back at its
    /// head the frame a viewport exists, or dropped with the one sentence after [`DEFERRED_FRAMES_MAX`] frames. Dropped with the queue by every rule that drops it.
    deferred: VecDeque<(FollowRequest, Option<String>, Manner, Option<u64>)>,
    /// How many frames in a row the deferred requests have waited for a viewport.
    deferred_for: u32,
    ease: Option<Ease>,
    /// **Whether the person is using the view** (AF-04, #360): input within [`FOLLOW_IDLE_S`].
    ///
    /// **Input, not motion.** The ease writes `Rig` itself, so "did the camera move" would see the
    /// follow's own travel and hold it back for ever; this is set by the two buttons the person
    /// presses and by nothing else.
    busy: bool,
    /// **The `Time<Real>` second the person last touched the view**, for [`FOLLOW_IDLE_S`].
    busy_until: f64,
    /// **The `Time<Real>` second the dwell began** — the frame the change on screen was framed — or
    /// `None` when the pace is not running.
    ///
    /// **The dwell paces a burst**: twenty changes in one second are twenty views rather than a blur.
    /// **A change at the place already shown, with nothing between, is not a second view** and is
    /// exempted above the dwell, which is what keeps an ordinary sequence — one change, then another
    /// later — at the ease's own speed.
    dwell_from: Option<f64>,
    /// **The `Time<Real>` second the change on screen was framed**, or `None` before the first —
    /// an `Option` rather than a sentinel, because `0.0` is a real second on this clock (a `Time<Real>`
    /// starts near zero) and the dwell would then have waited for the first change as well.
    shown_at: Option<f64>,
    /// **The change being waited on**, as the look chip says it: the one in flight, else the oldest
    /// queued. `None` when there is nothing to show.
    waiting: Option<String>,
    /// **How the thing on screen was drawn** — a change, or a proposal (AF-05, #361).
    ///
    /// Kept after the frame it was taken on: the outline is drawn from it, and the preview-then-apply
    /// rule asks it whether the place now being framed is one the person has already been shown.
    shown: Manner,
    /// **The box the last follow framed**, in map metres, and when. A preview followed by its apply
    /// names the same box, and inside [`FOLLOW_DWELL_S`] the camera does not move again — only the
    /// outline turns from the preview colour to the applied one.
    shown_rect: Option<([f32; 4], f64)>,
    /// **A Look has been asked for and not yet carried out** (round 2 of the review).
    ///
    /// The flag exists because a Look must skip **three** gates rather than one: View ▸ Follow the
    /// agent, the person's own gesture, and the dwell. Resetting the clocks (`busy`, `shown_at`)
    /// cleared two of them and could not touch the first — measured: with the toggle off, `Look`
    /// never framed anything, because `take_the_follow_request` returns at the toggle before it reads
    /// any clock at all. One flag, read at that gate, is the answer that cannot miss a fourth.
    look_now: bool,
    /// **Whether the person was working last frame**, so a gesture's *start* is told from a held
    /// button. See `a_persons_input_takes_the_camera_back`: a new gesture drops what was queued, and
    /// a held one only keeps the follow waiting (AF-04, #360).
    working: bool,
    /// The pieces to ring while [`Self::outline_until`] has not passed.
    outline: Vec<String>,
    /// **The box to ring instead of placements** (AF-05, #361): a preview names a footprint and no id,
    /// because a placement's id is minted at commit. Ringing whatever happens to stand inside that box
    /// would attribute the proposal to a piece it is not about.
    outline_box: Option<[f32; 4]>,
    /// The `Time<Real>` second the ring comes down at.
    outline_until: f64,
    /// **Whether the Map has been asked for on this request's behalf.** A `Workspace::Map` that does not
    /// follow drops the request instead of asking again every frame.
    asked_for_the_map: bool,
    /// **The places a follow has moved the camera away from and `nav` has not yet pushed** (NV-06,
    /// #383). Recorded here because this is the system that writes the camera; drained by `nav`
    /// because this system is at Bevy's parameter cap.
    leaving: Vec<crate::nav::Place>,
    /// **A frame an agent asked for while the person was working the view** (UX-30, #751).
    ///
    /// Held here rather than applied on the answering call, and carried by the same system that
    /// carries a follow, because it is the same question: *may the camera move for an agent now?* One
    /// clock answers both, so an agent's frame and a follow cannot disagree about whether the person
    /// is still working. Cleared with the ease and the ring when the map or the project changes — a
    /// box in map metres means nothing on the next map.
    pending_frame: Option<PendingFrame>,
}

/// **A frame an agent asked for, waiting for the person's hands to leave the view** (UX-30, #751).
///
/// Lehmann et al. 2026 (10.1145/3772318.3790648) measured agent-initiated work as accepted far less
/// often than the person's own and reported as overwhelming, and name a presence indicator as their
/// next step; Fairy Cursor's participants asked for the closest published form of the wait — an agent
/// that *"only follows when the primary cursor pauses"*.
pub struct PendingFrame {
    /// The box, resolved and validated by the answering call, so a name is judged once and the box
    /// cannot drift between the answer and the frame.
    pub framing: crate::editor::Framing,
    /// The `Time<Real>` second the call asked, for the wait the answer reports.
    pub asked_at: f64,
}

/// **What the person's hands are doing**, as `blueprint_state.attention.hands` publishes it (UX-30,
/// #751).
///
/// **The one answer an agent needs to decide whether to move the camera.** Read from the same clock
/// the follow waits on (`Following::hands`), so the published value and the wait cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hands {
    /// Nothing is on the view: a frame asked for now lands in the answering call.
    Still,
    /// The person is using the view — a key, a button, the wheel — and a frame waits
    /// [`FOLLOW_IDLE_S`] after they stop.
    OnTheView,
    /// A text field, a filter, the journal or a terminal holds the keyboard, so no gesture is on the
    /// art and the wait's question does not arise.
    InAField,
}

impl Hands {
    /// **The word the state publishes**, so one spelling reaches every agent.
    pub fn as_str(self) -> &'static str {
        match self {
            Hands::Still => "still",
            Hands::OnTheView => "on_the_view",
            Hands::InAField => "in_a_field",
        }
    }
}

impl Following {
    /// **Ask the camera to go somewhere.** Queued, so three changes in one frame are three follows.
    ///
    /// A request with no sentence is still a request: the chip says what it can, that the Night Shift
    /// changed something. [`Self::request_named`] is the form an operation's own receipt fills in.
    pub fn request(&mut self, request: FollowRequest) {
        self.queue.push_back((request, None, Manner::Applied, None));
        self.note_what_waits();
    }

    /// **Ask the camera to go somewhere now, ahead of the follows already waiting** (UX-39, #760).
    ///
    /// For a person's own press — a refusal's Show, a Look on an answered turn — which asks to see one piece **now**, not after the agent's earlier changes have each had their
    /// ease and dwell. The waiting follows stay queued behind it and still play, as [`Self::look_now`] leaves them.
    pub fn request_now(&mut self, request: FollowRequest, summary: impl Into<String>) {
        self.queue.push_front((request, Some(summary.into()), Manner::Applied, None));
        self.note_what_waits();
        self.look_now();
    }

    /// **Ask the camera to go somewhere, and say what changed** — `the Night Shift placed bed@1`, the
    /// receipt's own words (AF-04, #360).
    ///
    /// **A method rather than a field on [`FollowRequest`]**, because the field would be one a caller
    /// must fill in even when there is nothing to say, and the struct is built by a test that has no
    /// sentence to give it.
    pub fn request_named(&mut self, request: FollowRequest, summary: impl Into<String>) {
        self.queue.push_back((request, Some(summary.into()), Manner::Applied, None));
        self.note_what_waits();
    }

    /// **Ask the camera to go to a change the log holds**, carrying its `seq` (NS-16, #724).
    ///
    /// The `seq` is what lets a Look that lands say *the person has now seen up to line N*: the
    /// watermark moves when the camera arrives, not when the request is raised, because a request a
    /// gesture drops was a change the person never saw.
    pub fn request_at(&mut self, request: FollowRequest, summary: impl Into<String>, seq: u64) {
        self.queue.push_back((request, Some(summary.into()), Manner::Applied, Some(seq)));
        self.note_what_waits();
    }

    /// **Ask the camera to go to a proposal** (AF-05, #361), with the words the receipt says it in —
    /// `the Night Shift is about to place bed@02`.
    ///
    /// **The same queue, the same dwell, the same idle wait.** A preview is not a second mechanism: a
    /// person watching an agent plan sees the proposal arrive exactly as a change does, and the one
    /// difference — the outline's colour — is [`Manner`]'s whole purpose.
    pub fn request_a_preview(&mut self, request: FollowRequest, summary: impl Into<String>) {
        self.queue.push_back((request, Some(summary.into()), Manner::Preview, None));
        self.note_what_waits();
    }

    /// **What the change on screen was**: a change, or a preview of one. Read by the outline and by
    /// the preview-then-apply rule.
    pub fn shown_manner(&self) -> Manner {
        self.shown
    }

    /// **What the look chip says**, or `None` when nothing is waiting to be shown (AF-04, #360).
    ///
    /// The change in flight, else the oldest queued: a person reading a chip wants the next thing they
    /// will see, not the last. Empty until a request names a change, so a chip is never drawn for a
    /// follow with nothing to say.
    pub fn waiting(&self) -> Option<&str> {
        self.waiting.as_deref()
    }

    /// **Record that the person is using the view**, which holds every follow back for
    /// [`FOLLOW_IDLE_S`]. Called by the input system and by nothing else.
    fn note_a_person_at_work(&mut self, now: f64) {
        self.busy = true;
        self.busy_until = now + f64::from(FOLLOW_IDLE_S);
    }

    /// **Look now**: stop waiting on the person and on the dwell, so the next frame shows the oldest
    /// change waiting (AF-04, #360).
    ///
    /// **It moves the camera; it does not clear the queue.** The remaining changes are still what the
    /// person asked to see, so they follow one after another as they would have — the chip's count is
    /// the number left, not a number that a Look throws away.
    pub fn look_now(&mut self) {
        self.look_now = true;
        self.busy = false;
        self.busy_until = 0.0;
        self.shown_at = None;
        self.dwell_from = None;
    }

    /// **Carry the chip's words from whatever is next**: the change in flight, else the queue's head.
    fn note_what_waits(&mut self) {
        self.waiting = self.queue.front().map(|(request, said, ..)| {
            said.clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{THE_AGENT} changed {}", request.words()))
        });
    }

    /// **How many follows are waiting for their frame.** The ease in flight is not one of them: the
    /// camera is already moving.
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// **The pieces currently ringed**, in the order the request named them.
    pub fn outlined(&self) -> &[String] {
        &self.outline
    }

    /// **The box currently ringed**, when the change was a proposal: its footprint, in map metres.
    pub fn outlined_box(&self) -> Option<[f32; 4]> {
        self.outline_box
    }

    /// **Whether the person is using the view** (round 2 of the review, M3): input within
    /// [`FOLLOW_IDLE_S`], cleared by the same clock that set it.
    ///
    /// **One idle clock, read by both halves of the follow.** A reveal that crossed a door mid-drag
    /// was the same yank the camera's wait exists to prevent, and giving it a second clock would let
    /// the two disagree about whether the person is working.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// **What the person's hands are doing**, as `blueprint_state.attention.hands` publishes it
    /// (UX-30, #751).
    ///
    /// **Three answers, and the clock is the same one the follow waits on.** `on_the_view` is input
    /// the follow holds for — a key, a mouse button, a wheel or a trackpad turn — within
    /// [`FOLLOW_IDLE_S`]; `in_a_field` is a text field or a terminal holding the keyboard, where a
    /// gesture is not on the art at all; and `still` is neither. An agent reading `on_the_view` knows
    /// a frame it asks for now will wait, without a second call or a rule of its own.
    pub fn hands(&self, live: Option<&crate::keys::Live>) -> Hands {
        use crate::keys::{Context, Holder};
        match (self.busy, live.map(|l| (l.0, l.2))) {
            // **A field has the keys, so nothing the person presses is on the art.** The field's
            // keys are only ever the field's (`keys::Holder`'s own rule), so a drag cannot be
            // reaching the view from there.
            (_, Some((Context::Typing, _))) | (_, Some((_, Holder::Filter))) | (_, Some((_, Holder::Journal))) | (_, Some((_, Holder::Terminal))) => {
                Hands::InAField
            }
            (true, _) => Hands::OnTheView,
            (false, _) => Hands::Still,
        }
    }

    /// **A frame an agent asked for, held for the person's hands** (UX-30, #751), or `None` when the
    /// camera has nothing of an agent's waiting.
    pub fn pending_frame(&self) -> Option<&PendingFrame> {
        self.pending_frame.as_ref()
    }

    /// **Hold a frame until the person's hands leave the view.** The box is resolved and judged by the
    /// caller, so the answering call can refuse a bad name before anything is held.
    pub fn hold_the_frame(&mut self, framing: crate::editor::Framing, now: f64) {
        self.pending_frame = Some(PendingFrame { framing, asked_at: now });
    }

    /// **Take the held frame**, for the frame that lands it.
    fn take_the_frame(&mut self) -> Option<PendingFrame> {
        self.pending_frame.take()
    }

    /// **Take the places a follow is leaving**, so `nav` can push them. Empties the list.
    pub fn take_leaving(&mut self) -> Vec<crate::nav::Place> {
        std::mem::take(&mut self.leaving)
    }

    /// **Whether the camera is on its way somewhere.**
    pub fn settling(&self) -> bool {
        self.ease.is_some()
    }

    /// **Whether the camera has nothing left to do for the agent's changes** (DL-01, #460): no request waiting, none held for a viewport, no ease in
    /// flight. The turn ledger's after picture waits for this, so it is never taken mid-transition.
    pub fn at_rest(&self) -> bool {
        self.queue.is_empty() && self.deferred.is_empty() && self.ease.is_none()
    }
}

/// **Whether the person is answering hand-backs in the Agent workspace** (#458): that workspace is the door and "Answer hand-backs here" is on.
///
/// **The follow holds there and the person's presses do not drop it.** The card is answered in the AGENT block, which lives in that workspace, so an agent's change
/// that carried the person to the Map would close the block and hand its question to the modal: the setting would be unreachable exactly when the agent edits the
/// map. The request waits instead, for the person to return to the Map. One answer for the two systems that need it, so the follow and the press that would drop it
/// cannot disagree about where the person is.
pub fn answering_in_the_agent_workspace(door: Option<&Workspace>, here: Option<&crate::night_shift::HandBackHere>) -> bool {
    door.is_some_and(|door| *door == Workspace::Agent) && here.is_some_and(|here| here.0)
}

/// **A person's own input takes the camera back, and the follow yields.**
///
/// **#358's acceptance says a person is never yanked** — the follow exists so someone reading a panel
/// can see what the agent just did, and it stops being a kindness the moment they are doing something
/// themselves. So a key press or a mouse button **drops the queue, stops the ease where the camera
/// already is, and takes the ring down**, rather than moving the view out from under the gesture in
/// progress.
///
/// **Measured, not supposed.** `a_person_removes_a_piece_and_undoes_it`'s
/// `an_agents_undo_of_a_removal_waits_while_the_person_has_moved_a_piece_since` reads where a piece
/// is on screen with `Camera::world_to_viewport`, then presses `B` and clicks those pixels. With the
/// follow still queued the `B` frame also carried the camera from the whole-map frame to the
/// removal's box, so the pixels the person aimed at were a frame stale and the piece did not move.
/// A person's press is theirs; the camera is theirs from that moment.
///
/// **What this does not touch**: an agent's operation raises no input event, so an agent's change is
/// still followed, and a person who does nothing is still shown it.
#[allow(clippy::too_many_arguments)]
fn a_persons_input_takes_the_camera_back(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    // **The one press that is not a gesture**: Look asks the camera to move, so reading its own chord
    // as "the person is working the view" would have the follow drop the very change the person just
    // asked to be shown (AF-04, #360). Asked as the key edge, so holding the chord is not a second
    // gesture and a drag on the same frame still counts.
    live: Option<Res<crate::keys::Live>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    time: Res<Time<Real>>,
    // **The wheel**, read here for the reason the zoom reads it: it is the person's hand on the view.
    scroll: Option<Res<AccumulatedMouseScroll>>,
    mut following: ResMut<Following>,
    // **A reveal is the same kindness**, so it stops on the same press (review of #359, M3): a queued
    // reveal still crossed a door while the person was working, which is the yank one screen over.
    // One rule, one system, two subjects — a second input system would be a second answer to "is the
    // person working", and the two would disagree the first time one of them changed.
    mut revealing: Option<ResMut<crate::reveal::Revealing>>,
    // **A press in the Agent workspace answers the card; it is not the person working the Map's view** (#458), so what the follow holds for the Map survives it.
    door: Option<Res<Workspace>>,
    here: Option<Res<crate::night_shift::HandBackHere>>,
) {
    // **The Look chord is a request, not a gesture** (AF-04, #360): `look_on_the_key` runs first and
    // sets the follow's clocks aside, and this system would set them straight back from the same
    // press — measured on the first version, where Look framed nothing while the queue was cleared
    // under it. One reading of the key, here, because this is the system that decides what "working"
    // means for every other verb.
    // **Held, not only pressed.** The first cut skipped only the frame the chord went down on, and
    // that was wrong in the way this system punishes: frame two of the same hold fell through to
    // `working`, took the "a gesture's first frame" branch, and cleared the ease, the outline and the
    // queue — so a person leaning on Look for two frames cancelled the Look they had just asked for.
    // The release frame counts too: `just_released` is in `working` below, and letting go is not a
    // gesture either.
    if keys
        .as_deref()
        .zip(live.as_deref())
        .is_some_and(|(keys, live)| {
            crate::keys::pressed(keys, *live, crate::keys::Action::LookAtAgentChange)
                || crate::keys::just_pressed(keys, *live, crate::keys::Action::LookAtAgentChange)
                || just_released_on_the_chord(keys, *live)
        })
    {
        return;
    }
    if answering_in_the_agent_workspace(door.as_deref(), here.as_deref()) {
        following.working = false;
        return;
    }
    // **`pressed`, not `just_pressed`**: the press state is what survives the frame it was made on,
    // and a person holding a key is working just as much as one who tapped it. It is also the only
    // honest answer in a headless run — `ButtonInput`'s `just_pressed` is cleared in `PreUpdate`, so
    // a test that writes the resource before its frame would be measured a frame late.
    let working = keys.as_deref().is_some_and(|keys| {
        keys.get_pressed().next().is_some() || keys.get_just_released().next().is_some()
    });
    let clicking = mouse.as_deref().is_some_and(|mouse| {
        mouse.get_pressed().next().is_some() || mouse.get_just_released().next().is_some()
    });
    // **A wheel or trackpad turn is a person using the view too** (round 2 of the review, acceptance
    // 1). `view.rs` reads `AccumulatedMouseScroll` for the zoom, so a wheel over the map *is* the
    // person working it: a follow that moved under a zoom would land them on a map at a scale they
    // did not choose. One more reading of the same input, not a second rule — this is the system that
    // already decides what "working" means.
    //
    // **Pinch arrives as this same event** on a trackpad (winit reports it as `Pixel` deltas), so
    // there is no third source to name: `MouseScrollUnit` says which device, not which gesture.
    let turning = scroll.as_deref().is_some_and(|scroll| scroll.delta != Vec2::ZERO);
    let at_work = working || clicking || turning;
    if !at_work {
        following.working = false;
        // **The idle window outlives the gesture.** A wheel turn is one frame — the resource is reset
        // every frame — so a `busy` that only followed the event would have cleared 0.02 s after a
        // scroll and shown the change mid-gesture. `busy_until` is what the person's two seconds means,
        // and `take_the_follow_request` clears it when it passes.
        return;
    }
    // **The person is using the view** (AF-04, #360): the follow waits [`FOLLOW_IDLE_S`] after they
    // stop, so a gesture and the look that follows it are not interrupted. This is the one writer of
    // that clock — `busy` is about input, never about motion, because the ease writes `Rig` itself and
    // a "did the camera move" test would hold the follow back for ever.
    following.note_a_person_at_work(time.elapsed_secs_f64());
    // **A gesture's FIRST frame takes the camera back; the ones after it only hold the follow.**
    //
    // The distinction is what makes two rules into one. #358's rule is that a person's press is
    // theirs *from that moment*, so what was queued when they reached for the view is dropped rather
    // than moved out from under the gesture (`the_follow_never_moves_a_persons_camera` measures
    // exactly that, with `pending() == 0`). #360's rule is that a person *working* is shown what the
    // agent did once they are done, so a change that arrives mid-drag must wait rather than be thrown
    // away. Dropping on every held frame would be the first rule applied to the second case, and it
    // would make the idle wait a no-op for any gesture longer than one frame — measured: a drag held
    // across the agent's change left the queue empty and the chip silent.
    if following.working {
        return;
    }
    following.working = true;
    // **The camera stays where it is**: `rig` already holds the ease's latest step, so clearing the
    // ease leaves the view exactly where the person's eyes left it — no snap to the ease's end,
    // which would be the yank this exists to prevent.
    following.ease = None;
    following.outline.clear();
    following.queue.clear();
    following.deferred.clear();
    following.asked_for_the_map = false;
    following.waiting = None;
    if let Some(revealing) = revealing.as_mut() {
        revealing.drop_what_the_agent_queued();
    }
}

/// **Another project ends the follow of the previous one** (review round 3).
///
/// A queued request names a place in **map metres**, and a height is measured against the map it was
/// made on — so carried into another project it names a spot that project does not have, and the chip
/// would keep naming a change the person can no longer be shown. Nothing cleared either before this.
///
/// **The map is not in this test**: `clear_the_follow_when_the_map_changes` keeps the queue on purpose
/// (each request is re-resolved against whatever map is open when its turn comes), and that is a
/// different question from one the request cannot mean anything in.
fn clear_the_follow_when_the_project_changes(
    project: Option<Res<Project>>,
    mut following: ResMut<Following>,
    mut seen: Local<Option<std::path::PathBuf>>,
) {
    let root = project.as_deref().map(|p| p.root.clone());
    if *seen == root {
        return;
    }
    *seen = root;
    following.queue.clear();
    following.deferred.clear();
    following.waiting = None;

    following.ease = None;
    following.outline.clear();
    // **A frame an agent held for the person's hands is about this project's map** (UX-30, #751): a box
    // in map metres means nothing in the next project, and a held frame carried across would land on a
    // place the agent never named.
    following.pending_frame = None;
    following.look_now = false;
}

/// **A new map ends the follow of the old one.**
///
/// **The ease and the ring are about a place on one map**: a focus in map metres, heights measured
/// against its bounds, and placement ids, which are only unique on the map that minted them. Carried
/// onto another map they name a spot that means nothing, so the camera would ease to a metre figure
/// from the previous map and the ring would try to find ids that are not there. **The queue is kept**
/// — those requests are still what the person asked to see, and `take_the_follow_request` re-resolves
/// each against the map open when its turn comes.
fn clear_the_follow_when_the_map_changes(
    open: Option<Res<OpenMap>>,
    mut following: ResMut<Following>,
    mut seen: Local<Option<std::path::PathBuf>>,
) {
    let path = open.as_deref().map(|open| open.map_path.clone());
    if *seen == path {
        return;
    }
    *seen = path;
    following.ease = None;
    following.outline.clear();
    // **And a held frame is that map's** (UX-30, #751), for the ring's reason: its box is map metres,
    // and the next map's origin and bounds are not the ones it was resolved against.
    following.pending_frame = None;
}

/// **The look chip's words** (AF-04, #360): what the Night Shift changed and has not shown yet.
///
/// **A resource rather than a spawned node's text**, for `chrome::Follow`'s reason: a test can ask what
/// the chip says without a window, and the system that draws it compares before writing. The two
/// cannot disagree, because the drawing is one read of this.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct LookChip {
    /// The sentence, or `None` when nothing is waiting.
    pub sentence: Option<String>,
    /// How many changes are still queued behind the one the sentence names.
    pub queued: usize,
    /// **Which of the one cue's three states this is** (NS-15, #723).
    pub cue: Cue,
    /// What the Asks state is asking, so its Answer button knows what to open.
    pub ask: Option<Ask>,
}

/// **The three states of the one Night Shift cue** (NS-15, #723), in the order they win: a question the
/// person has to answer is the most urgent thing on the map, a refused write says the switch is off,
/// and a change is news that can wait for the next frame.
///
/// **One state at a time, in one place.** MacIntyre, Mynatt and Voida 2001
/// ([10.1145/502348.502355](https://doi.org/10.1145/502348.502355)) found faces so salient that their
/// peripheral display used them sparingly; a chip that said all three at once would spend that budget
/// three times. Pu et al. 2025 ([10.1145/3706598.3713357](https://doi.org/10.1145/3706598.3713357))
/// is the rule the border weights follow: *"the salience of the AI presence should match the
/// significance of the action"* — a question and a refusal carry a heavier frame than a change.
///
/// **`ViewChanged` is the fourth state, and it ranks above `Changed`** (UX-13, #742). A change to the
/// map can be undone with `Cmd+Z` and the log names it; a change to the **view** — a hidden surface, a
/// section cut — is in neither, so the person has no other record of it. Shneiderman and Maes 1997
/// (`10.1145/267505.267514`, page 13, line 184): *"control means that users must be able to turn over
/// control of tasks to agents but users must never feel out of control"* — a view taken with no word
/// is exactly that feeling, so its notice outranks the one it describes. A question, a refusal and a
/// held hand-back still win: `Asks` is the person being blocked, and this is the person being told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    /// Today's words: what the Night Shift changed and has not shown yet.
    #[default]
    Changed,
    /// A note's question waiting for the person, or a hand-back held for the person's gesture to end.
    Asks,
    /// Writes the pause turned away, while the pause is on.
    Refused,
    /// **A view the Night Shift changed and has not given back** (UX-13, #742): the map's own surfaces
    /// hidden, or a section plane placed. One press gives back every value the person has not changed
    /// since.
    ViewChanged,
}

/// **What the cue's Asks state is asking** (NS-15, #723), so the Answer button reaches the right thing:
/// the note whose card opens, or the held hand-back that is asked now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// A note's own question, by the note's id.
    Note(String),
    /// A hand-back held for the person's gesture to end (#720).
    HandBack,
}

/// **How far the Refused state was put away after the person pressed Hide** (NS-15, #723): until the
/// next refusal, which is the refusal serial the person hid plus one. No timer: a refusal is the news,
/// and a timer would bring back a cue saying nothing new.
///
/// **The serial, not the pause's count.** `PauseRefusals::count` starts again at zero when the person
/// turns the pause on, so a hidden count of 2 would hide a fresh pause's single refusal for ever. The
/// serial only grows, so a pause that begins after a Hide is always above it and the cue comes back.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenRefusal {
    /// The `PauseRefusals::refusals` serial the person put the Refused state away at.
    pub serial: u32,
}

/// **The most of a question the Asks state shows**, characters: the cue is a mark in the corner of the
/// art, and a paragraph in it covers the thing the person is drawing. The note's own card carries it whole.
pub const ASK_WORDS_MAX: usize = 60;

impl LookChip {
    /// **The line a person reads**, or `None` when there is nothing to show.
    pub fn sentence(&self) -> Option<&str> {
        self.sentence.as_deref()
    }

    /// **What the chip says for `following`**, as one value: the drawing system and a test both read
    /// this, so the picture and the assertion cannot drift.
    ///
    /// **No middle dot between the change and the button** (#519). This read
    /// `the Night Shift placed \`bed@0\` (+2 more) · Look`: a change and the affordance beside it on
    /// one line with a caret between them, which is the shape the owner called jank. `Look` is the
    /// chip's own [`LookButton`], drawn beside these words, so the dash joins a clause to the
    /// sentence rather than gluing two values together.
    pub fn of(following: &Following) -> LookChip {
        match following.waiting() {
            Some(what) => LookChip {
                sentence: Some(format!(
                    "{what}{} — Look",
                    match following.pending().saturating_sub(1) {
                        0 => String::new(),
                        n => format!(" (+{n} more)"),
                    }
                )),
                queued: following.pending(),
                cue: Cue::Changed,
                ask: None,
            },
            None => LookChip {
                sentence: None,
                queued: following.pending(),
                cue: Cue::Changed,
                ask: None,
            },
        }
    }

    /// **The cue's words for a change a Look passed that has nothing on the map to frame** (NS-16, #724):
    /// the log's own words for it, and the Look affordance beside them, because the next press is still a
    /// Look and there may be more to see.
    pub fn of_change(words: &str) -> LookChip {
        LookChip {
            sentence: Some(format!("{words} — Look")),
            queued: 1,
            cue: Cue::Changed,
            ask: None,
        }
    }

    /// **The cue's words for a count of unseen changes** (NS-16, #724): how many agent changes the log
    /// holds after the watermark the person last looked to.
    ///
    /// **`at_least`** is when the log read did not reach back to the watermark: the count is then a floor,
    /// and saying `at least 3` is honest where `3` would not be.
    pub fn since(count: usize, at_least: bool) -> LookChip {
        LookChip {
            sentence: Some(format!(
                "{}{count} {} since you looked — Look",
                if at_least { "at least " } else { "" },
                if count == 1 { "change" } else { "changes" }
            )),
            queued: count,
            cue: Cue::Changed,
            ask: None,
        }
    }

    /// **The cue's words for the Asks state**: a note's question, or a hand-back waiting for the person's
    /// gesture to end, cut to [`ASK_WORDS_MAX`] characters (NS-15, #723).
    ///
    /// **It leads with its own word**, so the state is readable without colour — and a question cut at a
    /// character rather than a word is cut again at the last space, because half a word reads as a typo
    /// in a mark this small.
    pub fn asking(ask: Ask, question: &str) -> LookChip {
        LookChip {
            sentence: Some(format!("Asks: {}", cut_at_a_word(question))),
            queued: 0,
            cue: Cue::Asks,
            ask: Some(ask),
        }
    }

    /// **The cue's words for the Refused state**: how many writes this pause turned away (NS-15, #723).
    pub fn refusing(count: u32) -> LookChip {
        LookChip {
            sentence: Some(format!("Refused: {count} {} while paused", if count == 1 { "write" } else { "writes" })),
            queued: 0,
            cue: Cue::Refused,
            ask: None,
        }
    }

    /// **The cue's words for the ViewChanged state** (UX-13, #742): who changed the view, and what it
    /// was, in the person's words.
    ///
    /// **The agent's own name leads**, as `Asks:` and `Refused:` lead with their state and for the same
    /// reason: the state must be readable without colour, and the one thing a person needs to know about
    /// a hole in the ground is whose it is. **The list is what the press gives back**, so a person reads
    /// how much of their view a single press buys — and the list is already at most three surfaces plus
    /// the cut, which is a chip's line rather than a paragraph.
    pub fn of_view(leases: &crate::view_lease::ViewLeases) -> LookChip {
        let mut changed: Vec<String> = Vec::new();
        for surface in leases.surfaces().keys() {
            changed.push(surface.clone());
        }
        if let Some(cut) = leases.cut() {
            // **Which way the plane moved**, because that is what the person's press gives back: a plane
            // placed is a cut to take away, and a plane taken away is the cut to put back.
            changed.push(if cut.set().is_some() { "the section cut".to_owned() } else { "the section cut taken away".to_owned() });
        }
        LookChip {
            sentence: Some(format!("{} changed the view: {} — Put back", THE_AGENT, changed.join(", "))),
            queued: 0,
            cue: Cue::ViewChanged,
            ask: None,
        }
    }
}

/// **`text` cut to [`ASK_WORDS_MAX`] characters at the last word boundary**, with an ellipsis when
/// anything was dropped.
fn cut_at_a_word(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= ASK_WORDS_MAX {
        return trimmed.to_owned();
    }
    let head: String = trimmed.chars().take(ASK_WORDS_MAX).collect();
    let cut = match head.rfind(' ') {
        Some(space) => head[..space].to_owned(),
        None => head,
    };
    format!("{cut}…")
}

/// **The look chip itself**, the node its sentence is drawn in: the root of `src/views/follow.yaml`, which stands over the art and so carries
/// [`crate::chrome::Floats`] (NS-25, #727) in the compass's layer.
#[derive(Component, Default)]
#[require(crate::chrome::Floats)]
#[component(on_add = stand_in_the_chip_layer)]
pub struct LookChipNode;

fn stand_in_the_chip_layer(mut world: bevy::ecs::world::DeferredWorld, bevy::ecs::lifecycle::HookContext { entity, .. }: bevy::ecs::lifecycle::HookContext) {
    // The chip is a row: its sentence leads and its state's buttons follow, so the sentence is the node's own first child.
    world.commands().entity(entity).insert((GlobalZIndex(crate::style::metrics().z.compass), bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), align: Some(AlignItems::Center), ..default() }));
}

/// **The look chip's Look button** (AF-04, #360), so a person can look now and a test can press it.
#[derive(Component, Default)]
pub struct LookButton;

/// **The Asks state's Answer button** (NS-15, #723).
#[derive(Component, Default)]
pub struct AnswerButton;

/// **The Refused state's Resume writes button** (NS-15, #723).
#[derive(Component, Default)]
pub struct ResumeWritesButton;

/// **The Refused state's Hide button** (NS-15, #723).
#[derive(Component, Default)]
pub struct HideRefusalButton;

/// **The ViewChanged state's Put back button** (UX-13, #742): one press gives back every view value the
/// Night Shift changed that the person has not changed since.
#[derive(Component, Default)]
pub struct PutBackButton;

/// **The ViewChanged state's Hide button** (UX-13, #742), the Refused state's own gesture.
#[derive(Component, Default)]
pub struct HideViewButton;

/// **The two buttons a Look can be pressed from**: the cue's, and the AGENT block's (NS-16, #724).
type TheLooksButtons = Or<(With<LookButton>, With<crate::night_shift::AgentLookButton>)>;

/// **Look now, from the chip's button.**
///
/// **Eleven resources, each a thing the walk must ask**: the person's ask, the project, the map, the
/// watermark, the count's cache and the status line. Grouping them would make a resource to hold
/// resources, which is the indirection this module avoids (`take_the_follow_request` is its sibling).
///
/// **One answer to "show it"**, for the chip's Look and the AGENT block's: both buttons carry a marker this
/// observer answers, and it walks the unseen changes exactly as the chord does (`look_at_what_is_unseen`),
/// so a press in any of the three places is one step forward and takes the last step's name down.
#[allow(clippy::too_many_arguments)]
pub fn look_at_the_change(
    activate: On<bevy_gooey::Activate>,
    // **The chip's button and the AGENT block's, on one handler** (NS-16, #724): the block's Look is the
    // same act as the chord's, so it walks the unseen changes through this function rather than calling
    // `look_now` on its own, which left a step's name standing and the next change unreported.
    buttons: Query<(), TheLooksButtons>,
    mut following: ResMut<Following>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut cache: Option<ResMut<crate::agent_view::UnseenCache>>,
    mut looked: Option<ResMut<crate::looked::Looked>>,
    mut shown: Option<ResMut<ShownChange>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    words: Res<Words>,
) {
    if !buttons.contains(activate.entity) {
        return;
    }
    // **A press takes the last step's name down**, so "one step" is a step and not a standing line.
    if let Some(shown) = shown.as_deref_mut() {
        shown.clear();
    }
    look_at_what_is_unseen(
        project.as_deref().map(|p| p.root.as_path()),
        open.as_deref(),
        &mut following,
        cache.as_deref_mut(),
        looked.as_deref_mut(),
        shown.as_deref_mut(),
    );
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(LOOKING, &[("agent", THE_AGENT)]));
    }
}

/// **Show what the Night Shift did that the person has not seen** (NS-16, #724).
///
/// **The queue is cleared by a gesture**, so a Look on a map a person just dragged holds nothing to
/// show even though the log holds three changes. This is the one answer to "show it" for the three
/// routes the issue names: with something queued it is `Following::look_now` (today's behaviour); with
/// nothing queued it walks the log's unseen changes **oldest first**, each carrying its `seq`, so the
/// cursor moves on every step and the cue's count falls as the person looks.
///
/// **Every change the log holds is walked, framed or not.** The Proposal's rule is: "a change with
/// nothing to frame (terrain, carve, style) is named in the cue for one step, and the watermark passes
/// it". So a change whose operation has no box on the map — or no name in this build's registry — is not
/// skipped: it is named in the cue for that step (``ShownChange``) and its `seq` moves the cursor, so a
/// press is one step forward whichever kind of change comes next.
fn look_at_what_is_unseen(
    project: Option<&std::path::Path>,
    open: Option<&crate::project::OpenMap>,
    following: &mut Following,
    cache: Option<&mut crate::agent_view::UnseenCache>,
    looked: Option<&mut crate::looked::Looked>,
    said: Option<&mut ShownChange>,
) {
    let (Some(root), Some(looked), Some(cache)) = (project, looked, cache) else {
        // **No project, no cursor or no cache**: there is nothing to count, so this is today's Look.
        following.look_now();
        return;
    };
    if following.pending() > 0 {
        following.look_now();
        return;
    }
    let Some(change) = cache.current(root, looked.seq(), open).changes.first().cloned() else {
        following.look_now();
        return;
    };
    let ctx = crate::ops::Ctx {
        project: None,
        open: open.cloned(),
        source: crate::ops::Source::Human,
        ..crate::ops::Ctx::default()
    };
    let request = crate::ops::registry()
        .iter()
        .find(|op| op.name() == change.operation)
        // **Asked of the operation itself**, through the one function the preview and the reveal use, so a
        // Look from here and a Look on a history row land on the same box.
        .and_then(|op| request_of(&crate::ops::preview_shows(&ctx, op.as_ref(), &change.params)));
    match request {
        Some(request) => {
            following.request_at(request, change.text.clone(), change.seq);
            following.look_now();
        }
        None => {
            // **Nothing on the map to frame**: the change is named for this one step and the cursor passes
            // it, so the next press moves on rather than being stuck here for ever.
            if let Some(said) = said {
                said.name(change.text.clone());
            }
            looked.saw(change.seq);
            // **The press is spent.** `look_now` clears the gesture hold, so this is the frame it reads.
            following.look_now();
        }
    }
}

/// **The note lines whose whole effect is the Asks cue and the card, and nothing else** (NS-16, #724).
///
/// **This is the one exception to the count, and it is a name list, not a `Shown::Note` test.** A note
/// operation's `shows` is its note's page whatever the turn did, so the page cannot tell "the agent asked
/// you a question" — whose answer is the Asks state and the card, where a `1 change since you looked`
/// beside them is a number the person has already answered — from `note_undo_work`, which takes the agent's
/// own pieces **off the map** and must be counted and walked like any other change. Naming the one line
/// keeps the exception as small as its reason: everything else is counted, including every note line that
/// writes the map and every line that ends the note.
///
/// **`note_claim` is here** because the claim is the card's own state — the note's row says `claimed` and the
/// card opens on it — so a note an agent picked up would otherwise leave a count standing on the card that
/// reports exactly that. It writes nothing to the map.
///
/// **`note_answer` is not here even though it answers the ask**: it is the person's line, never the agent's,
/// and the count only ever sees agent lines (`agent_view::unseen_agent_changes`).
pub const THE_CARDS_OWN_LINES: &[&str] = &["note_ask", "note_claim"];

/// **Whether the cue counts this change** (NS-16, #724).
///
/// **Every change is counted except the two lines the note's own card is the reporter of** — see
/// [`THE_CARDS_OWN_LINES`]. A change with nothing to frame is counted too, and named for the one step a
/// Look takes (see `look_at_what_is_unseen`); only the ask and the claim are left out, because the Asks
/// state and the card already show them and a count beside them is a number the person has read.
pub fn counted_by_the_cue(_ctx: &crate::ops::Ctx, op: &dyn crate::ops::Operation, _change: &crate::agent_view::Change) -> bool {
    !THE_CARDS_OWN_LINES.contains(&op.name())
}

/// **The change a Look passed that had nothing on the map to frame**, said in the cue for one step
/// (NS-16, #724).
///
/// **A resource and not a `Local`**, because three systems raise the Look (the chip's button, the AGENT
/// block's, the chord) and a fourth draws the cue: one field is the one place they meet. It stands until
/// the **next** press, which is exactly the "one step" the Proposal asks for, and it is what a person
/// reads when the change a press landed on was terrain, a carve or a style page rather than a piece.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ShownChange(Option<String>);

impl ShownChange {
    /// **Name a change for one step**: the words the log wrote for it.
    pub fn name(&mut self, words: String) {
        self.0 = Some(words);
    }

    /// **What to say for this step**, while it stands.
    pub fn words(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// **Take it down**: the next press, whether that press names another change or frames one.
    pub fn clear(&mut self) {
        self.0 = None;
    }
}

/// **Was the Look chord let go of this frame?** The release is a frame of the same press, and
/// `working` below counts any released key as the person acting — which it is for every other verb,
/// and is not for the one chord whose whole job is to move the camera.
///
/// Asked of the chord's own key rather than of `Action`s, because there is no `keys::just_released`
/// and a second gate here could disagree with `pressed`: the key and the modifiers are what the
/// census row holds.
fn just_released_on_the_chord(keys: &ButtonInput<KeyCode>, live: crate::keys::Live) -> bool {
    let binding = crate::keys::binding(crate::keys::Action::LookAtAgentChange);
    // A rebound chord is the person's own, and the census row no longer fires; the release of the
    // census's key must not hold the follow back in an app where it means something else.
    if live.3.chord(crate::keys::Action::LookAtAgentChange).is_some() {
        return false;
    }
    // **The key and the context are enough on the release.** The modifiers are not asked: a person
    // letting go of all three keys in one frame has already released the modifier by the time this
    // reads, so requiring `mod_held` would miss exactly the release it is here for. The frame is one
    // long, and the census row's key is not `L` in any context but this one.
    keys.just_released(binding.key) && crate::keys::fires_in(binding.context, live.0)
}

/// **Look now, from the chord** (AF-04, #360): the third of the three routes the issue names, beside
/// the look chip's button and the AGENT block's Look.
///
/// **The one that works with no chip on screen.** The chip exists only while something waits, and a
/// person with View ▸ Follow the agent off sees it and may dismiss it; this says *"show me what the
/// agent changed"* anyway. **One answer to "show it"**, exactly as the chip's button is: it calls
/// [`Following::look_now`] and nothing else, so the three routes cannot come to wait on different
/// things.
///
/// **Behind a key EDGE**, so the write below happens once per press: `just_pressed` is false on every
/// frame but the one the chord went down on.
#[allow(clippy::too_many_arguments)]
fn look_on_the_key(
    keyboard: Option<Res<ButtonInput<KeyCode>>>,
    live: Option<Res<crate::keys::Live>>,
    mut following: ResMut<Following>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut cache: Option<ResMut<crate::agent_view::UnseenCache>>,
    mut looked: Option<ResMut<crate::looked::Looked>>,
    mut shown: Option<ResMut<ShownChange>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    words: Res<Words>,
) {
    let (Some(keyboard), Some(live)) = (keyboard, live) else {
        return;
    };
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::LookAtAgentChange) {
        return;
    }
    if let Some(shown) = shown.as_deref_mut() {
        shown.clear();
    }
    look_at_what_is_unseen(
        project.as_deref().map(|p| p.root.as_path()),
        open.as_deref(),
        &mut following,
        cache.as_deref_mut(),
        looked.as_deref_mut(),
        shown.as_deref_mut(),
    );
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(LOOKING, &[("agent", THE_AGENT)]));
    }
}

/// **The plugin that owns the follow**: the resource, the system that carries one request a frame,
/// and the ring drawn round the changed pieces.
pub struct FollowPlugin;

/// **The moment the follow's own idle clock has been read for this frame** (NS-08, #720).
///
/// `take_the_follow_request` is the one system that clears [`Following::busy`] when the person's
/// [`FOLLOW_IDLE_S`] has run out, so anything else that must wait for the person to finish what they
/// are doing orders itself `.after` this set rather than reading the clock a frame early. The held
/// hand-back is the first such reader.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TheIdleClockHasBeenRead;

impl Plugin for FollowPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(&[LOOKING, FRAMED, LOOK, ANSWER, RESUME_WRITES, PUT_BACK, HIDE]);
        app.view_mark::<LookChipNode>("follow_chip_node")
            .view_data_mark::<CueState>("follow_cue_state")
            .view_mark::<LookButton>("follow_look")
            .view_mark::<AnswerButton>("follow_answer")
            .view_mark::<ResumeWritesButton>("follow_resume_writes")
            .view_mark::<HideRefusalButton>("follow_hide_refusal")
            .view_mark::<PutBackButton>("follow_put_back")
            .view_mark::<HideViewButton>("follow_hide_view")
            .view_mark::<crate::view_widgets::project_page::NoPick>("follow_no_pick");
        app.add_view_source("follow_chip", follow_chip);
        app.init_resource::<Following>()
            .init_resource::<LookChip>()
            // **The refusal the person has hidden** (NS-15, #723): until the next refusal, counted.
            .init_resource::<HiddenRefusal>()
            // **The chip's Look button** (round 2 of the review): gooey's `button` puts the node on the
            // `Activate` bus, and an observer is what answers it. Without this line the handler existed
            // and nothing called it — `grep add_observer` found only the definition, and the button did
            // nothing at all.
            .add_observer(look_at_the_change)
            .add_observer(answer_the_cue)
            .add_observer(resume_writes)
            .add_observer(hide_the_refusal)
            .add_systems(OnEnter(crate::screen::Screen::Editor), ask_for_the_look_chip)
            .add_systems(
            Update,
            (
                // **Before the camera is written**, so the frame a follow moves on is the frame it is
                // drawn on: `view::drive` reads the rig every frame to build the transform.
                //
                // **And before the whole-map frame on entry**, which is one shot per door: a change
                // that arrives just after a switching would otherwise be framed by the follow and
                // then overwritten by the whole map a frame later.
                // **Before the request is taken**, so a follow never carries the last map's ease or
                // ring onto the new map.
                clear_the_follow_when_the_project_changes.before(take_the_follow_request),
                clear_the_follow_when_the_map_changes.before(take_the_follow_request),
                // **And before it too**, so the frame a person presses a key on is a frame the
                // camera does not move on: the press and the follow would otherwise land together
                // and the click after it would aim at where things used to be.
                //
                // **The Look chord is read before that system**, so a Look pressed on this frame is
                // shown on this frame rather than counting as the person working the view: it clears
                // the clocks the gesture check reads, and a check run after it would set them again
                // from the very key press that asked to be shown.
                look_on_the_key.before(a_persons_input_takes_the_camera_back),
                a_persons_input_takes_the_camera_back.before(take_the_follow_request),
                take_the_follow_request
                    .before(crate::view::drive)
                    .before(crate::editor::frame_map_on_open)
                    .in_set(TheIdleClockHasBeenRead),
                // **The chip is read off the queue after the frame's request was taken**, so it says
                // what is still waiting rather than what has just been shown.
                follow_the_chip
                    .after(take_the_follow_request)
                    .after(clear_the_follow_when_the_project_changes)
                    // **Before the view reads the chip**, so the frame a cause lands on is the frame the cue is drawn on.
                    .before(ViewSet::Bind),
                // **The chip's words are drawn beside the change that is waiting**, so its button and
                // the sentence it sits on are one picture: the view reads the chip this frame, and the node it drew is placed after.
                mount_the_look_chip.after(crate::view_host::sync_views).before(ViewSet::Bind),
                (place_the_look_chip, class_the_cue).after(ViewSet::Bind).before(bevy_gooey::GooeySystems::Style),
                draw_the_follow_outline,
            )
                .run_if(in_state(crate::screen::Screen::Editor)),
        );
    }
}

/// **`smoothstep`**, so the ease starts and ends at rest rather than at a constant speed. A camera
/// that arrives at full speed stops with a jolt.
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// **Where along the way a camera is**: the focus and height the ease has reached.
fn at(ease: &Ease) -> (Vec3, f32) {
    let t = smoothstep(ease.elapsed / FOLLOW_EASE_S);
    (
        ease.from_focus.lerp(ease.to_focus, t),
        ease.from_height + (ease.to_height - ease.from_height) * t,
    )
}

/// **Carry out one follow a frame**, and advance the one in flight.
///
/// **A change made from another door opens the Map first.** The camera is the Map door's, so the
/// request waits while the editor crosses — through [`crate::editor::DoorRequest`], the same
/// mechanism `door_open` uses, so a question on screen holds both the same way. A question open, or a
/// switching already waiting, holds the request rather than stacking a second one.
#[allow(clippy::too_many_arguments)]
fn take_the_follow_request(
    mut following: ResMut<Following>,
    mut rig: ResMut<Rig>,
    mut framing: ResMut<MapFraming>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    door: Option<Res<Workspace>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    confirm: Option<Res<crate::confirm::Confirm>>,
    cameras: Query<&Camera, With<MainCamera>>,
    time: Res<Time<Real>>,
    motion: Option<Res<bevy_gooey::MotionSettings>>,
    // **View ▸ Follow the agent** (AF-04, #360). Off, the camera never moves for an agent's change and
    // the queue is kept rather than dropped: the look chip still offers Look, and that is the whole
    // point of the switch being a *pause* of the moving rather than a mute of the following.
    settings: Option<Res<crate::settings::EditorSettings>>,
    // **Whether hand-backs are answered in the Agent workspace** (#458): the follow holds there rather than carrying the person to the Map.
    here: Option<Res<crate::night_shift::HandBackHere>>,
    // **The watermark a landing moves** (NS-16, #724): the camera arriving on a change is the person
    // seeing it, so the count the cue shows is read from here rather than from the volatile queue.
    mut looked: Option<ResMut<crate::looked::Looked>>,
    // **The mark a Look takes down** (UX-31, #752): the person pressed Look, so the pieces it framed
    // are ones they asked to be shown. **Only a Look clears a mark** — a follow the editor raises on its
    // own does not, because the person did not ask for it and may not have been watching.
    mut marked: Option<ResMut<crate::marked::Marked>>,
    // **The room the Floating docks leave** (UX-43, #765): a frame lands in the part of the viewport the person can see.
    // **And the words the status line says**, in the same tuple: the system is at the 16 parameters Bevy allows.
    (cover, words): (Option<Res<crate::dock_float::RoomCover>>, Res<Words>),
) {
    let cover = cover.as_deref().copied().unwrap_or_default();
    let now = time.elapsed_secs_f64();
    // **The person's hands off the view for `FOLLOW_IDLE_S`**: the follow may move again. Cleared
    // here rather than by a timer so the clock has one writer per direction — `busy_until` is set by
    // the input system and read here, and nothing else touches either.
    if following.busy && now >= following.busy_until {
        following.busy = false;
    }
    // **The ring comes down on its own clock**, whether or not another follow is queued.
    if (!following.outline.is_empty() || following.outline_box.is_some())
        && now >= following.outline_until
    {
        following.outline.clear();
        following.outline_box = None;
    }
    // **An agent's own frame, held for the person's hands, lands the first frame they are still**
    // (UX-30, #751). It is checked here, against the same [`Following::busy`] clock the follow waits
    // on, because one answer to *"is the person using the view"* is what keeps an agent's frame and a
    // follow from disagreeing about it. A follow's ease is dropped when this lands: the person asked
    // for this box with a call, and two camera moves in one frame would be one landing nobody chose.
    if !following.busy
        && let Some(held) = following.take_the_frame()
    {
        if let Some(aspect) = cameras.single().ok().and_then(crate::editor::aspect_of) {
            // **The person's place goes onto the Back history before the camera moves**, as a follow's
            // does: one Back undoes one move, and an agent's frame is a move.
            following.leaving.push(crate::nav::Place::of(door.as_deref(), None, Some(&rig), None));
            following.ease = None;
            if let Some(open) = open.as_deref() {
                crate::editor::apply_frame(&mut rig, &held.framing, aspect, open, crate::view::FRAME_MARGIN, cover);
            }
            // **The map's own open-frame must not fight this one**, for the follow's reason.
            framing.settle();
            if let Some(state) = state.as_mut() {
                state.status.note(words.format(FRAMED, &[("what", &held.framing.what)]));
            }
            return;
        }
        // **No viewport yet**: held again rather than dropped, and the wait the answer named still stands.
        following.pending_frame = Some(held);
        return;
    }
    // **A person who asked for no travel gets none**: the camera lands in the frame it was asked,
    // so there is no ease to advance. One answer for the whole editor
    // (`bevy_gooey::MotionSettings::lands_travel`), not a flag of this module's own.
    let lands = motion.as_deref().is_none_or(bevy_gooey::MotionSettings::lands_travel);
    if let Some(ease) = following.ease.as_mut() {
        ease.elapsed += time.delta_secs();
        if lands || ease.elapsed >= FOLLOW_EASE_S {
            rig.focus = ease.to_focus;
            rig.height = ease.to_height;
            following.ease = None;
        } else {
            let (focus, height) = at(ease);
            rig.focus = focus;
            rig.height = height;
        }
        // **One follow at a time**: the camera reaches this change before it is asked for the next,
        // or three changes in three frames would be one blur. The queue is what makes them three
        // arrivals.
        return;
    }
    // **The camera is the Map door's** (below), and so is the wait for its viewport.
    let on_the_map = door.as_deref().is_none_or(|door| *door == Workspace::Map);
    if !following.deferred.is_empty() {
        if cameras.single().ok().and_then(crate::editor::aspect_of).is_some() {
            following.deferred_for = 0;
            while let Some(item) = following.deferred.pop_back() {
                following.queue.push_front(item);
            }
        } else if !on_the_map {
            // **The Map camera has no viewport while another door is open, and nothing is wrong** (#449): the count starts again when the Map is shown, so a person
            // who left it with a request held is not told ten seconds later that it could not be framed.
            following.deferred_for = 0;
        } else {
            following.deferred_for += 1;
            if following.deferred_for > DEFERRED_FRAMES_MAX {
                // **A viewport that never comes is a failure to say, once**: the held requests are dropped so they cannot wait for ever.
                following.deferred.clear();
                following.deferred_for = 0;
                if let Some(state) = state.as_mut() {
                    state.status.problem(format!("{THE_AGENT}'s change could not be framed: the Map camera has no viewport"));
                }
            }
        }
    }
    if following.queue.is_empty() {
        following.waiting = None;
        // **A Look with nothing to look at is spent**, so a later change is not shown without asking. **A request held for a viewport is something to look at** (#449):
        // the queue reads empty while it waits, and the Look is still the person's when the viewport comes.
        if following.deferred.is_empty() {
            following.look_now = false;
        }
        return;
    }
    // **A Look is the person's own instruction to show it now**, so it skips the person's gesture and
    // the dwell below — and the toggle, which is checked before either.
    let looking = following.look_now;
    // **A person using the view holds every follow back** (AF-04, #360). The queue is untouched while
    // they are, so the change is shown once they stop rather than dropped — which is the difference
    // between a considerate follow and one that skips what it happened to miss.
    if following.busy && !looking {
        following.note_what_waits();
        return;
    }
    // **The dwell is what separates two changes, and nothing before the first.** A single change is
    // shown the frame it arrives — the ordinary case, and what an editor with one agent change to
    // show must not pay 0.6 s to see. A burst is where the pacing matters: each change is held for
    // `FOLLOW_DWELL_S` *after* it is shown, so five changes are five views rather than a blur.
    // **Two rules about one place, decided once and in this order.**
    //
    // 1. **A preview followed by its apply is ONE view** (AF-05, #361). Both name the same box — the
    //    answer comes from `preview_shows`, which the apply reads too — so the apply is taken here
    //    rather than framed again: the camera stays where the preview put it and only the outline turns
    //    from the proposal colour to the applied one. **Decided before the dwell**, because the dwell
    //    is what holds the apply back: measured, the apply waited out its 0.6 s and then framed the
    //    same place again, so the person saw the camera arrive twice for one change.
    // 2. **The dwell separates two views of *different* places.** A change at the place already shown,
    //    with nothing between, is one view rather than two — measured on
    //    `an_agents_undo_frames_where_the_change_was`: the undo of a place arrived 0.35 s after it, was
    //    held, and the test's own ease budget ran out before the camera ever moved back.
    let at_the_place_already_shown = following.queue.front().is_some_and(|(request, ..)| match &request.target {
        FrameTarget::Rect(rect) => following.shown_rect.is_some_and(|(was, _)| same_box(was, *rect)),
        _ => false,
    });
    // **(b) The exemption is #361's case and only that: a PREVIEW was framed, and the APPLY of the same
    // change has arrived.** Anything else at the same box is a real second view — measured, an agent's
    // undo of the placement it made 0.35 s earlier named the same box and was dropped here, so
    // `an_agents_undo_frames_where_the_change_was` saw a camera that never moved. A general "same place"
    // exemption also took away the camera whenever something else had pointed it elsewhere between the
    // two (`point_away`), which turned a proposal into a camera that silently stayed put.
    let showing_a_preview = following.shown == Manner::Preview;
    let arriving_as_applied = following
        .queue
        .front()
        .is_some_and(|(_, _, manner, _)| *manner == Manner::Applied);
    let same_while_shown = at_the_place_already_shown
        && showing_a_preview
        && arriving_as_applied
        && following
            .shown_at
            .is_some_and(|at| now < at + f64::from(FOLLOW_DWELL_S));
    if !looking && same_while_shown {
        let was_a_preview = following.shown == Manner::Preview;
        let said = following.queue.front().and_then(|(_, said, ..)| said.clone());
        following.queue.pop_front();
        // **The proposal became the fact: the ring changes ink and nothing else moves.** A *second
        // change* at the place already shown is nothing new to look at, and its request is spent here
        // too — the camera is already on it.
        following.shown = Manner::Applied;
        following.shown_at = Some(now);
        // **The place was already on screen**, so one view is all it is: the pace is not armed.
        following.dwell_from = None;
        if was_a_preview {
            // The apply's own words are the receipt for the fact, and the chip goes with the queue.
            if let (Some(said), Some(state)) = (said, state.as_deref_mut()) {
                state.status.note(said);
            }
        }
        following.note_what_waits();
        return;
    }
    // **The dwell, for a burst.** Armed only while more than one change waits, so a plain sequence
    // (one change, then another later) pays the ease and nothing more.
    if !looking
        && following
            .dwell_from
            .is_some_and(|at| now < at + f64::from(FOLLOW_DWELL_S))
    {
        following.note_what_waits();
        return;
    }
    // **The toggle is off: nothing moves, and nothing is lost.** The chip keeps naming the oldest
    // change and `Following::look_now` is what shows it.
    if !looking && settings.as_deref().is_some_and(|s| !s.follow_agent) {
        following.note_what_waits();
        return;
    }
    // **Answering a hand-back in the Agent workspace holds the follow for the person's return to the Map** (#458). The change is on the map and in the log; the view
    // follows when the Map is shown, and a Look is the person's own ask and still goes there. The request is kept (the chip offers Look), never dropped: nothing is
    // asked of the editor meanwhile, so the AGENT block and the card in it stay.
    if !on_the_map && !looking && answering_in_the_agent_workspace(door.as_deref(), here.as_deref()) {
        following.note_what_waits();
        return;
    }
    // **The camera is the Map door's.** A switching is the editor's own request mechanism, so a
    // follow from another door asks for it and waits.
    //
    // **Once per request, and never for ever** (review of #358, nit g). The request below is asked
    // for on the frame the queue first has something to carry, and marked asked; a frame that then
    // finds the door still not the Map — the switching was refused, or a question on screen held it —
    // **drops the request** rather than asking again every frame. Asking again would be a switching
    // asked for by a camera move nobody is waiting on any more, and it would never end.
    if !on_the_map {
        if following.asked_for_the_map {
            following.queue.pop_front();
            following.asked_for_the_map = false;
            return;
        }
        let asking = state.as_deref().is_none_or(|state| {
            state.door_request.is_some() || state.leaving || confirm.as_deref().is_some_and(|c| c.is_open())
        });
        if asking {
            // **Held, not asked for**: a question is on screen, or the editor is already leaving, and
            // this frame is not one that can start a switching. The request waits for a frame that can.
            return;
        }
        if let Some(state) = state.as_mut() {
            state.door_request = Some(crate::editor::DoorRequest {
                workspace: Workspace::Map,
                tab: Some(crate::tiles::Mode::Map),
            });
            following.asked_for_the_map = true;
        }
        return;
    }
    following.asked_for_the_map = false;
    let (Some(project), Some(open)) = (project.as_deref(), open.as_deref()) else {
        // A follow with no map has nothing to look at. It is dropped rather than held: the editor is
        // between projects, and the next request is not this one's business.
        following.queue.clear();
        following.deferred.clear();
        return;
    };
    // **A Map camera with no viewport yet is a camera that is not ready, not a refusal** (#439). A change made while another door is open asks for the Map
    // (above) and the camera has no viewport for the first frames after the switch; the request is held (`Following::deferred`) until the viewport is there,
    // and is then framed. Nothing is said, because nothing went wrong.
    if following.queue.is_empty() {
        return;
    }
    let Some(aspect) = cameras.single().ok().and_then(crate::editor::aspect_of) else {
        if let Some(item) = following.queue.pop_front() {
            following.deferred.push_back(item);
        }
        return;
    };
    // **Whether a burst is running**, read *before* this request leaves the queue: more than one
    // change waiting means the pace exists to separate them.
    let burst = following.queue.len() > 1;
    let Some((request, _, manner, seq)) = following.queue.pop_front() else {
        return;
    };
    // **The Look is spent on the request it was asked for**: one look, one view. A flag left set
    // would make every later change skip the toggle, the gesture and the dwell.
    following.look_now = false;
    let settled = match resolve_frame(&request.target, project, open, None) {
        Ok(settled) => settled,
        Err(why) => {
            if let Some(state) = state.as_mut() {
                state.status.problem(format!(
                    "{THE_AGENT}'s change could not be framed: {why}"
                ));
            }
            return;
        }
    };
    // **The place, in map metres**: the request's own `Shown::Map` rect when it has one, else the box
    // the frame resolved to. A proposal names a footprint and its apply names the placed piece, and
    // the two differ in height — so comparing the *resolved* boxes would see two places where a
    // person sees one. This is the value the preview-then-apply rule compares against, at the gate.
    let rect = match &request.target {
        FrameTarget::Rect(rect) => *rect,
        _ => framed_rect(&settled),
    };
    // **Where the ease starts from**, read before `apply_frame` writes the rig — and the place the
    // person was reading is pushed first, for the same reason: `Place::of` reads the rig this frame's
    // camera is still the person's.
    let from_focus = rig.focus;
    let from_height = rig.height;
    // **The person's place goes onto the Back history before the camera moves** (NV-06, #383): one Back
    // undoes one yank. Recorded here and pushed by `nav`'s own system — this system is at Bevy's
    // parameter cap. The follow's own steps are not places: the ease writes `Rig` every frame, and a
    // push per frame would make one arrival a hundred Backs.
    following.leaving.push(crate::nav::Place::of(door.as_deref(), None, Some(&rig), None));
    let (to_focus, to_height) = apply_frame(&mut rig, &settled, aspect, open, FOLLOW_MARGIN_FRAC, cover);
    // **The map's own open-frame must not fight this one.** `frame_map_on_open` frames the whole map
    // once per door entry; a change that arrives just after a switching would be framed by the follow
    // and then overwritten by the whole map.
    framing.settle_for(&open.map_path);
    if lands {
        // `apply_frame` wrote the destination, and reduced motion means it is already there.
    } else {
        // **The ease takes its first step on the frame it is raised**, so the camera begins to move
        // the frame the person's follow is asked for rather than a frame later.
        let mut ease = Ease {
            from_focus,
            from_height,
            to_focus,
            to_height,
            elapsed: time.delta_secs(),
        };
        let (focus, height) = if ease.elapsed >= FOLLOW_EASE_S {
            // A frame longer than the whole ease (a stalled editor, a test clock) lands rather than
            // easing through a step nobody would see.
            ease.elapsed = FOLLOW_EASE_S;
            (to_focus, to_height)
        } else {
            at(&ease)
        };
        rig.focus = focus;
        rig.height = height;
        if ease.elapsed < FOLLOW_EASE_S {
            following.ease = Some(ease);
        }
    }
    // **The pieces to ring, and a place names none.** `Shown::Map`'s `placements` is empty when the
    // id is minted at commit — a `placement_add` names the box it will land in and no id — so the
    // ring is whatever the map now holds inside the box that was just framed. Read after the change,
    // which is why this is here rather than in `request_of`: the answer describes a map that did not
    // exist when the request was raised.
    // **A preview rings its own footprint; a change rings the pieces it names.**
    //
    // A proposal names a rectangle and no ids — the id is minted at commit — so reading
    // `inside_the_framed_box` would ring whatever already stands there and attribute the proposal to
    // a piece it is not about (review round 3). The box *is* the thing being proposed, and the issue
    // asks for exactly that: "for a piece that does not exist yet, the outline is its footprint rect".
    let (ids, ring) = if manner == Manner::Preview {
        (Vec::new(), Some(rect))
    } else {
        let ids = if request.ids.is_empty() {
            inside_the_framed_box(project, open, &settled)
        } else {
            request.ids
        };
        (ids, None)
    };
    following.outline_box = ring;
    if ids.is_empty() && ring.is_none() {
        following.outline.clear();
    } else {
        following.outline = ids;
        following.outline_until = now + f64::from(FOLLOW_OUTLINE_S);
    }
    // **A Look that lands on a piece is the person having seen it** (UX-31, #752). The ring and the
    // mark are read off the same set — the pieces this frame brings into view — so a Look clears exactly
    // what it showed.
    if looking
        && let Some(marked) = marked.as_mut()
    {
        marked.saw(following.outlined());
    }
    // **The dwell starts now if a burst is waiting behind this one**, so the next change waits
    // [`FOLLOW_DWELL_S`] — and a lone change arms nothing.
    following.shown_at = Some(now);
    // **Only a burst arms the pace, and a burst is another change already waiting behind this one.**
    // The comment above said that and the code said the opposite — `Some(now)` after *every* framing —
    // so a lone change was followed 0.6 s later by a lone undo that the pace then held, and
    // `an_agents_undo_frames_where_the_change_was` (budgeted at one ease) never saw the camera move.
    // Measured on `five_changes_in_one_frame_are_held_apart_by_the_dwell`: with `Some(now)` the first
    // two changes of a five-change burst were framed 0.02 s apart, so the pace was not even doing its
    // own job — the queue was empty by then and the second frame came straight through.
    // **`burst` was read before this request left the queue**: it is true exactly when another change
    // was already waiting behind this one, which is what a burst is.
    following.dwell_from = burst.then_some(now);
    following.shown = manner;
    following.shown_rect = Some((rect, now));
    // **The change landed, so the person has seen it** (NS-16, #724). The watermark moves here and not
    // where the request was raised: a request a gesture drops is a change the person never saw, and a
    // count that had already counted it would hide it.
    //
    // **A preview is not a change**: it is a proposal, and its own `seq` is `None` because it wrote
    // nothing to the log.
    if manner == Manner::Applied
        && let (Some(seq), Some(looked)) = (seq, looked.as_mut())
    {
        looked.saw(seq);
    }
    following.note_what_waits();
}

/// **The pieces the framed box holds**, by id, in the map's own row order.
///
/// **Only used when the answer named none** — a place mints its id at commit. A change that framed a
/// rectangle the map cannot place anything inside rings nothing rather than ringing the whole map.
fn inside_the_framed_box(project: &Project, open: &OpenMap, framing: &crate::editor::Framing) -> Vec<String> {
    let half = framing.size * 0.5;
    let (lo, hi) = (framing.centre - half, framing.centre + half);
    (0..open.map.placements.len())
        .filter_map(|index| {
            let (centre, size) = crate::editor::placement_bounds(project, open, index)?;
            let (half, centre) = (size * 0.5, centre);
            // **Fully inside**, so a piece only half in the box is not claimed as the change: the
            // box came from the change's own footprint, so the change is in it whole.
            let inside = centre.x - half.x >= lo.x - INSIDE_SLACK_M
                && centre.x + half.x <= hi.x + INSIDE_SLACK_M
                && centre.z - half.z >= lo.z - INSIDE_SLACK_M
                && centre.z + half.z <= hi.z + INSIDE_SLACK_M;
            inside.then(|| open.map.placements[index].id.clone())
        })
        .collect()
}

/// **How far outside a framed box a piece may reach and still count as inside it**, metres: the
/// rectangle comes from the placement's own turned footprint, so the two agree to float rounding and
/// no further.
const INSIDE_SLACK_M: f32 = 1e-3;

/// **Ring the pieces a follow just brought into view**, for [`FOLLOW_OUTLINE_S`].
///
/// A gizmo rather than a spawned marker, for `draw_edge_faults`'s reason: it is derived from a
/// resource that is already there, so there is nothing to keep in step and nothing to clean up when
/// the ring comes down.
fn draw_the_follow_outline(
    following: Res<Following>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut gizmos: Gizmos,
) {
    // **A proposal is drawn in the proposal ink** (AF-05, #361): `SUGGEST` is what this editor already
    // paints what a model suggests, so a preview reads as a proposal everywhere it appears.
    let ink = match following.shown_manner() {
        Manner::Applied => crate::chrome::ink().accent,
        Manner::Preview => crate::chrome::ink().suggest,
    };
    if following.outline.is_empty() && following.outline_box.is_none() {
        return;
    }
    // **A proposal's ring is its footprint**, drawn in the proposal ink with nothing to resolve.
    if let Some(rect) = following.outline_box {
        let centre = Vec3::new((rect[0] + rect[2]) * 0.5, 0.0, (rect[1] + rect[3]) * 0.5);
        let size = Vec2::new((rect[2] - rect[0]).abs(), (rect[3] - rect[1]).abs());
        gizmos.rect(
            Isometry3d::new(
                centre + Vec3::Y * OUTLINE_LIFT_M,
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            size.max(Vec2::splat(OUTLINE_MIN_M)),
            ink,
        );
    }
    let (Some(project), Some(open)) = (project.as_deref(), open.as_deref()) else {
        return;
    };
    for id in &following.outline {
        let Some(index) = open.map.placements.iter().position(|p| &p.id == id) else {
            continue;
        };
        // **The piece's own drawn box, measured the way the frame measured it**, so the ring and the
        // frame cannot disagree about where the change is. **A piece with no measurement is skipped**,
        // as an unknown id is: a ring drawn at the row's origin and a half metre square would point at
        // a place the editor does not know the piece is, which is worse than no ring.
        let Some((centre, size)) = crate::editor::placement_bounds(project, open, index)
            .map(|(centre, size)| (centre, Vec2::new(size.x, size.z)))
        else {
            continue;
        };
        gizmos.rect(
            Isometry3d::new(
                centre + Vec3::Y * OUTLINE_LIFT_M,
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            size.max(Vec2::splat(OUTLINE_MIN_M)),
            ink,
        );
    }
}

/// **Keep the one Night Shift cue equal to what the editor holds** (AF-04, #360; NS-15, #723).
///
/// **Four states in priority order**, because a chip that said all of them at once would spend the
/// attention a peripheral mark is given three times: a question the person must answer, a write the
/// pause turned away, a view the Night Shift changed and has not given back (UX-13, #742), then what
/// changed. Compared before writing, which is the whole reason this is a resource: a cue rewritten
/// every frame dirties whatever draws it.
#[allow(clippy::too_many_arguments)]
fn follow_the_chip(
    following: Res<Following>,
    notes: Option<Res<crate::notes_view::NotesView>>,
    held: Option<Res<crate::present::HeldHandBack>>,
    pause: Option<Res<crate::night_shift::AgentPause>>,
    refused: Option<Res<crate::night_shift::PauseRefusals>>,
    hidden: Res<HiddenRefusal>,
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    looked: Option<Res<crate::looked::Looked>>,
    mut unseen_cache: Option<ResMut<crate::agent_view::UnseenCache>>,
    shown: Option<Res<ShownChange>>,
    // **The view the Night Shift changed and has not given back** (UX-13, #742), and how far the person
    // has put that news away.
    leases: Option<Res<crate::view_lease::ViewLeases>>,
    away: Option<Res<crate::view_lease::PutAwayView>>,
    mut chip: ResMut<LookChip>,
) {
    // **What the log holds after the watermark**, read once here and used below: the Changed state is
    // the only reader, and an editor with no project (a closing frame, a test's harness) counts nothing.
    //
    // **Read through the cache** (NS-16, #724): this runs every frame and the log changes rarely, so the
    // tail is read only when the file or the cursor moved.
    let unseen = match (project.as_deref(), looked.as_deref(), unseen_cache.as_deref_mut()) {
        (Some(project), Some(looked), Some(cache)) => {
            let unseen = cache.current(&project.root, looked.seq(), open.as_deref());
            Some((unseen.changes.len(), unseen.complete))
        }
        _ => None,
    };
    // **Asks first**: a note's standing question, else a hand-back held for the person's gesture.
    if let Some((id, question)) = notes.as_deref().and_then(the_note_asking) {
        let want = LookChip::asking(Ask::Note(id), &question);
        if *chip != want {
            *chip = want;
        }
        return;
    }
    // **The words are the person's question**, which is the hand-back's title: the body is a
    // paragraph and the cue is a mark in the corner of the art.
    if let Some(ask) = held.as_deref().and_then(|held| held.0.as_ref()) {
        let want = LookChip::asking(Ask::HandBack, &ask.title);
        if *chip != want {
            *chip = want;
        }
        return;
    }
    // **Refused second**: only while the pause is on, and only past the serial the person hid. The
    // serial is `refusals`, which only grows, so a later pause begins its count again without ever
    // reaching a number the person has already put away (`Hide` at 2, pause off, pause on, one
    // refusal must show).
    let serial = refused.as_deref().map_or(0, |r| r.refusals);
    if pause.as_deref().is_some_and(|p| p.0) && serial > hidden.serial {
        let want = LookChip::refusing(refused.as_deref().map_or(0, crate::night_shift::PauseRefusals::count));
        if *chip != want {
            *chip = want;
        }
        return;
    }
    // **A view the Night Shift changed comes next** (UX-13, #742): above a change, because a change to
    // the map is in the log and `Cmd+Z` takes it back while a hidden surface or a section plane is in
    // neither. Below a refusal and a question, which are the person being blocked rather than told.
    // The serial is the store's, which only grows, so a change leased after a Hide is always above it.
    if let Some(leases) = leases.as_deref()
        && !leases.is_empty()
        && leases.serial() > away.as_deref().map_or(0, |away| away.serial)
    {
        let want = LookChip::of_view(leases);
        if *chip != want {
            *chip = want;
        }
        return;
    }
    // **Changed last, and its count comes from the log** (NS-16, #724): the queue is cleared by a
    // gesture, so it cannot say how much the person has missed. The watermark is what survives the
    // gesture, and the log is what the changes are in.
    // **A count of none is not a count**: with the watermark level with the log, the words are the
    // queue's own (a change the follow has not shown yet), and with both empty the cue says nothing.
    // **A step's own name comes first** (NS-16, #724): a press that landed on a change with nothing on
    // the map said what it was, and that is what the person must read before the count that is left.
    if let Some(words) = shown.as_deref().and_then(ShownChange::words) {
        let want = LookChip::of_change(words);
        if *chip != want {
            *chip = want;
        }
        return;
    }
    let want = match unseen.as_ref().filter(|(count, _)| *count > 0) {
        Some((count, complete)) => LookChip::since(*count, !*complete),
        None => LookChip::of(&following),
    };
    if *chip != want {
        *chip = want;
    }
}

/// **The oldest note whose question stands**, with that question: the note the person has to answer
/// before the Night Shift can go on. A kept note is archived and asks nothing.
fn the_note_asking(view: &crate::notes_view::NotesView) -> Option<(String, String)> {
    view.notes()
        .notes
        .iter()
        .filter(|n| !matches!(n.state, blueprint_model::notes::State::Kept { .. }))
        // **A blank question is no question**: its Answer would open a card with nothing to read.
        .find_map(|n| n.pending_question().filter(|q| !q.trim().is_empty()).map(|q| (n.id.clone(), q.to_owned())))
}

/// **The Asks state's Answer** (NS-15, #723): open the asking note's card through #708's own open-card
/// path, or — for a hand-back held for the person's gesture — ask it now, through the one function that
/// asks a held hand-back.
///
/// **A press is the person asking**, so it does not wait on the gesture clock the hold exists for.
pub fn answer_the_cue(
    activate: On<bevy_gooey::Activate>,
    buttons: Query<(), With<AnswerButton>>,
    mut commands: Commands,
) {
    if !buttons.contains(activate.entity) {
        return;
    }
    commands.queue(|world: &mut World| {
        let Some(ask) = world.get_resource::<LookChip>().and_then(|chip| chip.ask.clone()) else { return };
        match ask {
            Ask::Note(id) => {
                if let Some(mut cards) = world.get_resource_mut::<crate::note_card::NoteCards>() {
                    cards.open(&id);
                }
            }
            Ask::HandBack => {
                crate::present::ask_the_held_hand_back(world);
            }
        }
    });
}

/// **The Refused state's Resume writes** (NS-15, #723): the person's own switch, through the same value
/// the View row's tick writes. **It is not a registered command**, so no agent can reach it.
pub fn resume_writes(activate: On<bevy_gooey::Activate>, buttons: Query<(), With<ResumeWritesButton>>, pause: Option<ResMut<crate::night_shift::AgentPause>>) {
    if !buttons.contains(activate.entity) {
        return;
    }
    if let Some(mut pause) = pause
        && pause.0
    {
        pause.0 = false;
    }
}

/// **The Refused state's Hide** (NS-15, #723): the cue stays away until the next refusal, which is the
/// count the person hid plus one. A timer is deliberately not used: a refusal is the news.
pub fn hide_the_refusal(activate: On<bevy_gooey::Activate>, buttons: Query<(), With<HideRefusalButton>>, refused: Option<Res<crate::night_shift::PauseRefusals>>, mut hidden: ResMut<HiddenRefusal>) {
    if !buttons.contains(activate.entity) {
        return;
    }
    let at = refused.as_deref().map_or(0, |r| r.refusals);
    if hidden.serial != at {
        hidden.serial = at;
    }
}

/// The view's id: `src/views/follow.yaml`.
pub const VIEW: &str = "follow";

/// `looking at what {agent} changed`, the status line a Look leaves.
const LOOKING: Word = Word("follow.looking(agent)");
/// `an agent framed {what} once the view was free`, the status line an agent's frame leaves.
const FRAMED: Word = Word("follow.framed(what)");
/// The cue's four buttons.
const LOOK: Word = Word("follow.look");
const ANSWER: Word = Word("follow.answer");
const RESUME_WRITES: Word = Word("follow.resume_writes");
const PUT_BACK: Word = Word("follow.put_back");
const HIDE: Word = Word("follow.hide");

/// **What the cue's view reads** (AF-04, #360; NS-15, #723): whether the cue has something to say about an open map, and which of its four states it
/// is in, so the view shows that state's words and buttons.
///
/// **One state at a time, and its own word leads** (NS-15, #723): the Changed state's words are today's with a Look button, Asks leads `Asks:` with an
/// Answer, and Refused leads `Refused:` with Resume writes and Hide. **Each state carries its own class** (`night-cue-changed`, `night-cue-asks`,
/// `night-cue-refused`, `night-cue-view-changed`) and a heavier frame for the three that need the person, so the states are told apart by shape
/// and weight and never by colour alone (Pu et al. 2025, `10.1145/3706598.3713357`). **Nothing animates**: motion is the expensive part of a peripheral
/// display (Maglio and Campbell 2000, `10.1145/332040.332438`), and a cue that appears and stays still is read without being watched (Findlater et al.
/// 2009, `10.1145/1518701.1518956`).
fn follow_chip(chip: Res<LookChip>, open: Option<Res<OpenMap>>) -> serde_json::Value {
    let (Some(sentence), Some(_)) = (chip.sentence.as_deref(), open.as_deref()) else {
        return serde_json::json!({ "shown": false, "cue": "changed", "sentence": "", "is_changed": false, "is_asks": false, "is_refused": false, "is_view_changed": false });
    };
    let cue = match chip.cue {
        Cue::Changed => "changed",
        Cue::Asks => "asks",
        Cue::Refused => "refused",
        Cue::ViewChanged => "view_changed",
    };
    serde_json::json!({
        "shown": true,
        "cue": cue,
        "sentence": sentence,
        "is_changed": chip.cue == Cue::Changed,
        "is_asks": chip.cue == Cue::Asks,
        "is_refused": chip.cue == Cue::Refused,
        "is_view_changed": chip.cue == Cue::ViewChanged,
    })
}

/// Asks for the cue's mount once the editor is entered; [`mount_the_look_chip`] spawns it after the views are read.
#[derive(Resource)]
struct MountLookChip;

fn ask_for_the_look_chip(mut commands: Commands) {
    commands.insert_resource(MountLookChip);
}

/// **Mount the cue's view over the window**, the frame after the editor is entered. The cue is spawned while it has something to say and taken
/// down when it does not (the view's `when`), so a cue that exists only while it speaks cannot be counted when it does not (the first version kept
/// it hidden, carrying a `Text` and a `Button` for the whole session, which the protected tests that count buttons and words fell into).
fn mount_the_look_chip(mut commands: Commands, pending: Option<Res<MountLookChip>>) {
    if pending.is_none() {
        return;
    }
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, crate::view_widgets::overlays::mount(), Name::new("look chip"), DespawnOnExit(crate::screen::Screen::Editor)));
    commands.remove_resource::<MountLookChip>();
}

/// **Place the cue at the viewport's corner, from this frame's layout**, not from the one it was born in: a window resize, a dock drag or a theme
/// change moves the viewport, and a cue pinned to where it used to be would name the change from the wrong corner of the map.
///
/// **Where the viewport is, when the frame knows.** A headless editor has no `ViewportSlot` — it has no window — and a cue that could not exist there
/// would be a cue no test could find. The position is the layout's when it is known and the corner when it is not; what the cue *says* is
/// independent of both.
fn place_the_look_chip(
    // **Where the map is drawn**, from the node the camera renders into — the same rect `view::drive` asks of a wheel, read the other way round.
    viewport: Option<Single<(&ComputedNode, &UiGlobalTransform), With<crate::chrome::ViewportSlot>>>,
    mut nodes: Query<&mut bevy_gooey::PlacedAt, With<LookChipNode>>,
) {
    let home = viewport.as_ref().map_or(Vec2::splat(CHIP_INSET), |viewport| {
        let (node, transform) = (viewport.0, viewport.1);
        let at = (transform.translation - node.size() * 0.5) * node.inverse_scale_factor;
        Vec2::new(at.x + CHIP_INSET, at.y + CHIP_INSET)
    });
    let (left, top) = (Val::Px(home.x), Val::Px(home.y));
    for mut style in &mut nodes {
        if style.0.left != left {
            style.0.left = left;
        }
        if style.0.top != top {
            style.0.top = top;
        }
    }
}

/// **The cue's state class**, which the sheet styles by border weight and which a state is told apart by besides its colour: `night-cue-<state>`.
///
/// A host class and not the view's `class_by`: a view may use only `chrome-*` and its own area's `follow-*` classes, and this name is the one the sheet and
/// `the_cue_leads_with_its_state_and_carries_its_own_class` already know. The class is written from the state the view's `follow_cue_state` mark gave the node.
fn class_the_cue(mut cues: Query<(&CueState, &mut bevy_gooey::StyleClass)>) {
    for (state, mut class) in &mut cues {
        let want = match state.0 {
            Cue::Changed => "night-cue-changed",
            Cue::Asks => "night-cue-asks",
            Cue::Refused => "night-cue-refused",
            Cue::ViewChanged => "night-cue-view-changed",
        };
        if class.0.iter().any(|c| c == want) && class.0.iter().filter(|c| c.starts_with(CUE_CLASS_PREFIX)).count() == 1 {
            continue;
        }
        class.0.retain(|c| !c.starts_with(CUE_CLASS_PREFIX));
        class.0.push(want.to_owned());
    }
}

/// What every state class of the cue starts with.
const CUE_CLASS_PREFIX: &str = "night-cue-";

/// **Which state the drawn cue is in**, so a change of state rebuilds the buttons it carries.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct CueState(pub Cue);

/// **How far in from the viewport's top-left corner the cue stands**, logical px. Public because the anchor is a
/// fact about the shell a reader checks — `tests/the_shell_keeps_its_floors_at_every_window.rs` holds the cue's
/// corner inside the window at every size (NS-25, #727).
pub const CHIP_INSET: f32 = 12.0;

/// **The map-space box a frame resolved to**, so two follows can be told apart by where they go
/// rather than by which request raised them.
fn framed_rect(settled: &crate::editor::Framing) -> [f32; 4] {
    let half = settled.size * 0.5;
    [
        settled.centre.x - half.x,
        settled.centre.z - half.z,
        settled.centre.x + half.x,
        settled.centre.z + half.z,
    ]
}

/// **Whether two boxes are the same place**, to the metre a map is authored in.
///
/// A preview and its apply are resolved from the same parameters through the same
/// `ops::preview_shows`, so the two boxes are the same numbers; the tolerance is for float rounding in
/// `resolve_frame` (a margin is a multiplication) and nothing else.
fn same_box(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() <= SAME_BOX_M)
}

/// **How far apart two boxes may be and still be one place**, metres.
const SAME_BOX_M: f32 = 1e-2;

/// **How far above the piece's centre the ring is drawn**, metres: enough to clear a flat piece's
/// surface, so the line is not buried inside the mesh it surrounds.
const OUTLINE_LIFT_M: f32 = 0.02;

/// **The smallest ring drawn**, metres. A piece too small to measure still reads as a mark rather
/// than as a few pixels of line.
const OUTLINE_MIN_M: f32 = 0.5;
