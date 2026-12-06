//! **Every panel header carries a "?" that opens that panel's page of the guide** (UI-91, #257).
//!
//! The written guide is `docs/guide/`, one page a subject. The Help menu lists every page, and a panel's header carries the
//! one page that covers what the panel holds, so the question a person has while looking at the panel opens the answer
//! instead of a browser search.
//!
//! **The list is data, and the tests keep it honest in both directions**: a page the guide has and the menu does not is a
//! page nobody can find, a heading the editor draws and the catalog does not name is a panel with no "?", and a catalog entry
//! whose file is gone is a "?" that opens a 404.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy_dark_factory::app_verbs::{AppVerb, LinksOff};
use bevy_dark_factory::help::{self, PanelHelp};
use bevy_dark_factory::menu_bar::EditorMenuBar;
use bevy_gooey::Activate;

use crate::fixtures;

fn updates(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn editor(tag: &str) -> App {
    let root = fixtures::Fixture::new(tag).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.init_resource::<LinksOff>();
    updates(&mut app, 8);
    app
}

fn source(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn guide_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide")
}

/// **The headings a view draws at the top of a panel** (HC-21, #788): a node of `role: title` or `role: heading` whose text is a `!Word`, read from the compiled
/// `src/views/tiles_*.yaml` and resolved through `src/words/<area>.yaml`. The Tiles and Meshes panels' headings are view words now, so the source scan below no
/// longer sees them. (Owner exception, 2026-12-05: this test reads the views.)
fn view_headings() -> Vec<String> {
    let mut found = Vec::new();
    let views = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views");
    let Ok(entries) = std::fs::read_dir(&views) else { return found };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("tiles_") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()));
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !(line.contains("role: title") || line.contains("role: heading")) {
                continue;
            }
            let word = lines[i + 1..].iter().take_while(|l| !l.trim_start().starts_with("- widget:")).find_map(|l| l.trim().strip_prefix("text: !Word "));
            let Some((area, key)) = word.and_then(|word| word.split_once('.')) else { continue };
            let words = source(&format!("words/{area}.yaml"));
            let wanted = format!("  {key}: \"");
            if let Some(rest) = words.lines().find_map(|l| l.strip_prefix(wanted.as_str()))
                && let Some(value) = rest.split('"').next()
            {
                found.push(value.to_owned());
            }
        }
    }
    found
}

/// **The headings a view draws through `chrome_panel_heading`** (HC-19, #786; owner-approved contract change, 2026-12-05): the panel's title and its "?" are one
/// node of a view file now, in any `src/views/*.yaml` (the Map's `map.yaml` and `map_palette.yaml`), and its words are a `!Word` of the view's own area,
/// or of a dotted `<area>.<key>`, resolved through `src/words/<area>.yaml`. Each is `(the file it is in, its words)`, so a failure names the file.
fn panel_heading_nodes() -> Vec<(String, String)> {
    let mut found = Vec::new();
    let views = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views");
    let Ok(entries) = std::fs::read_dir(&views) else { return found };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".yaml") else { continue };
        let text = std::fs::read_to_string(entry.path()).unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()));
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("widget: chrome_panel_heading") {
                continue;
            }
            // The node is one flow line, or a block whose `text:` is among the lines up to the next sibling.
            let word = line.split("text: !Word ").nth(1).map(|rest| rest.trim_end_matches('}').trim()).or_else(|| {
                lines[i + 1..].iter().take_while(|l| !l.trim_start().starts_with("- ")).find_map(|l| l.trim().strip_prefix("text: !Word "))
            });
            let word = word.unwrap_or_else(|| panic!("src/views/{name}: a `chrome_panel_heading` node has no `text: !Word`: `{}`", line.trim()));
            let (area, key) = word.split_once('.').unwrap_or((stem, word));
            let words = source(&format!("words/{area}.yaml"));
            let wanted = format!("  {key}: \"");
            let value = words
                .lines()
                .find_map(|l| l.strip_prefix(wanted.as_str()))
                .and_then(|rest| rest.split('"').next())
                .unwrap_or_else(|| panic!("src/views/{name}: the heading's word `{word}` is not in src/words/{area}.yaml"));
            found.push((format!("src/views/{name}"), value.to_owned()));
        }
    }
    found
}

/// Every heading the editor draws at the top of a panel: `chrome::title` for a left dock and `chrome::list_heading_in` for a
/// right one. Read from the source, and from the views, so a panel added tomorrow is not silently without a "?".
fn drawn_panel_headings() -> Vec<String> {
    let mut found = Vec::new();
    for file in ["anim_tab.rs", "compose.rs", "editor.rs", "tiles.rs"] {
        for line in source(file).lines() {
            let trimmed = line.trim();
            let rest = trimmed
                .strip_prefix("crate::chrome::title(p, \"")
                .or_else(|| trimmed.strip_prefix("crate::chrome::list_heading_in(p, \""));
            if let Some(rest) = rest
                && let Some(word) = rest.split('"').next()
            {
                found.push(word.to_owned());
            }
        }
    }
    found.extend(view_headings());
    found.extend(panel_heading_nodes().into_iter().map(|(_, words)| words));
    assert!(found.len() >= 5, "the panels' headings are read from the source: found {found:?}");
    found
}

#[test]
fn every_page_is_a_file_the_guides_index_lists() {
    let index = std::fs::read_to_string(guide_dir().join("README.md")).expect("the guide has an index");
    for page in help::PAGES {
        let path = guide_dir().join(page.file);
        assert!(path.exists(), "{} is listed in the Help menu and there is no such page", path.display());
        assert!(index.contains(page.file), "{} is not in docs/guide/README.md, so only the menu finds it", page.file);
        assert!(page.title.trim().ends_with(|c: char| !c.is_whitespace()), "{}'s title has trailing space", page.id);
    }
    // **And nothing in the directory is left out**: a page the menu cannot reach is a page only a
    // person who already knows the repository will read.
    let mut on_disk: Vec<String> = std::fs::read_dir(guide_dir())
        .expect("the guide is a directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".md") && name != "README.md")
        .collect();
    for page in help::PAGES {
        on_disk.retain(|name| name != page.file);
    }
    assert!(on_disk.is_empty(), "these pages are in docs/guide and no Help row opens them: {on_disk:?}");

    let mut ids: Vec<&str> = help::PAGES.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    let before = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), before, "two pages share an id");
}

#[test]
fn every_panel_the_editor_draws_has_a_page_and_every_page_opened_is_that_panels() {
    let headings = drawn_panel_headings();
    for (file, heading) in panel_heading_nodes() {
        assert!(
            help::page_for_panel(&heading).is_some(),
            "{file} draws a `{heading}` panel heading and the guide has no page for it, so that header would have no \"?\""
        );
    }
    for heading in &headings {
        assert!(
            help::page_for_panel(heading).is_some(),
            "the editor draws a `{heading}` panel heading and the guide has no page for it, so that header would have no \"?\""
        );
    }
    let mut app = editor(&format!("panel_help_{}", std::process::id()));
    let buttons: Vec<(Entity, String)> = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &PanelHelp)>();
        q.iter(world).map(|(e, help)| (e, help.page.to_owned())).collect()
    };
    assert!(
        buttons.len() >= 2,
        "the Map door's two panels each carry a \"?\" on their heading: found {}",
        buttons.len()
    );
    for (entity, page) in buttons {
        let page = help::page(&page).unwrap_or_else(|| panic!("{page} is not a page of the guide"));
        let url = help::url(page);
        app.world_mut().commands().trigger(Activate { entity });
        updates(&mut app, 2);
        assert!(
            app.world().resource::<LinksOff>().0.contains(&url),
            "the \"?\" on a panel opens that panel's page ({url}); the run asked for {:?}",
            app.world().resource::<LinksOff>().0
        );
    }
}

#[test]
fn the_help_menu_lists_every_page_and_a_click_opens_it() {
    let mut app = editor(&format!("panel_help_menu_{}", std::process::id()));
    let rows: Vec<(Entity, String)> = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &AppVerb)>();
        q.iter(world)
            .filter_map(|(e, verb)| match verb {
                AppVerb::GuidePage(id) => Some((e, (*id).to_owned())),
                _ => None,
            })
            .collect()
    };
    assert_eq!(rows.len(), help::PAGES.len(), "Help lists one row for every page of the guide, and no row for anything else");
    for (entity, id) in rows {
        let page = help::page(&id).unwrap_or_else(|| panic!("the menu offers `{id}` and no page has it"));
        let title = page.title;
        // The row's words are the page's title: a menu is closed almost all the time, so this reads the
        // row's own label rather than asking the screen where it is drawn.
        assert_eq!(AppVerb::GuidePage(page.id).title(), title, "the row for {} says what the page is called", page.file);
        app.world_mut().commands().trigger(Activate { entity });
        updates(&mut app, 2);
        let url = help::url(page);
        assert!(app.world().resource::<LinksOff>().0.contains(&url), "choosing {title} opens {url}");
    }
    // The bar the rows were read from is the one on screen, not a second copy of it.
    assert_eq!(app.world_mut().query_filtered::<(), With<EditorMenuBar>>().iter(app.world()).count(), 1);
}

#[test]
fn a_panel_without_a_page_carries_no_button() {
    assert!(help::page_for_panel("NOT A PANEL").is_none(), "a heading nobody mapped gets no page");
    assert!(help::page("no.such.page").is_none());
}
