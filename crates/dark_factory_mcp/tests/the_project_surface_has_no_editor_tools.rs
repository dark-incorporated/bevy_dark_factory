//! **The project surface has no `editor_*` tool** (HC-06, #773; `docs/design/hot-chrome.md` C7).
//!
//! The tools aimed at the editor's own interface (every tool named `editor_*`) are the editor development agent's. The server's own lists
//! say which they are: no test here names one. `dark_factory_mcp --surface project|editor_dev` says which agent a server is for: `project`, the
//! default, hides every tool named `editor_*` (absent from the list and refused if called), and `editor_dev` serves every tool. Any
//! other word exits 2 naming the two. And when an editor built without development mode answers "method not found" to an `editor/*`
//! command, the server says how to build one with it.
//!
//! The server is started as a subprocess and spoken to over stdio, as an agent's client does.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

/// **The tools only the `editor_dev` surface serves**, as the server itself lists them: what its `editor_dev` list has that its `project`
/// list has not. No name is written here, so a row that adds an editor tool does not break the test.
fn editor_only_tools() -> Vec<String> {
    let project = Server::start(&[], closed_port(), &[]).tools();
    let mut dev = Server::start(&["--surface", "editor_dev"], closed_port(), &[]).tools();
    dev.retain(|name| !project.contains(name));
    dev.sort_unstable();
    dev
}

/// A local port with nothing listening on it: bind an ephemeral port, then let it go.
fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind an ephemeral port");
    listener.local_addr().expect("the bound port").port()
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Server {
    /// Start the server on `port` with `args`, and shake hands.
    fn start(args: &[&str], port: u16, env: &[(&str, &str)]) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_dark_factory_mcp"))
            .args(args)
            .env("BEVY_BRP_PORT", port.to_string())
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the server binary starts");
        let stdin = child.stdin.take().expect("the server has a stdin");
        let stdout = BufReader::new(child.stdout.take().expect("the server has a stdout"));
        let mut server = Server { child, stdin, stdout, next_id: 0 };
        let answer = server.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "the_project_surface_has_no_editor_tools", "version": "0.1.0"}}),
        );
        assert!(answer.get("error").is_none(), "the server refused the handshake: {answer}");
        let body = json!({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}});
        writeln!(server.stdin, "{body}").expect("the server's stdin is writable");
        server.stdin.flush().expect("the server's stdin flushes");
        server
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.stdin, "{body}").expect("the server's stdin is writable");
        self.stdin.flush().expect("the server's stdin flushes");
        loop {
            let mut line = String::new();
            let read = self.stdout.read_line(&mut line).expect("the server's stdout is readable");
            assert!(read > 0, "the server's stdout ended before it answered");
            let value: Value = serde_json::from_str(line.trim_end()).unwrap_or_else(|e| panic!("the server sent a line that is not JSON: {line} ({e})"));
            if value.get("id").and_then(Value::as_u64) == Some(id) {
                return value;
            }
        }
    }

    /// The names of every tool the server lists.
    fn tools(&mut self) -> Vec<String> {
        let listed = self.request("tools/list", json!({}));
        listed["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("the tool list is not an array: {listed}"))
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn editor_tools_in(tools: &[String]) -> Vec<&str> {
    tools.iter().map(String::as_str).filter(|name| name.starts_with("editor_")).collect()
}

/// **The default surface, and `--surface project`, serve no `editor_*` tool**, and a call to one is refused as an unknown tool is.
#[test]
fn the_project_surface_has_no_editor_tools() {
    let editor_only = editor_only_tools();
    assert!(!editor_only.is_empty(), "the `editor_dev` surface serves tools the project surface does not");
    for args in [&[][..], &["--surface", "project"][..]] {
        let mut server = Server::start(args, closed_port(), &[]);
        let tools = server.tools();
        assert!(tools.iter().any(|name| name == "blueprint_state"), "the project tools are served with {args:?}: {tools:?}");
        assert_eq!(editor_tools_in(&tools), Vec::<&str>::new(), "no editor_* tool is listed with {args:?}");
        for name in &editor_only {
            let answered = server.request("tools/call", json!({"name": name, "arguments": {}}));
            let refused = answered.get("error").is_some() || answered["result"]["isError"] == json!(true);
            assert!(refused, "`{name}` is refused on the project surface with {args:?}: {answered}");
        }
    }
}

/// **`--surface editor_dev` serves every tool**: the project's and every `editor_*` one, and the tools it serves are the ones the server
/// documents.
#[test]
fn the_editor_dev_surface_serves_every_tool() {
    let mut project_tools = Server::start(&[], closed_port(), &[]).tools();
    let mut dev_tools = Server::start(&["--surface", "editor_dev"], closed_port(), &[]).tools();
    project_tools.sort_unstable();
    dev_tools.sort_unstable();
    let added: Vec<&str> = dev_tools.iter().map(String::as_str).filter(|name| !project_tools.iter().any(|p| p == name)).collect();
    assert!(!added.is_empty(), "the editor development agent is served tools the project surface lacks");
    assert_eq!(added, editor_tools_in(&dev_tools), "what the `editor_dev` surface adds to the project surface is exactly its `editor_*` tools");
    assert!(project_tools.iter().all(|name| dev_tools.contains(name)), "and every tool the project surface has besides");
    let mut documented: Vec<&str> = dark_factory_mcp::docs::TOOLS.iter().map(|tool| tool.name).collect();
    documented.sort_unstable();
    assert_eq!(dev_tools.iter().map(String::as_str).collect::<Vec<_>>(), documented, "the `editor_dev` surface serves every tool the reference documents");
}

/// **Any other surface exits 2 and names the two there are.**
#[test]
fn a_surface_that_is_not_one_exits_two_naming_the_two() {
    let output = Command::new(env!("CARGO_BIN_EXE_dark_factory_mcp"))
        .args(["--surface", "everything"])
        .env("BEVY_BRP_PORT", closed_port().to_string())
        .stdin(Stdio::null())
        .output()
        .expect("the server binary runs");
    assert_eq!(output.status.code(), Some(2), "the exit code of an unknown surface");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("everything") && said.contains("`project`") && said.contains("`editor_dev`"), "it names the word and the two surfaces: {said}");
}

/// **The fake editor's answer to one call**: the request is read whole (head and `Content-Length` bytes), then a JSON-RPC "method not
/// found" is written, as an editor built without development mode does. Returns the method asked.
fn answer_method_not_found(mut stream: TcpStream) -> String {
    // The accepted socket is blocking on Linux and non-blocking on the BSDs, where it inherits the listener's mode.
    stream.set_nonblocking(false).expect("a blocking socket");
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).expect("the request's head");
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_lowercase();
    let length: usize = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:").map(|n| n.trim().parse().expect("a length")))
        .expect("the request has a body");
    let mut body = vec![0_u8; length];
    stream.read_exact(&mut body).expect("the request's body");
    let asked: Value = serde_json::from_slice(&body).expect("a JSON-RPC request");
    let answer = json!({"jsonrpc": "2.0", "id": asked["id"], "error": {"code": -32601, "message": format!("Method `{}` not found", asked["method"].as_str().unwrap_or_default())}}).to_string();
    write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len()).expect("the answer");
    asked["method"].as_str().unwrap_or_default().to_owned()
}

/// How often the fake editor looks for a call while it waits for the test to finish.
const FAKE_EDITOR_POLL: Duration = Duration::from_millis(5);

/// **An editor built without development mode answers an `editor/*` command with "method not found", and the server says how to build
/// one that has it** — not that the editor is down, and not that the command is a typo.
///
/// **The fake editor serves every call until the test is done**, not the first: after the handshake the server greets the editor
/// (`blueprint/agent_hello`) on a connection of its own, and which of the two connections arrives first is a race. A fake that served
/// one call and dropped its listener answered the greeting, left `editor/inspect` to a closed port, and the call came back as a reset.
#[test]
fn an_editor_without_development_mode_is_told_how_to_build_one() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a fake editor's port");
    let port = listener.local_addr().expect("its address").port();
    listener.set_nonblocking(true).expect("a polling listener");
    let done = Arc::new(AtomicBool::new(false));
    let fake_done = Arc::clone(&done);
    let fake = std::thread::spawn(move || {
        let mut asked = Vec::new();
        while !fake_done.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, _)) => asked.push(answer_method_not_found(stream)),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(FAKE_EDITOR_POLL),
                Err(e) => panic!("the fake editor's accept: {e}"),
            }
        }
        asked
    });
    let mut server = Server::start(&["--surface", "editor_dev"], port, &[]);
    let answered = server.request("tools/call", json!({"name": "editor_inspect", "arguments": {}}));
    done.store(true, Ordering::Release);
    let asked = fake.join().expect("the fake editor");
    let said = answered.to_string();
    assert!(
        said.contains("this editor was built without development mode: build it with cargo build -p bevy_dark_factory --features editor_dev"),
        "the server says how to build the editor with development mode: {said}"
    );
    assert!(asked.iter().any(|method| method == "editor/inspect"), "the server asked for the editor's own command: {asked:?}");
}
