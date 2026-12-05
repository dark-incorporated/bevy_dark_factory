//! **The report loop is timed from the report to the person's verdict** (`docs/design/hot-chrome.md` C7; HC-14, #781).
//!
//! Nobody timed the loop from a `Cmd+D` report to the person saying whether it was fixed, so the series had no way to see whether its
//! one-second promise held. The clock is a line for each step in the report's clock file (`blueprint_model::feedback::clock`):
//!
//! | mark | written by | when |
//! |---|---|---|
//! | `reported` | `report::save` | the person saved the report |
//! | `delivered` | `editor/report_ack` ([`crate::report_inbox`]) | the agent was handed it |
//! | `first_write` | `follow_agent_writes` | the first chrome file **the agent's own patch** changed after delivery |
//! | `applied` | `follow_agent_writes` | that write's revision got an `Applied` verdict; the line carries `apply_ms`, the write to the verdict |
//! | `relaunched` | `mark_relaunches` | the agent asked for a relaunch |
//! | `proof` | `editor/clock_mark` | the tools server took a still or a snip on the editor development surface |
//! | `verdict` | `editor/report_close` | the agent closed the report with the person's answer, `fixed` or `not_fixed` |
//!
//! **An open report is one that was delivered and has no verdict**, and the newest open one is the report the agent is working on: every
//! mark belongs to it. A report the person files while another is open is handed over as usual and becomes the newest open one, so an
//! agent that never closed a report cannot keep the inbox shut. The marks are in the report's file, so they survive the relaunch that
//! restarts the editor in the middle of the loop.
//!
//! `first_write` is attributed by the change's [`ChromeCause`]: only [`ChromeCause::AgentPatch`] counts, so the person saving a file of their
//! own in the checkout is never read as the agent's first write (C2 of the contract). `apply_ms` is the number that measures the
//! one-second promise: how long a write took to be read and used by the editor, from [`ChromeVerdicts`].
//!
//! `editor_reports` reads the clock back as `clock`: `wait_s` (reported to delivered: how long the report waited for the agent), `work_s`
//! (delivered to the last proof: the agent's work) and `look_s` (the last proof to the verdict: the person's look).
//!
//! Sources: the loop's gulf of evaluation, and its smallness, are the subject of *immediate feedback*
//! (doi 10.22152/programming-journal.org/2023/7/13); an edit's effect checked by running it is *live programming's* cheap validation
//! (doi 10.1145/3613904.3642495).

use bevy::ecs::schedule::common_conditions::resource_added;
use bevy::prelude::*;
use blueprint_model::feedback::clock::{self, Mark, MarkLine, Verdict};
use serde_json::{Value, json};

use crate::chrome_files::{ChromeCause, ChromeFileChanged, ChromeOutcome, ChromeVerdicts};
use crate::relaunch::PendingRelaunch;
use crate::report_inbox::{ReportInbox, require_editor_dev};

/// **A write of the agent's that has no verdict yet**: the revision the next [`ChromeVerdicts`] entry will judge.
#[derive(Clone, Debug)]
struct PendingWrite {
    /// The report the write belongs to.
    stem: String,
    path: String,
    revision: u64,
    /// When the write reached the editor, milliseconds since the Unix epoch.
    wrote_ms: u64,
}

/// **The agent's writes waiting for their verdict.**
#[derive(Resource, Default, Debug)]
struct PendingWrites(Vec<PendingWrite>);

/// **The report the agent is working on**, or `None` when there is none open (or its clock cannot be read, which is logged).
fn open_report(inbox: &ReportInbox) -> Option<String> {
    match clock::open(&inbox.dir) {
        Ok(open) => open,
        Err(why) => {
            error!("the loop clock cannot find the open report: {why}");
            None
        }
    }
}

/// **Add a mark to a report's clock, saying so in the log when the file cannot be written**: a clock that missed a line is wrong, never silent.
fn note(inbox: &ReportInbox, stem: &str, line: MarkLine) {
    if let Err(why) = clock::append_line(&inbox.dir, stem, line) {
        error!("the loop clock could not note a mark for {stem}: {why}");
    }
}

/// **Note the agent's first write and its verdict.** A change counts only when the agent's own patch made it ([`ChromeCause::AgentPatch`]),
/// and only while a report is open.
fn follow_agent_writes(
    mut changed: MessageReader<ChromeFileChanged>,
    verdicts: Res<ChromeVerdicts>,
    inbox: Option<Res<ReportInbox>>,
    mut pending: ResMut<PendingWrites>,
) {
    let Some(inbox) = inbox else {
        changed.clear();
        return;
    };
    for change in changed.read() {
        if !matches!(change.cause, ChromeCause::AgentPatch(_)) {
            continue;
        }
        let Some(stem) = open_report(&inbox) else { continue };
        let wrote_ms = clock::now_ms();
        note(&inbox, &stem, MarkLine::new(Mark::FirstWrite, wrote_ms));
        pending.0.push(PendingWrite { stem, path: change.path.clone(), revision: change.revision, wrote_ms });
    }
    // **A write is judged once**: the verdict of its own revision, whichever way it went. A refused write is the agent's to mend, and its
    // next write is a new pending one; only an applied one is the mark.
    pending.0.retain(|write| {
        let Some(verdict) = verdicts.of_revision(&write.path, write.revision) else { return true };
        if verdict.outcome == ChromeOutcome::Applied {
            let line = MarkLine { apply_ms: Some(verdict.at_ms.saturating_sub(write.wrote_ms)), ..MarkLine::new(Mark::Applied, verdict.at_ms) };
            note(&inbox, &write.stem, line);
        }
        false
    });
}

/// **Note a relaunch the agent asked for**, on the frame its request landed ([`PendingRelaunch`] was inserted).
fn mark_relaunches(inbox: Option<Res<ReportInbox>>) {
    let Some(inbox) = inbox else { return };
    if let Some(stem) = open_report(&inbox) {
        note(&inbox, &stem, MarkLine::new(Mark::Relaunched, clock::now_ms()));
    }
}

/// **`editor/clock_mark`: the tools server says a step happened** that only it can see. The one mark an agent's side may set is `proof`:
/// the server took a still or a snip on the editor development surface. Every other mark is the editor's own. With no report open it
/// answers `marked: false`, because a picture taken for no report is not an error.
pub fn mark(world: &mut World, token: &str, name: &str) -> Result<Value, String> {
    require_editor_dev(world, token, "mark a report's clock")?;
    let mark = match name {
        "proof" => Mark::Proof,
        other => return Err(format!("`{other}` is not a mark an agent's tools may set: the editor sets every mark but `proof`")),
    };
    let inbox = world.get_resource::<ReportInbox>().ok_or("this editor has no folder for reports about itself")?;
    let Some(stem) = clock::open(&inbox.dir)? else {
        return Ok(json!({"marked": false, "why": "no report is open"}));
    };
    clock::append(&inbox.dir, &stem, mark, clock::now_ms())?;
    Ok(json!({"marked": true, "id": stem, "mark": name}))
}

/// **`editor/report_close`: the person answered, and the agent closes the report.** `verdict` is `fixed` or `not_fixed`; the answer is the
/// report's clock. Any report that was delivered and has no verdict can be closed, the newest or an older one that was left open.
pub fn close(world: &mut World, token: &str, id: &str, verdict: &str) -> Result<Value, String> {
    require_editor_dev(world, token, "close a report")?;
    let verdict = match verdict {
        "fixed" => Verdict::Fixed,
        "not_fixed" => Verdict::NotFixed,
        other => return Err(format!("`{other}` is not a verdict: say `fixed` or `not_fixed`")),
    };
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return Err(format!("`{id}` is not a report id: it is the stem an `editor_reports` entry names"));
    }
    let inbox = world.get_resource::<ReportInbox>().ok_or("this editor has no folder for reports about itself")?;
    let marks = clock::read(&inbox.dir, id)?;
    let held = |mark: Mark| marks.iter().any(|line| line.mark == mark);
    if !held(Mark::Delivered) {
        return Err(format!("{id} was not handed to an agent, so there is no verdict to give: a report is open from its delivery to its verdict"));
    }
    if held(Mark::Verdict) {
        return Err(format!("{id} already has its verdict"));
    }
    let line = MarkLine { verdict: Some(verdict), ..MarkLine::new(Mark::Verdict, clock::now_ms()) };
    clock::append_line(&inbox.dir, id, line)?;
    let clock = clock::summarise(clock::read(&inbox.dir, id)?);
    Ok(json!({"id": id, "verdict": verdict, "clock": clock}))
}

/// **Times the loop** (development mode only, added by [`crate::dev_mode::DevModePlugin`]).
pub struct LoopClockPlugin;

impl Plugin for LoopClockPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        app.init_resource::<PendingWrites>();
        app.add_systems(Update, (follow_agent_writes, mark_relaunches.run_if(resource_added::<PendingRelaunch>)));
    }
}
