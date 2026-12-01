//! **A stamped piece's history is asked, not refused** (#712, NS-22; director's review of #712).
//!
//! `blueprint_read_oplog {object}` refused an id unless the open map's `placements` list held it or a log
//! line named it. A stamp's members (`<stamp>/<member>`) and a run's posts (`<run id>/<n>`) are in neither:
//! they are rows only [`blueprint_model::map::Map::expanded`] makes, and `stamp_add` records the stamp's id
//! alone. So `object: "house/wall"` on a stamped house answered *no piece `house/wall` is on the open map*
//! while the comment one line above said an expanded id was known — the sentence the caller read named a
//! fact that was never checked.
//!
//! An id the map's expansion makes is now known, and answers with the lines that name it, which for a stamp's
//! member is none: `total: 0`, with the answer saying which id was asked about. An id nothing names is still
//! refused, by name.
//!
//! Research, quoted in the series' tracking issue (#730):
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — an id the tool refuses to answer about is an edit a person cannot find afterwards.

use bevy::prelude::*;
use serde_json::{Value, json};

use crate::fixtures;

/// **A map with one stamp of `site/room`**, whose member is drawn at `site/room/wall@1` over the stamp
/// `room@1`, and one hand-placed piece. The fixture's map carries no stamps, so the stamp is written into
/// its text the way `a_snip_lists_the_stamped_rows_it_covers` writes one.
fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .composition("site/room", &[("site/wall", "site/wall", (0.0, 0.0))])
        .place("site/wall", (3.0, 0.0))
        .side(32.0)
        .build("m");
    let map = root.join("assets/blueprint/maps/m.map.yaml");
    fixtures::add_stamp(&map, r#"{id: "room@1", of: "site/room", at: [0.0, 0.0], yaw: 0.0, overrides: [], of_fingerprint: null, owned: false, owned_because: null, note: null}"#);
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

fn history(app: &mut App, object: Value) -> Value {
    call(app, "blueprint/oplog_read", json!({"object": object}))
}

/// **The map's own rows are the hand-authored ones**: the stamp is a reference, and its members are not in
/// `placements`. So the id asked about below exists only through the expansion.
#[test]
fn a_stamped_members_history_is_asked_not_refused() {
    let mut app = editor("a_stamped_members_history");
    let map = app.world().resource::<bevy_dark_factory::project::OpenMap>().map.clone();
    assert!(
        !map.placements.iter().any(|p| p.id.starts_with("room@1/")),
        "the map's own rows hold no stamped member, so the id asked about is the expansion's: {:?}",
        map.placements.iter().map(|p| p.id.clone()).collect::<Vec<_>>()
    );
    // **The expansion names it**, which is the map's own answer to whether the id is a row.
    let expanded = map.expanded(&app.world().resource::<bevy_dark_factory::project::Project>().compositions.compositions, &app.world().resource::<bevy_dark_factory::project::Project>().library).unwrap_or_else(|e| panic!("the stamp expands: {e}"));
    let member = expanded
        .placements
        .iter()
        .find(|p| map.stamp_of(&p.id).is_some())
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("the stamp expanded to no member: {:?}", expanded.placements.iter().map(|p| p.id.clone()).collect::<Vec<_>>()));

    let answer = history(&mut app, json!(member));
    assert_ne!(answer["outcome"], json!("refused"), "a stamped member is a row the map's expansion makes, so its history is asked and not refused: {answer}");
    assert_eq!(answer["object"], json!(member), "the answer says which id was asked about: {answer}");
    assert_eq!(answer["total"], json!(0), "no line names a stamped member, and an empty history is honest: {answer}");
}

/// **An id nothing names is still refused, and the refusal names it** — the other half of the same
/// decision, so an answer of `total: 0` cannot be mistaken for a real row nothing touched.
#[test]
fn an_id_no_row_and_no_line_names_is_refused_by_name() {
    let mut app = editor("an_id_no_row_names_is_refused");
    let refused = history(&mut app, json!("site/nothing@99"));
    assert_eq!(refused["outcome"], json!("refused"), "an id the map, its expansion and the log all lack is refused: {refused}");
    let why = refused["refusal"].as_str().unwrap_or_else(|| panic!("{refused}"));
    assert!(why.contains("site/nothing@99"), "the refusal names the id: {why}");
}
