//! **Every transient overlay appears in the first render after its cause** (UX-12, idea I9, #741).
//!
//! A transient overlay that lands a render late reads as lag. One system was already reordered so the
//! status band's count would not be late — `chrome.rs`'s `show_selection_count` runs
//! `.before(bevy_gooey::GooeySystems::Style)` and says why, and `jobs::refresh_band` is ordered the same
//! way for the same reason — but nothing bounded how soon *any* overlay appears after what caused it.
//! Long & Gutwin measured game tasks such as aiming as *"negatively and significantly affected by
//! latencies as low as 41ms"* ([10.1145/3290605.3300438](https://doi.org/10.1145/3290605.3300438)), which
//! is [`REVEAL_BUDGET_MS`].
//!
//! # What is counted, and why it reads no clock
//!
//! **Renders, converted at the capture's rate.** A cause is written between renders; the renders after it
//! are counted until the overlay is laid out, and the extra renders are turned into milliseconds at
//! [`CAPTURE_FPS`] — `sequencer::MAX_FPS`, the fastest a capture sequence may ask for and the rate the demo
//! storyboards are recorded at. This generalizes
//! `a_raised_terminal_shows_its_words_on_the_next_frame.rs`, which counts the frames from a raise to the
//! frame the shell's words are laid out.
//!
//! **At the capture's rate one render is already over the budget.** A frame at 15 fps is 66.7 ms, so
//! [`REVEAL_BUDGET_MS`] does not tolerate *any* render passing unwatched: an overlay the capture sees one
//! frame after its cause is a dropped frame, 66.7 ms of latency, and `REVEAL_BUDGET_MS` is the number that
//! says so. The budget is a clock read of nothing — it is arithmetic on a count, which is why this test
//! belongs in no run-alone group (`tools/loop/wall_clock_filter.py` has nothing here to name).
//!
//! # The four overlays
//!
//! The Look cue chip, the jobs band's item, a note's pill and the card that opens at it, and the refusal
//! toast. All four are spawned on demand rather than kept hidden, so "drawn" is the node standing and
//! measured — the same signal the raised-terminal test reads, because a node that exists but has no
//! measured box is a node the layout has not placed yet.
//!
//! # The lever
//!
//! [`the_helper_catches_a_bands_refresh_after_the_style_pass`] raises the band's line from a system ordered
//! *after* gooey's style pass — the one-render slip the ordering in `jobs.rs` exists to prevent — and
//! asserts the helper **fails**. A helper that always answered "the first render" would pass the four cases
//! above and prove nothing.

use bevy::prelude::*;
use blueprint_model::notes::{Anchor, Subject};

use bevy_dark_factory::chrome::ToastLayer;
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::follow::LookChipNode;
use bevy_dark_factory::harness;
use bevy_dark_factory::jobs::{Jobs, JobsItem};
use bevy_dark_factory::night_shift::{AgentPause, PauseRefusals};
use bevy_dark_factory::note_card::{NoteCard, NotePill};
use bevy_dark_factory::notes_view::NotesView;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::sequencer::MAX_FPS;
use bevy_gooey::Toast;

use crate::fixtures;

/// **The most a transient overlay may wait to appear after its cause**, milliseconds. Long & Gutwin 2019
/// ([10.1145/3290605.3300438](https://doi.org/10.1145/3290605.3300438)): *"Studies have shown certain game
/// tasks such as targeting to be negatively and significantly affected by latencies as low as 41ms"*.
const REVEAL_BUDGET_MS: f32 = 41.0;

/// **The rate a capture runs at**, frames a second: the capture sequencer's fastest
/// (`sequencer::MAX_FPS`), and the rate every demo storyboard is recorded at.
const CAPTURE_FPS: u32 = MAX_FPS;

/// **What one captured render costs a person watching it**, milliseconds.
const RENDER_MS: f32 = 1000.0 / CAPTURE_FPS as f32;

/// How many renders the editor is given to settle after it is built.
const SETTLE_RENDERS: usize = 16;

/// How many renders a job the editor started on its own is given to stop.
const QUIET_RENDERS: usize = 40;

/// **How many renders the project index may take to bring a written note into the editor's view.** The
/// note is written to a file and read by a background thread, so the arrival is the cause below, and this
/// only bounds the wait before that cause.
const NOTES_RENDERS: usize = 120;

/// How many renders a waiting helper watches before it gives up, so an overlay that never appears fails
/// instead of hanging. One render late already breaks [`REVEAL_BUDGET_MS`], so this only bounds the loop.
const RENDERS_MAX: u32 = 8;

/// The question the asking note's card draws, so the card is known to be the note's.
const QUESTION: &str = "Shall I widen the wall by one cell?";

// ── the project and the editor ───────────────────────────────────────────────────────────────────

/// A project with one wall on it: the map the cue, the note and the toast are about.
fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("uxlat_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (8.5, 8.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_RENDERS {
        app.update();
    }
    app
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(c: &mut Ctx, op: &str, params: serde_json::Value) -> serde_json::Value {
    match ops::dispatch(c, op, &params) {
        Ok(Applied::Done { outcome, .. }) => serde_json::to_value(&outcome).unwrap_or_default(),
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

// ── the helper ───────────────────────────────────────────────────────────────────────────────────

/// **The renders beyond the one the cause landed on**, as milliseconds at [`CAPTURE_FPS`]: zero for an
/// overlay in the first render after its cause, [`RENDER_MS`] for one that missed it.
fn gap_ms(renders: u32) -> f32 {
    renders.saturating_sub(1) as f32 * RENDER_MS
}

/// **Whether `drawn` holds in the first render after the cause**, counting renders until it does.
fn renders_until(app: &mut App, drawn: &dyn Fn(&mut App) -> bool) -> u32 {
    for render in 1..=RENDERS_MAX {
        app.update();
        if drawn(app) {
            return render;
        }
    }
    RENDERS_MAX + 1
}

/// **Assert `overlay` is drawn by the first render after its cause**, reporting the gap at the capture's
/// rate. The overlay must not already be drawn: a predicate that was true before the cause would pass for
/// an overlay that never changed, which is the way a reveal test lies.
fn assert_revealed(app: &mut App, overlay: &str, drawn: &dyn Fn(&mut App) -> bool) {
    assert!(!drawn(app), "{overlay} is drawn before its cause, so this case would prove nothing");
    assert_revealed_from(app, overlay, 0, drawn);
}

/// [`assert_revealed`] from the render the caller has already counted as the cause's.
fn assert_revealed_from(app: &mut App, overlay: &str, waited: u32, drawn: &dyn Fn(&mut App) -> bool) {
    let renders = renders_until(app, drawn);
    report(overlay, renders, waited);
}

/// The one place the number is turned into a verdict, so every case is judged the same way.
fn report(overlay: &str, renders: u32, waited_before: u32) {
    let total = waited_before + renders;
    let gap = gap_ms(total);
    println!("{overlay}: laid out {renders} render(s) after its cause — {gap:.1} ms at {CAPTURE_FPS} fps");
    assert!(
        gap <= REVEAL_BUDGET_MS,
        "{overlay} was laid out {renders} render(s) after its cause: {gap:.1} ms at {CAPTURE_FPS} fps, over the {REVEAL_BUDGET_MS:.0} ms budget"
    );
}

/// **Whether the editor's view of the notes holds `id`** — the cause of a note's pill and card.
fn note_arrived(app: &mut App, id: &str) -> bool {
    app.world().get_resource::<NotesView>().is_some_and(|view| view.notes().get(id).is_some())
}

// ── what "laid out" means for each overlay ──────────────────────────────────────────────────────

/// **Whether a node with `marker` is measured** — Bevy lays a node out in the `PostUpdate` of the frame it
/// is in, so a node with room on both axes is a node this render placed.
fn measured<M: Component>(app: &mut App) -> bool {
    let mut nodes = app.world_mut().query_filtered::<&ComputedNode, With<M>>();
    nodes.iter(app.world()).any(|node| node.size().x > 0.0 && node.size().y > 0.0)
}

/// **Whether the node `root` carries words as a laid-out child text**: what a person reads on a chip.
fn words_under(app: &mut App, root: Entity) -> bool {
    let kids: Vec<Entity> = match app.world().get::<Children>(root) {
        Some(children) => children.iter().collect(),
        None => Vec::new(),
    };
    let world = app.world_mut();
    let mut texts = world.query::<&Text>();
    kids.into_iter().any(|kid| texts.get(world, kid).is_ok_and(|text| !text.0.is_empty()))
}

/// **The Night Shift cue**: the chip's node measured, with its sentence under it.
fn cue_drawn(app: &mut App) -> bool {
    let roots: Vec<Entity> = {
        let mut cues = app.world_mut().query_filtered::<Entity, With<LookChipNode>>();
        cues.iter(app.world()).collect()
    };
    roots.into_iter().any(|root| measured::<LookChipNode>(app) && words_under(app, root))
}

/// **The band's job item**: shown, measured, and carrying a job's words.
fn band_drawn(app: &mut App) -> bool {
    let shown: Vec<Entity> = {
        let mut items = app.world_mut().query_filtered::<Entity, With<JobsItem>>();
        items
            .iter(app.world())
            .filter(|item| app.world().get::<Node>(*item).is_some_and(|node| node.display != Display::None))
            .collect()
    };
    shown.into_iter().any(|item| words_under(app, item))
}

/// **A note's pill**: measured and not hidden — `place_note_markers` hides a pill it cannot put on screen.
fn pill_drawn(app: &mut App) -> bool {
    let mut pills = app.world_mut().query_filtered::<(&ComputedNode, &Visibility), With<NotePill>>();
    pills
        .iter(app.world())
        .any(|(node, shown)| *shown != Visibility::Hidden && node.size().x > 0.0 && node.size().y > 0.0)
}

/// **The card at a note's pill**: measured. Its layout is why gooey shows a popover a frame after it is
/// spawned, so a measured card is the earliest render a person can read one.
fn card_drawn(app: &mut App) -> bool {
    measured::<NoteCard>(app)
}

/// **The refusal toast**: the strip is open and gooey's toast stands measured in it.
fn toast_drawn(app: &mut App) -> bool {
    let strip = {
        let mut layers = app.world_mut().query_filtered::<&Node, With<ToastLayer>>();
        layers.iter(app.world()).any(|node| node.display != Display::None)
    };
    let standing = {
        let mut toasts = app.world_mut().query::<&Toast>();
        toasts.iter(app.world()).next().is_some()
    };
    strip && standing
}

// ── the four overlays ───────────────────────────────────────────────────────────────────────────

/// **The cue's cause**: the pause turns away a write, which is the cue's Refused state — the one state that
/// wins over a change and stands until the person puts it away, so one refusal is one reveal.
fn refuse_a_write(app: &mut App) {
    app.world_mut().resource_mut::<AgentPause>().0 = true;
    let mut refused = app.world_mut().resource_mut::<PauseRefusals>();
    refused.pause_began();
    refused.refuse_one();
}

/// **Stop every job the editor started on its own** (the palette's thumbnail bake, which a headless harness
/// can never finish), so the band's item is hidden and the job this test raises is what reveals it.
fn quiet_the_band(app: &mut App) {
    let keys: Vec<&'static str> = app.world().resource::<Jobs>().snapshot().into_iter().map(|(key, _)| key).collect();
    for key in keys {
        app.world().resource::<Jobs>().request_cancel(key);
    }
    for _ in 0..QUIET_RENDERS {
        app.update();
        if app.world().resource::<Jobs>().is_empty() && !band_drawn(app) {
            return;
        }
    }
    panic!("the band never went quiet: {} job(s) still run", app.world().resource::<Jobs>().len());
}

/// **A note on the wall, sent and claimed, which then asks** — the note whose pill and card are the overlay.
fn a_note_that_asks(app: &mut App) {
    let mut c = ctx(app);
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(&mut c, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}));
    run(&mut c, "note_send", serde_json::json!({}));
    run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    // **The agent's own ask, through the agent's door**, so the question is the one an agent writes.
    c.source = Source::Agent;
    run(&mut c, "note_ask", serde_json::json!({"id": "n1", "question": QUESTION}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
}

#[test]
fn the_look_cue_is_in_the_first_render_after_a_refused_write() {
    let root = room("cue");
    let mut app = editor(&root);
    refuse_a_write(&mut app);
    assert_revealed(&mut app, "the Look cue chip", &cue_drawn);
}

#[test]
fn the_bands_job_item_is_in_the_first_render_after_the_job_starts() {
    let root = room("band");
    let mut app = editor(&root);
    quiet_the_band(&mut app);
    app.world().resource::<Jobs>().set("uxlat", "Indexing", "3 of 9", Some(0.33));
    assert_revealed(&mut app, "the band's job item", &band_drawn);
}

#[test]
fn a_notes_pill_and_card_are_in_the_first_render_after_the_note_arrives() {
    let root = room("note");
    let mut app = editor(&root);
    a_note_that_asks(&mut app);
    // **The cause is the note arriving in the editor's view**, not the write: the file is read by the
    // project index's thread, which is not an overlay's latency. The renders it takes are the cause's own
    // wait, and the helper starts counting from the render it lands on.
    assert!(!pill_drawn(&mut app) && !card_drawn(&mut app), "no note is on the map yet, so nothing is drawn");
    let mut waited = 0u32;
    loop {
        app.update();
        if note_arrived(&mut app, "n1") {
            break;
        }
        waited += 1;
        assert!(waited < NOTES_RENDERS as u32, "the note never reached the editor's view in {NOTES_RENDERS} renders");
    }
    assert_revealed_from(&mut app, "a note's pill", waited, &pill_drawn);
    assert_revealed_from(&mut app, "a note's card", waited, &card_drawn);
}

#[test]
fn the_refusal_toast_is_in_the_first_render_after_the_refusal() {
    let root = room("toast");
    let mut app = editor(&root);
    app.world_mut().resource_mut::<EditorState>().status.problem("cannot do that: it is not allowed".to_owned());
    assert_revealed(&mut app, "the refusal toast", &toast_drawn);
}

// ── the lever ───────────────────────────────────────────────────────────────────────────────────

/// **The helper catches a band refreshed after the style pass.**
///
/// `jobs::refresh_band` runs `.before(bevy_gooey::GooeySystems::Style)`, and the comment beside it says why:
/// gooey writes a node's `Shown` into its display in the style pass, so a band written after it stands for
/// one drawn render and shows on the next. This raises the band's line from a system ordered *after* the
/// style pass, which is that same slip with the product untouched, and asserts the helper fails — by the
/// budget, at 66.7 ms, because a captured frame at 15 fps is already over 41 ms.
#[test]
fn the_helper_catches_a_bands_refresh_after_the_style_pass() {
    let root = room("lever");
    let mut app = editor(&root);
    quiet_the_band(&mut app);
    // **The slip**: the line the band draws is written once, after the pass that would have shown it.
    app.add_systems(
        Update,
        (|jobs: Res<Jobs>, mut written: Local<bool>| {
            if !*written {
                *written = true;
                jobs.set("uxlat_lever", "Indexing", "1 of 9", Some(0.11));
            }
        })
        .after(bevy_gooey::GooeySystems::Style),
    );
    assert!(!band_drawn(&mut app), "the band is quiet before the slipped write, so this case proves something");
    let renders = renders_until(&mut app, &band_drawn);
    let gap = gap_ms(renders);
    println!("the slipped band: laid out {renders} render(s) after its write — {gap:.1} ms at {CAPTURE_FPS} fps");
    assert!(
        gap > REVEAL_BUDGET_MS,
        "the helper did not catch a band refreshed after the style pass: {renders} render(s), {gap:.1} ms, within the {REVEAL_BUDGET_MS:.0} ms budget"
    );
}
