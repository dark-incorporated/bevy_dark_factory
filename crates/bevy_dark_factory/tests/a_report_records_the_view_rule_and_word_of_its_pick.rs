//! **A report records what drew the thing the person pointed at** (HC-12, #779; `docs/design/hot-chrome.md` C7).
//!
//! `Cmd+D`, point at a label a view drew, and the pick carries the view, path, file, line, classes, rules, word and route of the node:
//! the agent that reads the report starts at the edit and not at a search. The gesture is driven the way a person drives it (keys down,
//! pointer moved, button pressed and released), as `a_person_reports_to_the_developers` does. The lines are checked against the files'
//! own text, read here, and a newer text the editor refused never supplies a line.

#[allow(unused_imports)] // the shape every test file starts with; the editor below builds its own fixture.
use crate::fixtures;

use bevy::input::{ButtonInput, InputSystems};
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::keys::MOD_KEYS;
use bevy_dark_factory::report::ReportEdit;
use blueprint_model::feedback::{ChromeOrigin, Subject};
use serde_json::json;

use crate::editor_tree_support::{PROBE_FILE, Probe, call, editor, line_holding};
use crate::index_waits::{SHOWN_WITHIN, pump_until};

const WORDS_FILE: &str = "src/words/reload.yaml";
const SHEET_FILE: &str = "src/style/editor.yaml";

/// A classed column holding a label that draws the RELOAD panel's word.
const PROBE: &str = "version: 1
root:
  widget: column
  id: probe_root
  class: chrome-panel
  children:
    - id: probe_title
      widget: label
      text: !Word reload.title
";

#[derive(Default)]
struct Frame {
    keys: Vec<KeyCode>,
    pointer: Option<Vec2>,
    mouse: Option<bool>,
}

#[derive(Resource, Default)]
struct Script {
    next: Option<Frame>,
    held: Vec<KeyCode>,
}

fn drive(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let frame = script.next.take();
    for key in script.held.drain(..) {
        keys.release(key);
    }
    let Some(frame) = frame else { return };
    for key in &frame.keys {
        keys.press(*key);
    }
    script.held = frame.keys;
    if let Ok(mut window) = windows.single_mut() {
        window.set_cursor_position(frame.pointer);
    }
    match frame.mouse {
        Some(true) => mouse.press(MouseButton::Left),
        Some(false) => mouse.release(MouseButton::Left),
        None => {}
    }
}

fn step(app: &mut App, frame: Frame) {
    app.world_mut().resource_mut::<Script>().next = Some(frame);
    app.update();
}

/// An editor with a window the pointer can be moved in, and the probe view mounted.
fn a_reporting_editor(tag: &str) -> Probe {
    let mut probe = editor(tag, Some(PROBE));
    probe.app.init_resource::<Script>();
    probe.app.world_mut().spawn((Window::default(), PrimaryWindow));
    probe.app.add_systems(PreUpdate, drive.after(InputSystems));
    for _ in 0..4 {
        probe.app.update();
    }
    probe
}

/// The label's centre, in surface pixels, as the tree reports its rect.
fn centre_of_the_label(probe: &mut Probe) -> Vec2 {
    let answer = call(&mut probe.app, "editor/tree", json!({"ref": "reload_probe/probe_title", "format": "detailed", "include": "all", "depth": 0}))
        .unwrap_or_else(|e| panic!("{e}"));
    let rect: Vec<f32> = answer["nodes"][0]["rect"].as_array().expect("a rect").iter().filter_map(|v| v.as_f64().map(|n| n as f32)).collect();
    assert!(rect[2] > 0.0 && rect[3] > 0.0, "the label has a size once laid out: {rect:?}");
    Vec2::new(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
}

/// **`Cmd+D`, rest the pointer on `at`, and click**: the one pick a plain click makes.
fn report_on(app: &mut App, at: Vec2) -> Vec<blueprint_model::feedback::Pick> {
    step(app, Frame { keys: vec![MOD_KEYS[0], KeyCode::KeyD], ..default() });
    for _ in 0..2 {
        step(app, Frame { pointer: Some(at), ..default() });
    }
    step(app, Frame { pointer: Some(at), mouse: Some(true), ..default() });
    step(app, Frame { pointer: Some(at), mouse: Some(false), ..default() });
    for _ in 0..3 {
        app.update();
    }
    app.world().resource::<ReportEdit>().picks().to_vec()
}

fn chrome_of(picks: &[blueprint_model::feedback::Pick]) -> ChromeOrigin {
    assert_eq!(picks.len(), 1, "a plain click picks one thing: {picks:?}");
    assert!(matches!(picks[0].subject, Subject::Element(_)), "the label is an element of the interface: {:?}", picks[0].subject);
    picks[0].chrome.clone().unwrap_or_else(|| panic!("the pick of a node a view drew carries what drew it: {:?}", picks[0]))
}

#[test]
fn a_pick_of_a_label_a_view_drew_records_the_view_rule_word_and_route() {
    let mut probe = a_reporting_editor("report_chrome_records");
    let at = centre_of_the_label(&mut probe);
    let chrome = chrome_of(&report_on(&mut probe.app, at));
    let line = line_holding(PROBE, "id: probe_title");

    assert_eq!(chrome.view, "reload_probe", "{chrome:?}");
    assert_eq!(chrome.path, "root.children[0]", "{chrome:?}");
    assert_eq!(chrome.file, PROBE_FILE, "{chrome:?}");
    assert_eq!(chrome.line, Some(line), "the line the node is written on: {chrome:?}");
    assert_eq!(chrome.route, format!("{PROBE_FILE}:{line}, about 1 s in development mode"), "{chrome:?}");
    assert_eq!(chrome.classes, vec!["chrome-panel".to_owned()], "the classes of the nearest classed node, here the column the label sits in: {chrome:?}");

    let sheet = std::fs::read_to_string(probe.checkout.join(CRATE_DIR).join(SHEET_FILE)).expect("the style sheet in the checkout");
    let rule = chrome.rules.iter().find(|r| r.selector == ".chrome-panel").unwrap_or_else(|| panic!("the panel's rule: {chrome:?}"));
    assert_eq!(rule.file, SHEET_FILE, "{rule:?}");
    assert_eq!(rule.line, Some(line_holding(&sheet, "\".chrome-panel\":")), "the line the rule was written on: {rule:?}");

    let words = std::fs::read_to_string(probe.checkout.join(CRATE_DIR).join(WORDS_FILE)).expect("the words file in the checkout");
    let word = chrome.word.clone().unwrap_or_else(|| panic!("the word the label draws: {chrome:?}"));
    assert_eq!((word.key.as_str(), word.file.as_str(), word.line), ("reload.title", WORDS_FILE, line_holding(&words, "title:")), "{word:?}");

    assert_eq!(chrome.live_sha, sha256_hex(PROBE.as_bytes()), "the pick names the text the line was read from");
    let files = probe.app.world().resource::<bevy_dark_factory::chrome_files::ChromeFiles>();
    assert_eq!(chrome.revision, files.revision(PROBE_FILE), "and its revision");
}

#[test]
fn a_newer_text_the_editor_refused_never_supplies_the_line() {
    let mut probe = a_reporting_editor("report_chrome_refused");
    let at = centre_of_the_label(&mut probe);
    // A text that reads but fails the editor's own check (a literal is not a word), three lines longer: every line would move.
    let refused = format!("# one\n# two\n# three\n{}", PROBE.replace("text: !Word reload.title", "text: !Glyph \"Hello\""));
    std::fs::write(probe.probe_path(), &refused).expect("a saved view");
    let judged = pump_until(&mut probe.app, SHOWN_WITHIN, |app| {
        app.world().resource::<ChromeVerdicts>().latest(PROBE_FILE).is_some_and(|v| matches!(v.outcome, ChromeOutcome::Refused { .. }))
    });
    assert!(judged.is_some(), "the saved view was never judged");

    let chrome = chrome_of(&report_on(&mut probe.app, at));
    assert_eq!(chrome.line, Some(line_holding(PROBE, "id: probe_title")), "the line is the one of the text in use, not of the refused one: {chrome:?}");
    assert_eq!(chrome.live_sha, sha256_hex(PROBE.as_bytes()), "{chrome:?}");
    assert_eq!(chrome.word.as_ref().map(|w| w.key.as_str()), Some("reload.title"), "the word is the label in use draws: {chrome:?}");
}

#[test]
fn a_pick_of_a_node_no_view_drew_carries_no_chrome() {
    let mut probe = a_reporting_editor("report_chrome_hand_built");
    // Near the bottom-right of the window (a `Window::default()` is 1280 x 720): the editor's own hand-built chrome or the map, never the probe's label.
    let picks = report_on(&mut probe.app, Vec2::new(1200.0, 700.0));
    assert_eq!(picks.len(), 1, "{picks:?}");
    assert_eq!(picks[0].chrome, None, "no view drew it, so the pick has no chrome key: {:?}", picks[0]);
}
