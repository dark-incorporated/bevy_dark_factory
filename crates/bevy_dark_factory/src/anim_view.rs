//! **The rig bench's two panels, drawn from views** (`docs/design/hot-chrome.md` C4 to C8, HC-26, #793).
//!
//! The Animation workspace's left panel (the inspector) and right panel (the rig list) were hand-built by `anim_tab::spawn_panels`,
//! `rebuild_list`, `rebuild_slots` and `anim_stage::spawn_chips`, and rebuilt whenever the bench changed. They are views now:
//! `src/views/anim_detail.yaml` and `src/views/anim_rig.yaml`, whose words are `src/words/anim_detail.yaml` and `src/words/anim_rig.yaml`.
//! The files redraw the panel when they are edited under a running editor, and the panel keeps its scroll and its selection.
//!
//! - **Sources** hold what the bench knows, as JSON the views read: `anim_rig_state` (the rigs the filter keeps, and the chord sentence),
//!   `anim_detail_state` (the summary, the selected rig's slots, findings and legend, each as flags the views' `when` read) and
//!   `anim_detail_scrub` (the scrub line, which moves every frame while the figure plays). A source says words by the words files,
//!   never by a default: a word a file does not hold refuses the load (`require_words`).
//! - **Verbs** are what the hand-built observers were: a click on a rig or a summary row walks the bench there through the operation the
//!   arrows use, a chip solos or mixes a slot, the ghost chip toggles the A/B overlay, a skip chip excludes a slot from adopt.
//! - **Marks** put a component on a node a view names, where the editor's own systems look for it (`RigBench`, `SlotPane`, `RigRow`).
//!
//! The mount is two `ViewRoot`s, one on each dock, spawned from `Update` after the views are read (gooey builds a root the frame it is spawned,
//! and `OnEnter` of a stepped editor is before any view is read). The panel a view draws is the dock's own child and says `anim_root`, which is
//! `AnimRoot`, so `tiles::apply_mode` shows and hides it with the workspace, as it did the hand-built panels.
//!
//! The one thing a view cannot say is the plots, whose pixels are images the editor repaints: `anim_detail_plot`, a host widget in
//! [`crate::view_widgets::anim`].

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewCall, ViewRoot, ViewSet};
use blueprint_model::rig_check::{Level, Staleness};
use blueprint_model::rigs::Playback;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::anim_plots::PlotReadout;
use crate::anim_stage::{BenchAb, BenchCamera, BenchScrub, BenchSlotChip, GhostChip};
use crate::anim_tab::{AdoptExclude, BenchState, RigBench, RigBenchOpen, RigHeading, RigList, RigRow, RigToggleChord, RigToggleHere, SlotPane, View};
use crate::anim_watch::BenchReports;
use crate::filter::{FilterBox, FilterText, Filters, Pane};
use crate::tiles::{AnimRoot, Mode};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// The inspector's view id: `src/views/anim_detail.yaml`.
pub const DETAIL_VIEW: &str = "anim_detail";
/// The rig list's view id: `src/views/anim_rig.yaml`.
pub const RIG_VIEW: &str = "anim_rig";

/// The sentence that says what shows the bench: drawn in the inspector and, as the heading's chord, in the list.
pub const RIGS_TOGGLE: Word = Word("anim_detail.rigs_toggle(chord)");
/// `{count} rig(s) in this project`, the bench's status once the manifest is read.
pub const RIGS_LOADED: Word = Word("anim_detail.rigs_loaded(count)");
/// `no rigs in this project yet`, the bench's status for a project with no manifest.
pub const NO_RIGS: Word = Word("anim_detail.no_rigs");
/// Why a slot's clip cannot resolve (#679).
pub const CLIP_MISSING: Word = Word("anim_detail.clip_missing(slot,clip,count)");

const SUMMARY: Word = Word("anim_detail.summary(bad,note,ok)");
const SUMMARY_PENDING: Word = Word("anim_detail.summary_pending(bad,note,ok,pending)");
const NEVER_MEASURED: Word = Word("anim_detail.never_measured");
const MEASURED_CURRENT: Word = Word("anim_detail.measured_current(date)");
const STALE: Word = Word("anim_detail.stale(date)");
const UNKNOWN_DATE: Word = Word("anim_detail.unknown_date");
const SLOT_NAME: Word = Word("anim_detail.slot_name(index,clip)");
const SPEED: Word = Word("anim_detail.speed(speed)");
const GAIT: Word = Word("anim_detail.gait(duration,phase,distance)");
const GAIT_TOLERANCE: Word = Word("anim_detail.gait_tolerance(duration,phase,distance,tolerance)");
const ASSET_NAME: Word = Word("anim_detail.asset_name(name)");
const KEPT_REASON: Word = Word("anim_detail.kept_reason(reason)");
const SUB_SEPARATOR: Word = Word("anim_detail.sub_separator");
const EXCLUDED: Word = Word("anim_detail.excluded");
const SLOT_LABEL: Word = Word("anim_detail.slot_label(index)");
const CHIP_LABEL: Word = Word("anim_detail.chip_label(index,label)");
const SCRUB: Word = Word("anim_detail.scrub(phase,state,view)");
const SCRUB_PLAYING: Word = Word("anim_detail.scrub_playing");
const SCRUB_IDLE: Word = Word("anim_detail.scrub_idle");
const LEGEND_CLIP: Word = Word("anim_detail.legend_clip(index,clip)");
const LEGEND_ENTRY: Word = Word("anim_detail.legend_entry(index,name)");
const LEGEND_MISSING: Word = Word("anim_detail.legend_missing(index,why)");
pub(crate) const BENCH_TOOLTIP: Word = Word("anim_rig.bench_tooltip(chord)");

/// The words the views read straight from their files (`!Word`, `!Format`) are named by the views and checked with them; these are the
/// words Rust says, which a file that lost one must refuse.
const REQUIRED_WORDS: &[Word] = &[
    RIGS_TOGGLE,
    RIGS_LOADED,
    NO_RIGS,
    CLIP_MISSING,
    SUMMARY,
    SUMMARY_PENDING,
    NEVER_MEASURED,
    MEASURED_CURRENT,
    STALE,
    UNKNOWN_DATE,
    SLOT_NAME,
    SPEED,
    GAIT,
    GAIT_TOLERANCE,
    ASSET_NAME,
    KEPT_REASON,
    SUB_SEPARATOR,
    EXCLUDED,
    SLOT_LABEL,
    CHIP_LABEL,
    SCRUB,
    SCRUB_PLAYING,
    SCRUB_IDLE,
    LEGEND_CLIP,
    LEGEND_ENTRY,
    LEGEND_MISSING,
    BENCH_TOOLTIP,
    Word("anim_detail.measuring"),
    Word("anim_detail.panel_label"),
    Word("anim_detail.title"),
    Word("anim_detail.no_rig"),
    Word("anim_detail.stage"),
    Word("anim_detail.ghost"),
    Word("anim_detail.stage_hint"),
    Word("anim_detail.measured_heading"),
    Word("anim_detail.agree(count)"),
    Word("anim_detail.plots"),
    Word("anim_detail.kind_free"),
    Word("anim_detail.kind_once"),
    Word("anim_detail.kind_gait"),
    Word("anim_detail.skip"),
    Word("anim_detail.height_caption"),
    Word("anim_detail.speed_caption"),
    Word("anim_detail.drift_caption"),
    Word("anim_detail.trace_caption"),
    Word("anim_rig.panel_label"),
    Word("anim_rig.heading"),
    Word("anim_rig.filter"),
];

/// **The compiled words**, read once from the files this binary was built with: what a caller with no world reads
/// ([`crate::anim_tab::rigs_toggle_words`], pinned by the protected tests). A compiled file that does not read is a build that cannot be made.
pub fn compiled_words() -> &'static Words {
    use std::sync::LazyLock;
    static COMPILED: LazyLock<Words> = LazyLock::new(|| {
        Words::load(&crate::chrome_files::ChromeFiles::default(), &[]).unwrap_or_else(|refusals| {
            let said: Vec<String> = refusals.iter().map(crate::words::WordsRefusal::sentence).collect();
            panic!("the compiled words are refused:\n{}", said.join("\n"))
        })
    });
    &COMPILED
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Marks
// ---------------------------------------------------------------------------------------------------------------------------------

/// **One summary row of the check-all view**, carrying the rig index it jumps to. A button: a press walks the bench to that rig.
#[derive(Component, Clone, Copy, Deserialize)]
#[component(on_add = make_the_rail_a_button)]
pub(crate) struct JumpRow(#[allow(dead_code)] usize);

fn make_the_rail_a_button(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let rest = crate::chrome::ink().row_bg;
    world.commands().entity(entity).insert((
        // CHROME-OK: a severity rail, not one of the three shapes; it carries `RowRest`, so `chrome::style_list_rows` gives it the five states of every row.
        bevy::ui_widgets::Button,
        bevy::picking::hover::Hovered::default(),
        crate::chrome::RowRest(rest),
        BackgroundColor(rest),
    ));
}

/// **The plots' legend entry of one rank**: coloured as the plot colours its curve of the same rank (`anim_plots::slot_ui_color`).
#[derive(Component, Clone, Copy, Deserialize)]
pub(crate) struct LegendRank(usize);

/// **The rig list's filter box**: the box a click focuses and the text the typed filter is drawn in (`filter::on_click`, `filter::draw`).
#[derive(Component, Default)]
#[require(FilterBox = FilterBox(Pane::Rigs), crate::chrome::Control = crate::chrome::Control(crate::keys::ControlId::Filter))]
pub(crate) struct RigFilter;

// ---------------------------------------------------------------------------------------------------------------------------------
// Sources
// ---------------------------------------------------------------------------------------------------------------------------------

/// What the right panel reads: the rigs the filter keeps, each with the index the bench walks by, and the chord sentence.
fn rig_state(bench: Res<BenchState>, filters: Res<Filters>, words: Res<Words>) -> Value {
    let rigs: Vec<Value> = bench
        .names()
        .iter()
        .enumerate()
        .filter(|(_, name)| filters.keeps(Pane::Rigs, name))
        .map(|(index, name)| json!({ "key": name, "index": index, "name": name }))
        .collect();
    json!({ "rigs": rigs, "toggle": toggle_sentence(&words) })
}

/// The chord sentence, from the live words and the live binding.
fn toggle_sentence(words: &Words) -> String {
    words.format(RIGS_TOGGLE, &[("chord", &crate::keys::chord(crate::keys::Action::ToggleRigs))])
}

/// What the scrub line says: the phase, whether the figure plays, and the stage camera.
fn scrub_line(scrub: Option<Res<BenchScrub>>, cam: Option<Res<BenchCamera>>, words: Res<Words>) -> Value {
    let Some(scrub) = scrub else { return json!({ "line": "" }) };
    let state = words.text(if scrub.playing { SCRUB_PLAYING } else { SCRUB_IDLE }).to_owned();
    let view = cam.map_or("figure", |c| c.0.label());
    json!({ "line": words.format(SCRUB, &[("phase", &format!("{:.3}", scrub.phase)), ("state", &state), ("view", view)]) })
}

/// Everything the inspector draws, as flags the view's `when` reads and lists its `for` walks.
fn detail_state(
    bench: Res<BenchState>,
    reports: Option<Res<BenchReports>>,
    plots: Option<Res<crate::anim_plots::BenchPlots>>,
    exclude: Option<Res<AdoptExclude>>,
    words: Res<Words>,
) -> Value {
    let names = bench.names();
    let report_of = |name: &str| reports.as_ref().and_then(|r| r.by_rig.get(name));
    let mut out = json!({
        "status": bench.status.note_text(),
        "toggle": toggle_sentence(&words),
        "summary": "",
        "summary_bad": false, "summary_ok": false, "has_jumps": false, "jumps": [], "is_none": false,
        "is_rig": false, "mesh": "", "chips": [], "has_gaits": false,
        "measuring": false, "provenance": "", "provenance_quiet": false, "provenance_stale": false, "has_diff": false, "diff": [],
        "has_slots": false, "slots": [], "has_findings": false, "findings": [], "has_plots": false, "legend": [],
    });
    let Some(fields) = out.as_object_mut() else { return out };

    // **The project-wide summary**: every rig's verdict at a glance, and only the offenders get a rail. One keystroke reproduces what CI
    // sees, which is what makes a red build cheap instead of mysterious.
    if bench.view == View::All {
        let (mut ok, mut note, mut bad, mut pending) = (0usize, 0usize, 0usize, 0usize);
        for name in &names {
            match report_of(name).map(|r| r.worst) {
                None => pending += 1,
                Some(Level::Ok) => ok += 1,
                Some(Level::Note) => note += 1,
                Some(Level::Bad) => bad += 1,
            }
        }
        let counts = [("bad", bad.to_string()), ("note", note.to_string()), ("ok", ok.to_string()), ("pending", pending.to_string())];
        let args: Vec<(&str, &str)> = counts.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let summary = words.format(if pending > 0 { SUMMARY_PENDING } else { SUMMARY }, &args);
        fields.insert("summary".into(), json!(summary));
        fields.insert("summary_bad".into(), json!(bad > 0));
        fields.insert("summary_ok".into(), json!(bad == 0));
        let mut jumps = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let Some(report) = report_of(name) else { continue };
            if report.worst == Level::Ok {
                continue;
            }
            // The one severity rail, through the one map: `rig_check`'s middle tier is worded "worth checking", so it IS the Warn.
            let (_, word) = crate::chrome::severity_style(match report.worst {
                Level::Bad => blueprint_model::import::Severity::Blocking,
                _ => blueprint_model::import::Severity::Warn,
            });
            let first = report.findings.iter().find(|f| f.level == report.worst).map(|f| f.text.as_str()).unwrap_or_default();
            jumps.push(json!({ "index": index, "name": name, "word": word, "first": first, "is_bad": report.worst == Level::Bad, "is_warn": report.worst != Level::Bad }));
        }
        fields.insert("has_jumps".into(), json!(!jumps.is_empty()));
        fields.insert("jumps".into(), Value::Array(jumps));
        return out;
    }

    let name = names.get(bench.selected).copied();
    let rig = name.and_then(|n| bench.rigs.as_ref().and_then(|r| r.get(n)));
    let Some(rig) = rig else {
        fields.insert("is_none".into(), json!(true));
        return out;
    };
    // Reports are keyed by rig NAME, so this lookup can never pair a slot table with another rig's measurements — the race the old
    // per-selection index cache had to guard against. `None` simply means the queue has not reached this rig yet.
    let report = name.and_then(report_of);
    let excluded = name.zip(exclude.as_ref()).map(|(n, e)| e.for_rig(n)).unwrap_or_default();
    fields.insert("is_rig".into(), json!(true));
    fields.insert("mesh".into(), json!(rig.mesh));
    fields.insert("has_gaits".into(), json!(rig.has_gaits()));

    // The stage chips: the slot's own first word, else its number.
    let chips: Vec<Value> = rig
        .slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let label = slot
                .note
                .as_deref()
                .map(|n| n.split([' ', '—']).next().unwrap_or(n).to_owned())
                .unwrap_or_else(|| words.format(SLOT_LABEL, &[("index", &i.to_string())]));
            json!({ "slot": i, "label": words.format(CHIP_LABEL, &[("index", &i.to_string()), ("label", &label)]) })
        })
        .collect();
    fields.insert("chips".into(), Value::Array(chips));

    // **The provenance line**: is the recorded measurement about the file on disk? A standing fact about the rig, and STALE is the one
    // word here allowed to shout.
    match report {
        None => {
            fields.insert("measuring".into(), json!(true));
        }
        Some(report) => {
            if let Some(staleness) = report.staleness {
                let date = report.date.clone().unwrap_or_else(|| words.text(UNKNOWN_DATE).to_owned());
                let (line, stale) = match staleness {
                    Staleness::NeverMeasured => (words.text(NEVER_MEASURED).to_owned(), false),
                    Staleness::Current => (words.format(MEASURED_CURRENT, &[("date", &date)]), false),
                    Staleness::Stale => (words.format(STALE, &[("date", &date)]), true),
                };
                fields.insert("provenance".into(), json!(line));
                fields.insert("provenance_quiet".into(), json!(!stale));
                fields.insert("provenance_stale".into(), json!(stale));
                let diff: Vec<Value> = report.diff.iter().enumerate().map(|(n, text)| json!({ "n": n, "text": text })).collect();
                fields.insert("has_diff".into(), json!(!diff.is_empty()));
                fields.insert("diff".into(), Value::Array(diff));
            }
        }
    }

    // The slot table: what the manifest declares, slot by slot, each with its measured half under it.
    let slots: Vec<Value> = rig
        .slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let (is_gait, is_free, is_once, detail) = match slot.playback {
                Playback::Free { speed } => (false, true, false, words.format(SPEED, &[("speed", &format!("{speed:.2}"))])),
                Playback::OneShot { speed } => (false, false, true, words.format(SPEED, &[("speed", &format!("{speed:.2}"))])),
                Playback::Gait { duration, phase_offset, cycle_distance } => {
                    let duration = format!("{duration:.3}");
                    let phase = format!("{phase_offset:+.3}");
                    let distance = format!("{cycle_distance:.3}");
                    let detail = match slot.tolerance {
                        // An explicit tolerance is a decision; it reads beside the number it governs.
                        Some(t) => words.format(
                            GAIT_TOLERANCE,
                            &[("duration", &duration), ("phase", &phase), ("distance", &distance), ("tolerance", &format!("{:.0}", t * 100.0))],
                        ),
                        None => words.format(GAIT, &[("duration", &duration), ("phase", &phase), ("distance", &distance)]),
                    };
                    (true, false, false, detail)
                }
            };
            // **One sub-line per slot, not three**: the note, the asset's own clip name (which is what makes the LEFTWARD mismatch
            // self-evidencing rather than folklore), and a kept-reason. Joined with an ASCII separator; the line wraps if it must.
            let asset_name = report.and_then(|r| r.clip_names.get(slot.clip)).and_then(Option::as_deref);
            let mut sub: Vec<String> = Vec::new();
            if let Some(note) = &slot.note {
                sub.push(note.clone());
            }
            if let Some(name) = asset_name {
                sub.push(words.format(ASSET_NAME, &[("name", name)]));
            }
            if let Some(reason) = &slot.keep {
                sub.push(words.format(KEPT_REASON, &[("reason", reason)]));
            }
            // A slot the asset cannot supply is drawn and says why (#679).
            let why = crate::anim_tab::a_clip_that_cannot_resolve(slot, i, report, &words);
            // **Declared above, measured below**: only gaits carry measured numbers.
            let measured = (is_gait.then_some(()))
                .and(report)
                .and_then(|r| r.slots.iter().find(|m| m.slot == i).map(|m| (r, m)))
                .map(|(r, m)| {
                    let skate = r.skates.iter().find(|s| s.slot == i);
                    let mut line = crate::anim_tab::slot_measured_line(m, skate, rig.scale);
                    if excluded.contains(&i) {
                        line.push_str(words.text(EXCLUDED));
                    }
                    line
                });
            json!({
                "slot": i, "clip": slot.clip,
                "is_gait": is_gait, "is_free": is_free, "is_once": is_once, "detail": detail,
                "skip_off": is_gait && !excluded.contains(&i), "skip_on": is_gait && excluded.contains(&i),
                "has_sub": !sub.is_empty(), "sub": sub.join(words.text(SUB_SEPARATOR)),
                "has_why": why.is_some(), "why": why.unwrap_or_default(),
                "has_measured": measured.is_some(), "measured": measured.unwrap_or_default(),
            })
        })
        .collect();
    fields.insert("has_slots".into(), json!(!slots.is_empty()));
    fields.insert("slots".into(), Value::Array(slots));

    // **Measured against the asset, under the table it is measuring.** A finding with no fix is a finding that gets read once, so each says
    // what to do, and a finding that says "fine" earns one line for ALL of them: the alert-fatigue rule the tolerance policy already cites.
    // Every Note and Bad still prints in full.
    let findings = report.map(|r| r.findings.as_slice()).unwrap_or_default();
    if !findings.is_empty() {
        let ok = findings.iter().filter(|f| f.level == Level::Ok).count();
        let mut lines: Vec<Value> = Vec::new();
        if ok > 0 {
            lines.push(json!({ "n": 0, "is_agree": true, "is_note": false, "is_bad": false, "count": ok, "text": "" }));
        }
        for f in findings.iter().filter(|f| f.level != Level::Ok) {
            let is_note = f.level == Level::Note;
            lines.push(json!({ "n": lines.len(), "is_agree": false, "is_note": is_note, "is_bad": !is_note, "count": 0, "text": f.text }));
        }
        fields.insert("has_findings".into(), json!(true));
        fields.insert("findings".into(), Value::Array(lines));
    }

    // **The plots**, under the findings they explain: a scalar verdict says a problem exists; the curves say where in the cycle it lives.
    let has_curves = report.is_some_and(|r| !r.curves.is_empty());
    if has_curves && plots.is_some() {
        fields.insert("has_plots".into(), json!(true));
        // The legend: which colour is which gait slot, labelled by the asset's clip name when it has one. The same rank walk
        // `render_plots` colours by: gait slots when the rig has any, else every free slot — lockstep or the legend lies.
        let mut legend = Vec::new();
        for (i, slot) in rig.slots.iter().enumerate() {
            let plotted = match slot.playback {
                Playback::Gait { .. } => true,
                Playback::Free { .. } => !rig.has_gaits(),
                _ => false,
            };
            if !plotted {
                continue;
            }
            // **A chip whose curve is missing says why** (#679): the legend is the plots' key, so a colour with no curve under it is the
            // one place a reader notices the slot went unplotted, and it must not have to guess.
            let index = i.to_string();
            let text = match crate::anim_tab::a_clip_that_cannot_resolve(slot, i, report, &words) {
                Some(why) => words.format(LEGEND_MISSING, &[("index", &index), ("why", &why)]),
                None => match report.and_then(|r| r.clip_names.get(slot.clip)).and_then(Option::as_deref) {
                    Some(name) => words.format(LEGEND_ENTRY, &[("index", &index), ("name", name)]),
                    None => words.format(LEGEND_CLIP, &[("index", &index), ("clip", &slot.clip.to_string())]),
                },
            };
            legend.push(json!({ "rank": legend.len(), "text": text }));
        }
        fields.insert("legend".into(), Value::Array(legend));
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Verbs
// ---------------------------------------------------------------------------------------------------------------------------------

/// The index a verb's `bind` named.
fn index_arg(call: &ViewCall, key: &str) -> Result<usize, String> {
    call.args
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("the call carried no `{key}`"))
}

/// **Land the bench on rig `to`, through the operation the arrows and an agent use** (E-002, #129 review): a click that wrote `selected`
/// itself was a second path to the same state, and `rig_walk` is where "landing on a rig is looking at one" is stated.
fn walk_to(call: &ViewCall, key: &str, project: Option<&crate::project::Project>, bench: &mut BenchState) -> Result<(), String> {
    let to = index_arg(call, key)?;
    let project = project.ok_or("no project is open to walk a rig in")?;
    crate::anim_tab::walk_through_operation(project, bench, &json!({ "to": to }));
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------------------------------------------------------------

/// **Where the bench's panels are to be mounted, once the views are read.** The spawn runs in `OnEnter`, which in a stepped editor is
/// before the first `Startup` and so before any view is read, and gooey builds a `ViewRoot` the frame it is spawned: a root spawned while
/// the views are not read is refused and never built. So the spawn only says so, and [`mount_the_bench`] spawns the roots in `Update`.
#[derive(Resource)]
struct MountBench;

/// `OnEnter(Screen::Editor)`: ask for the panels, which [`mount_the_bench`] makes.
pub(crate) fn ask_for_the_panels(mut commands: Commands) {
    commands.insert_resource(MountBench);
}

/// **Mount the two views in the docks**, the frame after they are asked for: each dock is its view's `ViewRoot`, so the panel the view
/// draws is the dock's own child, as every panel is, and the dock's widths are fitted to it (`chrome::fit_docks_to_the_window` reads the panels
/// that stand directly in a dock; a wrapper between them gave a left panel no width at the larger interface scales). The panel says
/// `anim_root`, which is `AnimRoot`, because `tiles::apply_mode` shows and hides the panels of a workspace by it.
fn mount_the_bench(mut commands: Commands, pending: Option<Res<MountBench>>, frame: Option<Res<crate::chrome::Frame>>) {
    let (Some(_), Some(frame)) = (pending, frame) else { return };
    for (view, dock) in [(DETAIL_VIEW, frame.left), (RIG_VIEW, frame.right)] {
        commands.entity(dock).insert(ViewRoot { view: view.to_owned() });
    }
    commands.remove_resource::<MountBench>();
}

/// **A panel drawn while the Animation workspace is the one shown is opened**: `tiles::apply_mode` shows and hides the panels of a workspace
/// when the workspace changes, and a panel drawn after that change (the first draw, or a view saved again) starts closed.
fn open_the_panels_the_workspace_shows(mode: Option<Res<Mode>>, mut panels: Query<&mut Node, Added<AnimRoot>>) {
    if !mode.is_some_and(|mode| *mode == Mode::Anim) {
        return;
    }
    for mut node in &mut panels {
        node.display = Display::Flex;
    }
}

/// **The filter box's text is the filter's readout**: the first text inside the box, which `filter::draw` writes.
fn wire_the_filter(mut commands: Commands, boxes: Query<&Children, Added<RigFilter>>, texts: Query<(), With<Text>>) {
    for children in &boxes {
        if let Some(text) = children.iter().find(|child| texts.contains(*child)) {
            commands.entity(text).insert(FilterText(Pane::Rigs));
        }
    }
}

/// **The rig the bench is on is the row that is selected**, from `BenchState::selected`: a row drawn (or drawn again) is marked the frame
/// it appears.
fn mark_the_selected_rig(
    mut commands: Commands,
    bench: Res<BenchState>,
    rows: Query<(Entity, &RigRow, Has<bevy::ui::Selected>)>,
    added: Query<(), Added<RigRow>>,
) {
    if !bench.is_changed() && added.is_empty() {
        return;
    }
    for (row, index, selected) in &rows {
        let want = index.0 == bench.selected;
        if want && !selected {
            commands.entity(row).insert(bevy::ui::Selected);
        } else if !want && selected {
            commands.entity(row).remove::<bevy::ui::Selected>();
        }
    }
}

/// **A legend entry is the colour of its curve.**
fn colour_the_legend(mut entries: Query<(&LegendRank, &mut TextColor), Added<LegendRank>>) {
    for (rank, mut colour) in &mut entries {
        colour.0 = crate::anim_plots::slot_ui_color(rank.0);
    }
}

/// **Register the bench's views: their words, sources, verbs, marks and systems.**
pub fn register(app: &mut App) {
    crate::chrome_files::ensure(app);
    crate::view_host::ensure(app);
    app.require_words(REQUIRED_WORDS);
    app.init_resource::<RigBenchOpen>();
    app.view_mark::<RigBench>("anim_rig_bench")
        .view_mark::<RigHeading>("anim_rig_heading")
        .view_mark::<RigToggleChord>("anim_rig_chord")
        .view_mark::<RigFilter>("anim_rig_filter")
        .view_mark::<RigList>("anim_rig_list")
        .view_data_mark::<RigRow>("anim_rig_row")
        .view_mark::<SlotPane>("anim_detail_pane")
        .view_mark::<RigToggleHere>("anim_detail_toggle")
        .view_mark::<GhostChip>("anim_detail_ghost_chip")
        .view_mark::<PlotReadout>("anim_detail_readout")
        .view_data_mark::<BenchSlotChip>("anim_detail_slot_chip")
        .view_data_mark::<JumpRow>("anim_detail_jump_row")
        .view_data_mark::<LegendRank>("anim_detail_legend_rank");
    app.add_view_source("anim_rig_state", rig_state);
    app.add_view_source("anim_detail_state", detail_state);
    app.add_view_source("anim_detail_scrub", scrub_line);
    app.add_view_verb("anim_rig_pick", |call: In<ViewCall>, mut bench: ResMut<BenchState>, project: Option<Res<crate::project::Project>>| {
        walk_to(&call, "index", project.as_deref(), &mut bench)
    });
    app.add_view_verb("anim_detail_jump", |call: In<ViewCall>, mut bench: ResMut<BenchState>, project: Option<Res<crate::project::Project>>| {
        walk_to(&call, "to", project.as_deref(), &mut bench)
    });
    app.add_view_verb("anim_detail_skip", |call: In<ViewCall>, bench: Res<BenchState>, mut exclude: ResMut<AdoptExclude>| {
        crate::anim_tab::toggle_skip(&bench, &mut exclude, index_arg(&call, "slot")?);
        Ok(())
    });
    app.add_view_verb("anim_detail_solo", |call: In<ViewCall>, keyboard: Res<ButtonInput<KeyCode>>, mut scrub: ResMut<BenchScrub>| {
        crate::anim_stage::solo_slot(&mut scrub, crate::keys::mod_held(&keyboard), index_arg(&call, "slot")?);
        Ok(())
    });
    app.add_view_verb(
        "anim_detail_ghost",
        |_: In<ViewCall>, mut ab: ResMut<BenchAb>, project: Option<Res<crate::project::Project>>, mut state: Option<ResMut<crate::editor::EditorState>>| {
            crate::anim_stage::toggle_ghost(&mut ab, project.as_deref(), state.as_deref_mut());
            Ok(())
        },
    );
    app.add_systems(
        Update,
        (
            // **After the Tiles mounts, so a release and a development build stand the panels in the same order.** The bench's panels are the docks' own
            // children, built where the dock is given its `ViewRoot`, and a development build builds every view again once it has read the checkout's
            // (a definition that now carries its file's lines is another definition): the panel then stands last in its dock, behind the Tiles mounts, which stay.
            // Mounted after them, a release stands it last at once (`a_development_build_draws_the_same_nodes_as_a_release`).
            mount_the_bench.after(crate::view_host::sync_views).after(crate::tiles::mount_the_tiles).before(ViewSet::Bind),
            (crate::view_widgets::anim::dress_the_bench, wire_the_filter, mark_the_selected_rig, colour_the_legend, open_the_panels_the_workspace_shows).after(ViewSet::Bind),
        ),
    );
}
