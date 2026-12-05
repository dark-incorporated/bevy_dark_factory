//! **A `Cmd+D` report reaches the open editor development agent without a typed command** (HC-13, #780; `docs/design/hot-chrome.md` C7).
//!
//! Before this a report reached an agent only when the person typed `/fix capture`. The agent's extension now asks the editor for mail
//! (`editor/report_inbox`) and tells the editor it was handed what it got (`editor/report_ack`). These tests are the editor's side of
//! that exchange, asked the way the extension asks it, over the editor's own method table.

use crate::fixtures;
use crate::settle_support;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::window::PrimaryWindow;
use bevy_dark_factory::dev_mode::DevModePlugin;
use bevy_dark_factory::report_inbox::ReportInbox;
use bevy_dark_factory::settings::TerminalAgent;
use bevy_dark_factory::terminal::Terminal;
use bevy_dark_factory::terminal_agent::{self, AgentKind};
use blueprint_model::feedback::{self, Audience, Picture, Pick, Report, Subject, WindowRecord, clock};
use serde_json::{Value, json};

const INBOX: &str = "editor/report_inbox";
const ACK: &str = "editor/report_ack";

/// One editor in development mode with a scratch folder for its reports, and the folder.
fn editor(tag: &str) -> (App, std::path::PathBuf) {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let reports = root.join("reports");
    std::fs::create_dir_all(&reports).expect("a reports folder");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    app.add_plugins(DevModePlugin);
    // The inbox reads the scratch folder, never the person's own.
    app.insert_resource(ReportInbox::new(reports.clone()));
    for _ in 0..8 {
        app.update();
    }
    settle_support::settle(&mut app);
    (app, reports)
}

/// **An agent tab of `kind`**, as the editor opens one, and its token.
fn agent_tab(app: &mut App, kind: AgentKind) -> String {
    let launch = terminal_agent::plan_with_model(kind, TerminalAgent::OhMyPi, None, None, None, None, None, 0.0);
    let token = launch.post.token.clone();
    app.world_mut().resource_mut::<Terminal>().spawn_agent(80, 24, std::path::Path::new("/tmp"), launch);
    token
}

/// **A saved report**: the record, its picture and, when `reported`, the clock line `Cmd+D` writes.
fn save_report(dir: &std::path::Path, taken_at_ms: u64, note: &str, reported: bool) -> String {
    let stem = feedback::stem(taken_at_ms);
    let report = Report {
        version: feedback::FEEDBACK_VERSION,
        stem: stem.clone(),
        taken_at_ms,
        audience: Audience::Developers,
        app_version: "test".to_owned(),
        screen: "editor".to_owned(),
        project: None,
        map: None,
        tool: None,
        window: WindowRecord {
            physical: [1280, 720],
            logical: [1280.0, 720.0],
            scale_factor: 1.0,
            ui_scale: 1.0,
        },
        picks: vec![Pick { subject: Subject::Screen, at: [0.0, 0.0], chrome: None }],
        relations: Vec::new(),
        note: note.to_owned(),
        picture: Picture { file: feedback::picture_file(&stem), size: [1280, 720] },
        picks_picture: None,
        log: None,
    };
    let text = serde_json::to_string_pretty(&report).expect("a report encodes");
    std::fs::write(dir.join(feedback::record_file(&stem)), text).expect("the record is written");
    std::fs::write(dir.join(feedback::picture_file(&stem)), b"png").expect("the picture is written");
    if reported {
        assert!(clock::append(dir, &stem, clock::Mark::Reported, taken_at_ms).expect("the clock is written"));
    }
    stem
}

fn call(app: &mut App, method: &str, params: Value) -> Result<Value, String> {
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => panic!("no method `{method}` is registered"),
    };
    app.world_mut().run_system_with(id, Some(params)).unwrap_or_else(|e| panic!("{method}: {e:?}")).map_err(|e| e.message)
}

/// What `editor/report_inbox` handed `token`: the report's id and note, or `None`.
fn inbox(app: &mut App, token: &str) -> Option<(String, String)> {
    let answer = call(app, INBOX, json!({"token": token})).unwrap_or_else(|e| panic!("the inbox refused: {e}"));
    let report = &answer["report"];
    if report.is_null() {
        return None;
    }
    Some((report["id"].as_str().expect("an id").to_owned(), report["note"].as_str().expect("a note").to_owned()))
}

fn marks(dir: &std::path::Path, stem: &str) -> Vec<clock::Mark> {
    clock::read(dir, stem).expect("the clock reads").into_iter().map(|line| line.mark).collect()
}

/// **An editor development agent is handed the newest report saved and not yet delivered, once, and a project agent nothing.**
///
/// The folder holds four reports: a delivered one, two waiting (the newer first), and one saved before the clock existed, which has
/// no clock file and must never be handed out. Acknowledging stamps `delivered` and the next call hands the next.
#[test]
fn an_editor_dev_token_gets_the_newest_undelivered_report_once_and_a_project_token_nothing() {
    let (mut app, dir) = editor("report_inbox_order");
    let dev = agent_tab(&mut app, AgentKind::EditorDev);
    let project = agent_tab(&mut app, AgentKind::Project);

    let delivered = save_report(&dir, 1_700_000_000_100, "already read", true);
    clock::append(&dir, &delivered, clock::Mark::Delivered, 1_700_000_000_150).expect("the clock is written");
    let older = save_report(&dir, 1_700_000_000_200, "the older one", true);
    let newer = save_report(&dir, 1_700_000_000_300, "the chip is under the viewport", true);
    let before_the_clock = save_report(&dir, 1_700_000_000_400, "saved before there was a clock", false);

    assert_eq!(inbox(&mut app, &project), None, "a project agent is handed no report about the editor");
    assert!(
        call(&mut app, ACK, json!({"token": project, "id": newer})).err().unwrap_or_default().contains("only the editor dev agent"),
        "and cannot acknowledge one"
    );
    assert_eq!(marks(&dir, &newer), [clock::Mark::Reported], "the project agent's calls stamped nothing");

    let handed = inbox(&mut app, &dev);
    assert_eq!(handed, Some((newer.clone(), "the chip is under the viewport".to_owned())), "the newest undelivered report, with its note");
    assert_eq!(inbox(&mut app, &dev), None, "once: it is not handed again while it waits for its acknowledgement");

    let answer = call(&mut app, ACK, json!({"token": dev, "id": newer})).unwrap_or_else(|e| panic!("the ack was refused: {e}"));
    assert_eq!(answer["delivered"], json!(newer));
    assert_eq!(marks(&dir, &newer), [clock::Mark::Reported, clock::Mark::Delivered], "the ack stamps `delivered` after `reported`");

    assert_eq!(inbox(&mut app, &dev).map(|(id, _)| id), Some(older.clone()), "then the next newest waiting report");
    call(&mut app, ACK, json!({"token": dev, "id": older})).unwrap_or_else(|e| panic!("the ack was refused: {e}"));
    assert_eq!(inbox(&mut app, &dev), None, "nothing else waits: a delivered report is not handed again");
    assert!(marks(&dir, &before_the_clock).is_empty(), "a report saved before the clock was never handed out or stamped");
    assert_eq!(marks(&dir, &delivered), [clock::Mark::Reported, clock::Mark::Delivered], "and the one already delivered is as it was");
}

/// **Only the report just handed out can be acknowledged**, and only by the tab it was handed to: a wrong id, a made-up one and a
/// second ack are each refused naming why, and none of them stamps a clock.
#[test]
fn an_ack_for_a_report_that_was_not_handed_to_the_token_is_refused() {
    let (mut app, dir) = editor("report_ack_refused");
    let dev = agent_tab(&mut app, AgentKind::EditorDev);
    let waiting = save_report(&dir, 1_700_000_001_000, "waiting", true);
    let other = save_report(&dir, 1_700_000_000_500, "older", true);

    let refused = call(&mut app, ACK, json!({"token": dev, "id": waiting})).err().unwrap_or_default();
    assert!(refused.contains("was not handed to this agent"), "an ack before the inbox handed it out is refused: {refused}");
    assert_eq!(inbox(&mut app, &dev).map(|(id, _)| id), Some(waiting.clone()));
    let refused = call(&mut app, ACK, json!({"token": dev, "id": other})).err().unwrap_or_default();
    assert!(refused.contains("was not handed to this agent"), "another report's id is refused: {refused}");
    let refused = call(&mut app, ACK, json!({"token": "no-such-tab", "id": waiting})).err().unwrap_or_default();
    assert!(refused.contains("no agent tab of this editor has the token"), "a token no tab has is refused: {refused}");
    assert_eq!(marks(&dir, &waiting), [clock::Mark::Reported], "no refused ack stamped anything");
    assert_eq!(marks(&dir, &other), [clock::Mark::Reported]);

    call(&mut app, ACK, json!({"token": dev, "id": waiting})).unwrap_or_else(|e| panic!("the ack was refused: {e}"));
    let refused = call(&mut app, ACK, json!({"token": dev, "id": waiting})).err().unwrap_or_default();
    assert!(refused.contains("was not handed to this agent"), "a second ack of the same report is refused: {refused}");
    assert_eq!(marks(&dir, &waiting), [clock::Mark::Reported, clock::Mark::Delivered], "`delivered` is stamped once");
}

/// **A report is handed out only as far as the note's first 200 characters**, so a long note does not fill the agent's first message.
#[test]
fn the_inbox_hands_over_the_first_200_characters_of_the_note() {
    let (mut app, dir) = editor("report_inbox_note");
    let dev = agent_tab(&mut app, AgentKind::EditorDev);
    let note: String = "é".repeat(260);
    save_report(&dir, 1_700_000_002_000, &note, true);
    let (_, handed) = inbox(&mut app, &dev).expect("the report is handed out");
    assert_eq!(handed.chars().count(), bevy_dark_factory::report_inbox::NOTE_CHARS);
    assert_eq!(handed, note.chars().take(200).collect::<String>());
}
