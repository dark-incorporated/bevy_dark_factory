//! **A note's line that writes the map is counted and walked; only the ask is the card's own** (NS-16, #724).
//!
//! The cue's one exception used to be every `Shown::Note` change, and a note operation's page is its note
//! whatever the turn did — so `note_undo_work`, which takes the agent's own pieces **off the map**
//! (`ops_notes.rs`: `writes: ["map", "notes"]`), was neither counted nor walked and the watermark never
//! passed it. A person reading `1 change since you looked` for a note they answered, and nothing at all for
//! a piece the agent pulled off their map, was reading the exception backwards.
//!
//! So the exception is a name list, [`THE_CARDS_OWN_LINES`], holding exactly the line whose whole effect is
//! the Asks cue and the card — `note_ask`. This file holds the other side of it: an agent's `note_undo_work`
//! after a change the person has looked past reads `1 change since you looked`, and the next Look takes it.
//!
//! Research, quoted in the series' tracking issue (#730): a peripheral display that reports change is worth
//! more than one that reports only state (Matthews 2006, `10.1145/1142405.1142457`), and a person working
//! alongside an agent misses that agent's work without workspace awareness (Gutwin and Greenberg 2002,
//! `10.1023/a:1021271517844`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use blueprint_model::notes::Anchor;

use bevy_dark_factory::follow::{FOLLOW_IDLE_S, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::looked::Looked;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> (PathBuf, PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .build("m");
    let data = root.join(format!("data_{}", std::process::id()));
    (root, data)
}

fn editor(root: &std::path::Path, data: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    app.insert_resource(SessionStore(data.to_owned()));
    // **The follow is paused**, so only a Look press moves the cursor: a follow that drained its own queue
    // would lower the count without a press, which is right for the editor and wrong for a test measuring
    // the press.
    let settings = data.join("settings.yaml");
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(settings.clone()));
    bevy_dark_factory::setting_catalogue::write_key(
        &settings,
        "follow_agent",
        Some(bevy_dark_factory::setting_catalogue::Value::On(false)),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) -> serde_json::Value {
    call(app, "blueprint/operation_apply", serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// **The drawn words**, off the one chip node's `Text` child — what a person reads, not the resource.
fn drawn(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let node = {
        let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
        q.iter(world).next()?
    };
    let kids = world.entity(node).get::<Children>()?.to_vec();
    for kid in kids {
        if let Some(text) = world.entity(kid).get::<Text>() {
            return Some(text.0.clone());
        }
    }
    Some(String::new())
}

fn press_the_look_chord(app: &mut App) {
    let chord = [bevy_dark_factory::keys::MOD_KEYS[0], KeyCode::ShiftLeft, KeyCode::KeyL];
    for key in chord {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: key,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: bevy::input::ButtonState::Pressed,
            text: None,
            window: Entity::PLACEHOLDER,
            repeat: false,
        });
    }
    app.update();
    for key in chord {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: key,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: bevy::input::ButtonState::Released,
            text: None,
            window: Entity::PLACEHOLDER,
            repeat: false,
        });
    }
    app.update();
}

/// **A note an agent worked on three pieces and finished**, so `note_undo_work` has something to take off the
/// map. Returns the three placements' ids.
fn a_done_note(app: &mut App) -> Vec<String> {
    let anchor = Anchor::change(blueprint_model::notes::Subject::Region { rect: [4.0, 4.0, 14.0, 14.0] });
    assert_eq!(apply(app, "note_add", serde_json::json!({"anchors": [anchor], "text": "three walls"})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(app, "note_send", serde_json::json!({})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&serde_json::json!("applied")));
    let mut ids = Vec::new();
    for at in [[5.5, 5.5], [7.5, 5.5], [9.5, 5.5]] {
        let placed = apply(app, "placement_add", serde_json::json!({"piece": "site/wall", "at": at}));
        assert_eq!(placed["outcome"], "applied", "{placed}");
        if let Some(id) = placed.get("shown").and_then(|s| s.get("placements")).and_then(|p| p.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()) {
            ids.push(id.to_owned());
        }
    }
    let resolved = apply(app, "note_resolve", serde_json::json!({"id": "n1", "agent": "omp", "summary": "three walls", "captures": ["b.png", "a.png"]}));
    assert_eq!(resolved["outcome"], "applied", "{resolved}");
    ids
}

#[test]
fn a_notes_undo_work_is_counted_as_one_change_and_the_look_passes_it() {
    let (root, data) = room("note_undo_counted");
    let mut app = editor(&root, &data);
    let pieces = a_done_note(&mut app);
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }

    // **Every line the note ran is a change the person has not been shown**: three placements, the claim,
    // the resolve. The ask is not one of them, because there was no ask.
    let counted = drawn(&mut app).unwrap_or_else(|| panic!("the cue says nothing after an agent's note work"));
    let before = counted.split(' ').next().unwrap_or_default().parse::<usize>().unwrap_or_else(|_| panic!("the cue's first word is a number: {counted:?}"));
    assert!(before >= 5, "the agent's note work is counted line by line: {counted:?}");

    // **The person looks past all of it**, so the watermark stands at the newest line and the next change
    // is the only one there is.
    for _ in 0..before {
        press_the_look_chord(&mut app);
        // **A framed change's cursor moves when the ease lands**, not when the press is read.
        for _ in 0..frames_of(bevy_dark_factory::follow::FOLLOW_EASE_S + FRAME) {
            app.update();
        }
    }
    let after_all = drawn(&mut app);
    assert!(
        after_all.as_deref().is_none_or(|w| !w.contains("since you looked")),
        "after every change was looked at, the count is gone: {after_all:?}"
    );

    // **The agent takes its own pieces off the map.** `note_undo_work` writes `["map", "notes"]`, and it is
    // the change this file exists for: it must be counted like any other.
    let undone = apply(&mut app, "note_undo_work", serde_json::json!({"id": "n1"}));
    assert_eq!(undone["outcome"], "applied", "{undone}");
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert_eq!(
        drawn(&mut app).as_deref(),
        Some("1 change since you looked — Look"),
        "a note's undo of its own map work is not counted, so a piece leaving the person's map goes unreported"
    );

    // **The Look takes it**, and the cursor passes it — named for one step, not framed: `NoteUndoWork`'s
    // `shows` is `Shown::Note`, so `request_of` has no box for it, and the walk says what the change was
    // and moves the watermark on.
    let cursor_before = app.world().resource::<Looked>().seq();
    press_the_look_chord(&mut app);
    for _ in 0..frames_of(bevy_dark_factory::follow::FOLLOW_EASE_S + FRAME) {
        app.update();
    }
    assert!(
        app.world().resource::<Looked>().seq() > cursor_before,
        "the Look did not pass the note's undo, so it would be counted for ever"
    );
    let left = drawn(&mut app);
    assert!(
        left.as_deref().is_none_or(|w| !w.contains("since you looked")),
        "the count is spent once the only unseen change was looked at: {left:?}"
    );

    // **And the pieces left the map**, so the change was a real one and not a note page.
    let open = app.world().resource::<bevy_dark_factory::project::OpenMap>();
    for id in &pieces {
        assert!(
            !open.map.placements.iter().any(|p| &p.id == id),
            "note_undo_work did not take {id} off the map, so this test did not measure that line"
        );
    }
}

#[test]
fn a_notes_ask_is_the_one_line_the_card_reports_and_is_not_counted() {
    let (root, data) = room("note_ask_not_counted");
    let mut app = editor(&root, &data);
    let anchor = Anchor::change(blueprint_model::notes::Subject::Region { rect: [4.0, 4.0, 14.0, 14.0] });
    assert_eq!(apply(&mut app, "note_add", serde_json::json!({"anchors": [anchor], "text": "make it taller"})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(&mut app, "note_send", serde_json::json!({})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(&mut app, "note_ask", serde_json::json!({"id": "n1", "agent": "omp", "question": "one cell or two?"})).get("outcome"), Some(&serde_json::json!("applied")));
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }

    // **The cue leads with Asks**, which is the card's own report.
    let said = drawn(&mut app).expect("the asking cue stands");
    assert!(said.starts_with("Asks:"), "the ask's own state is what the cue shows: {said:?}");

    // **And neither the claim nor the ask is a change to count**: Asks outranks Changed, so the drawn chip
    // cannot prove this one. The unseen list is what the count is made of, and the next Look would walk it.
    let root = app.world().resource::<bevy_dark_factory::project::Project>().root.clone();
    let unseen = bevy_dark_factory::agent_view::unseen_agent_changes(&root, 0);
    let counted: Vec<&str> = unseen
        .changes
        .iter()
        .filter(|change| {
            let op = bevy_dark_factory::ops::Ctx::default();
            bevy_dark_factory::ops::registry()
                .into_iter()
                .find(|candidate| candidate.name() == change.operation)
                .is_some_and(|op_ref| bevy_dark_factory::follow::counted_by_the_cue(&op, op_ref.as_ref(), change))
        })
        .map(|change| change.operation.as_str())
        .collect();
    assert!(
        !counted.iter().any(|name| *name == "note_ask" || *name == "note_claim"),
        "the note's ask and the claim that opened its card are counted here: {counted:?}"
    );
    assert!(
        unseen.changes.iter().any(|change| change.operation == "note_ask"),
        "the ask is not in the agent's unseen list at all, so this test measured nothing: {:?}",
        unseen.changes.iter().map(|c| c.operation.clone()).collect::<Vec<_>>()
    );
    assert_eq!(app.world().resource::<Looked>().seq(), 0, "nothing has been looked at, so no count was ever earned");
}
