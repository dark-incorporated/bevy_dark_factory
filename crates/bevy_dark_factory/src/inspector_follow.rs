//! **The right dock follows the selection** (UX-44, #766).
//!
//! *"Once all objects are deselected, the right sidebar minimizes again."* (Figma UI3, `7dce6b7bbaa4f728aa0bc905ebe86470`.)
//! An inspector is useful when there is something to inspect; the rest of the time it is chrome that costs the room a third
//! of its width (Bier et al. 1993, `10.1145/166117.166126`: *"a control panel competes for screen space with the work area
//! of the application"*). In Compact the right dock rests on its rail, and **a person's selection floats it open over the
//! room** (UX-43, [`crate::dock_float`]); it goes back to its rail when the selection is empty again.
//!
//! # What counts as a selection
//!
//! A piece on the map ([`Selection`]), a note ([`SelectedNote`], which is also how a region is selected: a region is a note's
//! subject and has no selection of its own), or a library piece on the Meshes shelf ([`ImportState::selected_library_id`]).
//! [`Subject`] holds what was read last, so only a *change* of it is a gesture; a selection that was already there when the
//! editor opened moves nothing.
//!
//! # What it never does
//!
//! **It never moves the shell in any other case** (the design's adaptable-not-adaptive rule, `docs/design/shell-redesign.md`):
//!
//! - **A person's own state is not overridden.** The dock the follower opens is shown by [`ShellView::right_follows`], not by
//!   the person's pin (`right_floats`, saved in their file), and it is the only dock the follower closes. A dock the person
//!   pinned (`Pin`), opened from its rail or opened from the View menu stays open when the selection empties. A dock the person
//!   folded stays folded when something is selected, until they open it themselves. Those are told apart by comparing the view
//!   with what the follower left it as (`Seen`): every other writer of the view is a person's door or a layout choice, and a
//!   layout choice (Compact to Classic and back, Reset layout) forgets the person's fold.
//! - **Only a person's gesture moves it.** A selection is a person's when a mouse button or a key went down or up in the frame or
//!   the one before ([`GESTURE_FRAMES`]: the systems that make the selection are not ordered against the follower) and the frame's
//!   hands were not an agent's. The Kit door selects its first library piece when it opens, an undo restores a selection, a reveal
//!   selects a note: none of those is a gesture, and none opens the dock.
//! - **An agent cannot rearrange the shell.** A selection the Night Shift made (a `piece_select` operation, a pointer or a chord it
//!   forwarded: [`crate::hands::Hands`] says whose hands the frame had) moves nothing, in either direction. The follower catches up
//!   at the next selection a person makes.
//! - **Classic and Zen are left alone**: Classic is the full layout, in which the inspector stands as a docked region and
//!   nothing floats; Zen folds both docks and owns the window.
//! - **With `Inspector follows the selection` off** (Settings, `inspector_follows`, on by default) nothing moves: the dock keeps
//!   whatever state the person left.
//!
//! # Not a flicker
//!
//! The rail's icon is the inspector's (`shell_rails`), so what opens is named where it rests. The opening is the floating dock's
//! own (UX-43): it keeps the person's width and the panel they last used. **The rail stays beside it** and the dock stands at the
//! rail's inner edge, as a peek does, so the room's rect does not move: a click on a piece never re-lays the art out.

use bevy::prelude::*;

use bevy::input::ButtonInput;

use crate::editor::SelectedNote;
use crate::hands::Hands;
use crate::ops::Source;
use crate::selection::Selection;
use crate::settings::EditorSettings;
use crate::shell_view::ShellView;
use crate::tiles::ImportState;

/// **How many frames a person's gesture still counts for**: the frame it went down in and the one after, since the systems that
/// turn a click into a selection are not ordered against the follower and may land in either.
pub const GESTURE_FRAMES: u32 = 1;

/// **What is selected**, as the follower read it last: the map's pieces, the note and the library piece.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Subject {
    /// The map's selected pieces, primary first.
    pub pieces: Vec<String>,
    /// The selected note, which is also what a region is selected as.
    pub note: Option<String>,
    /// The library piece selected on the Meshes shelf.
    pub library: Option<String>,
}

impl Subject {
    /// Is there something to inspect?
    pub fn is_something(&self) -> bool {
        !self.pieces.is_empty() || self.note.is_some() || self.library.is_some()
    }

    /// Does the editor's selection read as this, without building one to compare?
    fn matches(&self, selection: Option<&Selection>, note: Option<&SelectedNote>, import: Option<&ImportState>) -> bool {
        self.pieces.as_slice() == selection.map_or(&[][..], Selection::ids)
            && self.note.as_deref() == note.and_then(|n| n.0.as_deref())
            && self.library.as_deref() == import.and_then(|i| i.selected_library_id.as_deref())
    }

    fn read(selection: Option<&Selection>, note: Option<&SelectedNote>, import: Option<&ImportState>) -> Subject {
        Subject {
            pieces: selection.map_or_else(Vec::new, |s| s.ids().to_vec()),
            note: note.and_then(|n| n.0.clone()),
            library: import.and_then(|i| i.selected_library_id.clone()),
        }
    }
}

/// What the follower left the view's right dock as, so a change it did not make is told from one it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    hidden: bool,
    floats: bool,
    rails: bool,
}

impl Seen {
    fn of(view: ShellView) -> Seen {
        Seen { hidden: view.right_hidden, floats: view.right_floats, rails: view.rails }
    }
}

/// **The follower's memory**: the selection it read last, what it left the view as, and whether the person has folded the dock.
#[derive(Resource, Default, Debug)]
pub struct InspectorFollow {
    subject: Option<Subject>,
    seen: Option<Seen>,
    /// The person folded the dock (the fold button or the View menu), so a selection does not open it until they do.
    person_folded: bool,
    /// Frames since a mouse button or a key last went down or up.
    frames_since_input: u32,
}

impl InspectorFollow {
    /// What was selected when the follower last looked; `None` before its first frame.
    pub fn subject(&self) -> Option<&Subject> {
        self.subject.as_ref()
    }

    /// Has the person folded the dock, so that a selection leaves it folded?
    pub fn person_folded(&self) -> bool {
        self.person_folded
    }
}

/// **Open the right dock for a person's selection and return it to its rail when the selection empties.** The one writer of
/// [`ShellView::right_follows`] besides the dock's own buttons, which clear it.
///
/// Runs after the selection has followed the lock and before the fold and the float are written from the view, so the dock is
/// open in the frame after the selection, which is `UX-12`'s rule. Writes the view only when it changes it.
// One per thing the follower must read: the view it moves, the setting, the three selections, whose hands and what input the frame had.
#[allow(clippy::too_many_arguments)]
pub fn follow_the_selection(
    mut view: ResMut<ShellView>,
    settings: Option<Res<EditorSettings>>,
    selection: Option<Res<Selection>>,
    note: Option<Res<SelectedNote>>,
    import: Option<Res<ImportState>>,
    hands: Option<Res<Hands>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut memory: ResMut<InspectorFollow>,
) {
    let now = *view;
    let mut next = now;

    // **Who moved the dock since the follower left it.** Anything but the follower is a person's door: a fold, an opening from the
    // rail or the menu, a pin. A layout switch (`rails` moved) is the person's choice of a whole arrangement, and starts again.
    match memory.seen {
        Some(before) if before.rails == now.rails => {
            if before.hidden != now.right_hidden {
                memory.person_folded = now.right_hidden;
                next.right_follows = false;
            }
            if before.floats != now.right_floats {
                next.right_follows = false;
            }
        }
        _ => memory.person_folded = false,
    }

    let selection = selection.as_deref();
    let note = note.as_deref();
    let import = import.as_deref();
    let first_look = memory.subject.is_none();
    let changed = memory.subject.as_ref().is_none_or(|read| !read.matches(selection, note, import));
    if changed {
        memory.subject = Some(Subject::read(selection, note, import));
    }

    let input = mouse.is_some_and(|m| m.get_just_pressed().len() + m.get_just_released().len() > 0)
        || keys.is_some_and(|k| k.get_just_pressed().len() + k.get_just_released().len() > 0);
    memory.frames_since_input = if input { 0 } else { memory.frames_since_input.saturating_add(1) };
    let by_hand = memory.frames_since_input <= GESTURE_FRAMES && hands.as_deref().is_none_or(|h| h.source() != Source::Agent);

    let on = settings.as_deref().is_none_or(|s| s.inspector_follows) && now.rails && !now.zen;
    if on && changed && !first_look && by_hand {
        let something = memory.subject.as_ref().is_some_and(Subject::is_something);
        if something {
            if next.right_hidden && !memory.person_folded {
                next.right_hidden = false;
                next.right_follows = true;
            }
        } else if next.right_follows {
            next.right_hidden = true;
            next.right_follows = false;
        }
    }

    memory.seen = Some(Seen::of(next));
    if next != now {
        *view = next;
    }
}
