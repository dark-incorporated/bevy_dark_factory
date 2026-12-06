//! **The agent a terminal tab starts, and the power-on self test that proves it is connected.**
//!
//! The person picks a harness in Settings, Terminal (`terminal_agent`). The terminal then shows an
//! `Invoke Agent` button, because a session costs tokens to warm up and a person who is only looking
//! around pays none; its press opens an agent tab that types that harness into its login shell, already pointed at the editor's
//! MCP server (`dark_factory_mcp`), and four checks are shown on a card over the terminal as they
//! pass:
//!
//! | check | passes when |
//! |---|---|
//! | Tools server | the server binary is beside the editor and its config was written ([`plan`]) |
//! | Agent started | the launch line was typed into the shell ([`AgentPost::started`]) |
//! | Agent connected | the server told the editor its client finished the MCP handshake (`blueprint/agent_hello`) |
//! | Agent self test | the agent ran `blueprint_self_test` and its reads of the editor came back (`blueprint/self_test_result`) |
//! | Decision model | the server asked the chosen decision model one text-only question and it answered; the row says which model, where it ran (`local` or `remote`) and how long it took, or why it did not (DM-03, #454) |
//!
//! **The tab is matched by a token.** [`plan`] mints one per launch and puts it in the server's
//! environment (`DARK_FACTORY_AGENT_TOKEN`); both BRP methods carry it back, so two agent tabs never read
//! each other's results, and a server nobody started from a tab (token `null`) changes no card.
//!
//! **The line is typed, not exec'd.** The shell is the person's login shell, so its PATH and rc files
//! apply (`~/.local/bin/omp` is on a login PATH only), and when the harness exits the person is back
//! at a prompt in the same tab.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chrome;
use crate::settings::TerminalAgent;
use crate::terminal::Terminal;

/// **Which agent a tab is**: the project's, started where the project is for the project's work, or the **editor development
/// agent**, started in the editor's own source checkout ([`crate::chrome_files::editor_source`]) to change the editor itself
/// (`.omp/commands/editor-dev.md`). Each has its own folder for the config it is handed and its own resume record, so the two
/// never overwrite each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    #[default]
    Project,
    EditorDev,
}

impl AgentKind {
    /// The word `DARK_FACTORY_AGENT_KIND` carries: `project` or `editor_dev`.
    pub fn name(self) -> &'static str {
        match self {
            AgentKind::Project => "project",
            AgentKind::EditorDev => "editor_dev",
        }
    }
}

/// **The editor development agent's own folder** under [`AgentSetup::files`], so its `mcp.json` and omp extension never
/// overwrite the project agent's.
pub(crate) const EDITOR_DEV_DIR: &str = "editor_dev";
/// **What the editor types into an editor development tab once its agent connected**: the checkout's own command
/// (`.omp/commands/editor-dev.md`). Typed after `blueprint/agent_hello` rather than given on the launch line, so it is one path
/// whether or not omp expands a slash command passed as an argument.
pub const EDITOR_DEV_COMMAND: &str = "/editor-dev";
/// The editor development tab's title in the terminal bar.
pub const EDITOR_DEV_TITLE: &str = "editor dev";
/// Why an editor development agent cannot start without a checkout. The editor dev agent exists only in a development build
/// (`--features bevy_dark_factory/editor_dev`), which finds the checkout it was built from.
const NO_CHECKOUT: &str = "the editor dev agent needs a source checkout: run the editor from one with cargo run --features bevy_dark_factory/editor_dev";
/// **The arguments that make the tools server serve the editor's development tools** (`dark_factory_mcp --surface`, `docs/design/hot-chrome.md`
/// C7): the editor dev agent's `mcp.json` and its omp `.mcp.json` carry them, and the project agent's carry none, so it is served the
/// default `project` surface, which holds no `editor_*` tool.
pub const EDITOR_DEV_SERVER_ARGS: [&str; 2] = ["--surface", "editor_dev"];

/// **What an agent started by the terminal is asked first.** It names the tool and asks for nothing
/// else, so the self test is one turn. It holds no `'`, so [`shell_quote`] leaves it as written.
pub const SELF_TEST_PROMPT: &str = "You are running in the terminal of Dark Factory, a world editor. Run the Dark Factory power-on self test: call the MCP tool named blueprint_self_test (your harness may prefix it with the server name dark_factory) exactly once, look at the picture it returns, and reply in one short paragraph saying what you see on the screen and that you are ready. Do not call any other tool.";

/// The name the editor's MCP server has in every config written here.
pub const MCP_SERVER_NAME: &str = "dark_factory";
/// The MCP server's binary, beside the editor's own.
pub const MCP_BINARY: &str = "dark_factory_mcp";
/// **The model the editor's agent tab names when a person asks for one** (#477, `feedback-1794783326602`): the id the
/// Settings row's hint prints, spelled the exact `provider/model` omp matches without guessing, so the words in the hint
/// and the model on the launch line cannot be two different answers.
///
/// **It is documentation, not a default.** No machine starts paying for a model because this constant exists: the setting
/// is what names one ([`crate::settings::EditorSettings::terminal_agent_model`]), and a person who wants the editor's own
/// answer types this id into their settings file.
pub const DEFAULT_MODEL: &str = "anthropic/claude-sonnet-5-5";
/// How long a started agent has to finish its MCP handshake.
pub const AGENT_HELLO_TIMEOUT_S: f64 = 60.0;
/// How long a connected agent has to run the self test: a model turn, plus a person answering an
/// approval prompt if the harness asks one.
pub const SELF_TEST_TIMEOUT_S: f64 = 180.0;
/// How long the card stays after every check passed.
pub const CARD_LINGER_S: f64 = 4.0;
/// How long the card stays after a check failed, or after the status chip was clicked.
pub const FAILED_LINGER_S: f64 = 12.0;
/// A shell that has printed nothing for this long is at its prompt, so the launch line is typed.
pub const LAUNCH_QUIET_MS: u64 = 300;
/// The launch line is typed this long after the tab opened, quiet or not.
pub const LAUNCH_CAP_MS: u64 = 5_000;

/// The config every harness can read, `$DARK_FACTORY_MCP_CONFIG`, under [`AgentSetup::files`].
const MCP_CONFIG_FILE: &str = "mcp.json";
/// omp's extension folder under [`AgentSetup::files`]: omp discovers `.mcp.json` beside an extension
/// it was given with `-e <dir>`, and omp has no flag naming an MCP config.
const OMP_EXTENSION_DIR: &str = "omp";
const OMP_MCP_FILE: &str = ".mcp.json";
/// The extension's entry, which omp resolves a folder to.
const OMP_EXTENSION_ENTRY: &str = "index.ts";
/// **The extension written beside the MCP config on every launch.** It tells the editor which omp session its tab is in
/// (`blueprint/agent_session`, with the tab's token), when the session starts and when the person switches to another
/// inside omp, and that the agent left its session when omp shuts down. That is how the editor can resume the session the
/// next time it opens the project ([`crate::agent_resume`]); omp has no flag that prints its session id, and the id is the
/// extension's to read (`ctx.sessionManager.getSessionId()`). A report the editor cannot take is said in omp's own UI.
///
/// **For the editor development agent only** (`DARK_FACTORY_AGENT_KIND` is `editor_dev`) it also asks the editor every `REPORT_POLL_MS`
/// (1 second) for the report the person filed with `Cmd+D` and has not been handed over (`editor/report_inbox`), hands it to omp as a
/// user message delivered `aside` (omp starts a turn when idle and lands it at the next step boundary when busy), and then says it was
/// handed (`editor/report_ack`): [`crate::report_inbox`]. The project's agent never asks.
pub const OMP_EXTENSION_SOURCE: &str = r#"// Written by Dark Factory on every agent launch. An omp extension whose folder carries the editor's MCP server (.mcp.json), which tells the editor which omp session its tab is in, so the editor can resume that session the next time it opens this project, and, for the editor development agent only, hands it the reports the person files with Cmd+D.
const port = process.env.BEVY_BRP_PORT;
const token = process.env.DARK_FACTORY_AGENT_TOKEN;
const kind = process.env.DARK_FACTORY_AGENT_KIND;
// How often the editor development agent asks the editor for a report it has not been handed (src/report_inbox.rs).
const REPORT_POLL_MS = 1000;
// How long the extension waits to hear that omp refused a report's message before it says the report was handed over. omp settles `sendUserMessage` when the turn the message starts has ended (19.8 s in the live run of 2026-12-06), so the handover is judged on this short wait and never on that promise: the message is in the session within a tenth of a second.
const HANDOVER_MS = 400;

async function ask(method: string, params: object): Promise<{ result?: any; error: string | null }> {
	if (!port || !token) return { error: "BEVY_BRP_PORT or DARK_FACTORY_AGENT_TOKEN is not set" };
	try {
		const reply = await fetch(`http://127.0.0.1:${port}/`, {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
			signal: AbortSignal.timeout(1000),
		});
		const body: any = await reply.json();
		return body.error ? { error: String(body.error.message ?? body.error) } : { result: body.result, error: null };
	} catch (e) {
		return { error: String(e) };
	}
}

async function tell(session: string | null): Promise<string | null> {
	return (await ask("blueprint/agent_session", { token, session })).error;
}

// One report at a time: the editor answers a report once, and the call that follows says it was handed over. `aside` lands at the next step boundary of a turn in progress and starts a turn when omp is idle (omp's extensions.md, "Message delivery semantics"), so there is no idle-or-busy branch here. The call is started and not waited for: it settles when the turn ends, and the ack (the clock's `delivered` mark) waits for the turn and holds back every poll behind it. A refusal inside HANDOVER_MS is the error; a later one has no one to tell.
async function deliver(pi: any): Promise<string | null> {
	const inbox = await ask("editor/report_inbox", { token });
	if (inbox.error) return inbox.error;
	const report = inbox.result?.report;
	if (!report) return null;
	const sent: Promise<string | null> = Promise.resolve(
		pi.sendUserMessage(
			`Editor report ${report.id}: ${JSON.stringify(String(report.note))}. Read it with editor_reports id=${report.id}, fix it in development mode, prove it with blueprint_capture_still, then close it with editor_report_close after the person answers.`,
			{ deliverAs: "aside" },
		),
	).then(
		() => null,
		(e: unknown) => String(e),
	);
	const refused = await Promise.race([sent, new Promise<null>((done) => setTimeout(() => done(null), HANDOVER_MS))]);
	if (refused) return refused;
	return (await ask("editor/report_ack", { token, id: report.id })).error;
}

export default function (pi: any) {
	const report = async (_event: unknown, ctx: any) => {
		const failed = await tell(ctx.sessionManager.getSessionId());
		if (failed) ctx.ui?.notify?.(`Dark Factory was not told this session's id, so it cannot resume it: ${failed}`, "warning");
	};
	pi.on("session_start", report);
	pi.on("session_switch", report);
	pi.on("session_shutdown", async () => {
		await tell(null);
	});
	if (kind === "editor_dev") {
		let polling = false;
		let started = false;
		let said: string | null = null;
		pi.on("session_start", async (_event: unknown, ctx: any) => {
			// A subagent runs these factories too, and only the tab's own session is handed reports. ctx.setInterval is cleared at shutdown and contains a throw.
			if (started || ctx.agent?.kind === "sub") return;
			started = true;
			ctx.setInterval(async () => {
				if (polling) return;
				polling = true;
				try {
					const failed = await deliver(pi);
					if (failed && failed !== said) ctx.ui?.notify?.(`Dark Factory could not hand over a report: ${failed}`, "warning");
					said = failed;
				} finally {
					polling = false;
				}
			}, REPORT_POLL_MS);
		});
		pi.on("session_shutdown", async () => {
			started = false;
		});
	}
}
"#;

/// **The five checks, in the order the card lists them.**
pub const CHECK_LABELS: [&str; 5] = ["Tools server", "Agent started", "Agent connected", "Agent self test", "Decision model"];
const SERVER: usize = 0;
const STARTED: usize = 1;
const CONNECTED: usize = 2;
const SELF_TEST: usize = 3;
const DECISION: usize = 4;

/// **The name the self test gives the decision model's check** (DM-03, #454): `blueprint_self_test` sends it with the other checks, and the card
/// **The row a refusal by the harness itself fails**, named for a reader outside this module: the "Agent connected" row.
pub const CONNECTED_CHECK: usize = CONNECTED;
/// **The row that skips when the harness never started**: the "Agent self test" row.
pub const SELF_TEST_CHECK: usize = SELF_TEST;

/// **What omp writes to stderr when it does not know the model it was given**, as measured on 2026-11-17 (`omp --model
/// no-such-model-xyz -p hi`, v18.16.0): `Model "<id>" not found`, then a line naming `omp models find`.
///
/// The editor reads these words to tell a refused model from a shell's ordinary output, because omp names no other channel: the tab
/// is a shell, not a process whose exit code the editor holds.
const MODEL_REFUSED_LEAD: &str = "Model \"";
const MODEL_REFUSED_TAIL: &str = "\" not found";

/// **The name the self test gives the decision model's check** (DM-03, #454): `blueprint_self_test` sends it with the other checks, and the card
/// shows it as the row [`CHECK_LABELS`] names, not inside the agent self test's.
pub const DECISION_CHECK: &str = "decision_model";

/// **What an agent tab needs from the running editor.** Inserted by `main`, never by a test harness,
/// as `settings::UserSettingsFile` is: a test inserts its own.
#[derive(Resource, Clone, Debug)]
pub struct AgentSetup {
    /// The port the editor's remote protocol listens on; `None` in a build without the `debugger`
    /// feature, where no agent can reach the editor.
    pub port: Option<u16>,
    /// The MCP server binary.
    pub server: PathBuf,
    /// Where the configs a launch writes go: `<data_dir>/agents`.
    pub files: PathBuf,
}

/// The folder under the per-user data folder an agent launch writes its configs to.
const AGENTS_DIR: &str = "agents";

/// **The running binary's [`AgentSetup`]**: the remote protocol's port, the MCP server beside this
/// executable, and `<data_dir>/agents`. Called by `main` only, as `update::insert_for_the_running_app`
/// is, so no test hands an agent the real data folder. Nothing is inserted when the executable or the
/// data folder cannot be found, and an agent tab then says so on its card.
pub fn insert_for_the_running_binary(app: &mut App) {
    let Some(exe_dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) else {
        return;
    };
    let Some(data) = blueprint_model::user_dirs::data_dir() else {
        return;
    };
    #[cfg(feature = "debugger")]
    let port = Some(crate::harness::brp_port());
    #[cfg(not(feature = "debugger"))]
    let port = None;
    app.insert_resource(AgentSetup { port, server: exe_dir.join(MCP_BINARY), files: data.join(AGENTS_DIR) });
}

/// **The agent tab's ink, from the running skin** (UI-02, #210, slice 6a).
///
/// The self-test card and the bar's status chip drew four `chrome.rs` colours — the heading, a check
/// that passed, one that failed, one still waiting — read straight from the constants. That made the
/// tab the last panel a project's `family/bevy_gooey.yaml` could not reach: a high-contrast theme or a
/// parchment one left the card in the editor's darks and its greens.
///
/// The shape is [`crate::editor::StatusInk`]'s and [`crate::tiles::ListInk`]'s: one expression the
/// spawners and the tests both read, so an assertion here is an assertion about what the card paints.
///
/// **The fallback is the shipped palette**, never a second one: a headless harness that never ran
/// `EditorUiPlugin` has no `GooeySkin`, and it must get exactly the colours the editor has always had.
/// `Ink::muted` and `Ink::labeled` are the skin's own named tones (`bevy_gooey`'s `GooeySkin::tones`), because
/// no field of the skin means "excluded" or "judged"; a skin that carries neither falls back to the
/// constant, so the editor's own look is unchanged by construction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgentInk {
    /// The card's heading — the harness's name and what the card is.
    pub read: Color,
    /// A check still waiting, or skipped on purpose.
    pub muted: Color,
    /// A check that passed.
    pub good: Color,
    /// A check that failed, and the chip that says the test failed.
    pub danger: Color,
}

impl AgentInk {
    /// From the running skin when there is one, the shipped palette when there is not.
    pub fn of(skin: Option<&bevy_gooey::GooeySkin>) -> AgentInk {
        let Some(skin) = skin else {
            return AgentInk { read: chrome::ink().text, muted: chrome::ink().muted, good: chrome::ink().labeled, danger: chrome::ink().danger };
        };
        AgentInk {
            read: skin.text,
            muted: skin.tone(MUTED_TONE).unwrap_or(chrome::ink().muted),
            good: skin.tone(LABELED_TONE).unwrap_or(chrome::ink().labeled),
            danger: skin.danger,
        }
    }
}

/// The skin's tone for "excluded on purpose", the role behind `chrome::ink().muted`.
const MUTED_TONE: &str = "muted";
/// The skin's tone for "judged and ready", the role behind `chrome::ink().labeled`.
const LABELED_TONE: &str = "labeled";

/// One check's state.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckStatus {
    Pending,
    Passed(String),
    Failed(String),
    Skipped(String),
}

impl CheckStatus {
    /// **The state a check's row lights its LED in** (#421): a check that passed is live, one that failed is failed, one that was
    /// skipped is off, and one still waiting is busy. The row carries no word for it: the LED keeps its accessible state name.
    pub fn led(&self) -> bevy_gooey::LedState {
        match self {
            CheckStatus::Pending => bevy_gooey::LedState::Busy,
            CheckStatus::Passed(_) => bevy_gooey::LedState::Live,
            CheckStatus::Failed(_) => bevy_gooey::LedState::Failed,
            CheckStatus::Skipped(_) => bevy_gooey::LedState::Off,
        }
    }

    /// The row's ink, from the running skin's [`AgentInk`]. The no-skin fallback is the shipped palette,
    /// so every caller that has no skin reads what it always read.
    pub fn ink(&self, ink: &AgentInk) -> Color {
        match self {
            CheckStatus::Passed(_) => ink.good,
            CheckStatus::Failed(_) => ink.danger,
            CheckStatus::Pending | CheckStatus::Skipped(_) => ink.muted,
        }
    }

    /// What the check found, or `waiting`.
    pub fn detail(&self) -> &str {
        match self {
            CheckStatus::Pending => "waiting",
            CheckStatus::Passed(d) | CheckStatus::Failed(d) | CheckStatus::Skipped(d) => d,
        }
    }
}

/// **One agent tab's self test**: its harness, its token, and the four checks. Every change bumps
/// [`AgentPost::revision`], which is what the pane redraws on.
#[derive(Clone, Debug)]
pub struct AgentPost {
    pub harness: TerminalAgent,
    pub token: String,
    pub checks: [CheckStatus; 5],
    /// The word the shell is typed: `omp`, or a custom command's program.
    pub first_word: String,
    pub launched_s: f64,
    pub hello_s: Option<f64>,
    pub settled_s: Option<f64>,
    /// The card is shown until then, whatever the checks say: a click on the status chip.
    pub shown_until_s: Option<f64>,
    /// How many tools the server offered its client.
    pub tools: Option<usize>,
    pub revision: u32,
    /// **The project the tab was started for**, which keys its resume record ([`crate::agent_resume`]); `None` when no
    /// project was open.
    pub project: Option<PathBuf>,
    /// **The omp session the agent says it is in now** (`blueprint/agent_session`): `None` before it says, and again once it
    /// has left its session.
    pub session: Option<String>,
    /// The session this launch was told to resume, when it was a resume.
    pub resuming: Option<String>,
    /// **The model this tab was started with** (#477), as `--model` carried it: `None` when the settings named none, and omp
    /// then picks its own. The card's heading says it ([`AgentPost::heading`]), so a person can tell which model is answering.
    pub model: Option<String>,
    /// **Which agent this tab is**: the project's, or the editor development agent.
    pub kind: AgentKind,
    /// **The MCP servers this session is meant to have** (#484): the editor's own plus the project's, as
    /// [`crate::agent_servers::SessionServers`]. `None` on a tab whose launch never got as far as deciding them.
    pub servers: Option<crate::agent_servers::SessionServers>,
    /// **Why the project's `.mcp.json` gave no servers**, when it exists and could not be read: said on the card, so a typo
    /// is visible and the session's own set is still what starts.
    pub servers_problem: Option<String>,
    /// `session` changed since the resume record was last settled ([`keep_the_resume_record`]).
    session_changed: bool,
    /// A resumed agent never connected, so the session the record named cannot be resumed: the record is struck out.
    resume_failed: bool,
    /// The editor development command was typed after the hello, so a second hello types nothing.
    dev_command_typed: bool,
}

impl AgentPost {
    fn new(harness: TerminalAgent, token: String, first_word: String, launched_s: f64) -> AgentPost {
        AgentPost {
            harness,
            token,
            checks: [CheckStatus::Pending, CheckStatus::Pending, CheckStatus::Pending, CheckStatus::Pending, CheckStatus::Pending],
            first_word,
            launched_s,
            hello_s: None,
            settled_s: None,
            shown_until_s: None,
            tools: None,
            revision: 0,
            kind: AgentKind::Project,
            project: None,
            session: None,
            resuming: None,
            model: None,
            servers: None,
            servers_problem: None,
            session_changed: false,
            resume_failed: false,
            dev_command_typed: false,
        }
    }

    /// The tab's title in the terminal bar: the harness for the project's agent, `editor dev` for the editor's.
    pub fn tab_title(&self) -> &str {
        match self.kind {
            AgentKind::Project => self.harness.name(),
            AgentKind::EditorDev => EDITOR_DEV_TITLE,
        }
    }

    /// Every check from `from` on is skipped, for `why`.
    fn skip_from(&mut self, from: usize, why: &str) {
        for check in &mut self.checks[from..] {
            *check = CheckStatus::Skipped(why.to_owned());
        }
        self.revision += 1;
    }

    /// **The launch line reached the shell.**
    pub fn started(&mut self) {
        self.checks[STARTED] = CheckStatus::Passed(format!("typed {} into the shell", self.first_word));
        self.revision += 1;
    }

    /// **The launch line never reached the shell**, for `why`: the shell did not start, or went away
    /// before it was typed.
    pub fn not_started(&mut self, why: String) {
        self.checks[STARTED] = CheckStatus::Failed(why);
        self.skip_from(CONNECTED, "nothing was started");
    }

    /// **The server said its client finished the handshake.** A new hello after a check failed or was
    /// skipped (the person started the agent again in the same tab) gives the self test a new window.
    pub fn hello(&mut self, client: Option<(String, String)>, tools: usize, now_s: f64) {
        self.checks[CONNECTED] = CheckStatus::Passed(match client {
            // **The line is pinned by `an_agent_tab_runs_its_self_test.rs`, which reads
            // `Agent connected: test-client 1.0 · {TOOLS} tools` verbatim** (#519). Restating
            // that row one value a line is the owner's call, so it is reported rather than
            // half-changed and left failing.
            Some((name, version)) => format!("{name} {version} · {tools} tools"),
            None => format!("an MCP client · {tools} tools"),
        });
        if self.resuming.is_none() && !matches!(self.checks[SELF_TEST], CheckStatus::Passed(_)) {
            self.checks[SELF_TEST] = CheckStatus::Pending;
            self.checks[DECISION] = CheckStatus::Pending;
            self.settled_s = None;
        }
        self.hello_s = Some(now_s);
        self.tools = Some(tools);
        self.revision += 1;
    }

    /// **The self test's results**, as `(name, ok, detail)`: every detail when all passed, the first
    /// failure otherwise.
    pub fn self_test(&mut self, checks: &[(String, bool, String)]) {
        let (decision, rest): (Vec<_>, Vec<_>) = checks.iter().partition(|(name, ..)| name == DECISION_CHECK);
        self.checks[SELF_TEST] = match rest.iter().find(|(_, ok, _)| !ok) {
            Some((name, _, detail)) => CheckStatus::Failed(format!("{name}: {detail}")),
            None => CheckStatus::Passed(rest.iter().map(|(_, _, d)| d.as_str()).collect::<Vec<_>>().join(" · ")),
        };
        // **The decision model has its own row**: its sentence says which model answered, where and how fast, or why it did not. A
        // self test that did not ask it (an older server) skips the row rather than leaving it waiting.
        self.checks[DECISION] = match decision.first() {
            Some((_, true, detail)) => CheckStatus::Passed(detail.clone()),
            Some((_, false, detail)) => CheckStatus::Failed(detail.clone()),
            None => CheckStatus::Skipped("the self test did not ask it".to_owned()),
        };
        self.revision += 1;
    }

    /// **The agent says which session it is in** (`blueprint/agent_session`), or `None` once it has left its session
    /// (omp shut down). The resume record follows it (`keep_the_resume_record`).
    pub fn session_reported(&mut self, session: Option<String>) {
        if self.session != session {
            self.session = session;
            self.session_changed = true;
        }
    }

    /// **The timeouts, and the moment the checks settled.**
    pub fn tick(&mut self, now_s: f64) {
        if self.checks[CONNECTED] == CheckStatus::Pending
            && matches!(self.checks[STARTED], CheckStatus::Passed(_))
            && now_s - self.launched_s > AGENT_HELLO_TIMEOUT_S
        {
            self.checks[CONNECTED] = CheckStatus::Failed(format!(
                "{} did not reach the editor in {AGENT_HELLO_TIMEOUT_S} s. If the terminal says command not found, install it or choose another agent in Settings, Terminal.",
                self.harness.name()
            ));
            self.checks[SELF_TEST] = CheckStatus::Skipped("needs a connected agent".to_owned());
            self.checks[DECISION] = CheckStatus::Skipped("needs a connected agent".to_owned());
            self.resume_failed = self.resuming.is_some();
            self.revision += 1;
        }
        if self.checks[SELF_TEST] == CheckStatus::Pending
            && let Some(hello) = self.hello_s
            && now_s - hello > SELF_TEST_TIMEOUT_S
        {
            self.checks[SELF_TEST] = match self.harness {
                TerminalAgent::OhMyPi => CheckStatus::Failed(format!(
                    "the agent did not run blueprint_self_test in {SELF_TEST_TIMEOUT_S} s; answer it in the terminal if it asked something, then click the agent chip to try again"
                )),
                TerminalAgent::Custom | TerminalAgent::Off => CheckStatus::Skipped(
                    "a custom command gets the self test only when it passes \"$DARK_FACTORY_SELF_TEST_PROMPT\" to its agent".to_owned(),
                ),
            };
            self.checks[DECISION] = CheckStatus::Skipped("the agent's self test did not run, so the model was not asked".to_owned());
            self.revision += 1;
        }
        if self.settled_s.is_none() && !self.pending() {
            self.settled_s = Some(now_s);
            self.revision += 1;
        }
    }

    fn pending(&self) -> bool {
        self.checks.contains(&CheckStatus::Pending)
    }

    fn failed(&self) -> bool {
        self.checks.iter().any(|c| matches!(c, CheckStatus::Failed(_)))
    }

    /// **Is the card on screen?** While anything is pending; then for a short linger, longer when
    /// something failed; and while a click on the status chip asked for it.
    pub fn card_shown(&self, now_s: f64) -> bool {
        if self.shown_until_s.is_some_and(|until| until > now_s) || self.pending() {
            return true;
        }
        let linger = if self.failed() { FAILED_LINGER_S } else { CARD_LINGER_S };
        self.settled_s.is_none_or(|settled| now_s < settled + linger)
    }

    /// **The bar's status chip**: its words and its ink.
    pub fn chip(&self) -> (String, Color) {
        (self.chip_words(), self.chip_ink(&AgentInk::of(None)))
    }

    /// **The chip's ink from the running skin** (UI-02, #210, slice 6a): the same state the words say,
    /// drawn in the skin's own role. [`AgentPost::chip`] is this with the shipped palette, so the
    /// editor's own look is unchanged by construction and a project's skin reaches the bar.
    pub fn chip_ink(&self, ink: &AgentInk) -> Color {
        if self.failed() {
            ink.danger
        } else if self.pending() {
            ink.muted
        } else {
            ink.good
        }
    }

    /// The chip's words, one sentence per state. **The one writer**: the terminal pane's
    /// `terminal_pane::terminal_pane_state` puts these on the chip and nothing rewrites them, so what a person reads and
    /// what [`AgentPost::chip`] answers are one string rather than two that agree.
    pub fn chip_words(&self) -> String {
        let name = self.harness.name();
        if self.failed() {
            format!("{name}: self test failed")
        } else if self.pending() {
            format!("{name}: checking…")
        } else {
            // **The chip's words are pinned verbatim** by the unit test below
            // (`omp connected · 22 tools`, #519), so the row is reported, not changed.
            format!("{name} connected · {} tools", self.tools.unwrap_or(0))
        }
    }

    /// **The card's heading: what is running, and which model answers it** (#477). The harness is what the card reports on; the
    /// model is the thing a person who reported "which model am I talking to?" has to be able to read, and it is on the heading
    /// because it belongs to the whole test rather than to one check.
    ///
    /// A tab started with no model says so in omp's own terms (`omp's own model`), never with a blank: a heading that dropped the
    /// model would leave the question unanswered for exactly the tab that has no answer in the editor.
    pub fn heading(&self) -> String {
        match &self.model {
            // **The heading is pinned verbatim** by
            // `an_agent_starts_with_the_model_the_settings_name.rs` (#519), so the row is reported
            // rather than changed.
            Some(model) => format!("Agent self test · {} · {model}", self.harness.name()),
            None => format!("Agent self test · {}", self.harness.name()),
        }
    }

    /// **The card's row for the servers a session has** (#484): the names the editor wrote into the session's config, and the
    /// project's file's problem when it had one. `None` on a tab whose launch never decided them, so a card built before this
    /// existed draws what it drew before rather than an empty row.
    ///
    /// **The set is what the editor wrote, not what omp loaded.** omp discovers its machine-level servers with no way to scope
    /// them (measured on v18.22.0: the table in [`crate::agent_servers`]'s header), and this row says what the session is
    /// *for*; the difference is requested upstream (`can1357/oh-my-pi#19573`) rather than guessed at here.
    pub fn servers_row(&self) -> Option<String> {
        let servers = self.servers.as_ref()?;
        let mut said = format!("{} (this session's set): {}", Self::SERVER_ROW_LABEL, servers.words());
        if let Some(problem) = &self.servers_problem {
            // **The problem keeps a line of its own** (#519): this read `MCP servers (this session's
            // set): a, b · .mcp.json: …`, the set and the file's problem on one line with a middle
            // dot between them. They are two values, and the card draws them as two lines.
            said.push('\n');
            said.push_str(problem);
        }
        Some(said)
    }

    /// **The row the servers are named on**: after the decision model, so the five checks' rows keep their order and this reads
    /// as what the session is, not as a sixth test that could fail.
    pub const SERVER_ROW_LABEL: &str = "MCP servers";

    /// **The first check that failed, in a sentence** (`Agent connected: omp did not reach the editor…`), or `None` when none has.
    /// A failure's reason belongs on the card and in the LED's tooltip, never in a chip of the bar (#423).
    pub fn failure(&self) -> Option<String> {
        self.checks.iter().zip(CHECK_LABELS).find_map(|(check, label)| match check {
            CheckStatus::Failed(why) => Some(format!("{label}: {why}")),
            _ => None,
        })
    }

    /// **What the bar's LED says when it is hovered**: the state in a sentence, the reason when a check failed, and what a click does.
    pub fn led_tooltip(&self) -> String {
        let state = match self.failure() {
            Some(why) => format!("{} ({why})", self.chip_words()),
            None => self.chip_words(),
        };
        format!("{state}. Click to show the self test again")
    }

    /// **The agent's LED** (feedback-1794230412409: *"where are the LEDs?"*): what the status chip says in words, in light. A
    /// failed check is [`bevy_gooey::LedState::Failed`], a check still waiting is [`bevy_gooey::LedState::Busy`], and every check
    /// passed or skipped is [`bevy_gooey::LedState::Live`]; the order is the chip's, so the two never disagree. `bevy_gooey` draws
    /// each state with its own silhouette and its word beside the dot, so the light is never the only signal.
    pub fn led(&self) -> bevy_gooey::LedState {
        if self.failed() {
            bevy_gooey::LedState::Failed
        } else if self.pending() {
            bevy_gooey::LedState::Busy
        } else {
            bevy_gooey::LedState::Live
        }
    }

    /// **A click on the status chip**: the card comes back for a while, and an omp self test that
    /// failed after its agent connected is asked again. `true` when the caller is to type
    /// [`SELF_TEST_PROMPT`] into the tab, which is at omp's prompt.
    pub fn rerun(&mut self, now_s: f64) -> bool {
        self.shown_until_s = Some(now_s + FAILED_LINGER_S);
        self.revision += 1;
        if self.harness == TerminalAgent::OhMyPi
            && matches!(self.checks[CONNECTED], CheckStatus::Passed(_))
            && matches!(self.checks[SELF_TEST], CheckStatus::Failed(_))
        {
            self.checks[SELF_TEST] = CheckStatus::Pending;
            self.checks[DECISION] = CheckStatus::Pending;
            self.hello_s = Some(now_s);
            self.settled_s = None;
            return true;
        }
        false
    }
}

/// **`s` as one POSIX shell word**: in single quotes, which a shell takes literally, with each `'`
/// written the POSIX way (`'\''`).
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// **What a new agent tab types, the environment its shell gets, and its self-test record.**
pub struct AgentLaunch {
    /// The launch line, with its `\r`; empty when nothing can be started (the post says why).
    pub line: Vec<u8>,
    pub env: Vec<(String, String)>,
    pub post: AgentPost,
}

/// **The MCP config a person's agent is handed**, with `args` extra on the server line.
///
/// **One builder, because there is one way an agent is connected.** The terminal tab writes this and an
/// agent the benchmark launches reads it (`blueprint/agent_setup`, BM-02), so a change to how an agent
/// finds the editor cannot leave one of them measuring or using a stale path. `token` is the tab's
/// (`DARK_FACTORY_AGENT_TOKEN`), which is how the editor tells two agents' work apart.
pub fn mcp_config(
    server: &Path,
    port: u16,
    token: &str,
    project: Option<&Path>,
    args: &[String],
) -> Value {
    let mut base: Vec<String> = project
        .map_or_else(Vec::new, |p| vec!["--project".to_owned(), p.to_string_lossy().into_owned()]);
    base.extend(args.iter().cloned());
    json!({
        "mcpServers": {
            MCP_SERVER_NAME: {
                "type": "stdio",
                "command": server.to_string_lossy(),
                "args": base,
                "env": {"BEVY_BRP_PORT": port.to_string(), "DARK_FACTORY_AGENT_TOKEN": token},
            },
        },
    })
}

/// **Plan an agent tab**: write the MCP configs, and decide the line and the environment.
///
/// Check 0 fails, and nothing is typed, when the editor has no agent setup, no remote protocol, no
/// server binary beside it, or a config could not be written. omp is given its config as an extension
/// folder (`omp -e <dir>`); a custom command reads `$DARK_FACTORY_MCP_CONFIG` or `$DARK_FACTORY_MCP` itself.
/// folder (`omp -e <dir>`); a custom command reads `$DARK_FACTORY_MCP_CONFIG` or `$DARK_FACTORY_MCP` itself.
///
/// **The model omp runs is the settings'** (#477): [`plan_with_model`] is what a launch from the editor uses, and this
/// takes no model, so a caller that has none starts omp on its own pick.
pub fn plan(
    harness: TerminalAgent,
    command: Option<&str>,
    setup: Option<&AgentSetup>,
    project: Option<&Path>,
    now_s: f64,
) -> AgentLaunch {
    plan_resuming(harness, command, setup, project, None, now_s)
}

/// **[`plan`], for an omp tab that picks a remembered session back up** (`omp --resume <id>`): no self-test prompt is
/// typed, because the session already has its history and a person has not asked for a turn, and the self test is skipped
/// with that said. `resume` names the session; anything but an omp harness, or an id that is not a session id, starts
/// nothing and says so on the card.
pub fn plan_resuming(
    harness: TerminalAgent,
    command: Option<&str>,
    setup: Option<&AgentSetup>,
    project: Option<&Path>,
    resume: Option<&str>,
    now_s: f64,
) -> AgentLaunch {
    plan_with_model(AgentKind::Project, harness, command, setup, project, resume, None, now_s)
}

/// **[`plan_resuming`] with the model the settings name** (#477, `feedback-1794783326602`): `model` is typed as `--model` on an
/// omp launch, so every editor on the LAN starts an agent the same way, and it is on the tab's card
/// ([`AgentPost::heading`]).
///
/// **One builder, because there is one launch line.** The fresh form and the resume form are built in the same
/// `match` below, so a flag added to one cannot be left off the other. `None` (or nothing but spaces) omits `--model`
/// entirely: omp matches a model by name and an empty one is a value it would have to refuse, which is not something the
/// editor should type into a person's shell.
///
/// Only an omp tab is handed it. A custom command keeps its own flags, which is what its name promises.
///
/// **`kind` decides where the agent works and what it is handed** ([`AgentKind`]):
///
/// | | the project's | the editor development agent |
/// |---|---|---|
/// | its config | `<files>/mcp.json`, `<files>/omp` | `<files>/editor_dev/…`, never the project's |
/// | the server's `--project` | the open project | none: the server follows the editor |
/// | the line | the self-test prompt, or `--resume <id>` | no prompt (the editor types `/editor-dev` after the hello), or `--restore <id>` after a relaunch |
/// | its harness | the settings' | omp only |
/// | its checkout | — | [`crate::chrome_files::editor_source`], refused at the first check when there is none |
///
/// For an editor development tab `resume` is the session a relaunch carries (`--restore-dev-agent`), which `--restore`
/// continues mid-turn: the agent asked for the relaunch, so it is the one that goes on.
#[allow(clippy::too_many_arguments)]
pub fn plan_with_model(
    kind: AgentKind,
    harness: TerminalAgent,
    command: Option<&str>,
    setup: Option<&AgentSetup>,
    project: Option<&Path>,
    resume: Option<&str>,
    model: Option<&str>,
    now_s: f64,
) -> AgentLaunch {
    // **Only an omp tab is handed a model** (#477): a custom command keeps its own flags, and a harness the editor does not run
    // gets none, so the value is dropped here rather than carried on a card that would then report a model nothing used.
    let model = model.map(str::trim).filter(|m| !m.is_empty() && harness == TerminalAgent::OhMyPi);
    let token = format!(
        "{:x}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
    );
    let command = command.map(str::trim).filter(|c| !c.is_empty());
    let first_word = match harness {
        TerminalAgent::Custom => command.and_then(|c| c.split_whitespace().next()).unwrap_or(harness.name()),
        TerminalAgent::OhMyPi | TerminalAgent::Off => harness.name(),
    };
    let mut post = AgentPost::new(harness, token.clone(), first_word.to_owned(), now_s);
    post.project = project.map(Path::to_path_buf);
    post.kind = kind;
    post.resuming = resume.map(str::to_owned);
    // Said on the card even when the launch is refused below: a person who set a model wants to read which one was asked for.
    post.model = model.map(str::to_owned);
    let nothing = |mut post: AgentPost, why: String| {
        post.checks[SERVER] = CheckStatus::Failed(why);
        post.skip_from(STARTED, "nothing was started");
        AgentLaunch { line: Vec::new(), env: Vec::new(), post }
    };
    if harness == TerminalAgent::Off {
        return nothing(post, "no terminal agent is chosen: pick one in Settings, Terminal".to_owned());
    }
    if let Some(id) = resume {
        if harness != TerminalAgent::OhMyPi {
            return nothing(post, "only an omp session can be resumed".to_owned());
        }
        if !crate::agent_resume::is_session_id(id) {
            return nothing(post, format!("{id:?} is not a session id, so nothing was resumed"));
        }
    }
    if kind == AgentKind::EditorDev && harness != TerminalAgent::OhMyPi {
        return nothing(post, "the editor dev agent runs in omp: choose omp in Settings, Terminal".to_owned());
    }
    let source = crate::chrome_files::editor_source();
    if kind == AgentKind::EditorDev && source.is_none() {
        return nothing(post, NO_CHECKOUT.to_owned());
    }
    let Some(setup) = setup else {
        return nothing(post, "this editor was started without an agent setup, so it cannot hand an agent its tools".to_owned());
    };
    let Some(port) = setup.port else {
        return nothing(post, "this build has no remote protocol (the debugger feature), so no agent can reach the editor".to_owned());
    };
    if !setup.server.is_file() {
        return nothing(
            post,
            format!("the tools server is not at {}: build it with cargo build -p {MCP_BINARY}", setup.server.display()),
        );
    }
    // **The session's servers are one set** (#484): the editor's, plus whatever the open project declares in any of the four
    // files omp reads for a project ([`crate::agent_servers::PROJECT_SERVERS_FILES`]). The plain harness config
    // (`$DARK_FACTORY_MCP_CONFIG`) stays the editor's server alone, because it is what a custom command is handed and that
    // command's own config is its business; the omp extension folder's `.mcp.json` is where the whole session set is written,
    // which is the file omp reads for this launch.
    // **The editor development agent is handed no project** (its server follows the editor), and none of the project's own
    // servers: it works on the editor's checkout, not on the game.
    let server_project = match kind {
        AgentKind::Project => project,
        AgentKind::EditorDev => None,
    };
    let (servers, servers_problem) = crate::agent_servers::project_servers_for(server_project);
    post.servers = Some(servers.clone());
    post.servers_problem = servers_problem;
    let server_args: Vec<String> = match kind {
        AgentKind::Project => Vec::new(),
        AgentKind::EditorDev => EDITOR_DEV_SERVER_ARGS.iter().map(|arg| (*arg).to_owned()).collect(),
    };
    let config = mcp_config(&setup.server, port, &token, server_project, &server_args);
    let session_config = crate::agent_servers::session_config(&config, server_project);
    let config_text = match serde_json::to_string_pretty(&config) {
        Ok(text) => text + "\n",
        Err(e) => return nothing(post, format!("the MCP config did not serialise: {e}")),
    };
    let session_text = match serde_json::to_string_pretty(&session_config) {
        Ok(text) => text + "\n",
        Err(e) => return nothing(post, format!("the session's MCP config did not serialise: {e}")),
    };
    let files = match kind {
        AgentKind::Project => setup.files.clone(),
        AgentKind::EditorDev => setup.files.join(EDITOR_DEV_DIR),
    };
    let config_file = files.join(MCP_CONFIG_FILE);
    let omp_dir = files.join(OMP_EXTENSION_DIR);
    let mut writes = vec![(config_file.clone(), config_text.clone())];
    if harness == TerminalAgent::OhMyPi {
        writes.push((omp_dir.join(OMP_MCP_FILE), session_text));
        writes.push((omp_dir.join(OMP_EXTENSION_ENTRY), OMP_EXTENSION_SOURCE.to_owned()));
    }
    // **Written on every launch**: a harness reads its config when it starts, so the newest token is
    // the one the starting agent needs. Atomically, so a harness starting in another tab never reads
    // half a config.
    for (path, text) in &writes {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| blueprint_model::atomic_file::write(path, text));
        if let Err(e) = written {
            return nothing(post, format!("{}: {e}", path.display()));
        }
    }
    post.checks[SERVER] = CheckStatus::Passed(format!("{MCP_BINARY} on port {port}"));
    // **The model flag, one expression both forms read.** `None` is no flag at all: `--model ''` is a value omp would refuse,
    // and a person who names no model wants omp's own pick rather than an error.
    let model_flag = model.map(|m| format!(" --model {}", shell_quote(m))).unwrap_or_default();
    let extension = shell_quote(&omp_dir.to_string_lossy());
    let line = match (harness, kind) {
        (TerminalAgent::OhMyPi, AgentKind::Project) => match resume {
            Some(session) => {
                post.checks[SELF_TEST] = CheckStatus::Skipped("a resumed session is not asked its self test again".to_owned());
                post.checks[DECISION] = CheckStatus::Skipped("a resumed session is not asked its self test again".to_owned());
                format!("omp -e {extension}{model_flag} --resume {}\r", shell_quote(session))
            }
            None => format!("omp -e {extension}{model_flag} {}\r", shell_quote(SELF_TEST_PROMPT)),
        },
        (TerminalAgent::OhMyPi, AgentKind::EditorDev) => {
            let why = match resume {
                Some(_) => "a restored session continues the turn it was in",
                None => "the editor dev agent starts on /editor-dev, not on the self test",
            };
            post.checks[SELF_TEST] = CheckStatus::Skipped(why.to_owned());
            post.checks[DECISION] = CheckStatus::Skipped(why.to_owned());
            match resume {
                Some(session) => format!("omp -e {extension}{model_flag} --restore {}\r", shell_quote(session)),
                None => format!("omp -e {extension}{model_flag}\r"),
            }
        }
        (TerminalAgent::Custom | TerminalAgent::Off, _) => match command {
            Some(command) => format!("{command}\r"),
            None => {
                post.checks[STARTED] =
                    CheckStatus::Failed("Custom command is not set: add terminal_agent_command to settings.yaml".to_owned());
                post.skip_from(CONNECTED, "nothing was started");
                String::new()
            }
        },
    };
    let mut env = vec![
        ("BEVY_BRP_PORT".to_owned(), port.to_string()),
        ("DARK_FACTORY_MCP".to_owned(), setup.server.to_string_lossy().into_owned()),
        ("DARK_FACTORY_MCP_CONFIG".to_owned(), config_file.to_string_lossy().into_owned()),
        ("DARK_FACTORY_AGENT_TOKEN".to_owned(), token),
        ("DARK_FACTORY_SELF_TEST_PROMPT".to_owned(), SELF_TEST_PROMPT.to_owned()),
        ("DARK_FACTORY_AGENT_KIND".to_owned(), kind.name().to_owned()),
    ];
    if let (AgentKind::EditorDev, Some(source)) = (kind, &source) {
        env.push(("DARK_FACTORY_EDITOR_SOURCE".to_owned(), source.to_string_lossy().into_owned()));
    }
    AgentLaunch { line: line.into_bytes(), env, post }
}

/// `blueprint/agent_hello`'s body.
/// **The longest a refusal's quoted id may be**: a model id is short, and a screen row that carried a whole paragraph of some
/// program's output is not omp refusing a model. Comfortably over any `provider/model` and far under a row.
const REFUSED_ID_MAX: usize = 200;

/// **Did the agent tab's own screen say omp refused the model it was started with?** (#477's third design note: *"A model id that
/// omp refuses must read back as a failed check on the self-test card, naming the id and what omp said, never a silent fallback to
/// the default."*)
///
/// The tab is a shell, so the editor holds no exit code: what it holds is the screen, and omp's refusal is two lines of it
/// (`MODEL_REFUSED_LEAD`). `true` when the drawn tab's screen carries a refusal **for the model this launch named**, in which case
/// its record's **Agent connected** row is failed with the id, omp's own words, and the setting to fix, and the two later rows are
/// skipped: the session never started, so there is nothing to ask.
///
/// **Only while the row is still waiting, and only for this tab's own model.** Two things that would otherwise turn a working session
/// into a failed card: a session that has *connected* is a session omp accepted, so nothing later on its screen is a refusal of its
/// launch — and an agent that quotes this message in its own answer, runs `omp --model x` in the tab, or prints a tool result holding
/// the words is not omp refusing anything. So the scan is gated on [`CheckStatus::Pending`] and the id has to equal the model the tab
/// was started with ([`AgentPost::model`]), which is the only model a refusal from this launch can name.
pub fn read_a_refused_model(terminal: &mut Terminal) -> bool {
    let Some(tab) = terminal.tab_mut() else {
        return false;
    };
    let Some(started_with) = tab.agent().and_then(|post| post.model.clone()) else {
        return false;
    };
    if !tab.agent().is_some_and(|post| post.checks[CONNECTED] == CheckStatus::Pending) {
        return false;
    }
    // The rows as the pane last built them: a tab that is not drawn this frame has none, and its refusal is read the frame it is.
    let rows: Vec<String> = tab.screen_mut().lines().iter().map(|line| line.cells.iter().map(|cell| cell.ch).collect()).collect();
    let Some(id) = refused_model_in(&rows).filter(|id| *id == started_with) else {
        return false;
    };
    let Some(post) = tab.agent_mut() else {
        return false;
    };
    post.checks[CONNECTED] = CheckStatus::Failed(format!(
        "{} refused the model {id:?}: it said {id:?} was not found, so no session started. Set terminal_agent_model in settings.yaml to a model omp has (omp models lists them), or leave the key out to run omp's own.",
        post.harness.name()
    ));
    post.skip_from(SELF_TEST, "the agent never started");
    post.revision += 1;
    true
}

/// **The model a screen says omp refused**, when it says one: the id between [`MODEL_REFUSED_LEAD`] and [`MODEL_REFUSED_TAIL`] on a
/// row, when it is short enough to be an id ([`REFUSED_ID_MAX`]) and is not empty.
fn refused_model_in(rows: &[String]) -> Option<String> {
    for row in rows {
        let Some(at) = row.find(MODEL_REFUSED_LEAD) else {
            continue;
        };
        let rest = &row[at + MODEL_REFUSED_LEAD.len()..];
        let Some(end) = rest.find(MODEL_REFUSED_TAIL) else {
            continue;
        };
        let id = &rest[..end];
        if !id.is_empty() && id.len() <= REFUSED_ID_MAX {
            return Some(id.to_owned());
        }
    }
    None
}

/// `blueprint/agent_hello`'s body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    token: Option<String>,
    client: Option<Client>,
    tools: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Client {
    name: String,
    version: String,
}

/// `blueprint/self_test_result`'s body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelfTestResult {
    token: Option<String>,
    checks: Vec<SelfTestCheck>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelfTestCheck {
    name: String,
    ok: bool,
    detail: String,
}

/// **An MCP server Dark Factory's terminal started says its agent connected.** `{"known": true}` when
/// the token is a tab's, `false` for any other token or none.
pub fn agent_hello(terminal: &mut Terminal, params: &Value, now_s: f64) -> Result<Value, String> {
    let hello: Hello = serde_json::from_value(params.clone())
        .map_err(|e| format!("agent_hello takes token, client {{name, version}} and tools: {e}"))?;
    let post = hello.token.as_deref().and_then(|token| terminal.agent_with_token_mut(token));
    let Some(post) = post else {
        return Ok(json!({"known": false}));
    };
    post.hello(hello.client.map(|c| (c.name, c.version)), hello.tools, now_s);
    // **An editor development tab is told its command once its agent is there to read it** (`.omp/commands/editor-dev.md`): typed,
    // not given on the launch line, so it is one path whether or not omp expands a slash command passed as an argument. A
    // restored tab is not told: it continues the turn it was in.
    let types_the_command = post.kind == AgentKind::EditorDev && post.resuming.is_none() && !post.dev_command_typed;
    if types_the_command {
        post.dev_command_typed = true;
        let token = post.token.clone();
        terminal.write_to_agent(&token, format!("{EDITOR_DEV_COMMAND}\r").as_bytes())?;
    }
    Ok(json!({"known": true}))
}

/// **`blueprint_self_test`'s results, for the tab whose token they carry.**
pub fn self_test_result(terminal: &mut Terminal, params: &Value) -> Result<Value, String> {
    const SHAPE: &str = "self_test_result takes token and checks: [{name, ok, detail}]";
    let result: SelfTestResult = serde_json::from_value(params.clone()).map_err(|e| format!("{SHAPE}: {e}"))?;
    if result.checks.is_empty() {
        return Err(format!("{SHAPE}: checks is empty, so there is nothing to show"));
    }
    let post = result.token.as_deref().and_then(|token| terminal.agent_with_token_mut(token));
    let Some(post) = post else {
        return Ok(json!({"known": false}));
    };
    let checks: Vec<(String, bool, String)> = result.checks.into_iter().map(|c| (c.name, c.ok, c.detail)).collect();
    post.self_test(&checks);
    Ok(json!({"known": true}))
}

/// `blueprint/agent_session`'s body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionReport {
    token: Option<String>,
    session: Option<String>,
}

/// **An omp extension a terminal tab started says which session it is in**, or that it left its session (`session: null`),
/// for the tab whose token it carries. `{"known": true}` when the token is a tab's. The id is typed into a shell on the
/// next launch, so one that is not a session id is refused here.
pub fn agent_session(terminal: &mut Terminal, params: &Value) -> Result<Value, String> {
    const SHAPE: &str = "agent_session takes token and session (a session id, or null once the agent left its session)";
    let report: SessionReport = serde_json::from_value(params.clone()).map_err(|e| format!("{SHAPE}: {e}"))?;
    if let Some(id) = &report.session
        && !crate::agent_resume::is_session_id(id)
    {
        return Err(format!("{SHAPE}: {id:?} is not a session id"));
    }
    let post = report.token.as_deref().and_then(|token| terminal.agent_with_token_mut(token));
    let Some(post) = post else {
        return Ok(json!({"known": false}));
    };
    post.session_reported(report.session);
    Ok(json!({"known": true}))
}

/// **Open an agent tab** of the chosen harness, `cols` by `rows`: the project's where the next shell starts, its server told
/// the open project, or the editor development agent in the editor's checkout. What the `Invoke Agent` button, the `Agent`
/// and `Dev` chips and `agent.editor_dev` do.
pub fn open_agent_tab(
    terminal: &mut Terminal,
    kind: AgentKind,
    cols: u16,
    rows: u16,
    setup: Option<&AgentSetup>,
    root: Option<&crate::project_assets::ProjectRoot>,
    now_s: f64,
) -> usize {
    open_agent_tab_resuming(terminal, kind, cols, rows, setup, root, None, now_s)
}

/// **[`open_agent_tab`] for an omp session to pick back up**: the project's that was running when the editor closed
/// (`omp --resume`), or the editor development agent's a relaunch carries (`omp --restore`).
#[allow(clippy::too_many_arguments)]
pub fn open_agent_tab_resuming(
    terminal: &mut Terminal,
    kind: AgentKind,
    cols: u16,
    rows: u16,
    setup: Option<&AgentSetup>,
    root: Option<&crate::project_assets::ProjectRoot>,
    resume: Option<&str>,
    now_s: f64,
) -> usize {
    let project = root.and_then(crate::project_assets::ProjectRoot::current);
    let launch = plan_with_model(
        kind,
        terminal.agent(),
        terminal.agent_command(),
        setup,
        project.as_deref(),
        resume,
        terminal.agent_model(),
        now_s,
    );
    // **The editor development agent works in the editor's checkout**; when there is none the launch above refused at its first
    // check, and the tab opens where any shell would, to show the card.
    let cwd = match (kind, crate::chrome_files::editor_source()) {
        (AgentKind::EditorDev, Some(source)) => source,
        _ => terminal.next_cwd(),
    };
    terminal.spawn_agent(cols, rows, &cwd, launch)
}

/// The agent tabs' timeouts, each frame.
pub struct TerminalAgentPlugin;

impl Plugin for TerminalAgentPlugin {
    fn build(&self, app: &mut App) {
        // The refusal is read before the timeouts, so a tab whose model omp refused fails with omp's own words rather than the
        // minute-long "did not reach the editor" a silent session would earn.
        app.add_systems(Update, (read_the_refusal_each_frame, tick_the_agents, keep_the_resume_record).chain())
            // **The status band's agent light** (#514), in the band's column rather than the terminal's: it is up whether or not the pane
            // is, which is the whole point of the region. It runs after the timeouts and the refusal so a check that failed this frame is
            // what the light says, and only on the editor, which is the only screen whose frame holds a band.
            .add_systems(
                Update,
                paint_the_band
                    .after(tick_the_agents)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            // **And the band light reads at the band's own type size** (#514), by the rule the terminal bar's light follows in
            // `terminal_pane::size_the_leds` — restated here for this one light rather than by widening that function's marker to
            // `pub(crate)`. The pane's LED sizing is gated on the pane being up and is read by a file three clusters touch this wave;
            // a band that reached into it was a merge collision waiting to happen (gate 124: the terminal bar's LED came out unsized
            // in the merge). This system owns nothing but the band's own light.
            .add_systems(
                Update,
                size_the_band_led
                    .after(bevy_gooey::GooeySystems::Style)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}

/// **[`read_a_refused_model`] for every agent tab whose screen is drawn this frame.**
fn read_the_refusal_each_frame(mut terminal: ResMut<Terminal>) {
    if read_a_refused_model(&mut terminal) {
        terminal.set_changed();
    }
}

/// **Run every post's timeouts**, marking the terminal changed only when one moved: the pane redraws
/// on a revision, and a `Terminal` changed every frame would tell every reader it changed.
fn tick_the_agents(mut terminal: ResMut<Terminal>, time: Res<Time<Real>>) {
    let now = time.elapsed_secs_f64();
    let mut moved = false;
    for post in terminal.bypass_change_detection().agent_posts_mut() {
        let before = post.revision;
        post.tick(now);
        moved |= post.revision != before;
    }
    if moved {
        terminal.set_changed();
    }
}

/// **The record of what is running in each project follows what the agents say** ([`crate::agent_resume`]).
///
/// A project's record is the newest session an open agent tab of it holds, or nothing: written when a tab reports a
/// session, struck out when its agent leaves the session, when its tab is closed ([`Terminal::take_ended_agents`]: the
/// person closed it, or typed `exit` at its shell), and when a resumed agent never connected. **Nothing here runs when
/// the editor quits**, so a record that is still there at the next launch is an agent that was running when it closed.
/// A record that cannot be written or read is said in the pane's refusal, not dropped.
fn keep_the_resume_record(mut terminal: ResMut<Terminal>, setup: Option<Res<AgentSetup>>) {
    let Some(setup) = setup else {
        return;
    };
    let quiet = terminal.bypass_change_detection();
    let mut ended = quiet.take_ended_agents();
    for post in quiet.agent_posts_mut() {
        let failed = std::mem::take(&mut post.resume_failed);
        if failed {
            post.session = None;
        }
        if (std::mem::take(&mut post.session_changed) || failed)
            && let Some(project) = &post.project
        {
            ended.push((project.clone(), post.kind));
        }
    }
    ended.sort();
    ended.dedup();
    let mut refused = Vec::new();
    for (project, kind) in ended {
        let session = quiet
            .agent_posts_mut()
            .filter(|post| post.project.as_deref() == Some(project.as_path()) && post.kind == kind)
            .filter_map(|post| post.session.clone())
            .last();
        let settled = match &session {
            Some(session) => crate::agent_resume::remember(&setup.files, &project, kind, TerminalAgent::OhMyPi.name(), session),
            None => crate::agent_resume::forget(&setup.files, &project, kind),
        };
        if let Err(why) = settled {
            refused.push(format!("the agent's resume record for {} could not be kept: {why}", project.display()));
        }
    }
    for why in refused {
        terminal.refuse(why);
    }
}

/// **The status band's agent light follows the drawn agent tab** (#514).
///
/// The band carries one region saying what the agent is doing and which decision model answers it (`chrome::spawn_agent_band`), and this
/// is the agent's half: the same `AgentPost` the terminal bar's light reads, so the two never disagree, painted in one place with the
/// state word beside the dot and the whole `led_tooltip` sentence in the half's hover.
///
/// **Compare before writing**, the rule `tests/no_system_writes_every_frame.rs` states: `Led`, `Text` and `Tooltip` are change-detected and
/// this runs every frame. With no tab the light is dark and says `off`, and the hover names what to press — the band is where a person who
/// has never raised the terminal meets the agent, so `Agent off` alone would leave them looking for a control.
pub fn paint_the_band(
    terminal: Option<Res<crate::terminal::Terminal>>,
    mut halves: Query<&mut bevy_gooey::Tooltip, With<crate::chrome::AgentBandHalf>>,
    mut leds: Query<(&mut bevy_gooey::Led, &Children), With<crate::chrome::AgentBandLed>>,
    mut words: Query<&mut Text, With<bevy_gooey::LedWord>>,
) {
    let post = terminal.as_deref().and_then(|terminal| terminal.tab()).and_then(|tab| tab.agent());
    let (state, said) = match post {
        Some(post) => (post.led(), post.led_tooltip()),
        None => (bevy_gooey::LedState::Off, band_off_words()),
    };
    for mut tip in &mut halves {
        if tip.text != said {
            tip.text.clone_from(&said);
        }
    }
    for (mut led, children) in &mut leds {
        if led.0 != state {
            led.0 = state;
        }
        // **Only the word, never the subject** (#597): `bevy_gooey::led` draws two words beside the dot — the light's name and the state — and
        // marks the state one `LedWord`. This loop used to write the state into *every* text child, so it overwrote `Agent` with `off` before the
        // frame was drawn and the band read `○ off off`: the chip's subject was gone, and the only way to tell the agent's light from the
        // decision model's beside it was to guess. `bevy_gooey` maintains the word itself (`led::update_leds` keys on `LedWord`), so this is
        // the state's write and it says so.
        for child in children.iter() {
            if let Ok(mut text) = words.get_mut(child)
                && text.0 != state.word()
            {
                text.0 = state.word().to_owned();
            }
        }
    }
}

/// **The band's light is drawn at the band's own type size** (#514).
///
/// `bevy_gooey::led` sizes its words from the skin's `text_size * text_scale`, while the band's words are a type role times the person's
/// text size, so at anything but the shipped scale the light stood out from the sentence beside it — the defect `#422` fixed for the
/// terminal bar, by [`crate::terminal_pane::size_the_leds`]. This is that rule for the one light this module owns: the words take
/// [`AGENT_BAND_ROLE`]'s size and the dot keeps its relation to them.
///
/// **Deliberately not a call into the pane's function**: that one is private to `terminal_pane`, gated on the pane being up, and read by a
/// file several branches touch this wave. A band that reached into it was a merge collision — and gate 124 measured the cost, with the
/// terminal bar's own LED coming out unsized once the branches were merged. This system touches only [`crate::chrome::AgentBandLed`].
fn size_the_band_led(
    leds: Query<(&Children, &crate::chrome::AgentBandLed)>,
    roles: Query<&bevy_gooey::Role>,
    mut fonts: Query<&mut TextFont, With<Text>>,
    mut dots: Query<&mut Node>,
) {
    // The dot's side as a share of its word's size, which is `bevy_gooey`'s own ratio: the dot keeps its relation to the word when the
    // word takes the band's size.
    const DOT_DOT_SIZES: f32 = 1.1;
    let size = crate::chrome::font(AGENT_BAND_ROLE).font_size;
    let side = Val::Px(AGENT_BAND_ROLE.px() * crate::chrome::text_scale() * DOT_DOT_SIZES);
    for (children, _) in &leds {
        for child in children.iter() {
            if let Ok(mut font) = fonts.get_mut(child) {
                if font.font_size != size {
                    font.font_size = size;
                }
            } else if roles.get(child) == Ok(&bevy_gooey::Role::LedDot)
                && let Ok(mut dot) = dots.get_mut(child)
                && (dot.width != side || dot.height != side)
            {
                dot.width = side;
                dot.height = side;
            }
        }
    }
}

/// **The type role the band's light is drawn at**: the band's own label size, so the light reads with the words either side of it.
pub const AGENT_BAND_ROLE: crate::chrome::text::Role = crate::chrome::text::LABEL;

/// **What the band's agent half says when no agent tab is open**: that nothing is running, and the chord that opens the pane where an agent
/// is started. A light that said only `off` would be a dead end in the state a person meets first (the terminal starts collapsed, #424).
pub fn band_off_words() -> String {
    format!(
        "No agent is running. {} raises the terminal, where Start agent opens one.",
        crate::terminal_pane::chord_words(&crate::chords::chord(crate::chords::Fixed::TerminalCollapse))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A setup in a fresh temporary folder, with a file standing in for the server binary.
    fn setup(tag: &str) -> AgentSetup {
        let root = std::env::temp_dir().join(format!("terminal_agent_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{}: {e}", root.display()));
        let server = root.join(MCP_BINARY);
        std::fs::write(&server, "").unwrap_or_else(|e| panic!("{}: {e}", server.display()));
        AgentSetup { port: Some(15799), server, files: root.join("agents") }
    }

    #[test]
    fn an_omp_plan_types_omp_with_its_extension_and_writes_the_servers_config() {
        let setup = setup("omp");
        let launch = plan(TerminalAgent::OhMyPi, None, Some(&setup), Some(Path::new("/tmp/p")), 0.0);
        let omp = setup.files.join("omp");
        assert_eq!(
            String::from_utf8_lossy(&launch.line),
            format!("omp -e '{}' '{SELF_TEST_PROMPT}'\r", omp.display())
        );
        let text = std::fs::read_to_string(omp.join(".mcp.json")).unwrap_or_else(|e| panic!("{e}"));
        let config: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
        let server = &config["mcpServers"]["dark_factory"];
        assert_eq!(server["args"], json!(["--project", "/tmp/p"]));
        assert_eq!(server["env"]["BEVY_BRP_PORT"], "15799");
        assert_eq!(server["env"]["DARK_FACTORY_AGENT_TOKEN"], launch.post.token.as_str());
        assert!(omp.join("index.ts").is_file(), "omp resolves an extension folder to its index.ts");
        assert_eq!(launch.post.checks[0], CheckStatus::Passed("dark_factory_mcp on port 15799".to_owned()));
        assert!(launch.env.contains(&("DARK_FACTORY_AGENT_TOKEN".to_owned(), launch.post.token.clone())));
    }

    #[test]
    fn a_missing_server_starts_nothing_and_says_where_it_looked() {
        let mut setup = setup("missing");
        setup.server = setup.files.join("not_here");
        let launch = plan(TerminalAgent::OhMyPi, None, Some(&setup), None, 0.0);
        assert!(
            matches!(&launch.post.checks[0], CheckStatus::Failed(why) if why.contains("is not at")),
            "{:?}",
            launch.post.checks[0]
        );
        for check in &launch.post.checks[1..] {
            assert!(matches!(check, CheckStatus::Skipped(_)), "{check:?}");
        }
        assert!(launch.line.is_empty(), "nothing is typed when there is no server");
    }

    #[test]
    fn a_custom_agent_with_no_command_says_which_key_to_set() {
        let setup = setup("custom");
        let launch = plan(TerminalAgent::Custom, None, Some(&setup), None, 0.0);
        assert!(
            matches!(&launch.post.checks[1], CheckStatus::Failed(why) if why.contains("terminal_agent_command")),
            "{:?}",
            launch.post.checks[1]
        );
        assert!(launch.line.is_empty());
    }

    /// **The editor development agent is planned apart from the project's**: its own config folder, a server told no project,
    /// no self-test prompt on the line (the editor types `/editor-dev` after the hello), and the kind and checkout in its
    /// environment. Run from this crate's own checkout, which `crate::chrome_files::editor_source` detects.
    #[test]
    fn an_editor_dev_plan_has_its_own_folder_no_project_and_no_prompt() {
        let setup = setup("editor_dev");
        let launch = plan_with_model(AgentKind::EditorDev, TerminalAgent::OhMyPi, None, Some(&setup), Some(Path::new("/tmp/p")), None, None, 0.0);
        let omp = setup.files.join(EDITOR_DEV_DIR).join(OMP_EXTENSION_DIR);
        assert_eq!(String::from_utf8_lossy(&launch.line), format!("omp -e '{}'\r", omp.display()), "no prompt: the command is typed after the hello");
        let text = std::fs::read_to_string(omp.join(OMP_MCP_FILE)).unwrap_or_else(|e| panic!("{e}"));
        let config: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
        assert_eq!(
            config["mcpServers"][MCP_SERVER_NAME]["args"],
            json!(["--surface", "editor_dev"]),
            "the server is told no project (it follows the editor) and the editor_dev surface, which serves the development tools (HC-06, #773)"
        );
        assert!(!setup.files.join(OMP_EXTENSION_DIR).exists(), "the project agent's folder is not written");
        assert!(launch.env.contains(&("DARK_FACTORY_AGENT_KIND".to_owned(), "editor_dev".to_owned())));
        let source = crate::chrome_files::editor_source().unwrap_or_else(|| panic!("this test runs in a checkout"));
        assert!(launch.env.contains(&("DARK_FACTORY_EDITOR_SOURCE".to_owned(), source.to_string_lossy().into_owned())));
        assert!(matches!(launch.post.checks[SELF_TEST], CheckStatus::Skipped(_)), "it is not asked the self test");
        assert_eq!(launch.post.tab_title(), EDITOR_DEV_TITLE);
        assert_eq!(launch.post.project.as_deref(), Some(Path::new("/tmp/p")), "the resume record still keys by the open project");

        let restored = plan_with_model(AgentKind::EditorDev, TerminalAgent::OhMyPi, None, Some(&setup), None, Some("0197-abc"), None, 0.0);
        assert!(String::from_utf8_lossy(&restored.line).ends_with("--restore '0197-abc'\r"), "a relaunch continues the turn: {:?}", String::from_utf8_lossy(&restored.line));

        let custom = plan_with_model(AgentKind::EditorDev, TerminalAgent::Custom, Some("echo hi"), Some(&setup), None, None, None, 0.0);
        assert!(matches!(&custom.post.checks[SERVER], CheckStatus::Failed(why) if why.contains("runs in omp")), "{:?}", custom.post.checks[SERVER]);
        assert!(custom.line.is_empty());
    }

    #[test]
    fn a_quoted_word_survives_its_own_apostrophe_and_the_prompt_needs_none() {
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert!(!SELF_TEST_PROMPT.contains('\''), "the prompt is typed in single quotes as written");
    }

    fn started_post(harness: TerminalAgent) -> AgentPost {
        let mut post = AgentPost::new(harness, "t".to_owned(), harness.name().to_owned(), 0.0);
        post.checks[0] = CheckStatus::Passed("server".to_owned());
        post.started();
        post
    }

    #[test]
    fn an_agent_that_never_connects_fails_after_a_minute_and_skips_its_test() {
        let mut post = started_post(TerminalAgent::OhMyPi);
        post.tick(AGENT_HELLO_TIMEOUT_S - 1.0);
        assert_eq!(post.checks[2], CheckStatus::Pending, "inside the minute it is still waited for");
        post.tick(AGENT_HELLO_TIMEOUT_S + 1.0);
        assert!(matches!(post.checks[2], CheckStatus::Failed(_)), "{:?}", post.checks[2]);
        assert!(matches!(post.checks[3], CheckStatus::Skipped(_)), "{:?}", post.checks[3]);
        assert_eq!(post.settled_s, Some(AGENT_HELLO_TIMEOUT_S + 1.0), "nothing pending is settled");
    }

    #[test]
    fn a_connected_agent_that_never_tests_fails_for_omp_and_is_skipped_for_a_custom_command() {
        for (harness, failed) in [(TerminalAgent::OhMyPi, true), (TerminalAgent::Custom, false)] {
            let mut post = started_post(harness);
            post.hello(None, 22, 10.0);
            post.tick(10.0 + SELF_TEST_TIMEOUT_S - 1.0);
            assert_eq!(post.checks[3], CheckStatus::Pending);
            assert_eq!(post.settled_s, None);
            post.tick(10.0 + SELF_TEST_TIMEOUT_S + 1.0);
            assert_eq!(matches!(post.checks[3], CheckStatus::Failed(_)), failed, "{harness:?}: {:?}", post.checks[3]);
            assert_eq!(matches!(post.checks[3], CheckStatus::Skipped(_)), !failed, "{harness:?}: {:?}", post.checks[3]);
            assert!(post.settled_s.is_some());
        }
    }

    #[test]
    fn the_card_lingers_longer_after_a_failure_and_a_click_reruns_a_failed_omp_test() {
        let mut post = started_post(TerminalAgent::OhMyPi);
        post.hello(Some(("omp".to_owned(), "18".to_owned())), 22, 1.0);
        post.self_test(&[("state".to_owned(), true, "a".to_owned()), ("picture".to_owned(), false, "none".to_owned())]);
        assert_eq!(post.checks[3], CheckStatus::Failed("picture: none".to_owned()));
        post.tick(2.0);
        assert!(post.card_shown(2.0 + CARD_LINGER_S + 1.0), "a failure stays past the passing linger");
        assert!(!post.card_shown(2.0 + FAILED_LINGER_S + 1.0));
        assert!(post.rerun(100.0), "a failed omp test after a connection is asked again");
        assert_eq!(post.checks[3], CheckStatus::Pending);
        post.self_test(&[("state".to_owned(), true, "a".to_owned()), ("picture".to_owned(), true, "b".to_owned())]);
        assert_eq!(post.checks[3], CheckStatus::Passed("a · b".to_owned()));
        assert!(!post.rerun(102.0), "a passing test is not asked again");
    }

    /// **A resumed omp session is picked back up and not asked its self test again** (`feedback-1794148425925`, oracle
    /// `spec`): the line is `omp --resume <session>` with the extension, with no prompt typed.
    #[test]
    fn a_resumed_omp_plan_types_resume_with_the_session_and_no_self_test_prompt() {
        let setup = setup("resume");
        let session = "01a1bb82-fdc4-7343-83c6-b6dce13deffa";
        let launch = plan_resuming(TerminalAgent::OhMyPi, None, Some(&setup), Some(Path::new("/tmp/p")), Some(session), 0.0);
        let omp = setup.files.join("omp");
        assert_eq!(String::from_utf8_lossy(&launch.line), format!("omp -e '{}' --resume '{session}'\r", omp.display()));
        assert!(!String::from_utf8_lossy(&launch.line).contains("self test"), "no prompt is typed into a resumed session");
        assert!(matches!(launch.post.checks[3], CheckStatus::Skipped(_)), "{:?}", launch.post.checks[3]);
        assert_eq!(launch.post.project.as_deref(), Some(Path::new("/tmp/p")));
        assert_eq!(launch.post.resuming.as_deref(), Some(session));
        let mut post = launch.post;
        post.started();
        post.hello(None, 22, 5.0);
        assert!(matches!(post.checks[3], CheckStatus::Skipped(_)), "a connection does not ask a resumed session for its self test");
    }

    /// **An id that is typed into a shell is checked, and only omp resumes.**
    #[test]
    fn a_resume_of_a_string_that_is_not_a_session_or_of_a_harness_that_is_not_omp_starts_nothing() {
        let setup = setup("resume_refused");
        let bad = plan_resuming(TerminalAgent::OhMyPi, None, Some(&setup), None, Some("x; rm -rf ~"), 0.0);
        assert!(bad.line.is_empty(), "a session id with a shell in it is never typed");
        assert!(matches!(&bad.post.checks[0], CheckStatus::Failed(why) if why.contains("not a session id")), "{:?}", bad.post.checks[0]);
        let other = plan_resuming(TerminalAgent::Custom, Some("echo hi"), Some(&setup), None, Some("0197-abc"), 0.0);
        assert!(other.line.is_empty());
        assert!(matches!(&other.post.checks[0], CheckStatus::Failed(why) if why.contains("only an omp session")), "{:?}", other.post.checks[0]);
    }

    /// **A resumed agent that never connects strikes its own record**: the session cannot be resumed, so the next launch does
    /// not try it again.
    #[test]
    fn a_resumed_agent_that_never_connects_asks_for_its_record_to_go_and_a_fresh_one_does_not() {
        let setup = setup("resume_fails");
        for (resume, struck) in [(Some("0197-abc"), true), (None, false)] {
            let launch = plan_resuming(TerminalAgent::OhMyPi, None, Some(&setup), Some(Path::new("/tmp/p")), resume, 0.0);
            let mut post = launch.post;
            post.started();
            post.tick(AGENT_HELLO_TIMEOUT_S + 1.0);
            assert_eq!(post.resume_failed, struck, "resume {resume:?}");
        }
    }

    /// **The agent's session report names a tab by its token, and only a session id is taken** (it is typed into a shell next
    /// launch).
    #[test]
    fn a_session_report_for_no_tab_is_unknown_and_one_that_is_not_an_id_is_refused() {
        let mut terminal = Terminal::default();
        let stranger = agent_session(&mut terminal, &json!({"token": "nobody", "session": "0197-abc"}));
        assert_eq!(stranger, Ok(json!({"known": false})));
        let no_token = agent_session(&mut terminal, &json!({"token": null, "session": null}));
        assert_eq!(no_token, Ok(json!({"known": false})));
        assert!(agent_session(&mut terminal, &json!({"token": "t", "session": "a b; c"})).is_err(), "a string with a shell in it is refused");
        assert!(agent_session(&mut terminal, &json!({"token": "t", "session": "0197-abc", "extra": 1})).is_err(), "an unknown field is refused");
    }

    /// **The LED answers as the status chip does** (`feedback-1794230412409`, oracle `spec`): busy while a check waits,
    /// failed once one failed, live when nothing waits and nothing failed, and the chip's own words say the same in every state.
    #[test]
    fn the_led_is_busy_while_a_check_waits_failed_on_a_failure_and_live_when_none_waits_and_the_chip_agrees() {
        use bevy_gooey::LedState;
        let mut post = started_post(TerminalAgent::OhMyPi);
        assert_eq!((post.led(), post.chip().0.as_str()), (LedState::Busy, "omp: checking…"), "connected and self test still wait");
        post.hello(None, 22, 1.0);
        assert_eq!(post.led(), LedState::Busy, "connected, and the self test still waits");
        post.self_test(&[("state".to_owned(), true, "a".to_owned()), ("picture".to_owned(), true, "b".to_owned())]);
        assert_eq!((post.led(), post.chip().0.as_str()), (LedState::Live, "omp connected · 22 tools"));
        post.self_test(&[("picture".to_owned(), false, "empty".to_owned())]);
        assert_eq!((post.led(), post.chip().0.as_str()), (LedState::Failed, "omp: self test failed"));
    }

    /// **The decision model has a row of its own** (DM-03, #454): its check passes with the sentence the server sent (model, where it
    /// ran, latency), fails with the reason when the model did not answer, and is skipped when a self test never asked it, so it
    /// never leaves the chip waiting. The agent self test's row does not carry it.
    #[test]
    fn the_decision_model_check_has_its_own_row_passing_failing_or_skipped() {
        let say = |ok: bool, detail: &str| ("decision_model".to_owned(), ok, detail.to_owned());
        let read = |name: &str| (name.to_owned(), true, "a picture".to_owned());
        assert_eq!(CHECK_LABELS[DECISION], "Decision model");

        let mut post = started_post(TerminalAgent::OhMyPi);
        post.hello(None, 22, 1.0);
        post.self_test(&[read("picture"), say(true, "d3-flash · local · 12 ms")]);
        assert_eq!(post.checks[DECISION], CheckStatus::Passed("d3-flash · local · 12 ms".to_owned()));
        assert_eq!(post.checks[SELF_TEST], CheckStatus::Passed("a picture".to_owned()), "the self test's row does not carry the model's sentence");
        assert_eq!(post.led(), bevy_gooey::LedState::Live);

        post.self_test(&[read("picture"), say(false, "decision endpoint http://127.0.0.1:1/v1/systemone did not answer: refused")]);
        assert!(matches!(&post.checks[DECISION], CheckStatus::Failed(why) if why.contains("127.0.0.1:1")), "{:?}", post.checks[DECISION]);
        assert_eq!(post.checks[SELF_TEST], CheckStatus::Passed("a picture".to_owned()));
        assert_eq!(post.led(), bevy_gooey::LedState::Failed, "a model that did not answer fails the card, with its reason on the row");

        post.self_test(&[read("picture")]);
        assert!(matches!(post.checks[DECISION], CheckStatus::Skipped(_)));
        assert_eq!(post.led(), bevy_gooey::LedState::Live);
    }

    /// **A failure outranks a check that still waits**, as the chip's words do: the agent that never connected has failed, not
    /// "busy".
    #[test]
    fn a_failed_check_is_failed_even_while_another_still_waits() {
        let mut post = started_post(TerminalAgent::OhMyPi);
        post.checks[2] = CheckStatus::Failed("never reached the editor".to_owned());
        post.checks[3] = CheckStatus::Pending;
        assert_eq!(post.led(), bevy_gooey::LedState::Failed);
    }

    /// **A skipped self test is not a reason to stay busy**: a custom command that passes no prompt is connected and its test
    /// is skipped, which the chip calls connected.
    #[test]
    fn a_skipped_self_test_leaves_the_led_live() {
        let mut post = started_post(TerminalAgent::Custom);
        post.hello(None, 3, 10.0);
        post.tick(10.0 + SELF_TEST_TIMEOUT_S + 1.0);
        assert!(matches!(post.checks[3], CheckStatus::Skipped(_)), "{:?}", post.checks[3]);
        assert_eq!(post.led(), bevy_gooey::LedState::Live);
    }
}
