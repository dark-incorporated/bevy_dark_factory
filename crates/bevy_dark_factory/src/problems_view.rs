//! **PROBLEMS: each broken relation is a row, with a Go to that selects the pieces it names** (UI-54, #240).
//!
//! The inspector's RELATIONS row says how many relations the open map breaks and the first one in words. This is the rest of them:
//! a section after PLAN with a row per unmet or missing relation in `<map>.relations.yaml`, worded as that row words it
//! ([`relation_words`] is the one place), and a Go to button that selects the pieces the relation names, the one it is about
//! first, and frames them. With nothing broken the section says `no problems`.
//!
//! What is not a row yet: the checks of `blueprint_state.checks` and the reload verdicts. Both have their own panels; folding them in
//! here is a later slice of #240.

use std::path::Path;

use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use blueprint_model::map::Placed;
use blueprint_model::relations::{self, Kind, Outcome, Relation, Relations};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editor::{EditorState, FrameTarget, TargetLock, apply_frame, aspect_of, resolve_frame};
use crate::project::{OpenMap, Project};
use crate::project_index::ProjectIndex;
use crate::screen::Screen;
use crate::selection::Selection;
use crate::view::{MainCamera, Rig};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};
use crate::world_lists::Follow;

/// The section's list, inside the Map door's inspector.
#[derive(Component, Clone, Copy)]
pub struct ProblemsList;

/// A row's Go to: the pieces the broken relation names, the one it is about first. A data mark (`problems_view_go_to`): the view
/// binds it to the row's `pieces`.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct ProblemGoTo {
    pub pieces: Vec<String>,
}

/// The view's id: `src/views/problems_view.yaml`.
const VIEW: &str = "problems_view";

/// What the section says when nothing is broken.
const NONE: Word = Word("problems_view.none");
/// What it says when the relations file does not read: the file's name.
const UNREADABLE: Word = Word("problems_view.unreadable(name)");
const MISSING: Word = Word("problems_view.missing(id)");
const FACES: Word = Word("problems_view.faces(of,to)");
const NEAR: Word = Word("problems_view.near(of,to)");
const APART: Word = Word("problems_view.apart(of,from)");
const IN_FRONT_OF: Word = Word("problems_view.in_front_of(of,other)");
const BEHIND: Word = Word("problems_view.behind(of,other)");
const LEFT_OF: Word = Word("problems_view.left_of(of,other)");
const RIGHT_OF: Word = Word("problems_view.right_of(of,other)");
const CLEAR_IN_FRONT: Word = Word("problems_view.clear_in_front(of)");
const SEEN_FROM: Word = Word("problems_view.seen_from(of,from)");
const ALONG: Word = Word("problems_view.along(of,path)");
const REACHABLE_FROM: Word = Word("problems_view.reachable_from(of,from)");
const ALIGNED_WITH: Word = Word("problems_view.aligned_with(of,to)");
const BETWEEN: Word = Word("problems_view.between(of,a,b)");
const MIRROR_OF: Word = Word("problems_view.mirror_of(of,other,about)");
const BACKS_ONTO: Word = Word("problems_view.backs_onto(of,other)");
const INSIDE: Word = Word("problems_view.inside(of,other)");
const BALANCES: Word = Word("problems_view.balances(of,with,about)");
const HARD: Word = Word("problems_view.hard(what)");
const IN_THE_WAY: Word = Word("problems_view.in_the_way(what,by)");
/// What the status line says when a Go to selects the pieces, and when it frames them as well.
const SELECTED: Word = Word("problems_view.selected(pieces)");
const SELECTED_NO_VIEW: Word = Word("problems_view.selected_no_view(pieces)");
const WENT_TO: Word = Word("problems_view.went_to(pieces)");
/// What it says when none of the row's pieces is on the map.
const NONE_ON_THE_MAP: Word = Word("problems_view.none_on_the_map");

/// Every word Rust says here, for the plugin's `require_words`: a words file that lost one refuses the load. (`go_to` is the view's own.)
const REQUIRED_WORDS: &[Word] = &[
    NONE,
    UNREADABLE,
    MISSING,
    FACES,
    NEAR,
    APART,
    IN_FRONT_OF,
    BEHIND,
    LEFT_OF,
    RIGHT_OF,
    CLEAR_IN_FRONT,
    SEEN_FROM,
    ALONG,
    REACHABLE_FROM,
    ALIGNED_WITH,
    BETWEEN,
    MIRROR_OF,
    BACKS_ONTO,
    INSIDE,
    BALANCES,
    HARD,
    IN_THE_WAY,
    SELECTED,
    SELECTED_NO_VIEW,
    WENT_TO,
    NONE_ON_THE_MAP,
];

/// What joins the pieces of a path in a sentence: `a → b → c`.
const PATH_JOIN: &str = " \u{2192} ";
/// What joins a list of pieces in a sentence.
const LIST_JOIN: &str = ", ";

pub struct ProblemsViewPlugin;

impl Plugin for ProblemsViewPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::words::ensure(app);
        app.init_resource::<ProblemsSaid>()
            .view_data_mark::<ProblemGoTo>("problems_view_go_to")
            .add_view_source("problems_view_state", problems_view_state)
            .require_words(REQUIRED_WORDS)
            .add_observer(on_problem_go_to)
            .add_systems(Update, (refresh_problems_list, show_the_problems_on_the_chord).run_if(in_state(Screen::Editor)))
            .add_systems(Update, mount_the_list.after(crate::view_host::sync_views).before(ViewSet::Bind).run_if(in_state(Screen::Editor)));
    }
}

/// **Show the problems**: the chord asks the reveal for the `problems` section of the Map inspector, which crosses to the Map workspace
/// if the person is elsewhere and scrolls the heading on screen — the one path every other page takes, so a second path to a section
/// cannot disagree with it. Not while a text field has the keys, nor over a question, nor when the terminal owns a Ctrl chord (the shell's
/// own rule, `shell_view::toggle_on_the_chords`).
///
/// **The scroll is armed again on every press.** The reveal scrolls when the section it names *changes* (`reveal::Follow`), so a second
/// press, after the person has scrolled away, would name the section the first one did and scroll nothing. Clearing it first makes each
/// press a change.
fn show_the_problems_on_the_chord(
    keys: Res<ButtonInput<KeyCode>>,
    live: Res<crate::keys::Live>,
    confirm: Res<crate::confirm::Confirm>,
    focus: Res<crate::terminal_pane::TerminalFocus>,
    mut revealing: ResMut<crate::reveal::Revealing>,
    mut inspector: ResMut<crate::reveal::InspectorReveal>,
) {
    let chord = crate::chords::chord(crate::chords::Fixed::ProblemsShow);
    if !chord.just_pressed(&keys) || focus.owns(&chord) || live.0 == crate::keys::Context::Typing || confirm.is_open() {
        return;
    }
    ask(&mut revealing, &mut inspector);
}

/// **Ask the reveal for the problems**: the one request the chord and View ▸ Show problems both make. The inspector's section is cleared first,
/// so each ask is a change the scroll follows.
fn ask(revealing: &mut crate::reveal::Revealing, inspector: &mut crate::reveal::InspectorReveal) {
    if inspector.0.is_some() {
        inspector.0 = None;
    }
    revealing.request_by_person("show_problems", &crate::ops::Shown::Settings { section: "problems".to_owned() });
}

/// **View ▸ Show problems**: the menu row's half of `show_the_problems_on_the_chord`. A world without the reveal (no editor open) has
/// nothing to show, so it asks for nothing.
pub fn ask_for_the_problems(world: &mut World) {
    let Some(mut revealing) = world.remove_resource::<crate::reveal::Revealing>() else { return };
    if let Some(mut inspector) = world.get_resource_mut::<crate::reveal::InspectorReveal>() {
        ask(&mut revealing, &mut inspector);
    }
    world.insert_resource(revealing);
}

/// **A relation in words**: what it says and which way it fails. `<of> faces <to>`, with ` (hard)` for a relation that must hold
/// and ` (<by> in the way)` when the check names what blocks it; a piece the map does not have is `<id> is not on the map`.
/// The sentences are the compiled words of `src/words/problems_view.yaml`; the section draws them through [`relation_words_in`] with the
/// words in use.
pub fn relation_words(r: &Relation, outcome: &Outcome) -> String {
    relation_words_in(Words::compiled(), r, outcome)
}

/// **[`relation_words`] in `words`**: the one place a relation is said.
fn relation_words_in(words: &Words, r: &Relation, outcome: &Outcome) -> String {
    if let Outcome::Missing { id } = outcome {
        return words.format(MISSING, &[("id", id)]);
    }
    let of = r.of.as_str();
    let what = match &r.kind {
        Kind::Faces(to) => words.format(FACES, &[("of", of), ("to", to)]),
        Kind::Near { to, .. } => words.format(NEAR, &[("of", of), ("to", to)]),
        Kind::Apart { from, .. } => words.format(APART, &[("of", of), ("from", from)]),
        Kind::InFrontOf { of: other, .. } => words.format(IN_FRONT_OF, &[("of", of), ("other", other)]),
        Kind::Behind { of: other, .. } => words.format(BEHIND, &[("of", of), ("other", other)]),
        Kind::LeftOf { of: other, .. } => words.format(LEFT_OF, &[("of", of), ("other", other)]),
        Kind::RightOf { of: other, .. } => words.format(RIGHT_OF, &[("of", of), ("other", other)]),
        Kind::ClearInFront { .. } => words.format(CLEAR_IN_FRONT, &[("of", of)]),
        Kind::VisibleFrom { from, .. } => words.format(SEEN_FROM, &[("of", of), ("from", from)]),
        Kind::Along { path, .. } => words.format(ALONG, &[("of", of), ("path", &path.join(PATH_JOIN))]),
        Kind::ReachableFrom { from, .. } => words.format(REACHABLE_FROM, &[("of", of), ("from", from)]),
        Kind::AlignedWith(to) => words.format(ALIGNED_WITH, &[("of", of), ("to", to)]),
        Kind::Between { a, b, .. } => words.format(BETWEEN, &[("of", of), ("a", a), ("b", b)]),
        Kind::MirrorOf { of: other, about, .. } => words.format(MIRROR_OF, &[("of", of), ("other", other), ("about", about)]),
        Kind::BacksOnto { of: other, .. } => words.format(BACKS_ONTO, &[("of", of), ("other", other)]),
        Kind::Inside { of: other, .. } => words.format(INSIDE, &[("of", of), ("other", other)]),
        Kind::Balances { with, about, .. } => words.format(BALANCES, &[("of", of), ("with", &with.join(LIST_JOIN)), ("about", about)]),
    };
    let what = if r.hard { words.format(HARD, &[("what", &what)]) } else { what };
    match outcome {
        Outcome::Unmet { by: Some(by), .. } => words.format(IN_THE_WAY, &[("what", &what), ("by", by)]),
        _ => what,
    }
}

/// **The pieces a relation names that are on the map**: the one it is about first, then every placement its kind names, then the one
/// the check says is in the way. Each once, in that order; an id the map does not have is left out.
pub fn relation_pieces(r: &Relation, outcome: &Outcome, placed: &[Placed]) -> Vec<String> {
    let named: Vec<&str> = match &r.kind {
        Kind::Faces(to) | Kind::AlignedWith(to) | Kind::Near { to, .. } => vec![to.as_str()],
        Kind::Apart { from, .. } | Kind::VisibleFrom { from, .. } | Kind::ReachableFrom { from, .. } => vec![from.as_str()],
        Kind::InFrontOf { of, .. }
        | Kind::Behind { of, .. }
        | Kind::LeftOf { of, .. }
        | Kind::RightOf { of, .. }
        | Kind::BacksOnto { of, .. }
        | Kind::Inside { of, .. } => vec![of.as_str()],
        Kind::ClearInFront { .. } => Vec::new(),
        Kind::Along { path, .. } => path.iter().map(String::as_str).collect(),
        Kind::Between { a, b, .. } => vec![a.as_str(), b.as_str()],
        Kind::MirrorOf { of, about, .. } => vec![of.as_str(), about.as_str()],
        Kind::Balances { with, about, .. } => with.iter().map(String::as_str).chain(std::iter::once(about.as_str())).collect(),
    };
    let by = match outcome {
        Outcome::Unmet { by: Some(by), .. } => Some(by.as_str()),
        _ => None,
    };
    let mut pieces: Vec<String> = Vec::new();
    for id in std::iter::once(r.of.as_str()).chain(named).chain(by) {
        if placed.iter().any(|p| p.id == id) && !pieces.iter().any(|p| p == id) {
            pieces.push(id.to_owned());
        }
    }
    pieces
}

/// One drawn row: its words, whether the relation must hold, and what Go to selects.
#[derive(Clone, Debug, PartialEq)]
struct ProblemRow {
    words: String,
    hard: bool,
    pieces: Vec<String>,
}

/// What the section says for the open map: the rows, or the one line it says instead.
#[derive(Clone, Debug, PartialEq)]
enum Said {
    Rows(Vec<ProblemRow>),
    /// `no problems`, or the relations file's name when it does not read.
    Line { words: String, unreadable: bool },
}

/// **What the relations file said when it was last read.**
enum RelationsFile {
    /// There is none: nothing is broken.
    Absent,
    Read(Relations),
    /// It is there and does not read: its name, which the section says in the words of [`UNREADABLE`].
    Broken(String),
    /// The project index cannot answer for it: the sentence the index gives, which the section says as it is.
    Unanswered(String),
}

/// **Read the relations file at `path`**: not there is `no problems`; a file that cannot be read or does not parse is logged and said
/// by name, never taken for an empty one.
fn read_relations(path: &Path) -> RelationsFile {
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    crate::world_lists::counted_read();
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => RelationsFile::Absent,
        Err(e) => {
            warn!("{name} cannot be read: {e}");
            RelationsFile::Broken(name)
        }
        Ok(text) => match Relations::parse(&text) {
            Ok(relations) => RelationsFile::Read(relations),
            Err(e) => {
                warn!("{name} does not parse: {e}");
                RelationsFile::Broken(name)
            }
        },
    }
}

fn said_for(words: &Words, open: &OpenMap, file: &RelationsFile) -> Said {
    let relations = match file {
        RelationsFile::Absent => return Said::Line { words: words.text(NONE).to_owned(), unreadable: false },
        RelationsFile::Broken(name) => return Said::Line { words: words.format(UNREADABLE, &[("name", name)]), unreadable: true },
        RelationsFile::Unanswered(why) => return Said::Line { words: why.clone(), unreadable: true },
        RelationsFile::Read(relations) => relations,
    };
    let outcomes = relations::check_map(&open.map.placements, relations);
    let rows: Vec<ProblemRow> = relations
        .relations
        .iter()
        .zip(&outcomes)
        .filter(|(_, outcome)| matches!(outcome, Outcome::Unmet { .. } | Outcome::Missing { .. }))
        .map(|(r, outcome)| ProblemRow {
            words: relation_words_in(words, r, outcome),
            hard: r.hard,
            pieces: relation_pieces(r, outcome, &open.map.placements),
        })
        .collect();
    if rows.is_empty() { Said::Line { words: words.text(NONE).to_owned(), unreadable: false } } else { Said::Rows(rows) }
}

/// What the section keeps between frames: the relations file it follows, and what that file held when it was last read.
#[derive(Default)]
struct Held {
    file: Follow,
    relations: Option<RelationsFile>,
}

/// **What the section says for the open map** (`None` until the relations file has been read once): the one line or the rows
/// `problems_view_state` hands the view.
#[derive(Resource, Default)]
struct ProblemsSaid(Option<Said>);

/// **Keep what the section says equal to the open map's broken relations.** The relations file is read when the project index says it moved (#501: no
/// clock of its own), so an edit to it, its undo and a hand edit all show once the index has seen them: within a debounce and a sweep
/// ([`crate::project_index`]). The relations are checked again when the open map changes, which needs no file: a moved piece shows on the
/// frame it moves. The words are said again when a words file moves. The view is drawn from [`problems_view_state`].
fn refresh_problems_list(
    index: Res<ProjectIndex>,
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    words: Res<Words>,
    mut said: ResMut<ProblemsSaid>,
    mut held: Local<Held>,
) {
    let Some(open) = open else { return };
    let Held { file, relations: loaded } = &mut *held;
    let inputs_changed = open.is_changed() || project.as_ref().is_some_and(|p| p.is_changed());
    let mut stale = said.0.is_none() || open.is_changed() || words.is_changed();
    match file.moved(&index, project.as_deref(), inputs_changed, |_| Some(relations::path_for_map(&open.map_path))) {
        Some(Ok(path)) => {
            *loaded = Some(read_relations(&path));
            stale = true;
        }
        Some(Err(why)) => {
            warn!("{why}");
            *loaded = Some(RelationsFile::Unanswered(why));
            stale = true;
        }
        None => {}
    }
    let Some(file_said) = loaded.as_ref() else { return };
    if stale {
        let now = said_for(&words, &open, file_said);
        if said.0.as_ref() != Some(&now) {
            said.0 = Some(now);
        }
    }
}

/// **What the PROBLEMS view draws** (`src/views/problems_view.yaml`): `items` is the one line, or a row per broken relation. A row says whether
/// its relation must hold (`hard`, else `soft`) and the pieces its Go to selects.
fn problems_view_state(said: Res<ProblemsSaid>) -> Value {
    let items: Vec<Value> = match &said.0 {
        None => Vec::new(),
        Some(Said::Line { words, unreadable }) => vec![json!({
            "n": 0, "quiet": !unreadable, "danger": unreadable, "is_row": false, "words": words,
            "hard": false, "soft": false, "has_pieces": false, "pieces": [],
        })],
        Some(Said::Rows(rows)) => rows
            .iter()
            .enumerate()
            .map(|(n, row)| {
                json!({
                    "n": n, "quiet": false, "danger": false, "is_row": true, "words": row.words,
                    "hard": row.hard, "soft": !row.hard, "has_pieces": !row.pieces.is_empty(), "pieces": row.pieces,
                })
            })
            .collect(),
    };
    json!({ "items": items })
}

/// **Mount the list's view on each `ProblemsList` the inspector spawns**, after the views are read (gooey builds a root the frame it is
/// spawned, and the inspector is spawned in `OnEnter`, which in a stepped editor is before any view is read).
fn mount_the_list(mut commands: Commands, lists: Query<Entity, (Added<ProblemsList>, Without<ViewRoot>)>) {
    for list in &lists {
        commands.entity(list).insert(ViewRoot { view: VIEW.to_owned() });
    }
}

/// **Go to: select the pieces and frame them**, as a click on the outliner's rows selects (the first is the primary) and as an
/// operation button in the Notes panel frames. With no camera viewport yet the pieces are selected and the status line says the
/// view did not move.
#[allow(clippy::too_many_arguments)]
fn on_problem_go_to(
    activate: On<Activate>,
    buttons: Query<&ProblemGoTo>,
    open: Option<Res<OpenMap>>,
    project: Option<Res<Project>>,
    lock: Option<ResMut<TargetLock>>,
    selection: Option<ResMut<Selection>>,
    state: Option<ResMut<EditorState>>,
    rig: Option<ResMut<Rig>>,
    cameras: Query<&Camera, With<MainCamera>>,
    cover: Option<Res<crate::dock_float::RoomCover>>,
    words: Res<Words>,
) {
    let Ok(go) = buttons.get(activate.entity) else { return };
    let cover = cover.as_deref().copied().unwrap_or_default();
    let (Some(open), Some(mut lock), Some(mut selection), Some(mut state)) = (open, lock, selection, state) else { return };
    let ids: Vec<String> = go.pieces.iter().filter(|id| open.map.placements.iter().any(|p| &p.id == *id)).cloned().collect();
    let Some(primary) = ids.first().and_then(|id| open.map.placements.iter().find(|p| p.id == *id)) else {
        state.status.problem(words.text(NONE_ON_THE_MAP).to_owned());
        return;
    };
    lock.hold(&primary.id.clone(), primary.at);
    selection.set(ids.clone());
    let joined = ids.join(", ");
    let (Some(project), Some(mut rig)) = (project, rig) else {
        state.status.note(words.format(SELECTED, &[("pieces", &joined)]));
        return;
    };
    let Some(aspect) = cameras.single().ok().and_then(aspect_of) else {
        state.status.note(words.format(SELECTED_NO_VIEW, &[("pieces", &joined)]));
        return;
    };
    match resolve_frame(&FrameTarget::Placements(ids), &project, &open, None) {
        Ok(frame) => {
            apply_frame(&mut rig, &frame, aspect, &open, crate::view::FRAME_MARGIN, cover);
            state.status.note(words.format(WENT_TO, &[("pieces", &joined)]));
        }
        Err(why) => state.status.problem(why),
    }
}
