//! **The art under a chip's words** (UX-37, #758): what the style inspector reports about the picture behind a node's text.
//!
//! Every floating chip is held to 4.5:1 by `tests/floating_chips_stay_legible_over_any_art.rs`, which composites each
//! chip's fill over pure black and pure white. Nothing measured a chip over the art a person is looking at. This reads
//! it: **one [`Screenshot::image`] of the surface, taken with the inspected chip hidden**, and from the patch of that
//! frame under the chip's words the luminance at the 1st and 99th percentile, the mean, a texture figure and a verdict.
//!
//! **Why the patch alone is enough.** Legibility of text over a textured background can be predicted from the
//! background alone (Manghisi et al. 2017, 10.1162/pres_a_00285); background variation only affects readability when the
//! text's contrast is low (Leykin and Tuceryan 2004, 10.1109/ismar.2004.22, the readable-region test this block is built
//! on); and a background moves errors, not response time (Merenda et al. 2016, 10.1109/percar.2016.7562419), which is why
//! the answer is a verdict a person reads and not a gate.
//!
//! **The patch** is the chip's text block, grown by one character height on every side. **The percentiles are of WCAG
//! relative luminance** (`bevy_gooey::relative_luminance`, 0 black to 1 white), nearest rank, over the patch's pixels.
//! **The texture figure** is the mean absolute luminance step between neighbouring pixels (horizontal and vertical): 0 is
//! a flat field, and a smooth ramp scores low where a stipple of the same range scores high, which the percentiles cannot
//! tell apart.
//!
//! **The verdict** is the chip as drawn, laid over the art's two extremes: the chip's plate (the nearest backing with
//! any alpha, over the art) and its ink (over that plate), at the 1st and at the 99th percentile as a grey of that
//! luminance, through `bevy_gooey::composite` and `bevy_gooey::contrast_ratio`, the pair the floating-chip test uses. The
//! verdict is the worse of the two ratios: [`legible`](bevy_gooey::TEXT_CONTRAST) and over, [`STRAINED_CONTRAST`] and over,
//! otherwise lost. **An opaque plate answers for itself** and the art does not reach the words; a thinned plate lets it.
//!
//! **A reading is late and hides the node.** The picture comes back one to three frames after it is asked for, and the
//! chip has to be out of it, so the chip (and the inspector's own overlay, which would otherwise be in the patch) is
//! hidden from the frame before the request until the picture lands, then put back as it was. A hidden node is not
//! drawn and is skipped by UI picking (`bevy_ui-0.20.0/src/picking_backend.rs:189`, `InheritedVisibility`), so it is
//! **not a press target** while it is gone; the block says so. A reading that has not landed in [`READ_FRAMES_MAX`]
//! frames is given up and the node is put back.
//!
//! **Asked two ways, one machine.** `editor/inspect` (development mode) starts a reading ([`begin`]) and answers
//! `art.state: reading` with a `job`; the same call with that `job` answers it ([`state_of`]) until `art.state` is
//! `done`. The View > Inspect overlay starts one when the pointer has rested on a node for [`DWELL_FRAMES`], so moving
//! across the editor does not blink every node it crosses. An editor with no renderer (a headless test) says
//! `unavailable` and hides nothing.

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::ui::{ComputedNode, UiGlobalTransform};
use serde::Serialize;

/// **The low end of the range the art is described by**, as a percentile of the patch's luminance.
pub const LOW_PERCENTILE: f32 = 1.0;

/// **The high end**, as a percentile.
pub const HIGH_PERCENTILE: f32 = 99.0;

/// **How many frames a reading waits for its picture** before the node is put back and the reading is given up. The same
/// bound `harness::CAPTURE_FRAMES` puts on any capture: a picture lands two or three frames after it is asked for, and the
/// rest is a loaded host.
pub const READ_FRAMES_MAX: u32 = 60;

/// **How many frames the pointer rests on a node before the overlay reads the art under it**, so a sweep across the
/// editor does not hide every node it crosses for a few frames: half a second at 60 Hz.
pub const DWELL_FRAMES: u32 = 30;

/// **The floor under which a verdict is no longer "strained"**: WCAG 2.1 SC 1.4.3's 3:1 for large text. The editor's type
/// is all under 18 pt, so a ratio between this and `bevy_gooey::TEXT_CONTRAST` is a chip that is hard to read, not one
/// that passes.
pub const STRAINED_CONTRAST: f32 = 3.0;

/// **The sentence the block carries about the hidden node**, so a reader of one report knows why a chip blinked.
const HIDDEN_NOTE: &str =
    "the node was hidden from the frame before the picture was asked for until it landed, and put back; while hidden it is not drawn and not a press target";

/// The verdict's words, from the best.
const WORD_LEGIBLE: &str = "legible";
const WORD_STRAINED: &str = "strained";
const WORD_LOST: &str = "lost";

/// **What a reading of one node found**, or why it has not or cannot.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ArtState {
    /// The node is hidden and the picture is on its way: ask again with this `job`.
    Reading { job: u64, note: String },
    /// The picture came back and the patch under the words was measured.
    Done {
        job: u64,
        #[serde(flatten)]
        report: Box<ArtReport>,
    },
    /// No reading can be made of this node here, and nothing was hidden: no renderer, or no words.
    Unavailable { why: String },
    /// Another reading holds the hidden node; ask again once it has landed.
    Busy { why: String },
    /// A reading was made and did not land, and the node was put back.
    Failed { job: u64, why: String },
}

/// **The art under one node's words**, as the inspector reports it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ArtReport {
    /// The patch in surface pixels, `[x0, y0, x1, y1]` with `x1` and `y1` exclusive: the text block grown by one
    /// character height, clipped to the picture.
    pub patch_px: [u32; 4],
    /// How many pixels the patch holds.
    pub pixels: u32,
    /// WCAG relative luminance at the [`LOW_PERCENTILE`], 0 to 1: the darkest the words meet.
    pub p1: f32,
    /// Relative luminance at the [`HIGH_PERCENTILE`]: the brightest.
    pub p99: f32,
    /// The patch's mean relative luminance.
    pub mean: f32,
    /// The mean absolute luminance step between neighbouring pixels, 0 for a flat field.
    pub texture: f32,
    /// The words' colour, straight-alpha sRGB `[r, g, b, a]`.
    pub ink: [f32; 4],
    /// The backing the words stand on, straight-alpha sRGB, or `None` when no node of the chip paints one.
    pub plate: Option<[f32; 4]>,
    /// How the words read over the art.
    pub verdict: Verdict,
    /// How many frames the node was hidden for.
    pub hidden_frames: u32,
    /// Why the node blinked, and that it was not a press target meanwhile.
    pub note: String,
}

/// **How the chip's words read over the art's two extremes.**
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    /// `legible`, `strained` or `lost`.
    pub word: &'static str,
    /// The worse of the two ratios, WCAG contrast.
    pub ratio: f32,
    /// Which extreme made it: `p1` or `p99`.
    pub worst: &'static str,
    /// The words' ratio where the art is as dark as its 1st percentile.
    pub at_p1: f32,
    /// The ratio where the art is as bright as its 99th percentile.
    pub at_p99: f32,
}

/// **The one reading in flight**: what was hidden, what is to be measured, and where the picture will land.
struct Active {
    job: u64,
    /// The node that was inspected.
    entity: Entity,
    /// Everything hidden for the reading, each with its visibility from before.
    hidden: Vec<(Entity, Visibility)>,
    /// The patch in surface pixels before it is clipped: `[x0, y0, x1, y1]`.
    patch: [f32; 4],
    ink: [f32; 4],
    plate: Option<[f32; 4]>,
    /// The tick the node was hidden on.
    hidden_at: u32,
    /// Whether the picture has been asked for.
    asked: bool,
    /// Where the picture lands.
    slot: Arc<Mutex<Option<Image>>>,
}

/// **The one finished reading**, kept until the next one starts, so the call that asked can ask again.
struct Finished {
    job: u64,
    entity: Entity,
    state: ArtState,
}

/// **The readings the editor makes**: at most one at a time, because one picture is read with one node hidden.
#[derive(Resource, Default)]
pub struct ArtUnder {
    /// Counts the frames this machine has run on, so a reading's age is in frames.
    ticks: u32,
    next_job: u64,
    active: Option<Active>,
    finished: Option<Finished>,
}

impl ArtUnder {
    /// Whether a node is hidden for a reading now: the overlay holds what it shows while one is.
    pub fn is_reading(&self) -> bool {
        self.active.is_some()
    }
}

/// The word for a contrast ratio.
fn word_of(ratio: f32) -> &'static str {
    if ratio >= bevy_gooey::TEXT_CONTRAST {
        WORD_LEGIBLE
    } else if ratio >= STRAINED_CONTRAST {
        WORD_STRAINED
    } else {
        WORD_LOST
    }
}

/// The sRGB grey whose WCAG relative luminance is `y`: the inverse of the transfer curve `relative_luminance` applies, so a
/// luminance read off the picture can go back through `composite` and `contrast_ratio`, which take sRGB.
fn grey_of_luminance(y: f32) -> [f32; 3] {
    let y = y.clamp(0.0, 1.0);
    let encoded = if y <= 0.003_130_8 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 };
    [encoded; 3]
}

/// **How the words read over art as dark as `p1` and as bright as `p99`.**
pub fn verdict(ink: [f32; 4], plate: Option<[f32; 4]>, p1: f32, p99: f32) -> Verdict {
    let ratio_over = |luminance: f32| {
        let art = grey_of_luminance(luminance);
        let ground = match plate {
            Some(plate) => bevy_gooey::composite([plate[0], plate[1], plate[2]], plate[3], art),
            None => art,
        };
        let words = bevy_gooey::composite([ink[0], ink[1], ink[2]], ink[3], ground);
        bevy_gooey::contrast_ratio(words, ground)
    };
    let (at_p1, at_p99) = (ratio_over(p1), ratio_over(p99));
    let (ratio, worst) = if at_p1 <= at_p99 { (at_p1, "p1") } else { (at_p99, "p99") };
    Verdict { word: word_of(ratio), ratio, worst, at_p1, at_p99 }
}

/// **The value at `percentile` of an ascending list**, nearest rank: the smallest value that at least that share of the
/// list is at or below.
fn percentile(sorted: &[f32], percentile: f32) -> f32 {
    let Some(last) = sorted.len().checked_sub(1) else { return 0.0 };
    let rank = ((percentile / 100.0) * sorted.len() as f32).ceil() as usize;
    sorted[rank.saturating_sub(1).min(last)]
}

/// **What the pixels of a patch say**: `(p1, p99, mean, texture)` from a `width` by `height` grid of relative luminances.
fn describe(luminance: &[f32], width: usize) -> (f32, f32, f32, f32) {
    let mut sorted = luminance.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mean = luminance.iter().sum::<f32>() / luminance.len().max(1) as f32;
    let height = luminance.len().checked_div(width).unwrap_or(0);
    let (mut steps, mut sum) = (0_u32, 0.0_f32);
    for y in 0..height {
        for x in 0..width {
            let here = luminance[y * width + x];
            if x + 1 < width {
                sum += (here - luminance[y * width + x + 1]).abs();
                steps += 1;
            }
            if y + 1 < height {
                sum += (here - luminance[(y + 1) * width + x]).abs();
                steps += 1;
            }
        }
    }
    let texture = if steps == 0 { 0.0 } else { sum / steps as f32 };
    (percentile(&sorted, LOW_PERCENTILE), percentile(&sorted, HIGH_PERCENTILE), mean, texture)
}

/// The channel order of a surface texel: where red, green and blue stand among its four bytes.
fn channel_order(format: bevy::render::render_resource::TextureFormat) -> Option<[usize; 3]> {
    use bevy::render::render_resource::TextureFormat as F;
    match format {
        F::Bgra8Unorm | F::Bgra8UnormSrgb => Some([2, 1, 0]),
        F::Rgba8Unorm | F::Rgba8UnormSrgb => Some([0, 1, 2]),
        _ => None,
    }
}

/// **The patch of `image` under `patch`, measured**: the luminance of every pixel (the surface's bytes are sRGB), then
/// [`describe`]. Refused when the picture is not 8-bit RGBA or BGRA, or the patch is outside it.
fn measure(image: &Image, patch: [f32; 4]) -> Result<Measured, String> {
    let size = image.texture_descriptor.size;
    let order = channel_order(image.texture_descriptor.format)
        .ok_or_else(|| format!("the picture is {:?}, not an 8-bit surface this reads", image.texture_descriptor.format))?;
    let data = image.data.as_ref().ok_or("the picture came back with no pixels")?;
    let x0 = patch[0].floor().clamp(0.0, size.width as f32) as u32;
    let y0 = patch[1].floor().clamp(0.0, size.height as f32) as u32;
    let x1 = patch[2].ceil().clamp(0.0, size.width as f32) as u32;
    let y1 = patch[3].ceil().clamp(0.0, size.height as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return Err(format!("the patch {patch:?} is outside the {} x {} picture", size.width, size.height));
    }
    let width = (x1 - x0) as usize;
    let mut luminance = Vec::with_capacity(width * (y1 - y0) as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let at = (y as usize * size.width as usize + x as usize) * 4;
            let texel = data.get(at..at + 4).ok_or("the picture is shorter than its size says")?;
            let channel = |i: usize| f32::from(texel[order[i]]) / 255.0;
            luminance.push(bevy_gooey::relative_luminance([channel(0), channel(1), channel(2)]));
        }
    }
    let (p1, p99, mean, texture) = describe(&luminance, width);
    Ok(Measured { patch_px: [x0, y0, x1, y1], pixels: luminance.len() as u32, p1, p99, mean, texture })
}

/// **What [`measure`] read**: the patch in whole pixels, how many it holds, and [`describe`]'s four figures.
struct Measured {
    patch_px: [u32; 4],
    pixels: u32,
    p1: f32,
    p99: f32,
    mean: f32,
    texture: f32,
}

/// A Bevy colour as straight-alpha sRGB.
fn srgb(colour: Color) -> [f32; 4] {
    let s = Srgba::from(colour);
    [s.red, s.green, s.blue, s.alpha]
}

/// **The text a node draws, in reading order**: itself if it has some, then its descendants'.
fn text_nodes(world: &World, entity: Entity, out: &mut Vec<Entity>) {
    if world.get::<Text>(entity).is_some_and(|text| !text.0.trim().is_empty()) {
        out.push(entity);
    }
    if let Some(children) = world.get::<Children>(entity) {
        for child in children.iter() {
            text_nodes(world, child, out);
        }
    }
}

/// **The nearest backing at or above `entity`** that paints anything.
fn plate_of(world: &World, entity: Entity) -> Option<[f32; 4]> {
    let mut at = Some(entity);
    while let Some(node) = at {
        if let Some(fill) = world.get::<BackgroundColor>(node).map(|fill| srgb(fill.0)).filter(|fill| fill[3] > 0.0) {
            return Some(fill);
        }
        at = world.get::<ChildOf>(node).map(ChildOf::parent);
    }
    None
}

/// **The chip a node belongs to**: its nearest ancestor that floats, or the node itself. The chip is what is hidden, so
/// its plate is out of the picture along with its words.
fn chip_of(world: &World, entity: Entity) -> Entity {
    let mut at = Some(entity);
    while let Some(node) = at {
        if world.get::<crate::chrome::Floats>(node).is_some() {
            return node;
        }
        at = world.get::<ChildOf>(node).map(ChildOf::parent);
    }
    entity
}

/// **One text node's character height in surface pixels**: its font size where it states one in pixels, else its own height.
fn character_height_px(world: &World, text: Entity) -> f32 {
    let node = world.get::<ComputedNode>(text);
    let scale = node.map_or(1.0, |node| 1.0 / node.inverse_scale_factor().max(f32::EPSILON));
    match world.get::<TextFont>(text).map(|font| font.font_size) {
        Some(bevy::text::FontSize::Px(px)) => px * scale,
        _ => node.map_or(0.0, |node| node.size().y),
    }
}

/// **Start a reading of the words `entity` draws**: hide the chip, and answer `reading` with the job to ask again with.
///
/// Answers `unavailable` (hiding nothing) when the editor has no renderer to read a picture from or the node draws no words,
/// and `busy` while another reading holds the hidden node.
pub fn begin(world: &mut World, entity: Entity) -> ArtState {
    if world.get_resource::<bevy::render::renderer::RenderDevice>().is_none() || world.get_resource::<crate::surface::Surface>().is_none() {
        return ArtState::Unavailable { why: "this editor draws no frames (no render device), so there is no picture to read".to_owned() };
    }
    let Some(art) = world.get_resource::<ArtUnder>() else {
        return ArtState::Unavailable { why: "the art reader is not part of this editor".to_owned() };
    };
    if let Some(active) = &art.active {
        return ArtState::Busy { why: format!("reading {} holds the hidden node; ask again once it has landed", active.job) };
    }
    let mut words = Vec::new();
    text_nodes(world, entity, &mut words);
    if words.is_empty() {
        return ArtState::Unavailable { why: "this node draws no words, so there is nothing to read the art under".to_owned() };
    }
    // The text block's projected area: the union of each text node's rect, grown by one character height.
    let mut block: Option<[f32; 4]> = None;
    let mut grow = 0.0_f32;
    for text in &words {
        let (Some(node), Some(at)) = (world.get::<ComputedNode>(*text), world.get::<UiGlobalTransform>(*text)) else { continue };
        let (centre, half) = (at.translation, node.size() / 2.0);
        let rect = [centre.x - half.x, centre.y - half.y, centre.x + half.x, centre.y + half.y];
        block = Some(block.map_or(rect, |b| [b[0].min(rect[0]), b[1].min(rect[1]), b[2].max(rect[2]), b[3].max(rect[3])]));
        grow = grow.max(character_height_px(world, *text));
    }
    let Some(block) = block else {
        return ArtState::Unavailable { why: "this node's words are not laid out yet".to_owned() };
    };
    let patch = [block[0] - grow, block[1] - grow, block[2] + grow, block[3] + grow];
    let ink = world.get::<TextColor>(words[0]).map_or([1.0; 4], |colour| srgb(colour.0));
    let plate = plate_of(world, entity);

    let mut to_hide = vec![chip_of(world, entity)];
    let overlay: Vec<Entity> = world.query_filtered::<Entity, With<crate::style_inspect::StyleInspectorRoot>>().iter(world).collect();
    to_hide.extend(overlay);
    let mut hidden = Vec::with_capacity(to_hide.len());
    for node in to_hide {
        if let Some(mut visibility) = world.get_mut::<Visibility>(node) {
            hidden.push((node, *visibility));
            *visibility = Visibility::Hidden;
        }
    }
    let Some(mut art) = world.get_resource_mut::<ArtUnder>() else {
        return ArtState::Unavailable { why: "the art reader is not part of this editor".to_owned() };
    };
    art.next_job += 1;
    let job = art.next_job;
    let hidden_at = art.ticks;
    art.finished = None;
    art.active = Some(Active { job, entity, hidden, patch, ink, plate, hidden_at, asked: false, slot: Arc::default() });
    ArtState::Reading { job, note: HIDDEN_NOTE.to_owned() }
}

/// **Where a reading stands**: the node it is about and its state, for the reading in flight or the last one that finished.
pub fn state_of(world: &World, job: u64) -> Option<(Entity, ArtState)> {
    let art = world.get_resource::<ArtUnder>()?;
    if let Some(active) = art.active.as_ref().filter(|active| active.job == job) {
        return Some((active.entity, ArtState::Reading { job, note: HIDDEN_NOTE.to_owned() }));
    }
    art.finished.as_ref().filter(|done| done.job == job).map(|done| (done.entity, done.state.clone()))
}

/// **Put back what a reading hid**, as it was.
fn restore(world: &mut World, hidden: &[(Entity, Visibility)]) {
    for (node, was) in hidden {
        if let Some(mut visibility) = world.get_mut::<Visibility>(*node) {
            *visibility = *was;
        }
    }
}

/// **Move the reading in flight along**: ask for the picture once the node has been out of one frame, and when it lands
/// measure the patch, put the node back and keep the answer. A reading that has not landed in [`READ_FRAMES_MAX`] frames is
/// put back and failed.
pub fn drive_the_art_reads(world: &mut World) {
    world.resource_scope(|world, mut art: Mut<ArtUnder>| {
        art.ticks = art.ticks.wrapping_add(1);
        let ticks = art.ticks;
        let Some(active) = art.active.as_mut() else { return };
        let age = ticks.wrapping_sub(active.hidden_at);
        if !active.asked {
            // **A whole frame with the node hidden before the picture is asked for**, so the picture is of a frame drawn
            // without it whichever side of this system the node was hidden on.
            if age > 1 {
                let Some(surface) = world.get_resource::<crate::surface::Surface>().map(|s| s.image.clone()) else { return };
                let slot = active.slot.clone();
                world.spawn(Screenshot::image(surface)).observe(move |shot: On<ScreenshotCaptured>| {
                    if let Ok(mut held) = slot.lock() {
                        *held = Some(shot.image.clone());
                    }
                });
                active.asked = true;
            }
            return;
        }
        let landed = active.slot.lock().ok().and_then(|mut held| held.take());
        if landed.is_none() && age <= READ_FRAMES_MAX {
            return;
        }
        let Some(done) = art.active.take() else { return };
        restore(world, &done.hidden);
        let state = match landed.map(|image| measure(&image, done.patch)) {
            Some(Ok(Measured { patch_px, pixels, p1, p99, mean, texture })) => ArtState::Done {
                job: done.job,
                report: Box::new(ArtReport {
                    patch_px,
                    pixels,
                    p1,
                    p99,
                    mean,
                    texture,
                    ink: done.ink,
                    plate: done.plate,
                    verdict: verdict(done.ink, done.plate, p1, p99),
                    hidden_frames: age,
                    note: HIDDEN_NOTE.to_owned(),
                }),
            },
            Some(Err(why)) => ArtState::Failed { job: done.job, why },
            None => ArtState::Failed { job: done.job, why: format!("no picture came back in {READ_FRAMES_MAX} frames") },
        };
        art.finished = Some(Finished { job: done.job, entity: done.entity, state });
    });
}

/// **The block, as the overlay says it**: one line a row.
pub fn lines(state: &ArtState) -> Vec<String> {
    match state {
        ArtState::Reading { .. } => vec!["UNDER THE WORDS  reading: the node is hidden until the picture lands".to_owned()],
        ArtState::Unavailable { why } | ArtState::Busy { why } => vec![format!("UNDER THE WORDS  {why}")],
        ArtState::Failed { why, .. } => vec![format!("UNDER THE WORDS  not read: {why}")],
        ArtState::Done { report, .. } => {
            let [x0, y0, x1, y1] = report.patch_px;
            let plate = report.plate.map_or_else(|| "no plate".to_owned(), |p| format!("plate alpha {:.2}", p[3]));
            vec![
                format!(
                    "UNDER THE WORDS  {} {:.2}:1 at {}   (p1 {:.2}: {:.2}:1, p99 {:.2}: {:.2}:1)",
                    report.verdict.word, report.verdict.ratio, report.verdict.worst, report.p1, report.verdict.at_p1, report.p99, report.verdict.at_p99
                ),
                format!("  patch {x0},{y0} to {x1},{y1} ({} px)  mean {:.2}  texture {:.3}  {plate}", report.pixels, report.mean, report.texture),
                format!("  hidden {} frames to read it; not a press target meanwhile", report.hidden_frames),
            ]
        }
    }
}
