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
//! # Where the steps come from
//!
//! **The turn's last `plan_set` among its own operations**, never `plan.yaml`: the file is the plan as it
//! stands *now*, and a later turn or a cleared plan would rewrite the steps of this one. The log is the record
//! of what happened, so it is what the turn is read from — the same rule [`crate::steps`] states for the
//! agent's feed.
//!
//! **A turn with no plan is one step**, holding every operation the turn covers, so the middle level is never
//! missing however good or bad the agent's plan was.
//!
//! **A step's status is computed and never written back.** The plan file belongs to the agent; a status the
//! editor kept there would be a second source of truth, and the two would disagree the first time the agent
//! sent a status the editor had already changed.
//!
//! # One record, built once
//!
//! The whole shape is read off the log at the moment the hand-back groups the turn ([`turn_from_log`]), and the
//! group keeps it. The panel and the card then draw words that were already there, so neither reads a file per
//! frame and the two surfaces cannot disagree about what the turn did.

use crate::ops::Entry;

/// **Where a step stands.** Computed from the log when the turn was grouped, and never written to the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    /// Every one of its operations is still in effect.
    Done,
    /// Some of its operations are still in effect and some have been taken back.
    Doing,
    /// Every one of its operations has been taken back since, or it holds none.
    NotStarted,
}

impl StepStatus {
    /// The word the history row and the card print, so the two surfaces cannot disagree.
    pub fn word(self) -> &'static str {
        match self {
            StepStatus::Done => "done",
            StepStatus::Doing => "doing",
            StepStatus::NotStarted => "not started",
        }
    }
}

/// **One operation of the turn, as the log names it.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnLine {
    /// The log line, which is what an undo and the object history ask the operation with.
    pub id: String,
    /// **The log's own sentence** ([`Entry::result`]), verbatim: the row says what the operation said it did,
    /// so a level below the step cannot claim more than the log does.
    pub label: String,
    /// **The step this line sits under**, as an index into [`Turn::steps`].
    pub step: usize,
    /// **The person's own edit, made while the agent worked.** It shows in place and is marked: a person
    /// reading a turn has to know which of its changes were theirs.
    pub mine: bool,
}

/// **One plan step of a turn.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnStep {
    /// The plan item's own words, or — for a turn with no plan — the hand-back's summary.
    pub text: String,
    /// Where the step stands, read from the log ([`StepStatus`]).
    pub status: StepStatus,
}

impl TurnStep {
    /// **How the row reads**: `done: lay the crates in a row`.
    pub fn label(&self) -> String {
        format!("{}: {}", self.status.word(), self.text)
    }
}

/// **A turn, opened: its title, its steps, and the lines under them.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// What the hand-back called the turn, which is the row's title.
    pub title: String,
    /// **The turn's steps**, in the order the agent worked them. Never empty.
    pub steps: Vec<TurnStep>,
    /// **Every line of the turn, in log order**, the person's own included and marked.
    pub lines: Vec<TurnLine>,
}

impl Turn {
    /// **The turn with the person's own edits put back into it**, where [`crate::editor::EditorState::group_turn`]
    /// found them on their stack: the entries between the turn's own, each with how many of the turn's entries the
    /// stack already held. The lines are rebuilt so a person's edit stands between the two operations it fell
    /// between, which is the only place a person can read it as "while the agent worked".
    pub fn with_mine(mut self, mine: &[(usize, String)]) -> Turn {
        // Room for the turn's own lines and the person's, in one pass.
        let mut lines = Vec::with_capacity(self.lines.len() + mine.len());
        let mut work_at = 0;
        let mut mine = mine.to_vec();
        mine.sort_by_key(|(after, _)| *after);
        let mut mine = mine.into_iter().peekable();
        for line in self.lines {
            if line.mine {
                continue;
            }
            while mine.peek().is_some_and(|(after, _)| *after <= work_at) {
                if let Some((_, label)) = mine.next() {
                    lines.push(TurnLine {
                        id: String::new(),
                        label,
                        step: step_of_safe(&self.steps, work_at),
                        mine: true,
                    });
                }
            }
            lines.push(line);
            work_at += 1;
        }
        for (_, label) in mine {
            lines.push(TurnLine { id: String::new(), label, step: step_of_safe(&self.steps, work_at), mine: true });
        }
        self.lines = lines;
        self
    }

    /// The lines under one step, in order.
    pub fn lines_of(&self, step: usize) -> impl Iterator<Item = &TurnLine> {
        self.lines.iter().filter(move |line| line.step == step)
    }

    /// **How many operations the turn did**, which is what its step rows add up to. The plan's own line is
    /// not work — it says what the work would be — so it is not counted.
    pub fn operation_count(&self) -> usize {
        self.lines.len()
    }
}

/// **Read a turn off the log**: the steps its last `plan_set` declared, the work split over them, and the
/// person's own edits between its lines.
///
/// `ids` is the turn's `operation_ids`, in the order the agent listed them; `log` is the operation log, oldest
/// first. **The person's own edits are not here**: a click writes no log line, so where they fell is what the
/// stack knows, and [`Turn::with_mine`] puts them in.
///
/// An id the log does not hold contributes nothing — the door refuses that case before it gets here, and a
/// level built from a line that never happened would be a step nobody can read.
pub fn turn_from_log(title: &str, summary: &str, ids: &[String], log: &[Entry]) -> Turn {
    let lines: Vec<&Entry> = ids.iter().filter_map(|id| log.iter().find(|line| &line.operation_id == id)).collect();
    // **The plan the turn declared**, from the last `plan_set` among its own lines: an agent that re-sent its
    // plan mid-turn is reporting progress on the same steps, not declaring a second plan.
    let declared = lines.iter().rev().find(|line| line.op == "plan_set").map(|line| plan_items(line)).unwrap_or_default();
    // **A step is work, and `plan_set` is how the agent said what the work would be.** A step that listed it
    // would read `declared the plan` over and over at every level, so the split below runs over the other
    // lines only.
    let work = lines.iter().filter(|line| line.op != "plan_set").count();

    let (mut steps, step_of) = if declared.is_empty() {
        // **No plan is one step**, holding everything the turn did (Wang et al. 2024's plan level, with the
        // hand-back's own summary standing in it).
        (vec![TurnStep { text: summary.to_owned(), status: StepStatus::Done }], vec![0; work])
    } else {
        // **Each step takes its share in order.** The log does not say which step a line belongs to, so the
        // split follows the sequence the agent declared — the order the work went in — with the lines left
        // always covering the steps left (Kurlander & Feiner 1988).
        let count = declared.len();
        let mut steps = Vec::with_capacity(count);
        let mut step_of = Vec::with_capacity(work);
        let mut at = 0;
        for (i, text) in declared.into_iter().enumerate() {
            let take = (work - at).div_ceil(count - i);
            step_of.extend(std::iter::repeat_n(i, take));
            at += take;
            steps.push(TurnStep { text, status: StepStatus::Done });
        }
        (steps, step_of)
    };

    // **The turn's own lines, in the order the agent listed them**, each under its step. `plan_set` is not work:
    // it says what the work would be, and the steps are that said properly.
    let mut turn_lines: Vec<TurnLine> = Vec::new();
    let mut work_at = 0;
    for line in ids.iter().filter_map(|id| log.iter().find(|line| &line.operation_id == id)) {
        if line.outcome != "applied" || line.op == "plan_set" {
            continue;
        }
        turn_lines.push(TurnLine {
            id: line.operation_id.clone(),
            label: line.result.clone().unwrap_or_else(|| line.op.clone()),
            step: step_of.get(work_at).copied().unwrap_or(0),
            mine: false,
        });
        work_at += 1;
    }

    set_statuses(&mut turn_lines, &mut steps, log);
    Turn { title: title.to_owned(), steps, lines: turn_lines }
}

/// **Where each step stands, read from the log**: whether the lines under it are still in effect.
///
/// A step whose lines are all in effect is [`StepStatus::Done`]; one whose lines have all been taken back is
/// [`StepStatus::NotStarted`]; one with some of each — the agent's undo reached into it, or the turn was taken
/// back part way — is [`StepStatus::Doing`]. A step holding no line at all has had nothing done to it, so it is
/// `NotStarted` unless it is the only step, which is the whole turn.
///
/// **The state is `ops::chains_of`'s answer**, the same one an undo reads: a change is a chain, and an undo of
/// it flips the chain out of effect. Anything else would be a second opinion about what is standing.
fn set_statuses(lines: &mut [TurnLine], steps: &mut [TurnStep], log: &[Entry]) {
    let applied: Vec<&Entry> = log.iter().filter(|line| line.outcome == "applied").collect();
    let chains = crate::ops::chains_of(applied);
    let standing = |id: &str| chains.chain_of.get(id).is_some_and(|chain| chains.in_effect.contains(chain));
    let only = steps.len() == 1;
    for (i, step) in steps.iter_mut().enumerate() {
        let own: Vec<&TurnLine> = lines.iter().filter(|line| line.step == i && !line.mine).collect();
        let total = own.len();
        step.status = match (own.iter().filter(|line| standing(&line.id)).count(), total) {
            (n, total) if n == total && total > 0 => StepStatus::Done,
            // **A turn of one step with no operation left** is still the whole turn: a plan cleared after the
            // work, or every line taken back, leaves the title standing and nothing to put under it.
            (0, 0) if only => StepStatus::Done,
            (0, _) => StepStatus::NotStarted,
            _ => StepStatus::Doing,
        };
    }
}

/// **The step an operation at turn index `at` falls under**, or the last step: the split is even over the turn's
/// steps, so the index is all a line that is not in [`Turn::lines`] yet needs.
fn step_of_safe(steps: &[TurnStep], at: usize) -> usize {
    if steps.is_empty() {
        return 0;
    }
    at.min(steps.len() - 1)
}

/// **The plan a `plan_set` line wrote**, read from its own parameters: each item's `text`, in the order the
/// agent declared them. `plan_set` replaces the plan whole, so the line's `items` are the steps as they stood
/// when the agent said them.
fn plan_items(line: &Entry) -> Vec<String> {
    line.params
        .get("items")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(|item| item.get("text")?.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}
