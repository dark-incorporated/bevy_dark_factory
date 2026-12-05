//! **The compiled table is the checkout** (HC-04, #771; `docs/design/hot-chrome.md` C2): `chrome_files::COMPILED` holds exactly
//! the files on disk under `CHROME_DIRS` and `CHROME_FILES` with a chrome extension, with their bytes. `build.rs` spells the two
//! lists again (a build script cannot link its own crate), so this test is what fails when they drift, or when a file added
//! under a chrome directory was not compiled in.

use std::path::Path;

use bevy_dark_factory::chrome_files::{CHROME_DIRS, CHROME_FILES, COMPILED, is_chrome_extension};

fn walk(crate_dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(crate_dir.join(rel)) else { return };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let child = format!("{rel}/{name}");
        if entry.path().is_dir() {
            walk(crate_dir, &child, out);
        } else if is_chrome_extension(&child) {
            out.push(child);
        }
    }
}

#[test]
fn the_compiled_table_is_the_checkout() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut on_disk = Vec::new();
    for dir in CHROME_DIRS {
        walk(crate_dir, dir, &mut on_disk);
    }
    on_disk.extend(CHROME_FILES.iter().filter(|f| crate_dir.join(f).is_file()).map(|f| (*f).to_owned()));
    on_disk.sort();
    let compiled: Vec<&str> = COMPILED.iter().map(|(path, _)| *path).collect();
    assert_eq!(compiled, on_disk, "the compiled paths are the chrome files on disk");
    for (path, bytes) in COMPILED {
        let disk = std::fs::read(crate_dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(*bytes == disk.as_slice(), "{path}: the compiled bytes are not the file's");
    }
}
