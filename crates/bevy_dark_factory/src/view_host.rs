//! **The editor's view host: a panel is a YAML tree** (`docs/design/hot-chrome.md` C4, HC-09, #776).
//!
//! A view is `src/views/<view>.yaml`: `version: 1` and `root: <ViewNode>`, and the view's id is the file's stem. `bevy_gooey`
//! (`views` feature) spawns it as ordinary gooey widgets under a [`bevy_gooey::ViewRoot`]; this module is the host that fills
//! what gooey asks of one:
//!
//! - **[`bevy_gooey::ViewDefs`]** from the chrome files, read with `blueprint_model::yaml::from_str` (a refusal names its line)
//!   and checked with [`bevy_gooey::check`] and then with the editor's own rules (below). In development mode a changed file is
//!   read again and the definition replaced, which makes gooey respawn every root of it, carrying what a person entered (scroll,
//!   typed text, focus). A refused file leaves the last good definition in use and records a refused
//!   [`ChromeVerdict`].
//! - **[`bevy_gooey::ViewWords`]** from [`Words`], so a `!Word` and a `!Format` draw the words files' text and a saved words file
//!   redraws them.
//! - **[`bevy_gooey::ViewRegistry`]**: gooey's catalogue, the furniture of `chrome.rs` as `chrome_<fn>`
//!   ([`crate::view_widgets`]), and the marks, sources and verbs each module registers in its own plugin (`ViewHostAppExt`,
//!   `bevy_gooey::ViewApp`).
//!
//! # The editor's checks (C4)
//!
//! - **(a) No literal text.** A node's `text` is a `!Word`, `!Bind`, `!Format` or `!Glyph`, and a glyph is at most
//!   [`GLYPH_MAX_CHARS`] characters with no letter in it. A prop that carries words (`options`, `name`, `value`) holds no string:
//!   an interface's wording is a words file's.
//! - **(b) Classes are scoped.** Every class is `chrome-*` or `<area>-*`, where the area is the file stem with `_` written `-`.
//! - **(c) Names are scoped.** A source is `<area>_*` or `common_*`; a verb is `<area>_*`, `common_*` or `command_<id>` (a
//!   command's id with its dots written `_`, because `bevy_gooey` registers a verb under one identifier, not a dotted one).
//!
//! A node's `path` (`root.children[2]`) maps to its line through `blueprint_model::yaml::lines`, so a refusal names the line.
//!
//! **No default is drawn for a refused view.** One path: the compiled views must all read at start or there is no editor
//! (`panic!`, as the compiled words and style sheets do, and `tests/every_compiled_chrome_file_reads_clean.rs` is the check that
//! makes it so); a saved file that does not read keeps the last good one.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::prelude::*;
use bevy_gooey::{ClassBy, ViewDef, ViewDefs, ViewNode, ViewProblem, ViewRegistry, ViewText, ViewWords};

use crate::chrome_files::{self, ChromeFiles, ChromeOutcome, ChromeVerdict, ChromeVerdicts, refusal_sentence};
use crate::words::Words;

/// **The folder of the view files**, relative to `crates/bevy_dark_factory/`: one of [`chrome_files::CHROME_DIRS`].
pub const VIEWS_DIR: &str = "src/views";

/// **The longest a glyph is**, in characters: an arrow, a bullet, a chevron pair. A glyph with a letter in it is a word.
pub const GLYPH_MAX_CHARS: usize = 2;

/// The prefix of a class every view may use: the chrome's shared vocabulary.
pub const CHROME_CLASS_PREFIX: &str = "chrome-";

/// The area whose sources and verbs any view may name.
pub const COMMON_AREA: &str = "common";

/// The prefix of the verb that runs a command as pressing its chord runs it: `command_<id>` with the id's dots written `_`.
pub const COMMAND_VERB_PREFIX: &str = "command_";

/// **The props that carry words.** A string in one of them is a literal text, which a view does not hold.
pub const TEXT_PROPS: [&str; 3] = ["options", "name", "value"];

/// **The feature tags this build has**, for a view's `requires`: the host does not read, check or spawn a view that needs a tag the build
/// lacks (`docs/design/hot-chrome.md` C3, HC-31, #798). A tag is the name of a Cargo feature of this crate, so a family-only panel
/// (`environment.yaml`, `audio_panel.yaml`, `family_panel.yaml`) is a view of the builds that have its crate and nothing at all of the
/// others, and never a refusal of a source or a verb that build does not register. A tag that names no feature of this crate is off:
/// an unknown tag is a view nobody can draw, not one that is drawn anywhere.
fn tag_is_on(tag: &str) -> bool {
    /// Each tag with whether this build has the feature it names.
    const TAGS: [(&str, bool); 12] = [
        ("debugger", cfg!(feature = "debugger")),
        ("bevy_carnage", cfg!(feature = "bevy_carnage")),
        ("bevy_elements", cfg!(feature = "bevy_elements")),
        ("bevy_flora", cfg!(feature = "bevy_flora")),
        ("bevy_light_grid", cfg!(feature = "bevy_light_grid")),
        ("bevy_lights", cfg!(feature = "bevy_lights")),
        ("bevy_orca", cfg!(feature = "bevy_orca")),
        ("bevy_siren", cfg!(feature = "bevy_siren")),
        ("bevy_society", cfg!(feature = "bevy_society")),
        ("bevy_speech_bubbles", cfg!(feature = "bevy_speech_bubbles")),
        ("bevy_stigmergy", cfg!(feature = "bevy_stigmergy")),
        ("isomesh", cfg!(feature = "isomesh")),
    ];
    TAGS.iter().any(|(name, on)| *name == tag && *on)
}

/// **A view file that did not read, or did not pass a check.**
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewRefusal {
    /// The view file: `src/views/<view>.yaml`.
    pub path: String,
    /// The line of the first problem, when the file says.
    pub line: Option<usize>,
    /// Every problem, each at its node's path, joined.
    pub reason: String,
    /// The word or source a later revision of another file may bring, when that is the whole of what is missing.
    pub waiting_on: Option<String>,
    /// Each problem on its own, at its node's path, with the names nearest to an unknown one: what a patch tool says by kind.
    pub problems: Vec<ViewProblem>,
}

impl ViewRefusal {
    /// `<path>:<line> refused: <reason>`, the sentence the status line says.
    pub fn sentence(&self) -> String {
        refusal_sentence(&self.path, self.line, &self.reason)
    }
}

/// **The view's id and area**: the file's stem, for `src/views/<view>.yaml`.
pub fn view_id(path: &str) -> Option<&str> {
    path.strip_prefix(VIEWS_DIR).and_then(|rest| rest.strip_prefix('/')).and_then(|rest| rest.strip_suffix(".yaml")).filter(|id| !id.is_empty() && !id.contains('/'))
}

/// **The area's class prefix**: its stem with `_` written `-`, and a `-`.
fn class_prefix(area: &str) -> String {
    format!("{}-", area.replace('_', "-"))
}

fn is_scoped_class(area: &str, class: &str) -> bool {
    class.starts_with(CHROME_CLASS_PREFIX) || class.starts_with(&class_prefix(area))
}

fn is_scoped_name(area: &str, name: &str, allow_command: bool) -> bool {
    name.starts_with(&format!("{area}_")) || name.starts_with(&format!("{COMMON_AREA}_")) || (allow_command && name.starts_with(COMMAND_VERB_PREFIX))
}

/// A path's root: the part before the first `.` or `[`.
fn root_of(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or(path)
}

/// Every binding a node holds (not its children's), with the field that holds it, for the source-scope check.
fn bindings_of(node: &ViewNode) -> Vec<(&'static str, &str)> {
    let mut out: Vec<(&'static str, &str)> = Vec::new();
    out.extend(node.mark_bind.values().map(|p| ("mark_bind", p.as_str())));
    out.extend(node.when.as_deref().map(|p| ("when", p)));
    out.extend(node.each.as_deref().map(|p| ("for", p)));
    out.extend(node.key.as_deref().map(|p| ("key", p)));
    out.extend(node.anchor.as_deref().map(|p| ("anchor", p)));
    out.extend(node.value.as_deref().map(|p| ("value", p)));
    out.extend(node.class_by.iter().map(|class_by: &ClassBy| ("class_by", class_by.path.as_str())));
    match &node.text {
        Some(ViewText::Bind(path)) => out.push(("text", path)),
        Some(ViewText::Format { args, .. }) => out.extend(args.values().map(|p| ("text", p.as_str()))),
        _ => {}
    }
    for action in [&node.on_press, &node.on_change].into_iter().flatten() {
        out.extend(action.bind.values().map(|p| ("bind", p.as_str())));
    }
    out
}

/// **The editor's own checks of a view** (C4 (a), (b), (c)), each problem at its node's path.
pub fn editor_problems(area: &str, def: &ViewDef) -> Vec<ViewProblem> {
    let mut problems = Vec::new();
    let mut stack: Vec<(String, &ViewNode)> = vec![("root".to_owned(), &def.root)];
    while let Some((path, node)) = stack.pop() {
        let mut problem = |at: String, message: String| problems.push(ViewProblem { path: at, message, ..default() });
        if let Some(ViewText::Glyph(glyph)) = &node.text
            && (glyph.chars().count() > GLYPH_MAX_CHARS || glyph.chars().any(char::is_alphabetic))
        {
            problem(
                format!("{path}.text"),
                format!("`{glyph}` is a literal text: write a !Word, !Bind or !Format (a glyph is at most {GLYPH_MAX_CHARS} characters and has no letter)"),
            );
        }
        for key in TEXT_PROPS {
            if let Some(value) = node.props.get(key) {
                let literal = match value {
                    serde_json::Value::String(_) => true,
                    serde_json::Value::Array(items) => items.iter().any(serde_json::Value::is_string),
                    _ => false,
                };
                if literal {
                    problem(format!("{path}.props.{key}"), format!("`{key}` holds a literal text: an interface's words are a words file's, bound with !Word or !Bind"));
                }
            }
        }
        let classes = node.class.iter().flat_map(|c| c.split_whitespace()).chain(node.class_by.iter().flat_map(|class_by| class_by.cases.values().flat_map(|c| c.split_whitespace())));
        for class in classes {
            if !is_scoped_class(area, class) {
                problem(format!("{path}.class"), format!("class `{class}` is not `{CHROME_CLASS_PREFIX}*` or `{}*`", class_prefix(area)));
            }
        }
        for (field, binding) in bindings_of(node) {
            let root = root_of(binding);
            if root != bevy_gooey::view::ITEM_ROOT && !is_scoped_name(area, root, false) {
                problem(format!("{path}.{field}"), format!("source `{root}` is not `{area}_*` or `{COMMON_AREA}_*`"));
            }
        }
        for (field, action) in [("on_press", &node.on_press), ("on_change", &node.on_change)] {
            if let Some(action) = action
                && !is_scoped_name(area, &action.verb, true)
            {
                problem(format!("{path}.{field}.verb"), format!("verb `{}` is not `{area}_*`, `{COMMON_AREA}_*` or `{COMMAND_VERB_PREFIX}<id>`", action.verb));
            }
        }
        for (at, child) in node.children.iter().enumerate().rev() {
            stack.push((format!("{path}.children[{at}]"), child));
        }
    }
    problems.sort_by(|a, b| a.path.cmp(&b.path));
    problems
}

/// **Write each `!Word` and `!Format` of `node` as the full name its words file holds**: `!Word k` is the view's own area
/// (`<area>.k`) when that word exists, and otherwise `k` as written (a dotted `<area>.k` of another area, or a word that is
/// missing, which [`bevy_gooey::check`] names).
fn resolve_words(area: &str, words: &ViewWords, node: &mut ViewNode) {
    let full = |key: &str| {
        let own = format!("{area}.{key}");
        let plural = format!("{own}.one");
        if words.0.contains_key(&own) || words.0.contains_key(&plural) { own } else { key.to_owned() }
    };
    match &mut node.text {
        Some(ViewText::Word(key)) => *key = full(key),
        Some(ViewText::Format { word, .. }) => *word = full(word),
        _ => {}
    }
    for child in &mut node.children {
        resolve_words(area, words, child);
    }
}

/// **Read one view file and check it**, or say why it is refused. `Ok(None)` is a view whose `requires` tag this build lacks: it
/// is not checked and not spawned.
pub fn read_view(path: &str, text: &str, registry: &ViewRegistry, words: &ViewWords) -> Result<Option<ViewDef>, ViewRefusal> {
    let refuse = |line: Option<usize>, reason: String, waiting_on: Option<String>| ViewRefusal { path: path.to_owned(), line, reason, waiting_on, problems: Vec::new() };
    let Some(area) = view_id(path) else {
        return Err(refuse(None, format!("a view file is `{VIEWS_DIR}/<view>.yaml`"), None));
    };
    let mut def: ViewDef = blueprint_model::yaml::from_str(text, path).map_err(|problem| {
        let reason = problem.line();
        refuse(chrome_files::line_of_reason(&reason), reason, None)
    })?;
    if def.requires.iter().any(|tag| !tag_is_on(tag)) {
        return Ok(None);
    }
    resolve_words(area, words, &mut def.root);
    let mut problems = editor_problems(area, &def);
    problems.extend(bevy_gooey::check(&def, registry, words));
    if problems.is_empty() {
        return Ok(Some(def));
    }
    let lines = blueprint_model::yaml::lines(text);
    // A problem at `root.children[1].props.gap` is on the line of the deepest ancestor path the file has.
    let line_of = |at: &str| {
        let mut at = at;
        loop {
            if let Some(line) = lines.get(at) {
                return Some(*line);
            }
            at = at.rsplit_once(['.', '['])?.0;
        }
    };
    let waiting_on = problems
        .iter()
        .map(|p| p.message.strip_prefix("no word `").or_else(|| p.message.strip_prefix("no source `")).and_then(|rest| rest.split('`').next()))
        .collect::<Option<Vec<_>>>()
        .and_then(|names| names.first().map(|name| (*name).to_owned()));
    let reason = problems
        .iter()
        .map(|p| if p.nearest.is_empty() { format!("{}: {}", p.path, p.message) } else { format!("{}: {} (nearest: {})", p.path, p.message, p.nearest.join(", ")) })
        .collect::<Vec<_>>()
        .join("; ");
    let mut refusal = refuse(problems.first().and_then(|p| line_of(&p.path)), reason, waiting_on);
    refusal.problems = problems;
    Err(refusal)
}

/// **What the host has decided about each view file**: the revision a verdict was made on, the SHA-256 of the file in use, and the
/// line each node of that file stands on.
///
/// **The lines are those of the text in use**, never of a newer text that was refused (`docs/design/hot-chrome.md` C7): a tool that
/// names `file:line` for a node names a line of the file the node was drawn from.
#[derive(Resource, Default, Debug)]
pub struct ViewHost {
    decided: BTreeMap<String, u64>,
    live: BTreeMap<String, String>,
    /// For each view file in use: a node's path (`root.children[2]`) to its line, from 1.
    lines: BTreeMap<String, BTreeMap<String, usize>>,
    /// The views a missing word or source refused, re-read when the words or sources move.
    waiting: BTreeSet<String>,
    words_revision: u64,
}

impl ViewHost {
    /// **The line of the node at `node_path`** (`root.children[2]`) in the view file `file` as it is in use, from 1.
    pub fn line_of(&self, file: &str, node_path: &str) -> Option<usize> {
        self.lines.get(file)?.get(node_path).copied()
    }

    /// **The SHA-256 of the view file in use**, or `None` for a file no view was read from.
    pub fn live_sha(&self, file: &str) -> Option<&str> {
        self.live.get(file).map(String::as_str)
    }
}

/// **`ViewWords` from `Words`**: every word by its full name.
pub(crate) fn view_words_of(words: &Words) -> HashMap<String, String> {
    words.names().filter_map(|name| words.get(name).map(|text| (name.to_owned(), text.to_owned()))).collect()
}

/// **Read every view file again whose revision moved** (and every view a missing word refused, when a words file moved), and say
/// what became of it: one [`ChromeVerdict`] per revision, a refusal on the status line, and the last good definition kept.
///
/// **A refused view is discarded and the running one is untouched** (10.1016/j.future.2020.04.010: "if the validation is unsuccessful the new environment is discarded without affecting the original environment"), and a view
/// whose root widget differs is unmounted and mounted again rather than patched (10.4230/lipics.ecoop.2020.12: a different component type unmounts and mounts, the same type updates its properties), which is what gooey's respawn does when
/// a definition here changes.
#[allow(clippy::too_many_arguments)]
pub fn sync_views(
    files: Res<ChromeFiles>,
    words: Res<Words>,
    registry: Res<ViewRegistry>,
    mut view_words: ResMut<ViewWords>,
    mut defs: ResMut<ViewDefs>,
    mut host: ResMut<ViewHost>,
    mut verdicts: ResMut<ChromeVerdicts>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
) {
    let words_moved = host.words_revision != words.revision();
    if words_moved {
        host.words_revision = words.revision();
        let next = view_words_of(&words);
        if view_words.0 != next {
            view_words.0 = next;
        }
    }
    let mut stale: BTreeSet<String> = files.paths_under(VIEWS_DIR).filter(|path| host.decided.get(*path) != Some(&files.revision(path))).map(str::to_owned).collect();
    if words_moved {
        stale.extend(host.waiting.iter().cloned());
    }
    for path in stale {
        let revision = files.revision(&path);
        let Some(view) = view_id(&path).map(str::to_owned) else { continue };
        let read = files
            .text(&path)
            .map_err(|reason| ViewRefusal { path: path.clone(), line: None, reason, waiting_on: None, problems: Vec::new() })
            .and_then(|text| read_view(&path, text, &registry, &view_words));
        let outcome = match read {
            Ok(Some(def)) => {
                let unchanged = defs.0.get(&view) == Some(&def);
                if !unchanged {
                    defs.0.insert(view.clone(), def);
                }
                host.live.insert(path.clone(), files.bytes(&path).map(chrome_files::sha256_hex).unwrap_or_default());
                host.lines.insert(path.clone(), files.text(&path).map(blueprint_model::yaml::lines).unwrap_or_default());
                host.waiting.remove(&path);
                if unchanged { ChromeOutcome::Unchanged } else { ChromeOutcome::Applied }
            }
            Ok(None) => {
                host.waiting.remove(&path);
                ChromeOutcome::Unchanged
            }
            Err(refusal) => {
                if let Some(state) = state.as_deref_mut() {
                    state.status.problem(refusal.sentence());
                }
                if refusal.waiting_on.is_some() {
                    host.waiting.insert(path.clone());
                } else {
                    host.waiting.remove(&path);
                }
                ChromeOutcome::Refused { reason: refusal.reason, line: refusal.line, waiting_on: refusal.waiting_on }
            }
        };
        host.decided.insert(path.clone(), revision);
        let live_sha = host.live.get(&path).cloned().unwrap_or_default();
        verdicts.record(&path, ChromeVerdict::new(revision, outcome, live_sha));
    }
}

/// **Register a mark, a widget or a source in the registry from the plugin of the module that owns it.**
pub trait ViewHostAppExt {
    /// A unit mark: a component with no data, put on a node by naming it in `mark`.
    fn view_mark<C: Component + Default>(&mut self, name: &str) -> &mut Self;
    /// A data mark: a component read from the value the node's `mark_bind` path reads (`MapCard("m")` from the string `"m"`).
    fn view_data_mark<C: Component + serde::de::DeserializeOwned>(&mut self, name: &str) -> &mut Self;
}

impl ViewHostAppExt for App {
    fn view_mark<C: Component + Default>(&mut self, name: &str) -> &mut Self {
        self.world_mut().get_resource_or_insert_with(ViewRegistry::gooey).mark::<C>(name);
        self
    }

    fn view_data_mark<C: Component + serde::de::DeserializeOwned>(&mut self, name: &str) -> &mut Self {
        self.world_mut().get_resource_or_insert_with(ViewRegistry::gooey).data_mark::<C>(name);
        self
    }
}

/// **The views, read from the chrome files and kept equal to them.** Added by [`crate::ui::EditorUiPlugin`].
pub struct ViewHostPlugin;

impl Plugin for ViewHostPlugin {
    fn build(&self, app: &mut App) {
        chrome_files::ensure(app);
        crate::words::ensure(app);
        app.add_plugins(bevy_gooey::GooeyViewPlugin);
        app.init_resource::<ViewHost>();
        crate::view_widgets::register(app);
        // Before gooey binds the views: a definition or a word this frame changes is the one the respawn and the patch read.
        app.add_systems(Update, sync_views.before(bevy_gooey::ViewSet::Bind));
    }

    /// **The compiled views, every one read and checked, or no editor**: all the modules have registered their sources, verbs
    /// and marks by now.
    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        let words = world.resource::<Words>();
        let view_words = ViewWords(view_words_of(words));
        let revision = words.revision();
        let registry = world.resource::<ViewRegistry>().clone();
        let mut defs = ViewDefs::default();
        let mut host = ViewHost { words_revision: revision, ..default() };
        let mut refusals = Vec::new();
        {
            let files = world.resource::<ChromeFiles>();
            for path in files.paths_under(VIEWS_DIR) {
                let Some(view) = view_id(path).map(str::to_owned) else { continue };
                host.decided.insert(path.to_owned(), files.revision(path));
                let read = files
                    .text(path)
                    .map_err(|reason| ViewRefusal { path: path.to_owned(), line: None, reason, waiting_on: None, problems: Vec::new() })
                    .and_then(|text| read_view(path, text, &registry, &view_words));
                match read {
                    Ok(Some(def)) => {
                        defs.0.insert(view, def);
                        host.live.insert(path.to_owned(), files.bytes(path).map(chrome_files::sha256_hex).unwrap_or_default());
                        host.lines.insert(path.to_owned(), files.text(path).map(blueprint_model::yaml::lines).unwrap_or_default());
                    }
                    Ok(None) => {}
                    Err(refusal) => refusals.push(refusal.sentence()),
                }
            }
        }
        if !refusals.is_empty() {
            panic!("the compiled views are refused:\n{}", refusals.join("\n"));
        }
        // **The views the editor started with were read and accepted** (a refusal is a build that cannot be made): their verdicts are the
        // first of each file's ring, as the words' are, so `editor/state` lists every view beside the ones a later save decides.
        let first: Vec<(String, u64, String)> = host
            .live
            .iter()
            .map(|(path, sha)| (path.clone(), host.decided.get(path).copied().unwrap_or_default(), sha.clone()))
            .collect();
        {
            let mut verdicts = world.resource_mut::<ChromeVerdicts>();
            for (path, revision, sha) in first {
                verdicts.record(&path, ChromeVerdict::new(revision, ChromeOutcome::Applied, sha));
            }
        }
        world.insert_resource(view_words);
        world.insert_resource(defs);
        world.insert_resource(host);
    }
}

/// **Add [`ViewHostPlugin`] once.**
pub fn ensure(app: &mut App) {
    if !app.is_plugin_added::<ViewHostPlugin>() {
        app.add_plugins(ViewHostPlugin);
    }
}
