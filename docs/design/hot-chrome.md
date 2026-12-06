# Hot chrome: the editor's development mode (the contract)

**Status:** the owner's request of 2026-12-04, tracked by #770. Every part of the Dark Factory's **own** interface becomes data that an agent (omp or Claude Code) changes through `dark_factory_mcp` while the editor runs, each change visible about a second after it is written, like DevTools editing a page's HTML and CSS. It is developer-only: a release build compiles the same files in and nothing can change them. This page is the contract the lanes of the series build against; a section a row names is the row's spec. The research behind it is [`2026-12-04-dark-factory-editor-development-mode.md`](https://github.com/dark-incorporated/.github/blob/main/docs/research/2026-12-04-dark-factory-editor-development-mode.md) in `dark-incorporated/.github`; its critic and lenses amended this page on 2026-12-04 (the sections below carry the amendments, marked **[R]**).

The series does not touch the Night Shift's `blueprint_*` operations, the notes loop and `agent.yaml`, `Cmd+Shift+D` project reports, the game-UI skin preview (`ui_skin.rs`, `family/bevy_gooey.yaml`), the game's design pages and `blueprint_style*` tools, `design_templates/`, `guide_template.md`, or `blueprint_model::reload::KINDS` for project files, apart from deleting the `editor_style` row (HC-05). No chrome file is a project file kind, and no `editor_*` tool is visible to a project agent.

Symbols and files are named here, never `file.rs:LINE`: lanes move code, and a line number on this page would go stale in the first merge.

## C1. Development mode

- `crates/bevy_dark_factory/Cargo.toml` `[features]`: `editor_dev = ["debugger"]`, not in `default`.
- **The one line** that mentions the feature is in `src/main.rs`: `if cfg!(feature = "editor_dev") { app.add_plugins(bevy_dark_factory::dev_mode::DevModePlugin); }`. It is `cfg!`, not a `#[cfg]` attribute **[R]**: no gate step builds `editor_dev` (`editor.sh`, the push gate, CI and the release script all omit it), so an attribute line is compiled by nothing and five rows edit `dev_mode.rs`; `cfg!` is type-checked by the default-feature check on every push, and a release carries `DevModePlugin` as ordinary library code that its `main` does not call. The ratchet counts `cfg!(feature = "editor_dev")` plus `#[cfg(feature = "editor_dev")]` over the crate and holds the sum at one. Everything else in development mode is ordinary library code. The single test binary therefore tests both modes: a test adds `DevModePlugin` to test development mode and leaves it out to test a release. Gate, CI and `predone.sh` keep `--features bevy_dark_factory/family_all` unchanged.
- `src/dev_mode.rs`: `pub struct DevModePlugin;` inserts `#[derive(Resource)] pub struct DevMode;` and adds one sub-plugin per concern. Each `add_plugins` line is preceded by a comment naming its row (`// HC-13`), so parallel lanes merge it cleanly:
  - `chrome_files::ChromeFollowPlugin` (HC-04)
  - `dev_tools::DevToolsPlugin` (HC-06)
  - `dev_brp::DevBrpPlugin` (HC-06; HC-10 and HC-11 add their commands in `src/dev_brp.rs`). This module and its `add_plugins` line are under `#[cfg(feature = "debugger")]`, as `ops_brp.rs` is, because `add_debug_command` comes from `bevy_debugger_bevy`. `debugger` is in `default`, so tests have it.
  - `report_inbox::ReportInboxPlugin` (HC-13)
  - `loop_clock::LoopClockPlugin` (HC-14)
  - `restore_view::RestoreViewPlugin` (HC-15)
- **Built with `--features bevy_dark_factory/editor_dev`** by:
  - `~/dark-incorporated/.omp/tools/editor.sh` `build()`, whose args become `(build -p bevy_dark_factory -p dark_factory_mcp --features bevy_dark_factory/editor_dev)`;
  - `bevy_dark_factory/.omp/commands/editor-dev.md` section 4;
  - the managed skill `bevy-dark-factory-editor-dev`.

  The release script is unchanged.
- **Without `DevMode`**: no checkout file is read for the chrome; no `editor/*` BRP command exists; the editor-dev chord, the style inspector, relaunch and the `editor_source` setting are absent. No flag, setting or environment variable turns development mode on.

## C2. Chrome files

- New build script `crates/bevy_dark_factory/build.rs`. It writes `$OUT_DIR/chrome_files.rs` containing `pub static COMPILED: &[(&str, &[u8])]`: one `include_bytes!` per file under `CHROME_DIRS` with extension `yaml`, `json`, `png`, `ttf` or `otf` (licence texts are skipped), sorted by path, and one `cargo:rerun-if-changed=<dir>` per directory.
- New module `src/chrome_files.rs`:
  - `pub const CHROME_DIRS: [&str; 6] = ["src/style", "src/views", "src/words", "src/defaults", "assets/ui", "assets/fonts"];` and `pub const CHROME_FILES: [&str; 1] = ["guides/first_map.json"];` **[R]**. Paths are relative to `crates/bevy_dark_factory/`. `guides` as a whole is not chrome: only `first_map.json` is compiled in (`tour.rs`); the other guide scripts are agent scripts read by `guided.rs` with no reader. A missing directory contributes nothing and is named once in the log (`OutsideFiles::follow_tree` needs an existing directory), and a directory created after start is followed from the next relaunch.
  - `#[derive(Resource)] pub struct ChromeFiles { source: ChromeSource, files: BTreeMap<String, ChromeFile> }`, where `ChromeFile { bytes: Cow<'static, [u8]>, revision: u64 }` and `pub enum ChromeSource { Compiled, Checkout(PathBuf) }`.
  - Methods: `text(&self, path: &str) -> Result<&str, String>`, `bytes(&self, path: &str) -> Option<&[u8]>`, `revision(&self, path: &str) -> u64`, `paths_under(&self, dir: &str) -> impl Iterator<Item = &str>`.
  - `#[derive(Message)] pub struct ChromeFileChanged { pub path: String, pub revision: u64, pub cause: ChromeCause }` with `pub enum ChromeCause { AgentPatch(u64), External }` **[R]**. The reader sets `External` unless `editor/patch` handed the bytes over (HC-11), so a person's own save is never counted as the agent's first write.
  - `#[derive(Resource)] pub struct ChromeVerdicts(BTreeMap<String, VecDeque<ChromeVerdict>>)`, a ring of at most 8 per path **[R]** (one slot per path loses a revision before `editor_patch` reads it), where `ChromeVerdict { revision: u64, outcome: ChromeOutcome, live_sha: String, at_ms: u64 }` and `pub enum ChromeOutcome { Applied, Unchanged, Refused { reason: String, line: Option<usize>, waiting_on: Option<String> } }`. Every reader records one verdict per revision. A refused file leaves its last good content in use. A view refused only because a word, source or timing is missing carries `waiting_on` and is re-checked whenever a later words or sheet revision lands.
  - `pub fn editor_source() -> Option<PathBuf>`, moved from `style.rs` with `detected_checkout`, `is_checkout`, `SOURCE` and `publish_source`.
- **`ChromeFollowPlugin` (development mode only)**:
  - Sets `ChromeSource::Checkout(root)` from `editor_source()`, reads every file under `CHROME_DIRS` from disk, and follows each directory with `OutsideFiles::follow_tree`.
  - On a change it replaces the bytes, bumps the revision and writes `ChromeFileChanged`.
  - A refusal is also noted on the status line as `<path>:<line> refused: <reason>`.
  - With no checkout it stays `Compiled` and notes once: `development mode found no source checkout; the chrome is the compiled copy`. **[R]** The checkout check of an `editor_source` setting lives here: `SettingsLayer` stays `deny_unknown_fields`, keeps `editor_source: Option<PathBuf>` parseable in every build, and `SettingsLayer::read` no longer refuses a path that has no checkout (it did so in every build, and a refusal drops a person's whole settings file at first start). Without `DevMode` the key is ignored; with it, a path with no checkout is the line above. Test: `editor_source: /gone/checkout` beside `theme: parchment` applies Parchment in both modes.
  - **The follower's sweep is `CHROME_SWEEP` = 100 ms** (`OutsideFiles::set_sweep`) **[R]**. The crate polls (`project_index.rs`: sweep, a 100 ms debounce, a 25 ms tick) and has no operating-system watcher, so a write is read within about 225 ms at most, and `editor/patch` publishes its own write with `project_index::note_written` so its verdict arrives in the next frame.
  - `blueprint_state.chrome` is `{source: "compiled" | "checkout", digest: <sha256 over path-sorted names and bytes>}` **[R]**, the proof that a release read nothing from disk; the checkout path is never put in a project agent's answer.
  - Two tests: `the_compiled_table_is_the_checkout.rs` (`COMPILED` equals the files on disk) and a layout test that the node tree a development build draws equals a release's for an unedited checkout **[R]**.
- **Compiled readers** follow the existing precedent in `style.rs` (the `COMPILED` `LazyLock`): a `LazyLock` that parses the compiled bytes and `panic!("the compiled <path>: {e}")` on failure. The new test `every_compiled_chrome_file_reads_clean` guarantees the compiled copies parse.
- Every chrome reader (style, words, views, defaults, icons, fonts, keys, tour) reads only `ChromeFiles`. Each `include_str!`/`include_bytes!` of a chrome file is deleted by the row that moves it: the icon sheet in `icons.rs`, the splash in `launcher.rs`, the fonts in `prose.rs` and `terminal_view.rs`, the tour script in `tour.rs`, the style sheets in `style.rs`. The `include_bytes!` uses in a `#[cfg(test)]` module of `ui.rs` and in the test harness (`harness.rs`) are test code and stay. The launcher's CHANGELOG, `new_project.rs`'s vocab and the design and guide templates stay as they are, because they are content or game-side.

## C3. Views in gooey

gooey gets a new module `src/view.rs` behind the feature `views = ["serde", "dep:serde_json"]` (adds an optional `serde_json = "1"`), a guide page `docs/guide/views.md`, and a row in the catalogue:

```rust
pub const VIEW_VERSION: u32 = 1;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(deny_unknown_fields)]
pub struct ViewDef { pub version: u32, pub root: ViewNode, #[serde(default, skip_serializing_if = "Vec::is_empty")] pub requires: Vec<String> } // `requires`: feature tags the HOST reads (the editor skips checking a view whose tag is off); gooey does nothing with them. [R]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)] #[serde(deny_unknown_fields)]
pub struct ViewNode {
    pub widget: String,                                        // a registered widget name
    #[serde(default)] pub id: Option<String>,                  // [a-z0-9_]+, unique in the view; carries state and names the node for tools
    #[serde(default)] pub class: Option<String>,               // StyleClass, space-separated
    #[serde(default)] pub mark: Vec<String>,                   // registered unit marks
    #[serde(default)] pub mark_bind: BTreeMap<String, String>, // data mark name -> path                  (HC-02)
    #[serde(default)] pub props: serde_json::Map<String, serde_json::Value>, // the widget's typed props
    #[serde(default)] pub text: Option<ViewText>,
    #[serde(default)] pub when: Option<String>,                // bool path: spawned only while true       (HC-02)
    #[serde(default)] pub class_by: Option<ClassBy>,           // a string value -> a class list, a closed choice with no expression  (HC-02) [R]
    #[serde(default, rename = "for")] pub each: Option<String>, // list path; children repeat per item    (HC-02)
    #[serde(default)] pub key: Option<String>,                 // required with `for`: `item.<field>`        (HC-02)
    #[serde(default)] pub anchor: Option<String>,              // world point path -> WorldAnchor            (HC-02)
    #[serde(default)] pub value: Option<String>,               // an input's shown value path               (HC-03)
    #[serde(default)] pub on_press: Option<ViewAction>,        //                                           (HC-03)
    #[serde(default)] pub on_change: Option<ViewAction>,       // called with `value` added to its args     (HC-03)
    #[serde(default)] pub children: Vec<ViewNode>,
}
pub enum ViewText { Word(String), Bind(String), Format { word: String, args: BTreeMap<String, String> }, Glyph(String) } // YAML: !Word k, !Bind p, !Format {word, args}, !Glyph "▸"
pub struct ViewAction { pub verb: String, #[serde(default)] pub with: serde_json::Map<String, serde_json::Value>, #[serde(default)] pub bind: BTreeMap<String, String> }
pub struct ClassBy { pub path: String, pub cases: BTreeMap<String, String> }   // value -> space-separated classes; a value with no case adds none and logs once per path
#[derive(Component)] pub struct ViewRoot { pub view: String }           // spawning one builds its tree at once (on-add observer)
#[derive(Component)] pub struct ViewNodeOrigin { pub view: String, pub path: String, pub id: Option<String>, pub item_key: Option<String> } // path: root.children[2]
#[derive(Resource, Default)] pub struct ViewDefs(pub HashMap<String, ViewDef>);   // the host fills it; a changed entry respawns its roots
#[derive(Resource, Default)] pub struct ViewWords(pub HashMap<String, String>);   // the host fills it ("area.key" -> text)
pub struct ViewProblem { pub path: String, pub message: String }                  // path: root.children[1].props.gap
pub fn check(def: &ViewDef, registry: &ViewRegistry, words: &ViewWords) -> Vec<ViewProblem>;
```

- **`ViewRegistry`** (resource):
  - `widget::<P: DeserializeOwned>(name, build: fn(&mut EntityCommands, &P, &ViewSpawnCtx))`. `ViewSpawnCtx` carries the node's resolved text.
  - `mark::<C: Component + Default>(name)` and `data_mark::<C: Component + DeserializeOwned>(name)`.
  - HC-01 registers **the constructors the editor calls** **[R]**, not all of about 100 in `docs/guide/catalogue.md`: the twelve that carry 71% of the editor's direct calls first (`button`, `label`, `column`, `row`, `placed`, `row_with`, `column_with`, `text_input`, `heading`, `sized`, `fill_column`, `toggle`), then the rest of the 72 the editor uses (list them with `rg -o 'bevy_gooey::[a-z_]+::[a-z_]+\('` over the editor crate), each under its function name with a props struct per widget (`deny_unknown_fields`).
  - `pub fn widget_names(&self) -> Vec<&str>` is the list the ratchet (C8) counts by.
- **Paths**: `<root>(.<field>|[<index>])*`, where `<root>` is `item` inside a `for` (the innermost item) or a source id. A source id is one identifier `<area>_<name>`. Literal values exist only in `props`, `with` and `!Glyph`. Bindings exist only in `!Bind`, `!Format.args`, `when`, `for`, `key`, `anchor`, `value`, `mark_bind` and `bind`.
- **HC-02, sources**: `app.add_view_source(id, system: impl IntoSystem<(), serde_json::Value, M>)`. Engine systems run in `ViewSet::Bind` in `Update`. Each frame they evaluate the sources the live views name, compare each with its last value, and patch:
  - a text in place, on the same entity;
  - `when` by spawning or despawning the node;
  - `for` by keyed diff: kept keys keep their entities, new keys spawn, gone keys despawn, order follows the list.

  A `ViewWords` change re-resolves `!Word`/`!Format` texts. `anchor` sets gooey's `WorldAnchor`. `check` refuses an unknown source. **[R]** `check` also answers, for an unknown widget, mark, source, verb or word, the five registered names nearest by edit distance and the list of valid ones; refuses a path that looks like an expression (an operator, a parenthesis or a space) with `a binding is a path: add a source or a verb in Rust`; requires an `id` on a node that has `on_press`, `on_change` or `when` or that a `for` repeats; compares each `!Format` argument name with the word's `{placeholder}`s in both directions; and a path that resolves to nothing at run time draws the stub `⟨<path>⟩` (visible in a still) and logs once per path, never panics. A word with plural forms is stored as `<key>.one` and `<key>.other` (`ViewWords` stays `HashMap<String, String>`), and `!Format {word, args: {count}}` picks `.one` when `count == 1`, else `.other`, when the word has no direct text.
- **HC-03, verbs, inputs and respawn**:
  - `app.add_view_verb(id, system: impl IntoSystem<In<ViewCall>, Result<(), String>, M>)`, with `pub struct ViewCall { pub node: Entity, pub args: serde_json::Map<String, serde_json::Value> }`. The args are `with` merged with the resolved `bind`, plus `value` for `on_change`.
  - `on_press` fires on gooey's `Activate`, and `on_change` on gooey's `ValueChange`.
  - An `Err` is logged with `warn!` naming the view, the node path and the verb.
  - `check` refuses an unknown verb and an input widget with `value` but no `on_change`.
  - A changed `ViewDefs` entry respawns each `ViewRoot` of it. The respawn carries, by node `id`, every gooey component that holds person-entered state: `ScrollPosition`, `TextInputValue`, `InputFocus` target, `SplitFraction`, `Selected`. **[R]** The set is classified before it is promised: the first test of HC-03 is `every_gooey_state_is_classified.rs`, which lists the person-entered state among gooey's 300 `derive(Component)` types and 32 resources and marks each carried, owned by the node, or not state. The critic found nine holders beyond the five (`TabsValue`, `TableSort`, `TableSelection`, `TableCursor`, `TableWidths`, `ComboValue`, the open marker `ComboListOpen`, and the entity-holders `DragState`, `Dialog.opener` and `ComboField(Entity)`); `docs/guide/views.md` holds the table. A respawn waits while a drag or a hold is in progress, and rewrites any carried `Entity` to the new node of the same `id` after the swap. HC-03 orders its work verbs and a plain respawn first, the carry second.

## C4. The editor's view host

- **Files**: `src/views/<view>.yaml` contain `version: 1` and `root: <ViewNode>`; the view id is the file stem. They are read with `blueprint_model::yaml::from_str` (line-exact refusals) and checked with `bevy_gooey::view::check`, then with the editor's own checks:
  - (a) no literal text: only `!Word`, `!Bind`, `!Format` and `!Glyph`, where a glyph is at most 2 characters and contains no letter;
  - (b) every class is `chrome-*` or `<area>-*`, where area is the file stem with `_` written as `-`;
  - (c) sources are `<area>_*` or `common_*`, and verbs are `<area>.*`, `common.*` or `command.<id>`.

  A node's `path` maps to its line through `blueprint_model::yaml::lines`.
- **Host widgets**:
  - `src/view_widgets/mod.rs` registers chrome.rs's furniture, meaning every `pub fn` of `chrome.rs` that spawns and is called from another module, under the name `chrome_<fn>` **[R]**. "Spawns" means it returns a bundle **or `EntityCommands`**: the seven layout helpers `section`, `wrapping_row`, `fill_text`, `rigid_row`, `gapped_row`, `spaced_row` and `end_row` (105 call sites) return `EntityCommands` and were missed by "returns a bundle". Colour and size getters such as `ink` are not registered.
  - `src/view_widgets/<area>.rs` holds an area's own host widgets. **One host widget per interaction a view cannot express**: drag and drop, a canvas or plot, the terminal grid, the code buffer, the viewport, chord capture. A panel's layout or words are never inside a host widget, and the director's review enforces this. **[R]** A host widget is a leaf or a wrapper, declares `const HOST_REASON: HostReason` (a closed enum) in its file and stays under `HOST_WIDGET_NODE_BUDGET` spawned nodes; the scan test `the_host_widgets_stay_small.rs` holds both, because `view_widgets/**` is exempt from the census (C8).
  - **Which interactions may be host widgets** (assumed decision of 2026-12-05, recorded on HC-00 (#770) while the owner was away): the interactions above, and a tree, a document viewer, a card grid, a menu bar and a toolbar.
    Each is one host widget, once for the whole editor, not once per panel.
    A host widget holds no word, class or layout of its own; the view that mounts it hands those over as data.
    Each names the gooey issue that would retire it (all are listed in bevy_gooey#143), and the series' final report counts them.
- **Verbs and sources**: every command of `commands::all()` is the verb `command.<id>`, run as pressing its chord runs it. Each module registers its own marks, sources and verbs in its own plugin.
- **Spawning**: a view is spawned with `ViewRoot { view }` where the old code spawned its bundle, at the same schedule point, so existing tests see the same nodes on the same frame. The dock panels in `register_the_shell_panels` (`ui.rs`) insert `ViewRoot`s, and their titles are words.
- **Development mode**: a changed view file is re-read, checked and put into `ViewDefs`, which respawns it. A refusal leaves the old definition and records a refused `ChromeVerdict`.
- **Pilot** **[R]**: HC-09 has two legs. Leg one converts the RELOAD dock panel (`register_the_shell_panels` in `ui.rs` plus `refresh_reload_list` in `editor.rs`) to `src/views/reload.yaml` with the source `reload_rows` and `src/words/reload.yaml`; it proves sources, `for` and words end to end, and its four-tone colouring uses `class_by`. Leg two draws Settings' `setting_row` (`settings_screen.rs`: a switch, a slider and a choice by `Kind`) from a view. Both legs record their host widgets under `## Pilot result` on this page. **Stop rule**: more than one host widget, or any panel-sized one, is `FLEET-ISSUE <N> BLOCKED needs-owner:` with the count; the director posts options on #770 and the migration lanes do not launch until the owner answers.

## C5. Words

- **Files**: `src/words/<area>.yaml` contain `version: 1` and `words: {<key>: "<text>"}`.
  - A key matches `^[a-z][a-z0-9_.]*$`. Its full name is `<area>.<key>`: the area is the file stem, and the key may hold dots (`commands.view.inspect_style`).
  - Placeholders are `{name}`.
  - A word that two areas draw goes in `src/words/common.yaml`; at view sites each `!Format` argument name must equal the word's placeholders (a Rust `Words::format` site is checked only if its `require_words` entry carries argument names: `<key>(<arg>,<arg>)`). **[R]** A word with plural forms is written `<key>: {one: "...", other: "..."}` in the file and flattened to `<key>.one` and `<key>.other`; HC-23 introduces the first, the launcher's `ago()`.
- **A word in a view**: `!Word k` means the view's own area, and a dotted `!Word a.k` names area `a`.
- **Rust API** (`src/words.rs`):
  - `pub struct Word(pub &'static str)` holds the full name;
  - `#[derive(Resource)] pub struct Words` with `text(&self, w: Word) -> &str` and `format(&self, w: Word, args: &[(&str, &str)]) -> String`, where a missing argument leaves `{name}` visible and `warn!`s once;
  - `#[derive(Component)] pub struct WordText { pub word: Word, pub args: Vec<(String, String)> }`, kept equal to the node's `Text` by `draw_word_texts`;
  - `trait WordsAppExt { fn require_words(&mut self, words: &[Word]) -> &mut Self; }`.
- **Checks**:
  - A required word missing from the files refuses the load, naming the word.
  - The full-app test `every_word_is_drawn_somewhere` refuses a word that no view and no `require_words` names.
  - HC-09 fills `ViewWords` from `Words`.
- **What counts as a word**: every string drawn on screen, meaning a label, tooltip, status note, toast, dialog text, menu row, placeholder, panel title or command title. A string only returned to an agent over BRP, or written to a log, is not a word.

## C6. Timings

- `style.rs` `EditorMetrics` gains `pub timing: BTreeMap<String, f32>`, merged key by key across layers. A key matches `^[a-z_]+\.[a-z0-9_]+_(s|ms)$`, with the unit in the name.
- Rust API: `pub struct Timing(pub &'static str)`, `pub fn timing(t: Timing) -> f32` (read through the existing `metrics()`), and `trait TimingAppExt { fn require_timings(&mut self, t: &[Timing]) -> &mut Self; }`.
- Checks: a required key missing refuses the sheet. The full-app test `every_timing_in_the_sheet_is_read` refuses an unread key.
- Every delay, linger, fade or debounce a person perceives becomes a timing. Constants that are never seen (poll intervals, launch timeouts) stay constants.

## C7. The editor-dev MCP surface

- **The flag**: `dark_factory_mcp --surface project|editor_dev`, default `project`; any other value exits 2 naming the two.
  - On `project`, every tool named `editor_*` is merged into the existing `hidden` list (`Blueprint::with_hidden`).
  - `editor_dev` serves every tool.
  - `terminal_agent.rs` writes `"args": ["--surface", "editor_dev"]` into the editor-dev agent's `mcp.json` and its omp `.mcp.json`. The workbench's `~/dark-incorporated/.omp/mcp.json`, which the fix loop uses, gets the same args.
- **BRP**: every `editor/*` command is registered by `DevBrpPlugin` through `add_debug_command`. When the editor answers BRP "method not found", the server returns `this editor was built without development mode: build it with cargo build -p bevy_dark_factory --features editor_dev`.

| tool | BRP | row | params → answer |
|---|---|---|---|
| `editor_inspect` (was `blueprint_ui_style_inspect`) | `editor/inspect` | HC-06 renames, HC-10 extends | `{x, y}` or `{ref}`, plus today's `art`/`job` → today's answer plus `view`, `path`, `id`, `file`, `line`, `word {key, file, line}`, `route` |
| `editor_relaunch` (was `blueprint_relaunch_editor`) | `editor/relaunch` | HC-06 | unchanged; HC-15 restores the view |
| `editor_reports` (was `blueprint_feedback_list`) | none (files) | HC-06 | unchanged; HC-12 adds `picks[].chrome`, HC-14 adds `clock` |
| `editor_report_file_issue` (was `blueprint_feedback_file_issue`) | none | HC-06 | unchanged |
| `editor_tree` | `editor/tree` | HC-10 | `{view?, ref?, at?: [x, y], depth? = 3, max_chars? = 20000 (cap 45000), max_nodes? = 200 (cap 1000), include? = visible\|all, format? = concise\|detailed, find?: {text?, word?, class?, widget?, file?}}` → by default one line per node, `ref  widget .classes  text  rect  file:line`, cut by depth first, a cut subtree leaves one line naming its parent ref, the count and the first three child ids, hand-built subtrees collapse to one line, the last line says `shown N of M`; `detailed` is the full record `{ref, view, path, id, widget, classes, marks, text: {kind, key?, value}, rect, visible, file, line, children}` plus `structuredContent`; a node no view spawned has `hand_built: true`; `find` returns at most 20 matches each with its path from the root **[R]** |
| `editor_patch` | `editor/patch` | HC-11 | `{file, edits: [{op: set\|replace\|add_item\|remove_item\|add_entry\|set_entry\|remove_entry\|create, at, value?, index?, key?, text?, expect?: {id?, widget?}}] \| changes: [{file, edits}], dry_run?, if_revision?}` → `{patch_id, verdict: applied\|unchanged\|pending\|refused, drawn?, diff?}`; a refusal is `{verdict: "refused", written: false, kind, file, path, line, reason, candidates (at most 5 nearest valid names), file_sha256, next}` with `kind` one of `parse`, `unknown_widget`, `unknown_prop`, `unknown_source`, `unknown_verb`, `unknown_word`, `literal_text`, `class_scope`, `path_not_found`, `stale_expect`, `binary_file`, `compiled_source`, `needs_rust` **[R]** |
| `editor_undo` | `editor/undo` | HC-11 | `{patch_id?}` (default: the newest) → `{restored: file}`; refused when the value that patch wrote is not the value now at that path, or `if_revision` is stale **[R]** |
| `editor_state` | `editor/state` | HC-11 | `{list?: widgets\|verbs\|sources\|marks\|words, area?}` → without `list`: `{source, digest, files: [{path, revision, outcome, reason?, line?, at_ms}], relaunch: {binary_newer, binary_age_s}, open_report?}`; with `list`: the registry's names with their argument names **[R]** |
| `editor_report_close` | `editor/report_close` | HC-14 | `{id, verdict: fixed\|not_fixed}` → the report's clock |

- **`editor_patch` semantics**:
  - Each op maps to `blueprint_model::yaml_surgery` (`set`, `replace_value`, `add_item`, `remove_item`, `add_entry`, `set_entry`, `remove_entry`), using the walk's paths (`root.children[2].class`). **[R]** `at` also takes `#<id>.<field>`, resolved against the file's current text to the node whose `id` is that name, so an `add_item` that shifts later indices cannot make a later patch edit the wrong node; `expect: {id?, widget?}` is checked against the node at a path before anything is written. A key that contains `.` (a selector such as `.chrome-chip` under `rules`) is addressed with bracket-quoted segments, `rules['.chrome-chip'].fill`, because `yaml.rs` joins paths with `.` and `yaml_surgery` refuses a dotted key: HC-11 adds them with their own test.
  - `create` makes a new file, and only under `src/views/` or `src/words/`.
  - Before writing, the whole new text is read by that file kind's own reader and checks; with `changes: [...]` every file is read together (views are checked against the pending words, verbs and sources of the whole set) and the set is written all or none with one `patch_id` and one undo. A refusal writes nothing. A byte-equal edit answers `unchanged` and writes nothing. `dry_run: true` answers the verdict without writing (the check tool).
  - The write uses `blueprint_model::atomic_file::write` and then `project_index::note_written` (or hands the bytes to `ChromeFiles` with `cause: AgentPatch`) so the verdict arrives in the next frame. **[R]** A BRP handler is one system run and cannot wait: `editor/patch` answers `pending` with the revision, and the MCP tool polls `editor/state` (as `blueprint_ui_style_inspect` does, `ART_POLL_MS` = 50) for up to `PATCH_POLL_BUDGET_MS` = 2000. `PATCH_SETTLE_FRAMES = 30` is a test-side rule (`Frames::covering`), not a product wait.
  - Binary files (`.png`, `.ttf`, `.otf`) are refused: `a binary chrome file is written by its tool (tools/ui/make_icons.py)`.
  - Under `ChromeSource::Compiled` every patch is refused: `development mode reads no checkout`.
  - Undo entries `{patch_id, path, before_text, written_value}` are kept in a journal beside `restore-view.yaml` so they survive a relaunch **[R]**; no blob store, because the files sit in git.
  - A refusal that names a verb or source that does not exist answers `needs_rust` with the route: add it in the area's plugin, build with `--features bevy_dark_factory/editor_dev`, run `editor_relaunch`, send the edit again.

## C8. The completeness ratchet

- **Files**: `crates/bevy_dark_factory/tests/the_chrome_is_built_from_views.rs`, with the scanner in the new `tests/chrome_scan_support.rs`. Seeded by HC-09, emptied by HC-37.
- **What it scans**: every production `src/**/*.rs`. It skips comments and `#[cfg(test)]` modules as items, by the rules `the_editor_keeps_its_raw_nodes_counted.rs` documents.
- **What it counts**:
  - calls of any name in `ViewRegistry::widget_names()` written `bevy_gooey::<name>(`, or bare where the file imports that name from `bevy_gooey`;
  - `chrome::<fn>(` for each `chrome_<fn>` host widget, which includes the `EntityCommands` layout helpers listed under C4 **[R]**;
  - `Text::new(`, `Text::from(`, `Text(` and `Tooltip::new(`;
  - `.note(` whose argument starts with `"` or `format!(`.
- **Exempt vocabulary**: `chrome.rs`, `view_widgets/**`, `surface.rs` and `view.rs`, the viewport exemption the raw-node census already makes.
- **The table** (until HC-37): `HAND_BUILT_LEFT: &[(&str, usize)]`, asserted by exact equality per file, where a file missing from the table must count 0. There was no total line; each entry sat on its own line, preceded by a comment naming the row that owned it (`// HC-21`), so lanes lowering different files merged cleanly.
- **The hold** (HC-37, #804, 2026-12-06): the table reached zero with HC-36 and was deleted. `the_editor_holds_no_hand_built_units` asserts that every production file outside the vocabulary counts 0, so a new hand-built unit fails the test and its author draws it from a view, or from a host widget for what a view cannot say.
- **The shared scanner**: one director `task` makes `the_editor_keeps_its_raw_nodes_counted.rs` call `chrome_scan_support`'s skipping functions and delete its own copy, so the crate keeps one scanner.
- **The seed was measured** **[R]**: before the migration lanes launched, the director ran the census over a copy of the tree and recorded the real counts in the table: about 1,280 units in 77 named modules plus 28 files no row named (those fell to HC-36).

## Pilot result

Filled by HC-09 (#776) after leg one; leg two is not drawn yet, and why is recorded below.

### Leg one: the RELOAD dock panel

- **View**: `src/views/reload.yaml`, 2 nodes (a `column` with a `for`, a `label` with `class_by`), with the source `reload_rows`, the mark `reload_list` and the words file `src/words/reload.yaml` (`title`, the panel's tab).
- **Host widgets: none.** The catalogue's `column` and `label` say all of it, and `refresh_reload_list` kept only the decision of what the lines are (it writes `ReloadLines`; the source reads it).
- **What the engine proved end to end**: a source (`reload_rows`), a keyed `for` (`item.n`), a bound text, `class_by` over the four tones (`reload-dim`, `reload-text`, `reload-accent`, `reload-danger`, whose colours are the sheet's `.reload-*` rules), words (the tab title), and a respawn that keeps the list's scroll position by its `id` (`a_view_saved_in_the_checkout_respawns_its_panel.rs`).
- **What it did not need**: a verb. The panel has no control.

### Leg two: Settings' `setting_row`

- **Not drawn from a view, and the stop rule is not decided by it.** A `ViewRoot` takes only the id of a view, and a source is global, so a view has no per-instance parameter: a row cannot be a view of its own with the setting it shows given to it.
- The rows of a settings page can only be one `for` over a source, `settings_rows`, inside a view that also holds the page, its tabs and its search, which is the whole of the Settings screen (HC-29, #796), not a row.
- **What the row needs, read from `settings_screen.rs`** [INFERENCE: not built]: the three controls by `Kind` are catalogue widgets (`toggle`, `slider`, `choice`, each an input with `value` and `on_change`), the description and the line under it are labels with `when` for the *Modified* mark, and the observers become the verbs `settings_set` and `settings_reset`.
- **Two places a host widget may be needed** [INFERENCE]: a slider writes only at the end of a move (`ValueChange::is_final`) and a click on its rail is final on release, and a view's `on_change` passes every change with only `value`; and the Terminal agent row's command field takes the focus once laid out.
- **The verdict against the stop rule** is therefore open: 0 host widgets are measured, up to 2 are predicted, and neither is panel-sized.
- **Open, for the director and the Settings lane**: whether `bevy_gooey` gives `on_change` an `is_final` argument, and whether `ViewRoot` may carry a context (a source argument) so that a row, a chip or a card can be a view of its own.

### The director's verdict (2026-12-05, assumed decision; the owner was asleep)

- **The stop rule does not fire.** Leg one measured 0 host widgets, leg two predicts at most 2 and neither is panel-sized, so the migration lanes launch.
- **A `ViewRoot` takes no per-instance context.** A collection is a `for` over a source inside the view of the page that holds it, and a node that rides a world point binds its `anchor` per item. A migration row that cannot be drawn that way reports `FLEET-ISSUE <N> BLOCKED needs-owner:` with the case, and the director revisits this.
- **`on_change` passes `is_final`**: a `bevy_gooey` row of its own (HC-38, bevy_gooey#138) adds it to the verb's arguments beside `value`; HC-29 waits for it.
- **HC-29 settles leg two.** It draws the Settings rows as one `for` over `settings_rows` and counts its host widgets here. A second host widget in that screen, or one the size of a panel, stops the series for the owner, as C4 says.
