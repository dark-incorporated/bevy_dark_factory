//! **The floor never panics on a control that is gone before the frame ends, and it is on the control the
//! first time the layout sees it** (#731).
//!
//! The system used to write the floor through `Commands`, and a command for an entity another system despawned
//! in the same frame panicked bevy's default error handler (`Encountered an error in command
//! insert<bevy_gooey::box_model::Sizing>`, from `an_agent_writes_a_levels_style…`). It now writes
//! `Node.min_height` directly in `PostUpdate`, before the layout, so there is no command to outlive its entity
//! and the height is on the node taffy first reads.
//!
//! **What this proves.** A chip spawned and despawned in the same frame runs the frame and leaves no panic; a
//! chip spawned alone is laid at the floor on the very first frame its layout runs, with no one-pixel jump on
//! the second.

use bevy::prelude::*;
use bevy::ui::ComputedNode;
use bevy_dark_factory::chrome;

use crate::fixtures;

/// **A chip spawned and despawned in one frame runs without a panic** — the entity the floor would have
/// written to is gone before the write, and no command panics on it.
#[test]
fn a_control_despawned_before_the_floor_writes_panics_on_nothing() {
    let root = fixtures::Fixture::new(&format!("floor_despawn_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    // A control that exists for exactly one frame: spawned before `app.update()`, despawned in that same
    // frame by a system, so the floor (scheduled later in `PostUpdate`) meets a gone entity.
    let (ink, rest, edge) = (chrome::ink().text, chrome::ink().row_bg, chrome::ink().accent);
    let holder = app.world_mut().spawn(Node::default()).id();
    let mut chip = Entity::PLACEHOLDER;
    app.world_mut().commands().entity(holder).with_children(|p| {
        chip = chrome::chip(p, (), "gone", chrome::text::BODY, ink, rest, edge).id();
    });
    // Despawn it before the frame's `PostUpdate` floor runs, from `PreUpdate` — the earliest a same-frame
    // despawner can act on a command-spawned chip.
    #[derive(Resource)]
    struct Target(Entity);
    app.insert_resource(Target(chip));
    app.add_systems(PreUpdate, despawn_the_target);
    // A frame that must not panic. If the floor still wrote through `Commands` for a gone entity, this fails.
    app.update();
    app.update();
    assert!(app.world().get_entity(chip).is_err(), "the chip is gone, so the frame ran after its despawn");

    fn despawn_the_target(mut commands: Commands, target: Res<Target>) {
        commands.entity(target.0).despawn();
    }
}

/// **A chip is laid at the floor on the first frame its layout runs**, with no jump on the next.
#[test]
fn a_chip_is_at_the_floor_the_first_frame_it_is_drawn() {
    let root = fixtures::Fixture::new(&format!("floor_first_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    let (ink, rest, edge) = (chrome::ink().text, chrome::ink().row_bg, chrome::ink().accent);
    let holder = app.world_mut().spawn(Node::default()).id();
    let mut chip = Entity::PLACEHOLDER;
    app.world_mut().commands().entity(holder).with_children(|p| {
        chip = chrome::chip(p, (), "drawn", chrome::text::BODY, ink, rest, edge).id();
    });
    // The frames until the chip has a laid height, and every one of them from the first must be the floor.
    let floor = bevy_dark_factory::style::target_px();
    let mut heights: Vec<f32> = Vec::new();
    for _ in 0..4 {
        app.update();
        let Some(node) = app.world().get::<ComputedNode>(chip) else { continue };
        let height = node.size().y * node.inverse_scale_factor();
        if height > 0.0 {
            heights.push(height);
        }
    }
    assert!(!heights.is_empty(), "the chip was never laid out, so this checks nothing");
    for height in &heights {
        assert!(
            *height >= floor - 0.05,
            "a chip reads {height} px on a frame it is drawn, under the {floor} px floor: the height moved after it appeared ({heights:?})"
        );
    }
}
