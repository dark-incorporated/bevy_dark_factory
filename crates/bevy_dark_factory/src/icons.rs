//! **The editor's icon atlas** (UI-38, #232): one 16 px glyph per toolbar and panel command, in
//! `assets/ui/icons.png`, drawn white on transparent because bevy_gooey's `Icon` tints a glyph from the
//! skin (`IconTone`) and never from a number here.
//!
//! **Both the sheet and its names are chrome files** (HC-17, #784; `docs/design/hot-chrome.md` C2): the sheet is
//! `assets/ui/icons.png` and the names are `assets/ui/icons.yaml`, and the running editor reads them through
//! [`crate::chrome_files::ChromeFiles`]. In development mode a saved sheet replaces the image the toolbar draws, under the
//! same `Handle` ([`crate::toolbar::follow_the_sheet`]); a release draws the compiled copy and nothing can change it.
//! The names are the index into the sheet, so they are read once, from the compiled copy: a changed `icons.yaml` is read at
//! the next launch, and the sheet that follows it must have the geometry the compiled names give.
//!
//! The index of an icon is its place in [`ICONS`]: the sheet is [`COLUMNS`] cells wide, filled left to
//! right and top to bottom. `tools/ui/make_icons.py` draws the sheet from `icons.yaml`, and
//! `tests/every_toolbar_command_has_an_icon.rs` reads the PNG back, so a name with no art, art with no
//! name or two glyphs drawn alike fails a test rather than showing a blank button.
//!
//! An icon is named by the command it stands for (`edit.undo`, the id in [`crate::commands`]), or by
//! `panel.<id>` for a dock panel, which is not a command until the workbench (UI-30) registers them.
//! The toolbar (UI-37) takes its glyphs from [`TOOLBAR`] and a panel's tab from its `panel.` name.

use std::collections::HashSet;
use std::sync::LazyLock;

use bevy::math::UVec2;
use bevy::prelude::TextureAtlasLayout;
use serde::Deserialize;

use crate::chrome_files;

/// The sheet, as a chrome path.
pub const SHEET_FILE: &str = "assets/ui/icons.png";

/// The icons' names, as a chrome path.
pub const NAMES_FILE: &str = "assets/ui/icons.yaml";

/// **The version `icons.yaml` states**, `version: 1`.
pub const NAMES_VERSION: u32 = 1;

/// The sheet as this binary was built with it, for a caller with no world (a test that reads the pixels back). The running
/// editor reads [`SHEET_FILE`] from [`crate::chrome_files::ChromeFiles`].
pub static ATLAS_PNG: &[u8] = chrome_files::compiled_const(SHEET_FILE);

/// A glyph is this many pixels on a side.
pub const CELL: u32 = 16;

/// The sheet is this many glyphs wide.
pub const COLUMNS: u32 = 8;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamesFile {
    version: u32,
    icons: Vec<String>,
}

/// **Read `text` as the icon names**: `version: 1` and `icons:`, each name `<area>.<name>` and listed once. `Err` is the reason,
/// with the line when the reader gives one.
pub fn read_names(file: &str, text: &str) -> Result<Vec<String>, String> {
    let parsed: NamesFile = blueprint_model::yaml::from_str(text, file).map_err(|p| p.line())?;
    if parsed.version != NAMES_VERSION {
        return Err(format!("version {} is not the {NAMES_VERSION} this build reads", parsed.version));
    }
    let mut seen = HashSet::new();
    for name in &parsed.icons {
        let area_and_name = name.split_once('.').filter(|(area, rest)| {
            let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            word(area) && word(rest)
        });
        if area_and_name.is_none() {
            return Err(format!("`{name}` is not `<area>.<name>` in lower case"));
        }
        if !seen.insert(name.as_str()) {
            return Err(format!("`{name}` is listed twice"));
        }
    }
    if parsed.icons.is_empty() {
        return Err("the sheet has no icons".to_owned());
    }
    Ok(parsed.icons)
}

/// **Every icon, in sheet order**: `assets/ui/icons.yaml` as the binary was built with it. `tools/ui/make_icons.py` reads the
/// same file.
///
/// Its text is in the binary, so a failure is a build that shipped a broken list, which
/// `tests/every_compiled_chrome_file_reads_clean.rs` and `tests/every_toolbar_command_has_an_icon.rs` catch.
pub static ICONS: LazyLock<Vec<String>> =
    LazyLock::new(|| read_names(NAMES_FILE, chrome_files::compiled_text(NAMES_FILE)).unwrap_or_else(|e| panic!("the compiled {NAMES_FILE}: {e}")));

/// The commands the toolbar shows: the tool modes, undo and redo, save, and the view and capture
/// helpers. Each is a registered command and has an icon.
pub const TOOLBAR: &[&str] = &[
    "edit.undo",
    "edit.redo",
    "file.save",
    "map.fill",
    "map.remove_mode",
    "map.move_mode",
    "map.clone_mode",
    "map.run_mode",
    "map.generate",
    "view.frame",
    "tools.snip",
];

/// The atlas index of the icon named `name`.
pub fn index(name: &str) -> Option<usize> {
    ICONS.iter().position(|icon| icon == name)
}

/// The names in `names` that have no icon, in the order given: the refusal a toolbar command without
/// a glyph gets.
pub fn without_an_icon<'a>(names: &[&'a str]) -> Vec<&'a str> {
    names.iter().copied().filter(|name| index(name).is_none()).collect()
}

/// How many rows of cells the sheet has.
pub fn rows() -> u32 {
    (ICONS.len() as u32).div_ceil(COLUMNS)
}

/// **The size in pixels a sheet must have** to hold [`ICONS`]: whole cells, [`COLUMNS`] wide.
pub fn sheet_size() -> UVec2 {
    UVec2::new(COLUMNS * CELL, rows() * CELL)
}

/// How the sheet is cut up, for `bevy_gooey`'s `IconSource::Atlas { index, .. }`.
pub fn layout() -> TextureAtlasLayout {
    TextureAtlasLayout::from_grid(UVec2::splat(CELL), COLUMNS, rows(), None, None)
}
