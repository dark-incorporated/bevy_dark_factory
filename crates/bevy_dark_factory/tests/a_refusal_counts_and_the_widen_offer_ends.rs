//! **A refusal names a few things and counts the rest; the Widen offer ends with the note; an agent is
//! told whose verb it is** (#713 review).
//!
//! Three defects the director's second read found, none of them visible in the happy path:
//!
//! 1. **An unbounded list.** A stamp or a run can put forty pieces past a note, and the refusal named
//!    every one — forty ids in the agent's context and on the status line. The sentence now names
//!    [`blueprint_model::notes::OUTSIDE_NAMED`] of them and always states the count.
//! 2. **The offer outliving the note.** `NoteCards` keeps the pieces a refusal named, and the card read
//!    them without asking whether the note still stood; a stop or a resolve leaves the note done, so the
//!    button was drawn and its press raised `Notes::widen`'s own refusal. The row is gated on the note.
//! 3. **Who is asking, after what they asked.** An agent's `note_widen` is refused for being an agent,
//!    but the `id` check ran first, so an agent that omitted `id` was told about a parameter instead of
//!    about the verb it does not have.

use bevy::prelude::*;
use blueprint_model::notes::{Change, Notes, Outside, OUTSIDE_NAMED, State};
use bevy_dark_factory::editor::NoteLeaseButton;
use bevy_dark_factory::note_card::NoteCard;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

const POINTED: &str = "site/book@3";

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_offer_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("site/book", "alpha")
        .place("site/book", (0.5, 0.5))
        .place("site/book", (1.5, 0.5))
        .place("site/book", (2.5, 0.5))
        .place("site/book", (3.5, 0.5))
        .place("site/book", (4.5, 0.5))
        .build("m")
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, params: serde_json::Value) -> serde_json::Value {
    match ops::dispatch(ctx, op, &params) {
        Ok(Applied::Done { outcome, .. }) => serde_json::to_value(&outcome).unwrap_or_default(),
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// **A note on book 3, sent, claimed by `omp`**, with the app's map put back.
fn claimed(app: &mut App) {
    let mut c = ctx(app);
    run(
        &mut c,
        "note_add",
        serde_json::json!({
            "anchors": [{"subject": {"placement": POINTED}, "role": "change"}],
            "text": "change book to purple",
        }),
    );
    run(&mut c, "note_send", serde_json::json!({}));
    run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
}

/// **1. A refusal names `OUTSIDE_NAMED` pieces and counts the rest, so a stamp's forty names cost one
/// sentence.**
#[test]
fn a_refusal_names_a_few_outside_pieces_and_counts_the_rest() {
    // **The model's own fence, with forty pieces past the note**: a change reaching a run of cells and
    // naming the pieces it moved, the way a stamp or a stroke does.
    let mut notes = Notes::default();
    let id = notes
        .add_on(
            &blueprint_model::map::Map::default(),
            vec![blueprint_model::notes::Anchor::change(blueprint_model::notes::Subject::Cell(0, 0))],
            (0.0, 0.0, 0.0, 0.0, 0.0),
            "tidy the wall",
        )
        .unwrap_or_else(|e| panic!("{e}"));
    notes.send(&id).unwrap_or_else(|e| panic!("{e}"));
    notes.claim(&id, "omp", 1_000).unwrap_or_else(|e| panic!("{e}"));
    let outside: Vec<Outside> = (0..40).map(|i| Outside { id: format!("site/book@{i}"), cell: (i, 9) }).collect();
    let change = Change { cells: Some((0, 9, 39, 9)), pieces: 40, outside: outside.clone(), ..Change::default() };
    let why = notes.fence(&id, "omp", &change).expect_err("forty cells past the note is outside it");

    assert!(why.contains("40 things outside it"), "the count is always stated: {why}");
    for named in outside.iter().take(OUTSIDE_NAMED) {
        assert!(why.contains(&named.id), "the first {OUTSIDE_NAMED} are named, and {} is one: {why}", named.id);
    }
    for unnamed in outside.iter().skip(OUTSIDE_NAMED) {
        assert!(
            !why.contains(&unnamed.id),
            "the pieces past {OUTSIDE_NAMED} are counted, not named, and {} is one: {why}",
            unnamed.id
        );
    }
    assert!(
        why.contains(&format!("and {} more", outside.len() - OUTSIDE_NAMED)),
        "the rest are counted in the same breath: {why}"
    );
    assert!(
        why.len() < 600,
        "a refusal about forty pieces is one sentence, not a list ({len} bytes): {why}",
        len = why.len()
    );

    // **A list that fits is the whole list**: three pieces are named, with nothing to count.
    let few: Vec<Outside> = outside.iter().take(3).cloned().collect();
    let small = Change { cells: Some((0, 9, 2, 9)), pieces: 3, outside: few.clone(), ..Change::default() };
    let why = notes.fence(&id, "omp", &small).expect_err("three cells past the note is outside it");
    for named in &few {
        assert!(why.contains(&named.id), "{} is named when the list fits: {why}", named.id);
    }
    assert!(!why.contains("more"), "nothing is counted when nothing is left: {why}");
}

/// **2. The Widen offer is gone once the note does not stand**, because its press would be refused.
#[test]
fn the_widen_offer_endswith_a_note_that_does_not_stand() {
    use bevy_dark_factory::editor::EditorState;
    let root = root("offer_ends");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    bevy_dark_factory::harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    claimed(&mut app);

    // **The refusal a stop leaves behind**, recorded the way the apply door records one: the pieces the
    // fence named. Then the card is open, and it offers the widening.
    {
        let mut state = app.world_mut().resource_mut::<EditorState>();
        state.widening.record("n1", vec!["site/book@4".to_owned()]);
    }
    app.world_mut().resource_mut::<bevy_dark_factory::note_card::NoteCards>().open("n1");
    for _ in 0..8 {
        app.update();
    }
    let widen_offered = |app: &mut App| -> usize {
        let world = app.world_mut();
        let mut q = world.query::<&NoteLeaseButton>();
        q.iter(world).filter(|b| b.op == "note_widen").count()
    };
    assert_eq!(widen_offered(&mut app), 1, "a standing note's card offers the widening");

    // **The person stops the note**: it is done, and the offer it no longer answers must go with it.
    {
        let mut c = ctx(&app);
        run(&mut c, "note_stop", serde_json::json!({"id": "n1"}));
        if let Some(open) = c.open.take() {
            *app.world_mut().resource_mut::<OpenMap>() = open;
        }
    }
    for _ in 0..8 {
        app.update();
    }
    let path = blueprint_model::notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let on_disk = Notes::load(&path).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        matches!(on_disk.get("n1").map(|n| &n.state), Some(State::Resolved { .. })),
        "the stop ended the note: {:?}",
        on_disk.get("n1").map(|n| &n.state)
    );
    assert_eq!(widen_offered(&mut app), 0, "a done note's card offers no widening, because its press would be refused");

    // **And the card is still the note's review**: the pill and the card stand, without that one row.
    let cards: Vec<String> = {
        let world = app.world_mut();
        let mut q = world.query::<&NoteCard>();
        q.iter(world).map(|c| c.0.clone()).collect()
    };
    assert_eq!(cards, vec!["n1".to_owned()], "the done note's card is still there");
}

/// **3. An agent's `note_widen` is refused as the person's verb, whether or not it names the note.**
#[test]
fn an_agents_widening_without_an_id_is_refused_for_being_an_agents() {
    let root = root("agent_no_id");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..8 {
        app.update();
    }
    claimed(&mut app);

    let mut c = ctx(&app);
    c.source = Source::Agent;
    let refused = match ops::dispatch(&mut c, "note_widen", &serde_json::json!({"pieces": ["site/book@4"]})) {
        Ok(Applied::Refused(e)) | Err(e) => e.0,
        Ok(Applied::Done { .. }) => panic!("an agent widened a note"),
    };
    assert!(refused.contains("person"), "the refusal is about whose verb it is: {refused}");
    assert!(refused.contains("widen"), "and names the verb: {refused}");
    assert!(
        !refused.contains("`id`"),
        "an agent is not sent back to fill in a parameter it should not send at all: {refused}"
    );
}
