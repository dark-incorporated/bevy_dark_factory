//! **A relaunch brings back the person's workspace, camera and selection** (HC-15, #782; `docs/design/hot-chrome.md` C7).
//!
//! Until this a relaunch restarted the editor on the build the agent just made and left the person at the top of the map, with nothing
//! selected, so every Rust change cost their place. `relaunch::request` writes `<agents>/editor_dev/restore-view.yaml` and the new
//! editor's `RestoreViewPlugin` puts it back once, after the map has opened. These tests run both editors in one process: the first
//! asks for the relaunch, the second starts on the same project with the file the first left.

use crate::fixtures;
use crate::settle_support;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_dark_factory::dev_mode::DevModePlugin;
use bevy_dark_factory::editor::{EditorState, TargetLock};
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::relaunch::{self, PendingRelaunch, StartedAt};
use bevy_dark_factory::restore_view::{self, SavedView};
use bevy_dark_factory::selection::Selection;
use bevy_dark_factory::settings::TerminalAgent;
use bevy_dark_factory::terminal::Terminal;
use bevy_dark_factory::terminal_agent::{self, AgentKind, AgentSetup};
use bevy_dark_factory::view::Rig;
use bevy_dark_factory::workspace::Workspace;

/// The camera the person left: off the map's default frame in every part the pose and the zoom carry.
const FOCUS: Vec3 = Vec3::new(3.5, 0.0, -2.25);
const YAW_RAD: f32 = 0.9;
const HEIGHT_M: f32 = 7.5;
/// How close a restored camera must be: far finer than a pixel of the viewport at any zoom.
const CLOSE: f32 = 1.0e-3;

/// A project with three pieces on map `m`, and the folder an editor development agent's files are in.
struct Scratch {
    root: std::path::PathBuf,
    agents: std::path::PathBuf,
}

fn scratch(tag: &str) -> Scratch {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .place("site/wall", (2.0, 0.0))
        .place("site/wall", (4.0, 0.0))
        .build("m");
    let agents = root.join("agents");
    std::fs::create_dir_all(&agents).expect("an agents folder");
    Scratch { root, agents }
}

/// One editor in development mode on the scratch project, with the agents folder the relaunch writes to.
fn editor(scratch: &Scratch) -> App {
    let config = scratch.root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let mut app = bevy_dark_factory::harness::build_headless(&scratch.root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.insert_resource(AgentSetup { port: None, server: "/nonexistent/dark_factory_mcp".into(), files: scratch.agents.clone() });
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_plugins(DevModePlugin);
    for _ in 0..8 {
        app.update();
    }
    settle_support::settle(&mut app);
    app
}

fn view_file(scratch: &Scratch) -> std::path::PathBuf {
    scratch.agents.join("editor_dev").join(restore_view::RESTORE_VIEW_FILE)
}

/// The ids of the three placements, in map order.
fn ids(app: &App) -> Vec<String> {
    app.world().resource::<OpenMap>().map.placements.iter().map(|p| p.id.clone()).collect()
}

/// **An editor development agent's tab that has said its session**, and its token.
fn agent_tab(app: &mut App) -> String {
    let launch = terminal_agent::plan_with_model(AgentKind::EditorDev, TerminalAgent::OhMyPi, None, None, None, None, None, 0.0);
    let token = launch.post.token.clone();
    let mut terminal = app.world_mut().resource_mut::<Terminal>();
    terminal.spawn_agent(80, 24, std::path::Path::new("/tmp"), launch);
    terminal.agent_with_token_mut(&token).expect("the tab is open").session = Some("11111111-2222-3333-4444-555555555555".to_owned());
    token
}

/// **Leave the first editor as the person left it**: the camera moved, the zoom changed and two pieces selected.
fn the_person_arranges_their_place(app: &mut App, ids: &[String]) {
    {
        let mut rig = app.world_mut().resource_mut::<Rig>();
        rig.focus = FOCUS;
        rig.yaw = YAW_RAD;
        rig.goal_yaw = YAW_RAD;
        rig.height = HEIGHT_M;
    }
    assert!(bevy_dark_factory::editor::lock_on_placement(app.world_mut(), &ids[1]), "the second piece can be locked on");
    app.world_mut().resource_mut::<Selection>().restore(vec![ids[1].clone(), ids[2].clone()]);
}

/// **Ask for the relaunch the way the agent's tool does**, then hold it back: it would quit this test's process.
fn ask_for_a_relaunch(app: &mut App) {
    let token = agent_tab(app);
    // A binary built after this editor started: the test's own, against a start time of the epoch.
    app.insert_resource(StartedAt(std::time::SystemTime::UNIX_EPOCH));
    relaunch::request(app.world_mut(), &token).unwrap_or_else(|e| panic!("the relaunch was refused: {e}"));
    app.world_mut().remove_resource::<PendingRelaunch>();
}

/// **The camera, the zoom and the selection come back, and the file is gone.**
///
/// The first editor leaves the person's place and asks for a relaunch; the second starts on the same project with the file that left
/// and, once its map is open, has the same camera, the same two pieces selected with the same primary, and has deleted the file.
#[test]
fn a_relaunch_restores_the_camera_and_selection() {
    let scratch = scratch("a_relaunch_restores_the_camera_and_selection");
    let (ids, offset_before) = {
        let mut first = editor(&scratch);
        let ids = ids(&first);
        assert_eq!(ids.len(), 3, "the fixture places three pieces");
        the_person_arranges_their_place(&mut first, &ids);
        first.update();
        ask_for_a_relaunch(&mut first);
        let offset = first.world().resource::<Rig>().offset();
        (ids, offset)
    };

    let file = view_file(&scratch);
    let saved: SavedView = blueprint_model::yaml::read(&file).unwrap_or_else(|e| panic!("the relaunch left no readable view: {e}"));
    assert_eq!((saved.version, saved.workspace.as_str(), saved.map.as_deref()), (1, "map", Some("m")));
    assert_eq!(saved.selection, [ids[1].clone(), ids[2].clone()], "the selection is kept primary first");

    let second = {
        let mut second = editor(&scratch);
        settle_support::settle(&mut second);
        second
    };
    let world = second.world();
    let rig = world.resource::<Rig>();
    assert!(rig.focus.abs_diff_eq(FOCUS, CLOSE), "the camera looks where it did: {:?}", rig.focus);
    assert!(rig.offset().abs_diff_eq(offset_before, CLOSE), "the camera stands where it did: {:?} against {offset_before:?}", rig.offset());
    assert!((rig.height - HEIGHT_M).abs() < CLOSE, "the zoom is the person's: {}", rig.height);
    assert_eq!(world.resource::<TargetLock>().placement_id(), Some(ids[1].as_str()), "the primary piece is locked on");
    assert_eq!(world.resource::<Selection>().ids(), [ids[1].clone(), ids[2].clone()]);
    assert_eq!(*world.resource::<Workspace>(), Workspace::Map);
    assert!(!file.exists(), "the view is applied once and the file is deleted");
}

/// **A piece the new build does not find is dropped, and the status line names it.** The rest of the selection still comes back.
#[test]
fn a_missing_placement_is_dropped_and_named() {
    let scratch = scratch("a_missing_placement_is_dropped_and_named");
    let ids = ids(&editor(&scratch));
    let view = SavedView {
        version: restore_view::RESTORE_VIEW_VERSION,
        workspace: "map".to_owned(),
        map: Some("m".to_owned()),
        camera: restore_view::pose_of(&Rig { focus: FOCUS, yaw: YAW_RAD, goal_yaw: YAW_RAD, height: HEIGHT_M, ..Rig::default() }),
        view_height_m: HEIGHT_M,
        selection: vec![ids[0].clone(), "a_piece_the_new_build_lost".to_owned(), ids[2].clone()],
    };
    std::fs::create_dir_all(view_file(&scratch).parent().expect("a folder")).expect("the agent's folder");
    std::fs::write(view_file(&scratch), blueprint_model::yaml::to_string(&view).expect("the view encodes")).expect("the view is written");

    let second = editor(&scratch);
    let world = second.world();
    assert_eq!(world.resource::<Selection>().ids(), [ids[0].clone(), ids[2].clone()], "the pieces that are there are selected");
    let note = world.resource::<EditorState>().status.note_text().to_owned();
    assert!(note.contains("a_piece_the_new_build_lost"), "the status line names the piece it dropped: {note}");
    assert!(!view_file(&scratch).exists(), "the view is applied once and the file is deleted");
}

/// **The workspace comes back too**, through the door the keys cross, and the camera and selection are put back on the map after it.
#[test]
fn the_workspace_the_person_was_in_is_crossed_to_before_the_rest_is_put_back() {
    let scratch = scratch("the_workspace_the_person_was_in");
    let ids = ids(&editor(&scratch));
    let view = SavedView {
        version: restore_view::RESTORE_VIEW_VERSION,
        workspace: "world".to_owned(),
        map: Some("m".to_owned()),
        camera: restore_view::pose_of(&Rig { focus: FOCUS, yaw: YAW_RAD, goal_yaw: YAW_RAD, height: HEIGHT_M, ..Rig::default() }),
        view_height_m: HEIGHT_M,
        selection: vec![ids[1].clone()],
    };
    std::fs::create_dir_all(view_file(&scratch).parent().expect("a folder")).expect("the agent's folder");
    std::fs::write(view_file(&scratch), blueprint_model::yaml::to_string(&view).expect("the view encodes")).expect("the view is written");

    let mut second = editor(&scratch);
    settle_support::settle(&mut second);
    let world = second.world();
    assert_eq!(*world.resource::<Workspace>(), Workspace::World, "the workspace is the one the person left");
    assert_eq!(world.resource::<Selection>().ids(), [ids[1].clone()]);
    assert!(world.resource::<Rig>().focus.abs_diff_eq(FOCUS, CLOSE), "the camera is where it was: {:?}", world.resource::<Rig>().focus);
    assert!(!view_file(&scratch).exists(), "the view is applied once and the file is deleted");
}

/// **A view whose map never opens is given up, said, and deleted**, and a file that is not a view of this version is refused and
/// deleted: neither may wait for a later session.
#[test]
fn a_view_that_cannot_be_applied_is_refused_and_deleted() {
    let scratch = scratch("a_view_that_cannot_be_applied");
    std::fs::create_dir_all(view_file(&scratch).parent().expect("a folder")).expect("the agent's folder");
    std::fs::write(view_file(&scratch), "version: 7\nworkspace: map\n").expect("a view of another shape");
    let second = editor(&scratch);
    assert!(!view_file(&scratch).exists(), "a view this build cannot read is deleted");
    assert_eq!(second.world().resource::<Selection>().len(), 0, "and nothing was restored from it");
}

/// **The pose and the rig are inverses**, at the yaws a camera can have (the detents are quarter turns, an ease passes between them),
/// at the default elevation and at the animation bench's low ones, and with a zoom of its own.
#[test]
fn a_pose_names_the_rig_it_came_from() {
    for yaw in [-2.4_f32, -0.4, 0.0, 0.9, 1.5707964, 3.0] {
        for elevation in [0.2_f32, bevy_dark_factory::view::ISO_ELEVATION, 1.0] {
            let rig = Rig { focus: Vec3::new(-6.0, 1.5, 11.0), height: 12.0, yaw, goal_yaw: yaw, elevation };
            let back = restore_view::rig_from(&restore_view::pose_of(&rig), rig.height);
            assert!(back.focus.abs_diff_eq(rig.focus, CLOSE), "yaw {yaw} elevation {elevation}: the focus {:?}", back.focus);
            assert!(back.offset().abs_diff_eq(rig.offset(), CLOSE), "yaw {yaw} elevation {elevation}: the offset {:?} against {:?}", back.offset(), rig.offset());
            assert_eq!(back.height, rig.height);
        }
    }
}
