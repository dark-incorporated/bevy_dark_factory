//! **Widening a note is the person's answer, and nothing else is** (#713, NS-13).
//!
//! A note points at a thing; a Night Shift that needs the thing beside it has two bad options today —
//! stop, or write past what the person pointed at. This makes the second one a question: the fence
//! refusal *names* the pieces beyond the scope (count and ids), the person widens the note to exactly
//! those pieces, and the same write then lands.
//!
//! What this proves, and nothing else:
//!
//! 1. Five books, a note on book 3. The agent's write to book 4 is refused, the refusal names book 4,
//!    and the **map file and the operation log are byte-identical** after it — the fence tried the
//!    write in a scratch copy and threw it away.
//! 2. The same `note_widen` from the **agent door** is refused, in one sentence saying a person widens
//!    a note.
//! 3. The person's `note_widen` of book 4 adds it as a Change anchor, and **the same write lands**.
//!
//! It fails before the change: there is no `note_widen`, and the refusal talks about cells and never
//! names the pieces outside.
//!
//! DOIs this test stands on:
//! - 10.1109/vr59515.2025.00045 (Chen et al. 2025): *"change book to purple, but the system changed all
//!   the books"* — the scope a person pointed at is the scope, and an agent that needs more asks.
//! - 10.1145/302979.303030 (Horvitz 1999): an agent defers to the person when acting would exceed what
//!   it was given.
//! - 10.1145/3706598.3713822 (Yen et al. 2025): a person's own adjustment of the scope is what makes the
//!   next attempt land, rather than another guess by the agent.

use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

/// The book the note points at.
const POINTED: &str = "site/book@3";
/// The book beside it, which the agent's write reaches.
const BESIDE: &str = "site/book@4";
/// The note's instruction.
const TEXT: &str = "change book to purple";

fn root(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("note_widen_{tag}_{}", std::process::id()))
        .side(16.0)
        .descriptor("site/book", "alpha")
        .place("site/book", (0.5, 0.5))
        .place("site/book", (1.5, 0.5))
        .place("site/book", (2.5, 0.5))
        .place("site/book", (3.5, 0.5))
        .place("site/book", (4.5, 0.5))
        .build("m")
}

/// **The editor's own context**: a project and an open map, read off the harness's files.
fn editor_ctx(app: &bevy::prelude::App) -> Ctx {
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

/// **The person leaves the note on book 3, sends it, and `omp` claims it.**
fn note_claimed(app: &mut bevy::prelude::App) {
    let mut c = editor_ctx(app);
    run(
        &mut c,
        "note_add",
        serde_json::json!({
            "anchors": [{"subject": {"placement": POINTED}, "role": "change"}],
            "text": TEXT,
        }),
    );
    run(&mut c, "note_send", serde_json::json!({}));
    run(&mut c, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
}

/// **The agent's write to book 4**, as the agent door sends it: turn the book beside the note.
///
/// A turn is the smallest write this build has whatever family crates it carries — a `#705`-style
/// value write lives behind an optional feature, and a fence about *where* a write lands must be
/// provable in the default build.
fn the_write() -> serde_json::Value {
    serde_json::json!({"id": BESIDE, "yaw": 90.0})
}

/// **The two files the acceptance calls byte-identical**: the map, and the operation log.
fn bytes(app: &bevy::prelude::App) -> (Vec<u8>, Vec<u8>) {
    let open = app.world().resource::<OpenMap>();
    let project = app.world().resource::<Project>();
    let map = std::fs::read(&open.map_path).unwrap_or_else(|e| panic!("the map file: {e}"));
    let log = std::fs::read(ops::oplog_path(&project)).unwrap_or_default();
    (map, log)
}

/// **The fence's answer for the agent's write**, found by the same path the apply door takes: the
/// note the agent holds, the operation's own trial, and the note's fence over what it measured.
fn fence_answer(c: &Ctx) -> Option<String> {
    let (_, holder) = bevy_dark_factory::ops_notes::held_note(c)?;
    bevy_dark_factory::ops_notes::fence_refusal(c, &holder, "placement_set_yaw", &the_write())
}

/// **1. The agent's write to book 4 is refused naming book 4, and nothing was written.**
#[test]
fn the_agents_write_beside_the_note_is_refused_naming_the_piece_and_writes_nothing() {
    let root = root("refused");
    let app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    let mut app = app;
    for _ in 0..4 {
        app.update();
    }
    note_claimed(&mut app);
    let before = bytes(&app);

    let c = editor_ctx(&app);
    let why = fence_answer(&c).expect("writing past the note is refused");
    assert!(why.contains(BESIDE), "the refusal names the piece outside the note ({BESIDE}): {why}");
    assert!(why.contains("1 thing"), "the refusal names how many are outside: {why}");

    assert_eq!(bytes(&app), before, "a refused write leaves the map and the log byte-identical");
}

/// **2. `note_widen` from the agent door is refused, in one sentence saying the person widens a note.**
#[test]
fn the_agent_cannot_widen_a_note() {
    let root = root("agent_cannot");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    note_claimed(&mut app);

    let mut c = editor_ctx(&app);
    c.source = Source::Agent;
    let refused = match ops::dispatch(&mut c, "note_widen", &serde_json::json!({"id": "n1", "pieces": [BESIDE]})) {
        Ok(Applied::Refused(e)) | Err(e) => e.0,
        Ok(Applied::Done { .. }) => panic!("an agent widened a note: the person's own scope was moved by the agent"),
    };
    assert!(refused.contains("person"), "the refusal says whose verb it is: {refused}");
    assert!(refused.contains("widen"), "the refusal names the verb a person has: {refused}");
}

/// **3. The person's widening of book 4 is what makes the same write land.**
#[test]
fn the_persons_widening_of_the_piece_beside_makes_the_same_write_land() {
    let root = root("widened");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    note_claimed(&mut app);

    // Still refused before the person's word.
    let c = editor_ctx(&app);
    assert!(fence_answer(&c).is_some(), "the write is refused before the person widens the note");

    // **The person's widening**, through the person's door.
    let mut c = editor_ctx(&app);
    run(&mut c, "note_widen", serde_json::json!({"id": "n1", "pieces": [BESIDE]}));
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }

    // **The note now points at book 4 as a Change**, through the model's own reader.
    let path = blueprint_model::notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let on_disk = blueprint_model::notes::Notes::load(&path).unwrap_or_else(|e| panic!("{e}"));
    let note = on_disk.get("n1").expect("the note is still on the map");
    assert!(
        note.anchors.iter().any(|a| a.subject.placement() == Some(BESIDE) && a.role == blueprint_model::notes::Role::Change),
        "book 4 is a Change anchor of the note: {:?}",
        note.anchors
    );

    // **The same write lands**: the fence passes it, and the real dispatch applies it.
    let c = editor_ctx(&app);
    assert_eq!(fence_answer(&c), None, "the person widened the note to the piece the write touches");
    let mut c = editor_ctx(&app);
    run(&mut c, "placement_set_yaw", the_write());
}

/// **4. The card offers the widening, and its press is the person's `note_widen`.**
///
/// The proposal puts the sentence in the refusal *and* the offer where the person is looking: the
/// note's card names how many things stand outside and adds exactly them. This drives the card's own
/// button, through the same observer the Inspector's row uses, and reads the note file the operation
/// wrote — so an agent's door and a person's card are one operation with one record.
#[test]
fn the_note_card_offers_the_widening_and_its_press_adds_the_piece() {
    use bevy::prelude::*;
    use bevy_dark_factory::editor::{EditorState, NoteLeaseButton};
    use bevy_dark_factory::note_card::NoteCard;

    let root = root("card_offers");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    note_claimed(&mut app);

    // **The refused write through the agent's door**, which is what fills the offer: the door records
    // the pieces its fence named, and the card reads them.
    {
        use bevy_dark_factory::ops_brp::OpsBridgePlugin;
        app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
        app.add_plugins(OpsBridgePlugin);
        for _ in 0..4 {
            app.update();
        }
        let answer = {
            use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
            let world = app.world_mut();
            let Some(RemoteMethodSystemId::Instant(id)) = world.resource::<RemoteMethods>().get("blueprint/operation_apply").cloned() else {
                panic!("`blueprint/operation_apply` is not registered");
            };
            let params = serde_json::json!({
                "operation": "placement_set_yaw",
                "parameters": the_write(),
                "dry_run": false,
            });
            world
                .run_system_with(id, Some(params))
                .unwrap_or_else(|e| panic!("{e:?}"))
                .unwrap_or_else(|e| panic!("{e:?}"))
        };
        assert_eq!(answer["outcome"], serde_json::json!("refused"), "the write past the note is refused: {answer}");
    }
    for _ in 0..8 {
        app.update();
    }

    eprintln!("WIDENING STATE: {:?}", app.world().resource::<bevy_dark_factory::editor::EditorState>().widening);
    // **The card is open on the held note** — the person opened it, the state a person is in when the
    // agent's write was refused — and it carries the Widen button.
    app.world_mut().resource_mut::<bevy_dark_factory::note_card::NoteCards>().open("n1");
    for _ in 0..4 {
        app.update();
    }
    let card = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &NoteCard)>();
        q.iter(world).map(|(e, c)| (e, c.0.clone())).next()
    };
    eprintln!(
        "PILLS {:?} OPEN {:?} CARDS {:?} LEASES {:?} NOTES {:?}",
        {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, bevy::prelude::With<bevy_dark_factory::note_card::NotePill>>();
            q.iter(world).count()
        },
        app.world().resource::<bevy_dark_factory::note_card::NoteCards>().open_of(app.world().resource::<bevy_dark_factory::notes_view::NotesView>().notes()),
        {
            let world = app.world_mut();
            let mut q = world.query::<Entity>();
            let _ = &mut q;
            let mut q = world.query_filtered::<Entity, bevy::prelude::With<NoteCard>>();
            q.iter(world).count()
        },
        {
            let world = app.world_mut();
            let mut q = world.query::<&NoteLeaseButton>();
            q.iter(world).map(|b| (b.op, b.widen.clone())).collect::<Vec<_>>()
        },
        app.world().resource::<bevy_dark_factory::notes_view::NotesView>().notes().notes.len(),
    );
    let widen: Vec<(Entity, NoteLeaseButton)> = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &NoteLeaseButton)>();
        q.iter(world).filter(|(_, b)| b.op == "note_widen").map(|(e, b)| (e, b.clone())).collect()
    };
    assert_eq!(widen.len(), 1, "the card offers one widening: {widen:?}");
    assert_eq!(widen[0].1.widen, vec![BESIDE.to_owned()], "it names the piece the refusal named");

    // **The button is the card's**, not the Inspector's: an Inspector row would need the panel open.
    if let Some((card_entity, _)) = card {
        let mut parents = app.world_mut().query::<&ChildOf>();
        let mut at = widen[0].0;
        let mut reached = false;
        for _ in 0..10 {
            let Ok(parent) = parents.get(&app.world(), at) else { break };
            at = parent.parent();
            if at == card_entity {
                reached = true;
                break;
            }
        }
        assert!(reached, "the Widen button is inside the note's card");
    }

    // **The person's press** answers the fence, and the note now names the piece.
    app.world_mut().commands().trigger(bevy::ui_widgets::Activate { entity: widen[0].0 });
    for _ in 0..8 {
        app.update();
    }
    let path = blueprint_model::notes::path_for_map(&app.world().resource::<OpenMap>().map_path);
    let on_disk = blueprint_model::notes::Notes::load(&path).unwrap_or_else(|e| panic!("{e}"));
    let note = on_disk.get("n1").expect("the note is still on the map");
    assert!(
        note.anchors.iter().any(|a| a.subject.placement() == Some(BESIDE) && a.role == blueprint_model::notes::Role::Change),
        "the card's press added the piece as a Change anchor: {:?}",
        note.anchors
    );
    assert!(note.history.iter().any(|e| matches!(&e.what, blueprint_model::notes::What::Widened { .. })), "the note's history records the widening");
    let _ = app.world().resource::<EditorState>();
}
