//! **The agent asks before it undoes a person's edit, and does not ask for its own** (#744, UX-10).
//!
//! An agent's undo by id took a person's line without a word, and `edit.undo` over `blueprint/run_command` pressed the person's own
//! Cmd+Z: a second door past the fence an untargeted undo already stands behind. Tanagra waits for the designer to edit the level
//! rather than override the person (Smith et al. 2010, 10.1145/1822348.1822376); Azurite's dialog lets the user choose when a chunk
//! conflicts (Yoon & Myers 2015, 10.1109/icse.2015.43); an undo system warns the user where commands do not commute (Abowd & Dix
//! 1992, 10.1016/0953-5438(92)90021-7); and almost half of Nuss's respondents expected an undo to be confirmed first.
//!
//! # What is proved
//!
//! 1. **An agent's undo by id of a person's placement changes nothing until asked**: refused, the refusal says to ask, and an
//!    `undo_ask` that nobody has answered changes nothing either. A person's yes lets it through; a no leaves the piece.
//! 2. **`edit.undo` from the agent over a person's newest entry is held the same way**, and the claim that it presses the person's
//!    own Cmd+Z is measured here rather than inferred: before the fence it took the person's placement.
//! 3. **The agent's undo of its own line needs no ask**, by id and by `edit.undo`.
//! 4. **The answer is the person's**: an agent's `undo_answer` is refused, and answers nothing.

use bevy::prelude::*;
use bevy_dark_factory::editor::{self, EditorState};
use bevy_dark_factory::undo_ask;
use bevy_dark_factory::ops::{self, Applied, Entry, Source, oplog_path};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn editor_app(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("undo_ask_{tag}_{}", std::process::id()))
        .descriptor("crate", "alpha")
        .descriptor("lamp", "alpha")
        .side(16.0)
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    updates(&mut app, 8);
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// The agent applies one operation, over the door an agent has.
fn agent_apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(app, "blueprint/operation_apply", json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// **The person places a piece and then moves it**: the click's commit leaves one undo entry and no line (a placement is not
/// logged), and the drop is a logged change of the person's, `placement_move`, which is the line an agent could name. Returns the
/// piece's id and the move's line.
fn the_person_moves(app: &mut App, descriptor: &str, from: (f32, f32), to: (f32, f32)) -> (String, String) {
    editor::place_for_test(app.world_mut(), descriptor, from);
    updates(app, 2);
    let id = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .rev()
        .find(|p| p.descriptor == descriptor)
        .unwrap_or_else(|| panic!("the click placed no `{descriptor}`"))
        .id
        .clone();
    editor::drop_for_test(app.world_mut(), &id, to);
    updates(app, 2);
    let line = log(app)
        .into_iter()
        .rev()
        .find(|e| e.outcome == "applied" && e.source == Source::Human && e.op == "placement_move" && e.undoes.is_none())
        .unwrap_or_else(|| panic!("the person's move left no line in the log"));
    (id, line.operation_id)
}

fn log(app: &App) -> Vec<Entry> {
    ops::read_entries(&oplog_path(app.world().resource::<Project>()))
}

/// Where the piece `id` stands now.
fn at(app: &App, id: &str) -> (f32, f32) {
    app.world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no piece `{id}` on the map"))
        .at
}

/// The agent's undo by id, applied for real (the raw door defaults to a preview).
fn agent_undo(app: &mut App, id: &str) -> Value {
    call(app, "blueprint/operation_undo", json!({"operation_id": id, "dry_run": false}))
}

/// **The person answers**, as the AGENT block's button does: `undo_answer`, dispatched as the person.
fn the_person_answers(app: &mut App, target: &str, answer: &str) -> Result<String, String> {
    let mut ctx = ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        source: Source::Human,
        session: "person".to_owned(),
        ..ops::Ctx::default()
    };
    match ops::dispatch(&mut ctx, "undo_answer", &json!({"operation_id": target, "answer": answer})) {
        Ok(Applied::Done { outcome, .. }) => Ok(outcome.summary),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

fn refusal(answer: &Value) -> String {
    assert_eq!(answer["outcome"], json!("refused"), "expected a refusal, got {answer}");
    answer["refusal"].as_str().or_else(|| answer["why"].as_str()).unwrap_or_default().to_owned()
}

const FROM: (f32, f32) = (4.0, 4.0);
const TO: (f32, f32) = (8.0, 8.0);

/// **The agent's undo by id of a person's change changes nothing until asked; a yes undoes it; a no leaves it.**
#[test]
fn an_undo_by_id_of_a_persons_move_waits_for_the_persons_yes() {
    let mut app = editor_app("by_id");
    let (piece, moved) = the_person_moves(&mut app, "crate", FROM, TO);
    assert_eq!(at(&app, &piece), TO);

    // Not asked: refused, naming the way through, and the piece stays where the person put it.
    let why = refusal(&agent_undo(&mut app, &moved));
    assert!(why.contains("undo_ask"), "the refusal must tell the agent to ask: {why}");
    assert!(why.contains(&moved), "and name the line it would have taken: {why}");
    assert_eq!(at(&app, &piece), TO, "a refused undo changes nothing");

    // A preview of the same undo is refused for the same reason: one rule, found in one place.
    let preview = call(&mut app, "blueprint/operation_undo", json!({"operation_id": moved, "dry_run": true}));
    assert!(refusal(&preview).contains("undo_ask"), "{preview}");

    // Asked, not answered: still nothing taken.
    let asked = agent_apply(&mut app, "undo_ask", json!({"operation_id": moved, "question": "May I take back your move?"}));
    assert_eq!(asked["outcome"], json!("applied"), "{asked}");
    assert_eq!(at(&app, &piece), TO, "an ask changes nothing");
    // The AGENT block's row reads the question and its table off the log: the line the undo would take, and who made it.
    let standing = undo_ask::pending(app.world().resource::<bevy_dark_factory::project::Project>());
    assert_eq!(standing.len(), 1, "one question stands: {standing:?}");
    assert_eq!(standing[0].question, "May I take back your move?");
    assert_eq!(standing[0].table.rows.len(), 1);
    assert_eq!(standing[0].table.rows[0].operation_id, moved);
    assert_eq!(standing[0].table.rows[0].who, "a person", "the table says who made each line");
    let waiting = refusal(&agent_undo(&mut app, &moved));
    assert!(waiting.contains("not answered"), "an unanswered ask is said to be waiting: {waiting}");
    assert_eq!(at(&app, &piece), TO);

    // A no leaves it.
    the_person_answers(&mut app, &moved, "no").unwrap_or_else(|e| panic!("{e}"));
    assert!(undo_ask::pending(app.world().resource::<bevy_dark_factory::project::Project>()).is_empty(), "an answered question leaves the block");
    let after_no = refusal(&agent_undo(&mut app, &moved));
    assert!(after_no.contains("answered no"), "the refusal after a no says the person declined: {after_no}");
    assert_eq!(at(&app, &piece), TO, "a no leaves the piece");

    // The agent may ask again, and a yes takes it.
    let again = agent_apply(&mut app, "undo_ask", json!({"operation_id": moved}));
    assert_eq!(again["outcome"], json!("applied"), "{again}");
    the_person_answers(&mut app, &moved, "yes").unwrap_or_else(|e| panic!("{e}"));
    let taken = agent_undo(&mut app, &moved);
    assert_eq!(taken["outcome"], json!("applied"), "a yes lets the undo through: {taken}");
    updates(&mut app, 2);
    assert_eq!(at(&app, &piece), FROM, "the person's move is taken back after the yes");
}

/// **A person's yes is for the line it was asked about**: another line of the person's is not covered by it.
#[test]
fn a_yes_does_not_cover_another_line_of_the_persons() {
    let mut app = editor_app("later");
    let (_, first) = the_person_moves(&mut app, "crate", FROM, TO);
    agent_apply(&mut app, "undo_ask", json!({"operation_id": first}));
    the_person_answers(&mut app, &first, "yes").unwrap_or_else(|e| panic!("{e}"));
    let (lamp, second) = the_person_moves(&mut app, "lamp", (2.0, 12.0), (12.0, 2.0));
    let why = refusal(&agent_undo(&mut app, &second));
    assert!(why.contains("undo_ask"), "{why}");
    assert_eq!(at(&app, &lamp), (12.0, 2.0));
}

/// **`edit.undo` from the agent over a person's newest entry is held the same way.** This also measures the claim the research
/// inferred: before the fence the agent's `edit.undo` took the person's own move, as Cmd+Z does.
#[test]
fn edit_undo_from_the_agent_over_a_persons_newest_entry_is_held_for_an_ask() {
    let mut app = editor_app("edit_undo");
    let (piece, moved) = the_person_moves(&mut app, "crate", FROM, TO);
    let depth = app.world().resource::<EditorState>().undo_depth();

    let held = call(&mut app, "blueprint/run_command", json!({"id": "edit.undo"}));
    updates(&mut app, 4);
    let why = refusal(&held);
    assert!(why.contains("undo_ask") && why.contains(&moved), "the hold names the ask and the line: {why}");
    assert_eq!(at(&app, &piece), TO, "a held `edit.undo` takes nothing");
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), depth, "and presses nothing on the person's stack");

    agent_apply(&mut app, "undo_ask", json!({"operation_id": moved}));
    let still = refusal(&call(&mut app, "blueprint/run_command", json!({"id": "edit.undo"})));
    assert!(still.contains("not answered"), "an ask nobody answered still holds it: {still}");
    updates(&mut app, 4);
    assert_eq!(at(&app, &piece), TO);

    the_person_answers(&mut app, &moved, "yes").unwrap_or_else(|e| panic!("{e}"));
    let ran = call(&mut app, "blueprint/run_command", json!({"id": "edit.undo"}));
    updates(&mut app, 4);
    assert_eq!(ran["outcome"], json!("ran"), "{ran}");
    assert_eq!(at(&app, &piece), FROM, "after a yes, `edit.undo` takes the person's move as Cmd+Z does");
}

/// **An entry no log line names cannot be asked about, so `edit.undo` is held over it too**: the person's click placement is on
/// their undo stack and not in the log.
#[test]
fn edit_undo_over_an_entry_the_log_does_not_hold_is_held() {
    let mut app = editor_app("unlogged");
    editor::place_for_test(app.world_mut(), "crate", FROM);
    updates(&mut app, 2);
    let placed = app.world().resource::<OpenMap>().map.placements.len();
    assert_eq!(placed, 1);

    let held = call(&mut app, "blueprint/run_command", json!({"id": "edit.undo"}));
    updates(&mut app, 4);
    let why = refusal(&held);
    assert!(why.contains("person"), "the hold says whose entry it is: {why}");
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 1, "the click's placement is not taken");
}

/// **The agent's undo of its own line needs no ask**, by id and by `edit.undo`.
#[test]
fn the_agents_undo_of_its_own_line_needs_no_ask() {
    let mut app = editor_app("own");
    let mine = agent_apply(&mut app, "placement_add", json!({"piece": "crate", "at": [4.0, 1.0]}));
    assert_eq!(mine["outcome"], json!("applied"), "{mine}");
    let mine = mine["operation_id"].as_str().unwrap_or_default().to_owned();
    updates(&mut app, 2);
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 1);

    let taken = agent_undo(&mut app, &mine);
    assert_eq!(taken["outcome"], json!("applied"), "the agent's own line is taken without an ask: {taken}");
    updates(&mut app, 2);
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 0);

    let again = agent_apply(&mut app, "placement_add", json!({"piece": "lamp", "at": [9.0, 9.0]}));
    assert_eq!(again["outcome"], json!("applied"), "{again}");
    updates(&mut app, 2);
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 1);
    let ran = call(&mut app, "blueprint/run_command", json!({"id": "edit.undo"}));
    updates(&mut app, 4);
    assert_eq!(ran["outcome"], json!("ran"), "`edit.undo` over the agent's own newest entry runs: {ran}");
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 0);
}

/// **The answer is the person's, and an ask about the agent's own line is no ask.**
#[test]
fn an_agent_cannot_answer_its_own_ask() {
    let mut app = editor_app("answer");
    let (piece, moved) = the_person_moves(&mut app, "crate", FROM, TO);
    agent_apply(&mut app, "undo_ask", json!({"operation_id": moved}));

    let answered = agent_apply(&mut app, "undo_answer", json!({"operation_id": moved, "answer": "yes"}));
    assert_eq!(answered["outcome"], json!("refused"), "an agent's answer is refused: {answered}");
    let why = refusal(&agent_undo(&mut app, &moved));
    assert!(why.contains("not answered"), "the ask still waits: {why}");
    assert_eq!(at(&app, &piece), TO);

    let mine = agent_apply(&mut app, "placement_add", json!({"piece": "lamp", "at": [9.0, 9.0]}));
    let mine = mine["operation_id"].as_str().unwrap_or_default().to_owned();
    let pointless = agent_apply(&mut app, "undo_ask", json!({"operation_id": mine}));
    assert_eq!(pointless["outcome"], json!("refused"), "{pointless}");
}
