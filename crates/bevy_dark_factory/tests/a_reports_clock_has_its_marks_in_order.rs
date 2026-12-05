//! **A report's clock has its marks in order, from the report to the person's verdict** (HC-14, #781; `docs/design/hot-chrome.md` C7).
//!
//! Nobody timed the loop from a `Cmd+D` report to the person's answer. Each step now leaves a line in the report's clock file
//! (`blueprint_model::feedback::clock`): `reported`, `delivered`, `first_write`, `applied`, `relaunched`, `proof`, `verdict`. These tests drive
//! every step the way the editor and the tools server do, over the editor's own method table and messages.

use crate::fixtures;
use crate::settle_support;

use bevy::prelude::*;
use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
use bevy::window::PrimaryWindow;
use bevy_dark_factory::chrome_files::{ChromeCause, ChromeFileChanged, ChromeOutcome, ChromeVerdict, ChromeVerdicts};
use bevy_dark_factory::dev_mode::DevModePlugin;
use bevy_dark_factory::relaunch::PendingRelaunch;
use bevy_dark_factory::report_inbox::ReportInbox;
use bevy_dark_factory::settings::TerminalAgent;
use bevy_dark_factory::terminal::Terminal;
use bevy_dark_factory::terminal_agent::{self, AgentKind};
use blueprint_model::feedback::{self, Audience, Picture, Pick, Report, Subject, WindowRecord, clock};
use serde_json::{Value, json};

const INBOX: &str = "editor/report_inbox";
const ACK: &str = "editor/report_ack";
const MARK: &str = "editor/clock_mark";
const CLOSE: &str = "editor/report_close";

/// A chrome file no reader of the editor's follows, so the only verdict on it is the one a test records.
const WRITTEN_FILE: &str = "src/style/loop_clock_test.yaml";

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

fn lines(dir: &std::path::Path, stem: &str) -> Vec<clock::MarkLine> {
    clock::read(dir, stem).expect("the clock reads")
}

/// A report `A` delivered to a fresh editor development tab, and the tab's token: the loop's start.
fn delivered(app: &mut App, dir: &std::path::Path) -> (String, String) {
    let token = agent_tab(app, AgentKind::EditorDev);
    let stem = save_report(dir, 1_794_921_159_460, "the toolbar is crowded", true);
    let (id, _) = inbox(app, &token).expect("the report is handed over");
    assert_eq!(id, stem);
    call(app, ACK, json!({"token": token, "id": id})).expect("the ack stamps delivered");
    (token, stem)
}

fn agent_write(app: &mut App, revision: u64) {
    app.world_mut().write_message(ChromeFileChanged { path: WRITTEN_FILE.to_owned(), revision, cause: ChromeCause::AgentPatch(revision) });
    app.update();
}

/// **Every step leaves its line, in the order a report meets them**, with a time that never goes back.
///
/// The person's own save of a chrome file in the checkout (`External`) is not the agent's first write, and the agent's patch is. The
/// write's verdict becomes `applied` with the time it took, a relaunch the agent asks for is `relaunched`, a still is `proof`, and the
/// answer closes the report with its clock.
#[test]
fn a_reports_clock_has_its_marks_in_order() {
    let (mut app, dir) = editor("a_reports_clock_has_its_marks_in_order");
    let (token, stem) = delivered(&mut app, &dir);

    // A person's own save is not the agent's write.
    app.world_mut().write_message(ChromeFileChanged { path: WRITTEN_FILE.to_owned(), revision: 1, cause: ChromeCause::External });
    app.update();
    assert_eq!(marks(&dir, &stem), [clock::Mark::Reported, clock::Mark::Delivered], "a person's save is not the agent's first write");

    agent_write(&mut app, 2);
    agent_write(&mut app, 3);
    let wrote_ms = lines(&dir, &stem).iter().find(|l| l.mark == clock::Mark::FirstWrite).expect("the agent's first write is marked").at_ms;
    assert_eq!(marks(&dir, &stem).iter().filter(|m| **m == clock::Mark::FirstWrite).count(), 1, "the first write is marked once, whatever follows it");

    // The editor reads the write: a verdict on its revision, a moment after.
    std::thread::sleep(std::time::Duration::from_millis(30));
    app.world_mut().resource_mut::<ChromeVerdicts>().record(WRITTEN_FILE, ChromeVerdict::now(2, ChromeOutcome::Applied, b"x: 1"));
    app.update();

    // The agent asks for a relaunch. The pending relaunch is held back (it would quit this test) and dropped after the frame that marks it.
    app.world_mut().insert_resource(PendingRelaunch { exe: "/nonexistent/editor".into(), args: Vec::new(), frames_left: u32::MAX });
    app.update();
    app.world_mut().remove_resource::<PendingRelaunch>();

    // A still on the editor development surface.
    assert_eq!(call(&mut app, MARK, json!({"token": token, "mark": "proof"})).expect("a proof is marked")["marked"], json!(true));
    // The person answers.
    let closed = call(&mut app, CLOSE, json!({"token": token, "id": stem, "verdict": "fixed"})).expect("the report closes");
    assert_eq!(closed["verdict"], json!("fixed"));

    use clock::Mark::*;
    assert_eq!(marks(&dir, &stem), [Reported, Delivered, FirstWrite, Applied, Relaunched, Proof, Verdict]);
    let held = lines(&dir, &stem);
    assert!(held.windows(2).all(|pair| pair[0].at_ms <= pair[1].at_ms), "a clock never goes back: {held:?}");
    let applied = held.iter().find(|l| l.mark == Applied).and_then(|l| l.apply_ms).expect("the applied line says how long the write took");
    assert!((30..10_000).contains(&applied), "the write was read 30 ms or more after it was made: {applied}");
    assert_eq!(held.iter().find(|l| l.mark == Applied).map(|l| l.at_ms), held.iter().find(|l| l.mark == Applied).map(|l| wrote_ms + l.apply_ms.unwrap_or(0)));
    assert_eq!(held.last().and_then(|l| l.verdict), Some(clock::Verdict::Fixed));

    let summary = &closed["clock"];
    assert_eq!(summary["apply_ms"], json!(applied));
    for figure in ["wait_s", "work_s", "look_s"] {
        assert!(summary[figure].as_f64().is_some_and(|s| s >= 0.0), "{figure} is a number of seconds once both its marks are there: {summary}");
    }
    assert_eq!(summary["marks"].as_array().map(Vec::len), Some(7));
}

/// **A mark that does not belong is refused, and no clock is invented for it.** A project agent sets nothing, only `proof` is an agent's
/// side, a verdict is `fixed` or `not_fixed`, it closes only a report that was delivered and closes it once, and with no report open a
/// still or an agent's write leaves no file behind.
#[test]
fn a_clock_mark_that_does_not_belong_is_refused_and_no_clock_is_invented() {
    let (mut app, dir) = editor("a_clock_mark_that_does_not_belong");
    let project = agent_tab(&mut app, AgentKind::Project);
    let dev = agent_tab(&mut app, AgentKind::EditorDev);

    // Nothing is open: a proof and an agent's write mark nothing.
    assert_eq!(call(&mut app, MARK, json!({"token": dev, "mark": "proof"})).expect("answered")["marked"], json!(false));
    agent_write(&mut app, 1);
    assert!(std::fs::read_dir(&dir).expect("the folder").flatten().all(|e| !e.file_name().to_string_lossy().ends_with(clock::FILE_SUFFIX)));

    // A report saved and not delivered is not open, so it cannot be closed.
    let stem = save_report(&dir, 1_794_921_159_460, "a note", true);
    let early = call(&mut app, CLOSE, json!({"token": dev, "id": stem, "verdict": "fixed"})).expect_err("not delivered");
    assert!(early.contains("was not handed to an agent"), "{early}");
    let (id, _) = inbox(&mut app, &dev).expect("handed over");
    call(&mut app, ACK, json!({"token": dev, "id": id})).expect("acked");

    let project_mark = call(&mut app, MARK, json!({"token": project, "mark": "proof"})).expect_err("a project agent");
    assert!(project_mark.contains("only the editor dev agent may mark a report's clock"), "{project_mark}");
    let other = call(&mut app, MARK, json!({"token": dev, "mark": "verdict"})).expect_err("only proof");
    assert!(other.contains("is not a mark an agent's tools may set"), "{other}");
    let verdict = call(&mut app, CLOSE, json!({"token": dev, "id": stem, "verdict": "great"})).expect_err("a made-up verdict");
    assert!(verdict.contains("say `fixed` or `not_fixed`"), "{verdict}");
    let traversal = call(&mut app, CLOSE, json!({"token": dev, "id": "../x", "verdict": "fixed"})).expect_err("not an id");
    assert!(traversal.contains("is not a report id"), "{traversal}");

    call(&mut app, CLOSE, json!({"token": dev, "id": stem, "verdict": "not_fixed"})).expect("closes once");
    let twice = call(&mut app, CLOSE, json!({"token": dev, "id": stem, "verdict": "fixed"})).expect_err("a second verdict");
    assert!(twice.contains("already has its verdict"), "{twice}");
    assert_eq!(marks(&dir, &stem), [clock::Mark::Reported, clock::Mark::Delivered, clock::Mark::Verdict]);
}

/// **The three figures are the gaps between the marks**: the wait (reported to delivered), the work (delivered to the last proof, because
/// the agent looks again until it is right) and the look (the last proof to the verdict). A figure is absent until both its marks are.
#[test]
fn the_clock_reads_back_the_wait_the_work_and_the_look() {
    use clock::Mark::*;
    let at = |mark, at_ms| clock::MarkLine::new(mark, at_ms);
    let open = clock::summarise(vec![at(Reported, 10_000), at(Delivered, 12_000), at(FirstWrite, 13_000)]);
    assert_eq!((open.wait_s, open.work_s, open.look_s), (Some(2.0), None, None));

    let closed = clock::summarise(vec![
        at(Reported, 10_000),
        at(Delivered, 12_000),
        at(Proof, 20_000),
        at(Relaunched, 21_000),
        at(Proof, 30_500),
        clock::MarkLine { verdict: Some(clock::Verdict::Fixed), ..at(Verdict, 33_000) },
    ]);
    assert_eq!((closed.wait_s, closed.work_s, closed.look_s), (Some(2.0), Some(18.5), Some(2.5)));
    assert_eq!(closed.marks.len(), 6);
}
