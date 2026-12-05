//! **The rig bench's two panels are views, and saving their files in the checkout redraws them** (HC-26, #793; `docs/design/hot-chrome.md` C4 to C8).
//!
//! The Animation workspace's inspector is `src/views/anim_detail.yaml` and its rig list `src/views/anim_rig.yaml`; their words are
//! `src/words/anim_detail.yaml` and `src/words/anim_rig.yaml`, and the sheet's rule for the inspector's title is `.anim-detail-title` in
//! `src/style/editor.yaml`. In development mode an agent changes one word and one class in each view while the workspace is up: within the
//! follow sweep both panels are drawn again with the new word and the new class, and the person's place in them stays, the inspector's scroll
//! position, the rig the bench is on, and whether the list is shown. A release (no `DevModePlugin`) reads the compiled files and nothing
//! the checkout says.

use crate::fixtures;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, Selected};
use bevy_dark_factory::anim_tab::{BenchState, RigBench, SlotPane};
use bevy_dark_factory::chrome_files::{CRATE_DIR, ChromeFiles, ChromeOutcome, ChromeVerdicts};
use bevy_dark_factory::keys::{self, Action, Live};
use bevy_dark_factory::workspace::Workspace;
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const RIG_VIEW_FILE: &str = "src/views/anim_rig.yaml";
const RIG_WORDS_FILE: &str = "src/words/anim_rig.yaml";
const DETAIL_VIEW_FILE: &str = "src/views/anim_detail.yaml";
const DETAIL_WORDS_FILE: &str = "src/words/anim_detail.yaml";

/// The words the person's agent changes, as the shipped files write them and as the agent writes them.
const SHIPPED_HEADING_WORD: &str = "heading: \"RIGS\"";
const SAVED_HEADING_WORD: &str = "heading: \"RIG LIST\"";
const SHIPPED_HEADING: &str = "RIGS";
const SAVED_HEADING: &str = "RIG LIST";
const SHIPPED_TITLE_WORD: &str = "title: \"INSPECTOR\"";
const SAVED_TITLE_WORD: &str = "title: \"BENCH\"";
const SHIPPED_TITLE: &str = "INSPECTOR";
const SAVED_TITLE: &str = "BENCH";

/// The classes the agent changes: the list's heading row, which the shipped view stands a tight step apart, and the inspector's title.
const SHIPPED_HEADING_CLASS: &str = "class: chrome-gap-tight";
const SAVED_HEADING_CLASS: &str = "class: chrome-gap-row";
const SHIPPED_HEADING_CLASS_NAME: &str = "chrome-gap-tight";
const SAVED_HEADING_CLASS_NAME: &str = "chrome-gap-row";
const SHIPPED_TITLE_CLASS: &str = "class: anim-detail-title";
const SAVED_TITLE_CLASS: &str = "class: anim-detail-title chrome-gap-row";
const SAVED_TITLE_CLASS_NAME: &str = "chrome-gap-row";

/// Where the person has scrolled the inspector to, in logical px: less than any rig's slot table is taller than the pane.
const SCROLLED_TO: f32 = 20.0;

/// The rig the bench is put on: a fixture of the repository's own manifest, whose mesh the project is given.
const RIG: &str = "cipher_field";

fn file_in(editor: &Editor, file: &str) -> std::path::PathBuf {
    editor.checkout.join(CRATE_DIR).join(file)
}

/// The node of `view` that has `id`, once the view is drawn.
fn node(app: &mut App, view: &str, id: &str) -> Option<Entity> {
    let world = app.world_mut();
    world.query::<(Entity, &ViewNodeOrigin)>().iter(world).find(|(_, origin)| origin.view == view && origin.id.as_deref() == Some(id)).map(|(entity, _)| entity)
}

/// Every text the bench's two views draw (the Map workspace's own `INSPECTOR` is a different panel, hidden, that says the same word).
fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world.query::<(&Text, &ViewNodeOrigin)>().iter(world).filter(|(_, origin)| origin.view.starts_with("anim_")).map(|(text, _)| text.0.clone()).collect()
}

/// **Press the chord that shows the rig list**, the way a person does: the modifier and the key, then their releases.
fn press_the_chord(app: &mut App) {
    let binding = keys::binding(Action::ToggleRigs);
    let tap = |app: &mut App, code: KeyCode, state: bevy::input::ButtonState| {
        app.world_mut().write_message(bevy::input::keyboard::KeyboardInput {
            key_code: code,
            logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    };
    for key in keys::MOD_KEYS {
        tap(app, key, bevy::input::ButtonState::Pressed);
    }
    tap(app, binding.key, bevy::input::ButtonState::Pressed);
    tap(app, binding.key, bevy::input::ButtonState::Released);
    for key in keys::MOD_KEYS {
        tap(app, key, bevy::input::ButtonState::Released);
    }
}

/// The rig column's `display`.
fn list_display(app: &mut App) -> Option<Display> {
    let world = app.world_mut();
    world.query_filtered::<&Node, With<RigBench>>().iter(world).next().map(|node| node.display)
}

/// **An editor in the Animation workspace**, on a project that has the repository's rigs and the first one's mesh, with both panels drawn and
/// the rig list shown.
fn on_the_bench(name: &str, development_mode: bool) -> Editor {
    let mut editor = editor(name, development_mode, None);
    let project = editor.checkout.parent().expect("the checkout is in the project's folder").to_path_buf();
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    std::fs::create_dir_all(project.join("assets/blueprint")).expect("a blueprint folder");
    std::fs::copy(repo.join("blueprint/rigs.yaml"), project.join("assets/blueprint/rigs.yaml")).expect("the repository's rigs");
    std::fs::create_dir_all(project.join("assets/characters")).expect("a characters folder");
    std::fs::copy(repo.join(format!("characters/{RIG}.glb")), project.join(format!("assets/characters/{RIG}.glb"))).expect("the rig's mesh");

    let id = format!("workspace.{}", Workspace::Animation.id());
    let command = bevy_dark_factory::commands::by_id(&id).unwrap_or_else(|| panic!("`{id}` is not a command"));
    let live = *editor.app.world().resource::<Live>();
    editor.app.world_mut().resource_mut::<bevy_dark_factory::command_run::Chords>().queue(&command, live);
    settle_support::settle(&mut editor.app);
    assert_eq!(editor.app.world().resource::<Workspace>(), &Workspace::Animation, "the command did not open the Animation workspace");

    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        node(app, "anim_detail", "pane").is_some() && node(app, "anim_rig", "list").is_some() && app.world().resource::<BenchState>().names().contains(&RIG)
    });
    assert!(drawn.is_some(), "the Animation workspace never drew its two panels from their views");
    let at = editor.app.world().resource::<BenchState>().names().iter().position(|n| *n == RIG).expect("the bench lists the rig");
    editor.app.world_mut().resource_mut::<BenchState>().selected = at;
    press_the_chord(&mut editor.app);
    settle_support::settle(&mut editor.app);
    assert_eq!(list_display(&mut editor.app), Some(Display::Flex), "the chord did not show the rig list");
    editor
}

/// Whether the inspector's pane has more to scroll than it shows.
fn pane_scrolls(app: &mut App) -> bool {
    let Some(pane) = node(app, "anim_detail", "pane") else { return false };
    app.world().get::<ComputedNode>(pane).is_some_and(|n| n.content_size().y > n.size().y + SCROLLED_TO / n.inverse_scale_factor().max(f32::EPSILON))
}

#[test]
fn a_word_and_a_class_saved_in_the_checkout_redraw_the_bench_and_keep_its_place() {
    let mut editor = on_the_bench("anim_view_reloads_live", true);
    let scrolls = pump_until(&mut editor.app, SHOWN_WITHIN, pane_scrolls);
    assert!(scrolls.is_some(), "the inspector never had more than a pane's worth to show for {RIG}");
    let (pane, list, title) = (
        node(&mut editor.app, "anim_detail", "pane").expect("the inspector's pane"),
        node(&mut editor.app, "anim_rig", "list").expect("the rig list"),
        node(&mut editor.app, "anim_detail", "title").expect("the inspector's title"),
    );
    assert!(editor.app.world().entity(pane).contains::<SlotPane>(), "the pane is the bench's slot pane");
    let before = texts(&mut editor.app);
    assert!(before.iter().any(|t| t == SHIPPED_HEADING) && before.iter().any(|t| t == SHIPPED_TITLE), "the panels say `{SHIPPED_HEADING}` and `{SHIPPED_TITLE}` before the edit");
    editor.app.world_mut().entity_mut(pane).insert(ScrollPosition(Vec2::new(0.0, SCROLLED_TO)));
    let selected = editor.app.world().resource::<BenchState>().selected;

    let edits = [
        (RIG_VIEW_FILE, SHIPPED_HEADING_CLASS, SAVED_HEADING_CLASS),
        (RIG_WORDS_FILE, SHIPPED_HEADING_WORD, SAVED_HEADING_WORD),
        (DETAIL_VIEW_FILE, SHIPPED_TITLE_CLASS, SAVED_TITLE_CLASS),
        (DETAIL_WORDS_FILE, SHIPPED_TITLE_WORD, SAVED_TITLE_WORD),
    ];
    let mut saved = Vec::new();
    for (file, shipped, edited) in edits {
        let text = std::fs::read_to_string(file_in(&editor, file)).expect("the copied file");
        assert!(text.contains(shipped), "{file} holds what the fixture edits: {shipped:?}");
        let text = text.replacen(shipped, edited, 1);
        std::fs::write(file_in(&editor, file), &text).expect("a saved file");
        saved.push((file, text));
    }

    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let now = texts(app);
        now.iter().any(|t| t == SAVED_HEADING)
            && now.iter().any(|t| t == SAVED_TITLE)
            && node(app, "anim_detail", "pane").is_some_and(|now| now != pane)
            && node(app, "anim_rig", "list").is_some_and(|now| now != list)
    });
    assert!(redrawn.is_some(), "the saved words and classes never redrew the bench");
    let now = texts(&mut editor.app);
    assert!(!now.iter().any(|t| t == SHIPPED_HEADING || t == SHIPPED_TITLE), "the shipped words are gone from the panels");

    let settled = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        node(app, "anim_detail", "pane").is_some_and(|pane| app.world().get::<ScrollPosition>(pane).map(|p| p.0) == Some(Vec2::new(0.0, SCROLLED_TO)))
    });
    let pane_now = node(&mut editor.app, "anim_detail", "pane").expect("the inspector's pane again");
    assert!(settled.is_some(), "the respawn kept where the person had scrolled to: {:?}", editor.app.world().get::<ScrollPosition>(pane_now));
    let title_now = node(&mut editor.app, "anim_detail", "title").expect("the inspector's title again");
    assert_ne!(title_now, title, "the view's nodes were drawn again");
    let class = editor.app.world().get::<StyleClass>(title_now).expect("the title has a class");
    assert!(class.has(SAVED_TITLE_CLASS_NAME) && class.has("anim-detail-title"), "the title wears the saved class: {class:?}");
    let heading_now = node(&mut editor.app, "anim_rig", "heading").expect("the rig list's heading row");
    let class = editor.app.world().get::<StyleClass>(heading_now).expect("the heading row has a class");
    assert!(class.has(SAVED_HEADING_CLASS_NAME) && !class.has(SHIPPED_HEADING_CLASS_NAME), "the heading row wears the saved class: {class:?}");

    // The person's place in the list: the rig the bench is on is still the selected row, and the list is still shown.
    assert_eq!(editor.app.world().resource::<BenchState>().selected, selected, "the bench is still on the rig it was on");
    let marked = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        let world = app.world_mut();
        let rows: Vec<usize> = world.query_filtered::<&bevy_dark_factory::anim_tab::RigRow, With<Selected>>().iter(world).map(|row| row.0).collect();
        rows == [selected]
    });
    assert!(marked.is_some(), "the redrawn list does not mark the rig the bench is on");
    assert_eq!(list_display(&mut editor.app), Some(Display::Flex), "the redrawn list is shown, as the person left it");

    let files = editor.app.world().resource::<ChromeFiles>();
    for (file, text) in &saved {
        let revision = files.revision(file);
        assert_eq!(files.text(file).expect("the chrome file"), text, "the table holds what was saved of {file}");
        let verdict = editor.app.world().resource::<ChromeVerdicts>().of_revision(file, revision).expect("a verdict on the saved revision").clone();
        assert_eq!(verdict.outcome, ChromeOutcome::Applied, "{file} is applied");
    }
}

#[test]
fn a_release_draws_the_compiled_bench_and_not_the_checkouts() {
    let mut editor = on_the_bench("anim_view_release", false);
    let list = node(&mut editor.app, "anim_rig", "list").expect("the rig list");
    let words = std::fs::read_to_string(file_in(&editor, RIG_WORDS_FILE)).expect("the copied words file");
    std::fs::write(file_in(&editor, RIG_WORDS_FILE), words.replacen(SHIPPED_HEADING_WORD, SAVED_HEADING_WORD, 1)).expect("a saved words file");
    let moved = pump_until(&mut editor.app, SHOWN_WITHIN, |app| texts(app).iter().any(|t| t == SAVED_HEADING) || node(app, "anim_rig", "list") != Some(list));
    assert!(moved.is_none(), "a release read the checkout's words");
    assert!(texts(&mut editor.app).iter().any(|t| t == SHIPPED_HEADING), "and the list still says what it was compiled to say");
}

/// **The numbers a view states are the numbers the module names**: the slot table's two fixed columns and the diagnosis' indent are cells,
/// whose widths are what `anim_tab::slot_cell`, `kind_cell` and `indent_cell` compute from the type's metrics (#244). A view is data and a
/// function is code; this holds the two together.
#[test]
fn the_view_states_the_cell_widths_the_module_names() {
    let _ = fixtures::DEFAULT_KIT;
    let view = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DETAIL_VIEW_FILE)).expect("the inspector's view");
    let width_of = |id: &str| -> f32 {
        let at = view.find(&format!("id: {id},")).or_else(|| view.find(&format!("id: {id}\n"))).unwrap_or_else(|| panic!("the view has no node `{id}`"));
        let rest = &view[at..];
        let from = rest.find("width: ").unwrap_or_else(|| panic!("`{id}` states no width")) + "width: ".len();
        let number: String = rest[from..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        number.parse().unwrap_or_else(|e| panic!("`{id}`'s width {number:?}: {e}"))
    };
    for (id, module) in [
        ("slot_cell", bevy_dark_factory::anim_tab::slot_cell()),
        ("kind_cell", bevy_dark_factory::anim_tab::kind_cell()),
        ("diff_indent", bevy_dark_factory::anim_tab::indent_cell()),
        ("sub_indent", bevy_dark_factory::anim_tab::slot_cell()),
    ] {
        let stated = width_of(id);
        assert!((stated - module).abs() < 0.01, "`{id}` is {stated} body sizes wide in anim_detail.yaml and the module computes {module}");
    }
}
