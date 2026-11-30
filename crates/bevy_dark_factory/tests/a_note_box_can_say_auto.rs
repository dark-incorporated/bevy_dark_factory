//! **Tab in the note box leaves an `auto` note** (E-070): the draft's `auto` reaches `note_add`, the saved
//! note carries it, and a note left without Tab does not.

use blueprint_model::notes::{self, Notes};
use bevy_dark_factory::editor::{NoteDraft, note_add_params};
use bevy_dark_factory::ops::{self, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

#[test]
fn a_draft_with_auto_saves_an_auto_note_and_one_without_does_not() {
    let root = fixtures::Fixture::new("note_box_auto").descriptor("site/wall", "alpha").place("site/wall", (1.5, 1.5)).build("m");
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
    // **A rectangle of ground is one Region anchor in map metres** (#705): the draft says what the note
    // points at, and `auto` rides through the operation on whichever anchor it names.
    let mut draft = NoteDraft {
        anchors: vec![blueprint_model::notes::Anchor::change(blueprint_model::notes::Subject::Region {
            rect: [0.0, 0.0, 2.0, 2.0],
        })],
        editing: None,
        text: "decide the height".into(),
        auto: true,
    };
    ops::dispatch(&mut ctx, "note_add", &note_add_params(&draft, None)).unwrap();
    draft.auto = false;
    draft.text = "ask me".into();
    ops::dispatch(&mut ctx, "note_add", &note_add_params(&draft, None)).unwrap();
    let saved = Notes::load(&notes::path_for_map(&open.map_path)).unwrap();
    let auto_of = |text: &str| saved.notes.iter().find(|n| n.text == text).unwrap().auto;
    assert!(auto_of("decide the height"));
    assert!(!auto_of("ask me"));
}
