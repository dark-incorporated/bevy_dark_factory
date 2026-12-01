//! **Hide survives a pause that starts its count again, and the cue's priority holds with two states
//! live** (NS-15, #723; director's review of #723, items 2 and 3).
//!
//! **The bug this pins.** `PauseRefusals`' count is this pause's and resets to zero when the person turns
//! the pause on (NS-09, #721). The first cue stored the raw count as the place Hide had put it away at,
//! so: Hide at 2, pause off, pause on, one refusal → `1 > 2` is false and the cue never came back. The
//! hide is now keyed by a serial that only grows, so a pause that begins after a Hide is always above it.
//!
//! **The priority.** A pending question wins over a refusal, which wins over a change — one state at a
//! time, one node, with the less urgent states still live underneath.
//!
//! **The Refused state's controls** exist only while the cue is Refused, so the audit's ten-workspace sweep
//! never lays them out. This file lays them out at 1600×1000 and 1024×640 and holds them to the same
//! 24 px floor the audit holds every other target to (WCAG 2.2 SC 2.5.8).

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use blueprint_model::notes::{Anchor, Subject};

use bevy_dark_factory::follow::{Cue, HideRefusalButton, LookChip, LookChipNode, ResumeWritesButton};
use bevy_dark_factory::harness;
use bevy_dark_factory::night_shift::PauseItem;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::every_target_is_big_enough_or_spaced::{Target, failures};
use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;
const SETTLE: usize = 90;

/// **The skin's two layout sizes** (`LayoutMetrics::window_max_fit_*` and `window_min_*`): where a target
/// is measured.
const WIDE: (f32, f32) = (1600.0, 1000.0);
const NARROW: (f32, f32) = (1024.0, 640.0);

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

fn run(app: &mut App, op: &str, params: serde_json::Value, source: Source) -> String {
    let mut c = Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        source,
        ..Ctx::default()
    };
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

fn cue(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    let found: Vec<Entity> = q.iter(world).collect();
    assert!(found.len() <= 1, "the window holds {} Night Shift cues, and there is to be one", found.len());
    found.first().copied()
}

fn drawn(app: &mut App, root: Entity) -> Option<String> {
    let world = app.world_mut();
    let mut q = world.query::<(&Text, &ChildOf)>();
    q.iter(world).find(|(_, parent)| parent.parent() == root).map(|(text, _)| text.0.clone())
}

/// **An agent's change on the map, through the BRP method**: that handler is where the follow request is
/// raised (`dispatch` never raises one, or a person's own key would move the camera).
fn agent_add(app: &mut App, at: [f32; 2]) {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": at}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "applied", "{answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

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

fn refused_write(app: &mut App, at: [f32; 2]) {
    let answer = call(
        app,
        "blueprint/operation_apply",
        serde_json::json!({"operation": "placement_add", "parameters": {"piece": "site/wall", "at": at}, "dry_run": false}),
    );
    assert_eq!(answer["outcome"], "refused", "{answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

/// **An agent's note on the wall, sent, claimed, and its question asked**: the Asks state's own path.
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

fn at_size(app: &mut App, (w, h): (f32, f32)) {
    bevy_dark_factory::harness::resize_surface(app, w as u32, h as u32).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE {
        app.update();
    }
}

#[test]
fn a_refusal_after_a_hidden_pause_shows_again() {
    let root = room("cue_hide_across_pause");
    let mut app = editor(&root);

    // **Two refusals, then Hide**: the cue goes and the person has put away a count of two.
    pause(&mut app, true);
    refused_write(&mut app, [20.0, 20.0]);
    refused_write(&mut app, [22.0, 22.0]);
    let shown = cue(&mut app).expect("the refusals put the cue up");
    assert_eq!(drawn(&mut app, shown).as_deref(), Some("Refused: 2 writes while paused"));
    let hide = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<HideRefusalButton>>();
        q.iter(world).next().expect("the Refused state carries a Hide button")
    };
    app.world_mut().trigger(bevy_gooey::Activate { entity: hide });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(cue(&mut app), None, "Hide did not put the cue away");

    // **The pause off and on again, and one refusal**: this pause's count is one, and the person hid a
    // count of two — a cue keyed by the count would never return. Keyed by the serial it must.
    pause(&mut app, false);
    pause(&mut app, true);
    refused_write(&mut app, [24.0, 24.0]);
    let back = cue(&mut app).expect("a refusal after a pause that began after the Hide must show again");
    assert_eq!(
        drawn(&mut app, back).as_deref(),
        Some("Refused: 1 write while paused"),
        "the new pause's first refusal is its own count"
    );
}

/// **The priority, with the less urgent states still live underneath**: a pending question wins over a
/// refusal, which wins over a change, and there is exactly one cue throughout.
#[test]
fn asks_beats_refused_beats_changed_and_there_is_one_cue() {
    let root = room("cue_priority");
    let mut app = editor(&root);

    // **Changed**: the person holds the view, so an agent's change waits and the cue names it.
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    agent_add(&mut app, [12.0, 12.0]);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    let first = cue(&mut app).expect("the held change puts the cue up");
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::Changed);
    assert!(drawn(&mut app, first).is_some_and(|words| words.ends_with(" — Look")), "the change's words: {:?}", drawn(&mut app, first));

    // **Refused wins over Changed**, and the change is still waiting underneath it.
    pause(&mut app, true);
    refused_write(&mut app, [20.0, 20.0]);
    assert!(app.world().resource::<LookChip>().cue == Cue::Refused, "a refusal must outrank a change");
    let refused = cue(&mut app).expect("one cue, now Refused");
    assert_eq!(drawn(&mut app, refused).as_deref(), Some("Refused: 1 write while paused"));
    assert!(app.world().resource::<bevy_dark_factory::follow::Following>().pending() > 0, "the change is still live underneath the refusal, or the priority is untested");

    // **Asks wins over Refused**, with the refusal and the change still there.
    claimed_and_asking(&mut app);
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::Asks, "a question must outrank a refusal");
    let asking = cue(&mut app).expect("one cue, now Asks");
    let said = drawn(&mut app, asking).expect("the asking cue draws its words");
    assert!(said.starts_with("Asks:") && said.contains(QUESTION), "the asking words: {said:?}");

    // **Answer the question and the refusal is what is left**, on the same one node.
    run(&mut app, "note_answer", serde_json::json!({"id": "n1", "answer": "yes, one cell"}), Source::Human);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::Refused, "with the question answered the refusal is next");
    let back = cue(&mut app).expect("the one cue is now the refusal");
    assert_eq!(drawn(&mut app, back).as_deref(), Some("Refused: 1 write while paused"));
}

/// **The Refused state's two controls are targets the audit's rule can hold**, at both window sizes.
#[test]
fn the_refused_cues_controls_stand_at_the_target_floor() {
    let root = room("cue_refused_targets");
    let mut app = editor(&root);
    pause(&mut app, true);

    for size in [WIDE, NARROW] {
        at_size(&mut app, size);
        refused_write(&mut app, [20.0, 20.0]);
        assert_eq!(app.world().resource::<LookChip>().cue, Cue::Refused, "the refusal puts the Refused state up at {size:?}");
        let buttons = refused_buttons(&mut app);
        assert_eq!(buttons.len(), 2, "the Refused state carries Resume writes and Hide at {size:?}: {buttons:?}");
        let all = targets(&mut app);
        let wanting = failures(&all);
        for (name, rect) in &buttons {
            assert!(rect.2 >= 24.0 && rect.3 >= 24.0, "the Refused cue's {name} is {}x{} px at {size:?}, under the 24 px target the audit holds", rect.2, rect.3);
            // **The target standing where the control is**, so the sweep is the audit's own view of it.
            let seen = all
                .iter()
                .find(|t| (t.x - rect.0).abs() < 1.0 && (t.y - rect.1).abs() < 1.0 && (t.w - rect.2).abs() < 1.0 && (t.h - rect.3).abs() < 1.0)
                .unwrap_or_else(|| panic!("the Refused cue's {name} at {rect:?} is not among the targets the audit collects at {size:?}"));
            assert_eq!(seen.name, *name, "the Refused cue's {name} is named by the words it draws, at {size:?}");
            let mine = format!("{} ({} x {} px)", seen.name, seen.w.round(), seen.h.round());
            assert!(!wanting.contains(&mine), "the Refused cue's {name} is among the audit's failures at {size:?}: {mine:?} (all failures: {wanting:?})");
        }
        // **Put the refusal away again**, so each size starts from nothing waiting.
        let hide = refused_buttons(&mut app).into_iter().find(|(name, _)| name == "Hide").map(|_| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<HideRefusalButton>>();
            q.iter(world).next()
        });
        if let Some(Some(hide)) = hide {
            app.world_mut().trigger(bevy_gooey::Activate { entity: hide });
            for _ in 0..frames_of(0.2) {
                app.update();
            }
        }
    }
}

/// **The Refused cue's two controls, by the component they carry**, and their rects in logical pixels.
fn refused_buttons(app: &mut App) -> Vec<(String, (f32, f32, f32, f32))> {
    let world = app.world_mut();
    let mut found = Vec::new();
    let mut resumes = world.query_filtered::<Entity, With<ResumeWritesButton>>();
    let resume_ids: Vec<Entity> = resumes.iter(world).collect();
    let mut hides = world.query_filtered::<Entity, With<HideRefusalButton>>();
    let hide_ids: Vec<Entity> = hides.iter(world).collect();
    for (name, ids) in [("Resume writes", resume_ids), ("Hide", hide_ids)] {
        for e in ids {
            let Some(node) = world.get::<ComputedNode>(e).copied() else { continue };
            let Some(at) = world.get::<UiGlobalTransform>(e).copied() else { continue };
            let size = node.size() * node.inverse_scale_factor();
            found.push((name.to_owned(), (at.translation.x - size.x * 0.5, at.translation.y - size.y * 0.5, size.x, size.y)));
        }
    }
    found
}

/// **How far the words walk before giving up**, nodes: the audit's own bound.
const SUBTREE_BUDGET: usize = 512;

fn subtree_text(at: Entity, children_of: &BTreeMap<Entity, Vec<Entity>>, texts: &BTreeMap<Entity, String>) -> String {
    let mut stack = vec![at];
    let mut seen = 0usize;
    while let Some(node) = stack.pop() {
        seen += 1;
        if seen > SUBTREE_BUDGET {
            break;
        }
        if let Some(text) = texts.get(&node) {
            return text.clone();
        }
        stack.extend(children_of.get(&node).into_iter().flatten().rev().copied());
    }
    String::new()
}

/// **Every target on screen**, collected as the audit does: a `TabIndex` node's rect in logical pixels,
/// named by the first words drawn under it.
fn targets(app: &mut App) -> Vec<Target> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform), With<bevy::input_focus::tab_navigation::TabIndex>>();
    let found: Vec<(Entity, ComputedNode, UiGlobalTransform)> = query.iter(world).map(|(e, n, t)| (e, *n, *t)).collect();
    let mut children_of: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
    let mut texts: BTreeMap<Entity, String> = BTreeMap::new();
    let mut names = world.query::<(Entity, Option<&Children>, Option<&Text>)>();
    for (e, children, text) in names.iter(world) {
        if let Some(children) = children {
            children_of.entry(e).or_default().extend(children.iter().collect::<Vec<Entity>>());
        }
        if let Some(text) = text
            && world.get::<bevy_gooey::ChordText>(e).is_none()
        {
            texts.insert(e, text.0.clone());
        }
    }
    found
        .into_iter()
        .filter(|(_, node, _)| {
            let size = node.size();
            size.x > 0.0 && size.y > 0.0
        })
        .map(|(e, node, at)| {
            let size = node.size() * node.inverse_scale_factor();
            let centre = at.translation;
            Target { name: subtree_text(e, &children_of, &texts).trim().to_owned(), x: centre.x - size.x * 0.5, y: centre.y - size.y * 0.5, w: size.x, h: size.y }
        })
        .collect()
}
