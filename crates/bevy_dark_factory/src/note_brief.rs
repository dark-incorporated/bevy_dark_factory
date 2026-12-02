//! **The brief an agent works a note from** (#715, NS-20): bounded, built when the note is claimed,
//! and never stored.
//!
//! `blueprint_state note=<id>` used to answer with the *bundle*: every piece within reach of the note,
//! the whole palette of the kit, and every earlier note on the map. On a big map that is most of the map
//! and most of the history, and none of it said what the pointed thing **is**, who last touched it or
//! what it looks like — so an agent failed on properties its context never described, and found things
//! by name because that was all it was given.
//!
//! The brief is the filtered slice instead, in the shape the research names:
//!
//! - `focus` — **each anchor in full**: the subject, the role, and, for a piece, its id, its piece, its
//!   transform, its look and **who last touched it** (the newest applied line of the operation log whose
//!   footprint names it, with that line's source and the note it was written under, #703).
//! - `near` — the pieces within the note's reach, each by id, piece and distance, **capped**.
//! - `far` — the rest of the map **counted per kind**, not listed.
//! - `sentence` — one restatement of the anchors and their roles, so an agent can repeat back what it
//!   was asked to do without the JSON.
//! - `kinds` — the pieces the anchors name and the ones near them. **This is where the palette was**: a
//!   kit's whole palette says what *could* be placed, and the kinds an agent can actually reach say what
//!   it may place here.
//!
//! `focus` and `sentence` are never shed: they are the note. Everything else is bounded by a constant
//! named below, so the answer's size does not grow with the map.
//!
//! # Why it is built and not stored
//!
//! **The brief is a reading of the map, the library and the log as they are now**, and the notes file is
//! a record of what people asked for — not a cache of what the map looked like when they asked. A stored
//! brief would be stale the moment the agent's own first write landed, and the agent would be reading a
//! picture of a map that no longer exists. So a claim stores nothing, and every `blueprint_state note=`
//! builds the brief again.
//!
//! # The before picture
//!
//! The note's *before* picture is the turn ledger's ([`crate::turn_ledger`]): a claim is the agent's first
//! act on the note, and the ledger opens a turn and asks for the picture then, so a second readback for the
//! note would be the same frame taken twice. The brief carries that picture under `before`; it is filled by
//! the editor's door ([`crate::ops_brp`]), which is the one place the ledger is in hand — this module is a
//! reading of the files, and a test's editor has no ledger to read.
//!
//! Research, the passages this shape is taken from (quoted in the series' tracking issue, #730):
//! - 10.1145/3613904.3642579 (De La Torre et al. 2024), p6 l343: "The output is a filtered, relevant summary
//!   of the scene, which is then used for conditioning subsequent modules like the Builder" — the model is
//!   conditioned on a filtered slice, never the whole scene.
//! - 10.1145/3640543.3645143 (Wang et al. 2024), p11 l279: the failures came from commands about "elements
//!   not captured in the system-generated visual narrations" — a summary that leaves a property out is a
//!   summary an agent will assume wrong, so `focus` carries the transform and the look.
//! - 10.48550/arxiv.2404.17672 (Huang et al. 2024), p3 l24: a vision-aware edit generator works from a
//!   picture of the state, which is why the brief carries the ledger's before picture.

use std::path::Path;

use blueprint_model::map::Map;
use blueprint_model::notes::{self, Anchor, Notes, Role, Subject};
use serde_json::{Value, json};

use crate::ops::Entry;
use crate::project::OpenMap;

/// **How many pieces `near` names.** The work area of a note is a handful of cells plus one of margin, so a
/// note that needs to be read piece by piece is a note over a room; past this, `far` counts the rest by kind and
/// says how many of them stood inside the note's own reach, so an agent can tell "a room I can read" from "a
/// whole quarter with more in it than the brief names".
pub const NEAR_CAP: usize = 24;

/// **How many operation rows a brief names** (#725, NS-21). Eight is the number the issue gives: enough for
/// the verbs of one kind of thing — place, move, remove and the `set_*` on a piece — and fewer than an index an
/// agent would scan. Past it, `blueprint_list_operations kind=` is the whole family.
pub const OPERATIONS_CAP: usize = 8;


/// **How many kinds of thing the brief names**, in `kinds` and in `far.by_kind`. A place uses a dozen kinds;
/// a map with more names the dozen the anchors hold and counts the rest, so neither list grows with the map.
pub const KINDS_CAP: usize = 12;

/// **The most bytes a brief may be**, which is the issue's bound and the test's. It is not enforced by
/// trimming — every list above is already capped — it is the claim this module's constants add up to.
pub const BRIEF_BYTES: usize = 8 * 1024;

/// **The brief for one note**, or `None` when no such note stands.
///
/// `open` is the map with the log beside it: an author is read from `<blueprint>/oplog.jsonl`, which is
/// `maps/`' sibling of the map file, so the log is found by the map's own path and not by a project root
/// that this module would otherwise have to be handed.
pub fn of(open: &OpenMap, notes: &Notes, id: &str, library: Option<&blueprint_model::library::Library>, before: Option<&Value>) -> Option<Value> {
    let note = notes.get(id)?;
    let map = &open.map;
    let log = log_beside(&open.map_path);
    let reach = note.reach_rect();
    let focus: Vec<Value> = note.anchors.iter().map(|a| focused(a, map, library, &log)).collect();
    let (near, far, kinds) = around(note, map, library, reach);
    // **The reach's own size, and how many of it `near` could name**: the sentence states both rather than
    // printing the cap as if it were the count (review of #715, item 1).
    // **The reach's own count**, which is the same rule `within` states (the rectangle in metres, so a piece at
    // the far edge is inside it), so the sentence and `near` cannot disagree about what "within reach" means.
    let in_reach = map
        .placements
        .iter()
        .filter(|p| reach.is_some_and(|r| p.at.0 >= r[0] && p.at.0 < r[2] && p.at.1 >= r[1] && p.at.1 < r[3]))
        .count();
    let sentence = sentence(note, map, &focus, near.len(), in_reach, far["far_total"].as_u64().unwrap_or(0));
    let (ops, ops_error) = operations(note);
    Some(json!({
        "id": note.id,
        "text": note.text,
        "status": note.status(),
        "holder": note.holder(),
        // **The anchors, in full**: what each one is, and — for a piece — its transform, its look and the
        // line that last touched it.
        "focus": focus,
        // **One sentence an agent can say back**, which is the note restated in the order the person wrote it.
        "sentence": sentence,
        // **The pieces within reach**, by id, piece and distance, capped.
        "near": near,
        // **The rest of the map, counted per kind**, so a big map costs a dozen numbers and not a list.
        "far": far,
        // **The palette's place**: what the anchors and the reach actually hold.
        "kinds": kinds,
        // **The operations that fit what the note points at** (#725, NS-21), ranked by the note's own text: at
        // most `OPERATIONS_CAP` of #722's compact rows, and only for the kinds of the note's Change anchors,
        // because a Like anchor is the model and no agent writes it. `operations_error` names the operation whose
        // row could not be built, which the index refuses too — never a row quietly fewer.
        "operations": ops,
        "operations_error": ops_error,
        // **The note's own picture**, when a snip made it (#710): the file the person's drag wrote.
        "picture_path": note.picture,
        // **The frame before the agent's first write**, from the turn ledger (this module's header says why a
        // claim is where it is taken). `null` when the caller had no ledger — never a guessed picture.
        "before": before,
        // **What the claim said this turn would touch, and what it touched once measured** (#714, NS-19):
        // `writes`, `statements`, `touched` and `undeclared`. `null` for a note whose claim declared nothing,
        // which is the ordinary claim — the agent reads its own promise rather than a guess at one.
        "declaration": note.declaration(),
        // **The area and its margin**, which is the fence an agent's writes are held to.
        "reach_cells": note.site.as_ref().map(|s| { let r = s.reach(); [r.0, r.1, r.2, r.3] }),
        "margin": note.site.as_ref().map_or(notes::DEFAULT_MARGIN, |s| s.margin),
        "camera": note.site.as_ref().map(|s| json!({"x": s.camera.0, "y": s.camera.1, "z": s.camera.2, "yaw": s.camera.3, "pitch": s.camera.4})),
        // **How to get a picture of the area**, which the note asks for with its captures.
        "picture": frame(note, map, reach),
    }))
}

/// **The operation log beside a map**, read tolerantly: the map lives at `<blueprint>/maps/<name>.map.yaml`
/// and the log at `<blueprint>/oplog.jsonl`, so its own path names the log without a project being handed
/// here. A log that does not read costs the brief its authors and nothing else — the reload verdict and
/// `blueprint_read_oplog` name the damaged line, and refusing the whole notes section over it would hide
/// the note itself.
fn log_beside(map_path: &Path) -> Vec<Entry> {
    let Some(log) = map_path.parent().and_then(Path::parent).map(|blueprint| blueprint.join("oplog.jsonl")) else {
        return Vec::new();
    };
    crate::ops::read_entries(&log)
}

/// **One anchor in full**: its subject, its role, and for a piece what the bundle never said — the piece it
/// is, where it stands, how it looks, and the last line of the log that touched it.
fn focused(anchor: &Anchor, map: &Map, library: Option<&blueprint_model::library::Library>, log: &[Entry]) -> Value {
    let subject = match &anchor.subject {
        Subject::Placement(p) => json!({"placement": p}),
        Subject::Cell(x, z) => json!({"cell": [x, z]}),
        Subject::Region { rect } => json!({"region": {"rect": rect}}),
        Subject::StyleArea(path) => json!({"style_area": path}),
        // **A Kit row's anchor** (#732): the piece the note names, which no placement on the map need
        // stand for. The brief says so in the subject's own key; an agent reads the id and works the
        // library, which is what the note gave it.
        Subject::LibraryPiece(id) => json!({"library_piece": id}),
    };
    let role = match anchor.role {
        Role::Change => "change",
        Role::Like => "like",
    };
    let mut out = json!({"subject": subject, "role": role});
    let Some(subject) = out.as_object_mut() else {
        return out;
    };
    let Some(id) = anchor.subject.placement() else {
        // **A cell, a region or a style area names its own ground**, which `subject` already says; it names
        // no piece, so it has no piece's transform or look.
        return out;
    };
    let Some(placed) = map.placements.iter().find(|p| p.id == id) else {
        // **An anchor naming a piece that is not on the map**: the note points at something that has gone.
        // Said here, because an agent that reads a `focus` with no piece would look for one.
        subject.insert("missing".to_owned(), json!(true));
        return out;
    };
    let descriptor = library.and_then(|l| l.get(&placed.descriptor));
    // **The piece, its transform, its look**: the three things a command about a piece is *about*, and the
    // three the bundle left out (10.1145/3640543.3645143).
    subject.insert("piece".to_owned(), json!(placed.descriptor));
    subject.insert("at".to_owned(), json!([placed.at.0, placed.at.1]));
    subject.insert("yaw".to_owned(), json!(placed.yaw));
    if placed.lift != 0.0 || placed.tip != (0, 0) {
        subject.insert("lift".to_owned(), json!(placed.lift));
        if placed.tip != (0, 0) {
            subject.insert("tip".to_owned(), json!([placed.tip.0, placed.tip.1]));
        }
    }
    if let Some(d) = descriptor {
        subject.insert("extent".to_owned(), json!({"footprint": d.extent.footprint, "height": d.extent.height}));
    }
    let mut look: Vec<&str> = descriptor.map(|d| d.look.iter().map(String::as_str).collect()).unwrap_or_default();
    if let Some(patch) = &placed.patch
        && !patch.look.is_empty()
    {
        look = patch.look.iter().map(String::as_str).collect();
    }
    subject.insert("look".to_owned(), json!(look));
    subject.insert("last_author".to_owned(), last_author(log, map, id));
    out
}

/// **Who last touched a piece** (#703): the newest applied line whose footprint names it, with that line's
/// source and the note it was written under. `null` when no line of the log names it — a piece the file had
/// before the log began, which is the person's.
fn last_author(log: &[Entry], map: &Map, id: &str) -> Value {
    let newest = log
        .iter()
        .filter(|e| e.outcome == "applied")
        .filter(|e| crate::ops_notes::footprint(e, map).placements.iter().any(|p| p == id))
        .max_by_key(|e| e.seq);
    match newest {
        Some(e) => json!({
            "source": match e.source {
                crate::ops::Source::Human => "human",
                crate::ops::Source::Agent => "agent",
            },
            "op": e.op,
            "note": e.note,
            "at": e.at,
        }),
        None => Value::Null,
    }
}

/// **The pieces within reach, the rest of the map counted per kind, and the kinds the anchors hold.**
///
/// Distances are in map metres from the nearest point of the note's own ground (a placement's point, a
/// cell's square, a region's rectangle), so a piece standing on the anchor is at zero.
fn around(note: &notes::Note, map: &Map, library: Option<&blueprint_model::library::Library>, reach: Option<[f32; 4]>) -> (Vec<Value>, Value, Vec<String>) {
    let anchors: Vec<(f32, f32, [f32; 4])> = note
        .anchors
        .iter()
        .filter_map(|a| match (&a.subject, a.role) {
            (Subject::Placement(id), _) => map.placements.iter().find(|p| p.id == *id).map(|p| (p.at.0, p.at.1, [p.at.0, p.at.1, p.at.0, p.at.1])),
            (subject, Role::Change) => subject.rect().map(|r| (r[0], r[1], r)),
            _ => None,
        })
        .collect();
    let distance = |at: (f32, f32)| -> f32 {
        anchors
            .iter()
            .map(|(_, _, r)| {
                let dx = if at.0 < r[0] { r[0] - at.0 } else if at.0 > r[2] { at.0 - r[2] } else { 0.0 };
                let dz = if at.1 < r[1] { r[1] - at.1 } else if at.1 > r[3] { at.1 - r[3] } else { 0.0 };
                (dx * dx + dz * dz).sqrt()
            })
            .fold(f32::INFINITY, f32::min)
    };
    let within = |at: (f32, f32)| reach.is_some_and(|r| at.0 >= r[0] && at.0 < r[2] && at.1 >= r[1] && at.1 < r[3]);
    // **What `near` names**: the pieces inside the note's reach, nearest first. A piece the note points at is
    // in `focus`, not here, unless it also stands in the reach.
    let mut inside: Vec<(&blueprint_model::map::Placed, f32)> = map
        .placements
        .iter()
        .filter(|p| within(p.at))
        .map(|p| (p, distance(p.at)))
        .collect();
    inside.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));
    // **The cap is applied before the ids are read**, so a piece the reach cut is still counted in `far`: read
    // from the uncapped list, this set held every piece inside the reach and the counts loop skipped them all
    // (review of #715, item 1).
    let near: Vec<Value> = inside
        .iter()
        .take(NEAR_CAP)
        .map(|(p, d)| json!({"id": p.id, "piece": p.descriptor, "distance": round(*d)}))
        .collect();
    let near_ids: std::collections::HashSet<&str> = inside.iter().take(NEAR_CAP).map(|(p, _)| p.id.as_str()).collect();
    // **How many of the reach `near` could not name**, inside the reach and past the cap.
    let in_reach_after_near = inside.len().saturating_sub(NEAR_CAP) as u64;
    // **Everything else, by kind**: one count per piece, the largest `KINDS_CAP` by name and the rest under
    // `other`. A map of twenty thousand pieces costs a dozen numbers here.
    let mut counts: std::collections::BTreeMap<&str, u64> = std::collections::BTreeMap::new();
    for p in &map.placements {
        if !near_ids.contains(p.id.as_str()) {
            *counts.entry(p.descriptor.as_str()).or_insert(0) += 1;
        }
    }
    let total: u64 = counts.values().sum();
    let mut ranked: Vec<(&str, u64)> = counts.iter().map(|(k, v)| (*k, *v)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    // **The counts are nested under `by_kind`**, so a piece whose descriptor is `other` or `far_total` cannot
    // collide with the two numbers beside the map. A flat map of descriptor ids and counts would make a piece's
    // kind able to shadow the total, which is a bug the first map with a badly named piece would find.
    let mut by_kind = serde_json::Map::new();
    for (kind, n) in ranked.iter().take(KINDS_CAP) {
        by_kind.insert((*kind).to_owned(), json!(n));
    }
    let named: u64 = ranked.iter().take(KINDS_CAP).map(|(_, n)| *n).sum();
    let far = Value::Object(
        [
            ("by_kind".to_owned(), Value::Object(by_kind)),
            ("other".to_owned(), json!(total - named)),
            ("far_total".to_owned(), json!(total)),
            // **The piece of `far_total` that stands inside the note's own reach**, which is the number an agent
            // needs to know it is looking at a quarter and not a room.
            ("in_reach_after_near".to_owned(), json!(in_reach_after_near)),
        ]
        .into_iter()
        .collect(),
    );
    // **The kinds the anchors hold and the reach names**: what replaced the palette. In the anchors' order
    // first (the thing to work, then the model), then the reach's own, so an agent reads what it was asked
    // about before what it merely stands near.
    let mut kinds: Vec<String> = Vec::new();
    for a in &note.anchors {
        if let Some(id) = a.subject.placement()
            && let Some(p) = map.placements.iter().find(|p| p.id == id)
        {
            remember(&mut kinds, &p.descriptor);
        }
    }
    for p in map.placements.iter().filter(|p| within(p.at)) {
        if kinds.len() >= KINDS_CAP {
            break;
        }
        remember(&mut kinds, &p.descriptor);
    }
    kinds.truncate(KINDS_CAP);
    // A kind the library does not know is still a kind the map holds; the palette's replacement is the map's
    // own answer, and `blueprint_list_pieces` is where its measurements are.
    let _ = library;
    (near, far, kinds)
}

/// **The operations that fit the note's Change anchors** (#725, NS-21): each kind's family
/// ([`crate::ops::families`]), its rows in registry order, ranked by the note's own text through
/// [`crate::ops::search`] so "remove this crate" puts `placement_remove` first. A Like anchor names the model,
/// which no agent write may touch, so its kind contributes nothing.
///
/// **The ranking is the note's words and the family is the point**, in that order: a query word that scores
/// nothing leaves an operation out, and a tie keeps the registry's order — so an operation the point does not
/// fit can never be lifted in by a lucky word.
///
/// **`Err` when a row cannot be built**, which is an operation with no `description`. The index refuses the same
/// operation, so a brief that dropped it in silence would be the one place an agent is never told about it: the
/// brief then carries `operations_error` and an empty list rather than quietly fewer rows (#725 review, item 5).
fn operations(note: &notes::Note) -> (Vec<Value>, Option<String>) {
    use blueprint_model::notes::AnchorKind;
    let kinds: Vec<AnchorKind> = note.change_anchors().map(|a| AnchorKind::of(&a.subject)).collect();
    if kinds.is_empty() {
        return (Vec::new(), None);
    }
    // **The family is asked of the one function**, so a `kind` here and a `kind` at the index cannot disagree:
    // `ops::fits_any` is that rule.
    let text = note.text.trim();
    let ranked: Vec<Box<dyn crate::ops::Operation>> = if text.is_empty() {
        crate::ops::registry()
    } else {
        crate::ops::search(text)
    };
    let mut rows = Vec::new();
    for op in ranked.into_iter().filter(|op| crate::ops::fits_any(op.name(), &kinds)).take(OPERATIONS_CAP) {
        match crate::ops_help::row(op.as_ref()) {
            Ok(row) => rows.push(row),
            Err(why) => return (Vec::new(), Some(why)),
        }
    }
    (rows, None)
}

/// **Add `kind` to `kinds` unless it is already there**, which is the order a person reads: the anchors' kinds
/// first, then what stands near them.
fn remember(kinds: &mut Vec<String>, kind: &str) {
    if !kinds.iter().any(|k| k == kind) {
        kinds.push(kind.to_owned());
    }
}

/// **A distance in map metres, to the centimetre**: a brief is for reading, and floating point noise in a
/// distance is a number no one can use.
fn round(metres: f32) -> f32 {
    (metres * 100.0).round() / 100.0
}

/// **The note restated in one sentence**: each anchor with its role, then the reach's own count, how many of it
/// `near` could name, and the rest of the map counted by kind.
fn sentence(note: &notes::Note, map: &Map, focus: &[Value], near: usize, in_reach: usize, far: u64) -> String {
    let anchors: Vec<String> = focus
        .iter()
        .map(|a| {
            let role = a["role"].as_str().unwrap_or("change");
            match a["subject"].as_object() {
                Some(s) if s.get("placement").is_some() => {
                    let id = s["placement"].as_str().unwrap_or_default();
                    match (s.get("piece").and_then(Value::as_str), s.get("at").and_then(Value::as_array)) {
                        (Some(piece), Some(at)) => {
                            let (x, z) = (at.first().and_then(Value::as_f64).unwrap_or(0.0), at.get(1).and_then(Value::as_f64).unwrap_or(0.0));
                            format!("{role} placement {id}, a {piece} at [{x}, {z}]")
                        }
                        _ => format!("{role} placement {id}"),
                    }
                }
                Some(s) if s.get("cell").is_some() => format!("{role} cell {}", s["cell"]),
                Some(s) if s.get("region").is_some() => format!("{role} the ground {}", s["region"]["rect"]),
                Some(s) => format!("{role} style area {}", s["style_area"].as_str().unwrap_or_default()),
                None => role.to_owned(),
            }
        })
        .collect();
    let head = format!("note {} on {}: {}", note.id, map.name, anchors.join("; "));
    if in_reach == 0 && far == 0 {
        return format!("{head}.");
    }
    // **The reach's own count first**, then how many `near` could name, so "24" is never printed as if it were
    // the size of the reach.
    match (in_reach, near) {
        (0, _) => format!("{head}; nothing stands within reach, and {far} elsewhere on the map, listed by kind."),
        (all, named) if all == named => format!("{head}; {all} piece(s) within reach, all named, and {far} elsewhere on the map, listed by kind."),
        (all, named) => format!("{head}; {all} piece(s) within reach, of which {named} named and {} past the cap, and {far} elsewhere on the map, listed by kind.", all - named),
    }
}

/// **How to get a picture of the area**: the same advice the bundle gave, framed on the note's ground when it
/// has any, and on the pieces it names when it does not.
fn frame(note: &notes::Note, map: &Map, reach: Option<[f32; 4]>) -> Value {
    let rect = reach.or_else(|| {
        let points: Vec<[f32; 4]> = note
            .anchors
            .iter()
            .filter_map(|a| match &a.subject {
                Subject::Placement(id) => map.placements.iter().find(|p| p.id == *id).map(|p| [p.at.0, p.at.1, p.at.0, p.at.1]),
                other => other.rect(),
            })
            .collect();
        points.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    });
    match rect {
        Some(rect) => json!({"tool": "blueprint_frame_view", "rect": rect, "then": "blueprint_capture_still"}),
        None => json!({"tool": "blueprint_frame_view", "target": "map", "then": "blueprint_capture_still"}),
    }
}
