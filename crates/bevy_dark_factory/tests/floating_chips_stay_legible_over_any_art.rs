//! **Every floating chip stays legible over bright and dark art** (NS-26, #728).
//!
//! The chips marked [`bevy_dark_factory::chrome::Floats`] (#727) are drawn over whatever the map shows. Nothing held
//! their text to a contrast ratio, so a chip whose backing was thinned, or whose words were set in a dim tone, could
//! fail on a bright map and pass on a dark one — and nothing would say so.
//!
//! **The test composites, it does not photograph.** For each floating node with text, the chip's own `BackgroundColor`
//! (alpha included) is laid over pure black and over pure white, and each `TextColor` under it is held to WCAG 2.1's
//! 4.5:1 for text under 18 pt — which all of the editor's type is (`src/style/editor.yaml`, `metrics.type`: the largest
//! role is `title` at 15 px). No GPU, no capture, no clutter metric: a composite of the colours the layout actually
//! carries is the whole question, and it answers for both extremes at once.
//!
//! **Look and Work, and every state of the one cue.** The Proposal asks for both views, and the cue has three states
//! that a single case would never reach: `follow_the_chip` gives Asks priority over Refused over Changed, so a shell
//! with a question waiting draws Asks and nothing else. Each state is staged in its own cell and the drawn chip's own
//! words are read back before its colours are judged.
//!
//! Sources: Harrison, Kurtenbach and Vicente 1995 (`10.1145/215585.215669`) — picking from a half-transparent palette
//! was in most conditions about as fast as from an opaque one, and a highly transparent palette failed outright; Cauz,
//! Clarinval and Dumas 2024 (`10.1007/s10055-024-00949-6`) — the lower the contrast, the larger the type must be, and a
//! chip's type has no room to grow; Apple's Human Interface Guidelines (`fd378311ca9d79236d2ddad30a8d72ad`) — a custom
//! face's thin weights need larger sizes, so a small chip must not lean on weight either.
//!
//! **The lever**: `a_thinned_backing_is_caught_and_names_its_chip` builds a copied sheet whose `.chrome-float` backing
//! is a tenth opaque and shows the cue reported by name — which is the case the issue names.

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, Window, WindowResolution};

use bevy_dark_factory::ops::Source;

use bevy_dark_factory::chrome::Floats;
use bevy_dark_factory::follow::{LookChipNode, ASK_WORDS_MAX};
use bevy_dark_factory::note_card::{NoteCard, NotePill};
use bevy_dark_factory::shell_view::{ArtShare, ShellView};

use crate::fixtures;
use crate::settle_support;

/// **WCAG 2.1 SC 1.4.3's floor for normal-size text**: 4.5:1, read from the ratio `bevy_gooey` computes for the same
/// question (`bevy_gooey::contrast_ratio`, which `src/ui.rs` already uses). Every role of the editor's type is under
/// 18 pt (`metrics.type.title` is 15 px at 100%), so the large-text exemption (3:1) never applies here.
const MIN_TEXT_CONTRAST: f32 = 4.5;

/// How many frames a layout takes to settle after a door, a view change or an overlay.
const SETTLE_FRAMES: usize = 12;

/// The window the chips are measured in: the issue's reference size, in logical px at scale factor 1.0.
const WINDOW: (u32, u32) = (1600, 1000);

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("legible_{tag}"))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

/// An editor whose art is drawn, in the window the issue names (logical px at scale 1.0, so the fit's own growth is
/// what it is on a person's screen).
fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    // **The agent's door**, which is where the pause is enforced.
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    // **A clock a fade can finish on.** A headless app steps as fast as it can, so `time.delta_secs()` is microseconds
    // and a toast's 0.3 s fade would need thousands of frames; a fixed frame makes the fade land in the settling
    // frames, which is what a person's 60 Hz screen does.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)));
    let window = app
        .world_mut()
        .spawn((
            Window { resolution: WindowResolution::new(WINDOW.0, WINDOW.1), ..default() },
            PrimaryWindow,
        ))
        .id();
    let mut window_ref = app.world_mut().get_mut::<Window>(window).expect("the window just spawned");
    window_ref.resolution.set_scale_factor_override(Some(1.0));
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    app
}

/// **The colour a reader sees, as straight-alpha sRGB**, from a Bevy colour.
fn srgb(colour: Color) -> [f32; 4] {
    let s = Srgba::from(colour);
    [s.red, s.green, s.blue, s.alpha]
}

/// **One word the test judges**: the node drawing it, its ink, and the plate it stands on (`None` is the art itself).
type Word = (Entity, [f32; 4], Option<[f32; 4]>);

/// **The nearest fill above a text is its backing**, walking the subtree: a chip's own fill, and a button inside the
/// chip its own (the skin gives a submit button the accent, a plate of its own). Reading every descendant against the
/// chip's fill would judge a button's words against a plate they are not drawn on.
fn text_colours(app: &App, entity: Entity, inherited: Option<[f32; 4]>, out: &mut Vec<Word>) {
    let fill = fill_of(app, entity).or(inherited);
    if let Some(text) = app.world().get::<TextColor>(entity)
        && !app.world().get::<Text>(entity).is_some_and(|t| t.0.trim().is_empty())
    {
        out.push((entity, srgb(text.0), fill));
    }
    if let Some(kids) = app.world().get::<Children>(entity) {
        for kid in kids.iter() {
            text_colours(app, kid, fill, out);
        }
    }
}

/// **The fill a node is drawn with**: its `BackgroundColor`, or `None` when it has none or paints nothing.
///
/// **A transparent fill is no plate.** `apply_skin` gives every role a `BackgroundColor`, and a text node's role draws
/// none — so a text's component reads `[0, 0, 0, 0]`. Taking that for a backing would composite the words over black
/// and report a chip whose own plate is nowhere near them.
fn fill_of(app: &App, entity: Entity) -> Option<[f32; 4]> {
    app.world().get::<BackgroundColor>(entity).map(|b| srgb(b.0)).filter(|fill| fill[3] > 0.0)
}

/// **The one thing the test refuses**: a colour under [`MIN_TEXT_CONTRAST`] on *either* extreme. The ratio is the worse
/// of the two composites, because a chip has to be read over both a bright map and a dark one.
///
/// **The words are compared with what they stand on, not with the art.** WCAG's ratio is between a text colour and its
/// background: the background is the chip's own fill composited over the art (the fill's alpha is the only way the art
/// reaches the words), and the foreground is the words' colour over that background. Both compositing and the ratio are
/// `bevy_gooey`'s (`composite`, `contrast_ratio`), which is also what the editor's own theme check uses, so there is one
/// answer to the question rather than two.
fn worst_contrast(fill: Option<[f32; 4]>, ink: [f32; 4]) -> f32 {
    let under = |art: [f32; 3]| match fill {
        Some(fill) => bevy_gooey::composite([fill[0], fill[1], fill[2]], fill[3], art),
        None => art,
    };
    let ratio = |art: [f32; 3]| {
        let background = under(art);
        let foreground = bevy_gooey::composite([ink[0], ink[1], ink[2]], ink[3], background);
        bevy_gooey::contrast_ratio(foreground, background)
    };
    ratio([0.0; 3]).min(ratio([1.0; 3]))
}

/// **The chips a person reads**: the Art control, a note's pill and its card, and the one Night Shift cue — by the
/// marker each carries, so a new overlay that draws words is judged without this file knowing it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Art,
    Pill,
    Card,
    Cue,
    /// **A floating node this file does not know** — the compass, the toast layer, a balloon, the console, the profile,
    /// a snip, or a later overlay. Judged and reported by name like any other, and it **never** satisfies one of the
    /// four required kinds: labelling it `Art` would let the compass's three letters stand in for the Art control and
    /// put a failure under the wrong name.
    Other(&'static str),
}

fn kind_of(app: &App, entity: Entity) -> Kind {
    if app.world().get::<ArtShare>(entity).is_some() {
        return Kind::Art;
    }
    if app.world().get::<NotePill>(entity).is_some() {
        return Kind::Pill;
    }
    if app.world().get::<NoteCard>(entity).is_some() {
        return Kind::Card;
    }
    if app.world().get::<LookChipNode>(entity).is_some() {
        return Kind::Cue;
    }
    if app.world().get::<bevy_dark_factory::chrome::ToastLayer>(entity).is_some() {
        return Kind::Other("the toast layer");
    }
    if app.world().get::<bevy_dark_factory::balloon::Balloon>(entity).is_some() {
        return Kind::Other("a balloon");
    }
    Kind::Other("a floating node")
}

/// **The name a kind is written as** in a failure.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Art => "the Art control",
        Kind::Pill => "a note's pill",
        Kind::Card => "a note's card",
        Kind::Cue => "the Night Shift cue",
        Kind::Other(name) => name,
    }
}

/// **A chip's name**, as a person says it.
fn name_of(app: &App, chip: Entity) -> String {
    if let Some(text) = app.world().get::<Text>(chip)
        && !text.0.trim().is_empty()
    {
        return format!("“{text}”", text = text.0.chars().take(40).collect::<String>());
    }
    match kind_of(app, chip) {
        Kind::Card => format!("the note card `{}`", app.world().get::<NoteCard>(chip).map(|c| c.0.clone()).unwrap_or_default()),
        Kind::Pill => format!("the note pill `{}`", app.world().get::<NotePill>(chip).map(|p| p.id.clone()).unwrap_or_default()),
        Kind::Cue => "the Night Shift cue".to_owned(),
        Kind::Art => "the Art control".to_owned(),
        Kind::Other(name) => name.to_owned(),
    }
}

/// **Every floating chip's every word, over black and over white**, with the kind of chip it was found on. A `Word`
/// whose ink is under the floor, or a kind with no word at all, is the failure this is for.
struct Judged {
    /// `(chip name, kind, the word, its worst ratio)`.
    words: Vec<(String, Kind, String, f32)>,
    /// **Every floating chip the census walked**, by name — so an exclusion can say whether its chip was drawn at all
    /// rather than passing when it was not.
    drawn: Vec<&'static str>,
}

/// **A floating chip whose words are known to be under the floor, with the issue that owns it.** The census names each
/// one rather than judging it, and **asserts it still fails** — so the day the issue is fixed the row is reported as
/// stale rather than carried as a lie.
const KNOWN_ILLEGIBLE: [(&str, &str, &str); 0] = [];
// **Empty, and it was measured rather than assumed.** #734 recorded the refusal toast's words as reading 1.3:1; that
// reading is a *mid-fade* frame. At rest the toast's ground is gooey's `Role::Toast`, fully opaque, and its words read
// 12.6:1 (measured here with the refusal staged and the fade settled). A row was tried and removed because it excused a
// chip that passes: the census now stages a refusal so the toast is drawn and judged, and an entry whose chip is missing
// or legible is a failure, not a silent pass. #734's own report stands for the mid-fade case; this test judges at rest,
// which is what a person reads.

/// **What each view must show**, so a kind that is not there is named rather than silently unrequired. In Work the Art
/// control is not `Floats` at all — `shell_view::float_the_art_share` removes the marker when it returns to the band —
/// so Work requires the pill and the card only.
fn required_in(look: bool) -> &'static [Kind] {
    if look {
        &[Kind::Art, Kind::Pill, Kind::Card, Kind::Cue]
    } else {
        &[Kind::Pill, Kind::Card]
    }
}

impl Judged {
    /// **The words a kind contributed**, so a kind that drew none fails rather than passing on an empty set.
    fn count(&self, kind: Kind) -> usize {
        self.words.iter().filter(|(_, k, _, _)| *k == kind).count()
    }

    /// **Every judged word under [`MIN_TEXT_CONTRAST`]**, as sentences, with the chips in [`KNOWN_ILLEGIBLE`] left to
    /// [`excluded_still_fail`] instead.
    fn failures(&self) -> Vec<String> {
        self.words
            .iter()
            .filter(|(chip, _, _, ratio)| {
                *ratio < MIN_TEXT_CONTRAST && !KNOWN_ILLEGIBLE.iter().any(|(name, _, _)| chip.contains(name))
            })
            .map(|(chip, _, word, ratio)| format!("{chip} — “{word}”: {ratio:.2}:1"))
            .collect()
    }

    /// **A required kind that drew no word at all** — a card whose body is empty, a chip whose only text is whitespace.
    fn missing(&self, look: bool) -> Vec<String> {
        required_in(look)
            .iter()
            .filter(|kind| self.count(**kind) == 0)
            .map(|kind| format!("{} drew no text the test could judge, so its legibility is unproven", kind_name(*kind)))
            .collect()
    }

    /// **The cue's own words, judged**, which is what a state cell asks: the other chips in that shell are staged by the
    /// state (the refusal raises a toast, and the toast is #734's).
    fn cue_failures(&self) -> Vec<String> {
        self.words
            .iter()
            .filter(|(_, kind, _, ratio)| *kind == Kind::Cue && *ratio < MIN_TEXT_CONTRAST)
            .map(|(chip, _, word, ratio)| format!("{chip} — “{word}”: {ratio:.2}:1"))
            .collect()
    }

    /// **Each named exclusion is drawn, judged and still fails.** Three things, and each is a failure rather than a
    /// silent pass: the chip was not drawn in this cell (so the row excuses nothing), it drew no word (so the row rests
    /// on nothing), or it now reads at or above the floor (so the issue is fixed and the row is stale). A row that only
    /// checks "if it fails, it is still under the floor" can never fire, which is what this replaces.
    fn excluded_still_fail(&self, drawn: &[&'static str]) -> Vec<String> {
        KNOWN_ILLEGIBLE
            .iter()
            .filter_map(|(name, issue, _)| {
                if !drawn.contains(name) {
                    return Some(format!(
                        "the exclusion names a chip this cell never drew: `{name}` ({issue}). Stage it, or delete its \
                         row from KNOWN_ILLEGIBLE"
                    ));
                }
                let worst = self
                    .words
                    .iter()
                    .filter(|(chip, _, _, _)| chip.contains(name))
                    .map(|(_, _, _, r)| *r)
                    .fold(f32::INFINITY, f32::min);
                if !worst.is_finite() {
                    return Some(format!("`{name}` ({issue}) was drawn but not one of its words was judged"));
                }
                (worst >= MIN_TEXT_CONTRAST).then(|| {
                    format!(
                        "`{name}` is excluded for {issue} and now reads {worst:.2}:1, so it is legible: delete its row \
                         from KNOWN_ILLEGIBLE"
                    )
                })
            })
            .collect()
    }
}

/// **A chip read once its fade has finished.** `bevy_gooey` fades a toast in, and its settled alpha is the skin's
/// `fade()` — 0.40 here, not 1.0, because the toast's ground is a surface mixed toward the background so a refusal is
/// read without covering the whole map. A census taken mid-fade judges the words at a transient alpha and reports a
/// refusal nobody could read for the wrong reason. So this waits for the alpha to **stop changing**: three consecutive
/// frames on which no floating node's alpha rose is what "settled" means here, whatever the number it settles on.
fn settle_the_fades(app: &mut App) {
    let alphas = |app: &mut App| -> Vec<(Entity, f32)> {
        let floats: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<Floats>>();
            q.iter(world).collect()
        };
        floats
            .into_iter()
            .map(|e| (e, app.world().get::<BackgroundColor>(e).map_or(1.0, |b| srgb(b.0)[3])))
            .collect()
    };
    // **The wait is on the maximum, not on "stopped"**: `toast_alpha` rises over `fade_seconds` and then holds, so the
    // frame a toast is raised can read the same for two frames and then rise again. Requiring every alpha to have
    // reached 1 is the settled state (or, for a skin that states a faded ground, to have stopped rising for enough
    // frames that it is at its hold).
    let mut peak: Vec<(Entity, f32)> = alphas(app);
    let mut still = 0;
    for _ in 0..SETTLE_FRAMES * 8 {
        app.update();
        let now = alphas(app);
        if now.iter().all(|(_, a)| *a >= 0.999) {
            return;
        }
        if now
            .iter()
            .zip(&peak)
            .all(|((_, a), (_, p))| *a <= *p + f32::EPSILON)
        {
            still += 1;
            if still >= 3 {
                // **A ground that settles below opaque is the skin's choice** (`held_fade`), and the ratio is judged at
                // whatever it settled on: the chip is at rest, which is what a person reads.
                return;
            }
        } else {
            still = 0;
        }
        peak = now;
    }
    panic!("a floating chip's colour never stopped rising, so its words cannot be judged");
}

/// **The census**: every `Floats` node the person can see, its words, and the worst of the two composites.
fn judge(app: &mut App) -> Judged {
    settle_the_fades(app);
    let floats: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<Floats>>();
        q.iter(world).collect()
    };
    let mut words = Vec::new();
    for chip in floats {
        if app.world().get::<Visibility>(chip).is_some_and(|v| *v == Visibility::Hidden) {
            continue;
        }
        if app.world().get::<Node>(chip).is_some_and(|n| n.display == Display::None) {
            continue;
        }
        let mut colours = Vec::new();
        text_colours(app, chip, None, &mut colours);
        for (holder, ink, fill) in colours {
            let text = app.world().get::<Text>(holder).map(|t| t.0.clone()).unwrap_or_default();
            let word: String = text.chars().take(40).collect();
            words.push((name_of(app, chip), kind_of(app, chip), word, worst_contrast(fill, ink)));
        }
    }
    {
        let floats: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<Floats>>();
            q.iter(world).collect()
        };
        for chip in floats {
            let node = app.world().get::<Node>(chip).map(|n| n.display);
            let vis = app.world().get::<Visibility>(chip).copied();
            let kids = app.world().get::<Children>(chip).map(|k| k.len());
            eprintln!("PROBE {chip:?} kind {:?} display {node:?} vis {vis:?} kids {kids:?}", kind_of(app, chip));
        }
    }
    // **Every floating chip the walk met**, by the name its exclusion would use.
    let floats: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<Floats>>();
        q.iter(world).collect()
    };
    let mut drawn: Vec<&'static str> = Vec::new();
    for chip in floats {
        if let Kind::Other(name) = kind_of(app, chip) {
            drawn.push(name);
        }
    }
    drawn.sort_unstable();
    drawn.dedup();
    Judged { words, drawn }
}

/// **A piece placed on the map**, which the follow holds as a change waiting while Follow the agent is off. The wait is
/// the follow's own idle window (`follow::FOLLOW_IDLE_S`): before it, the change is still the frame's request and the
/// chip says nothing yet.
fn a_change_waits(app: &mut App) {
    // **Through the agent's own door**, which is what queues a follow (`ops::dispatch` alone changes the map and asks
    // the camera nothing).
    apply(app, "placement_add", serde_json::json!({"piece": "site/wall", "at": [3.5, 3.5]}));
    let frames = ((bevy_dark_factory::follow::FOLLOW_IDLE_S + 0.5) / (1.0 / 30.0)).ceil() as usize;
    for _ in 0..frames {
        app.update();
    }
}

/// **An agent's note and its question**, so a pill and a card stand and the cue's Asks state is drawn.
fn an_agents_question(app: &mut App) {
    use blueprint_model::notes::{Anchor, Subject};
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(app, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}), Source::Human);
    run(app, "note_send", serde_json::json!({}), Source::Human);
    run(app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}), Source::Agent);
    run(
        app,
        "note_ask",
        serde_json::json!({"id": "n1", "agent": "omp", "question": "Shall I widen the wall by one cell?"}),
        Source::Agent,
    );
    app.world_mut().resource_mut::<bevy_dark_factory::note_card::NoteCards>().open("n1");
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// An operation through the registry, with the map written back.
fn run(app: &mut App, op: &str, params: serde_json::Value, source: Source) {
    use bevy_dark_factory::ops::{self, Applied, Ctx};
    let mut c = Ctx {
        project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
        open: app.world().get_resource::<bevy_dark_factory::project::OpenMap>().cloned(),
        session: "test".to_owned(),
        source,
        ..Ctx::default()
    };
    match ops::dispatch(&mut c, op, &params) {
        Ok(Applied::Done { .. }) => {}
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>() = open;
    }
}

/// **The person's own switch** (`night_shift::toggle_the_pause`), as the View menu's row sets it.
fn pause_writes(app: &mut App) {
    let row = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<bevy_dark_factory::night_shift::PauseItem>>()
            .single(world)
            .expect("the View menu carries one Pause agent writes row")
    };
    app.world_mut().commands().trigger(bevy_gooey::ValueChange { source: row, value: true, is_final: true });
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// An operation applied through `blueprint/operation_apply`, the door the follow listens to.
fn apply(app: &mut App, op: &str, parameters: serde_json::Value) -> serde_json::Value {
    use bevy::remote::RemoteMethods;
    let Some(bevy::remote::RemoteMethodSystemId::Instant(id)) =
        app.world().resource::<RemoteMethods>().get("blueprint/operation_apply").cloned()
    else {
        panic!("no method `blueprint/operation_apply` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(serde_json::json!({"operation": op, "parameters": parameters, "dry_run": false})))
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap_or_else(|e| panic!("{e:?}"))
}

/// **A write the pause refuses**, through the door an agent's call takes (`blueprint/operation_apply`, which is where
/// the pause is enforced — `ops::dispatch` on its own knows nothing of the switch).
fn a_refused_write(app: &mut App) {
    use bevy::remote::RemoteMethods;
    let Some(bevy::remote::RemoteMethodSystemId::Instant(id)) =
        app.world().resource::<RemoteMethods>().get("blueprint/operation_apply").cloned()
    else {
        panic!("no method `blueprint/operation_apply` is registered");
    };
    let answer = app
        .world_mut()
        .run_system_with(
            id,
            Some(serde_json::json!({
                "operation": "placement_add",
                "parameters": {"piece": "site/wall", "at": [6.5, 6.5]},
                "dry_run": false,
            })),
        )
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(answer["outcome"], "refused", "the pause must refuse an agent's write for Refused to be drawn: {answer}");
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **The drawn cue's own words**, from the chip's `Text` child — what the person sees rather than the resource.
fn cue_words(app: &mut App) -> Option<String> {
    let chip = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
        q.iter(world).next()
    }?;
    let kids = app.world().get::<Children>(chip)?.to_vec();
    kids.into_iter().find_map(|kid| app.world().get::<Text>(kid).map(|t| t.0.clone()))
}

/// **Switch Follow the agent off in the project's own settings**, so a change waiting is not shown and put away in the
/// same breath, and the chip is read where it is drawn.
fn follow_off(app: &mut App) {
    let settings = app.world().resource::<bevy_dark_factory::project::Project>().project_dir.join("editor.yaml");
    std::fs::write(&settings, "{version: 1, follow_agent: false}").expect("editor.yaml");
    settle_support::until(app, "the editor to read Follow the agent off", |app| {
        !app.world().resource::<bevy_dark_factory::settings::EditorSettings>().follow_agent
    });
}

/// **Look**, the state the Art control's press sets, and **Work** its other half — both are laid out and judged.
fn in_look(app: &mut App, look: bool) {
    app.world_mut().resource_mut::<ShellView>().zen = look;
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    assert_eq!(app.world().resource::<ShellView>().zen, look, "the test needs the view it asked for");
}

/// **Every floating chip is at least 4.5:1 over both pure black and pure white**, in Look and in Work, with a note's
/// pill and card standing.
#[test]
fn floating_chips_stay_legible_over_any_art() {
    let root = room("any_art");
    let mut app = editor(&root);
    follow_off(&mut app);
    an_agents_question(&mut app);
    // **Look first**: the Art control only floats there, and the four kinds have to exist before a view is judged.
    in_look(&mut app, true);
    // **The four kinds are there**, which the report's own count then holds per kind.
    {
        let floats: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<Floats>>();
            q.iter(world).collect()
        };
        let (mut art, mut cue, mut pill, mut card) = (false, false, false, false);
        for chip in floats {
            match kind_of(&app, chip) {
                Kind::Art => art = true,
                Kind::Cue => cue = true,
                Kind::Pill => pill = true,
                Kind::Card => card = true,
                Kind::Other(_) => {}
            }
        }
        assert!(art, "the Art control floats in Look");
        assert!(cue, "the cue stands with a question waiting");
        assert!(pill, "the note has a pill on the map");
        assert!(card, "the note's card is open at its pill");
    }
    // **A refusal is staged, so the toast the exclusion names is actually drawn.** The pause goes on and one agent
    // write is turned away through the real door; the toast it raises is gooey's `Role::Toast` layer, which is in
    // `Floats`, and `KNOWN_ILLEGIBLE` names it for #734. Without this the exclusion would pass by never meeting the
    // chip it excuses.
    pause_writes(&mut app);
    a_refused_write(&mut app);
    // **Both views**, each judged on its own layout.
    for look in [true, false] {
        in_look(&mut app, look);
        let judged = judge(&mut app);
        assert!(
            judged.words.len() >= 4,
            "the {} census judged {} words, which cannot be every kind: {:?}",
            if look { "Look" } else { "Work" },
            judged.words.len(),
            judged.words
        );
        let mut failures = judged.failures();
        failures.extend(judged.missing(look));
        failures.extend(judged.excluded_still_fail(&judged.drawn));
        assert!(
            failures.is_empty(),
            "{} problem(s) in {} — a word under {MIN_TEXT_CONTRAST}:1 over black or white art, a required kind with no \
             word, or an exclusion that no longer fails: {failures:?}",
            failures.len(),
            if look { "Look" } else { "Work" }
        );
    }
}

/// **Each of the cue's three states is drawn and judged in its own cell**, and **the chip's own words say which state
/// it is in** before any colour is read: `follow_the_chip` gives Asks priority, so one shell can only draw one of them.
#[test]
fn every_state_of_the_cue_is_legible() {
    // **Asks**: a note's question waiting, which is the most urgent state.
    let root = room("states_asks");
    let mut app = editor(&root);
    follow_off(&mut app);
    an_agents_question(&mut app);
    in_look(&mut app, true);
    let said = cue_words(&mut app).expect("the asking cue stands in Look");
    assert!(said.starts_with("Asks:"), "the cue is in its Asks state, and says: {said:?}");
    assert!(said.chars().count() <= ASK_WORDS_MAX + "Asks: …".chars().count(), "the question is cut to the chip: {said:?}");
    let judged = judge(&mut app);
    assert!(judged.count(Kind::Cue) > 0, "the asking cue draws words: {:?}", judged.words);
    let cue_failures = judged.cue_failures();
    assert!(cue_failures.is_empty(), "the Asks cue fails: {cue_failures:?}");

    // **Refused**: the pause on, and one agent write turned away.
    let root = room("states_refused");
    let mut app = editor(&root);
    follow_off(&mut app);
    pause_writes(&mut app);
    a_refused_write(&mut app);
    in_look(&mut app, true);
    let said = cue_words(&mut app).expect("the refusing cue stands in Look");
    assert!(said.starts_with("Refused:"), "the cue is in its Refused state, and says: {said:?}");
    let judged = judge(&mut app);
    assert!(judged.count(Kind::Cue) > 0, "the refusing cue draws words: {:?}", judged.words);
    let cue_failures = judged.cue_failures();
    assert!(cue_failures.is_empty(), "the Refused cue fails: {cue_failures:?}");

    // **Changed**: a change waiting, no question and no pause.
    let root = room("states_changed");
    let mut app = editor(&root);
    follow_off(&mut app);
    a_change_waits(&mut app);
    in_look(&mut app, true);
    let said = cue_words(&mut app).expect("the changed cue stands in Look");
    assert!(!said.starts_with("Asks:") && !said.starts_with("Refused:"), "the cue is in its Changed state, and says: {said:?}");
    assert!(said.contains("Look"), "the Changed state carries its Look button's clause: {said:?}");
    let judged = judge(&mut app);
    assert!(judged.count(Kind::Cue) > 0, "the changed cue draws words: {:?}", judged.words);
    let cue_failures = judged.cue_failures();
    assert!(cue_failures.is_empty(), "the Changed cue fails: {cue_failures:?}");
}

/// **The floor is the sheet's, and thinning it is caught and names the cue** — the lever the issue asks for: a copied
/// sheet with the floating backing at a tenth opaque, and the report says *the Night Shift cue*, by name.
#[test]
fn a_thinned_backing_is_caught_and_names_its_chip() {
    // **A checkout whose sheet thins the backing to a tenth**, over its own fixture: a note is claimed once (the file
    // holds `claimed by omp until <time>`), so the agent's path cannot run twice on one project.
    let root = room("thinned");
    let checkout = checkout(&root);
    let mut thinned = editor(&root);
    thinned.insert_resource(bevy_dark_factory::settings::UserSettingsFile(checkout.join("settings.yaml")));
    settle_support::until(&mut thinned, "the copied sheet to reach the running rules", |app| {
        app.world().resource::<bevy_gooey::StyleSheet>().rules.0.iter().any(|r| r.selector.text() == ".chrome-float")
    });
    follow_off(&mut thinned);
    an_agents_question(&mut thinned);
    in_look(&mut thinned, true);

    let said = cue_words(&mut thinned).expect("the asking cue stands");
    assert!(said.starts_with("Asks:"), "the lever's cell is the Asks state, and says: {said:?}");
    let judged = judge(&mut thinned);
    let cue = judged
        .words
        .iter()
        .filter(|(_, kind, _, _)| *kind == Kind::Cue)
        .map(|(_, _, _, ratio)| *ratio)
        .fold(f32::INFINITY, f32::min);
    assert!(cue.is_finite(), "the cue's own words are in the report: {:?}", judged.words);
    assert!(
        cue < MIN_TEXT_CONTRAST,
        "a tenth-opaque backing leaves the cue at {cue:.2}:1 and the floor is {MIN_TEXT_CONTRAST}"
    );
    // **The failure names the cue**, which is what a person reading a red run needs.
    let failures = judged.cue_failures();
    assert!(
        failures.iter().any(|line| line.contains("Night Shift cue")),
        "the failure names the cue by name: {failures:?}"
    );
    eprintln!("LEVER: the cue reads {cue:.2}:1 with a tenth-opaque backing, and: {failures:?}");
}

/// **A settings file in a copied checkout** whose `.chrome-float` rule paints `#1a1a1a` at alpha 0.1.
fn checkout(root: &std::path::Path) -> std::path::PathBuf {
    let checkout = root.join("thinned_checkout");
    let style = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n")
        .expect("a manifest");
    let shipped = include_str!("../src/style/editor.yaml");
    assert!(
        shipped.contains("\".chrome-float\": {background: !Surface 3}"),
        "this lever edits the floating backing, so it must find it as written"
    );
    std::fs::write(
        style.join("editor.yaml"),
        shipped.replace(".chrome-float\": {background: !Surface 3}", ".chrome-float\": {background: !Color \"#1a1a1a1a\"}"),
    )
    .expect("the base sheet, with the backing thinned");
    std::fs::write(checkout.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display()))
        .expect("a settings file");
    checkout
}

/// **Nothing the chips draw is bigger than 18 pt**, which is why the 4.5:1 floor applies at all: read the sheet's own
/// type scale, so a role that grows past the exemption makes this file's rule change with it rather than quietly
/// under-checking.
#[test]
fn every_floating_word_is_under_the_large_text_exemption() {
    let type_metrics = bevy_dark_factory::style::metrics().r#type;
    let largest = [
        type_metrics.title,
        type_metrics.tab,
        type_metrics.body,
        type_metrics.heading,
        type_metrics.label,
        type_metrics.control,
        type_metrics.hint,
    ]
    .into_iter()
    .fold(0.0_f32, f32::max);
    // 18 pt is 24 CSS px at the CSS 96/72 ratio; the sheet states px at the person's 100% text.
    assert!(
        largest < 24.0,
        "the largest role is {largest} px, which is at or past 18 pt: the 3:1 large-text floor would apply and this \
         file would be over-strict"
    );
}
