//! **An icon sheet saved in the checkout redraws the toolbar** (HC-17, #784; `docs/design/hot-chrome.md` C2).
//!
//! The icon sheet was `include_bytes!`. It is now the chrome file `assets/ui/icons.png`, read through `ChromeFiles`. In development
//! mode a sheet saved in the checkout replaces the image the toolbar's buttons draw **under the same `Handle`**, within the follow
//! sweep, and the file's verdict is `Applied`. A file that is not a picture, or is not whole cells of the size the names in
//! `icons.yaml` need, is refused with the last good sheet still drawn. A release reads none of it.
//!
//! The oracle is the pixels in `Assets<Image>` under the handle the buttons hold, against the PNG written to the checkout.

use std::io::Cursor;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::icons;
use bevy_dark_factory::toolbar::ToolbarAtlas;

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const SHEET: &str = "assets/ui/icons.png";

fn png(image: &image::RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// The shipped sheet with one pixel of the first cell turned: white where it was clear, clear where it was white.
fn turned_sheet() -> (Vec<u8>, Vec<u8>) {
    let mut sheet = image::load_from_memory(icons::ATLAS_PNG).expect("the shipped sheet decodes").to_rgba8();
    let was = sheet.get_pixel(0, 0).0;
    let turned = if was[3] == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 0] };
    sheet.put_pixel(0, 0, image::Rgba(turned));
    let raw = sheet.clone().into_raw();
    (png(&sheet), raw)
}

fn sheet_handle(app: &App) -> Handle<Image> {
    app.world().resource::<ToolbarAtlas>().image.clone()
}

/// The pixels the store holds under the toolbar's handle.
fn drawn(app: &App) -> Option<Vec<u8>> {
    app.world().resource::<Assets<Image>>().get(&sheet_handle(app)).and_then(|image| image.data.clone())
}

/// How many nodes draw from the sheet's handle: the toolbar's and the activity bar's icons.
fn drawn_from_the_sheet(app: &mut App) -> usize {
    let handle = sheet_handle(app);
    let world = app.world_mut();
    let mut query = world.query::<&ImageNode>();
    query.iter(world).filter(|node| node.image == handle).count()
}

fn checkout_sheet(editor: &Editor) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(SHEET)
}

#[test]
fn an_icon_sheet_saved_in_the_checkout_redraws_the_toolbar() {
    let mut editor = editor("icon_sheet_saved", true, None);
    let handle = sheet_handle(&editor.app);
    let shipped = image::load_from_memory(icons::ATLAS_PNG).expect("the shipped sheet decodes").to_rgba8().into_raw();
    assert_eq!(drawn(&editor.app), Some(shipped), "the unedited editor draws the shipped sheet");
    let buttons = drawn_from_the_sheet(&mut editor.app);
    assert!(buttons > 0, "the toolbar's buttons draw from the sheet");

    let (saved, raw) = turned_sheet();
    std::fs::write(checkout_sheet(&editor), &saved).expect("a saved sheet");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| drawn(app).as_deref() == Some(raw.as_slice()));
    assert!(seen.is_some(), "the saved sheet never reached the toolbar");
    assert_eq!(sheet_handle(&editor.app), handle, "the asset is replaced under the same handle");
    assert_eq!(drawn_from_the_sheet(&mut editor.app), buttons, "and the same buttons draw from it");

    let revision = editor.app.world().resource::<ChromeFiles>().revision(SHEET);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(SHEET, revision).expect("a verdict on the saved sheet").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved sheet is applied");
    assert_eq!(verdict.live_sha, sha256_hex(&saved), "the verdict names the content in use");

    // Bytes that are not a picture are refused by name, and the last good sheet stays drawn.
    std::fs::write(checkout_sheet(&editor), b"not a png").expect("a broken sheet");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SHEET).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(refused.is_some(), "never saw the broken sheet refused");
    let latest = editor.app.world().resource::<ChromeVerdicts>().latest(SHEET).expect("a verdict").clone();
    assert_eq!(latest.live_sha, sha256_hex(&saved), "the content in use is the last good sheet");
    assert_eq!(drawn(&editor.app), Some(raw.clone()), "the last good sheet stays drawn");

    // A picture that is not whole cells of the size the names need is refused too: the cells would be cut in the wrong places.
    let small = image::RgbaImage::new(icons::CELL, icons::CELL);
    std::fs::write(checkout_sheet(&editor), png(&small)).expect("a sheet of one cell");
    let wrong = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SHEET).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("16 x 16")))
    });
    assert!(wrong.is_some(), "never saw a one-cell sheet refused with its size");
    assert_eq!(drawn(&editor.app), Some(raw), "the last good sheet stays drawn");
}

#[test]
fn a_release_draws_the_compiled_sheet_whatever_the_checkout_holds() {
    let mut editor = editor("icon_sheet_release", false, None);
    let shipped = image::load_from_memory(icons::ATLAS_PNG).expect("the shipped sheet decodes").to_rgba8().into_raw();
    std::fs::write(checkout_sheet(&editor), turned_sheet().0).expect("a saved sheet");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| drawn(app).as_deref() != Some(shipped.as_slice()));
    assert!(moved.is_none(), "a release read a sheet from a checkout");
}
