//! **The rig bench's host widget and marks** (`docs/design/hot-chrome.md` C5, HC-26, #793).
//!
//! The bench's two panels are views (`src/views/anim_rig.yaml`, `src/views/anim_detail.yaml`). What a view cannot say is the plots: a plot is an
//! image the editor repaints each time a measurement lands (`anim_plots::render_plots`), and a view carries words and numbers, never a
//! `Handle<Image>`. So `anim_detail_plot` is the one host widget of the inspector: a leaf for the top-down trace, and a wrapper of two pictures for
//! a phase plot, whose box reads the pointer (`RelativeCursorPosition` and `Hovered`, which `image_box` does not take) for the hover readout.
//!
//! The three marks are the furniture the project page's lines already wear, named for this area, so a view's own words keep their ink and their
//! margin from the sheet.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy_gooey::ViewRegistry;
use serde::Deserialize;

use super::{HostReason, project_page};
use crate::anim_plots::{BenchPlots, PhasePlotNode, SHOW_PLOT_H, SHOW_TRACE_H, show_w};
use crate::anim_tab::{RigBench, RigBenchOpen};
use crate::words::Words;

/// Why this file's widget is written in Rust (C4): a plot is a texture, and its box reads the pointer.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **Which plot** a `anim_detail_plot` node draws.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PlotKind {
    /// The foot height over the phase.
    Height,
    /// The foot speed over the phase.
    Speed,
    /// The root's drift over the phase.
    Drift,
    /// The top-down trace of the root's travel: spatial, so it takes no phase cursor.
    Trace,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlotProps {
    kind: PlotKind,
}

/// **Draw one plot into `id`**: the stable image the bench repaints, and for a phase plot the shared hover overlay over it.
fn draw_the_plot(world: &mut World, id: Entity, kind: PlotKind) {
    let Some(plots) = world.get_resource::<BenchPlots>() else {
        warn!("a plot was asked for before the bench made its images: it is not drawn");
        return;
    };
    let (image, hover) = match kind {
        PlotKind::Height => (plots.height.clone(), Some(plots.hover.clone())),
        PlotKind::Speed => (plots.speed.clone(), Some(plots.hover.clone())),
        PlotKind::Drift => (plots.drift.clone(), Some(plots.hover.clone())),
        PlotKind::Trace => (plots.trace.clone(), None),
    };
    let Ok(mut node) = world.get_entity_mut(id) else { return };
    match hover {
        // **The plot and its hover readout, in an `overlay`**: gooey's stacked box, which puts every later child over its first. The overlay is the
        // cursor's surface, because `image_box` takes no pointer.
        Some(hover) => {
            let size = Vec2::new(show_w(), SHOW_PLOT_H);
            node.insert((bevy_gooey::overlay(), RelativeCursorPosition::default(), Hovered::default(), PhasePlotNode)).with_children(|plot| {
                plot.spawn(bevy_gooey::image_box(image, size));
                plot.spawn(bevy_gooey::image_box(hover, size));
            });
        }
        None => {
            node.insert(bevy_gooey::image_box(image, Vec2::new(show_w(), SHOW_TRACE_H)));
        }
    }
}

/// **The rig column starts put away** (#522): `RigBench`'s hook, which also gives the column the room the panel leaves it and says in its
/// tooltip what shows it.
pub(crate) fn start_put_away(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let tip = world.get_resource::<Words>().map(tooltip_words);
    let mut commands = world.commands();
    let mut column = commands.entity(entity);
    column.insert((bevy_gooey::TextFlow { grow: Some(1.0), ..default() }, bevy_gooey::ShownFollow::closed()));
    if let Some(tip) = tip {
        column.insert(bevy_gooey::Tooltip::new(tip));
    }
}

/// What the rig column's tooltip says: the live word and the live binding.
fn tooltip_words(words: &Words) -> String {
    words.format(crate::anim_view::BENCH_TOOLTIP, &[("chord", &crate::keys::chord(crate::keys::Action::ToggleRigs))])
}

/// **A list drawn again comes back as it stood**: the rig column of a view built (or rebuilt, when its file changes) is shown when the
/// person had shown it, and its tooltip follows the words.
pub(crate) fn dress_the_bench(shown: Res<RigBenchOpen>, words: Res<Words>, mut benches: Query<(&mut Node, &mut bevy_gooey::Tooltip, Ref<RigBench>)>) {
    for (mut node, mut tip, mark) in &mut benches {
        if mark.is_added() {
            let want = if shown.0 { Display::Flex } else { Display::None };
            if node.display != want {
                node.display = want;
            }
        }
        if mark.is_added() || words.is_changed() {
            *tip = bevy_gooey::Tooltip::new(tooltip_words(&words));
        }
    }
}

/// **A panel of the Animation workspace**: `tiles::apply_mode` shows and hides the workspace's panels by `AnimRoot`.
#[derive(Component, Default)]
#[component(on_add = join_the_workspace)]
pub struct BenchPanel;

fn join_the_workspace(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::tiles::AnimRoot);
}

/// **Register this file's widget and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<BenchPanel>("anim_root").mark::<project_page::SizedLine>("anim_sized").mark::<project_page::WrapsAtAWord>("anim_wraps").mark::<project_page::NoPick>("anim_no_pick");
    r.widget("anim_detail_plot", |e, p: &PlotProps, _| {
        let (id, kind) = (e.id(), p.kind);
        e.commands().queue(move |world: &mut World| draw_the_plot(world, id, kind));
    });
}
