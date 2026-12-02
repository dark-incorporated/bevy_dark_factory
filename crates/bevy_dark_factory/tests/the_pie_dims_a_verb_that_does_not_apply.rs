//! **The pie draws a verb that does not apply as disabled, not like its neighbours** (UX-45, #767; `bevy_gooey#132`).
//!
//! A placement has no scale, so the pie's Scale slice is marked `InteractionDisabled` by the editor. `bevy_gooey`'s
//! radial skin read that mark only on the whole radial, so the refused slice was filled and inked like the verbs that
//! do apply and a person could not tell it was refused until it did nothing. The fix is in gooey (`bevy_gooey#133`);
//! this is the editor's own proof that the pin it stands on has it: the refused slice rests on the skin's `surface`
//! with the skin's `text_muted` for its label, and a slice that applies has neither.

use std::time::Duration;

use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::InteractionDisabled;
use bevy::window::PrimaryWindow;
use bevy_dark_factory::harness;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::view::MainCamera;
use bevy_gooey::{GooeySkin, MotionSettings, RadialSlot};

use crate::fixtures;

/// One frame of the editor's own clock, milliseconds.
const FRAME_MS: u64 = 50;
/// **How long a held right button waits before the pie is drawn**, milliseconds.
const PIE_DELAY_MS: u64 = 250;
/// Frames the pie is let to settle after it opens, so every colour has landed.
const SETTLE_FRAMES: u64 = 6;
/// The word of the one verb that does not apply to a placement.
const REFUSED_VERB: &str = "Scale";
/// Where the pressed piece stands on the map, metres.
const PIECE_AT_M: (f32, f32) = (3.0, 0.0);

#[derive(Resource, Default)]
struct Script {
    press_at: Option<Vec2>,
}

/// Holds the right button down at the scripted point: the whole person this test needs.
fn drive(mut script: ResMut<Script>, mut mouse: ResMut<ButtonInput<MouseButton>>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let Some(at) = script.press_at.take() else {
        return;
    };
    if let Ok(mut window) = windows.single_mut() {
        window.set_cursor_position(Some(at));
    }
    mouse.press(MouseButton::Right);
}

fn pixel_over(app: &mut App, at: (f32, f32)) -> Vec2 {
    let origin = app.world().resource::<OpenMap>().map.origin;
    let world = Vec3::new(origin.0 + at.0, 0.0, origin.2 + at.1);
    let mut cameras = app.world_mut().query_filtered::<(&Camera, &GlobalTransform), With<MainCamera>>();
    let (camera, transform) = cameras.single(app.world()).expect("the editor has one main camera");
    camera.world_to_viewport(transform, world).unwrap_or_else(|e| panic!("the spot is not on screen: {e:?}"))
}

/// An editor with its colours landing at once (motion off) and a pie open over a piece.
fn editor_with_the_pie_open(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .place("site/wall", PIECE_AT_M)
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    app.insert_resource(MotionSettings::off());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(FRAME_MS)));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    for _ in 0..8 {
        app.update();
    }
    let over_piece = pixel_over(&mut app, PIECE_AT_M);
    app.world_mut().resource_mut::<Script>().press_at = Some(over_piece);
    for _ in 0..PIE_DELAY_MS / FRAME_MS + SETTLE_FRAMES {
        app.update();
    }
    app
}

/// One open slice as a person sees it: its words, whether it is refused, its fill and its label's ink.
struct Seen {
    label: String,
    disabled: bool,
    fill: Color,
    ink: Color,
}

fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                found.push(child);
                stack.push(child);
            }
        }
    }
    found
}

fn seen(app: &mut App) -> Vec<Seen> {
    let world = app.world_mut();
    let slots: Vec<(Entity, String, bool)> = world
        .query::<(Entity, &RadialSlot, Has<InteractionDisabled>)>()
        .iter(world)
        .map(|(entity, slot, disabled)| (entity, slot.label().to_owned(), disabled))
        .collect();
    slots
        .into_iter()
        .map(|(entity, label, disabled)| {
            let fill = world.get::<BackgroundColor>(entity).expect("a slice has a fill").0;
            let ink = descendants(world, entity)
                .into_iter()
                .find_map(|e| world.get::<TextColor>(e).map(|c| c.0))
                .expect("a slice has a label");
            Seen { label, disabled, fill, ink }
        })
        .collect()
}

#[test]
fn the_scale_slice_is_drawn_disabled_and_the_slices_that_apply_are_not() {
    let mut app = editor_with_the_pie_open("pie_dims");
    let skin = app.world().resource::<GooeySkin>().clone();
    let slices = seen(&mut app);
    assert_eq!(slices.len(), 8, "the pie is open: {:?}", slices.iter().map(|s| &s.label).collect::<Vec<_>>());

    let refused: Vec<&Seen> = slices.iter().filter(|s| s.disabled).collect();
    assert_eq!(refused.len(), 1, "one verb does not apply to a placement: {:?}", refused.iter().map(|s| &s.label).collect::<Vec<_>>());
    let scale = refused[0];
    assert_eq!(scale.label, REFUSED_VERB);
    assert_eq!(scale.fill, skin.surface, "the refused slice rests on the skin's dim surface: fill {:?}", scale.fill);
    assert_eq!(scale.ink, skin.text_muted, "the refused slice's label is the skin's muted ink: ink {:?}", scale.ink);

    for slice in slices.iter().filter(|s| !s.disabled) {
        assert_ne!(slice.fill, skin.surface, "{} applies, so it is not drawn as the refused one: fill {:?}", slice.label, slice.fill);
        assert_ne!(slice.ink, skin.text_muted, "{} applies, so its label is not muted: ink {:?}", slice.label, slice.ink);
    }
}
