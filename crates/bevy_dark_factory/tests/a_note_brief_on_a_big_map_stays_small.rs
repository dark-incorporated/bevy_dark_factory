//! **The brief `blueprint_state note=<id>` answers with is bounded** (#715, NS-20).
//!
//! `blueprint_state note=<id>` used to answer with the bundle: every piece within reach of the note,
//! the whole palette, and every earlier note on the map. On a big map that is most of the map, and it
//! says nothing about what the pointed thing *is*, who last touched it or what it looks like.
//!
//! The brief is built when the note is claimed and never stored: `focus` (each anchor in full: the
//! piece, its transform, its look and the last author), `near` (id, piece and distance within reach,
//! capped), `far` (counts per kind), `sentence` (one restatement of the anchors and their roles) and
//! the turn ledger's before picture taken at claim. `focus` and `sentence` are never shed; the palette
//! is replaced by the kinds near the anchors.
//!
//! **This test is the size bound.** A map of 2,000 placements with a note on one wall: the brief is at
//! most 8 KiB, and its `focus` names the wall and the wall's last author.
//!
//! DOIs this test stands on:
//! - 10.1145/3613904.3642579 (De La Torre et al. 2024), p6 l343: "The output is a filtered, relevant
//!   summary of the scene, which is then used for conditioning subsequent modules like the Builder" —
//!   the model is conditioned on a filtered slice, never the whole scene.
//! - 10.48550/arxiv.2404.17672 (Huang et al. 2024), p3 l24: a vision-aware edit generator works from a
//!   picture of the state, which is why the brief carries the before picture taken at claim.

use bevy::prelude::*;
use blueprint_model::map::Placed;
use blueprint_model::notes::{Anchor, Notes, Role, Subject};
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

/// **How many placements the map has**: the size the bundle could not stay small on.
const PLACEMENTS: usize = 2_000;

/// **The largest the brief may be**, in bytes: the issue's number.
const BRIEF_BYTES: usize = 8 * 1024;

/// **How many descriptors the kit holds**: the palette the old bundle carried whole. Two hundred is a small
/// kit — the editor's shipped ones are larger — and at roughly 70 bytes a row the bundle's palette alone is
/// past [`BRIEF_BYTES`], which is what makes this test's bound a claim about the code rather than about a
/// fixture that was too small to matter.
const PALETTE: usize = 200;

/// **How many earlier notes the map carries**: the history the old bundle repeated, with its text and result.
const EARLIER_NOTES: usize = 40;

/// **One id of the synthetic palette**, by index. `site/`, because a kit is one namespace and this fixture's
/// kit is the one that provides `site`.
fn palette_id(n: usize) -> String {
    format!("site/filler_{n}")
}

/// **A small fixture project**, two pieces and room for a third.
fn ctx(tag: &str) -> Ctx {
    let root = fixtures::Fixture::new(tag)
        .descriptor("site/wall", "alpha")
        .descriptor("site/crate", "alpha")
        .side(64.0)
        .place_as("the-wall", "site/wall", (2.0, 2.0))
        .place_as("crate@1", "site/crate", (5.0, 5.0))
        .build("m");
    opened(&root)
}

/// **The same fixture with the big map written over it**: one wall the note points at and 1,999 crates
/// spread over the ground, so a bundle that listed what was within reach would have thousands of rows.
fn big_ctx(tag: &str) -> Ctx {
    let mut fixture = fixtures::Fixture::new(tag)
        .descriptor("site/wall", "alpha")
        .descriptor("site/crate", "alpha")
        .side(64.0);
    // **A kit the old bundle would have listed whole**: the palette is one of the two things a note on a
    // single piece made the bundle carry without a bound.
    for n in 0..PALETTE {
        fixture = fixture.descriptor(&palette_id(n), "alpha");
    }
    let root = fixture.build("m");
    let path = root.join("assets/blueprint/maps/m.map.yaml");
    fixtures::edit_map(&path, |map| {
        map.placements.clear();
        map.placements.push(Placed { id: "the-wall".to_owned(), descriptor: "site/wall".to_owned(), ..Placed::default() });
        for n in 1..PLACEMENTS {
            map.placements.push(Placed {
                id: format!("crate@{n}"),
                descriptor: "site/crate".to_owned(),
                at: ((n % 44) as f32 + 2.0, (n / 44) as f32 + 2.0),
                ..Placed::default()
            });
        }
    });
    let ctx = opened(&root);
    // **The map's other notes, and their results**: the bundle repeated each one's text and what came of it,
    // which is the second thing a note made it carry without a bound. Written through the model, so the file
    // is the one the editor reads.
    let mut notes = Notes::default();
    for n in 0..EARLIER_NOTES {
        notes.notes.push(blueprint_model::notes::Note {
            id: format!("n{}", n + 2),
            anchors: vec![Anchor { subject: Subject::Placement("the-wall".to_owned()), role: Role::Change }],
            text: format!("an earlier note about the wall, number {n}: tidy it, and keep the mortar courses level with the course above the doorway so the opening still takes the door frame"),
            state: blueprint_model::notes::State::Resolved {
                ops: vec![format!("000{n}-test")],
                summary: "tidied the wall".to_owned(),
                assumptions: vec!["the wall keeps its height".to_owned()],
                captures: vec!["before.png".to_owned(), "after.png".to_owned()],
            },
            site: None,
            picture: None,
            history: Vec::new(),
            auto: false,
        });
    }
    notes.save(&blueprint_model::notes::path_for_map(&root.join("assets/blueprint/maps/m.map.yaml")))
        .unwrap_or_else(|e| panic!("the earlier notes were written: {e}"));
    ctx
}

fn opened(root: &std::path::Path) -> Ctx {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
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

#[test]
fn a_note_brief_on_a_big_map_stays_small() {
    let mut ctx = big_ctx(&format!("note_brief_big_{}", std::process::id()));
    let note = serde_json::json!({
        "anchors": [{"subject": {"placement": "the-wall"}, "role": "change"}],
        "text": "make this wall match the others",
    });
    run(&mut ctx, "note_add", note).unwrap();
    run(&mut ctx, "note_send", serde_json::json!({})).unwrap();
    // **The note's id follows the earlier notes'**, which the fixture wrote first, so it is read back rather
    // than guessed: the sent list names it.
    let open = ctx.open.as_ref().expect("the fixture opens a map");
    let library = ctx.project.as_ref().map(|p| &p.library);
    let sent = bevy_dark_factory::ops_notes::state_json(open, library, None, 1001);
    let id = sent["sent"]
        .as_array()
        .and_then(|list| list.iter().find(|n| n["holder"].is_null()).or_else(|| list.first()))
        .and_then(|n| n["id"].as_str())
        .unwrap_or_else(|| panic!("the new note is sent: {sent}"))
        .to_owned();
    run(&mut ctx, "note_claim", serde_json::json!({"id": id, "agent": "omp", "at": 1000})).unwrap();
    // **The wall's last author is the newest line that touched it**: an agent's move, stamped with the note it
    // held — the door `dispatch_noted` is the agent's, and the stamp is the editor's own finding (#703).
    ops::dispatch_noted(&mut ctx, "placement_move", &serde_json::json!({"id": "the-wall", "at": [1.0, 0.0]}), &id)
        .unwrap_or_else(|e| panic!("the move applied: {}", e.0));

    let open = ctx.open.as_ref().unwrap();
    let library = ctx.project.as_ref().map(|p| &p.library);
    let state = bevy_dark_factory::ops_notes::state_json(open, library, Some(&id), 1001);
    // **The map's notes, read back** for the measurement below; the brief's own copy is not used.
    let notes = Notes::load(&blueprint_model::notes::path_for_map(&open.map_path)).unwrap_or_else(|e| panic!("{e}"));
    let brief = &state["brief"];
    let bytes = brief.to_string().len();
    assert!(brief.is_object(), "the note answers with a brief: {state}");
    assert!(bytes <= BRIEF_BYTES, "the brief is {bytes} bytes on a {PLACEMENTS}-placement map, not at most {BRIEF_BYTES}: {brief}");
    // **The bound is a claim about the code, not about a fixture too small to matter.** Both things the old
    // bundle listed whole — the kit's palette, and every earlier note with its text and result — are measured
    // here in the shape that bundle gave them, and each is already past the bound on its own.
    let library = ctx.project.as_ref().expect("the fixture has a project").library.clone();
    let palette: Vec<serde_json::Value> = library.descriptors.iter().map(|d| serde_json::json!({"id": d.id, "extent": d.extent})).collect();
    let palette_bytes = serde_json::to_string(&palette).unwrap_or_default().len();
    assert!(palette_bytes > BRIEF_BYTES, "the kit's palette is {palette_bytes} bytes listed whole, past {BRIEF_BYTES}");
    // **The shape the bundle wrote**: each earlier note with its text, its status and what became of it, which
    // is `result` — ops, summary, assumptions and captures. Measured so, not as a smaller object.
    let earlier: Vec<serde_json::Value> = notes
        .notes
        .iter()
        .filter(|n| n.id != id)
        .map(|n| {
            serde_json::json!({
                "id": n.id,
                "text": n.text,
                "status": n.status(),
                "result": match &n.state {
                    blueprint_model::notes::State::Resolved { ops, summary, assumptions, captures }
                    | blueprint_model::notes::State::Kept { ops, summary, assumptions, captures } => {
                        serde_json::json!({"ops": ops, "summary": summary, "assumptions": assumptions, "captures": captures})
                    }
                    _ => serde_json::Value::Null,
                },
            })
        })
        .collect();
    let earlier_bytes = serde_json::to_string(&earlier).unwrap_or_default().len();
    assert!(earlier_bytes > BRIEF_BYTES, "the map's earlier notes are {earlier_bytes} bytes listed whole, past {BRIEF_BYTES}");
    // **And the brief carries neither**: no palette key, and none of an earlier note's text.
    assert!(brief.get("palette").is_none(), "the palette is shed: {brief}");
    let written = brief.to_string();
    assert!(!written.contains("an earlier note about the wall"), "no earlier note's text is in the brief: {brief}");

    // **`focus` names the wall and who last touched it**, which the bundle never said.
    let focus = brief["focus"].as_array().unwrap_or_else(|| panic!("the brief has a focus list: {brief}"));
    let wall = focus
        .iter()
        .find(|a| a["subject"]["placement"] == "the-wall")
        .unwrap_or_else(|| panic!("focus names the wall: {brief}"));
    assert_eq!(wall["role"], "change", "the wall is the thing to work: {wall}");
    assert_eq!(wall["piece"], "site/wall", "focus names the piece, not only its id: {wall}");
    assert!(wall.get("at").is_some(), "focus carries the piece's transform: {wall}");
    assert!(wall.get("look").is_some(), "focus carries the piece's look: {wall}");
    assert_eq!(wall["last_author"]["source"], "agent", "the wall's author is the line that last moved it: {wall}");
    assert_eq!(wall["last_author"]["op"], "placement_move", "the line that touched it is named: {wall}");
    assert_eq!(wall["last_author"]["note"].as_str(), Some(id.as_str()), "the line was stamped with the note the agent held: {wall}");
    assert_eq!(wall["at"], serde_json::json!([1.0, 0.0]), "focus reads the piece as it stands now, not as the note found it: {wall}");

    // **The palette is gone and the kinds near the anchors took its place.**
    assert!(brief.get("palette").is_none(), "the whole palette is shed: {brief}");
    assert!(brief["kinds"].is_array(), "the kinds near the anchors stand where the palette was: {brief}");

    // **`near` is capped**, and `far` counts what it did not name: a dozen named kinds and the rest under
    // `other`, never a row per piece.
    assert!(brief["near"].as_array().map_or(0, Vec::len) <= 24, "near is capped: {brief}");
    let far = brief["far"].as_object().unwrap_or_else(|| panic!("far counts the rest by kind: {brief}"));
    let by_kind = far["by_kind"].as_object().unwrap_or_else(|| panic!("far.by_kind holds the counts: {brief}"));
    assert!(by_kind.len() <= 12, "far names at most a dozen kinds: {} in {brief}", by_kind.len());
    assert_eq!(
        far["far_total"].as_u64().unwrap_or(0) + brief["near"].as_array().map_or(0, Vec::len) as u64,
        PLACEMENTS as u64,
        "far_total plus near is every piece on the map: {brief}"
    );

    // **One sentence restates the anchors and their roles.**
    let sentence = brief["sentence"].as_str().unwrap_or_else(|| panic!("the brief has a sentence: {brief}"));
    assert!(sentence.contains("the-wall"), "the sentence names the anchor: {sentence}");
    assert!(sentence.contains("change"), "the sentence names the role: {sentence}");

    // **And it is not the old bundle**: no `pieces`, no `earlier_notes`, no `reach_world`.
    assert!(brief.get("pieces").is_none() && brief.get("earlier_notes").is_none(), "the old bundle is gone: {brief}");
}

/// **The anchors a note holds are what `focus` is built from**, and a Like anchor is a like.
#[test]
fn focus_names_every_anchor_with_its_role() {
    let mut ctx = ctx(&format!("note_brief_focus_{}", std::process::id()));
    let note = serde_json::json!({
        "anchors": [
            {"subject": {"placement": "the-wall"}, "role": "change"},
            {"subject": {"placement": "crate@1"}, "role": "like"},
        ],
        "text": "match the crate's colour",
    });
    run(&mut ctx, "note_add", note).unwrap();
    run(&mut ctx, "note_send", serde_json::json!({})).unwrap();
    run(&mut ctx, "note_claim", serde_json::json!({"id": "n1", "agent": "omp", "at": 1000})).unwrap();
    let open = ctx.open.as_ref().unwrap();
    let library = ctx.project.as_ref().map(|p| &p.library);
    let state = bevy_dark_factory::ops_notes::state_json(open, library, Some("n1"), 1001);
    let focus = state["brief"]["focus"].as_array().unwrap_or_else(|| panic!("{state}"));
    assert_eq!(focus.len(), 2, "one entry per anchor: {state}");
    let like = focus.iter().find(|a| a["role"] == "like").unwrap_or_else(|| panic!("{state}"));
    assert_eq!(like["subject"]["placement"], "crate@1", "{state}");
    assert_eq!(like["piece"], "site/crate", "{state}");
}

/// **An anchor whose piece has gone says so**, rather than reading as a piece with no transform: an agent
/// that read `focus` as "there is a wall here" would work ground that stands empty.
#[test]
fn an_anchor_whose_piece_has_gone_is_named_missing() {
    let mut ctx = ctx(&format!("note_brief_gone_{}", std::process::id()));
    // **A crate of its own**, written into the map with the id this test names, so the note points at a piece
    // the map once held and the removal is the registry's.
    let made = "the-crate".to_owned();
    ctx.open
        .as_mut()
        .expect("the fixture opens a map")
        .map
        .placements
        .push(Placed { id: made.clone(), descriptor: "site/crate".to_owned(), at: (40.0, 40.0), ..Placed::default() });
    ctx.source = Source::Agent;
    let note = serde_json::json!({
        "anchors": [{"subject": {"placement": made}, "role": "change"}],
        "text": "move this one",
    });
    run(&mut ctx, "note_add", note).unwrap();
    run(&mut ctx, "note_send", serde_json::json!({})).unwrap();
    // **The person takes the crate away.**
    ctx.source = Source::Human;
    run(&mut ctx, "placement_remove", serde_json::json!({"id": made})).unwrap();

    let open = ctx.open.as_ref().unwrap();
    let library = ctx.project.as_ref().map(|p| &p.library);
    let state = bevy_dark_factory::ops_notes::state_json(open, library, Some("n1"), 1001);
    let focus = state["brief"]["focus"].as_array().unwrap_or_else(|| panic!("{state}"));
    let gone = focus.iter().find(|a| a["subject"]["placement"] == made.as_str()).unwrap_or_else(|| panic!("{state}"));
    assert_eq!(gone["missing"], true, "the anchor names a piece that is no longer on the map: {gone}");
    assert!(gone.get("piece").is_none(), "a piece that is not there has no piece to name: {gone}");
}

/// **A map with more kinds than the brief names, and pieces whose names would shadow its own numbers**, is still
/// bounded: `far.by_kind` names a dozen, `other` counts the rest, and a piece called `other` is a piece.
///
/// **Built as a value, never dispatched**: this is the brief's own reading of a map, so the map has no need to
/// satisfy the library (`placement_move` would refuse a descriptor nothing defines, and the point here is the
/// counting, not the registry).
#[test]
fn the_kinds_are_capped_and_a_piece_named_other_cannot_shadow_the_total() {
    let root = fixtures::Fixture::new(&format!("note_brief_kinds_{}", std::process::id())).descriptor("site/wall", "alpha").side(64.0).build("m");
    let ctx = opened(&root);
    let mut open = ctx.open.clone().expect("the fixture opens a map");
    open.map.placements.clear();
    open.map.placements.push(Placed { id: "the-wall".to_owned(), descriptor: "site/wall".to_owned(), ..Placed::default() });
    for n in 0..40 {
        open.map.placements.push(Placed { id: format!("p{n}"), descriptor: format!("kind_{n}"), at: (n as f32, 1.0), ..Placed::default() });
    }
    // **Two kinds spelled like the brief's own keys**, which a flat map of counts would let shadow the total.
    open.map.placements.push(Placed { id: "a".to_owned(), descriptor: "other".to_owned(), ..Placed::default() });
    open.map.placements.push(Placed { id: "b".to_owned(), descriptor: "far_total".to_owned(), ..Placed::default() });
    let mut notes = Notes::default();
    notes.add_on(&open.map, vec![Anchor { subject: Subject::Placement("the-wall".to_owned()), role: Role::Change }], (0.0, 0.0, 0.0, 0.0, 0.0), "the wall")
        .unwrap_or_else(|e| panic!("{e}"));

    let brief = bevy_dark_factory::ops_notes::brief(&open, &notes, "n1", None, None).expect("the note has a brief");
    let far = &brief["far"];
    let by_kind = far["by_kind"].as_object().unwrap_or_else(|| panic!("{brief}"));
    assert!(by_kind.len() <= 12, "a dozen kinds at most: {brief}");
    assert!(brief["kinds"].as_array().map_or(0, Vec::len) <= 12, "and `kinds` is capped too: {brief}");
    let total = open.map.placements.len() as u64;
    let near = brief["near"].as_array().map_or(0, Vec::len) as u64;
    assert_eq!(far["far_total"].as_u64().unwrap_or(0), total - near, "every piece but `near`'s is counted: {brief}");
    assert_eq!(
        far["other"].as_u64().unwrap_or(0) + by_kind.values().filter_map(serde_json::Value::as_u64).sum::<u64>(),
        total - near,
        "the dozen named and `other` together are the total, whatever a piece is called: {brief}"
    );
    assert!(brief["sentence"].as_str().is_some_and(|s| s.contains("the-wall")), "the sentence is never shed: {brief}");
}
