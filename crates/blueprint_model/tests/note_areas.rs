use blueprint_model::map::{Map, Placed};
use blueprint_model::notes::{path_for_map, Anchor, Notes, State, Subject};

fn map_with(placed: &[(&str, f32, f32)]) -> Map {
    let mut m = Map::default();
    for (id, x, z) in placed {
        let mut p = m.placements.first().cloned().unwrap_or_else(blank);
        p.id = (*id).into();
        p.at = (*x, *z);
        m.placements.push(p);
    }
    m
}

fn blank() -> Placed {
    // **A placement is a row of a map, not a file of its own** (GD-03, #365): the map's YAML reader is where
    // its shape is checked (`tests/yaml_round_trips_every_project_type.rs`), so a fixture here is the struct.
    Placed { id: "x".into(), descriptor: "d".into(), at: (0.0, 0.0), yaw: 0.0, ..Placed::default() }
}

const CAM: (f32, f32, f32, f32, f32) = (1.0, 9.0, 2.0, 0.5, -0.8);

/// **A drag on the ground is one `Region` anchor in map metres** (#705): the note keeps the rectangle
/// the person drew, and the ground an agent may work is that rectangle in cells.
fn region(rect: [f32; 4]) -> Vec<Anchor> {
    vec![Anchor::change(Subject::Region { rect })]
}

#[test]
fn a_region_note_is_a_draft_that_records_its_place_and_survives_a_restart() {
    let map = map_with(&[("in_a", 1.0, 1.0), ("in_b", 7.0, 5.0), ("out", 9.0, 1.0)]);
    let mut notes = Notes::default();
    // a drag over 0..8 by 0..6 m: the cells it covers are (0,0)..(8,6), and "out" stands on the tile
    // past the rectangle's east edge, so it is not inside it
    let id = notes.add_on(&map, region([0.0, 0.0, 8.0, 6.0]), CAM, "tidy this square").unwrap();
    let n = notes.get(&id).unwrap();
    assert_eq!(n.state, State::Draft);
    let site = n.site.as_ref().unwrap();
    assert_eq!(site.cells, (0, 0, 8, 6));
    assert_eq!(site.world, (0.0, 0.0, 9.0, 7.0));
    assert_eq!(site.pieces, ["in_a", "in_b"]);
    assert_eq!((site.margin, site.camera), (1, CAM));
    assert_eq!(site.reach(), (-1, -1, 9, 7));
    assert_eq!(n.anchors, region([0.0, 0.0, 8.0, 6.0]));

    let dir = std::env::temp_dir().join(format!("blueprint_note_areas_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = path_for_map(&dir.join("t.map.yaml"));
    notes.save(&path).unwrap();
    assert_eq!(Notes::load(&path).unwrap(), notes);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_region_with_nothing_on_it_names_no_pieces_and_two_clicked_pieces_record_theirs() {
    let map = map_with(&[("a", 1.0, 1.0), ("b", 5.0, 3.0)]);
    let mut notes = Notes::default();
    let e = notes.add_on(&map, region([10.0, 10.0, 12.0, 11.0]), CAM, "empty").unwrap();
    let empty = notes.get(&e).unwrap();
    assert_eq!(empty.anchors, region([10.0, 10.0, 12.0, 11.0]), "the drag is kept as the one rectangle it is");
    assert!(empty.site.as_ref().unwrap().pieces.is_empty(), "nothing stands on it");
    let p = notes
        .add_on(
            &map,
            vec![Anchor::change(Subject::Placement("a".into())), Anchor::change(Subject::Placement("b".into()))],
            CAM,
            "move",
        )
        .unwrap();
    let site = notes.get(&p).unwrap().site.clone().unwrap();
    assert_eq!((site.cells, site.pieces.len()), ((1, 1, 5, 3), 2));
    // **A note cannot be put on a piece the map does not hold** (#705): the old `add_pieces` refused it, and an
    // anchor that outlives its placement is `dangling`'s business after the fact, not a way to start one.
    assert!(
        notes.add_on(&map, vec![Anchor::change(Subject::Placement("nope".into()))], CAM, "x").is_err(),
        "a note on a piece the map lacks is refused"
    );
    assert!(notes.add_on(&map, vec![], CAM, "x").is_err(), "a note needs an anchor");
}

#[test]
fn a_draft_stands_is_not_resolved_can_be_edited_and_removed() {
    let map = map_with(&[]);
    let mut notes = Notes::default();
    let id = notes.add_on(&map, vec![Anchor::change(Subject::Cell(0, 0))], CAM, "one").unwrap();
    assert!(notes.get(&id).unwrap().stands() && notes.resolved().count() == 0);
    notes.edit(&id, "two").unwrap();
    assert_eq!(notes.get(&id).unwrap().text, "two");
    assert!(notes.reopen(&id).is_err());
    let gone = notes.remove(&id).unwrap();
    assert_eq!(gone.text, "two");
    assert!(notes.remove(&id).is_err() && notes.notes.is_empty());
}
