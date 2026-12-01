//! **The inspector: the selection's pose, edited through gooey's reflect inspector** (UI-50, #236).
//!
//! `docs/ui/vision.md` §4 and §8 put the inspector in the right dock, and #236 asks for one thing the
//! hand-built panel does not do: the selection's properties shown by **gooey's reflect inspector**, an
//! edit dispatching the operation that owns that field.
//!
//! # Why a view type, and not `Placed` itself
//!
//! `bevy_gooey::inspector` edits a **reflected component on an entity**. The map's rows live in
//! `blueprint_model::map::Placed`, which is plain data in an engine-free crate (`engine_free.rs`
//! refuses any `bevy` dependency there), so it cannot carry `Reflect` and must not. It is also not what
//! the inspector should write: a placement's pose is changed by `placement_set_pose` and
//! `placement_set_lift`, which own the wrapping, the collision check and the undo step, and a reflected
//! write straight onto a row would be a second path that skips all three.
//!
//! So [`PoseView`] is a **reflected view of the selection's pose**, spawned on one entity of its own; the
//! inspector edits *it*, and `pose_edits_are_operations` turns the change into the operation. That is
//! the same shape `filter.rs` and `anim_tab.rs` already use for their read-only views: the editor's own
//! type, not the crate's, and one writer per fact.
//!
//! # A selection of several pieces
//!
//! The view shows the **primary** (the lock's piece), and a field is **mixed** when another selected piece
//! differs from it there: [`PoseWidget`] carries gooey's `InspectMixed` naming those fields, so the row
//! reads "—" instead of one piece's number. An edit of the facing or the lift is applied to **every**
//! selected piece: one `placement_set_pose` per distinct old facing and tip (a batch is undone by one
//! inverse, so it refuses pieces that were not facing alike, and typing a facing must not change a tip),
//! each taking `ids` for the pieces that share one, and the entries those calls leave are collapsed into
//! one undo step (`EditorState::group_turn`). A
//! position is not edited by typing here, so an `x` or `z` edit of several pieces does nothing.
//!
//! # The panel
//!
//! `spawn_the_block` puts a heading and gooey's `inspector(...)` over the view at the top of the Map
//! door's INSPECTOR panel (the scroll list `MapControlsPane`) while something is selected, and takes it
//! out again when nothing is.
//!
//! # A selected thing's own history (#716, NS-23)
//!
//! Under the pose, **the newest changes that touched the selected piece** are a strip of at most
//! [`HISTORY_STRIP_ROWS`] rows: who made each one, the operation's own one-line result, the note that
//! caused it (#703), **Look** and **Undo**. The rows come from the same index the agent's
//! `blueprint_read_oplog {object}` reads (#712), so a person and an agent see one history of one thing
//! and not two readings of it. Undo on a row is that one line taken back through `crate::present::undo_logged`
//! — the walk of #704 reached one change at a time — so a note's work can be taken back a piece at a
//! time or as one step, and the strip redraws with the undo's own line newest.

use bevy::prelude::*;
use bevy::reflect::Reflect;

use crate::editor::{EditorState, MapControlsPane, TargetLock};
use crate::ops::{self, Ctx, Source};
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::selection::Selection;

/// **The selection's pose, as the reflect inspector edits it.**
///
/// One entity carries it, spawned with [`InspectorPlugin`]. It is written from the map whenever the
/// selection or the map changes, and read *back* only when gooey reports an edit — so the fields are
/// the inspector's state, never the editor's truth.
#[derive(Component, Reflect, Debug, Clone, Copy, PartialEq)]
#[reflect(Component)]
pub struct PoseView {
    /// Where the piece stands, in map metres.
    pub x: f32,
    /// The other floor-plan axis.
    pub z: f32,
    /// The facing, in degrees.
    pub yaw: f32,
    /// The authored lift, in metres, above the height the mount resolves.
    pub lift: f32,
}

impl Default for PoseView {
    fn default() -> Self {
        Self { x: 0.0, z: 0.0, yaw: 0.0, lift: 0.0 }
    }
}

impl PoseView {
    /// The pose of a placement, as the view shows it.
    pub fn of(placed: &blueprint_model::map::Placed) -> Self {
        Self { x: placed.at.0, z: placed.at.1, yaw: placed.yaw, lift: placed.lift }
    }
}

/// The entity the inspector edits, so a system can find it without a second resource.
#[derive(Resource, Default)]
pub struct PoseInspector(pub Option<Entity>);

/// **The block in the INSPECTOR panel**: a heading and the reflect inspector. Drawn only while something
/// is selected, so an empty selection does not show a row of zeroes.
#[derive(Component)]
pub struct PoseBlock;

/// **gooey's reflect inspector over the view.** Its `InspectMixed` names the fields on which the selected
/// pieces differ, and an edit made in it arrives as an `InspectorChange` on this entity.
#[derive(Component)]
pub struct PoseWidget;

/// The fields of [`PoseView`] a mixed selection can differ on, by reflect path.
const POSE_FIELDS: [&str; 4] = ["x", "z", "yaw", "lift"];

/// Two floats are the same pose value when they are within a hair, so a float written and read back
/// is not "mixed" with itself.
const SAME_POSE_EPSILON: f32 = 1e-4;

pub struct InspectorPlugin;

impl Plugin for InspectorPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<PoseView>()
            .init_resource::<PoseInspector>()
            .init_resource::<crate::oplog_index::FootprintIndex>()
            .add_systems(OnEnter(Screen::Editor), spawn_the_view.after(crate::chrome::FrameSystems))
            .add_systems(
                Update,
                (mirror_the_selection, draw_the_history)
                    .chain()
                    .run_if(in_state(Screen::Editor)),
            )
            .add_observer(pose_edits_are_operations)
            .add_observer(on_history_look)
            .add_observer(on_history_undo);
    }
}

/// **How many rows the selected thing's history shows** (#716): the issue's own number, seven under P6's
/// budget — enough for the morning's work on one wall and short enough to read without scrolling.
pub const HISTORY_STRIP_ROWS: usize = 7;

/// **How tall a strip row's controls are**, in logical pixels: the skin's `bar_h` token, but never under
/// `bevy_gooey::MIN_TARGET_PX` (24 px, WCAG 2.2 SC 2.5.8).
///
/// The bar's height and the target floor are two facts, and the strip is a target: a sheet that shrinks
/// `bar_h` under the floor would reopen the defect NS-23 fixed (`docs/ui/target-allow.yaml` lists the
/// chips that are 23 px), so the floor is a *floor* and not a coincidence of the skin.
fn history_button_h() -> f32 {
    crate::style::metrics().layout.bar_h.max(bevy_gooey::MIN_TARGET_PX)
}

/// **One row of the strip**: what the log said about one line, in the words a person reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRow {
    /// The log line's id, which is what Undo names and what a Look asks the operation with.
    pub operation_id: String,
    /// **The log line's own `seq`**, so a Look on an agent's row moves the "since you looked" cursor the
    /// same way a follow landing on that change does (NS-16, #724). One seam, not a second.
    pub seq: u64,
    /// The operation's own name, as the registry and the log write it.
    pub operation: String,
    /// **Who did it**, `human` for a person at the keyboard and `agent` for one over a door.
    pub actor: String,
    /// A one-line result: the operation and what it did (`placement_move: moved site/wall@0 to (3.0, 2.5)`).
    pub result: String,
    /// The note that caused it, when the line was written under one (#703).
    pub note: Option<String>,
    /// **The whole log line**, so the row's Look asks the operation with exactly what the change was
    /// called with — the same parameters the Agent workspace's Look hands it.
    pub params: serde_json::Value,
}

/// **One row's text**, found by name in a test that reads what is on screen.
#[derive(Component)]
pub struct HistoryStripRow;

/// **Look on one row**: frames what that line touched, through the same follow and reveal the Agent
/// workspace's Look asks for (`crate::agent_view::AgentChangeLook`).
#[derive(Component, Clone)]
pub struct InspectorHistoryLook {
    pub operation: String,
    pub params: serde_json::Value,
    /// **The row's log line**, when it is an agent's: a person's own row is not something the Night Shift
    /// did, so it carries `None` and a Look on it moves no cursor (NS-16, #724).
    pub seq: Option<u64>,
    /// **The row's own words**, which the follow's chip says when it goes there and a refusal quotes:
    /// a Look that carried none read "went to the agent's change: " with nothing after the colon, and a
    /// person's own row was called the agent's.
    pub text: String,
}

/// **Undo on one row**: takes that one change back through the log.
#[derive(Component, Clone)]
pub struct InspectorHistoryUndo {
    pub operation_id: String,
}

/// **Draw the strip when the selection, its history or the block moved**, and only then: the rows are
/// compared first, so a settled selection costs one index look and no rebuild. The strip is a child of
/// the pose block ([`PoseBlock`]), which is up while something is selected and stands at the top of the
/// panel.
///
/// **The drawn state is keyed by the block entity**, not by the piece alone: a workspace switch rebuilds
/// the Map door, so the block a person comes back to is a new one with no rows, and a key of the piece
/// alone would leave that fresh block with its heading and nothing under it until the history moved.
#[allow(clippy::too_many_arguments)]
fn draw_the_history(
    mut commands: Commands,
    open: Option<Res<OpenMap>>,
    lock: Option<Res<TargetLock>>,
    selection: Option<Res<Selection>>,
    project: Option<Res<Project>>,
    // **Taken only when a piece is selected**: a `ResMut` marks the resource changed on every run, and
    // a frame that draws no strip would still touch the index the query shares — a write nobody reads.
    mut index: Option<ResMut<crate::oplog_index::FootprintIndex>>,
    blocks: Query<Entity, With<PoseBlock>>,
    rows: Query<Entity, With<HistoryStripRow>>,
    mut drawn: Local<DrawnHistory>,
) {
    let (Some(open), Some(lock), Some(project)) = (open, lock, project) else { return };
    let ids = selected_ids(&lock, selection.as_deref(), &open);
    // **Nothing selected is nothing to show**: the pose block goes, and the strip with it.
    let Some(primary) = ids.first() else {
        for row in &rows {
            commands.entity(row).despawn();
        }
        drawn.what = None;
        return;
    };
    let Some(block) = blocks.iter().next() else { return };
    let Some(index) = index.as_mut() else { return };
    let asked = crate::oplog_index::Object::Placement(primary.clone());
    let Ok(entries) = index.history_of(&project, &asked) else { return };
    let want: Vec<HistoryRow> = entries
        .iter()
        .rev()
        .take(HISTORY_STRIP_ROWS)
        .map(|e| HistoryRow {
            operation_id: e.operation_id.clone(),
            seq: e.seq,
            operation: e.op.clone(),
            actor: match e.source {
                crate::ops::Source::Human => "human".to_owned(),
                crate::ops::Source::Agent => "agent".to_owned(),
            },
            result: match e.result.as_deref().filter(|r| !r.is_empty()) {
                Some(result) => format!("{}: {result}", e.op),
                None => e.op.clone(),
            },
            note: e.note.clone(),
            params: e.params.clone(),
        })
        .collect();
    if drawn.what.as_ref() == Some(&(block, primary.clone(), want.clone())) {
        return;
    }
    drawn.what = Some((block, primary.clone(), want.clone()));
    // **The rows only**: the heading stays, so the block does not blink when the log grows.
    for row in &rows {
        commands.entity(row).despawn();
    }
    commands.entity(block).with_children(|block| {
        if want.is_empty() {
            crate::chrome::row_value(block, "Nothing has changed this yet", crate::chrome::ink().dim, HistoryStripRow);
        }
        for row in &want {
            crate::chrome::gapped_row(block, Some(crate::chrome::Gap::Tight), crate::chrome::NO_MARGIN, AlignItems::FlexStart)
                .with_children(|r| {
                    r.spawn(bevy_gooey::fill_column(0.0)).with_children(|col| {
                        let line = match &row.note {
                            Some(note) => format!("{} · {} · under note {note}", row.actor, row.result),
                            None => format!("{} · {}", row.actor, row.result),
                        };
                        crate::chrome::row_value(col, line, crate::chrome::ink().text, HistoryStripRow);
                    });
                    // **The skin's target height**, so the audit sees them at `bar_h` and not at
                    // gooey's default: NS-23 adds two targets a row and neither may be under 24 px.
                    let sized = bevy_gooey::Sizing {
                        width: None,
                        height: Some(bevy_gooey::Extent::Px(history_button_h())),
                        ..default()
                    };
                    r.spawn((
                        bevy_gooey::button("Look"),
                        sized,
                        InspectorHistoryLook {
                            operation: row.operation.clone(),
                            params: row.params.clone(),
                            // **Only an agent's row moves the cursor**: a person's own change is not one the
                            // Night Shift made, and it is not what the cue counts (NS-16, #724).
                            seq: (row.actor == "agent").then_some(row.seq),
                            text: row.result.clone(),
                        },
                    ));
                    r.spawn((
                        bevy_gooey::button("Undo"),
                        sized,
                        InspectorHistoryUndo { operation_id: row.operation_id.clone() },
                    ));
                });
        }
    });
}

/// What the strip last drew: **the block it drew into**, the piece and its rows, so a frame that changed
/// none of them rebuilds nothing and a rebuilt block is drawn into afresh.
#[derive(Default)]
struct DrawnHistory {
    what: Option<(Entity, String, Vec<HistoryRow>)>,
}

/// **Look on a row** asks the same frame the Agent workspace's Look does, by handing the row's own
/// operation and parameters to the one path that decides between the follow and the reveal.
fn on_history_look(activate: On<bevy_gooey::Activate>, looks: Query<&InspectorHistoryLook>, mut pending: Option<ResMut<crate::agent_view::PendingLook>>) {
    let Ok(look) = looks.get(activate.entity) else { return };
    let Some(pending) = pending.as_mut() else { return };
    pending.ask(crate::agent_view::AgentChangeLook {
        operation: look.operation.clone(),
        params: look.params.clone(),
        text: look.text.clone(),
        // **An agent's row is that agent change** (NS-16, #724), so its `seq` goes through the same seam
        // the follow's landing uses and the cue stops counting it. A person's own row carries none.
        seq: look.seq,
    });
    // The Map is where the frame is drawn; the pending Look survives the switch (a `Session` resource).
}

/// **Undo on a row** takes that one change back, or says on the status line why the log refuses.
fn on_history_undo(
    activate: On<bevy_gooey::Activate>,
    undos: Query<&InspectorHistoryUndo>,
    mut project: Option<ResMut<Project>>,
    mut open: Option<ResMut<OpenMap>>,
    mut state: Option<ResMut<EditorState>>,
    mut due: Option<ResMut<crate::watch::Due>>,
) {
    let Ok(InspectorHistoryUndo { operation_id }) = undos.get(activate.entity) else { return };
    let (Some(project), Some(open), Some(state)) = (project.as_mut(), open.as_mut(), state.as_mut()) else { return };
    // **The one mechanism a note's walk and this row both use** (#704, #716): an undo that stands on
    // the caller's own footprint guard, not on the map-wide "a newer change exists" check. The guard is
    // the footprint index of #712, and it **refuses a later line it cannot place** — a fill, a style
    // edit — because an unknown footprint might be on the same ground; a later line on another piece is
    // let past, which is what makes Undo on one row a change and not the whole map.
    let mut index = crate::oplog_index::FootprintIndex::default();
    if let Some((blocker, what)) = match index.blocking_later(project, operation_id) {
        Ok(found) => found,
        Err(refusal) => {
            state.status.problem(refusal.0);
            return;
        }
    } {
        state.status.problem(format!(
            "`{operation_id}` was not taken back: later change `{blocker}` touched {what}, so putting this one back would overwrite it. Undo `{blocker}` first."
        ));
        return;
    }
    let mut ctx = Ctx {
        project: Some(project.clone()),
        open: Some(std::mem::replace(open, crate::project::OpenMap::new(blueprint_model::map::Map::default(), std::path::PathBuf::new()))),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        ..Ctx::default()
    };
    let undone = crate::ops::undo_under_its_own_guard_by(&mut ctx, operation_id, crate::ops::route::HISTORY_STRIP);
    if let Some(fresh) = ctx.open.take() {
        **open = fresh;
    }
    crate::editor::carry_changes(project, &mut ctx);
    match undone {
        Ok((_, crate::ops::Applied::Done { operation_id: wrote, outcome, .. })) => {
            state.record_logged(wrote, outcome.summary, false);
            state.status.note(format!("took back `{operation_id}`"));
        }
        Ok((_, crate::ops::Applied::Refused(e))) | Err(e) => state.status.problem(e.0),
    }
    if let Some(due) = due.as_mut() {
        due.map_replaced = true;
    }
}

/// **The inspector's own entity.** It is not a panel: the panel that shows it is built elsewhere, and
/// this is the value it reflects.
fn spawn_the_view(mut commands: Commands, mut slot: ResMut<PoseInspector>) {
    let entity = commands.spawn((Name::new("PoseInspector"), PoseView::default())).id();
    slot.0 = Some(entity);
}

/// **The block goes into the Map door's INSPECTOR panel while something is selected**, first among the
/// panel's rows so it is on screen without scrolling, and goes out again when nothing is. It is not kept
/// hidden: a hidden gooey inspector is still a set of entities (its number fields carry `TextHint`), and
/// the screens that find "the one search box" by that component would find the wrong one.
fn spawn_the_block(commands: &mut Commands, pane: Entity, view: Entity) {
    let block = commands
        .spawn((
            PoseBlock,
            Name::new("pose block"),
            (bevy_gooey::column(0.0), crate::chrome::Gap::Tight.class()),
        ))
        .with_children(|block| {
            crate::chrome::list_heading(block, "POSE");
            block.spawn((
                PoseWidget,
                Name::new("pose inspector"),
                bevy_gooey::inspector(bevy_gooey::InspectTarget::component::<PoseView>(view)),
                bevy_gooey::InspectMixed::default(),
            ));
            // **The selected thing's own history** (#716), a heading now and its rows drawn when the
            // selection or the log moves: a block that is rebuilt every frame would lose the pointer.
            crate::chrome::list_heading(block, "HISTORY");
        })
        .id();
    commands.entity(pane).insert_children(0, &[block]);
}

/// **The selected pieces, primary first**: the selection when it holds the lock's piece, else the lock's
/// piece alone. A piece that left the map is not in it.
fn selected_ids(lock: &TargetLock, selection: Option<&Selection>, open: &OpenMap) -> Vec<String> {
    let Some(primary) = lock.placement_id().map(str::to_owned) else { return Vec::new() };
    let mut ids: Vec<String> = selection
        .map(|s| s.ids().to_vec())
        .filter(|ids| ids.first() == Some(&primary))
        .unwrap_or_else(|| vec![primary]);
    ids.retain(|id| open.map.placements.iter().any(|p| p.id == *id));
    ids
}

/// **The fields follow the selection.** The locked placement (else the only one selected, else nothing)
/// is what the inspector shows; the view is written only when it differs, so a settled selection costs
/// a comparison. With several pieces selected, the fields on which they differ are named to gooey as
/// mixed, and the block exists only while something is selected.
#[allow(clippy::too_many_arguments)]
fn mirror_the_selection(
    open: Option<Res<OpenMap>>,
    lock: Option<Res<TargetLock>>,
    selection: Option<Res<Selection>>,
    slot: Res<PoseInspector>,
    mut views: Query<&mut PoseView>,
    blocks: Query<Entity, With<PoseBlock>>,
    panes: Query<Entity, With<MapControlsPane>>,
    mut widgets: Query<(Entity, Option<&bevy_gooey::InspectMixed>), With<PoseWidget>>,
    mut commands: Commands,
) {
    let (Some(open), Some(lock)) = (open, lock) else { return };
    let ids = selected_ids(&lock, selection.as_deref(), &open);
    if ids.is_empty() {
        for block in &blocks {
            commands.entity(block).despawn();
        }
    } else if blocks.is_empty()
        && let (Some(view), Ok(pane)) = (slot.0, panes.single())
    {
        spawn_the_block(&mut commands, pane, view);
    }
    let Some(primary) = ids.first().and_then(|id| open.map.placements.iter().find(|p| p.id == *id)) else { return };
    let want = PoseView::of(primary);
    for mut view in &mut views {
        if *view != want {
            *view = want;
        }
    }
    let mixed: Vec<String> = POSE_FIELDS
        .iter()
        .filter(|field| {
            ids.iter().skip(1).filter_map(|id| open.map.placements.iter().find(|p| p.id == *id)).any(|other| {
                let other = PoseView::of(other);
                let (a, b) = match **field {
                    "x" => (want.x, other.x),
                    "z" => (want.z, other.z),
                    "yaw" => (want.yaw, other.yaw),
                    _ => (want.lift, other.lift),
                };
                (a - b).abs() > SAME_POSE_EPSILON
            })
        })
        .map(|field| (*field).to_owned())
        .collect();
    for (widget, now) in &mut widgets {
        if now.map(|m| &m.0) != Some(&mixed) {
            commands.entity(widget).insert(bevy_gooey::InspectMixed(mixed.clone()));
        }
    }
}

/// The selected pieces that face one way (`yaw_bits` is the facing's bit pattern, so equal means equal) and are tipped
/// alike: one `placement_set_pose` can take them together and one inverse can put them back.
struct SameStance {
    yaw_bits: u32,
    tip: [u8; 2],
    ids: Vec<String>,
}

/// **An edit of the view is the operation that owns it.**
///
/// `placement_set_pose` carries the facing and the tip together, and `placement_set_lift` the lift: the
/// view has no tip field yet, so a pose edit keeps each piece's own tip as it is. One edit is one
/// dispatch per distinct old facing and tip (one, for pieces that stand the same way) and therefore one undo step,
/// exactly as the key that does the same thing; several pieces' entries are collapsed into one.
///
/// **The map goes through `open`**, not read from disk: a dispatch with an empty `open` resolves the
/// placement against the file, so an edit made between two saves would be refused or applied to the
/// wrong row. The editor's own note dispatch takes the same care (`editor::dispatch_note`).
#[allow(clippy::too_many_arguments)]
fn pose_edits_are_operations(
    change: On<bevy_gooey::InspectorChange>,
    inspectors: Res<PoseInspector>,
    widgets: Query<(), With<PoseWidget>>,
    views: Query<&PoseView>,
    project: Option<Res<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
    lock: Option<Res<TargetLock>>,
    selection: Option<Res<Selection>>,
    due: Option<ResMut<crate::watch::Due>>,
) {
    let (Some(project), Some(mut open), Some(mut state), Some(lock)) = (project, open, state, lock)
    else {
        return;
    };
    // The change is on the view (a test, or a host that edits it directly) or on gooey's inspector over it.
    let ours = inspectors.0 == Some(change.entity) || widgets.contains(change.entity);
    let Some(view_entity) = inspectors.0.filter(|_| ours) else { return };
    let Ok(view) = views.get(view_entity) else { return };
    let ids = selected_ids(&lock, selection.as_deref(), &open);
    if ids.is_empty() {
        return;
    }
    let lift_edit = change.path.ends_with("lift");
    let facing_edit = change.path.ends_with("yaw");
    // A position is not typed in here, and a batch never moves pieces: only a facing or a lift is applied to a set.
    if ids.len() > 1 && !(lift_edit || facing_edit) {
        return;
    }
    // (operation, its parameters, what to say if it is refused)
    let mut calls: Vec<(&'static str, serde_json::Value, String)> = Vec::new();
    if lift_edit {
        for id in &ids {
            calls.push(("placement_set_lift", serde_json::json!({ "id": id, "lift": view.lift }), format!("lift {id}")));
        }
    } else {
        // **One call per distinct old facing and tip.** A batch is undone by one inverse, so
        // `placement_set_pose` refuses pieces that were not facing the same way; and a typed facing must
        // never change how a piece is tipped, so each group keeps its own tip. The calls are one act
        // again below, in one undo step.
        let mut by_pose: Vec<SameStance> = Vec::new();
        for id in &ids {
            let Some(placed) = open.map.placements.iter().find(|p| p.id == *id) else { continue };
            let (yaw_bits, tip) = (placed.yaw.to_bits(), [placed.tip.0, placed.tip.1]);
            match by_pose.iter_mut().find(|g| g.yaw_bits == yaw_bits && g.tip == tip) {
                Some(group) => group.ids.push(id.clone()),
                None => by_pose.push(SameStance { yaw_bits, tip, ids: vec![id.clone()] }),
            }
        }
        for SameStance { tip, ids: group, .. } in by_pose {
            let (params, phrase) = match group.as_slice() {
                [one] => (serde_json::json!({ "id": one, "yaw": view.yaw, "tip": tip }), format!("turn {one}")),
                many => (serde_json::json!({ "ids": many, "yaw": view.yaw, "tip": tip }), format!("turn {} pieces", many.len())),
            };
            calls.push(("placement_set_pose", params, phrase));
        }
    }
    let mut logged: Vec<String> = Vec::new();
    let mut drawn_stale = false;
    for (name, params, phrase) in calls {
        let mut ctx = Ctx {
            view: None,
            trust_file: None, decisions: None,
            project: Some(project.clone()),
            open: Some(std::mem::replace(
                &mut *open,
                OpenMap::new(blueprint_model::map::Map::default(), std::path::PathBuf::new()),
            )),
            source: Source::Human,
            root: None,
            session: ops::session_id(),
            proposal: None,
        };
        let outcome = ops::dispatch(&mut ctx, name, &params);
        if let Some(fresh) = ctx.open.take() {
            *open = fresh;
        }
        match outcome {
            Ok(ops::Applied::Done { outcome, operation_id, .. }) => {
                // **One edit is one undo step**, on the stack Cmd+Z walks: the same line every other
                // dispatch site records (`editor::dispatch_note`), so an inspector edit is not a change
                // the history never saw.
                state.status.note(outcome.summary.clone());
                drawn_stale |= outcome.saved;
                logged.push(operation_id.clone());
                state.record_logged(operation_id, outcome.summary, false);
            }
            Ok(ops::Applied::Refused(e)) | Err(e) => {
                state.status.raise(&format!("cannot {phrase}: "), e.problem())
            }
        }
    }
    // Several calls are still one act: Cmd+Z takes the whole edit back.
    state.group_turn(&logged);
    // **The pieces on screen are drawn again**, by the one flag that means "the map changed under the
    // entities": the map is the data, and without this the inspector said 90 while the sofa kept
    // facing the way it did (`editor::redraw_the_map`, the path every other operation's change takes).
    if drawn_stale && let Some(mut due) = due {
        due.map_replaced = true;
    }
}
