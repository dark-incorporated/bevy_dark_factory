//! **The editor's style sheet is live** (`crate::style`): an edit to the editor's own base sheet reaches the running skin, the
//! metrics and the class rules as soon as development mode sees the file, with no rebuild; a sheet that does not read is
//! refused naming the field and the last good style stays.
//!
//! **Through the files, not the resources**, the way the editor-development agent works: the editor is built in development
//! mode on a throwaway copy of the chrome (`chrome_checkout_support`), the copy's `src/style/editor.yaml` is written
//! afterwards, and only what the editor shows is read back. The sheet is followed by the chrome folders' own watcher, so each
//! wait is on the wall clock, bounded by [`crate::index_waits::SHOWN_WITHIN`]. A person and a project have no layer of their
//! own to write (`a_persons_style_file_is_not_read`, `a_project_cannot_restyle_the_editor`).

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::{ChromeOutcome, ChromeVerdicts};
use bevy_gooey::GooeySkin;

use crate::chrome_checkout_support::{Editor, base_sheet, editor};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

/// The base sheet's key in the chrome file table.
const BASE: &str = "src/style/editor.yaml";

/// Steps frames until `done`, failing with `what` when the watcher has not shown it within [`SHOWN_WITHIN`].
fn until(app: &mut App, what: &str, done: impl FnMut(&mut App) -> bool) {
    assert!(pump_until(app, SHOWN_WITHIN, done).is_some(), "never saw: {what}");
}

/// Writes the checkout's base sheet with the first `from` replaced by `to`.
fn edit_sheet(editor: &Editor, from: &str, to: &str) {
    let file = base_sheet(&editor.checkout);
    let text = std::fs::read_to_string(&file).expect("the sheet");
    assert!(text.contains(from), "the sheet states `{from}`");
    std::fs::write(&file, text.replacen(from, to, 1)).expect("an edited sheet");
}

fn gap(app: &App) -> f32 {
    app.world().resource::<GooeySkin>().gap
}

/// The outcome of the base sheet's latest verdict.
fn base_outcome(app: &App) -> Option<ChromeOutcome> {
    app.world().resource::<ChromeVerdicts>().latest(BASE).map(|v| v.outcome.clone())
}

#[test]
fn a_sheet_edit_reaches_the_skin_is_refused_by_name_when_broken_and_keeps_the_last_good_one() {
    let mut editor = editor("style_edit", true, None);
    let base = bevy_dark_factory::style::compiled_default().skin.gap;
    assert_eq!(gap(&editor.app), base, "the running skin starts as the editor's own sheet");

    edit_sheet(&editor, "  gap: 5.0\n", "  gap: 9.0\n");
    until(&mut editor.app, "the edited sheet drawn", |app| gap(app) == 9.0);
    assert_eq!(base_outcome(&editor.app), Some(ChromeOutcome::Applied));

    edit_sheet(&editor, "  gap: 9.0\n", "  gap: 9.0\n  gapp: 1\n");
    until(&mut editor.app, "the broken sheet refused", |app| matches!(base_outcome(app), Some(ChromeOutcome::Refused { .. })));
    let Some(ChromeOutcome::Refused { reason, .. }) = base_outcome(&editor.app) else { panic!("a refusal") };
    assert!(reason.contains("gapp"), "the refusal names the key the skin does not have: {reason}");
    assert_eq!(gap(&editor.app), 9.0, "the last good sheet stays");
}

/// **A layer of another `version` is refused**, one ahead and one from before the first, naming the field: the
/// `chrome_style` kind is versioned by its own type (`bevy_dark_factory::style::STYLE_VERSION`).
#[test]
fn a_style_layer_of_another_version_is_refused() {
    for version in [0, bevy_dark_factory::style::STYLE_VERSION + 1] {
        let refused = bevy_dark_factory::style::read_layer("style.yaml", &format!("version: {version}\nskin: {{gap: 4.0}}\n"))
            .expect_err("another version is refused");
        assert_eq!(refused.kind, "chrome_style");
        assert_eq!(refused.field.as_deref(), Some("version"), "{}", refused.sentence());
    }
    assert!(bevy_dark_factory::style::read_layer("style.yaml", "skin: {gap: 4.0}\n").is_ok(), "a layer that states no version is this one");
}

#[test]
fn an_edit_to_the_checkouts_own_sheet_reaches_the_running_editor() {
    let mut editor = editor("style_base", true, None);
    let sheet = base_sheet(&editor.checkout);
    let text = std::fs::read_to_string(&sheet).expect("the sheet");
    std::fs::write(&sheet, text.replace("  gap: 5.0\n", "  gap: 7.0\n")).expect("an edited sheet");
    until(&mut editor.app, "the checkout's sheet read live, with no rebuild", |app| gap(app) == 7.0);

    std::fs::write(&sheet, text.replace("body: 11.0, heading", "body: 14.0, heading")).expect("a metric edited");
    until(&mut editor.app, "a metric edited in the sheet as the running metric", |_| bevy_dark_factory::style::metrics().r#type.body == 14.0);
    assert_eq!(gap(&editor.app), 5.0, "and the gap is the file's again");
}

/// **A type size in the sheet resizes a label already on screen**, without a respawn: the label keeps its role, and the role
/// reads the sheet's size now.
#[test]
fn a_type_size_in_the_sheet_resizes_a_label_where_it_stands() {
    let mut editor = editor("style_type", true, None);
    let label = editor.app.world_mut().spawn((Text::new("body"), bevy_dark_factory::chrome::typed(bevy_dark_factory::chrome::text::BODY))).id();
    settle_support::settle(&mut editor.app);
    let size = |app: &App| app.world().get::<TextFont>(label).expect("a font").font_size;
    let body = || bevy_dark_factory::chrome::font(bevy_dark_factory::chrome::text::BODY).font_size;
    let shipped = size(&editor.app);
    assert_eq!(shipped, body(), "the shipped body size");

    edit_sheet(&editor, "body: 11.0, heading", "body: 14.0, heading");
    until(&mut editor.app, "the sheet's body size as the running one", |_| bevy_dark_factory::style::metrics().r#type.body == 14.0);
    settle_support::settle(&mut editor.app);
    assert_eq!(size(&editor.app), body(), "the same label, at the sheet's body size");
    assert_ne!(size(&editor.app), shipped, "which is not the size it was spawned at");
}

/// How many `RebuildPanels` the editor has asked for.
#[derive(Resource, Default)]
struct Rebuilds(usize);

fn count_rebuilds(mut asked: MessageReader<bevy_dark_factory::style::RebuildPanels>, mut rebuilds: ResMut<Rebuilds>) {
    rebuilds.0 += asked.read().count();
}

/// **A measure read where panels are spawned asks for the door to be rebuilt; a type size does not**: a dock's
/// height is read once, when the dock is spawned, so only a rebuild shows its edit, while a label resizes in place.
#[test]
fn a_layout_measure_asks_for_a_rebuild_and_a_type_size_does_not() {
    let mut editor = editor("style_rebuild", true, None);
    editor.app.init_resource::<Rebuilds>();
    editor.app.add_systems(Update, count_rebuilds.after(bevy_dark_factory::style::apply_style));
    settle_support::settle(&mut editor.app);

    edit_sheet(&editor, "body: 11.0, heading", "body: 14.0, heading");
    until(&mut editor.app, "the type size applied", |_| bevy_dark_factory::style::metrics().r#type.body == 14.0);
    assert_eq!(editor.app.world().resource::<Rebuilds>().0, 0, "a type size resizes labels where they stand");

    edit_sheet(&editor, "bottom_dock_h: 148.0", "bottom_dock_h: 200.0");
    until(&mut editor.app, "the sheet's dock height as the running measure", |_| bevy_dark_factory::style::metrics().layout.bottom_dock_h == 200.0);
    settle_support::settle(&mut editor.app);
    assert_eq!(editor.app.world().resource::<Rebuilds>().0, 1, "and the door is rebuilt once to show it");
}
