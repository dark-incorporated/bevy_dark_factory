//! **A question offers changes as answers, each tried in a scratch copy, and only the pick is written**
//! (UX-14, #745).
//!
//! A vague note got one guess, and the person's recourse was to undo it and write another. Choosing is
//! easier than instructing (suggestion acceptance was 0.55 with one suggestion and 0.74 with three,
//! Dang et al. 2023, 10.1145/3544548.3580969), and the unedited state stays a candidate — candidate
//! zero, "leave as is" — because removing the ability to revert a hypothesis makes the result diverge
//! from the description over several edits (Huang et al. 2024, 10.48550/arXiv.2404.17672).
//!
//! These drive the registry the way an agent's `note_ask` and the person's pick on the card do, and
//! compare **bytes**: the map file and the operation log are read from disk before and after, because a
//! preview that wrote anything is not a preview.

use blueprint_model::notes::{self, Notes};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

const WALL: &str = "site/wall";

fn ctx(tag: &str) -> Ctx {
    let root = fixtures::Fixture::new(&format!("candidates_previewed_{tag}_{}", std::process::id()))
        .descriptor(WALL, "alpha")
        .place(WALL, (30.5, 30.5))
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        session: "test".to_owned(),
        source: Source::Agent,
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, p: Value) -> Result<(String, String), String> {
    match ops::dispatch(ctx, op, &p) {
        Ok(Applied::Done { outcome, operation_id, .. }) => Ok((outcome.summary, operation_id)),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

fn notes_of(ctx: &Ctx) -> Notes {
    Notes::load(&notes::path_for_map(&ctx.open.as_ref().unwrap().map_path)).unwrap()
}

fn map_bytes(ctx: &Ctx) -> Vec<u8> {
    std::fs::read(&ctx.open.as_ref().unwrap().map_path).unwrap_or_else(|e| panic!("the map file reads: {e}"))
}

fn oplog_bytes(ctx: &Ctx) -> Vec<u8> {
    std::fs::read(ops::oplog_path(ctx.project.as_ref().unwrap())).unwrap_or_default()
}

/// The standing placements as `(id, x, z, yaw)`, in the order the map holds them.
fn standing(ctx: &Ctx) -> Vec<(String, f32, f32, f32)> {
    ctx.open.as_ref().unwrap().map.placements.iter().map(|p| (p.id.clone(), p.at.0, p.at.1, p.yaw)).collect()
}

fn wall(ctx: &Ctx) -> String {
    standing(ctx).first().map(|p| p.0.clone()).expect("the fixture's wall")
}

/// **A held note about the wall**, ready to ask a question: added, sent, claimed by `omp`.
fn held(ctx: &mut Ctx) {
    let note = json!({"anchors": [{"subject": {"region": {"rect": [29.0, 29.0, 33.0, 33.0]}}, "role": "change"}], "text": "make this wall better"});
    run(ctx, "note_add", note).unwrap();
    run(ctx, "note_send", json!({})).unwrap();
    run(ctx, "note_claim", json!({"id": "n1", "agent": "omp", "at": 1000})).unwrap();
}

/// **Three candidates on the one wall**: turn it, replace it with two, add a second beside it.
fn three(wall: &str) -> Value {
    json!([
        {"label": "turn it", "operations": [{"operation": "placement_set_yaw", "parameters": {"id": wall, "yaw": 90.0}}]},
        {"label": "two walls instead", "operations": [
            {"operation": "placement_remove", "parameters": {"id": wall}},
            {"operation": "placement_add", "parameters": {"piece": WALL, "at": [29.5, 30.5]}},
            {"operation": "placement_add", "parameters": {"piece": WALL, "at": [31.5, 30.5]}}
        ]},
        {"label": "a second wall", "operations": [{"operation": "placement_add", "parameters": {"piece": WALL, "at": [32.5, 30.5]}}]}
    ])
}

fn ask(ctx: &mut Ctx, candidates: Value) -> Result<(String, String), String> {
    run(ctx, "note_ask", json!({"id": "n1", "agent": "omp", "question": "How should the wall change?", "candidates": candidates, "at": 1010}))
}

/// **Three candidates on one wall: the map and the log are byte-identical until a pick.** The ask
/// itself is the log's one new line; nothing of any candidate is in the map file or the log.
#[test]
fn the_map_and_the_log_are_byte_identical_until_a_pick() {
    let mut ctx = ctx("bytes");
    held(&mut ctx);
    let (map_before, log_before, standing_before) = (map_bytes(&ctx), oplog_bytes(&ctx), standing(&ctx));

    let the_wall = wall(&ctx);
    ask(&mut ctx, three(&the_wall)).unwrap();

    assert_eq!(map_bytes(&ctx), map_before, "the map file is byte-identical after the ask");
    assert_eq!(standing(&ctx), standing_before, "the open map is as it was");
    let log_after = oplog_bytes(&ctx);
    assert!(log_after.starts_with(&log_before), "the log only grew: no earlier line was touched");
    let added = String::from_utf8(log_after[log_before.len()..].to_vec()).unwrap();
    let lines: Vec<&str> = added.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "the ask is the log's one new line, and no candidate operation is in it: {added}");
    let line: Value = serde_json::from_str(lines[0]).unwrap_or_else(|e| panic!("the new line reads as JSON ({e}): {added}"));
    assert_eq!(line["op"], "note_ask");

    // **The note holds them, tried**: three candidates, each with what its trial found.
    let offered = notes_of(&ctx).get("n1").unwrap().pending_candidates().to_vec();
    assert_eq!(offered.len(), 3);
    assert_eq!(offered[0].label, "turn it");
    assert_eq!((offered[0].pieces, offered[1].pieces, offered[2].pieces), (1, 2, 1), "the trial counted the rows each would change: {offered:?}");

    // **Nothing moves between the ask and a pick**, however long the card stands.
    assert_eq!(map_bytes(&ctx), map_before);
    assert_eq!(oplog_bytes(&ctx), log_after);
}

/// **Picking the second leaves exactly its operations**: the wall is gone, two stand where the
/// candidate put them, and the other two candidates left no trace. The pick is one log line.
#[test]
fn picking_the_second_leaves_exactly_its_operations() {
    let mut ctx = ctx("second");
    held(&mut ctx);
    let first_wall = wall(&ctx);
    ask(&mut ctx, three(&first_wall)).unwrap();
    let log_before = oplog_bytes(&ctx);

    ctx.source = Source::Human;
    run(&mut ctx, "note_answer", json!({"id": "n1", "pick": 2, "at": 1020})).unwrap();

    let mut at: Vec<(f32, f32, f32)> = standing(&ctx).iter().map(|p| (p.1, p.2, p.3)).collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(at, vec![(29.5, 30.5, 0.0), (31.5, 30.5, 0.0)], "the original wall is gone and exactly the two it asked for stand: {:?}", standing(&ctx));
    assert!(standing(&ctx).iter().all(|p| p.0 != first_wall));

    let map_on_disk: Value = blueprint_model::yaml::to_json(&String::from_utf8(map_bytes(&ctx)).unwrap(), "the map file").unwrap();
    assert_eq!(map_on_disk["placements"].as_array().map(Vec::len), Some(2), "the pick is written to the map file");

    let log_after = oplog_bytes(&ctx);
    let added = String::from_utf8(log_after[log_before.len()..].to_vec()).unwrap();
    assert_eq!(added.lines().filter(|l| !l.trim().is_empty()).count(), 1, "the whole list is one log line: {added}");

    let note = notes_of(&ctx);
    assert_eq!(note.get("n1").unwrap().pending_question(), None, "the pick answered the question");
    let answered = note.get("n1").unwrap().history.iter().rev().find_map(|e| match &e.what {
        notes::What::Answered { answer } => Some(answer.clone()),
        _ => None,
    });
    assert_eq!(answered.as_deref(), Some("picked candidate 2: two walls instead"));
}

/// **One Cmd+Z restores the wall**, and the question stands again with its candidates; the redo puts
/// the pick back as one step too.
#[test]
fn one_undo_restores_the_wall_and_a_redo_puts_the_pick_back() {
    let mut ctx = ctx("undo");
    held(&mut ctx);
    let (map_before, standing_before) = (map_bytes(&ctx), standing(&ctx));
    let the_wall = wall(&ctx);
    ask(&mut ctx, three(&the_wall)).unwrap();
    ctx.source = Source::Human;
    let (_, pick) = run(&mut ctx, "note_answer", json!({"id": "n1", "pick": 2, "at": 1020})).unwrap();
    assert_ne!(standing(&ctx), standing_before);

    let (_, undone) = ops::undo(&mut ctx, None).unwrap_or_else(|e| panic!("one Cmd+Z: {}", e.0));
    let Applied::Done { operation_id: undo_id, .. } = undone else { panic!("the undo applied") };
    assert_eq!(standing(&ctx), standing_before, "one Cmd+Z restores the wall as it stood, id and all");
    assert_eq!(map_bytes(&ctx), map_before, "and the map file is byte-identical to before the pick");
    let again = notes_of(&ctx);
    assert_eq!(again.get("n1").unwrap().pending_candidates().len(), 3, "the question stands again, with its candidates");

    ops::undo(&mut ctx, Some(&pick)).unwrap_or_else(|e| panic!("the redo: {}", e.0));
    let mut at: Vec<(f32, f32)> = standing(&ctx).iter().map(|p| (p.1, p.2)).collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(at, vec![(29.5, 30.5), (31.5, 30.5)], "the redo put the pick back ({undo_id} was the undo)");
    assert_eq!(notes_of(&ctx).get("n1").unwrap().pending_question(), None);

    ops::undo(&mut ctx, None).unwrap_or_else(|e| panic!("the second Cmd+Z: {}", e.0));
    assert_eq!(standing(&ctx), standing_before, "and the next Cmd+Z restores it again");
}

/// **Candidate zero leaves the map as it is**, answers the question, and has nothing to take back on
/// the map.
#[test]
fn leave_as_is_changes_nothing_and_answers() {
    let mut ctx = ctx("zero");
    held(&mut ctx);
    let the_wall = wall(&ctx);
    ask(&mut ctx, three(&the_wall)).unwrap();
    let map_before = map_bytes(&ctx);
    ctx.source = Source::Human;
    run(&mut ctx, "note_answer", json!({"id": "n1", "pick": 0, "at": 1020})).unwrap();
    assert_eq!(map_bytes(&ctx), map_before);
    assert_eq!(notes_of(&ctx).get("n1").unwrap().pending_question(), None);
}

/// **A candidate may hold only an operation whose change is declared**: an operation the registry does
/// not know, and one that declares a footprint of nothing, are each refused at the ask, naming the
/// operation. A refusal changes nothing.
#[test]
fn a_candidate_with_an_operation_that_declares_no_footprint_is_refused_naming_it() {
    let mut ctx = ctx("refused");
    held(&mut ctx);
    let (map_before, log_before, notes_before) = (map_bytes(&ctx), oplog_bytes(&ctx), notes_of(&ctx));
    let wall = wall(&ctx);

    let unknown = json!([
        {"label": "fine", "operations": [{"operation": "placement_set_yaw", "parameters": {"id": wall, "yaw": 45.0}}]},
        {"label": "invented", "operations": [{"operation": "wall_polish", "parameters": {}}]}
    ]);
    let why = ask(&mut ctx, unknown).unwrap_err();
    assert!(why.contains("wall_polish"), "the refusal names the operation: {why}");

    // `plan_set` changes no map data: its footprint is declared as nothing, so there is nothing to preview.
    let nothing = json!([{"label": "a plan", "operations": [{"operation": "plan_set", "parameters": {"items": [{"text": "polish"}]}}]}]);
    let why = ask(&mut ctx, nothing).unwrap_err();
    assert!(why.contains("plan_set") && why.contains("footprint"), "the refusal names the operation and says why: {why}");

    // A note's own bookkeeping is no change a person can preview either.
    let bookkeeping = json!([{"label": "resolve", "operations": [{"operation": "note_keep", "parameters": {"id": "n1"}}]}]);
    assert!(ask(&mut ctx, bookkeeping).unwrap_err().contains("note_keep"));

    // More than three is refused rather than cut.
    let four = (0..4).map(|i| json!({"operations": [{"operation": "placement_set_yaw", "parameters": {"id": wall, "yaw": 10.0 * f64::from(i)}}]})).collect::<Vec<_>>();
    assert!(ask(&mut ctx, Value::Array(four)).unwrap_err().contains("at most 3"));

    assert_eq!(map_bytes(&ctx), map_before, "a refused ask leaves the map");
    assert_eq!(oplog_bytes(&ctx), log_before, "and the log: a refused call writes no line the ask would have");
    assert_eq!(notes_of(&ctx), notes_before, "and the note: no question stands");
}

/// **The pick is the person's**: an agent cannot answer its own question by picking.
#[test]
fn an_agent_cannot_pick_its_own_candidate() {
    let mut ctx = ctx("agent");
    held(&mut ctx);
    let the_wall = wall(&ctx);
    ask(&mut ctx, three(&the_wall)).unwrap();
    let map_before = map_bytes(&ctx);
    let why = run(&mut ctx, "note_answer", json!({"id": "n1", "pick": 1})).unwrap_err();
    assert!(why.contains("person"), "{why}");
    assert_eq!(map_bytes(&ctx), map_before);
    assert!(notes_of(&ctx).get("n1").unwrap().pending_question().is_some(), "the question still waits");
}
