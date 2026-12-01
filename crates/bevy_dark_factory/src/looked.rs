//! **Since you looked**: the watermark the Night Shift's cue counts unseen changes from (NS-16, #724).
//!
//! **The chip's queue is volatile.** [`crate::follow::Following`] holds what the person has not been
//! shown yet, and a gesture on the view clears that queue on its first frame
//! (`follow::a_persons_input_takes_the_camera_back`) — so three pieces an agent placed during a
//! drag are three views lost. The person is told "nothing is waiting" when three things are.
//!
//! So the count does not come from the queue. It comes from the **operation log**, which is the project's
//! and does not care whose hands were on the camera, and from a **watermark**: the `seq` of the newest
//! agent change the person has been shown. Everything an agent applied after `seq` is unseen, and stays
//! unseen until a Look lands on it.
//!
//! # Where it lives, and why not in `session.yaml`
//!
//! [`path_for`]'s directory, beside `session.yaml`: `<data_dir>/Blueprint/projects/<hash>/looked.yaml`.
//! It is its own file because `session.yaml` is strict — `deny_unknown_fields`, and a version it does not
//! know is refused whole — so a second fact in it would cost the person their tabs the day this module's
//! shape changed. A watermark that does not read is not worth a refusal either: it starts at zero, which
//! says "everything is unseen" and is the harmless direction.
//!
//! # What moves it
//!
//! Only a Look that **lands**: the follow's ease framed an agent change, or the person pressed
//! Shift+Cmd+L. Not the count itself, and never a gesture: a person working the camera with the agent
//! writing behind them is a person who has still not seen what it wrote.
//!
//! Research, quoted in the series' tracking issue (#730), from the diminutive-chrome study (the research page
//! of 2026-11-29 in the owner's `.github` repository, I7): Matthews 2006
//! ([10.1145/1142405.1142457](https://doi.org/10.1145/1142405.1142457)) found that task-relevant
//! information gives the most benefit "and that task-relevant information plus change detection adds
//! slightly more benefit"; Gutwin and Greenberg 2002
//! ([10.1023/a:1021271517844](https://doi.org/10.1023/a:1021271517844)) that without workspace awareness
//! "people will miss opportunities to collaborate, and will often interrupt the other person
//! inappropriately". A count that survives a gesture is the change detection those two ask for.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::project::Project;
use crate::session::SessionStore;

/// **The file's shape**: `version: 1`, and the last agent change the person was shown.
pub const LOOKED_VERSION: u32 = 1;

/// **The file's name**, beside `session.yaml` in [`crate::session::path_for`]'s directory.
pub const FILE: &str = "looked.yaml";

/// **The watermark**: the `seq` of the oldest agent change the person has **not** been shown, and where
/// that number is kept.
///
/// **A cursor, not a high-water mark**, because the log's first line carries `seq: 0` (`ops::append`
/// numbers from zero). "The newest change seen" would have to say "none seen" as something the log can
/// also say — `0`, the first change's own number — and the first change of every project would be
/// invisible for ever. A cursor has no such collision: `0` is exactly "nothing has been shown", and it
/// reads as the first line.
///
/// **A `Session` resource**, for [`crate::follow::Following`]'s reason: it is about the sitting, not a
/// door, and the count it feeds is on every door the cue is drawn on. It is loaded from and written to
/// the project's own directory, keyed by the project root, so two projects never share a count.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Looked {
    /// The project whose watermark this is, once a project has been seen.
    root: Option<PathBuf>,
    /// **The `seq` of the oldest change the person has not been shown**, so `0` means none has been and
    /// the log's own numbers need no shifting.
    seq: u64,
    /// What was last written, so a frame where nothing moved writes nothing.
    written: Option<u64>,
}

impl Looked {
    /// **How far the person has looked**: the first `seq` in the log they have not been shown.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// **The person was shown the change at `seq`**: the cursor moves past it, and never back — a Look
    /// landing on an older change after a newer one was shown would otherwise make the newer one unseen
    /// again.
    pub fn saw(&mut self, seq: u64) {
        let after = seq.saturating_add(1);
        if after > self.seq {
            self.seq = after;
        }
    }

    /// **Every agent change after `seq` is unseen**: the watermark goes back to nothing, which is what a
    /// project with no file means.
    fn read(&mut self, root: &Path, store: &Path) {
        self.root = Some(root.to_owned());
        let path = path_for(store, root);
        let read = match blueprint_model::yaml::read::<Saved>(&path) {
            Ok(saved) if saved.version == LOOKED_VERSION => saved.seq,
            // **Nothing on disk, or a file of a shape this build does not read**: every change the log
            // holds is unseen. That is the safe direction — a count that is too high shows a person
            // something they have seen, which costs a glance; one that is too low hides what the agent
            // wrote, which is the defect this whole module exists for.
            _ => 0,
        };
        self.seq = read;
        self.written = path.is_file().then_some(read);
    }

    /// **Write the watermark when it moved**, atomically, making the directory on the first write.
    ///
    /// **A write that fails is said on the status line** (NS-16, #724), in `session.rs`'s own shape —
    /// `NOT SAVED: your open tabs: {e}` there, so `NOT SAVED: what you have looked at: {e}` here. Said
    /// once and not retried every frame: `written` moves with the attempt, so the cursor is not lost in
    /// silence when the data directory is read-only or full, which is the defect this replaces.
    fn save(&mut self, store: &Path, state: Option<&mut crate::editor::EditorState>) {
        let Some(root) = self.root.as_deref() else { return };
        if self.written == Some(self.seq) {
            return;
        }
        let path = path_for(store, root);
        let text = match blueprint_model::yaml::to_string(&Saved { version: LOOKED_VERSION, seq: self.seq }) {
            Ok(text) => text,
            Err(e) => {
                // **A watermark that will not write is said once and not retried every frame**: the
                // person's count is then this sitting's only, which is still truer than none.
                self.written = Some(self.seq);
                if let Some(state) = state {
                    state.status.problem(format!("NOT SAVED: what you have looked at: {e}"));
                }
                return;
            }
        };
        if let Some(dir) = path.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            self.written = Some(self.seq);
            if let Some(state) = state {
                state.status.problem(format!("NOT SAVED: what you have looked at: {e}"));
            }
            return;
        }
        match blueprint_model::atomic_file::write(&path, text) {
            Ok(()) => self.written = Some(self.seq),
            Err(e) => {
                self.written = Some(self.seq);
                if let Some(state) = state {
                    state.status.problem(format!("NOT SAVED: what you have looked at: {e}"));
                }
            }
        }
    }
}

/// **Where one project's watermark lives**: beside its `session.yaml`, in the same hashed directory.
pub fn path_for(store: &Path, root: &Path) -> PathBuf {
    crate::session::path_for(store, root).with_file_name(FILE)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u32,
    #[serde(default)]
    seq: u64,
}

/// **Read the watermark when the project changes**, and write it when it moves.
fn keep_the_watermark(
    store: Option<Res<SessionStore>>,
    project: Option<Res<Project>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut looked: ResMut<Looked>,
) {
    let Some(store) = store else { return };
    let Some(project) = project else { return };
    if looked.root.as_deref() != Some(project.root.as_path()) {
        looked.read(&project.root, &store.0);
    }
    looked.save(&store.0, state.as_deref_mut());
}

pub struct LookedPlugin;

impl Plugin for LookedPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Looked>().add_systems(Update, keep_the_watermark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("looked_{tag}_{}", std::process::id()));
        let data = root.join("data");
        (root, data)
    }

    /// **A cursor read back where it was written**, and the same project is the same file.
    #[test]
    fn the_cursor_is_the_projects_and_reads_back() {
        let (root, data) = store("roundtrip");
        let mut looked = Looked::default();
        looked.read(&root, &data);
        assert_eq!(looked.seq(), 0, "a project with no file has seen nothing");
        looked.saw(7);
        looked.save(&data, None);
        let mut again = Looked::default();
        again.read(&root, &data);
        assert_eq!(again.seq(), 8, "the cursor stands one past the change that was shown");
    }

    /// **The first line of a project is `seq: 0`**, so a cursor that stood at the change seen would
    /// swallow it: showing change `0` must leave nothing unseen.
    #[test]
    fn showing_the_first_change_moves_the_cursor_off_it() {
        let mut looked = Looked::default();
        assert_eq!(looked.seq(), 0, "nothing shown reads as the first change unseen");
        looked.saw(0);
        assert_eq!(looked.seq(), 1, "the first change is past, so the second is the oldest unseen");
    }

    /// **A Look on an older change does not make a newer one unseen again.**
    #[test]
    fn the_cursor_only_moves_forward() {
        let mut looked = Looked::default();
        looked.saw(9);
        looked.saw(4);
        assert_eq!(looked.seq(), 10, "the cursor never goes back");
    }

    /// **A file that does not read is not a reason to refuse a project**: everything is unseen.
    #[test]
    fn a_watermark_that_does_not_read_says_everything_is_unseen() {
        let (root, data) = store("garbled");
        let path = path_for(&data, &root);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&path, "version: 99\nseq: 4\n").unwrap_or_else(|e| panic!("{e}"));
        let mut looked = Looked::default();
        looked.read(&root, &data);
        assert_eq!(looked.seq(), 0, "another version's cursor reads as nothing seen");
        let _ = std::fs::remove_dir_all(&root);
    }
}
