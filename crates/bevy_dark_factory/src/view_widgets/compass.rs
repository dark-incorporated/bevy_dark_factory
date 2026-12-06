//! **The navigation gizmo's host widgets** (`docs/design/hot-chrome.md` C5, HC-28, #795).
//!
//! The gizmo is the circle in the viewport's bottom-left corner (`src/views/compass.yaml`). What a view cannot say is where each arm and dot
//! stands: they are placed by projecting a world axis through the camera's rig, every frame the rig turns (`compass::follow_the_camera`), so
//! their geometry is the system's and not a layout's. `compass_arm` and `compass_dot` are the two leaves that system moves, each named by the
//! axis it draws, and [`mount`] is the circle they turn inside, which a view's `ViewRoot` stands on (as a menu's mount does).

use bevy::prelude::*;
use bevy_gooey::ViewRegistry;
use serde::Deserialize;

use super::HostReason;
use crate::compass::{ARM, AXES, CompassArm, CompassDot, DOT, REACH, SIZE};

/// Why this file's widgets are written in Rust (C4): a gizmo's arms stand where a camera's basis projects them, not where a layout puts them.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// Which world axis an arm or a dot draws.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// The axis's index into [`AXES`], which the update system reads through [`CompassArm`] and [`CompassDot`].
    fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    /// The axis's conventional colour (X red, Y green, Z blue).
    fn colour(self) -> Color {
        AXES[self.index()].1
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AxisProps {
    axis: Axis,
}

/// **The circle the arms turn inside** — the "circle" of the request, and what makes a rotating cluster read as one object rather than three
/// drifting dots: a box `SIZE` square in the viewport's bottom-left corner, a step of padding in from both edges, translucent over the art.
/// `placed` is `Pickable::IGNORE`, so a readout that would eat clicks does not steal the corner of the map underneath it.
///
/// **Over the art, and counted against it** (NS-25, #727): the gizmo stands in the viewport's corner, so `rects.art_share_net` subtracts it.
pub fn mount() -> impl Bundle {
    (
        bevy_gooey::placed(UiRect { left: Val::Px(crate::chrome::space(crate::chrome::STEP_PAD)), bottom: Val::Px(crate::chrome::space(crate::chrome::STEP_PAD)), ..UiRect::all(Val::Auto) }),
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(SIZE)), height: Some(bevy_gooey::Extent::Px(SIZE)), ..default() },
        bevy_gooey::Shape { radius: Some(bevy_gooey::Radius::Full), ..default() },
        BackgroundColor(crate::chrome::ink().panel_bg.with_alpha(0.72)),
        GlobalZIndex(crate::style::metrics().z.compass),
        crate::chrome::Floats,
    )
}

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    // **An arm**: the line from the centre outward, placed by `follow_the_camera` every time the rig turns, so its geometry is the system's.
    r.widget("compass_arm", |e, p: &AxisProps, _| {
        e.insert((
            bevy_gooey::placed(UiRect::all(Val::Auto)),
            bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(REACH)), height: Some(bevy_gooey::Extent::Px(ARM)), ..default() },
            bevy_gooey::HostGeometry,
            BackgroundColor(p.axis.colour()),
            CompassArm(p.axis.index()),
        ));
    });
    // **A dot**: round, with its letter at the middle, at the end of its arm. The letter is the node's word.
    r.text_widget("compass_dot", |e, p: &AxisProps, ctx| {
        let letter = ctx.text().to_owned();
        e.insert((
            bevy_gooey::placed(UiRect::all(Val::Auto)),
            bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(DOT)), height: Some(bevy_gooey::Extent::Px(DOT)), ..default() },
            bevy_gooey::HostGeometry,
            bevy_gooey::RowLayout { align: Some(AlignItems::Center), justify: Some(JustifyContent::Center), ..default() },
            bevy_gooey::Shape { radius: Some(bevy_gooey::Radius::Full), ..default() },
            BackgroundColor(p.axis.colour()),
            // **Above every arm, said rather than implied.** Sibling spawn order already puts the dots second, and it was not enough: at some yaws an
            // arm still drew across its own label (reported from the keyboard, 2026-08-15: *"one of the lines... actually sits over the letter."*).
            ZIndex(1),
            CompassDot(p.axis.index()),
        ));
        e.with_children(|dot| {
            dot.spawn((
                Text::new(letter),
                // This letter sits ON the axis dot, so it is read against the axis colours and never against a panel; an ink picked to contrast with
                // `PANEL_BG` would be the wrong contrast here.
                // CHROME-OK: read against the axis dot, not against a panel.
                TextColor(Color::srgb(0.10, 0.10, 0.10)),
                crate::chrome::typed(crate::chrome::text::HINT),
                Pickable::IGNORE,
            ));
        });
    });
}
