//! **Every piece on the map is either named in `near` or counted in `far`** (#715 review, item 1).
//!
//! The brief's first cut built `near_ids` from the *uncapped* list of pieces inside the note's reach, then
//! capped `near`, and skipped every id in `near_ids` when counting `far`. So a reach holding 2,000 pieces
//! answered "24 piece(s) within reach and 0 elsewhere" and the other 1,976 were in neither list: an agent
//! reading `far_total` as "the rest of the map" was told the map was empty.
//!
//! What the brief must say instead: `near` is the nearest [`NEAR_CAP`], `far` counts every piece the map holds
//! that `near` did not name — inside the reach or outside it — and the sentence says how many of the reach were
//! cut.
//!
//! DOIs this test stands on:
//! - 10.1145/3613904.3642579 (De La Torre et al. 2024), p6 l343: the model is conditioned on a filtered slice
//!   of the scene; a slice that drops a piece without counting it is not a summary but a loss.

use bevy::prelude::*;
use blueprint_model::map::Placed;
use bevy_dark_factory::harness;
use bevy_dark_factory::note_brief::{BRIEF_BYTES, NEAR_CAP};
use bevy_dark_factory::project::OpenMap;

use crate::fixtures;

/// **How many pieces stand inside the note's reach**: far more than [`NEAR_CAP`], so the cap is the only reason
/// any of them is left out. Laid out [`COLUMNS`] wide, so the whole grid fits the anchor's rectangle.
const IN_REACH: usize = 2_000;

/// **The grid's columns**: `IN_REACH / COLUMNS` rows beside them. 40 x 50 at [`PITCH`] spans 30.25 m by 37.75 m,
/// which stands inside the 40 m rectangle.
const COLUMNS: usize = 40;

/// **The grid's pitch**, metres: wide enough that all 50 rows fit the rectangle, narrow enough that no two pieces
/// share a place.
const PITCH: f32 = 0.75;

/// **How many stand outside it**, so `far` has two sources to count.
const OUTSIDE: usize = 300;

#[test]
fn every_piece_is_named_in_near_or_counted_in_far() {
    let root = fixtures::Fixture::new(&format!("brief_reach_{}", std::process::id())).descriptor("site/crate", "alpha").side(80.0).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    let mut open = app.world().resource::<OpenMap>().clone();
    open.map.placements.clear();
    // **A region anchor over the whole south half**, so `reach_rect` is that rectangle plus its margin; every
    // piece below stands inside it.
    let rect = [0.0, 0.0, 40.0, 40.0];
    // **Every piece inside the 40 m rectangle**: [`COLUMNS`] wide and `IN_REACH / COLUMNS` deep at [`PITCH`] spans
    // 30.25 m by 37.75 m, so the whole grid stands inside it.
    for n in 0..IN_REACH {
        open.map.placements.push(Placed {
            id: format!("in@{n}"),
            descriptor: "site/crate".to_owned(),
            at: ((n % COLUMNS) as f32 * PITCH + 1.0, (n / COLUMNS) as f32 * PITCH + 1.0),
            ..Placed::default()
        });
    }
    for n in 0..OUTSIDE {
        open.map.placements.push(Placed {
            id: format!("out@{n}"),
            descriptor: "site/crate".to_owned(),
            at: ((n % 20) as f32 * 1.5 + 1.0, (n / 20) as f32 * 1.5 + 60.0),
            ..Placed::default()
        });
    }

    let mut notes = blueprint_model::notes::Notes::default();
    notes
        .add_on(
            &open.map,
            vec![blueprint_model::notes::Anchor {
                subject: blueprint_model::notes::Subject::Region { rect },
                role: blueprint_model::notes::Role::Change,
            }],
            (0.0, 0.0, 0.0, 0.0, 0.0),
            "tidy this half of the yard",
        )
        .unwrap_or_else(|e| panic!("{e}"));

    let brief = bevy_dark_factory::ops_notes::brief(&open, &notes, "n1", None, None).expect("the note has a brief");
    let near = brief["near"].as_array().unwrap_or_else(|| panic!("{brief}"));
    let far = &brief["far"];
    assert_eq!(near.len(), NEAR_CAP, "near names the nearest {NEAR_CAP} and no more: {brief}");
    let far_total = far["far_total"].as_u64().unwrap_or(0);
    assert_eq!(
        far_total + near.len() as u64,
        (IN_REACH + OUTSIDE) as u64,
        "every piece is either named in near or counted in far: {brief}"
    );
    // **Every piece the reach cut is counted**, not dropped, and the count is the reach's: the 120 columns of
    // 1.5 m span 36 m of a 40 m rectangle, so all [`IN_REACH`] stand inside it. (The note's margin widens the
    // reach by one cell, which is why the count is taken from the brief's own `in_reach_after_near` rather than
    // assumed to be the fixture's number.)
    let dropped = far["in_reach_after_near"].as_u64().unwrap_or_else(|| panic!("{brief}"));
    assert_eq!(dropped, IN_REACH as u64 - NEAR_CAP as u64, "far says how many pieces inside the reach near could not name: {brief}");
    // **The sentence says so too**, rather than calling the reach "24 pieces".
    let sentence = brief["sentence"].as_str().unwrap_or_else(|| panic!("{brief}"));
    assert!(
        sentence.contains(&format!("{IN_REACH}")) && sentence.contains(&format!("{dropped}")) && sentence.contains(&format!("{NEAR_CAP}")),
        "the sentence names the reach's own count and how many were cut: {sentence}"
    );
    assert!(brief.to_string().len() <= BRIEF_BYTES, "and the whole brief is still bounded: {}", brief.to_string().len());
}

/// **A piece inside the reach is in `near` even when the map's other pieces are many**, which is the order the
/// cap is applied in: nearest first, and the nearest are the reach's.
#[test]
fn near_names_the_reach_before_the_rest() {
    let root = fixtures::Fixture::new(&format!("brief_order_{}", std::process::id())).descriptor("site/crate", "alpha").side(80.0).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..4 {
        app.update();
    }
    let mut open = app.world().resource::<OpenMap>().clone();
    open.map.placements.clear();
    open.map.placements.push(Placed { id: "on-the-ground".to_owned(), descriptor: "site/crate".to_owned(), at: (2.0, 2.0), ..Placed::default() });
    for n in 0..500 {
        open.map.placements.push(Placed {
            id: format!("out@{n}"),
            descriptor: "site/crate".to_owned(),
            at: ((n % 20) as f32 * 1.5, (n / 20) as f32 * 1.5 + 60.0),
            ..Placed::default()
        });
    }
    let mut notes = blueprint_model::notes::Notes::default();
    notes
        .add_on(
            &open.map,
            vec![blueprint_model::notes::Anchor {
                subject: blueprint_model::notes::Subject::Region { rect: [0.0, 0.0, 6.0, 6.0] },
                role: blueprint_model::notes::Role::Change,
            }],
            (0.0, 0.0, 0.0, 0.0, 0.0),
            "tidy this",
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let brief = bevy_dark_factory::ops_notes::brief(&open, &notes, "n1", None, None).expect("the note has a brief");
    let near = brief["near"].as_array().unwrap_or_else(|| panic!("{brief}"));
    assert_eq!(near.len(), 1, "one piece stands in the reach: {brief}");
    assert_eq!(near[0]["id"], "on-the-ground", "and it is the one named: {brief}");
    assert_eq!(brief["far"]["far_total"], serde_json::json!(500), "the 500 outside are counted: {brief}");
    assert_eq!(brief["far"]["in_reach_after_near"], serde_json::json!(0), "none of the reach was cut: {brief}");
}
