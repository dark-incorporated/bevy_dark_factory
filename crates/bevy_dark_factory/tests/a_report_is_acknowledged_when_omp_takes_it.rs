//! **A report is acknowledged when omp has taken its message, not when the turn that message starts has ended** (HC-13, #780; found by the live run
//! of 2026-12-06, which the headless tests of the inbox cannot reach).
//!
//! omp settles `pi.sendUserMessage(.., { deliverAs: "aside" })` when the turn it starts ends. The extension the editor writes
//! (`terminal_agent::OMP_EXTENSION_SOURCE`) awaited it, so in the live run the report was in the agent's session 110 ms after it was saved and the editor
//! heard `editor/report_ack` 19.8 s later, when the agent's answer was finished: the clock's `delivered` mark counted the whole turn as waiting, and no
//! later report was asked for until it ended.
//!
//! These run the extension itself under node (type stripping, node 23.6 or later), against a stand-in editor that answers the three BRP methods the extension
//! calls and a stand-in omp whose `sendUserMessage` is the one under test. They are skipped, with a line saying so, on a host with no such node.

use bevy_dark_factory::terminal_agent::OMP_EXTENSION_SOURCE;
use serde_json::Value;
use std::process::Command;

/// The stand-ins and the clock. `STAND_IN` picks what omp does with the message: `never_settles` is a turn in progress, `refuses_once` refuses the first
/// message and takes the second.
const DRIVER: &str = r#"
import http from "node:http";
const startedAt = Date.now();
const mode = process.env.STAND_IN;
let inboxCalls = 0;
let acked = null;
const sent = [];
const notes = [];
const server = http.createServer((req, res) => {
	let body = "";
	req.on("data", (chunk) => (body += chunk));
	req.on("end", () => {
		const { method, params, id } = JSON.parse(body);
		let result = {};
		if (method === "editor/report_inbox") {
			inboxCalls += 1;
			// The editor hands the same report over until it is acknowledged.
			result = acked ? { report: null } : { report: { id: "feedback-1", note: "the chip is wrong" } };
		} else if (method === "editor/report_ack") {
			acked = { after_ms: Date.now() - startedAt, id: params.id };
		}
		res.setHeader("content-type", "application/json");
		res.end(JSON.stringify({ jsonrpc: "2.0", id, result }));
	});
});
server.listen(0, "127.0.0.1", async () => {
	process.env.BEVY_BRP_PORT = String(server.address().port);
	process.env.DARK_FACTORY_AGENT_TOKEN = "token";
	process.env.DARK_FACTORY_AGENT_KIND = "editor_dev";
	const extension = (await import("./index.ts")).default;
	const handlers = {};
	const pi = {
		on: (name, handler) => (handlers[name] ??= []).push(handler),
		sendUserMessage: (text, options) => {
			sent.push({ text, options });
			if (mode === "refuses_once" && sent.length === 1) return Promise.reject(new Error("omp is closing"));
			return new Promise(() => {});
		},
	};
	const ctx = {
		agent: { kind: "main" },
		sessionManager: { getSessionId: () => "session" },
		setInterval: (fn, ms) => setInterval(fn, ms),
		ui: { notify: (message) => notes.push(message) },
	};
	extension(pi);
	for (const handler of handlers.session_start ?? []) await handler({}, ctx);
	const until = Date.now() + 8000;
	while (!acked && Date.now() < until) await new Promise((done) => setTimeout(done, 50));
	console.log(JSON.stringify({ acked, sent: sent.length, deliverAs: sent[0]?.options?.deliverAs, text: sent[0]?.text, notes, inboxCalls }));
	process.exit(acked ? 0 : 1);
});
"#;

/// The node on this host, or the reason there is none that can strip types.
fn node() -> Result<(), String> {
    let out = Command::new("node").arg("--version").output().map_err(|e| format!("node is not on PATH ({e})"))?;
    let version = String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('v').to_owned();
    let mut parts = version.split('.').filter_map(|p| p.parse::<u32>().ok());
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    if (major, minor) >= (23, 6) { Ok(()) } else { Err(format!("node {version} cannot strip types (23.6 or later does)")) }
}

/// One run of the extension against the stand-ins; the driver's one line of JSON.
fn run(stand_in: &str) -> Option<Value> {
    if let Err(why) = node() {
        eprintln!("SKIPPED {stand_in}: {why}");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("report_ack_{stand_in}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    std::fs::write(dir.join("index.ts"), OMP_EXTENSION_SOURCE).expect("the extension");
    std::fs::write(dir.join("driver.mjs"), DRIVER).expect("the driver");
    let out = Command::new("node").arg("driver.mjs").current_dir(&dir).env("STAND_IN", stand_in).output().expect("node runs");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    let line = stdout.lines().last().unwrap_or_default();
    let json: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("the driver's last line is not JSON ({e}): {stdout}\n{}", String::from_utf8_lossy(&out.stderr)));
    assert!(out.status.success(), "the editor never heard the ack within 8 s although omp had taken the message: {json}");
    Some(json)
}

/// **The ack does not wait for the turn**: omp's promise never settles (a turn in progress), and the editor still hears `editor/report_ack` within
/// one poll and the handover wait, with the message delivered `aside`.
#[test]
fn the_ack_does_not_wait_for_the_turn_the_message_starts() {
    let Some(json) = run("never_settles") else { return };
    let after_ms = json["acked"]["after_ms"].as_u64().expect("an ack time");
    assert!(after_ms < 3000, "the ack came {after_ms} ms after the extension started: one poll (1000 ms) and the handover wait (400 ms) are all it needs");
    assert_eq!(json["acked"]["id"], "feedback-1");
    assert_eq!(json["sent"], 1, "one message for one report");
    assert_eq!(json["deliverAs"], "aside");
    assert!(json["text"].as_str().is_some_and(|t| t.starts_with("Editor report feedback-1:")), "the message names the report: {json}");
    assert_eq!(json["notes"], serde_json::json!([]), "nothing to complain about");
}

/// **A message omp refuses is not acknowledged**: the editor keeps the report, the next poll hands it over again, and the person is told once.
#[test]
fn a_message_omp_refuses_is_handed_over_again_and_not_acknowledged() {
    let Some(json) = run("refuses_once") else { return };
    assert_eq!(json["sent"], 2, "the refused message is sent again on the next poll: {json}");
    let after_ms = json["acked"]["after_ms"].as_u64().expect("an ack time");
    assert!(after_ms >= 1900, "the first poll's message was refused, so the ack is the second poll's (2000 ms at the earliest), not {after_ms} ms: {json}");
    let notes = json["notes"].as_array().expect("notes");
    assert_eq!(notes.len(), 1, "one warning for one refusal: {json}");
    assert!(notes[0].as_str().is_some_and(|n| n.contains("could not hand over a report") && n.contains("omp is closing")), "{json}");
}
