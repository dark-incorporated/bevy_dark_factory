//! **A note's pill stands after a door switch, and over a note with one stale anchor** (#708 review).
//!
//! Two ways the pill could be absent in the state a person needs it, both found by the director's
//! second read of the note card:
//!
//! 1. **A workspace switch despawns the frame.** `Frame` is the one resource a door change builds
//!    fresh rather than resets (`screen.rs`), so the next door has a new viewport and every pill taken
//!    down with the old one. The pills are rebuilt from a cache of what they were built from, so a
//!    cache that named only the notes would answer "already built" for a viewport that has none: a
//!    Night Shift waiting on a question, unseen after the switch, which is the defect the pill exists
//!    to fix.
//! 2. **One stale anchor.** `anchor_point` walks the note's anchors, and a piece the map no longer has
//!    is a note that has outlived its piece — `Notes::dangling`'s report, not a reason for the note to
//!    lose its mark. It must stand on the ground the note's other anchors name.
//!
//! Neither is a test of the card: the pill is the thing a person presses, so both assert the pill.

use bevy::prelude::*;
use blueprint_model::notes::{Anchor, Notes, Role, Subject};
use bevy_dark_factory::note_card::NotePill;
use bevy_dark_factory::ops::{self, Applied, Ctx};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_switch_{tag}_{}", std::process::id()))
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

/// The ids of the pills on screen, in the order the world reports them.
fn pills(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&NotePill>();
    let mut ids: Vec<String> = q.iter(world).map(|p| p.id.clone()).collect();
    ids.sort();
    ids
}

/// **Switch to `workspace` by its chord, as a person does**, and let the frame and the pills settle.
fn switch(app: &mut App, workspace: Workspace) {
    use bevy_dark_factory::keys::{self, Action};
    let action = Action::ALL
        .into_iter()
        .find(|a| a.workspace() == Some(workspace))
        .unwrap_or_else(|| panic!("no chord goes to {}", workspace.title()));
    let binding = keys::binding(action);
    use bevy::input::ButtonState;
    let window = app.world_mut().query_filtered::<Entity, With<bevy::window::PrimaryWindow>>().single(app.world()).ok();
    let send = |app: &mut App, key_code: KeyCode, state: ButtonState| {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: window.unwrap_or(Entity::PLACEHOLDER),
        });
    };
    for state in [ButtonState::Pressed, ButtonState::Released] {
        send(app, keys::MOD_KEYS[0], state);
        send(app, binding.key, state);
        app.update();
    }
    for _ in 0..24 {
        app.update();
    }
    assert_eq!(
        app.world().get_resource::<Workspace>().copied(),
        Some(workspace),
        "the chord did not open {}, so this would prove nothing",
        workspace.title()
    );
}

/// **1. A note's pill is there after a workspace switch, and after coming back.**
#[test]
fn a_notes_pill_stands_after_a_workspace_switch_and_back() {
    let root = root("switch");
    let mut app = editor(&root);
    {
        let mut c = ctx(&app);
        run(
            &mut c,
            "note_add",
            serde_json::json!({
                "anchors": [{"subject": {"placement": "site/wall@0"}, "role": "change"}],
                "text": "make the wall taller",
            }),
        );
        run(&mut c, "note_send", serde_json::json!({}));
        if let Some(open) = c.open.take() {
            *app.world_mut().resource_mut::<OpenMap>() = open;
        }
    }
    for _ in 0..12 {
        app.update();
    }
    assert_eq!(pills(&mut app), vec!["n1".to_owned()], "the note draws its pill on the Map door");

    // **Away to the Kit door and back.** The Map's own frame is rebuilt both times, so the pill must be
    // spawned into the new viewport rather than answered for by the cache.
    for elsewhere in [Workspace::Kit, Workspace::Map, Workspace::Design, Workspace::Map] {
        switch(&mut app, elsewhere);
        if elsewhere == Workspace::Map {
            assert_eq!(
                pills(&mut app),
                vec!["n1".to_owned()],
                "the note's pill is back on the Map door, after {}",
                elsewhere.title()
            );
        }
    }
}

/// **2. A note with one stale placement anchor still stands on the ground its other anchor names.**
#[test]
fn a_note_with_one_stale_anchor_still_draws_its_pill() {
    let root = root("stale");
    let mut app = editor(&root);
    // **A note of two anchors, one naming a piece the map does not have**: reachable through the notes
    // file itself, because `note_add` refuses a placement anchor the map lacks — and a note outliving
    // its piece is the state `Notes::dangling` reports on a map the person has since edited.
    let path = blueprint_model::notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let mut notes = Notes::default();
    // **A note of anchors and no site** — a note made by a pick or a Shift-click, whose ground is
    // whatever its anchors name — with one Change anchor naming a piece the map does not have and one
    // Like anchor on a cell. `add_on` refuses that placement and rightly so, so the note is made and the
    // stale anchor written after it: a note outliving its piece is the map's later edit.
    let id = notes
        .add(
            vec![Anchor::change(Subject::Cell(3, 3)), Anchor { subject: Subject::Cell(3, 3), role: Role::Like }],
            "tidy the corner",
        )
        .unwrap_or_else(|e| panic!("{e}"));
    notes.notes[0].anchors[0] = Anchor::change(Subject::Placement("site/wall@9".to_owned()));
    notes.notes[0].state = blueprint_model::notes::State::Draft;
    assert!(notes.notes[0].site.is_none(), "the fixture is the case at issue: a note whose ground is its anchors alone");
    notes.send(&id).unwrap_or_else(|e| panic!("{e}"));
    notes.save(&path).unwrap_or_else(|e| panic!("{e}"));
    // **The write is announced**, as every operation that writes the notes file does: the view follows
    // the index's stamp, and a file written behind its back waits for the sweep's debounce.
    bevy_dark_factory::project_index::note_path_written(&path);
    for _ in 0..12 {
        app.update();
    }

    // The note is the case at issue: its anchor names a piece the map does not have, and its ground is
    // still the cell the Like names.
    let open = app.world().resource::<OpenMap>();
    assert!(
        !open.map.placements.iter().any(|p| p.id == "site/wall@9"),
        "the fixture is the case at issue: the note names a piece the map does not have"
    );
    assert_eq!(
        bevy_dark_factory::note_card::anchor_point(
            app.world().resource::<bevy_dark_factory::notes_view::NotesView>().notes().get("n1").expect("the note"),
            &open.map
        ),
        Some((3.5, 3.5)),
        "the note stands on the cell its Like anchor names"
    );
    assert_eq!(pills(&mut app), vec!["n1".to_owned()], "a note with one stale anchor keeps its pill");
}
