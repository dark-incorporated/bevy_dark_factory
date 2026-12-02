//! **Operations are found by the kind of thing the person pointed at** (#725, NS-21).
//!
//! A Night Shift holding a note on a piece searched the registry — 138 operations in a default build — for
//! the verbs that apply to it, and the bench's wishes ask "which operation places this". The answer is a
//! table from what was pointed at to the operations that fit it: `ops::families(AnchorKind)`.
//!
//! `blueprint_list_operations kind=` answers the same compact rows #722 made, filtered by that table and
//! ranked by `query` when there is one; `kind` with `operation` is refused, because one is a filter and the
//! other is a name. And the note's brief (#715) gains `operations`: at most 8 rows fitting the kinds of the
//! note's **Change** anchors, ranked by the note's own text.
//!
//! DOIs this test stands on:
//! - 10.48550/arxiv.2505.03275 (Gan et al. 2025), p3 l31: "The key idea of RAG-MCP is to avoid presenting all
//!   tools to the language model at once, and instead dynamically retrieve a relevant subset of tools based on
//!   the user's query" — the subset the point makes relevant, not the registry.
//! - 10.1145/3613904.3642579 (De La Torre et al. 2024), p6 l343: "The output is a filtered, relevant summary of
//!   the scene, which is then used for conditioning subsequent modules like the Builder".

use bevy::prelude::*;
use blueprint_model::notes::AnchorKind;
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

/// **How many operation rows a brief's `operations` may carry**: the issue's number.
const BRIEF_OPERATIONS: usize = 8;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Result<Value, String> {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => return Err(format!("no method `{method}` is registered")),
    };
    app.world_mut().run_system_with(id, Some(params)).map_err(|e| format!("{method}: {e:?}"))?.map_err(|e| format!("{method}: {e:?}"))
}

/// **The names a `kind` answer carries**, in the order it gives them.
fn names(answer: &Value) -> Vec<String> {
    answer["operations"].as_array().map_or_else(Vec::new, |rows| rows.iter().filter_map(|r| r["operation"].as_str().map(str::to_owned)).collect())
}

/// **1. `kind: "placement"` returns only `placement_*` rows, and `placement_remove` is one of them.**
#[test]
fn a_placement_kind_returns_only_the_placement_operations() {
    let mut app = editor("ops_kind_placement");
    let answer = call(&mut app, "blueprint/operation_list", json!({"kind": "placement"})).unwrap_or_else(|e| panic!("{e}"));
    let listed = names(&answer);
    assert!(!listed.is_empty(), "a placement kind names the placement operations: {answer}");
    let strays: Vec<&String> = listed.iter().filter(|n| !n.starts_with("placement_")).collect();
    assert!(strays.is_empty(), "a placement kind names no operation outside `placement_*`: {strays:?} in {listed:?}");
    assert!(listed.iter().any(|n| n == "placement_remove"), "removing a piece fits a piece: {listed:?}");
    // **The rows are #722's compact ones**: a name, a summary and how it is undone, and no parameters.
    for row in answer["operations"].as_array().expect("rows") {
        assert!(row["summary"].as_str().is_some_and(|s| !s.is_empty()), "a row carries its sentence: {row}");
        assert!(row["undo"].as_str().is_some(), "a row says how it is undone: {row}");
        assert!(row.get("parameters").is_none(), "the index carries no parameters: {row}");
    }
}

/// **2. `kind: "region"` includes `volume_edit` and no `placement_*` row.**
#[test]
fn a_region_kind_names_the_ground_operations_and_no_piece_operation() {
    let mut app = editor("ops_kind_region");
    let answer = call(&mut app, "blueprint/operation_list", json!({"kind": "region"})).unwrap_or_else(|e| panic!("{e}"));
    let listed = names(&answer);
    assert!(listed.iter().any(|n| n == "volume_edit"), "a region is carved: {listed:?}");
    assert!(!listed.iter().any(|n| n.starts_with("placement_")), "a region is not a piece: {listed:?}");
    // **The same answer for a cell**: both are ground.
    let cell = call(&mut app, "blueprint/operation_list", json!({"kind": "cell"})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(names(&cell), listed, "a cell and a region are the same family: {cell} against {answer}");
}

/// **3. The registry's table is the issue's table, and every name in it exists.**
#[test]
fn every_family_prefix_is_a_registered_operation() {
    for kind in [AnchorKind::Placement, AnchorKind::Cell, AnchorKind::Region, AnchorKind::StyleArea] {
        let prefixes = ops::families(kind);
        assert!(!prefixes.is_empty(), "{kind:?} names a family");
        for prefix in prefixes {
            let hits: Vec<&'static str> = ops::registry().iter().map(|o| o.name()).filter(|n| n.starts_with(prefix)).collect();
            assert!(!hits.is_empty(), "`{prefix}` is a prefix of no operation: {:?}", prefixes);
        }
    }
    // **The table's two sides**: what a placement answers and what a region answers do not overlap, because a
    // family is the verbs that fit one kind of thing.
    let placement: Vec<&str> = ops::families(AnchorKind::Placement).to_vec();
    let ground: Vec<&str> = ops::families(AnchorKind::Region).to_vec();
    assert!(placement.iter().all(|p| !ground.contains(p)), "{placement:?} and {ground:?} are two families");
}

/// **4. `kind` with `operation` is refused**: one is a filter and the other is a name.
#[test]
fn a_kind_together_with_an_operation_name_is_refused() {
    let mut app = editor("ops_kind_both");
    let refused = call(&mut app, "blueprint/operation_list", json!({"kind": "placement", "operation": "placement_add"}))
        .expect_err("one or the other");
    assert!(refused.contains("kind") && refused.contains("operation"), "{refused}");
    let unknown = call(&mut app, "blueprint/operation_list", json!({"kind": "tile"})).expect_err("no such kind");
    assert!(unknown.contains("tile") && unknown.contains("placement"), "the refusal names the kinds there are: {unknown}");
}

fn ctx(tag: &str) -> Ctx {
    let root = fixtures::Fixture::new(tag).descriptor("site/wall", "alpha").place("site/wall", (1.5, 1.5)).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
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

fn run(ctx: &mut Ctx, op: &str, p: Value) -> Result<String, String> {
    match ops::dispatch(ctx, op, &p) {
        Ok(Applied::Done { outcome, .. }) => Ok(outcome.summary),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

/// **5. A note on a piece, asking to remove it, has `placement_remove` first among at most 8 rows.**
#[test]
fn the_briefs_operations_fit_the_piece_the_note_points_at() {
    let mut ctx = ctx(&format!("ops_brief_{}", std::process::id()));
    let wall = ctx.open.as_ref().unwrap().map.placements[0].id.clone();
    let note = json!({
        "anchors": [{"subject": {"placement": wall}, "role": "change"}],
        "text": "remove this crate",
    });
    run(&mut ctx, "note_add", note).unwrap();
    run(&mut ctx, "note_send", json!({})).unwrap();
    run(&mut ctx, "note_claim", json!({"id": "n1", "agent": "omp", "at": 1000})).unwrap();

    let open = ctx.open.as_ref().unwrap();
    let library = ctx.project.as_ref().map(|p| &p.library);
    let state = bevy_dark_factory::ops_notes::state_json(open, library, Some("n1"), 1001);
    let list = state["brief"]["operations"].as_array().unwrap_or_else(|| panic!("the brief names the operations that fit: {state}"));
    assert!(!list.is_empty(), "the brief names at least one operation: {state}");
    assert!(list.len() <= BRIEF_OPERATIONS, "at most {BRIEF_OPERATIONS} rows: {state}");
    // **The family is the one the issue's table names for a piece**: `placement_` and nothing else, which the
    // registry's other piece-editing verbs (`piece_*`, `run_*`) do not answer, because they edit a library piece
    // or a run rather than the row a note points at.
    let listed: Vec<&str> = list.iter().filter_map(|r| r["operation"].as_str()).collect();
    assert!(listed.iter().all(|n| n.starts_with("placement_")), "every row fits a piece: {listed:?}");
    assert_eq!(listed.first().copied(), Some("placement_remove"), "the note says \"remove this crate\", so the remove is first: {listed:?}");
}

/// **6. Every registered operation fits a kind or says it has none** (#725 review, item 4).
///
/// The table is a hand-kept list of prefixes, so nothing said a new operation had one: `fill`,
/// `forest_scatter` and `water_place` were registered and in no family, and fell out of `kind=` and out of a
/// note's brief in silence. This walks the compiled registry, so an operation behind a feature this build turns
/// on is covered too.
#[test]
fn every_operation_fits_a_kind_or_says_it_has_none() {
    // **One list, read off the registry**, so the failure names everything missing at once rather than the first.
    let mut homeless: Vec<&'static str> = Vec::new();
    for op in ops::registry() {
        let name = op.name();
        let in_a_family = AnchorKind::ALL.iter().any(|kind| ops::fits(name, *kind));
        if !in_a_family && !ops::has_no_kind(name) {
            homeless.push(name);
        }
        // **And never both**: an operation the point does not fit, listed as fitting none, must not also answer a
        // `kind=`, or the two answers would disagree about it.
        assert!(
            !(in_a_family && ops::has_no_kind(name)),
            "`{name}` is in a family and in NO_KIND at once: one answer, not two"
        );
    }
    assert!(
        homeless.is_empty(),
        "these operations fit no kind and say so nowhere, so `blueprint_list_operations kind=` and a note's brief \
         drop them in silence: {homeless:?}. Add each to `ops::families` (a family that can make it) or to \
         `ops::NO_KIND` (a decision that a note's point does not name what it acts on)."
    );
    // **And `NO_KIND` names no operation that is not registered**, so a renamed operation cannot rot in it.
    let registered: Vec<&'static str> = ops::registry().iter().map(|op| op.name()).collect();
    let ghosts: Vec<&&str> = ops::NO_KIND.iter().filter(|n| !registered.contains(n)).collect();
    assert!(ghosts.is_empty(), "`NO_KIND` names operations this build does not register: {ghosts:?}");
}

/// **7. Every kind is in `ALL` and names itself back** (#725 review, item 4).
///
/// `AnchorKind::of` is the authority and is an exhaustive match with no `_` arm, so a new `Subject` variant fails
/// to compile there. This holds the other half — `ALL`, which a refusal prints and every test walks — to it.
#[test]
fn every_kind_is_in_all_and_round_trips_through_its_word() {
    let subjects = [
        blueprint_model::notes::Subject::Placement("p".to_owned()),
        blueprint_model::notes::Subject::Cell(0, 0),
        blueprint_model::notes::Subject::Region { rect: [0.0, 0.0, 1.0, 1.0] },
        blueprint_model::notes::Subject::StyleArea("design/x".to_owned()),
        blueprint_model::notes::Subject::LibraryPiece("site/wall".to_owned()),
    ];
    for subject in &subjects {
        let kind = AnchorKind::of(subject);
        assert!(AnchorKind::ALL.contains(&kind), "{kind:?} is a kind `of` gives and `ALL` leaves out: {:?}", AnchorKind::ALL);
        assert_eq!(AnchorKind::named(kind.id()), Some(kind), "{:?} does not read back from its own word `{}`", kind, kind.id());
    }
    assert_eq!(AnchorKind::ALL.len(), subjects.len(), "`ALL` names one kind per `Subject` variant: {:?} against {subjects:?}", AnchorKind::ALL);
    assert_eq!(AnchorKind::named("tile"), None, "a word that is not a kind names nothing");
}

/// **8. Every operation that writes a row of the map fits a kind**, which is the set an agent working a note needs:
/// the operations that change what stands on the map. The ones that write the map as a *file* — `map_save`,
/// `map_create`, `relations_solve` — are not about a thing on it, and `NO_KIND` names them.
#[test]
fn every_operation_that_changes_what_stands_on_the_map_fits_a_kind() {
    // **The map's own file writes, and the note's walk**, which read or rewrite the whole map rather than one of
    // its things.
    const WHOLE_MAP: &[&str] = &[
        "composition_rename",
        "layout_accept",
        "map_create",
        "map_rename",
        "map_save",
        "map_set_settings",
        "note_undo_work",
        "placements_to_run",
        "relations_solve",
        "run_add",
        "run_remove",
        "run_set",
    ];
    let writers: Vec<&'static str> = ops::registry()
        .iter()
        .filter(|op| op.writes().contains(&"map"))
        .map(|op| op.name())
        .filter(|name| !WHOLE_MAP.contains(name))
        .collect();
    assert!(writers.len() >= 10, "the registry holds the map's writers: {writers:?}");
    let homeless: Vec<&&str> = writers.iter().filter(|name| !AnchorKind::ALL.iter().any(|kind| ops::fits(name, *kind))).collect();
    assert!(
        homeless.is_empty(),
        "these change what stands on the map and fit no kind, so a note's brief cannot offer them: {homeless:?}. \
         A family that can make them, or `ops::NO_KIND` with the reason."
    );
}
