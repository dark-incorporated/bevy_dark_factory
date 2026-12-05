//! **The BRP commands that exist only in development mode** (`docs/design/hot-chrome.md` C7; HC-06, #773).
//!
//! | command | what it is | tool |
//! |---|---|---|
//! | [`INSPECT`] | why the editor's chrome looks the way it does at a point or a ref, and every source of what is drawn there ([`crate::style_inspect::editor_inspect`]) | `editor_inspect` |
//! | [`TREE`] | the interface as a bounded tree of named nodes, or what `find` matches in it ([`crate::editor_tree::tree`]; HC-10, #777) | `editor_tree` |
//! | [`PATCH`], [`UNDO`], [`STATE`] | a checked patch of the chrome files, its undo, and the verdict each file got ([`crate::chrome_patch`]; HC-11, #778) | `editor_patch`, `editor_undo`, `editor_state` |
//! | [`RELAUNCH`] | start the build the editor development agent just made ([`crate::relaunch::request`]) | `editor_relaunch` |
//! | [`REPORT_INBOX`], [`REPORT_ACK`] | a Cmd+D report reaches the open editor development agent ([`crate::report_inbox`]) | the extension, not a tool |
//! | [`CLOCK_MARK`], [`REPORT_CLOSE`] | the report loop is timed from the report to the person's verdict ([`crate::loop_clock`]) | `editor_report_close`, and every still or snip on the editor development surface |
//!
//! [`DevBrpPlugin`] is added by [`crate::dev_mode::DevModePlugin`], so a release has **no `editor/*` command**: asked for one, the
//! editor answers BRP "method not found", and the MCP server turns that into the sentence that names the build
//! (`dark_factory_mcp`'s `NO_DEV_MODE`). Later rows of the series register their `editor/*` commands here.
//!
//! **The commands ride the editor's own BRP transport.** A headless editor that has none (no `bevy_debugger_bevy::DebuggerPlugin`
//! added before this plugin) has no method table to register on, so the plugin adds nothing there; the editor binary adds the
//! transport first (`harness::add_debugger_plugins`), and `main` adds development mode after it.

use bevy::prelude::*;
use bevy::remote::RemoteMethods;
use bevy_debugger_bevy::{DebugCommandInfo, DebugCommandsAppExt};
use serde::Deserialize;
use serde_json::{Value, json};

/// **The inspector's command**: every source of what is drawn at a point or a ref: the topmost classed node, the rules that style it,
/// the art under its words, and the view, line, word and route of the node that drew it.
pub const INSPECT: &str = "editor/inspect";
/// **The tree command**: the interface as a bounded tree of named nodes (HC-10, #777).
pub const TREE: &str = "editor/tree";
/// **The relaunch command**: save, start the new build with the agent's session, quit.
pub const RELAUNCH: &str = "editor/relaunch";
/// **The inbox command** (HC-13, #780): the report waiting for the asking editor development agent.
pub const REPORT_INBOX: &str = "editor/report_inbox";
/// **The acknowledgement command** (HC-13, #780): the agent was handed the report.
pub const REPORT_ACK: &str = "editor/report_ack";
/// **The clock-mark command** (HC-14, #781): the tools server says a still or a snip was taken for the open report.
pub const CLOCK_MARK: &str = "editor/clock_mark";
/// **The close command** (HC-14, #781): the person answered, `fixed` or `not_fixed`; answers the report's clock.
pub const REPORT_CLOSE: &str = "editor/report_close";

/// **The patch command** (HC-11, #778): edits to chrome files, checked by each file kind's own reader before a byte is written.
pub const PATCH: &str = "editor/patch";
/// **The undo command** (HC-11, #778): put a patch's files back unless what the patch wrote has moved.
pub const UNDO: &str = "editor/undo";
/// **The state command** (HC-11, #778): each chrome file's verdict, and the registry's names.
pub const STATE: &str = "editor/state";

/// **The parameters of `editor/relaunch`**: the asking agent's tab token (`DARK_FACTORY_AGENT_TOKEN`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelaunchParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
}

/// **`editor/relaunch` — start the build the editor development agent just made, and restore the agent in it**
/// (`crate::relaunch`). Refused, saying why, for any other tab, an agent with no session yet, or no new build.
fn relaunch_editor(In(p): In<RelaunchParams>, world: &mut World) -> Result<Value, String> {
    crate::relaunch::request(world, &p.token)
}

/// **The parameters of `editor/report_inbox`**: the asking agent's tab token.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportInboxParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
}

/// **The parameters of `editor/report_ack`**: the asking agent's tab token and the report it was handed.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportAckParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
    /// The report's id: its stem, as `editor/report_inbox` answered it.
    pub id: String,
}

/// **The parameters of `editor/clock_mark`**: the asking agent's tab token and the mark.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClockMarkParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
    /// The mark: only `proof` is an agent's side to set.
    pub mark: String,
}

/// **The parameters of `editor/report_close`**: the asking agent's tab token, the report and the person's answer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportCloseParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
    /// The report's id: its stem, as `editor/report_inbox` answered it.
    pub id: String,
    /// `fixed` or `not_fixed`.
    pub verdict: String,
}

/// **`editor/clock_mark`** (HC-14, #781): a still or a snip was taken for the open report.
fn clock_mark(In(p): In<ClockMarkParams>, world: &mut World) -> Result<Value, String> {
    crate::loop_clock::mark(world, &p.token, &p.mark)
}

/// **`editor/report_close`** (HC-14, #781): the person's verdict on report `id`.
fn report_close(In(p): In<ReportCloseParams>, world: &mut World) -> Result<Value, String> {
    crate::loop_clock::close(world, &p.token, &p.id, &p.verdict)
}

/// **`editor/report_inbox`** (HC-13, #780): the report waiting for this agent, once (`crate::report_inbox`).
fn report_inbox(In(p): In<ReportInboxParams>, world: &mut World) -> Result<Value, String> {
    crate::report_inbox::inbox(world, &p.token)
}

/// **`editor/report_ack`** (HC-13, #780): the agent was handed report `id`.
fn report_ack(In(p): In<ReportAckParams>, world: &mut World) -> Result<Value, String> {
    crate::report_inbox::ack(world, &p.token, &p.id)
}

/// **`editor/tree` — the interface as a bounded tree** ([`crate::editor_tree::tree`]).
fn tree_of_the_editor(In(p): In<crate::editor_tree::TreeParams>, world: &mut World) -> Result<Value, String> {
    crate::editor_tree::tree(world, &p)
}

/// **`editor/patch` — checked edits of chrome files** ([`crate::chrome_patch::patch`]).
fn patch_the_chrome(In(p): In<crate::chrome_patch::PatchParams>, world: &mut World) -> Result<Value, String> {
    crate::chrome_patch::patch(world, &p)
}

/// **`editor/undo` — put a patch's files back** ([`crate::chrome_patch::undo`]).
fn undo_a_patch(In(p): In<crate::chrome_patch::UndoParams>, world: &mut World) -> Result<Value, String> {
    crate::chrome_patch::undo(world, &p)
}

/// **`editor/state` — each chrome file's verdict** ([`crate::chrome_patch::state`]).
fn state_of_the_chrome(In(p): In<crate::chrome_patch::StateParams>, world: &mut World) -> Result<Value, String> {
    crate::chrome_patch::state(world, &p)
}

/// **The `editor/*` commands.** Added by [`crate::dev_mode::DevModePlugin`].
pub struct DevBrpPlugin;

impl Plugin for DevBrpPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<RemoteMethods>() {
            return;
        }
        app.add_debug_command(
            DebugCommandInfo::new(
                INSPECT,
                "Why the editor's own chrome looks the way it does at a point or at a node, and every source of what is \
                 drawn there. The topmost node with a style class (`entity`, `classes`, `size_px`), each style sheet rule \
                 that matches it in cascade order (selector, layer, file, line, specificity, what it sets) and what they \
                 add up to, as the style inspector (Cmd+Alt+I) answers. And what drew it: `ref`, `rect`, `hand_built`, and \
                 for a node a view spawned (or lies in) `view`, `path`, `id`, `widget`, `file`, `line`, the `word` it draws \
                 with the words file's line, the `route` an edit takes (`file:line, about 1 s in development mode`, or \
                 `Rust: build and relaunch`), and `candidates`: each place an edit could change it (kind view_node, rule, \
                 word, host_widget or hand_built, file, line, the edit's path and the value there now, and how many other \
                 nodes it also changes). A node with no class answers with `nearest_classed_ancestor`. Refused, saying why, \
                 where no node is. And the art under the node's words (`art`): the picture behind the text block, read with \
                 the node hidden for a few frames, as luminance at the 1st and 99th percentile, the mean, a texture figure \
                 and a verdict (legible, strained or lost) for the chip's plate and ink over the worse of the two. The \
                 picture is late: the first call answers `art.state: reading` with a `job`, and the same call with that \
                 `job` answers it once `art.state` is `done`. A read, apart from the node's few hidden frames.",
            )
            .params("x, y: surface pixels; omit both for the pointer's own point. ref: a node's ref from editor/tree, in place of a point. art: false for the style alone. job: the art.job of an earlier call, alone.")
            .example(json!({"x": 40.0, "y": 120.0})),
            crate::style_inspect::editor_inspect,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                TREE,
                "The editor's interface as a bounded tree of named nodes. Each line: ref, widget, classes, text, rect \
                 [x, y, width, height] in surface pixels, and file:line of the view node that spawned it; a node no view \
                 spawned is hand-built. Refs are names: `<view>/<id>`, `<view>/<id>[<key>]`, `<view>@<path>`, \
                 `hand:<index>v<generation>`; a stale ref is refused with the instruction to read again. Cut by depth first \
                 (a cut node leaves one line with its parent ref, the count and its first three children), then by max_nodes \
                 and max_chars; hand-built subtrees with no view in them collapse to one line; the last line says `shown N \
                 of M`, and a truncated answer's `next` continues it as `after`. A read.",
            )
            .params(
                "view: a view's id; ref: a node's ref; at: [x, y] surface pixels (at most one of the three; none is the whole interface). depth = 3 (levels below the scope root). max_chars = 20000 (cap 45000, a client saves a result over 50,000 characters to a file). max_nodes = 200 (cap 1000). include = visible|all. format = concise|detailed. find: {text?, word?, class?, widget?, file?}, at most 20 matches with their path from the root. after: the next of a truncated answer.",
            )
            .example(json!({"view": "reload"})),
            tree_of_the_editor,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                PATCH,
                "Edit chrome files (style sheets, views, words, defaults) and see the editor change. Each edit is one \
                 yaml_surgery call at a path the walk spells (`root.children[2].class`, `words.title`, `rules['.chrome-chip'].fill`, or \
                 `#<id>.<field>` for the view node with that id): set, replace, add_item, remove_item, add_entry, set_entry, \
                 remove_entry, or create (a new file under src/views/ or src/words/ only). Before a byte is written the whole new \
                 text is read by its file kind's own reader and checks; a refusal writes nothing and answers {verdict: refused, \
                 written: false, kind, file, path, line, reason, candidates, file_sha256, next}. `changes` writes several files \
                 all or none with one patch_id. A byte-equal edit answers unchanged; dry_run answers the verdict without writing. \
                 A written patch answers `pending` with each file's revision: read editor/state for the verdict of that revision.",
            )
            .params(
                "file + edits: [{op, at, value?, index?, key?, text?, expect?: {id?, widget?}}], or changes: [{file, edits, if_revision?}]. \
                 dry_run: true to check only. if_revision: the file's revision from editor/state, with `file`.",
            )
            .example(json!({"file": "src/words/reload.yaml", "edits": [{"op": "set", "at": "words.title", "value": "RELOADED"}]})),
            patch_the_chrome,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                UNDO,
                "Put a patch's files back as they were before it. Refused, saying why, when the value the patch wrote is not the value \
                 now at that path (someone edited it since), or when if_revision is stale. The newest patch when patch_id is absent; \
                 the journal survives a relaunch.",
            )
            .params("patch_id: the patch to undo (default the newest). if_revision: the file's revision from editor/state.")
            .example(json!({"patch_id": 3})),
            undo_a_patch,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                STATE,
                "What the editor made of each chrome file: {source, digest, files: [{path, revision, current_revision, outcome, reason?, \
                 line?, at_ms}], relaunch: {binary_newer, binary_age_s}, open_report?}. A patched file's verdict has arrived when \
                 its revision is the patch's. With `list` (widgets, verbs, sources, marks or words): the registry's names with the \
                 argument names of a widget and the placeholders of a word, for `area` when given.",
            )
            .params("list: widgets|verbs|sources|marks|words. area: only the names of one area.")
            .example(json!({"list": "widgets"})),
            state_of_the_chrome,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                RELAUNCH,
                "The editor development agent's relaunch: save as Cmd+S does, start the binary just built on the same \
                 arguments with --restore-dev-agent <its omp session>, and quit; the new editor restores that session \
                 in its terminal. Only from an editor development tab's token, once it has said its session, and only \
                 when the binary on disk is newer than this editor ('no new build: ...' otherwise).",
            )
            .params("token: the asking agent's tab token, DARK_FACTORY_AGENT_TOKEN.")
            .example(json!({"token": "1a2b"})),
            relaunch_editor,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                REPORT_INBOX,
                "The newest report the person filed about the editor (Cmd+D) that this editor development agent has not \
                 been handed: {report: {id, note}}, once; {report: null} when there is none, while an earlier one is \
                 handed and not acknowledged, or for a project agent's token. The agent's extension asks every second \
                 (`crate::report_inbox`).",
            )
            .params("token: the asking agent's tab token, DARK_FACTORY_AGENT_TOKEN.")
            .example(json!({"token": "1a2b"})),
            report_inbox,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                REPORT_ACK,
                "The editor development agent says it has been handed report `id`: stamps `delivered` in the report's clock, \
                 so the report is not handed out again. Refused, saying why, for a report this token was not handed.",
            )
            .params("token: the asking agent's tab token. id: the report's id, as editor/report_inbox answered it.")
            .example(json!({"token": "1a2b", "id": "feedback-1794921159460"})),
            report_ack,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                CLOCK_MARK,
                "The tools server says a still or a snip was taken on the editor development surface: adds a `proof` line to \
                 the clock of the newest open report (delivered, no verdict). {marked: false} when no report is open. \
                 Refused for any other mark, and for a project agent's token (`crate::loop_clock`).",
            )
            .params("token: the asking agent's tab token. mark: proof.")
            .example(json!({"token": "1a2b", "mark": "proof"})),
            clock_mark,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                REPORT_CLOSE,
                "The person answered report `id`: adds the `verdict` line (fixed or not_fixed) to its clock and answers the \
                 clock: {marks, wait_s, work_s, look_s, apply_ms}. Refused for a report that was not delivered or already \
                 has its verdict (`crate::loop_clock`).",
            )
            .params("token: the asking agent's tab token. id: the report's id. verdict: fixed or not_fixed.")
            .example(json!({"token": "1a2b", "id": "feedback-1794921159460", "verdict": "fixed"})),
            report_close,
        );
    }
}
