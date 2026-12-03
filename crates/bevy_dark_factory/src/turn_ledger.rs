//! **Every agent turn becomes one record, written by the editor and by nobody else** (DL-01, #460; series labels from use, #459).
//!
//! The decision model's training sets come from using the editor: a person asks for a mountain, the agent makes it, and what happened is kept so
//! it can be judged and learned from later. This module is the first half of that: **it writes down the turn and does nothing else**. It trains
//! nothing, asks no model and adds nothing for the agent to do — an agent that drives the editor as it always did is recorded all the same.
//!
//! # What a turn is
//!
//! **From the agent's first write operation after its last hand-back, to its hand-back** (`blueprint_present`, or a resolved note).
//!
//! 1. The **first write arrives** ([`TurnLedger::turn_begins`], called from `blueprint/operation_apply` before the operation runs). The turn opens
//!    and a **before** picture is asked for.
//! 2. Each applied operation of the agent is noted ([`TurnLedger::operation_seen`]), with where it was shown.
//! 3. **The hand-back arrives** ([`TurnLedger::hand_back`]). The record is complete except for the **after** picture, and that waits for the view
//!    to settle ([`advance_turns`]): the follow camera (AF-02, #358) has nothing left to do, and nothing on screen has changed for
//!    [`SETTLE_FRAMES`] frames in a row. **Never a mid-transition frame**: a view that never settles is a record whose after picture says so
//!    (`missing`) rather than a picture of a camera in flight.
//! 4. The line is appended to the ledger ([`crate::turn_store`]).
//!
//! # Why the editor is the one writer
//!
//! It holds the presentations, the operation log and the view. **Several MCP servers can run at once** (an agent each), and none of them writes
//! the ledger: `blueprint_decide` reports each call to the editor over BRP (`blueprint/decide_report`) and the editor files it under the turn
//! that is open.
//!
//! # Pictures
//!
//! **A capture is asked for and then lands**: [`TurnLedger`] hands out tickets, and whoever can draw delivers a picture for each
//! ([`TurnLedger::deliver_shot`]). In the running editor that is `issue_shots`, which reads back the surface the whole application draws into.
//!
//! **Why the before picture is the frame the person last saw.** A readback (like a screenshot) copies the frame that is being finished when it is
//! spawned. The BRP bridge answers an agent's call in `RemoteLast`, after `Last` and so after every system that draws, and the redraw of what the
//! call changed waits for the next frame's `Update`: so the readback `issue_shots` spawns in `RemoteLast` (the schedule is named in
//! [`TurnLedgerPlugin`]) sees the map as it stood **before** the first write was drawn. The after picture is asked for from `Update`, once the view
//! has settled, and sees the settled view. A headless editor has nothing to draw, so the test that drives it delivers the pictures; a picture that
//! does not land within [`SHOT_LANDS_FRAMES`] is recorded as missing.
//!
//! # Off is off
//!
//! With `collect_labels` off, or with no labels folder named ([`LabelsDir`], which only the binary inserts — a test's editor has none, so no
//! test writes to the real data directory), **no picture is asked for and nothing is written**, and a turn already open is dropped.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use serde_json::{Value, json};

use crate::ops::Entry;
use crate::present::HandBackKind;
use crate::turn_store::{
    AgentRef, Dismissed, HandBackRef, ImageRef, Item, Label, Line, OperationRecord, Provenance, Request, Shot, ShotCamera, Store, Turn,
};
use crate::turn_questions::{Engine, EngineAnswer, FLOATING_LIFT_M, Input, Templates, questions_for};

/// **The commit this build was made from**: `unknown` when none could be found.
///
/// A release bakes it in as `BLUEPRINT_BUILD_COMMIT` (`tools/release/macos/build_app.sh`); a development
/// build asks git for the source tree's `HEAD` the first time it is read. It is deliberately not a
/// compile-time input of a development build: a stamp that changes with every commit made every commit
/// recompile the whole crate (#686).
pub static BUILD_COMMIT: BuildCommit = BuildCommit(std::sync::LazyLock::new(BuildCommit::read));

/// [`BUILD_COMMIT`]'s type: a string read once, on first use.
pub struct BuildCommit(std::sync::LazyLock<String>);

impl BuildCommit {
    fn read() -> String {
        if let Some(baked) = option_env!("BLUEPRINT_BUILD_COMMIT").map(str::trim).filter(|c| !c.is_empty()) {
            return baked.to_owned();
        }
        std::process::Command::new("git")
            .args(["-C", env!("CARGO_MANIFEST_DIR"), "rev-parse", "HEAD"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .filter(|commit| !commit.is_empty())
            .unwrap_or_else(|| "unknown".to_owned())
    }
}

impl std::ops::Deref for BuildCommit {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for BuildCommit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

impl std::fmt::Debug for BuildCommit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl PartialEq<BuildCommit> for String {
    fn eq(&self, other: &BuildCommit) -> bool {
        self.as_str() == &**other
    }
}

/// **How many frames in a row nothing on screen may change** before the after picture is taken: the camera's matrix, the rig and every
/// placement the map draws are the same as the frame before. Twelve is a fifth of a second at 60 frames, the shortest run that is not one
/// frame of a camera that happens to be passing through a rest.
pub const SETTLE_FRAMES: u32 = 12;

/// **How many frames the ledger waits for a view to settle** before it writes the record with no after picture and says why: thirty seconds at
/// 60 frames. A person working the camera for that long is not leaving the agent's result on screen to be judged.
pub const SETTLE_GIVE_UP_FRAMES: u32 = 1_800;

/// **How many frames a picture may take to land** once asked for: five seconds at 60 frames. A window that is hidden draws nothing, and a
/// record is not held for ever for a picture that is not coming.
pub const SHOT_LANDS_FRAMES: u32 = 300;

/// **The environment variable a benchmark's runner sets** on the editor it starts (BM-02): its turns are recorded too, marked `bench`, so that
/// DL-06 can keep them out of a split.
pub const BENCH_ENV: &str = "BLUEPRINT_BENCH_RUN";

/// **Where the ledger is kept**, named by the binary only (`main.rs`): `<data_dir>/Blueprint/labels`.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct LabelsDir(pub PathBuf);

/// **A frame as the renderer hands it over**: tightly packed RGBA, `width * height * 4` bytes.
#[derive(Clone, Debug)]
pub struct ShotImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One picture asked for.
#[derive(Clone, Copy, Debug)]
struct Ask {
    ticket: u64,
    /// Whether a readback has been spawned for it.
    issued: bool,
    /// Frames since it was asked for.
    age: u32,
    /// **This picture is a turn's result, so no question may stand on it** (DL-01, #471): `issue_shots` hides the confirm modal while the readback
    /// this ticket spawns is the frame being copied, and the record's `render.question_open` says whether a question was still on it.
    without_the_question: bool,
    /// **The camera as it stood when this picture was asked for** (#761): the one [`watch_the_camera`] last saw.
    camera: Option<ShotCamera>,
}

/// Where a turn's before picture is.
#[derive(Clone, Debug)]
enum Slot {
    /// Asked for; this ticket will carry it.
    Asked(u64),
    /// Landed, or failed with a reason.
    Settled(Shot),
}

/// One operation the agent applied in the open turn.
#[derive(Clone, Debug)]
struct Seen {
    operation_id: String,
    /// The log's own line for it.
    line: Value,
    /// The placements the operation said it touched (`Shown::Map`), by id.
    touched: Vec<String>,
}

/// The turn that has begun and not been handed back.
#[derive(Debug)]
struct OpenTurn {
    id: String,
    root: PathBuf,
    started_ms: u64,
    before: Slot,
    seen: Vec<Seen>,
    decisions: Vec<Value>,
    /// **The picture asked for as each decision was reported** (DL-05, #464), by the decision's place: the frame an assessor's answer was about.
    frames: Vec<(usize, Slot)>,
}

/// What `finish` needs once the hand-back has arrived.
#[derive(Debug)]
struct Draft {
    id: String,
    started_ms: u64,
    handed_back_ms: u64,
    request: Request,
    before: Slot,
    operations: Vec<OperationRecord>,
    touched: Vec<(String, Vec<String>)>,
    decisions: Vec<Value>,
    frames: Vec<(usize, Slot)>,
    agent: Option<AgentRef>,
    /// The project's root, which the checks file is read from when the questions are written.
    root: PathBuf,
    /// **What the engine says about the checks**, worked out from the map when the after picture was asked for.
    engine: Engine,
    project_hash: String,
    /// `Some` once the facts were taken, at the moment the after picture was asked for.
    facts: Option<Value>,
    render: Value,
    after: Option<Slot>,
    /// Frames since the hand-back.
    waited: u32,
    /// Frames in a row the view has been the same and at rest.
    stable: u32,
    last_signature: Option<u64>,
    /// **What the note's claim declared the turn would hold** (#714, NS-19), asked of the after picture
    /// as one declarative question each.
    declared: Vec<String>,
}

/// **What a hand-back tells the ledger.**
pub struct HandBackInput<'a> {
    pub kind: HandBackKind,
    pub id: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
    pub specified: &'a [String],
    pub inferred: &'a [String],
    pub check: Vec<String>,
    /// **The placements each of `check`'s places names**, in the same order (#759): what a Look on the answered hand-back frames.
    pub check_placements: Vec<Vec<String>>,
    /// A note's text.
    pub note: Option<&'a str>,
    /// **What the note's claim declared the result would hold** (#714, NS-19): each becomes one
    /// declarative question on the turn, so what the agent promised is checked against what it made.
    /// Empty for a presentation, and for a note whose claim declared nothing.
    pub declared: &'a [String],
    /// The operations the agent listed, in its order.
    pub listed: &'a [String],
    /// The operation log, as the caller has read it, so the turn's lines are the log's own.
    pub log: &'a [Entry],
    pub root: &'a Path,
    pub agent: Option<AgentRef>,
}

/// **The ledger's state in the editor**: the turn that is open, the hand-backs waiting for a settled view, the pictures asked for and the
/// store they are written to. A `Session` resource: a turn can cross a door, and what was written is the person's for good.
#[derive(Resource, Default)]
pub struct TurnLedger {
    store: Option<Store>,
    dir: Option<PathBuf>,
    /// The disk budget when it is not the default ([`crate::turn_store::DEFAULT_BUDGET_BYTES`]): a test's, today.
    budget: Option<u64>,
    /// Collecting now: a folder is named and the setting is on.
    on: bool,
    /// **Why collection stopped**, when the disk budget did it.
    stopped: Option<String>,
    asks: Vec<Ask>,
    next_ticket: u64,
    /// Every picture ever asked for, so a test can count what collection cost.
    requested: u32,
    /// **Every picture asked for with the question kept out of its frame** (#471). A test's observable for a hide that lasts one frame: the ledger's
    /// flag is cleared in that frame's `Last`, where no test can see it.
    without_the_question: u32,
    /// Pictures that landed, by ticket, until the record that asked for them takes them.
    landed: BTreeMap<u64, Shot>,
    open: Option<OpenTurn>,
    /// **Every presentation handed back this session, kept for the Agent workspace to walk** (#759). Not collection: nothing here is written
    /// or photographed, so it is kept whether or not the ledger is on, and a person who turned collection off still walks their own session.
    walk: Vec<Walked>,
    /// **Where the camera was at the last frame** (#761), which every picture asked for is stamped with.
    camera: Option<ShotCamera>,
    finishing: Vec<Draft>,
    /// The ids of the turns written this session.
    written: Vec<String>,
    next_turn: u32,
    /// Sentences for the status line, drained by [`say_problems`].
    problems: Vec<String>,
    /// **Every turn handed back this session**, with what it touched, so a person's verdict, a snip or a later turn can be attached to the newest
    /// turn that covers it (DL-02, #461). Cleared when collection is turned off.
    covered: Vec<Covered>,
    /// **Lines that name a turn whose record is not written yet**, held so a label never lands in the file ahead of the turn it is about.
    pending: Vec<(String, Line)>,
}

/// **Who the agent is, for a record**: the client's name and version from its MCP handshake, when it made one.
pub fn agent_of(client: Option<&crate::present::AgentClient>) -> Option<AgentRef> {
    let named = client?.0.as_ref()?;
    Some(AgentRef { name: named.name.clone(), version: named.version.clone(), model: None })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl TurnLedger {
    /// **Point the ledger at a folder, and turn it on or off.** Called every frame; it changes nothing unless something changed.
    ///
    /// Turning it **off** drops the open turn, every hand-back waiting for its picture and every picture asked for: off is off, and a record
    /// finished after the person said no would be one they did not agree to. Turning it back **on** forgets a stop for the disk budget, so a
    /// person who cleared the folder is collected from again.
    pub fn configure(&mut self, dir: Option<&Path>, enabled: bool) {
        let on = enabled && dir.is_some();
        if self.dir.as_deref() != dir {
            self.dir = dir.map(Path::to_path_buf);
            self.store = dir.map(|d| self.new_store(d.to_path_buf()));
        }
        if on && !self.on {
            self.stopped = None;
            if let Some(dir) = self.dir.clone() {
                self.store = Some(self.new_store(dir));
            }
        }
        if !on && self.on {
            self.open = None;
            self.finishing.clear();
            self.asks.clear();
            self.landed.clear();
            self.covered.clear();
            self.pending.clear();
        }
        self.on = on;
    }

    /// **Whether a turn would be recorded now.**
    pub fn collecting(&self) -> bool {
        self.on && self.stopped.is_none()
    }

    /// Why the disk budget stopped collection, if it did.
    pub fn stopped(&self) -> Option<&str> {
        self.stopped.as_deref()
    }

    /// **Change the disk budget**, for the folder in use and for any named later.
    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = Some(bytes);
        if let Some(store) = self.store.take() {
            self.store = Some(store.with_budget(bytes));
        }
    }

    fn new_store(&self, dir: PathBuf) -> Store {
        let store = Store::new(dir);
        match self.budget {
            Some(bytes) => store.with_budget(bytes),
            None => store,
        }
    }

    /// **How many pictures have been asked for, ever.** With collection off this does not move.
    pub fn shots_requested(&self) -> u32 {
        self.requested
    }

    /// **How many of them were asked for with the Keep / Undo question kept off the frame** (#471): a turn's result, not the question about it.
    pub fn shots_without_the_question(&self) -> u32 {
        self.without_the_question
    }

    /// **The tickets still waiting for a picture**, oldest first.
    pub fn pending_shots(&self) -> Vec<u64> {
        self.asks.iter().map(|a| a.ticket).collect()
    }

    /// **The ids of the turns written this session**, oldest first.
    pub fn written(&self) -> &[String] {
        &self.written
    }

    /// Whether a turn has begun and not been handed back.
    pub fn turn_is_open(&self) -> bool {
        self.open.is_some()
    }

    /// **The before picture of the turn that is open**, as the ledger holds it: the picture taken when the
    /// agent's first write arrived, so it is the frame the person was looking at (#460). `None` with no turn
    /// open, `Some` with the reason when the picture did not land — exactly one of the two is set, as
    /// [`crate::turn_store::Shot`] states.
    ///
    /// **Why the note brief reads it.** A claim is the agent's first act on a note and a write of the ledger's
    /// (`note_claim` writes the notes file), so the turn it opens asks for the before picture then. Asking for a
    /// second readback for the note would be the same frame taken twice and the after picture's settle
    /// counter reset for nothing (NS-20, #715).
    pub fn open_turn_before(&self) -> Option<&crate::turn_store::Shot> {
        // **A landed picture waits here, keyed by its ticket**, until a finishing draft takes it
        // (`settle_slot`). An open turn's slot stays `Asked` for its whole life — the only `settle_slot` over a
        // draft runs in `advance_turns`, after `hand_back` has taken `self.open` — so reading the slot alone
        // answered `None` on every note (review of #715, item 2).
        let open = self.open.as_ref()?;
        match &open.before {
            Slot::Settled(shot) => Some(shot),
            Slot::Asked(ticket) => self.landed.get(ticket),
        }
    }

    /// Whether hand-backs are waiting for a settled view or a picture.
    pub fn waiting_to_finish(&self) -> usize {
        self.finishing.len()
    }

    /// The folder the ledger is written to, while it is on.
    pub fn folder(&self) -> Option<&Path> {
        self.on.then_some(self.dir.as_deref()).flatten()
    }

    /// **The file a picture landed in, by its digest**: `<folder>/images/<ab>/<sha256>.png`, which is the
    /// store's own layout, so a brief can name a file an agent can open rather than only a digest. `None` with
    /// no folder named, or with collection off.
    pub fn picture_path(&self, sha256: &str) -> Option<std::path::PathBuf> {
        let dir = self.folder()?;
        let short = &sha256[..2.min(sha256.len())];
        Some(dir.join(crate::turn_store::IMAGES_DIR).join(short).join(format!("{sha256}.png")))
    }

    /// **The folder the ledger is pointed at, whether or not it is on**: what the Settings readout follows, so that turning collection on again
    /// finds the folder already followed.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// The budget the ledger's store stops at, in bytes, or `None` with no folder named.
    pub fn budget(&self) -> Option<u64> {
        self.store.as_ref().map(crate::turn_store::Store::budget)
    }

    /// **What the ledger holds on disk now, and the budget it stops at**, or `None` with no folder named. It walks the folder and reads the
    /// ledger, so it is for the Settings row when the ledger moved, never for a frame.
    pub fn usage(&self) -> Option<(crate::turn_store::Usage, u64)> {
        let store = self.store.as_ref()?;
        Some((store.usage(), store.budget()))
    }

    /// **Ask for a picture.** `without_the_question` is a turn's own result (its after picture, and the frame an assessor's answer was about): the modal
    /// that asks the person Keep or Undo stands over the viewport by then, and a picture of the dialog is a picture of the question rather than of
    /// what the agent made (#471). The before picture and the decision frames of a turn are asked for before that question exists, so they pass
    /// `false` and cost nothing.
    fn request_shot(&mut self, without_the_question: bool) -> u64 {
        self.next_ticket += 1;
        self.requested += 1;
        if without_the_question {
            self.without_the_question += 1;
        }
        self.asks.push(Ask { ticket: self.next_ticket, issued: false, age: 0, without_the_question, camera: self.camera });
        self.next_ticket
    }

    fn settle_slot(&mut self, slot: &mut Slot) -> bool {
        if let Slot::Asked(ticket) = slot
            && let Some(shot) = self.landed.remove(ticket)
        {
            *slot = Slot::Settled(shot);
        }
        matches!(slot, Slot::Settled(_))
    }

    /// **The first write of a turn is arriving**: open the turn and ask for the before picture, unless a turn is open already.
    ///
    /// Called before the operation is applied, so the picture is of what the person was looking at.
    pub fn turn_begins(&mut self, root: Option<&Path>) {
        let Some(root) = root else { return };
        if !self.collecting() {
            return;
        }
        // A turn open in another project is no turn of this one: its hand-back never came, and it is dropped rather than carried across.
        if self.open.as_ref().is_some_and(|open| open.root != root) {
            self.open = None;
        }
        if self.open.is_some() {
            return;
        }
        self.next_turn += 1;
        let started_ms = now_ms();
        let before = Slot::Asked(self.request_shot(false));
        self.open = Some(OpenTurn {
            id: format!("turn-{started_ms}-{}", self.next_turn),
            root: root.to_path_buf(),
            started_ms,
            before,
            seen: Vec::new(),
            decisions: Vec::new(),
            frames: Vec::new(),
        });
    }

    /// **The ids the agent wrote in the turn that is open** (#738, UX-07): what `blueprint_state` asks
    /// about to tell the agent which of its own changes a person has since taken back. Empty with no
    /// turn open or collection off, so a state read costs nothing when nothing is being recorded.
    pub fn open_turn_ids(&self) -> Vec<String> {
        self.open
            .as_ref()
            .map(|open| open.seen.iter().map(|s| s.operation_id.clone()).collect())
            .unwrap_or_default()
    }

    /// **An operation of the agent's was applied**: note it, and where the change was shown.
    pub fn operation_seen(&mut self, entry: &Entry, shown: &crate::ops::Shown) {
        let Some(open) = self.open.as_mut() else { return };
        if open.seen.iter().any(|s| s.operation_id == entry.operation_id) {
            return;
        }
        // **A placement's id is minted at commit**, so `Shown` for an add names the box and no ids: the id comes from what the operation
        // answered (`after.id`), and a change to a piece already there names it in its parameters (`params.id`).
        let mut touched = match shown {
            crate::ops::Shown::Map { placements, .. } => placements.clone(),
            _ => Vec::new(),
        };
        let named = [entry.after.as_ref().and_then(|after| after.get("id")), entry.params.get("id")];
        for id in named.into_iter().flatten().filter_map(Value::as_str) {
            if !touched.iter().any(|known| known == id) {
                touched.push(id.to_owned());
            }
        }
        open.seen.push(Seen {
            operation_id: entry.operation_id.clone(),
            line: serde_json::to_value(entry).unwrap_or(Value::Null),
            touched,
        });
    }

    /// **A `blueprint_decide` call was reported by its MCP server**, to be kept with the turn that is open. `false` when none is: a decision
    /// made before the turn's first write, or after its hand-back, belongs to no turn.
    pub fn decision_reported(&mut self, mut report: Value) -> bool {
        if !(self.on && self.stopped.is_none() && self.open.is_some()) {
            return false;
        }
        // **A turn holds a bounded number of decisions** (review of #460): an agent that decides in a loop must not grow one record without end.
        if self.open.as_ref().is_some_and(|open| open.decisions.len() >= MAX_DECISIONS_PER_TURN) {
            return false;
        }
        // **A picture of what the editor is drawing now, for an answer that flags a problem or clears one that was flagged** (DL-05, #464): the
        // frame the answer is about, which is the one before whatever the agent does next. An answer that flags nothing and clears nothing has no
        // use for a frame, so a turn that was never in doubt costs no more pictures than it did.
        let takes_frame = crate::assess_fix::wants_frame(self.open.as_ref().map_or(&[][..], |open| open.decisions.as_slice()), &report);
        let ticket = takes_frame.then(|| self.request_shot(false));
        let Some(open) = self.open.as_mut() else { return false };
        if let Some(object) = report.as_object_mut() {
            object.insert("reported_unix_ms".to_owned(), json!(now_ms()));
            // **How much of the turn's work stood behind this answer**, so what lies between two answers is the work between them.
            object.insert("after_operations".to_owned(), json!(open.seen.len()));
        }
        if let Some(ticket) = ticket {
            open.frames.push((open.decisions.len(), Slot::Asked(ticket)));
        }
        open.decisions.push(report);
        true
    }

    /// **The agent handed the turn back.** The record is complete but for its after picture, which waits for the view to settle.
    ///
    /// A hand-back with no turn open (the editor was started after the agent's writes, or the agent handed back twice) is recorded all the same,
    /// with a before picture that says there was none.
    pub fn hand_back(&mut self, input: HandBackInput<'_>) -> bool {
        self.remember_to_walk(&input);
        if !self.collecting() {
            return false;
        }
        let open = self.open.take().filter(|open| open.root == input.root);
        let handed_back_ms = now_ms();
        let (id, started_ms, before, seen, decisions, frames) = match open {
            Some(open) => (open.id, open.started_ms, open.before, open.seen, open.decisions, open.frames),
            None => {
                self.next_turn += 1;
                (
                    format!("turn-{handed_back_ms}-{}", self.next_turn),
                    handed_back_ms,
                    Slot::Settled(Shot::missing("no write of the agent's was seen since the last hand-back, so no before picture was asked for")),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )
            }
        };
        // **The operations are the ones the editor watched, then any the agent listed that it did not**: both are the log's own lines, so a
        // reader never compares the agent's account with a second one.
        let mut wanted: Vec<String> = seen.iter().map(|s| s.operation_id.clone()).collect();
        for id in input.listed {
            if !wanted.contains(id) {
                wanted.push(id.clone());
            }
        }
        let operations = wanted
            .iter()
            .map(|operation_id| {
                let logged = input.log.iter().find(|e| &e.operation_id == operation_id && e.outcome == "applied");
                let from_seen = seen.iter().find(|s| &s.operation_id == operation_id).map(|s| s.line.clone());
                let line = logged.and_then(|e| serde_json::to_value(e).ok()).or(from_seen).unwrap_or(Value::Null);
                OperationRecord {
                    operation_id: operation_id.clone(),
                    op: line["op"].as_str().unwrap_or_default().to_owned(),
                    seq: line["seq"].as_u64().unwrap_or_default(),
                    source: line["source"].as_str().unwrap_or_default().to_owned(),
                    line,
                }
            })
            .collect();
        // **What the editor knows about this turn from now on** (DL-02, #461): what it touched, and whether it took an earlier turn back.
        self.supersede(&id, input.root, &seen);
        self.covered.push(Covered {
            turn: id.clone(),
            root: input.root.to_path_buf(),
            kind: input.kind,
            hand_back: input.id.to_owned(),
            operations: wanted.clone(),
            touched: seen.iter().flat_map(|s| s.touched.iter().cloned()).collect(),
            written: false,
            kept: None,
            revised: false,
            superseded: false,
            person_kept: false,
            shots: None,
        });
        self.finishing.push(Draft {
            id,
            started_ms,
            handed_back_ms,
            request: Request {
                hand_back: HandBackRef {
                    kind: match input.kind {
                        HandBackKind::Presentation => "presentation",
                        HandBackKind::Note => "note",
                    }
                    .to_owned(),
                    id: input.id.to_owned(),
                },
                title: input.title.to_owned(),
                summary: input.summary.to_owned(),
                specified: input.specified.to_vec(),
                inferred: input.inferred.to_vec(),
                check: input.check,
                note: input.note.map(str::to_owned),
            },
            before,
            operations,
            touched: seen.iter().map(|s| (s.operation_id.clone(), s.touched.clone())).collect(),
            decisions,
            frames,
            agent: input.agent,
            root: input.root.to_path_buf(),
            engine: Engine::default(),
            project_hash: crate::turn_store::sha256_hex(input.root.to_string_lossy().as_bytes()),
            facts: None,
            render: Value::Null,
            after: None,
            waited: 0,
            stable: 0,
            last_signature: None,
            declared: input.declared.to_vec(),
        });
        true
    }

    /// **A picture landed for `ticket`.** It is encoded and stored now; a ticket nobody is waiting for (the ledger was turned off, or the
    /// picture came late) is dropped. Returns whether the ticket was one the ledger was waiting on.
    pub fn deliver_shot(&mut self, ticket: u64, picture: Result<ShotImage, String>) -> bool {
        let Some(at) = self.asks.iter().position(|a| a.ticket == ticket) else { return false };
        let camera = self.asks.remove(at).camera;
        let shot = match picture {
            Ok(image) => match self.keep(&image) {
                Ok(stored) => Shot::taken(stored),
                Err(why) => {
                    self.stop(why.clone());
                    Shot::missing(why)
                }
            },
            Err(why) => Shot::missing(why),
        }
        .from_camera(camera);
        self.landed.insert(ticket, shot);
        true
    }

    fn keep(&mut self, image: &ShotImage) -> Result<ImageRef, String> {
        let png = encode_png(image)?;
        let flat = is_flat(image);
        let store = self.store.as_mut().ok_or_else(|| "no folder is named for the ledger".to_owned())?;
        store.put_image(&png, image.width, image.height).map(|stored| ImageRef { flat, ..stored })
    }

    /// **Collection stops**, and the person is told once.
    fn stop(&mut self, why: String) {
        if self.stopped.is_none() {
            self.problems.push(why.clone());
            self.stopped = Some(why);
        }
    }

    /// Age every ask by a frame; one that has waited [`SHOT_LANDS_FRAMES`] fails with its reason.
    fn age_asks(&mut self) {
        let mut late = Vec::new();
        for ask in &mut self.asks {
            ask.age += 1;
            if ask.age >= SHOT_LANDS_FRAMES {
                late.push(ask.ticket);
            }
        }
        for ticket in late {
            self.deliver_shot(ticket, Err(format!("the picture did not land within {SHOT_LANDS_FRAMES} frames")));
        }
    }

    fn provenance_of(draft: &Draft) -> Provenance {
        Provenance {
            dark_factory_version: env!("CARGO_PKG_VERSION").to_owned(),
            build_commit: BUILD_COMMIT.to_owned(),
            render: draft.render.clone(),
            agent: draft.agent.clone(),
            project_hash: draft.project_hash.clone(),
        }
    }

    fn write(&mut self, mut draft: Draft) {
        let provenance = Self::provenance_of(&draft);
        // **Each answer's frame goes into the answer's own record** (DL-05, #464), under `frame`, as a picture is anywhere in the ledger: a hash, or
        // the reason there is none. A frame still waiting is never written: `advance_turns` calls this only once every one has landed.
        for (at, slot) in std::mem::take(&mut draft.frames) {
            if let (Slot::Settled(shot), Some(decision)) = (slot, draft.decisions.get_mut(at).and_then(Value::as_object_mut)) {
                decision.insert("frame".to_owned(), serde_json::to_value(&shot).unwrap_or(Value::Null));
            }
        }
        let Draft { id, started_ms, handed_back_ms, request, before: Slot::Settled(before), operations, facts, decisions, after: Some(Slot::Settled(after)), root, engine, declared, .. } =
            draft
        else {
            return;
        };
        // **The questions are worded now, once, and stored** (DL-03, #462). The engine's answer to `blank_frame` is read off the after picture
        // itself, which has landed; the others were computed from the map when it was asked for.
        let mut engine = engine;
        engine.blank_frame = after.image.as_ref().map(|image| {
            EngineAnswer::new(
                image.flat,
                if image.flat { "the after picture is one flat colour" } else { "the after picture holds more than one colour" },
            )
        });
        let checks = bevy_oracle::Checks::for_project(&root);
        let mut questions = questions_for(
            &Input { specified: &request.specified, checks: checks.as_ref().map_err(String::as_str), engine: &engine, decisions: &decisions },
            &Templates::CURRENT,
        );
        // **What the claim said the result would hold** (#714, NS-19), asked of the after picture: one
        // declarative `noul` per statement, before the turn question, so the person's verdict stays the
        // record's last question. A statement that cannot be asked is skipped whole, with its reason.
        let (declared_items, declared_skipped) = crate::turn_questions::declared_questions(&declared, &Templates::CURRENT);
        if !declared_items.is_empty() {
            let at = questions.items.len().saturating_sub(1);
            questions.items.splice(at..at, declared_items);
        }
        questions.skipped.extend(declared_skipped);
        let shots = (before.clone(), after.clone());
        let turn = Turn {
            id: id.clone(),
            bench: std::env::var_os(BENCH_ENV).is_some(),
            started_unix_ms: started_ms,
            handed_back_unix_ms: handed_back_ms,
            provenance,
            request,
            before,
            after,
            operations,
            facts: facts.unwrap_or(Value::Null),
            decisions,
            questions,
        };
        let Some(store) = self.store.as_mut() else { return };
        // **A pair an assessor's answers make is its own line, written with the turn** (DL-05, #464).
        let pairs = crate::assess_fix::pairs(&turn);
        match store.append(&Line::turn(turn)) {
            Ok(()) => {
                self.written.push(id.clone());
                if let Some(covered) = self.covered.iter_mut().find(|c| c.turn == id) {
                    covered.shots = Some(shots);
                }
                self.turn_written(&id);
                for pair in pairs {
                    self.append_line(&Line::assess_fix(pair));
                }
            }
            Err(why) => self.stop(why),
        }
    }
}

/// **One place an agent said was worth a look**, and the placements it named (#759): `what` in the agent's words, `placements` what a Look frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckPlace {
    pub what: String,
    pub placements: Vec<String>,
}

/// **A presentation the Agent workspace can walk back to** (#759): what the turn said was worth a look, and every placement its operations touched.
///
/// Answered hand-backs used to be a title and the operation ids; a Look on one needs a place. The ledger holds the turn's record
/// ([`Request::check`] is the same list in words), so the places are kept here, beside it, and the workspace reads both from one owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walked {
    /// The hand-back's id (`present-3`), which [`crate::present::HandBacks`] numbers.
    pub hand_back: String,
    pub root: PathBuf,
    /// The places the agent asked to be checked, in its order.
    pub check: Vec<CheckPlace>,
    /// **Every placement its listed operations touched**, by id, in the log's order: a turn that named no place is looked at by what it changed.
    pub touched: Vec<String>,
}

impl Walked {
    /// **The placements a Look on this turn frames**: the first check that names any, else the pieces the turn touched. Empty when the turn
    /// named no place and touched no piece, which is a Look with nothing to frame.
    pub fn frame(&self) -> &[String] {
        self.check.iter().find(|place| !place.placements.is_empty()).map(|place| place.placements.as_slice()).unwrap_or(&self.touched)
    }
}

/// **The placements one log line names**: the id it answered with (an add's `after.id`) and the id it was called with (`params.id`), as
/// [`TurnLedger::operation_seen`] reads them while a turn is open.
fn named_by(entry: &Entry) -> impl Iterator<Item = &str> {
    [entry.after.as_ref().and_then(|after| after.get("id")), entry.params.get("id")].into_iter().flatten().filter_map(Value::as_str)
}

impl TurnLedger {
    /// **Note a presentation so it can be walked later** (#759). Notes are not kept: a note's own card and Asks state are its walk.
    fn remember_to_walk(&mut self, input: &HandBackInput<'_>) {
        if input.kind != HandBackKind::Presentation {
            return;
        }
        let mut touched: Vec<String> = Vec::new();
        for id in input.listed {
            let Some(entry) = input.log.iter().find(|e| &e.operation_id == id && e.outcome == "applied") else { continue };
            for named in named_by(entry) {
                if !touched.iter().any(|known| known == named) {
                    touched.push(named.to_owned());
                }
            }
        }
        let check = input
            .check
            .iter()
            .enumerate()
            .map(|(at, what)| CheckPlace { what: what.clone(), placements: input.check_placements.get(at).cloned().unwrap_or_default() })
            .collect();
        self.walk.retain(|kept| !(kept.hand_back == input.id && kept.root == input.root));
        self.walk.push(Walked { hand_back: input.id.to_owned(), root: input.root.to_path_buf(), check, touched });
    }

    /// **The presentation with this id in this project**, as it was handed back, if the session saw it (#759).
    pub fn walked(&self, hand_back: &str, root: &Path) -> Option<&Walked> {
        self.walk.iter().rev().find(|w| w.hand_back == hand_back && w.root == root)
    }
}

/// **What the hand-back card shows of a turn's pictures** (UX-40, #761).
///
/// The card draws two frames of the turn side by side, small, with a caption; a preview of the latest output in the person's own pane is how a
/// design tool presents work in progress (<https://doi.org/10.1145/3613904.3642812>). **The pictures are often absent** (the view was not the map,
/// a dialog stood over it, the readback never landed), so every case here has words, and the card is never a blank rectangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnPictures {
    /// The ledger is off, or never saw this turn: nothing was taken.
    Off,
    /// The turn is handed back and its pictures are being taken.
    Waiting,
    /// At least one of the two is not there, and the ledger's reasons.
    Missing(String),
    /// Both are there.
    Pair(TurnPair),
}

/// **A turn's before and after**, as the ledger stored them, and whether the camera moved between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnPair {
    pub before: ImageRef,
    pub after: ImageRef,
    pub camera: CameraMove,
}

/// **Whether the camera moved between a turn's two pictures.**
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMove {
    Moved,
    Stayed,
    /// One of the pictures records no camera (a line from before the camera was recorded).
    Unrecorded,
}

impl TurnLedger {
    /// **The pictures of a presented turn, for its hand-back card** (#761): from the record's own shots, by hand-back id and project.
    pub fn pictures_of(&self, hand_back: &str, root: &Path) -> TurnPictures {
        if !self.collecting() {
            return TurnPictures::Off;
        }
        let Some(covered) = self.covered.iter().rev().find(|c| c.kind == HandBackKind::Presentation && c.hand_back == hand_back && c.root == root) else {
            return TurnPictures::Off;
        };
        let Some((before, after)) = &covered.shots else { return TurnPictures::Waiting };
        match (&before.image, &after.image) {
            (Some(b), Some(a)) => TurnPictures::Pair(TurnPair {
                before: b.clone(),
                after: a.clone(),
                camera: match (before.camera, after.camera) {
                    (Some(then), Some(now)) if now.moved_since(&then) => CameraMove::Moved,
                    (Some(_), Some(_)) => CameraMove::Stayed,
                    _ => CameraMove::Unrecorded,
                },
            }),
            _ => TurnPictures::Missing(
                [("before", before), ("after", after)]
                    .into_iter()
                    .filter(|(_, shot)| shot.image.is_none())
                    .map(|(which, shot)| format!("{which}: {}", shot.missing.as_deref().unwrap_or("no picture was taken")))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
        }
    }
}

/// **Remember where the camera is** (#761), every frame, so a picture asked for between frames (an agent's first write, answered at the end of a frame) is
/// stamped with the camera the person last saw. A headless editor has a rig too, and a picture that never lands still says where it was asked for from.
fn watch_the_camera(mut ledger: ResMut<TurnLedger>, rig: Option<Res<crate::view::Rig>>) {
    let Some(rig) = rig else { return };
    let now = ShotCamera { focus_m: rig.focus.to_array(), view_height_m: rig.height, yaw_rad: rig.yaw, elevation_rad: rig.elevation };
    if ledger.camera != Some(now) {
        ledger.camera = Some(now);
    }
}

/// **One turn handed back this session, as a label finds it.**
#[derive(Debug)]
struct Covered {
    turn: String,
    root: PathBuf,
    kind: HandBackKind,
    /// The hand-back's id (`present-3`), which the person's answer names.
    hand_back: String,
    /// Every operation of the turn, watched or listed.
    operations: Vec<String>,
    /// The placements the turn's operations touched, by id.
    touched: Vec<String>,
    /// Whether the turn's line is in the file.
    written: bool,
    /// Set when the person kept the result: the window in which their own undo or edit of the turn's pieces is a revision.
    kept: Option<KeptAt>,
    /// A revision is labelled once per turn.
    revised: bool,
    /// A later turn's taking it back is labelled once per turn.
    superseded: bool,
    /// Whether the person kept the result. A later agent edit of a kept turn's pieces is the follow-up they asked for, not a correction.
    person_kept: bool,
    /// **The turn's two pictures as the record holds them** (#761), set once the line is in the file: what the hand-back card draws.
    shots: Option<(Shot, Shot)>,
}

/// When a Keep was given, and how much of the operation log was already behind it.
#[derive(Debug, Clone, Copy)]
struct KeptAt {
    at_ms: u64,
    seen_seq: u64,
}

/// **What the person did about a hand-back** (DL-02, #461).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Keep: gold.
    Kept,
    /// Undo all: gold.
    Undone,
    /// Closed without being judged: no label, only a line saying so.
    Dismissed,
}

/// **How long after a Keep the person's own undo, or edit of the same pieces, is a revision**: thirty minutes, or until the project is
/// closed, whichever comes first. The label carries its time, so DL-06 can weigh a late one differently from a prompt one.
pub const REVISION_WINDOW_MS: u64 = 30 * 60 * 1000;

/// **How often the operation log is looked at for a revision**, in frames: a revision is a person's act, and half a second is not late.
pub const REVISION_LOOK_FRAMES: u32 = 30;

/// **The most decisions one turn's record keeps** (review of #460).
pub const MAX_DECISIONS_PER_TURN: usize = 64;

/// **The largest decision report the editor takes**, in bytes of its JSON (review of #460): `blueprint/decide_report` refuses a bigger one.
pub const MAX_DECISION_BYTES: usize = 64 * 1024;

/// **Whether any string in `value` is one of `ids`.** A person's edit "touches the same pieces" when the log line for it names one of the
/// placements the turn touched, in whatever field its operation keeps it; ids carry the piece and its number (`bed@1`), so a string that equals
/// one is that piece.
fn mentions(value: &Value, ids: &[String]) -> bool {
    match value {
        Value::String(text) => ids.iter().any(|id| id == text),
        Value::Array(items) => items.iter().any(|item| mentions(item, ids)),
        Value::Object(fields) => fields.values().any(|item| mentions(item, ids)),
        _ => false,
    }
}

/// **Whether a log line takes back or changes what a turn did**: it undoes one of the turn's operations, or names one of the turn's pieces.
fn takes_on(line: &Value, turn: &Covered) -> bool {
    line["undoes"].as_str().is_some_and(|undone| turn.operations.iter().any(|id| id == undone))
        || ["params", "after", "inverse"].iter().any(|field| mentions(&line[field], &turn.touched))
}

impl TurnLedger {
    /// **Write a line that names a turn**, now if the turn is in the file and when it is if it is not.
    fn emit(&mut self, turn: &str, line: Line) {
        if self.covered.iter().any(|c| c.turn == turn && c.written) {
            self.append_line(&line);
        } else {
            self.pending.push((turn.to_owned(), line));
        }
    }

    fn append_line(&mut self, line: &Line) {
        let Some(store) = self.store.as_mut() else { return };
        if let Err(why) = store.append(line) {
            self.stop(why);
        }
    }

    /// **The turn's line is in the file**: the lines that were waiting for it follow it.
    fn turn_written(&mut self, turn: &str) {
        if let Some(covered) = self.covered.iter_mut().find(|c| c.turn == turn) {
            covered.written = true;
        }
        let (ready, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending).into_iter().partition(|(named, _)| named == turn);
        self.pending = waiting;
        for (_, line) in ready {
            self.append_line(&line);
        }
    }

    fn label(&self, turn: &str, label: &str, tier: &str) -> Label {
        Label {
            turn: turn.to_owned(),
            label: label.to_owned(),
            tier: tier.to_owned(),
            at_unix_ms: now_ms(),
            operation_id: None,
            by_turn: None,
            item: None,
            question: None,
            answer: None,
            asked_because: None,
            holdout: false,
        }
    }

    /// **The person answered one question of the audit** (DL-07, #466): a gold label on the turn, per question, marked `holdout`. Only the
    /// person's own key press or click calls this. Nothing is written when collection is off.
    pub fn audit_answered(&mut self, turn: &str, question: &str, answer: &str, asked_because: &str) {
        if !self.collecting() {
            return;
        }
        let mut label = self.label(turn, crate::turn_store::AUDIT, "gold");
        label.question = Some(question.to_owned());
        label.answer = Some(answer.to_owned());
        label.asked_because = Some(asked_because.to_owned());
        label.holdout = true;
        self.append_line(&Line::label(label));
    }

    /// **The person answered a hand-back** (DL-02, #461). Only the person's own answer calls this: an agent's undo over BRP is not a verdict and
    /// never reaches here. `log_head` is the newest operation-log sequence at the answer, so a Keep's revisions are the person's acts after it.
    pub fn verdict(&mut self, hand_back: &str, root: &Path, verdict: Verdict, log_head: u64) {
        if !self.collecting() {
            return;
        }
        let Some(at) = self.covered.iter().rposition(|c| c.kind == HandBackKind::Presentation && c.hand_back == hand_back && c.root == root) else {
            return;
        };
        let turn = self.covered[at].turn.clone();
        match verdict {
            Verdict::Dismissed => self.emit(&turn, Line::dismissed(Dismissed { turn: turn.clone(), at_unix_ms: now_ms() })),
            Verdict::Kept => {
                self.covered[at].kept = Some(KeptAt { at_ms: now_ms(), seen_seq: log_head });
                self.covered[at].person_kept = true;
                let label = self.label(&turn, "kept", "gold");
                self.emit(&turn, Line::label(label));
            }
            Verdict::Undone => {
                let label = self.label(&turn, "undone", "gold");
                self.emit(&turn, Line::label(label));
            }
        }
    }

    /// **The person said something about pieces** (a snip, a report): a label on the newest turn that touched each piece, carrying their words and
    /// where they pointed. Pieces no turn touched label nothing.
    pub fn item_noted(&mut self, root: &Path, item: Item) {
        if !self.collecting() {
            return;
        }
        let mut turns: Vec<(String, Vec<String>)> = Vec::new();
        for piece in &item.pieces {
            let Some(covered) = self.covered.iter().rev().find(|c| c.root == root && c.touched.contains(piece)) else { continue };
            match turns.iter_mut().find(|(turn, _)| *turn == covered.turn) {
                Some((_, pieces)) => pieces.push(piece.clone()),
                None => turns.push((covered.turn.clone(), vec![piece.clone()])),
            }
        }
        for (turn, pieces) in turns {
            let mut label = self.label(&turn, "item", "gold");
            label.item = Some(Item { pieces, ..item.clone() });
            self.emit(&turn, Line::label(label));
        }
    }

    /// **A note was left with the picture of its region** (#710): its words, its rectangle on the map and
    /// the picture's path, on the turns whose pieces stand on that rectangle.
    ///
    /// This replaces `snip_taken`, because a snip is a note now: the label comes from the note's own
    /// picture rather than from a second record beside it. `covered` is what the editor recorded standing
    /// in the rectangle — the placements and the stamped rows, a stamp's row under the stamp's own id
    /// (B-031) — so a note over a stamped house labels the turn that touched its rows.
    pub fn note_pictured(&mut self, text: &str, picture: &str, covered: &[dark_factory_snip::PlacedIn], rect: [f32; 4], root: &Path) {
        let pieces: Vec<String> = covered.iter().map(|placed| placed.id.clone()).collect();
        self.item_noted(
            root,
            Item {
                source: "note".to_owned(),
                name: picture.to_owned(),
                note: text.to_owned(),
                region: json!({"map_m": rect, "picture": picture}),
                pieces,
            },
        );
    }

    /// **A report was saved**: its note, its areas and the placements its scene picks chose.
    pub fn report_taken(&mut self, record: &blueprint_model::feedback::Report, root: &Path) {
        use blueprint_model::feedback::Subject;
        let mut pieces = Vec::new();
        let mut regions = Vec::new();
        for pick in &record.picks {
            match &pick.subject {
                Subject::Scene(scene) => {
                    pieces.extend(scene.placement.iter().cloned());
                    regions.push(json!({"scene": scene.world, "at": pick.at}));
                }
                Subject::Area { rect_px } => regions.push(json!({"area_px": rect_px})),
                Subject::Element(element) => regions.push(json!({"element_px": element.rect_px})),
                Subject::Screen => regions.push(json!({"screen": true})),
            }
        }
        self.item_noted(
            root,
            Item { source: "report".to_owned(), name: record.stem.clone(), note: record.note.clone(), region: Value::Array(regions), pieces },
        );
    }

    /// **A later agent turn that took an earlier one back, or changed its pieces**, is a silver label on the earlier turn (DL-02, #461): the
    /// teacher's own correction. Only operations of the agent's count. **Only the newest turn that covers what an operation took on is labelled**
    /// (the one it can have corrected), each turn once, and **never one the person kept**: asked to change a result they accepted, the agent's
    /// edit is the follow-up they wanted and not a verdict on the turn.
    fn supersede(&mut self, by: &str, root: &Path, seen: &[Seen]) {
        let mut hits = Vec::new();
        for line in seen.iter().filter(|s| s.line["source"] == "agent").map(|s| &s.line) {
            let Some(covered) = self.covered.iter_mut().rev().find(|c| c.root == root && takes_on(line, c)) else { continue };
            if covered.superseded || covered.person_kept {
                continue;
            }
            covered.superseded = true;
            hits.push(covered.turn.clone());
        }
        for turn in hits {
            let mut label = self.label(&turn, "superseded", "silver");
            label.by_turn = Some(by.to_owned());
            self.emit(&turn, Line::label(label));
        }
    }

    /// **Whether any kept turn is still inside the window in which a revision would count.**
    pub fn watching(&self) -> bool {
        self.collecting() && self.covered.iter().any(|c| c.kept.is_some() && !c.revised)
    }

    /// **The project was closed**: no Keep's window outlives it.
    pub fn project_closed(&mut self) {
        for covered in &mut self.covered {
            covered.kept = None;
        }
    }

    /// **Look at the operation log for the person's own undo or edit of a kept turn's pieces** (DL-02, #461): a `revised` label, gold, naming the
    /// operation that did it. The silent "kept, then fixed by hand" a Keep alone hides. An agent's lines never count, a person's edit of
    /// pieces the turn did not touch is no label, and **an edit labels only the newest kept turn that covers it**.
    pub fn look_for_revisions(&mut self, root: &Path, log: &[Entry]) {
        let now = now_ms();
        let newest = log.iter().map(|entry| entry.seq).max().unwrap_or(0);
        let mut matches: Vec<(usize, String)> = Vec::new();
        for (index, covered) in self.covered.iter_mut().enumerate() {
            if covered.root != root {
                covered.kept = None;
                continue;
            }
            let Some(kept) = covered.kept else { continue };
            if now.saturating_sub(kept.at_ms) > REVISION_WINDOW_MS {
                covered.kept = None;
                continue;
            }
            let by = log
                .iter()
                .filter(|e| e.seq > kept.seen_seq && e.source == crate::ops::Source::Human && e.outcome == "applied")
                .find(|entry| serde_json::to_value(entry).is_ok_and(|line| takes_on(&line, covered)));
            match by {
                Some(entry) => matches.push((index, entry.operation_id.clone())),
                None => covered.kept = Some(KeptAt { seen_seq: newest.max(kept.seen_seq), ..kept }),
            }
        }
        let mut found = Vec::new();
        for (index, operation_id) in &matches {
            let newer_takes_it = matches.iter().any(|(other, same)| same == operation_id && other > index);
            let covered = &mut self.covered[*index];
            if newer_takes_it {
                // An older turn the same edit also touched: the edit is consumed, and labels the newer turn alone.
                covered.kept = covered.kept.map(|kept| KeptAt { seen_seq: newest.max(kept.seen_seq), ..kept });
            } else {
                covered.revised = true;
                covered.kept = None;
                found.push((covered.turn.clone(), operation_id.clone()));
            }
        }
        for (turn, operation_id) in found {
            let mut label = self.label(&turn, "revised", "gold");
            label.operation_id = Some(operation_id);
            self.emit(&turn, Line::label(label));
        }
    }
}

/// **Look for revisions**, every [`REVISION_LOOK_FRAMES`] frames while a kept turn is inside its window.
fn watch_revisions(mut ledger: ResMut<TurnLedger>, project: Option<Res<crate::project::Project>>, mut frames: Local<u32>, mut log_len: Local<u64>) {
    if !ledger.watching() {
        return;
    }
    let Some(project) = project else {
        ledger.project_closed();
        return;
    };
    *frames += 1;
    if !(*frames).is_multiple_of(REVISION_LOOK_FRAMES) {
        return;
    }
    // **The log is read only when it has grown** (review of #461): a look at an unchanged file is a `stat`, not a parse of every line.
    let path = crate::ops::oplog_path(&project);
    let len = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    if len == *log_len {
        return;
    }
    *log_len = len;
    let log = crate::ops::read_entries(&path);
    ledger.look_for_revisions(&project.root, &log);
}

/// **Frames' worth of what is on screen**, gathered once per frame for the settle test and the facts.
#[derive(SystemParam)]
pub struct Sight<'w, 's> {
    following: Option<Res<'w, crate::follow::Following>>,
    camera: Query<'w, 's, &'static GlobalTransform, With<crate::view::MainCamera>>,
    open: Option<Res<'w, crate::project::OpenMap>>,
    project: Option<Res<'w, crate::project::Project>>,
    rig: Option<Res<'w, crate::view::Rig>>,
    due: Option<Res<'w, crate::watch::Due>>,
    confirm: Option<Res<'w, crate::confirm::Confirm>>,
    ui_scale: Option<Res<'w, UiScale>>,
    surface: Option<Res<'w, crate::surface::Surface>>,
    images: Option<Res<'w, Assets<Image>>>,
}

impl Sight<'_, '_> {
    /// **Whether the view is at rest**: the follow has nothing queued, held or easing, and the map is not waiting to be drawn again.
    fn at_rest(&self) -> bool {
        self.following.as_ref().is_none_or(|following| following.at_rest()) && !self.due.as_ref().is_some_and(|due| due.map_replaced)
    }

    /// **A number that changes when anything the picture shows changes**: the camera's matrix, the rig and every placement's id, place and yaw.
    fn signature(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for transform in &self.camera {
            transform.to_matrix().to_cols_array().map(f32::to_bits).hash(&mut hasher);
        }
        if let Some(rig) = &self.rig {
            [rig.focus.x, rig.focus.y, rig.focus.z, rig.height, rig.yaw, rig.elevation].map(f32::to_bits).hash(&mut hasher);
        }
        if let Some(open) = &self.open {
            open.map.placements.len().hash(&mut hasher);
            for placed in &open.map.placements {
                placed.id.hash(&mut hasher);
                [placed.at.0, placed.at.1, placed.yaw, placed.lift].map(f32::to_bits).hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// **How the surface drew**: its size and format, the interface scale, and whether a question stood on the picture.
    ///
    /// **`question_open` describes the picture, not the editor** (#471). A turn's own after picture is asked for with the dialog kept out of its frame
    /// ([`Ask::without_the_question`], honoured by `confirm::sync_dialog`), so a question is on the editor but not on the photograph, and the honest
    /// answer for a label source is `false`. A picture asked for while the ledger is not hiding the dialog says `true`, which is what the old field
    /// meant and was the defect: it recorded the question rather than the result.
    fn render(&self, without_the_question: bool) -> Value {
        let surface = self.surface.as_ref().zip(self.images.as_ref()).and_then(|(surface, images)| images.get(&surface.image)).map(|image| {
            json!({
                "width": image.width(),
                "height": image.height(),
                "format": format!("{:?}", image.texture_descriptor.format),
            })
        });
        json!({
            "surface": surface,
            "ui_scale": self.ui_scale.as_ref().map(|scale| scale.0),
            // **A question on the picture**: none, where the picture is a turn's own result and the ledger keeps the Keep / Undo dialog out of its
            // frame (#471). Passed in rather than read off the flag, because the facts are taken **before** the picture is asked for: a `render` that
            // read the flag would describe the frame before the one the readback copies, which is the defect wearing a different hat.
            "question_open": !without_the_question && self.confirm.as_ref().is_some_and(|confirm| confirm.is_open()),
        })
    }

    /// **The facts at the after picture** (#460): the pieces each operation touched, with names and positions, the camera, and the engine's
    /// standing findings — computed from the map as it is *now*, which is when the picture is taken.
    fn facts(&self, touched: &[(String, Vec<String>)], found: Option<&crate::checks::Found>) -> Value {
        let Some(open) = self.open.as_ref() else {
            return json!({"map": null, "note": "no map was open when the after picture was taken"});
        };
        let operations: Vec<Value> = touched
            .iter()
            .map(|(operation_id, ids)| {
                let pieces: Vec<Value> = ids
                    .iter()
                    .map(|id| match open.map.placements.iter().find(|placed| &placed.id == id) {
                        Some(placed) => json!({
                            "id": placed.id,
                            "descriptor": placed.descriptor,
                            "at": [placed.at.0, placed.at.1],
                            "yaw": placed.yaw,
                        }),
                        None => json!({"id": id, "present": false}),
                    })
                    .collect();
                json!({"operation_id": operation_id, "pieces": pieces})
            })
            .collect();
        json!({
            "map": {
                "name": open.map.name,
                "origin": [open.map.origin.0, open.map.origin.1, open.map.origin.2],
                "bounds": [open.map.bounds.0, open.map.bounds.1, open.map.bounds.2],
                "placements": open.map.placements.len(),
            },
            "operations": operations,
            "camera": self.rig.as_ref().map(|rig| json!({
                "focus": [rig.focus.x, rig.focus.y, rig.focus.z],
                "height": rig.height,
                "yaw": rig.yaw,
                "elevation": rig.elevation,
            })),
            "checks": found.map(|found| crate::checks::report(None, found)),
        })
    }

    /// **What the engine's standing findings are** for the open map, once: the facts and the engine's answers are both read from them.
    fn found(&self) -> Option<crate::checks::Found> {
        Some(crate::checks::find_in(self.project.as_ref()?, self.open.as_ref()?))
    }

    /// **What the engine can answer of the checks a turn is asked** (DL-03, #462), from the map as it is when the after picture is asked for:
    /// **`floating`** when a piece the turn touched is lifted off where it would rest, **`clipping`** when one overlaps another. `out_of_area`
    /// compares two pictures against a selection and has no engine answer; `blank_frame` is read off the picture itself when it lands.
    fn engine(&self, touched: &[(String, Vec<String>)], found: Option<&crate::checks::Found>) -> Engine {
        let (Some(open), Some(found)) = (self.open.as_ref(), found) else { return Engine::default() };
        let ids: Vec<&str> = touched.iter().flat_map(|(_, ids)| ids.iter().map(String::as_str)).collect();
        let lifted: Vec<String> = open
            .map
            .placements
            .iter()
            .filter(|placed| ids.contains(&placed.id.as_str()) && placed.lift > FLOATING_LIFT_M)
            .map(|placed| format!("{} is lifted {:.2} m off where it would rest", placed.id, placed.lift))
            .collect();
        let floating = EngineAnswer::new(
            !lifted.is_empty(),
            if lifted.is_empty() {
                format!("none of the {} pieces the turn touched is lifted off where it would rest", ids.len())
            } else {
                lifted.join("; ")
            },
        );
        let clashing: Vec<String> = found
            .overlaps
            .iter()
            .filter(|(a, b)| ids.contains(&a.as_str()) || ids.contains(&b.as_str()))
            .map(|(a, b)| format!("{a} overlaps {b}"))
            .collect();
        let clipping = EngineAnswer::new(
            !clashing.is_empty(),
            if clashing.is_empty() { "no piece the turn touched overlaps another".to_owned() } else { clashing.join("; ") },
        );
        Engine { floating: Some(floating), clipping: Some(clipping), out_of_area: None, blank_frame: None }
    }
}

/// **Keep the ledger pointed at its folder and in step with the setting**, every frame.
fn sync_collection(
    settings: Option<Res<crate::settings::EditorSettings>>,
    dir: Option<Res<LabelsDir>>,
    mut ledger: ResMut<TurnLedger>,
) {
    let enabled = settings.is_none_or(|settings| settings.collect_labels);
    // `configure` compares before it changes, but taking the `ResMut` marks the resource changed, so only touch it when something differs.
    let folder = dir.as_deref().map(|d| d.0.as_path());
    let wants_on = enabled && folder.is_some();
    if ledger.on != wants_on || ledger.dir.as_deref() != folder {
        ledger.configure(folder, enabled);
    }
}

/// **Spawn the readbacks for pictures asked for and not yet read**, in the running editor: from `RemoteLast` for a picture asked for as an agent's
/// call arrives (so it is of the frame the person last saw, see the module notes), and from `Update` for the rest. The surface is what the whole
/// application draws into, so a copy of it is what the person sees.
///
/// **What is kept is the map's viewport, never the whole window** (review of #460): the window holds the terminal, whose shell can show a secret,
/// and every panel. The picture is cut to the main camera's viewport, and the terminal pane's rectangle is blacked out of it where the pane
/// covers the viewport. With no viewport nothing is kept and the record says so.
#[allow(clippy::too_many_arguments)]
fn issue_shots(
    mut commands: Commands,
    mut ledger: ResMut<TurnLedger>,
    surface: Option<Res<crate::surface::Surface>>,
    images: Option<Res<Assets<Image>>>,
    cameras: Query<&Camera, With<crate::view::MainCamera>>,
    panes: Query<(&bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform), With<crate::terminal_pane::TerminalPaneRoot>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    settings: Query<(), With<crate::settings_screen::SettingsDialog>>,
    keymap: Query<(), With<crate::keymap_screen::KeymapDialog>>,
    project_config: Query<(), With<crate::project_config::ProjectConfigDialog>>,
    // **The Keep / Undo question** (#471): it stands centred over the viewport by the time a turn's after picture is taken, so it is out of the draw for
    // the frame the readback copies.
    mut kept_off: Option<ResMut<crate::confirm::PictureWithoutTheQuestion>>,
    mut questions: Query<&mut bevy::camera::visibility::InheritedVisibility, With<crate::confirm::QuestionDialog>>,
) {
    if !ledger.asks.iter().any(|ask| !ask.issued) {
        return;
    }
    let Some((surface, image)) = surface.zip(images).and_then(|(surface, images)| {
        let image = images.get(&surface.image)?;
        Some((surface.image.clone(), (image.width(), image.height(), image.texture_descriptor.format)))
    }) else {
        return;
    };
    let (width, height, format) = image;
    // **A result picture holds no question** (#471). A readback copies the frame being finished, so the question's dialog is hidden **here, in the
    // frame whose readback is spawned**: main-world visibility is what the render world extracts, and a hide written later than this frame would be a
    // frame after the picture. `confirm::sync_dialog` draws it again the moment the flag is down, which is the frame's own `Last`.
    let off_the_picture = ledger.asks.iter().any(|ask| !ask.issued && ask.without_the_question);
    if off_the_picture {
        for mut shown in &mut questions {
            *shown = bevy::camera::visibility::InheritedVisibility::HIDDEN;
        }
        if let Some(kept_off) = kept_off.as_mut() {
            // **Remembered, so `render` can say the picture holds no question** and `sync_dialog` knows to draw it again.
            kept_off.asked = true;
        }
    }
    let tickets: Vec<u64> = ledger
        .asks
        .iter_mut()
        .filter(|ask| !ask.issued)
        .map(|ask| {
            ask.issued = true;
            ask.ticket
        })
        .collect();
    // **Only the Map and the World are pictured** (review of #460): the viewport also holds the Files workspace's code editor and the Design page,
    // and Settings, the keymap and the project's configuration stand over whatever is under them. A picture of any of those could hold a secret, so
    // the record says why there is none.
    use crate::workspace::Workspace;
    if workspace.as_deref().is_some_and(|w| !matches!(w, Workspace::Map | Workspace::World)) {
        for ticket in tickets {
            ledger.deliver_shot(ticket, Err(NOT_THE_MAP.to_owned()));
        }
        return;
    }
    if !settings.is_empty() || !keymap.is_empty() || !project_config.is_empty() {
        for ticket in tickets {
            ledger.deliver_shot(ticket, Err(A_DIALOG_IS_OPEN.to_owned()));
        }
        return;
    }
    // **The camera's own viewport**, not `physical_viewport_rect`, which answers the whole target when the camera has none.
    let Some(viewport) = cameras.iter().next().and_then(|camera| camera.viewport.as_ref()) else {
        for ticket in tickets {
            ledger.deliver_shot(ticket, Err(NO_VIEWPORT.to_owned()));
        }
        return;
    };
    let crop = [viewport.physical_position.x, viewport.physical_position.y, viewport.physical_size.x, viewport.physical_size.y];
    let redact: Vec<[u32; 4]> = panes
        .iter()
        .map(|(node, at)| {
            let size = node.size();
            let top_left = at.translation - size / 2.0;
            [top_left.x.max(0.0) as u32, top_left.y.max(0.0) as u32, size.x.ceil() as u32, size.y.ceil() as u32]
        })
        .collect();
    for ticket in tickets {
        let redact = redact.clone();
        commands.spawn(ReadbackOnce::texture(surface.clone())).observe(
            move |ready: On<ReadbackComplete>, mut ledger: ResMut<TurnLedger>, mut commands: Commands| {
                commands.entity(ready.entity).despawn();
                let picture = rgba_of(&ready.data, width, height, format, crop, &redact);
                ledger.deliver_shot(ticket, picture);
            },
        );
    }
}

/// Why no picture was kept when the map camera has no viewport of its own to cut the picture to.
const NO_VIEWPORT: &str = "the map camera has no viewport of its own, and the whole window would hold the terminal and the panels, so no picture was kept";

/// Why no picture was kept on a workspace other than the Map or the World.
const NOT_THE_MAP: &str = "the editor was not on the Map or the World, where the viewport holds only the map, so no picture was kept";

/// Why no picture was kept with Settings, the keymap or the project's configuration open.
const A_DIALOG_IS_OPEN: &str = "Settings, the keymap or the project's configuration was open over the viewport, so no picture was kept";

/// **The readback's bytes as the RGBA picture of `crop`** (`[x, y, width, height]` in surface pixels), with each `redact` rectangle blacked out.
///
/// **A readback's rows are padded to 256 bytes** (`gpu_readback.rs`: `get_aligned_size`), which for a surface whose width is not a multiple of 64
/// (1440, 1512) is not its width times four. The padding is read as padding, whichever the buffer is, and an unpadded buffer is read as it is.
pub fn rgba_of(
    data: &[u8],
    width: u32,
    height: u32,
    format: bevy::render::render_resource::TextureFormat,
    crop: [u32; 4],
    redact: &[[u32; 4]],
) -> Result<ShotImage, String> {
    use bevy::render::render_resource::TextureFormat;
    let row = width as usize * 4;
    let padded = row.next_multiple_of(256);
    let stride = if data.len() == padded * height as usize {
        padded
    } else if data.len() == row * height as usize {
        row
    } else {
        return Err(format!("the readback held {} bytes where a {width} x {height} surface holds {} (or {} with its rows padded)", data.len(), row * height as usize, padded * height as usize));
    };
    let [cx, cy, cw, ch] = crop;
    if cw == 0 || ch == 0 || cx.checked_add(cw).is_none_or(|end| end > width) || cy.checked_add(ch).is_none_or(|end| end > height) {
        return Err(format!("the viewport {cw} x {ch} at ({cx}, {cy}) is not inside the {width} x {height} surface"));
    }
    let mut rgba = Vec::with_capacity(cw as usize * ch as usize * 4);
    for y in cy..cy + ch {
        let start = y as usize * stride + cx as usize * 4;
        rgba.extend_from_slice(&data[start..start + cw as usize * 4]);
    }
    match format {
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|px| px.swap(0, 2)),
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => {}
        other => return Err(format!("the surface is {other:?}, which the ledger does not read")),
    }
    for &[rx, ry, rw, rh] in redact {
        let (x0, y0) = (rx.max(cx), ry.max(cy));
        let (x1, y1) = (rx.saturating_add(rw).min(cx + cw), ry.saturating_add(rh).min(cy + ch));
        for y in y0..y1.max(y0) {
            for x in x0..x1.max(x0) {
                let at = ((y - cy) * cw + (x - cx)) as usize * 4;
                rgba[at..at + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
    }
    Ok(ShotImage { width: cw, height: ch, rgba })
}

/// **The sentence under the "Learn from my use" row** (#460): what the ledger holds now against its budget, or why it holds nothing. `None`
/// is a ledger the editor does not have (a build without the plugin).
pub fn collection_sentence(ledger: Option<&TurnLedger>) -> String {
    let Some(ledger) = ledger else { return "No turn ledger in this editor.".to_owned() };
    if let Some(why) = ledger.stopped() {
        return format!("Collection has stopped: {why}.");
    }
    let Some((usage, budget)) = ledger.usage() else { return "Not collecting: no data folder is named.".to_owned() };
    let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1_000_000.0);
    let off = if ledger.collecting() { "" } else { "Collection is off. " };
    format!(
        "{off}{} turn{} kept, {} of {} used.",
        usage.turns,
        if usage.turns == 1 { "" } else { "s" },
        megabytes(usage.bytes),
        megabytes(budget),
    )
}

/// **Whether a picture is one flat colour**: every pixel is the first one. The engine's answer to `blank_frame`.
fn is_flat(image: &ShotImage) -> bool {
    let mut pixels = image.rgba.as_chunks::<4>().0.iter();
    pixels.next().is_none_or(|first| pixels.all(|pixel| pixel == first))
}

/// **A picture as a PNG.**
fn encode_png(image: &ShotImage) -> Result<Vec<u8>, String> {
    let rgba = image::RgbaImage::from_raw(image.width, image.height, image.rgba.clone())
        .ok_or_else(|| format!("{} bytes are not a {} x {} picture", image.rgba.len(), image.width, image.height))?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba).write_to(&mut png, image::ImageFormat::Png).map_err(|e| format!("the picture did not encode: {e}"))?;
    Ok(png.into_inner())
}

/// **Take each waiting hand-back one frame closer to its record**: wait for the view to settle, ask for the after picture, and write the line when
/// both pictures are in.
pub fn advance_turns(mut ledger: ResMut<TurnLedger>, sight: Sight) {
    if !ledger.on {
        return;
    }
    // A frame passes for every picture asked for; this is also what turns a picture that never lands into a reason.
    if !ledger.asks.is_empty() {
        ledger.age_asks();
    }
    if ledger.finishing.is_empty() {
        return;
    }
    let signature = sight.signature();
    let at_rest = sight.at_rest();
    let waiting = std::mem::take(&mut ledger.finishing);
    let mut still = Vec::with_capacity(waiting.len());
    for mut draft in waiting {
        draft.waited += 1;
        ledger.settle_slot(&mut draft.before);
        // **The view is still being waited on**: nothing has been asked for yet.
        if draft.after.is_none() {
            if at_rest && draft.last_signature == Some(signature) {
                draft.stable += 1;
            } else {
                draft.stable = 0;
            }
            draft.last_signature = Some(signature);
            if draft.stable >= SETTLE_FRAMES {
                let found = sight.found();
                draft.facts = Some(sight.facts(&draft.touched, found.as_ref()));
                draft.engine = sight.engine(&draft.touched, found.as_ref());
                // **A turn's result holds no question** (#471): the dialog is kept out of the frame this record's picture copies.
                draft.render = sight.render(true);
                // **The after picture is the turn's result, and the Keep / Undo question stands over it** (#471).
                draft.after = Some(Slot::Asked(ledger.request_shot(true)));
            } else if draft.waited >= SETTLE_GIVE_UP_FRAMES {
                let found = sight.found();
                draft.facts = Some(sight.facts(&draft.touched, found.as_ref()));
                draft.engine = sight.engine(&draft.touched, found.as_ref());
                // No picture was taken, and the same rule holds: what a question on the screen would have been is not this record's business.
                draft.render = sight.render(true);
                draft.after = Some(Slot::Settled(Shot::missing(format!(
                    "the view did not settle within {SETTLE_GIVE_UP_FRAMES} frames, so no after picture was taken"
                ))));
            }
        }
        if let Some(after) = draft.after.as_mut() {
            ledger.settle_slot(after);
        }
        for (_, slot) in &mut draft.frames {
            ledger.settle_slot(slot);
        }
        let framed = draft.frames.iter().all(|(_, slot)| matches!(slot, Slot::Settled(_)));
        if framed && matches!(draft.before, Slot::Settled(_)) && matches!(draft.after, Some(Slot::Settled(_))) {
            ledger.write(draft);
        } else {
            still.push(draft);
        }
    }
    // Whatever was handed back while this ran (nothing today) stays behind what was already waiting.
    still.append(&mut ledger.finishing);
    ledger.finishing = still;
}

/// **Say what the ledger has to say**, on the status line: collection stopped for the disk budget, or a record could not be written.
fn say_problems(mut ledger: ResMut<TurnLedger>, state: Option<ResMut<crate::editor::EditorState>>) {
    if ledger.problems.is_empty() {
        return;
    }
    let problems = std::mem::take(&mut ledger.problems);
    if let Some(mut state) = state {
        for why in problems {
            state.status.problem(why);
        }
    }
}

/// **The ledger's one plugin**, in the editor's shared list (`harness::add_editor_plugins`), so a headless test runs the same systems the binary does.
pub struct TurnLedgerPlugin;

impl Plugin for TurnLedgerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TurnLedger>()
            .add_systems(
                Update,
                (sync_collection, watch_the_camera, issue_shots, advance_turns, watch_revisions, say_problems)
                    .chain()
                    // **After the settings are read this frame**, so a person who just turned collection off is not collected from for one more frame.
                    .after(crate::settings::sync_settings),
            )
            // **At the end of the frame an agent's call is answered in**, after the bridge has run it, so a before picture asked for by the
            // first write is read back in the same frame and before that write is drawn. The schedule only runs where the bridge is built.
            .add_systems(bevy::remote::RemoteLast, issue_shots.after(bevy::remote::RemoteSystems::ProcessRequests));
    }
}
