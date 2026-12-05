//! **The World and Sound panels' host widget** (HC-31, #798; `docs/design/hot-chrome.md` C4).
//!
//! The two panels' views (`src/views/world_panel.yaml`, `sound_panel.yaml`) say everything about themselves but one thing, and it is one leaf:
//!
//! - **`world_help`** is the "?" beside a panel's heading: gooey's `icon_button` over the editor's own atlas (`panel.help`), which carries the guide page the
//!   heading's name points at ([`crate::help::page_for_panel`]). A view cannot name an atlas handle, so the button is built in Rust from the heading the view
//!   gives it as its text, and holds no words of its own beyond the tooltip `help.rs` says. `help.rs` still finds the panels whose heading is a direct child of
//!   the panel and wraps it with the same button; a heading a view puts in a row of its own is not that, so the view says the row and this widget is its second cell,
//!   and nothing moves the heading out of the row a second time (gooey puts a view's children in order each time it patches, so a heading `help.rs` had
//!   wrapped was taken back out of its row and wrapped again: two rows, and the panel's body 34 px lower).

use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{IconSource, Tooltip, ViewRegistry, icon_button};

use super::HostReason;

/// Why this file's widget is written in Rust (C4): the picture is a slice of an atlas a node tree cannot name.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **Register this file's widget.**
pub fn register(r: &mut ViewRegistry) {
    r.text_widget("world_help", |e, _: &NoProps, ctx| {
        let heading = ctx.text().to_owned();
        e.queue(move |mut entity: EntityWorldMut| {
            // A heading with no page gets no "?", as `help.rs` leaves it; so does a build with no atlas (a headless harness).
            let Some(page) = crate::help::page_for_panel(&heading) else { return };
            let Some(atlas) = entity.world().get_resource::<crate::toolbar::ToolbarAtlas>() else { return };
            let (image, layout) = (atlas.image.clone(), atlas.layout.clone());
            let Some(index) = crate::icons::index(crate::help::HELP_ICON) else { return };
            entity.insert((
                crate::help::PanelHelp { page: page.id },
                icon_button(IconSource::Atlas { image, layout, index }, Tooltip::new(format!("Open the {} guide", page.title))),
            ));
        });
    });
}
