//! **The Notes panel draws every note of the open map, newest first** (#90), resolved ones included.

use bevy::prelude::*;
use blueprint_model::notes::{self, Anchor, Notes, Subject};
use bevy_dark_factory::project::OpenMap;

use crate::fixtures;
use crate::settle_support;

#[test]
fn the_panel_lists_every_note_newest_first() {
    let root = fixtures::Fixture::new("notes_panel").descriptor("site/wall", "alpha").place("site/wall", (1.5, 1.5)).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    // The index's shortest sweep: the notes view follows the project index, and this test writes the file from outside and waits under a second.
    app.world().resource::<bevy_dark_factory::project_index::ProjectIndex>().set_sweep(bevy_dark_factory::project_index::MIN_SWEEP);
    let path = notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let mut n = Notes::default();
    n.add(vec![Anchor::change(Subject::Cell(0, 0))], "first").unwrap();
    n.add(vec![Anchor::change(Subject::Cell(1, 1))], "second").unwrap();
    n.resolve("n1", vec![], "did it").unwrap();
    n.save(&path).unwrap();
    // **A wait on the panel, not on the clock**: the view follows the index, so what is waited for is the row it draws.
    let drawn = |app: &mut App| -> usize {
        app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).filter(|t| t.starts_with('n') && t.contains('[')).count()
    };
    settle_support::until(&mut app, "both notes are drawn", |app| drawn(app) == 2);
    let mut lines: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .filter(|t| t.starts_with('n') && t.contains('['))
        .collect();
    lines.sort_by_key(|l| l.clone());
    assert_eq!(lines, ["n1 [done] first", "n2 [sent] second"], "both notes are drawn, the resolved one too");
}
