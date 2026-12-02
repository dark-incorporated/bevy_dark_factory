//! **In Look the workspace is named, with its chord** (UX-28, #749).
//!
//! Look folds the chrome bar and the workspace strip and despawns the activity bar, while `Cmd`/`Ctrl`+`1`…`0` still
//! switch the workspace. Four of the ten change the centre with no word on screen about where the person arrived, so
//! the mode that removes chrome says what it removed: one `Floats` mark in the viewport's bottom-left, carrying the
//! workspace's icon, its title and its chord.
//!
//! Every vendor that documents a chrome-free mode keeps the mode legible — Godot's workspace buttons stay while the
//! docks fold, Unreal draws the active tool in the viewport's corner, Houdini marks every mode — and Figma's shell
//! that only revealed itself on hover was dropped as unstable, which is why this mark is a press and never a hover.
//!
//! What these tests read is what a person sees: the mark's own words and laid-out box, and the state of the shell it
//! stands in. The audit that holds every overlay to the marker (`every_overlay_over_the_viewport_carries_floats`) and
//! the target audit (`every_target_is_big_enough_or_spaced`) run over the same node, so the mark is proved to be
//! counted against the art and to be no control rather than merely to exist.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use bevy_dark_factory::chrome::{Floats, Frame};
use bevy_dark_factory::keys::{self, Action};
use bevy_dark_factory::shell_view::{ShellView, WorkspaceMark};
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

/// The window the mark is measured at: the issue's own size, in logical px at scale 1.0.
const WINDOW: (u32, u32) = (1600, 1000);

/// The mark's height, logical px: the floor a target has, and the height the issue names.
const MARK_H: f32 = 24.0;

/// The smallest window, where the compass stands in the same corner.
const SMALL: (u32, u32) = (1024, 640);

/// A layout's rounding, logical px.
const SLACK_PX: f32 = 0.5;

fn editor(tag: &str, window: (u32, u32)) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).sized_descriptor("fence", "alpha", 2.064, 0.12).build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    bevy_dark_factory::harness::resize_surface(&mut app, window.0, window.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app
}

/// Frames for a fold, a workspace door and the layout they make to land.
fn settle(app: &mut App) {
    for _ in 0..12 {
        app.update();
    }
}

/// **A chord of this crate, pressed and let go**, the way a hand makes it: the modifiers first, then the key.
fn chord(app: &mut App, keys_down: &[KeyCode]) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in keys_down {
            app.world_mut().write_message(KeyboardInput {
                key_code: *key,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        for _ in 0..4 {
            app.update();
        }
    }
    settle(app);
}

/// **The workspace's own chord**, from the census: `Cmd`/`Ctrl`+`2` for the Map.
fn workspace_chord(app: &mut App, workspace: Workspace) {
    let action = Action::ALL
        .into_iter()
        .find(|action| action.workspace() == Some(workspace))
        .unwrap_or_else(|| panic!("{} has a chord in the census", workspace.title()));
    let binding = keys::binding(action);
    let mut down: Vec<KeyCode> = Vec::new();
    if binding.needs_mod {
        down.push(keys::MOD_KEYS[0]);
    }
    if binding.needs_shift == Some(true) {
        down.push(KeyCode::ShiftLeft);
    }
    if binding.needs_alt {
        down.push(keys::ALT_KEYS[0]);
    }
    down.push(binding.key);
    chord(app, &down);
}

/// **The mark's entity** — exactly one, or the failure names how many there were.
fn mark(app: &mut App) -> Entity {
    let world = app.world_mut();
    let found: Vec<Entity> = world.query_filtered::<Entity, With<WorkspaceMark>>().iter(world).collect();
    assert_eq!(found.len(), 1, "one workspace mark, and there are {found:?}");
    found[0]
}

/// **The words the mark draws**, in child order: its title, then its chord.
fn words(app: &App, at: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut queue = std::collections::VecDeque::from([at]);
    while let Some(node) = queue.pop_front() {
        if let Some(text) = app.world().get::<Text>(node)
            && !text.0.trim().is_empty()
        {
            out.push(text.0.clone());
        }
        if let Some(kids) = app.world().get::<Children>(node) {
            queue.extend(kids.iter());
        }
    }
    out
}

/// A node's laid-out box in logical px: its top-left corner and its size.
fn box_of(app: &App, entity: Entity) -> (Vec2, Vec2) {
    let node = app.world().get::<ComputedNode>(entity).unwrap_or_else(|| panic!("{entity:?} is a laid-out node"));
    let at = app.world().get::<UiGlobalTransform>(entity).unwrap_or_else(|| panic!("{entity:?} is placed")).translation * node.inverse_scale_factor();
    let size = node.size() * node.inverse_scale_factor();
    (at - size / 2.0, size)
}

fn viewport(app: &App) -> (Vec2, Vec2) {
    box_of(app, app.world().resource::<Frame>().viewport)
}

/// **The mark says `Map` and `Cmd+2`, it is 24 px tall, it is counted against the art, and it is no control.**
#[test]
fn look_names_the_workspace_and_its_chord() {
    let mut app = editor("mark_names", WINDOW);
    app.world_mut().resource_mut::<ShellView>().zen = true;
    settle(&mut app);

    let at = mark(&mut app);
    let drawn = words(&app, at);
    let title = Workspace::Map.title().to_owned();
    let spelled = keys::chord(Action::WorkspaceMap);
    assert!(drawn.contains(&title), "the mark names the workspace: it draws {drawn:?} and the workspace is {title:?}");
    assert!(drawn.contains(&spelled), "and spells its chord {spelled:?}: it draws {drawn:?}");

    let (min, size) = box_of(&app, at);
    assert!((size.y - MARK_H).abs() < SLACK_PX, "the mark is {MARK_H} px tall: it lays out {size:?}");
    assert!(size.x >= MARK_H, "and no narrower than a target's floor: {size:?}");
    assert!(
        app.world().get::<Floats>(at).is_some(),
        "the mark is drawn over the art, so `rects.art_share_net` subtracts it (`chrome::Floats`)"
    );
    assert!(
        app.world().get::<bevy::input_focus::tab_navigation::TabIndex>(at).is_none(),
        "the mark is not a control: it takes no tab stop"
    );

    // **Inside the viewport it marks**, a pad in from the corner.
    let (vmin, vsize) = viewport(&app);
    assert!(
        min.x >= vmin.x - SLACK_PX && min.y >= vmin.y - SLACK_PX && min.x + size.x <= vmin.x + vsize.x + SLACK_PX && min.y + size.y <= vmin.y + vsize.y + SLACK_PX,
        "the mark at {min:?}..{size:?} stands inside the viewport {vmin:?}..{vsize:?}"
    );
    assert!(size.x > 0.0 && size.y > 0.0, "the mark lays out to {size:?}");
}

/// **The chord still switches the workspace in Look, and the mark says where the person landed.**
#[test]
fn another_workspace_changes_the_words_and_keeps_look() {
    let mut app = editor("mark_switches", WINDOW);
    app.world_mut().resource_mut::<ShellView>().zen = true;
    settle(&mut app);
    let at = mark(&mut app);
    assert!(words(&app, at).contains(&Workspace::Map.title().to_owned()), "it starts on the Map: {:?}", words(&app, at));

    workspace_chord(&mut app, Workspace::Kit);

    assert_eq!(*app.world().resource::<Workspace>(), Workspace::Kit, "the chord arrived at the Kit");
    assert!(app.world().resource::<ShellView>().zen, "and Look is still the scope");
    // **One mark** (`mark` fails on any other count): a door may rebuild the frame and its mark with it, so the entity is not the contract.
    let after = mark(&mut app);
    let drawn = words(&app, after);
    assert!(drawn.contains(&Workspace::Kit.title().to_owned()), "the mark follows the workspace: it draws {drawn:?}");
    assert!(drawn.contains(&keys::chord(Action::WorkspaceKit)), "with the Kit's chord: it draws {drawn:?}");
    assert!(!drawn.contains(&Workspace::Map.title().to_owned()), "and no longer says the Map: {drawn:?}");
}

/// **In Work and in the bands scope there is no mark** — it belongs to the scope that removed the names, and to it
/// alone (`shell_view.rs`, "the one statement").
#[test]
fn no_mark_in_work_or_the_bands_scope() {
    let mut app = editor("mark_scopes", WINDOW);
    let count = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<WorkspaceMark>>();
        q.iter(world).count()
    };
    assert_eq!(count(&mut app), 0, "Work names the workspace in the chrome bar and the strip, so the mark is not drawn");

    app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle(&mut app);
    assert_eq!(count(&mut app), 0, "the bands scope keeps the workspace strip, so the mark is not drawn");

    app.world_mut().resource_mut::<ShellView>().zen = true;
    settle(&mut app);
    assert_eq!(count(&mut app), 1, "Look is the scope that needs it");

    app.world_mut().resource_mut::<ShellView>().zen = false;
    settle(&mut app);
    assert_eq!(count(&mut app), 0, "and the mark goes when Look does");
}

/// **At the smallest window the mark clears the compass** (84 × 84 px) instead of covering it.
#[test]
fn the_mark_dodges_the_compass_at_the_smallest_window() {
    let mut app = editor("mark_dodges", SMALL);
    app.world_mut().resource_mut::<ShellView>().zen = true;
    settle(&mut app);

    let at = mark(&mut app);
    let (min, size) = box_of(&app, at);
    let (_, vbox) = viewport(&app);
    // **The compass's own square, from its constant**: inset a pad from the viewport's bottom-left.
    let inset = bevy_dark_factory::chrome::space(bevy_dark_factory::chrome::STEP_PAD);
    let compass_top = vbox.y - inset - bevy_dark_factory::compass::SIZE;
    assert!(
        min.y + size.y <= compass_top + SLACK_PX,
        "the mark spans {min:?}..{size:?} and the compass's square begins at y {compass_top}, so the mark must stand above it"
    );
}
