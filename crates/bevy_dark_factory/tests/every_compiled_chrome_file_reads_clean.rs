//! **Every compiled chrome file reads clean** (HC-04, #771; `docs/design/hot-chrome.md` C2).
//!
//! A reader that finds the compiled copy of a file broken has no last good to keep, so it panics
//! (`panic!("the compiled <path>: {e}")`). This test is what makes that panic a build that cannot be made: each file of
//! `chrome_files::COMPILED` is read by the reader of its kind — a style layer by the style sheet's own, other YAML and JSON as
//! data, an image as an image, a font by its header — and the table holds the files the series names.

use bevy_dark_factory::chrome_files::{self, COMPILED};

fn reads(path: &str, bytes: &[u8]) -> Result<(), String> {
    let ext = path.rsplit('.').next().unwrap_or_default();
    let text = || std::str::from_utf8(bytes).map_err(|e| e.to_string());
    match ext {
        "yaml" if path.starts_with("src/style/") => bevy_dark_factory::style::read_layer(path, text()?).map(|_| ()).map_err(|r| r.sentence()),
        "yaml" => blueprint_model::yaml::to_json(text()?, path).map(|_| ()).map_err(|p| p.line()),
        "json" => serde_json::from_str::<serde_json::Value>(text()?).map(|_| ()).map_err(|e| e.to_string()),
        "png" => image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map(|_| ()).map_err(|e| e.to_string()),
        // A TrueType outline starts 0x00010000 (or `true`), an OpenType one `OTTO`.
        "ttf" | "otf" => match bytes.get(..4) {
            Some([0, 1, 0, 0] | b"true" | b"OTTO") => Ok(()),
            header => Err(format!("not a font header: {header:?}")),
        },
        other => Err(format!("a chrome file with the extension `{other}`")),
    }
}

#[test]
fn every_compiled_chrome_file_reads_clean() {
    let mut bad = Vec::new();
    for (path, bytes) in COMPILED {
        if let Err(why) = reads(path, bytes) {
            bad.push(format!("{path}: {why}"));
        }
    }
    assert!(bad.is_empty(), "compiled chrome that does not read:\n{}", bad.join("\n"));
}

#[test]
fn the_compiled_table_holds_what_the_series_names() {
    for path in [
        "src/style/editor.yaml",
        "src/style/theme_parchment.yaml",
        "src/style/theme_high_contrast.yaml",
        "assets/ui/icons.png",
        "assets/ui/splash.png",
        "assets/fonts/FiraMono-Regular.ttf",
        "assets/fonts/FiraMonoNerdFontMono-Regular.otf",
        "assets/fonts/FiraSans-Regular.ttf",
        "guides/first_map.json",
    ] {
        assert!(chrome_files::compiled(path).is_some_and(|b| !b.is_empty()), "{path} is compiled in");
    }
    assert!(COMPILED.windows(2).all(|w| w[0].0 < w[1].0), "the table is sorted by path, so a lookup can search it");
    assert!(COMPILED.iter().all(|(path, _)| chrome_files::is_chrome_extension(path)), "a licence text is not chrome");
}
