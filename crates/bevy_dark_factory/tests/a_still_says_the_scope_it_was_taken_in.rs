//! **A still says the scope it was taken in** (UX-29, #750).
//!
//! A picture cannot say which shell it is of: `blueprint_state` had no field for Look, and `blueprint_capture_still`
//! returned a fingerprint of the bytes, which proves two stills are the same picture and names no scope. `ShellView` is
//! session state, so a Look can outlive a workspace switch, and an agent could not read that the chrome was gone.
//!
//! An outsider reads an agent through an identifier card that travels with it (Chan et al. 2024,
//! 10.1145/3630106.3658948: "We refer to the set of such additional information as an agent card"); this is the same
//! card for the shell, and the state cue is read in one glance (Molina et al. 2024, 10.1016/j.jss.2024.112276).
//!
//! **What these tests read**: `blueprint/state`'s `shell`, as an agent reads it, and the file the capture tool writes —
//! [`dark_factory_snip::stamp_png`] of a picture the size of the editor's surface, captioned by
//! [`dark_factory_snip::caption_of`] from the state taken at the same moment. The picture is painted here rather than
//! rendered: what is held is the strip's size and the words in it, and a frame the GPU drew would add nothing to either.

use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy::prelude::*;
use image::RgbaImage;
use serde_json::Value;

use bevy_dark_factory::shell_view::ShellView;

use crate::fixtures;

/// The window the stills are taken at, in the surface's own texels.
const WINDOW: (u32, u32) = (1600, 1000);

/// **The strip the caption adds**, as the issue states it: 22 px, written out here rather than read from the code.
const STRIP_PX: u32 = 22;

/// One frame of the test clock, seconds: 60 Hz.
const FRAME: f32 = 1.0 / 60.0;

/// A rectangle of the window, `[x0, y0, x1, y1]`, wholly inside the picture and clear of the strip.
const SNIP_RECT: [i64; 4] = [40, 60, 400, 300];

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).side(64.0).descriptor("bed", "alpha").place("bed", (-28.0, -28.0)).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app
}

/// Frames for a fold, a collapse and the layout they make to land.
fn settle(app: &mut App) {
    for _ in 0..30 {
        app.update();
    }
}

fn state(app: &mut App) -> Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get("blueprint/state").cloned() else {
        panic!("no method `blueprint/state` is registered");
    };
    app.world_mut().run_system_with(id, Some(serde_json::json!({}))).unwrap_or_else(|e| panic!("blueprint/state: {e:?}")).unwrap_or_else(|e| panic!("blueprint/state: {e:?}"))
}

/// **A picture the size of the surface**, painted with a pattern no row of which equals another, so a strip that
/// overwrote or shifted a row would change the crop.
fn the_surface() -> Vec<u8> {
    let picture = RgbaImage::from_fn(WINDOW.0, WINDOW.1, |x, y| image::Rgba([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, image::ImageFormat::Png).unwrap_or_else(|e| panic!("the painted surface must encode: {e}"));
    bytes.into_inner()
}

fn size_of(png: &[u8]) -> [u32; 2] {
    dark_factory_snip::picture_size(png).unwrap_or_else(|e| panic!("{e}"))
}

/// **The file the capture tool writes** for this moment: the surface, stamped with the caption read from the state.
fn written(app: &mut App) -> (Value, String, Vec<u8>) {
    let state = state(app);
    let plain = the_surface();
    let caption = dark_factory_snip::caption_of(&state, size_of(&plain)).unwrap_or_else(|e| panic!("the state must caption a still: {e}"));
    let file = dark_factory_snip::stamp_png(&plain, &caption).unwrap_or_else(|e| panic!("{e}"));
    (state, caption, file)
}

fn names(list: &Value) -> Vec<String> {
    list.as_array().unwrap_or_else(|| panic!("{list} is a list")).iter().map(|n| n.as_str().unwrap_or_else(|| panic!("{n} is a name")).to_owned()).collect()
}

/// Work with the left panel folded, then Look: the issue's own two cells.
fn work_then_look(app: &mut App) -> [(Value, String, Vec<u8>); 2] {
    app.world_mut().resource_mut::<ShellView>().left_hidden = true;
    settle(app);
    let work = written(app);
    app.world_mut().resource_mut::<ShellView>().left_hidden = false;
    app.world_mut().resource_mut::<ShellView>().zen = true;
    settle(app);
    let look = written(app);
    [work, look]
}

/// **Each written file is exactly 22 px taller than the surface**, in Work with the left panel folded and in Look.
#[test]
fn each_written_still_is_the_strip_taller_than_the_surface() {
    let mut app = editor("still_strip");
    for (state, _, file) in work_then_look(&mut app) {
        assert_eq!(size_of(&file), [WINDOW.0, WINDOW.1 + STRIP_PX], "the file for the scope {} is {STRIP_PX} px taller than the {}x{} surface", state["shell"]["scope"], WINDOW.0, WINDOW.1);
    }
}

/// **The caption names the scope, the workspace and the drawn overlays, and its overlays are `shell.drawn`.**
#[test]
fn the_caption_names_the_scope_the_workspace_and_what_is_drawn() {
    let mut app = editor("still_caption");
    let [(work_state, work, _), (look_state, look, _)] = work_then_look(&mut app);

    assert_eq!(work_state["shell"]["scope"], "work", "the first cell is Work: {}", work_state["shell"]);
    assert_eq!(work_state["shell"]["left_hidden"], true, "with the left panel folded: {}", work_state["shell"]);
    assert_eq!(look_state["shell"]["scope"], "look", "the second is Look: {}", look_state["shell"]);

    for (state, caption) in [(&work_state, &work), (&look_state, &look)] {
        let scope = state["shell"]["scope"].as_str().unwrap_or_default();
        let workspace = state["ui"]["workspace"].as_str().unwrap_or_default();
        assert!(!workspace.is_empty(), "the state names a workspace: {}", state["ui"]);
        assert!(caption.contains(scope), "the caption names the scope {scope:?}: {caption:?}");
        assert!(caption.contains(workspace), "the caption names the workspace {workspace:?}: {caption:?}");
        let drawn = names(&state["shell"]["drawn"]);
        let said = if drawn.is_empty() { "none".to_owned() } else { drawn.join(", ") };
        assert!(caption.ends_with(&format!("drawn: {said}")), "the caption's overlays are `shell.drawn` {drawn:?}, read at the same moment: {caption:?}");
    }
    assert_ne!(work, look, "two scopes make two captions");
    let in_look = names(&look_state["shell"]["drawn"]);
    for overlay in ["workspace mark", "art share", "compass"] {
        assert!(in_look.iter().any(|n| n == overlay), "Look draws the {overlay}: {in_look:?}");
    }
    let in_work = names(&work_state["shell"]["drawn"]);
    assert!(!in_work.iter().any(|n| n == "workspace mark"), "Work draws no workspace mark: {in_work:?}");
}

/// **The strip is under the window and never in it**: a rectangle cut from the written file is the rectangle cut from a
/// still taken without the stamp, byte for byte — which is what keeps `blueprint_snip`'s rects and the pinned Look rects
/// where they were.
#[test]
fn a_snip_of_the_stamped_file_is_byte_identical_to_one_without_the_stamp() {
    let mut app = editor("still_snip");
    for (_, _, file) in work_then_look(&mut app) {
        let plain = dark_factory_snip::crop_png(&the_surface(), SNIP_RECT).unwrap_or_else(|e| panic!("{e}"));
        let stamped = dark_factory_snip::crop_png(&file, SNIP_RECT).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(stamped.size, plain.size, "the same rectangle is the same size");
        assert_eq!(stamped.png, plain.png, "the same rectangle is the same pixels, with or without the stamp under the window");
    }
}

/// **`shell` says what the shell folded and what it draws**, and Look gives the art the whole window.
#[test]
fn the_state_reads_the_shell() {
    let mut app = editor("still_state");
    let [(work, _, _), (look, _, _)] = work_then_look(&mut app);

    let folded_in_work = names(&work["shell"]["folded"]);
    assert!(folded_in_work.iter().any(|n| n == "left dock"), "Work with the left panel folded names the left dock: {folded_in_work:?}");
    assert!(!folded_in_work.iter().any(|n| n == "right dock"), "and leaves the right one: {folded_in_work:?}");
    let folded_in_look = names(&look["shell"]["folded"]);
    for part in ["menu bar", "chrome bar", "workspace strip", "toolbar", "status band", "left dock", "right dock"] {
        assert!(folded_in_look.iter().any(|n| n == part), "Look folds the {part}: {folded_in_look:?}");
    }
    assert!(work["shell"]["fixed_chrome_px"].as_f64().unwrap_or(0.0) > 0.0, "Work keeps bands: {}", work["shell"]);
    assert_eq!(look["shell"]["fixed_chrome_px"].as_f64(), Some(0.0), "Look keeps none: {}", look["shell"]);

    // **The art's net share against the measured Look value, not 0.99** (#750): the compass alone is 84 x 84 px, so the share
    // is under what the viewport's area says by at least the compass over the window's area. The window is read from the same state.
    let window = &look["rects"]["window"];
    let window_area = window[2].as_f64().unwrap_or(0.0) * window[3].as_f64().unwrap_or(0.0);
    assert!(window_area > 0.0, "the window is laid out: {window}");
    let compass_share = f64::from(84u32 * 84u32) / window_area;
    let (share, net) = (look["rects"]["art_share"].as_f64().unwrap_or(0.0), look["rects"]["art_share_net"].as_f64().unwrap_or(0.0));
    assert!(share - net >= compass_share - 1e-6, "Look's net share {net} is under its share {share} by at least the compass's {compass_share}");
}
