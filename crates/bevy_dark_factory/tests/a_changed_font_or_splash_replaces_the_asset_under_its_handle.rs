//! **A changed font or splash replaces the asset under its handle** (HC-17, #784; `docs/design/hot-chrome.md` C2).
//!
//! The prose face, the terminal's face and the home's splash were `include_bytes!`. Each is now a chrome file read through
//! `ChromeFiles`. In development mode a file saved in the checkout replaces the asset the text and the home already hold a
//! handle to, within the follow sweep, and the file's verdict is `Applied`:
//!
//! - **a face** is taken out of the store and the new bytes put in a frame later, because Bevy's text pipeline registers a face
//!   the first time it sees its id and draws nothing for one put over it (`harness::install_font_in`);
//! - **the splash** is replaced in place, and only by a picture of the size the home laid its picture out for.
//!
//! A file that is not a font or a picture is refused by name and the last good asset stays. A release reads none of it.

use std::io::Cursor;
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::text::Font;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::launcher::{LauncherPlugin, SPLASH_FILE};
use bevy_dark_factory::prose::{PROSE_FONT, PROSE_FONT_FILE};
use bevy_dark_factory::terminal_view::{TERMINAL_FONT, TERMINAL_FONT_FILE};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

fn checkout_file(editor: &Editor, path: &str) -> PathBuf {
    editor.checkout.join(CRATE_DIR).join(path)
}

fn compiled_bytes(path: &str) -> Vec<u8> {
    bevy_dark_factory::chrome_files::compiled(path).unwrap_or_else(|| panic!("{path} is compiled in")).to_vec()
}

/// The bytes of the face the store holds under `handle`.
fn face(app: &App, handle: &Handle<Font>) -> Option<Vec<u8>> {
    app.world().resource::<Assets<Font>>().get(handle).map(|font| font.data.as_ref().to_vec())
}

fn latest_outcome_is_refused(app: &App, path: &str) -> bool {
    app.world().resource::<ChromeVerdicts>().latest(path).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
}

/// **One face: replaced under its handle, refused when it is not a font.** `other` is a different face than the shipped one.
fn a_face_follows_its_file(name: &str, path: &str, handle: &Handle<Font>, other: &str) {
    let mut editor = editor(name, true, None);
    let shipped = compiled_bytes(path);
    assert_eq!(face(&editor.app, handle), Some(shipped.clone()), "the unedited editor draws the shipped face");

    let replacement = compiled_bytes(other);
    assert_ne!(replacement, shipped, "the test's other face differs from the shipped one");
    std::fs::write(checkout_file(&editor, path), &replacement).expect("a saved face");
    let seen = pump_until(&mut editor.app, SHOWN_WITHIN, |app| face(app, handle).as_deref() == Some(replacement.as_slice()));
    assert!(seen.is_some(), "the saved face never reached the store under its handle");

    let revision = editor.app.world().resource::<ChromeFiles>().revision(path);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(path, revision).expect("a verdict on the saved face").clone();
    assert_eq!(verdict.outcome, ChromeOutcome::Applied, "the saved face is applied");
    assert_eq!(verdict.live_sha, sha256_hex(&replacement), "the verdict names the content in use");

    std::fs::write(checkout_file(&editor, path), b"not a font").expect("a broken face");
    let refused = pump_until(&mut editor.app, SHOWN_WITHIN, |app| latest_outcome_is_refused(app, path));
    assert!(refused.is_some(), "never saw bytes that are not a font refused");
    assert_eq!(face(&editor.app, handle), Some(replacement.clone()), "the last good face stays in the store");
    assert_eq!(editor.app.world().resource::<ChromeVerdicts>().latest(path).expect("a verdict").live_sha, sha256_hex(&replacement), "and the verdict says so");
}

#[test]
fn the_prose_face_follows_its_file() {
    a_face_follows_its_file("prose_face_follows", PROSE_FONT_FILE, &PROSE_FONT, "assets/fonts/FiraMono-Regular.ttf");
}

#[test]
fn the_terminals_face_follows_its_file() {
    a_face_follows_its_file("terminal_face_follows", TERMINAL_FONT_FILE, &TERMINAL_FONT, "assets/fonts/FiraMono-Regular.ttf");
}

// ── the splash ───────────────────────────────────────────────────────────────────────────────────

fn png(image: &image::RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// How many images in the store hold exactly `pixels`: the splash is one picture among the project cards' and the sheet's.
fn images_holding(app: &App, pixels: &[u8]) -> usize {
    app.world().resource::<Assets<Image>>().iter().filter(|(_, image)| image.data.as_deref() == Some(pixels)).count()
}

#[test]
fn the_splash_follows_its_file_at_its_own_size() {
    let mut editor = editor("splash_follows", true, None);
    // The home's plugin is not part of a stepped editor; its splash is read in `Startup` and `Update` alike.
    if !editor.app.is_plugin_added::<LauncherPlugin>() {
        editor.app.add_plugins(LauncherPlugin);
    }
    let shipped = image::load_from_memory(&compiled_bytes(SPLASH_FILE)).expect("the shipped splash decodes").to_rgba8();
    let shipped_pixels = shipped.clone().into_raw();
    let held = pump_until(&mut editor.app, SHOWN_WITHIN, |app| images_holding(app, &shipped_pixels) == 1);
    assert!(held.is_some(), "the home never held its splash: {} images match", images_holding(&editor.app, &shipped_pixels));

    let mut turned = shipped.clone();
    let was = turned.get_pixel(0, 0).0;
    turned.put_pixel(0, 0, image::Rgba([255 - was[0], 255 - was[1], 255 - was[2], 255]));
    let saved = png(&turned);
    std::fs::write(checkout_file(&editor, SPLASH_FILE), &saved).expect("a saved splash");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| images_holding(app, &turned.clone().into_raw()) == 1);
    assert!(moved.is_some(), "the saved splash never replaced the one drawn");
    assert_eq!(images_holding(&editor.app, &shipped_pixels), 0, "and it replaced it, under the same handle, rather than joining it");
    let revision = editor.app.world().resource::<ChromeFiles>().revision(SPLASH_FILE);
    let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(SPLASH_FILE, revision).expect("a verdict on the saved splash").clone();
    assert_eq!((verdict.outcome, verdict.live_sha), (ChromeOutcome::Applied, sha256_hex(&saved)), "the saved splash is applied");

    // A picture of another size would be drawn squashed in a card laid out for the first one: refused, with its size.
    std::fs::write(checkout_file(&editor, SPLASH_FILE), png(&image::RgbaImage::new(8, 8))).expect("a small splash");
    let wrong = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SPLASH_FILE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("8 x 8")))
    });
    assert!(wrong.is_some(), "never saw an 8 x 8 splash refused with its size");
    assert_eq!(images_holding(&editor.app, &turned.clone().into_raw()), 1, "the last good splash stays");

    std::fs::write(checkout_file(&editor, SPLASH_FILE), b"not a png").expect("a broken splash");
    let broken = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(SPLASH_FILE).is_some_and(|v| matches!(&v.outcome, ChromeOutcome::Refused { reason, .. } if reason.contains("does not decode")))
    });
    assert!(broken.is_some(), "never saw bytes that are not a picture refused");
    assert_eq!(images_holding(&editor.app, &turned.into_raw()), 1, "the last good splash stays");
}

#[test]
fn a_release_draws_the_compiled_faces_and_splash_whatever_the_checkout_holds() {
    let mut editor = editor("faces_release", false, None);
    std::fs::write(checkout_file(&editor, PROSE_FONT_FILE), compiled_bytes("assets/fonts/FiraMono-Regular.ttf")).expect("a saved face");
    std::fs::write(checkout_file(&editor, TERMINAL_FONT_FILE), compiled_bytes("assets/fonts/FiraMono-Regular.ttf")).expect("a saved face");
    let shipped_prose = compiled_bytes(PROSE_FONT_FILE);
    let shipped_terminal = compiled_bytes(TERMINAL_FONT_FILE);
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        face(app, &PROSE_FONT).as_deref() != Some(shipped_prose.as_slice()) || face(app, &TERMINAL_FONT).as_deref() != Some(shipped_terminal.as_slice())
    });
    assert!(moved.is_none(), "a release read a face from a checkout");
}
