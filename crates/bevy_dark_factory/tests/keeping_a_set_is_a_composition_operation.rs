//! **Keeping the set in hand as a group is the operation an agent calls (E-002, #129 slice 14).**
//!
//! `M` then a name then Enter turned the set in hand into a group with a write of its own
//! (`keep_as_group` from `group_name_keys`), named by no operation: no log line, no undo, and the
//! registry's two-front-end rule listed `GroupFromSet` as unmigrated. The set in hand is not always the
//! placements on the map (it outlives the pieces it was taken from, and carries stamps whole), so
//! `composition_define` takes the set itself as `set`, beside the `from` ids an agent already names.
//! The first tests go through the registered BRP methods, the way an agent's request goes; the last two
//! hold a set and press the real keys, the way a person does.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy_dark_factory::editor::{CloneDrag, CloneHost, ClonePiece, CloneSet, EditorState};
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Entry};
use bevy_dark_factory::project::Project;

use crate::fixtures;

fn editor(name: &str) -> (std::path::PathBuf, App) {
    let root = fixtures::Fixture::new(name)
        .sized_descriptor("crate", "alpha", 1.0, 1.0)
        .sized_descriptor("barrel", "alpha", 1.0, 1.0)
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    (root, app)
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) =
        app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **Frames that let an agent's apply finish being followed.** `composition_define` shows a composition, so the
/// follow queues a reveal that crosses to the COMPOSE tab over the next frames (AF-03). A test that goes straight on
/// to press `M` raced it: on a loaded host the crossing landed after the test set the Map tab, `M` was
/// Map-only and did nothing, and `Enter` armed the composition from COMPOSE (#389).
const FOLLOW_SETTLE_FRAMES: usize = 8;

fn define(app: &mut App, parameters: serde_json::Value) -> serde_json::Value {
    let outcome = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "composition_define", "parameters": parameters, "dry_run": false}),
    );
    for _ in 0..FOLLOW_SETTLE_FRAMES {
        app.update();
    }
    // The follow has crossed to the Kit workspace's COMPOSE tab, which is where an agent's change is shown. The tests
    // that follow are a person at the Map, so they begin there.
    app.world_mut().insert_resource(bevy_dark_factory::workspace::Workspace::Map);
    *app.world_mut().resource_mut::<bevy_dark_factory::tiles::Mode>() = bevy_dark_factory::tiles::Mode::Map;
    app.update();
    outcome
}

/// **The agent asks before it undoes a person's line, the person says yes, and the undo is taken** (#744): the line these tests
/// take back is a person's, so the agent's undo is held until the person has answered. What each test is about is what the undo
/// leaves behind, so the ask and the yes are only the way to it.
fn agent_undo_after_the_person_says_yes(app: &mut App, operation_id: &str) -> serde_json::Value {
    let asked = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "undo_ask", "parameters": {"operation_id": operation_id}, "dry_run": false}),
    );
    assert_eq!(asked["outcome"], "applied", "the agent's ask: {asked}");
    let mut ctx = ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
        source: ops::Source::Human,
        session: "person".to_owned(),
        ..ops::Ctx::default()
    };
    match ops::dispatch(&mut ctx, "undo_answer", &serde_json::json!({"operation_id": operation_id, "answer": "yes"})) {
        Ok(ops::Applied::Done { .. }) => {}
        Ok(ops::Applied::Refused(e)) | Err(e) => panic!("the person's yes: {}", e.0),
    }
    call(
        app,
        "blueprint/operation_undo",
        serde_json::json!({"operation_id": operation_id, "dry_run": false}),
    )
}

fn comps(root: &std::path::Path) -> String {
    std::fs::read_to_string(root.join("assets/blueprint/compositions.yaml")).unwrap_or_default()
}

fn log(app: &App) -> Vec<Entry> {
    let path = ops::oplog_path(app.world().resource::<Project>());
    std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Entry>(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect()
}

/// A crate with a barrel stood on it, and a second crate beside them: three pieces, offsets from the
/// set's centre, as an agent writes them.
fn literal_set() -> serde_json::Value {
    serde_json::json!({
        "pieces": [
            {"descriptor": "crate", "offset": [-1.0, 0.0]},
            {"descriptor": "crate", "offset": [1.0, 0.0], "yaw": 90.0, "note": "the far one"},
            {"descriptor": "barrel", "offset": [-1.0, 0.0], "on": {"in_set": 0}}
        ],
        "half": [1.5, 0.5]
    })
}

/// **An agent defines a group from a literal set, with no placements on the map, and one undo takes it
/// back.**
#[test]
fn an_agent_defines_a_group_from_a_literal_set_and_one_undo_takes_it_back() {
    let (root, mut app) = editor("keep_set_agent");
    let lines = log(&app).len();

    let made = define(&mut app, serde_json::json!({"id": "Corner Pile", "set": literal_set()}));
    assert_eq!(made["outcome"], "applied", "{made}");
    let after = comps(&root);
    assert!(after.contains("id: corner_pile"), "the id is forced to snake_case and written: {after}");
    let project = app.world().resource::<Project>();
    let c = project.compositions.compositions.iter().find(|c| c.id == "corner_pile").expect("the project holds it");
    assert_eq!(c.members.len(), 3);
    assert!(c.members.iter().any(|m| m.yaw == 90.0 && m.note.as_deref() == Some("the far one")), "a piece's yaw and note ride along");
    assert_eq!(log(&app).len(), lines + 1, "one definition is one log line");

    let id = made["operation_id"].as_str().expect("an apply returns its id").to_owned();
    let undone = call(&mut app, "blueprint/operation_undo", serde_json::json!({"operation_id": id, "dry_run": false}));
    assert_eq!(undone["outcome"], "applied", "{undone}");
    assert!(
        !comps(&root).contains("corner_pile"),
        "undo takes the group out of compositions.yaml: {}",
        comps(&root)
    );
    assert!(app.world().resource::<Project>().compositions.compositions.is_empty(), "and out of the project");
}

/// **A bad set, or both ways of naming one, is refused whole and writes nothing.**
#[test]
fn a_set_that_cannot_make_a_group_is_refused_and_nothing_is_written() {
    let (root, mut app) = editor("keep_set_refused");
    let before = comps(&root);
    let lines = log(&app).len();
    for (what, params) in [
        (
            "a piece the library lacks",
            serde_json::json!({"id": "g", "set": {"pieces": [{"descriptor": "no_such_piece", "offset": [0.0, 0.0]}]}}),
        ),
        (
            "a host that is not in the set",
            serde_json::json!({"id": "g", "set": {"pieces": [{"descriptor": "crate", "offset": [0.0, 0.0], "on": {"in_set": 4}}]}}),
        ),
        (
            "a host left outside",
            serde_json::json!({"id": "g", "set": {"pieces": [{"descriptor": "crate", "offset": [0.0, 0.0], "on": "outside"}]}}),
        ),
        ("an empty set", serde_json::json!({"id": "g", "set": {"pieces": []}})),
        ("both from and set", serde_json::json!({"id": "g", "from": ["a"], "set": literal_set()})),
        ("a typo'd piece field", serde_json::json!({"id": "g", "set": {"pieces": [{"descriptor": "crate", "offset": [0.0, 0.0], "yawn": 1.0}]}})),
    ] {
        let r = define(&mut app, params);
        assert_eq!(r["outcome"], "refused", "{what} was accepted: {r}");
    }
    assert_eq!(comps(&root), before, "a refusal wrote compositions.yaml");
    assert_eq!(log(&app).len(), lines, "a refusal logged a line");
}

fn tap(app: &mut App, logical: Key, code: KeyCode) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: logical.clone(),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.update();
}

fn type_name(app: &mut App, name: &str) {
    for ch in name.chars() {
        let code = match ch {
            'a' => KeyCode::KeyA,
            'b' => KeyCode::KeyB,
            'c' => KeyCode::KeyC,
            'd' => KeyCode::KeyD,
            _ => panic!("add {ch} to the test's key table"),
        };
        tap(app, Key::Character(ch.to_string().into()), code);
    }
}

fn hold_two_pieces(app: &mut App) {
    let piece = |d: &str, x: f32| ClonePiece {
        descriptor: d.to_owned(),
        offset: (x, 0.0),
        yaw: 0.0,
        tip: (0, 0),
        lift: 0.0,
        note: None,
        owned: false,
        owned_because: None,
        patch: None,
        on: CloneHost::Layer,
    };
    let set = CloneSet {
        pieces: vec![piece("crate", -0.5), piece("barrel", 0.5)],
        stamps: Vec::new(),
        centre_off: (0.0, 0.0),
        half: (1.0, 0.5),
        yaw: 0.0,
    };
    *app.world_mut().resource_mut::<bevy_dark_factory::tiles::Mode>() = bevy_dark_factory::tiles::Mode::Map;
    app.world_mut().resource_mut::<EditorState>().tool = bevy_dark_factory::editor::Tool::Clone;
    let mut drag = app.world_mut().resource_mut::<CloneDrag>();
    bevy_dark_factory::editor::hold_set_for_test(set, &mut drag);
    app.update();
}

/// **A person's M, a name and Enter is one `composition_define` line stamped as a person's, and the set
/// in hand is put down and armed**, as before; one undo through the log takes the group back.
#[test]
fn a_persons_m_name_enter_keeps_the_set_through_the_operation() {
    let (root, mut app) = editor("keep_set_person");
    let lines = log(&app).len();
    hold_two_pieces(&mut app);

    tap(&mut app, Key::Character("m".into()), KeyCode::KeyM);
    assert!(app.world().resource::<EditorState>().grouping.is_some(), "M opens the name field");
    type_name(&mut app, "abc");
    tap(&mut app, Key::Enter, KeyCode::Enter);
    for _ in 0..2 {
        app.update();
    }

    let after = comps(&root);
    assert!(after.contains("id: abc"), "Enter did not reach compositions.yaml: {after}");
    let entries = log(&app);
    assert_eq!(entries.len(), lines + 1, "one Enter is one log line");
    let last = entries.last().expect("a line");
    assert_eq!(last.op, "composition_define");
    assert_eq!(format!("{:?}", last.source), "Human", "a person's group must be stamped as a person's");
    assert_eq!(
        app.world().resource::<bevy_dark_factory::compose::Armed>().0.as_deref(),
        Some("abc"),
        "the next click stamps what was just made"
    );
    assert!(app.world().resource::<EditorState>().grouping.is_none());

    let id = last.operation_id.clone();
    let undone = agent_undo_after_the_person_says_yes(&mut app, &id);
    assert_eq!(undone["outcome"], "applied", "{undone}");
    assert!(!comps(&root).contains("id: abc"), "one undo takes the group back: {}", comps(&root));
    assert!(app.world().resource::<Project>().compositions.compositions.is_empty(), "and out of the project");
}

/// **Capturing over a name that exists asks first, and the second Enter redefines it** through the
/// operation: the first Enter writes nothing and logs nothing.
#[test]
fn keeping_a_set_over_an_existing_name_asks_then_redefines() {
    let (root, mut app) = editor("keep_set_replace");
    let made = define(&mut app, serde_json::json!({"id": "abc", "set": literal_set()}));
    assert_eq!(made["outcome"], "applied", "{made}");
    let first = comps(&root);
    let lines = log(&app).len();
    hold_two_pieces(&mut app);

    tap(&mut app, Key::Character("m".into()), KeyCode::KeyM);
    type_name(&mut app, "abc");
    tap(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(comps(&root), first, "the first Enter over an existing name wrote");
    assert_eq!(log(&app).len(), lines, "the first Enter logged");
    assert!(
        app.world().resource::<EditorState>().replacing.is_some(),
        "the editor must be waiting for the second Enter"
    );

    tap(&mut app, Key::Enter, KeyCode::Enter);
    for _ in 0..2 {
        app.update();
    }
    assert_ne!(comps(&root), first, "the second Enter did not redefine the group");
    let entries = log(&app);
    assert_eq!(entries.len(), lines + 1, "the redefinition is one log line");
    assert_eq!(entries.last().expect("a line").op, "composition_define");
    let project = app.world().resource::<Project>();
    let c = project.compositions.compositions.iter().find(|c| c.id == "abc").expect("abc");
    assert_eq!(c.members.len(), 2, "the group is now the two pieces in hand");
}

/// **A preview refuses what the write will**: a set that carries a stamp of the group it redefines would
/// make the group contain itself, which the whole-set check refuses at the commit and, now, in a dry run.
#[test]
fn a_preview_of_a_group_that_would_contain_itself_is_refused() {
    let (root, mut app) = editor("keep_set_self_nest");
    let made = define(&mut app, serde_json::json!({"id": "a", "set": literal_set()}));
    assert_eq!(made["outcome"], "applied", "{made}");
    let before = comps(&root);
    let mut set = literal_set();
    set["stamps"] = serde_json::json!([{"of": "a", "offset": [0.0, 0.0]}]);
    let params = serde_json::json!({"id": "a", "replace": true, "set": set});
    let dry = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "composition_define", "parameters": params.clone(), "dry_run": true}),
    );
    assert_eq!(dry["outcome"], "refused", "the preview said yes to a group that contains itself: {dry}");
    let real = define(&mut app, params);
    assert_eq!(real["outcome"], "refused", "the write agrees: {real}");
    assert_eq!(comps(&root), before, "a refusal wrote compositions.yaml");
}
