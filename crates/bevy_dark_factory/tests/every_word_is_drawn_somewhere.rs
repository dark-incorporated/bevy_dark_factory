//! **Every word is drawn somewhere** (HC-07, #774; `docs/design/hot-chrome.md` C5, the full-app ratchet).
//!
//! A word in a words file that no view and no `require_words` names is a string nothing draws: it would be edited by an agent and
//! change nothing. The check is `words::undrawn_words`; this test runs it over the shipped editor, and over the editor with a
//! word added that nothing draws, which it names.

use std::collections::BTreeSet;

use bevy_dark_factory::chrome_files::ChromeFiles;
use bevy_dark_factory::words::{RequiredWords, Words, undrawn_words};

use crate::fixtures;
use crate::settle_support;

/// The full names the views draw: each `!Word <key>` of a view file, in the view's own area, or a dotted `!Word <area>.<key>`.
fn drawn_by_views(files: &ChromeFiles, words: &Words) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    for path in files.paths_under("src/views") {
        let area = path.rsplit('/').next().and_then(|file| file.strip_suffix(".yaml")).unwrap_or_default().to_owned();
        let text = files.text(path).unwrap_or_default();
        for after in text.split("!Word ").skip(1) {
            let key: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.').collect();
            let own = format!("{area}.{key}");
            named.insert(if words.get(&own).is_some() { own } else { key });
        }
    }
    named
}

fn editor(name: &str) -> bevy::prelude::App {
    let root = fixtures::Fixture::new(&format!("{name}_{}", std::process::id())).descriptor("site/wall", "alpha").build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("{e}"));
    settle_support::settle(&mut app);
    app
}

fn undrawn(app: &bevy::prelude::App) -> Vec<String> {
    let world = app.world();
    let words = world.resource::<Words>();
    let named = drawn_by_views(world.resource::<ChromeFiles>(), words);
    undrawn_words(words, world.resource::<RequiredWords>(), &named)
}

#[test]
fn every_word_is_drawn_somewhere() {
    let mut app = editor("every_word_is_drawn");
    assert!(app.world().resource::<Words>().names().count() > 0, "the shipped editor has words");
    assert_eq!(undrawn(&app), Vec::<String>::new(), "a word nothing draws");

    // A word nothing names is refused by name.
    app.world_mut().resource_mut::<ChromeFiles>().replace("src/words/orphan.yaml", b"version: 1\nwords:\n  never_drawn: \"x\"\n".to_vec());
    settle_support::settle(&mut app);
    assert_eq!(undrawn(&app), vec!["orphan.never_drawn".to_owned()], "the word nothing draws is named");

    // A view that draws it makes it drawn.
    app.world_mut().resource_mut::<ChromeFiles>().replace("src/views/orphan.yaml", b"version: 1\nroot: !Text {text: !Word never_drawn}\n".to_vec());
    assert_eq!(undrawn(&app), Vec::<String>::new(), "a view that names the word draws it");
}
