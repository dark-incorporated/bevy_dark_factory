//! **The chrome file table** (`src/chrome_files.rs`, `docs/design/hot-chrome.md` C2).
//!
//! Writes `$OUT_DIR/chrome_files.rs`: `pub static COMPILED: &[(&str, &[u8])]`, one `include_bytes!` per file
//! under the chrome directories whose extension is one the editor reads (`yaml`, `json`, `png`, `ttf`, `otf`;
//! a licence text is none of them), sorted by path, and the chrome files that are named one by one. A release
//! draws these bytes; a development build replaces them from its checkout.
//!
//! The two lists below are `chrome_files::CHROME_DIRS` and `CHROME_FILES`, spelled again because a build script
//! cannot link the crate it builds. `tests/the_compiled_table_is_the_checkout.rs` fails when they drift: it
//! walks the crate's own constants over the disk and compares the table to what it finds.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Directories, relative to this crate, every file of which with a chrome extension is chrome.
const CHROME_DIRS: [&str; 6] = ["src/style", "src/views", "src/words", "src/defaults", "assets/ui", "assets/fonts"];

/// Single files, relative to this crate, that are chrome while their folder is not.
const CHROME_FILES: [&str; 1] = ["guides/first_map.json"];

/// The extensions of a chrome file.
const EXTENSIONS: [&str; 5] = ["yaml", "json", "png", "ttf", "otf"];

/// Every chrome file below `dir` (recursively), as a path relative to `manifest` written with `/`.
fn walk(manifest: &Path, dir: &Path, found: &mut Vec<String>) -> Result<(), String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        // A directory a row has not created yet contributes nothing.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            walk(manifest, &path, found)?;
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e)) {
            let rel = path.strip_prefix(manifest).map_err(|e| format!("{}: {e}", path.display()))?;
            found.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

fn table(manifest: &Path) -> Result<String, String> {
    let mut paths = Vec::new();
    for dir in CHROME_DIRS {
        println!("cargo:rerun-if-changed={dir}");
        walk(manifest, &manifest.join(dir), &mut paths)?;
    }
    for file in CHROME_FILES {
        println!("cargo:rerun-if-changed={file}");
        if manifest.join(file).is_file() {
            paths.push(file.to_owned());
        }
    }
    paths.sort();
    paths.dedup();
    let mut out = String::from("/// Every chrome file this binary was built with, as `(path relative to the crate, bytes)`, sorted by path.\n");
    out.push_str("pub static COMPILED: &[(&str, &[u8])] = &[\n");
    for rel in &paths {
        let absolute: PathBuf = manifest.join(rel);
        writeln!(out, "    ({rel:?}, include_bytes!({:?})),", absolute.to_string_lossy()).map_err(|e| e.to_string())?;
    }
    out.push_str("];\n");
    Ok(out)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let manifest = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => panic!("cargo sets CARGO_MANIFEST_DIR for a build script"),
    };
    let out_dir = match std::env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => panic!("cargo sets OUT_DIR for a build script"),
    };
    let source = table(&manifest).unwrap_or_else(|e| panic!("the chrome file table: {e}"));
    if let Err(e) = std::fs::write(out_dir.join("chrome_files.rs"), source) {
        panic!("the chrome file table: {e}");
    }
}
