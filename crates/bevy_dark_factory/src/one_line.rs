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

use bevy::prelude::*;
use bevy::ui::{ComputedNode, ComputedUiRenderTargetInfo};

use crate::chrome::{self, Frame};
use crate::shell_view::ShellView;

/// **The line itself**, the one node a test and the layout find it by.
#[derive(Component)]
pub struct OneLine;

/// **The words of the line that are only words**, and which they are. The paint system writes each from the same functions the bars'
/// own readouts use, and takes a readout with nothing to say out of the row (so an empty one leaves no gap).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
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
/// one (`show_problems_count`): the two are one reading.
#[derive(Component)]
pub struct LineProblems;

/// **The jobs count on the line.** It is also a [`crate::jobs::JobsItem`], written by the same system as the status band's.
#[derive(Component)]
pub struct LineJobs;

/// **The overflow control**: one glyph for the live link and the reloads, and a tooltip that says both and the key hint.
#[derive(Component)]
pub struct LineOverflow;

/// **The room each word of the line keeps either side**, logical px: the row's gap is zero, so the words are spaced by this alone.
pub const LINE_WORD_PAD_PX: f32 = 8.0;

/// **The glyph when a game has answered and every file applied.**
pub const GLYPH_LIVE: char = '\u{25cf}';
/// **The glyph when no game has answered.**
pub const GLYPH_QUIET: char = '\u{25cb}';
/// **The glyph when a reload was refused or needs a restart.**
pub const GLYPH_WARN: char = '\u{25b2}';

/// **Where the line's problems and jobs are told about**, in words for the overflow tooltip's live-link sentence when no game has
/// answered. The editor reads a game's verdicts only with `--live`.
pub const NO_GAME_WORDS: &str = "no game has answered (verdicts are read with --live)";

/// **Does the shell want the line?** While the bands are folded and Look is not: Look owns the whole window, and Work has the bars.
pub fn wanted(view: ShellView) -> bool {
    view.bands_hidden && !view.zen
}

/// **Spawn the line when it is wanted and gone, and let go of one that is not in this frame.** A door switch sweeps the frame and the
/// line with it; the next frame's line is spawned here, in the frame the switch is made.
#[allow(clippy::too_many_arguments)]
pub(crate) fn keep_the_line_up(
    mut commands: Commands,
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    lines: Query<(Entity, Option<&ChildOf>), With<OneLine>>,
    live: Option<Res<crate::keys::Live>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    recents: Option<Res<crate::recent::RecentProjects>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    dev: Option<Res<crate::dev_mode::DevMode>>,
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
    spawn_the_line(&mut commands, &frame, live.as_deref().copied(), settings.as_deref(), recents.as_deref(), workspace.as_deref(), dev.is_some());
}

/// **Take the line down when the bands are back, or Look has the window.** The Art control is moved out first by
/// [`crate::shell_view::float_the_art_share`], which runs before this, so it is never swept with the line.
pub(crate) fn drop_the_line(mut commands: Commands, view: Res<ShellView>, lines: Query<Entity, With<OneLine>>) {
    if wanted(*view) {
        return;
    }
    for line in &lines {
        commands.entity(line).despawn();
    }
}

/// The line, built: a bar's row, its parts centred, never shrinking, the window wide and the floor tall, in the editor's own fill and
/// with a hairline along the side that faces the room.
fn spawn_the_line(
    commands: &mut Commands,
    frame: &Frame,
    live: Option<crate::keys::Live>,
    settings: Option<&crate::settings::EditorSettings>,
    recents: Option<&crate::recent::RecentProjects>,
    workspace: Option<&crate::workspace::Workspace>,
    development: bool,
) {
    let ink = chrome::ink();
    let line = commands
        .spawn((
            OneLine,
            Name::new("one line"),
            bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), shrink: Some(0.0), ..default() }),
            bevy_gooey::StyleClass::of("chrome-bar"),
            bevy_gooey::Sizing {
                width: Some(bevy_gooey::Extent::Percent(100.0)),
                height: Some(bevy_gooey::Extent::Px(crate::style::target_px())),
                ..default()
            },
            bevy_gooey::BorderPx(bevy_gooey::Sides { bottom: Some(1.0), ..default() }),
            bevy_gooey::InkFollow,
            BackgroundColor(ink.bar_bg),
            chrome::Ground(ink.bar_bg),
            chrome::BandGround,
            BorderColor::all(ink.panel_edge),
            bevy::picking::Pickable::IGNORE,
        ))
        .id();
    commands.entity(frame.root).insert_children(0, &[line]);
    crate::menu_bar::spawn_line_menu(commands, line, live, settings, recents, workspace, development);

    // **One line of words, never two**: a word is not wrapped and, when the window is narrow, the long ones (the project's name, the
    // cue's sentence) are clipped at the row's end while the short ones keep their width.
    let words = |which: LineWords, ink: Color, shrink: f32| {
        (
            which,
            Text::new(String::new()),
            TextColor(ink),
            chrome::typed(chrome::text::LABEL),
            TextLayout::no_wrap(),
            bevy_gooey::Role::Sized,
            bevy_gooey::Sizing { clip: Some(true), ..default() },
            bevy_gooey::Spacing {
                margin: default(),
                padding: bevy_gooey::Sides {
                    left: Some(bevy_gooey::Space::Px(LINE_WORD_PAD_PX)),
                    right: Some(bevy_gooey::Space::Px(LINE_WORD_PAD_PX)),
                    ..default()
                },
            },
            bevy_gooey::TextFlow { shrink: Some(shrink), min_width: Some(bevy_gooey::Extent::Px(0.0)), ..default() },
            bevy::picking::Pickable::IGNORE,
        )
    };
    commands.entity(line).with_children(|line| {
        line.spawn(words(LineWords::Project, ink.dim, 1.0));
        line.spawn(words(LineWords::Map, ink.text, 0.0));
        line.spawn(words(LineWords::Workspace, ink.dim, 0.0));
        line.spawn(words(LineWords::Selection, ink.dim, 0.0));
        line.spawn(bevy_gooey::spacer());
        line.spawn(words(LineWords::Cue, ink.key, 1.0));
        // **The Art control goes here**, before the counts (`float_the_art_share` puts it at the problems count's place).
        let problems = line
            .spawn((
                chrome::ProblemsCount,
                LineProblems,
                Name::new("line problems"),
                bevy_gooey::status_item_quiet(String::new()),
                bevy_gooey::Shown(false),
                bevy::picking::Pickable::IGNORE,
            ))
            .id();
        chrome::the_words_of_a_quiet_item_are_a_control(line.commands_mut(), problems, ());
        let jobs = line
            .spawn((
                crate::jobs::JobsItem,
                LineJobs,
                Name::new("line jobs"),
                bevy_gooey::status_item_quiet(String::new()),
                bevy_gooey::Shown(false),
                bevy::picking::Pickable::default(),
            ))
            .observe(crate::jobs::open_on_click)
            .id();
        chrome::the_words_of_a_quiet_item_are_a_control(line.commands_mut(), jobs, ());
        let mut overflow = chrome::chip(line, LineOverflow, &GLYPH_QUIET.to_string(), chrome::text::CONTROL, ink.text, ink.bar_bg, ink.panel_edge);
        overflow.insert((
            Name::new("line overflow"),
            bevy_gooey::Tooltip::new(String::new()),
            bevy_gooey::TextFlow { shrink: Some(0.0), ..default() },
        ));
    });
}

/// **The line's words, painted from what the bars' own readouts read.** Each is compared before it is written, and one with nothing to
/// say is taken out of the row so its gap goes with it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn paint_the_line(
    project: Option<Res<crate::project::Project>>,
    open: Option<Res<crate::project::OpenMap>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    selection: Option<Res<crate::selection::Selection>>,
    drag: Option<Res<crate::editor::CloneDrag>>,
    chip: Option<Res<crate::follow::LookChip>>,
    game: Option<Res<crate::live::LiveGame>>,
    reloads: Option<Res<crate::live::EditorReloads>>,
    mut words: Query<(&LineWords, &mut Text, &mut Node)>,
    mut overflow: Query<(&Children, &mut bevy_gooey::Tooltip), With<LineOverflow>>,
    mut texts: Query<&mut Text, Without<LineWords>>,
) {
    if words.is_empty() {
        return;
    }
    let held = drag.as_deref().and_then(|drag| drag.held_pieces());
    for (which, mut text, mut node) in &mut words {
        let said = match which {
            LineWords::Project => chrome::back_name(project.as_deref()),
            LineWords::Map => open.as_deref().map(|open| open.map.name.clone()).unwrap_or_default(),
            LineWords::Workspace => workspace.as_deref().map(|w| w.label().to_owned()).unwrap_or_default(),
            LineWords::Selection => selection_words(selection.as_deref(), held),
            LineWords::Cue => match (chip.as_deref().and_then(|chip| chip.sentence.as_deref()), open.is_some()) {
                (Some(sentence), true) => sentence.to_owned(),
                _ => String::new(),
            },
        };
        let display = if said.is_empty() { Display::None } else { Display::Flex };
        if node.display != display {
            node.display = display;
        }
        if text.0 != said {
            text.0 = said;
        }
    }
    let (glyph, tip) = overflow_words(game.as_deref(), reloads.as_deref(), &chrome::back_name(project.as_deref()));
    for (kids, mut tooltip) in &mut overflow {
        if tooltip.text != tip {
            tooltip.text.clone_from(&tip);
        }
        for kid in kids.iter() {
            if let Ok(mut text) = texts.get_mut(kid) {
                let glyph = glyph.to_string();
                if text.0 != glyph {
                    text.0 = glyph;
                }
            }
        }
    }
}

/// **What is selected, in words**: the piece's id when one is, `N selected` when several or when a set is in hand, nothing otherwise.
pub fn selection_words(selection: Option<&crate::selection::Selection>, held: Option<usize>) -> String {
    match (selection.map(|s| s.ids()).unwrap_or_default(), held) {
        ([only], _) => only.clone(),
        (several, _) if several.len() > 1 => format!("{} selected", several.len()),
        (_, Some(n)) => format!("{n} selected"),
        _ => String::new(),
    }
}

/// **The overflow control's glyph and its tooltip**: the live link, the reloads and the key hint, in that order, one sentence each.
///
/// The glyph is one of three: [`GLYPH_WARN`] when a reload was refused or a restart is owed (the reloads' own readout says so),
/// [`GLYPH_LIVE`] when a game has answered and said ok, and [`GLYPH_QUIET`] otherwise.
pub fn overflow_words(game: Option<&crate::live::LiveGame>, reloads: Option<&crate::live::EditorReloads>, back: &str) -> (char, String) {
    let (said, kind) = reloads.map_or((String::new(), bevy_gooey::StatusKind::Info), |reloads| chrome::reload_readout(reloads.kinds()));
    let verdict = game.and_then(|game| game.verdict.as_ref());
    let link = match verdict {
        None => NO_GAME_WORDS.to_owned(),
        Some(verdict) if verdict.ok => "a game answered, and took the last reload".to_owned(),
        Some(_) => "a game answered, and refused the last reload".to_owned(),
    };
    let glyph = if kind != bevy_gooey::StatusKind::Info {
        GLYPH_WARN
    } else if verdict.is_some_and(|verdict| verdict.ok) {
        GLYPH_LIVE
    } else {
        GLYPH_QUIET
    };
    let reloaded = if said.is_empty() { "every file applied".to_owned() } else { said };
    (glyph, format!("Live link: {link}  ·  Reloads: {reloaded}  ·  {}", chrome::shortcut_hint_words(back)))
}

/// **The line is the target floor tall, asked as a whole number of device pixels** (#731): `ceil(24 * s) / s` at the scale the layout is
/// about to use, written straight into `Node.min_height` in `PostUpdate`, as the floor every control has (`style::floor_every_control`).
/// The line's own ask is the floor already, so this only lifts the rounding; its title, the first control, is floored the same way.
#[allow(clippy::type_complexity)]
pub(crate) fn floor_the_line(
    mut nodes: Query<
        (&mut Node, Option<&ComputedUiRenderTargetInfo>, Option<&ComputedNode>),
        Or<(With<OneLine>, With<crate::menu_bar::LineTitle>)>,
    >,
) {
    for (mut node, target, laid) in &mut nodes {
        let scale = target
            .map(|target| target.scale_factor())
            .or_else(|| laid.map(|laid| laid.inverse_scale_factor().recip()))
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(1.0);
        let want = Val::Px(crate::style::target_floor_at(scale));
        if node.min_height != want {
            node.min_height = want;
        }
    }
}
