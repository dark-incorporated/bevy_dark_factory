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
use bevy_gooey::{ViewApp as _, ViewCall, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::editor::EditorState;
use crate::project::{OpenMap, Project};
use crate::undo_ask::{self, PendingAsk};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// **The block's container for these rows**: a node of [`crate::night_shift`]'s view, which mounts the rows' own view in it
/// (`src/views/undo_ask_view.yaml`).
#[derive(Component, Default)]
pub struct UndoAskRows;

/// **What the rows follow**: the log's stamp when it was last read, the questions it held, and the answers pressed and not yet written.
#[derive(Resource, Default)]
pub struct UndoAsks {
    stamp: Option<(u64, Option<std::time::SystemTime>)>,
    /// The questions standing now, oldest first.
    pub pending: Vec<PendingAsk>,
    answers: Vec<(String, &'static str)>,
}

/// The view the rows are drawn from.
const ROWS_VIEW: &str = "undo_ask_view";

/// **What the module says in Rust**: the status line's refusal. The rows' own words are the view's.
const CANNOT_ANSWER: Word = Word("undo_ask_view.cannot_answer(why)");
/// **And the line the view draws through `!Format`**, which the ratchet that every word is drawn somewhere cannot read: named here, so a file that
/// lost a placeholder of it is refused on load.
const TABLE_LINE: Word = Word("undo_ask_view.table_line(id,op,who,said)");
const REQUIRED_WORDS: &[Word] = &[CANNOT_ANSWER, TABLE_LINE];

/// **The plugin**: the systems, in the order an answer travels, the rows' source and the verb that answers.
pub struct UndoAskViewPlugin;

impl Plugin for UndoAskViewPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<UndoAskRows>("undo_ask_view_rows");
        app.add_view_source("undo_ask_view_asks", asks_state);
        app.add_view_verb("undo_ask_view_answer", answer);
        app.init_resource::<UndoAsks>().add_systems(
            Update,
            (write_the_answers, read_the_log, mount_the_rows.after(crate::view_host::sync_views).before(ViewSet::Bind)).chain(),
        );
    }
}

/// **Mount the rows' view in each container the block spawns**, from `Update` after the views are read: a root spawned before any view
/// is read is never built. The view's column is the container's one child.
fn mount_the_rows(mut commands: Commands, containers: Query<Entity, Added<UndoAskRows>>) {
    for container in &containers {
        commands.spawn((ViewRoot { view: ROWS_VIEW.to_owned() }, crate::view_widgets::mount_node(), ChildOf(container)));
    }
}

/// **What the rows read**: a row per question, each with its table.
fn asks_state(asks: Res<UndoAsks>) -> Value {
    let rows: Vec<Value> = asks
        .pending
        .iter()
        .map(|ask| {
            let lines: Vec<Value> = ask
                .table
                .rows
                .iter()
                .enumerate()
                .map(|(n, line)| json!({ "n": n, "id": line.operation_id, "op": line.op, "who": line.who, "said": line.said }))
                .collect();
            json!({ "target": ask.target, "question": ask.question, "has_question": !ask.question.is_empty(), "no_question": ask.question.is_empty(), "lines": lines })
        })
        .collect();
    json!({ "rows": rows })
}

/// **An answer's button was pressed**: the answer is queued, and [`write_the_answers`] writes it.
fn answer(call: In<ViewCall>, mut asks: ResMut<UndoAsks>) -> Result<(), String> {
    let target = call.args.get("target").and_then(Value::as_str).ok_or("the answer names no change")?.to_owned();
    let answer = match call.args.get("answer").and_then(Value::as_str) {
        Some(undo_ask::YES) => undo_ask::YES,
        Some(undo_ask::NO) => undo_ask::NO,
        other => return Err(format!("`{other:?}` is not an answer to the agent's question")),
    };
    asks.answers.push((target, answer));
    Ok(())
}

/// **Write the answers pressed**, each as a person's `undo_answer`, and ask for the log to be read again.
fn write_the_answers(
    mut asks: ResMut<UndoAsks>,
    project: Option<Res<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
    words: Res<Words>,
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
            Ok(crate::ops::Applied::Refused(e)) | Err(e) => words.format(CANNOT_ANSWER, &[("why", e.0.as_str())]),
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
