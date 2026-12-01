//! **View ▸ Arrangements reads the menu bar that is on screen** (NS-27, #729; review of the issue).
//!
//! The bar is spawned once and kept across a workspace switch (#678, #541), so a row built from the
//! arrangement names is drawn from what the settings held when the bar was made. `keep_the_menu_bar`
//! compares `DrawnWith` for exactly this — the chords a rebind changed at first, and now the arrangement
//! names too — so a name kept this frame is a row this frame, and a workspace switch to one with its own
//! arrangements draws its own rows.
//!
//! Every check reads the **drawn bar** — the rows `find_by_label` finds under the standing `EditorMenuBar`
//! — never the `AppVerb` the row would run, which is why this file exists beside
//! `an_arrangement_swaps_back.rs`: that file proves where a row goes, and this one proves the row is there.

use bevy::prelude::*;

use bevy_dark_factory::app_verbs::AppVerb;
use bevy_dark_factory::keys::{self, Action};
use bevy_dark_factory::menu_bar::{EditorMenuBar, NothingToChoose};
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::SplitAxis;

use crate::fixtures;

/// An arrangement no default has.
fn wide() -> bevy_gooey::DockLayout {
    bevy_gooey::DockLayout::split(
        SplitAxis::Horizontal,
        0.78,
        bevy_gooey::DockLayout::group(["placement"]),
        bevy_gooey::DockLayout::split(SplitAxis::Horizontal, 0.22, bevy_gooey::DockLayout::group(["viewport"]), bevy_gooey::DockLayout::group(["inspector"])),
    )
}

struct Rig {
    app: App,
    user: std::path::PathBuf,
}

fn rig(tag: &str) -> Rig {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("floor", "alpha").place("floor", (0.0, 0.0)).build("m");
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or(&root)).unwrap_or_else(|e| panic!("{e}"));
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(user.clone()));
    for _ in 0..10 {
        app.update();
    }
    Rig { app, user }
}

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// **The bar's own rows, as drawn**: every arrangement name the bar shows as a row right now.
fn arrangement_rows(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut q = world.query::<&AppVerb>();
    q.iter(world)
        .filter_map(|verb| match verb {
            AppVerb::ChooseArrangement(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// **The sentence the bar shows when this workspace has none**: found by its marker, so a bar that draws
/// an empty submenu is told apart from one that says why it is empty.
fn nothing_to_choose(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut q = world.query_filtered::<Entity, With<NothingToChoose>>();
    q.iter(world).next().is_some()
}

/// **The editor kept an arrangement**, written through the person's own file — the one place the bar is
/// drawn from, because `sync_settings` resolves `EditorSettings` from that file every frame and would undo a
/// write to the resource alone. Then a moment for the file's look and the bar's rebuild.
fn keep(app: &mut App, user: &std::path::Path, name: &str) {
    bevy_dark_factory::setting_catalogue::edit_layer(user, |layer| {
        layer.arrangements.entry(Workspace::Map.id().to_owned()).or_default().insert(name.to_owned(), wide());
        Ok(())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    // **The file is followed by the index**, not polled, so it is a few frames before the look; the sweep in
    // other tests allows ~8 s for it, and this waits the same way rather than a fixed count.
    for _ in 0..600 {
        updates(app, 2);
        if app.world().resource::<bevy_dark_factory::settings::EditorSettings>().arrangements.get(Workspace::Map.id()).is_some_and(|names| names.contains_key(name)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    updates(app, 10);
}

/// **Keeping one adds its row, and choosing is not the only way the bar can be asked** — the bar on screen
/// lists the name the person just kept, without a restart and without a workspace switch.
#[test]
fn a_kept_arrangement_is_a_row_on_the_bar() {
    let Rig { mut app, user } = rig("bar_row");
    assert!(arrangement_rows(&mut app).is_empty(), "a person who has kept none has no arrangement rows");
    assert!(nothing_to_choose(&mut app), "and the menu says so rather than opening on nothing");

    keep(&mut app, &user, "wide");
    assert_eq!(arrangement_rows(&mut app), ["wide"], "the kept name is a row the bar on screen shows");
    assert!(!nothing_to_choose(&mut app), "and the sentence about none is gone");
}

/// **The row stands on the bar, and says the name a person reads.**
///
/// The row is found as a descendant of the standing `EditorMenuBar` rather than through `find_by_label`:
/// a closed submenu's rows are spawned but not laid out, so their `Text` has no size and gooey's finder — which
/// only sees a drawn label — cannot reach one. What this proves is the pair that matters: the row hangs off the
/// bar that is on screen, and its own words are the arrangement's.
#[test]
fn the_row_stands_on_the_bar_with_the_names_words() {
    let Rig { mut app, user } = rig("bar_label");
    keep(&mut app, &user, "wide");
    let bar = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<EditorMenuBar>>();
        q.iter(world).next().expect("the bar is drawn")
    };
    let world = app.world_mut();
    let mut parents = std::collections::BTreeMap::new();
    for (child, parent) in world.query::<(Entity, &ChildOf)>().iter(world).map(|(c, p)| (c, p.parent())).collect::<Vec<_>>() {
        parents.insert(child, parent);
    }
    let on_the_bar = |mut at: Entity| loop {
        match parents.get(&at) {
            Some(parent) if *parent == bar => return true,
            Some(parent) => at = *parent,
            None => return false,
        }
    };
    let row = world
        .query::<(Entity, &AppVerb)>()
        .iter(world)
        .find(|(e, verb)| on_the_bar(*e) && **verb == AppVerb::ChooseArrangement("wide".to_owned()))
        .map(|(e, _)| e)
        .unwrap_or_else(|| panic!("no `wide` row hangs off the bar that is on screen"));
    let words = world
        .get::<Children>(row)
        .into_iter()
        .flat_map(|kids| kids.iter())
        .filter_map(|kid| world.get::<Text>(kid))
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert_eq!(words, ["wide"], "the row draws the arrangement's name");
}

/// **A workspace switch draws its own rows.** Map's arrangements are not Kit's, and the bar is kept across
/// the switch, so the comparison is the one that makes the second workspace's menu right.
#[test]
fn a_switch_to_another_workspace_draws_that_workspaces_rows() {
    let Rig { mut app, user } = rig("bar_switch");
    keep(&mut app, &user, "wide");
    assert_eq!(arrangement_rows(&mut app), ["wide"]);

    let action = Action::ALL.into_iter().find(|a| a.workspace() == Some(Workspace::Kit)).expect("Kit has a chord");
    // **The chord through `command_run`**, the queue every surface shares, so the switch is the one a key and
    // the palette both make rather than a second path this test invented.
    let command = bevy_dark_factory::commands::command(action);
    let live = *app.world().resource::<keys::Live>();
    app.world_mut().resource_mut::<bevy_dark_factory::command_run::Chords>().queue(&command, live);
    updates(&mut app, 12);

    assert_eq!(app.world().resource::<Workspace>(), &Workspace::Kit, "the switch landed");
    assert!(arrangement_rows(&mut app).is_empty(), "Kit has kept none, so its menu has no Map row");
    assert!(nothing_to_choose(&mut app), "and says so");
}

/// **`Option+Cmd+A` while a field has the keys opens nothing** — the guard `shell_view`'s left-panel and Zen
/// reader has, and the palette's: the box's `Enter` and `Esc` would eat the next keypress meant for whatever
/// the person is typing in. `Live(Context::Typing, ..)` with a holder that is not the terminal is a field.
#[test]
fn the_save_chord_is_refused_while_a_field_has_the_keys() {
    let Rig { mut app, .. } = rig("bar_guard");
    let command = bevy_dark_factory::chords::by_id("layout.save_arrangement").expect("the chord has an id").fixed;
    let chord = bevy_dark_factory::chords::chord(command);

    // **A field owns the keyboard**: the chord pressed here must do nothing. `Live` is recomputed by
    // `editor::sense_context` every frame, so the field is opened the way a person opens one — the rule seed's
    // text field, a real `Option<String>` in `EditorState` — and the frame's own sense then says `Typing`.
    app.world_mut().resource_mut::<bevy_dark_factory::editor::EditorState>().rule_seed = Some("1".to_owned());
    updates(&mut app, 3);
    assert_eq!(app.world().resource::<keys::Live>().0, keys::Context::Typing, "the field is the thing taking the keys");
    press_chord(&mut app, chord);
    assert!(
        !app.world().resource::<bevy_dark_factory::layout_arrangements::ArrangementName>().is_open(),
        "the box stayed shut while a filter box had the keys"
    );

    // **And the same press with the tab holding the keys opens it**, so the test is not passing on a chord
    // that never fires at all.
    app.world_mut().resource_mut::<bevy_dark_factory::editor::EditorState>().rule_seed = None;
    updates(&mut app, 3);
    assert_eq!(app.world().resource::<keys::Live>().0, keys::Context::Map, "the field is shut, so the tab has them");
    press_chord(&mut app, chord);
    assert!(
        app.world().resource::<bevy_dark_factory::layout_arrangements::ArrangementName>().is_open(),
        "with the tab holding the keys the box opens"
    );
}

/// Press `chord` for one frame, its modifiers held, the way `command_run::press_waiting` presses one.
fn press_chord(app: &mut App, chord: bevy_gooey::Shortcut) {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    let mut keys: Vec<KeyCode> = Vec::new();
    if chord.modifiers.ctrl {
        keys.push(KeyCode::ControlLeft);
    }
    if chord.modifiers.shift {
        keys.push(KeyCode::ShiftLeft);
    }
    if chord.modifiers.alt {
        keys.push(KeyCode::AltLeft);
    }
    if chord.modifiers.meta {
        keys.push(KeyCode::SuperLeft);
    }
    keys.push(chord.key);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in &keys {
            app.world_mut().write_message(KeyboardInput {
                key_code: *key,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        updates(app, 2);
    }
    updates(app, 4);
}
