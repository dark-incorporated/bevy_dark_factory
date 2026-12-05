//! **Development mode** (`docs/design/hot-chrome.md` C1, HC-04, #771): the editor's own interface read live from its source
//! checkout, so an agent that edits a chrome file sees the running editor change.
//!
//! [`DevModePlugin`] is ordinary library code. A release carries it and its `main` never adds it: the one line that
//! decides is `if cfg!(feature = "editor_dev") { app.add_plugins(DevModePlugin); }` in `src/main.rs`. It is `cfg!` and
//! not a `#[cfg]` attribute so that the default-feature check type-checks it on every push (no gate step builds
//! `editor_dev`, so an attribute line would be compiled by nothing while several rows edit this file). A test adds the
//! plugin to test development mode and leaves it out to test a release, in the one test binary.
//!
//! **No flag, setting or environment variable turns it on.** [`DevMode`] is the marker a system asks for.
//!
//! Each concern is its own sub-plugin, added by one line preceded by a comment naming its row, so lanes that add a
//! concern merge cleanly.

use bevy::prelude::*;

/// **The editor runs in development mode**: inserted by [`DevModePlugin`], and nothing else inserts it.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct DevMode;

/// **Everything that exists only in development mode.**
pub struct DevModePlugin;

impl Plugin for DevModePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DevMode);
        // HC-04: the chrome files, read from the checkout.
        app.add_plugins(crate::chrome_files::ChromeFollowPlugin);
        // HC-06: the style inspector, relaunch and the editor development agent's chord.
        app.add_plugins(crate::dev_tools::DevToolsPlugin);
        // HC-06: the `editor/*` BRP commands, on the transport the debugger feature builds.
        #[cfg(feature = "debugger")]
        app.add_plugins(crate::dev_brp::DevBrpPlugin);
        // HC-13: a Cmd+D report reaches the open editor development agent without a typed command.
        app.add_plugins(crate::report_inbox::ReportInboxPlugin);
        // HC-14: the report loop is timed from the report to the person's verdict.
        app.add_plugins(crate::loop_clock::LoopClockPlugin);
        // HC-15: a relaunch brings back the person's workspace, camera and selection.
        app.add_plugins(crate::restore_view::RestoreViewPlugin);
    }
}
