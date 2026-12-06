//! **Three things the migration of the dialogs, reports and overlays to views once changed, and no picture test pinned** (HC-36, #803): measured on `main` before it.
//!
//! A view's mount (`ViewRoot`) is a column that fills its host, so a node that was a small child of a row, or a neighbour in a band, became a wide box when it was
//! mounted as one. The director's pixel check found three, and each is held here as a number a later row cannot undo:
//!
//! 1. **The "?" beside a panel's heading is a small icon button**, not a box the width of the panel: on `main` it is the size of its icon plus the skin's padding, and the
//!    heading (`INSPECTOR`) stays on one line beside it.
//! 2. **The decision model's light stands after the agent's light in the status band**, a gap apart: its left edge is right of the Agent half's right edge.
//! 3. **The Game workspace's Build button is as wide as its word and its padding**, at the left of its row, and not a bar across the panel.

use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_dark_factory::build_view::BuildButton;
use bevy_dark_factory::chrome::AgentBandHalf;
use bevy_dark_factory::decision_model::DecisionLedChip;
use bevy_dark_factory::harness;
use bevy_dark_factory::help::{PanelHeading, PanelHelp};
use bevy_dark_factory::tiles::Mode;

/// How many updates a headless editor is given to lay itself out.
const SETTLE_UPDATES: usize = 12;

/// `main`'s "?" beside a heading, in logical px as the headless editor lays it out: gooey's `icon_button` as a child of the heading's row is its icon plus the skin's padding,
/// 30.8 wide and 24.2 tall (the director's pixel check read about 36 by 26 on the 2.4 scale of a capture), and how far a layout may differ from it. The wide box the first
/// view version drew was about 93 px.
const HELP_WIDTH_PX: f32 = 30.8;
const HELP_HEIGHT_PX: f32 = 24.2;
const HELP_SLACK_PX: f32 = 1.5;

/// Layout rounds to whole device pixels; two measurements of one number may differ by this, in logical px.
const ROUND_PX: f32 = 1.0;

/// A headless editor opened on `mode`, settled.
fn editor(tag: &str, mode: Mode) -> App {
    let root = fixtures::Fixture::new(&format!("dialog_chrome_{tag}_{}", std::process::id())).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let mut app = harness::build_headless_at(&root, "m", None, mode).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_UPDATES {
        app.update();
    }
    app
}

/// The size of `entity` in logical px, as laid out.
fn size_of(app: &App, entity: Entity) -> Vec2 {
    let node = app.world().get::<ComputedNode>(entity).expect("a laid-out node");
    node.size() * node.inverse_scale_factor()
}

/// The left and right edges of `entity` in logical px.
fn edges_of(app: &App, entity: Entity) -> (f32, f32) {
    let node = app.world().get::<ComputedNode>(entity).expect("a laid-out node");
    let at = app.world().get::<UiGlobalTransform>(entity).expect("a placed node").translation;
    let half = node.size().x / 2.0;
    ((at.x - half) * node.inverse_scale_factor(), (at.x + half) * node.inverse_scale_factor())
}

/// The one entity carrying `M`.
fn the<M: Component>(app: &mut App) -> Entity {
    let mut found = app.world_mut().query_filtered::<Entity, With<M>>();
    found.iter(app.world()).next().unwrap_or_else(|| panic!("an entity carrying {} is on screen", std::any::type_name::<M>()))
}

#[test]
fn a_panels_help_button_is_a_small_icon_beside_a_heading_that_stays_on_one_line() {
    let mut app = editor("help", Mode::Map);
    let helps: Vec<Entity> = {
        let mut found = app.world_mut().query_filtered::<Entity, With<PanelHelp>>();
        found.iter(app.world()).collect()
    };
    assert!(!helps.is_empty(), "a panel of the Map workspace carries a \"?\"");
    for help in helps {
        let size = size_of(&app, help);
        assert!((size.x - HELP_WIDTH_PX).abs() <= HELP_SLACK_PX && (size.y - HELP_HEIGHT_PX).abs() <= HELP_SLACK_PX, "the \"?\" is {size} logical px, and on main it is {HELP_WIDTH_PX} by {HELP_HEIGHT_PX} px, not a box the width of the panel");
        // The heading beside it is one line: its row is no taller than the button or the heading's own line.
        let row = app.world().get::<ChildOf>(help).map(ChildOf::parent).expect("the \"?\" is in a row");
        assert!(app.world().get::<PanelHeading>(row).is_some(), "the \"?\" stands in its heading's row");
        let row_height = size_of(&app, row).y;
        let kids: Vec<Entity> = app.world().get::<Children>(row).map(|kids| kids.iter().collect()).unwrap_or_default();
        let tallest = kids.iter().map(|kid| size_of(&app, *kid).y).fold(0.0_f32, f32::max);
        assert!(row_height <= tallest + ROUND_PX * 2.0, "the heading row is {row_height} logical px tall and its tallest child {tallest}: the heading wrapped onto a second line");
    }
}

#[test]
fn the_decision_models_light_stands_a_gap_right_of_the_agents_in_the_band() {
    let mut app = editor("band", Mode::Map);
    let agent = the::<AgentBandHalf>(&mut app);
    let chip = the::<DecisionLedChip>(&mut app);
    let (_, agent_right) = edges_of(&app, agent);
    let (chip_left, _) = edges_of(&app, chip);
    assert!(chip_left >= agent_right, "the decision model's light starts at {chip_left} and the Agent light ends at {agent_right}: they overlap, and on main they stand a gap apart");
}

#[test]
fn the_build_button_is_as_wide_as_its_word_and_its_padding() {
    let mut app = editor("build", Mode::Game);
    let button = the::<BuildButton>(&mut app);
    let node = *app.world().get::<ComputedNode>(button).expect("a laid-out button");
    let width = node.size().x;
    let text = app
        .world()
        .get::<Children>(button)
        .and_then(|kids| kids.iter().find_map(|kid| app.world().get::<ComputedNode>(kid).filter(|text| text.size().x > 0.0).map(|text| text.size().x)))
        .expect("the button holds its word");
    let padding = node.padding().min_inset.x + node.padding().max_inset.x + node.border().min_inset.x + node.border().max_inset.x;
    let slack = ROUND_PX / node.inverse_scale_factor();
    assert!(width <= text + padding + slack, "the Build button is {width} px wide and its word {text} px with {padding} px of padding: it is a bar, and on main it is a small button at its own width");
    let (left, _) = edges_of(&app, button);
    let row = app.world().get::<ChildOf>(button).map(ChildOf::parent).expect("the button is in its row");
    let (row_left, _) = edges_of(&app, row);
    assert!((left - row_left).abs() <= ROUND_PX, "the Build button is at the left of its row: {left} against {row_left}");
}
