//! **One step of an agent's turn can be taken back on its own, and a jump says what it will cost first**
//! (UX-09, #743).
//!
//! # The problem
//!
//! UX-08 (#739) opens a turn into its steps, so a person can see where each step's work landed. What they
//! could do about one they disliked was still all-or-nothing: Undo takes the whole turn, and a click on a
//! line of the history jumps there and silently undoes every entry above it — the person's own included.
//!
//! # What the research says
//!
//! Regional undo produced the result participants expected in 86% of all cases, against 47% for personal
//! undo and 22% for global undo (Seifried et al. 2012, 10.1145/2207676.2208690). But raw-TLX workload ran
//! from 43.5 for selective undo to 31.9 for world undo (Rasch et al. 2024, 10.1145/3613904.3642864): the
//! selective undo costs the person effort **unless its consequences are shown**. And An undo system does a
//! local undo where the command commutes and warns the person where it does not (Abowd & Dix 1992,
//! 10.1016/0953-5438(92)90021-7).
//!
//! So the two halves of this file are one design: **a step's undo goes through the one footprint guard**
//! (UX-06, #737: an operation cannot be undone if it conflicts with a later operation unless that one is
//! undone first — Prakash & Knister 1992, 10.1145/143457.143527), and **a jump shows the blockers before it
//! runs**, which is the once-only dialog that halved Azurite's backtracking time (386.3 s against 768.8 s,
//! p < 0.01 — Yoon & Myers 2015, 10.1109/icse.2015.43).
//!
//! # What is being proved
//!
//! 1. With two steps and a person's edit overlapping step 2 only, undoing step 1 takes exactly step 1's ids
//!    and leaves the person's edit standing.
//! 2. Undoing step 2 is refused and names the person's edit.
//! 3. A jump into the turn shows the table before undoing anything, and undoes only on the second press.

use bevy::prelude::*;
use bevy_dark_factory::editor::{self, EditorState, HistoryTree};
use bevy_dark_factory::history_blockers::{Asked, Picked, Who};
use bevy_dark_factory::ops::{self, Entry, oplog_path, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_gooey::{SectionOpen, TableRow};
use serde_json::json;

use crate::fixtures;

/// The two steps the agent declares, so a failure names the row that is wrong.
const STEP_ONE: &str = "lay the crates in a row";
const STEP_TWO: &str = "leave the corner clear";

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("step_undo_{tag}_{}", std::process::id()))
        .descriptor("crate", "alpha")
        .descriptor("lamp", "alpha")
        .place("crate", (1.0, 1.0))
        .side(16.0)
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    updates(&mut app, 8);
    open_the_history(&mut app);
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// One operation of the agent's turn, and its id.
fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) -> String {
    let answer = call(
        app,
        "blueprint/operation_apply",
        json!({"operation": operation, "parameters": parameters, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    answer["operation_id"].as_str().unwrap_or_else(|| panic!("no operation id: {answer}")).to_owned()
}

fn plan(app: &mut App, first: &str, second: &str) -> String {
    apply(
        app,
        "plan_set",
        json!({"items": [{"text": first, "status": "doing"}, {"text": second, "status": "pending"}]}),
    )
}

/// **A two-step turn whose second step is a crate, with a person's own edit after it.**
///
/// Step one lays one crate, step two lays a second, and then the person moves their own lamp onto the
/// second crate's cell, so their edit overlaps step 2 only.
fn a_two_step_turn_with_a_persons_edit(tag: &str) -> (App, StepIds) {
    let mut app = editor(tag);
    let planned = plan(&mut app, STEP_ONE, STEP_TWO);
    let first = apply(&mut app, "placement_add", json!({"piece": "crate", "at": [4.0, 1.0]}));
    let replanned = apply(
        &mut app,
        "plan_set",
        json!({"items": [{"text": STEP_ONE, "status": "done"}, {"text": STEP_TWO, "status": "doing"}]}),
    );
    let second = apply(&mut app, "placement_add", json!({"piece": "crate", "at": [10.0, 1.0]}));
    let presented = call(
        &mut app,
        "blueprint/present",
        json!({
            "title": "two crates",
            "summary": "laid two crates along the wall",
            "operation_ids": [planned, first, replanned, second],
        }),
    );
    assert!(!presented.to_string().contains("refused"), "the presentation was refused: {presented}");
    updates(&mut app, 3);
    let ids = StepIds { first: first.clone(), second: second.clone() };

    // **The person's own edit, on the ground step two laid.** `place_for_test` is the click's own path, so
    // the entry this makes is the person's, and the log line it writes is a person's by the same rule.
    let crate_two = app
        .world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.id != "crate@0" && p.at == (10.0, 1.0))
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("step two's crate is on the map"));
    editor::drop_for_test(app.world_mut(), &crate_two, (10.0, 2.0));
    updates(&mut app, 3);
    (app, ids)
}

struct StepIds {
    first: String,
    second: String,
}

fn open_the_history(app: &mut App) {
    let tree = history_tree(app);
    let world = app.world_mut();
    let mut at = tree;
    let section = loop {
        at = world.get::<ChildOf>(at).map(ChildOf::parent).expect("the history list stands in a gooey section");
        if world.get::<SectionOpen>(at).is_some() {
            break at;
        }
    };
    world.entity_mut(section).insert(SectionOpen(true));
    updates(app, 4);
}

fn history_tree(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<HistoryTree>>().single(world).expect("the INSPECTOR draws one history list")
}

fn row_label(world: &World, entity: Entity) -> Option<String> {
    if let Some(text) = world.get::<Text>(entity)
        && !text.0.is_empty()
    {
        return Some(text.0.clone());
    }
    world.get::<Children>(entity)?.iter().find_map(|kid| row_label(world, kid))
}

fn drawn_rows(app: &mut App) -> Vec<(u64, String)> {
    let tree = history_tree(app);
    let world = app.world_mut();
    let mut q = world.query::<(&TableRow, Entity)>();
    let found: Vec<(u64, Entity)> = q.iter(world).filter(|(row, _)| row.table == tree).map(|(row, e)| (row.key, e)).collect();
    found.iter().filter_map(|(key, e)| row_label(world, *e).map(|label| (*key, label))).collect()
}

fn the_log(app: &App) -> Vec<Entry> {
    ops::read_entries(&oplog_path(app.world().resource::<Project>()))
}

fn placements(app: &App) -> usize {
    app.world().resource::<OpenMap>().map.placements.len()
}

/// **Pick a step's row in the history and press the bar's "Undo step"**, the way a person does.
fn undo_the_step(app: &mut App, step: usize) {
    let key = editor::step_row_key_for_test(app.world(), Some(step)).unwrap_or_else(|| panic!("the history draws no row for step {step}"));
    editor::click_history_key_for_test(app.world_mut(), key);
    updates(app, 3);
    let picked = app.world().resource::<Picked>().0.clone().unwrap_or_else(|| panic!("a click on a step's row picked nothing"));
    assert_eq!(picked.step, Some(step), "the pick names the step that was pressed: {picked:?}");
    editor::press_undo_step_for_test(app.world_mut());
    updates(app, 3);
}

/// **Undoing step 1 takes exactly step 1's ids, and the person's edit on step 2's ground stands.**
#[test]
fn undoing_a_step_takes_exactly_its_changes() {
    let (mut app, ids) = a_two_step_turn_with_a_persons_edit("step_one");
    let before = app.world().resource::<OpenMap>().map.clone();
    assert_eq!(placements(&app), 3, "the fixture's crate and the turn's two");
    let log_before = the_log(&app).len();

    undo_the_step(&mut app, 0);

    let after = app.world().resource::<OpenMap>().map.clone();
    let gone: Vec<&str> = before.placements.iter().map(|p| p.id.as_str()).filter(|id| !after.placements.iter().any(|p| p.id == *id)).collect();
    assert_eq!(gone.len(), 1, "exactly one change was taken back, step 1's: {gone:?}");
    // **The log took back step 1's line and nothing else.**
    let log = the_log(&app);
    let undo_lines: Vec<&Entry> = log[log_before..].iter().filter(|l| l.undoes.is_some()).collect();
    assert_eq!(undo_lines.len(), 1, "one undo line was written, for step 1's one change: {undo_lines:?}");
    assert_eq!(undo_lines[0].undoes.as_deref(), Some(ids.first.as_str()), "and it took back step 1's change");
    let asked: Vec<&str> = vec![ids.first.as_str(), ids.second.as_str()];
    let stand = ops::standing(&log, &asked);
    assert!(!stand[0].stands, "step 1's crate is taken back");
    assert!(stand[1].stands, "step 2's crate stands");
    // **And the person's edit is untouched.**
    let moved = after.placements.iter().find(|p| p.at == (10.0, 2.0));
    assert!(moved.is_some(), "the person's own edit stands where they put it: {:?}", after.placements.iter().map(|p| (p.id.clone(), p.at)).collect::<Vec<_>>());
    // **One redo puts the step back**, and the pick is spent.
    assert_eq!(app.world().resource::<EditorState>().redo_depth(), 1, "the step is one redo");
    assert!(app.world().resource::<Picked>().0.is_none(), "an undone step is no longer picked");
}

/// **Undoing step 2 is refused, and the refusal names the person's edit.**
#[test]
fn undoing_a_step_the_persons_edit_overlaps_is_refused_and_names_it() {
    let (mut app, _ids) = a_two_step_turn_with_a_persons_edit("step_two_refused");
    let before = app.world().resource::<OpenMap>().map.clone();
    let mine = the_log(&app)
        .iter()
        .rev()
        .find(|line| line.op == "placement_move" && line.source == Source::Human)
        .map(|line| line.operation_id.clone())
        .expect("the person's move is in the log");
    let log_before = the_log(&app).len();

    undo_the_step(&mut app, 1);

    let sentence = app.world().resource::<EditorState>().status.problem_text().to_owned();
    assert!(sentence.contains(&mine), "the refusal names the person's line `{mine}`: {sentence}");
    let table = app
        .world()
        .resource::<Asked>()
        .0
        .clone()
        .unwrap_or_else(|| panic!("a refused step puts the blocker table up"));
    assert!(table.rows.iter().any(|r| r.who == Who::You), "the table says the person made the blocking change: {table:?}");
    assert_eq!(app.world().resource::<OpenMap>().map, before, "a refused step changed nothing");
    assert_eq!(the_log(&app).len(), log_before, "and nothing was written to the log");
    assert_eq!(app.world().resource::<EditorState>().redo_depth(), 0, "and nothing is waiting to be redone");
}

/// **A jump into the turn shows the blocker table first, and undoes only on the second press.**
#[test]
fn a_jump_shows_its_blockers_before_it_undoes_anything() {
    let (mut app, _ids) = a_two_step_turn_with_a_persons_edit("jump_price");
    let depth = app.world().resource::<EditorState>().undo_depth();
    let before = app.world().resource::<OpenMap>().map.clone();
    // **Before the turn**: the jump would take back the agent's turn and the person's own edit after it.
    let target = depth.saturating_sub(2);
    assert!(target < depth.saturating_sub(1), "the turn and the person's edit are two entries: {depth}");

    // **The first press is the question.**
    editor::click_history_line_for_test(app.world_mut(), target);
    updates(&mut app, 3);
    assert_eq!(app.world().resource::<EditorState>().undo_depth(), depth, "the first press undid something");
    assert_eq!(app.world().resource::<OpenMap>().map, before, "the first press changed the map");
    let asked = app
        .world()
        .resource::<Asked>()
        .0
        .clone()
        .unwrap_or_else(|| panic!("the jump asked nothing, so there is no table for the person to read"));
    assert!(asked.rows.iter().any(|r| r.who == Who::You), "the table names the person's own change: {asked:?}");
    assert!(asked.rows.iter().any(|r| r.who == Who::TheAgent), "and the agent's turn: {asked:?}");

    // **The second press is the jump.**
    editor::click_history_line_for_test(app.world_mut(), target);
    updates(&mut app, 3);
    assert!(app.world().resource::<EditorState>().undo_depth() < depth, "the second press did not jump");
    assert!(app.world().resource::<Asked>().0.is_none(), "the question is spent once answered");
}
