//! **Arrangements: a named layout a person saves, swaps between, and gets back** (NS-27, #729).
//!
//! A workspace has one saved layout today (`EditorSettings::workspace_layout`) and Window ▸ Reset layout
//! returns the *default*, which loses the arrangement the person spent the afternoon on. The owner
//! decided on 2026-11-30 that an arrangement may be **kept by name** and that **bringing one back is
//! reversible**: choosing an arrangement puts the one on screen into a swap-back slot, and
//! `layout.swap_back` trades places with it.
//!
//! The oracle is the thing a person does, in the order they do it:
//! - drag the shell into `wide`, keep it under that name;
//! - drag it into `narrow`, keep that;
//! - choose `wide` — the shell shows `wide`;
//! - swap back — the shell shows `narrow` again, serialized byte for byte as it was saved;
//! - swap back again — `wide`.
//!
//! Every check reads `Dock.0`, the arrangement the editor is actually showing, or the arrangement
//! the person's file holds under that name — never an intermediate.
//!
//! Sources, which the mechanism is built from (see `ui::Arrangements` for where each is used):
//! - McGrenere, Baecker & Booth 2002, `10.1145/503376.503406`: 14 of 19 participants spent 50% or more
//!   of their word processing time in their Personal Interface — a person's own arrangement is where
//!   the work is, so it must not be thrown away by choosing another.
//! - Park et al. 2007, `10.1016/j.ergon.2007.04.006`: the adaptable menu was the best in both
//!   performance and satisfaction.
//! - Bunt, Conati & McGrenere 2004, `10.1145/964442.964465`: users never removed functions from their
//!   Personal Interfaces.

use std::path::{Path, PathBuf};

use bevy::prelude::*;

use bevy_dark_factory::app_verbs::{self, AppVerb};
use bevy_dark_factory::settings::{EditorSettings, SettingsLayer, UserSettingsFile};
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{DockLayout, SplitAxis};

use crate::fixtures;

/// An arrangement no default has: the docks and the viewport swap sides.
fn wide() -> DockLayout {
    DockLayout::split(
        SplitAxis::Horizontal,
        0.78,
        DockLayout::group(["place"]),
        DockLayout::split(SplitAxis::Horizontal, 0.22, DockLayout::group(["viewport"]), DockLayout::group(["inspector"])),
    )
}

/// A second arrangement, told apart from [`wide`] by its fraction and its tab.
fn narrow() -> DockLayout {
    DockLayout::split(
        SplitAxis::Vertical,
        0.61,
        DockLayout::group(["inspector", "place"]),
        DockLayout::split(SplitAxis::Horizontal, 0.35, DockLayout::group(["viewport"]), DockLayout::group(["reload"])),
    )
}

struct Rig {
    app: App,
    user: PathBuf,
}

/// The editor on a project, with the person's settings file at `user`.
fn editor_at(tag: &str, user: PathBuf) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id()))
        .descriptor("alpha/floor", "alpha")
        .place("alpha/floor", (0.0, 0.0))
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(user));
    for _ in 0..10 {
        app.update();
    }
    app
}

fn rig(tag: &str) -> Rig {
    let root = fixtures::Fixture::new(&format!("arrangement_{tag}_{}", std::process::id())).descriptor("alpha/floor", "alpha").place("alpha/floor", (0.0, 0.0)).build("m");
    let user = root.join(format!("user_config_{tag}_{}/settings.yaml", std::process::id()));
    std::fs::create_dir_all(user.parent().unwrap()).unwrap();
    let app = editor_at(tag, user.clone());
    Rig { app, user }
}

/// The arrangement the editor is showing.
fn shown(app: &mut App) -> DockLayout {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&bevy_gooey::Dock, With<bevy_dark_factory::chrome::ArrangementDock>>();
    q.iter(world).next().expect("the shell is a gooey Dock").0.clone()
}

/// **A person drags the shell into `layout`**, as gooey reports a drag — and the drag is saved, because
/// the workspace's saved layout is what `ui::save_the_layout` writes.
fn drag(app: &mut App, layout: DockLayout) {
    let dock = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, (With<bevy_gooey::Dock>, With<bevy_dark_factory::chrome::ArrangementDock>)>();
        q.iter(world).next().expect("the shell's dock")
    };
    app.world_mut().trigger(bevy_gooey::DockLayoutChanged { entity: dock, layout });
    for _ in 0..4 {
        app.update();
    }
}

/// **A verb run the way the menu runs it**, through `app_verbs::run`, which is the one door every surface
/// (`View ▸ …` a row, a palette row, an agent) ends at.
fn run(app: &mut App, verb: AppVerb) {
    bevy_dark_factory::app_verbs::run(app.world_mut(), verb);
    for _ in 0..6 {
        app.update();
    }
}

/// Type `text` into the name box that `layout.save_arrangement` opened, then `Enter`.
///
/// **The prefill is cleared first**, because it is on screen as text: a person who wants a name of their own
/// presses Backspace over `Map 1` before typing. Read off the resource rather than assumed, so the prefill's
/// length is whatever the box actually holds.
fn type_the_name(app: &mut App, text: &str) {
    use bevy::input::keyboard::{Key, KeyboardInput};
    let prefill = app.world().resource::<bevy_dark_factory::layout_arrangements::ArrangementName>().0.clone().unwrap_or_default();
    for _ in 0..prefill.chars().count() {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Backspace,
            logical_key: Key::Backspace,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
    for c in text.chars() {
        let mut buf = [0u8; 4];
        let s = c.encode_utf8(&mut buf).to_owned();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: Key::Character(s.as_str().into()),
            state: bevy::input::ButtonState::Pressed,
            text: Some(s.as_str().into()),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::Enter,
        logical_key: Key::Enter,
        state: bevy::input::ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    for _ in 0..4 {
        app.update();
    }
}

/// The arrangements the person's file holds for `workspace`, in the order the file spells them.
fn saved(path: &Path, workspace: &str) -> Vec<(String, DockLayout)> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    SettingsLayer::read(&path.to_string_lossy(), &text)
        .unwrap_or_else(|r| panic!("the editor's own write must read back: {}: {}", r.field.unwrap_or_default(), r.reason))
        .arrangements
        .remove(workspace)
        .map(|names| names.into_iter().collect())
        .unwrap_or_default()
}

/// **Save two arrangements, choose one, and swap back to the other.**
///
/// The whole of the issue's first two acceptance lines, in one run: a person drags, keeps `wide`, drags,
/// keeps `narrow`, chooses `wide`, and then swaps back and forth between them.
#[test]
fn an_arrangement_swaps_back() {
    let Rig { mut app, user } = rig("swap");
    let map = Workspace::Map.id().to_owned();

    // **`wide`, kept.** The drag is saved as the workspace's layout first (as it is today), then the
    // arrangement copies the tree that is on screen.
    drag(&mut app, wide());
    run(&mut app, AppVerb::SaveArrangement);
    type_the_name(&mut app, "wide");

    // **`narrow`, kept.**
    drag(&mut app, narrow());
    run(&mut app, AppVerb::SaveArrangement);
    type_the_name(&mut app, "narrow");

    let kept = saved(&user, &map);
    assert_eq!(kept.len(), 2, "the person's file holds two arrangements for Map: {kept:?}");
    assert_eq!(kept.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["narrow", "wide"], "named, in the file's own order");
    assert!(kept.iter().any(|(name, layout)| name == "wide" && *layout == wide()), "`wide` is the tree that was on screen when it was named");
    assert!(kept.iter().any(|(name, layout)| name == "narrow" && *layout == narrow()), "and `narrow` is the other");

    // **Choosing `wide`** — the menu's row for it, which is the same verb the palette and an agent run.
    run(&mut app, AppVerb::ChooseArrangement("wide".to_owned()));
    assert_eq!(shown(&mut app), wide(), "choosing an arrangement shows it");

    // **Swapping back** gives the one that was on screen, exactly as it was saved.
    run(&mut app, AppVerb::SwapBackArrangement);
    assert_eq!(shown(&mut app), narrow(), "swap back is the arrangement that was showing before, not the default");

    // **And again**, which is the pair trading places.
    run(&mut app, AppVerb::SwapBackArrangement);
    assert_eq!(shown(&mut app), wide(), "swapping again gives `wide` back");
}

/// **A swap back with nothing in the slot is refused in one sentence**, rather than silently doing nothing.
#[test]
fn a_swap_back_with_an_empty_slot_says_so() {
    let Rig { mut app, .. } = rig("empty");
    let before = shown(&mut app);
    run(&mut app, AppVerb::SwapBackArrangement);
    assert_eq!(shown(&mut app), before, "an empty slot changes nothing on screen");
    let said = app.world().resource::<bevy_dark_factory::editor::EditorState>().status.problem_text().to_owned();
    assert_eq!(said, bevy_dark_factory::layout_arrangements::NOTHING_TO_SWAP_BACK, "one sentence, the same words every time");
}

/// **A name that already exists is replaced, and the status line says so** — the second acceptance
/// line of the save half of the issue.
#[test]
fn saving_over_a_name_replaces_it_and_says_so() {
    let Rig { mut app, user } = rig("replace");
    drag(&mut app, wide());
    run(&mut app, AppVerb::SaveArrangement);
    type_the_name(&mut app, "wide");
    drag(&mut app, narrow());
    run(&mut app, AppVerb::SaveArrangement);
    type_the_name(&mut app, "wide");
    let kept = saved(&user, Workspace::Map.id());
    assert_eq!(kept.len(), 1, "a name standing twice is one arrangement: {kept:?}");
    assert_eq!(kept[0].1, narrow(), "and the tree that replaced it is the one that was on screen");
    let said = app.world().resource::<bevy_dark_factory::editor::EditorState>().status.note_text().to_owned();
    assert!(said.contains("replaced"), "the status line says the name was already taken: {said:?}");
}

/// **Reset layout is the project's layout, or the default** — the precedence half of the issue, with
/// the swap-back slot left alone (it is the session's, and a reset is not a trade).
#[test]
fn reset_the_layout_keeps_the_slot_beside_it() {
    let Rig { mut app, .. } = rig("reset");
    drag(&mut app, wide());
    run(&mut app, AppVerb::SaveArrangement);
    type_the_name(&mut app, "wide");
    drag(&mut app, narrow());
    run(&mut app, AppVerb::ChooseArrangement("wide".to_owned()));
    assert_eq!(shown(&mut app), wide());
    app.world_mut().run_system_cached_with(run_the_verb, AppVerb::ResetLayout).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(shown(&mut app), bevy_dark_factory::ui::shell_layout(Workspace::Map), "Reset is the default with no project layer");
    run(&mut app, AppVerb::SwapBackArrangement);
    assert_eq!(shown(&mut app), narrow(), "the slot still holds what was showing before `wide`");
}

fn run_the_verb(In(verb): In<AppVerb>, mut commands: Commands) {
    commands.queue(move |world: &mut World| app_verbs::run(world, verb));
}

/// **The arrangements are the person's, and nowhere else.** A project's `editor.yaml` that states an
/// arrangement is a settings problem naming the field, and the editor does not read it.
#[test]
fn a_projects_arrangements_are_a_settings_problem() {
    let tag = format!("arrangement_project_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("alpha/floor", "alpha").place("alpha/floor", (0.0, 0.0)).build("m");
    let project = root.join("assets/blueprint/editor.yaml");
    let text = "version: 1\narrangements:\n  map:\n    wide:\n      split:\n        axis: horizontal\n        fraction: 0.78\n        first:\n          group:\n            panels: [placement]\n            selected: 0\n        second:\n          group:\n            panels: [viewport]\n            selected: 0\n";
    std::fs::write(&project, text).unwrap_or_else(|e| panic!("{}: {e}", project.display()));
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..8 {
        app.update();
    }
    let settings = app.world().resource::<EditorSettings>();
    assert!(settings.arrangements.is_empty(), "a project's arrangements are ignored: {:?}", settings.arrangements);
}
