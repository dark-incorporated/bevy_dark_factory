//! **A note's pill at its anchor, and the card that opens there** (#708, NS-12).
//!
//! The Inspector's NOTES section is the *index* of an open map's notes; the note itself is a thing at
//! a place on the map. Until this module the map-side mark was a gizmo rectangle that did nothing, so
//! a Night Shift waiting on a question was seen only in that panel — and Zen mode folds the dock the
//! panel lives in, which is exactly the state a person is in when they want the picture.
//!
//! So: **one pill per note, at the note's own anchor**, carrying a glyph for the state (draft, sent,
//! held, asking, done), and **one card**, a `bevy_gooey` popover anchored to that pill, holding the
//! note's text, the agent's assumptions, the question with Yes and No, the before and after, and the
//! actions that stand for that state (Keep and Undo this note on a done note, Stop on a held one).
//!
//! **One door per action.** Every button on the card is an editor [`NoteLeaseButton`], so a press here
//! and a press on the same word in the Inspector's row dispatch the same operation through
//! `crate::editor::on_notes_click` — and an agent's `apply` is the third door, unchanged.
//!
//! **Not a toast, and not a modal.** The card is gooey's non-modal popover: it takes no focus of its
//! own, a press outside closes it, and the viewport underneath is live. A pill is a 24 px target
//! (WCAG 2.2 SC 2.5.8) and carries [`bevy_gooey::FocusRegion::navigate`], so `F6` reaches it and `Tab`
//! walks into the card's buttons.
//!
//! **Zen keeps both**, because neither is a member of `crate::shell_view`'s `ZenParts`: the pill is a
//! child of the viewport slot, which is the one thing Zen leaves.
//!
//! # The dwell card: which piece the verbs will move, and their keys (#740, UX-11)
//!
//! The same popover component carries a second card, one that is nobody's note: after the pointer rests
//! on a piece for [`DWELL_MS`], a card under the piece's own box names it, its place in the stack
//! (`editor::stack_under`, the list `H` walks) and the verb keys. It exists because the piece `R`, `T`,
//! `Y` and `U` act on was named only in the Inspector's UNDER CURSOR row — which Zen folds — and a
//! person over a stack of three could not see which one the next keypress turns.
//!
//! **Anchored to the box, never to the pointer.** An overlay that followed the mouse would be a second
//! thing to read while the hand moves; a box's card stays where the piece is. That is `popover`'s own
//! rule on the note path, reused rather than re-derived: the anchor is a [`DwellAnchor`], a
//! `bevy_gooey::placed` node whose `PlacedAt` and `Sizing` carry the piece's projected box, and the
//! card is its `Placement::Below` child.
//!
//! **A transient, spawned on demand and taken down the frame the pointer moves**, not a hidden card
//! kept around — `follow.rs`'s reveal-on-demand pattern, and the reason the cache below compares the
//! whole card body rather than only its visibility. It takes no pointer and no focus (`popover`, not
//! `popover_modal`), and it is drawn in Work as in Look, being a child of the viewport slot like a pill.
//!
//! Sources: Grossman & Fitzmaurice 2010, [10.1145/1753326.1753552](https://doi.org/10.1145/1753326.1753552)
//! — *"ToolClips fade in when the cursor dwells over an associated visual user interface component for
//! 400ms, providing a low transaction cost"*; Coppers et al. 2019,
//! [10.1145/3331162](https://doi.org/10.1145/3331162) — showing what a widget will do before the click
//! made participants click significantly less often to finish; Kristensson & Zhai 2007,
//! [10.1145/1240624.1240797](https://doi.org/10.1145/1240624.1240797) — *"For unfamiliar commands,
//! preview dramatically reduced error rate"*.
//!
//! Research: Cao et al. 2025 (Jelly), [10.1145/3706598.3713285](https://doi.org/10.1145/3706598.3713285)
//! — *"Clicking on an item opens a popup card … We choose the popup as a default form of revealing the
//! details for in-situ inspection."* Dang et al. 2023 (Choice Over Control),
//! [10.1145/3544548.3580969](https://doi.org/10.1145/3544548.3580969) — recognition over recall: the
//! question and its answer are offered where the person is already looking.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::ui::UiScale;
use blueprint_model::notes::{Notes, State};

use crate::editor::{NoteLeaseButton, REVIEW_THUMBNAIL_PX};
use crate::editor::stack_under;
use crate::keys::{self, Action};
use crate::notes_view::NotesView;
use crate::project::{OpenMap, Project};
use crate::view::MainCamera;

/// **The smallest a pill may be**, logical pixels: WCAG 2.2 SC 2.5.8's 24 px target.
const PILL_PX: f32 = 24.0;

/// How far above the note's ground the pill stands, metres: clear of a flat piece's top face.
const PILL_LIFT_M: f32 = 0.25;

/// **The gap between two pills that share one place**, logical pixels: WCAG 2.5.8's 24 px circle
/// around a target may not touch another target, and a pill is [`PILL_PX`] wide, so any gap above zero
/// keeps two circles apart. Two pixels is the smallest the layout cannot round away.
const PILL_GAP_PX: f32 = 2.0;

/// **The glyph a state wears on its pill.** One character, so the pill is a target and not a label;
/// the words are the card's and the pill's accessible name.
const DRAFT_GLYPH: &str = "D";
const SENT_GLYPH: &str = "O";
const HELD_GLYPH: &str = "C";
const ASKING_GLYPH: &str = "?";
const DONE_GLYPH: &str = "R";

/// **A note's pill on the map.** The node is the host a [`bevy_gooey::placed`] box is written into each
/// frame by `place_note_markers`; the button that takes the press is its child.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct NotePill {
    pub id: String,
}

/// The button inside a pill: the press that opens and closes the note's card.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct NotePillButton {
    pub id: String,
}

/// **How long a still pointer owes a piece before its card stands**, milliseconds.
///
/// 400 ms, and the number is ToolClips': *"ToolClips fade in when the cursor dwells over an associated
/// visual user interface component for 400ms, providing a low transaction cost"* — Grossman &
/// Fitzmaurice 2010, [10.1145/1753326.1753552](https://doi.org/10.1145/1753326.1753552). Long enough
/// that a pointer crossing the map pays nothing, short enough that a hand that has stopped reads the
/// card without waiting for it.
///
/// **Counted on the editor's own clock**, `Time<Virtual>`, not the wall clock: a test gives the dwell
/// as frames, and a paused or slowed editor does not owe a card it has not spent the time for — the
/// same rule `autosave::tick` holds its countdown to.
pub const DWELL_MS: u32 = 400;

/// **The box the dwell card hangs from**: a [`bevy_gooey::placed`] node whose `PlacedAt` is written
/// from the piece's own projected box, so the card that is its child is anchored to the piece and not
/// to the pointer. One stands while a card is up, and it is a marker a reader (and a test) finds.
#[derive(Component)]
pub struct DwellAnchor;

/// **The card that names the piece the verbs will move**, after the dwell (#740). Its body is rebuilt
/// from the placement, so the words a reader sees are the ones the resolver would act on.
#[derive(Component)]
pub struct DwellCard;

/// **A note's card** — gooey's popover, a child of the note's pill. Its `.0` is the note it is about.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct NoteCard(pub String);

/// The node drawing the note's standing question, so a reader (and a test) finds the words where the
/// person sees them.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct NoteQuestion(pub String);

/// **Which note's card is open, and which the person shut.** A note that has asked a question and whose
/// card nobody has closed is open without being asked for: an agent's question is a thing to answer,
/// and Zen is where a person looks.
#[derive(Resource, Default, Debug)]
pub struct NoteCards {
    /// The note whose card the person opened, or `None` for "the rules decide".
    open: Option<String>,
    /// The question each note's card was closed over. A card shut on one question stays shut until the
    /// agent asks a different one — answering it, or asking again, is news.
    closed: std::collections::BTreeMap<String, String>,
}

impl NoteCards {
    /// **The note whose card is open.** The person's own choice first; otherwise the first note whose
    /// question stands and whose card nobody shut over exactly that question. Oldest note first, so a
    /// settled map opens the same card every time.
    pub fn open_of(&self, notes: &Notes) -> Option<String> {
        if let Some(id) = &self.open
            && notes.get(id).is_some()
        {
            return Some(id.clone());
        }
        notes
            .notes
            .iter()
            .filter(|n| !matches!(n.state, State::Kept { .. }))
            .find(|n| match n.pending_question() {
                Some(question) => self.closed.get(&n.id) != Some(&question.to_owned()),
                None => false,
            })
            .map(|n| n.id.clone())
    }

    /// The person opened `id`'s card: that is the one open, and a shut card of its own is forgotten.
    pub fn open(&mut self, id: &str) {
        self.open = Some(id.to_owned());
        self.closed.remove(id);
    }

    /// The person closed `id`'s card with `question` standing on it.
    pub fn close(&mut self, id: &str, question: Option<&str>) {
        if self.open.as_deref() == Some(id) {
            self.open = None;
        }
        match question {
            Some(question) => {
                self.closed.insert(id.to_owned(), question.to_owned());
            }
            None => {
                self.closed.remove(id);
            }
        }
    }

    /// Pressing the pill of the note already open shuts it; any other note opens.
    pub fn toggle(&mut self, id: &str, notes: &Notes) {
        if self.open_of(notes).as_deref() == Some(id) {
            self.close(id, notes.get(id).and_then(|n| n.pending_question()));
        } else {
            self.open(id);
        }
    }
}

pub struct NoteCardPlugin;

impl Plugin for NoteCardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NoteCards>()
            .init_resource::<Dwell>()
            .add_systems(
                Update,
                (
                    // **After the view that holds the notes** (UX-12, #741): `sync_notes_view` reads the notes
                    // file, and without an order the pill's sync could run first and see the notes of the render
                    // before — a pill that arrives one render after its note, which is the latency
                    // `every_transient_overlay_appears_in_the_first_frame_after_its_cause` bounds.
                    sync_note_cards.after(crate::notes_view::sync_notes_view),
                    place_note_markers,
                    // **After the notes' own sync, so the two popovers are built in one frame** — and
                    // last, because the dwell card is the overlay that changes every time the pointer
                    // moves and the pills do not.
                    sync_the_dwell_card.after(place_note_markers),
                )
                    .chain()
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            .add_observer(on_a_pill_press)
            .add_observer(on_a_card_closed);
    }
}

/// **How long the pointer has rested, and on what** — the dwell card's own clock (#740).
///
/// Written by `editor::sense_under_cursor`, the system that already asks the resolver which piece the
/// verbs mean: a card that picked for itself could name a piece `R` does not turn.
///
/// A resource because it is *this map's* pointer over *this map's* piece, so a door change resets it
/// (`screen::OWNERSHIP`), and because it outlives the frame it is written on.
#[derive(Resource, Default, Debug)]
pub struct Dwell {
    /// **Where the pointer came to rest, and the editor's own second it did** — `None` while it moves.
    /// The pointer's position is part of the key on purpose: the issue's rule is that the card *hides
    /// when the pointer moves*, so any movement starts the dwell again.
    rest: Option<(Vec2, f64)>,
    /// **The resolver's answer once the dwell is paid**: the placement, its place in the stack
    /// (1-based) and the stack's size. `None` before the dwell, and whenever a card must not stand.
    subject: Option<(String, usize, usize)>,
}

impl Dwell {
    /// **What the card is about**: the placement's id, its place in the stack, and the stack's size —
    /// or `None` when no card should stand.
    pub fn paid(&self) -> Option<(&str, usize, usize)> {
        self.subject.as_ref().map(|(id, place, of)| (id.as_str(), *place, *of))
    }

    /// **Read one frame of the pointer**, and decide whether the card is owed, and about what.
    ///
    /// The ways a card goes, each the issue's own rule rather than a second one:
    ///
    /// - **The pointer moved.** Any card naming the old piece names a piece nobody is pointing at, so
    ///   the dwell starts over where the hand is now.
    /// - **A gesture started** (a pointer button went down): the person is placing, dragging or
    ///   removing, and a card over the map is a second thing to read while the hand is busy.
    /// - **The pointer is on a panel, or off the map**: there is no piece under it to name.
    /// - **Nothing is under it**, or the piece the resolver names has gone: no subject, no card.
    ///
    /// Otherwise the card stands once the pointer has rested for [`DWELL_MS`], and it names **what the
    /// resolver answers now** — so a piece `H` steps to while the hand is still is the piece the card
    /// names, at once: the card is the answer to "which one will `R` turn", and `H` is how a person
    /// asks it. Re-dwelling there would hide the answer at the moment it was asked for.
    ///
    /// **[`DWELL_MS`] is the editor's own clock's**, not the wall clock's: `time.elapsed_secs_f64()` is
    /// the frames the editor stepped, so a test gives the dwell as frames and a paused editor owes
    /// nothing.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn follow(
        &mut self,
        pointer: crate::view::Pointer,
        on_ui: bool,
        gesture: bool,
        target: Option<usize>,
        project: &Project,
        open: &OpenMap,
        time: &Time,
    ) {
        let now = time.elapsed_secs_f64();
        // **A pointer on a panel, with no pointer at all, or a hand in the middle of a gesture** has no
        // piece to name.
        let Some(at) = pointer.0.filter(|_| !on_ui && !gesture) else {
            self.clear();
            return;
        };
        // **It moved**: the dwell starts from here, and no card stands until it rests again.
        let Some(rested) = (match self.rest {
            Some((was, since)) if was == at => Some(since),
            _ => {
                self.subject = None;
                self.rest = Some((at, now));
                None
            }
        }) else {
            return;
        };
        // **The answer `editor::sense_under_cursor` already has** — the resolver's pick, through the
        // caller's own `TargetLock`, so a locked target (`H`) is the one the card names and the one `R`
        // turns. The card never picks for itself.
        let Some(index) = target else {
            self.subject = None;
            return;
        };
        let Some(piece) = open.map.placements.get(index) else {
            self.subject = None;
            return;
        };
        // **Its place in the stack, from the one walk `H` uses** (#740): the card says "2 of 3" only if
        // `H`'s own list says the same three, and it names the piece `R` will turn only if it reads that
        // piece from that list.
        let stack = stack_under(project, open, piece.at);
        let Some(place) = stack.iter().position(|i| *i == index) else {
            self.subject = None;
            return;
        };
        self.subject = (now - rested >= f64::from(DWELL_MS) / 1000.0)
            .then(|| (piece.id.clone(), place + 1, stack.len()));
    }

    /// **No card stands**: the pointer left, or nothing is under it.
    fn clear(&mut self) {
        self.rest = None;
        self.subject = None;
    }
}

/// What the pills and the open card were built from, so a settled frame costs one comparison.
///
/// **The viewport entity is part of it** (#708 review): the pills are children of `Frame::viewport`,
/// and `Frame` is the one resource a workspace switch despawns rather than resets (`screen.rs`), so
/// every switch builds a new frame and a new viewport. A cache naming only the notes would answer
/// "already built" for a viewport whose pills were taken down with the old frame — the Night Shift's
/// question unseen after a switch, the defect the pill exists to fix.
type Shown = (Vec<PillKey>, Option<(String, CardKey)>, Entity);

/// One pill's whole appearance: the note, and what its glyph says.
type PillKey = (String, &'static str);

/// One card's whole body. Rebuilt rather than patched, because every line of it is the note's.
///
/// The last row is **what the note does not reach yet** (#713): the pieces a fence refusal named
/// outside it, which the Widen button adds as change anchors. Empty when nothing stands outside.
///
/// The tuple's last item is **what the claim said it would touch, and what the resolve measured**
/// (#714, NS-19): the declared write set, the statements, and — once the work is done — the pieces the
/// turn touched that were not declared. Empty for a note nobody declared anything on.
type CardKey = (&'static str, String, Option<String>, Vec<String>, Vec<String>, Vec<String>, DeclarationKey, Vec<String>);

/// **The words on a candidate's button** (UX-14, #745): its number, its label and what the trial found
/// it changes, so the person chooses between results and not between descriptions.
fn candidate_lines(note: &blueprint_model::notes::Note) -> Vec<String> {
    note.pending_candidates()
        .iter()
        .enumerate()
        .map(|(at, c)| {
            let result = match c.pieces {
                0 => c.operations.iter().map(|o| o.operation.as_str()).collect::<Vec<_>>().join(" + "),
                1 => "1 piece".to_owned(),
                n => format!("{n} pieces"),
            };
            format!("{}. {} ({result})", at + 1, c.label)
        })
        .collect()
}

/// **Candidate zero**: the map as it stands is always one of the answers (UX-14, #745). BlenderAlchemy
/// found that removing the ability to revert a hypothesis made the result diverge from the text
/// description over several edits (Huang et al. 2024, 10.48550/arXiv.2404.17672).
const LEAVE_AS_IS_LABEL: &str = "Leave as is";

/// A note's declaration as the card draws it: the claim's own line, the measurement's line, and each
/// statement on a row of its own.
type DeclarationKey = (Option<String>, Option<String>, Vec<String>);

/// **The two lines a declaration puts on the card** (#714, NS-19), or none for a note that declared
/// nothing.
///
/// **Before the first write** the card says what the turn means to touch, which is the feedforward Yen
/// et al. measured: *"After viewing the interpretation, participants pressed the 'Commit' button 32.4%
/// more frequently in the third stage compared to that in the second."*
/// (10.1145/3706598.3713822). **After the resolve** it says what it actually touched that it had not
/// said, which is the same account closed. A declaration with no write set and no statement draws
/// nothing: an empty promise would read as a promise kept.
fn declaration_lines(note: &blueprint_model::notes::Note) -> DeclarationKey {
    let Some(declaration) = note.declaration() else {
        return (None, None, Vec::new());
    };
    if declaration.is_empty() {
        return (None, None, Vec::new());
    }
    // **The line is the write set and the count**; each statement is drawn on its own row below it, in
    // the agent's words and unwrapped by a count (#714 review, item 3).
    let said = format!("to {}", declaration.said());
    // **The measurement is only there once the turn is over**, and only says something when there is
    // something to say: a turn that touched exactly what it declared draws no second line, because that
    // is the ordinary case and a line saying "nothing" on every note is noise a person learns to skip.
    let measured = (!declaration.touched.is_empty()).then(|| match declaration.undeclared.len() {
        0 => format!("touched {} as declared", declaration.touched.len()),
        n => format!("touched {} not declared: {}", n, declaration.undeclared.join(", ")),
    });
    (Some(said), measured, declaration.statements)
}

fn glyph(note: &blueprint_model::notes::Note) -> &'static str {
    match &note.state {
        State::Draft => DRAFT_GLYPH,
        State::Open => SENT_GLYPH,
        State::Claimed { .. } => match note.pending_question() {
            Some(_) => ASKING_GLYPH,
            None => HELD_GLYPH,
        },
        State::Resolved { .. } | State::Kept { .. } => DONE_GLYPH,
    }
}

/// **Where a note stands, in the map's own metres**: the centre of the ground it was drawn on, else the
/// pieces and cells it names. `None` for a note that names only things with no place on this map.
pub fn anchor_point(note: &blueprint_model::notes::Note, map: &blueprint_model::map::Map) -> Option<(f32, f32)> {
    if let Some(site) = &note.site {
        let (x0, z0, x1, z1) = site.world;
        return Some(((x0 + x1) * 0.5, (z0 + z1) * 0.5));
    }
    let tile = blueprint_model::grid::TILE;
    let mut seen: Option<[f32; 4]> = None;
    for anchor in note.change_anchors().chain(note.like_anchors()) {
        let rect: Option<[f32; 4]> = match &anchor.subject {
            blueprint_model::notes::Subject::Placement(id) => {
                // **One stale anchor does not lose the note** (#708 review): a piece the map no longer
                // has is skipped — the note is still about the ground its other anchors name, and the
                // map's own `Notes::dangling` reports the id. A `?` here hid the pill of a note whose
                // one anchor outlived its piece, which is exactly when the person needs to see it.
                let Some(placed) = map.placements.iter().find(|p| &p.id == id) else { continue };
                Some([placed.at.0 - tile * 0.5, placed.at.1 - tile * 0.5, placed.at.0 + tile * 0.5, placed.at.1 + tile * 0.5])
            }
            other => other.rect(),
        };
        if let Some(rect) = rect {
            seen = Some(seen.map_or(rect, |r: [f32; 4]| [r[0].min(rect[0]), r[1].min(rect[1]), r[2].max(rect[2]), r[3].max(rect[3])]));
        }
    }
    seen.map(|r: [f32; 4]| ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5))
}

/// **The pieces a fence refusal named outside this note** (#713), in the order the editor recorded
/// them, so the card can say *Widen to N things* and a press can add exactly those.
///
/// **Where the list comes from.** A fence refusal is the editor's own sentence about a write it tried in
/// a scratch copy and threw away ([`crate::ops_notes::fence_refusal`]), so the pieces are not guessed
/// here from a rectangle: they are what the last refused write touched and the note does not reach.
/// Read from [`crate::editor::EditorState::widening`], which the apply door fills.
fn outside_pieces(note: &blueprint_model::notes::Note, widening: &crate::editor::NoteWidening) -> Vec<String> {
    widening.of(&note.id).to_vec()
}

/// **Build the pills and the open card, and take down what no longer stands.**
///
/// One pill per note the file holds, so a done note can still be read and kept from the map side, and a
/// card only for the note [`NoteCards::open_of`] names.
#[allow(clippy::too_many_arguments)]
fn sync_note_cards(
    mut commands: Commands,
    view: Res<NotesView>,
    state: Option<Res<crate::editor::EditorState>>,
    frame: Option<Res<crate::chrome::Frame>>,
    cards: Res<NoteCards>,
    pills: Query<(Entity, &NotePill)>,
    mut images: ResMut<Assets<Image>>,
    mut shown: Local<Option<Shown>>,
) {
    let Some(frame) = frame else { return };
    let notes = view.notes();
    let open_id = cards.open_of(notes);
    let want: Shown = (
        // **A done note keeps its pill and card until the person keeps or removes it** (#708): `Kept`
        // is archived and gone, but `Resolved` is the review the card exists for — Keep and Undo this
        // note live on it, so a filter on "stands" hid exactly the two buttons the Proposal names.
        notes.notes.iter().filter(|n| !matches!(n.state, State::Kept { .. })).map(|n| (n.id.clone(), glyph(n))).collect(),
        open_id.as_ref().and_then(|id| notes.get(id)).map(|n| {
            let (assumptions, captures) = match &n.state {
                State::Resolved { assumptions, captures, .. } | State::Kept { assumptions, captures, .. } => {
                    (assumptions.clone(), captures.clone())
                }
                _ => (Vec::new(), Vec::new()),
            };
            let outside = state.as_deref().map_or_else(Vec::new, |s| outside_pieces(n, &s.widening));
            (n.id.clone(), (n.status(), n.text.clone(), n.pending_question().map(str::to_owned), assumptions, captures, outside, declaration_lines(n), candidate_lines(n)))
        }),
        frame.viewport,
    );
    // **Built for this viewport, and still standing.** Two halves, because either alone can lie: the
    // viewport entity catches the switch (a new frame is a new viewport), and the pills' own presence
    // catches a viewport entity that outlived its children — a despawned frame's slot reused, or pills
    // swept by reachability without a door change. "Already built" must mean both.
    let already = shown.as_ref().is_some_and(|built| built == &want)
        && (want.0.is_empty() || pills.iter().next().is_some());
    if already {
        return;
    }
    *shown = Some(want.clone());
    for (entity, _) in &pills {
        commands.entity(entity).despawn();
    }
    let mut card_for: Option<Entity> = None;
    commands.entity(frame.viewport).with_children(|host| {
        for (id, glyph) in &want.0 {
            let note = notes.get(id);
            let name = note.map_or_else(|| format!("note {id}"), |n| format!("{} note {id}: {}", n.status(), n.text));
            let mut pill = host.spawn((
                // Placed by `place_note_markers` from the projection: this node's own left and top are
                // written every time the camera moves.
                // **Not `HostGeometry`**: gooey leaves geometry alone on a host-written node, which
                // is the opposite of what a `PlacedAt` is for — the box's insets are gooey's to
                // write from the value `place_note_markers` puts here each frame.
                bevy_gooey::placed(UiRect::all(Val::Auto)),
                bevy_gooey::FocusRegion::navigate(),
                GlobalZIndex(crate::style::metrics().z.balloon),
                // **Over the art, and counted against it** (NS-25, #727): a pill stands on the map at its
                // note's anchor, so `rects.art_share_net` subtracts it from the art's share.
                crate::chrome::Floats,
                // **The floating backing and nothing else** (NS-26, #728): `placed` already makes this a `Role::Chip`
                // and `.chrome-float` gives it the sheet's opaque fill. **Not `.chrome-chip`**, which is a text chip's
                // inset: the pill is a 24 px square that must stay exactly the button's size, and the padding that class
                // adds grew the box enough to fail `a_note_in_the_docks_band_keeps_its_pill` at a note 14 px inside the
                // slot's edge. The glyph inside is a `bevy_gooey::button` the skin paints with its own
                // `surface_raised`, so its words are judged against that button's fill.
                bevy_gooey::StyleClass::of("chrome-float"),
                NotePill { id: id.clone() },
                bevy::prelude::AccessibleLabel::new(name),
            ));
            let pill_id = pill.id();
            pill.with_children(|inner| {
                inner.spawn((
                    bevy_gooey::button(*glyph),
                    bevy_gooey::Sizing { min_width: Some(bevy_gooey::Extent::Px(PILL_PX)), min_height: Some(bevy_gooey::Extent::Px(PILL_PX)), ..default() },
                    NotePillButton { id: id.clone() },
                ));
            });
            if let Some((card_id, _)) = &want.1
                && card_id == id
            {
                card_for = Some(pill_id);
            }
        }
    });
    // **The card is a root, placed on its pill**: a popover's panel is a child of its anchor, and the
    // anchor is a node this command buffer has not flushed yet, so the card is spawned after its host
    // returns and parented to the resolved entity.
    if let Some((card_id, key)) = &want.1
        && let Some(pill) = card_for
    {
        spawn_card(&mut commands, pill, card_id, key, &mut images);
    }
}

/// **The card's body**, as a child of gooey's popover.
fn spawn_card(commands: &mut Commands, pill: Entity, id: &str, key: &CardKey, images: &mut Assets<Image>) {
    let (status, text, question, assumptions, captures, outside, (declared, measured, statements), candidates) = key;
    // **`popover` brings its own `GlobalZIndex`** (#708): adding a second one is a duplicate
    // component and Bevy refuses the whole bundle, so the card's layer is gooey's.
    let mut card = commands.spawn((
        bevy_gooey::popover(pill, bevy_gooey::Placement::Below),
        // **Over the art, and counted against it** (NS-25, #727): the card opens at its pill on the map.
        crate::chrome::Floats,
        NoteCard(id.to_owned()),
    ));
    card.with_children(|p| {
        p.spawn((
            Text::new(format!("{id} [{status}] {text}")),
            TextColor(crate::chrome::ink().text),
            crate::chrome::typed(crate::chrome::text::BODY),
        ));
        // **What it said it would touch, before it touches anything** (#714, NS-19): the claim's own
        // write set and statements, drawn where the person already looks, because feedforward of the
        // inferred action is what raised commits by 32.4% in Code Shaping
        // (10.1145/3706598.3713822). **And what it touched that it had not said**, once the work is
        // done: DirectGPT's "one revertible operation" (10.1145/3613904.3642462) is one turn to
        // compare, so the account is closed against the turn and not against each write.
        if let Some(line) = declared {
            p.spawn((
                Text::new(format!("declared {line}")),
                TextColor(crate::chrome::ink().dim),
                crate::chrome::typed(crate::chrome::text::LABEL),
            ));
        }
        // **Each statement on its own row, in the agent's words**: what the after picture is asked, drawn
        // where the person reads the note (#714, NS-19).
        for statement in statements {
            p.spawn((
                Text::new(format!("will hold: {statement}")),
                TextColor(crate::chrome::ink().dim),
                crate::chrome::typed(crate::chrome::text::LABEL),
            ));
        }
        if let Some(line) = measured {
            p.spawn((
                Text::new(line.clone()),
                TextColor(crate::chrome::ink().accent),
                crate::chrome::typed(crate::chrome::text::LABEL),
            ));
        }
        for line in assumptions {
            p.spawn((
                Text::new(format!("assumed: {line}")),
                TextColor(crate::chrome::ink().dim),
                crate::chrome::typed(crate::chrome::text::LABEL),
            ));
        }
        if let Some(question) = question {
            p.spawn((
                NoteQuestion(question.clone()),
                Text::new(question.clone()),
                TextColor(crate::chrome::ink().accent),
                crate::chrome::typed(crate::chrome::text::BODY),
            ));
            // **A question that offers changes answers with them** (UX-14, #745): one button per candidate,
            // each tried before it was offered, and candidate zero, "Leave as is", always last. A plain
            // question keeps its Yes and No. Choosing is easier than instructing: suggestion acceptance was
            // 0.55 with one suggestion and 0.74 with three (Dang et al. 2023, 10.1145/3544548.3580969).
            crate::chrome::wrapping_row(p, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Center).with_children(|row| {
                if candidates.is_empty() {
                    row.spawn((bevy_gooey::button("Yes"), NoteLeaseButton::of(id, "note_answer", "yes")));
                    row.spawn((bevy_gooey::button("No"), NoteLeaseButton::of(id, "note_answer", "no")));
                } else {
                    for (at, line) in candidates.iter().enumerate() {
                        row.spawn((bevy_gooey::button(line.clone()), NoteLeaseButton::pick(id, at + 1)));
                    }
                    row.spawn((bevy_gooey::button(LEAVE_AS_IS_LABEL), NoteLeaseButton::pick(id, 0)));
                }
            });
        }
        // **The before and after**, drawn as pictures when the files decode — the same files the
        // Inspector's row draws, read here the same way, at the same review size.
        let loaded: Vec<Handle<Image>> = captures
            .iter()
            .filter_map(|path| {
                let bytes = std::fs::read(path).ok()?;
                let image = Image::from_buffer(
                    &bytes,
                    ImageType::Extension("png"),
                    CompressedImageFormats::NONE,
                    true,
                    ImageSampler::default(),
                    RenderAssetUsages::default(),
                )
                .ok()?;
                Some(images.add(image))
            })
            .collect();
        if !loaded.is_empty() {
            p.spawn(bevy_gooey::row(0.0)).with_children(|row| {
                for handle in loaded {
                    row.spawn((
                        bevy_gooey::sized(bevy_gooey::Sizing {
                            width: Some(bevy_gooey::Extent::Px(REVIEW_THUMBNAIL_PX.x)),
                            height: Some(bevy_gooey::Extent::Px(REVIEW_THUMBNAIL_PX.y)),
                            ..default()
                        }),
                        ImageNode::new(handle),
                    ));
                }
            });
        } else {
            for (label, path) in ["before", "after"].iter().zip(captures.iter()) {
                p.spawn((
                    Text::new(format!("{label}: {path}")),
                    TextColor(crate::chrome::ink().dim),
                    crate::chrome::typed(crate::chrome::text::LABEL),
                ));
            }
        }
        // **The actions of the state the note is in**, the same words the Inspector's row offers and
        // the same dispatch behind them (`on_notes_click`).
        let ops: &[(&'static str, &str)] = match *status {
            "sent" => &[("note_claim", "Claim")],
            "claimed" => match question {
                Some(_) => &[("note_stop", "Stop")],
                None => &[("note_renew", "Renew"), ("note_stop", "Stop")],
            },
            "done" => &[("note_keep", "Keep"), ("note_undo_work", "Undo this note")],
            _ => &[],
        };
        if !ops.is_empty() {
            crate::chrome::wrapping_row(p, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Center).with_children(|row| {
                for (op, label) in ops {
                    row.spawn((bevy_gooey::button(*label), NoteLeaseButton::of(id, op, "")));
                }
            });
        }
        // **Widen to N things** (#713): the pieces a fence refusal named outside this note. A press
        // adds exactly them as change anchors, through the person's one dispatch — so the answer to
        // "I need the piece beside this one" is the person's, made where they are looking (Jelly,
        // 10.1145/3706598.3713285: *"Clicking on an item opens a popup card … revealing the details
        // for in-situ inspection"*).
        //
        // **Only on a note that still stands** (#713 review): a stop or a resolve ends the note, and
        // `Notes::widen` refuses it — a refusal raised by the card's own button is the defect. The
        // offer outlives the note otherwise, because the last refusal was recorded while it stood.
        let stands = !matches!(*status, "done" | "kept");
        if stands && !outside.is_empty() {
            let label = format!("Widen to {} thing{}", outside.len(), if outside.len() == 1 { "" } else { "s" });
            let pieces: Vec<String> = outside.clone();
            crate::chrome::wrapping_row(p, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Center).with_children(|row| {
                row.spawn((bevy_gooey::button(label), NoteLeaseButton::widen(id, pieces)));
            });
        }
    });
}

/// **The card that names the piece the verbs will move, once the pointer has rested on it** (#740).
///
/// **Spawned on demand and taken down the frame it is owed nothing**, not a hidden card kept around: a
/// card is a transient overlay, and `follow.rs`'s reveal-on-demand is the pattern it copies rather than
/// a second one. So this compares the whole body — the piece, its place, the stack, the anchor's
/// projected box — and rebuilds on any change, which is also how a moved camera moves the card.
///
/// **The anchor is the piece's own box**, `Placement::Below` of the card: the box is written from the
/// projected footprint of the placement, so the card hangs under the piece and never under the pointer.
/// **[`Floats`]** marks it as over the art and counted against it (NS-25, #727), the same as a pill and
/// a note's card.
#[allow(clippy::too_many_arguments)]
fn sync_the_dwell_card(
    mut commands: Commands,
    dwell: Res<Dwell>,
    project: Option<Res<crate::project::Project>>,
    open_map: Option<Res<OpenMap>>,
    frame: Option<Res<crate::chrome::Frame>>,
    ui_scale: Res<UiScale>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<MainCamera>>>,
    anchors: Query<Entity, With<DwellAnchor>>,
    // **The chords the person actually presses**: a rebound key on a card that still said the census's
    // would name a key the build does not read — the failure `keys::chord_in` exists to stop.
    live: Option<Res<crate::keys::Live>>,
    bindings: Option<Res<bevy_gooey::BindingSettings>>,
    mut shown: Local<Option<DwellShown>>,
) {
    // **A door with no map, or no frame, has no card to stand**: the same guard the pills take for the
    // same reason — a bare `Res<OpenMap>` is a system Bevy 0.20 panics on the Kit door.
    let (Some(frame), Some(project), Some(open_map)) = (frame, project, open_map) else {
        // **No map, no card**: the Kit door is a direct entry with no `OpenMap`, and a card left over it
        // would be a box on nothing. The note pills' own `place_note_markers` guards the same door.
        for entity in &anchors {
            commands.entity(entity).despawn();
        }
        *shown = None;
        return;
    };
    // **What the card would say, and where it would stand**, or nothing.
    let spelling = bindings.as_deref().map_or_else(crate::ui::editor_binding_settings, Clone::clone);
    let rebound = live.as_deref().map_or(keys::Rebound::NONE, |l| l.3);
    let want: Option<DwellShown> = dwell.paid().and_then(|(id, place, of)| {
        let index = open_map.map.placements.iter().position(|p| p.id == id)?;
        let piece = open_map.map.placements.get(index)?;
        let descriptor = blueprint_model::stack::descriptor_of(&project.library, piece)?;
        let (w, depth) = crate::fill::cell_extents(&descriptor, piece.yaw, piece.tip);
        let (cam, cam_tf) = camera.as_ref().map(|c| **c)?;
        let rect = cam.logical_viewport_rect()?;
        let scale = ui_scale.0.max(f32::EPSILON);
        let (ox, oy, oz) = open_map.map.origin;
        let y = crate::ops_terrain::heights_on_ground(&project, &open_map)
            .ok()
            .and_then(|ys| ys.get(index).copied())
            .unwrap_or(0.0);
        // **The footprint's four top corners**, projected, so the anchor is the piece's box on screen
        // rather than a point at its centre.
        let (s, c) = piece.yaw.to_radians().sin_cos();
        let top = oy + y + blueprint_model::descriptor::placed_height(&descriptor).unwrap_or(0.0);
        let mut points: Vec<Vec2> = Vec::with_capacity(4);
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let (lx, lz) = (sx * w * 0.5, sz * depth * 0.5);
            let x = piece.at.0 + c * lx + s * lz;
            let z = piece.at.1 - s * lx + c * lz;
            points.push(cam.world_to_viewport(cam_tf, Vec3::new(ox + x, top, oz + z)).ok()?);
        }
        let (mut min, mut max) = (points[0], points[0]);
        for p in &points[1..] {
            min = min.min(*p);
            max = max.max(*p);
        }
        // **The viewport slot's own origin**, as `place_note_markers` measures it: `local` is in UI
        // logical px from the slot's corner, and `rect` is the window's whose min is that corner.
        let local = (min - rect.min) / scale;
        let size = ((max - min) / scale).max(Vec2::splat(MIN_DWELL_BOX_PX));
        let slot = Rect::from_corners(Vec2::ZERO, rect.size() / scale);
        if !slot.contains(local) || !slot.contains(local + size) {
            return None;
        }
        // **The verb keys, from the one table `keys.rs` holds** — never retyped here, so a rebind
        // follows and a key the build does not read cannot be named. `[` and `]` lift and lower.
        let keys = [
            Action::TurnPieceLeft,
            Action::TurnPieceRight,
            Action::TipX,
            Action::TipZ,
            Action::LiftDown,
            Action::LiftUp,
        ]
        .map(|action| keys::chord_in(action, &rebound, &spelling))
        .join(" ");
        Some(DwellShown {
            id: id.to_owned(),
            name: crate::editor::piece_name(id),
            keys,
            left: local.x.round(),
            top: local.y.round(),
            width: size.x.round(),
            place,
            of,
        })
    });
    // **The same card, standing where it was**: one comparison and nothing else. The anchor's inset is
    // part of the comparison, so a camera that moved rebuilds the card rather than leaving it behind —
    // and a settled pointer over a still camera costs one `PartialEq`.
    if shown.as_ref() == want.as_ref() && anchors.iter().next().is_some() == want.is_some() {
        return;
    }
    // **A card that belongs nowhere is taken down**, and the anchor with it: the popover is the anchor's
    // child, so it goes too.
    for entity in &anchors {
        commands.entity(entity).despawn();
    }
    *shown = None;
    let Some(card) = want else { return };
    spawn_the_dwell_card(&mut commands, frame.viewport, &card);
    *shown = Some(card);
}

/// **One dwell card's whole body**: the piece, its name, the box the anchor stands on, and its place in
/// the stack. Rebuilt rather than patched, because any of the four changing changes the words or where
/// they hang.
#[derive(Clone, Debug, PartialEq)]
struct DwellShown {
    id: String,
    name: String,
    /// The verb chords, already spelled — part of the body so a rebind redraws the card.
    keys: String,
    /// The anchor's box on screen, logical px from the viewport slot's corner.
    left: f32,
    top: f32,
    width: f32,
    /// The place in the stack, 1-based.
    place: usize,
    /// How many pieces the stack holds.
    of: usize,
}

/// **Spawn the anchor on the piece's box and the card under it.**
fn spawn_the_dwell_card(commands: &mut Commands, viewport: Entity, card: &DwellShown) {
    // **The piece's own box in gooey's own terms** (#740): `placed_at` is the one layout path for a
    // node at a pixel place of its host — absolute at its `PlacedAt`, `Pickable::IGNORE` by the crate's
    // own rule — and `Sizing` carries the width and the fixed height. **No `HostGeometry`**: that marker
    // tells the skin to leave the node's geometry alone, and here gooey is the one that writes all four
    // numbers, as it does for a note's pill. The box is invisible — a popover hangs from it and nothing
    // is drawn in it.
    let anchor = commands
        .spawn((
            bevy_gooey::placed_at(card.left, card.top),
            bevy_gooey::Sizing {
                width: Some(bevy_gooey::Extent::Px(card.width)),
                // **Clear of any height** rather than the piece's own: the box exists to hang a popover
                // from, and a header two metres up would otherwise hang the card two metres under its
                // anchor's bottom edge, off the bottom of the map.
                height: Some(bevy_gooey::Extent::Px(MIN_DWELL_BOX_PX)),
                ..default()
            },
            // **Over the art, and counted against it** (NS-25, #727): a card stands on the map, so
            // `rects.art_share_net` subtracts it from the art's share, as the pills and the note card are.
            crate::chrome::Floats,
            GlobalZIndex(crate::style::metrics().z.balloon),
            DwellAnchor,
            // **A child of the viewport slot, as a pill is**: the slot is the one thing Zen leaves, so
            // the card is drawn in Work and in Look alike.
            ChildOf(viewport),
        ))
        .id();
    // **The card is gooey's own popover**, the same component the note card is: it takes no pointer and
    // no focus, its layer is gooey's, and it is placed under its anchor. One popover, not a second.
    commands.spawn((
        bevy_gooey::popover(anchor, bevy_gooey::Placement::Below),
        // **Over the art, and counted against it** (NS-25, #727), as the note card is.
        crate::chrome::Floats,
        DwellCard,
    )).with_children(|p| {
        p.spawn((
            Text::new(format!("{}  —  {} of {}", card.name, card.place, card.of)),
            TextColor(crate::chrome::ink().text),
            crate::chrome::typed(crate::chrome::text::BODY),
        ));
        p.spawn((
            Text::new(format!("{} act on it", card.keys)),
            TextColor(crate::chrome::ink().dim),
            crate::chrome::typed(crate::chrome::text::LABEL),
        ));
    });
}

/// **The smallest a dwell anchor is drawn**, logical px: a footprint edge-on is a line, and a popover
/// anchored to a line has nowhere to hang from. Two dozen pixels is one target's width, which is the
/// size a box nobody can see still reads as.
const MIN_DWELL_BOX_PX: f32 = 24.0;

/// **Put each pill's centre on its note's ground**, in the viewport's own pixels.
///
/// `world_to_viewport` answers in the window, relative to the camera's viewport rect, so the pill's own
/// box — a child of the viewport slot — is that minus the rect's corner, and the box is placed by its
/// top-left: the measured half of the pill is taken off, so the mark the person aimed at is the mark
/// the pill covers. Written only when it moved: `PlacedAt` is change-detected and the skin writes the
/// box from it.
fn place_note_markers(
    open_map: Option<Res<OpenMap>>,
    view: Res<NotesView>,
    ui_scale: Res<UiScale>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<MainCamera>>>,
    mut pills: Query<(&NotePill, &mut bevy_gooey::PlacedAt, &mut Visibility, &ComputedNode), Without<NotePillButton>>,
) {
    // **A door with no map has no pills to place.** `args::Opened::insert_into` removes `OpenMap` for
    // every workspace but Map, and the Kit door is a direct entry — a bare `Res<OpenMap>` here is a
    // system Bevy 0.20 panics on that door (the trap `editor.rs`'s `map_is_open` closes).
    let Some(open_map) = open_map else { return };
    let Some(camera) = camera else {
        for (_, _, mut shown, _) in &mut pills {
            *shown = Visibility::Hidden;
        }
        return;
    };
    let (cam, cam_tf) = *camera;
    let Some(rect) = cam.logical_viewport_rect() else {
        for (_, _, mut shown, _) in &mut pills {
            *shown = Visibility::Hidden;
        }
        return;
    };
    let scale = ui_scale.0.max(f32::EPSILON);
    let (ox, oy, oz) = open_map.map.origin;
    let mut standing: std::collections::BTreeMap<(i64, i64), usize> = std::collections::BTreeMap::new();
    for (pill, mut at, mut shown, node) in &mut pills {
        // A node that has not been measured yet has no half to take off, and writing a guess would
        // move the pill the frame it is measured. **Hidden rather than left where it last stood**:
        // `PlacedAt::Auto` is the viewport's top-left, so a pill nobody placed is a live 24 px target
        // in the corner (the case `compose::place_labels` answers with "No projection, no label").
        fn hide(shown: &mut Mut<Visibility>) {
            if **shown != Visibility::Hidden {
                **shown = Visibility::Hidden;
            }
        }
        let Some(note) = view.notes().get(&pill.id) else {
            hide(&mut shown);
            continue;
        };
        let Some((x, z)) = anchor_point(note, &open_map.map) else {
            hide(&mut shown);
            continue;
        };
        // **Two notes on one piece draw two targets, side by side** (#708 review): `seen` counts the
        // pills already standing at this place in the file's own order, and the second is drawn one
        // pill and one gap to the right of the first — so neither is buried, and the 24 px circle
        // around each touches nothing (WCAG 2.2 SC 2.5.8). Withholding the extra (Bell, Feiner and
        // Höllerer, 10.1145/502348.502363) is right for a *label*, whose words repeat elsewhere; a
        // note's pill is the only way to its card, and a hidden pill is a note a person cannot read.
        let key = ((x * 1000.0).round() as i64, (z * 1000.0).round() as i64);
        let count = standing.entry(key).or_insert(0);
        let step = *count as f32;
        *count += 1;
        let Ok(point) = cam.world_to_viewport(cam_tf, Vec3::new(ox + x, oy + PILL_LIFT_M, oz + z)) else {
            hide(&mut shown);
            continue;
        };
        // **A pill's box before the layout has measured it is the one it declares** (UX-12, #741): the
        // [`PILL_PX`] square its button asks for. Waiting for the measurement made the pill a render late
        // in the frame its note arrived — `every_transient_overlay_appears_in_the_first_frame_after_its_cause`
        // measured it at two renders — and a pill that is not there on the render its note lands is a mark
        // the person has to wait for. The skin's own inset may make the drawn box a pixel or two wider,
        // and the next frame's measurement refines the place to it.
        let measured = node.size() * node.inverse_scale_factor();
        let half = if measured == Vec2::ZERO { Vec2::splat(PILL_PX * 0.5) } else { measured * 0.5 };
        // **Snapped to whole pixels**: a pill placed at a fraction of a pixel is measured with a
        // fraction in its own size, so the next placement moves it and the one after moves it back —
        // a pill that shakes by half a pixel forever. A whole pixel is where a box belongs anyway.
        //
        // **The offset comes first, then the test** (#708 review): a second pill moved clear of the
        // first can be the one that lands past the viewport's right edge, and testing the anchor's own
        // point would leave it standing there as a live target aimed at nothing.
        let local = ((point - rect.min) / scale - half).round() + Vec2::new(step * (2.0 * half.x + PILL_GAP_PX), 0.0);
        // **A note the viewport does not show has no pill** (#708 review): an orthographic projection
        // succeeds for ground the camera has panned away from, and the box would then be written at a
        // negative inset — a live target clipped at the viewport's edge, aimed at nothing. `Rect::contains`
        // is the same test `compose::place_labels` answers with "No projection, no label".
        //
        // **One space, or the test is wrong by the dock's width** (verifier review, 2026-11-30):
        // `local` is UI logical pixels measured from the viewport slot's own origin, and `rect` is the
        // window's, whose min is the slot's corner — not the origin once the Inspector is docked. So the
        // slot's box is built from its own size here, and `local` is compared with it; testing `local`
        // against `rect` hid a note in the left or top `rect.min` band and missed a second pill pushed
        // just past the right edge (the trap `the_editor_follows_an_agents_change` names: *"The viewport
        // is a rect, not a size"*).
        let slot = Rect::from_corners(Vec2::ZERO, rect.size() / scale);
        let box_rect = Rect::from_center_size(local + half, half * 2.0);
        if !rect.contains(point) || !slot.contains(box_rect.min) || !slot.contains(box_rect.max) {
            hide(&mut shown);
            continue;
        }
        if *shown != Visibility::Inherited {
            *shown = Visibility::Inherited;
        }
        let inset = UiRect { left: Val::Px(local.x), top: Val::Px(local.y), ..UiRect::all(Val::Auto) };
        if at.0 != inset {
            at.0 = inset;
        }
    }
}

/// **A press on a pill opens or shuts its card.** One word for the whole pill, so the box a person aims
/// at is the thing that answers.
///
/// **Every resource is an `Option`** (#708 review): this is a global observer, and a resource a door has
/// not installed is a system Bevy 0.20 panics rather than skips. A press on a screen with no notes view
/// is a press on nothing, so it does the one thing it can: nothing.
fn on_a_pill_press(
    activate: On<bevy::ui_widgets::Activate>,
    buttons: Query<&NotePillButton>,
    view: Option<Res<NotesView>>,
    cards: Option<ResMut<NoteCards>>,
) {
    let (Ok(button), Some(view), Some(mut cards)) = (buttons.get(activate.entity), view, cards) else { return };
    cards.toggle(&button.id, view.notes());
}

/// **A card the person shut stays shut** over the question it was showing. gooey sends one
/// `PopoverClosed` for Escape and for a press outside; both are the person's word about this card.
///
/// **Every resource is an `Option`**, for the same reason as [`on_a_pill_press`]: a global observer
/// fires on every screen, and the cards it is about exist only where the editor does.
fn on_a_card_closed(
    closed: On<bevy_gooey::PopoverClosed>,
    cards_q: Query<&NoteCard>,
    view: Option<Res<NotesView>>,
    cards: Option<ResMut<NoteCards>>,
) {
    let (Ok(card), Some(view), Some(mut cards)) = (cards_q.get(closed.entity), view, cards) else { return };
    let question = view.notes().get(&card.0).and_then(|n| n.pending_question()).map(str::to_owned);
    cards.close(&card.0, question.as_deref());
}
