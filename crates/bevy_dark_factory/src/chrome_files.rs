//! **The chrome files, read from one table** (`docs/design/hot-chrome.md` C2, HC-04, #771).
//!
//! The editor's own interface is data: its style sheets today, its views, words, defaults, icon sheet and fonts as the
//! series moves them. Every one of those files is a **chrome file**, and a chrome reader reads it from [`ChromeFiles`]
//! and from nowhere else, so there is one reader and two byte sources:
//!
//! - **[`ChromeSource::Compiled`]**: the bytes this binary was built with ([`COMPILED`], written by `build.rs`). A
//!   release has only these, and nothing can change them. Firefox keeps a release's chrome in `omni.ja` for the same
//!   reason (jar manifest, `214eb9f9351283f6417ea14d9134938f`), and `rust-embed` reads the compiled copy in a release
//!   and the folder in a debug build (`3a3b8b9d99e961cebf51e64428c71065`).
//! - **[`ChromeSource::Checkout`]**: the same files read from the editor's source checkout, followed while the editor
//!   runs. Only development mode ([`crate::dev_mode::DevModePlugin`]) adds [`ChromeFollowPlugin`], which makes this
//!   source; without it no checkout file is read for the chrome.
//!
//! **One reader, not two pipelines** (`1ec8df4302c747aeae01b860839de026`: two pipelines drift into different
//! behaviour): a reader asks [`ChromeFiles`] for a path and a revision and cannot tell which source answered.
//!
//! # What a reader records
//!
//! A change to a file bumps its [`ChromeFiles::revision`] and writes a [`ChromeFileChanged`]. The reader that owns the
//! file reads it, and records **one [`ChromeVerdict`] per revision** in [`ChromeVerdicts`]: [`ChromeOutcome::Applied`],
//! [`ChromeOutcome::Unchanged`] or [`ChromeOutcome::Refused`]. A refused file leaves its last good content in use.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, PoisonError, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::project_index::{self, ChangeKind, OutsideFileChanged, OutsideFiles};
use crate::words::{Word, Words};

include!(concat!(env!("OUT_DIR"), "/chrome_files.rs"));

/// **The directories whose files are chrome**, relative to `crates/bevy_dark_factory/`. `build.rs` spells the same list.
pub const CHROME_DIRS: [&str; 6] = ["src/style", "src/views", "src/words", "src/defaults", "assets/ui", "assets/fonts"];

/// **The single files that are chrome while their folder is not**, relative to `crates/bevy_dark_factory/`. `guides` as a
/// whole is not chrome: only the tour's script is compiled in (`tour.rs`); the other guides are agent scripts.
pub const CHROME_FILES: [&str; 1] = ["guides/first_map.json"];

/// **The extensions of a chrome file**. A licence text beside a font is none of them.
pub const CHROME_EXTENSIONS: [&str; 5] = ["yaml", "json", "png", "ttf", "otf"];

/// **How often the follower looks at the checkout's chrome folders**, milliseconds. The crate polls
/// (`project_index.rs`: a sweep, a 100 ms debounce, a 25 ms tick) and has no operating-system watcher, so a write is
/// read within about 225 ms at most, and not within 100 ms of the operating-system event as a first draft said.
pub const CHROME_SWEEP_MS: u64 = 100;

/// [`CHROME_SWEEP_MS`] as the duration `OutsideFiles::set_sweep` takes.
pub const CHROME_SWEEP: Duration = Duration::from_millis(CHROME_SWEEP_MS);

/// **How many verdicts [`ChromeVerdicts`] keeps for each path**: one slot per path loses a revision before a patch
/// tool reads it.
pub const VERDICT_RING: usize = 8;

/// **Where the crate sits inside a checkout**: [`CHROME_DIRS`] and [`CHROME_FILES`] are relative to it.
pub const CRATE_DIR: &str = "crates/bevy_dark_factory";

/// **The file a checkout must hold to be the editor's source** ([`editor_source`]): the base style sheet, where a
/// checkout keeps it.
pub const SOURCE_MARK: &str = "crates/bevy_dark_factory/src/style/editor.yaml";

/// **The revision every file has before anything changes it**: a compiled file is revision 1, and revision 0 is a path
/// the table does not have.
pub const COMPILED_REVISION: u64 = 1;

// ── the table ────────────────────────────────────────────────────────────────────────────────────

/// **Where [`ChromeFiles`] gets its bytes**.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChromeSource {
    /// The bytes this binary was built with.
    Compiled,
    /// The files of this source checkout, followed while the editor runs.
    Checkout(PathBuf),
}

/// One chrome file: its bytes and the revision they have.
#[derive(Clone, Debug)]
pub struct ChromeFile {
    bytes: Cow<'static, [u8]>,
    revision: u64,
}

/// **The compiled bytes of `path`**, or `None` when the table has no such file.
pub fn compiled(path: &str) -> Option<&'static [u8]> {
    COMPILED.binary_search_by(|(name, _)| (*name).cmp(path)).ok().map(|at| COMPILED[at].1)
}

/// **The compiled text of `path`**, for a reader's `LazyLock`: its text is in the binary, so a failure is a build that
/// shipped a file that does not read, which `tests/every_compiled_chrome_file_reads_clean.rs` catches.
pub fn compiled_text(path: &str) -> &'static str {
    let bytes = compiled(path).unwrap_or_else(|| panic!("the compiled {path}: no such chrome file"));
    std::str::from_utf8(bytes).unwrap_or_else(|e| panic!("the compiled {path}: {e}"))
}

/// **The compiled bytes of `path`, found when the crate is built**, for a `static` that a caller with no world reads: the icon sheet
/// and the prose face, which a test reads back as `&[u8]`. A path that is not in the table is a build that cannot be made, so this
/// fails the build and never answers an empty file.
pub const fn compiled_const(path: &str) -> &'static [u8] {
    let want = path.as_bytes();
    let mut at = 0;
    while at < COMPILED.len() {
        if same_bytes(COMPILED[at].0.as_bytes(), want) {
            return COMPILED[at].1;
        }
        at += 1;
    }
    panic!("a chrome file the crate reads when it is built is not in the compiled table")
}

/// Whether two byte strings are equal, as a `const fn` can say it.
const fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// Whether `path` has an extension a chrome file has.
pub fn is_chrome_extension(path: &str) -> bool {
    Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| CHROME_EXTENSIONS.contains(&e))
}

/// The lowercase hexadecimal SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The SHA-256 over path-sorted names and bytes: what [`ChromeFiles::digest`] answers.
fn digest_of<'a>(files: impl Iterator<Item = (&'a String, &'a ChromeFile)>) -> String {
    let mut hash = Sha256::new();
    for (path, file) in files {
        hash.update(path.as_bytes());
        hash.update([0u8]);
        hash.update((file.bytes.len() as u64).to_le_bytes());
        hash.update(&file.bytes);
    }
    format!("{:x}", hash.finalize())
}

/// The table of the compiled files, as a fresh [`ChromeFiles`] starts.
fn compiled_files() -> BTreeMap<String, ChromeFile> {
    COMPILED
        .iter()
        .map(|(path, bytes)| ((*path).to_owned(), ChromeFile { bytes: Cow::Borrowed(*bytes), revision: COMPILED_REVISION }))
        .collect()
}

/// The digest of the compiled table, computed once: a release never changes it.
static COMPILED_DIGEST: LazyLock<String> = LazyLock::new(|| digest_of(compiled_files().iter()));

/// **Every chrome file, from the source it is read from**. A chrome reader reads here and nowhere else.
#[derive(Resource, Clone, Debug)]
pub struct ChromeFiles {
    source: ChromeSource,
    files: BTreeMap<String, ChromeFile>,
    /// The revision the last change was given. Revisions come from one counter, so a file that goes and comes back never
    /// repeats a number a reader has seen.
    clock: u64,
    digest: String,
}

impl Default for ChromeFiles {
    fn default() -> Self {
        ChromeFiles { source: ChromeSource::Compiled, files: compiled_files(), clock: COMPILED_REVISION, digest: COMPILED_DIGEST.clone() }
    }
}

impl ChromeFiles {
    /// Where the bytes come from.
    pub fn source(&self) -> &ChromeSource {
        &self.source
    }

    /// `"compiled"` or `"checkout"`: `blueprint_state.chrome.source`.
    pub fn source_name(&self) -> &'static str {
        match self.source {
            ChromeSource::Compiled => "compiled",
            ChromeSource::Checkout(_) => "checkout",
        }
    }

    /// **The text of `path`**, or why it has none: not a chrome file, or not UTF-8.
    pub fn text(&self, path: &str) -> Result<&str, String> {
        let bytes = self.bytes(path).ok_or_else(|| format!("{path} is not a chrome file"))?;
        std::str::from_utf8(bytes).map_err(|e| format!("{path} is not text: {e}"))
    }

    /// The bytes of `path`.
    pub fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|file| file.bytes.as_ref())
    }

    /// **The revision of `path`**: it moves whenever its bytes change; `0` for a path the table does not have.
    pub fn revision(&self, path: &str) -> u64 {
        self.files.get(path).map_or(0, |file| file.revision)
    }

    /// **The paths below the directory `dir`** (`"src/style"`), sorted, at any depth.
    pub fn paths_under<'a>(&'a self, dir: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.files.keys().map(String::as_str).filter(move |path| path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/')))
    }

    /// **The SHA-256 over every path (sorted) and its bytes**: a release's equals the compiled table's, which is the proof
    /// that it read nothing from disk.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// **`blueprint_state.chrome`**: `{source, digest}`. The checkout's path is never put in a project agent's answer.
    pub fn state_json(&self) -> Value {
        json!({"source": self.source_name(), "digest": self.digest})
    }

    /// **Put `bytes` at `path`**, returning its new revision, or `None` when they are the bytes it already has. A path the
    /// table did not have is added.
    pub fn replace(&mut self, path: &str, bytes: Vec<u8>) -> Option<u64> {
        if self.bytes(path).is_some_and(|held| held == bytes.as_slice()) {
            return None;
        }
        self.clock += 1;
        self.files.insert(path.to_owned(), ChromeFile { bytes: Cow::Owned(bytes), revision: self.clock });
        self.digest = digest_of(self.files.iter());
        Some(self.clock)
    }

    /// **Put the compiled bytes back** at every path of the table and drop the paths it lacks, returning each path that
    /// moved with its new revision.
    fn reset_to_compiled(&mut self) -> Vec<(String, u64)> {
        let mut moved = Vec::new();
        for (path, bytes) in COMPILED {
            if self.bytes(path) != Some(*bytes) {
                self.clock += 1;
                self.files.insert((*path).to_owned(), ChromeFile { bytes: Cow::Borrowed(*bytes), revision: self.clock });
                moved.push(((*path).to_owned(), self.clock));
            }
        }
        self.files.retain(|path, _| compiled(path).is_some());
        self.digest = digest_of(self.files.iter());
        self.source = ChromeSource::Compiled;
        moved
    }
}

// ── changes and verdicts ─────────────────────────────────────────────────────────────────────────

/// **What put a file's new bytes in the table**, so a person's own save is never counted as an agent's write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromeCause {
    /// An agent's `editor/patch` handed the bytes over; the number is its patch id (HC-11).
    AgentPatch(u64),
    /// The checkout's file changed on disk: a person's save, or a tool outside the editor.
    #[default]
    External,
}

/// **A chrome file's bytes changed**, at `revision`.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChromeFileChanged {
    /// The file, relative to the crate: `src/style/editor.yaml`.
    pub path: String,
    /// The revision its bytes have now.
    pub revision: u64,
    pub cause: ChromeCause,
}

/// **What a reader made of one revision of a file.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChromeOutcome {
    /// The file read and its content is in use.
    Applied,
    /// The file read to what was already in use (a comment, a reordering): nothing moved.
    Unchanged,
    /// The file did not read: its last good content stays in use.
    Refused {
        reason: String,
        /// The line of the file the reader stopped at, when it says.
        line: Option<usize>,
        /// What a view is waiting on (a word, a source, a timing a later revision may bring); `None` for a refusal that
        /// only an edit to this file mends.
        waiting_on: Option<String>,
    },
}

/// **One reader's verdict on one revision of a file.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeVerdict {
    pub revision: u64,
    pub outcome: ChromeOutcome,
    /// The SHA-256 of the content in use after this verdict: the new bytes when applied, the last good ones when refused.
    pub live_sha: String,
    /// When the verdict was made, milliseconds since the Unix epoch.
    pub at_ms: u64,
}

impl ChromeVerdict {
    /// A verdict on `revision`, made now, with `live_sha` the SHA-256 of the content in use after it.
    pub fn new(revision: u64, outcome: ChromeOutcome, live_sha: String) -> ChromeVerdict {
        ChromeVerdict { revision, outcome, live_sha, at_ms: unix_ms() }
    }

    /// A verdict on `revision`, made now, with `live` the bytes in use after it.
    pub fn now(revision: u64, outcome: ChromeOutcome, live: &[u8]) -> ChromeVerdict {
        ChromeVerdict::new(revision, outcome, sha256_hex(live))
    }
}

/// Milliseconds since the Unix epoch; `0` for a clock set before it.
fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// **The verdicts of every chrome file**: a ring of at most [`VERDICT_RING`] for each path, oldest first.
#[derive(Resource, Clone, Debug, Default)]
pub struct ChromeVerdicts(BTreeMap<String, VecDeque<ChromeVerdict>>);

impl ChromeVerdicts {
    /// **Record a verdict**. One revision has one verdict: a second for the same revision (a view re-checked when a word
    /// lands) replaces the first, and the oldest verdict leaves a full ring.
    pub fn record(&mut self, path: &str, verdict: ChromeVerdict) {
        let ring = self.0.entry(path.to_owned()).or_default();
        if let Some(held) = ring.iter_mut().find(|held| held.revision == verdict.revision) {
            *held = verdict;
            return;
        }
        if ring.len() == VERDICT_RING {
            ring.pop_front();
        }
        ring.push_back(verdict);
    }

    /// The newest verdict on `path`.
    pub fn latest(&self, path: &str) -> Option<&ChromeVerdict> {
        self.0.get(path).and_then(VecDeque::back)
    }

    /// The verdict on `revision` of `path`, while the ring still holds it.
    pub fn of_revision(&self, path: &str, revision: u64) -> Option<&ChromeVerdict> {
        self.0.get(path).and_then(|ring| ring.iter().find(|v| v.revision == revision))
    }

    /// Every verdict held for `path`, oldest first.
    pub fn ring(&self, path: &str) -> impl Iterator<Item = &ChromeVerdict> + '_ {
        self.0.get(path).into_iter().flatten()
    }

    /// Every path that has a verdict, sorted.
    pub fn paths(&self) -> impl Iterator<Item = &str> + '_ {
        self.0.keys().map(String::as_str)
    }
}

/// **A refusal on the status line**: `<path>:<line> refused: <reason>`, with the line left out when the reader gave none.
pub fn refusal_sentence(path: &str, line: Option<usize>, reason: &str) -> String {
    match line {
        Some(line) => format!("{path}:{line} refused: {reason}"),
        None => format!("{path} refused: {reason}"),
    }
}

/// **The line a reader's reason names**: `blueprint_model::yaml`'s problems say `line 16, column 1: …`, and a type's own error
/// (`serde_yaml`'s) begins `16:3: …`. `None` for a reason that names no line.
pub fn line_of_reason(reason: &str) -> Option<usize> {
    let digits = |s: &str| -> Option<usize> {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        s[..end].parse().ok()
    };
    if let Some((_, after)) = reason.split_once("line ")
        && let Some(line) = digits(after)
    {
        return Some(line);
    }
    let (line, rest) = reason.split_once(':')?;
    let line = line.trim().parse::<usize>().ok()?;
    rest.split_once(':').is_some_and(|(column, _)| column.trim().parse::<usize>().is_ok()).then_some(line)
}

// ── the source checkout ──────────────────────────────────────────────────────────────────────────

/// **The checkout this binary was built from**, when it is still on disk: `CARGO_MANIFEST_DIR/../..` holding the style
/// sheet. The rule `launcher::example_project` already uses for the example. Only development mode reads chrome from it.
pub fn detected_checkout() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    is_checkout(&root).then(|| root.canonicalize().unwrap_or(root))
}

/// Whether `root` holds the editor's style sheet where a checkout keeps it.
pub fn is_checkout(root: &Path) -> bool {
    root.join(SOURCE_MARK).is_file()
}

/// The checkout the running editor works in, as [`ChromeFollowPlugin`] last resolved it.
static SOURCE: LazyLock<RwLock<Option<PathBuf>>> = LazyLock::new(|| RwLock::new(detected_checkout()));

/// **The editor's own source checkout**, or `None` when it runs from a binary with none: the checkout this binary was
/// built from until development mode resolves the settings' `editor_source`. The editor-development agent works in it;
/// only [`ChromeFollowPlugin`] reads chrome files there.
pub fn editor_source() -> Option<PathBuf> {
    SOURCE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

fn publish_source(source: Option<PathBuf>) {
    let mut held = SOURCE.write().unwrap_or_else(PoisonError::into_inner);
    if *held != source {
        *held = source;
    }
}

// ── the follower (development mode only) ─────────────────────────────────────────────────────────

/// **The chrome table and its two messages and verdict ring**: every reader needs them, a release has them, and
/// they hold the compiled files until [`ChromeFollowPlugin`] replaces some.
pub fn ensure(app: &mut App) {
    app.init_resource::<ChromeFiles>().init_resource::<ChromeVerdicts>().add_message::<ChromeFileChanged>();
}

/// **Follow the checkout's chrome files** (development mode only, added by [`crate::dev_mode::DevModePlugin`]).
///
/// Sets [`ChromeSource::Checkout`] from the settings' `editor_source` or the checkout this binary was built from, reads
/// every file under [`CHROME_DIRS`] and [`CHROME_FILES`] from disk, follows each directory with
/// [`OutsideFiles::follow_tree`] every [`CHROME_SWEEP`], and on a change replaces the bytes, bumps the revision and
/// writes [`ChromeFileChanged`]. The readers decide each revision and record their verdicts; this plugin only records a
/// refusal of its own (a file that cannot be read, or is gone) and says it on the status line.
///
/// **With no checkout it stays [`ChromeSource::Compiled`]** and says so once. A setting that names a path with no
/// checkout is the same: the settings file still reads (`SettingsLayer` keeps `editor_source` parseable in every build,
/// and the check lives here).
pub struct ChromeFollowPlugin;

impl Plugin for ChromeFollowPlugin {
    fn build(&self, app: &mut App) {
        ensure(app);
        project_index::ensure_outside(app);
        app.add_systems(Update, follow_the_checkout.after(crate::settings::sync_settings).before(crate::style::apply_style));
    }
}

/// One folder (or one file) of the checkout the follower follows.
struct Followed {
    /// The folder on disk.
    dir: PathBuf,
    /// The chrome path of the folder, relative to the crate: `src/style`.
    prefix: &'static str,
    /// `Some(name)` for a single followed file, `None` for the whole folder.
    name: Option<&'static str>,
}

#[derive(Default)]
struct Following {
    /// What the settings and the build named last frame; `None` before the first look.
    wanted: Option<Option<PathBuf>>,
    /// The checkout being followed, when there is one.
    checkout: Option<PathBuf>,
    roots: Vec<Followed>,
    /// The folders whose first listing has been waited for and the files read again after it.
    listed: HashSet<PathBuf>,
}

/// The checkout's folders and files the chrome is read from.
fn roots_of(checkout: &Path) -> Vec<Followed> {
    let crate_dir = checkout.join(CRATE_DIR);
    let dirs = CHROME_DIRS.iter().map(|dir| Followed { dir: crate_dir.join(dir), prefix: dir, name: None });
    let files = CHROME_FILES.iter().filter_map(|file| {
        let (prefix, name) = file.rsplit_once('/')?;
        Some(Followed { dir: crate_dir.join(prefix), prefix, name: Some(name) })
    });
    dirs.chain(files).collect()
}

/// **Every chrome file below `root`** on disk, as `(chrome path, bytes or the reason they cannot be read)`.
fn read_root(root: &Followed) -> Vec<(String, Result<Vec<u8>, String>)> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, Result<Vec<u8>, String>)>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                out.push((rel.to_owned(), Err(format!("{}: {e}", dir.display()))));
                return;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let rel = format!("{rel}/{name}");
            if path.is_dir() {
                walk(&path, &rel, out);
            } else if is_chrome_extension(&rel) {
                out.push((rel, std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))));
            }
        }
    }
    let mut out = Vec::new();
    match root.name {
        Some(name) => {
            let path = root.dir.join(name);
            if path.is_file() {
                out.push((format!("{}/{name}", root.prefix), std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))));
            }
        }
        None => walk(&root.dir, root.prefix, &mut out),
    }
    out
}

/// What the follower writes, so the helpers below stay readable.
struct Sinks<'a, 'w> {
    files: &'a mut ChromeFiles,
    verdicts: &'a mut ChromeVerdicts,
    changed: &'a mut MessageWriter<'w, ChromeFileChanged>,
    status: Option<&'a mut crate::chrome::Status>,
}

impl Sinks<'_, '_> {
    /// Put what was read at `path`: new bytes are a change; bytes that cannot be read are this follower's own refusal.
    fn take(&mut self, path: &str, read: Result<Vec<u8>, String>) {
        match read {
            Ok(bytes) => {
                if let Some(revision) = self.files.replace(path, bytes) {
                    self.changed.write(ChromeFileChanged { path: path.to_owned(), revision, cause: ChromeCause::External });
                }
            }
            Err(reason) => self.refuse(path, reason),
        }
    }

    /// A refusal of the follower's own, at the file's current revision, with its last good bytes still in use.
    fn refuse(&mut self, path: &str, reason: String) {
        let revision = self.files.revision(path);
        let live = self.files.bytes(path).unwrap_or_default();
        let outcome = ChromeOutcome::Refused { reason: reason.clone(), line: None, waiting_on: None };
        self.verdicts.record(path, ChromeVerdict::now(revision, outcome, live));
        if let Some(status) = self.status.as_deref_mut() {
            status.problem(refusal_sentence(path, None, &reason));
        }
    }
}

/// **Aim the follower at `checkout`** (or at nothing): unfollow what was followed, put the compiled bytes back, and read
/// the new checkout's chrome from disk.
fn aim(following: &mut Following, outside: &mut OutsideFiles, sinks: &mut Sinks, checkout: Option<PathBuf>) {
    for root in following.roots.drain(..) {
        outside.unfollow(&root.dir);
    }
    following.listed.clear();
    for (path, revision) in sinks.files.reset_to_compiled() {
        sinks.changed.write(ChromeFileChanged { path, revision, cause: ChromeCause::External });
    }
    following.checkout = checkout.clone();
    let Some(checkout) = checkout else { return };
    sinks.files.source = ChromeSource::Checkout(checkout.clone());
    for root in roots_of(&checkout) {
        if !root.dir.is_dir() {
            // `OutsideFiles::follow_tree` needs an existing directory: a missing one contributes nothing, and is named once.
            info!("development mode: {} is not in the checkout, so its chrome is the compiled copy", root.dir.display());
            continue;
        }
        match root.name {
            Some(name) => outside.follow(&root.dir, &[name]),
            None => outside.follow_tree(&root.dir),
        }
        outside.set_sweep(&root.dir, CHROME_SWEEP);
        for (path, read) in read_root(&root) {
            sinks.take(&path, read);
        }
        following.roots.push(root);
    }
}

/// The note said once when the checkout is not found: the chrome is the compiled copy.
const NO_CHECKOUT: Word = Word("chrome_files.no_checkout");

/// Every word Rust says here, for `view_widgets::register`'s `require_words`: the follower is added in development mode only, and the words are compiled in always.
pub(crate) const REQUIRED_WORDS: &[Word] = &[NO_CHECKOUT];

/// **Follow the checkout the settings and the build name**, and read the chrome files its folders say changed.
#[allow(clippy::too_many_arguments)]
fn follow_the_checkout(
    settings: Option<Res<crate::settings::EditorSettings>>,
    mut files: ResMut<ChromeFiles>,
    mut verdicts: ResMut<ChromeVerdicts>,
    mut outside: ResMut<OutsideFiles>,
    mut changed: MessageWriter<ChromeFileChanged>,
    mut heard: MessageReader<OutsideFileChanged>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    words: Res<Words>,
    mut following: Local<Following>,
) {
    let wanted = settings.as_ref().and_then(|s| s.editor_source.clone()).or_else(detected_checkout_once);
    let mut sinks = Sinks { files: &mut files, verdicts: &mut verdicts, changed: &mut changed, status: state.as_deref_mut().map(|s| &mut s.status) };
    if following.wanted.as_ref() != Some(&wanted) {
        let checkout = wanted.clone().filter(|root| is_checkout(root));
        if checkout.is_none() {
            // **Said once, not every frame**: the same `wanted` is not looked at again.
            info!("development mode found no source checkout; the chrome is the compiled copy");
            if let Some(status) = sinks.status.as_deref_mut() {
                status.note(words.text(NO_CHECKOUT));
            }
        }
        publish_source(checkout.clone());
        aim(&mut following, &mut outside, &mut sinks, checkout);
        following.wanted = Some(wanted);
        heard.clear();
        return;
    }
    // The first listing of a folder publishes no event: read it again once it is in, so a change between the first read
    // and the listing is not lost.
    let mut relisted = Vec::new();
    for (index, root) in following.roots.iter().enumerate() {
        if !following.listed.contains(&root.dir) && outside.generation(&root.dir) != 0 {
            relisted.push(index);
        }
    }
    for index in relisted {
        let dir = following.roots[index].dir.clone();
        for (path, read) in read_root(&following.roots[index]) {
            sinks.take(&path, read);
        }
        following.listed.insert(dir);
    }
    for event in heard.read() {
        let Some(root) = following.roots.iter().find(|root| root.dir == event.root) else { continue };
        if root.name.is_some_and(|name| name != event.rel) {
            continue;
        }
        let path = format!("{}/{}", root.prefix, event.rel);
        if event.dir || !is_chrome_extension(&path) {
            continue;
        }
        match event.kind {
            ChangeKind::Removed if sinks.files.bytes(&path).is_some() => {
                sinks.refuse(&path, "the file is gone from the checkout; the last copy stays".to_owned());
            }
            ChangeKind::Removed => {}
            ChangeKind::Created | ChangeKind::Modified => {
                let file = root.dir.join(&event.rel);
                sinks.take(&path, std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display())));
            }
        }
    }
}

/// The checkout this binary was built from, looked for once: a frame must not stat the disk.
fn detected_checkout_once() -> Option<PathBuf> {
    static DETECTED: LazyLock<Option<PathBuf>> = LazyLock::new(detected_checkout);
    DETECTED.clone()
}
