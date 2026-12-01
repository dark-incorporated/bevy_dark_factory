//! **A removal that renumbers the carve list does not credit the carve that survived** (#711, NS-17;
//! director's review of #711).
//!
//! The first cut compared the two volume lists **by position**: `before[i] == after[i]`. `volume_edit`'s
//! `remove` (and `volume_set`) renumber the list, so with `[Carve(inside), Carve(outside)]` a removal of
//! index 0 leaves `after[0]` = the outside carve, which differs from `before[0]`, and the surviving
//! earlier carve was counted as this call's and refused. The fence's own doc says a gallery somebody
//! else dug must not be named as this change's; a comparison by position says the opposite after any
//! removal above it.
//!
//! So the lists are compared **as a multiset**: an entry of the trial that the real file does not hold
//! is this call's; an entry it does hold, wherever it now stands, is not. The test writes a carve well
//! outside the note first, by the person, and then has the agent remove a different entry beneath it —
//! allowed, because removing an entry writes no ground and the outside carve came from somebody else.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3613904.3642462 (Masson et al. 2023), p7 l175: "if the user selects five elements and
//!   applies a prompt to them all at once, then this whole interaction is considered as one revertible
//!   operation" — the change is what this call did, not what the file holds.
//! - 10.48550/arXiv.2404.17672 (Huang et al. 2024), p3 l24: "we propose a visually-guided program search
//!   procedure that combines a vision-aware edit generator and a visual state evaluator to iteratively
//!   search for a suitable program edit" — the product of *this* edit is what is judged.

use bevy::prelude::*;
use blueprint_model::volume::{Edit, Mode, Shape, Volume};
use serde_json::{Value, json};

use crate::fixtures;

fn editor(name: &str) -> App {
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

fn volume_bytes(app: &App) -> Vec<u8> {
    let path = app.world().resource::<bevy_dark_factory::project::Project>().blueprint_dir.join("volume/m.yaml");
    std::fs::read(&path).unwrap_or_default()
}

/// **A gallery the person dug before the note**, three entries: an inside carve at index 0 and an
/// outside one at index 2, with an `Add` between them so a removal of index 0 shifts both.
fn a_gallery_the_person_dug(app: &App) {
    let dir = app.world().resource::<bevy_dark_factory::project::Project>().blueprint_dir.join("volume");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}"));
    let edit = |shape: Shape, mode: Mode| Edit { shape, mode, smooth_m: 0.0 };
    let volume = Volume {
        version: blueprint_model::volume::VOLUME_VERSION,
        edits: vec![
            edit(Shape::Box { center: [5.0, 2.0, 5.0], half_m: [1.0, 1.0, 1.0] }, Mode::Carve),
            edit(Shape::Box { center: [5.0, -1.0, 5.0], half_m: [1.5, 0.5, 1.5] }, Mode::Add),
            edit(Shape::Box { center: [-12.0, 2.0, -12.0], half_m: [2.0, 2.0, 2.0] }, Mode::Carve),
        ],
    };
    let text = blueprint_model::yaml::to_string(&volume).unwrap_or_else(|p| panic!("{}", p.line()));
    std::fs::write(dir.join("m.yaml"), text).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn removing_a_carve_at_index_zero_leaves_the_outside_carve_uncounted() {
    let mut app = editor("carve_removal_renumbers");
    a_gallery_the_person_dug(&app);

    let note = json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "move the gallery"});
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_send", json!({})).get("outcome"), Some(&json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&json!("applied")));
    let before = volume_bytes(&app);

    // **Removing index 0 renumbers the list**: the outside carve now stands at index 1, where the `Add`
    // was. A comparison by position would read it as a new carve and refuse this; the multiset does not.
    let removed = apply(&mut app, "volume_edit", json!({"map": "m", "remove": 0}));
    assert_eq!(removed["outcome"], "applied", "removing a carve writes no ground, so the outside carve is not this call's: {removed}");
    assert_ne!(volume_bytes(&app), before, "the removal is in the file");
}
