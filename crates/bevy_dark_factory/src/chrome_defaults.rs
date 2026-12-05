//! **The editor's defaults are chrome files** (`docs/design/hot-chrome.md` C2, HC-16, #783).
//!
//! Two kinds of default used to be Rust: what `EditorSettings` holds before a settings file lays anything over it, and the
//! dock layout each workspace opens on (`Workspace::default_layout`). Both are now YAML under `src/defaults/`, compiled into
//! the binary like every chrome file and read through [`ChromeFiles`]:
//!
//! - **`src/defaults/settings.yaml`**: `version: 1` and `settings:`, every field of `EditorSettings` stated;
//! - **`src/defaults/layouts/<workspace id>.yaml`**: `version: 1` and `layout:`, a gooey `DockLayout`.
//!
//! # Two readers of one file, and no global
//!
//! A reader with no world ([`EditorSettings::default`], [`Workspace::default_layout`], `ui::shell_layout`) reads the
//! **compiled** copy, parsed once: the precedent of `style.rs`, whose `COMPILED` serves a caller that cannot ask a resource.
//! The running editor reads the [`ChromeDefaults`] resource, which [`read_the_defaults`] keeps equal to whatever
//! [`ChromeFiles`] holds: the compiled bytes in a release, the checkout's in development mode.
//!
//! **The live value is a resource and not a process-global swapped in development mode.** A global would carry one test's
//! edited default into whichever test the single test binary runs next, the hazard `ui::follow_the_text_size` (#497) had to
//! undo for the text scale. A resource goes away with its app.
//!
//! # A changed default layout, and the person's own
//!
//! When a workspace's default layout file changes, the workspace that **was showing the old default** shows the new one: that
//! is a workspace with no saved layout, and one whose saved layout equals a default it has had this session
//! ([`ChromeDefaults::superseded`]). A workspace whose saved layout is anything else keeps it, and the status line says
//! `Window > Reset layout shows the new default` (Shneiderman 2002, 10.1145/957205.957206: a machine-initiated change to the
//! arrangement a person made is the one that troubles them). Nothing is written to the person's file.
//!
//! Mozilla's JAR manifest names the files a local build installs so that an edit to one is live the next start, and a
//! missing one is named, never drawn as a default (`214eb9f9351283f6417ea14d9134938f`): a file here that does not read is
//! refused with its line, and the last good content stays in use.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use bevy::prelude::*;
use bevy_gooey::DockLayout;
use serde::Deserialize;

use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts, refusal_sentence};
use crate::settings::{EditorSettings, GRID_STRENGTH_RANGE, SCALE_RANGE, SCROLLBACK_RANGE};
use crate::workspace::{INSPECTOR, PLACE, VIEWPORT, Workspace};

/// **The version a defaults file states**, `version: 1`.
pub const DEFAULTS_VERSION: u32 = 1;

/// The settings defaults, as a chrome path.
pub const SETTINGS_FILE: &str = "src/defaults/settings.yaml";

/// The folder of the layout defaults, one `<workspace id>.yaml` each.
pub const LAYOUT_DIR: &str = "src/defaults/layouts";

/// **The panel ids a default layout may name**: the shell's regions, registered by `ui::register_the_shell_panels`. An id
/// that is none of them would build a placeholder page where a panel should be.
pub const LAYOUT_PANELS: [&str; 4] = [INSPECTOR, VIEWPORT, PLACE, "status"];

/// **How many replaced defaults a workspace remembers**, per workspace: a developer's afternoon of edits to one layout, and no
/// more. The oldest is forgotten first.
pub const SUPERSEDED_KEPT: usize = 16;

/// **The layout file of `workspace`**, as a chrome path.
pub fn layout_file(workspace: Workspace) -> String {
    format!("{LAYOUT_DIR}/{}.yaml", workspace.id())
}

// ── reading ──────────────────────────────────────────────────────────────────────────────────────

/// **Why a defaults file did not read**, with the line it stopped at when it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultsRefusal {
    pub reason: String,
    pub line: Option<usize>,
}

impl DefaultsRefusal {
    fn new(reason: String) -> DefaultsRefusal {
        DefaultsRefusal { line: chrome_files::line_of_reason(&reason), reason }
    }

    /// `<file>:<line> refused: <reason>`, as the status line says it.
    pub fn sentence(&self, file: &str) -> String {
        refusal_sentence(file, self.line, &self.reason)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsFile {
    version: u32,
    settings: EditorSettings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutFile {
    version: u32,
    layout: DockLayout,
}

fn check_version(found: u32) -> Result<(), DefaultsRefusal> {
    if found == DEFAULTS_VERSION {
        Ok(())
    } else {
        Err(DefaultsRefusal::new(format!("version {found} is not the {DEFAULTS_VERSION} this build reads")))
    }
}

/// **Read `text` as the settings defaults.** Every field of `EditorSettings` must be stated; a range a settings file is held
/// to is held here too, so a default no person could set is refused.
pub fn read_settings(file: &str, text: &str) -> Result<EditorSettings, DefaultsRefusal> {
    let parsed: SettingsFile = blueprint_model::yaml::from_str(text, file).map_err(|p| DefaultsRefusal::new(p.line()))?;
    check_version(parsed.version)?;
    let s = parsed.settings;
    for (field, value) in [("text_scale", s.text_scale), ("interface_scale", s.interface_scale), ("terminal_text_scale", s.terminal_text_scale)] {
        if !(SCALE_RANGE.0..=SCALE_RANGE.1).contains(&value) {
            return Err(DefaultsRefusal::new(format!("{field}: {value} is outside {} to {}", SCALE_RANGE.0, SCALE_RANGE.1)));
        }
    }
    if !(SCROLLBACK_RANGE.0..=SCROLLBACK_RANGE.1).contains(&s.terminal_scrollback) {
        return Err(DefaultsRefusal::new(format!(
            "terminal_scrollback: {} lines is outside {} to {}",
            s.terminal_scrollback, SCROLLBACK_RANGE.0, SCROLLBACK_RANGE.1
        )));
    }
    if !(GRID_STRENGTH_RANGE.0..=GRID_STRENGTH_RANGE.1).contains(&s.grid_strength) {
        return Err(DefaultsRefusal::new(format!("grid_strength: {} is outside {} to {}", s.grid_strength, GRID_STRENGTH_RANGE.0, GRID_STRENGTH_RANGE.1)));
    }
    if let Some((field, reason)) = s.view.problem() {
        return Err(DefaultsRefusal::new(format!("{field}: {reason}")));
    }
    Ok(s)
}

/// **Read `text` as a workspace's default layout.** Every divider sits strictly inside its room and every panel is one of
/// [`LAYOUT_PANELS`], named once.
pub fn read_layout(file: &str, text: &str) -> Result<DockLayout, DefaultsRefusal> {
    let parsed: LayoutFile = blueprint_model::yaml::from_str(text, file).map_err(|p| DefaultsRefusal::new(p.line()))?;
    check_version(parsed.version)?;
    let mut named: Vec<&str> = Vec::new();
    check_layout(&parsed.layout, &mut named)?;
    Ok(parsed.layout)
}

fn check_layout<'a>(layout: &'a DockLayout, named: &mut Vec<&'a str>) -> Result<(), DefaultsRefusal> {
    match layout {
        DockLayout::Split { fraction, first, second, .. } => {
            if !(*fraction > 0.0 && *fraction < 1.0) {
                return Err(DefaultsRefusal::new(format!("a divider at {fraction} leaves no room on one side: it is between 0 and 1")));
            }
            check_layout(first, named)?;
            check_layout(second, named)
        }
        DockLayout::Group { panels, selected } => {
            if panels.is_empty() {
                return Err(DefaultsRefusal::new("a tab group with no panel".to_owned()));
            }
            if *selected >= panels.len() {
                return Err(DefaultsRefusal::new(format!("tab {selected} is selected in a group of {}", panels.len())));
            }
            for panel in panels {
                if !LAYOUT_PANELS.contains(&panel.as_str()) {
                    return Err(DefaultsRefusal::new(format!("`{panel}` is not a shell panel: it is one of {}", LAYOUT_PANELS.join(", "))));
                }
                if named.contains(&panel.as_str()) {
                    return Err(DefaultsRefusal::new(format!("`{panel}` is placed twice")));
                }
                named.push(panel);
            }
            Ok(())
        }
    }
}

// ── the table ────────────────────────────────────────────────────────────────────────────────────

/// **What the editor opens on, before a person has set or moved anything.**
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct ChromeDefaults {
    settings: EditorSettings,
    /// Each workspace's default layout, in the order of [`Workspace::ALL`], which is [`slot`]'s.
    layouts: Vec<DockLayout>,
    /// The layouts each workspace's default has been this session and is not now, oldest first; in the same order.
    superseded: Vec<Vec<DockLayout>>,
}

// **`Workspace::ALL` lists the workspaces in the order the enum declares them**, so a workspace's discriminant is its place in
// every per-workspace list here. Checked when the crate is built, so a workspace added out of order fails there.
const _: () = {
    let mut at = 0;
    while at < Workspace::ALL.len() {
        assert!(Workspace::ALL[at] as usize == at, "Workspace::ALL is in the order of the enum");
        at += 1;
    }
};

/// **`workspace`'s place in a per-workspace list**: its discriminant, which the assertion above ties to [`Workspace::ALL`].
const fn slot(workspace: Workspace) -> usize {
    workspace as usize
}

/// The compiled defaults, read once: their text is in the binary, so a failure is a build that shipped a broken file, which
/// `tests/every_compiled_chrome_file_reads_clean.rs` and `the_defaults_are_chrome_files.rs` catch.
static COMPILED: LazyLock<ChromeDefaults> = LazyLock::new(|| {
    let settings = read_settings(SETTINGS_FILE, chrome_files::compiled_text(SETTINGS_FILE))
        .unwrap_or_else(|r| panic!("the compiled {}", r.sentence(SETTINGS_FILE)));
    let layouts = Workspace::ALL
        .map(|workspace| {
            let file = layout_file(workspace);
            read_layout(&file, chrome_files::compiled_text(&file)).unwrap_or_else(|r| panic!("the compiled {}", r.sentence(&file)))
        })
        .to_vec();
    ChromeDefaults { settings, layouts, superseded: vec![Vec::new(); Workspace::ALL.len()] }
});

/// **The defaults as this binary carries them**: what a caller with no world reads.
pub fn compiled() -> &'static ChromeDefaults {
    &COMPILED
}

impl Default for ChromeDefaults {
    fn default() -> Self {
        COMPILED.clone()
    }
}

impl ChromeDefaults {
    /// What `EditorSettings` holds before any file is laid over it.
    pub fn settings(&self) -> &EditorSettings {
        &self.settings
    }

    /// **`workspace`'s default layout.**
    pub fn layout(&self, workspace: Workspace) -> &DockLayout {
        &self.layouts[slot(workspace)]
    }

    /// **The layouts `workspace`'s default has been this session and is not now.**
    pub fn superseded(&self, workspace: Workspace) -> &[DockLayout] {
        &self.superseded[slot(workspace)]
    }

    /// **The layout `workspace` shows**, given the one a person saved for it, if any.
    ///
    /// A saved layout that equals a default this workspace has had this session is the old default and not the person's
    /// arrangement, so the current default is shown. Any other saved layout is the person's and is shown as it is.
    pub fn shown_layout(&self, workspace: Workspace, saved: Option<&DockLayout>) -> DockLayout {
        match saved {
            Some(saved) if !self.superseded(workspace).contains(saved) => saved.clone(),
            _ => self.layout(workspace).clone(),
        }
    }

    /// Put `layout` as `workspace`'s default, remembering the one it replaces. Returns that one, or `None` when nothing moved.
    fn replace_layout(&mut self, workspace: Workspace, layout: DockLayout) -> Option<DockLayout> {
        let held = &mut self.layouts[slot(workspace)];
        if *held == layout {
            return None;
        }
        let old = std::mem::replace(held, layout.clone());
        let older = &mut self.superseded[slot(workspace)];
        // A default that comes back is the current one again, not an old one.
        older.retain(|l| *l != layout);
        if !older.contains(&old) {
            older.push(old.clone());
        }
        if older.len() > SUPERSEDED_KEPT {
            older.remove(0);
        }
        Some(old)
    }
}

/// **The layout `workspace` shows**: [`ChromeDefaults::shown_layout`] when the running editor has the resource, the compiled
/// defaults when it is a harness that never added it (the shape `follow_the_saved_layout` already takes for the settings).
pub fn shown_layout(defaults: Option<&ChromeDefaults>, workspace: Workspace, saved: Option<&DockLayout>) -> DockLayout {
    defaults.unwrap_or_else(|| compiled()).shown_layout(workspace, saved)
}

// ── following the files ──────────────────────────────────────────────────────────────────────────

/// The status line's sentence for a customised layout that a changed default does not touch.
pub fn kept_sentence(workspace: Workspace) -> String {
    format!("{}: your layout is kept; Window > Reset layout shows the new default", workspace.title())
}

#[derive(Clone, Copy)]
enum Kind {
    Settings,
    Layout(Workspace),
}

/// Every defaults file with what it is read as, in the order they are looked at.
static FILES: LazyLock<Vec<(String, Kind)>> = LazyLock::new(|| {
    std::iter::once((SETTINGS_FILE.to_owned(), Kind::Settings)).chain(Workspace::ALL.map(|w| (layout_file(w), Kind::Layout(w)))).collect()
});

/// **Every defaults file's path**, settings first.
pub fn files() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(path, _)| path.as_str())
}

/// **Keep [`ChromeDefaults`] the defaults files' content** and record one verdict per revision of each.
///
/// A file that does not read leaves the last good defaults in use and is said on the status line.
pub fn read_the_defaults(
    files: Res<ChromeFiles>,
    mut defaults: ResMut<ChromeDefaults>,
    mut verdicts: ResMut<ChromeVerdicts>,
    saved: Option<Res<EditorSettings>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut seen: Local<BTreeMap<&'static str, (u64, String)>>,
) {
    for (path, kind) in FILES.iter() {
        let revision = files.revision(path);
        let live_before = seen.get(path.as_str()).map_or_else(|| chrome_files::compiled(path).map(chrome_files::sha256_hex).unwrap_or_default(), |(_, sha)| sha.clone());
        if seen.get(path.as_str()).is_some_and(|(held, _)| *held == revision) {
            continue;
        }
        let read = files.text(path).map_err(DefaultsRefusal::new).and_then(|text| match kind {
            Kind::Settings => read_settings(path, text).map(|settings| Read::Settings(Box::new(settings))),
            Kind::Layout(_) => read_layout(path, text).map(Read::Layout),
        });
        let (outcome, live) = match read {
            Ok(Read::Settings(settings)) => {
                let moved = defaults.settings != *settings;
                if moved {
                    defaults.settings = *settings;
                }
                (if moved { ChromeOutcome::Applied } else { ChromeOutcome::Unchanged }, files.bytes(path).map(chrome_files::sha256_hex).unwrap_or_default())
            }
            Ok(Read::Layout(layout)) => {
                let Kind::Layout(workspace) = kind else { continue };
                let replaced = defaults.replace_layout(*workspace, layout);
                if let (Some(old), Some(state)) = (replaced.as_ref(), state.as_deref_mut()) {
                    let new = defaults.layout(*workspace);
                    // **A layout the person made is theirs**: it is said once, with the way to the new default.
                    if saved.as_deref().and_then(|s| s.workspace_layout.get(workspace.id())).is_some_and(|own| own != old && own != new) {
                        state.status.note(kept_sentence(*workspace));
                    }
                }
                (if replaced.is_some() { ChromeOutcome::Applied } else { ChromeOutcome::Unchanged }, files.bytes(path).map(chrome_files::sha256_hex).unwrap_or_default())
            }
            Err(refusal) => {
                if let Some(state) = state.as_deref_mut() {
                    state.status.problem(refusal.sentence(path));
                }
                (ChromeOutcome::Refused { reason: refusal.reason, line: refusal.line, waiting_on: None }, live_before)
            }
        };
        verdicts.record(path, ChromeVerdict::new(revision, outcome, live.clone()));
        seen.insert(path.as_str(), (revision, live));
    }
}

/// **Whether the defaults file `path` would read as `text`**: `None` for a path that is no defaults file, and otherwise `Ok` or the
/// refusal with its line. The check `editor/patch` makes before it writes.
pub fn check(path: &str, text: &str) -> Option<Result<(), DefaultsRefusal>> {
    if path == SETTINGS_FILE {
        return Some(read_settings(path, text).map(drop));
    }
    path.strip_prefix(LAYOUT_DIR).is_some_and(|rest| rest.starts_with('/')).then(|| read_layout(path, text).map(drop))
}

enum Read {
    Settings(Box<EditorSettings>),
    Layout(DockLayout),
}

/// **The defaults resource and its reader**, for every build: a release reads the compiled bytes through [`ChromeFiles`] and
/// finds nothing new. Ordered before `sync_settings`, which lays the person's files over what this holds.
pub fn ensure(app: &mut App) {
    chrome_files::ensure(app);
    if !app.world().contains_resource::<ChromeDefaults>() {
        app.init_resource::<ChromeDefaults>();
        app.add_systems(Update, read_the_defaults.before(crate::settings::sync_settings));
    }
}
