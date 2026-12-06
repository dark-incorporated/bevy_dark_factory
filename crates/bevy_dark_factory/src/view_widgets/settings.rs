//! **The settings screen's host widget** (`docs/design/hot-chrome.md` C5, HC-29, #796).
//!
//! The screen is a view (`src/views/settings.yaml`). What a view cannot say is the tabs: gooey's `tabs` is one widget made of a strip that turns a
//! page and a grid cell the pages share, and the catalogue of the registry names none of its parts. `settings_tabs` is that wrapper, one node of
//! the view whose names are the source's (`options`), whose turned page is the source's (`value`), and whose pages are the view's own `for`: each
//! page is a `settings_tab_page` of the view, and the slot below is the cell they stand in.

use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{Role, TabsValue, ViewRegistry, tab_page, tabs};

use super::HostReason;

/// Why this file's widget is written in Rust (C4): the strip turns a page from a click, an arrow key and the pad's bumpers, which a node tree cannot.
pub const HOST_REASON: HostReason = HostReason::Input;

/// **Register this file's widget.**
pub fn register(r: &mut ViewRegistry) {
    r.widget("settings_tabs", |_, _: &NoProps, _| {})
        .options("settings_tabs", show_the_names)
        .input("settings_tabs", |commands, value| {
            let place = value.as_u64().ok_or("the tabs show a page's place")?;
            commands.insert(TabsValue(usize::try_from(place).map_err(|e| e.to_string())?));
            Ok(())
        })
        .slot("settings_tabs", pages_of);
    // **A page of the tabs**: gooey's own `tab_page`, a column in the one grid cell every page shares, hidden until its tab is the turned one. It is not in the registry, so the view's
    // page is this wrapper, and the node is not patched after it is built.
    r.widget("settings_tab_page", |e, _: &NoProps, _| {
        e.insert(tab_page(()));
    });
}

/// **The names of the tabs**: the strip is made the first time they arrive, and a name that changes later (an edited word) is written where it stands.
fn show_the_names(world: &mut World, tabs_entity: Entity, names: &[String]) -> Result<(), String> {
    if world.get::<TabsValue>(tabs_entity).is_none() {
        world.entity_mut(tabs_entity).insert(tabs(names.to_vec(), 0, ()));
        return Ok(());
    }
    let strip = strip_of(world, tabs_entity).ok_or("the tabs have no strip")?;
    let strip_tabs: Vec<Entity> = world.get::<Children>(strip).map(|children| children.to_vec()).unwrap_or_default();
    if strip_tabs.len() != names.len() {
        return Err(format!("the strip has {} tabs and the source names {}", strip_tabs.len(), names.len()));
    }
    let parts: Vec<Vec<Entity>> = strip_tabs.iter().map(|tab| descendants(world, *tab)).collect();
    for (name, parts) in names.iter().zip(parts) {
        for part in parts {
            if let Some(mut text) = world.get_mut::<Text>(part)
                && text.0 != *name
            {
                text.0.clone_from(name);
            }
        }
    }
    Ok(())
}

/// The children of `entity`, and theirs.
fn descendants(world: &World, entity: Entity) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut next = vec![entity];
    while let Some(at) = next.pop() {
        if let Some(children) = world.get::<Children>(at) {
            for child in children.iter() {
                out.push(child);
                next.push(child);
            }
        }
    }
    out
}

fn child_with_role(world: &World, entity: Entity, role: Role) -> Option<Entity> {
    world.get::<Children>(entity)?.iter().find(|child| world.get::<Role>(*child) == Some(&role))
}

fn strip_of(world: &World, tabs_entity: Entity) -> Option<Entity> {
    child_with_role(world, tabs_entity, Role::TabList)
}

/// **The cell every page stands in**: the view's pages are its children.
fn pages_of(world: &World, tabs_entity: Entity, _index: usize) -> Option<Entity> {
    child_with_role(world, tabs_entity, Role::TabPages)
}
