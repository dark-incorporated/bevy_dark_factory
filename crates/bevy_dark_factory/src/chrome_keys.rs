//! **The key census is a chrome file** (`docs/design/hot-chrome.md` C2, HC-18, #785).
//!
//! Which key does what, in which context and in which stance, was a table of Rust constants: `keys::BINDINGS`, 141 rows built
//! with `const fn` constructors, and `chords::CHORDS`' defaults beside it. It is now **`src/defaults/keys.yaml`**: `version: 1`,
//! `bindings:` (one row per [`Action`], named by its command id) and `chords:` (the default of each fixed chord, named by its id).
//! The file is compiled into the binary like every chrome file and read through [`ChromeFiles`], so in development mode an edit
//! to a key in the checkout reaches the running editor.
//!
//! # One table, read two ways, and a swap
//!
//! A caller with no world (`keys::binding`, `keys::in_context`, `commands::keymap`, a chord's `default`) reads [`live`], a
//! process-wide census. It starts as the **compiled** one, parsed once: the precedent of `style.rs`' `COMPILED` and
//! [`crate::chrome_defaults::compiled`]. [`read_the_keys`] keeps it equal to whatever [`ChromeFiles`] holds: the compiled bytes in a
//! release, which never change, and the checkout's in development mode. **A swap is the whole file or nothing**: a file whose
//! rows, chords or collisions are refused leaves the last good census in use, with a verdict naming the line.
//!
//! The replaced census is leaked, so `keys::binding` can keep returning `&'static Binding` to the many readers that hold one
//! across a frame. A development session that saves `keys.yaml` a hundred times holds about a megabyte of old rows; a release
//! never swaps.
//!
//! # What a file may not say
//!
//! Each of these is refused, never guessed (Mozilla's JAR manifest names a missing chrome file instead of drawing a default,
//! `214eb9f9351283f6417ea14d9134938f`):
//!
//! - a row for an id that is no command, or two rows for one command, or a command with no row;
//! - a key, context, stance or home the build does not know;
//! - a row that asks for `only` and `unless` of the stance at once;
//! - two commands that would fire on one chord in one live state ([`crate::commands::conflicts_of`]);
//! - a chord for an id that is no fixed chord, two for one id, one missing, or two fixed chords on one key.

use std::collections::HashSet;
use std::fmt::Debug;
use std::sync::{LazyLock, Mutex, PoisonError, RwLock};

use bevy::prelude::*;
use bevy_gooey::Shortcut;
use serde::Deserialize;

use crate::chords::{self, ChordSpec};
use crate::chrome_defaults::DefaultsRefusal;
use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts};
use crate::commands;
use crate::keys::{Action, Binding, ControlId, Context, Home, Stance, Stances};

/// **The key census, as a chrome path.**
pub const KEYS_FILE: &str = "src/defaults/keys.yaml";

/// **The version of the keys file this build reads.**
pub const KEYS_VERSION: u32 = 1;

/// The name a row gives [`Home::Legend`]; any other name is a [`ControlId`]'s.
pub const HOME_LEGEND: &str = "Legend";

// ── the file ─────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeysFile {
    version: u32,
    bindings: Vec<RowSpec>,
    chords: Vec<ChordSpec>,
}

/// One row as the file writes it. Every field of a [`Binding`] is stated or has the answer it had before the file existed:
/// Shift is not part of the row, Alt is not asked for, any stance will do, and it is not a list walk or the journal's.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowSpec {
    /// The command id (`edit.undo`): the id `commands::id_of` names.
    action: String,
    /// The key, by its `KeyCode` name (`KeyZ`, `Digit1`, `ArrowUp`).
    key: KeyCode,
    #[serde(default)]
    needs_mod: bool,
    /// `true` or `false` when Shift is part of the row; absent when it is not.
    #[serde(default)]
    needs_shift: Option<bool>,
    #[serde(default)]
    needs_alt: bool,
    /// The one stance the row fires in (`Stances::Only`).
    #[serde(default)]
    only: Option<String>,
    /// The one stance the row does not fire in (`Stances::AnyBut`).
    #[serde(default)]
    unless: Option<String>,
    context: String,
    /// How the bare key reads in the panel.
    chord: String,
    /// What it does, in the fewest words that stay true.
    does: String,
    /// Where the verb's badge is drawn: [`HOME_LEGEND`], or a [`ControlId`]'s name.
    home: String,
    #[serde(default)]
    while_filtering: bool,
    #[serde(default)]
    while_journal: bool,
    /// What the row is on a mac, when it is not the same there: the removal key is `Backspace` on a mac's keyboard, which has
    /// no `Delete` that removes (`keys::REMOVE_KEY`).
    #[serde(default)]
    on_macos: Option<MacosSpec>,
}

/// The key and the way it reads, for a row whose key is not the same on a mac.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MacosSpec {
    key: KeyCode,
    chord: String,
}

// ── the census ───────────────────────────────────────────────────────────────────────────────────

/// **Every binding, once per action, in the order the file lists them**, and the row each action has.
#[derive(Debug)]
pub struct Census {
    rows: Vec<Binding>,
    /// The row of each action, by the action's place in [`Action::ALL`] (its discriminant).
    by_action: Vec<usize>,
}

impl Census {
    /// Every row, in file order: the order a list is shown in, never sorted.
    pub fn rows(&self) -> &[Binding] {
        &self.rows
    }

    /// The row of `action`. Every action has exactly one: the file is refused otherwise.
    pub fn of(&self, action: Action) -> &Binding {
        &self.rows[self.by_action[action as usize]]
    }
}

/// **What one reading of `keys.yaml` makes**: the census and the fixed chords' defaults, in [`chords::CHORDS`]' order.
#[derive(Debug)]
pub struct Keys {
    pub census: Census,
    pub chords: Vec<Shortcut>,
}

/// **`text` for the one `&'static str` per distinct string**: a [`Binding`] holds its chord and its description as
/// `&'static str`, and a census read again must not leak a string it already holds.
fn intern(text: &str) -> &'static str {
    static HELD: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = held.get(text) {
        return found;
    }
    let leaked: &'static str = Box::leak(text.to_owned().into_boxed_str());
    held.insert(leaked);
    leaked
}

/// The variant of `all` whose name is `name`.
fn named<T: Copy + Debug>(all: &[T], name: &str) -> Option<T> {
    all.iter().copied().find(|variant| format!("{variant:?}") == name)
}

/// The names of `all`, for a refusal that says what a name may be.
fn names<T: Debug>(all: &[T]) -> String {
    all.iter().map(|variant| format!("{variant:?}")).collect::<Vec<_>>().join(", ")
}

/// **Read `text` as the key census**: every row and chord stated, every name known, no collision.
pub fn read(file: &str, text: &str) -> Result<Keys, DefaultsRefusal> {
    let parsed: KeysFile = blueprint_model::yaml::from_str(text, file).map_err(|p| refusal(p.line(), None))?;
    let lines = blueprint_model::yaml::lines(text);
    let line_of = |path: String| lines.get(&path).copied();
    if parsed.version != KEYS_VERSION {
        return Err(refusal(format!("version {} is not the {KEYS_VERSION} this build reads", parsed.version), line_of("version".to_owned())));
    }

    let mut rows: Vec<Binding> = Vec::with_capacity(parsed.bindings.len());
    let mut by_action: Vec<Option<usize>> = vec![None; Action::ALL.len()];
    for (at, spec) in parsed.bindings.iter().enumerate() {
        let here = |field: &str| line_of(format!("bindings[{at}].{field}")).or_else(|| line_of(format!("bindings[{at}]")));
        let Some(action) = Action::ALL.into_iter().find(|action| commands::id_of(*action) == spec.action) else {
            return Err(refusal(format!("`{}` is not a command id", spec.action), here("action")));
        };
        if let Some(first) = by_action[action as usize] {
            return Err(refusal(format!("`{}` has a row at bindings[{first}] and another at bindings[{at}]", spec.action), here("action")));
        }
        let Some(context) = named(&Context::ALL, &spec.context) else {
            return Err(refusal(format!("`{}` is not a context: it is one of {}", spec.context, names(&Context::ALL)), here("context")));
        };
        let stance = |field: &str, name: &str| {
            named(&Stance::ALL, name).ok_or_else(|| refusal(format!("`{name}` is not a stance: it is one of {}", names(&Stance::ALL)), here(field)))
        };
        let needs_stance = match (&spec.only, &spec.unless) {
            (None, None) => Stances::Any,
            (Some(only), None) => Stances::Only(stance("only", only)?),
            (None, Some(unless)) => Stances::AnyBut(stance("unless", unless)?),
            (Some(_), Some(_)) => {
                return Err(refusal(format!("`{}` asks for `only` and `unless` of the stance: it is one or the other", spec.action), here("only")));
            }
        };
        let home = if spec.home == HOME_LEGEND {
            Home::Legend
        } else if let Some(control) = named(&ControlId::ALL, &spec.home) {
            Home::Control(control)
        } else {
            return Err(refusal(
                format!("`{}` is not a home: it is `{HOME_LEGEND}` or one of {}", spec.home, names(&ControlId::ALL)),
                here("home"),
            ));
        };
        let (key, chord) = match &spec.on_macos {
            Some(mac) if cfg!(target_os = "macos") => (mac.key, mac.chord.as_str()),
            _ => (spec.key, spec.chord.as_str()),
        };
        by_action[action as usize] = Some(rows.len());
        rows.push(Binding {
            action,
            key,
            needs_mod: spec.needs_mod,
            needs_shift: spec.needs_shift,
            needs_alt: spec.needs_alt,
            needs_stance,
            context,
            chord: intern(chord),
            does: intern(&spec.does),
            home,
            while_filtering: spec.while_filtering,
            while_journal: spec.while_journal,
        });
    }
    let missing: Vec<&str> = Action::ALL.into_iter().filter(|action| by_action[*action as usize].is_none()).map(commands::id_of).collect();
    if !missing.is_empty() {
        return Err(refusal(format!("no row for {}: every command has exactly one", missing.join(", ")), line_of("bindings".to_owned())));
    }
    let by_action = by_action.into_iter().flatten().collect();
    let census = Census { rows, by_action };

    if let Some(clash) = commands::conflicts_of(census.rows()).first() {
        return Err(refusal(
            format!("`{}` and `{}` would both fire on one chord on the {:?} tab while {:?}", clash.first, clash.second, clash.tab, clash.stance),
            line_of("bindings".to_owned()),
        ));
    }

    let chord_lines = |at: usize| line_of(format!("chords[{at}]"));
    let defaults = chords::resolve(&parsed.chords, chord_lines).map_err(|(reason, line)| refusal(reason, line))?;
    Ok(Keys { census, chords: defaults })
}

fn refusal(reason: String, line: Option<usize>) -> DefaultsRefusal {
    DefaultsRefusal { line: line.or_else(|| chrome_files::line_of_reason(&reason)), reason }
}

// ── the compiled census and the live one ────────────────────────────────────────────────────────

/// The compiled keys, read once: their text is in the binary, so a failure is a build that shipped a broken file, which
/// `tests/every_compiled_chrome_file_reads_clean.rs` and `the_key_census_is_read_from_its_chrome_file.rs` catch.
static COMPILED: LazyLock<Compiled> = LazyLock::new(|| {
    let keys = read(KEYS_FILE, chrome_files::compiled_text(KEYS_FILE)).unwrap_or_else(|r| panic!("the compiled {}", r.sentence(KEYS_FILE)));
    Compiled { census: Box::leak(Box::new(keys.census)), chords: keys.chords }
});

struct Compiled {
    census: &'static Census,
    chords: Vec<Shortcut>,
}

/// **The census as this binary carries it**: what a caller with no world reads before anything is swapped.
pub fn compiled() -> &'static Census {
    COMPILED.census
}

/// **The fixed chords' defaults as this binary carries them**, in [`chords::CHORDS`]' order.
pub fn compiled_chords() -> &'static [Shortcut] {
    &COMPILED.chords
}

/// The census and the chords in use now: the compiled ones, until [`read_the_keys`] swaps in a file's.
static LIVE: LazyLock<RwLock<(&'static Census, &'static [Shortcut])>> = LazyLock::new(|| RwLock::new((compiled(), compiled_chords())));

/// **The census in use now.**
pub fn live() -> &'static Census {
    LIVE.read().unwrap_or_else(PoisonError::into_inner).0
}

/// **The fixed chords' defaults in use now**, in [`chords::CHORDS`]' order.
pub fn live_chords() -> &'static [Shortcut] {
    LIVE.read().unwrap_or_else(PoisonError::into_inner).1
}

/// **Put `keys` in use**, leaking the census and the defaults it replaces (see the module docs).
fn swap_in(keys: Keys) {
    let census: &'static Census = Box::leak(Box::new(keys.census));
    let chords: &'static [Shortcut] = Box::leak(keys.chords.into_boxed_slice());
    *LIVE.write().unwrap_or_else(PoisonError::into_inner) = (census, chords);
}

// ── following the file ───────────────────────────────────────────────────────────────────────────

/// **Keep the live census the keys file's content**, and record one verdict per revision of it.
///
/// A file that does not read leaves the last good census in use and is said on the status line. Every build runs this: a release's
/// [`ChromeFiles`] holds the compiled bytes for good, so it finds nothing new.
pub fn read_the_keys(
    files: Res<ChromeFiles>,
    mut verdicts: ResMut<ChromeVerdicts>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    mut seen: Local<Option<(u64, String)>>,
) {
    let revision = files.revision(KEYS_FILE);
    let live_before = seen.as_ref().map_or_else(|| chrome_files::compiled(KEYS_FILE).map(chrome_files::sha256_hex).unwrap_or_default(), |(_, sha)| sha.clone());
    if seen.as_ref().is_some_and(|(held, _)| *held == revision) {
        return;
    }
    let sha = files.bytes(KEYS_FILE).map(chrome_files::sha256_hex).unwrap_or_default();
    let read = files.text(KEYS_FILE).map_err(|reason| refusal(reason, None)).and_then(|text| read(KEYS_FILE, text));
    let (outcome, live) = match read {
        Ok(keys) => {
            let unchanged = same_rows(live(), &keys.census) && live_chords() == keys.chords.as_slice();
            if !unchanged {
                swap_in(keys);
            }
            (if unchanged { ChromeOutcome::Unchanged } else { ChromeOutcome::Applied }, sha)
        }
        Err(refused) => {
            if let Some(state) = state.as_deref_mut() {
                state.status.problem(refused.sentence(KEYS_FILE));
            }
            (ChromeOutcome::Refused { reason: refused.reason, line: refused.line, waiting_on: None }, live_before)
        }
    };
    verdicts.record(KEYS_FILE, ChromeVerdict::new(revision, outcome, live.clone()));
    *seen = Some((revision, live));
}

/// Whether two censuses say the same thing in the same order: a comment or a reflow of the file changes nothing.
fn same_rows(a: &Census, b: &Census) -> bool {
    a.rows == b.rows
}
