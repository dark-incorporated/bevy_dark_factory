//! **Label suggestions** — the state between "photographed" and "a human applied it".
//!
//! `label_booth` photographs a subject; this module ships the shots to the decision model
//! (`decide_labels`) and holds the validated [`Suggestion`]s the review UI pre-stages — **for as long
//! as the process lives and no longer**. Nothing here writes a descriptor: applying a suggestion is
//! the review UI's verb, through the Tiles tab's own mutator idiom and commit door.
//!
//! Async shape: the booth's `ShotsReady` message → one `AsyncComputeTaskPool` task per item
//! (PNG-encode → fingerprint → one `choice`/`noul` request per `MAX_QUESTIONS` tokens) → a frame
//! system polls the task and lands the result — with the [`crate::tiles::EditTarget`] stale
//! guards, because the selection can move, a rescan can drop a candidate, and a re-import can
//! reuse an id while a request is in flight. A result whose target no longer matches is dropped
//! with a status note, never written to whatever is focused instead.
//!
//! # No proposal survives the process, deliberately
//!
//! There was a cache under the project's `target/` that warmed [`Suggestions`] back full on
//! `OnEnter(Editor)`, and it outlived the reason for it. A proposal now applies **on arrival**
//! (`tiles::apply_what_arrives`), so its life is under one frame and the file could only ever hold
//! the answers staged while a batch was HELD — and `LabelQueue::paused` has no serde, so the next
//! boot came up unpaused and applied every one of them, one per frame, each with a full library
//! clone, an atomic write and an undo snapshot, for a batch the author had deliberately stopped.
//!
//! Keeping it would have meant persisting the pause too: a second persistence path *and* a second
//! gate on the pump, for one feature. So the cache is gone and there is one path — a proposal
//! applies when it lands. Noted while removing it, and deliberately not acted on here:
//! [`Entry::fingerprint`] was the cache's staleness key and now has no reader left.
//!
//! The one file this module still writes is the vocabulary-token review list
//! ([`PROPOSALS_PATH`]): a record for a person to read, which nothing in the editor loads back.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use crate::label_booth::{ShotRig, ShotsReady};
use crate::project::Project;
use crate::tiles::EditTarget;
use crate::label_suggestion::{LabelFailure, PromptCtx, Provenance, Suggestion};
use crate::decide_labels::{DEFAULT_THRESHOLD, label_with_decisions};
use crate::decision_model::{Decisions, Source};
use crate::words::{Word, Words, WordsAppExt as _};

/// **The words the labeller's status lines say** (`src/words/labels.yaml`, HC-32, #799): each is a sentence on the status band, with its figures filled in.
const NOTHING_FOCUSED: Word = Word("labels.nothing_focused");
const PROPOSED: Word = Word("labels.proposed(name)");
const NOTHING_TO_LABEL: Word = Word("labels.nothing_to_label");
const READYING: Word = Word("labels.readying(waited,total)");
const WARM: Word = Word("labels.warm(waited,total)");
const LABELING: Word = Word("labels.labeling(done,total,name,hold,abandon)");
const SENTINEL_MISSING: Word = Word("labels.sentinel_missing(name)");
const ARRIVED_STALE: Word = Word("labels.arrived_stale(name)");
const BATCH_STOPPED: Word = Word("labels.batch_stopped(done,total,dropped,why)");
const LABELING_FAILED: Word = Word("labels.labeling_failed(name,why)");
const NOT_STARTED: Word = Word("labels.not_started(why,total,dropped)");
const NOT_PHOTOGRAPHABLE: Word = Word("labels.not_photographable(name)");
const RELABEL_TITLE: Word = Word("labels.relabel_title");
const RELABEL_BODY: Word = Word("labels.relabel_body(judged,scope)");
const RELABEL_ALL: Word = Word("labels.relabel_all(count)");
const RELABEL_ONLY: Word = Word("labels.relabel_only(count)");

/// Every word the labeller names from Rust, for the load that refuses a words file missing one.
const WORDS: [Word; 16] = [
    NOTHING_FOCUSED, PROPOSED, NOTHING_TO_LABEL, READYING, WARM, LABELING, SENTINEL_MISSING, ARRIVED_STALE, BATCH_STOPPED, LABELING_FAILED, NOT_STARTED, NOT_PHOTOGRAPHABLE,
    RELABEL_TITLE, RELABEL_BODY, RELABEL_ALL, RELABEL_ONLY,
];

/// The suggestion key for a target — id for library entries, mesh path for candidates, NEVER an
/// index (the thumbs lesson: indices shift under removal and the wrong item inherits the data).
fn key_of(target: &EditTarget) -> String {
    match target {
        EditTarget::Library(id) => format!("library:{id}"),
        EditTarget::Candidate(mesh) => format!("candidate:{mesh}"),
    }
}

/// The short name a status line calls a target.
pub(crate) fn name_of(target: &EditTarget) -> &str {
    match target {
        EditTarget::Library(id) => id,
        EditTarget::Candidate(mesh) => mesh,
    }
}

/// One landed suggestion and the facts that keep it honest.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub suggestion: Suggestion,
    pub provenance: Provenance,
    /// The mesh the shots were of — a re-imported id must not inherit another mesh's labels.
    pub mesh: String,
    /// FNV-1a of the GLB's bytes at request time — a re-export invalidates.
    pub fingerprint: u64,
}

/// Every pending suggestion, keyed by target.
#[derive(Resource, Default)]
pub struct Suggestions {
    entries: BTreeMap<String, Entry>,
}

impl Entry {
    /// A bare entry for tests that care only that a proposal EXISTS — the gate on the Tiles palette
    /// asks nothing about its contents.
    #[cfg(any(test, feature = "debugger"))]
    pub fn for_test(mesh: &str) -> Entry {
        Entry {
            suggestion: Suggestion {
                what: "a thing".to_owned(),
                kind: vec![],
                effects: vec![],
                look: vec![],
                offers_surfaces: vec![],
                mount: None,
                front: None,
                needs_turn: None,
                note: None,
                rooms: vec![],
                group: None,
                confidence: blueprint_model::descriptor::Confidence::Low,
                token_proposals: vec![],
            },
            provenance: Provenance {
                model: "test".to_owned(),
                date: "2026-08-15".to_owned(),
                attempts: 1,
            },
            mesh: mesh.to_owned(),
            fingerprint: 0,
        }
    }
}

impl Suggestions {
    /// Any one pending target — what a batch reaches for when it confirms its own work. The order
    /// is the map's, which is arbitrary and does not matter: every one of them is applied.
    pub fn first_target(&self) -> Option<EditTarget> {
        // The key IS the target, spelled by `key_of`; read it back rather than storing the target
        // twice and letting the two disagree.
        self.entries.keys().next().and_then(|k| {
            k.strip_prefix("library:")
                .map(|id| EditTarget::Library(id.to_owned()))
                .or_else(|| {
                    k.strip_prefix("candidate:")
                        .map(|mesh| EditTarget::Candidate(mesh.to_owned()))
                })
        })
    }

    pub fn get(&self, target: &EditTarget) -> Option<&Entry> {
        self.entries.get(&key_of(target))
    }

    pub fn remove(&mut self, target: &EditTarget) -> Option<Entry> {
        self.entries.remove(&key_of(target))
    }

    pub fn insert(&mut self, target: &EditTarget, entry: Entry) {
        self.entries.insert(key_of(target), entry);
    }

    /// How many proposals await review — the tab badge's number.
    pub fn pending(&self) -> usize {
        self.entries.len()
    }
}

/// **Bumped only when the suggestion set actually changes** (arrival, apply, discard) — the
/// `ThumbGeneration` pattern, because the pollers take [`Suggestions`] as `ResMut` every frame and
/// `resource_changed` on it would repaint the pane continuously.
#[derive(Resource, Default)]
pub struct LabelGeneration(pub u32);

struct InFlight {
    target: EditTarget,
    mesh: String,
    /// **A typed failure, not a sentence.** [`poll_tasks`] decides from this whether the link is
    /// down and whether to stop a running batch, and it used to recover that by searching the text
    /// for `"endpoint is unreachable"` — words spelled in two other places. See
    /// [`LabelFailure`].
    task: Task<Result<(Suggestion, Provenance, u64), LabelFailure>>,
}

/// The requests currently at the model.
#[derive(Resource, Default)]
pub struct LabelTasks(Vec<InFlight>);

impl LabelTasks {
    pub fn in_flight(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn holds(&self, target: &EditTarget) -> bool {
        self.0.iter().any(|f| &f.target == target)
    }
}

pub struct LabelsPlugin;

/// **Which model is answering, and whether anything has actually reached it.**
///
/// Asked for at the keyboard, after the model's name came out of every proposal header: *"maybe add
/// a note on the status bar, `Connected: <MODEL_NAME>`."* Which model is answering is a property of
/// the **connection** — one fact for the session — and printing it once per description was that
/// fact restated on every piece.
///
/// # The word "connected" is only written when something connected
///
/// There is one decision endpoint now, and its preflight ([`crate::decision_model::Source::config`] plus
/// a TCP dial) can only tell *"a socket is open"* — not *"the model is there"*. So it is not read as
/// evidence for the band at all: the link is written from **round trips that really happened**, in
/// `poll_tasks`: an answer makes it [`Link::Live`] and carries the model name off the answer's own
/// provenance, which is the authoritative one; an unreachable-endpoint failure makes it
/// [`Link::Down`]. A gate rejection is about the mesh, not the link, and moves nothing. Until
/// something has been asked, the line names the configured model and claims nothing.
#[derive(Resource, Default)]
pub struct Labeler {
    /// **The project root whose `.env` this state was read for** — so a project with no `.env`
    /// costs one read, not one per frame, and a *different* project costs a fresh one.
    ///
    /// It was a session-wide `read: bool` latch, and that latch outlived the door: nothing actually
    /// resets a resource on a door change (`screen::OWNERSHIP` classifies this one `Project` and
    /// says itself the list changes no behaviour), so opening kit B kept kit A's model — and worse,
    /// kit A's `Link::Live` — on the band: `connected: qwen3-vl` about a project nothing had ever
    /// dialed, which is the exact invented fact this struct's own doc forbids. Keying the latch on
    /// the root makes the reset the comparison.
    read_for: Option<std::path::PathBuf>,
    /// The model named by the config, then by the last answer. `None` means unconfigured.
    pub model: Option<String>,
    pub link: Link,
}

/// What is known about the endpoint, and nothing is assumed.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// Nothing has been asked yet. The line names the model and claims nothing about it.
    #[default]
    Untried,
    /// A request came back. This is the only state that prints `connected`.
    Live,
    /// A request failed to reach the endpoint at all.
    Down,
}

impl Labeler {
    /// An answer arrived — from this model, whatever the config said.
    pub fn answered(&mut self, model: &str) {
        self.link = Link::Live;
        if self.model.as_deref() != Some(model) {
            self.model = Some(model.to_owned());
        }
    }

    /// The endpoint could not be reached.
    pub fn unreachable(&mut self) {
        self.link = Link::Down;
    }

    /// **What the status band says**, as the two halves it is built from: a lead naming the state,
    /// and the model's own name. Empty until the config has been read, so the band does not flicker
    /// a claim on its first frame.
    ///
    /// Split in two so [`paint_labeler`] can ask whether a laid-out `Text` already says this
    /// *without building a `String` to compare against*. That system runs every frame and its write
    /// was already compare-guarded, so the allocation was the last thing happening unconditionally.
    /// Both halves come from here, so the guard and the line cannot answer differently.
    fn parts(&self) -> (&'static str, &str) {
        match (self.read_for.is_some(), self.model.as_deref(), self.link) {
            (false, ..) => ("", ""),
            // **Nothing, when there is no labeler to speak of** (#302): the line is a status, and "not
            // configured" is the state of a feature the person has not asked for. A line that says it
            // on every project, forever, is noise at the foot of the window.
            (true, None, _) => ("", ""),
            (true, Some(m), Link::Untried) => ("labeler: ", model_short(m)),
            (true, Some(m), Link::Live) => ("connected: ", model_short(m)),
            (true, Some(m), Link::Down) => ("unreachable: ", model_short(m)),
        }
    }

    /// **What the status band says** — see `Labeler::parts`.
    pub fn line(&self) -> String {
        let (lead, model) = self.parts();
        format!("{lead}{model}")
    }

    /// Does this laid-out text already say [`Labeler::line`]? Answered without building it: the
    /// lead is a prefix and the model is the whole of the rest, so the lengths settle it.
    fn already_says(&self, text: &str) -> bool {
        let (lead, model) = self.parts();
        text.len() == lead.len() + model.len() && text.starts_with(lead) && text.ends_with(model)
    }
}

/// **Read the configured model once**, and keep the band's line painted.
///
/// The read is lazy rather than an `OnEnter` system because it needs the project's root to find the
/// `.env` beside it, and the project is not there on every frame this could be registered for. One
/// read per **project**: `read_for` latches the root it was read for, whether or not a config was
/// found — and a different root reads again and drops the old project's link evidence with it.
fn paint_labeler(
    mut labeler: ResMut<Labeler>,
    project: Option<Res<Project>>,
    mut lines: Query<(&mut Text, &mut TextColor), With<crate::chrome::LabelerLine>>,
    // **The labeler's ink, from the editor's skin** (UI-02, #210).
    skin: Option<Res<bevy_gooey::GooeySkin>>,
    decisions: Decisions,
) {
    let ink = crate::compose::PanelInk::of(skin.as_deref());
    if let Some(project) = project.as_ref()
        && labeler.read_for.as_deref() != Some(project.root.as_path())
    {
        labeler.read_for = Some(project.root.clone());
        // The model the request will name, if the endpoint config names one. A llama.cpp server has
        // one model and names none, in which case the band says the configured endpoint and claims
        // no model until an answer arrives carrying one.
        labeler.model = decisions.source().config(&project.root).ok().and_then(|config| config.model);
        // Evidence about a round trip belongs to the project the trip was made for.
        labeler.link = Link::Untried;
    }
    let tint = match labeler.link {
        Link::Down => ink.danger,
        _ => ink.quiet,
    };
    for (mut text, mut colour) in &mut lines {
        // **Built only when it is about to be written.** `labeler.line()` was hoisted above this
        // loop, so one `String` was allocated every frame for a value that changes a handful of
        // times a session — while the write itself was already guarded. `already_says` asks the
        // same question off the same `parts`, so there is no second spelling of the line to drift.
        if !labeler.already_says(&text.0) {
            text.0 = labeler.line();
        }
        if colour.0 != tint {
            colour.0 = tint;
        }
    }
}

impl Plugin for LabelsPlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.require_words(&WORDS);
        app.init_resource::<Suggestions>()
            .init_resource::<Labeler>()
            .init_resource::<LabelGeneration>()
            .init_resource::<LabelTasks>()
            .init_resource::<LabelQueue>()
            .add_systems(
                Update,
                ((
                    // **The question answers first and swallows its key**, so `Enter` cannot both
                    // choose an answer and reach the candidate list underneath it.
                    answer_overwrite.in_set(crate::keys::Phase::Act),
                    suggest_labels
                        .in_set(crate::keys::Phase::Act)
                        .after(answer_overwrite),
                    suggest_all
                        .in_set(crate::keys::Phase::Act)
                        .after(answer_overwrite),
                    poll_warm,
                    drive_batch.after(poll_warm),
                    spawn_request,
                    poll_tasks,
                    watch_sentinel,
                    paint_labels_badge.run_if(resource_changed::<LabelGeneration>),
                    paint_labeler,
                ),)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}

/// **What a photo request did, and whether the editor could do it.**
///
/// **A typed answer, and not a bare `String`, because the two are not interchangeable.** The
/// no-mesh branch is a **refusal** — the editor could not photograph a piece that has no mesh — and
/// the crate's rule is that a refusal reaches the toast and the journal, while an answer is one
/// dim receipt row. Returning one `String` made both go to the same slot, and the refusal was
/// erased by the next receipt. The two callers now route by this enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The request went through, or there was nothing to do. One dim row.
    Said(String),
    /// The editor could not do what was asked. The toast and the journal.
    Refused(String),
}

impl Asked {
    /// The line itself, whatever kind of answer it is.
    #[allow(dead_code, reason = "the shape is the point; the accessor is for the next caller")]
    pub fn line(&self) -> &str {
        match self {
            Asked::Said(s) | Asked::Refused(s) => s,
        }
    }
}

/// Queue one target for its photo shoot — the shared tail of the `L` key, the sentinel, and the
/// righting-turn relabel, so there is exactly one way a labeling request begins.
pub(crate) fn request_photos(
    target: EditTarget,
    d: &blueprint_model::descriptor::Descriptor,
    tasks: &LabelTasks,
    rig: &mut ShotRig,
) -> Asked {
    if tasks.holds(&target) {
        return Asked::Said(format!("`{}` is already at the model", name_of(&target)));
    }
    let Some(mesh) = d.mesh.clone() else {
        return Asked::Refused("this piece has no mesh — nothing to photograph".to_owned());
    };
    let scale = d.align.scale.unwrap_or(1.0);
    let said = format!("photographing `{}` for labels...", name_of(&target));
    rig.push_unique(crate::label_booth::ShotJob {
        target,
        mesh,
        scale,
    });
    Asked::Said(said)
}

/// **Everything the labeler holds, dropped at once** — pending suggestions, the batch queue, the
/// booth queue, and in-flight requests (dropping a Bevy task cancels it). One key genuinely clears
/// everything the model has tagged and everything it was about to.
///
/// The line after that used to say the generation bump wrote the now-empty set out to the on-disk
/// cache, so the file cleared with the state. There is no file (see this module's note); the bump's
/// remaining reader is the tab badge, which is all it now needs to reach.
pub(crate) fn clear_all_labels(
    suggestions: &mut Suggestions,
    generation: &mut LabelGeneration,
    queue: &mut LabelQueue,
    tasks: &mut LabelTasks,
    rig: &mut ShotRig,
) -> String {
    let proposals = suggestions.entries.len();
    let queued = queue.queue.len() + rig.clear_queue();
    let in_flight = tasks.0.len();
    suggestions.entries.clear();
    queue.queue.clear();
    queue.total = 0;
    queue.paused = false;
    queue.current = None;
    // Dropping the task cancels it, the same way the in-flight label requests below are cancelled.
    queue.warming = None;
    tasks.0.clear();
    if proposals + queued + in_flight > 0 {
        generation.0 = generation.0.wrapping_add(1);
    }
    crate::ops_labeller::cleared_says(proposals, queued, in_flight)
}

/// `L`: photograph the focused piece and ask the model for labels. **Through `labels_suggest`** (E-002, #129 slice 34), the
/// operation an agent calls: the refusals are loud and name their remedies — an unconfigured endpoint or an empty focus is a
/// status line, never a silent no-op.
pub(crate) fn suggest_labels(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Option<Res<Project>>,
    mut state: ResMut<crate::tiles::ImportState>,
    filters: Res<crate::filter::Filters>,
    mut labeller: Labeller,
) {
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::SuggestLabels) {
        return;
    }
    let Some(project) = project else { return };
    let Some(target) = state.target() else {
        state.status.note(labeller.words.text(NOTHING_FOCUSED).to_owned());
        return;
    };
    labeller.dispatch(
        "labels_suggest",
        serde_json::json!({ "piece": name_of(&target) }),
        &project,
        &mut state,
        &filters,
    );
}

/// **Script driving, the devshot way**: `echo wall_light > labels.request` queues that library
/// entry through the exact production path (booth → model → gate → suggestion → cache);
/// `echo clear > labels.request` runs the clear-all. The mapper is checked by scripts and
/// measured frames (see `devshot.rs`'s module note) and the labeler is no exception — this is
/// the handle a test harness holds, since the capture path cannot run headless.
///
/// **It is not one of the three label operations, and says so** (E-002, #129 slice 34 review): it calls [`request_photos`] and
/// [`clear_all_labels`] directly, so a line in `labels.request` logs nothing, unlike `L` and `Shift+Y`, which dispatch `labels_suggest`
/// and `labels_abandon`. A file in the working directory is a harness's handle and not a front end of the editor: it is no person's
/// key and no agent's call, so there is no second front end for the operation to be the one path of.
#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_sentinel(
    project: Option<Res<Project>>,
    mut state: ResMut<crate::tiles::ImportState>,
    mut suggestions: ResMut<Suggestions>,
    mut generation: ResMut<LabelGeneration>,
    mut queue: ResMut<LabelQueue>,
    mut tasks: ResMut<LabelTasks>,
    mut rig: ResMut<ShotRig>,
    words: Res<Words>,
) {
    const REQUEST: &str = "labels.request";
    if !std::path::Path::new(REQUEST).exists() {
        return;
    }
    let content = std::fs::read_to_string(REQUEST)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let _ = std::fs::remove_file(REQUEST);
    if content == "clear" {
        state.status.note(clear_all_labels(
            &mut suggestions,
            &mut generation,
            &mut queue,
            &mut tasks,
            &mut rig,
        ));
        info!("labels sentinel: {}", state.status.line());
        return;
    }
    let Some(project) = project else { return };
    let Some(d) = project.library.get(&content).cloned() else {
        state.status.problem(words.format(SENTINEL_MISSING, &[("name", &content)]));
        warn!("{}", state.status.line());
        return;
    };
    match request_photos(EditTarget::Library(content), &d, &tasks, &mut rig) {
        Asked::Said(said) => state.status.note(said),
        Asked::Refused(why) => state.status.problem(why),
    }
    info!("labels sentinel: {}", state.status.line());
}

/// A booth job finished: build the prompt from the CURRENT descriptor and send the whole exchange
/// to a task-pool thread. Everything the task needs moves into it — nothing async ever touches
/// ECS state.
pub(crate) fn spawn_request(
    mut ready: MessageReader<ShotsReady>,
    state: Res<crate::tiles::ImportState>,
    project: Option<Res<Project>>,
    mut tasks: ResMut<LabelTasks>,
    decisions: Decisions,
) {
    let Some(project) = project else { return };
    let source = decisions.source();
    for shot in ready.read() {
        // First stale guard: the target must still resolve to the mesh that was photographed.
        let Some(d) = state.placed_at_target(&shot.target, &project) else {
            continue;
        };
        if d.mesh.as_deref() != Some(shot.mesh.as_str()) {
            continue;
        }
        let ctx = prompt_ctx(d, &shot.mesh, &project);
        let vocab = project.vocab.clone();
        let images = shot.images.clone();
        let mesh_abs = project.root.join("assets").join(&shot.mesh);
        let root = project.root.clone();
        let source = source.clone();
        let date = date_today();
        let task = AsyncComputeTaskPool::get().spawn(async move {
            // **Prose becomes `LabelFailure` at this one boundary.** `encode_png` and the mesh read
            // answer with a `String` and the transport answers with a type; `?` folds the prose into
            // `LabelFailure::Refused`, so nothing from outside the transport can be read as the
            // endpoint being down. The turbofish states the error type rather than leaving it to be
            // inferred back out of `InFlight`.
            let bytes = std::fs::read(&mesh_abs)
                .map_err(|e| format!("cannot read {}: {e}", mesh_abs.display()))?;
            let fingerprint = blueprint_model::glb::fnv1a(&bytes);
            let pngs = [encode_png(&images[0])?, encode_png(&images[1])?];
            // **One path.** The model is the person's `decision_model` setting, read once per request, and there is
            // nothing to fall back to: a choice that cannot be asked is a refusal.
            let http = source.transport(&root).map_err(|e| LabelFailure::Refused(e.to_string()))?;
            let (suggestion, provenance) =
                label_with_decisions(&http, &pngs, &vocab, &ctx, DEFAULT_THRESHOLD, date)?;
            Ok::<_, LabelFailure>((suggestion, provenance, fingerprint))
        });
        tasks.0.push(InFlight {
            target: shot.target.clone(),
            mesh: shot.mesh.clone(),
            task,
        });
    }
}

/// What a finished request lands into: the in-flight tasks, the answers, and the generation that
/// says whether an answer is still wanted. Written together, so one parameter names the set.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Landing<'w> {
    tasks: ResMut<'w, LabelTasks>,
    suggestions: ResMut<'w, Suggestions>,
    generation: ResMut<'w, LabelGeneration>,
}

/// Land finished requests — behind the stale guards, because minutes may have passed.
pub(crate) fn poll_tasks(
    landing: Landing,
    mut state: ResMut<crate::tiles::ImportState>,
    project: Option<Res<Project>>,
    // A walk that has lost its endpoint is stopped rather than burned through — see the `Err` arm.
    mut queue: ResMut<LabelQueue>,
    mut rig: ResMut<crate::label_booth::ShotRig>,
    // **The only place the link is written**, because it is the only place a round trip is known to
    // have happened. See [`Labeler`].
    mut labeler: ResMut<Labeler>,
    words: Res<Words>,
) {
    let Landing { mut tasks, mut suggestions, mut generation } = landing;
    let Some(project) = project else { return };
    let mut finished = Vec::new();
    for (i, inflight) in tasks.0.iter_mut().enumerate() {
        let Some(result) = bevy::tasks::futures::check_ready(&mut inflight.task) else {
            continue;
        };
        finished.push(i);
        let name = name_of(&inflight.target).to_owned();
        match result {
            Ok((suggestion, provenance, fingerprint)) => {
                // The endpoint answered, and the answer names the model that answered — which beats
                // the config, since a `.env` edited mid-session would otherwise leave the band
                // naming a model nothing has spoken to.
                labeler.answered(&provenance.model);
                // Second stale guard: the target must STILL resolve to the same mesh.
                let still = state
                    .placed_at_target(&inflight.target, &project)
                    .is_some_and(|d| d.mesh.as_deref() == Some(inflight.mesh.as_str()));
                if !still {
                    state.status.problem(words.format(ARRIVED_STALE, &[("name", &name)]));
                    continue;
                }
                let entry = Entry {
                    suggestion,
                    provenance,
                    mesh: inflight.mesh.clone(),
                    fingerprint,
                };
                // Flagged vocabulary ideas go on record at arrival — the idea outlives the
                // instance even if this suggestion is later discarded.
                record_proposals(&project.root, &entry, &name);
                suggestions.insert(&inflight.target, entry);
                generation.0 = generation.0.wrapping_add(1);
                // No key to press: a label applies on arrival (`tiles::apply_what_arrives`), and a
                // paused batch's staged answers go with `Shift+Y` or resume with it. This line once
                // advised `U applies, Y discards` — two keys this editor no longer binds.
                state.status.note(words.format(PROPOSED, &[("name", &name)]));
            }
            // The gate's rejection text (axis + legal tokens) or the transport's complaint,
            // verbatim — the author decides what to do with it.
            Err(e) => {
                // **An endpoint that has gone away stops the walk.** One mesh failing is that
                // mesh's news; the transport being down is the whole batch's, and reporting it once
                // per queued mesh — 778 times, measured — buries the one line that says what to do.
                //
                // Only the transport aborts. A rejection from the gate is about THIS mesh and the
                // walk carries on to the next, which is the whole point of a batch.
                //
                // **Asked of the value, not of the sentence.** This was
                // `e.contains("endpoint is unreachable")`, against words built in other places, so
                // the abort worked only while every copy of one string agreed, and a reword would
                // have returned the batch to discovering a dead endpoint one mesh at a time. Asked
                // once, here, about the LINK, which is true whether or not a batch is running.
                let down = e.is_unreachable();
                if down {
                    labeler.unreachable();
                }
                if down && queue.running() {
                    let (done, total) = queue.progress();
                    queue.queue.clear();
                    queue.total = 0;
                    let dropped = rig.clear_queue();
                    state.status.problem(words.format(
                        BATCH_STOPPED,
                        &[("done", &done.to_string()), ("total", &total.to_string()), ("dropped", &dropped.to_string()), ("why", &e.to_string())],
                    ));
                } else {
                    state.status.problem(words.format(LABELING_FAILED, &[("name", &name), ("why", &e.to_string())]));
                }
            }
        }
    }
    for i in finished.into_iter().rev() {
        tasks.0.remove(i);
    }
}

/// `YYYY-MM-DD` (UTC) now — the adopt stamp's own date recipe.
pub(crate) fn date_today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    blueprint_model::rig_check::civil_date_utc(secs)
}

/// The booth's raw RGBA readback as PNG bytes — runs on the task thread, not in a frame.
pub(crate) fn encode_png(image: &Image) -> Result<Vec<u8>, String> {
    let dynamic = image
        .clone()
        .try_into_dynamic()
        .map_err(|e| format!("the capture cannot become an image: {e:?}"))?;
    let mut out = std::io::Cursor::new(Vec::new());
    dynamic
        .to_rgb8()
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encoding failed: {e}"))?;
    Ok(out.into_inner())
}

/// Everything the prompt says about the subject, off the CURRENT descriptor plus the library's
/// in-use room/group names (so the model converges on existing free text instead of coining
/// synonyms).
pub(crate) fn prompt_ctx(
    d: &blueprint_model::descriptor::Descriptor,
    mesh: &str,
    project: &Project,
) -> PromptCtx {
    let mut rooms_in_use: Vec<String> = Vec::new();
    let mut groups_in_use: Vec<String> = Vec::new();
    for other in &project.measured.descriptors {
        for r in &other.placement.rooms {
            if !rooms_in_use.contains(r) {
                rooms_in_use.push(r.clone());
            }
        }
        if let Some(g) = &other.placement.group
            && !groups_in_use.contains(g)
        {
            groups_in_use.push(g.clone());
        }
    }
    rooms_in_use.sort();
    groups_in_use.sort();
    PromptCtx {
        id: d.id.clone(),
        mesh: mesh.to_owned(),
        footprint: blueprint_model::descriptor::placed_footprint(d),
        height: d.extent.height,
        mount_now: blueprint_model::descriptor::mount_label(d.mount.as_ref()),
        kind_now: d.kind.clone(),
        effects_now: d.effects.clone(),
        look_now: d.look.clone(),
        offers_now: d.offers.surfaces.clone(),
        note_now: d.note.clone(),
        rooms_in_use,
        groups_in_use,
        // **Measured, not seen.** `derive_front` reads the vertex buffer, which is the only thing
        // that can settle symmetry; two three-quarter renders cannot. An unreadable mesh is honestly
        // `None` — the prompt then says so and leaves the judgement to the images, rather than
        // asserting a front nobody measured.
        front_measured: project
            .root
            .join("assets")
            .join(mesh)
            .pipe_open()
            .and_then(|g| g.derive_front().ok()),
    }
}

/// A tiny read-and-measure step, named so the expression above reads as one thought.
trait OpenGlb {
    fn pipe_open(&self) -> Option<blueprint_model::glb::Glb>;
}

impl OpenGlb for std::path::PathBuf {
    fn pipe_open(&self) -> Option<blueprint_model::glb::Glb> {
        blueprint_model::glb::Glb::open(self).ok()
    }
}

// ── the token-proposals review file ──────────────────────────────────────────────────────────────

/// Where flagged vocabulary ideas wait for a human. Under `slop/` because that is dev-time prose
/// territory — **nothing loads this file**, which is the whole point: the LLM never touches
/// `vocab.yaml`, and adopting a token is a person's two-file edit.
pub const PROPOSALS_PATH: &str = "slop/llm/vocab_proposals.yaml";

/// A `readme` FIELD rather than a comment, because comments do not survive re-serialization.
const PROPOSALS_README: &str = "PROPOSALS ONLY - nothing loads this file. Adopting a token is a \
    human edit: append a row to assets/blueprint/vocab.yaml (append-only; bits come from position), \
    and for a `surfaces` token ALSO add the row to \
    crates/blueprint_model/src/placement/surfaces.rs SURFACE_CLASSES.";

#[derive(serde::Serialize, serde::Deserialize)]
struct ProposalsFile {
    readme: String,
    proposals: Vec<ProposalRow>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ProposalRow {
    axis: String,
    token: String,
    why: String,
    first_seen: String,
    model: String,
    /// Which assets wanted it — grows on repeat sightings, which is itself the signal a human
    /// reads: a token five assets asked for is a different proposal than a one-off.
    assets: Vec<String>,
}

/// Merge new proposals into the file's text, deduplicated by `(axis, token)`. Pure over strings so
/// the whole policy is testable; `existing` is `None` for a first write. An existing file that no
/// longer parses is refused — overwriting a hand-annotated review file would destroy exactly the
/// notes it exists to collect.
fn merge_proposals(
    existing: Option<&str>,
    incoming: &[crate::label_suggestion::TokenProposal],
    asset: &str,
    model: &str,
    date: &str,
) -> Result<Option<String>, String> {
    if incoming.is_empty() {
        return Ok(None);
    }
    let mut file = match existing {
        Some(text) => blueprint_model::yaml::from_str::<ProposalsFile>(text, PROPOSALS_PATH)
            .map_err(|p| format!("{PROPOSALS_PATH} no longer parses ({}); not overwriting it", p.line()))?,
        None => ProposalsFile {
            readme: PROPOSALS_README.to_owned(),
            proposals: Vec::new(),
        },
    };
    let mut changed = false;
    for p in incoming {
        match file
            .proposals
            .iter_mut()
            .find(|row| row.axis == p.axis && row.token == p.token)
        {
            Some(row) => {
                if !row.assets.iter().any(|a| a == asset) {
                    row.assets.push(asset.to_owned());
                    changed = true;
                }
            }
            None => {
                file.proposals.push(ProposalRow {
                    axis: p.axis.clone(),
                    token: p.token.clone(),
                    why: p.why.clone(),
                    first_seen: date.to_owned(),
                    model: model.to_owned(),
                    assets: vec![asset.to_owned()],
                });
                changed = true;
            }
        }
    }
    if !changed {
        return Ok(None);
    }
    let text = blueprint_model::yaml::to_string(&file).map_err(|p| format!("cannot serialize {PROPOSALS_PATH}: {}", p.line()))?;
    Ok(Some(text))
}

/// Write a suggestion's flagged tokens into the review file — called at arrival, so a proposal is
/// on record even if the suggestion itself is later discarded (the idea outlives the instance).
fn record_proposals(root: &std::path::Path, entry: &Entry, asset: &str) {
    let path = root.join(PROPOSALS_PATH);
    let existing = std::fs::read_to_string(&path).ok();
    match merge_proposals(
        existing.as_deref(),
        &entry.suggestion.token_proposals,
        asset,
        &entry.provenance.model,
        &entry.provenance.date,
    ) {
        Ok(None) => {}
        Ok(Some(text)) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = blueprint_model::save::save_atomic(&path, &text) {
                warn!("could not write {PROPOSALS_PATH}: {e}");
            }
        }
        Err(e) => warn!("{e}"),
    }
}

// ── the batch ────────────────────────────────────────────────────────────────────────────────────

/// **What `Shift+L` found in scope, waiting on an answer.** See `LabelQueue::ask`.
#[derive(Clone, Debug, PartialEq)]
pub struct Overwrite {
    /// Pieces with no judgement at all — what `Esc` walks.
    pub unjudged: Vec<EditTarget>,
    /// Every piece in scope, judged or not — what `Enter` walks.
    pub all: Vec<EditTarget>,
}

/// The walk `Shift+L` runs: targets still to photograph, and how big the walk was when it
/// started — the progress line's denominator.
#[derive(Resource, Default)]
pub struct LabelQueue {
    queue: std::collections::VecDeque<EditTarget>,
    total: usize,
    /// **What is being photographed and asked about right now**, for the panel. The status line
    /// carried this and nothing else did, so it was gone the moment anything else wrote a note.
    current: Option<String>,
    /// **The question `Shift+L` asks when the scope already holds judged pieces.**
    ///
    /// `Enter` re-labels everything in scope; `Esc` takes only the unjudged. Asked for at the
    /// keyboard, 2026-08-16 — *"there should be a Shift+L prompt that asks if we want to overwrite
    /// existing labels, then it should do all meshes."* No question is raised when nothing in scope
    /// is judged, because there is nothing to overwrite and a prompt with one real answer is noise.
    pub(crate) ask: Option<Overwrite>,
    /// **Held, not abandoned.** A walk of several hundred meshes is minutes of photography and
    /// inference, and stopping it to look at something must not mean doing that work twice.
    /// Asked for at the keyboard, 2026-08-15: *"there should be a way to pause... we don't want to
    /// undo what was already labeled."* Nothing already proposed is touched either way — pausing
    /// stops the pump, and that is all it does.
    paused: bool,
    /// **The model being loaded, before the walk starts asking it anything.**
    ///
    /// `Some` from the moment a batch is armed until [`warm`] answers. [`drive_batch`] will not pump
    /// while it is set, so the queue stands full and still — see [`poll_warm`].
    warming: Option<Warming>,
}

/// A warm-up request in flight, and when it started — the elapsed seconds are the whole point of
/// showing it, since the wait is minutes and a status line that does not count looks like a hang.
struct Warming {
    task: Task<Result<(), LabelFailure>>,
    since: f64,
    /// The last whole second already reported, so the count is written once a second rather than
    /// once a frame — `status.note` is read by a change-detected painter, and sixty identical
    /// writes a second is the thing `chrome.rs`'s guards exist to stop.
    said: u64,
}

/// **Arm a batch.** The one place a walk begins, because there are two ways in — `Shift+L` on a
/// scope with nothing judged, and `Enter`/`Esc` answering the overwrite question — and they had
/// the same four assignments written twice. The warm-up is why that mattered: added to one tail
/// only, half the batches would still pay the model load inside mesh 1.
///
/// **And it is the batch's preflight.** A warm-up that fails takes the batch with it before a single
/// mesh is photographed, which is the cheapest place to learn the endpoint is down: the failure
/// would otherwise be discovered by the first request, after a photo shoot, and reported once per
/// queued mesh.
fn arm_batch(queue: &mut LabelQueue, targets: Vec<EditTarget>, root: &std::path::Path, now: f64, source: Source) {
    queue.total = targets.len();
    queue.queue = targets.into_iter().collect();
    queue.paused = false;
    let root = root.to_path_buf();
    queue.warming = Some(Warming {
        task: AsyncComputeTaskPool::get().spawn(async move {
            let http = source.transport(&root).map_err(|e| LabelFailure::Refused(e.to_string()))?;
            crate::decide_labels::warm(&http)
        }),
        since: now,
        said: 0,
    });
}

impl LabelQueue {
    pub fn running(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Held mid-walk, with work still queued.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The subject in hand, if any.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.total - self.queue.len(), self.total)
    }
}

/// Does this descriptor still need judgement? The batch's membership test: any judgement axis
/// empty, or no description. (Mount is deliberately not in the test — `unset` is common on
/// candidates and the per-item `L` covers it.)
pub(crate) fn needs_labels(d: &blueprint_model::descriptor::Descriptor) -> bool {
    d.kind.is_empty() && d.effects.is_empty() && d.look.is_empty() && d.note.is_none()
}

/// **Judged well enough to build a tile from** — a different question, and it took a contradiction
/// to notice.
///
/// This and [`needs_labels`] were one predicate on purpose: *"what the labeler still owes you"* and
/// *"what you cannot build with yet"* were held to be the same fact so they could not drift. They
/// are not the same fact, and the day that showed it was 2026-08-16, from two directions at once:
///
/// - The batch's side: an empty `effects` is the **correct** answer for most props — the labeller asks
///   the model so in as many words — yet it counted as owing an answer, so every judged crate was
///   re-photographed for ever. Asked for at the keyboard: *"if anything is marked, then it shouldn't
///   be relabeled."*
/// - The palette's side: a mesh carrying only a `kind` has been judged in that sense and is still
///   nothing you can compose with — no description, nothing saying how it sits.
///
/// So: **any mark means judged** (stop asking), and **a name and a description mean usable** (start
/// offering). `effects` is deliberately absent from this one, for the reason above — requiring it
/// would keep every crate and barrel out of the palette permanently.
pub(crate) fn judged_enough_to_build_with(d: &blueprint_model::descriptor::Descriptor) -> bool {
    !d.kind.is_empty() && d.note.is_some()
}

/// **The labeller's resources, as one parameter** (E-002, #129 slice 34): what the three label operations read and what the
/// front end changes to carry their answers out. Every field is an `Option`, because a world without the labeller (and the
/// bridge, which runs in any editor) must skip a request and not panic its system.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Labeller<'w> {
    suggestions: Option<ResMut<'w, Suggestions>>,
    generation: Option<ResMut<'w, LabelGeneration>>,
    queue: Option<ResMut<'w, LabelQueue>>,
    tasks: Option<ResMut<'w, LabelTasks>>,
    rig: Option<ResMut<'w, ShotRig>>,
    /// The question `labels_walk` raises when some pieces in scope are labelled already, and the one the bridge reads to know a
    /// question is up.
    pub(crate) confirm: Option<ResMut<'w, crate::confirm::Confirm>>,
    /// For `arm_batch`, which stamps the warm-up's start so the wait can count itself.
    time: Option<Res<'w, Time>>,
    /// Which model a batch's warm-up asks (`arm_batch`) and whether a walk may start (`cursor`).
    decisions: Decisions<'w>,
    /// The words of the status lines `take` says.
    words: Res<'w, Words>,
}

/// **The pieces a walk would take**, gathered by the front end beside the counts the operation reads: the set that has no
/// judgement yet, and every piece in scope. The answer names which of them to walk.
pub(crate) struct Gathered {
    targets: Vec<EditTarget>,
    everything: Vec<EditTarget>,
}

impl Labeller<'_> {
    /// Whether the overwrite question is on screen.
    fn asking(&self) -> bool {
        self.queue.as_deref().is_some_and(|q| q.ask.is_some())
    }

    /// **The proposals waiting on a human**, which decide what a tile can be composed from (the shelf's walk reads them).
    pub(crate) fn suggestions(&self) -> Option<&Suggestions> {
        self.suggestions.as_deref()
    }

    /// **The labeller as the operations read it**, and the pieces a walk would take. `probe` asks whether the endpoint is
    /// reachable (a walk wants to know; a single piece's request lets the request judge it). `None` in a world without the
    /// labeller.
    pub(crate) fn cursor(
        &self,
        probe: bool,
        project: &Project,
        state: &crate::tiles::ImportState,
        filters: &crate::filter::Filters,
    ) -> Option<(crate::ops_view::LabelsCursor, Gathered)> {
        let (suggestions, tasks, queue, rig) =
            (self.suggestions.as_deref()?, self.tasks.as_deref()?, self.queue.as_deref()?, self.rig.as_deref()?);
        // **The batch is scoped by the filter box** — the same predicate, on the same keys, that the list beside it is drawn
        // with (`d.id` for a library row, `c.mesh` for a candidate).
        //
        // Asked for at the keyboard, 2026-08-15: *"scope it to just the ozea meshes."* With the kit cleared, an unscoped walk
        // is all 778 meshes in `assets/` — characters, the prototype kit, barrels — against one GPU slot that serialises. A
        // dedicated "which pack" control would be a second way to say what the filter already says, so `F`, type `ozea`,
        // `Shift+L` is the whole feature, and it narrows to anything else the same way.
        let pane = crate::filter::Pane::Candidates;
        let scope = filters.text(pane).to_owned();
        let mut targets: Vec<EditTarget> = Vec::new();
        let mut everything: Vec<EditTarget> = Vec::new();
        for d in &project.measured.descriptors {
            // **The exclusion applies to what is already imported too.** It was checked for candidates and not for library
            // rows, so a piece imported before its pack was excluded kept costing a GPU slot on every walk — the one thing
            // `exclude` exists to stop.
            let excluded = d.mesh.as_deref().is_some_and(|m| project.policy.excludes(m));
            if excluded || d.mesh.is_none() || !filters.keeps(pane, &d.id) {
                continue;
            }
            everything.push(EditTarget::Library(d.id.clone()));
            if needs_labels(d) {
                targets.push(EditTarget::Library(d.id.clone()));
            }
        }
        // **A mesh this kit excludes is not a target.** The batch spent its tenth call of 778 describing
        // `characters/cipher_field` — a character rig that could not be a tile under any circumstances — and each call is a GPU
        // slot that serialises. See `Policy::exclude`.
        for c in &state.candidates {
            if c.blocked() || project.policy.excludes(&c.mesh) || !filters.keeps(pane, &c.mesh) {
                continue;
            }
            everything.push(EditTarget::Candidate(c.mesh.clone()));
            if needs_labels(&c.proposed) {
                targets.push(EditTarget::Candidate(c.mesh.clone()));
            }
        }
        // A piece holding a staged proposal or at the model is out of both: re-photographing it would throw away an answer
        // nobody has looked at.
        let free = |t: &EditTarget| suggestions.get(t).is_none() && !tasks.holds(t);
        targets.retain(free);
        everything.retain(free);

        let (done, total) = queue.progress();
        let running = queue.running();
        // **Any question on screen counts**, not only this walk's own: `Confirm::ask` replaces the one that is up, so a walk that
        // asked its overwrite question over another would take that question away.
        let asking = queue.ask.is_some() || self.confirm.as_deref().is_some_and(crate::confirm::Confirm::is_open);
        let unreachable = (probe && !running && !asking)
            .then(|| match self.decisions.source().config(&project.root) {
                // **A choice that cannot be asked is a refusal too** (Remote with no key): the walk does not start, and says why.
                Err(e) => Some(e.to_string()),
                Ok(config) => match crate::decide_labels::probe(&config) {
                    crate::decide_labels::Reach::Unreachable(remedy) => Some(remedy),
                    // A warming endpoint is NOT a refusal — a cold model load takes tens of seconds, so the batch starts rather than
                    // making the author retry until it happens to be up.
                    crate::decide_labels::Reach::Ready | crate::decide_labels::Reach::Warming(_) => None,
                },
            })
            .flatten();
        let cursor = crate::ops_view::LabelsCursor {
            candidates: state.candidates.iter().map(|c| c.mesh.clone()).collect(),
            busy: tasks.0.iter().map(|f| name_of(&f.target).to_owned()).collect(),
            running,
            paused: queue.paused(),
            asking,
            done,
            total,
            scope,
            unjudged: targets.len(),
            everything: everything.len(),
            unreachable,
            proposals: suggestions.pending(),
            queued: queue.queue.len() + rig.queued(),
            in_flight: tasks.in_flight(),
            answer: crate::ops_view::LabelsAnswer::Nothing,
        };
        Some((cursor, Gathered { targets, everything }))
    }

    /// **Carry out what a label operation answered**, and say its sentence on the status line: the one body behind a key and an
    /// agent's call.
    pub(crate) fn take(
        &mut self,
        answer: crate::ops_view::LabelsAnswer,
        said: &str,
        gathered: Gathered,
        project: &Project,
        state: &mut crate::tiles::ImportState,
    ) {
        use crate::ops_view::LabelsAnswer;
        let (Some(suggestions), Some(generation), Some(queue), Some(tasks), Some(rig)) = (
            self.suggestions.as_deref_mut(),
            self.generation.as_deref_mut(),
            self.queue.as_deref_mut(),
            self.tasks.as_deref_mut(),
            self.rig.as_deref_mut(),
        ) else {
            return;
        };
        match answer {
            LabelsAnswer::Nothing => state.status.note(said.to_owned()),
            LabelsAnswer::Photograph { piece, candidate } => {
                let target = if candidate { EditTarget::Candidate(piece) } else { EditTarget::Library(piece) };
                let Some(d) = state.placed_at_target(&target, project).cloned() else {
                    state.status.problem(self.words.format(NOT_PHOTOGRAPHABLE, &[("name", name_of(&target))]));
                    return;
                };
                match request_photos(target, &d, tasks, rig) {
                    Asked::Said(said) => state.status.note(said),
                    Asked::Refused(why) => state.status.problem(why),
                }
            }
            // **A second press HOLDS the walk; it does not throw it away.** Cancelling meant re-photographing everything already
            // done to get back to where you were, which after a few hundred meshes is the wrong default. Abandoning is still one
            // key — `Shift+Y` drops the queue, the proposals and anything in flight together.
            LabelsAnswer::Hold => {
                queue.paused = true;
                state.status.note(said.to_owned());
            }
            LabelsAnswer::Resume => {
                queue.paused = false;
                state.status.note(said.to_owned());
            }
            LabelsAnswer::Ask => {
                let Some(confirm) = self.confirm.as_deref_mut() else { return };
                // **Only ask when there is something to overwrite.** `everything` minus `targets` is the judged set.
                let judged = gathered.everything.len().saturating_sub(gathered.targets.len());
                confirm.ask(
                    crate::confirm::Asked::RelabelJudged,
                    self.words.text(RELABEL_TITLE),
                    // **The counts go on the buttons, not in the sentence.** Each answer states its own number and the body
                    // states only the fact you are deciding about.
                    self.words.format(RELABEL_BODY, &[("judged", &judged.to_string()), ("scope", &gathered.everything.len().to_string())]),
                    self.words.format(RELABEL_ALL, &[("count", &gathered.everything.len().to_string())]),
                    self.words.format(RELABEL_ONLY, &[("count", &gathered.targets.len().to_string())]),
                );
                queue.ask = Some(Overwrite { unjudged: gathered.targets, all: gathered.everything });
            }
            LabelsAnswer::Start { all } => {
                let targets = if all { gathered.everything } else { gathered.targets };
                let now = self.time.as_deref().map_or(0.0, |t| t.elapsed_secs_f64());
                arm_batch(queue, targets, &project.root, now, self.decisions.source());
                state.status.note(said.to_owned());
            }
            LabelsAnswer::Abandon => {
                let said = clear_all_labels(suggestions, generation, queue, tasks, rig);
                state.status.note(said);
            }
        }
    }

    /// **A key's request to a label operation**: carry the labeller in, dispatch the operation an agent calls, carry its answer
    /// out. A refusal is a problem where the author looks.
    pub(crate) fn dispatch(
        &mut self,
        operation: &str,
        params: serde_json::Value,
        project: &Project,
        state: &mut crate::tiles::ImportState,
        filters: &crate::filter::Filters,
    ) {
        let Some((cursor, gathered)) = self.cursor(operation == "labels_walk", project, state, filters) else { return };
        let mut ctx = crate::ops::Ctx {
            project: Some(project.clone()),
            source: crate::ops::Source::Human,
            session: crate::ops::session_id(),
            view: Some(crate::ops_view::View { labels: cursor, ..Default::default() }),
            ..crate::ops::Ctx::default()
        };
        match crate::ops::dispatch(&mut ctx, operation, &params) {
            Ok(crate::ops::Applied::Done { outcome, .. }) => {
                let answer = ctx.view.take().map(|v| v.labels.answer).unwrap_or_default();
                self.take(answer, &outcome.summary, gathered, project, state);
            }
            Ok(crate::ops::Applied::Refused(e)) | Err(e) => state.status.problem(e.0),
        }
    }
}

/// `Shift+L`: walk everything missing judgement fields through the labeler — or, when a walk is already running, hold it, or
/// let a held one go on. **Through `labels_walk`** (E-002, #129 slice 34), the operation an agent calls: one key, every
/// direction, stated in the status line.
pub(crate) fn suggest_all(
    input: crate::keys::KeyInput,
    project: Option<Res<Project>>,
    mut state: ResMut<crate::tiles::ImportState>,
    // **The walk takes what the list is showing.** See the note where the targets are gathered.
    filters: Res<crate::filter::Filters>,
    mut labeller: Labeller,
) {
    let crate::keys::KeyInput { keyboard, live } = input;
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::SuggestAll) {
        return;
    }
    // A question is already on screen; `Shift+L` must not stack a second one under it.
    if labeller.asking() {
        return;
    }
    let Some(project) = project else { return };
    labeller.dispatch("labels_walk", serde_json::json!({}), &project, &mut state, &filters);
}

/// **Answer the overwrite question**: `Enter` re-labels everything in scope, `Esc` takes only the
/// unjudged pieces.
///
/// Runs **before** `suggest_all` and before the Meshes tab's own `Enter`, and swallows the key
/// either way — a question that let its answer fall through to "add this candidate to the library"
/// would be the `xseam` shape this crate has paid for twice (`keys.rs`).
pub(crate) fn answer_overwrite(
    mut state: ResMut<crate::tiles::ImportState>,
    mut queue: ResMut<LabelQueue>,
    // Both are for `arm_batch`: the root is where the endpoint config is read from, and the clock
    // is what makes the warm-up able to say how long it has been waiting.
    project: Option<Res<Project>>,
    time: Res<Time>,
    mut confirm: ResMut<crate::confirm::Confirm>,
    decisions: Decisions,
    words: Res<Words>,
) {
    let Some(project) = project else { return };
    let Some(ask) = queue.ask.clone() else { return };
    // **`Y` re-labels everything in scope, `N` takes only the unjudged.**
    //
    // This answered to `Enter` and `Esc` — `Enter` meaning *yes* here while the editor's leaving
    // prompt deliberately refused to answer to it at all, on the grounds that it is the
    // most-pressed key in the editor and a question about losing work must not be answerable by
    // reflex. Both were right on their own and together they were unlearnable. See `crate::confirm`.
    //
    // **`N` is not "cancel".** The question is which of two sets to walk, and both are real work;
    // backing out entirely is not answering it, which is why the modal's `Esc` lands here as `N`
    // and the empty-set branch below is what actually says nothing happened.
    let Some(yes) = confirm.answer(crate::confirm::Asked::RelabelJudged) else {
        return;
    };
    queue.ask = None;
    let targets = if yes { ask.all } else { ask.unjudged };
    if targets.is_empty() {
        state.status.note(words.text(NOTHING_TO_LABEL).to_owned());
        return;
    }
    arm_batch(&mut queue, targets, &project.root, time.elapsed_secs_f64(), decisions.source());
    state.status.note(crate::ops_labeller::labeling_says(queue.total, ""));
}

/// **Hold the batch until the model is loaded, and say so while it loads.**
///
/// The wait is minutes on a cold 31 GB model, so a silent one is indistinguishable from a hang —
/// which is exactly what it was mistaken for on 2026-08-17, when the load was being paid inside
/// mesh 1 of 778 and surfaced as `timeout: global`. The elapsed count is the fix for that: the
/// author can see it working rather than infer it.
///
/// **A warm-up that fails takes the batch with it.** Nothing is queued to the model yet, so this is
/// the cheapest possible place to find out the endpoint is down — the whole reason `probe` exists,
/// one layer further in. Burning 778 photo shoots to learn it a second time is the failure this
/// file has already fixed once (`poll_tasks`' unreachable arm).
pub(crate) fn poll_warm(
    mut queue: ResMut<LabelQueue>,
    mut state: ResMut<crate::tiles::ImportState>,
    mut rig: ResMut<ShotRig>,
    time: Res<Time>,
    words: Res<Words>,
) {
    let Some(warm) = queue.warming.as_mut() else {
        return;
    };
    let waited = (time.elapsed_secs_f64() - warm.since).max(0.0) as u64;
    let Some(result) = bevy::tasks::futures::check_ready(&mut warm.task) else {
        if waited > warm.said {
            warm.said = waited;
            let (_, total) = queue.progress();
            state.status.note(words.format(READYING, &[("waited", &waited.to_string()), ("total", &total.to_string())]));
        }
        return;
    };
    queue.warming = None;
    match result {
        Ok(()) => {
            let (_, total) = queue.progress();
            state.status.note(words.format(WARM, &[("waited", &waited.to_string()), ("total", &total.to_string())]));
        }
        Err(e) => {
            // Drop the walk rather than let `drive_batch` run it into an endpoint that just said no.
            let total = queue.total;
            queue.queue.clear();
            queue.total = 0;
            let dropped = rig.clear_queue();
            state.status.problem(words.format(NOT_STARTED, &[("why", &e.to_string()), ("total", &total.to_string()), ("dropped", &dropped.to_string())]));
        }
    }
}

/// Feed the booth one subject at a time — fully serial, matching the one-subject booth and the
/// local endpoint's single slot. NOT gated on the Tiles tab: a 450-item walk survives the author
/// switching tabs to do other work.
pub(crate) fn drive_batch(
    project: Option<Res<Project>>,
    // **Which tab is showing**, for the follow below — `Option` because `Screen::Editor` can run one
    // pass with no door loaded (`screen::open_the_door`), and in Bevy 0.20 a missing `Res` panics its
    // system rather than skipping it.
    mode: Option<Res<crate::tiles::Mode>>,
    mut state: ResMut<crate::tiles::ImportState>,
    mut queue: ResMut<LabelQueue>,
    tasks: Res<LabelTasks>,
    mut rig: ResMut<ShotRig>,
    words: Res<Words>,
) {
    let Some(project) = project else { return };
    // A paused walk keeps its queue and its proposals; only the pump stops.
    //
    // **And a warming one has not started yet.** The queue is full and deliberately still until
    // `poll_warm` clears it: the whole point of the warm-up is that the model load is paid once,
    // visibly, instead of inside mesh 1 of 778 where it reads as a hang and then as a timeout.
    if queue.warming.is_some()
        || queue.paused
        || queue.queue.is_empty()
        || !rig.is_idle()
        || tasks.in_flight() > 0
    {
        return;
    }
    let Some(target) = queue.queue.pop_front() else {
        return;
    };
    // The target may have vanished since the walk was built (a rescan, a removal) — skip, the
    // next frame takes the next one.
    let Some(d) = state.placed_at_target(&target, &project) else {
        return;
    };
    let Some(mesh) = d.mesh.clone() else { return };
    let scale = d.align.scale.unwrap_or(1.0);
    let (done, total) = queue.progress();
    let name = name_of(&target);
    // **The way out, on every line — not once at the start.** Name the state and
    // the way out of it. The keys existed (`Shift+L` holds, `Shift+Y` abandons) and were announced
    // in the message that armed the walk, which is the one message guaranteed to be off screen by
    // the time somebody wants them: every mesh overwrites the note. Reported at the keyboard as
    // *"we need a way to interrupt the labeling"* — of a batch that had two, both invisible.
    state.status.note(words.format(
        LABELING,
        &[
            ("done", &done.to_string()),
            ("total", &total.to_string()),
            ("name", name),
            ("hold", &crate::keys::chord(crate::keys::Action::SuggestAll).to_string()),
            ("abandon", &crate::keys::chord(crate::keys::Action::DiscardAllSuggestions).to_string()),
        ],
    ));
    queue.current = Some(name.to_string());
    // **The highlight goes where the walk goes** — `ImportState::focus_on` carries the reason.
    //
    // **Only on the Meshes tab**, and that half is the interesting one: this walk deliberately
    // survives the author switching tabs (see the note on this function), and on the Tiles tab the
    // very same cursor is what `Enter` drops into the tile being assembled. Following there would
    // put a piece nobody chose into somebody's assembly every twenty-five seconds, so the follow
    // stops at the tab that is showing the walk.
    if mode.as_deref() == Some(&crate::tiles::Mode::Meshes) {
        state.focus_on(&target);
    }
    rig.push_unique(crate::label_booth::ShotJob {
        target,
        mesh,
        scale,
    });
}

/// The Tiles tab strip carries the pending-proposal count — `anim_watch::paint_stale_badge`'s
/// shape, so the fact survives tab switches.
pub(crate) fn paint_labels_badge(
    suggestions: Option<Res<Suggestions>>,
    tabs: Query<(&crate::tiles::Tab, &Children)>,
    mut labels: Query<&mut Text, With<crate::tiles::TabLabel>>,
) {
    let Some(suggestions) = suggestions else {
        return;
    };
    let pending = suggestions.pending();
    let want = if pending == 0 {
        crate::tiles::Mode::Meshes.label().to_owned()
    } else {
        format!(
            "{} ({pending} PROPOSED)",
            crate::tiles::Mode::Meshes.label()
        )
    };
    for (tab, children) in &tabs {
        if tab.0 != crate::tiles::Mode::Meshes {
            continue;
        }
        for child in children {
            if let Ok(mut text) = labels.get_mut(*child)
                && text.0 != want
            {
                text.0 = want.clone();
            }
        }
    }
}

/// **Apply a suggestion to a descriptor** — pure, so the review verb stays three lines of idiom.
///
/// Replacement semantics on the axis lists, not union: the model saw the current values in its
/// prompt and its answer is the complete proposed state — a union would make every review a merge
/// puzzle. The lists arrive already deduplicated and in vocabulary order
/// (`decide_labels::suggest`'s contract, the `on_tag_chip` sort rule), so diffs show real changes
/// only. Fields the suggestion
/// does not carry stay untouched; undo covers regret like any other edit.
/// **Recompute the derived half of `effects` from `kind`, using the vocabulary's own rule.**
///
/// The rule itself is `implies` on a `kind` token in `vocab.yaml`, resolved by
/// [`blueprint_model::vocab::Vocabularies::implied_effects`]. It was a five-row `IMPLIED_BY_KIND` table
/// in this file until 2026-08-19, which put game-design semantics — *a bed restores stamina* —
/// inside the editor's labeller. Two consequences, and the second is the one that mattered:
///
/// * Only this editor's apply path knew it. A descriptor written by hand, or by any other tool,
///   simply did not get the effect.
/// * **The game did not know it either.** `Vocabularies::masks` is the pass the runtime resolves a
///   library through, and it had never heard of the table — so a bed the editor had labelled and a
///   bed somebody typed resolved to different masks, and nothing downstream could tell which it had.
///
/// Now the rule lives in the data, `masks` folds it in for every consumer, and this exists only to
/// keep the *stored* list in step with what will be resolved from it — so an author reading
/// `library.yaml` sees what the game will see.
///
/// It REMOVES as well as adds, and only ever touches tokens some kind implies: a piece retyped from
/// `light` to `decor` must stop claiming to use electricity, or the tag becomes a thing that can
/// only ever be turned on.
pub(crate) fn settle_implied_effects(
    d: &mut blueprint_model::descriptor::Descriptor,
    vocab: &blueprint_model::vocab::Vocabularies,
) {
    d.effects = settled_effects(&d.kind, &d.effects, vocab);
}

/// **The same settling over a whole library**, answering how many rows moved.
///
/// The merged library is *derived*, and it is built in two places — `Project::open` from the bound
/// kits, and `tiles::commit_measured` from the edited measurements. Both have to normalize, or the
/// second undoes the first; this is the one definition they share so they cannot drift on what
/// "settled" means.
pub(crate) fn settle_library(
    library: &mut blueprint_model::library::Library,
    vocab: &blueprint_model::vocab::Vocabularies,
) -> usize {
    let mut settled = 0usize;
    for d in &mut library.descriptors {
        let before = d.effects.clone();
        settle_implied_effects(d, vocab);
        if d.effects != before {
            settled += 1;
        }
    }
    settled
}

/// **The effects a kind implies, folded into a set — as a value, not a mutation.**
///
/// Extracted so the *preview* can answer the same question the apply does. The DOES chips ghost-lit
/// `suggestion.effects`, which is the model's raw answer — and the model is deliberately never
/// asked for these tokens, because no render can show them. So a bed's proposal showed
/// `effects: []` while applying it wrote `stamina-recharge`, and an author watching proposals go by
/// concluded the model would not acknowledge a bed. Reported at the keyboard 2026-08-19: *"for the
/// life of me, I can't get the VLM to acknowledge a bed is a place to recharge stamina."* It never
/// will. The editor does — and the preview now says so.
///
/// "A preview is a promise" is `build.rs`'s line about the ghost, and it is the same rule.
///
/// # It used to be able to answer twice, and one of the answers was wrong
///
/// [`blueprint_model::vocab::Vocabularies::implied_effects`] returned a `Result`, and this function
/// opened with `let Ok(want) = … else { return effects.to_vec(); }` — a second execution path that
/// handed the authored list back **unsettled**, which is a plausible wrong answer rather than a
/// refusal. The comment on it argued the arm was unreachable because `Project::open` had already
/// rejected such a file, and that was simply not true: nothing validated `implies` at load, so the
/// refusal happened once per *descriptor*, deep inside `masks`, the first time an author used the
/// offending kind. The check lives at the door now — `Vocabularies::validate_tables` runs
/// `validate_implications` as the file is parsed, naming the axis and the token — so
/// `implied_effects` cannot fail and there is one path through here.
pub(crate) fn settled_effects(
    kind: &[String],
    effects: &[String],
    vocab: &blueprint_model::vocab::Vocabularies,
) -> Vec<String> {
    let want = vocab.implied_effects(kind);
    let derived = |e: &str| is_derived(vocab, e);
    let mut out: Vec<String> = effects
        .iter()
        .filter(|e| !derived(e) || want.contains(e))
        .cloned()
        .collect();
    for eff in want {
        if !out.contains(&eff) {
            out.push(eff);
        }
    }
    // Vocabulary order, so a settled list serialises identically to a hand-tagged one and a diff of
    // the library shows real changes only (`tiles::on_tag_chip`'s rule).
    out.sort_by_key(|t| vocab.effects.names().position(|n| n == t).unwrap_or(usize::MAX));
    out
}

/// **Whether some kind implies this effect** — the derived half of `effects`, the tokens
/// [`settle_implied_effects`] owns. A write of one of these onto a kind that does not imply it is
/// refused in `ops::label_set`, because the next settle would drop it.
pub(crate) fn is_derived(vocab: &blueprint_model::vocab::Vocabularies, effect: &str) -> bool {
    vocab.kind.tokens.iter().any(|t| t.implies.iter().any(|i| i == effect))
}

pub fn apply_fields(
    d: &mut blueprint_model::descriptor::Descriptor,
    s: &Suggestion,
    stamp: &Provenance,
    vocab: &blueprint_model::vocab::Vocabularies,
) {
    use blueprint_model::descriptor::{Axis, AxisOrigin, By, LabelOrigin};

    // **The record is rebuilt, not merged into.** An apply replaces every axis it carries, so a
    // stale `Human` left on one of them from a hand edit two minutes ago would name the wrong author
    // for a value the model has just overwritten — which is the one failure a provenance field can
    // have that is worse than not existing. Axes this proposal does *not* carry keep their record,
    // by being stamped below only where a write happens.
    let mut origin = LabelOrigin::stamped(&stamp.model, &stamp.date, Some(s.confidence));
    if let Some(was) = &d.labels {
        // **A different model does not inherit the last one's attributions.** `origin.by = was.by`
        // was unconditional, and `AxisOrigin` is `Copy`, so every axis a previous run had stamped
        // came across whole — while `origin.model` and `origin.confidence` had already been replaced
        // with THIS run's. Label with one model, change the decision model in Settings, press
        // `L` again with a proposal carrying no mount, and the record read `mount: Model` beside a model
        // that had said nothing about the mount.
        //
        // So when the answering model's name has changed, only what a PERSON put there carries
        // forward: a `Human` claim is about the author and stays true, while a `Model` claim now
        // names the wrong model — and `None`, which is *no record*, is the honest answer to that.
        // Same model, same behaviour as before: copy.
        //
        // A struct literal on purpose. A seventh field on `AxisOrigin` is then a build error here
        // rather than an axis that quietly stops being carried.
        origin.by = if was.model.as_deref() == Some(stamp.model.as_str()) {
            was.by
        } else {
            // An agent's claim names no model, so a different model's arrival does not make it
            // wrong: it carries forward with a person's, as the author's word.
            let by_hand = |b: Option<By>| b.filter(|b| matches!(b, By::Human | By::Agent));
            AxisOrigin {
                kind: by_hand(was.by.kind),
                effects: by_hand(was.by.effects),
                look: by_hand(was.by.look),
                surfaces: by_hand(was.by.surfaces),
                mount: by_hand(was.by.mount),
                note: by_hand(was.by.note),
            }
        };
    }
    d.kind = s.kind.clone();
    d.effects = s.effects.clone();
    d.look = s.look.clone();
    d.offers.surfaces = s.offers_surfaces.clone();
    for axis in [Axis::Kind, Axis::Look, Axis::Surfaces] {
        origin.by.set(axis, By::Model);
    }
    // **`Effects` is the model's only when the model proposed some.** `Axis::Effects` was stamped
    // unconditionally, in the loop above, and then `settle_implied_effects` ran below — adding the
    // tokens a `kind` implies, the ones `settled_effects` records the model is *deliberately never
    // asked for*. So a bed answering `effects: []` landed with `["stamina-recharge"]` stamped
    // `Model`, and the tag block drew it `UNCHECKED`: *"a machine decided this and you have not"*,
    // about a value the VOCABULARY decided. No record is the truthful state for an axis nobody
    // claimed, and it is what `None` already means.
    if !s.effects.is_empty() {
        origin.by.set(Axis::Effects, By::Model);
    }
    if let Some(mount) = &s.mount {
        d.mount = Some(mount.clone());
        origin.by.set(Axis::Mount, By::Model);
    }
    // The front face is a judgement from appearance; `needs_turn` deliberately is NOT applied —
    // the righting turn is a re-measure (`tiles::rotate_mesh`), a human's key to press.
    //
    // **And a measured front stands.** This was `if let Some(front) = s.front { d.align.front =
    // Some(front) }` — set-only, so a model could overwrite a face `Glb::derive_front` had measured
    // off the vertex buffer, and could never CLEAR one: `Align::front`'s `None` *means* symmetric,
    // and a measured front is never re-asked, so the one answer that could correct a wrong front was
    // the one answer that could not land. Symmetry is a
    // property of the vertex buffer and two renders cannot settle it, so the measurement wins.
    //
    // The disagreement is said out loud rather than swallowed: a proposal that silently did nothing
    // is what leaves an author wondering whether the apply ran. No `Axis::Front` joins the record
    // for it — `AxisOrigin` has six fields and `By`'s own doc is the argument against a variant
    // nothing writes.
    match (d.align.front, s.front) {
        (None, Some(proposed)) => d.align.front = Some(proposed),
        (Some(measured), Some(proposed)) if measured != proposed => error!(
            "`{}`: the model proposes {proposed:?} as the front face and the mesh measures \
             {measured:?} — keeping the measurement. Turn the piece if the measurement is wrong; a \
             render cannot settle a mesh's symmetry.",
            d.mesh.as_deref().unwrap_or(d.id.as_str())
        ),
        _ => {}
    }
    // **The same words the pane showed**, which is why this asks `description()` rather than reading
    // `note` directly: the model answers `what` and skips `note` often enough that the panel had to
    // fall back to one, and an apply that wrote the other would keep a sentence nobody read.
    if let Some(note) = s.description() {
        d.note = Some(note.to_owned());
        origin.by.set(Axis::Note, By::Model);
    }
    if !s.rooms.is_empty() {
        d.placement.rooms = s.rooms.clone();
    }
    if let Some(group) = &s.group {
        d.placement.group = Some(group.clone());
    }
    // **Inside, not beside.** The derived half of `effects` has to follow every kind that lands, and
    // a caller that has to remember to call it is a caller that eventually does not.
    settle_implied_effects(d, vocab);
    d.labels = Some(origin);
}

/// **Record that a person wrote this axis, today.**
///
/// The other half of [`apply_fields`], and the half that makes the record worth keeping: a chip
/// clicked, a description typed, a mount cycled. Without it every axis a model ever touched would
/// read `Model` forever, including the ones the author sat down and corrected — so the pane would
/// go on flagging work that has already been checked, and an author would learn to ignore the flag.
/// That is the automation-bias mitigation failing in the other direction, and it is why this is a
/// six-line function called from three places rather than a note in a design document.
///
/// `at` moves to today even when a model wrote the rest, because the date answers *when was this
/// piece last touched by anyone*, which is the question somebody triaging a kit actually has.
pub(crate) fn stamp_human(
    d: &mut blueprint_model::descriptor::Descriptor,
    axis: blueprint_model::descriptor::Axis,
) {
    stamp_by(d, axis, blueprint_model::descriptor::By::Human);
}

/// **Stamp one axis with the provenance of whoever wrote it** (E-042). A person writes `By::Human`
/// and an agent writes `By::Agent`; the two are never folded together, because an agent's claim is
/// unconfirmed until a person looks. `at` moves to today for either.
pub(crate) fn stamp_by(
    d: &mut blueprint_model::descriptor::Descriptor,
    axis: blueprint_model::descriptor::Axis,
    by: blueprint_model::descriptor::By,
) {
    use blueprint_model::descriptor::LabelOrigin;

    let today = date_today();
    let record = d.labels.get_or_insert_with(|| LabelOrigin {
        at: today.clone(),
        ..Default::default()
    });
    // A record written before `model_at` existed keeps the model's date only in `at`. Pin it
    // before `at` moves, or this write's date would be read as the model's.
    if record.model.is_some() && record.model_at.is_none() {
        record.model_at = Some(record.at.clone());
    }
    record.at = today;
    record.by.set(axis, by);
}

/// **The model's name as a person reads it on a row**: its last path segment with the weight-file
/// extension dropped. A path such as `/Users/me/models/Qwen3-VL-8B-Instruct-Q4_K_M.gguf` reads as
/// `Qwen3-VL-8B-Instruct-Q4_K_M`, and a bare name passes through unchanged.
///
/// Display only. The full path stays in the record and in `blueprint/pieces`, so this can never be the
/// thing that identifies a model. The extension list is closed, because a model name may contain a
/// dot (`qwen2.5-7b`) that is not an extension and must not be cut.
pub fn model_short(model: &str) -> &str {
    const WEIGHT_FILES: [&str; 4] = [".gguf", ".safetensors", ".bin", ".onnx"];
    let segment = model.rsplit(['/', '\\']).next().unwrap_or(model);
    let stem = WEIGHT_FILES
        .iter()
        .find_map(|ext| {
            segment
                .len()
                .checked_sub(ext.len())
                .filter(|&at| segment.is_char_boundary(at) && segment[at..].eq_ignore_ascii_case(ext))
                .map(|at| &segment[..at])
        })
        .unwrap_or(segment);
    if stem.is_empty() { model } else { stem }
}

#[cfg(test)]
mod tests {
    /// **The band never says `connected` about something nothing has connected to.**
    ///
    /// A configured endpoint and a reachable one are different questions, and only a completed round
    /// trip answers the second. This pins the states apart, because the tempting simplification —
    /// print `connected` as soon as an endpoint is configured — is a readout that is wrong exactly
    /// when the endpoint is down, which is the one time an author is reading it.
    #[test]
    fn the_labeler_line_claims_only_what_has_happened() {
        use super::{Labeler, Link};

        let mut l = Labeler::default();
        assert_eq!(l.line(), "", "nothing is claimed before the config is read");

        l.read_for = Some(std::path::PathBuf::from("/kit"));
        assert_eq!(l.line(), "", "a project with no labeler says nothing about one (#302)");

        l.model = Some("qwen3-vl".to_owned());
        assert_eq!(
            l.line(),
            "labeler: qwen3-vl",
            "configured is not connected, and the line must not say it is"
        );

        l.unreachable();
        assert_eq!(l.line(), "unreachable: qwen3-vl");
        assert_eq!(l.link, Link::Down);

        // An answer names the model that actually answered, which beats the config.
        l.answered("qwen3.6-27b");
        assert_eq!(l.line(), "connected: qwen3.6-27b");
    }


    /// **The preview promises what applying will do, including the half the model never proposes.**
    ///
    /// An implied effect (`implies` on a `kind` token in `vocab.yaml`) is deliberately not asked of
    /// the model — a bed recharges stamina because this game says beds do, and no render can show
    /// it. That made the proposal preview *wrong*
    /// rather than merely quiet: the DOES chips ghost-lit `suggestion.effects`, so a bed read
    /// `effects: []` while applying it wrote `stamina-recharge`. Reported at the keyboard as the
    /// model refusing to acknowledge a bed; it was the preview refusing to admit what the editor
    /// would do.
    ///
    /// Pinned as an equality between the two paths, because "they agree" is the whole property —
    /// either could drift and the bug returns.
    #[test]
    fn the_preview_settles_effects_exactly_as_applying_does() {
        let v = vocab();
        let bed = vec!["bed".to_owned()];

        // What the model actually returns for a bed: nothing on this axis.
        let previewed = settled_effects(&bed, &[], &v);
        assert!(
            previewed.iter().any(|e| e == "stamina-recharge"),
            "a bed's PREVIEW must show the effect applying will add, or the chips promise \
             something the apply then contradicts: {previewed:?}"
        );

        // And the apply agrees, token for token and in the same order.
        let mut d = blueprint_model::descriptor::Descriptor {
            kind: bed,
            ..Default::default()
        };
        settle_implied_effects(&mut d, &v);
        assert_eq!(
            d.effects, previewed,
            "the preview and the apply are one answer; when they were two, the preview was the \
             one that was wrong"
        );

        // A kind that implies nothing still previews nothing — the guard that keeps this from
        // becoming "every piece recharges stamina".
        assert!(
            settled_effects(&["seating".to_owned()], &[], &v).is_empty(),
            "a chair implies no effect at all"
        );
    }

    use super::*;
    use crate::label_suggestion::Suggestion;
    use blueprint_model::descriptor::Confidence;

    fn workspace_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A disposable project root holding one real GLB — which is all the surviving callers need,
    /// since `entry` fingerprints that file. This claimed a library and a vocab as well, for the
    /// cache-warming tests that went with the cache.
    fn temp_project() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "vlm_labels_{}_{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let ws = workspace_root();
        std::fs::create_dir_all(dir.join("assets/characters")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::copy(
            ws.join("assets/characters/valkyrie.glb"),
            dir.join("assets/characters/valkyrie.glb"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    /// **A lamp uses electricity because it is a lamp, not because a render shows a plug.**
    ///
    /// Reported from the keyboard, 2026-08-18. The model is never asked this, so the test is about
    /// the table: what it adds, what it takes away again, and what it leaves alone.
    #[test]
    fn a_kind_implies_the_effects_no_render_can_show() {
        use blueprint_model::descriptor::Descriptor;
        let v = vocab();
        let effects = |d: &Descriptor| d.effects.clone();

        let mut d = Descriptor {
            kind: vec!["light".to_owned()],
            ..Default::default()
        };
        settle_implied_effects(&mut d, &v);
        assert_eq!(effects(&d), vec!["uses-electricity".to_owned()]);

        // **Derived means recomputed, not merged.** A piece retyped away from `light` must stop
        // claiming to use electricity, or the tag is one that can only ever be turned on.
        d.kind = vec!["seating".to_owned()];
        settle_implied_effects(&mut d, &v);
        assert!(
            effects(&d).is_empty(),
            "a kind that no longer implies it takes it away: {:?}",
            effects(&d)
        );

        // It never touches the half the model IS good at — `emit` is visible, and stays.
        d.kind = vec!["light".to_owned()];
        d.effects = vec!["emit".to_owned()];
        settle_implied_effects(&mut d, &v);
        assert!(effects(&d).contains(&"emit".to_owned()));
        assert!(effects(&d).contains(&"uses-electricity".to_owned()));

        // Idempotent, because it is a recomputation rather than an append.
        let once = effects(&d);
        settle_implied_effects(&mut d, &v);
        assert_eq!(effects(&d), once);

        let mut bed = Descriptor {
            kind: vec!["bed".to_owned()],
            ..Default::default()
        };
        settle_implied_effects(&mut bed, &v);
        assert_eq!(effects(&bed), vec!["stamina-recharge".to_owned()]);

        // And it rides `apply_fields`, so the batch and `U` get it without asking.
        let mut applied = Descriptor::default();
        let mut s = suggestion();
        s.kind = vec!["light".to_owned()];
        s.effects = vec![];
        apply_fields(&mut applied, &s, &stamp(), &vocab());
        assert!(
            applied.effects.iter().any(|e| e == "uses-electricity"),
            "a proposal that says nothing about effects still lands with the implied one"
        );
    }

    /// **Every word this rule names still exists in the shipped vocabulary.**
    ///
    /// The table is strings, so renaming a token in `vocab.yaml` would leave the rule pointing at a
    /// word nothing has — and it would fail by going quiet, which is the same failure mode as the
    /// four unread affordance tokens that made `vocab.yaml` a closed table in the first place. This
    /// is that audit run from the other side: a reader with no token.
    #[test]
    fn the_implied_effects_table_names_only_shipped_tokens() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let text = std::fs::read_to_string(root.join("assets/blueprint/vocab.yaml"))
            .unwrap_or_else(|e| panic!("the shipped vocabulary must be readable: {e}"));
        // **Loading the file IS the audit now.** This used to read the text straight into
        // `Vocabularies` — around the door — and then leaned on `implied_effects` returning a
        // `Result` to catch an implication naming a token the `effects` axis does not hold. That
        // check moved to `Vocabularies::validate_tables`, which `parse` runs and a plain read
        // does not, so going around `parse` was the one thing making this test unable to fail.
        let v = blueprint_model::vocab::Vocabularies::parse(&text).unwrap_or_else(|e| {
            panic!("the shipped vocabulary must load, and every `implies` in it must resolve: {e}")
        });
        assert!(
            v.kind.tokens.iter().any(|t| !t.implies.is_empty()),
            "no kind implies anything — the rule moved to `vocab.yaml` and would be silently gone"
        );
    }

    fn vocab() -> blueprint_model::vocab::Vocabularies {
        blueprint_model::vocab::Vocabularies {
            version: blueprint_model::vocab::VOCAB_VERSION,
            kind: blueprint_model::vocab::Vocabulary {
                tokens: vec![
                    blueprint_model::vocab::Token {
                        name: "light".to_owned(),
                        note: "casts light".to_owned(),
                        // The rule under test, stated where the shipped file states it.
                        implies: vec!["uses-electricity".to_owned()],
                    },
                    blueprint_model::vocab::Token {
                        name: "bed".to_owned(),
                        note: "a thing to lie on".to_owned(),
                        implies: vec!["stamina-recharge".to_owned()],
                    },
                    blueprint_model::vocab::Token {
                        name: "seating".to_owned(),
                        note: "a thing to sit on".to_owned(),
                        implies: Vec::new(),
                    },
                ],
            },
            effects: blueprint_model::vocab::Vocabulary::of(&[
                ("emit", "lights the room"),
                ("uses-electricity", "stops working when the power does"),
                ("stamina-recharge", "restores stamina to whoever uses it"),
            ]),
            look: blueprint_model::vocab::Vocabulary::of(&[("metal", "bare metal")]),
            surfaces: blueprint_model::vocab::Vocabulary::of(&[("support", "a top")]),
            capabilities: blueprint_model::vocab::Vocabulary::of(&[]),
            // The edge axis and the slot axis. A labeller proposes nothing on either, so both are
            // empty here — and empty is not permissive: an invented token is refused, naming the axis.
            edge: blueprint_model::vocab::Vocabulary::default(),
            slot: blueprint_model::vocab::Vocabulary::default(),
        }
    }

    /// Who a test's apply is standing in for. Every field on it is read by `apply_fields`, so a
    /// shared one keeps the four call sites saying the same thing about the same imaginary run.
    fn stamp() -> Provenance {
        Provenance {
            model: "stub".to_owned(),
            date: "2026-08-06".to_owned(),
            attempts: 1,
        }
    }

    fn suggestion() -> Suggestion {
        Suggestion {
            what: "a wall lamp".to_owned(),
            kind: vec!["light".to_owned()],
            effects: vec!["emit".to_owned()],
            look: vec![],
            offers_surfaces: vec![],
            mount: Some(blueprint_model::descriptor::Mount::OnWall { height: 1.8 }),
            front: None,
            needs_turn: None,
            note: Some("A small lamp.".to_owned()),
            rooms: vec![],
            group: None,
            confidence: Confidence::High,
            token_proposals: vec![],
        }
    }

    fn entry(root: &std::path::Path) -> Entry {
        let bytes = std::fs::read(root.join("assets/characters/valkyrie.glb"))
            .unwrap_or_else(|e| panic!("{e}"));
        Entry {
            suggestion: suggestion(),
            provenance: Provenance {
                model: "stub".to_owned(),
                date: "2026-08-06".to_owned(),
                attempts: 1,
            },
            mesh: "characters/valkyrie.glb".to_owned(),
            fingerprint: blueprint_model::glb::fnv1a(&bytes),
        }
    }

    /// One key clears everything the model holds: proposals, batch queue, booth queue. The
    /// generation bump repaints the tab badge — it used to empty an on-disk cache too, and that
    /// cache is gone (see the module note). Idempotent: a second clear changes nothing and says so
    /// with zeros.
    #[test]
    fn clear_all_empties_every_holding_pen() {
        let root = temp_project();
        let mut suggestions = Suggestions::default();
        suggestions.insert(&EditTarget::Library("a".to_owned()), entry(&root));
        suggestions.insert(&EditTarget::Candidate("kit/b.glb".to_owned()), entry(&root));
        let mut generation = LabelGeneration::default();
        let mut queue = LabelQueue {
            total: 2,
            queue: vec![
                EditTarget::Library("c".to_owned()),
                EditTarget::Library("d".to_owned()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let mut tasks = LabelTasks::default();
        let mut rig = crate::label_booth::ShotRig::default();
        rig.push_unique(crate::label_booth::ShotJob {
            target: EditTarget::Library("e".to_owned()),
            mesh: "kit/e.glb".to_owned(),
            scale: 1.0,
        });

        let said = clear_all_labels(
            &mut suggestions,
            &mut generation,
            &mut queue,
            &mut tasks,
            &mut rig,
        );
        assert!(said.contains("2 proposal(s)"), "{said}");
        assert!(said.contains("3 queued"), "{said}");
        assert_eq!(suggestions.pending(), 0);
        assert!(!queue.running());
        assert!(rig.is_idle());
        assert_eq!(generation.0, 1, "the bump the tab badge repaints from");

        // Idempotent, and a no-op clear does not bump the generation.
        let said = clear_all_labels(
            &mut suggestions,
            &mut generation,
            &mut queue,
            &mut tasks,
            &mut rig,
        );
        assert!(said.contains("0 proposal(s)"), "{said}");
        assert_eq!(generation.0, 1);
    }

    /// The proposals file: dedup by (axis, token), assets accumulate, a hand-mangled file is
    /// refused rather than overwritten, and nothing at all is written for an empty proposal set.
    #[test]
    fn proposal_merging_dedups_and_refuses_a_mangled_file() {
        let hob = crate::label_suggestion::TokenProposal {
            axis: "surfaces".to_owned(),
            token: "hob".to_owned(),
            why: "cooktops are not worktops".to_owned(),
        };
        // First write: fresh file with the readme and one row.
        let text = merge_proposals(None, std::slice::from_ref(&hob), "kitchen_stove", "stub", "2026-08-06")
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("nothing written"));
        assert!(
            text.contains("PROPOSALS ONLY"),
            "the readme rides in the file"
        );
        assert!(text.contains("hob"));
        // Second sighting from another asset: the row grows, no duplicate.
        let text2 = merge_proposals(
            Some(&text),
            std::slice::from_ref(&hob),
            "camp_stove",
            "stub",
            "2026-08-07",
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("nothing written"));
        let parsed: ProposalsFile = blueprint_model::yaml::from_str(&text2, PROPOSALS_PATH).unwrap_or_else(|p| panic!("{}", p.line()));
        assert_eq!(parsed.proposals.len(), 1);
        assert_eq!(
            parsed.proposals[0].assets,
            vec!["kitchen_stove", "camp_stove"]
        );
        assert_eq!(
            parsed.proposals[0].first_seen, "2026-08-06",
            "first sighting keeps its date"
        );
        // The same asset again: nothing changed, nothing written.
        assert!(
            merge_proposals(Some(&text2), &[hob], "camp_stove", "stub", "2026-08-08")
                .unwrap_or_else(|e| panic!("{e}"))
                .is_none()
        );
        // No proposals: no write at all.
        assert!(
            merge_proposals(None, &[], "x", "stub", "2026-08-06")
                .unwrap_or_else(|e| panic!("{e}"))
                .is_none()
        );
        // A hand-mangled file is refused, never overwritten.
        let refused = merge_proposals(
            Some("this is not ron ("),
            &[crate::label_suggestion::TokenProposal {
                axis: "look".to_owned(),
                token: "rusty".to_owned(),
                why: "".to_owned(),
            }],
            "x",
            "stub",
            "2026-08-06",
        );
        assert!(refused.is_err());
    }

    /// **Anything marked means judged — an empty axis is an answer, not a gap.**
    ///
    /// This was the opposite: *any* of the four fields being empty meant "needs labels". That put
    /// the test in direct contradiction with what the labeler asks — the `effects` questions tell the
    /// model that *"MOST OBJECTS HAVE NONE — a barrel, a crate, a chair, a table do nothing to the
    /// world"*. So every correctly judged prop came back empty
    /// on that axis, failed the test, and was re-photographed on every walk, for ever.
    ///
    /// Reported at the keyboard, 2026-08-16: *"if anything is marked, then it shouldn't be
    /// relabeled."* Re-labelling is now a thing you ask for — see [`LabelQueue::ask`].
    #[test]
    fn needs_labels_is_nothing_marked_at_all() {
        let d = blueprint_model::descriptor::Descriptor::default();
        assert!(needs_labels(&d), "a piece with no judgement at all needs labels");

        // Each axis on its own is enough to count as judged.
        for mark in [0, 1, 2, 3] {
            let mut d = blueprint_model::descriptor::Descriptor::default();
            match mark {
                0 => d.kind = vec!["light".to_owned()],
                1 => d.effects = vec!["emit".to_owned()],
                2 => d.look = vec!["metal".to_owned()],
                _ => d.note = Some("a lamp".to_owned()),
            }
            assert!(!needs_labels(&d), "one mark is enough: axis {mark}");
        }

        // **The case the old rule got wrong**, stated as its own assertion because it is the whole
        // reason this changed: a prop the model judged and correctly gave no effects.
        let judged = blueprint_model::descriptor::Descriptor {
            kind: vec!["prop".to_owned()],
            look: vec!["wood".to_owned()],
            note: Some("a crate".to_owned()),
            ..Default::default()
        };
        assert!(
            judged.effects.is_empty() && !needs_labels(&judged),
            "a crate that does nothing to the world is judged, not unjudged"
        );
    }

    #[test]
    fn the_batch_queue_reports_progress_and_cancels_clean() {
        let mut q = LabelQueue::default();
        assert!(!q.running());
        q.total = 3;
        q.queue = vec![
            EditTarget::Library("a".to_owned()),
            EditTarget::Library("b".to_owned()),
            EditTarget::Library("c".to_owned()),
        ]
        .into_iter()
        .collect();
        assert!(q.running());
        assert_eq!(q.progress(), (0, 3));
        let _ = q.queue.pop_front();
        assert_eq!(q.progress(), (1, 3));
        q.queue.clear();
        q.total = 0;
        assert!(!q.running());
    }

    /// **The walk takes what the list is showing, on the same keys the list matches by.**
    ///
    /// Asked for at the keyboard, 2026-08-15: *"scope it to just the ozea meshes."* With the kit
    /// cleared an unscoped walk is 778 meshes against one GPU slot, so the filter box — which is
    /// already how an author narrows that list — is what narrows the batch.
    ///
    /// The keys differ by kind and that is the part worth pinning: a **library** row is matched on
    /// its id, a **candidate** on its mesh path. Matching a candidate by id would silently take the
    /// whole set, because a candidate has no id yet.
    #[test]
    fn the_filter_box_scopes_which_meshes_a_walk_takes() {
        use crate::filter::{Filters, Pane};

        let mut filters = Filters::default();
        filters.take_focus(Pane::Candidates);
        for c in "ozea".chars() {
            filters.push_for_test(Pane::Candidates, c);
        }

        // A library row is matched on its id...
        assert!(filters.keeps(Pane::Candidates, "ozea/wall_low"));
        assert!(!filters.keeps(Pane::Candidates, "site/wall_low"));
        // ...and a candidate on the mesh path it was found at, which is where the pack name lives.
        assert!(filters.keeps(Pane::Candidates, "ozea_kit/crate_small.glb"));
        assert!(!filters.keeps(Pane::Candidates, "characters/valkyrie.glb"));
        assert!(!filters.keeps(
            Pane::Candidates,
            "kenney_prototype-kit/Models/GLB format/animal-bison.glb"
        ));

        // An empty filter is the unscoped walk, which is still what an author gets by default.
        let wide = Filters::default();
        assert!(wide.keeps(Pane::Candidates, "characters/valkyrie.glb"));
    }

    /// **A held walk keeps its place and its work.**
    ///
    /// `Shift+L` mid-walk used to cancel: the queue was cleared and getting back to where you were
    /// meant re-photographing every mesh already done. Asked for at the keyboard, 2026-08-15 —
    /// *"there should be a way to pause... we don't want to undo what was already labeled."*
    ///
    /// Two properties, and the second is the one that would be easy to lose: a hold leaves the
    /// remaining queue intact, and a *fresh* walk is never born held.
    #[test]
    fn a_held_walk_keeps_its_queue_and_a_fresh_one_starts_running() {
        let mut q = LabelQueue {
            total: 3,
            queue: vec![
                EditTarget::Library("a".to_owned()),
                EditTarget::Library("b".to_owned()),
                EditTarget::Library("c".to_owned()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let _ = q.queue.pop_front();

        q.paused = true;
        assert!(q.paused(), "held");
        assert!(
            q.running(),
            "and still a walk — a hold is not an abandonment"
        );
        assert_eq!(
            q.progress(),
            (1, 3),
            "with its place kept, so nothing is re-photographed"
        );

        q.paused = false;
        assert_eq!(
            q.progress(),
            (1, 3),
            "resuming picks up exactly where it stopped"
        );

        // Abandoning is the other verb, and it is the one that empties the queue.
        q.queue.clear();
        q.total = 0;
        q.paused = false;
        assert!(!q.running() && !q.paused());
    }

    /// **The decision path's proposal writes no description, and claims none.**
    ///
    /// The defect was in the PRODUCER, not in [`Suggestion::description`]: `decide_labels::suggest`
    /// set `what` to the token list (`kind.join(", ")`) with `note: None`, and `description()`'s
    /// documented fallback to `what` then made every apply overwrite an author's description with
    /// `"seating, light"` and stamp `Axis::Note` as the model's — the record said a machine decided
    /// a sentence no machine had written, and the detail pane offered that string as a proposal.
    ///
    /// So this test drives the real producer and asserts what comes out of it, rather than building
    /// the shape by hand: if `suggest` ever starts inventing prose again, this goes red.
    #[test]
    fn a_decision_path_suggestion_writes_no_description_and_claims_none() {
        use crate::decide_labels::{DEFAULT_THRESHOLD, suggest};
        use blueprint_model::descriptor::{Axis, By};
        use bevy_oracle::{Answer, Response};

        let v = vocab();
        let mut answers = std::collections::BTreeMap::new();
        // A judgement naming a kind, which is what used to become `what: "light"`.
        for id in ["kind:light", "look:metal"] {
            answers.insert(id.to_owned(), Answer::Noul { noul: 0.97 });
        }
        let decided = suggest(
            &v,
            &[Response { model: Some("clef".into()), answers, usage: None }],
            DEFAULT_THRESHOLD,
        );
        let s = decided.suggestion;
        assert_eq!(s.kind, vec!["light".to_owned()], "the tokens land on `kind`");
        assert!(
            s.what.trim().is_empty(),
            "the producer must not invent a description from the tag list: {:?}",
            s.what
        );
        assert_eq!(s.description(), None, "and so it offers no description at all");

        let mut d = blueprint_model::descriptor::Descriptor {
            note: Some("hand-written by the author".to_owned()),
            ..Default::default()
        };
        apply_fields(&mut d, &s, &stamp(), &v);
        assert_eq!(
            d.note.as_deref(),
            Some("hand-written by the author"),
            "the author's description survives a proposal that offers none"
        );
        let rec = d.labels.clone().expect("an apply leaves a record");
        assert_ne!(
            rec.by.get(Axis::Note),
            Some(By::Model),
            "and the record must not say a model wrote a description it never wrote"
        );
    }

    /// Apply semantics: axis lists REPLACE (the model answered with the complete proposed state —
    /// union would make review a merge puzzle); `Some`-carrying scalars overwrite; everything the
    /// suggestion does not carry is untouched.
    #[test]
    fn apply_replaces_axes_and_touches_only_what_the_suggestion_carries() {
        let mut d = blueprint_model::descriptor::Descriptor {
            kind: vec!["table".to_owned()],
            look: vec!["worn".to_owned()],
            note: Some("hand-written".to_owned()),
            mount: Some(blueprint_model::descriptor::Mount::OnFloor),
            ..Default::default()
        };
        d.placement.rooms = vec!["office".to_owned()];
        d.placement.group = Some("desk_set".to_owned());

        let mut s = suggestion(); // kind: [light], effects: [emit], look: [], mount: OnWall, note: Some
        s.rooms = vec![];
        s.group = None;
        apply_fields(&mut d, &s, &stamp(), &vocab());

        assert_eq!(d.kind, vec!["light".to_owned()], "kind replaced");
        // **Replacement, and then the settle** — the proposal carried `["emit"]` and the `light`
        // kind adds the one effect no render can show. See `settle_implied_effects`; the axis is
        // still replaced rather than merged, which is what the `worn` -> `[]` assertion below pins.
        assert_eq!(
            d.effects,
            vec!["emit".to_owned(), "uses-electricity".to_owned()],
            "effects replaced, then the kind's implied effect settled onto them"
        );
        assert!(
            d.look.is_empty(),
            "an empty proposed axis clears — replacement, not union"
        );
        assert_eq!(
            d.mount,
            Some(blueprint_model::descriptor::Mount::OnWall { height: 1.8 }),
            "a carried mount overwrites"
        );
        assert_eq!(
            d.note.as_deref(),
            Some("A small lamp."),
            "a carried note overwrites"
        );
        // Fields the suggestion did NOT carry stay the author's.
        assert_eq!(d.placement.rooms, vec!["office".to_owned()]);
        assert_eq!(d.placement.group.as_deref(), Some("desk_set"));

        // And carried rooms/group land.
        let mut s = suggestion();
        s.rooms = vec!["kitchen".to_owned()];
        s.group = Some("cook_set".to_owned());
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(d.placement.rooms, vec!["kitchen".to_owned()]);
        assert_eq!(d.placement.group.as_deref(), Some("cook_set"));

        // A carried front lands on align; a flagged turn NEVER touches the descriptor HERE —
        // `suggestion_keys` intercepts it before `apply_fields` is reached, turns the piece
        // through `rotate_mesh` (the same re-measure the N/P keys run), and re-asks the model.
        let mut s = suggestion();
        s.front = Some(blueprint_model::descriptor::Face::South);
        s.needs_turn = Some(crate::label_suggestion::NeedsTurn {
            axis: "x".to_owned(),
            turns: 2,
            why: "standing on its head".to_owned(),
        });
        let before_align_rotate = d.align.rotate;
        let before_extent = d.extent;
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(d.align.front, Some(blueprint_model::descriptor::Face::South));
        assert_eq!(d.align.rotate, before_align_rotate, "no rotation applied");
        assert_eq!(d.extent, before_extent, "no re-measure smuggled in");
    }

    /// **An apply records that a model wrote it, and a hand edit takes one axis back.**
    ///
    /// Before this, the two were byte-identical in `library.yaml` the moment `U` was pressed: the
    /// model's name, the date and its own confidence were dropped by `apply_fields`, and the only
    /// surviving copy lived in a file under the build directory, so `cargo clean` deleted every
    /// record of what any model had ever said about the kit. That file is gone now too (see the
    /// module note), which makes the record this test pins the ONLY copy there is.
    ///
    /// The per-axis half is the part worth pinning. Goddard, Roudsari & Wyatt 2011
    /// (`10.1136/amiajnl-2011-000089`) on automation bias: the mitigations are *accountability* and
    /// *attaching confidence to the output*, and neither survives a stamp that calls the whole piece
    /// human because one word was retyped.
    #[test]
    fn an_apply_says_a_model_wrote_it_and_a_hand_edit_claims_one_axis() {
        use blueprint_model::descriptor::{Axis, By};

        let mut d = blueprint_model::descriptor::Descriptor::default();
        assert!(
            d.labels.is_none(),
            "no record is the honest starting state — not `Human`"
        );

        apply_fields(&mut d, &suggestion(), &stamp(), &vocab());
        let Some(rec) = d.labels.clone() else {
            panic!("an apply must leave a record");
        };
        assert_eq!(rec.model.as_deref(), Some("stub"), "which model answered");
        assert_eq!(rec.at, "2026-08-06", "and when");
        assert_eq!(
            rec.confidence,
            Some(Confidence::High),
            "and how sure it said it was — the proposal's own word, kept"
        );
        for axis in [Axis::Kind, Axis::Effects, Axis::Look, Axis::Surfaces, Axis::Mount, Axis::Note]
        {
            assert_eq!(
                rec.by.get(axis),
                Some(By::Model),
                "the suggestion carries {axis:?}, so the record must say the model wrote it"
            );
        }

        // A person rewrites the description. That axis, and only that axis, becomes theirs.
        stamp_human(&mut d, Axis::Note);
        let Some(rec) = d.labels.clone() else {
            panic!("the record survives a hand edit");
        };
        assert_eq!(rec.by.get(Axis::Note), Some(By::Human), "the axis touched");
        assert_eq!(
            rec.by.get(Axis::Kind),
            Some(By::Model),
            "and no other — a piece whose kind is still the model's guess must go on saying so"
        );
        assert_eq!(
            rec.model.as_deref(),
            Some("stub"),
            "the model that wrote the rest is still named"
        );

        // A second apply over a hand-edited piece re-claims the axes it writes, and no more.
        let mut s = suggestion();
        s.note = None;
        s.what = String::new();
        apply_fields(&mut d, &s, &stamp(), &vocab());
        let Some(rec) = d.labels.clone() else {
            panic!("a record survives a second apply");
        };
        assert_eq!(
            rec.by.get(Axis::Kind),
            Some(By::Model),
            "an axis the proposal carries is the model's again"
        );
        assert_eq!(
            rec.by.get(Axis::Note),
            Some(By::Human),
            "an axis it says nothing about keeps the author's claim — a proposal with no words              does not overwrite the description, so it must not claim to have"
        );
    }

    /// **A second model does not inherit the first one's claims, and never unsays a person's.**
    ///
    /// The previous record's whole per-axis map was copied across unconditionally — `AxisOrigin` is
    /// `Copy`, so the copy was invisible — while `model` and `confidence` had already been replaced
    /// with the new run's. Label with one model, change the decision model in Settings, press
    /// `L` again with a proposal carrying no mount, and the record read `mount: Model` beside a model
    /// that had said nothing about the mount: a provenance field actively misinforming the person
    /// reading it, which is the one failure worse than having no field at all.
    ///
    /// A `Human` claim is about the author and survives any number of models. A `Model` claim
    /// belongs to the model that made it, and `None` — *no record* — is the honest answer once that
    /// model is no longer the one talking.
    #[test]
    fn a_second_model_keeps_the_hand_edits_and_drops_the_first_models_claims() {
        use blueprint_model::descriptor::{Axis, By};

        let mut d = blueprint_model::descriptor::Descriptor::default();
        apply_fields(&mut d, &suggestion(), &stamp(), &vocab());
        // The author rewrites the description; everything else is still `stub`'s.
        stamp_human(&mut d, Axis::Note);

        // A different model answers, with a proposal that says nothing about the mount and nothing
        // about the description — so neither of those axes is written, and neither may be claimed.
        let mut s = suggestion();
        s.mount = None;
        s.note = None;
        s.what = String::new();
        let second = Provenance {
            model: "another-model".to_owned(),
            date: "2026-08-23".to_owned(),
            attempts: 1,
        };
        apply_fields(&mut d, &s, &second, &vocab());
        let Some(rec) = d.labels.clone() else {
            panic!("an apply must leave a record");
        };
        assert_eq!(rec.model.as_deref(), Some("another-model"));
        assert_eq!(
            rec.by.get(Axis::Note),
            Some(By::Human),
            "a hand edit is a fact about the author, and no model's arrival unsays it"
        );
        assert_eq!(
            rec.by.get(Axis::Mount),
            None,
            "the mount was `stub`'s claim and this proposal carried no mount — `Model` here would \
             name the wrong model, and no record is exactly what `None` means"
        );
        assert_eq!(
            rec.by.get(Axis::Kind),
            Some(By::Model),
            "an axis THIS proposal carries is stamped afresh, so it is the new model's"
        );

        // Same model, second answer, no mount in it: the claim stands, because it is still that
        // model's claim. This is the branch the unconditional copy got right.
        let mut same = blueprint_model::descriptor::Descriptor::default();
        apply_fields(&mut same, &suggestion(), &stamp(), &vocab());
        let mut quiet = suggestion();
        quiet.mount = None;
        apply_fields(&mut same, &quiet, &stamp(), &vocab());
        assert_eq!(
            same.labels.and_then(|l| l.by.get(Axis::Mount)),
            Some(By::Model),
            "one model answering twice keeps what it said the first time"
        );
    }

    /// **An implied effect is the vocabulary's decision, so no record calls it a model's.**
    ///
    /// `Axis::Effects` was stamped `By::Model` unconditionally and `settle_implied_effects` runs
    /// after the stamps — writing the tokens [`settled_effects`] records the model is *deliberately
    /// never asked for*, because no render can show them. So a bed answering `effects: []` landed
    /// with `["stamina-recharge"]` stamped `Model`, and the tag block drew that chip `Ink::unchecked`:
    /// *"a machine decided this and you have not"*, about a value no machine was asked about.
    #[test]
    fn an_effect_only_the_vocabulary_asked_for_is_credited_to_nobody() {
        use blueprint_model::descriptor::{Axis, By};

        let mut d = blueprint_model::descriptor::Descriptor::default();
        let mut s = suggestion();
        s.kind = vec!["bed".to_owned()];
        s.effects = vec![];
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(
            d.effects,
            vec!["stamina-recharge".to_owned()],
            "the settle still lands the implied effect — that half was never wrong"
        );
        assert_eq!(
            d.labels.as_ref().and_then(|l| l.by.get(Axis::Effects)),
            None,
            "and nothing claims it, because the model said nothing about effects"
        );
        assert_eq!(
            d.labels.as_ref().and_then(|l| l.by.get(Axis::Kind)),
            Some(By::Model),
            "the axis the model DID answer is still stamped — this is not the stamp going quiet"
        );

        // The other half of the rule: a proposal that carries an effect is the model's word on it.
        let mut s = suggestion();
        s.effects = vec!["emit".to_owned()];
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(
            d.labels.as_ref().and_then(|l| l.by.get(Axis::Effects)),
            Some(By::Model),
            "`emit` is visible in a render and the model proposed it"
        );
    }

    /// **A measured front stands; an unmeasured one the model may fill.**
    ///
    /// The write was set-only — `if let Some(front) = s.front { d.align.front = Some(front) }` — so
    /// a model could overwrite a face `Glb::derive_front` had measured off the vertex buffer, and
    /// could never CLEAR one: `Align::front`'s `None` *means* symmetric, so the answer that mattered
    /// most was the one answer that could not land. Symmetry is a property of the vertex buffer; two three-quarter
    /// renders cannot settle it, and `bevy_blueprint` turns the piece by `front.yaw_degrees()` — so a
    /// wrong front is a mesh standing the wrong way round in the world, not a cosmetic note.
    #[test]
    fn a_model_fills_an_unmeasured_front_and_never_argues_with_a_measured_one() {
        use blueprint_model::descriptor::Face;

        // Unmeasured: the model's judgement is the only one there is, so it lands.
        let mut d = blueprint_model::descriptor::Descriptor::default();
        let mut s = suggestion();
        s.front = Some(Face::South);
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(d.align.front, Some(Face::South));

        // Measured, and the model disagrees: the measurement stands and the apply says so.
        let mut d = blueprint_model::descriptor::Descriptor::default();
        d.align.front = Some(Face::East);
        apply_fields(&mut d, &s, &stamp(), &vocab());
        assert_eq!(
            d.align.front,
            Some(Face::East),
            "a render cannot settle symmetry, and this front was measured off the mesh"
        );

        // And `null` for a symmetric mesh does not clear a measured front either — the same rule
        // from the other side, and the reason no `Axis::Front` exists to record any of this.
        let mut quiet = suggestion();
        quiet.front = None;
        apply_fields(&mut d, &quiet, &stamp(), &vocab());
        assert_eq!(d.align.front, Some(Face::East));
    }

    #[test]
    fn suggestion_keys_are_ids_and_mesh_paths_never_indices() {
        let mut s = Suggestions::default();
        let lib = EditTarget::Library("crt_a".to_owned());
        let cand = EditTarget::Candidate("kit/crt_b.glb".to_owned());
        assert_eq!(key_of(&lib), "library:crt_a");
        assert_eq!(key_of(&cand), "candidate:kit/crt_b.glb");
        let root = temp_project();
        s.insert(&lib, entry(&root));
        assert!(s.get(&lib).is_some());
        assert!(s.get(&cand).is_none());
        assert_eq!(s.pending(), 1);
        assert!(s.remove(&lib).is_some());
        assert_eq!(s.pending(), 0);
    }

    #[test]
    fn a_model_reads_by_its_file_stem_and_keeps_its_dots() {
        use super::model_short;
        assert_eq!(
            model_short("/Users/me/models/Qwen3-VL-8B-Instruct-Q4_K_M.gguf"),
            "Qwen3-VL-8B-Instruct-Q4_K_M"
        );
        assert_eq!(model_short("https://host.lan/models/x.onnx"), "x");
        assert_eq!(model_short("C:\\models\\m.safetensors"), "m");
        // A dot that is not an extension is part of the name, and must not be cut.
        assert_eq!(model_short("qwen2.5-7b"), "qwen2.5-7b");
        assert_eq!(model_short("gemma-x"), "gemma-x");
        assert_eq!(model_short(".gguf"), ".gguf");
    }

    #[test]
    fn the_status_line_names_the_model_by_its_file_stem() {
        let mut l = super::Labeler {
            read_for: Some(std::path::PathBuf::from("/kit")),
            ..Default::default()
        };
        l.model = Some("/Users/me/models/Qwen3-VL-8B.gguf".into());
        assert_eq!(l.line(), "labeler: Qwen3-VL-8B");
        l.answered("/Users/me/models/Qwen3-VL-8B.gguf");
        assert_eq!(l.line(), "connected: Qwen3-VL-8B");
    }
}
