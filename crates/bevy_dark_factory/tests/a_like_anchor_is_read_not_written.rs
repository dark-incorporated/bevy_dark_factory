//! **A Like anchor is read, not written** (#705, NS-11).
//!
//! A note used to name only a placed piece or a cell, so a person pointing at two things ("make this
//! match that") had no way to say which is to change and which is the model. `Target` is now
//! `Anchor { subject, role }`, where `role` is `Change` or `Like` and `subject` is a placement, a
//! cell, a world rectangle or a style area.
//!
//! - An agent working the note may write inside a `Change` anchor's reach.
//! - An agent's write that touches a `Like` anchor is refused, naming that anchor: the Like is the
//!   model the person is matching, and changing it changes the thing they asked to match.
//! - A Region anchor holds a world rectangle, and it survives a save and a reload with its role.
//!
//! The test is the person-and-agent route headless: `note_add` with two anchors, `note_send`,
//! `note_claim`, then two `placement_move` calls through the fence, one of which must be refused.
//!
//! DOIs this test stands on:
//! - 10.1145/3613904.3642462 (DirectGPT): referring to an object directly beats describing it, so a
//!   note names what it points at rather than saying "the wall on the left".
//! - 10.1145/3613904.3642230 (GazePointAR): a second referent breaks a one-target design, which is
//!   why the anchor list is a list and not a subject plus a flag.

use blueprint_model::notes::{self, Anchor, Notes, Role, Subject};
use bevy::prelude::*;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::ops_notes::fence_refusal;
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::json;

use crate::fixtures;

fn ctx(tag: &str) -> Ctx {
    let root = fixtures::Fixture::new(tag)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .place("site/wall", (5.5, 5.5))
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

fn run(ctx: &mut Ctx, op: &str, p: serde_json::Value) -> Result<String, String> {
    match ops::dispatch(ctx, op, &p) {
        Ok(Applied::Done { outcome, .. }) => Ok(outcome.summary),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

fn placement_id(ctx: &Ctx, at: (f32, f32)) -> String {
    ctx.open
        .as_ref()
        .expect("a map")
        .map
        .placements
        .iter()
        .find(|p| p.at == at)
        .unwrap_or_else(|| panic!("no placement at {at:?}"))
        .id
        .clone()
}

#[test]
fn a_like_anchor_refuses_the_move_it_names_and_the_change_anchor_lands() {
    let mut ctx = ctx("like_anchor_read_not_written");
    let (p1, p2) = (placement_id(&ctx, (1.5, 1.5)), placement_id(&ctx, (5.5, 5.5)));

    run(
        &mut ctx,
        "note_add",
        json!({
            "anchors": [
                {"subject": {"placement": p1}, "role": "change"},
                {"subject": {"placement": p2}, "role": "like"},
            ],
            "text": "make this look like that one",
        }),
    )
    .expect("a note with two anchors");
    run(&mut ctx, "note_send", json!({})).expect("send it");
    run(&mut ctx, "note_claim", json!({"id": "n1", "agent": "omp"})).expect("claim it");

    // **A move that stays inside p1's own cell**: the note's area is p1's tile plus the default margin,
    // and the fence asks before a change that crosses into the margin (a rule of #92, not of the Like
    // role). This test is about the Like, so the Change move must be one the fence allows outright.
    let like_move = json!({"id": p2, "by": [0.5, 0.0]});
    let change_move = json!({"id": p1, "by": [0.25, 0.0]});

    // **The Like is the model**, so moving it is refused before anything is written, and the refusal
    // names the anchor's role rather than only its id.
    let why = fence_refusal(&ctx, "omp", "placement_move", &like_move).expect("a Like anchor is not written");
    assert!(why.contains("like") || why.contains("Like"), "the refusal names the Like anchor: {why}");
    assert!(why.contains(&p2), "the refusal names the placement it protects: {why}");
    let why_change = fence_refusal(&ctx, "omp", "placement_move", &change_move);
    assert!(why_change.is_none(), "the Change anchor is the one to work: {why_change:?}");

    // Nothing was written by the refused trial, and the Change lands.
    let before = ctx.open.as_ref().expect("a map").map.clone();
    assert!(fence_refusal(&ctx, "omp", "placement_move", &like_move).is_some(), "the Like anchor is still refused");
    assert_eq!(ctx.open.as_ref().expect("a map").map, before, "a refused Like move changes nothing");
    run(&mut ctx, "placement_move", change_move).expect("the Change anchor lands");
}

#[test]
fn a_region_anchor_survives_a_save_and_a_reload_with_its_role() {
    let dir = std::env::temp_dir().join(format!("like_anchor_region_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch dir");
    let path = notes::path_for_map(&dir.join("town.map.yaml"));

    let mut notes = Notes::default();
    notes
        .add(
            vec![
                Anchor { subject: Subject::Region { rect: [1.0, 2.0, 5.0, 6.0] }, role: Role::Change },
                Anchor { subject: Subject::StyleArea("docks".to_owned()), role: Role::Like },
            ],
            "make this ground look like the docks",
        )
        .expect("a note with a region and a style area");
    notes.save(&path).expect("saved");

    // **The file spells the style area `!style_area`**, which is what the tool schema, the agent's
    // bundle and the docs call it: a variant renamed by `rename_all` alone would write `stylearea` and
    // no anchor naming one could be created or read.
    let text = std::fs::read_to_string(&path).expect("the notes file");
    assert!(text.contains("!style_area"), "the file names a style area `style_area`: {text}");

    let back = Notes::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(back, notes, "a Region and a StyleArea anchor survive a save and a reload");
    assert_eq!(
        back.get("n1").expect("n1").anchors[1],
        Anchor { subject: Subject::StyleArea("docks".to_owned()), role: Role::Like },
        "the style area comes back with its path and its role"
    );
    assert_eq!(
        back.get("n1").expect("n1").anchors[0],
        Anchor { subject: Subject::Region { rect: [1.0, 2.0, 5.0, 6.0] }, role: Role::Change }
    );
}

/// **A note on a piece the map does not hold is refused**, naming the id: the map is the truth about
/// what exists, and a note left on an id it does not have is one nobody can work. `dangling` is the
/// later question — a note that outlived its piece — and is a report, not a load error.
#[test]
fn a_note_on_a_piece_the_map_lacks_is_refused_naming_it() {
    let mut ctx = ctx("like_anchor_unknown_piece");
    let why = run(
        &mut ctx,
        "note_add",
        json!({"anchors": [{"subject": {"placement": "nope@9"}, "role": "change"}], "text": "move this"}),
    )
    .err()
    .expect("the map has no `nope@9`, so the note is refused");
    assert!(why.contains("nope@9"), "the refusal names the id: {why}");
    assert!(why.contains("not left"), "the refusal says nothing was written: {why}");
    let notes = Notes::load(&notes::path_for_map(&ctx.open.as_ref().expect("a map").map_path))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(notes.notes.is_empty(), "a refused note leaves no note: {:?}", notes.notes);
}
