//! **`note_add` carries "decide these yourself"** (E-070): the flag reaches the saved note.

use blueprint_model::notes::{self, Notes};
use bevy_dark_factory::ops::{self, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};
use serde_json::json;

use crate::fixtures;

#[test]
fn an_auto_note_is_saved_auto() {
    let root = fixtures::Fixture::new("note_auto").descriptor("site/wall", "alpha").place("site/wall", (1.5, 1.5)).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    let open = app.world().resource::<OpenMap>().clone();
    let mut ctx = Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(open.clone()),
        session: "test".to_owned(),
        ..Ctx::default()
    };
    // **A rectangle of ground is one Change anchor in map metres** (#705): the flag reaches the note
    // whatever the note points at.
    let courtyard = json!({
        "anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 1.0, 1.0]}}, "role": "change"}],
        "text": "a courtyard", "auto": true
    });
    ops::dispatch(&mut ctx, "note_add", &courtyard).unwrap();
    let lane = json!({
        "anchors": [{"subject": {"region": {"rect": [0.0, 0.0, 1.0, 1.0]}}, "role": "change"}],
        "text": "a lane"
    });
    ops::dispatch(&mut ctx, "note_add", &lane).unwrap();
    let saved = Notes::load(&notes::path_for_map(&open.map_path)).unwrap();
    assert_eq!(saved.notes.iter().map(|n| n.auto).collect::<Vec<_>>(), [true, false]);
}
