//! **The Kit workspace's host widgets** (`docs/design/hot-chrome.md` C4, HC-32, #799).
//!
//! The piece menu, the palette's menu, the library browser, the Compose panel, the semantic panel and the labeller's lines are views (`src/views/`).
//! What a view cannot say is here, each as small as it can be:
//!
//! - **`OpenedFor`** is what a context menu was opened for, kept on the menu's panel, because gooey takes its own `ContextTarget` off the panel when an
//!   item's press closes the menu, and a view's verb runs after that press (a verb is a queued command, and the close is an observer of the press).
//! - **`kit_menu_item`** is a gooey `menu_item` that shows the chord of a command of the editor's own table. gooey builds the row once, from the
//!   constructor, and its `MenuItem` keeps its shortcut private, so the chord is given at the build: the view names the command (`chord`), and the chord is
//!   the command's own, as it is in every other menu.
//! - **`kit_selected`** is a mark that lights a row (`bevy::ui::Selected`) while the value it is bound to is true: a row's selection is a component a view cannot set, and the
//!   row that is the one chosen is lit as the editor's lists light it.
//! - **`kit_floats`** makes a node a floating one (`bevy_gooey::placed`): a text over the world that a system puts where the camera projects a point, and that never takes the
//!   pointer. A view says words and classes; where a label stands on the screen is the system's.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ContextTarget, ViewRegistry, menu_item};
use serde::Deserialize;

use super::HostReason;
use crate::commands;
use crate::keys::Action;
use crate::words::{Word, Words};

/// Why this file's widgets are written in Rust (C4): a menu row's shortcut is given when its row is built, and a view carries no key binding.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **The commands a menu item of the Kit's menus shows the chord of**, by name.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ChordOf {
    TurnLeft,
    TurnRight,
    TipX,
    TipZ,
    LiftUp,
    LiftDown,
    MoveMode,
}

impl ChordOf {
    fn action(self) -> Action {
        match self {
            ChordOf::TurnLeft => Action::TurnPieceLeft,
            ChordOf::TurnRight => Action::TurnPieceRight,
            ChordOf::TipX => Action::TipX,
            ChordOf::TipZ => Action::TipZ,
            ChordOf::LiftUp => Action::LiftUp,
            ChordOf::LiftDown => Action::LiftDown,
            ChordOf::MoveMode => Action::MoveMode,
        }
    }
}

/// The props of `kit_menu_item`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChordProps {
    chord: ChordOf,
}

/// **A row that is lit while its value is true**: the mark `kit_selected`, bound to a bool.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_insert = light_the_row)]
pub struct SelectedWhen(pub bool);

fn light_the_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let on = world.get::<SelectedWhen>(entity).is_some_and(|selected| selected.0);
    let mut commands = world.commands();
    if on {
        commands.entity(entity).insert(bevy::ui::Selected);
    } else {
        commands.entity(entity).remove::<bevy::ui::Selected>();
    }
}

/// **A text that floats over the world**: the mark `kit_floats`. gooey's `placed` is absolute with no side stated and `Pickable::IGNORE`, so it never steals the wheel
/// (`view::drive` gives scroll to whatever is under the cursor by testing `Hovered`, and a pickable node floating over the stage would silently kill zoom).
#[derive(Component, Default)]
#[component(on_add = float)]
pub struct Afloat;

fn float(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::placed(UiRect::all(Val::Auto)));
}

/// The glyph an armed group's name ends with, a word of the COMPOSE panel's (`src/words/compose.yaml`): the same `*` the stage's labels carry for "this is the one a stamp places".
pub const ARMED_MARK: Word = Word("compose.armed_mark");

/// **A group's armed mark**: `ArmedStar(true)` puts a span of the name's own text after its words, in the accent, and `ArmedStar(false)` takes it away. The name fills the
/// row, so a mark spawned as a sibling after it would stand at the row's far right; a span stands right after the last word. (The span is spawned through `typed`, which gives
/// it a `TypeRole` and a `TextFont`: the two components `chrome::resize_the_labels` queries, so it is rewritten with the name when the text size changes.) The data mark
/// `kit_armed_star`.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_insert = mark_the_armed_name)]
pub struct ArmedStar(pub bool);

fn mark_the_armed_name(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let armed = world.get::<ArmedStar>(entity).is_some_and(|star| star.0);
    let star = world.get_resource::<Words>().map(|words| words.text(ARMED_MARK).to_owned());
    world.commands().entity(entity).queue(move |mut name: EntityWorldMut| {
        let id = name.id();
        name.world_scope(|world| {
            let spans: Vec<Entity> = world.get::<Children>(id).map(|kids| kids.iter().filter(|kid| world.get::<TextSpan>(*kid).is_some()).collect()).unwrap_or_default();
            for span in spans {
                world.entity_mut(span).despawn();
            }
            if armed && let Some(star) = star {
                world.entity_mut(id).with_child((TextSpan::new(star), TextColor(crate::chrome::ink().accent), crate::chrome::typed(crate::chrome::text::BODY)));
            }
        });
    });
}

/// **Register this file's widgets and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.text_widget("kit_menu_item", |e, p: &ChordProps, ctx| {
        e.insert(menu_item(ctx.text()).with_shortcut(commands::command(p.chord.action()).shortcut));
    });
    r.mark::<Afloat>("kit_floats").data_mark::<SelectedWhen>("kit_selected").data_mark::<ArmedStar>("kit_armed_star");
}

/// **The library browser's grid of cards** (HC-32, #799): gooey's `card_grid`, which takes the cards as Rust values (a picture handle each) and so is
/// not in the registry. The panel's view says where it stands (the row marked `library_grid`); `library_browser::draw_the_cards` puts it there, and
/// again when the library, the search or the tags moved, because gooey spawns a grid's cards once.
pub fn card_grid(cards: Vec<bevy_gooey::Card>) -> impl Bundle {
    bevy_gooey::card_grid(cards)
}

/// **What a context menu was opened for**, on the menu's panel: the thing a person right-clicked (or pressed Shift+F10 on), kept until the menu is opened for
/// another. gooey's [`ContextTarget`] says the same while the menu is open and goes when an item's press closes it, and the verb a view's `on_press` names runs after
/// that press, so a verb reads this instead.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenedFor(pub Entity);

impl OpenedFor {
    /// The thing the context menu holding `entity` (a menu item, say) was last opened for: the `OpenedFor` of its nearest ancestor that has one.
    pub fn of(entity: Entity, parents: &Query<&ChildOf>, opened: &Query<&OpenedFor>) -> Option<Entity> {
        parents.iter_ancestors(entity).find_map(|up| opened.get(up).ok()).map(|opened| opened.0)
    }
}

/// **Keep what a menu was opened for, the frame it is opened.**
fn remember_what_a_menu_was_opened_for(added: On<Add<ContextTarget>>, targets: Query<&ContextTarget>, mut commands: Commands) {
    if let Ok(target) = targets.get(added.entity) {
        commands.entity(added.entity).try_insert(OpenedFor(target.0));
    }
}

/// **Add the observer that keeps [`OpenedFor`], once**, whichever menu's plugin asks first.
pub fn ensure_opened_for(app: &mut App) {
    if !app.is_plugin_added::<OpenedForPlugin>() {
        app.add_plugins(OpenedForPlugin);
    }
}

/// The plugin of [`ensure_opened_for`].
struct OpenedForPlugin;

impl Plugin for OpenedForPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(remember_what_a_menu_was_opened_for);
    }
}
