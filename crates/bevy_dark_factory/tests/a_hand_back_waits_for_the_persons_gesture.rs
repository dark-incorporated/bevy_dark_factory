//! **A hand-back waits for the person's gesture to end before it asks** (NS-08, #720).
//!
//! `editor_present` opened the confirm the moment the Night Shift called `blueprint_present`, so a
//! person mid-drag was asked Keep or Undo with their hand still on the view. Iqbal and Bailey (2006,
//! [10.1145/1124772.1124882](https://doi.org/10.1145/1124772.1124882)) measured the cost of exactly
//! that: a task interrupted at a random moment takes up to 30% longer to resume, with up to twice the
//! errors, than one interrupted at a boundary — and their 2008 work
//! ([10.1145/1357054.1357070](https://doi.org/10.1145/1357054.1357070)) found that scheduling a
//! notification at a breakpoint reduces frustration and reaction time. Horvitz (1999,
//! [10.1145/302979.303030](https://doi.org/10.1145/302979.303030)) states the rule the editor follows:
//! an agent should weigh deferring an action to a moment when it is less distracting.
//!
//! **What is proved**
//!
//! 1. While the left mouse button is held over the viewport, `blueprint/present` answers
//!    `held: true`, `blueprint/state` says `presentation.held`, and no `Confirm` is open.
//! 2. A `Y` pressed during the hold answers no question and writes no undo line.
//! 3. After the button is released and `FOLLOW_IDLE_S` of stepped time passes, the confirm is open
//!    with the hand-back's title — and the hold is cleared.
//! 4. With **Answer hand-backs here** on and Zen mode run, the AGENT block is folded to nought, so the
//!    question is asked in the modal rather than in a block nobody can see.

use std::time::Duration;

use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::confirm::{Asked, Confirm};
use bevy_dark_factory::follow::FOLLOW_IDLE_S;
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::{HandBackHere, NightShiftItem};
use bevy_dark_factory::present::{HeldHandBack, Presenting};
use bevy_dark_factory::shell_view::ShellView;
use bevy_gooey::{Role, ValueChange};

use crate::fixtures;

/// **One frame of the test clock**, seconds: 60 Hz. `TimeUpdateStrategy::ManualDuration` moves
/// `Time<Real>` too, which is the clock the follow's idle window reads.
const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("held_hand_back_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("bed", "alpha")
        .place("bed", (-6.0, -6.0))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    for _ in 0..8 {
        app.update();
    }
    app
}

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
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

fn place(app: &mut App) -> String {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "bed", "at": [2.0, 2.0]}, "dry_run": false}),
    )
    .unwrap_or_else(|e| panic!("the apply answers: {e}"));
    assert_eq!(answer["outcome"], "applied", "{answer}");
    answer["operation_id"].as_str().expect("the apply names its id").to_owned()
}

fn present(app: &mut App, id: &str) -> serde_json::Value {
    call(
        app,
        "blueprint/present",
        serde_json::json!({
            "title": "the made bed",
            "summary": "A bed on the east side.",
            "specified": ["a bed"],
            "operation_ids": [id],
        }),
    )
    .unwrap_or_else(|e| panic!("the present answers: {e}"))
}

fn presentation(app: &mut App) -> serde_json::Value {
    call(app, "blueprint/state", serde_json::json!({})).unwrap_or_else(|e| panic!("{e}"))["presentation"].clone()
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
}

/// **The person takes the view**: the button goes down and stays down, one frame later the editor's
/// own input system has seen it.
fn take_the_view(app: &mut App) {
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    app.update();
    assert!(app.world().resource::<bevy_dark_factory::follow::Following>().busy(), "the press did not reach the follow's idle clock");
}

fn let_go(app: &mut App) {
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.release(MouseButton::Left);
    mouse.clear();
    app.update();
}

fn undo_lines(app: &App) -> usize {
    let project = app.world().resource::<bevy_dark_factory::project::Project>();
    bevy_dark_factory::ops::read_entries(&bevy_dark_factory::ops::oplog_path(project))
        .iter()
        .filter(|entry| entry.undoes.is_some())
        .count()
}

/// **The heading of the question on screen**, if one is.
fn heading(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let mut texts = world.query::<(&Role, &Text)>();
    texts.iter(world).filter(|(role, _)| **role == Role::Heading).map(|(_, text)| text.0.clone()).next()
}

/// **1-3. Held while the person works the view, asked when they let go.**
#[test]
fn a_hand_back_is_held_while_the_person_holds_the_view_and_asked_when_they_let_go() {
    let root = room("held");
    let mut app = editor(&root);
    let id = place(&mut app);
    take_the_view(&mut app);

    let answered = present(&mut app, &id);
    assert_eq!(answered["held"], serde_json::Value::Bool(true), "the hand-back was asked mid-gesture: {answered}");
    assert!(
        !app.world().resource::<Confirm>().is_open(),
        "a question is on screen while the person's hand is on the view: their gesture and the answer \
         land together, which is the interruption Iqbal and Bailey measured as up to 30% longer to resume"
    );
    assert!(app.world().resource::<HeldHandBack>().0.is_some(), "nothing is held, so nothing will ever ask");
    let state = presentation(&mut app);
    assert_eq!(state["held"], serde_json::Value::Bool(true), "the agent cannot tell its question waits: {state}");
    assert_eq!(state["answer"], serde_json::Value::Null, "the hand-back answered itself: {state}");

    // **2. `Y` during the hold answers nothing**, and takes nothing back.
    let undone = undo_lines(&app);
    press(&mut app, KeyCode::KeyY);
    assert!(
        !app.world().resource::<Confirm>().is_open(),
        "`Y` answered a question nobody had been asked"
    );
    assert_eq!(undo_lines(&app), undone, "a `Y` pressed during the hold wrote an undo into the oplog");
    assert_eq!(presentation(&mut app)["answer"], serde_json::Value::Null);

    // **3. Let go, and `FOLLOW_IDLE_S` of the clock later the question is up.**
    let_go(&mut app);
    let mut asked = false;
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
        if app.world().resource::<Confirm>().asking(Asked::Presentation) {
            asked = true;
            break;
        }
    }
    assert!(
        asked,
        "the held hand-back was never asked after the person let go of the view (busy {}, held {})",
        app.world().resource::<bevy_dark_factory::follow::Following>().busy(),
        app.world().resource::<HeldHandBack>().0.is_some(),
    );
    app.update();
    assert_eq!(
        heading(&mut app).as_deref(),
        Some("the made bed"),
        "the question that came up is not the hand-back's"
    );
    assert!(app.world().resource::<HeldHandBack>().0.is_none(), "the hold was not cleared, so it would ask twice");
    let state = presentation(&mut app);
    assert_eq!(state["held"], serde_json::Value::Bool(false), "the state still says the question waits: {state}");
    assert!(state["answer"].is_null(), "asking the question answered it: {state}");
}

/// **4. A folded AGENT block is not a place to ask**, so the question takes the modal.
#[test]
fn a_folded_agent_block_takes_the_modal() {
    let root = room("folded");
    let mut app = editor(&root);
    // **Answer hand-backs here** on, and the block open in the Map's inspector.
    app.insert_resource(HandBackHere(true));
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<NightShiftItem>>().single(world).expect("the View menu carries one Show agent row")
    };
    app.world_mut().commands().trigger(ValueChange { source: row, value: true, is_final: true });
    updates(&mut app, 6);
    assert!(
        app.world_mut().query_filtered::<Entity, With<bevy_dark_factory::night_shift::NightShift>>().iter(app.world()).count() == 1,
        "the AGENT block is not open, so this case would prove nothing"
    );

    // **Zen mode run**, which folds every dock including the one the block stands in.
    let ran = call(&mut app, "blueprint/run_command", serde_json::json!({"id": "shell.zen"}))
        .unwrap_or_else(|e| panic!("shell.zen: {e}"));
    assert_eq!(ran["outcome"], serde_json::json!("ran"), "{ran}");
    updates(&mut app, 6);
    assert!(app.world().resource::<ShellView>().zen, "`shell.zen` did not fold the shell");
    // **The agent's own chord went through the key path**, so the follow's idle clock counts it as a gesture and
    // the hand-back would rightly be held. This test is about the folded block, not the hold, so the window is
    // let to run out first — which is also what an agent that calls `blueprint/present` after a pause sees.
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert!(
        !app.world().resource::<bevy_dark_factory::follow::Following>().busy(),
        "the idle window did not run out, so this case would be testing the hold again"
    );

    let id = place(&mut app);
    let answered = present(&mut app, &id);
    assert_eq!(answered["held"], serde_json::Value::Bool(false), "nothing was in the way, so nothing should wait: {answered}");
    assert!(
        app.world().resource::<Confirm>().asking(Asked::Presentation),
        "the question went to a block Zen mode has folded, where nobody can see it"
    );
    app.update();
    assert_eq!(heading(&mut app).as_deref(), Some("the made bed"));
    assert!(
        app.world().resource::<Presenting>().0.as_ref().is_some_and(|p| !p.inline),
        "the presentation still claims it was asked in the block"
    );
}
