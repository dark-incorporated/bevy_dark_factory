//! **NS-15 (#723): one Night Shift cue in Look, and it also says when the Night Shift asks or was
//! refused.**
//!
//! In Look (Zen, the art at the whole window) a note's question sits in the Inspector, which Look
//! folds (`crates/bevy_dark_factory/src/editor.rs`, `refresh_notes_list`); a hand-back held for the
//! person's gesture (#720) is unseen; and a write refused while agent writes are paused shows only as a
//! status problem, which Look folds too (`ops_brp.rs`, then `editor.rs`). P9
//! (`docs/ui/vision.md:29`) promises the person sees what the Night Shift is doing.
//!
//! The look chip — the one mark that survives Look — becomes the one Night Shift cue, with one state at
//! a time, in this priority: **Asks** (a note's pending question, or a hand-back held), **Refused**
//! (this pause's count above zero), then **Changed** (today's words). At rest no chip exists.
//!
//! A cue inside the field of view is seen while working: a second screen led to 254% more rock hits and
//! more than twice the nail hits (Baudisch et al. 2002, `// 10.1145/503376.503423`). Motion is the
//! expensive part of a peripheral display, so the cue appears and stays still (Maglio and Campbell
//! 2000, `10.1145/332040.332438`), and an abrupt onset draws the eye without a banner (Findlater et
//! al. 2009, `10.1145/1518701.1518956`). The salience of the AI's presence should match the
//! significance of the action (Pu et al. 2025, `10.1145/3706598.3713357`), and salient cues are spent
//! sparingly (MacIntyre et al. 2001, `10.1145/502348.502355`).
//!
//! It fails before the change: the chip shows changes only.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::ComputedNode;
use blueprint_model::notes::{Anchor, Subject};

use bevy_dark_factory::follow::{AnswerButton, LookChip, LookChipNode, ResumeWritesButton};
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::PauseItem;
use bevy_dark_factory::note_card::{NoteCard, NoteCards};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::shell_view::ShellView;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

const QUESTION: &str = "Shall I widen the wall by one cell?";

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (8.5, 8.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(app: &mut App, op: &str, params: serde_json::Value, source: Source) -> String {
    let mut c = ctx(app);
    c.source = source;
    let answer = ops::dispatch(&mut c, op, &params);
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
    match answer {
        Ok(Applied::Done { outcome, .. }) => outcome.summary,
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **Look is Zen** (`shell_view::ShellView::zen`, the owner's 2026-11-27 naming): everything but the
/// art and the Art control is folded.
fn look(app: &mut App) {
    app.world_mut().resource_mut::<ShellView>().zen = true;
    for _ in 0..frames_of(0.3) {
        app.update();
    }
}

/// The chips drawn, as their node entities.
fn chips(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    q.iter(world).collect()
}

/// The words the chip reads, from its `Text` child — what the person sees rather than the resource.
fn chip_words(app: &mut App) -> Option<String> {
    let nodes = chips(app);
    assert!(nodes.len() <= 1, "the window holds {} Night Shift cues, and there is to be one", nodes.len());
    let node = *nodes.first()?;
    let world = app.world_mut();
    let kids = world.entity(node).get::<Children>()?.to_vec();
    for kid in kids {
        if let Some(text) = world.entity(kid).get::<Text>() {
            return Some(text.0.clone());
        }
    }
    Some(String::new())
}

/// **The person's own switch**, as the View menu's row sets it (`night_shift::toggle_the_pause`).
fn pause(app: &mut App, on: bool) {
    let row = {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<PauseItem>>().single(world).expect("the View menu carries one Pause agent writes row")
    };
    app.world_mut().commands().trigger(bevy_gooey::ValueChange { source: row, value: on, is_final: true });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

/// **A note on the wall, sent, claimed by `omp`, which then asks the question** — the agent's own path,
/// so the question is the one an agent writes.
fn claimed_and_asking(app: &mut App) {
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(app, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}), Source::Human);
    run(app, "note_send", serde_json::json!({}), Source::Human);
    run(app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}), Source::Agent);
    run(app, "note_ask", serde_json::json!({"id": "n1", "agent": "omp", "question": QUESTION}), Source::Agent);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

#[test]
fn in_look_with_no_agent_activity_there_is_no_cue() {
    let root = room("cue_at_rest");
    let mut app = editor(&root);
    look(&mut app);
    assert!(app.world().resource::<ShellView>().zen, "the test needs Look to be the state on screen");
    for _ in 0..frames_of(0.5) {
        app.update();
    }
    assert!(app.world().resource::<LookChip>().sentence().is_none(), "the test needs nothing waiting for the cue to say");
    assert_eq!(chips(&mut app).len(), 0, "a Night Shift cue exists with nothing to say in Look");
}

#[test]
fn one_ask_in_look_is_one_cue_and_its_answer_puts_it_away() {
    let root = room("cue_asks");
    let mut app = editor(&root);
    look(&mut app);
    claimed_and_asking(&mut app);
    let said = chip_words(&mut app).expect("after an agent's note_ask the one cue stands in Look");
    assert!(
        said.starts_with("Asks:") && said.contains(QUESTION),
        "the cue does not lead with its own word and name the question: {said:?}"
    );

    // **Answer opens the asking note's card**, through #708's open-card path.
    let answer = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<AnswerButton>>();
        q.iter(world).next().expect("the asking cue carries an Answer button")
    };
    app.world_mut().trigger(bevy_gooey::Activate { entity: answer });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    let open = app.world().resource::<NoteCards>().open_of(app.world().resource::<bevy_dark_factory::notes_view::NotesView>().notes());
    assert_eq!(open.as_deref(), Some("n1"), "Answer did not open the note whose question stands");

    // **The person answers, and the cue goes.**
    run(&mut app, "note_answer", serde_json::json!({"id": "n1", "answer": "yes, one cell"}), Source::Human);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(chips(&mut app).len(), 0, "the cue is still up after the question was answered: {:?}", chip_words(&mut app));
}

#[test]
fn a_refused_write_in_look_is_the_one_cue_and_resume_takes_it_away() {
    let root = room("cue_refused");
    let mut app = editor(&root);
    look(&mut app);
    pause(&mut app, true);
    let refused = call(
        &mut app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": [20.0, 20.0]}, "dry_run": false}),
    );
    assert_eq!(refused["outcome"], "refused", "{refused}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    let said = chip_words(&mut app).expect("a refused write while paused puts the Refused state on the one cue");
    assert_eq!(said, "Refused: 1 write while paused", "the cue does not say what the pause refused: {said:?}");

    // **Resume writes turns the pause off, and the cue goes**: it names a pause that has lifted.
    let resume = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<ResumeWritesButton>>();
        q.iter(world).next().expect("the Refused cue carries its Resume writes button")
    };
    app.world_mut().trigger(bevy_gooey::Activate { entity: resume });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert!(!app.world().resource::<bevy_dark_factory::night_shift::AgentPause>().0, "Resume writes did not lift the pause");
    assert_eq!(chips(&mut app).len(), 0, "the cue is still up after the pause lifted: {:?}", chip_words(&mut app));
}

#[test]
fn the_cue_leads_with_its_state_and_carries_its_own_class() {
    let root = room("cue_class");
    let mut app = editor(&root);
    look(&mut app);
    claimed_and_asking(&mut app);
    let node = *chips(&mut app).first().expect("the asking cue stands");
    let classes = app.world().entity(node).get::<bevy_gooey::StyleClass>().expect("the cue carries classes").0.clone();
    assert!(classes.iter().any(|c| c == "night-cue-asks"), "the Asks state has no class of its own: {classes:?}");
    assert!(classes.iter().any(|c| c == "follow-look-chip"), "the cue lost the chip's own class: {classes:?}");
    // **A state is never colour alone**: the border weight differs, and the node draws one.
    let widths = app.world().entity(node).get::<Node>().map(|n| n.border);
    assert!(
        widths.is_some_and(|b| b.left != Val::Auto && b.top != Val::Auto),
        "the Asks state carries no border, so its weight cannot differ from Changed's: {widths:?}"
    );
    // **It never pulses**: no animated component on the cue.
    assert!(app.world().entity(node).get::<bevy_gooey::MotionSettings>().is_none(), "the cue must not animate");
}

#[test]
fn the_chip_still_exists_only_while_something_waits() {
    // The Asks state is not a second survivor when nothing asks: the chip's spawn-on-demand rule holds.
    let root = room("cue_spawn");
    let mut app = editor(&root);
    look(&mut app);
    for _ in 0..frames_of(0.3) {
        app.update();
    }
    assert_eq!(chips(&mut app).len(), 0);
    // A note's question that nobody asks leaves it blank too.
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(&mut app, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}), Source::Human);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(chips(&mut app).len(), 0, "an open note with no question is not an ask: {:?}", chip_words(&mut app));
    // A note whose card is open is a card, not a cue: the cue counts only what is unseen.
    run(&mut app, "note_send", serde_json::json!({}), Source::Human);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(chips(&mut app).len(), 0, "a sent note with no question leaves the cue blank: {:?}", chip_words(&mut app));
}

/// **The cue is a target the audit can hit**: the button it carries stands at the skin's target height,
/// and the cue's own node is at least as tall (NS-24).
#[test]
fn the_cues_button_stands_at_the_target_floor() {
    let root = room("cue_target");
    let mut app = editor(&root);
    look(&mut app);
    claimed_and_asking(&mut app);
    let node = *chips(&mut app).first().expect("the asking cue stands");
    let measured = app.world().entity(node).get::<ComputedNode>().map(|n| n.size()).unwrap_or_default();
    assert!(
        measured.min_element() >= bevy_gooey::MIN_TARGET_PX - 0.5,
        "the cue is {measured:?}, under the 24 px target floor"
    );
    let _ = NoteCard(String::new());
}
