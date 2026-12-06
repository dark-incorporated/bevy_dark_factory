//! **An empty map says what to do next** (UI-81, #255).
//!
//! A new map is a black rectangle with a grid in it, and the only thing on screen that says what to do
//! with it is the PLACE list in the other dock, which a person who has not found it yet is not looking
//! at. `docs/ui/vision.md` §4 asks that an empty state "says what to do next and offers the action":
//! one sentence and one primary button, over the viewport, there while the map has no placements and
//! gone the frame it has one.
//!
//! **The sentence and the button are `bevy_gooey`'s** (`label`, `button`): nothing here draws a widget.
//! The button is a command like any other. It queues the chord of `view.focus_filter` ("Filter the
//! list"), the same press `Cmd+F` is, so the library's filter box takes the keyboard and the person can
//! type what they are looking for. That is the whole of "open the library": the PLACE list is always
//! on screen, and what a newcomer lacks is the place to start typing.
//!
//! **Present only while it is wanted, not hidden.** The interface's tests count `Role::ButtonText` over
//! the whole world to say what a dialog's answers are (`a_question_is_asked_in_a_gooey_dialog`), and a
//! button that is merely `Display::None` is still counted: the first version of this prompt kept one and
//! the full workspace gate refused it. So the prompt is spawned when the map is empty and no question is
//! open (a modal covers the viewport, and a second button behind it is noise), and despawned the frame
//! either stops being true.
//!
//! The overlay is a child of the frame's viewport, so it follows the world's hole when a dock is
//! dragged, and it is `Pickable::IGNORE` itself so a click that misses the button reaches the map.
//!
//! **It belongs to the map's viewport, so it stands only on a workspace that shows the map** (#700):
//! Map, World, Kit and Animation ([`crate::workspace::Workspace::shows_the_map`]). Files and Design draw
//! a page of their own in the middle and the others give their panel the centre, and on each of them a
//! prompt about the map was drawn over the page and caught the pointer: a wheel turned over the middle
//! of the Files editor landed on **Open library** and scrolled nothing (found by #540's capture). On
//! those workspaces the prompt is not hidden but gone, by the rule above.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewCall, ViewRoot};

use crate::chrome::{Frame, FrameSystems};
use crate::confirm::Confirm;
use crate::project::{OpenMap, Project};
use crate::screen::Screen;
use crate::words::Word;
use crate::workspace::Workspace;

/// What the prompt says: the text of `empty_state.sentence`, kept here for the tests that pin it. One sentence, no full stop, as the writing style has every label.
pub const SENTENCE: &str = "Place a piece from the library";

/// The primary action's label: the text of `empty_state.action`, kept here for the tests that pin it.
pub const ACTION: &str = "Open library";

/// The overlay: the sentence and the action, centred over the viewport.
///
/// It stands over a map with no placements whose library has pieces to place. A library with none gets no overlay: the PLACE
/// list offers **Add meshes…** there, and the map is left clear (`wanted_prompt`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyMapPrompt {
    /// The library has pieces; the map has no placements.
    NoPlacements,
}

/// The prompt's button.
#[derive(Component, Default)]
pub struct OpenLibraryButton;

/// The stack holds the sentence and the button, and takes no pointer, so a click that misses the button reaches the map.
#[derive(Component, Default)]
#[component(on_add = stand_out_of_the_pointer)]
struct PickThrough;

/// Inserted after the widget's own components, so the stack keeps it.
fn stand_out_of_the_pointer(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy::picking::Pickable::IGNORE);
}

/// The view this prompt mounts (`src/views/empty_state.yaml`), and the words it reads (`src/words/empty_state.yaml`).
const VIEW: &str = "empty_state";
const REQUIRED_WORDS: &[Word] = &[Word("empty_state.sentence"), Word("empty_state.action")];

pub struct EmptyStatePlugin;

impl Plugin for EmptyStatePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::command_run::CommandRunPlugin>() {
            app.add_plugins(crate::command_run::CommandRunPlugin);
        }
        ensure_the_view(app);
        app.add_systems(
            Update,
            (keep_the_prompt_while_the_map_is_empty.after(FrameSystems), read_as_a_control)
                .chain()
                .run_if(in_state(Screen::Editor)),
        );
    }
}

/// **Add [`EmptyStateViewPlugin`] once**, from whichever plugin comes first.
pub fn ensure_the_view(app: &mut App) {
    if !app.is_plugin_added::<EmptyStateViewPlugin>() {
        app.add_plugins(EmptyStateViewPlugin);
    }
}

/// The registration of the prompt's view: its marks, its verb and its words.
pub struct EmptyStateViewPlugin;

impl Plugin for EmptyStateViewPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_host::ViewHostAppExt as _;
        use crate::words::WordsAppExt as _;
        app.view_mark::<PickThrough>("empty_state_stack").view_mark::<OpenLibraryButton>("empty_state_action");
        app.add_view_verb("empty_state_open_library", open_the_library);
        app.require_words(REQUIRED_WORDS);
    }
}

/// **What the prompt is, from what is true now**: `None` unless the workspace shows the map, the map is empty, the library has
/// pieces to place, no question is open and no agent has been invoked. An agent that is working the map is the answer to "what
/// do I do next", and a sentence that sends a person to the library while one is placing things (or has built a forest, which
/// are not placements) is in the way (`feedback-1794146746836`: *"This should go away if I invoke an agent"*).
///
/// **A library with no pieces gets no prompt over the map** (`feedback-1794147258746`, `feedback-1794230462401`: *"We do not
/// want the 'Add Meshes' here, it should be in the panel on the right. It shouldn't block the map area"*). There is nothing
/// to place, and the PLACE list in the right dock already says so and offers **Add meshes…**
/// ([`crate::add_meshes::AddMeshesButton`]), which is where the person who has no meshes yet looks.
///
/// **A workspace that does not show the map gets none either** (#700): the prompt is about the map's viewport, and a page or a
/// panel stands where that viewport would be.
fn wanted_prompt(map_is_shown: bool, map_is_empty: bool, question_open: bool, agent_invoked: bool, library_is_empty: bool) -> Option<EmptyMapPrompt> {
    (map_is_shown && map_is_empty && !question_open && !agent_invoked && !library_is_empty).then_some(EmptyMapPrompt::NoPlacements)
}

/// **The prompt exists exactly while a workspace shows the open map, the map has no placements, no question is open and no agent
/// is invoked.** Reads before it writes: a map that stays empty (or stays full) spawns and despawns nothing.
#[allow(clippy::too_many_arguments)] // a bevy system: each parameter is one of the facts the prompt is decided from
fn keep_the_prompt_while_the_map_is_empty(
    mut commands: Commands,
    frame: Option<Res<Frame>>,
    workspace: Option<Res<Workspace>>,
    open: Option<Res<OpenMap>>,
    project: Option<Res<Project>>,
    confirm: Option<Res<Confirm>>,
    terminal: Option<Res<crate::terminal::Terminal>>,
    prompt: Query<(Entity, &EmptyMapPrompt)>,
) {
    // **A question takes the prompt away**, and only a question: a menu opens as a gooey modal
    // popover (a `Dialog`), and a prompt behind one is where it belongs.
    // **So does an invoked agent**: a tab the terminal opened for one, until that tab is closed.
    let wanted = wanted_prompt(
        workspace.is_some_and(|w| w.shows_the_map()),
        open.is_some_and(|o| o.map.placements.is_empty()),
        confirm.is_some_and(|c| c.is_open()),
        terminal.is_some_and(|t| t.tabs().iter().any(|tab| tab.agent().is_some())),
        project.is_some_and(|p| p.library.descriptors.is_empty()),
    );
    let standing = prompt.iter().next().map(|(_, kind)| *kind);
    if wanted == standing {
        return;
    }
    for (e, _) in &prompt {
        commands.entity(e).despawn();
    }
    if let (Some(kind), Some(frame)) = (wanted, frame) {
        spawn_prompt(&mut commands, frame.viewport, kind);
    }
}

fn spawn_prompt(commands: &mut Commands, viewport: Entity, kind: EmptyMapPrompt) {
    commands.spawn((
        Name::new("EmptyMapPrompt"),
        kind,
        // An overlay on the viewport, not a panel in the frame's flow: `Frame` owns where docks go, and this sits over the hole the
        // world is drawn through. `cover` lets the pointer through to the world; the view is its one child, and the button takes its own.
        ViewRoot { view: VIEW.to_owned() },
        crate::view_widgets::cover_mount(),
        bevy_gooey::RowLayout { align: Some(AlignItems::Center), justify: Some(JustifyContent::Center), ..default() },
        ChildOf(viewport),
    ));
}

/// **A standing control reads as `ControlText`, not `ButtonText`.** The interface's tests count
/// `Role::ButtonText` over the whole world to say what a dialog's answers are, and
/// `the_bands_item_does_not_call_itself_a_button` requires that no words outside a dialog carry it: the
/// band's job item has the same shape. The button is still gooey's (`Role::Button`, `Activate`, focus,
/// the skin's button ground); only the role of its words is the control's.
fn read_as_a_control(
    mut commands: Commands,
    buttons: Query<&Children, Added<OpenLibraryButton>>,
    words: Query<(), With<Text>>,
) {
    for kids in &buttons {
        for kid in kids.iter().filter(|k| words.contains(*k)) {
            commands.entity(kid).insert(bevy_gooey::Role::ControlText);
        }
    }
}

/// **The action: the library's filter takes the keyboard**, by the chord `Cmd+F` is. The verb runs on the button's press.
fn open_the_library(_call: In<ViewCall>, mut chords: ResMut<crate::command_run::Chords>, live: Res<crate::keys::Live>) -> Result<(), String> {
    if let Some(command) = crate::commands::by_id("view.focus_filter") {
        chords.queue(&command, *live);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **An invoked agent takes the prompt away, and nothing else about the prompt moves** (`feedback-1794146746836`).
    ///
    /// The four facts the prompt is decided from, every combination: it stands only on an empty map whose library has pieces to
    /// place, with no question open and no agent invoked. A library with none gets no prompt over the map
    /// (`feedback-1794230462401`): the PLACE list offers **Add meshes…** there.
    #[test]
    fn the_prompt_stands_only_on_an_empty_map_with_no_question_and_no_agent() {
        for map_is_empty in [false, true] {
            for question_open in [false, true] {
                for agent_invoked in [false, true] {
                    for library_is_empty in [false, true] {
                        let wanted = wanted_prompt(true, map_is_empty, question_open, agent_invoked, library_is_empty);
                        let stands = map_is_empty && !question_open && !agent_invoked && !library_is_empty;
                        assert_eq!(
                            wanted,
                            stands.then_some(EmptyMapPrompt::NoPlacements),
                            "map empty {map_is_empty}, question {question_open}, agent {agent_invoked}, library empty {library_is_empty}"
                        );
                    }
                }
            }
        }
    }

    /// **The prompt is the map viewport's, so a workspace that does not show the map never has it** (#700), whatever else is
    /// true; and a workspace that shows the map has it exactly as the four facts above decide.
    #[test]
    fn only_a_workspace_that_shows_the_map_gets_the_prompt() {
        for workspace in Workspace::ALL {
            for map_is_empty in [false, true] {
                for library_is_empty in [false, true] {
                    let wanted = wanted_prompt(workspace.shows_the_map(), map_is_empty, false, false, library_is_empty);
                    let stands = workspace.shows_the_map() && map_is_empty && !library_is_empty;
                    assert_eq!(
                        wanted,
                        stands.then_some(EmptyMapPrompt::NoPlacements),
                        "{} (shows the map: {}), map empty {map_is_empty}, library empty {library_is_empty}",
                        workspace.title(),
                        workspace.shows_the_map()
                    );
                }
            }
        }
    }
}
