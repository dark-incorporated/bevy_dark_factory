//! **The Projects home: the first screen of a Dark Factory started with no project** (UI-10, #216; #295).
//!
//! `bevy_dark_factory` with no argument (and `--live`, which names no project) fills the window with a sidebar and a
//! page. The sidebar holds the splash, the three destinations (Projects, Learn, What's new), Settings, the version and the
//! updater. The Projects page lists the projects the editor has opened, most recent first, as cards (`recent.rs`, UI-11) with a
//! filter, and offers New project and Open folder…; on a first run, with nothing opened yet, it is a welcome whose one accent
//! button is **Open the example**. A project named on the command line skips this screen.
//!
//! # Opening a project happens in this process
//!
//! A project's meshes are named relative to the asset root, and the asset root is a reader that can move
//! (`project_assets.rs`, #294): choosing a project points it there ([`crate::project_assets::open_project`]),
//! with no second process and no second window. [`command_line`] is what a person pastes into a terminal to open the same
//! project the same way; it is the argv `open_project` parses.
//!
//! # The file chooser is the OS's own
//!
//! Folders and files are chosen with the system's chooser (`picker.rs`, #298): `rfd` with its `xdg-portal` backend on
//! Linux, which talks D-Bus to the desktop's portal and so pulls no GTK into the build (`rfd`'s other Linux backend
//! does, which is why a typed path stood here before). A system with no chooser service gets a toast saying so. A folder
//! that is not a project is a toast too, with the button that makes it one.
//!
//! # What is built from what is missing in `bevy_gooey`
//!
//! A card, the accent button and the vertical navigation are local until bevy_gooey#41, #40 and #42 land: a card is a gooey
//! button's skeleton with an image and two quiet lines, the accent button is [`crate::ui::submit_button`], and the navigation is
//! three buttons, the chosen one marked [`bevy::ui::Selected`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Selected;
use bevy_gooey::{ContextMenu, ContextTarget, ToastAction, ViewApp as _, ViewCall, ViewRoot, ViewSet, fuzzy_score, toast, toast_alert};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts};
use crate::picker::{PickFor, PickRequest, Picked};
use crate::recent::{self, Listed, Recent, RecentProjects};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};


/// The binary's name, as the copied command line spells it.
pub const PROGRAM: &str = "bevy_dark_factory";

/// The repository's `CHANGELOG.md` as of this build, which is what "new since you last opened" reads.
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// A changelog to read in place of the one built in, for a test to set.
#[derive(Resource)]
pub struct ChangelogText(pub String);

/// One line of the changelog: its id and what it says it added.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub id: String,
    pub title: String,
    /// The line's `*For you: <sentence>*`: the change as a person who never reads the changelog would say it. The What's new page
    /// lists only the entries that have one (`tools/changelog/changelog.py add --user`).
    pub user: Option<String>,
    /// The still of the entry's clip, as the path the changelog gives (`docs/changelog/media/<name>.png`).
    pub still: Option<String>,
}

/// How wide the launcher's card is, in logical pixels: wide enough for a project's row, narrower than the window.
pub const CARD_WIDTH: f32 = 840.0;

/// **How wide a dialog's card is, in body text sizes**: the ceiling gooey's dialog skin gave a card under its scrim (36 text sizes, about 397 px at the editor's
/// text), which every dialog here was effectively drawn at while its own `width` asked for 520 to 840 px. `CardWidth::Text` states it, so a card is the width a
/// person saw before the card was built with `sized_panel` (which writes `width` and no ceiling): measured 396.7 px at the harness window both ways.
pub const DIALOG_CARD_TEXT_SIZES: f32 = 36.0;

/// The launcher's splash, as a chrome path: pixel art by Retro Diffusion (`tools/ui/splash-jobs.json`), read through [`ChromeFiles`]
/// like the icon sheet.
pub const SPLASH_FILE: &str = "assets/ui/splash.png";

/// The splash decoded with a nearest sampler, because linear filtering blurs pixel art.
fn splash_image(files: &ChromeFiles) -> Result<Image, String> {
    let bytes = files.bytes(SPLASH_FILE).ok_or_else(|| format!("{SPLASH_FILE} is not a chrome file"))?;
    Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::default(),
    )
    .map_err(|e| format!("the splash does not decode: {e}"))
}

/// The longest a title is shown; a changelog line carries its whole story and the launcher shows the start.
const TITLE_CHARS: usize = 140;

/// What starts a line's marked notes: the title ends at the first of these.
const TITLE_ENDS: [&str; 3] = [" *No clip", "<br>", " *For you: "];

/// Every entry of `text`, newest first as the file keeps them: a line `- **id** sha title` in the file's own
/// placeholders — the id bold, the commit in code, then the title —, the title
/// ending where the line's `*For you` sentence, its `*No clip` note or its clip's markup begins.
pub fn news(text: &str) -> Vec<News> {
    text.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("- **")?;
            let (id, rest) = rest.split_once("**")?;
            let rest = rest.trim_start();
            let rest = match rest.strip_prefix('`') {
                Some(after) => after.split_once('`').map_or(rest, |(_, t)| t.trim_start()),
                None => rest,
            };
            let end = TITLE_ENDS.iter().filter_map(|m| rest.find(m)).min().unwrap_or(rest.len());
            let mut title = rest[..end].trim().to_owned();
            if title.chars().count() > TITLE_CHARS {
                title = title.chars().take(TITLE_CHARS - 1).collect::<String>() + "…";
            }
            let user = rest.split_once(TITLE_ENDS[2]).and_then(|(_, after)| after.split_once('*')).map(|(sentence, _)| sentence.trim().to_owned()).filter(|s| !s.is_empty());
            let still = rest.split_once("<img src=\"").and_then(|(_, after)| after.split_once('"')).map(|(src, _)| src.to_owned()).filter(|src| src.ends_with(".png"));
            Some(News { id: id.to_owned(), title, user, still })
        })
        .collect()
}

/// The entries that have a sentence for a person, newest first: what the What's new page lists.
pub fn for_you(text: &str) -> Vec<News> {
    news(text).into_iter().filter(|n| n.user.is_some()).collect()
}

/// The entries with a sentence for a person that are newer than `seen`, the id of the newest entry a person has been shown. Nothing
/// when none was stored (a first run has seen nothing to compare with) or when it is no longer in the file. This is the count on the
/// sidebar's What's new.
pub fn whats_new(text: &str, seen: Option<&str>) -> Vec<News> {
    let all = news(text);
    match seen.and_then(|id| all.iter().position(|n| n.id == id)) {
        Some(at) => all[..at].iter().filter(|n| n.user.is_some()).cloned().collect(),
        None => Vec::new(),
    }
}

/// A person chose a project to open: a card, the example, a folder from the chooser or a new project.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OpenRequest(pub PathBuf);

/// A person chose to open a project **on a map**: the example's, from the welcome. Everything else about the request is
/// [`OpenRequest`]'s.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OpenMapRequest(pub PathBuf, pub String);

/// The page the sidebar shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HomeTab {
    #[default]
    Projects,
    Learn,
    WhatsNew,
}

impl HomeTab {
    pub const ALL: [HomeTab; 3] = [HomeTab::Projects, HomeTab::Learn, HomeTab::WhatsNew];
}

/// **What the Projects home is showing.** Rebuilt every time the screen is entered.
#[derive(Resource, Default, Debug)]
pub struct Launcher {
    /// The recent projects as [`recent::Recent::listing`] orders them.
    pub rows: Vec<Listed>,
    /// What the filter box holds.
    pub filter: String,
    /// The page the sidebar chose.
    pub tab: HomeTab,
    /// A refusal to say: the launcher shows each new one as a toast. The updater and the new-project form write it.
    pub problem: Option<String>,
    /// The example project, when this build has one beside it.
    pub example: Option<PathBuf>,
    /// Every changelog entry that has a sentence for a person ([`for_you`]), newest first: the What's new page.
    pub news: Vec<News>,
    /// Those of them added since the last time a project was opened from here, newest first: the count on the sidebar's What's new.
    pub whats_new: Vec<News>,
    /// The id of the newest changelog entry, remembered when a project is opened.
    pub newest: Option<String>,
    /// "New project…" was pressed; `new_project.rs` opens its form and clears it.
    pub new_project_asked: bool,
    /// Create or Cancel was pressed on that form; `new_project.rs` takes it down and clears this.
    pub new_project_done: bool,
}

/// **Take the tour was pressed**: the example is being opened so the editor can offer its tour. The editor takes this on entering.
#[derive(Resource, Debug, Clone, Copy)]
pub struct TourRequested;

/// **A run with no clipboard to reach**: "Copy command line" says so instead of touching the OS clipboard. A
/// test inserts it, so a headless run never overwrites what a person has copied.
#[derive(Resource)]
pub struct ClipboardOff;

/// The argv the next process is started with: `<root>`, then `--kit` and `--door` when chosen. The same
/// words `bevy_dark_factory` itself parses ([`crate::args::split`]), so a project opens the same way from the
/// launcher, from the command line and from a pasted line.
pub fn argv_for(root: &Path, kit: Option<&str>, door: Option<&str>) -> Vec<String> {
    let mut argv = vec![root.to_string_lossy().into_owned()];
    if let Some(door) = door {
        argv.push("--door".to_owned());
        argv.push(door.to_owned());
    }
    if let Some(kit) = kit {
        argv.push("--kit".to_owned());
        argv.push(kit.to_owned());
    }
    argv
}

/// One word as a POSIX shell reads it back: left alone when it is plain, else single-quoted.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "/._-:=+,@%~".contains(c));
    if plain { word.to_owned() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

/// The line a person pastes into a terminal to open `root` (with `kit` and `door` when chosen) the way the
/// launcher would.
pub fn command_line(root: &Path, kit: Option<&str>, door: Option<&str>) -> String {
    let words: Vec<String> = argv_for(root, kit, door).iter().map(|w| shell_word(w)).collect();
    format!("{PROGRAM} {}", words.join(" "))
}

/// Whether `root` is a project the Dark Factory can open: a folder holding `assets/blueprint`.
pub fn check_project(root: &Path) -> Result<PathBuf, String> {
    if !root.is_dir() {
        return Err(format!("{} is not a folder", root.display()));
    }
    if !root.join(crate::catalog::BLUEPRINT_DIR).is_dir() {
        return Err(format!(
            "{} is not a project: it has no {} folder",
            root.display(),
            crate::catalog::BLUEPRINT_DIR
        ));
    }
    Ok(std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()))
}

/// The example project to offer, or `None` when there is none: the folder `BLUEPRINT_EXAMPLE` names, the
/// one beside the source this build came from, the copy a person already has ([`user_example`]), or the
/// one inside the installed app ([`bundled_example`]), which is copied out before it is opened.
pub fn example_project() -> Option<PathBuf> {
    let from_env = std::env::var_os("BLUEPRINT_EXAMPLE").map(PathBuf::from);
    let beside_source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    from_env
        .into_iter()
        .chain(std::iter::once(beside_source))
        .chain(user_example())
        .find_map(|p| check_project(&p).ok())
        .or_else(bundled_example)
}

/// The example inside the macOS app: `Contents/Resources/example`, beside `Contents/MacOS/<exe>`.
pub fn bundled_example() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    check_project(&exe.parent()?.join("../Resources/example")).ok()
}

/// Where the bundled example is copied to be opened, so saves never write inside the signed app.
pub fn user_example() -> Option<PathBuf> {
    Some(dirs::document_dir()?.join("Dark Factory Example"))
}

/// Copies the folder `from` to `to`: files and folders, never a symlink.
pub(crate) fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            blueprint_model::atomic_file::write_new(&target, std::fs::read(entry.path())?)?;
        }
    }
    Ok(())
}

/// The folder "Open example" opens: `example` itself, or for the app's bundled copy the person's own copy
/// of it, made on the first open.
fn example_to_open(example: &Path) -> Result<PathBuf, String> {
    if bundled_example().as_deref() != Some(example) {
        return Ok(example.to_path_buf());
    }
    let Some(mine) = user_example() else { return Err("this user has no Documents folder to copy the example into".to_owned()) };
    if !mine.exists() {
        copy_tree(example, &mine).map_err(|e| format!("the example was not copied to {}: {e}", mine.display()))?;
    }
    check_project(&mine).map_err(|_| {
        format!("{} exists and is not a project: rename it, then open the example again", mine.display())
    })
}

/// Where "Getting started guide" opens.
pub const GUIDE_URL: &str = "https://github.com/dark-incorporated/bevy_dark_factory/blob/main/docs/guide/getting-started.md";

/// **The guide's own folder, as the editor publishes it**, with the trailing slash. [`GUIDE_URL`] is one page of it and
/// [`crate::help::url`] builds every other page's address from this, so the repository's location is written once.
pub fn guide_dir_url() -> &'static str {
    GUIDE_URL.strip_suffix(GUIDE_FILE).unwrap_or(GUIDE_URL)
}

/// The page file [`GUIDE_URL`] ends with, so [`guide_dir_url`] can cut it without a second copy of the folder.
const GUIDE_FILE: &str = "getting-started.md";

/// Where "See every change" opens.
pub const CHANGELOG_URL: &str = "https://github.com/dark-incorporated/bevy_dark_factory/blob/main/CHANGELOG.md";

/// The sidebar's width, in logical pixels.
pub(crate) const SIDEBAR_PX: f32 = 240.0;
/// **The sidebar's content width**: its width less the panel inset (`STEP_PAD`) it pads every side by.
///
/// The splash is drawn into the sidebar's padded content box, so a width taken from [`SIDEBAR_PX`]
/// alone ran two insets wider than the box and pushed its right edge out of the sidebar — reported as
/// "This has no margin on the right side, but the rest of the sides do"
/// (`feedback-1793905798698`). One number for the content width, so the splash and everything else in
/// the sidebar that wants the full width agree.
fn sidebar_content_w() -> f32 {
    SIDEBAR_PX - 2.0 * crate::chrome::space(crate::chrome::STEP_PAD)
}
/// The splash in the sidebar: the art is 256 x 80, drawn at the sidebar's content width.
pub(crate) fn sidebar_splash() -> Vec2 {
    let width = sidebar_content_w();
    Vec2::new(width, width * 80.0 / 256.0)
}
/// The least the page beside the sidebar may be.
pub(crate) const PAGE_MIN_PX: f32 = 480.0;
/// The welcome card's splash is drawn at this many logical pixels per art pixel.
pub(crate) const WELCOME_SPLASH_SCALE: f32 = 2.0;
/// The picture's size inside a card; the card's own width is the sheet's `.launcher-home-card`.
pub(crate) const THUMB: Vec2 = Vec2::new(160.0, 90.0);
/// The longest a folder is shown before its middle is cut.
const FOLDER_CHARS: usize = 24;
/// The mark of a cut.
const FOLDER_ELLIPSIS: char = '…';

/// The splash decoded once, its size in art pixels, and the revision of the file it was decoded from.
#[derive(Resource, Default)]
pub(crate) struct SplashArt(pub(crate) Option<(Handle<Image>, Vec2)>, u64);

/// **One decoded picture per (path, modified time)**, so a card and a page share one texture and a
/// redraw does not decode the PNG again.
///
/// `project_picture` used to read, decode and `images.add` on **every** call: once per card on the
/// home, once for the project page's body, and again on every redraw. Each of those was a full PNG
/// decode, a fresh `Image` in `Assets`, and a fresh upload for the GPU, for a file that had not
/// changed. This keeps one handle per version of the file instead.
///
/// # What this is not
///
/// It is **not** the fix for the owner's "garbled flash" (`0.2.5`, `mac_air`, 2026-11-05). That was
/// measured and the guess was wrong: a picture added while the page is built is uploaded before the
/// frame is drawn, because `StateTransition` runs ahead of `Update` and asset extraction follows
/// `PostUpdate` (`bevy_app-0.20.0/src/main_schedule.rs`). Captured on big under Xvfb at 15 fps
/// against a 1 MiB portrait, the first frame of the page draws the picture correctly with no band —
/// both with and without this cache. The frames that settle that are on big at
/// `/tmp/pp-frames/big/`. What pins the switching is
/// `tests/the_project_page.rs::the_first_frame_of_the_page_is_whole`.
///
/// Keys on the file's modified time, so a freshly baked portrait is decoded again and the newest one
/// keeps changing what the cards show — the cache is a decode and upload saver, never a staleness
/// source.
#[derive(Resource, Default)]
pub(crate) struct ProjectPictures(std::collections::HashMap<(PathBuf, std::time::SystemTime), (Handle<Image>, Vec2)>);

/// The window's root node, which the context menu hangs under.
#[derive(Component)]
pub struct LauncherRoot;

/// The page beside the sidebar.
#[derive(Component)]
pub struct HomeContent;

#[derive(Component)]
pub struct SidebarRoot;

/// One page of the home; only the sidebar's choice is shown. `pub` so a test can find the page a capture
/// is about — the same reason `project_page::PageBody` is.
#[derive(Component)]
pub struct HomePage(pub HomeTab);

/// The scrolling box the cards stand in.
#[derive(Component)]
pub(crate) struct ProjectGrid;

/// A sidebar row.
#[derive(Component)]
pub struct NavTab(pub HomeTab);

/// The shared menu every card names.
#[derive(Component)]
pub(crate) struct CardMenu;

/// A project's card. `key` is what the filter reads: its name and its folder.
#[derive(Component, Deserialize)]
pub struct ProjectCard {
    pub path: PathBuf,
}

/// The card of a project whose folder is gone: it does not open, and offers Locate… and Remove.
#[derive(Component, Deserialize)]
pub struct MissingCard {
    pub path: PathBuf,
}


/// **"3 days ago", for a time in seconds since the epoch**, in the home's words: a plural is one word of two forms (`launcher.ago.one`, `launcher.ago.other`), chosen by the count, so
/// a language with another rule says it in its own file.
pub fn ago(words: &Words, then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    let (n, unit) = match secs {
        0..=59 => return words.text(JUST_NOW).to_owned(),
        60..=3599 => (secs / 60, UNIT_MINUTE),
        3600..=86_399 => (secs / 3600, UNIT_HOUR),
        _ => (secs / 86_400, UNIT_DAY),
    };
    let count = n.to_string();
    words.format(if n == 1 { AGO_ONE } else { AGO_OTHER }, &[("count", count.as_str()), ("unit", words.text(unit))])
}

/// A project's name: its folder's last word.
pub(crate) fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

pub struct LauncherPlugin;

impl Plugin for LauncherPlugin {
    fn build(&self, app: &mut App) {
        chrome_files::ensure(app);
        ensure_the_view(app);
        app.add_plugins((crate::new_project::NewProjectPlugin, crate::picker::PickerPlugin, crate::project_page::ProjectPagePlugin))
            .add_message::<OpenRequest>()
            .add_message::<OpenMapRequest>()
            .init_resource::<SplashArt>()
            // **`PreUpdate` for a file that changes**; the home's and the page's `OnEnter` follow it first (see [`follow_the_splash`]).
            .add_systems(PreUpdate, follow_the_splash)
            .init_resource::<ProjectPictures>()
            .init_resource::<HomePictures>()
            .init_resource::<Launcher>()
            .add_observer(on_toast_action)
            .add_systems(Update, paint_the_quiet_lines)
            .add_systems(OnEnter(Screen::Launcher), (follow_the_splash, build_launcher).chain())
            // **The home is views, mounted from `Update`** (HC-23, #790): a root spawned while `ViewDefs` is empty is refused and never built, and an `OnEnter` of a stepped
            // editor runs before any view is read. So the spawn only says what to mount, and these put the roots down after the views are read.
            .add_systems(Update, (mount_the_shell, mount_the_home).chain().after(crate::view_host::sync_views).before(ViewSet::Bind))
            .add_systems(Update, (move_into_the_content, hide_the_divider, give_the_cards_their_menu, attach_the_pictures).chain().after(ViewSet::Bind).run_if(on_the_home_or_the_page))
            // The sidebar marks its page on the home and on the project page, which stands in the same shell.
            .add_systems(Update, show_the_tab.before(bevy_gooey::GooeySystems::Style).run_if(on_the_home_or_the_page))
            .add_systems(
                Update,
                (say_the_startup_notices, open_requested, on_picked, say_the_problem, apply_filter, mark_the_focus).chain().run_if(in_state(Screen::Launcher)),
            );
    }
}

/// **Is the shell on screen**, as the home or as the screen of a project's page?
fn on_the_home_or_the_page(screen: Option<Res<State<Screen>>>) -> bool {
    matches!(screen.as_deref().map(State::get), Some(Screen::Launcher | Screen::Project))
}

/// The sidebar's version line, which the updater's answer moves.
#[derive(Component)]
pub struct VersionLine;

/// The sidebar is not a thing to resize, so its divider is not drawn and not reachable.
fn hide_the_divider(mut dividers: Query<&mut Node, With<bevy_gooey::SplitDivider>>) {
    for mut node in &mut dividers {
        if node.display != Display::None {
            node.display = Display::None;
        }
    }
}

/// A card's folder name, the half of its key the filter trusts first.
fn card_name(path: &Path) -> String {
    name_of(path)
}

/// **A query long enough, and shaped like, a path** — the only kind that may match a card's
/// folder rather than its name (owner, 2026-11-17). A folder path is where a person looks
/// when the name they typed is not the name on the card, and a bare word of a few letters is
/// not that: it is a name search, and treating it as a path made `alp` match every project
/// under a directory called `blueprint`.
fn looks_like_a_path(query: &str) -> bool {
    query.len() >= PATH_QUERY_CHARS && (query.contains('/') || query.contains('\\'))
}

/// The shortest query treated as a path. Below it a query is a name (owner, 2026-11-17).
const PATH_QUERY_CHARS: usize = 6;

/// `text` cut in the middle with an ellipsis when it is longer than `max` characters.
pub fn middle_ellipsis(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max || max < 3 {
        return text.to_owned();
    }
    let keep = max - 1;
    let tail = keep / 2;
    let head = keep - tail;
    chars[..head].iter().chain(std::iter::once(&FOLDER_ELLIPSIS)).chain(chars[chars.len() - tail..].iter()).collect()
}

/// A folder as a person reads it: the home folder is `~`, and a long one loses its middle.
///
/// `pub(crate)` because a saved feedback report (`report.rs`) says where it went in the same words a
/// project's card says where the project is: one way of naming a folder, not two.
pub(crate) fn shown_folder(path: &Path) -> String {
    let full = match dirs::home_dir().and_then(|home| path.strip_prefix(&home).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    };
    middle_ellipsis(&full, FOLDER_CHARS)
}

/// A line of muted words (a card's folder, a count).
#[derive(Component)]
pub struct Quiet;

/// The ink of a [`Quiet`] line: the skin's `text_muted`, or the shipped palette's own `Ink::label` in a harness with no skin.
pub fn quiet_ink(skin: Option<&bevy_gooey::GooeySkin>) -> Color {
    skin.map_or(crate::chrome::ink().label, |s| s.text_muted)
}

/// Keeps every [`Quiet`] line in the skin's ink, from the frame it appears and whenever the skin changes.
fn paint_the_quiet_lines(skin: Option<Res<bevy_gooey::GooeySkin>>, mut lines: Query<&mut TextColor, With<Quiet>>, fresh: Query<(), Added<Quiet>>) {
    if fresh.is_empty() && !skin.as_ref().is_some_and(|s| s.is_changed()) {
        return;
    }
    let ink = quiet_ink(skin.as_deref());
    for mut line in &mut lines {
        line.set_if_neq(TextColor(ink));
    }
}

/// **Keep the splash the chrome file's** (HC-17, #784): decode `assets/ui/splash.png` into [`SplashArt`], and when the file changes
/// put the new picture in the store under the handle the home already draws. A file that does not decode, or whose size is not
/// the one the home laid its picture out for, is refused with the last good splash still drawn.
///
/// **It runs where the splash is drawn from**: ahead of the home's and the project page's `OnEnter` (a first state transition runs
/// before `Startup`, so no schedule before it can have decoded the splash), and in `PreUpdate` for a file that changes. It does nothing
/// for a revision it has read, and nothing in an editor stood up without the home (no [`SplashArt`]).
pub(crate) fn follow_the_splash(
    files: Res<ChromeFiles>,
    images: Option<ResMut<Assets<Image>>>,
    splash: Option<ResMut<SplashArt>>,
    mut verdicts: ResMut<ChromeVerdicts>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let (Some(mut images), Some(mut splash)) = (images, splash) else { return };
    let revision = files.revision(SPLASH_FILE);
    if splash.1 == revision {
        return;
    }
    splash.1 = revision;
    let live_before = verdicts.latest(SPLASH_FILE).map(|v| v.live_sha.clone()).or_else(|| chrome_files::compiled(SPLASH_FILE).map(chrome_files::sha256_hex)).unwrap_or_default();
    let read = splash_image(&files).and_then(|image| {
        let size = Vec2::new(image.width() as f32, image.height() as f32);
        match &splash.0 {
            // The home's picture is laid out at the first splash's aspect, so another shape would be drawn squashed.
            Some((_, drawn)) if *drawn != size => Err(format!("the splash is {} x {} px; the home laid its picture out for {} x {}", size.x, size.y, drawn.x, drawn.y)),
            _ => Ok((image, size)),
        }
    });
    let verdict = match read {
        Ok((image, size)) => {
            match splash.0.as_ref().map(|(handle, _)| handle.id()) {
                Some(id) => {
                    if let Err(e) = images.insert(id, image) {
                        error!("the home's splash could not replace the one drawn: {e}");
                    }
                }
                None => splash.0 = Some((images.add(image), size)),
            }
            ChromeVerdict::new(revision, ChromeOutcome::Applied, files.bytes(SPLASH_FILE).map(chrome_files::sha256_hex).unwrap_or_default())
        }
        Err(reason) => {
            if splash.0.is_none() {
                error!("the home's splash cannot be drawn: {reason}");
            }
            if let Some(state) = state.as_deref_mut() {
                state.status.problem(chrome_files::refusal_sentence(SPLASH_FILE, None, &reason));
            }
            ChromeVerdict::new(revision, ChromeOutcome::Refused { reason, line: None, waiting_on: None }, live_before)
        }
    };
    verdicts.record(SPLASH_FILE, verdict);
}

fn build_launcher(
    mut commands: Commands,
    recents: Option<Res<RecentProjects>>,
    changelog: Option<Res<ChangelogText>>,
    before: Res<Launcher>,
    mut pictures: ResMut<HomePictures>,
) {
    let (stored, problem) = match recents.as_deref().map(|r| Recent::load(&r.0)) {
        Some(Ok(r)) => (Some(r), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let rows = stored.as_ref().map(Recent::listing).unwrap_or_default();
    let text = changelog.as_deref().map_or(CHANGELOG, |c| c.0.as_str());
    let whats_new = whats_new(text, stored.as_ref().and_then(|r| r.changelog_seen.as_deref()));
    let newest = news(text).first().map(|n| n.id.clone());
    // The page the sidebar was on is kept: the project page's sidebar sends a person here to a page, and the editor's File → New
    // project… to the form on it.
    commands.insert_resource(Launcher { rows, problem, example: example_project(), news: for_you(text), whats_new, newest, tab: before.tab, new_project_asked: before.new_project_asked, ..default() });
    // Each visit looks at the pictures again: a portrait baked since, a still that has arrived.
    *pictures = HomePictures::default();
    spawn_shell(&mut commands, Screen::Launcher);
}

/// **The window the home and the project page share**: the root the shell's view (`launcher.yaml`) is mounted on, with the terminal docked across the bottom (#314).
/// Everything on `screen` is despawned when it is left; the terminal's shells are not (`terminal::Terminal`). The root says only that it waits for its view
/// ([`ShellPending`]): [`mount_the_shell`] puts the view on it once the views are read.
pub(crate) fn spawn_shell(commands: &mut Commands, screen_of: Screen) -> Entity {
    commands
        .spawn((
            crate::view_widgets::home::shell_mount(),
            DespawnOnExit(screen_of),
            LauncherRoot,
            ShellPending,
            Name::new("projects home"),
            crate::terminal_pane::TerminalDock,
        ))
        // `screen()` carries a `Pickable` of its own, which the home narrows: a bundle cannot carry two.
        .insert(Pickable::default())
        .id()
}

/// The view of the shell: a fixed sidebar and the page beside it.
const SHELL_VIEW: &str = "launcher";
/// The view of the home's three pages, mounted in the shell's content on the Projects screen.
const HOME_VIEW: &str = "launcher_home";
/// The view of a card's context menu.
const CARD_MENU_VIEW: &str = "launcher_card_menu";

/// **A shell root whose view is not mounted yet.**
#[derive(Component)]
struct ShellPending;

/// **Put the shell's view on each root that waits for it**, and on the home the card menu's overlay beside it. Run after the views are read (`view_host::sync_views`) and
/// before they are bound, as the project page's mounts are (C4); the menu stands under the window's root, where the hand-built one did, and takes no room.
fn mount_the_shell(mut commands: Commands, shells: Query<Entity, With<ShellPending>>, screen: Res<State<Screen>>) {
    for shell in &shells {
        commands.entity(shell).remove::<ShellPending>().insert(ViewRoot { view: SHELL_VIEW.to_owned() });
        if *screen.get() == Screen::Launcher {
            commands.spawn((ViewRoot { view: CARD_MENU_VIEW.to_owned() }, crate::view_widgets::home::menu_mount(), ChildOf(shell)));
        }
    }
}

/// **The home's pages, mounted under the shell's root on the frame the shell is**: a view is built the frame its root is mounted, and the content column the shell's
/// view makes is not there until then, so the pages wait under the root and [`move_into_the_content`] takes them to the column. They are mounted again when the
/// shell's file is saved and the column, and the pages with it, is drawn anew.
fn mount_the_home(mut commands: Commands, homes: Query<(), With<HomeRoot>>, shells: Query<Entity, With<LauncherRoot>>, screen: Res<State<Screen>>) {
    if *screen.get() != Screen::Launcher || !homes.is_empty() {
        return;
    }
    let Ok(shell) = shells.single() else { return };
    commands.spawn((ViewRoot { view: HOME_VIEW.to_owned() }, HomeRoot, InTheContent, ChildOf(shell)));
}

/// **The root of the home's three pages.**
#[derive(Component)]
struct HomeRoot;

/// **A view root that stands under the shell's root until the content column exists**, then moves into it ([`move_into_the_content`]).
#[derive(Component)]
pub(crate) struct InTheContent;

/// **Take each root that waits to the shell's content column**, the frame the column is built.
fn move_into_the_content(mut commands: Commands, waiting: Query<Entity, With<InTheContent>>, content: Query<Entity, With<HomeContent>>) {
    let Ok(content) = content.single() else { return };
    for root in &waiting {
        commands.entity(root).remove::<InTheContent>().insert(ChildOf(content));
    }
}

// ── the words ────────────────────────────────────────────────────────────────────────────────────

/// The words the home says from Rust, or draws through a `!Format` (which `every_word_is_drawn_somewhere` does not read): `src/words/launcher.yaml`.
pub(crate) const FILTER_HINT: Word = Word("launcher.filter_hint");
const TAB_NEWS_BADGED: Word = Word("launcher.tab_news_badged(count)");
const VERSION: Word = Word("launcher.version(version)");
const VERSION_UP_TO_DATE: Word = Word("launcher.version_up_to_date(version)");
const OPENED: Word = Word("launcher.opened(when)");
const COPIED: Word = Word("launcher.copied(line)");
const CLIPBOARD_FAILED: Word = Word("launcher.clipboard_failed(error,line)");
const NO_CLIPBOARD: Word = Word("launcher.no_clipboard");
const JUST_NOW: Word = Word("launcher.just_now");
const AGO_ONE: Word = Word("launcher.ago.one(count,unit)");
const AGO_OTHER: Word = Word("launcher.ago.other(count,unit)");
const UNIT_MINUTE: Word = Word("launcher.unit_minute");
const UNIT_HOUR: Word = Word("launcher.unit_hour");
const UNIT_DAY: Word = Word("launcher.unit_day");

const REQUIRED_WORDS: &[Word] = &[
    FILTER_HINT,
    TAB_NEWS_BADGED,
    VERSION,
    VERSION_UP_TO_DATE,
    OPENED,
    COPIED,
    CLIPBOARD_FAILED,
    NO_CLIPBOARD,
    JUST_NOW,
    AGO_ONE,
    AGO_OTHER,
    UNIT_MINUTE,
    UNIT_HOUR,
    UNIT_DAY,
];

// ── the pictures ─────────────────────────────────────────────────────────────────────────────────

/// **The folder a thumbnail box shows the picture of**, given by the view's `mark_bind` and read by [`attach_the_pictures`].
#[derive(Component, Deserialize)]
pub(crate) struct ThumbOf(PathBuf);

/// **The changelog still a news entry's box shows**, by its path in the repository.
#[derive(Component, Deserialize)]
pub(crate) struct StillOf(String);

/// **What the home drew its pictures from**, kept so a card whose view node was made after the picture was (a card a filter showed, a view that was saved and
/// respawned) still wears it, and so a redraw does not decode a PNG again. Looked at once per visit ([`build_launcher`] clears it).
#[derive(Resource, Default)]
pub(crate) struct HomePictures {
    /// The picture of each project's card, or `None` when it has no portrait and the home no splash.
    thumbs: HashMap<PathBuf, Option<ImageNode>>,
    /// The texture of each changelog still, or `None` when this install does not hold it.
    stills: HashMap<String, Option<Handle<Image>>>,
}

/// **A picture mark a card gained this frame**: the filter that wakes [`attach_the_pictures`] for a card made after the last redraw.
type FreshPictureMark = Or<(Added<ThumbOf>, Added<StillOf>)>;

/// **Put each picture on the box the view made for it.** Run after the view is patched, so a card made this frame has its box and its folder's name; again when
/// the pictures were drawn again.
fn attach_the_pictures(
    mut commands: Commands,
    pictures: Res<HomePictures>,
    thumbs: Query<(Entity, &ThumbOf, Option<&ImageNode>)>,
    stills: Query<(Entity, &StillOf, Option<&ImageNode>)>,
    fresh: Query<(), FreshPictureMark>,
) {
    if !pictures.is_changed() && fresh.is_empty() {
        return;
    }
    for (entity, ThumbOf(path), held) in &thumbs {
        match (pictures.thumbs.get(path).and_then(Option::as_ref), held) {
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
    for (entity, StillOf(rel), held) in &stills {
        match (pictures.stills.get(rel).and_then(Option::as_ref), held) {
            (Some(handle), Some(held)) if held.image == *handle => {}
            (Some(handle), _) => {
                commands.entity(entity).insert(ImageNode { image: handle.clone(), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() });
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<ImageNode>();
            }
            (None, None) => {}
        }
    }
}

/// **Give each card the context menu**, and a card made after the menu (a project a filter showed again, a card a saved view respawned) the same one.
fn give_the_cards_their_menu(
    mut commands: Commands,
    menu: Query<Entity, With<CardMenu>>,
    cards: Query<(Entity, Option<&ContextMenu>), With<ProjectCard>>,
) {
    let Ok(menu) = menu.single() else { return };
    for (card, held) in &cards {
        if held.map(|held| held.0) != Some(menu) {
            commands.entity(card).insert(ContextMenu(menu));
        }
    }
}

// ── the sources ──────────────────────────────────────────────────────────────────────────────────

/// **What the version line says**: the running version, and `up to date` only once a check has found nothing newer. A check still running, one that failed and a
/// blocked updater have not found that.
fn version_line(words: &Words, updater: Option<&crate::update::Updater>) -> String {
    let version = env!("CARGO_PKG_VERSION");
    match updater.map(|u| &u.state) {
        Some(crate::update::UpdateState::UpToDate) => words.format(VERSION_UP_TO_DATE, &[("version", version)]),
        _ => words.format(VERSION, &[("version", version)]),
    }
}

/// **`launcher_state`**: what the sidebar shows.
///
/// ```text
/// { has_splash, has_news, no_news, news_count, version }
/// ```
///
/// The version line says what the updater knows **now**, not what it knew when the window opened: the launch check answers about half a second after, and
/// the line used to be drawn once, from the updater as it stood then (reported at the keyboard on 2026-11-06).
fn shell_state(launcher: Option<Res<Launcher>>, splash: Option<Res<SplashArt>>, updater: Option<Res<crate::update::Updater>>, words: Res<Words>) -> Value {
    let news = launcher.map_or(0, |launcher| launcher.whats_new.len());
    json!({
        "has_splash": splash.is_some_and(|splash| splash.0.is_some()),
        "has_news": news > 0,
        "no_news": news == 0,
        "news_count": news,
        "version": version_line(&words, updater.as_deref()),
    })
}

/// What `launcher_home_state` says with no home open: nothing to show, and every flag its view names.
fn no_home() -> Value {
    json!({ "empty": true, "has_rows": false, "has_example": false, "no_example": true, "has_splash": false, "filter": "", "cards": [], "news": [], "has_news": false, "no_news": true })
}

/// **`launcher_home_state`**: what the three pages show.
///
/// ```text
/// { empty, has_rows, has_example, no_example, has_splash, filter, has_news, no_news,
///   cards: [{ key, path, card: { path }, is_project, is_missing, has_picture, name, folder, opened }],
///   news:  [{ key, id, sentence, fresh, has_still, still }] }
/// ```
///
/// A card is kept by its folder, so a redraw keeps the one the person is on. `has_picture` is whether the card has a portrait or the home a splash to crop;
/// the picture itself is put on the box by [`attach_the_pictures`].
#[allow(clippy::too_many_arguments)]
fn home_state(
    launcher: Option<Res<Launcher>>,
    splash: Option<Res<SplashArt>>,
    words: Res<Words>,
    pictures: Option<ResMut<HomePictures>>,
    images: Option<ResMut<Assets<Image>>>,
    project_pictures: Option<ResMut<ProjectPictures>>,
) -> Value {
    let (Some(launcher), Some(mut pictures), Some(mut images), Some(mut project_pictures)) = (launcher, pictures, images, project_pictures) else { return no_home() };
    let now = recent::now();
    let splash = splash.and_then(|splash| splash.0.clone());
    let cards: Vec<Value> = launcher
        .rows
        .iter()
        .map(|row| {
            let path = &row.project.path;
            let key = path.to_string_lossy().into_owned();
            if !row.missing && !pictures.thumbs.contains_key(path) {
                let picture = project_picture(path, &mut images, splash.clone(), &mut project_pictures);
                pictures.thumbs.insert(path.clone(), picture);
            }
            let has_picture = pictures.thumbs.get(path).is_some_and(Option::is_some);
            json!({
                "key": key, "path": key, "card": { "path": key },
                "is_project": !row.missing, "is_missing": row.missing,
                "has_picture": has_picture,
                "name": name_of(path), "folder": shown_folder(path),
                "opened": words.format(OPENED, &[("when", ago(&words, row.project.last_opened, now).as_str())]),
            })
        })
        .collect();
    let news: Vec<Value> = launcher
        .news
        .iter()
        .take(NEWS_SHOWN)
        .filter_map(|item| {
            let sentence = item.user.clone()?;
            let still = item.still.clone().unwrap_or_default();
            if !still.is_empty() && !pictures.stills.contains_key(&still) {
                let handle = still_image(&still).map(|image| images.add(image));
                pictures.stills.insert(still.clone(), handle);
            }
            let has_still = pictures.stills.get(&still).is_some_and(Option::is_some);
            Some(json!({
                "key": item.id, "id": item.id, "sentence": sentence,
                "fresh": launcher.whats_new.iter().any(|n| n.id == item.id),
                "has_still": has_still, "still": still,
            }))
        })
        .collect();
    json!({
        "empty": launcher.rows.is_empty(), "has_rows": !launcher.rows.is_empty(),
        "has_example": launcher.example.is_some(), "no_example": launcher.example.is_none(),
        "has_splash": splash.is_some(),
        "filter": launcher.filter,
        "has_news": !news.is_empty(), "no_news": news.is_empty(),
        "cards": cards, "news": news,
    })
}

/// **`launcher_card_menu_state`**: which of the two spellings of *Show in …* this system's file manager has.
fn card_menu_state() -> Value {
    json!({ "mac": cfg!(target_os = "macos"), "other": !cfg!(target_os = "macos") })
}

// ── the verbs ────────────────────────────────────────────────────────────────────────────────────

/// What a verb says when the home it acts on is not open.
const NO_HOME_OPEN: &str = "the Projects home is not open";

/// The home's resource, or the refusal a verb answers with.
fn home(launcher: Option<ResMut<Launcher>>) -> Result<ResMut<Launcher>, String> {
    launcher.ok_or_else(|| NO_HOME_OPEN.to_owned())
}

/// **Register the home's marks, sources, verbs and words.** Added by the editor whether or not the home is, because the views are compiled with the rest and every
/// compiled view must find its marks, sources and verbs.
fn register_the_view(app: &mut App) {
    app.view_data_mark::<ProjectCard>("launcher_home_card")
        .view_data_mark::<MissingCard>("launcher_home_missing")
        .view_data_mark::<NewsEntry>("launcher_home_news_entry")
        .view_data_mark::<ThumbOf>("launcher_home_thumb_of")
        .view_data_mark::<StillOf>("launcher_home_still_of");
    app.add_view_source("launcher_state", shell_state);
    app.add_view_source("launcher_home_state", home_state);
    app.add_view_source("launcher_card_menu_state", card_menu_state);

    app.add_view_verb("launcher_tab", |call: In<ViewCall>, launcher: Option<ResMut<Launcher>>, screen: Res<State<Screen>>, mut next: ResMut<NextState<Screen>>| {
        let tab = match crate::project_page::text_arg(&call, "tab")?.as_str() {
            "projects" => HomeTab::Projects,
            "learn" => HomeTab::Learn,
            "news" => HomeTab::WhatsNew,
            other => return Err(format!("no page of the home is called `{other}`")),
        };
        home(launcher)?.tab = tab;
        if *screen.get() != Screen::Launcher {
            next.set(Screen::Launcher);
        }
        Ok(())
    });
    app.add_view_verb("launcher_settings", |_: In<ViewCall>, mut out: MessageWriter<crate::settings_screen::OpenSettings>| {
        out.write(crate::settings_screen::OpenSettings);
        Ok(())
    });
    app.add_view_verb("launcher_home_new_project", |_: In<ViewCall>, launcher: Option<ResMut<Launcher>>| {
        home(launcher)?.new_project_asked = true;
        Ok(())
    });
    app.add_view_verb("launcher_home_open_folder", |_: In<ViewCall>, mut out: MessageWriter<PickRequest>| {
        out.write(PickRequest(PickFor::OpenFolder));
        Ok(())
    });
    app.add_view_verb(
        "launcher_home_open_example",
        |_: In<ViewCall>, launcher: Option<ResMut<Launcher>>, mut out: MessageWriter<OpenMapRequest>, mut plain: MessageWriter<OpenRequest>| {
            open_the_example(&mut *home(launcher)?, &mut out, &mut plain);
            Ok(())
        },
    );
    app.add_view_verb(
        "launcher_home_take_tour",
        |_: In<ViewCall>, mut commands: Commands, launcher: Option<ResMut<Launcher>>, mut out: MessageWriter<OpenMapRequest>, mut plain: MessageWriter<OpenRequest>| {
            commands.insert_resource(TourRequested);
            open_the_example(&mut *home(launcher)?, &mut out, &mut plain);
            Ok(())
        },
    );
    app.add_view_verb("launcher_home_filter", |call: In<ViewCall>, launcher: Option<ResMut<Launcher>>| {
        home(launcher)?.filter = crate::project_page::value_text(&call)?;
        Ok(())
    });
    // **A card opens its folder** (feedback-1794103491165, #344). It used to take two presses — the first choosing the card and only the rail saying so, the second
    // opening it — and a person read the second press as the app having ignored the first. Opening is not destructive and the card already shrinks under the press,
    // so one press is enough; the rail is the keyboard's ([`mark_the_focus`]).
    app.add_view_verb("launcher_home_open_card", |call: In<ViewCall>, mut out: MessageWriter<OpenRequest>| {
        out.write(OpenRequest(PathBuf::from(crate::project_page::text_arg(&call, "path")?)));
        Ok(())
    });
    app.add_view_verb("launcher_home_locate", |call: In<ViewCall>, mut out: MessageWriter<PickRequest>| {
        out.write(PickRequest(PickFor::Locate(PathBuf::from(crate::project_page::text_arg(&call, "path")?))));
        Ok(())
    });
    app.add_view_verb("launcher_home_remove", |call: In<ViewCall>, recents: Option<Res<RecentProjects>>, launcher: Option<ResMut<Launcher>>| {
        remove_from_list(recents.as_deref(), &mut *home(launcher)?, Path::new(&crate::project_page::text_arg(&call, "path")?));
        Ok(())
    });
    app.add_view_verb("launcher_home_guide", |_: In<ViewCall>, launcher: Option<ResMut<Launcher>>| {
        if let Err(e) = open_in_os(GUIDE_URL) {
            home(launcher)?.problem = Some(e);
        }
        Ok(())
    });
    app.add_view_verb("launcher_home_keys", |_: In<ViewCall>, mut out: MessageWriter<crate::keymap_screen::OpenKeymap>| {
        out.write(crate::keymap_screen::OpenKeymap);
        Ok(())
    });
    app.add_view_verb("launcher_home_changelog", |_: In<ViewCall>, launcher: Option<ResMut<Launcher>>| {
        if let Err(e) = open_in_os(CHANGELOG_URL) {
            home(launcher)?.problem = Some(e);
        }
        Ok(())
    });
    for (id, verb) in [
        ("launcher_card_menu_open", Verb::Open),
        ("launcher_card_menu_show", Verb::Show),
        ("launcher_card_menu_copy", Verb::CopyLine),
        ("launcher_card_menu_remove", Verb::Remove),
    ] {
        app.add_view_verb(id, on_card_verb(verb));
    }
    app.require_words(REQUIRED_WORDS);
    // The updater's controls are drawn in the sidebar (`common_*`).
    crate::update::ensure_the_view(app);
}

/// The registration of [`register_the_view`], once, from whichever plugin comes first.
pub struct LauncherViewPlugin;

impl Plugin for LauncherViewPlugin {
    fn build(&self, app: &mut App) {
        register_the_view(app);
    }
}

/// **Add [`LauncherViewPlugin`] once.**
pub fn ensure_the_view(app: &mut App) {
    if !app.is_plugin_added::<LauncherViewPlugin>() {
        app.add_plugins(LauncherViewPlugin);
    }
}

/// Opens the example project on its map: the one beside the source, the person's own copy, or the app's copy made theirs first.
fn open_the_example(launcher: &mut Launcher, out: &mut MessageWriter<OpenMapRequest>, plain: &mut MessageWriter<OpenRequest>) {
    match launcher.example.clone().map(|example| example_to_open(&example)) {
        None => {}
        Some(Ok(root)) => match example_map(&root) {
            Some(map) => {
                out.write(OpenMapRequest(root, map));
            }
            None => {
                plain.write(OpenRequest(root));
            }
        },
        Some(Err(e)) => launcher.problem = Some(e),
    }
}

/// The map the example opens on: `bedroom` when it has one, else its first.
const EXAMPLE_MAP: &str = "bedroom";

fn example_map(root: &Path) -> Option<String> {
    let maps = crate::catalog::Catalog::scan(root).ok()?.maps;
    maps.iter().find(|m| m.name == EXAMPLE_MAP).or(maps.first()).map(|m| m.name.clone())
}

/// The picture on a card: the newest portrait of a piece the project has baked (`thumbs.rs` keeps them in
/// `target/blueprint_thumbs`), cropped to the card's shape; else the splash, cropped the same way.
///
/// **`pictures` is what keeps a node's texture already on the GPU** — see [`ProjectPictures`]. Every
/// caller passes it; there is no second way to get a picture.
pub(crate) fn project_picture(root: &Path, images: &mut Assets<Image>, splash: Option<(Handle<Image>, Vec2)>, pictures: &mut ProjectPictures) -> Option<ImageNode> {
    let newest = std::fs::read_dir(root.join("target/blueprint_thumbs"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max();
    // **The same file, unchanged, is the same handle.** `modified` is the key's other half because a
    // portrait baked again under the same name is a different picture.
    let (handle, size) = match newest {
        Some((modified, path)) => {
            let key = (path.clone(), modified);
            match pictures.0.get(&key) {
                Some(cached) => cached.clone(),
                None => {
                    let bytes = std::fs::read(&path).ok()?;
                    let image = Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::Default, RenderAssetUsages::default()).ok()?;
                    let size = Vec2::new(image.width() as f32, image.height() as f32);
                    let made = (images.add(image), size);
                    pictures.0.insert(key, made.clone());
                    made
                }
            }
        }
        // The splash is one handle `SplashArt` keeps for the life of the process: it needs no cache.
        None => splash?,
    };
    // The middle band of the picture that is as wide as the card's picture is for its height.
    let (w, h) = (size.x, size.y);
    let band = (w / THUMB.x * THUMB.y).min(h);
    let wide = (band / THUMB.y * THUMB.x).min(w);
    let rect = Rect::from_center_size(Vec2::new(w / 2.0, h / 2.0), Vec2::new(wide, band));
    Some(ImageNode::new(handle).with_rect(rect))
}

/// The scale a project card is drawn at while it is pressed: gooey's `PRESS_SCALE`, named here because the card asks for it.
pub(crate) const CARD_PRESS_SCALE: f32 = 0.97;

/// Takes `path` out of the recent list (the folder is untouched) and draws the cards again.
fn remove_from_list(recents: Option<&RecentProjects>, launcher: &mut Launcher, path: &Path) {
    match edit_recent(recents, |r| {
        r.remove(path);
        Ok(())
    }) {
        Ok(rows) => launcher.rows = rows,
        Err(e) => launcher.problem = Some(e),
    }
}

/// Reads the recent list, applies `edit`, writes it back, and returns the list as shown.
fn edit_recent(recents: Option<&RecentProjects>, edit: impl FnOnce(&mut Recent) -> Result<(), String>) -> Result<Vec<Listed>, String> {
    let Some(file) = recents.map(|r| &r.0) else { return Err("this run keeps no list of projects".to_owned()) };
    let mut list = Recent::load(file)?;
    edit(&mut list)?;
    list.save(file)?;
    Ok(list.listing())
}

/// What a menu item of a card does.
#[derive(Clone, Copy)]
enum Verb {
    Open,
    Show,
    CopyLine,
    Remove,
}

/// **A card menu's row**: its card is the one the menu was opened for (the context target), as a map card's menu row finds its card.
#[allow(clippy::type_complexity)]
fn on_card_verb(
    verb: Verb,
) -> impl FnMut(In<ViewCall>, Query<&ChildOf>, Query<&ContextTarget>, Query<&ProjectCard>, Option<Res<RecentProjects>>, Option<Res<ClipboardOff>>, Option<ResMut<Launcher>>, MessageWriter<OpenRequest>, Commands, Res<Words>) -> Result<(), String> {
    move |call, parents, targets, cards, recents, off, launcher, mut out, mut commands, words| {
        let Some(card) = ContextTarget::of(call.node, &parents, &targets).and_then(|e| cards.get(e).ok()) else { return Ok(()) };
        match verb {
            Verb::Open => {
                out.write(OpenRequest(card.path.clone()));
            }
            Verb::Show => {
                if let Err(e) = open_in_os(&card.path.to_string_lossy()) {
                    home(launcher)?.problem = Some(e);
                }
            }
            Verb::CopyLine => {
                let line = command_line(&card.path, None, None);
                let copied = if off.is_some() { Err(words.text(NO_CLIPBOARD).to_owned()) } else { copy_to_clipboard(&line) };
                match copied {
                    Ok(()) => commands.spawn(toast(words.format(COPIED, &[("line", line.as_str())]))),
                    Err(e) => commands.spawn(toast_alert(words.format(CLIPBOARD_FAILED, &[("error", e.as_str()), ("line", line.as_str())])).sticky()),
                };
            }
            Verb::Remove => remove_from_list(recents.as_deref(), &mut *home(launcher)?, &card.path),
        }
        Ok(())
    }
}

/// Opens a folder or an address with the system's own opener, without waiting for it.
pub fn open_in_os(target: &str) -> Result<(), String> {
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(target_os = "windows") {
        ("explorer", &[])
    } else {
        ("xdg-open", &[])
    };
    let mut child = std::process::Command::new(program).args(args).arg(target).spawn().map_err(|e| format!("could not run {program}: {e}"))?;
    // Reaped on its own thread, so the opener never lingers as a zombie of this process.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Puts `text` on the OS clipboard, as `notice.rs`'s Cmd+C does.
fn copy_to_clipboard(text: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| e.to_string())
}

/// How many entries the What's new page lists; the rest are one press away on "See every change".
pub const NEWS_SHOWN: usize = 10;

/// **How wide an entry's prose column is**, in logical pixels: a readable measure, not the window's
/// width.
///
/// At the capture's own window (1280 logical) the page's rows ran 778 px of prose — about **118
/// characters** at the monospace face's advance — and the note is *"These boxes like this are hard to read"*
/// (`feedback-1793905698793`). Bringhurst's comfortable measure for one column is 45–75 characters,
/// and past that the eye loses its place between one line and the next. The sentences are set in the
/// proportional prose face now (#469), whose characters are narrower than FiraMono's 6.6 px: 440 px held
/// **83** glyphs a line (counted from the layout, `the_whats_new_page_reads_in_a_proportional_face.rs`), so
/// the column is 380 px, about 72 — inside that range, and fixed, so a wider window buys page margin
/// rather than a longer line.
pub const NEWS_MEASURE_PX: f32 = 380.0;

/// The still of an entry's clip, decoded, or `None` when it cannot be had: the changelog's stills are stored in Git LFS and are
/// beside the source a build came from or in the app's `Resources`, so an install without them lists the entry without its picture.
fn still_image(rel: &str) -> Option<Image> {
    let beside_source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rel);
    let in_the_app = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("../Resources").join(rel)));
    let bytes = std::iter::once(beside_source).chain(in_the_app).find_map(|p| std::fs::read(p).ok())?;
    // An LFS pointer or a damaged file does not decode, which is the same as no still.
    Image::from_buffer(&bytes, ImageType::Extension("png"), CompressedImageFormats::NONE, true, ImageSampler::Default, RenderAssetUsages::default()).ok()
}

/// A What's new entry, by the changelog id it came from.
#[derive(Component, Deserialize)]
pub struct NewsEntry(pub String);

/// **The What's new page's scroll area** (`feedback-1793905912313`): the viewport `chrome::scroll_list`
/// makes for the page's entries, so a test can find the box the page scrolls in.
#[derive(Component)]
pub struct NewsScroll;

/// The ways a request to open a project ends: a toast that says why not, or the project opened in this process
/// ([`crate::project_assets::open_project`]), on a map when the request names one.
fn open_requested(
    mut commands: Commands,
    mut requests: MessageReader<OpenRequest>,
    mut on_a_map: MessageReader<OpenMapRequest>,
    mut launcher: ResMut<Launcher>,
    recents: Option<Res<RecentProjects>>,
) {
    let wanted = on_a_map.read().last().map(|OpenMapRequest(root, map)| (root.clone(), Some(map.clone()))).or_else(|| requests.read().last().map(|OpenRequest(root)| (root.clone(), None)));
    let Some((root, map)) = wanted else { return };
    match check_project(&root) {
        Ok(root) => {
            launcher.problem = None;
            if let Some(file) = recents.as_deref().map(|r| &r.0)
                && let Err(e) = recent::record_seen(file, &root, launcher.newest.as_deref())
            {
                warn!("recent projects not updated: {e}");
            }
            commands.queue(move |world: &mut World| {
                if let Err(e) = crate::project_assets::open_project(world, &root, map.as_deref()) {
                    world.spawn(toast_alert(e).sticky());
                }
            });
        }
        // A folder that is not a project can become one in place; anything else is only said.
        Err(_) if root.is_dir() => {
            commands.spawn(toast_alert("That folder is not a Dark Factory project. Make it one?").action("Make it a project", format!("{MAKE_PROJECT}{}", root.display())).sticky());
        }
        Err(e) => {
            commands.spawn(toast_alert(e).sticky());
        }
    }
}

/// The id of the toast button that makes the folder after it a project.
const MAKE_PROJECT: &str = "make-project:";

/// "Make it a project" was pressed: the folder gets what a project needs, keeps everything it held, and opens.
fn on_toast_action(action: On<ToastAction>, mut commands: Commands, mut out: MessageWriter<OpenRequest>) {
    let Some(folder) = action.id.strip_prefix(MAKE_PROJECT).map(PathBuf::from) else { return };
    match crate::catalog::make_project_here(&folder, crate::new_project::VOCAB) {
        Ok(()) => {
            out.write(OpenRequest(folder));
        }
        Err(e) => {
            commands.spawn(toast_alert(e).sticky());
        }
    }
}

/// An answer from the file chooser: Open folder… opens, Locate… repoints the card.
fn on_picked(mut picked: MessageReader<Picked>, recents: Option<Res<RecentProjects>>, mut launcher: ResMut<Launcher>, mut out: MessageWriter<OpenRequest>) {
    for Picked { for_what, paths } in picked.read() {
        let Some(path) = paths.first() else { continue };
        match for_what {
            PickFor::OpenFolder => {
                out.write(OpenRequest(path.clone()));
            }
            PickFor::Locate(old) => match edit_recent(recents.as_deref(), |r| r.locate(old, path)) {
                Ok(rows) => launcher.rows = rows,
                Err(e) => launcher.problem = Some(e),
            },
            // The new-project form's Location and the editor's Add meshes… take their own answers.
            PickFor::Location | PickFor::AddMeshes => {}
        }
    }
}

/// **Says what the one-time upgrade of a person's own files did**, once, on the first screen they see.
///
/// `legacy::upgrade_user_files` converts `settings.ron`, `recent.ron` and `trusted.ron` at startup and answers a sentence per
/// file. It also goes to the log, but a bundle launch has no terminal — and a person whose keymap was just carried over should
/// be told rather than discover it. The resource is taken as it is read, so the notices are said once and not every entry.
fn say_the_startup_notices(mut commands: Commands, mut notices: Option<ResMut<crate::legacy::StartupNotices>>) {
    let Some(notices) = notices.as_mut() else { return };
    // **`toast_alert`, because every sentence is one a person has to act on**: `settings.ron` was converted (their keymap is
    // there), or it could not be and this build ignores it. It stands until dismissed, which is what a message about a file on
    // their disk deserves.
    for notice in notices.0.drain(..) {
        commands.spawn(toast_alert(notice).sticky());
    }
}

/// Says each new refusal in a toast. The text stays in [`Launcher::problem`] until the next choice clears it.
fn say_the_problem(mut commands: Commands, launcher: Res<Launcher>, mut said: Local<Option<String>>) {
    if !launcher.is_changed() {
        return;
    }
    if launcher.problem != *said {
        if let Some(problem) = launcher.problem.clone() {
            commands.spawn(toast_alert(problem).sticky());
        }
        said.clone_from(&launcher.problem);
    }
}

/// Hides the cards the filter does not match, by [`fuzzy_score`] over the folder's **name first**
/// and its path only when the name misses (owner, 2026-11-17).
///
/// The order is the whole point. [`fuzzy_score`] is a subsequence match, so a query matches
/// anything whose text contains its letters in order — and every path on this machine now
/// contains `blueprint`, which made `alp` match `b·l·ueprint … p` in every card. A name that
/// matches wins outright; the path is the fallback it was always meant to be.
/// A card of either kind, with the words the filter reads.
type Filterable = (&'static mut Node, Option<&'static ProjectCard>, Option<&'static MissingCard>);

#[allow(clippy::type_complexity)]
fn apply_filter(launcher: Res<Launcher>, mut cards: Query<Filterable, Or<(With<ProjectCard>, With<MissingCard>)>>) {
    let query = launcher.filter.trim();
    for (mut node, project, missing) in &mut cards {
        let path = project.map(|c| c.path.as_path()).or(missing.map(|c| c.path.as_path()));
        let show = query.is_empty()
            || path.is_some_and(|path| {
                // The name decides when it matches (owner, 2026-11-17). Otherwise the path is
                // asked only when the query could *be* a path: a short word is a name search,
                // and letting it fuzzy-match a folder path made `alp` hit `…/b·l·ueprint…`.
                fuzzy_score(query, &card_name(path)).is_some()
                    || (looks_like_a_path(query)
                        && fuzzy_score(query, path.to_str().unwrap_or_default()).is_some())
            });
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Shows the page the sidebar chose, and marks its row.
fn show_the_tab(launcher: Res<Launcher>, mut pages: Query<(&HomePage, &mut bevy_gooey::Shown)>, nav: Query<(Entity, &NavTab, Has<Selected>)>, mut commands: Commands) {
    for (page, mut shown) in &mut pages {
        let on = page.0 == launcher.tab;
        if shown.0 != on {
            shown.0 = on;
        }
    }
    for (entity, tab, selected) in &nav {
        match (tab.0 == launcher.tab, selected) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// **Marks the card the keyboard or the pointer is on**, so `Selected`'s rail keeps saying *this one*
/// without a press having to be remembered (feedback-1794103491165, #344).
///
/// It replaces `mark_the_selection`, which compared each card against `Launcher::selected` — a field
/// that existed for no other reason than the choose-then-open step, and that went with it. The two
/// facts a card can honestly be marked for are the ones the screen already holds: `InputFocus` (Tab or
/// an arrow put it there) and `Hovered` (the pointer is on it). A card that has lost both loses the
/// rail, so nothing is left behind to make the next press look like a second one.
fn mark_the_focus(
    focus: Option<Res<bevy::input_focus::InputFocus>>,
    cards: Query<(Entity, &Hovered, Has<Selected>), With<ProjectCard>>,
    mut commands: Commands,
) {
    let focused = focus.as_deref().and_then(|focus| focus.get());
    for (entity, hovered, selected) in &cards {
        let want = hovered.get() || focused == Some(entity);
        match (want, selected) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The app carries the stills the What's new page lists**: `build_app.sh` copies the stills of the newest entries with a For you
    /// sentence into the app's Resources, and how many is [`NEWS_SHOWN`] written in the script. When the two differ the page lists
    /// entries whose pictures the app does not hold.
    #[test]
    fn the_release_script_copies_as_many_stills_as_the_page_lists() {
        let script = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/release/macos/build_app.sh")).unwrap_or_else(|e| panic!("{e}"));
        let line = format!("NEWS_SHOWN={NEWS_SHOWN} ");
        assert!(script.contains(&line), "build_app.sh must say `{}` so the app holds what the page shows", line.trim());
    }
}
