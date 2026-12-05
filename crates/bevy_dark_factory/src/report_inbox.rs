//! **A `Cmd+D` report reaches the open editor development agent without a typed command** (`docs/design/hot-chrome.md` C7; HC-13, #780).
//!
//! Before this a report reached an agent only when the person typed `/fix capture` into its tab. Now the extension the editor writes for
//! every omp launch (`terminal_agent::OMP_EXTENSION_SOURCE`) asks the editor for mail every `REPORT_POLL_MS` (1 second), and hands what it is given to
//! omp as a user message that starts a turn (`pi.sendUserMessage(.., {deliverAs: "aside"})`, which omp's `extensions.md` says starts a turn when idle
//! and lands at the next step boundary when busy, so there is no idle-or-busy branch). It is a pull, so the editor needs no way to push
//! into omp, and it works in whatever state the agent is in.
//!
//! **Sources.** The aim is *immediate feedback*, "the specific case where the evaluation gulf is minimized to be imperceptible"
//! (The Art, Science, and Engineering of Programming, doi 10.22152/programming-journal.org/2023/7/13): a report should reach the agent that
//! can fix it without the person's typing. A channel that pushes events into an open agent session does not acknowledge them
//! (Claude Code's channels documentation, kept in home-still as web document `67a0bbe41f28cae776b35cabfc20ed0f`), which is why the
//! acknowledgement below is a tool-style call of the editor's own.
//!
//! | command | who | answer |
//! |---|---|---|
//! | `editor/report_inbox {token}` | an editor development agent's tab token | `{report: {id, note}}` for the newest report saved and not yet delivered, **once**; `{report: null}` for a project agent's token, or when there is nothing |
//! | `editor/report_ack {token, id}` | the same | stamps `delivered` in the report's clock (`blueprint_model::feedback::clock`) |
//!
//! **A report is handed out once.** The inbox remembers which report it handed to which token until that token acknowledges it, and
//! answers nothing in between, so a slow agent is not handed the same report every second. What survives a restart is the clock file: a
//! report that was handed out and never acknowledged is still `reported` and not `delivered`, so the next editor hands it out again.
//! **Acknowledging is a call**, not an event: Claude Code's channels do not acknowledge a notification either, and a call is what an
//! agent's extension can do without a second protocol.
//!
//! **Only a report with a clock is mail.** Reports saved before the clock existed have no clock file (`clock::undelivered` reads clock
//! files alone), so the first poll after this lands does not hand an agent last month's report.
//!
//! The commands are registered by [`crate::dev_brp::DevBrpPlugin`]; [`ReportInboxPlugin`] only holds the folder they read.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::prelude::*;
use blueprint_model::feedback::{self, clock};
use serde_json::{Value, json};

use crate::terminal::Terminal;
use crate::terminal_agent::AgentKind;

/// **How many characters of the person's note the inbox hands over**: the rest is in the report, which the agent reads with `editor_reports`.
pub const NOTE_CHARS: usize = 200;

/// **The reports the inbox hands out, and to whom.** Inserted by [`ReportInboxPlugin`] over the editor's own feedback folder; a test
/// inserts its own over a scratch folder.
#[derive(Resource, Clone, Debug)]
pub struct ReportInbox {
    /// The folder the developers' reports and their clocks are in.
    pub dir: PathBuf,
    /// The report each token was handed and has not yet acknowledged, by token.
    handed: BTreeMap<String, String>,
}

impl ReportInbox {
    /// An inbox over the reports in `dir`.
    pub fn new(dir: PathBuf) -> ReportInbox {
        ReportInbox { dir, handed: BTreeMap::new() }
    }
}

impl ReportInbox {
    /// **The report an agent has been handed and has not acknowledged**: `editor/state`'s `open_report`.
    pub fn open_report(&self) -> Option<&str> {
        self.handed.values().next().map(String::as_str)
    }
}

/// **The kind of agent the tab with `token` is**, or why there is none.
fn kind_of(world: &mut World, token: &str) -> Result<AgentKind, String> {
    let mut terminal = world.get_resource_mut::<Terminal>().ok_or("the editor has no terminal")?;
    terminal.agent_with_token_mut(token).map(|post| post.kind).ok_or_else(|| format!("no agent tab of this editor has the token {token}"))
}

/// **Refuse a tab that is not an editor development agent's**, saying what it may not do.
pub(crate) fn require_editor_dev(world: &mut World, token: &str, what: &str) -> Result<(), String> {
    if kind_of(world, token)? != AgentKind::EditorDev {
        return Err(format!("only the editor dev agent may {what}: this tab is the project's agent"));
    }
    Ok(())
}

/// **`editor/report_inbox`: the newest developer report this agent has not been handed.**
pub fn inbox(world: &mut World, token: &str) -> Result<Value, String> {
    if kind_of(world, token)? != AgentKind::EditorDev {
        return Ok(json!({"report": null}));
    }
    let held = world.get_resource::<ReportInbox>().ok_or("this editor has no folder for reports about itself")?;
    // **One report in flight at a time**: what was handed out and not acknowledged is the agent's to finish.
    if held.handed.contains_key(token) {
        return Ok(json!({"report": null}));
    }
    let Some(stem) = clock::undelivered(&held.dir)? else {
        return Ok(json!({"report": null}));
    };
    // **Not one that another tab is holding**: two editor development agents are never handed the same report.
    if held.handed.values().any(|h| *h == stem) {
        return Ok(json!({"report": null}));
    }
    let (reports, problems) = feedback::read_reports(&held.dir);
    let Some(report) = reports.into_iter().find(|r| r.stem == stem) else {
        let unreadable = if problems.is_empty() { String::new() } else { format!(" (unreadable: {})", problems.join("; ")) };
        return Err(format!("the clock names the report {stem}, and {} holds no report by that name{unreadable}", held.dir.display()));
    };
    let note: String = report.note.chars().take(NOTE_CHARS).collect();
    if let Some(mut held) = world.get_resource_mut::<ReportInbox>() {
        held.handed.insert(token.to_owned(), stem.clone());
    }
    Ok(json!({"report": {"id": stem, "note": note}}))
}

/// **`editor/report_ack`: the agent has been handed report `id`.** Stamps `delivered` in its clock.
pub fn ack(world: &mut World, token: &str, id: &str) -> Result<Value, String> {
    if kind_of(world, token)? != AgentKind::EditorDev {
        return Err("only the editor dev agent is handed reports: this tab is the project's agent".to_owned());
    }
    let mut held = world.get_resource_mut::<ReportInbox>().ok_or("this editor has no folder for reports about itself")?;
    if held.handed.get(token).map(String::as_str) != Some(id) {
        return Err(format!("the report {id} was not handed to this agent, so there is nothing to acknowledge"));
    }
    let at_ms = clock::now_ms();
    clock::append(&held.dir, id, clock::Mark::Delivered, at_ms)?;
    held.handed.remove(token);
    Ok(json!({"delivered": id, "at_ms": at_ms}))
}

/// **Holds the folder the inbox commands read** (development mode only, added by [`crate::dev_mode::DevModePlugin`]).
pub struct ReportInboxPlugin;

impl Plugin for ReportInboxPlugin {
    fn build(&self, app: &mut App) {
        if app.world().contains_resource::<ReportInbox>() {
            return;
        }
        match blueprint_model::user_dirs::feedback_dir() {
            Some(dir) => {
                app.insert_resource(ReportInbox::new(dir));
            }
            None => warn!("this system has no data directory, so no report about the editor can be handed to an agent"),
        }
    }
}
