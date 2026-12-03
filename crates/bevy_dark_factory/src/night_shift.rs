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

use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy_gooey::{Activate, Checked, ValueChange, button, observe, toggle};

use crate::commands;
use crate::editor::{EditorState, MapControlsPane};
use crate::project::{OpenMap, Project};
use crate::project_index::ProjectIndex;
use crate::screen::Screen;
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
    pub fn sentence(&self, now_s: f64) -> String {
        match &self.last {
            None => "not heard this session".to_owned(),
            Some(Heard { method, at_s }) => {
                let ago = (now_s - at_s).max(0.0).round() as u64;
                let calls = if self.heard == 1 { "1 call".to_owned() } else { format!("{} calls", self.heard) };
                format!("{method}, {ago} s ago ({calls})")
            }
        }
    }
}

pub struct NightShiftPlugin;

impl Plugin for NightShiftPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        app.init_resource::<AgentPause>()
            .init_resource::<PauseRefusals>()
            .init_resource::<AgentActivity>()
            .init_resource::<HandBackHere>()
            .add_systems(
                Update,
                (
                    tick_the_menu_row,
                    tick_the_follow_row,
                    tick_the_night_shift_row,
                    follow_the_agent,
                    follow_the_plan,
                    follow_the_pause,
                    follow_the_hand_back_switch,
                    follow_the_hand_back,
                )
                    .run_if(in_state(Screen::Editor)),
            )
            .add_systems(Update, show_the_turns_pictures.after(follow_the_hand_back).run_if(in_state(Screen::Editor)));
    }
}

/// The View ▸ Show agent row.
#[derive(Component)]
pub struct NightShiftItem;

/// The AGENT block in the INSPECTOR panel.
#[derive(Component)]
pub struct NightShift;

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

/// **The block's PLAN row** (UI-60b, #340): the open map's plan as the agent declared it with `plan_set`, each step with its
/// status. It is not a [`NightShiftLine`]: the order of those is pinned, and this row reads a file rather than the editor's state.
#[derive(Component)]
pub struct NightShiftPlanLine;

/// The block's pause switch.
#[derive(Component)]
pub struct NightShiftSwitch;

/// The block's Undo button.
#[derive(Component)]
pub struct NightShiftUndo;

/// **The block's Look button** (AF-04, #360): show the change the Night Shift is waiting on, now. The
/// issue names two places for Look — the chip over the viewport and this block's newest-change line — and
/// both carry a marker that `follow.rs`'s one observer (`TheLooksButtons`) answers, so this button walks
/// the unseen changes through the same walk as the chip and the chord, and two presses cannot land on
/// different things. It carries no handler of its own.
#[derive(Component)]
pub struct AgentLookButton;


/// The block's "Answer hand-backs here" switch.
#[derive(Component)]
pub struct HandBackSwitch;

/// **The hand-back card**: what the agent handed back with `blueprint_present`, and the three answers, while the block is
/// open and the question is waiting in it.
#[derive(Component)]
pub struct HandBackCard;

/// One of the card's answers.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandBackAnswer(pub crate::present::Reply);

/// **A followed style line's link on the hand-back card** (SG-09, #408): a press opens the page on the Design workspace, on that line.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct FollowedLink {
    pub path: String,
    pub line: u32,
}

/// **Open the followed line's page** in the Design workspace on its line, the one way a page is selected (`design_view::show_file`).
fn open_the_followed_line(activate: On<Activate>, links: Query<&FollowedLink>, mut commands: Commands) {
    let Ok(link) = links.get(activate.entity) else { return };
    let (path, line) = (link.path.clone(), link.line as usize);
    commands.queue(move |world: &mut World| crate::design_view::show_file(world, &path, Some(line)));
}

/// **View ▸ Show agent puts the AGENT block into the Map door's INSPECTOR panel, first among its rows, and takes it
/// out again.**
pub fn toggle_the_night_shift(
    change: On<ValueChange<bool>>,
    panes: Query<Entity, With<MapControlsPane>>,
    blocks: Query<Entity, With<NightShift>>,
    pause: Res<AgentPause>,
    here: Res<HandBackHere>,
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
    let block = spawn_the_block(&mut commands, pause.0, here.0);
    commands.entity(pane).insert_children(0, &[block]);
}

/// **The AGENT block, spawned and not yet placed**: the one builder the Map's INSPECTOR toggle and the Agent workspace
/// (NV-10, #387) both use, so the block is the same block wherever a dock holds it.
pub fn spawn_the_block(commands: &mut Commands, pause: bool, here: bool) -> Entity {
    commands
        .spawn((
            NightShift,
            Name::new("agent"),
            // **Never squeezed**: the INSPECTOR's rows scroll, and a flex item that may shrink is made shorter than its text when
            // the panel's rows are taller than the panel, which draws one line over the next (found in a capture, where the
            // headless layout, whose panel is not full, shows nothing wrong).
            (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
        ))
        .with_children(|block| {
            crate::chrome::list_heading(block, "AGENT");
            // **The INSPECTOR's own row**: a label column and a value column that wraps beside it. A bare gooey `label` here
            // was measured one line short of what it drew once it wrapped at this panel's width, and the next line was
            // drawn over it (found in a capture; the headless layout does not show it); the rows beside this block are the
            // builders that have been drawn at this width since the readout began, so these are theirs.
            for (line, name) in [(NightShiftLine::Heard, "HEARD"), (NightShiftLine::Newest, "NEWEST"), (NightShiftLine::HandBack, "HAND-BACK")] {
                crate::chrome::rigid_row(block, None, AlignItems::FlexStart).with_children(|row| {
                    crate::chrome::row_label(row, crate::editor::READOUT_LABEL, name);
                    row.spawn(bevy_gooey::fill_column(0.0)).with_children(|col| {
                        crate::chrome::row_value(col, "", crate::chrome::ink().text, line);
                    });
                });
            }
            crate::chrome::rigid_row(block, None, AlignItems::FlexStart).with_children(|row| {
                crate::chrome::row_label(row, crate::editor::READOUT_LABEL, "PLAN");
                row.spawn(bevy_gooey::fill_column(0.0)).with_children(|col| {
                    crate::chrome::row_value(col, "", crate::chrome::ink().text, NightShiftPlanLine);
                });
            });
            block.spawn((toggle("Pause agent writes", pause), NightShiftSwitch, observe(toggle_the_pause)));
            block.spawn((
                toggle("Answer hand-backs here", here),
                HandBackSwitch,
                observe(|change: On<ValueChange<bool>>, mut here: ResMut<HandBackHere>| {
                    if here.0 != change.value {
                        here.0 = change.value;
                    }
                }),
            ));
            block.spawn((button("Undo the agent's change"), NightShiftUndo, observe(undo_the_agents_change)));
            // **Look**, beside Undo: the block says what the agent did, so "show me" belongs under it
            // (AF-04, #360). **It carries the marker and no handler of its own**: `follow::look_at_the_change`
            // answers both this button and the chip's, so the block's Look walks the unseen changes exactly as
            // the chord does — one path, so a step named there is taken down here (NS-16, #724).
            block.spawn((button("Look at the agent's change"), AgentLookButton));
            // **The shared list of rows** (#354): one per waiting wish today, one per lesson of
            // AG-06's tomorrow. Its children are `wish_view`'s, so a row that is a wish does not
            // teach this block what a wish is.
            block.spawn((
                crate::wish_view::WishRows,
                Name::new("agent rows"),
                (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
            ));
            // **The person's audit** (DL-07, #466): an empty container, filled on demand by `audit_view` when there is a question to answer.
            block.spawn((
                crate::audit_view::AuditRows,
                Name::new("audit rows"),
                (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
            ));
            // **The agent's question about an undo** (#744): a row per question with the lines the undo would take and the
            // person's Yes and No, filled by `undo_ask_view` from the log.
            block.spawn((
                crate::undo_ask_view::UndoAskRows,
                Name::new("undo ask rows"),
                (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
            ));
        })
        .id()
}

/// What the PLAN row keeps between frames: the plan file it follows, and the words it last made of it.
#[derive(Default)]
struct PlanHeld {
    file: Follow,
    said: Option<String>,
}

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
    mut lines: Query<&mut Text, With<NightShiftPlanLine>>,
    mut held: Local<PlanHeld>,
) {
    if lines.is_empty() {
        *held = PlanHeld::default();
        return;
    }
    let Some(open) = open else { return };
    let inputs_changed = open.is_changed() || project.as_ref().is_some_and(|p| p.is_changed());
    match held.file.moved(&index, project.as_deref(), inputs_changed, |_| Some(blueprint_model::plan::path_for_map(&open.map_path))) {
        Some(Ok(path)) => held.said = Some(plan_said(&path)),
        Some(Err(why)) => {
            warn!("{why}");
            held.said = Some(why);
        }
        None => {}
    }
    // **A block spawned after the plan was read is filled from what was read**, with no read: a new line holds no words.
    let Some(said) = &held.said else { return };
    for mut text in &mut lines {
        if text.0 != *said {
            text.0.clone_from(said);
        }
    }
}

/// **The Undo button presses Undo's chord** when the newest change is the agent's, and otherwise says why not.
fn undo_the_agents_change(
    activate: On<Activate>,
    buttons: Query<(), With<NightShiftUndo>>,
    mut chords: ResMut<crate::command_run::Chords>,
    live: Res<crate::keys::Live>,
    mut state: Option<ResMut<EditorState>>,
) {
    if !buttons.contains(activate.entity) {
        return;
    }
    let Some(state) = state.as_deref_mut() else { return };
    if !newest_is_the_agents(state) {
        state.status.note("the newest change is yours, not the agent's: nothing was undone".to_owned());
        return;
    }
    let Some(command) = commands::by_id("edit.undo") else { return };
    chords.queue(&command, *live);
    state.status.note("asked for Undo from the AGENT block".to_owned());
}

/// Is the newest change on the undo stack the agent's?
pub fn newest_is_the_agents(state: &EditorState) -> bool {
    let depth = state.undo_depth();
    state.history_window(depth, depth).first().is_some_and(|row| row.agent)
}

/// What the block says about the newest change: whose it is and what it was.
fn newest_sentence(state: &EditorState, map: &blueprint_model::map::Map) -> String {
    match state.undo_next(map) {
        None => "none yet".to_owned(),
        Some(what) if newest_is_the_agents(state) => format!("the agent's: {what}"),
        Some(what) => format!("yours: {what}"),
    }
}

/// What the block says about the agent's last hand-back (`blueprint/present`): waiting on the person, or how they answered.
/// `none yet` when nothing has been handed back this session.
fn hand_back_sentence(presenting: &crate::present::Presenting) -> String {
    match &presenting.0 {
        None => "none yet".to_owned(),
        Some(presented) => match &presented.answer {
            None => format!("{}: waiting for your answer", presented.title),
            Some(answer) => format!("{}: you answered {answer}", presented.title),
        },
    }
}

/// **The block follows the editor**: its lines are rewritten when the words change, and the Undo button is greyed
/// unless pressing it would undo the agent's change.
#[allow(clippy::too_many_arguments)]
fn follow_the_agent(
    activity: Res<AgentActivity>,
    time: Res<Time<Real>>,
    state: Option<Res<EditorState>>,
    open: Option<Res<OpenMap>>,
    presenting: Option<Res<crate::present::Presenting>>,
    mut lines: Query<(&mut Text, &NightShiftLine)>,
    undo: Query<(Entity, Has<InteractionDisabled>), With<NightShiftUndo>>,
    mut commands: Commands,
) {
    for (mut text, line) in &mut lines {
        let said = match line {
            NightShiftLine::Heard => activity.sentence(time.elapsed_secs_f64()),
            NightShiftLine::Newest => match (&state, &open) {
                (Some(state), Some(open)) => newest_sentence(state, &open.map),
                _ => continue,
            },
            NightShiftLine::HandBack => presenting.as_deref().map(hand_back_sentence).unwrap_or_default(),
        };
        if text.0 != said {
            text.0 = said;
        }
    }
    let Some(state) = state else { return };
    let can = newest_is_the_agents(&state);
    for (button, disabled) in &undo {
        match (can, disabled) {
            (true, true) => {
                commands.entity(button).remove::<InteractionDisabled>();
            }
            (false, false) => {
                commands.entity(button).insert(InteractionDisabled);
            }
            _ => {}
        }
    }
}

/// The block's switch says what the switch says, whichever way it was set.
fn follow_the_pause(pause: Res<AgentPause>, switches: Query<(Entity, Has<Checked>), With<NightShiftSwitch>>, mut commands: Commands) {
    for (switch, ticked) in &switches {
        match (pause.0, ticked) {
            (true, false) => {
                commands.entity(switch).insert(Checked);
            }
            (false, true) => {
                commands.entity(switch).remove::<Checked>();
            }
            _ => {}
        }
    }
}

/// The "Answer hand-backs here" switch says what the setting says.
fn follow_the_hand_back_switch(here: Res<HandBackHere>, switches: Query<(Entity, Has<Checked>), With<HandBackSwitch>>, mut commands: Commands) {
    for (switch, ticked) in &switches {
        match (here.0, ticked) {
            (true, false) => {
                commands.entity(switch).insert(Checked);
            }
            (false, true) => {
                commands.entity(switch).remove::<Checked>();
            }
            _ => {}
        }
    }
}

/// The tick on View ▸ Show agent says whether the block is there.
fn tick_the_night_shift_row(items: Query<(Entity, Has<Checked>), With<NightShiftItem>>, blocks: Query<(), With<NightShift>>, mut commands: Commands) {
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
    if pause.0 != change.value {
        pause.0 = change.value;
        if pause.0 {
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
/// it was drawn from. The node that carries it is an `ImageNode` of that file's pixels.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct HandBackShot {
    pub after: bool,
    pub sha256: String,
}

/// **The words under the card's pictures**: when the camera moved between them, or why there are none. The box is never a blank rectangle.
#[derive(Component)]
pub struct HandBackShotsCaption;

/// **How wide each of the turn's two pictures is drawn on the card**, in logical pixels: small enough that the pair and the answers fit the block
/// without scrolling, large enough to tell a moved piece from a moved camera. Their height follows the picture's own shape.
pub const HAND_BACK_SHOT_WIDTH_PX: f32 = 160.0;

/// **The box of pictures on the card**, remembering what it was drawn for so it is drawn again only when the ledger says something new.
#[derive(Component)]
struct HandBackShotsBox(crate::turn_ledger::TurnPictures);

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

/// **What the box says in words** under (or instead of) the pictures.
fn pictures_say(wanted: &crate::turn_ledger::TurnPictures, unreadable: Option<&str>) -> String {
    use crate::turn_ledger::{CameraMove, TurnPictures};
    if let Some(why) = unreadable {
        return format!("The pictures of this turn could not be read: {why}");
    }
    match wanted {
        TurnPictures::Off => "No pictures of this turn: the editor takes none while Learn from my use is off, or it did not see the turn begin.".to_owned(),
        TurnPictures::Waiting => "The pictures of this turn are being taken.".to_owned(),
        TurnPictures::Missing(why) => format!("No before and after pictures for this turn: {why}."),
        TurnPictures::Pair(pair) => match pair.camera {
            CameraMove::Moved => "The camera moved between the two pictures.".to_owned(),
            CameraMove::Stayed => "The camera stayed where it was between the two pictures.".to_owned(),
            CameraMove::Unrecorded => "Before on the left, after on the right.".to_owned(),
        },
    }
}

/// **The card shows the turn's before and after, side by side, small** (UX-40, #761), from the turn ledger's own pictures, with a caption that says
/// when the camera moved between them. **The box is always there**: with no pictures it is its caption alone, never a blank rectangle, and the
/// answers above it work either way. One pair only: two frames of a 3D scene at different camera matrices cannot be wiped.
fn show_the_turns_pictures(
    presenting: Res<crate::present::Presenting>,
    ledger: Option<Res<crate::turn_ledger::TurnLedger>>,
    project: Option<Res<crate::project::Project>>,
    cards: Query<Entity, With<HandBackCard>>,
    boxes: Query<(Entity, &HandBackShotsBox, &ChildOf)>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut commands: Commands,
) {
    use crate::turn_ledger::TurnPictures;
    let Some(presented) = presenting.0.as_ref().filter(|presented| presented.inline && presented.answer.is_none()) else { return };
    let wanted = match (ledger.as_deref(), project.as_deref()) {
        (Some(ledger), Some(project)) => ledger.pictures_of(&presented.id, &project.root),
        _ => TurnPictures::Off,
    };
    for card in &cards {
        let shown = boxes.iter().find(|(_, _, parent)| parent.parent() == card);
        if shown.is_some_and(|(_, drawn, _)| drawn.0 == wanted) {
            continue;
        }
        if let Some((old, ..)) = shown {
            commands.entity(old).despawn();
        }
        // **Read once, when the pair first shows**: a picture that cannot be read is said, and not read again every frame.
        let loaded: Option<Result<DrawnPair, String>> = match (&wanted, ledger.as_deref(), images.as_deref_mut()) {
            (TurnPictures::Pair(pair), Some(ledger), Some(images)) => Some(
                load_the_picture(ledger, &pair.before, images)
                    .and_then(|before| load_the_picture(ledger, &pair.after, images).map(|after| [(false, pair.before.clone(), before), (true, pair.after.clone(), after)])),
            ),
            _ => None,
        };
        let says = pictures_say(&wanted, loaded.as_ref().and_then(|loaded| loaded.as_ref().err()).map(String::as_str));
        let pair = loaded.and_then(Result::ok);
        let row = commands
            .spawn((
                HandBackShotsBox(wanted.clone()),
                Name::new("hand-back pictures"),
                bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::FlexStart), shrink: Some(0.0), ..default() }),
                crate::chrome::Gap::Tight.class(),
            ))
            .with_children(|row| {
                crate::chrome::row_label(row, crate::editor::READOUT_LABEL, "PICTURES");
                row.spawn(bevy_gooey::fill_column(0.0)).with_children(|col| {
                    if let Some(pair) = &pair {
                        crate::chrome::wrapping_row(col, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::FlexStart).with_children(|both| {
                            for (after, picture, handle) in pair {
                                both.spawn(bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() })).with_children(|one| {
                                    let height = if picture.width == 0 { HAND_BACK_SHOT_WIDTH_PX } else { HAND_BACK_SHOT_WIDTH_PX * picture.height as f32 / picture.width as f32 };
                                    one.spawn((
                                        bevy_gooey::sized(bevy_gooey::Sizing {
                                            width: Some(bevy_gooey::Extent::Px(HAND_BACK_SHOT_WIDTH_PX)),
                                            height: Some(bevy_gooey::Extent::Px(height)),
                                            ..default()
                                        }),
                                        ImageNode::new(handle.clone()),
                                        HandBackShot { after: *after, sha256: picture.sha256.clone() },
                                    ));
                                    crate::chrome::row_value(one, if *after { "AFTER" } else { "BEFORE" }, crate::chrome::ink().dim, ());
                                });
                            }
                        });
                    }
                    crate::chrome::row_value(col, says, crate::chrome::ink().dim, HandBackShotsCaption);
                });
            })
            .id();
        // Right under the answers, the card's first child: the pictures are what the answer is about.
        commands.entity(card).insert_children(1, &[row]);
    }
}

/// **What the card's TAKEN BACK row reads** (#738, UX-07): one clause per id, `id` taken back by who, through which
/// control. Empty when nothing the turn cited has been taken back, and the row is then not drawn.
fn taken_back_says(taken_back: &[serde_json::Value]) -> String {
    taken_back
        .iter()
        .map(|standing| {
            let id = standing.get("id").and_then(|v| v.as_str()).unwrap_or("a change");
            let by = standing.get("by").and_then(|v| v.as_str()).unwrap_or("someone");
            match standing.get("route").and_then(|v| v.as_str()) {
                Some(route) => format!("`{id}` taken back by {by}, {route}"),
                None => format!("`{id}` taken back by {by}"),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// **The card is there while a hand-back waits in the block, and not otherwise.** It says what was made, what the person
/// said, what the agent assumed and where to look, and offers Accept (keep it), the undo of every operation it covers, and
/// Dismiss (keep it, unread). The answer goes the way the modal's goes ([`crate::present::PresentationReply`]).
fn follow_the_hand_back(
    presenting: Res<crate::present::Presenting>,
    blocks: Query<Entity, With<NightShift>>,
    cards: Query<Entity, With<HandBackCard>>,
    mut commands: Commands,
) {
    let waiting = presenting.0.as_ref().filter(|presented| presented.inline && presented.answer.is_none());
    match (waiting, cards.is_empty()) {
        (Some(presented), true) => {
            for block in &blocks {
                let card = commands
                    .spawn((
                        HandBackCard,
                        Name::new("agent hand-back"),
                        (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
                    ))
                    .with_children(|card| {
                        crate::chrome::wrapping_row(card, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Stretch)
                            .with_children(|answers| {
                                for (text, reply) in [
                                    ("Accept".to_owned(), crate::present::Reply::Accept),
                                    (crate::present::undo_label(presented.operation_ids.len()), crate::present::Reply::Undo),
                                    ("Dismiss".to_owned(), crate::present::Reply::Dismiss),
                                ] {
                                    answers.spawn((
                                        button(text),
                                        HandBackAnswer(reply),
                                        observe(move |_: On<Activate>, mut answer: ResMut<crate::present::PresentationReply>| {
                                            answer.0 = Some(reply);
                                        }),
                                    ));
                                }
                            });
                        for (name, text) in [
                            ("MADE", presented.summary.clone()),
                            // **A change that was taken back is its own row** (#738, UX-07): the person checking a turn
                            // has to see that a step they were going to check is gone, and who took it back. It sits
                            // above REPLACED so the rows read in the order the card's steps do — what is gone, then what
                            // was swapped.
                            ("TAKEN BACK", taken_back_says(&presented.taken_back)),
                            // **A replacement is its own row** (#443): the pieces the turn took out, so they never read as additions.
                            ("REPLACED", presented.replaced.join("; ")),
                            ("SAID", presented.specified.join("; ")),
                            ("ASSUMED", presented.inferred.join("; ")),
                            ("CHECK", presented.check.join("; ")),
                        ] {
                            if text.is_empty() {
                                continue;
                            }
                            crate::chrome::rigid_row(card, None, AlignItems::FlexStart)
                                .with_children(|row| {
                                    crate::chrome::row_label(row, crate::editor::READOUT_LABEL, name);
                                    row.spawn(bevy_gooey::fill_column(0.0))
                                        .with_children(|col| {
                                            crate::chrome::row_value(col, text, crate::chrome::ink().text, ());
                                        });
                                });
                        }
                        // **The style lines the work followed** (SG-09, #408): at most `FOLLOWED_SHOWN_MAX` with each line's text and a link that opens it on the
                        // Design page, and a count of the rest. The text is the person's to read here; the state carries only the entries.
                        if !presented.followed.is_empty() {
                            crate::chrome::rigid_row(card, None, AlignItems::FlexStart)
                                .with_children(|row| {
                                    crate::chrome::row_label(row, crate::editor::READOUT_LABEL, "FOLLOWED");
                                    row.spawn((bevy_gooey::fill_column(0.0), crate::chrome::Gap::Tight.class()))
                                        .with_children(|col| {
                                            for followed in presented.followed.iter().take(crate::style_followed::FOLLOWED_SHOWN_MAX) {
                                                crate::chrome::wrapping_row(col, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::Center)
                                                    .with_children(|line| {
                                                        line.spawn((
                                                            button(format!("{}:{}", followed.path, followed.line)),
                                                            FollowedLink { path: followed.path.clone(), line: followed.line },
                                                            observe(open_the_followed_line),
                                                        ));
                                                        crate::chrome::row_value(line, followed.text.trim().to_owned(), crate::chrome::ink().text, ());
                                                    });
                                            }
                                            if let Some(more) = crate::style_followed::more_says(presented.followed.len()) {
                                                crate::chrome::row_value(col, more, crate::chrome::ink().dim, ());
                                            }
                                        });
                                });
                        }
                    })
                    .id();
                // Right under the HAND-BACK line (the heading and the three lines are the block's first four children), where the
                // answers are on screen without scrolling the panel.
                commands.entity(block).insert_children(4, &[card]);
            }
        }
        (None, false) => {
            for card in &cards {
                commands.entity(card).despawn();
            }
        }
        _ => {}
    }
}
