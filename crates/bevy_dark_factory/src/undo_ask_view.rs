//! **The AGENT block's row for an agent's question about an undo** (#744, UX-10): what the agent asks, a table of the
//! lines the undo would take with who made each, and the **Yes** and **No** that answer it.
//!
//! The row is read off the oplog ([`crate::undo_ask::pending`]) — there is no second store of questions — and is
//! redrawn only when the log's size or modification time moves, while the block is on screen. An answer is the
//! person's `undo_answer` dispatched through the registry as a person, so the button and an agent's refused attempt to
//! answer meet the same operation. The answer is not put on the undo stack: it takes nothing back and there is nothing
//! for Cmd+Z to take back.
//!
//! An unanswered question holds the agent's undo, and a person who never opens the block never answers it. That
//! is the rule (the agent waits), not a gap; surfacing a waiting question while the block is closed is the cue
//! chip's job, which this row does not take.
//!
//! Research: Yoon & Myers (2015, 10.1109/icse.2015.43) show the conflict once and let the person choose; the table is that
//! one place.

use bevy::prelude::*;
use bevy_gooey::{Activate, button, observe};

use crate::editor::EditorState;
use crate::project::{OpenMap, Project};
use crate::undo_ask::{self, PendingAsk};

/// **The block's container for these rows**, spawned by [`crate::night_shift::spawn_the_block`].
#[derive(Component)]
pub struct UndoAskRows;

/// One drawn row: the question about this change.
#[derive(Component)]
pub struct UndoAskRow {
    /// The change the question is about.
    pub target: String,
}

/// **An answer's button**: which change, and which answer it gives.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct UndoAskButton {
    /// The change the question is about.
    pub target: String,
    /// [`undo_ask::YES`] or [`undo_ask::NO`].
    pub answer: &'static str,
}

/// **What the rows follow**: the log's stamp when it was last read, the questions it held, and the answers pressed and not yet written.
#[derive(Resource, Default)]
pub struct UndoAsks {
    stamp: Option<(u64, Option<std::time::SystemTime>)>,
    /// The questions standing now, oldest first.
    pub pending: Vec<PendingAsk>,
    answers: Vec<(String, &'static str)>,
}

/// What a container last drew, so an unchanged list is not respawned.
#[derive(Component, PartialEq)]
struct Drawn(Vec<PendingAsk>);

/// **The plugin**: the three systems, in the order an answer travels.
pub struct UndoAskViewPlugin;

impl Plugin for UndoAskViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UndoAsks>()
            .add_systems(Update, (write_the_answers, read_the_log, follow_the_rows).chain());
    }
}

/// **Write the answers pressed**, each as a person's `undo_answer`, and ask for the log to be read again.
fn write_the_answers(
    mut asks: ResMut<UndoAsks>,
    project: Option<Res<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
) {
    if asks.answers.is_empty() {
        return;
    }
    let answers = std::mem::take(&mut asks.answers);
    asks.stamp = None;
    let (Some(project), Some(mut open)) = (project, open) else { return };
    let mut state = state;
    for (target, answer) in answers {
        let mut ctx = crate::ops::Ctx {
            project: Some((*project).clone()),
            open: Some(std::mem::replace(&mut *open, OpenMap::new(blueprint_model::map::Map::default(), std::path::PathBuf::new()))),
            source: crate::ops::Source::Human,
            session: crate::ops::session_id(),
            ..crate::ops::Ctx::default()
        };
        let outcome = crate::ops::dispatch(&mut ctx, undo_ask::ANSWER, &serde_json::json!({"operation_id": target, "answer": answer}));
        if let Some(fresh) = ctx.open.take() {
            *open = fresh;
        }
        let said = match outcome {
            Ok(crate::ops::Applied::Done { outcome, .. }) => outcome.summary,
            Ok(crate::ops::Applied::Refused(e)) | Err(e) => format!("cannot answer the agent: {}", e.0),
        };
        if let Some(state) = state.as_deref_mut() {
            state.status.note(said);
        }
    }
}

/// **Read the log for the questions standing**, while the block is on screen and only when the file moved.
fn read_the_log(project: Option<Res<Project>>, mut asks: ResMut<UndoAsks>, containers: Query<(), With<UndoAskRows>>) {
    if containers.is_empty() {
        return;
    }
    let Some(project) = project else {
        if !asks.pending.is_empty() {
            asks.pending.clear();
        }
        asks.stamp = None;
        return;
    };
    let meta = std::fs::metadata(crate::ops::oplog_path(&project)).ok();
    let stamp = (meta.as_ref().map_or(0, std::fs::Metadata::len), meta.and_then(|m| m.modified().ok()));
    if asks.stamp == Some(stamp) {
        return;
    }
    asks.stamp = Some(stamp);
    let now = undo_ask::pending(&project);
    if asks.pending != now {
        asks.pending = now;
    }
}

/// **A row per question**, each with its table and its two answers.
fn follow_the_rows(
    mut commands: Commands,
    asks: Res<UndoAsks>,
    lists: Query<(Entity, Option<&Drawn>), With<UndoAskRows>>,
    rows: Query<Entity, With<UndoAskRow>>,
) {
    for (list, drawn) in &lists {
        if drawn.is_some_and(|d| d.0 == asks.pending) {
            continue;
        }
        for row in &rows {
            commands.entity(row).try_despawn();
        }
        commands.entity(list).insert(Drawn(asks.pending.clone())).with_children(|list| {
            for ask in &asks.pending {
                spawn_a_row(list, ask);
            }
        });
    }
}

fn spawn_a_row(list: &mut ChildSpawnerCommands, ask: &PendingAsk) {
    list.spawn((
        UndoAskRow { target: ask.target.clone() },
        Name::new(format!("undo ask {}", ask.target)),
        (bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() }), crate::chrome::Gap::Tight.class()),
    ))
    .with_children(|row| {
        let said = if ask.question.is_empty() { "The agent asks to take back this change." } else { ask.question.as_str() };
        row.spawn((
            Text::new(said),
            TextColor(crate::chrome::ink().text),
            crate::chrome::typed(crate::chrome::text::BODY),
            crate::chrome::text_keeps_its_width(),
            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
        ));
        // The table: each line the undo would take, and who made it.
        for line in &ask.table.rows {
            row.spawn((
                Text::new(format!("{}  {}  by {}  {}", line.operation_id, line.op, line.who, line.said)),
                TextColor(crate::chrome::ink().dim),
                crate::chrome::typed(crate::chrome::text::LABEL),
                crate::chrome::text_keeps_its_width(),
                TextLayout::new(Justify::Left, LineBreak::WordBoundary),
            ));
        }
        crate::chrome::rigid_row(row, Some(crate::chrome::Gap::Tight), AlignItems::Stretch).with_children(|buttons| {
            for (words, answer) in [("Yes, take it back", undo_ask::YES), ("No, leave it", undo_ask::NO)] {
                let target = ask.target.clone();
                buttons.spawn((
                    button(words),
                    UndoAskButton { target: target.clone(), answer },
                    observe(move |_: On<Activate>, mut asks: ResMut<UndoAsks>| asks.answers.push((target.clone(), answer))),
                ));
            }
        });
    });
}
