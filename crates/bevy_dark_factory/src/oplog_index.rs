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
//! added, removed or moved; the grid cells a terrain stroke moved and the world box of every carve it
//! wrote; and the project files it wrote. A query names a placement id, a cell (`[x, z]`), a region
//! (`[x0, z0, x1, z1]` in map metres) or a file path, and gets the lines whose footprint touches it,
//! oldest first, each with its source, the note it was stamped with (#703) and that note's text.
//!
//! # Why it is cached, and what invalidates it
//!
//! **A read is O(file) and an answer must not be.** The index is built once from the whole log and
//! kept until one of **its inputs** moves: the log's path, size and modification time, and the open
//! map's path and stamp. The map is an input because a placement's grid cell is read from the map as it
//! stands now; opening a different map, or moving the placements, is a different answer, so the key
//! carries it and the answer cannot be served from a map it was not built against.
//!
//! # The shape of a line's footprint, and what a line cannot say
//!
//! **A line's own record, not a replay.** The footprint is read from what the line wrote: its `inverse`
//! (the rows a change added and the rows it removed, and the terrain cells a stroke set back), its
//! `params` and `after` (the id or the path a call named), and, for a carve, the entries the line's
//! recorded volume text holds. A line written before this index existed carries the same fields, so a
//! log from before #712 answers the same question it always did.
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
    /// Every grid cell it touched that its own record names: the cell a terrain stroke set back.
    /// **A placement's cell is not here**: it is read from the open map at query time, because the map
    /// is the one piece of an answer that can change while the log does not (#712's review).
    cells: Vec<(i32, i32)>,
    /// The world box of every carve it wrote, `[x0, y0, z0, x1, y1, z1]` in map metres.
    carves: Vec<[f32; 6]>,
    /// Every project file it wrote, relative to the project root.
    files: Vec<String>,
}

/// **The footprint index**: the log read once, and the inputs it was read against.
///
/// Not a Bevy resource: it is the query's own cache, built on first use and kept beside the reader, so
/// a question asked twice about one log reads one file. [`crate::oplog_view::OplogView`] is the
/// *verdict* on the same file (whether it reads), and the two are separate facts.
#[derive(Debug, Default, Resource)]
pub struct FootprintIndex {
    /// Every input the answer depends on: the log's path and stamp, and the open map's.
    key: Option<Key>,
    /// The lines, oldest first.
    lines: Vec<Indexed>,
}

/// **What the answer was built from.** A stamp that named only the log would serve an answer about one
/// map's placement cells while another map is open, so the map is in the key too (the repo's rule: a
/// cache names every input it read).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    log: PathBuf,
    log_stamp: Stamp,
    /// The open map's file and stamp; `None` when none is open, which is a different answer.
    map: Option<(PathBuf, Stamp)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &std::path::Path) -> Option<Stamp> {
        std::fs::metadata(path).ok().map(|m| Stamp { length: m.len(), modified: m.modified().ok() })
    }
}

impl FootprintIndex {
    /// **The lines whose footprint touches `object`, oldest first**, from the index, rebuilding it when
    /// an input moved. The open map is read once here and passed into the match, because a placement's
    /// cell is a fact about the map and not about the log.
    pub fn history_of(&mut self, project: &crate::project::Project, object: &Object) -> Result<Vec<crate::ops::Entry>, crate::ops::Refusal> {
        self.rebuild_if_moved(project, object)?;
        let at = placement_cells(project);
        Ok(self.lines.iter().filter(move |l| object.touches(l, &at)).map(|l| l.line.clone()).collect())
    }

    /// **Whether any line of the log names this placement**, whether it is still on the map or not.
    ///
    /// **A removed piece's history is exactly what a person asks for after it is gone** (#712's review,
    /// item 1): "what happened to `wall@3`" is answered by the lines that moved it, by the removal, and
    /// by the put-back, and refusing the id because the map no longer holds it hides the whole reason
    /// it is gone. So a query refuses an id only when it is on neither the map nor any line.
    pub fn names(&mut self, project: &crate::project::Project, id: &str) -> Result<bool, crate::ops::Refusal> {
        self.rebuild_if_moved(project, &Object::Placement(id.to_owned()))?;
        Ok(self.lines.iter().any(|l| l.placements.iter().any(|p| p == id)))
    }

    /// **Whether the open map's expansion makes this id a row**, which no hand-authored row and no log line
    /// has to say (#712's review, item 1).
    ///
    /// A stamp's members (`<stamp>/<member>`) and a run's posts (`<run id>/<n>`) exist only through
    /// [`blueprint_model::map::Map::expanded`], so a map's own `placements` list never holds them and
    /// `stamp_add` records the stamp's id alone. An id that arrives by either route is a real row that
    /// answers with the lines naming it — possibly none, which is an honest `total: 0` — and not a refusal.
    ///
    /// **Answered from the map's own methods, not from the id's shape.** [`blueprint_model::map::Map::stamp_of`]
    /// says whether the id is a member of a stamp *this* map holds, and the run check asks whether the id is a
    /// post of a run this map lays. A hand-placed id with a `/` is neither, and stays a refusal.
    /// A map that does not read or expand answers `false` here: the expansion is what would make the row, and
    /// a map the editor cannot expand is a state the person is already being told about.
    pub fn names_an_expanded_row(&self, project: &crate::project::Project, id: &str) -> bool {
        let Some(name) = project.open_map_name.as_deref() else { return false };
        let path = project.maps_dir.join(blueprint_model::naming::map_file_name(name));
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        let Ok(map) = blueprint_model::map::Map::parse(&text) else { return false };
        if map.stamp_of(id).is_some() {
            return true;
        }
        map.runs.iter().any(|r| {
            blueprint_model::run::lay(&r.run, &project.library)
                .is_ok_and(|posts| posts.iter().enumerate().any(|(n, _)| blueprint_model::run::post_id(&r.id, n) == id))
        })
    }

    /// **What stands in the way of undoing one line**, under the caller's own footprint guard: the
    /// first later change still in effect that touched the same ground, or whose ground the log does
    /// not record at all.
    ///
    /// **An unknown footprint blocks.** The undo the strip asks for is
    /// [`crate::ops::undo_under_its_own_guard`], which trusts this answer instead of the map-wide
    /// "a newer change exists" check. A later line the index cannot place — a fill that names no row,
    /// a style edit, a design area — might be on that ground, and an answer of "nothing there" would
    /// let one person's undo overwrite it. So a later line with **no** placements, cells, carves or
    /// files is refused as unknown, and only a later line that is *known* to stand elsewhere is let
    /// past.
    ///
    /// **The same line is never its own blocker**, and a line already taken back is not either: only
    /// lines newer than this one and still in effect can be overwritten.
    pub fn blocking_later(&mut self, project: &crate::project::Project, line_id: &str) -> Result<Option<(String, String)>, crate::ops::Refusal> {
        // **The rebuild's refusal names the id asked about**, not an empty one: the object is what a
        // damaged log's sentence is about.
        self.rebuild_if_moved(project, &Object::Placement(line_id.to_owned()))?;
        let Some(at) = self.lines.iter().position(|l| l.line.operation_id == line_id) else {
            return Ok(None);
        };
        // **`get`, not an index**: the `position` above proves it, but library code has no panicking
        // index even where it is proved.
        let Some(mine) = self.lines.get(at) else { return Ok(None) };
        // **This line's own ground**, as the map says it stands: a placement's cell is read from the map
        // now, because the index holds ids and the map holds where they are.
        let where_at = placement_cells(project);
        let mine_cells: Vec<(i32, i32)> = mine
            .cells
            .iter()
            .copied()
            .chain(mine.placements.iter().filter_map(|p| where_at.get(p).copied()))
            .collect();
        // **Only a line still in effect can be overwritten**: one a later undo took back is not, and
        // one that is itself an undo is not a change of its own ground — it is in the log so the person
        // can read the pair.
        for later in self.lines.iter().skip(at + 1) {
            let undone = self.lines.iter().any(|u| u.line.undoes.as_deref() == Some(later.line.operation_id.as_str()));
            if later.line.outcome != "applied" || later.line.undoes.is_some() || undone {
                continue;
            }
            if later.placements.is_empty() && later.cells.is_empty() && later.carves.is_empty() && later.files.is_empty() {
                return Ok(Some((
                    later.line.operation_id.clone(),
                    "the log records no ground for it, so this change cannot be told apart from one on the same ground".to_owned(),
                )));
            }
            if let Some(p) = later.placements.iter().find(|p| mine.placements.contains(p)) {
                return Ok(Some((later.line.operation_id.clone(), format!("placement {p}"))));
            }
            if let Some((x, z)) = later.cells.iter().find(|c| mine_cells.contains(c)) {
                return Ok(Some((later.line.operation_id.clone(), format!("cell ({x},{z})"))));
            }
            if let Some(f) = later.files.iter().find(|f| mine.files.contains(f)) {
                return Ok(Some((later.line.operation_id.clone(), format!("file {f}"))));
            }
        }
        Ok(None)
    }

    /// **Re-read the log when an input moved**, or when another project's log or map is asked for. A log
    /// that does not read refuses, naming its line and field and the object asked about, the way the
    /// undo walk and the fence do: a query that skipped a damaged line would answer "nothing touched
    /// this" where a line it could not read may have.
    fn rebuild_if_moved(&mut self, project: &crate::project::Project, object: &Object) -> Result<(), crate::ops::Refusal> {
        let log = crate::ops::oplog_path(project);
        let map = project.open_map_name.as_deref().map(|name| project.maps_dir.join(blueprint_model::naming::map_file_name(name)));
        let key = Key {
            log_stamp: Stamp::of(&log).unwrap_or(Stamp { length: 0, modified: None }),
            log,
            map: map.and_then(|path| Stamp::of(&path).map(|stamp| (path, stamp))),
        };
        if self.key.as_ref() == Some(&key) {
            return Ok(());
        }
        let entries = crate::ops::read_entries_strict(project, &format!("what happened to {} in this project", object.said()))?;
        // **The kit directory is where a map's own files live** (`<kit>/terrain/m.yaml`), and it is a
        // fact about the project, not the log: a line's `map` names the stem, and the kit is what turns
        // it into a path a person can name.
        let kit = project.blueprint_dir.strip_prefix(&project.root).ok().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        self.lines = entries.iter().map(|e| index_line(e, &kit)).collect();
        // **An undo touches what the line it took back touched** (#716): its own record is the
        // inverse's parameters, which name no id, so a person who undid a wall's move would not find
        // the undo in that wall's history — and the history would read as though the move were still
        // in effect. One pass over the whole log, because a line may be undone by one after it.
        let mut by_id: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (i, line) in self.lines.iter().enumerate() {
            by_id.insert(line.line.operation_id.clone(), i);
        }
        let inherited: Vec<(usize, Indexed)> = self
            .lines
            .iter()
            .filter_map(|line| {
                let undone = by_id.get(line.line.undoes.as_deref()?)?;
                Some((by_id[&line.line.operation_id], self.lines[*undone].clone()))
            })
            .collect();
        for (at, touched) in inherited {
            let line = &mut self.lines[at];
            line.placements.extend(touched.placements);
            line.placements.sort();
            line.placements.dedup();
            line.cells.extend(touched.cells);
            line.cells.sort();
            line.cells.dedup();
            line.carves.extend(touched.carves);
            line.files.extend(touched.files);
            line.files.sort();
            line.files.dedup();
        }
        self.key = Some(key);
        Ok(())
    }
}

/// **Where every placement on the open map stands, in cells**, by id: the map's rows read once per
/// query, which is what keeps a placement's cell a fact about the map and not a fact the log baked in.
fn placement_cells(project: &crate::project::Project) -> std::collections::HashMap<String, (i32, i32)> {
    let mut at = std::collections::HashMap::new();
    let Some(name) = project.open_map_name.as_deref() else { return at };
    let path = project.maps_dir.join(blueprint_model::naming::map_file_name(name));
    let Ok(text) = std::fs::read_to_string(path) else { return at };
    let Ok(map) = blueprint_model::map::Map::parse(&text) else { return at };
    for p in &map.placements {
        at.insert(p.id.clone(), cell_of(p.at));
    }
    at
}

/// The grid cell a world point stands in.
fn cell_of(at: (f32, f32)) -> (i32, i32) {
    ((at.0 / blueprint_model::grid::TILE).floor() as i32, (at.1 / blueprint_model::grid::TILE).floor() as i32)
}

/// **What a query asks for**: a placement id, a grid cell, a world region or a project file.
#[derive(Clone, Debug, PartialEq)]
pub enum Object {
    Placement(String),
    Cell(i32, i32),
    /// `[x0, z0, x1, z1]` in map metres.
    Region([f32; 4]),
    /// A project file, relative to the project root (`assets/blueprint/maps/m.map.yaml`).
    File(String),
}

impl Object {
    /// **The query `blueprint/oplog_read {object}` names**, or `None` for a shape the query does not
    /// know. A string is a placement id or a path in the project — `parse_str` says which by whether it
    /// looks like a path — an array of two integers is a cell, and an array of four numbers is a region.
    pub fn parse(v: &Value) -> Option<Object> {
        match v {
            Value::String(s) => Some(Object::parse_str(s)),
            Value::Array(a) if a.len() == 2 => Some(Object::Cell(a[0].as_i64()? as i32, a[1].as_i64()? as i32)),
            Value::Array(a) if a.len() == 4 => {
                let f = |i: usize| a[i].as_f64().map(|x| x as f32);
                Some(Object::Region([f(0)?, f(1)?, f(2)?, f(3)?]))
            }
            _ => None,
        }
    }

    /// **A string is a file when its last segment carries an extension** (`.yaml`, `.jsonl`); otherwise
    /// it is a placement id.
    ///
    /// **Not by the `/`**: a placement id carries a namespace (`site/wall@3`), so a rule that read any
    /// slash as a path would turn every id into a file and refuse nothing. A file the editor writes has
    /// an extension, and an id's last segment is `wall@3` — no extension — so the one test separates them.
    pub fn parse_str(s: &str) -> Object {
        let last = s.rsplit('/').next().unwrap_or(s);
        if last.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty()) {
            Object::File(s.to_owned())
        } else {
            Object::Placement(s.to_owned())
        }
    }

    /// **What a refusal calls this**, so the sentence names the id asked about.
    pub fn said(&self) -> String {
        match self {
            Object::Placement(id) => format!("`{id}`"),
            Object::Cell(x, z) => format!("cell ({x},{z})"),
            Object::Region(r) => format!("the region {}..{} by {}..{}", r[0].min(r[2]), r[0].max(r[2]), r[1].min(r[3]), r[1].max(r[3])),
            Object::File(p) => format!("`{p}`"),
        }
    }

    /// **Whether this line's footprint touches the object**, with the placement-to-cell table of the
    /// map as it stands now.
    fn touches(&self, line: &Indexed, at: &std::collections::HashMap<String, (i32, i32)>) -> bool {
        match self {
            Object::Placement(id) => line.placements.iter().any(|p| p == id),
            Object::File(path) => line.files.iter().any(|f| f == path),
            Object::Cell(x, z) => {
                line.cells.contains(&(*x, *z))
                    || line.placements.iter().any(|p| at.get(p) == Some(&(*x, *z)))
                    || line.carves.iter().any(|b| box_covers_cell(b, *x, *z))
            }
            Object::Region(r) => {
                let (ax0, az0, ax1, az1) = (r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3]));
                let t = blueprint_model::grid::TILE;
                let meets = |x: i32, z: i32| {
                    let (cx0, cz0, cx1, cz1) = (x as f32 * t, z as f32 * t, (x + 1) as f32 * t, (z + 1) as f32 * t);
                    cx0 < ax1 && ax0 < cx1 && cz0 < az1 && az0 < cz1
                };
                line.cells.iter().any(|(x, z)| meets(*x, *z))
                    || line.placements.iter().filter_map(|p| at.get(p)).any(|(x, z)| meets(*x, *z))
                    || line.carves.iter().any(|b| box_overlaps_rect(b, [ax0, az0, ax1, az1]))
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

/// **One line as the index holds it**: its own recorded rows, cells, carves and paths.
fn index_line(e: &crate::ops::Entry, kit: &str) -> Indexed {
    let mut placements: Vec<String> = Vec::new();
    let mut cells: Vec<(i32, i32)> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut carves: Vec<[f32; 6]> = Vec::new();
    if let Some(d) = e.inverse.as_ref().and_then(crate::ops::RowDelta::undoing) {
        placements.extend(d.remove_placements.iter().cloned());
        for a in &d.add_placements {
            placements.push(a.row.id.clone());
        }
    }
    // **A terrain stroke's own inverse names the cells it set back** (`ops_terrain`: `restore` is
    // `(cell index, height)` pairs), so the cells it moved are in the line itself; the map is not
    // needed to say which ground a stroke took.
    for v in [Some(&e.params), e.inverse.as_ref(), e.after.as_ref()].into_iter().flatten() {
        if let Some(s) = v.get("id").and_then(Value::as_str) {
            placements.push(s.to_owned());
        }
        // **A move names every piece it carried**, the one dragged and the ones riding on it
        // (`placement_move`'s `after.ids`), so one line is in both pieces' histories.
        if let Some(ids) = v.get("ids").and_then(Value::as_array) {
            placements.extend(ids.iter().filter_map(|i| i.as_str()).map(str::to_owned));
        }
        if let Some(s) = v.get("path").and_then(Value::as_str) {
            files.push(s.to_owned());
        }
        // **A note names the things it is about** (#705, #712): `note_add` carries `anchors`, and a
        // placement anchor is a thing the line touched.
        if let Some(anchors) = v.get("anchors").and_then(Value::as_array) {
            for a in anchors {
                if let Some(p) = a.pointer("/subject/placement").and_then(Value::as_str) {
                    placements.push(p.to_owned());
                }
            }
        }
        // **A carve's ground is the file's own text** (#711): `volume_edit` records the whole volume it
        // wrote in `after.text`, so the entries this line put there are read back here.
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
    // **The cells of a terrain line, from the field it left**: the after-text carries the whole
    // heightfield (origin, cell size and width), so a `restore` index becomes a cell here. Without it
    // the query would promise "the ground a terrain stroke took" and hold an index that names no cell.
    if e.op == "terrain_stroke"
        && let Some(field) = e.after.as_ref().and_then(|a| a.get("text")).and_then(Value::as_str).and_then(|t| blueprint_model::heightfield::Heightfield::parse(t).ok())
    {
        // A `restore` pair is one cell; a stroke with no `restore` (a `create`) is the whole field, which
        // is what [`Heightfield::apply`] reports when it starts one.
        let named: std::collections::HashSet<usize> = e
            .inverse
            .as_ref()
            .and_then(|i| i.get("restore"))
            .and_then(Value::as_array)
            .map(|rows| rows.iter().filter_map(|r| r.as_array().and_then(|p| p.first()).and_then(Value::as_u64).map(|i| i as usize)).collect())
            .unwrap_or_default();
        cells.clear();
        let touched: Vec<usize> =
            if named.is_empty() { (0..field.heights.len()).collect() } else { named.iter().copied().collect() };
        for i in touched {
            let (x, z) = ((i % field.width) as f32, (i / field.width) as f32);
            let (cx0, cz0) = (field.origin.0 + x * field.cell_m, field.origin.1 + z * field.cell_m);
            let (cx1, cz1) = (field.origin.0 + (x + 1.0) * field.cell_m, field.origin.1 + (z + 1.0) * field.cell_m);
            for cx in (cx0 / blueprint_model::grid::TILE).floor() as i32..=((cx1 - f32::EPSILON) / blueprint_model::grid::TILE).floor() as i32 {
                for cz in (cz0 / blueprint_model::grid::TILE).floor() as i32..=((cz1 - f32::EPSILON) / blueprint_model::grid::TILE).floor() as i32 {
                    cells.push((cx, cz));
                }
            }
        }
    }
    // **A file a line wrote, when the line names its map and not its path**: `terrain_stroke`,
    // `volume_edit`, `volume_set` and a map's own writes record `map` and the text they saved, and the
    // path is that map's file under the blueprint directory. Named here so `{object: "<path>"}` finds
    // them, not only a line that carried a `path` outright.
    if files.is_empty()
        && let Some(map) = e.after.as_ref().and_then(|a| a.get("map")).and_then(Value::as_str)
        && e.after.as_ref().and_then(|a| a.get("text")).is_some()
    {
        // **The path each kind writes**, by the one directory its operation writes into
        // (`blueprint_model::reload::KINDS`): a map is `maps/<name>.map.yaml`, the rest are
        // `<dir>/<name>.yaml`.
        let stem = blueprint_model::naming::map_file_name(map).trim_end_matches(".map.yaml").to_owned();
        let under = |dir: &str, file: String| format!("{}/{dir}/{file}", kit.trim_end_matches('/')).trim_start_matches('/').to_owned();
        let path = match e.op.as_str() {
            "terrain_stroke" | "terrain_preset" => Some(under("terrain", format!("{stem}.yaml"))),
            "volume_edit" | "volume_set" => Some(under("volume", format!("{stem}.yaml"))),
            "water_run" | "water_set" => Some(under("water", format!("{stem}.yaml"))),
            "map_create" | "map_settings" | "map_save" | "map_rename" => Some(under("maps", format!("{stem}.map.yaml"))),
            _ => None,
        };
        files.extend(path);
    }
    placements.sort();
    placements.dedup();
    cells.sort();
    cells.dedup();
    files.sort();
    files.dedup();
    Indexed { line: e.clone(), placements, cells, carves, files }
}

/// **The answer to `blueprint_read_oplog {object}`, as JSON**: the log entry's own fields, its source
/// and the note it was written under, and that note's text.
///
/// **The note's text is read for this answer alone**, from the map's notes file, rather than held in
/// the index: a note's text changes under the same id, and a history that quoted the text from the
/// minute the line was written would show a sentence the person has since edited. A line written under
/// a note that has since been removed carries the id and no text.
pub fn line_with_note(e: &crate::ops::Entry, notes: &blueprint_model::notes::Notes) -> Value {
    let note_text = e.note.as_deref().and_then(|id| notes.get(id).map(|n| n.text.clone()));
    let mut out = serde_json::to_value(e).unwrap_or(Value::Null);
    if let Some(id) = &e.note {
        out["note"] = json!(id);
    }
    out["note_text"] = note_text.map_or(Value::Null, Value::String);
    out
}

/// **The notes of the open map**, loaded once per answer rather than once per line: a history of a
/// hundred lines was a hundred file reads for one file's text.
pub fn notes_of(project: &crate::project::Project) -> blueprint_model::notes::Notes {
    project
        .open_map_name
        .as_deref()
        .map(blueprint_model::naming::map_file_name)
        .and_then(|file| blueprint_model::notes::Notes::load(&blueprint_model::notes::path_for_map(&project.maps_dir.join(file))).ok())
        .unwrap_or_default()
}
