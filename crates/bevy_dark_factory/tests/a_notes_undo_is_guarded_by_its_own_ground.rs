//! **Undo this note is guarded by the ground the note's work made, not by the whole map** (#704).
//!
//! **The two guards in `ops::undo_target` are map-wide, and rightly so for the callers that ask
//! "put the map back as it was before this line"**: a person's Cmd+Z and the hand-back card's Undo
//! all overwrite a newer change wherever it is, so they refuse when one is still in effect. A note's
//! walk asks a narrower question — [`notes::undo_blocker`] over the footprints the note's stamped
//! lines made — and answers it before a single line is taken back. Two guards asking different
//! questions, so the walk stands on its own: a person's piece placed twenty cells away is not on the
//! note's ground and must survive the walk, while a later change ON that ground still refuses it,
//! naming the change.
//!
//! Research, the passages quoted in the series' tracking issue (#730):
//! - 10.1145/3613904.3642462 (Masson et al. 2023, DirectGPT), p7 l175: "if the user selects five
//!   elements and applies a prompt to them all at once, then this whole interaction is considered as
//!   one revertible operation" — one press, all three pieces, and nothing the person did since.
//! - 10.1145/3610220 (Cheng et al. 2023, branching in CAD), p18 l349: a person needs to branch "just a
//!   subset of the project" — the note's ground, not the whole map, is what a note's undo is about.

use bevy::prelude::*;
use blueprint_model::notes::{self, Notes, State};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

fn ctx(tag: &str) -> Ctx {
    let root = fixtures::Fixture::new(tag).descriptor("site/wall", "alpha").place("site/wall", (30.5, 30.5)).build("m");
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

/// **One agent write under the note this test works** (#703): the line carries the note, which is what
/// the note's work is read from. The claim's own timestamp is long past, so the lease is found by name.
fn worked(ctx: &mut Ctx, op: &str, p: Value) -> Result<(String, String), String> {
    match ops::dispatch_noted(ctx, op, &p, "n1") {
        Ok(Applied::Done { outcome, operation_id, .. }) => Ok((outcome.summary, operation_id)),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

fn ids(ctx: &Ctx) -> Vec<String> {
    ctx.open.as_ref().unwrap().map.placements.iter().map(|p| p.id.clone()).collect()
}

/// A note an agent worked: three pieces inside `rect`, then resolved.
fn worked_note(ctx: &mut Ctx, rect: [f64; 4]) -> String {
    let note = json!({"anchors": [{"subject": {"region": {"rect": rect}}, "role": "change"}], "text": "three walls"});
    run(ctx, "note_add", note).unwrap();
    run(ctx, "note_send", json!({})).unwrap();
    run(ctx, "note_claim", json!({"id": "n1", "agent": "omp", "at": 1000})).unwrap();
    for x in [4.5, 5.5, 6.5] {
        worked(ctx, "placement_add", json!({"piece": "site/wall", "at": [x, 4.5]})).unwrap();
    }
    run(ctx, "note_resolve", json!({"id": "n1", "agent": "omp", "summary": "walls", "captures": ["b.png", "a.png"], "at": 1010})).unwrap();
    "n1".to_owned()
}

fn note_state(ctx: &Ctx) -> State {
    let path = notes::path_for_map(&ctx.open.as_ref().unwrap().map_path);
    Notes::load(&path).unwrap().get("n1").unwrap().state.clone()
}

/// **A person's piece placed after the note, far from its ground, survives the walk, and one Cmd+Z
/// puts the note's three pieces back.**
///
/// The walk's own guard is the footprints, so the person's line is not a blocker; the undo of the
/// note's line is dispatched with its recorded inverse, so a change elsewhere is not overwritten.
#[test]
fn a_later_unrelated_change_survives_a_notes_undo_and_one_undo_puts_the_three_back() {
    let mut ctx = ctx("notes_undo_own_ground_keeps_unrelated");
    let id = worked_note(&mut ctx, [4.0, 4.0, 6.0, 6.0]);
    assert_eq!(ids(&ctx).len(), 4, "the fixture's piece and the note's three");
    // **The person places a piece twenty cells away**, after the note was done. The person's door is
    // `run`, and its line carries no note (#703), which is what makes it a later change off the ground.
    run(&mut ctx, "placement_add", json!({"piece": "site/wall", "at": [20.5, 20.5]})).unwrap();
    assert_eq!(ids(&ctx).len(), 5);

    let undone = run(&mut ctx, "note_undo_work", json!({"id": id, "at": 2000}));
    assert!(undone.is_ok(), "a later change off the note's ground does not block its walk: {undone:?}");
    let left = ids(&ctx);
    assert_eq!(left.len(), 2, "the fixture's piece and the person's stay, the note's three go: {left:?}");
    assert_eq!(note_state(&ctx), State::Open, "the note is sent again");

    // **The walk is one log line**, whatever it took back, and its inverse is the whole redo.
    ops::undo(&mut ctx, None).expect("one Cmd+Z");
    assert_eq!(ids(&ctx).len(), 5, "the three are back and the person's piece never moved");
    assert!(matches!(note_state(&ctx), State::Resolved { .. }), "the note is done again");
}

/// **A later change that lands on the note's ground still refuses the walk, naming it.**
///
/// The footprint check is the walk's guard and it is not weakened: the person's piece stands where
/// the note put one, so taking the note's work back would overwrite it.
#[test]
fn a_later_change_on_the_notes_ground_refuses_the_walk_naming_it() {
    let mut ctx = ctx("notes_undo_own_ground_refuses");
    let id = worked_note(&mut ctx, [4.0, 4.0, 6.0, 6.0]);
    let target = ids(&ctx).last().cloned().expect("the note's last piece");
    // **The person changes one of the note's own pieces, after the note was done**: the same shape the
    // existing refusal test drives (a yaw, not a move, because a move's footprint is the cells it
    // lands on and a move in place lands on the note's own).
    let (_, turn) = run(&mut ctx, "placement_set_yaw", json!({"id": target, "yaw": 90.0})).unwrap();
    let before = ids(&ctx);

    let refused = run(&mut ctx, "note_undo_work", json!({"id": id, "at": 2000}));
    let Err(why) = refused else { panic!("a later change on the note's ground refuses the walk: {refused:?}") };
    assert!(why.contains(&turn), "the refusal names the change that landed there: {why}");
    assert_eq!(ids(&ctx), before, "a refused walk changes nothing");
    assert!(matches!(note_state(&ctx), State::Resolved { .. }), "the note stays done");
}
