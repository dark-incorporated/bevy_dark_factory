//! SCRATCH (hcmap): dump the Map inspector panel tree, for before/after comparison. Not committed.
use crate::fixtures;
use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy_dark_factory::editor::MapControlsPane;
use bevy_dark_factory::harness;

fn dump(world: &World, e: Entity, depth: usize, out: &mut String) {
    let mut names: Vec<String> = world
        .inspect_entity(e)
        .map(|it| it.map(|c| c.name().to_string()).collect())
        .unwrap_or_default();
    names.retain(|n| !n.contains("ViewNodeOrigin") && !n.contains("ViewCalls") && !n.contains("ViewInstance") && !n.contains("ChildOf") && !n.contains("Children"));
    names.sort();
    let text = world.get::<Text>(e).map(|t| t.0.clone());
    let size = world.get::<ComputedNode>(e).map(|c| (c.size().x.round(), c.size().y.round()));
    out.push_str(&format!("{}{:?} text={:?} size={:?}\n{}  [{}]\n", "  ".repeat(depth), e.index(), text, size, "  ".repeat(depth), names.join(",")));
    if let Some(kids) = world.get::<Children>(e) {
        for k in kids.iter() {
            dump(world, k, depth + 1, out);
        }
    }
}

#[test]
fn dump_the_map_panel() {
    let root = fixtures::Fixture::new("hcmap_dump").descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..30 {
        app.update();
    }
    let world = app.world_mut();
    let pane = world.query_filtered::<Entity, With<MapControlsPane>>().single(world).expect("pane");
    let mut top = pane;
    while let Some(parent) = world.get::<ChildOf>(top).map(|c| c.parent()) {
        if world.get::<bevy_dark_factory::tiles::MapRoot>(top).is_some() {
            break;
        }
        top = parent;
    }
    let mut out = String::new();
    dump(world, top, 0, &mut out);
    std::fs::write(std::env::var("HCMAP_DUMP").unwrap_or("/tmp/fleet/hcmap-dump.txt".into()), out).unwrap();
}
