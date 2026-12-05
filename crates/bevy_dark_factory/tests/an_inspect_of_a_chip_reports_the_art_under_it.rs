//! **An Inspect of a chip reports the art under its words** (UX-37, #758).
//!
//! Every floating chip is held to 4.5:1 by `floating_chips_stay_legible_over_any_art`, which composites the chip's fill over
//! pure black and pure white. Nothing measured a chip over the art a person is looking at, and Inspect reported a chip's style
//! and nothing of what is behind it. `blueprint/ui_style_inspect` (and View > Inspect, its twin) now answers `art`: the patch
//! of the frame under the text block read with the chip hidden, the luminance at the 1st and 99th percentile, the mean, a
//! texture figure and a verdict (`crate::art_under`).
//!
//! **On a real device, and skipped loudly without one.** A pixel can only be read from a frame a GPU drew
//! (`harness::Device::Real`); a host with no adapter prints `SKIPPED` and says why, and the test passes having measured
//! nothing, which is the only honest thing a deviceless host can do (`a_section_cut_shows_the_floor` is built the same way).
//! It also needs `isomesh`, because the art is a carved hill, which the editor meshes through it.
//!
//! **The snow map.** A hill (a sphere of rock standing out of 2 m of soil) whose chunks are painted snow white, framed so the
//! hill fills the viewport: the Night Shift cue stands in the viewport's corner over a bright slope. The cue is the chip the
//! issue names; its words are `ShownChange`'s, the cue's "Changed" state. **The snow is the ground's base colour, not
//! `bevy_elements`' weathered cover**: the stepped harness carries none of `bevy_elements`' plugins (the binary adds them in
//! `main.rs`), so a cover would never be worn here, and what this file needs from the snow is only that it is a bright, gently
//! sloped, lit picture under the chip.
//!
//! **Where the numbers are checked.** The test hides the chip itself, reads the frame back with `harness::capture` (the
//! editor's own capture, a separate `Screenshot` from the one Inspect makes), and takes the patch's percentiles from those
//! pixels. The verdict is `bevy_gooey::contrast_ratio` of the chip's ink over its plate over the art at the worse of p1 and
//! p99 (`composite` and `contrast_ratio`, the pair `floating_chips_stay_legible_over_any_art` uses).
//!
//! **The lever** is the one that test uses: a copied sheet whose `.chrome-float` plate is a tenth opaque. An opaque plate
//! answers for itself over any art and the verdict is legible; thinned, the art reaches the words and the verdict flips.
//!
//! Sources: Manghisi et al. 2017, 10.1162/pres_a_00285 (legibility over a textured background is predicted from the
//! background); Leykin and Tuceryan 2004, 10.1109/ismar.2004.22 (background variation matters when the text's contrast is
//! low); Merenda et al. 2016, 10.1109/percar.2016.7562419 (backgrounds moved errors, not response time).

#![cfg(feature = "isomesh")]

use crate::fixtures;
use crate::settle_support;

use bevy::ecs::system::In;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_dark_factory::follow::{LookChipNode, ShownChange};
use bevy_dark_factory::harness::{self, Device};
use bevy_dark_factory::ops_brp::{UiStyleInspectParams, ui_style_inspect};
use bevy_dark_factory::shell_view::ShellView;
use bevy_dark_factory::style_inspect::classed_node_at;
use serde_json::Value;

/// **One 8-bit step of a channel**, as a fraction: how near the test's own percentile must be to the one Inspect reports.
const ONE_STEP: f32 = 1.0 / 255.0;

/// **How near the reported ratio must be to the one the test composes**, WCAG contrast.
const RATIO_TOLERANCE: f32 = 0.05;

/// **The least mean luminance the art under the chip must have to be "a bright slope"**, relative luminance: snow lit at
/// noon reads well above this, and a patch below it is the wrong picture for these assertions.
const BRIGHT_MEAN_MIN: f32 = 0.35;

/// **How many frames the picture is given to stop changing** before it is read: the camera's exposure eases toward the sky.
const STILL_ATTEMPTS: u32 = 60;

/// **How many frames separate two looks at whether the picture has stopped changing.**
const STILL_STEP_FRAMES: u32 = 10;

/// **How many frames a reading is waited for**, far past the editor's own give-up (`art_under::READ_FRAMES_MAX`), so the
/// test's bound is never the one that fires first.
const READ_WAIT_FRAMES: u32 = 400;

/// **The thinned plate's alpha**, as the sheet writes it: `#1a1a1a1a` is `0x1a / 255`, a tenth.
const THIN_PLATE_ALPHA_MAX: f32 = 0.2;

/// **The words the cue says**, its "Changed" state: the Night Shift's own receipt.
const CUE_WORDS: &str = "the Night Shift placed a wall";

/// **How far the hill stands above its soil**, metres: the top of the sphere.
const HILL_TOP_M: f32 = 10.0;

/// **The hill's radius**, metres. Wide, so its slope is gentle and fills a viewport that is `Rig::height` metres tall.
const HILL_RADIUS_M: f32 = 60.0;

/// **The viewport's height in metres** (`Rig::height`): small enough that the hill fills it to every corner, where the cue stands.
const VIEW_HEIGHT_M: f32 = 6.0;

/// **The soil the hill stands out of**, metres.
const SOIL_M: f32 = 2.0;

/// **A snow-covered hill on a map**, written as a project: the ground, the rock, and the environment file that puts snow on it.
fn snow_room(tag: &str) -> std::path::PathBuf {
    use blueprint_model::heightfield::Heightfield;
    use blueprint_model::volume::{Edit, Mode, Shape, Volume};
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).side(40.0).descriptor("site/wall", "alpha").build("m");
    let kit = root.join("assets/blueprint").join(fixtures::DEFAULT_KIT);
    std::fs::create_dir_all(kit.join("terrain")).expect("a terrain folder");
    std::fs::create_dir_all(kit.join("volume")).expect("a volume folder");
    // The ground as `a_section_cut_shows_the_floor` writes its own: 40 cells of 2 m from -40 m, so the map's whole box.
    let ground = Heightfield::flat((-40.0, -40.0), 2.0, 40, 40, SOIL_M);
    std::fs::write(kit.join("terrain/m.yaml"), blueprint_model::yaml::to_string(&ground).expect("the ground as YAML")).expect("the ground is written");
    let mut volume = Volume::default();
    volume
        .push(Edit { shape: Shape::Sphere { center: [0.0, HILL_TOP_M - HILL_RADIUS_M, 0.0], radius_m: HILL_RADIUS_M }, mode: Mode::Add, smooth_m: 0.0 })
        .expect("a hill the model takes");
    std::fs::write(kit.join("volume/m.yaml"), blueprint_model::yaml::to_string(&volume).expect("the carve list as YAML")).expect("the hill is written");
    root
}

/// **Paint every drawn chunk of the hill snow white**, and say how many were not white afterwards (none, when the chunks have
/// all arrived).
fn paint_the_hill_white(app: &mut App) {
    let world = app.world_mut();
    let mut chunks = world.query::<(&bevy_dark_factory::terrain_view::TerrainView, &MeshMaterial3d<StandardMaterial>)>();
    let handles: Vec<Handle<StandardMaterial>> =
        chunks.iter(world).filter(|(view, _)| **view == bevy_dark_factory::terrain_view::TerrainView::Volume).map(|(_, material)| material.0.clone()).collect();
    assert!(!handles.is_empty(), "the hill is drawn in chunks that wear a plain material");
    let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
    for handle in handles {
        materials.get_mut(&handle).expect("a chunk's material").base_color = Color::WHITE;
    }
}

/// **Whether every drawn chunk of the hill is white**: the staging held.
fn the_hill_is_white(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut chunks = world.query::<(&bevy_dark_factory::terrain_view::TerrainView, &MeshMaterial3d<StandardMaterial>)>();
    let handles: Vec<Handle<StandardMaterial>> =
        chunks.iter(world).filter(|(view, _)| **view == bevy_dark_factory::terrain_view::TerrainView::Volume).map(|(_, material)| material.0.clone()).collect();
    let materials = world.resource::<Assets<StandardMaterial>>();
    !handles.is_empty() && handles.iter().all(|h| materials.get(h).is_some_and(|m| m.base_color == Color::WHITE))
}

/// **The editor on a real device over the snow map, the hill framed to fill the viewport and the cue standing**; `None`
/// (said out loud) on a host with no adapter.
fn staged(tag: &str) -> Option<(App, Entity)> {
    if !harness::real_device_available() {
        eprintln!("SKIPPED: no wgpu adapter on this host, so no frame can be rendered and no art read");
        return None;
    }
    let root = snow_room(tag);
    let mut app = harness::build_stepped_at(&root, "m", None, bevy_dark_factory::tiles::Mode::default(), Device::Real).unwrap_or_else(|e| panic!("{e}"));
    // **Development mode, built by hand** (HC-06, #773): the art reader is part of the development tools, which `DevModePlugin`
    // adds. The app is on a real device, so it is already finished and `add_plugins` refuses (which `DevToolsPlugin` does for
    // its own two plugins); `DevModePlugin` is `DevMode`, `ChromeFollowPlugin` (built where the lever needs it) and
    // `DevToolsPlugin`, whose part this file needs is `StyleInspectPlugin`, the art reader's home, so it is built here.
    app.insert_resource(bevy_dark_factory::dev_mode::DevMode);
    Plugin::build(&bevy_dark_factory::style_inspect::StyleInspectPlugin, &mut app);
    settle_support::until(&mut app, "the hill drawn", |app| {
        let world = app.world_mut();
        world.query::<&bevy_dark_factory::terrain_view::Surface>().iter(world).any(|s| *s == bevy_dark_factory::terrain_view::Surface::Volume)
    });
    // **The hill is painted snow white**: every drawn chunk's base colour, which is all a carved chunk wears. Once the chunks
    // have all arrived, and checked again at the end, so a chunk meshed after the brush is a failure and not a grey patch.
    settle_support::settle(&mut app);
    paint_the_hill_white(&mut app);
    app.world_mut().resource_mut::<bevy_dark_factory::editor::MapFraming>().settle();
    {
        let mut rig = app.world_mut().resource_mut::<bevy_dark_factory::view::Rig>();
        rig.focus = Vec3::new(0.0, HILL_TOP_M, 0.0);
        rig.height = VIEW_HEIGHT_M;
    }
    app.world_mut().resource_mut::<ShellView>().zen = true;
    app.world_mut().resource_mut::<ShownChange>().name(CUE_WORDS.to_owned());
    let chip = {
        let mut found = None;
        settle_support::until(&mut app, "the Night Shift cue standing", |app| {
            let world = app.world_mut();
            found = world.query_filtered::<Entity, With<LookChipNode>>().iter(world).next();
            found.is_some_and(|chip| world.get::<ComputedNode>(chip).is_some_and(|node| node.size().min_element() > 0.0))
        });
        found.expect("the cue stands")
    };
    assert!(the_hill_is_white(&mut app), "every chunk of the hill is still snow white: a chunk meshed after the brush would be a grey patch");
    Some((app, chip))
}

/// **The chip's laid-out rectangle**, surface pixels: `[x0, y0, x1, y1]`.
fn rect_of(app: &App, node: Entity) -> [f32; 4] {
    let world = app.world();
    let (size, at) = world.get::<ComputedNode>(node).zip(world.get::<UiGlobalTransform>(node)).map(|(n, t)| (n.size(), t.translation)).expect("a laid-out node");
    [at.x - size.x / 2.0, at.y - size.y / 2.0, at.x + size.x / 2.0, at.y + size.y / 2.0]
}

/// **The chip's first word-bearing child**: the node the ink is the colour of.
fn words_of(app: &App, chip: Entity) -> Entity {
    let world = app.world();
    world.get::<Children>(chip).and_then(|kids| kids.iter().find(|kid| world.get::<Text>(*kid).is_some_and(|t| !t.0.trim().is_empty()))).expect("the cue draws words")
}

fn srgb(colour: Color) -> [f32; 4] {
    let s = Srgba::from(colour);
    [s.red, s.green, s.blue, s.alpha]
}

/// **A frame, with `chip` out of it**: the chip hidden, two frames for the hiding to be drawn, the picture read by the
/// editor's own capture, and the chip put back.
fn frame_without(app: &mut App, chip: Entity) -> Image {
    let was = *app.world().get::<Visibility>(chip).expect("a chip has a visibility");
    *app.world_mut().get_mut::<Visibility>(chip).expect("a chip has a visibility") = Visibility::Hidden;
    for _ in 0..2 {
        app.update();
    }
    let picture = harness::capture(app).unwrap_or_else(|e| panic!("{e}"));
    *app.world_mut().get_mut::<Visibility>(chip).expect("a chip has a visibility") = was;
    app.update();
    picture
}

/// **The relative luminance of each pixel of `patch`** (`[x0, y0, x1, y1]`, exclusive ends), read off the surface's
/// `Bgra8UnormSrgb` texels.
fn luminances(picture: &Image, patch: [u32; 4]) -> Vec<f32> {
    assert_eq!(picture.texture_descriptor.format, bevy::render::render_resource::TextureFormat::Bgra8UnormSrgb, "the surface's texel order");
    let width = picture.texture_descriptor.size.width as usize;
    let data = picture.data.as_ref().expect("the picture has its pixels");
    let mut out = Vec::new();
    for y in patch[1]..patch[3] {
        for x in patch[0]..patch[2] {
            let at = (y as usize * width + x as usize) * 4;
            let channel = |i: usize| f32::from(data[at + i]) / 255.0;
            out.push(bevy_gooey::relative_luminance([channel(2), channel(1), channel(0)]));
        }
    }
    out
}

/// **The value at `percentile`, interpolated between the two ranks it falls between**: a different rule from the nearest rank
/// Inspect uses, so the two agreeing is the pixels agreeing and not one function being called twice.
fn percentile(values: &[f32], percentile: f32) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let position = percentile / 100.0 * (sorted.len() - 1) as f32;
    let (below, above) = (position.floor() as usize, position.ceil() as usize);
    sorted[below] + (sorted[above] - sorted[below]) * (position - below as f32)
}

/// **The sRGB grey of a relative luminance**, by the transfer curve's inverse.
fn grey(luminance: f32) -> [f32; 3] {
    let encoded = if luminance <= 0.003_130_8 { luminance * 12.92 } else { 1.055 * luminance.powf(1.0 / 2.4) - 0.055 };
    [encoded; 3]
}

/// **How the chip reads over art of this `luminance`**: the plate over the art, the ink over the plate, and the ratio of the
/// two, through `bevy_gooey`'s own `composite` and `contrast_ratio`.
fn ratio_over(ink: [f32; 4], plate: [f32; 4], luminance: f32) -> f32 {
    let ground = bevy_gooey::composite([plate[0], plate[1], plate[2]], plate[3], grey(luminance));
    let words = bevy_gooey::composite([ink[0], ink[1], ink[2]], ink[3], ground);
    bevy_gooey::contrast_ratio(words, ground)
}

/// **Inspect the chip at its left edge** (inside its padding, where no child stands), and **wait for the picture**: the
/// answer, with `art` at its last state. Panics when the reading never leaves `reading`.
fn inspect_the_chip(app: &mut App, chip: Entity) -> Value {
    let at = rect_of(app, chip);
    let point = Vec2::new(at[0] + 1.0, (at[1] + at[3]) / 2.0);
    let mut answer = ui_style_inspect(In(UiStyleInspectParams { x: Some(point.x), y: Some(point.y), art: None, job: None }), app.world_mut())
        .unwrap_or_else(|e| panic!("inspect refused: {e}"));
    assert_eq!(answer["entity"], chip.to_string(), "the point at the chip's edge names the chip: {answer}");
    assert_eq!(answer["art"]["state"], "reading", "the picture is late, so the first answer is a reading: {}", answer["art"]);
    let job = answer["art"]["job"].as_u64().expect("a reading names its job");
    // **While it is read the chip is gone and is not a press target**: not drawn, and not what a press at its edge reaches.
    assert_eq!(*app.world().get::<Visibility>(chip).expect("a chip has a visibility"), Visibility::Hidden, "the chip is hidden while it is read");
    // The hiding reaches `InheritedVisibility`, which picking reads, on the frame after it is set.
    app.update();
    assert_ne!(classed_node_at(app.world_mut(), point), Some(chip), "a hidden chip is not under the pointer: a press there reaches what the chip covers");
    for _ in 0..READ_WAIT_FRAMES {
        app.update();
        answer = ui_style_inspect(In(UiStyleInspectParams { x: None, y: None, art: None, job: Some(job) }), app.world_mut()).unwrap_or_else(|e| panic!("{e}"));
        if answer["art"]["state"] != "reading" {
            return answer;
        }
    }
    panic!("the reading never landed in {READ_WAIT_FRAMES} frames: {}", answer["art"]);
}

/// **Step until the picture under the patch has stopped changing** (the exposure eases toward the sky), so two frames taken
/// apart are one picture.
fn until_the_picture_is_still(app: &mut App, chip: Entity) {
    let patch = rect_of(app, chip);
    let patch = [patch[0] as u32, patch[1] as u32, patch[2] as u32, patch[3] as u32];
    let mut last = f32::NAN;
    for _ in 0..STILL_ATTEMPTS {
        for _ in 0..STILL_STEP_FRAMES {
            app.update();
        }
        let picture = frame_without(app, chip);
        let now = percentile(&luminances(&picture, patch), 99.0);
        if (now - last).abs() < ONE_STEP / 4.0 {
            return;
        }
        last = now;
    }
    panic!("the picture under the cue never stopped changing in {STILL_ATTEMPTS} looks");
}

/// **The state the issue asks for**: Inspect of the cue over the snow, read, and checked against a frame the test took
/// itself. Returns the answer, the chip's ink and plate, and the test's own percentiles.
fn read_and_check(app: &mut App, chip: Entity) -> (Value, [f32; 4], [f32; 4], f32, f32) {
    until_the_picture_is_still(app, chip);
    let visibility = *app.world().get::<Visibility>(chip).expect("a chip has a visibility");
    let answer = inspect_the_chip(app, chip);
    let art = &answer["art"];
    assert_eq!(art["state"], "done", "the reading landed: {art}");
    let number = |name: &str| art[name].as_f64().unwrap_or_else(|| panic!("art.{name} is a number: {art}")) as f32;
    let patch: Vec<u32> = art["patch_px"].as_array().expect("the patch").iter().map(|v| v.as_u64().expect("a pixel") as u32).collect();
    let patch = [patch[0], patch[1], patch[2], patch[3]];

    // **The chip is back, as it was**, and the patch is the text block grown: it holds the words.
    assert_eq!(*app.world().get::<Visibility>(chip).expect("a chip has a visibility"), visibility, "the chip is put back as it was");
    let text = rect_of(app, words_of(app, chip));
    assert!(
        (patch[0] as f32) < text[0] && (patch[1] as f32) < text[1] && (patch[2] as f32) > text[2] && (patch[3] as f32) > text[3],
        "the patch {patch:?} holds the words {text:?} with room on every side"
    );
    assert_eq!(art["pixels"].as_u64(), Some(u64::from((patch[2] - patch[0]) * (patch[3] - patch[1]))), "the patch's pixel count: {art}");

    // **The frame's own figures**, from a picture the test took with the chip hidden.
    let picture = frame_without(app, chip);
    let mine = luminances(&picture, patch);
    let (p1, p99) = (percentile(&mine, 1.0), percentile(&mine, 99.0));
    let mean = mine.iter().sum::<f32>() / mine.len() as f32;
    eprintln!("art under the cue: reported p1 {:.4} p99 {:.4} mean {:.4} texture {:.4}; the frame's own p1 {p1:.4} p99 {p99:.4} mean {mean:.4}", number("p1"), number("p99"), number("mean"), number("texture"));
    let kept = fixtures::kept_picture("an_inspect_of_a_chip_reports_the_art_under_it");
    picture.clone().try_into_dynamic().expect("the frame is a picture").to_rgba8().save(&kept).expect("the frame is kept");
    assert!(mean > BRIGHT_MEAN_MIN, "the cue stands over a bright slope: the frame's mean luminance under it is {mean:.3} (frame kept at {})", kept.display());
    assert!((number("p99") - p99).abs() <= ONE_STEP, "art.p99 {} is the frame's own 99th percentile {p99} within one 8-bit step", number("p99"));
    assert!((number("p1") - p1).abs() <= ONE_STEP, "art.p1 {} is the frame's own 1st percentile {p1} within one 8-bit step", number("p1"));
    assert!((number("mean") - mean).abs() <= ONE_STEP, "art.mean {} is the frame's own mean {mean}", number("mean"));
    assert!(number("p1") <= number("mean") && number("mean") <= number("p99"), "the percentiles bracket the mean: {art}");

    // **The verdict is the chip's ink over its plate over the worse of p1 and p99.**
    let ink = srgb(app.world().get::<TextColor>(words_of(app, chip)).expect("the words have an ink").0);
    let plate = srgb(app.world().get::<BackgroundColor>(chip).expect("the chip has a plate").0);
    let expected = ratio_over(ink, plate, p1).min(ratio_over(ink, plate, p99));
    let reported = art["verdict"]["ratio"].as_f64().expect("the verdict's ratio") as f32;
    assert!((reported - expected).abs() <= RATIO_TOLERANCE, "the verdict's ratio {reported} is the chip's contrast {expected} over the worse of p1 and p99 within {RATIO_TOLERANCE}: {art}");
    let word = match expected {
        r if r >= bevy_gooey::TEXT_CONTRAST => "legible",
        r if r >= 3.0 => "strained",
        _ => "lost",
    };
    // A ratio within tolerance of a band's edge can fall on either side: the word is held only where the ratio is clear of one.
    if [bevy_gooey::TEXT_CONTRAST, 3.0].iter().all(|edge| (expected - edge).abs() > RATIO_TOLERANCE) {
        assert_eq!(art["verdict"]["word"], word, "the verdict's word for {expected:.2}:1: {art}");
    }
    (answer, ink, plate, p1, p99)
}

/// **Inspect of the cue over a bright slope reports the art under its words** (acceptance 1): the patch's 99th percentile is the
/// frame's own within one 8-bit step, and the verdict is `contrast_ratio` of the chip's ink over the worse of p1 and p99
/// within 0.05. As shipped, the cue's plate is opaque, so the verdict is legible over any art.
#[test]
fn an_inspect_of_the_cue_over_snow_reports_the_art_under_its_words() {
    let Some((mut app, chip)) = staged("art_under_snow") else { return };
    let (answer, _, plate, _, _) = read_and_check(&mut app, chip);
    assert!(plate[3] > 0.99, "the shipped cue's plate is opaque: {plate:?}");
    assert_eq!(answer["art"]["verdict"]["word"], "legible", "an opaque plate answers for itself over snow: {}", answer["art"]);
    // The block says it blinked the chip and that a press does not reach it meanwhile.
    assert!(
        answer["art"]["note"].as_str().is_some_and(|note| note.contains("not a press target")),
        "the block says the chip was hidden and not a press target: {}",
        answer["art"]
    );
}

/// **A lever sheet with the chip at 0.1 alpha flips the verdict** (acceptance 2): the same cue over the same snow reads
/// legible with its shipped plate and is no longer legible once the plate is a tenth opaque, and the new verdict is again
/// the composite of the frame the test took.
#[test]
fn a_chip_at_a_tenth_alpha_over_snow_flips_the_verdict() {
    let Some((mut app, chip)) = staged("art_under_lever") else { return };
    let (shipped, _, _, _, _) = read_and_check(&mut app, chip);
    assert_eq!(shipped["art"]["verdict"]["word"], "legible", "the shipped plate reads legible over the snow: {}", shipped["art"]);

    // **The lever**: a copied sheet whose floating plate is `#1a1a1a` at alpha 0.1, reached through the person's settings file.
    let root = app.world().resource::<bevy_dark_factory::project::Project>().root.clone();
    let checkout = checkout(&root);
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(checkout.join("settings.yaml")));
    // The copied sheet is read from the checkout, which only development mode does (HC-04, #771). `staged` is on a real
    // device, so its app is already finished and `add_plugins` refuses; `DevModePlugin` is `DevMode`, `ChromeFollowPlugin` and
    // `DevToolsPlugin`, of which `staged` has put in `DevMode` and the tools (so the art can be read), so the chrome files are
    // put in by hand here.
    Plugin::build(&bevy_dark_factory::chrome_files::ChromeFollowPlugin, &mut app);
    settle_support::until(&mut app, "the chip's plate thinned", |app| app.world().get::<BackgroundColor>(chip).is_some_and(|plate| srgb(plate.0)[3] < THIN_PLATE_ALPHA_MAX));

    let (thinned, _, plate, _, _) = read_and_check(&mut app, chip);
    assert!(plate[3] < THIN_PLATE_ALPHA_MAX, "the lever thinned the plate: {plate:?}");
    assert_ne!(thinned["art"]["verdict"]["word"], "legible", "a tenth-opaque plate lets the snow reach the words: {}", thinned["art"]);
    assert!(
        thinned["art"]["verdict"]["ratio"].as_f64().expect("a ratio") < f64::from(bevy_gooey::TEXT_CONTRAST),
        "the verdict's ratio falls under the 4.5:1 floor: {}",
        thinned["art"]
    );
}

/// **A settings file in a copied checkout** whose `.chrome-float` rule paints `#1a1a1a` at alpha 0.1 (the lever
/// `floating_chips_stay_legible_over_any_art::a_thinned_backing_is_caught_and_names_its_chip` pulls).
fn checkout(root: &std::path::Path) -> std::path::PathBuf {
    let checkout = root.join("thinned_checkout");
    let style = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n").expect("a manifest");
    let shipped = include_str!("../src/style/editor.yaml");
    assert!(shipped.contains("\".chrome-float\": {background: !Surface 3}"), "this lever edits the floating plate, so it must find it as written");
    std::fs::write(style.join("editor.yaml"), shipped.replace(".chrome-float\": {background: !Surface 3}", ".chrome-float\": {background: !Color \"#1a1a1a1a\"}"))
        .expect("the base sheet, with the plate thinned");
    std::fs::write(checkout.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    checkout
}
