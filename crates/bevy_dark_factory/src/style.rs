//! **The editor's style sheet, layered and live**: every value of taste the editor draws with — the skin's
//! colours and scales, the editor's own measures and the class rules that style its chrome — read from YAML
//! and applied while the editor runs, the way a web page's CSS is.
//!
//! # The layers
//!
//! Two files, the theme winning key by key:
//!
//! 1. **base** — `src/style/editor.yaml`, the editor's own sheet;
//! 2. **theme** — `src/style/theme_<name>.yaml` when the settings' `theme` is not Tool dark: colours only.
//!
//! **A person and a project never restyle the editor** (owner, 2026-12-04; HC-05, #772). A person's
//! `<config_dir>/Blueprint/style.yaml` and a project's `assets/blueprint/editor_style.yaml` are not read: each one that is on
//! disk stays there untouched and is said once ([`retired_person_style`] for the person's, a system of [`StylePlugin`] for the project's).
//!
//! **Base and theme are chrome files** ([`crate::chrome_files`]): read from [`ChromeFiles`], the bytes this binary was built
//! with. A release draws those compiled copies and nothing can change them. **Only a build with the `editor_dev` feature
//! reads the checkout** ([`crate::dev_mode::DevModePlugin`]): edit the shipped file there and the running editor changes as
//! soon as the follower sees the save (about a quarter of a second at [`crate::chrome_files::CHROME_SWEEP`]). Both feed the
//! same read, the same check and the same merge, so there is one path.
//!
//! **Nothing is polled** (#501): in development mode the checkout's chrome folders are followed by
//! [`crate::project_index::OutsideFiles`] ([`crate::chrome_files::ChromeFollowPlugin`]), and a layer is read when its file's
//! revision moved.
//!
//! # The merge
//!
//! Each layer is checked whole ([`read_layer`]: `version`, a `GooeySkin`, [`EditorMetrics`] and gooey's
//! `StyleRules`, every unknown key refused with its path). Its `skin` and `metrics` are then laid over the
//! layers before it **by the keys it states**: a skin field replaces, `skin.tones` merges tone by tone, and
//! each `metrics.<group>` merges field by field; anything deeper replaces whole, so a tagged colour is never
//! half one variant and half another. Rules concatenate in layer order, so a later layer's rule wins a tie of
//! specificity, as a later rule in one file does.
//!
//! # What reads it
//!
//! [`StylePlugin`] writes the merged skin into gooey's `GooeySkin` (keeping the person's `text_scale`), the
//! metrics into [`metrics`] (read by code that measures, as [`crate::chrome::ink`] is), and the rules into
//! gooey's `StyleSheet`, whose cascade styles every node carrying a `StyleClass`. A layer that does not read keeps the last good
//! one and is refused in [`crate::chrome_files::ChromeVerdicts`], which `blueprint_state.chrome` reports per file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use blueprint_model::live::KindVerdict;
use blueprint_model::reload_check::{self, Refusal};
use bevy_gooey::{GooeySkin, StyleRules, StyleSheet, StyleSheetProblems};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::chrome_files::{
    self, CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeSource, ChromeVerdict, ChromeVerdicts, refusal_sentence,
};
use crate::project_index::{self, ProjectIndex};
use crate::settings::Theme;

/// The one version of a style layer this build reads.
pub const STYLE_VERSION: u32 = 1;

/// The kind a refused style layer carries in its [`Refusal`]. It is no registry kind: no project file is a style layer.
const REFUSAL_KIND: &str = "chrome_style";

/// **The least opaque a floating dock may be** (UX-43, #765): half. Harrison et al. 1995 (`10.1145/215585.215669`)
/// found 50 per cent and fully opaque about equally good and 90 per cent transparent unusable.
pub const FLOAT_ALPHA_FLOOR: f32 = 0.5;

/// **A project's retired style layer**, under the project's blueprint directory beside its `editor.yaml` settings. It is not read;
/// [`say_a_retired_project_style`] says so.
const RETIRED_PROJECT_FILE: &str = "editor_style.yaml";

/// The kind of the verdict a retired project file gets in [`crate::live::EditorReloads`]: the `project` entry, the one that names
/// files the editor refuses and no registry kind owns (`blueprint_model::project_data`).
const PROJECT_VERDICT_KIND: &str = "project";

/// The base sheet's chrome path (`chrome_files::CHROME_DIRS`'s `src/style`).
const BASE_FILE: &str = "src/style/editor.yaml";

/// The Parchment layer's chrome path.
const PARCHMENT_FILE: &str = "src/style/theme_parchment.yaml";
/// The High contrast layer's chrome path.
const HIGH_CONTRAST_FILE: &str = "src/style/theme_high_contrast.yaml";

/// The chrome path of a theme's layer; `None` for Tool dark, which is the base sheet alone.
fn theme_layer(theme: Theme) -> Option<&'static str> {
    match theme {
        Theme::ToolDark => None,
        Theme::Parchment => Some(PARCHMENT_FILE),
        Theme::HighContrast => Some(HIGH_CONTRAST_FILE),
    }
}

// ── metrics ──────────────────────────────────────────────────────────────────────────────────────

/// **The type scale**: each role's size in logical px at 100% text, and two metrics of the face.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypeMetrics {
    /// The panel's own name — one per panel.
    pub title: f32,
    /// A tab's word in the strip, and a chooser's column header.
    pub tab: f32,
    /// The readable default: a value, a field's contents, a census row.
    pub body: f32,
    /// A block or list heading; it outranks the label it heads (#518).
    pub heading: f32,
    /// The dim half of a label/value pair, and a log line.
    pub label: f32,
    /// A control's own word: a chip, a button, a field.
    pub control: f32,
    /// The smallest thing on screen: a badge's description, a footnote.
    pub hint: f32,
    /// A line of text as a multiple of its size: Bevy 0.20's default `LineHeight::RelativeToFont(1.2)`.
    pub line_height_factor: f32,
    /// One glyph's advance at `body`, logical px: the shipped face is monospace, so `chars * body_char_w` is
    /// exact.
    pub body_char_w: f32,
    /// **How far the person is taken to sit from the screen, millimetres** (#755): the distance the smallest
    /// role's angle is measured from. Nobody had stated one, so stating it is the first act: 600 mm is an
    /// arm's length at a desk, the viewing distance ISO 9241-303 measures a display at. A person at a wall
    /// display or a couch changes this one key.
    pub viewing_distance_mm: f32,
}

impl Default for TypeMetrics {
    fn default() -> Self {
        TypeMetrics {
            title: 15.0,
            tab: 13.0,
            body: 11.0,
            heading: 11.0,
            label: 10.0,
            control: 10.0,
            hint: 9.0,
            line_height_factor: 1.2,
            body_char_w: 6.6,
            viewing_distance_mm: 600.0,
        }
    }
}

/// **The editor's layout measures**, logical px unless named otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LayoutMetrics {
    /// **The interface scale the design is drawn at**, and the one the application starts at. A base, not an
    /// answer (2026-09-03): the display's scale factor reports *density*, not *size*, so a bigger window grows
    /// from this in `crate::surface::ui_scale_for`; a larger constant made a 1280 x 800 window all docks.
    pub ui_scale: f32,
    /// Where the tab strip ends.
    pub tab_strip_bottom: f32,
    /// **A controls panel's preferred width — one number for every left dock.** It was 300 on one door and 380
    /// on three, so the viewport jumped 80 px between doors; the wider wins because the Tiles inspector's tag
    /// chips wrap to twice the height at 300.
    pub controls_w: f32,
    /// A list panel's preferred width: a row is a thumbnail, an id and a number rather than two columns.
    pub list_w: f32,
    /// **The narrowest a dock may be squeezed, as a share of `list_w`** (B-014): below it a panel stops being a
    /// panel (its chips stack into single words), so panels shrink down to it and the viewport gets the rest.
    pub dock_min_share: f32,
    /// **The width the viewport is owed before either dock gets more than its floor** (B-014): the map was the
    /// leftover of two fixed panels, 69 px at a 900 px window. A reserve, not a guarantee: a window too narrow
    /// for it and two floors gives the docks their floors and the viewport the remainder (379 px measured).
    pub viewport_min_w: f32,
    /// **The share of the window the viewport is owed once that is more than `viewport_min_w`** (#282).
    pub viewport_share: f32,
    /// **The room the shell's split divider takes** (#476, `feedback-1794783253218`: *"maybe only half as thick
    /// as this?"*): the owner's 12, which gooey draws at its `SplitThickness`.
    pub divider_w: f32,
    /// The bottom dock's height.
    pub bottom_dock_h: f32,
    /// **The height of a bottom dock with nothing to report** (#662): its own tab bar, which is what a
    /// person clicks to open the panel again. Gooey's dock tab is a 28-px control (a `Role::Tab` at
    /// `ControlSize::Regular`) plus the strip's padding; the 148-px `bottom_dock_h` is the *maximum*,
    /// and this is the floor a folded strip stands at. It is a measured number, not derived:
    /// `a_folded_dock_is_its_tab_bar` asserts the laid-out height against it.
    pub bottom_dock_tab_h: f32,
    /// The least height of a workbench's floor.
    pub workbench_floor_h: f32,
    /// A row's preview box: the map palette and the kit door's MESHES shelf draw a portrait in it.
    pub thumb_slot: f32,
    /// The chrome bar's height.
    pub bar_h: f32,
    /// A scroll bar's width.
    pub scroll_bar_w: f32,
    /// How far a scroll bar is inset from the panel's inner edge.
    pub scroll_bar_inset: f32,
    /// How many rows of list stay visible past the selection: one proves the list continues, a third scrolls
    /// the viewport sooner than the eye asks.
    pub context_rows: f32,
    /// **The rail that says "this one"** — the accent down a selected row's leading edge: a shape is
    /// unambiguous at any fill, where a loud fill failed contrast for a label on it.
    pub select_rail_w: f32,
    /// The snip's drag-rectangle border: heavier than the rail, because at 2 px a drag was 1% of a 600 px
    /// capture and hard to find.
    pub snip_edge_w: f32,
    /// One hairline. Not two: a 2 px border reads as a frame, and a work surface is not a picture.
    pub edge_w: f32,
    /// **How far a ground fill steps back (its alpha) while the shortcut key is held**, so a badge is plainly
    /// the nearest thing and the panel plainly behind it. Only the fill: words keep their opacity.
    pub ground_held: f32,
    /// **A floating dock's fill, as an alpha** (UX-43, #765): a dock the person has floated over the room is drawn
    /// this opaque, and never under [`FLOAT_ALPHA_FLOOR`] — *"In most cases transparency levels of 50% and 0%
    /// (opaque) seem to work about equally well"*, and 90 per cent transparent was unusable (Harrison et al. 1995,
    /// `10.1145/215585.215669`). A style file giving a value outside that range is refused naming this field
    /// ([`read_layer`]) and the last good value stays.
    pub float_alpha: f32,
    /// How far the world's own wireframe steps back (its alpha) while the shortcut key is held: deeper than a
    /// ground, because a line crossing a badge reads as a leader.
    pub world_held: f32,
    /// The smallest window the layout is built for, width.
    pub window_min_w: f32,
    /// The smallest window the layout is built for, height.
    pub window_min_h: f32,
    /// The largest window the monitor fit gives, width.
    pub window_max_fit_w: f32,
    /// The largest window the monitor fit gives, height.
    pub window_max_fit_h: f32,
    /// The share of the monitor's logical size the fitted window takes.
    pub window_fit_fraction: f32,
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        LayoutMetrics {
            ui_scale: 1.2,
            tab_strip_bottom: 46.0,
            controls_w: 380.0,
            list_w: 264.0,
            dock_min_share: 0.6,
            viewport_min_w: 420.0,
            viewport_share: 0.52,
            divider_w: 12.0,
            bottom_dock_h: 148.0,
            bottom_dock_tab_h: 29.0,
            workbench_floor_h: 420.0,
            thumb_slot: 30.0,
            bar_h: 26.0,
            scroll_bar_w: 5.0,
            scroll_bar_inset: 1.0,
            context_rows: 2.0,
            select_rail_w: 2.0,
            snip_edge_w: 3.0,
            edge_w: 1.0,
            ground_held: 0.55,
            float_alpha: 0.88,
            world_held: 0.25,
            window_min_w: 1024.0,
            window_min_h: 640.0,
            window_max_fit_w: 1600.0,
            window_max_fit_h: 1000.0,
            window_fit_fraction: 0.85,
        }
    }
}

impl LayoutMetrics {
    /// The narrowest a dock may be squeezed before the viewport gets the rest.
    pub fn dock_min_w(&self) -> f32 {
        self.list_w * self.dock_min_share
    }

    /// What a scroll bar reserves: the bar and its inset.
    pub fn scroll_gutter(&self) -> f32 {
        self.scroll_bar_w + self.scroll_bar_inset
    }
}

/// **The stacking order of the editor's layers** (Bevy's `GlobalZIndex`), lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ZMetrics {
    pub balloon: i32,
    pub compass: i32,
    pub terminal_maximised: i32,
    pub toast: i32,
    pub notice: i32,
    pub menu_overlay: i32,
    pub badge: i32,
    pub modal: i32,
    pub report: i32,
}

impl Default for ZMetrics {
    fn default() -> Self {
        ZMetrics {
            balloon: 50,
            compass: 60,
            terminal_maximised: 80,
            toast: 150,
            notice: 300,
            menu_overlay: 400,
            badge: 500,
            modal: 900,
            report: 1000,
        }
    }
}

/// **How the chrome's derived inks are stepped from the skin** ([`crate::chrome::Ink::of`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InkMetrics {
    /// How far the chrome bar sits back from a slot's ground (a multiple of its channels).
    pub bar_step_back: f32,
    /// How far the unchecked ink is lifted off the suggest tone.
    pub unchecked_lift: f32,
    /// The surface-ladder step a selected row is drawn on.
    pub row_selected_step: u8,
    /// The step an inspector slot is drawn on.
    pub slot_step: u8,
    /// The step a group heading band is drawn on.
    pub header_step: u8,
    /// The step of the hairline that ends a surface.
    pub edge_step: u8,
}

impl Default for InkMetrics {
    fn default() -> Self {
        InkMetrics { bar_step_back: 0.78, unchecked_lift: 1.45, row_selected_step: 6, slot_step: 4, header_step: 2, edge_step: 7 }
    }
}

/// **The editor's own measures**, as the style sheet's `metrics` section: a layer may set any field and
/// leave the rest to the layers below.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EditorMetrics {
    pub r#type: TypeMetrics,
    pub layout: LayoutMetrics,
    pub z: ZMetrics,
    pub ink: InkMetrics,
    /// **Every delay, linger, fade or debounce a person perceives**, by key (HC-08, #775; `docs/design/hot-chrome.md` C6): the key is
    /// `<area>.<name>_<unit>`, where the unit (`s` or `ms`) is in the name, and the value is a number of that unit. Layers merge key by
    /// key. A module reads one through [`timing`] and names it with [`TimingAppExt::require_timings`], so a key missing from the
    /// sheet refuses the sheet; [`unread_timings`] names a key nothing reads.
    pub timing: BTreeMap<String, f32>,
}

/// **The metrics the editor is measuring with right now**, by the same rule as [`crate::chrome::ink`]: a
/// process-wide value because the code that measures (a dock's arithmetic, a text's width) holds no system
/// parameter, and a process has one editor. Only [`StylePlugin`] writes it. Shared, so a read is a count and not a copy of
/// [`EditorMetrics::timing`].
static LIVE_METRICS: LazyLock<RwLock<Arc<EditorMetrics>>> = LazyLock::new(|| RwLock::new(Arc::new(compiled_default().metrics)));

/// **The editor's metrics now**, shared.
pub fn metrics() -> Arc<EditorMetrics> {
    // A poisoned lock still holds a whole value: it is only ever replaced, never edited in place.
    Arc::clone(&LIVE_METRICS.read().unwrap_or_else(PoisonError::into_inner))
}

/// Replaces the running metrics and returns the ones it replaced. Only [`StylePlugin`] calls it.
pub(crate) fn swap_metrics(next: EditorMetrics) -> Arc<EditorMetrics> {
    std::mem::replace(&mut *LIVE_METRICS.write().unwrap_or_else(PoisonError::into_inner), Arc::new(next))
}

// ── timings ──────────────────────────────────────────────────────────────────────────────────────

/// The suffix that makes a timing key's value seconds.
const SECONDS_SUFFIX: &str = "_s";
/// The suffix that makes a timing key's value milliseconds.
const MILLISECONDS_SUFFIX: &str = "_ms";
/// Milliseconds in a second.
const MS_PER_S: f32 = 1000.0;

/// **One perceptible delay of the interface, by its key in `metrics.timing`** (`toast.base_s`). The unit is the key's suffix, so a
/// reader cannot take a number of milliseconds for seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timing(pub &'static str);

impl Timing {
    /// The key.
    pub fn name(self) -> &'static str {
        self.0
    }

    /// The factor from the key's unit to seconds.
    fn to_seconds(self) -> f32 {
        if self.0.ends_with(MILLISECONDS_SUFFIX) { 1.0 / MS_PER_S } else { 1.0 }
    }
}

/// **Why `key` is not a timing key, or `None` when it is**: `^[a-z_]+\.[a-z0-9_]+_(s|ms)$`, written out because the shape is the
/// whole contract and no pattern engine is worth a dependency for it.
pub fn timing_key_problem(key: &str) -> Option<String> {
    let shape = || format!("`{key}` is not `<area>.<name>_s` or `<area>.<name>_ms`: the area is lower-case letters and `_`, the name lower-case letters, digits and `_`, and the unit is in the name");
    let Some((area, name)) = key.split_once('.') else { return Some(shape()) };
    let area_ok = !area.is_empty() && area.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let name_ok = name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    let stem = name.strip_suffix(MILLISECONDS_SUFFIX).or_else(|| name.strip_suffix(SECONDS_SUFFIX));
    (!(area_ok && name_ok && stem.is_some_and(|stem| !stem.is_empty()))).then(shape)
}

/// **Why `timing` does not hold timings, or `None` when it does**: every key is shaped ([`timing_key_problem`]) and every value is a
/// finite number of at least zero. The first fault, with the key it is at.
fn timing_problem(timing: &BTreeMap<String, f32>) -> Option<(String, String)> {
    timing.iter().find_map(|(key, value)| {
        timing_key_problem(key)
            .or_else(|| (!value.is_finite() || *value < 0.0).then(|| format!("`{key}` is {value}: a delay is a finite number of at least 0")))
            .map(|reason| (key.clone(), reason))
    })
}

/// **The timing now**, in its key's unit. A key the live sheet does not hold is a site that did not
/// [`TimingAppExt::require_timings`] it (the sheet is refused for a required one it lacks, so a required key is always here): it
/// reads 0 and says so once.
pub fn timing(t: Timing) -> f32 {
    match metrics().timing.get(t.0) {
        Some(value) => *value,
        None => {
            static SAID: LazyLock<Mutex<BTreeSet<&'static str>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));
            if SAID.lock().unwrap_or_else(PoisonError::into_inner).insert(t.0) {
                warn!("the timing `{}` is not in the style sheet and its site did not require it: it reads 0", t.0);
            }
            0.0
        }
    }
}

/// **The timing now, as a duration**, whichever unit its key names.
pub fn timing_duration(t: Timing) -> Duration {
    Duration::from_secs_f32(timing(t) * t.to_seconds())
}

/// **The timings every site names**: [`TimingAppExt::require_timings`] fills it, and a sheet that lacks one is refused.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct RequiredTimings(pub BTreeSet<Timing>);

/// **Name the timings a module reads.**
pub trait TimingAppExt {
    /// Require `timings`: a sheet that does not hold one is refused naming it, and a build whose compiled sheets lack one cannot
    /// start.
    fn require_timings(&mut self, t: &[Timing]) -> &mut Self;
}

impl TimingAppExt for App {
    fn require_timings(&mut self, t: &[Timing]) -> &mut Self {
        self.world_mut().get_resource_or_insert_with(RequiredTimings::default).0.extend(t.iter().copied());
        self
    }
}

/// **The required timings `metrics` lacks**, or `Ok`: the refusal names each key.
pub fn check_timings(metrics: &EditorMetrics, required: &RequiredTimings) -> Result<(), String> {
    let missing: Vec<&str> = required.0.iter().map(|t| t.0).filter(|key| !metrics.timing.contains_key(*key)).collect();
    if missing.is_empty() { Ok(()) } else { Err(format!("the sheet lacks the required timing{} {}", if missing.len() == 1 { "" } else { "s" }, missing.join(", "))) }
}

/// **The keys of `metrics.timing` that no site requires**: the full-app ratchet's check (`tests/every_timing_in_the_sheet_is_read.rs`).
/// A number nothing reads would be edited by an agent and change nothing.
pub fn unread_timings(metrics: &EditorMetrics, required: &RequiredTimings) -> Vec<String> {
    let read: BTreeSet<&str> = required.0.iter().map(|t| t.0).collect();
    metrics.timing.keys().filter(|key| !read.contains(key.as_str())).cloned().collect()
}

/// **What a system that follows some timings last read**, kept in its `Local`. The first look compares with the compiled sheet, which
/// is what a resource's `Default` was built from, so a value a test or a caller set stays until the sheet moves from the compiled one.
#[derive(Default)]
pub struct TimingsSeen(Option<Vec<f32>>);

impl TimingsSeen {
    /// The values of `keys` now, when they are not what the last look saw; `None` when nothing moved.
    pub fn moved(&mut self, keys: &[Timing]) -> Option<Vec<f32>> {
        let now: Vec<f32> = keys.iter().map(|t| timing(*t)).collect();
        let before = self.0.get_or_insert_with(|| {
            let compiled = compiled_default().metrics;
            keys.iter().map(|t| compiled.timing.get(t.0).copied().unwrap_or_default()).collect()
        });
        if *before == now {
            return None;
        }
        before.clone_from(&now);
        Some(now)
    }
}

/// **The sheet's spacing scale now** (`skin.spacing`, logical px, smallest first), for code that measures
/// with a step rather than spawning one: a node spawns a step through a class rule, and arithmetic about
/// the same room (a badge's reach, a chip's width) reads it here so the two cannot disagree.
static LIVE_SPACING: LazyLock<RwLock<[f32; 6]>> = LazyLock::new(|| RwLock::new(compiled_default().skin.spacing));

/// **A step of the sheet's spacing scale in logical px**, as gooey's `Space::px` resolves it: a step past
/// the end is the last, a literal is itself, `Zero` is none.
pub fn space(space: bevy_gooey::Space) -> f32 {
    let scale = *LIVE_SPACING.read().unwrap_or_else(PoisonError::into_inner);
    match space {
        bevy_gooey::Space::Zero => 0.0,
        bevy_gooey::Space::Step(step) => scale[step.min(scale.len() - 1)],
        bevy_gooey::Space::Px(px) => px.max(0.0),
    }
}

fn publish_spacing(next: [f32; 6]) {
    let mut held = LIVE_SPACING.write().unwrap_or_else(PoisonError::into_inner);
    if *held != next {
        *held = next;
    }
}

/// **The running skin's target floor now** (`skin.min_target`, logical px): WCAG 2.2 SC 2.5.8's 24 px, and
/// P11's, read through the sheet rather than written as a literal wherever a control is spawned.
///
/// Process-wide like [`metrics`] and [`space`] because the spawn closures that measure with it (a chip's least
/// height, [a tab's](#731)) hold no `Res<GooeySkin>`: `chrome::chip` is called from fourteen systems, and
/// threading a resource through all of them to read one number is what this replaces. Only [`StylePlugin`]
/// writes it, from the same merged sheet that writes the skin, so the two cannot disagree.
static LIVE_TARGET: LazyLock<RwLock<f32>> = LazyLock::new(|| RwLock::new(compiled_default().skin.min_target));

/// **The skin's target floor in logical px**, as the shipped sheet states it (`skin.min_target`, 24 px).
/// A spawn that must give a control a least height reads this rather than restating the number (#731).
pub fn target_px() -> f32 {
    *LIVE_TARGET.read().unwrap_or_else(PoisonError::into_inner)
}

/// **The device pixels `24 x s` rounds to when the layout cannot carry a control under the floor** (#731).
///
/// A node's laid height is the difference of two edges taffy rounds to whole device pixels
/// (`taffy`'s `round_layout`: `round(y + h*s) - round(y)` for an ask of `h` logical px at layout scale `s`),
/// so it is either `floor(h*s)/s` or `ceil(h*s)/s` — never the ask itself. A floor asked as
/// `Extent::Px(target)` therefore misses: at the editor's 1.2 density a 24 px ask is 28.8 device px and lays
/// out at 28 — **23.33 logical px, a third under the floor** (the status band;
/// `every_target_is_big_enough_or_spaced` listed every such row at 23 px), and asking 25 (the lane's first
/// fix) trades that for nine bands just under 1.0 where `floor(25*s)/s < 24`, the worst `s = 0.6395` laying
/// 23.46 px. Neither is a floor.
///
/// **What cannot be rounded under is a whole number of device pixels.** With `D = ceil(target*s)` device
/// pixels, the ask is `h = D / s` logical px, so `h*s = D` exactly up to a float's last bit, and both
/// rounding outcomes are at least `D` device px: `D / s >= target`, for every `s`, with no band anywhere.
/// Measured over `s` 0.6..6.0 in steps of 0.001 (5,401 samples, `f32`, both rounding outcomes at edge
/// fractional offsets 0.0/0.25/0.5/0.75): the worst laid height is 24.00001 logical px and none is under the
/// floor. It grows a control by under one device pixel — at `s = 1.2`, `D = 29`, `h = 24.1667`, a 29 px
/// control, where asking 25 laid 30. (The ask is pushed [`TARGET_DEVICE_GUARD_PX`] past `D`, without which
/// `f32` loses a whole device pixel at the largest scales; that constant carries the measurement.)
///
/// **`TARGET_ROUNDING_TOL_PX` keeps a float from over-asking.** `target * s` computed in `f32` can land a
/// hair over an integer it means exactly, and a bare `ceil` would then demand one device pixel more than the
/// floor needs. Subtracting this tolerance before the `ceil` asks the integer the arithmetic means. It is
/// small on purpose: it must be smaller than the closest `target * s` comes to an integer on the side a
/// genuine pixel boundary sits, or a scale that wants one more pixel would be under-asked. Measured over `s`
/// 0.6..6.0 in steps of 0.001: `24 * s` comes no closer than 7.6e-6 **above** an integer (the side the `ceil`
/// moves) and no closer than 1.7e-5 **below** one (the side the tolerance could wrongly cross). A 1e-5
/// tolerance is under the first and never reaches the second; the arithmetic test sweeps every sample and
/// names the two margins, failing if either stops holding.
const TARGET_ROUNDING_TOL_PX: f32 = 1e-5;

/// **How far past the device pixel the ask is pushed so `f32` cannot lose it**, logical px (#731).
///
/// The construction is `h = D / s` for `D` device pixels, so `h * s` should be `D` exactly — but both the
/// division and the multiplication are `f32`, and `h * s` can land a hair **under** `D` (measured at
/// `s = 5.2778`: `h = 24.063`, `h * s = 118.99999`). A rounding then takes `floor(h * s) = D - 1` and the
/// control lays a whole device pixel short — 23.87 logical px at that scale. Pushing the ask this far past `D`
/// keeps `h * s` above `D` at every scale, and costs at most `1e-4 / s` logical px over the ask, which is a
/// hundredth of a device pixel, far inside the one-device-pixel ceiling the floor allows.
const TARGET_DEVICE_GUARD_PX: f32 = 1e-4;

/// **The least height a control is asked for, in logical px, that the layout cannot round under the floor**
/// (#731): the floor as a whole number of device pixels at layout scale `scale`.
///
/// [`target_px`] is `target`; this is `ceil(target * scale) / scale`, one whole device pixel's worth of
/// height, which both of taffy's roundings of an edge reach — plus a `1e-4`-logical-px guard and less a
/// `1e-5`-px tolerance, so `f32` neither loses a device pixel nor asks one it does not mean. Two private
/// constants, `TARGET_DEVICE_GUARD_PX` and `TARGET_ROUNDING_TOL_PX`, are where those two numbers and their
/// measurements are written down; the arithmetic test sweeps every layout scale from 0.6 to 6.0 and fails
/// if either stops holding.
///
/// A `scale` that is zero, negative or not finite (a control not yet laid out reports `1.0` through its
/// `ComputedNode`) is the floor itself: the ask is then exact, and the next frame, once the scale is real,
/// lifts it if it must.
pub fn target_floor_at(scale: f32) -> f32 {
    let target = target_px();
    if !scale.is_finite() || scale <= 0.0 {
        return target;
    }
    let device = (target * scale - TARGET_ROUNDING_TOL_PX).ceil();
    if !device.is_finite() || device <= 0.0 {
        return target;
    }
    ((device + TARGET_DEVICE_GUARD_PX) / scale).max(target)
}

fn publish_target(next: f32) {
    let mut held = LIVE_TARGET.write().unwrap_or_else(PoisonError::into_inner);
    if *held != next {
        *held = next;
    }
}

// ── a layer ──────────────────────────────────────────────────────────────────────────────────────

/// **The three colours a skin is derived from** (`skin.seed`): the `PaletteSeed` `GooeySkin::from_seed` takes,
/// read from a layer.
///
/// **One key more than gooey's type**, so the refusal names the field: an absent seed colour would derive a
/// black one and nothing would say why, and `PaletteSeed` itself carries no `serde` derive.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SeedColours {
    /// Behind everything; the ladder of surfaces steps away from it.
    pub background: Color,
    /// Text, and the ink that hover, press, borders and secondary text are made of.
    pub text: Color,
    /// The primary button's fill, a meter's fill and a toast's mark.
    pub accent: Color,
}

impl Default for SeedColours {
    fn default() -> Self {
        let seed = bevy_gooey::PaletteSeed::desk();
        SeedColours { background: seed.background, text: seed.text, accent: seed.accent }
    }
}

impl SeedColours {
    /// The seed gooey derives a skin from.
    pub fn seed(&self) -> bevy_gooey::PaletteSeed {
        bevy_gooey::PaletteSeed { background: self.background, text: self.text, accent: self.accent }
    }

    /// The three colours, as `blueprint_state.skin.seed` spells them: `{background, text, accent}` in hex.
    pub fn json(&self) -> Value {
        let hex = |colour: Color| bevy::color::Srgba::from(colour).to_hex();
        serde_json::json!({ "background": hex(self.background), "text": hex(self.text), "accent": hex(self.accent) })
    }
}

/// What a layer must read as, whole, before any of it is merged: the check that names a bad key's path.
///
/// **`skin` is only skimmed here.** gooey's `GooeySkin` denies an unknown field and has no `seed`, so the
/// section is read as the plain JSON [`blueprint_model::yaml::to_json`] makes of it — a tag as a one-key object,
/// which is how gooey's own `Color` spells `!Srgba {..}` — and [`StyleLayerCheck::skin_without_seed`] reads it
/// there, after the seed is taken off (#754). `metrics` and `rules` gooey's types read directly.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StyleLayerCheck {
    version: u32,
    /// Read in [`read_layer`] from the same text's JSON, not here: a YAML tag is not a `serde_json` value.
    #[allow(dead_code)]
    skin: Option<serde::de::IgnoredAny>,
    #[allow(dead_code)]
    metrics: EditorMetrics,
    rules: StyleRules,
}

impl Default for StyleLayerCheck {
    fn default() -> Self {
        StyleLayerCheck { version: STYLE_VERSION, skin: None, metrics: EditorMetrics::default(), rules: StyleRules::default() }
    }
}

/// **A layer's `skin` section, as the sheet reads it**: gooey's own skin with `skin.seed` taken off, and the seed
/// when the layer states one, or why the section is not a skin's (#754).
///
/// gooey's `GooeySkin` is what reads the rest, so a key that is not one of its fields is refused with the field
/// named, and this file defines no second skin schema.
fn read_skin(json: &Value) -> Result<(Map<String, Value>, Option<SeedColours>), Refusal> {
    let mut rest = match json.get("skin") {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    let seed = match rest.remove("seed") {
        Some(value) => Some(read_seed(&value)?),
        None => None,
    };
    let text = serde_json::to_string(&Value::Object(rest.clone())).map_err(|e| refused(None, e.to_string()))?;
    let mut de = serde_json::Deserializer::from_str(&text);
    if let Err(e) = serde_path_to_error::deserialize::<_, GooeySkin>(&mut de) {
        let at = e.path().to_string();
        return Err(refused((at != ".").then(|| format!("skin.{at}")), e.inner().to_string()));
    }
    Ok((rest, seed))
}

/// **A layer's `skin.seed` as the three colours it states**, or why it is not one: the field is the serde path
/// under `skin.seed` (`skin.seed.text`), so a `text:` that is not a colour names itself.
fn read_seed(value: &Value) -> Result<SeedColours, Refusal> {
    let text = value.to_string();
    let mut de = serde_json::Deserializer::from_str(&text);
    serde_path_to_error::deserialize::<_, SeedColours>(&mut de).map_err(|e| {
        let at = e.path().to_string();
        refused((at != ".").then(|| format!("skin.seed.{at}")), e.inner().to_string())
    })
}

/// A refusal about a layer's own `skin` section, before the layer's name is known.
fn refused(field: Option<String>, reason: String) -> Refusal {
    Refusal { kind: REFUSAL_KIND, file: String::new(), field, reason }
}

/// **One layer that read**: the keys it states, its rules and the line each rule stands on.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleLayer {
    /// The name a refusal and the inspector say: a checkout's `crates/.../style/editor.yaml`, the user's
    /// path, or the project's file.
    pub name: String,
    skin: Map<String, Value>,
    metrics: Map<String, Value>,
    /// **The three colours a skin is derived from** (`skin.seed`), when this layer states one (#754): the seed
    /// replaces the skin's colours, and [`merge`] derives them, so a seed cannot state a field a derivation
    /// does not make.
    seed: Option<SeedColours>,
    rules: StyleRules,
    /// Each rule's selector and the line (from 1) its key stands on.
    lines: BTreeMap<String, usize>,
}

/// **Read `text` as a style layer named `name`**, refusing with the field when it does not read or is
/// another version.
pub fn read_layer(name: &str, text: &str) -> Result<StyleLayer, Refusal> {
    let check: StyleLayerCheck =
        reload_check::read(REFUSAL_KIND, name, text, |t| blueprint_model::yaml::from_str(t, "style").map_err(|p| p.line()))?;
    let refuse = |field: Option<&str>, reason: String| Refusal { kind: REFUSAL_KIND, file: name.to_owned(), field: field.map(str::to_owned), reason };
    if check.version != STYLE_VERSION {
        return Err(refuse(Some("version"), format!("version {} is not the {STYLE_VERSION} this build reads", check.version)));
    }
    let json = blueprint_model::yaml::to_json(text, name).map_err(|p| refuse(None, p.line()))?;
    let section = |key: &str| match json.get(key) {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    // **A seed the layer states is read once, here**, so a bad one is refused with its field before anything
    // merges — the same gate a skin field gets (#754).
    let (skin, seed) = read_skin(&json).map_err(|mut refusal| {
        refusal.file = name.to_owned();
        refusal
    })?;
    let mut rules = check.rules;
    for rule in &mut rules.0 {
        rule.source = name.to_owned();
    }
    let at = blueprint_model::yaml::lines(text);
    let lines = rules
        .0
        .iter()
        .filter_map(|rule| at.get(&blueprint_model::yaml::key_path("rules", rule.selector.text())).map(|line| (rule.selector.text().to_owned(), *line)))
        .collect();
    let metrics = section("metrics");
    // **A floating dock is never under half opaque**, so a layer that says otherwise is refused by the field's name,
    // the way a seed that cannot be read is (#754): the layer keeps its last good reading and the sheet's sum is
    // not touched.
    if let Some(alpha) = metrics.get("layout").and_then(|layout| layout.get("float_alpha")).and_then(Value::as_f64)
        && !(f64::from(FLOAT_ALPHA_FLOOR)..=1.0).contains(&alpha)
    {
        return Err(refuse(
            Some("metrics.layout.float_alpha"),
            format!("float_alpha {alpha} is outside {FLOAT_ALPHA_FLOOR} to 1: a floating dock is never under half opaque"),
        ));
    }
    // **A timing is a keyed number with its unit in the key** (HC-08, #775): a key of another shape, or a value that is not a delay,
    // is refused by the field's name before anything merges.
    if let Some((key, reason)) = timing_problem(&check.metrics.timing) {
        return Err(refuse(Some(&format!("metrics.timing.{key}")), reason));
    }
    Ok(StyleLayer { name: name.to_owned(), skin, metrics, seed, rules, lines })
}

/// **Whether the chrome style file `path` would read as `text` and still add up**, or the reason and the line it stops at: the check
/// `editor/patch` makes before it writes. The base sheet is read alone; a theme's layer is laid over the base sheet as the
/// table holds it. A timing a site requires that the sum lacks is refused as `apply_style` refuses it.
pub fn check_layer(files: &ChromeFiles, required: Option<&RequiredTimings>, path: &str, text: &str) -> Result<(), (Option<usize>, String)> {
    let refused = |refusal: Refusal| {
        let line = refusal.field.as_deref().and_then(|field| blueprint_model::yaml::lines(text).get(field).copied()).or_else(|| chrome_files::line_of_reason(&refusal.reason));
        (line, refusal.reason)
    };
    let layer = read_layer(path, text).map_err(refused)?;
    let base;
    let layers: Vec<&StyleLayer> = if path == BASE_FILE {
        vec![&layer]
    } else {
        let current = files.text(BASE_FILE).map_err(|reason| (None, reason))?;
        base = read_layer(BASE_FILE, current).map_err(refused)?;
        vec![&base, &layer]
    };
    let style = merge(&layers).map_err(|reason| (None, reason))?;
    if let Some(required) = required {
        check_timings(&style.metrics, required).map_err(|reason| (None, reason))?;
    }
    Ok(())
}

/// Lays `over`'s keys onto `under`; a key named in `deep` merges one level further (its own keys replace).
fn lay(under: &mut Map<String, Value>, over: &Map<String, Value>, deep: impl Fn(&str) -> bool) {
    for (key, value) in over {
        match (under.get_mut(key), value) {
            (Some(Value::Object(below)), Value::Object(above)) if deep(key) => {
                for (k, v) in above {
                    below.insert(k.clone(), v.clone());
                }
            }
            _ => {
                under.insert(key.clone(), value.clone());
            }
        }
    }
}

/// **The editor's style as the layers add up**: the skin, the metrics, the rules in cascade order, and
/// where each rule was written.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorStyle {
    pub skin: GooeySkin,
    pub metrics: EditorMetrics,
    pub rules: StyleRules,
    /// `(layer name, selector)` → the line the rule's key stands on, from 1.
    pub lines: BTreeMap<(String, String), usize>,
    /// **The seed the sum's skin derives from**, when a layer states one, and `None` for the sheet's literal
    /// colours (UX-33, #754).
    pub seed: Option<SeedColours>,
}

/// **The layers, merged in order** (later wins), or why the sum does not read as a skin or metrics.
///
/// **The type scale is declared once, in `metrics.type`, and derived into the skin here** (#648). The sheet
/// used to state `skin.text_size`, `skin.heading_size` and `skin.type_scale` as well, three copies of numbers
/// that matched `metrics.type` by hand: the editor's own labels read `metrics.type`, every gooey label reads
/// `skin.text_size`, and so editing `metrics.type.body` left one window with two body sizes — 14 px beside
/// 11 px, the split #518 measured at 550 of 602 texts. Deriving here means a layer may still write a skin scale
/// (a theme does not, and a person should not) but it cannot disagree with the metrics.
///
/// **A layer's `skin.seed` replaces the skin's colours, derived by gooey, and a seed whose derivation fails a
/// rule is refused by name** (UX-33, #754). The seed is the last one any layer states; the sizes, the ladder's
/// length and the tones stay the sheet's, because a seed states exactly the three colours gooey derives a look
/// from (While et al. 2024, `10.1109/vis55277.2024.00050`: no polarity is best for everyone, so the check runs
/// on whatever a layer picked; Linear states base, accent and contrast, web `c9b8c0271cc1dfb943cb54f3f438b68a`).
/// The refusal names the failing pair (`text on surface 3.9:1`), not the word "unreadable".
pub fn merge(layers: &[&StyleLayer]) -> Result<EditorStyle, String> {
    let (mut skin, mut metrics) = (Map::new(), Map::new());
    let mut seed = None;
    let mut rules = StyleRules::default();
    let mut lines = BTreeMap::new();
    for layer in layers {
        lay(&mut skin, &layer.skin, |key| key == "tones");
        lay(&mut metrics, &layer.metrics, |_| true);
        if layer.seed.is_some() {
            seed = layer.seed;
        }
        rules.0.extend(layer.rules.0.iter().cloned());
        lines.extend(layer.lines.iter().map(|(selector, line)| ((layer.name.clone(), selector.clone()), *line)));
    }
    let mut skin: GooeySkin = serde_json::from_value(Value::Object(skin)).map_err(|e| format!("the merged skin does not read: {e}"))?;
    let metrics: EditorMetrics = serde_json::from_value(Value::Object(metrics)).map_err(|e| format!("the merged metrics do not read: {e}"))?;
    skin.text_size = metrics.r#type.body;
    skin.heading_size = metrics.r#type.title;
    skin.type_scale = type_scale_of(&metrics.r#type);
    if let Some(seed) = seed {
        let derived = seed_skin(seed)?;
        skin = GooeySkin {
            // **The sheet's sizes, density, motion and tones stay**: a seed states three colours, and the
            // editor's own tones (a key's ink, a grid line) are not ones `from_seed` derives.
            text_size: skin.text_size,
            heading_size: skin.heading_size,
            type_scale: skin.type_scale,
            text_scale: skin.text_scale,
            gap: skin.gap,
            padding: skin.padding,
            radius: skin.radius,
            border: skin.border,
            meter_height: skin.meter_height,
            min_target: skin.min_target,
            density: skin.density,
            spacing: skin.spacing,
            radii: skin.radii,
            motion: skin.motion,
            syntax_theme: skin.syntax_theme,
            tones: skin.tones,
            ..derived
        };
    }
    Ok(EditorStyle { skin, metrics, rules, lines, seed })
}

/// **The skin `seed` makes, or the pairs that refuse it** (UX-33, #754): gooey's own derivation, checked by its
/// own [`GooeySkin::problems`], so a seed whose text cannot be read on its own surfaces is refused rather than
/// adjusted. The reason names each failing pair as `text on surface 3.9:1`.
pub fn seed_skin(seed: SeedColours) -> Result<GooeySkin, String> {
    GooeySkin::from_seed(seed.seed()).map_err(|problems| {
        let named: Vec<String> = problems
            .iter()
            .map(|problem| match problem {
                bevy_gooey::SkinProblem::LowContrast { pair, ratio, .. } => format!("{pair} {ratio:.1}:1"),
                other => other.to_string(),
            })
            .collect();
        seed_failure(&named)
    })
}

/// The sentence a seed's refusal opens with, and the marker [`seed_pairs`] reads the pairs back off.
const SEED_FAILS: &str = "the seed's skin fails: ";

/// **The sentence a refused seed says**: [`SEED_FAILS`] and the pairs, so a person reads which two colours.
fn seed_failure(pairs: &[String]) -> String {
    format!("{SEED_FAILS}{}", pairs.join(", "))
}

/// **The failing pairs a refused seed named**, or `None` for a reason that is not a seed's.
pub fn seed_pairs(reason: &str) -> Option<Vec<String>> {
    reason.strip_prefix(SEED_FAILS).map(|pairs| pairs.split(", ").map(str::to_owned).collect())
}

/// **Which seed the running skin was derived from, and the pairs the last one failed with** (#754): the
/// `skin` field of `blueprint_state`, so an agent reads *"is the skin a seed's, and did mine land?"* rather than
/// guessing from the colours it can see.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct SeedState {
    /// The three colours the running skin derives from, or `None` while the sheet's literal colours are drawn.
    pub seed: Option<SeedColours>,
    /// The pairs the last seed to fail named (`text on surface 3.9:1`), empty when none has failed since the
    /// running skin was applied.
    pub refused: Vec<String>,
}

impl SeedState {
    /// **The `skin` field of `blueprint_state`**: `{seed: {background, text, accent} | null, refused: [pairs]}`.
    pub fn json(&self) -> Value {
        serde_json::json!({
            "seed": self.seed.as_ref().map(SeedColours::json),
            "refused": self.refused,
        })
    }
}

/// **The skin's `type_scale`, as the five steps `metrics.type` names**, smallest first.
///
/// `skin.type_scale` is a ladder gooey indexes by step (`GooeySkin::type_size`: step 0 is the smallest), not a
/// copy of any one role, and it has five rungs (`GooeySkin`'s array is `[f32; 5]`). The editor's seven roles
/// name five *rungs*: `hint`, `label`, `body`, `tab`, `title`. `control` and `heading` are not rungs of their
/// own — at the shipped sheet `control` is the label's 10 px (`chrome::text::CONTROL`'s doc: "the same number as
/// [`LABEL`], and a seventh role anyway") and `heading` is the body's 11 (`HEADING`'s doc: "a heading has to
/// outrank the label it heads") — so a layer that gives either a size of its own moves that role through
/// `chrome::text` and leaves this monotone ladder the five rungs it can hold.
///
/// Sorted, so `type_size` never reads a smaller rung after a larger one however a layer edits a step.
fn type_scale_of(sizes: &TypeMetrics) -> [f32; 5] {
    let mut ladder = [sizes.hint, sizes.label, sizes.body, sizes.tab, sizes.title];
    ladder.sort_by(f32::total_cmp);
    ladder
}

/// The compiled base and theme layers, read once: their text is in the binary, so a failure is a build that
/// shipped a broken sheet, which `tests/every_compiled_chrome_file_reads_clean.rs` and the theme tests catch.
static COMPILED: LazyLock<[EditorStyle; 3]> = LazyLock::new(|| {
    let read = |name: &str| read_layer(name, chrome_files::compiled_text(name)).unwrap_or_else(|r| panic!("the compiled style layer {}", r.sentence()));
    let base = read(BASE_FILE);
    [Theme::ToolDark, Theme::Parchment, Theme::HighContrast].map(|theme| {
        let theme_layer = theme_layer(theme).map(read);
        let layers: Vec<&StyleLayer> = std::iter::once(&base).chain(theme_layer.as_ref()).collect();
        merge(&layers).unwrap_or_else(|e| panic!("the compiled style for {theme:?}: {e}"))
    })
});

/// **The compiled sheet under `theme`**: the base and the theme's layer as the binary carries them, with no
/// user or project layer. For a test, and for the value the editor starts with before its first look.
pub fn compiled_for(theme: Theme) -> EditorStyle {
    let index = match theme {
        Theme::ToolDark => 0,
        Theme::Parchment => 1,
        Theme::HighContrast => 2,
    };
    COMPILED[index].clone()
}

/// **The compiled sheet under the default theme** (Tool dark).
pub fn compiled_default() -> EditorStyle {
    compiled_for(Theme::default())
}

/// **What the compiled sheet declares for exactly `selector`** (as written, `".chrome-col-wide"`), or `None` when
/// no rule names it. For code and tests that must agree with a rule rather than restate its number.
pub fn shipped_rule(selector: &str) -> Option<bevy_gooey::StyleDecl> {
    compiled_default().rules.0.into_iter().find(|rule| rule.selector.text() == selector).map(|rule| rule.decl)
}

// `editor_source`, `detected_checkout` and `is_checkout` live in `crate::chrome_files` (HC-04, #771): the checkout is where
// development mode reads chrome files from, and a release reads none.

// ── watching ─────────────────────────────────────────────────────────────────────────────────────

/// **What the person's retired `style.yaml` is owed**, carried from `main` and said on the status line once.
///
/// Inserted by `main` only when the file is there, so no test reads the real one.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct RetiredPersonStyle(pub String);

/// **The notice a person's old `<config_dir>/Blueprint/style.yaml` is owed**, or `None` when there is no such file.
///
/// `config_dir` is the editor's own folder under the platform's config directory
/// ([`blueprint_model::user_dirs::config_dir`]), `None` on a platform with none. The file is only looked for: it stays where it is,
/// unread (owner, 2026-12-04: the editor's look is its own).
pub fn retired_person_style(config_dir: Option<&Path>) -> Option<String> {
    let file = config_dir?.join(blueprint_model::user_dirs::STYLE_FILE);
    file.exists().then(|| format!("{} is no longer read: the editor's look is its own", file.display()))
}

/// **Say the person's notice on the status line**, once, and let it go.
fn say_the_retired_person_style(
    notice: Res<RetiredPersonStyle>,
    state: Option<ResMut<crate::editor::EditorState>>,
    mut commands: Commands,
) {
    let Some(mut state) = state else { return };
    state.status.problem(notice.0.clone());
    commands.remove_resource::<RetiredPersonStyle>();
}

/// **What moves with each application of the sheet**, so a system that keeps something derived from the
/// metrics (a label's size, the chrome's ink) knows when to look again.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyleRevision {
    /// Moves when [`metrics`] changes.
    pub metrics_revision: u64,
    /// Moves when gooey's `StyleSheet` is replaced.
    pub sheet_revision: u64,
}

/// **Where each rule of the running sheet was written**, for the style inspector: `(layer, selector)` →
/// line, and each layer's file on disk when it has one.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct StyleLines {
    pub lines: BTreeMap<(String, String), usize>,
    pub paths: BTreeMap<String, PathBuf>,
}

/// One chrome layer, as last looked at.
#[derive(Default)]
struct Look {
    /// The chrome path its verdicts and rules carry; empty before the first look.
    name: String,
    /// The layer as it last read.
    good: Option<StyleLayer>,
    /// The revision of its file last decided.
    revision: u64,
    /// The SHA-256 of the text that `good` was read from: the content in use.
    live_sha: String,
    /// The layer, and the SHA-256 of its text, that was last part of a sum that applied: what a refused sum goes back to.
    summed: Option<(StyleLayer, String)>,
}

impl Look {
    /// **Go back to the layer a sum last took**, or to no layer when none has: a sum that did not add up refuses this one.
    fn revert_to_the_summed(&mut self) {
        (self.good, self.live_sha) = match self.summed.clone() {
            Some((layer, sha)) => (Some(layer), sha),
            None => (None, String::new()),
        };
    }

    /// **Read this chrome layer from `files` when its revision moved** (or when it was never read), and say what became of it.
    /// A refused revision leaves the last good layer in use. `None` when the revision is the one already decided.
    fn chrome(&mut self, key: &str, files: &ChromeFiles) -> Option<ChromeOutcome> {
        let revision = files.revision(key);
        if self.name == key && self.revision == revision {
            return None;
        }
        if self.name != key {
            *self = Look { name: key.to_owned(), ..Look::default() };
        }
        self.revision = revision;
        let text = match files.text(key) {
            Ok(text) => text,
            Err(reason) => return Some(ChromeOutcome::Refused { reason, line: None, waiting_on: None }),
        };
        let before = self.good.clone();
        match read_layer(&self.name, text) {
            Ok(layer) => {
                self.good = Some(layer);
                self.live_sha = chrome_files::sha256_hex(text.as_bytes());
                if before.is_some() && before == self.good { Some(ChromeOutcome::Unchanged) } else { Some(ChromeOutcome::Applied) }
            }
            Err(refusal) => {
                let line = chrome_files::line_of_reason(&refusal.reason);
                let reason = match &refusal.field {
                    Some(field) => format!("({field}) {}", refusal.reason),
                    None => refusal.reason,
                };
                Some(ChromeOutcome::Refused { reason, line, waiting_on: None })
            }
        }
    }
}

/// What [`say_a_retired_project_style`] last saw.
#[derive(Default)]
struct RetiredProject {
    /// The project's index's news of the retired file.
    file: crate::world_lists::Follow,
    /// The retired file a notice stands for, so it is said once while the file stands and taken back when the file or the project goes.
    said: Option<PathBuf>,
}

/// **A project that still holds `assets/blueprint/editor_style.yaml` draws the compiled sheet, and is told so** (owner, 2026-12-04:
/// a project cannot restyle the editor). The file stays on disk unread; the notice is a refused verdict on the `project` entry of
/// [`crate::live::EditorReloads`], where the project's other refused files are listed, and one line on the status band.
///
/// The file is looked at through the project's index (#501): the system reads no file and polls nothing.
fn say_a_retired_project_style(
    project: Option<Res<crate::project::Project>>,
    index: Res<ProjectIndex>,
    mut reloads: Option<ResMut<crate::live::EditorReloads>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut seen: Local<RetiredProject>,
) {
    let Some(project) = project else {
        seen.file = crate::world_lists::Follow::default();
        if seen.said.take().is_some()
            && let Some(reloads) = reloads.as_deref_mut()
        {
            reloads.forget_file(PROJECT_VERDICT_KIND, RETIRED_PROJECT_FILE);
        }
        return;
    };
    let path = match seen.file.moved(&index, Some(&project), project.is_changed(), |p| Some(p.project_dir.join(RETIRED_PROJECT_FILE))) {
        None => return,
        Some(Err(why)) => {
            warn!("{why}");
            return;
        }
        Some(Ok(path)) => path,
    };
    let rel = path.strip_prefix(&project.root).ok().map(|rel| rel.to_string_lossy().replace('\\', "/"));
    let there = rel.as_deref().is_some_and(|rel| index.snapshot().is_some_and(|snapshot| snapshot.stamp(rel).is_some()));
    let (Some(rel), true) = (rel, there) else {
        if seen.said.take().is_some()
            && let Some(reloads) = reloads.as_deref_mut()
        {
            reloads.forget_file(PROJECT_VERDICT_KIND, RETIRED_PROJECT_FILE);
        }
        return;
    };
    let sentence = format!("{rel} is no longer read: a project cannot restyle the editor");
    if seen.said.as_ref() != Some(&path)
        && let Some(state) = state.as_deref_mut()
    {
        state.status.problem(sentence.clone());
    }
    if let Some(reloads) = reloads.as_deref_mut() {
        reloads.decide(vec![KindVerdict::refused(PROJECT_VERDICT_KIND, RETIRED_PROJECT_FILE, None, sentence)]);
    }
    seen.said = Some(path);
}

/// **The two layers' looks** and what the sheet last applied.
#[derive(Resource, Default)]
pub struct StyleWatch {
    base: Look,
    theme: Look,
    /// The theme the layers were last aimed for.
    theme_now: Option<Theme>,
    /// The merged style last applied, so an unchanged sum writes nothing.
    applied: Option<EditorStyle>,
    /// The problems of the rules last reported.
    problems: Vec<String>,
}

/// **Everything [`apply_style`] writes**, grouped so its argument list stays readable.
#[derive(SystemParam)]
pub struct StyleTargets<'w> {
    skin: ResMut<'w, GooeySkin>,
    sheet: Option<ResMut<'w, StyleSheet>>,
    revision: ResMut<'w, StyleRevision>,
    lines: ResMut<'w, StyleLines>,
    /// **Which seed the running skin derives from, and the last one's failing pairs** (UX-33, #754): read by
    /// `blueprint_state.skin`. Optional for the same reason every other resource here is: a harness without
    /// [`StylePlugin`] still answers.
    seed: Option<ResMut<'w, SeedState>>,
    rebuild: MessageWriter<'w, RebuildPanels>,
    /// **The timings the sum must hold** (HC-08, #775): the one thing here that is read, not written.
    required: Res<'w, RequiredTimings>,
}

/// **A `layout` or `z` metric moved**, and those are read where a panel is spawned (a dock's width, an
/// overlay's stacking order): the door is rebuilt in place, the way a workspace switch rebuilds it
/// (`crate::screen::rebuild_the_door`). A type size or an ink step needs no rebuild: labels resize and inks
/// repaint where they stand.
#[derive(Message, Clone, Copy, Debug)]
pub struct RebuildPanels;

/// **Read the chrome layers whose revision moved, decide what changed, and keep the skin, the metrics and the rules the layers'
/// sum.** A layer that does not read is refused and stays as it last read. The person's `text_scale` is the skin's whatever the
/// sheet says.
pub fn apply_style(
    settings: Option<Res<crate::settings::EditorSettings>>,
    chrome: Res<ChromeFiles>,
    mut chrome_verdicts: ResMut<ChromeVerdicts>,
    mut watch: ResMut<StyleWatch>,
    mut targets: StyleTargets,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut commands: Commands,
) {
    let theme = settings.as_ref().map_or(Theme::default(), |s| s.theme);
    let watch = &mut *watch;
    // **The base and the theme are chrome files**: read from [`ChromeFiles`] by revision, whichever source it holds, and
    // their verdicts are [`ChromeVerdicts`]'. A theme that is Tool dark has no layer.
    let mut chrome_found: Vec<(String, u64, ChromeOutcome)> = Vec::new();
    if let Some(outcome) = watch.base.chrome(BASE_FILE, &chrome) {
        chrome_found.push((BASE_FILE.to_owned(), watch.base.revision, outcome));
    }
    match theme_layer(theme) {
        Some(key) => {
            if let Some(outcome) = watch.theme.chrome(key, &chrome) {
                chrome_found.push((key.to_owned(), watch.theme.revision, outcome));
            }
        }
        None => watch.theme = Look::default(),
    }
    let theme_moved = watch.theme_now != Some(theme);
    watch.theme_now = Some(theme);
    let mut chrome_moved = false;
    // The chrome layers that applied this frame, so a sum that does not read refuses them by name.
    let mut applied_now: Vec<(String, u64, String)> = Vec::new();
    for (key, revision, outcome) in chrome_found {
        let live_sha = if key == BASE_FILE { watch.base.live_sha.clone() } else { watch.theme.live_sha.clone() };
        match &outcome {
            ChromeOutcome::Refused { reason, line, .. } => {
                if let Some(state) = state.as_deref_mut() {
                    state.status.problem(refusal_sentence(&key, *line, reason));
                }
            }
            ChromeOutcome::Applied => applied_now.push((key.clone(), revision, live_sha.clone())),
            ChromeOutcome::Unchanged => {}
        }
        chrome_moved |= !matches!(outcome, ChromeOutcome::Unchanged);
        chrome_verdicts.record(&key, ChromeVerdict::new(revision, outcome, live_sha));
    }
    // **The person's text size is the skin's on every path**, settled or not: the sheet's own `text_scale` is
    // only where a layer would put it, never what is drawn.
    let text_scale = settings.as_ref().map(|s| s.text_scale);
    if let Some(scale) = text_scale
        && (targets.skin.text_scale - scale).abs() >= f32::EPSILON
    {
        targets.skin.text_scale = scale;
    }
    // **And the code editor's hues are the person's choice on every path** (#525), for the same reason and by the
    // same shape as `text_scale`: the sheet's `skin.syntax_theme` is where a layer would put it, and a setting chosen
    // on the Settings screen is not overridden by a project's file. Every `Role::CodeSyntax` run recolours in this
    // frame — gooey restyles every widget whose skin changed — so an open editor moves without a rebuild.
    let syntax_theme = settings.as_ref().map(|s| s.syntax_theme);
    if let Some(chosen) = syntax_theme
        && targets.skin.syntax_theme != chosen.theme()
    {
        targets.skin.syntax_theme = chosen.theme();
    }
    if !chrome_moved && !theme_moved && watch.applied.is_some() {
        return;
    }
    // **No base, no sum**: a base sheet that has never read (a checkout's file broken before the editor
    // started) leaves the running style as it is — the compiled one `StylePlugin` put in — and its refusal
    // says so. Merging the other layers onto nothing would draw gooey's defaults, which no layer asked for.
    if watch.base.good.is_none() {
        return;
    }
    let layers: Vec<&StyleLayer> = [&watch.base, &watch.theme].into_iter().filter_map(|look| look.good.as_ref()).collect();
    // **A sum that lacks a timing a site requires is refused like one that does not merge** (HC-08, #775): no default stands in for it.
    let style = match merge(&layers).and_then(|style| check_timings(&style.metrics, &targets.required).map(|()| style)) {
        Ok(style) => style,
        Err(reason) => {
            // **A seed's failure is named by the pairs it failed on** (UX-33, #754), in
            // `blueprint_state.skin.refused`, as well as on the chrome layers' own verdicts below.
            if let Some(pairs) = seed_pairs(&reason)
                && let Some(seed) = targets.seed.as_deref_mut()
                && seed.refused != pairs
            {
                seed.refused = pairs;
            }
            let refused = format!("{reason}; the last good style stays");
            // **The layers that read but did not add up are refused**, each at the revision it was decided at, and each goes back to the
            // layer that was last part of a sum, so the verdict's `live_sha` is the content in use and a layer no sum has taken is not
            // read again every frame.
            for (key, revision, _) in applied_now {
                let look = if key == BASE_FILE { &mut watch.base } else { &mut watch.theme };
                look.revert_to_the_summed();
                let outcome = ChromeOutcome::Refused { reason: refused.clone(), line: None, waiting_on: None };
                chrome_verdicts.record(&key, ChromeVerdict::new(revision, outcome, look.live_sha.clone()));
            }
            if let Some(state) = state.as_deref_mut() {
                state.status.problem(format!("the style sheet is refused: {refused}"));
            }
            return;
        }
    };
    for look in [&mut watch.base, &mut watch.theme] {
        look.summed = look.good.clone().map(|layer| (layer, look.live_sha.clone()));
    }
    // **Only what moved since the sheet last applied is written**, and before the first application that is the
    // compiled sheet `StylePlugin` put in. So a sheet that says what the binary says writes nothing, and a skin
    // something else installed (a test's, a preview's) stands until a layer changes — the rule the theme
    // follower kept before the sheet existed.
    let previous = watch.applied.clone().unwrap_or_else(compiled_default);
    if previous.skin != style.skin {
        publish_spacing(style.skin.spacing);
        publish_target(style.skin.target());
        let mut skin = style.skin.clone();
        if let Some(scale) = text_scale {
            skin.text_scale = scale;
        }
        // **A sheet's `skin.syntax_theme` is not the person's choice** (#525): the setting is the one answer, as `text_scale` is.
        if let Some(chosen) = syntax_theme {
            skin.syntax_theme = chosen.theme();
        }
        if *targets.skin != skin {
            *targets.skin = skin;
        }
    }
    if previous.metrics != style.metrics && *metrics() != style.metrics {
        let was = swap_metrics(style.metrics.clone());
        targets.revision.metrics_revision += 1;
        // **The two measures a file edit shows in place are not a reason to rebuild** (UX-35, #756): the bands
        // rewrite their own `Sizing.height` from `bar_h` and the shell split rewrites its `SplitThickness` from
        // `divider_w` on the same revision (`chrome::a_band_takes_the_sheets_height`,
        // `chrome::the_seam_takes_the_sheets_width`). Every other layout measure is still read where a panel is
        // spawned, and that one asks for the door in place.
        // Both sides take the new `bar_h` and `divider_w`, so only the other measures decide it.
        let (new, old) = (style.metrics.layout, was.layout);
        let moved_layout = LayoutMetrics { bar_h: new.bar_h, divider_w: new.divider_w, ..old }
            != LayoutMetrics { bar_h: new.bar_h, divider_w: new.divider_w, ..new };
        if moved_layout || was.z != style.metrics.z {
            targets.rebuild.write(RebuildPanels);
        }
    }
    if previous.rules != style.rules {
        match targets.sheet.as_deref_mut() {
            Some(sheet) => {
                sheet.rules = style.rules.clone();
                sheet.revision += 1;
                targets.revision.sheet_revision = sheet.revision;
            }
            None => {
                commands.insert_resource(StyleSheet { rules: style.rules.clone(), revision: 1 });
                targets.revision.sheet_revision = 1;
            }
        }
    }
    let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    // A chrome layer has a file on disk only while the table is read from a checkout; a release draws the compiled copy.
    if let ChromeSource::Checkout(root) = chrome.source() {
        for look in [&watch.base, &watch.theme].into_iter().filter(|look| !look.name.is_empty()) {
            paths.insert(look.name.clone(), root.join(CRATE_DIR).join(&look.name));
        }
    }
    let lines = StyleLines { lines: style.lines.clone(), paths };
    if *targets.lines != lines {
        *targets.lines = lines;
    }
    // **The seed that was drawn, and no failure beside it**: a sum that merged is a seed that passed, so the
    // pairs a previous one left are cleared (UX-33, #754).
    if let Some(state) = targets.seed.as_deref_mut() {
        let drawn = SeedState { seed: style.seed, refused: Vec::new() };
        if *state != drawn {
            *state = drawn;
        }
    }
    watch.applied = Some(style);
}

/// **The rules' own problems** (a tone, a host paint or a surface step that is not there), as a line on the status band each, said
/// when they change.
pub fn report_rule_problems(
    problems: Option<Res<StyleSheetProblems>>,
    mut watch: ResMut<StyleWatch>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Some(problems) = problems else { return };
    if !problems.is_changed() || watch.problems == problems.0 {
        return;
    }
    watch.problems = problems.0.clone();
    if let Some(state) = state.as_deref_mut() {
        for problem in &problems.0 {
            state.status.problem(format!("style rule {problem}; those properties keep the node's own value"));
        }
    }
}

/// **The editor's inks under their names, for a rule to paint with** (`background: !Host row_hover`): gooey's
/// [`bevy_gooey::HostPaints`], derived from the running skin and the sheet's ink steps by the same
/// [`crate::chrome::Ink::of`] the chrome paints with, so a rule's `row_hover` is the chrome's. Written only when
/// a name's colour moved, because gooey's cascade restyles every classed node when the paints change.
pub fn publish_host_paints(skin: Option<Res<GooeySkin>>, revision: Res<StyleRevision>, mut paints: ResMut<bevy_gooey::HostPaints>) {
    let Some(skin) = skin else { return };
    if !skin.is_changed() && !revision.is_changed() && !paints.0.is_empty() {
        return;
    }
    let ink = crate::chrome::Ink::of(&skin, &metrics().ink);
    let next: BTreeMap<String, Color> = crate::chrome::INK_NAMES.iter().map(|name| (*name).to_owned()).zip(ink.fields()).collect();
    if paints.0 != next {
        paints.0 = next;
    }
}

/// **Every control the layout draws is at least the target floor tall, asked as a whole number of device
/// pixels, on the frame it first appears** (#731).
///
/// gooey sizes a `Role::Button`, `GlyphButton`, `Band`, `Chip`, `Tab`, `IconTab`, `ToastAction`, `StatusItem`
/// and `ListRow` from `skin.target()`, and `Density::Compact` caps that at the floor itself, so the height
/// asked for **is** 24 px — and a 24 px ask lays out a third of a pixel under it, because a laid edge is
/// rounded to a whole device pixel ([`TARGET_ROUNDING_TOL_PX`] carries the measurement). This system writes
/// [`target_floor_at`] — `ceil(24 * s) / s`, a whole number of device pixels at the control's own layout
/// scale `s` — straight into the control's `Node.min_height`, the box taffy lays out from.
///
/// **Why `Node.min_height` and not gooey's `Sizing`.** `Sizing` is what `apply_skin` writes after a role's
/// own arm, so it wins over the skin's `target()` — but `apply_skin` runs in `Update`, a whole frame before
/// the layout, so a control spawned this frame lays out at its unfloored height and jumps a pixel next frame
/// (`a_settings_change_updates_only_its_row` caught the jump). It is also written through `Commands`, and a
/// command for an entity another system despawned in the same frame panics the ECS's default handler
/// (`an_agent_writes_a_levels_style…` died on exactly that). This system runs **in `PostUpdate`**, after
/// bevy has given every node its real layout scale and before the layout pass, and writes the field
/// **directly**, so the floor is on the node the first time taffy sees it and there is no command to outlive
/// its entity.
///
/// **`s` is the control's own**, read from its [`bevy::ui::ComputedUiRenderTargetInfo`] — the scale the
/// layout is about to use — so a second window or camera with another scale factor gets its own right height,
/// and the value is right the first frame. Only when that has not propagated to a node yet is the control's
/// laid [`bevy::ui::ComputedNode`] fallback read; a control still reporting `1.0` is floored at `1.0` and
/// rewritten the next frame, once, before it has ever been drawn at the wrong height for a person to see.
///
/// It writes only when the control's own ask would promise less than the floor, so a control already tall
/// enough, or one sized by [`bevy_gooey::ControlSize`], is left exactly as its spawner chose; a control it
/// has already floored is skipped by the same comparison, so the second look is a read and nothing flickers.
/// **What the floor reads off a control and writes back**: its role, the ask its spawner gave it (gooey's
/// `Sizing`, and its own raw `Node` field for a gooey role with neither), the skin size it stands at, the scale
/// the layout is about to use, and the box taffy lays out from.
type ControlUnderTheFloor<'w, 's> = (
    &'static bevy_gooey::Role,
    Option<&'static bevy_gooey::Sizing>,
    Option<&'static bevy_gooey::ControlSize>,
    Option<&'static bevy::ui::ComputedUiRenderTargetInfo>,
    Option<&'static bevy::ui::ComputedNode>,
    &'static mut Node,
);

fn floor_every_control(mut controls: Query<ControlUnderTheFloor>) {
    for (role, sizing, sized, target, node, mut style) in &mut controls {
        if !is_a_control(role) {
            continue;
        }
        // **A height the host already gave it stands**: a floor is a lower bound, never a replacement for a
        // choice someone made.
        if sizing.is_some_and(|sizing| sizing.height.is_some()) {
            continue;
        }
        // **The ask the control carries**, in px, from gooey's extent or from a raw `Node`: `Auto` promises
        // nothing, so a chip left on `Auto` is the 20 px the audit found; `LinesCeil` and the other
        // text-relative extents follow the person's text size and are another owner's decision
        // (`the_receipt_row_reserves_its_two_lines_rounded_up` pins one), so they are left alone; a `Px`
        // promises exactly itself, and a raw `Node`'s own `Px` (a gooey role with no `Sizing`) is its floor.
        let promised = match sizing.and_then(|sizing| sizing.min_height) {
            Some(bevy_gooey::Extent::Px(px)) => px,
            Some(bevy_gooey::Extent::Auto) | None => match style.min_height {
                Val::Px(px) => px,
                _ => 0.0,
            },
            Some(_) => f32::INFINITY,
        };
        // A control sized by `ControlSize` stands at `max(size, target)`, so `Large` is 36 px on purpose and a
        // `Small` — exactly the target — is the case this floor exists for: it is floored like any other.
        let sized = sized.map_or(0.0, |size| size.height(target_px()));
        let scale = target
            .map(|target| target.scale_factor())
            .or_else(|| node.map(|node| node.inverse_scale_factor().recip()))
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(1.0);
        let floor = target_floor_at(scale);
        if promised >= floor || sized >= floor {
            continue;
        }
        // **The field taffy lays out from, written directly**: no command, so no entity can be gone under it.
        style.min_height = Val::Px(floor);
    }
}

/// **Is this role one gooey sizes from `skin.target()`**, and so one the floor has to reach?
fn is_a_control(role: &bevy_gooey::Role) -> bool {
    matches!(
        role,
        bevy_gooey::Role::Button
            | bevy_gooey::Role::GlyphButton
            | bevy_gooey::Role::Band
            | bevy_gooey::Role::Chip
            | bevy_gooey::Role::Tab
            | bevy_gooey::Role::IconTab
            | bevy_gooey::Role::ToastAction
            | bevy_gooey::Role::StatusItem
            | bevy_gooey::Role::ListRow
    )
}

/// **The live style sheet**: follows the layers' files through the file indexes and applies their sum before
/// gooey's cascade.
pub struct StylePlugin;

impl Plugin for StylePlugin {
    fn build(&self, app: &mut App) {
        project_index::ensure(app);
        project_index::ensure_outside(app);
        crate::chrome_files::ensure(app);
        let style = compiled_default();
        app.add_message::<RebuildPanels>()
            .init_resource::<StyleWatch>()
            .init_resource::<StyleRevision>()
            .init_resource::<RequiredTimings>()
            .init_resource::<SeedState>()
            .init_resource::<StyleLines>()
            .init_resource::<bevy_gooey::HostPaints>()
            .insert_resource(StyleSheet { rules: style.rules, revision: 0 })
            .add_systems(
                Update,
                (apply_style, publish_host_paints, report_rule_problems)
                    .chain()
                    .after(crate::settings::sync_settings)
                    .after(crate::ui_skin::skin_scope)
                    .before(bevy_gooey::GooeySystems::Cascade),
            )
            .add_systems(Update, (say_a_retired_project_style, say_the_retired_person_style.run_if(resource_exists::<RetiredPersonStyle>)))
            // **Every control is at least the target floor tall, whatever gooey wrote.** gooey sizes a
            // button, a chip, a tab and a row from `skin.target()`, which `Density::Compact` caps at the floor
            // itself, and writes it straight into `Node.min_height` — a length taffy's whole-pixel edge
            // rounding can carry a third of a pixel under (#731; `TARGET_ROUNDING_TOL_PX` has the
            // measurement).
            //
            // **In `PostUpdate`, between the scale's propagation and the layout.** The floor needs each
            // node's real layout scale, which bevy gives it in `UiSystems::Propagate`, and it must be on the
            // node before `UiSystems::Layout` reads its `Node` — the same frame the control was spawned, so it
            // never first draws at its unfloored height and jumps (`a_settings_change_updates_only_its_row`).
            .add_systems(
                PostUpdate,
                floor_every_control.before(bevy::ui::UiSystems::Layout),
            );
    }

    /// **The compiled sheets, with every required timing in them, or no editor** (HC-08, #775): a build whose sheets do not hold
    /// what its code reads cannot be made, as for the words (`words::WordsPlugin::finish`). A saved sheet that lacks one is refused by
    /// [`apply_style`] instead.
    fn finish(&self, app: &mut App) {
        let required = app.world().resource::<RequiredTimings>();
        for theme in [Theme::ToolDark, Theme::Parchment, Theme::HighContrast] {
            if let Err(reason) = check_timings(&compiled_for(theme).metrics, required) {
                panic!("the compiled style for {theme:?}: {reason}");
            }
        }
    }
}

