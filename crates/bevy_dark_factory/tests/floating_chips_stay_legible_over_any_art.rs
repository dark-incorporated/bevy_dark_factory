//! **Every floating chip stays legible over bright and dark art** (NS-26, #728).
//!
//! The chips marked [`crate::chrome::Floats`] (#727) are drawn over whatever the map shows. Nothing held their text to a
//! contrast ratio, so a chip whose backing was thinned, or a chip whose words were set in a dim tone, could fail on a
//! bright map and pass on a dark one — and nothing would say so.
//!
//! **The test composites, it does not photograph.** For each floating node with text, the chip's own `BackgroundColor`
//! (alpha included) is laid over pure black and over pure white, and each `TextColor` under it is held to WCAG 2.1's
//! 4.5:1 for text under 18 pt — which all of the editor's type is (`src/style/editor.yaml`, `metrics.type`: the largest
//! role is `title` at 15 px). No GPU, no capture, no clutter metric: a composite of the colours the layout actually
//! carries is the whole question, and it answers for both extremes at once.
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

use bevy_dark_factory::chrome::Floats;
use bevy_dark_factory::follow::LookChipNode;
use bevy_dark_factory::note_card::{NoteCard, NotePill};
use bevy_dark_factory::shell_view::ArtShare;
use bevy_dark_factory::style::metrics;

use crate::fixtures;
use crate::settle_support;

/// **WCAG 2.1 SC 1.4.3's floor for normal-size text**: 4.5:1. Every role of the editor's type is under 18 pt
/// (`metrics.type.title` is 15 px at 100%), so the large-text exemption (3:1) never applies here.
const MIN_TEXT_CONTRAST: f32 = 4.5;

/// How many frames a layout takes to settle after a door or a view change.
const SETTLE_FRAMES: usize = 12;

/// The window the chips are measured in: the issue's reference size.
const WINDOW: (u32, u32) = (1600, 1000);

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("legible_{tag}"))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

/// An editor whose art is drawn, with the project's sheet as the running one.
fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    let scale = metrics().layout.ui_scale;
    bevy_dark_factory::harness::resize_surface(&mut app, (WINDOW.0 as f32 * scale) as u32, (WINDOW.1 as f32 * scale) as u32)
        .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    app
}

/// **The colour a reader sees, as sRGB with straight alpha**, from a Bevy colour.
fn srgb(colour: Color) -> [f32; 4] {
    let s = Srgba::from(colour);
    [s.red, s.green, s.blue, s.alpha]
}

/// **`under` composited over `behind`** (both straight-alpha sRGB), the formula WCAG's own contrast tooling uses for a
/// translucent layer: the alphas combine, and the colours are weighted by them.
fn over(under: [f32; 4], behind: [f32; 3]) -> [f32; 3] {
    let a = under[3];
    let mix = |u: f32, b: f32| u * a + b * (1.0 - a);
    [mix(under[0], behind[0]), mix(under[1], behind[1]), mix(under[2], behind[2])]
}

/// **WCAG 2.1's relative luminance** of an opaque sRGB colour: the linearisation the standard states, 0..=1.
fn luminance(rgb: [f32; 3]) -> f32 {
    let channel = |c: f32| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// **WCAG 2.1's contrast ratio** of two opaque sRGB colours: `(L1 + 0.05) / (L2 + 0.05)`, the lighter over the darker.
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// **A chip's name**, as a person says it: its words, or the marker it carries.
fn name_of(app: &App, entity: Entity) -> String {
    if let Some(label) = app.world().get::<AccessibleLabel>(entity) {
        return label.0.clone();
    }
    let text = app.world().get::<Text>(entity).map(|t| t.0.clone()).unwrap_or_default();
    if app.world().get::<NoteCard>(entity).is_some() {
        return format!("the note card `{}`", app.world().get::<NoteCard>(entity).map(|c| c.0.clone()).unwrap_or_default());
    }
    if app.world().get::<NotePill>(entity).is_some() {
        return format!("the note pill `{}`", app.world().get::<NotePill>(entity).map(|p| p.id.clone()).unwrap_or_default());
    }
    if app.world().get::<LookChipNode>(entity).is_some() {
        return format!("the Night Shift cue (`{text}`)");
    }
    if app.world().get::<ArtShare>(entity).is_some() {
        return format!("the Art control (`{text}`)");
    }
    format!("the floating chip `{text}`")
}

/// **The fill a node is drawn with**: its `BackgroundColor`, or `None` when it has none or paints nothing.
///
/// **A transparent fill is no plate.** `apply_skin` gives every role a `BackgroundColor`, and a text node's role draws
/// none — so a text's component reads `[0, 0, 0, 0]`. Taking that for a backing would composite the words over black
/// and report a chip whose own plate is nowhere near them.
fn fill_of(app: &App, entity: Entity) -> Option<[f32; 4]> {
    app.world().get::<BackgroundColor>(entity).map(|b| srgb(b.0)).filter(|fill| fill[3] > 0.0)
}

/// **One word the test judges**: the node drawing it, its ink, and the plate it stands on (`None` is the art itself).
type Word = (Entity, [f32; 4], Option<[f32; 4]>);

/// **Every text colour a node draws, with the fill its words stand on**, walking its subtree.
///
/// **The nearest fill above a text is its backing**: a chip's own fill, and a button inside the chip its own (the
/// skin gives a submit button the accent, which is a plate of its own). Reading every descendant against the chip's fill
/// would judge a button's words against a plate they are not drawn on.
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

/// **The one thing the test refuses**: a colour that is under [`MIN_TEXT_CONTRAST`] on *either* extreme. The ratio is
/// the worse of the two composites, because a chip has to be read over both a bright map and a dark one.
///
/// **The words are compared with what they stand on, not with the art.** WCAG's ratio is between a text colour and its
/// background: the background is the chip's own fill composited over the art (the fill's alpha is the only way the art
/// reaches the words), and the foreground is the words' colour composited over that background.
fn worst_contrast(fill: Option<[f32; 4]>, ink: [f32; 4]) -> f32 {
    let ratio = |art: [f32; 3]| {
        let background = match fill {
            Some(fill) => over(fill, art),
            None => art,
        };
        contrast(over(ink, background), background)
    };
    ratio([0.0; 3]).min(ratio([1.0; 3]))
}

/// **Every floating chip's every word, over black and over white** — the whole test's assertion, so the lever and the
/// sweep read one rule.
fn report(app: &mut App) -> Vec<(String, f32)> {
    let floats: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<Floats>>();
        q.iter(world).collect()
    };
    let mut out = Vec::new();
    for chip in floats {
        let mut colours = Vec::new();
        text_colours(app, chip, None, &mut colours);
        for (holder, ink, fill) in colours {
            let worst = worst_contrast(fill, ink);
            let name = if app.world().get::<Text>(holder).is_some_and(|t| !t.0.trim().is_empty()) {
                format!("{} — “{}”", name_of(app, chip), app.world().get::<Text>(holder).map(|t| t.0.clone()).unwrap_or_default())
            } else {
                name_of(app, holder)
            };
            out.push((name, worst));
        }
        // A chip with no text at all (a note's pill, whose glyph is a button's label) is still held: its subtree's
        // words are the glyph, and the loop above found them.
    }
    out
}

/// **The shell with every kind of floating chip present**: Look (so the Art control floats out of the folded band),
/// a change waiting (so the cue stands in its Changed state), a note with a question (so a pill stands and its card
/// opens).
fn all_the_chips(app: &mut App) {
    // **The person's setting, so the follow does not clear the change**: with Follow the agent on the chip is
    // shown and put away in the same breath.
    let settings = app.world().resource::<bevy_dark_factory::project::Project>().project_dir.join("editor.yaml");
    std::fs::write(&settings, "{version: 1, follow_agent: false}").expect("editor.yaml");
    settle_support::until(app, "the editor to read Follow the agent off", |app| {
        !app.world().resource::<bevy_dark_factory::settings::EditorSettings>().follow_agent
    });
    app.world_mut().resource_mut::<bevy_dark_factory::shell_view::ShellView>().zen = true;
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **An agent's question on a note**, so the cue's Asks state and a pill and a card stand: through the ops registry,
/// as `one_night_shift_cue_in_look.rs` does it.
fn an_agents_question(app: &mut App) {
    use blueprint_model::notes::{Anchor, Subject};
    use bevy_dark_factory::ops::{self, Applied, Ctx};
    let mut c = Ctx {
        project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
        open: app.world().get_resource::<bevy_dark_factory::project::OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    };
    let run = |c: &mut Ctx, op: &str, params: serde_json::Value| {
        match ops::dispatch(c, op, &params) {
            Ok(Applied::Done { .. }) => {}
            Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
        }
    };
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(&mut c, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}));
    run(&mut c, "note_send", serde_json::json!({}));
    run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    run(
        &mut c,
        "note_ask",
        serde_json::json!({"id": "n1", "agent": "omp", "question": "Shall I widen the wall by one cell?"}),
    );
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>() = open;
    }
    // The person opens the note's card, so a card is among the floating chips.
    app.world_mut().resource_mut::<bevy_dark_factory::note_card::NoteCards>().open("n1");
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **Every floating chip is at least 4.5:1 over both pure black and pure white**, which is every art a map can draw
/// at the extreme: a chip that passes here passes over any tone between the two.
#[test]
fn floating_chips_stay_legible_over_any_art() {
    let root = room("any_art");
    let mut app = editor(&root);
    an_agents_question(&mut app);
    all_the_chips(&mut app);

    // **The chips the test must have seen**: the Art control, the cue, a pill and a card — four kinds, which is what
    // "every kind of floating chip" means.
    let (mut art, mut cue, mut pill, mut card) = (false, false, false, false);
    {
        let world = app.world_mut();
        for (entity, _) in {
            let mut q = world.query_filtered::<Entity, With<Floats>>();
            q.iter(world).map(|e| (e, ())).collect::<Vec<_>>()
        } {
            art |= world.get::<ArtShare>(entity).is_some();
            cue |= world.get::<LookChipNode>(entity).is_some();
            pill |= world.get::<NotePill>(entity).is_some();
            card |= world.get::<NoteCard>(entity).is_some();
        }
    }
    assert!(art, "the Art control floats in Look");
    assert!(cue, "the cue stands with a question waiting");
    assert!(pill, "the note has a pill on the map");
    assert!(card, "the note's card is open at its pill");

    let found = report(&mut app);
    assert!(!found.is_empty(), "the floating chips draw words, and the test reads them");
    let mut bad: Vec<String> = Vec::new();
    for (what, ratio) in &found {
        if *ratio < MIN_TEXT_CONTRAST {
            bad.push(format!("{what}: {ratio:.2}:1"));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} floating words are under {MIN_TEXT_CONTRAST}:1 over black or white art: {bad:?}",
        bad.len(),
        found.len()
    );
    for (what, ratio) in &found {
        assert!(ratio.is_finite(), "{what}: the ratio is {ratio}");
    }
}

/// **The floor is the sheet's, and thinning it is caught and names the cue** — the lever the issue asks for: a copied
/// sheet with the floating backing at a tenth opaque, and the report says *the Night Shift cue*, by name.
#[test]
fn a_thinned_backing_is_caught_and_names_its_chip() {
    let root = room("thinned");
    let mut app = editor(&root);
    an_agents_question(&mut app);
    all_the_chips(&mut app);

    // **The shipped sheet passes first**, so the lever's own run says the difference is the sheet.
    let shipped = report(&mut app);
    assert!(
        shipped.iter().all(|(_, ratio)| *ratio >= MIN_TEXT_CONTRAST),
        "the shipped sheet's chips are legible: {shipped:?}"
    );
    let cue_before = shipped
        .iter()
        .find(|(what, _)| what.contains("Night Shift cue"))
        .map(|(_, ratio)| *ratio)
        .expect("the cue's own words are in the report");

    // A checkout whose sheet thins the backing to a tenth — over its **own** fixture, because a note is claimed once
    // (the file holds `claimed by omp until <time>`), and re-running the agent's path on the same project is refused.
    let thinned_root = room("thinned_sheet");
    let checkout = checkout(&thinned_root);
    let mut thinned = editor(&thinned_root);
    thinned.insert_resource(bevy_dark_factory::settings::UserSettingsFile(checkout.join("settings.yaml")));
    settle_support::until(&mut thinned, "the copied sheet to reach the running rules", |app| {
        app.world().resource::<bevy_gooey::StyleSheet>().rules.0.iter().any(|r| r.selector.text() == ".chrome-float")
    });
    an_agents_question(&mut thinned);
    all_the_chips(&mut thinned);
    let found = report(&mut thinned);
    let cue = found
        .iter()
        .find(|(what, _)| what.contains("Night Shift cue"))
        .map(|(_, ratio)| *ratio)
        .unwrap_or_else(|| panic!("the cue is one of the floating chips: {found:?}"));
    assert!(
        cue < MIN_TEXT_CONTRAST,
        "a tenth-opaque backing leaves the cue at {cue:.2}:1 and the floor is {MIN_TEXT_CONTRAST} \
         (the shipped sheet gives {cue_before:.2}:1)"
    );
    assert!(
        found.iter().any(|(what, ratio)| what.contains("Night Shift cue") && *ratio < MIN_TEXT_CONTRAST),
        "the failure names the cue by name: {found:?}"
    );
    eprintln!("LEVER: the cue reads {cue_before:.2}:1 on the shipped sheet and {cue:.2}:1 with a tenth-opaque backing");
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
    std::fs::write(style.join("editor.yaml"), shipped.replace(".chrome-float\": {background: !Surface 3}", ".chrome-float\": {background: !Color \"#1a1a1a1a\"}"))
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
    let type_metrics = metrics().r#type;
    let largest = [type_metrics.title, type_metrics.tab, type_metrics.body, type_metrics.heading, type_metrics.label, type_metrics.control, type_metrics.hint]
        .into_iter()
        .fold(0.0_f32, f32::max);
    // 18 pt is 24 CSS px at the CSS 96/72 ratio; the sheet states px at the person's 100% text.
    assert!(
        largest < 24.0,
        "the largest role is {largest} px, which is at or past 18 pt: the 3:1 large-text floor would apply and this \
         file would be over-strict"
    );

}
