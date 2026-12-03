//! **A refused undo shows its blocker at the piece, rings it, and offers to undo it first** (UX-39, #760).
//!
//! An agent removes two pieces, the person drags a third that sits after them on the map, and the agent hands the turn back. The turn is one
//! Cmd+Z entry, and putting those two pieces back would push the dragged one along, so the log refuses (`moved_under_a_put_back`). The refusal
//! named the blocker in a sentence, but in Look the sentence is a toast that offered nothing: the person could not see which piece, or reach
//! the line that stood in the way.
//!
//! # What is proved
//!
//! 1. **Cmd+Z changes nothing and the toast names the blocker's piece**: it has a Show and an "Undo it first".
//! 2. **Show selects exactly the blocker** (the target lock holds that piece and no other) and **rings it** through the follow's own outline.
//! 3. **"Undo it first" takes the blocker's line back, and the same Cmd+Z then succeeds**: the turn's pieces are back, and the dragged one
//!    is where it stood before the drag.
//!
//! Everything is read off the drawn toast (`bevy_gooey::Toast`) and the map, never off a string the test built.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::editor::{EditorState, TargetLock, drop_for_test, undo_for_test};
use bevy_dark_factory::follow::Following;
use bevy_dark_factory::harness;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::shell_view::ShellView;
use bevy_gooey::{Toast, ToastAction};

use crate::fixtures;

/// One frame of the test clock, seconds: 60 Hz, as the follow's own tests step it.
const FRAME: f32 = 1.0 / 60.0;

/// Seconds the editor runs after Show: past the follow's ease, inside its ring.
const FOLLOW_SECONDS: f32 = 6.0;

/// Where the piece the person drags stands, and where the drag leaves it, in map metres.
const BLOCKER_FROM: (f32, f32) = (10.5, 10.5);
const BLOCKER_TO: (f32, f32) = (-6.5, 8.5);

fn updates(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("wall", "alpha")
        .place_as("wall@0", "wall", (-10.5, -10.5))
        .place_as("wall@1", "wall", (-10.5, 10.5))
        .place_as("wall@2", "wall", BLOCKER_FROM)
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

fn ids(app: &App) -> Vec<String> {
    app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).collect()
}

fn at(app: &App, id: &str) -> Option<(f32, f32)> {
    app.world().resource::<OpenMap>().map.placements.iter().find(|p| p.id == id).map(|p| p.at)
}

/// The one toast standing: its entity, words and buttons as (label, id).
fn the_toast(app: &mut App) -> (Entity, String, Vec<(String, String)>) {
    let mut q = app.world_mut().query::<(Entity, &Toast)>();
    let mut all: Vec<_> = q.iter(app.world()).map(|(e, t)| (e, t.text().to_owned(), t.actions().to_vec())).collect();
    assert_eq!(all.len(), 1, "one refusal, one toast: {all:?}");
    all.remove(0)
}

/// **The scene**: the agent took two pieces away, the person dragged the third, the agent handed the turn back, and the editor is in Look.
fn a_turn_the_person_built_on(tag: &str) -> App {
    let mut app = editor(tag);
    let mut taken = Vec::new();
    for id in ["wall@0", "wall@1"] {
        let done = call(&mut app, "blueprint/operation_apply", serde_json::json!({"operation": "placement_remove", "parameters": {"id": id}, "dry_run": false}));
        assert_eq!(done["outcome"], "applied", "{done}");
        taken.push(done["operation_id"].as_str().unwrap_or_else(|| panic!("no operation id: {done}")).to_owned());
    }
    drop_for_test(app.world_mut(), "wall@2", BLOCKER_TO);
    updates(&mut app, 2);
    assert_eq!(at(&app, "wall@2"), Some(BLOCKER_TO), "the person's drag landed");
    call(&mut app, "blueprint/present", serde_json::json!({"title": "cleared two", "summary": "took two away", "check": [], "operation_ids": taken}));
    app.world_mut().resource_mut::<ShellView>().zen = true;
    updates(&mut app, 4);
    assert_eq!(ids(&app), ["wall@2"], "the two pieces are gone");
    app
}

/// **Cmd+Z in Look changes nothing, and the toast it raises shows the piece that stands in the way.**
#[test]
fn a_refused_undo_offers_show_and_undo_it_first_for_its_blocker() {
    let mut app = a_turn_the_person_built_on("refused_offers");
    undo_for_test(app.world_mut());
    updates(&mut app, 4);

    assert_eq!(ids(&app), ["wall@2"], "the refused Cmd+Z changed nothing");
    let (_, words, actions) = the_toast(&mut app);
    assert!(words.contains("wall@2"), "the refusal names the piece that moved: {words}");
    assert_eq!(
        actions,
        [("Show".to_owned(), "show".to_owned()), ("Undo it first".to_owned(), "undo_first".to_owned())],
        "Show goes to the blocker, and the second action takes its line back"
    );
}

/// **Show selects exactly the blocker and rings it.**
#[test]
fn show_selects_and_rings_exactly_the_blocker() {
    let mut app = a_turn_the_person_built_on("refused_shows");
    undo_for_test(app.world_mut());
    updates(&mut app, 4);
    let (toast, _, _) = the_toast(&mut app);

    app.world_mut().trigger(ToastAction { toast, id: "show".to_owned() });
    let mut ringed: Vec<String> = Vec::new();
    for _ in 0..(FOLLOW_SECONDS / FRAME) as usize {
        app.update();
        ringed = app.world().resource::<Following>().outlined().to_vec();
        // **The agent's own follows were in flight**, and ring the pieces they carried: Show goes ahead of them, so wait for its ring.
        if ringed == ["wall@2"] {
            break;
        }
    }
    assert_eq!(app.world().resource::<TargetLock>().placement_id(), Some("wall@2"), "Show selects the blocker and nothing else");
    assert_eq!(ringed, ["wall@2"], "the blocker is ringed through the follow's own outline");
}

/// **"Undo it first" takes the blocker's line back, and the same Cmd+Z then succeeds.**
#[test]
fn undoing_the_blocker_first_lets_the_same_undo_through() {
    let mut app = a_turn_the_person_built_on("refused_then_ok");
    undo_for_test(app.world_mut());
    updates(&mut app, 4);
    let (toast, _, _) = the_toast(&mut app);

    app.world_mut().trigger(ToastAction { toast, id: "undo_first".to_owned() });
    updates(&mut app, 6);
    assert_eq!(at(&app, "wall@2"), Some(BLOCKER_FROM), "the drag was taken back");
    assert_eq!(ids(&app), ["wall@2"], "only the blocker was taken back, not the turn");

    app.world_mut().resource_mut::<EditorState>().status.dismiss();
    undo_for_test(app.world_mut());
    updates(&mut app, 4);
    let mut now = ids(&app);
    now.sort();
    assert_eq!(now, ["wall@0", "wall@1", "wall@2"], "the same Cmd+Z now puts the turn's pieces back");
    assert_eq!(at(&app, "wall@2"), Some(BLOCKER_FROM), "and the piece the person dragged stays where it stood before");
}
