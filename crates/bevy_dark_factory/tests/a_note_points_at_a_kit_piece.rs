//! **A note may point at a library (Kit) piece** (#732).
//!
//! #709 gave a note anchors on the map and on the ground: a placement, a cell, a region, a style area.
//! The Outliner's rows show placements and resolve, so an Option-click on one opened the note box on that
//! piece. A **Kit row shows a library piece** and an **Inspector row shows the selected thing's
//! properties** — and neither was a `Subject`, so a pick there did nothing (the issue's shipped state).
//!
//! The owner decided #732 on 2026-12-01: **a note may point at a library piece, through
//! `Subject::LibraryPiece`**. So:
//!
//! - an **Option-click on a Kit row** (a library piece in the KIT workspace's shelf) opens the note box
//!   with a `Change` anchor on that piece, through the same gesture path the Outliner's row uses;
//! - an **Option-click on the Inspector's rows** anchors the inspected placement, because what the
//!   Inspector shows is a selected thing on the map;
//! - **the fence admits a write to the piece** under a `Change` anchor on it (`piece_set_note`,
//!   `label_set`, …), and **refuses the same write under a `Like` anchor** — the Like is the model;
//! - a library write to a **different** piece than the note names is refused, because the note gave the
//!   agent one piece and not the library.
//!
//! `NOTES_VERSION` stays 2: the variant is additive, the same way #714's history variants were. A reader
//! without it refuses the notes file rather than guessing, which `docs/guide/data-files.md` records.

use bevy::input::{ButtonInput, InputSystems};
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use blueprint_model::notes::{self, Anchor, Notes, Role, Subject};
use bevy_dark_factory::editor::{EditorState, NoteBox, Tool};
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::ops_notes::fence_refusal;
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::tiles::{LibraryRow, Mode};
use serde_json::{Value, json};

use crate::fixtures;

/// **Which pointer press a frame sends**, and the keys held while it does.
#[derive(Default)]
struct Frame {
    keys: Vec<KeyCode>,
    pointer: Option<Vec2>,
    mouse: Option<bool>,
}

#[derive(Resource, Default)]
struct Script {
    next: Option<Frame>,
    held: Vec<KeyCode>,
}

fn drive(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let frame = script.next.take();
    for key in script.held.drain(..) {
        keys.release(key);
    }
    let Some(frame) = frame else {
        return;
    };
    for key in &frame.keys {
        keys.press(*key);
    }
    script.held = frame.keys;
    if let Ok(mut window) = windows.single_mut() {
        window.set_cursor_position(frame.pointer);
    }
    match frame.mouse {
        Some(true) => mouse.press(MouseButton::Left),
        Some(false) => mouse.release(MouseButton::Left),
        None => {}
    }
}

fn step(app: &mut App, frame: Frame) {
    app.world_mut().resource_mut::<Script>().next = Some(frame);
    app.update();
}

/// The modifier the note gesture is on, from the one place the crate names it.
fn modifier() -> KeyCode {
    bevy_dark_factory::keys::ALT_KEYS[0]
}

/// **The centre of the Kit row that shows `piece`**, in physical texels — the same spot a person's pointer
/// would stand on.
///
/// `UiGlobalTransform::translation` **is** the node's centre: bevy's layout adds the node's local centre
/// to the transform, so `translation + size * 0.5` lands on the row's bottom-right corner, which the row's
/// own rect does not contain. The row is found by the component the KIT shelf spawns (`tiles::LibraryRow`,
/// which carries the piece's id), so this reads what the editor drew and cannot pass while the shelf draws
/// no such row.
fn kit_row_of(app: &mut App, piece: &str) -> Vec2 {
    let world = app.world_mut();
    let mut rows =
        world.query::<(Entity, &LibraryRow, &bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform)>();
    let at = rows
        .iter(world)
        .find(|(_, row, _, _)| row.0 == piece)
        .map(|(_, _, node, tf)| {
            assert!(node.size() != Vec2::ZERO, "the shelf laid the row out: {:?}", node.size());
            tf.translation
        })
        .unwrap_or_else(|| {
            let drawn: Vec<&str> = rows.iter(world).map(|(_, row, _, _)| row.0.as_str()).collect();
            panic!("no Kit row for `{piece}`; the shelf drew {drawn:?}")
        });
    at
}

/// Two presses — down, then up — with the modifier held, over `at`.
fn option_click(app: &mut App, at: Vec2) {
    for down in [true, false] {
        step(app, Frame { keys: vec![modifier()], pointer: Some(at), mouse: Some(down) });
    }
}

/// **An Option-click on the Kit row that shows `piece`**, read at the moment of each press.
///
/// **The rect is re-read on every press, not once at the start.** The shelf rebuilds its rows whenever
/// what it would draw changes (`tiles::draw_ink` compares the ink and respawns), so a point read three
/// frames early can be standing where the row no longer is — and a test that failed that way would be
/// asserting a stale screen rather than the editor's rule. The gesture itself reads `ComputedNode` from
/// the layout that has already run, which is precisely what this does.
fn option_click_the_row(app: &mut App, piece: &str) {
    for down in [true, false] {
        let at = kit_row_of(app, piece);
        step(app, Frame { keys: vec![modifier()], pointer: Some(at), mouse: Some(down) });
    }
}

/// The draft the note box holds, as a note, so its anchors can be compared.
fn draft(app: &App) -> Option<blueprint_model::notes::Note> {
    app.world().resource::<NoteBox>().draft.as_ref().map(|d| blueprint_model::notes::Note {
        id: String::new(),
        anchors: d.anchors.clone(),
        text: d.text.clone(),
        state: blueprint_model::notes::State::Draft,
        site: None,
        picture: None,
        history: Vec::new(),
        auto: false,
    })
}

/// A headless editor on `door`'s panel, with nothing in hand so Option is the note's.
fn editor_on(tag: &str, door: Mode) -> (App, std::path::PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .descriptor("site/slab", "alpha")
        .place("site/wall", (0.0, 0.0))
        .build("m");
    let mut app = harness::build_headless_at(&root, "m", None, door).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<Script>();
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_systems(PreUpdate, drive.after(InputSystems));
    for _ in 0..8 {
        app.update();
    }
    {
        let mut state = app.world_mut().resource_mut::<EditorState>();
        state.tool = Tool::Place;
        state.brush = None;
    }
    (app, root)
}

/// **The KIT door's shelf**, where a library piece is a row.
///
/// **The MESHES shelf is up only while a library piece is selected** (`tiles`, "Which shelf the list is
/// showing": `selected_library_id.is_some()` is what draws it, and nothing else on the Meshes tab does).
/// A person gets there by clicking a row, and [`select_piece`] is the operation that click dispatches, so
/// this opens the shelf the same way — through the operation, never by writing the state field.
fn editor(tag: &str) -> (App, std::path::PathBuf) {
    let (mut app, root) = editor_on(tag, Mode::Meshes);
    {
        let project = app.world().resource::<Project>().clone();
        let mut state = app.world_mut().resource_mut::<bevy_dark_factory::tiles::ImportState>();
        bevy_dark_factory::editor::select_piece(&mut state, &project, "site/wall");
    }
    for _ in 0..8 {
        app.update();
    }
    (app, root)
}

/// **The editor the fence is asked of**: a project with one library piece to write to.
fn ctx_of(app: &mut App) -> Ctx {
    Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: Some(app.world().resource::<OpenMap>().clone()),
        session: "test".to_owned(),
        source: Source::Agent,
        ..Ctx::default()
    }
}

fn run(ctx: &mut Ctx, op: &str, p: Value) -> Result<String, String> {
    match ops::dispatch(ctx, op, &p) {
        Ok(Applied::Done { outcome, .. }) => Ok(outcome.summary),
        Ok(Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

/// **One note on `subject`, sent and claimed by `omp`** — the lease the fence asks for.
fn claimed_on(app: &mut App, subject: Value, role: &str) {
    let mut ctx = ctx_of(app);
    let note = json!({"anchors": [{"subject": subject, "role": role}], "text": "lower the roof"});
    run(&mut ctx, "note_add", note).unwrap_or_else(|e| panic!("{e}"));
    run(&mut ctx, "note_send", json!({})).unwrap_or_else(|e| panic!("{e}"));
    run(&mut ctx, "note_claim", json!({"id": "n1", "agent": "omp"})).unwrap_or_else(|e| panic!("{e}"));
}

/// **1. An Option-click on a Kit row opens the note box with that library piece as a Change anchor.**
#[test]
fn a_kit_row_option_click_anchors_its_library_piece() {
    let (mut app, _root) = editor("note_kit_row");
    // **The shelf draws both pieces and the press lands on `site/wall`'s own row** — so a pick that
    // answered "whatever row the shelf drew first" would answer the slab, which is the defect this states.
    let wall = kit_row_of(&mut app, "site/wall");
    let slab = kit_row_of(&mut app, "site/slab");
    assert_ne!(wall, slab, "the two rows have their own places on screen");

    option_click_the_row(&mut app, "site/wall");

    let draft = draft(&app).expect("an Option-click on a Kit row opens the note box");
    assert_eq!(
        draft.anchors,
        [Anchor { subject: Subject::LibraryPiece("site/wall".to_owned()), role: Role::Change }],
        "the pick is the library piece the row shows, a Change"
    );
}

/// **2. The Inspector's rows anchor the inspected placement**: what the panel shows is a selected thing.
#[test]
fn an_inspector_option_click_anchors_the_inspected_placement() {
    let (mut app, _root) = editor_on("note_inspector_row", Mode::Map);
    let placement = app.world().resource::<OpenMap>().map.placements[0].id.clone();
    assert!(
        bevy_dark_factory::editor::lock_on_placement(app.world_mut(), &placement),
        "the fixture map has the piece"
    );
    for _ in 0..6 {
        app.update();
    }
    // **The Inspector's own body**, found by the component the Map's INSPECTOR panel spawns it with.
    let at = {
        let world = app.world_mut();
        let mut inspectors = world.query_filtered::<
            (Entity, &bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform),
            With<bevy_dark_factory::inspector_view::PoseWidget>,
        >();
        let (_, node, tf) = inspectors
            .iter(world)
            .next()
            .unwrap_or_else(|| panic!("the INSPECTOR draws its pose block while a piece is selected"));
        let at = tf.translation;
        assert!(node.size() != Vec2::ZERO, "the pose block is laid out: {:?}", node.size());
        at
    };

    // **The press needs the pointer to be somewhere**, and the note box opens on the pick rather than on
    // where the pointer is, so a point on the panel is enough.
    for down in [true, false] {
        step(&mut app, Frame { keys: vec![modifier()], pointer: Some(at), mouse: Some(down) });
    }

    let draft = draft(&app).expect("an Option-click on an Inspector row opens the note box");
    assert_eq!(
        draft.anchors,
        [Anchor { subject: Subject::Placement(placement), role: Role::Change }],
        "the pick is the placement the Inspector shows, a Change"
    );
}

/// **3. A library write to the note's own piece is admitted under a Change anchor.**
#[test]
fn an_agents_library_write_under_a_change_anchor_is_admitted() {
    let (mut app, _root) = editor("note_kit_fence_change");
    claimed_on(&mut app, json!({"library_piece": "site/wall"}), "change");
    let mut ctx = ctx_of(&mut app);

    let write = json!({"id": "site/wall", "note": "the roof sits low"});
    let why = fence_refusal(&ctx, "omp", "piece_set_note", &write);
    assert!(why.is_none(), "the note names this piece to change, so the write is admitted: {why:?}");

    // And the write really lands, which is the other half of "admitted".
    run(&mut ctx, "piece_set_note", write).expect("a write under the note's Change anchor is done");
}

/// **4. The same write under a Like anchor is refused**: the Like is the model, which is read, not written.
#[test]
fn the_same_library_write_under_a_like_anchor_is_refused() {
    let (mut app, _root) = editor("note_kit_fence_like");
    claimed_on(&mut app, json!({"library_piece": "site/wall"}), "like");
    let ctx = ctx_of(&mut app);

    let why = fence_refusal(&ctx, "omp", "piece_set_note", &json!({"id": "site/wall", "note": "the roof sits low"}))
        .expect("a Like anchor is read and not written");
    assert!(why.contains("Like") && why.contains("library piece site/wall"), "{why}");
    assert!(why.contains("nothing was changed"), "{why}");
}

/// **5. A library write to a piece the note did not name is refused** — the note gave one piece, not the library.
#[test]
fn a_library_write_to_another_piece_is_refused() {
    let (mut app, _root) = editor("note_kit_fence_other");
    claimed_on(&mut app, json!({"library_piece": "site/wall"}), "change");
    let ctx = ctx_of(&mut app);

    let why = fence_refusal(&ctx, "omp", "piece_set_note", &json!({"id": "site/slab", "note": "the wall is thick"}))
        .expect("the note named the wall and not the slab");
    assert!(why.contains("site/slab") && why.contains("outside"), "{why}");
    assert!(why.contains("nothing was changed"), "{why}");
}

/// **6. The AnchorKind round trip holds for the new variant**, on the model alone.
#[test]
fn a_library_piece_is_its_own_anchor_kind() {
    use blueprint_model::notes::AnchorKind;
    let subject = Subject::LibraryPiece("site/wall".to_owned());
    assert_eq!(AnchorKind::of(&subject), AnchorKind::LibraryPiece);
    assert_eq!(AnchorKind::LibraryPiece.id(), "library_piece");
    assert_eq!(AnchorKind::named("library_piece"), Some(AnchorKind::LibraryPiece));
    assert!(AnchorKind::ALL.contains(&AnchorKind::LibraryPiece), "the kind is in `ALL`: {:?}", AnchorKind::ALL);
    assert!(subject.rect().is_none(), "a library piece has no place on the map to frame");
    assert_eq!(Anchor::change(subject).said(), "change library piece site/wall");
}

/// **7. A notes file that names a library piece reads back to the same note**, so the variant is in the file
/// the way the doc says (`library_piece`), and `NOTES_VERSION` stays 2.
#[test]
fn a_library_piece_anchor_is_written_as_library_piece_and_reads_back() {
    let (mut app, root) = editor("note_kit_roundtrip");
    claimed_on(&mut app, json!({"library_piece": "site/wall"}), "change");
    let path = notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(text.contains("version: 2"), "the notes file stays at version 2: {text}");
    assert!(text.contains("library_piece"), "the variant is spelled `library_piece` in the file: {text}");
    let saved = Notes::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        saved.notes[0].anchors,
        vec![Anchor { subject: Subject::LibraryPiece("site/wall".to_owned()), role: Role::Change }],
        "the saved note holds the library-piece anchor with its role"
    );
    let _ = root;
}

/// **8. `families(library_piece)` names the operations that write a library piece**, and every one of them is
/// registered — the table the brief and `kind=` read, held to the registry.
///
/// **The family names whole names, never a bare `piece_`.** [`ops::fits`] is a prefix rule, so a `"piece_"`
/// entry would also claim `piece_select` and `piece_edit`, which write nothing: one is a view change and the
/// other opens a panel.
///
/// **Why this does not walk `writes_library()`.** That trait method answers a different question — "does
/// this change join the Meshes tab's history" — and `rig_adopt_measured` answers yes while writing `rigs`,
/// not a piece: its scope key is `rig:<name>`. Walking it would therefore demand that `library_piece` claim
/// a rig operation, which is exactly the conflation that put `pack_set_excluded` in the family. So the
/// library writers are named here, and each is checked twice: registered, and named whole by the family.
/// That its write is really admitted under a Change anchor is tests 3, 4 and 5 above.
#[test]
fn the_library_piece_family_names_the_piece_operations() {
    use blueprint_model::notes::AnchorKind;
    const WRITERS: &[&str] = &[
        "label_apply",
        "label_set",
        "piece_import",
        "piece_remove",
        "piece_set_cells",
        "piece_set_mount",
        "piece_set_note",
        "piece_set_width",
        "piece_turn",
    ];
    let family = ops::families(AnchorKind::LibraryPiece);
    for prefix in family {
        let hits = ops::registry().iter().filter(|op| op.name().starts_with(prefix)).count();
        assert!(hits > 0, "`{prefix}` names no registered operation");
    }
    for name in WRITERS {
        assert!(ops::find(name).is_some(), "`{name}` is registered");
        assert!(ops::fits(name, AnchorKind::LibraryPiece), "`{name}` writes a library piece, so it fits the kind");
        assert!(family.contains(name), "`{name}` writes a library piece, so `library_piece` must name it whole");
    }
    // **And nothing that writes no piece is claimed**: a view change, a panel switch, a pack's policy and a
    // rig's measurements are each somebody else's subject.
    for name in ["piece_select", "piece_edit", "label_suggest", "pack_set_excluded", "rig_adopt_measured"] {
        assert!(ops::find(name).is_some(), "`{name}` is registered");
        assert!(
            !ops::fits(name, AnchorKind::LibraryPiece),
            "`{name}` writes no library piece, so `library_piece` must not claim it"
        );
    }
    // **And does not answer a placement's family**, which is the verbs that fit a thing on the map.
    assert!(!ops::fits("piece_set_note", AnchorKind::Placement), "a library piece is not a placement");
}
