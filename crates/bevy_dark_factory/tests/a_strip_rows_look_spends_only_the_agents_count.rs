//! **A Look on a strip row spends the count only when the row is the agent's** (NS-16, #724).
//!
//! The Inspector's history strip draws Look on every row. A row that is a log line carries its own `seq`,
//! and a Look that lands on it is the person seeing that change, so the cursor moves and the count falls —
//! the same seam the follow's landing uses. A person's own row carries no `seq`: their own change is not
//! something the Night Shift did, and it is not what the cue counts.
//!
//! Before this file, that branch was code with nothing reaching it, so "an agent's row spends the count"
//! could not fail. It is pressed here on the drawn node, the way a person presses it.
//!
//! Research, quoted in the series' tracking issue (#730): a thing's own past is the subset a person acts on
//! (Cheng et al. 2023, `10.1145/3610220`), and workspace awareness is what stops them missing the other
//! party's work (Gutwin and Greenberg 2002, `10.1023/a:1021271517844`).

use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;

use bevy_dark_factory::editor::lock_on_placement;
use bevy_dark_factory::follow::{FOLLOW_EASE_S, FOLLOW_IDLE_S, LookChipNode};
use bevy_dark_factory::harness;
use bevy_dark_factory::inspector_view::InspectorHistoryLook;
use bevy_dark_factory::looked::Looked;
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::session::SessionStore;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;
const SETTLE: usize = 90;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> (PathBuf, PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
        .side(32.0)
        .build("m");
    let data = root.join(format!("data_{}", std::process::id()));
    (root, data)
}

fn editor(root: &std::path::Path, data: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    app.insert_resource(SessionStore(data.to_owned()));
    // **The follow is paused**, so nothing but the strip's Look moves the cursor.
    let settings = data.join("settings.yaml");
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(settings.clone()));
    bevy_dark_factory::setting_catalogue::write_key(
        &settings,
        "follow_agent",
        Some(bevy_dark_factory::setting_catalogue::Value::On(false)),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned() else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn apply(app: &mut App, operation: &str, parameters: serde_json::Value) -> serde_json::Value {
    call(app, "blueprint/operation_apply", serde_json::json!({"operation": operation, "parameters": parameters, "dry_run": false}))
}

fn drawn(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let node = {
        let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
        q.iter(world).next()?
    };
    let kids = world.entity(node).get::<Children>()?.to_vec();
    for kid in kids {
        if let Some(text) = world.entity(kid).get::<Text>() {
            return Some(text.0.clone());
        }
    }
    Some(String::new())
}

/// **The number the cue counts**: the agent's changes after the watermark, read through the same cache
/// the chip reads, so this is the cue's number and not a second reading of the log.
fn unseen(app: &mut App) -> usize {
    let (root, seq, open) = {
        let world = app.world();
        let project = world
            .get_resource::<bevy_dark_factory::project::Project>()
            .unwrap_or_else(|| panic!("the editor holds no project, so nothing is counted"));
        let looked = world
            .get_resource::<Looked>()
            .unwrap_or_else(|| panic!("the editor holds no watermark, so nothing is counted"));
        let open = world.get_resource::<OpenMap>().cloned();
        (project.root.clone(), looked.seq(), open)
    };
    let mut cache = std::mem::take(&mut *app.world_mut().resource_mut::<bevy_dark_factory::agent_view::UnseenCache>());
    let count = cache.current(&root, seq, open.as_ref()).changes.len();
    app.world_mut().insert_resource(cache);
    count
}

/// **The person reaches for the view and lets go**: a key down and up, which is what empties the
/// follow's queue and holds it for [`FOLLOW_IDLE_S`] afterwards.
fn gesture(app: &mut App) {
    for state in [bevy::input::ButtonState::Pressed, bevy::input::ButtonState::Released] {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: KeyCode::ShiftLeft,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state,
            text: None,
            window: Entity::PLACEHOLDER,
            repeat: false,
        });
        app.update();
    }
    for _ in 0..frames_of(FOLLOW_IDLE_S) {
        app.update();
    }
}

fn id_at(app: &App, at: (f32, f32)) -> String {
    app.world()
        .resource::<OpenMap>()
        .map
        .placements
        .iter()
        .find(|p| p.at == at)
        .unwrap_or_else(|| panic!("no placement at {at:?}"))
        .id
        .clone()
}

/// **Run frames until the cursor has stood still for a while**, so a landing still queued behind a press is
/// not read as the next press's doing. The follow carries one request a frame and the ease takes
/// `FOLLOW_EASE_S`, so "the press did nothing" has to mean nothing after the queue emptied.
fn settle(app: &mut App) {
    let mut last = app.world().resource::<Looked>().seq();
    let mut still = 0;
    for _ in 0..frames_of(FOLLOW_EASE_S * 8.0) {
        app.update();
        // **A press is not spent until its request has been taken**: `PendingLook` is one slot, and reading
        // the cursor while a request is still queued would charge the next press for this one.
        if app.world().resource::<bevy_dark_factory::agent_view::PendingLook>().is_some() {
            still = 0;
            continue;
        }
        let now = app.world().resource::<Looked>().seq();
        if now == last {
            still += 1;
        } else {
            last = now;
            still = 0;
        }
        if still >= frames_of(0.5) {
            return;
        }
    }
    panic!("the cursor never came to rest");
}

/// **The strip's Look node on the row for that operation whose `by` is this move**, as the person
/// presses it. `by` is `None` for a row that carries no move (a `note_add` names anchors, not a
/// displacement), and two rows of one kind are told apart by theirs, so a press on the wrong one
/// measures nothing.
fn the_rows_look(app: &mut App, operation: &str, by: Option<[f64; 2]>) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &InspectorHistoryLook)>()
        .iter(world)
        .find(|(_, look)| {
            look.operation == operation
                && match by {
                    Some(by) => look.params["by"].as_array().is_some_and(|at| at == &[serde_json::json!(by[0]), serde_json::json!(by[1])]),
                    None => look.params.get("by").is_none(),
                }
        })
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("the strip draws Look on a `{operation}` row with by {by:?}"))
}

#[test]
fn an_agents_row_spends_the_count_and_a_persons_row_does_not() {
    let (root, data) = room("strip_row_seq");
    let mut app = editor(&root, &data);
    let a = id_at(&app, (2.5, 2.5));

    // **The person's own move comes first**, because a press on any row is `Following::look_now` and the
    // oldest thing in the follow's queue lands with it — an agent change left queued would spend the count
    // under a press on the person's row, and the test would be measuring the queue rather than the row.
    //
    // It goes through `ops::dispatch` and not the BRP door, because the door is the agent's and stamps
    // every line it takes with the agent's source; the person's own line is written as their edit writes one.
    {
        use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
        let mut person = Ctx {
            project: Some(app.world().resource::<bevy_dark_factory::project::Project>().clone()),
            open: Some(app.world().resource::<bevy_dark_factory::project::OpenMap>().clone()),
            session: "person".to_owned(),
            source: Source::Human,
            ..Ctx::default()
        };
        match ops::dispatch(&mut person, "placement_move", &serde_json::json!({"id": a, "by": [0.0, 0.5]})) {
            Ok(Applied::Done { .. }) => {}
            other => panic!("the person's own move: {other:?}"),
        }
        app.world_mut().resource_mut::<bevy_dark_factory::project::OpenMap>().map = person.open.expect("the map").map;
    }
    assert!(lock_on_placement(app.world_mut(), &a), "the piece is on the map");
    for _ in 0..SETTLE {
        app.update();
    }
    assert_eq!(app.world().resource::<Looked>().seq(), 0, "nothing has been looked at yet");

    // **A Look on the person's own row spends nothing**: their change is not something the Night Shift did.
    let mine = the_rows_look(&mut app, "placement_move", Some([0.0, 0.5]));
    assert!(
        app.world().entity(mine).get::<InspectorHistoryLook>().is_some_and(|l| l.seq.is_none()),
        "the person's own row carries no log seq, which is what keeps their Look from spending the count"
    );
    app.world_mut().trigger(bevy_gooey::Activate { entity: mine });
    settle(&mut app);
    assert_eq!(
        app.world().resource::<Looked>().seq(),
        0,
        "a person's own row spent the count, which is a number for the Night Shift's changes alone"
    );

    // **The agent works under a note**, so its move is an agent line with a `seq` the cue counts.
    let note = serde_json::json!({
        "anchors": [
            {"subject": {"placement": a}, "role": "change"},
            {"subject": {"region": {"rect": [1.0, 1.0, 6.0, 6.0]}}, "role": "change"},
        ],
        "text": "nudge the wall",
    });
    assert_eq!(apply(&mut app, "note_add", note).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(&mut app, "note_send", serde_json::json!({})).get("outcome"), Some(&serde_json::json!("applied")));
    assert_eq!(apply(&mut app, "note_claim", serde_json::json!({"id": "n1", "agent": "omp"})).get("outcome"), Some(&serde_json::json!("applied")));
    let moved = apply(&mut app, "placement_move", serde_json::json!({"id": a, "by": [0.5, 0.0]}));
    assert_eq!(moved["outcome"], "applied", "{moved}");
    assert!(lock_on_placement(app.world_mut(), &a), "the piece is still selected, so the strip redraws");
    for _ in 0..SETTLE {
        app.update();
    }
    // **A gesture empties the follow's queue, and NS-16's count survives it.** Every Look is
    // `Following::look_now`, and a press takes the oldest request *waiting* — with the follow paused,
    // the agent's changes stay queued, and a press on any row would spend the queue's change rather
    // than the row's. The queue is emptied here so each press below measures the row it lands on.
    gesture(&mut app);
    assert!(drawn(&mut app).is_some_and(|w| w.contains("since you looked")), "the agent's move is counted: {:?}", drawn(&mut app));
    // **The number the cue draws**, read through its own cache: the agent's lines after the watermark,
    // less the ones the note's own card reports (`follow::THE_CARDS_OWN_LINES`). This test does not say
    // what it is — only how a Look moves it.
    let counted = unseen(&mut app);
    assert!(counted > 0, "the agent's work left nothing for the cue to count: {:?}", drawn(&mut app));
    // **Nothing waits to be framed again**: the gesture above emptied the queue and no later change
    // has landed, so a press below is the row's and nothing else's.
    assert_eq!(
        app.world().resource::<bevy_dark_factory::follow::Following>().pending(),
        0,
        "a request was still queued when the rows are pressed, so a press would measure the queue"
    );

    // **A Look on the agent's oldest row spends exactly the one change it stands for.** `note_add` is
    // the oldest line the cue counts, so the cursor moves one step and the count falls by one — where
    // a press on the newest row would jump the cursor past everything and prove less.
    let theirs = the_rows_look(&mut app, "note_add", None);
    assert!(
        app.world().entity(theirs).get::<InspectorHistoryLook>().is_some_and(|l| l.seq.is_some()),
        "an agent's row carries the log seq its Look spends"
    );
    app.world_mut().trigger(bevy_gooey::Activate { entity: theirs });
    settle(&mut app);
    assert!(
        app.world().resource::<Looked>().seq() > 0,
        "an agent's row Look did not spend the count it stands for, so the cue keeps counting a change the person was shown"
    );
    assert_eq!(
        unseen(&mut app),
        counted - 1,
        "the count did not fall by the one change the row's Look passed: {:?}",
        drawn(&mut app)
    );

    // **And the person's own row spends none of it**: the count is the Night Shift's changes alone, so
    // a Look on a person's line leaves it exactly where it was.
    let standing = unseen(&mut app);
    assert!(standing > 0, "a count stands after the agent's row was looked at: {:?}", drawn(&mut app));
    let yours = the_rows_look(&mut app, "placement_move", Some([0.0, 0.5]));
    assert!(
        app.world().entity(yours).get::<InspectorHistoryLook>().is_some_and(|l| l.seq.is_none()),
        "the person's own row carries no log seq, which is what keeps their Look from spending the count"
    );
    app.world_mut().trigger(bevy_gooey::Activate { entity: yours });
    settle(&mut app);
    assert_eq!(
        unseen(&mut app),
        standing,
        "a person's own row spent a count that is the Night Shift's: {:?}",
        drawn(&mut app)
    );
}
