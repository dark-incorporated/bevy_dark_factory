//! **The row a panel's heading and its "?" share** (HC-36, #803; `docs/design/hot-chrome.md` C4).
//!
//! The heading is a node the panel's own code drew and `help.rs` moves into this row, and the "?" is an icon button that is the row's own child at its own
//! size, so the row is a host widget: a view's mount fills its host, which made the button a wide box, and a view's root cannot adopt a node that already exists.
//! The words and the button's tooltip are the guide's (`words/help.yaml`).

use bevy::prelude::*;

use super::HostReason;
use crate::chrome;

/// Why this file's row is written in Rust (C4): it adopts a heading node that already exists and holds an icon button at its own size.
pub const HOST_REASON: HostReason = HostReason::State;

/// **The heading row**: gooey's row with the chrome's tight gap, its items on one centre line, and the air the heading gave up (`chrome::title` carried it as a margin
/// under itself) moved to the row, so the three things in it share one centre line because none of them carries a margin of its own (#487).
pub fn heading_row() -> impl Bundle {
    (
        bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), ..default() }),
        chrome::Gap::Tight.class(),
        // **`Spacing` alone, not `chrome::spaced`**: `spaced` also inserts `Role::Sized`, and the row already carries `Role::Row` from `row_with`: two roles in one bundle is a panic at spawn.
        bevy_gooey::Spacing { margin: chrome::margin_bottom(chrome::STEP_ROW), padding: Default::default() },
    )
}
