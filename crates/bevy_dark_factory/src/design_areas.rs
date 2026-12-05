//! **The style areas of the open map, drawn on it and named where the cursor is** (SG-06, #405).
//!
//! An area is a rectangle on its level's map (`blueprint_model::design`), and its `area.yaml` is the design tree's data, not
//! the map's. This module is the editor's view of them:
//!
//! - **View ▸ Show style areas** outlines each area of the open map on its floor and writes its name beside it. The outline is an
//!   overlay like the light map and is **off by default**; showing it writes no file and leaves no undo step.
//! - **The status band's UNDER CURSOR line names the area the cursor is in** (`editor::sense_under_cursor` asks
//!   [`StyleAreas::area_at`]), shown or not.
//! - **The inspector's Style link** opens the page of the area the cursor was last over on the map, and the level's own page when
//!   it was over none. It is spawned only while there is a page to open, so a project with no style has no extra button in the
//!   panel, and a click goes through the one reveal every other way of arriving at a file uses.
//!
//! **The areas are read, not held**: `refresh` reads the level's `areas/` folder when the project index says a file under `design/` moved (or the
//! map or project changed) and writes the resource only when the answer differs, so an area an agent drew with `design_area_set`, or one edited
//! by hand, is on screen shortly after the index sees it, and a settled editor costs a comparison.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use blueprint_model::design::{self, AreaOnMap};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::editor::{EditorState, MapControlsPane};
use crate::project::{OpenMap, Project};
use crate::project_index::ProjectIndex;
use crate::reveal::Revealing;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, WordsAppExt as _};

/// The view of the inspector's Style link (`src/views/design_areas.yaml`).
const LINK_VIEW: &str = "design_areas";
/// The view of the names written beside the outlines (`src/views/design_names.yaml`).
const NAMES_VIEW: &str = "design_names";
/// The one word of the link's view a `!Format` draws, with its argument.
const OPEN_WORD: Word = Word("design_areas.open(what)");

/// **How far above the floor the outline is drawn, in metres**, over the floor fill and the grid so neither hides it.
const OUTLINE_LIFT_M: f32 = 0.04;

/// The outline's colour and the label's: amber, apart from the light map's blue and the crowd heat.
// CHROME-OK: world ink, the colour of an overlay drawn on the map's floor, not of a panel: it must read against any floor.
const OUTLINE: Color = Color::srgb(0.95, 0.72, 0.18);

/// **The reveal's name for the Style link**, which a refusal of the reveal quotes.
const STYLE_LINK_OPERATION: &str = "style_link";

/// **The level's areas, whether they are drawn, and where the cursor was last on the map.**
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct StyleAreas {
    /// Whether the outlines are drawn. A view of this door's map, off by default.
    pub on: bool,
    /// The open map's level folder, relative to the project root.
    pub level: Option<String>,
    /// Its areas, by name.
    pub areas: Vec<AreaOnMap>,
    /// **The name of the area the cursor was last over on the map**, `None` when it was over none. It is not cleared by the
    /// cursor going onto a panel, because the Style link is in one and a click on it is the question this answers.
    pub cursor_area: Option<String>,
    /// Whether the level's own folder holds a `style.md`, read with the areas so the Style link asks no file system a frame.
    pub level_has_style: bool,
}

impl StyleAreas {
    /// **The area a map point is in**, the smallest that holds it.
    pub fn area_at(&self, at: (f32, f32)) -> Option<&AreaOnMap> {
        design::area_at(&self.areas, at)
    }

    /// **Take a reading of the cursor, and say which area it is in.** `ground` is the cursor's point on the map's ground in map metres, or
    /// `None` when the cursor is not on the map (on a panel, or off the window): that names no area and **keeps** the one it was last in,
    /// because the Style link is on a panel and a click on it asks which. A point inside an area sets it; a point outside every area clears it.
    pub fn observe_cursor(&mut self, ground: Option<(f32, f32)>) -> Option<String> {
        let at = ground?;
        let found = self.area_at(at).map(|a| a.name.clone());
        if self.cursor_area != found {
            self.cursor_area = found.clone();
        }
        found
    }

    /// **The page the Style link opens, and what to call it**: the area the cursor was last in when it has a `style.md`, else the
    /// level's own.
    pub fn link(&self) -> Option<(String, String)> {
        if let Some(area) = self.cursor_area.as_deref().and_then(|name| self.areas.iter().find(|a| a.name == name)).filter(|a| a.has_style) {
            return Some((format!("area {}", area.name), format!("{}/{}.{}", area.path, design::STYLE_TOPIC, design::MARKDOWN_EXT)));
        }
        let level = self.level.as_deref()?;
        let page = format!("{level}/{}.{}", design::STYLE_TOPIC, design::MARKDOWN_EXT);
        self.level_has_style.then(|| ("this level".to_owned(), page))
    }
}

/// **The UNDER CURSOR line with the area added**: the piece's own line, then `in the area <name>`, or the area alone over bare floor.
///
/// Pure, for `editor::under_readout`'s reason: the pick needs a viewport and a headless test has none.
pub fn under_phrase(line: String, area: Option<&str>) -> String {
    match area {
        None => line,
        Some(name) if line.is_empty() => format!("in the area {name}"),
        Some(name) => format!("{line}  — in the area {name}"),
    }
}

pub struct StyleAreasPlugin;

impl Plugin for StyleAreasPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(&[OPEN_WORD]);
        app.init_resource::<StyleAreas>().init_resource::<AreaNames>();
        app.view_data_mark::<StyleLink>("design_areas_page")
            .view_data_mark::<AreaLabel>("design_names_name")
            .view_data_mark::<NameAt>("design_names_at");
        app.add_view_source("design_areas_link", link_source).add_view_source("design_names_state", names_source).add_view_verb(
            "design_areas_open",
            |call: In<bevy_gooey::ViewCall>, revealing: Option<ResMut<Revealing>>| {
                let page = call.args.get("page").and_then(Json::as_str).ok_or("the link carried no page")?;
                let mut revealing = revealing.ok_or("no reveal to open the page with")?;
                revealing.request_by_person(STYLE_LINK_OPERATION, &crate::ops::Shown::File { path: page.to_owned(), lines: None });
                Ok(())
            },
        );
        app.add_systems(
            Update,
            (
                refresh,
                follow_the_tick,
                mirror_the_link.after(refresh).before(ViewSet::Bind).run_if(on_the_map),
                draw_outlines
                    .after(refresh)
                    .run_if(on_the_map)
                    .run_if(resource_exists::<OpenMap>)
                    .run_if(resource_exists::<Project>),
                name_the_areas.after(refresh).before(ViewSet::Bind),
            ),
        );
    }
}

/// **Whether the Map or World tab is the one showing**, where the map's floor is on screen.
fn on_the_map(mode: Option<Res<crate::tiles::Mode>>) -> bool {
    mode.is_some_and(|m| matches!(*m, crate::tiles::Mode::Map | crate::tiles::Mode::World))
}

/// The View ▸ Show style areas row, so its observer knows the change came from it.
#[derive(Component)]
pub struct StyleAreasItem;

/// **The View row's observer**: the tick is what the overlay should be, so choosing it twice is not a reversal.
pub fn on_style_areas_item(
    change: On<bevy::ui_widgets::ValueChange<bool>>,
    items: Query<(), With<StyleAreasItem>>,
    areas: Option<ResMut<StyleAreas>>,
    state: Option<ResMut<EditorState>>,
) {
    let (Some(mut areas), Some(mut state)) = (areas, state) else { return };
    if items.get(change.source).is_err() {
        return;
    }
    areas.on = change.value;
    state.status.note(if change.value { "style areas shown".to_owned() } else { "style areas hidden".to_owned() });
}

/// **The row's tick is the overlay's state**, whichever door moved it. Compared before writing.
fn follow_the_tick(areas: Option<Res<StyleAreas>>, items: Query<(Entity, Has<bevy_gooey::Checked>), With<StyleAreasItem>>, mut commands: Commands) {
    let Some(areas) = areas else { return };
    for (item, ticked) in &items {
        match (areas.on, ticked) {
            (true, false) => {
                commands.entity(item).insert(bevy_gooey::Checked);
            }
            (false, true) => {
                commands.entity(item).remove::<bevy_gooey::Checked>();
            }
            _ => {}
        }
    }
}

/// **What `refresh` last saw of the index**: its generation and the stamps of the design folder's files then, so a frame where nothing the areas
/// are read from moved reads nothing.
#[derive(Default)]
struct AreasSeen {
    generation: u64,
    files: Vec<(String, crate::project_index::FileStamp)>,
}

/// **Read the open map's level's areas** when the project index says a file under `design/` moved (the areas and the level's style page are
/// there), or the map or the project changed, and write the resource only when they differ. There is no clock. **A change made elsewhere
/// reaches the overlay after the index's sweep and debounce, up to about a second [INFERENCE: the index's own numbers, not measured here].**
fn refresh(mut areas: ResMut<StyleAreas>, project: Option<Res<Project>>, open: Option<Res<OpenMap>>, index: Res<ProjectIndex>, mut seen: Local<AreasSeen>) {
    let moved = open.as_ref().is_some_and(|o| o.is_changed()) || project.as_ref().is_some_and(|p| p.is_changed());
    if !moved && index.generation() == seen.generation {
        return;
    }
    let design = format!("{}/", design::DESIGN_DIR);
    if !moved {
        let Some(listing) = index.snapshot() else { return };
        seen.generation = listing.generation;
        if listing.under(&design) == seen.files.as_slice() {
            return;
        }
    }
    match index.snapshot() {
        Some(listing) => {
            seen.generation = listing.generation;
            seen.files = listing.under(&design).to_vec();
        }
        None => *seen = AreasSeen::default(),
    }
    let level = match (project.as_deref(), open.as_deref()) {
        (Some(project), Some(open)) => Some((project.root.clone(), blueprint_model::board::level_place(&project.root, &open.map.name))),
        _ => None,
    };
    let (want_level, want_areas, want_style) = match &level {
        Some((root, level)) => {
            let page = format!("{level}/{}.{}", design::STYLE_TOPIC, design::MARKDOWN_EXT);
            (Some(level.clone()), design::areas_of_level(root, level), root.join(page).is_file())
        }
        None => (None, Vec::new(), false),
    };
    if areas.level_has_style != want_style {
        areas.level_has_style = want_style;
    }
    if areas.level != want_level {
        areas.level = want_level;
        areas.cursor_area = None;
    }
    if areas.areas != want_areas {
        areas.areas = want_areas;
    }
}

/// **Outline each area on the floor**, in map metres turned into the world's by the map's origin.
fn draw_outlines(areas: Res<StyleAreas>, open: Res<OpenMap>, project: Res<Project>, mut gizmos: Gizmos) {
    if !areas.on {
        return;
    }
    let y = open.map.origin.1 - crate::editor::ground_drop(&project) + OUTLINE_LIFT_M;
    let flat = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for area in &areas.areas {
        let [x0, z0, x1, z1] = area.rect;
        let centre = Vec3::new(open.map.origin.0 + (x0 + x1) * 0.5, y, open.map.origin.2 + (z0 + z1) * 0.5);
        gizmos.rect(Isometry3d::new(centre, flat), Vec2::new(x1 - x0, z1 - z0), OUTLINE);
    }
}

/// The name written beside an area's outline: on the label the names' view draws, from the `design_names_name` mark.
#[derive(Component, Deserialize)]
#[component(on_insert = ink_the_name)]
#[serde(transparent)]
pub struct AreaLabel(pub String);

fn ink_the_name(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextColor(OUTLINE));
}

/// **Where an area's name is written**, in logical pixels from the window's corner: the mark moves the label's `PlacedAt` there.
#[derive(Component, Deserialize, Clone, Copy)]
#[component(on_insert = place_the_name)]
struct NameAt {
    x: f32,
    y: f32,
}

fn place_the_name(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(&NameAt { x, y }) = world.get::<NameAt>(entity) else { return };
    if let Some(mut placed) = world.get_mut::<bevy_gooey::PlacedAt>(entity) {
        if placed.0.left != Val::Px(x) {
            placed.0.left = Val::Px(x);
        }
        if placed.0.top != Val::Px(y) {
            placed.0.top = Val::Px(y);
        }
    } else {
        world.commands().entity(entity).insert(crate::view_widgets::project_page::placed_at_point(x, y));
    }
}

/// The mount of the names' view, which exists while any name is written.
#[derive(Component)]
struct NamesMount;

/// **The names to write now**, each with where its area's corner falls on the screen: what `design_names_state` answers.
#[derive(Resource, Default, PartialEq)]
struct AreaNames {
    labels: Vec<(String, Vec2)>,
}

fn names_source(names: Res<AreaNames>) -> Json {
    json!({ "labels": names.labels.iter().map(|(name, at)| json!({"name": name, "at": {"x": at.x, "y": at.y}})).collect::<Vec<_>>() })
}

/// **Work out each area's name and where it goes**, projected through the camera, while the outline is shown, and mount the names' view while there
/// is one to write. Nothing is mounted for an editor that never turns the overlay on.
#[allow(clippy::too_many_arguments)]
fn name_the_areas(
    areas: Res<StyleAreas>,
    open: Option<Res<OpenMap>>,
    mode: Option<Res<crate::tiles::Mode>>,
    ui_scale: Res<UiScale>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<crate::view::MainCamera>>>,
    mut names: ResMut<AreaNames>,
    mounts: Query<Entity, With<NamesMount>>,
    mut commands: Commands,
) {
    let shown = areas.on && on_the_map(mode);
    let labels: Vec<(String, Vec2)> = match (open, camera, shown) {
        (Some(open), Some(camera), true) => {
            let (cam, cam_tf) = *camera;
            areas
                .areas
                .iter()
                .filter_map(|area| {
                    let [x0, z0, ..] = area.rect;
                    let world = Vec3::new(open.map.origin.0 + x0, open.map.origin.1, open.map.origin.2 + z0);
                    cam.world_to_viewport(cam_tf, world).ok().map(|p| (area.name.clone(), p / ui_scale.0))
                })
                .collect()
        }
        _ => Vec::new(),
    };
    if names.labels != labels {
        names.labels = labels;
    }
    match (names.labels.is_empty(), mounts.single()) {
        (false, Err(_)) => {
            commands.spawn((
                ViewRoot { view: NAMES_VIEW.to_owned() },
                NamesMount,
                Name::new("style area names"),
                crate::view_widgets::project_page::menu_mount(),
                GlobalZIndex(crate::style::metrics().z.balloon),
            ));
        }
        (true, Ok(mount)) => {
            commands.entity(mount).despawn();
        }
        _ => {}
    }
}

/// **The page the Style link opens**, on the link's button: the source's answer, put there by the `design_areas_page` mark.
#[derive(Component, Clone, Debug, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct StyleLink(pub String);

/// The block that holds the link, so it can be taken out whole.
#[derive(Component)]
pub struct StyleBlock;

/// The answer of `design_areas_link`: what the link names and the page it opens.
fn link_source(areas: Res<StyleAreas>) -> Json {
    match areas.link() {
        Some((what, page)) => json!({ "what": what, "page": page }),
        None => json!({ "what": "", "page": "" }),
    }
}

/// **The link is there while there is a page to open**, naming the area or the level it is for, and is taken out when there is
/// none. It is not kept hidden: a button that is not drawn is still a button to every screen that counts them.
fn mirror_the_link(areas: Res<StyleAreas>, panes: Query<Entity, With<MapControlsPane>>, blocks: Query<Entity, With<StyleBlock>>, mut commands: Commands) {
    if areas.link().is_none() {
        for block in &blocks {
            commands.entity(block).despawn();
        }
        return;
    }
    if !blocks.is_empty() {
        return;
    }
    let Ok(pane) = panes.single() else { return };
    let block = commands
        .spawn((ViewRoot { view: LINK_VIEW.to_owned() }, StyleBlock, Name::new("style block"), crate::view_widgets::project_page::inline_mount()))
        .id();
    commands.entity(pane).insert_children(0, &[block]);
}
