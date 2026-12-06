//! **The terminal's grid, which is a host widget** (`docs/design/hot-chrome.md` C4, HC-35, #802).
//!
//! A shell's screen is a grid of cells whose rows change with every byte the child prints, and each row is one `Text` with a `TextSpan` for each run of one colour
//! (`terminal_view::draw_the_terminal`). A view holds no text it computes from a cell, and a `for` keys a list of things, not the lines of a screen that scroll and rewrite
//! themselves: so the grid is the one interaction a view cannot express, and it is one host widget for the whole editor. This file is its node constructors, and nothing else: no
//! word, class or layout of a panel lives here. The pane around it (the grip, the bar, the find box and the cards) is a view (`src/views/terminal_pane.yaml`).
//!
//! - **`terminal_grid`** is the grid's own box: the body the rows are drawn into, the caret on one cell and the probe row the cell is measured from. It is a wrapper: the view
//!   gives it the find box, the self-test card and the invitation as children, which float over the rows.
//! - **[`pane_root`]** is the node a pane stands on where it meets the frame (or a screen that docks it): the view is its one child. Its height is the person's, remembered by the
//!   [`crate::terminal::Terminal`], and the grip, the window's fit and the maximise write it from then on; a view has no per-instance number to give it.

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;
use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::HostReason;
use crate::chrome;
use crate::terminal_pane::{CELL_PROBE, TERMINAL_MIN_H, TerminalBody, TerminalCaret, TerminalCaretGlyph, TerminalCellProbe, TerminalPaneRoot};

/// Why this file's widgets are written in Rust (C4): the rows of a terminal screen are drawn from cells, and rewritten from the emulator's screen as it changes.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **One row of the grid**: the pane's width and one text line tall, in a line, never shrinking.
///
/// **Logical, like every `Val::Px`**: Bevy multiplies it by the target's scale factor and `UiScale`, exactly as it does the row's text, so `height` is one text line on screen (the glyph
/// line's *physical* height drew every row 20 % taller than the cell the shell was sized for at the editor's `UiScale` of 1.2 (#310)). `draw_the_terminal` rewrites the height as the
/// metrics change, comparing before it writes.
pub fn row(index: usize, height: f32) -> impl Bundle {
    (
        bevy_gooey::sized(bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), height: Some(bevy_gooey::Extent::Px(height)), ..default() }),
        bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), shrink: Some(0.0), ..default() },
        crate::terminal_pane::TerminalRow(index),
        Pickable::IGNORE,
        Name::new(format!("terminal row {index}")),
    )
}

/// **What a row's own node holds**, beside its runs: an empty text that does not wrap (a long row is clipped by the body, never re-flowed by the layout engine), in the editor's
/// ink and the terminal's face at `scale`. Each colour run is a `TextSpan` child of it.
pub fn row_text(scale: f32) -> impl Bundle {
    (Text::new(String::new()), TextLayout::no_wrap(), TextColor(chrome::ink().text), crate::terminal_view::terminal_font(scale), Pickable::IGNORE)
}

/// **A refusal drawn in the pane's ink**, as the first row's only child: a shell that would not start is a sentence on screen rather than an empty box.
pub fn problem(problem: &str) -> impl Bundle {
    (Text::new(problem.to_owned()), TextColor(chrome::ink().danger), chrome::typed(chrome::text::LABEL), TextLayout::no_wrap(), Pickable::IGNORE)
}

/// **The node a terminal pane stands on**: a gooey sized column the window wide, `height` tall (at least `TERMINAL_MIN_H`), that never shrinks (the height is the person's, and a
/// body that shrank it would turn a remembered 320 px into whatever the docks left over), with a 1 px edge on top. The initial lengths are gooey's (`Sizing`); from the first frame
/// on the host owns them (`HostGeometry`, added by `terminal_pane::host_the_pane_geometry`), because the grip, the window's fit and the maximise write `height` and the maximise
/// writes `position_type` and the insets. **Collapsed is `Display::None`, written by the host's systems and followed by gooey (`ShownFollow`)**, which the caller adds: it starts
/// closed when the person left it so, because a hidden-but-laid-out pane would still take its height out of the screen.
pub fn pane_root(height: f32) -> impl Bundle {
    (
        bevy_gooey::sized(bevy_gooey::Sizing {
            width: Some(bevy_gooey::Extent::Percent(100.0)),
            height: Some(bevy_gooey::Extent::Px(height)),
            min_height: Some(bevy_gooey::Extent::Px(TERMINAL_MIN_H)),
            ..default()
        }),
        bevy_gooey::RowLayout { shrink: Some(0.0), ..default() },
        bevy_gooey::BorderPx(bevy_gooey::Sides { top: Some(crate::style::metrics().layout.edge_w), ..default() }),
        bevy_gooey::InkFollow,
        BackgroundColor(chrome::ink().panel_bg),
        BorderColor::all(chrome::ink().panel_edge),
        // **`Pickable::default()`, not `IGNORE`.** The body has to be clickable to take the keyboard and draggable to select — and `IGNORE` skips an entity *and everything below it*,
        // the trap `chrome::spawn_frame` records for the shell split's divider.
        Pickable::default(),
        TerminalPaneRoot,
        // **Its layer among its siblings** (#426): the pane stands where the frame puts it. While it covers the window it is a `GlobalZIndex` layer over the map's overlays
        // (`apply_the_maximise`, #435).
        ZIndex(0),
        Name::new("terminal"),
    )
}

/// **The mount of the terminal's context menu**: gooey's placed node with no side pinned, standing where the hand-built menu stood (a root of the screen), which takes no room; the
/// menu's panel inside it is absolute and hidden until it is opened.
pub fn menu_mount() -> impl Bundle {
    bevy_gooey::placed(UiRect::all(Val::Auto))
}

/// **The grid's own node**: a gooey sized column that grows into what the bar and the grip leave (no least height), **clipped, and not a `ScrollArea`**. The scrollback belongs to the
/// emulator (`TerminalScreen::scroll`): a layout scroll would move the *drawn* rows while the shell's history lives in the grid, which is two answers to one question; `clip` is what
/// stops a row painting over the status band. The body's inset on each side is the terminal's (neither is a step of the scale), and the rows are the draw system's.
fn grid(e: &mut EntityCommands) {
    let inset = crate::terminal_view::body_inset();
    e.insert((
        bevy_gooey::sized(bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), min_height: Some(bevy_gooey::Extent::Px(0.0)), clip: Some(true), ..default() }),
        bevy_gooey::RowLayout { direction: Some(FlexDirection::Column), ..default() },
        bevy_gooey::TextFlow { grow: Some(1.0), ..default() },
        bevy_gooey::Spacing {
            padding: bevy_gooey::Sides {
                top: Some(bevy_gooey::Space::Px(inset.y)),
                right: Some(bevy_gooey::Space::Px(inset.x)),
                bottom: Some(bevy_gooey::Space::Px(inset.y)),
                left: Some(bevy_gooey::Space::Px(inset.x)),
            },
            ..default()
        },
        BackgroundColor(chrome::ink().panel_bg),
        TerminalBody,
        Pickable::default(),
        // **A key the shell is reading goes no further** (#316): with the keyboard in the shell, `hold_the_keyboard` puts the screen's input focus on this body, and this stops every
        // focused key here, so Bevy's Tab navigation (an observer on the window) and a field's own key handling never see it.
        bevy_gooey::observe(|mut key: On<bevy::input_focus::FocusedInput<bevy::input::keyboard::KeyboardInput>>| {
            key.propagate(false);
        }),
        Name::new("terminal body"),
    ));
    e.with_children(|body| {
        body.spawn((
            // The caret is not a panel: it marks one cell of the shell's grid, exactly as a list's scrollbar overlay sits on its viewport, and `draw_the_terminal` moves it, writing its own
            // left, top, width and height each frame (`HostGeometry`). `placed` is `Pickable::IGNORE`, which the caret is.
            bevy_gooey::placed(UiRect::all(Val::Auto)),
            bevy_gooey::HostGeometry,
            BackgroundColor(chrome::ink().accent),
            BorderColor::all(chrome::ink().accent),
            // **Above the rows, its siblings** (#320): a block caret is a tint over its cell with the cell's character drawn on it, in that cell's own ink ([`TerminalCaretGlyph`]), so the
            // letter stays crisp through the tint rather than being dimmed by it.
            ZIndex(1),
            TerminalCaret,
            Name::new("terminal caret"),
            children![(
                Text::new(String::new()),
                TextColor(chrome::ink().text),
                TextLayout::no_wrap(),
                crate::terminal_view::terminal_font(1.0),
                TerminalCaretGlyph,
                Pickable::IGNORE,
                Name::new("terminal caret glyph"),
            )],
        ));
        // **The row the cell is measured from** ([`TerminalCellProbe`]): over the body's corner, hidden, never picked. Its size is `terminal_view`'s to keep, as the rows' is.
        body.spawn((
            bevy_gooey::placed_at(0.0, 0.0),
            Text::new(CELL_PROBE),
            TextLayout::no_wrap(),
            crate::terminal_view::terminal_font(1.0),
            Visibility::Hidden,
            TerminalCellProbe,
            Name::new("terminal cell probe"),
        ));
    });
}

/// **What floats over the grid stands on**: gooey's placed node at the body's top right (`body_inset().y` down, a panel's inset in), a hairline edge, in the editor's own colours (`InkFollow`),
/// above the rows and the caret, which are its siblings. The find box and the self-test card are two views' nodes that float over the rows it searches and the shell it reports on; neither
/// is a panel `chrome::Frame` places. **`placed` is `Pickable::IGNORE`**: the card is that (the pointer goes through it to the shell), and the find box puts `Pickable::default()` back over it.
pub fn float() -> impl Bundle {
    (
        bevy_gooey::placed(UiRect { top: Val::Px(crate::terminal_view::body_inset().y), right: Val::Px(chrome::space(chrome::STEP_PAD)), ..UiRect::all(Val::Auto) }),
        bevy_gooey::BorderPx(bevy_gooey::Sides::all(crate::style::metrics().layout.edge_w)),
        bevy_gooey::InkFollow,
        BackgroundColor(chrome::ink().bar_bg),
        BorderColor::all(chrome::ink().panel_edge),
        ZIndex(2),
    )
}

/// **Register this file's widgets.**
pub fn register(r: &mut ViewRegistry) {
    r.widget("terminal_grid", |e, _: &NoProps, _| grid(e));
}
