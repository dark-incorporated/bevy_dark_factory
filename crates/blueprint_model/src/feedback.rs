//! **A report a person filed about what is wrong on screen: the record, and the folder it lives in.**
//!
//! Two audiences, one record. `Cmd+D` files a report about **the editor itself**, for the people who
//! write `bevy_dark_factory`, and it needs no project open; `Cmd+Shift+D` files one about **the project
//! that is open**, for whoever is working that project. The pick-and-note machinery is written once
//! (`bevy_dark_factory::report`) and parameterised by [`Audience`]; what is separate is where the files
//! land and which agent reads them.
//!
//! # Data only
//!
//! Nothing here imports `bevy`, nothing here reads a window and nothing here encodes a PNG — the
//! editor does that, because it is the only thing with a framebuffer. `tests/engine_free.rs` fails
//! the build on an engine dependency, and this module is the reason a second program (the MCP
//! server) can read a report without a renderer.
//!
//! # The four files of one report
//!
//! `<stem>.png` (the whole frame as it was when the key was pressed), `<stem>_picks.png` (the same
//! frame with every pick outlined and the overlap between two of them washed, absent for a
//! whole-screen report), `<stem>.json` (this record) and, when the editor has a log, `<stem>.log`
//! (its tail). [`read_reports`] is the one reader, so the editor that writes them and the agent that
//! lists them agree on the shape.
//!
//! # Several picks, and the relation between them
//!
//! A person points at one thing, or shift-clicks several. "This label is under the viewport" is a
//! fact about two elements, so the record carries [`Pick`]s and, worked out from their rectangles,
//! the [`Pair`] for every two of them: [`PairKind::Contains`], `Overlaps`, `Touches` or `Apart`, the
//! shared area, and which of the two is drawn in front. [`pairs`] is the only place that decision is
//! made, and it is pure — no `bevy`, no window, so the editor's live hover and a reader of a saved
//! record cannot disagree.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The record's version, written first so a later change can be refused by name.
///
/// **2 is the picks record**: `subject` and `subject_picture` became `picks` and `picks_picture`, and
/// a [`Pick`] carries where the pointer was. There are no version-1 files to migrate — the folder was
/// empty when this landed — so [`read_reports`] names a record from another version rather than
/// converting it.
pub const FEEDBACK_VERSION: u32 = 2;

/// **How far apart two edges may be and still count as meeting**, in surface pixels.
///
/// Layout rounds to whole pixels, so two boxes that abut in a design often land one pixel apart; a
/// relation that called that `Apart` would say two touching elements have nothing to do with each
/// other. One pixel is wide enough for the rounding and far narrower than any real gap.
pub const EDGE_TOUCH_PX: f32 = 1.0;

/// Where a **project** report is written, under the project root. Never `assets/blueprint`: a game
/// loads that folder, and a report is not a thing a game reads.
pub const PROJECT_DIR: &str = "target/feedback";

/// Both files of a report start with this and the Unix milliseconds it was taken at.
pub const STEM_PREFIX: &str = "feedback-";

/// **Who a report is for.** The one value the pick-and-note machinery is parameterised by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    /// The people who write the editor: `<data_dir>/Blueprint/feedback/`.
    Developers,
    /// Whoever works the open project: `<project>/target/feedback/`.
    Project,
}

impl Audience {
    /// How a person says which channel a report went to.
    pub fn channel(self) -> &'static str {
        match self {
            Audience::Developers => "the people who make Dark Factory",
            Audience::Project => "this project",
        }
    }
}

/// **One report, as the file beside its pictures.**
///
/// An agent answers "what was wrong, where, and what did the screen look like" from this file alone,
/// without the editor running. Every field is required: a report is written by one function, and a
/// record that parses is a record the editor wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// [`FEEDBACK_VERSION`].
    pub version: u32,
    /// The name both files share, `feedback-<unix millis>`. The chord's millisecond, never the
    /// save's, so a slow pick cannot collide with a later report.
    pub stem: String,
    /// When the report was taken, Unix milliseconds. The newest reads first.
    pub taken_at_ms: u64,
    pub audience: Audience,
    /// The editor's own version, so a report names the build that was wrong.
    pub app_version: String,
    /// Which screen was up: `launcher`, `loading`, `project` or `editor`.
    pub screen: String,
    /// The project root, absolute. `None` on the Projects home, where there is no project.
    pub project: Option<String>,
    /// The map that was open, when one was.
    pub map: Option<String>,
    /// The tool armed on the Map door, by name; `None` when no tool was.
    pub tool: Option<String>,
    /// The window's shape, so a picture's pixels can be read back as what the person saw.
    pub window: WindowRecord,
    /// **Every thing the person pointed at**, in the order they pointed: one entry for a click, more
    /// for shift-clicks. Never empty.
    pub picks: Vec<Pick>,
    /// **How each two of the picks sit against each other**, worked out from their rectangles by
    /// [`pairs`] when the record was written. One entry per pair `a < b`, so it reads as a triangle:
    /// three picks have three pairs, not six.
    pub relations: Vec<Pair>,
    /// What the person typed. May be empty.
    pub note: String,
    /// The whole frame, always.
    pub picture: Picture,
    /// The same frame with every pick outlined and every overlap washed. `None` only when the only
    /// pick is [`Subject::Screen`], which is what the whole picture already shows.
    pub picks_picture: Option<Picture>,
    /// The log tail's file name, when one was written.
    pub log: Option<String>,
}

/// **The window a report was taken in.**
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowRecord {
    /// The surface's size in physical pixels: this is the picture's size.
    pub physical: [u32; 2],
    /// The same size in the window's logical pixels.
    pub logical: [f32; 2],
    pub scale_factor: f32,
    /// The interface scale the layout was drawn at.
    pub ui_scale: f32,
}

/// **One thing the person pointed at.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub subject: Subject,
    /// Where the pointer was, in surface pixels. A [`Subject::Scene`] pick is drawn as a cross here,
    /// and an element or area pick keeps it so a reader can say which pixel was meant.
    pub at: [f32; 2],
    /// **What drew the node that was picked**, when a view file did (HC-12, #779). **No key at all for any other pick**:
    /// [`Pick`] and [`Report`] refuse a key they do not know, and the feedback folder is shared by every build on the machine, so a
    /// build that does not know `chrome` can still read every report that has none. A record from before this field has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chrome: Option<ChromeOrigin>,
}

/// **What drew a picked node, so an agent starts at the edit and not at a search** (HC-12, #779; `docs/design/hot-chrome.md` C7).
///
/// Every `file` is relative to `crates/bevy_dark_factory/`. The lines are those of the file as the editor had it **in use** when the
/// pick was made ([`Self::live_sha`], [`Self::revision`]), never of a newer text that was refused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChromeOrigin {
    /// The view that spawned the node (or that the node lies inside, for a node a host widget drew): `reload`.
    pub view: String,
    /// The node's place in the view: `root.children[2]`.
    pub path: String,
    /// The view file, `src/views/reload.yaml`.
    pub file: String,
    /// The line the node is written on, from 1.
    pub line: Option<usize>,
    /// The style classes of the nearest classed node, the picked one first.
    pub classes: Vec<String>,
    /// The style sheet rules that apply to that node, lowest specificity first.
    pub rules: Vec<ChromeRule>,
    /// The word the node draws, when it draws one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<ChromeWord>,
    /// How an edit reaches it: `<file>:<line>, about 1 s in development mode`. A pick of a node no view is at or above has no `chrome`
    /// at all, so the route `Rust: build and relaunch` is `editor/inspect`'s and never a report's.
    pub route: String,
    /// The SHA-256 of the view file in use when the pick was made.
    pub live_sha: String,
    /// The revision of that file the editor had applied then.
    pub revision: u64,
}

/// **A style sheet rule that applies to a picked node.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChromeRule {
    /// The selector as written, `.chrome-panel`.
    pub selector: String,
    /// The style file it was written in, `src/style/editor.yaml`.
    pub file: String,
    /// The line its selector stands on, from 1.
    pub line: Option<usize>,
}

/// **A word a picked node draws, and where its words file writes it.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChromeWord {
    /// The word's full name, `reload.title`.
    pub key: String,
    /// The words file, `src/words/reload.yaml`.
    pub file: String,
    /// The line the word is written on, from 1.
    pub line: usize,
}

/// **How two picks sit against each other**, worked out from their rectangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PairKind {
    /// `a`'s rectangle encloses `b`'s, edges included.
    Contains,
    /// Their rectangles share pixels but neither encloses the other.
    Overlaps,
    /// Their edges meet, within [`EDGE_TOUCH_PX`], and their interiors do not.
    Touches,
    /// Their rectangles share nothing.
    Apart,
}

/// **One ordered pair of picks.** Emitted for every pair `a < b`, so the list reads as a triangle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    /// The earlier pick's index in [`Report::picks`].
    pub a: usize,
    /// The later pick's index.
    pub b: usize,
    pub kind: PairKind,
    /// The shared area, in square surface pixels. Zero for `Touches` and `Apart`.
    pub overlap_px2: f32,
    /// **Whichever of the two is drawn in front**: the index of `a` or `b`. Where neither is in the
    /// interface (a `Screen` pick, or a scene point), it is `a` — the pair still answers, and the
    /// record does not pretend to know something the stack did not say.
    pub front: usize,
}

/// **The relation between two picks, and its overlap**: the only place a relation is decided.
///
/// `rects[i]` is pick `i`'s rectangle as `[x0, y0, x1, y1]` in surface pixels, or `None` when it has
/// none — a [`Subject::Screen`] pick. `front[i]` is pick `i`'s position in the front-to-back stack,
/// lower being further front. A pair with no rectangle on either side is [`PairKind::Apart`] with no
/// overlap and `a` in front, which is the honest answer: nothing was compared.
///
/// One entry per pair `a < b`, in that order, so a reader knows the shape before it reads it.
pub fn pairs(picks: &[Pick], rects: &[Option<[f32; 4]>], front: &[usize]) -> Vec<Pair> {
    let mut out = Vec::new();
    for a in 0..picks.len() {
        for b in a + 1..picks.len() {
            let (Some(ra), Some(rb)) = (rects.get(a).copied().flatten(), rects.get(b).copied().flatten())
            else {
                out.push(Pair {
                    a,
                    b,
                    kind: PairKind::Apart,
                    overlap_px2: 0.0,
                    front: a,
                });
                continue;
            };
            let shared = overlap_rect(ra, rb);
            let overlap_px2 = shared.map_or(0.0, |r| {
                (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0)
            });
            let kind = if encloses(ra, rb) {
                PairKind::Contains
            } else if shared.is_some() {
                PairKind::Overlaps
            } else if edges_meet(ra, rb) {
                PairKind::Touches
            } else {
                PairKind::Apart
            };
            let fa = front.get(a).copied().unwrap_or(a);
            let fb = front.get(b).copied().unwrap_or(b);
            out.push(Pair {
                a,
                b,
                kind,
                overlap_px2,
                front: if fb < fa { b } else { a },
            });
        }
    }
    out
}

/// **The shared rectangle of two**, or `None` when their interiors do not meet.
///
/// **A [`PairKind::Touches`] is this returning `None` while `edges_meet` says the edges are within
/// [`EDGE_TOUCH_PX`] on some axis** — two boxes that abut share a line, which is zero pixels of area,
/// so a zero-width rectangle is not a rectangle here.
pub fn overlap_rect(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = a[2].min(b[2]);
    let y1 = a[3].min(b[3]);
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
}

/// Does `a` enclose `b`, edges included? Both orders are asked by [`pairs`], so containment is
/// whichever way round the two picks were made.
fn encloses(a: [f32; 4], b: [f32; 4]) -> bool {
    let within = |lo: f32, hi: f32, blo: f32, bhi: f32| blo >= lo && bhi <= hi;
    within(a[0], a[2], b[0], b[2]) && within(a[1], a[3], b[1], b[3])
        || within(b[0], b[2], a[0], a[2]) && within(b[1], b[3], a[1], a[3])
}

/// **Do the two boxes' edges meet**, within [`EDGE_TOUCH_PX`] on one axis and while they share some
/// extent on the other? The test that makes [`PairKind::Touches`] possible where [`overlap_rect`]
/// finds no area: two boxes that abut share a line of zero width.
fn edges_meet(a: [f32; 4], b: [f32; 4]) -> bool {
    let near = |p: f32, q: f32| (p - q).abs() <= EDGE_TOUCH_PX;
    let shares_x = a[0] <= b[2] + EDGE_TOUCH_PX && b[0] <= a[2] + EDGE_TOUCH_PX;
    let shares_y = a[1] <= b[3] + EDGE_TOUCH_PX && b[1] <= a[3] + EDGE_TOUCH_PX;
    let vertical = (near(a[0], b[2]) || near(a[2], b[0])) && shares_y;
    let horizontal = (near(a[1], b[3]) || near(a[3], b[1])) && shares_x;
    vertical || horizontal
}

/// **What the person pointed at.** The tag is `kind`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Subject {
    /// A node of the interface, with the chain of nodes it sits in.
    Element(Element),
    /// A dragged box, in surface pixels.
    Area { rect_px: [f32; 4] },
    /// The whole screen. Nobody picked anything.
    Screen,
    /// A point in the map camera's viewport.
    Scene(Scene),
}

/// **A node of the interface, and how to find it again.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// `Entity::to_bits()`. The same run's entity; a restart renumbers the world.
    pub entity: u64,
    /// The node's rectangle in surface pixels: `[x0, y0, x1, y1]`.
    pub rect_px: [f32; 4],
    /// Outermost first, the picked node last.
    pub path: Vec<PathStep>,
}

/// **One node in the chain under the pointer**, described by what a reader can act on.
///
/// Type names are not used: in this workspace `ComponentInfo::name` only answers with Bevy's `debug`
/// feature, and most component names read as a sentence about the feature being off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathStep {
    /// The node's `Name`, when it has one.
    pub name: Option<String>,
    /// `format!("{:?}", bevy_gooey::Role)`, when it carries one.
    pub role: Option<String>,
    /// `format!("{:?}", chrome::Control)`, when the node is where a verb lives.
    pub control: Option<String>,
    /// The node's own `Text`, else its first descendant's. Trimmed, capped at [`TEXT_CAP`].
    pub text: Option<String>,
}

/// What a [`PathStep`]'s `text` is cut to, in characters. Long enough for a button's words, short
/// enough that a panel's paragraph does not become the record.
pub const TEXT_CAP: usize = 120;

/// **A point in the map camera's viewport.** Absent fields are the honest answer when there is no
/// map open: the world point and the camera are still worth having.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The ground point under the click, in world metres.
    pub world: [f32; 3],
    /// The same point in map space, when a map is open.
    pub map: Option<[f32; 2]>,
    /// The map cell under it, when a map is open.
    pub cell: Option<[i32; 2]>,
    /// The placement the editor's own `pick_at` chose there, by id.
    pub placement: Option<String>,
    /// Where the camera was.
    pub camera: CameraPose,
}

/// **Where a camera was looking.**
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraPose {
    pub translation: [f32; 3],
    pub forward: [f32; 3],
}

/// **One picture of a report**: its file name beside the record, and its size in pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub file: String,
    pub size: [u32; 2],
}

/// The name a report carries, `feedback-<unix millis>`.
pub fn stem(taken_at_ms: u64) -> String {
    format!("{STEM_PREFIX}{taken_at_ms}")
}

/// The last `count` lines of `text`, with the trailing newline kept when there is one.
///
/// The tail of a long log, for the report's `.log`: an agent wants the lines around the mistake, not
/// two megabytes of history. A file with fewer lines than that is kept whole.
pub fn last_lines(text: &str, count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    let ends_with_newline = text.ends_with('\n');
    let mut lines: Vec<&str> = text.lines().rev().take(count).collect();
    lines.reverse();
    let mut out = lines.join("\n");
    if ends_with_newline && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// The picture file a report's whole frame is written to.
pub fn picture_file(stem: &str) -> String {
    format!("{stem}.png")
}

/// The picture file every pick is outlined in.
pub fn picks_picture_file(stem: &str) -> String {
    format!("{stem}_picks.png")
}

/// The record's own file.
pub fn record_file(stem: &str) -> String {
    format!("{stem}.json")
}

/// The log tail's file.
pub fn log_file(stem: &str) -> String {
    format!("{stem}.log")
}

/// **Read every report in `dir`, newest first, and name every file that is not one.**
///
/// A `.json` that parses and whose `<stem>.png` exists is a report. Anything else — a file that does
/// not parse, a record whose picture is missing — is named in the second list rather than hiding the
/// rest, exactly as `dark_factory_snip::read_snips` does for a snip. A folder that does not exist
/// has no reports and no problems.
///
/// **The file's own name names the pictures**, never a stem written inside the record: a stem with a
/// path separator in it would point the picture outside the folder.
pub fn read_reports(dir: &Path) -> (Vec<Report>, Vec<String>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), Vec::new()),
        Err(e) => {
            return (
                Vec::new(),
                vec![format!("could not read {}: {e}", dir.display())],
            );
        }
    };
    let mut reports = Vec::new();
    let mut problems = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
        let text = match read {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("{} is not a feedback report: {e}", path.display()));
                continue;
            }
        };
        // **The version is read before the shape.** A version-1 record has a `subject` key this
        // build does not know, so `deny_unknown_fields` would refuse it — true, but it would say
        // "unknown field `subject`" when the real answer is that the file is one version old. This
        // is that sentence.
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                problems.push(format!("{} is not a feedback report: {e}", path.display()));
                continue;
            }
        };
        if let Some(version) = value.get("version").and_then(serde_json::Value::as_u64)
            && version != u64::from(FEEDBACK_VERSION)
        {
            problems.push(format!(
                "{} is version {version}, and this build reads {FEEDBACK_VERSION}",
                path.display()
            ));
            continue;
        }
        match serde_json::from_value::<Report>(value) {
            Ok(mut report) => {
                let png = dir.join(picture_file(&stem));
                if !png.is_file() {
                    problems.push(format!(
                        "{} has no picture {}, so it is not listed",
                        path.display(),
                        png.display()
                    ));
                    continue;
                }
                report.stem = stem.clone();
                report.picture.file = picture_file(&stem);
                if let Some(picks) = report.picks_picture.as_mut() {
                    picks.file = picks_picture_file(&stem);
                }
                reports.push(report);
            }
            Err(e) => problems.push(format!("{} is not a feedback report: {e}", path.display())),
        }
    }
    reports.sort_by(|a, b| {
        b.taken_at_ms
            .cmp(&a.taken_at_ms)
            .then_with(|| b.stem.cmp(&a.stem))
    });
    (reports, problems)
}

/// The four paths one report is written to, for an editor that wants to say where it went.
pub struct ReportFiles {
    pub picture: PathBuf,
    pub picks_picture: Option<PathBuf>,
    pub record: PathBuf,
    pub log: Option<PathBuf>,
}

/// **A capture as a GitHub issue** (#495): the title and the seven-section body, built from the record
/// alone.
///
/// `docs/loop/captures/ISSUE-FORMAT.md` is the contract, and this module is its engine-free half —
/// pure functions over a [`Report`], so the format is tested without a window and an agent can preview
/// an issue without filing one. The filing itself (copy, commit, push, verify, `gh issue create`) is
/// the editor's, in `report_issue.rs`, because it runs processes and must not block a frame.
pub mod issue {
    use super::{Audience, Pick, Report, Subject};

    /// **The repository captures are filed against.**
    pub const REPO: &str = concat!("dark-incorporated/", "bev", "y_dark_factory");

    /// **Where a capture's files live in the repository**, as a path under the root.
    pub fn capture_dir(stem: &str) -> String {
        format!("docs/loop/captures/{stem}")
    }

    /// **The URL an issue embeds a picture at**, on `branch`.
    ///
    /// `main` is the better home — a branch deleted after merge leaves the issue's pictures dead — and
    /// the filing sequence verifies these answer `200` before the issue exists, because an issue whose
    /// pictures 404 is worse than no issue.
    pub fn raw_url(branch: &str, stem: &str, file: &str) -> String {
        format!("https://raw.githubusercontent.com/{REPO}/{branch}/{}/{file}", capture_dir(stem))
    }

    /// **The issue's title**: the note's first sentence, then the capture, as the format names them.
    ///
    /// The note is often a whole paragraph with a second thought after it; the title takes its first
    /// sentence so the list reads as the defect, and the capture's stem is always there so a reader can
    /// find the record it came from.
    pub fn title(report: &Report) -> String {
        let said = report.note.trim();
        let first = said
            .split_inclusive(['.', '?', '!'])
            .next()
            .unwrap_or(said)
            .trim()
            .trim_end_matches(['.', '?', '!'])
            .trim();
        let what = if first.is_empty() { "A capture with no note" } else { first };
        // A title is a line: a note with a newline in it has its first line, not its first paragraph.
        let what = what.lines().next().unwrap_or(what).trim();
        format!("{what} ({})", report.stem)
    }

    /// **The seven sections**, in the order `ISSUE-FORMAT.md` states them.
    ///
    /// One: provenance, read from the record. Two: the picked picture, then the frame. Three: the
    /// note, verbatim, blockquoted. Four: the measured facts — each pick's own numbers. Five: current
    /// behaviour, where the reader is told what the record states and nothing it does not. Six: what
    /// is wanted. Seven: acceptance.
    ///
    /// **Sections 5 to 7 are the filing person's to fill.** A record says what was on screen; it
    /// cannot say which file is responsible or what a test could prove, and inventing that would be
    /// the plausible-sounding issue the format warns about. So they are written as headings with the
    /// record's own evidence beside them, and an issue filed from a capture without a person's words
    /// says so plainly.
    pub fn body(report: &Report) -> String {
        let mut out = String::new();
        out.push_str(&provenance(report));
        out.push_str("\n\n");
        out.push_str(&pictures(report));
        out.push_str("\n\n");
        out.push_str(&note(report));
        out.push_str("\n\n");
        out.push_str(&facts(report));
        out.push_str("\n\n## Current behaviour\n\n");
        out.push_str(&current(report));
        out.push_str("\n\n## Wanted\n\n");
        out.push_str(&wanted(report));
        out.push_str("\n\n## Acceptance\n\n");
        out.push_str(&acceptance(report));
        out.push('\n');
        out
    }

    /// **Section 1.** The first line, read from the record.
    pub fn provenance(report: &Report) -> String {
        let window = format!(
            "{}x{}",
            report.window.physical[0], report.window.physical[1]
        );
        let screen = if report.screen.is_empty() { "no screen".to_owned() } else { report.screen.clone() };
        let project = report
            .project
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or("no project");
        let map = report.map.as_deref().unwrap_or("no map");
        format!(
            "**From the owner's capture, `{}`** — Dark Factory {}, {}, {}, {} at `ui_scale` {}, {screen} {project} / {map}, {}.",
            report.stem,
            report.app_version,
            audience_word(report.audience),
            window,
            report.window.logical[0].round(),
            report.window.ui_scale,
            when(report.taken_at_ms),
        )
    }

    /// **Section 2.** The picked picture, and the frame beneath it.
    pub fn pictures(report: &Report) -> String {
        let frame = raw_url("main", &report.stem, &report.picture.file);
        match report.picks_picture.as_ref() {
            Some(picks) => format!(
                "![the thing the note points at]({})\n\nFrame: ![whole window]({frame})",
                raw_url("main", &report.stem, &picks.file)
            ),
            // A screen pick is the whole picture already; there is nothing a second one adds.
            None => format!("Frame: ![whole window]({frame})"),
        }
    }

    /// **Section 3.** The note, verbatim, blockquoted. Never summarised.
    pub fn note(report: &Report) -> String {
        let said = if report.note.trim().is_empty() { "*(the capture carried no note)*" } else { report.note.trim_end() };
        said.lines().map(|line| format!("> {line}")).collect::<Vec<_>>().join("\n")
    }

    /// **Section 4.** What each pick names, and the numbers the record carries for it.
    pub fn facts(report: &Report) -> String {
        let mut out = String::from("## Measured facts\n\n");
        for (i, pick) in report.picks.iter().enumerate() {
            out.push_str(&format!("- **Pick {}**: {}\n", i + 1, describe(pick)));
        }
        if !report.relations.is_empty() {
            out.push_str("\nHow the picks sit against each other:\n\n");
            for pair in &report.relations {
                out.push_str(&format!(
                    "- picks {} and {}: {:?}, {} px² shared, {} in front\n",
                    pair.a + 1,
                    pair.b + 1,
                    pair.kind,
                    pair.overlap_px2.round(),
                    pair.front + 1
                ));
            }
        }
        if let Some(log) = report.log.as_deref() {
            out.push_str(&format!("\nThe editor's log tail is `{}` in the same folder.\n", log));
        }
        out
    }

    /// **Section 5**, where the record can be read for what it says about the picture: the tool armed,
    /// the screen, the interface scale. What the code is doing is a person's sentence, not the
    /// record's, so this section says what the record states and stops.
    fn current(report: &Report) -> String {
        let mut lines = Vec::new();
        if let Some(tool) = report.tool.as_deref() {
            lines.push(format!("The `{tool}` tool was armed."));
        }
        lines.push(format!(
            "The editor was on the **{}** screen{}.",
            report.screen,
            report.map.as_deref().map(|m| format!(", map `{m}`")).unwrap_or_default()
        ));
        lines.push(format!(
            "The layout was drawn at `ui_scale` {} ({}x{} logical pixels, scale factor {}).",
            report.window.ui_scale, report.window.logical[0].round(), report.window.logical[1].round(), report.window.scale_factor
        ));
        lines.push(
            "**What is responsible is not in the record.** Read the file and the symbol the note points at, and say so \
             here before this issue is worked — a section that says `the divider is too thick` costs a pass an hour."
                .to_owned(),
        );
        lines.join("\n\n")
    }

    /// **Section 6**, the note's ask, checkable.
    fn wanted(report: &Report) -> String {
        format!(
            "What the words above ask for, stated so a test can tell whether it happened. The capture is of \
             **{}**; the note is the evidence, and a change that makes the next capture of the same \
             thing different is the test.\n\n**This section is the filing person's** — the record says where \
             the pointer was and what the screen held, and no more.",
            describe(&report.picks[0])
        )
    }

    /// **Section 7**, the boxes.
    fn acceptance(_report: &Report) -> String {
        "- [ ] A headless test reproduces the defect the note names, and fails before the fix.\n\
         - [ ] The same test passes after it.\n\
         - [ ] Every behaviour named above is proved by its own test, not by the suite being green.\n\
         - [ ] The changelog line names the test that proves it."
            .to_owned()
    }

    /// **One pick, as a reader acts on it.**
    fn describe(pick: &Pick) -> String {
        match &pick.subject {
            Subject::Element(element) => {
                let path: Vec<String> = element
                    .path
                    .iter()
                    .map(|step| {
                        let name = step.name.clone().unwrap_or_else(|| "unnamed".to_owned());
                        match (&step.role, &step.text) {
                            (Some(role), Some(text)) => format!("{name} ({role}) \"{text}\""),
                            (Some(role), None) => format!("{name} ({role})"),
                            (None, Some(text)) => format!("{name} \"{text}\""),
                            (None, None) => name,
                        }
                    })
                    .collect();
                format!(
                    "element, `rect_px` [{}, {}, {}, {}] — path {} — pointer at ({}, {})",
                    element.rect_px[0],
                    element.rect_px[1],
                    element.rect_px[2],
                    element.rect_px[3],
                    path.join(" > "),
                    pick.at[0].round(),
                    pick.at[1].round()
                )
            }
            Subject::Area { rect_px } => format!(
                "area, `rect_px` [{}, {}, {}, {}] — pointer at ({}, {})",
                rect_px[0], rect_px[1], rect_px[2], rect_px[3],
                pick.at[0].round(), pick.at[1].round()
            ),
            Subject::Screen => "the whole screen".to_owned(),
            Subject::Scene(scene) => {
                let cell = scene
                    .cell
                    .map(|c| format!(", cell [{}, {}]", c[0], c[1]))
                    .unwrap_or_default();
                format!(
                    "scene point, world ({:.2}, {:.2}, {:.2}){cell}, camera at ({:.2}, {:.2}, {:.2}) looking ({:.3}, {:.3}, {:.3})",
                    scene.world[0],
                    scene.world[1],
                    scene.world[2],
                    scene.camera.translation[0],
                    scene.camera.translation[1],
                    scene.camera.translation[2],
                    scene.camera.forward[0],
                    scene.camera.forward[1],
                    scene.camera.forward[2],
                )
            }
        }
    }

    fn audience_word(audience: Audience) -> &'static str {
        match audience {
            Audience::Developers => "developers",
            Audience::Project => "project",
        }
    }

    /// **The clock, as `YYYY-MM-DD HH:MM` in UTC**, from the record's Unix milliseconds.
    ///
    /// Hand-rolled rather than a date crate: this is the only place the model needs a calendar, and a
    /// dependency for one line of prose is a dependency every consumer of the engine-free core pays
    /// for.
    fn when(taken_at_ms: u64) -> String {
        let secs = taken_at_ms / 1000;
        let (days, rem) = (secs / 86_400, secs % 86_400);
        let (hour, minute) = (rem / 3600, (rem % 3600) / 60);
        let (year, month, day) = civil_from_days(days as i64);
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC")
    }

    /// **A day count since 1970-01-01 as a civil date**, Hinnant's `civil_from_days`.
    fn civil_from_days(days: i64) -> (i64, u32, u32) {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (if m <= 2 { y + 1 } else { y }, m, d)
    }
}

/// **The clock of one developer report** (`docs/design/hot-chrome.md` C7; HC-13 #780, HC-14 #781): a line for each step of the loop from
/// the person's `Cmd+D` to their verdict, in `<stem>_clock.jsonl` beside the report's own files.
///
/// **The file is the one record of where a report is in the loop.** The editor that saved the report, the editor that
/// restarted after a relaunch and the MCP server all read the same lines, so a report's state survives the editor that wrote it.
/// A line is `{"mark": "...", "at_ms": ...}`; [`clock::Mark::Reported`] is written when the report is saved, so a report with **no clock file
/// is one from before the clock** and is never handed to an agent: only a report that was `reported` and not yet `delivered` waits
/// in the inbox.
///
/// The file's extension is `jsonl`, so [`read_reports`], which reads only `.json`, never mistakes it for a report.
pub mod clock {
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    use serde::{Deserialize, Serialize};

    /// What a report's clock file is called after its stem: `feedback-<ms>_clock.jsonl`.
    pub const FILE_SUFFIX: &str = "_clock.jsonl";

    /// **A step of the loop**, in the order a report meets them.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Mark {
        /// The person saved the report.
        Reported,
        /// The open editor development agent was handed it and said so (`editor/report_ack`).
        Delivered,
        /// The agent's own patch changed the first chrome file after delivery.
        FirstWrite,
        /// The editor read that write's revision and used it (an `Applied` verdict); the line carries `apply_ms`.
        Applied,
        /// The agent asked for a relaunch on the build it made.
        Relaunched,
        /// The tools server took a still or a snip on the editor development surface.
        Proof,
        /// The agent closed the report with the person's answer.
        Verdict,
    }

    impl Mark {
        /// **Whether a report's clock may hold this mark more than once**: an agent relaunches and looks again until it is right, and the
        /// last `proof` is the one the person was shown. Every other step happens once.
        pub fn repeats(self) -> bool {
            matches!(self, Mark::Relaunched | Mark::Proof)
        }
    }

    /// **The person's answer to a report.**
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Verdict {
        /// The person looked and the report is mended.
        Fixed,
        /// The person looked and it is not.
        NotFixed,
    }

    /// **One line of a clock file**: `{"mark": "...", "at_ms": ...}`, and for two marks one more field.
    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct MarkLine {
        pub mark: Mark,
        /// When, in milliseconds since the Unix epoch.
        pub at_ms: u64,
        /// On [`Mark::Applied`]: milliseconds from the write to the verdict that applied it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub apply_ms: Option<u64>,
        /// On [`Mark::Verdict`]: the person's answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub verdict: Option<Verdict>,
    }

    impl MarkLine {
        /// A line for `mark` at `at_ms`, with no detail.
        pub fn new(mark: Mark, at_ms: u64) -> MarkLine {
            MarkLine { mark, at_ms, apply_ms: None, verdict: None }
        }
    }

    /// The clock file's name for the report `stem`.
    pub fn file(stem: &str) -> String {
        format!("{stem}{FILE_SUFFIX}")
    }

    /// **Milliseconds since the Unix epoch**, for a mark made now; `0` for a clock set before it.
    pub fn now_ms() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }

    /// **Every line of the report `stem`'s clock, in the order written.** A report with no clock file has no lines. A line that does
    /// not read is an error naming the file and the line, never skipped: a clock that lost a line would time the loop wrong.
    pub fn read(dir: &Path, stem: &str) -> Result<Vec<MarkLine>, String> {
        let path = dir.join(file(stem));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        text.lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(n, line)| serde_json::from_str::<MarkLine>(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1)))
            .collect()
    }

    /// **Add a line for `mark` at `at_ms` to the report `stem`'s clock** ([`append_line`] for a line with detail).
    pub fn append(dir: &Path, stem: &str, mark: Mark, at_ms: u64) -> Result<bool, String> {
        append_line(dir, stem, MarkLine::new(mark, at_ms))
    }

    /// **Add `line` to the report `stem`'s clock.** A step happens once and its first time is the time, so a mark that is already there is
    /// left as it is and the answer says so (`false`); [`Mark::repeats`] marks are added each time.
    pub fn append_line(dir: &Path, stem: &str, line: MarkLine) -> Result<bool, String> {
        if !line.mark.repeats() && read(dir, stem)?.iter().any(|held| held.mark == line.mark) {
            return Ok(false);
        }
        let path = dir.join(file(stem));
        // **The whole file is written whole** ([`crate::atomic_file`]), so a reader of the clock never sees half a line; the editor is
        // the only writer, so there is no second append to lose.
        let mut text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        text.push_str(&serde_json::to_string(&line).map_err(|e| format!("{}: {e}", path.display()))?);
        text.push('\n');
        crate::atomic_file::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(true)
    }

    /// **The newest report whose clock says `wanted`**, or `None`. Read from the clock files alone, so asking is cheap and a report from
    /// before the clock (no file) is never found. A stem sorts as its millisecond does (`feedback-<13 digits>`), so the newest is the
    /// greatest.
    fn newest_where(dir: &Path, wanted: impl Fn(&[MarkLine]) -> bool) -> Result<Option<String>, String> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        };
        let mut stems: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str().and_then(|name| name.strip_suffix(FILE_SUFFIX)).map(str::to_owned))
            .collect();
        stems.sort_unstable_by(|a, b| b.cmp(a));
        for stem in stems {
            if wanted(&read(dir, &stem)?) {
                return Ok(Some(stem));
            }
        }
        Ok(None)
    }

    fn has(lines: &[MarkLine], mark: Mark) -> bool {
        lines.iter().any(|line| line.mark == mark)
    }

    /// **The stem of the newest report that was saved and not yet handed to an agent**, or `None`.
    pub fn undelivered(dir: &Path) -> Result<Option<String>, String> {
        newest_where(dir, |lines| has(lines, Mark::Reported) && !has(lines, Mark::Delivered))
    }

    /// **The stem of the newest open report**, or `None`: one that was handed to an agent and has no verdict yet. A newer report
    /// handed over while an older one is open takes the clock's marks, so a report left open never holds the loop.
    pub fn open(dir: &Path) -> Result<Option<String>, String> {
        newest_where(dir, |lines| has(lines, Mark::Delivered) && !has(lines, Mark::Verdict))
    }

    /// How many milliseconds make a second, for the clock's three figures.
    const MS_PER_S: f64 = 1000.0;

    /// **A report's clock, read back**: its marks and the three figures of the loop.
    #[derive(Clone, Debug, PartialEq, Serialize)]
    pub struct Clock {
        /// Every line, in the order written.
        pub marks: Vec<MarkLine>,
        /// Seconds from `reported` to `delivered`: how long the report waited for the agent.
        pub wait_s: Option<f64>,
        /// Seconds from `delivered` to the last `proof`: the agent's work.
        pub work_s: Option<f64>,
        /// Seconds from the last `proof` to the `verdict`: the person's look.
        pub look_s: Option<f64>,
        /// Milliseconds from the agent's first applied write to its `Applied` verdict: the one-second promise, measured.
        pub apply_ms: Option<u64>,
    }

    /// **The three figures of the loop, from a report's marks.** A figure is `None` until both of its marks are there. `proof` repeats,
    /// and the last is the one the person looked at.
    pub fn summarise(marks: Vec<MarkLine>) -> Clock {
        let last = |mark: Mark| marks.iter().rev().find(|line| line.mark == mark);
        let between = |from: Mark, to: Mark| match (last(from), last(to)) {
            (Some(from), Some(to)) => Some(to.at_ms.saturating_sub(from.at_ms) as f64 / MS_PER_S),
            _ => None,
        };
        let wait_s = between(Mark::Reported, Mark::Delivered);
        let work_s = between(Mark::Delivered, Mark::Proof);
        let look_s = between(Mark::Proof, Mark::Verdict);
        let apply_ms = last(Mark::Applied).and_then(|line| line.apply_ms);
        Clock { marks, wait_s, work_s, look_s, apply_ms }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(file: &str) -> Picture {
        Picture {
            file: file.to_owned(),
            size: [1280, 720],
        }
    }

    /// A pick of `subject`, with the pointer at `at`.
    fn pick(subject: Subject, at: [f32; 2]) -> Pick {
        Pick { subject, at, chrome: None }
    }

    fn report(taken_at_ms: u64, picks: Vec<Pick>) -> Report {
        let rects = rects_of(&picks);
        let front: Vec<usize> = (0..picks.len()).collect();
        Report {
            version: FEEDBACK_VERSION,
            stem: stem(taken_at_ms),
            taken_at_ms,
            audience: Audience::Developers,
            app_version: "0.2.3".into(),
            screen: "editor".into(),
            project: Some("/tmp/project".into()),
            map: Some("m".into()),
            tool: Some("Place".into()),
            window: WindowRecord {
                physical: [1280, 720],
                logical: [640.0, 360.0],
                scale_factor: 2.0,
                ui_scale: 1.2,
            },
            relations: pairs(&picks, &rects, &front),
            picks,
            note: "the panel is cut off".into(),
            picture: picture("feedback-1.png"),
            picks_picture: None,
            log: None,
        }
    }

    /// Each pick's rectangle, or `None` where its subject has none.
    fn rects_of(picks: &[Pick]) -> Vec<Option<[f32; 4]>> {
        picks
            .iter()
            .map(|pick| match &pick.subject {
                Subject::Element(element) => Some(element.rect_px),
                Subject::Area { rect_px } => Some(*rect_px),
                Subject::Screen | Subject::Scene(_) => None,
            })
            .collect()
    }

    fn element() -> Subject {
        Subject::Element(Element {
            entity: 42,
            rect_px: [10.0, 20.0, 110.0, 60.0],
            path: vec![
                PathStep {
                    name: Some("panel".into()),
                    role: Some("Panel".into()),
                    control: None,
                    text: None,
                },
                PathStep {
                    name: None,
                    role: Some("Button".into()),
                    control: Some("Back".into()),
                    text: Some("Save".into()),
                },
            ],
        })
    }

    fn scene() -> Subject {
        Subject::Scene(Scene {
            world: [1.0, 0.0, 2.0],
            map: Some([1.0, 2.0]),
            cell: Some([1, 2]),
            placement: Some("chair_3".into()),
            camera: CameraPose {
                translation: [0.0, 12.0, 12.0],
                forward: [0.0, -1.0, -1.0],
            },
        })
    }

    fn fresh_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("blueprint_feedback_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// **Every kind of subject survives the round trip**, screen and scene and area and element, in
    /// one report of each — and then a report of two, because the thing a single-pick record never
    /// proved is that the list and the relation between its entries survive it.
    ///
    /// The record is written by one function and read by another program, so a field that does not
    /// survive is a field an agent silently never sees.
    #[test]
    fn a_report_of_every_subject_round_trips() {
        for (i, subject) in [
            Subject::Screen,
            Subject::Area {
                rect_px: [4.0, 8.0, 240.0, 160.0],
            },
            element(),
            scene(),
        ]
        .into_iter()
        .enumerate()
        {
            let mut wanted = report(i as u64 + 1, vec![pick(subject, [7.0, 11.0])]);
            wanted.picks_picture = Some(picture("feedback-1_picks.png"));
            let text = serde_json::to_string_pretty(&wanted).expect("a report encodes");
            let got: Report = serde_json::from_str(&text).expect("and decodes");
            assert_eq!(got, wanted, "case {i}");
        }

        // Two picks, one inside the other, with the relation worked out and stored.
        let wanted = report(
            9,
            vec![
                pick(element(), [20.0, 30.0]),
                pick(
                    Subject::Area {
                        rect_px: [40.0, 30.0, 80.0, 50.0],
                    },
                    [60.0, 40.0],
                ),
            ],
        );
        assert_eq!(wanted.relations.len(), 1, "two picks make one pair");
        let text = serde_json::to_string_pretty(&wanted).expect("a report encodes");
        let got: Report = serde_json::from_str(&text).expect("and decodes");
        assert_eq!(got, wanted);
    }

    /// A subject kind is a tag a reader can match on, not a shape to guess at — and a
    /// [`PairKind`] is a lowercase string, because an agent branches on it.
    #[test]
    fn a_pick_names_its_kind() {
        let text = serde_json::to_string(&pick(element(), [1.0, 2.0])).unwrap();
        assert!(
            text.contains(r#"{"kind":"element""#) && text.contains(r#""at":[1.0,2.0]"#),
            "{text}"
        );
        let text = serde_json::to_string(&Subject::Screen).unwrap();
        assert_eq!(text, r#"{"kind":"screen"}"#);
        assert_eq!(
            serde_json::to_string(&Audience::Project).unwrap(),
            r#""project""#
        );
        for (kind, wanted) in [
            (PairKind::Contains, r#""contains""#),
            (PairKind::Overlaps, r#""overlaps""#),
            (PairKind::Touches, r#""touches""#),
            (PairKind::Apart, r#""apart""#),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), wanted);
        }
    }

    /// **An unknown field is refused**, so a record from a later version says so instead of dropping
    /// the field an agent needed.
    #[test]
    fn an_unknown_field_is_refused() {
        let mut value =
            serde_json::to_value(report(1, vec![pick(Subject::Screen, [0.0, 0.0])])).unwrap();
        value["severity"] = serde_json::json!("high");
        let err = serde_json::from_value::<Report>(value).expect_err("refused");
        assert!(err.to_string().contains("unknown field"), "{err}");
    }

    #[test]
    fn the_stem_is_the_prefix_and_the_millisecond() {
        assert_eq!(stem(1_700_000_000_123), "feedback-1700000000123");
        assert_eq!(picture_file("feedback-7"), "feedback-7.png");
        assert_eq!(picks_picture_file("feedback-7"), "feedback-7_picks.png");
        assert_eq!(record_file("feedback-7"), "feedback-7.json");
        assert_eq!(log_file("feedback-7"), "feedback-7.log");
    }

    /// **One pair per two picks, and every relation is the geometry's answer**: the shared area for an
    /// overlap, nothing for a meeting edge or a gap, and the front-most of the two by its stack index.
    #[test]
    fn pairs_names_overlap_touches_and_apart() {
        let square = |x: f32, y: f32, side: f32| [x, y, x + side, y + side];
        let picks = vec![
            pick(Subject::Area { rect_px: [0.0; 4] }, [0.0, 0.0]),
            pick(Subject::Area { rect_px: [0.0; 4] }, [0.0, 0.0]),
            pick(Subject::Area { rect_px: [0.0; 4] }, [0.0, 0.0]),
        ];
        let rects = vec![
            Some(square(0.0, 0.0, 4.0)),
            Some(square(3.0, 3.0, 4.0)),
            Some(square(9.0, 9.0, 1.0)),
        ];
        // The third pick is drawn in front of the first two, and the second is behind both.
        let front = vec![2, 1, 0];
        let got = pairs(&picks, &rects, &front);
        assert_eq!(got.len(), 3, "three picks are three pairs, not six: {got:?}");

        let first = got.iter().find(|p| (p.a, p.b) == (0, 1)).expect("(0, 1)");
        assert_eq!(first.kind, PairKind::Overlaps);
        assert_eq!(first.overlap_px2, 1.0, "1 × 1 of shared corner");
        assert_eq!(first.front, 1, "the second pick is nearer the front");

        let apart = got.iter().find(|p| (p.a, p.b) == (0, 2)).expect("(0, 2)");
        assert_eq!(apart.kind, PairKind::Apart);
        assert_eq!(apart.overlap_px2, 0.0);
        assert_eq!(apart.front, 2);

        // A box that only meets another along an edge: the interiors share nothing, the edges touch.
        let touching = pairs(
            &picks[..2],
            &[Some(square(0.0, 0.0, 4.0)), Some(square(4.0, 0.0, 4.0))],
            &[0, 1],
        );
        assert_eq!(touching[0].kind, PairKind::Touches, "{touching:?}");
        assert_eq!(touching[0].overlap_px2, 0.0);
    }

    /// **An enclosing rectangle is `Contains`, not `Overlaps`** — the distinction is the whole reason
    /// a report of two elements can say "this label is inside that panel" rather than "these two
    /// share pixels".
    #[test]
    fn an_enclosing_rect_is_contains_not_overlaps() {
        let picks = vec![
            pick(Subject::Area { rect_px: [0.0; 4] }, [0.0, 0.0]),
            pick(Subject::Area { rect_px: [0.0; 4] }, [0.0, 0.0]),
        ];
        // The outer one first, then the same pair the other way round: containment does not depend on
        // which pick was made first.
        let outer = Some([0.0, 0.0, 100.0, 80.0]);
        let inner = Some([20.0, 10.0, 60.0, 40.0]);
        for rects in [vec![outer, inner], vec![inner, outer]] {
            let got = pairs(&picks, &rects, &[0, 1]);
            assert_eq!(got[0].kind, PairKind::Contains, "{rects:?}");
            assert_eq!(got[0].overlap_px2, 1200.0, "40 × 30, the inner box");
        }
        // The same rectangle twice encloses itself, and its overlap is its whole area.
        let same = pairs(&picks, &[outer, outer], &[0, 1]);
        assert_eq!(same[0].kind, PairKind::Contains);
        assert_eq!(same[0].overlap_px2, 8000.0);
    }

    /// **A pick with no rectangle is compared to nothing**, and says so: `Apart`, no area, `a` in
    /// front. The pair is still emitted, because an agent that was told two things were picked must
    /// be told there are two.
    #[test]
    fn a_pick_without_a_rectangle_is_apart_from_everything() {
        let picks = vec![
            pick(Subject::Screen, [0.0, 0.0]),
            pick(Subject::Area { rect_px: [0.0; 4] }, [1.0, 1.0]),
        ];
        let got = pairs(&picks, &[None, Some([0.0, 0.0, 10.0, 10.0])], &[0, 1]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, PairKind::Apart);
        assert_eq!(got[0].overlap_px2, 0.0);
        assert_eq!(got[0].front, 0);
    }

    /// **The newest reads first**, by the millisecond it was taken at.
    #[test]
    fn the_reader_lists_the_newest_first() {
        let dir = fresh_dir("newest");
        std::fs::create_dir_all(&dir).unwrap();
        for ms in [3u64, 1, 2] {
            let stem = stem(ms);
            std::fs::write(dir.join(picture_file(&stem)), b"png").unwrap();
            let text = serde_json::to_string(&report(ms, vec![pick(Subject::Screen, [0.0, 0.0])]))
                .unwrap();
            std::fs::write(dir.join(record_file(&stem)), text).unwrap();
        }
        let (reports, problems) = read_reports(&dir);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            reports.iter().map(|r| r.taken_at_ms).collect::<Vec<_>>(),
            vec![3, 2, 1]
        );
        assert_eq!(reports[0].picture.file, "feedback-3.png");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **A file that is not a report is named, never a panic**, and a record with no picture is
    /// named too — the list still answers.
    #[test]
    fn the_reader_names_what_is_not_a_report() {
        let dir = fresh_dir("problems");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("feedback-9.json"), "{\"nope\": true}").unwrap();
        let stem = stem(10);
        let text =
            serde_json::to_string(&report(10, vec![pick(Subject::Screen, [0.0, 0.0])])).unwrap();
        std::fs::write(dir.join(record_file(&stem)), text).unwrap();
        let (reports, problems) = read_reports(&dir);
        assert!(reports.is_empty(), "{reports:?}");
        assert_eq!(problems.len(), 2, "{problems:?}");
        // The order is the folder's, not the reader's: two problems, both named, neither hidden.
        assert!(
            problems.iter().any(|p| p.contains("feedback-9.json is not a feedback report")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p
                .contains("feedback-10.json has no picture")
                && p.contains("not listed")),
            "{problems:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **A record from an older version is named, not read.** Version 1 has a `subject` key this
    /// build does not know, so without the version check the reader would say "unknown field
    /// `subject`" — true, and useless: the answer is that the file is one version old.
    #[test]
    fn a_record_from_an_older_version_is_named_not_read() {
        let dir = fresh_dir("version");
        std::fs::create_dir_all(&dir).unwrap();
        let stem = stem(11);
        std::fs::write(dir.join(picture_file(&stem)), b"png").unwrap();
        // A version-1 file as it was actually written: `subject`, `subject_picture`, version 1.
        let old = serde_json::json!({
            "version": 1,
            "stem": stem,
            "taken_at_ms": 11,
            "audience": "developers",
            "app_version": "0.2.3",
            "screen": "editor",
            "project": null,
            "map": null,
            "tool": null,
            "window": {
                "physical": [1280, 720],
                "logical": [640.0, 360.0],
                "scale_factor": 2.0,
                "ui_scale": 1.2,
            },
            "subject": {"kind": "screen"},
            "note": "",
            "picture": {"file": "feedback-11.png", "size": [1280, 720]},
            "subject_picture": null,
            "log": null,
        });
        std::fs::write(
            dir.join(record_file(&stem)),
            serde_json::to_string(&old).unwrap(),
        )
        .unwrap();
        let (reports, problems) = read_reports(&dir);
        assert!(reports.is_empty(), "{reports:?}");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("is version 1, and this build reads 2"),
            "{problems:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder that is not there has no reports and no problems: a first run is not a fault.
    #[test]
    fn a_missing_folder_is_no_reports() {
        let dir = fresh_dir("missing");
        assert_eq!(read_reports(&dir), (Vec::new(), Vec::new()));
    }

    #[test]
    fn the_log_tail_is_the_last_lines_and_keeps_its_newline() {
        assert_eq!(last_lines("a\nb\nc\n", 2), "b\nc\n");
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a\nb\n", 10), "a\nb\n");
        assert_eq!(last_lines("", 10), "");
        assert_eq!(last_lines("a\nb\n", 0), "");
    }
}
