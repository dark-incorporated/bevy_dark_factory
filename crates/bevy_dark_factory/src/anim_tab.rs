//! **The animation bench** — what a rig's clips are, and whether the asset still agrees.
//!
//! The editor's third tab. `blueprint_model::clips` measures a GLB and `assets/blueprint/rigs.yaml` records
//! what the game plays; this is where an author sees both at once. The gap it closes is the one the
//! animation guide named: getting a gait's `(duration, phase_offset, cycle_distance)` was *"a manual offline step,
//! not a repo tool"*, and `src/site/staff_anim.rs` calls that measuring *"the largest hidden cost in
//! animating a new character"*.
//!
//! # It reads the manifest, and re-measures the asset beside it
//!
//! Every row shows the declared number and the measured one. That pairing is the point — a manifest
//! agreeing with itself proves nothing, and the failure this exists to catch is an artist re-exporting
//! a rig while the numbers stay where they were.
//!
//! # Same two panels as the other tabs
//!
//! Controls left, list right, both from [`crate::chrome`]. A third tab costs a `Mode` row and this
//! file rather than another copy of the panel furniture — which is why `chrome` was extracted first.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button as UiButton};
use blueprint_model::rig_check::{Level, Staleness};
use blueprint_model::rigs::{Playback, Rigs};

use crate::tiles::{AnimRoot, Mode};

/// How many manifest snapshots the bench keeps. The undo unit is the whole file's text — writes are
/// rare and a manifest is ~10 KB, so the cost of a text snapshot is nothing next to the cost of a
/// write that cannot be taken back.
const BENCH_HISTORY: usize = 64;

/// Which face the left pane shows.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// The selected rig's slot table, findings, plots and stage controls.
    #[default]
    One,
    /// The project-wide summary — every rig's worst finding, jump-to-detail.
    All,
}

/// **The rig manifest, under a project's root**: what the bench reads and writes, and what the finder lists the clips of (NV-11, #391).
pub const RIGS_FILE: &str = "assets/blueprint/rigs.yaml";

/// What the bench is looking at.
#[derive(Resource, Default)]
pub struct BenchState {
    /// The manifest, read on first entry to the tab.
    pub rigs: Option<Rigs>,
    /// The manifest's TEXT as loaded or last written — what `RigDoc` edits, and the undo unit.
    /// Kept beside `rigs` because the parsed value cannot reproduce the file's comments.
    pub text: Option<String>,
    /// Manifest texts to restore, newest last. Restored THROUGH `commit_text`, so an undo re-runs
    /// the same validation and atomic save as the write it takes back.
    undo: Vec<String>,
    redo: Vec<String>,
    /// Which rig, as an index into the manifest's sorted names.
    pub selected: usize,
    /// Whether the read has happened. Separate from `rigs.is_none()`, which is also true of a read
    /// that failed — and those two want different words on screen.
    pub loaded: bool,
    /// See [`crate::chrome::Status`]. This tab used to colour its one line by whether `rigs.yaml` had
    /// loaded — a fact about a file, not about the sentence being shown — so `NOT WRITTEN:` rendered
    /// in the same grey as `adopted` on every session where the manifest had parsed.
    pub status: crate::chrome::Status,
    /// One rig, or the whole project.
    pub view: View,
}

impl BenchState {
    /// The rig names, in manifest order. `Rigs` keeps a `BTreeMap`, so this is stable across runs —
    /// a list that reordered itself between sessions is one nobody can build a memory of
    /// (Samp 2011).
    pub fn names(&self) -> Vec<&str> {
        self.rigs
            .as_ref()
            .map(|r| r.rigs.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Push the pre-write text onto the undo stack. Called only after a write actually landed —
    /// the tiles idiom: `record` on `Ok`, never on refusal.
    fn record(&mut self, before: String) {
        if self.undo.len() >= BENCH_HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
    }

    /// **Take a manifest that was edited under the tab** (`anim_watch::sync_rigs_reload`, #202): hold it,
    /// keep the rig the author was on selected by NAME (a rig added ahead of it moves its index), and make
    /// the text it replaces one step of the tab's undo, as an adopt does. A selected rig the edit removed
    /// leaves the selection at the same place in the list, or at the last rig.
    pub(crate) fn take_edit(&mut self, rigs: Rigs, text: String) {
        let was = self.names().get(self.selected).map(|n| (*n).to_owned());
        // **Every manifest the watcher brings replaces the one before it, and that one is a step**
        // (#527). A `before != text` guard was tried here and was wrong: the fixture's first delivery
        // is byte-identical to what the tab read, so nothing recorded, and the next real edit had no
        // base at all. Recording unconditionally is right — a no-op re-read puts the same text on the
        // stack, which costs one step a person can undo to the same content, where skipping it costs
        // them the next real step entirely.
        if let Some(before) = self.text.take() {
            self.record(before);
        }
        self.rigs = Some(rigs);
        self.text = Some(text);
        let at = {
            let names = self.names();
            was.and_then(|name| names.iter().position(|n| *n == name))
                .unwrap_or_else(|| self.selected.min(names.len().saturating_sub(1)))
        };
        self.selected = at;
    }
}

/// One rig row, carrying its index.
#[derive(Component, Clone, Copy)]
struct RigRow(usize);

/// One summary row in the check-all view, carrying the rig index it jumps to.
#[derive(Component, Clone, Copy)]
struct JumpRow(usize);

/// The node the rig list is rebuilt into.
#[derive(Component)]
struct RigList;

/// **Transient per-slot adopt exclusion** — "adopt everything except slot 3, this once". The
/// durable opt-out is `keep:` in rigs.yaml (a recorded decision with a why); this is the trial
/// form, living only until the next manifest write. Its own resource, never a `BenchState` field:
/// the adopt path holds `BenchState` mutably. Keyed by rig NAME so a selection change cannot leak
/// one rig's excludes onto another.
#[derive(Resource, Default)]
pub struct AdoptExclude {
    pub rig: Option<String>,
    pub slots: std::collections::BTreeSet<usize>,
}

impl AdoptExclude {
    /// The exclusion set for `name` — empty unless the key matches.
    pub fn for_rig(&self, name: &str) -> std::collections::BTreeSet<usize> {
        if self.rig.as_deref() == Some(name) {
            self.slots.clone()
        } else {
            std::collections::BTreeSet::new()
        }
    }

    pub(crate) fn clear(&mut self) {
        self.rig = None;
        self.slots.clear();
    }
}

/// The per-gait-slot `[skip]` chip, carrying its slot index.
#[derive(Component, Clone, Copy)]
pub(crate) struct SkipChip(pub usize);

/// A skip-chip click toggles the slot in the transient exclude set. NOT mod-click on the row —
/// mod-click already means "mix in/out" on the stage chips, and one gesture with two meanings in
/// one panel is how muscle memory betrays people.
pub(crate) fn on_skip_click(
    activate: On<bevy::ui_widgets::Activate>,
    chips: Query<&SkipChip>,
    bench: Res<BenchState>,
    mut exclude: ResMut<AdoptExclude>,
) {
    let Ok(chip) = chips.get(activate.entity) else {
        return;
    };
    let Some(name) = bench.names().get(bench.selected).map(|s| (*s).to_owned()) else {
        return;
    };
    if exclude.rig.as_deref() != Some(name.as_str()) {
        exclude.rig = Some(name);
        exclude.slots.clear();
    }
    if !exclude.slots.remove(&chip.0) {
        exclude.slots.insert(chip.0);
    }
}

/// The node the selected rig's slot table is rebuilt into.
/// **The bench's slot pane**, `pub` since UI-58 (#244) so a test can scope its widget counts to the
/// pane rather than to the whole world (`Role::Row` is on every screen's tab strip).
#[derive(Component)]
pub struct SlotPane;

/// The transient line.
#[derive(Component)]
struct BenchLine;

pub struct AnimTabPlugin;

// One follower query, aliased, so `RigList` and its `ScrollPosition` sit on one line.
// `every_list_follows_its_selection` reads this file as text and checks exactly that.
type RigFollower<'w, 's> = Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform, &'static mut ScrollPosition), (With<RigList>, Without<RigRow>)>;

/// **The rig list follows its selection**, the same way the palette and the mesh lists do.
///
/// It was the one scrollable list with no follower at all: the arrows moved `BenchState::selected`
/// and the highlight walked off the bottom while the list stood still. Added when the other two were
/// re-keyed — *"can we fix that and get it pinned across the board?"*, 2026-08-16 — because "across
/// the board" is only true if the list that never had one gets one too.
///
/// Keyed on the selection through `chrome::Follow`, not on `BenchState::is_changed`: this resource
/// carries a status line and a measurement queue, both written most frames, which is precisely the
/// churn that made the other two followers dead code.
fn keep_rig_selection_on_screen(
    state: Res<BenchState>,
    rows: Query<(&RigRow, &ComputedNode, &UiGlobalTransform)>,
    mut lists: RigFollower<'_, '_>,
    mut follow: Local<crate::chrome::Follow<usize>>,
) {
    if !follow.should_scroll(Some(state.selected)) {
        return;
    }
    // A UI node's transform is its CENTRE, so the edges are the half-size either side.
    let Some((row_mid, row_half)) = rows
        .iter()
        .find(|(r, _, _)| r.0 == state.selected)
        .map(|(_, n, t)| (t.translation.y, n.size.y * 0.5))
    else {
        return;
    };
    for (list, list_tf, mut scroll) in &mut lists {
        // **A list that is put away is not scrolled** (#522): the walk still moves the selection (it is the bench's own cursor), and the
        // correction is made when the list is next drawn, because a `Display::None` node has no box to reveal a row inside of.
        if list.size().x <= 0.0 || list.size().y <= 0.0 {
            continue;
        }
        // Physical in, logical out — `ComputedNode` and `UiGlobalTransform` are physical pixels,
        // `ScrollPosition` is logical.
        let (at, max) = crate::chrome::scroll_bounds(list);
        if let Some(want) = crate::chrome::scroll_to_reveal(
            (row_mid, row_half),
            (list_tf.translation.y, list.size().y * 0.5),
            at,
            max,
            list.inverse_scale_factor,
        ) {
            scroll.0.y = want;
        }
    }
}

impl Plugin for AnimTabPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        app.add_systems(
            Update,
            keep_rig_selection_on_screen
                .run_if(in_state(crate::screen::Screen::Editor)),
        )
        .init_resource::<BenchState>()
            .init_resource::<crate::anim_watch::RigWatch>()
            .init_resource::<crate::anim_watch::MeasureQueue>()
            .init_resource::<crate::anim_watch::BenchReports>()
            .init_resource::<crate::anim_watch::BenchGeneration>()
            .init_resource::<crate::anim_stage::BenchScrub>()
            .init_resource::<crate::anim_stage::BenchAb>()
            .init_resource::<AdoptExclude>()
            .init_resource::<crate::anim_cache::BenchCache>()
            .init_resource::<crate::anim_stage::BenchCamera>()
            // The editor registers the game's blend pass once, here — the staged figure is driven
            // by the REAL machinery, which is the whole reason bevy_blueprint_anim is a crate.
            .add_plugins(bevy_blueprint_anim::PoseBlendPlugin)
            .add_systems(
                OnEnter(crate::screen::Screen::Editor),
                (
                    spawn_panels,
                    crate::anim_plots::create_plot_images,
                    crate::anim_stage::create_ghost_material,
                    // The persisted cache warms the reports before the first frame, so the STALE
                    // badge is truthful at startup rather than after the tab's first audit.
                    crate::anim_cache::load_bench_cache,
                ).after(crate::chrome::FrameSystems),
            )
            .add_systems(
                Update,
                ((
                    load_on_entry,
                    // Ungated: `keys::just_pressed` now refuses an `Anim` binding unless the Anim
                    // tab owns the keyboard, so a run condition here would be the second census
                    // this module exists to prevent.
                    move_selection.in_set(crate::keys::Phase::Act),
                    check_all_keys.in_set(crate::keys::Phase::Act),
                    adopt_measured.in_set(crate::keys::Phase::Act),
                    bench_history_keys.in_set(crate::keys::Phase::Act),
                    keep_selection_visible,
                    // **`Cmd`/`Ctrl`+`R` shows the list or puts it away** (#522). A key of the workspace, like the list's arrows, so it
                    // runs with the rest of the bench's input and refuses while a field owns the keyboard (the census does that).
                    toggle_the_rig_list.in_set(crate::keys::Phase::Act),
                    // The one measurement path: selection, the watcher and check-all feed the
                    // queue; the queue steps one rig per frame; the pane reads the reports.
                    crate::anim_watch::follow_the_rig_files,
                    crate::anim_watch::queue_selected,
                    crate::anim_watch::step_measure_queue,
                    // Ungated by the tab: a fact about `rigs.yaml` stays true while another tab is open.
                    crate::anim_watch::sync_rigs_reload,
                    crate::anim_watch::paint_stale_badge
                        .run_if(resource_changed::<crate::anim_watch::BenchGeneration>),
                    crate::anim_cache::save_bench_cache
                        .run_if(resource_changed::<crate::anim_watch::BenchGeneration>),
                    rebuild_list.run_if(
                        resource_changed::<BenchState>
                            .or_else(resource_changed::<crate::filter::Filters>),
                    ),
                    rebuild_slots.run_if(
                        resource_changed::<BenchState>
                            .or_else(resource_changed::<crate::anim_watch::BenchGeneration>)
                            .or_else(resource_changed::<AdoptExclude>),
                    ),
                    crate::anim_plots::render_plots.run_if(
                        resource_changed::<BenchState>
                            .or_else(resource_changed::<crate::anim_watch::BenchGeneration>)
                            .or_else(resource_changed::<crate::anim_stage::BenchAb>),
                    ),
                    refresh_line,
                    // The staged figure: spawned per selection, driven exactly like a game
                    // creature — after attach, before the blend pass writes the player.
                    // Nested: a flat `add_systems` tuple caps at 20 entries, the same
                    // `all_tuples!` ceiling as `add_plugins`' 15.
                    (
                        crate::anim_stage::drive_bench_stage,
                        crate::anim_stage::drive_bench_ghost,
                        crate::anim_stage::toggle_ghost_key.in_set(crate::keys::Phase::Act),
                        crate::anim_stage::cycle_cam_preset.in_set(crate::keys::Phase::Act),
                        crate::anim_stage::drive_bench_scrub
                            .in_set(crate::keys::Phase::Act)
                            .after(bevy_blueprint_anim::PoseAttachSet)
                            .before(bevy_blueprint_anim::PoseBlendSet),
                        crate::anim_stage::refresh_scrub_ui,
                        crate::anim_plots::drive_plot_hover,
                    ),
                ),)
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            .add_observer(on_rig_click)
            .add_observer(on_jump_click)
            .add_observer(crate::anim_stage::on_chip_click)
            .add_observer(crate::anim_stage::on_ghost_chip_click)
            .add_observer(on_skip_click);
    }
}

/// **The slot table's two fixed columns, as gooey `cell`s** (UI-58, #244; review fix).
///
/// A `cell`'s width is a multiple of **gooey's body type size**, and a cell **clips** what does not
/// fit. So the width has to hold the longest string the column draws: `0 - clip 14` is 11 glyphs of
/// `chrome::body_char_w` (6.6 px at the 11 px body) over that 11 px body, about 6.6 body sizes; and
/// `gait` is 4 glyphs, about 2.4. The first draft wrote 3.5 and 1.3 — about 38 px and 14 px — which
/// cut `0 - clip 14` after six glyphs and drew `ga` for `gait`: the very column this table exists to
/// line up. The numbers are computed from the character width rather than guessed.
fn slot_cell() -> f32 {
    SLOT_CHARS * crate::chrome::body_char_w() / crate::chrome::text::BODY.px()
}
/// See [`slot_cell`].
fn kind_cell() -> f32 {
    KIND_CHARS * crate::chrome::body_char_w() / crate::chrome::text::BODY.px()
}
/// The glyphs `0 - clip 14` takes, the widest first column a ten-slot rig draws.
const SLOT_CHARS: f32 = 11.0;
/// The glyphs of the widest kind word: `gait`, `free`, `once`.
const KIND_CHARS: f32 = 4.0;

/// **An indent one panel inset wide**, in body text sizes, for the lines that hang under a slot row:
/// a panel's inset (`STEP_PAD`, 12 px) plus the row's gap (`STEP_ROW`) over the body size — the 12 px the
/// old `margin: left(PAD)` stood for (review of #244).
fn indent_cell() -> f32 {
    (crate::chrome::space(crate::chrome::STEP_PAD) + crate::chrome::space(crate::chrome::STEP_ROW)) / crate::chrome::text::BODY.px()
}

fn spawn_panels(
    mut commands: Commands,
    frame: Res<crate::chrome::Frame>,
    // **A list heading's ink, from the editor's skin** (UI-02, #210).
    skin: Option<Res<bevy_gooey::GooeySkin>>,
) {
    let heading = crate::chrome::ListHeadingInk::of(skin.as_deref());
    crate::chrome::panel_root(
        &mut commands,
        &frame,
        crate::chrome::Side::Left,
        crate::style::metrics().layout.controls_w,
        true,
        true,
        // What a screen reader calls this panel (UI-30, #224).
        "ANIMATION",
    )
    .insert(AnimRoot)
    .with_children(|p| {
        // **`INSPECTOR`, like every other left dock** — left is the thing being inspected, right is
        // the list (the 2026-09-03 audit's F12, decision D9). `ANIMATION` named the door rather
        // than the panel's job, and the door strip above already says which door this is. `title`
        // rather than `list_heading` is the left/right half of the same rule; the argument is
        // written out once, at `tiles::spawn_tiles_panel`.
        crate::chrome::title(p, "INSPECTOR");
        p.spawn((
            Text::new(""),
            TextColor(crate::chrome::ink().dim),
            crate::chrome::typed(crate::chrome::text::LABEL),
            // No `Node` of its own: `chrome::title` carries the gap below itself and `panel_root`'s
            // `row_gap` carries the rest. The bare 6 that stood here was one of the four different
            // margins the audit counted above a heading, one per file (F8).
            BenchLine,
        ));
        // **Where the rig bench's chord is stated** (#522): the bench is put away by default, and its own heading goes with it, so the
        // sentence a person needs — that the bench exists and what opens it — stands here in the left panel, which is drawn whenever the
        // bench is. A control that can vanish has to say how it comes back, and this is the place it can say it from in both states.
        p.spawn((
            RigToggleHere,
            Text::new(rigs_toggle_words()),
            TextColor(crate::chrome::ink().dim),
            crate::chrome::typed(crate::chrome::text::LABEL),
            bevy::picking::Pickable::IGNORE,
        ));
        // FOLLOW-OK: a table, not a list. The slots are read and copied, not walked — there is no
        // highlight for the arrows to move, so the scroll exists for HEIGHT alone.
        // The slot table scrolls: a rig has up to ten slots and each is two lines with its measured
        // number under the declared one. The declared-beside-measured table is the block an author
        // asking about a gait is looking at, and the one worth handing to somebody else verbatim —
        // hence the `CopyPane`.
        crate::chrome::scroll_list(
            p,
            (
                SlotPane,
                crate::notice::CopyPane(&[crate::tiles::Mode::Anim]),
                crate::chrome::Control(crate::keys::ControlId::Detail),
            ),
        );
    });

    // **The rig bench is put away until it is asked for** (#522, the owner: *"I'd rather this not show by default, but a keyboard
    // shortcut (Cmd+some key) to show here so it may be opened quickly"*). The column below the panel's heading is `Display::None` at boot
    // — the 264 logical px the capture measures — and `Cmd`/`Ctrl`+`R` draws it.
    //
    // **The heading lives inside the column**, so the whole bench (its words, its filter and its list) is what is away; a heading that
    // stayed drawn would be a column on screen, which is the thing the issue asks to remove.
    //
    // **The chord is stated in the left panel**, which is drawn in both states — a control that can vanish has to say how it comes back,
    // and this one is a panel, so its own heading cannot be where the words are.
    crate::chrome::panel_root(
        &mut commands,
        &frame,
        crate::chrome::Side::Right,
        crate::style::metrics().layout.list_w,
        true,
        false,
        // What a screen reader calls this panel (UI-30, #224).
        "RIGS",
    )
    .insert(AnimRoot)
    .with_children(|p| {
        p.spawn((
            RigBench,
            // **A real layout node**: a column that grows into what the panel leaves, so the list is bounded by the panel's height
            // (`chrome::scroll_list` needs a definite height to clip against). `ShownFollow` writes its `display`.
            bevy_gooey::column(0.0),
            // Its children's gap is the sheet's `.anim-rig-bench`.
            bevy_gooey::StyleClass::of("anim-rig-bench"),
            bevy_gooey::TextFlow { grow: Some(1.0), ..default() },
            bevy_gooey::ShownFollow::closed(),
            bevy_gooey::Tooltip::new(format!("{}: show or hide this list", crate::keys::chord(crate::keys::Action::ToggleRigs))),
        ))
        .with_children(|list| {
            // The heading and the chord, then the filter and the list.
            list.spawn((
                (bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), ..default() }), crate::chrome::Gap::Tight.class()),
                RigHeading,
            ))
            .with_children(|row| {
                crate::chrome::list_heading_in(row, "RIGS", heading);
                row.spawn((
                    RigToggleChord,
                    Text::new(rigs_toggle_words()),
                    TextColor(heading.0),
                    crate::chrome::typed(crate::chrome::text::LABEL),
                    bevy::picking::Pickable::IGNORE,
                ));
            });
            crate::filter::spawn(list, crate::filter::Pane::Rigs, None);
            crate::chrome::scroll_list(list, (RigList, crate::chrome::Control(crate::keys::ControlId::Rigs)));
        });
    });
}

/// **The rig list's whole column**, so `toggle_the_rig_list` names one node. It carries `ShownFollow`.
#[derive(Component)]
pub struct RigBench;

/// **The `Cmd+R` the RIGS heading prints** (#522), rewritten when the person rebinds the verb.
#[derive(Component)]
pub struct RigToggleChord;

/// **The sentence in the left panel that says what shows the bench** (#522), drawn in both states.
#[derive(Component)]
pub struct RigToggleHere;

/// The heading row, so a test can find the pair (the words and the chord) as one line.
#[derive(Component)]
pub struct RigHeading;

/// **What the RIGS heading says about the chord**: `Cmd+R on a mac, Ctrl+R elsewhere`, as the census spells it — so the heading and the
/// key badge name one chord and a rebind moves both.
pub fn rigs_toggle_words() -> String {
    format!("{} shows the rig bench", crate::keys::chord(crate::keys::Action::ToggleRigs))
}

/// **`Cmd`/`Ctrl`+`R` shows the rig list, or puts it away** (#522), and each press says which it did in the heading's tooltip.
///
/// The list's `display` is the state; this writes it. It runs whether or not the panel is drawn, because a chord is a key of the window and
/// the owner asked for "a keyboard shortcut … so it may be opened quickly", not for a click on a visible control.
fn toggle_the_rig_list(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut benches: Query<&mut Node, With<RigBench>>,
    mut chords: Query<&mut Text, With<RigToggleHere>>,
) {
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::ToggleRigs) {
        return;
    }
    // **The key dispatches the operation an agent calls** (E-002, #129), the shape `notice::toggle_journal` set: up or down is
    // the operation's answer, read from the list's own `display` and written back after it, so the chord and an MCP call change the
    // same thing and `view_toggle_rigs` is the one place that decides what a toggle means.
    let open = benches.iter().any(|node| node.display != Display::None);
    let mut ctx = crate::ops::Ctx {
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { rigs_open: open, ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let outcome = crate::ops::dispatch(&mut ctx, "view_toggle_rigs", &serde_json::json!({}));
    let open = ctx.view.map(|view| view.rigs_open).unwrap_or(open);
    let _ = outcome;
    let want = if open { Display::Flex } else { Display::None };
    for mut node in &mut benches {
        if node.display != want {
            node.display = want;
        }
    }
    // **The sentence stays true in both states**: the workspace's own words, and the operation's summary in the hover so a person
    // can read what the last press did.
    let words = rigs_toggle_words();
    for mut text in &mut chords {
        if text.0 != words {
            text.0.clone_from(&words);
        }
    }
}

/// Read the manifest the first time the tab is opened.
///
/// Lazy, on the precedent the tiles scan sets: a session that never opens this tab should not pay for
/// it. Loud on failure — a bench with no manifest has nothing to show, and saying so beats an empty
/// list that looks like "this project has no rigs".
fn load_on_entry(
    mode: Res<Mode>,
    project: Res<crate::project::Project>,
    mut bench: ResMut<BenchState>,
    mut queue: ResMut<crate::anim_watch::MeasureQueue>,
    reports: Res<crate::anim_watch::BenchReports>,
) {
    if *mode != Mode::Anim || bench.loaded {
        return;
    }
    bench.loaded = true;
    let path = project.root.join(RIGS_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => match Rigs::parse(&text) {
            Ok(rigs) => {
                bench.status.note(format!("{} rig(s) in this project", rigs.rigs.len()));
                // **Check-all runs on open — for whatever is not already measured.** The audit
                // should not wait to be asked for: unmeasured rigs enter the queue now (one
                // measures per frame), so the stale badge and the C summary are warm from the
                // first entry. Already-measured rigs are the watcher's to keep fresh — measuring
                // them again would say nothing new. The selected rig still jumps the line via
                // `queue_selected`. Lazy-load stands — a session that never opens the tab pays
                // nothing.
                for name in rigs.rigs.keys() {
                    if !reports.by_rig.contains_key(name) {
                        queue.push_back_unique(name);
                    }
                }
                bench.rigs = Some(rigs);
                bench.text = Some(text);
            }
            // The manifest is on disk and unreadable — the tab has nothing to show and the author
            // has a file to fix. Exactly what the block is for.
            Err(e) => bench.status.problem(format!("rigs.yaml: {e}")),
        },
        // **A project with no rigs file has no rigs, which is not a fault** (#302): every new project
        // starts so, and the panel said `cannot read <a path inside the project>` on its first open.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bench.status.note("no rigs in this project yet".to_owned()),
        Err(e) => bench.status.problem(format!("cannot read rigs.yaml: {e}")),
    }
}

/// **The one door to disk for the manifest.** Parse and validate the candidate text, then write it atomically; the parsed
/// manifest comes back so the caller can adopt it once the write has landed, and a failure leaves the file as it was. The
/// bench's history step (`ops::rig_history_step`) and [`commit_text`] both write through here.
pub(crate) fn write_manifest(root: &std::path::Path, new_text: &str) -> Result<Rigs, String> {
    let parsed = Rigs::parse(new_text)?;
    blueprint_model::save::save_atomic(&root.join(RIGS_FILE), new_text)?;
    Ok(parsed)
}

/// **Write a manifest and adopt it in memory**, the `tiles::commit_measured` shape, for the unit tests below that drive the
/// bench without the operation. A failure leaves both the file and the in-memory state exactly as they were.
#[cfg(test)]
fn commit_text(
    root: &std::path::Path,
    bench: &mut BenchState,
    new_text: String,
) -> Result<(), String> {
    let parsed = write_manifest(root, &new_text)?;
    bench.rigs = Some(parsed);
    bench.text = Some(new_text);
    Ok(())
}

/// **Adopt measured values for the selected rig straight into the bench**, without the operation: the
/// door the unit tests below drive. The key and an agent go through `rig_adopt_measured`, which shares
/// [`adopt_text`], the body that measures, rewrites each unkept gait slot through
/// [`blueprint_model::rigs_edit::RigDoc`], stamps provenance and refuses the whole write unless the
/// edited text parses back to precisely the value it built in memory — `replace_field`'s key search
/// is textual, and corruption must be refused, never written.
#[cfg(test)]
fn adopt(
    root: &std::path::Path,
    bench: &mut BenchState,
    exclude: &AdoptExclude,
) -> Result<String, String> {
    let text = bench.text.clone().ok_or("no manifest loaded")?;
    let name = bench
        .names()
        .get(bench.selected)
        .map(|s| (*s).to_owned())
        .ok_or("no rig selected")?;
    let adopted = adopt_text(root, &text, &name, &exclude.for_rig(&name))?;
    commit_text(root, bench, adopted.text.clone())?;
    bench.record(text);
    Ok(adopted.said(&name))
}

/// What [`adopt_text`] worked out: the manifest as it would be written, and how many values it wrote
/// and how many gait slots it held back.
pub(crate) struct Adopted {
    pub text: String,
    pub wrote: usize,
    pub kept: usize,
    pub skipped: usize,
}

impl Adopted {
    /// The receipt a person and an agent are both told.
    pub fn said(&self, name: &str) -> String {
        let mut held = Vec::new();
        if self.kept > 0 {
            held.push(format!("{} kept", self.kept));
        }
        if self.skipped > 0 {
            held.push(format!("{} skipped", self.skipped));
        }
        format!(
            "wrote {} value(s) + provenance for '{name}'{}",
            self.wrote,
            if held.is_empty() { String::new() } else { format!(" ({})", held.join(", ")) }
        )
    }
}

/// **The adoption, computed and checked and not written**: the one body the Anim tab's Enter and the
/// `rig_adopt_measured` operation share, so the refusals, the provenance stamp and the parse-back guard
/// have one answer. `text` is the manifest as it stands, `excluded` the gait slots held back for this
/// write only.
pub(crate) fn adopt_text(
    root: &std::path::Path,
    text: &str,
    name: &str,
    excluded: &std::collections::BTreeSet<usize>,
) -> Result<Adopted, String> {
    let name = name.to_owned();
    let rigs = Rigs::parse(text)?;
    let rig = rigs
        .get(&name)
        .cloned()
        .ok_or_else(|| format!("no rig named `{name}`"))?;
    if !rig.has_gaits() {
        return Err(format!("'{name}' has no gait slots — nothing to adopt"));
    }

    let path = root.join("assets").join(&rig.mesh);
    let (glb, hash) = blueprint_model::glb::Glb::open_fingerprinted(&path)?;
    let clip_infos = blueprint_model::clips::clips(&glb);
    let current = blueprint_model::rig_check::staleness(&rig, hash)
        == blueprint_model::rig_check::Staleness::Current;
    let report = blueprint_model::rig_check::check_rig(&glb, &name, &rig, current);

    let mut doc = blueprint_model::rigs_edit::RigDoc::open(text, &name)?;
    // The in-memory expectation the written text must parse back to.
    let mut trial = rigs.clone();
    let trial_rig = trial
        .rigs
        .get_mut(&name)
        .ok_or_else(|| format!("no rig named `{name}`"))?;

    let mut wrote = 0usize;
    let mut kept = 0usize;
    let mut skipped = 0usize;
    for (i, slot) in rig.slots.iter().enumerate() {
        let Playback::Gait {
            duration: d0,
            phase_offset: p0,
            cycle_distance: c0,
        } = slot.playback
        else {
            continue;
        };
        if slot.keep.is_some() {
            kept += 1;
            continue;
        }
        // The transient exclude: skipped exactly like a kept slot, but only for this write.
        if excluded.contains(&i) {
            skipped += 1;
            continue;
        }
        let Some(m) = report.slots.iter().find(|m| m.slot == i) else {
            continue;
        };
        let mut adopted = (d0, p0, c0);
        let dur = blueprint_model::yaml_surgery::fmt_number(m.duration);
        doc.edit_slot_field(i, "duration", &dur)?;
        adopted.0 = m.duration;
        wrote += 1;
        if let Some(ph) = m.phase_offset {
            doc.edit_slot_field(i, "phase_offset", &blueprint_model::yaml_surgery::fmt_number(ph))?;
            adopted.1 = ph;
            wrote += 1;
        }
        if let Some(raw) = m.cycle_distance {
            let world = raw * rig.scale;
            doc.edit_slot_field(i, "cycle_distance", &blueprint_model::yaml_surgery::fmt_number(world))?;
            adopted.2 = world;
            wrote += 1;
        }
        if let Some(s) = trial_rig.slots.get_mut(i) {
            s.playback = Playback::Gait {
                duration: adopted.0,
                phase_offset: adopted.1,
                cycle_distance: adopted.2,
            };
        }
    }
    if wrote == 0 {
        return Err(if kept + skipped > 0 {
            format!(
                "all of '{name}'s gait slots are kept or skipped ({kept} kept, {skipped} \
                 skipped) — nothing to write"
            )
        } else {
            format!("nothing measurable on '{name}' — nothing to write")
        });
    }

    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "the system clock is before 1970")?
        .as_secs();
    let stamp = blueprint_model::rigs::Provenance {
        glb_fnv1a: blueprint_model::rigs::fingerprint_string(hash),
        clips: clip_infos.len(),
        clip_names: clip_infos
            .iter()
            .map(|c| c.name.clone().unwrap_or_default())
            .collect(),
        tool: blueprint_model::rigs::BENCH_TOOL_VERSION,
        date: blueprint_model::rig_check::civil_date_utc(secs),
    };
    trial_rig.provenance = Some(stamp.clone());
    doc.set_rig_field(
        "provenance",
        &blueprint_model::rigs_edit::provenance_yaml(&stamp),
    )?;

    let new_text = doc.render();
    // The parse-back equality guard. `fmt_f32` round-trips exactly, so equality here is exact.
    let parsed = Rigs::parse(&new_text)?;
    if parsed != trial {
        return Err("the edit did not land where intended — refusing to write".to_owned());
    }
    Ok(Adopted { text: new_text, wrote, kept, skipped })
}

/// Enter, in the Anim context.
fn adopt_measured(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Res<crate::project::Project>,
    mut bench: ResMut<BenchState>,
    mut exclude: ResMut<AdoptExclude>,
    mut reports: ResMut<crate::anim_watch::BenchReports>,
    mut generation: ResMut<crate::anim_watch::BenchGeneration>,
) {
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::AdoptMeasured) {
        return;
    }
    // A failed write REPLACES the message — an author told "adopted" by a program that could not
    // write the file has been told something untrue (the `tiles::persist` rule). It now goes to a
    // different slot as well, so it survives whatever the author does next.
    //
    // **The write is the `rig_adopt_measured` operation** (#129 slice 13): the same change an agent's
    // `apply` makes, with the person's source in the log. The tab then reads the manifest back so what
    // it holds is what the file holds.
    let Some(name) = bench.names().get(bench.selected).map(|s| (*s).to_owned()) else {
        bench.status.problem("NOT WRITTEN: no rig selected".to_owned());
        return;
    };
    let path = project.root.join(RIGS_FILE);
    // **The text on disk now is what the operation replaces**, so it is what the tab's undo puts back:
    // the tab may hold older text than the file when the file was edited under it (by hand, or by an
    // agent's adoption), and undoing to the held text would discard that edit too.
    let before = std::fs::read_to_string(&path).ok();
    let skip: Vec<usize> = exclude.for_rig(&name).into_iter().collect();
    match crate::editor::adopt_rig_measured(&project, &name, &skip) {
        Ok(said) => {
            crate::anim_watch::invalidate(&mut reports, &mut generation);
            // The excludes were about the text that just changed; a stale set silently shaping
            // the NEXT adopt would be the two-paths bug in miniature.
            exclude.clear();
            let read_back = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
                .and_then(|text| Rigs::parse(&text).map(|rigs| (rigs, text)));
            match read_back {
                Ok((rigs, text)) => {
                    if let Some(before) = before {
                        bench.record(before);
                    }
                    bench.rigs = Some(rigs);
                    bench.text = Some(text);
                    // The manifest may have gained or lost rigs since it was read: keep the same rig selected.
                    if let Some(at) = bench.names().iter().position(|n| *n == name) {
                        bench.selected = at;
                    }
                    bench.status.note(said);
                }
                Err(e) => bench.status.problem(format!("written, but the tab could not read rigs.yaml back: {e}")),
            }
        }
        Err(e) => bench.status.problem(format!("NOT WRITTEN: {e}")),
    }
}

/// Cmd+Z / Shift+Cmd+Z, in the Anim context. **Through `rig_history_step`** (E-002, #129 slice 35), the operation an agent calls:
/// the stacks, the validation, the atomic write and the sentence are its, and a refused step costs no entry because the answer
/// is applied only when the write landed. The bench's reports are measured again and the trial exclusions go, as after an adopt.
fn bench_history_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    project: Res<crate::project::Project>,
    mut bench: ResMut<BenchState>,
    mut exclude: ResMut<AdoptExclude>,
    mut reports: ResMut<crate::anim_watch::BenchReports>,
    mut generation: ResMut<crate::anim_watch::BenchGeneration>,
) {
    let undo = crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::UndoBench);
    let redo = crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::RedoBench);
    if !undo && !redo {
        return;
    }
    let mut ctx = crate::ops::Ctx {
        project: Some(project.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View {
            rig: crate::ops_view::RigCursor { history: bench.history(), ..bench.cursor() },
            ..Default::default()
        }),
        ..crate::ops::Ctx::default()
    };
    let params = serde_json::json!({ "by": if undo { "back" } else { "forward" } });
    match crate::ops::dispatch(&mut ctx, "rig_history_step", &params) {
        Ok(crate::ops::Applied::Done { .. }) => {
            if let Some(view) = ctx.view.take() {
                bench.take_step(&view.rig.history, &mut exclude, &mut reports, &mut generation);
            }
        }
        // Nothing to step is guidance, as it always was: a note the next keystroke replaces. Any other refusal (the manifest
        // could not be written) is a problem.
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => {
            use crate::ops::rig_history_step::{NOTHING_TO_REDO, NOTHING_TO_UNDO};
            if e.0 == NOTHING_TO_UNDO || e.0 == NOTHING_TO_REDO {
                bench.status.note(e.0);
            } else {
                bench.status.problem(e.0);
            }
        }
    }
}

/// **Keep the selection inside the filtered list.**
///
/// The selection indexes the WHOLE manifest, so filtering to `val` left the panel describing
/// `cipher_field` while the list offered only `valkyrie` — a detail pane about a row that is not on
/// screen. Narrowing to one row should land on it.
fn keep_selection_visible(filters: Res<crate::filter::Filters>, mut bench: ResMut<BenchState>) {
    if !filters.is_changed() {
        return;
    }
    let pane = crate::filter::Pane::Rigs;
    let names: Vec<String> = bench.names().iter().map(|s| (*s).to_owned()).collect();
    if names.is_empty() {
        return;
    }
    let visible = |i: usize| names.get(i).is_some_and(|n| filters.keeps(pane, n));
    if visible(bench.selected) {
        return;
    }
    // The first row that survives — and if none does, leave the selection alone rather than jumping
    // it somewhere arbitrary the moment a filter matches nothing mid-word.
    if let Some(first) = (0..names.len()).find(|i| visible(*i)) {
        bench.selected = first;
    }
}

impl BenchState {
    /// **The bench's list and cursor as a value**, which is what `rig_walk` moves (E-002, #129 slice 24).
    pub(crate) fn cursor(&self) -> crate::ops_view::RigCursor {
        crate::ops_view::RigCursor {
            names: self.names().into_iter().map(str::to_owned).collect(),
            selected: self.selected,
            all: self.view == View::All,
            // **No `history` here** (#527). This carried `self.history()` for a while and it was the
            // bug: `commit` writes `view.rig.history = after`, and a cursor that *also* fills it makes
            // the operation read a step that has already been applied. Main never filled it and the
            // four rig tests pass; filling it broke both of them. Measured by reverting this one line
            // on the branch: 4/4 pass. Left as main has it, and the empty-field question goes back to
            // whoever decides what `RigCursor::history` is for.
            ..Default::default()
        }
    }

    /// **The cursor with the rigs already measured**, so `rig_check_all` can say which are left (E-002, #129 slice 32).
    pub(crate) fn cursor_with(&self, reports: &crate::anim_watch::BenchReports) -> crate::ops_view::RigCursor {
        let measured = self.names().into_iter().filter(|n| reports.by_rig.contains_key(*n)).map(str::to_owned).collect();
        crate::ops_view::RigCursor { measured, ..self.cursor() }
    }

    /// **Take what `rig_check_all` answered**: queue the rigs it named for the watcher, show the project-wide summary and say
    /// how many are being measured. The key and an agent's call both come through here, so the status line is the same.
    /// A cursor that carries no check is left alone.
    pub(crate) fn take_check(&mut self, cursor: &crate::ops_view::RigCursor, queue: &mut crate::anim_watch::MeasureQueue) {
        if !cursor.check.made {
            return;
        }
        for name in &cursor.check.queued {
            queue.push_back_unique(name);
        }
        if self.view != View::All {
            self.view = View::All;
        }
        self.status.note(crate::ops::rig_check_all::says(cursor.check.queued.len()));
    }

    /// **Whether the bench is already where an operation answered.** Compared first by the caller, because a write through
    /// a `ResMut` marks the bench changed and every system gated on a change redoes its work for a call that moved nothing.
    pub(crate) fn is_at(&self, cursor: &crate::ops_view::RigCursor) -> bool {
        self.selected == cursor.selected && (self.view == View::All) == cursor.all
    }

    /// **Put the bench where an operation answered**: the rig, and one rig's face rather than the summary.
    pub(crate) fn set_cursor(&mut self, cursor: &crate::ops_view::RigCursor) {
        self.selected = cursor.selected;
        self.view = if cursor.all { View::All } else { View::One };
    }

    /// **The bench's own history as a value**, for `rig_history_step` to step (E-002, #129 slice 35), and for a test to read.
    pub fn history(&self) -> crate::ops_view::RigHistory {
        crate::ops_view::RigHistory { text: self.text.clone(), undo: self.undo.clone(), redo: self.redo.clone(), stepped: None }
    }

    /// **Take what `rig_history_step` answered**: the manifest it wrote, the stacks it moved and its sentence. The reports are
    /// measured again and the trial exclusions go, because both were about the text that was just replaced. A history that did
    /// not step is left alone, and the selection stays on the same rig by NAME, as an edit under the tab keeps it (a rig added ahead of
    /// it moves its index): a rig the step removed leaves it at the same place in the list, or on the last rig if the list shrank.
    pub(crate) fn take_step(
        &mut self,
        history: &crate::ops_view::RigHistory,
        exclude: &mut AdoptExclude,
        reports: &mut crate::anim_watch::BenchReports,
        generation: &mut crate::anim_watch::BenchGeneration,
    ) {
        let (Some(back), Some(text)) = (history.stepped, history.text.as_ref()) else {
            return;
        };
        // The operation validated the text before it wrote it; a text that no longer parses is a defect to say, not to swallow.
        let rigs = match Rigs::parse(text) {
            Ok(rigs) => rigs,
            Err(e) => {
                self.status.problem(format!("written, but the tab could not read rigs.yaml back: {e}"));
                return;
            }
        };
        let was = self.names().get(self.selected).map(|n| (*n).to_owned());
        self.rigs = Some(rigs);
        self.text = Some(text.clone());
        self.undo = history.undo.clone();
        self.redo = history.redo.clone();
        self.selected = {
            let names = self.names();
            was.and_then(|name| names.iter().position(|n| *n == name)).unwrap_or_else(|| self.selected.min(names.len().saturating_sub(1)))
        };
        crate::anim_watch::invalidate(reports, generation);
        exclude.clear();
        self.status.note(crate::ops::rig_history_step::says(back));
    }
}

fn move_selection(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    time: Res<Time>,
    mut repeat: ResMut<crate::keys::Repeat>,
    mut bench: ResMut<BenchState>,
    // `Option`, because a door with no project has no rig list to walk and a missing `Res` panics.
    project: Option<Res<crate::project::Project>>,
) {
    // Held arrows walk the list at the shared [`crate::keys::REPEAT_SECS`] cadence — the same
    // helper the aim keys ride, so every held key in the editor has one rhythm. Shift is the long
    // stride, five at a time, the same bargain the tiles lists strike.
    let dt = time.delta_secs();
    // **A press and a repeat are told apart here** (E-002, #129 review M2): the press writes the log's one line, a
    // held key's repeats move the same cursor without one.
    let down = crate::keys::repeating_fire(&keyboard, *live, crate::keys::Action::NextRig, &mut repeat, dt);
    let up = crate::keys::repeating_fire(&keyboard, *live, crate::keys::Action::PrevRig, &mut repeat, dt);
    let (by, when) = match (down, up) {
        (Some(fire), _) => ("next", fire),
        (None, Some(fire)) => ("prev", fire),
        (None, None) => return,
    };
    let rows = if crate::keys::SHIFT_KEYS.iter().any(|k| keyboard.pressed(*k)) { crate::ops::list_walk::STRIDE_ROWS } else { 1 };
    // **The key dispatches the operation an agent calls** (E-002, #129 slice 24), and the rule — the list is a ring, and a
    // stride is clamped below its length — lives there once. A refusal (no rigs) leaves the bench where it was, as the key did.
    //
    // **A door with no project still walks.** This returned early when the project was absent (E-002, #129 review), which
    // was a regression: the rig list is the bench's own, read from `rigs.yaml` when the bench was built, and the arrows
    // worked here before the migration. `rig_walk` needs the project for nothing, so `None` travels and the walk happens.
    let mut ctx = crate::ops::Ctx {
        project: project.as_deref().cloned(),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { rig: bench.cursor(), ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let _ = match when {
        crate::keys::Fire::Press => crate::ops::dispatch(&mut ctx, "rig_walk", &serde_json::json!({ "by": by, "rows": rows })),
        crate::keys::Fire::Repeat => crate::ops::dispatch_repeat(&mut ctx, "rig_walk", &serde_json::json!({ "by": by, "rows": rows })),
    };
    if let Some(view) = ctx.view.take()
        && !bench.is_at(&view.rig)
    {
        bench.set_cursor(&view.rig);
    }
}

fn on_rig_click(
    activate: On<Activate>,
    rows: Query<&RigRow>,
    mut bench: ResMut<BenchState>,
    project: Option<Res<crate::project::Project>>,
) {
    // **`Option`, because this is a GLOBAL observer** — it fires for any `Activate` anywhere in the application, and in
    // Bevy 0.20 a missing resource panics at param validation rather than skipping.
    let (Ok(row), Some(project)) = (rows.get(activate.entity), project) else {
        return;
    };
    // **Through the operation the arrows and an agent use** (E-002, #129 review): a click that wrote `selected` itself was
    // a second path to the same state, and `rig_walk` is where "landing on a rig is looking at one" is stated.
    walk_through_operation(&project, &mut bench, &serde_json::json!({ "to": row.0 }));
}

/// A summary row click: land on the rig it names.
fn on_jump_click(
    activate: On<Activate>,
    rows: Query<&JumpRow>,
    mut bench: ResMut<BenchState>,
    project: Option<Res<crate::project::Project>>,
) {
    // **`Option`, because this is a GLOBAL observer**, as [`on_rig_click`] is.
    let (Ok(row), Some(project)) = (rows.get(activate.entity), project) else {
        return;
    };
    // **Through the operation**, as [`on_rig_click`] is: the summary's rows land on the same cursor.
    walk_through_operation(&project, &mut bench, &serde_json::json!({ "to": row.0 }));
}

/// **Dispatch `rig_walk` with the bench's cursor in `Ctx::view`, and write the answer back only when it moved.**
///
/// The arrows, a rig row's click and a summary row's click all come through here (E-002, #129 slice 24), so the rule
/// that landing on a rig is looking at one is stated once, in the operation. Compared before writing, because a write
/// through a `ResMut` marks the bench changed and every system gated on that rebuilds.
fn walk_through_operation(project: &crate::project::Project, bench: &mut BenchState, params: &serde_json::Value) {
    let mut ctx = crate::ops::Ctx {
        project: Some(project.clone()),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { rig: bench.cursor(), ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let _ = crate::ops::dispatch(&mut ctx, "rig_walk", params);
    if let Some(view) = ctx.view.take()
        && !bench.is_at(&view.rig)
    {
        bench.set_cursor(&view.rig);
    }
}

/// C, in the Anim context: measure every rig through the one queue and show the summary. The audit
/// nobody performs when it costs sixteen clicks costs one key.
fn check_all_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    mut bench: ResMut<BenchState>,
    mut queue: ResMut<crate::anim_watch::MeasureQueue>,
    reports: Res<crate::anim_watch::BenchReports>,
    project: Option<Res<crate::project::Project>>,
) {
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::CheckAllRigs) {
        return;
    }
    // **Through `rig_check_all`**, the operation an agent calls (E-002, #129 slice 32): which rigs are unmeasured, the summary
    // face and the sentence are its. Only what is unmeasured: reports persist for the session and the watcher re-measures on a
    // real change, so a second C is an instant summary, not a rescan that says nothing new. **A bench with no project has no
    // log to write**, so it dispatches without one, as the camera does.
    let root = project.as_deref().map(|p| p.root.clone());
    let mut ctx = crate::ops::Ctx {
        root: root.clone(),
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { rig: bench.cursor_with(&reports), ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let applied = if root.is_some() {
        crate::ops::dispatch(&mut ctx, "rig_check_all", &serde_json::json!({}))
    } else {
        crate::ops::dispatch_repeat(&mut ctx, "rig_check_all", &serde_json::json!({}))
    };
    match applied {
        Ok(crate::ops::Applied::Done { .. }) => {
            if let Some(view) = ctx.view.take() {
                bench.take_check(&view.rig, &mut queue);
            }
        }
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => bench.status.problem(e.0),
    }
}

/// **The rig bench's ink, from the editor's skin** (UI-02, #210).
///
/// Seven inks carry the whole bench: a slot's name, a staleness verdict, a stale slot's warning, the
/// chosen rig, the ground a slot row stands on, a column label, and the ground of a chip that is on.
/// **Each falls back to its `chrome.rs` constant**, the seam `chrome::RowFills` established, so a
/// harness with no skin draws the shipped palette and no protected test re-pins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BenchInk {
    /// A slot's name, and a rig's.
    pub read: Color,
    /// A verdict that says nothing is wrong — looked at, not read.
    pub quiet: Color,
    /// A stale slot: the one verdict that is a warning.
    pub danger: Color,
    /// The rig the bench is on.
    pub accent: Color,
    /// A slot row's ground.
    pub rest: Color,
    /// A column's label — the quietest ink on the bench, one step under [`BenchInk::quiet`].
    pub label: Color,
    /// The ground of a chip that is on, so the one chip a reader can see is one they can find.
    pub on: Color,
}

impl BenchInk {
    /// The shipped palette, for a build with no skin — the one place the seven constants the bench
    /// used to read at its call sites are still named, so the fallback is written once.
    pub fn shipped() -> BenchInk {
        let ink = crate::chrome::ink();
        BenchInk {
            read: ink.text,
            quiet: ink.dim,
            danger: ink.danger,
            accent: ink.accent,
            rest: ink.row_bg,
            label: ink.label,
            on: ink.row_selected,
        }
    }

    /// The skin's ink where it has one, the shipped constants where it does not.
    pub fn of(skin: Option<&bevy_gooey::GooeySkin>) -> BenchInk {
        let Some(skin) = skin else {
            return BenchInk::shipped();
        };
        BenchInk {
            read: skin.text,
            quiet: skin.text_muted,
            danger: skin.danger,
            accent: skin.accent,
            rest: skin.surface_raised,
            // A named tone, like `key` elsewhere: gooey has no field for a column's quiet label. The
            // editor's own skin does not carry one (its tone set is pinned exactly by
            // `the_skin_carries_the_editors_other_colours`), so this falls back to `LABEL` — the
            // colour the bench has always drawn — and a **project's** skin that names `label` gets the
            // column quieted in its own palette rather than the editor's.
            label: skin.tone("label").unwrap_or(crate::chrome::ink().label),
            // A rung of the elevation ladder, not a tone: `ROW_SELECTED` is the seventh step.
            on: skin.surface_at(6),
        }
    }
}

fn rebuild_list(
    mut commands: Commands,
    bench: Res<BenchState>,
    filters: Res<crate::filter::Filters>,
    lists: Query<Entity, With<RigList>>,
    // **The list's ink, from the editor's skin** (UI-02, #210).
    skin: Option<Res<bevy_gooey::GooeySkin>>,
) {
    let read = BenchInk::of(skin.as_deref()).read;
    let pane = crate::filter::Pane::Rigs;
    let names = bench.names();
    for list in &lists {
        commands.entity(list).despawn_related::<Children>();
        commands.entity(list).with_children(|p| {
            for (ix, name) in names.iter().enumerate() {
                if !filters.keeps(pane, name) {
                    continue;
                }
                crate::chrome::list_row(p, ix == bench.selected, RigRow(ix)).with_children(|row| {
                    // **A rig's name breaks inside its row** (#494): a bare `Text` kept its whole width, so a long name was drawn
                    // past the RIGS panel's border (measured, 392 px at the capture's window).
                    crate::chrome::fill_text(row, (*name).to_owned(), read, crate::chrome::text::LABEL);
                });
            }
        });
    }
}

/// The selected rig's slot table: what the manifest declares, slot by slot.
/// The measured half of a gait slot's row — `measured: 1.402s  ph +0.020  1.386m`, mirroring the
/// declared detail column so the pair reads as declared-above-measured. Distances arrive in FILE
/// units on `SlotMeasure`; the rig's scale converts them to the world units the manifest declares.
/// A field that could not be measured is simply absent rather than printed as a guess. The one
/// extension point for per-slot measured data — the skate summary rides here too.
/// **Why slot `index`'s `clip:` cannot resolve, or `None` when it does** (#679).
///
/// A slot names a glTF animation *index*, and the index resolves against the clips the asset brings.
/// When it does not — four slots written for a mesh that has three — the slot used to be drawn with
/// an empty detail column and the plots legend drew a colour with no curve under it, with nothing
/// anywhere saying a clip was missing. This is the one sentence both places print, so the table and
/// the legend cannot disagree about which slot the asset cannot supply.
///
/// `None` while the report is absent (the queue has not reached this rig) and `None` when the asset
/// brought no clips at all: an unreadable mesh has its own finding, and `0 clips` here would be a
/// second, wrong answer to the same question.
fn a_clip_that_cannot_resolve(
    slot: &blueprint_model::rigs::SlotDef,
    index: usize,
    report: Option<&crate::anim_watch::RigReport>,
) -> Option<String> {
    let report = report?;
    if report.clip_names.is_empty() {
        return None;
    }
    (slot.clip >= report.clip_names.len()).then(|| {
        format!(
            "slot {index}: clip {} is not in the asset, which has {} clip(s) — it was re-exported; \
             re-measure and update rigs.yaml",
            slot.clip,
            report.clip_names.len(),
        )
    })
}

fn slot_measured_line(
    m: &blueprint_model::rig_check::SlotMeasure,
    skate: Option<&blueprint_model::rig_check::SkateReport>,
    scale: f32,
) -> String {
    let mut line = format!("measured: {:.3}s", m.duration);
    if let Some(ph) = m.phase_offset {
        line.push_str(&format!("  ph {ph:+.3}"));
    }
    if let Some(cd) = m.cycle_distance {
        line.push_str(&format!("  {:.3}m", cd * scale));
    }
    if let Some(sk) = skate
        && sk.max_skate > blueprint_model::rig_check::SKATE_FLOOR
    {
        line.push_str(&format!(
            "  skate up to {:.2} u/s over {:.0}% of drive",
            sk.max_skate,
            sk.skating_ratio * 100.0
        ));
    }
    line
}

fn rebuild_slots(
    mut commands: Commands,
    bench: Res<BenchState>,
    reports: Option<Res<crate::anim_watch::BenchReports>>,
    plots: Option<Res<crate::anim_plots::BenchPlots>>,
    exclude: Option<Res<AdoptExclude>>,
    panes: Query<Entity, With<SlotPane>>,
    // **The bench's ink, from the editor's skin** (UI-02, #210).
    skin: Option<Res<bevy_gooey::GooeySkin>>,
) {
    let BenchInk { read, quiet, danger, accent, rest, label, on: row_selected } =
        BenchInk::of(skin.as_deref());
    let names = bench.names();
    let rig = names
        .get(bench.selected)
        .and_then(|n| bench.rigs.as_ref().and_then(|r| r.get(n)));
    let excluded = names
        .get(bench.selected)
        .zip(exclude.as_ref())
        .map(|(n, e)| e.for_rig(n))
        .unwrap_or_default();
    // Reports are keyed by rig NAME, so this lookup can never pair a slot table with another
    // rig's measurements — the race the old per-selection index cache had to guard against.
    // `None` simply means the queue has not reached this rig yet.
    let report = names
        .get(bench.selected)
        .and_then(|n| reports.as_ref().and_then(|r| r.by_rig.get(*n)));
    for pane in &panes {
        commands.entity(pane).despawn_related::<Children>();
        commands.entity(pane).with_children(|p| {
            // **The project-wide summary** — every rig's verdict at a glance, worst first in the
            // reader's eye because only the offenders get a rail. One keystroke reproduces what CI
            // sees, which is what makes a red build cheap instead of mysterious.
            if bench.view == View::All {
                let names = bench.names();
                let (mut ok, mut note, mut bad, mut pending) = (0usize, 0usize, 0usize, 0usize);
                for n in &names {
                    match reports.as_ref().and_then(|r| r.by_rig.get(*n)).map(|r| r.worst) {
                        None => pending += 1,
                        Some(Level::Ok) => ok += 1,
                        Some(Level::Note) => note += 1,
                        Some(Level::Bad) => bad += 1,
                    }
                }
                p.spawn((
                    Text::new(format!(
                        "{bad} bad, {note} with notes, {ok} ok{}",
                        if pending > 0 {
                            format!(", {pending} measuring...")
                        } else {
                            String::new()
                        }
                    )),
                    TextColor(if bad > 0 { danger } else { read }),
                    crate::chrome::typed(crate::chrome::text::BODY),
                ));
                for (ix, n) in names.iter().enumerate() {
                    let Some(report) = reports.as_ref().and_then(|r| r.by_rig.get(*n)) else {
                        continue;
                    };
                    if report.worst == Level::Ok {
                        continue;
                    }
                    // The one severity rail, through the one map — this used to be a 3 px dialect
                    // whose every non-blocking verdict rendered LABEL, so "worth checking" here and
                    // "worth checking" on the Tiles findings wore different inks (unified
                    // 2026-08-17). `rig_check`'s middle tier is worded "worth checking", so it IS
                    // the vocabulary's Warn.
                    let (tint, word) = crate::chrome::severity_style(match report.worst {
                        Level::Bad => blueprint_model::import::Severity::Blocking,
                        _ => blueprint_model::import::Severity::Warn,
                    });
                    let first = report
                        .findings
                        .iter()
                        .find(|f| f.level == report.worst)
                        .map(|f| f.text.clone())
                        .unwrap_or_default();
                    crate::chrome::severity_rail(
                        p,
                        tint,
                        (
                            // A clickable severity rail, whose shape IS the finding's weight — it
                            // goes through `chrome::severity_rail` and carries `RowRest`, so the
                            // five states still come from `chrome::style_list_rows`.
                            // CHROME-OK: a severity rail, not one of the three shapes.
                            UiButton,
                            Hovered::default(),
                            JumpRow(ix),
                            // The rest fill, carried so `chrome::style_list_rows` gives this rail
                            // the same five states every row and chip has. It sensed `Hovered` and
                            // nothing repainted it.
                            crate::chrome::RowRest(rest),
                            BackgroundColor(rest),
                        ),
                    )
                    .with_children(|row| {
                        row.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class()))
                        .with_children(|head| {
                            head.spawn((
                                Text::new((*n).to_owned()),
                                TextColor(read),
                                crate::chrome::typed(crate::chrome::text::BODY),
                            ));
                            head.spawn((
                                Text::new(word),
                                TextColor(tint),
                                crate::chrome::typed(crate::chrome::text::HINT),
                            ));
                        });
                        row.spawn((
                            Text::new(first),
                            TextColor(quiet),
                            crate::chrome::typed(crate::chrome::text::HINT),
                        ));
                    });
                }
                return;
            }

            let Some(rig) = rig else {
                p.spawn((
                    Text::new("no rig selected"),
                    TextColor(quiet),
                    crate::chrome::typed(crate::chrome::text::BODY),
                ));
                return;
            };
            // **The path breaks at a letter** (#733's follow-up): `characters/0.glb` is one token to Bevy's
            // word-boundary break, so a left dock squeezed to its floor laid it 59.4 design px past a 132.9-px
            // content box at text 150% (`a_panel_census_at_five_scales_over_populated_content`'s `scale 1 text 1.5`
            // cell, and the `left pane` cell with it) — and a rig's file name is not bounded by anything the sheet
            // could reserve room for. This is the crate's standing answer to an unbreakable token: the same
            // `WordOrCharacter` [`crate::chrome::body`], [`crate::chrome::section`] and [`crate::chrome::row_value`]
            // carry, so the box wraps instead of drawing over its own border.
            p.spawn((
                Text::new(rig.mesh.clone()),
                TextColor(accent),
                crate::chrome::typed(crate::chrome::text::BODY),
                TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
            ));
            // **The staged figure's controls, directly under the rig they belong to.**
            //
            // These were the pane's last block — below the slot table, the plot legend, three
            // charts, the hover readout and the top-down trace. They are the one part of this pane
            // an author *drives* rather than reads: which clip is soloed, what is in the mix, where
            // the scrub sits. Everything they were buried under is a report about the choice they
            // make here, so the choice goes first and the evidence follows it.
            crate::anim_stage::spawn_chips(
                p,
                rig,
                BenchInk { read, quiet, danger, accent, rest, label, on: row_selected },
            );
            // **The provenance line** — is the recorded measurement about the file on disk? A
            // standing fact about the rig, so it sits with the mesh path rather than among the
            // findings, and STALE is the one word here allowed to shout.
            match report {
                None => {
                    p.spawn((
                        Text::new("measuring..."),
                        TextColor(quiet),
                        crate::chrome::typed(crate::chrome::text::HINT),
                    ));
                }
                Some(report) => {
                    if let Some(st) = report.staleness {
                        let date = report.date.as_deref().unwrap_or("an unknown date");
                        let (line, colour) = match st {
                            Staleness::NeverMeasured => ("never measured".to_owned(), quiet),
                            Staleness::Current => (format!("measured {date}, current"), quiet),
                            Staleness::Stale => {
                                (format!("STALE: asset changed since {date}"), danger)
                            }
                        };
                        p.spawn((
                            Text::new(line),
                            TextColor(colour),
                            crate::chrome::typed(crate::chrome::text::HINT),
                        ));
                        for d in &report.diff {
                            // One panel inset of indent — `PAD`, not a bare 12, so the provenance
                            // block steps in by the same unit the panel does. An empty `cell` is how a
                            // row begins with a gap, and it is gooey's own: a text node with a margin
                            // was the last raw `Node` in this file's provenance block (UI-58, #244).
                            p.spawn(((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class()), TextColor(danger))).with_children(|row| {
                                row.spawn(bevy_gooey::cell(indent_cell()));
                                row.spawn((
                                    Text::new(d.clone()),
                                    TextColor(danger),
                                    crate::chrome::typed(crate::chrome::text::HINT),
                                ));
                            });
                        }
                    }
                }
            }
            for (i, slot) in rig.slots.iter().enumerate() {
                let (kind, detail) = match slot.playback {
                    Playback::Free { speed } => ("free", format!("x{speed:.2}")),
                    Playback::OneShot { speed } => ("once", format!("x{speed:.2}")),
                    Playback::Gait {
                        duration,
                        phase_offset,
                        cycle_distance,
                    } => (
                        "gait",
                        match slot.tolerance {
                            // An explicit tolerance is a decision; it reads beside the number it
                            // governs.
                            Some(t) => format!(
                                "{duration:.3}s  ph {phase_offset:+.3}  {cycle_distance:.3}m +-{:.0}%",
                                t * 100.0
                            ),
                            None => format!(
                                "{duration:.3}s  ph {phase_offset:+.3}  {cycle_distance:.3}m"
                            ),
                        },
                    ),
                };
                // **The legend wraps** (#596): four gait chips on one non-wrapping row measured 346 px in a 324 px
                // column, so the last one drew 22 px past the panel's own edge. Every other wrapping row in the
                // editor says the same thing this way (`chrome::wrapping_row`, and the bare gooey rows at
                // `editor.rs`'s palette headings and `project_page.rs`'s guide grid).
                p.spawn((
                    bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { wrap: Some(FlexWrap::Wrap), ..default() }),
                    crate::chrome::Gap::Row.class(),
                ))
                .with_children(|row| {
                    // **A `cell` is the two fixed columns** (UI-58, #244). Its width is in body text
                    // sizes, so the column keeps its share of the row as the person enlarges the type
                    // — which is the thing the old fixed pixel column was standing in for, and the
                    // reason a 52 px column wrapped "0 - clip 14" onto two lines and made a ten-slot
                    // rig unreadable. The width is `slot_cell()`'s: `SLOT_CHARS` (11) glyphs of
                    // `chrome::body_char_w` (6.6 px at the 11 px body) over that body, about 6.6 body
                    // sizes and 72.6 px at the shipped type size. A cell cuts what does not fit
                    // rather than overlapping its neighbour, which is the `NoWrap` this used to carry.
                    row.spawn(bevy_gooey::cell(slot_cell())).with_children(|cell| {
                        cell.spawn((
                            Text::new(format!("{i} - clip {}", slot.clip)),
                            TextColor(label),
                            crate::chrome::typed(crate::chrome::text::LABEL),
                        ));
                    });
                    row.spawn(bevy_gooey::cell(kind_cell())).with_children(|cell| {
                        cell.spawn((
                            Text::new(kind.to_owned()),
                            // A gait is the only kind carrying measured numbers, so it is the only one
                            // worth picking out of the column.
                            TextColor(if kind == "gait" { accent } else { quiet }),
                            crate::chrome::typed(crate::chrome::text::LABEL),
                        ));
                    });
                    row.spawn((
                        Text::new(detail),
                        TextColor(read),
                        // **The value, not the label** — this is the measured number the author came
                        // to the bench to check. The audit found this pairing rendered inverted,
                        // the declared half larger than the measured one.
                        crate::chrome::typed(crate::chrome::text::BODY),
                    ));
                    // The transient adopt-exclude chip — gaits only, since adopt writes nothing
                    // else. The durable form is `keep:` in the manifest; this is "not this once".
                    // The chip's inset, like every other chip (its 4/1 was the last padding outlier;
                    // unified 2026-08-17 against the sheet's `.chrome-chip` rule), keeping its quieter
                    // 9 px word.
                    if matches!(slot.playback, Playback::Gait { .. }) {
                        crate::chrome::chip(
                            row,
                            SkipChip(i),
                            "skip",
                            crate::chrome::text::HINT,
                            if excluded.contains(&i) { read } else { quiet },
                            if excluded.contains(&i) { row_selected } else { rest },
                            Color::NONE,
                        );
                    }
                });
                // **One sub-line per slot, not three.** The note, the asset's own clip name
                // (which is what makes the LEFTWARD mismatch self-evidencing rather than
                // folklore), and a kept-reason each used to be their own line — on a ten-slot rig
                // that is twenty lines of annotation around ten of data. Joined with an ASCII
                // separator; the line wraps if it must.
                let asset_name = report
                    .and_then(|r| r.clip_names.get(slot.clip))
                    .and_then(Option::as_deref);
                let mut sub: Vec<String> = Vec::new();
                if let Some(note) = &slot.note {
                    sub.push(note.clone());
                }
                if let Some(name) = asset_name {
                    sub.push(format!("asset: {name}"));
                }
                if let Some(reason) = &slot.keep {
                    sub.push(format!("kept: {reason}"));
                }
                if !sub.is_empty() {
                    p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class())).with_children(|row| {
                        row.spawn(bevy_gooey::cell(slot_cell()));
                        // **The note wraps inside the row and breaks a long word at a letter** (#535): a bare `Text` kept a 50-character
                        // clip name's whole width, laid out 162 px past the ANIMATION panel's content box at the capture's scale.
                        crate::chrome::fill_text(row, sub.join(" | "), quiet, crate::chrome::text::HINT);
                    });
                }
                // **A slot the asset cannot supply is drawn and says why** (#679): the row above
                // used to be the whole of the slot, so a `clip: 3` on a three-clip mesh read as a
                // slot with no name and no curve, and nothing said a clip was missing.
                if let Some(why) = a_clip_that_cannot_resolve(slot, i, report) {
                    p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class())).with_children(|row| {
                        row.spawn(bevy_gooey::cell(slot_cell()));
                        crate::chrome::fill_text(row, why, danger, crate::chrome::text::HINT);
                    });
                }
                // **Declared above, measured below** — the module's own promise, kept structurally
                // rather than buried in finding prose. Only gaits carry measured numbers.
                if matches!(slot.playback, Playback::Gait { .. })
                    && let Some(r) = report
                    && let Some(m) = r.slots.iter().find(|m| m.slot == i)
                {
                    let skate = r.skates.iter().find(|s| s.slot == i);
                    let mut line = slot_measured_line(m, skate, rig.scale);
                    if excluded.contains(&i) {
                        line.push_str(" | excluded from adopt");
                    }
                    p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class())).with_children(|row| {
                        row.spawn(bevy_gooey::cell(slot_cell()));
                        crate::chrome::fill_text(row, line, quiet, crate::chrome::text::HINT);
                    });
                }
            }

            // **Measured against the asset, under the table it is measuring.** A finding with no
            // fix is a finding that gets read once, so each says what to do — and a finding that
            // says "fine" earns one line for ALL of them, not one each: the alert-fatigue rule the
            // tolerance policy already cites. Every Note and Bad still prints in full.
            let findings = report.map(|r| r.findings.as_slice()).unwrap_or_default();
            if !findings.is_empty() {
                // A real `section`, like "PLOTS" thirty lines down — two heading styles in one
                // pane was the 2026-08-17 audit's clearest type drift.
                crate::chrome::section(p, "MEASURED");
                let ok = findings.iter().filter(|f| f.level == Level::Ok).count();
                // **Each line wraps in a row of its own and breaks a long word at a letter** (#535), as the slot sub-lines above do.
                if ok > 0 {
                    p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class())).with_children(|row| {
                        crate::chrome::fill_text(row, format!("{ok} measurement(s) agree with the manifest"), quiet, crate::chrome::text::HINT);
                    });
                }
                for f in findings.iter().filter(|f| f.level != Level::Ok) {
                    let ink = match f.level {
                        Level::Note => label,
                        _ => danger,
                    };
                    p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class())).with_children(|row| {
                        crate::chrome::fill_text(row, f.text.clone(), ink, crate::chrome::text::HINT);
                    });
                }
            }

            // **The plots**, under the findings they explain — a scalar verdict says a problem
            // exists; the curves say where in the cycle it lives. The images are the stable
            // handles `render_plots` repaints; captions and legends are Text nodes, never pixels,
            // per the ASCII-only rule.
            let has_curves = report.is_some_and(|r| !r.curves.is_empty());
            if let (true, Some(plots)) = (has_curves, plots.as_ref()) {
                crate::chrome::section(p, "PLOTS");
                // The legend: which color is which gait slot, labelled by the asset's clip name
                // when it has one.
                p.spawn((bevy_gooey::row(0.0), crate::chrome::Gap::Row.class()))
                .with_children(|legend| {
                    // The same rank walk `render_plots` colors by: gait slots when the rig has
                    // any, else every free slot — lockstep or the legend lies.
                    let mut rank = 0usize;
                    for (i, slot) in rig.slots.iter().enumerate() {
                        let plotted = match slot.playback {
                            Playback::Gait { .. } => true,
                            Playback::Free { .. } => !rig.has_gaits(),
                            _ => false,
                        };
                        if !plotted {
                            continue;
                        }
                        // **A chip whose curve is missing says why** (#679): the legend is the
                        // plots' key, so a colour with no curve under it is the one place a reader
                        // notices the slot went unplotted, and it must not have to guess.
                        let label = match a_clip_that_cannot_resolve(slot, i, report) {
                            Some(why) => format!("{i} {why}"),
                            None => report
                                .and_then(|r| r.clip_names.get(slot.clip))
                                .and_then(Option::as_deref)
                                .map(|n| format!("{i} {n}"))
                                .unwrap_or_else(|| format!("{i} clip {}", slot.clip)),
                        };
                        legend.spawn((
                            Text::new(label),
                            TextColor(crate::anim_plots::slot_ui_color(rank)),
                            crate::chrome::typed(crate::chrome::text::HINT),
                        ));
                        rank += 1;
                    }
                });
                let charts = [
                    ("foot height / phase (contact ticks below; dim = measured, G)", &plots.height),
                    ("foot speed / phase (m/s; stance should sit flat; dim = measured, G)", &plots.speed),
                    ("root drift / phase (m; red line = in-place limit)", &plots.drift),
                ];
                for (caption, handle) in charts {
                    // **A caption over its plot, as a column** (UI-58, #244): `column`'s gap is the
                    // spacing step, where the caption carried a top margin of its own.
                    p.spawn((bevy_gooey::column(0.0), crate::chrome::Gap::Row.class())).with_children(|chart| {
                        chart.spawn((
                            Text::new(caption),
                            TextColor(label),
                            crate::chrome::typed(crate::chrome::text::HINT),
                        ));
                        // **The plot and its hover readout, in an `overlay`** — gooey's own stacked
                        // box, which puts every later child over its first, filling it. The overlay is
                        // the cursor's surface: `image_box` takes no pointer (every picture in the
                        // crate is `Pickable::IGNORE`), so `RelativeCursorPosition` and `Hovered` go on
                        // the host that reads them, which is the line gooey's `image_box` doc gives.
                        let size = Vec2::new(crate::anim_plots::show_w(), crate::anim_plots::SHOW_PLOT_H);
                        chart
                            .spawn((
                                bevy_gooey::overlay(),
                                bevy::ui::RelativeCursorPosition::default(),
                                Hovered::default(),
                                crate::anim_plots::PhasePlotNode,
                            ))
                            .with_children(|plot| {
                                plot.spawn(bevy_gooey::image_box(handle.clone(), size));
                                plot.spawn(bevy_gooey::image_box(plots.hover.clone(), size));
                            });
                    });
                }
                // The hover readout — per-slot values at the cursor's phase, written by
                // `drive_plot_hover`.
                p.spawn((
                    Text::new(String::new()),
                    TextColor(quiet),
                    crate::chrome::typed(crate::chrome::text::HINT),
                    crate::anim_plots::PlotReadout,
                ));
                p.spawn((bevy_gooey::column(0.0), crate::chrome::Gap::Row.class())).with_children(|trace| {
                    trace.spawn((
                        Text::new("top-down trace (fwd = up; arrow = declared cycle along measured travel; dim arrow = measured, G)"),
                        TextColor(label),
                        crate::chrome::typed(crate::chrome::text::HINT),
                    ));
                    trace.spawn(bevy_gooey::image_box(
                        plots.trace.clone(),
                        Vec2::new(crate::anim_plots::show_w(), crate::anim_plots::SHOW_TRACE_H),
                    ));
                });
            }

        });
    }
}

/// The running commentary, and the block above it.
///
/// **The colour rule is gone rather than fixed.** It read `bench.rigs.is_none() && bench.loaded` —
/// a fact about whether a *file* had parsed, standing in for whether the *sentence* was bad news. So
/// `NOT WRITTEN:` from a failed adopt drew in the same grey as `adopted` whenever `rigs.yaml` had
/// loaded, which is every session in which anyone gets far enough to adopt anything. The write site
/// says which it is now (`crate::chrome::Status`), and this line is only ever the receipt.
fn refresh_line(
    bench: Res<BenchState>,
    mut lines: Query<(&mut Text, &mut TextColor), With<BenchLine>>,
    // **The line's ink, from the editor's skin** (UI-02, #210).
    skin: Option<Res<bevy_gooey::GooeySkin>>,
) {
    if !bench.is_changed() {
        return;
    }
    let quiet = BenchInk::of(skin.as_deref()).quiet;
    for (mut text, mut colour) in &mut lines {
        if text.0 != bench.status.note_text() {
            text.0 = bench.status.note_text().to_owned();
        }
        if colour.0 != quiet {
            colour.0 = quiet;
        }
    }
}

/// **The writer, proven against a disposable copy of the real project.** The model is
/// `tiles::write_library_tests`: a temp dir, the real files copied in, and assertions on the bytes.
#[cfg(test)]
mod measured_line_tests {
    use super::*;

    #[test]
    fn the_measured_line_scales_distances_and_omits_what_could_not_be_measured() {
        let full = blueprint_model::rig_check::SlotMeasure {
            slot: 2,
            duration: 1.402,
            cycle_distance: Some(1.227),
            phase_offset: Some(0.02),
        };
        // 1.227 file units × 1.13 scale = 1.387 world units, the manifest's own frame.
        let line = slot_measured_line(&full, None, 1.13);
        assert_eq!(line, "measured: 1.402s  ph +0.020  1.387m");

        let bare = blueprint_model::rig_check::SlotMeasure {
            slot: 0,
            duration: 0.75,
            cycle_distance: None,
            phase_offset: None,
        };
        assert_eq!(slot_measured_line(&bare, None, 1.13), "measured: 0.750s");

        // A skating slot says so on the same line; a skate-free one stays quiet.
        let skating = blueprint_model::rig_check::skate_report(2, 1.402, 1.387, (0.9, 6.0));
        let line = slot_measured_line(&full, Some(&skating), 1.13);
        assert!(line.contains("skate up to"), "{line}");
        let quiet = blueprint_model::rig_check::skate_report(2, 1.402, 1.387, (0.9, 1.2));
        let line = slot_measured_line(&full, Some(&quiet), 1.13);
        assert!(!line.contains("skate"), "{line}");
    }
}

#[cfg(test)]
mod write_back_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn workspace_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A disposable project root holding copies of the real manifest and the real valkyrie GLB.
    fn temp_project() -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "anim_bench_write_back_{}_{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let ws = workspace_root();
        std::fs::create_dir_all(dir.join("assets/blueprint")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(dir.join("assets/characters")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::copy(
            ws.join("assets/blueprint/rigs.yaml"),
            dir.join("assets/blueprint/rigs.yaml"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        std::fs::copy(
            ws.join("assets/characters/valkyrie.glb"),
            dir.join("assets/characters/valkyrie.glb"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        dir
    }

    fn bench_for(dir: &std::path::Path) -> BenchState {
        let text = std::fs::read_to_string(dir.join("assets/blueprint/rigs.yaml"))
            .unwrap_or_else(|e| panic!("{e}"));
        let rigs = Rigs::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let selected = rigs
            .rigs
            .keys()
            .position(|k| k == "valkyrie")
            .unwrap_or_else(|| panic!("no valkyrie"));
        BenchState {
            rigs: Some(rigs),
            text: Some(text),
            selected,
            loaded: true,
            ..Default::default()
        }
    }

    #[test]
    fn adopting_writes_values_and_provenance_and_keeps_every_comment() {
        let dir = temp_project();
        let manifest = dir.join("assets/blueprint/rigs.yaml");
        let before = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        let mut bench = bench_for(&dir);

        let said = adopt(&dir, &mut bench, &AdoptExclude::default()).unwrap_or_else(|e| panic!("{e}"));
        assert!(said.contains("provenance"), "{said}");

        let after = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(before, after, "an adopt that changes nothing wrote nothing");
        // Every comment line survives verbatim — the whole reason RigDoc exists.
        let comments = |t: &str| -> Vec<String> {
            t.lines()
                .filter(|l| l.trim_start().starts_with("//"))
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(comments(&before), comments(&after));
        // The slot notes — the LEFTWARD one above all — survive too.
        assert!(after.contains("carries the body LEFTWARD"), "the note died");
        // The stamp landed, parses, and matches the asset's actual fingerprint.
        let parsed = Rigs::parse(&after).unwrap_or_else(|e| panic!("{e}"));
        let stamp = parsed
            .get("valkyrie")
            .and_then(|r| r.provenance.as_ref())
            .unwrap_or_else(|| panic!("no provenance written"));
        let (_, live) = blueprint_model::glb::Glb::open_fingerprinted(
            &dir.join("assets/characters/valkyrie.glb"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(stamp.glb_fnv1a, blueprint_model::rigs::fingerprint_string(live));
        assert_eq!(stamp.clips, 20);

        // Undo restores the file byte-identically, through the same commit door.
        let target = bench.undo.pop().unwrap_or_else(|| panic!("no undo entry recorded"));
        commit_text(&dir, &mut bench, target).unwrap_or_else(|e| panic!("{e}"));
        let restored = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(before, restored);
    }

    #[test]
    fn a_text_that_does_not_validate_is_refused_and_the_file_untouched() {
        let dir = temp_project();
        let manifest = dir.join("assets/blueprint/rigs.yaml");
        let before = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        let mut bench = bench_for(&dir);
        let refused = commit_text(&dir, &mut bench, "{version: 99, rigs: {}}".to_owned());
        assert!(refused.is_err());
        let still = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(before, still, "a refused write must not touch the file");
        assert_eq!(bench.text.as_deref(), Some(before.as_str()), "nor the memory");
    }

    /// The transient exclude holds one slot's bytes still while its siblings adopt — and
    /// excluding everything refuses to write at all.
    #[test]
    fn an_excluded_slot_keeps_its_bytes_while_siblings_adopt() {
        let dir = temp_project();
        let manifest = dir.join("assets/blueprint/rigs.yaml");
        let before = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        let mut bench = bench_for(&dir);
        // Slot 2 is the walk — the phase reference, and the line we hold still.
        let walk_line = |t: &str| -> String {
            t.lines()
                .find(|l| l.contains("the phase reference"))
                .map(str::to_owned)
                .unwrap_or_else(|| panic!("no walk line"))
        };
        let mut exclude = AdoptExclude {
            rig: Some("valkyrie".to_owned()),
            ..Default::default()
        };
        exclude.slots.insert(2);
        let said = adopt(&dir, &mut bench, &exclude).unwrap_or_else(|e| panic!("{e}"));
        assert!(said.contains("1 skipped"), "{said}");
        let after = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            walk_line(&before),
            walk_line(&after),
            "the excluded slot's numbers must be byte-identical"
        );
        assert_ne!(before, after, "the siblings still adopted");

        // A mismatched rig key means nothing is excluded — the set cannot leak across rigs.
        let mut bench = bench_for(&dir);
        let mut foreign = AdoptExclude {
            rig: Some("crab".to_owned()),
            ..Default::default()
        };
        foreign.slots.insert(2);
        let said = adopt(&dir, &mut bench, &foreign).unwrap_or_else(|e| panic!("{e}"));
        assert!(!said.contains("skipped"), "{said}");

        // Excluding every gait slot refuses the write outright.
        let mut bench = bench_for(&dir);
        let mut all = AdoptExclude {
            rig: Some("valkyrie".to_owned()),
            ..Default::default()
        };
        all.slots.extend([2usize, 3, 4, 5, 6, 7]);
        let refused = adopt(&dir, &mut bench, &all);
        assert!(refused.is_err(), "{refused:?}");
    }

    #[test]
    fn a_second_adopt_is_stable_where_the_asset_is() {
        // Adopt twice with nothing changing between: the second write must change only the
        // provenance date at most — measured values are deterministic, so the numbers hold still.
        let dir = temp_project();
        let manifest = dir.join("assets/blueprint/rigs.yaml");
        let mut bench = bench_for(&dir);
        adopt(&dir, &mut bench, &AdoptExclude::default()).unwrap_or_else(|e| panic!("{e}"));
        let once = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        adopt(&dir, &mut bench, &AdoptExclude::default()).unwrap_or_else(|e| panic!("{e}"));
        let twice = std::fs::read_to_string(&manifest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(once, twice, "a repeated adopt of an unchanged asset must be a fixpoint");
    }
}

