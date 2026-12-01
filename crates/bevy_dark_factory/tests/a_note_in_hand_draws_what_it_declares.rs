//! **A note in someone's hand draws what it declares it will write, and who holds it** (UX-32, #753,
//! the viewport-first shell's idea I2).
//!
//! Nothing on the art said where the agent was working or what it was about to touch; the only live
//! mark was the ring drawn after a write landed. The editor already has the information: a claim
//! declares up to [`blueprint_model::notes::WRITES_MAX`] writes and the note card lists them, but
//! nothing drew them on the art. Lehmann et al. 2026 (10.1145/3772318.3790648) measured agent work that
//! started away from where anyone was looking as accepted far less often and reported as overwhelming,
//! and name an in-document presence indicator as their next step; Piumsomboon et al. 2019
//! (10.3389/frobt.2019.00005) measured that a cue which *ends on the object* beat one that describes
//! the person — *"the gaze ray indicated a precise location of where the user was looking"*.
//!
//! **What is proved**
//!
//! 1. With no note held, nothing is drawn.
//! 2. An agent claims a note declaring `wall@1`; the ring set names it.
//! 3. `note_release` empties the set; `note_renew` keeps it.
//! 4. The chip naming the holder costs the art a union with the compass, not a sum: `rects.art_share_net`
//!    is exactly what the one compass would take.
//! 5. The 1.5 s follow-ring test passes unchanged (see `the_editor_follows_an_agents_change`).

use bevy::prelude::*;
use bevy_dark_factory::declared_hold::{DeclaredHold, HolderChip};
use bevy_dark_factory::project::OpenMap;
use bevy_dark_factory::project::Project;
use serde_json::{json, Value};

use crate::fixtures;

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(&format!("declared_{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place_as("p1", "site/wall", (5.5, 5.5))
        .place_as("p2", "site/wall", (9.5, 9.5))
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    // **The agent's door**, which `blueprint/state` is answered through — the only thing this file asks
    // the transport for.
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..12 {
        app.update();
    }
    app
}

fn ctx(app: &App) -> bevy_dark_factory::ops::Ctx {
    bevy_dark_factory::ops::Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        source: bevy_dark_factory::ops::Source::Agent,
        ..bevy_dark_factory::ops::Ctx::default()
    }
}

fn run(app: &mut App, c: &mut bevy_dark_factory::ops::Ctx, op: &str, params: Value) {
    match bevy_dark_factory::ops::dispatch(c, op, &params) {
        Ok(bevy_dark_factory::ops::Applied::Done { .. }) => {}
        Ok(bevy_dark_factory::ops::Applied::Refused(e)) | Err(e) => panic!("{op} was refused: {}", e.0),
    }
    // **The dispatch works on the `Ctx` and the systems read the resource**: put the map the op left
    // back into both, so the next op in the same run sees it.
    let open = c.open.take().or_else(|| app.world().get_resource::<OpenMap>().cloned());
    if let Some(open) = open {
        *app.world_mut().resource_mut::<OpenMap>() = open.clone();
        c.open = Some(open);
    }
}

/// **The note a claim declares its writes on**, sent by the person and then claimed.
fn a_held_note_declaring(app: &mut App, writes: &[&str]) {
    let mut c = ctx(app);
    run(
        app,
        &mut c,
        "note_add",
        json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}),
    );
    run(app, &mut c, "note_send", json!({}));
    run(app, &mut c, "note_claim", json!({"id": "n1", "agent": "omp", "writes": writes}));
    for _ in 0..6 {
        app.update();
    }
}

fn ringed(app: &App) -> Vec<String> {
    let mut ids: Vec<String> = app.world().resource::<DeclaredHold>().ids().to_vec();
    ids.sort();
    ids
}

/// **1-2. With no note held nothing is drawn; a claim declaring `wall@1` puts it in the ring set.**
#[test]
fn a_held_notes_declared_writes_are_ringed() {
    let mut app = editor("ringed");
    assert!(
        ringed(&app).is_empty(),
        "nothing is held on a fresh editor and the ring set names something: {:?}",
        ringed(&app)
    );

    a_held_note_declaring(&mut app, &["p1"]);

    assert_eq!(ringed(&app), vec!["p1".to_owned()], "the claim declared `p1` and it is not ringed");
    // **The chip names the holder**, so a person reading the art knows whose the ring is.
    let chip = app.world().resource::<HolderChip>().words();
    assert!(
        chip.is_some_and(|words| words.contains("omp")),
        "the chip does not name the holder: {chip:?}"
    );
}

/// **3. `note_release` empties the set within a frame; `note_renew` keeps it.**
#[test]
fn a_release_empties_the_ring_and_a_renewal_keeps_it() {
    let mut app = editor("released");
    a_held_note_declaring(&mut app, &["p1"]);
    assert_eq!(ringed(&app), vec!["p1".to_owned()], "the claim rings its declared write");

    let mut c = ctx(&app);
    run(&mut app, &mut c, "note_renew", json!({"id": "n1", "agent": "omp"}));
    app.update();
    assert_eq!(ringed(&app), vec!["p1".to_owned()], "a renewal lost the ring");

    let mut c = ctx(&app);
    run(&mut app, &mut c, "note_release", json!({"id": "n1", "agent": "omp"}));
    app.update();
    assert!(
        ringed(&app).is_empty(),
        "the lease is gone and the ring still stands: {:?}",
        ringed(&app)
    );
    assert!(
        app.world().resource::<HolderChip>().words().is_none(),
        "the chip still names a holder the note no longer has"
    );
}

/// **4. The chip is counted as a union with the compass, not a sum**: `rects.art_share_net` with the
/// holder's chip up is what it was a moment earlier with the same note sent and unclaimed.
///
/// **The note is already standing in both readings**: a sent note draws its own pill at its anchor, and
/// that pill floats too — measured, it moves the share by about 14,000 px², far more than a 24 px chip,
/// so a reading taken before the note existed would blame the chip for the pill.
#[test]
fn the_chip_costs_the_art_a_union_not_a_sum() {
    let mut app = editor("rects");
    bevy_dark_factory::harness::resize_surface(&mut app, 1600, 1000).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..14 {
        app.update();
    }
    // **The note, sent and unclaimed**: no ring, no chip.
    let mut c = ctx(&app);
    run(
        &mut app,
        &mut c,
        "note_add",
        json!({"anchors": [{"subject": {"region": {"rect": [4.0, 4.0, 7.0, 7.0]}}, "role": "change"}], "text": "tidy the wall"}),
    );
    run(&mut app, &mut c, "note_send", json!({}));
    for _ in 0..10 {
        app.update();
    }
    assert!(ringed(&app).is_empty(), "nothing is claimed yet, so nothing is ringed");
    let before = state(&mut app)["rects"]["art_share_net"].clone();

    // **Claimed, with the chip up.**
    let mut c = ctx(&app);
    run(&mut app, &mut c, "note_claim", json!({"id": "n1", "agent": "omp", "writes": ["p1"]}));
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(ringed(&app), vec!["p1".to_owned()], "the chip is up and the claim declared `p1`");
    let after = state(&mut app)["rects"]["art_share_net"].clone();

    assert!(before.is_number() && after.is_number(), "both readings are numbers: {before} {after}");
    assert_eq!(
        after, before,
        "the holder's chip changed the art's net share, so it is counted as a rect of its own rather \
         than a union with the compass it stands inside: before {before}, after {after}"
    );
}

fn state(app: &mut App) -> Value {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get("blueprint/state").cloned() else {
        panic!("`blueprint/state` is not registered");
    };
    app.world_mut()
        .run_system_with(id, Some(json!({})))
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap_or_else(|e| panic!("{e:?}"))
}
