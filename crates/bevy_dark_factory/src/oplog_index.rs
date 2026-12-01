//! **What happened to one thing** (#712, NS-22): the operation log asked by object, from one cached
//! index.
//!
//! `blueprint_read_oplog` was a flat list. Each line named the operation and its parameters and
//! nothing said **which thing** it changed, so a person asking "who moved this wall, and why" had to
//! page a log that is one line per operation and read the parameters of each — and one read of a
//! 50,000-line log is a 431 ms frame (`oplog_view.rs`, measured on `big`). There was no way to ask for
//! the slice that matters.
//!
//! So the log is read once into an index keyed by the things each line touched: the placements it
//! added, removed or moved; the grid cells those pieces stood on and the cells a terrain stroke
//! moved; the world box of every carve it wrote; and the project files it wrote. A query names a
//! placement id, a cell (`[x, z]`) or a region (`[x0, z0, x1, z1]` in map metres) and gets the lines
//! whose footprint touches it, oldest first, each with its source, the note it was stamped with
//! (#703) and that note's text.
//!
//! # Why it is cached, and what invalidates it
//!
//! **A read is O(file) and an answer must not be.** The index is built once from the whole log and
//! kept until the file's **size or modification time** moves — the same stamp the Agent workspace's
//! history watches — at which point it is rebuilt on the next question. A log is append-only, so an
//! append moves both; a rewrite that keeps the size but changes a line's author also moves the mtime,
//! so no change hides behind the cache. The stamp is read on every query and costs one `metadata`
//! call, which is the price of never answering from a log that has moved.
//!
//! # The shape of a line's footprint, and what a line cannot say
//!
//! **A line's own record, not a replay.** The footprint is read from what the line wrote: its
//! `inverse` (the rows a change added and the rows it removed, with the cells a row stood on), its
//! `params` and `after` (the id or the path a call named), and, for a carve, the entries the log's
//! recorded file text carries. A line written before this index existed carries the same fields, so a
//! log from before #712 answers the same question it always did — the only thing a line can never
//! say is a placement's ground when the removal happened and the row was added back and forth, which
//! the cells a terrain stroke recorded cover instead.
//!
//! Research, each passage quoted in the series' tracking issue (#730):
//! - 10.1145/3610220 (Cheng et al. 2023), p18 l349: "Current tools only support branching of an entire
//!   project file, but CAD users expressed the need to branch just a subset of the project, like a
//!   single part file or subassembly" — a thing's own history is the subset a person works on.
//! - 10.1145/3706598.3714259 (Riche et al. 2025), p14 l366: "Old edits get lost when new edited are
//!   prompted" — an edit that cannot be found afterwards is lost.

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::prelude::Resource;
use serde_json::{Value, json};

/// **One line of the log, as the index holds it**: the fields a person's history reads, and the
/// footprint the query matches against.
#[derive(Clone, Debug, PartialEq)]
struct Indexed {
    line: crate::ops::Entry,
    /// Every placement id this line added, removed or moved.
    placements: Vec<String>,
    /// Every grid cell it touched: where a piece it placed or moved stood, and where a terrain stroke
    /// moved the ground.
    cells: Vec<(i32, i32)>,
    /// The world box of every carve it wrote, `[x0, y0, z0, x1, y1, z1]` in map metres.
    carves: Vec<[f32; 6]>,
    /// Every project file it wrote, relative to the project root.
    files: Vec<String>,
}

/// **The footprint index**: the log read once, and the stamp it was read at.
///
/// Not a Bevy resource: it is the query's own cache, built on first use and kept beside the reader, so
/// a question asked twice about one log reads one file. [`crate::oplog_view::OplogView`] is the
/// *verdict* on the same file (whether it reads), and the two are separate facts.
#[derive(Debug, Default, Resource)]
pub struct FootprintIndex {
    /// The log this index describes; another project's log starts it afresh.
    path: Option<PathBuf>,
    /// The file's size and modification time when it was read.
    stamp: Option<Stamp>,
    /// The lines, oldest first.
    lines: Vec<Indexed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl FootprintIndex {
    /// **The lines whose footprint touches `object`, oldest first**, read from the index, rebuilding
    /// it when the log moved.
    pub fn history_of(&mut self, project: &crate::project::Project, object: &Object) -> Result<Vec<crate::ops::Entry>, crate::ops::Refusal> {
        self.rebuild_if_moved(project)?;
        Ok(self.lines.iter().filter(move |l| object.touches(l)).map(|l| l.line.clone()).collect())
    }

    /// **Every line, oldest first**, so a caller with no filter reads the same index the query does.
    pub fn all(&mut self, project: &crate::project::Project) -> Result<Vec<crate::ops::Entry>, crate::ops::Refusal> {
        self.rebuild_if_moved(project)?;
        Ok(self.lines.iter().map(|l| l.line.clone()).collect())
    }

    /// **Re-read the log when its size or modification time moved**, or when another project's log is
    /// asked for. A log that does not read refuses, naming its line and field, the way the undo walk
    /// and the fence do: a query that skipped a damaged line would answer "nothing touched this"
    /// where a line it could not read may have.
    fn rebuild_if_moved(&mut self, project: &crate::project::Project) -> Result<(), crate::ops::Refusal> {
        let path = crate::ops::oplog_path(project);
        let meta = std::fs::metadata(&path).ok();
        let stamp = meta.map(|m| Stamp { length: m.len(), modified: m.modified().ok() });
        if self.path.as_ref() == Some(&path) && self.stamp == stamp && stamp.is_some() {
            return Ok(());
        }
        let map = open_map_of(project);
        let entries = crate::ops::read_entries_strict(project, "what happened to that thing in this project")?;
        self.lines = entries.iter().map(|e| index_line(e, map.as_ref())).collect();
        // **An undo touches what the line it took back touched** (#716): its own record is the
        // inverse's parameters, which name no id, so a person who undid a wall's move would not find
        // the undo in that wall's history — and the history would read as though the move were still
        // in effect. One pass over the whole log, because a line may be undone by one after it.
        let mut by_id: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (i, line) in self.lines.iter().enumerate() {
            by_id.insert(line.line.operation_id.clone(), i);
        }
        let inherited: Vec<(usize, Vec<String>, Vec<(i32, i32)>, Vec<[f32; 6]>, Vec<String>)> = self
            .lines
            .iter()
            .filter_map(|line| {
                let target = line.line.undoes.as_deref()?;
                let undone = by_id.get(target)?;
                let t = &self.lines[*undone];
                Some((by_id[&line.line.operation_id], t.placements.clone(), t.cells.clone(), t.carves.clone(), t.files.clone()))
            })
            .collect();
        for (at, placements, cells, carves, files) in inherited {
            let line = &mut self.lines[at];
            line.placements.extend(placements);
            line.placements.sort();
            line.placements.dedup();
            line.cells.extend(cells);
            line.cells.sort();
            line.cells.dedup();
            line.carves.extend(carves);
            line.files.extend(files);
            line.files.sort();
            line.files.dedup();
        }
        self.path = Some(path);
        self.stamp = stamp;
        Ok(())
    }
}

/// **What a query asks for**: a placement id, a grid cell or a world region.
#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    Placement(String),
    Cell(i32, i32),
    /// `[x0, z0, x1, z1]` in map metres.
    Region([f32; 4]),
}

impl Object {
    /// **The query `blueprint/oplog_read {object}` names**, or `None` when none was given (the flat
    /// list, unchanged). A string that is a placement id or a path in the project, an array of two
    /// integers, or an array of four numbers.
    pub fn parse(v: &Value) -> Option<Object> {
        match v {
            Value::String(s) => Some(Object::Placement(s.clone())),
            Value::Array(a) if a.len() == 2 => {
                Some(Object::Cell(a[0].as_i64()? as i32, a[1].as_i64()? as i32))
            }
            Value::Array(a) if a.len() == 4 => {
                let f = |i: usize| a[i].as_f64().map(|x| x as f32);
                Some(Object::Region([f(0)?, f(1)?, f(2)?, f(3)?]))
            }
            _ => None,
        }
    }

    /// **Whether this line's footprint touches the object.**
    fn touches(&self, line: &Indexed) -> bool {
        match self {
            Object::Placement(id) => line.placements.iter().any(|p| p == id),
            Object::Cell(x, z) => line.cells.contains(&(*x, *z)) || line.carves.iter().any(|b| box_covers_cell(b, *x, *z)),
            Object::Region(r) => {
                let (ax0, az0, ax1, az1) = (r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3]));
                let t = blueprint_model::grid::TILE;
                line.cells.iter().any(|(x, z)| {
                    let (cx0, cz0, cx1, cz1) = (*x as f32 * t, *z as f32 * t, (*x + 1) as f32 * t, (*z + 1) as f32 * t);
                    cx0 < ax1 && ax0 < cx1 && cz0 < az1 && az0 < cz1
                }) || line.carves.iter().any(|b| box_overlaps_rect(b, [ax0, az0, ax1, az1]))
            }
        }
    }
}

/// Whether a carve box, `[x0, y0, z0, x1, y1, z1]`, covers a grid cell's own ground.
fn box_covers_cell(b: &[f32; 6], x: i32, z: i32) -> bool {
    let t = blueprint_model::grid::TILE;
    let (cx0, cz0) = (x as f32 * t, z as f32 * t);
    b[0] <= cx0 && cx0 < b[3] && b[2] <= cz0 && cz0 < b[5]
}

/// Whether a carve box's floor plan meets a world rectangle; touching edges do not.
fn box_overlaps_rect(b: &[f32; 6], r: [f32; 4]) -> bool {
    b[0] < r[2] && r[0] < b[3] && b[2] < r[3] && r[1] < b[5]
}

/// **The open map's file text, from its name**, or `None` when the project has no such map: the index
/// reads cells against the map's rows as they stood when the query ran, which is the only ground the
/// log's ids can be placed on without replaying every line.
fn open_map_of(project: &crate::project::Project) -> Option<blueprint_model::map::Map> {
    let name = project.open_map_name.as_deref()?;
    let path = project.maps_dir.join(blueprint_model::naming::map_file_name(name));
    let text = std::fs::read_to_string(path).ok()?;
    blueprint_model::map::Map::parse(&text).ok()
}

/// **One line as the index holds it**: its own recorded rows and paths, and the ground they stood on.
fn index_line(e: &crate::ops::Entry, map: Option<&blueprint_model::map::Map>) -> Indexed {
    let cell = |at: (f32, f32)| {
        ((at.0 / blueprint_model::grid::TILE).floor() as i32, (at.1 / blueprint_model::grid::TILE).floor() as i32)
    };
    let mut placements: Vec<String> = Vec::new();
    let mut cells: Vec<(i32, i32)> = Vec::new();
    if let Some(d) = e.inverse.as_ref().and_then(crate::ops::RowDelta::undoing) {
        placements.extend(d.remove_placements.iter().cloned());
        for a in &d.add_placements {
            placements.push(a.row.id.clone());
            cells.push(cell(a.row.at));
        }
    }
    let mut files: Vec<String> = Vec::new();
    let mut carves: Vec<[f32; 6]> = Vec::new();
    for v in [Some(&e.params), e.inverse.as_ref(), e.after.as_ref()].into_iter().flatten() {
        if let Some(s) = v.get("id").and_then(Value::as_str) {
            placements.push(s.to_owned());
        }
        if let Some(s) = v.get("path").and_then(Value::as_str) {
            files.push(s.to_owned());
        }
        // **A note names the things it is about** (#705, #712): `note_add` carries `anchors`, and a
        // placement anchor is a thing the line touched — a person asking what happened to A should
        // see the note that was written about it.
        if let Some(anchors) = v.get("anchors").and_then(Value::as_array) {
            for a in anchors {
                if let Some(p) = a.pointer("/subject/placement").and_then(Value::as_str) {
                    placements.push(p.to_owned());
                }
            }
        }
        // **A carve's ground is the file's own text** (#711): `volume_edit` records the whole volume it
        // wrote in `after.text`, so the entries this line put there are read back here rather than
        // re-meshed.
        if let Some(text) = v.get("text").and_then(Value::as_str)
            && e.op.starts_with("volume_")
            && let Ok(volume) = blueprint_model::volume::Volume::parse(text)
        {
            carves.extend(volume.edits.iter().filter(|x| x.mode == blueprint_model::volume::Mode::Carve).map(|x| {
                let b = x.bounds();
                [b.min_m[0], b.min_m[1], b.min_m[2], b.max_m[0], b.max_m[1], b.max_m[2]]
            }));
        }
    }
    placements.sort();
    placements.dedup();
    for id in &placements {
        if let Some(p) = map.and_then(|m| m.placements.iter().find(|p| &p.id == id)) {
            cells.push(cell(p.at));
        }
    }
    cells.sort();
    cells.dedup();
    files.sort();
    files.dedup();
    Indexed { line: e.clone(), placements, cells, carves, files }
}

/// **The answer to `blueprint_read_oplog {object}`, as a JSON line**: the log entry's own fields, its
/// source and the note it was written under, and that note's text.
///
/// **The note's text is read for this answer alone**, from the map's notes file, rather than held in
/// the index: a note's text changes under the same id, and a history that quoted the text from the
/// minute the line was written would show a sentence the person has since edited. A line written
/// under a note that has since been removed carries the id and no text.
pub fn line_with_note(project: &crate::project::Project, e: &crate::ops::Entry) -> Value {
    let note_text = e.note.as_deref().and_then(|id| note_text(project, id));
    let mut out = serde_json::to_value(e).unwrap_or(Value::Null);
    if let Some(id) = &e.note {
        out["note"] = json!(id);
    }
    match note_text {
        Some(text) => out["note_text"] = json!(text),
        None => out["note_text"] = Value::Null,
    }
    out
}

/// **A note's text on the open map**, by id, or `None` when the map has no such note.
fn note_text(project: &crate::project::Project, id: &str) -> Option<String> {
    let name = project.open_map_name.as_deref()?;
    let path = project.maps_dir.join(blueprint_model::naming::map_file_name(name));
    let notes = blueprint_model::notes::Notes::load(&blueprint_model::notes::path_for_map(&path)).ok()?;
    notes.get(id).map(|n| n.text.clone())
}

