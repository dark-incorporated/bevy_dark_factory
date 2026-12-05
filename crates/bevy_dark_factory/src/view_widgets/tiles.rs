//! **The Tiles and Meshes tabs' host widgets** (HC-21, #788; `docs/design/hot-chrome.md` C4).
//!
//! The tabs' panels are views (`src/views/tiles_*.yaml`). What a view cannot say is here, and each is one leaf:
//!
//! - **`tiles_filter_box`** is the candidate list's filter box: a field that owns the keyboard and a readout inside it, whose components
//!   (`FilterBox`, `FilterText`, the census control) are `filter.rs`'s and are put on the node by the one builder that module keeps, so the
//!   box a view draws and the box the tag filter draws cannot differ. It is the list panel's input widget, and holds no words of its own
//!   beyond the box's placeholder, which `filter.rs` names.
//! - **`tiles_portrait`** is the slot a library row holds its piece's picture in: gooey's `image_box`, which draws a texture handle, and the
//!   catalogue's registry has no widget for a handle a host owns. The slot starts on Bevy's transparent image; `tiles::paint_portraits` holds the
//!   picture the thumbnails have for the piece the view's mark `tiles_portrait_of` names.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::HostReason;

/// Why this file's widgets are written in Rust (C4): a text field that takes the keyboard (`tiles_filter_box`), and a picture a handle draws
/// (`tiles_portrait`, [`PORTRAIT_REASON`]).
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

/// **Register this file's widgets and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<EndsAtTheRight>("tiles_ends_at_the_right").mark::<TabInTheBar>("tiles_tab_in_the_bar");
    r.widget("tiles_filter_box", |e, _: &NoProps, _| {
        crate::filter::fill_box(e, crate::filter::Pane::Candidates, None);
    });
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
