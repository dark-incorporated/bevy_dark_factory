//! **The World and Sound workspaces' panels** (NV-08, #385; views since HC-31, #798).
//!
//! Until NV-08 every panel that was not the Map's, the Kit's or the rig bench's lived in the Map's INSPECTOR, one
//! scroll below the next: the terrain line, the environment's clock and weather, the light pool, the audio table.
//! The navigation baseline (`docs/ui/navigation-baseline.md`) measured what that cost: five to sixty wheel notches
//! to reach a heading, and four destinations that no route reached at all. A workspace is the *job*
//! (`docs/ui/vision.md` §4), and these are two jobs of their own, so each now has a panel of its own and the Map's
//! INSPECTOR has lost them (**nothing is reached a second way**).
//!
//! # What is here, and what is not
//!
//! - **World** (`src/views/world_panel.yaml`) — the ground and the sky under the level: `TERRAIN` always, the map's `LIGHTS` fixtures in every build
//!   (`world_lists`, NV-11, #395), and the family crates' sections when the build has them (`ENVIRONMENT` for `bevy_elements`, the pool's budget
//!   under `LIGHTS` for `bevy_lights`, `LIGHT MAP` for `bevy_light_grid`).
//! - **Sound** (`src/views/sound_panel.yaml`) — the audio panel: `AUDIO` with the project's cues listed in every build (`world_lists`, NV-11,
//!   #392), and the audition controls when the build has `bevy_siren`. A build without that crate says so in a sentence beside the list.
//! - **Water and forest are read here and written on the terrain line** (NV-11, #393, #394): `WATER` and `FOREST` list what the map's
//!   plan and forest files hold. They are operations (`water_place`, `forest_scatter`) and a second way to place them would be a second
//!   path to one operation; what the World workspace adds is the thing the line never showed, which is what the map holds now.
//!
//! # A panel is a view, and what is not yet one stands in a slot
//!
//! Each panel is a view the module mounts in the left dock; what its sections say is the view's, and the lists in it are sources
//! (`world_lists`). Three sections are another module's to draw and still are hand-built there (the terrain line of `editor.rs`, the family crates'
//! LIGHT MAP and pool button, the semantic panel): each stands in a **slot**, a node of the view that carries a mark, and the module that owns the
//! section fills it the frame the slot is built (`fill_the_slots`), so a view saved in the checkout that respawns the panel fills the slots again. The two
//! sections this module owns that a build may lack the crate of are views of their own, mounted in their slot (`environment.yaml` needs
//! `bevy_elements`, `audio_panel.yaml` needs `bevy_siren`): a view's `requires` is how a build that lacks the crate never reads it.
//!
//! # Mounted on demand
//!
//! Each panel is mounted when its workspace is entered (the frame is rebuilt on every switch, `screen::cross`) and
//! not kept hidden elsewhere: the interface's protected tests count every button and pick the first search field
//! over the whole world, so a panel that is merely `Display::None` still counts. It is mounted from `Update` after the views are read, never from
//! `OnEnter`: a stepped editor runs its first state transition before any view is read, and gooey refuses a root spawned while no view is defined.

use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::chrome::{Frame, FrameSystems};
use crate::screen::Screen;
use crate::style::{Timing, TimingAppExt as _};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, WordsAppExt as _};
use crate::workspace::Workspace;

/// **How long the clock takes to walk to the hour a settings edit of the hour alone asks for**, in seconds (`environment::ClockRamp`). It is named here, with the
/// panel whose clock buttons start it, and not in `environment.rs`, because every build requires the sheet's timing and only a build with `bevy_elements` has
/// that module: a key no build reads would be refused as unread.
pub const CLOCK_WALK: Timing = Timing("environment.clock_walk_s");

/// **The words only Rust says in the family crates' panels** (the audio panel's log and notes, the family panel's notes), named here for the reason
/// [`CLOCK_WALK`] is: the words files are one set in every build, and a word that nothing but a module a build lacks says would be refused as drawn nowhere.
const FAMILY_WORDS: [Word; 10] = [
    Word("audio_panel.nothing_played"),
    Word("audio_panel.auditioning(cue)"),
    Word("audio_panel.needs_stores"),
    Word("audio_panel.no_cue"),
    Word("audio_panel.has_no_sound(cue, keys, them, paths)"),
    Word("audio_panel.it"),
    Word("audio_panel.them"),
    Word("audio_panel.bad_file(problem)"),
    Word("family_panel.preview_at(hour)"),
    Word("family_panel.no_value(path)"),
];

/// The view of the World workspace's panel.
const WORLD_VIEW: &str = "world_panel";

/// The view of the Sound workspace's panel.
const SOUND_VIEW: &str = "sound_panel";

/// The view of the ENVIRONMENT section, in the World panel's slot (a build with `bevy_elements`).
#[cfg(feature = "bevy_elements")]
const ENVIRONMENT_VIEW: &str = "environment";

/// The view of the AUDIO section, in the Sound panel's slot (a build with `bevy_siren`).
#[cfg(feature = "bevy_siren")]
const AUDIO_VIEW: &str = "audio_panel";

/// The root of the World workspace's panel, so a test and the layout can name it.
#[derive(Component, Default)]
pub struct WorldRoot;

/// The World panel's scrolling body: the pane its sections are children of.
#[derive(Component, Default)]
pub struct WorldPane;

/// The root of the Sound workspace's panel.
#[derive(Component, Default)]
pub struct SoundRoot;

/// The Sound panel's scrolling body: the pane its sections are children of.
#[derive(Component, Default)]
pub struct SoundPane;

/// The sentence the Sound workspace shows in a build without `bevy_siren`: what is missing, and what to do about it.
pub const NO_AUDIO: &str = "This build has no audio panel. Build the editor with the bevy_siren feature to edit cues and buses";

/// Where the ENVIRONMENT section stands in the World panel (`bevy_elements`).
#[derive(Component, Default)]
struct EnvironmentSlot;

/// Where the LIGHT MAP section stands in the World panel (`bevy_light_grid`).
#[derive(Component, Default)]
struct LightMapSlot;

/// Where the terrain line stands in the World panel.
#[derive(Component, Default)]
struct TerrainSlot;

/// Where the light pool's button stands under LIGHTS (`bevy_lights`).
#[derive(Component, Default)]
struct PoolSlot;

/// Where the AUDIO section stands in the Sound panel (`bevy_siren`).
#[derive(Component, Default)]
struct AudioSlot;

/// Where the SEMANTIC section stands in the Sound panel (`bevy_siren`).
#[derive(Component, Default)]
struct SemanticSlot;

/// **Which panel is to be mounted, once the views are read**: said when the editor is entered with its workspace open, acted on by [`mount_the_panel`].
#[derive(Resource, Clone, Copy)]
enum MountPanel {
    World,
    Sound,
}

/// The two panels' mounts, slots and sources.
pub struct WorkspacePanelsPlugin;

impl Plugin for WorkspacePanelsPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::agent_marks::ensure(app);
        app.view_mark::<WorldRoot>("world_panel_root")
            .view_mark::<WorldPane>("world_panel_pane")
            .view_mark::<SoundRoot>("sound_panel_root")
            .view_mark::<SoundPane>("sound_panel_pane")
            .view_mark::<EnvironmentSlot>("world_panel_environment_slot")
            .view_mark::<LightMapSlot>("world_panel_light_map_slot")
            .view_mark::<TerrainSlot>("world_panel_terrain_slot")
            .view_mark::<PoolSlot>("world_panel_pool_slot")
            .view_mark::<AudioSlot>("sound_panel_audio_slot")
            .view_mark::<SemanticSlot>("sound_panel_semantic_slot");
        app.add_view_source("world_panel_state", world_state).add_view_source("sound_panel_state", sound_state);
        app.require_timings(&[CLOCK_WALK]).require_words(&FAMILY_WORDS);
        #[cfg(feature = "bevy_elements")]
        app.add_plugins(crate::environment::EnvironmentViewPlugin);
        app.add_systems(
            OnEnter(Screen::Editor),
            (ask_for_the_world.run_if(Workspace::world_is_open), ask_for_the_sound.run_if(Workspace::sound_is_open)).after(FrameSystems),
        )
        .add_systems(
            Update,
            (mount_the_panel, fill_the_slots).chain().after(crate::view_host::sync_views).before(ViewSet::Bind).run_if(in_state(Screen::Editor)),
        );
    }
}

/// **What the World panel reads that is not a list**: which of the family crates' slots this build has, and the one-line notes under the headings, which
/// say where the thing is written (the terrain line, `family_set`).
fn world_state() -> Value {
    json!({
        "environment": cfg!(feature = "bevy_elements"),
        "light_map": cfg!(feature = "bevy_light_grid"),
        "pool": cfg!(feature = "bevy_lights"),
        "water_hint": crate::world_lists::WATER_HINT,
        "forest_hint": crate::world_lists::FOREST_HINT,
        "lights_hint": crate::world_lists::LIGHTS_HINT,
    })
}

/// **What the Sound panel reads that is not a list**: whether this build has the audio crate (its section and the semantic one, or the sentence that says it
/// has not), and the note over the cue list.
fn sound_state() -> Value {
    json!({
        "audio": cfg!(feature = "bevy_siren"),
        "no_audio": !cfg!(feature = "bevy_siren"),
        "no_audio_text": NO_AUDIO,
        "cues_hint": crate::world_lists::CUES_HINT,
    })
}

fn ask_for_the_world(mut commands: Commands) {
    let _timed = crate::profile::door_span("workspace_panels::spawn_world_panel");
    commands.insert_resource(MountPanel::World);
}

fn ask_for_the_sound(mut commands: Commands) {
    let _timed = crate::profile::door_span("workspace_panels::spawn_sound_panel");
    commands.insert_resource(MountPanel::Sound);
}

/// **The panel's view, in the left dock**, the frame after it is asked for. The mount is the panel's dock entry, a ground of its own kind and transparent,
/// because the panel inside it is the one that is drawn (`headless::every_panel_and_band_is_ground` reads a dock's direct children); it grows into what
/// the dock leaves, as the panel inside it does (`full_height`).
fn mount_the_panel(mut commands: Commands, pending: Option<Res<MountPanel>>, frame: Option<Res<Frame>>) {
    let (Some(pending), Some(frame)) = (pending, frame) else { return };
    let view = match *pending {
        MountPanel::World => WORLD_VIEW,
        MountPanel::Sound => SOUND_VIEW,
    };
    commands.spawn((
        ViewRoot { view: view.to_owned() },
        crate::view_widgets::project_page::dock_mount(),
        crate::chrome::Ground(Color::NONE),
        ChildOf(frame.left),
    ));
    commands.remove_resource::<MountPanel>();
}

/// **Fill each slot the frame it is built**: the section another module draws goes into it, and the sections that are views of their own are mounted on it. A slot is
/// built again whenever its panel's view is (a saved file respawns it), and is filled again then.
#[allow(clippy::type_complexity)]
fn fill_the_slots(
    mut commands: Commands,
    terrain: Query<Entity, Added<TerrainSlot>>,
    _environment: Query<Entity, Added<EnvironmentSlot>>,
    _light_map: Query<Entity, Added<LightMapSlot>>,
    _pool: Query<Entity, Added<PoolSlot>>,
    _audio: Query<Entity, Added<AudioSlot>>,
    _semantic: Query<Entity, Added<SemanticSlot>>,
) {
    for slot in &terrain {
        commands.entity(slot).with_children(crate::editor::spawn_terrain_section);
    }
    #[cfg(feature = "bevy_elements")]
    for slot in &_environment {
        commands.entity(slot).insert(ViewRoot { view: ENVIRONMENT_VIEW.to_owned() });
    }
    #[cfg(feature = "bevy_light_grid")]
    for slot in &_light_map {
        commands.entity(slot).with_children(crate::light_overlay::spawn_section);
    }
    #[cfg(feature = "bevy_lights")]
    for slot in &_pool {
        commands.entity(slot).with_children(crate::ops_pool::spawn_buttons);
    }
    #[cfg(feature = "bevy_siren")]
    for slot in &_audio {
        commands.entity(slot).insert(ViewRoot { view: AUDIO_VIEW.to_owned() });
    }
    #[cfg(feature = "bevy_siren")]
    for slot in &_semantic {
        commands.entity(slot).insert(ViewRoot { view: crate::semantic_panel::VIEW.to_owned() });
    }
}
