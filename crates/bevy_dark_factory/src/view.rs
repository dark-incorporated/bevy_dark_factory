//! **The camera and the ground** — an isometric rig over an infinite grid.
//!
//! Same shape as the game's `camera.rs`, because an author who has been driving the game should not
//! have to learn a second set of keys: **WASD** pans along the screen axes, the **wheel** zooms,
//! **Q/E** rotate the view in quarter detents. Orthographic, so a piece reads the way it will in the
//! game rather than at whatever perspective the editor happened to pick.
//!
//! # The grid is Bevy's, not ours
//!
//! **The ground is the map's, not a dev tool's.** This used `bevy::dev_tools::infinite_grid`, whose
//! own settings block promised *"one metre between minor lines, so the grid IS the snap"* — and
//! `blueprint_model::grid::SNAP` is 0.5, so every square was two cells. It also drew forever, which made
//! the ground outside `Map::bounds` look exactly as buildable as the ground inside it. Both are now
//! `editor::draw_map_grid`, bounded by the map and spaced by the constant that defines a cell.
//!
//! # One camera, and it carries a marker
//!
//! `MainCamera` exists here for the same reason it exists in the game, and the reason is worth
//! restating because it cost a day there: `Single<.., With<Camera3d>>` **silently skips its system**
//! when a second 3D camera appears, so a thumbnail booth or a gizmo overlay can kill nine unrelated
//! systems with no error anywhere. Filter positively on the marker, never on `Camera3d` alone.

// The camera's quarter turn is `ops::camera`'s now; the detent tests below still measure against a full turn.
#[cfg(test)]
use std::f32::consts::TAU;

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine, MouseScrollUnit};
use bevy::prelude::*;

use crate::keys::{self, Action};
use bevy::camera::ScalingMode;

/// The editor's one 3D camera. See the module note.
#[derive(Component)]
pub struct MainCamera;

/// The editor's own key light, the one `setup` spawns. A project that dresses the camera with
/// `bevy_elements` has a sun and a moon, so this light steps aside (`environment::key_light_follows_dressing`).
#[derive(Component)]
pub struct EditorKeyLight;

/// Where the camera sits relative to what it is looking at, before yaw. The game's own iso offset.
const ISO_OFFSET: Vec3 = Vec3::new(12.0, 12.0, 12.0);

/// `ISO_OFFSET`'s elevation above the ground plane: `atan(12 / hypot(12, 12)) = atan(1/sqrt 2)`.
/// The default for [`Rig::elevation`], so the map view is bit-close to what it always was.
pub const ISO_ELEVATION: f32 = 0.615_479_7;

/// [`ISO_OFFSET`]'s length — the camera's distance from its focus. Constant across elevation:
/// an orthographic camera's image does not depend on distance, only on direction and the
/// viewport height, so one length serves every preset.
pub(crate) const ISO_DISTANCE: f32 = 20.784_609; // |(12, 12, 12)| = 12 * sqrt 3

/// Quarter turns, so the grid stays square to the screen at every detent.
pub(crate) const ROTATION_STEPS: u32 = 4;

/// **The Map camera's tunables now** (`view:` in a settings file, [`crate::settings::ViewSettings`]), by value.
///
/// - **`zoom_min_m`, the closest the rig goes**, 0.25 m by default. It was 4.0 — the same as `tiles::TILE_VIEW_HEIGHT` —
///   which made the floor of the wheel equal to the whole framing of the mesh stage: a 12 cm mug could not be zoomed in
///   on by any means. `tiles::stage_camera` clamps its computed framing to the same limit; a stage that framed closer
///   than the wheel allows would spring back on the first scroll.
/// - **`zoom_max_m`, the furthest out it goes**, 80 m. The Compose sheet has to know it: a gallery that needs more than
///   this to be seen whole is cropped, and cropped silently reads as complete.
/// - **`zoom_step`, viewport height per wheel line as a RATIO**, 1.2: one detent of a notched mouse wheel. It was an
///   absolute 2.0 m, a two-position switch below 2.25 m. A ratio is the same gesture at every scale — 1.2 puts about
///   thirty-two detents across the whole default range, wherever in it the author is standing.
/// - **`pan_speed`, viewport heights a second a held pan key crosses**, not metres a second: 16 m/s over the 18 m map
///   view it was tuned at, so the Map tab is unchanged to the metre and every closer framing scales with what is on
///   screen. An absolute 16 m/s at the 0.25 m floor moved the subject off the screen in one frame.
///
/// A process-wide value, published by `settings::sync_settings` whenever the settings change, because the rig's maths
/// runs in pure functions (`frame_box`, `max_zoom`, the Compose sheet's framing) that no system parameter reaches —
/// the reason [`crate::chrome::ink`] is one too.
pub fn tunables() -> crate::settings::ViewSettings {
    // A poisoned lock still holds a whole value: it is only ever replaced, never edited in place.
    *LIVE_TUNABLES.read().unwrap_or_else(std::sync::PoisonError::into_inner)
}

static LIVE_TUNABLES: std::sync::LazyLock<std::sync::RwLock<crate::settings::ViewSettings>> =
    std::sync::LazyLock::new(|| std::sync::RwLock::new(crate::settings::ViewSettings::default()));

/// Replaces the running tunables. Only `settings::sync_settings` calls it.
pub(crate) fn publish_tunables(next: crate::settings::ViewSettings) {
    let mut held = LIVE_TUNABLES.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    if *held != next {
        *held = next;
    }
}

/// **A wheel notch and a trackpad swipe are not the same number, and the wheel is the one this
/// editor was tuned for.**
///
/// `AccumulatedMouseScroll` carries a [`MouseScrollUnit`] as well as a delta, and on macOS winit
/// reports a notched wheel as `Line` and a trackpad — anything with precise deltas — as `Pixel`.
/// That *is* the device check: the platform already knows, so nothing here has to guess from the
/// shape of the numbers.
///
/// Multiplying a pixel delta by the zoom step treated every pixel as a detent. A gentle two-finger
/// swipe accumulates on the order of thirty pixels in a frame, so one frame asked for thirty detents
/// — the whole default zoom range, which is about thirty-two, in a flick. Reported from
/// the keyboard: *"way too sensitive for a touchpad."*
///
/// [`MouseScrollPixelsPerLine`] is the engine's own answer to how many pixels make a line (a
/// resource since Bevy 0.20; it was the constant `MouseScrollUnit::SCROLL_UNIT_CONVERSION_FACTOR`),
/// so the conversion is Bevy's number rather than one invented here — and both devices end up asking
/// for the same zoom per unit of intent. `src/camera.rs` does the same, for the same reason; the two
/// are kept in step by hand, like the pan speed.
fn wheel_lines(scroll: &AccumulatedMouseScroll, per_line: MouseScrollPixelsPerLine) -> f32 {
    match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / per_line,
    }
}

/// **Is a turn of the wheel the map's?** — only when the pointer is where the map is drawn.
///
/// `viewport` is the rect the map camera renders into ([`Camera::logical_viewport_rect`], the frame's
/// hole), and `pointer` is in the same surface pixels ([`Pointer`]). A wheel anywhere else belongs to what
/// is there: the terminal's scrollback, a menu, the status band. [`OverUi`] cannot say so for those, because
/// it only knows the nodes that carry `Hovered`, and the terminal pane, the menu bar and the status band are
/// not among them — measured on the installed 0.5.0: a wheel over the terminal, its bar, the status band and
/// the menu bar each zoomed the map, while one over the inspector did not (feedback-1794147411369).
///
/// **No pointer, or no viewport yet, is not a refusal.** There is nothing to say the wheel is somewhere
/// else, so it stays the map's, which is what an injected wheel with no cursor has always done and what a
/// frame before the first layout must not break: [`over_ui`] answers the same way for a missing cursor.
fn wheel_is_the_maps(pointer: Option<Vec2>, viewport: Option<Rect>) -> bool {
    match (pointer, viewport) {
        (Some(at), Some(rect)) => rect.contains(at),
        _ => true,
    }
}

/// **The wheel belongs to the terminal pane where the pane stands, even where the pane overlaps the hole** (#492).
///
/// The pane is docked across the bottom, and the hole the map is drawn through reaches down past the pane's top edge: measured in
/// the editor's own window, the viewport is `(394, 153)-(1038, 517)` and the pane, at the quarter, is `(0, 430.8)-(1066.7, 574.2)`.
/// So a notch over the pane's `(533, 502)` is *inside the viewport rect* — and asking only [`wheel_is_the_maps`] zoomed the map from
/// under a person scrolling their shell, which is the very complaint the pane's own test was written for
/// (`capture_feedback_1794147411369`). The pane's rect is asked **beside** the viewport's, not instead of it, because the pane is
/// the thing drawn over that strip of the hole.
fn the_pane_has_the_wheel(pointer: Option<Vec2>, panes: impl IntoIterator<Item = Rect>) -> bool {
    let Some(at) = pointer else {
        // No pointer is no answer, and every other wheel question answers `true` for the map in that case.
        return false;
    };
    panes.into_iter().any(|pane| pane.contains(at))
}

/// **The four pans**: the key, the name an agent says, and which way it wishes the view to go in screen terms (`+x` is right and
/// `-y` is up the screen, away from the viewer, as [`pan_direction`] reads them). The key loop below and `ops::camera::camera_pan`
/// both read this one table, so a key and an agent's `directions` cannot disagree about what `forward` is.
pub(crate) const PANS: [(Action, &str, Vec2); 4] = [
    (Action::PanForward, "forward", Vec2::new(0.0, -1.0)),
    (Action::PanBack, "back", Vec2::new(0.0, 1.0)),
    (Action::PanLeft, "left", Vec2::new(-1.0, 0.0)),
    (Action::PanRight, "right", Vec2::new(1.0, 0.0)),
];

/// **The zoom a session opens at**, in metres of map the viewport's height shows: the Map view the pan speed was tuned at.
pub(crate) const DEFAULT_VIEW_HEIGHT: f32 = 18.0;

/// Where the camera is looking and how far out.
#[derive(Resource)]
pub struct Rig {
    pub focus: Vec3,
    /// Orthographic viewport height in metres — the zoom.
    pub height: f32,
    /// Current eased yaw, and the detent it is heading for.
    pub yaw: f32,
    pub goal_yaw: f32,
    /// Radians above the ground plane. [`ISO_ELEVATION`] everywhere but the anim bench's camera
    /// presets — judging foot contact needs a near-ground line of sight, and yaw alone cannot
    /// lower the eye.
    pub elevation: f32,
}

impl Default for Rig {
    fn default() -> Self {
        Rig {
            focus: Vec3::ZERO,
            height: DEFAULT_VIEW_HEIGHT,
            yaw: 0.0,
            goal_yaw: 0.0,
            elevation: ISO_ELEVATION,
        }
    }
}

impl Rig {
    /// Where the camera sits relative to its focus: `ISO_DISTANCE` out along the rig's yaw and
    /// elevation. At the default elevation this is exactly `RotY(yaw) * ISO_OFFSET`, which is
    /// what `offset_matches_the_iso_constant_at_default_elevation` pins.
    pub fn offset(&self) -> Vec3 {
        let horizontal = self.elevation.cos() * std::f32::consts::FRAC_1_SQRT_2;
        let before_yaw = Vec3::new(horizontal, self.elevation.sin(), horizontal) * ISO_DISTANCE;
        Quat::from_rotation_y(self.yaw) * before_yaw
    }

    /// **The camera as a value an operation can move** (E-002, #129 slice 31).
    pub(crate) fn cursor(&self) -> crate::ops_view::CameraCursor {
        crate::ops_view::CameraCursor {
            focus: self.focus.to_array(),
            yaw: self.yaw,
            goal_yaw: self.goal_yaw,
            height: self.height,
        }
    }

    /// **Whether the focus and the yaw it is heading for are where the cursor says**: the only two an operation moves, so
    /// they are the only two compared before a write (a write through a `ResMut` marks the rig changed).
    pub(crate) fn is_at(&self, cursor: &crate::ops_view::CameraCursor) -> bool {
        self.focus.to_array() == cursor.focus && self.goal_yaw == cursor.goal_yaw
    }

    /// **Put the camera where an operation answered**: the focus and the goal yaw. The eased yaw follows the goal by itself, and
    /// the zoom is the wheel's.
    pub(crate) fn set_cursor(&mut self, cursor: &crate::ops_view::CameraCursor) {
        self.focus = Vec3::from(cursor.focus);
        self.goal_yaw = cursor.goal_yaw;
    }
}

/// **A world direction as it appears on screen**, in UI coordinates — and how far it points toward
/// the viewer.
///
/// Returns `(on_screen, toward)`. `on_screen` is in **UI space, where y grows DOWN**, so it places a
/// node without a second sign convention — and it is deliberately **not normalised**: its length is
/// the foreshortening, so an axis leaning into the screen draws a shorter arm, which is most of what
/// makes a compass readable at a glance. `toward` is positive when the axis points at the camera,
/// which is what lets the arm going away be drawn dimmer instead of three arms all looking equally
/// near.
///
/// Derived from [`Rig::offset`] rather than from `ISO_OFFSET`, so it stays correct at the anim
/// bench's non-default elevations instead of only at the isometric one.
///
/// # It is not the inverse of `pan_direction`, and the difference is the tilt
///
/// [`pan_direction`] answers *"which way does the world move when I press this key"* and works
/// **in the ground plane** — it flattens the camera's forward before taking a basis, because a pan
/// must not fly. This answers *"where does this axis appear to point"* and keeps the tilt, because
/// that is what the eye sees. So the two agree exactly on the **horizontal** component and differ on
/// the vertical, which is not a drift between two answers but two different questions —
/// `a_world_axis_and_a_pan_key_agree_about_the_horizontal` pins the half that must match.
pub fn axis_on_screen(axis: Vec3, rig: &Rig) -> (Vec2, f32) {
    let tf = Transform::from_translation(rig.offset()).looking_at(Vec3::ZERO, Vec3::Y);
    // `looking_at` makes -Z the forward, so `back` points from the target toward the camera.
    let (right, up, back) = (*tf.right(), *tf.up(), *tf.back());
    (Vec2::new(axis.dot(right), -axis.dot(up)), axis.dot(back))
}

pub struct ViewPlugin;

impl Plugin for ViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rig>()
            // **The section plane a still may place** (#472): off until `blueprint/section_cut` names a depth.
            .init_resource::<SectionCut>()
            .init_resource::<Pointer>()
            // **One answer per frame for "is a panel under the pointer"** — `OverUi`'s own doc says why a
            // resource rather than nine query edits.
            .init_resource::<OverUi>()
            // **The box the drawn ground reaches**, published by `terrain_view`: the depth range holds it
            // as well as the map's own bounds (`feedback-1794921159460`).
            .init_resource::<DrawnExtent>()
            .add_systems(OnEnter(crate::screen::Screen::Editor), setup)
            // **Before anything acts on it, which means before `Update` starts.** It ran in
            // `Phase::Sense`, and that ordered it only before the systems in a `Phase` set: the Note
            // tool, the placement tools and their ghosts are in none, so Bevy was free to run one of
            // them first, and a click landed where the pointer had been the frame before (#180:
            // the Note tool's second Shift-click took the first piece back out, 3 runs in 24).
            // `BeforeFixedMainLoop` is after `PreUpdate`, where the window's cursor and a test's
            // injected one have moved, and before every `Update` system, whatever its set.
            //
            // **Ungated by screen, and that is a correction.** It ran only in the editor, which was
            // true while `Pointer` served the map's spatial verbs and nothing else. It now feeds
            // `surface::retarget_pointer` and `surface::inject_clicks` — the bridge that carries a
            // pointer to `bevy_picking` at all — so leaving it off on the menu meant the menu's rows
            // could be given a click observer and never receive one. Where the pointer is is true on
            // both screens; it was the *readers* that were editor-only.
            .add_systems(
                RunFixedMainLoop,
                sense_pointer.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            )
            .add_systems(Update,
                // **After the pointer is known and before any driver acts**, so a click this frame sees
                // this frame's answer rather than the previous one's.
                (sense_over_ui, drive.in_set(keys::Phase::Act))
                    .chain()
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}

/// **Where a section plane stands, or that there is none** (#472): the one state `blueprint/section_cut` writes.
///
/// **A depth, not a height.** It is metres from the camera along its view, which is what an orthographic
/// camera's `near` *is*, so applying it is one field on one component and no shader. A world height would
/// have to be turned into a depth by the camera's own basis every frame, and would drift as the rig eases.
///
/// **It is a resource rather than a field on [`Rig`]** because it is not part of the camera someone drives: a
/// pan or a zoom is the person's, and this is a view an agent set for one picture. [`Self::clear`] is the
/// put-back, and `drive` reads it every frame, so a cut that outlives its still is impossible to hold by
/// accident once the call that placed it has answered.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SectionCut {
    /// The plane's distance from the camera, metres, when one is placed.
    metres: Option<f32>,
}

impl SectionCut {
    /// **Where the plane stands**, or `None` when the camera draws its own near range.
    pub fn metres(&self) -> Option<f32> {
        self.metres
    }

    /// **Place the plane** `metres` from the camera along its view. A non-finite or non-positive value is
    /// not a plane, so it is ignored rather than written: the caller's guard refuses it first
    /// (`ops_brp::section_cut`), and a second guard here means the camera can never be given a `near` of zero.
    pub fn set(&mut self, metres: f32) {
        if metres.is_finite() && metres > 0.0 {
            self.metres = Some(metres);
        }
    }

    /// **Put the camera's own range back.**
    pub fn clear(&mut self) {
        self.metres = None;
    }
}

fn setup(
    mut commands: Commands,
    rig: Res<Rig>,
    surface: Res<crate::surface::Surface>,
    open: Option<Res<crate::project::OpenMap>>,
    drawn: Option<Res<DrawnExtent>>,
    // **A switch to a workspace that shows the map keeps the camera and its key light** (#695:
    // `screen::TheMapsScene`), and `OnEnter(Editor)` runs on every switch, so the two are spawned only when
    // none stands. Two would be two main cameras: every `single()` on `MainCamera` would fail.
    cameras: Query<(), With<MainCamera>>,
) {
    if !cameras.is_empty() {
        return;
    }
    let tf = Transform::from_translation(rig.focus + ISO_OFFSET).looking_at(rig.focus, Vec3::Y);
    commands.spawn((
        Name::new("editor camera"),
        MainCamera,
        Camera3d::default(),
        // **The world goes into the surface, not into the window** — `crate::surface` owns why, and
        // owns the pass order so the three cameras writing one image are one list rather than three
        // numbers in three files. `ClearColorConfig::None`, because `SurfaceGround` already cleared
        // this frame and a second clear here would be the only thing the interface ever saw.
        Camera {
            order: crate::surface::ORDER_WORLD,
            clear_color: bevy::camera::ClearColorConfig::None,
            ..default()
        },
        bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
            handle: surface.image.clone(),
            scale_factor: 1.0,
        }),
        map_projection(rig.height, &tf, open.as_deref(), drawn.as_deref().copied()),
        tf,
        // `AmbientLight` is a COMPONENT in Bevy 0.20 and applies per-camera; the resource form is
        // global. On the camera is both correct and the only form that compiles.
        AmbientLight {
            brightness: 320.0,
            ..default()
        },
    ));

    // A key light and enough ambient to read a mesh's form. Directional rather than point, because
    // this scene is not a room — it is a plane an author is looking down at.
    commands.spawn((
        EditorKeyLight,
        DirectionalLight {
            illuminance: 6_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(6.0, 12.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// **The furthest out the rig goes on this map.** The tunables' `zoom_max_m` for an ordinary room, and for a larger
/// map enough to see all of it, with a quarter to spare, at any yaw and viewport shape.
///
/// It was `1.25 x` the longer side, which assumed the map lies square to the screen. Under the iso
/// rig it lies at 45 degrees, and the Map's viewport is narrower than it is tall, so on an 1120 m
/// square a whole-map frame needed about 1880 m of viewport height and the ceiling allowed 1400: the
/// whole map could never be seen. A projected map is never wider than its ground diagonal, at any
/// yaw, so the diagonal over the aspect (width / height, at most 1) is enough for every view. One
/// ceiling for the wheel and for [`frame_box`], so a frame never lands somewhere the wheel cannot.
pub(crate) fn max_zoom(open: Option<&crate::project::OpenMap>, aspect: f32) -> f32 {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect.min(1.0)
    } else {
        1.0
    };
    let furthest = tunables().zoom_max_m;
    open.map_or(furthest, |o| {
        furthest.max(1.25 * o.map.bounds.0.hypot(o.map.bounds.2) / aspect)
    })
}

/// **How much depth to allow beyond the map's bounds**, as a fraction of their diagonal: pieces can
/// stand past the ceiling or outside the floor, and the ground slab sits below the datum. A quarter,
/// the same spare [`max_zoom`] gives the width.
const DEPTH_SLACK: f32 = 0.25;

/// **The world box everything the open map draws reaches**, centre then size, in the shape
/// [`crate::editor::map_bounds`] answers for the map's own bounds.
///
/// The map's `bounds` are what the author declares, and the drawing is not held to them: the terrain
/// heightfield is authored on its own grid, and on `liches_lair` it covers `0..80 m` while the map's
/// bounds are `80 x 40 x 80` centred on the origin — three quarters of the ground outside the box.
/// [`crate::terrain_view`] publishes this whenever it draws, and the depth range is measured over it
/// as well as the bounds, so the camera cannot cut what it has to draw
/// (`feedback-1794921159460`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnExtent(pub Option<(Vec3, Vec3)>);

impl DrawnExtent {
    /// The box, centre then size, or `None` while the map draws no ground.
    pub fn bounds(self) -> Option<(Vec3, Vec3)> {
        self.0
    }
}

/// **The depth range the Map's camera draws**, `(near, far)` along its view axis, in metres from the
/// camera.
///
/// The camera sits only `ISO_DISTANCE` from its focus, and Bevy's
/// `OrthographicProjection::default_3d()` draws depths 0..1000. That is enough for a room and not
/// for a town: on a 300 x 1120 m map, zooming out (which `max_zoom` allows) showed the whole width
/// while everything nearer the camera than its focus distance was cut away at a straight edge, pieces
/// and all (B-010). An orthographic image does not depend on distance, so the fix is the range, not
/// the camera's position: every corner of what the map draws, plus `DEPTH_SLACK`, is inside it, and
/// it is never narrower than the default.
///
/// **`near` is the minimum depth and `far` the maximum over those corners, so no camera position can
/// cut them**: panning moves the camera, and the range moves with it.
pub fn depth_range(camera: &Transform, open: Option<&crate::project::OpenMap>) -> (f32, f32) {
    depth_range_over(camera, open, None)
}

/// [`depth_range`], with the box the drawn ground reaches — the map's bounds are only one of the two
/// boxes measured.
pub fn depth_range_over(
    camera: &Transform,
    open: Option<&crate::project::OpenMap>,
    drawn: Option<DrawnExtent>,
) -> (f32, f32) {
    let default = OrthographicProjection::default_3d();
    let Some(open) = open else {
        return (default.near, default.far);
    };
    let mut boxes = vec![crate::editor::map_bounds(open)];
    boxes.extend(drawn.and_then(DrawnExtent::bounds));
    let forward = *camera.forward();
    let (mut nearest, mut farthest) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut slack = 0.0f32;
    for (centre, size) in boxes {
        let half = size * 0.5;
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    let corner = centre + half * Vec3::new(sx, sy, sz);
                    let depth = (corner - camera.translation).dot(forward);
                    nearest = nearest.min(depth);
                    farthest = farthest.max(depth);
                }
            }
        }
        // The slack is the widest box's, so a piece standing past the ceiling has room either way.
        slack = slack.max(size.length() * DEPTH_SLACK);
    }
    (
        default.near.min(nearest - slack),
        default.far.max(farthest + slack),
    )
}

/// **The room a framed box is given**, as a multiplier on its extent: a tenth each way, so a box framed
/// to the edge does not sit against the viewport's border.
///
/// **`pub` because the follow (`crate::follow`) is the other caller that has to name one**: it frames a
/// change with `FOLLOW_MARGIN_FRAC` instead, and the two margins belong to the caller rather than to
/// two versions of the framer. One arithmetic, one place to read what a margin means.
pub const FRAME_MARGIN: f32 = 1.1;

/// **Where to look, and how far out, to see a box whole**: `(focus, viewport height)`.
///
/// The focus is the box's centre, so the box is centred on screen. The height is what the box needs
/// both ways on the camera's own screen axes, measured from its eight corners at the rig's yaw and
/// elevation (so a box that is not aligned with the view still fits), with the margin, clamped to the
/// zoom floor and `ceiling`. The yaw is the one the rig is turning *to* (`goal_yaw`), so a frame taken
/// mid-turn still holds once the turn settles.
///
/// `aspect` is the viewport's width over its height. It is passed in, not read here, so this stays pure
/// and testable; the caller reads it from the Map camera's logical viewport, because a wrong aspect is
/// the fault this must not have.
///
/// **Camera state only.** The result is a focus and a height for the rig. Nothing the map holds
/// changes, so framing is not an operation and is not undoable.
///
/// **This is the frame a person asked for**, so it gives the box [`FRAME_MARGIN`]. A caller that
/// wants its own margin — the follow showing an agent's change — calls
/// [`frame_box_with_margin`], which is the one arithmetic both go through.
pub fn frame_box(rig: &Rig, centre: Vec3, size: Vec3, aspect: f32, ceiling: f32) -> (Vec3, f32) {
    frame_box_with_margin(rig, centre, size, aspect, ceiling, FRAME_MARGIN)
}

/// [`frame_box`], with the room the box is given stated by the caller.
///
/// `margin` is a multiplier on the box's extent, as [`FRAME_MARGIN`] is: `1.1` for a frame a person
/// asked for, [`crate::follow::FOLLOW_MARGIN_FRAC`] for a change the editor is showing them. **A
/// parameter rather than a second framer**, so the two callers cannot disagree about where a box
/// goes on screen — only about how much air it gets.
pub fn frame_box_with_margin(
    rig: &Rig,
    centre: Vec3,
    size: Vec3,
    aspect: f32,
    ceiling: f32,
    margin: f32,
) -> (Vec3, f32) {
    debug_assert!(
        aspect > 0.0,
        "a viewport has a positive aspect, got {aspect}"
    );
    debug_assert!(
        margin >= 1.0,
        "a margin is room PAST the box, so it is at least 1.0; got {margin}"
    );
    let settled = Rig {
        focus: Vec3::ZERO,
        yaw: rig.goal_yaw,
        goal_yaw: rig.goal_yaw,
        height: rig.height,
        elevation: rig.elevation,
    };
    let view = Transform::from_translation(settled.offset()).looking_at(Vec3::ZERO, Vec3::Y);
    let (right, up) = (*view.right(), *view.up());
    let half = size * 0.5;
    let (mut across, mut down) = (0.0f32, 0.0f32);
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let corner = half * Vec3::new(sx, sy, sz);
                across = across.max(corner.dot(right).abs());
                down = down.max(corner.dot(up).abs());
            }
        }
    }
    let needed = (2.0 * down).max(2.0 * across / aspect) * margin;
    (centre, needed.clamp(tunables().zoom_min_m, ceiling))
}

/// **The camera's right axis in the world**, from the rig's goal yaw and elevation: what a shift of the focus along the screen's
/// horizontal moves along. The same view [`frame_box_with_margin`] reads its extents from, so a framing that shifts the focus by
/// a share of the viewport's width (`editor::apply_frame`, UX-43) and one that fits the box agree about which way is right.
pub fn camera_right(rig: &Rig) -> Vec3 {
    let settled = Rig {
        focus: Vec3::ZERO,
        yaw: rig.goal_yaw,
        goal_yaw: rig.goal_yaw,
        height: rig.height,
        elevation: rig.elevation,
    };
    *Transform::from_translation(settled.offset()).looking_at(Vec3::ZERO, Vec3::Y).right()
}

/// **The Map camera's projection**: the rig's zoom, and a depth range that holds the whole map.
fn map_projection(
    height: f32,
    camera: &Transform,
    open: Option<&crate::project::OpenMap>,
    drawn: Option<DrawnExtent>,
) -> Projection {
    let (near, far) = depth_range_over(camera, open, drawn);
    Projection::from(OrthographicProjection {
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: height,
        },
        near,
        far,
        ..OrthographicProjection::default_3d()
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    // **The whole system cannot be gated**, because its tail writes the camera transform every frame
    // — a run condition here would freeze the view rather than ignore a key. So the context is a
    // parameter and `keys::just_pressed` does the refusing, per key, in the one place that decides it.
    live: Res<keys::Live>,
    scroll: Res<AccumulatedMouseScroll>,
    per_line: Res<MouseScrollPixelsPerLine>,
    // The wheel belongs to whatever is under the cursor: a scrolling palette and a zooming camera
    // both want it, and reading the raw wheel means scrolling the list also zooms the world out from
    // under it. Every pickable widget carries `Hovered`; readouts are `Pickable::IGNORE` and have none.
    over_ui: Res<OverUi>,
    // **The wheel belongs to the map only where the map is drawn.** `over_ui` knows the panels that carry
    // `Hovered`; the menu bar, the status band and the terminal pane are not in that list, and a wheel over
    // them zoomed the map from under a person scrolling their shell (feedback-1794147411369). The camera's
    // viewport is the region the map is drawn into — the same rect `cursor_ray` asks of a click.
    pointer: Res<Pointer>,
    mut rig: ResMut<Rig>,
    camera: Option<Single<(&mut Transform, &mut Projection), With<MainCamera>>>,
    // **The cut a still placed**, read every frame so it cannot outlive the picture it was set for.
    cut: Option<Res<SectionCut>>,
    // Only the rect the map is drawn into is wanted from it.
    viewport: Option<Single<&Camera, With<MainCamera>>>,
    // The Maps door has one; the other doors have none and keep the plain ceiling.
    open: Option<Res<crate::project::OpenMap>>,
    // The box the drawn ground reaches, published by `terrain_view`; the depth range must hold it too.
    drawn: Option<Res<DrawnExtent>>,
    // The project's root, so a press has a log to be written to.
    project: Option<Res<crate::project::Project>>,
    // **The terminal pane's rect, because it is drawn over part of the hole** (#492): `over_ui` cannot answer for it (the pane does
    // not carry `Hovered`), and the viewport rect alone answers "the map" for the strip of hole the pane covers.
    panes: Query<(&bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform), With<crate::terminal_pane::TerminalPaneRoot>>,
) {
    let Some(camera) = camera else { return };
    let over_ui = over_ui.0;
    let dt = time.delta_secs();

    // The viewport's shape, from the projection this system wrote last frame, so the wheel's
    // ceiling is the same one a frame uses (see `max_zoom`).
    let aspect = match &*camera.1 {
        Projection::Orthographic(o) if o.area.height() > 0.0 => o.area.width() / o.area.height(),
        _ => 1.0,
    };
    let lines = wheel_lines(&scroll, *per_line);
    let viewport = viewport.and_then(|camera| camera.logical_viewport_rect());
    // **The pane over the hole keeps the wheel** (#492): its rect is asked beside the viewport's, because at the quarter the plane
    // the map is drawn on reaches under the pane and a notch there would otherwise zoom the map from under a shell being scrolled.
    let over_the_pane = the_pane_has_the_wheel(
        pointer.0,
        panes.iter().map(|(node, at)| Rect::from_center_size(at.translation * node.inverse_scale_factor(), node.size() * node.inverse_scale_factor())),
    );
    if lines != 0.0 && !over_ui && !over_the_pane && wheel_is_the_maps(pointer.0, viewport) {
        // **A ratio, so a detent is the same gesture at every scale.** Subtracting metres put one
        // wheel stop between the floor and 2 m.
        let view = tunables();
        rig.height = (rig.height * view.zoom_step.powf(-lines))
            .clamp(view.zoom_min_m, max_zoom(open.as_deref(), aspect));
    }

    // **A quarter turn is `camera_turn`, the operation an agent calls** (E-002, #129 slice 31). Compared before writing: a write
    // through a `ResMut` marks the rig changed.
    let root = project.as_deref().map(|p| p.root.clone());
    for (action, by) in [(Action::TurnViewLeft, "left"), (Action::TurnViewRight, "right")] {
        if keys::just_pressed(&keys, *live, action)
            && let Some(after) = dispatch_camera(rig.cursor(), root.clone(), "camera_turn", serde_json::json!({ "by": by }), false)
            && rig.goal_yaw != after.goal_yaw
        {
            rig.goal_yaw = after.goal_yaw;
        }
    }
    // Ease toward the detent rather than snapping, so a rapid double-tap reads as one smooth turn.
    let to_goal = rig.goal_yaw - rig.yaw;
    if to_goal.abs() > 1e-4 {
        rig.yaw += to_goal * (10.0 * dt).min(1.0);
    } else {
        rig.yaw = rig.goal_yaw;
    }

    // Pan along the SCREEN axes, not the world's, so "up" always means away from the viewer no matter
    // which detent the view is at.
    let mut wish = Vec2::ZERO;
    let mut held = Vec::new();
    for (action, name, dir) in PANS {
        if keys::pressed(&keys, *live, action) {
            wish += dir;
            held.push(name);
        }
    }
    // Where the camera sits this frame. Needed by the pan basis below as well as by the transform at
    // the end, so it is computed once here rather than derived twice from the same two values.
    let iso = rig.offset();
    // **A held pan is `camera_pan` every frame**, for the seconds the frame lasted: the rate, the screen axes and the fraction of
    // what is on screen are the operation's. The press is the change and logs a line; the frames after it are it continuing
    // (`dispatch_repeat`). Keys that cancel each other (forward and back) move nothing and are not dispatched. **The press
    // dispatches whatever its frame lasted**, as a scrub does: a frame of no time moves no more than
    // [`crate::anim_stage::PRESS_FLOOR_SECONDS`], but the next frame is no longer `just_pressed`.
    let fresh = PANS.iter().any(|(action, ..)| keys::just_pressed(&keys, *live, *action));
    if wish != Vec2::ZERO && (fresh || dt > 0.0) {
        let seconds = if fresh { dt.max(crate::anim_stage::PRESS_FLOOR_SECONDS) } else { dt };
        let params = serde_json::json!({ "directions": held, "seconds": seconds.min(crate::ops::camera::MAX_PAN_SECONDS) });
        if let Some(after) = dispatch_camera(rig.cursor(), root, "camera_pan", params, !fresh)
            && rig.focus.to_array() != after.focus
        {
            rig.focus = Vec3::from(after.focus);
        }
    }

    let (mut tf, mut proj) = camera.into_inner();
    *tf = Transform::from_translation(rig.focus + iso).looking_at(rig.focus, Vec3::Y);
    // The rig frames the map itself, so there is no drawn extent to hold in depth yet.
    *proj = map_projection(rig.height, &tf, open.as_deref(), None);
    // **The section plane, over the projection the rig asked for** (#472): an orthographic camera's `near`
    // *is* a plane perpendicular to its view, so a cut is that one field. The far plane is left alone, so
    // nothing the rig computed to hold the whole map in depth is lost.
    *proj = map_projection(rig.height, &tf, open.as_deref(), drawn.as_deref().copied());
    if let Some(metres) = cut.as_deref().and_then(SectionCut::metres)
        && let Projection::Orthographic(o) = &mut *proj
    {
        o.near = metres;
    }
}

/// **Dispatch a camera operation for a key** (E-002, #129 slice 31), and answer the camera as the operation left it, or `None`
/// when it refused.
///
/// **The project's root travels with it**, because the operation is logged and a log with no place to be written is a refusal that
/// takes the change back (#224). `repeat` is a held key's later frames: the same operation without a second log line
/// (`ops::dispatch_repeat`), because "I held the key" is one act. **A camera with no project has no log to write**, so its
/// every frame is the repeat: the view moves, and nothing is recorded that nobody could read.
fn dispatch_camera(
    camera: crate::ops_view::CameraCursor,
    root: Option<std::path::PathBuf>,
    operation: &str,
    params: serde_json::Value,
    repeat: bool,
) -> Option<crate::ops_view::CameraCursor> {
    let repeat = repeat || root.is_none();
    let mut ctx = crate::ops::Ctx {
        root,
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { camera, ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let applied = if repeat {
        crate::ops::dispatch_repeat(&mut ctx, operation, &params)
    } else {
        crate::ops::dispatch(&mut ctx, operation, &params)
    };
    match applied {
        Ok(crate::ops::Applied::Done { .. }) => ctx.view.map(|v| v.camera),
        Ok(crate::ops::Applied::Refused(_)) | Err(_) => None,
    }
}

/// **Where the editor's pointer is**, in surface pixels: the window's logical position times its scale
/// factor, the same pixels as the editor's render target. The one answer every spatial system reads.
///
/// Filled once a frame by [`sense_pointer`]. It exists so that "where is the cursor" has a single
/// definition in this crate: a system that asks the `Window` directly is invisible to an agent, and a
/// system that asks this one behaves identically for a person at the machine.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct Pointer(pub Option<Vec2>);

/// **Is a panel under the pointer?** — asked once a frame, for every driver that acts on a click.
///
/// `Hovered` is true for a node **or any descendant**, and the two docks are hovered and full height, so
/// `hovered_ui.iter().any(..)` answered *true* for the whole window. Nine systems asked that question and
/// every map gesture was refused — measured on 2026-11-02, and the reason #224's shell split was blamed
/// for five passes. `view::over_ui` was already correct; nothing was calling it.
///
/// **One resource rather than nine fixes.** A driver reads `OverUi.0` instead of iterating a query, so the
/// question has one answer per frame and a tenth driver cannot get it wrong by copying the old idiom.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OverUi(pub bool);

/// Fill [`OverUi`] from the pointer and the rects under it.
///
fn sense_over_ui(
    pointer: Res<Pointer>,
    camera: Option<Single<&Camera, With<MainCamera>>>,
    nodes: Query<(&bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform), With<bevy::picking::hover::Hovered>>,
    mut over: ResMut<OverUi>,
) {
    let scale = camera.as_ref().and_then(|c| c.target_scaling_factor()).unwrap_or(1.0);
    let want = over_ui(pointer.0, scale, nodes.iter());
    if over.0 != want {
        over.0 = want;
    }
}


/// Read the pointer once, before anything acts on it.
///
/// With the `debugger` feature on, an injected position takes precedence over the real mouse —
/// through `bevy_debugger_bevy::cursor_position`, which is the plugin's own rule rather than a second
/// copy of it here. **The window's own cursor is never written**: Bevy's windowing backend turns a
/// change to it into a request to move the *physical* pointer, which would drag the mouse out from
/// under whoever is at the machine. `DebugCursor`'s own docs carry the measurement and the line.
pub fn sense_pointer(
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    #[cfg(feature = "debugger")] injected: Res<bevy_debugger_bevy::DebugCursor>,
    mut pointer: ResMut<Pointer>,
) {
    let next = match &window {
        #[cfg(feature = "debugger")]
        Some(w) => bevy_debugger_bevy::cursor_position(w, &injected),
        #[cfg(not(feature = "debugger"))]
        Some(w) => w.cursor_position(),
        // No window at all is a headless run. An injected pointer still has nowhere to be read
        // against — `viewport_to_world` needs a camera with a viewport — so this is honestly `None`.
        None => None,
    };
    // **Into the surface's space, which is physical pixels**, and this is the one place it happens.
    //
    // A window reports its cursor in logical pixels, and every camera in this application renders
    // into an image sized in physical ones at `scale_factor: 1.0` — so the image's logical pixels
    // *are* physical pixels (`crate::surface`, "the one conversion"). Converting here rather than at
    // each reader is what keeps `cursor_ground`'s call sites and `over_ui`'s factor correct
    // without touching either: against an image target `target_scaling_factor()` is 1.0, so a
    // pointer already in surface space is multiplied by one.
    let next = match (&window, next) {
        (Some(w), Some(at)) => Some(at * w.scale_factor().max(1.0)),
        _ => None,
    };
    if pointer.0 != next {
        pointer.0 = next;
    }
}

/// **Is the pointer over a panel** — asked of the layout, not of the picking backend.
///
/// `bevy_picking`'s `Hovered` answers the same question for the mouse verbs, and correctly: a click
/// is delivered by the picking backend, so the two agree by construction. A **keyboard** verb asking
/// it is a different matter, and got this wrong in one shipped commit: `Hovered` is written from the
/// *window's* cursor, which is the one thing [`sense_pointer`] refuses to move for an agent — so the
/// answer is unreachable over BRP and untestable headless. That is the same trap `Pointer` exists to
/// close, entered from the other side.
///
/// So this reads the rects — through **`ComputedNode::contains_point`**, which is the same function
/// `bevy_ui`'s picking backend and focus system call
/// (`bevy_ui-0.20.0/src/picking_backend.rs:205`, `bevy_ui-0.20.0/src/focus.rs:276`).
/// Hand-rolling the rectangle test got two things wrong that the borrowed one cannot: the transform
/// is [`bevy::ui::UiGlobalTransform`] and **not** `GlobalTransform` — a separate component in 0.20 —
/// and the point has to be **physical**, the pointer being logical.
///
/// The conversion is `camera.target_scaling_factor()`, taken from the same place the backend takes
/// it, and it is the render target's factor rather than `UiScale`: `UiScale` is already baked into
/// the node sizes by layout, so applying it here would count it twice.
///
/// **Viewport offset is deliberately not subtracted.** The backend does it for cameras rendering to
/// part of a target; every camera here fills its target.
///
/// **The factor is now 1.0, and the arithmetic is unchanged by that.** `MainCamera` renders into
/// `crate::surface`'s image, whose `target_scaling_factor()` is 1.0, and [`sense_pointer`] already
/// put the pointer in that image's space. Reading the factor from the camera rather than assuming a
/// window is what let this survive the move without an edit — keep it that way.
pub fn over_ui<'a>(
    cursor: Option<Vec2>,
    scale_factor: f32,
    nodes: impl IntoIterator<Item = (&'a bevy::ui::ComputedNode, &'a bevy::ui::UiGlobalTransform)>,
) -> bool {
    let Some(cursor) = cursor else {
        // No cursor is not "over the world" — there is no honest answer, and the callers treat a
        // missing pointer as no answer everywhere else in this file.
        return false;
    };
    let point = cursor * scale_factor;
    nodes.into_iter().any(|(node, tf)| {
        // A `Display::None` node has a zero rect and is not somewhere the pointer can be — the
        // backend's own first check, for the same reason.
        node.size() != Vec2::ZERO && node.contains_point(*tf, point)
    })
}

/// Where the pointer meets the ground plane, in world metres.
///
/// The editor's whole spatial input is this one function, so it is worth being exact about: a ray
/// through the cursor, intersected with `y = 0`. `None` when the cursor is outside the viewport (off
/// the window, or over the chrome around the frame's hole) or the ray runs parallel to the ground —
/// all are "there is no honest answer", and the callers treat them as such
/// rather than falling back to the origin.
///
/// Takes the position rather than the `Window` so that there is exactly one place deciding *which*
/// position that is — see [`Pointer`].
/// **The ray under the cursor**, as `(origin, unit direction)` in world metres.
///
/// Split out of [`cursor_ground`] because the ground point is not enough to pick a thing that stands
/// up. Under this rig a screen point over a feature at height `h` intersects `y = 0` roughly `h`
/// metres away from where that feature actually is, so testing a ground point against an object's
/// FLOOR footprint misses everything but its base. Anything picking a volume wants the ray; anything
/// picking a position on the floor wants the intersection below.
///
/// Returned as a pair rather than `Ray3d` so callers do the arithmetic in plain `Vec3` — the picking
/// this feeds is a slab test, not a Bevy query.
pub fn cursor_ray(
    cursor: Option<Vec2>,
    camera: &Camera,
    cam_tf: &GlobalTransform,
) -> Option<(Vec3, Vec3)> {
    let cursor = cursor?;
    // **Only through the viewport, which is a region and not the window** (B-021, #182). The map
    // camera draws into the frame's hole (`surface::fit_viewport_to_frame`), and
    // `Camera::viewport_to_world` does not check that its point is inside that hole: past an edge it
    // extrapolates a ray through a pixel that does not exist. So a click on the door strip above the
    // hole, or the status band below it, met the ground somewhere real, and placed a piece there:
    // (-1965.65, -98.65) in B-021, far off the map, where nobody saw it to undo it. A pointer over
    // the chrome has no ground under it, which is this function's "no honest answer".
    if !camera.logical_viewport_rect()?.contains(cursor) {
        return None;
    }
    let ray = camera.viewport_to_world(cam_tf, cursor).ok()?;
    Some((ray.origin, *ray.direction))
}

pub fn cursor_ground(
    cursor: Option<Vec2>,
    camera: &Camera,
    cam_tf: &GlobalTransform,
) -> Option<Vec3> {
    let (origin, dir) = cursor_ray(cursor, camera, cam_tf)?;
    let ray = Ray { origin, dir };
    let denom = ray.dir.y;
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = -ray.origin.y / denom;
    (t > 0.0).then(|| ray.origin + ray.dir * t)
}

/// A ray in plain vectors, so the two readers above share one spelling of it.
struct Ray {
    origin: Vec3,
    dir: Vec3,
}

/// **Which way the world moves for a pan key**, in world metres on the ground plane.
///
/// `wish` is in screen terms: `+x` is right, `-y` is "up the screen, away from the viewer" — the
/// signs the key table above uses.
///
/// # It comes from where the camera is, not from the world axes
///
/// This used to be `RotY(yaw) * (wish.x, 0, wish.y)`, which pans along world X and Z. Those are only
/// the screen's axes if the camera looks straight down one of them, and it does not: `ISO_OFFSET`
/// is (12, 12, 12), so the view looks along the XZ diagonal and `W` slid the map up-and-sideways at
/// 45 degrees. The comment on the key table has always claimed screen axes; this is the version that
/// delivers them.
///
/// `forward` is the camera's look direction flattened onto the ground — screen "up". `right` is that
/// turned a quarter about +Y, which is `cross(forward, Y)` written out. Both fall out of the same
/// offset the camera transform uses, so they stay right at every rotation detent and would stay
/// right if the pitch changed.
///
/// A camera looking straight down has no ground-projected forward, so there is no honest screen
/// axis to pan along and this returns zero rather than inventing one. `ISO_OFFSET` is not
/// straight down, so that is unreachable today.
pub fn pan_direction(wish: Vec2, yaw: f32) -> Vec3 {
    let iso = Quat::from_rotation_y(yaw) * ISO_OFFSET;
    let forward = Vec3::new(-iso.x, 0.0, -iso.z).normalize_or_zero();
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    // `wish.y` is negative for "up the screen", which is why it is subtracted.
    (right * wish.x - forward * wish.y).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    /// **A trackpad and a wheel ask for the same zoom per unit of intent.**
    ///
    /// The device is not guessed: winit reports a notched wheel as `Line` and anything with precise
    /// deltas — a trackpad, a Magic Mouse — as `Pixel`, and this is only the conversion between
    /// them. A pixel delta used to be multiplied by the zoom step as if every pixel were a detent,
    /// which asked for more viewport height in one frame than the whole zoom range holds.
    #[test]
    fn a_trackpad_swipe_is_read_in_lines_not_pixels() {
        use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollPixelsPerLine, MouseScrollUnit};

        let of = |unit, y| {
            super::wheel_lines(
                &AccumulatedMouseScroll { unit, delta: Vec2::new(0.0, y) },
                MouseScrollPixelsPerLine::default(),
            )
        };
        // A wheel is already in lines and is left alone — the tuning this app shipped with.
        assert_eq!(of(MouseScrollUnit::Line, 1.0), 1.0);
        assert_eq!(of(MouseScrollUnit::Line, -3.0), -3.0);

        // A frame of trackpad pixels is divided by the engine's own pixels-per-line, so a swipe
        // that used to cross the entire range now moves a fraction of one detent.
        let f = *MouseScrollPixelsPerLine::default();
        assert_eq!(of(MouseScrollUnit::Pixel, f), 1.0, "one line's worth of pixels is one line");
        let swipe = of(MouseScrollUnit::Pixel, 30.0);
        assert!(
            swipe.abs() < 1.0,
            "a thirty-pixel frame asked for {swipe} lines; before this it asked for thirty"
        );
        // Direction is untouched: scrolling up still zooms the same way on both devices.
        assert!(of(MouseScrollUnit::Pixel, -f) < 0.0);
    }

    use super::*;

    /// **The compass and the pan keys describe one camera** — on the half where they can.
    ///
    /// A compass drawn from its own arithmetic is a second answer to "which way is +X", and this
    /// editor has paid for a second answer to a spatial question more than once (`brush_at`,
    /// `cursor_ground`). So this drives both and holds them together.
    ///
    /// **The horizontal is where they must agree exactly**, and only the horizontal: `pan_direction`
    /// flattens the camera's forward (a pan must not fly), while `axis_on_screen` keeps the tilt
    /// (that is what the eye sees). Asserting the full projection round-trips through
    /// `pan_direction` is what a first version of this test did, and it failed correctly — the two
    /// functions answer different questions, and the ground plane is the answer they share.
    #[test]
    fn a_world_axis_and_a_pan_key_agree_about_the_horizontal() {
        for detent in 0..8 {
            let yaw = detent as f32 * std::f32::consts::FRAC_PI_4;
            let rig = Rig {
                yaw,
                ..Rig::default()
            };
            // The world direction the "pan right" key moves along — horizontal by construction.
            let pan_right = pan_direction(Vec2::X, yaw);

            for axis in [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z] {
                let (on_screen, _) = axis_on_screen(axis, &rig);
                assert!(
                    (on_screen.x - axis.dot(pan_right)).abs() < 1e-4,
                    "at {:.0}deg {axis:?} draws {on_screen:?}, whose sideways part must BE its \
                     share of the pan-right direction {pan_right:?}",
                    yaw.to_degrees()
                );
                assert!(
                    on_screen.length() > 0.5,
                    "a ground axis is never edge-on at an isometric elevation: {on_screen:?}"
                );
            }

            // **Y is up the screen and never sideways**, at every yaw — the axis a turntable cannot
            // move, and the one an author checks the compass for when a piece is lifted.
            let (up, _) = axis_on_screen(Vec3::Y, &rig);
            assert!(
                up.y < -0.5,
                "world up must read as up the screen (UI y is down): {up:?}"
            );
            assert!(up.x.abs() < 1e-3, "and never lean sideways: {up:?}");
        }
    }

    /// **Foreshortening is kept, not normalised away** — the length carries information, and at the
    /// editor's own elevation the information is that there is none to tell the axes apart by.
    ///
    /// *Isometric* means **equal measure**: at `ISO_ELEVATION` all three axes project to the same
    /// screen length, which is exactly why the compass needs colour and labels rather than length
    /// alone. A first version of this test asserted that world up drew longer than a ground axis;
    /// it failed, and it was the assertion that was wrong, not the projection.
    #[test]
    fn the_isometric_view_foreshortens_all_three_axes_equally() {
        let rig = Rig::default();
        let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| axis_on_screen(a, &rig).0.length());
        assert!((x - z).abs() < 1e-4, "the two ground axes: {x} vs {z}");
        assert!(
            (x - y).abs() < 1e-4,
            "equal measure is what isometric MEANS: {x} vs {y}"
        );
        assert!(x < 1.0, "and all of them foreshortened: {x}");

        // Tip the camera toward straight-down and the ground axes keep their length while up
        // collapses — the property that makes the length worth keeping at the bench's elevations.
        let steep = Rig {
            elevation: std::f32::consts::FRAC_PI_2 * 0.98,
            ..Rig::default()
        };
        let (flat_x, _) = axis_on_screen(Vec3::X, &steep);
        let (flat_y, _) = axis_on_screen(Vec3::Y, &steep);
        assert!(
            flat_y.length() < flat_x.length() * 0.2,
            "looking almost straight down, up is nearly edge-on: {flat_y:?} vs {flat_x:?}"
        );
    }

    /// **The arm pointing at the viewer is told apart from the one going away.** Without this a
    /// compass draws three arms that all look equally near, which is the thing a compass is for.
    #[test]
    fn the_axis_facing_the_camera_reads_nearer_than_its_opposite() {
        let rig = Rig::default();
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let (_, toward) = axis_on_screen(axis, &rig);
            let (_, away) = axis_on_screen(-axis, &rig);
            assert!(
                toward * away < 0.0,
                "{axis:?} and its opposite must fall on opposite sides of the screen plane: \
                 {toward} vs {away}"
            );
        }
        // The isometric camera sits on +X +Y +Z looking at the origin, so all three positive axes
        // lean toward it — that is what makes the default view show three faces of a box.
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!(
                axis_on_screen(axis, &rig).1 > 0.0,
                "{axis:?} faces the default camera"
            );
        }
    }

    /// The camera's own basis at a given yaw: screen right and screen up, as world vectors.
    fn screen_basis(yaw: f32) -> (Vec3, Vec3) {
        let iso = Quat::from_rotation_y(yaw) * ISO_OFFSET;
        let tf = Transform::from_translation(iso).looking_at(Vec3::ZERO, Vec3::Y);
        (*tf.right(), *tf.up())
    }

    /// **The property the keys are supposed to have**, stated the way an author experiences it: a pan
    /// key moves the world along one screen axis and not at all along the other.
    ///
    /// Checked at every rotation detent, because the old version was wrong at all four and a test at
    /// one could not have told the difference.
    #[test]
    fn each_pan_key_moves_the_view_along_exactly_one_screen_axis() {
        for detent in 0..ROTATION_STEPS {
            let yaw = detent as f32 * TAU / ROTATION_STEPS as f32;
            let (right, up) = screen_basis(yaw);

            for (name, wish, want_x, want_y) in [
                ("W", Vec2::new(0.0, -1.0), 0.0f32, 1.0f32),
                ("S", Vec2::new(0.0, 1.0), 0.0, -1.0),
                ("A", Vec2::new(-1.0, 0.0), -1.0, 0.0),
                ("D", Vec2::new(1.0, 0.0), 1.0, 0.0),
            ] {
                let dir = pan_direction(wish, yaw);
                // How the motion reads on screen. The camera's `up` has a vertical component the
                // ground plane has not, so the screen-vertical reading is scaled — the SIGN, and the
                // other axis being zero, are the claims that matter.
                let on = Vec2::new(dir.dot(right), dir.dot(up));
                let at = format!("{name} at detent {detent}");

                if want_x == 0.0 {
                    assert!(
                        on.x.abs() < 1e-4,
                        "{at}: should not move sideways, moved {:.3}",
                        on.x
                    );
                } else {
                    assert!(
                        on.x.signum() == want_x.signum() && on.x.abs() > 0.1,
                        "{at}: wanted screen-x sign {want_x}, got {:.3}",
                        on.x
                    );
                }
                if want_y == 0.0 {
                    assert!(
                        on.y.abs() < 1e-4,
                        "{at}: should not move vertically, moved {:.3}",
                        on.y
                    );
                } else {
                    assert!(
                        on.y.signum() == want_y.signum() && on.y.abs() > 0.1,
                        "{at}: wanted screen-y sign {want_y}, got {:.3}",
                        on.y
                    );
                }
            }
        }
    }

    /// The elevation extension changes nothing at the default: `offset()` reproduces the shipped
    /// `RotY(yaw) * ISO_OFFSET` bit-close at every detent, and elevation 0 lies in the ground
    /// plane at the same yaw — the anim presets' ground-level view is a pure rotation of the eye,
    /// never a different distance or focus.
    #[test]
    fn the_default_elevation_reproduces_the_iso_offset_exactly() {
        for step in 0..4 {
            let yaw = step as f32 * std::f32::consts::FRAC_PI_2;
            let rig = Rig {
                yaw,
                ..Rig::default()
            };
            let old = Quat::from_rotation_y(yaw) * ISO_OFFSET;
            assert!(
                rig.offset().distance(old) < 1.0e-3,
                "yaw {yaw}: {:?} vs {:?}",
                rig.offset(),
                old
            );
        }
        let grounded = Rig {
            elevation: 0.0,
            ..Rig::default()
        };
        assert!(
            grounded.offset().y.abs() < 1.0e-4,
            "elevation 0 must lie in the ground plane"
        );
        assert!(
            (grounded.offset().length() - ISO_DISTANCE).abs() < 1.0e-3,
            "the distance is constant across elevation"
        );
    }

    /// **The regression, named.** The old basis was the world axes turned by yaw; at the shipped
    /// isometric offset that is 45 degrees off the screen, which is what "off putting" was.
    #[test]
    fn the_old_world_axis_basis_was_off_by_an_eighth_turn() {
        let (_, up) = screen_basis(0.0);
        let old = (Quat::from_rotation_y(0.0) * Vec3::new(0.0, 0.0, -1.0)).normalize();
        let new = pan_direction(Vec2::new(0.0, -1.0), 0.0);
        assert!(
            old.angle_between(new) > 0.7,
            "the fix must actually move the axis; got {} rad",
            old.angle_between(new)
        );
        // And only the new one is straight up the screen.
        let (right, _) = screen_basis(0.0);
        assert!(old.dot(right).abs() > 0.5, "the old basis drifted sideways");
        assert!(new.dot(right).abs() < 1e-4, "the new basis does not");
        assert!(new.dot(up) > 0.0, "and still goes away from the viewer");
    }

    /// **The wheel can take a big map in whole.** The ceiling is the constant for a room and grows
    /// with the map's longer ground side — with a quarter to spare — so a 300 m town is not stuck at
    /// 80 m of viewport, and a door with no map keeps the plain ceiling.
    #[test]
    fn the_zoom_ceiling_grows_with_the_map_and_never_shrinks_below_the_constant() {
        let open = |bounds: (f32, f32, f32)| {
            crate::project::OpenMap::new(
                blueprint_model::map::Map {
                    bounds,
                    ..blueprint_model::map::Map::default()
                },
                std::path::PathBuf::from("m.map.yaml"),
            )
        };
        let furthest = super::tunables().zoom_max_m;
        assert_eq!(max_zoom(None, 1.0), furthest);
        assert_eq!(
            max_zoom(Some(&open((20.0, 5.0, 12.0))), 1.0),
            furthest,
            "a room keeps the constant"
        );
        // The ground diagonal decides, because a projected map is never wider than it at any yaw.
        let town = 1.25 * 300.0f32.hypot(280.0);
        assert_eq!(
            max_zoom(Some(&open((300.0, 60.0, 280.0))), 1.0),
            town,
            "a town sees itself whole"
        );
        assert_eq!(
            max_zoom(Some(&open((100.0, 10.0, 300.0))), 1.0),
            1.25 * 100.0f32.hypot(300.0),
            "the diagonal decides, not the longer side"
        );
        // A viewport narrower than tall needs more height for the same width; a wider one never
        // lowers the ceiling below the square case.
        assert_eq!(max_zoom(Some(&open((300.0, 60.0, 280.0))), 0.5), town * 2.0);
        assert_eq!(max_zoom(Some(&open((300.0, 60.0, 280.0))), 2.0), town);
    }

    /// **A frame is centred on the box it frames**, wherever the rig was looking before. The focus is
    /// the box's centre, so the box sits in the middle of the view.
    #[test]
    fn a_frame_is_centred_on_its_box() {
        let rig = Rig {
            focus: Vec3::new(-40.0, 0.0, 9.0),
            ..Rig::default()
        };
        let centre = Vec3::new(120.0, 3.0, -75.0);
        let (focus, _) = super::frame_box(&rig, centre, Vec3::new(60.0, 4.0, 30.0), 1.5, super::tunables().zoom_max_m);
        assert_eq!(focus, centre);
    }

    /// **The box fits in both directions, with a tenth to spare.** Measured in the camera's own basis
    /// (built from the rig's offset, not from the framing code), the box's half-width is within
    /// `height * aspect / 2` and its half-height within `height / 2`, each with the margin.
    #[test]
    fn a_frame_fits_its_box_with_a_margin_in_both_directions() {
        let rig = Rig {
            yaw: 0.7,
            goal_yaw: 0.7,
            ..Rig::default()
        };
        let (centre, size) = (Vec3::new(10.0, 0.0, -5.0), Vec3::new(180.0, 12.0, 60.0));
        let cam = Transform::from_translation(rig.offset()).looking_at(Vec3::ZERO, Vec3::Y);
        let half = size * 0.5;
        let (mut hx, mut hy) = (0.0f32, 0.0f32);
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    let d = half * Vec3::new(sx, sy, sz);
                    hx = hx.max(d.dot(*cam.right()).abs());
                    hy = hy.max(d.dot(*cam.up()).abs());
                }
            }
        }
        for aspect in [0.5, 1.0, 1.6, 2.5] {
            let (_, h) = super::frame_box(&rig, centre, size, aspect, 1000.0);
            assert!(
                hx * 2.0 * 1.1 <= h * aspect + 1e-3,
                "aspect {aspect}: width {hx} does not fit in {h}"
            );
            assert!(
                hy * 2.0 * 1.1 <= h + 1e-3,
                "aspect {aspect}: height {hy} does not fit in {h}"
            );
        }
    }

    /// **A wide viewport needs less height for the same box.** The aspect is the viewport's real
    /// shape: a square window must zoom out to fit a long box, a wide one need not.
    #[test]
    fn a_wide_viewport_needs_less_height_for_the_same_box() {
        let rig = Rig::default();
        let size = Vec3::new(200.0, 4.0, 4.0);
        let (_, square) = super::frame_box(&rig, Vec3::ZERO, size, 1.0, 1000.0);
        let (_, wide) = super::frame_box(&rig, Vec3::ZERO, size, 3.0, 1000.0);
        assert!(
            wide < square,
            "a 3:1 view should need less height than a square one: {wide} vs {square}"
        );
    }

    /// **The height is held between the zoom floor and the ceiling.** A speck frames at the closest
    /// zoom the rig allows, and a map bigger than the ceiling frames at the ceiling, not beyond it.
    #[test]
    fn the_framed_height_stays_between_the_floor_and_the_ceiling() {
        let rig = Rig::default();
        let (_, speck) = super::frame_box(&rig, Vec3::ZERO, Vec3::splat(0.01), 1.0, 375.0);
        assert_eq!(speck, super::tunables().zoom_min_m);
        let (_, vast) = super::frame_box(&rig, Vec3::ZERO, Vec3::splat(5000.0), 1.0, 375.0);
        assert_eq!(vast, 375.0);
    }

    /// **The frame uses where the rig is turning to, not where it is now**, so a frame taken mid-turn
    /// still holds once the turn settles.
    #[test]
    fn the_frame_holds_where_the_rig_is_turning_to() {
        let (centre, size) = (Vec3::new(30.0, 0.0, 0.0), Vec3::new(150.0, 3.0, 40.0));
        let turning = Rig {
            yaw: 0.0,
            goal_yaw: 0.9,
            ..Rig::default()
        };
        let settled = Rig {
            yaw: 0.9,
            goal_yaw: 0.9,
            ..Rig::default()
        };
        assert_eq!(
            super::frame_box(&turning, centre, size, 1.4, 1000.0),
            super::frame_box(&settled, centre, size, 1.4, 1000.0),
        );
    }

    /// **A wheel is the map's only where the map is drawn** (feedback-1794147411369, oracle `other:key-routing`).
    /// A pointer inside the viewport rect keeps it, every point of the chrome around that rect refuses it, and
    /// the edges follow `Rect::contains` (the same test `cursor_ray` makes of a click).
    #[test]
    fn the_wheel_is_the_maps_only_inside_the_viewport() {
        let viewport = Some(Rect::from_corners(Vec2::new(330.0, 150.0), Vec2::new(1075.0, 435.0)));
        assert!(super::wheel_is_the_maps(Some(Vec2::new(700.0, 300.0)), viewport), "inside");
        // The terminal below, the status band, the menu bar above, and the dock beside it.
        for outside in [Vec2::new(700.0, 500.0), Vec2::new(700.0, 690.0), Vec2::new(700.0, 15.0), Vec2::new(100.0, 300.0)] {
            assert!(!super::wheel_is_the_maps(Some(outside), viewport), "{outside:?} is chrome, not the map");
        }
        assert!(!super::wheel_is_the_maps(Some(Vec2::new(700.0, 436.0)), viewport), "one pixel past the bottom edge");
    }

    /// **Nothing to say the wheel is elsewhere keeps it the map's**: an injected wheel with no cursor, and the
    /// frames before the camera has a viewport, behave as they always did ([`super::over_ui`] answers a missing
    /// cursor the same way).
    #[test]
    fn a_wheel_with_no_pointer_or_no_viewport_stays_the_maps() {
        let viewport = Some(Rect::from_corners(Vec2::ZERO, Vec2::splat(100.0)));
        assert!(super::wheel_is_the_maps(None, viewport), "no pointer");
        assert!(super::wheel_is_the_maps(Some(Vec2::new(900.0, 900.0)), None), "no viewport yet");
        assert!(super::wheel_is_the_maps(None, None));
    }
}
