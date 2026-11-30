//! **`Y` answers nothing on a hand-back: Undo is never a single key** (NS-07, #719).
//!
//! The hand-back's affirmative is the destructive `Undo N operations`, and `Y` settles every
//! question's yes. On the Map, `Y` is also *tip about x* for the piece under the pointer, so a `Y`
//! meant for a piece — pressed as the question opens — took the Night Shift's whole turn back. The
//! owner decided on 2026-11-30 to take Undo off `Y`.
//!
//! **What is proved**
//!
//! 1. `Y` leaves the modal open, the map file byte for byte as it was, and no undo line in the oplog.
//! 2. Activating the red Undo button — the pointer, or Tab to it and Space/Enter — still takes every
//!    operation the hand-back listed back, so the answer has not been removed with the key.
//! 3. `N` still keeps, and `blueprint/state` says `kept`.
//!
//! The reason a reflex key must not undo is the one Price reported at the keyboard (2024, *How to
//! improve Blender's UI*, Blender Conference): a barely tapped flick in a pie menu turned an option
//! on, and finding out how it got set was a mystery. Khurana et al. (2025,
//! [10.1145/3706598.3713431](https://doi.org/10.1145/3706598.3713431)) is the other half: an
//! automation whose result arrives unwanted led 6 of 20 participants to abandon it entirely.

use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy_dark_factory::confirm::{Asked, Confirm};
use bevy_dark_factory::harness;
use bevy_dark_factory::present::Presenting;
use bevy_dark_factory::project::OpenMap;
use bevy_gooey::{Activate, Role};

use crate::fixtures;

/// **A project with a 16 m map and one descriptor to place**, saved.
fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("y_hand_back_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("bed", "alpha")
        .place("bed", (-6.0, -6.0))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        return Err(format!("no method `{method}` is registered"));
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .map_err(|e| format!("{method}: {e:?}"))?
        .map_err(|e| format!("{method}: {e:?}"))
}

fn apply(app: &mut App, at: [f32; 2]) -> String {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "bed", "at": at}, "dry_run": false}),
    )
    .unwrap_or_else(|e| panic!("the apply answers: {e}"));
    assert_eq!(answer["outcome"], "applied", "{answer}");
    answer["operation_id"].as_str().expect("the apply names its id").to_owned()
}

/// **A keystroke the way a keyboard sends it**: a press and a release, then a frame.
fn press(app: &mut App, code: KeyCode) {
    for state in [bevy::input::ButtonState::Pressed, bevy::input::ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.update();
    app.update();
}

/// **The dialog's own button with these words**, found the way a pointer's press finds it: a gooey
/// button's text carries `Role::ButtonText`, and the answer's name is what the person reads on it.
fn button_saying(app: &mut App, words: &str) -> Entity {
    let world = app.world_mut();
    let mut children = world.query::<(Entity, &Children)>();
    let mut texts = world.query::<(&Role, &Text)>();
    let found: Vec<Entity> = children
        .iter(world)
        .filter_map(|(entity, kids)| {
            kids.iter()
                .find_map(|kid| texts.get(world, kid).ok().filter(|(role, text)| **role == Role::ButtonText && text.0 == words).map(|_| entity))
        })
        .collect();
    assert_eq!(found.len(), 1, "no button says `{words}` — the dialog's answers read {:?}", {
        let mut all = world.query::<(&Role, &Text)>();
        all.iter(world).filter(|(role, _)| **role == Role::ButtonText).map(|(_, text)| text.0.clone()).collect::<Vec<_>>()
    });
    found[0]
}

/// **The oplog's lines**, as the project writes them.
fn oplog(app: &App) -> Vec<bevy_dark_factory::ops::Entry> {
    let project = app.world().resource::<bevy_dark_factory::project::Project>();
    bevy_dark_factory::ops::read_entries(&bevy_dark_factory::ops::oplog_path(project))
}

fn undo_lines(app: &App) -> usize {
    oplog(app).iter().filter(|entry| entry.undoes.is_some()).count()
}

fn map_file(app: &App) -> Vec<u8> {
    std::fs::read(&app.world().resource::<OpenMap>().map_path).expect("the map's file")
}

fn placements(app: &App) -> Vec<String> {
    app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).collect()
}

fn answer(app: &mut App) -> serde_json::Value {
    call(app, "blueprint/state", serde_json::json!({}))
        .unwrap_or_else(|e| panic!("{e}"))["presentation"]["answer"]
        .clone()
}

/// **A turn of two pieces, handed back and not yet answered.** Returns the pieces the agent placed.
fn a_turn(app: &mut App) -> Vec<String> {
    let first = apply(app, [2.0, 2.0]);
    let second = apply(app, [-2.0, -2.0]);
    let placed = call(app, "blueprint/present", serde_json::json!({
        "title": "two beds",
        "summary": "Two beds on the east and west sides.",
        "specified": ["two beds"],
        "operation_ids": [first, second],
    }))
    .unwrap_or_else(|e| panic!("the present answers: {e}"));
    assert!(placed.get("presentation").is_some(), "the present names itself: {placed}");
    assert!(
        app.world().resource::<Confirm>().asking(Asked::Presentation),
        "the hand-back is not a question yet"
    );
    app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).filter(|id| id != "bed@0").collect()
}

/// **1. `Y` answers nothing, and takes nothing back.**
#[test]
fn a_y_press_leaves_the_hand_back_open_and_the_turn_whole() {
    let root = room("y_keeps");
    let mut app = editor(&root);
    let undone_before = undo_lines(&app);
    let made = a_turn(&mut app);
    assert_eq!(made.len(), 2, "the fixture's own `bed@0` and nothing else should be here but the two adds");
    // **The file as the two adds left it**, which is what `Y` must not change.
    let before = map_file(&app);
    let placements_before = placements(&app);

    press(&mut app, KeyCode::KeyY);

    assert!(
        app.world().resource::<Confirm>().asking(Asked::Presentation),
        "`Y` settled the hand-back. Undo all is a turn's worth of work behind one reflex key, and on the \
         Map `Y` is *tip about x*: a person tipping a piece as the question opened has just undone the \
         Night Shift's whole turn"
    );
    assert_eq!(answer(&mut app), serde_json::Value::Null, "a presentation answered itself: {}", answer(&mut app));
    assert_eq!(
        placements(&app),
        placements_before,
        "the two adds and the fixture's own piece should still be on the map: {:?}",
        placements(&app)
    );
    assert_eq!(undo_lines(&app), undone_before, "`Y` wrote an undo into the oplog");
    assert_eq!(map_file(&app), before, "`Y` wrote the map's file");
    assert!(
        app.world().resource::<Presenting>().0.as_ref().is_some_and(|p| p.answer.is_none()),
        "the presentation was answered"
    );
}

/// **2. The red button still undoes the turn**, newest first, and the hint line says so.
#[test]
fn the_undo_button_takes_the_whole_turn_back_and_the_line_names_it() {
    let root = room("y_button");
    let mut app = editor(&root);
    let undone_before = undo_lines(&app);
    let made = a_turn(&mut app);
    assert_eq!(made.len(), 2, "the turn is the two adds");
    // **The dialog is built the frame after the question is asked.**
    app.update();
    app.update();

    // **The line under the answers says which keys answer, and it no longer offers `Y` for this one.** The
    // dialog's own labels, found the way `a_question_is_asked_in_a_gooey_dialog` finds them: the question's
    // card is the only place a `Role::Label` sits inside a `Dialog`.
    let said = {
        let world = app.world_mut();
        let mut labels = world.query::<(Entity, &Role, &Text)>();
        let mut dialogs = world.query_filtered::<Entity, With<bevy_gooey::Dialog>>();
        let inside: Vec<Entity> = dialogs.iter(world).collect();
        let under_a_dialog = |world: &World, mut at: Entity| -> bool {
            loop {
                if inside.contains(&at) {
                    return true;
                }
                match world.get::<ChildOf>(at) {
                    Some(parent) => at = parent.parent(),
                    None => return false,
                }
            }
        };
        labels
            .iter(world)
            .filter(|(_, role, _)| **role == Role::Label)
            .map(|(entity, _, text)| (entity, text.0.clone()))
            .filter(|(entity, _)| under_a_dialog(world, *entity))
            .map(|(_, text)| text)
            .find(|text| text.contains("Esc"))
            .unwrap_or_else(|| panic!("the dialog has no line naming the keys"))
    };
    assert!(
        said.contains("click Undo to take it back") && !said.contains("Y proceeds"),
        "the hand-back's hint line still offers `Y` for the destructive answer: {said:?}"
    );

    let undo = button_saying(&mut app, "Undo 2 operations");
    app.world_mut().commands().trigger(Activate { entity: undo });
    app.update();
    app.update();

    assert_eq!(answer(&mut app), "undone", "the button did not undo the turn: {}", answer(&mut app));
    assert_eq!(
        placements(&app),
        vec!["bed@0".to_owned()],
        "both adds should be off the map and the fixture's own piece left: {:?}",
        placements(&app)
    );
    assert_eq!(undo_lines(&app), undone_before + 2, "the undo of both adds is not in the oplog");
}

/// **3. `N` keeps both pieces, and the agent reads `kept`.**
#[test]
fn n_keeps_the_turn_and_says_so() {
    let root = room("y_keep");
    let mut app = editor(&root);
    let made = a_turn(&mut app);

    press(&mut app, KeyCode::KeyN);

    assert_eq!(answer(&mut app), "kept", "`N` did not keep the turn");
    let still: Vec<String> = placements(&app);
    assert_eq!(still.len(), 3, "keeping the turn changed the map: {still:?}");
    for id in &made {
        assert!(still.contains(id), "`{id}` is gone after a Keep: {still:?}");
    }
}
