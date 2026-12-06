//! **A snip is a note's region with its picture** (#710): `Cmd+\`, drag a rectangle, type a line, Enter.
//!
//! A snip used to be a second way to point at an agent — a rectangle and a one-line note under
//! `target/loop/captures/snips/`, in a record of its own, not logged and not undoable, and apart from
//! notes. Two paths for one act meant two places an agent had to look and two records of
//! what the person asked, so the snip is now the note's own gesture: the rectangle is one
//! [`blueprint_model::notes::Subject::Region`] anchor, and the crop of the window inside it is the
//! note's [`blueprint_model::notes::Note::picture`].
//!
//! **What is written.** The picture, `<root>/assets/blueprint/maps/note-picture-<ms>.png`, beside the
//! notes file it belongs to, and nothing else — no record beside it. It is cut by
//! [`dark_factory_snip::window_crop`], the same code `blueprint_snip` crops with, and written through
//! [`blueprint_model::atomic_file::write_new`], so a reader sees the old bytes or the new and an earlier
//! picture is refused rather than replaced. Nothing is written under `target/loop/captures/snips/`, which
//! holds no new file from this release on.
//!
//! **A headless app cannot write the picture.** It has no render world, so no screenshot is ever read
//! back. A confirmed snip there is refused in `Status::problem`, with the reason, and no note is made.
//! The gesture is proved headless by standing a real `ScreenshotCaptured` in for the readback; the bytes
//! on disk are proved by the crate's own test and by a live run.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::input::ButtonInput;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
// `Pressed` is the button layer's "a press is in flight" marker; arming the snip clears it — see
// `snip_gates_picking`.
use bevy::ui::Pressed;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::{PrimaryWindow, Window};
use bevy_gooey::{ViewApp as _, ViewRoot};
use dark_factory_snip::{CameraView, PlacedIn};

use crate::chrome;
use crate::editor::{EditorState, Placement, StampedPiece};
use crate::keys::{self, Action, Live, Phase};
use crate::project::{OpenMap, Project};
use crate::sequencer::CanRender;
use crate::view::{MainCamera, Pointer, cursor_ground};
use crate::view_host::ViewHostAppExt as _;
use crate::view_widgets::snip::{SnipLabel, SnipRect};
use crate::words::{Word, Words, WordsAppExt as _};

/// The smallest drag that is a picture. Below this a release is a slip of the hand.
const MIN_SIDE_PX: f32 = 8.0;

/// The longest note the field keeps.
const NOTE_CAP: usize = 200;

/// The snip's words (`words/snip.yaml`): the cancel line, the drag's hint, and the note's label.
const CANCELLED: Word = Word("snip.cancelled");
const DRAG_LABEL: Word = Word("snip.drag_label");
const NOTE_LABEL: Word = Word("snip.note_label(note)");

/// A rectangle waiting for its note. `rect` is `[x0, y0, x1, y1]` in surface pixels, the editor's render target, which is physical.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub rect: [f32; 4],
    /// Where the button came up, in surface pixels. The record reads the cursor on the ground here, so
    /// moving the pointer while the note is typed does not move the record.
    pub release: Vec2,
    pub note: String,
}

/// Where a snip is, from arming to saving.
#[derive(Resource, Debug, Default, Clone)]
pub struct SnipEdit {
    /// Armed by `Cmd+\`, waiting for a drag.
    pub armed: bool,
    /// Where the drag began, while the button is down.
    pub from: Option<Vec2>,
    /// Released and waiting for its note.
    pub pending: Option<Pending>,
    /// Confirmed with Enter, waiting for [`snip_commit`] to take it in the same frame.
    pub confirmed: Option<Pending>,
}

impl SnipEdit {
    /// Does the snip own the pointer right now? Placement drivers yield to it, so a press that
    /// begins a drag cannot also place a piece.
    pub fn claims_pointer(&self) -> bool {
        self.armed || self.from.is_some() || self.pending.is_some()
    }

    fn disarm(&mut self) {
        self.armed = false;
        self.from = None;
    }
}

/// The rectangle with its corners in order, whichever way the drag went.
fn rect_between(a: Vec2, b: Vec2) -> [f32; 4] {
    [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)]
}

/// The picture's pixel rectangle. `rect` is the drag in surface pixels, which the pointer reports and which is already physical, so it is rounded once and never scaled again.
fn picture_px(rect: [f32; 4]) -> [i64; 4] {
    rect.map(|v| v.round() as i64)
}

/// A surface rectangle in the window's logical pixels: the surface is the logical size times the scale factor.
///
/// **The note writes no window rectangle**, because a note has no record of its own; this stays because the
/// snip crate's coordinate rule is the editor's answer for a rectangle in logical pixels, and the unit test
/// below pins it — so it is compiled only for that test.
#[cfg(test)]
fn logical_px(surface: [f32; 4], scale: f32) -> [f32; 4] {
    surface.map(|v| v / scale)
}

/// Is a point inside a rectangle, edges included? Both are in surface pixels.
fn under(rect: [f32; 4], at: Vec2) -> bool {
    at.x >= rect[0] && at.x <= rect[2] && at.y >= rect[1] && at.y <= rect[3]
}


/// `Cmd+\` arms the snip, and pressed again it disarms. Escape disarms while no note is open.
pub fn snip_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<Live>,
    mut snip: ResMut<SnipEdit>,
    mut state: ResMut<EditorState>,
    words: Res<Words>,
    // **The project, because the key dispatches an operation and the operation is logged**
    // (2026-11-03, #224). Without it the context had no root, `ops::dispatch` could not append its
    // line, `take_back` reported a refusal — and the status painted a red
    // *"the operation could not be logged, so nothing was changed: no project is open, so there is
    // nowhere to write the log."* over the editor on every `Cmd+\`. Measured on the 2026-11-03
    // hero recording: the banner is on every frame after the key, and the tool **was** armed, so
    // the sentence was false in both halves. Every other key path that dispatches an operation
    // carries the project the same way (`editor::environment_key`, `set_yaw`, `set_tip`).
    project: Option<Res<crate::project::Project>>,
) {
    if keys::just_pressed(&keyboard, *live, Action::Snip) {
        // **The key dispatches the operation an agent calls** (E-002, #129). `snip_arm` owns the toggle;
        // this carries the view in and applies the answer. A drag in progress is cancelled first, which
        // is the key's own business and not a value an agent can hold.
        if snip.from.is_some() {
            snip.disarm();
        }
        let open = snip.armed;
        let mut ctx = crate::ops::Ctx {
            project: project.as_deref().cloned(),
            source: crate::ops::Source::Human,
            session: crate::ops::session_id(),
            view: Some(crate::ops_view::View { snip_armed: open, ..Default::default() }),
            ..crate::ops::Ctx::default()
        };
        let outcome = crate::ops::dispatch(&mut ctx, "snip_arm", &serde_json::json!({}));
        if let Some(view) = ctx.view {
            snip.armed = view.snip_armed;
        }
        match outcome {
            Ok(crate::ops::Applied::Done { outcome, .. }) => state.status.note(outcome.summary),
            Ok(crate::ops::Applied::Refused(e)) | Err(e) => state.status.problem(e.0),
        }
        return;
    }
    if (snip.armed || snip.from.is_some()) && keyboard.just_pressed(KeyCode::Escape) {
        snip.disarm();
        state.status.note(words.text(CANCELLED).to_owned());
    }
}

/// A press begins the rectangle and a release ends it. Releasing too small a rectangle is a
/// refusal, in the problem slot, and the snip stays armed so the person can drag again.
pub fn snip_pointer(
    pointer: Res<Pointer>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut snip: ResMut<SnipEdit>,
    mut state: ResMut<EditorState>,
) {
    if !snip.armed && snip.from.is_none() {
        return;
    }
    let Some(here) = pointer.0 else {
        // The pointer has left the window. A button that comes up out there ends the drag, with no
        // picture, and the snip stays armed so the person can drag again inside the window.
        if snip.from.is_some() && mouse.just_released(MouseButton::Left) {
            snip.from = None;
            state.status.problem(
                "the drag ended outside the window, so nothing was snipped. Drag again inside the window."
                    .to_owned(),
            );
        }
        return;
    };
    if snip.from.is_none() {
        if mouse.just_pressed(MouseButton::Left) {
            snip.from = Some(here);
        }
        return;
    }
    if !mouse.just_released(MouseButton::Left) {
        return;
    }
    let Some(from) = snip.from.take() else {
        return;
    };
    let rect = rect_between(from, here);
    if rect[2] - rect[0] < MIN_SIDE_PX || rect[3] - rect[1] < MIN_SIDE_PX {
        state.status.problem(
            "that area is too small to be a picture, so nothing was snipped. Drag a wider rectangle."
                .to_owned(),
        );
        return;
    }
    snip.armed = false;
    snip.pending = Some(Pending {
        rect,
        release: here,
        note: String::new(),
    });
}

/// While a note is open, every key belongs to it. Enter confirms, Escape cancels and writes
/// nothing, and the rest edit the line.
pub fn snip_note_keys(
    mut events: MessageReader<KeyboardInput>,
    mut snip: ResMut<SnipEdit>,
    mut state: ResMut<EditorState>,
    words: Res<Words>,
) {
    if snip.pending.is_none() {
        // Drain before leaving, as `pin_reason_keys` does, so the key that opened the note is not
        // read as its first character next frame.
        events.clear();
        return;
    }
    for event in events.read() {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                snip.confirmed = snip.pending.take();
                return;
            }
            Key::Escape => {
                snip.pending = None;
                state.status.note(words.text(CANCELLED).to_owned());
                return;
            }
            Key::Backspace => {
                if let Some(p) = snip.pending.as_mut() {
                    p.note.pop();
                }
            }
            Key::Space => {
                if let Some(p) = snip.pending.as_mut()
                    && p.note.chars().count() < NOTE_CAP
                {
                    p.note.push(' ');
                }
            }
            Key::Character(c) => {
                if let Some(p) = snip.pending.as_mut() {
                    for ch in c.chars().filter(|ch| !ch.is_control()) {
                        if p.note.chars().count() < NOTE_CAP {
                            p.note.push(ch);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Every placement, and every stamped row, whose viewport point is inside `rect`, as a snip lists
/// them. A stamped row is listed under its row id with the stamp it belongs to, because the stamp
/// is what an agent acts on (`stamp_remove` takes it).
pub fn placements_under(
    rect: [f32; 4],
    cam: &Camera,
    cam_tf: &GlobalTransform,
    placed: &Query<(&Placement, &GlobalTransform)>,
    stamped: &Query<(&StampedPiece, &GlobalTransform)>,
) -> Vec<PlacedIn> {
    let inside = |at: Vec3| {
        cam.world_to_viewport(cam_tf, at)
            .is_ok_and(|p| under(rect, p))
    };
    let mut out = Vec::new();
    for (placement, tf) in placed {
        if inside(tf.translation()) {
            out.push(PlacedIn {
                id: placement.0.clone(),
                world: tf.translation().to_array(),
                stamp: None,
            });
        }
    }
    for (piece, tf) in stamped {
        if inside(tf.translation()) {
            out.push(PlacedIn {
                id: piece.row.clone(),
                world: tf.translation().to_array(),
                stamp: Some(piece.stamp.clone()),
            });
        }
    }
    out
}

/// **A confirmed snip becomes a note**: a `note_add` draft on one `Region` anchor, with the picture of
/// that region attached (#710).
///
/// The rectangle the person dragged is in window pixels; the anchor is the same rectangle on the map,
/// in metres, so an agent works the ground the picture is of. The picture is the window's crop of that
/// rectangle, written beside the note's notes file and named on the note, so **one note is the whole
/// record** — the rectangle, the words and the picture — and `target/loop/captures/snips/` holds nothing.
///
/// **One picture and no second record.** The crop goes through [`dark_factory_snip::crop_png`], the same
/// code `blueprint_snip` uses, so no `.json` is written beside it: the note is where the words, the
/// rectangle and the picture's path live, and a record file beside the picture would be a second answer
/// to "what did the person ask" — the thing this issue deletes.
///
/// **The note is a registered operation.** The picture lands after the confirm, a frame or more later,
/// because the renderer captures asynchronously; when it lands the editor dispatches `note_add`, the
/// same call a pick makes and an agent makes, so the snip is one line in the log and one `Cmd+Z`. A
/// headless editor ([`CanRender`] false) is refused before anything is asked of the renderer.
#[allow(clippy::too_many_arguments)]
pub fn snip_commit(
    mut snip: ResMut<SnipEdit>,
    mut state: ResMut<EditorState>,
    mut project: Option<ResMut<Project>>,
    mut open: Option<ResMut<OpenMap>>,
    can_render: Option<Res<CanRender>>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<MainCamera>>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    // **What stands in the rectangle**, placements and stamped rows alike, so a note over a stamp names
    // its rows (B-031): the picture is of the window, and the pieces recorded with it are the same list a
    // snip used to keep.
    placed: Query<(&Placement, &GlobalTransform)>,
    stamped: Query<(&StampedPiece, &GlobalTransform)>,
    mut commands: Commands,
) {
    let Some(pending) = snip.confirmed.take() else {
        return;
    };
    // **A picture is of the window**, so no window is no picture; the check is the refusal's, and the
    // value itself is not read (the readback carries the picture).
    if window.is_none() {
        state.status.problem("there is no window to take a picture of; nothing was saved.".to_owned());
        return;
    }
    let (Some(project), Some(open)) = (project.as_deref_mut(), open.as_deref_mut()) else {
        state.status.problem("no project is open, so nothing was saved.".to_owned());
        return;
    };
    if !can_render.is_some_and(|c| c.0) {
        state.status.problem(
            "this editor has no render world, so no picture could be taken; nothing was saved.".to_owned(),
        );
        return;
    }
    let r = pending.rect;
    let physical = picture_px(r);

    // **The rectangle on the map**: the two corners the drag covered, in map metres. A rectangle whose
    // corners could not be put on the ground is a drag over the sky, and there is no region to note.
    let Some(camera) = camera.as_deref() else {
        state.status.problem("the Map camera has no viewport yet, so there is no ground to note.".to_owned());
        return;
    };
    let (cam, cam_tf) = *camera;
    let (Some(a), Some(b)) = (cursor_ground(Some(Vec2::new(r[0], r[1])), cam, cam_tf), cursor_ground(Some(Vec2::new(r[2], r[3])), cam, cam_tf)) else {
        state.status.problem("the rectangle is not over the ground, so there is no region to note; nothing was saved.".to_owned());
        return;
    };
    let (a, b) = (open.map.to_map_space((a.x, a.z)), open.map.to_map_space((b.x, b.z)));
    let rect = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];

    let notes_path = blueprint_model::notes::path_for_map(&open.map_path);
    let Some(dir) = notes_path.parent().map(|p| p.to_path_buf()) else {
        state.status.problem("the notes file has no folder to hold a picture.".to_owned());
        return;
    };
    let taken_at_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let stem = format!("note-picture-{taken_at_ms}");
    let text = pending.note;
    let root: PathBuf = project.root.clone();
    let camera_view = CameraView { translation: cam_tf.translation().to_array(), forward: cam_tf.forward().as_vec3().to_array() };
    // **The pieces the rectangle covers**, taken here, where the camera and the two queries are: the
    // readback's observer may run a frame later and holds no world of its own.
    let covered = placements_under(r, cam, cam_tf, &placed, &stamped);

    commands.spawn(Screenshot::primary_window()).observe(
        move |shot: On<ScreenshotCaptured>,
              mut state: ResMut<EditorState>,
              mut project: Option<ResMut<Project>>,
              mut open: Option<ResMut<OpenMap>>,
              mut ledger: Option<ResMut<crate::turn_ledger::TurnLedger>>| {
            let Ok(dynamic) = shot.image.clone().try_into_dynamic() else {
                state.status.problem("the capture cannot become a picture; nothing was saved.".to_owned());
                return;
            };
            // **The whole window as a PNG, then the rectangle cut from it**, both through the snip
            // crate: `cuto` is the one encoder and `crop_png` the one cut, so the bytes on disk are the
            // bytes `blueprint_snip` would write for the same rectangle.
            let crop = match dark_factory_snip::window_crop(&dynamic, physical) {
                Ok(crop) => crop,
                Err(e) => {
                    state.status.problem(e);
                    return;
                }
            };
            // **One file, written the one way a project file reaches the disk**
            // ([`blueprint_model::atomic_file::write_new`]): a reader sees the old bytes or the new,
            // never half, and the name is taken through `link(2)` so an earlier picture is refused
            // rather than replaced — the check and the write are one call, not two.
            let at = dir.join(format!("{stem}.png"));
            if let Err(e) = blueprint_model::atomic_file::write_new(&at, &crop.png) {
                let why = if e.kind() == std::io::ErrorKind::AlreadyExists {
                    format!("{} already exists, so nothing was saved.", at.display())
                } else {
                    format!("could not write {}: {e}; nothing was saved.", at.display())
                };
                state.status.problem(why);
                return;
            }
            let picture = at.strip_prefix(&root).unwrap_or(&at).display().to_string().replace('\\', "/");
            let anchors = vec![blueprint_model::notes::Anchor::change(blueprint_model::notes::Subject::Region { rect })];
            let params = serde_json::json!({
                "anchors": anchors,
                "text": text,
                "picture": picture,
                "camera": [camera_view.translation[0], camera_view.translation[1], camera_view.translation[2], 0.0, 0.0],
            });
            // **The one door every note takes**: the same `note_add` a pick and an agent dispatch, so the
            // snip is one line in the log and one `Cmd+Z`.
            let (Some(project), Some(open)) = (project.as_deref_mut(), open.as_deref_mut()) else {
                state.status.problem("the project closed before the picture landed; nothing was saved.".to_owned());
                return;
            };
            crate::editor::dispatch_note(Some(project), open, &mut state, "note_add", params, "snip a region");
            if let Some(ledger) = ledger.as_mut() {
                ledger.note_pictured(&text, &picture, &covered, rect, &root);
            }
        },
    );
}

/// The one overlay the snip draws. The view `snip` (`views/snip.yaml`) stands on this root, and the mark's hook dresses it.
#[derive(Component, Default)]
#[component(on_add = crate::view_widgets::snip::dress_the_rect)]
pub struct SnipOverlay;

/// The view the drag and the note are drawn with.
const VIEW: &str = "snip";

/// Marks the mount the snip's view stands in, so it is found and taken down.
#[derive(Component)]
pub struct SnipMount;

/// The rectangle the overlay draws now, in window px, or nothing when no snip is shown.
fn drawn_rect(snip: &SnipEdit, pointer: &Pointer) -> Option<[f32; 4]> {
    match (&snip.pending, snip.from, pointer.0) {
        (Some(p), _, _) => Some(p.rect),
        (None, Some(from), Some(here)) => Some(rect_between(from, here)),
        _ => None,
    }
}

/// The label the overlay says now: the note being typed over the box, or the hint while the drag runs.
fn label_of(snip: &SnipEdit, words: &Words) -> String {
    match &snip.pending {
        Some(p) => words.format(NOTE_LABEL, &[("note", p.note.as_str())]),
        None => words.text(DRAG_LABEL).to_owned(),
    }
}

/// What the view reads: whether a snip is shown, its rectangle in logical px, and its label.
fn snip_state(snip: Res<SnipEdit>, pointer: Res<Pointer>, ui_scale: Res<UiScale>, words: Res<Words>) -> serde_json::Value {
    let Some(rect) = drawn_rect(&snip, &pointer) else {
        return serde_json::json!({"shown": false, "label": "", "rect": {"left": 0.0, "top": 0.0, "width": 0.0, "height": 0.0}});
    };
    let scale = ui_scale.0;
    serde_json::json!({
        "shown": true,
        "label": label_of(&snip, &words),
        "rect": {
            "left": chrome::overlay_px(rect[0], scale),
            "top": chrome::overlay_px(rect[1], scale),
            "width": chrome::overlay_px(rect[2] - rect[0], scale),
            "height": chrome::overlay_px(rect[3] - rect[1], scale),
        },
    })
}

/// **Mounts the snip's view while a snip is shown, and takes it down the frame none is**, so the rectangle is gone before the frame a
/// capture reads. It runs after the systems that change the snip, so the frame a note is confirmed the overlay is already gone.
pub fn snip_overlay(mut commands: Commands, snip: Res<SnipEdit>, pointer: Res<Pointer>, mounted: Query<Entity, With<SnipMount>>) {
    if drawn_rect(&snip, &pointer).is_none() {
        for entity in &mounted {
            commands.entity(entity).try_despawn();
        }
    } else if mounted.is_empty() {
        commands.spawn((ViewRoot { view: VIEW.to_owned() }, SnipMount, crate::project_page::dialog_mount()));
    }
}

/// **While the snip is armed, no button sees the pointer.** Bevy fires a button's `Activate` on a click,
/// so a drag that starts and ends on a button would press it. Picking is off while the snip is armed and
/// back on once it is done — [`crate::picking`] is the one writer of that setting, and this system only
/// drops the presses already in flight.
///
/// **Turning picking off is not enough on its own** — B-032. `button_on_pointer_click`
/// (`bevy_ui_widgets-0.20.0/src/button.rs:60-72`) activates a button that carries [`Pressed`] when a
/// `PointerClick` arrives, and the press that set `Pressed` may have happened *before* the snip
/// armed. Picking off stops new presses; it cannot stop a release from completing one already in
/// flight, so the person presses a button, decides mid-press to snip instead, and the button fires
/// anyway. Arming therefore also **drops every `Pressed`**, which is the state the release looks for.
/// The press the person abandoned is the press they abandoned.
fn snip_gates_picking(
    snip: Res<SnipEdit>,
    mut in_flight: Query<Entity, With<Pressed>>,
    mut commands: Commands,
) {
    // **On the frame it becomes armed, not every armed frame.** `Res::is_changed` is true once, when
    // the arming written this frame arrives; sweeping every frame would instead keep clearing
    // presses the button layer makes later, and a press started on a *disarmed* editor would never
    // finish. One clear at the transition is exactly the press the person abandoned.
    //
    // **The setting itself is `crate::picking`'s**, and that is not a detail: this system and the
    // report's both wrote `PickingSettings::is_enabled` until 2026-11-05, and whichever ran last won.
    if snip.is_changed() && snip.armed {
        crate::picking::drop_presses(&mut in_flight, &mut commands);
    }
}

/// Registers the snip. Its own plugin so the editor's `Update` tuple stays under Bevy's cap.
pub struct SnipPlugin;

impl Plugin for SnipPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::words::ensure(app);
        app.require_words(&[CANCELLED, DRAG_LABEL, NOTE_LABEL])
            .init_resource::<SnipEdit>()
            .view_mark::<SnipOverlay>("snip_overlay")
            .view_mark::<SnipLabel>("snip_label")
            .view_data_mark::<SnipRect>("snip_rect")
            .add_view_source("snip_state", snip_state)
            .add_systems(Update, snip_key.in_set(Phase::Act))
            .add_systems(Update, snip_pointer.in_set(Phase::Act).after(snip_key))
            .add_systems(Update, snip_note_keys.in_set(Phase::Text))
            .add_systems(
                Update,
                snip_commit.in_set(Phase::Text).after(snip_note_keys),
            )
            .add_systems(
                Update,
                snip_overlay
                    .after(snip_pointer)
                    .after(snip_commit)
                    .after(snip_note_keys)
                    .after(crate::view_host::sync_views),
            )
            .add_systems(Update, snip_gates_picking);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **At scale 2 the crop is the drag, in surface pixels.** The drag is `(200,120)`→`(420,260)` in
    /// logical pixels, so the surface rectangle is `[400,240,840,520]`. The crop must be that rectangle,
    /// not twice it: the surface is already physical.
    #[test]
    fn the_crop_is_the_drag_in_surface_pixels_at_scale_two() {
        let surface = rect_between(Vec2::new(400.0, 240.0), Vec2::new(840.0, 520.0));
        assert_eq!(picture_px(surface), [400, 240, 840, 520]);
    }

    /// A fractional drag rounds once, to the nearest surface pixel.
    #[test]
    fn a_fractional_drag_rounds_once() {
        assert_eq!(
            picture_px([400.4, 240.6, 840.0, 520.0]),
            [400, 241, 840, 520]
        );
    }

    /// **A placement under the drag is listed.** Its viewport point is in surface pixels, as the drag is,
    /// and the edges of the rectangle count as under it.
    #[test]
    fn a_placement_under_the_drag_is_listed() {
        let rect = [400.0, 240.0, 840.0, 520.0];
        assert!(under(rect, Vec2::new(500.0, 300.0)));
        assert!(under(rect, Vec2::new(840.0, 520.0)));
        assert!(!under(rect, Vec2::new(100.0, 100.0)));
    }

    /// **The overlay is drawn over the drag under UiScale.** The layout multiplies `Val::Px` by UiScale, so a
    /// surface pixel is `1/UiScale` of `Val::Px`, as compose.rs places its rectangles.
    #[test]
    fn the_overlay_is_divided_by_ui_scale() {
        assert!((chrome::overlay_px(440.0, 2.4) - 440.0 / 2.4).abs() < 1e-4);
        assert_eq!(chrome::overlay_px(440.0, 0.0), 440.0);
    }

    /// **The rectangle the record calls a window rectangle is in logical pixels.** A surface rectangle
    /// divided by the scale factor is what the window's logical coordinates read, so an agent that scales
    /// it back by the scale factor gets the surface rectangle again.
    #[test]
    fn the_window_rectangle_is_in_logical_pixels() {
        assert_eq!(
            logical_px([400.0, 240.0, 840.0, 520.0], 2.0),
            [200.0, 120.0, 420.0, 260.0]
        );
    }
}
