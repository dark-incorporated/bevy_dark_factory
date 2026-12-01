//! **A note the person stops ends the agent's work where it stands, keeping what was done** (#707).
//!
//! Release hands a note back and lifts the fence, so an agent that keeps writing does so unfenced; the
//! only real stop was the project-wide View ▸ Pause agent writes, which is a different question. A stop
//! is the person's word about one note: the note becomes done with the operations already stamped with it,
//! the agent's next write under it is refused naming the note, and Keep and Undo this note apply to exactly
//! that partial work.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/302979.303030 (Horvitz 1999), p1 l29: an agent should act, ask, or defer "to a time when action
//!   will be less distracting" — and a person's stop is the word that ends it cleanly.
//! - 10.1145/3613904.3642462 (Masson et al. 2023), p7 l175: a batch set going at once "is considered as one
//!   revertible operation" — so what was done before the stop is one Undo this note.

use bevy::prelude::*;
use blueprint_model::notes::{self, Notes, State};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name).descriptor("site/wall", "alpha").place("site/wall", (30.5, 30.5)).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered");
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(app, "blueprint/operation_apply", json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

fn notes_now(app: &App) -> Notes {
    let map = app.world().resource::<OpenMap>().map_path.clone();
    Notes::load(&notes::path_for_map(&map)).unwrap_or_else(|e| panic!("{e}"))
}

fn map_bytes(app: &App) -> Vec<u8> {
    let path = app.world().resource::<OpenMap>().map_path.clone();
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

#[test]
fn a_stopped_note_refuses_the_next_write_and_keeps_the_rest() {
    let mut app = editor("stopped_note");
    let before = map_bytes(&app);
    // **A rectangle of ground is one Change anchor in map metres** (#705), which is the cells it covers.
    let anchor = json!({"anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 3.0, 3.0]}}, "role": "change"}], "text": "five walls"});
    assert_eq!(apply(&mut app, "note_add", anchor).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));

    // Three of the five walls the agent meant to place.
    let mut stamped = Vec::new();
    for x in [0.5, 1.5, 2.5] {
        let placed = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [x, 0.5]}));
        assert_eq!(placed["outcome"], "applied", "{placed}");
        stamped.push(placed["operation_id"].as_str().unwrap_or_default().to_owned());
    }

    // **An agent cannot say this word about itself** (#707): the stop is the person's, and the
    // agent's door refuses it, leaving the note where it stands.
    let self_stop = apply(&mut app, "note_stop", json!({"id": "n1"}));
    assert_eq!(self_stop["outcome"], "refused", "{self_stop}");
    assert!(self_stop["refusal"].as_str().is_some_and(|why| why.contains("person's") && why.contains("n1")), "{self_stop}");

    // **The person stops it**, through the person's own door. The note is done, keeping what was done.
    let mut person = {
        let project = app.world().resource::<Project>().clone();
        let open = app.world().resource::<OpenMap>().clone();
        Ctx { project: Some(project), open: Some(open), session: "person".to_owned(), source: Source::Human, ..Ctx::default() }
    };
    let stopped = ops::dispatch(&mut person, "note_stop", &json!({"id": "n1"}));
    assert!(matches!(stopped, Ok(Applied::Done { .. })), "the person's stop applies: {stopped:?}");
    let n = notes_now(&app);
    let State::Resolved { ops, summary, .. } = &n.get("n1").expect("n1 stands").state else {
        panic!("a stop makes the note done: {:?}", n.get("n1"));
    };
    assert_eq!(summary, &blueprint_model::notes::STOPPED_BY_THE_PERSON.to_owned());
    assert_eq!(ops, &stamped, "exactly the three stamped operations, in order");

    // **The fourth write is refused, naming the note and changing nothing.**
    let bytes = map_bytes(&app);
    let fourth = apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [3.5, 0.5]}));
    assert_eq!(fourth["outcome"], "refused", "a stopped note refuses the next write: {fourth}");
    assert!(fourth["refusal"].as_str().is_some_and(|why| why.contains("stopped") && why.contains("n1")), "{fourth}");
    assert_eq!(map_bytes(&app), bytes, "the refused write changed nothing");

    // **An agent cannot walk a stopped note's work back either** (#707): the walk sends the note
    // again, and `Notes::stopped` stops answering once its history says the work was undone — so an
    // agent that could walk it would lift the stop the person set and go on writing.
    let agent_walk = apply(&mut app, "note_undo_work", json!({"id": "n1"}));
    assert_eq!(agent_walk["outcome"], "refused", "an agent cannot undo a stopped note's work: {agent_walk}");
    assert!(agent_walk["refusal"].as_str().is_some_and(|why| why.contains("theirs")), "{agent_walk}");
    assert_eq!(map_bytes(&app), bytes, "the refused walk changed nothing");

    // **A stopped note is not in the queue and cannot be picked up again**: `sent` is what an agent
    // may act on, and this note is done, so it is in neither. A second agent cannot take the stop over.
    let state = call(&mut app, "blueprint/state", json!({}));
    let sent = state.get("sent").and_then(Value::as_array).cloned().unwrap_or_default();
    assert!(!sent.iter().any(|n| n.get("id").and_then(Value::as_str) == Some("n1")), "a stopped note is not in the sent list: {state}");
    let mut reader = { let project = app.world().resource::<Project>().clone(); Ctx { project: Some(project), session: "person".to_owned(), source: Source::Human, ..Ctx::default() } };
    let claim = ops::dispatch(&mut reader, "note_claim", &json!({"id": "n1", "agent": "cursor"}));
    assert!(matches!(claim, Err(_) | Ok(Applied::Refused(_))), "a stopped note cannot be claimed again: {claim:?}");

    // **Undo this note is the person's press, and it restores the map byte for byte**, the three walls
    // gone and the fixture's piece back. The `note_undo_work` line records the whole walk as its own
    // redo, so one Cmd+Z afterwards puts all three back.
    let mut person = {
        let project = app.world().resource::<Project>().clone();
        let open = app.world().resource::<OpenMap>().clone();
        Ctx { project: Some(project), open: Some(open), session: "person".to_owned(), source: Source::Human, ..Ctx::default() }
    };
    let undone = ops::dispatch(&mut person, "note_undo_work", &json!({"id": "n1"}));
    assert!(matches!(undone, Ok(Applied::Done { .. })), "the person's undo of the note applies: {undone:?}");
    assert_eq!(map_bytes(&app), before, "byte for byte what the map was before the note");
    // **The walk lifts the stop by design**: the work it stopped is gone, so the note is open to be
    // worked again rather than staying done with nothing under it.
    assert!(!notes_now(&app).stopped("n1"), "undoing the stopped work lifts the stop");
}

/// **The Stop button reaches the person's stop, not a call the registry refuses.** A button press goes
/// through `editor::lease_note`, which builds the parameters itself; a stop that sent an `agent` field
/// would be refused by `NoteStop`'s own `deny_unknown_fields`, so the press has to name only the note.
/// This drives the same body the button does, through the registry, as the person.
#[test]
fn the_stops_parameters_are_the_persons_own_word() {
    let mut app = editor("stopped_note_button");
    // **A rectangle of ground is one Change anchor in map metres** (#705).
    let anchor = json!({"anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 2.0, 2.0]}}, "role": "change"}], "text": "a wall"});
    assert_eq!(apply(&mut app, "note_add", anchor).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "placement_add", json!({"piece": "site/wall", "at": [0.5, 0.5]})).get("outcome"), Some(&json!("applied")));

    let mut person = {
        let project = app.world().resource::<Project>().clone();
        let open = app.world().resource::<OpenMap>().clone();
        Ctx { project: Some(project), open: Some(open), session: "person".to_owned(), source: Source::Human, ..Ctx::default() }
    };
    // **What `lease_note` builds for a stop**: the note's id and nothing else. An `agent` here — the
    // shape every other lease button sends — is refused, which is what pins the button's branch.
    let with_agent = ops::dispatch(&mut person, "note_stop", &json!({"id": "n1", "agent": "person"}));
    assert!(matches!(with_agent, Err(_) | Ok(Applied::Refused(_))), "a stop names no agent: {with_agent:?}");
    let stopped = ops::dispatch(&mut person, "note_stop", &json!({"id": "n1"}));
    assert!(matches!(stopped, Ok(Applied::Done { .. })), "the button's own parameters stop the note: {stopped:?}");
    assert!(notes_now(&app).stopped("n1"), "the note is stopped");
}
