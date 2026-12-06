//! **The Design workspace: the game's style, the rendered page and the place's board** (SG-05, #404; the series #399).
//!
//! `Cmd`/`Ctrl`+`0` opens a tenth workspace in three parts:
//!
//! - **On the left, the design tree** ([`blueprint_model::design::Tree`], SG-01): the game, its regions, levels and areas, each with its
//!   topics as children, and a count of problems on any place that has one. A click selects the place's page (its `style.md`) or the topic.
//! - **In the middle, the selected file, rendered** by gooey's `markdown_view` with its pictures in place. **Edit** swaps the page for the
//!   file editor (GD-11, with SG-04's Markdown support) in the same place; **Done** saves it and renders it again. A link in the page to
//!   another design file opens it here, one to any other project file goes through the cross-links, and a web link asks the person before
//!   the system browser is started.
//! - **On the right, the place's dream board** ([`blueprint_model::board`], SG-03) as gooey's card grid: each picture with its caption,
//!   its licence line, a *Restricted* line when it may not ship and a *Missing on this machine* line when its file is not here.
//!
//! # One way to arrive
//!
//! [`show_file`] is the only thing that selects a page, and every road ends in it: the reveal (`reveal::page_of` answers a `Shown::File`
//! under `design/` with this workspace), Go to anything, Back and Forward, a cross-link, the Map inspector's Style link and an agent's edit.
//!
//! # As an agent reads it
//!
//! The toggle above the page renders the selected place's whole chain through [`blueprint_model::style::compose_place`], which ends in the
//! same `compose_chain` `blueprint_style` does, with the trust decisions the editor's own store gives. The files the person has not allowed
//! read as the one line an agent reads in their place.
//!
//! # A person's edit is not an operation
//!
//! As in the Files workspace, **Done** writes the file as an outside editor would (`files::save_file`), so the watchers read the change as they
//! read any other. A file that changes on disk while Edit holds unsaved typing asks **Reload** or **Keep mine** and is never overwritten.
//!
//! # Pictures
//!
//! A page's pictures and the board's cards are loaded by [`DesignPictures`], confined to the project (a path that leaves it, a link that
//! resolves outside it, a web address and anything that is not a PNG or JPEG are not loaded; the page draws the box gooey draws for a
//! missing one). Each file is decoded once and again only when its size or modification time moves.
//!
//! Spawned on demand and despawned with its workspace, never hidden: the editor's protected tests count every button and take the first
//! search field of the whole world.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::picking::Pickable;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, ScrollPosition, UiGlobalTransform};
use bevy::ui_widgets::ValueChange;
use bevy_gooey::{
    Card, MarkdownBase, MarkdownLink, MarkdownOutline, MarkdownPicture, MarkdownView, MarkdownViewport, Table, TableSelection, TreeNode, ViewApp as _, ViewCall, ViewRoot,
    ViewSet, scroll_to_heading,
};
use blueprint_model::board::{self, Board};
use blueprint_model::design::{self, Place, PlaceKind};
use blueprint_model::style;
use blueprint_model::trust::Decision;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chrome::{self, Frame, FrameSystems};
use crate::editor::EditorState;
use crate::files::{self, Files};
use crate::project::{OpenMap, Project};
use crate::project_index::{FileStamp, ProjectIndex, Snapshot as Listing};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::view_widgets::design as widgets;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::workspace::Workspace;

/// **The room a page keeps clear on its right for gooey's scrollbar rail**, in logical px (#437): a picture ends this far inside the column, so the rail
/// never lies over it. The page's picture overlapped the rail by about 12 px when this was measured (#437); this is that and a margin.
pub const PAGE_GUTTER_PX: f32 = 16.0;

/// **What the design tree reads, as the index lists it**: every file below `design/`, every map file (the tree measures an area against its map),
/// and each picture the pages and the board cite, listed or not (a picture that appears or goes changes a problem and a card). The tree is read
/// again when this moves, or when the editor itself changed something ([`DesignView::stale`], the map or the project changing).
fn design_fingerprint(listing: &Listing, cited: &[String]) -> Vec<(String, Option<FileStamp>)> {
    let design = format!("{}/", design::DESIGN_DIR);
    let maps = format!("{}/{}/", crate::catalog::BLUEPRINT_DIR, crate::catalog::MAPS_DIR);
    listing
        .under(&design)
        .iter()
        .chain(listing.under(&maps))
        .map(|(rel, stamp)| (rel.clone(), Some(*stamp)))
        .chain(cited.iter().map(|rel| (rel.clone(), listing.stamp(rel))))
        .collect()
}

/// **The largest picture the page and the board decode**, in bytes (8 MiB): a photograph a person pinned is a few MB, and past this it is a file a
/// page should not load whole on the UI thread.
pub const PICTURE_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// **The most pixels a picture may have to be decoded**, 16,777,216 (4096 x 4096): a small file can hold a very large image (a decompression bomb in a
/// cloned project), so the header's own size is read first ([`blueprint_model::image_header`]) and a picture over this is not decoded.
pub const PICTURE_MAX_PIXELS: u64 = 4096 * 4096;

/// **The game's own page**, which the Design workspace opens on and **Create style** writes.
pub const GAME_PAGE: &str = "design/style.md";

// ── What is a page ───────────────────────────────────────────────────────────

/// **Whether a project-relative path is a page of the game's style**: a Markdown file under `design/`, by a path that stays inside the project.
pub fn is_page(path: &str) -> bool {
    let path = path.trim();
    path.starts_with("design/")
        && !path.split('/').any(|part| part == ".." || part.is_empty())
        && Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(design::MARKDOWN_EXT))
}

/// **The words a place is called**: the game, or the folder's own name (a region, a map, an area).
pub fn place_label(place: &Place) -> String {
    match place.kind {
        PlaceKind::Game => "The game".to_owned(),
        _ => place.path.rsplit('/').next().unwrap_or(&place.path).to_owned(),
    }
}

/// **The folder of a page**: `design/levels/m/dialogue.md` is in `design/levels/m`.
fn place_of(page: &str) -> &str {
    page.rsplit_once('/').map_or(design::DESIGN_DIR, |(folder, _)| folder)
}

/// **The topic a page is**: its file's name without `.md` (`style` for the place's overall feel).
fn topic_of(page: &str) -> &str {
    let name = page.rsplit('/').next().unwrap_or(page);
    name.strip_suffix(".md").or_else(|| name.strip_suffix(".MD")).unwrap_or(name)
}

/// **The place a place is inside**: the path with its last two segments (`levels/<map>`, `areas/<a>`, `regions/<r>`) taken off.
fn parent_of(place: &str) -> Option<&str> {
    let (rest, _) = place.rsplit_once('/')?;
    let (parent, _) = rest.rsplit_once('/')?;
    (parent.len() >= design::DESIGN_DIR.len()).then_some(parent)
}

// ── What is read ─────────────────────────────────────────────────────────────

/// One place of the tree, as the rows are drawn from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceRow {
    pub path: String,
    pub kind: PlaceKind,
    pub label: String,
    /// How many problems of the tree are about this place's own files or folder.
    pub problems: usize,
    /// Its topics other than `style`, as `(name, file)`.
    pub topics: Vec<(String, String)>,
    /// Whether the place has a `style.md`.
    pub has_style: bool,
}

pub use crate::view_widgets::design::Page;

/// One picture of a board, as a card is drawn from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardRow {
    pub path: String,
    pub caption: String,
    pub licence: Option<String>,
    pub restricted: bool,
    pub missing: bool,
    pub uncaptioned: bool,
}

/// **Everything the three parts are drawn from**, read together so they cannot disagree with each other about the same instant.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub root: PathBuf,
    pub places: Vec<PlaceRow>,
    pub page: Page,
    /// The problems about the selected place, as the one problem line says each.
    pub problems: Vec<String>,
    pub board: Vec<BoardRow>,
    /// Why the board could not be read, when it could not.
    pub board_error: Option<String>,
    /// The topics the selected place may start now (`design_templates::topics_offered`).
    pub offered: Vec<String>,
}

/// **The Design workspace's state**: what is selected, and what was last read. `Project`-owned: a switch to another workspace and back finds
/// the same page, and another project starts with none.
#[derive(Resource, Default)]
pub struct DesignView {
    selected: Option<String>,
    editing: bool,
    as_agent: bool,
    topic_menu: bool,
    /// The line a reveal asked for, counted from 0, until the page has been scrolled there.
    line: Option<usize>,
    /// **The line the last reveal asked for**, kept after the page has been scrolled there (SG-09, #408): where a followed line's link sent the person.
    last_line_asked: Option<usize>,
    /// The board picture whose card is lit.
    card: Option<String>,
    /// A picture of the page the person asked to be scrolled to (a card was chosen), by its index in the page.
    scroll_to_picture: Option<usize>,
    /// The web address the person was asked about.
    asked_address: Option<String>,
    snap: Snapshot,
    /// The index generation the last read saw, what the tree read then ([`design_fingerprint`]), and the pictures it cited.
    generation: u64,
    seen: Vec<(String, Option<FileStamp>)>,
    cited: Vec<String>,
    /// The next frame reads at once: something the readers show has just changed.
    stale: bool,
}

impl DesignView {
    /// The page selected, project-relative.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// **The line a reveal asked for**, counted from 1, until the page has been scrolled there (SG-09, #408: a followed line's link asks for it).
    pub fn line_asked(&self) -> Option<usize> {
        self.line
    }

    /// **The line the last reveal asked for**, still set once the page has scrolled there.
    pub fn last_line_asked(&self) -> Option<usize> {
        self.last_line_asked
    }

    /// The page the file editor holds, while Edit is pressed.
    pub fn editing_file(&self) -> Option<&str> {
        self.selected.as_deref().filter(|_| self.editing)
    }

    /// Whether the page is the agent's reading of the chain.
    pub fn as_agent(&self) -> bool {
        self.as_agent
    }

    /// What was last read.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snap
    }

    /// The place of the selected page.
    pub fn place(&self) -> Option<&str> {
        self.selected.as_deref().map(place_of)
    }

    /// **Select a page**, leaving Edit: the unsaved typing of the page left stays in its buffer.
    fn select(&mut self, page: &str, line: Option<usize>) {
        if self.selected.as_deref() != Some(page) {
            self.editing = false;
            self.topic_menu = false;
            self.card = None;
        }
        self.selected = Some(page.to_owned());
        self.line = line.filter(|line| *line > 0);
        if self.line.is_some() {
            self.last_line_asked = self.line;
        }
        self.stale = true;
    }

    /// The tree's problems that are about `place`.
    fn problems_about(tree: &design::Tree, place: &Place) -> Vec<String> {
        tree.problems
            .iter()
            .filter(|p| {
                p.where_.as_ref().and_then(|w| w.file.as_deref()).is_some_and(|file| file == place.path || place_of(file) == place.path)
            })
            .map(|p| p.line())
            .collect()
    }
}

// ── Pictures ─────────────────────────────────────────────────────────────────

/// One decoded picture, with what the file looked like when it was decoded.
struct Decoded {
    len: u64,
    modified: Option<SystemTime>,
    handle: Option<Handle<Image>>,
}

/// **The pictures of the page and the board**, loaded confined to the project and decoded once per change of the file.
#[derive(Resource, Default, Clone)]
pub struct DesignPictures(Arc<Mutex<HashMap<PathBuf, Decoded>>>);

impl DesignPictures {
    /// **The image at a project-relative path**, or `None` when it is not one the page may draw: not a PNG or JPEG, over
    /// [`PICTURE_MAX_BYTES`], outside the project once links are followed, or not decodable. A web address is never fetched.
    pub fn load(&self, server: &AssetServer, root: &Path, rel: &str) -> Option<Handle<Image>> {
        if rel.contains("://") || rel.starts_with('/') || rel.split(['/', '\\']).any(|part| part == "..") {
            return None;
        }
        let base = std::fs::canonicalize(root).ok()?;
        let full = std::fs::canonicalize(base.join(rel)).ok()?;
        // **A link that leaves the project is not a picture of it**: the page is the project's, and what it can make the editor read is not.
        if !full.starts_with(&base) {
            return None;
        }
        let meta = std::fs::metadata(&full).ok().filter(|m| m.is_file() && m.len() <= PICTURE_MAX_BYTES)?;
        let (len, modified) = (meta.len(), meta.modified().ok());
        let mut cache = self.0.lock().ok()?;
        if let Some(held) = cache.get(&full)
            && held.len == len
            && held.modified == modified
        {
            return held.handle.clone();
        }
        let ext = full.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        let handle = match ext.as_str() {
            "png" | "jpg" | "jpeg" => std::fs::read(&full).ok().filter(|bytes| within_the_pixel_cap(rel, bytes)).and_then(|bytes| {
                Image::from_buffer(
                    &bytes,
                    ImageType::Extension(if ext == "png" { "png" } else { "jpg" }),
                    CompressedImageFormats::NONE,
                    true,
                    ImageSampler::Default,
                    RenderAssetUsages::default(),
                )
                .ok()
            }),
            _ => None,
        }
        .map(|image| server.add(image));
        cache.insert(full, Decoded { len, modified, handle: handle.clone() });
        handle
    }

    /// **The base a page's pictures are read against**: `dir` is the page's folder, and the resolver is [`Self::load`].
    pub fn base(&self, server: Option<&AssetServer>, root: &Path, dir: &str) -> MarkdownBase {
        let pictures = self.clone();
        let server = server.cloned();
        let root = root.to_path_buf();
        MarkdownBase::new(dir, move |path: &str| server.as_ref().and_then(|server| pictures.load(server, &root, path)))
    }
}

// ── Components ───────────────────────────────────────────────────────────────

/// The tree's panel, in the left dock.
#[derive(Component, Default)]
pub struct DesignPanel;

/// The tree itself: a gooey `tree`, with what each row names.
#[derive(Component, Default)]
pub struct DesignTree {
    /// What each row's key names: the page it opens and the place it is on.
    names: HashMap<u64, String>,
    /// The rows the tree was last drawn from.
    drawn: Option<Vec<PlaceRow>>,
    /// The key the selection was last written for.
    selected: Option<u64>,
}

/// The middle column: the header above the page, and the page. Its ground, edge and ink are put on it by [`widgets::ground_the_host`].
#[derive(Component, Default)]
#[component(on_add = widgets::ground_the_host)]
pub struct DesignHost;

/// **The host's name for a screen reader**, from the view's word.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_insert = widgets::name_the_host)]
pub struct DesignHostLabel(pub(crate) String);

/// The part above the page: the path, the buttons, the problems and the question about a changed file.
#[derive(Component, Default)]
pub struct DesignTop;

/// **The page's own place**: the rendered page, the agent's reading of the chain, a sentence saying there is none, or the file editor's slot.
#[derive(Component, Default)]
#[component(on_add = widgets::let_the_body_narrow)]
pub struct DesignBody;

/// **Where the file editor is put** while Edit holds the file (`files::keep_the_design_editor`): a node of the body the view draws only then.
#[derive(Component, Default)]
pub struct DesignEditorSlot;

/// The rendered page (a gooey `markdown_view`).
#[derive(Component)]
pub struct DesignPage;

/// The board's panel, in the right dock.
#[derive(Component, Default)]
pub struct DesignBoardPanel;

/// The column the board's cards are drawn into.
#[derive(Component, Default)]
pub struct DesignBoardBody;

/// The board's card grid, with the picture each card is for, in order.
#[derive(Component)]
pub struct DesignCards(pub Vec<String>);

/// **A button of the header**, and what it does.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum DesignAction {
    /// Swap the page for the file editor.
    Edit,
    /// Save the file and render it again.
    Done,
    /// Show or hide the topics the place may start.
    NewTopicMenu,
    /// Start this topic here, from its template.
    NewTopic(String),
    /// Write the place's `style.md` from the template.
    CreateStyle,
    /// The file changed on disk under unsaved typing: take the disk's text.
    Reload,
    /// The file changed on disk under unsaved typing: keep mine.
    KeepMine,
}

/// The "As an agent reads it" toggle.
#[derive(Component, Default)]
pub struct DesignAgentToggle;

// ── The words ────────────────────────────────────────────────────────────────

const ONE_PROBLEM_WORD: Word = Word("design_tree.one_problem(label)");
const N_PROBLEMS_WORD: Word = Word("design_tree.n_problems(label, count)");
const NO_LICENCE_WORD: Word = Word("design_board.no_licence");
const RESTRICTED_WORD: Word = Word("design_board.restricted");
const MISSING_WORD: Word = Word("design_board.missing");
const ACCESSIBLE_LABEL_WORD: Word = Word("design_page.accessible_label");
const PICK_A_PLACE_WORD: Word = Word("design_page.pick_a_place");
const THIS_PLACE_WORD: Word = Word("design_page.this_place");
const NO_STYLE_WORD: Word = Word("design_page.no_style(name)");
const NOT_OPENED_WORD: Word = Word("design_page.not_opened(why)");
const NOT_SAVED_WORD: Word = Word("design_page.not_saved(why)");
const SAVED_WORD: Word = Word("design_page.saved(rel)");
const WROTE_WORD: Word = Word("design_page.wrote(rel)");
const WROTE_NOT_ALLOWED_WORD: Word = Word("design_page.wrote_not_allowed(rel, why)");
const NOT_INSIDE_WORD: Word = Word("design_page.not_inside(path)");
const LINK_LEAVES_WORD: Word = Word("design_page.link_leaves");
const LINK_NOT_WEB_WORD: Word = Word("design_page.link_not_web");
const OPEN_ADDRESS_TITLE_WORD: Word = Word("design_page.open_address_title");
const OPEN_ADDRESS_YES_WORD: Word = Word("design_page.open_address_yes");
const OPEN_ADDRESS_NO_WORD: Word = Word("design_page.open_address_no");
const NOT_A_PATH_WORD: Word = Word("design_page.drop_not_a_path(path)");
const DROPPED_WORD: Word = Word("design_page.dropped(summary)");
const REQUIRED_WORDS: &[Word] = &[
    ONE_PROBLEM_WORD,
    N_PROBLEMS_WORD,
    NO_LICENCE_WORD,
    RESTRICTED_WORD,
    MISSING_WORD,
    ACCESSIBLE_LABEL_WORD,
    PICK_A_PLACE_WORD,
    THIS_PLACE_WORD,
    NO_STYLE_WORD,
    NOT_OPENED_WORD,
    NOT_SAVED_WORD,
    SAVED_WORD,
    WROTE_WORD,
    WROTE_NOT_ALLOWED_WORD,
    NOT_INSIDE_WORD,
    LINK_LEAVES_WORD,
    LINK_NOT_WEB_WORD,
    OPEN_ADDRESS_TITLE_WORD,
    OPEN_ADDRESS_YES_WORD,
    OPEN_ADDRESS_NO_WORD,
    NOT_A_PATH_WORD,
    DROPPED_WORD,
];

// ── The plugin ───────────────────────────────────────────────────────────────

/// The views the workspace's three panels are, by their keys.
const TREE_VIEW: &str = "design_tree";
const PAGE_VIEW: &str = "design_page";
const BOARD_VIEW: &str = "design_board";

/// The Design workspace's systems.
pub struct DesignViewPlugin;

impl Plugin for DesignViewPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<DesignPanel>("design_panel")
            .view_mark::<DesignBoardPanel>("design_board_panel")
            .view_mark::<DesignBoardBody>("design_board_body")
            .view_mark::<DesignHost>("design_host")
            .view_mark::<DesignTop>("design_top")
            .view_mark::<DesignBody>("design_body")
            .view_mark::<DesignEditorSlot>("design_editor_slot")
            .view_mark::<DesignAgentToggle>("design_agent_toggle")
            .view_data_mark::<DesignAction>("design_page_action")
            .view_data_mark::<DesignHostLabel>("design_host_label");
        app.add_view_source("design_page_state", page_state).add_view_source("design_board_state", board_state);
        app.add_view_verb("design_page_act", act).add_view_verb("design_page_as_agent", as_agent_changed);
        app.init_resource::<DesignView>()
            .init_resource::<DesignPictures>()
            .add_systems(OnEnter(Screen::Editor), ask_for_the_workspace.after(FrameSystems).run_if(Workspace::design_is_open))
            .add_systems(
                Update,
                mount_the_workspace.after(crate::view_host::sync_views).before(ViewSet::Bind).run_if(in_state(Screen::Editor)),
            )
            .add_systems(Update, read_the_design.before(ViewSet::Bind).run_if(in_state(Screen::Editor)).run_if(Workspace::design_is_open))
            .add_systems(
                Update,
                (
                    keep_the_tree,
                    make_the_pictures_clickable,
                    fit_the_pictures_to_the_page,
                    scroll_the_page,
                    take_the_address_answer,
                    drop_to_the_selected_board,
                )
                    .chain()
                    .after(ViewSet::Bind)
                    .run_if(in_state(Screen::Editor))
                    .run_if(Workspace::design_is_open),
            )
            .add_observer(on_picture_click);
    }
}

/// **The workspace is asked for**: the editor was entered with the Design workspace open. Mounted by [`mount_the_workspace`] once the views are read.
#[derive(Resource)]
struct MountWorkspace;

fn ask_for_the_workspace(mut commands: Commands) {
    commands.insert_resource(MountWorkspace);
}

/// **The workspace's three views**, each in its own place: the tree in the left dock, the page in the viewport and the board in the right dock. A root spawned before
/// any view is read is never built, so this runs from `Update` after the views are read. Each mount is a transparent fill region, because the panel inside it is drawn.
fn mount_the_workspace(mut commands: Commands, pending: Option<Res<MountWorkspace>>, frame: Option<Res<Frame>>) {
    let (Some(_), Some(frame)) = (pending, frame) else { return };
    for (view, parent) in [(TREE_VIEW, frame.left), (PAGE_VIEW, frame.viewport), (BOARD_VIEW, frame.right)] {
        commands.spawn((
            ViewRoot { view: view.to_owned() },
            crate::view_widgets::project_page::dock_mount(),
            chrome::Ground(Color::NONE),
            ChildOf(parent),
        ));
    }
    commands.remove_resource::<MountWorkspace>();
}

// ── Reading ──────────────────────────────────────────────────────────────────

/// **The trust decision for a style file**, from the person's own store: the same question `blueprint_style` asks. A store that will not read
/// withholds the file, as it does there.
fn decider<'a>(
    store: &'a Result<blueprint_model::trust::TrustStore, String>,
    root: &'a Path,
) -> impl FnMut(&str, &str) -> Result<Decision, String> + 'a {
    move |path, text| match store {
        Ok(store) => store.text_decision(root, path, text),
        Err(e) => Err(e.clone()),
    }
}

/// **Read the tree, the selected page and its board** when the project index says a file the tree reads moved (#501), when the editor changed
/// something ([`DesignView::stale`]) or the project changed, and write the snapshot only when it differs: a settled workspace costs a comparison.
/// There is no clock. The first read is made as soon as there is a project; the first listing after it reads once more if the files differ
/// from what the first read could see (it publishes no message). **A change made elsewhere reaches the page after the index's sweep and
/// debounce, up to about a second [INFERENCE: the index's own numbers, not measured on this workspace].**
#[allow(clippy::too_many_arguments)]
fn read_the_design(
    index: Res<ProjectIndex>,
    project: Option<Res<Project>>,
    state: Option<Res<EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    mut view: ResMut<DesignView>,
) {
    let Some(project) = project else {
        if view.snap != Snapshot::default() {
            view.snap = Snapshot::default();
        }
        return;
    };
    if !view.stale && view.snap.root == project.root {
        let generation = index.generation();
        if generation == view.generation {
            return;
        }
        let Some(listing) = index.snapshot() else { return };
        view.generation = listing.generation;
        if design_fingerprint(&listing, &view.cited) == view.seen {
            return;
        }
    }
    view.stale = false;
    let tree = design::Tree::read(&project.root);
    // **The workspace opens on the game's page**, which is where a style starts and where Create style writes.
    if view.selected.is_none() {
        view.selected = Some(GAME_PAGE.to_owned());
    }
    let Some(selected) = view.selected.clone() else { return };
    let place_path = place_of(&selected).to_owned();

    let places: Vec<PlaceRow> = tree
        .places
        .iter()
        .map(|place| PlaceRow {
            path: place.path.clone(),
            kind: place.kind,
            label: place_label(place),
            problems: DesignView::problems_about(&tree, place).len(),
            topics: place.topics.iter().filter(|t| t.name != design::STYLE_TOPIC).map(|t| (t.name.clone(), t.file.clone())).collect(),
            has_style: place.topic(design::STYLE_TOPIC).is_some(),
        })
        .collect();

    let page = if view.as_agent {
        let store = crate::trusted::load_at(store_root.as_deref(), state.as_deref().and_then(|s| s.trust.file.as_deref()));
        let topic = Some(topic_of(&selected)).filter(|t| *t != design::STYLE_TOPIC);
        match style::compose_place(&tree, &place_path, topic, &mut decider(&store, &project.root)) {
            Some(Ok(answer)) => Page::Agent(answer.text),
            Some(Err(why)) => Page::Unread(why),
            None => Page::Missing,
        }
    } else {
        match tree.text(&selected) {
            Some(text) => Page::written(text),
            None => {
                let full = project.root.join(&selected);
                if !full.is_file() {
                    Page::Missing
                } else {
                    let why = tree
                        .problems
                        .iter()
                        .find(|p| p.where_.as_ref().and_then(|w| w.file.as_deref()) == Some(selected.as_str()))
                        .map(|p| p.line())
                        .unwrap_or_else(|| format!("`{selected}` could not be read whole"));
                    Page::Unread(why)
                }
            }
        }
    };

    let problems = tree.place(&place_path).map(|place| DesignView::problems_about(&tree, place)).unwrap_or_default();
    let (board, board_error) = match Board::of_place(&project.root, &place_path) {
        Ok(read) => {
            let rows = read
                .pictures
                .iter()
                .map(|e| BoardRow {
                    path: e.path.clone(),
                    caption: e.caption.clone(),
                    licence: e.licence.clone(),
                    restricted: e.restricted,
                    missing: !project.root.join(&e.path).is_file(),
                    uncaptioned: e.is_uncaptioned(),
                })
                .collect();
            (rows, None)
        }
        Err(why) => (Vec::new(), Some(why)),
    };
    let offered = if tree.place(&place_path).is_some() { crate::design_templates::topics_offered(&tree, &place_path) } else { Vec::new() };
    let mut cited: Vec<String> = tree
        .places
        .iter()
        .flat_map(|place| place.topics.iter())
        .flat_map(|topic| tree.pictures_of(&topic.file))
        .filter_map(|picture| picture.file)
        .chain(board.iter().map(|row| row.path.clone()))
        .collect();
    cited.sort();
    cited.dedup();
    match index.snapshot() {
        Some(listing) => {
            view.generation = listing.generation;
            view.seen = design_fingerprint(&listing, &cited);
        }
        None => {
            view.generation = 0;
            view.seen = Vec::new();
        }
    }
    view.cited = cited;
    let snap = Snapshot { root: project.root.clone(), places, page, problems, board, board_error, offered };
    if view.snap != snap {
        view.snap = snap;
    }
}

// ── The tree ─────────────────────────────────────────────────────────────────

/// **The rows of the tree**: each place with its topics and then its places below it, every node with children open.
fn nodes_of(places: &[PlaceRow], names: &mut HashMap<u64, String>, words: &Words) -> Vec<TreeNode> {
    fn build(place: &PlaceRow, places: &[PlaceRow], names: &mut HashMap<u64, String>, words: &Words) -> TreeNode {
        let page = format!("{}/{}.{}", place.path, design::STYLE_TOPIC, design::MARKDOWN_EXT);
        let key = files::key_of(&place.path);
        names.insert(key, page);
        let label = match place.problems {
            0 => place.label.clone(),
            1 => words.format(ONE_PROBLEM_WORD, &[("label", &place.label)]),
            n => words.format(N_PROBLEMS_WORD, &[("label", &place.label), ("count", &n.to_string())]),
        };
        let mut children: Vec<TreeNode> = place
            .topics
            .iter()
            .map(|(name, file)| {
                let key = files::key_of(file);
                names.insert(key, file.clone());
                TreeNode::new(key, name.clone())
            })
            .collect();
        children.extend(places.iter().filter(|p| parent_of(&p.path) == Some(place.path.as_str())).map(|child| build(child, places, names, words)));
        let node = TreeNode::new(key, label);
        // **Every node is expanded, a leaf included**: a leaf that gains its first child (the game after its first New topic) must show it, and `open_keys` only holds nodes that were open.
        node.expanded().children(children)
    }
    places.iter().filter(|p| p.kind == PlaceKind::Game).map(|game| build(game, places, names, words)).collect()
}

/// **Keep the tree's rows and its selection true** to the snapshot.
fn keep_the_tree(view: Res<DesignView>, words: Res<Words>, mut trees: Query<(Entity, &mut Table, &mut DesignTree)>, mut commands: Commands) {
    let Ok((entity, mut table, mut tree)) = trees.single_mut() else { return };
    if tree.drawn.as_ref() != Some(&view.snap.places) && !view.snap.places.is_empty() {
        let mut names = HashMap::new();
        let nodes = nodes_of(&view.snap.places, &mut names, &words);
        if let Some(rows) = table.source_mut::<bevy_gooey::Tree>() {
            let open = rows.open_keys();
            let known: Vec<u64> = tree.names.keys().copied().collect();
            rows.set_nodes(nodes);
            // A node the person had closed stays closed; one that is new is open.
            for key in known {
                if !open.contains(&key) {
                    rows.set_open(key, false);
                }
            }
        }
        tree.names = names;
        tree.drawn = Some(view.snap.places.clone());
        tree.selected = None;
    }
    let want = view.selected.as_deref().map(|page| {
        let place = place_of(page);
        if topic_of(page) == design::STYLE_TOPIC { files::key_of(place) } else { files::key_of(page) }
    });
    if want != tree.selected {
        tree.selected = want;
        match want {
            Some(key) if tree.names.contains_key(&key) => {
                commands.entity(entity).insert(TableSelection::of(key));
            }
            _ => {
                commands.entity(entity).insert(TableSelection::default());
            }
        }
    }
}

/// **A click in the tree selects the page of the row**: a place's `style.md`, or the topic.
pub(crate) fn on_tree_pick(picked: On<ValueChange<TableSelection>>, trees: Query<&DesignTree>, mut commands: Commands) {
    let Some(key) = picked.value.iter().next() else { return };
    let Ok(tree) = trees.single() else { return };
    let Some(page) = tree.names.get(&key).cloned() else { return };
    commands.queue(move |world: &mut World| show_file(world, &page, None));
}

// ── Selecting a page ─────────────────────────────────────────────────────────

/// **Show a page of the game's style**: the one way a page is selected (see the module note). Asks for the Design workspace when it is not the
/// one open, as `crosslinks::open_in_files` asks for the Files workspace.
pub fn show_file(world: &mut World, rel: &str, line: Option<usize>) {
    if let Some(mut view) = world.get_resource_mut::<DesignView>() {
        view.select(rel, line);
    }
    let here = world.get_resource::<Workspace>().copied();
    if here == Some(Workspace::Design) {
        return;
    }
    let Some(mut state) = world.get_resource_mut::<EditorState>() else { return };
    if state.door_request.is_none() && !state.leaving {
        state.door_request = Some(crate::editor::DoorRequest { workspace: Workspace::Design, tab: None });
    } else {
        state.status.problem(crate::editor::LEAVING_QUESTION_REFUSAL.to_owned());
    }
}

// ── The header ───────────────────────────────────────────────────────────────

/// **The word `text` says**, with `args` put in place: the one place the status line's sentences are read from the words.
fn say(world: &World, word: Word, args: &[(&str, &str)]) -> String {
    world.get_resource::<Words>().map_or_else(|| word.0.to_owned(), |words| words.format(word, args))
}

/// **A press on one of the header's buttons** (`design_page_act`): the action is the verb's `action` argument, as the variant's name or `{"NewTopic": topic}`.
fn act(call: In<ViewCall>, mut commands: Commands) -> Result<(), String> {
    let action = call.0.args.get("action").cloned().ok_or("design_page_act needs an `action`")?;
    let action: DesignAction = serde_json::from_value(action).map_err(|e| format!("design_page_act: `action` is not a header action ({e})"))?;
    commands.queue(move |world: &mut World| run_action(world, action));
    Ok(())
}

/// **The toggle shows the page as an agent reads it, or the file** (`design_page_as_agent`).
fn as_agent_changed(call: In<ViewCall>, mut view: ResMut<DesignView>) -> Result<(), String> {
    let on = call.0.args.get("value").and_then(Value::as_bool).ok_or("design_page_as_agent needs a boolean `value`")?;
    if view.as_agent == on {
        return Ok(());
    }
    view.as_agent = on;
    // The chain is composed for the place; the file editor holds one file, so Edit is left.
    if on {
        view.editing = false;
    }
    view.stale = true;
    Ok(())
}

/// **Carry out a header button.** A refusal is the sentence on the status line, never a silent no-op.
fn run_action(world: &mut World, action: DesignAction) {
    let Some(project) = world.get_resource::<Project>().cloned() else { return };
    let Some(selected) = world.get_resource::<DesignView>().and_then(|v| v.selected.clone()) else { return };
    let said = match action {
        DesignAction::Edit => match files::hold_for_editing(world, &selected) {
            Ok(()) => {
                if let Some(mut view) = world.get_resource_mut::<DesignView>() {
                    view.editing = true;
                    view.stale = true;
                }
                None
            }
            Err(why) => Some(Err(say(world, NOT_OPENED_WORD, &[("why", &why)]))),
        },
        DesignAction::Done => {
            let saved = world.resource_scope(|_, mut files: Mut<Files>| files::save_file(&mut files, &project.root, &selected));
            match saved {
                Ok(()) => {
                    if let Some(mut view) = world.get_resource_mut::<DesignView>() {
                        view.editing = false;
                        view.stale = true;
                    }
                    Some(Ok(say(world, SAVED_WORD, &[("rel", &selected)])))
                }
                Err(why) => Some(Err(say(world, NOT_SAVED_WORD, &[("why", &why)]))),
            }
        }
        DesignAction::Reload | DesignAction::KeepMine => {
            if let Some(mut files) = world.get_resource_mut::<Files>()
                && let Some(file) = files.get_mut(&selected)
                && let Some(theirs) = file.external.take()
            {
                if action == DesignAction::Reload {
                    file.text = theirs.clone();
                    file.disk = theirs;
                    file.pushed += 1;
                } else {
                    file.disk = theirs;
                }
            }
            None
        }
        DesignAction::NewTopicMenu => {
            if let Some(mut view) = world.get_resource_mut::<DesignView>() {
                view.topic_menu = !view.topic_menu;
            }
            None
        }
        DesignAction::CreateStyle => {
            let place = place_of(&selected).to_owned();
            let name = if place == design::DESIGN_DIR {
                project.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "The game".to_owned())
            } else {
                place.rsplit('/').next().unwrap_or(&place).to_owned()
            };
            Some(write_and_show(world, &project, crate::design_templates::write_style(&project.root, &place, &name)))
        }
        DesignAction::NewTopic(topic) => {
            let place = place_of(&selected).to_owned();
            let name = if place == design::DESIGN_DIR { "The game".to_owned() } else { place.rsplit('/').next().unwrap_or(&place).to_owned() };
            let written = crate::design_templates::create_topic(&project.root, &place, &topic, &name);
            if let Some(mut view) = world.get_resource_mut::<DesignView>() {
                view.topic_menu = false;
            }
            Some(write_and_show(world, &project, written))
        }
    };
    if let (Some(said), Some(mut state)) = (said, world.get_resource_mut::<EditorState>()) {
        match said {
            Ok(note) => state.status.note(note),
            Err(why) => state.status.problem(why),
        }
    }
}

/// **A page the editor wrote from a template is the person's own act**, so it is allowed (the text is the editor's own, as the wizard's is) and
/// shown. `Err` is the refusal's sentence.
fn write_and_show(world: &mut World, project: &Project, written: Result<PathBuf, String>) -> Result<String, String> {
    let file = written?;
    let rel = file.strip_prefix(&project.root).map(|p| p.to_string_lossy().replace('\\', "/")).map_err(|_| say(world, NOT_INSIDE_WORD, &[("path", &file.display().to_string())]))?;
    let store_root = world.get_resource::<crate::trusted::StoreRoot>().cloned();
    let trust_file = world.get_resource::<EditorState>().and_then(|s| s.trust.file.clone());
    // **A grant that could not be written is said, on screen**: the page is written and shown, and blueprint_style will ask before it serves it.
    let granted = crate::design_templates::grant_file(&project.root, &rel, store_root.as_ref(), trust_file.as_deref());
    if let Some(mut view) = world.get_resource_mut::<DesignView>() {
        view.select(&rel, None);
    }
    if let Err(why) = granted {
        return Err(say(world, WROTE_NOT_ALLOWED_WORD, &[("rel", &rel), ("why", &why)]));
    }
    Ok(say(world, WROTE_WORD, &[("rel", &rel)]))
}

// ── The page ─────────────────────────────────────────────────────────────────

/// What the page column's body was last drawn from: the page (not while Edit holds the file), the selected file, Edit and the project.
type BodyKey = (Page, Option<String>, bool, PathBuf);

/// **What the body was last drawn from**, and how many times it has been drawn: the `epoch` is the key of the body in the view, so a page that changed, another page
/// or Edit entered draws the body again (scrolled to the top) and a quiet frame does not.
#[derive(Default)]
struct BodyEpoch {
    drawn: Option<BodyKey>,
    epoch: u64,
}

/// The mark a file with unsaved typing carries after its path.
const DIRTY_MARK: &str = "  \u{25CF}";

/// **What the page column says** (`design_page_state`): its header (the path, which buttons there are, the topics on offer, the problems about the place, the question a
/// changed file asks) and the body it shows, with the sentence it says when there is no page to draw.
fn page_state(view: Res<DesignView>, files: Res<Files>, words: Res<Words>, mut seen: Local<BodyEpoch>) -> Value {
    let selected = view.selected.clone();
    let file = selected.as_deref().and_then(|rel| files.get(rel));
    let dirty = file.is_some_and(files::OpenFile::dirty);
    let conflict = file.is_some_and(|f| f.external.is_some());
    let key = (if view.editing { Page::None } else { view.snap.page.clone() }, selected.clone(), view.editing, view.snap.root.clone());
    if seen.drawn.as_ref() != Some(&key) {
        seen.drawn = Some(key);
        seen.epoch += 1;
    }
    let path = format!("{}{}", selected.as_deref().unwrap_or_default(), if dirty { DIRTY_MARK } else { "" });
    let on_style = selected.as_deref().is_some_and(|page| topic_of(page) == design::STYLE_TOPIC);
    let sentence = if view.editing {
        String::new()
    } else {
        match &view.snap.page {
            Page::None => words.text(PICK_A_PLACE_WORD).to_owned(),
            Page::Missing => {
                let place = view.place().and_then(|p| view.snap.places.iter().find(|row| row.path == p));
                let name = place.map_or_else(|| words.text(THIS_PLACE_WORD).to_owned(), |p| p.label.clone());
                words.format(NO_STYLE_WORD, &[("name", &name)])
            }
            Page::Unread(why) => why.clone(),
            _ => String::new(),
        }
    };
    let is_page = !view.editing && view.snap.page.markdown().is_some();
    let offered: Vec<Value> = view.snap.offered.iter().map(|topic| json!({"key": topic, "label": format!("  {topic}  "), "action": {"NewTopic": topic}})).collect();
    let problems: Vec<Value> = view.snap.problems.iter().enumerate().map(|(n, line)| json!({"key": format!("{n}:{line}"), "text": line})).collect();
    json!({
        "label": words.text(ACCESSIBLE_LABEL_WORD),
        "path": path,
        "editing": view.editing,
        "can_edit": !view.editing && !view.as_agent && view.snap.page.is_written(),
        "can_create": matches!(view.snap.page, Page::Missing) && on_style,
        "has_offered": !offered.is_empty(),
        "as_agent": view.as_agent,
        "topic_menu": view.topic_menu && !offered.is_empty(),
        "offered": offered,
        "has_problems": !problems.is_empty(),
        "problems": problems,
        "conflict": conflict && selected.is_some(),
        "conflict_text": selected.as_deref().map(files::conflict_sentence).unwrap_or_default(),
        "bodies": [{
            "epoch": format!("b{}", seen.epoch),
            "is_words": !view.editing && !is_page,
            "words": sentence,
            "is_page": is_page,
            "is_editor": view.editing,
        }],
    })
}

/// **Fill the page** (the `design_page` host widget): the rendered Markdown of a file against the file's own folder, or the agent's reading of the chain against the
/// project's root and only the chain's words, which sit in different folders, each citing its pictures relative to its own, so a picture drawn from here is the missing
/// box; the pictures a served file cites are listed under it as text.
pub(crate) fn fill_the_page(world: &mut World, entity: Entity) {
    let (Some(view), Some(pictures)) = (world.get_resource::<DesignView>(), world.get_resource::<DesignPictures>()) else { return };
    let Some((text, in_its_folder)) = view.snap.page.markdown() else { return };
    let dir = if in_its_folder { view.selected.as_deref().map(place_of).unwrap_or(design::DESIGN_DIR) } else { "" };
    let base = pictures.base(world.get_resource::<AssetServer>(), &view.snap.root, dir);
    let text = text.to_owned();
    if let Ok(mut page) = world.get_entity_mut(entity) {
        page.insert(widgets::page_bundle(&text, base));
    }
}

/// What [`fit_the_pictures_to_the_page`] reads of a picture: its node, the size gooey measured, its role and the two components it writes.
type PageImage = (Entity, &'static bevy_gooey::BoxSize, &'static bevy_gooey::Role, Option<&'static bevy_gooey::AspectBox>, Option<&'static bevy_gooey::Sizing>);

/// **A picture on the page is scaled down to the page, never wider** (#437). gooey draws a picture at its own size up to 40 body text sizes, a fixed box that
/// the column's width does not reach, so a picture wider than the column stood over the scrollbar's rail (and past the page's edge in the smallest
/// window). Each picture becomes gooey's own aspect picture ([`bevy_gooey::Role::AspectImage`]): the size gooey measured is its width and its ratio, and the
/// height follows the width, so it shrinks with the column and does not distort. Its greatest width is the page's laid-out width less [`PAGE_GUTTER_PX`]. Each
/// write is compared first; a page that is not laid out yet (no width) is left alone.
fn fit_the_pictures_to_the_page(
    mut commands: Commands,
    pages: Query<&ComputedNode, With<DesignPage>>,
    pictures: Query<PageImage, (With<MarkdownPicture>, With<ImageNode>)>,
) {
    let Ok(page) = pages.single() else { return };
    let width = page.size().x * page.inverse_scale_factor();
    if width <= PAGE_GUTTER_PX {
        return;
    }
    let widest = width - PAGE_GUTTER_PX;
    for (picture, size, role, aspect, sizing) in &pictures {
        if size.0.x <= 0.0 || size.0.y <= 0.0 {
            continue;
        }
        let want_aspect = bevy_gooey::AspectBox { width: size.0.x, ratio: size.0.x / size.0.y };
        let want_sizing = bevy_gooey::Sizing { max_width: Some(bevy_gooey::Extent::Px(widest)), ..default() };
        if !matches!(role, bevy_gooey::Role::AspectImage) {
            commands.entity(picture).insert(bevy_gooey::Role::AspectImage);
        }
        if aspect != Some(&want_aspect) {
            commands.entity(picture).insert(want_aspect);
        }
        if sizing != Some(&want_sizing) {
            commands.entity(picture).insert(want_sizing);
        }
    }
}

/// **A link in the page**: another design file opens here, any other project file goes through the cross-links, a web link asks first.
pub(crate) fn on_link(link: On<MarkdownLink>, view: Res<DesignView>, mut commands: Commands) {
    use bevy_gooey::markdown::LinkKind;
    match link.kind {
        // gooey scrolls the page to the heading itself.
        LinkKind::Anchor => {}
        LinkKind::Web => {
            let address = link.dest.clone();
            commands.queue(move |world: &mut World| ask_about_an_address(world, address));
        }
        LinkKind::Relative => {
            let dir = view.selected.as_deref().map(place_of).unwrap_or(design::DESIGN_DIR).to_owned();
            let target = link.dest.split(['#', '?']).next().unwrap_or("").to_owned();
            commands.queue(move |world: &mut World| {
                // Joined onto the page's folder and folded, so a path that climbs out of the project is refused rather than followed.
                match bevy_gooey::markdown::resolve("", &format!("{dir}/{target}")) {
                    Ok(rel) if is_page(&rel) => show_file(world, &rel, None),
                    Ok(rel) => crate::crosslinks::open_in_files(world, &rel, None),
                    // **A fixed sentence**: the destination is the page's text, and the status line reaches an agent through blueprint_state.
                    Err(_) => {
                        let said = say(world, LINK_LEAVES_WORD, &[]);
                        if let Some(mut state) = world.get_resource_mut::<EditorState>() {
                            state.status.problem(said);
                        }
                    }
                }
            });
        }
    }
}

/// **Ask the person before the system browser starts**: a page is the project's text, and a cloned project's link is not the person's choice.
fn ask_about_an_address(world: &mut World, address: String) {
    // **Only http and https are asked about**: gooey calls any `scheme:` a web link, and the opener would hand `file:`, `smb:`, `mailto:` or a
    // custom handler to the system. A fixed sentence says so; the address is the page's text and goes nowhere an agent reads.
    if !is_web_address(&address) {
        let said = say(world, LINK_NOT_WEB_WORD, &[]);
        if let Some(mut state) = world.get_resource_mut::<EditorState>() {
            state.status.problem(said);
        }
        return;
    }
    let (title, yes, no) = (say(world, OPEN_ADDRESS_TITLE_WORD, &[]), say(world, OPEN_ADDRESS_YES_WORD, &[]), say(world, OPEN_ADDRESS_NO_WORD, &[]));
    let asked = {
        let Some(mut confirm) = world.get_resource_mut::<crate::confirm::Confirm>() else { return };
        confirm.ask(crate::confirm::Asked::OpenAddress, title, address.clone(), yes, no);
        confirm.asking(crate::confirm::Asked::OpenAddress)
    };
    if asked && let Some(mut view) = world.get_resource_mut::<DesignView>() {
        view.asked_address = Some(address);
    }
}

/// **Whether an address is one the editor asks to open**: `http://` or `https://`, in either case, and nothing else.
pub fn is_web_address(address: &str) -> bool {
    let lower = address.trim_start().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// **Whether a picture's own header says it is small enough to decode** ([`PICTURE_MAX_PIXELS`]). A header that does not read is refused too.
fn within_the_pixel_cap(name: &str, bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(blueprint_model::image_header::HEAD)];
    blueprint_model::image_header::read(name, head).is_ok_and(|h| u64::from(h.width) * u64::from(h.height) <= PICTURE_MAX_PIXELS)
}

/// **The answer to the address question**: Open starts the browser (or records the address when this run opens none), and anything else drops it.
fn take_the_address_answer(mut commands: Commands, view: Res<DesignView>, confirm: Option<ResMut<crate::confirm::Confirm>>) {
    let (Some(mut confirm), true) = (confirm, view.asked_address.is_some()) else { return };
    let Some(yes) = confirm.answer(crate::confirm::Asked::OpenAddress) else { return };
    commands.queue(move |world: &mut World| {
        let address = world.get_resource_mut::<DesignView>().and_then(|mut v| v.asked_address.take());
        if let (true, Some(address)) = (yes, address) {
            crate::app_verbs::open_link(world, &address);
        }
    });
}

// ── The board ────────────────────────────────────────────────────────────────

/// What the board was last drawn from: the project, the place, the rows, why they would not read, and the lit card.
type BoardKey = (PathBuf, Option<String>, Vec<BoardRow>, Option<String>, Option<String>);

/// **What the board's grid was last drawn from**, and how many times it has been drawn: the `epoch` is the key of the grid in the view, so a changed board, a
/// lit card or a place that moved draws the grid again and a quiet frame does not.
#[derive(Default)]
struct BoardEpoch {
    drawn: Option<BoardKey>,
    epoch: u64,
}

/// **What the board panel says** (`design_board_state`): why the board would not read, or that it is empty, or the one grid to draw.
fn board_state(view: Res<DesignView>, mut seen: Local<BoardEpoch>) -> Value {
    let key = (view.snap.root.clone(), view.place().map(str::to_owned), view.snap.board.clone(), view.snap.board_error.clone(), view.card.clone());
    if seen.drawn.as_ref() != Some(&key) {
        seen.drawn = Some(key);
        seen.epoch += 1;
    }
    let why = view.snap.board_error.clone();
    let has_cards = why.is_none() && !view.snap.board.is_empty();
    json!({
        "has_why": why.is_some(),
        "why": why.clone().unwrap_or_default(),
        "is_empty": why.is_none() && view.snap.board.is_empty(),
        "has_cards": has_cards,
        "grids": [{"epoch": format!("e{}", seen.epoch)}],
    })
}

/// **Fill the board's card grid** (the `design_cards` host widget): a card to each picture with its caption, its licence line, *Restricted* and *Missing on this machine*.
pub(crate) fn fill_the_cards(world: &mut World, entity: Entity) {
    let (Some(view), Some(words)) = (world.get_resource::<DesignView>(), world.get_resource::<Words>()) else { return };
    let pictures = world.get_resource::<DesignPictures>().cloned().unwrap_or_default();
    let server = world.get_resource::<AssetServer>();
    let cards: Vec<Card> = view
        .snap
        .board
        .iter()
        .map(|row| {
            let mut card = Card::new(row.caption.clone());
            if !row.missing
                && let Some(server) = server
                && let Some(image) = pictures.load(server, &view.snap.root, &row.path)
            {
                card = card.image(image);
            }
            card = card.line(row.licence.clone().unwrap_or_else(|| words.text(NO_LICENCE_WORD).to_owned()));
            if row.restricted {
                card = card.line(words.text(RESTRICTED_WORD));
            }
            if row.missing {
                card = card.line(words.text(MISSING_WORD));
            }
            card
        })
        .collect();
    let paths: Vec<String> = view.snap.board.iter().map(|r| r.path.clone()).collect();
    let lit = view.card.as_ref().and_then(|c| paths.iter().position(|p| p == c));
    if let Ok(mut grid) = world.get_entity_mut(entity) {
        grid.insert(widgets::cards_bundle(cards, paths, lit));
    }
}

/// **Choosing a card scrolls the page to its picture's first citation.**
pub(crate) fn on_card_chosen(change: On<ValueChange<usize>>, grids: Query<&DesignCards>, mut view: ResMut<DesignView>) {
    if !change.is_final {
        return;
    }
    let Ok(cards) = grids.get(change.source) else { return };
    let Some(path) = cards.0.get(change.value).cloned() else { return };
    let Some(selected) = view.selected.clone() else { return };
    let Some(text) = view.snap.page.written_text().map(str::to_owned) else { return };
    view.card = Some(path.clone());
    view.scroll_to_picture = design::pictures(&text, &selected).iter().position(|p| p.file.as_deref() == Some(path.as_str()));
}

/// **A picture of the page takes a click**, which gooey's `image_box` does not (it sets `Pickable::IGNORE`, as every picture in that crate does).
fn make_the_pictures_clickable(added: Query<Entity, Added<MarkdownPicture>>, mut commands: Commands) {
    for picture in &added {
        commands.entity(picture).insert(Pickable::default());
    }
}

/// **A click on a picture of the page lights its card.**
fn on_picture_click(click: On<PointerClick>, pictures: Query<&MarkdownPicture>, mut commands: Commands) {
    let Ok(picture) = pictures.get(click.entity) else { return };
    let index = picture.index();
    commands.queue(move |world: &mut World| pick_picture(world, index));
}

/// **Light the card of the page's `index`th picture**, and leave the page where it is. A picture that is not on the board lights none.
pub fn pick_picture(world: &mut World, index: usize) {
    let Some(mut view) = world.get_resource_mut::<DesignView>() else { return };
    let (Some(selected), Some(text)) = (view.selected.clone(), view.snap.page.written_text().map(str::to_owned)) else { return };
    let cited = design::pictures(&text, &selected).get(index).and_then(|p| p.file.clone());
    view.card = cited.filter(|path| view.snap.board.iter().any(|row| &row.path == path));
}

/// **Scroll the page**: to the picture a card was chosen for, and to the heading a reveal's line is under. Waits for the page to have been built
/// and laid out, then asks once.
#[allow(clippy::too_many_arguments)]
fn scroll_the_page(
    mut commands: Commands,
    mut view: ResMut<DesignView>,
    pages: Query<(Entity, &MarkdownView, &MarkdownOutline)>,
    viewports: Query<(&ChildOf, &ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<MarkdownViewport>>,
    pictures: Query<(&MarkdownPicture, &ComputedNode, &UiGlobalTransform)>,
) {
    let Ok((page, source, outline)) = pages.single() else { return };
    if let Some(line) = view.line
        && !outline.0.is_empty()
    {
        view.line = None;
        // The heading the line is under: the last whose line is not past it, by the position the page's outline lists it at.
        let headings = design::headings(source.source());
        let at = headings.iter().rposition(|h| h.line <= line);
        if let Some(entry) = at.and_then(|at| outline.0.get(at)) {
            commands.trigger(scroll_to_heading(page, entry.id.clone()));
        }
    }
    let Some(index) = view.scroll_to_picture else { return };
    let Some((_, picture_node, picture_at)) = pictures.iter().find(|(p, ..)| p.index() == index) else { return };
    let mut viewports = viewports;
    let Some((_, viewport, viewport_at, mut scroll)) = viewports.iter_mut().find(|(parent, ..)| parent.parent() == page) else { return };
    if picture_node.size().y <= 0.0 || viewport.size().y <= 0.0 {
        return;
    }
    view.scroll_to_picture = None;
    let (scroll_y, max) = chrome::scroll_bounds(viewport);
    let inv = viewport.inverse_scale_factor();
    let picture_top = picture_at.translation.y - picture_node.size().y / 2.0;
    let viewport_top = viewport_at.translation.y - viewport.size().y / 2.0;
    scroll.0.y = (scroll_y + (picture_top - viewport_top) * inv).clamp(0.0, max);
}

// ── A file dropped on the workspace ──────────────────────────────────────────

/// **A picture dropped anywhere in the workspace goes on the selected place's board**, through `board_set`: one log line and one undo step, as
/// the editor's own drop (`editor::drop_to_board`) and an agent's `apply`. A drop has no caption, so it goes on needing one.
fn drop_to_the_selected_board(
    mut drops: MessageReader<bevy::window::FileDragAndDrop>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    view: Res<DesignView>,
    mut state: Option<ResMut<EditorState>>,
    words: Res<Words>,
) {
    for drop in drops.read() {
        let bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } = drop else { continue };
        if crate::add_meshes::is_mesh_file(path_buf) {
            continue;
        }
        let (Some(project), Some(state), Some(place)) = (project.as_deref(), state.as_deref_mut(), view.place()) else { continue };
        let Some(path) = path_buf.to_str() else {
            state.status.problem(words.format(NOT_A_PATH_WORD, &[("path", &path_buf.display().to_string())]));
            continue;
        };
        let params = serde_json::json!({"action": "add", "place": place, "path": path, "caption": board::PENDING_CAPTION});
        let mut ctx = crate::ops::Ctx {
            project: Some(project.clone()),
            open: open.as_deref().cloned(),
            source: crate::ops::Source::Human,
            session: crate::ops::session_id(),
            ..crate::ops::Ctx::default()
        };
        match crate::ops::dispatch(&mut ctx, "board_set", &params) {
            Ok(crate::ops::Applied::Done { outcome, operation_id, .. }) => {
                state.status.note(words.format(DROPPED_WORD, &[("summary", &outcome.summary)]));
                state.record_logged(operation_id, outcome.summary, false);
            }
            Ok(crate::ops::Applied::Refused(e)) | Err(e) => state.status.problem(e.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_a_markdown_file_under_design() {
        assert!(is_page("design/style.md"));
        assert!(is_page("design/levels/m/dialogue.md"));
        assert!(!is_page("design/levels/m/board/fog.png"));
        assert!(!is_page("assets/notes.md"));
        assert!(!is_page("design/../secret.md"));
        assert!(!is_page("design//x.md"));
    }

    #[test]
    fn a_place_is_inside_the_place_the_path_names() {
        assert_eq!(parent_of("design/levels/m"), Some("design"));
        assert_eq!(parent_of("design/regions/r/levels/m"), Some("design/regions/r"));
        assert_eq!(parent_of("design/levels/m/areas/a"), Some("design/levels/m"));
        assert_eq!(parent_of("design"), None);
        assert_eq!(place_of("design/levels/m/style.md"), "design/levels/m");
        assert_eq!(topic_of("design/levels/m/dialogue.md"), "dialogue");
        assert_eq!(topic_of("design/style.md"), "style");
    }
}
