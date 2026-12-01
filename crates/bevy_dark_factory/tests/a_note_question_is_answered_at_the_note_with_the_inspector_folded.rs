//! **A note waiting on a question is answered at the note, with the Inspector folded** (#708, NS-12).
//!
//! Zen mode folds the dock the Inspector lives in (`shell_view::ZenParts`), so a Night Shift that has
//! asked its question is unseen in exactly the state a person went to for the picture: the question
//! stood in the Inspector's NOTES section and nowhere else.
//!
//! What this proves, and nothing else:
//!
//! 1. With Zen on, a claimed note that has asked has a card on screen **inside the note anchor's own
//!    screen rectangle** — the pill stands at the object, the card opens at it.
//! 2. Pressing that card's **Yes** dispatches `note_answer`, so the note's own history holds the
//!    answer and the operation log holds a `note_answer` line.
//!
//! It fails before the change: the question existed only in the Inspector, which Zen folds.
//!
//! DOIs this test stands on:
//! - 10.1145/3706598.3713285 (Jelly): *"Clicking on an item opens a popup card, showing full detailed
//!   information … We choose the popup as a default form of revealing the details for in-situ
//!   inspection."*
//! - 10.1145/3544548.3580969 (Choice Over Control): recognition over recall — the question is offered
//!   where the person is looking, with its answer beside it.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use blueprint_model::notes::{self, Anchor, Notes, Subject};
use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::note_card::{NoteCard, NotePill, NoteQuestion};
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::shell_view::ShellView;

use crate::fixtures;

const QUESTION: &str = "Shall I widen the wall by one cell?";

/// The least a pill may be, logical px: WCAG 2.2 SC 2.5.8's target.
const PILL_PX: f32 = 24.0;

/// **How close a pill must stand to its note's ground**: the projection is exact, and the box's
/// centre is what is compared, so this is rounding.
const ON_THE_NOTE_PX: f32 = 1.0;

/// **How far over its note a pill stands**: the lift that keeps the mark clear of a flat piece's top
/// face, at this fixture's framing.
const PILL_LIFT_PX: f32 = 64.0;

/// **How close the card must open to the note**: a card is wider than its pill and opens beside it,
/// so "at the note" means within one gap of the note's own mark — not at the anchor's exact centre.
const CARD_REACH: f32 = 48.0;

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_card_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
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

/// **A note on the wall, sent, claimed by `omp`, which then asks the question.**
fn claimed_and_asking(app: &mut App) {
    let mut c = ctx(app);
    let anchor = Anchor::change(Subject::Placement("site/wall@0".to_owned()));
    run(&mut c, "note_add", serde_json::json!({"anchors": [anchor], "text": "make the wall taller"}));
    run(&mut c, "note_send", serde_json::json!({}));
    run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    // **The agent's own ask, through the agent's door**, so the question is the one an agent writes.
    c.source = Source::Agent;
    run(&mut c, "note_ask", serde_json::json!({"id": "n1", "question": QUESTION}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
    for _ in 0..8 {
        app.update();
    }
}

/// **Step until the pills stop moving**: the placement is written from the camera's transform of the
/// frame before, and the rig glides to a new framing, so a single frame's reading compares a stale
/// placement against a live projection.
fn settle(app: &mut App) {
    // The rig eases toward a framing and never lands on it exactly, so this is a tolerance, not an
    // equality: a tenth of a pixel is a place a person cannot see.
    let mut last: Option<Vec<Vec2>> = None;
    for _ in 0..600 {
        app.update();
        let now: Vec<Vec2> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&bevy_gooey::PlacedAt, With<NotePill>>();
            q.iter(world)
                .map(|at| {
                    let left = if let Val::Px(v) = at.0.left { v } else { 0.0 };
                    let top = if let Val::Px(v) = at.0.top { v } else { 0.0 };
                    Vec2::new(left, top)
                })
                .collect()
        };
        if let Some(last) = &last
            && !now.is_empty()
            && last.len() == now.len()
            && last.iter().zip(&now).all(|(a, b)| (*a - *b).length() <= 0.5)
        {
            return;
        }
        last = Some(now);
    }
    panic!("the pills never settled");
}

fn zen(app: &mut App) {
    app.world_mut().resource_mut::<ShellView>().zen = true;
    for _ in 0..8 {
        app.update();
    }
    assert!(app.world().resource::<ShellView>().zen, "the test did not manage to fold the shell, so it would prove nothing");
}

/// The screen rectangle (logical pixels) a node is drawn in, as its centre and its size.
fn rect(app: &App, entity: Entity) -> Option<(Vec2, Vec2)> {
    let node = app.world().get::<ComputedNode>(entity)?;
    let at = app.world().get::<UiGlobalTransform>(entity)?;
    Some((at.translation * node.inverse_scale_factor(), node.size() * node.inverse_scale_factor()))
}

/// **Where the note's anchor is on screen**, in the interface's own pixels — the units a node's
/// `UiGlobalTransform` and its `PlacedAt` are in, which are the window's over `UiScale`.
fn anchor_on_screen(app: &mut App) -> Vec2 {
    let open = app.world().resource::<OpenMap>();
    let placed = open.map.placements.iter().find(|p| p.id == "site/wall@0").expect("the fixture places the wall").at;
    let world = Vec3::new(open.map.origin.0 + placed.0, open.map.origin.1, open.map.origin.2 + placed.1);
    let mut q = app.world_mut().query_filtered::<(&Camera, &GlobalTransform), With<bevy_dark_factory::view::MainCamera>>();
    let (camera, transform) = q.single(app.world()).expect("the editor has one main camera");
    let at = camera.world_to_viewport(transform, world).unwrap_or_else(|e| panic!("the anchor is not on screen: {e:?}"));
    let scale = app.world().resource::<bevy::ui::UiScale>().0.max(f32::EPSILON);
    (at + camera.logical_viewport_rect().map_or(Vec2::ZERO, |r| r.min)) / scale
}

/// **How far `rect` stands from `point`**, zero when the point is inside it.
fn reach_of(at: Vec2, size: Vec2, point: Vec2) -> f32 {
    let half = size * 0.5;
    let d = (at - point).abs() - half;
    d.max(Vec2::ZERO).length()
}

/// **1. With the Inspector folded, the question stands on a card at the note.**
#[test]
fn with_the_inspector_folded_the_question_stands_on_a_card_at_the_note() {
    let root = root("at_the_note");
    let mut app = editor(&root);
    claimed_and_asking(&mut app);
    zen(&mut app);
    settle(&mut app);

    let asked: Vec<(String, Entity)> = {
        let world = app.world_mut();
        let mut q = world.query::<(&NoteQuestion, Entity)>();
        q.iter(world).map(|(q, e)| (q.0.clone(), e)).collect()
    };
    assert_eq!(asked.len(), 1, "one note is asking, so one question is on screen: {asked:?}");
    assert_eq!(asked[0].0, QUESTION, "the card holds the note's own question");
    let question = asked[0].1;

    let panel = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &NoteCard)>();
        q.iter(world).map(|(e, c)| (e, c.0.clone())).next().expect("a card is on screen")
    };
    assert_eq!(panel.1, "n1", "the card is the asking note's");
    let (card_at, card_size) = rect(&app, panel.0).expect("the card is laid out");
    assert!(card_size.x > 100.0 && card_size.y > 40.0, "the card is a card, not a bare line: {card_size:?}");

    // **The question is inside the card**, so what a person reads is what the card is about.
    let (q_at, q_size) = rect(&app, question).expect("the question is laid out");
    let half = card_size * 0.5;
    assert!(
        (q_at - card_at).abs().cmple(half).all(),
        "the question ({q_at:?}) is not inside the card ({card_at:?}, {card_size:?})"
    );
    let _ = q_size;

    // **The card stands at the note**: the note's own ground, projected through the map camera.
    let anchor = anchor_on_screen(&mut app);
    let reach = reach_of(card_at, card_size, anchor);
    assert!(
        reach <= CARD_REACH,
        "the card ({card_at:?}, {card_size:?}) stands {reach} px from the note's anchor ({anchor:?}), \n         and a question asked anywhere else is the defect this issue names"
    );

    // **And it is on screen**: a card under the fold or off the viewport is no answer either.
    let win = {
        let mut q = app.world_mut().query_filtered::<&Camera, With<bevy_dark_factory::view::MainCamera>>();
        let camera = q.single(app.world()).expect("the editor has one main camera");
        camera.logical_viewport_rect().expect("the camera has a viewport")
    };
    assert!(
        (card_at - card_size * 0.5).cmpge(win.min).all() && (card_at + card_size * 0.5).cmple(win.max).all(),
        "the card ({card_at:?}, {card_size:?}) is not inside the window ({win:?})"
    );

    // **And the pill stands on the anchor itself**, a target a pointer can hit (WCAG 2.5.8, 24 px).
    let pills: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<NotePill>>();
        q.iter(world).collect()
    };
    assert_eq!(pills.len(), 1, "one standing note draws one pill: {pills:?}");
    let (pill_at, pill_size) = rect(&app, pills[0]).expect("the pill is laid out");
    assert!(
        pill_size.x >= PILL_PX - 0.5 && pill_size.y >= PILL_PX - 0.5,
        "the pill is a target a pointer can hit ({PILL_PX} px): {pill_size:?}"
    );
    // **On the anchor in `x`**, and over it by the lift that keeps the mark clear of a flat piece's
    // own top face: "the mark is on the note", in the two directions a person reads it.
    let drift = (pill_at.x - anchor.x).abs();
    assert!(drift <= ON_THE_NOTE_PX, "the pill ({pill_at:?}) stands {drift} px across from the note's anchor ({anchor:?})");
    let lift = anchor.y - pill_at.y;
    assert!(
        (-ON_THE_NOTE_PX..=PILL_LIFT_PX).contains(&lift),
        "the pill ({pill_at:?}) is {lift} px above the note's anchor ({anchor:?}), not on it"
    );
}

/// **2. Pressing the card's Yes answers the note there**, and the log says so.
#[test]
fn pressing_the_cards_yes_writes_the_answer_at_the_note() {
    let root = root("yes_at_the_note");
    let mut app = editor(&root);
    claimed_and_asking(&mut app);
    zen(&mut app);

    let card = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &NoteCard)>();
        q.iter(world).map(|(e, _)| e).next().expect("the card is on screen")
    };
    // **The card's own Yes**, found by climbing to the card: the Inspector's row carries the same
    // word and is merely folded, so "the Yes button" is not a fact until it is the card's descendant.
    let card_button = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &bevy_dark_factory::editor::NoteLeaseButton)>();
        let candidates: Vec<Entity> = q
            .iter(world)
            .filter(|(_, b)| b.op == "note_answer" && b.text == "yes")
            .map(|(e, _)| e)
            .collect();
        let mut parents = world.query::<&ChildOf>();
        let mut found = None;
        for candidate in candidates {
            let mut at = candidate;
            for _ in 0..8 {
                let Ok(parent) = parents.get(world, at) else { break };
                at = parent.parent();
                if at == card {
                    found = Some(candidate);
                    break;
                }
            }
        }
        found.expect("the card shows Yes")
    };
    app.world_mut().commands().trigger(bevy::ui_widgets::Activate { entity: card_button });
    for _ in 0..8 {
        app.update();
    }

    // **The note's own record**, read from the file the operation wrote.
    let path = notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let on_disk = Notes::load(&path).unwrap_or_else(|e| panic!("{e}"));
    let note = on_disk.get("n1").expect("the note is still on the map");
    assert_eq!(note.pending_question(), None, "the question was answered: {:?}", note.history);
    assert!(
        note.history.iter().any(|e| matches!(&e.what, notes::What::Answered { answer } if answer == "yes")),
        "the history holds the person's answer: {:?}",
        note.history
    );

    // **And the receipt said so**, not a toast: the card is the answer, the line is the receipt, and a
    // person who pressed Yes needs to see their own word land.
    let said = app.world().resource::<EditorState>().status.line().to_owned();
    assert!(said.contains("answered") && said.contains("n1"), "the receipt names the note it answered: {said:?}");

    // **And the log has the line**, which is what an agent reads to go on.
    let project = app.world().resource::<Project>().clone();
    let entries = ops::read_entries_strict(&project, "which operations the answer was").unwrap_or_else(|e| panic!("{}", e.0));
    let answered: Vec<&ops::Entry> = entries.iter().filter(|e| e.op == "note_answer" && e.outcome == "applied").collect();
    assert_eq!(answered.len(), 1, "one `note_answer` line, from the card: {:?}", entries.iter().map(|e| e.op.clone()).collect::<Vec<_>>());

    // **And nothing is drawn asking any more**, because the record says it was answered.
    let still_asking = app.world_mut().query_filtered::<Entity, With<NoteQuestion>>().iter(app.world()).count();
    assert_eq!(still_asking, 0, "the question is gone from the card once it is answered");
}

/// **The editor's own state names the note the card is about**, so a later key or door can act on it.
#[test]
fn the_card_names_the_note_it_is_about() {
    let root = root("card_names");
    let mut app = editor(&root);
    claimed_and_asking(&mut app);
    zen(&mut app);
    let named = app.world_mut().query::<&NoteCard>().iter(app.world()).next().map(|c| c.0.clone());
    assert_eq!(named.as_deref(), Some("n1"), "the card is the one for note n1");
}
