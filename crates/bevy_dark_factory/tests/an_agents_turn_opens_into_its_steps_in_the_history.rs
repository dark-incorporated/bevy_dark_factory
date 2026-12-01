//! **A grouped agent turn opens into its steps, in the history and on the hand-back card** (UX-08, #739).
//!
//! A turn is one row today — "3 changes" — so a person cannot see where their own edits fell inside it, nor what
//! the agent meant to do. Hierarchical history is the standard answer: only the top-level command is listed and
//! undone, and its children go with it (Myers & Kosbie 1996, 10.1145/238386.238526); a panel summarizes as many
//! commands as a user-set granularity says (Kurlander & Feiner 1988, 10.1109/wvl.1988.18020); a flat list is not
//! enough at 5,000 lines, which is why Tableau's chunking culled 61.7% of them (Heer et al. 2008,
//! 10.1109/tvcg.2008.137).
//!
//! # What is being proved
//!
//! 1. **After a turn with two plan steps and one interleaved person edit, the panel shows one turn row, two step
//!    rows and the person's edit marked**, and every operation row is one the log holds, with the log's own
//!    sentence on it.
//! 2. **A turn with no plan shows one step.**
//! 3. **The card lists the two steps**, not one bullet per operation.
//!
//! Every claim is read off a drawn row — gooey's own `TableRow`, walked to its text — or off the log's own
//! `result` sentences, never off a string the test built for itself.

use bevy::picking::events::{Pointer, PointerClick};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::prelude::*;
use bevy_dark_factory::editor::{self, EditorState, HistoryTree};
use bevy_dark_factory::ops::{self, Entry, oplog_path};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_gooey::{SectionOpen, TableRow};

use crate::fixtures;

/// The two steps the agent declares, so a failure names the row that is wrong.
const STEP_ONE: &str = "lay the crates in a row";
const STEP_TWO: &str = "leave the corner clear";

/// The marker a person's own entry carries inside a turn, verbatim from the issue's own words.
const MINE: &str = "mine, during turn";

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("turn_steps_{tag}_{}", std::process::id()))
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
        serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    answer["operation_id"].as_str().unwrap_or_else(|| panic!("no operation id: {answer}")).to_owned()
}

/// **The agent declares a plan**, as a turn starts.
fn plan(app: &mut App) -> String {
    apply(
        app,
        "plan_set",
        serde_json::json!({"items": [{"text": STEP_ONE, "status": "doing"}, {"text": STEP_TWO, "status": "pending"}]}),
    )
}

/// **A two-step turn with one person's own edit in the middle of it**, and the hand-back that closes it.
fn a_two_step_turn(tag: &str) -> App {
    let mut app = editor(tag);
    let planned = plan(&mut app);
    let first = apply(&mut app, "placement_add", serde_json::json!({"piece": "crate", "at": [4.0, 1.0]}));
    // **The person's own edit, between the agent's two**: the entry that has to show inside the turn. Its own
    // piece, because the agent's calls and a click draw from the same id counter and two `crate@1`s would be
    // refused by the map's own check rather than measured.
    editor::place_for_test(app.world_mut(), "lamp", (7.0, 1.0));
    updates(&mut app, 2);
    let second = apply(&mut app, "placement_add", serde_json::json!({"piece": "crate", "at": [10.0, 1.0]}));
    let answer = call(
        &mut app,
        "blueprint/present",
        serde_json::json!({
            "title": "three crates",
            "summary": "laid three crates along the wall",
            "operation_ids": [planned, first, second],
        }),
    );
    assert!(!answer.to_string().contains("refused"), "the presentation was refused: {answer}");
    updates(&mut app, 3);
    app
}

/// **The history list is opened, as a person reading it has it**: a closed section's body is not laid out.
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

/// **What a row of the list draws**, walked to the text: a tree's row holds cells and a cell holds the text.
fn row_label(world: &World, entity: Entity) -> Option<String> {
    if let Some(text) = world.get::<Text>(entity)
        && !text.0.is_empty()
    {
        return Some(text.0.clone());
    }
    world.get::<Children>(entity)?.iter().find_map(|kid| row_label(world, kid))
}

/// Every row of the history list standing in the world now, with its label, in the list's own order.
fn drawn_rows(app: &mut App) -> Vec<String> {
    let tree = history_tree(app);
    let world = app.world_mut();
    let mut q = world.query::<(&TableRow, Entity)>();
    let found: Vec<Entity> = q.iter(world).filter(|(row, _)| row.table == tree).map(|(_, e)| e).collect();
    found.iter().filter_map(|e| row_label(world, *e)).collect()
}

/// **The log, read off disk**: the ground truth the rows are counted against.
fn the_log(app: &App) -> Vec<Entry> {
    ops::read_entries(&oplog_path(app.world().resource::<Project>()))
}

/// **The sentences the log wrote for `ids`**, which is what an operation row must say: the log's own words, never
/// a test's.
fn the_operation_sentences(log: &[Entry], ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| log.iter().find(|line| &line.operation_id == id))
        .filter(|line| line.op != "plan_set")
        .map(|line| line.result.clone().unwrap_or_else(|| line.op.clone()))
        .collect()
}

/// **A step row**, by the status word every step row starts with.
fn step_rows(rows: &[String]) -> Vec<&String> {
    rows.iter()
        .filter(|label| {
            ["done: ", "doing: ", "not started: "].iter().any(|word| label.starts_with(word))
        })
        .collect()
}

/// **One turn row, two step rows and the person's edit marked**, each drawn, and every operation row carrying the
/// log's own sentence for a line the turn covers.
#[test]
fn a_turn_shows_its_steps_and_the_persons_edit_inside_it() {
    let mut app = a_two_step_turn("two_steps");
    let rows = drawn_rows(&mut app);

    let turn = rows
        .iter()
        .find(|label| label.contains("three crates"))
        .unwrap_or_else(|| panic!("the turn's row is not drawn, titled with the hand-back's title: {rows:?}"));
    assert!(
        turn.contains(bevy_dark_factory::follow::THE_AGENT),
        "the turn row says whose change it is: {turn:?}"
    );

    let steps = step_rows(&rows);
    assert_eq!(steps.len(), 2, "the turn's two plan steps are two rows: {rows:?}");
    for step in [STEP_ONE, STEP_TWO] {
        assert!(steps.iter().any(|label| label.contains(step)), "the step `{step}` is not a row: {steps:?}");
    }

    // **The person's one edit, marked and in place, and nothing else marked.**
    let mine: Vec<&String> = rows.iter().filter(|label| label.contains(MINE)).collect();
    assert_eq!(mine.len(), 1, "the person's one edit inside the turn is marked, and only it: {rows:?}");
    assert!(mine[0].contains("you"), "the person's row says whose it is: {:?}", mine[0]);

    // **Every operation row is a line the log holds, with the log's own sentence on it.**
    let log = the_log(&app);
    let want = the_operation_sentences(&log, &app.world().resource::<EditorState>().turn_operations());
    assert_eq!(want.len(), 2, "the turn covers two operations that are work: {want:?}");
    for sentence in &want {
        assert_eq!(
            rows.iter().filter(|label| *label == sentence).count(),
            1,
            "the operation `{sentence}` is one row of the turn, saying what the log said: {rows:?}"
        );
    }
}

/// **A turn with no plan shows one step**, so the middle level is never missing.
#[test]
fn a_turn_with_no_plan_shows_one_step() {
    let mut app = editor("no_plan");
    let a = apply(&mut app, "placement_add", serde_json::json!({"piece": "crate", "at": [4.0, 1.0]}));
    let b = apply(&mut app, "placement_add", serde_json::json!({"piece": "crate", "at": [6.0, 1.0]}));
    call(
        &mut app,
        "blueprint/present",
        serde_json::json!({
            "title": "two crates",
            "summary": "laid two crates along the wall",
            "operation_ids": [a, b],
        }),
    );
    updates(&mut app, 3);

    let rows = drawn_rows(&mut app);
    let steps = step_rows(&rows);
    assert_eq!(steps.len(), 1, "a turn with no plan is one step, not none: {rows:?}");
    assert!(
        steps[0].contains("laid two crates along the wall"),
        "the one step is the hand-back's own summary: {:?}",
        steps[0]
    );
    // **And its two operations are under it**, so the step is not an empty heading.
    let log = the_log(&app);
    for sentence in the_operation_sentences(&log, &[a, b]) {
        assert!(rows.contains(&sentence), "the operation `{sentence}` is a row: {rows:?}");
    }
}

/// **The card lists the two steps**, not one bullet per operation: the person reads the plan the agent followed.
#[test]
fn the_card_lists_the_steps_not_each_operation() {
    let app = a_two_step_turn("card_steps");
    let body = app
        .world()
        .resource::<bevy_dark_factory::present::Presenting>()
        .0
        .clone()
        .expect("the hand-back is presented")
        .body;
    for step in [STEP_ONE, STEP_TWO] {
        assert!(body.contains(step), "the card lists the step `{step}`:\n{body}");
    }
    let block = body
        .split_once("Steps:\n")
        .map(|(_, rest)| rest.split("\n\n").next().unwrap_or(rest))
        .unwrap_or_else(|| panic!("the card has a Steps block:\n{body}"));
    let bullets = block.lines().filter(|line| line.starts_with('\u{2022}')).count();
    assert_eq!(bullets, 2, "two steps are two bullets, not one per operation:\n{body}");

    // **And no operation's sentence is a bullet of its own**, which is what the card used to do.
    let log = the_log(&app);
    let operations = app.world().resource::<EditorState>().turn_operations();
    for sentence in the_operation_sentences(&log, &operations) {
        assert!(
            !block.lines().any(|line| line == format!("\u{2022} {sentence}")),
            "the operation `{sentence}` is a bullet of the card, not a line under a step:\n{body}"
        );
    }
}

/// **A click on a step row is not a jump.** A step is not a position of the session, so a click on one must leave
/// the history where it stands; a jump to a key it does not hold would step the map somewhere nobody asked for.
#[test]
fn a_click_on_a_step_row_is_not_a_jump() {
    let mut app = a_two_step_turn("step_click");
    let depth = app.world().resource::<EditorState>().undo_depth();
    let pieces = app.world().resource::<OpenMap>().map.placements.len();

    let tree = history_tree(&mut app);
    let step = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &TableRow)>();
        q.iter(world)
            .filter(|(_, row)| row.table == tree)
            .find(|(entity, _)| row_label(world, *entity).is_some_and(|label| label.contains(STEP_ONE)))
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("the step's row is not drawn"))
    };
    click(&mut app, step);
    updates(&mut app, 3);

    assert_eq!(
        app.world().resource::<EditorState>().undo_depth(),
        depth,
        "a click on a step row stepped the history"
    );
    assert_eq!(
        app.world().resource::<OpenMap>().map.placements.len(),
        pieces,
        "a click on a step row changed the map"
    );
}

/// **A click on a drawn row**, as a mouse sends it: gooey's own observer answers the same event a real pointer does.
fn click(app: &mut App, row: Entity) {
    use bevy::picking::backend::HitData;
    app.world_mut().trigger(PointerClick {
        entity: row,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: bevy::camera::NormalizedRenderTarget::Image(bevy::camera::ImageRenderTarget {
                    handle: Default::default(),
                    scale_factor: 1.0,
                }),
                position: Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: HitData { camera: Entity::PLACEHOLDER, depth: 0.0, position: None, normal: None, extra: None },
        duration: std::time::Duration::ZERO,
        count: 1,
    });
    app.update();
}
