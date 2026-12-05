//! **A checked patch of the chrome files, with undo and a state to read the verdict from** (`docs/design/hot-chrome.md` C7; HC-11, #778).
//!
//! An editor development agent that changes a chrome file by hand cannot see whether the editor accepted it. `editor/patch` takes the
//! edits, makes the new text of each file, **reads that text with the file kind's own reader and checks** (the style sheet's layer, a
//! words file, a view and its editor-scoped checks, a defaults file), and only then writes. A refusal writes nothing and names the next
//! call. This is the order SWE-agent found works: an edit the linter rejects is discarded and the agent asked to try again
//! (Yang et al. 2024, 10.48550/arxiv.2405.15793: "invalid edits are discarded and the agent is asked to try editing the file again"),
//! and a set of files that must agree is written all or none (the FLOW precedent, 10.48550/arxiv.2510.03204's neighbour in the series' research:
//! a change that touches several files is one commit).
//!
//! # Two phases
//!
//! A BRP handler is one system run and cannot wait for the frame that reads the file. So `editor/patch` answers `pending` with the
//! revision each file now has, and the MCP tool polls `editor/state` (for up to `PATCH_POLL_BUDGET_MS`, 2000) for the readers'
//! [`crate::chrome_files::ChromeVerdict`] of that revision. The handler hands the new bytes to [`ChromeFiles`] itself
//! ([`ChromeCause::AgentPatch`]), so the verdict is made in the next frame and not at the follower's next sweep.
//!
//! # Undo
//!
//! Every written patch leaves an [`UndoEntry`] per file, `{patch_id, path, before_text, written}`, in a journal beside the
//! user's settings file (`patch-journal.yaml`), so it survives a relaunch. `editor/undo` restores the file when **the value the patch
//! wrote is still the value at that path**, and not when anything else in the file moved: a person's later edit to the same value is
//! theirs, and undo refuses rather than overwrite it (the guard is the value, not the file's hash; the research's "no footprint-overlap
//! undo and no blob store", because the files sit in git). The journal keeps [`JOURNAL_KEPT`] patches.

// **A refusal is the answer, made once per request on the path that writes nothing**: boxing its eleven fields would only move them.
#![allow(clippy::result_large_err)]

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_gooey::{ViewDef, ViewNode, ViewProblem, ViewRegistry, ViewWords};
use blueprint_model::problem::Problem;
use blueprint_model::yaml::{self, Segment};
use blueprint_model::yaml_surgery::{self, Value as Leaf};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::chrome_files::{CRATE_DIR, ChromeCause, ChromeFileChanged, ChromeFiles, ChromeOutcome, ChromeSource, ChromeVerdicts, sha256_hex};
use crate::view_host::{VIEWS_DIR, read_view, view_words_of};
use crate::words::{RequiredWords, WORDS_DIR, Words};

/// **How many patches the undo journal keeps**, oldest forgotten first.
pub const JOURNAL_KEPT: usize = 64;

/// **The most candidate names a refusal lists**: the nearest valid names, not the whole registry.
pub const CANDIDATES_KEPT: usize = 5;

/// **The most lines of a diff a patch answers, each side**: enough to see what moved, never a whole file.
pub const DIFF_LINES_KEPT: usize = 12;

/// **The journal's file name**, in the folder of the user's settings file.
pub const JOURNAL_FILE: &str = "patch-journal.yaml";

/// **The version the journal file states.**
pub const JOURNAL_VERSION: u32 = 1;

/// **The folders a new file may be created in**: a new label needs a words file and a view file, and nothing else is made new.
pub const CREATE_DIRS: [&str; 2] = ["src/views", "src/words"];

/// **The folders whose files a reader follows live**, so a verdict arrives for a patch of them. Other chrome files are read from the
/// compiled copy until their row moves them onto [`ChromeFiles`].
pub const LIVE_DIRS: [&str; 4] = ["src/style", "src/views", "src/words", "src/defaults"];

/// The extensions of the files a person's tool writes, which a patch does not touch.
const BINARY_EXTENSIONS: [&str; 3] = ["png", "ttf", "otf"];

/// The probe a widget's arguments are asked for with: a prop no widget has, so the registry's own refusal lists the ones it has.
const PROBE_PROP: &str = "argument_probe_that_no_widget_has";

// ── the request ──────────────────────────────────────────────────────────────────────────────────

/// **What an edit does**: each is one `blueprint_model::yaml_surgery` call, or `create`.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// A scalar, keeping its kind: `value`.
    Set,
    /// One value of any shape: `text` (YAML), or `value`.
    Replace,
    /// An item at the end of the sequence at `at`: `text` (YAML).
    AddItem,
    /// Item `index` of the sequence at `at`.
    RemoveItem,
    /// An entry at the end of the mapping at `at`: `text` (`key: value`), or `key` and `value`.
    AddEntry,
    /// An entry of the mapping at `at`, replaced or added: `text`, or `key` and `value`.
    SetEntry,
    /// The entry `key` of the mapping at `at`.
    RemoveEntry,
    /// A new file, only under `src/views/` or `src/words/`: `text` is the whole file.
    Create,
}

/// **What a node must be for an edit to go to it**, checked before anything is written.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// The node's `id`.
    #[serde(default)]
    pub id: Option<String>,
    /// The node's `widget`.
    #[serde(default)]
    pub widget: Option<String>,
}

/// **One edit.**
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub op: Op,
    /// Where: the walk's path (`root.children[2].class`, `words.title`, `rules['.chrome-chip'].fill`), or `#<id>.<field>`, the node of the
    /// view whose `id` is that name. Not used by `create`.
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub expect: Option<Expect>,
}

/// **One file's edits.**
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileChange {
    /// The chrome file, relative to `crates/bevy_dark_factory/`: `src/words/reload.yaml`.
    pub file: String,
    pub edits: Vec<Edit>,
    /// The file's revision as `editor_state` gave it; the patch is refused when the file moved since.
    #[serde(default)]
    pub if_revision: Option<u64>,
}

/// **The parameters of `editor/patch`**: one file (`file` and `edits`), or several that are written all or none (`changes`).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PatchParams {
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub edits: Option<Vec<Edit>>,
    #[serde(default)]
    pub changes: Option<Vec<FileChange>>,
    /// Answer the verdict without writing.
    #[serde(default)]
    pub dry_run: Option<bool>,
    /// For the single-file form: the file's revision as `editor_state` gave it.
    #[serde(default)]
    pub if_revision: Option<u64>,
}

/// **The parameters of `editor/undo`.**
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UndoParams {
    /// The patch to undo; the newest when absent.
    #[serde(default)]
    pub patch_id: Option<u64>,
    /// The revision of the patch's file as `editor_state` gave it; refused when the file moved since.
    #[serde(default)]
    pub if_revision: Option<u64>,
}

/// **The parameters of `editor/state`.**
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StateParams {
    /// `widgets`, `verbs`, `sources`, `marks` or `words`: the registry's names with their argument names.
    #[serde(default)]
    pub list: Option<String>,
    /// Only the names of this area (`reload`).
    #[serde(default)]
    pub area: Option<String>,
}

// ── a refusal ────────────────────────────────────────────────────────────────────────────────────

/// **Why a patch was refused**, in the shape the answer has (C7): the kind says what to do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub kind: &'static str,
    pub file: String,
    /// The path of the edit, or of the node the reader named.
    pub path: Option<String>,
    /// The line of the text the patch would have written (or of the file, for a refusal about it).
    pub line: Option<usize>,
    pub reason: String,
    /// At most [`CANDIDATES_KEPT`] nearest valid names.
    pub candidates: Vec<String>,
}

impl Refused {
    fn new(kind: &'static str, file: &str, reason: impl Into<String>) -> Refused {
        Refused { kind, file: file.to_owned(), path: None, line: None, reason: reason.into(), candidates: Vec::new() }
    }

    fn at(mut self, path: &str) -> Refused {
        self.path = Some(path.to_owned());
        self
    }

    fn on_line(mut self, line: Option<usize>) -> Refused {
        self.line = line;
        self
    }

    fn naming(mut self, candidates: Vec<String>) -> Refused {
        self.candidates = candidates;
        self.candidates.truncate(CANDIDATES_KEPT);
        self
    }

    /// **What to do next**, by kind.
    fn next(&self) -> String {
        match self.kind {
            "parse" => "fix the text the reason names and send the edit again; nothing was written".to_owned(),
            "unknown_widget" | "unknown_prop" => "use a name from `candidates`, or read the registered ones with editor_state {list: \"widgets\"}; nothing was written".to_owned(),
            "unknown_word" => "add the word to its words file in the same patch (`changes`), or use a name from `candidates`; editor_state {list: \"words\"} lists them".to_owned(),
            "unknown_source" | "unknown_verb" => "a view names only its own area's and `common_` sources and verbs: use a name from `candidates` (editor_state {list: \"sources\"} or {list: \"verbs\"})".to_owned(),
            "literal_text" => "write the text as a word in the area's words file (`add_entry` under `words`) and bind it with `!Word`".to_owned(),
            "class_scope" => "a class is `chrome-*` or the view's own `<area>-*`: use a name from `candidates` or add a rule for it in the style sheet".to_owned(),
            "path_not_found" => "use a path from `candidates`; editor_tree and editor_inspect name the file, line and path of what is drawn".to_owned(),
            "stale_expect" => "read the file again (editor_state, editor_tree) and send the edit against what is there now".to_owned(),
            "binary_file" => "a binary chrome file is written by its tool (tools/ui/make_icons.py); run the tool, then editor_relaunch".to_owned(),
            "compiled_source" => "start the editor with the editor_dev build from its source checkout: this one has no checkout to write to".to_owned(),
            "needs_rust" => "add it in the area's plugin (a source, a verb or a widget is registered in Rust), build with `cargo build -p bevy_dark_factory --features bevy_dark_factory/editor_dev`, run editor_relaunch, then send the edit again".to_owned(),
            _ => "read the reason".to_owned(),
        }
    }

    /// The answer's JSON: the file's SHA-256 is the proof that nothing was written.
    fn json(&self, files: &ChromeFiles) -> Value {
        json!({
            "verdict": "refused",
            "written": false,
            "kind": self.kind,
            "file": self.file,
            "path": self.path,
            "line": self.line,
            "reason": self.reason,
            "candidates": self.candidates,
            "file_sha256": files.bytes(&self.file).map(sha256_hex),
            "next": self.next(),
        })
    }
}

/// **The `n` names of `names` nearest to `name`**, by edit distance, nearest first; ties in order.
fn nearest(name: &str, names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut scored: Vec<(usize, String)> = names.into_iter().map(|n| (edit_distance(name, &n), n)).collect();
    scored.sort();
    scored.dedup();
    scored.into_iter().take(CANDIDATES_KEPT).map(|(_, n)| n).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if ca == *cb { diagonal } else { 1 + diagonal.min(above).min(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()]
}

// ── the journal ──────────────────────────────────────────────────────────────────────────────────

/// **One path a patch wrote, and what stood there after it**: `None` is "the path is absent".
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Written {
    pub at: String,
    pub value: Option<Value>,
}

/// **One file of one patch, as undo needs it.**
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct UndoEntry {
    pub patch_id: u64,
    pub path: String,
    /// The file's whole text before the patch; empty for a file the patch created.
    pub before_text: String,
    /// Whether the patch made the file.
    #[serde(default)]
    pub created: bool,
    pub written: Vec<Written>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JournalFile {
    version: u32,
    entries: Vec<UndoEntry>,
}

/// **The undo journal**, read from its file on first use and written whole after every change.
#[derive(Resource, Default, Debug)]
pub struct PatchJournal {
    entries: Vec<UndoEntry>,
    from: Option<PathBuf>,
}

impl PatchJournal {
    /// **Open the journal at `path`** (once; again when the path changes): a file that does not read is refused by name, never replaced.
    fn open(&mut self, path: &Path) -> Result<(), String> {
        if self.from.as_deref() == Some(path) {
            return Ok(());
        }
        self.entries = match std::fs::read_to_string(path) {
            Ok(text) => {
                let file: JournalFile = yaml::from_str(&text, &path.display().to_string()).map_err(|p| p.line())?;
                if file.version != JOURNAL_VERSION {
                    return Err(format!("{}: version {} is not the {JOURNAL_VERSION} this build reads", path.display(), file.version));
                }
                file.entries
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        self.from = Some(path.to_owned());
        Ok(())
    }

    fn next_id(&self) -> u64 {
        self.entries.iter().map(|e| e.patch_id).max().unwrap_or(0) + 1
    }

    /// Write the journal, keeping the newest [`JOURNAL_KEPT`] patches.
    fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.from.clone() else { return Err("the journal has no file".to_owned()) };
        let mut ids: Vec<u64> = self.entries.iter().map(|e| e.patch_id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() > JOURNAL_KEPT {
            let floor = ids[ids.len() - JOURNAL_KEPT];
            self.entries.retain(|e| e.patch_id >= floor);
        }
        let text = yaml::to_string(&JournalFile { version: JOURNAL_VERSION, entries: self.entries.clone() }).map_err(|p| p.line())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        blueprint_model::atomic_file::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The journal's file: beside the user's settings file.
fn journal_path(world: &World) -> Result<PathBuf, String> {
    world
        .get_resource::<crate::settings::UserSettingsFile>()
        .and_then(|file| file.0.parent())
        .map(|dir| dir.join(JOURNAL_FILE))
        .ok_or_else(|| "this editor has no settings folder, so it has nowhere to keep an undo journal and writes nothing it could not undo".to_owned())
}

// ── reading a text by path ───────────────────────────────────────────────────────────────────────

/// **The value at `at` in `text`**, or `None` when the path is not there (or the text does not read).
fn value_at(text: &str, at: &str) -> Option<Value> {
    let json = yaml::to_json(text, "").ok()?;
    value_at_json(&json, at).cloned()
}

/// **The path of the view node whose `id` is `id`**, found in the text now.
fn find_id(value: &Value, path: &str, id: &str) -> Option<String> {
    match value {
        Value::Object(map) => {
            if map.get("id").and_then(Value::as_str) == Some(id) && map.contains_key("widget") {
                return Some(path.to_owned());
            }
            map.iter().find_map(|(key, child)| find_id(child, &yaml::key_path(path, key), id))
        }
        Value::Array(items) => items.iter().enumerate().find_map(|(index, child)| find_id(child, &yaml::index_path(path, index), id)),
        _ => None,
    }
}

/// Every `id` of the view nodes in `value`.
fn ids_of(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let (Some(id), true) = (map.get("id").and_then(Value::as_str), map.contains_key("widget")) {
                out.push(id.to_owned());
            }
            map.values().for_each(|child| ids_of(child, out));
        }
        Value::Array(items) => items.iter().for_each(|child| ids_of(child, out)),
        _ => {}
    }
}

/// **The line of `path` in `text`, or of its nearest ancestor that has one.**
fn line_near(text: &str, path: &str) -> Option<usize> {
    let lines = yaml::lines(text);
    let mut at = path;
    loop {
        if let Some(line) = lines.get(at) {
            return Some(*line);
        }
        at = yaml::parent_path(at)?;
    }
}

/// **A surgery refusal as a patch refusal**: a path the file lacks is `path_not_found` with its nearest paths, anything else `parse`.
fn from_problem(file: &str, text: &str, at: &str, problem: &Problem) -> Refused {
    let reason = problem.line();
    let line = problem.where_.as_ref().and_then(|w| w.line).or_else(|| line_near(text, at));
    if reason.contains("is not in this file") {
        let known = yaml::lines(text).into_keys().filter(|p| !p.is_empty());
        return Refused::new("path_not_found", file, reason).at(at).on_line(line).naming(nearest(at, known));
    }
    Refused::new("parse", file, reason).at(at).on_line(line)
}

// ── one file's plan ──────────────────────────────────────────────────────────────────────────────

/// **What a patch will do to one file**, made and checked before anything is written.
#[derive(Clone, Debug)]
struct Plan {
    path: String,
    before: String,
    after: String,
    created: bool,
    written: Vec<Written>,
    line: Option<usize>,
}

/// **Whether `path` may be patched at all**, or the refusal.
fn check_path(files: &ChromeFiles, path: &str, creating: bool) -> Result<(), Refused> {
    if path.is_empty() || path.starts_with('/') || path.contains("..") || path.contains('\\') {
        return Err(Refused::new("path_not_found", path, format!("`{path}` is not a chrome file: a path is relative to crates/bevy_dark_factory/")));
    }
    let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    if BINARY_EXTENSIONS.contains(&ext) {
        return Err(Refused::new("binary_file", path, "a binary chrome file is written by its tool (tools/ui/make_icons.py)"));
    }
    if creating {
        let allowed = CREATE_DIRS.iter().any(|dir| path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/') && !rest[1..].contains('/')));
        if !allowed || ext != "yaml" {
            return Err(Refused::new("path_not_found", path, format!("a new file is made only as `{}/<name>.yaml` or `{}/<name>.yaml`", CREATE_DIRS[0], CREATE_DIRS[1])));
        }
        if files.bytes(path).is_some() {
            return Err(Refused::new("path_not_found", path, format!("{path} exists: edit it with set, replace or add_entry; `create` makes only a new file")));
        }
        return Ok(());
    }
    if files.bytes(path).is_none() {
        let known = files.paths_under("src").chain(files.paths_under("assets")).chain(files.paths_under("guides")).map(str::to_owned);
        return Err(Refused::new("path_not_found", path, format!("{path} is not a chrome file")).naming(nearest(path, known)));
    }
    if !LIVE_DIRS.iter().any(|dir| path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))) {
        return Err(Refused::new(
            "needs_rust",
            path,
            format!("{path} is read from the compiled copy: no reader follows it live yet, so a change reaches the editor only in a new build"),
        ));
    }
    Ok(())
}

/// **The path an edit names**, with `#<id>.<field>` resolved against `text` now.
fn resolve_at(file: &str, text: &str, at: &str) -> Result<String, Refused> {
    let Some(rest) = at.strip_prefix('#') else { return Ok(at.to_owned()) };
    let (id, field) = match rest.split_once('.') {
        Some((id, field)) => (id, Some(field)),
        None => (rest, None),
    };
    let json = yaml::to_json(text, file).map_err(|p| Refused::new("parse", file, p.line()))?;
    let Some(node) = find_id(&json, "", id) else {
        let mut ids = Vec::new();
        ids_of(&json, &mut ids);
        return Err(Refused::new("path_not_found", file, format!("no node of {file} has the id `{id}`")).at(at).naming(nearest(id, ids)));
    };
    Ok(match field {
        Some(field) if field.starts_with('[') => format!("{node}{field}"),
        Some(field) => format!("{node}.{field}"),
        None => node,
    })
}

/// **Check the node `at` is (or lies in) against `expect`.**
fn check_expect(file: &str, text: &str, at: &str, expect: &Expect) -> Result<(), Refused> {
    let json = yaml::to_json(text, file).map_err(|p| Refused::new("parse", file, p.line()))?;
    let mut path = Some(at);
    let mut node = None;
    while let Some(here) = path {
        if let Some(Value::Object(map)) = value_at_json(&json, here)
            && map.contains_key("widget")
        {
            node = Some((here.to_owned(), map));
            break;
        }
        path = yaml::parent_path(here);
    }
    let Some((node_path, map)) = node else {
        return Err(Refused::new("stale_expect", file, format!("`{at}` is not in a view node, so `expect` has no node to check")).at(at));
    };
    let widget = map.get("widget").and_then(Value::as_str).unwrap_or_default();
    let id = map.get("id").and_then(Value::as_str);
    let wrong_widget = expect.widget.as_deref().is_some_and(|want| want != widget);
    let wrong_id = expect.id.as_deref().is_some_and(|want| Some(want) != id);
    if wrong_widget || wrong_id {
        let mut ids = Vec::new();
        ids_of(&json, &mut ids);
        return Err(Refused::new(
            "stale_expect",
            file,
            format!("`{node_path}` is a `{widget}` with id {}, and the edit expected {}", id.map_or("none".to_owned(), |i| format!("`{i}`")), describe_expect(expect)),
        )
        .at(&node_path)
        .on_line(line_near(text, &node_path))
        .naming(nearest(expect.id.as_deref().unwrap_or_default(), ids)));
    }
    Ok(())
}

fn value_at_json<'a>(json: &'a Value, at: &str) -> Option<&'a Value> {
    let mut here = json;
    for (_, step) in yaml::segments(at)? {
        here = match (step, here) {
            (Segment::Key(key), Value::Object(map)) => map.get(&key)?,
            (Segment::Index(index), Value::Array(items)) => items.get(index)?,
            _ => return None,
        };
    }
    Some(here)
}

fn describe_expect(expect: &Expect) -> String {
    let mut parts = Vec::new();
    if let Some(id) = &expect.id {
        parts.push(format!("id `{id}`"));
    }
    if let Some(widget) = &expect.widget {
        parts.push(format!("widget `{widget}`"));
    }
    parts.join(" and ")
}

/// **A JSON scalar as the leaf a surgery `set` takes.**
fn leaf_of(file: &str, at: &str, value: &Value) -> Result<Leaf, Refused> {
    match value {
        Value::String(s) => Ok(Leaf::Str(s.clone())),
        Value::Bool(b) => Ok(Leaf::Bool(*b)),
        Value::Null => Ok(Leaf::Null),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Ok(Leaf::Int(i)),
            None => n.as_f64().map(Leaf::Float).ok_or_else(|| Refused::new("parse", file, format!("{n} is not a number a file holds")).at(at)),
        },
        other => Err(Refused::new("parse", file, format!("`set` writes one scalar, and {other} is a list or a mapping: use `replace`")).at(at)),
    }
}

/// **The `key: value` text of an entry**, from `text`, or from `key` and `value`.
fn entry_text(file: &str, at: &str, edit: &Edit) -> Result<String, Refused> {
    if let Some(text) = &edit.text {
        return Ok(text.clone());
    }
    let (Some(key), Some(value)) = (&edit.key, &edit.value) else {
        return Err(Refused::new("parse", file, "an entry is `text` (`key: value`), or `key` and `value`").at(at));
    };
    let key = serde_json::to_string(key).map_err(|e| Refused::new("parse", file, e.to_string()).at(at))?;
    Ok(format!("{key}: {value}"))
}

/// The key a `key: value` entry text starts with, unquoted.
fn key_of_entry(text: &str) -> Option<String> {
    let (key, _) = text.trim_start().split_once(':')?;
    let key = key.trim();
    let unquoted = key.strip_prefix('\'').and_then(|k| k.strip_suffix('\'')).or_else(|| key.strip_prefix('"').and_then(|k| k.strip_suffix('"'))).unwrap_or(key);
    (!unquoted.is_empty()).then(|| unquoted.to_owned())
}

/// **Apply one edit to `text`**, recording the path it wrote.
fn apply(file: &str, text: &str, edit: &Edit, written: &mut Vec<String>) -> Result<String, Refused> {
    let need_at = || edit.at.as_deref().ok_or_else(|| Refused::new("parse", file, format!("`{:?}` needs `at`", edit.op)));
    let at = match edit.op {
        Op::Create => String::new(),
        _ => resolve_at(file, text, need_at()?)?,
    };
    if let Some(expect) = &edit.expect {
        check_expect(file, text, &at, expect)?;
    }
    let fail = |problem: Problem| from_problem(file, text, &at, &problem);
    let missing = |what: &str| Refused::new("parse", file, format!("`{:?}` needs {what}", edit.op)).at(&at);
    match edit.op {
        Op::Create => Err(Refused::new("parse", file, "`create` is the first edit of a new file")),
        Op::Set => {
            let value = edit.value.as_ref().ok_or_else(|| missing("`value`"))?;
            let out = yaml_surgery::set(text, &at, leaf_of(file, &at, value)?, None).map_err(fail)?;
            written.push(at);
            Ok(out)
        }
        Op::Replace => {
            let body = match (&edit.text, &edit.value) {
                (Some(text), _) => text.clone(),
                (None, Some(value)) => value.to_string(),
                (None, None) => return Err(missing("`text` or `value`")),
            };
            let (out, _old) = yaml_surgery::replace_value(text, &at, &body).map_err(fail)?;
            written.push(at);
            Ok(out)
        }
        Op::AddItem => {
            let item = edit.text.clone().or_else(|| edit.value.as_ref().map(Value::to_string)).ok_or_else(|| missing("`text` or `value`"))?;
            let at_index = value_at(text, &at).and_then(|v| v.as_array().map(Vec::len));
            let out = yaml_surgery::add_item(text, &at, &item).map_err(fail)?;
            written.push(yaml::index_path(&at, at_index.unwrap_or_default()));
            Ok(out)
        }
        Op::RemoveItem => {
            let index = edit.index.ok_or_else(|| missing("`index`"))?;
            let out = yaml_surgery::remove_item(text, &at, index).map_err(fail)?;
            written.push(at);
            Ok(out)
        }
        Op::AddEntry | Op::SetEntry => {
            let entry = entry_text(file, &at, edit)?;
            let key = key_of_entry(&entry).ok_or_else(|| missing("an entry that is `key: value`"))?;
            let out = if edit.op == Op::AddEntry { yaml_surgery::add_entry(text, &at, &entry) } else { yaml_surgery::set_entry(text, &at, &entry) }.map_err(fail)?;
            written.push(yaml::key_path(&at, &key));
            Ok(out)
        }
        Op::RemoveEntry => {
            let key = edit.key.as_deref().ok_or_else(|| missing("`key`"))?;
            let out = yaml_surgery::remove_entry(text, &at, key).map_err(fail)?;
            written.push(yaml::key_path(&at, key));
            Ok(out)
        }
    }
}

/// **Make the plan of one file**: its new text, and what each edit wrote.
fn plan_file(files: &ChromeFiles, change: &FileChange) -> Result<Plan, Refused> {
    let path = change.file.as_str();
    if change.edits.is_empty() {
        return Err(Refused::new("parse", path, "a file's `edits` is empty: there is nothing to write"));
    }
    let creating = change.edits[0].op == Op::Create;
    check_path(files, path, creating)?;
    if let Some(revision) = change.if_revision
        && files.revision(path) != revision
    {
        return Err(Refused::new("stale_expect", path, format!("{path} is at revision {}, and the patch was made against revision {revision}", files.revision(path))));
    }
    let before = if creating { String::new() } else { files.text(path).map_err(|reason| Refused::new("parse", path, reason))?.to_owned() };
    let mut text = before.clone();
    let mut paths: Vec<String> = Vec::new();
    for (index, edit) in change.edits.iter().enumerate() {
        if edit.op == Op::Create {
            if index != 0 {
                return Err(Refused::new("parse", path, "`create` is the first edit of a new file"));
            }
            text = edit.text.clone().ok_or_else(|| Refused::new("parse", path, "`create` needs `text`: the whole file"))?;
            continue;
        }
        text = apply(path, &text, edit, &mut paths)?;
    }
    let written: Vec<Written> = paths.into_iter().map(|at| Written { value: value_at(&text, &at), at }).collect();
    let line = written.first().and_then(|w| line_near(&text, &w.at));
    Ok(Plan { path: path.to_owned(), before, after: text, created: creating, written, line })
}

// ── checking the new text with the file kind's own reader ────────────────────────────────────────

/// What a patch's checks read from the world.
struct Readers<'w> {
    files: &'w ChromeFiles,
    words: &'w Words,
    required_words: Option<&'w RequiredWords>,
    required_timings: Option<&'w crate::style::RequiredTimings>,
    registry: &'w ViewRegistry,
}

/// **The refusal a view's problems make**, with the kind that says what to do next.
fn view_refusal(file: &str, refusal: &crate::view_host::ViewRefusal) -> Refused {
    let Some(problem) = refusal.problems.first() else {
        return Refused::new("parse", file, refusal.reason.clone()).on_line(refusal.line);
    };
    let message = problem.message.as_str();
    let kind = if message.starts_with("no widget") {
        "unknown_widget"
    } else if message.starts_with("no source") || message.starts_with("no verb") {
        "needs_rust"
    } else if message.starts_with("no word") || message.contains("no word `") {
        "unknown_word"
    } else if message.contains("literal text") {
        "literal_text"
    } else if message.starts_with("class `") {
        "class_scope"
    } else if message.starts_with("source `") {
        "unknown_source"
    } else if message.starts_with("verb `") {
        "unknown_verb"
    } else if problem.path.contains(".props") || message.starts_with("no mark") || message.starts_with("no data mark") || message.contains("takes no") || message.contains("needs a text") {
        "unknown_prop"
    } else {
        "parse"
    };
    let candidates = if problem.nearest.is_empty() { problem.valid.clone() } else { problem.nearest.clone() };
    Refused::new(kind, file, refusal.reason.clone()).at(&problem.path).on_line(refusal.line).naming(candidates)
}

/// **Check every file of the plan with its kind's reader**, with the views read against the words the set would leave.
fn check_plans(readers: &Readers, plans: &[Plan]) -> Result<(), Refused> {
    // The words of the set, laid over the words in use: a view is checked against what would be in use after the write.
    let mut words_after = view_words_of(readers.words);
    let mut words_touched = false;
    for plan in plans.iter().filter(|p| p.path.starts_with(WORDS_DIR)) {
        let empty = RequiredWords::default();
        let entries = readers.words.check_file(&plan.path, &plan.after, readers.required_words.unwrap_or(&empty)).map_err(|refusal| {
            let kind = if refusal.reason.contains("required word") { "unknown_word" } else { "parse" };
            Refused::new(kind, &plan.path, refusal.reason).on_line(refusal.line)
        })?;
        let area_prefix = format!("{}.", plan.path.strip_prefix(WORDS_DIR).and_then(|r| r.strip_prefix('/')).and_then(|r| r.strip_suffix(".yaml")).unwrap_or_default());
        words_after.retain(|name, _| !name.starts_with(&area_prefix));
        words_after.extend(entries);
        words_touched = true;
    }
    let words_after = ViewWords(words_after);
    for plan in plans {
        let path = plan.path.as_str();
        if path.starts_with("src/style") {
            crate::style::check_layer(readers.files, readers.required_timings, path, &plan.after).map_err(|(line, reason)| Refused::new("parse", path, reason).on_line(line))?;
        } else if path.starts_with("src/defaults") {
            if let Some(Err(refusal)) = crate::chrome_defaults::check(path, &plan.after) {
                return Err(Refused::new("parse", path, refusal.reason).on_line(refusal.line));
            }
        } else if path.starts_with(VIEWS_DIR) {
            read_view(path, &plan.after, readers.registry, &words_after).map_err(|refusal| view_refusal(path, &refusal))?;
        }
    }
    // A words file that drops a word a view draws would leave that view refused: the patch that does it is refused, naming the view.
    if words_touched {
        let now = ViewWords(view_words_of(readers.words));
        for path in readers.files.paths_under(VIEWS_DIR).filter(|p| !plans.iter().any(|plan| plan.path == *p)) {
            let Ok(text) = readers.files.text(path) else { continue };
            if read_view(path, text, readers.registry, &now).is_ok()
                && let Err(refusal) = read_view(path, text, readers.registry, &words_after)
            {
                let mut refused = view_refusal(path, &refusal);
                refused.reason = format!("the patch leaves {path} refused: {}", refusal.reason);
                return Err(refused);
            }
        }
    }
    Ok(())
}

// ── a diff ───────────────────────────────────────────────────────────────────────────────────────

/// **What moved in one file**: the lines between the common head and the common tail, each side capped at [`DIFF_LINES_KEPT`].
fn diff_of(plan: &Plan) -> Value {
    let before: Vec<&str> = plan.before.lines().collect();
    let after: Vec<&str> = plan.after.lines().collect();
    let head = before.iter().zip(&after).take_while(|(a, b)| a == b).count();
    let tail = before[head..].iter().rev().zip(after[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let removed: Vec<&str> = before[head..before.len() - tail].iter().take(DIFF_LINES_KEPT).copied().collect();
    let added: Vec<&str> = after[head..after.len() - tail].iter().take(DIFF_LINES_KEPT).copied().collect();
    json!({"file": plan.path, "line": head + 1, "removed": removed, "added": added})
}

// ── the commands ─────────────────────────────────────────────────────────────────────────────────

/// The checkout the chrome is read from, or the refusal of every patch to a compiled copy.
fn checkout_of(files: &ChromeFiles, file: &str) -> Result<PathBuf, Refused> {
    match files.source() {
        ChromeSource::Checkout(root) => Ok(root.join(CRATE_DIR)),
        ChromeSource::Compiled => Err(Refused::new("compiled_source", file, "development mode reads no checkout")),
    }
}

/// **Hand `bytes` to the table and say so**, so the readers decide the revision in the next frame.
fn hand_over(world: &mut World, path: &str, bytes: Vec<u8>, patch_id: u64) -> Option<u64> {
    let revision = world.resource_mut::<ChromeFiles>().replace(path, bytes)?;
    world.write_message(ChromeFileChanged { path: path.to_owned(), revision, cause: ChromeCause::AgentPatch(patch_id) });
    Some(revision)
}

/// **`editor/patch`**: check, then write all or none, then answer `pending` with each file's revision.
pub fn patch(world: &mut World, p: &PatchParams) -> Result<Value, String> {
    let changes: Vec<FileChange> = match (&p.file, &p.edits, &p.changes) {
        (Some(file), Some(edits), None) => vec![FileChange { file: file.clone(), edits: edits.clone(), if_revision: p.if_revision }],
        (None, None, Some(changes)) if p.if_revision.is_none() && !changes.is_empty() => changes.clone(),
        (None, None, Some(_)) if p.if_revision.is_some() => return Err("`if_revision` goes inside each of `changes`, beside its `file`".to_owned()),
        _ => return Err("a patch is `file` and `edits`, or `changes: [{file, edits}]`".to_owned()),
    };
    let dry_run = p.dry_run.unwrap_or(false);
    let answer = |world: &World, refusal: Refused| -> Result<Value, String> { Ok(refusal.json(world.resource::<ChromeFiles>())) };
    let root = match checkout_of(world.resource::<ChromeFiles>(), &changes[0].file) {
        Ok(root) => root,
        Err(refusal) => return answer(world, refusal),
    };
    let journal_at = journal_path(world)?;
    let mut plans = Vec::with_capacity(changes.len());
    for change in &changes {
        match plan_file(world.resource::<ChromeFiles>(), change) {
            Ok(plan) => plans.push(plan),
            Err(refusal) => return answer(world, refusal),
        }
    }
    {
        let readers = Readers {
            files: world.resource::<ChromeFiles>(),
            words: world.get_resource::<Words>().ok_or("this editor has no words")?,
            required_words: world.get_resource::<RequiredWords>(),
            required_timings: world.get_resource::<crate::style::RequiredTimings>(),
            registry: world.get_resource::<ViewRegistry>().ok_or("this editor has no view registry")?,
        };
        if let Err(refusal) = check_plans(&readers, &plans) {
            return answer(world, refusal);
        }
    }
    let moved: Vec<&Plan> = plans.iter().filter(|plan| plan.after != plan.before).collect();
    let diff: Vec<Value> = moved.iter().map(|plan| diff_of(plan)).collect();
    if moved.is_empty() {
        return Ok(json!({"verdict": "unchanged", "written": false, "files": plans.iter().map(|p| json!({"file": p.path, "revision": world.resource::<ChromeFiles>().revision(&p.path)})).collect::<Vec<_>>()}));
    }
    if dry_run {
        return Ok(json!({"verdict": "applied", "written": false, "dry_run": true, "files": moved.iter().map(|p| json!({"file": p.path, "line": p.line})).collect::<Vec<_>>(), "diff": diff}));
    }
    // **The journal is written before the files**: a patch that cannot be undone is not made.
    let mut journal = world.remove_resource::<PatchJournal>().unwrap_or_default();
    let opened = journal.open(&journal_at);
    let patch_id = journal.next_id();
    let result = opened.and_then(|()| {
        journal.entries.extend(moved.iter().map(|plan| UndoEntry {
            patch_id,
            path: plan.path.clone(),
            before_text: plan.before.clone(),
            created: plan.created,
            written: plan.written.clone(),
        }));
        journal.save()
    });
    if let Err(reason) = result {
        journal.entries.retain(|e| e.patch_id != patch_id);
        world.insert_resource(journal);
        return Err(format!("the undo journal cannot be written, so nothing was patched: {reason}"));
    }
    let mut written: Vec<&Plan> = Vec::new();
    let mut failure = None;
    for plan in &moved {
        let target = root.join(&plan.path);
        let put = target.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| blueprint_model::atomic_file::write(&target, &plan.after));
        match put {
            Ok(()) => written.push(plan),
            Err(e) => {
                failure = Some(format!("{}: {e}", target.display()));
                break;
            }
        }
    }
    if let Some(reason) = failure {
        // All or none: what was written goes back, and the journal forgets the patch.
        for plan in written {
            let target = root.join(&plan.path);
            let _ = if plan.created { std::fs::remove_file(&target) } else { blueprint_model::atomic_file::write(&target, &plan.before) };
        }
        journal.entries.retain(|e| e.patch_id != patch_id);
        let _ = journal.save();
        world.insert_resource(journal);
        return Err(format!("the patch was not written and nothing changed: {reason}"));
    }
    world.insert_resource(journal);
    let mut files = Vec::new();
    for plan in &moved {
        let revision = hand_over(world, &plan.path, plan.after.clone().into_bytes(), patch_id).ok_or_else(|| format!("{} was written and the table already held those bytes", plan.path))?;
        files.push(json!({"file": plan.path, "revision": revision, "line": plan.line}));
    }
    Ok(json!({
        "patch_id": patch_id,
        "verdict": "pending",
        "written": true,
        "file": moved[0].path,
        "line": moved[0].line,
        "files": files,
        "diff": diff,
    }))
}

/// **`editor/undo`**: put a patch's files back, unless what the patch wrote has moved.
pub fn undo(world: &mut World, p: &UndoParams) -> Result<Value, String> {
    let journal_at = journal_path(world)?;
    let mut journal = world.remove_resource::<PatchJournal>().unwrap_or_default();
    let result = undo_with(world, &mut journal, &journal_at, p);
    world.insert_resource(journal);
    result
}

fn undo_with(world: &mut World, journal: &mut PatchJournal, journal_at: &Path, p: &UndoParams) -> Result<Value, String> {
    journal.open(journal_at)?;
    let Some(patch_id) = p.patch_id.or_else(|| journal.entries.iter().map(|e| e.patch_id).max()) else {
        return Err("there is no patch to undo: the journal is empty".to_owned());
    };
    let entries: Vec<UndoEntry> = journal.entries.iter().filter(|e| e.patch_id == patch_id).cloned().collect();
    if entries.is_empty() {
        return Err(format!("patch {patch_id} is not in the journal (it keeps the newest {JOURNAL_KEPT})"));
    }
    let root = match checkout_of(world.resource::<ChromeFiles>(), &entries[0].path) {
        Ok(root) => root,
        Err(refusal) => return Ok(refusal.json(world.resource::<ChromeFiles>())),
    };
    let refuse = |world: &World, refusal: Refused| -> Result<Value, String> { Ok(refusal.json(world.resource::<ChromeFiles>())) };
    for entry in &entries {
        let files = world.resource::<ChromeFiles>();
        if let Some(revision) = p.if_revision
            && files.revision(&entry.path) != revision
        {
            return refuse(world, Refused::new("stale_expect", &entry.path, format!("{} is at revision {}, and the undo was made against revision {revision}", entry.path, files.revision(&entry.path))));
        }
        let Ok(now) = files.text(&entry.path) else {
            return refuse(world, Refused::new("path_not_found", &entry.path, format!("{} is no longer in the checkout", entry.path)));
        };
        if entry.created {
            return refuse(
                world,
                Refused::new("stale_expect", &entry.path, format!("patch {patch_id} made {}: a file it created is removed by hand (`git rm`), not by undo", entry.path)),
            );
        }
        for written in &entry.written {
            let held = value_at(now, &written.at);
            if held != written.value {
                return refuse(
                    world,
                    Refused::new(
                        "stale_expect",
                        &entry.path,
                        format!(
                            "`{}` is not what patch {patch_id} wrote: it holds {} now, and undo would overwrite that",
                            written.at,
                            held.map_or("nothing".to_owned(), |v| v.to_string())
                        ),
                    )
                    .at(&written.at)
                    .on_line(line_near(now, &written.at)),
                );
            }
        }
    }
    let undo_id = journal.next_id().max(patch_id + 1);
    let mut files = Vec::new();
    let mut put: Vec<(PathBuf, String)> = Vec::new();
    for entry in &entries {
        let target = root.join(&entry.path);
        let now = world.resource::<ChromeFiles>().text(&entry.path).map(str::to_owned).unwrap_or_default();
        if let Err(e) = blueprint_model::atomic_file::write(&target, &entry.before_text) {
            for (back, text) in put {
                let _ = blueprint_model::atomic_file::write(&back, text);
            }
            return Err(format!("{}: {e}; nothing was restored", target.display()));
        }
        put.push((target, now));
    }
    journal.entries.retain(|e| e.patch_id != patch_id);
    journal.save()?;
    for entry in &entries {
        let revision = hand_over(world, &entry.path, entry.before_text.clone().into_bytes(), undo_id);
        files.push(json!({"file": entry.path, "revision": revision.unwrap_or_else(|| world.resource::<ChromeFiles>().revision(&entry.path))}));
    }
    Ok(json!({"restored": entries[0].path, "files": files, "undone": patch_id, "verdict": "pending"}))
}

/// **The outcome as a word**, for `editor/state`.
fn outcome_word(outcome: &ChromeOutcome) -> &'static str {
    match outcome {
        ChromeOutcome::Applied => "applied",
        ChromeOutcome::Unchanged => "unchanged",
        ChromeOutcome::Refused { .. } => "refused",
    }
}

/// **The names of widget `name`'s arguments**, asked of the registry itself: its refusal of an argument no widget has lists the ones it
/// has (serde's `unknown field, expected one of ...`), so no second list is kept.
fn widget_arguments(registry: &ViewRegistry, words: &ViewWords, name: &str) -> Vec<String> {
    let mut props = Map::new();
    props.insert(PROBE_PROP.to_owned(), Value::Null);
    let def = ViewDef { version: bevy_gooey::view::VIEW_VERSION, root: ViewNode { widget: name.to_owned(), props, ..default() }, requires: Vec::new() };
    let problems: Vec<ViewProblem> = bevy_gooey::check(&def, registry, words);
    let Some(message) = problems.into_iter().map(|p| p.message).find(|m| m.contains(PROBE_PROP)) else { return Vec::new() };
    message
        .split_once("expected")
        .map(|(_, list)| list.split('`').skip(1).step_by(2).map(str::to_owned).collect())
        .unwrap_or_default()
}

/// **`editor/state`**: each chrome file's latest verdict, whether the binary on disk is newer, and (with `list`) the registry's names.
pub fn state(world: &mut World, p: &StateParams) -> Result<Value, String> {
    if let Some(list) = &p.list {
        return names(world, list, p.area.as_deref());
    }
    let files = world.resource::<ChromeFiles>();
    let verdicts = world.resource::<ChromeVerdicts>();
    let listed: Vec<Value> = verdicts
        .paths()
        .filter_map(|path| {
            let verdict = verdicts.latest(path)?;
            let mut entry = json!({
                "path": path,
                "revision": verdict.revision,
                "current_revision": files.revision(path),
                "outcome": outcome_word(&verdict.outcome),
                "at_ms": verdict.at_ms,
                "live_sha": verdict.live_sha,
            });
            if let ChromeOutcome::Refused { reason, line, waiting_on } = &verdict.outcome {
                entry["reason"] = json!(reason);
                entry["line"] = json!(line);
                entry["waiting_on"] = json!(waiting_on);
            }
            Some(entry)
        })
        .collect();
    let (binary_newer, binary_age_s) = binary_state(world);
    let mut answer = json!({
        "source": files.source_name(),
        "digest": files.digest(),
        "files": listed,
        "relaunch": {"binary_newer": binary_newer, "binary_age_s": binary_age_s},
    });
    if let Some(open) = world.get_resource::<crate::report_inbox::ReportInbox>().and_then(crate::report_inbox::ReportInbox::open_report) {
        answer["open_report"] = json!(open);
    }
    Ok(answer)
}

/// **Whether the binary on disk is newer than this editor, and how old it is**, in seconds.
fn binary_state(world: &World) -> (bool, Option<u64>) {
    let built = std::env::current_exe().and_then(std::fs::metadata).and_then(|meta| meta.modified()).ok();
    let started = world.get_resource::<crate::relaunch::StartedAt>().map(|s| s.0);
    let newer = matches!((built, started), (Some(built), Some(started)) if built > started);
    let age = built.and_then(|built| built.elapsed().ok()).map(|age| age.as_secs());
    (newer, age)
}

/// **The names the registry holds**, with the argument names a widget takes and the placeholders a word has.
fn names(world: &World, list: &str, area: Option<&str>) -> Result<Value, String> {
    let registry = world.get_resource::<ViewRegistry>().ok_or("this editor has no view registry")?;
    let words = world.get_resource::<Words>().ok_or("this editor has no words")?;
    let view_words = ViewWords(view_words_of(words));
    let in_area = |name: &str| area.is_none_or(|area| name.starts_with(&format!("{area}_")) || name.starts_with(&format!("{area}.")));
    let listed: Vec<Value> = match list {
        "widgets" => registry.widget_names().into_iter().map(|name| json!({"name": name, "arguments": widget_arguments(registry, &view_words, name)})).collect(),
        "verbs" => registry.verb_names().into_iter().filter(|n| in_area(n)).map(|name| json!({"name": name})).collect(),
        "sources" => registry.source_names().into_iter().filter(|n| in_area(n)).map(|name| json!({"name": name})).collect(),
        "marks" => registry.mark_names().into_iter().filter(|n| in_area(n)).map(|name| json!({"name": name})).collect(),
        "words" => words.names().filter(|n| in_area(n)).map(|name| json!({"name": name, "arguments": words.placeholders(name).unwrap_or_default()})).collect(),
        other => return Err(format!("`{other}` is not a list: the lists are widgets, verbs, sources, marks and words")),
    };
    Ok(json!({"list": list, "area": area, "names": listed}))
}
