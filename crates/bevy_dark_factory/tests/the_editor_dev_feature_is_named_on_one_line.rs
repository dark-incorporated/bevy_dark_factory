//! **The `editor_dev` feature is named on one line** (HC-04, #771; `docs/design/hot-chrome.md` C1, the ratchet).
//!
//! Development mode is ordinary library code that `main` adds under `cfg!(feature = "editor_dev")`. That one line is the whole
//! gate: a second `cfg!` or `#[cfg(feature = "editor_dev")]` anywhere in the crate would be a second path, compiled by nothing in
//! the gate (no step builds the feature), so the sum of the two forms over the crate's code is held at one.

use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")).flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_editor_dev_feature_is_named_on_one_line() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut named = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            // Code before a trailing comment counts; the comment does not.
            let code = code.split("//").next().unwrap_or_default();
            if code.contains("cfg!(feature = \"editor_dev\")") || code.contains("cfg(feature = \"editor_dev\")") {
                named.push(format!("{}:{}", file.strip_prefix(&src).unwrap_or(&file).display(), n + 1));
            }
        }
    }
    assert_eq!(named.len(), 1, "the feature is named by exactly one line, in main.rs: {named:?}");
    assert!(named[0].starts_with("main.rs:"), "and it is the one in main.rs: {named:?}");
}
