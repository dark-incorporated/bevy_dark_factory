//! **The Tiles and Meshes tabs' host widgets** (HC-21, #788; `docs/design/hot-chrome.md` C4).
//!
//! The tabs' panels are views (`src/views/tiles_*.yaml`). What a view cannot say is here, and each is one leaf:
//!
//! - **`tiles_filter_box`** is the candidate list's filter box: a field that owns the keyboard and a readout inside it, whose components
//!   (`FilterBox`, `FilterText`, the census control) are `filter.rs`'s and are put on the node by the one builder that module keeps, so the
//!   box a view draws and the box the tag filter draws cannot differ. It is the list panel's input widget, and holds no words of its own
//!   beyond the box's placeholder, which `filter.rs` names.
//! - **`tiles_readout_field`** is the Meshes tab's typed field (the description, the width, the height up the wall): a box that owns the keyboard with a readout inside
//!   it. One widget over the shape the three share, and `kind` says which pair of components the box and its readout carry (`NoteField` and `NoteReadout`, and so on),
//!   which the observers and `tiles::refresh_cells` find them by: the readout is repainted in place while it is typed into, so it is not bound.
//! - **`tiles_glyph_button`** is one button of the cell grid or of its headers: gooey's `glyph_button`, whose name (its tooltip and its accessible label) is a
//!   sentence about the cell it is, so it is put on by `tiles::name_the_glyph_buttons` from the marks the view binds, and not written into the view.
//! - **`tiles_portrait`** is the slot a library row holds its piece's picture in: gooey's `image_box`, which draws a texture handle, and the
//!   catalogue's registry has no widget for a handle a host owns. The slot starts on Bevy's transparent image; `tiles::paint_portraits` holds the
//!   picture the thumbnails have for the piece the view's mark `tiles_portrait_of` names.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::{FieldWidthName, HostReason, RoleName};

/// Why this file's widgets are written in Rust (C4): a text field that takes the keyboard (`tiles_filter_box`, `tiles_readout_field`), and a button whose name is
/// a sentence about the cell it stands for (`tiles_glyph_button`), and a picture a handle draws (`tiles_portrait`, [`PORTRAIT_REASON`]).
pub const HOST_REASON: HostReason = HostReason::Input;

/// Why `tiles_portrait` is written in Rust: it draws a texture a node tree cannot.
pub const PORTRAIT_REASON: HostReason = HostReason::Drawn;

/// **A text whose lines end at its column's right edge, and that breaks at a letter only for a word wider than its line** (#494): the reason a tile cannot be
/// opened, which stands where a count would, in a column that wraps. A mark rather than a widget, because the node is gooey's `fill_text` and what it lacks is
/// one `TextLayout`.
#[derive(Component, Default)]
#[component(on_add = end_at_the_right)]
pub struct EndsAtTheRight;

fn end_at_the_right(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextLayout::new(Justify::Right, LineBreak::WordOrCharacter));
}

/// **The mount of the workspace's strip** (`tiles::mount_the_tabs`): a row that is the strip itself, with what a view cannot say about it.
///
/// **The editor's first accessibility**: a `TabList`, which the tabs inside it are `Tab`s of. And the census control the shortcuts' badge homes on, **the strip and
/// not the three chips**: each chip already prints its own chord beside itself, permanently, so a badge per chip would state the same fact twice, and the digits
/// are one idea in the census (`panel: first / second / third of this door`), so they are one badge here.
pub fn strip_mount() -> impl Bundle {
    (
        bevy_gooey::row(0.0),
        bevy::a11y::AccessibilityNode::from(accesskit::Node::new(accesskit::Role::TabList)),
        crate::chrome::Control(crate::keys::ControlId::WorkspaceStrip),
    )
}

/// **Name a button a view drew**: its tooltip and its accessible label, which are what a screen reader says and what a pointer resting on it reads. A name is a sentence
/// about what the button stands for (a cell's place, what a header fills), said through the words, and a view's props hold no literal text.
pub fn name_the_button(commands: &mut Commands, button: Entity, name: String) {
    commands.entity(button).try_insert((bevy_gooey::Tooltip::new(name.clone()), bevy::prelude::AccessibleLabel::new(name)));
}

/// **The mount of the tile in hand** (`tiles::rebuild_detail`, the Tiles tab's detail pane): gooey's column, which the view's own root stands in, as the hand-built
/// pane's was.
pub fn detail_mount() -> impl Bundle {
    bevy_gooey::column(0.0)
}

/// **A folded tab's name is one of the chrome bar's readouts** (#670): `chrome::BAR_READOUT`, in the bar's ink, like the words beside it, so the bar does not
/// draw a word at the menu titles' size (#480).
///
/// gooey's skin owns a `TabText`'s size and ink and writes them on every restyle, so the name is given back to this crate rather than written over: the role comes
/// off and the words are typed as every other readout on the bar is. Queued on the first text among the tab's children, which is the one `edge_tab` made; the
/// tab's edge stays gooey's.
#[derive(Component, Default)]
#[component(on_add = read_as_the_bars_readout)]
pub struct TabInTheBar;

fn read_as_the_bars_readout(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).queue(|mut entity: EntityWorldMut| {
        let id = entity.id();
        entity.world_scope(|world| {
            let words = world.get::<Children>(id).and_then(|children| children.iter().find(|child| world.get::<Text>(*child).is_some()));
            if let Some(words) = words {
                world.entity_mut(words).remove::<bevy_gooey::Role>().insert((crate::chrome::typed(crate::chrome::BAR_READOUT), TextColor(crate::chrome::ink().dim)));
            }
        });
    });
}

/// **Which of the Meshes tab's typed fields a `tiles_readout_field` is**: the pair of components its box and its readout carry.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum FieldKind {
    /// The description (`NoteField`, `NoteReadout`).
    Note,
    /// The width a piece should stand at (`ScaleField`, `ScaleReadout`).
    Scale,
    /// How far up a wall a piece hangs (`MountHeightField`, `MountHeightReadout`).
    Height,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadoutFieldProps {
    kind: FieldKind,
    #[serde(default)]
    width: FieldWidthName,
    #[serde(default)]
    role: RoleName,
}

/// **Which filter box a `tiles_filter_box` is**: the candidate list's, or the tag block's.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum FilterPane {
    #[default]
    Candidates,
    Tags,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FilterBoxProps {
    #[serde(default)]
    pane: FilterPane,
}

/// **Make the glyph button a cell, a header, or any other glyph a view draws**: gooey's, with no name yet.
fn the_glyph_button(e: &mut bevy::ecs::system::EntityCommands, glyph: &str) {
    e.insert(bevy_gooey::glyph_button(glyph.to_owned(), String::new()));
}

/// **Register this file's widgets and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<EndsAtTheRight>("tiles_ends_at_the_right").mark::<TabInTheBar>("tiles_tab_in_the_bar");
    r.widget("tiles_filter_box", |e, p: &FilterBoxProps, _| {
        let pane = match p.pane {
            FilterPane::Candidates => crate::filter::Pane::Candidates,
            FilterPane::Tags => crate::filter::Pane::Tags,
        };
        crate::filter::fill_box(e, pane, None);
    });
    r.widget("tiles_readout_field", |e, p: &ReadoutFieldProps, _| {
        use crate::tiles::{MountHeightField, MountHeightReadout, NoteField, NoteReadout, ScaleField, ScaleReadout};
        e.insert(crate::chrome::text_field_box(p.width.into()));
        let (kind, role) = (p.kind, p.role);
        match kind {
            FieldKind::Note => e.insert(NoteField),
            FieldKind::Scale => e.insert(ScaleField),
            FieldKind::Height => e.insert(MountHeightField),
        };
        e.with_children(|field| {
            // The words are the readout's to repaint (`tiles::refresh_cells`), and it does every frame: the box only holds the place.
            let mut readout = field.spawn(crate::chrome::text_field_readout((String::new(), crate::chrome::ink().text), role.into(), ()));
            match kind {
                FieldKind::Note => readout.insert(NoteReadout),
                FieldKind::Scale => readout.insert(ScaleReadout),
                FieldKind::Height => readout.insert(MountHeightReadout),
            };
        });
    });
    r.text_widget("tiles_glyph_button", |e, _: &NoProps, ctx| the_glyph_button(e, ctx.text()));
    r.widget("tiles_portrait", |e, _: &NoProps, _| {
        // **A slot of the thumbnail's size, holding its room while the picture is baked**; its fill shows until then, and the transparent image is what the
        // renderer skips (the default handle is a white pixel and would paint over the fill).
        e.insert((
            bevy_gooey::image_box(bevy::image::TRANSPARENT_IMAGE_HANDLE, Vec2::splat(crate::style::metrics().layout.thumb_slot)),
            crate::chrome::spacing(crate::chrome::margin_right(crate::chrome::STEP_ROW)),
            BackgroundColor(crate::chrome::ink().slot_bg),
        ));
    });
}
