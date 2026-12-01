//! **A volume write is measured on the map the call names** (#711, NS-17; director's review of #711).
//!
//! The first cut of #711 read the **open** map's volume file, but `volume_edit` and `volume_set` write
//! the map their parameters name. An agent holding a note on map `m` that sends
//! `volume_edit {"map": "other", …}` wrote a carve nothing looked at: both reads landed on `m.yaml`,
//! the two lists were equal, the change stayed empty and the fence passed it. That is the hole #706
//! closed for the `agent` field — the call's own word deciding what is measured — reached again through
//! the map's name.
//!
//! So the trial compares **every volume file** it wrote against the real one, and a carve in any of them
//! is held to the note's reach.
//!
//! The test is the person-and-agent route headless: a note on `m`'s gallery cells, a claim, and a
//! `volume_edit` naming a second map `other` whose carve stands well outside the note.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3613904.3642462 (Masson et al. 2023), p7 l175: "if the user selects five elements and
//!   applies a prompt to them all at once, then this whole interaction is considered as one revertible
//!   operation" — one change, one thing to measure.
//! - 10.48550/arXiv.2404.17672 (Huang et al. 2024), p3 l24: "we propose a visually-guided program search
//!   procedure that combines a vision-aware edit generator and a visual state evaluator to iteratively
//!   search for a suitable program edit" — the product of the edit is what is judged, and a carve's
//!   product is its ground, whichever map's file holds it.

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name).descriptor("site/wall", "alpha").place("site/wall", (4.5, 4.5)).build("m");
    // **A second map**, so a call can name one that is not open.
    let maps = root.join("assets/blueprint/maps");
    std::fs::write(
        maps.join("other.map.yaml"),
        "version: 1\nname: other\norigin: [0.0, 0.0, 0.0]\nbounds: [16.0, 3.0, 16.0]\nplacements: []\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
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

/// **A volume file's bytes**, by map name; missing reads as empty.
fn volume_bytes(app: &App, map: &str) -> Vec<u8> {
    let path = app.world().resource::<bevy_dark_factory::project::Project>().blueprint_dir.join("volume").join(format!("{map}.yaml"));
    std::fs::read(&path).unwrap_or_default()
}

#[test]
fn a_carve_naming_another_map_is_measured_on_that_maps_file() {
    let mut app = editor("carve_naming_another_map");
    // The person writes a note on the gallery's cells 4,4..6,6 and the agent claims it.
    let note = json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "open a way down"});
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));

    let before = volume_bytes(&app, "other");
    // **The call names `other`, not the open map `m`**, and its carve stands at −12.
    let carve = json!({
        "map": "other",
        "edit": {"shape": {"Box": {"center": [-12.0, 2.0, -12.0], "half_m": [2.0, 2.0, 2.0]}}, "mode": "Carve"},
    });
    let refused = apply(&mut app, "volume_edit", carve);
    assert_eq!(refused["outcome"], "refused", "a carve in the map the call names is still the note's to answer for: {refused}");
    let why = refused["refusal"].as_str().unwrap_or_else(|| panic!("{refused}"));
    assert!(why.contains("outside note n1"), "the refusal names the note and where the carve reaches: {why}");
    assert_eq!(volume_bytes(&app, "other"), before, "the other map's volume file is byte for byte what it was");
}
