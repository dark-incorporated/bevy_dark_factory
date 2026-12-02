//! **The semantic panel's library, over the crate's own tool surface** (bevy_siren#32, ADR 0006): `search_music`,
//! `find_compatible_music`, `find_compatible_sfx` and `audition`, called in-process, because a tool surface only an agent can reach
//! would be a second implementation of the same rules. There is no inference code here: the index, the ranking, the model and
//! the breakdown are `bevy_siren::semantic`'s, and this file only turns its answers into the rows the panel draws.
//!
//! Built only with the `bevy_siren_semantic` feature, because the crate's `semantic` feature brings the ONNX Runtime.
//!
//! # Where the library is
//!
//! - **The index** is `<project>/assets/audio/siren-index` (`indexer::INDEX_FILE`), the file `siren-tools` and the crate's own
//!   `semantic` example write next to the sounds they index. A missing index or one built by another model is refused by the
//!   crate's loader with its own sentence, and that sentence is what the panel shows.
//! - **The text model and its tokenizer** are the crate's own environment variables, `SIREN_MODEL` and `SIREN_VOCAB`, and
//!   `SIREN_MODEL_VERSION` names the export that made the index's vectors (the crate's measured one when it is not set). Without
//!   the first two the library still opens: the compatibility lists and Audition need only the index, and a search says
//!   which variable to set.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

use bevy::prelude::*;
use bevy_siren::library::{self, Library as Files};
use bevy_siren::semantic::ask::Embedder;
use bevy_siren::semantic::filter::Features;
use bevy_siren::semantic::index::{Index, ModelStamp};
use bevy_siren::semantic::indexer;
use bevy_siren::semantic::model::Model;
use bevy_siren::semantic::provenance::{Provenance as Recorded, Source};
use bevy_siren::semantic::query::Query;
use bevy_siren::semantic::rank::Floor;
use bevy_siren::semantic::search::Ranked;
use bevy_siren::semantic::tokenizer::Vocabulary;
use bevy_siren::semantic::tools::{self, Found as Hit, Session, Toolset};

use crate::project::Project;
use crate::semantic_panel::{
    AUDIO_DIR, AssetId, Found, Library, LibraryRefused, MusicLibrary, Provenance, ScorePart, SemanticPanel, Track,
};

/// The environment variable naming the text graph (`clap-text.onnx`), the crate's own.
pub const MODEL_ENV: &str = "SIREN_MODEL";

/// The environment variable naming the text graph's `tokenizer.json`, the crate's own.
pub const VOCAB_ENV: &str = "SIREN_VOCAB";

/// The environment variable naming the export that made the index's vectors, the crate's own.
pub const VERSION_ENV: &str = "SIREN_MODEL_VERSION";

/// What an index with nothing in it says, as the crate's own `siren-tools` does.
const EMPTY_INDEX: &str = "the index is empty: nothing has been indexed in this library yet";

/// A tokenizer and the graph it belongs to, owned, so a description can be embedded for as long as the library lives.
struct Clap {
    vocabulary: Vocabulary,
    model: Model,
}

/// **The project's library**: the index, the model when there is one, and the files the index was built from.
pub struct ToolLibrary {
    index: Index,
    stamp: ModelStamp,
    features: BTreeMap<u64, Features>,
    toolset: Toolset,
    /// The text model, or the sentence that says why there is none. A `Mutex` because a model is run through `&mut`.
    embedder: Result<Mutex<Clap>, String>,
    files: Files,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn load_embedder() -> Result<Mutex<Clap>, String> {
    let (Some(model), Some(vocab)) = (env(MODEL_ENV), env(VOCAB_ENV)) else {
        return Err(format!(
            "search needs the text model: set {MODEL_ENV} to clap-text.onnx and {VOCAB_ENV} to its tokenizer.json (`tools/export_clap_onnx.py` in bevy_siren makes both); the compatible lists and Audition work without them"
        ));
    };
    let model = Model::load(&model).map_err(|why| format!("the model could not be loaded: {why}"))?;
    let vocabulary = std::fs::read_to_string(&vocab)
        .map_err(|e| format!("cannot read the tokenizer `{vocab}`: {e}"))
        .and_then(|text| Vocabulary::from_json(&text).map_err(|e| format!("the tokenizer `{vocab}` is not usable: {e}")))?;
    Ok(Mutex::new(Clap { vocabulary, model }))
}

/// **Open the project's library**: its index, its model and a scan of its sounds. The panel's `Library::Unavailable` is the
/// crate's own sentence when the index is missing or was refused, so the panel shows why and never an empty list.
pub fn open(root: &Path) -> Library {
    let dir = root.join("assets").join(AUDIO_DIR);
    let stamp = env(VERSION_ENV).map_or_else(ModelStamp::measured_clap, ModelStamp::clap);
    let index = match indexer::read(&dir, &stamp) {
        Ok(index) => index,
        Err(why) => return Library::Unavailable(format!("cannot use the index in {}: {why}", dir.display())),
    };
    Library::of(ToolLibrary::new(index, stamp, load_embedder(), library::scan(&dir)))
}

impl ToolLibrary {
    /// A library over an index already read, and the files it was built from.
    fn new(index: Index, stamp: ModelStamp, embedder: Result<Mutex<Clap>, String>, files: Files) -> ToolLibrary {
        let features = tools::features_by_hash(&index);
        ToolLibrary { index, stamp, features, toolset: Toolset::default(), embedder, files }
    }

    /// What a person calls an asset: the path of its first file under the library, or its id when no file is known.
    fn name_of(&self, hash: u64) -> String {
        self.files.assets.get(&hash).and_then(|asset| asset.paths.first()).map_or_else(
            || AssetId(hash).to_string(),
            |path| path.to_string_lossy().replace('\\', "/"),
        )
    }

    fn track(&self, hit: &Hit) -> Track {
        let recorded: &Recorded = &hit.provenance;
        Track {
            asset: AssetId(hit.hash),
            name: self.name_of(hit.hash),
            score: hit.score,
            similarity: hit.similarity,
            parts: hit
                .breakdown
                .parts
                .iter()
                .map(|part| ScorePart {
                    signal: part.signal.name().to_owned(),
                    // A signal with nothing to say is `None`, not a zero (ADR 0007).
                    raw: (!part.missing).then_some(part.raw),
                    weight: part.weight,
                    contribution: part.contribution,
                })
                .collect(),
            provenance: Provenance {
                licence: recorded.licence.clone(),
                source: recorded.source.as_ref().map(|source| match source {
                    Source::Url(url) | Source::Pack(url) => url.clone(),
                    Source::Unknown => "source unknown".to_owned(),
                }),
                author: recorded.author.clone(),
            },
        }
    }

    fn found(&self, answer: &tools::Answer, summary: String) -> Found {
        Found { tracks: answer.results.iter().map(|hit| self.track(hit)).collect(), summary }
    }
}

fn refused(problem: impl std::fmt::Display) -> LibraryRefused {
    LibraryRefused(problem.to_string())
}

impl MusicLibrary for ToolLibrary {
    fn search_music(&self, description: &str, k: usize) -> Result<Found, LibraryRefused> {
        let embedder = self.embedder.as_ref().map_err(|why| LibraryRefused(why.clone()))?;
        let query = Query::new(description).map_err(refused)?;
        // An empty index is answered before the model runs: there is nothing to embed against.
        let embedding = if self.index.is_empty() {
            Vec::new()
        } else {
            let mut clap = embedder.lock().map_err(|_| LibraryRefused("the text model's lock was poisoned by an earlier failure".to_owned()))?;
            let Clap { vocabulary, model } = &mut *clap;
            Embedder::new(vocabulary, model).embed(&query).map_err(|e| LibraryRefused(format!("the model could not embed the description: {e}")))?
        };
        // No anchor: a hash the index does not hold, which the ranking treats as a semantic-only search (the tool host's rule).
        let anchor = (0u64..).find(|hash| !self.index.records.contains_key(hash)).unwrap_or(0);
        let request = Ranked { embedding: &embedding, anchor, features: &self.features, k, floor: Floor::default(), weights: &self.toolset.music };
        let answer = tools::search_music(&self.index, &self.stamp, &query, &request).map_err(refused)?;
        let summary = if self.index.is_empty() { EMPTY_INDEX.to_owned() } else { answer.describe() };
        Ok(self.found(&answer, summary))
    }

    fn compatible_music(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused> {
        let answer = self.toolset.compatible_music(&self.index, &Session::new(), Some(anchor.0), k).map_err(refused)?;
        let summary = answer.describe();
        Ok(self.found(&answer, summary))
    }

    fn compatible_sfx(&self, anchor: AssetId, k: usize) -> Result<Found, LibraryRefused> {
        let answer = self.toolset.compatible_sfx(&self.index, &Session::new(), Some(anchor.0), None, k).map_err(refused)?;
        let summary = answer.describe();
        Ok(self.found(&answer, summary))
    }

    fn audition(&self, asset: AssetId) -> Result<String, LibraryRefused> {
        // The crate's own check: indexed, and a file on disk holds it. Its sentences say which.
        tools::audition(&self.index, asset.0, &self.files, "", "").map_err(refused)?;
        Ok(self.name_of(asset.0))
    }
}

/// The library opening on its own thread: the index is read and the text graph loaded off the frame, because a model load is
/// seconds and a frame must not wait on it.
#[derive(Resource, Default)]
pub struct Opening {
    root: Option<std::path::PathBuf>,
    answer: Option<Mutex<Receiver<Library>>>,
}

/// **Open the project's library when the project opens**, and hand it to the panel when it is ready.
pub fn open_the_projects_library(project: Option<Res<Project>>, mut opening: ResMut<Opening>, mut panel: ResMut<SemanticPanel>) {
    if let Some(project) = project
        && opening.root.as_deref() != Some(project.root.as_path())
    {
        let root = project.root.clone();
        opening.root = Some(root.clone());
        let (sender, receiver) = channel();
        let started = std::thread::Builder::new().name("semantic-library".to_owned()).spawn(move || {
            let _ = sender.send(open(&root));
        });
        match started {
            Ok(_) => opening.answer = Some(Mutex::new(receiver)),
            Err(e) => {
                opening.answer = None;
                panel.library_opened(Library::Unavailable(format!("the library could not start opening: {e}")));
            }
        }
    }
    let Some(answer) = opening.answer.as_ref() else { return };
    let Ok(receiver) = answer.lock() else { return };
    let opened = receiver.try_recv();
    drop(receiver);
    if let Ok(library) = opened {
        opening.answer = None;
        panel.library_opened(library);
    }
}
