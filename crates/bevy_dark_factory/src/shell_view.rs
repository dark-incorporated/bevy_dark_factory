//! **The shell's scopes: what each one folds and what it keeps** (feedback-1794146831022, UX-26 #747).
//!
//! The note, from the editor: *"We should have a toggle that toggles into "Zen" mode, that hides all the UI and just sees
//! the game. Also, Cmd+B should toggle the left panel, like VSCode."*
//!
//! **This is the one statement of it.** Four places used to describe what Look hides and keeps — this header, the
//! chord function, the fold and `docs/guide/keys.md` — and they disagreed, three of them short of the toast layer
//! and the compass. Everything below is the shell's list, and the guide's keys page points at it rather than
//! repeating it.
//!
//! | Scope | Entered by | Folds | Keeps |
//! |---|---|---|---|
//! | **Work** | the bands chord and the Look chord, from where they lead; any dock, tab, badge or panel control | nothing | everything: the menu bar, the chrome bar, the workspace strip, the toolbar, both docks with their terminals, the status band, the empty-map prompt and the art |
//! | **Bands** | `Option+Cmd+B` (`Alt+Ctrl+B` elsewhere; `shell.bands`), a chord a keymap may move | the menu bar, the chrome bar, the toolbar and the status band | both docks with their terminals, the workspace strip, the divider, the viewport, the note pills and an open note card, the toast layer, the compass and the dwell card |
//! | **Look** | `Shift+Cmd+M` (`shell.zen`) and the `Art NN%` chip, both through `look_or_work` | the menu bar, the chrome bar, the workspace strip, the toolbar, both docks (the terminal with them), the status band, the empty-map prompt, and the split's first pane and its divider | the viewport, drawn through the window's whole body; the `Art NN%` chip floats on the root so the way back is on screen; the note pills and an open note card, the toast layer, the compass, the dwell card and **the workspace mark** (UX-28, #749: the workspace's icon, title and chord, a 24 px `Floats` mark above the compass), which are drawn over the viewport and not in a dock |
//! | **The left panel shut** | `Cmd+B` (`shell.left_panel`), Enter on the divider, the divider's South button, a double press | the shell split's first pane and, once the collapse has landed with nothing peeking, the left dock | everything else, unchanged: the chrome bar, the toolbar, the status band, the right dock and the bottom dock |
//! | **The terminal's level** | `Cmd+J` (`terminal.collapse`), the status band's `Terminal` control, a click in the pane | the terminal's own body when collapsed | the bands, both docks and the art: the terminal is a dock's page, so its four levels change only how much of the body it holds |
//! | **Compact** (UX-42, #764) | the editor's opening view where the binary says so ([`OpeningView`]), Window ▸ Reset layout, and `Option+Cmd+L` (`shell.classic`) from Classic | the four bands (`bands_hidden`), the left dock and the right dock, each to a **rail** (`rails`, `shell_rails`): the left dock is the split's first pane shut to the rail's width, the right dock is `Display::None` | the workspace strip, the divider, the viewport (0.85 of the window at 1280 x 720 on Map), the bottom dock, the `Art NN%` chip and the Night Shift's cue, floated out of the folded status band. The pointer resting on a rail floats its dock over the room with the room's rect unchanged; a click on its icon docks it |
//! | **Classic** | `Option+Cmd+L` from Compact | nothing: every fold given back, the layout the editor had before Compact | everything, as Work |
//!
//! **What is *not* in a scope's list is not folded by it.** The band set (`BandParts`, the chrome bar and the status
//! band) and the Look set (`ZenParts`, the door strip, the right dock and the split) are separate sets for that
//! reason, so a part added to one does not silently join the other.
//!
//! **The bands scope is a rung, not a corner of Look** — Blender's window-filling area keeps its menu bar and status
//! bar while the deeper level keeps nothing (Blender manual, Areas), and Photoshop's `Shift+Tab` hides every panel but
//! the tool-bound strips (Adobe, Hide or show panels). **Look is the deeper scope and it owns the whole window**, so the
//! Look chord clears the bands fold: leaving Look lands on Work whatever the shell was before, and no press leaves a
//! person in a scope they did not name.
//!
//! # The left panel is the shell split's collapsed pane (UI-R06, #336)
//!
//! **Hiding the left panel collapses the shell's gooey split**, as Enter on its divider does, and showing it restores
//! it: the panes slide on gooey's spring ([`bevy_gooey::SplitGlide`]) instead of the viewport jumping a pane's width, and the
//! collapsed pane **peeks** — the pointer resting on the divider floats the pane over the viewport at the width a restore would
//! give it, with the viewport still (gooey's `SplitPeek`, #69). **The shell asks for it with gooey's [`CollapseSplit`]**
//! (G-77, #88), triggered on the split: the one path the divider's own Enter, South button and double press take, so
//! `collapse_the_left_pane` synthesises no key and reaches into nothing of gooey's.
//!
//! **Except on a committed press on the shell's scope** (UX-27, #748): `land_the_committed_press` takes that glide
//! off in the frame it was made, so Look and the way back are one frame like reduced motion. Only `zen` counts — a
//! `Cmd+B` press, a drag, the peek and the divider's own Enter keep their slide.
//!
//! **Two numbers are the shell's to hold while it is collapsed.** The pane's floor ([`SplitMin::first`], which keeps a dragged
//! pane wide enough for a panel) is put to nothing so the pane can shut, and given back when a restore has landed; the
//! fraction a restore returns to is raised to that floor first, so the pane opens to the width the panel needs and the
//! glide has somewhere to go that the floor does not cut short.
//!
//! **A shut pane shows no dock.** Once the collapse has landed, nothing is peeking and the pane is as wide as nothing, the left
//! dock is `Display::None` ([`Folded`]): a node that lays out to nothing is how the badges and the census already tell a
//! hidden control from a shown one (`chrome::Control`), and a dock clipped to no width but still laid out would have its
//! badges drawn over the world and its widgets in the Tab order. A peek shows it again for as long as it floats.
//!
//! # How the rest goes
//!
//! **`Display::None`, and the frame is left as it is.** A hidden node lays out to nothing and the viewport node (which the world
//! is drawn through, `surface`) grows by flexbox into what the others leave. What each was before is kept on the node
//! ([`Folded`]) and put back, so a part that was hidden for another reason (the collapsed terminal) stays hidden after Zen.
//! **The view is enforced every frame it is on**: a part another system raises (the terminal's own chord) is folded again the
//! next frame. Zen also folds the split's first pane and its divider, so no sliver of either stands in a bare window.
//!
//! **Session state, not a setting.** A person who left Zen mode on would open the editor to a bare viewport and no menu; the
//! left panel's state is likewise the session's. Neither is written to the user's file.

use bevy::prelude::*;
use bevy_gooey::{CollapseSplit, Role, SplitDivider, SplitFraction, SplitGlide, SplitMin, SplitPeek, SplitSaved};

use crate::chrome::{BottomDock, Frame, FrameSystems, ShellSplit};
use crate::confirm::Confirm;
use crate::empty_state::EmptyMapPrompt;
use crate::keys::{Context, Holder, Live};
use crate::menu_bar::EditorMenuBar;
use crate::screen::Screen;
use crate::terminal_pane::TerminalPaneRoot;
use crate::toolbar::Toolbar;
use crate::workspace::Workspace;

/// What the person has hidden of the shell this session.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellView {
    /// The left panel (and its pane) is hidden.
    pub left_hidden: bool,
    /// Zen mode: everything but the viewport is hidden.
    pub zen: bool,
    /// **The bands scope** (UX-26, #747): the menu bar, the chrome bar, the status band and the toolbar are out
    /// of the layout, and every dock, the workspace strip, the divider and the viewport are where Work left them.
    ///
    /// **A level between Work and Look**, as Blender's window-filling area keeps its menu bar and status bar while
    /// the deeper level keeps nothing (Blender manual, Areas). Look clears it, so a press never lands in a scope
    /// nobody named.
    pub bands_hidden: bool,
    /// **The bottom dock is asked for** (View ▸ Show reload panel): shown whatever the room, which is
    /// what a person on a short window with the terminal open (the default) has to do to read the reload state.
    pub reload_shown: bool,
    /// **The right dock is folded** (UX-42, #764): the way `left_hidden` folds the left one. Where the docks fold to
    /// rails ([`ShellView::rails`]) it leaves a rail at the window's right edge and a peek over the art; elsewhere it
    /// folds to nothing, as the left panel does in Classic.
    pub right_hidden: bool,
    /// **The docks fold to rails** (UX-42, #764): a folded dock leaves its icon column at the window's edge, and the
    /// pointer resting on it floats the dock over the room. Compact is the layout that has this on; Classic is today's,
    /// where a folded left panel leaves a seam and nothing else.
    pub rails: bool,
    /// **The left dock is unpinned: Floating, not Docked, whenever it is not folded** (UX-43, #765). The person's
    /// own choice, kept per workspace in their settings (`EditorSettings::dock_floats`) and remembered across a fold:
    /// folding a Floating dock and showing it again returns it to Floating. Only the Compact layout floats
    /// ([`ShellView::dock_state`]); Classic is the full layout, and in it nothing overlaps.
    pub left_floats: bool,
    /// **The right dock is unpinned** (UX-43, #765): see [`ShellView::left_floats`].
    pub right_floats: bool,
    /// **The right dock is open because a person's selection opened it** (UX-44, #766): shown as a Floating dock without
    /// touching [`ShellView::right_floats`], which is the person's saved pin. [`crate::inspector_follow`] is its one writer
    /// besides the pin and fold buttons, which clear it: a dock the follower opened goes back to its rail when the selection
    /// empties, and a dock the person took over (pinned, folded, opened from its rail) stays as they left it.
    pub right_follows: bool,
}

impl ShellView {
    /// **Classic**: today's layout, every band and both docks where Work leaves them. It is also `default()`, which
    /// is what a stepped editor opens in: see [`OpeningView`].
    pub const CLASSIC: ShellView = ShellView {
        left_hidden: false,
        zen: false,
        bands_hidden: false,
        reload_shown: false,
        right_hidden: false,
        rails: false,
        left_floats: false,
        right_floats: false,
        right_follows: false,
    };

    /// **Compact** (UX-42, #764): the menu bar, the chrome bar, the toolbar and the status band folded with the
    /// lighter scope of #747, the left dock on its rail and the right dock on its rail, and the room the rest.
    pub const COMPACT: ShellView = ShellView {
        left_hidden: true,
        zen: false,
        bands_hidden: true,
        reload_shown: false,
        right_hidden: true,
        rails: true,
        left_floats: false,
        right_floats: false,
        right_follows: false,
    };

    /// This view as Classic: every fold given back, and the bottom dock's own ask and the person's pins left as they
    /// made them (a pin is the person's choice of what a dock is when it is shown, not a fold).
    pub fn into_classic(self) -> ShellView {
        ShellView { reload_shown: self.reload_shown, left_floats: self.left_floats, right_floats: self.right_floats, ..ShellView::CLASSIC }
    }

    /// This view as Compact, the bottom dock's own ask and the person's pins left as they made them.
    pub fn into_compact(self) -> ShellView {
        ShellView { reload_shown: self.reload_shown, left_floats: self.left_floats, right_floats: self.right_floats, ..ShellView::COMPACT }
    }

    /// **What a dock is right now: Docked, Floating or Folded** (UX-43, #765).
    ///
    /// Folded is the fold (`left_hidden`, `right_hidden`; Zen folds both). A dock that is shown is Floating when the
    /// person unpinned it **and the layout floats** (Compact, [`ShellView::rails`]), and Docked otherwise: Classic is
    /// today's layout and takes room from the room.
    pub fn dock_state(self, side: crate::chrome::Side) -> DockState {
        let (hidden, floats) = match side {
            crate::chrome::Side::Left => (self.left_is_hidden(), self.left_floats),
            crate::chrome::Side::Right => (self.right_is_hidden(), self.right_floats || self.right_follows),
        };
        if hidden {
            DockState::Folded
        } else if floats && self.rails {
            DockState::Floating
        } else {
            DockState::Docked
        }
    }

    /// Is the right dock's column out of the layout? Zen takes it with everything else.
    pub fn right_is_hidden(self) -> bool {
        self.right_hidden || self.zen
    }
}

impl ShellView {
    /// Is the left panel's pane out of the layout? Zen takes it with everything else.
    pub fn left_is_hidden(self) -> bool {
        self.left_hidden || self.zen
    }

    /// Are the bands, the toolbar, the right dock and the terminal out of the layout?
    pub fn the_rest_is_hidden(self) -> bool {
        self.zen
    }

    /// **The shell's scope, as one word**: `work`, `bands` or `look` (`blueprint/state`'s `shell.scope`, UX-29 #750).
    pub fn scope(self) -> &'static str {
        if self.zen {
            "look"
        } else if self.bands_hidden {
            "bands"
        } else {
            "work"
        }
    }
}

/// **What a node's `display` was before the shell view folded it**, put back when the view lets go of it.
#[derive(Component, Debug)]
pub struct Folded(pub Display);

/// **What a dock is: Docked, Floating or Folded** (UX-43, #765). Per dock and per workspace; [`ShellView::dock_state`]
/// reads it off the view.
///
/// - **Docked** takes its room from the room (Classic).
/// - **Floating** is drawn out of the flow over the room: it keeps its width, carries [`crate::chrome::Floats`] so
///   `rects.art_share_net` takes it off the art, and is never under half opaque ([`crate::style::FLOAT_ALPHA_FLOOR`]).
/// - **Folded** leaves its rail at the window's edge (UX-42); resting the pointer on the rail floats it for as long as
///   the pointer stays, which is a peek and not a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockState {
    Docked,
    Floating,
    Folded,
}

/// The View menu's tick for the left panel.
#[derive(Component)]
pub struct LeftPanelItem;

/// The View menu's tick for Zen mode.
#[derive(Component)]
pub struct ZenItem;

/// The View menu's tick for the reload panel: the bottom dock, asked for.
#[derive(Component)]
pub struct ReloadPanelItem;

/// Everything Zen mode folds that has no field in the [`Frame`]: found by what it is.
type ZenParts = Or<(With<EditorMenuBar>, With<Toolbar>, With<TerminalPaneRoot>, With<EmptyMapPrompt>)>;

/// **The bands of the shell** (UX-26, #747): the menu bar and the toolbar, found by what they are as [`ZenParts`]
/// finds them. With the chrome bar and the status band — which the [`Frame`] names — they are what the bands scope
/// folds, and **nothing else is in this set**: the docks, the workspace strip, the divider and the viewport are
/// not, so keeping them needs no exception.
type BandParts = Or<(With<EditorMenuBar>, With<Toolbar>)>;

pub struct ShellViewPlugin;

impl Plugin for ShellViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(crate::one_line::OneLinePlugin)
            .init_resource::<ShellView>()
            .init_resource::<OpeningView>()
            .add_observer(reopen_the_folded_dock)
            .add_observer(the_art_share_flips_the_view)
            .add_observer(crate::shell_rails::open_the_dock_a_rail_stands_for)
            .add_observer(crate::dock_float::press_a_dock_control)
            .init_resource::<crate::dock_float::FloatingDocks>()
            .init_resource::<crate::dock_float::RoomCover>()
            .init_resource::<crate::inspector_follow::InspectorFollow>()
            .add_systems(
                Update,
                (
                    // **Once per run, on the first editor frame, after the settings files have been read**: the
                    // view the editor opens in (UX-42, #764). A person's saved layout is in `EditorSettings` only by then.
                    open_in_the_opening_view.after(crate::settings::sync_settings),
                    follow_the_saved_floats,
                    toggle_on_the_chords,
                    collapse_the_left_pane.after(FrameSystems),
                    give_the_bottom_dock_its_room.after(FrameSystems),
                    crate::shell_rails::keep_the_rails.after(FrameSystems).after(crate::view_host::sync_views),
                    crate::shell_rails::peek_the_right_dock,
                    fold_the_shell.after(FrameSystems),
                    // **The one line stands while the bands are folded** (UX-46, #768): spawned before the Art control is placed, so the control
                    // moves into it in the frame the fold is made, and taken down after the control has left it.
                    crate::one_line::keep_the_line_up.after(crate::view_host::sync_views),
                    crate::shell_rails::show_the_rails,
                    crate::dock_float::keep_the_dock_pins.after(FrameSystems).after(crate::view_host::sync_views),
                    crate::dock_float::float_the_docks,
                    crate::dock_float::show_the_dock_pins,
                    crate::dock_float::measure_the_cover,
                    keep_the_art_share.after(FrameSystems).after(bevy_gooey::ViewSet::Bind),
                    float_the_art_share,
                    crate::one_line::drop_the_line,
                    name_the_workspace_in_look,
                    paint_the_art_share,
                    tick_the_menu_rows,
                )
                    .chain()
                    .run_if(in_state(Screen::Editor)),
            )
            // **The right dock follows a person's selection** (UX-44, #766): after the selection has followed the lock this frame and
            // before the fold and the float are written from the view, so the dock is open in the frame after the click. Its own call
            // because the chain above is at the tuple's limit.
            .add_systems(
                Update,
                crate::inspector_follow::follow_the_selection
                    .after(follow_the_saved_floats)
                    .after(crate::selection::follow_the_lock)
                    .before(toggle_on_the_chords)
                    .run_if(in_state(Screen::Editor)),
            )
            // **The line is the target floor tall at the scale it is laid at** (#731), as every control is.
            .add_systems(PostUpdate, crate::one_line::floor_the_line.before(bevy::ui::UiSystems::Layout))
            // **After the frame's own ask, before gooey steps it**: the glide that ask inserted is the
            // one this takes off, and the edge to `update_split_glides` is what puts a sync point
            // between the two so layout reads the fraction where the press put it (#748).
            .add_systems(
                Update,
                land_the_committed_press
                    .after(collapse_the_left_pane)
                    .before(bevy_gooey::update_split_glides)
                    .run_if(in_state(Screen::Editor)),
            );
    }
}

/// **The two chords.** Not while a text field has the keys (a chord typed into a field is the field's), nor over a question.
///
/// **A terminal's hold is not a field's** (#667). With the pane raised at a quarter, `Ctrl+B` and
/// `Shift+Ctrl+M` reached nothing: `TerminalFocus` folded the shell into the same `Context::Typing` a
/// name being typed gives, so both chords were refused and the editor's own answer to "give the art
/// the window" did nothing in the one state a person would reach for it. The two are on
/// [`crate::chords::SKIPPED_BY_THE_SHELL`], the skip list every terminal has: the window reads them
/// on every platform, `Ctrl` or `Cmd` alike, exactly as VS Code's terminal lets `Ctrl+B` through to
/// fold its side bar. Every other chord stays the shell's.
///
/// **Zen mode gives the terminal's keyboard back**, or the keys that move the camera would go on
/// reaching a shell nobody can see.
// One per thing the press must ask — the keys, whose hands pressed them (UX-13, #742), the gate, the
// spelling of the chord, the focus it gives back, the view it moves and the toast it raises — exactly
// as `follow::take_the_follow_request` takes one per resource.
#[allow(clippy::too_many_arguments)]
fn toggle_on_the_chords(
    keys: Res<ButtonInput<KeyCode>>,
    live: Res<Live>,
    confirm: Res<Confirm>,
    bindings: Res<bevy_gooey::BindingSettings>,
    hands: Option<Res<crate::hands::Hands>>,
    mut focus: ResMut<crate::terminal_pane::TerminalFocus>,
    mut view: ResMut<ShellView>,
    mut commands: Commands,
) {
    // **The terminal's own hold is not a refusal** (#667); a field's is, and `Context::Typing` is
    // both. `Holder::Terminal` is the difference, so the gate asks the holder rather than the folded
    // context.
    let field_has_the_keys = live.0 == Context::Typing && live.2 != Holder::Terminal;
    let left_chord = crate::chords::chord(crate::chords::Fixed::ShellLeftPanel);
    let bands_chord = crate::chords::chord(crate::chords::Fixed::ShellBands);
    let zen_chord = crate::chords::chord(crate::chords::Fixed::ShellZen);
    let classic_chord = crate::chords::chord(crate::chords::Fixed::ShellClassic);
    let left = left_chord.just_pressed(&keys);
    let bands = bands_chord.just_pressed(&keys);
    let zen = zen_chord.just_pressed(&keys);
    let classic = classic_chord.just_pressed(&keys);
    if !(left || bands || zen || classic) || field_has_the_keys || confirm.is_open() {
        return;
    }
    if left {
        view.left_hidden = !view.left_hidden;
    }
    if bands {
        bands_or_work(&mut view, &bindings, &mut commands, by_an_agent(hands.as_deref()));
    }
    if zen {
        look_or_work(&mut view, &mut focus, &bindings, &mut commands, by_an_agent(hands.as_deref()));
    }
    if classic {
        classic_or_compact(&mut view);
    }
}

/// **The view the editor opens in, and Window ▸ Reset layout returns to** (UX-42, #764).
///
/// **Compact in the binary, Classic in a stepped editor.** `main` inserts [`OpeningView::shipped`]; the harness leaves
/// [`OpeningView::default`] (Classic, today's layout) unless a test asks for the shipped one
/// (`harness::build_headless_as_shipped`), so the 877 files that measure something other than the first screen go on
/// measuring what they measured. One value, read in two places (`open_in_the_opening_view` and
/// `app_verbs::reset_the_layout`): there is no second answer to "what does a fresh editor look like".
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningView(pub ShellView);

impl Default for OpeningView {
    fn default() -> Self {
        OpeningView(ShellView::CLASSIC)
    }
}

impl OpeningView {
    /// **What ships**: Compact.
    pub const fn shipped() -> Self {
        OpeningView(ShellView::COMPACT)
    }
}

/// **Open in the opening view, unless the person has a layout of their own for this workspace** (UX-42, #764).
///
/// A person's saved layout, and so the arrangement they chose, wins exactly as it does in `settings::resolve_with`:
/// the view stays Classic, which is the layout they saved, and nothing a person saved changes. **Once per run**: the
/// view is the session's (`screen::OWNERSHIP`), so a later door finds the view the first one left, and the person's
/// own folds are not undone by a workspace switch.
///
/// **The Classic chord is said once, ever** (the `changelog_seen` pattern, `Recent::classic_told`): a toast on the
/// first Compact an editor opens, and never again, whichever run it is.
#[allow(clippy::too_many_arguments)]
fn open_in_the_opening_view(
    opening: Res<OpeningView>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    recents: Option<Res<crate::recent::RecentProjects>>,
    bindings: Res<bevy_gooey::BindingSettings>,
    mut view: ResMut<ShellView>,
    mut opened: Local<bool>,
    mut commands: Commands,
) {
    if std::mem::replace(&mut *opened, true) {
        return;
    }
    let workspace = workspace.as_deref().copied().unwrap_or_default();
    if settings.is_some_and(|s| s.workspace_layout.contains_key(workspace.id())) {
        return;
    }
    *view = opening.0;
    if !view.rails {
        return;
    }
    let Some(file) = recents.as_deref().map(|r| r.0.clone()) else { return };
    match crate::recent::Recent::load(&file) {
        Ok(recent) if recent.classic_told => {}
        Ok(_) => {
            let chord = bindings.chord(crate::chords::chord(crate::chords::Fixed::ShellClassic));
            commands.spawn(bevy_gooey::toast(format!("Compact layout: {chord} brings the full layout back")));
            if let Err(e) = crate::recent::mark_classic_told(&file) {
                warn!("the Classic chord's toast was not remembered: {e}");
            }
        }
        Err(e) => warn!("the Classic chord is not said: {e}"),
    }
}

/// **A workspace's pins are the person's settings** (UX-43, #765): the docks a person unpinned in this workspace are
/// Floating whenever the layout floats and the dock is shown, and the view follows the saved entry whenever the
/// workspace or the settings move. A workspace with no entry is pinned, so a person who never unpinned anything has no
/// key in their file.
///
/// **Compared before writing**, and remembered by what was last applied rather than by change detection: the pin
/// gesture writes the view and the entry together, so a settled editor finds nothing to do.
fn follow_the_saved_floats(
    settings: Option<Res<crate::settings::EditorSettings>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    mut view: ResMut<ShellView>,
    mut applied: Local<Option<(&'static str, crate::settings::DockFloats)>>,
) {
    let workspace = workspace.as_deref().copied().unwrap_or_default();
    let saved = settings.as_deref().and_then(|s| s.dock_floats.get(workspace.id()).copied()).unwrap_or_default();
    if *applied == Some((workspace.id(), saved)) {
        return;
    }
    *applied = Some((workspace.id(), saved));
    if view.left_floats != saved.left || view.right_floats != saved.right {
        view.left_floats = saved.left;
        view.right_floats = saved.right;
    }
}

/// **The Classic layout, or back to Compact** (UX-42, #764): one function for `shell.classic`'s chord, View ▸ Classic
/// layout and an agent's `run_command`, so the doors cannot disagree about what a press does.
///
/// **Classic is the folds given back, nothing else.** The dock tree on screen is the person's and is not touched: a
/// fresh editor's tree is the workspace's default in both layouts, so Classic is today's layout exactly, and a person
/// who has dragged a panel keeps the panel where they put it. The view is the session's and is never written to the
/// settings file: this press is a look at the other layout, not a decision to keep it, and the next run opens as the
/// editor opens.
pub fn classic_or_compact(view: &mut ShellView) {
    *view = if view.rails { view.into_classic() } else { view.into_compact() };
}

/// **The bands scope, or back to Work** (UX-26, #747): the menu bar, the chrome bar, the toolbar and the status
/// band fold, and every dock stays where it was. The same function serves `shell.bands`'s chord and any other
/// door this scope grows, so two doors cannot disagree about what a press does.
///
/// **Look is the deeper scope, so this press leaves it** (#747): a bands press in Look lands on Work, not on the
/// bands, since Look owns the whole window and a rung above it is not a scope a person named.
///
/// **The toast is for the fold only**, as Zen's is: the status band it would be read from goes with the fold, so
/// nothing on screen can say the chord brings them back. Work needs no toast — the bands are the answer.
fn bands_or_work(
    view: &mut ShellView,
    bindings: &bevy_gooey::BindingSettings,
    commands: &mut Commands,
    by_an_agent: bool,
) {
    view.zen = false;
    view.bands_hidden = !view.bands_hidden;
    if view.bands_hidden {
        let bands_chord = crate::chords::chord(crate::chords::Fixed::ShellBands);
        let toast = if by_an_agent {
            format!("{} folded the bands: {} brings them back", crate::follow::THE_AGENT, bindings.chord(bands_chord))
        } else {
            format!("Bands folded: {} brings them back", bindings.chord(bands_chord))
        };
        commands.spawn(bevy_gooey::toast(toast));
    }
}

/// **Whose hands asked for this**: the frame's own answer (`crate::hands::Hands`), so a `shell.zen` the
/// Night Shift ran says so and a person's key does not. `Hands` marks the frame a chord went down in and
/// the one after, so an agent's press read in `Update` is still the agent's.
fn by_an_agent(hands: Option<&crate::hands::Hands>) -> bool {
    hands.is_some_and(|hands| hands.source() == crate::ops::Source::Agent)
}

/// **Look, or back to Work** (#669): Zen mode begun or ended, as `shell.zen`'s chord and the status band's
/// `Art` control both ask — one function, so the two doors cannot disagree about what a press does.
///
/// **Look is Zen** (the owner, 2026-11-27: *"two states, Work and Look … Both map onto `ShellView { left_hidden,
/// zen }"*): both side docks, the chrome bar, the toolbar, the panel tab row and the status band go, and the art
/// gets the window. **Work is the layout the person had**, so `left_hidden` is not touched and a second press
/// gives back exactly what the first took. Look gives the terminal's keyboard back, or the keys that move the
/// camera would go on reaching a shell nobody can see.
///
/// **The toast says whose the press was** (UX-13, #742): a shell folded by the Night Shift is a change the
/// person did not make, and the status note that would say so is inside the part Zen folds. So an agent's
/// press names the agent in the toast, and a person's — chord, `Art` control or menu row — says what it
/// always said.
///
/// **The press lands in its own frame** (UX-27, #748): [`land_the_committed_press`] reads the move of `zen` that
/// this and the other doors to it make — View ▸ Zen mode and `bands_or_work`'s step out of Look — and takes the
/// split's glide off, so the whole shell is at its Work or Look size in the frame the press is made rather than
/// sliding there behind the map.
fn look_or_work(
    view: &mut ShellView,
    focus: &mut crate::terminal_pane::TerminalFocus,
    bindings: &bevy_gooey::BindingSettings,
    commands: &mut Commands,
    by_an_agent: bool,
) {
    view.zen = !view.zen;
    // **Look owns the whole window, and it ends on Work** (UX-26, #747): a bands fold that stood before Look is
    // given back with it, so the chord that leaves Look never lands in a scope the person did not name. **Where
    // the docks fold to rails it ends on Compact** (UX-42, #764): the layout the person left is the one that
    // comes back, since the rails and the folded docks never moved and a Compact with its bands shown is not a
    // layout either of the two names.
    view.bands_hidden = !view.zen && view.rails;
    if view.zen {
        focus.release();
        let zen_chord = crate::chords::chord(crate::chords::Fixed::ShellZen);
        let toast = if by_an_agent {
            format!("{} turned Zen on: {} brings the editor back", crate::follow::THE_AGENT, bindings.chord(zen_chord))
        } else {
            format!("Zen mode: {} brings the editor back", bindings.chord(zen_chord))
        };
        commands.spawn(bevy_gooey::toast(toast));
    }
}

/// Where the shell's collapse of the left pane stands. The float is the pane's floor, [`SplitMin::first`], as the shell
/// authored it.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Collapse {
    /// The pane is open, or collapsed by someone else.
    #[default]
    Open,
    /// The shell pressed Enter on the divider to collapse, and gooey has not answered yet.
    Asking(f32),
    /// The shell's collapse stands (or is sliding in); the floor is given back at a restore.
    Held(f32),
    /// A restore is under way; the floor is given back when its glide has landed.
    Giving(f32),
}

/// **Ask the shell split to collapse its first pane, or give it back**: gooey's [`CollapseSplit`], the one path the divider's
/// Enter, South button and double press take too, so the slide, the saved fraction, the peek and the one
/// `ValueChange<f32>` are the same whoever asks. Asking for the state the split is in does nothing.
fn ask_the_split(commands: &mut Commands, split: Entity, collapsed: bool) {
    commands.trigger(CollapseSplit { entity: split, collapsed });
}

/// **A committed press on the shell's scope lands the split in its own frame** (UX-27, #748).
///
/// Look folds the whole shell in the press frame, and on the way back the bars returned at once while the left
/// pane glided in on gooey's 0.3 s spring — 18 to 29 frames at 60 Hz, with the `Art NN%` label counting through
/// shares the editor never rests at. A committed stroke that animates after it is slower and leaves people less
/// oriented than one that lands (Declé et al. 2009, 10.1145/1613858.1613899), and reduced motion already lands a
/// press in the frame it is made.
///
/// So this is the one thing the shell does with gooey's glide: **the frame a press changes the shell's scope, the
/// glide the collapse or the restore inserted comes straight off**, and the split is laid out at the fraction the
/// press put it at. Nothing else is touched — the collapse is still gooey's [`CollapseSplit`] and the fraction,
/// the saved fraction and the floor are still gooey's own writes, so there is no second collapse path.
///
/// **What keeps its slide is what is not this press**: `Cmd+B` (the left panel alone, which never moves the
/// zen fold and is pinned by `the_left_dock_slides_and_peeks_under_the_pointer`), the person's drag on the
/// divider, the peek under the pointer, the divider's Enter and South button, and the bottom dock's own room.
fn land_the_committed_press(
    view: Res<ShellView>,
    splits: Query<Entity, With<ShellSplit>>,
    glides: Query<(), With<SplitGlide>>,
    mut scope: Local<Option<(bool, bool)>>,
    mut seen: Local<Option<Entity>>,
    mut opening: Local<bool>,
    mut commands: Commands,
) {
    // The scope is `zen` and the layout (`rails`): the bands fold and the left panel leave the split's room as it was,
    // so a press on either keeps the pane's slide. A press that flips the scope is a chord, the `Art` chip, a menu row
    // or an agent's `shell.zen` or `shell.classic`, and all of them are committed.
    let now = (view.zen, view.rails);
    let pressed = scope.replace(now).is_some_and(|before| before != now);
    // **A door opens in the layout it is in** (UX-42, #764): a split this system has not seen is one the frame has just
    // spawned, and a Compact editor opens with its left dock already folded, so the collapse that follows lands where
    // it goes rather than gliding shut over the first second of a person's work. It is asked for once the split is laid
    // out, which may be some frames on, so the wish is kept until a glide has been taken off.
    for split in &splits {
        if *seen != Some(split) {
            *seen = Some(split);
            *opening = view.left_is_hidden();
        }
    }
    if !(pressed || *opening) {
        return;
    }
    for split in &splits {
        if glides.contains(split) {
            commands.entity(split).remove::<SplitGlide>();
            *opening = false;
        }
    }
}

/// What the shell reads of its split to collapse it.
type ShellSplitRead = (
    Entity,
    &'static mut SplitFraction,
    &'static mut SplitMin,
    &'static ComputedNode,
    &'static Children,
    Has<SplitSaved>,
    Has<SplitGlide>,
);

/// **Collapse the left pane while the view says it is hidden, restore it when it is not** — see the module's header.
///
/// One state per frame: [`Collapse`]. A person who docks the peek, or drags the divider, while the view says hidden has
/// opened the pane by hand, and the view follows them (the tick and the chord agree) rather than collapsing it again.
/// **A split that is not the one it last looked at starts over** (the frame is spawned on each door, with its own pane open
/// and its own floor): the view is session state and stays, so the new split is collapsed to match it, not mistaken for one
/// a person has opened.
#[allow(clippy::too_many_arguments)]
fn collapse_the_left_pane(
    mut view: ResMut<ShellView>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    mut splits: Query<ShellSplitRead, With<ShellSplit>>,
    roles: Query<&Role>,
    dividers: Query<&ComputedNode, With<SplitDivider>>,
    mut state: Local<Collapse>,
    mut looked_at: Local<Option<Entity>>,
    mut commands: Commands,
) {
    let Ok((split, mut fraction, mut min, node, kids, collapsed, gliding)) = splits.single_mut() else { return };
    if *looked_at != Some(split) {
        *looked_at = Some(split);
        *state = Collapse::Open;
    }
    let Some(divider) = kids.iter().find(|kid| matches!(roles.get(*kid), Ok(Role::SplitDivider))) else { return };
    // **Not where the panel takes the centre** (#694): there the first pane is the body itself, and hiding it would leave
    // nothing, so `Cmd+B` waits for a workspace with a viewport to give the room to.
    // **A Floating left dock shuts the pane too** (UX-43, #765): the dock stands over the room on the body
    // ([`crate::dock_float::float_the_docks`]) and the pane it left is shut to the rail's width, as a Folded dock's is, so the
    // room is what the split has left and the dock takes none of it.
    let want = (view.left_is_hidden() || view.dock_state(crate::chrome::Side::Left) == DockState::Floating) && !workspace.is_some_and(|w| w.panel_takes_the_centre());
    match *state {
        Collapse::Open if want => {
            // Laid out, or there is no room to answer for: gooey's collapse reads the same room and does nothing without it.
            let bar = dividers.get(divider).map_or(0.0, |d| d.size().x * d.inverse_scale_factor());
            let extent = node.size().x * node.inverse_scale_factor() - bar;
            if extent <= 0.0 || collapsed {
                return;
            }
            let floor = min.first;
            // What a restore gives back is never under the floor, so the pane opens to the width its panel needs.
            //
            // **Not where the docks fold to rails** (UX-42, #764): there the pane is shut by a layout and not by a person, so
            // the fraction stays the one `size_the_shell_split` wrote, which is the one Classic opens with. Raising it
            // would hand the pane to the person (`SplitUnsized` goes when another writer moves the fraction) and Classic,
            // chosen from Compact, would be ten pixels wider than the layout it is named for.
            let at_least = (floor / extent).clamp(0.0, 1.0);
            if fraction.0 < at_least && !view.rails {
                fraction.0 = at_least;
            }
            // **Down to the rail's width where the docks fold to rails, to nothing otherwise** (UX-42, #764).
            min.first = if view.rails { crate::shell_rails::RAIL_W_PX } else { 0.0 };
            ask_the_split(&mut commands, split, true);
            *state = Collapse::Asking(floor);
        }
        Collapse::Open => {}
        Collapse::Asking(floor) => {
            if collapsed {
                *state = Collapse::Held(floor);
            } else {
                // gooey did not take it (no room yet): the floor goes back and the next frame asks again.
                min.first = floor;
                *state = Collapse::Open;
            }
        }
        Collapse::Held(floor) => {
            // **A rail is a width, not a fraction** (UX-42, #764). gooey collapsed the pane to its floor as a fraction of the
            // room the split had that frame, and the room moves under it: the right dock folds in the frame a Compact
            // press is made (the split grows by its width) and a window is resized. The fraction is held at the rail's
            // width of the room there is now, so the pane stays the rail and the room's rect is the same on every road to
            // Compact.
            if collapsed && want && view.rails {
                let bar = dividers.get(divider).map_or(0.0, |d| d.size().x * d.inverse_scale_factor());
                let extent = node.size().x * node.inverse_scale_factor() - bar;
                if extent > 0.0 {
                    let rail = (crate::shell_rails::RAIL_W_PX / extent).clamp(0.0, 1.0);
                    if fraction.0 != rail {
                        fraction.0 = rail;
                    }
                }
            }
            if collapsed && !want {
                ask_the_split(&mut commands, split, false);
                *state = Collapse::Giving(floor);
            } else if !collapsed && !gliding {
                // Docked by the person: the pane is open and the view says so.
                if want && !view.zen {
                    view.left_hidden = false;
                }
                *state = Collapse::Giving(floor);
            }
        }
        Collapse::Giving(floor) => {
            if collapsed && want {
                // Hidden again before it opened: collapse from where it is drawn.
                ask_the_split(&mut commands, split, true);
                *state = Collapse::Asking(floor);
            } else if !collapsed && !gliding {
                min.first = floor;
                *state = Collapse::Open;
            }
        }
    }
}

/// **The bottom dock: asked for, or given the room** (UI-61, #247). The one writer of its `display`.
///
/// A 148-px row under the body is taken from the body, and at the editor's reference window (1280 x
/// 720, terminal open) that left the inspector 24 px of visible height and the Kit tabs' badge legends
/// under the dock. So, unless the person has asked for it (View ▸ Show reload panel, [`ShellView::reload_shown`]),
/// the dock is a row only when the workbench keeps the sheet's `workbench_floor_h` beside it: `Display::None`
/// otherwise, which lays out to nothing and leaves no text for the census to find drawn outside a
/// clip. **The room is the body plus the dock's own row, whether it is shown or not**, so showing it
/// does not change the answer the next frame (no flicker at the threshold).
///
/// **And less the workspace strip's row where the strip is not a row** (#670). A workspace with one
/// panel folds its tab into the chrome bar and the body has the height its row took: the Kit's row at
/// the running text size ([`crate::surface::tab_row_at`], measured: 35 at 100%, taller at large text),
/// the one height [`crate::surface::fit_interface_scale`] adds for the same row. The room is read as if
/// the row were there, so the window at which the dock comes is the one it was on every workspace
/// (1280 x 720 still has none) and the body keeps the row's height.
///
/// **A dock with nothing to report folds to its own tab bar** (#662). A project nobody has connected a
/// game to draws one dim line, and a 148-px strip for that line took 17.8% of a 1600 x 1000 window from
/// the art. When [`crate::editor::ReloadNews`] says the panel has no news, the strip's height is
/// [`LayoutMetrics::bottom_dock_tab_h`] and its pages are out of the layout — the tab bar stays drawn,
/// so the strip is still there to be opened, and the room it gives back is the body's. The
/// news is `refresh_reload_list`'s answer, which is the same pass that builds the lines, so the strip
/// and its content cannot disagree about whether there is anything to say.
///
/// **Zen mode hides it, and the frame Zen ends on reads Work's room from Work's own measurement.** [`fold_the_shell`]
/// does not touch the dock, so there is no stored display to put back (that put back a stale `Flex` for one frame
/// when the window had shrunk in Zen). And on that frame the body is still Zen's — the whole window — so reading it
/// would report room the Work layout does not have. So the body's height in Work is carried across the Look
/// ([`WorkBody`]), moved by however much the window itself moved while it lasted: the dock's row is then in its
/// Work place on the frame the press is made (#748), and a window that shrank during the Look still has no room
/// for it (`ending_zen_in_a_window_that_shrank_leaves_the_dock_hidden_at_once`).
///
/// **The body's height in Work, and the window it was measured in** (both logical px), or `None` before a Work
/// frame has been laid out — an editor opened straight into Look has nothing to answer with, and says no.
#[derive(Default)]
struct WorkBody(Option<(f32, f32)>);
#[allow(clippy::too_many_arguments)]
fn give_the_bottom_dock_its_room(
    view: Res<ShellView>,
    news: Option<Res<crate::editor::ReloadNews>>,
    frame: Option<Res<Frame>>,
    laid: Query<&ComputedNode>,
    mut docks: Query<&mut Node, With<BottomDock>>,
    mut sizing: Query<&mut bevy_gooey::Sizing>,
    roles: Query<(&Role, &ChildOf)>,
    // **The reload panel's page, by its own marker** (`ui::register_the_shell_panels` puts it there): the
    // one node this fold may take out of the layout.
    panels: Query<(Entity, &ChildOf), With<crate::editor::ReloadPanel>>,
    mut pages: Query<&mut Node, Without<BottomDock>>,
    mut work_body: Local<WorkBody>,
    mut zen_last_frame: Local<bool>,
) {
    let Some(frame) = frame else { return };
    let Ok(mut dock) = docks.get_mut(frame.bottom) else { return };
    let just_left_zen = std::mem::replace(&mut *zen_last_frame, view.the_rest_is_hidden()) && !view.the_rest_is_hidden();
    let layout = crate::style::metrics().layout;
    let interface_px = |node: &ComputedNode| node.size().y * node.inverse_scale_factor();
    let Some(window) = laid.get(frame.root).ok().map(interface_px) else { return };
    // **Work's body height, measured in Work**: the frame Zen ends on is still laid out as Zen (its body is the
    // whole window), so the measurement carried across is the one that answers, moved by the window's own change.
    let body_in_work = if view.the_rest_is_hidden() {
        None
    } else if just_left_zen {
        work_body.0.map(|(window_then, body_then)| body_then + (window - window_then))
    } else {
        let body = laid.get(frame.body).ok().map(interface_px);
        if let Some(body) = body {
            work_body.0 = Some((window, body));
        }
        body
    };
    // **The panel has news, or the person asked for it.**
    let reports = news.as_deref().is_none_or(crate::editor::ReloadNews::has_news) || view.reload_shown;
    let full = layout.bottom_dock_h;
    let folded = layout.bottom_dock_tab_h;
    let display = if view.the_rest_is_hidden() {
        Display::None
    } else if view.reload_shown {
        Display::Flex
    } else if let Some(body) = body_in_work {
        // **One floor, whatever the strip's height**: the room rule is a fact about the window and the
        // workbench, not about what the dock is showing. `the_bottom_dock_gives_way_in_the_reference_
        // window` pins that at 1280x720 there is no dock row at all — folded or not — and three
        // assertions in `the_reload_panel_is_a_gooey_dock_panel` pin the same floor from three sides.
        // A 29-px tab bar that slipped in under it would be a row those tests say is not there.
        //
        // The dock's own row is added whether it is showing or not, so the two answers are one inequality and
        // showing it cannot change the next frame's.
        let own_row = if dock.display == Display::None { 0.0 } else { laid.get(frame.bottom).map_or(0.0, interface_px) };
        let tab_row = crate::surface::tab_row_at(crate::chrome::text_scale());
        let folded_row = (tab_row - laid.get(frame.door_strip).map_or(0.0, interface_px)).max(0.0);
        if body + own_row - folded_row >= layout.workbench_floor_h + layout.bottom_dock_h { Display::Flex } else { Display::None }
    } else {
        // Nothing has measured Work's body yet, so there is no room to claim.
        Display::None
    };
    if dock.display != display {
        dock.display = display;
    }
    // **The height, and the page it leaves no room for** (#662). The dock's `Sizing` is the one writer
    // of its height, and gooey follows it.
    //
    // **The page is hidden through its own panel marker, not the dock's `TabPages`**: a bottom dock
    // holding a second panel (`a_dock_tab_reordered_glides_to_its_place` lays a `STATUS` one beside
    // `RELOAD`) has one `TabPages` node for both, and hiding that would lay both tabs' pages out to
    // nothing and put the two tabs at one point. The reload panel is what has nothing to report, so it
    // is what goes; another panel in the same strip is drawn as it always was.
    let want_h = if display == Display::Flex && !reports { folded } else { full };
    if let Ok(mut size) = sizing.get_mut(frame.bottom)
        && size.height != Some(bevy_gooey::Extent::Px(want_h))
    {
        size.height = Some(bevy_gooey::Extent::Px(want_h));
    }
    let hide_the_page = display == Display::Flex && !reports && only_the_reload_panel(&roles, frame.bottom);
    for (page, child_of) in &panels {
        if !under(child_of.parent(), frame.bottom, &roles) {
            continue;
        }
        let want = if hide_the_page { Display::None } else { Display::Flex };
        if let Ok(mut node) = pages.get_mut(page)
            && node.display != want
        {
            node.display = want;
        }
    }
}

/// **Does the bottom dock hold the reload panel and nothing else?** — the condition the fold needs
/// before it may take the panel's page out of the layout. A dock with a second panel in its group is
/// somebody else's strip, and its height is not this fold's to spend.
fn only_the_reload_panel(roles: &Query<(&Role, &ChildOf)>, dock: Entity) -> bool {
    let mut pages = 0usize;
    for (role, child_of) in roles.iter() {
        if *role == Role::TabPages && under(child_of.parent(), dock, roles) {
            pages += 1;
        }
    }
    // **One `TabPages` and one `TabList`, and the tabs are the reload panel's alone.** Counted from the
    // tabs rather than from the registry, because what a person sees is the tabs.
    let tabs = roles.iter().filter(|(role, child_of)| **role == Role::Tab && under(child_of.parent(), dock, roles)).count();
    pages == 1 && tabs <= 1
}

/// Is `entity` the bottom dock, or inside it? Walked upward so a change to what gooey puts between
/// them cannot break the fold.
fn under(entity: Entity, root: Entity, parents: &Query<(&Role, &ChildOf)>) -> bool {
    let mut at = Some(entity);
    while let Some(entity) = at {
        if entity == root {
            return true;
        }
        at = parents.get(entity).ok().map(|(_, child_of)| child_of.parent());
    }
    false
}

/// **A click on the dock's tab opens the strip** (#662): the tab bar is what a folded dock keeps, so it
/// is the door back to the full panel. Clicking a tab is a person asking for that panel, which is what
/// `reload_shown` means — so the View menu's tick and the click say the same thing.
///
/// The bottom dock holds one panel, so any click in its tab strip is the RELOAD tab's. A click in the
/// panel's own body is not this observer's: the strip is folded then, and there is no body to click.
fn reopen_the_folded_dock(
    mut click: On<bevy::picking::events::PointerClick>,
    frame: Option<Res<Frame>>,
    roles: Query<(&Role, &ChildOf)>,
    mut view: ResMut<ShellView>,
) {
    let Some(frame) = frame else { return };
    if view.reload_shown || !under(click.entity, frame.bottom, &roles) {
        return;
    }
    // **The tab strip, not the page**: a click that landed inside a panel's body is the panel's own
    // control, and folding never leaves one laid out.
    let in_the_strip = roles.get(click.entity).is_ok_and(|(role, _)| *role == Role::TabList)
        || roles
            .get(click.entity)
            .is_ok_and(|(_, child_of)| roles.get(child_of.parent()).is_ok_and(|(role, _)| *role == Role::TabList));
    if in_the_strip {
        click.propagate(false);
        view.reload_shown = true;
    }
}

/// **Fold what the view hides, and unfold what it has let go of.** Every frame the view is on, the same answer, so a part
/// another system raised is folded again; a settled shell costs one comparison per part.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fold_the_shell(
    view: Res<ShellView>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    frame: Option<Res<Frame>>,
    parts: Query<Entity, ZenParts>,
    bands: Query<Entity, BandParts>,
    splits: Query<(&Children, Has<SplitSaved>, Has<SplitGlide>, &SplitPeek), With<ShellSplit>>,
    roles: Query<&Role>,
    folded: Query<(Entity, &Folded)>,
    right_peeking: Query<(), With<crate::shell_rails::RightPeeking>>,
    mut nodes: Query<&mut Node>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    let centred = workspace.is_some_and(|w| w.panel_takes_the_centre());
    let mut fold: Vec<Entity> = Vec::new();
    if view.the_rest_is_hidden() {
        fold.extend(parts.iter());
        fold.extend([frame.chrome_bar, frame.door_strip, frame.status, frame.right]);
    } else if view.bands_hidden {
        // **The bands scope** (#747): the four bands go and nothing in the body does. The docks, the workspace strip
        // and the divider are not asked for here, so they stand where Work left them.
        fold.extend(bands.iter());
        fold.extend([frame.chrome_bar, frame.status]);
    }
    // **The right dock folded** (UX-42, #764): out of the layout like the left one, and back for as long as it peeks
    // ([`crate::shell_rails::peek_the_right_dock`] floats it over the room and says so with its marker). Zen has it
    // in the list above already.
    if view.right_hidden && !view.zen && right_peeking.is_empty() {
        fold.push(frame.right);
    }
    for (kids, collapsed, gliding, peek) in &splits {
        // The children come `[pane, divider, pane]`, and the second pane holds the viewport.
        let own = |kid: &Entity| roles.get(*kid).is_ok_and(|role| matches!(role, Role::SplitPane | Role::SplitDivider));
        if centred {
            // **A panel that takes the centre (#694)**: the divider and the viewport's pane go, and the first pane is the
            // body. Zen leaves that pane, because on this workspace the panel is what there is to see.
            fold.extend(kids.iter().filter(own).skip(1));
        } else if view.zen {
            // **The first pane and the divider only**.
            fold.extend(kids.iter().filter(own).take(2));
        }
        // **A shut pane shows no dock**: collapsed, landed, and nothing floating over the viewport.
        if view.left_is_hidden() && collapsed && !gliding && !peek.is_open() {
            fold.push(frame.left);
        }
    }

    for entity in &fold {
        let Ok(mut node) = nodes.get_mut(*entity) else { continue };
        if node.display != Display::None {
            if !folded.contains(*entity) {
                commands.entity(*entity).insert(Folded(node.display));
            }
            node.display = Display::None;
        }
    }
    for (entity, before) in &folded {
        if fold.contains(&entity) {
            continue;
        }
        if let Ok(mut node) = nodes.get_mut(entity) {
            node.display = before.0;
        }
        commands.entity(entity).remove::<Folded>();
    }
}

/// **The ticks say what the view is**, whichever way it changed: a chord, or the row.
fn tick_the_menu_rows(
    view: Res<ShellView>,
    left: Query<(Entity, Has<bevy_gooey::Checked>), With<LeftPanelItem>>,
    zen: Query<(Entity, Has<bevy_gooey::Checked>), With<ZenItem>>,
    reload: Query<(Entity, Has<bevy_gooey::Checked>), With<ReloadPanelItem>>,
    mut commands: Commands,
) {
    let mut tick = |item: Entity, ticked: bool, want: bool| match (want, ticked) {
        (true, false) => {
            commands.entity(item).insert(bevy_gooey::Checked);
        }
        (false, true) => {
            commands.entity(item).remove::<bevy_gooey::Checked>();
        }
        _ => {}
    };
    for (item, ticked) in &left {
        tick(item, ticked, !view.left_hidden);
    }
    for (item, ticked) in &zen {
        tick(item, ticked, view.zen);
    }
    for (item, ticked) in &reload {
        tick(item, ticked, view.reload_shown);
    }
}

/// **View ▸ Show left panel**: the tick is the panel shown.
pub fn toggle_the_left_panel(change: On<bevy_gooey::ValueChange<bool>>, mut view: ResMut<ShellView>) {
    view.left_hidden = !change.value;
}

/// **View ▸ Show reload panel**: the tick is the bottom dock asked for.
pub fn toggle_the_reload_panel(change: On<bevy_gooey::ValueChange<bool>>, mut view: ResMut<ShellView>) {
    view.reload_shown = change.value;
}

/// **View ▸ Zen mode.**
pub fn toggle_zen(change: On<bevy_gooey::ValueChange<bool>>, mut view: ResMut<ShellView>) {
    view.zen = change.value;
}

// ── the status band's `Art` control (#669) ─────────────────────────────────────────────────────

/// **The status band's `Art 32%` control** (#669): its label is the art's share of the window, and a click
/// is `look_or_work` — the same press as `shell.zen`'s chord, so `blueprint/run_command { id: "shell.zen" }`
/// reaches it.
///
/// The owner's decision (2026-11-27): *"two states, Work and Look. A status-band control labelled with the game
/// art's share of the window (e.g. `Art 32%`); click cycles Work (today's layout) ↔ Look (both side docks folded
/// and the chrome bar, toolbar, panel tab row and status band hidden except this control, so the art gets the
/// window)."* The label is the measurement, so a person can see what a press bought; it is
/// [`crate::ops_brp::measure_rects`] and [`crate::ops_brp::art_share`], the functions `blueprint/state`'s
/// `rects.art_share` is made by, so the band and the state report one number.
///
/// **In Look the band is folded with the rest, and the control is not**: `float_the_art_share` lifts it out of
/// the band onto the window's own root, floating at the bottom-right corner over the art, and puts it back where
/// it stood when Work returns. It takes no room in either place but the band's, so Look's art is the whole window
/// and the way back is still on screen.
#[derive(Component)]
pub struct ArtShare;

/// **What the control says**: `Art` and the share as a whole percent, `Art 32%`; `Art` alone before the first
/// layout has measured anything, never a made-up `0%`.
pub fn art_share_words(share: Option<f32>) -> String {
    share.map_or_else(|| "Art".to_owned(), |share| format!("Art {:.0}%", share * 100.0))
}

/// **What the next press does**, for the control's tooltip and its accessible name.
fn next_press_words(view: ShellView) -> &'static str {
    if view.the_rest_is_hidden() { "Work: give the editor back" } else { "Look: give the art the window" }
}

/// **The control, spawned at the status band's end** by `chrome::spawn_status_band`, after the hint: the band is
/// where the editor says what the whole shell is doing, and the hint's key badge settles to the hint's left, so
/// nothing is drawn over it. A chip, as the band's `Terminal` label is: one click is its gesture.
///
/// **The chip may be squeezed, and its own word may not wrap** (NS-25, #727). It is the band's last item, and at
/// 1024 x 640 the hint beside it is long enough that a shrinking chip wrapped `Art NN%` onto two lines: a 24-px
/// target became 38 px tall and hung 3.7 px below the window, which is `the_shell_keeps_its_floors_at_every_window`'s
/// third rule failing. Taking the wrap off alone was worse: a chip that refuses to shrink kept its full width, the row
/// squeezed the hint instead, and at text size 3.0 the band's prose wrapped to fourteen lines and pushed the
/// terminal's Invoke button 30 px below the window (`the_leds_word_is_the_size_of_the_text_beside_it` measured it).
/// So the chip gives way (`TextFlow { shrink: 1.0 }`) **and** its word stays on one line, clipping at the chip's own
/// width. `chrome::chip` leaves every other chip's word wrapping as it was (#494): a chip narrows by breaking there,
/// which is what the terminal tabs and the console pills are laid out for. Only this chip, whose words are two and
/// whose row is a fixed-height band, needs the break off.
pub fn spawn_the_art_share(band: &mut ChildSpawnerCommands) -> Entity {
    crate::view_widgets::shell::spawn_the_art_share_chip(band, ArtShare, &art_share_words(None), next_press_words(ShellView::default()).to_owned())
}

/// **The Art control stands in every frame, and this is the one place it is made** (#669). It stands in the status band right after the hint, as it did when the band
/// spawned it; [`float_the_art_share`] then takes it up to the one line, or out to the window's corner, as the view says.
///
/// **A live edit of `src/views/one_line.yaml` draws the line's row again**, and the control, which stands on the row while the bands are folded, goes with it, because a view
/// despawns the whole node it draws (`bevy_gooey::view`'s `respawn`; it keeps no child it did not draw). Standing the control from here, in whichever frame has none, is
/// how the line keeps it: the control has no state of its own, its label and tooltip are written from the view and the layout ([`paint_the_art_share`]).
///
/// A control under another frame's root is not this frame's: a switch lifts its frame's nodes out in the frame it builds the next, and the old one's despawn may not have landed.
pub(crate) fn keep_the_art_share(
    frame: Option<Res<Frame>>,
    controls: Query<Entity, With<ArtShare>>,
    parents: Query<&ChildOf>,
    nodes: Query<&Children>,
    controls_of_the_band: Query<&crate::chrome::Control>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    let stands_in_this_frame = |control: Entity| std::iter::successors(Some(control), |at| parents.get(*at).ok().map(ChildOf::parent)).any(|at| at == frame.root);
    if controls.iter().any(stands_in_this_frame) {
        return;
    }
    // **After the hint**, where the band spawned it: items the band gets later (the terminal's label, the jobs, the wish) stand after the control, as they did.
    let Some(band) = nodes.get(frame.status).ok() else { return };
    let Some(after_the_hint) = band.iter().position(|kid| controls_of_the_band.get(kid).is_ok_and(|control| control.0 == crate::keys::ControlId::Hint)).map(|at| at + 1) else {
        return;
    };
    let mut made = None;
    commands.entity(frame.status).with_children(|band| made = Some(spawn_the_art_share(band)));
    if let Some(control) = made {
        commands.entity(frame.status).insert_children(after_the_hint, &[control]);
    }
}

/// **The label follows the measurement, and the hover and the accessible name follow the view.** Measured only
/// when the viewport or the window was laid out anew, the view changed or the control is new, so a settled shell
/// costs two change checks; written only on a change.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn paint_the_art_share(
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    laid: Query<Ref<ComputedNode>>,
    rects: Query<crate::ops_brp::RectNode>,
    docks: Query<(&ComputedNode, &bevy::ui::UiGlobalTransform), With<crate::dock_float::FloatingDock>>,
    floating: Res<crate::dock_float::FloatingDocks>,
    mut controls: Query<(Entity, Ref<ArtShare>, &Children, &mut bevy_gooey::Tooltip)>,
    mut texts: Query<&mut Text>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    let moved = [frame.viewport, frame.root].into_iter().any(|node| laid.get(node).is_ok_and(|node| node.is_changed()));
    let fresh = controls.iter().any(|(_, control, _, _)| control.is_added());
    if !(moved || fresh || view.is_changed() || floating.is_changed()) {
        return;
    }
    let (viewport, window) = crate::ops_brp::measure_rects(
        rects.iter().map(|(node, at, is_viewport, has_parent, _, _)| (node, at, is_viewport, has_parent)),
    );
    // **The label reads the art net of the floating docks** (UX-43, #765): a dock drawn over the room covers art the
    // person cannot see, so the control says what is left. Only docks: the chips and cards that float over the art
    // (NS-25) stay in `rects.art_share_net` alone, as before.
    let covering: Vec<crate::ops_brp::NodeRect> =
        docks.iter().map(|(node, at)| crate::ops_brp::node_rect(node, at)).filter(|r| r.w > 0.0 && r.h > 0.0).collect();
    let words = art_share_words(crate::ops_brp::art_share_net(viewport, window, &covering));
    let next = next_press_words(*view);
    let tip = format!("{next} — {}", crate::terminal_pane::chord_words(&crate::chords::chord(crate::chords::Fixed::ShellZen)));
    for (control, _, kids, mut tooltip) in &mut controls {
        let Some(words_at) = kids.iter().find(|kid| texts.contains(*kid)) else { continue };
        let Ok(mut text) = texts.get_mut(words_at) else { continue };
        let (reworded, renamed) = (text.0 != words, tooltip.text != tip);
        if reworded {
            text.0.clone_from(&words);
        }
        if renamed {
            tooltip.text.clone_from(&tip);
        }
        if reworded || renamed {
            commands.entity(control).insert(AccessibleLabel::new(format!("{words} of the window — {next}")));
        }
    }
}

/// **A click on the control is Look, or Work** ([`look_or_work`]), as the chord is.
fn the_art_share_flips_the_view(
    mut click: On<bevy::picking::events::PointerClick>,
    controls: Query<(), With<ArtShare>>,
    mut view: ResMut<ShellView>,
    mut focus: ResMut<crate::terminal_pane::TerminalFocus>,
    bindings: Res<bevy_gooey::BindingSettings>,
    mut commands: Commands,
) {
    if !controls.contains(click.entity) {
        return;
    }
    click.propagate(false);
    // **A click on the control is a person's**, so the toast says what it always said: `Hands` marks an
    // agent's chord and its injected cursor, and an `Activate` from this control is neither.
    look_or_work(&mut view, &mut focus, &bindings, &mut commands, false);
}

/// **In Look the control floats on the window's root, in the bands scope it stands on the one line, and in Work it stands in the band
/// where it was** (#669, UX-46 #768).
///
/// Look folds the status band with the rest ([`fold_the_shell`]), and a folded node's children are not drawn, so
/// the control is moved, not left behind: onto [`Frame::root`], `Absolute` at the bottom-right corner a step in,
/// which takes no room from the art. **The bands scope folds the band too, so the control goes up to the one line**
/// ([`crate::one_line`]), in the flow, at the place of the problems count. Work puts it back at the place in the band it
/// was taken from, so the band and the rects are what they were before the first press.
///
/// Runs after `keep_the_line_up` (so the line is there in the frame the fold is made) and before `drop_the_line` (so the control has left
/// it when it goes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn float_the_art_share(
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    mut controls: Query<(Entity, &ChildOf, &mut Node), With<ArtShare>>,
    children: Query<&Children>,
    floats: Query<(), With<crate::chrome::Floats>>,
    lines: Query<(Entity, &Children), With<crate::one_line::OneLine>>,
    problems: Query<(), With<crate::one_line::LineProblems>>,
    mut home: Local<usize>,
    mut commands: Commands,
) {
    let Some(frame) = frame else { return };
    // **Out of the folded status band whenever the band is folded** (UX-42, #764; UX-46, #768): Look floats the control on the root, and the
    // bands scope (#747, and so the Compact a person opens) stands it on the one line, so a Compact editor keeps the one control that says
    // what the art has, in the flow and taking nothing from the room.
    let look = view.the_rest_is_hidden();
    let inset = Val::Px(crate::chrome::space(crate::chrome::STEP_PAD));
    let in_band = |control: Entity| children.get(frame.status).ok().and_then(|kids| kids.iter().position(|kid| kid == control));
    // **The line the control belongs on**, when the scope wants one and it stands in this frame.
    let line = if crate::one_line::wanted(*view) { lines.iter().next() } else { None };
    let in_flow = |node: &mut Node| {
        node.position_type = PositionType::Relative;
        node.right = Val::Auto;
        node.bottom = Val::Auto;
    };
    for (control, parent, mut node) in &mut controls {
        let parent = parent.parent();
        let floating = parent == frame.root;
        if look && !floating {
            if let Some(at) = in_band(control) {
                *home = at;
            }
            commands.entity(frame.root).add_child(control);
            // PLACES-ITSELF-OK: not a panel; the one control left in Look (#669) floats in the window's corner so the way back to Work stays reachable while the band it lives in is hidden.
            node.position_type = PositionType::Absolute;
            node.right = inset;
            node.bottom = inset;
        } else if !look {
            if let Some((line, kids)) = line {
                // **Not before the line's view has been built to its problems count**: a control put in earlier would stand first, ahead of the menu.
                let Some(at) = kids.iter().position(|kid| problems.contains(kid)) else { continue };
                if parent != line {
                    if let Some(at) = in_band(control) {
                        *home = at;
                    }
                    commands.entity(line).insert_children(at, &[control]);
                    in_flow(&mut node);
                } else if at == 0 || kids[at - 1] != control {
                    // **Kept at the problems count's place on every frame**: the line is a view, and a view that patches its row stands the children it did not draw
                    // (this control) ahead of the ones it did (`bevy_gooey::view::put_in_order`), which put the chip at the row's left, next to the title.
                    let mut order: Vec<Entity> = kids.iter().filter(|kid| *kid != control).collect();
                    let before = order.iter().position(|kid| problems.contains(*kid)).unwrap_or(order.len());
                    order.insert(before, control);
                    commands.entity(line).replace_children(&order);
                }
            } else if parent != frame.status {
                let at = (*home).min(children.get(frame.status).map_or(0, |kids| kids.len()));
                commands.entity(frame.status).insert_children(at, &[control]);
                in_flow(&mut node);
            }
        }
        // **The marker follows the view, not the control** (NS-25, #727): in Work the control is a chip in the
        // band's flow, which takes no art; on the line it is in the flow too; in Look it is drawn out of the flow
        // over the map, and `rects.art_share_net` subtracts it. Written only on a change, like the geometry above.
        if look != floats.contains(control) {
            if look {
                commands.entity(control).insert(crate::chrome::Floats);
            } else {
                commands.entity(control).remove::<crate::chrome::Floats>();
            }
        }
    }
}

// ── the workspace mark (UX-28, #749) ───────────────────────────────────────────────────────────

/// **The workspace's own name, drawn in Look and nowhere else** (UX-28, #749): a `Floats` mark at the viewport's
/// bottom-left carrying the workspace's icon, its title and its chord, as the keymap spells it.
///
/// Look folds the chrome bar and the workspace strip and despawns the activity bar, while `Cmd`/`Ctrl`+`1`…`0` still
/// switch the workspace: four of the ten change the centre with no word on screen about where the person arrived.
/// Every vendor that documents a chrome-free mode keeps the mode legible — Godot's workspace buttons stay while the
/// docks fold, Unreal draws the active tool in the viewport's corner (Unreal manual, Viewport controls), Houdini marks
/// every mode — and Figma dropped a shell that only revealed itself on hover as unstable (Figma, UI3), so **the mark
/// is a press's consequence, never a hover's, and it is not a control**: no tab stop, no pointer.
///
/// **It carries what it says**, so the next frame compares one value: the workspace and the chord's spelling. A
/// different workspace (or a rebound chord) redraws its words under the same node rather than spawning a second.
#[derive(Component, Debug, PartialEq, Eq)]
pub struct WorkspaceMark {
    /// The workspace the mark names.
    pub workspace: Workspace,
    /// The chord as spelled (`Cmd+2`), or empty when the workspace has none.
    pub chord: String,
}

/// **Draw, redraw or remove the workspace mark** with the scope: one in Look, none in Work and in the bands scope
/// (which keeps the workspace strip, so the name is already on screen).
///
/// **It stands above the compass's square**, whose corner it shares (`compass::SIZE` px from the viewport's bottom
/// edge, a pad in): the mark keeps one place across the ten workspaces, where the compass is shown on four of them
/// (`compass::show_by_tab`), instead of jumping into the compass's room when it leaves and out of it when it returns.
/// `rects.art_share_net` subtracts the union of every `Floats` rect, so the mark that stands clear of the compass is
/// counted beside it and never over it.
#[allow(clippy::too_many_arguments)]
fn name_the_workspace_in_look(
    view: Res<ShellView>,
    frame: Option<Res<Frame>>,
    workspace: Option<Res<Workspace>>,
    atlas: Option<Res<crate::toolbar::ToolbarAtlas>>,
    live: Option<Res<crate::keys::Live>>,
    bindings: Option<Res<bevy_gooey::BindingSettings>>,
    marks: Query<(Entity, &WorkspaceMark)>,
    mut floors: Query<(&ComputedNode, &mut Node), With<WorkspaceMark>>,
    mut commands: Commands,
) {
    // **Its height is the 24 px floor as whole device pixels** (#731): `placed` is no control role, so `style::floor_every_control`
    // does not reach it, and a bare 24 px ask lays out 23.33 px at the editor's 1.2 density. Written only when it differs.
    for (laid, mut node) in &mut floors {
        let scale = laid.inverse_scale_factor().recip();
        let floor = Val::Px(crate::style::target_floor_at(if scale.is_finite() && scale > 0.0 { scale } else { 1.0 }));
        if node.min_height != floor {
            node.min_height = floor;
        }
    }
    let want = match (view.zen, frame.as_deref(), workspace.as_deref()) {
        (true, Some(frame), Some(workspace)) => Some((frame.viewport, *workspace)),
        _ => None,
    };
    let Some((viewport, workspace)) = want else {
        for (mark, _) in &marks {
            commands.entity(mark).despawn();
        }
        return;
    };
    let spelling = bindings.as_deref().map_or_else(crate::ui::editor_binding_settings, Clone::clone);
    let rebound = live.as_deref().map_or(crate::keys::Rebound::NONE, |live| live.3);
    let chord = crate::keys::Action::ALL
        .into_iter()
        .find(|action| action.workspace() == Some(workspace))
        .map(|action| crate::keys::chord_in(action, &rebound, &spelling))
        .unwrap_or_default();
    let said = WorkspaceMark { workspace, chord };

    let mut kept = false;
    for (mark, now) in &marks {
        if kept {
            commands.entity(mark).despawn();
            continue;
        }
        kept = true;
        if *now != said {
            commands.entity(mark).despawn_children().insert(WorkspaceMark { workspace, chord: said.chord.clone() });
            commands.entity(mark).with_children(|row| fill_the_mark(row, &said, atlas.as_deref()));
        }
    }
    if kept {
        return;
    }
    let inset = crate::chrome::space(crate::chrome::STEP_PAD);
    commands
        .spawn((
            crate::view_widgets::shell::workspace_mark(inset, crate::compass::SIZE, crate::style::metrics().z.compass),
            AccessibleLabel::new(format!("{}, {}", workspace.title(), said.chord)),
        ))
        .insert(WorkspaceMark { workspace, chord: said.chord.clone() })
        .with_children(|row| fill_the_mark(row, &said, atlas.as_deref()))
        .insert(ChildOf(viewport));
}

/// **The mark's three words**: the workspace's icon (when the atlas is loaded), its title and its chord.
fn fill_the_mark(row: &mut ChildSpawnerCommands, said: &WorkspaceMark, atlas: Option<&crate::toolbar::ToolbarAtlas>) {
    crate::view_widgets::shell::fill_the_workspace_mark(row, said.workspace.icon(), said.workspace.title(), &said.chord, atlas);
}

// ── what the shell says of itself to an agent (UX-29, #750) ─────────────────────────────────────

/// **Everything `blueprint/state.shell` reads**, as one bundle: `editor_state` already takes the sixteen parameters a
/// Bevy system admits, so this rides inside its `Loaded` bundle.
///
/// **A picture cannot say which shell it is of** (UX-29, #750). `ShellView` is session state, so a Look can outlive a
/// workspace switch, and an agent could not read that the chrome was gone. The answer is the shell's own card, as an
/// agent card travels with an agent (Chan et al. 2024, 10.1145/3630106.3658948): the scope, what the scope folded and
/// what is drawn over the art — built from the [`Folded`] nodes and the [`crate::chrome::Floats`] chips that
/// `rects.art_share_net` already enumerates, so the card and the number cannot disagree. It is read in one glance
/// (Molina et al. 2024, 10.1016/j.jss.2024.112276), which is why it is a handful of words and not a dump.
#[derive(bevy::ecs::system::SystemParam)]
pub struct ShellRead<'w, 's> {
    view: Option<Res<'w, ShellView>>,
    frame: Option<Res<'w, Frame>>,
    folded: Query<'w, 's, FoldedPart, With<Folded>>,
    floats: Query<'w, 's, (Entity, &'static ComputedNode, &'static Node, Option<&'static InheritedVisibility>), With<crate::chrome::Floats>>,
    shell_kinds: Query<'w, 's, ShellOverlayKinds>,
    window_kinds: Query<'w, 's, WindowOverlayKinds>,
}

/// What names a folded part: which of the shell's own parts it is, and its gooey role for a split's pane and divider.
type FoldedPart = (Entity, Has<EditorMenuBar>, Has<Toolbar>, Has<TerminalPaneRoot>, Has<EmptyMapPrompt>, Option<&'static Role>);

/// **The overlays the shell and the notes own**, each a marker: compass, workspace mark, art share, night shift cue, note pill, note card, dwell anchor and card.
type ShellOverlayKinds = (
    Has<crate::compass::Compass>,
    Has<WorkspaceMark>,
    Has<ArtShare>,
    Has<crate::follow::LookChipNode>,
    Has<crate::note_card::NotePill>,
    Has<crate::note_card::NoteCard>,
    Has<crate::note_card::DwellAnchor>,
    Has<crate::note_card::DwellCard>,
);

/// **The overlays that stand over the window**: toast layer, journal, console, profile, snip and balloon.
type WindowOverlayKinds = (
    Has<crate::chrome::ToastLayer>,
    Has<crate::chrome::NotificationsOverlay>,
    Has<crate::console::ConsoleOverlay>,
    Has<crate::profile::ProfileOverlay>,
    Has<crate::snip::SnipOverlay>,
    Has<crate::balloon::Balloon>,
);

impl ShellRead<'_, '_> {
    /// **`blueprint/state.shell`**: `{scope, left_hidden, folded, drawn, fixed_chrome_px}`, or `null` without a shell.
    ///
    /// - `scope` is `work`, `bands` (#747) or `look`; `left_hidden` is whether the left panel is out of the layout, which
    ///   Look does with everything else.
    /// - `folded` names every part the shell has folded now, sorted, once each.
    /// - `drawn` names every overlay a person can see over the art — a [`crate::chrome::Floats`] node that is laid
    ///   out to some area, shown and not `Display::None`: the toast layer and the journal carry the marker while closed
    ///   and are not listed then. Sorted, once each.
    /// - `fixed_chrome_px` is the window's height less the viewport's, logical px and whole: what the bands take that
    ///   the art never gets. `null` before the first layout; `0` in Look.
    pub fn json(&self, viewport: Option<crate::ops_brp::NodeRect>, window: Option<crate::ops_brp::NodeRect>) -> serde_json::Value {
        let Some(view) = self.view.as_deref() else { return serde_json::Value::Null };
        let mut folded: Vec<&'static str> = self
            .folded
            .iter()
            .map(|(entity, menu, toolbar, terminal, prompt, role)| {
                let frame = self.frame.as_deref();
                if menu {
                    "menu bar"
                } else if toolbar {
                    "toolbar"
                } else if terminal {
                    "terminal"
                } else if prompt {
                    "empty-map prompt"
                } else if frame.is_some_and(|f| f.chrome_bar == entity) {
                    "chrome bar"
                } else if frame.is_some_and(|f| f.door_strip == entity) {
                    "workspace strip"
                } else if frame.is_some_and(|f| f.status == entity) {
                    "status band"
                } else if frame.is_some_and(|f| f.left == entity) {
                    "left dock"
                } else if frame.is_some_and(|f| f.right == entity) {
                    "right dock"
                } else if matches!(role, Some(Role::SplitPane)) {
                    "split pane"
                } else if matches!(role, Some(Role::SplitDivider)) {
                    "split divider"
                } else {
                    "shell part"
                }
            })
            .collect();
        folded.sort_unstable();
        folded.dedup();
        let mut drawn: Vec<&'static str> = self
            .floats
            .iter()
            .filter(|(_, laid, node, shown)| {
                node.display != Display::None && laid.size().x > 0.0 && laid.size().y > 0.0 && shown.is_none_or(|shown| shown.get())
            })
            .map(|(entity, ..)| self.overlay_name(entity))
            .collect();
        drawn.sort_unstable();
        drawn.dedup();
        let fixed = viewport.zip(window).map(|(viewport, window)| (window.h - viewport.h).max(0.0).round());
        serde_json::json!({
            "scope": view.scope(),
            "left_hidden": view.left_is_hidden(),
            "folded": folded,
            "drawn": drawn,
            "fixed_chrome_px": fixed,
        })
    }

    /// **What a person calls an overlay**, by what it is. A node nobody named is `overlay`, so a new one is listed
    /// before it is named rather than missing.
    fn overlay_name(&self, entity: Entity) -> &'static str {
        if let Ok((compass, mark, art, cue, pill, card, anchor, dwell)) = self.shell_kinds.get(entity) {
            for (is, name) in [
                (compass, "compass"),
                (mark, "workspace mark"),
                (art, "art share"),
                (cue, "night shift cue"),
                (pill, "note pill"),
                (card, "note card"),
                (anchor, "dwell anchor"),
                (dwell, "dwell card"),
            ] {
                if is {
                    return name;
                }
            }
        }
        if let Ok((toast, journal, console, profile, snip, balloon)) = self.window_kinds.get(entity) {
            for (is, name) in [(toast, "toast layer"), (journal, "journal"), (console, "console"), (profile, "profile"), (snip, "snip"), (balloon, "balloon")] {
                if is {
                    return name;
                }
            }
        }
        "overlay"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Zen takes the left panel with it, and the left panel alone takes nothing else.**
    #[test]
    fn the_view_says_what_is_hidden() {
        for left_hidden in [false, true] {
            for zen in [false, true] {
                let view = ShellView { left_hidden, zen, ..ShellView::default() };
                assert_eq!(view.left_is_hidden(), left_hidden || zen, "{view:?}");
                assert_eq!(view.the_rest_is_hidden(), zen, "{view:?}");
            }
        }
    }

    /// **The scope is one word and it is never two at once** (UX-29, #750): Look outranks the bands, and the
    /// bands outrank Work, so `shell.scope` cannot say a layout the fold is not drawing.
    #[test]
    fn the_scope_is_one_word() {
        for left_hidden in [false, true] {
            for bands_hidden in [false, true] {
                for zen in [false, true] {
                    let view = ShellView { left_hidden, bands_hidden, zen, ..ShellView::default() };
                    let want = if zen { "look" } else if bands_hidden { "bands" } else { "work" };
                    assert_eq!(view.scope(), want, "{view:?}");
                }
            }
        }
    }

    /// **The three shell chords are different key combinations and no two are the same one**: a press of one never
    /// reads as another (`Shortcut::just_pressed` asks for *exactly* its modifiers, so `Cmd+B`, `Opt+Cmd+B` and
    /// `Shift+Cmd+M` are three keys even though two share the letter).
    #[test]
    fn the_chords_do_not_overlap() {
        use crate::chords::{Fixed, default_of};
        let shell = [Fixed::ShellLeftPanel, Fixed::ShellZen, Fixed::ShellBands];
        for (i, a) in shell.iter().enumerate() {
            for b in &shell[i + 1..] {
                assert_ne!(default_of(*a), default_of(*b), "{a:?} and {b:?} are the same chord");
            }
        }
    }
}
