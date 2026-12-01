//! **The promises a note's claim made, as the checks the after-edit runner asks** (#714, NS-19).
//!
//! A claim may say what its turn will touch (`writes`) and what the finished result will hold
//! (`statements`). Each statement becomes one `bevy_oracle::Check` asked of the turn's record, so a
//! promise is judged by the runner the editor already has — the same loop, transport and `Finding` as
//! `floating` — and there is no second judge and no new operation.
//!
//! # Where the promise is read
//!
//! **From the line, not from the agent.** [`AfterEditQueue`](crate::after_edit::AfterEditQueue) records
//! each queued line's declaration against the line's own `seq`, taken from the note the line was stamped
//! with ([`crate::ops_notes::held_note`]) at the moment it was queued. Both systems that start the checks
//! read it through [`DeclaredForTurns::for_edits`], so the answer is a function of the edits alone: a
//! claim resolved, released or superseded by a second claim cannot make an earlier turn's edit be judged
//! by a later turn's words.
//!
//! **Why not the note held now.** That was the first cut, and it is wrong by construction: the checks run
//! after the agent may have handed the note back, and the run would then ask a different turn's sentences
//! or none at all (review of #714, round two).
//!
//! Research: Yen et al. 2025, 10.1145/3706598.3713822 — what a turn said it would do is what a person
//! commits against, so the question asked of its result must be that turn's own words. Masson et al.
//! 2023, 10.1145/3613904.3642462 — one turn is one revertible unit, so one promise is asked once.

use bevy::prelude::*;
use bevy_oracle::Checks;

use crate::after_edit::AgentEdit;

/// **The statements each owed turn's note declared** (#714, NS-19), by the log line it was written under.
///
/// **A resource rather than a field of [`AgentEdit`]**, because an edit is one log line and carries what
/// the line says; a statement is about the turn, not about the line that opened it, and three tests
/// construct an `AgentEdit` whole. The key is the line's `seq`, which is already how a finding hangs on a
/// step.
#[derive(Resource, Default, Debug)]
pub struct DeclaredForTurns {
    by_seq: std::collections::BTreeMap<u64, Vec<String>>,
}

impl DeclaredForTurns {
    /// **What `note`'s claim declared**, read from the note's own history. Empty for a note nobody
    /// declared anything on, and for a claim that declared nothing.
    pub fn of(notes: &blueprint_model::notes::Notes, note: &str) -> Vec<String> {
        notes.get(note).and_then(|n| n.declaration()).map(|d| d.statements).unwrap_or_default()
    }

    /// Remember what the note the line `seq` was stamped with declared.
    pub fn record(&mut self, seq: u64, statements: Vec<String>) {
        if statements.is_empty() {
            return;
        }
        self.by_seq.insert(seq, statements);
    }

    /// The statements owed for the line `seq`.
    pub fn for_seq(&self, seq: u64) -> Vec<String> {
        self.by_seq.get(&seq).cloned().unwrap_or_default()
    }

    /// **What the turn behind `edits` declared**: every statement of every line's own note, each once, in
    /// the order the lines come.
    ///
    /// **The one reading both production systems make**, so the picture path and the fact-only path cannot
    /// ask different sentences. `None` (no record at all) reads as no promise rather than as an error.
    pub fn for_edits(declared: Option<&DeclaredForTurns>, edits: &[AgentEdit]) -> Vec<String> {
        let Some(declared) = declared else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        for edit in edits {
            for statement in declared.for_seq(edit.seq) {
                if !out.contains(&statement) {
                    out.push(statement);
                }
            }
        }
        out
    }
}

/// **The turn's declared statements as checks**: one per statement, named `declared-1`, `declared-2` in
/// the claim's own order, each about the after picture.
///
/// **A check and not a second runner.** The `checks.yaml` rows are authorable and calibrated; a declared
/// statement is one agent's sentence about one turn, so it cannot be a row of that file — but it is the
/// same question about the same picture, and giving it the same shape is what makes one runner enough.
pub fn declared_checks(statements: &[String]) -> Vec<bevy_oracle::Check> {
    statements
        .iter()
        .enumerate()
        .map(|(at, statement)| declared_check(&crate::turn_questions::declared_id(at), statement))
        .collect()
}

/// **The editor's checks with the turn's declared statements over them**: what the runner is handed, so
/// the promise a note's claim made is asked of the turn it was about.
///
/// A statement's name is `declared-N`, which no `checks.yaml` row may be called (the file's names are
/// words), so a merge never replaces an authored check.
pub fn checks_with_the_turn(checks: Checks, statements: &[String]) -> Checks {
    let declared = declared_checks(statements);
    if declared.is_empty() {
        return checks;
    }
    checks.merged(Checks { checks: declared, ..Checks::default() })
}

/// **One declared statement as a check**: the words the turn's question record carries for it, so a
/// finding here and the label there are about one sentence, and the threshold a check's own default —
/// there is no calibration for a sentence nobody has answered before.
///
/// **It needs the facts and no picture**, which is the one shape both paths that start the checks can
/// satisfy: the facts are the line's own record, always in hand, while the `after` picture exists only on
/// the path that takes a screenshot. A declaration asking for a picture was reported *skipped* on the
/// fact-only path — a promise nobody asked — so the statement is asked of what the turn recorded.
fn declared_check(id: &str, statement: &str) -> bevy_oracle::Check {
    bevy_oracle::Check {
        name: id.to_owned(),
        question: crate::turn_questions::Templates::CURRENT.specified.replace("{}", statement),
        images: Vec::new(),
        facts: true,
        threshold: DECLARED_THRESHOLD,
        after_edit: true,
        calibrations: Vec::new(),
    }
}

/// **The threshold a declared statement's finding is raised at**, before any calibration: the same
/// author's default the shipped checks carry, so one sentence is not held to a bar another is not.
pub const DECLARED_THRESHOLD: f64 = 0.7;
