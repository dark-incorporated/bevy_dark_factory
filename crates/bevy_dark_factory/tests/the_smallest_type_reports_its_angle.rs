//! **The editor states its smallest type in arc minutes at a stated viewing distance, and says when it is under
//! the 25' target** (UX-34, #755).
//!
//! The seven type roles are pixels (15, 13, 11, 11, 10, 10, 9) and nothing computed an angle, so the shell could not
//! say whether its own smallest words are legible. The 24 px floor audits pointer targets, not text.
//!
//! **The one display-specific target in the sources** is at least 25 arc minutes of character height at a contrast
//! of at least 3 and 35 cd/m², and calls 23 arc minutes slightly deficient (Ayama et al. 2007,
//! `10.1007/s10043-007-0048-7`: "contrast and the size of characters contribute to legibility in a complementary
//! fashion"; four observers, a CRT of at most 82 cd/m²). The evidence is thin and it is the only checkable one; ISO
//! 9241-303 states 16 to 22 arc minutes. `surface.rs` multiplies `ui_scale` by `scale_factor`, so the same window on
//! a 2x display draws larger words and the figure follows it.
//!
//! What this file holds down:
//!
//! 1. **At the shipped sheet, 100% text and a 1600 px window, the smallest role reads under 25 arc minutes**, the
//!    Settings row says so in the chrome's accent ink and names the shortfall at the stated distance.
//! 2. **At interface 200% the figure grows** (the same role is drawn twice as large).
//!
//! A drawn row: none. The test reads the figure the row draws and the row's ink.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::ui::UiScale;
use bevy::window::{PrimaryWindow, Window, WindowResolution};
use bevy_dark_factory::settings::UserSettingsFile;
use bevy_dark_factory::settings_screen::OpenSettings;

use crate::fixtures;

/// **The one window this file states**: 1600 x 1000 logical, the issue's own size.
const WINDOW: (u32, u32) = (1600, 1000);

/// The reading of a Settings row: the words it draws and the ink it draws them in.
fn row(app: &mut App) -> (Entity, String, Color) {
    let world = app.world_mut();
    // **One line on every page that holds the row**: the screen builds an *All* page and each category's page, and
    // only the tab on screen is laid out. The pages say the same thing, which is what this holds them to.
    let mut lines = world.query::<(Entity, &Text, &ComputedNode)>();
    let found: Vec<(Entity, String)> = lines
        .iter(world)
        .filter(|(_, t, node)| t.0.contains("arc minutes") && node.size().y > 0.0)
        .map(|(e, t, _)| (e, t.0.clone()))
        .collect();
    assert!(!found.is_empty(), "a line states the smallest type's angle on the page on screen");
    let words = found[0].1.clone();
    assert!(found.iter().all(|(_, other)| *other == words), "every page that draws the row says the same thing: {found:?}");
    let entity = found[0].0;
    let ink = world.get::<TextColor>(entity).map(|c| c.0).expect("the line is drawn in some ink");
    (entity, words, ink)
}

fn editor(tag: &str, interface_scale: f32) -> App {
    let root = fixtures::Fixture::new(&format!("{tag}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    let settings: PathBuf = config.join("settings.yaml");
    std::fs::write(&settings, format!("version: 1\ntext_scale: 1.0\ninterface_scale: {interface_scale}\n")).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(UserSettingsFile(settings));
    app.world_mut().spawn((Window { resolution: WindowResolution::new(WINDOW.0, WINDOW.1), ..default() }, PrimaryWindow));
    for _ in 0..8 {
        app.update();
    }
    app.world_mut().write_message(OpenSettings);
    for _ in 0..8 {
        app.update();
    }
    app
}

/// The angle in arc minutes the words state: the leading number, before `'`.
fn stated_angle(words: &str) -> f32 {
    let digits: String = words
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse().unwrap_or_else(|_| panic!("the line states no angle: {words:?}"))
}

/// **The angle the smallest role is drawn at, from the sheet and the interface scale**, as the row should compute
/// it: the role's logical size, times the running `UiScale` (the design's density times a window's growth times
/// `scale_factor`), read as a CSS pixel (1/96 inch), seen from the stated distance.
fn measured_angle(app: &App) -> f32 {
    let metrics = bevy_dark_factory::style::metrics();
    let size = metrics.r#type.hint;
    let scale = app.world().resource::<UiScale>().0;
    bevy_dark_factory::settings_screen::smallest_type_arc_minutes(size, scale, metrics.r#type.viewing_distance_mm)
}

/// **At the shipped sheet, the smallest role is under 25' and the row says so in amber.**
#[test]
fn at_the_shipped_sheet_the_smallest_type_is_under_25_arc_minutes_and_the_row_says_so() {
    let mut app = editor("angle_shipped", 1.0);
    let (_entity, words, ink) = row(&mut app);
    let stated = stated_angle(&words);
    let measured = measured_angle(&app);
    assert!(
        (stated - measured).abs() < 0.06,
        "**the row states the angle the sheet's smallest role is drawn at** ({measured:.2}' measured, {stated} stated): {words:?}"
    );
    assert!(measured < 25.0, "**at the shipped sheet the smallest role is under the 25' target** ({measured:.2}'): {words:?}");
    assert!(
        words.contains("under 25"),
        "**the row names the shortfall against 25 arc minutes**: {words:?}"
    );
    let distance = bevy_dark_factory::style::metrics().r#type.viewing_distance_mm;
    assert!(
        words.contains(&format!("{} mm", distance.round())),
        "and the viewing distance it is measured from: {words:?}"
    );
    let accent = bevy_dark_factory::chrome::ink().accent;
    assert_eq!(ink, accent, "**the row is drawn in the chrome's amber when it falls short**, not the quiet label ink: {ink:?}");
}

/// **At interface 200% the figure grows**: the same role is drawn twice as large, so its angle is too.
#[test]
fn at_interface_two_hundred_percent_the_figure_grows() {
    let mut shipped = editor("angle_shipped_again", 1.0);
    let (_, shipped_words, _) = row(&mut shipped);
    let mut large = editor("angle_large", 2.0);
    let (_, large_words, _) = row(&mut large);
    let (small, big) = (stated_angle(&shipped_words), stated_angle(&large_words));
    assert!(
        big > small,
        "**the angle grows with the interface size** ({big} at 200% against {small} at 100%): {large_words:?}"
    );
    // Twice the interface scale is the same role drawn twice as large, so about twice the angle at 25' (the
    // small-angle approximation is within a few percent, and the row rounds to a tenth of a minute).
    assert!(
        (big / small - 2.0).abs() < 0.06,
        "and it roughly doubles ({big} / {small} = {:.2}): {large_words:?}",
        big / small
    );
    assert!(big > 25.0, "**and it passes the 25' target** ({big}'): {large_words:?}");
    let (_entity, again, ink) = row(&mut large);
    assert!(!again.contains("under 25"), "so the shortfall is gone: {again:?}");
    assert_eq!(ink, bevy_dark_factory::chrome::ink().text, "and the ink is the quiet label ink again");
}
