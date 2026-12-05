//! **The scanner of the completeness ratchet** (HC-09, #776; `docs/design/hot-chrome.md` C8): what `the_chrome_is_built_from_views.rs`
//! counts, and how a source file is read for it.
//!
//! The crate keeps one way to read production code for a count: a comment is dropped, and a `#[cfg(test)]` module is skipped as an
//! item, not to the end of the file (production code follows a mid-file test module in `anim_stage.rs` and `chrome.rs`). The
//! functions here are that way, written once so the next ratchet calls them rather than copying them.
//!
//! # What is a hand-built unit
//!
//! - a call of a widget of the view registry (`ViewRegistry::widget_names()`), written `bevy_gooey::<name>(`, or bare where the file
//!   imports that name from `bevy_gooey` (a name, a brace list, or the glob);
//! - a call `chrome::<fn>(` of a function whose host widget is `chrome_<fn>`, which includes the layout helpers that return
//!   `EntityCommands`;
//! - `Text::new(`, `Text::from(`, `Text(` and `Tooltip::new(`;
//! - `.note(` whose argument starts with `"` or `format!(`.
//!
//! Not counted: a comment, a test module, and the files the vocabulary lives in ([`EXEMPT`]).

use crate::fixtures;

use std::path::Path;

/// The files whose raw units are the vocabulary the views are built from, not hand-built panels (C8): `chrome.rs`, everything under
/// `view_widgets/`, and the viewport surface (`surface.rs`, `view.rs`), the exemption the raw-node census already makes.
pub fn is_exempt(file: &str) -> bool {
    file == "chrome.rs" || file == "surface.rs" || file == "view.rs" || file.starts_with("view_widgets/")
}

/// **`text` without its comments**, line for line: a `//` comment (whole line or trailing) and a `/* .. */` block (which may span
/// lines) are dropped; a string or a char literal is kept whole, so a `//` inside one (a URL) cuts nothing.
pub fn without_comments(text: &str) -> Vec<String> {
    let mut in_block = false;
    let mut in_string = false;
    let mut lines = Vec::new();
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut code = String::new();
        let mut at = 0;
        while at < chars.len() {
            let c = chars[at];
            let next = chars.get(at + 1).copied();
            if in_block {
                if c == '*' && next == Some('/') {
                    in_block = false;
                    at += 2;
                } else {
                    at += 1;
                }
            } else if in_string {
                code.push(c);
                if c == '\\' {
                    if let Some(escaped) = next {
                        code.push(escaped);
                    }
                    at += 2;
                } else {
                    if c == '"' {
                        in_string = false;
                    }
                    at += 1;
                }
            } else if c == '/' && next == Some('/') {
                break;
            } else if c == '/' && next == Some('*') {
                in_block = true;
                at += 2;
            } else if c == '"' {
                in_string = true;
                code.push(c);
                at += 1;
            } else if c == '\'' {
                // A char literal (`'"'`, `'\\n'`) is kept whole; a lifetime has no closing quote two or three chars on.
                let width = if next == Some('\\') { chars[at + 1..].iter().position(|ch| *ch == '\'').map(|p| p + 2) } else if chars.get(at + 2) == Some(&'\'') { Some(3) } else { None };
                let width = width.unwrap_or(1);
                code.extend(&chars[at..(at + width).min(chars.len())]);
                at += width;
            } else {
                code.push(c);
                at += 1;
            }
        }
        lines.push(code);
    }
    lines
}

/// **The production code of `text`, line for line**: comments dropped, and every `#[cfg(test)]` module blanked as an item. A
/// `#[cfg(test)]` line that is, or is followed by, a `mod` skips that module (the one line when it ends in `;`, else down to the next
/// line that is exactly `}` at column 0), and the lines after it are kept.
pub fn production_lines(text: &str) -> Vec<String> {
    const ATTRIBUTE: &str = "#[cfg(test)]";
    let raw: Vec<&str> = text.lines().collect();
    let mut code = without_comments(text);
    let mut at = 0;
    while at < raw.len() {
        if let Some(after) = raw[at].strip_prefix(ATTRIBUTE) {
            let on_this_line = after.trim_start().starts_with("mod ");
            let on_next_line = after.trim().is_empty() && raw.get(at + 1).is_some_and(|next| next.trim_start().starts_with("mod "));
            if on_this_line || on_next_line {
                let module = if on_this_line { at } else { at + 1 };
                let end = if raw[module].trim_end().ends_with(';') {
                    module + 1
                } else {
                    raw[module + 1..].iter().position(|line| *line == "}").map_or(raw.len(), |end| module + 1 + end + 1)
                };
                for line in &mut code[at..end] {
                    line.clear();
                }
                at = end;
                continue;
            }
        }
        at += 1;
    }
    code
}

/// Every `.rs` file under `dir`, as a path relative to `root` with `/` separators, sorted.
pub fn sources(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{dir:?}: {e}"));
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The byte offsets where `needle` starts in `haystack` with no word character before it.
fn word_starts<'a>(haystack: &'a str, needle: &'a str) -> impl Iterator<Item = usize> + 'a {
    haystack.match_indices(needle).map(|(at, _)| at).filter(|at| !haystack[..*at].chars().next_back().is_some_and(is_word_char))
}

/// **The names a file imports from `bevy_gooey`** as `(name, as written)`: `use bevy_gooey::name;` and `use bevy_gooey::{a, b as c};` give
/// `(a, a)` and `(b, c)`, so a call under an alias is counted as the widget it is. `None` is the glob, which imports every name.
fn imported_from_gooey(code: &str) -> Option<Vec<(String, String)>> {
    let mut names = Vec::new();
    for at in word_starts(code, "use bevy_gooey::") {
        let rest = &code[at + "use bevy_gooey::".len()..];
        let statement = &rest[..rest.find(';').unwrap_or(rest.len())];
        if statement.trim() == "*" {
            return None;
        }
        let inner = statement.trim().trim_start_matches('{').trim_end_matches('}');
        for item in inner.split(',') {
            let item = item.trim();
            let (name, written) = item.split_once(" as ").map_or((item, item), |(name, written)| (name.trim(), written.trim()));
            if !name.is_empty() && !name.contains("::") {
                names.push((name.to_owned(), written.to_owned()));
            }
        }
    }
    Some(names)
}

/// **How many hand-built units `text` holds in production code**, counted by `widgets` (the registry's widget names) and `chrome_fns`
/// (the functions of `chrome.rs` whose host widget is `chrome_<fn>`).
pub fn hand_built(text: &str, widgets: &[String], chrome_fns: &[String]) -> usize {
    let code = production_lines(text).join("\n");
    let imports = imported_from_gooey(&code);
    let mut found = 0;

    // A gooey widget, by its path or bare where the file imports it. A bare name is a call, not a method (`.label(`), not another path's
    // tail (`Foo::label(`) and not a definition (`fn label(`): the word boundary before it and the lack of a `.`/`:` do those.
    for name in widgets.iter().filter(|name| !name.starts_with("chrome_")) {
        let qualified = format!("bevy_gooey::{name}(");
        found += word_starts(&code, &qualified).count();
        let written: Vec<&str> = match &imports {
            None => vec![name.as_str()],
            Some(imported) => imported.iter().filter(|(original, _)| original == name).map(|(_, written)| written.as_str()).collect(),
        };
        for written in written {
            found += word_starts(&code, &format!("{written}("))
                .filter(|at| {
                    let before = code[..*at].trim_end();
                    !before.ends_with("::") && !before.ends_with('.') && !before.ends_with("fn") && !before.ends_with("->")
                })
                .count();
        }
    }
    for name in chrome_fns {
        found += word_starts(&code, &format!("chrome::{name}(")).count();
    }
    for form in ["Text::new(", "Text::from(", "Text(", "Tooltip::new("] {
        found += word_starts(&code, form).count();
    }
    for (at, _) in code.match_indices(".note(") {
        let argument = code[at + ".note(".len()..].trim_start();
        if argument.starts_with('"') || argument.starts_with("format!(") {
            found += 1;
        }
    }
    found
}

/// **The widget names of the editor's registry**, in the order the registry holds them, and the `chrome.rs` functions behind the
/// `chrome_<fn>` ones.
pub fn registry_names() -> (Vec<String>, Vec<String>) {
    let _ = fixtures::DEFAULT_KIT;
    let mut app = bevy::prelude::App::new();
    bevy_dark_factory::view_widgets::register(&mut app);
    let registry = app.world().resource::<bevy_gooey::ViewRegistry>();
    let widgets: Vec<String> = registry.widget_names().into_iter().map(str::to_owned).collect();
    let chrome_fns = widgets.iter().filter_map(|name| name.strip_prefix("chrome_")).map(str::to_owned).collect();
    (widgets, chrome_fns)
}

#[cfg(test)]
mod scan {
    use super::*;

    const WIDGETS: [&str; 3] = ["label", "button", "chrome_section"];

    fn names() -> (Vec<String>, Vec<String>) {
        (WIDGETS.iter().map(|w| (*w).to_owned()).collect(), vec!["section".to_owned()])
    }

    /// The scan itself, on a source made up for it.
    #[test]
    fn the_scan_counts_each_hand_built_form_once_in_production_code_only() {
        let (widgets, chrome_fns) = names();
        let source = r#"
use bevy_gooey::{button, label as say};
fn a() { bevy_gooey::label("x"); button("y"); say("z"); }
fn b() { chrome::section(p, "s"); Text::new("t"); Text::from("u"); Tooltip::new("v"); }
fn c() { state.note("one"); state.note(format!("two {}", 1)); state.note(words.text(W)); }
fn d() { let _ = TextColor(c); self.button("method"); Other::button("path"); }
// bevy_gooey::label("in a comment");
fn e() { let _ = "bevy_gooey::label(\"in a string\") // not a comment"; }
#[cfg(test)]
mod tests {
    fn inside() { Text::new("t"); bevy_gooey::label("x"); }
}
fn f() { Text("g"); }
"#;
        // a: qualified label, bare button, and `say` is the alias of label. b: section, Text::new, Text::from, Tooltip::new. c: two notes. e: one (a string is code). f: Text(.
        assert_eq!(hand_built(source, &widgets, &chrome_fns), 3 + 4 + 2 + 1 + 1);
    }

    #[test]
    fn a_glob_import_names_every_widget_bare() {
        let (widgets, chrome_fns) = names();
        assert_eq!(hand_built("use bevy_gooey::*;\nfn a() { label(\"x\"); button(\"y\"); }\n", &widgets, &chrome_fns), 2);
        assert_eq!(hand_built("fn a() { label(\"x\"); }\n", &widgets, &chrome_fns), 0, "a bare name with no import from bevy_gooey is another function");
    }
}
