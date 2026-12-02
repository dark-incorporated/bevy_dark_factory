//! **A chip is never shorter than the skin's target floor, at any text size** (#731).
//!
//! `every_target_is_big_enough_or_spaced` (#726) measured the status band's chips at 23 logical px, one under
//! WCAG 2.2 SC 2.5.8's 24 px floor (`0bc2230aa56987d4f2ad05e2786068a2`), and the owner ruled on 2026-12-01 that
//! the skin's control height becomes 24 px rather than the rows staying allow-listed. This is that ruling as a
//! test: the band's chips are laid at the floor or over it at the size the editor is designed at **and** at the
//! largest text the settings allow.
//!
//! **Text size 3.0 is the hard case** and the reason this is not one assertion: `chrome::chip` used to hand the
//! chip `min_height: Auto`, so the chip's height was its own words' line, and the band's prose wrapped to
//! fourteen lines at size 3.0 and pushed a button out of the window. A chip that keeps the floor while its
//! neighbours wrap is the thing being checked here.

use std::collections::BTreeMap;
use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy_dark_factory::harness;

use crate::every_target_is_big_enough_or_spaced::TARGET_PX;
use crate::fixtures;

/// The window the band is measured in: the audit's wide one.
const WIDE: (u32, u32) = (1600, 1000);

/// **How long the drawing must stand still before the chips are measured**, and the most it waits: the project
/// index's first listing sets the pace on a loaded host.
const SETTLE_QUIET: std::time::Duration = std::time::Duration::from_millis(400);
const SETTLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
/// The pause between looks, so the frame runs and the index sweeps between them.
const SETTLE_PAUSE: std::time::Duration = std::time::Duration::from_millis(16);

/// **How far under the floor a laid height may read and still be the floor**, logical px: a node's height and
/// its parent's are two roundings of one number at the window's scale, so a 24 px ask lays out at 24 ± a hair.
const FLOOR_SLACK_PX: f32 = 0.05;

/// **How deep the words are searched for**, nodes. A chip's label is one or two nodes down; the bound keeps a
/// malformed tree from hanging the suite.
const SUBTREE_BUDGET: usize = 64;

/// The text sizes the band is measured at: as designed, and the largest the settings allow
/// (`settings::SCALE_RANGE`).
const SIZES: [f32; 2] = [1.0, 3.0];

/// One chip the band drew: the words on it, and the height it was laid at in logical px.
struct Laid {
    words: String,
    height: f32,
}

/// A project opened at [`WIDE`] with the interface as designed and the type at `scale`.
fn editor(tag: &str, scale: f32) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or(&root)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&user, format!("version: 1\ntext_scale: {scale}\n")).unwrap_or_else(|e| panic!("{e}"));
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(user));
    harness::resize_surface(&mut app, WIDE.0, WIDE.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app
}

/// **The first text drawn anywhere under `at`**, depth first in child order, or empty when nothing is written
/// there — the audit's own rule, so a chip and its label are named the same way in both tests.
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

/// **Every chip the status band draws**, in the order it stands, with the height it was laid at.
///
/// A chip is what `chrome::chip` spawns: a node carrying [`bevy_dark_factory::chrome::RowRest`] and gooey's
/// `Role::Chip`. Only the band's own are read — `frame.status` and what hangs under it — because that is the
/// row the issue measured and the row text size 3.0 breaks.
fn the_bands_chips(app: &mut App) -> Vec<Laid> {
    let world = app.world_mut();
    let band = world.resource::<bevy_dark_factory::chrome::Frame>().status;
    let parent_of: BTreeMap<Entity, Entity> = world.query::<(Entity, &ChildOf)>().iter(world).map(|(c, p)| (c, p.parent())).collect();
    let chips: Vec<Entity> = world
        .query_filtered::<(Entity, &bevy_gooey::Role), With<bevy_dark_factory::chrome::RowRest>>()
        .iter(world)
        .filter(|(_, role)| **role == bevy_gooey::Role::Chip)
        .map(|(e, _)| e)
        .filter(|e| {
            // The band or anything under it: a chip of a panel over the band is not the band's.
            let mut cur = *e;
            for _ in 0..64 {
                if cur == band {
                    return true;
                }
                match parent_of.get(&cur) {
                    Some(parent) => cur = *parent,
                    None => return false,
                }
            }
            false
        })
        .collect();
    let mut children_of: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
    let mut texts: BTreeMap<Entity, String> = BTreeMap::new();
    let mut q = world.query::<(Entity, Option<&Children>, Option<&Text>)>();
    for (e, kids, text) in q.iter(world) {
        if let Some(kids) = kids {
            children_of.insert(e, kids.iter().collect());
        }
        if let Some(text) = text {
            texts.insert(e, text.0.clone());
        }
    }
    chips
        .into_iter()
        .filter_map(|e| {
            let node = *world.get::<ComputedNode>(e)?;
            let size = node.size() * node.inverse_scale_factor();
            (size.y > 0.0).then(|| Laid { words: subtree_text(e, &children_of, &texts), height: size.y })
        })
        .collect()
}

/// **Wait until the drawing stops changing**, the audit's own settle: a workspace's panels are filled from the
/// project index, which arrives later on a loaded host.
fn settle(app: &mut App) {
    let started = std::time::Instant::now();
    let mut last = String::new();
    let mut quiet_since = std::time::Instant::now();
    loop {
        app.update();
        let now = the_bands_chips(app)
            .iter()
            .map(|c| format!("{}:{}", c.words, c.height))
            .collect::<Vec<_>>()
            .join("|");
        if now != last || now.is_empty() {
            last = now;
            quiet_since = std::time::Instant::now();
        } else if quiet_since.elapsed() >= SETTLE_QUIET {
            return;
        }
        if started.elapsed() >= SETTLE_LIMIT {
            return;
        }
        std::thread::sleep(SETTLE_PAUSE);
    }
}

/// **Every chip in the status band is at least the target floor tall, at text size 1.0 and at 3.0.**
#[test]
fn a_chip_is_never_shorter_than_the_target_floor() {
    let mut short: Vec<String> = Vec::new();
    for scale in SIZES {
        let mut app = editor("chip_floor", scale);
        let chips = the_bands_chips(&mut app);
        assert!(!chips.is_empty(), "the status band drew no chip at text size {scale}, so this rule checks nothing");
        for chip in &chips {
            if chip.height < TARGET_PX - FLOOR_SLACK_PX {
                short.push(format!("`{}` is {} px tall at text size {scale}", chip.words, chip.height));
            }
        }
        drop(app);
    }
    assert!(
        short.is_empty(),
        "**{} chip(s) in the status band are under the {TARGET_PX} px target floor** (WCAG 2.2 SC 2.5.8, P11):\n  {}",
        short.len(),
        short.join("\n  ")
    );
}
