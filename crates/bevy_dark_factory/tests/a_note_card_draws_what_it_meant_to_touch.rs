//! **The note's card draws what the turn said it would touch, and then what it touched that it had not
//! said** (#714 review, item 3).
//!
//! The declaration is only useful if a person can read it where they already look. The card draws two
//! rows and no other test reached them: the acceptance test reads the notes file and the turn store, so
//! the card could have lost both rows and passed. This reads the card's **drawn** nodes, walked up
//! `ChildOf` to the `NoteCard`, before the first write and after `note_resolve`.
//!
//! Research: Yen et al. 2025, 10.1145/3706598.3713822 — *"After viewing the interpretation, participants
//! pressed the 'Commit' button 32.4% more frequently in the third stage compared to that in the
//! second."* — feedforward is worth drawing only if it is drawn; DirectGPT (Masson et al. 2023,
//! 10.1145/3613904.3642462) is why the second row compares one turn, whole.

use bevy::prelude::*;
use bevy_dark_factory::note_card::{NoteCard, NoteCards};
use bevy_dark_factory::ops::{self, Applied, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_declared_card_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place_as("p1", "site/wall", (5.5, 5.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, params: serde_json::Value) {
    match ops::dispatch(ctx, op, &params) {
        Ok(Applied::Done { .. }) => {}
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// **The agent's own write**, which is stamped with the note it holds (#703) — the editor's record of
/// whose work this was, and the only thing a measurement can read. The person's own door writes no stamp,
/// so a piece placed through [`run`] is not the turn's work and is not measured.
fn the_agent_writes(ctx: &mut Ctx, op: &str, params: serde_json::Value) {
    match ops::dispatch_for_agent(ctx, op, &params) {
        Ok(Applied::Done { .. }) => {}
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// **Put the app's map back after a dispatch changed it in hand**, which is what every caller here must
/// do: the ops work on a `Ctx` and the systems read the resource.
fn settle(app: &mut App, ctx: &mut Ctx) {
    if let Some(open) = ctx.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
}

/// **The words the note's card draws**, oldest node first, walked up `ChildOf` to the `NoteCard`.
///
/// A row is not the card's because it has the words: the Inspector's NOTES line carries the note's text
/// too, and a query over the whole app would pass for a card that had lost both rows. So each `Text` node
/// is walked to its root and kept only if the root is the card for `id`.
fn card_words(app: &mut App, id: &str) -> Vec<String> {
    let world = app.world_mut();
    let mut cards = world.query::<(Entity, &NoteCard)>();
    let Some(card) = cards.iter(world).find(|(_, c)| c.0 == id).map(|(e, _)| e) else {
        return Vec::new();
    };
    let mut parents = world.query::<&ChildOf>();
    let mut rows = world.query::<(Entity, &Text)>();
    let mut out: Vec<String> = Vec::new();
    for (text_at, text) in rows.iter(world) {
        let mut at = text_at;
        let mut on_the_card = false;
        for _ in 0..12 {
            let Ok(parent) = parents.get(world, at) else { break };
            at = parent.parent();
            if at == card {
                on_the_card = true;
                break;
            }
        }
        if on_the_card {
            out.push(text.0.clone());
        }
    }
    out
}

/// **The rows a person reads: what it said before the first write, and what it touched after.**
#[test]
fn the_card_draws_the_declared_set_before_the_first_write_and_the_measured_set_after() {
    let root = root("rows");
    let mut app = editor(&root);

    // **The claim, with a write set and one statement**, is the agent's first act.
    {
        let mut c = ctx(&app);
        run(
            &mut c,
            "note_add",
            serde_json::json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}),
        );
        run(&mut c, "note_send", serde_json::json!({}));
        run(
            &mut c,
            "note_claim",
            serde_json::json!({
                "id": "n1",
                "agent": "omp",
                "writes": ["p1"],
                "statements": ["the wall runs the full length of the gallery"],
            }),
        );
        settle(&mut app, &mut c);
    }
    // **The card is opened**, which is the person's press on the pill.
    app.world_mut().resource_mut::<NoteCards>().open("n1");
    for _ in 0..10 {
        app.update();
    }

    let before = card_words(&mut app, "n1");
    assert!(!before.is_empty(), "the card is on screen and draws its rows: {before:?}");
    let declared_row = before
        .iter()
        .find(|line| line.starts_with("declared"))
        .unwrap_or_else(|| panic!("the card draws what the claim said before the first write: {before:?}"));
    assert!(declared_row.contains("p1"), "the write set is named by its id: {declared_row}");
    // **The statement has a row of its own**, in the agent's words: the line above it is the write set and
    // the count, and the row below is what the after picture will be asked.
    let statement_row = before
        .iter()
        .find(|line| line.starts_with("will hold:"))
        .unwrap_or_else(|| panic!("the claim's statement is drawn as its own row: {before:?}"));
    assert_eq!(
        statement_row, "will hold: the wall runs the full length of the gallery",
        "the statement is drawn in the agent's own words: {statement_row}"
    );
    assert!(
        !declared_row.contains("the wall runs"),
        "and not repeated on the row above it: {declared_row}"
    );
    assert!(
        !before.iter().any(|line| line.contains("not declared")),
        "nothing is measured before the work: {before:?}"
    );

    // **The agent writes `p1`, which it declared, and a piece it did not**, then resolves.
    {
        let mut c = ctx(&app);
        the_agent_writes(&mut c, "placement_move", serde_json::json!({"id": "p1", "at": [6.0, 5.5]}));
        the_agent_writes(&mut c, "placement_add", serde_json::json!({"piece": "site/wall", "at": [5.5, 6.5]}));
        run(
            &mut c,
            "note_resolve",
            serde_json::json!({"id": "n1", "agent": "omp", "summary": "tidied the wall", "captures": ["before.png", "after.png"]}),
        );
        settle(&mut app, &mut c);
    }
    for _ in 0..10 {
        app.update();
    }

    let after = card_words(&mut app, "n1");
    let measured = after
        .iter()
        .find(|line| line.contains("not declared"))
        .unwrap_or_else(|| panic!("after the resolve the card says what it touched that it had not said: {after:?}"));
    assert!(measured.contains("1 not declared"), "one piece was undeclared: {measured}");
    // **The undeclared id is on the row**, so a person can go and look at the thing.
    let p2 = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .map(|p| p.id.clone())
        .find(|p| p != "p1")
        .expect("the agent's piece is on the map");
    assert!(measured.contains(&p2), "the row names the piece that was not declared: {measured}");
    assert!(after.iter().any(|line| line.starts_with("declared")), "the claim's own row still stands: {after:?}");
}

/// **A card that declares nothing draws no declaration row at all**, so the ordinary note is unchanged.
#[test]
fn a_note_claimed_with_no_declaration_draws_no_declaration_row() {
    let root = root("silent");
    let mut app = editor(&root);
    {
        let mut c = ctx(&app);
        run(
            &mut c,
            "note_add",
            serde_json::json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}),
        );
        run(&mut c, "note_send", serde_json::json!({}));
        run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
        settle(&mut app, &mut c);
    }
    app.world_mut().resource_mut::<NoteCards>().open("n1");
    for _ in 0..10 {
        app.update();
    }
    let words = card_words(&mut app, "n1");
    assert!(!words.is_empty(), "the card is on screen: {words:?}");
    assert!(
        !words.iter().any(|line| line.starts_with("declared") || line.contains("not declared")),
        "a claim that declared nothing draws no declaration row: {words:?}"
    );
}
