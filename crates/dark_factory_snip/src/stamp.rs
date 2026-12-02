//! **A caption under a still: which shell the picture is of** (UX-29, #750).
//!
//! A picture cannot say which shell it is of: `blueprint_state` names the scope, but a still on its own is
//! pixels, and a Look can outlive a workspace switch. An outsider reads an agent through an identifier card
//! that travels with it (Chan et al. 2024, [10.1145/3630106.3658948](https://doi.org/10.1145/3630106.3658948):
//! "We refer to the set of such additional information as an agent card"); this is the same card for the
//! shell, and the state cue is read in one glance (Molina et al. 2024,
//! [10.1016/j.jss.2024.112276](https://doi.org/10.1016/j.jss.2024.112276)).
//!
//! **The strip is applied when the file is written and never to the surface.** [`stamp_png`] pads the picture's
//! bottom by [`CAPTION_STRIP_PX`] and writes the words there, so a rectangle of the window ([`crate::crop_png`])
//! cut from the stamped file is the rectangle cut from the plain one: the strip is below every row the window had.

use image::{ImageFormat, ImageReader, Rgba, RgbaImage};
use serde_json::Value;
use std::io::Cursor;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};

/// **How many pixels the caption adds under the picture.** The one number the picture grows by.
pub const CAPTION_STRIP_PX: u32 = 22;

/// **The caption's type size**, px: a line that fits the strip with a pixel above and below.
const CAPTION_TYPE_PX: f32 = 14.0;

/// **The strip's ground and its ink**: near black under near white, a contrast far above WCAG's 4.5:1.
const STRIP_GROUND: Rgba<u8> = Rgba([16, 16, 20, 255]);
const STRIP_INK: Rgba<u8> = Rgba([235, 235, 240, 255]);

/// **A pad before the first word**, px.
const CAPTION_PAD_PX: f32 = 8.0;

/// **The editor's own mono face**, which the editor draws its chrome in, so a caption reads in the type the
/// picture above it is set in. It is the one font file in the workspace; this crate does not carry a second.
const FONT_BYTES: &[u8] = include_bytes!("../../bevy_dark_factory/assets/fonts/FiraMono-Regular.ttf");

/// **The words under a still**, read from the `blueprint_state` taken at the same moment and the picture's own
/// size: `<map> | <workspace> | <scope>[, left panel folded] | <w>x<h> px | drawn: <overlays>`.
///
/// **Refuses** a state that has no `shell` section, rather than writing a caption that says less than the
/// picture: a caption that cannot name the scope is not a caption. The overlays are `shell.drawn`, in its order,
/// so the caption and the state read one list.
pub fn caption_of(state: &Value, picture: [u32; 2]) -> Result<String, String> {
    let shell = state.get("shell").filter(|shell| shell.is_object()).ok_or("the editor's state has no `shell` section, so the picture cannot say which shell it is of")?;
    let scope = shell.get("scope").and_then(Value::as_str).ok_or("`shell.scope` is not a word")?;
    let drawn: Vec<&str> = shell
        .get("drawn")
        .and_then(Value::as_array)
        .ok_or("`shell.drawn` is not a list")?
        .iter()
        .map(|name| name.as_str().ok_or("`shell.drawn` holds something that is not a name"))
        .collect::<Result<_, _>>()?;
    let left = shell.get("left_hidden").and_then(Value::as_bool).ok_or("`shell.left_hidden` is not a boolean")?;
    let map = state.pointer("/map/name").and_then(Value::as_str).unwrap_or("no map");
    let workspace = state.pointer("/ui/workspace").and_then(Value::as_str).unwrap_or("no workspace");
    let scope = if left { format!("{scope}, left panel folded") } else { scope.to_owned() };
    let overlays = if drawn.is_empty() { "none".to_owned() } else { drawn.join(", ") };
    Ok(format!("{map} | {workspace} | {scope} | {}x{} px | drawn: {overlays}", picture[0], picture[1]))
}

/// **The picture's size**, from the PNG's own header: what a caption names.
pub fn picture_size(png: &[u8]) -> Result<[u32; 2], String> {
    let (w, h) = ImageReader::with_format(Cursor::new(png), ImageFormat::Png)
        .into_dimensions()
        .map_err(|e| format!("the editor's picture did not read as a PNG: {e}"))?;
    Ok([w, h])
}

/// **The picture, [`CAPTION_STRIP_PX`] taller, with `caption` written in the strip.**
///
/// The rows above the strip are the picture's, pixel for pixel. A caption wider than the picture is clipped
/// at its edge, not wrapped and not shrunk: the strip is one line, and the report carries the whole string.
pub fn stamp_png(png: &[u8], caption: &str) -> Result<Vec<u8>, String> {
    let picture = ImageReader::with_format(Cursor::new(png), ImageFormat::Png)
        .decode()
        .map_err(|e| format!("the editor's picture did not decode as a PNG: {e}"))?
        .into_rgba8();
    let (w, h) = picture.dimensions();
    let mut out = RgbaImage::from_pixel(w, h + CAPTION_STRIP_PX, STRIP_GROUND);
    image::imageops::replace(&mut out, &picture, 0, 0);
    write_words(&mut out, h, caption)?;
    let mut bytes = Cursor::new(Vec::new());
    out.write_to(&mut bytes, ImageFormat::Png).map_err(|e| format!("the captioned picture did not encode as a PNG: {e}"))?;
    Ok(bytes.into_inner())
}

/// **Write `caption` in the strip whose top row is `top`**, one line, vertically centred on the strip.
fn write_words(out: &mut RgbaImage, top: u32, caption: &str) -> Result<(), String> {
    let font = FontRef::try_from_slice(FONT_BYTES).map_err(|e| format!("the caption's face did not read: {e}"))?;
    let scaled = font.as_scaled(PxScale::from(CAPTION_TYPE_PX));
    let line = scaled.ascent() - scaled.descent();
    let baseline = top as f32 + (CAPTION_STRIP_PX as f32 - line) / 2.0 + scaled.ascent();
    let (width, height) = out.dimensions();
    let mut x = CAPTION_PAD_PX;
    for ch in caption.chars() {
        let id = scaled.glyph_id(ch);
        let glyph = id.with_scale_and_position(PxScale::from(CAPTION_TYPE_PX), point(x, baseline));
        x += scaled.h_advance(id);
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let bounds = outline.px_bounds();
        outline.draw(|gx, gy, coverage| {
            let (px, py) = (bounds.min.x as i64 + i64::from(gx), bounds.min.y as i64 + i64::from(gy));
            if px < 0 || py < i64::from(top) || px >= i64::from(width) || py >= i64::from(height) {
                return;
            }
            let at = out.get_pixel_mut(px as u32, py as u32);
            for channel in 0..3 {
                let (ground, ink) = (f32::from(STRIP_GROUND.0[channel]), f32::from(STRIP_INK.0[channel]));
                at.0[channel] = (ground + (ink - ground) * coverage.clamp(0.0, 1.0)).round() as u8;
            }
        });
        if x >= width as f32 {
            break;
        }
    }
    Ok(())
}
