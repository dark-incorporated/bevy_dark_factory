//! **A mark on every piece the Night Shift changed that the person has not looked at** (UX-31, #752).
//!
//! # Why a mark, and why one line
//!
//! With the chrome receded, a piece the Night Shift changed looks like one the person changed. The
//! authorship surfaces this editor has are the Inspector's strip of a selected piece's last seven
//! changes, the AGENT block and the oplog — and **Look folds the strip's dock**. What survived Look
//! was a count in the corner and a ring that lasts [`crate::follow::FOLLOW_OUTLINE_S`], so a person
//! who comes back to a folded shell cannot tell whose hands made what they see.
//!
//! Molina et al. 2024 (10.1016/j.jss.2024.112276) measured authorship — "who edited which part" — as
//! the worst-rated awareness dimension, 2.95 of 5, and Park et al. 2026 (10.1145/3772318.3790793)
//! found that cues at the locus of manipulation improved the shared model at the price of clutter.
//! So the mark is **one line under the piece's near footprint edge**, in the actor's ink, and
//! `settings::EditorSettings::mark_agent_changes` is the switch that drops it: the resource stays
//! populated either way, so an agent's `blueprint_state.attention.marked` does not depend on what the
//! person chose to draw.
//!
//! # One pass over the log, and a per-piece rule
//!
//! The single `Looked` cursor cannot express *until you look at that piece*: a person who looked at
//! one change has told the editor nothing about the others. So the rule is per piece and read from the
//! log — for every placement, compare the newest agent line against the newest human line, and mark
//! the piece when the agent's is newer. A person's own later edit therefore clears the mark with no
//! second bookkeeping, and the mark is right after a restart because the log outlives the session.
//!
//! # Nothing is a UI node
//!
//! The mark is a gizmo, for `draw_the_follow_outline`'s reason: derived from a resource that is
//! already there, so there is nothing to keep in step and nothing to clean up. `rects.art_share_net`
//! therefore does not move — which is what makes the mark usable in Look, where the shell is folded.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;

use crate::ops::Source;
use crate::project::{OpenMap, Project};

/// **How far above the ground the underline stands**, metres: far enough to clear a flat piece's own
/// face (a floor tile's top is at its seated height), and low enough to read as a line *under* the
/// piece rather than as a box around it.
pub const MARK_LIFT_M: f32 = 0.02;

/// **How far in from the footprint's near edge the line is drawn**, metres. The line names the piece
/// and belongs to it: drawn on the edge itself it would be read as the map's own grid line.
pub const MARK_INSET_M: f32 = 0.02;

/// **The shortest line drawn**, metres. A small piece still reads as a mark rather than as a few
/// pixels of line — the rule [`crate::follow`]'s ring follows for the same reason.
pub const MARK_MIN_M: f32 = 0.5;

/// **Every placement whose newest line is the Night Shift's** (UX-31, #752), read once per pass over
/// the operation log.
///
/// **A `Workspace` resource**: the ids are *this map's* placements, so a door change drops them and
/// the next map's own pass fills it. It is rebuilt from the log and the map, never written by a
/// system that draws, so nothing can drift from what the log says.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    ids: Vec<String>,
    /// Every input the answer was read against, so a frame that changes nothing costs one comparison
    /// rather than one pass over the log.
    key: Option<Key>,
    /// **The pieces the person has looked at since the log was last read** (UX-31, #752): a Look that
    /// landed on a piece says the person has seen it, and no line of the log says so. Held here, and
    /// applied when the pass runs, so a mark stays down across the frames the log does not move.
    /// Emptied by a door change with the rest of the resource.
    seen: Vec<String>,
}

/// **What the answer was built from**: the log's own path, size and modification time, and the map's.
///
/// **The repo's rule for a cache** — a cache names every input it read. A log with a line appended is
/// a different answer, and an open map with a row added is a different set of ids to answer about.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    log: std::path::PathBuf,
    log_stamp: (u64, Option<std::time::SystemTime>),
    map: Option<(std::path::PathBuf, (u64, Option<std::time::SystemTime>))>,
}

fn stamp_of(path: &std::path::Path) -> (u64, Option<std::time::SystemTime>) {
    std::fs::metadata(path).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

impl Marked {
    /// **The marked placements**, in the map's own row order.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// **Whether a placement is marked.**
    pub fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|m| m == id)
    }

    /// **The person has looked at these**, so their marks come down (UX-31, #752).
    ///
    /// **Called where a Look lands**, and never where one is asked for: a request a gesture drops is a
    /// change the person never saw, so clearing there would take the mark down for a look that did not
    /// happen. **The key is dropped with it**, so the next pass over the log does not put the mark
    /// straight back — the mark is a fact about this sitting's looking, and the log alone cannot say it.
    pub fn saw(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let before = self.ids.len();
        self.ids.retain(|id| !ids.iter().any(|seen| seen == id));
        if self.ids.len() != before {
            // **The next read re-earns the list**: a key kept would serve the pre-look answer.
            self.key = None;
            self.seen.extend(ids.iter().cloned());
        }
    }

    /// **Read the mark from the log and the open map**, doing nothing when neither moved.
    ///
    /// **Public so a test can ask the rule directly** without a window, and so the system that draws
    /// the mark reads the same answer a caller does. A log that does not read is **not** an error
    /// here: the marks are peripheral, and `oplog_view` already owns the verdict on a damaged line —
    /// this keeps what it had rather than refusing a frame it draws in.
    pub fn refresh(&mut self, project: &Project, open: &OpenMap) {
        let log = crate::ops::oplog_path(project);
        let map_path = open.map_path.clone();
        let key = Key {
            log_stamp: stamp_of(&log),
            log: log.clone(),
            map: Some((map_path.clone(), stamp_of(&map_path))),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.key = Some(key);
        let by_the_log = marked_by_the_log(project, open);
        // **A piece no longer the Night Shift's newest is forgotten**, so the list cannot grow for the
        // life of the door with ids of a past the log has moved past: a person's own later edit makes
        // their line the newest, and the piece is not marked by the log any more.
        self.seen.retain(|seen| by_the_log.iter().any(|id| id == seen));
        // **A piece the person has looked at is not marked**, however the log reads: the mark is about
        // what they have seen, and only this editor knows that.
        self.ids = by_the_log.into_iter().filter(|id| !self.seen.iter().any(|seen| seen == id)).collect();
    }
}

/// **The rule, once**: a placement is marked when its newest line is an agent's and is newer than the
/// person's own newest line on it.
///
/// **Newest wins, line by line**, rather than "any agent line after any human line": an agent that
/// changed A, then a person who changed A, then an agent that changed A again leaves A marked, which is
/// right — the last hand on it was the agent's. An undo counts as the hands of whoever wrote it, which
/// is what `Source` says, so a person's Cmd+Z of the agent's placement clears the mark of the piece it
/// put back.
fn marked_by_the_log(project: &Project, open: &OpenMap) -> Vec<String> {
    let entries = crate::ops::read_entries(&crate::ops::oplog_path(project));
    // **A line's ground is its own record**: the placement ids an entry names, read the way the
    // footprint index reads them, plus a move's carried ids and a note's anchors.
    let mut newest: BTreeMap<String, (u64, Source)> = BTreeMap::new();
    for entry in &entries {
        if entry.outcome != "applied" {
            continue;
        }
        for id in placements_of(entry) {
            let slot = newest.entry(id).or_insert((entry.seq, entry.source));
            if entry.seq >= slot.0 {
                *slot = (entry.seq, entry.source);
            }
        }
    }
    let on_the_map: BTreeSet<&str> = open.map.placements.iter().map(|p| p.id.as_str()).collect();
    let mut marked: Vec<String> = newest
        .into_iter()
        .filter(|(id, (_, source))| *source == Source::Agent && on_the_map.contains(id.as_str()))
        .map(|(id, _)| id)
        .collect();
    // **The map's own row order**, so the answer is a set with one ordering rather than the log's.
    let order: BTreeMap<&str, usize> = open.map.placements.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
    marked.sort_by_key(|id| order.get(id.as_str()).copied().unwrap_or(usize::MAX));
    marked
}

/// **Every placement a line names**, from the fields `oplog_index::index_line` reads: the rows it
/// added and removed, an `id`, a move's carried `ids`, and a note's placement anchors.
///
/// **One reader, one shape.** A second one here would be a second vocabulary about what a line touched,
/// and the two would disagree the first time an operation changed its record.
fn placements_of(entry: &crate::ops::Entry) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // **The delta is owned here**, so its rows are cloned into the answer: it is parsed out of the
    // line's own JSON and dies with this function, and a borrowed id could not outlive it.
    if let Some(delta) = entry.inverse.as_ref().and_then(crate::ops::RowDelta::undoing) {
        out.extend(delta.remove_placements.iter().cloned());
        out.extend(delta.add_placements.iter().map(|a| a.row.id.clone()));
    }
    for value in [Some(&entry.params), entry.inverse.as_ref(), entry.after.as_ref()].into_iter().flatten() {
        if let Some(id) = value.get("id").and_then(serde_json::Value::as_str) {
            out.push(id.to_owned());
        }
        if let Some(ids) = value.get("ids").and_then(serde_json::Value::as_array) {
            out.extend(ids.iter().filter_map(serde_json::Value::as_str).map(str::to_owned));
        }
        if let Some(anchors) = value.get("anchors").and_then(serde_json::Value::as_array) {
            for anchor in anchors {
                if let Some(id) = anchor.pointer("/subject/placement").and_then(serde_json::Value::as_str) {
                    out.push(id.to_owned());
                }
            }
        }
    }
    out
}

/// **Read the mark once a frame**, ahead of whatever draws it, so the drawing is one read.
fn refresh_the_mark(
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    mut marked: ResMut<Marked>,
) {
    let (Some(project), Some(open)) = (project, open) else {
        if !marked.ids.is_empty() {
            marked.ids.clear();
        }
        return;
    };
    marked.refresh(&project, &open);
}

/// **Draw one line under each marked piece**, in the actor's ink.
///
/// **One line, at the piece's near edge**, and no glyph: Lehmann et al. 2026
/// (10.1145/3772318.3790648) is why a mark is worth drawing at all, and Park et al. 2026
/// (10.1145/3772318.3790793) is why it is one line rather than a badge on every piece — cues at the
/// locus of manipulation improved the shared model and cluttered it.
fn draw_the_marks(
    marked: Res<Marked>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    mut gizmos: Gizmos,
) {
    // **The switch the owner may drop the mark by**, and the resource keeps filling either way so an
    // agent's read does not depend on what the person chose to draw.
    if settings.as_deref().is_some_and(|s| !s.mark_agent_changes) || marked.ids.is_empty() {
        return;
    }
    let (Some(project), Some(open)) = (project.as_deref(), open.as_deref()) else {
        return;
    };
    // **The one colour this editor paints an agent's work in**: `Ink::suggest` is the tone the file
    // editor tints an agent's lines and the follow's ring paints a proposal, so a mark reads as the
    // Night Shift's everywhere it appears.
    let ink = crate::chrome::ink().suggest;
    for id in &marked.ids {
        let Some(index) = open.map.placements.iter().position(|p| &p.id == id) else {
            continue;
        };
        let Some((centre, size)) = crate::editor::placement_bounds(project, open, index) else {
            continue;
        };
        // **The ground, not the piece's centre height**: the line stands at the footprint's near edge,
        // and the near edge is where the piece meets what it stands on.
        let y = centre.y - size.y * 0.5 + MARK_LIFT_M;
        let half_w = (size.x * 0.5 - MARK_INSET_M).max(MARK_MIN_M * 0.5);
        let half_d = (size.z * 0.5 - MARK_INSET_M).max(MARK_MIN_M * 0.5);
        // **The near footprint edge** — the one facing the camera, which at the Map's fixed iso yaw is
        // the `+x` side. One line, so the mark is a statement about where the piece is and not a box
        // drawn around it.
        let from = Vec3::new(centre.x + half_w, y, centre.z - half_d);
        let to = Vec3::new(centre.x + half_w, y, centre.z + half_d);
        gizmos.line(from, to, ink);
    }
}

/// Registers the mark: the resource, and the pass that reads it.
pub struct MarkedPlugin;

impl Plugin for MarkedPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Marked>()
            .add_systems(
                Update,
                (refresh_the_mark, draw_the_marks.after(refresh_the_mark))
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}
