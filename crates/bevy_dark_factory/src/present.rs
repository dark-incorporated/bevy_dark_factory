//! **The agent hands its result back, and the person answers** — the beat Mixar ends a turn with.
//!
//! A tool that only reports leaves the person to work out what changed. The brief's fourth step asks
//! for four things in one move: what the agent did, **what was specified versus inferred**, the one
//! to three places most worth checking, and a way to take the whole thing back in one action.
//!
//! # Why a question rather than a panel
//!
//! `docs/loop/borrowing-from-mixar.md`'s catalogue row for this beat maps Mixar's Keep / Undo all to
//! a yes/no the person already knows how to answer: this editor has one confirm modal, and a second
//! surface for one decision would be a second dialect. **`N` or `Esc` keeps, which is the safe
//! default** — a key pressed by reflex must not throw away a turn's work — and since #719 the
//! destructive answer is **not on a key at all**: `Y` answers nothing on a hand-back, and Undo all is
//! the red button, because on the Map `Y` is *tip about x*.
//!
//! **And the question waits for the person's gesture to end** (NS-08, #720): see [`HeldHandBack`].
//!
//! # The two halves
//!
//! - `blueprint/present` (this module's [`PresentParams`]) puts the question up and returns at once,
//!   because an MCP call that blocked on a person would be a deadlock with the editor's own frame.
//! - `answer_presentation` runs in the editor, takes the answer, and either keeps the result or
//!   undoes every operation the presentation listed, newest first.
//!
//! **This module changes no map data.** Undoing goes through the oplog's own `Undo::Logged` path, so
//! it is the same undo `Cmd+Z` takes and it lands in the person's history.

use bevy::prelude::*;

use crate::confirm::Asked;
use crate::words::{Word, Words, WordsAppExt as _};

/// **What the person is being asked about**, for `blueprint/state` and for `answer_presentation`.
#[derive(Resource, Default)]
pub struct Presenting(pub Option<Presented>);

/// One presentation: who it is, what it covers, and how it was answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Presented {
    /// `present-1`, `present-2`, … — monotonic for the life of the process.
    pub id: String,
    /// The title the agent gave it.
    pub title: String,
    /// **The operations it covers**, in the order the agent listed them. Undo walks these newest
    /// first, because that is the order the map's state can be rewound in.
    pub operation_ids: Vec<String>,
    /// **The person's answer**: `None` until they give one, then `"kept"`, `"dismissed"`, `"undone"`, or why the
    /// undo stopped. An agent reads this from `blueprint_state`, which is the only way it learns what
    /// happened after the call returned.
    pub answer: Option<String>,
    /// What was made, in the agent's words.
    pub summary: String,
    /// What the person asked for, as the agent quotes it back.
    pub specified: Vec<String>,
    /// What the agent decided on its own.
    pub inferred: Vec<String>,
    /// The places it says are worth a look.
    pub check: Vec<String>,
    /// The question as the modal asks it, kept so it can be asked again if the AGENT block that held it closes.
    pub body: String,
    /// **Asked in the AGENT block, not in the modal.** With the block open the hand-back is answered there, where the
    /// agent's other work is (Accept, Undo, Dismiss); with it closed the modal asks as it always did.
    pub inline: bool,
    /// **The question waits for the person's gesture to end** (NS-08, #720): `true` while nothing has been asked
    /// because they are working the view, cleared by `ask_a_held_hand_back` on the frame it asks. `blueprint_state`
    /// reads it so the agent knows not to present again.
    pub held: bool,
    /// **The style lines the agent says it followed** (SG-09, #408), each checked against what `blueprint_style` served it. The text of a line is for the card;
    /// `blueprint_state` carries the path and the line number only.
    pub followed: Vec<crate::style_followed::Followed>,
    /// **The pieces the covered operations replaced** (#443), one sentence each ([`replacements`]): a replacement is a piece the person
    /// loses, so it is listed as one beside the steps and never left to read as an addition.
    pub replaced: Vec<String>,
    /// **The ids it cited that a person or an agent has since taken back** (#738, UX-07), each with `{id, by, route}`
    /// ([`crate::ops::standing`]). The card leaves them off its steps and names them as taken back, so a person
    /// reads two steps where three were laid, and an agent resuming reads which of its changes are gone.
    pub taken_back: Vec<serde_json::Value>,
}

/// **How the person answered a hand-back in the AGENT block.** Set by its buttons, taken by `answer_presentation`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentationReply(pub Option<Reply>);

/// The three answers the block offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// Keep the result.
    Accept,
    /// Take every operation it covers back, newest first.
    Undo,
    /// Close it and keep the result, saying it was not looked at.
    Dismiss,
}

/// **One thing worth a look**, as the agent states it.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckItem {
    /// What to look at, in the agent's own words.
    pub what: String,
    /// Placement ids to frame in the viewport first, if any. Framing is the editor's existing
    /// `blueprint/frame_view`, not a second mechanism.
    #[serde(default)]
    pub placements: Vec<String>,
}

/// **The parameters of `blueprint/present`.**
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentParams {
    /// What the result is called. Required — a presentation without a title is a mystery.
    pub title: String,
    /// One paragraph: what was made.
    pub summary: String,
    /// **What the person asked for**, quoted back to them.
    #[serde(default)]
    pub specified: Vec<String>,
    /// **What the agent decided on its own.** The distinction the brief asks for by name, because a
    /// person who cannot see the difference cannot correct the right half of it.
    #[serde(default)]
    pub inferred: Vec<String>,
    /// Up to three places worth checking. More than three is not a short list.
    #[serde(default)]
    pub check: Vec<CheckItem>,
    /// The operations this covers, in log order. Undo all walks them newest first.
    #[serde(default)]
    pub operation_ids: Vec<String>,
    /// **The style lines the work followed** (SG-09, #408): `[{path, line}]`, each a non-empty line of a page `blueprint_style` served this session.
    #[serde(default)]
    pub followed: Vec<crate::style_followed::FollowedParam>,
}

/// **How many places to check is still a short list.** Three, and the refusal says why.
pub const MAX_CHECKS: usize = 3;

/// **One step of the card, and the operations that ran under it.** The step is a bullet; each operation is a line
/// indented under it with [`STEP_LINE_PREFIX`], so the two levels are told apart by the mark alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepLines {
    /// The step's words, with the agent's own status: `in progress: lay the crates in a row`.
    pub step: String,
    /// The operations that ran under it, in the log's own sentences. Empty for a step the agent declared and did
    /// not get to — the plan said it, and nothing ran there.
    pub lines: Vec<String>,
}

/// **The mark an operation under a step is drawn with**: a middle dot, indented, never the step's bullet, so a
/// reader counts steps and never operations as the plan.
pub const STEP_LINE_PREFIX: &str = "    · ";

/// **The body the person reads**, built in one place so a test can assert the shape rather than a
/// string literal.
///
/// The order is the brief's own: what it is, what changed, what you asked for, what I assumed, and
/// where to look — then one line saying how to change it, because "accept or reject" is not a
/// vocabulary for a result that is nearly right.
///
/// **`steps` are the turn's plan steps, not its operations** (UX-08, #739). One bullet per operation was a
/// list a person had to read to find the plan it followed; the steps are that plan, in the agent's own
/// words, and the operations are one level down in the history (Wang et al. 2024,
/// 10.1145/3640543.3645143: the plan is the level a reviewer approves before the agent acts through it).
pub fn body_with_followed(
    params: &PresentParams,
    steps: &[StepLines],
    replaced: &[String],
    followed: &[crate::style_followed::Followed],
    taken_back: &[serde_json::Value],
) -> String {
    let mut out = String::new();
    out.push_str(&params.summary);
    out.push_str("\n\n");
    if steps.is_empty() {
        out.push_str("Steps: none recorded\n");
    } else {
        out.push_str("Steps:\n");
        // **A step is a bullet and its operations are lines under it** (UX-08, #739): the person reads the plan the
        // agent worked through, and under each step what it actually did there, in the log's own sentences. One
        // bullet per operation was a list you had to read to find the plan in.
        for step in steps {
            out.push_str(&format!("• {}\n", step.step));
            for line in &step.lines {
                out.push_str(&format!("{STEP_LINE_PREFIX}{line}\n"));
            }
        }
    }
    // **A change that was taken back is named as one** (#738, UX-07): the person checking the turn has to see that
    // one of the steps they were going to check is gone, and who took it back. Zhuang et al. (2026,
    // 10.48550/arXiv.2608.14380) — an agent resuming without knowing what was rewound builds on work that is gone.
    if !taken_back.is_empty() {
        out.push_str("Taken back:\n");
        for standing in taken_back {
            let id = standing.get("id").and_then(|v| v.as_str()).unwrap_or("a change");
            let by = standing.get("by").and_then(|v| v.as_str()).unwrap_or("someone");
            let route = standing.get("route").and_then(|v| v.as_str());
            match route {
                Some(route) => out.push_str(&format!("• `{id}` taken back by {by}, {route}\n")),
                None => out.push_str(&format!("• `{id}` taken back by {by}\n")),
            }
        }
    }
    // **A replacement is named as one** (#443), under the steps that mention it, because the person reading "replaced" in a step has to
    // see which piece they no longer have.
    if !replaced.is_empty() {
        out.push_str("Replaced:\n");
        for line in replaced {
            out.push_str(&format!("• {line}\n"));
        }
    }
    if !params.specified.is_empty() {
        out.push_str(&format!("You said: {}\n", params.specified.join("; ")));
    }
    if !params.inferred.is_empty() {
        out.push_str(&format!("I assumed: {}\n", params.inferred.join("; ")));
    }
    if !params.check.is_empty() {
        out.push_str("Worth checking: \n");
        for (i, item) in params.check.iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, item.what));
        }
    }
    out.push('\n');
    // **The style lines the work followed** (SG-09, #408), in the modal too: at most the card's five, each as `path:line  text`, and a count of the rest. The text is the person's.
    if !followed.is_empty() {
        out.push_str("Style followed:\n");
        for f in followed.iter().take(crate::style_followed::FOLLOWED_SHOWN_MAX) {
            out.push_str(&format!("{}:{}  {}\n", f.path, f.line, f.text.trim()));
        }
        if let Some(more) = crate::style_followed::more_says(followed.len()) {
            out.push_str(&format!("{more}\n"));
        }
    }
    out.push_str("To change it, tell the agent.");
    out
}

/// **The pieces the covered operations replaced** (#443), one sentence each, in the order the agent listed the operations.
///
/// Read from the log's own `after` of each applied `placement_add`: its `replaced` rows (id, kind, at, cell) and the id that took their
/// place, so the card and the modal say what the person lost without the agent having to remember to.
///
/// **Only a replacement that still stands** (#450): an add the agent undid since has its piece back on the map, so it is not listed. Whether a change stands is the
/// undo's own rule (`crate::ops::chains_of`): an undo takes it out of effect, and an undo of that undo puts it back.
pub fn replacements(log: &[crate::ops::Entry], operation_ids: &[String]) -> Vec<String> {
    let chains = crate::ops::chains_of(log.iter().filter(|e| e.outcome == "applied"));
    let mut lines = Vec::new();
    for id in operation_ids {
        if !chains.chain_of.get(id.as_str()).is_some_and(|chain| chains.in_effect.contains(chain)) {
            continue;
        }
        let Some(after) = log.iter().find(|e| &e.operation_id == id && e.outcome == "applied").and_then(|e| e.after.as_ref()) else { continue };
        let by = after.get("id").and_then(serde_json::Value::as_str).unwrap_or("the new piece");
        for row in after.get("replaced").and_then(serde_json::Value::as_array).into_iter().flatten() {
            let number = |value: &serde_json::Value, at: usize| value.get(at).and_then(serde_json::Value::as_f64).unwrap_or_default();
            let (at, cell) = (&row["at"], &row["cell"]);
            lines.push(format!(
                "`{}` ({}) at ({:.2}, {:.2}), cell [{}, {}], replaced by `{by}`",
                row["id"].as_str().unwrap_or("a piece"),
                row["kind"].as_str().unwrap_or("piece"),
                number(at, 0),
                number(at, 1),
                number(cell, 0),
                number(cell, 1),
            ));
        }
    }
    lines
}

/// The note after the person undoes the agent's change: how many changes it undid.
const UNDID_AGENT: Word = Word("present.undid_agent(count)");

/// Every word Rust says here, for the plugin's `require_words`.
const REQUIRED_WORDS: &[Word] = &[UNDID_AGENT];

/// **The editor's half of the presentation.** One plugin, one system: the answer.
pub struct PresentPlugin;

impl Plugin for PresentPlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.require_words(REQUIRED_WORDS).init_resource::<Presenting>()
            .init_resource::<PresentationReply>()
            .init_resource::<HeldHandBack>()
            .init_resource::<HandBacks>()
            .init_resource::<Wishes>()
            .init_resource::<Lessons>()
            .init_resource::<crate::style_proposals::StyleProposals>()
            .init_resource::<crate::style_followed::StyleServed>()
            .init_resource::<AgentClient>()
            .add_systems(
                Update,
                (
                    (answer_presentation, ask_again_when_the_block_closes).chain(),
                    // **The held hand-back is asked after the follow's own clock has been read** (NS-08, #720):
                    // `Following::busy` is cleared by `take_the_follow_request`, and a release ordered before it
                    // would ask one frame early — on the frame the person is still, by the follow's own account,
                    // working the view.
                    ask_a_held_hand_back.after(crate::follow::TheIdleClockHasBeenRead),
                    // **After the notes have been read this frame**, so a resolve made a moment ago is
                    // already in the file `NotesView` holds and is recorded in the same frame.
                    record_handed_back_notes.after(crate::notes_view::sync_notes_view),
                )
                    .in_set(crate::keys::Phase::Act),
            );
    }
}

/// **The wishes an agent has made this session, in the order they arrived** (#353).
///
/// A wish is the one tool that would most have helped with the task just handed back. **The editor
/// holds them and the MCP server holds none**: a wish is about a hand-back, and hand-backs live
/// here, so this is the only place that can answer "has this one a wish already". Nothing in the
/// queue is written to the project — it is the session's record, not the game's.
///
/// **`Session`, not `Door`, and that is #353's own rule** (review M4). The queue is what the editor
/// has learned about its own tools in this sitting, and the hand-backs it cites can be on any door:
/// carried across, a wish made about the Kit door's work stays readable beside the Map door's. The
/// *ids* are what a door change used to restart, which is why they are numbered from
/// `HandBacks::next` — a count that no door change touches — rather than from the question on
/// screen.
#[derive(Resource, Default)]
pub struct Wishes {
    /// **Every wish this session made**, oldest first, with the answer the person gave it (#354).
    ///
    /// **A wish is kept after it is answered** (AW-02, #354): the person reads `opened` or
    /// `discarded` back from `blueprint_state.wishes`, and a row the person has read is still worth
    /// reading again. `waiting` is what a wish is until one of those two answers arrives.
    pub queued: Vec<QueuedWish>,
    /// The next wish's number. Monotonic for the life of the process, so ids are never reused.
    next: u32,
}

/// **What the person did with a wish** (#354).
///
/// `Opened` means the issue page was opened, **not that an issue exists**: the person submits on
/// GitHub, and the editor never posts, so it cannot know more than this.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WishState {
    /// Nobody has answered it yet. A wish waits for the person until the session ends.
    #[default]
    Waiting,
    /// The person opened its issue page.
    Opened,
    /// The person dropped it.
    Discarded,
}

impl WishState {
    /// The word `blueprint_state.wishes` reports.
    pub fn as_str(self) -> &'static str {
        match self {
            WishState::Waiting => "waiting",
            WishState::Opened => "opened",
            WishState::Discarded => "discarded",
        }
    }
}

/// **What GitHub's public search found for a wish** (#354): the issues a person should see before
/// filing a fourth copy of one, or why the search could not be asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WishSearch {
    /// Not asked yet: the row is folded, so no one has needed the answer.
    #[default]
    NotAsked,
    /// Asked, and the answer is not back.
    Asking,
    /// The issues that match, up to `wish_view::SEARCH_SHOWN`.
    Found(Vec<crate::wish_view::WishMatch>),
    /// GitHub did not answer, and this is why. The row says it in one line.
    Failed(String),
}

impl WishSearch {
    /// **The row's one line about the search**, or nothing while it has not been asked.
    ///
    /// A found list is links, so the line carries each issue's address: a person who wants to read
    /// one can, and the wish is still theirs to file.
    pub fn sentence(&self) -> String {
        match self {
            WishSearch::NotAsked => String::new(),
            WishSearch::Asking => "asking GitHub for wishes like this one...".to_owned(),
            WishSearch::Found(matches) if matches.is_empty() => {
                "GitHub knows no open wish like this one. Filing it adds something.".to_owned()
            }
            WishSearch::Found(matches) => {
                let mut line = format!("{} open wish(es) like this one: ", matches.len());
                for (i, m) in matches.iter().enumerate() {
                    if i > 0 {
                        line.push_str(", ");
                    }
                    line.push_str(&format!("#{} {} {}", m.number, m.title, m.url));
                }
                line
            }
            WishSearch::Failed(reason) => format!("GitHub could not be asked ({reason}); opening still works."),
        }
    }
}

/// **One wish, with the address it will be filed at.**
pub struct QueuedWish {
    pub wish: blueprint_model::wish::Wish,
    /// **What the one-wish rule compares**: the hand-back's [`HandBack::key`], which no door change
    /// can make ambiguous. `wish.after` stays exactly as the agent wrote it, so `present-3` reads
    /// back the same as it was sent.
    pub key: String,
    /// **The issue address, built when the wish was made**, so an address GitHub would not take is
    /// refused while the agent is still there to shorten what it wrote.
    pub url: String,
    /// **What the person has done with it** (#354). `Waiting` until they answer.
    pub state: WishState,
    /// **What GitHub's search said**, asked when the row is unfolded.
    pub search: WishSearch,
    /// **The last search asked, as the tool words it was asked with**: an answer to a question the
    /// row no longer asks is dropped rather than shown against a different wish.
    pub asked: String,
    /// **Why the issue page did not open**, when an open failed. The wish stays `waiting`, because a
    /// page that did not open is not an answer.
    pub note: Option<String>,
}

impl QueuedWish {
    /// The word the row shows for its kind, so a lesson of AG-06's can name its own.
    pub fn kind_label(&self) -> &'static str {
        crate::wish_view::RowKind::Wish.label()
    }
}

/// **The lessons an agent has proposed this session, in the order they arrived** (AG-06, #351).
///
/// A lesson is one line for the project's guide, learned from a task: the thing the next agent
/// should know. **The editor holds them and the MCP server holds none**, for the same reason it holds
/// the wishes — a lesson cites a hand-back, and hand-backs live here.
///
/// **The agent's call writes nothing.** A proposal waits as a row beside the wishes, and only a
/// person's **Keep** appends the line to `.dark_factory/AGENTS.md`. **`Session`, not `Door`**: a lesson
/// learned on one map is about the project, and the guide it lands in is the project's.
#[derive(Resource, Default)]
pub struct Lessons {
    /// **Every lesson this session proposed**, oldest first, with the answer the person gave it.
    pub queued: Vec<QueuedLesson>,
    /// The next lesson's number. Monotonic for the life of the process, so ids are never reused.
    next: u32,
}

/// **What the person did with a lesson** (#351).
///
/// `Kept` means the line is in the guide: the editor wrote it on the button press, so unlike a wish's
/// `opened` this is a fact about the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LessonState {
    /// Nobody has answered it yet.
    #[default]
    Waiting,
    /// The person kept it, and the line is in the guide.
    Kept,
    /// The person dropped it.
    Discarded,
}

impl LessonState {
    /// The word `blueprint_state.lessons` reports.
    pub fn as_str(self) -> &'static str {
        match self {
            LessonState::Waiting => "waiting",
            LessonState::Kept => "kept",
            LessonState::Discarded => "discarded",
        }
    }
}

/// **One proposed lesson, and what the person has done with it.**
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedLesson {
    /// The lesson the agent wrote, with the id the editor gave it.
    pub lesson: blueprint_model::lesson::Lesson,
    /// **What the one-lesson rule compares**: the hand-back's [`HandBack::key`], as a wish's.
    pub key: String,
    /// **The project the hand-back was made in**, so a lesson kept on another project's guide is
    /// refused rather than written into the wrong file.
    pub root: std::path::PathBuf,
    /// What the person has done with it.
    pub state: LessonState,
    /// **Why Keep did not write**, when it did not. The row says it and the lesson stays waiting: a
    /// guide that could not be written is not an answer.
    pub note: Option<String>,
}

impl Lessons {
    /// **The lessons as `blueprint_state` reports them**: `{id, after, state}` each, oldest first.
    pub fn state_json(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.queued
                .iter()
                .map(|q| {
                    serde_json::json!({
                        "id": q.lesson.id,
                        "after": q.lesson.after,
                        "state": q.state.as_str(),
                    })
                })
                .collect(),
        )
    }

    /// **How many lessons are waiting for the person**: the count the AGENT block and the activity
    /// bar's Agent badge show.
    pub fn waiting(&self) -> usize {
        self.queued.iter().filter(|q| q.state == LessonState::Waiting).count()
    }

    /// **The first lesson still waiting**, which is the row the chip opens the block on when no wish
    /// is waiting.
    pub fn first_waiting(&self) -> Option<&str> {
        self.queued.iter().find(|q| q.state == LessonState::Waiting).map(|q| q.lesson.id.as_str())
    }

    /// **Whether this hand-back has a lesson already.** An answered lesson still counts, as an
    /// answered wish does: the person has read that hand-back's lesson, and a second one is the same
    /// lesson twice.
    pub fn has_lesson_for(&self, key: &str) -> bool {
        self.queued.iter().any(|q| q.key == key)
    }

    /// **Take a lesson**, numbering it and keeping it waiting behind the ones already there.
    pub fn take(&mut self, mut lesson: blueprint_model::lesson::Lesson, key: String, root: std::path::PathBuf) -> String {
        self.next += 1;
        let id = format!("lesson-{}", self.next);
        lesson.id = id.clone();
        self.queued.push(QueuedLesson { lesson, key, root, state: LessonState::Waiting, note: None });
        id
    }
}

/// **Every hand-back this session has put in front of the person**, oldest first (#353).
///
/// A presentation is a question with an answer, and the answer is the last thing the editor keeps
/// about it — so a wish citing a hand-back that has since been answered, or superseded by the next
/// one, needs this record to be told it existed. **A wish cites a hand-back, not the current
/// question**, which is why the record is separate from [`Presenting`].
///
/// **`Session`, not `Door`** (review M4): a wish cites a hand-back that has since been answered, or
/// one made before the author walked to the other door, and a record thrown away with the door would
/// refuse both — with the very sentence that is supposed to mean "that never happened".
#[derive(Resource, Default)]
pub struct HandBacks {
    /// **Presentations and resolved notes, oldest first.**
    pub hands: Vec<HandBack>,
    /// **How many presentations this session has asked**, which is what numbers them.
    ///
    /// **Not the question on screen's number** (review M4): `Presenting` is `Door` state, so a
    /// number read off it restarts at `present-1` on the next door and two different hand-backs end
    /// up sharing an id — which the one-wish rule would then silently treat as one hand-back.
    pub asked: u32,
    /// **How each presentation was answered, by its key** (#759): `kept`, `dismissed` or `undone`. A presentation with no entry is still
    /// waiting. Beside [`HandBack`] rather than in it, so a hand-back's record stays what the agent sent.
    answers: std::collections::BTreeMap<String, String>,
}

/// **Which kind of hand-back a record is** (#353's review, must-fix 1).
///
/// **A wish's `after` says its kind** — `{presentation: …}` or `{note: …}` — so a citation is
/// resolved against that kind and nothing else. They used to be interchangeable: a note's id was
/// searched among every record, so `{note: "present-1"}` found the presentation and
/// `{presentation: "n1"}` fell through to the note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandBackKind {
    /// A question `blueprint/present` asked: `present-1`, `present-2`, …
    Presentation,
    /// A note an agent resolved: `n1`, `n2`, …
    Note,
}

/// **One hand-back**, as a wish needs it: what it was called and what it covered.
#[derive(Clone, Debug, PartialEq)]
pub struct HandBack {
    pub kind: HandBackKind,
    /// **The id the agent sends**: `present-3`, or a note's `n3`.
    pub id: String,
    /// **The key no door change and no name can make ambiguous**, which the one-wish rule compares.
    ///
    /// A presentation's key is its id, because [`HandBacks::asked`] numbers them for the whole
    /// session. A note's is `<the map file's path>:<note id>` — **the path, not the map's name**
    /// (#353's review, must-fix 2): two projects both hold a map called `m`, and a key made of the
    /// name would let one project's `n1` answer the other's.
    pub key: String,
    /// **The project the hand-back was made in.** A citation from another project is refused: the
    /// operations it names are that project's log, and its map is that project's map.
    pub root: std::path::PathBuf,
    /// The title the agent gave it, which the wish carries as its context.
    pub title: String,
    /// The operations the turn listed, whose names the wish carries as its context.
    pub operation_ids: Vec<String>,
    /// **What the person asked for**, as the agent quoted it back in `specified` (BM-07, #417): a benchmark
    /// task's prompt. Empty for a note, which carries its own text.
    pub specified: Vec<String>,
    /// **Whether the person kept the result** — the hand-back a benchmark task can be made from.
    pub accepted: bool,
    /// **The benchmark task drafted from this hand-back**, as a path relative to the project root, once the
    /// person pressed Make a benchmark task. A wish the person keeps names it (see `wish_view`).
    pub draft: Option<String>,
}

/// **A note's key**: the map file it stands on, and its id, which is unique on that file alone.
fn note_key(map_path: &std::path::Path, id: &str) -> String {
    format!("{}:{id}", map_path.display())
}

impl HandBacks {
    /// **Record a presentation**, numbering it for the session, and say what the agent will cite.
    pub fn ask(&mut self, root: &std::path::Path, title: String, specified: Vec<String>, operation_ids: Vec<String>) -> String {
        self.asked += 1;
        let id = format!("present-{}", self.asked);
        self.hands.push(HandBack {
            kind: HandBackKind::Presentation,
            // **A presentation's key is its id**, and the id is a session-wide count, so the two
            // cannot disagree.
            key: id.clone(),
            id: id.clone(),
            root: root.to_path_buf(),
            title,
            specified,
            operation_ids,
            accepted: false,
            draft: None,
        });
        id
    }

    /// **Mark a presentation as kept**: the person read it and accepted what it made (BM-07, #417).
    pub fn accept(&mut self, id: &str) {
        if let Some(held) =
            self.hands.iter_mut().rev().find(|h| h.kind == HandBackKind::Presentation && h.id == id)
        {
            held.accepted = true;
        }
    }

    /// **Record how the person answered a presentation** (#759): the Agent workspace lists every answered hand-back, not only the kept ones.
    pub fn answer(&mut self, id: &str, answer: &str) {
        if let Some(held) = self.hands.iter().rev().find(|h| h.kind == HandBackKind::Presentation && h.id == id) {
            self.answers.insert(held.key.clone(), answer.to_owned());
        }
    }

    /// **The presentations of one project that were answered, newest first**, each with its answer (#759).
    pub fn answered_in<'a>(&'a self, root: &'a std::path::Path) -> impl Iterator<Item = (&'a HandBack, &'a str)> {
        self.hands.iter().rev().filter(move |h| h.kind == HandBackKind::Presentation && h.root == root).filter_map(|h| {
            self.answers.get(&h.key).map(|answer| (h, answer.as_str()))
        })
    }

    /// **The hand-backs of one project the person kept, newest first**: the rows an Agent workspace offers
    /// Make a benchmark task on.
    pub fn kept_in<'a>(&'a self, root: &'a std::path::Path) -> impl Iterator<Item = &'a HandBack> {
        self.hands.iter().rev().filter(move |h| h.accepted && h.kind == HandBackKind::Presentation && h.root == root)
    }

    /// **Remember the benchmark task drafted from a hand-back**, by its path under the project root.
    pub fn set_draft(&mut self, id: &str, root: &std::path::Path, path: String) {
        if let Some(held) = self
            .hands
            .iter_mut()
            .rev()
            .find(|h| h.kind == HandBackKind::Presentation && h.id == id && h.root == root)
        {
            held.draft = Some(path);
        }
    }

    /// **The benchmark task drafted from the hand-back with this key**, if the person made one: what a kept
    /// wish names in the issue it files.
    pub fn draft_for_key(&self, key: &str) -> Option<&str> {
        self.hands.iter().rev().find(|h| h.key == key).and_then(|h| h.draft.as_deref())
    }

    /// **The hand-back a wish cites**, or nothing.
    ///
    /// **The kind is part of the question**, so `{note: "present-1"}` and
    /// `{presentation: "n1"}` both find nothing — a citation names one kind of hand-back and the
    /// record answers for that kind. There is **no fallback to another map or another project**: a
    /// note's key carries its map file's whole path, and every record carries the project it was
    /// made in, so a citation either names exactly one hand-back the editor watched or it names
    /// none (review of #353, must-fix 1 and 2).
    pub fn cited(
        &self,
        kind: HandBackKind,
        id: &str,
        root: &std::path::Path,
        map: Option<&std::path::Path>,
    ) -> Option<&HandBack> {
        let key = match kind {
            HandBackKind::Presentation => id.to_owned(),
            HandBackKind::Note => note_key(map?, id),
        };
        self.hands
            .iter()
            .rev()
            .find(|h| h.kind == kind && h.key == key && h.root == root)
    }

    /// **The hand-back this citation would have found in another project**, for the refusal: the
    /// id exists, and it is not this project's.
    pub fn elsewhere(&self, kind: HandBackKind, id: &str, root: &std::path::Path) -> Option<&HandBack> {
        self.hands
            .iter()
            .rev()
            .find(|h| h.kind == kind && h.id == id && h.root != root)
    }

    /// **Record a note handed back**, replacing the record this note already has.
    ///
    /// **Replaced, not added**: a note resolved, reopened, and resolved again this session is one
    /// note with one id, and `after` cannot tell the turns apart — so the record keeps the newest
    /// work, and the one-wish rule still sees one hand-back.
    pub fn record_note(
        &mut self,
        root: &std::path::Path,
        map_path: &std::path::Path,
        id: &str,
        title: String,
        operation_ids: Vec<String>,
    ) {
        let key = note_key(map_path, id);
        match self.hands.iter_mut().find(|h| h.kind == HandBackKind::Note && h.key == key) {
            Some(held) => {
                held.title = title;
                held.operation_ids = operation_ids;
            }
            None => self.hands.push(HandBack {
                kind: HandBackKind::Note,
                id: id.to_owned(),
                key,
                root: root.to_path_buf(),
                title,
                specified: Vec::new(),
                operation_ids,
                accepted: false,
                draft: None,
            }),
        }
    }
}


impl Wishes {
    /// **The wishes as `blueprint_state` reports them**: `{id, after, state}` each, oldest first.
    ///
    /// **`state` is the person's answer** (AW-02, #354): `"waiting"` until they open the issue page or
    /// discard the wish, then `"opened"` or `"discarded"`. `opened` means the page was opened — the
    /// editor never posts, so it does not claim an issue exists.
    pub fn state_json(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.queued
                .iter()
                .map(|q| {
                    serde_json::json!({
                        "id": q.wish.id,
                        "after": q.wish.after,
                        "state": q.state.as_str(),
                    })
                })
                .collect(),
        )
    }

    /// **How many wishes are waiting for the person**: the count the status band's chip shows.
    pub fn waiting(&self) -> usize {
        self.queued.iter().filter(|q| q.state == WishState::Waiting).count()
    }

    /// **The first wish still waiting**, which is the row the chip opens the block on.
    pub fn first_waiting(&self) -> Option<&str> {
        self.queued.iter().find(|q| q.state == WishState::Waiting).map(|q| q.wish.id.as_str())
    }

    /// **Whether this hand-back has a wish already** — the rule that keeps wishes worth reading.
    ///
    /// Asked with [`HandBack::key`] rather than with the words the agent sent, so two hand-backs that
    /// a door change once made share an id are still two hand-backs. **An answered wish still counts**:
    /// the person has read that hand-back's wish, so a second one would be the same wish twice.
    pub fn has_wish_for(&self, key: &str) -> bool {
        self.queued.iter().any(|q| q.key == key)
    }

    /// **Take a wish**, numbering it and keeping it waiting behind the ones already there.
    ///
    /// The id counts up from `wish-1`; the order the queue is read in is the order wishes arrived, so
    /// several arriving at once are not lost and are read as they were written.
    pub fn take(&mut self, mut wish: blueprint_model::wish::Wish, key: String, url: String) -> String {
        self.next += 1;
        let id = format!("wish-{}", self.next);
        wish.id = id.clone();
        self.queued.push(QueuedWish {
            wish,
            key,
            url,
            state: WishState::Waiting,
            search: WishSearch::NotAsked,
            asked: String::new(),
            note: None,
        });
        id
    }
}

/// **Whether a note is handed back at all**, whichever of the two states says so.
///
/// **The state, not the time** is what decides this (review of #353, must-fix 3): a note back in the
/// queue, claimed, or rewritten is not handed back, and that is the fact that takes its id out of the
/// baseline. Whether the hand-back was *this session's* is the baseline's question, which the
/// hand-back's own time could not answer — one editor is one process, and two sittings can start in
/// the same second.
fn handed_back(note: &blueprint_model::notes::Note) -> bool {
    matches!(
        note.state,
        blueprint_model::notes::State::Resolved { .. } | blueprint_model::notes::State::Kept { .. }
    )
}

/// **The notes a map's file already held handed back** the first time this session looked at it.
///
/// **`pub`, because the system that holds it in a `Local` is**: a `Local` of a private type makes the
/// system's own signature private, which `private_interfaces` refuses.
#[derive(Default)]
pub struct HandedBackBefore {
    path: std::path::PathBuf,
    ids: std::collections::BTreeSet<String>,
}

/// **Record every note handed back in this session**, so a wish can cite one (#353, review M3).
///
/// # What makes a hand-back this session's
///
/// **The map's file, as this session first read it.** The first pass over a notes file records the
/// notes that were already handed back — they belong to an earlier sitting — and every pass after
/// that records a note the file hands back which was not in that set. An id **leaves** the set on the
/// pass that sees the note is no longer handed back (reopened, sent again, or taken back), so a note
/// resolved last week, reopened and resolved again here is this session's (review of #353,
/// must-fix 3).
///
/// **The note's own time is not the test**, and cannot be: one editor is one process, so two
/// sittings share a start to the second, while a baseline read from the file is exact however fast
/// the reopen and the second resolve follow each other.
///
/// **One reader, so one path.** The notes come from [`crate::notes_view::NotesView`], the editor's
/// own reader of the file, so an agent's `note_resolve` and a person's own are recorded by one code.
pub fn record_handed_back_notes(
    open: Option<Res<crate::project::OpenMap>>,
    project: Option<Res<crate::project::Project>>,
    view: Option<Res<crate::notes_view::NotesView>>,
    mut handbacks: Option<ResMut<HandBacks>>,
    mut seen: Local<Option<HandedBackBefore>>,
    // **The turn ledger** (DL-01, #460): a resolved note ends a turn as a `blueprint_present` does.
    mut ledger: Option<ResMut<crate::turn_ledger::TurnLedger>>,
    client: Option<Res<AgentClient>>,
) {
    // **Every one of these is `Option`**: a build without the editor's own plugins has no notes
    // view and no open map, and in Bevy a missing `Res<T>` panics its system rather than skipping it.
    let (Some(open), Some(project), Some(view), Some(handbacks)) = (open, project, view, handbacks.as_mut())
    else {
        return;
    };
    // **Not looked at yet, so nothing is known.** A file the view has not read is not a map with no
    // notes, and a baseline taken here would be a guess.
    let path = blueprint_model::notes::path_for_map(&open.map_path);
    if view.looked_at() != Some(path.as_path()) {
        return;
    }
    // **This map's own baseline**, made on the first pass over its file: another map's set would
    // make one map's old notes this map's. The first pass only records what was already handed back.
    let fresh = seen.as_ref().is_none_or(|taken| taken.path != path);
    if fresh {
        let ids = view
            .notes()
            .notes
            .iter()
            .filter(|note| handed_back(note))
            .map(|note| note.id.clone())
            .collect();
        *seen = Some(HandedBackBefore { path: path.clone(), ids });
        return;
    }
    // **The set the arm above just guaranteed**, taken by value so the loop has no impossible arm.
    let Some(HandedBackBefore { ids: mut before, .. }) = seen.take() else {
        return;
    };
    for note in &view.notes().notes {
        if !handed_back(note) {
            // **Not handed back any more**: reopened, sent again, or taken back. Whatever it is next
            // is not an earlier session's, so it leaves the baseline.
            before.remove(&note.id);
            continue;
        }
        // **The earlier sitting's**, until this session sees the note stop being handed back — which
        // is the arm above, and is why an id leaves the set.
        if before.contains(&note.id) {
            continue;
        }
        let ops = match &note.state {
            blueprint_model::notes::State::Resolved { ops, .. }
            | blueprint_model::notes::State::Kept { ops, .. } => ops.clone(),
            // [`handed_back`] is the test above; this arm says so rather than panicking.
            _ => continue,
        };
        // **The key is the map file, not the notes file.** A wish cites the open map
        // (`OpenMap::map_path`), so a record keyed on `m.notes.yaml` could never be found by it.
        handbacks.record_note(&project.root, &open.map_path, &note.id, note.text.clone(), ops.clone());
        // **A resolved note is a hand-back too** (DL-01, #460): the turn it ends is recorded with the note's text as its request.
        if let Some(ledger) = ledger.as_mut().filter(|ledger| ledger.collecting()) {
            let log = crate::ops::read_entries(&crate::ops::oplog_path(&project));
            // **What its claim said the result would hold** (#714, NS-19), read from the note's own
            // history, so the turn's questions ask the agent's promise of the picture it made.
            let declared = note.declaration().map(|d| d.statements).unwrap_or_default();
            ledger.hand_back(crate::turn_ledger::HandBackInput {
                kind: HandBackKind::Note,
                id: &note.id,
                title: &note.text,
                summary: "",
                specified: &[],
                inferred: &[],
                check: Vec::new(),
                check_placements: Vec::new(),
                note: Some(&note.text),
                declared: &declared,
                listed: &ops,
                log: &log,
                root: &project.root,
                agent: crate::turn_ledger::agent_of(client.as_deref()),
            });
        }
        // **It is this session's now**, so the baseline cannot claim it again if the clock is read
        // again at the same second.
        before.remove(&note.id);
    }
    // **And it goes back**, with whatever the passes learned.
    *seen = Some(HandedBackBefore { path, ids: before });
}

/// **Who is talking to the editor**, as the MCP client's handshake said: its name and version.
///
/// The editor records it so a wish can carry it without the agent retyping it, and so a wish reads
/// as what one client found hard rather than as an anonymous complaint.
#[derive(Resource, Default)]
pub struct AgentClient(pub Option<ClientName>);

/// One client, as it introduced itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientName {
    pub name: String,
    pub version: String,
}


/// **Take the person's answer**, and keep the result or undo every operation it listed.
///
/// **`false` (N, or Esc) keeps.** That is the safe default for a key that can arrive by reflex, and
/// it is the one answer that changes nothing — so a presentation the person never read costs them
/// nothing.
#[allow(clippy::too_many_arguments)] // a Bevy system's parameters are its queries and resources, one each
fn answer_presentation(
    words: Res<Words>,
    mut confirm: ResMut<crate::confirm::Confirm>,
    mut reply: ResMut<PresentationReply>,
    mut presenting: ResMut<Presenting>,
    mut project: Option<ResMut<crate::project::Project>>,
    mut open: Option<ResMut<crate::project::OpenMap>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut due: Option<ResMut<crate::watch::Due>>,
    mut handbacks: Option<ResMut<HandBacks>>,
    // **The turn ledger** (DL-02, #461): what the person answers is a gold label on the turn the hand-back ended.
    mut ledger: Option<ResMut<crate::turn_ledger::TurnLedger>>,
    // **Whose hands answered** (DL-02, #470): an answer an agent pressed for itself is no verdict of the person's and is never gold.
    hands: Option<Res<crate::hands::Hands>>,
) {
    // The modal's answer (Yes undoes, No keeps) or the block's button, one or the other.
    let replied = match confirm.answer(Asked::Presentation) {
        Some(true) => Some(Reply::Undo),
        Some(false) => Some(Reply::Accept),
        None => reply.0.take(),
    };
    let Some(replied) = replied else {
        return;
    };
    // **Taken here, at the one place an answer becomes state**: a person's own press is gold; an agent's is answered as it always was — the result is
    // kept or taken back, which is what the hand-back asked — and only the *record* of who judged it is withheld (DL-02, #470).
    let of_the_person = hands.is_none_or(|hands| hands.are_the_persons());
    let Some(presented) = presenting.0.as_mut().filter(|presented| presented.answer.is_none()) else {
        return;
    };
    if replied != Reply::Undo {
        let (answer, said) = match replied {
            Reply::Dismiss => ("dismissed", "dismissed the agent's hand-back, keeping its result"),
            _ => ("kept", "kept the agent's result"),
        };
        presented.answer = Some(answer.to_owned());
        // **Only the person's own press is a verdict** (DL-02, #470): an agent's answer still keeps or dismisses the result, and is no label.
        if of_the_person {
            tell_the_ledger(
                ledger.as_deref_mut(),
                project.as_deref(),
                &presented.id,
                if answer == "kept" { crate::turn_ledger::Verdict::Kept } else { crate::turn_ledger::Verdict::Dismissed },
            );
        }
        // **Kept is the one answer that makes a hand-back a task a person can ask for** (BM-07, #417): the
        // person read it and accepted what it made. A dismissal kept the result unread, which proves nothing.
        if let Some(handbacks) = handbacks.as_mut() {
            handbacks.answer(&presented.id, answer);
            if answer == "kept" {
                handbacks.accept(&presented.id);
            }
        }
        if let Some(state) = state.as_mut() {
            state.status.note(said.to_owned());
        }
        return;
    }

    // **Undo all, newest first.** The ids are in the order the agent listed them, and the map's
    // state can only be rewound from its newest change backwards — so the list is reversed, and a
    // refusal stops the walk with the id it stopped at rather than pretending the rest happened.
    let (Some(project), Some(open), Some(state)) = (project.as_mut(), open.as_mut(), state.as_mut())
    else {
        presented.answer = Some("undone — but there is no map open to undo in".to_owned());
        return;
    };
    let mut undone = 0usize;
    let mut stopped: Option<String> = None;
    for id in presented.operation_ids.iter().rev() {
        match undo_logged(project, open, state, id, crate::ops::route::HAND_BACK) {
            Ok(()) => undone += 1,
            Err(why) => {
                stopped = Some(why);
                break;
            }
        }
    }
    // **The screen is drawn again**, through the one flag that means "the map was replaced" — the
    // same path every other undo takes, so an undone turn reaches the viewport.
    if let Some(due) = due.as_mut() {
        due.map_replaced = true;
    }
    if let Some(handbacks) = handbacks.as_mut() {
        handbacks.answer(&presented.id, "undone");
    }
    if let Some(why) = stopped {
        presented.answer = Some(why.clone());
        // **The person pressed Undo all, and a step of it was refused** (review of #461): the answer is still theirs, so the ledger is told.
        if of_the_person {
            tell_the_ledger(ledger.as_deref_mut(), Some(&**project), &presented.id, crate::turn_ledger::Verdict::Undone);
        }
        state.status.problem(why);
        return;
    }
    presented.answer = Some("undone".to_owned());
    if of_the_person {
        tell_the_ledger(ledger.as_deref_mut(), Some(&**project), &presented.id, crate::turn_ledger::Verdict::Undone);
    }
    let count = undone.to_string();
    state.status.note(words.format(UNDID_AGENT, &[("count", count.as_str())]));
}

/// **Tell the turn ledger what the person answered** (DL-02, #461). Only this system calls it, and **only when
/// [`crate::hands::Hands`] says the person's own hands did it** — the modal's keys or the AGENT block's buttons, pressed by a person. An answer an agent
/// pressed for itself over BRP keeps or undoes the result as the hand-back asked and is **no label** (#470), and an agent's `operation_undo` takes a
/// turn back without answering anything, so neither is ever recorded as the person's verdict.
fn tell_the_ledger(
    ledger: Option<&mut crate::turn_ledger::TurnLedger>,
    project: Option<&crate::project::Project>,
    hand_back: &str,
    verdict: crate::turn_ledger::Verdict,
) {
    let (Some(ledger), Some(project)) = (ledger, project) else { return };
    if !ledger.collecting() {
        return;
    }
    let head = crate::ops::read_entries(&crate::ops::oplog_path(project)).iter().map(|entry| entry.seq).max().unwrap_or(0);
    ledger.verdict(hand_back, &project.root, verdict, head);
}

/// **Take one logged change back as the person**, by its operation id, and record the undo in the editor's own history.
///
/// The one body the hand-back's "undo all" walk and the Agent workspace's per-row Undo (NV-10, #387) share: the inverse the log recorded goes
/// through the operation layer, the map is replaced with what it answered, and the project carries the files it wrote. `Err` is the
/// sentence a person reads, naming the change it stopped at.
pub(crate) fn undo_logged(
    project: &mut crate::project::Project,
    open: &mut crate::project::OpenMap,
    state: &mut crate::editor::EditorState,
    id: &str,
    undo_route: &str,
) -> Result<(), String> {
    let mut ctx = crate::ops::Ctx {
        project: Some(project.clone()),
        open: Some(std::mem::replace(open, crate::project::OpenMap::new(blueprint_model::map::Map::default(), std::path::PathBuf::new()))),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        ..crate::ops::Ctx::default()
    };
    let result = crate::ops::undo_by(&mut ctx, Some(id), undo_route);
    if let Some(fresh) = ctx.open.take() {
        *open = fresh;
    }
    crate::editor::carry_changes(project, &mut ctx);
    match result {
        Ok((_, crate::ops::Applied::Done { outcome, operation_id, .. })) => {
            state.record_logged(operation_id, outcome.summary, false);
            Ok(())
        }
        Ok((_, crate::ops::Applied::Refused(e))) | Err(e) => Err(format!("undo stopped at `{id}`: {}", e.0)),
    }
}

/// **A hand-back asked in the AGENT block whose block was closed is asked in the modal instead**, so a question never
/// waits where nobody can see it. The words are the ones the block held.
fn ask_again_when_the_block_closes(
    mut confirm: ResMut<crate::confirm::Confirm>,
    mut presenting: ResMut<Presenting>,
    // **Laid out, not merely spawned** (review of #720): with the block folded to a 0 x 0 node — Zen mode, a collapsed
    // dock — the card is drawn where nobody sees it, so the fallback must fire on the same test `blueprint/present`
    // and the release use.
    block: Query<Option<&bevy::ui::ComputedNode>, With<crate::night_shift::NightShift>>,
) {
    let Some(presented) = presenting.0.as_mut() else { return };
    if !presented.inline || presented.answer.is_some() || block_is_laid_out(&block) || confirm.is_open() {
        return;
    }
    confirm.ask(Asked::Presentation, presented.title.clone(), presented.body.clone(), undo_label(presented.operation_ids.len()), "Keep");
    presented.inline = false;
}

/// **A hand-back the editor is holding until the person's gesture ends** (NS-08, #720).
///
/// `blueprint/present` used to put the question up the moment the agent called it, so a person
/// mid-drag was asked Keep or Undo with their hand still on the view. Iqbal and Bailey (2006,
/// [10.1145/1124772.1124882](https://doi.org/10.1145/1124772.1124882)) measured what that costs: a
/// task interrupted at a random moment takes up to 30% longer to resume, with up to twice the errors,
/// than one interrupted at a boundary. Horvitz (1999,
/// [10.1145/302979.303030](https://doi.org/10.1145/302979.303030)) states the rule taken here — an
/// agent weighs deferring an action to a time when it is less distracting.
///
/// **The one idle clock is the follow's.** [`crate::follow::Following::busy`] is already this editor's
/// answer to "is the person using the view", cleared by the same [`crate::follow::FOLLOW_IDLE_S`] that
/// holds a follow back, so a hand-back and a camera move cannot disagree about whether the person is
/// at work.
///
/// **The words are kept, not just a flag**, because the question is asked later, by a system that did
/// not see the agent's call: a title, a body, the operations' own undo label, and whether the answer
/// belongs in the AGENT block or in the modal.
#[derive(Resource, Default)]
pub struct HeldHandBack(pub Option<HeldAsk>);

/// **One hand-back's own words**, as `Confirm::ask` would have been given them.
#[derive(Clone, Debug, PartialEq)]
pub struct HeldAsk {
    /// **Which `Presenting` this is the question for.** A door change, or a later hand-back, can replace the
    /// record before the hold is released; an ask whose id no longer matches is dropped rather than asked over
    /// somebody else's record.
    pub id: String,
    /// The title the question stands under, and `Presented::title` beside it.
    pub title: String,
    /// The body the person reads, built at the call so it cannot go stale behind a changed log.
    pub body: String,
    /// **`Undo N operations`**: named at the call, from the operations the turn listed.
    pub undo: String,
    /// **Ask it in the AGENT block**, which is where the person asked for hand-backs — re-measured at the ask,
    /// because the block can be folded between the call and the release.
    pub inline: bool,
}

/// **Is the AGENT block laid out at a size a person can read?**
///
/// A node under a folded ancestor — Zen mode, a collapsed dock — is laid out at nought by nought, and a question in
/// it is a question nobody sees. `ComputedNode` is in physical pixels, so the test is against zero and no
/// threshold: a block with any room at all is drawn, and a block with none is not.
///
/// **A block with no `ComputedNode` yet has not been laid out at all**, which is the ordinary state of a block spawned
/// in the frame a question is asked; it is not a folded one, so it counts as room. Only a measured nought is a fold.
///
/// **One name for the rule, read at both ends of a hold** (NS-08, #720): `blueprint/present` decides whether to ask in
/// the block, and `ask_a_held_hand_back` decides again when it asks, because the block can be folded in between.
pub fn block_is_laid_out(blocks: &Query<Option<&bevy::ui::ComputedNode>, With<crate::night_shift::NightShift>>) -> bool {
    blocks.iter().any(sized_to_read)
}

/// **The same rule, asked from a `World`** (NS-15, #723): the cue's Answer presses a button, which runs
/// outside any system's query.
pub fn the_block_is_laid_out(world: &mut World) -> bool {
    let mut blocks = world.query_filtered::<Option<&bevy::ui::ComputedNode>, With<crate::night_shift::NightShift>>();
    blocks.iter(world).any(sized_to_read)
}

/// **Is this block laid out at a size a person can read?** One rule, read at both ends of a hold.
fn sized_to_read(node: Option<&bevy::ui::ComputedNode>) -> bool {
    node.is_none_or(|node| node.size().min_element() > 0.0)
}

/// **Ask a held hand-back on the first frame the person is not working the view and no question is
/// up**, then clear the hold.
///
/// **After [`crate::follow::Following`]'s own clock has been read**, so a gesture whose
/// [`crate::follow::FOLLOW_IDLE_S`] has just run out asks on the same frame the follow may move: one
/// clock, one answer. A question already on screen holds the hand-back rather than replacing it, which
/// is the same rule the second `blueprint/present` meets.
fn ask_a_held_hand_back(
    mut held: ResMut<HeldHandBack>,
    mut confirm: ResMut<crate::confirm::Confirm>,
    mut presenting: ResMut<Presenting>,
    following: Option<Res<crate::follow::Following>>,
    blocks: Query<Option<&bevy::ui::ComputedNode>, With<crate::night_shift::NightShift>>,
    here: Option<Res<crate::night_shift::HandBackHere>>,
) {
    if held.0.is_none() {
        return;
    }
    if following.is_some_and(|following| following.busy()) || confirm.is_open() {
        return;
    }
    let inline = here.is_some_and(|here| here.0) && block_is_laid_out(&blocks);
    let Some((title, body, undo)) = held.0.as_ref().map(|ask| (ask.title.clone(), ask.body.clone(), ask.undo.clone())) else { return };
    release_the_held(&mut held, &mut confirm, &mut presenting, inline, (title, body, undo));
}

/// **Ask the held hand-back now, on the person's own press** (NS-15, #723): the cue's Answer.
///
/// **The same release the idle clock performs**, not a second one: a press is the person asking, so it
/// does not wait on the gesture clock the hold exists for, and the note, the inline choice and the
/// clearing of the hold are the one function's.
pub fn ask_the_held_hand_back(world: &mut World) {
    if world.get_resource::<HeldHandBack>().is_none_or(|held| held.0.is_none()) {
        return;
    }
    let here = world.get_resource::<crate::night_shift::HandBackHere>().is_some_and(|here| here.0);
    let inline = here && the_block_is_laid_out(world);
    let Some(words) = world
        .get_resource::<HeldHandBack>()
        .and_then(|held| held.0.as_ref().map(|ask| (ask.title.clone(), ask.body.clone(), ask.undo.clone())))
    else {
        return;
    };
    world.resource_scope(|rest, mut held: Mut<HeldHandBack>| {
        rest.resource_scope(|rest, mut presenting: Mut<Presenting>| {
            rest.resource_scope(|rest, mut confirm: Mut<crate::confirm::Confirm>| {
                let _ = &rest;
                release_the_held(&mut held, &mut confirm, &mut presenting, inline, words);
            });
        });
    });
}

/// **The one release of a held hand-back**: it goes up now (in the block, or as the modal), and the hold
/// is cleared. A hold whose record has been replaced is dropped rather than asked over somebody else's.
fn release_the_held(
    held: &mut HeldHandBack,
    confirm: &mut crate::confirm::Confirm,
    presenting: &mut Presenting,
    inline: bool,
    (title, body, undo): (String, String, String),
) {
    let Some(ask) = held.0.as_ref() else { return };
    // **The record it was asked for, or nothing.** A door change or a later hand-back replaces `Presenting`; asking
    // this one over another's record would set a flag on a question nobody asked and leave the agent waiting.
    let Some(presented) = presenting.0.as_mut().filter(|presented| presented.id == ask.id) else {
        held.0 = None;
        return;
    };
    // **The block's card is drawn from `Presented::inline`, so that is what a released question turns on**;
    // while it waits, nothing on screen asks, which is the whole point of the hold.
    presented.inline = inline;
    presented.held = false;
    if !inline {
        confirm.ask(Asked::Presentation, title, body, undo, "Keep");
    }
    held.0 = None;
}

/// What the answer that takes a turn back is called, in the modal and in the block.
pub fn undo_label(operations: usize) -> String {
    format!("Undo {operations} operation{}", if operations == 1 { "" } else { "s" })
}
