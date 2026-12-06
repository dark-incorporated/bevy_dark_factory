//! **The Art chip stands where the one line puts it, and a live edit of the line keeps it there** (HC-27, #794).
//!
//! In the compact one line the row reads, left to right: the title, the tabs and names, the spacer, the cue, the Art chip, the problems count, the jobs, the round
//! overflow button at the right end. The chip is a node of the line the host moves in; a view that patches its row (`bevy_gooey::view`'s `put_in_order`) stands a
//! child it did not draw ahead of the nodes it did, so the order is read here, frame after frame, not once.

use crate::fixtures;

use bevy::prelude::*;
use bevy_dark_factory::chrome_files::CRATE_DIR;
use bevy_dark_factory::one_line::OneLine;
use bevy_dark_factory::shell_view::{ArtShare, ShellView};
use bevy_gooey::{StyleClass, ViewNodeOrigin};

use crate::chrome_checkout_support::{Editor, copy_chrome};
use crate::index_waits::{SHOWN_WITHIN, pump_until};
use crate::settle_support;

const VIEW_FILE: &str = "src/views/one_line.yaml";
const SHIPPED_CLASS: &str = "class: chrome-bar one-line-row";
const SAVED_CLASS: &str = "class: chrome-bar one-line-row chrome-gap-row";
const SAVED_CLASS_NAME: &str = "chrome-gap-row";

/// The piece the map holds.
const PIECE: &str = "site/wall";

/// What the row reads, as the line's children name themselves: the chip is `art`, a view node is its `id`.
const THE_ORDER: [&str; 4] = ["gap", "cue", "art", "problems"];
/// The round button at the row's right end, and the spacer before the chip.
const SPACER: &str = "gap";
const ROUND_BUTTON: &str = "overflow";
const CHIP: &str = "art";

/// How many frames the order is read for after each draw: the frames in which a patch of the row can displace the chip.
const FRAMES_READ: usize = 30;

fn editor(name: &str) -> Editor {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor(PIECE, "alpha").place(PIECE, (1.0, 1.0)).build("m");
    let checkout = copy_chrome(&root);
    let config = root.join("user_config");
    std::fs::create_dir_all(&config).expect("a config folder");
    std::fs::write(config.join("settings.yaml"), format!("version: 1\neditor_source: {}\n", checkout.display())).expect("a settings file");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(config.join("settings.yaml")));
    app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin);
    settle_support::settle(&mut app);
    Editor { app, checkout }
}

/// The line's row, when there is exactly one.
fn the_line(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<Entity, With<OneLine>>();
    let mut all = found.iter(world);
    let first = all.next()?;
    all.next().is_none().then_some(first)
}

/// **The row's children, in order, by name**: `art` for the chip, a view node's id, `?` for the rest. `None` while there is no line or no chip on it.
fn row(app: &mut App) -> Option<Vec<String>> {
    let line = the_line(app)?;
    let world = app.world();
    let kids = world.get::<Children>(line)?;
    let names: Vec<String> = kids
        .iter()
        .map(|kid| {
            if world.get::<ArtShare>(kid).is_some() {
                CHIP.to_owned()
            } else {
                world.get::<ViewNodeOrigin>(kid).and_then(|origin| origin.id.clone()).unwrap_or_else(|| "?".to_owned())
            }
        })
        .collect();
    names.iter().any(|name| name == CHIP).then_some(names)
}

fn at(names: &[String], name: &str) -> usize {
    names.iter().position(|n| n == name).unwrap_or_else(|| panic!("the row has no {name}: {names:?}"))
}

/// Why `names` is not the row's order, when it is not.
fn misplaced(names: &[String]) -> Option<String> {
    let (spacer, chip, round) = (at(names, SPACER), at(names, CHIP), at(names, ROUND_BUTTON));
    let before_the_count = names.get(chip + 1).map(String::as_str) == Some("problems");
    let ordered = spacer < chip && chip < round && before_the_count && THE_ORDER.iter().all(|name| names.contains(&(*name).to_owned()));
    (!ordered).then(|| format!("the Art chip is not after the spacer, before the problems count and the round button: {names:?}"))
}

/// Read the order on each of the next `FRAMES_READ` frames; the first that is wrong is returned.
fn first_misplaced(app: &mut App) -> Option<String> {
    for _ in 0..FRAMES_READ {
        app.update();
        if let Some(names) = row(app) {
            if let Some(why) = misplaced(&names) {
                return Some(why);
            }
        }
    }
    None
}

#[test]
fn the_art_chip_stands_after_the_spacer_and_before_the_round_button_and_a_live_edit_keeps_it_there() {
    let mut editor = editor("art_chip_order");
    editor.app.world_mut().resource_mut::<ShellView>().bands_hidden = true;
    settle_support::settle(&mut editor.app);
    let drawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| row(app).is_some());
    assert!(drawn.is_some(), "the folded bands never put the Art chip on the line");
    let line = the_line(&mut editor.app).expect("the line");
    if let Some(why) = first_misplaced(&mut editor.app) {
        panic!("on the compact line as it is drawn: {why}");
    }

    let path = editor.checkout.join(CRATE_DIR).join(VIEW_FILE);
    let text = std::fs::read_to_string(&path).expect("the copied file");
    assert!(text.contains(SHIPPED_CLASS), "one_line.yaml holds what the fixture edits");
    std::fs::write(&path, text.replacen(SHIPPED_CLASS, SAVED_CLASS, 1)).expect("a saved file");
    let redrawn = pump_until(&mut editor.app, SHOWN_WITHIN, |app| {
        the_line(app).is_some_and(|now| now != line && app.world().get::<StyleClass>(now).is_some_and(|c| c.has(SAVED_CLASS_NAME)))
    });
    assert!(redrawn.is_some(), "the saved class never redrew the line");
    let kept = pump_until(&mut editor.app, SHOWN_WITHIN, |app| row(app).is_some());
    assert!(kept.is_some(), "the redrawn line has no Art chip");
    if let Some(why) = first_misplaced(&mut editor.app) {
        panic!("after a live edit of one_line.yaml: {why}");
    }
}
