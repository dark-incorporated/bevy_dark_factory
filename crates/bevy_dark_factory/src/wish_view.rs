//! **Each waiting wish is a row in the AGENT block, and the person opens it or discards it** (#354,
//! AW-02).
//!
//! AW-01 (#353) queues a wish: the one tool that would have helped, its four fields, and the issue
//! address the editor built when the wish was made. This module is the person's half. The wish is a
//! row in the Map door's AGENT block (`night_shift`): whose it is, the `tool` line, and the three other
//! fields when it is unfolded. Two answers, and both reach the agent through
//! `blueprint_state.wishes`:
//!
//! - **Open on GitHub** opens the wish's own address with the editor's one opener
//!   ([`crate::app_verbs::open_link`]). The person reviews the filled-in form on GitHub and presses
//!   Submit. **The editor never posts**: `opened` means the page was opened, not that an issue
//!   exists, and the editor does not claim to know.
//! - **Discard** drops the wish and opens nothing.
//!
//! # The rows are shared, not the wish's
//!
//! AG-06's lessons (#351) join the same list, so a row is written for more than one kind from the
//! start: [`RowKind`] names which, and a row has a one-line title, an expandable body and its own
//! answers. Nothing here puts a `Wish` where a lesson cannot stand.
//!
//! # Matching wishes are shown before opening
//!
//! Unfolding a row asks GitHub's public search for up to [`SEARCH_SHOWN`] open `agent-wish` issues on
//! [`WISH_REPO`] that match the `tool` line, and lists them as links, so a person can join a wish that
//! exists instead of filing a second one. **The check informs and never blocks**: a search that fails
//! says why in one line, and Open on GitHub still opens.
//!
//! The search reaches GitHub through `ureq` without a token, as `update.rs` reaches releases, on a
//! task-pool thread, so a slow answer never holds a frame. A headless run asks nobody:
//! [`WishSearchOff`] is the seam a test — and the harness, which has no network — puts in its place.
//!
//! # While the block is hidden
//!
//! A status-band chip counts the waiting rows ("2 waiting for you"), and a click on it opens the
//! block on the first of them. The activity bar's Agent badge (NV-03, #380) replaces the chip when it
//! lands.

use std::collections::BTreeSet;
use std::time::Duration;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::tasks::Task;
use bevy_gooey::{Activate, ViewApp as _, ViewRoot};
use blueprint_model::wish::{percent_encode, WISH_REPO};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::present::{QueuedWish, WishSearch, WishState, Wishes};
use crate::screen::Screen;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// **How many matching issues a row lists**: enough to see a duplicate, few enough to read.
pub const SEARCH_SHOWN: usize = 3;

/// **How long the search may take**, in seconds, before the row says GitHub did not answer. A check
/// that informs must not be the reason a row stands blank for minutes.
pub const SEARCH_TIMEOUT_S: u64 = 6;

/// **The address the search asks**: GitHub's public issue search, over this repository's open wishes.
///
/// **The tool's own name, not its sentence**: the words a duplicate would share are the two or three
/// in the tool's name, and a 200-character query matches nothing. So the first word of the `tool`
/// line goes in, which is the name an agent writes first by [`blueprint_model::wish`]'s own rule
/// ("its name and one sentence").
pub fn search_url(tool: &str) -> String {
    let named = tool.lines().next().unwrap_or_default();
    let name = named
        .split([':', ',', ' ', '.', '(', '`'])
        .find(|word| !word.is_empty())
        .unwrap_or_default();
    let query = format!("repo:{WISH_REPO} is:issue is:open label:agent-wish {name}");
    format!("https://api.github.com/search/issues?per_page={SEARCH_SHOWN}&q={}", percent_encode(&query))
}

/// **One issue the search matched**: its number, its title, and the address a person opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WishMatch {
    pub number: u64,
    pub title: String,
    pub url: String,
}

/// **A run that asks GitHub nothing**, and answers every search with what it is given.
///
/// A test inserts one to prove both halves of the rule — a search that matched and one that failed —
/// and the harness inserts the failing answer, because a test process has no business asking the
/// network and a suite that did would fail on an aeroplane. It is
/// [`crate::launcher::ClipboardOff`]'s shape: the seam is a resource the caller inserts, never a
/// branch in the code that ships.
#[derive(Resource, Clone, Debug)]
pub struct WishSearchOff(pub Result<Vec<WishMatch>, String>);

impl Default for WishSearchOff {
    /// **This run asks GitHub nothing**, so every search says so and the person is still free to open.
    fn default() -> WishSearchOff {
        WishSearchOff(Err("this run asks GitHub nothing".to_owned()))
    }
}

/// One search in flight: the wish it is for, the tool words it asked with, and the task.
struct SearchInFlight {
    id: String,
    asked: String,
    task: Task<Result<Vec<WishMatch>, String>>,
}

/// **The searches in flight**, by wish id, so a row that is rebuilt does not lose the answer it asked
/// for. The tool words it was asked with travel beside it: an answer to a question the row no longer
/// asks is dropped rather than shown against different words.
#[derive(Resource, Default)]
pub struct WishSearches(Vec<SearchInFlight>);

/// The rows, the searches and the band's count of them.
/// The view the rows are drawn from (`src/views/wish_view.yaml`) and the one of the status band's chip (`src/views/wish_chip.yaml`).
const ROWS_VIEW: &str = "wish_view";
const CHIP_VIEW: &str = "wish_chip";

/// **What the rows say in Rust**: sentences made of a row's state.
const ANSWERED_WISH: Word = Word("wish_view.answered_wish(state)");
const GITHUB_DID_NOT_OPEN: Word = Word("wish_view.github_did_not_open(note)");
const TAKEN_OUT: Word = Word("wish_view.taken_out");
const OPENING: Word = Word("wish_view.opening(title, left_out)");
const OPENED: Word = Word("wish_view.opened(title, left_out)");
const DISCARDED_WISH: Word = Word("wish_view.discarded_wish(title)");
const DISCARDED_LESSON: Word = Word("wish_view.discarded_lesson(title)");
const KEPT_LESSON_ALLOWED: Word = Word("wish_view.kept_lesson_allowed");
const KEPT_LESSON_WAITING: Word = Word("wish_view.kept_lesson_waiting");
const KEPT_CHANGE: Word = Word("wish_view.kept_change(summary)");
const DISCARDED_CHANGE: Word = Word("wish_view.discarded_change(path)");
const REQUIRED_WORDS: &[Word] = &[
    ANSWERED_WISH,
    GITHUB_DID_NOT_OPEN,
    TAKEN_OUT,
    OPENING,
    OPENED,
    DISCARDED_WISH,
    DISCARDED_LESSON,
    KEPT_LESSON_ALLOWED,
    KEPT_LESSON_WAITING,
    KEPT_CHANGE,
    DISCARDED_CHANGE,
];

pub struct WishViewPlugin;

impl Plugin for WishViewPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::agent_marks::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<WishRows>("wish_view_rows")
            .view_mark::<RowOf>("wish_view_row_of")
            .view_mark::<WishTitle>("wish_view_title")
            .view_mark::<WishBody>("wish_view_body")
            .view_mark::<WishSearchLine>("wish_view_search")
            .view_mark::<WishOpen>("wish_view_open")
            .view_mark::<WishDiscard>("wish_view_discard")
            .view_mark::<LessonTitle>("wish_view_lesson_title")
            .view_mark::<LessonKeep>("wish_view_lesson_keep")
            .view_mark::<LessonDiscard>("wish_view_lesson_discard")
            .view_mark::<StyleTitle>("wish_view_style_title")
            .view_mark::<StyleKeep>("wish_view_style_keep")
            .view_mark::<StyleDiscard>("wish_view_style_discard")
            .view_mark::<StyleShow>("wish_view_style_show")
            .view_mark::<WishUnfold>("wish_view_unfold")
            .view_mark::<WishChip>("wish_chip_item")
            .view_data_mark::<WishRow>("wish_view_row")
            .view_data_mark::<WishOf>("wish_view_of")
            .view_data_mark::<WishField>("wish_view_field")
            .view_data_mark::<LessonField>("wish_view_lesson_field")
            .view_data_mark::<StyleField>("wish_view_style_field")
            .view_data_mark::<WishAnswered>("wish_view_answered")
            .view_data_mark::<LessonAnswered>("wish_view_lesson_answered")
            .view_data_mark::<StyleAnswered>("wish_view_style_answered");
        app.add_view_source("wish_view_rows", rows_state);
        app.init_resource::<WishOpenRows>().init_resource::<WishSearches>().add_systems(
            Update,
            (
                ask_the_unfolded,
                land_the_searches,
                (mount_the_rows, mount_the_chip).after(crate::view_host::sync_views).before(bevy_gooey::ViewSet::Bind),
                follow_the_chip.before(bevy_gooey::GooeySystems::Style),
            )
                .run_if(in_state(Screen::Editor)),
        );
    }
}

/// **Which rows the person has unfolded**, by wish id. Session state: a row read on one door is read
/// on the next, for the reason the wish queue itself survives a door change.
#[derive(Resource, Default)]
pub struct WishOpenRows(BTreeSet<String>);

impl WishOpenRows {
    /// Whether this row is unfolded.
    pub fn is_open(&self, id: &str) -> bool {
        self.0.contains(id)
    }

    /// Unfold or fold the row, and say what it is now.
    pub fn toggle(&mut self, id: &str) -> bool {
        if self.0.remove(id) {
            false
        } else {
            self.0.insert(id.to_owned());
            true
        }
    }

    /// Unfold the row without touching the others.
    pub fn open(&mut self, id: &str) {
        self.0.insert(id.to_owned());
    }
}

// ── what a person sees ───────────────────────────────────────────────────────────────────────────

/// **A row in the AGENT block's list**, whatever kind it is. AG-06's lessons join these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    /// A wish: the one tool that would have helped, filed as an issue on [`WISH_REPO`].
    Wish,
    /// A lesson: one line for the project's guide, which the person keeps or discards (#351).
    Lesson,
    /// **A proposal to a style page** an agent may not write itself, which the person keeps or discards (SG-07, #406).
    Style,
}

impl RowKind {
    /// The word the row shows for its kind.
    pub fn label(self) -> &'static str {
        match self {
            RowKind::Wish => "WISH",
            RowKind::Lesson => "LESSON",
            RowKind::Style => "STYLE",
        }
    }
}

/// **A row of the AGENT block's list, whatever kind it is.**
#[derive(Component, Default)]
pub struct RowOf;

/// **The row, by id and kind**, which every part of the row names.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WishRow {
    /// The wish's id (`wish-1`), which every part of the row names.
    pub id: String,
    pub kind: RowKind,
}

/// **Which wish a node belongs to**, by id.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WishOf(pub String);

/// The row's one-line title: whose it is, and the tool that would have helped.
#[derive(Component, Default)]
pub struct WishTitle;

/// **The row unfolded**: the wish's fields, the search's answer and the two buttons. There only while the row is unfolded.
#[derive(Component, Default)]
pub struct WishBody;

/// **The name of a field of a row**, as a `&'static str` a test compares: the names a row's fields have, and no others.
fn field_name(name: &str) -> Result<&'static str, String> {
    const NAMES: [&str; 8] = ["TOOL", "TASK", "HARDSHIP", "CALL", "ABOUT", "WHY", "PAGE", "FROM"];
    match name {
        "TO" => Ok("TO"),
        other => NAMES.iter().find(|known| **known == other).copied().ok_or_else(|| format!("`{other}` is not a field of a row")),
    }
}

/// One `NAME  words` line of an unfolded row — `TOOL`, `TASK`, `HARDSHIP`, `CALL`, `ABOUT`.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct WishField {
    pub name: &'static str,
}

/// **The line that says what GitHub's search found**, or why it could not be asked.
#[derive(Component, Default)]
pub struct WishSearchLine;

/// **A wish the person answered**, with how.
#[derive(Component)]
pub struct WishAnswered(pub WishState);

/// **Open on GitHub**.
#[derive(Component, Default)]
#[component(on_add = opens_the_wish)]
pub struct WishOpen;

/// **Discard** a wish.
#[derive(Component, Default)]
#[component(on_add = discards_the_wish)]
pub struct WishDiscard;

/// A lesson row's one-line title.
#[derive(Component, Default)]
pub struct LessonTitle;

/// One `NAME  words` line of a lesson row: `WHY`.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct LessonField {
    pub name: &'static str,
}

/// **Keep** a lesson.
#[derive(Component, Default)]
#[component(on_add = keeps_the_lesson)]
pub struct LessonKeep;

/// **Discard** a lesson.
#[derive(Component, Default)]
#[component(on_add = discards_the_lesson)]
pub struct LessonDiscard;

/// **A lesson the person answered.**
#[derive(Component)]
pub struct LessonAnswered(pub crate::present::LessonState);

/// A style row's one-line title.
#[derive(Component, Default)]
pub struct StyleTitle;

/// One `NAME  words` line of a style row: `WHY`, `PAGE`, and for each edit `FROM` and `TO`.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct StyleField {
    pub name: &'static str,
}

/// **Keep** a style proposal.
#[derive(Component, Default)]
#[component(on_add = keeps_the_style)]
pub struct StyleKeep;

/// **Discard** a style proposal.
#[derive(Component, Default)]
#[component(on_add = discards_the_style)]
pub struct StyleDiscard;

/// **Show the page** a style proposal changes.
#[derive(Component, Default)]
#[component(on_add = shows_the_style_page)]
pub struct StyleShow;

/// **A style proposal the person answered.**
#[derive(Component)]
pub struct StyleAnswered(pub crate::style_proposals::StyleState);

/// **A row's header is its unfold**: the whole header is the target, and it wears no rest, hover or selected state of its own.
#[derive(Component, Default)]
#[component(on_add = unfolds_the_row)]
pub struct WishUnfold;

/// The status band's chip counting the rows that wait.
#[derive(Component, Default)]
#[component(on_add = make_the_chip)]
pub struct WishChip;

/// The chip's words.
#[derive(Component)]
pub struct WishChipText;

#[derive(Component, Clone, PartialEq, Eq)]
struct ChipShown(String);

/// **The list's container inside the AGENT block**: its view is mounted in it.
#[derive(Component, Default)]
pub struct WishRows;

impl<'de> Deserialize<'de> for WishField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        field_name(&String::deserialize(deserializer)?).map(|name| WishField { name }).map_err(serde::de::Error::custom)
    }
}
impl<'de> Deserialize<'de> for LessonField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        field_name(&String::deserialize(deserializer)?).map(|name| LessonField { name }).map_err(serde::de::Error::custom)
    }
}
impl<'de> Deserialize<'de> for StyleField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        field_name(&String::deserialize(deserializer)?).map(|name| StyleField { name }).map_err(serde::de::Error::custom)
    }
}
impl<'de> Deserialize<'de> for WishAnswered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "waiting" => Ok(WishAnswered(WishState::Waiting)),
            "opened" => Ok(WishAnswered(WishState::Opened)),
            "discarded" => Ok(WishAnswered(WishState::Discarded)),
            other => Err(serde::de::Error::custom(format!("`{other}` is not a wish's state"))),
        }
    }
}
impl<'de> Deserialize<'de> for LessonAnswered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use crate::present::LessonState;
        match String::deserialize(deserializer)?.as_str() {
            "waiting" => Ok(LessonAnswered(LessonState::Waiting)),
            "kept" => Ok(LessonAnswered(LessonState::Kept)),
            "discarded" => Ok(LessonAnswered(LessonState::Discarded)),
            other => Err(serde::de::Error::custom(format!("`{other}` is not a lesson's state"))),
        }
    }
}
impl<'de> Deserialize<'de> for StyleAnswered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use crate::style_proposals::StyleState;
        match String::deserialize(deserializer)?.as_str() {
            "waiting" => Ok(StyleAnswered(StyleState::Waiting)),
            "kept" => Ok(StyleAnswered(StyleState::Kept)),
            "discarded" => Ok(StyleAnswered(StyleState::Discarded)),
            other => Err(serde::de::Error::custom(format!("`{other}` is not a style proposal's state"))),
        }
    }
}

// ── the marks that carry a press ────────────────────────────────────────────────────────────────

fn unfolds_the_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world
        .commands()
        .entity(entity)
        // CHROME-OK: the row is a fold, not a chip or a list row: its own header is the whole unfold target and wears no rest/hover/selected states of its own.
        .insert((bevy::ui_widgets::Button, Hovered::default()))
        .observe(unfold_this_row);
}
fn opens_the_wish(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(open_this_wish);
}
fn discards_the_wish(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(discard_this_wish);
}
fn keeps_the_lesson(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(keep_this_lesson);
}
fn discards_the_lesson(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(discard_this_lesson);
}
fn keeps_the_style(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(keep_this_style_proposal);
}
fn discards_the_style(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(discard_this_style_proposal);
}
fn shows_the_style_page(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).observe(show_this_style_page);
}


/// **A row's one-line title**: whose it is and the tool that would have helped.
///
/// It carries the issue's own title, so the row a person reads and the issue they open cannot say
/// different things about which tool a wish is about.
pub fn title_of(queued: &QueuedWish, client: Option<&crate::present::ClientName>) -> String {
    let who = client.map_or_else(|| "an agent".to_owned(), |c| format!("{} {}", c.name, c.version));
    format!("{who}: {}", queued.wish.title())
}

/// The body of an unfolded row: the agent's four fields in the order a reader fixes them, and the
/// editor's own record of the turn.
pub fn fields_of(queued: &QueuedWish) -> [(&'static str, String); 5] {
    [
        ("TOOL", queued.wish.tool.clone()),
        ("TASK", queued.wish.task.clone()),
        ("HARDSHIP", queued.wish.hardship.clone()),
        ("CALL", queued.wish.example_call.clone()),
        ("ABOUT", queued.wish.context.clone()),
    ]
}

/// **A lesson row's one-line title**: whose it is and the line it would add. The line is the whole of
/// what a person decides by, so it is the title, not the reason.
pub fn lesson_title(queued: &crate::present::QueuedLesson) -> String {
    let who = if queued.lesson.client.trim().is_empty() { "an agent".to_owned() } else { queued.lesson.client.trim().to_owned() };
    format!("{who}: {}", queued.lesson.lesson.trim())
}

/// The words a lesson's answer is written in, so the row and the file's own line agree about what the
/// person did.
pub fn lesson_answer_says(state: crate::present::LessonState) -> String {
    match state {
        crate::present::LessonState::Waiting => String::new(),
        crate::present::LessonState::Kept => "you kept it, so the next agent reads it".to_owned(),
        crate::present::LessonState::Discarded => "you discarded it".to_owned(),
    }
}

/// **A style row's one-line title**: whose it is and the page it would change.
pub fn style_title(queued: &crate::style_proposals::QueuedStyle) -> String {
    let who = if queued.client.trim().is_empty() { "an agent" } else { queued.client.trim() };
    format!("{who}: {}", queued.path)
}

/// The words a style proposal's answer is written in.
pub fn style_answer_says(state: crate::style_proposals::StyleState) -> String {
    match state {
        crate::style_proposals::StyleState::Waiting => String::new(),
        crate::style_proposals::StyleState::Kept => "you kept it, so the page says it now".to_owned(),
        crate::style_proposals::StyleState::Discarded => "you discarded it, and the page is as it was".to_owned(),
    }
}

/// **The row's `PAGE` line**: the page and the lines the change touches.
fn style_page_says(queued: &crate::style_proposals::QueuedStyle) -> String {
    match queued.lines {
        Some([first, last]) if first == last => format!("{}, line {first}", queued.path),
        Some([first, last]) => format!("{}, lines {first} to {last}", queued.path),
        None => queued.path.clone(),
    }
}

/// **A press on a row unfolds it**, and a second press folds it again.
fn unfold_this_row(activate: On<Activate>, rows: Query<&WishOf, With<WishUnfold>>, mut open: Option<ResMut<WishOpenRows>>) {
    let Ok(row) = rows.get(activate.entity) else { return };
    let Some(open) = open.as_mut() else { return };
    open.toggle(&row.0);
}

/// **Open on GitHub**: the wish's own address, through the editor's one opener.
///
/// **The person's act, not an operation** — like a trust grant, so no agent can press it. A failed
/// open (no opener on the system) leaves the wish `waiting` and names the reason on the row: a page
/// that did not open is not an answer.
fn open_this_wish(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<WishOpen>>,
    wishes: Option<Res<Wishes>>,
    handbacks: Option<Res<crate::present::HandBacks>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut commands: Commands,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let id = button.0.clone();
    let Some(queued) = wishes.as_deref().and_then(|w| w.queued.iter().find(|q| q.wish.id == id)) else { return };
    if queued.state != WishState::Waiting {
        return;
    }
    // **A benchmark task drafted from this wish's hand-back is named in the issue** (BM-07, #417): the tool the wish asks for can then be
    // measured on the task that motivated it. The address is built again with the line in its context; one GitHub would not take keeps the
    // address the wish was queued with, which is the wish as the agent made it — and **the status line says the line was left out**, so
    // a person who wanted the task named in the issue knows to add it by hand.
    let mut left_out = String::new();
    let url = match handbacks.as_deref().and_then(|h| h.draft_for_key(&queued.key)) {
        Some(path) => {
            let mut wish = queued.wish.clone();
            wish.context = format!("{}\nBenchmark task: {path}", wish.context);
            wish.issue_url().unwrap_or_else(|_| {
                left_out = format!(" (without the line naming the benchmark task `{path}`: the address would be too long for GitHub; add it by hand)");
                queued.url.clone()
            })
        }
        None => queued.url.clone(),
    };
    let title = queued.wish.title();
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(OPENING, &[("title", title.as_str()), ("left_out", left_out.as_str())]));
    }
    // **Through the one opener**, queued on the world because an opener is a process, not a frame's
    // work — and because a headless run records the address instead of launching a browser.
    let opened_says = words.format(OPENED, &[("title", title.as_str()), ("left_out", left_out.as_str())]);
    commands.queue(move |world: &mut World| {
        let opened = crate::app_verbs::open_in_this_run(world, &url);
        if let Some(mut wishes) = world.get_resource_mut::<Wishes>()
            && let Some(queued) = wishes.queued.iter_mut().find(|q| q.wish.id == id)
        {
            match &opened {
                Ok(()) => queued.state = WishState::Opened,
                Err(reason) => queued.note = Some(reason.clone()),
            }
        }
        if let Some(mut state) = world.get_resource_mut::<crate::editor::EditorState>() {
            match opened {
                Ok(()) => state.status.note(opened_says),
                Err(reason) => state.status.problem(format!("GitHub did not open: {reason}")),
            }
        }
    });
}

/// **Discard**: the wish is dropped, and nothing is opened.
fn discard_this_wish(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<WishDiscard>>,
    mut wishes: Option<ResMut<Wishes>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let Some(wishes) = wishes.as_mut() else { return };
    let id = button.0.clone();
    let Some(queued) = wishes.queued.iter_mut().find(|q| q.wish.id == id) else { return };
    if queued.state != WishState::Waiting {
        return;
    }
    queued.state = WishState::Discarded;
    let title = queued.wish.title();
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(DISCARDED_WISH, &[("title", title.as_str())]));
    }
}

// ── a lesson's two answers (AG-06, #351) ────────────────────────────────────────────────────────

/// **Keep**: the person's own act, and the only thing that appends a lesson to the guide.
///
/// **The editor writes the file, once, here.** The line is built by
/// [`blueprint_model::lesson::Lesson::line`] and put under `LESSONS_HEADING` by
/// [`blueprint_model::lesson::append`], so both are the core's rules and this is only the write.
///
/// **The grant follows what was already allowed.** If the guide was allowed before the append — by
/// its exact content or by project trust — the new content is allowed too, because the person chose
/// the one line that changed. **If it was withheld, it stays withheld**: keeping one line must not
/// allow text the person never reviewed, which is the rule AG-03 exists for.
///
/// **A failed write is not an answer.** The lesson stays waiting and the row says why, because a
/// lesson marked kept whose line is not in the file is a claim about a file that is wrong.
fn keep_this_lesson(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<LessonKeep>>,
    mut lessons: Option<ResMut<crate::present::Lessons>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let id = button.0.clone();
    let Some(lessons) = lessons.as_mut() else { return };
    let Some(queued) = lessons.queued.iter_mut().find(|q| q.lesson.id == id) else { return };
    if queued.state != crate::present::LessonState::Waiting {
        return;
    }
    let root = queued.root.clone();
    let guide = crate::agent_guide::project_file(&root);
    let store = state.as_deref().and_then(|s| s.trust.file.clone());
    let root_res = store_root.as_deref();
    // **What the guide allowed before the append decides whether the new text is allowed**: read the
    // file as it is now, and the store's answer for that content.
    let before = match crate::project_page::guide_on_disk(&guide) {
        Ok(text) => text,
        Err(e) => {
            queued.note = Some(format!("{} could not be read: {e}. Nothing was written.", guide.display()));
            if let Some(state) = state.as_mut() {
                state.status.problem(queued.note.clone().unwrap_or_default());
            }
            return;
        }
    };
    let was_allowed = crate::project_page::guide_is_allowed(root_res, store.as_deref(), &root, &before);
    let line = queued.lesson.line(&crate::labels::date_today());
    let after = blueprint_model::lesson::append(&before, &line);
    match blueprint_model::atomic_file::write(&guide, &after) {
        Ok(()) => {
            queued.state = crate::present::LessonState::Kept;
            queued.note = None;
            if let Some(state) = state.as_mut() {
                state.status.note(words.text(if was_allowed { KEPT_LESSON_ALLOWED } else { KEPT_LESSON_WAITING }));
            }
            // **Only content that was already allowed is granted.** A withheld guide the person has
            // not read stays withheld however many lines they keep.
            if was_allowed
                && let Err(e) = crate::project_page::grant_in_store(root_res, store.as_deref(), &root, &after)
                && let Some(state) = state.as_mut()
            {
                state.status.problem(format!("the lesson was kept, but the guide was not allowed: {e}"));
            }
        }
        Err(e) => {
            queued.note = Some(format!("the lesson was not written: {e}"));
            if let Some(state) = state.as_mut() {
                state.status.problem(queued.note.clone().unwrap_or_default());
            }
        }
    }
}

/// **Discard**: the lesson is dropped, and the file is not touched.
fn discard_this_lesson(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<LessonDiscard>>,
    mut lessons: Option<ResMut<crate::present::Lessons>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let Some(lessons) = lessons.as_mut() else { return };
    let id = button.0.clone();
    let Some(queued) = lessons.queued.iter_mut().find(|q| q.lesson.id == id) else { return };
    if queued.state != crate::present::LessonState::Waiting {
        return;
    }
    queued.state = crate::present::LessonState::Discarded;
    let title = queued.lesson.lesson.clone();
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(DISCARDED_LESSON, &[("title", title.as_str())]));
    }
}

// ── a style proposal's three answers (SG-07, #406) ──────────────────────────────────────────────

/// **Show the page**: the Design workspace on the proposal's page, at the first line the change touches.
fn show_this_style_page(
    activate: On<Activate>,
    buttons: Query<&WishOf, With<StyleShow>>,
    proposals: Option<Res<crate::style_proposals::StyleProposals>>,
    mut commands: Commands,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let Some(queued) = proposals.as_deref().and_then(|p| p.queued.iter().find(|q| q.id == button.0)) else { return };
    let path = queued.path.clone();
    let line = queued.lines.map(|[first, _]| first as usize);
    commands.queue(move |world: &mut World| crate::design_view::show_file(world, &path, line));
}

/// **Keep**: the person's own act, and the only thing that writes a proposed change.
///
/// **It dispatches `style_edit` as the person's** ([`crate::style_proposals::keep_this_style_change`]), so the change is one log line and one undo step and the new text is allowed.
/// A page that changed since the proposal was made, or any other refusal, is the row's note and the proposal stays waiting: a change that was not written is not an answer.
fn keep_this_style_proposal(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<StyleKeep>>,
    mut proposals: Option<ResMut<crate::style_proposals::StyleProposals>>,
    project: Option<Res<crate::project::Project>>,
    store_root: Option<Res<crate::trusted::StoreRoot>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let id = button.0.clone();
    let (Some(proposals), Some(project)) = (proposals.as_mut(), project.as_deref()) else { return };
    let Some(queued) = proposals.queued.iter_mut().find(|q| q.id == id) else { return };
    if queued.state != crate::style_proposals::StyleState::Waiting {
        return;
    }
    let trust_file = crate::trusted::resolve(store_root.as_deref(), state.as_deref().and_then(|s| s.trust.file.as_deref())).ok();
    match crate::style_proposals::keep_this_style_change(queued, project, trust_file) {
        Ok((line, summary)) => {
            queued.state = crate::style_proposals::StyleState::Kept;
            queued.note = None;
            if let Some(state) = state.as_mut() {
                state.record_logged(line, summary.clone(), false);
                state.status.note(words.format(KEPT_CHANGE, &[("summary", summary.as_str())]));
            }
        }
        Err(why) => {
            queued.note = Some(why.clone());
            if let Some(state) = state.as_mut() {
                state.status.problem(why);
            }
        }
    }
}

/// **Discard**: the proposal is dropped, and the page is not touched.
fn discard_this_style_proposal(
    activate: On<Activate>,
    words: Res<Words>,
    buttons: Query<&WishOf, With<StyleDiscard>>,
    mut proposals: Option<ResMut<crate::style_proposals::StyleProposals>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let Ok(button) = buttons.get(activate.entity) else { return };
    let Some(proposals) = proposals.as_mut() else { return };
    let Some(queued) = proposals.queued.iter_mut().find(|q| q.id == button.0) else { return };
    if queued.state != crate::style_proposals::StyleState::Waiting {
        return;
    }
    queued.state = crate::style_proposals::StyleState::Discarded;
    if let Some(state) = state.as_mut() {
        state.status.note(words.format(DISCARDED_CHANGE, &[("path", queued.path.as_str())]));
    }
}

// ── GitHub's search ─────────────────────────────────────────────────────────────────────────────

/// **Ask GitHub what already exists**, once per row the person unfolds.
///
/// Asked here rather than by the button that unfolds the row, so **every** way a row comes to be
/// unfolded — a press on it, or the status band's chip opening the block on it — asks the same
/// question once. A row already asked is not asked again: the line is the record of what was found,
/// and re-asking on every unfold would spend the person's rate limit to say the same thing.
fn ask_the_unfolded(
    mut wishes: Option<ResMut<Wishes>>,
    open: Option<Res<WishOpenRows>>,
    off: Option<Res<WishSearchOff>>,
    mut searches: Option<ResMut<WishSearches>>,
) {
    let (Some(wishes), Some(open)) = (wishes.as_mut(), open) else { return };
    for queued in wishes.queued.iter_mut() {
        if !open.is_open(&queued.wish.id) || queued.search != WishSearch::NotAsked {
            continue;
        }
        let tool = queued.wish.tool.clone();
        // **A run that asks nobody**, which is the harness and every test that has not said otherwise.
        if let Some(off) = off.as_deref() {
            queued.search = match off.0.clone() {
                Ok(matches) => WishSearch::Found(matches),
                Err(reason) => WishSearch::Failed(reason),
            };
            queued.asked.clone_from(&tool);
            continue;
        }
        let Some(searches) = searches.as_mut() else { continue };
        let id = queued.wish.id.clone();
        let url = search_url(&tool);
        queued.search = WishSearch::Asking;
        queued.asked.clone_from(&tool);
        let task = bevy::tasks::AsyncComputeTaskPool::get().spawn(async move { ask_github(&url) });
        searches.0.push(SearchInFlight { id, asked: tool, task });
    }
}

/// **Land the searches that have finished**, and drop the ones whose wish is gone.
fn land_the_searches(mut searches: Option<ResMut<WishSearches>>, mut wishes: Option<ResMut<Wishes>>) {
    let (Some(searches), Some(wishes)) = (searches.as_mut(), wishes.as_mut()) else { return };
    let mut done = Vec::new();
    for (i, flight) in searches.0.iter_mut().enumerate() {
        let Some(answer) = bevy::tasks::futures::check_ready(&mut flight.task) else { continue };
        done.push(i);
        let Some(queued) = wishes.queued.iter_mut().find(|q| q.wish.id == flight.id) else { continue };
        // **An answer to a question the row no longer asks is dropped**, so a tool edited between
        // the ask and the answer cannot be shown one wish's matches against another's words.
        if queued.asked != flight.asked {
            continue;
        }
        queued.search = match answer {
            Ok(matches) => WishSearch::Found(matches),
            Err(reason) => WishSearch::Failed(reason),
        };
    }
    for i in done.into_iter().rev() {
        // **Dropped only because it has answered**, which is what its own slot says; a task still
        // running is never dropped from here, so no search is cancelled mid-flight.
        drop(searches.0.remove(i));
    }
}

/// **Ask GitHub's public search, without a token**, and take the first [`SEARCH_SHOWN`] issues.
///
/// Runs on a task-pool thread, so the timeout is the whole cost of a slow answer and no frame waits
/// for it. `status` is read rather than turned into an error, because GitHub says why it refused in
/// the body — a rate limit is a sentence, not a status code a person can act on.
fn ask_github(url: &str) -> Result<Vec<WishMatch>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(SEARCH_TIMEOUT_S)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(url)
        // **GitHub's search API asks for a `User-Agent`** and answers 403 without one.
        .header("User-Agent", &format!("DarkFactory/{}", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Timeout(_) => format!("GitHub did not answer within {SEARCH_TIMEOUT_S} s"),
            other => format!("GitHub could not be reached: {other}"),
        })?;
    let status = response.status();
    let text = response.body_mut().read_to_string().map_err(|e| format!("reading GitHub's answer failed: {e}"))?;
    if !status.is_success() {
        return Err(format!("GitHub answered {status}: {}", first_line(&text)));
    }
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("GitHub's answer is not JSON: {e}"))?;
    let items = value.get("items").and_then(|i| i.as_array()).map_or(&[][..], Vec::as_slice);
    Ok(items
        .iter()
        .filter_map(|item| {
            Some(WishMatch {
                number: item.get("number")?.as_u64()?,
                title: item.get("title")?.as_str()?.to_owned(),
                url: item.get("html_url")?.as_str()?.to_owned(),
            })
        })
        .take(SEARCH_SHOWN)
        .collect())
}

/// The first line of `text`, which is the part of GitHub's complaint a one-line row can carry.
fn first_line(text: &str) -> &str {
    text.lines().find(|line| !line.trim().is_empty()).map(str::trim).unwrap_or("no reason given")
}

// ── the status band's chip ──────────────────────────────────────────────────────────────────────

/// **The chip's item**: not a `Button`, deliberately: the editor has many global `Activate` observers, and this is a quiet status item whose one gesture is a
/// click. `jobs.rs` documents the day a band item on that bus took the application down; gooey's `status_item_quiet` stays off it and `Shown` hides it until a
/// row waits.
fn make_the_chip(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let mut commands = world.commands();
    commands
        .entity(entity)
        .insert((bevy_gooey::Shown(false), bevy::picking::Pickable::default(), ChipShown(String::new())))
        .observe(open_the_block_on_click);
    crate::chrome::the_words_of_a_quiet_item_are_a_control(&mut commands, entity, WishChipText);
}

/// Where the chip's view is mounted in the status band: a node that is in the band exactly while the chip is shown.
#[derive(Component)]
pub(crate) struct ChipMount;

/// **Mount the chip in the status band the frame just built**, once per frame the editor builds, for the reason the jobs item is: everything a wish is — its
/// row, its count, the answers — is one module's, and a band that grew a row per feature would put the second such feature in a second place.
pub(crate) fn mount_the_chip(mut commands: Commands, frame: Option<Res<crate::chrome::Frame>>, mounts: Query<&ChildOf, With<ChipMount>>) {
    let Some(frame) = frame else { return };
    if mounts.iter().any(|parent| parent.parent() == frame.status) {
        return;
    }
    commands.spawn((
        ChipMount,
        ViewRoot { view: CHIP_VIEW.to_owned() },
        crate::view_widgets::mount_node(),
        bevy_gooey::Shown::closed(),
        ChildOf(frame.status),
    ));
}

/// **The rows' view, in the container the AGENT block spawns.**
fn mount_the_rows(mut commands: Commands, lists: Query<Entity, Added<WishRows>>) {
    for list in &lists {
        commands.spawn((ViewRoot { view: ROWS_VIEW.to_owned() }, crate::view_widgets::mount_node(), ChildOf(list)));
    }
}

/// **What the list reads**: a row per wish, lesson and style proposal, saying everything it is. The search's answer is one line of text in its row, so a
/// search that comes back changes that line and rebuilds nothing.
fn rows_state(
    wishes: Option<Res<Wishes>>,
    lessons: Option<Res<crate::present::Lessons>>,
    styles: Option<Res<crate::style_proposals::StyleProposals>>,
    open: Option<Res<WishOpenRows>>,
    client: Option<Res<crate::present::AgentClient>>,
    words: Res<Words>,
) -> Value {
    use crate::present::LessonState;
    use crate::style_proposals::StyleState;
    let (Some(wishes), Some(open)) = (wishes, open) else {
        return json!({ "has_wishes": false, "wishes": [], "has_lessons": false, "lessons": [], "has_styles": false, "styles": [] });
    };
    let client = client.as_deref().and_then(|c| c.0.as_ref());
    let wish_rows: Vec<Value> = wishes
        .queued
        .iter()
        .map(|queued| {
            let id = queued.wish.id.clone();
            let fields: Vec<Value> = fields_of(queued)
                .into_iter()
                .filter(|(name, _)| *name != "TOOL")
                .enumerate()
                .map(|(n, (name, text))| json!({ "n": n, "id": id, "name": name, "text": text }))
                .collect();
            json!({
                "id": id,
                "row": { "id": id, "kind": "wish" },
                "kind_label": RowKind::Wish.label(),
                "title": title_of(queued, client),
                "unfolded": open.is_open(&id),
                "tool": queued.wish.tool,
                "tool_name": "TOOL",
                "answered": queued.state != WishState::Waiting,
                "state": queued.state.as_str(),
                "answered_says": words.format(ANSWERED_WISH, &[("state", queued.state.as_str())]),
                "fields": fields,
                "search": queued.search.sentence(),
                "has_note": queued.note.is_some(),
                "note": queued.note.as_deref().map(|note| words.format(GITHUB_DID_NOT_OPEN, &[("note", note)])).unwrap_or_default(),
                "waiting": queued.state == WishState::Waiting,
            })
        })
        .collect();
    let lesson_rows: Vec<Value> = lessons
        .as_deref()
        .map(|lessons| lessons.queued.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|queued| {
            let id = queued.lesson.id.clone();
            json!({
                "id": id,
                "row": { "id": id, "kind": "lesson" },
                "kind_label": RowKind::Lesson.label(),
                "title": lesson_title(queued),
                "unfolded": open.is_open(&id),
                "answered": queued.state != LessonState::Waiting,
                "state": match queued.state { LessonState::Waiting => "waiting", LessonState::Kept => "kept", LessonState::Discarded => "discarded" },
                "answered_says": lesson_answer_says(queued.state),
                "fields": [{ "n": 0, "id": id, "name": "WHY", "text": queued.lesson.why }],
                "has_note": queued.note.is_some(),
                "note": queued.note.clone().unwrap_or_default(),
                "waiting": queued.state == LessonState::Waiting,
            })
        })
        .collect();
    let style_rows: Vec<Value> = styles
        .as_deref()
        .map(|styles| styles.queued.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|queued| {
            let id = queued.id.clone();
            let mut lines: Vec<(&str, String)> = vec![("WHY", queued.why.clone()), ("PAGE", style_page_says(queued))];
            for edit in &queued.edits {
                lines.push(("FROM", edit.find.clone()));
                lines.push(("TO", if edit.replace.is_empty() { words.text(TAKEN_OUT).to_owned() } else { edit.replace.clone() }));
            }
            let fields: Vec<Value> = lines.into_iter().enumerate().map(|(n, (name, text))| json!({ "n": n, "id": id, "name": name, "text": text })).collect();
            json!({
                "id": id,
                "row": { "id": id, "kind": "style" },
                "kind_label": RowKind::Style.label(),
                "title": style_title(queued),
                "unfolded": open.is_open(&id),
                "answered": queued.state != StyleState::Waiting,
                "state": match queued.state { StyleState::Waiting => "waiting", StyleState::Kept => "kept", StyleState::Discarded => "discarded" },
                "answered_says": style_answer_says(queued.state),
                "fields": fields,
                "has_note": queued.note.is_some(),
                "note": queued.note.clone().unwrap_or_default(),
                "waiting": queued.state == StyleState::Waiting,
            })
        })
        .collect();
    json!({
        "has_wishes": !wish_rows.is_empty(),
        "wishes": wish_rows,
        "has_lessons": !lesson_rows.is_empty(),
        "lessons": lesson_rows,
        "has_styles": !style_rows.is_empty(),
        "styles": style_rows,
    })
}

/// **How many rows are waiting**, in words: `2 waiting for you`.
pub fn chip_says(waiting: usize) -> String {
    match waiting {
        0 => String::new(),
        1 => "1 waiting for you".to_owned(),
        n => format!("{n} waiting for you"),
    }
}

/// **What the band says**: nothing while no row waits, nothing while the block is open (the rows are
/// on screen), and the count otherwise.
fn follow_the_chip(
    wishes: Option<Res<Wishes>>,
    lessons: Option<Res<crate::present::Lessons>>,
    styles: Option<Res<crate::style_proposals::StyleProposals>>,
    blocks: Query<(), With<crate::night_shift::NightShift>>,
    mut chips: Query<(&mut bevy_gooey::Shown, &mut ChipShown), With<WishChip>>,
    mut texts: Query<&mut Text, With<WishChipText>>,
    mut mounts: Query<&mut bevy_gooey::Shown, (With<ChipMount>, Without<WishChip>)>,
) {
    let Some(wishes) = wishes else { return };
    let hiding = blocks.is_empty();
    // **Wishes and lessons are one count**: both are rows in the block, and both wait for the person.
    let waiting = crate::activity_bar::waiting_on_you(Some(&wishes), lessons.as_deref(), styles.as_deref());
    let said = if hiding { chip_says(waiting) } else { String::new() };
    // **The mount stands in the band as the chip does**: a node that is there and empty would still take the band's gap, which the hidden chip never did.
    let standing = !said.is_empty();
    for mut mount in &mut mounts {
        if mount.0 != standing {
            mount.0 = standing;
        }
    }
    for (mut visible, mut shown) in &mut chips {
        let on = !said.is_empty();
        if visible.0 != on {
            visible.0 = on;
        }
        if shown.0 != said {
            shown.0.clone_from(&said);
        }
    }
    for mut text in &mut texts {
        if text.0 != said {
            text.0.clone_from(&said);
        }
    }
}

/// **A click on the chip opens the block on the row it was counting**: the View row is ticked, and the
/// first waiting row is unfolded, because that is the wish the chip was about.
#[allow(clippy::too_many_arguments)]
fn open_the_block_on_click(
    click: On<PointerClick>,
    chips: Query<(), With<WishChip>>,
    rows: Query<Entity, With<crate::night_shift::NightShiftItem>>,
    wishes: Option<Res<Wishes>>,
    lessons: Option<Res<crate::present::Lessons>>,
    styles: Option<Res<crate::style_proposals::StyleProposals>>,
    mut open: Option<ResMut<WishOpenRows>>,
    mut commands: Commands,
) {
    if !chips.contains(click.entity) {
        return;
    }
    let first = wishes
        .as_deref()
        .and_then(Wishes::first_waiting)
        .or_else(|| lessons.as_deref().and_then(crate::present::Lessons::first_waiting))
        .or_else(|| styles.as_deref().and_then(crate::style_proposals::StyleProposals::first_waiting));
    let Some(first) = first else { return };
    let first = first.to_owned();
    if let Some(open) = open.as_mut() {
        open.open(&first);
    }
    // **The View row's own gesture**, so there is one way the block is opened and the tick follows
    // it: `night_shift::toggle_the_night_shift` is the only code that puts the block there.
    for row in &rows {
        commands.trigger(bevy_gooey::ValueChange { source: row, value: true, is_final: true });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_asks_for_this_repositorys_open_wishes() {
        let url = search_url("blueprint_find_piece: searches the library by label and answers the ids.");
        assert!(url.starts_with("https://api.github.com/search/issues?"), "{url}");
        assert!(url.contains("per_page=3"), "{url}");
        assert!(!url.contains(' '), "the query is not encoded: {url}");
        assert!(url.contains("blueprint_find_piece"), "the query does not name the tool: {url}");
    }

    #[test]
    fn the_chip_counts_in_words_a_person_reads() {
        assert_eq!(chip_says(0), "");
        assert_eq!(chip_says(1), "1 waiting for you");
        assert_eq!(chip_says(2), "2 waiting for you");
    }
}
