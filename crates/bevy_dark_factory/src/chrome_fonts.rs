//! **The editor's faces are chrome files** (`docs/design/hot-chrome.md` C2, HC-17, #784).
//!
//! The prose face ([`crate::prose`]) and the terminal's face ([`crate::terminal_view`]) used to be `include_bytes!`. Each is
//! now a file under `assets/fonts/` that [`ChromeFiles`] holds: the compiled bytes in a release, the checkout's in
//! development mode. A face is an asset under a **fixed handle**, so a text names its face before the bytes are in the store,
//! and a changed font file replaces the asset under that same handle.
//!
//! # A face over a registered face
//!
//! Bevy's text pipeline registers a font asset with the shaper the first time it sees the asset's id, and an asset put over an
//! id it already registered arrives with no alias and is never registered, so every text on that handle draws nothing
//! (`harness::install_font_in` has the measurement). The pipeline does notice a **removed** asset: it clears its collection,
//! registers every remaining face again and marks every `TextFont` changed. So a second face is a removal now and the new
//! bytes a frame later, once a frame has shown the pipeline the removal ([`FontSwaps`]). The harness does the same for the
//! default face; it is kept apart because that one is a project's choice, one pending face and a protected test's shape.
//!
//! A file that is not a font is refused with its name and the last good face stays.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::text::Font;

use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts, refusal_sentence};

/// **Faces waiting to take the id of the face just removed**, and the revision of each face's file the store holds.
#[derive(Resource, Default, Debug)]
pub struct FontSwaps {
    waiting: Vec<Swap>,
    /// For each face's chrome path, the revision its file had when the face in the store was read.
    seen: BTreeMap<&'static str, u64>,
}

#[derive(Debug)]
struct Swap {
    id: AssetId<Font>,
    bytes: Vec<u8>,
    /// A frame has run the text pipeline since the removal.
    removal_seen: bool,
}

impl FontSwaps {
    /// **Take `id`'s face away now and give it `bytes` a frame later.** A swap already waiting for `id` only changes its bytes.
    pub fn replace(&mut self, fonts: &mut Assets<Font>, id: AssetId<Font>, bytes: Vec<u8>) {
        if let Some(waiting) = self.waiting.iter_mut().find(|swap| swap.id == id) {
            waiting.bytes = bytes;
            return;
        }
        fonts.remove(id);
        self.waiting.push(Swap { id, bytes, removal_seen: false });
    }

    /// Whether a face is waiting for `id`.
    pub fn is_waiting(&self, id: AssetId<Font>) -> bool {
        self.waiting.iter().any(|swap| swap.id == id)
    }
}

/// The start of the next frame, before the pipeline runs again: each waiting face takes its id, which the pipeline then
/// registers as a new face with an alias of its own.
fn seat_the_swapped_faces(mut swaps: ResMut<FontSwaps>, mut fonts: ResMut<Assets<Font>>) {
    if swaps.waiting.iter().all(|swap| !swap.removal_seen) {
        return;
    }
    for swap in std::mem::take(&mut swaps.waiting) {
        if !swap.removal_seen {
            swaps.waiting.push(swap);
            continue;
        }
        if let Err(e) = fonts.insert(swap.id, Font::from_bytes(swap.bytes)) {
            error!("cannot install a changed chrome face: {e}");
        }
    }
}

/// The end of a frame: the text pipeline (in `PostUpdate`) has run since the waiting faces were removed.
fn mark_the_removals_seen(mut swaps: ResMut<FontSwaps>) {
    for swap in &mut swaps.waiting {
        swap.removal_seen = true;
    }
}

/// **The swap queue and its two systems**, once per app: [`crate::prose::ProsePlugin`] and the terminal's plugin each call it.
pub fn ensure(app: &mut App) {
    if app.world().contains_resource::<FontSwaps>() {
        return;
    }
    chrome_files::ensure(app);
    app.init_resource::<FontSwaps>().add_systems(First, seat_the_swapped_faces).add_systems(Last, mark_the_removals_seen);
}

/// Whether `bytes` start as a TrueType or an OpenType outline does: the header test `every_compiled_chrome_file_reads_clean`
/// makes of the compiled copies.
pub fn is_font(bytes: &[u8]) -> bool {
    matches!(bytes.get(..4), Some([0, 1, 0, 0] | b"true" | b"OTTO"))
}

/// **One face, followed**: where its file is, which asset id it lives under, and what to call it in a refusal.
pub struct Face {
    /// The chrome path of the font file.
    pub path: &'static str,
    /// The asset id the face lives under.
    pub id: AssetId<Font>,
    /// What the face is for, in a refusal's words: `the prose face`.
    pub what: &'static str,
}

impl Face {
    /// **Bring the face in `fonts` up to the revision [`ChromeFiles`] holds.**
    ///
    /// The first read puts the face in the store; a later one swaps it ([`FontSwaps`]). Either way the verdict on the revision is
    /// recorded, and a file that is not a font is refused with the last good face still in the store. Idempotent: it does nothing
    /// for a revision it has read, so it may run in `Startup` and in `PreUpdate`.
    pub fn follow(
        &self,
        files: &ChromeFiles,
        fonts: &mut Assets<Font>,
        swaps: &mut FontSwaps,
        verdicts: &mut ChromeVerdicts,
        status: Option<&mut crate::chrome::Status>,
    ) {
        let revision = files.revision(self.path);
        let seen = swaps.seen.get(self.path).copied().unwrap_or(0);
        if seen == revision {
            return;
        }
        swaps.seen.insert(self.path, revision);
        let live_before = verdicts.latest(self.path).map(|v| v.live_sha.clone()).unwrap_or_default();
        let outcome = match files.bytes(self.path) {
            None => Err(format!("{} is not a chrome file", self.path)),
            Some(bytes) if !is_font(bytes) => Err(format!("{} is not a font: it does not start as a TrueType or an OpenType outline", self.what)),
            Some(bytes) => {
                if seen == 0 {
                    if let Err(e) = fonts.insert(self.id, Font::from_bytes(bytes.to_vec())) {
                        error!("{} could not be installed, so its text draws in no face: {e}", self.what);
                    }
                } else {
                    swaps.replace(fonts, self.id, bytes.to_vec());
                }
                Ok(chrome_files::sha256_hex(bytes))
            }
        };
        let verdict = match outcome {
            Ok(live) => ChromeVerdict::new(revision, ChromeOutcome::Applied, live),
            Err(reason) => {
                if let Some(status) = status {
                    status.problem(refusal_sentence(self.path, None, &reason));
                }
                let live = if live_before.is_empty() { chrome_files::compiled(self.path).map(chrome_files::sha256_hex).unwrap_or_default() } else { live_before };
                ChromeVerdict::new(revision, ChromeOutcome::Refused { reason, line: None, waiting_on: None }, live)
            }
        };
        verdicts.record(self.path, verdict);
    }
}
