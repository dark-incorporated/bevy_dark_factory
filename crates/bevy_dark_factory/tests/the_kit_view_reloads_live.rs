//! **The Kit's COMPOSE panel is a view, and a word and a class saved in the checkout redraw it while the person's scroll and selection stay** (HC-32, #799;
//! `docs/design/hot-chrome.md` C4 to C8).
//!
//! The panel is `src/views/compose.yaml` and its words are `src/words/compose.yaml`. With `DevModePlugin` on a copy of the checkout, the COMPOSE tab is up with
//! sixty groups, the fourth selected and the body scrolled. One word of the words file and one class of the view file are saved; within the follow sweep the panel is
//! a new node, its MEMBERS heading drawn with the saved word and its body wearing the saved class, the fourth group still the lit row, and the body scrolled where it was.
//! A release (no `DevModePlugin`) reads the compiled files and nothing the checkout says.
//!
//! *"Live reload recreates the entire UI. If you need to preserve state or values, store them so the window restores them after recreation"* (home-still `c2a8a78f9c0049c170aa21476d491a52`):
//! the scroll is gooey's `ScrollPosition` carried by the body's node `id`, and the selection is `ComposeState`, the editor's own, which no redraw touches.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts, sha256_hex};
use bevy_dark_factory::compose::ComposeState;
use bevy_dark_factory::tiles::{self, Mode};
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, WINDOW, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/compose.yaml";
const WORDS_FILE: &str = "src/words/compose.yaml";

/// The word the person's agent changes, as the shipped file writes it and as the agent writes it, and what each draws for the selected group.
const SHIPPED_WORD: &str = "members_of: \"MEMBERS OF `{id}`\"";
const SAVED_WORD: &str = "members_of: \"PARTS OF `{id}`\"";
const SELECTED: usize = 3;
const SHIPPED_HEADING: &str = "MEMBERS OF `site/group_03`";
const SAVED_HEADING: &str = "PARTS OF `site/group_03`";

/// The class the agent adds to the body.
const SHIPPED_BODY: &str = "      id: body\n";
const SAVED_BODY: &str = "      id: body\n      class: chrome-gap-row\n";
const SAVED_CLASS: &str = "chrome-gap-row";

/// How many groups the project has: more than the window holds, so the body scrolls.
const GROUPS: usize = 60;
/// How far the body is scrolled, logical px: well inside what sixty groups overflow by.
const SCROLLED_PX: f32 = 120.0;

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// **An editor on a project of sixty groups whose settings name a copy of the chrome as `editor_source`**, with `DevModePlugin` when `development_mode`.
fn kit_editor(name: &str, development_mode: bool) -> Editor {
    let mut fixture = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha");
    for n in 0..GROUPS {
        fixture = fixture.composition(&format!("site/group_{n:02}"), &[("site/wall", "site/wall", (0.0, 0.0))]);
    }
    let root = fixture.build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    if development_mode {
        app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    }
    bevy_dark_factory::harness::resize_surface(&mut app, WINDOW.0, WINDOW.1).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    Editor { app, checkout }
}

/// The node of the COMPOSE view that has `id`, once the view is drawn.
fn node(app: &mut App, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == "compose" && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Every text the COMPOSE view draws.
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view == "compose").map(|(text, _)| text.0.clone()).collect()
}

/// The text of the group row the COMPOSE view lights, when there is one. A selected group also lights one of its members, so the row is chosen by
/// its item key and never by which lit row the query meets first.
fn lit_row(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let lit: Vec<Entity> = world
        .query_filtered::<(Entity, &ViewNodeOrigin), (With<bevy::ui::Selected>, With<bevy::ui_widgets::Button>)>()
        .iter(world)
        .filter(|(_, origin)| origin.view == "compose" && origin.item_key.as_deref().is_some_and(|key| key.starts_with("is_group")))
        .map(|(entity, _)| entity)
        .collect();
    lit.into_iter().find_map(|row| {
        let kids = world.get::<Children>(row)?;
        kids.iter().find_map(|kid| world.get::<Text>(kid).map(|text| text.0.clone()))
    })
}

/// **The COMPOSE tab up, the fourth group selected and the body scrolled**, and its view drawn.
fn with_the_tab_open(name: &str, development_mode: bool) -> Editor {
    let mut editor = kit_editor(name, development_mode);
    let app = &mut editor.app;
    app.world_mut().run_system_cached_with(tiles::go_to_tab, Mode::Compose).expect("the COMPOSE tab opens");
    app.world_mut().resource_mut::<ComposeState>().selected = SELECTED;
    let drawn = pump_until(app, SHOWN_WITHIN, |app| node(app, "body").is_some() && texts(app).iter().any(|text| text == SHIPPED_HEADING));
    assert!(drawn.is_some(), "the COMPOSE tab never drew its view with the fourth group selected: {:?}", texts(app));
    let body = node(app, "body").expect("the body");
    app.world_mut().entity_mut(body).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_PX)));
    settle_support::settle(app);
    editor
}

/// The body's scroll, logical px.
fn scrolled(app: &mut App) -> f32 {
    let body = node(app, "body").expect("the body");
    app.world().get::<ScrollPosition>(body).map_or(0.0, |scroll| scroll.0.y)
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_compose_panel_and_keep_its_scroll_and_selection() {
    let mut editor = with_the_tab_open("kit_view_reloads_live", true);
    let panel = node(&mut editor.app, "panel").expect("the panel");
    let lit = lit_row(&mut editor.app).expect("a row is lit");
    assert!(lit.starts_with("site/group_03"), "the fourth group is the lit row before the edit: {lit}");
    let before = scrolled(&mut editor.app);
    assert!(before > 0.0, "the body is scrolled before the edit: {before}");

    let edits = [(WORDS_FILE, SHIPPED_WORD, SAVED_WORD), (VIEW_FILE, SHIPPED_BODY, SAVED_BODY)];
    let mut saved = Vec::new();
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(&editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        let text = text.replacen(shipped, edited, 1);
        std::fs::write(file_in(&editor, file), &text).expect("a saved file");
        saved.push((file, text));
    }

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|text| text == SAVED_HEADING) && node(app, "panel").is_some_and(|now| now != panel));
    assert!(redrawn.is_some(), "the saved word and class never redrew the panel: {:?}", texts(&mut editor.app));
    let now = texts(&mut editor.app);
    assert!(!now.iter().any(|text| text == SHIPPED_HEADING), "the shipped word is gone from the panel: {now:?}");

    let body = node(&mut editor.app, "body").expect("the body again");
    let class = editor.app.world().get::<StyleClass>(body).expect("the body has a class");
    assert!(class.has(SAVED_CLASS), "the body wears the saved class: {class:?}");

    // The person's place: the same group is lit, and the body is scrolled where it was.
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| lit_row(app).is_some_and(|row| row.starts_with("site/group_03")));
    assert!(kept.is_some(), "the redrawn panel does not light the fourth group: {:?}", lit_row(&mut editor.app));
    assert_eq!(editor.app.world().resource::<ComposeState>().selected, SELECTED, "the selection is the person's, and the redraw left it");
    let after = scrolled(&mut editor.app);
    assert!((after - before).abs() <= 1.0, "the body keeps its scroll: {before} before, {after} after");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, text) in &saved {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), text, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
        assert_eq!(verdict.live_sha, sha256_hex(text.as_bytes()), "the verdict of {file} names the bytes in use");
    }
    settle_support::settle(&mut editor.app);
}

#[test]
fn a_release_draws_the_compiled_compose_panel_and_not_the_checkouts() {
    let mut editor = with_the_tab_open("kit_view_release", false);
    let panel = node(&mut editor.app, "panel").expect("the panel");
    let words = std::fs::read_to_string(file_in(&editor, WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, WORDS_FILE), words.replacen(SHIPPED_WORD, SAVED_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|text| text == SAVED_HEADING) || node(app, "panel") != Some(panel));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|text| text == SHIPPED_HEADING), "and the panel still says what it was compiled to say");
}
