//! **A person never restyles the editor** (HC-05, #772; owner, 2026-12-04). `<config_dir>/Blueprint/style.yaml` is not read: the
//! editor looks for it once at start (`style::retired_person_style`, which `main` calls with the platform's config folder) and,
//! when it is there, the status line says `<path> is no longer read: the editor's look is its own`. The file stays on disk,
//! untouched, and nothing in it is drawn.

use bevy_dark_factory::editor::EditorState;
use bevy_dark_factory::style::{self, RetiredPersonStyle};
use bevy_gooey::GooeySkin;

use crate::fixtures;
use crate::settle_support;

/// A skin gap no sheet of the editor has: the file would draw it if the file were read.
const PERSON_GAP: f32 = 9.0;

#[test]
fn a_config_folder_with_a_style_file_is_owed_a_notice_that_names_the_file() {
    let root = fixtures::Fixture::new(&format!("person_style_notice_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");

    assert_eq!(style::retired_person_style(Some(&config)), None, "no file, no notice");
    assert_eq!(style::retired_person_style(None), None, "a platform with no config folder has nothing to look at");

    let file = config.join("style.yaml");
    let text = format!("version: 1\nskin: {{gap: {PERSON_GAP}}}\n");
    std::fs::write(&file, &text).expect("a person's old style file");
    assert_eq!(
        style::retired_person_style(Some(&config)),
        Some(format!("{} is no longer read: the editor's look is its own", file.display())),
    );
    assert_eq!(std::fs::read_to_string(&file).expect("the file stays"), text, "looking for the file leaves it untouched");
}

#[test]
fn the_notice_is_said_once_on_the_status_line_and_the_file_draws_nothing() {
    let root = fixtures::Fixture::new(&format!("person_style_unread_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let file = config.join("style.yaml");
    std::fs::write(&file, format!("version: 1\nskin: {{gap: {PERSON_GAP}}}\n")).expect("a person's old style file");
    let notice = style::retired_person_style(Some(&config)).expect("a notice");

    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    let compiled_gap = style::compiled_default().skin.gap;
    assert_ne!(compiled_gap, PERSON_GAP, "the file must say something the sheet does not");
    app.insert_resource(RetiredPersonStyle(notice.clone()));
    settle_support::settle(&mut app);

    let said = app.world().resource::<EditorState>().status.problems().iter().filter(|p| p.text == notice).count();
    assert_eq!(said, 1, "the status line says it once: {}", app.world().resource::<EditorState>().status.problem_text());
    assert!(app.world().get_resource::<RetiredPersonStyle>().is_none(), "and the notice is spent");
    assert_eq!(app.world().resource::<GooeySkin>().gap, compiled_gap, "the person's gap is not drawn");

    settle_support::settle(&mut app);
    let said = app.world().resource::<EditorState>().status.problems().iter().filter(|p| p.text == notice).count();
    assert_eq!(said, 1, "later frames do not say it again");
}
