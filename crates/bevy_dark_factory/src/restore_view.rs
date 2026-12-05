//! **A relaunch brings back the person's place** (`docs/design/hot-chrome.md` C7; HC-15, #782).
//!
//! A relaunch restarts the editor on the build the editor development agent just made, and until this it also lost the person's
//! workspace, camera and selection, so every Rust change cost them their place. `relaunch::request` now writes
//! `<data_dir>/agents/editor_dev/restore-view.yaml` ([`SavedView`]) before it queues the save, and [`RestoreViewPlugin`] (development
//! mode only) reads it when the new editor starts, **applies it once after the map has opened**, and deletes it.
//!
//! | what | kept as | put back by |
//! |---|---|---|
//! | the workspace | its id (`map`, `kit`, …) | the `door_open` operation, the way a key crosses a door |
//! | the map | the open map's name | nothing: the relaunch's own arguments open it; the view waits for it |
//! | the camera | [`CameraPose`] (where it stood and where it looked) and the zoom | the rig, which the map's own entry frame is then told not to redo |
//! | the selection | the placement ids, the primary first | the lock and the selection |
//!
//! **A placement the new build does not find is dropped, and the status line says which**, so a person is never left wondering why a
//! selection has fewer pieces than they left it with. A file that does not read, or a map that does not open within
//! [`RESTORE_WAIT_S`], is said and deleted, because a view that waits for ever would be applied to a later session it was not meant for.
//!
//! The undo journal of the patches the agent made (HC-11) sits beside this file and is restored with it.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use blueprint_model::feedback::CameraPose;
use serde::{Deserialize, Serialize};

use crate::editor::{EditorState, MapFraming, TargetLock};
use crate::project::OpenMap;
use crate::screen::Screen;
use crate::selection::Selection;
use crate::terminal_agent::AgentSetup;
use crate::view::Rig;
use crate::workspace::Workspace;

/// The file's name under the editor development agent's folder.
pub const RESTORE_VIEW_FILE: &str = "restore-view.yaml";
/// The file's own version; one this build does not know is refused, never guessed at.
pub const RESTORE_VIEW_VERSION: u32 = 1;
/// **How long the new editor waits for the map to open**, in seconds, before it gives the saved view up: loading a large project takes
/// a while, and a view that was never applied must not wait for a later session.
pub const RESTORE_WAIT_S: f32 = 60.0;

/// **What the person was looking at when the agent asked for a relaunch.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedView {
    pub version: u32,
    /// The workspace's id (`Workspace::id`).
    pub workspace: String,
    /// The open map's name, when a map was open.
    pub map: Option<String>,
    /// Where the map camera stood and looked.
    pub camera: CameraPose,
    /// The orthographic zoom, in metres of map the viewport's height shows. The pose has no field for it; assumed decision (HC-15).
    pub view_height_m: f32,
    /// The ids of the selected placements, the primary first.
    pub selection: Vec<String>,
}

/// **The file for the editor development agent's setup**: `<agents folder>/editor_dev/restore-view.yaml`.
pub fn path_in(setup: &AgentSetup) -> PathBuf {
    setup.files.join(crate::terminal_agent::EDITOR_DEV_DIR).join(RESTORE_VIEW_FILE)
}

/// **The camera pose of a rig**: where its camera stands (the focus and the offset) and the direction it looks (back at the focus).
pub fn pose_of(rig: &Rig) -> CameraPose {
    let offset = rig.offset();
    CameraPose { translation: (rig.focus + offset).to_array(), forward: (-offset.normalize()).to_array() }
}

/// **The rig a pose and a zoom describe**: the inverse of [`pose_of`]. The rig sits `crate::view::ISO_DISTANCE` from its focus on a
/// line through the pose, so the focus is that far along `forward`; the elevation is the angle `forward` dips below the horizontal, and
/// the yaw is how far its horizontal part is turned from the one the rig's offset has at yaw zero (a quarter turn short of north-east).
pub fn rig_from(pose: &CameraPose, view_height_m: f32) -> Rig {
    let forward = Vec3::from(pose.forward).normalize_or_zero();
    let focus = Vec3::from(pose.translation) + forward * crate::view::ISO_DISTANCE;
    let elevation = (-forward.y).clamp(-1.0, 1.0).asin();
    let yaw = (-forward.x).atan2(-forward.z) - std::f32::consts::FRAC_PI_4;
    Rig { focus, height: view_height_m, yaw, goal_yaw: yaw, elevation }
}

/// **Take the person's place from the running editor.** The map and the selection are `None` and empty when no map is open.
pub fn capture(world: &World) -> Option<SavedView> {
    let workspace = *world.get_resource::<Workspace>()?;
    let rig = world.get_resource::<Rig>()?;
    let map = world.get_resource::<OpenMap>().map(|open| open.map.name.clone());
    let selection = world.get_resource::<Selection>().map(|s| s.ids().to_vec()).unwrap_or_default();
    Some(SavedView {
        version: RESTORE_VIEW_VERSION,
        workspace: workspace.id().to_owned(),
        map,
        camera: pose_of(rig),
        view_height_m: rig.height,
        selection,
    })
}

/// **Write the person's place beside the agent's other files** (`relaunch::request` calls this before it queues anything).
pub fn save(world: &World) -> Result<PathBuf, String> {
    let setup = world.get_resource::<AgentSetup>().ok_or("this editor has no agents folder, so the view cannot be kept for the relaunch")?;
    let view = capture(world).ok_or("the editor has no workspace or camera yet, so its view cannot be kept for the relaunch")?;
    let text = blueprint_model::yaml::to_string(&view).map_err(|e| e.to_string())?;
    let path = path_in(setup);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    blueprint_model::yaml::save(&path, &text)?;
    Ok(path)
}

/// **A saved view waiting for its map**, with the time the wait started.
#[derive(Resource, Debug)]
struct RestoreView {
    view: SavedView,
    file: PathBuf,
    /// Real time at which the wait began, seconds since the app started: stamped by [`apply`] the first time it runs with the view, so
    /// `load` (which reads the file) holds no clock.
    since_s: Option<f32>,
    /// Whether the door to the saved workspace has been asked for.
    door_asked: bool,
}

/// **Read the file the relaunch left**, if there is one. Runs once, at startup, because the agents folder is inserted by `main` before the
/// first frame and a test inserts its own.
fn load(mut commands: Commands, setup: Option<Res<AgentSetup>>) {
    let Some(setup) = setup else { return };
    let file = path_in(&setup);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            error!("{}: {e}", file.display());
            return;
        }
    };
    match blueprint_model::yaml::from_str::<SavedView>(&text, &file.display().to_string()) {
        Ok(view) if view.version == RESTORE_VIEW_VERSION => {
            commands.insert_resource(RestoreView { view, file, since_s: None, door_asked: false });
        }
        Ok(view) => {
            error!("{}: version {} is not one this build reads ({RESTORE_VIEW_VERSION}), so the view is not restored", file.display(), view.version);
            remove(&file);
        }
        Err(e) => {
            error!("{}: {e}, so the view is not restored", file.display());
            remove(&file);
        }
    }
}

/// Delete the file; a failure is said, since a file left behind would be applied to a later session.
fn remove(file: &Path) {
    if let Err(e) = std::fs::remove_file(file) {
        error!("{}: {e}", file.display());
    }
}

/// **Put the saved place back, once the map it was on is open.**
fn apply(world: &mut World) {
    let now_s = world.resource::<Time<Real>>().elapsed_secs();
    let Some(mut pending) = world.get_resource_mut::<RestoreView>() else { return };
    let since_s = *pending.since_s.get_or_insert(now_s);
    let (view, file, door_asked) = (pending.view.clone(), pending.file.clone(), pending.door_asked);
    if !matches!(world.get_resource::<State<Screen>>().map(|s| *s.get()), Some(Screen::Editor)) {
        return;
    }
    let give_up = |world: &mut World, why: String| {
        warn!("{why}");
        if let Some(mut state) = world.get_resource_mut::<EditorState>() {
            state.status.note(why);
        }
        remove(&file);
        world.remove_resource::<RestoreView>();
    };
    if now_s - since_s > RESTORE_WAIT_S {
        let what = view.map.as_deref().map_or_else(|| "the saved workspace".to_owned(), |m| format!("the map {m}"));
        give_up(world, format!("the view before the relaunch was not restored: {what} did not open within {RESTORE_WAIT_S} s"));
        return;
    }
    // **The workspace first**, by the door the keys use, because crossing a door resets the view it leaves; the camera and the selection
    // wait for it.
    let Some(workspace) = Workspace::from_id(&view.workspace) else {
        give_up(world, format!("the view before the relaunch was not restored: {} is not a workspace of this build", view.workspace));
        return;
    };
    if world.get_resource::<Workspace>().copied() != Some(workspace) {
        if !door_asked {
            crate::editor::open_door(world, workspace, None);
            if let Some(mut pending) = world.get_resource_mut::<RestoreView>() {
                pending.door_asked = true;
            }
        }
        return;
    }
    // **The map**: the relaunch's own arguments open it, so the view waits for it rather than opening one.
    if let Some(name) = &view.map {
        match world.get_resource::<OpenMap>() {
            Some(open) if open.map.name == *name => {}
            _ => return,
        }
    }
    put_back(world, &view);
    remove(&file);
    world.remove_resource::<RestoreView>();
}

/// **The camera, then the selection**, and the map's own entry frame told it has been framed.
fn put_back(world: &mut World, view: &SavedView) {
    let rig = rig_from(&view.camera, view.view_height_m);
    if let Some(mut live) = world.get_resource_mut::<Rig>() {
        *live = rig;
    }
    let Some(path) = world.get_resource::<OpenMap>().map(|open| open.map_path.clone()) else { return };
    if let Some(mut framing) = world.get_resource_mut::<MapFraming>() {
        framing.note_framed(&path);
    }
    let on_the_map: Vec<String> = {
        let open = world.resource::<OpenMap>();
        view.selection.iter().filter(|id| open.map.placements.iter().any(|p| p.id == **id)).cloned().collect()
    };
    let dropped: Vec<&str> = view.selection.iter().map(String::as_str).filter(|id| !on_the_map.iter().any(|kept| kept == id)).collect();
    if let Some(primary) = on_the_map.first() {
        crate::editor::lock_on_placement(world, primary);
        if let Some(mut selection) = world.get_resource_mut::<Selection>() {
            selection.restore(on_the_map.clone());
        }
    }
    let note = if dropped.is_empty() {
        format!("restored the view from before the relaunch ({} selected)", on_the_map.len())
    } else {
        format!("restored the view from before the relaunch; dropped {} from the selection: not on the map any more", dropped.join(", "))
    };
    if let Some(mut state) = world.get_resource_mut::<EditorState>() {
        state.status.note(note);
    }
    // The lock is read by a system that holds it: nothing else is needed here, but an empty selection must also release a lock the new
    // editor started with.
    if on_the_map.is_empty()
        && let Some(mut lock) = world.get_resource_mut::<TargetLock>()
    {
        lock.release();
    }
}

/// **Brings the person's place back after a relaunch** (development mode only, added by [`crate::dev_mode::DevModePlugin`]).
pub struct RestoreViewPlugin;

impl Plugin for RestoreViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load);
        app.add_systems(Update, apply.run_if(resource_exists::<RestoreView>));
    }
}
