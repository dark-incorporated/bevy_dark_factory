//! **Every drawn word is data** (`docs/design/hot-chrome.md` C5, HC-07, #774).
//!
//! A word is a string drawn on screen: a label, a tooltip, a status note, a toast, dialog text, a menu row, a placeholder, a panel
//! title or a command title. A string only returned to an agent over BRP, or written to a log, is not one. Each word is a **key**
//! in a words file, apart from its text, so an agent changes the interface's wording by editing a file and never a Rust literal
//! (Fluent keeps an id apart from the text the same way, `17e2ec84458dca0951aaef3cb7d36205`).
//!
//! # The files
//!
//! `src/words/<area>.yaml` holds `version: 1` and `words: {<key>: "<text>"}`. A key matches `^[a-z][a-z0-9_.]*$`; its **full name**
//! is `<area>.<key>` (the area is the file stem, and the key may hold dots). A placeholder is `{name}`. A word two areas draw goes in
//! `src/words/common.yaml`. A word with plural forms is written `<key>: {one: "...", other: "..."}` and read as `<key>.one` and
//! `<key>.other`.
//!
//! Words are read through [`ChromeFiles`], the one table every chrome reader reads, with the line-exact reader every project file
//! is read with (`blueprint_model::yaml`) and the style sheet's refusal path: one [`ChromeVerdict`] per revision, a refusal on the
//! status line as `<path>:<line> refused: <reason>`, and the last good words kept in use.
//!
//! # A missing required word refuses the load
//!
//! A module that draws a word through Rust names it with [`WordsAppExt::require_words`], optionally with its argument names
//! (`Word("confirm.keys_with_alt(yes,key,alt,no)")`), which are then checked against the word's placeholders. A required word
//! missing from the files, or whose placeholders are not its arguments, **refuses the load, naming it**. The SEKE 2015 study
//! (`10.18293_seke2015-018`) found the common failure is a silent fall back to a default text: an untranslated string appears in the
//! default language, or the pair is omitted and the software refers to the default file. There is no default here. At start the
//! compiled words must hold every required word, or [`WordsPlugin`] panics naming it, as a compiled reader does (a build that
//! cannot be made); in development mode a saved file that lacks one is refused by [`sync_words`] and the last good words stay.
//!
//! # Who draws what
//!
//! [`Words::format`] fills the placeholders of a word and leaves a missing argument visible as `{name}`, saying so once.
//! [`WordText`] marks a node whose `Text` is a word, and [`draw_word_texts`] keeps the two equal: when a words file changes, every
//! such node redraws. The ratchet `tests/every_word_is_drawn_somewhere.rs` refuses a word that no view and no
//! [`WordsAppExt::require_words`] names ([`undrawn_words`]).
//!
//! **The spike of #774 on the `.note(` sites of `editor.rs`** (166 today, the issue counted 108): 52 plain strings, 45 with
//! parameters (5 of those are joined from a fragment the caller built: `{over}`, `{how}`, `{auto}`, `{then}`, `{said}`), 11 count a
//! thing with `(s)`, 6 are an `if` or a `match` over several sentences, 51 pass on a summary an operation made and 1 a constant.
//! Fragments are 3% of the sites, so `{name}` is the whole model and no fragment join is needed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use bevy::prelude::*;
use serde::Deserialize;

use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts, refusal_sentence};

/// **The folder of the words files**, relative to `crates/bevy_dark_factory/`: one of [`chrome_files::CHROME_DIRS`].
pub const WORDS_DIR: &str = "src/words";

/// **The version of a words file this build reads.**
pub const WORDS_VERSION: u32 = 1;

/// The plural form a count of one is drawn with.
pub const PLURAL_ONE: &str = "one";

/// The plural form every other count is drawn with.
pub const PLURAL_OTHER: &str = "other";

/// **A word's full name**, `<area>.<key>`, and optionally the names of the arguments a Rust site fills it with:
/// `Word("confirm.keys_with_alt(yes,key,alt,no)")`.
///
/// The argument names are what [`WordsAppExt::require_words`] checks against the word's placeholders; every other reader
/// takes [`Word::name`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Word(pub &'static str);

impl Word {
    /// **The full name**, without the argument list.
    pub fn name(self) -> &'static str {
        self.0.split_once('(').map_or(self.0, |(name, _)| name)
    }

    /// **The argument names the site declared**, or `None` when it declared none (then the placeholders are not checked). A
    /// list that does not end in `)` is an `Err`.
    pub fn arguments(self) -> Result<Option<Vec<&'static str>>, String> {
        let Some((_, rest)) = self.0.split_once('(') else { return Ok(None) };
        let Some(list) = rest.strip_suffix(')') else {
            return Err(format!("`{}` opens an argument list and does not close it", self.0));
        };
        Ok(Some(list.split(',').map(str::trim).filter(|name| !name.is_empty()).collect()))
    }

    /// **The area**: the part of the name before its first dot.
    pub fn area(self) -> Option<&'static str> {
        self.name().split_once('.').map(|(area, _)| area)
    }
}

/// **Where a words file stands**: `src/words/<area>.yaml`.
pub fn words_path(area: &str) -> String {
    format!("{WORDS_DIR}/{area}.yaml")
}

// ── the files ───────────────────────────────────────────────────────────────────────────────────

/// What a words file says, as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordsFile {
    version: u32,
    words: BTreeMap<String, WordEntry>,
}

/// One entry: a text, or its plural forms.
#[derive(Deserialize)]
#[serde(untagged)]
enum WordEntry {
    Text(String),
    Plural(PluralForms),
}

/// A word with plural forms.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PluralForms {
    one: String,
    other: String,
}

/// One word as it is read: its text and the placeholders the text names, sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    text: String,
    placeholders: Vec<String>,
}

/// **A words file that did not read, or a word it does not hold.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordsRefusal {
    /// The words file: `src/words/<area>.yaml`.
    pub path: String,
    /// The line the reader stopped at, when it says.
    pub line: Option<usize>,
    pub reason: String,
}

impl WordsRefusal {
    /// `<path>:<line> refused: <reason>`, the sentence the status line says.
    pub fn sentence(&self) -> String {
        refusal_sentence(&self.path, self.line, &self.reason)
    }
}

/// One words file, read and in use.
#[derive(Clone, Debug)]
struct LoadedFile {
    /// The SHA-256 of those bytes.
    sha: String,
    /// The line of `words:`, where a word a file lacks is said to be missing.
    words_line: Option<usize>,
    /// Every word by full name, plural forms flattened.
    entries: BTreeMap<String, Entry>,
    /// The line each word of the file stands on, by full name (a plural's forms share their key's line).
    lines: BTreeMap<String, usize>,
}

/// Whether `name` is a placeholder's name: `[a-z][a-z0-9_]*`.
fn is_placeholder_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Whether `key` matches `^[a-z][a-z0-9_.]*$`.
fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// **Every `{name}` in `text`**, sorted and without repeats. A brace that is not part of one is refused.
fn placeholders_of(text: &str) -> Result<Vec<String>, String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        if rest.as_bytes()[at] == b'}' {
            return Err(format!("`}}` closes no placeholder in `{text}`"));
        }
        let after = &rest[at + 1..];
        let Some(end) = after.find('}') else { return Err(format!("`{{` opens a placeholder that never closes in `{text}`")) };
        let name = &after[..end];
        if !is_placeholder_name(name) {
            return Err(format!("`{{{name}}}` is not a placeholder: a name is lowercase letters, digits and `_`, starting with a letter"));
        }
        found.insert(name.to_owned());
        rest = &after[end + 1..];
    }
    Ok(found.into_iter().collect())
}

/// **The line of the top-level `words:` key**, counted from 1. The walk's own line for `words` is its first entry's, so a refusal that
/// names a missing word would point below the key a person adds it under.
fn words_key_line(text: &str) -> Option<usize> {
    text.lines().position(|line| line.starts_with("words:")).map(|index| index + 1)
}

/// **Read one words file.** `path` is `src/words/<area>.yaml`; `text` its bytes as text.
fn read_file(path: &str, text: &str) -> Result<ReadFile, WordsRefusal> {
    let refuse = |line: Option<usize>, reason: String| WordsRefusal { path: path.to_owned(), line, reason };
    let area = match path.strip_prefix(WORDS_DIR).and_then(|rest| rest.strip_prefix('/')).and_then(|rest| rest.strip_suffix(".yaml")) {
        Some(area) if is_key(area) && !area.contains('.') => area,
        _ => return Err(refuse(None, format!("a words file is `{WORDS_DIR}/<area>.yaml`, with an area of lowercase letters, digits and `_`"))),
    };
    let file: WordsFile = blueprint_model::yaml::from_str(text, path).map_err(|problem| {
        let reason = problem.line();
        refuse(chrome_files::line_of_reason(&reason), reason)
    })?;
    let lines = blueprint_model::yaml::lines(text);
    if file.version != WORDS_VERSION {
        return Err(refuse(lines.get("version").copied(), format!("version {} is not the {WORDS_VERSION} this build reads", file.version)));
    }
    let mut entries = BTreeMap::new();
    let mut word_lines = BTreeMap::new();
    for (key, entry) in file.words {
        let line = lines.get(&blueprint_model::yaml::key_path("words", &key)).copied();
        if !is_key(&key) {
            return Err(refuse(line, format!("`{key}` is not a key: it matches ^[a-z][a-z0-9_.]*$")));
        }
        let forms = match entry {
            WordEntry::Text(text) => vec![(key.clone(), text)],
            WordEntry::Plural(forms) => vec![(format!("{key}.{PLURAL_ONE}"), forms.one), (format!("{key}.{PLURAL_OTHER}"), forms.other)],
        };
        for (form, text) in forms {
            let placeholders = placeholders_of(&text).map_err(|reason| refuse(line, format!("`{form}`: {reason}")))?;
            if let Some(line) = line {
                word_lines.insert(format!("{area}.{form}"), line);
            }
            if entries.insert(format!("{area}.{form}"), Entry { text, placeholders }).is_some() {
                return Err(refuse(line, format!("`{form}` is defined twice: a plural form `<key>.one` or `<key>.other` is also written as a key")));
            }
        }
    }
    Ok(ReadFile { entries, words_line: words_key_line(text), lines: word_lines })
}

/// What reading one words file gives.
struct ReadFile {
    entries: BTreeMap<String, Entry>,
    words_line: Option<usize>,
    lines: BTreeMap<String, usize>,
}

/// **Whether `word` is in `files` as its site declares it**, or why not: the word's file, its entry, and its placeholders against
/// the arguments the site named.
fn check_required(files: &BTreeMap<String, LoadedFile>, word: Word) -> Result<(), WordsRefusal> {
    let name = word.name();
    let Some(area) = word.area() else {
        return Err(WordsRefusal { path: WORDS_DIR.to_owned(), line: None, reason: format!("the required word `{name}` is not `<area>.<key>`") });
    };
    let path = words_path(area);
    let refuse = |line: Option<usize>, reason: String| WordsRefusal { path: path.clone(), line, reason };
    let Some(file) = files.get(&path) else {
        return Err(refuse(None, format!("the required word `{name}` is missing: `{path}` does not exist")));
    };
    let Some(entry) = file.entries.get(name) else {
        return Err(refuse(file.words_line, format!("the required word `{name}` is missing from `{path}`")));
    };
    let arguments = word.arguments().map_err(|reason| refuse(file.words_line, reason))?;
    if let Some(arguments) = arguments {
        let named: BTreeSet<&str> = arguments.iter().copied().collect();
        let held: BTreeSet<&str> = entry.placeholders.iter().map(String::as_str).collect();
        if named != held {
            return Err(refuse(
                file.words_line,
                format!("the word `{name}` has the placeholders {held:?} and its site fills {named:?}: they must be the same names"),
            ));
        }
    }
    Ok(())
}

// ── the resource ────────────────────────────────────────────────────────────────────────────────

/// **The words, as the files say them now.** A word is read by its [`Word`]; the files are [`ChromeFiles`]'.
#[derive(Resource, Default)]
pub struct Words {
    files: BTreeMap<String, LoadedFile>,
    /// The revision of each words file a verdict has been made on, applied or refused.
    decided: BTreeMap<String, u64>,
    /// Every word by full name, over every file in use.
    index: BTreeMap<String, Entry>,
    /// Moves whenever a word's text does.
    revision: u64,
    /// What has been warned about, so each problem is said once.
    warned: Mutex<BTreeSet<String>>,
}

impl Words {
    /// **Read every words file of `files`, and check every required word.** All refusals at once, so a file with two missing
    /// words names both.
    pub fn load(files: &ChromeFiles, required: &[Word]) -> Result<Words, Vec<WordsRefusal>> {
        let mut words = Words::default();
        let mut refusals = Vec::new();
        for path in files.paths_under(WORDS_DIR) {
            let revision = files.revision(path);
            let read = files.text(path).map_err(|reason| WordsRefusal { path: path.to_owned(), line: None, reason }).and_then(|text| read_file(path, text));
            match read {
                Ok(ReadFile { entries, words_line, lines }) => {
                    let sha = files.bytes(path).map(chrome_files::sha256_hex).unwrap_or_default();
                    words.files.insert(path.to_owned(), LoadedFile { sha, words_line, entries, lines });
                }
                Err(refusal) => refusals.push(refusal),
            }
            words.decided.insert(path.to_owned(), revision);
        }
        refusals.extend(required.iter().filter_map(|word| check_required(&words.files, *word).err()));
        if !refusals.is_empty() {
            return Err(refusals);
        }
        words.reindex();
        Ok(words)
    }

    /// **The compiled words**, read once from the files this binary was built with: what a caller with no world reads (a pure function that
    /// says a sentence, pinned by tests that hold no `App`). A compiled file that does not read is a build that cannot be made.
    pub fn compiled() -> &'static Words {
        use std::sync::LazyLock;
        static COMPILED: LazyLock<Words> = LazyLock::new(|| {
            Words::load(&ChromeFiles::default(), &[]).unwrap_or_else(|refusals| {
                let said: Vec<String> = refusals.iter().map(WordsRefusal::sentence).collect();
                panic!("the compiled words are refused:\n{}", said.join("\n"))
            })
        });
        &COMPILED
    }

    /// **Read `text` as the words file `path` would be, and check every required word against the files as they would stand**, or
    /// say why not: the check `editor/patch` makes before it writes a byte. Answers the file's words by full name with their texts, which a
    /// view that is checked beside it reads. The words in use are not touched.
    pub fn check_file(&self, path: &str, text: &str, required: &RequiredWords) -> Result<BTreeMap<String, String>, WordsRefusal> {
        let ReadFile { entries, words_line, lines } = read_file(path, text)?;
        let mut candidate = self.files.clone();
        candidate.insert(path.to_owned(), LoadedFile { sha: String::new(), words_line, entries: entries.clone(), lines });
        let area = path.strip_prefix(WORDS_DIR).and_then(|rest| rest.strip_prefix('/')).and_then(|rest| rest.strip_suffix(".yaml"));
        if let Some(refusal) = required.0.iter().filter(|word| word.area() == area).find_map(|word| check_required(&candidate, *word).err()) {
            return Err(refusal);
        }
        Ok(entries.into_iter().map(|(name, entry)| (name, entry.text)).collect())
    }

    fn reindex(&mut self) {
        self.index = self.files.values().flat_map(|file| file.entries.iter().map(|(name, entry)| (name.clone(), entry.clone()))).collect();
        self.revision += 1;
    }

    /// **Say `problem` once.**
    fn warn_once(&self, problem: String) {
        if self.warned.lock().unwrap_or_else(PoisonError::into_inner).insert(problem.clone()) {
            warn!("{problem}");
        }
    }

    /// **The text of `word`**, placeholders as written. A word no file holds is **drawn as its own name** and said once: that is a
    /// site that did not [`WordsAppExt::require_words`], and the ratchet refuses it, so no default text hides it.
    pub fn text(&self, word: Word) -> &str {
        match self.index.get(word.name()) {
            Some(entry) => entry.text.as_str(),
            None => {
                self.warn_once(format!("no words file holds the word `{}`: it is drawn as its name", word.name()));
                word.name()
            }
        }
    }

    /// **The text of `word` with each `{name}` replaced by its argument.** A placeholder with no argument stays visible as
    /// `{name}` and is warned about once; an argument no placeholder names is ignored.
    pub fn format(&self, word: Word, args: &[(&str, &str)]) -> String {
        let text = self.text(word);
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[at..]);
                return out;
            };
            let name = &after[..end];
            match args.iter().find(|(given, _)| *given == name) {
                Some((_, value)) => out.push_str(value),
                None => {
                    self.warn_once(format!("the word `{}` was drawn without its argument `{name}`", word.name()));
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    /// **What a [`WordText`] draws.**
    pub fn draw(&self, word_text: &WordText) -> String {
        let args: Vec<(&str, &str)> = word_text.args.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        self.format(word_text.word, &args)
    }

    /// The text of the word named by its full name, or `None`: for a reader that holds names and not [`Word`]s (a view's `!Word`).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.index.get(name).map(|entry| entry.text.as_str())
    }

    /// **Where the word named `name` is written**: its file and its line (from 1) in the file in use, or `None` when no file holds it.
    pub fn origin(&self, name: &str) -> Option<(&str, usize)> {
        let (path, file) = self.files.iter().find(|(_, file)| file.entries.contains_key(name))?;
        Some((path.as_str(), *file.lines.get(name)?))
    }

    /// **The placeholders of the word named `name`**, sorted, or `None` when no file holds it.
    pub fn placeholders(&self, name: &str) -> Option<&[String]> {
        self.index.get(name).map(|entry| entry.placeholders.as_slice())
    }

    /// **Every word's full name**, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> + '_ {
        self.index.keys().map(String::as_str)
    }

    /// Moves whenever a word's text does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The words files whose revision in `files` is not the one decided.
    fn stale(&self, files: &ChromeFiles) -> Vec<String> {
        files.paths_under(WORDS_DIR).filter(|path| self.decided.get(*path) != Some(&files.revision(path))).map(str::to_owned).collect()
    }
}

/// **The words every site names**: [`WordsAppExt::require_words`] fills it, and the load checks them.
#[derive(Resource, Default, Debug)]
pub struct RequiredWords(pub Vec<Word>);

/// **A node whose `Text` is a word**, kept equal to it by [`draw_word_texts`]: when a words file changes the text is drawn again.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct WordText {
    pub word: Word,
    /// `(placeholder name, value)`.
    pub args: Vec<(String, String)>,
}

impl WordText {
    /// A word with no arguments.
    pub fn new(word: Word) -> WordText {
        WordText { word, args: Vec::new() }
    }

    /// This word with `value` for the placeholder `name`.
    pub fn with(mut self, name: &str, value: impl Into<String>) -> WordText {
        self.args.push((name.to_owned(), value.into()));
        self
    }
}

/// **Name the words a module draws through Rust.**
pub trait WordsAppExt {
    /// Require `words` (each optionally with its argument names): a word missing from the files, or with other placeholders than
    /// its arguments, refuses the load naming it.
    fn require_words(&mut self, words: &[Word]) -> &mut Self;
}

impl WordsAppExt for App {
    fn require_words(&mut self, words: &[Word]) -> &mut Self {
        let mut required = self.world_mut().get_resource_or_insert_with(RequiredWords::default);
        for word in words {
            if !required.0.contains(word) {
                required.0.push(*word);
            }
        }
        self
    }
}

/// **The words no view and no site names**, from the full names `named` that the views draw: the ratchet's check
/// (`tests/every_word_is_drawn_somewhere.rs`). A plural word's forms (`<key>.one`, `<key>.other`) are words of their own and are
/// each named.
pub fn undrawn_words(words: &Words, required: &RequiredWords, named: &BTreeSet<String>) -> Vec<String> {
    let required: BTreeSet<&str> = required.0.iter().map(|word| word.name()).collect();
    words.names().filter(|name| !required.contains(name) && !named.contains(*name)).map(str::to_owned).collect()
}

// ── the systems ─────────────────────────────────────────────────────────────────────────────────

/// **Read a words file again when its revision moved**, and say what became of it: one [`ChromeVerdict`] per revision, a refusal
/// on the status line, and the last good words kept in use. A saved file that no longer holds a required word is refused.
pub fn sync_words(
    files: Res<ChromeFiles>,
    required: Res<RequiredWords>,
    mut words: ResMut<Words>,
    mut verdicts: ResMut<ChromeVerdicts>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let stale = words.stale(&files);
    if stale.is_empty() {
        return;
    }
    for path in stale {
        let revision = files.revision(&path);
        let read = files.text(&path).map_err(|reason| WordsRefusal { path: path.clone(), line: None, reason }).and_then(|text| read_file(&path, text));
        let outcome = match read {
            Ok(ReadFile { entries, words_line, lines }) => {
                let sha = files.bytes(&path).map(chrome_files::sha256_hex).unwrap_or_default();
                let before = words.files.get(&path).cloned();
                let mut candidate = words.files.clone();
                candidate.insert(path.clone(), LoadedFile { sha, words_line, entries, lines });
                let area = path.strip_prefix(WORDS_DIR).and_then(|rest| rest.strip_prefix('/')).and_then(|rest| rest.strip_suffix(".yaml"));
                let missing = required.0.iter().filter(|word| word.area() == area).find_map(|word| check_required(&candidate, *word).err());
                match missing {
                    Some(refusal) => Err(refusal),
                    None => {
                        let unchanged = before.is_some_and(|before| before.entries == candidate[&path].entries);
                        words.files = candidate;
                        if !unchanged {
                            words.reindex();
                        }
                        Ok(if unchanged { ChromeOutcome::Unchanged } else { ChromeOutcome::Applied })
                    }
                }
            }
            Err(refusal) => Err(refusal),
        };
        words.decided.insert(path.clone(), revision);
        let live_sha = words.files.get(&path).map(|file| file.sha.clone()).unwrap_or_default();
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(refusal) => {
                if let Some(state) = state.as_deref_mut() {
                    state.status.problem(refusal.sentence());
                }
                ChromeOutcome::Refused { reason: refusal.reason, line: refusal.line, waiting_on: None }
            }
        };
        verdicts.record(&path, ChromeVerdict::new(revision, outcome, live_sha));
    }
}

/// **Keep every [`WordText`]'s `Text` equal to its word**: drawn when the marker is added or changed, and again for all of them
/// when a words file changed.
pub fn draw_word_texts(words: Res<Words>, mut nodes: Query<(Ref<WordText>, &mut Text)>) {
    let moved = words.is_changed();
    for (word_text, mut text) in &mut nodes {
        if !(moved || word_text.is_changed()) {
            continue;
        }
        let drawn = words.draw(&word_text);
        if text.0 != drawn {
            text.0 = drawn;
        }
    }
}

/// **The words, read from the chrome files and kept equal to them.** Added by every module that draws a word (once: the plugin is
/// not added twice).
pub struct WordsPlugin;

impl Plugin for WordsPlugin {
    fn build(&self, app: &mut App) {
        chrome_files::ensure(app);
        // **The words are in the world before the first schedule runs**, so a `PreStartup` system that names one (the dock panels' tab titles,
        // `ui::register_the_shell_panels`) reads its text and not its name: a stepped editor is never `finish`ed without a device, and
        // would otherwise hold no word until `sync_words` ran. This load checks no required word: `finish` does (and refuses the build), and
        // `sync_words` does for a saved file.
        let loaded = Words::load(app.world().resource::<ChromeFiles>(), &[]);
        // **Every reader records one verdict per revision** (C2), the first included: the files the editor starts with were read, and
        // `editor/state` lists them beside the ones a later save decides.
        let first: Vec<(String, u64, String)> = {
            let files = app.world().resource::<ChromeFiles>();
            files.paths_under(WORDS_DIR).filter(|_| loaded.is_ok()).map(|path| (path.to_owned(), files.revision(path), files.bytes(path).map(chrome_files::sha256_hex).unwrap_or_default())).collect()
        };
        {
            let mut verdicts = app.world_mut().resource_mut::<ChromeVerdicts>();
            for (path, revision, sha) in first {
                verdicts.record(&path, ChromeVerdict::new(revision, ChromeOutcome::Applied, sha));
            }
        }
        app.init_resource::<RequiredWords>().insert_resource(loaded.unwrap_or_default()).add_systems(
            Update,
            // A revision [`chrome_files::ChromeFollowPlugin`] writes this frame is read at the next: the follower reads the disk
            // on a 100 ms sweep, so a frame is not the delay.
            (sync_words, draw_word_texts).chain(),
        );
    }

    /// **The compiled words, with every required word in them, or no editor**: a build whose words do not hold what its code
    /// draws is a build that cannot be made, as a compiled style sheet that does not read is
    /// (`panic!("the compiled <path>: {e}")`), and `tests/every_compiled_chrome_file_reads_clean.rs` is the check that makes it so.
    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        let loaded = {
            let files = world.resource::<ChromeFiles>();
            let required = world.resource::<RequiredWords>();
            Words::load(files, &required.0)
        };
        match loaded {
            Ok(words) => {
                world.insert_resource(words);
            }
            Err(refusals) => {
                let said: Vec<String> = refusals.iter().map(WordsRefusal::sentence).collect();
                panic!("the compiled words are refused:\n{}", said.join("\n"));
            }
        }
    }
}

/// **Add [`WordsPlugin`] once**, from a module that draws a word.
pub fn ensure(app: &mut App) {
    if !app.is_plugin_added::<WordsPlugin>() {
        app.add_plugins(WordsPlugin);
    }
}
