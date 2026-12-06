//! **The About dialog's picture** (`views/about.yaml`): the home's splash, at the dialog's own width. It is a texture, so a node tree cannot
//! hold it. The view names the node only when the home keeps a splash (`about_state.has_splash`), so the widget draws it and nothing else.

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;
use bevy_gooey::ViewRegistry;
use bevy_gooey::view::NoProps;

use super::HostReason;
use crate::launcher::SplashArt;

/// Why this file's widget is written in Rust (C4): a picture is a texture.
pub const HOST_REASON: HostReason = HostReason::Drawn;

pub fn register(r: &mut ViewRegistry) {
    r.widget("about_picture", |e, _: &NoProps, _| put_the_splash_on(e));
}

/// **Put the home's splash on `e`**, drawn at its own proportions so it is never stretched; nothing when the home keeps none.
fn put_the_splash_on(e: &mut EntityCommands) {
    let id = e.id();
    e.commands().queue(move |world: &mut World| {
        let Some((handle, size)) = world.get_resource::<SplashArt>().and_then(|splash| splash.0.clone()) else { return };
        if let Ok(mut node) = world.get_entity_mut(id) {
            node.insert((bevy_gooey::aspect_image(handle, size.x, size.x / size.y), Name::new("about splash")));
        }
    });
}
