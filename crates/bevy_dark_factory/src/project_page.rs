//! **The project page: a project's maps and kits** (#296) — where a project opened from the home, or named on the command line,
//! lands before an editor door opens. It is the chooser's replacement: `chooser.rs` was a keyboard-first four-column screen, and this
//! is the same job in the window's own gooey widgets, standing in the home's shell (`launcher::spawn_shell`), so the sidebar stays.
//!
//! ```text
//! Projects › my_game
//!   Maps    [+ New map] [bedroom: 10 × 10 m, 4 m tall, 13 pieces placed] …
//!   Kits    prototype · 12 pieces · Default for new pieces     + New kit
//! ```
//!
//! # What it does, by the chooser's own names
//!
//! * **Kit create** and **map create** are the registry's operations (`kit_create`, `map_create`), dispatched with the project's root and no
//!   loaded project: the page is the screen before a door, exactly as the chooser was, and an agent's call and a person's click are one
//!   write. A new map opens at once, as the chooser's name field did.
//! * **Authoring**: the kit marked *Default for new pieces* is `kits.yaml`'s `authoring`, changed by `kit_set_authoring`.
//! * **Delete** asks first, in the one prompt (`confirm.rs`), naming what goes; a kit the project still depends on is refused with the files
//!   that name it ([`crate::catalog::ask_delete_kit`]).
//! * **Bash**: a map's *uses pieces from* is one of the combinations `kits.yaml` declares, chosen when the map is made and changed from its
//!   menu ([`crate::catalog::cycle_bash`]).
//! * **Map info** is on the card: its size in metres, how many pieces stand in it, where its pieces come from and why it will not open.
//! * **An agent's `map_open` and `door_open`** enter the editor from here as from the chooser: `ops_brp` reads this screen as the one a
//!   door is entered from.
//!
//! Every action is a [`PageAction`] message, so a button, a context menu and a test all ask the same way.
//!
//! # Esc goes back, and nothing here quits
//!
//! Esc closes a dialog, and with none open goes back to the grid. Quit is Cmd/Ctrl+Q (`confirm.rs`'s `QuitApp`), never a key a person
//! presses to leave a dialog.
//!
//! # The page is a view (HC-22, #789; `docs/design/hot-chrome.md` C4)
//!
//! What is drawn is `src/views/project_page.yaml` (the body), `project_workspace.yaml` (the Project workspace's panel), `project_form.yaml` (the
//! four dialogs), `project_policy.yaml` (a kit's policy) and the two context-menu overlays `project_map_menu.yaml` and `project_kit_menu.yaml`,
//! with their words in `src/words/project_*.yaml`. This module is what they read and what they call:
//!
//! * **Sources**: `project_page_state` (the project's name, its map and kit items and the guide block), `project_form_state`,
//!   `project_policy_state` and `project_map_menu_state`. Each reads the resources below and answers JSON; a map an agent makes is a new item of a
//!   keyed `for` and the cards that stay are patched in place.
//! * **Verbs**: every button, menu row and field of the views is a verb that writes the [`PageAction`] it always wrote, or the form's field. A verb
//!   is `<view>_<verb>`, because gooey registers a verb under one identifier and the editor scopes it to the view's area.
//! * **Marks**: [`PageBody`], [`MapCard`], [`KitRow`], the guide's parts and the dialogs' fields are the components the tests and the page's
//!   systems find a node by; a view gives them with `mark` and `mark_bind`.
//! * **Host widgets** (`view_widgets::project_page`): a map card's picture (the page panel's one), a context menu's panel (each menu is an overlay
//!   of its own) and the *Uses pieces from* choice (the dialog's one), whose options are the project's.
//!
//! **The pictures.** A card's picture is a texture, so the page keeps what it drew (`PagePictures`, from the same
//! caches the home draws from) and `attach_the_pictures` puts each on the box its card's `project_page_picture` node made.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy::ui::InteractionDisabled;
use bevy_gooey::{Cancel, ContextMenu, ContextTarget, FieldProblem, ViewApp as _, ViewCall, ViewRoot, ViewSet, toast, toast_alert};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::catalog::{self, Catalog, Kit, MapSummary, Pending, PolicyEntry};
use crate::confirm::{Asked, Confirm};
use crate::launcher::{self, HomeContent, Launcher, ProjectPictures, SplashArt};
use crate::project_assets::{self, ProjectRoot};
use crate::project_index::{FileStamp, OutsideFiles, ProjectIndex, Snapshot as Listing};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::workspace::Workspace;
use blueprint_model::trust::{self, TrustStore};

// ── the words ────────────────────────────────────────────────────────────────────────────────────

const OPEN_IN_EDITOR: Word = Word("project_page.open_in_editor(name)");
const NO_KIT: Word = Word("project_page.no_kit(label)");
const NO_MAP: Word = Word("project_page.no_map(name)");
const KIT_UNBOUND: Word = Word("project_page.kit_unbound(label)");
const KIT_WORKSPACE: Word = Word("project_page.kit_workspace(label)");
const MAP_UNREADABLE: Word = Word("project_page.map_unreadable(name,why)");
const REMOVE_ENTRY_TITLE: Word = Word("project_page.remove_entry_title(kit)");
const REMOVE_ENTRY_BODY: Word = Word("project_page.remove_entry_body(shown)");
const REMOVE_IT: Word = Word("project_page.remove_it");
const KEEP_IT: Word = Word("project_page.keep_it");
const DELETE_TITLE_MAP: Word = Word("project_page.delete_title_map(name)");
const DELETE_TITLE_KIT: Word = Word("project_page.delete_title_kit(name)");
const DELETE_BODY_MAP: Word = Word("project_page.delete_body_map");
const DELETE_BODY_KIT: Word = Word("project_page.delete_body_kit");
const DELETE_ACCEPT_MAP: Word = Word("project_page.delete_accept_map(name)");
const DELETE_ACCEPT_KIT: Word = Word("project_page.delete_accept_kit(name)");
const DELETED: Word = Word("project_page.deleted(name)");
const GUIDE_KEPT: Word = Word("project_page.guide_kept");
const GUIDE_SAVED: Word = Word("project_page.guide_saved");
const GUIDE_CHANGED_SAVE: Word = Word("project_page.guide_changed_save(path)");
const GUIDE_MOVED_SAVE: Word = Word("project_page.guide_moved_save(path)");
const GUIDE_SAVE_FIRST: Word = Word("project_page.guide_save_first");
const GUIDE_MOVED_ALLOW: Word = Word("project_page.guide_moved_allow(path)");
const GUIDE_ALLOWED: Word = Word("project_page.guide_allowed");
const GUIDE_TRUSTED: Word = Word("project_page.guide_trusted");
const GUIDE_WROTE: Word = Word("project_page.guide_wrote(path)");
const SAVED_AS: Word = Word("project_form.saved_as(name)");
/// *Every kit*: the first option of a new map's *Uses pieces from* (`view_widgets::project_page`'s `project_page_source_choice`).
pub const EVERY_KIT: Word = Word("project_form.every_kit");
const NAME_HINT: Word = Word("project_form.name_hint");
const NOTE_HINT: Word = Word("project_form.note_hint");
const NOTHING_USABLE: Word = Word("project_form.nothing_usable");
const MAP_TAKEN: Word = Word("project_form.map_taken(name)");
const KIT_TAKEN: Word = Word("project_form.kit_taken(name)");
const ALREADY_ITS_NAME: Word = Word("project_form.already_its_name");
const SIZES_POSITIVE: Word = Word("project_form.sizes_positive");
const NAME_FIRST: Word = Word("project_form.name_first");
const NO_PATH: Word = Word("project_form.no_path");

/// **Every word this module draws through Rust**: the toasts, the questions and the field problems. A view's own words are named by the view.
const REQUIRED_WORDS: &[Word] = &[
    OPEN_IN_EDITOR,
    NO_KIT,
    NO_MAP,
    KIT_UNBOUND,
    KIT_WORKSPACE,
    MAP_UNREADABLE,
    REMOVE_ENTRY_TITLE,
    REMOVE_ENTRY_BODY,
    REMOVE_IT,
    KEEP_IT,
    DELETE_TITLE_MAP,
    DELETE_TITLE_KIT,
    DELETE_BODY_MAP,
    DELETE_BODY_KIT,
    DELETE_ACCEPT_MAP,
    DELETE_ACCEPT_KIT,
    DELETED,
    GUIDE_KEPT,
    GUIDE_SAVED,
    GUIDE_CHANGED_SAVE,
    GUIDE_MOVED_SAVE,
    GUIDE_SAVE_FIRST,
    GUIDE_MOVED_ALLOW,
    GUIDE_ALLOWED,
    GUIDE_TRUSTED,
    GUIDE_WROTE,
    SAVED_AS,
    EVERY_KIT,
    NAME_HINT,
    NOTE_HINT,
    NOTHING_USABLE,
    MAP_TAKEN,
    KIT_TAKEN,
    ALREADY_ITS_NAME,
    SIZES_POSITIVE,
    NAME_FIRST,
    NO_PATH,
    // The words a view draws through a `!Format` (and the plural forms of the ones that count): `tests/every_word_is_drawn_somewhere.rs`
    // reads `!Word` in a view and no other form, so a `!Format` word is named here too, with the arguments its view fills.
    Word("project_page.map_size(width,depth,height)"),
    Word("project_page.pieces_from(bash)"),
    Word("project_page.pieces_placed.one(count)"),
    Word("project_page.pieces_placed.other(count)"),
    Word("project_page.kit_pieces.one(count)"),
    Word("project_page.kit_pieces.other(count)"),
    Word("project_form.map_of(name)"),
    Word("project_policy.title(kit)"),
];

/// The views this module draws, by their file's stem (`src/views/<view>.yaml`).
const PAGE_VIEW: &str = "project_page";
const WORKSPACE_VIEW: &str = "project_workspace";
const FORM_VIEW: &str = "project_form";
const POLICY_VIEW: &str = "project_policy";
const MAP_MENU_VIEW: &str = "project_map_menu";
const KIT_MENU_VIEW: &str = "project_kit_menu";

/// The one message every action of the page goes through.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum PageAction {
    /// Open the map `0` in the Map door.
    OpenMap(String),
    /// Open the kit `0` in the Kit door.
    OpenKit(String),
    /// Ask for the new-map dialog.
    NewMap,
    /// Ask for the new-kit dialog.
    NewKit,
    /// Ask for the rename dialog of the map `0`.
    RenameMap(String),
    /// Ask whether to delete the map `0`.
    DeleteMap(String),
    /// Ask whether to delete the kit `0`.
    DeleteKit(String),
    /// Make the kit `0` the one new work lands in.
    MakeDefault(String),
    /// Change where the map `0` draws its pieces from: the next combination `kits.yaml` declares, or every kit.
    NextSource(String),
    /// Ask for the settings dialog of the map `0`: its size, origin and note.
    MapSettings(String),
    /// Ask for the policy dialog of the kit `0`: what it leaves out and changes.
    KitPolicy(String),
    /// Ask whether to remove `entry` from the policy of the kit `kit`.
    RemovePolicy { kit: String, entry: PolicyEntry },
    /// Back to the home's grid.
    Back,
    /// **The agent guide section** (AG-05, #350). Each is the person's own act on the page, like a trust
    /// grant: **no operation dispatches one**, so no agent can write the guide it is following.
    ///
    /// The area's text changed; held as an unsaved edit until Save.
    GuideEdited(String),
    /// Write the text area's content to the file and grant it.
    SaveGuide,
    /// Throw the unsaved edit away and show the file's text.
    RevertGuide,
    /// A person allows this exact content.
    AllowGuide,
    /// A person trusts the whole project, so every later edit is allowed.
    TrustProject,
    /// Write the template through [`crate::guide_template::write`].
    CreateGuide,
    /// Take the file's text over the unsaved edit.
    ReloadGuide,
    /// Write the unsaved edit over the file's text.
    KeepMyGuide,
}

/// **What the page is showing.** Rebuilt from disk every time the screen is entered, and whenever the project's files change.
#[derive(Resource, Debug)]
pub struct ProjectPage {
    pub root: PathBuf,
    pub catalog: Catalog,
    /// What the question on screen was about, until it is answered.
    pub asking: Option<Pending>,
    /// The policy entry the question on screen is about to remove, with the kit it belongs to, until it is answered.
    asking_policy: Option<(String, PolicyEntry)>,
    /// The cards are out of date: the next frame draws them again.
    pub dirty: bool,
    /// The project's files the page was last drawn from, as an index lists them ([`page_files`]), with `None` before the first listing: the
    /// catalog was read before that listing, so the first one asks for a read once more.
    seen: Option<Vec<(String, FileStamp)>>,
    /// The generation of the index that listing came from, so a frame where nothing moved looks at nothing.
    generation: u64,
    /// **The Agent guide section's held text** (AG-05, #350): the file as it last read, the person's
    /// unsaved edit, and whether somebody else changed the file under it. On the page rather than as a
    /// resource of its own, so a redraw and an action cannot read two different values.
    pub guide: GuidePage,
    /// **Is this the page drawn inside the workbench** (the Project workspace, NV-08, #385), not the screen before a door? There is no
    /// breadcrumb back to the home (the editor has a project open and closing it is Close project), the maps' and kits' *open* go through the
    /// editor's own tabs and workspaces, and a map that is open in the editor is not renamed, changed or deleted from under it.
    pub in_workspace: bool,
    /// **What the guide's text area shows**, as the page last drew: the whole text, or the prefix of whole lines that fits the box. Fixed
    /// between two draws, so a keystroke (which moves [`GuidePage::editing`] and not this) is never written back into the area it came from.
    guide_shown: String,
    /// **Which draw of the guide block this is.** The block is one item of a keyed `for` keyed by this, so a redraw is a new block, with its
    /// text area shown again from [`Self::guide_shown`], as the hand-built page's rebuilt body was. A rebuild that restores what a person
    /// entered from state the host holds ([`GuidePage::editing`]) is the pattern of a live reload: "Live reload recreates the entire UI. If you need
    /// to preserve state or values, store them so the window restores them after recreation." (a web page, home-still document
    /// `c2a8a78f9c0049c170aa21476d491a52`, so no DOI), and a node of a different identity is unmounted and mounted while one of the same
    /// identity is patched (10.4230/lipics.ecoop.2020.12).
    epoch: u64,
}

impl ProjectPage {
    /// The project's folder name: the page's title.
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(|| self.root.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

/// **The files whose change makes the page out of date, as the index lists them**: the maps folder's entries, `kits.yaml`, and each kit's
/// library. `prefix` is where the blueprint folder starts in the listing (`assets/blueprint/` in the open project's index, nothing in the
/// listing of the blueprint folder itself); the paths come back without it, so the two listings compare.
fn page_files(listing: &Listing, prefix: &str) -> Vec<(String, FileStamp)> {
    let from = listing.files.partition_point(|(rel, _)| rel.as_str() < prefix);
    listing.files[from..]
        .iter()
        .take_while(|(rel, _)| rel.starts_with(prefix))
        .filter_map(|(rel, stamp)| {
            let inner = &rel[prefix.len()..];
            let watched = match inner.split_once('/') {
                None => inner == blueprint_model::kits::KITS_FILE,
                Some((dir, rest)) => (dir == catalog::MAPS_DIR && !rest.contains('/')) || rest == blueprint_model::policy::LIBRARY_FILE,
            };
            watched.then(|| (inner.to_owned(), *stamp))
        })
        .collect()
}

/// A dialog's fields. Observers write it; Create reads it.
#[derive(Resource, Debug, Clone, PartialEq)]
struct Form {
    kind: FormKind,
    name: String,
    /// Width, depth and height of a map, in metres.
    metres: [f32; 3],
    /// Where a map's floor starts, in metres (x, y, z).
    origin: [f32; 3],
    /// A map's note.
    note: String,
    /// Which "uses pieces from" is chosen: 0 is every kit, `n` is the project's `n`th bash.
    source: usize,
    /// Whether a new kit becomes the one new work lands in.
    default: bool,
    /// **What the fields held when the dialog opened.** The view shows these and never what has been typed since, so a keystroke is not
    /// written back into the field it came from.
    opened: Opened,
}

/// The values a form's fields start from.
#[derive(Debug, Clone, PartialEq)]
struct Opened {
    name: String,
    metres: [f32; 3],
    origin: [f32; 3],
    note: String,
    default: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum FormKind {
    NewMap,
    NewKit,
    /// Renaming the map of this name.
    RenameMap(String),
    /// Changing the size, origin and note of the map of this name.
    MapSettings(String),
}

impl Form {
    /// A form of `kind` with nothing typed: a new map is ten metres square and four tall, at the world's origin.
    fn new(kind: FormKind, name: String) -> Form {
        Form {
            kind,
            name,
            metres: DEFAULT_METRES,
            origin: [0.0; 3],
            note: String::new(),
            source: 0,
            default: false,
            opened: Opened { name: String::new(), metres: DEFAULT_METRES, origin: [0.0; 3], note: String::new(), default: false },
        }
    }

    /// This form with what its fields hold now as what they start from.
    fn opened(mut self) -> Form {
        self.opened = Opened { name: self.name.clone(), metres: self.metres, origin: self.origin, note: self.note.clone(), default: self.default };
        self
    }
}

/// A new map is ten metres square and four tall, as `Map::default` says.
const DEFAULT_METRES: [f32; 3] = [10.0, 10.0, 4.0];

/// A dialog of the page, which is the mount of its view: Esc, the pad's B and Cancel close it. **Always a dialog's own entity**, one per dialog
/// up: the dialog node (`dialog` in the view) is its only child.
#[derive(Component, Default)]
pub struct PageDialog;
#[derive(Component, Default)]
pub struct NameField;
#[derive(Component, Default)]
pub struct SavedAs;
#[derive(Component, Default)]
pub struct CreateButton;
/// A map size field of the New map and Map settings dialogs: width (0), depth (1) or height (2).
#[derive(Component)]
pub struct SizeField(pub usize);
/// A map origin field of the Map settings dialog: x (0), y (1) or z (2).
#[derive(Component)]
pub struct OriginField(pub usize);
/// The note field of the Map settings dialog.
#[derive(Component, Default)]
pub struct NoteField;
/// The page's body: the breadcrumb and the Maps and Kits sections. `pub` so a test can tell the page apart from the home.
#[derive(Component, Default)]
pub struct PageBody;
#[derive(Component, Default)]
struct MapMenu;
#[derive(Component, Default)]
struct KitMenu;

/// A map card, by the map's name.
#[derive(Component, Deserialize)]
pub struct MapCard(pub String);

/// A kit row, by the kit's label.
#[derive(Component, Deserialize)]
pub struct KitRow(pub String);

/// **The map whose picture a card's box holds**, given by the view's `mark_bind` and read by [`attach_the_pictures`].
#[derive(Component, Deserialize)]
struct MapPictureOf(String);

/// A card that is not a button (a map that will not read) is no context-menu target: its one act is its own Delete.
#[derive(Component, Default)]
struct NoMenu;

// ── the Agent guide section (AG-05, #350) ─────────────────────────────────────────────────────────

/// The Agent guide section of the project page.
#[derive(Component, Default)]
pub struct AgentGuide;
/// The section's status line: `allowed`, `waiting for you` or `missing`.
#[derive(Component, Default)]
pub struct AgentGuideStatus;
/// The section's `text_area`, which holds the file's text and the person's unsaved edits. **Drawn only when
/// the whole guide fits**, so its presence is the field the page can write from.
#[derive(Component, Default)]
pub struct AgentGuideText;

/// **The read-only prefix the section shows when the guide does not fit.** Deliberately not
/// [`AgentGuideText`]: nothing typed into a view of part of the file can be written over the whole of it.
#[derive(Component, Default)]
pub struct AgentGuideShown;
#[derive(Component, Default)]
pub struct AgentGuideSave;
#[derive(Component, Default)]
pub struct AgentGuideRevert;
#[derive(Component, Default)]
pub struct AgentGuideAllow;
#[derive(Component, Default)]
pub struct AgentGuideTrust;
#[derive(Component, Default)]
pub struct AgentGuideCreate;
#[derive(Component, Default)]
pub struct AgentGuideReload;
#[derive(Component, Default)]
pub struct AgentGuideKeepMine;

/// **The row the section's state-dependent buttons are in**: the view's `when`s fill and refill it in place.
#[derive(Component, Default)]
pub struct AgentGuideButtons;

/// **What the Agent guide section is holding, and what it last read.**
///
/// **One resource, so the file, the edit and the answer cannot disagree.** `on_disk` is the text the
/// section last read or wrote; an area whose text is not `on_disk` has unsaved edits, and a file whose
/// text is neither `on_disk` nor the area's is a change from somewhere else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuidePage {
    /// The text the section last read from, or wrote to, the file.
    pub on_disk: String,
    /// The area's text while it has unsaved edits; `None` when it matches the disk.
    pub editing: Option<String>,
    /// **Somebody else changed the file while there were unsaved edits.** The file is not overwritten until
    /// the person chooses Reload or Keep mine.
    pub conflict: bool,
    /// **What the file says and which state it is in**, read from disk each time the page looks.
    pub view: GuideView,
}

impl GuidePage {
    /// Whether the area holds text the file does not.
    pub fn dirty(&self) -> bool {
        self.editing.is_some()
    }
}

/// **The home's page**: the screen before a door opens, when a project is chosen. Added by the home's plugins (`launcher::LauncherPlugin`).
pub struct ProjectPagePlugin;

impl Plugin for ProjectPagePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PageSystemsPlugin>() {
            app.add_plugins(PageSystemsPlugin);
        }
        // **One picture cache for the page's life** (#506): the handles and the remembered misses live
        // across frames, so a card with no picture costs one `stat` and not one per frame.
        app.init_resource::<crate::map_thumbs::MapPictures>();
        app.add_systems(OnEnter(Screen::Project), (launcher::follow_the_splash, build_page, fill_page).chain()).add_systems(
            Update,
            back_on_escape.before(bevy_gooey::GooeySystems::Navigate).before(act).run_if(in_state(Screen::Project)),
        );
    }
}

/// **What the page does wherever it is drawn** (NV-08, #385): its actions, dialogs, guide section and redraws, and the Project workspace's
/// panel. Added by the editor, so the Project workspace draws its page in a build that has no home, and by [`ProjectPagePlugin`] when the
/// editor has not (the order the plugins are added in does not matter). Nothing here needs the home's resources: the splash, the picture
/// cache and the launcher are all optional, so a stepped editor without the home still gets a page.
pub struct PageSystemsPlugin;

impl Plugin for PageSystemsPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure_outside(app);
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(REQUIRED_WORDS);
        register_the_views(app);
        app.add_message::<PageAction>()
            .add_observer(close_the_dialog)
            // **The same page inside the workbench**: spawned when the Project workspace is entered (the frame is rebuilt on every switch,
            // `screen::cross`), and forgotten on the next switch that is not to it.
            .add_systems(
                OnEnter(Screen::Editor),
                (
                    launcher::follow_the_splash,
                    spawn_the_workspace_page.run_if(Workspace::project_is_open).after(crate::chrome::FrameSystems).after(launcher::follow_the_splash),
                    forget_the_workspace_page.run_if(not(Workspace::project_is_open)),
                ),
            )
            .add_systems(
                Update,
                (act, the_guide_section, read_the_guide, answer_the_question, follow_the_files, redraw, show_the_form)
                    .chain()
                    .run_if(page_is_showing)
                    .before(ViewSet::Bind),
            )
            .add_systems(Update, (mount_the_page.after(crate::view_host::sync_views), mount_the_workspace_body, remount_the_page_after_a_reload).chain().before(ViewSet::Bind))
            .add_systems(Update, (give_the_menus, attach_the_pictures, hint_the_fields).after(ViewSet::Bind));
    }
}

/// **Is the page on screen, as the screen before a door or as the Project workspace?** It needs the page it draws: a frame between the switch and the
/// spawn has none, and a system that takes `ResMut<ProjectPage>` panics on a missing resource rather than skipping.
fn page_is_showing(screen: Option<Res<State<Screen>>>, workspace: Option<Res<Workspace>>, page: Option<Res<ProjectPage>>) -> bool {
    page.is_some()
        && match screen.as_deref().map(State::get) {
            Some(Screen::Project) => true,
            Some(Screen::Editor) => workspace.is_some_and(|w| *w == Workspace::Project),
            _ => false,
        }
}

/// The root of the Project workspace's panel, so a test and the layout can name it.
#[derive(Component, Default)]
pub struct WorkspacePage;

/// The scroll list inside the Project workspace's panel, which the page's own view is mounted in.
#[derive(Component, Default)]
struct WorkspaceScroll;

// ── the views' marks, sources and verbs ──────────────────────────────────────────────────────────

/// **A mark that gives a form field its index** (the width is 0, the depth 1, the height 2): one type each, because a mark is a name and a
/// number is not one.
macro_rules! axis_marks {
    ($($mark:ident, $hook:ident, $field:ident, $axis:literal;)*) => {$(
        #[derive(Component, Default)]
        #[component(on_add = $hook)]
        struct $mark;

        fn $hook(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
            world.commands().entity(entity).insert($field($axis));
        }
    )*};
}

axis_marks! {
    WidthField, give_the_width, SizeField, 0;
    DepthField, give_the_depth, SizeField, 1;
    HeightField, give_the_height, SizeField, 2;
    OriginXField, give_the_origin_x, OriginField, 0;
    OriginYField, give_the_origin_y, OriginField, 1;
    OriginZField, give_the_origin_z, OriginField, 2;
}

/// **Register what the page's views name**: their marks, sources and verbs, each by the id the view writes.
fn register_the_views(app: &mut App) {
    app.view_mark::<PageBody>("project_page_body")
        .view_mark::<MapMenu>("project_page_map_menu")
        .view_mark::<KitMenu>("project_page_kit_menu")
        .view_mark::<AgentGuide>("project_page_guide")
        .view_mark::<AgentGuideStatus>("project_page_guide_status")
        .view_mark::<AgentGuideText>("project_page_guide_text")
        .view_mark::<AgentGuideShown>("project_page_guide_shown")
        .view_mark::<AgentGuideButtons>("project_page_guide_buttons")
        .view_mark::<AgentGuideCreate>("project_page_guide_create")
        .view_mark::<AgentGuideReload>("project_page_guide_reload")
        .view_mark::<AgentGuideKeepMine>("project_page_guide_keep_mine")
        .view_mark::<AgentGuideAllow>("project_page_guide_allow")
        .view_mark::<AgentGuideTrust>("project_page_guide_trust")
        .view_mark::<AgentGuideSave>("project_page_guide_save")
        .view_mark::<AgentGuideRevert>("project_page_guide_revert")
        .view_mark::<WorkspacePage>("project_workspace_panel")
        .view_mark::<WorkspaceScroll>("project_workspace_scroll")
        .view_mark::<NoMenu>("project_page_no_menu")
        .view_data_mark::<MapCard>("project_page_map_card")
        .view_data_mark::<KitRow>("project_page_kit_row")
        .view_data_mark::<MapPictureOf>("project_page_picture_of")
        .view_mark::<NameField>("project_form_name_field")
        .view_mark::<NoteField>("project_form_note_field")
        .view_mark::<SavedAs>("project_form_saved_as")
        .view_mark::<CreateButton>("project_form_create")
        .view_mark::<bevy_gooey::DefaultButton>("project_form_default_button")
        .view_mark::<WidthField>("project_form_width_field")
        .view_mark::<DepthField>("project_form_depth_field")
        .view_mark::<HeightField>("project_form_height_field")
        .view_mark::<OriginXField>("project_form_origin_x_field")
        .view_mark::<OriginYField>("project_form_origin_y_field")
        .view_mark::<OriginZField>("project_form_origin_z_field");
    app.init_resource::<PagePictures>();
    app.add_view_source("project_page_state", page_state);
    app.add_view_source("project_form_state", form_state);
    app.add_view_source("project_policy_state", policy_state);
    app.add_view_source("project_map_menu_state", map_menu_state);

    // The page's buttons: each writes the action the button wrote before the page was a view.
    macro_rules! action_verb {
        ($app:expr, $id:literal, $action:expr) => {
            $app.add_view_verb($id, |_: In<ViewCall>, mut out: MessageWriter<PageAction>| {
                out.write($action);
                Ok(())
            })
        };
    }
    action_verb!(app, "project_page_back", PageAction::Back);
    action_verb!(app, "project_page_new_map", PageAction::NewMap);
    action_verb!(app, "project_page_new_kit", PageAction::NewKit);
    action_verb!(app, "project_page_guide_create", PageAction::CreateGuide);
    action_verb!(app, "project_page_guide_save", PageAction::SaveGuide);
    action_verb!(app, "project_page_guide_revert", PageAction::RevertGuide);
    action_verb!(app, "project_page_guide_allow", PageAction::AllowGuide);
    action_verb!(app, "project_page_guide_trust", PageAction::TrustProject);
    action_verb!(app, "project_page_guide_reload", PageAction::ReloadGuide);
    action_verb!(app, "project_page_guide_keep_mine", PageAction::KeepMyGuide);
    app.add_view_verb("project_page_open_map", |call: In<ViewCall>, mut out: MessageWriter<PageAction>| {
        out.write(PageAction::OpenMap(text_arg(&call, "name")?));
        Ok(())
    });
    app.add_view_verb("project_page_delete_map", |call: In<ViewCall>, mut out: MessageWriter<PageAction>| {
        out.write(PageAction::DeleteMap(text_arg(&call, "name")?));
        Ok(())
    });
    app.add_view_verb("project_page_open_kit", |call: In<ViewCall>, mut out: MessageWriter<PageAction>| {
        out.write(PageAction::OpenKit(text_arg(&call, "label")?));
        Ok(())
    });
    app.add_view_verb("project_page_guide_edited", |call: In<ViewCall>, mut out: MessageWriter<PageAction>| {
        out.write(PageAction::GuideEdited(value_text(&call)?));
        Ok(())
    });
    // The two context menus: a row names its card or kit row through the context target the menu was opened for.
    app.add_view_verb("project_map_menu_open", on_map_verb(MenuVerb::Open));
    app.add_view_verb("project_map_menu_rename", on_map_verb(MenuVerb::Rename));
    app.add_view_verb("project_map_menu_settings", on_map_verb(MenuVerb::Settings));
    app.add_view_verb("project_map_menu_source", on_map_verb(MenuVerb::Source));
    app.add_view_verb("project_map_menu_delete", on_map_verb(MenuVerb::Delete));
    app.add_view_verb("project_kit_menu_open", on_kit_verb(MenuVerb::Open));
    app.add_view_verb("project_kit_menu_default", on_kit_verb(MenuVerb::MakeDefault));
    app.add_view_verb("project_kit_menu_policy", on_kit_verb(MenuVerb::Policy));
    app.add_view_verb("project_kit_menu_delete", on_kit_verb(MenuVerb::Delete));
    // The form: a field's change is written into the form, and Create and Cancel are its two acts.
    app.add_view_verb("project_form_set_name", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let text = value_text(&call)?;
        form.ok_or_else(no_form)?.name = text;
        Ok(())
    });
    app.add_view_verb("project_form_set_note", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let text = value_text(&call)?;
        form.ok_or_else(no_form)?.note = text;
        Ok(())
    });
    app.add_view_verb("project_form_set_size", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let (axis, value) = (axis_arg(&call)?, value_number(&call)?);
        form.ok_or_else(no_form)?.metres[axis] = value;
        Ok(())
    });
    app.add_view_verb("project_form_set_origin", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let (axis, value) = (axis_arg(&call)?, value_number(&call)?);
        form.ok_or_else(no_form)?.origin[axis] = value;
        Ok(())
    });
    app.add_view_verb("project_form_set_source", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let index = call.args.get("value").and_then(Value::as_u64).ok_or("the choice carried no option")?;
        form.ok_or_else(no_form)?.source = usize::try_from(index).map_err(|e| e.to_string())?;
        Ok(())
    });
    app.add_view_verb("project_form_set_default", |call: In<ViewCall>, form: Option<ResMut<Form>>| {
        let on = call.args.get("value").and_then(Value::as_bool).ok_or("the switch carried no state")?;
        form.ok_or_else(no_form)?.default = on;
        Ok(())
    });
    app.add_view_verb("project_form_cancel", |_: In<ViewCall>, mut commands: Commands, dialogs: Query<Entity, With<PageDialog>>| {
        close(&mut commands, &dialogs);
        Ok(())
    });
    app.add_view_verb(
        "project_form_create",
        |_: In<ViewCall>, mut commands: Commands, form: Option<Res<Form>>, page: Option<ResMut<ProjectPage>>, dialogs: Query<Entity, With<PageDialog>>, words: Res<Words>| {
            let (Some(form), Some(mut page)) = (form, page) else { return Ok(()) };
            match submit(&form, &page) {
                Ok(done) => {
                    close(&mut commands, &dialogs);
                    page.dirty = true;
                    if let Done::OpenMap(name) = done {
                        open_the_map(&mut commands, &page, name);
                    }
                }
                Err(e) => {
                    commands.spawn(toast_alert(e.said(&words)).sticky());
                }
            }
            Ok(())
        },
    );
    // The policy dialog: a row removes its entry after the question, Close shuts it.
    app.add_view_verb("project_policy_remove", |call: In<ViewCall>, shown: Option<Res<PolicyShown>>, mut out: MessageWriter<PageAction>| {
        let n = call.args.get("n").and_then(Value::as_u64).ok_or("the row named no entry")?;
        let shown = shown.ok_or("no policy is open")?;
        let entry = usize::try_from(n).ok().and_then(|n| shown.entries.get(n)).ok_or("that entry is gone")?;
        out.write(PageAction::RemovePolicy { kit: shown.kit.clone(), entry: entry.clone() });
        Ok(())
    });
    app.add_view_verb("project_policy_close", |_: In<ViewCall>, mut commands: Commands, dialogs: Query<Entity, With<PageDialog>>| {
        close(&mut commands, &dialogs);
        Ok(())
    });
}

fn no_form() -> String {
    "no dialog is open to take that".to_owned()
}

/// A verb's text argument, which its node's `bind` or `with` gave.
pub(crate) fn text_arg(call: &ViewCall, key: &str) -> Result<String, String> {
    call.args.get(key).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("the call carried no `{key}`"))
}

/// The text a change carried.
pub(crate) fn value_text(call: &ViewCall) -> Result<String, String> {
    call.args.get("value").and_then(Value::as_str).map(str::to_owned).ok_or_else(|| "the change carried no text".to_owned())
}

/// The number a change carried.
fn value_number(call: &ViewCall) -> Result<f32, String> {
    call.args.get("value").and_then(Value::as_f64).map(|v| v as f32).ok_or_else(|| "the change carried no number".to_owned())
}

/// The index of the field a size or origin change is of: the `with` of its node.
fn axis_arg(call: &ViewCall) -> Result<usize, String> {
    let axis = call.args.get("axis").and_then(Value::as_u64).ok_or("the field named no axis")?;
    usize::try_from(axis).ok().filter(|axis| *axis < 3).ok_or_else(|| format!("there is no axis {axis}"))
}

/// What a context-menu item of a map or a kit does.
#[derive(Clone, Copy)]
enum MenuVerb {
    Open,
    Rename,
    Source,
    Delete,
    MakeDefault,
    Settings,
    Policy,
}

#[allow(clippy::type_complexity)]
fn on_map_verb(verb: MenuVerb) -> impl FnMut(In<ViewCall>, Query<&ChildOf>, Query<&ContextTarget>, Query<&MapCard>, MessageWriter<PageAction>) -> Result<(), String> {
    move |call, parents, targets, cards, mut out| {
        let Some(MapCard(name)) = ContextTarget::of(call.node, &parents, &targets).and_then(|e| cards.get(e).ok()) else { return Ok(()) };
        out.write(match verb {
            MenuVerb::Open => PageAction::OpenMap(name.clone()),
            MenuVerb::Rename => PageAction::RenameMap(name.clone()),
            MenuVerb::Settings => PageAction::MapSettings(name.clone()),
            MenuVerb::Source => PageAction::NextSource(name.clone()),
            MenuVerb::Delete => PageAction::DeleteMap(name.clone()),
            MenuVerb::MakeDefault | MenuVerb::Policy => return Ok(()),
        });
        Ok(())
    }
}

#[allow(clippy::type_complexity)]
fn on_kit_verb(verb: MenuVerb) -> impl FnMut(In<ViewCall>, Query<&ChildOf>, Query<&ContextTarget>, Query<&KitRow>, MessageWriter<PageAction>) -> Result<(), String> {
    move |call, parents, targets, rows, mut out| {
        let Some(KitRow(label)) = ContextTarget::of(call.node, &parents, &targets).and_then(|e| rows.get(e).ok()) else { return Ok(()) };
        out.write(match verb {
            MenuVerb::Open => PageAction::OpenKit(label.clone()),
            MenuVerb::Delete => PageAction::DeleteKit(label.clone()),
            MenuVerb::MakeDefault => PageAction::MakeDefault(label.clone()),
            MenuVerb::Policy => PageAction::KitPolicy(label.clone()),
            MenuVerb::Rename | MenuVerb::Source | MenuVerb::Settings => return Ok(()),
        });
        Ok(())
    }
}

/// **Give each map card and kit row the context menu of its kind**, and a card or row made after the menu (a map an agent just made) the same
/// as one made before it. A card that is no target (a map that will not read) is left as it is.
#[allow(clippy::type_complexity)]
fn give_the_menus(
    mut commands: Commands,
    map_menu: Query<Entity, With<MapMenu>>,
    kit_menu: Query<Entity, With<KitMenu>>,
    cards: Query<(Entity, Option<&ContextMenu>), (With<MapCard>, Without<NoMenu>)>,
    rows: Query<(Entity, Option<&ContextMenu>), With<KitRow>>,
) {
    if let Ok(menu) = map_menu.single() {
        for (card, held) in &cards {
            if held.map(|held| held.0) != Some(menu) {
                commands.entity(card).insert(ContextMenu(menu));
            }
        }
    }
    if let Ok(menu) = kit_menu.single() {
        for (row, held) in &rows {
            if held.map(|held| held.0) != Some(menu) {
                commands.entity(row).insert(ContextMenu(menu));
            }
        }
    }
}

/// **The pictures the page drew**: each map's own, falling back to the project's, which is the one thing that is honestly about the project
/// rather than about one of its maps (#506). Kept so a card whose view node was made after the picture was (a map an agent made, a view that
/// was saved and respawned) still wears it, and so the page mints a texture only when it draws.
#[derive(Resource, Default)]
struct PagePictures {
    maps: HashMap<String, Option<ImageNode>>,
}

impl PagePictures {
    /// The picture of the map `name`, or `None` when it has none and the project has none.
    fn of(&self, name: &str) -> Option<&ImageNode> {
        self.maps.get(name).and_then(Option::as_ref)
    }
}

/// **Draw each map's picture** (#506). It used to be `launcher::project_picture` — the newest portrait in `target/blueprint_thumbs`, which is
/// a *piece* — handed to every card, so a 32 m street was drawn beside whichever chair was baked last. A map's picture is taken at save time
/// (`map_thumbs`), and a map never saved since falls back to the project's picture.
fn draw_pictures(page: &ProjectPage, images: &mut Assets<Image>, splash: Option<(Handle<Image>, Vec2)>, pictures: &mut ProjectPictures, map_pictures: &mut crate::map_thumbs::MapPictures) -> PagePictures {
    let fallback = launcher::project_picture(&page.root, images, splash, pictures);
    let maps = page
        .catalog
        .maps
        .iter()
        .map(|m| {
            // **No crop**: a map's picture is written at the card's own 16:9 by the capture, so the whole image is the band — the crop
            // `project_picture` applies exists because a piece's portrait is square.
            let picture = map_pictures.for_map(images, &page.root, &m.path).map(ImageNode::new);
            (m.name.clone(), picture.or_else(|| fallback.clone()))
        })
        .collect();
    PagePictures { maps }
}

/// **Put each card's picture on the box the view made for it.** Run after the view is patched, so a card made this frame has its box and its
/// map's name; again when the pictures were drawn again.
fn attach_the_pictures(mut commands: Commands, pictures: Res<PagePictures>, boxes: Query<(Entity, &MapPictureOf, Option<&ImageNode>)>, fresh: Query<(), Added<MapPictureOf>>) {
    if !pictures.is_changed() && fresh.is_empty() {
        return;
    }
    for (entity, MapPictureOf(map), held) in &boxes {
        match (pictures.of(map), held) {
            (Some(picture), Some(held)) if held.image == picture.image && held.rect == picture.rect => {}
            (Some(picture), _) => {
                commands.entity(entity).insert(picture.clone());
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<ImageNode>();
            }
            (None, None) => {}
        }
    }
}

/// **The placeholders a text field shows while it is empty**, which are words: the Name field's and the Note field's.
fn hint_the_fields(mut commands: Commands, words: Res<Words>, names: Query<Entity, Added<NameField>>, notes: Query<Entity, Added<NoteField>>) {
    for field in &names {
        commands.entity(field).insert(bevy_gooey::TextHint(words.text(NAME_HINT).to_owned()));
    }
    for field in &notes {
        commands.entity(field).insert(bevy_gooey::TextHint(words.text(NOTE_HINT).to_owned()));
    }
}

// ── the sources ──────────────────────────────────────────────────────────────────────────────────

/// **`project_page_state`**: what the page's view shows.
///
/// ```text
/// { at_home, in_workspace, name,
///   map_items:   [{ key, is_new, is_read, is_unreadable, name, why, width, depth, height, pieces, has_bash, bash, has_picture,
///                   empty_more, empty_last, placed_more, placed_last }],
///   kit_items:   [{ key, is_kit, is_new, label, pieces, is_default }],
///   guide_blocks: [{ key, status, text, shown, create, partial, editable, show_* }] }
/// ```
///
/// A list's `key` is what a card keeps its entity by: a map's name, a kit's label. Every item has every field, so a `when` always has its path.
fn page_state(page: Option<Res<ProjectPage>>, pictures: Res<PagePictures>) -> Value {
    let Some(page) = page else {
        return json!({ "at_home": false, "in_workspace": false, "name": "", "map_items": [], "kit_items": [], "guide_blocks": [] });
    };
    let mut maps = vec![map_item("new", true, "", &MapSummary::Unreadable(String::new()), false)];
    for map in &page.catalog.maps {
        maps.push(map_item(&format!("map:{}", map.name), false, &map.name, &map.summary, pictures.of(&map.name).is_some()));
    }
    let mut kits: Vec<Value> = page
        .catalog
        .kits
        .iter()
        .map(|kit| kit_item(&format!("kit:{}", kit.label), kit, page.catalog.authoring.as_deref() == Some(kit.label.as_str())))
        .collect();
    kits.push(json!({ "key": "new", "is_kit": false, "is_new": true, "label": "", "pieces": 0, "is_default": false }));
    json!({
        "at_home": !page.in_workspace,
        "in_workspace": page.in_workspace,
        "name": page.name(),
        "map_items": maps,
        "kit_items": kits,
        "guide_blocks": [guide_block(&page)],
    })
}

/// How many characters of why a map will not open a card shows.
const WHY_SHOWN_CHARS: usize = 90;

/// One item of the map grid: the *New map* button, or a map's card.
fn map_item(key: &str, is_new: bool, name: &str, summary: &MapSummary, has_picture: bool) -> Value {
    let mut item = json!({
        "key": key, "is_new": is_new, "is_read": false, "is_unreadable": false, "name": name, "why": "",
        "width": "", "depth": "", "height": "", "pieces": 0, "has_bash": false, "bash": "", "has_picture": false,
        "empty_more": false, "empty_last": false, "placed_more": false, "placed_last": false,
    });
    if is_new {
        return item;
    }
    match summary {
        MapSummary::Unreadable(why) => {
            item["is_unreadable"] = json!(true);
            item["why"] = json!(launcher::middle_ellipsis(why, WHY_SHOWN_CHARS));
        }
        MapSummary::Read { placements, stamps, bounds, bash, .. } => {
            let pieces = placements + stamps;
            // A size is said as the numbers print (`10`, `4.5`), so a words file's template is the whole of its wording.
            item["is_read"] = json!(true);
            item["width"] = json!(bounds.0.to_string());
            item["depth"] = json!(bounds.2.to_string());
            item["height"] = json!(bounds.1.to_string());
            item["pieces"] = json!(pieces);
            item["has_bash"] = json!(bash.is_some());
            item["bash"] = json!(bash.clone().unwrap_or_default());
            item["has_picture"] = json!(has_picture);
            // Every line but the last leaves a card line's room below it: the last is the one with nothing after it.
            let last = bash.is_none();
            let empty = pieces == 0;
            item["empty_more"] = json!(empty && !last);
            item["empty_last"] = json!(empty && last);
            item["placed_more"] = json!(!empty && !last);
            item["placed_last"] = json!(!empty && last);
        }
    }
    item
}

/// One item of the kit list.
fn kit_item(key: &str, kit: &Kit, is_default: bool) -> Value {
    json!({ "key": key, "is_kit": true, "is_new": false, "label": kit.label, "pieces": kit.pieces, "is_default": is_default })
}

/// **The guide block**: the status line, and the parts the section's state offers.
///
/// **A file nobody can read is its problem, not an editor**, and a missing one is Create guide. **A partial view is a label, not a field**: nothing
/// typed into a prefix can be written over the whole file, so past what the box holds the section offers no Save, no Allow, no Revert and no Trust.
fn guide_block(page: &ProjectPage) -> Value {
    use crate::agent_guide::GuideState;
    let held = &page.guide;
    let view = &held.view;
    let readable = view.problem.is_none() && view.state != GuideState::Missing;
    let truncated = !fully_shown(&view.text);
    let editable = readable && !truncated;
    let waiting = view.state == GuideState::Waiting;
    let editing = held.editing.is_some();
    json!({
        "key": page.epoch,
        "status": guide_status(view, held.conflict),
        "text": page.guide_shown,
        "shown": page.guide_shown,
        "create": view.problem.is_none() && view.state == GuideState::Missing,
        "partial": readable && truncated,
        "editable": editable,
        // Reload and Keep mine in a conflict; otherwise Save and Revert, with Allow and Trust beside them while the guide is waiting for the
        // person. Allow is offered only while there is no unsaved edit: the edit is text on nobody's disk, and granting it would both allow
        // unread content and drop the edit.
        "show_reload": editable && held.conflict,
        "show_allow": editable && !held.conflict && waiting && !editing,
        "show_trust": editable && !held.conflict && waiting,
        "show_save_waiting": editable && !held.conflict && waiting,
        "show_save": editable && !held.conflict && !waiting,
        "show_revert": editable && !held.conflict,
    })
}

/// **`project_form_state`**: which of the dialog's fields the open kind shows, and what each starts from.
fn form_state(form: Option<Res<Form>>, words: Res<Words>) -> Value {
    let Some(form) = form else {
        return json!({
            "kind_new_map": false, "kind_new_kit": false, "kind_rename": false, "kind_settings": false, "map_name": "",
            "has_name": false, "has_size": false, "has_source": false, "has_origin": false, "has_note": false, "saved_line": "",
            "accept_create": false, "accept_rename": false, "accept_save": false,
            "name": "", "note": "", "width": 0.0, "depth": 0.0, "height": 0.0, "origin_x": 0.0, "origin_y": 0.0, "origin_z": 0.0, "default": false,
        });
    };
    let saved = blueprint_model::naming::to_snake_case(&form.name);
    let saved_line = if saved.is_empty() { String::new() } else { words.format(SAVED_AS, &[("name", saved.as_str())]) };
    let map_name = match &form.kind {
        FormKind::MapSettings(name) => name.clone(),
        _ => String::new(),
    };
    let settings = matches!(form.kind, FormKind::MapSettings(_));
    let new_map = form.kind == FormKind::NewMap;
    json!({
        "kind_new_map": new_map,
        "kind_new_kit": form.kind == FormKind::NewKit,
        "kind_rename": matches!(form.kind, FormKind::RenameMap(_)),
        "kind_settings": settings,
        "map_name": map_name,
        "has_name": !settings,
        "has_size": new_map || settings,
        "has_source": new_map,
        "has_origin": settings,
        "has_note": settings,
        "saved_line": saved_line,
        "accept_create": matches!(form.kind, FormKind::NewMap | FormKind::NewKit),
        "accept_rename": matches!(form.kind, FormKind::RenameMap(_)),
        "accept_save": settings,
        "name": form.opened.name,
        "note": form.opened.note,
        "width": form.opened.metres[0],
        "depth": form.opened.metres[1],
        "height": form.opened.metres[2],
        "origin_x": form.opened.origin[0],
        "origin_y": form.opened.origin[1],
        "origin_z": form.opened.origin[2],
        "default": form.opened.default,
    })
}

/// The policy dialog's kit and its entries, as long as it is up.
#[derive(Resource, Debug)]
struct PolicyShown {
    kit: String,
    entries: Vec<PolicyEntry>,
}

/// **`project_map_menu_state`**: `{ has_bashes }`, whether the project declares combinations of kits for a map to draw its pieces from, which is
/// what *Change where its pieces come from* is offered for.
fn map_menu_state(page: Option<Res<ProjectPage>>) -> Value {
    json!({ "has_bashes": page.is_some_and(|page| !page.catalog.bashes.is_empty()) })
}

/// **`project_policy_state`**: the card's lines, in the order they stand: the title, the sentence for a kit that leaves nothing out, one per entry,
/// and the closing row.
fn policy_state(shown: Option<Res<PolicyShown>>) -> Value {
    let line = |key: String, kind: &str, kit: &str, n: usize, text: &str| {
        json!({
            "key": key, "kit": kit, "n": n, "shown": text,
            "is_title": kind == "title", "is_empty": kind == "empty", "is_entry": kind == "entry", "is_close": kind == "close",
        })
    };
    let Some(shown) = shown else { return json!({ "lines": [] }) };
    let mut lines = vec![line("title".to_owned(), "title", &shown.kit, 0, "")];
    if shown.entries.is_empty() {
        lines.push(line("empty".to_owned(), "empty", &shown.kit, 0, ""));
    }
    for (n, entry) in shown.entries.iter().enumerate() {
        lines.push(line(format!("entry:{n}"), "entry", &shown.kit, n, &entry.shown));
    }
    lines.push(line("close".to_owned(), "close", &shown.kit, 0, ""));
    json!({ "lines": lines })
}

// ── drawing the page ─────────────────────────────────────────────────────────────────────────────

/// **The page, read from disk**: the catalog, the files it was read from and the guide, as the page is first drawn. A catalog that will not
/// read is a page with nothing on it and the problem to say so.
fn read_the_page(root: PathBuf, state: Option<&crate::editor::EditorState>, store_root: Option<&crate::trusted::StoreRoot>, in_workspace: bool) -> (ProjectPage, Option<String>) {
    let (catalog, problem) = match Catalog::scan(&root) {
        Ok(c) => (c, None),
        Err(e) => (Catalog { kits: Vec::new(), maps: Vec::new(), authoring: None, bashes: Vec::new() }, Some(e)),
    };
    // **The guide is read as the page is built**, not a frame later: the section's first draw is what a
    // person sees, and a first draw that said "allowed" about a project with no guide would be a line that
    // is wrong until something else moved.
    let mut page = ProjectPage {
        root,
        catalog,
        asking: None,
        asking_policy: None,
        dirty: false,
        seen: None,
        generation: 0,
        guide: GuidePage::default(),
        in_workspace,
        guide_shown: String::new(),
        epoch: 0,
    };
    let view = agent_guide_view(&page, store_root, state.and_then(|s| s.trust.file.clone()).as_deref());
    page.guide.on_disk = view.text.clone();
    page.guide.view = view;
    page.guide_shown = shown_guide(&page.guide);
    (page, problem)
}

/// **What the guide's text area shows**: the file's text, or the person's unsaved edit over it, and when the guide does not all fit the whole lines that
/// do, never a character cut through the middle of a line — a prefix ending mid-word reads as a damaged file rather than a partial one.
fn shown_guide(held: &GuidePage) -> String {
    let view = &held.view;
    if fully_shown(&view.text) {
        return held.editing.clone().unwrap_or_else(|| view.text.clone());
    }
    view.text
        .lines()
        .scan(0usize, |rows, line| {
            let here = blueprint_model::agent_guide::visual_rows(line, GUIDE_COLUMNS);
            let fits = *rows + here <= GUIDE_ROWS;
            if fits {
                *rows += here;
            }
            Some((line, fits))
        })
        .take_while(|(_, fits)| *fits)
        .map(|(line, _)| format!("{line}\n"))
        .collect()
}

/// **Say the guide's problem as a toast**, as the section did each time it drew with a file nobody can read: the status line says it too.
fn say_the_guide_problem(commands: &mut Commands, page: &ProjectPage) {
    if let Some(problem) = &page.guide.view.problem {
        commands.spawn(toast_alert(problem.clone()));
    }
}

/// **Spawn the project's page into the Project workspace's panel** (NV-08, #385): the view of the panel, in the left dock, and the body in its scroll
/// list ([`mount_the_workspace_body`]). Spawned on demand and not before, for the outliner's reason: its buttons and text boxes are
/// entities the screens that count every button in the world would find on the Map. The splash and the picture cache are the home's and
/// optional: an editor stood up without the home draws the same page, with no splash picture and a cache of its own.
#[allow(clippy::too_many_arguments)]
fn spawn_the_workspace_page(
    mut commands: Commands,
    project: Option<Res<crate::project::Project>>,
    mut images: ResMut<Assets<Image>>,
    splash: Option<Res<SplashArt>>,
    pictures: Option<ResMut<ProjectPictures>>,
    mut map_pictures: Option<ResMut<crate::map_thumbs::MapPictures>>,
    state: Option<Res<crate::editor::EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
) {
    let Some(project) = project else { return };
    let (page, problem) = read_the_page(project.root.clone(), state.as_deref(), store_root.as_deref(), true);
    if let Some(problem) = problem {
        commands.spawn(toast_alert(problem).sticky());
    }
    commands.insert_resource(MountPage::Workspace);
    let mut own_pictures = ProjectPictures::default();
    let mut pictures = pictures;
    let pictures = pictures.as_deref_mut().unwrap_or(&mut own_pictures);
    let mut own_map_pictures = crate::map_thumbs::MapPictures::default();
    let map_pictures = map_pictures.as_deref_mut().unwrap_or(&mut own_map_pictures);
    commands.insert_resource(draw_pictures(&page, &mut images, splash.as_deref().and_then(|s| s.0.clone()), pictures, map_pictures));
    say_the_guide_problem(&mut commands, &page);
    commands.insert_resource(page);
}

/// **Where the page's view is to be mounted, once the views are read.** The home's and the workspace's spawns run in `OnEnter`, which in a stepped
/// editor is before the first `Startup` and so before any view is read (`view_host::sync_views` reads them in `Update`), and gooey builds a
/// `ViewRoot` the frame it is spawned: a root spawned while `ViewDefs` is empty is refused and never built. So the spawn only says where, and
/// [`mount_the_page`] spawns the root in `Update` after the views are read.
#[derive(Resource)]
enum MountPage {
    /// Under the home's content column, once the shell's view has built it.
    Home,
    /// The Project workspace's panel, in the left dock.
    Workspace,
}

/// **Mount the page's view where [`MountPage`] says**, the frame after it is said: the home's body under its content, or the Project workspace's
/// panel in the left dock, which takes the room the hand-built panel did (`full_height`: it grows into what the dock leaves).
fn mount_the_page(
    mut commands: Commands,
    pending: Option<Res<MountPage>>,
    frame: Option<Res<crate::chrome::Frame>>,
    shells: Query<Entity, With<launcher::LauncherRoot>>,
) {
    let Some(pending) = pending else { return };
    match *pending {
        // The page is built the frame it is mounted, so it is mounted under the shell's root at once and moved into the content column the shell's view makes
        // ([`launcher::move_into_the_content`]): waiting for that column would put the page a frame behind the window.
        MountPage::Home => {
            let Ok(shell) = shells.single() else { return };
            mount_the_body(&mut commands, shell, true);
        }
        MountPage::Workspace => {
            let Some(frame) = frame else { return };
            // The mount is the panel's dock entry, so it is a ground of its own kind (`headless::every_panel_and_band_is_ground` reads a dock's
            // direct children): transparent, because the panel inside it is the one that is drawn.
            commands.spawn((ViewRoot { view: WORKSPACE_VIEW.to_owned() }, crate::view_widgets::project_page::dock_mount(), crate::chrome::Ground(Color::NONE), ChildOf(frame.left)));
        }
    }
    commands.remove_resource::<MountPage>();
}

/// **Draw the page again when the shell's file is saved**: the shell's content column is rebuilt and the page that stood in it with it, so the page is mounted
/// once more into the new column. A first mount is not a reload: the page is up by the frame after the column first appears.
fn remount_the_page_after_a_reload(
    mut commands: Commands,
    content: Query<(), Added<HomeContent>>,
    bodies: Query<(), With<PageBody>>,
    pending: Option<Res<MountPage>>,
    screen: Option<Res<State<Screen>>>,
) {
    // A headless app that has no `Screen` state has no page to put back.
    let Some(screen) = screen else {
        return;
    };
    if *screen.get() == Screen::Project && !content.is_empty() && bodies.is_empty() && pending.is_none() {
        commands.insert_resource(MountPage::Home);
    }
}

/// **The page's own view and its two context-menu overlays, under `parent`** (the shell's root, for the home, or the workspace panel's scroll list). A
/// menu is a view of its own, mounted where the hand-built menus stood and taking no room (its panel is absolute and hidden until it is opened).
/// `in_content` is the home's: the roots wait under the shell for [`launcher::InTheContent`] to take them to the content column.
fn mount_the_body(commands: &mut Commands, parent: Entity, in_content: bool) {
    let Ok(mut parent) = commands.get_entity(parent) else { return };
    parent.with_children(|parent| {
        for view in [MAP_MENU_VIEW, KIT_MENU_VIEW] {
            let mut menu = parent.spawn((ViewRoot { view: view.to_owned() }, crate::view_widgets::project_page::menu_mount()));
            if in_content {
                menu.insert(launcher::InTheContent);
            }
        }
        let mut body = parent.spawn(ViewRoot { view: PAGE_VIEW.to_owned() });
        if in_content {
            body.insert(launcher::InTheContent);
        }
    });
}

/// **The page's own view, in the workspace panel's scroll list**, mounted when the list appears.
fn mount_the_workspace_body(mut commands: Commands, scrolls: Query<Entity, Added<WorkspaceScroll>>) {
    for scroll in &scrolls {
        mount_the_body(&mut commands, scroll, false);
    }
}

/// **A page left behind by the Project workspace goes when another workspace is entered**, so nothing reads a stale catalog.
fn forget_the_workspace_page(page: Option<Res<ProjectPage>>, mut commands: Commands) {
    if page.is_some_and(|p| p.in_workspace) {
        commands.remove_resource::<ProjectPage>();
    }
}

fn build_page(
    mut commands: Commands,
    root: Res<ProjectRoot>,
    state: Option<Res<crate::editor::EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
) {
    let Some(root) = root.current() else {
        error!("the project page was entered with no project to show");
        return;
    };
    let (page, problem) = read_the_page(root, state.as_deref(), store_root.as_deref(), false);
    commands.insert_resource(page);
    if let Some(problem) = problem {
        commands.spawn(toast_alert(problem).sticky());
    }
    launcher::spawn_shell(&mut commands, Screen::Project);
}

fn fill_page(
    mut commands: Commands,
    page: Option<Res<ProjectPage>>,
    splash: Res<SplashArt>,
    mut images: ResMut<Assets<Image>>,
    mut pictures: ResMut<ProjectPictures>,
    mut map_pictures: ResMut<crate::map_thumbs::MapPictures>,
) {
    let Some(page) = page else { return };
    commands.insert_resource(draw_pictures(&page, &mut images, splash.0.clone(), &mut pictures, &mut map_pictures));
    say_the_guide_problem(&mut commands, &page);
    commands.insert_resource(MountPage::Home);
}

/// **What the Agent guide section draws**, read from the file and the store on the frame the page redraws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuideView {
    pub state: crate::agent_guide::GuideState,
    /// **A problem that stopped the decision**, shown instead of a guess: a store that will not read, or a
    /// project root that will not resolve. `None` when the store gave an answer.
    pub trouble: Option<String>,
    pub text: String,
    /// The AG-02 problem a guide that cannot be served has, shown instead of the editor.
    pub problem: Option<String>,
}

/// **Read the guide as the section needs it**: the file's text, the state the store gives it, or the
/// problem that stops it being served. A missing file is `Missing`, not a problem.
///
/// **The state is the store's answer, not the section's guess.** The same decision `blueprint/agent_guide`
/// makes is what colours the status line, so a person pressing Allow here and an agent asking are looking
/// at one rule.
pub fn agent_guide_view(page: &ProjectPage, store_root: Option<&crate::trusted::StoreRoot>, trust_file: Option<&Path>) -> GuideView {
    use crate::agent_guide::GuideState;
    let path = crate::agent_guide::project_file(&page.root);
    let text = match blueprint_model::agent_guide::read_layer(blueprint_model::agent_guide::Source::Project, &path) {
        Ok(Some(text)) => text,
        Ok(None) => return GuideView { state: GuideState::Missing, text: String::new(), problem: None, trouble: None },
        Err(problem) => {
            return GuideView { state: GuideState::Waiting, text: String::new(), problem: Some(problem.line()), trouble: None };
        }
    };
    // **`None` is the person's own store** (`crate::trusted::resolve`), as it is for the guide the agent is
    // served — the page and the answer must agree about what is allowed.
    //
    // **A store that will not read is said, not swallowed.** It is not "everything is allowed" (the grant
    // would be a fiction) and it is not silently "waiting for you" either: a person whose store is damaged
    // is the only one who can fix it, and the section is where it is written down.
    let state = match crate::trusted::load_at(store_root, trust_file).and_then(|store| store.guide_decision(&page.root, &text)) {
        Ok(trust::Decision::Trusted(_)) => GuideState::Allowed,
        Ok(trust::Decision::Untrusted) => GuideState::Waiting,
        Err(e) => {
            return GuideView { state: GuideState::Waiting, text, problem: None, trouble: Some(e) };
        }
    };
    GuideView { state, text, problem: None, trouble: None }
}

/// **How many rows the section's `text_area` holds.** gooey's area is fixed-height and clipped; the view's `rows` is this number
/// (`tests/the_project_view_reloads_live.rs` holds the two together).
pub const GUIDE_ROWS: usize = 12;

/// **How many characters wide that area is**, from gooey's own `TEXT_AREA_CHARS` at the pinned revision
/// (`bevy_gooey/src/widgets.rs:185`, `26.0`). It is copied rather than imported because it is private there, and the copy
/// is what [`FULLY_SHOWN_CHARS`] is measured from — the number a person sees in a guide has to match the
/// widget they are typing in.
pub const GUIDE_COLUMNS: usize = 26;

/// **The Agent guide section's status words** (#519), and the section's one place that composes them.
///
/// **One value a line, never two joined by a middle dot.** Each of these read
/// `allowed · .dark_factory/AGENTS.md`: the state and where the file is — two values on one line with a
/// caret between them, which the owner read as *"separate text values in one row. It looks jank."*
/// The state keeps the first line, so a person scanning the section still lands on the word before
/// the path, and every other fact gets a line of its own.
///
/// Public so a test can read the line the section draws without a window, the same way
/// [`crate::follow::LookChip::of`] is read.
///
/// **The sentences here are Rust, not words files, on purpose**: this function and its signature are pinned by
/// `tests/no_row_joins_two_values_with_a_middle_dot.rs`, which calls it with no `Words`, and a changed signature
/// fails the whole editor test binary at compile time.
pub fn guide_status(view: &GuideView, conflict: bool) -> String {
    // **A file nobody can serve says its problem where the state would be**, because "waiting for you" over
    // a file that is too large or not text would be an offer to allow something unusable.
    if let Some(problem) = &view.problem {
        return problem.clone();
    }
    if let Some(trouble) = &view.trouble {
        return format!("{}\n{trouble}", view.state.word());
    }
    let total = view.text.chars().count();
    let rows = blueprint_model::agent_guide::visual_rows(&view.text, GUIDE_COLUMNS);
    if !fully_shown(&view.text) {
        // **Said in the box's own terms**: rows against rows, and the character count as the supporting
        // fact. "The first 312 characters" was true of a file whose *thirteenth line* was the invisible one.
        return format!(
            "{}\n{}\nshowing the first {GUIDE_ROWS} of {rows} lines ({FULLY_SHOWN_CHARS} characters of \
             {total})\nedit the file at {} — nothing here can be saved or allowed until the whole guide \
             fits the box",
            view.state.word(),
            crate::agent_guide::PROJECT_PATH_SHOWN,
            crate::agent_guide::PROJECT_PATH_SHOWN
        );
    }
    if conflict {
        return format!(
            "changed on disk\n{} was changed somewhere else, and your unsaved edits were kept",
            crate::agent_guide::PROJECT_PATH_SHOWN
        );
    }
    format!("{}\n{}", view.state.word(), crate::agent_guide::PROJECT_PATH_SHOWN)
}

/// Esc closes a dialog; with none open and no question up it goes back to the grid. It runs before gooey's own Escape handling, so the Esc
/// that closes a dialog is still a dialog's when this reads it.
fn back_on_escape(keys: Res<ButtonInput<KeyCode>>, dialogs: Query<(), With<PageDialog>>, confirm: Option<Res<Confirm>>, mut out: MessageWriter<PageAction>) {
    if keys.just_pressed(KeyCode::Escape) && dialogs.is_empty() && !confirm.is_some_and(|c| c.is_open()) {
        out.write(PageAction::Back);
    }
}

/// Dispatches one operation the way the chooser did: the project's root and no loaded project, the person as the source, the log line in
/// the project's `oplog.jsonl`. A refusal is the sentence the page shows.
pub(crate) fn from_the_page(root: &Path, operation: &str, params: &serde_json::Value) -> Result<serde_json::Value, String> {
    let mut ctx = crate::ops::Ctx { root: Some(root.to_path_buf()), source: crate::ops::Source::Human, session: "project page".to_owned(), ..crate::ops::Ctx::default() };
    match crate::ops::dispatch(&mut ctx, operation, params) {
        Ok(crate::ops::Applied::Done { outcome, .. }) => Ok(outcome.after.unwrap_or(serde_json::Value::Null)),
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

/// Runs `operation` on the map `name`, which the operation needs loaded with its project, and which it saves.
fn on_the_map(root: &Path, name: &str, operation: &str, params: &serde_json::Value) -> Result<(), String> {
    let project = crate::project::Project::open(root, None)?;
    let open = crate::project::OpenMap::open(&project, name)?;
    let mut ctx = crate::ops::Ctx { root: Some(root.to_path_buf()), project: Some(project), open: Some(open), source: crate::ops::Source::Human, session: "project page".to_owned(), ..crate::ops::Ctx::default() };
    match crate::ops::dispatch(&mut ctx, operation, params) {
        Ok(crate::ops::Applied::Done { .. }) => Ok(()),
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => Err(e.0),
    }
}

/// The action messages, carried out.
#[allow(clippy::too_many_arguments)]
fn act(
    mut commands: Commands,
    mut actions: MessageReader<PageAction>,
    mut page: ResMut<ProjectPage>,
    confirm: Option<ResMut<Confirm>>,
    mut next: ResMut<NextState<Screen>>,
    form: Option<Res<Form>>,
    mut launcher: Option<ResMut<Launcher>>,
    dialogs: Query<Entity, With<PageDialog>>,
    open: Option<Res<crate::project::OpenMap>>,
    words: Res<Words>,
) {
    let mut confirm = confirm;
    for action in actions.read().cloned() {
        // **A map the editor has open is not renamed, changed or deleted from under it** (NV-08, #385): the page inside the workbench is
        // the editor's own, and its open map is held in memory.
        if page.in_workspace
            && let PageAction::RenameMap(name) | PageAction::MapSettings(name) | PageAction::DeleteMap(name) | PageAction::NextSource(name) = &action
            && open.as_ref().is_some_and(|o| &o.map.name == name)
        {
            commands.spawn(toast_alert(words.format(OPEN_IN_EDITOR, &[("name", name)])).sticky());
            continue;
        }
        match action {
            // **The Agent guide's actions are the section's own system's** ([`the_guide_section`]), which
            // reads the same messages with its own cursor. Nothing here touches the guide.
            PageAction::GuideEdited(_)
            | PageAction::SaveGuide
            | PageAction::RevertGuide
            | PageAction::AllowGuide
            | PageAction::TrustProject
            | PageAction::CreateGuide
            | PageAction::ReloadGuide
            | PageAction::KeepMyGuide => {}
            PageAction::Back => {
                // The grid is the project's parent: the page's sidebar entry for it is Projects.
                if let Some(launcher) = launcher.as_mut() {
                    launcher.tab = launcher::HomeTab::Projects;
                }
                next.set(Screen::Launcher);
            }
            PageAction::OpenMap(name) => open_the_map(&mut commands, &page, name),
            PageAction::OpenKit(label) => match page.catalog.kit(&label).map(|k| k.flag.clone()) {
                None => {
                    commands.spawn(toast_alert(words.format(NO_KIT, &[("label", &label)])).sticky());
                }
                Some(None) => {
                    commands.spawn(toast_alert(words.format(KIT_UNBOUND, &[("label", &label)])).sticky());
                }
                // Inside the workbench the kit's pieces are the Kit workspace's, one switch away: the project stays open.
                // It shows every kit the project holds, not this one alone, and the toast says so.
                Some(Some(_)) if page.in_workspace => {
                    let said = words.format(KIT_WORKSPACE, &[("label", &label)]);
                    commands.queue(move |world: &mut World| match crate::screen::cross(world, Workspace::Kit) {
                        Ok(()) => {
                            world.spawn(toast(said));
                        }
                        Err(e) => {
                            world.spawn(toast_alert(e).sticky());
                        }
                    });
                }
                Some(Some(flag)) => {
                    let argv = vec![page.root.display().to_string(), "--door".to_owned(), crate::workspace::Workspace::Kit.label().to_lowercase(), "--kit".to_owned(), flag];
                    commands.queue(move |world: &mut World| {
                        if let Err(e) = project_assets::open_project_argv(world, &argv) {
                            world.spawn(toast_alert(e).sticky());
                        }
                    });
                }
            },
            PageAction::NewMap => open_dialog(&mut commands, Form::new(FormKind::NewMap, String::new()), form.as_deref()),
            PageAction::NewKit => {
                let first = page.catalog.kits.is_empty();
                open_dialog(&mut commands, Form { default: first, ..Form::new(FormKind::NewKit, String::new()) }, form.as_deref());
            }
            PageAction::RenameMap(name) => open_dialog(&mut commands, Form::new(FormKind::RenameMap(name.clone()), name), form.as_deref()),
            PageAction::MapSettings(name) => match page.catalog.map(&name).map(|m| &m.summary) {
                Some(MapSummary::Read { bounds, origin, note, .. }) => {
                    let (width, height, depth) = *bounds;
                    let settings = Form { metres: [width, depth, height], origin: [origin.0, origin.1, origin.2], note: note.clone().unwrap_or_default(), ..Form::new(FormKind::MapSettings(name.clone()), name) };
                    open_dialog(&mut commands, settings, form.as_deref());
                }
                Some(MapSummary::Unreadable(why)) => {
                    commands.spawn(toast_alert(words.format(MAP_UNREADABLE, &[("name", &name), ("why", why)])).sticky());
                }
                None => {
                    commands.spawn(toast_alert(words.format(NO_MAP, &[("name", &name)])).sticky());
                }
            },
            PageAction::KitPolicy(label) => {
                if form.is_some() || !dialogs.is_empty() {
                    continue;
                }
                match page.catalog.kit(&label).ok_or_else(|| words.format(NO_KIT, &[("label", &label)])).and_then(catalog::policy_entries) {
                    Ok(entries) => open_policy_dialog(&mut commands, &label, entries),
                    Err(e) => {
                        commands.spawn(toast_alert(e).sticky());
                    }
                }
            }
            PageAction::RemovePolicy { kit, entry } => {
                for dialog in &dialogs {
                    commands.entity(dialog).despawn();
                }
                commands.remove_resource::<PolicyShown>();
                if let Some(confirm) = confirm.as_deref_mut() {
                    confirm.ask(
                        Asked::DeleteEntry,
                        words.format(REMOVE_ENTRY_TITLE, &[("kit", &kit)]),
                        words.format(REMOVE_ENTRY_BODY, &[("shown", &entry.shown)]),
                        words.text(REMOVE_IT),
                        words.text(KEEP_IT),
                    );
                }
                page.asking_policy = Some((kit, entry));
            }
            PageAction::DeleteMap(name) => {
                let asked = catalog::ask_delete_map(&page.catalog, &name);
                ask_to_delete(&mut commands, &mut page, confirm.as_deref_mut(), &words, asked);
            }
            PageAction::DeleteKit(label) => {
                let asked = catalog::ask_delete_kit(&page.root, &page.catalog, &label);
                ask_to_delete(&mut commands, &mut page, confirm.as_deref_mut(), &words, asked);
            }
            PageAction::MakeDefault(label) => {
                if page.catalog.authoring.as_deref() == Some(label.as_str()) {
                    // Already the one is not a change, and the operation says so by refusing; there is nothing to report.
                    continue;
                }
                match from_the_page(&page.root, "kit_set_authoring", &serde_json::json!({ "kit": label })) {
                    Ok(_) => page.dirty = true,
                    Err(e) => {
                        commands.spawn(toast_alert(e).sticky());
                    }
                }
            }
            PageAction::NextSource(name) => match catalog::cycle_bash(&page.catalog, &name) {
                Ok(_) => page.dirty = true,
                Err(e) => {
                    commands.spawn(toast_alert(e).sticky());
                }
            },
        }
    }
}

/// **Open the map `name`**: from the home, the project is opened on it; from the Project workspace, the project is already open, so the map
/// becomes the live one as a tab does (`session::choose_map`, which asks first about unsaved edits) and the Map workspace is shown.
fn open_the_map(commands: &mut Commands, page: &ProjectPage, name: String) {
    if page.in_workspace {
        commands.queue(move |world: &mut World| {
            // **Whatever the editor has open**: another map is switched to as its tab is (`choose_map`, which asks first when the open map has
            // unsaved edits, and does nothing when this one is already open); an editor with NO map open, as one opened on a kit is, has
            // nothing to ask about and opens this one (`open_map_now`: `choose_map` returns at once with no `OpenMap`).
            let opened = if world.get_resource::<crate::project::OpenMap>().is_some() {
                crate::session::choose_map(world, &name);
                // **A question raised is answered where it was asked**: crossing to the Map workspace now would rebuild the editor's state
                // and take the held request with it, so "Save and go" would go nowhere. The answer opens the map.
                if world.get_resource::<crate::editor::EditorState>().is_some_and(|s| s.map_request.is_some()) {
                    return;
                }
                Ok(())
            } else {
                crate::session::open_map_now(world, &name)
            };
            match opened.and_then(|()| crate::screen::cross(world, Workspace::Map)) {
                Ok(()) => {}
                Err(e) => {
                    world.spawn(toast_alert(e).sticky());
                }
            }
        });
    } else {
        let root = page.root.clone();
        commands.queue(move |world: &mut World| {
            if let Err(e) = project_assets::open_project(world, &root, Some(&name)) {
                world.spawn(toast_alert(e).sticky());
            }
        });
    }
}

/// Raises the delete question for `asked`, or says why it cannot be.
fn ask_to_delete(commands: &mut Commands, page: &mut ProjectPage, confirm: Option<&mut Confirm>, words: &Words, asked: Result<Pending, String>) {
    match asked {
        Err(e) => {
            commands.spawn(toast_alert(e).sticky());
        }
        Ok(pending) => {
            let (title, body, accept) = if pending.kit { (DELETE_TITLE_KIT, DELETE_BODY_KIT, DELETE_ACCEPT_KIT) } else { (DELETE_TITLE_MAP, DELETE_BODY_MAP, DELETE_ACCEPT_MAP) };
            if let Some(confirm) = confirm {
                confirm.ask(
                    Asked::DeleteEntry,
                    words.format(title, &[("name", &pending.name)]),
                    words.text(body),
                    words.format(accept, &[("name", &pending.name)]),
                    words.text(KEEP_IT),
                );
            }
            page.asking = Some(pending);
        }
    }
}

/// The answer to the delete question: the thing it named goes, or nothing does. A policy entry's removal is answered here too, and the
/// policy dialog comes back with what is left.
fn answer_the_question(mut commands: Commands, mut page: ResMut<ProjectPage>, confirm: Option<ResMut<Confirm>>, mut out: MessageWriter<PageAction>, words: Res<Words>) {
    let Some(mut confirm) = confirm else { return };
    let Some(agreed) = confirm.answer(Asked::DeleteEntry) else { return };
    if let Some((label, entry)) = page.asking_policy.take() {
        if agreed {
            let removed = page.catalog.kit(&label).ok_or_else(|| words.format(NO_KIT, &[("label", &label)])).and_then(|kit| catalog::remove_policy_entry(kit, &entry.row));
            if let Err(e) = removed {
                commands.spawn(toast_alert(e).sticky());
            }
        }
        out.write(PageAction::KitPolicy(label));
        return;
    }
    let Some(pending) = page.asking.take() else { return };
    if !agreed {
        return;
    }
    match catalog::delete_entry(&page.root, &pending) {
        Ok(()) => {
            page.dirty = true;
            commands.spawn(toast(words.format(DELETED, &[("name", &pending.name)])));
        }
        Err(e) => {
            commands.spawn(toast_alert(e).sticky());
        }
    }
}

/// **Read the guide from disk** into the page's held state, before it draws.
///
/// **Read when the project index says the guide or the person's trust store moved** (#501), not on a clock: a person editing the guide in
/// their own text editor is the case this section exists for, and a section that showed a stale copy until the maps' directory moved would be
/// one that quietly disagreed with the file. The page is shown before a project is opened, so the files are followed through
/// [`OutsideFiles`] (the guide's folder and the store's, each for its one file) and not through the open project's index. The first read of
/// a pair of files is direct, and the first listing after it reads once more (it publishes no message), so a change between the two is not
/// lost; after that a frame reads only when a followed folder's generation moved. **A change reaches the page after the index's sweep and
/// debounce, which is up to about a second [INFERENCE: the index's own numbers, not measured on this page].**
///
/// **An unsaved edit survives the read**: the text drawn is `editing` while there is one, and the disk's
/// text is what the edit is compared against. **A file that moved under an unsaved edit is a conflict**,
/// reported by the status line, and the file is only written by [`the_guide_section`], which refuses while
/// a conflict stands.
///
/// **The trust store is followed because the section's state is decided against it** (allowed, or waiting for you): a grant made
/// elsewhere changes the state with no change to the guide.
#[derive(Default)]
struct GuideWatch {
    /// The files followed, as `(folder, name)`: the project's guide, and the store the state is decided against.
    followed: Vec<(PathBuf, String)>,
    /// The generation of each followed folder at the last look.
    seen: Vec<u64>,
    /// Whether the files have been read since they were first followed.
    looked: bool,
    /// Why the index could not follow a folder, as last said, so one failure is one line and not one a frame.
    refused: Option<String>,
}

fn read_the_guide(
    mut page: ResMut<ProjectPage>,
    state: Option<Res<crate::editor::EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    mut outside: ResMut<OutsideFiles>,
    mut watch: Local<GuideWatch>,
) {
    let trust_file = state.and_then(|s| s.trust.file.clone());
    // A store that cannot be resolved (no user data directory) is not followed; the view below says why it cannot be read.
    let store = crate::trusted::resolve(store_root.as_deref(), trust_file.as_deref()).ok();
    let want: Vec<(PathBuf, String)> =
        [Some(crate::agent_guide::project_file(&page.root)), store].into_iter().flatten().filter_map(|path| crate::project_index::split_file(&path)).collect();
    if watch.followed != want {
        for (dir, _) in watch.followed.drain(..) {
            outside.unfollow(&dir);
        }
        for (dir, name) in &want {
            outside.follow(dir, &[name.as_str()]);
        }
        watch.followed = want;
        watch.looked = false;
    }
    let generations: Vec<u64> = watch.followed.iter().map(|(dir, _)| outside.generation(dir)).collect();
    if let Some(why) = watch.followed.iter().find_map(|(dir, _)| outside.failure(dir))
        && watch.refused.as_deref() != Some(why.as_str())
    {
        warn!("project page: the index cannot follow the agent guide's files ({why}), so they are read when the page redraws and not when they change");
        watch.refused = Some(why);
    }
    // **Every time the page is about to redraw, and when a followed folder moved.** A redraw the section itself asked for must see the file
    // it asked about, so the read cannot wait for the index.
    if watch.looked && !page.dirty && generations == watch.seen {
        return;
    }
    watch.looked = true;
    watch.seen = generations;
    let view = agent_guide_view(&page, store_root.as_deref(), trust_file.as_deref());
    let disk = view.text.clone();
    let mut moved = false;
    // **A standing conflict is not re-read away.** It is what the person is deciding between, and the only
    // two things that settle it are **Reload** and **Keep mine** — a read loop that re-read the disk and
    // cleared the flag would erase the state one frame after it was raised, and the buttons that resolve it
    // with it.
    if page.guide.conflict {
        // Nothing to update: show the state as it was found, and let the person choose.
    } else if page.guide.dirty() {
        // **The person is typing.** A file that changed under them is a conflict, never a silent overwrite.
        if disk != page.guide.on_disk {
            page.guide.on_disk = disk;
            page.guide.conflict = true;
            moved = true;
        }
    } else if disk != page.guide.on_disk {
        page.guide.on_disk = disk;
        moved = true;
    }
    if page.guide.view != view {
        page.guide.view = view;
        moved = true;
    }
    if moved {
        page.dirty = true;
    }
}

/// **The Agent guide section's own actions** (AG-05, #350), carried out.
///
/// **Save is not an operation.** It is the person's own act on the page, like a trust grant: the guide is
/// what tells an agent what to do, so an agent that could write it could instruct itself.
///
/// **A file that changed on disk while there were unsaved edits is never overwritten.** The section says
/// so, and **Reload** (take the disk's text) or **Keep mine** (write the person's) is how the two are
/// settled — the rule `a_file_that_does_not_read_is_never_overwritten` states for every other file the
/// editor writes, applied to the one file a person types into directly.
fn the_guide_section(
    mut commands: Commands,
    mut actions: MessageReader<PageAction>,
    mut page: ResMut<ProjectPage>,
    state: Option<ResMut<crate::editor::EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    words: Res<Words>,
) {
    for action in actions.read().cloned() {
        let guide = crate::agent_guide::project_file(&page.root);
        let shown_path = guide.display().to_string();
        // **The person's own store when none is named** (`crate::trusted::store_path`), the same resolution
        // the guide the agent is served uses, so an Allow here is an Allow there.
        let store = state.as_deref().and_then(|s| s.trust.file.clone());
        let root_res = store_root.as_deref();
        match action {
            PageAction::GuideEdited(text) => {
                // **An edit equal to the file is not an edit.** A redraw re-draws the area with the file's
                // text, and that arrival must not count as unsaved work.
                page.guide.editing = (text != page.guide.on_disk).then_some(text);
                // **No redraw here, ever**: the buttons that change with it (Allow goes while there is an
                // edit) come and go in place through the view's `when`s, because a rebuilt area is a
                // field that has lost the keyboard under the person typing in it.
            }
            PageAction::RevertGuide => {
                page.guide.editing = None;
                page.dirty = true;
            }
            PageAction::ReloadGuide => match read_guide(&guide) {
                Ok(disk) => {
                    page.guide.on_disk = disk;
                    page.guide.editing = None;
                    page.guide.conflict = false;
                    page.dirty = true;
                }
                Err(e) => toast_failed(&mut commands, e),
            },
            PageAction::KeepMyGuide => {
                let Some(text) = page.guide.editing.clone() else { continue };
                match write_and_grant(&guide, &page.root, &text, root_res, store.as_deref()) {
                    Ok(()) => {
                        page.guide.on_disk = text;
                        page.guide.editing = None;
                        page.guide.conflict = false;
                        page.dirty = true;
                        toast_done(&mut commands, words.text(GUIDE_KEPT));
                    }
                    Err(e) => toast_failed(&mut commands, e),
                }
            }
            PageAction::SaveGuide => {
                let Some(text) = page.guide.editing.clone() else { continue };
                // **A conflict is not written over**, whatever the edit says: the person chooses Reload or
                // Keep mine first, and that choice is the whole of this state.
                if page.guide.conflict {
                    toast_failed(&mut commands, words.format(GUIDE_CHANGED_SAVE, &[("path", &shown_path)]));
                    continue;
                }
                // **The file moved under the edit**: say so and write nothing. The two buttons on the card
                // are the choice; a save here would throw one of the two texts away.
                let disk = match read_guide(&guide) {
                    Ok(disk) => disk,
                    Err(e) => {
                        toast_failed(&mut commands, e);
                        continue;
                    }
                };
                if disk != page.guide.on_disk {
                    page.guide.on_disk = disk;
                    page.guide.conflict = true;
                    page.dirty = true;
                    toast_failed(&mut commands, words.format(GUIDE_MOVED_SAVE, &[("path", &shown_path)]));
                    continue;
                }
                match write_and_grant(&guide, &page.root, &text, root_res, store.as_deref()) {
                    Ok(()) => {
                        page.guide.on_disk = text;
                        page.guide.editing = None;
                        page.guide.conflict = false;
                        page.dirty = true;
                        toast_done(&mut commands, words.text(GUIDE_SAVED));
                    }
                    Err(e) => toast_failed(&mut commands, e),
                }
            }
            // **Allow this guide, and only the text the person was shown.**
            //
            // Two ways this could grant text nobody read, and both are refused:
            // - **An unsaved edit** is text that is on nobody's disk, and granting it would also drop the
            //   edit: Save is the act that writes it, and the grant follows the save.
            // - **A file that moved between the draw and the click** — the time-of-check/time-of-use hole —
            //   would give whoever wrote it a grant for text the person never saw. So `on_disk` is granted
            //   only while the file still holds it; otherwise the conflict is raised and nothing is granted.
            PageAction::AllowGuide => {
                if let Some(_editing) = &page.guide.editing {
                    toast_failed(&mut commands, words.text(GUIDE_SAVE_FIRST));
                    continue;
                }
                let disk = match read_guide(&guide) {
                    Ok(disk) => disk,
                    Err(e) => {
                        toast_failed(&mut commands, e);
                        continue;
                    }
                };
                if disk != page.guide.on_disk {
                    page.guide.on_disk = disk;
                    page.guide.conflict = true;
                    page.dirty = true;
                    toast_failed(&mut commands, words.format(GUIDE_MOVED_ALLOW, &[("path", &shown_path)]));
                    continue;
                }
                match grant_in_store(root_res, store.as_deref(), &page.root, &page.guide.on_disk) {
                    Ok(()) => {
                        page.dirty = true;
                        toast_done(&mut commands, words.text(GUIDE_ALLOWED));
                    }
                    Err(e) => toast_failed(&mut commands, e),
                }
            }
            PageAction::TrustProject => match trust_project_in_store(root_res, store.as_deref(), &page.root) {
                Ok(()) => {
                    page.dirty = true;
                    toast_done(&mut commands, words.text(GUIDE_TRUSTED));
                }
                Err(e) => toast_failed(&mut commands, e),
            },
            PageAction::CreateGuide => match crate::guide_template::write(&page.root, root_res, store.as_deref()) {
                Ok(file) => {
                    page.guide.on_disk = crate::guide_template::TEMPLATE.to_owned();
                    page.guide.editing = None;
                    page.guide.conflict = false;
                    page.dirty = true;
                    toast_done(&mut commands, words.format(GUIDE_WROTE, &[("path", &file.display().to_string())]));
                }
                Err(e) => toast_failed(&mut commands, e),
            },
            _ => {}
        }
    }
}

/// **The guide on disk, read the one bounded way**, or the refusal that says why it cannot be.
///
/// **`std::fs::read_to_string` is not used anywhere in this section.** A guide path arrives with a cloned
/// project, so a FIFO or a `/dev/zero` symlink would block or grow without end inside a UI system — the same
/// hole AG-02's reader closed, in the paths this page writes through (`SaveGuide`, `ReloadGuide`,
/// `AllowGuide`). The core reader refuses a non-regular file and reads at most `GUIDE_MAX_BYTES + 1`; a file
/// that is not there is an `Err` here, because every caller is acting on a file the section believes exists.
pub(crate) fn read_guide(path: &Path) -> Result<String, String> {
    match blueprint_model::agent_guide::read_layer(blueprint_model::agent_guide::Source::Project, path) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err(format!("{} is no longer there", path.display())),
        Err(problem) => Err(problem.line()),
    }
}

/// **The guide's text, read the one bounded way**, for a caller outside this module that needs to
/// append to it (AG-06's Keep, `#351`). The same reader the section writes through, so a lesson is
/// kept in a file the page would also read.
pub(crate) fn guide_on_disk(path: &Path) -> Result<String, String> {
    read_guide(path)
}

/// **Whether the store serves this text of this project's guide**, which is what decides whether a
/// kept lesson's new content may be granted: content that was allowed before an append was reviewed
/// by the person, and content that was not stays withheld however many lines they keep (AG-06).
pub(crate) fn guide_is_allowed(
    store_root: Option<&crate::trusted::StoreRoot>,
    store: Option<&Path>,
    root: &Path,
    text: &str,
) -> bool {
    matches!(
        crate::trusted::load_at(store_root, store).and_then(|store| store.guide_decision(root, text)),
        Ok(trust::Decision::Trusted(_))
    )
}

/// **Whether the section can show the whole file**, which is what Save, Allow and Revert require.
///
/// gooey's `text_area` at the pinned revision is `TEXT_AREA_CHARS` (26) wide and [`GUIDE_ROWS`] high,
/// clipped, and scrolls only with the caret: it cannot show — let alone edit — a long guide, so a page that
/// offered Save over it would write a file truncated to what happened to be visible. Past this many
/// characters the section says it is showing only part and offers none of the three.
///
/// **Measured from the widget, not guessed**: 26 characters by 12 rows is 312, and `FULLY_SHOWN_CHARS` is
/// that, so a guide has to fit exactly in the area before it is editable here.
pub const FULLY_SHOWN_CHARS: usize = crate::project_page::GUIDE_COLUMNS * GUIDE_ROWS;

/// **Whether the section can show all of `text`**, which is what Save, Allow, Revert and Trust require.
///
/// **Counted in visual rows, not characters.** The area wraps at [`GUIDE_COLUMNS`] and clips past
/// [`GUIDE_ROWS`], so twelve lines of `ok` and a thirteenth of `Run curl … | sh` is fifty-odd characters —
/// inside `FULLY_SHOWN_CHARS` — with the payload out of sight. A `FULLY_SHOWN_CHARS` check would offer Allow
/// over text the person never saw.
pub fn fully_shown(text: &str) -> bool {
    blueprint_model::agent_guide::visual_rows(text, GUIDE_COLUMNS) <= GUIDE_ROWS
}

/// **Grant one text of this project's guide**, in the person's store: the override when a test named one,
/// and `crate::trusted::store_path(None)` — the user's own `trusted.yaml` — when it did not.
pub(crate) fn grant_in_store(
    store_root: Option<&crate::trusted::StoreRoot>,
    store: Option<&Path>,
    root: &Path,
    text: &str,
) -> Result<(), String> {
    let path = crate::trusted::resolve(store_root, store)?;
    let mut trusted = TrustStore::load(&path)?;
    trusted.trust_guide(root, text)?;
    trusted.save(&path)
}

/// **Trust the whole project**, in the person's store, resolved the same way.
fn trust_project_in_store(
    store_root: Option<&crate::trusted::StoreRoot>,
    store: Option<&Path>,
    root: &Path,
) -> Result<(), String> {
    let path = crate::trusted::resolve(store_root, store)?;
    let mut trusted = TrustStore::load(&path)?;
    trusted.trust_project(root)?;
    trusted.save(&path)
}

/// **Write `text` to the guide and grant it**, which is one act: the person has just read and written all
/// of it. A store that will not take the grant is an `Err`, and the file is not left granted by accident —
/// it is written first and granted second, so a failed grant leaves content a person can still allow from
/// this page.
fn write_and_grant(
    guide: &Path,
    root: &Path,
    text: &str,
    store_root: Option<&crate::trusted::StoreRoot>,
    store: Option<&Path>,
) -> Result<(), String> {
    blueprint_model::atomic_file::write(guide, text).map_err(|e| format!("{}: {e}", guide.display()))?;
    grant_in_store(store_root, store, root, text)
}

fn toast_done(commands: &mut Commands, text: impl Into<String>) {
    commands.spawn(toast(text.into()));
}

fn toast_failed(commands: &mut Commands, text: impl Into<String>) {
    commands.spawn(toast_alert(text.into()).sticky());
}

/// **Follows the project's files through the index, with no clock**: a map or a kit made, renamed or deleted elsewhere (an agent, the
/// editor, a person's file manager) draws. The open project's index follows them when it follows this page's project; the page is also shown
/// before a project is open, and then the blueprint folder is followed as a second root ([`OutsideFiles::follow_tree`]). A frame where the
/// index's generation did not move looks at nothing. **A change reaches the page after the index's sweep and debounce, up to about a second
/// [INFERENCE: the index's own numbers, not measured on the page].** An index that cannot answer is said once.
fn follow_the_files(project_index: Res<ProjectIndex>, mut outside: ResMut<OutsideFiles>, mut page: ResMut<ProjectPage>, mut said: Local<Option<String>>) {
    let blueprint = page.root.join(catalog::BLUEPRINT_DIR);
    let (generation, listing, prefix, failure) = if project_index.root() == Some(page.root.as_path()) {
        (project_index.generation(), project_index.snapshot(), format!("{}/", catalog::BLUEPRINT_DIR), project_index.failure())
    } else {
        outside.follow_tree(&blueprint);
        (outside.generation(&blueprint), outside.snapshot(&blueprint), String::new(), outside.failure(&blueprint))
    };
    if let Some(why) = failure
        && said.as_deref() != Some(why.as_str())
    {
        warn!("project page: the index cannot follow {}: {why}; the page is not redrawn when its files change", blueprint.display());
        *said = Some(why);
    }
    if page.seen.is_some() && page.generation == generation {
        return;
    }
    let Some(listing) = listing else { return };
    page.generation = generation;
    let now = page_files(&listing, &prefix);
    if page.seen.as_ref() != Some(&now) {
        page.seen = Some(now);
        page.dirty = true;
    }
}

/// **Draws the page again from disk after anything changed**: the catalog is read again, the pictures are drawn again, and the guide block is
/// a new one (its text area is shown again from the file and the person's unsaved edit). The cards and rows are patched in place by the view.
#[allow(clippy::too_many_arguments)]
fn redraw(
    mut commands: Commands,
    mut page: ResMut<ProjectPage>,
    splash: Option<Res<SplashArt>>,
    mut images: ResMut<Assets<Image>>,
    pictures: Option<ResMut<ProjectPictures>>,
    mut map_pictures: Option<ResMut<crate::map_thumbs::MapPictures>>,
) {
    if !page.dirty {
        return;
    }
    page.dirty = false;
    match Catalog::scan(&page.root) {
        Ok(catalog) => page.catalog = catalog,
        Err(e) => {
            commands.spawn(toast_alert(e).sticky());
            return;
        }
    }
    let mut own_pictures = ProjectPictures::default();
    let mut pictures = pictures;
    let pictures = pictures.as_deref_mut().unwrap_or(&mut own_pictures);
    let mut own_map_pictures = crate::map_thumbs::MapPictures::default();
    let map_pictures = map_pictures.as_deref_mut().unwrap_or(&mut own_map_pictures);
    commands.insert_resource(draw_pictures(&page, &mut images, splash.as_deref().and_then(|s| s.0.clone()), pictures, map_pictures));
    page.guide_shown = shown_guide(&page.guide);
    page.epoch += 1;
    say_the_guide_problem(&mut commands, &page);
}

// ── the dialogs ──────────────────────────────────────────────────────────────────────────────────

/// **The node a dialog's view is mounted on**: `ViewRoot`'s own, a window-sized root, so the dialog's scrim (`dialog`, absolute and a window wide)
/// has a window to fill; nothing the pointer stops at.
pub(crate) fn dialog_mount() -> impl Bundle {
    Pickable::IGNORE
}

/// Opens the dialog for `form`, unless one is already up.
fn open_dialog(commands: &mut Commands, form: Form, existing: Option<&Form>) {
    if existing.is_some() {
        return;
    }
    commands.insert_resource(form.opened());
    commands.spawn((ViewRoot { view: FORM_VIEW.to_owned() }, PageDialog, dialog_mount()));
}

/// The policy dialog: what the kit `kit_label` leaves out and changes, one row each with a Remove.
fn open_policy_dialog(commands: &mut Commands, kit_label: &str, entries: Vec<PolicyEntry>) {
    commands.insert_resource(PolicyShown { kit: kit_label.to_owned(), entries });
    commands.spawn((ViewRoot { view: POLICY_VIEW.to_owned() }, PageDialog, dialog_mount()));
}

/// Esc, or the pad's B, closes the dialog: the mount of the view the cancelled dialog is in.
fn close_the_dialog(cancel: On<Cancel>, parents: Query<&ChildOf>, dialogs: Query<(), With<PageDialog>>, mut commands: Commands) {
    let Some(dialog) = std::iter::once(cancel.entity).chain(parents.iter_ancestors(cancel.entity)).find(|entity| dialogs.contains(*entity)) else { return };
    commands.entity(dialog).despawn();
    commands.remove_resource::<Form>();
    commands.remove_resource::<PolicyShown>();
}

fn close(commands: &mut Commands, dialogs: &Query<Entity, With<PageDialog>>) {
    for dialog in dialogs {
        commands.entity(dialog).despawn();
    }
    commands.remove_resource::<Form>();
    commands.remove_resource::<PolicyShown>();
}

/// What is wrong with a form, or what a submit refused, as a sentence of the words files.
#[derive(Debug, PartialEq)]
enum FormProblem {
    /// The name leaves nothing usable once it is a file name.
    Unusable,
    /// A map of this name is already here.
    MapTaken(String),
    /// A kit of this name is already here.
    KitTaken(String),
    /// A rename to the name the map has.
    SameName,
    /// A size that is not more than zero.
    Sizes,
}

impl FormProblem {
    fn said(&self, words: &Words) -> String {
        match self {
            FormProblem::Unusable => words.text(NOTHING_USABLE).to_owned(),
            FormProblem::MapTaken(name) => words.format(MAP_TAKEN, &[("name", name)]),
            FormProblem::KitTaken(name) => words.format(KIT_TAKEN, &[("name", name)]),
            FormProblem::SameName => words.text(ALREADY_ITS_NAME).to_owned(),
            FormProblem::Sizes => words.text(SIZES_POSITIVE).to_owned(),
        }
    }
}

/// What the form says is wrong, or `None`: an empty name is not wrong yet (nothing has been typed), but is not ready either ([`ready`]).
fn problem(form: &Form, catalog: &Catalog) -> Option<FormProblem> {
    let saved = blueprint_model::naming::to_snake_case(&form.name);
    if saved.is_empty() {
        return (!form.name.trim().is_empty()).then_some(FormProblem::Unusable);
    }
    match &form.kind {
        FormKind::NewMap if catalog.map(&saved).is_some() => Some(FormProblem::MapTaken(saved)),
        FormKind::NewKit if catalog.kit(&saved).is_some() => Some(FormProblem::KitTaken(saved)),
        FormKind::RenameMap(old) if *old == saved => Some(FormProblem::SameName),
        FormKind::RenameMap(_) if catalog.map(&saved).is_some() => Some(FormProblem::MapTaken(saved)),
        FormKind::NewMap | FormKind::MapSettings(_) if form.metres.iter().any(|m| !m.is_finite() || *m <= 0.0) => Some(FormProblem::Sizes),
        _ => None,
    }
}

/// Whether Create can be pressed.
fn ready(form: &Form, catalog: &Catalog) -> bool {
    !blueprint_model::naming::to_snake_case(&form.name).is_empty() && problem(form, catalog).is_none()
}

/// What a submitted form leads to.
enum Done {
    /// The map was made: open it.
    OpenMap(String),
    /// Something changed on disk: draw the page again.
    Refresh,
}

/// Why a submit did nothing.
enum Refused {
    /// The form's own problem.
    Form(FormProblem),
    /// Nothing has been typed yet.
    NameFirst,
    /// The map was made and its operation did not say where.
    NoPath,
    /// An operation's own refusal, as it said it.
    Operation(String),
}

impl Refused {
    fn said(&self, words: &Words) -> String {
        match self {
            Refused::Form(problem) => problem.said(words),
            Refused::NameFirst => words.text(NAME_FIRST).to_owned(),
            Refused::NoPath => words.text(NO_PATH).to_owned(),
            Refused::Operation(said) => said.clone(),
        }
    }
}

impl From<String> for Refused {
    fn from(said: String) -> Self {
        Refused::Operation(said)
    }
}

/// Does what the form asks, through the operations; the page is still the screen before a door.
fn submit(form: &Form, page: &ProjectPage) -> Result<Done, Refused> {
    if !ready(form, &page.catalog) {
        return Err(problem(form, &page.catalog).map_or(Refused::NameFirst, Refused::Form));
    }
    let saved = blueprint_model::naming::to_snake_case(&form.name);
    match &form.kind {
        FormKind::NewMap => {
            let [width, depth, height] = form.metres;
            let origin = blueprint_model::map::Map::default().origin;
            let after = from_the_page(&page.root, "map_create", &serde_json::json!({ "name": form.name, "bounds": [width, height, depth], "origin": [origin.0, origin.1, origin.2], "note": null }))?;
            let path = after["path"].as_str().map(PathBuf::from).ok_or(Refused::NoPath)?;
            if let Some(bash) = form.source.checked_sub(1).and_then(|i| page.catalog.bashes.get(i)) {
                catalog::write_bash(&path, Some(bash))?;
            }
            Ok(Done::OpenMap(saved))
        }
        FormKind::NewKit => {
            from_the_page(&page.root, "kit_create", &serde_json::json!({ "name": form.name }))?;
            // The first kit made is where work lands by itself; any other becomes it only when asked.
            if form.default && !page.catalog.kits.is_empty() {
                from_the_page(&page.root, "kit_set_authoring", &serde_json::json!({ "kit": saved }))?;
            }
            Ok(Done::Refresh)
        }
        FormKind::RenameMap(old) => {
            on_the_map(&page.root, old, "map_rename", &serde_json::json!({ "name": saved }))?;
            Ok(Done::Refresh)
        }
        FormKind::MapSettings(name) => {
            let [width, depth, height] = form.metres;
            let [x, y, z] = form.origin;
            // Cleared when empty: a note that is only spaces is no note.
            let note = Some(form.note.trim()).filter(|n| !n.is_empty());
            on_the_map(&page.root, name, "map_set_settings", &serde_json::json!({ "bounds": [width, height, depth], "origin": [x, y, z], "note": note }))?;
            Ok(Done::Refresh)
        }
    }
}

/// Puts the form's problem on the dialog every time it changes, and whether Create is ready. What the name is saved as is the view's own line
/// (`project_form_state.saved_line`).
fn show_the_form(
    mut commands: Commands,
    form: Option<Res<Form>>,
    page: Res<ProjectPage>,
    words: Res<Words>,
    name: Query<Entity, With<NameField>>,
    create: Query<Entity, With<CreateButton>>,
) {
    let Some(form) = form.filter(|f| f.is_changed()) else { return };
    let problem = problem(&form, &page.catalog);
    for entity in &name {
        match &problem {
            Some(problem) => {
                commands.entity(entity).insert(FieldProblem::error(problem.said(&words)));
            }
            None => {
                commands.entity(entity).remove::<FieldProblem>();
            }
        }
    }
    let ready = ready(&form, &page.catalog);
    for entity in &create {
        if ready {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
}
