//! **An agent asks before it takes back a person's change** (#744, UX-10).
//!
//! An agent's undo by id used to take whatever line it named, a person's included, and `edit.undo` over
//! `blueprint/run_command` pressed the person's own Cmd+Z. The untargeted undo already refuses a person's line
//! (#530); this closes the two doors left: **a change a person made is taken back by an agent only after the
//! person said yes to a question the agent asked.**
//!
//! # The rule, and where it stands
//!
//! - **`undo_ask`** is the agent's question: `operation_id` names the person's change, `question` is what it
//!   wants to say. It changes nothing and is logged like any operation, so how often agents try this is readable
//!   from the log. It is refused for a change the agent made itself (no ask is needed) and while a question about
//!   the same change is already waiting.
//! - **`undo_answer`** is the person's answer, `yes` or `no`, and only a person's: an agent's call is refused.
//!   The AGENT block's row ([`crate::undo_ask_view`]) is the button that dispatches it.
//! - **The answer belongs to the line it was asked about.** `standing` reads the log: the newest ask or answer
//!   written *after* the change's newest line decides. A new line of the person's on the same change (a redo, say)
//!   is newer than the answer and asks again, and a second `undo_ask` takes back a yes the agent did not use.
//! - **Two doors read the one rule**: [`crate::ops::undo_target`] for the id form of `blueprint/operation_undo`
//!   (and every other caller that undoes as an agent), and `blueprint/run_command`'s `edit.undo`
//!   ([`crate::ops_brp`]), which asks `newest_line_standing` about the newest entry of the person's stack.
//!
//! No state is kept beside the log: an ask and its answer are lines in it, and the AGENT block reads them back
//! ([`pending`]).
//!
//! # Research
//!
//! - Tanagra waits for the designer to edit the level rather than override the person (Smith et al. 2010,
//!   10.1145/1822348.1822376).
//! - Azurite's selective undo shows the conflict once and lets the user choose (Yoon & Myers 2015,
//!   10.1109/icse.2015.43).
//! - An undo system can warn the user where commands do not commute, possibly suggesting alternatives (Abowd & Dix
//!   1992, 10.1016/0953-5438(92)90021-7).
//! - Almost half of respondents (40% and 45% in two scenarios) expected an undo to be confirmed before it was
//!   executed (Nuss 2016).

use std::collections::HashMap;

use blueprint_model::problem::{Detail, Location};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ops::{Ctx, Entry, Footprint, Operation, Outcome, Refusal, Shown, Source, Undo};
use crate::project::Project;

/// The agent's question, by its name in the registry and the log.
pub const ASK: &str = "undo_ask";
/// The person's answer.
pub const ANSWER: &str = "undo_answer";
/// The answer that lets the undo through.
pub const YES: &str = "yes";
/// The answer that leaves the change.
pub const NO: &str = "no";
/// **How long a question may be**, in characters: it is read in a row of the AGENT block, not a paragraph.
pub const QUESTION_MAX_CHARS: usize = 240;

/// **Where an agent's right to take a person's change back stands**, read from the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nobody asked since the change's newest line.
    NotAsked,
    /// Asked, and the person has not answered.
    Waiting,
    /// The person said yes.
    Yes,
    /// The person said no.
    No,
}

/// **One line an undo would take, and who made it** — a row of the table the AGENT block shows beside the question.
///
/// Plain data, so the table can be built where the log is read and drawn where the person looks, and so a later
/// blocker-table component can take it over without this module knowing how it is drawn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerRow {
    /// The line's id, which the agent and the log cite.
    pub operation_id: String,
    /// The operation's name.
    pub op: String,
    /// Who made it, in words: `a person` or `an agent`.
    pub who: String,
    /// What it did, as the log's own sentence says it.
    pub said: String,
}

/// **The lines an undo would take, with who made each** (UX-06's table, as plain data).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerTable {
    /// One row per line, newest first.
    pub rows: Vec<BlockerRow>,
}

impl BlockerTable {
    /// **The table for the one line an undo by id would take.**
    pub fn of_line(line: &Entry) -> BlockerTable {
        BlockerTable {
            rows: vec![BlockerRow {
                operation_id: line.operation_id.clone(),
                op: line.op.clone(),
                who: crate::ops_brp::standing_who(Some(line.source)).unwrap_or("someone").to_owned(),
                said: line.result.clone().unwrap_or_else(|| line.op.clone()),
            }],
        }
    }
}

/// **A question standing on the AGENT block**: the ask's own line, the change it is about, and the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAsk {
    /// The `undo_ask` line.
    pub ask: String,
    /// **The change's newest line**: the id the person's answer names.
    pub target: String,
    /// What the agent wrote with it, empty when it wrote nothing.
    pub question: String,
    /// The lines the undo would take, with who made each.
    pub table: BlockerTable,
}

/// **The newest ask or answer about a chain, written after the chain's newest line**, or `None`.
///
/// `asks` is the log's `undo_ask` and `undo_answer` lines in the order written; `chain_of` maps a line's id to its
/// chain's id ([`crate::ops::chains_of`]), so an ask that names any line of a change is about the whole change.
fn latest_word<'a>(asks: &'a [Entry], chain_of: &HashMap<&str, &str>, chain: &str, newest_seq: u64) -> Option<&'a Entry> {
    asks.iter()
        .rfind(|e| e.seq > newest_seq && asked_about(e).and_then(|id| chain_of.get(id)).is_some_and(|c| *c == chain))
}

fn asked_about(e: &Entry) -> Option<&str> {
    e.params.get("operation_id").and_then(serde_json::Value::as_str)
}

/// **Where an agent's right to take this chain's newest line back stands.**
pub(crate) fn standing(asks: &[Entry], chain_of: &HashMap<&str, &str>, chain: &str, newest_seq: u64) -> Standing {
    match latest_word(asks, chain_of, chain, newest_seq) {
        None => Standing::NotAsked,
        Some(e) if e.op == ASK => Standing::Waiting,
        Some(e) if e.params.get("answer").and_then(serde_json::Value::as_str) == Some(YES) => Standing::Yes,
        Some(_) => Standing::No,
    }
}

/// **What an agent is told when its undo of a person's line is held, and what to do about it**: the sentence and the fix.
fn held_words(line: &Entry, standing: Standing) -> (String, String) {
    let id = &line.operation_id;
    match standing {
        Standing::NotAsked => (
            format!("`{id}` is a person's change ({}), and an agent does not take a person's change back unasked. Nothing was changed.", line.op),
            format!("call `undo_ask` with `operation_id` `{id}` and a `question`; the person answers in the AGENT block, and a yes lets this undo through"),
        ),
        Standing::Waiting => (
            format!("`{id}` is a person's change, and the person has not answered your `undo_ask` about it yet (not answered). Nothing was changed."),
            "wait: the question stands in the AGENT block until the person answers; read `blueprint_read_oplog` for the `undo_answer`".to_owned(),
        ),
        Standing::No => (
            format!("the person answered no to your `undo_ask` about `{id}`, so it stays. Nothing was changed."),
            "leave it as it is; ask again with `undo_ask` only if something has changed that the person could not have known".to_owned(),
        ),
        // A yes is no hold; the callers test for it first.
        Standing::Yes => (format!("the person said yes about `{id}`."), String::new()),
    }
}

/// **The refusal for an agent's undo of a person's line**, which says what to do: ask.
pub(crate) fn refusal(line: &Entry, standing: Standing) -> Refusal {
    let (what, fix) = held_words(line, standing);
    // The way through is in the sentence itself: an agent that reads only the refusal's text is told what to do.
    Refusal::with(format!("{what} To go on: {fix}."), Detail::default().at(Location::entity(line.operation_id.clone())))
}

/// **Whether `edit.undo` from an agent is held, and the sentence that says why** (#744).
///
/// `edit.undo` presses the person's own Cmd+Z, so it takes whatever is newest on the person's stack. When that is not the
/// agent's own entry the press is held unless the person said yes to an `undo_ask` about that entry's line. An entry that
/// names no log line (a click's placement, a group) cannot be asked about, so it is held without a way through: the person
/// takes it back.
pub(crate) fn edit_undo_hold(state: &crate::editor::EditorState, project: Option<&Project>) -> Option<String> {
    if state.undo_depth() == 0 || crate::night_shift::newest_is_the_agents(state) {
        return None;
    }
    let Some(line) = state.newest_undo_line() else {
        return Some(
            "the newest entry on the undo stack is the person's, and no line of the log names it, so an agent cannot ask about it. \
             A person takes it back with Cmd+Z. Nothing was undone."
                .to_owned(),
        );
    };
    let Some(project) = project else { return Some("no project is open, so the log cannot say whether the person agreed. Nothing was undone.".to_owned()) };
    match newest_line_standing(project, line) {
        Err(why) => Some(why.0),
        Ok(None) => Some(format!("the log holds no change `{line}` for the newest entry on the undo stack, so it cannot be asked about. Nothing was undone.")),
        Ok(Some((newest, _))) if newest.source == Source::Agent => None,
        Ok(Some((_, Standing::Yes))) => None,
        Ok(Some((newest, standing))) => {
            let (what, fix) = held_words(&newest, standing);
            Some(format!("{what} `edit.undo` takes the person's newest entry; {fix}."))
        }
    }
}

/// **The log's lines an undo reads, split once**: the applied lines that can be taken back, and the asks and answers.
struct Reading {
    lines: Vec<Entry>,
    asks: Vec<Entry>,
}

fn read(entries: Vec<Entry>) -> Reading {
    let mut lines = Vec::new();
    let mut asks = Vec::new();
    for entry in entries.into_iter().filter(|e| e.outcome == "applied") {
        if entry.op == ASK || entry.op == ANSWER {
            asks.push(entry);
        } else if !crate::ops::find(&entry.op).is_some_and(|op| op.undo() == Undo::None) {
            lines.push(entry);
        }
    }
    Reading { lines, asks }
}

/// **The newest line of the change `line_id` belongs to, and where an agent's right to take it back stands**, from the
/// log as it is. `None` when the log holds no such change.
///
/// The door of `edit.undo` asks this about the newest entry of the person's stack, and the ask and the answer ask it
/// of the line they are about, so every reader of the rule reads one function.
pub(crate) fn newest_line_standing(project: &Project, line_id: &str) -> Result<Option<(Entry, Standing)>, Refusal> {
    let entries = crate::ops::read_entries_strict(project, "whether the person has answered")?;
    let Reading { lines, asks } = read(entries);
    let chains = crate::ops::chains_of(&lines);
    let Some(chain) = chains.chain_of.get(line_id).copied() else { return Ok(None) };
    let Some(&at) = chains.newest.get(chain) else { return Ok(None) };
    let newest = &lines[at];
    Ok(Some((newest.clone(), standing(&asks, &chains.chain_of, chain, newest.seq))))
}

/// **Every question that stands, newest last**: for the AGENT block to draw. Reads leniently — a line that does not
/// parse is skipped as the other readers of the log skip it — because a row that cannot be drawn is no reason to refuse
/// to draw the others.
pub fn pending(project: &Project) -> Vec<PendingAsk> {
    let Reading { lines, asks } = read(crate::ops::read_entries(&crate::ops::oplog_path(project)));
    let chains = crate::ops::chains_of(&lines);
    let mut out: Vec<PendingAsk> = Vec::new();
    for ask in asks.iter().filter(|e| e.op == ASK) {
        let Some(chain) = asked_about(ask).and_then(|id| chains.chain_of.get(id)).copied() else { continue };
        let Some(&at) = chains.newest.get(chain) else { continue };
        let newest = &lines[at];
        let latest = latest_word(&asks, &chains.chain_of, chain, newest.seq);
        // Only the chain's newest word counts, and only when it is a question: one row per change.
        if latest.is_none_or(|e| e.operation_id != ask.operation_id) {
            continue;
        }
        out.push(PendingAsk {
            ask: ask.operation_id.clone(),
            target: newest.operation_id.clone(),
            question: ask.params.get("question").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned(),
            table: BlockerTable::of_line(newest),
        });
    }
    out
}

/// **The context the question is resolved in**: the person's, so [`crate::ops::undo_target`] names the line without
/// the agent's fence refusing the very line the agent is asking about.
fn as_the_person(ctx: &Ctx) -> Ctx {
    Ctx {
        project: ctx.project.clone(),
        open: ctx.open.clone(),
        root: ctx.root.clone(),
        source: Source::Human,
        session: ctx.session.clone(),
        ..Ctx::default()
    }
}

/// **The parameters of `undo_ask`.**
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskParams {
    /// The person's change, by any id of it the log holds.
    pub operation_id: String,
    /// What the agent wants the person to know when it asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// **The parameters of `undo_answer`.**
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerParams {
    /// The change the question is about.
    pub operation_id: String,
    /// `yes` or `no`.
    pub answer: String,
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, fields: &str, raw: &serde_json::Value) -> Result<T, Refusal> {
    serde_json::from_value(raw.clone())
        .map_err(|e| Refusal::new(format!("these are not {what}: {e}. The fields are {fields}, and nothing else.")))
}

/// **What an ask is about, resolved**: the line an undo would take, as the person's undo would find it.
fn target(ctx: &Ctx, id: &str) -> Result<crate::ops::UndoPlan, Refusal> {
    crate::ops::undo_target(&as_the_person(ctx), Some(id))
}

fn project_of(ctx: &Ctx) -> Result<&Project, Refusal> {
    ctx.project.as_ref().ok_or_else(|| Refusal::new("no project is open, so there is no log to ask about."))
}

/// **`undo_ask` — the agent asks the person before it takes their change back.**
pub struct UndoAsk;

impl Operation for UndoAsk {
    fn name(&self) -> &'static str {
        ASK
    }
    fn writes(&self) -> &'static [&'static str] {
        &[]
    }
    /// **An ask changes no project data**, so it blocks no undo and no undo blocks it (UX-06, #737).
    fn footprint(&self, _line: &Entry, _map: &blueprint_model::map::Map) -> Footprint {
        Footprint::nothing()
    }
    /// **There is nothing to take back**: a question is not a change, and Cmd+Z after one takes back what it took before.
    fn undo(&self) -> Undo {
        Undo::None
    }
    fn schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Ask the person whether you may take back a change they made, before blueprint_undo_operation (or edit.undo) takes it. The question stands in the AGENT block with the line and who made it, and the person answers yes or no there. Changes nothing. A change you made yourself needs no ask.",
            "required": ["operation_id"],
            "properties": {
                "operation_id": {"type": "string", "description": "The person's change: its id in the operation log, as blueprint_read_oplog lists it."},
                "question": {"type": "string", "maxLength": QUESTION_MAX_CHARS, "description": "Why you want it back, in a sentence the person can answer yes or no to."}
            }
        })
    }
    /// **Where the question is about**: the place the change it asks to take back is seen, so the person's view goes to
    /// what they are being asked about. An id the log cannot resolve is refused by [`Self::plan`] and shows the whole map.
    fn shows(&self, ctx: &Ctx, params: &serde_json::Value) -> Shown {
        let Ok(p) = parse::<AskParams>("an undo ask", "`operation_id` and `question`", params) else { return Shown::MapWhole };
        let Ok(plan) = target(ctx, &p.operation_id) else { return Shown::MapWhole };
        crate::ops::find(&plan.line.op).map_or(Shown::MapWhole, |op| op.shows(ctx, &plan.inverse))
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let p: AskParams = parse("an undo ask", "`operation_id` and `question`", params)?;
        if ctx.source != Source::Agent {
            return Err(Refusal::new(
                "`undo_ask` is the agent's question to the person. A person takes a change back with Cmd+Z. Nothing was asked.",
            ));
        }
        if p.question.as_deref().is_some_and(|q| q.chars().count() > QUESTION_MAX_CHARS) {
            return Err(Refusal::new(format!("the question is longer than {QUESTION_MAX_CHARS} characters: say it in a sentence. Nothing was asked.")));
        }
        let plan = target(ctx, &p.operation_id)?;
        if plan.line.source == Source::Agent {
            return Err(Refusal::new(format!(
                "`{}` is an agent's change, so taking it back needs no ask: call `blueprint_undo_operation`. Nothing was asked.",
                plan.line.operation_id
            )));
        }
        match newest_line_standing(project_of(ctx)?, &plan.line.operation_id)? {
            Some((_, Standing::Waiting)) => Err(Refusal::new(format!(
                "a question about `{}` is already waiting for the person. Nothing was asked again.",
                plan.line.operation_id
            ))),
            Some((_, Standing::Yes)) => Err(Refusal::new(format!(
                "the person already said yes about `{}`: take it back with `blueprint_undo_operation`. Nothing was asked again.",
                plan.line.operation_id
            ))),
            _ => Ok(json!({"asks": plan.line.operation_id, "table": BlockerTable::of_line(&plan.line)})),
        }
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        let planned = self.plan(ctx, params)?;
        let asks = planned.get("asks").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
        Ok(Outcome {
            summary: format!("asked the person whether to take back `{asks}`"),
            affected: 0,
            saved: false,
            inverse: None,
            after: Some(planned),
        })
    }
}

/// **`undo_answer` — the person's yes or no to the agent's question.**
pub struct UndoAnswer;

impl Operation for UndoAnswer {
    fn name(&self) -> &'static str {
        ANSWER
    }
    fn writes(&self) -> &'static [&'static str] {
        &[]
    }
    /// **An answer changes no project data**: the empty footprint the ask declares.
    fn footprint(&self, _line: &Entry, _map: &blueprint_model::map::Map) -> Footprint {
        Footprint::nothing()
    }
    fn undo(&self) -> Undo {
        Undo::None
    }
    fn schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "The person's answer to an undo_ask: yes lets the agent's undo of that change through, no leaves the change. Only a person answers; an agent's call is refused.",
            "required": ["operation_id", "answer"],
            "properties": {
                "operation_id": {"type": "string", "description": "The change the question is about."},
                "answer": {"type": "string", "enum": [YES, NO], "description": "yes or no."}
            }
        })
    }
    /// **The answer is read in the AGENT block**, which is not a place on the map.
    fn shows(&self, ctx: &Ctx, params: &serde_json::Value) -> Shown {
        let Ok(p) = parse::<AnswerParams>("an undo answer", "`operation_id` and `answer`", params) else { return Shown::MapWhole };
        let Ok(plan) = target(ctx, &p.operation_id) else { return Shown::MapWhole };
        crate::ops::find(&plan.line.op).map_or(Shown::MapWhole, |op| op.shows(ctx, &plan.inverse))
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let p: AnswerParams = parse("an undo answer", "`operation_id` and `answer`", params)?;
        if ctx.source == Source::Agent {
            return Err(Refusal::new(
                "`undo_answer` is the person's answer, and an agent cannot say yes to its own question. Nothing was answered.",
            ));
        }
        if p.answer != YES && p.answer != NO {
            return Err(Refusal::new(format!("`{}` is not an answer: say `{YES}` or `{NO}`. Nothing was answered.", p.answer)));
        }
        match newest_line_standing(project_of(ctx)?, &p.operation_id)? {
            Some((line, Standing::Waiting)) => Ok(json!({"answers": line.operation_id, "answer": p.answer})),
            _ => Err(Refusal::new(format!("no question about `{}` is waiting for an answer. Nothing was answered.", p.operation_id))),
        }
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        let planned = self.plan(ctx, params)?;
        let answers = planned.get("answers").and_then(serde_json::Value::as_str).unwrap_or_default();
        let answer = planned.get("answer").and_then(serde_json::Value::as_str).unwrap_or_default();
        Ok(Outcome {
            summary: format!("answered {answer} to taking back `{answers}`"),
            affected: 0,
            saved: false,
            inverse: None,
            after: Some(planned),
        })
    }
}
