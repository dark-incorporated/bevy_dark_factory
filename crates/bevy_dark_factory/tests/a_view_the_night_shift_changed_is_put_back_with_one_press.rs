//! **A view the Night Shift changed is a lease, and one press gives it back** (UX-13, #742).
//!
//! The Night Shift can hide a map's own surfaces and cut a section with no oplog line and no status
//! note (`ops_brp::surface_hide`, `ops_brp::section_cut`), and it can run Zen, whose status note Zen
//! then folds. A person finds the terrain missing and nothing says why — the failure Shneiderman and
//! Maes 1997 (`10.1145/267505.267514`, page 13, line 184) name from the other side: *"control means
//! that users must be able to turn over control of tasks to agents but users must never feel out of
//! control"*. Price 2024 (Blender Conference, line 23) is the same fact about a locked object: *"you're
//! not going to know so the software needs to help you uh see that"*. Figma's spotlight (line 20,
//! *"Spotlight lets you share your view of a Figma Design file or prototype … track each movement you
//! make on the canvas, including actions like zooming in or switching between pages"*) is the prior
//! art for a view that says who is driving it.
//!
//! # What is proved here
//!
//! - **The lease records what the agent replaced**, and the cue's own fourth state
//!   (`follow::Cue::ViewChanged`, the one chip's, never a second chip) says so.
//! - **One press puts back only what the person has not changed since**: the agent's terrain comes
//!   back and the person's own hidden wall stays hidden.
//! - **A value the person changed since is never overwritten** — the press leaves it, and the lease
//!   goes with it rather than standing over something no press can put back.
//! - **A hidden-surface lease ends on a workspace change; a section-cut lease ends with the session**
//!   (it survives the workspace change, and `screen::OWNERSHIP` says the store dies with the app).
//! - **Zen run by the agent says who ran it** in its toast.

use std::time::Duration;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::time::TimeUpdateStrategy;
use bevy_gooey::Toast;

use bevy_dark_factory::follow::{Cue, HideViewButton, LookChip, LookChipNode, PutBackButton, THE_AGENT};
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Applied, Ctx, Source};
use bevy_dark_factory::outliner::Eyes;
use bevy_dark_factory::project::{OpenMap, Project};
use bevy_dark_factory::screen::{ownership, Ownership};
use bevy_dark_factory::shell_view::ShellView;
use bevy_dark_factory::view::SectionCut;
use bevy_dark_factory::view_lease::ViewLeases;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

const FRAME: f32 = 1.0 / 60.0;

/// The cut the agent places, metres from the camera: the same number `a_section_cut_shows_the_floor`
/// measures its plane at, so this test's value is a distance the editor has been shown to accept.
const CUT_M: f32 = 31.0;

/// The cut a person moves it to afterwards, metres: a value the agent never wrote.
const THE_PERSONS_CUT_M: f32 = 24.0;

fn frames_of(seconds: f32) -> usize {
    (seconds / FRAME).ceil() as usize + 2
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .side(32.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (8.5, 8.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME)));
    app.insert_resource(bevy_gooey::MotionSettings::default());
    harness::resize_surface(&mut app, 1280, 720).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..12 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: serde_json::Value) -> serde_json::Value {
    let Some(RemoteMethodSystemId::Instant(id)) = app.world().resource::<RemoteMethods>().get(method).cloned()
    else {
        panic!("no method `{method}` is registered");
    };
    app.world_mut()
        .run_system_with(id, Some(params))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// **A person's operation, through the one dispatcher both front ends call**: the outliner's menu and
/// an agent's call are the same write, and `Source` is what says whose.
fn run(app: &mut App, operation: &str, params: serde_json::Value, source: Source) -> String {
    let mut c = Ctx {
        project: Some(app.world().resource::<Project>().clone()),
        open: app.world().get_resource::<OpenMap>().cloned(),
        session: "test".to_owned(),
        source,
        view: Some(ops_view(app)),
        ..Ctx::default()
    };
    let answer = ops::dispatch(&mut c, operation, &params);
    if let Some(open) = c.open.take() {
        *app.world_mut().resource_mut::<OpenMap>() = open;
    }
    if let Some(view) = c.view.take() {
        *app.world_mut().resource_mut::<Eyes>() = view.eyes;
    }
    match answer {
        Ok(Applied::Done { outcome, .. }) => outcome.summary,
        Ok(Applied::Refused(e)) | Err(e) => panic!("{operation} was refused: {}", e.0),
    }
}

/// **The eye as the editor holds it**, the way `outliner::dispatch_sight` carries it into a `Ctx`.
fn ops_view(app: &App) -> bevy_dark_factory::ops_view::View {
    bevy_dark_factory::ops_view::View {
        eyes: app.world().resource::<Eyes>().clone(),
        ..Default::default()
    }
}

/// **The chip's one node and the words it draws**, or `None` at rest.
fn cue(app: &mut App) -> Option<(Entity, String)> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<LookChipNode>>();
    let found: Vec<Entity> = q.iter(world).collect();
    assert!(found.len() <= 1, "the window holds {} Night Shift cues, and there is to be one", found.len());
    let root = found.first().copied()?;
    let kids = app.world().get::<Children>(root).map(|kids| kids.to_vec()).unwrap_or_default();
    let said = kids.into_iter().find_map(|kid| app.world().get::<Text>(kid).map(|text| text.0.clone()));
    Some((root, said.unwrap_or_default()))
}

fn press(app: &mut App, which: fn(&mut App) -> Option<Entity>) {
    let button = which(app).expect("the ViewChanged state carries the control the press needs");
    app.world_mut().trigger(bevy_gooey::Activate { entity: button });
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

fn the_put_back_button(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<PutBackButton>>();
    q.iter(world).next()
}

fn the_hide_button(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<HideViewButton>>();
    q.iter(world).next()
}

fn hidden(app: &App, surface: &str) -> bool {
    app.world().resource::<Eyes>().surface_hidden(surface)
}

fn wall_hidden(app: &App) -> bool {
    app.world().resource::<Eyes>().is_hidden("site/wall@0")
}

fn agent_hides_the_terrain(app: &mut App) {
    let answer = call(app, "blueprint/surface_hide", serde_json::json!({"hide": ["terrain"]}));
    assert_eq!(answer["hidden"], serde_json::json!(["terrain"]), "the terrain is hidden: {answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

fn agent_cuts(app: &mut App, metres: f32) {
    let answer = call(app, "blueprint/section_cut", serde_json::json!({"cut_m": metres}));
    assert_eq!(answer["cut_m"], serde_json::json!(metres), "the plane is placed: {answer}");
    for _ in 0..frames_of(0.2) {
        app.update();
    }
}

/// **The agent hides the terrain, the person hides a wall, and one press shows the terrain and leaves
/// the wall hidden.**
#[test]
fn the_agents_terrain_comes_back_and_the_persons_wall_stays_hidden() {
    let root = room("view_lease_put_back");
    let mut app = editor(&root);
    assert!(!hidden(&app, "terrain"), "the editor opens drawing its surfaces");
    assert_eq!(cue(&mut app), None, "a quiet editor has no cue");

    agent_hides_the_terrain(&mut app);
    assert!(hidden(&app, "terrain"), "the agent's call hid the terrain");

    // **The cue is the one chip's fourth state**, and it names the view and the press.
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::ViewChanged, "the changed view puts the ViewChanged state up");
    let (_, said) = cue(&mut app).expect("the ViewChanged state draws the one cue");
    assert!(said.starts_with(THE_AGENT), "the cue names who changed the view: {said:?}");
    assert!(said.contains("terrain"), "and what it changed: {said:?}");
    assert!(said.ends_with("— Put back"), "and the press that gives it back: {said:?}");

    // **The person hides a wall of their own**: the outliner's own operation, in the person's hands.
    run(&mut app, "placement_set_hidden", serde_json::json!({"id": "site/wall@0", "hidden": true}), Source::Human);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert!(wall_hidden(&app), "the person's own hide stands");

    press(&mut app, the_put_back_button);

    assert!(!hidden(&app, "terrain"), "one press puts the terrain back");
    assert!(wall_hidden(&app), "and never touches the wall the person hid: it was not the agent's");
    assert_eq!(cue(&mut app), None, "with nothing left leased the cue goes");
    assert!(app.world().resource::<ViewLeases>().surfaces().is_empty(), "and the lease is spent");
}

/// **A value the person changed since is never overwritten**, and the lease goes with it rather than
/// standing over something no press can put back.
///
/// The section cut is the value with room for a third number, so it is the one this is measured on: the
/// agent cuts at [`CUT_M`] *and* hides the terrain, the person moves the plane to
/// [`THE_PERSONS_CUT_M`], and the one press gives back the terrain while leaving the person's plane.
#[test]
fn a_value_the_person_changed_since_is_left_alone() {
    let root = room("view_lease_persons_own");
    let mut app = editor(&root);

    agent_hides_the_terrain(&mut app);
    agent_cuts(&mut app, CUT_M);
    assert_eq!(app.world().resource::<SectionCut>().metres(), Some(CUT_M), "the agent cut the section");
    assert_eq!(app.world().resource::<LookChip>().cue, Cue::ViewChanged, "and the cue says so");

    // **The person's own choice of a plane.** The editor has no control of its own for the cut yet, so
    // the test writes the value the way such a control would write it — the one field
    // `blueprint/section_cut` writes.
    app.world_mut().resource_mut::<SectionCut>().set(THE_PERSONS_CUT_M);
    for _ in 0..frames_of(0.2) {
        app.update();
    }
    assert!(
        app.world().resource::<ViewLeases>().cut().is_none(),
        "the plane the person moved is not leased any more, so no press can write over it"
    );
    let (_, said) = cue(&mut app).expect("the terrain is still the agent's to give back");
    assert!(said.contains("terrain") && !said.contains("section cut"), "only the terrain is named now: {said:?}");

    press(&mut app, the_put_back_button);

    assert!(!hidden(&app, "terrain"), "the press gives back the terrain");
    assert_eq!(
        app.world().resource::<SectionCut>().metres(),
        Some(THE_PERSONS_CUT_M),
        "and never overwrites the person's own plane, which is the no-op the lease exists for"
    );
    assert_eq!(cue(&mut app), None, "with nothing left leased the cue goes");
}

/// **The agent cuts a section and the cue says so; a workspace change ends the hidden-surface lease;
/// the section-cut lease ends with the session.**
#[test]
fn a_workspace_change_ends_the_surface_lease_and_not_the_cuts() {
    let root = room("view_lease_workspace");
    let mut app = editor(&root);

    agent_hides_the_terrain(&mut app);
    agent_cuts(&mut app, CUT_M);
    assert_eq!(app.world().resource::<ViewLeases>().surfaces().len(), 1, "the terrain is leased");
    assert!(app.world().resource::<ViewLeases>().cut().is_some(), "and so is the cut");
    let (_, said) = cue(&mut app).expect("the cue names both");
    assert!(said.contains("terrain") && said.contains("section cut"), "both values are named: {said:?}");

    // **A workspace change.** The eye is the workspace's own (`screen::OWNERSHIP`), so the surfaces go
    // with it; the cut is the session's, and its lease with it.
    bevy_dark_factory::screen::cross(app.world_mut(), Workspace::Kit).unwrap_or_else(|e| panic!("the switch: {e}"));
    for _ in 0..frames_of(0.3) {
        app.update();
    }
    assert!(app.world().resource::<ViewLeases>().surfaces().is_empty(), "the hidden-surface lease ended on the workspace change");
    assert!(app.world().resource::<ViewLeases>().cut().is_some(), "the section-cut lease ends with the session, not the workspace");
    let (_, said) = cue(&mut app).expect("the cut is still the person's news");
    assert!(
        said.contains("the section cut") && !said.contains("terrain"),
        "only the cut is named now, after the workspace took the terrain's lease with it: {said:?}"
    );

    // **And the session is the class the store is in**: `Session` survives every door and dies with
    // the application, which is what "ends at the session's end" means for state nobody resets.
    assert_eq!(
        ownership("bevy_dark_factory::view_lease::ViewLeases"),
        Some(Ownership::Session),
        "the lease store is the session's, so a door change does not end the cut's lease"
    );
}

/// **The ViewChanged state can be put away** the way the Refused state can, and a new agent change
/// brings it back: a dismissal of the news, never of the next piece of it.
#[test]
fn hide_puts_the_view_change_away_until_the_next_one() {
    let root = room("view_lease_hide");
    let mut app = editor(&root);

    agent_hides_the_terrain(&mut app);
    assert!(cue(&mut app).is_some(), "the changed view puts the cue up");
    press(&mut app, the_hide_button);
    assert_eq!(cue(&mut app), None, "Hide put the cue away");
    assert!(hidden(&app, "terrain"), "and hid nothing else: the view itself is untouched");

    // **A fresh change is fresh news**, so the cue comes back for it.
    agent_cuts(&mut app, CUT_M);
    let (_, said) = cue(&mut app).expect("a new agent view change brings the cue back");
    assert!(said.contains("the section cut"), "and names the new value: {said:?}");
}

/// **When the agent runs Zen, the toast names the Night Shift.**
#[test]
fn zen_run_by_the_agent_names_the_night_shift_in_its_toast() {
    let root = room("view_lease_zen");
    let mut app = editor(&root);
    assert!(!app.world().resource::<ShellView>().zen, "the editor opens out of Zen mode");

    let answer = call(&mut app, "blueprint/run_command", serde_json::json!({"id": "shell.zen"}));
    assert_eq!(answer["outcome"], serde_json::json!("ran"), "`shell.zen` is reachable by id: {answer}");
    for _ in 0..frames_of(0.4) {
        app.update();
    }
    assert!(app.world().resource::<ShellView>().zen, "the door began Zen mode");

    let said: Vec<String> = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &Toast)>();
        q.iter(world).map(|(_, toast)| toast.text().to_owned()).collect()
    };
    let zen: Vec<&String> = said.iter().filter(|line| line.contains("Zen")).collect();
    assert_eq!(zen.len(), 1, "one toast names Zen, and the editor raised: {said:?}");
    assert!(
        zen[0].contains(THE_AGENT),
        "the agent's Zen toast must say whose the change was, or a folded shell is unexplained: {:?}",
        zen[0]
    );
}
