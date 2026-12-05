//! **The Agent workspace: everything about the Night Shift in one place** (NV-10, #387; series getting around, #377).
//!
//! It holds
//!
//! - **the AGENT block at full size** ([`crate::night_shift::spawn_the_block`], the one builder the Map's compact block also uses): when the
//!   agent was last heard, the newest change, the plan, Pause, Undo and Look, and **the waiting wishes and lessons** as its rows (AW-02, AG-06);
//! - **the agent's history**: the operation log filtered to the changes the Night Shift made, newest first, each with **Look**, which shows
//!   *that change's own page* — its pieces framed on the Map — through the reveal ([`crate::reveal::Revealing::request_by_person`]), the
//!   same answer to "where is this seen" a finder row and an agent's own change use.
//!
//! **One list of waiting things.** The rows are `wish_view`'s, shown here and counted on the Agent icon of the activity bar
//! ([`crate::activity_bar::badge`]); there is no second list.
//!
//! # The history reads the log, not the undo stack — and only when the log changed
//!
//! The undo stack belongs to a workspace and is reset by a switch, so a person who walks from the Map to here would find it empty. The
//! operation log (`oplog.jsonl`) is the project's, so what is listed is every applied change whose source is the agent, that is not
//! itself an undo and has not been undone. The file is looked at every frame by its length and modification time and **read only when
//! either moved**, and then only its last [`TAIL_BYTES`] (the whole file only when that tail holds fewer than [`HISTORY_ROWS`] of them).
//! [`oplog_reads`] counts the reads, which is what the test holds still.
//!
//! The compact block stays a toggle of the Map's inspector (View ▸ Show agent) so a person can watch the agent from Map; the same block is
//! never spawned in two places at once, because each is spawned by its own workspace.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use bevy::prelude::*;
use bevy_gooey::{Activate, ViewApp as _, ViewRoot, ViewSet};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chrome::{Frame, FrameSystems};
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::workspace::Workspace;

/// How many of the agent's last changes the history lists.
pub const HISTORY_ROWS: usize = 3;

/// **How many answered hand-backs the Agent workspace lists**, newest first (#759). More than the three changes above it: a person back from
/// a night's work reads the five turns before the last, and a row is one line.
///
/// A person returning to an agent's work reads its past turns as a trail, newest first, and goes back to any one: walking an agent's changes to review them is
/// the pattern of <https://doi.org/10.1145/3772318.3790648>, and keeping the trail after the answer that of <https://doi.org/10.1145/3630106.3658948>.
pub const WALKED_ROWS: usize = 8;

/// **How much of the end of the operation log is read** when it changes, in bytes. A log is one line per operation, so this holds
/// hundreds of them; the whole file is read only when it does not hold [`HISTORY_ROWS`] of the agent's.
pub const TAIL_BYTES: u64 = 64 * 1024;

/// How many times the operation log has been read for the history, whole or tail.
static OPLOG_READS: AtomicUsize = AtomicUsize::new(0);

/// **How many times the history has read the operation log**, for the test that holds it still while the file does not change.
pub fn oplog_reads() -> usize {
    OPLOG_READS.load(Ordering::Relaxed)
}

/// The Agent panel's root.
#[derive(Component, Default)]
pub struct AgentRoot;
/// The Agent panel's scrolling body.
#[derive(Component, Default)]
pub struct AgentPane;
/// The column of the agent's last changes.
#[derive(Component, Default)]
pub struct AgentHistory;
/// One row of the history: the change, in words.
#[derive(Component, Default)]
pub struct AgentChangeRow;
/// **The Look button of a history row**, carrying the change it looks at: the operation and its parameters, from which the page it is
/// seen on is asked of the operation itself.
#[derive(Component, Clone, Debug, PartialEq, Deserialize)]
pub struct AgentChangeLook {
    pub operation: String,
    pub params: Value,
    /// The change in words, which the follow's chip says when it goes there.
    pub text: String,
    /// **The line's own `seq`** (NS-16, #724), so a Look that lands moves the watermark to this change
    /// and the cue stops counting it. `None` for a row that is not one logged change (a person's own
    /// history row still names its line, so this is the change's; it stays `Option` because a Look is
    /// also asked for by surfaces that hold no log line at all).
    pub seq: Option<u64>,
}

/// **The Undo button of a history row**, carrying the id of the change it takes back (NV-10, #387). The inverse is the one the log recorded, run
/// through the operation layer as the person's own undo, so it lands in the log and on the editor's history like any undo.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AgentChangeUndo(pub String);

/// **The text of a kept hand-back's row** (BM-07, #417).
#[derive(Component, Default)]
pub struct AgentHandBackRow;

/// **The Make a benchmark task button of a kept hand-back**, carrying the hand-back's id (`present-1`). Pressing it writes the draft under
/// `.dark_factory/bench/drafts/` and opens it in the Files workspace; a hand-back whose setup cannot be rebuilt has it disabled, with the
/// operation named in its tooltip.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AgentMakeTask(pub String);

/// **The Look button of an answered hand-back's row** (#759): the placements the turn's Look frames, from the turn ledger ([`crate::turn_ledger::Walked::frame`]),
/// and the row's words, which the follow's chip says when it goes there.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AgentTurnLook {
    pub placements: Vec<String>,
    pub text: String,
}

/// **One of the agent's changes**, as the history lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub operation: String,
    pub params: Value,
    /// `op: what it did`.
    pub text: String,
    /// **The operation's id in the log**, which is what an undo names (`operation_undo`'s own key).
    pub operation_id: String,
    /// **The line's own `seq`** (NS-16, #724): what a Look that lands on this change moves the
    /// watermark to.
    pub seq: u64,
}

/// What the history last looked at, so the log is read when it moved and the column is rebuilt when its rows did.
#[derive(Default)]
struct Watch {
    root: Option<PathBuf>,
    length: Option<u64>,
    modified: Option<SystemTime>,
    /// What the panel reads, kept while neither the log nor the hand-backs moved.
    value: Option<Value>,
    rows: Vec<Change>,
    /// Whether a map was open when the hand-backs were drawn: a Make a benchmark task is disabled without one.
    had_map: bool,
}

/// The view the panel is drawn from (`src/views/agent_view.yaml`).
const PANEL_VIEW: &str = "agent_view";

/// **What the module says in Rust**: a hand-back's line and the two reasons a button is greyed.
const HAND_WORD: Word = Word("agent_view.hand(answer, words)");
const NO_PLACE_WORD: Word = Word("agent_view.no_place");
const NO_MAP_WORD: Word = Word("agent_view.no_map");
const TOOK_BACK_WORD: Word = Word("agent_view.took_back(id)");
const MADE_TASK_WORD: Word = Word("agent_view.made_task(id, rel)");
const DRAFTED_TASK_WORD: Word = Word("agent_view.drafted_task(id, rel)");
const REQUIRED_WORDS: &[Word] = &[HAND_WORD, NO_PLACE_WORD, NO_MAP_WORD, TOOK_BACK_WORD, MADE_TASK_WORD, DRAFTED_TASK_WORD];

pub struct AgentViewPlugin;

impl Plugin for AgentViewPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::agent_marks::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<AgentRoot>("agent_view_panel")
            .view_mark::<AgentPane>("agent_view_pane")
            // **The title's class margin needs the layout role**: `Spacing` is written on a node with a `Role`, and a bare text has none (#792).
            .view_mark::<crate::view_widgets::project_page::SizedLine>("agent_view_sized")
            .view_mark::<AgentHistory>("agent_view_history")
            .view_mark::<AgentChangeRow>("agent_view_change_row")
            .view_mark::<AgentHandBackRow>("agent_view_hand_row")
            .view_mark::<BlockSlot>("agent_view_block_slot")
            .view_data_mark::<AgentChangeLook>("agent_view_look")
            .view_data_mark::<AgentChangeUndo>("agent_view_undo")
            .view_data_mark::<AgentTurnLook>("agent_view_turn_look")
            .view_data_mark::<AgentMakeTask>("agent_view_make_task");
        app.add_view_source("agent_view_state", panel_state);
        app.init_resource::<PendingLook>()
            .init_resource::<UnseenCache>()
            .init_resource::<crate::follow::ShownChange>()
            .add_systems(OnEnter(Screen::Editor), ask_for_the_panel.run_if(Workspace::agent_is_open).after(FrameSystems))
            .add_systems(
                Update,
                (mount_the_panel, mount_the_block).chain().after(crate::view_host::sync_views).before(ViewSet::Bind).run_if(in_state(Screen::Editor)),
            )
            // Runs in every workspace: the Look is carried out on the Map, after it has been left for.
            .add_systems(Update, finish_the_look.run_if(in_state(Screen::Editor)))
            .add_observer(on_look)
            .add_observer(on_turn_look)
            .add_observer(on_undo)
            .add_observer(on_make_task);
    }
}

/// **The agent's changes among `entries`, newest first**: applied, not an undo, and not undone by a later entry.
fn agent_changes_of(entries: &[crate::ops::Entry], count: usize) -> Vec<Change> {
    let undone: HashSet<&str> = entries.iter().filter_map(|e| e.undoes.as_deref()).collect();
    entries
        .iter()
        .rev()
        .filter(|e| {
            e.source == crate::ops::Source::Agent && e.outcome == "applied" && e.undoes.is_none() && !undone.contains(e.operation_id.as_str())
        })
        .take(count)
        .map(|e| Change {
            operation: e.op.clone(),
            operation_id: e.operation_id.clone(),
            seq: e.seq,
            params: e.params.clone(),
            text: match e.result.as_deref().filter(|r| !r.is_empty()) {
                Some(result) => format!("{}: {result}", e.op),
                None => e.op.clone(),
            },
        })
        .collect()
}

/// **The last [`TAIL_BYTES`] of the log, as entries.** A line cut by the window is dropped; one that does not read is skipped, as every
/// reader of the log skips it.
fn tail_entries(path: &std::path::Path) -> Option<(Vec<crate::ops::Entry>, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    if start > 0 {
        lines.next();
    }
    let entries = lines.filter_map(|line| serde_json::from_str::<crate::ops::Entry>(line).ok()).collect();
    Some((entries, start > 0))
}

/// **Every agent change from the cursor `seen` on, oldest first, from the log's last [`TAIL_BYTES`]**
/// (NS-16, #724).
///
/// `None` means the tail does not reach back to `seen`, so the count it answers is a floor rather than
/// the whole of it: the caller says `at least N` rather than a number it does not have.
///
/// **Oldest first**, because these are the changes a Look walks: the person missed them in the order the
/// Night Shift made them.
pub fn unseen_agent_changes(root: &std::path::Path, seen: u64) -> Unseen {
    OPLOG_READS.fetch_add(1, Ordering::Relaxed);
    let path = crate::ops::oplog_path_at(root);
    let (entries, cut) = match tail_entries(&path) {
        Some(read) => read,
        // **No window at all**: the whole log, which is every change there is.
        None => (crate::ops::read_entries(&path), false),
    };
    // **The oldest line the window holds**, which is what says whether the cursor is inside it: a window
    // that begins after `seen` is missing lines the person has not been shown, so its count is a floor.
    // An empty window that was cut is unknown for the same reason.
    let oldest = entries.first().map(|e| e.seq);
    let complete = !cut || oldest.is_some_and(|oldest| oldest <= seen);
    let undone: HashSet<&str> = entries.iter().filter_map(|e| e.undoes.as_deref()).collect();
    let unseen: Vec<Change> = entries
        .iter()
        .filter(|e| {
            e.source == crate::ops::Source::Agent
                && e.outcome == "applied"
                && e.undoes.is_none()
                && !undone.contains(e.operation_id.as_str())
        })
        // **`>= seen`**: `seen` is the cursor [`crate::looked::Looked`] keeps — the first line the
        // person has not been shown — not the last one they were.
        .filter(|e| e.seq >= seen)
        .map(|e| Change {
            operation: e.op.clone(),
            operation_id: e.operation_id.clone(),
            seq: e.seq,
            params: e.params.clone(),
            text: match e.result.as_deref().filter(|r| !r.is_empty()) {
                Some(result) => format!("{}: {result}", e.op),
                None => e.op.clone(),
            },
        })
        .collect();
    Unseen { changes: unseen, complete }
}

/// **The cue's last read of the operation log**, and the file it answered for (NS-16, #724).
///
/// **A change past the cursor is counted unless its own surface already shows it** (NS-16, #724):
/// `follow::counted_by_the_cue` drops a note's claim, ask or release, whose Asks state and card are the
/// person's report. Everything else is counted whether or not a camera can frame it — a terrain stroke
/// and a carve are framed, a style page or a kit binding is named for the step a Look takes — because
/// that is the Proposal's rule: "a change with nothing to frame (terrain, carve, style) is named in the
/// cue for one step, and the watermark passes it".
///
/// **The count is drawn every frame and the log changes rarely**, so the read is kept: keyed by the log's
/// own length and mtime, exactly as the history's own `Watch` is, plus the cursor asked with. Without it
/// the cue re-read the tail on every frame — measured, 60 reads in 60 frames of a log that did not change,
/// which is the ratchet `the_agent_workspace_holds_the_night_shift` holds.
#[derive(Resource, Default, Debug)]
pub struct UnseenCache {
    seen: Option<Seen>,
    unseen: Unseen,
}

/// **What an answer was for**: the project, the file's shape, and the cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    root: PathBuf,
    length: Option<u64>,
    modified: Option<std::time::SystemTime>,
    seq: u64,
    /// **The open map's name**, because the filter asks the operation, and a `shows` may read the map
    /// (a board's level is one). A cache keyed without it would answer the old map's question.
    name: Option<String>,
}

impl UnseenCache {
    /// **The changes the cue counts from the cursor on**, oldest first, read only when the file, the
    /// cursor or the open map the filter reads moved.
    pub fn current(&mut self, root: &std::path::Path, seq: u64, open: Option<&crate::project::OpenMap>) -> &Unseen {
        let path = crate::ops::oplog_path_at(root);
        let meta = std::fs::metadata(&path).ok();
        let key = Seen {
            root: root.to_owned(),
            length: meta.as_ref().map(std::fs::Metadata::len),
            modified: meta.and_then(|m| m.modified().ok()),
            seq,
            name: open.map(|o| o.map.name.clone()),
        };
        if self.seen.as_ref() != Some(&key) {
            let unseen = unseen_agent_changes(root, seq);
            // **Asked of the operation itself**, through the one function the preview and the reveal
            // already use, so the cue's count and the walk cannot disagree about what there is to see.
            let ctx = crate::ops::Ctx {
                project: None,
                open: open.cloned(),
                source: crate::ops::Source::Human,
                ..crate::ops::Ctx::default()
            };
            let registry = crate::ops::registry();
            let changes = unseen
                .changes
                .into_iter()
                .filter(|change| match registry.iter().find(|op| op.name() == change.operation) {
                    Some(op) => crate::follow::counted_by_the_cue(&ctx, op.as_ref(), change),
                    // **An operation this build does not know**: there is nothing else to show it, so the
                    // cue is its reporter and it is counted (the walk names it for its own step).
                    None => true,
                })
                .collect();
            self.unseen = Unseen { changes, complete: unseen.complete };
            self.seen = Some(key);
        }
        &self.unseen
    }
}

/// **What the log holds after a watermark**, and whether that is all of it (NS-16, #724).
///
/// `complete` is false when the window read stops after the watermark, so `changes.len()` is a floor:
/// the cue says `at least N` rather than a number the read does not have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unseen {
    /// The agent's applied, not-undone changes after the watermark, oldest first.
    pub changes: Vec<Change>,
    /// Whether the read reached back to the watermark, so `changes` is every one of them.
    pub complete: bool,
}

/// **The agent's last `count` applied changes, newest first**, from the project's operation log. Counts as one read.
pub fn agent_changes(root: &std::path::Path, count: usize) -> Vec<Change> {
    OPLOG_READS.fetch_add(1, Ordering::Relaxed);
    let path = crate::ops::oplog_path_at(root);
    if let Some((entries, cut)) = tail_entries(&path) {
        let found = agent_changes_of(&entries, count);
        if found.len() >= count || !cut {
            return found;
        }
    }
    agent_changes_of(&crate::ops::read_entries(&path), count)
}

/// **The panel is asked for**: the editor was entered with the Agent workspace open. Mounted by [`mount_the_panel`] once the views are read.
#[derive(Resource)]
struct MountPanel;

fn ask_for_the_panel(mut commands: Commands) {
    commands.insert_resource(MountPanel);
}

/// **Where the AGENT block is mounted**, first in the pane.
#[derive(Component, Default)]
struct BlockSlot;

/// **The Agent workspace's panel**, in the left dock: a view of its own, mounted from `Update` after the views are read (a root spawned before any
/// view is read is never built). The mount is the panel's dock entry, a ground of its own kind and transparent, because the panel inside it is drawn.
fn mount_the_panel(mut commands: Commands, pending: Option<Res<MountPanel>>, frame: Option<Res<Frame>>) {
    let (Some(_), Some(frame)) = (pending, frame) else { return };
    commands.spawn((
        ViewRoot { view: PANEL_VIEW.to_owned() },
        crate::view_widgets::project_page::dock_mount(),
        crate::chrome::Ground(Color::NONE),
        ChildOf(frame.left),
    ));
    commands.remove_resource::<MountPanel>();
}

/// **The block, at full size, in the pane's first slot**: the one block the Map's compact toggle also uses.
fn mount_the_block(mut commands: Commands, slots: Query<Entity, Added<BlockSlot>>) {
    for slot in &slots {
        let block = crate::night_shift::spawn_the_block(&mut commands);
        commands.entity(slot).add_child(block);
    }
}

/// **What the panel reads**: its words that are not the view's, and the agent's last changes with the hand-backs the person answered.
///
/// The log is read when it moved and the hand-backs when they did: an unchanged frame answers from what was read.
fn panel_state(
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    handbacks: Option<Res<crate::present::HandBacks>>,
    ledger: Option<Res<crate::turn_ledger::TurnLedger>>,
    words: Res<Words>,
    mut watch: Local<Watch>,
) -> Value {
    let title = crate::follow::AGENT_NAME.to_uppercase();
    let Some(project) = project else {
        *watch = Watch::default();
        return json!({ "title": title, "has_none": false, "has_changes": false, "changes": [], "has_hands": false, "hands": [] });
    };
    let path = crate::ops::oplog_path_at(&project.root);
    let meta = std::fs::metadata(&path).ok();
    let (length, modified) = (meta.as_ref().map(std::fs::Metadata::len), meta.and_then(|m| m.modified().ok()));
    let unchanged = watch.root.as_ref() == Some(&project.root) && watch.length == length && watch.modified == modified;
    let hands_moved = handbacks.as_ref().is_some_and(|h| h.is_changed());
    let has_map = open.is_some();
    if unchanged && !hands_moved && watch.had_map == has_map && let Some(value) = &watch.value {
        return value.clone();
    }
    let rows = if unchanged && !watch.rows.is_empty() { watch.rows.clone() } else { agent_changes(&project.root, HISTORY_ROWS) };
    // **The log is read whole only when there is an answered hand-back to say what became of**, and only here, where it has moved.
    let hands = match handbacks.as_deref() {
        Some(h) if h.answered_in(&project.root).next().is_some() => {
            let log = crate::ops::read_entries(&path);
            answered_handbacks(&words, &project, has_map, h, ledger.as_deref(), &log)
        }
        _ => Vec::new(),
    };
    // **Rows are keyed by their place in the list, newest first**: a new change takes the first place and every other moves down one, so the rows stay in
    // the order they were made in and a person's tools (and a test) that walk the nodes meet them newest first.
    let changes: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, row)| {
            json!({
                "n": n,
                "id": row.operation_id,
                "text": row.text,
                "look": { "operation": row.operation, "params": row.params, "text": row.text, "seq": row.seq },
                "undo": row.operation_id,
            })
        })
        .collect();
    let hand_rows: Vec<Value> = hands
        .iter()
        .enumerate()
        .map(|(n, hand)| {
            let said = words.format(HAND_WORD, &[("answer", hand.answer.as_str()), ("words", hand.words.as_str())]);
            let no_frame = hand.frame.is_empty();
            json!({
                "n": n,
                "id": hand.id,
                "words": said,
                "taken_back": hand.taken_back,
                "standing": !hand.taken_back,
                "look": { "placements": hand.frame, "text": said },
                "no_frame": no_frame,
                "no_place": if no_frame { words.text(NO_PLACE_WORD).to_owned() } else { String::new() },
                "make": hand.kept && hand.draft.is_none(),
                "open": hand.kept && hand.draft.is_some(),
                "cannot": hand.cannot.is_some(),
                "why": hand.cannot.clone().unwrap_or_default(),
            })
        })
        .collect();
    let value = json!({
        "title": title,
        "has_none": rows.is_empty(),
        "has_changes": !changes.is_empty(),
        "changes": changes,
        "has_hands": !hand_rows.is_empty(),
        "hands": hand_rows,
    });
    watch.had_map = has_map;
    watch.root = Some(project.root.clone());
    watch.length = length;
    watch.modified = modified;
    watch.rows = rows;
    watch.value = Some(value.clone());
    value
}

/// **One answered hand-back, as the history lists it** (BM-07, #417; #759): its id, its title, how it was answered, how much of it still stands,
/// the place a Look frames, and — for a kept one — the draft already made from it and why one cannot be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandBackRow {
    pub id: String,
    pub title: String,
    /// How the person answered it: `kept`, `dismissed` or `undone`.
    pub answer: String,
    /// **The turn in words, marked by how much of it a later undo took back** ([`crate::turn_steps::turn_label`]): the phrase the History rows use.
    pub words: String,
    /// **Every change it listed was taken back since** (#759): the row is dimmed.
    pub taken_back: bool,
    /// **What a Look frames**, from the turn ledger: the first check that names a piece, else the pieces the turn touched. Empty: nothing to frame.
    pub frame: Vec<String>,
    /// Whether the person kept it, which is what makes it a task a person can ask for.
    pub kept: bool,
    /// The draft's path under the project, once Make a benchmark task was pressed.
    pub draft: Option<String>,
    /// **Why no task can be made of it**, which is the disabled button's tooltip.
    pub cannot: Option<String>,
}

/// **The answered hand-backs of this project, newest first**, each with the reason it cannot be made a task, when it cannot (a kept one only).
///
/// **No open map is a reason**: the draft is named for the map the hand-back was made on, so with none open there is nothing to rebuild it from.
fn answered_handbacks(
    words: &Words,
    project: &Project,
    has_map: bool,
    handbacks: &crate::present::HandBacks,
    ledger: Option<&crate::turn_ledger::TurnLedger>,
    log: &[crate::ops::Entry],
) -> Vec<HandBackRow> {
    handbacks
        .answered_in(&project.root)
        .take(WALKED_ROWS)
        .map(|(h, answer)| {
            let ids: Vec<&str> = h.operation_ids.iter().map(String::as_str).collect();
            let standing = crate::ops::standing(log, &ids).iter().filter(|s| s.stands).count();
            HandBackRow {
                id: h.id.clone(),
                title: h.title.clone(),
                answer: answer.to_owned(),
                words: crate::turn_steps::turn_label(&h.title, standing, ids.len()),
                taken_back: !ids.is_empty() && standing == 0,
                frame: ledger.and_then(|l| l.walked(&h.id, &project.root)).map(|w| w.frame().to_vec()).unwrap_or_default(),
                kept: h.accepted,
                draft: h.draft.clone(),
                cannot: if !h.accepted || h.draft.is_some() {
                    None
                } else if !has_map {
                    Some(words.text(NO_MAP_WORD).to_owned())
                } else {
                    crate::bench_draft::cannot(project, h)
                },
            }
        })
        .collect()
}

/// **Make a benchmark task of a kept hand-back** (BM-07, #417): the draft is written, the person's hand-back remembers it, and the file opens in
/// the Files workspace to be read. A refusal is the sentence on the status line, never a silent no-op. The open map is never touched.
#[allow(clippy::too_many_arguments)]
fn on_make_task(
    activate: On<Activate>,
    buttons: Query<&AgentMakeTask>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut handbacks: Option<ResMut<crate::present::HandBacks>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut commands: Commands,
    words: Res<Words>,
) {
    let Ok(AgentMakeTask(id)) = buttons.get(activate.entity) else { return };
    let (Some(project), Some(handbacks), Some(state)) = (project.as_deref(), handbacks.as_mut(), state.as_mut()) else { return };
    let Some(hand) = handbacks.kept_in(&project.root).find(|h| &h.id == id).cloned() else { return };
    let Some(open) = open.as_deref() else {
        state.status.problem("no benchmark task was made: no map is open, so the map before this hand-back cannot be rebuilt".to_owned());
        return;
    };
    match crate::bench_draft::make(project, open, &hand) {
        Ok(made) => {
            handbacks.set_draft(&hand.id, &project.root, made.rel.clone());
            let said = if made.written { MADE_TASK_WORD } else { DRAFTED_TASK_WORD };
            state.status.note(words.format(said, &[("id", made.id.as_str()), ("rel", made.rel.as_str())]));
            let rel = made.rel;
            commands.queue(move |world: &mut World| crate::crosslinks::open_in_files(world, &rel, None));
        }
        Err(why) => state.status.problem(format!("no benchmark task was made: {why}")),
    }
}

/// **What a Look asked for**: one logged change, asked of its operation, or a whole answered turn's pieces (#759).
#[derive(Clone, Debug, PartialEq)]
enum Looking {
    Change(AgentChangeLook),
    Turn { placements: Vec<String>, text: String },
}

/// **A Look asked for and not yet carried out.** A `Session` resource: the switch it asks for resets every workspace's own state, and a
/// request kept there would be erased by the very switch it needs.
#[derive(Resource, Default)]
pub struct PendingLook(Option<Looking>);

impl PendingLook {
    /// **Whether a Look is waiting to be carried out**, for a test that asks the click reached the
    /// same place the Agent workspace's Look does.
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }

    /// **Ask for a Look from another surface** (#716): the Inspector's history strip's row does the same
    /// thing as this workspace's, so it hands its row here rather than carrying a second path to the
    /// follow and the reveal.
    pub fn ask(&mut self, look: AgentChangeLook) {
        self.0 = Some(Looking::Change(look));
    }
}

/// **Look on a change goes to the Map first** — the workspace asks "Leave this map?" when the map has unsaved edits, **before anything moves**
/// — and the camera is asked for once the Map is up ([`finish_the_look`]).
fn on_look(activate: On<Activate>, looks: Query<&AgentChangeLook>, mut pending: ResMut<PendingLook>, mut commands: Commands) {
    let Ok(look) = looks.get(activate.entity) else { return };
    pending.0 = Some(Looking::Change(look.clone()));
    commands.queue(|world: &mut World| {
        if world.contains_resource::<crate::editor::EditorState>() {
            crate::editor::open_door(world, Workspace::Map, None);
        }
    });
}

/// **Look on an answered turn goes to the Map first, as a change's does**, and frames the turn's pieces once it is up (#759).
fn on_turn_look(activate: On<Activate>, looks: Query<&AgentTurnLook>, mut pending: ResMut<PendingLook>, mut commands: Commands) {
    let Ok(look) = looks.get(activate.entity) else { return };
    pending.0 = Some(Looking::Turn { placements: look.placements.clone(), text: look.text.clone() });
    commands.queue(|world: &mut World| {
        if world.contains_resource::<crate::editor::EditorState>() {
            crate::editor::open_door(world, Workspace::Map, None);
        }
    });
}

/// **Undo on a history row takes that change back**, or says on the status line why the log refuses (a newer change in the same scope still
/// stands, the map changed by hand since): the refusal is the operation layer's own sentence, never a silent no-op.
fn on_undo(
    activate: On<Activate>,
    undos: Query<&AgentChangeUndo>,
    mut project: Option<ResMut<Project>>,
    mut open: Option<ResMut<OpenMap>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut due: Option<ResMut<crate::watch::Due>>,
    words: Res<Words>,
) {
    let Ok(AgentChangeUndo(id)) = undos.get(activate.entity) else { return };
    let (Some(project), Some(open), Some(state)) = (project.as_mut(), open.as_mut(), state.as_mut()) else { return };
    match crate::present::undo_logged(project, open, state, id, crate::ops::route::AGENT_ROW) {
        Ok(()) => state.status.note(words.format(TOOK_BACK_WORD, &[("id", id.as_str())])),
        Err(why) => state.status.problem(why),
    }
    // The screen is drawn again through the one flag that means "the map was replaced", as every other undo does.
    if let Some(due) = due.as_mut() {
        due.map_replaced = true;
    }
}

/// **Carry out a Look**: asked of the operation itself for its parameters — a place on the map (its pieces, framed) goes to the follow, once the
/// Map is the workspace and its camera has a viewport to frame in; anything else goes to the reveal, which opens its own page. A "Stay" to the
/// leaving question drops the Look: nothing moved, and the camera is where it was. The same two mechanisms and one decision as the finder's row.
///
/// **An answered turn's Look is a place on the map from the start** (#759): its pieces, framed through the same follow.
#[allow(clippy::too_many_arguments)]
fn finish_the_look(
    mut pending: ResMut<PendingLook>,
    workspace: Option<Res<Workspace>>,
    cameras: Query<&Camera, With<crate::view::MainCamera>>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    confirm: Option<Res<crate::confirm::Confirm>>,
    revealing: Option<ResMut<crate::reveal::Revealing>>,
    following: Option<ResMut<crate::follow::Following>>,
    state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Some(looking) = pending.0.clone() else { return };
    let (Some(mut revealing), Some(mut following), Some(mut state)) = (revealing, following, state) else { return };
    let a_turn = matches!(looking, Looking::Turn { .. });
    let (request, text, seq) = match looking {
        Looking::Change(look) => {
            let ctx = crate::ops::Ctx { project: project.as_deref().cloned(), open: open.as_deref().cloned(), source: crate::ops::Source::Human, ..crate::ops::Ctx::default() };
            let Some(op) = crate::ops::registry().into_iter().find(|op| op.name() == look.operation) else {
                // **Whoever made the line**, since the strip's Look reaches this for a person's own row too.
                state.status.problem(format!("the change `{}` is not an operation this editor knows, so there is no page to show it on", look.operation));
                pending.0 = None;
                return;
            };
            let shown = crate::ops::preview_shows(&ctx, op.as_ref(), &look.params);
            let Some(request) = crate::follow::request_of(&shown) else {
                revealing.request_by_person(&look.operation, &shown);
                pending.0 = None;
                return;
            };
            (request, look.text, look.seq)
        }
        Looking::Turn { placements, text } => {
            let request = crate::follow::FollowRequest { target: crate::editor::FrameTarget::Placements(placements.clone()), ids: placements };
            (request, text, None)
        }
    };
    let on_the_map = workspace.as_deref().is_some_and(|w| *w == Workspace::Map);
    if !on_the_map {
        let asking = confirm.as_deref().is_some_and(crate::confirm::Confirm::is_open) || state.door_request.is_some() || state.leaving;
        if !asking {
            // The question was answered "Stay" (or the switch was refused): nothing moved, and nothing will.
            pending.0 = None;
        }
        return;
    }
    if !cameras.iter().any(|camera| camera.logical_viewport_rect().is_some_and(|rect| rect.width() > 0.0 && rect.height() > 0.0)) {
        // The Map has just been built; its camera has no viewport to frame in yet.
        return;
    }
    // **A Look on an answered turn goes ahead of the follows already waiting**: the person pressed it to see that turn, not the agent's later ones.
    if a_turn {
        following.request_now(request, text);
        pending.0 = None;
        return;
    }
    following.look_now();
    // **The row's own words**, which for a person's own change are the person's: a chip that said "the
    // agent's change" over a row a person made was wrong about who did it (#716's review).
    //
    // **A row that is a log line carries its `seq`** (NS-16, #724): the camera landing on it is the
    // person seeing it, and the watermark moves so the cue stops counting it.
    match seq {
        Some(seq) => following.request_at(request, text, seq),
        None => following.request_named(request, text),
    }
    pending.0 = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(seq: u64, id: &str, source: &str, op: &str, undoes: Option<&str>) -> crate::ops::Entry {
        serde_json::from_value(serde_json::json!({
            "seq": seq, "operation_id": id, "at": "2026-11-12T00:00:00Z", "source": source, "session": "s", "op": op,
            "params": {"id": "table@0"}, "outcome": "applied", "undoes": undoes,
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    /// **A change the agent made and a person undid is not the agent's change any more**: the history lists neither the undo line
    /// nor the original it took back, and not a person's own edit.
    #[test]
    fn an_undone_change_and_its_undo_are_not_listed_and_nor_is_a_persons_edit() {
        let entries = vec![
            entry(0, "a", "agent", "placement_set_yaw", None),
            entry(1, "b", "agent", "placement_remove", None),
            entry(2, "u", "human", "placement_remove", Some("b")),
            entry(3, "c", "human", "placement_set_yaw", None),
        ];
        let listed: Vec<String> = agent_changes_of(&entries, 5).into_iter().map(|c| c.operation).collect();
        assert_eq!(listed, ["placement_set_yaw"], "only the agent's change that stands is listed");
    }

    /// **A window that begins after the cursor cannot count the whole of it** (NS-16, #724): the read is
    /// cut, and the oldest line it holds is newer than the watermark, so the answer is a floor — the cue
    /// says `at least N` rather than a number the read does not have.
    #[test]
    fn a_window_that_starts_after_the_cursor_reports_a_floor() {
        let root = std::env::temp_dir().join(format!("agent_view_floor_{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/blueprint")).unwrap_or_else(|e| panic!("{e}"));
        let path = crate::ops::oplog_path_at(&root);
        // **More than one window's worth of lines**, so the read is cut, and the cursor behind the cut.
        let mut text = String::new();
        for seq in 0..1200u64 {
            text.push_str(&format!(
                "{{\"version\":1,\"seq\":{seq},\"operation_id\":\"id{seq}\",\"at\":\"2026-11-12T00:00:00Z\",\"source\":\"agent\",\"session\":\"s\",\"op\":\"placement_add\",\"params\":{{}},\"outcome\":\"applied\",\"result\":\"placement add\"}}\n"
            ));
        }
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));

        let unseen = unseen_agent_changes(&root, 0);
        assert!(!unseen.complete, "a window that begins past the cursor is not the whole of it");
        assert!(!unseen.changes.is_empty(), "the window still holds the newest changes");

        // **A cursor inside the window** is the whole answer, and says so.
        let held = unseen.changes.first().map(|c| c.seq).unwrap_or(0);
        let inside = unseen_agent_changes(&root, held);
        assert!(inside.complete, "a window that reaches back to the cursor is every change after it");
        std::fs::remove_dir_all(&root).ok();
    }
}
