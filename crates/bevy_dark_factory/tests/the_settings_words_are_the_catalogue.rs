//! **The words file the Settings screen draws and the catalogue the code keeps say the same thing** (HC-29, #796).
//!
//! `src/setting_catalogue.rs` keeps a compiled copy of every setting's label, description, category and option names (`CATALOGUE`, `CATEGORIES`), which
//! the tests of the screen, the launcher and the reports read with no world. The screen itself draws `src/words/settings.yaml`, so a saved word
//! reaches an open screen. Two copies can part: a word reworded in one and not the other would say one thing on the screen and another in a
//! sentence that quotes the catalogue. This holds them equal, and holds the two slider ends the view states equal to the ends the catalogue gives
//! a `Scale`.

#[allow(unused_imports)] // the shape every test file starts with; nothing here needs a fixture project.
use crate::fixtures;

use bevy_dark_factory::anim_view::compiled_words;
use bevy_dark_factory::setting_catalogue::{CATALOGUE, CATEGORIES, Kind, SIZE_SLIDER, category_name_in, description_in, label_in, option_names_in};
use bevy_dark_factory::settings::GRID_STRENGTH_RANGE;

const SETTINGS_VIEW: &str = include_str!("../src/views/settings.yaml");

#[test]
fn every_label_description_category_and_option_is_the_words_file_s() {
    let words = compiled_words();
    let mut parted = Vec::new();
    for setting in CATALOGUE {
        if label_in(words, setting) != setting.label {
            parted.push(format!("{}: label `{}` in the code, `{}` in the words", setting.key, setting.label, label_in(words, setting)));
        }
        if description_in(words, setting) != setting.description {
            parted.push(format!("{}: description `{}` in the code, `{}` in the words", setting.key, setting.description, description_in(words, setting)));
        }
        if let Kind::Options(names) = setting.kind {
            let said = option_names_in(words, setting);
            if said != names {
                parted.push(format!("{}: options {names:?} in the code, {said:?} in the words", setting.key));
            }
        }
    }
    for (at, name) in CATEGORIES.iter().enumerate() {
        if category_name_in(words, at) != *name {
            parted.push(format!("category {at}: `{name}` in the code, `{}` in the words", category_name_in(words, at)));
        }
    }
    assert!(parted.is_empty(), "the catalogue and src/words/settings.yaml say different things:\n{}", parted.join("\n"));
}

#[test]
fn the_view_states_the_two_slider_ends_the_catalogue_gives_a_scale() {
    let ends = |(min, max): (f32, f32)| format!("min: {min:?}, max: {max:?}");
    let mut kinds = Vec::new();
    for setting in CATALOGUE {
        if let Kind::Scale { min, max } = setting.kind {
            assert!(
                (min, max) == SIZE_SLIDER || (min, max) == GRID_STRENGTH_RANGE,
                "{} is a scale from {min} to {max}, which the view has no slider for",
                setting.key
            );
            kinds.push((min, max));
        }
    }
    assert!(kinds.contains(&SIZE_SLIDER) && kinds.contains(&GRID_STRENGTH_RANGE), "the catalogue has both kinds of scale");
    for range in [SIZE_SLIDER, GRID_STRENGTH_RANGE] {
        let stated = ends(range);
        assert!(SETTINGS_VIEW.contains(&stated), "src/views/settings.yaml states no slider with `{stated}`");
    }
}
