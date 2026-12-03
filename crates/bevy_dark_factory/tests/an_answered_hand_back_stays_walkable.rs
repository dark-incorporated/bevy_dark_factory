//! **An answered hand-back stays walkable: a Look on a kept turn** (UX-38, #759).
//!
//! `Presenting` holds one slot, and the next hand-back replaces it, so a person who comes back at nine could not see or revisit the five turns
//! before the last. The Agent workspace lists every answered hand-back, newest first, and a Look on a row frames the turn's pieces from the
//! turn ledger (`TurnLedger::walked`), the first check that names a piece, else what the turn touched.
//!
//! # What is proved
//!
//! 1. **Three presented turns, each answered, list three titles**, newest first, each with its answer.
//! 2. **A Look on the middle row frames its first check**, though the turn's second check names another piece: the camera lands on the
//!    middle turn's piece and rings it.
//! 3. **A turn whose ids were undone elsewhere reads as taken back**, in the words the History rows use, and only that turn does.
//! 4. **A turn that named no place is looked at by what it touched.**
//!
//! Every claim is read off a drawn row (`AgentHandBackRow`'s own text) or off the follow's own outline, never a string the test built for itself.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::agent_view::{AgentHandBackRow, AgentTurnLook};
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::follow::Following;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::night_shift::{HandBackAnswer, HandBackHere};
use bevy_dark_factory::present::Reply;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::view::Rig;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::Activate;

use crate::fixtures;

/// One frame of the test clock, seconds: 60 Hz, as the follow's own tests step it.
const FRAME: f32 = 1.0 / 60.0;

/// Seconds the editor runs after a step: far past the follow's ease and dwell.
const FOLLOW_SECONDS: f32 = 6.0;

/// Where each turn's piece is placed, in map metres: far apart, so the camera landing on one of them says which.
const SPOTS: [[f32; 2]; 3] = [[-10.5, -10.5], [10.5, 10.5], [-10.5, 10.5]];

/// How near the camera's focus must end to the piece it framed, in metres.
const FRAMED_WITHIN_M: f32 = 4.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn updates(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("wall", "alpha")
        .place_as("wall@0", "wall", (1.5, 1.5))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    updates(&mut app, 8);
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered, so an agent cannot reach it");
    };
    let answer = app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"));
    updates(app, 4);
    answer
}

fn switch_to(app: &mut App, workspace: Workspace) {
    let id = format!("workspace.{}", workspace.id());
    let command = commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    updates(app, 12);
    assert_eq!(app.world().resource::<Workspace>(), &workspace, "`{id}` did not open the {} workspace", workspace.title());
}

fn press(app: &mut App, reply: Reply) {
    let button = {
        let world = app.world_mut();
        world.query::<(Entity, &HandBackAnswer)>().iter(world).find(|(_, answer)| answer.0 == reply).map(|(entity, _)| entity).expect("the card has that button")
    };
    app.world_mut().commands().trigger(Activate { entity: button });
    updates(app, 6);
}

/// One turn: the agent places a piece at `spot`, hands the turn back with the checks `check_for` builds from the piece's id, and the person keeps it.
/// Returns the operation's id and the piece's.
fn a_kept_turn(app: &mut App, title: &str, spot: [f32; 2], check_for: impl Fn(&str) -> serde_json::Value) -> (String, String) {
    let done = call(app, "blueprint/operation_apply", serde_json::json!({"operation": "placement_add", "parameters": {"piece": "wall", "at": spot}, "dry_run": false}));
    assert_eq!(done["outcome"], "applied", "{done}");
    let placed = app.world().resource::<OpenMap>().map.placements.last().map(|p| p.id.clone()).unwrap_or_else(|| panic!("the map holds no placement"));
    let operation = done["operation_id"].as_str().unwrap_or_else(|| panic!("no operation id: {done}")).to_owned();
    call(
        app,
        "blueprint/present",
        serde_json::json!({
            "title": title,
            "summary": format!("laid {title}"),
            "check": check_for(&placed),
            "operation_ids": [operation],
        }),
    );
    updates(app, frames_of(FOLLOW_SECONDS));
    press(app, Reply::Accept);
    (operation, placed)
}

/// **The Agent workspace open, hand-backs answered in it**, and three kept turns behind it.
fn three_kept_turns(tag: &str) -> (App, Vec<(String, String)>) {
    let mut app = editor(tag);
    switch_to(&mut app, Workspace::Agent);
    app.world_mut().resource_mut::<HandBackHere>().0 = true;
    updates(&mut app, 3);
    let mut turns = Vec::new();
    for (at, spot) in SPOTS.iter().enumerate() {
        let other = turns.first().map(|(_, placed): &(String, String)| placed.clone());
        let turn = a_kept_turn(&mut app, &format!("turn {at}"), *spot, |placed| match (&other, at) {
            // **The middle turn's second check names another turn's piece**: its Look must frame the first.
            (Some(other), 1) => serde_json::json!([{"what": "the piece I laid", "placements": [placed]}, {"what": "the first one", "placements": [other]}]),
            _ => serde_json::json!([{"what": "the piece I laid", "placements": [placed]}]),
        });
        turns.push(turn);
    }
    updates(&mut app, 4);
    (app, turns)
}

/// The text of every answered hand-back's row, in the order drawn.
fn rows(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query_filtered::<&Text, With<AgentHandBackRow>>().iter(world).map(|text| text.0.clone()).collect()
}

/// The Look button of the row that carries `placed` as its place.
fn look_at(app: &mut App, placed: &str) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &AgentTurnLook)>()
        .iter(world)
        .find(|(_, look)| look.placements.first().is_some_and(|first| first == placed))
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no row carries a Look on `{placed}`"))
}

/// **Every piece the follow ringed while the camera played, up to the frame `id` is ringed**, in the order first ringed: the ring lasts a moment, so it is
/// read each frame.
fn ringed_until(app: &mut App, seconds: f32, id: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..frames_of(seconds) {
        app.update();
        for piece in app.world().resource::<Following>().outlined() {
            if !seen.contains(piece) {
                seen.push(piece.clone());
            }
        }
        if seen.iter().any(|piece| piece == id) {
            break;
        }
    }
    seen
}

/// **Three answered turns are three rows**, newest first, each saying how it was answered.
#[test]
fn three_answered_turns_list_three_titles() {
    let (mut app, _) = three_kept_turns("walk_three_titles");
    assert_eq!(rows(&mut app), ["kept: turn 2", "kept: turn 1", "kept: turn 0"], "the Agent workspace lists every answered hand-back, newest first");
}

/// **A Look on the middle row frames its first check**: the camera goes to the Map, lands on the middle turn's piece and rings it, not the piece the
/// turn's second check named.
#[test]
fn a_look_on_the_middle_row_frames_its_first_check() {
    let (mut app, turns) = three_kept_turns("walk_look_middle");
    let middle = turns[1].1.clone();
    let first = turns[0].1.clone();
    let look = look_at(&mut app, &middle);
    app.world_mut().commands().trigger(Activate { entity: look });
    let ringed = ringed_until(&mut app, FOLLOW_SECONDS, &middle);

    assert_eq!(app.world().resource::<Workspace>(), &Workspace::Map, "a Look goes to the Map first, as a change's does");
    let origin = app.world().resource::<OpenMap>().map.origin;
    let at = Vec3::new(origin.0 + SPOTS[1][0], origin.1, origin.2 + SPOTS[1][1]);
    // The ring rises as the ease begins; the camera lands a moment after.
    for _ in 0..frames_of(FOLLOW_SECONDS) {
        if app.world().resource::<Rig>().focus.distance(at) <= FRAMED_WITHIN_M {
            break;
        }
        app.update();
    }
    let focus = app.world().resource::<Rig>().focus;
    assert!(focus.distance(at) <= FRAMED_WITHIN_M, "the camera did not land on the middle turn's piece: focus {focus:?}, the piece is at {at:?}");
    assert!(ringed.contains(&middle), "the middle turn's piece is not ringed: {ringed:?}");
    assert!(!ringed.contains(&first), "the turn's second check was framed instead of its first: {ringed:?}");
}

/// **A turn whose ids were undone elsewhere reads as taken back**, in the History rows' own words, and the other turns do not.
#[test]
fn a_turn_undone_elsewhere_reads_as_taken_back() {
    let (mut app, turns) = three_kept_turns("walk_taken_back");
    let answer = call(&mut app, "blueprint/operation_undo", serde_json::json!({"operation_id": turns[0].0, "dry_run": false}));
    assert_eq!(answer["outcome"], "applied", "{answer}");
    updates(&mut app, 6);
    assert_eq!(
        rows(&mut app),
        ["kept: turn 2", "kept: turn 1", "kept: turn 0, taken back"],
        "the turn whose change was undone reads as taken back, and the two that stand do not"
    );
}

/// **A turn that named no place is looked at by what it touched.**
#[test]
fn a_turn_with_no_check_is_looked_at_by_its_pieces() {
    let mut app = editor("walk_no_check");
    switch_to(&mut app, Workspace::Agent);
    app.world_mut().resource_mut::<HandBackHere>().0 = true;
    updates(&mut app, 3);
    let (_, placed) = a_kept_turn(&mut app, "bare", SPOTS[2], |_| serde_json::json!([]));
    updates(&mut app, 4);
    let look = look_at(&mut app, &placed);
    app.world_mut().commands().trigger(Activate { entity: look });
    let ringed = ringed_until(&mut app, FOLLOW_SECONDS, &placed);
    assert!(ringed.contains(&placed), "the turn named no check, so its Look frames what it touched: {ringed:?}");
}
