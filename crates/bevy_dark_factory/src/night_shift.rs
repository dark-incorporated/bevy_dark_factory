//! **The Night Shift's switch: View ▸ Pause agent writes** (UI-60, #246).
//!
//! An agent drives the editor through `blueprint/operation_apply`, and every change it makes is already
//! attributed (the history row says "the Night Shift", the INSPECTOR's LAST line says `agent:`) and takes back
//! with one Cmd+Z. What a person lacked was a way to say *not now*: to stop the agent changing the map while
//! they look at it, think, or take over, without disconnecting it or losing its place.
//!
//! [`AgentPause`] is that switch, one boolean for the whole editor. While it is on:
//!
//! - **`blueprint/operation_apply` and `blueprint/operation_undo` refuse every write**, with the editor's own
//!   sentence ([`refusal`]) in the answer (`outcome: "refused"`) and on the status line as a problem, and change
//!   nothing and log nothing. The agent can read what the sentence says and wait, which is what a person asking
//!   a colleague to hold on would expect.
//! - **A preview is not a write.** `dry_run` answers as it always does, so an agent can keep planning.
//! - **A person's own edits are untouched.** The switch is about the agent's writes, not the editor's.
//!
//! The row in the View menu is ticked while the switch is on, and takes the tick off when it is turned off by
//! any other means. Nothing is saved: a new session starts unpaused, because a pause a person forgot should
//! not outlive the thing they were looking at.
//!
//! # The AGENT block
//!
//! View ▸ Show agent puts a block at the top of the Map door's INSPECTOR panel that answers the three things a
//! person beside an agent wants to know without opening a log (Amershi's G1, G2 and G7):
//!
//! - **When the editor last heard from it**, and by which call: `Last heard: operation_apply, 3 s ago`. This is
//!   what the editor can know, not a claim of a connection: an agent that has asked nothing is not heard.
//! - **Whose the newest change is**, in words: `the agent's: turned table@0 to 90 deg` or `yours: ...`, from the
//!   same history the History panel lists.
//! - **A way to take the agent's last change back, and to stop it.** The Undo button presses Undo's own chord, so
//!   it is exactly Cmd+Z and lands in the history as any undo does; it is greyed unless the newest change is the
//!   agent's, because a button that undid *your* edit under the agent's name would be a lie. The switch is the
//!   View row's twin.
//!
//! The block is not there until it is asked for, for the reason the outliner's is not: screens that count every
//! button in the world would find these ones.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{Checked, ValueChange, ViewApp as _, ViewCall, ViewRoot};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::commands;
use crate::editor::{EditorState, MapControlsPane};
use crate::project::{OpenMap, Project};
use crate::project_index::ProjectIndex;
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::world_lists::Follow;

/// **Whether the agent's writes are paused.**
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentPause(pub bool);

/// **How many agent writes this pause has refused** (NS-09, #721).
///
/// The count belongs to **one** pause, not to the sitting: turning the pause on sets it to zero. A number
/// that climbed across every pause would answer "how often has a person stopped me today", which is a
/// different question from the one an agent asks — *is this refusal new, or am I retrying into the same
/// wall?* **It is the state's to say and nothing else's**: an agent reads it from
/// `blueprint_state.agent_writes.refused`, and a person's switch is the only thing that resets it.
///
/// **The count is per pause, so it counts down from the start of the app**: `refusals` only grows and
/// the count is the difference from [`PauseRefusals::pause_at`], the serial the pause began at.
/// Turning the pause on moves that mark to the serial, so the count reads zero and a number already
/// shown to a person (the cue's Hide, NS-15 #723) cannot be reached again by a later, shorter pause.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PauseRefusals {
    /// How many writes every pause this sitting has refused, and how the count is made.
    pub refusals: u32,
    /// The `refusals` the current pause began at: the count is what came after it.
    pub pause_at: u32,
}

impl PauseRefusals {
    /// **How many writes the pause standing now has refused**: zero after the switch was turned on.
    pub fn count(&self) -> u32 {
        self.refusals.saturating_sub(self.pause_at)
    }

    /// **A write was turned away**: this pause's count goes up by one.
    pub fn refuse_one(&mut self) {
        self.refusals = self.refusals.saturating_add(1);
    }

    /// **The pause began**: what it has refused reads zero from here.
    pub fn pause_began(&mut self) {
        self.pause_at = self.refusals;
    }
}

/// The View ▸ Pause agent writes row.
#[derive(Component)]
pub struct PauseItem;

/// **View ▸ Follow the agent** (AF-04, #360). The tick is `EditorSettings::follow_agent`, so the row
/// and the settings file cannot say different things.
#[derive(Component)]
pub struct FollowItem;

/// **Whether hand-backs are answered in the AGENT block** (UI-60b, #340). Off, `blueprint/present` asks in the modal as it
/// always did; on, and with the block open, it asks in the block, beside what the agent did. A person's choice for the
/// sitting, never saved.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandBackHere(pub bool);

/// What the editor last heard from an agent: the one fact it can know about it. Session state, never saved.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AgentActivity {
    heard: u32,
    last: Option<Heard>,
}

/// One call from an agent.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// The method, without its `blueprint/` prefix.
    pub method: &'static str,
    /// Seconds on the editor's real clock.
    pub at_s: f64,
}

impl AgentActivity {
    /// An agent called `method` at `at_s`.
    pub fn hear(&mut self, method: &'static str, at_s: f64) {
        self.heard += 1;
        self.last = Some(Heard { method, at_s });
    }

    /// How many calls have been heard.
    pub fn heard(&self) -> u32 {
        self.heard
    }

    /// The newest call, if any was heard.
    pub fn last(&self) -> Option<&Heard> {
        self.last.as_ref()
    }

    /// The line the AGENT block says it in.
    pub fn sentence(&self, now_s: f64, words: &Words) -> String {
        match &self.last {
            None => words.text(NOT_HEARD).to_owned(),
            Some(Heard { method, at_s }) => {
                let ago = (now_s - at_s).max(0.0).round() as u64;
                let calls = if self.heard == 1 { words.text(ONE_CALL).to_owned() } else { words.format(CALLS, &[("count", &self.heard.to_string())]) };
                words.format(HEARD_LINE, &[("method", method), ("ago", &ago.to_string()), ("calls", &calls)])
            }
        }
    }
}

/// **What the block says in Rust**: sentences made of the editor's state. The labels, buttons and headings are the views'.
const NOT_HEARD: Word = Word("night_shift.not_heard");
const ONE_CALL: Word = Word("night_shift.one_call");
const CALLS: Word = Word("night_shift.calls(count)");
const HEARD_LINE: Word = Word("night_shift.heard_line(method, ago, calls)");
const NONE_YET: Word = Word("night_shift.none_yet");
const AGENTS_CHANGE: Word = Word("night_shift.agents_change(what)");
const YOURS: Word = Word("night_shift.yours(what)");
const WAITING: Word = Word("night_shift.waiting(title)");
const ANSWERED: Word = Word("night_shift.answered(title, answer)");
const NOT_YOURS: Word = Word("night_shift.not_yours");
const ASKED_FOR_UNDO: Word = Word("night_shift.asked_for_undo");
const A_CHANGE: Word = Word("night_shift.a_change");
const SOMEONE: Word = Word("night_shift.someone");
const TAKEN_BACK_BY: Word = Word("night_shift.taken_back_by(id, by)");
const TAKEN_BACK_ROUTE: Word = Word("night_shift.taken_back_route(id, by, route)");
const ACCEPT: Word = Word("night_shift.accept");
const DISMISS: Word = Word("night_shift.dismiss");
const LABEL_MADE: Word = Word("night_shift.label_made");
const LABEL_TAKEN_BACK: Word = Word("night_shift.label_taken_back");
const LABEL_REPLACED: Word = Word("night_shift.label_replaced");
const LABEL_SAID: Word = Word("night_shift.label_said");
const LABEL_ASSUMED: Word = Word("night_shift.label_assumed");
const LABEL_CHECK: Word = Word("night_shift.label_check");
const FOLLOWED_LINK: Word = Word("night_shift.followed_link(path, line)");
const BEFORE: Word = Word("night_shift.before");
const AFTER: Word = Word("night_shift.after");
const PICTURES_UNREADABLE: Word = Word("night_shift.pictures_unreadable(why)");
const PICTURES_OFF: Word = Word("night_shift.pictures_off");
const PICTURES_WAITING: Word = Word("night_shift.pictures_waiting");
const PICTURES_MISSING: Word = Word("night_shift.pictures_missing(why)");
const CAMERA_MOVED: Word = Word("night_shift.camera_moved");
const CAMERA_STAYED: Word = Word("night_shift.camera_stayed");
const CAMERA_UNRECORDED: Word = Word("night_shift.camera_unrecorded");
const REQUIRED_WORDS: &[Word] = &[
    NOT_HEARD,
    ONE_CALL,
    CALLS,
    HEARD_LINE,
    NONE_YET,
    AGENTS_CHANGE,
    YOURS,
    WAITING,
    ANSWERED,
    NOT_YOURS,
    ASKED_FOR_UNDO,
    A_CHANGE,
    SOMEONE,
    TAKEN_BACK_BY,
    TAKEN_BACK_ROUTE,
    ACCEPT,
    DISMISS,
    LABEL_MADE,
    LABEL_TAKEN_BACK,
    LABEL_REPLACED,
    LABEL_SAID,
    LABEL_ASSUMED,
    LABEL_CHECK,
    FOLLOWED_LINK,
    BEFORE,
    AFTER,
    PICTURES_UNREADABLE,
    PICTURES_OFF,
    PICTURES_WAITING,
    PICTURES_MISSING,
    CAMERA_MOVED,
    CAMERA_STAYED,
    CAMERA_UNRECORDED,
];

/// The view the block is drawn from (`src/views/night_shift.yaml`).
const BLOCK_VIEW: &str = "night_shift";

pub struct NightShiftPlugin;

impl Plugin for NightShiftPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::agent_marks::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<NightShift>("night_shift_block")
            .view_mark::<HeardLine>("night_shift_heard")
            .view_mark::<NewestLine>("night_shift_newest")
            .view_mark::<HandBackLine>("night_shift_hand_back")
            .view_mark::<NightShiftPlanLine>("night_shift_plan")
            .view_mark::<NightShiftSwitch>("night_shift_pause_switch")
            .view_mark::<HandBackSwitch>("night_shift_here_switch")
            .view_mark::<NightShiftUndo>("night_shift_undo")
            .view_mark::<AgentLookButton>("night_shift_look")
            .view_mark::<HandBackCard>("night_shift_card")
            .view_mark::<HandBackShotsCaption>("night_shift_shots_caption")
            .view_mark::<AuditSlot>("night_shift_audit_slot")
            .view_data_mark::<HandBackAnswer>("night_shift_answer")
            .view_data_mark::<FollowedLink>("night_shift_followed")
            .view_data_mark::<HandBackShot>("night_shift_shot");
        app.add_view_source("night_shift_state", block_state);
        app.add_view_source("night_shift_card", card_state);
        app.add_view_verb("night_shift_pause", set_the_pause);
        app.add_view_verb("night_shift_here", set_the_hand_back_switch);
        app.add_view_verb("night_shift_undo", undo_the_agents_change);
        app.add_view_verb("night_shift_answer", answer_the_hand_back);
        app.add_view_verb("night_shift_open_followed", open_the_followed_line);
        app.init_resource::<AgentPause>()
            .init_resource::<PauseRefusals>()
            .init_resource::<AgentActivity>()
            .init_resource::<HandBackHere>()
            .init_resource::<PlanSaid>()
            .init_resource::<Shots>()
            .add_systems(
                Update,
                (
                    tick_the_menu_row,
                    tick_the_follow_row,
                    tick_the_night_shift_row,
                    follow_the_plan,
                    load_the_turns_pictures,
                )
                    .run_if(in_state(Screen::Editor)),
            );
    }
}

/// The View ▸ Show agent row.
#[derive(Component)]
pub struct NightShiftItem;

/// The AGENT block in the INSPECTOR panel: the block's column, a node of its view.
#[derive(Component, Default)]
pub struct NightShift;

/// **The mount of the block**: the node the block's view is built under. It takes no layout of its own, so the block is a child of whatever holds the mount.
#[derive(Component)]
pub struct BlockMount;

/// One of the block's lines of text.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum NightShiftLine {
    /// When the agent was last heard.
    Heard,
    /// Whose the newest change is, and what it was.
    Newest,
    /// What the agent handed back, and what the person answered.
    HandBack,
}

/// The marks of the three lines: each says which line it is, so a node of the view is the line and a test reads it by [`NightShiftLine`].
#[derive(Component, Default)]
#[component(on_add = is_the_heard_line)]
struct HeardLine;
#[derive(Component, Default)]
#[component(on_add = is_the_newest_line)]
struct NewestLine;
#[derive(Component, Default)]
#[component(on_add = is_the_hand_back_line)]
struct HandBackLine;

fn is_the_heard_line(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(NightShiftLine::Heard);
}
fn is_the_newest_line(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(NightShiftLine::Newest);
}
fn is_the_hand_back_line(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(NightShiftLine::HandBack);
}

/// **The block's PLAN row** (UI-60b, #340): the open map's plan as the agent declared it with `plan_set`, each step with its status. It is not a
/// [`NightShiftLine`]: the order of those is pinned, and this row reads a file rather than the editor's state.
#[derive(Component, Default)]
pub struct NightShiftPlanLine;

/// The block's pause switch.
#[derive(Component, Default)]
pub struct NightShiftSwitch;

/// The block's Undo button.
#[derive(Component, Default)]
pub struct NightShiftUndo;

/// **The block's Look button** (AF-04, #360): show the change the Night Shift is waiting on, now. The
/// issue names two places for Look — the chip over the viewport and this block's newest-change line — and
/// both carry a marker that `follow.rs`'s one observer (`TheLooksButtons`) answers, so this button walks
/// the unseen changes through the same walk as the chip and the chord, and two presses cannot land on
/// different things. It carries no handler of its own.
#[derive(Component, Default)]
pub struct AgentLookButton;

/// The block's "Answer hand-backs here" switch.
#[derive(Component, Default)]
pub struct HandBackSwitch;

/// **The hand-back card**: what the agent handed back with `blueprint_present`, and the three answers, while the block is
/// open and the question is waiting in it.
#[derive(Component, Default)]
pub struct HandBackCard;

/// One of the card's answers.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandBackAnswer(pub crate::present::Reply);

impl<'de> Deserialize<'de> for HandBackAnswer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let named = String::deserialize(deserializer)?;
        reply_named(&named).map(HandBackAnswer).map_err(serde::de::Error::custom)
    }
}

/// **The reply a view names**: `accept`, `undo` or `dismiss`.
fn reply_named(name: &str) -> Result<crate::present::Reply, String> {
    match name {
        "accept" => Ok(crate::present::Reply::Accept),
        "undo" => Ok(crate::present::Reply::Undo),
        "dismiss" => Ok(crate::present::Reply::Dismiss),
        other => Err(format!("`{other}` is not an answer to a hand-back: accept, undo or dismiss")),
    }
}

/// **A followed style line's link on the hand-back card** (SG-09, #408): a press opens the page on the Design workspace, on that line.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FollowedLink {
    pub path: String,
    pub line: u32,
}

/// **Open the followed line's page** in the Design workspace on its line, the one way a page is selected (`design_view::show_file`).
fn open_the_followed_line(call: In<ViewCall>, mut commands: Commands) -> Result<(), String> {
    let path = call.args.get("path").and_then(Value::as_str).ok_or("the link names no page")?.to_owned();
    let line = call.args.get("line").and_then(Value::as_u64).ok_or("the link names no line")? as usize;
    commands.queue(move |world: &mut World| crate::design_view::show_file(world, &path, Some(line)));
    Ok(())
}

/// **The audit's container** is `audit_view`'s own component: the block's view holds the node and this mark makes it that.
#[derive(Component, Default)]
#[component(on_add = is_the_audit_slot)]
struct AuditSlot;

fn is_the_audit_slot(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::audit_view::AuditRows);
}

/// **View ▸ Show agent puts the AGENT block into the Map door's INSPECTOR panel, first among its rows, and takes it
/// out again.**
pub fn toggle_the_night_shift(
    change: On<ValueChange<bool>>,
    panes: Query<Entity, With<MapControlsPane>>,
    blocks: Query<Entity, With<BlockMount>>,
    mut commands: Commands,
) {
    if !change.value {
        for block in &blocks {
            commands.entity(block).despawn();
        }
        return;
    }
    if !blocks.is_empty() {
        return;
    }
    let Ok(pane) = panes.single() else { return };
    let block = spawn_the_block(&mut commands);
    commands.entity(pane).insert_children(0, &[block]);
}

/// **The AGENT block, spawned and not yet placed**: the one builder the Map's INSPECTOR toggle and the Agent workspace
/// (NV-10, #387) both use, so the block is the same block wherever a dock holds it. Its view is `src/views/night_shift.yaml`.
///
/// **Never squeezed**: the INSPECTOR's rows scroll, and a flex item that may shrink is made shorter than its text when the panel's rows are taller
/// than the panel, which draws one line over the next (found in a capture, where the headless layout, whose panel is not full, shows nothing wrong).
pub fn spawn_the_block(commands: &mut Commands) -> Entity {
    commands
        .spawn((BlockMount, Name::new("agent"), ViewRoot { view: BLOCK_VIEW.to_owned() }, crate::view_widgets::mount_node()))
        .id()
}

/// What the PLAN row keeps between frames: the plan file it follows, and the words it last made of it.
#[derive(Default)]
struct PlanHeld {
    file: Follow,
}

/// **What the PLAN row says**: the words the block's source reads. Written by [`follow_the_plan`].
#[derive(Resource, Default)]
struct PlanSaid(Option<String>);

/// **The words the PLAN row says for the plan file at `path`**: the count, then each step with its status, or `no plan` when there is no
/// file. A file that cannot be read or does not parse is logged and said by its own reason, never taken for no plan.
fn plan_said(path: &std::path::Path) -> String {
    crate::world_lists::counted_read();
    match blueprint_model::plan::Plan::load(path) {
        Ok(plan) => crate::ops_plan::plan_text(&plan).join("\n"),
        Err(why) => {
            warn!("{why}");
            why
        }
    }
}

/// **The PLAN row follows the plan file through the project index** (#501): the plan is read when the index says it moved, and once when
/// the block first has an index to ask, never on a clock. The row says the count, then each step with its status, or `no plan`; the same
/// words the inspector's PLAN section prints ([`crate::ops_plan::plan_text`]). A `plan_set`, its undo and a hand edit all show once the
/// index has seen them (within a debounce and a sweep, [`crate::project_index`]); a plan the index does not follow is said, not read.
fn follow_the_plan(
    index: Res<ProjectIndex>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    lines: Query<(), With<NightShiftPlanLine>>,
    mut said: ResMut<PlanSaid>,
    mut held: Local<PlanHeld>,
) {
    if lines.is_empty() {
        *held = PlanHeld::default();
        return;
    }
    let Some(open) = open else { return };
    let inputs_changed = open.is_changed() || project.as_ref().is_some_and(|p| p.is_changed());
    let read = match held.file.moved(&index, project.as_deref(), inputs_changed, |_| Some(blueprint_model::plan::path_for_map(&open.map_path))) {
        Some(Ok(path)) => Some(plan_said(&path)),
        Some(Err(why)) => {
            warn!("{why}");
            Some(why)
        }
        None => None,
    };
    if let Some(read) = read
        && said.0.as_ref() != Some(&read)
    {
        said.0 = Some(read);
    }
}

/// **The Undo button presses Undo's chord** when the newest change is the agent's, and otherwise says why not.
fn undo_the_agents_change(
    _call: In<ViewCall>,
    mut chords: ResMut<crate::command_run::Chords>,
    live: Res<crate::keys::Live>,
    mut state: Option<ResMut<EditorState>>,
    words: Res<Words>,
) -> Result<(), String> {
    let Some(state) = state.as_deref_mut() else { return Ok(()) };
    if !newest_is_the_agents(state) {
        state.status.note(words.text(NOT_YOURS).to_owned());
        return Ok(());
    }
    let Some(command) = commands::by_id("edit.undo") else { return Ok(()) };
    chords.queue(&command, *live);
    state.status.note(words.text(ASKED_FOR_UNDO).to_owned());
    Ok(())
}

/// Is the newest change on the undo stack the agent's?
pub fn newest_is_the_agents(state: &EditorState) -> bool {
    let depth = state.undo_depth();
    state.history_window(depth, depth).first().is_some_and(|row| row.agent)
}

/// What the block says about the newest change: whose it is and what it was.
fn newest_sentence(state: &EditorState, map: &blueprint_model::map::Map, words: &Words) -> String {
    match state.undo_next(map) {
        None => words.text(NONE_YET).to_owned(),
        Some(what) if newest_is_the_agents(state) => words.format(AGENTS_CHANGE, &[("what", what.as_str())]),
        Some(what) => words.format(YOURS, &[("what", what.as_str())]),
    }
}

/// What the block says about the agent's last hand-back (`blueprint/present`): waiting on the person, or how they answered.
/// `none yet` when nothing has been handed back this session.
fn hand_back_sentence(presenting: &crate::present::Presenting, words: &Words) -> String {
    match &presenting.0 {
        None => words.text(NONE_YET).to_owned(),
        Some(presented) => match &presented.answer {
            None => words.format(WAITING, &[("title", presented.title.as_str())]),
            Some(answer) => words.format(ANSWERED, &[("title", presented.title.as_str()), ("answer", answer.as_str())]),
        },
    }
}

/// **What the block reads**: its three lines, the plan, the two switches and whether Undo would undo the agent's change. The Undo button is
/// greyed unless pressing it would undo the agent's change.
#[allow(clippy::too_many_arguments)]
fn block_state(
    activity: Res<AgentActivity>,
    time: Res<Time<Real>>,
    state: Option<Res<EditorState>>,
    open: Option<Res<OpenMap>>,
    presenting: Option<Res<crate::present::Presenting>>,
    pause: Res<AgentPause>,
    here: Res<HandBackHere>,
    plan: Res<PlanSaid>,
    words: Res<Words>,
) -> Value {
    let newest = match (&state, &open) {
        (Some(state), Some(open)) => newest_sentence(state, &open.map, &words),
        _ => String::new(),
    };
    json!({
        "heard": activity.sentence(time.elapsed_secs_f64(), &words),
        "newest": newest,
        "hand_back": presenting.as_deref().map(|presenting| hand_back_sentence(presenting, &words)).unwrap_or_default(),
        "plan": plan.0.clone().unwrap_or_default(),
        "paused": pause.0,
        "here": here.0,
        "undo_greyed": state.as_deref().is_none_or(|state| !newest_is_the_agents(state)),
    })
}

/// The block's pause switch was set: the pause follows it, as View ▸ Pause agent writes does.
fn set_the_pause(call: In<ViewCall>, mut pause: ResMut<AgentPause>, mut refused: ResMut<PauseRefusals>) -> Result<(), String> {
    let on = call.args.get("value").and_then(Value::as_bool).ok_or("a switch is set to true or false")?;
    pause_to(on, &mut pause, &mut refused);
    Ok(())
}

/// The "Answer hand-backs here" switch was set.
fn set_the_hand_back_switch(call: In<ViewCall>, mut here: ResMut<HandBackHere>) -> Result<(), String> {
    let on = call.args.get("value").and_then(Value::as_bool).ok_or("a switch is set to true or false")?;
    if here.0 != on {
        here.0 = on;
    }
    Ok(())
}

/// **A card's answer was pressed**: it goes the way the modal's goes ([`crate::present::PresentationReply`]).
fn answer_the_hand_back(call: In<ViewCall>, mut answer: ResMut<crate::present::PresentationReply>) -> Result<(), String> {
    let named = call.args.get("reply").and_then(Value::as_str).ok_or("the answer names no reply")?;
    answer.0 = Some(reply_named(named)?);
    Ok(())
}

/// The tick on View ▸ Show agent says whether the block is there.
fn tick_the_night_shift_row(items: Query<(Entity, Has<Checked>), With<NightShiftItem>>, blocks: Query<(), With<BlockMount>>, mut commands: Commands) {
    let present = !blocks.is_empty();
    for (item, ticked) in &items {
        match (present, ticked) {
            (true, false) => {
                commands.entity(item).insert(Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<Checked>();
            }
            _ => {}
        }
    }
}

/// What a refused write says, to the agent in its answer and to the person on the status line.
pub fn refusal(operation: &str) -> String {
    format!(
        "the agent's writes are paused, so `{operation}` changed nothing. A person turned them off with View > Pause agent writes; \
         turn that off to let the agent write again. Previews still work."
    )
}

/// The row was chosen: the switch follows the tick.
///
/// **Turning it on starts its count at zero** (NS-09, #721): `PauseRefusals` answers "how many writes has
/// *this* pause refused", so a person asking for quiet a second time reads as a new request rather than as
/// the tail of the last one. Turning it off leaves the number where it stands — what the pause refused is
/// still worth reading after it lifts.
pub fn toggle_the_pause(change: On<ValueChange<bool>>, mut pause: ResMut<AgentPause>, mut refused: ResMut<PauseRefusals>) {
    pause_to(change.value, &mut pause, &mut refused);
}

/// **The pause is set to `on`**, whichever switch said so; turning it on starts its count at zero.
fn pause_to(on: bool, pause: &mut AgentPause, refused: &mut PauseRefusals) {
    if pause.0 != on {
        pause.0 = on;
        if on {
            refused.pause_began();
        }
    }
}

/// **The View ▸ Follow the agent row is ticked while the view follows**, read from the running
/// settings so a settings-screen change and a menu click cannot disagree.
fn tick_the_follow_row(
    settings: Option<Res<crate::settings::EditorSettings>>,
    items: Query<(Entity, Has<Checked>), With<FollowItem>>,
    mut commands: Commands,
) {
    let on = settings.is_none_or(|s| s.follow_agent);
    for (item, ticked) in &items {
        match (on, ticked) {
            (true, false) => {
                commands.entity(item).insert(Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<Checked>();
            }
            _ => {}
        }
    }
}

/// **The row was chosen: the setting follows the tick.** Written through the settings screen's own
/// `write_key`, so the file, the running editor and the row are one change rather than three.
///
/// **The user's layer**, which is where `settings.rs`'s own doc puts this key: *"it is how a person
/// wants to watch an agent, not a fact about one project"*. The first version wrote the project's
/// `editor.yaml`, which would have made one person's preference a file every other person opening
/// that project inherits — the opposite of what the doc says, and the disagreement is what the review
/// caught.
///
/// **A missing user file is said, not worked around.** A machine with no config directory has nowhere
/// to keep a preference; writing the project's instead would let the project decide for its authors,
/// so the refusal is shown and nothing is written anywhere.
pub fn toggle_the_follow(
    change: On<ValueChange<bool>>,
    file: Option<Res<crate::settings::UserSettingsFile>>,
    mut state: Option<ResMut<EditorState>>,
) {
    let Some(file) = file else {
        if let Some(state) = state.as_deref_mut() {
            state.status.problem(format!(
                "no personal settings file is available on this machine, so Follow the agent was not \
                 saved. It is {} until this session ends.",
                if change.value { "on" } else { "off" }
            ));
        }
        return;
    };
    if let Err(why) = crate::setting_catalogue::write_key(
        &file.0,
        "follow_agent",
        Some(crate::setting_catalogue::Value::On(change.value)),
    ) && let Some(state) = state.as_deref_mut()
    {
        state.status.problem(format!("could not save Follow the agent: {why}"));
    }
}

/// The tick says what the switch says, however it was set.
fn tick_the_menu_row(pause: Res<AgentPause>, items: Query<(Entity, Has<Checked>), With<PauseItem>>, mut commands: Commands) {
    for (item, ticked) in &items {
        match (pause.0, ticked) {
            (true, false) => {
                commands.entity(item).insert(Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<Checked>();
            }
            _ => {}
        }
    }
}

/// **One of the two pictures the hand-back card shows of its turn** (UX-40, #761): `after` says which, `sha256` is the ledger's own digest of the PNG
/// it was drawn from. The node that carries it is an `ImageNode` of that file's pixels, which it is given when the mark is set.
#[derive(Component, Clone, Debug, PartialEq, Deserialize)]
#[component(on_insert = draw_the_picture)]
pub struct HandBackShot {
    pub after: bool,
    pub sha256: String,
    /// How tall it is drawn, from the picture's own shape at [`HAND_BACK_SHOT_WIDTH_PX`] wide.
    pub height_px: f32,
}

fn draw_the_picture(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(shot) = world.get::<HandBackShot>(entity).cloned() else { return };
    let handle = world.get_resource::<Shots>().and_then(|shots| shots.handle_of(&shot.sha256));
    let mut commands = world.commands();
    commands.entity(entity).insert(bevy_gooey::Sizing {
        width: Some(bevy_gooey::Extent::Px(HAND_BACK_SHOT_WIDTH_PX)),
        height: Some(bevy_gooey::Extent::Px(shot.height_px)),
        ..default()
    });
    if let Some(handle) = handle {
        commands.entity(entity).insert(ImageNode::new(handle));
    }
}

/// **The words under the card's pictures**: when the camera moved between them, or why there are none. The box is never a blank rectangle.
#[derive(Component, Default)]
pub struct HandBackShotsCaption;

/// **How wide each of the turn's two pictures is drawn on the card**, in logical pixels: small enough that the pair and the answers fit the block
/// without scrolling, large enough to tell a moved piece from a moved camera. Their height follows the picture's own shape.
pub const HAND_BACK_SHOT_WIDTH_PX: f32 = 160.0;

/// **A picture of the ledger's, as an image the card can draw**: read from the file the ledger stored it in, by its digest.
fn load_the_picture(ledger: &crate::turn_ledger::TurnLedger, picture: &crate::turn_store::ImageRef, images: &mut Assets<Image>) -> Result<Handle<Image>, String> {
    let path = ledger.picture_path(&picture.sha256).ok_or_else(|| "the ledger has no folder to read the picture from".to_owned())?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let decoded = Image::from_buffer(
        &bytes,
        bevy::image::ImageType::Extension("png"),
        bevy::image::CompressedImageFormats::NONE,
        true,
        bevy::image::ImageSampler::default(),
        bevy::asset::RenderAssetUsages::default(),
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(images.add(decoded))
}

/// **The turn's two pictures as the card draws them**: whether each is the after, the ledger's reference to it, and the image read from its file.
type DrawnPair = [(bool, crate::turn_store::ImageRef, Handle<Image>); 2];

/// **What the card's box of pictures was last drawn for**: the ledger's answer, the pictures read from it, and what could not be read. It is read once,
/// when the pair first shows: a picture that cannot be read is said, and not read again every frame.
#[derive(Resource, Default)]
struct Shots {
    wanted: Option<crate::turn_ledger::TurnPictures>,
    pair: Option<DrawnPair>,
    unreadable: Option<String>,
}

impl Shots {
    fn handle_of(&self, sha256: &str) -> Option<Handle<Image>> {
        self.pair.as_ref()?.iter().find(|(_, picture, _)| picture.sha256 == sha256).map(|(_, _, handle)| handle.clone())
    }
}

/// **What the box says in words** under (or instead of) the pictures.
fn pictures_say(wanted: &crate::turn_ledger::TurnPictures, unreadable: Option<&str>, words: &Words) -> String {
    use crate::turn_ledger::{CameraMove, TurnPictures};
    if let Some(why) = unreadable {
        return words.format(PICTURES_UNREADABLE, &[("why", why)]);
    }
    match wanted {
        TurnPictures::Off => words.text(PICTURES_OFF).to_owned(),
        TurnPictures::Waiting => words.text(PICTURES_WAITING).to_owned(),
        TurnPictures::Missing(why) => words.format(PICTURES_MISSING, &[("why", why.as_str())]),
        TurnPictures::Pair(pair) => match pair.camera {
            CameraMove::Moved => words.text(CAMERA_MOVED).to_owned(),
            CameraMove::Stayed => words.text(CAMERA_STAYED).to_owned(),
            CameraMove::Unrecorded => words.text(CAMERA_UNRECORDED).to_owned(),
        },
    }
}

/// **The card shows the turn's before and after, side by side, small** (UX-40, #761), from the turn ledger's own pictures, with a caption that says
/// when the camera moved between them. **The box is always there**: with no pictures it is its caption alone, never a blank rectangle, and the
/// answers above it work either way. One pair only: two frames of a 3D scene at different camera matrices cannot be wiped.
///
/// This reads the ledger and the files; the card's source says what was read, and the view draws it.
fn load_the_turns_pictures(
    presenting: Res<crate::present::Presenting>,
    ledger: Option<Res<crate::turn_ledger::TurnLedger>>,
    project: Option<Res<crate::project::Project>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut shots: ResMut<Shots>,
) {
    use crate::turn_ledger::TurnPictures;
    let Some(presented) = presenting.0.as_ref().filter(|presented| presented.inline && presented.answer.is_none()) else {
        if shots.wanted.is_some() {
            *shots = Shots::default();
        }
        return;
    };
    let wanted = match (ledger.as_deref(), project.as_deref()) {
        (Some(ledger), Some(project)) => ledger.pictures_of(&presented.id, &project.root),
        _ => TurnPictures::Off,
    };
    if shots.wanted.as_ref() == Some(&wanted) {
        return;
    }
    let loaded: Option<Result<DrawnPair, String>> = match (&wanted, ledger.as_deref(), images.as_deref_mut()) {
        (TurnPictures::Pair(pair), Some(ledger), Some(images)) => Some(
            load_the_picture(ledger, &pair.before, images)
                .and_then(|before| load_the_picture(ledger, &pair.after, images).map(|after| [(false, pair.before.clone(), before), (true, pair.after.clone(), after)])),
        ),
        _ => None,
    };
    let (pair, unreadable) = match loaded {
        Some(Ok(pair)) => (Some(pair), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    *shots = Shots { wanted: Some(wanted), pair, unreadable };
}

/// **What the card's TAKEN BACK row reads** (#738, UX-07): one clause per id, `id` taken back by who, through which
/// control. Empty when nothing the turn cited has been taken back, and the row is then not drawn.
fn taken_back_says(taken_back: &[Value], words: &Words) -> String {
    taken_back
        .iter()
        .map(|standing| {
            let id = standing.get("id").and_then(|v| v.as_str()).unwrap_or_else(|| words.text(A_CHANGE));
            let by = standing.get("by").and_then(|v| v.as_str()).unwrap_or_else(|| words.text(SOMEONE));
            match standing.get("route").and_then(|v| v.as_str()) {
                Some(route) => words.format(TAKEN_BACK_ROUTE, &[("id", id), ("by", by), ("route", route)]),
                None => words.format(TAKEN_BACK_BY, &[("id", id), ("by", by)]),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// **What the hand-back card reads**: it is there while a hand-back waits in the block, and not otherwise. It says what was made, what the person
/// said, what the agent assumed and where to look, and offers Accept (keep it), the undo of every operation it covers, and Dismiss (keep it, unread).
/// The answer goes the way the modal's goes ([`crate::present::PresentationReply`]).
fn card_state(presenting: Res<crate::present::Presenting>, shots: Res<Shots>, words: Res<Words>) -> Value {
    let Some(presented) = presenting.0.as_ref().filter(|presented| presented.inline && presented.answer.is_none()) else {
        return json!({ "waiting": false });
    };
    let answers = [
        ("accept", words.text(ACCEPT).to_owned()),
        ("undo", crate::present::undo_label(presented.operation_ids.len())),
        ("dismiss", words.text(DISMISS).to_owned()),
    ]
    .map(|(reply, text)| json!({ "reply": reply, "text": text }));
    let rows: Vec<Value> = [
        (LABEL_MADE, presented.summary.clone()),
        // **A change that was taken back is its own row** (#738, UX-07): the person checking a turn has to see that a step they were going to check is
        // gone, and who took it back. It sits above REPLACED so the rows read in the order the card's steps do — what is gone, then what was swapped.
        (LABEL_TAKEN_BACK, taken_back_says(&presented.taken_back, &words)),
        // **A replacement is its own row** (#443): the pieces the turn took out, so they never read as additions.
        (LABEL_REPLACED, presented.replaced.join("; ")),
        (LABEL_SAID, presented.specified.join("; ")),
        (LABEL_ASSUMED, presented.inferred.join("; ")),
        (LABEL_CHECK, presented.check.join("; ")),
    ]
    .into_iter()
    .filter(|(_, text)| !text.is_empty())
    .map(|(name, text)| json!({ "name": words.text(name), "text": text }))
    .collect();
    // **The style lines the work followed** (SG-09, #408): at most `FOLLOWED_SHOWN_MAX` with each line's text and a link that opens it on the
    // Design page, and a count of the rest. The text is the person's to read here; the state carries only the entries.
    let followed: Vec<Value> = presented
        .followed
        .iter()
        .take(crate::style_followed::FOLLOWED_SHOWN_MAX)
        .enumerate()
        .map(|(n, f)| {
            json!({
                "n": n,
                "link": { "path": f.path, "line": f.line },
                "path": f.path,
                "line": f.line,
                "label": words.format(FOLLOWED_LINK, &[("path", f.path.as_str()), ("line", &f.line.to_string())]),
                "text": f.text.trim(),
            })
        })
        .collect();
    let more = crate::style_followed::more_says(presented.followed.len());
    let wanted = shots.wanted.clone().unwrap_or(crate::turn_ledger::TurnPictures::Off);
    let says = pictures_say(&wanted, shots.unreadable.as_deref(), &words);
    let pictures: Vec<Value> = shots
        .pair
        .iter()
        .flatten()
        .map(|(after, picture, _)| {
            let height = if picture.width == 0 { HAND_BACK_SHOT_WIDTH_PX } else { HAND_BACK_SHOT_WIDTH_PX * picture.height as f32 / picture.width as f32 };
            json!({
                "key": if *after { "after" } else { "before" },
                "shot": { "after": after, "sha256": picture.sha256, "height_px": height },
                "label": words.text(if *after { AFTER } else { BEFORE }),
            })
        })
        .collect();
    json!({
        "waiting": true,
        "answers": answers,
        "has_pictures": !pictures.is_empty(),
        "pictures": pictures,
        "says": says,
        "has_rows": !rows.is_empty(),
        "rows": rows,
        "has_followed": !followed.is_empty(),
        "followed": followed,
        "has_more": more.is_some(),
        "more": more.unwrap_or_default(),
    })
}
