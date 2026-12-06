//! **The semantic panel** (bevy_siren#32, #33, #34): describe a sound in words, see three tracks with their scores and where they
//! came from, pick one, and see what fits beside it.
//!
//! # What it draws
//!
//! - **A description field and Search.** Enter in the field searches too, as it does in a find bar. The answer is the crate's
//!   `search_music`: at most [`RESULT_ROWS`] tracks, best first, each with its score, the breakdown of that score by signal
//!   and its provenance (licence, source, author), or the sentence that says none was recorded.
//! - **Pick.** The picked track is the **anchor**: the compatibility view then asks the crate for the music
//!   ([`COMPATIBLE_MUSIC_ROWS`]) and the effects ([`COMPATIBLE_EFFECT_ROWS`]) that fit beside it, and shows them as the same
//!   kind of row.
//! - **Keep.** A row the person wants in the palette. The anchor and the palette are saved in `family/bevy_siren.yaml`
//!   (`audio_panel::SirenFile`) and read back when the project opens, so a choice survives closing the editor.
//! - **Audition** on every row, through the one path the Audition button uses (`audio_panel::start_audition`): the row's
//!   cue is put into the crate's cue table and a `Play` is written, so the crate's buses and its voice budget decide, and the
//!   panel shows the bus, its voices against the budget, and the log entry the crate wrote.
//!
//! # Three states for each of the three lists
//!
//! The results, the compatible music and the compatible effects are each [`Listing::Empty`] (nothing asked yet, and what to do
//! about it), [`Listing::Loading`] (the library is working: the search runs on its own thread, because embedding a
//! description is a model call and a frame must not wait on it) or [`Listing::Failed`] (the library's own reason, verbatim: an
//! index that is missing or was refused says so, and never reads as an empty list). A [`Listing::Ready`] list with no tracks
//! says why it is short.
//!
//! # The search is behind a trait
//!
//! The crate's search needs the ONNX Runtime, which is its `semantic` feature and a download at build time, so the panel talks
//! to [`MusicLibrary`]. With the editor's `siren_semantic` feature the library is the crate's own tool surface
//! (`semantic_library`); a test supplies a deterministic one. There is no inference code in this crate.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewCall};

use crate::audio_panel::SemanticChoice;
use crate::editor::EditorState;
use crate::project::Project;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// How many tracks a description returns: *describe, see three, pick one* (bevy_siren#29's workflow, `tools::DEFAULT_K`).
pub const RESULT_ROWS: usize = 3;

/// How many compatible music tracks the anchor's view shows, the crate's own default for music.
pub const COMPATIBLE_MUSIC_ROWS: usize = 3;

/// How many compatible effects the anchor's view shows, the crate's own default for effects (`server::SFX_DEFAULT_K`).
pub const COMPATIBLE_EFFECT_ROWS: usize = 6;

/// The bus a music row auditions on: the crate's own `Music` bus (`SirenSettings::DEFAULT_BUSES`).
pub const MUSIC_BUS: &str = "Music";

/// The bus an effect row auditions on: the crate's own `Effects` bus.
pub const EFFECTS_BUS: &str = "Effects";

/// **The namespace an audition's cue is in**, so it cannot collide with a project's own cue names: the crate's
/// `tools::audition_cue_name` spelled once more, because that function is behind the feature this module does not need.
pub const AUDITION_CUE_PREFIX: &str = "audition.";

/// How many hex digits an asset's id has: a 64-bit content hash, 16 lowercase characters (bevy_siren ADR 0007's `asset_id`).
pub const ASSET_ID_HEX_DIGITS: usize = 16;

/// How many of an id's leading digits a row shows beside the track's name.
pub const SHORT_ID_DIGITS: usize = 8;

/// The folder under the project's `assets/` the crate's sounds are loaded from (`audio_panel::read_audio`'s own).
pub const AUDIO_DIR: &str = "audio";

/// What the person is told while the panel has no library to ask, in a build that does not have the crate's search.
#[cfg(not(feature = "siren_semantic"))]
pub const NO_SEARCH: &str = "this editor was built without the crate's semantic search: build it with `--features siren_semantic`";

/// What the person is told before the project's library has opened.
#[cfg(feature = "siren_semantic")]
pub const NO_SEARCH: &str = "the project's music library has not opened yet";

/// **An asset's identity: its content hash**, never a path (a path is absolute to the machine that indexed it).
///
/// Written in the project's file and shown to a person as 16 lowercase hex digits, the crate's own `asset_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(pub u64);

impl std::fmt::Display for AssetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:0width$x}", self.0, width = ASSET_ID_HEX_DIGITS)
    }
}

impl std::str::FromStr for AssetId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text.len() != ASSET_ID_HEX_DIGITS || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(format!("`{text}` is not an asset id: it is {ASSET_ID_HEX_DIGITS} lowercase hex digits"));
        }
        u64::from_str_radix(text, 16).map(AssetId).map_err(|e| format!("`{text}` is not an asset id: {e}"))
    }
}

impl serde::Serialize for AssetId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for AssetId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// **One signal's part of a score**: what it saw, how much the project cares, and what it added (bevy_siren's `Contribution`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScorePart {
    /// The signal's name: `semantic`, `acoustic`, `tempo` or `key`.
    pub signal: String,
    /// What the signal saw, in its own units; `None` when it had nothing to say for this pair (a missing signal is not a zero).
    pub raw: Option<f32>,
    /// The weight the project gave the signal.
    pub weight: f32,
    /// What it added to the score: `raw * weight`.
    pub contribution: f32,
}

/// **Where a track came from**, as the library recorded it. A field the library did not record is `None`, never an empty string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Provenance {
    /// The licence as it was recorded: `CC0-1.0`, `CC-BY-4.0`.
    pub licence: Option<String>,
    /// A URL or a named pack.
    pub source: Option<String>,
    /// Who to credit.
    pub author: Option<String>,
}

impl Provenance {
    /// The line a row shows: the recorded fields in one line, or the sentence that says nothing was recorded.
    pub fn line(&self, words: &Words) -> String {
        let fields: Vec<String> = [
            self.licence.clone(),
            self.source.clone(),
            self.author.as_ref().map(|author| words.format(BY_AUTHOR, &[("author", author)])),
        ]
        .into_iter()
        .flatten()
        .collect();
        if fields.is_empty() { words.text(NOT_RECORDED).to_owned() } else { fields.join(words.text(JOINER)) }
    }
}

/// **One result, with its reasons** — enough for a person to choose without another round trip.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The track's identity.
    pub asset: AssetId,
    /// What a person calls it: the file's name in the library.
    pub name: String,
    /// The ensemble's score.
    pub score: f32,
    /// The embedding similarity on the model's own scale.
    pub similarity: f32,
    /// Each signal's part of the score, in the crate's fixed order.
    pub parts: Vec<ScorePart>,
    /// Where the track came from.
    pub provenance: Provenance,
}

impl Track {
    /// **The score's breakdown as one line**: each signal and what it added, `n/a` for one that was not measured.
    pub fn breakdown_line(&self, words: &Words) -> String {
        self.parts
            .iter()
            .map(|part| match part.raw {
                Some(_) => words.format(SIGNAL_ADDED, &[("signal", &part.signal), ("added", &format!("{:.2}", part.contribution))]),
                None => words.format(SIGNAL_MISSING, &[("signal", &part.signal)]),
            })
            .collect::<Vec<_>>()
            .join(words.text(JOINER))
    }
}

/// **An answer**: the tracks, and the library's own sentence about what it left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The tracks, best first.
    pub tracks: Vec<Track>,
    /// What the answer left out, so a short list is a fact and not a mystery.
    pub summary: String,
}

/// **Why the library could not answer**, in the sentence the panel shows verbatim: an index that is missing, one that was
/// refused (built by another model), a description it will not embed, an anchor it does not hold.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryRefused(pub String);

impl std::fmt::Display for LibraryRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// **The crate's tool surface, as the panel uses it** (bevy_siren's `search_music`, `compatible_music`, `compatible_sfx` and
/// `audition`). Calls may take a model's time, so the panel makes them off the frame's thread; hence `Send + Sync`.
pub trait MusicLibrary: Send + Sync + 'static {
    /// Find at most `k` tracks by describing them in words, best first.
    fn search_music(&self, description: &str, k: usize) -> Result<Found, LibraryRefused>;
    /// Music that fits beside `anchor`.
    fn compatible_music(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused>;
    /// Effects that fit beside `anchor`.
    fn compatible_sfx(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused>;
    /// **The sound to audition `asset` with**: its key under the project's `assets/audio/` (the crate's `SirenSounds` maps it to
    /// `assets/audio/<sound>`), or why it cannot be heard (not indexed, or no file on disk holds it). The bus is the panel's: a
    /// music row plays on [`MUSIC_BUS`] and an effect row on [`EFFECTS_BUS`].
    fn audition(&self, asset: AssetId) -> Result<String, LibraryRefused>;
}

/// **The panel's library**: opened, not opened yet, or unavailable with the reason.
#[derive(Clone, Default)]
pub enum Library {
    /// No library has been opened for this project.
    #[default]
    Unopened,
    /// The project's library.
    Open(Arc<dyn MusicLibrary>),
    /// The library could not be opened, and why: a missing index, one the crate refused.
    Unavailable(String),
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Library::Unopened => f.write_str("Library::Unopened"),
            Library::Open(_) => f.write_str("Library::Open(..)"),
            Library::Unavailable(why) => write!(f, "Library::Unavailable({why:?})"),
        }
    }
}

impl Library {
    /// An opened library.
    pub fn of(library: impl MusicLibrary) -> Library {
        Library::Open(Arc::new(library))
    }
}

/// **One of the three lists**, in one of its states.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Listing {
    /// Nothing has been asked.
    #[default]
    Empty,
    /// The library is working on it.
    Loading,
    /// It could not be answered, and the reason.
    Failed(String),
    /// The answer.
    Ready(Found),
}

/// Which of the three lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Results,
    Music,
    Effects,
}

/// **A search running off the frame's thread**: the receiving end of the one answer it will send.
struct Job {
    answer: Mutex<Receiver<Result<Found, LibraryRefused>>>,
}

/// What a poll of a [`Job`] found.
enum Polled {
    Waiting,
    Answered(Result<Found, LibraryRefused>),
    Lost,
}

impl Job {
    /// Run `work` on its own thread. The one place a thread starts, so the thread's name and the failure to start are said once.
    fn start(work: impl FnOnce() -> Result<Found, LibraryRefused> + Send + 'static) -> Result<Job, String> {
        let (sender, receiver) = channel();
        std::thread::Builder::new()
            .name("semantic-search".to_owned())
            .spawn(move || {
                // The panel may have moved on (a newer search replaced this one), and then nobody is listening.
                let _ = sender.send(work());
            })
            .map_err(|e| format!("the search could not start: {e}"))?;
        Ok(Job { answer: Mutex::new(receiver) })
    }

    fn poll(&self) -> Polled {
        let Ok(receiver) = self.answer.lock() else {
            return Polled::Lost;
        };
        match receiver.try_recv() {
            Ok(answer) => Polled::Answered(answer),
            Err(TryRecvError::Empty) => Polled::Waiting,
            Err(TryRecvError::Disconnected) => Polled::Lost,
        }
    }
}

/// **What the panel asked of the crate for one asset's audition**, so the row can show the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// The library or the panel refused before the crate was asked, and why.
    Refused(String),
    /// A `Play` for `cue` was written; the crate answers in its log.
    Started {
        /// The cue the play named.
        cue: String,
        /// The bus it plays on.
        bus: String,
    },
}

/// **The semantic panel's state**: what is typed, the library, the three lists, the anchor and the palette.
#[derive(Resource, Default)]
pub struct SemanticPanel {
    /// What the person typed.
    pub description: String,
    /// The library the three lists ask.
    pub library: Library,
    /// The tracks a description returned.
    pub results: Listing,
    /// The music that fits beside the anchor.
    pub music: Listing,
    /// The effects that fit beside the anchor.
    pub effects: Listing,
    /// The picked track: the compatibility view's anchor.
    pub anchor: Option<AssetId>,
    /// The tracks the person kept.
    pub palette: Vec<AssetId>,
    /// What each row's audition was last asked.
    pub auditions: BTreeMap<AssetId, Asked>,
    /// The searches in flight.
    jobs: Jobs,
    /// Whether the choice has changed since it was written to the project's file.
    unsaved: bool,
}

/// The three searches that may be in flight, one per list.
#[derive(Default)]
struct Jobs {
    results: Option<Job>,
    music: Option<Job>,
    effects: Option<Job>,
}

impl SemanticPanel {
    /// The list and the job of one slot.
    fn slot(&mut self, slot: Slot) -> (&mut Listing, &mut Option<Job>) {
        match slot {
            Slot::Results => (&mut self.results, &mut self.jobs.results),
            Slot::Music => (&mut self.music, &mut self.jobs.music),
            Slot::Effects => (&mut self.effects, &mut self.jobs.effects),
        }
    }

    /// The library, or the sentence that says why there is none.
    fn open_library(&self) -> Result<Arc<dyn MusicLibrary>, String> {
        match &self.library {
            Library::Open(library) => Ok(library.clone()),
            Library::Unavailable(why) => Err(why.clone()),
            Library::Unopened => Err(NO_SEARCH.to_owned()),
        }
    }

    /// **Ask the library for `slot`'s list on its own thread**, replacing any search of that list still in flight.
    fn ask(&mut self, slot: Slot, work: impl FnOnce(Arc<dyn MusicLibrary>) -> Result<Found, LibraryRefused> + Send + 'static) {
        let started = self.open_library().and_then(|library| Job::start(move || work(library)));
        let (listing, job) = self.slot(slot);
        match started {
            Ok(started) => {
                *listing = Listing::Loading;
                *job = Some(started);
            }
            Err(why) => {
                *listing = Listing::Failed(why);
                *job = None;
            }
        }
    }

    /// **Search for the description**, or say why not. An empty description is a refusal the panel names, not a search.
    pub fn search(&mut self, words: &Words) {
        let description = self.description.trim().to_owned();
        if description.is_empty() {
            self.results = Listing::Failed(words.text(EMPTY_DESCRIPTION).to_owned());
            self.jobs.results = None;
            return;
        }
        self.ask(Slot::Results, move |library| library.search_music(&description, RESULT_ROWS));
    }

    /// **Ask for what fits beside the anchor**; with no anchor both lists are empty again.
    fn ask_compatible(&mut self) {
        let Some(anchor) = self.anchor else {
            self.music = Listing::Empty;
            self.effects = Listing::Empty;
            self.jobs.music = None;
            self.jobs.effects = None;
            return;
        };
        self.ask(Slot::Music, move |library| library.compatible_music(anchor, COMPATIBLE_MUSIC_ROWS));
        self.ask(Slot::Effects, move |library| library.compatible_sfx(anchor, COMPATIBLE_EFFECT_ROWS));
    }

    /// **Pick a track**: it becomes the anchor, the compatibility view asks about it, and the choice is saved.
    pub fn pick(&mut self, asset: AssetId) {
        self.anchor = Some(asset);
        self.unsaved = true;
        self.ask_compatible();
    }

    /// **Keep a track in the palette**, or take it out again if it is already there; the choice is saved.
    pub fn keep(&mut self, asset: AssetId) {
        match self.palette.iter().position(|kept| *kept == asset) {
            Some(at) => {
                self.palette.remove(at);
            }
            None => self.palette.push(asset),
        }
        self.unsaved = true;
    }

    /// The choice as the project's file holds it.
    pub fn choice(&self) -> SemanticChoice {
        SemanticChoice { anchor: self.anchor, palette: self.palette.clone() }
    }

    /// **Take the choice the project's file holds**: the anchor and the palette a person chose in an earlier sitting.
    ///
    /// `None` is a file with no `semantic` section (or no file): an older project, which has chosen nothing. A choice the
    /// person has made and not yet saved wins over the file, so a read of the file a moment before the save cannot undo it.
    pub fn restore(&mut self, chosen: Option<SemanticChoice>) {
        if self.unsaved {
            return;
        }
        let chosen = chosen.unwrap_or_default();
        let moved = self.anchor != chosen.anchor;
        if !moved && self.palette == chosen.palette {
            return;
        }
        self.anchor = chosen.anchor;
        self.palette = chosen.palette;
        if moved {
            self.ask_compatible();
        }
    }

    /// **A library has just been opened**: ask again about the anchor a project restored before there was one to ask.
    pub fn library_opened(&mut self, library: Library) {
        self.library = library;
        self.ask_compatible();
    }

    /// Whether any search is in flight.
    pub fn has_pending(&self) -> bool {
        self.jobs.results.is_some() || self.jobs.music.is_some() || self.jobs.effects.is_some()
    }

    /// **Take every answer that has arrived**. A search whose thread ended without answering is a failure the panel names.
    pub fn poll(&mut self, words: &Words) {
        for slot in [Slot::Results, Slot::Music, Slot::Effects] {
            let (listing, job) = self.slot(slot);
            let Some(running) = job.as_ref() else { continue };
            *listing = match running.poll() {
                Polled::Waiting => continue,
                Polled::Answered(Ok(found)) => Listing::Ready(found),
                Polled::Answered(Err(refused)) => Listing::Failed(refused.0),
                Polled::Lost => Listing::Failed(words.text(NO_ANSWER).to_owned()),
            };
            *job = None;
        }
    }
}

// ── the words ────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// **The words the panel draws through Rust** (`src/words/semantic_panel.yaml`, HC-32, #799): the sentences of its lists, which a source formats each
/// frame so a saved words file redraws them. The headings, the field's words and the buttons' are the view's own.
const EMPTY_RESULTS: Word = Word("semantic_panel.empty_results");
const EMPTY_COMPATIBLE: Word = Word("semantic_panel.empty_compatible");
const SEARCHING: Word = Word("semantic_panel.searching");
const FAILED: Word = Word("semantic_panel.failed(why)");
const NOTHING_FIT: Word = Word("semantic_panel.nothing_fit(summary)");
const KEEP_A_TRACK: Word = Word("semantic_panel.keep_a_track");
const KEPT_NAMED: Word = Word("semantic_panel.kept_named(name,id)");
const KEPT_ASSET: Word = Word("semantic_panel.kept_asset(asset)");
const ANCHOR: Word = Word("semantic_panel.anchor(asset)");
const HEADLINE: Word = Word("semantic_panel.headline(number,name,score,id)");
const AUDITION_REFUSED: Word = Word("semantic_panel.audition_refused(why)");
const BUS_OF: Word = Word("semantic_panel.bus_of(line,voices)");
const BUS_LINE: Word = Word("semantic_panel.bus_line(line)");
const BUS_NAME: Word = Word("semantic_panel.bus_name(bus)");
const CUE_WAITING: Word = Word("semantic_panel.cue_waiting(cue)");
const NO_STORES: Word = Word("semantic_panel.no_stores");
const EMPTY_DESCRIPTION: Word = Word("semantic_panel.empty_description");
const NO_ANSWER: Word = Word("semantic_panel.no_answer");
const BY_AUTHOR: Word = Word("semantic_panel.by_author(author)");
const NOT_RECORDED: Word = Word("semantic_panel.not_recorded");
const JOINER: Word = Word("semantic_panel.joiner");
const SIGNAL_ADDED: Word = Word("semantic_panel.signal_added(signal,added)");
const SIGNAL_MISSING: Word = Word("semantic_panel.signal_missing(signal)");
const PICK: Word = Word("semantic_panel.pick");
const PICKED: Word = Word("semantic_panel.picked");
const KEEP: Word = Word("semantic_panel.keep");
const KEPT: Word = Word("semantic_panel.kept");

/// Every word the panel names from Rust, for the load that refuses a words file missing one.
const WORDS: [Word; 27] = [
    EMPTY_RESULTS, EMPTY_COMPATIBLE, SEARCHING, FAILED, NOTHING_FIT, KEEP_A_TRACK, KEPT_NAMED, KEPT_ASSET, ANCHOR, HEADLINE, AUDITION_REFUSED, BUS_OF, BUS_LINE, BUS_NAME,
    CUE_WAITING, NO_STORES, EMPTY_DESCRIPTION, NO_ANSWER, BY_AUTHOR, NOT_RECORDED, JOINER, SIGNAL_ADDED, SIGNAL_MISSING, PICK, PICKED, KEEP, KEPT,
];

// ── the drawn rows ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// **One result row, as drawn**: every string the person reads, so a frame that changes nothing writes nothing.
#[derive(Clone, Debug, PartialEq)]
struct RowView {
    asset: AssetId,
    /// The bus this row's audition plays on.
    bus: &'static str,
    headline: String,
    breakdown: String,
    provenance: String,
    picked: Option<bool>,
    kept: bool,
    audition: Vec<String>,
}

/// **One list, as drawn**: the sentences that stand in for rows, and the rows.
#[derive(Clone, Debug, Default, PartialEq)]
struct ListView {
    notes: Vec<String>,
    rows: Vec<RowView>,
}

/// **The whole panel, as drawn**.
#[derive(Clone, Debug, Default, PartialEq)]
struct View {
    results: ListView,
    palette: ListView,
    music: ListView,
    effects: ListView,
}

/// What the crate's stores say about an audition: the log entry and the bus, for the row's lines.
struct Heard<'a> {
    log: Option<&'a bevy_siren::SirenLog>,
    mix: Option<&'a bevy_siren::SirenMix>,
    settings: Option<&'a bevy_siren::SirenSettings>,
    words: &'a Words,
}

/// **What an audition shows under its row**: the bus with its voices against the budget, then the crate's newest log entry for
/// the cue — or the refusal that came before the crate was asked.
fn audition_lines(asked: &Asked, heard: &Heard) -> Vec<String> {
    let words = heard.words;
    match asked {
        Asked::Refused(why) => vec![words.format(AUDITION_REFUSED, &[("why", why)])],
        Asked::Started { cue, bus } => {
            let mut lines = Vec::new();
            if let Some(mix) = heard.mix {
                let line = crate::audio_panel::bus_rows(mix, std::slice::from_ref(bus)).into_iter().next().unwrap_or_default();
                lines.push(match heard.settings {
                    Some(settings) => words.format(BUS_OF, &[("line", &line), ("voices", &settings.max_voices.to_string())]),
                    None => words.format(BUS_LINE, &[("line", &line)]),
                });
            } else {
                lines.push(words.format(BUS_NAME, &[("bus", bus)]));
            }
            let entry = heard.log.and_then(|log| log.recent(bevy_siren::SirenLog::CAPACITY).find(|entry| entry.cue() == cue));
            lines.push(match entry {
                Some(entry) => entry.line(),
                None => words.format(CUE_WAITING, &[("cue", cue)]),
            });
            lines
        }
    }
}

fn list_view(panel: &SemanticPanel, listing: &Listing, empty: Word, can_pick: bool, bus: &'static str, heard: &Heard) -> ListView {
    let words = heard.words;
    match listing {
        Listing::Empty => ListView { notes: vec![words.text(empty).to_owned()], rows: Vec::new() },
        Listing::Loading => ListView { notes: vec![words.text(SEARCHING).to_owned()], rows: Vec::new() },
        Listing::Failed(why) => ListView { notes: vec![words.format(FAILED, &[("why", why)])], rows: Vec::new() },
        Listing::Ready(found) => ListView {
            notes: if found.tracks.is_empty() { vec![words.format(NOTHING_FIT, &[("summary", &found.summary)])] } else { Vec::new() },
            rows: found.tracks.iter().enumerate().map(|(n, track)| row_view(panel, n + 1, track, can_pick, bus, heard)).collect(),
        },
    }
}

fn row_view(panel: &SemanticPanel, number: usize, track: &Track, can_pick: bool, bus: &'static str, heard: &Heard) -> RowView {
    let words = heard.words;
    let id = track.asset.to_string();
    RowView {
        asset: track.asset,
        bus,
        headline: words.format(HEADLINE, &[("number", &number.to_string()), ("name", &track.name), ("score", &format!("{:.2}", track.score)), ("id", &id[..SHORT_ID_DIGITS])]),
        breakdown: track.breakdown_line(words),
        provenance: track.provenance.line(words),
        picked: can_pick.then(|| panel.anchor == Some(track.asset)),
        kept: panel.palette.contains(&track.asset),
        audition: panel.auditions.get(&track.asset).map(|asked| audition_lines(asked, heard)).unwrap_or_default(),
    }
}

/// **What the palette lists**: each kept track by the name a list on screen gives it, or by its id when none does.
fn palette_view(panel: &SemanticPanel, words: &Words) -> ListView {
    if panel.palette.is_empty() {
        return ListView { notes: vec![words.text(KEEP_A_TRACK).to_owned()], rows: Vec::new() };
    }
    let named = |asset: &AssetId| {
        [&panel.results, &panel.music, &panel.effects].into_iter().find_map(|listing| match listing {
            Listing::Ready(found) => found.tracks.iter().find(|track| track.asset == *asset).map(|track| track.name.clone()),
            _ => None,
        })
    };
    ListView {
        notes: panel
            .palette
            .iter()
            .map(|asset| match named(asset) {
                Some(name) => words.format(KEPT_NAMED, &[("name", &name), ("id", &asset.to_string()[..SHORT_ID_DIGITS])]),
                None => words.format(KEPT_ASSET, &[("asset", &asset.to_string())]),
            })
            .collect(),
        rows: Vec::new(),
    }
}

fn view(panel: &SemanticPanel, heard: &Heard) -> View {
    let mut view = View {
        results: list_view(panel, &panel.results, EMPTY_RESULTS, true, MUSIC_BUS, heard),
        palette: palette_view(panel, heard.words),
        music: list_view(panel, &panel.music, EMPTY_COMPATIBLE, false, MUSIC_BUS, heard),
        effects: list_view(panel, &panel.effects, EMPTY_COMPATIBLE, false, EFFECTS_BUS, heard),
    };
    if let Some(anchor) = panel.anchor {
        view.results.notes.push(heard.words.format(ANCHOR, &[("asset", &anchor.to_string())]));
    }
    view
}

// ── the section ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/// The view the section is drawn from: `src/views/semantic_panel.yaml` (HC-32, #799). The Sound panel's view marks the slot it stands in.
pub const VIEW: &str = "semantic_panel";

/// The description field.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct DescriptionField;

/// The Search button.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct SearchButton;

/// **Pick** on a result row: the row's track becomes the anchor.
#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Deserialize)]
pub struct PickButton(pub AssetId);

/// **Keep** on a row: the row's track goes into the palette, or out of it.
#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Deserialize)]
pub struct KeepButton(pub AssetId);

/// **Audition** on a row: the row's track plays through the crate's buses, on the bus the row's list names.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RowAuditionButton(pub AssetId, pub &'static str);

/// What a row's source says about its Audition: the track, and the name of the bus its list plays on.
#[derive(serde::Deserialize)]
struct AuditionTarget {
    asset: AssetId,
    bus: String,
}

/// **Read from the row's source**, by hand: the bus is one of the two names the panel plays on (`&'static str`, which a derived `Deserialize` would take only from `'static` input), and a
/// name that is neither is refused.
impl<'de> serde::Deserialize<'de> for RowAuditionButton {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let target = AuditionTarget::deserialize(deserializer)?;
        let bus = [MUSIC_BUS, EFFECTS_BUS]
            .into_iter()
            .find(|bus| *bus == target.bus)
            .ok_or_else(|| serde::de::Error::custom(format!("`{}` is not a bus a row plays on", target.bus)))?;
        Ok(RowAuditionButton(target.asset, bus))
    }
}

/// The column the description's results are drawn into.
#[derive(Component, Clone, Copy, Default)]
pub struct ResultsList;

/// The column the anchor's palette is drawn into.
#[derive(Component, Clone, Copy, Default)]
pub struct PaletteList;

/// The column the compatible music is drawn into.
#[derive(Component, Clone, Copy, Default)]
pub struct MusicList;

/// The column the compatible effects are drawn into.
#[derive(Component, Clone, Copy, Default)]
pub struct EffectsList;

/// **The description field's words are the description**; Enter in the field searches, as it does in a find bar.
fn on_description(call: In<ViewCall>, mut panel: ResMut<SemanticPanel>, words: Res<Words>) -> Result<(), String> {
    let typed = call.args.get("value").and_then(serde_json::Value::as_str).ok_or("the description field carried no text")?;
    panel.description = typed.to_owned();
    if call.args.get("is_final").and_then(serde_json::Value::as_bool).unwrap_or(false) {
        panel.search(&words);
    }
    Ok(())
}

fn on_search(_call: In<ViewCall>, mut panel: ResMut<SemanticPanel>, words: Res<Words>) -> Result<(), String> {
    panel.search(&words);
    Ok(())
}

fn on_pick(call: In<ViewCall>, buttons: Query<&PickButton>, mut panel: ResMut<SemanticPanel>) -> Result<(), String> {
    if let Ok(PickButton(asset)) = buttons.get(call.node) {
        panel.pick(*asset);
    }
    Ok(())
}

fn on_keep(call: In<ViewCall>, buttons: Query<&KeepButton>, mut panel: ResMut<SemanticPanel>) -> Result<(), String> {
    if let Ok(KeepButton(asset)) = buttons.get(call.node) {
        panel.keep(*asset);
    }
    Ok(())
}

/// **The crate's stores an audition writes to**, grouped to stay inside clippy's argument limit. Each is an `Option` for the
/// reason `audio_panel::Sounds` is: a verb must not panic where the crate's stores are not in the world.
#[derive(bevy::ecs::system::SystemParam)]
struct Stores<'w> {
    sounds: Option<ResMut<'w, bevy_siren::SirenSounds>>,
    table: Option<ResMut<'w, bevy_siren::CueTable>>,
    server: Option<Res<'w, AssetServer>>,
}

/// **Audition a row** through the one path the Audition button uses: the row's cue goes into the crate's cue table, its sound
/// is asked of the asset server, and a `Play` is written — so the crate's buses and voice budget decide, and its log answers.
fn on_row_audition(
    call: In<ViewCall>,
    buttons: Query<&RowAuditionButton>,
    mut panel: ResMut<SemanticPanel>,
    mut plays: MessageWriter<bevy_siren::Play>,
    mut stores: Stores,
    words: Res<Words>,
    mut state: ResMut<EditorState>,
) -> Result<(), String> {
    let Ok(RowAuditionButton(asset, bus)) = buttons.get(call.node) else { return Ok(()) };
    let asset = *asset;
    let asked = audition(&panel, asset, bus, &mut plays, &mut stores, &words, &mut state);
    panel.auditions.insert(asset, asked);
    Ok(())
}

fn audition(
    panel: &SemanticPanel,
    asset: AssetId,
    bus: &str,
    plays: &mut MessageWriter<bevy_siren::Play>,
    stores: &mut Stores,
    words: &Words,
    state: &mut EditorState,
) -> Asked {
    let Stores { sounds: Some(sounds), table: Some(table), server: Some(server) } = stores else {
        return Asked::Refused(words.text(NO_STORES).to_owned());
    };
    let library = match panel.open_library() {
        Ok(library) => library,
        Err(why) => return Asked::Refused(why),
    };
    let sound = match library.audition(asset) {
        Ok(found) => found,
        Err(refused) => return Asked::Refused(refused.0),
    };
    let cue_name = format!("{AUDITION_CUE_PREFIX}{asset}");
    let mut cue = bevy_siren::Cue::new(cue_name.clone());
    cue.sounds = vec![bevy_siren::SoundSlot::new(sound)];
    cue.bus = bus.to_owned();
    // One instance, and not spatial: an audition is one sound in the listener's ear (the crate's own `audition_cue`).
    cue.max_instances = 1;
    let bus = cue.bus_name().to_owned();
    table.insert(cue);
    sounds.load_table(server, table, AUDIO_DIR);
    crate::audio_panel::start_audition(&cue_name, sounds, table, server, plays, words, state);
    Asked::Started { cue: cue_name, bus }
}

/// **Write the choice into the project's file** when it has changed. A file that does not read is not overwritten: the
/// refusal is a problem on the status line and the choice stays in memory.
fn save_the_choice(mut panel: ResMut<SemanticPanel>, project: Option<Res<Project>>, mut state: ResMut<EditorState>) {
    let Some(project) = project else { return };
    panel.unsaved = false;
    if let Err(why) = crate::audio_panel::save_choice(&project.root, &panel.choice()) {
        state.status.problem(why);
    }
}

/// **One list's rows for the view**: each sentence is a note and each track a row, in the order the list draws them. A note is keyed by its place and a
/// row by its track, so a row that stays in the list keeps its nodes.
fn rows_of(list: &ListView, words: &Words) -> serde_json::Value {
    let notes = list.notes.iter().enumerate().map(|(n, text)| {
        serde_json::json!({
            "key": format!("n{n}"), "is_note": true, "is_row": false, "text": text,
            "headline": "", "breakdown": "", "provenance": "", "asset": "", "can_pick": false, "pick_label": "", "keep_label": "",
            "audition_target": { "asset": "", "bus": MUSIC_BUS }, "audition": [],
        })
    });
    let rows = list.rows.iter().map(|row| {
        let pick = words.text(if row.picked == Some(true) { PICKED } else { PICK });
        let keep = words.text(if row.kept { KEPT } else { KEEP });
        serde_json::json!({
            "key": format!("r{}", row.asset), "is_note": false, "is_row": true, "text": "",
            "headline": row.headline, "breakdown": row.breakdown, "provenance": row.provenance, "asset": row.asset.to_string(),
            "can_pick": row.picked.is_some(), "pick_label": pick, "keep_label": keep,
            "audition_target": { "asset": row.asset.to_string(), "bus": row.bus },
            "audition": row.audition.iter().enumerate().map(|(n, text)| serde_json::json!({ "n": n, "text": text })).collect::<Vec<_>>(),
        })
    });
    serde_json::Value::Array(notes.chain(rows).collect())
}

/// **The four lists, as the view reads them**: the frame's draw. A frame that changes nothing patches nothing, because the engine compares each source's answer with its last.
fn the_lists(
    panel: Res<SemanticPanel>,
    log: Option<Res<bevy_siren::SirenLog>>,
    mix: Option<Res<bevy_siren::SirenMix>>,
    settings: Option<Res<bevy_siren::SirenSettings>>,
    words: Res<Words>,
) -> serde_json::Value {
    let heard = Heard { log: log.as_deref(), mix: mix.as_deref(), settings: settings.as_deref(), words: &words };
    let now = view(&panel, &heard);
    serde_json::json!({
        "results": rows_of(&now.results, &words),
        "palette": rows_of(&now.palette, &words),
        "music": rows_of(&now.music, &words),
        "effects": rows_of(&now.effects, &words),
    })
}

/// **The panel's plugin**: the answers arrive, the choice is written, and the lists are the view's while the Sound workspace is
/// open. The panel's state is registered with the audio panel's in `editor.rs`.
pub struct SemanticPanelPlugin;

impl Plugin for SemanticPanelPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(&WORDS);
        app.view_mark::<DescriptionField>("semantic_panel_description")
            .view_mark::<SearchButton>("semantic_panel_search")
            .view_mark::<ResultsList>("semantic_panel_results")
            .view_mark::<PaletteList>("semantic_panel_palette")
            .view_mark::<MusicList>("semantic_panel_music")
            .view_mark::<EffectsList>("semantic_panel_effects")
            .view_data_mark::<PickButton>("semantic_panel_pick")
            .view_data_mark::<KeepButton>("semantic_panel_keep")
            .view_data_mark::<RowAuditionButton>("semantic_panel_audition")
            .add_view_source("semantic_panel_lists", the_lists)
            .add_view_verb("semantic_panel_describe", on_description)
            .add_view_verb("semantic_panel_search", on_search)
            .add_view_verb("semantic_panel_pick", on_pick)
            .add_view_verb("semantic_panel_keep", on_keep)
            .add_view_verb("semantic_panel_audition", on_row_audition);
        app.add_systems(
            Update,
            (
                (|mut panel: ResMut<SemanticPanel>, words: Res<Words>| panel.poll(&words)).run_if(|panel: Res<SemanticPanel>| panel.has_pending()),
                save_the_choice.run_if(|panel: Res<SemanticPanel>| panel.unsaved),
            )
                .chain(),
        );
        // With the crate's search built in, the project's library opens when the project does.
        #[cfg(feature = "siren_semantic")]
        app.init_resource::<crate::semantic_library::Opening>().add_systems(Update, crate::semantic_library::open_the_projects_library);
    }
}
