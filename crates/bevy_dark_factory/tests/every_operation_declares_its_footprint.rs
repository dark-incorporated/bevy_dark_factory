//! **Every operation declares where its change lands** (UX-06, #737).
//!
//! The undo guard refuses an undo when a newer change *overlaps* the line being taken back, so each
//! operation has to say what it touches: `Operation::footprint`, which has **no default**, so a new
//! operation cannot leave it out and nothing compiles without an answer. That is the same rule
//! `writes` and `shows` follow (#198, #357).
//!
//! The declaration is safety-critical, which is why it is exhaustive here: in Atomix, adapter
//! metadata that was too narrow committed 66 of 200 invariant violations (Mohammadi et al. 2026,
//! 10.48550/arXiv.2602.14849, p8 l259). Aquamarine found that pinning down exactly which operations
//! conflict was too expensive and too false-positive-prone, and compared bounding boxes instead
//! (Myers et al. 2015, 10.1145/2702123.2702543, p6 l224), so a footprint is that box and `Map` is
//! the box that holds everything.
//!
//! # What is proved here
//!
//! 1. **Every registered operation answers**, with the least parameters its own schema requires, on a
//!    map that holds rows a change could touch — so the answer is about the operation's nature.
//! 2. **An operation that writes no file declares nothing**, and one that writes only a narrow file
//!    (notes, plan, a library) does not claim the whole map: over-declaring turns the guard back
//!    into the map-wide rule this issue removes.
//! 3. **`Map` is a decision pinned by name**, and each pinned operation writes the map kind, so a
//!    new whole-map declaration shows up as a diff to a list rather than as an invisible overreach.

use std::collections::BTreeSet;

use serde_json::json;

use bevy::prelude::*;
use bevy_dark_factory::harness;
use bevy_dark_factory::ops::{self, Ctx, Footprint};
use bevy_dark_factory::project::{OpenMap, Project};

use crate::fixtures;

/// **The operations that declare the whole map.** Each one rewrites the map itself, so any change to
/// the map may be overwritten by its undo and no narrower box is truthful: the map's own settings
/// and bounds, a rename (which rewrites the file's header and every reference the rules hold), and a
/// save or an open (which swap the whole map in and out).
///
/// **A name added here is a decision**, and a name that stops declaring `Map` fails this test too, so
/// the list cannot go stale in either direction.
const PINNED_MAP: &[&str] = &[
    "map_set_settings",
    "map_rename",
    "map_save",
];

/// **Each operation is asked with the parameters its own schema requires**, copied from
/// `an_operation_says_where_its_change_is_seen.rs` so the two walks ask the same question the same
/// way: an empty call would be refused, and a refusal is not a footprint.
fn least_params(schema: &serde_json::Value) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    let required = schema.get("required").and_then(|r| r.as_array()).cloned().unwrap_or_default();
    let properties = schema.get("properties").and_then(|p| p.as_object()).cloned().unwrap_or_default();
    for key in required.iter().filter_map(|k| k.as_str()) {
        let spec = properties.get(key).cloned().unwrap_or(serde_json::Value::Null);
        let kind = spec.get("type").and_then(|t| t.as_str()).unwrap_or("string");
        let value = match kind {
            "number" => json!(spec.get("minimum").and_then(|m| m.as_f64()).unwrap_or(1.0)),
            "integer" => json!(spec.get("minimum").and_then(|m| m.as_u64()).unwrap_or(1)),
            "boolean" => json!(false),
            "array" => {
                let count = spec.get("minItems").and_then(|m| m.as_u64()).unwrap_or(1).max(1);
                let item = spec.get("items").cloned().unwrap_or(serde_json::Value::Null);
                let one = match item.get("type").and_then(|t| t.as_str()).unwrap_or("number") {
                    "string" => json!("x"),
                    _ => json!(1),
                };
                serde_json::Value::Array(vec![one; count as usize])
            }
            "object" => json!({}),
            _ => match spec.get("enum").and_then(|e| e.as_array()).and_then(|e| e.first()) {
                Some(v) => v.clone(),
                None => json!("x"),
            },
        };
        out.insert(key.to_owned(), value);
    }
    serde_json::Value::Object(out)
}

/// **A map with rows, a layer and a note**: something for a footprint to name.
fn context(name: &str) -> (Project, OpenMap) {
    let root = fixtures::Fixture::new(name)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (2.5, 2.5))
        .place("site/wall", (5.5, 5.5))
        .build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    (app.world().resource::<Project>().clone(), app.world().resource::<OpenMap>().clone())
}

#[test]
fn every_operation_declares_its_footprint() {
    let (project, open_map) = context(&format!("footprint_registry_{}", std::process::id()));
    let ctx = Ctx { project: Some(project), open: Some(open_map.clone()), session: "test".to_owned(), ..Ctx::default() };
    let line = |op: &str| ops::Entry {
        version: ops::OPLOG_VERSION,
        seq: 0,
        operation_id: "declared".to_owned(),
        at: "2026-01-01T00:00:00Z".to_owned(),
        source: ops::Source::Human,
        session: "test".to_owned(),
        op: op.to_owned(),
        params: serde_json::Value::Null,
        outcome: "applied".to_owned(),
        refusal: None,
        result: None,
        rng_seed: None,
        rules_hash: None,
        undoes: None,
        undo_route: None,
        inverse: None,
        after: None,
        note: None,
    };

    let registry = ops::registry();
    assert!(registry.len() >= 80, "the registry is the whole surface, and it answered {} operations", registry.len());

    let mut map_declared: BTreeSet<&str> = BTreeSet::new();
    let mut checked = 0usize;
    for op in &registry {
        // **The least parameters its own schema requires**, so the answer is about the operation and
        // not about an empty call that would be refused for want of an id.
        let params = least_params(&op.schema());
        // **A line of the operation's own shape**: the parameters its schema requires, and, where a
        // whole-map writer records it, the open map's name in `after` — so the answer is a footprint
        // rather than an absence.
        let mut logged = line(op.name());
        logged.params = params.clone();
        logged.after = Some(json!({"map": open_map.map.name}));
        let declared: Footprint = op.footprint(&logged, &open_map.map);
        checked += 1;
        let _ = &ctx;

        if declared.is_map() {
            map_declared.insert(op.name());
        }
        // **An operation that writes no file changes no data**, so it declares nothing: a view verb, a
        // plan, an arm, a walk. Declaring a row or the map there would refuse unrelated undos.
        if op.writes().is_empty() {
            assert!(
                declared.is_nothing(),
                "`{}` writes no file and declares {declared:?}: an operation that changes no project \
                 data must declare an empty footprint, or it refuses undos it never touched",
                op.name()
            );
        }
    }
    assert!(checked >= 80, "every registered operation was asked, and {checked} were");

    let pinned: BTreeSet<&str> = PINNED_MAP.iter().copied().collect();
    let registered: BTreeSet<&str> = registry.iter().map(|op| op.name()).collect();
    let unexpected: Vec<&&str> = map_declared.difference(&pinned).collect();
    let stale: Vec<&&str> = pinned.intersection(&registered).filter(|id| !map_declared.contains(*id)).collect();
    assert!(
        unexpected.is_empty(),
        "these operations declare the whole map and are not in `PINNED_MAP`: {unexpected:?}. A whole-map \
         footprint is a decision: add the name to the list with the reason, or declare the rows, cells \
         or file the change actually lands in."
    );
    assert!(stale.is_empty(), "these operations are in `PINNED_MAP` and no longer declare the map: {stale:?}");

    // **`Map` is only truthful for an operation that writes the map itself.** A note, a plan or a
    // library change that claimed the whole map would be the old map-wide guard with a new name.
    for op in &registry {
        if map_declared.contains(op.name()) {
            assert!(
                op.writes().contains(&"map"),
                "`{}` declares the whole map and writes {:?}, none of which is the map itself",
                op.name(),
                op.writes()
            );
        }
    }
}
