//! **A report a newer build wrote is still read by an older one** (HC-12, #779; `docs/design/hot-chrome.md` C7).
//!
//! `Pick` and `Report` refuse a key they do not know, and the feedback folder is shared by every build on the machine. So a pick that
//! no view spawned is written with no `chrome` key at all, and a build from before the field reads it as it always did; a report from
//! before the field reads here with `chrome: None`. Only a pick a view drew carries the key, which is what the key is for.

#[allow(unused_imports)] // the shape every test file starts with; this test needs no editor.
use crate::fixtures;

use blueprint_model::feedback::{self, Audience, ChromeOrigin, ChromeRule, ChromeWord, Element, PathStep, Pick, Picture, Report, Subject, WindowRecord};
use serde::Deserialize;

/// **A pick as a build from before `chrome` reads it**: the same two fields, and no key it does not know.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)] // read by `deny_unknown_fields`, which is the whole of what it is for
struct OlderPick {
    subject: Subject,
    at: [f32; 2],
}

fn chrome() -> ChromeOrigin {
    ChromeOrigin {
        view: "reload".to_owned(),
        path: "root.children[0]".to_owned(),
        file: "src/views/reload.yaml".to_owned(),
        line: Some(11),
        classes: vec!["reload-dim".to_owned()],
        rules: vec![ChromeRule { selector: ".reload-dim".to_owned(), file: "src/style/editor.yaml".to_owned(), line: Some(482) }],
        word: Some(ChromeWord { key: "reload.title".to_owned(), file: "src/words/reload.yaml".to_owned(), line: 3 }),
        route: "src/views/reload.yaml:11, about 1 s in development mode".to_owned(),
        live_sha: "0".repeat(64),
        revision: 3,
    }
}

fn element(chrome: Option<ChromeOrigin>) -> Pick {
    Pick {
        subject: Subject::Element(Element {
            entity: 8_589_933_257,
            rect_px: [0.0, 1007.0, 2560.0, 1542.0],
            path: vec![PathStep { name: Some("terminal".to_owned()), role: None, control: None, text: None }],
        }),
        at: [1465.0, 934.0],
        chrome,
    }
}

fn report(stem: &str, picks: Vec<Pick>) -> Report {
    Report {
        version: feedback::FEEDBACK_VERSION,
        stem: stem.to_owned(),
        taken_at_ms: 1_794_921_159_460,
        audience: Audience::Developers,
        app_version: "0.9.4".to_owned(),
        screen: "editor".to_owned(),
        project: None,
        map: None,
        tool: None,
        window: WindowRecord { physical: [2560, 1406], logical: [1280.0, 703.0], scale_factor: 2.0, ui_scale: 2.4 },
        picks,
        relations: Vec::new(),
        note: "the label is cut off".to_owned(),
        picture: Picture { file: feedback::picture_file(stem), size: [2560, 1406] },
        picks_picture: None,
        log: None,
    }
}

#[test]
fn a_pick_no_view_spawned_is_written_with_no_chrome_key_and_an_older_build_reads_it() {
    let written = serde_json::to_string_pretty(&report("feedback-1", vec![element(None)])).expect("a report encodes");
    assert!(!written.contains("chrome"), "no key is written for a pick no view spawned:\n{written}");
    let value: serde_json::Value = serde_json::from_str(&written).expect("the record is JSON");
    let picks = value["picks"].as_array().expect("picks");
    let older: Result<Vec<OlderPick>, _> = picks.iter().cloned().map(serde_json::from_value::<OlderPick>).collect();
    assert!(older.is_ok(), "a build from before `chrome` refused the pick: {older:?}");
}

#[test]
fn a_report_from_before_the_field_reads_here_with_no_chrome() {
    let dir = std::env::temp_dir().join(format!("older_report_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let stem = "feedback-1794921159460";
    // The record exactly as a build from before `chrome` wrote it: the same fields, the pick with two of its own.
    let old = serde_json::to_string_pretty(&report(stem, vec![element(None)])).expect("a report encodes");
    std::fs::write(dir.join(format!("{stem}.json")), old).expect("the record");
    std::fs::write(dir.join(feedback::picture_file(stem)), b"not a picture, only a file").expect("the picture");
    let (reports, problems) = feedback::read_reports(&dir);
    std::fs::remove_dir_all(&dir).ok();
    assert!(problems.is_empty(), "an old record is a record: {problems:?}");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].picks[0].chrome, None, "a pick with no key reads with no chrome");
}

#[test]
fn a_pick_a_view_drew_carries_what_drew_it_and_reads_back_equal() {
    let record = report("feedback-2", vec![element(Some(chrome()))]);
    let written = serde_json::to_string_pretty(&record).expect("a report encodes");
    for key in ["chrome", "\"view\": \"reload\"", "\"line\": 11", "\"selector\": \".reload-dim\"", "\"key\": \"reload.title\"", "\"live_sha\"", "\"revision\": 3"] {
        assert!(written.contains(key), "the record names `{key}`:\n{written}");
    }
    let read: Report = serde_json::from_str(&written).expect("a report with chrome reads");
    assert_eq!(read, record, "and reads back equal");
    let value: serde_json::Value = serde_json::from_str(&written).expect("the record is JSON");
    assert!(
        serde_json::from_value::<OlderPick>(value["picks"][0].clone()).is_err(),
        "a build from before the field would refuse this pick, which is why a pick no view drew carries no such key"
    );
}
