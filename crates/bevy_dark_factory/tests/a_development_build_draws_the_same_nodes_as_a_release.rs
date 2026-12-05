//! **An unedited checkout draws what a release draws** (HC-04, #771; `docs/design/hot-chrome.md` C2): the node tree a development
//! build lays out for the checkout it was built from equals a release's, node for node.
//!
//! **Development mode changes where the chrome is read from, never what it says; the one thing it adds is the row of a command that
//! exists only in development mode (HC-06, #773).** The View menu lists `commands::all_in(development)`, so a development build's
//! carries the row for `view.inspect_style` and a release's does not. Those rows (each with its children) are skipped when the tree
//! is walked; every other node is compared, and the counts must still be equal.

use bevy::prelude::*;
use bevy_dark_factory::{commands, menu_bar::MenuCommand};

use crate::fixtures;
use crate::settle_support;

/// The names of nodes that blink: their `display` is the wall clock's, so it is not compared.
const BLINKING: [&str; 1] = ["terminal caret"];

/// One line per node, depth-first from each root: its style, its text and its laid-out size, with no entity ids.
///
/// **A menu row of a command that exists only in development mode is left out, with its children** (`commands::is_dev_only`): the row
/// carries its command ([`MenuCommand`]), so it is found by that and not by a count.
fn tree(app: &mut App) -> Vec<String> {
    fn walk(world: &World, entity: Entity, depth: usize, out: &mut Vec<String>) {
        let Some(node) = world.get::<Node>(entity) else { return };
        if world.get::<MenuCommand>(entity).is_some_and(|row| commands::is_dev_only(commands::id_of(row.0))) {
            return;
        }
        let text = world.get::<Text>(entity).map(|t| t.0.clone());
        let size = world.get::<bevy::ui::ComputedNode>(entity).map(|c| (c.size() * c.inverse_scale_factor()).round());
        let name = world.get::<Name>(entity).map(|n| n.as_str().to_owned());
        // A blinking node is drawn or not by the wall clock, in a release as much as in a development build.
        if name.as_deref().is_some_and(|n| BLINKING.contains(&n)) {
            out.push(format!("{depth} {name:?} (blinking)"));
            return;
        }
        out.push(format!("{depth} {node:?} {text:?} {size:?} {name:?}"));
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                walk(world, child, depth + 1, out);
            }
        }
    }
    let world = app.world_mut();
    let roots: Vec<Entity> = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>().iter(world).collect();
    let mut per_root: Vec<Vec<String>> = roots
        .into_iter()
        .map(|root| {
            let mut lines = Vec::new();
            walk(world, root, 0, &mut lines);
            lines
        })
        .collect();
    per_root.sort();
    per_root.concat()
}

fn drawn(name: &str, development_mode: bool) -> (Vec<String>, String) {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    bevy_dark_factory::harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    let status = &app.world().resource::<bevy_dark_factory::editor::EditorState>().status;
    let said = format!("note {:?}, problems {:?}", status.note_text(), status.problem_text());
    (tree(&mut app), said)
}

#[test]
fn a_development_build_draws_the_same_nodes_as_a_release() {
    // **One fixture name for both**: the project's name is drawn on screen, and a longer one makes a wider node.
    let (release, release_said) = drawn("same_nodes", false);
    let (development, development_said) = drawn("same_nodes", true);
    assert!(release.len() > 50, "the editor drew a tree ({} nodes)", release.len());
    assert_eq!(development.len(), release.len(), "a development build draws the same number of nodes");
    if let Some(at) = release.iter().zip(&development).position(|(r, d)| r != d) {
        let (r, d) = (&release[at], &development[at]);
        let from = r.chars().zip(d.chars()).position(|(a, b)| a != b).unwrap_or(0).saturating_sub(60);
        let window = |s: &str| s.chars().skip(from).take(240).collect::<String>();
        let tail = |s: &str| s.chars().rev().take(140).collect::<Vec<_>>().into_iter().rev().collect::<String>();
        panic!(
            "node {at} differs, from character {from}:\nrelease:     {} … {}\ndevelopment: {} … {}\nstatus, release: {release_said}\nstatus, development: {development_said}",
            window(r),
            tail(r),
            window(d),
            tail(d)
        );
    }
}
