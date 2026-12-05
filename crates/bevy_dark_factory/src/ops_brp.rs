//! **The agent's door into the editor** — the same operations, over BRP.
//!
//! # Why this module exists
//!
//! The editor's verbs lived in **key handlers**: a `KeyboardInput` message, a match on the key,
//! a write to some state. **An agent has no keyboard.** It could reach the editor over BRP —
//! `bevy_debugger/input` injects into `ButtonInput`, so a key *can* be synthesised — but that is a
//! simulation of a person, and the brief's rule is explicit: *"Never drive the UI by clicking."*
//!
//! So this module registers **typed commands** with the debugger, and each one dispatches an
//! operation through [`crate::ops::dispatch`] — **the same function the key handlers call**.
//! There is no second implementation of anything.
//!
//! # What a command looks like
//!
//! ```text
//! blueprint/operation_list     — every operation, its schema, and how it is undone
//! blueprint/operation_apply    — run one, by name, with its parameters
//! blueprint/operation_preview  — what one would change, and nothing changed
//! blueprint/oplog_read         — the log, as lines
//! ```
//!
//! **The names are `blueprint/`-prefixed because the debugger reserves its own.** A command that
//! took a name the debugger used would be refused at registration — and it would be refused by a
//! **panic**, so the name is checked by `tests/operations_have_two_front_ends.rs`.
//!
//! # The shape of an apply
//!
//! **A preview is the default for an operation that changes the map's own shape**, because
//! resizing a map is wide in scope: it moves the ground every piece stands on. **An agent that
//! means it passes `dry_run: false`.**
//!
//! **Every apply returns the operation's id**, so the agent can cite it when it presents the
//! change and the human can revert by it.

use bevy::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use blueprint_model::descriptor::{Axis, By, Confidence, Descriptor};
use crate::ops::{self, Ctx, Source};

/// **The parameters of `blueprint/operation_apply`.**
///
/// **Everything in one struct**, and `deny_unknown_fields`, so a typo is a refusal rather than a
/// field silently ignored. An agent that misspelled `parameters` would otherwise be told it had
/// applied an operation with no parameters, and it would believe it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyParams {
    /// **Which operation.**
    pub operation: String,
    /// **Its parameters**, as the operation's own schema describes them.
    #[serde(default)]
    pub parameters: Value,
    /// **Whether to actually do it.** `true` previews and changes nothing.
    ///
    /// **The default is `true` here and `false` on the MCP tool**, and the difference is
    /// deliberate. **The BRP surface is a raw door**, and a raw door that changed the editor by
    /// default would be a door an agent could fall into; **the MCP tool is the door with a
    /// description in front of it**, and an agent that reads it knows what it is asking for.
    #[serde(default = "yes")]
    pub dry_run: bool,
}

/// **The parameters of `blueprint/operation_undo`.**
///
/// **`deny_unknown_fields`, and `dry_run` defaults to `true`**, for the reason [`ApplyParams`]
/// gives: this is the raw door, and the MCP tool is the one with a description in front of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoParams {
    /// **The change to take back**, by its operation id. `None`: the newest one not yet taken back.
    #[serde(default)]
    pub operation_id: Option<String>,
    /// **Take back the whole presented turn (E-084)**, newest change first, instead of one logged
    /// change.
    ///
    /// **A flag rather than making the id-less form follow the stack.** An undo on the *log* is well
    /// defined with no presentation, survives a door switching, and is what `blueprint_read_oplog`
    /// lists; making it silently depend on a UI resource would make one call mean two things on two
    /// screens. The person's Cmd+Z has always meant "the turn", so this gives the agent's door the
    /// same verb rather than changing what its existing one says.
    ///
    /// Refused when nothing has been presented — the turn is a thing the agent declared, and with no
    /// declaration there is nothing to take back as one.
    #[serde(default)]
    pub turn: bool,
    /// **Whether to preview.** `true` changes nothing.
    #[serde(default = "yes")]
    pub dry_run: bool,
}

/// **`blueprint/agent_guide` — the person's and the project's layers of an agent's guide** (#347, AG-02;
/// #348, AG-03).
///
/// **The editor composes the two layers because it holds both things they hang off**: the open project,
/// whose `.dark_factory/AGENTS.md` travels with it, and the person's own directory. The MCP server puts
/// its shipped layer first and reads no file itself — so a server started with `--project` serves the
/// same guide the editor has, and there is one reader of both paths.
///
/// **Both files are read here, on each call**, so an edit is picked up the next time an agent asks.
/// A missing file is an absent layer; a file that cannot be read, is not UTF-8 or is over
/// `GUIDE_MAX_BYTES` is left out and named in `problems` — never truncated.
///
/// **The project's layer needs the person's trust** (AG-03). Untrusted, it is one line in `withheld`
/// and the text never reaches the agent; the question is raised in the editor's modal, and answering
/// **Allow this guide** serves it. **"Not now" holds for that content for the session**, so an agent that
/// asks at the start of every task does not re-ask a question the person already answered.
///
/// **A problem also reaches the person's status line**, because a person who wrote a guide that is not
/// being served is the only one who can fix it.
fn agent_guide(
    _: In<serde_json::Value>,
    project: Option<Res<crate::project::Project>>,
    user: Option<Res<crate::agent_guide::UserGuideFile>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    state: Option<ResMut<crate::editor::EditorState>>,
) -> Result<Value, String> {
    // **The Projects home is not an open project.** The menu's folder is a card being looked at, not a
    // project whose guide an agent is following, so the project layer is absent there and only the
    // person's is served.
    let Some(mut state) = state else {
        let composed = crate::agent_guide::compose(project.as_deref(), user.as_deref(), store_root.as_deref(), None);
        return Ok(crate::agent_guide::json(&composed));
    };
    let composed = crate::agent_guide::serve(&mut state, project.as_deref(), user.as_deref(), store_root.as_deref());
    for problem in &composed.guide.problems {
        // **The same sentence each time, folded into one row by [`crate::chrome::Status`]**: an agent asks
        // at the start of every task, and a guide that stays broken would otherwise push the same line on
        // each ask.
        state.status.raise("agent guide: ", problem.clone());
    }
    if let Some(trouble) = &composed.trouble {
        state.status.problem(format!("agent guide: {trouble}"));
    }
    Ok(crate::agent_guide::json(&composed))
}

/// **`blueprint/style` — the style of one place, as an agent should read it** (SG-02, #401).
///
/// **The chain, with the person's trust.** The game's files first, then the region's, the level's and the area's
/// that holds `at`, each place's `style.md` and the file for `topic`; the most specific place comes last. A style
/// file is prompt text fed to an agent that has a shell, so one the person has not allowed is withheld — one line in
/// its place, never its text — and the question is raised in the editor (`Asked::TrustGuide`, the guide's). The
/// pictures a served file cites are named with their captions and the files they resolve to; the MCP server reads
/// them, and attaches at most `STYLE_IMAGES_MAX` of at most `STYLE_IMAGE_MAX_BYTES` each.
///
/// **A request that names nothing real is refused with the reason**, never guessed at. **Read on every call**, so an
/// edit to a style file is in the next answer.
fn style(
    In(p): In<StyleParams>,
    project: Option<Res<crate::project::Project>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    state: Option<ResMut<crate::editor::EditorState>>,
    mut served: Option<ResMut<crate::style_followed::StyleServed>>,
) -> Result<Value, String> {
    let Some(project) = project else {
        return Err("no project is open, so there is no style to read.".to_owned());
    };
    let Some(mut state) = state else {
        return Err("this editor holds no state, so the person's trust cannot be asked about a style file.".to_owned());
    };
    let request = blueprint_model::style::Request { map: p.map, at: p.at.map(|[x, z]| (x, z)), topic: p.topic };
    let (answer, served_pages) = crate::agent_guide::serve_style(&mut state, &project, store_root.as_deref(), &request)?;
    if let Some(trouble) = &answer.trouble {
        state.status.problem(format!("style: {trouble}"));
    }
    // **What was served is what a hand-back may cite** (SG-09, #408): each page, as the text that was trust-checked and served (never read again from disk).
    if let Some(served) = served.as_mut() {
        for (path, text) in served_pages {
            served.record(&project.root, &path, text);
        }
    }
    Ok(answer.json())
}

/// **`true`, the default for the fields that mean "yes".**
fn yes() -> bool {
    true
}

/// **The parameters of `blueprint/wish`** (#353).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WishParams {
    /// **The hand-back the wish follows**: a presentation's id, or a resolved note's.
    pub after: AfterRef,
    /// What the task was.
    pub task: String,
    /// What cost steps.
    pub hardship: String,
    /// The single tool that would most have helped: its name and one sentence.
    pub tool: String,
    /// A call to that tool, as the agent would like to write it.
    pub example_call: String,
}

/// **Which hand-back a wish follows.**
///
/// **Two kinds, and the difference is where the hand-back lives**: a presentation is the editor's
/// question with a Keep / Undo answer, and a note is a person's report that an agent worked and
/// resolved. Both end a task, so both can carry a wish.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "lowercase")]
pub enum AfterRef {
    /// A presentation, by its id (`present-1`).
    Presentation(String),
    /// A note the agent resolved, by its id (`n3`).
    Note(String),
}

impl AfterRef {
    /// **The id as the wish records it** — the bare presentation or note id, with the kind dropped.
    ///
    /// A wish's `after` is one string, so this is what the queue's one-wish-per-hand-back rule
    /// compares and what `blueprint_state` hands back; which *kind* of hand-back it was is the
    /// caller's knowledge, from the parameter it matched.
    fn recorded_id(&self) -> String {
        match self {
            AfterRef::Presentation(id) | AfterRef::Note(id) => id.clone(),
        }
    }
}

/// **The parameters of `blueprint/lesson`** (AG-06, #351).
///
/// A lesson is one line for the project's guide, learned from the task just handed back. **The call
/// queues it and writes nothing**: only a person's Keep appends the line.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonParams {
    /// **The hand-back the lesson follows**: a presentation's id, or a resolved note's.
    pub after: AfterRef,
    /// The one line the guide gains.
    pub lesson: String,
    /// Why it is worth the line.
    pub why: String,
}

/// **The parameters of `blueprint/style_propose`** (SG-07, #406).
///
/// A change to a style page that an agent may not write itself (a game or region page), put in front of the person. **The call queues it and
/// writes nothing**: only a person's Keep writes.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleProposeParams {
    /// The page, relative to the project root: `design/style.md`.
    pub path: String,
    /// Small edits of the page, in order, each `find` exactly once in the text the one before left.
    pub edits: Vec<crate::ops_design::TextEdit>,
    /// Why the page should say this, one sentence.
    pub why: String,
}

/// **The parameters of `blueprint/style`** (SG-02, #401).
///
/// Every field is optional: with no `map` the answer is the game's files alone.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleParams {
    /// **A map of the project**, by name.
    #[serde(default)]
    pub map: Option<String>,
    /// **A point on that map**, `[x, z]` in map metres: the area that holds it closes the chain.
    #[serde(default)]
    pub at: Option<[f32; 2]>,
    /// **A topic the game states**: `dialogue`, `sound`, `ui`.
    #[serde(default)]
    pub topic: Option<String>,
}

/// **The parameters of `blueprint/operation_preview`.**
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewParams {
    /// **Which operation.**
    pub operation: String,
    /// **Its parameters.**
    #[serde(default)]
    pub parameters: Value,
}

/// **The parameters of `blueprint/oplog_read`.**
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogParams {
    /// **Read from this sequence number on.** `0` is the beginning.
    #[serde(default)]
    pub since_seq: u64,
    /// **How many entries at most.**
    #[serde(default = "fifty")]
    pub limit: usize,
    /// **The thing whose own history is asked for** (#712): a placement id, a grid cell `[x, z]`, or a
    /// world region `[x0, z0, x1, z1]` in map metres. Absent is the flat list, newest last, unchanged.
    #[serde(default)]
    pub object: Option<Value>,
}

/// **Fifty entries, which is a screenful.**
fn fifty() -> usize {
    50
}

/// **Build a context from the editor's own resources.**
///
/// **The two `Option`s, and why they are options.** A map door has an open map and a kit door
/// does not, and a project is present in both — but the resources are `Option` in the signature
/// because a command can be called in a state where one is missing, and **a missing resource must
/// be a refusal and not a panic**. `CLAUDE.md` says it: *"A missing `Res<T>` panics its system."*
fn context(
    project: Option<ResMut<crate::project::Project>>,
    open: Option<ResMut<crate::project::OpenMap>>,
    menu: Option<Res<crate::project_assets::PointedAt>>,
) -> Ctx {
    Ctx {
        view: None, trust_file: None, decisions: None,
        // **Cloned out, because the context owns what it carries.** The reason is the registry:
        // a trait with a lifetime on its methods cannot be a `dyn`, and the registry has to be a
        // `dyn` because a list of operations is looked up by name. One copy of a map's settings
        // is a price worth paying for that.
        project: project.map(|p| p.into_inner().clone()),
        // **The menu's root, while the menu is the screen that is up.** There is no `Project`
        // resource until a door opens, so without this every `blueprint/…` command refused on the one
        // screen where a project is chosen — including `map_create`, which is how a map gets made
        // before any door exists.
        root: menu.map(|m| m.root.clone()),
        open: open.map(|o| o.into_inner().clone()),
        source: Source::Agent,
        session: crate::ops::session_id(),
        proposal: None,
    }
}

/// **The context, built from the editor's own resources, and the resources back afterwards.**
///
/// **The change has to land in the RUNNING editor, and not only in the file.** A context that
/// holds a *copy* means the operation edits the copy, writes the file, and the editor's own map
/// is untouched — so the screen shows the old settings until the watcher notices the file, up to
/// a quarter of a second later, and any edit the author makes in that window is thrown away when
/// the watcher swaps the map in.
///
/// **So the context is built from clones and the result is written back**, which is the same
/// thing the UI path does with the map it owns: the operation's answer *is* the editor's new
/// state.
///
/// **`ResMut::into_inner` hands back a borrow, not the value** — so the value is cloned out and
/// the changed one is cloned back. **The clone is the price of the registry's `dyn`**, and it is
/// paid once per operation rather than once per frame.
pub(crate) fn take(
    project: &Option<ResMut<crate::project::Project>>,
    open: &Option<ResMut<crate::project::OpenMap>>,
) -> Ctx {
    Ctx {
        view: None, trust_file: None, decisions: None,
        project: project.as_deref().cloned(),
        root: None,
        open: open.as_deref().cloned(),
        source: Source::Agent,
        session: crate::ops::session_id(),
        proposal: None,
    }
}

/// **Carry the standing proposal between the context and the editor's `Proposal` resource.**
///
/// A layout proposal is not map data, so it travels in [`Ctx`] rather than in `OpenMap` — and that
/// means the two front ends have to move it across by hand, the way they move the map. Before the
/// dispatch it is taken out of the resource (`dry_run` clones instead, because a preview must not
/// change anything); after it, whatever the context holds is written back.
///
/// **Only the three layout operations are touched**, and that is deliberate: a `placement_set_yaw`
/// that overwrote the resource with `None` would silently throw away a layout standing on screen,
/// which is the kind of second-order loss this codebase keeps having to fix.
///
/// **Every write is compared first.** Storing the same `Option<Proposed>` through `as_deref_mut`
/// marks the resource changed, and `tests/no_system_writes_every_frame.rs` fails on a system that
/// writes what it did not change.
pub(crate) fn carry_proposal(
    name: &str,
    ctx_proposal: Option<crate::editor::Proposed>,
    proposal: Option<&mut crate::editor::Proposal>,
    clock: Option<&mut crate::editor::ProposalClock>,
) {
    if !matches!(name, "layout_propose" | "layout_accept" | "layout_discard") {
        return;
    }
    let (Some(proposal), Some(clock)) = (proposal, clock) else {
        return;
    };
    // **A fresh proposal gets a fresh generation**, so `sync_proposal_ghosts` can tell a second
    // layout from the first one even when they are the same length.
    let fresh = ctx_proposal.map(|mut p| {
        p.generation = clock.tick();
        p
    });
    if proposal.0 != fresh {
        proposal.0 = fresh;
    }
}

/// **Put the operation's map back into the editor's own resource.**
///
/// **The map, and the rules when an operation changed them.** Most operations read the library and
/// write the file and leave the project alone; a rename is the one that rewrites `rules.yaml`.
pub(crate) fn put_back(
    project: &mut Option<ResMut<crate::project::Project>>,
    open: &mut Option<ResMut<crate::project::OpenMap>>,
    ctx: Ctx,
) {
    // **The rules too, and only when they changed.** A rename rewrites `rules.yaml`'s examples, and
    // the editor reads the rules it generates from out of the Project resource, so a change that
    // stayed in the clone would leave the next generate reading a map the rename had removed. The
    // comparison comes first: writing through `as_deref_mut` marks the resource changed, and most
    // operations change no rules.
    if let Some(fresh) = ctx.project.as_ref().map(|p| p.rules.clone())
        && project.as_deref().is_some_and(|p| p.rules != fresh)
        && let Some(handle) = project.as_deref_mut()
    {
        handle.rules = fresh;
    }
    // **The library too, when an operation changed it** (E-042). `commit_measured` writes the
    // library and the layers the Map draws from it, so a label kept only in the clone would be on
    // disk and not on screen. Compared first, for the reason the rules are: most operations change
    // no library, and writing through `as_deref_mut` marks the resource changed.
    //
    // **This is also what repaints the kit pane, and no extra trigger is needed (E-048).**
    // `adopt_library` writes through `as_deref_mut`, which marks `Project` changed, and
    // `tiles::rebuild_detail` runs on `resource_exists_and_changed::<Project>`. Measured with the
    // `LabelGeneration` bump below removed: the `KIND` chip block still repainted (9,521 px), so a
    // second trigger would be a second answer to a question already answered.
    if let Some(fresh) = ctx.project.as_ref()
        && project
            .as_deref()
            .is_some_and(|p| p.measured != fresh.measured || p.policy != fresh.policy)
        && let Some(handle) = project.as_deref_mut()
    {
        crate::editor::adopt_library(handle, fresh);
    }
    // **The vocabulary too** (E-002, #129 slice 11): `vocab_add_token` appends to `vocab.yaml` and
    // re-resolves the masks in the clone, and the editor's own copy must say so or the chips would
    // not show the token and a piece could not wear it. Compared first, like the library.
    if let Some(fresh) = ctx.project.as_ref()
        && project.as_deref().is_some_and(|p| p.vocab != fresh.vocab)
        && let Some(handle) = project.as_deref_mut()
    {
        handle.vocab = fresh.vocab.clone();
        handle.masks = fresh.masks.clone();
    }
    // **The compositions too** (E-072): `composition_define` writes `compositions.yaml` through the
    // clone's project, and the editor's own copy must say so or the next define would not see it.
    // Compared first, like the rules and the library.
    if let Some(fresh) = ctx.project.as_ref()
        && project.as_deref().is_some_and(|p| p.compositions != fresh.compositions)
        && let Some(handle) = project.as_deref_mut()
    {
        handle.compositions = fresh.compositions.clone();
    }
    if let Some(fresh) = ctx.open
        && let Some(handle) = open.as_deref_mut()
    {
        *handle = fresh;
    }
}

/// **`blueprint/pointer` — where the cursor is, and how far down the input chain it has got.**
///
/// Three passes lost time to a live drag that does nothing while a headless one works, and every
/// attempt ended at the same wall: the editor's input state is **not observable over BRP**. Measured on
/// a running editor: `PointerLocation` came back `{}`, and no `bevy_fairy` resource was reflectable, so
/// a pass could not tell whether the recorder's cursor arrived, whether `view::Pointer` held a
/// position, or whether the picker had a location — the three facts that decide the question.
///
/// Each part answers a different question, and a drag that does nothing is one of them being wrong:
///
/// * `cursor` — what [`crate::view::Pointer`] decided, which is the crate's one answer to "where is the
///   cursor" (it reads the injected cursor through `bevy_fairy`, not the window);
/// * `target` and `position` — what `bevy_picking` was actually given, which is what its backend tests;
/// * `over_ui` — the layout's own answer, which is a *different* question from the picker's.
pub fn pointer_payload(
    cursor: Option<Vec2>,
    location: Option<(String, Vec2)>,
    over_ui: bool,
) -> Value {
    let at = |p: Vec2| json!([p.x, p.y]);
    json!({
        "cursor": cursor.map(at),
        "target": location.as_ref().map(|(t, _)| t.clone()),
        "position": location.map(|(_, p)| at(p)),
        "over_ui": over_ui,
    })
}

/// **`blueprint/jobs_stop` — ask a background job to stop** (UI-22, #223).
///
/// **The same request the band's popover makes**, so an agent is not a second kind of person: the
/// producer polls the same flag at the same seam. It answers what is left running, so a caller can see
/// the request land rather than guessing — a stop takes effect at the producer's next seam, not inside
/// this call.
///
/// Refuses on a key nobody is running, because "stopped nothing" and "stopped the bake" must not read
/// alike; the answer names what *is* running so the caller can pick.
fn jobs_stop(In(params): In<Value>, jobs: Option<Res<crate::jobs::Jobs>>) -> Result<Value, String> {
    let Some(jobs) = jobs else {
        return Err("this editor has no job record (no JobsPlugin)".to_owned());
    };
    let key = params.get("key").and_then(|k| k.as_str()).ok_or("pass key, the job to stop")?;
    let running = jobs.snapshot();
    let Some((found, _)) = running.iter().find(|(k, _)| *k == key) else {
        return Ok(json!({
            "outcome": "refused",
            "reason": format!("no job named `{key}` is running; the request would stop nothing"),
            "running": running.iter().map(|(k, job)| json!({"key": k, "title": job.title})).collect::<Vec<_>>(),
        }));
    };
    jobs.request_cancel(found);
    Ok(json!({
        "outcome": "asked",
        "key": found,
        // Said plainly, because a caller that assumed the job was gone would read the next answer wrong.
        "note": "the producer stops at its own next seam; read blueprint_state.jobs to see it go",
        "running": running.len(),
    }))
}

/// **`blueprint/pointer` — read the input chain.** See [`pointer_payload`] for what each part means.
fn pointer(
    _: In<Value>,
    cursor: Option<Res<crate::view::Pointer>>,
    over_ui: Option<Res<crate::view::OverUi>>,
    state: Option<Res<bevy::picking::events::PointerState>>,
    pointers: Query<&bevy::picking::pointer::PointerLocation>,
) -> Result<Value, String> {
    use bevy::picking::pointer::{PointerButton, PointerId};
    let location = pointers
        .iter()
        .find_map(|l| l.location().map(|l| (format!("{:?}", l.target), l.position)));
    let buttons = state
        .as_ref()
        .and_then(|s| s.get(PointerId::Mouse, PointerButton::Primary))
        .map(|b| (b.pressing.len(), b.dragging.len()));
    Ok(pointer_payload_with_buttons(
        cursor.and_then(|c| c.0),
        location,
        over_ui.is_some_and(|o| o.0),
        buttons,
    ))
}

/// **The parameters of `blueprint/ui_style_inspect`**: a point in surface pixels, or neither coordinate for the
/// pointer's own; or the `job` of a reading of the art under the words that an earlier call started.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiStyleInspectParams {
    /// Surface pixels from the window's left edge.
    #[serde(default)]
    pub x: Option<f32>,
    /// Surface pixels from the window's top edge.
    #[serde(default)]
    pub y: Option<f32>,
    /// Read the art under the node's words: `false` answers the style alone. Absent is `true`.
    #[serde(default)]
    pub art: Option<bool>,
    /// The `art.job` an earlier call answered `reading` with: ask again for that reading. Not with a point.
    #[serde(default)]
    pub job: Option<u64>,
}

/// **`blueprint/ui_style_inspect` — why the editor's chrome looks the way it does at a point** (the style
/// inspector's answer, `crate::style_inspect`): the topmost classed node there, its classes, each style sheet
/// rule that matches it with the layer and line that wrote it, and what they add up to; and **the art under its
/// words** (`crate::art_under`): the picture behind the text block with the node hidden for a few frames, its
/// luminance percentiles, a texture figure and a verdict. The picture is late, so the first call answers
/// `art.state: reading` and a `job`; the same call with that `job` answers it once it is `done`.
pub fn ui_style_inspect(In(p): In<UiStyleInspectParams>, world: &mut World) -> Result<Value, String> {
    let (entity, art) = match p.job {
        Some(job) => {
            if p.x.is_some() || p.y.is_some() || p.art.is_some() {
                return Err("pass a job, or a point: a reading is asked for by its job alone".to_owned());
            }
            let (entity, state) = crate::art_under::state_of(world, job)
                .ok_or_else(|| format!("no reading {job}: it is not the one in flight or the last to finish; ask again at the point"))?;
            (entity, Some(state))
        }
        None => {
            let at = match (p.x, p.y) {
                (Some(x), Some(y)) => Vec2::new(x, y),
                (None, None) => world
                    .get_resource::<crate::view::Pointer>()
                    .and_then(|pointer| pointer.0)
                    .ok_or("the pointer is not over the window: pass x and y in surface pixels")?,
                _ => return Err("pass both x and y in surface pixels, or neither for the pointer's own point".to_owned()),
            };
            (crate::style_inspect::node_at(world, at)?, None)
        }
    };
    // **The style is read before the node is hidden**, and a refusal to inspect never blinks it.
    let inspection = crate::style_inspect::inspect(world, entity)?;
    let art = match art {
        Some(state) => Some(state),
        None if p.art.unwrap_or(true) => Some(crate::art_under::begin(world, entity)),
        None => None,
    };
    let mut answer = serde_json::to_value(&inspection).map_err(|e| format!("the answer did not serialise: {e}"))?;
    if let (Some(state), Some(fields)) = (art, answer.as_object_mut()) {
        fields.insert("art".to_owned(), serde_json::to_value(&state).map_err(|e| format!("the art did not serialise: {e}"))?);
    }
    Ok(answer)
}

/// **The parameters of `blueprint/relaunch_editor`**: the asking agent's tab token (`DARK_FACTORY_AGENT_TOKEN`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelaunchParams {
    /// The token the editor minted for the tab the asking agent runs in.
    pub token: String,
}

/// **`blueprint/relaunch_editor` — start the build the editor development agent just made, and restore the agent in it**
/// (`crate::relaunch`). Refused, saying why, for any other tab, an agent with no session yet, or no new build.
fn relaunch_editor(In(p): In<RelaunchParams>, world: &mut World) -> Result<Value, String> {
    crate::relaunch::request(world, &p.token)
}

/// **`blueprint/project_root` — which project the editor has open.**
///
/// **A read, and the one fact the MCP server cannot know for itself.** The server is told a
/// project on the command line and the editor knows which one it has open, and **the two have to
/// be the same** or a change lands in the wrong place.
fn project_root(
    _: In<serde_json::Value>,
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    menu: Option<Res<crate::project_assets::PointedAt>>,
) -> Result<Value, String> {
    // **The menu's root counts.** The menu is the screen you are on before a door, and it knows
    // which directory it is about — so the server's own "are we pointed at the same project" check
    // can pass there, and `map_create` can be reached before any door is open. Without this the
    // whole agent surface refused on the one screen where a project is chosen.
    let Some(project) = project else {
        if let Some(menu) = menu {
            // **No `screen` here** (#601): this answers which root the editor is pointed at, and the
            // screen is `blueprint/state.screen`'s one fact. The `"project"` this used to say was the
            // menu root's kind, not a screen name — the field was a fourth spelling of a screen and it
            // did not agree with the other three.
            return Ok(json!({
                "project_root": menu.root.to_string_lossy(),
                "map": serde_json::Value::Null,
            }));
        }
        return Err("no project is open.".to_owned());
    };
    // **The open map's name, while a map is open.** A rename changes the open map and not the
    // project's name; the project's is only brought up to date on a switching. Without this an agent
    // asking which map is open is told the name the author has already replaced.
    let map = open
        .map(|o| o.map.name.clone())
        .or_else(|| project.open_map_name.clone());
    Ok(json!({
        "project_root": project.root.to_string_lossy(),
        "map": map,
    }))
}

/// **`blueprint/agent_hello` — an agent a terminal tab started finished its MCP handshake**
/// (`terminal_agent`).
fn agent_hello(
    In(params): In<Value>,
    mut terminal: ResMut<crate::terminal::Terminal>,
    time: Res<Time<Real>>,
    activity: Option<ResMut<crate::night_shift::AgentActivity>>,
    mut client: Option<ResMut<crate::present::AgentClient>>,
    mut served: Option<ResMut<crate::style_followed::StyleServed>>,
) -> Result<Value, String> {
    if let Some(mut activity) = activity {
        activity.hear("agent_hello", time.elapsed_secs_f64());
    }
    // **A client that says hello is a new agent**: what an earlier one was served is not what this one read, so it asks `blueprint_style` again before it cites a line.
    if let Some(served) = served.as_mut() {
        served.clear();
    }
    // **Who is talking**, kept for the session so a wish can carry it without the agent retyping
    // it (#353). `client` is the handshake's own `{name, version}`; a server that sent none is not
    // recorded as a client with no name.
    if let Some(client) = client.as_mut()
        && let Some(said) = params.get("client").and_then(|c| c.as_object())
        && let (Some(name), Some(version)) = (
            said.get("name").and_then(|n| n.as_str()),
            said.get("version").and_then(|v| v.as_str()),
        )
    {
        client.0 = Some(crate::present::ClientName { name: name.to_owned(), version: version.to_owned() });
    }
    crate::terminal_agent::agent_hello(&mut terminal, &params, time.elapsed_secs_f64())
}

/// **The parameters of `blueprint/agent_setup`** (BM-02, #412).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSetupParams {
    /// **Arguments the launched MCP server is given**, in addition to `--project`. `--hide-tools` is
    /// what a benchmark arm uses, so the server does not serve them at all.
    #[serde(default)]
    pub server_args: Vec<String>,
}

/// **`blueprint/agent_setup` — the MCP config a person's agent is handed, with a fresh token.**
///
/// **One way to connect an agent.** The terminal tab writes this config from
/// [`crate::terminal_agent::mcp_config`] and types a harness at its shell; a benchmark launches a harness
/// with the same text, so a change to how agents find the editor cannot leave one of them pointing at a
/// stale path. The token is fresh per call, so two launches are two agents to the editor, and the changes
/// each one makes are attributed to it.
///
/// **Refused when this editor cannot hand an agent its tools at all** — no `AgentSetup` (a test harness,
/// or a binary started without one), no remote port, or no server binary beside this one — naming which,
/// because a benchmark that silently launched an agent at nothing would report the agent's failure.
fn agent_setup(
    In(p): In<AgentSetupParams>,
    setup: Option<Res<crate::terminal_agent::AgentSetup>>,
    project: Option<Res<crate::project::Project>>,
) -> Result<Value, String> {
    let Some(setup) = setup else {
        return Err("this editor was started without an agent setup, so it cannot hand an agent its tools".to_owned());
    };
    let Some(port) = setup.port else {
        return Err("this build has no remote protocol (the debugger feature), so no agent can reach the editor".to_owned());
    };
    if !setup.server.is_file() {
        return Err(format!(
            "the tools server is not at {}: build it with cargo build -p {}",
            setup.server.display(),
            crate::terminal_agent::MCP_BINARY
        ));
    }
    // **Fresh per call**: two launches are two agents, and the editor tells their work apart by this.
    let token = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let root = project.as_ref().map(|p| p.root.clone());
    let config = crate::terminal_agent::mcp_config(&setup.server, port, &token, root.as_deref(), &p.server_args);
    Ok(json!({
        "token": token,
        "port": port,
        "server": setup.server,
        "project": root,
        "config": config,
    }))
}

/// **`blueprint/self_test_result` — what `blueprint_self_test` found**, for its tab's card.
fn self_test_result(In(params): In<Value>, mut terminal: ResMut<crate::terminal::Terminal>) -> Result<Value, String> {
    crate::terminal_agent::self_test_result(&mut terminal, &params)
}

/// **`blueprint/agent_session` — the omp session an agent tab is in**, from the extension Dark Factory writes beside the tools
/// config (`terminal_agent::OMP_EXTENSION_SOURCE`), so the next launch can resume it (`agent_resume`).
fn agent_session(In(params): In<Value>, mut terminal: ResMut<crate::terminal::Terminal>) -> Result<Value, String> {
    crate::terminal_agent::agent_session(&mut terminal, &params)
}

/// **The parameters of `blueprint/project_open`.** The MCP server's `blueprint_open_project` forwards exactly these
/// (`a_tools_body_names_every_field`).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectOpenParams {
    /// The project folder: one with an `assets/blueprint` folder.
    pub root: String,
    /// A map to open it on; without one, the project's own first screen.
    #[serde(default)]
    pub map: Option<String>,
}

/// **`blueprint/project_open` — open a project from any screen, the Projects home included** (#306).
///
/// The same way in as the command line and the launcher (`project_assets::open_project`), queued for the end of this
/// frame because it changes the screen. The folder is checked here, so a folder that is not a project is refused with
/// the launcher's own sentence before anything moves.
fn project_open(In(params): In<Value>, mut commands: Commands) -> Result<Value, String> {
    let p: ProjectOpenParams = serde_json::from_value(params).map_err(|e| format!("pass root (a project folder) and, optionally, map: {e}"))?;
    let root = crate::launcher::check_project(std::path::Path::new(&p.root))?;
    let answer = json!({"opening": root.to_string_lossy(), "map": p.map});
    let map = p.map;
    commands.queue(move |world: &mut World| {
        if let Err(e) = crate::project_assets::open_project(world, &root, map.as_deref()) {
            error!("cannot open {}: {e}", root.display());
        }
    });
    Ok(answer)
}

/// **One node's rect in logical px**: where its top-left is drawn, and how big it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// **The viewport's rect and the window's**, the two numbers behind the art's share of the window (#665),
/// **and that share** (#669).
///
/// `viewport` is the node carrying [`crate::chrome::ViewportSlot`] — the hole
/// `surface::fit_viewport_to_frame` hands the map camera — and `window` is the largest UI root, which in this
/// shell is the root the window sized ([`measure_rects`]). Both are `[x, y, w, h]`: the
/// top-left corner and the size, in logical px, origin at the window's top left; `null` before the first
/// layout, so a caller can tell "not laid out yet" from "zero". `art_share` is [`art_share`] of the two —
/// the number the status band's `Art` control reads (`shell_view::ArtShare`), so the label and the state
/// cannot disagree.
///
/// **A caller with no overlays known** reads this form, which is [`the_rects_floating`] with none: the two
/// rects and their share, and `art_share_net` equal to `art_share` because nothing floats. The editor itself
/// always has something that might float, so it reads that form with its [`crate::chrome::Floats`] nodes.
pub fn the_rects(viewport: Option<NodeRect>, window: Option<NodeRect>) -> serde_json::Value {
    the_rects_floating(viewport, window, &[])
}

/// **[`the_rects`], with what floats over the art** (NS-25, #727): the same two rects and `art_share`, plus
/// `art_share_net` — [`art_share_net`] of the three. Exact, because the net is the union of the floating
/// rects by coordinate compression, not a sum that counts an overlap twice.
pub fn the_rects_floating(viewport: Option<NodeRect>, window: Option<NodeRect>, floating: &[NodeRect]) -> serde_json::Value {
    let at = |r: Option<NodeRect>| {
        r.map_or(serde_json::Value::Null, |r| json!([r.x, r.y, r.w, r.h]))
    };
    json!({
        "viewport": at(viewport),
        "window": at(window),
        "art_share": art_share(viewport, window),
        "art_share_net": art_share_net(viewport, window, floating),
    })
}

/// **The art's share of the window** (#669): the viewport's area over the window's, a fraction from 0
/// to 1. `None` until both are laid out, and for a window of no area, so "not measured" is never `0`.
pub fn art_share(viewport: Option<NodeRect>, window: Option<NodeRect>) -> Option<f32> {
    let (viewport, window) = (viewport?, window?);
    let whole = window.w * window.h;
    (whole > 0.0).then(|| viewport.w * viewport.h / whole)
}

/// **The art's share of the window net of what floats over it** (NS-25, #727): the viewport's area less the
/// union of `floating` clipped to the viewport, over the window's. It is `None` exactly when [`art_share`] is,
/// so the two readings are missing together and neither is ever a silent `0`.
///
/// **The union, not a sum.** Two chips over one another cover the art once; a sum would report the art smaller
/// than the person sees it, and the overlap is exactly the case a sweep over windows and overlay states meets.
/// The union is exact by coordinate compression: every rect's clipped edges become a grid, and each cell is
/// counted once when any rect covers its centre.
///
/// Jiang, Du, Lutteroth and Stuerzlinger 2019 ([10.1145/3290605.3300643](https://doi.org/10.1145/3290605.3300643))
/// is why an overlay is an order in which widgets are given up, and Gajos, Weld and Wobbrock 2010
/// ([10.1016/j.artint.2010.05.005](https://doi.org/10.1016/j.artint.2010.05.005)) why the sizes are chosen
/// rather than generated: the number this reports is what those choices cost the art.
pub fn art_share_net(viewport: Option<NodeRect>, window: Option<NodeRect>, floating: &[NodeRect]) -> Option<f32> {
    art_share(viewport, window)?;
    let (viewport, window) = (viewport?, window?);
    let covered = covered_area(viewport, floating);
    Some((viewport.w * viewport.h - covered).max(0.0) / (window.w * window.h))
}

/// **How much of `viewport` the `floating` rects cover between them**, in the same logical px: their union,
/// clipped to the viewport, by coordinate compression.
///
/// A rect with no area covers nothing; one wholly outside the viewport is dropped before the grid is built, so
/// a chip parked off the art costs the grid nothing.
fn covered_area(viewport: NodeRect, floating: &[NodeRect]) -> f32 {
    // **Clipped to the viewport first**: what a chip covers outside the art is not art.
    let (left, top) = (viewport.x, viewport.y);
    let (right, bottom) = (viewport.x + viewport.w, viewport.y + viewport.h);
    let clipped: Vec<(f32, f32, f32, f32)> = floating
        .iter()
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .map(|r| {
            (
                r.x.max(left),
                r.y.max(top),
                (r.x + r.w).min(right),
                (r.y + r.h).min(bottom),
            )
        })
        .filter(|(x0, y0, x1, y1)| x1 > x0 && y1 > y0)
        .collect();
    if clipped.is_empty() {
        return 0.0;
    }
    // **The grid the rects' own edges cut**: between two adjacent edges every rect is either wholly over a
    // cell or not over it at all, so one centre decides the cell.
    let mut xs: Vec<f32> = clipped.iter().flat_map(|(x0, _, x1, _)| [*x0, *x1]).collect();
    let mut ys: Vec<f32> = clipped.iter().flat_map(|(_, y0, _, y1)| [*y0, *y1]).collect();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    let mut area = 0.0;
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        if x1 <= x0 {
            continue;
        }
        let cx = (x0 + x1) * 0.5;
        for row in ys.windows(2) {
            let (y0, y1) = (row[0], row[1]);
            if y1 <= y0 {
                continue;
            }
            let cy = (y0 + y1) * 0.5;
            if clipped.iter().any(|(x0, y0, x1, y1)| cx > *x0 && cx < *x1 && cy > *y0 && cy < *y1) {
                area += (x1 - x0) * (y1 - y0);
            }
        }
    }
    area
}

/// **What [`measure_rects`] reads of a node**: its layout, where it is drawn, whether it is the viewport, and
/// whether it has a parent — `blueprint/state` and the status band's `Art` control query exactly this. The
/// last field is whether the node draws **out of the flow over the artwork** ([`crate::chrome::Floats`], NS-25,
/// #727), which `rects.art_share_net` subtracts from the art.
pub type RectNode = (
    &'static ComputedNode,
    &'static bevy::ui::UiGlobalTransform,
    Has<crate::chrome::ViewportSlot>,
    Has<ChildOf>,
    Has<crate::chrome::Floats>,
    Option<&'static bevy::prelude::InheritedVisibility>,
);

/// **What floats over the art, as rects** (NS-25, #727): every laid-out [`crate::chrome::Floats`] node the person
/// can see, in the same logical px as [`measure_rects`]'s two, so [`art_share_net`] subtracts like from like.
///
/// **A node nobody can see is not floating.** A chip that lays out to nothing covers no art, and neither does a
/// pill `note_card::place_note_markers` has hidden because its anchor does not project — the two ways a marker
/// stays in the tree while drawing nothing. Both are dropped here, so a hidden chip never flatters the art.
pub fn measure_floating<'a>(
    nodes: impl IntoIterator<Item = (&'a ComputedNode, &'a bevy::ui::UiGlobalTransform, bool, bool)>,
) -> Vec<NodeRect> {
    nodes
        .into_iter()
        .filter(|(_, _, floats, shown)| *floats && *shown)
        .map(|(node, at, _, _)| node_rect(node, at))
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .collect()
}

/// **Find the two rects among the laid-out nodes** (#665): the node marked [`crate::chrome::ViewportSlot`],
/// and the largest UI root — a node with no parent — by area. One function for `blueprint/state` and the
/// status band's `Art` control, so the two read one number (#669).
///
/// **A root, by area, and not the widest node** (#669). The widest node tied with every full-width bar —
/// the chrome bar, the status band and the body are as wide as the window — and the tie went to whichever
/// the query met first. A 31-px band read as the window gives a share of about ten times the window (very
/// likely the 1082% #665's review saw in one session in seven), and a full-width row of no height gives no
/// share at all, which is how the `Art` control's test caught it. The frame's root is as large as the window
/// and a root has nothing around it, so the largest root is the window; a tooltip or a toast, roots too, is smaller.
pub fn measure_rects<'a>(
    nodes: impl IntoIterator<Item = (&'a ComputedNode, &'a bevy::ui::UiGlobalTransform, bool, bool)>,
) -> (Option<NodeRect>, Option<NodeRect>) {
    let mut viewport: Option<NodeRect> = None;
    let mut window: Option<NodeRect> = None;
    for (node, at, is_viewport, has_parent) in nodes {
        let r = node_rect(node, at);
        if is_viewport {
            viewport = Some(r);
        } else if !has_parent && window.is_none_or(|largest| r.w * r.h > largest.w * largest.h) {
            window = Some(r);
        }
    }
    (viewport, window)
}

/// **One node's rect in logical px** — its laid-out size and where its top-left is drawn.
///
/// `UiGlobalTransform`'s translation is the node's **centre** in physical px (a full-window node reads
/// `[w/2, h/2]`), so the top-left is the centre less half the size (#665).
pub fn node_rect(node: &ComputedNode, at: &bevy::ui::UiGlobalTransform) -> NodeRect {
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    let top_left = at.translation * scale - size / 2.0;
    NodeRect { x: top_left.x, y: top_left.y, w: size.x, h: size.y }
}

/// The `frame` section of `blueprint/state`: nulls until a frame has been measured.
///
/// **The editor's own frame clock (E-011, #677)**, read off the frame profile's ring so there is one clock and not two:
/// `frame_ms` is the newest whole frame's wall time, head to next head, so a loaded machine, the extract and the
/// present all lengthen it; `busy_ms` is the same frame's main schedules (`First` to `Last`), which waiting on the
/// present does not lengthen. Read both: a high frame time with a low busy time is the machine or the present, the
/// reverse is the editor. `schedules` says which main schedule the busy time went to (#678).
fn frame_json(store: Option<&bevy::diagnostic::DiagnosticsStore>, profiler: Option<&crate::profile::Profiler>) -> Value {
    use bevy::diagnostic::FrameTimeDiagnosticsPlugin as F;
    let get = |p: &bevy::diagnostic::DiagnosticPath| {
        store.and_then(|s| s.get(p)).map(|d| (d.value(), d.average()))
    };
    let time = get(&F::FRAME_TIME);
    let fps = get(&F::FPS);
    // **`frame_ms` and `busy_ms` are one frame's two numbers** (#504, #677), the frame the panel draws: two clocks for one
    // frame is exactly the disagreement those issues are about. `frame_ms_smoothed` stays Bevy's, because the smoothed
    // figure is for a human reading a graph and not for holding anyone to a budget.
    let whole = profiler.and_then(|p| p.last_whole());
    json!({
        "frame_ms": whole.and_then(|frame| frame.wall_ms),
        "frame_ms_smoothed": time.and_then(|t| t.1),
        "fps": fps.and_then(|t| t.0),
        "busy_ms": whole.map(|frame| frame.busy_ms),
        "frame_count": store.and_then(|s| s.get(&F::FRAME_COUNT)).and_then(|d| d.value()),
        "schedules": whole.map(|frame| {
            frame.schedules.iter().map(|s| json!({"schedule": s.name(), "ms": s.ms})).collect::<Vec<_>>()
        }),
        // **Which systems the same frame spent it in** (#678, #541), heaviest first: the door's own on a switch's frame
        // (`profile::door_span`) and the ui layout's on every frame. Eight, so a switch's sweep and spawners fit.
        "systems": whole.map(|frame| {
            frame.systems.iter().take(8).map(|s| json!({"system": s.system, "ms": s.ms})).collect::<Vec<_>>()
        }),
        // **The heaviest span of the same frame**, named only while the panel is recording: an agent asking "which
        // system" gets the same sentence a person sees.
        "heaviest_span": whole
            .and_then(|frame| frame.heaviest().map(|span| json!({"system": span.system, "ms": span.ms, "frame": frame.number}))),
        "profile_recording": profiler.map(|p| p.recording()),
    })
}

/// **Everything an agent's call reaches besides the map**: the question standing in the way of a
/// write, the person's pause switch (UI-60, #246), the AGENT block's hearsay, and the camera that
/// follows the change (AF-02, #358).
///
/// **One bundle because the system takes sixteen parameters, and a seventeenth is not one.** The
/// follow lives here rather than in the signature because `operation_apply` is at the limit; the
/// alternative was a second bundle and two ways to name the same call's side effects.
#[derive(bevy::ecs::system::SystemParam)]
struct Gates<'w, 's> {
    /// **The labeller and the question it raises** (E-002, #129 slice 34): what `labels_suggest`, `labels_walk` and `labels_abandon`
    /// read and what carries their answers out, the same body a key's request uses. Its `confirm` is also what says a question is up.
    labeller: crate::labels::Labeller<'w>,
    pause: Option<Res<'w, crate::night_shift::AgentPause>>,
    /// **Whose hands the frame had** (UX-44, #766): an agent's `piece_select` says so, so what follows the person's selection
    /// (`inspector_follow`) does not move the shell for the Night Shift's.
    hands: Option<ResMut<'w, crate::hands::Hands>>,
    /// **What this pause has refused** (NS-09, #721): the refusal below is the only writer, so the count
    /// `blueprint_state.agent_writes.refused` shows is exactly the number of writes turned away since a
    /// person last turned the switch on.
    pause_refusals: Option<ResMut<'w, crate::night_shift::PauseRefusals>>,
    activity: Option<ResMut<'w, crate::night_shift::AgentActivity>>,
    time: Option<Res<'w, Time<Real>>>,
    /// **The camera the editor follows an agent's map change with**, asked for here so the request is
    /// raised where the agent comes in — never inside `dispatch`, where a person's key would raise one
    /// too and the camera would move under their hands.
    following: Option<ResMut<'w, crate::follow::Following>>,
    /// **The page a change off the map is on** (AF-03, #359), asked for here for `following`'s
    /// reason: the request is raised where the agent comes in, never inside `dispatch`.
    revealing: Option<ResMut<'w, crate::reveal::Revealing>>,
    /// **The editor's own view, for an operation that changes one** (E-002, #129): the grid's rung, the snip,
    /// the bench's ghost and the journal panel. A view verb with no view in hand is refused, and this door
    /// used to hand it none, so `tool_arm`, `view_cycle_grid`, `snip_arm` and `view_toggle_journal` were
    /// registered, listed for an agent, and refused every time it called them. Held here for `following`'s
    /// reason: `operation_apply` is at the limit of sixteen parameters.
    rung: Option<ResMut<'w, crate::editor::Rung>>,
    snip: Option<ResMut<'w, crate::snip::SnipEdit>>,
    ghost: Option<ResMut<'w, crate::anim_stage::BenchAb>>,
    journal: Query<'w, 's, &'static mut Node, With<crate::chrome::NotificationsOverlay>>,
    /// **The outliner's eye and locks** (UI-51, #237): what `placement_set_hidden`, `layer_set_visible` and
    /// `placement_set_locked` change, carried by the same view as the rest.
    eyes: Option<ResMut<'w, crate::outliner::Eyes>>,
    locks: Option<ResMut<'w, crate::outliner::Locks>>,
    /// **The composition picker's cursor** (E-002, #129 slice 22): what `composition_picker_walk` and
    /// `composition_picker_toggle` change, carried by the same view.
    picker: Option<ResMut<'w, crate::compose::picker::Picker>>,
    /// **The COMPOSE tab's cursors** (E-002, #129 slice 23): what `compose_walk`, `compose_focus` and
    /// `compose_carousel_step` change, carried by the same view.
    compose: Option<ResMut<'w, crate::compose::ComposeState>>,
    /// **The rig bench and the Tiles page's cursor** (E-002, #129 slice 24): what `rig_walk` and `tile_page_walk` change,
    /// carried by the same view.
    bench: Option<ResMut<'w, crate::anim_tab::BenchState>>,
    build: Option<ResMut<'w, crate::build::Build>>,
    /// **The rig bench's stage** (E-002, #129 slice 26): what `stage_play`, `stage_scrub` and `stage_camera` change,
    /// carried by the same view.
    scrub: Option<ResMut<'w, crate::anim_stage::BenchScrub>>,
    camera: Option<ResMut<'w, crate::anim_stage::BenchCamera>>,
    /// **The lattice grid's cursor** (E-002, #129 slice 27): what `lattice_cursor_step` changes, carried by the same view.
    cells: Option<ResMut<'w, crate::tiles::CellEdit>>,
    /// **The Tiles tab's history** (E-002, #129 slice 30): what `tile_history_step` steps, carried by the same view.
    tile_history: Option<ResMut<'w, crate::build::TileHistory>>,
    /// **The Map camera** (E-002, #129 slice 31): what `camera_pan` and `camera_turn` move, carried by the same view.
    rig: Option<ResMut<'w, crate::view::Rig>>,
    /// **The rig bench's measurements and the watcher's queue** (E-002, #129 slice 32): what `rig_check_all` reads (which rigs are
    /// measured) and asks (which to measure next), carried by the same view.
    reports: Option<ResMut<'w, crate::anim_watch::BenchReports>>,
    measure: Option<ResMut<'w, crate::anim_watch::MeasureQueue>>,
    /// **What a rig history step measures again and forgets** (E-002, #129 slice 35): the reports it invalidates and the bench's
    /// trial exclusions, carried by the same view.
    generation: Option<ResMut<'w, crate::anim_watch::BenchGeneration>>,
    exclude: Option<ResMut<'w, crate::anim_tab::AdoptExclude>>,
    /// **Where `right` lands** (E-002, #129 slice 37), read for `shelf_walk` and `shelf_focus` with the suggestions the labeller holds, as a
    /// key reads them.
    library_cursor: Option<Res<'w, crate::tiles::LibraryCursor>>,
    /// **The person's trust store, where it is**, for the operations that grant (`style_edit`): the [`crate::trusted::StoreRoot`] a test or the
    /// binary names, when the editor's state names no file.
    store_root: Option<Res<'w, crate::trusted::StoreRoot>>,
    /// **The turn ledger** (DL-01, #460), asked for here for `following`'s reason: `operation_apply` is at the limit of sixteen parameters.
    turns: Option<ResMut<'w, crate::turn_ledger::TurnLedger>>,
}

impl Gates<'_, '_> {
    /// **Where the person's trust store is, for the operations that grant**: the file the editor's state names, else the [`crate::trusted::StoreRoot`],
    /// else the user's data directory. `style_edit` reads it to refuse a page the person has not allowed, and writes it for the text it leaves.
    fn trust_file(&self, named: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
        crate::trusted::resolve(self.store_root.as_deref(), named).ok()
    }

    /// **The shelf as `shelf_walk` and `shelf_focus` read it** (E-002, #129 slice 37), for a call and a preview alike: the library and
    /// candidate lists as the Meshes or Tiles tab draws them. `None` on any other tab, so the operation is refused there.
    fn shelf_in(
        &self,
        mode: Option<crate::tiles::Mode>,
        project: Option<&crate::project::Project>,
        import: Option<&crate::tiles::ImportState>,
        filters: Option<&crate::filter::Filters>,
    ) -> Option<crate::ops_view::ShelfCursor> {
        use crate::tiles::Mode;
        let mode = mode.filter(|m| matches!(m, Mode::Meshes | Mode::Tiles))?;
        crate::tiles::shelf_cursor(
            project?,
            import?,
            filters?,
            self.labeller.suggestions()?,
            self.library_cursor.as_deref()?,
            mode == Mode::Tiles,
        )
        .into()
    }

    /// **The view an agent's call to a view operation changes**, as the editor holds it now: the tool from
    /// the editor's state, the rest from the resources a person's key reads.
    /// **The candidate list's folds and the filter box that has the keyboard** (E-002, #129 slice 25) are read from
    /// the caller's own parameters, not held here: `operation_apply` reads and writes `ImportState` and `Filters`
    /// itself, and a `SystemParam` holding a `ResMut` of a resource its system also names is bevy's `B0002`.
    fn view_in(
        &self,
        state: Option<&crate::editor::EditorState>,
        project: Option<&crate::project::Project>,
        import: Option<&crate::tiles::ImportState>,
        filters: Option<&crate::filter::Filters>,
    ) -> crate::ops_view::View {
        crate::ops_view::View {
            tool: state.map(|s| s.tool).unwrap_or_default(),
            rung: self.rung.as_deref().map(|r| r.0).unwrap_or_default(),
            snip_armed: self.snip.as_deref().is_some_and(|s| s.armed),
            ghost: self.ghost.as_deref().is_some_and(|a| a.0),
            journal_open: self.journal.iter().any(|n| n.display != Display::None),
            eyes: self.eyes.as_deref().cloned().unwrap_or_default(),
            locks: self.locks.as_deref().cloned().unwrap_or_default(),
            picker_selected: self.picker.as_deref().map(|p| p.selected).unwrap_or_default(),
            picker_active: self.picker.as_deref().is_some_and(|p| p.active),
            compose: self.compose.as_deref().map(|c| c.cursor()).unwrap_or_default(),
            rig: match (self.bench.as_deref(), self.reports.as_deref()) {
                (Some(bench), Some(reports)) => bench.cursor_with(reports),
                (Some(bench), None) => bench.cursor(),
                _ => Default::default(),
            },
            // **The page is "up" when `browsing` holds a row**, and its length is the page's own (`build::page_len`).
            tile_page: self.build.as_deref().zip(project).and_then(|(build, project)| {
                build.browsing.map(|row| crate::ops_view::TilePage { row, rows: crate::build::page_len(project, build) })
            }),
            packs: import.map(|i| i.folds()).unwrap_or_default(),
            filter_pane: filters.and_then(|f| f.focus_name()),
            lattice: self.cells.as_deref().zip(import).zip(project).and_then(|((edit, import), project)| crate::tiles::lattice_cursor(edit, import, project)),
            tile_hand: self.build.as_deref().and_then(|b| b.hand()),
            tile_history: self.tile_history.as_deref().zip(self.build.as_deref()).map(|(history, build)| history.cursor(build)),
            camera: self.rig.as_deref().map(|r| r.cursor()).unwrap_or_default(),
            stage: crate::ops_view::StageCursor {
                playing: self.scrub.as_deref().is_none_or(|s| s.playing),
                phase: self.scrub.as_deref().map(|s| s.phase).unwrap_or_default(),
                camera: self.camera.as_deref().map(|c| c.0).unwrap_or_default(),
            },
            ..Default::default()
        }
    }

    /// **Apply the view the operation answered with**, the way each key applies its own answer. Each is
    /// compared first and written only when it moved: writing through a `ResMut` marks it changed, and
    /// every system gated on a change would rebuild for a call that changed nothing.
    fn apply_view(
        &mut self,
        view: crate::ops_view::View,
        state: Option<&mut crate::editor::EditorState>,
        import: Option<&mut crate::tiles::ImportState>,
        filters: Option<&mut crate::filter::Filters>,
    ) {
        if let Some(state) = state
            && state.tool != view.tool
        {
            state.tool = view.tool;
        }
        if self.rung.as_deref().is_some_and(|r| r.0 != view.rung)
            && let Some(rung) = self.rung.as_deref_mut()
        {
            rung.0 = view.rung;
        }
        if self.snip.as_deref().is_some_and(|s| s.armed != view.snip_armed)
            && let Some(snip) = self.snip.as_deref_mut()
        {
            snip.armed = view.snip_armed;
        }
        if self.ghost.as_deref().is_some_and(|a| a.0 != view.ghost)
            && let Some(ghost) = self.ghost.as_deref_mut()
        {
            ghost.0 = view.ghost;
        }
        if self.journal.iter().any(|n| n.display != Display::None) != view.journal_open {
            for mut node in &mut self.journal {
                node.display = if view.journal_open { Display::Flex } else { Display::None };
            }
        }
        // **What the outliner's eye and locks hold** (UI-51, #237), written only when it moved.
        if self.eyes.as_deref().is_some_and(|e| *e != view.eyes)
            && let Some(eyes) = self.eyes.as_deref_mut()
        {
            *eyes = view.eyes;
        }
        if self.locks.as_deref().is_some_and(|l| *l != view.locks)
            && let Some(locks) = self.locks.as_deref_mut()
        {
            *locks = view.locks;
        }
        // **The composition picker's cursor and its hold on the arrows** (E-002, #129 slice 22), written only when it moved.
        if let Some(picker) = self.picker.as_deref_mut()
            && (picker.selected != view.picker_selected || picker.active != view.picker_active)
        {
            picker.selected = view.picker_selected;
            picker.active = view.picker_active;
        }
        // **The COMPOSE tab's cursors** (E-002, #129 slice 23), written only when they moved.
        if let Some(state) = self.compose.as_deref_mut()
            && state.cursor() != view.compose
        {
            state.set_cursor(view.compose);
        }
        // **The rig bench's cursor and the Tiles page's**, written only when they moved.
        if let Some(bench) = self.bench.as_deref_mut()
            && !bench.is_at(&view.rig)
        {
            bench.set_cursor(&view.rig);
        }
        // **A project-wide rig check** (E-002, #129 slice 32): the rigs it named go to the watcher and the bench shows the summary.
        if view.rig.check.made
            && let Some(bench) = self.bench.as_deref_mut()
            && let Some(queue) = self.measure.as_deref_mut()
        {
            bench.take_check(&view.rig, queue);
        }
        // **A step of the bench's history** (E-002, #129 slice 35): the manifest it wrote, the stacks it moved and what it
        // measures again.
        if view.rig.history.stepped.is_some()
            && let Some(bench) = self.bench.as_deref_mut()
            && let Some(reports) = self.reports.as_deref_mut()
            && let Some(generation) = self.generation.as_deref_mut()
            && let Some(exclude) = self.exclude.as_deref_mut()
        {
            bench.take_step(&view.rig.history, exclude, reports, generation);
        }
        if let Some(page) = view.tile_page
            && let Some(build) = self.build.as_deref_mut()
            && build.browsing.is_some_and(|row| row != page.row)
        {
            build.browsing = Some(page.row);
        }
        // **The candidate list's folds and the filter box that has the keyboard** (E-002, #129 slice 25), written only when they moved.
        if let Some(import) = import
            && !import.folds_are(&view.packs)
        {
            import.set_folds(&view.packs);
        }
        // **An answer that names a box starts that box's search fresh, wherever the keyboard was before** (E-002, #129
        // review M1). This compared the name against the box that had the keyboard, so `filter_focus` aimed at the box
        // already focused answered `applied` and cleared nothing — against its own sentence and the guide's.
        if let Some(filters) = filters
            && let Some(pane) = filters.box_to_clear(view.filter_pane.as_deref(), view.filter_fresh)
        {
            filters.take_focus(pane);
        }
        // **The rig bench's stage** (E-002, #129 slice 26), written only when it moved: the scrub is rewritten every playing
        // frame, and a write that changes nothing would still mark it changed.
        if self.scrub.as_deref().is_some_and(|s| s.playing != view.stage.playing || s.phase != view.stage.phase)
            && let Some(scrub) = self.scrub.as_deref_mut()
        {
            scrub.playing = view.stage.playing;
            scrub.phase = view.stage.phase;
        }
        if self.camera.as_deref().is_some_and(|c| c.0 != view.stage.camera)
            && let Some(camera) = self.camera.as_deref_mut()
        {
            camera.0 = view.stage.camera;
        }
        // **The lattice grid's cursor** (E-002, #129 slice 27), written only when it moved, and a moved cursor closes an open token field.
        if let Some(cursor) = view.lattice
            && self.cells.as_deref().is_some_and(|e| !e.is_at(&cursor))
            && let Some(edit) = self.cells.as_deref_mut()
        {
            edit.set_cursor(&cursor);
        }
        // **The Tiles tab's history** (E-002, #129 slice 30), written only when it moved: the stacks and the tile they step.
        // **Before the tile in hand**, which a history step keeps in step with its own answer: any other operation hands back
        // the history as it found it, and applying the hand first would make that read as a step taken back.
        if let Some(cursor) = view.tile_history
            && self.tile_history.as_deref().zip(self.build.as_deref()).is_some_and(|(h, b)| !h.is_at(b, &cursor))
            && let Some(history) = self.tile_history.as_deref_mut()
            && let Some(build) = self.build.as_deref_mut()
        {
            history.set_cursor(build, &cursor);
        }
        // **The tile in hand** (E-002, #129 slice 28), written only when it moved: the draft is the tab's own, and the 3-D
        // stage and the tile history rebuild on a change to it.
        if let Some(hand) = view.tile_hand
            && self.build.as_deref().is_some_and(|b| !b.is_hand(&hand))
            && let Some(build) = self.build.as_deref_mut()
        {
            build.set_hand(&hand);
        }
        // **A Tiles-page operation's answer** (E-002, #129 slice 36): the page, the tile in hand opened or put down and the name
        // prompt, written by the one body a key uses. Only an answer that was made touches the `Build`.
        if view.page.made
            && let Some(build) = self.build.as_deref_mut()
        {
            build.take_page(&view.page);
        }
        // **The Map camera** (E-002, #129 slice 31), written only when it moved: the focus and the yaw it is heading for. The
        // eased yaw and the zoom are the camera's own, and a write through a `ResMut` marks the rig changed.
        if self.rig.as_deref().is_some_and(|r| !r.is_at(&view.camera))
            && let Some(rig) = self.rig.as_deref_mut()
        {
            rig.set_cursor(&view.camera);
        }
    }

    /// An agent called `method`: the AGENT block says when it was last heard.
    fn hear(&mut self, method: &'static str) {
        if let (Some(activity), Some(time)) = (self.activity.as_mut(), self.time.as_deref()) {
            activity.hear(method, time.elapsed_secs_f64());
        }
    }

    /// **A write of the agent's is arriving** (DL-01, #460): the turn ledger opens a turn and asks for its before picture, unless a turn is open.
    /// Called before the operation runs, so the picture is of what the person was looking at.
    fn turn_begins(&mut self, root: Option<&std::path::Path>) {
        if let Some(turns) = self.turns.as_mut() {
            turns.turn_begins(root);
        }
    }

    /// **The person's pause refused this write** (UI-60, #246; NS-09, #721): the count `blueprint_state`
    /// reads goes up by the one this call turned away.
    ///
    /// **One writer**, so `agent_writes.refused` and the two refusals that raise it cannot disagree — an
    /// `operation_apply` and an agent's `operation_undo` both come through here, and a person's own press
    /// never reaches it (a person is never paused).
    fn refuse(&mut self) {
        if let Some(refused) = self.pause_refusals.as_mut() {
            refused.refuse_one();
        }
    }

    /// **An operation of the agent's was applied**: the ledger keeps it, and where it was shown, with the turn that is open.
    fn turn_sees(&mut self, entry: &ops::Entry, shown: &ops::Shown) {
        if let Some(turns) = self.turns.as_mut() {
            turns.operation_seen(entry, shown);
        }
    }

    /// **Show the change**: the camera for one on the map, the page for one that is not.
    ///
    /// **Two mechanisms and one decision.** [`crate::follow::request_of`] answers for a change on the
    /// map and the camera takes it; [`crate::reveal::page_of`] answers for everything else and the
    /// reveal opens its door, panel and row (AF-03, #359). A `Shown` neither takes — `Nowhere` — is
    /// nothing anybody can look at, and is left alone rather than being refused as a page.
    ///
    /// **A proposal is followed as one** (AF-05, #361): `layout_propose` is the third way an agent
    /// proposes a change, and it is drawn in the preview colour rather than the applied one.
    fn follow(&mut self, operation: &str, shown: &crate::ops::Shown, summary: &str, seq: u64) {
        // **A standing proposal is a preview, not a change** (AF-05, #361): `layout_propose` writes
        // nothing — its own `writes()` is empty and its `undo()` is `Undo::None` — and the layout
        // stands on screen as a *proposal* until `layout_accept` keeps it. Followed as a change it wore
        // the applied colour and was ringed as a fact, which is the one difference AF-05 exists to
        // make visible. Same queue, same idle wait, same dwell: a preview is not a second mechanism.
        //
        // **The words are the operation's own** — its `Outcome::summary` is `proposed: 12 piece(s)
        // … — Enter keeps it, Esc throws it away` — so the chip and the receipt cannot describe one
        // proposal two ways, and no second sentence is written for the follow to overwrite them.
        if operation == "layout_propose" {
            if let Some(request) = crate::follow::request_of(shown)
                && let Some(following) = self.following.as_mut()
            {
                following.request_a_preview(request, crate::follow::as_the_night_shift(summary));
            }
            return;
        }
        if let Some(request) = crate::follow::request_of(shown) {
            if let Some(following) = self.following.as_mut() {
                // **The line's own `seq`** (NS-16, #724): the camera carries it, and the watermark moves
                // when the camera lands on it rather than when the request is raised.
                following.request_at(request, crate::follow::as_the_night_shift(summary), seq);
            }
            return;
        }
        // **A job is watched in the status band** (GD-09, #371): it has no page, and the band is on
        // every screen already. Revealing one would raise "changed something the editor has no page
        // for" on every build an agent applies, which is a problem about a thing that is working.
        if matches!(shown, crate::ops::Shown::Nowhere | crate::ops::Shown::Job { .. }) {
            return;
        }
        if let Some(revealing) = self.revealing.as_mut() {
            revealing.request(operation, shown);
        }
    }

    /// **Follow a proposal** (AF-05, #361): `blueprint/operation_preview` and `operation_apply` with
    /// `dry_run: true` go through the same queue, the same idle wait and the same dwell as a change.
    ///
    /// **The receipt says it is a preview**, and the outline is drawn in the preview colour: those two
    /// are the only differences, which is the point. A person watching an agent plan sees each
    /// proposal arrive exactly as a change would, can tell a proposal from a fact, and can stop the
    /// agent before it applies one (Pause agent writes, or a note).
    ///
    /// **A preview writes nothing, and following it writes nothing either**: the camera, the ring and
    /// a receipt are view state — no operation is recorded and no file is touched.
    // The `state` parameter is why this is not a free function: the receipt is part of the follow's
    // contract, not an extra, so a preview that frames nothing says nothing.
    fn follow_a_preview(&mut self, shown: &crate::ops::Shown, summary: &str, state: Option<&mut crate::editor::EditorState>) {
        let Some(request) = crate::follow::request_of(shown) else {
            return;
        };
        let about_to = format!("{} is about to {summary}", crate::follow::THE_AGENT);
        if let Some(following) = self.following.as_mut() {
            following.request_a_preview(request, about_to.clone());
        }
        // **The receipt says it is a preview** (AF-05, #361): the sentence a person reads while
        // nothing has been written must not read as something that happened.
        if let Some(state) = state {
            state.status.note(about_to);
        }
    }
}

/// What `blueprint_state` reads of the style sheet: its seed and the chrome table it was read from.
#[derive(bevy::ecs::system::SystemParam)]
struct StyleRead<'w> {
    seed: Option<Res<'w, crate::style::SeedState>>,
    chrome: Option<Res<'w, crate::chrome_files::ChromeFiles>>,
}

/// The project and the open map, both optional: `editor_state` answers for an editor with neither.
#[derive(bevy::ecs::system::SystemParam)]
struct Loaded<'w, 's> {
    project: Option<Res<'w, crate::project::Project>>,
    open: Option<Res<'w, crate::project::OpenMap>>,
    game: Option<Res<'w, crate::live::LiveGame>>,
    reloads: Option<Res<'w, crate::live::EditorReloads>>,
    live: Option<Res<'w, crate::live::LiveWrite>>,
    diagnostics: Option<Res<'w, bevy::diagnostic::DiagnosticsStore>>,
    /// **The frame profile's ring** (#504, #677): the one clock a person and an agent both read, so the panel and this
    /// answer cannot disagree about how long the frame took or how much of it was the editor's.
    profiler: Option<Res<'w, crate::profile::Profiler>>,
    /// The file editor's open files and the tabs that say which is shown: `file_outline` is read from them.
    files: Option<Res<'w, crate::files::Files>>,
    session: Option<Res<'w, crate::session::Session>>,
    style_proposals: Option<Res<'w, crate::style_proposals::StyleProposals>>,
    /// **The person's pause switch, and what it has refused** (NS-09, #721): `agent_writes` says both, so an
    /// agent learns its writes are off before it is refused rather than after. Both are reads, which is what
    /// this bundle is for; `editor_state` already takes the sixteen parameters Bevy's system functions admit,
    /// so a seventeenth is not one.
    pause: Option<Res<'w, crate::night_shift::AgentPause>>,
    pause_refusals: Option<Res<'w, crate::night_shift::PauseRefusals>>,
    /// **The turn ledger**, for the before picture a note's brief carries (NS-20, #715): a claim opens a turn
    /// and the ledger asks for that picture then, so the note reads it here rather than asking for a second
    /// readback of the same frame. A read, so it belongs in this bundle and not in the seventeenth parameter.
    turns: Option<Res<'w, crate::turn_ledger::TurnLedger>>,
    /// **Which seed the running skin derives from, and the last one's failing pairs** (UX-33, #754), and **where the chrome was read
    /// from** (HC-04, #771): reads, so they belong here beside the reloads they are decided with, not in parameters of their own.
    style: StyleRead<'w>,
    /// **Which shell the editor is in** (UX-29, #750): the scope, what it folded and what is drawn over the art.
    shell: crate::shell_view::ShellRead<'w, 's>,
    /// **The person's attention** (UX-30, #751): the follow's one answer to *"is the person using the
    /// view"*, what is locked and selected, and whether the chrome has receded. A bundle of its own
    /// because Bevy admits sixteen parameters to a `SystemParam` and this is already at fifteen.
    attention: Attention<'w>,
}

/// **What `blueprint/state.attention` is built from** (UX-30, #751), as one bundle: the follow's idle
/// clock and the frame it is holding, the lock and the selection (which the `"selection"` frame target
/// reads too, so a reader cannot be told two different pairs), and the shell's Zen state.
#[derive(bevy::ecs::system::SystemParam, Default)]
struct Attention<'w> {
    following: Option<Res<'w, crate::follow::Following>>,
    lock: Option<Res<'w, crate::editor::TargetLock>>,
    selection: Option<Res<'w, crate::selection::Selection>>,
    shell: Option<Res<'w, crate::shell_view::ShellView>>,
    /// The Map's camera, which `frame_view` writes: the `camera` field's one source.
    rig: Option<Res<'w, crate::view::Rig>>,
    /// **The pieces the Night Shift changed and nobody has looked at** (UX-31, #752), so an agent reads
    /// what the person has not seen rather than the count in the corner.
    marked: Option<Res<'w, crate::marked::Marked>>,
}

/// **The parameters of `blueprint/state`.** Only the pin page is a parameter; the rest of the summary is
/// the state as it stands.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StateParams {
    /// The first owned placement to name, counted in map order. `0` is the start of the list.
    pub pinned_from: usize,
    /// The first library id to name, counted in library order. `0` is the start of the list.
    pub descriptors_from: usize,
    /// A sent or claimed note's id, to get the bounded brief to work it (#91, #715): its `focus` (each anchor
    /// in full), `sentence`, `near`, `far`, `kinds` and the ledger's `before` picture. Every list in it is
    /// capped, so the answer does not grow with the map.
    pub note: Option<String>,
}

/// **`blueprint/state` — what the editor is holding right now.**
///
/// **A read, and the answer to "what does the editor look like?"** — the question an agent asks
/// before it changes anything, and the question it asks afterwards to check that the change landed.
///
/// **It is a summary, not a dump.** The editor holds a great deal: a library of hundreds of
/// descriptors, a map of thousands of placements, a grid of cells. **None of that is what an agent
/// needs to know**; what it needs is the *shape* of the current state — which map, how big, how
/// many pieces, what is armed, what is selected, what the editor last said, and what has gone
/// wrong. **So the state is the handful of numbers a person would read off the screen**, and the
/// picture is a separate tool.
///
/// **And it is cheap.** Everything here is already in memory, so the whole command is a read and
/// a `json!` — no scanning, no measuring, no rendering.
// The presentation resource is an eighth parameter. Bundling it into `Loaded` would hide it from the
// ratchet tests that read this signature and would tie a read-only summary to a resource that only
// S1.7 introduced — the same reason every other resource here is its own parameter.
#[allow(clippy::too_many_arguments)]
fn editor_state(
    In(params): In<StateParams>,
    // **What the editor is doing** (UI-22, #223). `Option`, like every other resource here: the harness
    // that never added `JobsPlugin` still answers, and a missing `Res<T>` panics its system.
    jobs: Option<Res<crate::jobs::Jobs>>,
    loaded: Loaded,
    state: Option<Res<crate::editor::EditorState>>,
    tiles: Option<Res<crate::tiles::ImportState>>,
    armed: Option<Res<crate::compose::Armed>>,
    door: Option<Res<crate::workspace::Workspace>>,
    mode: Option<Res<crate::tiles::Mode>>,
    presenting: Option<Res<crate::present::Presenting>>,
    // **The agent's wishes this session** (#353): what it found hard, waiting to be read.
    wishes: Option<Res<crate::present::Wishes>>,
    // **The lessons it proposed this session** (AG-06, #351), waiting to be kept or discarded.
    lessons: Option<Res<crate::present::Lessons>>,
    // **Which screen the editor is on, which nothing else here says (E-078).** The map, the door and
    // the mode all read the same on the menu as in the editor — `Door` and `Mode` are `init_resource`d
    // at build and a loaded `OpenMap` is a resource either way — so before this, an agent could not
    // tell *"the map is loaded"* from *"the map is open in front of the person"*. Measured
    // 2026-10-25: that is exactly the pair `tools/loop/accept.py`'s `open_map` step has to tell
    // apart, and its predicate passed on the pre-fix build.
    screen: Option<Res<State<crate::screen::Screen>>>,
    // **Which keys the editor is reading and who holds them** (UI-90), for `ui.focus`.
    keys_live: Option<Res<crate::keys::Live>>,
    // **The terminal's placement** (#598): which of the three positions `Cmd+J` cycles the pane through, so
    // an agent that pressed the chord reads what moved instead of inferring it from a picture. The screen
    // field above answers "which screen" and never the pane's own state — #598 measured a drive that pressed
    // the chord three times and learned nothing, because nothing in this answer named the pane.
    terminal: Option<Res<crate::terminal::Terminal>>,
    // **Where the art is, and how big the window is** (#665). Both are the editor's own laid-out
    // nodes: `chrome::ViewportSlot`'s `ComputedNode` is the hole the map camera draws through, and
    // the primary window's `ComputedNode` is what `surface::fit_viewport_to_frame` sized it from. An
    // agent reading *"the art is 32% of the window"* needs the two numbers, and without them it has
    // only a picture to guess from.
    rects: Query<RectNode>,
    // **The preview's clock** (#282): what the crate is actually told the hour is, and what the
    // scrubber asked for. The two are separate on purpose — the changelog line says the scrubber
    // "holds the preview at an hour of day", and the only way to tell whether the preview follows is
    // to read both. Measured 2026-11-03: the sky did not change between 6:00 and 23:00 while the file
    // path did, so these two numbers are the next question.
    #[cfg(feature = "bevy_elements")] clock: Option<Res<bevy_elements::WorldClock>>,
    #[cfg(feature = "bevy_elements")] scrub: Option<Res<crate::environment::ClockScrub>>,
) -> Result<Value, String> {
    let Loaded { project, open, game, reloads, live, diagnostics, profiler, files, session, style_proposals, pause, pause_refusals, turns, attention, style, shell } = loaded;
    // **Is the workbench the screen?** Read once, because two fields ask it: `screen` names the screen and
    // `mode` only means anything while this holds (#601).
    // **The viewport is the marked node; the window is the widest unmarked one** ([`measure_rects`], the
    // function the status band's `Art` control reads too, #669). Computed here rather than inside `json!`:
    // that macro's parser reads a `>` in a type annotation as a comparison and refuses the whole object (#665).
    let (viewport_rect, window_rect) = measure_rects(
        rects.iter().map(|(node, at, is_viewport, has_parent, _, _)| (node, at, is_viewport, has_parent)),
    );
    // **What floats over the art** (NS-25, #727): the chips the person reads over the map, subtracted from the
    // share the `Art` label reports. Only what is drawn counts: a hidden pill or a chip laid out to nothing
    // covers no art.
    let floating = measure_floating(
        rects.iter().map(|(node, at, _, _, floats, shown)| (node, at, floats, shown.is_none_or(|shown| shown.get()))),
    );
    let workbench = screen.as_ref().is_some_and(|s| *s.get() == crate::screen::Screen::Editor);
    // **The agent's presentation, and the person's answer to it** (S1.7). `None` until an agent
    // presents something; then an object whose `answer` is `null` while the question is up. This is
    // the only channel an agent has for what a person did after its call returned.
    //
    // **`held` is whether the question waits for the person's gesture to end** (NS-08, #720): the agent reads
    // it and does not present again; `false` is the ordinary, asked state. It is the record's own field, set at
    // the call and cleared by [`crate::present::ask_a_held_hand_back`], so this answer needs no second resource
    // on a system already at its parameter limit.
    let presentation = presenting.as_ref().and_then(|p| p.0.as_ref()).map(|p| {
        json!({
            "id": p.id,
            "title": p.title,
            "answer": p.answer,
            // **Whether the question is still waiting on the person to finish what they were doing** (NS-08, #720).
            "held": p.held,
            // **What the agent wrote** (#434): the summary and the three lists, as `blueprint_present` was given them. The
            // benchmark runner reads them when a transcript cannot show a call's arguments (omp's `eval` tool); they
            // are the agent's own words, back to it.
            "summary": p.summary,
            "specified": p.specified,
            "inferred": p.inferred,
            "check": p.check,
            // **The style lines the hand-back followed**: path and line only, never the line's text (a page is a prompt, and the state is the agent's).
            "followed": p.followed.iter().map(|f| json!({"path": f.path, "line": f.line})).collect::<Vec<_>>(),
            // **The pieces the turn replaced** (#443), one sentence each, so an agent reading its own hand-back sees a replacement as one.
            "replaced": p.replaced,
            // **The ids it cited that have since been taken back** (#738, UX-07), each with who and by what.
            "taken_back": p.taken_back,
        })
    });
    // **The pins, named by id and reason.** A pin is the one thing an agent cannot see in the state
    // today, and the list is capped so a state dump stays a summary. `pinned_total` is the true
    // count, so a reader can tell a full list from a cut one.
    const PINNED_CAP: usize = 50;
    let pinned_total = open
        .as_ref()
        .map_or(0, |o| o.map.placements.iter().filter(|p| p.owned).count());
    // **The page the caller asked for.** `pinned_from` counts pins in map order, so the next page
    // starts exactly where this one stopped.
    let pinned_from = params.pinned_from;
    let pinned: Vec<Value> = open.as_ref().map_or_else(Vec::new, |o| {
        o.map
            .placements
            .iter()
            .filter(|p| p.owned)
            .skip(pinned_from)
            .take(PINNED_CAP)
            .map(|p| json!({"id": p.id, "because": p.owned_because}))
            .collect()
    });
    let pinned_next = (pinned_from.saturating_add(PINNED_CAP) < pinned_total)
        .then(|| pinned_from + PINNED_CAP);
    // **The library's ids, a page at a time** (C6 gap 2). A refusal names the closest ids, and this is
    // the whole list an agent can read, capped the way the pins are so a state dump stays a summary.
    const DESCRIPTOR_CAP: usize = 50;
    let descriptors_total = project.as_ref().map_or(0, |p| p.library.descriptors.len());
    let descriptors_from = params.descriptors_from;
    let descriptor_ids: Vec<String> = project.as_ref().map_or_else(Vec::new, |p| {
        p.library
            .descriptors
            .iter()
            .skip(descriptors_from)
            .take(DESCRIPTOR_CAP)
            .map(|d| d.id.clone())
            .collect()
    });
    let descriptor_ids_next = (descriptors_from.saturating_add(DESCRIPTOR_CAP) < descriptors_total)
        .then(|| descriptors_from + DESCRIPTOR_CAP);
    // **The map, and what is in it.**
    let map = open.as_ref().map(|o| {
        json!({
            "name": o.map.name,
            "path": o.map_path.to_string_lossy(),
            "bounds": [o.map.bounds.0, o.map.bounds.1, o.map.bounds.2],
            "origin": [o.map.origin.0, o.map.origin.1, o.map.origin.2],
            // **The rows a consumer will spawn** -- the map's own placements plus every stamp
            // expanded -- because that is the number the game will see and the number an agent
            // should reason about.
            "placements": o.map.placements.len(),
            "stamps": o.map.stamps.len(),
            "bash": o.map.bash,
            "note": o.map.note,
            // **The enclosure wish, so an agent can read back what it set.** Without these two, an
            // operation could change the wish and the state dump would not show it — the agent would
            // have to trust its own parameters rather than the editor's answer (E-005).
            "enclosure_wish": o.map.enclosure.wish,
            "enclosure_weight": o.map.enclosure.weight,
            "pinned": pinned,
            "pinned_total": pinned_total,
            // **Where the next page starts**, and the sentence that says so — the shape `oplog_read`
            // gives a capped result, so a reader that pages one pages the other the same way.
            "pinned_next": pinned_next,
            "how_to_narrow": pinned_next.map(|n| format!("pass pinned_from={n} to read the rest")),
            // **Whether the file and the editor agree.** An agent that changed something needs to
            // know it reached the disk.
            "dirty": o.dirty(),
        })
    });
    // **The project, and what it holds.**
    let project_summary = project.as_ref().map(|p| {
        json!({
            "root": p.root.to_string_lossy(),
            "kit": p.namespace,
            "descriptors": p.library.descriptors.len(),
            // **The ids themselves, a page at a time.** The count alone left an agent that had been
            // refused with no list to choose from.
            "descriptor_ids": descriptor_ids,
            "descriptor_ids_next": descriptor_ids_next,
            "how_to_read_more_ids": descriptor_ids_next
                .map(|n| format!("pass descriptors_from={n} to read the rest")),
            "compositions": blueprint_model::census::of_catalog(
                &p.library,
                &p.compositions.compositions
            )
            .compositions,
            "kits": p.kits.len(),
            // **The registered game data files and their leaves** (#86), what `data_set` addresses.
            "data_files": data_files_json(&p.blueprint_dir),
        })
    });
    // **What the editor is holding and what it last said.**
    //
    // **The armed piece's id, not its index.** An index means nothing to a reader; the id is what
    // the palette shows and what an agent would name. And the index is into the *library*, so the
    // name is looked up there.
    let armed_piece = match (state.as_ref(), project.as_ref()) {
        (Some(s), Some(p)) => s
            .brush
            .and_then(|i| p.library.descriptors.get(i))
            .map(|d| d.id.clone()),
        _ => None,
    };
    // **Which of the agent's own changes a person took back** (#738, UX-07, research I4).
    //
    // **The ids it wrote in the open turn and in the last turn it presented**, and no cursor: Zhuang et al.
    // (2026, 10.48550/arXiv.2608.14380) found that an agent resuming without the environment rewound keeps
    // working on the discarded suffix's changes, so what it needs is the ids it can no longer build on. A
    // per-session cursor would not survive an editor restart or several MCP servers, so the answer is read
    // from the log every call — the log is the only record that outlives a session.
    let standing = {
        let mut ids: Vec<String> = presenting
            .as_ref()
            .and_then(|p| p.0.as_ref())
            .map(|p| p.operation_ids.clone())
            .unwrap_or_default();
        if let Some(ledger) = turns.as_deref() {
            for id in ledger.open_turn_ids() {
                if !ids.iter().any(|known| known == &id) {
                    ids.push(id);
                }
            }
        }
        let log = project.as_ref().map(|p| ops::read_entries(&ops::oplog_path(p))).unwrap_or_default();
        let cited: Vec<&str> = ids.iter().map(String::as_str).collect();
        let by_person: Vec<Value> = ops::standing(&log, &cited)
            .into_iter()
            .filter(|s| !s.stands && s.by == Some(Source::Human))
            .map(|s| json!({"id": s.id, "route": s.route}))
            .collect();
        // **A person, by a named control, or the sentence when the log does not say which**: an undo line written
        // before the route was recorded still names the person, and the state says so rather than guessing Cmd+Z.
        let why = match by_person.first().and_then(|s| s["route"].as_str()) {
            Some(route) => format!("a person took {} of the agent's changes back, {route}; do not build on them", by_person.len()),
            None if !by_person.is_empty() => format!("a person took {} of the agent's changes back; do not build on them", by_person.len()),
            None => "no change of the agent's was taken back by a person".to_owned(),
        };
        json!({
            "undone_by_person": by_person.iter().map(|s| s["id"].clone()).collect::<Vec<_>>(),
            // **Each id with the route the undo recorded**, so an agent reads Cmd+Z beside the History strip's Undo.
            "by_person": by_person,
            "why": why,
        })
    };
    // **What Cmd+Z and Cmd+Shift+Z would do**, named the way the INSPECTOR's UNDO and REDO rows name
    // them, so an agent and a person read the same words.
    let undo_map = open.as_ref().map(|o| &o.map);
    let editor = state.as_ref().map(|s| {
        json!({
            "armed_piece": armed_piece,
            "brush_yaw_deg": s.brush_yaw,
            "tool": format!("{:?}", s.tool),
            "status": s.status.note_text(),
            "problems": s.status.problems().iter().map(|p| p.line()).collect::<Vec<_>>(),
            "journal_entries": s.status.raised(),
            "undo_next": undo_map.and_then(|m| s.undo_next(m)),
            "undo_depth": s.undo_depth(),
            "redo_next": undo_map.and_then(|m| s.redo_next(m)),
            "redo_depth": s.redo_depth(),
            // **What a caller needs to read a waiting request (cycle 8, gap 3).** The question on screen
            // and the workspace it would cross to, so a waiting request is not invisible to the agent that asked.
            // **The workspace is `workspace`, not `door`** (#601): it is the same fact `ui.workspace` names,
            // waiting rather than held, and one fact has one name.
            "leaving": s.leaving,
            "door_waiting": s.door_request.map(|r| json!({
                "workspace": r.workspace.label(),
                "tab": r.tab.map(|m| m.label()),
            })),
        })
    });
    // **The terminal's pane** (#598): which position it is in, and whether its shell is up. A cycle has no
    // state to see, so a caller that pressed `Cmd+J` reads the answer here; without it a drive measured the
    // screen (which never changes for a chord) and concluded the press did nothing.
    let terminal_state = terminal.as_deref().map(|t| {
        let placement = t.placement();
        json!({
            "placement": match placement {
                crate::terminal_pane::TerminalPlacement::Maximised => "maximised",
                crate::terminal_pane::TerminalPlacement::Collapsed => "collapsed",
                crate::terminal_pane::TerminalPlacement::Quarter => "quarter",
            },
            "next": match t.next_placement() {
                crate::terminal_pane::TerminalPlacement::Maximised => "maximised",
                crate::terminal_pane::TerminalPlacement::Collapsed => "collapsed",
                crate::terminal_pane::TerminalPlacement::Quarter => "quarter",
            },
            // **Whether a shell is actually running**, which is the other half of #598's report: a pane in the
            // right position with no shell is a placement that worked and a shell that did not, and the two
            // are told apart here rather than in a picture.
            "tabs": t.len(),
            "shell_live": t.tab().is_some_and(crate::terminal::TerminalTab::is_live),
            "height": t.height(),
        })
    });
    // **Where the person is looking** (UI-90, #256): the workspace, its panels and the region with the
    // keys. **Not the screen** — `screen`, above, is the one field that answers that (#601).
    let ui = ui_json(door.as_deref(), keys_live.as_deref());
    // **The work the editor is doing** (UI-22, #223): the same record the band draws, in the band's own
    // words, plus each job's key and fraction. An agent asks "is the editor busy" here rather than
    // squinting at a screenshot, and `jobs_stop` is how it asks one to stop.
    let working = jobs.as_deref().map(|j| {
        json!({
            "line": j.line(),
            "count": j.len(),
            "progress": j.band_progress(),
            "items": j.snapshot().iter().map(|(key, job)| json!({
                "key": key,
                "title": job.title,
                "detail": job.detail,
                "progress": job.progress,
                "cancelled": job.cancel_requested(),
            })).collect::<Vec<_>>(),
        })
    });
    // **The preview's clock, and what the scrubber asked for** (#282). `hour` is what the crate
    // reads; `scrub` is what the ENVIRONMENT panel's buttons set. A `scrub` of 23 beside an `hour` of
    // 12 is the scrubber not reaching the clock; two equal numbers beside an unchanged sky is the
    // crate not following its own clock. Gated with the feature, because both types are its.
    #[cfg(feature = "bevy_elements")]
    let preview_clock = clock.as_deref().map_or(Value::Null, |c| json!({
        "hour": c.hour,
        "paused": c.paused,
    }));
    #[cfg(feature = "bevy_elements")]
    let preview_scrub = scrub.as_deref().map_or(Value::Null, |s| json!(s.0));
    #[cfg(not(feature = "bevy_elements"))]
    let (preview_clock, preview_scrub) = (Value::Null, Value::Null);
    Ok(json!({
        "map": map,
        "ui": ui,
        "terminal": terminal_state,
        "jobs": working,
        // **The notes an agent can claim, and with `note` the bounded brief to work one** (#91, #715).
        "notes": open.as_ref().map(|o| crate::ops_notes::state_json_with_before(
            o,
            project.as_ref().map(|p| &p.library),
            params.note.as_deref(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            // **The picture, with the file an agent can open** (review of #715, item 2): the ledger names a
            // picture by its digest, and the folder it sits in is the ledger's own, so the door adds the path.
            turns.as_deref().and_then(|ledger| {
                let shot = ledger.open_turn_before()?;
                let mut value = serde_json::to_value(shot).ok()?;
                if let Some(sha) = shot.image.as_ref().map(|i| i.sha256.as_str())
                    && let Some(path) = ledger.picture_path(sha)
                    && let Some(object) = value.as_object_mut()
                {
                    object.insert("path".to_owned(), json!(path.to_string_lossy()));
                }
                Some(value)
            }),
        )),
        // **The dream boards** (SG-03, #402): the open map's level, and every place that has one, each picture with its
        // caption and whether its file is on this machine. It took the place of `references`.
        // **The headings of the page open in the file editor** (SG-04, #403): its path, and each heading's level, title and line.
        "file_outline": crate::file_outline::state_json(files.as_deref(), session.as_deref()),
        // **Which of the agent's own changes a person took back** (#738, UX-07): the ids, the route that took
        // each, and one sentence saying it. Empty with nothing taken back.
        "standing": standing,
        "board": project.as_ref().map(|p| crate::ops_board::state_json(open.as_deref(), p.root.as_path())),
        // **The agent's plan for this map** (E-069): items with a status each, and a count per status.
        "plan": open.as_ref().map(|o| crate::ops_plan::state_json(o)),
        // **The repeats a player will notice first** (#136): same piece, yaw (any yaw for a round
        // kind, #184) and tip, close together,
        // weighed by role so repeated clutter heads the list above repeated structure. The rules are
        // the project's `repetition.yaml` (#139), read on every call so an edit is seen with no restart.
        "repetition": match (open.as_ref(), project.as_ref()) {
            (Some(o), Some(p)) => repetition_json(&o.map.placements, &p.library, &p.project_dir),
            _ => Value::Null,
        },
        // **The kit pieces that break the project's standards** (#138): read from `standards.yaml`
        // beside `kits.yaml` on every call, so an edit to that file is seen with no restart.
        "standards": project.as_ref().map(|p| standards_json(&p.library, &p.project_dir)),
        // **The kit's dead ends** (#142): every declared face no piece of the kit meets at any
        // quarter turn, through the same seam check the map uses, so a socket nothing can close is
        // named before a map runs into it.
        "dead_ends": project.as_ref().map(|p| dead_ends_json(&p.library, p.lattice.face_bands)),
        // **Whether the kit can loop a hallway back and open it into a room** (#171): the stress
        // tests after `dead_ends`, `adjacency::ring` (#160) and `adjacency::room` (#162), from the
        // library on every call, so an edit to a piece's tokens is in the next answer.
        "stress": project.as_ref().map(|p| stress_json(&p.library, p.lattice.face_bands)),
        // **The intended relations this map breaks** (#137): read from `<map>.relations.yaml` on every
        // call, so an edit to that file is seen by the next answer with no restart.
        "relations": open.as_ref().map(|o| relations_json(&o.map.placements, &o.map_path)),
        // **The game's style** (SG-01, #400): the tree of places under `design/`, each with its topics and an
        // area's rectangle in map metres, and what is wrong with it. **Read from disk on every call**, so an
        // edit to a style file is in the next answer with no restart — the tree is not held anywhere, which is
        // why its reload row is `Live`. `blueprint_model::design::Tree::read` is the one reader, so the
        // tree an agent reads here and the chain `blueprint_style` serves cannot disagree.
        "design": project.as_ref().map(|p| blueprint_model::design::Tree::read(&p.root).json()),
        "project": project_summary,
        // **The preview's clock, and what the scrubber asked for** (#282). `hour` is what the crate
        // reads; `scrub` is what the ENVIRONMENT panel's buttons set. A `scrub` of 23 beside an
        // `hour` of 12 is the scrubber not reaching the clock; two equal numbers beside an unchanged
        // sky is the crate not following its own clock.
        "clock": preview_clock,
        "clock_scrub": preview_scrub,
        "editor": editor,
        "presentation": presentation,
        // **The agent's wishes this session** (#353): `[{id, after, state}]`, oldest first, each
        // waiting. A wish leaves the list when it is opened or discarded, so `waiting` is every one
        // here. The MCP server holds no wish state: this is the record, and the editor is where a
        // hand-back and its wish are both known.
        "wishes": wishes.as_deref().map(|w| w.state_json()).unwrap_or(Value::Null),
        // **The lessons the agent proposed this session** (AG-06, #351): `[{id, after, state}]`,
        // oldest first. `kept` means the line is in the guide — the editor wrote it — and
        // `discarded` that the person dropped it. Like a wish, a lesson is held here and not by the
        // MCP server, because it cites a hand-back and hand-backs live in the editor.
        "lessons": lessons.as_deref().map(|l| l.state_json()).unwrap_or(Value::Null),
        // **The style changes the agent proposed this session** (SG-07, #406): `[{id, path, state, lines}]`, oldest first. `kept` means the change is in the page, which
        // the editor wrote on the person's Keep, and `discarded` that the person dropped it. **No text of a page**: only names, paths and numbers.
        "style_proposals": style_proposals.as_deref().map(|s| s.state_json()).unwrap_or(Value::Null),
        "frame": frame_json(diagnostics.as_deref(), profiler.as_deref()),
        // **The two rectangles behind the art's share of the window** (#665). An agent asking
        // *"is the art most of the screen"* had to `world.query` for `Camera` and `ComputedNode`
        // to find out, which is the gap this closes. Logical px, from the laid-out nodes; `None`
        // before the first layout, so a caller can tell "not laid out yet" from "zero".
        "rects": the_rects_floating(viewport_rect, window_rect, &floating),
        // **Which shell the editor is in, and what is drawn over the art** (UX-29, #750): `{scope, left_hidden, folded, drawn,
        // fixed_chrome_px}`, the card a still's caption is read from.
        "shell": shell.json(viewport_rect, window_rect),
        // **The game's verdict on the last reload** (S3.5): null, "pending", or {ok, message, at_unix_ms}.
        "game": game.as_deref().map_or(Value::Null, |g| g.state_json(open.as_ref().map(|o| o.map_path.as_path()))),
        // **The editor's own verdicts** on the files it watches and draws (#200, H3): `{ok, seq, kinds}`,
        // one entry per file with its kind, path, `applied` or `refused`, and the field and reason.
        "reloads": reloads.as_deref().map_or(Value::Null, |r| r.state_json()),
        // **The skin a seed derives, and the pairs a refused one named** (UX-33, #754): `{seed, refused}`. `seed`
        // is the three colours the running skin was derived from, or null while the sheet's literal colours are
        // drawn; `refused` lists every failing pair (`text on surface 3.9:1`) the last seed named. Null with no
        // style plugin, the same answer every resource here gives a harness without one.
        "skin": style.seed.as_deref().map_or(Value::Null, crate::style::SeedState::json),
        // **Where the editor's own interface was read from** (HC-04, #771): `{source: "compiled" | "checkout", digest}`, the SHA-256
        // over every chrome file's path and bytes. A release's digest is the compiled table's, which is the proof that it read
        // nothing from disk. The checkout's path is never in a project agent's answer. Null with no chrome table.
        "chrome": style.chrome.as_deref().map_or(Value::Null, crate::chrome_files::ChromeFiles::state_json),
        // **What became of each file's latest edit, as a running game says it** (#203, H6): `{now_unix_ms,
        // game: {connected, watching, at_unix_ms, seq}, files}`, one entry per file of the open project with its
        // kind, path, `state` (`no_game_connected`, `pending`, `game_applied`, `game_refused`,
        // `needs_restart`, `not_read`), field, reason, the game's decision time, the file's last write and
        // the editor's own verdict. The directory is walked on every call, like `standards` and `repetition`.
        "reload_files": project.as_ref().map(|p| {
            let verdict = game.as_deref().and_then(|g| g.verdict.as_ref());
            let editor = reloads.as_deref().map_or(&[][..], |r| r.kinds());
            let files = crate::reload_files::files(&p.project_dir, &p.root, verdict, editor);
            crate::reload_files::state_json(&files, verdict, live.is_some())
        }),
        "armed_composition": armed.and_then(|a| a.id().map(|s| s.to_owned())),
        "selected": tiles.as_ref().map(|t| t.selected_library_id.clone()),
        // **`mode` is the panel that is showing, and only that** (#601). It used to sit beside `door`, which
        // spelled the workspace a second time; `ui.workspace` is that answer now. And it reads `null` off the
        // workbench — `Mode` is a `Resource` that outlives a crossing, so on the launcher it named a panel of a
        // workspace nobody was looking at, which is the same class of second answer the issue is about. One
        // field answers "what is on screen" (`screen`), one answers "which workspace" (`ui.workspace`), and
        // this one answers "which panel of it is showing" — nothing shows on the launcher, so it says nothing.
        "mode": mode.filter(|_| workbench).map(|m| m.label()),
        // **The one field that answers "what is on screen"** (#601). `"launcher"`, `"loading"`, `"project"` or
        // `"editor"`, and nothing else in this answer spells a screen name: `ui.screen` was a second one and it
        // answered `"workbench"` for the same screen this calls `"editor"`, so an agent that read the wrong one
        // was wrong two times in three (see #598, where a terminal chord was measured against the wrong field).
        "screen": screen.map(|s| match *s.get() {
            crate::screen::Screen::Launcher => "launcher",
            crate::screen::Screen::Loading => "loading",
            crate::screen::Screen::Project => "project",
            crate::screen::Screen::Editor => "editor",
        }),
        // **Whether the person has paused the agent's writes, and what that pause has refused** (NS-09, #721).
        // Before this, an agent learned the switch was on only when its write came back refused, and nothing it
        // could read counted the refusals — so it could not tell one refusal from ten, or a fresh pause from a
        // stale one. Both answers are one sentence long: Yang et al. 2024 (10.48550/arxiv.2405.15793) state the
        // rule the shape follows — informative but concise — and Horvitz 1999 (10.1145/302979.303030) is why the
        // fact deserves to be readable at all: an agent weighing whether to defer needs to see that the person
        // asked it to. A missing resource is a harness without the Night Shift's plugin, and reads as unpaused.
        "agent_writes": json!({
            "paused": pause.as_deref().is_some_and(|p| p.0),
            "refused": pause_refusals.as_deref().map_or(0, crate::night_shift::PauseRefusals::count),
        }),
        // **Where the person's attention is** (UX-30, #751): the camera, the lock, the selection, what
        // their hands are doing and whether the chrome has receded.
        //
        // **A read, and the one an agent needs before it moves the view.** `blueprint_frame_view` defers
        // while `hands` is `on_the_view`, and this is how an agent decides for itself whether to ask now
        // or wait: there is no chip and no "now" button, because the read alone is enough to choose with.
        // Lehmann et al. 2026 (10.1145/3772318.3790648) measured agent-started work as accepted far less
        // often and reported as overwhelming; Fairy Cursor's participants asked for an agent that *"only
        // follow[s] when the primary cursor pauses"*, and a published hands value is what lets an agent
        // honour that without a rule of its own.
        "attention": attention_json(attention, keys_live.as_deref()),
    }))
}

/// **`blueprint/state.attention`** (UX-30, #751): the camera, the lock, the selection, the person's hands
/// and whether the chrome has receded.
///
/// **Every field is a read of state the editor already holds**, so the answer costs nothing and cannot
/// disagree with the verb it describes: `hands` is [`crate::follow::Following::hands`], the one function
/// `blueprint/frame_view` asks, and `lock`/`selection` are the pair the `"selection"` frame target reads.
fn attention_json(attention: Attention, live: Option<&crate::keys::Live>) -> Value {
    let hands = attention.following.as_deref().map_or(crate::follow::Hands::Still, |f| f.hands(live));
    json!({
        "camera": attention.rig.as_deref().map(|rig| json!({
            "focus": [rig.focus.x, rig.focus.y, rig.focus.z],
            "height_m": rig.height,
            "yaw_deg": rig.yaw.to_degrees(),
        })),
        "lock": attention.lock.as_deref().and_then(|l| l.placement_id()),
        "selection": attention.selection.as_deref().map(|s| s.ids().to_vec()).unwrap_or_default(),
        "hands": hands.as_str(),
        "receded": attention.shell.is_some_and(|shell| shell.the_rest_is_hidden()),
        // **What an agent's own frame is waiting on**, so a deferred call is not a fact only its answer
        // held: `null` when nothing of an agent's is held.
        "frame_waiting": attention.following.as_deref().and_then(|f| f.pending_frame()).map(|held| json!({
            "what": held.framing.what,
            "asked_at_s": held.asked_at,
        })),
        // **The pieces the Night Shift changed that the person has not looked at** (UX-31, #752): the
        // ids the gizmo underlines, in the map's own row order. **Read from the log, not from the
        // count `unseen_agent_changes` keeps**: that count holds no placement ids, and it reads only
        // the log's last 64 KiB. `marked::Marked` compares, per piece, the newest agent line against
        // the person's own, so a person's later edit of the piece clears it.
        "marked": attention.marked.as_deref().map(|m| m.ids().to_vec()).unwrap_or_default(),
    })
}

/// **`blueprint/state.ui` — where the person is looking** (UI-90, #256; `docs/ui/vision.md` §4).
///
/// **Three answers, and none of them is "what is on screen"** (#601): that is `blueprint/state.screen`,
/// and a second spelling of it here is what made an agent's read of the state wrong two times in three.
/// What is left is what the three questions are:
///
/// | field | answers |
/// |---|---|
/// | `workspace` | which workspace is open, or `null` before one is — **including while the launcher is up**, where it names the workspace behind it |
/// | `panels` | which panels that workspace shows, empty when none is |
/// | `focus` | which region has the keyboard: `viewport`, `text_field`, `filter` or `journal` |
///
/// `focus` is read before `blueprint/run_command`, which is refused when the region that holds the keys
/// is not its own. `workspace` is `null` on the launcher only when no workspace has been opened in this
/// process; it is the editor's held workspace either way, so "which job am I in" is answered from the
/// launcher too.
fn ui_json(door: Option<&crate::workspace::Workspace>, live: Option<&crate::keys::Live>) -> Value {
    use crate::keys::{Context, Holder};
    // **`workspace` is the workspace that is open, and `null` when none is.** A leave is a full teardown
    // (`screen::close_the_door` drops `Opened`, `Workspace` with it), so on the launcher this is null and
    // that is the answer: no workspace is open. It used to read `null` off the *workbench* as well, which
    // made "which workspace" and "is the workbench up" the same question — the defect #601 names. A reader
    // that wants "is the workbench up" reads `screen`; this answers only which workspace is open.
    let workspace = door.map(|d| d.label());
    let panels: Vec<&'static str> = door.map_or_else(Vec::new, |d| d.panels().iter().map(|m| m.label()).collect());
    let focus = match live.map(|l| (l.0, l.2)) {
        // **No region has the keys while no workbench is up**, which a reader tells from `panels` being
        // empty: `focus` names the region within the workbench's frame.
        Some((Context::Typing, _)) => "text_field",
        Some((_, Holder::Filter)) => "filter",
        Some((_, Holder::Journal)) => "journal",
        // **A shell's hold has a name of its own** (#667): an agent staging a state reads *which*
        // region has the keys, and "a terminal" is a different answer from "a text field" — the
        // terminal is why a chord did nothing in the state that was captured.
        Some((_, Holder::Terminal)) => "terminal",
        _ => "viewport",
    };
    json!({
        "workspace": workspace,
        "panels": panels,
        "focus": focus,
    })
}

/// The most repeats `blueprint_state` names; `total` always counts them all.
const REPEATS_CAP: usize = 10;

/// **The visible repeats of a map, as `blueprint_state` reports them**, under the project's rules. A
/// rules file that cannot be read is named in `error` with no repeats, never read as the defaults.
fn repetition_json(
    placements: &[blueprint_model::map::Placed],
    library: &blueprint_model::library::Library,
    project_dir: &std::path::Path,
) -> Value {
    use blueprint_model::repetition::{repeats, Role};
    let rules = match load_repetition(project_dir) {
        Ok(r) => r,
        Err(e) => return json!({"repeats": [], "total": 0, "error": e}),
    };
    let all = repeats(placements, library, &rules);
    let rows: Vec<Value> = all
        .iter()
        .take(REPEATS_CAP)
        .map(|r| {
            json!({
                "descriptor": r.descriptor,
                "patched": r.patch.is_some(),
                "role": match r.role { Role::Structure => "structure", Role::Clutter => "clutter" },
                "pieces": r.pieces,
                "pairs": r.pairs,
                "score": r.score,
            })
        })
        .collect();
    json!({"repeats": rows, "total": all.len(), "error": null})
}

/// `<project_dir>/repetition.yaml`, or the default rules when there is no such file; any other
/// failure to read or parse it is the error, naming the file. Shared by `blueprint_state` and the
/// status bar's `REPEATS` line (#139), so the two cannot disagree.
pub(crate) fn load_repetition(
    project_dir: &std::path::Path,
) -> Result<blueprint_model::repetition::RepetitionRules, String> {
    use blueprint_model::repetition::{RepetitionRules, FILE};
    let path = project_dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => RepetitionRules::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RepetitionRules::default()),
        Err(e) => Err(e.to_string()),
    }
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// **The relations beside a map, checked against its placements**, as `blueprint_state` reports them.
/// No file is no relations and no error; a file that cannot be read or parsed is named in `error`,
/// never read as an empty list.
fn relations_json(placements: &[blueprint_model::map::Placed], map_path: &std::path::Path) -> Value {
    use blueprint_model::relations::{check_map, path_for_map, Outcome, Relations};
    let path = path_for_map(map_path);
    let loaded = match std::fs::read_to_string(&path) {
        Ok(text) => Relations::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Relations::default()),
        Err(e) => Err(e.to_string()),
    };
    let relations = match loaded {
        Ok(r) => r,
        Err(e) => {
            return json!({"relations": [], "unmet": 0, "missing": 0, "error": format!("{}: {e}", path.display())})
        }
    };
    let (mut unmet, mut missing) = (0, 0);
    let rows: Vec<Value> = relations
        .relations
        .iter()
        .zip(check_map(placements, &relations))
        .map(|(r, outcome)| {
            let (word, measured, by, missing_id) = match outcome {
                Outcome::Met { measured } => ("met", Some(measured), None, None),
                Outcome::Unmet { measured, by } => {
                    unmet += 1;
                    ("unmet", Some(measured), by, None)
                }
                Outcome::Missing { id } => {
                    missing += 1;
                    ("missing", None, None, Some(id))
                }
            };
            json!({
                "of": r.of,
                "kind": serde_json::to_value(&r.kind).unwrap_or(Value::Null),
                "outcome": word,
                "measured": measured,
                "by": by,
                "missing_id": missing_id,
            })
        })
        .collect();
    json!({"relations": rows, "unmet": unmet, "missing": missing, "error": null})
}

/// The most dead-end faces `blueprint_state` names; `total` always counts them all.
const DEAD_ENDS_CAP: usize = 20;

/// **The kit's dead ends** as `blueprint_state` reports them (#142 slice 2): the first
/// [`DEAD_ENDS_CAP`] of `adjacency::dead_ends`, sorted by piece and side, and the full count.
fn dead_ends_json(library: &blueprint_model::library::Library, divisions: u32) -> Value {
    use blueprint_model::adjacency::{dead_ends, dir_name};
    let all = dead_ends(library, divisions);
    let faces: Vec<Value> = all
        .iter()
        .take(DEAD_ENDS_CAP)
        .map(|d| {
            // The piece nearest to closing it (#145), with the cells that keep it from it.
            let closest = d.closest.as_ref().map(|c| {
                let misses: Vec<Value> = c
                    .misses
                    .iter()
                    .map(|m| json!({"at": m.at, "want": m.want, "found": m.found}))
                    .collect();
                json!({"piece": c.piece, "turn": u32::from(c.turn) * 90, "misses": misses})
            });
            json!({
                "piece": d.piece,
                "dir": dir_name(d.dir),
                "face": d.face,
                "closest": closest,
                "message": d.message,
            })
        })
        .collect();
    json!({"faces": faces, "total": all.len()})
}

/// **The kit stress tests that build with the kit** (#171), as `blueprint_state` reports them: the loop
/// `adjacency::ring` closes and the room `adjacency::room` opens, each piece as `{piece, turn}` with
/// its turn in degrees, or null when the kit cannot build it. `declared` counts the pieces that carry
/// an edge token; with none there is no declared seam to try, so both are null without a search and
/// `declared: 0` says the nulls are about an unlabelled kit, not a failing one.
fn stress_json(library: &blueprint_model::library::Library, divisions: u32) -> Value {
    use blueprint_model::adjacency::{ring, room};
    let declared = library
        .descriptors
        .iter()
        .filter(|d| {
            d.subgrid
                .as_ref()
                .is_some_and(|g| g.cells.iter().any(|c| c.edge.is_some()))
        })
        .count();
    if declared == 0 {
        return json!({"declared": 0, "ring": null, "room": null});
    }
    let cell = |(piece, q): &(String, u8)| json!({"piece": piece, "turn": u32::from(*q) * 90});
    let ring = ring(library, divisions).map(|r| r.pieces.iter().map(cell).collect::<Vec<_>>());
    let room = room(library, divisions).map(|r| {
        r.pieces
            .iter()
            .map(|row| row.iter().map(cell).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    });
    json!({"declared": declared, "ring": ring, "room": room})
}

/// **The project's standards, checked against its library**, as `blueprint_state` reports them: every
/// breach, every rule that covers no piece, and every pair of rules whose modules do not nest (#168).
/// No file is no rules and no error; a file that cannot be read or parsed is named in `error`, never
/// read as an empty list.
fn standards_json(library: &blueprint_model::library::Library, project_dir: &std::path::Path) -> Value {
    use blueprint_model::standards::{check, idle, unnested};
    let standards = match load_standards(project_dir) {
        Ok(s) => s,
        Err(e) => return json!({"breaches": [], "idle": [], "unnested": [], "error": e}),
    };
    let rows: Vec<Value> = check(library, &standards).iter().map(breach_json).collect();
    let pairs: Vec<Value> = unnested(&standards).iter().map(unnested_json).collect();
    json!({"breaches": rows, "idle": idle(library, &standards), "unnested": pairs, "error": null})
}

/// **One piece's breaches of the project's standards** (#138 slice 3), as `piece_import` reports
/// them on admission: `{breaches, error}`, the same rows `blueprint_state` gives, for that piece alone.
/// The second value names each broken rule once, in file order, for a summary; empty when it breaks
/// none or the file could not be read.
pub(crate) fn piece_standards_json(
    piece: &blueprint_model::descriptor::Descriptor,
    project_dir: &std::path::Path,
) -> (Value, Vec<String>) {
    let breaches = match load_standards(project_dir) {
        Ok(s) => piece_breaches(piece, &s),
        Err(e) => return (json!({"breaches": [], "error": e}), Vec::new()),
    };
    let mut rules: Vec<String> = Vec::new();
    for b in &breaches {
        if !rules.contains(&b.rule) {
            rules.push(b.rule.clone());
        }
    }
    let rows: Vec<Value> = breaches.iter().map(breach_json).collect();
    (json!({"breaches": rows, "error": null}), rules)
}

/// **One piece's breaches of `standards`**, in file order. Shared by `piece_import`'s answer and the
/// Meshes pane (#138), so the two cannot disagree.
pub(crate) fn piece_breaches(
    piece: &blueprint_model::descriptor::Descriptor,
    standards: &blueprint_model::standards::Standards,
) -> Vec<blueprint_model::standards::Breach> {
    use blueprint_model::library::Library;
    let one = Library {
        version: blueprint_model::library::LIBRARY_VERSION,
        note: None,
        descriptors: vec![piece.clone()],
    };
    blueprint_model::standards::check(&one, standards)
}

/// **The pairs of sub-kit modules that do not nest which `piece` is part of** (#168 slice 3): each
/// pair `standards::unnested` names where a rule with a module that covers `piece` is one of the
/// two, in file order. Rules are matched by name, as every report names them. The Meshes pane's.
pub(crate) fn piece_unnested(
    piece: &blueprint_model::descriptor::Descriptor,
    standards: &blueprint_model::standards::Standards,
) -> Vec<blueprint_model::standards::Unnested> {
    let covering: Vec<&str> = standards
        .rules
        .iter()
        .filter(|r| r.multiple_of.is_some() && r.covers(piece))
        .map(|r| r.name.as_str())
        .collect();
    if covering.is_empty() {
        return Vec::new();
    }
    blueprint_model::standards::unnested(standards)
        .into_iter()
        .filter(|u| u.rules.iter().any(|n| covering.contains(&n.as_str())))
        .collect()
}

/// `<project_dir>/standards.yaml`, or no rules when there is no such file; any other failure to read
/// or parse it is the error, naming the file.
pub(crate) fn load_standards(
    project_dir: &std::path::Path,
) -> Result<blueprint_model::standards::Standards, String> {
    use blueprint_model::standards::{Standards, FILE};
    let path = project_dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Standards::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Standards::default()),
        Err(e) => Err(e.to_string()),
    }
    .map_err(|e| format!("{}: {e}", path.display()))
}

fn dim_name(d: blueprint_model::standards::Dim) -> &'static str {
    use blueprint_model::standards::Dim;
    match d {
        Dim::Width => "width",
        Dim::Depth => "depth",
        Dim::Height => "height",
    }
}

fn breach_json(b: &blueprint_model::standards::Breach) -> Value {
    use blueprint_model::standards::Why;
    let (why, bound) = match b.why {
        Why::Unmeasured => ("unmeasured", None),
        Why::BelowMin(v) => ("below_min", Some(v)),
        Why::AboveMax(v) => ("above_max", Some(v)),
        Why::NotMultipleOf(v) => ("not_multiple_of", Some(v)),
    };
    json!({
        "piece": b.piece,
        "rule": b.rule,
        "dim": dim_name(b.dim),
        "found": b.found,
        "why": why,
        "bound": bound,
    })
}

/// **Two sub-kit modules that do not nest** (#168): the rules, their dimensions and modules in file
/// order, where runs of the two land on one grid line again (`null` when not within
/// `standards::MEET_WITHIN` lengths of the larger), and [`unnested_message`].
fn unnested_json(u: &blueprint_model::standards::Unnested) -> Value {
    json!({
        "rules": &u.rules,
        "dims": u.dims.map(dim_name),
        "modules": u.modules,
        "meet": u.meet,
        "message": unnested_message(u),
    })
}

/// **The sentence naming two modules that do not nest**, and where they meet again: one wording for
/// `blueprint_state.standards.unnested` and the Meshes pane (#168), so the agent and the person read
/// the same thing.
pub(crate) fn unnested_message(u: &blueprint_model::standards::Unnested) -> String {
    use blueprint_model::standards::MEET_WITHIN;
    let [a, b] = &u.rules;
    let [ma, mb] = u.modules;
    let [da, db] = u.dims.map(dim_name);
    let meet = match u.meet {
        Some(m) => format!("they share a grid line only every {m} m"),
        None => format!("they share no grid line within {MEET_WITHIN} lengths of {} m", ma.max(mb)),
    };
    format!("{a} ({da}, {ma} m) and {b} ({db}, {mb} m) do not nest: {meet}")
}

/// **The parameters of `blueprint/pieces`.** Every filter is optional, and they combine: a piece is
/// named only if it passes all of them. `pieces_from` is the page to read, counted in the filtered
/// list.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PiecesParams {
    /// The first piece to name, counted in the filtered list. `0` is the start of the list.
    pub pieces_from: usize,
    /// Only the pieces that name a mesh. A flat piece with no mesh is a footprint, not a model.
    pub with_mesh: bool,
    /// Only the pieces with no labelled axis: no label record at all, or a record that labels
    /// none of its axes. `false` keeps every piece.
    pub unlabelled: bool,
    /// Only the pieces with at least one axis that a model wrote and no person has confirmed.
    pub by_model: bool,
    /// Only the pieces whose label record says exactly this confidence: `high`, `medium` or `low`.
    pub confidence: Option<String>,
    /// Only the pieces whose id contains this text.
    pub id_contains: Option<String>,
}

/// The six axes a label record can cover, each with the value the descriptor names on it. The
/// order is the schema's, so a row reads the same way every time.
fn axis_values(d: &Descriptor) -> [(&'static str, Axis, Value); 6] {
    [
        ("kind", Axis::Kind, json!(d.kind)),
        ("effects", Axis::Effects, json!(d.effects)),
        ("look", Axis::Look, json!(d.look)),
        ("surfaces", Axis::Surfaces, json!(d.offers.surfaces)),
        ("mount", Axis::Mount, serde_json::to_value(&d.mount).unwrap_or(Value::Null)),
        ("note", Axis::Note, json!(d.note)),
    ]
}

/// **The label provenance of one piece**: the record's model, date and confidence, and each
/// labelled axis with its value and who wrote it. A piece with no record reads the same shape,
/// with every field `null` and no axes, so a row never changes shape with its provenance.
///
/// Returns the provenance, whether the piece is unlabelled (no axis labelled), and whether any
/// axis was written by a model or an agent and never confirmed by a person.
fn provenance(d: &Descriptor) -> (Value, bool, bool) {
    let mut axes = serde_json::Map::new();
    for (name, axis, value) in axis_values(d) {
        let Some(by) = d.labels.as_ref().and_then(|l| l.by.get(axis)) else {
            continue;
        };
        let by = match by {
            By::Model => "model",
            By::Human => "human",
            By::Agent => "agent",
        };
        axes.insert(name.to_owned(), json!({"value": value, "by": by}));
    }
    let by_model = d.labels.as_ref().is_some_and(|l| l.by.any_unconfirmed());
    let unlabelled = axes.is_empty();
    let (model, at, confidence) = match &d.labels {
        Some(l) => (l.model.clone(), Some(l.at.clone()), l.confidence.map(|c| c.to_string())),
        None => (None, None, None),
    };
    let model_at = d.labels.as_ref().and_then(|l| l.model_date()).map(str::to_owned);
    let labels = json!({"model": model, "model_at": model_at, "at": at, "confidence": confidence, "axes": axes});
    (labels, unlabelled, by_model)
}

/// **`blueprint/pieces` — the library's pieces, a page at a time.**
///
/// **A read.** The same paging as `blueprint/state`'s `descriptor_ids`: a capped page, the true
/// `total` for the filtered list so a reader can tell a full list from a cut one, and
/// `pieces_next` for the next page. Each row carries the fields a piece is chosen by (its id, the
/// mesh it is drawn with, and its kinds, effects and looks) and its label provenance: who labelled
/// each axis, the record's model, date and confidence.
fn editor_pieces(In(params): In<PiecesParams>, loaded: Loaded) -> Result<Value, String> {
    const PIECE_CAP: usize = 50;
    let wanted = params.confidence.as_deref().map(str::parse::<Confidence>).transpose()?;
    // **No project is not an empty library.** An empty page here read as "nothing needs labelling".
    let Some(project) = loaded.project else {
        return Err(
            "no project is open, so there is no library to list: open a project (start the editor \
             on its root) and ask again"
                .to_string(),
        );
    };
    let filtered: Vec<(&Descriptor, Value, bool)> = project
        .library
        .descriptors
        .iter()
        .filter_map(|d| {
            let (labels, unlabelled, by_model) = provenance(d);
            let passes = (!params.with_mesh || d.mesh.is_some())
                && (!params.unlabelled || unlabelled)
                && (!params.by_model || by_model)
                && wanted.is_none_or(|w| d.labels.as_ref().and_then(|l| l.confidence) == Some(w))
                && params.id_contains.as_deref().is_none_or(|text| d.id.contains(text));
            passes.then_some((d, labels, unlabelled))
        })
        .collect();
    let total = filtered.len();
    let from = params.pieces_from;
    let pieces: Vec<Value> = filtered
        .iter()
        .skip(from)
        .take(PIECE_CAP)
        .map(|(d, labels, unlabelled)| {
            json!({
                "id": d.id,
                "mesh": d.mesh,
                "kind": d.kind,
                "effects": d.effects,
                "look": d.look,
                "unlabelled": unlabelled,
                "labels": labels,
            })
        })
        .collect();
    let pieces_next = (from.saturating_add(PIECE_CAP) < total).then(|| from + PIECE_CAP);
    let filtered_by = params.with_mesh
        || params.unlabelled
        || params.by_model
        || params.confidence.is_some()
        || params.id_contains.is_some();
    // **Named only on a filtered page**: an unfiltered page is narrowed by nothing, so it names no
    // filter. The `how_to_read_more` sentence is the one that always applies.
    let how_to_narrow = pieces_next.filter(|_| filtered_by).map(|n| {
        format!(
            "the list is capped at {PIECE_CAP} rows: narrow it with with_mesh, unlabelled, by_model, \
             confidence or id_contains, or read the rest with pieces_from={n}"
        )
    });
    Ok(json!({
        "total": total,
        "pieces": pieces,
        "pieces_next": pieces_next,
        "how_to_read_more": pieces_next.map(|n| format!("pass pieces_from={n} to read the rest")),
        "how_to_narrow": how_to_narrow,
    }))
}

/// **`blueprint/capture_sequence_start` — begin a capture sequence.**
///
/// **A refusal, and not a note** — the sequence is an agent's request, and a request that cannot
/// be honoured has to say so where the agent reads it.
fn capture_sequence_start(
    In(p): In<crate::sequencer::SequenceParams>,
    time: Res<Time>,
    mut sequencer: ResMut<crate::sequencer::Sequencer>,
) -> Result<Value, String> {
    let id = sequencer.start(&p, time.elapsed_secs())?;
    Ok(json!({ "id": id }))
}

/// **`blueprint/capture_sequence_status` — what the sequence is doing.**
fn capture_sequence_status(
    In(p): In<crate::sequencer::StatusParams>,
    sequencer: Res<crate::sequencer::Sequencer>,
) -> Result<Value, String> {
    Ok(sequencer.status(p.id))
}

/// **`blueprint/stage_panel` — put the shell on one panel, for a capture** (UI-92, #258).
///
/// The one door `tools/demo/record.py`'s `stage` step and an agent use: [`crate::stage_panels::arrange`] does the
/// arranging, so a clip and an agent cannot disagree about what staging a panel means. Queued for the end of the
/// frame, because a screen change and a dock's layout are both read by schedules after this one.
///
/// **A refusal, and not a note**: a name the shell has not got, or a workbench panel asked for from the launcher, is
/// answered with what is available rather than by leaving the editor where it was and letting the capture show the
/// wrong panel.
fn stage_panel(In(params): In<Value>, world: &mut World) -> Result<Value, String> {
    let wanted = panel_named(&params)?;
    let staged = crate::stage_panels::arrange(world, &wanted)?;
    Ok(staged_answer(&staged))
}

/// **The panel a request names**, or the refusal naming the ones the shell has.
fn panel_named(params: &Value) -> Result<String, String> {
    Ok(params
        .get("panel")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("pass panel: one of {}.", crate::stage_panels::names()))?
        .to_owned())
}

/// **What a staged panel answers**: the panel, the screen it is on now, and that it was arranged.
fn staged_answer(staged: &crate::stage_panels::Staged) -> Value {
    json!({
        "panel": staged.id,
        "screen": format!("{:?}", staged.screen),
        "staged": true,
    })
}

/// **`blueprint/stage_panel`'s answer, read back**: what the shell is on now, so a caller can confirm the arrangement
/// before it starts a sequence.
fn staged_panels(_: In<Value>, screen: Option<Res<State<crate::screen::Screen>>>) -> Result<Value, String> {
    let panels: Vec<Value> = crate::stage_panels::STAGES
        .iter()
        .map(|stage| json!({"panel": stage.id, "screen": crate::stage_panels::is_screen(stage.id)}))
        .collect();
    Ok(json!({
        "panels": panels,
        "screen": match screen.as_deref() {
            Some(state) => format!("{:?}", state.get()),
            None => "none".to_owned(),
        },
    }))
}

/// **`blueprint/operation_list` — the operation index, and one operation's help.**
///
/// **A discovery tool, not a page of tools.** The MCP server exposes one tool per operation, but
/// the *BRP* surface is one list, because a BRP caller can ask. **The always-loaded MCP toolset
/// stays small** and the rare ones are found here.
///
/// **An index, not a schema dump** (NS-10, #722). With no arguments it answers
/// `{"total", "operations": [{operation, summary, undo}]}` in registry order: the name, **one
/// sentence** of what the operation does, and how it is undone. **No row carries `parameters`** —
/// that is the whole point, and the point SWE-agent, RAG-MCP and the MCP-metadata study all make
/// from measurement: an agent shown every schema chooses worse than one shown a sentence and the
/// search that finds the right one. `summary` is [`crate::ops_help::summary`]: the first sentence of
/// the schema's top-level `description`, cut at a word to [`crate::ops_help::SUMMARY_CHARS`]
/// characters with `…`; **an operation with no description is an error, never an empty summary**.
///
/// **`{"query": "..."}` searches instead of listing** (#141): the same compact rows, the operations
/// `ops::search` finds, best first, with the query and the registry's `total` beside them, so a
/// caller knows how much it did not read. No query, or a blank one, lists every operation.
///
/// **`{"operation": "data_set"}` answers for one operation** (#444): its parameters and one example call
/// ([`crate::ops_help::help`]), a few hundred bytes — **and it is the only form that returns parameters**. The name is exact; one that is
/// not an operation is refused naming the closest ones. `operation` and `query` are two ways to ask, and asking both is refused.
///
/// **`{"kind": "placement"}` filters to the family that fits what was pointed at** (#725, NS-21): the same
/// compact rows, in registry order, ranked by `query` when one is given. `kind` with `operation` is refused —
/// one is a filter and the other is a name — and a kind that is not one of `placement`, `cell`, `region` or
/// `style_area` is refused naming all four.
fn operation_list(In(p): In<serde_json::Value>) -> Result<Value, String> {
    let query = match p.get("query") {
        None | Some(Value::Null) => None,
        Some(Value::String(q)) if q.trim().is_empty() => None,
        Some(Value::String(q)) => Some(q.clone()),
        Some(other) => return Err(format!("`query` is text to search for, not {other}.")),
    };
    let kind = match p.get("kind") {
        None | Some(Value::Null) => None,
        Some(Value::String(k)) if k.trim().is_empty() => {
            return Err(format!(
                "`kind` is what was pointed at — {} — and it is blank.",
                blueprint_model::notes::AnchorKind::ALL.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")
            ));
        }
        Some(Value::String(k)) => match blueprint_model::notes::AnchorKind::named(k.trim()) {
            Some(kind) => Some(kind),
            None => {
                return Err(format!(
                    "`{}` is not a kind of thing a note points at. The kinds are {}.",
                    k.trim(),
                    blueprint_model::notes::AnchorKind::ALL.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")
                ));
            }
        },
        Some(other) => return Err(format!("`kind` is what was pointed at, not {other}.")),
    };
    let operation = match p.get("operation") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) if name.trim().is_empty() => {
            return Err("`operation` is the name of one operation, such as `data_set`, and it is blank.".to_owned());
        }
        Some(Value::String(name)) => Some(name.trim().to_owned()),
        Some(other) => return Err(format!("`operation` is the name of one operation, not {other}.")),
    };
    if let Some(name) = operation {
        if query.is_some() {
            return Err("`operation` names one operation and `query` searches them all: ask one or the other.".to_owned());
        }
        if kind.is_some() {
            return Err("`operation` names one operation and `kind` filters them by what was pointed at: ask one or the other.".to_owned());
        }
        let Some(op) = ops::find(&name) else {
            return Err(crate::ops_help::unknown(&name));
        };
        return Ok(crate::ops_help::help(op.as_ref()));
    }
    // **A compact row** (NS-10, #722): `crate::ops_help::row`, the one builder, so a note's brief and this index
    // name an operation the same way and a row without a sentence is an error in both (#725 review, item 5).
    let row = crate::ops_help::row;
    // **A kind filters, a query ranks, and the two compose** (#725, NS-21): `kind` alone is the family in
    // registry order; `kind` with `query` is that family best match first. The family is the filter, never a
    // second ranking, so a query cannot lift an operation the point does not fit.
    let listed: Vec<Box<dyn ops::Operation>> = match kind {
        Some(kind) => ops::fitting(kind),
        None => ops::registry(),
    };
    let Some(query) = query else {
        let list: Vec<Value> = listed.iter().map(|op| row(op.as_ref())).collect::<Result<_, _>>()?;
        return Ok(match kind {
            Some(kind) => json!({ "kind": kind.id(), "total": list.len(), "operations": list }),
            None => json!({ "total": list.len(), "operations": list }),
        });
    };
    let found: Vec<Value> = match kind {
        // **The family's order, ranked within it**: a query word that scores nothing leaves an operation out,
        // and a tie keeps the order `fitting` gave — so a word can never lift in what the point does not fit.
        Some(_) => {
            let scored = ops::search(&query);
            let family: Vec<&str> = listed.iter().map(|op| op.name()).collect();
            scored
                .iter()
                .filter(|op| family.contains(&op.name()))
                .map(|op| row(op.as_ref()))
                .collect::<Result<_, _>>()?
        }
        None => ops::search(&query).iter().map(|op| row(op.as_ref())).collect::<Result<_, _>>()?,
    };
    Ok(match kind {
        Some(kind) => json!({ "kind": kind.id(), "query": query, "total": listed.len(), "operations": found }),
        None => json!({ "query": query, "total": ops::registry().len(), "operations": found }),
    })
}

/// **`blueprint/operation_preview` — what an operation would change, and nothing changed.**
///
/// **A pure call.** The operation's `plan` runs and the answer is returned; `commit` never runs,
/// so nothing is written to the map, to the file, or to the log.
fn operation_preview(
    In(p): In<PreviewParams>,
    project: Option<ResMut<crate::project::Project>>,
    open: Option<ResMut<crate::project::OpenMap>>,
    menu: Option<Res<crate::project_assets::PointedAt>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut gates: Gates,
) -> Result<Value, String> {
    gates.hear("operation_preview");
    let Some(op) = ops::find(&p.operation) else {
        return Err(format!(
            "`{}` is not an operation this editor knows.",
            p.operation
        ));
    };
    let mut ctx = context(project, open, menu);
    if p.operation == "style_edit" {
        ctx.trust_file = gates.trust_file(state.as_deref().and_then(|s| s.trust.file.as_deref()));
    }
    match ops::preview(&ctx, op.as_ref(), &p.parameters) {
        Ok(plan) => {
            let shown = ops::preview_shows(&ctx, op.as_ref(), &p.parameters);
            // **A proposal is followed before it is applied** (AF-05, #361), through the same queue
            // and idle wait a change goes through.
            //
            // **Previews are followed while agent writes are paused**, which is the one place in this
            // file where the pause does not refuse: planning is exactly what a person watching an
            // agent may want to see, and nothing is written to refuse.
            gates.follow_a_preview(&shown, &crate::ops::preview_summary(op.as_ref(), &plan), state.as_deref_mut());
            Ok(json!({
                "operation": p.operation,
                "outcome": "previewed",
                // **Where the change would be seen** (AF-01, #357), read from the same function the
                // apply reads, so a preview and its apply cannot name different places.
                "shown": shown,
                "would_change": plan,
            }))
        }
        Err(e) => Ok(refused_answer(&p.operation, &e)),
    }
}

/// **Why the Meshes shelf cannot select this piece now, or `None` when it can (E-044).**
///
/// The plan reads the library and nothing else. The door, the job and the shelf filter are editor
/// state, so they are read here, where the editor's resources are in hand.
pub(crate) fn piece_select_refusal(
    door: Option<crate::workspace::Workspace>,
    mode: Option<crate::tiles::Mode>,
    project: Option<&crate::project::Project>,
    filters: Option<&crate::filter::Filters>,
    id: &str,
) -> Option<String> {
    use crate::tiles::Mode;
use crate::workspace::Workspace;
    if door != Some(Workspace::Kit) || mode != Some(Mode::Meshes) {
        return Some(
            "the Meshes shelf is not on screen. Open the kit door on its meshes panel first (door_open with door kit and tab meshes), then select the piece."
                .to_string(),
        );
    }
    // No project is open: the plan refuses it with the editor's own sentence.
    let (Some(project), Some(filters)) = (project, filters) else {
        return None;
    };
    if !filters.keeps(crate::filter::Pane::Candidates, id) {
        return Some(format!(
            "the shelf filter hides `{id}`. Clear the filter, then select the piece."
        ));
    }
    let known = project.library.descriptors.iter().any(|d| d.id == id);
    if known && project.measured.get(id).is_none() {
        if let Some(ns) = project.other_kit_of(id) {
            return Some(format!(
                "`{id}` belongs to kit `{ns}`, not the kit being authored (`{}`).",
                project.namespace
            ));
        }
        return Some(format!(
            "`{id}` is not on the shelf, because it has no measurement yet."
        ));
    }
    None
}

/// **`blueprint/operation_apply` — run one operation.**
///
/// **The one way an agent changes the editor.** It dispatches through
/// [`crate::ops::dispatch`], which is the same function a key handler calls — so the two front
/// ends cannot drift, and the log records the agent's work in the same file the human's work is
/// recorded in.
// Each resource is its own parameter, so an app without one still runs, and the ratchet tests that
// read this signature see each one; a bundle would hide them from both.
#[allow(clippy::too_many_arguments)]
fn operation_apply(
    In(p): In<ApplyParams>,
    // **For the one thing a `ResMut` cannot do: put a resource where there was none.** `map_open` can
    // load a project from the menu's root, and installing it is `Commands::insert_resource`.
    mut commands: Commands,
    mut project: Option<ResMut<crate::project::Project>>,
    mut open: Option<ResMut<crate::project::OpenMap>>,
    mut due: Option<ResMut<crate::watch::Due>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut gates: Gates,
    door: Option<Res<crate::workspace::Workspace>>,
    mut mode: Option<ResMut<crate::tiles::Mode>>,
    mut filters: Option<ResMut<crate::filter::Filters>>,
    mut import: Option<ResMut<crate::tiles::ImportState>>,
    menu: Option<Res<crate::project_assets::PointedAt>>,
    mut proposal: Option<ResMut<crate::editor::Proposal>>,
    mut clock: Option<ResMut<crate::editor::ProposalClock>>,
    // **Which screen the operation is being applied on (E-078).** `map_open` means two different
    // things and only the screen tells them apart: from a door it asks for the Map door, and from the
    // menu it is an *entry* — the same switching the MAPS column's Enter makes. **Read the state, not
    // the presence of a resource**: `PointedAt` is inserted when a project is opened and stays on every screen,
    // and `EditorState`'s absence is a fact about the editor, not a name for the menu.
    screen: Option<Res<State<crate::screen::Screen>>>,
    mut screen_next: Option<ResMut<NextState<crate::screen::Screen>>>,
    // **An agent's armed composition is the Map's (E-002)**, as a picker row's click arms it.
    mut composition_armed: Option<ResMut<crate::compose::Armed>>,
) -> Result<Value, String> {
    let Some(op) = ops::find(&p.operation) else {
        return Err(format!(
            "`{}` is not an operation this editor knows. The known ones are: {}.",
            p.operation,
            ops::registry()
                .iter()
                .map(|o| o.name())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    };
    gates.hear("operation_apply");
    // **Paused: a write is refused before anything is planned, and a preview still answers.** The refusal is the
    // editor's own sentence, on the status line as a problem and in the answer; nothing is changed or logged.
    if !p.dry_run && gates.pause.as_deref().is_some_and(|pause| pause.0) {
        let why = crate::night_shift::refusal(&p.operation);
        gates.refuse();
        if let Some(state) = state.as_mut() {
            state.problem_agent_refusal(&p.operation, &why);
        }
        return Ok(json!({
            "operation": p.operation,
            "outcome": "refused",
            "refusal": why,
        }));
    }
    // **A door is refused before anything is planned when the editor cannot cross to it now (gaps 6,
    // 10 and 11).** A question on screen, a leaving question, or a door already waiting owns the next
    // frame. The refusal is the editor's own sentence, and nothing is written or logged.
    if p.operation == "door_open" {
        let asking = gates.labeller.confirm.as_deref().is_some_and(|c| c.is_open());
        if let Some(why) = state
            .as_deref()
            .and_then(|s| crate::editor::door_refusal(s, asking))
        {
            if let Some(state) = state.as_mut() {
                state.problem_agent_refusal(&p.operation, why);
            }
            return Ok(json!({
                "operation": p.operation,
                "outcome": "refused",
                "refusal": why,
            }));
        }
    }

    // **A piece is selected only from the Meshes shelf, as the shelf shows it (E-044).** A refusal
    // changes nothing and is logged nowhere, as a refused door is not.
    if p.operation == "piece_select" {
        let id = p.parameters.get("id").and_then(Value::as_str).unwrap_or_default();
        if let Some(why) = piece_select_refusal(
            door.as_deref().copied(),
            mode.as_deref().copied(),
            project.as_deref(),
            filters.as_deref(),
            id,
        ) {
            if let Some(state) = state.as_mut() {
                state.problem_agent_refusal(&p.operation, &why);
            }
            return Ok(json!({
                "operation": p.operation,
                "outcome": "refused",
                "refusal": why,
            }));
        }
    }
    // **The fence of a held note (#92, #706)**, found before anything is written, for a preview and an
    // apply alike: a preview never says "would change" for a change the apply would refuse.
    //
    // **The lease decides who is asking.** A name the call carries is only what the fence answers to;
    // the note the agent holds on this map is what widens or narrows it. Without a held note there is
    // no fence, which is the old behaviour for an agent that has claimed nothing.
    let read = Ctx {
        view: None,
        trust_file: None,
        decisions: None,
        root: None,
        project: project.as_deref().cloned(),
        open: open.as_deref().cloned(),
        source: Source::Agent,
        session: crate::ops::session_id(),
        proposal: proposal.as_deref().and_then(|r| r.0.clone()),
    };
    //
    // **A stopped note outranks a held one**: the person said stop, and the agent's next write under
    // that note is refused until it claims again (#707).
    //
    // **The one write a stop does not refuse is the one that lifts it**: `note_undo_work` puts the
    // note back — it is sent again — and the person's review of the stopped work is exactly that
    // undo, so the door lets the walk through and the operation itself decides who may make it. Every
    // other word is the agent's, and a stop refuses it.
    let refusal = if p.operation == "note_undo_work" {
        None
    } else {
        crate::ops_notes::stopped_note(&read).or_else(|| {
            let (_, holder) = crate::ops_notes::held_note(&read)?;
            // **The pieces it named are kept for the card** (#713): *Widen to N things* offers the
            // person exactly the ids the refusal refused, and a press adds them to the note.
            let (why, outside) = crate::ops_notes::fence_refusal_naming(&read, &holder, &p.operation, &p.parameters)?;
            let held = crate::ops_notes::held_note(&read).map(|(id, _)| id);
            if let (Some(state), Some(id)) = (state.as_mut(), held) {
                state.widening.record(&id, outside.iter().map(|o| o.id.clone()).collect());
            }
            Some(why)
        })
    };
    if let Some(why) = refusal {
        return Ok(json!({
            "operation": p.operation,
            "outcome": "refused",
            "refusal": why,
        }));
    }
    // **A preview is the plan, and nothing else.**
    //
    // **And a preview takes the resources by *reference*, not by ownership** — a preview that
    // took them mutably would mark them changed, and every system gated on a change would
    // rebuild the interface for a call that changed nothing.
    if p.dry_run {
        let read_project = project.as_deref();
        let read_open = open.as_deref();
        let mut view = op.changes_view().then(|| gates.view_in(state.as_deref(), read_project, import.as_deref(), filters.as_deref()));
        // **A label operation reads the labeller** (E-002, #129 slice 34). A preview asks no endpoint whether it is reachable:
        // that is a probe over the network, and a preview is the plan and nothing else.
        if p.operation.starts_with("labels_")
            && let (Some(view), Some(project), Some(import), Some(filters)) = (view.as_mut(), read_project, import.as_deref(), filters.as_deref())
            && let Some((cursor, _)) = gates.labeller.cursor(false, project, import, filters)
        {
            view.labels = cursor;
        }
        if p.operation.starts_with("shelf_")
            && let Some(view) = view.as_mut()
            && let Some(shelf) = gates.shelf_in(mode.as_deref().copied(), read_project, import.as_deref(), filters.as_deref())
        {
            view.shelf = shelf;
        }
        // **A step of the bench's history reads the history** (E-002, #129 slice 35), for a preview and a call alike.
        if p.operation == "rig_history_step"
            && let (Some(view), Some(bench)) = (view.as_mut(), gates.bench.as_deref())
        {
            view.rig.history = bench.history();
        }
        let ctx = Ctx {
        view, decisions: None, trust_file: (p.operation == "style_edit").then(|| gates.trust_file(state.as_deref().and_then(|s| s.trust.file.as_deref()))).flatten(),
            root: menu.as_ref().map(|m| m.root.clone()),
            project: read_project.cloned(),
            open: read_open.cloned(),
            source: Source::Agent,
            session: crate::ops::session_id(),
            // **Cloned, not taken**, because a preview must not change anything — including the
            // layout standing on screen, which `layout_accept` reads.
            proposal: proposal.as_deref().and_then(|r| r.0.clone()),
        };
        return match ops::preview(&ctx, op.as_ref(), &p.parameters) {
            Ok(plan) => {
                let shown = ops::preview_shows(&ctx, op.as_ref(), &p.parameters);
                // **`dry_run` is a preview and is followed as one** (AF-05, #361): an agent that asks
                // what would change is showing the person the same proposal the preview tool shows.
                gates.follow_a_preview(&shown, &crate::ops::preview_summary(op.as_ref(), &plan), state.as_deref_mut());
                Ok(json!({
                    "operation": p.operation,
                    "outcome": "previewed",
                    "shown": shown,
                    "would_change": plan,
                }))
            }
            Err(e) => Ok(refused_answer(&p.operation, &e)),
        };
    }
    // **A write of the agent's is arriving** (DL-01, #460): an operation that writes no file (a camera move, a piece armed) is not one.
    if !op.writes().is_empty() {
        gates.turn_begins(project.as_deref().map(|record| record.root.as_path()));
    }
    // **And the real thing**, which takes the editor's own map and project and gives them back.
    let mut ctx = take(&project, &open);
    // **`style_edit` reads the person's store to refuse a page they have not allowed, and writes it for the text it leaves**: the store is where the
    // editor says it is, which this door knows and `Ctx` does not.
    if p.operation == "style_edit" {
        ctx.trust_file = gates.trust_file(state.as_deref().and_then(|s| s.trust.file.as_deref()));
    }
    // **The menu's root, when the menu is up**, so `map_create` has a directory before any door.
    ctx.root = menu.as_ref().map(|m| m.root.clone());
    ctx.view = op.changes_view().then(|| gates.view_in(state.as_deref(), ctx.project.as_ref(), import.as_deref(), filters.as_deref()));
    // **A label operation reads the labeller, and its answer is carried out below** (E-002, #129 slice 34), by the body a key's
    // request uses. A walk also asks whether the endpoint is reachable: it would otherwise burn its queue learning that.
    let mut gathered = None;
    if p.operation.starts_with("labels_")
        && let (Some(view), Some(project), Some(import), Some(filters)) =
            (ctx.view.as_mut(), ctx.project.as_ref(), import.as_deref(), filters.as_deref())
        && let Some((cursor, taken)) = gates.labeller.cursor(p.operation == "labels_walk", project, import, filters)
    {
        view.labels = cursor;
        gathered = Some(taken);
    }
    // **A shelf operation reads the shelf, and its answer is carried out below** (E-002, #129 slice 37), by the body a key's request uses.
    if p.operation.starts_with("shelf_")
        && let Some(view) = ctx.view.as_mut()
        && let Some(shelf) = gates.shelf_in(mode.as_deref().copied(), ctx.project.as_ref(), import.as_deref(), filters.as_deref())
    {
        view.shelf = shelf;
    }
    if p.operation == "rig_history_step"
        && let (Some(view), Some(bench)) = (ctx.view.as_mut(), gates.bench.as_deref())
    {
        view.rig.history = bench.history();
    }
    // **The proposal travels by value**, in and out, because it is not map data.
    ctx.proposal = proposal.as_deref_mut().and_then(|r| r.0.take());
    // **A proposal with no seed named gets the editor's own next one.** This is what makes two
    // `layout_propose` calls differ the way two `G` presses do; a caller that names a seed gets
    // exactly that seed, which is what makes a layout reproducible.
    let mut params = p.parameters.clone();
    if p.operation == "layout_propose"
        && params.get("seed").is_none()
        && let Some(state) = state.as_deref_mut()
    {
        params["seed"] = json!(state.next_seed());
    }
    // **What the change broke is measured against what was already there (E-074).** Taken before the
    // dispatch because `ctx` still holds the project and the map it is about to change, and consumed
    // by `put_back` below.
    let checked = crate::checks::wanted(&p.operation);
    let before = crate::checks::before(&p.operation, &ctx);
    // **The note the agent holds is stamped on the line** (#703), read from the lease and not from
    // the call: a line filed under a note the agent does not hold would let it speak for work it never
    // did. [`ops::dispatch_for_agent`] is the one entrance that stamps — this door, and a walk that
    // re-dispatches a note's own recorded parameters — so the finding lives there and not here.
    let applied = ops::dispatch_for_agent(&mut ctx, &p.operation, &params);
    // **And what is there now**, while `ctx` still owns both. `None` unless the operation applied and
    // changes a document: a refusal changed nothing, and a preview never reaches here.
    let checks = (checked && matches!(applied, Ok(ops::Applied::Done { .. })))
        .then(|| crate::checks::find(&ctx).map(|after| crate::checks::report(before.as_ref(), &after)))
        .flatten();
    let carried = ctx.proposal.take();
    // **The view the operation answered with goes back to the editor's own** (E-002, #129), as a key's does, **and only when the
    // dispatch applied**: a call refused after its commit (a log line that could not be written takes the change back) told the
    // agent "refused" and must not move the camera, rescan or queue rigs either (#129 review of slices 31-33).
    let view = ctx.view.take().filter(|_| matches!(applied, Ok(ops::Applied::Done { .. })));
    if let Some(mut view) = view {
        // **A rescan is a request** (E-002, #129 slice 33): the operation says the directory is wanted and the scan is the
        // Meshes tab's own, run against the project the operation held.
        let rescan = view.rescan;
        let edit = view.edit.take();
        let labels_answer = std::mem::take(&mut view.labels.answer);
        let shelf_answer = std::mem::take(&mut view.shelf.answer);
        let tiles_tab = view.shelf.tiles_tab;
        gates.apply_view(view, state.as_deref_mut(), import.as_deref_mut(), filters.as_deref_mut());
        if rescan
            && let (Some(import), Some(project)) = (import.as_deref_mut(), ctx.project.as_ref())
        {
            crate::tiles::scan(project, import);
        }
        // **A label request is carried out** (E-002, #129 slice 34): the answer and the operation's own sentence.
        if let (Some(taken), Ok(ops::Applied::Done { outcome, .. }), Some(import), Some(project)) =
            (gathered, &applied, import.as_deref_mut(), ctx.project.as_ref())
        {
            gates.labeller.take(labels_answer, &outcome.summary, taken, project, import);
        }
        // **A shelf request is carried out** (E-002, #129 slice 37): the answer and the operation's own sentence, by the body a key's
        // request uses, under the agent's name.
        if p.operation.starts_with("shelf_")
            && let (Ok(ops::Applied::Done { outcome, .. }), Some(import), Some(project)) = (&applied, import.as_deref_mut(), ctx.project.as_ref())
        {
            crate::tiles::take_shelf(import, project, &shelf_answer, &outcome.summary, tiles_tab, ops::Source::Agent);
        }
        // **A piece sent to the Meshes tab** (E-002, #129 slice 38): the answer and the operation's own sentence, written by the
        // body a key's `piece_edit` uses.
        if let (Some(id), Ok(ops::Applied::Done { outcome, .. }), Some(state), Some(mode), Some(import)) =
            (edit, &applied, state.as_deref_mut(), mode.as_deref_mut(), import.as_deref_mut())
        {
            crate::editor::take_edit(&id, &outcome.summary, state, mode, import);
        }
    }
    // **A project the operation LOADED is installed here, before the map goes back.** `map_open` can
    // load the project from the menu's root — that is what lets an agent make a map and then work in
    // it — and a write-back that skipped it left the editor holding a map and no project, which no
    // door can show. `put_back` cannot do it: it holds `Option<ResMut>`, and a `ResMut` cannot be
    // built outside a world. Measured: `map_create` applied, `map_open` applied, and the next call
    // reported an empty library because `Project` was still absent.
    // **A project the operation LOADED is installed, before the map goes back.** `map_open` can load
    // the project from the menu's root — that is what lets an agent make a map and then work in it —
    // and a write-back that skipped it left the editor holding a map and no project, which no door
    // can show. `put_back` cannot do it: it holds `Option<ResMut>`, and a `ResMut` cannot be built
    // outside a world. Measured: `map_create` applied, `map_open` applied, and the next call
    // reported an empty library because `Project` was still absent.
    //
    // The project and the map are taken together, because the map is a resource the editor can only
    // show *with* its project.
    let loaded = if project.is_none() {
        ctx.project.clone()
    } else {
        None
    };
    let opened = if open.is_none() { ctx.open.clone() } else { None };
    // **The map goes back either way** — changed, refused, or not — so the editor's own state is
    // never left holding a half-applied edit.
    put_back(&mut project, &mut open, ctx);
    // **On the menu, `map_open` enters the editor (E-078)** — and it does it the way the MAPS
    // column's Enter does, not by installing resources and hoping the screen follows.
    //
    // `Chosen` is what a switching carries: `screen::open_the_door` consumes it on the project page's transition into the editor and
    // installs the project and the map through `Opened::insert_into`, an exclusive system, so
    // `OnEnter(Editor)` — the very next schedule — finds them. Inserting `Project` here instead would
    // put a loaded project on a screen that has no door, and a `NextState` read one pass late would
    // run `OnEnter(Editor)` against a world with no project: the panic `open_the_door`'s own note
    // records. **So there is exactly one way into the editor, and this is it.**
    let on_menu = screen
        .as_deref()
        .is_some_and(|s| *s.get() == crate::screen::Screen::Project);
    let entering = matches!(&applied, Ok(ops::Applied::Done { .. }))
        && on_menu
        && p.operation == "map_open";
    if entering {
        match (loaded, opened) {
            (Some(mut fresh), Some(map)) => {
                // **The project remembers the map's name**, mirroring `args::open`: a switching from
                // the Kit door back to Maps reads it to know which map to reopen.
                fresh.open_map_name = Some(map.map.name.clone());
                commands.insert_resource(crate::screen::Chosen(crate::args::Opened {
                    project: fresh,
                    open_map: Some(map),
                    workspace: crate::workspace::Workspace::Map,
                    mode: crate::workspace::Workspace::Map.opens_on(),
                }));
                if let Some(next) = screen_next.as_deref_mut() {
                    next.set(crate::screen::Screen::Editor);
                }
            }
            // **Refused rather than half-entered.** `map_open::commit` sets both on the menu, so this
            // is the shape of a defect, not of a use — and an entry that installed a project without
            // its map is the one state the editor cannot be entered in.
            _ => {
                return Ok(json!({
                    "operation": p.operation,
                    "outcome": "refused",
                    "refusal": "map_open applied but the project or the map was not loaded, so the \
                                editor was not entered",
                }));
            }
        }
    } else if matches!(&applied, Ok(ops::Applied::Done { .. })) {
        if let Some(fresh) = loaded {
            commands.insert_resource(fresh);
        }
        if let Some(fresh) = opened {
            commands.insert_resource(fresh);
        }
    }
    carry_proposal(
        &p.operation,
        carried,
        proposal.as_deref_mut(),
        clock.as_deref_mut(),
    );
    // **The screen is redrawn when the write-back saved.** The watcher adopts a file whose
    // contents already match the open map and does nothing, so nothing else would tell the
    // screen; a piece the agent turned stayed where it was until the editor was reopened.
    if let (Some(due), Ok(ops::Applied::Done { outcome, .. })) = (due.as_mut(), &applied) {
        due.map_replaced |= outcome.saved;
    }
    // **An armed piece is the editor's brush (E-037)**: the answer names the piece, and the editor
    // holds it as a palette click would.
    if let (Ok(ops::Applied::Done { outcome, .. }), Some(state), Some(project)) =
        (&applied, state.as_deref_mut(), project.as_deref())
        && p.operation == "brush_arm"
    {
        crate::editor::apply_armed(state, project, outcome.after.as_ref());
    }
    if let (Ok(ops::Applied::Done { outcome, .. }), Some(armed)) =
        (&applied, composition_armed.as_deref_mut())
        && p.operation == "composition_arm"
    {
        crate::editor::apply_composition_armed(armed, outcome.after.as_ref());
    }
    // **An agent's door is crossed by the editor in the next frame (`door_open`)**, the same switching
    // the keys make. It is stored here and carried out by `editor::apply_pending_door`, because the
    // leaving question may need the author's answer first.
    if let (Ok(ops::Applied::Done { outcome, .. }), Some(state)) = (&applied, state.as_deref_mut())
        && p.operation == "door_open"
    {
        crate::editor::request_door(state, outcome.after.as_ref());
    }
    // **From a door, `map_open` asks for the Map door.** From the menu, it has already entered the
    // editor through `Chosen`, as Enter on the MAPS column does (E-078).
    if let (Ok(ops::Applied::Done { .. }), Some(state)) = (&applied, state.as_deref_mut())
        && p.operation == "map_open"
        && !on_menu
    {
        state.door_request = Some(crate::editor::DoorRequest {
            workspace: crate::workspace::Workspace::Map,
            tab: None,
        });
    }

    // **An agent's selection is the row a click would be (E-044).** The answer names the piece, and
    // the Meshes shelf holds it as a click holds it.
    if let (Ok(ops::Applied::Done { outcome, .. }), Some(import)) =
        (&applied, import.as_deref_mut())
        && p.operation == "piece_select"
    {
        crate::editor::apply_selected(import, outcome.after.as_ref());
        // **A selection an agent made is its hands', as the pointer it forwards is** (UX-44, #766): the right dock follows a
        // person's selection and never an agent's, so an agent cannot rearrange the shell.
        if let Some(hands) = gates.hands.as_mut() {
            hands.say_an_agent();
        }
    }
    // **An agent's removal leaves the shelf where a key's does (#129 slice 8)**: its mesh is a candidate
    // again, with the cursor on it.
    if let (Ok(ops::Applied::Done { outcome, .. }), Some(import), Some(project)) =
        (&applied, import.as_deref_mut(), project.as_deref())
        && p.operation == "piece_remove"
    {
        crate::tiles::follow_piece_removal(project, import, outcome.after.as_ref());
    }
    // **The agent's change joins the person's one undo history (B-019).** Logged here, so Cmd+Z
    // takes back the newest change whoever made it, not the newest the person made by hand. An
    // operation that changes no document (`Undo::None`, such as arming a piece) has nothing to take
    // back, so it stays out of the history.
    if let Ok(ops::Applied::Done {
        outcome,
        operation_id,
        ..
    }) = &applied
        && op.undo() != ops::Undo::None
    {
        join_history(
            op.writes_library(),
            state.as_deref_mut(),
            import.as_deref_mut(),
            operation_id,
            &outcome.summary,
        );
    }

    // **The person's receipt says what the agent did (B-020).** A refusal goes to the journal as a
    // problem: it is an alarm, and it must not overwrite the receipt.
    //
    // **Both receipts, because the person reads the one belonging to the door they are on (E-048).**
    // `EditorState::status` is the Map door's receipt; the kit door shows `ImportState::status`, and
    // the agent path wrote only the first — so with the kit door open, an agent's label change
    // reached the file, the live library and the chips, and said nothing in the row the author was
    // looking at. Measured on the running editor: the labels row read `agent set kind` and the words
    // `+crop -tile` appeared nowhere on screen.
    //
    // **A change on the map is named in the history's words** (AF-02, #358): the row the person can
    // walk back to reads `placed bed@1 · the Night Shift`, so the receipt says `the Night Shift placed
    // bed@1` rather than making them work out which actor the word `agent` means. The door's own
    // `agent: <operation>:` prefix stays, because that is the row a person reads after any agent call
    // and the kit door's receipt carries the same shape.
    let says = match &applied {
        Ok(ops::Applied::Done { outcome, .. }) => Ok(outcome.summary.clone()),
        Ok(ops::Applied::Refused(e)) | Err(e) => Err(e.problem()),
    };
    if let Some(state) = state.as_mut() {
        match &says {
            Ok(summary) => {
                let on_the_map = matches!(
                    &applied,
                    Ok(ops::Applied::Done { shown, .. })
                        if crate::follow::request_of(shown).is_some()
                );
                if on_the_map {
                    state.receipt_agent_change(
                        &p.operation,
                        &crate::follow::as_the_night_shift(summary),
                    );
                } else {
                    state.receipt_agent_change(&p.operation, summary);
                }
            }
            Err(why) => state.problem_agent_problem(&p.operation, why.clone()),
        }
    }
    if let Some(import) = import.as_mut() {
        match &says {
            Ok(summary) => import
                .status
                .note(format!("agent: {}: {summary}", p.operation)),
            Err(why) => import.status.raise(&format!("agent: {}: ", p.operation), why.clone()),
        }
    }
    match applied {
        Ok(ops::Applied::Done {
            outcome,
            operation_id,
            entry,
            shown,
        }) => {
            // **The editor follows the change** (AF-02, #358): the request is raised here, at the door
            // an agent comes through, and never inside `dispatch` — a person's key goes through the
            // same dispatch and must not move the camera under their hands.
            gates.follow(&p.operation, &shown, &outcome.summary, entry.seq);
            gates.turn_sees(&entry, &shown);
            // **A door the editor will ask about is not yet open (cycle 8, gap 4).** The outcome is a
            // stable word, `waiting`, and `waiting_on` names what it waits for, so nobody reads "applied"
            // as "the door is open" and a caller can branch on the word.
            let waiting = outcome
                .after
                .as_ref()
                .and_then(|after| after["waiting"].as_str())
                .filter(|_| p.operation == "door_open");
            Ok(json!({
                "operation": p.operation,
                "outcome": if waiting.is_some() { "waiting" } else { "applied" },
                "waiting_on": waiting,
                // **Where a person can see it** (AF-01, #357): the follow (#358) frames this, and an
                // agent reads the same words the editor acts on.
                "shown": shown,
                "summary": outcome.summary,
                "affected": outcome.affected,
                "saved": outcome.saved,
                // **The brief's "validators run after every mutation; their failures appear in the
                // tool result" (E-074).** `null` means the operation changes no document, or no map
                // is open. A finding is not a refusal — the change happened and `outcome` says so.
                "checks": checks,
                // **The id the agent cites and the human reverts by.** The brief asks for it on every
                // mutating tool, and an operation whose id nobody can name is an operation nobody can
                // present.
                "operation_id": operation_id,
                "log_entry": entry,
            }))
        }
        // **A refusal from the dispatch itself** (`Err`) — the plan refused, or the log could not be
        // written — is a refusal like any other, and it says why.
        Ok(ops::Applied::Refused(e)) | Err(e) => Ok(refused_answer(&p.operation, &e)),
    }
}

/// **Who a [`crate::ops::Standing`] names, in words an agent and a person both read** (#738, UX-07).
///
/// **One spelling**, because the card and the agent's state answer the same question: `a person`, `an agent`, or
/// `null` when the log recorded no source (a line written before the log recorded one).
pub(crate) fn standing_who(source: Option<Source>) -> Option<&'static str> {
    match source {
        Some(Source::Human) => Some("a person"),
        Some(Source::Agent) => Some("an agent"),
        None => None,
    }
}

/// **The answer to a refused operation** (UI-05): `refusal` is the sentence it always was, and
/// `problem` is the [`blueprint_model::problem::Problem`] the toast and the journal row were
/// printed from, with the `where`, `why` and `fix` the refusal has. An agent reads the same parts a
/// person sees.
pub(crate) fn refused_answer(operation: &str, refusal: &ops::Refusal) -> Value {
    json!({
        "operation": operation,
        "outcome": "refused",
        "refusal": refusal.0,
        "problem": refusal.problem().to_json(),
    })
}

/// **Take one logged change back, by its operation id, as a person's press on a journal row's Undo does** (UI-100, #442): the same core
/// `blueprint/operation_undo` runs for the id form with `dry_run: false`, called as the person (`person_undo`), so the inverse the change recorded is
/// dispatched as `Source::Human` (the line says `human`; the agent is not told it was heard; the agent's pause does not refuse the person), one line is
/// appended to the operation log, the map is put back and drawn again, the receipt is the person's and a refusal is raised as any other.
///
/// **The flag is not on the wire**: [`UndoParams`] is the raw door's schema and says only what an agent may send, so the person is a different system with
/// its own input, which the registered method does not reach.
pub(crate) fn undo_logged_change(world: &mut World, operation_id: &str) {
    if let Err(e) = world.run_system_cached_with(person_undo, operation_id.to_owned()) {
        error!("the journal's Undo could not run: {e}");
    }
}

/// **What taking a change back reads and writes**, one param so the agent's door and the person's press share one body.
#[derive(bevy::ecs::system::SystemParam)]
struct UndoWorld<'w, 's> {
    project: Option<ResMut<'w, crate::project::Project>>,
    open: Option<ResMut<'w, crate::project::OpenMap>>,
    due: Option<ResMut<'w, crate::watch::Due>>,
    state: Option<ResMut<'w, crate::editor::EditorState>>,
    import: Option<ResMut<'w, crate::tiles::ImportState>>,
    presenting: Option<Res<'w, crate::present::Presenting>>,
    gates: Gates<'w, 's>,
}

/// **`blueprint/operation_undo` — take one change back, by its id.**
///
/// **A front end and nothing more.** [`ops::undo`] resolves the line, dispatches its recorded
/// inverse through the registry and appends the new line; this builds the context from the
/// editor's own resources and puts the map back, exactly as `blueprint/operation_apply` does.
fn operation_undo(In(p): In<UndoParams>, world: UndoWorld) -> Result<Value, String> {
    undo_by_id(p, false, world)
}

/// **A person's press on a journal row's Undo**: the operation id of the step, taken back as the person. Not registered as a method, so no agent reaches it.
fn person_undo(In(operation_id): In<String>, world: UndoWorld) -> Result<Value, String> {
    undo_by_id(UndoParams { operation_id: Some(operation_id), turn: false, dry_run: false }, true, world)
}

/// **The one body of both**: `person` says who asked (see [`undo_logged_change`]).
fn undo_by_id(p: UndoParams, person: bool, world: UndoWorld) -> Result<Value, String> {
    let UndoWorld { mut project, mut open, mut due, mut state, mut import, presenting, mut gates } = world;
    // **A person's press on a journal row is not the agent calling**: the agent's activity is not told it was heard, and the agent's pause (UI-60)
    // does not refuse the person. The trust and row checks below are kept, and so is the path (`ops::undo`, the put-back, the history).
    if !person {
        gates.hear("operation_undo");
    }
    // **Taking a change back is a write too** (UI-60, #246): paused, it is refused like the change was.
    if !person && !p.dry_run && gates.pause.as_deref().is_some_and(|pause| pause.0) {
        let why = crate::night_shift::refusal("undo");
        gates.refuse();
        if let Some(state) = state.as_mut() {
            state.problem_agent_refusal("undo", &why);
        }
        return Ok(json!({
            "operation": "undo",
            "outcome": "refused",
            "refusal": why,
        }));
    }
    // **An agent's undo is a write too** (DL-01, #460): it can be the first of a turn.
    if !person && !p.dry_run {
        gates.turn_begins(project.as_deref().map(|record| record.root.as_path()));
    }
    // **`turn: true` takes back what was presented (E-084)**, newest first, so the agent's door and
    // the person's Cmd+Z take back the same amount. It is a loop over the id form rather than a
    // second undo mechanism: each step is the same `ops::undo(ctx, Some(id))` the id form makes, and
    // the log stays the only writer.
    if p.turn {
        let ids = presenting
            .as_ref()
            .and_then(|p| p.0.as_ref())
            .map(|p| p.operation_ids.clone());
        let Some(ids) = ids else {
            return Ok(json!({
                "operation": "undo",
                "outcome": "refused",
                "refusal": "nothing has been presented, so there is no turn to take back. \
                            Present a result first, or name one change with `operation_id`.",
            }));
        };
        if ids.is_empty() {
            return Ok(json!({
                "operation": "undo",
                "outcome": "refused",
                "refusal": "the presentation named no operations, so the turn changed nothing \
                            and there is nothing to take back.",
            }));
        }
        if p.dry_run {
            return Ok(json!({
                "operation": "undo",
                "outcome": "previewed",
                "turn": ids,
                "would_take_back": ids.len(),
            }));
        }
        // **Newest first**, because the log refuses a change while a newer one in the same scope is
        // still in effect — the same order Cmd+Z walks, and the reason `group_turn` reverses.
        let mut took_back = 0usize;
        let mut stopped: Option<String> = None;
        // **What the person's one redo must put back (E-076)**, in authoring order: the undo walked
        // newest-first, so its own lines are collected and reversed below.
        let mut redo_lines: Vec<(String, String)> = Vec::new();
        let mut took: Vec<String> = Vec::new();
        for id in ids.iter().rev() {
            let mut ctx = take(&project, &open);
            ctx.trust_file = gates.trust_file(state.as_deref().and_then(|s| s.trust.file.as_deref()));
            let undone = ops::undo_by(&mut ctx, Some(id), ops::route::AGENT_TURN);
            put_back(&mut project, &mut open, ctx);
            match undone {
                Ok((plan, ops::Applied::Done { outcome, operation_id, entry, shown })) => {
                    gates.turn_sees(&entry, &shown);
                    took_back += 1;
                    if let Some(due) = due.as_mut() {
                        due.map_replaced |= outcome.saved;
                    }
                    took.push(id.clone());
                    redo_lines.push((operation_id, undo_phrase(&plan)));
                    if let Some(state) = state.as_mut() {
                        state.receipt_agent_change("undo", &outcome.summary);
                    }
                }
                Ok((_, ops::Applied::Refused(e))) | Err(e) => {
                    stopped = Some(format!("stopped at `{id}`: {}", e.0));
                    break;
                }
            }
        }
        // **One group on the redo stack, in authoring order.** The loop above ran newest-first because
        // that is the order the log allows; `record_undone_turn` reverses it, so the person's redo
        // replays the turn the way it was written and cannot be refused for reaching a change while a
        // newer one is still in effect.
        redo_lines.reverse();
        if let Some(state) = state.as_mut() {
            // **Forget the changes that were taken back, not the lines that took them back.** Each
            // `plan.line.operation_id` above is the *undo's own* new id; forgetting that leaves the
            // turn's group holding all three children, so the stack still reads "placed crate@3 …,
            // +2 …" after the turn is gone and Cmd+Z would try to take back rows that are not there.
            // Measured: `took_back: 3` with `undo_depth: 1` and the group's own phrase still on the
            // receipt row.
            let undid: Vec<&str> = took.iter().map(String::as_str).collect();
            state.record_undone_turn(&undid, redo_lines);
        }
        return Ok(json!({
            "operation": "undo",
            "outcome": if took_back == 0 { "refused" } else { "applied" },
            "took_back": took_back,
            "stopped": stopped,
        }));
    }
    if p.dry_run {
        // **A preview reads the log and plans the inverse, and writes nothing.**
        let ctx = Ctx {
        view: None, trust_file: None, decisions: None,
            root: None,
            project: project.as_deref().cloned(),
            open: open.as_deref().cloned(),
            source: Source::Agent,
            session: crate::ops::session_id(),
            proposal: None,
        };
        let mut shown: Option<ops::Shown> = None;
        let resolved = ops::undo_target(&ctx, p.operation_id.as_deref()).and_then(|plan| {
            let op = ops::find(&plan.line.op).ok_or_else(|| {
                ops::Refusal::new(format!(
                    "`{}` is not an operation this editor knows.",
                    plan.line.op
                ))
            })?;
            op.plan(&ctx, &plan.inverse).map(|_| {
                // **An undo shows what its inverse's parameters show**: an inverse *is* its
                // operation's parameters, so there is no second answer to compute (AF-01, #357).
                shown = Some(op.shows(&ctx, &plan.inverse));
                plan
            })
        });
        let resolved = match rows_refusal(state.as_deref(), &ctx, p.operation_id.as_deref()) {
            Some(refusal) => Err(refusal),
            None => resolved,
        };
        return Ok(match resolved {
            Ok(plan) => json!({
                "operation": plan.line.op,
                "outcome": "previewed",
                "change": plan.change,
                "undoes": plan.line.operation_id,
                "shown": shown,
                "would_set": plan.inverse,
            }),
            Err(e) => refused_answer("undo", &e),
        });
    }
    let mut ctx = take(&project, &open);
    // **A person's press is the person's**: the line is written `human`, not `agent`.
    if person {
        ctx.source = Source::Human;
    }
    // An undo of a `style_edit` writes the person's store for the text it puts back, so it is told where the store is.
    ctx.trust_file = gates.trust_file(state.as_deref().and_then(|s| s.trust.file.as_deref()));
    // **A journal row's Undo is drawn on the one step that can be taken back** (`journal.undoable`,
    // `undo_target(ctx, None)`). A press naming any other step is a press on a drawing the log has moved
    // past — a change landed after the row was drawn — so it is refused rather than taking back a step
    // the person did not point at. This is a rule of *the control*, not a second declaration of ground:
    // Cmd+Z asks for the newest and a named undo by id is the agent's, and neither takes this path.
    let undone = if person {
        match ops::undo_target(&ctx, None) {
            Ok(plan) if p.operation_id.as_deref() == Some(plan.line.operation_id.as_str()) => ops::undo_by(
                &mut ctx,
                p.operation_id.as_deref(),
                ops::route::JOURNAL_ROW,
            ),
            Ok(plan) => Err(ops::Refusal::new(format!(
                "`{}` is not the step the list offers to take back any more: `{}` landed after the \
                 row was drawn. Press Undo on the newest step, or leave this one as it is.",
                p.operation_id.as_deref().unwrap_or("that step"),
                plan.line.operation_id
            ))),
            Err(e) => Err(e),
        }
    } else {
        match rows_refusal(state.as_deref(), &ctx, p.operation_id.as_deref()) {
            Some(refusal) => Err(refusal),
            None => ops::undo_by(&mut ctx, p.operation_id.as_deref(), ops::route::AGENT_BY_ID),
        }
    };
    // **The map goes back either way**, so a refused undo leaves the editor holding what it held.
    put_back(&mut project, &mut open, ctx);
    // **Redrawn for the same reason as `operation_apply`:** the watcher ignores the write-back.
    if let (Some(due), Ok((_, ops::Applied::Done { outcome, .. }))) = (due.as_mut(), &undone) {
        due.map_replaced |= outcome.saved;
    }
    // **The change this undo took back leaves the person's history too (B-019)**, so the next Cmd+Z
    // reaches the newest change still in effect instead of one the log no longer holds. A put-back is
    // the opposite: the change is in effect again, so it is the newest change and joins the history.
    //
    // **And an undo, not a put-back, leaves a redo (E-076).** A person's own Cmd+Z has always done
    // both — dropped the taken-back entry and stacked the undo's line for redo — while this door only
    // dropped, so an agent could take a turn away and the person's REDO row said "nothing to redo".
    if let Ok((plan, ops::Applied::Done { outcome, operation_id, .. })) = &undone {
        // **An agent's undo or redo of a removal moves the shelf as the removal did**, so a restored
        // piece is not also listed as a candidate.
        if plan.line.op == "piece_remove"
            && let (Some(import), Some(project)) = (import.as_mut(), project.as_deref())
        {
            crate::tiles::follow_piece_removal(project, import, outcome.after.as_ref());
        }
        if plan.restores {
            let writes = ops::find(&plan.line.op).is_some_and(|o| o.writes_library());
            join_history(
                writes,
                state.as_deref_mut(),
                import.as_deref_mut(),
                operation_id,
                &outcome.summary,
            );
        } else {
            // **The phrase names the change being put back**, which is what the person's own redo
            // entry says — `plan.change` is that line's id and `outcome.summary` names the undo, so
            // the wording comes from the line's own result rather than the undo's.
            let phrase = undo_phrase(plan);
            if let Some(state) = state.as_mut() {
                state.record_undone(&plan.line.operation_id, operation_id.clone(), phrase.clone());
            }
            if let Some(import) = import.as_mut() {
                import.forget_line(&plan.line.operation_id);
                import.push_step(
                    false,
                    crate::tiles::Step::Logged {
                        line: operation_id.clone(),
                        phrase,
                    },
                );
            }
        }
    }

    // **The person's receipt says what the agent undid (B-020)**, named `undo` — and, for a change
    // on the map, in the history's words (AF-02, #358), as the apply's receipt is.
    if let Some(state) = state.as_mut() {
        match &undone {
            Ok((_, ops::Applied::Done { outcome, .. })) if person => state.status.note(outcome.summary.clone()),
            Ok((_, ops::Applied::Refused(e))) | Err(e) if person => state.status.raise("", e.problem()),
            Ok((_, ops::Applied::Done { outcome, shown, .. })) => {
                if crate::follow::request_of(shown).is_some() {
                    state.receipt_agent_change(
                        "undo",
                        &crate::follow::as_the_night_shift(&outcome.summary),
                    );
                } else {
                    state.receipt_agent_change("undo", &outcome.summary);
                }
            }
            Ok((_, ops::Applied::Refused(e))) | Err(e) => {
                state.problem_agent_problem("undo", e.problem());
            }
        }
    }
    Ok(match undone {
        Ok((
            plan,
            ops::Applied::Done {
                outcome,
                operation_id,
                entry,
                shown,
            },
        )) => {
            // **The editor follows an undo too** (AF-02, #358): an undo of a removal is where the piece
            // stands again, and an undo of a placement is where it was — both are places the person
            // must be shown, from the same answer the apply's follow reads.
            // **Named by the operation the line was for**, not the word `undo`: a page the editor has
            // no view for is reported by name, and `undo` names nothing a person can find in the
            // operation list (review of #359, NIT).
            // **A person's press is not followed**: the camera is the agent's to move; a person who pressed Undo is already looking at the row.
            if !person {
                gates.follow(&entry.op, &shown, &outcome.summary, entry.seq);
                gates.turn_sees(&entry, &shown);
            }
            json!({
                "operation": entry.op,
                "outcome": "applied",
                // **Where the inverse's change is seen** (AF-01, #357), which for a put-back is where the
                // piece stands again.
                "shown": shown,
                // **The change taken back or put back**, by the id of the line that made it, and the
                // line whose inverse did it.
                "change": plan.change,
                "undoes": entry.undoes,
                "summary": outcome.summary,
                "saved": outcome.saved,
                "set": entry.params,
                // **The undo's own id**, which is what a redo names.
                "operation_id": operation_id,
                "log_entry": entry,
            })
        }
        Ok((_, ops::Applied::Refused(e))) | Err(e) => refused_answer("undo", &e),
    })
}

/// **An undo of a removal waits while a change recorded by place sits above it (gaps 1 and 4).** The
/// removal's undo reinserts or drops a row, or puts a stamp back at its index, and every change the
/// person made after it names its piece by that place. A placement removal's undo moves rows, so a
/// row-recorded change above it counts; a stamp removal's undo moves stamps, so an index-recorded
/// stamp change above it counts. Undoing it now would make that change point at the wrong thing later.
/// The person takes their later changes back first, and only then does the agent's undo go through.
/// The editor's own stack holds those changes, which the operation log does not, so this checks that
/// stack rather than the log.
fn rows_refusal(
    state: Option<&crate::editor::EditorState>,
    ctx: &Ctx,
    target: Option<&str>,
) -> Option<ops::Refusal> {
    let state = state?;
    let plan = ops::undo_target(ctx, target).ok()?;
    let id = &plan.line.operation_id;
    match plan.line.op.as_str() {
        "placement_remove" if state.row_recorded_above(id) => Some(ops::Refusal::new(format!(
            "Undoing `{id}` would move every piece after its row, and the person has changed the map since \
             with a change recorded by row number (a move, a turn, a lift, a tip, or a placement that replaced pieces). That \
             change would then point at the wrong piece. Have the person take their later changes back \
             (Cmd+Z) first, then undo `{id}`."
        ))),
        // **A move above it too** (#500): a drag is the registry's `placement_move` now, so the
        // stack sees a `Logged` entry rather than an `Undo::Moved`, and `row_recorded_above` cannot
        // name it. Same refusal, same reason — the put-back would reinsert rows and push the piece the
        // person moved along. Tested only where it can displace: `moved_under_a_put_back` in `ops.rs`
        // is the log's own half, and refuses a move that happened *after* the removal.
        "placement_remove" if state.move_recorded_above(id) => Some(ops::Refusal::new(format!(
            "Undoing `{id}` would put rows back where they were and push along a piece the person has \
             moved since. Have the person take their move back (Cmd+Z) first, then undo `{id}`."
        ))),
        "stamp_remove" if state.stamp_recorded_above(id) => Some(ops::Refusal::new(format!(
            "Undoing `{id}` would put a stamp back in its place and move every stamp after it, and the \
             person has changed the stamps since with a change recorded by place (a stamp taken off or \
             put back by Cmd+Z). That change would then point at the wrong stamp. Have the person take \
             their later changes back (Cmd+Z) first, then undo `{id}`."
        ))),
        _ => None,
    }
}

/// **`blueprint/oplog_read` — the log, as lines, or one thing's own history** (#712).
///
/// **Capped and paged, and it says how to narrow.** A log is append-only and a busy session makes
/// a long one, so the answer carries the next sequence number to ask from and a sentence saying
/// so — the brief's rule for a result that hits its cap.
///
/// **`object` is the other question, and it is answered from the footprint index.** A placement id, a
/// cell, a region or a project file names the lines whose footprint touches it, each with its source,
/// the note it was written under (#703) and that note's text — so "who moved this wall, and why" is one
/// call and not a page of parameters. The index is read once per log and per open map and kept until
/// either moves, so a history is a slice of a cached parse and not a second read of the file.
///
/// **A history is paged like the flat list**, because a region over a busy map is the whole log's worth
/// of lines: `since_seq` and `limit` mean the same thing here (counted in the filtered list), the answer
/// carries the same `next_seq` cursor and `how_to_narrow`, and `total` is how many matched.
///
/// **A placement id that no map row, no expansion and no line names is refused by name**, the way
/// `frame_view` refuses an id it cannot find: an empty list cannot be told from a real thing nothing
/// touched. The map's expansion counts — a stamp's member and a run's post are rows, and answer with the
/// lines naming them even when there are none. A cell, a region or a file names a place rather than a row,
/// so nothing can be checked about it and an empty answer is honest.
fn oplog_read(
    In(p): In<LogParams>,
    project: Option<ResMut<crate::project::Project>>,
    index: Option<ResMut<crate::oplog_index::FootprintIndex>>,
) -> Result<Value, String> {
    let Some(project) = project else {
        return Err("no project is open, so there is no log to read.".to_owned());
    };
    // **A named thing is its own history**, and the answer says which thing was asked about, so a
    // caller that passed the wrong id can see it answered about nothing rather than a short list.
    if let Some(object) = p.object.as_ref() {
        let asked = crate::oplog_index::Object::parse(object)
            .ok_or_else(|| format!("`object` is a placement id, a file path, a cell `[x, z]` or a region `[x0, z0, x1, z1]`, not {object}. Nothing was read."))?;
        let mut fresh;
        let own = match index {
            Some(i) => i.into_inner(),
            None => {
                fresh = crate::oplog_index::FootprintIndex::default();
                &mut fresh
            }
        };
        // **A placement is known when any of three places says so**, and refused only when none does
        // (#712's review, item 1). (1) The map's own hand-authored rows — a removed piece's history is
        // the reason a person asks about it, and its lines (the removal, the moves before it, the
        // put-back after) are still in the log, so the lines too are asked, at (3). (2) The map's
        // **expansion**: a stamp's members and a run's posts are rows only `Map::expanded` makes, and no
        // log line names them (`stamp_add` records the stamp alone), so an id of either kind is asked
        // about and answers with the lines that name it — possibly none, which is `total: 0` and not a
        // refusal. (3) Any line of the log. A place names no row, and an empty answer is honest for it.
        if let crate::oplog_index::Object::Placement(id) = &asked {
            let on_the_map = project
                .open_map_name
                .as_deref()
                .and_then(|name| std::fs::read_to_string(project.maps_dir.join(blueprint_model::naming::map_file_name(name))).ok())
                .and_then(|text| blueprint_model::map::Map::parse(&text).ok())
                .is_some_and(|map| map.placements.iter().any(|row| &row.id == id));
            if !on_the_map && !own.names_an_expanded_row(&project, id) && !own.names(&project, id).map_err(|r| r.0)? {
                return Ok(json!({
                    "object": object,
                    "outcome": "refused",
                    "refusal": format!("no piece `{id}` is on the open map, a stamp's member or a run's post there, or named by any line of the log, so it has no history. blueprint_state lists what is on the map. Nothing was read."),
                }));
            }
        }
        let entries = own.history_of(&project, &asked).map_err(|r| r.0)?;
        // **The notes read once**, not once per line: a hundred-line history is one file's text.
        let notes = crate::oplog_index::notes_of(&project);
        let total = entries.len() as u64;
        let from = (p.since_seq as usize).min(entries.len());
        let take = p.limit.clamp(1, 200);
        let end = (from + take).min(entries.len());
        let lines: Vec<Value> = entries[from..end].iter().map(|e| crate::oplog_index::line_with_note(e, &notes)).collect();
        let next = (end < entries.len()).then_some(end as u64);
        return Ok(json!({
            "object": object,
            "entries": lines,
            "total": total,
            "next_seq": next,
            "how_to_narrow": next.map(|n| format!("pass since_seq={n} to read the rest")),
        }));
    }
    let path = ops::oplog_path(&project);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let total = lines.len() as u64;
    let from = (p.since_seq as usize).min(lines.len());
    let take = p.limit.clamp(1, 200);
    let end = (from + take).min(lines.len());
    let entries: Vec<Value> = lines[from..end]
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect();
    let next = if end < lines.len() {
        Some(end as u64)
    } else {
        None
    };
    Ok(json!({
        "entries": entries,
        "total": total,
        "next_seq": next,
        "how_to_narrow": next.map(|n| format!("pass since_seq={n} to read the rest")),
    }))
}

/// **The target of `blueprint/frame_view`, as the caller writes it.** A bare word names a target (`"map"`
/// or `"selection"`); an object names placements or a rectangle.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum FrameTargetParam {
    Named(String),
    Placements(PlacementsParam),
    Rect(RectParam),
}

/// `{"placements": [ids]}` — the ids as the map lists them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementsParam {
    pub placements: Vec<String>,
}

/// `{"rect": [x0, z0, x1, z1]}` — in map metres.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectParam {
    pub rect: [f32; 4],
}

/// **The parameters of `blueprint/volume_report`** (#473). `deny_unknown_fields`, so a typo is a
/// refusal: a `at` misspelled would answer "no point asked" and read as a working call.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct VolumeReportParams {
    /// **The map to report on**; absent is the open map.
    pub map: Option<String>,
    /// **The points to answer "is this floor air?" for**, each `[x, y, z]` in map metres. Empty answers
    /// none, which is the whole report less the `at` list.
    pub at: Vec<[f32; 3]>,
}

/// **`blueprint/volume_report` — what a map's carve list actually made** (#473).
///
/// **A read, and it changes nothing**: no file is written, the map is not marked dirty and no line
/// joins the operation log, so there is nothing to undo and nothing in the person's history. The
/// answer is [`VolumeReport`]'s own fields, from the same function a test measures.
///
/// **The questions it answers have no other door.** `blueprint_preview_operation` previews one edit
/// against the map, and every defect the issue names exists only in the *sequence*, so a preview can
/// never show one: a carve that removes an `Add` made earlier, a room sealed off from the rest, and a
/// point a person calls "the floor" that is in fact rock.
fn volume_report(In(p): In<VolumeReportParams>, loaded: Loaded) -> Result<Value, String> {
    let Loaded { project, open, .. } = loaded;
    let (Some(project), Some(open)) = (project.as_ref(), open.as_ref()) else {
        return Err("no map is open, so there is no volume to report on.".to_owned());
    };
    // **The one reader of a volume's name, shared with `volume_edit`**: a report that resolved the map
    // its own way could read a different file from the one a `volume_edit` writes — and a name that is
    // not a map name is refused here, by the same guard the edit path runs, rather than read from a
    // path outside `volume/` and answered as an empty list.
    let (volume, name) = match &p.map {
        Some(name) => (
            crate::ops_volume::volume_named(project, name).map_err(|e| e.problem().line())?,
            name.clone(),
        ),
        None => (crate::ops_volume::volume_of(project, open), open.map.name.clone()),
    };
    // **The ground the map is carved into is that map's own**, by the same derivation whichever map it
    // is: a named map's edits measured against the open map's heightfield would answer about terrain
    // the named map does not sit on. A map with no terrain file is open space — its own entries are
    // all that make solid, which is the truth for a map built of `Add`s.
    let field = match &p.map {
        Some(name) => crate::ops_terrain::ground_named(project, name),
        None => crate::ops_terrain::ground_of(project, open),
    };
    let ground: Box<dyn blueprint_model::volume_report::Ground> = match &field {
        Some(f) => Box::new(blueprint_model::volume_report::OverGround(f)),
        None => Box::new(blueprint_model::volume_report::EmptySpace),
    };
    // **A report's work is bounded**: the void's flood fill runs in this update, so a carve list whose
    // reach is over `MAX_VOID_CELLS` is refused naming the limit rather than holding the frame.
    let report = volume.unwrap_or_default().report_within_budget(ground.as_ref(), &p.at)?;
    let mut answer = serde_json::to_value(&report).map_err(|e| format!("the report could not be written: {e}"))?;
    // **Which map it answered for**: the report's fields say what the list made, and this says whose
    // list it was, so a caller that named no map knows which one it got.
    answer["map"] = Value::String(name);
    Ok(answer)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameParams {
    pub target: FrameTargetParam,
}

/// **The parameters of `blueprint/run_command`.** `deny_unknown_fields`, so a typo is a refusal.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunCommandParams {
    /// The command's id, `<category>.<verb>` (`edit.undo`), as the command registry names it.
    pub id: String,
}

/// **The parameters of `blueprint/surface_hide`** (#472). `deny_unknown_fields`, so a typo is a refusal:
/// a `hide` that misspelled a surface and hid nothing would read as a working call.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceHideParams {
    /// **The surfaces to hide**: any of [`crate::outliner::HIDABLE`]. An empty list draws them all.
    #[serde(default)]
    pub hide: Vec<String>,
    /// **Whether the list is the whole set.** `true` (the default) replaces what was hidden, so a still can
    /// be taken of exactly what it names and the next call of nothing; `false` adds to it.
    #[serde(default = "one_true")]
    pub replace: bool,
}

fn one_true() -> bool {
    true
}

/// **The parameters of `blueprint/section_cut`** (#472). `deny_unknown_fields`, so a typo is a refusal: a
/// `cut_m` misnamed would leave the camera's near plane alone and read as a working call.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionCutParams {
    /// **Where the plane stands**, in metres from the camera along its view: everything nearer than this is
    /// cut away. `None` restores the camera's own near distance, which is how a caller puts the view back.
    #[serde(default)]
    pub cut_m: Option<f32>,
}

/// **`blueprint/section_cut` — a plane that removes what stands between the camera and an interior** (#472).
///
/// **Why a plane, when `surface_hide` already cuts.** `hide: ["terrain"]` culls the solid's front faces, and
/// with the mesher's outward winding that keeps the interior's **near** surface — the vault and the far walls
/// — and discards the floor, which is *behind* the vault along every ray from above. No cull mode reaches a
/// floor: culling nothing draws the hill's own outer skin, which is nearer still. A floor from outside needs
/// geometry *removed*, and the amount to remove is a property of the room (where its near wall stands), not of
/// the camera — which is why the caller states it here rather than the editor guessing it.
///
/// **It writes the Map camera's own orthographic `near`**, one number on one component: no mesh is rebuilt, no
/// material is copied and nothing is despawned, so a cut costs a frame's projection and no upload. The camera's
/// own range is remembered by [`crate::view::SectionCut`] and `cut_m: null` puts it back, which is what a still
/// does after its picture.
///
/// **A view, not map data**, for `surface_hide`'s reason: no file is written, the map is not marked dirty and no
/// operation log line is made.
fn section_cut(
    In(p): In<SectionCutParams>,
    mut cut: Option<ResMut<crate::view::SectionCut>>,
    mut leases: Option<ResMut<crate::view_lease::ViewLeases>>,
) -> Result<Value, String> {
    let Some(cut) = cut.as_deref_mut() else {
        return Err("the editor has no Map camera to cut, so nothing was changed.".to_owned());
    };
    match p.cut_m {
        None => {
            let was = cut.metres();
            cut.clear();
            // **A view change in either direction is a lease** (UX-13, #742): an agent that puts the
            // camera's own range back has moved the view as much as one that places a plane, and the
            // person can be owed either back.
            if let Some(leases) = leases.as_deref_mut() {
                leases.record_cut(was, None);
            }
            Ok(json!({"cut_m": null, "was": was}))
        }
        Some(metres) => {
            if !metres.is_finite() || metres <= 0.0 {
                return Err(format!(
                    "`{metres}` is not a distance the plane can stand at: `cut_m` is metres from the camera \
                     along its view and must be above zero. Nothing was changed."
                ));
            }
            let was = cut.metres();
            cut.set(metres);
            if let Some(leases) = leases.as_deref_mut() {
                leases.record_cut(was, Some(metres));
            }
            Ok(json!({"cut_m": metres, "was": was}))
        }
    }
}

/// **`blueprint/surface_hide` — hide the map's own surfaces, so a carved interior can be seen** (#472).
/// **`blueprint/surface_hide` — hide the map's own surfaces, so a carved interior can be seen** (#472).
///
/// **A view, not map data.** The surfaces stay in their files, `blueprint_state.map.dirty` is untouched and
/// **no operation log line is written**, so there is nothing to undo and nothing in the person's history
/// that is not a change to their project. That is the whole point of it being this door and not an
/// operation: an operation would be a line in the log for moving a camera, and this is the same kind of
/// thing as `blueprint_frame_view`.
///
/// **The answer names what is hidden now**, so a caller reads back the view rather than trusting its own
/// parameters; and it names `drawn_now`, so a caller that forgot to unhide is not left wondering why its
/// next still is empty.
fn surface_hide(
    In(p): In<SurfaceHideParams>,
    mut eyes: Option<ResMut<crate::outliner::Eyes>>,
    mut leases: Option<ResMut<crate::view_lease::ViewLeases>>,
) -> Result<Value, String> {
    let wrong: Vec<&str> = p.hide.iter().map(String::as_str).filter(|s| !crate::outliner::HIDABLE.contains(s)).collect();
    if let Some(bad) = wrong.first() {
        return Err(format!(
            "`{bad}` is not a surface this editor draws. Say one of {}. Nothing was changed.",
            crate::outliner::HIDABLE.join(", ")
        ));
    }
    let Some(eyes) = eyes.as_deref_mut() else {
        return Err("the editor has no eye for its own surfaces, so nothing was hidden.".to_owned());
    };
    // **What stood before**, so a caller that only meant to hide something for one picture (a still, a
    // decide check) puts the view back with the same call rather than guessing what it was.
    let was = eyes.hidden_surfaces();
    // **And what stood for each surface this call moves**, taken before the write and kept whether a
    // `replace` shows everything first or a list adds to it: the lease is what the person's one press
    // gives back, and it is the state before *this* call rather than a value read off the answer.
    let before: std::collections::BTreeMap<String, bool> =
        crate::outliner::HIDABLE.iter().map(|s| ((*s).to_owned(), eyes.surface_hidden(s))).collect();
    if p.replace {
        for surface in crate::outliner::HIDABLE {
            eyes.set_surface(surface, false);
        }
    }
    let mut hid = Vec::new();
    for surface in &p.hide {
        if eyes.set_surface(surface, true) {
            hid.push(surface.clone());
        }
    }
    // **An agent's view change is a lease the person can end with one press** (UX-13, #742): the map's
    // own surfaces are the view `surface_hide` moves, and a surface the person changed since stops
    // being leased in `view_lease::prune_the_leases` rather than here.
    if let Some(leases) = leases.as_deref_mut() {
        let after: std::collections::BTreeMap<String, bool> =
            crate::outliner::HIDABLE.iter().map(|s| ((*s).to_owned(), eyes.surface_hidden(s))).collect();
        leases.record_surfaces(&before, &after);
    }
    let hidden = eyes.hidden_surfaces();
    Ok(json!({
        "hidden": hidden,
        // **What the still will show**, which is the list less what was hidden: a caller that hid
        // everything is told so rather than left with a blank picture and no sentence.
        "drawn": crate::outliner::HIDABLE.iter().copied().filter(|s| !eyes.surface_hidden(s)).collect::<Vec<_>>(),
        "hid_now": hid,
        "replace": p.replace,
        // **What was hidden before this call**, so `{"hide": <was>}` puts it back.
        "was": was,
    }))
}

/// **`blueprint/run_command` — run a registered control by id** (UI-90, #256; both vocabularies, #668).
///
/// **The agent's one door onto the editor's controls.** [`crate::commands::registered`] resolves an id
/// against both registries — a census verb (`edit.undo`) or a fixed chord (`shell.zen`,
/// `terminal.collapse`) — so one id names one control whichever registry owns it, and the door cannot
/// disagree with the key.
///
/// **The keys are pressed and the editor's own dispatcher answers**, which is [`crate::command_run`]'s
/// reason for a key and not a call: a command's chord goes down through [`crate::command_run::Chords`]
/// as a person's would, and a chord id's keys are that chord's own. There is **no second dispatch**:
/// a `Fixed` is a key sequence and nothing here knows what `shell.zen` does.
///
/// **It runs nothing the key would refuse.** A command that is not enabled now is refused with the
/// registry's own reason ([`crate::commands::Command::enabled`]) and nothing is pressed. A chord has no
/// such rule — it is read by its own system, before the census — so a chord id is pressed and the
/// registry's own reading of the held chord decides, exactly as a person's press would.
///
/// **`ran` means the keys are queued, not that the verb finished**; the change lands in the next frame
/// or two and the caller reads it from `blueprint/state`. An unknown id is refused and names the ids
/// nearest to it, across both registries.
fn run_command(
    In(p): In<RunCommandParams>,
    screen: Option<Res<State<crate::screen::Screen>>>,
    live: Option<Res<crate::keys::Live>>,
    chords: Option<ResMut<crate::command_run::Chords>>,
    settings: Option<Res<bevy_gooey::BindingSettings>>,
    state: Option<ResMut<crate::editor::EditorState>>,
    project: Option<Res<crate::project::Project>>,
) -> Result<Value, String> {
    fn refused(id: &str, why: impl Into<String>) -> Value {
        json!({"outcome": "refused", "id": id, "why": why.into()})
    }
    let Some(registered) = crate::commands::registered(&p.id) else {
        let ids = crate::commands::registered_ids();
        let mut near: Vec<(usize, &str)> = ids
            .iter()
            .map(|id| (blueprint_model::vocab::edit_distance(id, &p.id), *id))
            .collect();
        near.sort();
        let mut did_you_mean: Vec<&str> = near.into_iter().take(3).map(|(_, id)| id).collect();
        // **An id that is a part of another names it too**: `undo` finds `edit.undo` and `tiles.undo`.
        let parts: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|id| !p.id.is_empty() && id.contains(p.id.as_str()) && !did_you_mean.contains(id))
            .take(5)
            .collect();
        did_you_mean.extend(parts);
        return Ok(json!({
            "outcome": "refused",
            "id": p.id,
            "why": format!(
                "`{}` is not a control id; ids are `<category>.<verb>` (`edit.undo`) or a chord's own \
                 (`shell.zen`, `terminal.collapse`)",
                p.id
            ),
            "did_you_mean": did_you_mean,
        }));
    };
    if screen.as_deref().is_some_and(|s| *s.get() != crate::screen::Screen::Editor) {
        return Ok(refused(registered.id(), "The launcher is open; commands run in the workbench"));
    }
    let (Some(live), Some(mut chords)) = (live, chords) else {
        return Ok(refused(registered.id(), "The editor is not ready for keys yet"));
    };
    // **The receipt spells the chord the way the host does** (#553): the same `BindingSettings::chord`
    // the badge and the keymap row read, so an agent's receipt and a person's screen name one key one way.
    let spelling = settings.as_deref().cloned().unwrap_or_else(crate::ui::editor_binding_settings);
    let shortcut = match registered {
        crate::commands::Registered::Command(command) => {
            if let Err(why) = command.enabled(*live) {
                return Ok(refused(command.id, why));
            }
            // **`edit.undo` is the person's Cmd+Z, and an agent does not press a person's change back unasked** (#744, UX-10):
            // when the newest entry on the person's stack is not the agent's, the press waits for a yes to an `undo_ask`, the
            // same answer `blueprint_undo_operation` by id reads. Measured before the fence: the agent's `edit.undo` took the
            // person's own move, exactly as the chord does.
            if command.id == "edit.undo"
                && let Some(why) = state.as_deref().and_then(|s| crate::undo_ask::edit_undo_hold(s, project.as_deref()))
            {
                return Ok(refused(command.id, why));
            }
            // **An agent's chord is an agent's** (DL-02, #470): the frame it goes down in is labelled so,
            // and an answer it produces is no verdict of the person's.
            chords.queue_from(&command, *live, Source::Agent);
            spelling.chord(command.shortcut_in(*live))
        }
        // **A chord has no stance to be refused by**: its own system reads the key before the census, so
        // the press is the answer, as a person's would be.
        crate::commands::Registered::Chord(named) => {
            chords.queue_fixed(named.fixed, Source::Agent);
            spelling.chord(crate::chords::chord(named.fixed))
        }
    };
    if let Some(mut state) = state {
        state.status.note(format!("an agent ran {}", registered.title()));
    }
    Ok(json!({"outcome": "ran", "id": registered.id(), "title": registered.title(), "shortcut": shortcut}))
}

/// **`blueprint/frame_view` — frame the Map camera on a box.**
///
/// **Camera state only.** It moves the view, not the map: it is not an operation, it is not in the
/// registry or the operation log, and it is not undoable. It resolves and applies through
/// [`crate::editor::resolve_frame`] and [`crate::editor::apply_frame`], the one place a frame is computed.
///
/// **The person sees why the view moved**: a framed call leaves a receipt naming what was framed and
/// that an agent asked, so a camera that jumps under the author's eyes is never unexplained.
///
/// **A refusal moves nothing.** Every name is resolved before the camera is touched.
///
/// **And while the person's hands are on the view, the frame is held rather than moved** (UX-30, #751).
/// Lehmann et al. 2026 (10.1145/3772318.3790648) measured agent-initiated work as accepted far less often
/// than the person's own and reported as overwhelming; Fairy Cursor's participants asked for the closest
/// published form of the wait — an agent that *"only follows when the primary cursor pauses"*. The wait
/// is [`crate::follow::FOLLOW_IDLE_S`], the editor's own one answer to *"is the person using the view"*, so
/// an agent's frame and a follow cannot disagree about it. **This verb alone waits**: `camera_pan` and
/// `camera_turn` are not gated, because gating a shared verb changes its meaning for its owner.
#[allow(clippy::too_many_arguments)]
fn frame_view(
    In(p): In<FrameParams>,
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    lock: Option<Res<crate::editor::TargetLock>>,
    rig: Option<ResMut<crate::view::Rig>>,
    cameras: Query<&Camera, With<crate::view::MainCamera>>,
    state: Option<ResMut<crate::editor::EditorState>>,
    mut following: Option<ResMut<crate::follow::Following>>,
    keys_live: Option<Res<crate::keys::Live>>,
    time: Res<bevy::time::Time<bevy::time::Real>>,
    cover: Option<Res<crate::dock_float::RoomCover>>,
) -> Result<Value, String> {
    fn refused(why: impl Into<String>) -> Value {
        json!({"outcome": "refused", "why": why.into()})
    }
    let cover = cover.as_deref().copied().unwrap_or_default();
    let (Some(project), Some(open), Some(mut rig)) = (project, open, rig) else {
        return Ok(refused("no map is open, so there is nothing to frame"));
    };
    let target = match p.target {
        FrameTargetParam::Named(name) => match name.as_str() {
            "map" => crate::editor::FrameTarget::Map,
            "selection" => crate::editor::FrameTarget::Selection,
            other => {
                return Ok(refused(format!(
                    "`{other}` is not a frame target: say \"map\", \"selection\", {{\"placements\": [ids]}} or {{\"rect\": [x0, z0, x1, z1]}}"
                )));
            }
        },
        FrameTargetParam::Placements(list) => {
            crate::editor::FrameTarget::Placements(list.placements)
        }
        FrameTargetParam::Rect(r) => crate::editor::FrameTarget::Rect(r.rect),
    };
    let locked = lock
        .as_deref()
        .and_then(|l| l.placement_id().map(str::to_owned));
    let framing = match crate::editor::resolve_frame(&target, &project, &open, locked.as_deref()) {
        Ok(framing) => framing,
        Err(why) => return Ok(refused(why)),
    };
    let Some(aspect) = cameras.single().ok().and_then(crate::editor::aspect_of) else {
        return Ok(refused(
            "the Map camera has no viewport yet, so there is nothing to frame against",
        ));
    };
    // **The person's hands decide whether the camera may move now** (UX-30, #751).
    //
    // **`in_a_field` does not wait**: a text field, a filter, the journal or a terminal has the keys, so
    // no gesture is on the art and there is nothing to yank the view out from under. Only a hand on the
    // view itself holds a frame, which is what keeps the wait narrow rather than a general caution.
    if let Some(following) = following.as_deref_mut()
        && matches!(following.hands(keys_live.as_deref()), crate::follow::Hands::OnTheView)
    {
        let now = time.elapsed_secs_f64();
        let what = framing.what.clone();
        let size = (framing.size.x, framing.size.z);
        following.hold_the_frame(framing, now);
        if let Some(mut state) = state {
            state.status.note(format!(
                "an agent asked to frame {what}; the view waits for the person's hands",
            ));
        }
        return Ok(json!({
            "outcome": "deferred",
            "what": what,
            "attention": {"hands": crate::follow::Hands::OnTheView.as_str()},
            "deferred": {
                "what": what,
                "wait_s": f64::from(crate::follow::FOLLOW_IDLE_S),
                "because": "the person is using the view; the frame lands once their hands are still",
                "size_m": [size.0, size.1],
            },
        }));
    }
    let (focus, height) = crate::editor::apply_frame(&mut rig, &framing, aspect, &open, crate::view::FRAME_MARGIN, cover);
    if let Some(mut state) = state {
        state.status.note(format!(
            "an agent framed {} ({:.0} x {:.0} m)",
            framing.what, framing.size.x, framing.size.z,
        ));
    }
    Ok(json!({
        "outcome": "framed",
        "what": framing.what,
        "focus": [focus.x, focus.y, focus.z],
        "height_m": height,
        "deferred": Value::Null,
    }))
}

/// **Register the agent's commands.
///
/// **Under the `debugger` feature**, because the transport is what carries them and a build
/// without it has no way to reach them.
pub struct OpsBridgePlugin;

impl Plugin for OpsBridgePlugin {
    fn build(&self, app: &mut App) {
        use bevy_debugger_bevy::{DebugCommandInfo, DebugCommandsAppExt};

        if !app.is_plugin_added::<bevy::diagnostic::FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default());
        }
        if !app.is_plugin_added::<crate::command_run::CommandRunPlugin>() {
            app.add_plugins(crate::command_run::CommandRunPlugin);
        }
        // **One footprint index per process**, so two questions about one log rebuild it once (#712).
        app.init_resource::<crate::oplog_index::FootprintIndex>();

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/pointer",
                "Where the cursor is, and how far down the input chain it has got: what \
                 `view::Pointer` decided, what `bevy_picking` was given, and whether the layout says \
                 the pointer is over the interface. Three passes could not see this, which is why a \
                 live drag that did nothing could not be diagnosed.",
            )
            .example(json!({})),
            pointer,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/jobs_stop",
                "Ask a background job to stop: the same request the status band's popover makes. \
                 key is the job's own name (`thumbs` is the palette's thumbnail bake; \
                 blueprint_state.jobs.items names them). The producer stops at its next seam, so the \
                 answer is `asked` rather than `stopped` — read blueprint_state.jobs to see it go. \
                 Refuses, and stops nothing, on a key that is not running, naming what is.",
            )
            .example(json!({"key": "thumbs"})),
            jobs_stop,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/project_root",
                "Which project the editor has open, and which map. A read.",
            )
            .example(json!({})),
            project_root,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/ui_style_inspect",
                "Why the editor's own chrome looks the way it does at a point: the topmost node with a style \
                 class there, its classes and laid-out size, each style sheet rule that matches it in cascade \
                 order (selector, layer, file, line, specificity, what it sets) and what they add up to. The \
                 style inspector's answer (Cmd+Alt+I). Refused, saying why, where no classed node is. And the \
                 art under the node's words (`art`): the picture behind the text block, read with the node \
                 hidden for a few frames, as luminance at the 1st and 99th percentile, the mean, a texture \
                 figure and a verdict (legible, strained or lost) for the chip's plate and ink over the worse of \
                 the two. The picture is late: the first call answers `art.state: reading` with a `job`, and \
                 the same call with that `job` answers it once `art.state` is `done`. A read, apart from the \
                 node's few hidden frames.",
            )
            .params("x, y: surface pixels; omit both for the pointer's own point. art: false for the style alone. job: the art.job of an earlier call, alone.")
            .example(json!({"x": 40.0, "y": 120.0})),
            ui_style_inspect,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/agent_guide",
                "The person's and the open project's layers of an agent's guide, in that order, and \
                 what was refused: layers [{source, path, text}], problems [{what, where, why, fix}]. \
                 The MCP server puts its shipped layer first and reads no file itself. Both files are \
                 read on each call, so an edit is picked up at once. A missing file is an absent \
                 layer; one that cannot be read, is not UTF-8 or is over GUIDE_MAX_BYTES is left out \
                 and named. A read.",
            )
            .example(json!({})),
            agent_guide,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/style",
                "The style of one place as an agent should read it: the game's files, then the region's, \
                 the level's and the area's that holds `at`, each place's style.md and the file for \
                 `topic`, the most specific place last. Each file arrives under a heading naming its \
                 path. A file the person has not allowed is one line, never its text, and the question \
                 is raised in the editor. Also the pictures the served text cites, with captions, and \
                 the ones left out with the reason. A request that names nothing real is refused. A read.",
            )
            .params("map: a map of the project; at: [x, z] in map metres, needs map; topic: a topic the game states.")
            .example(json!({"map": "harbour", "at": [-10.0, 0.0], "topic": "dialogue"})),
            style,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/agent_hello",
                "An MCP server started by Dark Factory's terminal says its agent connected: token from \
                 DARK_FACTORY_AGENT_TOKEN, the client's name and version, and how many tools it offers. The \
                 terminal's self-test card shows it.",
            )
            .example(json!({"token": "1a2b", "client": {"name": "omp", "version": "18.16.0"}, "tools": 22})),
            agent_hello,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/relaunch_editor",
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
                "blueprint/agent_setup",
                "The MCP config a person's agent is handed, with a fresh token: the command, its arguments \
                 (`--project` and any `server_args`, such as `--hide-tools`), and the environment. This is \
                 what the terminal's agent tab writes, so a harness a benchmark launches is connected the \
                 way a person's is. Refused when this editor cannot hand an agent its tools: no setup, no \
                 remote protocol, or no server binary beside this one.",
            )
            .params("server_args: extra arguments for the MCP server, e.g. [\"--hide-tools\", \"a,b\"]")
            .example(json!({"server_args": ["--hide-tools", "blueprint_frame_view"]})),
            agent_setup,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/self_test_result",
                "The results of blueprint_self_test, for the self-test card of the terminal tab whose token \
                 they carry.",
            )
            .example(json!({"token": "1a2b", "checks": [{"name": "state", "ok": true, "detail": "the editor is on launcher"}]})),
            self_test_result,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/agent_session",
                "The omp extension Dark Factory's terminal started says which session its agent is in (or null once \
                 it left the session), with the tab's token, so the editor can resume that session the next time \
                 it opens the project.",
            )
            .example(json!({"token": "1a2b", "session": "01a1bb82-fdc4-7343-83c6-b6dce13deffa"})),
            agent_session,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/project_open",
                "Open a project folder from any screen, the Projects home included, optionally on a named \
                 map. The folder is checked first and a folder that is not a project is refused; the open \
                 itself runs at the end of this frame, so read blueprint/state afterwards to see it.",
            )
            .example(json!({"root": "/path/to/project", "map": "town"})),
            project_open,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/state",
                "What the editor is holding right now: the open map and its bounds, how many \
                 pieces it has, what is armed, what is selected, which workspace and panel are open, and \
                 what the editor last said, and which placements are pinned and why. rects holds the \
                 viewport and the window in logical px, art_share (the viewport's area over the \
                 window's, what the status band's Art control shows) and art_share_net (that area less \
                 the union of every chip drawn out of the flow over the viewport, clipped to it). shell says which shell the editor is in: scope (work, bands or look), \
                 left_hidden, folded (what the scope folded), drawn (the overlays a person can see over the art) \
                 and fixed_chrome_px (the window's height less the viewport's). A read. \
                 The screen, the workspace and the panel are three different answers and each is said \
                 once: screen is what is on screen (launcher, loading, project or editor); ui.workspace \
                 is which workspace is open, or null before one is; ui.panels are the panels that \
                 workspace shows; and mode is which panel of it is showing, or null before one is.",
            )
            .example(json!({})),
            editor_state,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/pieces",
                "The library's pieces, a page at a time: each row's id, the mesh it is drawn \
                 with, its kinds, effects and looks, and its label provenance (who labelled each \
                 axis, the record's model, date and confidence). Filters combine: with_mesh, \
                 unlabelled, by_model, confidence (high, medium or low), id_contains. pieces_from \
                 is the page to read, counted in the filtered list; total is the true filtered \
                 count and pieces_next says where the next page starts. A read.",
            )
            .params("pieces_from: the first piece to name in the filtered list (default 0). with_mesh: true to leave out pieces with no mesh (default false). unlabelled: true to keep only pieces no one has labelled (default false). by_model: true to keep pieces with an axis a model or an agent wrote and no person confirmed (default false). confidence: high, medium or low, keeps only that label confidence (default none). id_contains: keeps pieces whose id contains this text (default none).")
            .example(json!({"by_model": true, "confidence": "low"})),
            editor_pieces,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/capture_sequence_start",
                "Begin a capture sequence: the editor takes the frames, so frame 0 is the state \
                 before the operation and the operation is applied after it. Returns the run's id; \
                 poll blueprint/capture_sequence_status with it.",
            )
            .params("label: a snake_case name for the sequence. out_dir: the absolute directory the \
                     frames are written to. seconds: how long the sequence runs. fps: 4 by default; any \
                     whole rate from 2 to 20 a second, and a higher rate costs frame time while recording. operation: an optional operation to apply once frame 0 is \
                     in.")
            .example(json!({
                "label": "fill_preview",
                "out_dir": "/tmp/seq",
                "seconds": 2.0,
                "fps": 4,
            })),
            capture_sequence_start,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/capture_sequence_status",
                "What a capture sequence is doing: running, done, or failed, and the frames it \
                 wrote. A read.",
            )
            .params("id: the run's id, as blueprint/capture_sequence_start returned it.")
            .example(json!({"id": 1})),
            capture_sequence_status,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/stage_panel",
                "Put the shell on one panel, so a capture starts on it: the launcher, the loader, the \
                 settings screen, or a dock panel by the id the shell registers it under. The one \
                 arrangement a storyboard and an agent share; it refuses a name the shell has not \
                 got, and a workbench panel asked for from another screen, saying what is available.",
            )
            // **The catalog's own names**, so this text cannot list a panel the command refuses (it said `status`,
            // which is registered and deliberately unstaged) and a panel added to the catalog appears here.
            .params(format!(
                "panel: one of {}. A name that is not here is refused with this list.",
                crate::stage_panels::names()
            ))
            .example(json!({"panel": "settings"})),
            stage_panel,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/stage_panels",
                "Every panel a capture can be staged on, and the screen the editor is on now. A read.",
            )
            .example(json!({})),
            staged_panels,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/operation_list",
                "The operation index: each operation's name, one sentence of what it does and how it is \
                 undone, with no parameters. `query` searches them best first, `operation` answers for one \
                 with its parameters and an example, and `kind` filters to the family that fits what a note \
                 points at (placement, cell, region or style_area). Read this before calling \
                 `blueprint/operation_apply`.",
            )
            .params(
                "query: words to search for, best match first. operation: one operation's exact name, for its \
                 parameters and one example call. kind: placement, cell, region or style_area, the family that \
                 fits what was pointed at. Ask with one of the three, or query with kind.",
            )
            .example(json!({"kind": "placement"})),
            operation_list,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/operation_preview",
                "What an operation would change, and nothing changed. The map, the file and the log \
                 are all left alone. Use this to check a proposal before applying it.",
            )
            .params("operation: the operation's name, as `blueprint/operation_list` gives it. \
                     parameters: the operation's own parameters, as its schema describes them.")
            .example(json!({
                "operation": "map_set_settings",
                "parameters": {"bounds": [64.0, 8.0, 64.0]}
            })),
            operation_preview,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/operation_apply",
                "Run one operation and record it in the operation log. `dry_run` is false by \
                 default for a small edit and true for one that changes the map's shape; set it \
                 explicitly. A refusal changes nothing.",
            )
            .params(
                "operation: the operation's name. parameters: the operation's own parameters. \
                     dry_run: true previews and writes nothing; false applies.",
            )
            .example(json!({
                "operation": "map_set_settings",
                "parameters": {"bounds": [64.0, 8.0, 64.0]},
                "dry_run": true
            })),
            operation_apply,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/operation_undo",
                "Take one change back by its operation id: the editor dispatches the inverse the \
                 change recorded and appends a new log line naming the line it undoes. Refuses \
                 when a newer change to the same ground exists, naming every one. Previews unless \
                 dry_run is false.",
            )
            .params(
                "operation_id: the id to take back; omitted means the newest change not yet \
                     taken back. dry_run: true (the default) previews and changes nothing.",
            )
            .example(json!({"operation_id": "0003-ab12", "dry_run": false})),
            operation_undo,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/oplog_read",
                "The operation log, newest last, as parsed entries. Every operation writes one \
                 line, from a person or an agent, and undo is a new line rather than a deletion.",
            )
            .params(
                "since_seq: read from this sequence number on; 0 is the beginning. limit: how \
                     many entries at most, 1 to 200.",
            )
            .example(json!({"since_seq": 0, "limit": 50})),
            oplog_read,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/frame_view",
                "Frame the Map camera on the whole map, on the locked placement, on named placements, or \
                 on a rectangle in map space. Moves only the camera: the map does not change, and the \
                 change is not logged or undoable. A refusal moves nothing.",
            )
            .params(
                "target: \"map\"; \"selection\" (the locked placement, refused when nothing is locked); \
                     {\"placements\": [ids]}; or {\"rect\": [x0, z0, x1, z1]} in map metres.",
            )
            .example(json!({"target": {"rect": [200.0, 100.0, 400.0, 300.0]}})),
            frame_view,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/run_command",
                "Run a registered editor command by id, as its key would: `edit.undo` undoes exactly \
                 as Cmd+Z does. Refused, with the registry's reason, when the command is not enabled \
                 now (the stance, the tab or a text field refuses it); an unknown id names the nearest \
                 ids. `ran` means the key is queued: read blueprint/state for the result.",
            )
            .params("id: the command's id, `<category>.<verb>`, such as `edit.undo` or `edit.redo`.")
            .example(json!({"id": "edit.undo"})),
            run_command,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/present",
                "Put a result in front of the person: a title, what was made, what they asked for, \
                 what you decided on your own, and the operations it covers. The editor asks them \
                 Keep or Undo all, and their answer comes back in blueprint/state's \
                 presentation.answer. This returns at once and changes no map data. Parameters: \
                 title and summary (required); specified and inferred (strings); check, up to \
                 three {what, placements}; operation_ids, the operations it covers.",
            )
            .example(json!({
                "title": "courtyard",
                "summary": "A 12 x 4 x 12 m courtyard with two exits, floor filled and walls placed.",
                "specified": ["a courtyard", "two exits"],
                "inferred": ["12 x 4 x 12 m"],
                "check": [{"what": "the east exit is clear", "placements": []}],
                "operation_ids": [],
            })),
            editor_present,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/decide_report",
                "An MCP server tells the editor about a blueprint_decide call it just answered, so the editor — the one writer \
                 of the turn ledger — can keep it with the agent turn that is open: the questions, the answers, the model, where \
                 it ran and how long it took. Not a tool an agent calls itself. Answers whether it was recorded; nothing is \
                 recorded with collection off or when no turn is open.",
            )
            .params("A JSON object: the call's params, its answer or error, model, endpoint and latency_ms.")
            .example(json!({
                "params": {"check": "floating"},
                "answer": {"check": "floating", "finding": {"check": "floating", "p_yes": 0.02, "threshold": 0.7, "found": false}},
                "model": "clef-flash",
                "endpoint": "http://127.0.0.1:8093/v1/systemone",
                "latency_ms": 412,
            })),
            editor_decide_report,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/wish",
                "The one tool that would most have helped with the task just handed back: the \
                 hand-back it follows, what the task was, what cost steps, the tool and a call to \
                 it. Queued in the editor and read from blueprint/state's wishes; one wish per \
                 hand-back, refused at the door and never trimmed.",
            )
            .params(
                "after: {\"presentation\": \"present-1\"} or {\"note\": \"n3\"}; task, what the \
                     task was; hardship, what cost steps; tool; example_call. Each field's limit is \
                     the one this tool's schema states.",
            )
            .example(json!({
                "after": {"presentation": "present-1"},
                "task": "a wall along the courtyard's east side",
                "hardship": "three calls to blueprint_state to find the wall's piece id",
                "tool": "blueprint_find_piece: searches the library by label and answers the ids.",
                "example_call": "blueprint_find_piece({\"label\": \"wall\"})",
            })),
            editor_wish,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/lesson",
                "One line for the project's guide, learned from the task just handed back: the \
                 hand-back it follows, the lesson and why. Queued in the editor and read from \
                 blueprint/state's lessons; a person keeps or discards it in the AGENT block, and \
                 only Keep writes the line. One lesson per hand-back, refused at the door and \
                 never trimmed; a project with no guide is refused with the reason.",
            )
            .params(
                "after: {\"presentation\": \"present-1\"} or {\"note\": \"n3\"}; lesson, one line \
                     under the limit its schema states; why, also one line, under its own.",
            )
            .example(json!({
                "after": {"presentation": "present-1"},
                "lesson": "Measure the walls before placing a door: a door placed blind overlapped one.",
                "why": "the overlap was found by rendering, three calls after the placement",
            })),
            editor_lesson,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/style_propose",
                "A change to a game or region style page, which an agent may not write itself: the page, \
                 small edits (`find` exactly once, `replace`) and why. Queued in the editor as a row in the \
                 AGENT block, shown as the change to the page; a person keeps or discards it, and only \
                 Keep writes. Returns at once; read blueprint/state's style_proposals for what became of it. \
                 A page the person has not allowed, a `find` that is not exactly once and a result over the \
                 style limits are refused with the reason.",
            )
            .params("path: a style page, e.g. design/style.md; edits: [{find, replace}]; why: one sentence.")
            .example(json!({
                "path": "design/style.md",
                "edits": [{"find": "Warm light.", "replace": "Warm light, and long shadows at dusk."}],
                "why": "the harbour's dusk reads cold without it",
            })),
            editor_style_propose,
        );
        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/surface_hide",
                "Hide the map's own surfaces so a carved interior can be seen: a map whose rooms are \
                 volume_edit carves draws the rock they are cut into, so every still from outside is the \
                 hill's skin. Name the surfaces to hide -- terrain, volume, water -- and the still from \
                 the same camera shows the carved void instead. A view, not map data: no file is \
                 written, the map is not marked dirty, and no operation log line is made, so there is \
                 nothing to undo. The answer names what is hidden now and what a still would still draw.",
            )
            .params("hide: any of terrain, volume, water (an empty list draws them all); replace: true (the default) replaces what was hidden, false adds to it.")
            .example(json!({"hide": ["terrain"]})),
            surface_hide,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/section_cut",
                "Place a section plane that removes everything nearer the camera than cut_m metres, so a \
                 room's floor can be seen from outside. hide: [\"terrain\"] alone draws the interior's \
                 NEAR surface -- the vault and the far walls -- because front-face culling keeps the faces \
                 pointing away from the camera, and the floor is behind the vault along every ray from \
                 above. A plane removes geometry instead of choosing faces, and how much to remove is where \
                 the room's near wall stands, which the caller knows because it framed the room. It writes \
                 the Map camera's orthographic near distance: no mesh is rebuilt. A view, not map data: no \
                 file written, the map not marked dirty, no operation log line. cut_m null puts the camera's \
                 own range back, which is what a still does after its picture.",
            )
            .params("cut_m: metres from the camera along its view, above zero, or null to put the camera's own near back.")
            .example(json!({"cut_m": 31.0})),
            section_cut,
        );

        app.add_debug_command(
            DebugCommandInfo::new(
                "blueprint/volume_report",
                "What a map's carve list actually made -- the question a carve raises and nothing else \
                 answers: does this Add still exist after the carves that follow it, is this room sealed, \
                 is this point air. Returns every entry (index, kind, mode, world bounds), \
                 carves_that_cut_a_later_solid (an Add a later Carve cuts through, with how deep it \
                 reaches), components (the void split into connected regions, a sealed room one list of \
                 one), isolated (carves reaching no region at all) and, for each point in `at`, the \
                 ordered entries containing it and whether the result is solid. A crown vault is an \
                 isolated component of one and is not an error. A read: no file written, map not dirty, \
                 no operation log line.",
            )
            .params("map: the map to report on (absent is the open map); at: points as [[x, y, z]] in map metres to answer \"is this floor air?\" for.")
            .example(json!({"at": [[40.0, 6.5, 31.9], [40.0, 19.0, 40.0]]})),
            volume_report,
        );
    }
}

/// **`blueprint/present`** — put a result in front of the person.
///
/// **It returns at once**, because an MCP call that blocked on a person would deadlock with the
/// editor's own frame. The answer is read from `blueprint/state`, which is the only channel an agent
/// has for what happened after its call returned.
#[allow(clippy::too_many_arguments)]
fn editor_present(
    In(p): In<crate::present::PresentParams>,
    project: Option<Res<crate::project::Project>>,
    mut confirm: Option<ResMut<crate::confirm::Confirm>>,
    mut presenting: Option<ResMut<crate::present::Presenting>>,
    mut handbacks: Option<ResMut<crate::present::HandBacks>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    // Not `Gates`: this system holds the confirm modal mutably, and `Gates` reads it.
    activity: Option<ResMut<crate::night_shift::AgentActivity>>,
    time: Option<Res<Time<Real>>>,
    // **The AGENT block, when it is open and the person has asked for it, is where the hand-back is answered.**
    block: Query<Option<&bevy::ui::ComputedNode>, With<crate::night_shift::NightShift>>,
    here: Option<Res<crate::night_shift::HandBackHere>>,
    // **A question held for the person's gesture to end** (NS-08, #720): the one slot a second `blueprint/present`
    // is refused against while it waits.
    held_back: Option<ResMut<crate::present::HeldHandBack>>,
    // **The hand-back's first place to check is a follow** (AF-02, #358): one camera, one ease, one
    // switching. A presentation that framed through a mechanism of its own would fight the follow for
    // the camera the moment an agent placed something and then handed back.
    mut following: Option<ResMut<crate::follow::Following>>,
    served: Option<Res<crate::style_followed::StyleServed>>,
    // **The turn ledger** (DL-01, #460) and who is talking, so the hand-back's record names the agent.
    mut ledger: Option<ResMut<crate::turn_ledger::TurnLedger>>,
    client: Option<Res<crate::present::AgentClient>>,
) -> Result<Value, String> {
    if let (Some(mut activity), Some(time)) = (activity, time) {
        activity.hear("present", time.elapsed_secs_f64());
    }
    let Some(confirm) = confirm.as_mut() else {
        return Err("this editor has no confirm modal, so nothing can be asked".to_owned());
    };
    // **One slot for a question the person has not been asked yet**, and an editor without it could not hold one:
    // refused here rather than asking mid-gesture or dropping the hand-back (NS-08, #720).
    let Some(mut held_back) = held_back else {
        return Err("this editor holds no hand-back, so a question cannot wait for the person".to_owned());
    };
    if confirm.is_open() {
        return Err("another question is on screen — answer it first".to_owned());
    }
    if presenting.as_ref().and_then(|slot| slot.0.as_ref()).is_some_and(|prev| prev.inline && prev.answer.is_none()) {
        return Err("another hand-back is waiting in the AGENT block — answer it first".to_owned());
    }
    // **One at a time** (NS-08, #720): a held question is a question asked, one the agent will find in
    // `blueprint_state` as `held: true`, so a second `blueprint/present` is refused with the sentence the
    // inline-wait refusal uses rather than replacing it.
    if held_back.0.is_some() {
        return Err("another hand-back is waiting in the AGENT block — answer it first".to_owned());
    }
    if p.title.trim().is_empty() {
        return Err("a presentation needs a title".to_owned());
    }
    if p.check.len() > crate::present::MAX_CHECKS {
        return Err(format!(
            "at most {} places to check — pick the ones most worth a look",
            crate::present::MAX_CHECKS
        ));
    }
    // **Every operation id has to be in the log**, because Undo all walks them and an id the log does
    // not hold would make the walk stop on something that never happened.
    //
    // **The log is read through `ops::read_entries`**, the same parse `blueprint/oplog_read` makes one
    // screen over — two parses would be two answers to "is this id real".
    let log = project
        .as_ref()
        .map(|p| ops::read_entries(&ops::oplog_path(p)))
        .unwrap_or_default();
    for id in &p.operation_ids {
        if !log.iter().any(|e| &e.operation_id == id) {
            return Err(format!("`{id}` is not in the operation log"));
        }
    }
    // **The card's Steps are the plan the turn worked through** (UX-08, #739): the agent's own steps, in its own
    // words, read off the turn's last `plan_set` and the ones before it — and under each, the operations that ran
    // while the agent had marked that step. The history opens the same rows, so the two surfaces cannot disagree
    // about what the turn did, and the operation rows are the log's own sentences, which is the level the log
    // answers for.
    let turn = crate::turn_steps::turn_from_log(&p.title, &p.summary, &p.operation_ids, &log);
    let mut card_steps: Vec<crate::present::StepLines> = turn
        .steps
        .iter()
        .enumerate()
        .map(|(i, step)| crate::present::StepLines {
            step: step.label(),
            lines: turn.lines_of(i).map(crate::turn_steps::TurnLine::label).collect(),
        })
        .collect();
    // **An operation the plan named no step for is under a row that says so**, as the history draws it.
    let without: Vec<String> = turn.lines_without_a_step().map(crate::turn_steps::TurnLine::label).collect();
    if !without.is_empty() {
        card_steps.push(crate::present::StepLines { step: crate::turn_steps::NO_STEP.to_owned(), lines: without });
    }
    // **The turn is given to the history here, and taken by `group_turn`** (UX-08, #739): the entries it groups are
    // the stack's, and so are the person's own edits that fell between them, so the record is kept on the state
    // the grouping happens on rather than passed in and back out.
    if let Some(state) = state.as_deref_mut() {
        state.set_turn(turn);
    }
    // **A change a person took back is named as one** (#738, UX-07): an agent resuming after a Cmd+Z must not read
    // its rewound work as done, and the person must not be told a change is there to check when it is gone.
    // `crate::ops::standing` is the one rule for whether a change is in effect, so this asks it rather than
    // deciding again; a step row keeps the agent's word, and an operation that no longer stands says so on its own
    // row in the history (`.taken back`), which is the level the log answers for.
    let cited: Vec<&str> = p.operation_ids.iter().map(String::as_str).collect();
    let taken_back: Vec<crate::ops::Standing> =
        crate::ops::standing(&log, &cited).into_iter().filter(|s| !s.stands).collect();
    // **Who took each back, and through which route**, in the caller's order, for the answer and the card.
    // **How many of the cited changes still stand**, which is what `blueprint_present` has always answered and what
    // #738's test pins: an agent reads it to know what of its turn a person kept.
    let undone: std::collections::HashSet<&str> = taken_back.iter().map(|s| s.id.as_str()).collect();
    let standing_steps: usize = p
        .operation_ids
        .iter()
        .filter(|id| !undone.contains(id.as_str()))
        .count();
    let taken_back_json: Vec<Value> = taken_back
        .iter()
        .map(|s| {
            json!({
                "id": s.id,
                "by": standing_who(s.by),
                "route": s.route,
            })
        })
        .collect();
    // **A cited style line must be one the agent was served, and still says it** (SG-09, #408): refused with the entry and the reason, before anything is asked.
    let followed = match (p.followed.is_empty(), project.as_deref()) {
        (true, _) => Vec::new(),
        (false, Some(record)) => {
            let empty = crate::style_followed::StyleServed::default();
            crate::style_followed::check(served.as_deref().unwrap_or(&empty), &record.root, &p.followed)?
        }
        (false, None) => return Err("no project is open, so there are no served style lines to cite".to_owned()),
    };
    // **A replacement is listed as one** (#443): the pieces the covered operations took out, read from the log's own answers.
    let replaced = crate::present::replacements(&log, &p.operation_ids);
    let body = crate::present::body_with_followed(&p, &card_steps, &replaced, &followed, &taken_back_json);
    // **With the AGENT block open and "Answer hand-backs here" on, the question is asked there**, beside the rest of what the
    // agent did; otherwise in the modal, as it always was. A block closed on a waiting question hands it to the modal.
    //
    // **And only when that block is laid out at a size a person can read** (NS-08, #720): a folded ancestor — Zen mode, a
    // collapsed dock — leaves it 0 x 0, and a question in an unlaid-out block is a question nobody sees. That case takes the
    // modal, with the hold below.
    let inline = here.is_some_and(|here| here.0) && crate::present::block_is_laid_out(&block);
    // **The question waits for the person's gesture to end** (NS-08, #720). Iqbal and Bailey (2006,
    // 10.1145/1124772.1124882) measured an interruption at a random moment as up to 30% longer to resume with up to twice the
    // errors; Horvitz (1999, 10.1145/302979.303030) names the rule taken here. `Following::busy` is this editor's one answer to
    // "is the person using the view", so the release is [`crate::present::ask_a_held_hand_back`], on the first frame it is false.
    let held = following.as_ref().is_some_and(|following| following.busy());
    // **The first place to check is framed before the question goes up**, as a follow (AF-02, #358):
    // one camera, one ease, one switching, so a hand-back and a follow cannot fight over it. The ids
    // are the ones the person will read under the camera, so the ring lasts as it does for a change.
    if let (Some(first), Some(following)) = (p.check.first(), following.as_mut())
        && !first.placements.is_empty()
    {
        // **A hand-back is not a change of its own**, so it is the unnamed form: the chip says the
        // Night Shift changed something and names the first place to check (AF-04, #360).
        following.request(crate::follow::FollowRequest {
            target: crate::editor::FrameTarget::Placements(first.placements.clone()),
            ids: first.placements.clone(),
        });
    }
    let Some(presenting) = presenting.as_mut() else {
        return Err("this editor has no presentation slot".to_owned());
    };
    let Some(record) = project.as_deref() else {
        return Err("no project is open, so this editor cannot record a hand-back".to_owned());
    };
    // **The hand-back is kept for the session**, not only while the question is up: a wish made
    // after the person has answered, or after a later hand-back replaced this one, still cites it.
    //
    // **And numbered by the session's own counter**, never by the number on the question standing on
    // screen: `Presenting` is a door's state and is reset when the door changes, so a number read off
    // it restarts at `present-1` on the next door — and two different hand-backs would share an id,
    // which the one-wish rule would then read as one hand-back (review M4).
    // **A hand-back with no record is a hand-back no wish can cite**, and it is refused here rather
    // than numbered `present-0`: an id nothing recorded is an id the agent would spend its one wish
    // on and be told never happened, which is a worse answer than "this editor keeps no record".
    let Some(handbacks) = handbacks.as_mut() else {
        return Err("this editor keeps no hand-back record, so a wish could not cite this result"
            .to_owned());
    };
    let id = handbacks.ask(&record.root, p.title.clone(), p.specified.clone(), p.operation_ids.clone());
    // **The turn is handed back to the ledger** (DL-01, #460), which finishes the record once the view has settled.
    if let Some(ledger) = ledger.as_mut() {
        ledger.hand_back(crate::turn_ledger::HandBackInput {
            kind: crate::present::HandBackKind::Presentation,
            id: &id,
            title: &p.title,
            summary: &p.summary,
            specified: &p.specified,
            inferred: &p.inferred,
            check: p.check.iter().map(|item| item.what.clone()).collect(),
            check_placements: p.check.iter().map(|item| item.placements.clone()).collect(),
            note: None,
            // **A presentation is not a note's claim**: there is nothing it declared in advance.
            declared: &[],
            listed: &p.operation_ids,
            log: &log,
            root: &record.root,
            agent: crate::turn_ledger::agent_of(client.as_deref()),
        });
    }
    presenting.0 = Some(crate::present::Presented {
        id: id.clone(),
        title: p.title.clone(),
        operation_ids: p.operation_ids.clone(),
        answer: None,
        summary: p.summary.clone(),
        specified: p.specified.clone(),
        inferred: p.inferred.clone(),
        check: p.check.iter().map(|item| item.what.clone()).collect(),
        body: body.clone(),
        // **Not asked yet, so nowhere shows it** (NS-08, #720): the block's card is drawn from this flag, and a
        // held question is a question nobody has been asked. [`crate::present::ask_a_held_hand_back`] turns it on.
        inline: inline && !held,
        held,
        followed,
        replaced,
        taken_back: taken_back_json.clone(),
    });
    // **The question is asked now, or held for the person's gesture to end** (NS-08, #720). Held, nothing on
    // screen asks and `blueprint_state` says `held: true`; [`crate::present::ask_a_held_hand_back`] asks it on the
    // first frame the person is not working the view.
    held_back.0 = held.then(|| crate::present::HeldAsk {
        id: id.clone(),
        title: p.title.clone(),
        body: body.clone(),
        undo: crate::present::undo_label(p.operation_ids.len()),
        inline,
    });
    if !held && !inline {
        confirm.ask(
            crate::confirm::Asked::Presentation,
            p.title.clone(),
            // **Yes is the destructive answer**, so `Enter` answers nothing and the button says how much
            // it takes back: a turn's worth of changes must not be discarded by a label that reads "Yes".
            body.clone(),
            crate::present::undo_label(p.operation_ids.len()),
            "Keep",
        );
    }
    // **The turn is one undo step from here on (E-071).** Done at presentation rather than at the
    // answer, so Cmd+Z during the conversation takes the turn back — a person who does not want the
    // result does not have to find the confirmation first, and `Undo all` and Cmd+Z then take back
    // the same amount.
    let grouped = state
        .as_mut()
        .map(|state| state.group_turn(&p.operation_ids))
        .unwrap_or(0);
    Ok(json!({
        "presentation": id,
        "steps": standing_steps,
        // **The ids the caller cited that no longer stand** (#738, UX-07): each with who took it back and through
        // which control, so an agent that presented, or one that resumes and presents again, reads which of its
        // own changes are gone rather than inferring it from a changed `undo_next`.
        "taken_back": taken_back_json,
        // **Whether the question waits for the person's gesture to end** (NS-08, #720): `true` means nobody has
        // been asked yet, so the agent waits rather than presenting again.
        "held": held,
        // **How many of the turn's entries became one.** `0` means nothing was grouped — a turn of
        // one operation, or ids the stack no longer holds — and the answer says so rather than
        // claiming a single step it did not make.
        "grouped": grouped,
    }))
}

/// **`blueprint/decide_report` — an MCP server tells the editor about a `blueprint_decide` call** (DL-01, #460).
///
/// The editor is the one writer of the turn ledger, and several MCP servers can run at once, so none of them writes it: each reports its decisions
/// here and the editor files them under the turn that is open.
fn editor_decide_report(In(report): In<Value>, ledger: Option<ResMut<crate::turn_ledger::TurnLedger>>) -> Result<Value, String> {
    if !report.is_object() {
        return Err("a decision report is a JSON object: the call's params, its answer or error, model, endpoint and latency_ms".to_owned());
    }
    // **A report is bounded** (review of #460): one that is too large is refused, not trimmed, so a server cannot grow the ledger without limit.
    let size = report.to_string().len();
    if size > crate::turn_ledger::MAX_DECISION_BYTES {
        return Err(format!("a decision report is {size} bytes, over the {} the ledger keeps", crate::turn_ledger::MAX_DECISION_BYTES));
    }
    let Some(mut ledger) = ledger else {
        return Ok(json!({"recorded": false, "why": "this editor keeps no turn ledger"}));
    };
    if ledger.decision_reported(report) {
        Ok(json!({"recorded": true}))
    } else {
        Ok(json!({"recorded": false, "why": "collection is off, no agent turn is open, or the turn already holds its limit of decisions, so the decision belongs to no record"}))
    }
}

/// **`blueprint/wish` — the one tool that would have helped** (#353).
///
/// **Refused at the door, never trimmed.** An empty field or one past its limit is a refusal naming
/// the field, and the address is measured here too: an issue address GitHub would not take is
/// refused while the agent is still there to shorten what it wrote.
///
/// **The editor writes the context**, from what it already knows: the hand-back's title (or the
/// note's text), the operations the task applied, the editor's version, and the client's name and
/// version. **It never writes the project's path or its files.**
#[allow(clippy::too_many_arguments)]
fn editor_wish(
    In(p): In<WishParams>,
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    handbacks: Option<Res<crate::present::HandBacks>>,
    mut wishes: Option<ResMut<crate::present::Wishes>>,
    client: Option<Res<crate::present::AgentClient>>,
    mut activity: Option<ResMut<crate::night_shift::AgentActivity>>,
    time: Option<Res<Time<Real>>>,
) -> Result<Value, String> {
    if let (Some(activity), Some(time)) = (activity.as_mut(), time) {
        activity.hear("wish", time.elapsed_secs_f64());
    }
    let Some(wishes) = wishes.as_mut() else {
        return Err("this editor keeps no wish queue, so a wish would be lost".to_owned());
    };
    // **The fields first**, so an agent that sent a paragraph where a sentence belongs is told that
    // rather than that its hand-back is unknown.
    let mut wish = blueprint_model::wish::Wish {
        after: p.after.recorded_id(),
        task: p.task,
        hardship: p.hardship,
        tool: p.tool,
        example_call: p.example_call,
        ..blueprint_model::wish::Wish::default()
    };
    wish.validate()?;
    // **The hand-back has to be one this session watched.** The editor holds the record; the MCP
    // server holds none, so it cannot know the rule.
    //
    // **A note is cited by its map as well as its id**: a note's id is unique on its own map and
    // nowhere else, so `n3` on this map and `n3` on another are two different hand-backs. The
    // presentation's id needs no such care: the session numbers those.
    let Some(project) = project.as_deref() else {
        return Err("no project is open, so there is no hand-back record to cite".to_owned());
    };
    let root = project.root.as_path();
    let (kind, cited) = match &p.after {
        AfterRef::Presentation(id) => (
            crate::present::HandBackKind::Presentation,
            handbacks.as_ref().and_then(|h| h.cited(crate::present::HandBackKind::Presentation, id, root, None).cloned()),
        ),
        // **A note is on a map, and the map is the file its key carries** — not its name, which two
        // projects both have. With no map open there is no note to look for.
        AfterRef::Note(id) => {
            let map = open.as_deref().map(|open| open.map_path.as_path());
            (
                crate::present::HandBackKind::Note,
                handbacks
                    .as_ref()
                    .and_then(|h| h.cited(crate::present::HandBackKind::Note, id, root, map).cloned()),
            )
        }
    };
    let Some(cited) = cited else {
        // **An id this project handed back before, in another project, says so**: the refusal names
        // the project as what is wrong, because the id is real and the reason is not "never".
        if let AfterRef::Presentation(id) | AfterRef::Note(id) = &p.after
            && handbacks.as_ref().is_some_and(|h| h.elsewhere(kind, id, root).is_some())
        {
            return Err(format!(
                "`{id}` was handed back in another project. A wish cites a hand-back of the project \
                 it is about, whose operations and map it names."
            ));
        }
        return Err(match &p.after {
            AfterRef::Presentation(id) => format!(
                "`{id}` was never handed back in this editor session. A presentation hands \
                 back, and a wish cites the one it follows."
            ),
            AfterRef::Note(id) => format!(
                "`{id}` is not a note this editor session handed back. A note resolved in an \
                 earlier session, or on another map, is not a hand-back anyone watched here, and \
                 a wish cites the hand-back it follows."
            ),
        });
    };
    // **One wish per hand-back**, asked with the record's own key — which no door change can make
    // ambiguous — while the answer names the id the agent wrote.
    if wishes.has_wish_for(&cited.key) {
        return Err(format!(
            "`{}` already has a wish, and a hand-back carries one. Read the queued ones in \
             blueprint_state.wishes.",
            wish.after
        ));
    }
    let (title, operation_ids) = (cited.title.clone(), cited.operation_ids.clone());
    // **The context, in the editor's words.** The operations are named from the log's own lines, so
    // a wish says what the turn applied rather than what the agent called it.
    let log = ops::read_entries(&ops::oplog_path(project));
    let applied: Vec<String> = operation_ids
        .iter()
        .filter_map(|id| log.iter().find(|entry| &entry.operation_id == id))
        .map(|entry| entry.op.clone())
        .collect();
    let mut context = format!("Hand-back: {title}\n");
    if !applied.is_empty() {
        context.push_str(&format!("Operations: {}\n", applied.join(", ")));
    }
    context.push_str(&format!("Editor: {}\n", env!("CARGO_PKG_VERSION")));
    if let Some(client) = client.as_deref().and_then(|c| c.0.as_ref()) {
        context.push_str(&format!("Client: {} {}\n", client.name, client.version));
    }
    wish.context = context.trim_end().to_owned();
    // **The address is built now**, so one GitHub would not take is refused while the agent is
    // still here, and not when a person presses a button on a wish that can never be filed.
    let url = wish.issue_url()?;
    let id = wishes.take(wish, cited.key.clone(), url);
    Ok(json!({
        "id": id,
        // **The context the editor added**, so the agent can see what was recorded about its turn
        // without retyping any of it.
        "context": wishes.queued.last().map(|q| q.wish.context.clone()).unwrap_or_default(),
        "after": p.after.recorded_id(),
        "state": "waiting",
        "queued": wishes.queued.len(),
    }))
}

/// **`blueprint/lesson` — one line for the project's guide, learned from the task** (AG-06, #351).
///
/// **Refused at the door, never trimmed**: an empty field, one past its limit, or a newline is a
/// refusal naming the field and the limit. **The call writes nothing.** It queues the proposal where a
/// person reads it and answers Keep or Discard; only Keep appends the line to the guide, which is why
/// an agent cannot instruct itself.
///
/// **One lesson per hand-back**, asked with the record's own key — the same rule the wishes keep, and
/// for the same reason: a hand-back carries one reflection.
#[allow(clippy::too_many_arguments)]
fn editor_lesson(
    In(p): In<LessonParams>,
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    handbacks: Option<Res<crate::present::HandBacks>>,
    mut lessons: Option<ResMut<crate::present::Lessons>>,
    client: Option<Res<crate::present::AgentClient>>,
    mut activity: Option<ResMut<crate::night_shift::AgentActivity>>,
    time: Option<Res<Time<Real>>>,
) -> Result<Value, String> {
    if let (Some(activity), Some(time)) = (activity.as_mut(), time) {
        activity.hear("lesson", time.elapsed_secs_f64());
    }
    let Some(lessons) = lessons.as_mut() else {
        return Err("this editor keeps no lesson queue, so a lesson would be lost".to_owned());
    };
    // **The fields first**, so an agent that sent a paragraph is told that rather than that its
    // hand-back is unknown.
    let mut lesson = blueprint_model::lesson::Lesson {
        after: p.after.recorded_id(),
        lesson: p.lesson,
        why: p.why,
        ..blueprint_model::lesson::Lesson::default()
    };
    lesson.validate()?;
    let Some(project) = project.as_deref() else {
        return Err("no project is open, so there is no hand-back record to cite and no guide to keep a lesson in".to_owned());
    };
    let root = project.root.as_path();
    let (kind, cited) = match &p.after {
        AfterRef::Presentation(id) => (
            crate::present::HandBackKind::Presentation,
            handbacks.as_ref().and_then(|h| h.cited(crate::present::HandBackKind::Presentation, id, root, None).cloned()),
        ),
        AfterRef::Note(id) => {
            let map = open.as_deref().map(|open| open.map_path.as_path());
            (
                crate::present::HandBackKind::Note,
                handbacks
                    .as_ref()
                    .and_then(|h| h.cited(crate::present::HandBackKind::Note, id, root, map).cloned()),
            )
        }
    };
    let Some(cited) = cited else {
        if let AfterRef::Presentation(id) | AfterRef::Note(id) = &p.after
            && handbacks.as_ref().is_some_and(|h| h.elsewhere(kind, id, root).is_some())
        {
            return Err(format!(
                "`{id}` was handed back in another project. A lesson follows a hand-back of the \
                 project it is about, and the line lands in that project's guide."
            ));
        }
        return Err(match &p.after {
            AfterRef::Presentation(id) => format!(
                "`{id}` was never handed back in this editor session. A presentation hands \
                 back, and a lesson cites the one it follows."
            ),
            AfterRef::Note(id) => format!(
                "`{id}` is not a note this editor session handed back. A note resolved in an \
                 earlier session, or on another map, is not a hand-back anyone watched here, and \
                 a lesson cites the hand-back it follows."
            ),
        });
    };
    if lessons.has_lesson_for(&cited.key) {
        return Err(format!(
            "`{}` already has a lesson, and a hand-back carries one. Read the queued ones in \
             blueprint_state.lessons.",
            lesson.after
        ));
    }
    // **Who is talking**, so the line carries a name the agent did not type.
    lesson.client = client
        .as_deref()
        .and_then(|c| c.0.as_ref())
        .map(|c| format!("{} {}", c.name, c.version))
        .unwrap_or_default();
    // **A project with no guide has nowhere to keep one**, and the person is the only one who can
    // make the file: saying so is what tells the agent to ask them rather than to retry.
    let guide = crate::agent_guide::project_file(root);
    if !guide.exists() {
        return Err(
            "this project has no agent guide; ask the person to create one on the project page".to_owned(),
        );
    }
    let id = lessons.take(lesson.clone(), cited.key.clone(), root.to_path_buf());
    Ok(json!({
        "id": id,
        "after": lesson.after,
        "state": "waiting",
        "line": lesson.line(&crate::labels::date_today()),
        "queued": lessons.queued.len(),
    }))
}

/// **`blueprint/style_propose` — a change to a style page, for the person to keep or discard** (SG-07, #406).
///
/// **The call writes nothing.** It judges the change by the rule `style_edit` judges one by (the page must be one the person has allowed, each
/// `find` must match once, the result must be inside the limits), then queues it as a row. **One waiting proposal per page**, and at most
/// [`crate::style_proposals::STYLE_WAITING_MAX`] waiting at all. The answer carries the id and the changed lines, never the page's text.
#[allow(clippy::too_many_arguments)]
fn editor_style_propose(
    In(p): In<StyleProposeParams>,
    project: Option<Res<crate::project::Project>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    state: Option<Res<crate::editor::EditorState>>,
    mut proposals: Option<ResMut<crate::style_proposals::StyleProposals>>,
    client: Option<Res<crate::present::AgentClient>>,
    mut activity: Option<ResMut<crate::night_shift::AgentActivity>>,
    time: Option<Res<Time<Real>>>,
) -> Result<Value, String> {
    use crate::style_proposals::{STYLE_EDITS_MAX, STYLE_WAITING_MAX, STYLE_WHY_MAX_CHARS};
    if let (Some(activity), Some(time)) = (activity.as_mut(), time) {
        activity.hear("style_propose", time.elapsed_secs_f64());
    }
    let Some(proposals) = proposals.as_mut() else {
        return Err("this editor keeps no queue of style proposals, so a proposal would be lost".to_owned());
    };
    // **The fields first**, so an agent that sent a paragraph is told that and not that its page is unknown.
    let why = p.why.trim();
    if why.is_empty() || why.contains('\n') || why.chars().count() > STYLE_WHY_MAX_CHARS {
        return Err(format!("`why` is one sentence of at most {STYLE_WHY_MAX_CHARS} characters, with no newline, and it is never trimmed."));
    }
    if p.edits.is_empty() || p.edits.len() > STYLE_EDITS_MAX {
        return Err(format!("`edits` holds between 1 and {STYLE_EDITS_MAX} edits; this one holds {}.", p.edits.len()));
    }
    let Some(project) = project.as_deref() else {
        return Err("no project is open, so there is no style page to propose a change to.".to_owned());
    };
    if let Some(waiting) = proposals.waiting_for(&project.root, &p.path) {
        return Err(format!("`{}` has a proposal waiting already (`{}`): the person answers it first, and then you propose again against the page as it is.", p.path, waiting.id));
    }
    if proposals.waiting() >= STYLE_WAITING_MAX {
        return Err(format!("{STYLE_WAITING_MAX} proposals are waiting for the person already. Wait for them to answer before proposing more."));
    }
    let ctx = ops::Ctx {
        project: Some(project.clone()),
        source: ops::Source::Agent,
        trust_file: crate::trusted::resolve(store_root.as_deref(), state.as_deref().and_then(|s| s.trust.file.as_deref())).ok(),
        ..ops::Ctx::default()
    };
    let judged = crate::ops_design::propose(&ctx, &p.path, &p.edits).map_err(|e| e.0)?;
    let lines = judged.lines();
    let id = proposals.take(crate::style_proposals::QueuedStyle {
        id: String::new(),
        path: p.path.clone(),
        why: why.to_owned(),
        edits: p.edits,
        root: project.root.clone(),
        page_sha256: blueprint_model::trust::sha256_hex(judged.old.as_bytes()),
        lines,
        client: client.as_deref().and_then(|c| c.0.as_ref()).map(|c| format!("{} {}", c.name, c.version)).unwrap_or_default(),
        state: crate::style_proposals::StyleState::Waiting,
        note: None,
    });
    Ok(json!({
        "id": id,
        "path": p.path,
        "state": "waiting",
        "lines": lines,
        "queued": proposals.queued.len(),
    }))
}

/// **What a redo of this undo would put back, in the author's words (E-076).**
///
/// The person's own Cmd+Z leaves a redo entry whose phrase names the change being put back, and the
/// agent's door must say the same words or the two REDO rows would read differently for the same
/// state. `plan.line` is the line whose inverse was dispatched — the change itself — so its own
/// `result` is that name; a line written before `Entry::result` existed, or one whose commit answered
/// no summary, falls back to the operation's name rather than inventing a sentence.
fn undo_phrase(plan: &ops::UndoPlan) -> String {
    plan.line
        .result
        .clone()
        .unwrap_or_else(|| plan.line.op.clone())
}

/// **Which history a logged change joins (cycle 9 gap 1).** A library write joins the Meshes history,
/// beside the person's Meshes edits, so one Cmd+Z there takes back the newest library change whoever
/// made it. Every other change joins the Map history, as it always has. `TilesPlugin` inserts
/// `ImportState`, so a library write falls back to the Map history only in an app built without it.
pub(crate) fn join_history(
    writes_library: bool,
    state: Option<&mut crate::editor::EditorState>,
    import: Option<&mut crate::tiles::ImportState>,
    line: &str,
    summary: &str,
) {
    match (writes_library, import, state) {
        (true, Some(import), _) => import.record_logged(line.to_string(), summary.to_string()),
        (_, _, Some(state)) => state.record_logged(line.to_string(), summary.to_string(), true),
        _ => {}
    }
}

/// **`data.yaml`'s files, with each one's leaf count**, read from disk so a hand edit shows at once.
/// Empty with no registry; a malformed one reads as `{"error": ..}`.
fn data_files_json(blueprint_dir: &std::path::Path) -> Value {
    use blueprint_model::data_files::{DataFiles, leaves};
    match DataFiles::load(blueprint_dir) {
        Ok(None) => json!([]),
        Err(e) => json!({"error": e}),
        Ok(Some(d)) => d
            .files
            .iter()
            .map(|f| {
                let n = std::fs::read_to_string(d.resolve(f)).ok().and_then(|t| leaves(&t).ok());
                json!({"id": f.id, "path": f.path, "leaves": n.map(|l| l.len())})
            })
            .collect(),
    }
}

/// **The payload with the picker's own counts**, which is what [`pointer_payload`] leaves out.
///
/// Pass 283 fixed a real fault (`inject_clicks` was reading the press a frame early) and the drag still
/// did nothing, which leaves exactly two possibilities and no way to tell them apart from outside:
/// `bevy_picking` never made a press of it, or it made a press and never a drag. `PointerButtonState`
/// answers both, and reporting it costs one field.
pub fn pointer_payload_with_buttons(
    cursor: Option<Vec2>,
    location: Option<(String, Vec2)>,
    over_ui: bool,
    buttons: Option<(usize, usize)>,
) -> Value {
    let mut payload = pointer_payload(cursor, location, over_ui);
    if let Value::Object(map) = &mut payload {
        map.insert("pressing".to_owned(), buttons.map(|(p, _)| json!(p)).unwrap_or(Value::Null));
        map.insert("dragging".to_owned(), buttons.map(|(_, d)| json!(d)).unwrap_or(Value::Null));
    }
    payload
}
