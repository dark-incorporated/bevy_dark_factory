//! **A host widget is a leaf or a wrapper, says why it is written in Rust, and stays small** (HC-09, #776; `docs/design/hot-chrome.md` C4).
//!
//! `src/view_widgets/mod.rs` registers the furniture of `chrome.rs` and is exempt from the completeness ratchet, as is everything under
//! `view_widgets/`. That exemption would let a panel move into a host widget and leave the ratchet satisfied, so this scan holds
//! what the exemption lets through: every area file of `src/view_widgets/<area>.rs` declares `const HOST_REASON: HostReason` (a closed
//! enum, named in the file) and spawns no more than [`view_widgets::HOST_WIDGET_NODE_BUDGET`] nodes for each widget it registers. A
//! panel is a view; a host widget is one interaction a view cannot express.

use crate::fixtures;

use crate::chrome_scan_support as scan;

/// The same number the module states, read from the module so the two cannot drift.
const NODE_BUDGET: usize = bevy_dark_factory::view_widgets::HOST_WIDGET_NODE_BUDGET;

/// What a file registers: widgets by `.widget(`, `.text_widget(` and `.input_widget(`.
fn registrations(code: &str) -> usize {
    [".widget(", ".text_widget(", ".input_widget("].iter().map(|form| code.matches(form).count()).sum()
}

/// How many nodes a file spawns: each `.spawn(`, `.spawn_empty(` and `.with_child(`, and each element of a `children![`'s list is counted as a
/// comma, so a macro list cannot hide a panel.
fn spawned(code: &str) -> usize {
    let calls: usize = [".spawn(", ".spawn_empty(", ".with_child("].iter().map(|form| code.matches(form).count()).sum();
    let listed: usize = code.split("children![").skip(1).map(|rest| rest.split(']').next().unwrap_or("").matches(',').count() + 1).sum();
    calls + listed
}

/// **What is wrong with the area file `text`**, one sentence each, or nothing.
fn problems(file: &str, text: &str) -> Vec<String> {
    let code = scan::production_lines(text).join("\n");
    let mut out = Vec::new();
    if !code.contains("const HOST_REASON: HostReason") {
        out.push(format!("{file} declares no `const HOST_REASON: HostReason`: say why a view cannot draw this"));
    }
    let widgets = registrations(&code).max(1);
    let nodes = spawned(&code);
    if nodes > widgets * NODE_BUDGET {
        out.push(format!("{file} spawns {nodes} nodes for {widgets} host widget(s): at most {NODE_BUDGET} each; a panel is a view, not a host widget"));
    }
    out
}

#[test]
fn every_host_widget_file_declares_its_reason_and_stays_under_the_budget() {
    let _ = fixtures::DEFAULT_KIT;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for file in scan::sources(&root) {
        let Some(area) = file.strip_prefix("view_widgets/") else { continue };
        if area == "mod.rs" {
            continue;
        }
        let text = std::fs::read_to_string(root.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        found.extend(problems(&file, &text));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// **The scan itself**, on sources made up for it: a file that says nothing of why, and one that spawns a panel's worth of nodes.
#[test]
fn the_scan_refuses_a_file_with_no_reason_and_a_file_the_size_of_a_panel() {
    let small = "const HOST_REASON: HostReason = HostReason::Input;\nfn register(r: &mut R) { r.widget(\"a\", |e, _, _| { e.with_child(X); }); }\n";
    assert!(problems("view_widgets/a.rs", small).is_empty(), "a leaf with a reason is allowed");
    let no_reason = "fn register(r: &mut R) { r.widget(\"a\", |e, _, _| { e.with_child(X); }); }\n";
    assert_eq!(problems("view_widgets/a.rs", no_reason).len(), 1, "a host widget says why");
    let panel = format!("const HOST_REASON: HostReason = HostReason::Drawn;\nfn register(r: &mut R) {{ r.widget(\"a\", |e, _, _| {{ {} }}); }}\n", "e.with_child(X);".repeat(NODE_BUDGET + 1));
    assert_eq!(problems("view_widgets/a.rs", &panel).len(), 1, "a host widget the size of a panel is refused");
    let listed = "const HOST_REASON: HostReason = HostReason::State;\nfn a() { r.widget(\"a\", |e, _, _| { e.insert(children![a, b, c, d, e, f, g, h, i, j, k, l, m]); }); }\n";
    assert_eq!(problems("view_widgets/a.rs", listed).len(), 1, "a macro's list of children is counted");
    let in_a_test = "const HOST_REASON: HostReason = HostReason::State;\n#[cfg(test)]\nmod tests {\n    fn t() { a.spawn(1); }\n}\n";
    assert!(problems("view_widgets/a.rs", in_a_test).is_empty(), "a test module is not production code");
}
