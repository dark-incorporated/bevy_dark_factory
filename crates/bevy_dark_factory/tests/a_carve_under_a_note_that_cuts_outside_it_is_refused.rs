//! **The fence measures a carve's ground, not only the map's rows** (#711, NS-17).
//!
//! The fence trialled an agent's operation on a scratch copy of the project and compared the two maps,
//! and a terrain stroke as well — but a **carve** changes no map row and no terrain cell. `volume_edit`
//! writes `<blueprint_dir>/volume/<map>.yaml`, and a carve whose bounds leave the note's cells took a
//! bite out of ground the person never gave the agent, with the fence saying nothing.
//!
//! So `measure` reads the operation's **footprint** — the placements, the terrain cells and the world
//! bounds of every carve it wrote — from the trial's own copy of `volume/` and of every other project
//! directory (#711). The fence compares that footprint with the note's area plus its margin (#706),
//! and a carve whose bounds leave it is refused before anything is written.
//!
//! The test is the person-and-agent route headless through the agent's door, so the refusal a person
//! sees is the one this asserts: `note_add` on a gallery's cells, `note_send`, `note_claim`, then a
//! `volume_edit` whose carve stands well outside them.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3613904.3642462 (Masson et al. 2023), p7 l175: "if the user selects five elements and
//!   applies a prompt to them all at once, then this whole interaction is considered as one revertible
//!   operation" — one change is one thing to check, and ground outside it is not part of the change.
//! - 10.48550/arXiv.2404.17672 (Huang et al. 2024), p3 l24: "we propose a visually-guided program search
//!   procedure that combines a vision-aware edit generator and a visual state evaluator to iteratively
//!   search for a suitable program edit" — what the edit produced is what is judged, and a carve's
//!   product is its ground.

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    // **A gallery on cells 4..6.** The piece stands where the note reaches, so the fixture is the
    // ordinary project and the difference this test measures is the carve's, not the map's.
    let root = fixtures::Fixture::new(name).descriptor("site/wall", "alpha").place("site/wall", (4.5, 4.5)).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("`{method}` is not registered");
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: Value) -> Value {
    call(app, "blueprint/operation_apply", json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

/// **The volume file, as bytes.** A refused carve must leave it exactly as it was, and only bytes say so.
fn volume_bytes(app: &App) -> Vec<u8> {
    let path = app.world().resource::<bevy_dark_factory::project::Project>().blueprint_dir.join("volume/m.yaml");
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// **A carve list with one entry already in it**, so the file exists before the agent's call and a
/// refusal has something to leave untouched.
fn seed_a_gallery(app: &App) {
    let dir = app.world().resource::<bevy_dark_factory::project::Project>().blueprint_dir.join("volume");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}"));
    let volume = blueprint_model::volume::Volume {
        version: blueprint_model::volume::VOLUME_VERSION,
        edits: vec![blueprint_model::volume::Edit {
            shape: blueprint_model::volume::Shape::Box { center: [5.0, 2.0, 5.0], half_m: [1.5, 2.0, 1.5] },
            mode: blueprint_model::volume::Mode::Carve,
            smooth_m: 0.0,
        }],
    };
    let text = blueprint_model::yaml::to_string(&volume).unwrap_or_else(|p| panic!("{}", p.line()));
    std::fs::write(dir.join("m.yaml"), text).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn a_carve_under_a_note_that_cuts_outside_it_is_refused() {
    let mut app = editor("carve_outside_the_note");
    seed_a_gallery(&app);
    let bytes = volume_bytes(&app);

    // The person writes a note on the gallery's cells 4,4..6,6 and sends it; the agent claims it.
    let note = json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "open a way down from the gallery"});
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));

    // **A carve whose bounds leave the note's cells by twelve metres**, and it is refused.
    let carve = json!({
        "map": "m",
        "edit": {"shape": {"Box": {"center": [-12.0, 2.0, -12.0], "half_m": [2.0, 2.0, 2.0]}}, "mode": "Carve"},
    });
    let refused = apply(&mut app, "volume_edit", carve.clone());
    assert_eq!(refused["outcome"], "refused", "a carve outside the note's cells is refused: {refused}");
    let why = refused["refusal"].as_str().unwrap_or_else(|| panic!("the refusal is a sentence: {refused}"));
    assert!(why.contains("outside note n1"), "the refusal names the note and where the carve reaches: {why}");
    assert!(why.contains("nothing was changed"), "it says nothing was written: {why}");
    assert_eq!(volume_bytes(&app), bytes, "the volume file is byte for byte what it was");

    // **A carve inside the note's cells goes ahead**, so the fence narrowed rather than closed: the
    // measure reads ground, and ground the note gave the agent is ground it may carve.
    let inside = json!({
        "map": "m",
        "edit": {"shape": {"Box": {"center": [5.5, 1.0, 5.5], "half_m": [1.0, 1.0, 1.0]}}, "mode": "Carve"},
    });
    let applied = apply(&mut app, "volume_edit", inside);
    assert_eq!(applied["outcome"], "applied", "a carve inside the note's reach goes ahead: {applied}");
    assert_ne!(volume_bytes(&app), bytes, "the applied carve is in the file");
}
