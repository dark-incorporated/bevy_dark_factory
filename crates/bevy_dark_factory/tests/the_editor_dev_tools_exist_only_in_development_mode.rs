//! **The editor's development tools exist only in development mode** (HC-06, #773; `docs/design/hot-chrome.md` C1, C7).
//!
//! The chord that opens the editor development agent, the style inspector (its chord, its overlay and its command), the relaunch
//! command and the `editor_source` row of Settings are what an agent that changes the editor uses on the running editor. A release has
//! none of them: the same editor built twice, once without `DevModePlugin` and once with it, is asked the same questions of every place
//! that would show one, and they are answered by what a person or an agent would meet.

use crate::fixtures;
use crate::settle_support;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::window::PrimaryWindow;
use bevy_dark_factory::dev_mode::DevModePlugin;
use bevy_dark_factory::keymap_screen::OpenKeymap;
use bevy_dark_factory::settings_screen::{EditorSourceRow, OpenSettings};
use bevy_dark_factory::style_inspect::StyleInspector;
use bevy_dark_factory::terminal::Terminal;
use bevy_gooey::CommandList;
use serde_json::{Value, json};

/// The style inspector's command id, and the editor development agent's chord id.
const INSPECT_ID: &str = "view.inspect_style";
const AGENT_ID: &str = "agent.editor_dev";
/// The BRP commands only development mode registers.
const DEV_COMMANDS: [&str; 2] = ["editor/inspect", "editor/relaunch"];

fn editor(tag: &str, development: bool) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    if development {
        app.add_plugins(DevModePlugin);
    }
    for _ in 0..8 {
        app.update();
    }
    settle_support::settle(&mut app);
    app
}

/// **A chord as a hand makes it**: every key down together, a frame, every key up, a frame.
fn chord(app: &mut App, keys: &[KeyCode]) {
    let window = app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(app.world()).expect("one primary window");
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for key in keys {
            app.world_mut().write_message(KeyboardInput {
                key_code: *key,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window,
            });
        }
        app.update();
    }
    settle_support::settle(app);
}

/// The platform's primary modifier, which is what these chords are bound to.
fn primary() -> KeyCode {
    if cfg!(target_os = "macos") { KeyCode::SuperLeft } else { KeyCode::ControlLeft }
}

/// Every text on screen that holds `needle`.
fn texts_holding(app: &mut App, needle: &str) -> usize {
    app.world_mut().query::<&Text>().iter(app.world()).filter(|text| text.0.contains(needle)).count()
}

fn call(app: &mut App, method: &str, params: Value) -> Value {
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// What one editor shows of the development tools, asked in the order a person meets them.
#[derive(Debug)]
struct Survey {
    /// Of `DEV_COMMANDS`, whether the editor registered the command, by the method table and by the debugger's own list.
    methods: [bool; 2],
    listed: [bool; 2],
    /// The View menu's row for the style inspector.
    menu_rows: usize,
    /// Whether `Cmd+Alt+I` brought the inspector up.
    inspector_on_after_its_chord: bool,
    /// How many tabs `Cmd+Alt+D` added to the terminal.
    tabs_after_the_agent_chord: usize,
    /// What `blueprint/run_command` answered for each of the two ids: the `why` of a refusal, or the outcome.
    run_command: [String; 2],
    /// The palette's rows for the inspector and for the agent chord.
    palette_rows: usize,
    /// The keymap screen's rows for the inspector and for the agent chord.
    keymap_rows: [usize; 2],
    /// The Settings screen's `editor_source` row.
    settings_rows: usize,
}

fn survey(tag: &str, development: bool) -> Survey {
    let mut app = editor(tag, development);
    let agent_title = bevy_dark_factory::chords::by_id(AGENT_ID).expect("the agent chord is a fixed chord").title;
    let inspect_title = bevy_dark_factory::commands::by_id(INSPECT_ID).expect("the inspector is a command").title;

    let methods = {
        let table = app.world().resource::<RemoteMethods>();
        DEV_COMMANDS.map(|name| table.get(name).is_some())
    };
    let listed = {
        let commands = app.world().resource::<bevy_debugger_bevy::DebugCommands>();
        DEV_COMMANDS.map(|name| commands.contains(name))
    };
    let menu_rows = texts_holding(&mut app, inspect_title);

    // The palette first: the agent chord below gives the keys to a terminal.
    chord(&mut app, &[primary(), KeyCode::ShiftLeft, KeyCode::KeyP]);
    let palette_rows = app.world().resource::<CommandList>().0.iter().filter(|row| row.id == INSPECT_ID || row.id == AGENT_ID).count();
    chord(&mut app, &[KeyCode::Escape]);

    chord(&mut app, &[primary(), KeyCode::AltLeft, KeyCode::KeyI]);
    let inspector_on_after_its_chord = app.world().get_resource::<StyleInspector>().is_some_and(|inspector| inspector.on);

    let tabs = |app: &App| app.world().resource::<Terminal>().len();
    let before = tabs(&app);
    chord(&mut app, &[primary(), KeyCode::AltLeft, KeyCode::KeyD]);
    let tabs_after_the_agent_chord = tabs(&app) - before;

    let run_command = [INSPECT_ID, AGENT_ID].map(|id| {
        let answer = call(&mut app, "blueprint/run_command", json!({"id": id}));
        match answer["why"].as_str() {
            Some(why) => why.to_owned(),
            None => answer["outcome"].as_str().unwrap_or_default().to_owned(),
        }
    });

    let shown = |app: &mut App| [texts_holding(app, inspect_title), texts_holding(app, agent_title)];
    let before_the_keymap = shown(&mut app);
    app.world_mut().write_message(OpenKeymap);
    settle_support::settle(&mut app);
    let after_the_keymap = shown(&mut app);
    let keymap_rows = [after_the_keymap[0].saturating_sub(before_the_keymap[0]), after_the_keymap[1].saturating_sub(before_the_keymap[1])];

    app.world_mut().write_message(OpenSettings);
    settle_support::settle(&mut app);
    let settings_rows = app.world_mut().query_filtered::<(), With<EditorSourceRow>>().iter(app.world()).count();

    Survey {
        methods,
        listed,
        menu_rows,
        inspector_on_after_its_chord,
        tabs_after_the_agent_chord,
        run_command,
        palette_rows,
        keymap_rows,
        settings_rows,
    }
}

/// **A release has none of the development tools, and development mode has all of them.**
#[test]
fn the_editor_dev_tools_exist_only_in_development_mode() {
    let release = survey("dev_tools_release", false);
    assert_eq!(release.methods, [false, false], "a release registers no `editor/*` command: {release:?}");
    assert_eq!(release.listed, [false, false], "and the debugger lists none: {release:?}");
    assert_eq!(release.menu_rows, 0, "the View menu has no row for the style inspector: {release:?}");
    assert!(!release.inspector_on_after_its_chord, "Cmd+Alt+I brings no inspector up: {release:?}");
    assert_eq!(release.tabs_after_the_agent_chord, 0, "Cmd+Alt+D opens no editor development agent: {release:?}");
    for (id, answered) in [INSPECT_ID, AGENT_ID].iter().zip(&release.run_command) {
        assert!(answered.contains("is not a control id"), "`{id}` is unknown to a release's agent door, which said `{answered}`: {release:?}");
    }
    assert_eq!(release.palette_rows, 0, "the palette lists neither: {release:?}");
    assert_eq!(release.keymap_rows, [0, 0], "the keymap screen lists neither: {release:?}");
    assert_eq!(release.settings_rows, 0, "Settings has no `editor_source` row: {release:?}");

    let development = survey("dev_tools_development", true);
    assert_eq!(development.methods, [true, true], "development mode registers both `editor/*` commands: {development:?}");
    assert_eq!(development.listed, [true, true], "and the debugger lists them: {development:?}");
    assert_eq!(development.menu_rows, 1, "the View menu has its row for the style inspector: {development:?}");
    assert!(development.inspector_on_after_its_chord, "Cmd+Alt+I brings the inspector up: {development:?}");
    assert_eq!(development.tabs_after_the_agent_chord, 1, "Cmd+Alt+D opens the editor development agent's tab: {development:?}");
    for (id, answered) in [INSPECT_ID, AGENT_ID].iter().zip(&development.run_command) {
        assert!(!answered.contains("is not a control id"), "`{id}` is known to the agent door, which said `{answered}`: {development:?}");
    }
    assert_eq!(development.palette_rows, 1, "the palette lists the style inspector: {development:?}");
    assert!(development.keymap_rows.iter().all(|rows| *rows >= 1), "the keymap screen lists both: {development:?}");
    assert_eq!(development.settings_rows, 1, "Settings has its `editor_source` row: {development:?}");
}
