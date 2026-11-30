//! **The operation index is compact: no arguments lists every operation's name, one sentence and undo,
//! and only `operation=` returns parameters** (NS-10, #722).
//!
//! With no arguments, `blueprint/operation_list` returned every operation with its whole JSON schema,
//! which runs to tens of kilobytes an agent pays for before it has chosen anything. `query` returned
//! the same full rows. Gan et al. 2025 (10.48550/arxiv.2505.03275) measured the cost: injecting only
//! the most relevant tool schema avoids the prompt bloat and distraction that come from the rest;
//! Li et al. 2026 (10.48550/arxiv.2610.14334) add why the shape matters — a schema decides whether a
//! tool is called at all; and Yang et al. 2024's own file-viewer result (10.48550/arxiv.2405.15793)
//! is the same lever on one surface: an agent is sensitive to how much it is shown.
//!
//! **So the index answers the discovery question and no more.** Each row is
//! `{operation, summary, undo}`: `summary` is the first sentence of the operation's schema
//! description, cut at a word to at most 120 characters with `…`. `operation=` is the one place
//! parameters come back, unchanged from #444.

use bevy::prelude::*;
use bevy_dark_factory::harness;
use serde_json::{Value, json};

use crate::fixtures;

/// **How long a summary may be**, in characters — the same number this test pins.
const SUMMARY_CHARS: usize = 120;

fn editor(name: &str) -> App {
    let root = fixtures::Fixture::new(&format!("{name}{}", std::process::id())).descriptor("crate", "alpha").build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);
    for _ in 0..8 {
        app.update();
    }
    app
}

fn call(app: &mut App, method: &str, params: Value) -> Result<Value, String> {
    use bevy::remote::{RemoteMethodSystemId, RemoteMethods};
    let id = match app.world().resource::<RemoteMethods>().get(method) {
        Some(RemoteMethodSystemId::Instant(id)) => *id,
        _ => return Err(format!("no method `{method}` is registered")),
    };
    app.world_mut().run_system_with(id, Some(params)).map_err(|e| format!("{method}: {e:?}"))?.map_err(|e| format!("{method}: {e:?}"))
}

fn rows<'a>(answer: &'a Value, key: &str) -> &'a Vec<Value> {
    answer[key].as_array().unwrap_or_else(|| panic!("`{key}` is a list: {answer}"))
}

/// **The registry's own order and names**, so "every operation once, in registry order" is checked
/// against the registry rather than against the answer that is being tested.
fn registry_names() -> Vec<String> {
    bevy_dark_factory::ops::registry().iter().map(|op| op.name().to_owned()).collect()
}

#[test]
fn the_operation_index_is_compact() {
    let mut app = editor("op_index");
    let listed = call(&mut app, "blueprint/operation_list", json!({})).unwrap_or_else(|e| panic!("{e}"));

    // **No `parameters` key anywhere in the index**, and every row is exactly the three compact fields.
    let index = rows(&listed, "operations");
    for row in index {
        assert!(
            row.get("parameters").is_none(),
            "an index row carries `parameters`, which is the whole schema this index exists to leave out: {row}"
        );
        let keys: Vec<&String> = row.as_object().map(|o| o.keys().collect()).unwrap_or_default();
        assert_eq!(keys.len(), 3, "a row is `operation`, `summary` and `undo`: {row}");
        assert!(row["operation"].is_string() && row["undo"].is_string(), "{row}");
    }

    // **Every registry operation, once, in registry order.**
    let names: Vec<String> = index.iter().map(|r| r["operation"].as_str().unwrap_or_default().to_owned()).collect();
    assert_eq!(names, registry_names(), "the index must name every registry operation once, in registry order");

    // **Every summary is a non-empty first sentence, at most 120 characters, and a cut says so with `…`.**
    for row in index {
        let name = row["operation"].as_str().unwrap_or_default();
        let summary = row["summary"].as_str().unwrap_or_else(|| panic!("`{name}` has no summary: {row}"));
        assert!(!summary.trim().is_empty(), "`{name}`'s summary is empty; every operation states what it does");
        let chars = summary.chars().count();
        assert!(chars <= SUMMARY_CHARS, "`{name}`'s summary is {chars} characters, past the {SUMMARY_CHARS} it may use: {summary}");
        // A cut is at a word and ends with `…`: one that is long enough to cut must say it was cut.
        if chars == SUMMARY_CHARS || summary.ends_with('…') {
            assert!(summary.ends_with('…'), "`{name}`'s summary is at the cap but does not end with `…`: {summary}");
        }
    }

    // **A query answers the same compact rows, ranked, with no `parameters`, and finds `placement_add`.**
    let found = call(&mut app, "blueprint/operation_list", json!({"query": "place a piece"})).unwrap_or_else(|e| panic!("{e}"));
    let queried = rows(&found, "operations");
    for row in queried {
        assert!(row.get("parameters").is_none(), "a query row carries `parameters`: {row}");
    }
    assert!(
        queried.iter().any(|r| r["operation"] == "placement_add"),
        "`place a piece` must find placement_add: {found}"
    );

    // **`operation=` is the one place parameters come back.**
    let help = call(&mut app, "blueprint/operation_list", json!({"operation": "placement_add"})).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(help["operation"], "placement_add", "{help}");
    assert!(help.get("parameters").is_some(), "`operation=` still returns parameters: {help}");
}
