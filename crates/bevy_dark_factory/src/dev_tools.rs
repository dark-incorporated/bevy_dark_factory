//! **The editor's development tools** (`docs/design/hot-chrome.md` C1; HC-06, #773): what an editor development agent uses on the
//! running editor, and what a release does not have.
//!
//! [`DevToolsPlugin`] is added by [`crate::dev_mode::DevModePlugin`] and by nothing else. It holds:
//!
//! - **the style inspector**, its `Cmd`/`Ctrl`+`Alt`+`I` chord, its overlay and the art reading under a node's words
//!   ([`crate::style_inspect::StyleInspectPlugin`]);
//! - **the relaunch**, [`crate::relaunch::StartedAt`] and [`crate::relaunch::RelaunchPlugin`]: the editor saves, starts the
//!   build the agent just made and quits;
//! - **the editor development agent's chord**, `agent.editor_dev` (`Cmd`/`Ctrl`+`Alt`+`D`), and **`--restore-dev-agent`**, the
//!   session a relaunch carries into the new editor's terminal.
//!
//! Without development mode none of them exists: the chords read nothing, the overlay is never drawn, no relaunch can be asked
//! for, and the flag is ignored. The commands an agent reaches them by (`editor/inspect`, `editor/relaunch`) are
//! [`crate::dev_brp`]'s.

use bevy::prelude::*;

use crate::agent_resume;
use crate::args;
use crate::relaunch::{RelaunchPlugin, StartedAt};
use crate::style_inspect::StyleInspectPlugin;
use crate::terminal::Terminal;
use crate::terminal_pane::{RestoreDevAgent, TerminalFocus, TerminalPane, restore_the_editor_dev_agent, the_chord_opens_the_editor_dev_agent};

/// **The development tools.** Added by [`crate::dev_mode::DevModePlugin`].
pub struct DevToolsPlugin;

impl Plugin for DevToolsPlugin {
    fn build(&self, app: &mut App) {
        // **When this editor started**, so a relaunch the editor development agent asks for can tell a new build from this one.
        app.insert_resource(StartedAt(std::time::SystemTime::now()));
        app.add_plugins((RelaunchPlugin, StyleInspectPlugin));
        // **The two terminal systems need the terminal's own resources**, which `TerminalPanePlugin` makes: an editor without a
        // terminal pane has no tab to open an agent in, so they wait for it rather than panicking on a missing resource.
        app.add_systems(
            Update,
            (the_chord_opens_the_editor_dev_agent, restore_the_editor_dev_agent)
                .run_if(resource_exists::<TerminalPane>)
                .run_if(resource_exists::<TerminalFocus>)
                .run_if(resource_exists::<Terminal>),
        );
        // **A relaunch's agent is restored in the new terminal** (`--restore-dev-agent`). The id is typed into a shell, so one that is
        // not an omp session id is refused, said in the log, and nothing is restored.
        let argv: Vec<String> = std::env::args().skip(1).collect();
        if let Some(session) = args::split(&argv).restore_dev_agent {
            if agent_resume::is_session_id(session) {
                app.insert_resource(RestoreDevAgent(session.to_owned()));
            } else {
                error!("{} {session:?} is not an omp session id, so no agent is restored", args::RESTORE_DEV_AGENT);
            }
        }
    }
}
