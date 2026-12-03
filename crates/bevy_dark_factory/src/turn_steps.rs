//! **A grouped agent turn opens into its steps** (UX-08, #739).
//!
//! A turn is one row on the history and one undo step — which is right for Cmd+Z, and was all a person could
//! see. So an eight-operation turn read `8 changes` and the card listed eight bullets, one per operation: the
//! person could not tell where their own edit fell inside the turn, nor what the agent meant to do.
//!
//! # Levels, because a flat list is not enough
//!
//! Hierarchical history is the standard answer for this. Amulet lists only the top-level command and undoes
//! its children with it (Myers & Kosbie 1996, 10.1145/238386.238526); Chimera decides how many commands one
//! pair of panels summarizes from a user-set granularity, and the sequence actually performed (Kurlander &
//! Feiner 1988, 10.1109/wvl.1988.18020); Tableau's history was culled 61.7% by chunking and undo-as-delete
//! because 17,401 flat items are unreadable (Heer et al. 2008, 10.1109/tvcg.2008.137); Chronicle's readers
//! navigated a two-hour document history in under two minutes a task once it was navigable (Grossman et al.
//! 2010, 10.1145/1866029.1866054). Collapsible panels at the task, step and action levels still left long
//! histories overwhelming to review, so **each level must stay short** (Mozannar et al. 2025,
//! 10.48550/arXiv.2507.22358) — which is why a step lists its operations and nothing deeper. And the plan is
//! the level a reviewer already reads: the agent proposes steps, the person approves them, and the agent
//! acts through them one at a time (Wang et al. 2024, 10.1145/3640543.3645143).
//!
//! # Which step an operation belongs to, read from the agent's own words
//!
//! **Never shared out evenly.** The log does not say that operation 1 was step 1 of three; it says something
//! better. The agent re-sends the WHOLE plan with a status per item (`plan_set`, [`crate::ops_plan`]: items of
//! `{text, status: pending|doing|done|skipped}`) as it works, so **each `plan_set` line in the turn says which
//! step was in progress from that line on**. The rule, and it is the whole rule:
//!
//! 1. Walk the turn's own lines in log order.
//! 2. After each `plan_set`, the **current** step is the one item whose status is `doing` in that plan.
//! 3. An operation belongs to the current step **at the moment it ran**.
//! 4. No `plan_set` yet, no plan with exactly one `doing` item, or a current item the turn's **last** plan does
//!    not name (matched by its text): the operation belongs to **no step**. Those are drawn under one extra row
//!    at the step level reading [`NO_STEP`], in log order, after the steps. **A step is never guessed** — a
//!    history that shows a person which step an operation belonged to must show only what the log holds.
//! 5. A turn that never declared a plan is **one step**, holding every operation, with the hand-back's own
//!    summary as its words.
//!
//! The turn's steps, their order and their words are the **last** plan's items, in its own order.
//!
//! # A step's status is the agent's word, and a taken-back change says so on its own row
//!
//! A step reads the status its item carried in that last plan — `not started`, `in progress`, `done`,
//! `skipped` — and **nothing recomputes it from whether the work still stands**: the plan is what the agent
//! meant to do, and it belongs to the agent. What the log answers is a different question, asked of a different
//! row: an operation a person took back reads `<what it did>, taken back`, by [`crate::ops::standing`] — the one
//! rule for whether a change is in effect, never a second opinion.
//!
//! **The status is computed here and never written back.** A `plan.yaml` this module updated would be a second
//! source of truth for one plan, and the agent and the editor would disagree the first time it sent a status the
//! editor had already changed.
//!
//! # One record, built once
//!
//! The whole shape is read off the log at the moment the hand-back groups the turn ([`turn_from_log`]), and the
//! group keeps it. The panel and the card then draw words that were already there, so neither reads a file per
//! frame and the two surfaces cannot disagree about what the turn did.

use blueprint_model::plan::Status;

use crate::ops::Entry;

/// **The row a turn's operations stand under when the log names no step for them.** Never a guess: see the rule
/// in this module's doc.
pub const NO_STEP: &str = "no step in progress";

/// **Where a step stands, in the agent's own words.** Taken from the item's `status` in the turn's last
/// `plan_set`, and never written back to the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    /// The plan said `pending`.
    NotStarted,
    /// The plan said `doing`.
    InProgress,
    /// The plan said `done`.
    Done,
    /// The plan said `skipped`: dropped without being done.
    Skipped,
}

impl StepStatus {
    /// **The word the history row and the card print**, so the two surfaces cannot disagree.
    pub fn word(self) -> &'static str {
        match self {
            StepStatus::NotStarted => "not started",
            StepStatus::InProgress => "in progress",
            StepStatus::Done => "done",
            StepStatus::Skipped => "skipped",
        }
    }

    /// **The plan's own status, as this reads it** — the crate's vocabulary, not a second one.
    fn of(status: Status) -> StepStatus {
        match status {
            Status::Pending => StepStatus::NotStarted,
            Status::Doing => StepStatus::InProgress,
            Status::Done => StepStatus::Done,
            Status::Skipped => StepStatus::Skipped,
        }
    }
}

/// **One operation of the turn, as the log names it.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnLine {
    /// The log line, which is what an undo and the object history ask the operation with. Empty for a person's
    /// own entry, which writes no line.
    pub id: String,
    /// **The log's own sentence** ([`Entry::result`]), verbatim: the row says what the operation said it did,
    /// so a level below the step cannot claim more than the log does.
    pub label: String,
    /// **The step this line sits under**, as an index into [`Turn::steps`], or `None` when the log named no step
    /// for it ([`NO_STEP`]).
    pub step: Option<usize>,
    /// **The person's own edit, made while the agent worked.** It shows in place and is marked: a person
    /// reading a turn has to know which of its changes were theirs.
    pub mine: bool,
    /// **Whether the change is still in effect**, by [`crate::ops::standing`], read when the turn was grouped.
    /// A line that no longer stands says so on its own row; its step does not change.
    pub stands: bool,
}

impl TurnLine {
    /// **How the row reads**: the log's sentence, `, taken back` when the change is gone, and the person's own
    /// marker when it was theirs.
    pub fn label(&self) -> String {
        if self.mine {
            return format!("{MINE_DURING_TURN}: {}  · you", self.label);
        }
        if self.stands { self.label.clone() } else { taken_back(&self.label) }
    }
}

/// **The words a change or a turn that is gone is marked with**, after a comma: the one phrase the history's operation rows and the Agent
/// workspace's answered hand-backs (#759) both say, so a person reads the same thing in both.
pub const TAKEN_BACK: &str = "taken back";

/// **`label`, marked as taken back**: `put a crate at (4, 1), taken back`.
pub fn taken_back(label: &str) -> String {
    format!("{label}, {TAKEN_BACK}")
}

/// **A whole turn's words, marked by how much of it still stands** (#759): the title alone when every change stands, [`taken_back`] when none
/// does, and `<n> of <m> changes taken back` between. `of` is how many changes the turn listed; a turn that listed none stands, because
/// nothing of it can be gone.
pub fn turn_label(title: &str, standing: usize, of: usize) -> String {
    let gone = of.saturating_sub(standing);
    if gone == 0 {
        title.to_owned()
    } else if standing == 0 {
        taken_back(title)
    } else {
        format!("{title}, {gone} of {of} changes {TAKEN_BACK}")
    }
}

/// **How a person's own edit reads inside a turn**, verbatim from the issue's own words: the turn shows it in
/// place and marks it, so the person can tell their change from the agent's.
pub const MINE_DURING_TURN: &str = "mine, during turn";

/// **One plan step of a turn.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnStep {
    /// The plan item's own words, or — for a turn with no plan — the hand-back's summary.
    pub text: String,
    /// The item's status in the turn's last plan ([`StepStatus`]).
    pub status: StepStatus,
}

impl TurnStep {
    /// **How the row reads**: `in progress: lay the crates in a row`.
    pub fn label(&self) -> String {
        format!("{}: {}", self.status.word(), self.text)
    }
}

/// **A turn, opened: its title, its steps, and the lines under them.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// What the hand-back called the turn, which is the row's title.
    pub title: String,
    /// **The turn's steps**, in the last plan's own order. Never empty.
    pub steps: Vec<TurnStep>,
    /// **Every line of the turn in the order it happened**, the person's own included and marked.
    pub lines: Vec<TurnLine>,
    /// **The turn's own log lines, in log order**, `plan_set` included: where a person's edit fell is counted
    /// against these, because the stack counted the turn's entries and the plan is one of them.
    named: Vec<String>,
}

impl Turn {
    /// The lines under one step, in order.
    pub fn lines_of(&self, step: usize) -> impl Iterator<Item = &TurnLine> {
        self.lines.iter().filter(move |line| line.step == Some(step))
    }

    /// **The lines the log named no step for**, in order: the [`NO_STEP`] row's own.
    pub fn lines_without_a_step(&self) -> impl Iterator<Item = &TurnLine> {
        self.lines.iter().filter(|line| line.step.is_none())
    }

    /// **How many operations the turn did**, which is what its step rows add up to. The plan's own line is not
    /// work — it says what the work would be — and a person's edit is not the agent's work, so neither counts.
    pub fn operation_count(&self) -> usize {
        self.lines.iter().filter(|line| !line.mine).count()
    }

    /// **The turn with the person's own edits put back into it**, where `crate::editor::EditorState::group_turn`
    /// found them on their stack: the entries between the turn's own, each with **how many of the turn's own
    /// entries the stack already held** when the person made it.
    ///
    /// **A person's edit keeps its place between the lines it fell between**, under the same row as the operation
    /// that followed it — or, when nothing followed it in the turn, under the row of the last one. That is
    /// "whatever row that line is under", and it never moves an edit into a step the log did not put it in.
    pub fn with_mine(mut self, mine: &[(usize, String)]) -> Turn {
        let mut mine = mine.to_vec();
        mine.sort_by_key(|(after, _)| *after);
        let mut mine = mine.into_iter().peekable();
        // **The rows the turn's own entries stand under**, so a person's edit can take the row of the operation
        // that followed it. `plan_set`'s own line holds no row.
        let step_of_named: Vec<Option<usize>> = self
            .named
            .iter()
            .map(|id| self.lines.iter().find(|line| line.id == *id).and_then(|line| line.step))
            .collect();
        let by_id: Vec<Option<TurnLine>> = self
            .named
            .iter()
            .map(|id| self.lines.iter().find(|line| line.id == *id).cloned())
            .collect();

        let mut lines: Vec<TurnLine> = Vec::with_capacity(self.lines.len() + mine.len());
        for (consumed, row) in by_id.into_iter().enumerate() {
            while mine.peek().is_some_and(|(after, _)| *after <= consumed) {
                let Some((_, label)) = mine.next() else { break };
                lines.push(TurnLine {
                    id: String::new(),
                    label,
                    step: row_step(&step_of_named, consumed),
                    mine: true,
                    stands: true,
                });
            }
            if let Some(line) = row {
                lines.push(line);
            }
        }
        // **An edit after the turn's last entry** is still inside the turn, so it goes last, under the last row.
        for (_, label) in mine {
            lines.push(TurnLine {
                id: String::new(),
                label,
                step: row_step(&step_of_named, step_of_named.len()),
                mine: true,
                stands: true,
            });
        }
        self.lines = lines;
        self
    }
}

/// **The row a person's edit stands under**: the first step named at or after `at`, else the last one named
/// before it, else `None` — which is the [`NO_STEP`] row, and the honest answer when the log named no step.
fn row_step(step_of_named: &[Option<usize>], at: usize) -> Option<usize> {
    step_of_named
        .iter()
        .skip(at)
        .find_map(|step| *step)
        .or_else(|| step_of_named.iter().take(at).rev().find_map(|step| *step))
}

/// **Read a turn off the log**: the steps its plans declared, which step each operation ran under, and whether
/// each still stands.
///
/// `ids` is the turn's `operation_ids`; `log` is the operation log, oldest first. An id the log does not hold
/// contributes nothing — the door refuses that case before it gets here, and a level built from a line that
/// never happened would be a step nobody can read.
///
/// **The person's own edits are not here**: a click writes no log line, so where they fell is what the stack
/// knows, and [`Turn::with_mine`] puts them in.
pub fn turn_from_log(title: &str, summary: &str, ids: &[String], log: &[Entry]) -> Turn {
    // **The turn's own lines, in log order.** `ids` is the order the agent listed them, which is not
    // necessarily the order they happened.
    let mut at: Vec<usize> = ids.iter().filter_map(|id| log.iter().position(|line| &line.operation_id == id)).collect();
    at.sort_unstable();
    at.dedup();
    let named: Vec<String> = at.iter().filter_map(|i| log.get(*i)).map(|line| line.operation_id.clone()).collect();
    let in_order: Vec<&Entry> = at.iter().filter_map(|i| log.get(*i)).collect();

    // **The turn's steps are its LAST plan's items**, in that plan's own order, with that plan's own words.
    let last = in_order.iter().rev().find(|line| line.op == "plan_set").map(|line| plan_items(line));
    let (steps, declared): (Vec<TurnStep>, Option<Vec<String>>) = match last {
        Some(items) if !items.is_empty() => (
            items.iter().map(|(text, status)| TurnStep { text: text.clone(), status: StepStatus::of(*status) }).collect(),
            Some(items.into_iter().map(|(text, _)| text).collect()),
        ),
        // **A turn that never declared a plan is one step**, holding everything the turn did, with the hand-back's
        // own summary standing in the plan's place (Wang et al. 2024's plan level, with nothing to read there).
        _ => (vec![TurnStep { text: summary.to_owned(), status: StepStatus::Done }], None),
    };

    // **Which step each operation ran under, from the plan in force when it ran.**
    let mut current: Option<String> = None;
    let mut lines: Vec<TurnLine> = Vec::with_capacity(in_order.len());
    for line in &in_order {
        if line.op == "plan_set" {
            current = doing_item(line);
            continue;
        }
        if line.outcome != "applied" {
            continue;
        }
        let step = match &declared {
            // **A turn with no plan at all**: its one step holds every operation.
            None => Some(0),
            // **The rule**: the current step, and only when the turn's last plan names that item still. Never a
            // guess — `None` draws the row under [`NO_STEP`].
            Some(texts) => current.as_ref().and_then(|text| texts.iter().position(|named| named == text)),
        };
        lines.push(TurnLine {
            id: line.operation_id.clone(),
            label: line.result.clone().unwrap_or_else(|| line.op.clone()),
            step,
            mine: false,
            stands: true,
        });
    }

    // **Whether each change is still in effect**, asked once of the one rule (#738, UX-07): a person's Cmd+Z
    // during the turn is exactly what the `, taken back` mark is for.
    let asked: Vec<String> = lines.iter().map(|line| line.id.clone()).collect();
    let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
    let standing = crate::ops::standing(log, &asked);
    for (line, standing) in lines.iter_mut().zip(standing) {
        line.stands = standing.stands;
    }

    Turn { title: title.to_owned(), steps, lines, named }
}

/// **The one item a plan says is in progress**, by its text — `None` when the plan names none or more than one.
/// A plan with two `doing` items is a plan that does not say which step it is on, and guessing between them is
/// what this module refuses to do.
fn doing_item(line: &Entry) -> Option<String> {
    let items = plan_items(line);
    let mut doing = items.iter().filter(|(_, status)| *status == Status::Doing);
    let first = doing.next()?;
    doing.next().is_none().then(|| first.0.clone())
}

/// **The plan a `plan_set` line wrote**, read from its own parameters: each item's text and status, in the order
/// the agent declared them. `plan_set` replaces the plan whole, so the line's `items` are the plan as it stood
/// when the agent said it.
fn plan_items(line: &Entry) -> Vec<(String, Status)> {
    line.params
        .get("items")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let text = item.get("text")?.as_str()?.to_owned();
                    let status = item
                        .get("status")
                        .and_then(|status| serde_json::from_value::<Status>(status.clone()).ok())
                        .unwrap_or_default();
                    Some((text, status))
                })
                .collect()
        })
        .unwrap_or_default()
}
