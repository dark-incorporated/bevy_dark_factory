//! **One line of chrome: the three bars become one 24 px line while the bands are folded** (UX-46, #768).
//!
//! The menu bar, the chrome bar and the status band are three rows that each say part of one thing, where you are and what is going
//! on. "I'd much prefer to just hide the toolbar and leave the rest of the UI intact." (Figma Forum 2025) and "Because people can
//! customize the toolbar or hide it, it can't be the only place that presents a command." (Apple, Human Interface Guidelines,
//! Toolbars): fold the rows, and keep every command reachable. `docs/design/shell-redesign.md` states the end state.
//!
//! # The line is the folded form of the same regions
//!
//! [`ShellView::bands_hidden`](crate::shell_view::ShellView::bands_hidden) (the lighter scope of #747) already folds the menu bar, the chrome
//! bar, the toolbar and the status band. This is what that scope shows in their place: **one line at the top of the window**, the
//! target floor tall, carrying
//!
//! - the editor's name, **the first control**, which opens every menu of the full bar as a submenu of one menu
//!   ([`crate::menu_bar::LINE_MENU_TITLE`]), so no command loses a path;
//! - the project, the map, the workspace and the selection, as words;
//! - the Night Shift's cue, as the words of its sentence (the chip over the map, with its buttons, is still the one cue that acts);
//! - the Art control, moved up from the status band ([`crate::shell_view::ArtShare`]);
//! - the problems and the jobs counts, which are the status band's own items, written by the same systems from the same state, so the
//!   two cannot say different things;
//! - **one overflow control** at the right end: a glyph for the live link and the reloads, whose tooltip says both and the key hint.
//!   The problems count is never in it.
//!
//! **The line exists only while it is wanted.** It is spawned when the bands fold and despawned when they unfold, so Classic, which is
//! the three bars as they were, has no node of it, and the full menu bar is not drawn twice. Look folds the line with everything else.
//!
//! **Its height is the target floor** ([`crate::style::target_floor_at`]), `ceil(24 * s) / s` at the layout scale `s` it is laid at, so
//! no interface size rounds it under 24 px; the sheet's `bar_h` (26) still sizes the full bars.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, ComputedUiRenderTargetInfo};
use bevy_gooey::{ViewApp as _, ViewRoot};
use crate::view_host::ViewHostAppExt as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chrome::{self, Frame};
use crate::shell_view::ShellView;
use crate::words::{Word, Words, WordsAppExt as _};

/// **The line's view** (`src/views/one_line.yaml`): the row, its words and its counts.
const VIEW: &str = "one_line";

/// **What the line says in words** (`src/words/one_line.yaml`).
const NO_GAME: Word = Word("one_line.no_game");
const GAME_OK: Word = Word("one_line.game_ok");
const GAME_REFUSED: Word = Word("one_line.game_refused");
const RELOADS_APPLIED: Word = Word("one_line.reloads_applied");
const TIP: Word = Word("one_line.tip(link,reloaded,hint)");
const SELECTED: Word = Word("one_line.selected(count)");

/// Every word Rust says here, for the plugin's `require_words`.
const REQUIRED_WORDS: &[Word] = &[NO_GAME, GAME_OK, GAME_REFUSED, RELOADS_APPLIED, TIP, SELECTED];

/// **The line's mount** (`view_widgets::shell::one_line_mount`): the node that stands in the frame while the line is wanted, with the line's view on it.
#[derive(Component)]
pub struct OneLineMount;

/// **The line itself**, the one node a test and the layout find it by: the view's root row, marked `one_line_row`. The bars' own ground, hairline and
/// pointer rule are the line's (`ground_the_line`), as the bands they stand in for have them.
#[derive(Component, Default)]
#[component(on_add = ground_the_line)]
pub struct OneLine;

/// **The line is in the editor's own fill, with a hairline along the side that faces the room**, and the pointer on it is not on the map.
fn ground_the_line(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let ink = chrome::ink();
    world.commands().entity(entity).insert((
        BackgroundColor(ink.bar_bg),
        chrome::Ground(ink.bar_bg),
        chrome::BandGround,
        BorderColor::all(ink.panel_edge),
        bevy_gooey::InkFollow,
        bevy::picking::Pickable::IGNORE,
    ));
}

/// **The words of the line that are only words**, and which they are. The `one_line_state` source says each from the same functions the bars'
/// own readouts use, and an empty one is not shown (`Shown`), so it leaves no gap.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineWords {
    /// The project's folder name (what `Cmd+O` goes back to).
    Project,
    /// The open map's name, empty with none open.
    Map,
    /// The workspace the person is in.
    Workspace,
    /// What is selected: the piece's id when one is, `N selected` when several, empty when none.
    Selection,
    /// The Night Shift cue's sentence, empty when it has nothing to say.
    Cue,
}

/// **The problems count on the line.** It is also a [`chrome::ProblemsCount`], so the systems that write the status band's item write this
/// one (`show_problems_count`): the two are one reading. Quiet, closed until it has something to say, and not on the `Activate` bus.
#[derive(Component, Default)]
#[component(on_add = make_the_problems_item)]
pub struct LineProblems;

fn make_the_problems_item(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let mut commands = world.commands();
    commands.entity(entity).insert((chrome::ProblemsCount, bevy_gooey::Shown(false), bevy::picking::Pickable::IGNORE));
    // **`ControlText`, not `ButtonText`**: the item is deliberately not on the `Activate` bus, so its words must not claim to be a button's.
    chrome::the_words_of_a_quiet_item_are_a_control(&mut commands, entity, ());
}

/// **The jobs count on the line.** It is also a [`crate::jobs::JobsItem`] (the `jobs_item` mark beside it), written by the same system as the status band's.
#[derive(Component, Default)]
pub struct LineJobs;

/// **The overflow control**: one glyph for the live link and the reloads, and a tooltip that says both and the key hint.
#[derive(Component, Default)]
pub struct LineOverflow;

/// **The glyph when a game has answered and every file applied.**
pub const GLYPH_LIVE: char = '\u{25cf}';
/// **The glyph when no game has answered.**
pub const GLYPH_QUIET: char = '\u{25cb}';
/// **The glyph when a reload was refused or needs a restart.**
pub const GLYPH_WARN: char = '\u{25b2}';

/// **Registers the line's marks, its source and its words.**
pub struct OneLinePlugin;

impl Plugin for OneLinePlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.view_mark::<OneLine>("one_line_row")
            .view_mark::<LineProblems>("one_line_problems")
            .view_mark::<LineJobs>("one_line_jobs")
            .view_mark::<LineOverflow>("one_line_overflow")
            .view_data_mark::<LineWords>("one_line_words")
            .add_view_source("one_line_state", one_line_state)
            .require_words(REQUIRED_WORDS);
    }
}

/// **Does the shell want the line?** While the bands are folded and Look is not: Look owns the whole window, and Work has the bars.
pub fn wanted(view: ShellView) -> bool {
    view.bands_hidden && !view.zen
}

/// **Spawn the line when it is wanted and gone, and let go of one that is not in this frame.** A door switch sweeps the frame and the
/// line with it; the next frame's line is spawned here, in the frame the switch is made. The line's view is read by `view_host::sync_views`,
/// so this runs after it.
pub(crate) fn keep_the_line_up(
    mut commands: Commands,
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    lines: Query<(Entity, Option<&ChildOf>), With<OneLineMount>>,
) {
    let Some(frame) = frame else { return };
    if !wanted(*view) {
        return;
    }
    let mut standing = false;
    for (line, parent) in &lines {
        if parent.map(ChildOf::parent) == Some(frame.root) {
            standing = true;
        } else {
            commands.entity(line).despawn();
        }
    }
    if standing {
        return;
    }
    let line = commands.spawn((ViewRoot { view: VIEW.to_owned() }, crate::view_widgets::shell::one_line_mount())).id();
    commands.entity(frame.root).insert_children(0, &[line]);
}

/// **Take the line down when the bands are back, or Look has the window.** The Art control is moved out first by
/// [`crate::shell_view::float_the_art_share`], which runs before this, so it is never swept with the line.
pub(crate) fn drop_the_line(mut commands: Commands, view: Res<ShellView>, lines: Query<Entity, With<OneLineMount>>) {
    if wanted(*view) {
        return;
    }
    for line in &lines {
        commands.entity(line).despawn();
    }
}

/// One word of the line, as the view reads it: which it is, its words and whether it is shown.
fn word(which: LineWords, text: String) -> Value {
    json!({ "which": which, "shown": !text.is_empty(), "text": text })
}

/// **What the line says** (`src/views/one_line.yaml`): each word from the same functions the bars' own readouts use, and an empty one is taken out of the
/// row so its gap goes with it; the overflow's glyph, and its tooltip, which says the live link, the reloads and the key hint.
#[allow(clippy::too_many_arguments)]
fn one_line_state(
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    selection: Option<Res<crate::selection::Selection>>,
    drag: Option<Res<crate::editor::CloneDrag>>,
    chip: Option<Res<crate::follow::LookChip>>,
    game: Option<Res<crate::live::LiveGame>>,
    reloads: Option<Res<crate::live::EditorReloads>>,
    words: Res<Words>,
) -> Value {
    let held = drag.as_deref().and_then(|drag| drag.held_pieces());
    let cue = match (chip.as_deref().and_then(|chip| chip.sentence.as_deref()), open.is_some()) {
        (Some(sentence), true) => sentence.to_owned(),
        _ => String::new(),
    };
    let back = chrome::back_name(project.as_deref());
    let (glyph, tip) = overflow_words(game.as_deref(), reloads.as_deref(), &back, &words);
    json!({
        "project": word(LineWords::Project, back),
        "map": word(LineWords::Map, open.as_deref().map(|open| open.map.name.clone()).unwrap_or_default()),
        "workspace": word(LineWords::Workspace, workspace.as_deref().map(|w| w.label().to_owned()).unwrap_or_default()),
        "selection": word(LineWords::Selection, selection_words(selection.as_deref(), held, &words)),
        "cue": word(LineWords::Cue, cue),
        "glyph": glyph.to_string(),
        "tip": tip,
    })
}

/// **What is selected, in words**: the piece's id when one is, `N selected` when several or when a set is in hand, nothing otherwise.
pub fn selection_words(selection: Option<&crate::selection::Selection>, held: Option<usize>, words: &Words) -> String {
    let selected = |count: usize| words.format(SELECTED, &[("count", &count.to_string())]);
    match (selection.map(|s| s.ids()).unwrap_or_default(), held) {
        ([only], _) => only.clone(),
        (several, _) if several.len() > 1 => selected(several.len()),
        (_, Some(n)) => selected(n),
        _ => String::new(),
    }
}

/// **The overflow control's glyph and its tooltip**: the live link, the reloads and the key hint, in that order, one sentence each.
///
/// The glyph is one of three: [`GLYPH_WARN`] when a reload was refused or a restart is owed (the reloads' own readout says so),
/// [`GLYPH_LIVE`] when a game has answered and said ok, and [`GLYPH_QUIET`] otherwise.
pub fn overflow_words(game: Option<&crate::live::LiveGame>, reloads: Option<&crate::live::EditorReloads>, back: &str, words: &Words) -> (char, String) {
    let (said, kind) = reloads.map_or((String::new(), bevy_gooey::StatusKind::Info), |reloads| chrome::reload_readout(reloads.kinds()));
    let verdict = game.and_then(|game| game.verdict.as_ref());
    let link = match verdict {
        None => words.text(NO_GAME).to_owned(),
        Some(verdict) if verdict.ok => words.text(GAME_OK).to_owned(),
        Some(_) => words.text(GAME_REFUSED).to_owned(),
    };
    let glyph = if kind != bevy_gooey::StatusKind::Info {
        GLYPH_WARN
    } else if verdict.is_some_and(|verdict| verdict.ok) {
        GLYPH_LIVE
    } else {
        GLYPH_QUIET
    };
    let reloaded = if said.is_empty() { words.text(RELOADS_APPLIED).to_owned() } else { said };
    (glyph, words.format(TIP, &[("link", &link), ("reloaded", &reloaded), ("hint", &chrome::shortcut_hint_words(back))]))
}

/// **The line is the target floor tall, asked as a whole number of device pixels** (#731): `ceil(24 * s) / s` at the scale the layout is
/// about to use, written straight into `Node.min_height` (and, for the line itself, `Node.height`) in `PostUpdate`, as the floor every control has
/// (`style::floor_every_control`). The line's own ask is the floor already, so this only lifts the rounding; its title, the first control, is floored
/// the same way.
#[allow(clippy::type_complexity)]
pub(crate) fn floor_the_line(
    mut nodes: Query<
        (&mut Node, Option<&ComputedUiRenderTargetInfo>, Option<&ComputedNode>, Has<OneLine>),
        Or<(With<OneLine>, With<crate::menu_bar::LineTitle>)>,
    >,
) {
    for (mut node, target, laid, is_the_line) in &mut nodes {
        let scale = target
            .map(|target| target.scale_factor())
            .or_else(|| laid.map(|laid| laid.inverse_scale_factor().recip()))
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(1.0);
        let want = Val::Px(crate::style::target_floor_at(scale));
        if node.min_height != want {
            node.min_height = want;
        }
        if is_the_line && node.height != want {
            node.height = want;
        }
    }
}
