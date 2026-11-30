//! **A held hand-back is asked where a person can see it, and only over the record it was asked for** (review
//! of #720).
//!
//! `blueprint/present` decided where to ask at the call and the release replayed that decision, so a block laid
//! out then and folded by the time the person let go took the inline path with nothing on screen asking; and
//! `ask_again_when_the_block_closes` gated on the block *existing* rather than on its being laid out, so a folded
//! block never handed its question to the modal either. The release also wrote `Presented::inline` and
//! `Presented::held` without checking the record was the one it was holding, which left `held: true` in
//! `blueprint_state` on a record nothing would ever ask.
//!
//! **What is proved**
//!
//! 1. **A block folded between the call and the release** takes the modal: the release measures it again.
//! 2. **A block folded while the card waits in it** hands the question to the modal: the fallback measures it too.
//! 3. **A record that is no longer the ask's** is not written to: the hold is dropped and no question is asked.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::confirm::{Asked, Confirm};
use bevy_dark_factory::follow::FOLLOW_IDLE_S;
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::{HandBackHere, NightShiftItem};
use bevy_dark_factory::present::{HeldAsk, HeldHandBack, Presenting};
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::shell_view::ShellView;
use bevy_gooey::ValueChange;

use crate::fixtures;

/// **One frame of the test clock**, seconds: 60 Hz, as the follow's own tests step it.
const FRAME: f32 = 1.0 / 60.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("held_where_{tag}_{}", std::process::id()))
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

/// **The person takes the view for one frame and lets go**, so the hold is real and the idle window is running.
fn take_the_view_and_let_go(app: &mut App) {
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    app.update();
    assert!(app.world().resource::<bevy_dark_factory::follow::Following>().busy(), "the press did not reach the follow's clock");
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.release(MouseButton::Left);
    mouse.clear();
    app.update();
}

fn show_the_block(app: &mut App) {
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<NightShiftItem>>().single(world).expect("the View menu carries one Show agent row")
    };
    app.world_mut().commands().trigger(ValueChange { source: row, value: true, is_final: true });
    updates(app, 6);
    assert!(
        !app.world_mut().query_filtered::<Entity, With<bevy_dark_factory::night_shift::NightShift>>().iter(app.world()).next().is_none(),
        "the AGENT block is not open, so this case would prove nothing"
    );
}

fn run_zen(app: &mut App) {
    call(app, "blueprint/run_command", serde_json::json!({"id": "shell.zen"})).unwrap_or_else(|e| panic!("shell.zen: {e}"));
    updates(app, 6);
    assert!(app.world().resource::<ShellView>().zen, "`shell.zen` did not fold the shell");
}

/// **Let the follow's idle window run out**, so a hold released here is the block's question and not the clock's.
fn wait_out_the_idle_window(app: &mut App) {
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert!(
        !app.world().resource::<bevy_dark_factory::follow::Following>().busy(),
        "the idle window did not run out, so this case would be testing the hold again"
    );
}

/// **1. A block laid out at the call and folded before the release takes the modal.**
#[test]
fn a_block_folded_between_the_call_and_the_release_takes_the_modal() {
    let root = room("folded_at_release");
    let mut app = editor(&root);
    app.insert_resource(HandBackHere(true));
    show_the_block(&mut app);
    wait_out_the_idle_window(&mut app);

    // Held, because the person is working the view.
    take_the_view_and_let_go(&mut app);
    let id = place(&mut app);
    let answered = present(&mut app, &id);
    assert_eq!(answered["held"], serde_json::Value::Bool(true), "nothing was held, so this case proves nothing: {answered}");

    // **The block is folded while the question waits**: Zen mode takes every dock, this one included.
    run_zen(&mut app);
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
        if app.world().resource::<Confirm>().is_open() {
            break;
        }
    }
    assert!(
        app.world().resource::<Confirm>().asking(Asked::Presentation),
        "the question was released into a folded block, where nobody can see it"
    );
    assert!(
        app.world().resource::<Presenting>().0.as_ref().is_some_and(|p| !p.inline),
        "the presentation still says the block holds the question"
    );
    assert!(app.world().resource::<HeldHandBack>().0.is_none(), "the hold was not cleared");
}

/// **2. A block folded while its card waits hands the question to the modal.**
#[test]
fn a_block_folded_with_the_card_in_it_hands_the_question_to_the_modal() {
    let root = room("folded_with_card");
    let mut app = editor(&root);
    app.insert_resource(HandBackHere(true));
    show_the_block(&mut app);
    wait_out_the_idle_window(&mut app);

    // Asked now, in the block: nothing is holding it.
    let id = place(&mut app);
    let answered = present(&mut app, &id);
    assert_eq!(answered["held"], serde_json::Value::Bool(false), "the question was held with nothing in the way: {answered}");
    assert!(
        !app.world().resource::<Confirm>().is_open(),
        "the block holds the question, so the modal must not"
    );
    assert!(
        app.world().resource::<Presenting>().0.as_ref().is_some_and(|p| p.inline),
        "the presentation does not say the block holds the question"
    );

    // **Zen folds the block the card is drawn in**, and the fallback has to notice.
    run_zen(&mut app);
    updates(&mut app, 6);
    assert!(
        app.world().resource::<Confirm>().asking(Asked::Presentation),
        "the card stayed in a folded block: the fallback asks whether the block exists, not whether it is drawn"
    );
    assert!(
        app.world().resource::<Presenting>().0.as_ref().is_some_and(|p| !p.inline),
        "the presentation still claims the block holds the question"
    );
}

/// **3. A record that is no longer the ask's is not written to**, and nothing is asked over it.
#[test]
fn a_release_over_another_record_asks_nothing_and_leaves_it_alone() {
    let root = room("stale_record");
    let mut app = editor(&root);
    let id = place(&mut app);
    take_the_view_and_let_go(&mut app);
    let answered = present(&mut app, &id);
    assert_eq!(answered["held"], serde_json::Value::Bool(true), "nothing was held: {answered}");
    assert!(app.world().resource::<HeldHandBack>().0.is_some());

    // **The record is replaced under the hold**, as a door change or a later presentation would.
    app.world_mut().resource_mut::<Presenting>().0 = None;
    let other = HeldAsk {
        id: "present-0".to_owned(),
        title: "a question nobody asked".to_owned(),
        body: "…".to_owned(),
        undo: "Undo 0 operations".to_owned(),
        inline: false,
    };
    let held = app.world().resource::<HeldHandBack>().0.clone().expect("a hold");
    assert_ne!(held.id, other.id, "this case needs two different presentations");
    app.world_mut().resource_mut::<HeldHandBack>().0 = Some(other);

    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
    assert!(!app.world().resource::<Confirm>().is_open(), "a stale ask was put on screen");
    assert!(app.world().resource::<HeldHandBack>().0.is_none(), "a stale hold was kept for ever");
    let state = call(&mut app, "blueprint/state", serde_json::json!({})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        state["presentation"],
        serde_json::Value::Null,
        "no record is present, so the state must not claim a held question: {}",
        state["presentation"]
    );
    assert_eq!(app.world().resource::<OpenMap>().map.placements.len(), 2, "the map was changed by a stale ask");
}
