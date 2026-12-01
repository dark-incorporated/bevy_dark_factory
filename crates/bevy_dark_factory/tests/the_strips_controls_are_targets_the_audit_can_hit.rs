//! **The history strip's two controls are targets the audit can hit** (#716, NS-23; director's review of
//! #716, item 4).
//!
//! The strip's Look and Undo were plain `bevy_gooey::button(..)`, the same constructor as the status
//! band's chips that `docs/ui/target-allow.yaml` lists at 23 px — and
//! `every_target_is_big_enough_or_spaced` never selects a piece, so the strip is laid out in no sweep
//! and NS-23 added two targets the audit had not seen. They are now the skin's own `bar_h` tall.
//!
//! This file is that missing sweep: it selects a piece with history, lays the editor out at **1600×1000**
//! and at **1024×640** (the skin's `window_max_fit` and `window_min`), collects every `TabIndex` node's
//! rect in logical pixels, builds [`Target`]s the way the audit does, and asserts the strip's **Look and
//! Undo** are not among [`failures`]. It does not edit the audit and does not touch the allow-list: the
//! strip must pass on its own.
//!
//! Research, quoted in the series' tracking issue (#730):
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: "Current tools only support branching of an entire
//!   project file, but CAD users expressed the need to branch just a subset of the project" — the strip
//!   is how a person acts on one thing, and its controls have to be reachable.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use bevy_dark_factory::editor::lock_on_placement;
use bevy_dark_factory::inspector_view::{InspectorHistoryLook, InspectorHistoryUndo};
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::json;

use crate::every_target_is_big_enough_or_spaced::{Target, failures};
use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;
const SETTLE: usize = 90;

/// **The skin's two layout sizes**, which are where a target is measured: the widest the editor fits and
/// the narrowest it opens at (`LayoutMetrics::window_max_fit_*` and `window_min_*`).
const WIDE: (f32, f32) = (1600.0, 1000.0);
const NARROW: (f32, f32) = (1024.0, 640.0);

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
        .place("site/wall", (5.5, 5.5))
        .side(32.0)
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    for _ in 0..8 {
        app.update();
    }
    app
}

fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world().resource::<OpenMap>().map.placements.iter().find(|p| p.at == at).unwrap_or_else(|| panic!("no placement at {at:?}")).id.clone()
}

/// **A piece with two lines of history**: a note that names it, and a move of it.
fn a_piece_with_history(app: &mut App, id: &str) {
    let note = json!({"anchors": [{"subject": {"placement": id}, "role": "change"}, {"subject": {"region": {"rect": [1.0, 1.0, 9.0, 9.0]}}, "role": "change"}], "text": "tidy the gallery"});
    for (op, params) in [("note_add", note), ("note_send", json!({})), ("note_claim", json!({"id": "n1", "agent": "omp"}))] {
        let mut ctx = Ctx {
            project: Some(app.world().resource::<Project>().clone()),
            open: Some(app.world().resource::<OpenMap>().clone()),
            session: "agent".to_owned(),
            source: Source::Agent,
            ..Ctx::default()
        };
        if let Ok(Applied::Done { .. }) = ops::dispatch(&mut ctx, op, &params)
            && let Some(fresh) = ctx.open.take()
        {
            app.world_mut().resource_mut::<OpenMap>().map = fresh.map;
        }
    }
    let mut ctx = Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        session: "agent".to_owned(),
        source: Source::Agent,
        ..Ctx::default()
    };
    match ops::dispatch(&mut ctx, "placement_move", &json!({"id": id, "by": [0.5, 0.0]})) {
        Ok(Applied::Done { .. }) => {}
        other => panic!("the move: {other:?}"),
    }
    if let Some(fresh) = ctx.open.take() {
        app.world_mut().resource_mut::<OpenMap>().map = fresh.map;
    }
}

/// **How far `subtree_text` walks before giving up**, nodes. `every_target_is_big_enough_or_spaced`'s own
/// bound, kept here so a malformed tree cannot hang this sweep: a gooey button's words are one node down.
const SUBTREE_BUDGET: usize = 512;

/// **The first text drawn anywhere under `at`**, depth first in child order — the way
/// `every_target_is_big_enough_or_spaced::targets` names a target.
///
/// `world.get::<Text>(e)` on the button itself answers `""`: gooey draws a button's words in a child, so
/// every name built from the node alone was empty and `wanting.iter().filter(|w| w.starts_with(name))`
/// could never match the strip. Naming it by its subtree is what makes the "not among the failures" half
/// of the assertion live.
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

/// **Every target on screen**, collected the way the audit collects them: each node with gooey's
/// `TabIndex`, its rect in logical pixels, named by the first words drawn anywhere under it in child order.
fn targets(app: &mut App) -> Vec<Target> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform), With<bevy::input_focus::tab_navigation::TabIndex>>();
    let found: Vec<(Entity, ComputedNode, UiGlobalTransform)> = query.iter(world).map(|(e, n, t)| (e, *n, *t)).collect();
    // **The texts and the child order, in one pass**: `Children` is the order the node spawned, so a node
    // with several text children is named by the first the button drew and not by whichever one the
    // archetype tables happened to list first.
    let mut children_of: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
    let mut texts: BTreeMap<Entity, String> = BTreeMap::new();
    let mut names = world.query::<(Entity, Option<&Children>, Option<&Text>)>();
    for (e, children, text) in names.iter(world) {
        if let Some(children) = children {
            children_of.entry(e).or_default().extend(children.iter().collect::<Vec<Entity>>());
        }
        // **A keycap is not the label**, the same exclusion the audit makes: a chord drawn beside a word
        // would name the control `Cmd+Z`.
        if let Some(text) = text
            && world.get::<bevy_gooey::ChordText>(e).is_none()
        {
            texts.insert(e, text.0.clone());
        }
    }
    found
        .into_iter()
        // **A node with no size is not drawn, so it is not a target**, the audit's own filter: a control
        // inside a folded panel or a closed menu measures 0 x 0, and counting them would report every
        // one of them as a failure and drown the strip's own name in the list.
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

/// **The strip's Look and Undo, by the component they carry**, and their rects.
fn strip_buttons(app: &mut App) -> Vec<(String, (f32, f32, f32, f32))> {
    let world = app.world_mut();
    let mut found = Vec::new();
    let mut looks = world.query_filtered::<(Entity, &InspectorHistoryLook), With<ComputedNode>>();
    let look_ids: Vec<Entity> = looks.iter(world).map(|(e, _)| e).collect();
    let mut undos = world.query_filtered::<(Entity, &InspectorHistoryUndo), With<ComputedNode>>();
    let undo_ids: Vec<Entity> = undos.iter(world).map(|(e, _)| e).collect();
    for (name, ids) in [("Look", look_ids), ("Undo", undo_ids)] {
        for e in ids {
            let Some(node) = world.get::<ComputedNode>(e).copied() else { continue };
            let Some(at) = world.get::<UiGlobalTransform>(e).copied() else { continue };
            let size = node.size() * node.inverse_scale_factor();
            found.push((name.to_owned(), (at.translation.x - size.x * 0.5, at.translation.y - size.y * 0.5, size.x, size.y)));
        }
    }
    found
}

fn at_size(app: &mut App, (w, h): (f32, f32)) {
    // **The window the layout is measured in**, set before the door rebuilds its panels.
    bevy_dark_factory::harness::resize_surface(app, w as u32, h as u32).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE {
        app.update();
    }
}

#[test]
fn the_strips_look_and_undo_are_targets_the_audit_can_hit() {
    let mut app = editor("strip_targets");
    let a = id_at(&app, (2.5, 2.5));
    a_piece_with_history(&mut app, &a);
    assert!(lock_on_placement(app.world_mut(), &a), "the piece is on the map");

    for size in [WIDE, NARROW] {
        at_size(&mut app, size);
        let buttons = strip_buttons(&mut app);
        assert!(!buttons.is_empty(), "the strip drew its controls at {size:?}: {buttons:?}");
        let all = targets(&mut app);
        let wanting = failures(&all);
        for (name, rect) in &buttons {
            assert!(rect.2 >= 24.0 && rect.3 >= 24.0, "the strip's {name} is {}x{} px at {size:?}, under the 24 px target the audit holds", rect.2, rect.3);
            // **The target standing where the strip's control is**, which is how the audit sees it — a
            // control the audit never collects is the defect this test exists for, so the strip's rects
            // are in the sweep and not only in a private query.
            let seen = all.iter().find(|t| (t.x - rect.0).abs() < 1.0 && (t.y - rect.1).abs() < 1.0 && (t.w - rect.2).abs() < 1.0 && (t.h - rect.3).abs() < 1.0);
            let seen = seen.unwrap_or_else(|| panic!("the strip's {name} at {rect:?} is not among the targets the audit collects at {size:?}"));
            // **Named by the words it draws.** gooey draws a button's words in a child, so a name read
            // from the button node alone is `""` and the failure filter below can never match the strip:
            // that is what made this test's second half inert.
            assert_eq!(seen.name, *name, "the strip's {name} at {rect:?} is named by the words it draws, so the audit's failure list can match it, at {size:?}");
            // **Not among the failures, by its exact name and size** — the audit writes
            // `<name> (<w> x <h> px)`, so the whole string is compared and a prefix cannot match
            // another control whose words begin the same way.
            let mine = format!("{} ({} x {} px)", seen.name, seen.w.round(), seen.h.round());
            assert!(!wanting.contains(&mine), "the strip's {name} is among the audit's failures at {size:?}: {mine:?} (all failures: {wanting:?})");
        }
    }
}
