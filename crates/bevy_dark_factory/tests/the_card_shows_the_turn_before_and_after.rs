//! **The hand-back card shows the turn's two pictures, side by side, small** (UX-40, #761).
//!
//! The card asked Keep or Undo all over three rows of prose, while the editor had already taken two pictures of the turn (#460) and showed them
//! only to the agent. The card now draws the before and the after the ledger holds, with a caption that says when the camera moved between them.
//! The pictures are often absent (the viewport was not the map, a dialog stood over it, the readback never landed), so the empty box reads as a
//! caption and never as a blank rectangle, and Keep and Undo all answer either way.
//!
//! # What is proved
//!
//! 1. **Two turns on one map**: each card draws two images, and each image is the ledger's own picture, by SHA-256 (the file the ledger stored
//!    under that name hashes to it, and the pixels drawn are that file's).
//! 2. **A camera move recorded between the shots is said** in the caption.
//! 3. **A headless app, where no picture ever lands, folds the box to its caption**, and Keep and Undo all still answer.
//! 4. **With the ledger off there are no pictures to show**, the box is a caption saying so, and the card still answers.

use bevy::prelude::*;
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::{HandBackAnswer, HandBackCard, HandBackHere, HandBackShot, HandBackShotsCaption, HandBackSwitch, NightShiftItem};
use bevy_dark_factory::present::Reply;
use bevy_dark_factory::turn_store;
use bevy_gooey::{Activate, ValueChange};

use crate::a_turn_is_recorded_for_learning::{FRAMES_AT_MOST, call, editor, ledger_of, place, present, render_what_is_asked, written};
use crate::fixtures;

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// The AGENT block open and "Answer hand-backs here" on, so the hand-back is a card in the block.
fn answer_in_the_block(app: &mut App) {
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<NightShiftItem>>().single(world).expect("the View menu carries one Show agent row")
    };
    app.world_mut().commands().trigger(ValueChange { source: row, value: true, is_final: true });
    updates(app, 6);
    let switch = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<HandBackSwitch>>().single(world).expect("the block carries the switch")
    };
    app.world_mut().commands().trigger(ValueChange { source: switch, value: true, is_final: true });
    updates(app, 4);
    assert!(app.world().resource::<HandBackHere>().0, "the card is the answer's place");
}

fn press(app: &mut App, reply: Reply) {
    let button = {
        let world = app.world_mut();
        world.query::<(Entity, &HandBackAnswer)>().iter(world).find(|(_, answer)| answer.0 == reply).map(|(entity, _)| entity).expect("the card has that button")
    };
    app.world_mut().commands().trigger(Activate { entity: button });
    updates(app, 6);
}

fn cards(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query_filtered::<Entity, With<HandBackCard>>().iter(world).count()
}

/// The pictures the card draws: (is the after, the picture's SHA-256, the image the node shows).
fn drawn(app: &mut App) -> Vec<(bool, String, Handle<Image>)> {
    let world = app.world_mut();
    let mut shots: Vec<(bool, String, Handle<Image>)> = world.query::<(&HandBackShot, &ImageNode)>().iter(world).map(|(shot, node)| (shot.after, shot.sha256.clone(), node.image.clone())).collect();
    shots.sort_by_key(|(after, _, _)| *after);
    shots
}

/// What the box says in words.
fn caption(app: &mut App) -> String {
    let world = app.world_mut();
    world.query_filtered::<&Text, With<HandBackShotsCaption>>().iter(world).map(|text| text.0.clone()).collect::<Vec<_>>().join(" | ")
}

/// **Step frames until the ledger has written `turns` records**, delivering each picture asked for when `render` is set (the test plays the renderer).
fn until_turns(app: &mut App, turns: usize, render: bool) {
    for _ in 0..FRAMES_AT_MOST {
        app.update();
        if render {
            render_what_is_asked(app);
        }
        if written(app) >= turns {
            return;
        }
    }
    panic!("the ledger wrote {} of {turns} records in {FRAMES_AT_MOST} frames", written(app));
}

/// **Every picture the ledger was asked for lands**, then the card is read.
fn a_turn_with_pictures(app: &mut App, labels: &std::path::Path, at: [f32; 2]) -> turn_store::Turn {
    let before = written(app);
    let placed = place(app, at);
    render_what_is_asked(app);
    present(app, &[placed], &["a bed"]);
    until_turns(app, before + 1, true);
    updates(app, 6);
    ledger_of(labels).turns().nth(before).cloned().unwrap_or_else(|| panic!("no turn was written"))
}

/// **Two turns on one map; each card draws the two pictures the ledger holds.**
#[test]
fn each_card_draws_the_two_pictures_the_ledger_holds() {
    let (mut app, labels) = editor("card_pairs");
    answer_in_the_block(&mut app);
    let mut seen: Vec<String> = Vec::new();
    for at in [[20.0, 18.0], [-12.0, 10.0]] {
        let turn = a_turn_with_pictures(&mut app, &labels, at);
        assert_eq!(cards(&mut app), 1, "the hand-back is a card in the block");
        let (before, after) = (
            turn.before.image.as_ref().unwrap_or_else(|| panic!("no before picture: {:?}", turn.before)),
            turn.after.image.as_ref().unwrap_or_else(|| panic!("no after picture: {:?}", turn.after)),
        );
        let drawn = drawn(&mut app);
        assert_eq!(drawn.len(), 2, "the card draws a pair, and only one: {:?}", drawn.iter().map(|(a, s, _)| (a, s)).collect::<Vec<_>>());
        assert_eq!((drawn[0].0, drawn[0].1.as_str()), (false, before.sha256.as_str()), "the first picture is the ledger's before");
        assert_eq!((drawn[1].0, drawn[1].1.as_str()), (true, after.sha256.as_str()), "the second picture is the ledger's after");
        for (_, sha, handle) in &drawn {
            // **The bytes are the ledger's**: the file stored under the digest hashes to it, and the node shows that file's pixels.
            let path = labels.join("images").join(&sha[..2]).join(format!("{sha}.png"));
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(turn_store::sha256_hex(&bytes), *sha, "the picture is stored under the SHA-256 of its bytes");
            let stored = image::load_from_memory(&bytes).unwrap_or_else(|e| panic!("{e}")).to_rgba8();
            let images = app.world().resource::<Assets<Image>>();
            let shown = images.get(handle).unwrap_or_else(|| panic!("the node shows an image that is not in the assets"));
            assert_eq!(shown.data.as_deref(), Some(stored.as_raw().as_slice()), "the card draws the stored picture's pixels");
            seen.push(sha.clone());
        }
        press(&mut app, Reply::Accept);
        assert_eq!(cards(&mut app), 0, "answered, the card goes");
        assert!(drawn_none(&mut app), "and its pictures go with it");
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 4, "two turns, two pictures each, none of them the same picture: {seen:?}");
}

fn drawn_none(app: &mut App) -> bool {
    drawn(app).is_empty()
}

/// **A camera move between the two shots is said.**
#[test]
fn a_camera_move_between_the_shots_is_in_the_caption() {
    let (mut app, labels) = editor("card_moved");
    answer_in_the_block(&mut app);
    // The camera starts over the map's middle; the piece is laid far to one side, so the follow carries the camera there.
    let turn = a_turn_with_pictures(&mut app, &labels, [24.0, 24.0]);
    let (before, after) = (turn.before.camera.as_ref(), turn.after.camera.as_ref());
    assert!(before.is_some() && after.is_some(), "each picture records the camera it was taken from: {before:?} {after:?}");
    assert_ne!(before, after, "the follow moved the camera between the pictures");
    let said = caption(&mut app);
    assert!(said.contains("camera moved"), "the caption says the camera moved: {said:?}");
}

/// **Where no picture ever lands the box is its caption, and Keep and Undo all answer.**
#[test]
fn a_headless_app_folds_the_box_to_its_caption_and_both_answers_still_work() {
    let (mut app, _labels) = editor("card_headless");
    answer_in_the_block(&mut app);
    for (turn, (reply, at)) in [(Reply::Accept, [20.0, 18.0]), (Reply::Undo, [10.0, 12.0])].into_iter().enumerate() {
        let placed = place(&mut app, at);
        // **Nobody plays the renderer**: the pictures asked for never land, and the ledger says so in each shot's reason.
        present(&mut app, &[placed], &["a bed"]);
        until_turns(&mut app, turn + 1, false);
        updates(&mut app, 6);
        assert_eq!(cards(&mut app), 1, "the card is there, waiting for the person");
        assert!(drawn_none(&mut app), "no picture landed, so no picture is drawn");
        let said = caption(&mut app);
        assert!(said.contains("No before and after pictures"), "the empty box reads as a caption: {said:?}");
        assert!(said.contains("did not land"), "and the caption gives the ledger's reason: {said:?}");
        press(&mut app, reply);
        assert_eq!(cards(&mut app), 0, "{reply:?} answered");
        let answer = call(&mut app, "blueprint/state", serde_json::json!({}))["presentation"]["answer"].clone();
        assert_eq!(answer, if reply == Reply::Accept { "kept" } else { "undone" }, "the answer reached the agent");
        updates(&mut app, 4);
    }
}

/// **With the ledger off there is nothing to show**: the box says so in words, and the card answers.
#[test]
fn with_the_ledger_off_the_box_says_there_are_no_pictures() {
    let root = fixtures::Fixture::new(&format!("card_off_{}", std::process::id())).descriptor("bed", "alpha").place_as("bed@0", "bed", (0.0, 0.0)).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    updates(&mut app, 8);
    answer_in_the_block(&mut app);
    let placed = place(&mut app, [2.0, 2.0]);
    present(&mut app, &[placed], &["a bed"]);
    updates(&mut app, 6);
    assert_eq!(cards(&mut app), 1);
    assert!(drawn_none(&mut app), "the ledger took no picture");
    let said = caption(&mut app);
    assert!(said.contains("No pictures of this turn"), "the box is a caption: {said:?}");
    press(&mut app, Reply::Accept);
    assert_eq!(cards(&mut app), 0, "Keep answers with the ledger off");
}
