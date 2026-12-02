//! **A skin may be stated as three seeds, and a seed that fails is refused by name while the last good skin
//! stays** (UX-33, #754).
//!
//! The editor ships three skins as literal YAML, and nothing checked a person's `style.yaml` before drawing it:
//! `GooeySkin::problems()` had one runtime caller, for a game's skin, so a layer could leave body text at
//! 2.1:1 unremarked. `bevy_gooey`'s `PaletteSeed`/`GooeySkin::from_seed` existed and no editor code called them.
//!
//! **No polarity is best for everyone** (While et al. 2024, 10.1109/vis55277.2024.00050: each polarity benefits
//! comparable proportions of participants), so taste must not be the gate and the check runs on whatever a layer
//! asks for. Linear's theme is three variables — base, accent and contrast — against 98 specific ones (web
//! `c9b8c0271cc1dfb943cb54f3f438b68a`), which is what `skin.seed` states.
//!
//! What this file holds down:
//!
//! 1. **A seed whose text cannot be read is refused by name**, naming the pair (`text on surface 3.9:1`), listed
//!    in `blueprint_state.skin.refused`, and the running skin is the one it was before the file changed.
//! 2. **A readable seed is drawn**, its own ladder passes `GooeySkin::problems()`, every adjacent rung is at
//!    least `ELEVATION_STEP` (2.0) CIE L\* apart, and `ui::unreadable_pairs` names nothing.
//!
//! A drawn row: none. The test reads the skin, not a picture.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_dark_factory::live::EditorReloads;
use bevy_dark_factory::style;
use bevy_gooey::GooeySkin;
use blueprint_model::live::Outcome;
use serde_json::{Value, json};

use crate::fixtures;
use crate::settle_support;
use crate::index_waits::{SHOWN_WITHIN, pump_until};

/// **A dark seed with text at 3.9:1 on the panel it derives**: a ground the shipped sheet's own dark, a grey
/// whose luminance is solved so the ratio is 3.90, and the editor's amber accent. `GooeySkin::from_seed` derives
/// the panel from the ground, so the pair the refusal names is the one this seed produces.
const UNREADABLE_SEED: &str = "\
version: 1
skin:
  seed:
    background: !Srgba {red: 0.075, green: 0.07, blue: 0.061, alpha: 1.0}
    text: !Srgba {red: 0.4705, green: 0.4705, blue: 0.4705, alpha: 1.0}
    accent: !Srgba {red: 0.95, green: 0.71, blue: 0.3, alpha: 1.0}
";

/// **A readable dark seed**: near-black ground, near-white text, the amber accent. Its derived ladder is
/// `[2.75, 5.72, 8.94, 12.42, 15.90]` L\*, every step well past the 2.0 floor, and no ink/ground pair falls short.
const READABLE_SEED: &str = "\
version: 1
skin:
  seed:
    background: !Srgba {red: 0.039, green: 0.039, blue: 0.039, alpha: 1.0}
    text: !Srgba {red: 0.93, green: 0.93, blue: 0.93, alpha: 1.0}
    accent: !Srgba {red: 0.95, green: 0.71, blue: 0.3, alpha: 1.0}
";

struct Editor {
    app: App,
    user_style: PathBuf,
}

/// The editor on a one-piece fixture, its own style layer at `user_config/style.yaml`, and the checkout it reads
/// its base sheet from a temp folder, so nothing here touches this repository's own file.
fn editor(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let checkout = root.join("checkout");
    let style_dir = checkout.join("crates/bevy_dark_factory/src/style");
    std::fs::create_dir_all(&style_dir).expect("a style folder");
    std::fs::write(checkout.join("crates/bevy_dark_factory/Cargo.toml"), "[package]\nname = \"bevy_dark_factory\"\n").expect("a manifest");
    std::fs::write(style_dir.join("editor.yaml"), include_str!("../src/style/editor.yaml")).expect("the base sheet");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let user_style = config.join("style.yaml");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.insert_resource(style::UserStyleFile(user_style.clone()));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    settle_support::settle(&mut app);
    Editor { app, user_style }
}

/// Steps frames until `done`, failing with `what` when the index has not shown it within [`SHOWN_WITHIN`].
fn until(app: &mut App, what: &str, done: impl FnMut(&mut App) -> bool) {
    assert!(pump_until(app, SHOWN_WITHIN, done).is_some(), "never saw: {what}");
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// `blueprint_state.skin`, as an agent reads it.
fn state_skin(app: &mut App) -> Value {
    call(app, "blueprint/state", json!({}))["skin"].clone()
}

fn running(app: &App) -> GooeySkin {
    app.world().resource::<GooeySkin>().clone()
}

/// **A seed whose text is at 3.9:1 is refused by name, and the skin the window drew is the one it drew before.**
///
/// The refusal names the pair the library measured (`text on surface 3.9:1`), is on the style layer's own
/// verdict (`editor_style`, refused at `skin.seed`), and `blueprint_state.skin.refused` lists it. The last good
/// skin is the editor's own, unchanged: the refusal is a gate on the drawing, not a note beside it.
#[test]
fn a_seed_whose_text_is_at_3_9_leaves_the_running_skin_as_it_was_and_is_refused_by_name() {
    let mut editor = editor("seed_refused");
    let shipped = style::compiled_default().skin;
    assert_eq!(running(&editor.app), shipped, "the editor starts on its own sheet");
    assert_eq!(state_skin(&mut editor.app), json!({"seed": null, "refused": []}), "and no seed is stated yet");

    std::fs::write(&editor.user_style, UNREADABLE_SEED).expect("the person's layer");
    until(&mut editor.app, "the unreadable seed refused", |app| {
        state_skin(app)["refused"].as_array().is_some_and(|pairs| !pairs.is_empty())
    });
    settle_support::settle(&mut editor.app);

    // **The layer read; its seed's skin did not.** So the verdict is the sum's (`merged`), and its reason names
    // the pair gooey measured, not the word "unreadable".
    let verdict = editor
        .app
        .world()
        .resource::<EditorReloads>()
        .kinds()
        .iter()
        .find(|k| k.kind == style::KIND && k.file == "merged")
        .cloned()
        .expect("a verdict on the merged styles");
    assert_eq!(verdict.outcome, Outcome::Refused, "a seed that fails is refused: {}", verdict.reason);
    assert!(
        verdict.reason.contains("text on surface 3.9:1"),
        "**the refusal names the failing pair**: {}",
        verdict.reason
    );

    assert_eq!(running(&editor.app), shipped, "**the window keeps the skin it was drawing**: a refused seed is never drawn");

    let skin = state_skin(&mut editor.app);
    let refused: Vec<String> = skin["refused"].as_array().map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    assert!(
        refused.iter().any(|pair| pair.contains("text on surface 3.9:1")),
        "**`blueprint_state.skin.refused` lists the failing pair**: {skin}"
    );
    assert_eq!(skin["seed"], Value::Null, "and no seed is drawn: {skin}");
}

/// **A readable seed is drawn, its ladder is a ladder and its inks are readable.**
///
/// The running skin is the one `GooeySkin::from_seed` makes (its ground is the seed's own, so the file reached the
/// window), the library's own `problems()` is empty, every adjacent rung of the elevation ladder is at least 2.0
/// CIE L\* apart, and `ui::unreadable_pairs` — the editor's check of its own inks on the panel and a row — names
/// nothing.
#[test]
fn a_readable_seed_is_drawn_and_its_ladder_and_inks_are_sound() {
    let mut editor = editor("seed_readable");
    let shipped = style::compiled_default().skin;

    std::fs::write(&editor.user_style, READABLE_SEED).expect("the person's layer");
    until(&mut editor.app, "the readable seed drawn", |app| running(app).background != shipped.background);
    settle_support::settle(&mut editor.app);

    let skin = running(&editor.app);
    let seed = bevy_gooey::PaletteSeed {
        background: Color::srgb(0.039, 0.039, 0.039),
        text: Color::srgb(0.93, 0.93, 0.93),
        accent: Color::srgb(0.95, 0.71, 0.3),
    };
    let derived = GooeySkin::from_seed(seed).expect("the test's seed is readable");
    assert_eq!(skin.background, derived.background, "the running skin's ground is the seed's derived ground: {skin:?}");
    assert_eq!(skin.surface, derived.surface, "and its panel is the seed's derived panel");

    assert_eq!(skin.problems(), vec![], "the drawn seed passes the library's own rules: {skin:?}");
    let mut steps = Vec::new();
    for pair in skin.surfaces.windows(2) {
        let lift = |colour: Color| {
            let c = bevy::color::Srgba::from(colour);
            bevy_gooey::cie_lightness([c.red, c.green, c.blue])
        };
        let step = (lift(pair[1]) - lift(pair[0])).abs();
        steps.push(step);
    }
    assert!(!steps.is_empty(), "the seed derives a ladder at all: {:?}", skin.surfaces);
    assert!(
        steps.iter().all(|step| *step >= bevy_gooey::ELEVATION_STEP),
        "**every adjacent rung is at least {} CIE L* apart**: {steps:?}",
        bevy_gooey::ELEVATION_STEP
    );
    assert_eq!(bevy_dark_factory::ui::unreadable_pairs(&skin), Vec::<String>::new(), "**no ink the chrome draws falls short of its ground**: {skin:?}");

    let state = state_skin(&mut editor.app);
    assert_eq!(
        state["refused"],
        json!([]),
        "a readable seed refuses nothing: {state}"
    );
}
