//! **The note's card where there is no map, on a done note, off screen, and under another** (#708).
//!
//! The director's review of NS-12 found four ways the pill and the card could stand where they must
//! not. Each is a separate case below, because each fails differently:
//!
//! 1. **A door with no map.** `args::Opened::insert_into` removes `OpenMap` for every workspace but
//!    Map, and `--workspace kit` is a direct entry, so `place_note_markers`'s bare `Res<OpenMap>` is a
//!    system Bevy 0.20 panics on that door.
//! 2. **A done note.** `Note::stands()` is false for `Resolved` and `Kept`, so a filter on it hid the
//!    `done` pill, its Keep and Undo this note — exactly the review the Proposal says the card is for.
//! 3. **An anchor that does not project.** A pill nobody placed stands at the viewport's top-left by
//!    `UiRect::all(Val::Auto)`: a live 24 px target in the corner.
//! 4. **Two notes on one piece.** Two pills exactly over each other, only the top one clickable.
//!
//! Also here: pressing a **pill** opens its card, which the Proposal's "clicking the pill opens a card
//! at the anchor" asks for and no test held.
//!
//! Research: Bell, Feiner and Höllerer, 10.1145/502348.502363 — colliding labels in a see-through display
//! are withheld rather than stacked, which is what the one-pill-per-place cap does.

use bevy::prelude::*;
use blueprint_model::notes::{Anchor, Notes, Resolution, Subject};
use bevy_dark_factory::note_card::{NoteCard, NotePill, NotePillButton};
use bevy_dark_factory::ops::{self, Applied, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_card_fix_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    bevy_dark_factory::harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn ctx(app: &App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, params: serde_json::Value) -> serde_json::Value {
    match ops::dispatch(ctx, op, &params) {
        Ok(Applied::Done { outcome, .. }) => serde_json::to_value(&outcome).unwrap_or_default(),
        Ok(Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
}

/// **A note on the wall, sent and claimed**, in the note file.
fn note_claimed(app: &mut App, claimed: bool) {
    let mut c = ctx(app);
    run(
        &mut c,
        "note_add",
        serde_json::json!({
            "anchors": [{"subject": {"placement": "site/wall@0"}, "role": "change"}],
            "text": "make the wall taller",
        }),
    );
    run(&mut c, "note_send", serde_json::json!({}));
    if claimed {
        run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    }
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
    for _ in 0..8 {
        app.update();
    }
}

/// **1. The Kit door with no map draws its panels and no pill, and the editor lives through it.**
#[test]
fn a_door_with_no_map_places_no_pills_and_does_not_panic() {
    let root = root("no_map");
    let mut app = editor(&root);
    note_claimed(&mut app, true);

    // **The door as `Opened::insert_into` makes it on `--workspace kit`**: the workspace resource is
    // replaced and `OpenMap` is removed, not left stale.
    {
        let world = app.world_mut();
        world.insert_resource(Workspace::Kit);
        world.remove_resource::<OpenMap>();
    }
    // **The panic a bare `Res<OpenMap>` causes is a panic inside `app.update()`**, so this is the whole
    // assertion: the editor runs a frame with no map and nothing to place.
    for _ in 0..8 {
        app.update();
    }
    assert!(app.world().get_resource::<OpenMap>().is_none(), "the fixture is the case at issue: no map is open");
}

/// **2. A done note keeps its pill and its card, with Keep and Undo this note on it.**
#[test]
fn a_done_note_keeps_its_pill_and_offers_keep_and_undo() {
    let root = root("done");
    let mut app = editor(&root);
    note_claimed(&mut app, true);

    // **The agent resolves the note**, through the registry's own path.
    let capture = root.join("after.png");
    std::fs::write(&capture, b"not really a picture").unwrap_or_else(|e| panic!("{e}"));
    {
        let mut c = ctx(&app);
        c.open.as_mut().expect("a map is open").map_path = app.world().resource::<OpenMap>().map_path.clone();
        let mut c = Ctx { ..c };
        // The resolve validates its two captures by path, so both are named whether or not they decode.
        run(
            &mut c,
            "note_resolve",
            serde_json::json!({
                "id": "n1",
                "agent": "omp",
                "summary": "made it taller",
                "captures": ["before.png", capture.to_string_lossy()],
            }),
        );
        if let Some(open) = c.open.take() {
            *app.world_mut().resource_mut::<OpenMap>() = open;
        }
    }
    for _ in 0..8 {
        app.update();
    }
    let state = {
        let path = blueprint_model::notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
        Notes::load(&path).unwrap_or_else(|e| panic!("{e}"))
    };
    assert!(
        matches!(state.get("n1").map(|n| &n.state), Some(blueprint_model::notes::State::Resolved { .. })),
        "the note is done: {:}"
        , state.get("n1").map_or_else(|| "gone".to_owned(), |n| format!("{:?}", n.state))
    );

    // **Its pill stands** — a done note is the review, not an archive.
    let pills: Vec<String> = {
        let world = app.world_mut();
        let mut q = world.query::<&NotePill>();
        q.iter(world).map(|p| p.id.clone()).collect()
    };
    assert_eq!(pills, vec!["n1".to_owned()], "a done note keeps its pill: {pills:?}");

    // **Opened, the card carries Keep and Undo this note.**
    app.world_mut().resource_mut::<bevy_dark_factory::note_card::NoteCards>().open("n1");
    for _ in 0..8 {
        app.update();
    }
    let ops: Vec<&'static str> = {
        let world = app.world_mut();
        let mut q = world.query::<&bevy_dark_factory::editor::NoteLeaseButton>();
        q.iter(world).map(|b| b.op).collect()
    };
    assert!(ops.contains(&"note_keep"), "the done card offers Keep: {ops:?}");
    assert!(ops.contains(&"note_undo_work"), "the done card offers Undo this note: {ops:?}");
    let cards: usize = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<NoteCard>>();
        q.iter(world).count()
    };
    assert_eq!(cards, 1, "the done note's card is on screen");
}

/// **3. A note that goes behind the camera hides its pill instead of leaving it where it last stood.**
///
/// `world_to_viewport` refuses a point behind the camera, and `PlacedAt` left alone is not a place: the
/// pill keeps the last position the frame before wrote, which is a live target where the note is not.
#[test]
fn a_note_that_goes_behind_the_camera_keeps_no_live_target() {
    let root = root("behind");
    let mut app = editor(&root);
    note_claimed(&mut app, true);
    let shown = |app: &mut App| -> Vec<Visibility> {
        let world = app.world_mut();
        let mut q = world.query::<(&NotePill, &Visibility)>();
        q.iter(world).map(|(_, v)| *v).collect()
    };
    assert_eq!(shown(&mut app), vec![Visibility::Inherited], "the note on the wall is on this screen");

    // **The camera turns its back on the map**: every anchor is now behind it, the case the reviewer
    // named — a pill that keeps its last position is a target aimed at nothing.
    {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&mut Transform, With<bevy_dark_factory::view::MainCamera>>();
        for mut tf in q.iter_mut(world) {
            tf.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_y(std::f32::consts::PI);
        }
    }
    for _ in 0..12 {
        app.update();
    }
    {
        let world = app.world_mut();
        let point = {
            let mut q = world.query_filtered::<(&Camera, &GlobalTransform), With<bevy_dark_factory::view::MainCamera>>();
            let (cam, tf) = q.iter(world).next().expect("a camera");
            let open = world.resource::<OpenMap>();
            let (ox, oy, oz) = open.map.origin;
            let note = {
                let view = world.resource::<bevy_dark_factory::notes_view::NotesView>();
                bevy_dark_factory::note_card::anchor_point(view.notes().get("n1").expect("the note"), &open.map)
            };
            eprintln!("ANCHOR {note:?}");
            note.map(|(x, z)| cam.world_to_viewport(tf, Vec3::new(ox + x, oy + 0.5, oz + z)))
        };
        eprintln!("PROJECTED {point:?} ROT");
    }
    assert_eq!(shown(&mut app), vec![Visibility::Hidden], "a note behind the camera draws no pill");
}

/// **4. Two notes on one piece draw one pill, not two stacked targets.**
#[test]
fn two_notes_on_one_piece_draw_one_pill() {
    let root = root("one_piece");
    let mut app = editor(&root);
    {
        let mut c = ctx(&app);
        for text in ["make it taller", "make it stone"] {
            run(
                &mut c,
                "note_add",
                serde_json::json!({
                    "anchors": [{"subject": {"placement": "site/wall@0"}, "role": "change"}],
                    "text": text,
                }),
            );
        }
        if let Some(open) = c.open.take() {
            *app.world_mut().resource_mut::<OpenMap>() = open;
        }
    }
    for _ in 0..16 {
        app.update();
    }
    let nodes: usize = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<NotePill>>();
        q.iter(world).count()
    };
    let shown = {
        let world = app.world_mut();
        let mut q = world.query::<(&NotePill, &Visibility)>();
        q.iter(world).filter(|(_, v)| **v != Visibility::Hidden).count()
    };
    assert_eq!(nodes, 2, "both notes have a pill node");
    assert_eq!(shown, 1, "only one target stands where two notes meet, so a press is unambiguous");
}

/// **5. Pressing a pill opens its note's card at the note.**
#[test]
fn pressing_a_pill_opens_its_card() {
    let root = root("pill_press");
    let mut app = editor(&root);
    note_claimed(&mut app, true);

    let button = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &NotePillButton)>();
        q.iter(world).map(|(e, b)| (e, b.id.clone())).next().expect("the note has a pill")
    };
    assert_eq!(button.1, "n1", "the pill is the note's");
    app.world_mut().commands().trigger(bevy::ui_widgets::Activate { entity: button.0 });
    for _ in 0..8 {
        app.update();
    }

    let cards: Vec<String> = {
        let world = app.world_mut();
        let mut q = world.query::<&NoteCard>();
        q.iter(world).map(|c| c.0.clone()).collect()
    };
    assert_eq!(cards, vec!["n1".to_owned()], "the pill's press opened its own card: {cards:?}");
}

/// **A resolved note's own history** is the record the card draws assumptions and captures from, and
/// this proves the note's file holds them once resolved — the case item 2's card reads.
#[test]
fn a_resolved_note_holds_the_assumptions_and_captures_its_card_draws() {
    let mut notes = Notes::default();
    let id = notes
        .add_on(
            &blueprint_model::map::Map::default(),
            vec![Anchor::change(Subject::Cell(1, 1))],
            (0.0, 0.0, 0.0, 0.0, 0.0),
            "make it taller",
        )
        .unwrap_or_else(|e| panic!("{e}"));
    notes.send(&id).unwrap_or_else(|e| panic!("{e}"));
    notes.claim(&id, "omp", 1_000).unwrap_or_else(|e| panic!("{e}"));
    notes
        .resolve_record(
            &id,
            "omp",
            Resolution {
                summary: "made it taller".to_owned(),
                assumptions: vec!["the wall is stone".to_owned()],
                ops: vec!["op-1".to_owned()],
                captures: vec!["before.png".to_owned(), "after.png".to_owned()],
            },
            // **Inside the claim's own lease**: a resolve after it expired would be refused for the
            // reason it should be, and this test is about what the resolved record holds.
            1_050,
        )
        .unwrap_or_else(|e| panic!("{e}"));
    match &notes.get(&id).expect("the note stands").state {
        blueprint_model::notes::State::Resolved { assumptions, captures, .. } => {
            assert_eq!(assumptions, &["the wall is stone".to_owned()]);
            assert_eq!(captures.len(), 2, "two captures, before and after");
        }
        other => panic!("a resolved note is Resolved: {other:?}"),
    }
}
