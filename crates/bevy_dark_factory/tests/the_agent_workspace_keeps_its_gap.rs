//! **The Agent workspace keeps the gap between its title and its first section** (HC-25, #792).
//!
//! When the workspace became views, the `NIGHT SHIFT` title lost the margin under it: the class rule `.agent-view-title` writes a margin, and
//! `Spacing` is written only on a node with a layout `Role`, which a bare text does not have. The whole body (the `AGENT` label and every row
//! under it) stood 12 physical px higher than in the pictures taken before the series (`09_compact_ws_agent`, `19_classic_ws_agent`).
//!
//! Measured at the baseline's size, 2176 x 1428 physical px at the interface scale the stills were taken at (2.4): the hand-built panel
//! (commit `f07a676b`) stood the `AGENT` label 24 px under the title's box, which is the panel's row gap (5 px logical, 12 px physical)
//! and the title's bottom margin (one `STEP_ROW`, another 12 px). The two stills put the label's top edge 12 px lower at the baseline than at
//! the broken tip, whose distance was the row gap alone (12 px).

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform, UiScale};

use bevy_dark_factory::agent_view::AgentRoot;
use bevy_dark_factory::command_run::Chords;
use bevy_dark_factory::commands;
use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Live;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;
use crate::settle_support;

/// The stills' width, physical px.
const STILL_WIDTH_PX: u32 = 2176;
/// The stills' height, physical px.
const STILL_HEIGHT_PX: u32 = 1428;
/// The interface scale the stills were taken at (the 1.2 harness scale at a display factor of 2.0).
const STILL_UI_SCALE: f32 = 2.4;
/// **The baseline's distance** from the bottom of the `NIGHT SHIFT` box to the top of the `AGENT` label, physical px: the panel's row gap (12)
/// plus the title's bottom margin (12), read from the two stills (the tip's was 12, and the label stands 12 lower at the baseline).
const BASELINE_GAP_PX: f32 = 24.0;
/// How far a measured edge may stand from the baseline's, physical px: a whole-pixel layout round on either edge.
const SLACK_PX: f32 = 1.0;

/// The words of the title and of the first section's label.
const TITLE: &str = "NIGHT SHIFT";
const SECTION: &str = "AGENT";

/// The text of the panel whose words are `words`: its box's top and bottom edges, physical px.
fn edges_of(app: &mut App, words: &str) -> (f32, f32) {
    let world = app.world_mut();
    let root = world.query_filtered::<Entity, With<AgentRoot>>().iter(world).next().unwrap_or_else(|| panic!("the Agent panel is not drawn"));
    let mut found = vec![root];
    let mut next = 0;
    while next < found.len() {
        if let Some(children) = world.get::<Children>(found[next]) {
            found.extend(children.iter());
        }
        next += 1;
    }
    let matches: Vec<(f32, f32)> = found
        .into_iter()
        .filter(|e| world.get::<Text>(*e).is_some_and(|t| t.0 == words))
        .filter_map(|e| {
            let size = world.get::<ComputedNode>(e)?.size();
            let at = world.get::<UiGlobalTransform>(e)?.translation;
            (size.y > 0.0).then_some((at.y - size.y / 2.0, at.y + size.y / 2.0))
        })
        .collect();
    assert_eq!(matches.len(), 1, "the Agent panel draws `{words}` once, found {matches:?}");
    matches[0]
}

#[test]
fn the_agent_workspace_keeps_the_gap_the_baseline_drew_between_its_title_and_its_first_section() {
    let root = fixtures::Fixture::new(&format!("agent_gap_{}", std::process::id())).build("m");
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    harness::resize_surface(&mut app, STILL_WIDTH_PX, STILL_HEIGHT_PX).unwrap_or_else(|e| panic!("{e}"));
    app.world_mut().resource_mut::<UiScale>().0 = STILL_UI_SCALE;
    settle_support::settle(&mut app);
    let command = commands::by_id("workspace.agent").unwrap_or_else(|| panic!("`workspace.agent` is not a command"));
    let live = *app.world().resource::<Live>();
    app.world_mut().resource_mut::<Chords>().queue(&command, live);
    settle_support::settle(&mut app);
    assert_eq!(app.world().resource::<Workspace>(), &Workspace::Agent, "the Agent workspace did not open");

    let (_, title_bottom) = edges_of(&mut app, TITLE);
    let (section_top, _) = edges_of(&mut app, SECTION);
    let gap = section_top - title_bottom;
    assert!(
        (gap - BASELINE_GAP_PX).abs() <= SLACK_PX,
        "the `{SECTION}` label stands {gap} px under the `{TITLE}` title; the baseline's was {BASELINE_GAP_PX} px"
    );
}
