//! **One table, for every question about what an undo would cost** (UX-09, #743).
//!
//! Two presses in this editor ask the same thing and used to answer it nowhere. **A jump** into the history
//! takes back every entry above its target, the person's own included, and said nothing about the price
//! before it ran. **A step's undo** may be refused because a later change stands on its ground, and the
//! refusal is one sentence a person has to parse. Both need the same block: the changes at stake, one row
//! each, **with who made it**.
//!
//! # Why the price has to be shown
//!
//! Selective undo buys the person control at a cost. Raw-TLX workload ran from 43.5 (selective undo) to 31.9
//! (world undo) — Rasch et al. 2024, 10.1145/3613904.3642864 — so the finer grain is the harder one to
//! think about, and the answer is to make its consequences visible rather than to take the power away.
//! Seifried et al. 2012 (10.1145/2207676.2208690) measured regional undo producing the result participants
//! expected in 86% of all cases, against 47% for personal undo and 22% for global undo: people are right
//! about their own edit and wrong about the world's. So the table says **whose** each change is, never only
//! what it did.
//!
//! And a conflict shown once is what makes selective undo pay for itself: Azurite's interactive conflict
//! dialog halved backtracking time, 386.3 s against 768.8 s (p < 0.01) — Yoon & Myers 2015,
//! 10.1109/icse.2015.43. The refuse policy the rows explain is Prakash & Knister 1992,
//! 10.1145/143457.143527: an operation cannot be undone if it conflicts with a later operation unless that
//! one is undone first.
//!
//! # A plain-data input, because two lanes draw it
//!
//! `Asked` holds a [`Question`]: a title, the rows ([`Blocker`] — words and an author, nothing else), and
//! what the question is about. UX-10's `undo_ask` row draws the same block from the same list, so the two
//! questions cannot come to describe one conflict two ways.
//!
//! **Short by construction.** A long turn's table would be a wall of rows in a panel, which is the failure
//! Mozannar et al. 2025 (10.48550/arXiv.2507.22358) measured for a history that never summarises: each
//! level has to stay short. So the jump's table lists **the turn's steps rather than its operations**, and
//! [`draw`] cuts the list at [`MOST_ROWS`], naming the count it left out.

use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::ops::Source;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// **How many rows the table draws before it summarises the rest.**
///
/// The Map inspector is 381 px wide at the shipped scale and a row is one line: twelve is a little over an
/// inch of panel, which is a table a person reads rather than scrolls past. A turn of forty operations is
/// twelve rows here because its steps are what it lists.
pub const MOST_ROWS: usize = 12;

/// **The view the bar is drawn from** (`src/views/history_blockers.yaml`).
const BAR_VIEW: &str = "history_blockers";

/// **What the module says in Rust**: a row of the table and the count it left out.
const ROW_WORD: Word = Word("history_blockers.row(what, who)");
const MORE_WORD: Word = Word("history_blockers.more(count)");
const REQUIRED_WORDS: &[Word] = &[ROW_WORD, MORE_WORD];

/// **The table's component**, so a test — and the next lane's ask row — can find the block it drew.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct BlockerTable;

/// **Who made a change**, as the table says it. Never inferred from a footprint: the log's own `source`, or
/// the stack's own `agent` flag, says who did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// A person at the keyboard.
    You,
    /// An agent, over BRP or MCP.
    TheAgent,
    /// A change whose record does not say — a line written before the log carried a source.
    Unknown,
}

impl Who {
    /// **The words on the row.**
    pub fn word(self) -> &'static str {
        match self {
            Who::You => "you",
            Who::TheAgent => crate::follow::THE_AGENT,
            Who::Unknown => "who cannot be read",
        }
    }

    /// **Who a log line says made it.**
    pub fn of(source: Option<Source>) -> Who {
        match source {
            Some(Source::Human) => Who::You,
            Some(Source::Agent) => Who::TheAgent,
            None => Who::Unknown,
        }
    }
}

/// **One row of the table**: the change, in the words the history already uses, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocker {
    /// What the change was — a history row's own label, never a second description of it.
    pub what: String,
    /// Who made it.
    pub who: Who,
}

impl Blocker {
    /// A row from its two halves.
    pub fn new(what: impl Into<String>, who: Who) -> Blocker {
        Blocker { what: what.into(), who }
    }
}

/// **A row from one of the log's blockers**: what the change did, the ground it shares, and whose it is.
///
/// The words are the log's own (`Entry::result`) plus [`crate::ops::NamedBlocker::shares`], which is what a
/// refusal's sentence names — so a row and the sentence a person may read instead of it describe one conflict.
pub fn from_the_log(blocker: &crate::ops::NamedBlocker) -> Blocker {
    Blocker::new(format!("{} ({})", blocker.says, blocker.shares), Who::of(Some(blocker.source)))
}

/// **The rows a table draws, and how many it left out.**
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// The rows drawn.
    pub shown: Vec<Blocker>,
    /// How many there were beyond them.
    pub left_out: usize,
}

/// **Cut a list to [`MOST_ROWS`]**, keeping its own order, and say how many were left out.
///
/// A list comes to this newest-first, so the cut keeps what the person is deciding about: a jump takes back
/// the most recent changes, and the changes in a step's way are its newest.
pub fn draw(rows: Vec<Blocker>) -> Drawn {
    let left_out = rows.len().saturating_sub(MOST_ROWS);
    let mut shown = rows;
    shown.truncate(MOST_ROWS);
    Drawn { shown, left_out }
}

/// **What a question is about**, so an answer knows what it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// **A jump to a history position**: the table is the price of it, and the answer is the jump.
    Jump {
        /// The position clicked.
        target: usize,
    },
    /// **A step's undo that was refused**: the table is what stands in the way, and the answer is to take one
    /// of those back first — the editor does nothing on the answer, because the way out is another change.
    RefusedStep {
        /// The history position of the turn.
        position: usize,
        /// Which of its steps, or `None` for the row of operations the log named no step for.
        step: Option<usize>,
    },
}

/// **One question the table is showing.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The block's heading: what the rows are to the person.
    pub title: String,
    /// What the question is about.
    pub about: About,
    /// The rows, newest first, at most [`MOST_ROWS`] of them.
    pub rows: Vec<Blocker>,
    /// How many rows the table left out.
    pub left_out: usize,
    /// **The stacks' depths when it was asked.** A question about a history that has since moved is not the
    /// question any more: `EditorState::undo_depth`/`redo_depth` are compared before an answer is taken.
    pub asked_at: (usize, usize),
}

impl Question {
    /// **A table of the changes a jump would take back**, newest first.
    pub fn for_a_jump(target: usize, rows: Vec<Blocker>, asked_at: (usize, usize)) -> Question {
        let Drawn { shown, left_out } = draw(rows.clone());
        Question {
            title: format!("the jump would take back {}", crate::editor::changes_word(rows.len())),
            about: About::Jump { target },
            rows: shown,
            left_out,
            asked_at,
        }
    }

    /// **A table of the changes standing in the way of a step's undo**, newest first.
    pub fn for_a_refused_step(position: usize, step: Option<usize>, rows: Vec<Blocker>, asked_at: (usize, usize)) -> Question {
        let Drawn { shown, left_out } = draw(rows.clone());
        Question {
            title: match rows.len() {
                0 => "nothing else is in the way".to_owned(),
                n => format!("{} in the way", crate::editor::changes_word(n)),
            },
            about: About::RefusedStep { position, step },
            rows: shown,
            left_out,
            asked_at,
        }
    }
}

/// **The step the person pressed, waiting for "Undo step"** (UX-09, #743).
///
/// A step's row is a **pick**, not an act: an undo is the one press whose price a person has not read, and a
/// row they clicked to read is not a decision to undo it. The bar under the history says which step is picked
/// and draws the button that does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedStep {
    /// The history position holding the turn.
    pub position: usize,
    /// Which of the turn's steps, or `None` for the row of operations the log named no step for.
    pub step: Option<usize>,
    /// The step's own row, as the list draws it.
    pub label: String,
    /// **The stacks' depths when it was picked**: a step of a history that has since moved is not the step
    /// the person pressed, so the pick is dropped rather than answered.
    pub asked_at: (usize, usize),
}

/// **The picked step, if there is one.** One at a time, like [`Asked`].
#[derive(Resource, Default)]
pub struct Picked(pub Option<PickedStep>);

/// **The block under the history list** that says what is picked and what a press would cost.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct StepBar;

/// **The "Undo step" button** of the bar, so the press that answers a pick can be told from every other
/// button.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct UndoStepButton;

/// **The question on screen, if one is up.** A resource rather than a panel's local state, because the
/// answer is taken by a click observer that lives in another system and the table is drawn by a third.
#[derive(Resource, Default)]
pub struct Asked(pub Option<Question>);

impl Asked {
    /// **Put the question up**, replacing one already there: only one table is ever on screen, about the one
    /// thing the person pressed last.
    pub fn ask(&mut self, question: Question) {
        self.0 = Some(question);
    }

    /// **Take the question down.**
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// **Is this a question about that jump?** — and the same question, not one asked of a history that has
    /// moved since.
    pub fn jump_asked(&self, target: usize, depth: (usize, usize)) -> bool {
        matches!(&self.0, Some(q) if q.about == About::Jump { target } && q.asked_at == depth)
    }
}

/// **The bar's bundle**, spawned under the history list: empty until a step is picked or a question is asked.
/// Its view is mounted in it by [`mount_the_bar`].
pub fn step_bar() -> impl Bundle {
    (StepBar, Name::new("step bar"), crate::agent_marks::mount_node())
}

/// **The plugin**: the pick and the question, the bar's source and its marks.
pub struct HistoryBlockersPlugin;

impl Plugin for HistoryBlockersPlugin {
    fn build(&self, app: &mut App) {
        crate::agent_marks::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<BlockerTable>("history_blockers_table")
            .view_mark::<StepPickedLabel>("history_blockers_picked")
            .view_mark::<UndoStepButton>("history_blockers_undo_step");
        app.add_view_source("history_blockers_bar", bar_state);
        app.init_resource::<Asked>().init_resource::<Picked>().add_systems(
            Update,
            (drop_the_stale, mount_the_bar.after(crate::view_host::sync_views).before(ViewSet::Bind))
                .chain()
                .run_if(in_state(crate::screen::Screen::Editor)),
        );
    }
}

/// **A pick or a question about a history that has moved since is dropped**, because both name positions of the stacks as they stood.
fn drop_the_stale(state: Res<crate::editor::EditorState>, mut asked: ResMut<Asked>, mut picked: ResMut<Picked>) {
    let depth = (state.undo_depth(), state.redo_depth());
    if picked.0.as_ref().is_some_and(|p| p.asked_at != depth) {
        picked.0 = None;
    }
    if asked.0.as_ref().is_some_and(|q| q.asked_at != depth) {
        asked.0 = None;
    }
}

/// **Give each bar its view**, from `Update` after the views are read: a root spawned before any view is read is never built.
fn mount_the_bar(mut commands: Commands, bars: Query<Entity, Added<StepBar>>) {
    for bar in &bars {
        commands.entity(bar).insert(ViewRoot { view: BAR_VIEW.to_owned() });
    }
}

/// **What the bar reads**: the picked step, and the table of the question on screen.
fn bar_state(picked: Res<Picked>, asked: Res<Asked>, words: Res<Words>) -> Value {
    let pick_label = picked.0.as_ref().map(|p| p.label.clone());
    let question = asked.0.as_ref();
    let rows: Vec<Value> = question
        .map(|q| {
            q.rows
                .iter()
                .enumerate()
                .map(|(n, row)| json!({ "n": n, "label": words.format(ROW_WORD, &[("what", row.what.as_str()), ("who", row.who.word())]) }))
                .collect()
        })
        .unwrap_or_default();
    let left_out = question.map_or(0, |q| q.left_out);
    json!({
        "has_pick": pick_label.is_some(),
        "pick_label": pick_label.unwrap_or_default(),
        "has_question": question.is_some(),
        "title": question.map(|q| q.title.to_uppercase()).unwrap_or_default(),
        "has_rows": !rows.is_empty(),
        "rows": rows,
        "has_more": left_out > 0,
        "more": words.format(MORE_WORD, &[("count", &left_out.to_string())]),
    })
}

/// **The picked step's words in the bar**, so a test finds what the bar says is picked.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct StepPickedLabel;
