//! **The MCP tool reference, generated from the server's own declarations.**
//!
//! # Why it is generated and not written
//!
//! A hand-written tool reference is a **second vocabulary**: it says one thing and the server
//! does another, and the reader — an agent, mostly — believes the document. The brief's rule is
//! that the reference is *"generated from the registry, or mechanically checked against it"*, and
//! this is the checked half: the document is rendered from the same declarations the server
//! builds its tools from, and a test fails when the two drift.
//!
//! **The rendering reads [`TOOLS`], which is a hand-kept copy — and the copy is what drifts.**
//!
//! That sentence used to say the rendering read the server's own source. It does not: `TOOLS` below
//! restates every name, description and hint, and `main.rs` states them again in its `#[tool]`
//! attributes. Two copies of one vocabulary is exactly what this module exists to prevent, so the
//! answer is the ratchet rather than the wish — `docs_are_current`'s
//! `the_reference_names_the_servers_own_tools` lists the tools **through the running server** and
//! compares each description and each hint against this table, one by one. On 2026-10-24 it caught a
//! description edited in `main.rs` and not here, and refused to let the reference ship saying
//! something the server does not do.
//!
//! **So: change a tool's description in `main.rs` and in this table, then regenerate.** The test is
//! what makes forgetting the second step a build failure rather than a document an agent believes.

use blueprint_model::lesson::{LESSON_MAX_CHARS, WHY_MAX_CHARS};
use blueprint_model::wish::{WISH_FIELD_MAX_CHARS, WISH_TOOL_MAX_CHARS};
use serde_json::Value;

/// **The tool the server declares, as the document shows it.**
pub struct ToolDoc {
    pub name: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
}

/// **Every tool the server declares.**
///
/// **The four, and they are the four the editor's BRP bridge registers.** The parity test in the
/// mapper holds the two lists to each other, so a tool that is added on one side and not the
/// other fails a test rather than a reader's trust.
pub const TOOLS: &[ToolDoc] = &[
    ToolDoc {
        name: "blueprint_guide",
        description: "How to work in Dark Factory, in the order a task goes: orient, change, what to do \
                       when a person pauses the agent's writes, how to show your work, and how to \
                       hand a result back. Call this before any other tool on your first task in a \
                       project: the other tools say what one tool does, and this says which of them \
                       in what order, and what the person on the other end expects. It returns the \
                       shipped guide, then the person's own guide and the open project's, each under \
                       a heading that names its source and path. A project's guide is served only once \
                       the person has allowed that exact content (or trusted the project), so an \
                       unread one arrives as one line saying they have not allowed it, never as its \
                       text. It takes no parameters and changes nothing.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_present",
        description: "Put a result in front of the person: a title, a one-paragraph summary, what they \
                      specified, what you inferred, up to three places worth checking, and the operation \
                      ids it covers. The editor shows it as a question: Keep, or Undo all (which undoes \
                      every listed operation, newest first). This call returns at once; read the person's \
                      answer from blueprint_state's presentation.answer (\"kept\", \"undone\", or why the undo \
                      stopped). It does not change the map by itself. If you called blueprint_style, also \
                      cite the style lines you worked to: \
                      followed, a list of {path, line} taken from a chain blueprint_style returned in \
                      this session. The person's card lists each line's text with a link that opens it; \
                      a line from a page you were never served, past a page's end, blank, or on a page \
                      that has changed since is refused with the entry and the reason. A hand-back with \
                      no style involved cites nothing. A cited id a person has since taken back is left \
                      off the card's steps and named under Taken back (and in the answer's taken_back, \
                      with who and by what), so a person never checks a change that is gone.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_wish",
        description: "After a blueprint_present hand-back (or a note you resolved), name the one tool that would most \
                      have helped with that task: after, the hand-back it follows ({presentation: \"present-1\"} or \
                      {note: \"n3\"}); task, what the task was; hardship, what cost steps; tool, the single tool, named \
                      and described in one sentence, inside the limit its schema states; example_call, a call to it \
                      as you would like to write it, inside its own. The editor queues the wish and the editor \
                      adds the context it already has — the hand-back's title, the operations the task applied, its version and your \
                      client's name and version — so do not restate those. It returns at once with the wish's id and \
                      \"waiting\"; read blueprint_state's wishes for what became of it. One wish per hand-back: a second \
                      one citing the same hand-back, or one citing an id this editor never handed back, is refused \
                      with the reason. An empty field, or one past its limit, is refused naming the field — a wish is \
                      never trimmed. It writes nothing outside the editor's own queue.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_lesson",
        description: "After a blueprint_present hand-back (or a note you resolved), propose one line \
                      for this project's agent guide: what the task taught that the next agent \
                      should know. Fields: after, the hand-back it follows ({presentation: \
                      \"present-1\"} or {note: \"n3\"}); lesson, the one line the guide would \
                      gain, inside the limit its schema states and with no newline; why, why it is \
                      worth the line, also one line, inside its own. The editor queues the proposal \
                      in the AGENT block and the person keeps or discards it; only their Keep \
                      writes the line to .dark_factory/AGENTS.md, so this call writes nothing. It \
                      returns at once with the lesson's id, the line it would add, and \"waiting\"; \
                      read blueprint_state's lessons for what became of it. One lesson per \
                      hand-back: a second citing the same hand-back, or one citing an id this \
                      editor never handed back, is refused with the reason, as is a newline, an \
                      empty field or one past its limit — a lesson is never trimmed. A project \
                      with no agent guide is refused, and the person creates one on the project \
                      page. A lesson is optional: one worth keeping beats one per task.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_list_operations",
        description: "Every operation the editor knows, as a compact index: each one's name, one \
                      sentence of what it does (summary) and how it is undone (undo), in registry \
                      order. It carries no parameters: that is the whole point of an index, and an \
                      agent that reads a schema for every operation chooses worse. Search with \
                      query (words such as \"carve\" or \"note\", or a plain phrase such as \
                      \"place a piece\"): the same compact rows, best match first, with total, the \
                      number of operations there are. Then ask operation with an exact name (such \
                      as data_set) for that one operation's parameters and one example call, a few \
                      hundred bytes rather than the whole list. A name that is not an operation is \
                      refused with the closest ones. Ask with query or with operation, not both \
                      — operation is the one place parameters come back. kind keeps only the \
                      operations that fit the point: placement (a placed piece), cell or region \
                      (ground: carve, texture, stamp), style_area (a page's area). With kind alone, \
                      that family in registry order, ranked by query when one is given. Ask kind \
                      with operation, never both.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_schema",
        description: "The JSON Schema of one kind of project file, generated from the Rust type the \
                      editor reads, so it describes exactly what the reader accepts. Its properties \
                      carry the field's doc comment as description, and a field that names another \
                      file's value carries x-dark-factory-ref (the kind it names). kind is a file \
                      kind's id: map, kits, library, vocab, compositions, rigs, rules, standards, \
                      notes, relations, terrain, volume, agent, play, destructible_marks and the \
                      rest. Returns the schema as JSON; it changes nothing. The same schema is on \
                      disk at .dark_factory/schema/<kind>.schema.json.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_preview_operation",
        description: "What an operation would change, and nothing changed: the map, the data file \
                      and the operation log are all left alone. Use this to check a proposal \
                      before applying it. Returns what would change and shown, where the change \
                      would be seen (the place the apply will name), or the refusal.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_apply_operation",
        description: "Run one of the editor's operations. Changes the editor (most operations change the \
                      open map and write its file; brush_arm only arms a piece) and appends a line to the \
                      operation log. Set dry_run to true to see what would change \
                      without changing it. Returns the operation's id, which can be cited in a report to \
                      the developer, and the log's own record of it. When the operation changes a \
                      document and a map is open, the answer's checks field names the edge faults and \
                      overlapping placements the change introduced (new, at most 20 of each) with \
                      new_total, and each kind's total on the whole map; it is null otherwise. A \
                      rules_set whose weights name a prefix no piece in the library starts answers \
                      tunes_nothing (in would_change on a preview, and in the summary on an apply), \
                      naming the prefix and the pieces it does not tune: the change is applied, \
                      because removing a weight list is how an undo restores one, so read that field \
                      rather than assuming a weight did something. The \
                      operation replaces the values it names rather than adding to them, so it is \
                      marked destructive. The answer's shown field says where the change is seen — a \
                      box on the map, a library piece, a composition, a rig, a note, a project file, \
                      or nowhere — which is what the person's view follows. Take a change back with \
                      blueprint_undo_operation and the returned id.",
        read_only: false,
        destructive: true,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_undo_operation",
        description: "Take back one change made through blueprint_apply_operation. Pass operation_id, the id \
                      that call returned; omit it to take back the newest change the agent made that has not \
                      been taken back — never a person's, so an agent cannot revert the crate a person just \
                      dragged; naming the id of a person's change takes it back only after the person has \
                      answered yes to an undo_ask about it (the refusal says so); an agent's own change needs \
                      no ask. The editor applies the inverse the change recorded, writes the data file, and \
                      appends a new log line naming the line it undoes; the log is never edited. Refuses, \
                      and changes nothing, when the change was already undone, when a newer change to the \
                      same ground exists — the same placements, cells or files this one touched (the \
                      answer names every one; take those back first), or when the change recorded no \
                      inverse, or when a different map is open than the one it changed. Undoing an undo puts the change \
                      back, and the change's own id takes it back again. Set dry_run to true to see \
                      what the undo would set. Set turn to true to take back the whole result you \
                      last presented with blueprint_present, newest change first, in one call — the \
                      same amount one Cmd+Z takes back — and the answer says how many changes it \
                      took with took_back. turn refuses when nothing has been presented, or when \
                      the presentation named no operations. Returns the undo's own operation id, \
                      what it set, and shown: where the inverse's change is seen, which for a \
                      put-back is where the piece stands again.",
        read_only: false,
        destructive: true,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_jobs_stop",
        description: "Ask a background job to stop, the same request the status band's popover makes: \
                      the producer stops at its own next seam, so the answer is `asked` and \
                      blueprint_state.jobs shows it go. `key` is the job's own name — `thumbs` is the \
                      palette's thumbnail bake — and blueprint_state.jobs.items lists every key that \
                      is running. Refuses, and stops nothing, on a key that is not running, naming \
                      what is. Nothing is lost when a bake is stopped: importing a piece, or editing \
                      the library at all, asks for the new pieces' portraits again.",
        read_only: false,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "editor_inspect",
        description: "Why the editor's own interface looks the way it does at a point or at a node, and every source \
                      of what is drawn there. x and y are surface pixels, the coordinates of \
                      blueprint_capture_still's picture; ref is a node's ref from editor_tree; omit all three for \
                      the editor's pointer. The topmost node with a style class there: its classes and laid-out \
                      size, each style sheet rule that matches it in cascade order (selector, layer, file, line, \
                      specificity, what it sets; the last rule that sets a property wins it) and what they add up \
                      to. And what drew the pixel: `ref`, `rect` [x, y, width, height], `hand_built`, and, for a \
                      node a view spawned or lies in, `view`, `path`, `id`, `widget`, `file` and `line`, the `word` \
                      it draws with the words file's line, the `route` an edit takes (`file:line, about 1 s in \
                      development mode`, or `Rust: build and relaunch` for a hand-built node) and `candidates`: \
                      each place an edit could change it, as kind (view_node, rule, word, host_widget, \
                      hand_built), file, line, `edit` {file, at, value_now} and `shared_by`, how many other nodes \
                      the same edit changes. Edit the named file at the named line to change the look: the editor \
                      applies the edit about a second after the save. A node with no class answers with its \
                      nearest classed ancestor. Refused, saying why, where no node is. The answer also carries \
                      `art`, the art under the node's words: the picture behind the text block (grown by one \
                      character height), read with the node hidden for a few frames, as relative luminance at the \
                      1st and 99th percentile (p1, p99), the mean and a texture figure, and a verdict (legible at \
                      4.5:1, strained at 3:1, otherwise lost) for the node's plate and ink laid over the worse of \
                      p1 and p99. The node blinks while it is read and is not a press target then; art: false \
                      answers the style alone and hides nothing. `art.state` is unavailable when the editor draws \
                      no frames or the node draws no words.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "editor_tree",
        description: "The editor's own interface as a bounded tree of named nodes. By default one line per node: \
                      ref, widget, .classes, \"text\", [x, y, width, height] in surface pixels (the coordinates of \
                      blueprint_capture_still's picture) and file:line of the view node that spawned it; a node no \
                      view spawned is `hand-built`. A ref is a name that survives edits: `<view>/<id>`, \
                      `<view>/<id>[<key>]` for a node a `for` repeats, `<view>@<path>` for a node with no id, \
                      `hand:<index>v<generation>`; a stale ref is refused with the instruction to read the tree \
                      again. Scope with at most one of `view` (a view's id), `ref` (a node's ref) and `at` [x, y]; \
                      none is the whole interface. Cut by depth first (`depth`, default 3): a cut node leaves one \
                      line with its parent ref, how many children it has and the first three; a hand-built subtree \
                      with no view in it is one line with its node count. Then cut by `max_nodes` (default 200, at \
                      most 1000) and `max_chars` (default 20000, at most 45000: a client saves a result over \
                      50,000 characters to a file, so a larger value is refused). The last line says `shown N of \
                      M`, and a truncated answer's `next` continues it: pass it as `after` with the same other \
                      parameters. `include`: `visible` (default) or `all`. `format`: `concise` (default) or \
                      `detailed`, the full record {ref, view, path, id, widget, classes, marks, text {kind, key, \
                      value}, rect, visible, file, line, children} of each node as structured content, with \
                      `hand_built: true` on a node no view spawned. `find` {text, word, class, widget, file} lists at \
                      most 20 matching nodes, each with its path from the root. Pass a ref to editor_inspect for \
                      every source of what a node draws.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "editor_patch",
        description: "Change the editor's own chrome files (style sheets in src/style, views in src/views, words in src/words, \
                       defaults in src/defaults, relative to crates/bevy_dark_factory/) and see the editor change about a second \
                       later. Each edit is `op` at `at`: set (one scalar, keeping its kind), replace (one value of any shape), \
                       add_item, remove_item, add_entry, set_entry, remove_entry, or create (a new file under src/views/ or \
                       src/words/ only). `at` is the walk's path as editor_inspect and editor_tree name it (`root.children[2].class`, \
                       `words.title`); a key with a `.` is bracket-quoted (`rules['.chrome-chip'].fill`); `#<id>.<field>` is the view \
                       node with that id, which an earlier add_item cannot shift. `expect` {id, widget} refuses the edit when the \
                       node at `at` is another. Before a byte is written the whole new text is read by its file kind's own reader and \
                       checks: a refusal answers {verdict: refused, written: false, kind, file, path, line, reason, candidates (at \
                       most 5 nearest valid names), file_sha256, next}, and `next` says the call to make; kind is one of parse, \
                       unknown_widget, unknown_prop, unknown_source, unknown_verb, unknown_word, literal_text, class_scope, \
                       path_not_found, stale_expect, binary_file, compiled_source, needs_rust (a source, verb or widget that only \
                       Rust can add: add it in the area's plugin, build with --features bevy_dark_factory/editor_dev, run \
                       editor_relaunch, send the edit again). `changes` [{file, edits}] writes several files all or none with one \
                       patch_id (a new label needs a words file and a view file); a byte-equal edit answers unchanged; dry_run \
                       answers the verdict without writing. The answer is {patch_id, verdict: applied|unchanged|pending|refused, \
                       file, line, files [{file, revision, outcome}], diff, drawn}: `applied` is the reader's verdict of the \
                       revision written, and `pending` means no reader had decided it within 2 s (read editor_state). Undo with \
                       editor_undo. Refused with `development mode reads no checkout` when the editor has no source checkout.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "editor_undo",
        description: "Put the files of an editor_patch back as they were before it (the newest patch, or `patch_id`). Refused, \
                       saying which path, when the value the patch wrote is no longer the value at that path (someone edited it \
                       since: the guard is the value, not the whole file), or when `if_revision` is not the file's revision. The \
                       journal is a file, so an undo survives editor_relaunch. A file a patch created is removed by hand, not by \
                       undo. Answers {restored: file, files, undone, verdict} with the readers' verdict of the restored revision.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "editor_state",
        description: "What the editor made of each chrome file it reads: {source (`checkout` or `compiled`), digest, files [{path, \
                       revision, current_revision, outcome (applied|unchanged|refused), reason?, line?, at_ms}], relaunch \
                       {binary_newer, binary_age_s}, open_report?}. A refused file keeps its last good content in use, and the \
                       line is where its reader stopped. With `list` (widgets, verbs, sources, marks or words) the registry's names \
                       with the argument names of a widget and the placeholders of a word, for one `area` when given: the names a \
                       view or an editor_patch may use. A read.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "editor_relaunch",
        description: "Relaunch the editor on the build you just made. Call only after \
                      `cargo build -p bevy_dark_factory --features bevy_dark_factory/editor_dev` \
                      succeeded. Your process is killed and this session is restored in the new editor, where you continue \
                      by verifying with blueprint_capture_still. Refused, saying why, when there is no new build (`no new \
                      build: ...`), when this session has not been recorded yet, or from any agent but the editor's own \
                      development agent.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "editor_report_close",
        description: "Close a report the person filed about Dark Factory, once they have looked at your fix: id is the \
                      report's stem (the id in the message that handed it over) and verdict is fixed or not_fixed, \
                      what the person said. Adds the verdict to the report's clock and answers the clock: the marks \
                      (reported, delivered, first_write, applied, relaunched, proof, verdict) and wait_s, work_s, \
                      look_s and apply_ms. Refused, saying why, for a report that was not handed to an agent or \
                      already has its verdict, and from any agent but the editor's own development agent.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_state",
        description: "What the editor is holding right now: the open map and its bounds, how many \
                       pieces it has, what is armed, what is selected, which workspace and panel are open, \
                       and what the editor last said and what has gone wrong. The editor section also \
                       names the next undo and redo (undo_next, redo_next) and how many are stacked \
                       (undo_depth, redo_depth). standing names what a person took back of the agent's \
                       own work: undone_by_person is the ids, by_person gives each id's route (Cmd+Z, \
                       the History strip's Undo, a journal row's Undo), and why says it in one sentence. \
                       The map section names up to 50 pinned placements \
                       by id and reason (pinned). pinned_total is the full count; past 50, pass \
                       pinned_from (from pinned_next) to read the rest. With --live, game is the running \
                       game's verdict on the last reload: null (none), \"pending\" (it has not \
                       answered the latest write) or {ok, message, at_unix_ms, seq, kinds}; kinds has \
                       one entry for every file the game read, {kind, file, outcome (applied or \
                       refused), field, reason}, so a refusal names its file and field. reloads is the \
                       editor's own verdict on the files it draws from (terrain, water_field, volume, \
                       forest, trees, notes, family, rigs): {ok, seq, kinds} with the same entries, where \
                       an outcome is applied, refused (the file did not read: it names the field, and \
                       the editor keeps what it had) or needs_restart (the file reads but the editor \
                       holds that kind from when it started, as it does rigs.yaml, so the edit is on \
                       disk and not in use); ok is false while any file is not applied, and seq counts \
                       decisions, one per edit. reload_files is what became of the latest edit of \
                       every file of the open project, as a running game says it: {now_unix_ms, game \
                       {connected, watching (this editor runs with --live, the only way it reads a \
                       game's verdict), at_unix_ms, seq}, files}, one entry per file {kind, file, state, \
                       field, reason, at_unix_ms (when the game decided), modified_unix_ms (when the \
                       file was written), editor (the editor's own verdict on it, or null)}; state is \
                       no_game_connected (no game verdict has reached the editor, so nothing answered), pending \
                       (written after the game's last decision, so its answer is about earlier text), \
                       game_applied, game_refused (with field and reason), needs_restart or not_read \
                       (the game's last decision did not read the file). frame is the editor's own \
                       clock: frame_ms (wall time between frames), busy_ms (work done inside one \
                       frame) and fps; a high frame_ms with a low busy_ms is the machine, not the \
                       editor. The notes section lists the sent and claimed notes (id, \
                       holder, lease_until); pass note=<id> for that note's brief, bounded so a big map costs the same \
                       as a small one: focus (each anchor in full — the piece, its transform, its look and \
                       who last touched it), sentence (the note and its roles in one line), near (the \
                       pieces within reach, capped, nearest first), far (the rest of the map counted per kind, with \
                       in_reach_after_near saying how many of the note's own reach the cap could not name), the \
                       kinds \
                       they hold (where the kit's whole palette used to be) and the operations that fit the \
                       note's Change anchors, at most eight, best match to its words first. \
                       repetition names up to 10 visible repeats (the same piece at one yaw and tip \
                       within 6 m; any yaw for a round kind), the one a player notices first first: \
                       descriptor, patched, role (clutter or structure), pieces, pairs, score; total \
                       counts them all; the radius, the structure kinds, their weight and the round \
                       kinds come from the project's repetition.yaml, \
                       re-read on every call, and a bad file is named in error. \
                       relations checks the <map>.relations.yaml beside the open map, re-read on \
                       every call: each relation (of, kind) with outcome met, unmet or missing, \
                       measured (metres, or degrees off for Faces), by (the piece that breaks it) \
                       and missing_id; unmet and missing count them; error names a file that does not parse. \
                       rects holds viewport and window, each [x, y, w, h]: the top-left corner and the \
                       size in logical px, null before the first layout; and art_share, the art's share \
                       of the window: the viewport's w*h over the window's, from 0 to 1, null until both \
                       are laid out, and the number the status band's Art control shows; and art_share_net, \
                       the art left after subtracting the union of every chip drawn out of the flow over \
                       the viewport (the floated Art control, the Night Shift cue, a note's pill and card, \
                       the compass, a balloon, the toast layer, the journal, the console, the profile and a \
                       snip), clipped to the viewport and over the window's area, from 0 to 1, null exactly \
                       when art_share is. \
                       shell says which shell the editor is in: scope (work, bands or look), left_hidden \
                       (the left panel is out of the layout, as Look leaves it), folded (the parts the \
                       scope has folded, by name: menu bar, chrome bar, workspace strip, toolbar, status \
                       band, left dock, right dock, terminal), drawn (the overlays a person can see over \
                       the art, by name: compass, workspace mark, art share, night shift cue, note pill, \
                       note card, toast layer, journal and the rest; one that is hidden is not listed) and \
                       fixed_chrome_px (the window's height less the viewport's, 0 in Look, null before the \
                       first layout). blueprint_capture_still captions its picture with the same words. \
                       skin says where the running skin comes from: seed is the three colours the editor's \
                       sheet derived it from ({background, text, accent} in hex), or null while the \
                       editor's own sheet's literal colours are drawn; refused lists every pair a seed \
                       failed with (text on surface 3.9:1), which is why that seed was not drawn and the \
                       last good skin stayed. \
                       standards checks the project's standards.yaml (beside kits.yaml), re-read on \
                       every call: breaches (piece, rule, dim, found metres, why below_min, above_max, \
                       not_multiple_of or unmeasured, bound), idle, the rules no piece is covered by, \
                       and unnested, the pairs of rules whose multiple_of modules do not nest (rules, \
                       dims, modules, meet metres where they share a grid line again or null, message); \
                       error names a file that does not parse. \
                       dead_ends is the kit stress test: every declared face (piece, dir N/E/S/W, \
                       face tokens, closest {piece, turn, misses [{at, want, found}]} the piece \
                       nearest to meeting it or null, message) that no piece of the kit meets at any quarter turn, \
                       up to 20, with total counting them all. \
                       stress is the rest of the kit stress test, from the library on every call: \
                       ring, the loop the kit closes, four {piece, turn in degrees} north-west, \
                       north-east, south-west, south-east; room, the smallest room with a middle, \
                       three rows of three {piece, turn} north to south and west to east, the middle \
                       at [1][1]; each null when the kit cannot build it; declared counts the pieces \
                       with an edge token, and at 0 the nulls say the kit is unlabelled. \
                       The screen, the workspace and the panel are three different answers (#601), and each is said once: \
                       screen is what is on screen (launcher, loading, project or editor); ui.workspace is which workspace \
                       is open, or null when none is (a leave is a full teardown, so the launcher has none); ui.panels are the panels \
                       that workspace shows, empty off the workbench; and mode is which panel of it is showing, null before \
                       one is. Nothing else in this answer spells a screen name, so a caller never has to choose between \
                       two fields for one fact. \
                       terminal is the pane Cmd+J cycles: placement (maximised, collapsed or quarter), next (what the next \
                       press reaches), tabs, shell_live (whether a shell is actually running) and height in logical pixels, \
                       so a drive that pressed the chord reads what moved. \
                       agent_writes says whether a person has paused your writes and what that pause refused: \
                       paused (true while View > Pause agent writes is on, when every write and your undo are \
                       refused) and refused, how many writes this pause has turned away. Read it before a write \
                       rather than learning by a refusal, and do not retry while paused is true; refused goes \
                       back to 0 when the person turns the switch on again, so a number that fell is a fresh \
                       request. Previews are not writes and still answer. \
                       attention says where the person's attention is, so you can decide whether to move the \
                       view now: camera (focus, height_m, yaw_deg), lock (the piece the target lock holds, or \
                       null), selection (the ids the lock anchors), hands (still, on_the_view while a key, a \
                       drag or the wheel is on the view, or in_a_field while a text field, filter, journal or \
                       terminal holds the keys), receded (true in Look, where the shell is folded away), and \
                       frame_waiting (what an agent's held frame will frame, and when it was asked, or null), \
                       and marked, the ids of the pieces the Night Shift changed whose newest change is its own \
                       and which the person has not edited since, in the map's row order. \
                       Returns that summary \
                       as JSON, and changes nothing. \
                       Call it before a change to know what you are changing, and after one to check \
                       that it landed.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_volume_report",
        description: "What a map's carve list actually made, and nothing changed: every entry \
                       (index, kind, mode, world bounds); carves_that_cut_a_later_solid, an Add that \
                       a Carve after it cuts through, with overlapping_m how deep it reaches (order is \
                       load-bearing and nothing else says so); components, the void split into \
                       connected regions so a sealed room is one list of one; isolated, carves reaching \
                       no region at all (one a later Add filled); and, for each point in `at`, the \
                       ordered entries containing it and whether the result is solid, which is the \
                       ground truth for \"is this floor air?\". A crown vault reports as a component of \
                       one and is not an error: it is a crypt's ceiling void, sealed on purpose. \
                       Call it after carving a sequence, before claiming the map is right.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_list_pieces",
        description: "The library's pieces, a page at a time. Each row carries the piece's id, the \
                       mesh it is drawn with (null for a flat footprint marker), its kind, effects \
                       and looks, and its labels: who labelled each axis (model, agent or human), the \
                       record's model, date and confidence, which report what the record says, not whether anyone has checked it; by_model finds labels no human has confirmed. Filters combine: with_mesh, unlabelled, \
                       by_model, confidence (high, medium or low), id_contains. total is the true \
                       count after the filters. A page holds 50 rows; past 50, pass pieces_from \
                       (from pieces_next) to read the rest, and how_to_narrow names the filters \
                       when a filtered page is still capped. Refuses when no project is open, \
                       rather than answering an empty list. Returns that page as JSON, and changes \
                       nothing.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_capture_still",
        description: "A picture of the editor as it is now -- the world and the interface, because \
                      the editor draws both into one image -- plus a state summary of the same \
                      moment. The picture is returned as an image and written to a file whose path \
                      is in the answer. The answer also carries a fingerprint of the picture's \
                      bytes: two stills with the same fingerprint are the same picture, so compare \
                      fingerprints rather than file paths to tell whether the screen changed. Use \
                      this after a change to see what it did, or before one to see what it was \
                      like. Pass source \"window\" to capture what the window itself shows (its \
                      swapchain) instead of what the editor drew; on macOS an unfocused window \
                      reads as one flat colour. Pass hide to take the map's own surfaces out of the \
                      picture for it: [\"terrain\"] cuts the ground's outer skin away, so what the \
                      picture shows is the interior's NEAR surface -- the vault and the far walls, lit \
                      from the side the camera is on rather than left as shadows -- instead of the rock \
                      they are cut into. That is the shape of the void, not the room: the FLOOR is \
                      behind the vault along every ray from above and is NOT drawn, and neither is a \
                      column's cap. To see a room's floor, add cut_m: a section plane that removes \
                      everything nearer the camera than that many metres, so the near half of the \
                      interior goes and the floor is what the picture shows. cut_m is the caller's \
                      deliberate section: it knows the value because it framed the room and knows its \
                      size. The camera does not move, a view only: no file is written, the map is not \
                      marked dirty, no operation log line is made, and what was hidden and the near \
                      plane are both put back after the picture unless restore is false. The answer's \
                      hid field says what the picture was taken with. The file is 22 px taller than the editor's \
                      surface: a strip under the picture is captioned with the map, the workspace, the shell's \
                      scope (work, bands or look, and whether the left panel is folded), the picture's size and \
                      the overlays drawn over the art, read from blueprint_state.shell at the same moment; the \
                      answer's caption is the same string. The strip is written with the file and is never part of \
                      the surface, so blueprint_snip's rectangles are the window's own pixels.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_snip",
        description: "A rectangle of the editor's picture, cut out and returned as an image. rect \
                      is [x0, y0, x1, y1] in window pixels, origin at the top left, x1 and y1 \
                      exclusive, so the same pixels a still is in. The crop is written to a file \
                      whose path is in the answer, with the state of the same moment. It writes \
                      one crop file under target/loop and changes no map data: it is not an \
                      operation, not logged and not undoable. Refuses, and writes nothing, on a \
                      rectangle that is empty, reversed, negative or outside the picture, and says \
                      the picture's size. Use it to look closer at one part of a still from \
                      blueprint_capture_still.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_decide",
        description: concat!(
                      "The fastest way to check how your work looks: one still and up to eight questions, answered ",
                      crate::decide_latency!(),
                      " with a probability each. Call it after every change the person will see, before you hand back: \
                      pass view: true to take the still yourself, or give a still from blueprint_capture_still in images \
                      (its path or its fingerprint), and ask only the questions your next operation could change. The \
                      answer names the model that answered (and model_source, reported by the endpoint or configured), where it ran (local, or remote when pictures may have left the \
                      LAN) and latency_ms. Ask a decision model a typed question about the editor's pictures and facts, and get a \
                      probability for every allowed answer, with nothing to parse. Two forms. check: a \
                      named check such as floating, clipping, outside_area, blank_frame or toast_visible \
                      (the editor's own, with the project's assets/blueprint/checks.yaml over them, read on every \
                      call); it answers a finding with the check's P(yes), its threshold and whether it was \
                      found, and takes the editor's current picture itself when it needs view. questions: \
                      ad-hoc typed questions by id, each noul (yes or no, P(yes)), choice (named options, \
                      each one's probability) or score (levels, a weighted score), with state in words, \
                      images (stills from blueprint_capture_still, at most four, each at most 8 MiB) and facts (JSON). A check that needs a picture or \
                      facts it was not given is refused and names what is missing; it never answers from \
                      less. hide: the map's own surfaces to take out of the picture this call takes for \
                      view, in blueprint_capture_still's own words: [\"terrain\"] cuts a carved ground's \
                      outer skin away, so floating and clipping are asked about the interior's NEAR \
                      surface -- the vault and the far walls, lit from the side the camera is on -- \
                      instead of the hill it is buried in. That is the shape of the void, not the room: \
                      the FLOOR is behind the vault along every ray from above and is NOT drawn. Add \
                      cut_m (a section plane removing everything nearer the camera than that many \
                      metres) to see a room's floor, and pass the same cut_m the still you compared \
                      against used. No camera move, no file written, the map not marked dirty; what was \
                      hidden and the near plane are both put back before the model is asked, so the \
                      person's screen is unchanged by the question. Ignored when no picture is taken. \
                      game: also \
                      look at the running game that play started: a frame from its \
                      bevy_fairy, named game, on the port in play.yaml or game.port, and one BRP call's \
                      answer (game.state) as facts.game; a check that asks for the image game takes it \
                      itself, and a game's own checks live in the project's assets/blueprint/checks.yaml. \
                      Advisory: it changes no map data and a finding never blocks or undoes an \
                      operation. Which model answers is the person's decision_model setting: Local (d3-flash \
                      on the LAN, the default) or Remote (Perplexity's, through OpenRouter, which sends \
                      pictures off the LAN and is the person's own choice). It is one per call with no \
                      fallback: Remote with no OPENROUTER_API_KEY is refused, never asked of the local model."),
        read_only: true,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "editor_reports",
        description: "The reports the person filed about Dark Factory itself, newest first: each \
                      one's name, when it was taken, which screen and which project were up, \
                      the window's shape, each thing that was pointed at (a node of the \
                      interface with its chain of roles and text, and, in `chrome`, what drew it \
                      when a view did: the view, path, file and line, the classes and style sheet \
                      rules with their lines, the word and the route an edit takes, with the SHA-256 \
                      and revision of the view file in use; a dragged area, the whole \
                      screen, or a point in the map with its cell and the piece there), the \
                      relation between every two of them worked out from their rectangles \
                      (contains, overlaps, touches or apart, the overlap in square pixels, and \
                      which is drawn in front), the note the person typed, and the editor's log \
                      tail. Each entry names its whole picture and the same picture with every \
                      pick outlined and every overlap washed, and the newest picture comes back as \
                      an image. It reads files the editor wrote, so it needs no editor running and \
                      changes nothing. Returns how many reports there are, how many are shown, and \
                      each .json file in the folder that is not a report or has no picture, with \
                      the reason. With id (a report's stem, the id in the message that handed it over) the \
                      answer is that one report whether or not it is among the newest, and its picture comes \
                      back as the image; an id the folder does not hold is refused. A report the editor timed carries its \
                      clock: the marks (reported, delivered, first_write, applied, relaunched, proof, verdict) and wait_s, \
                      work_s, look_s and apply_ms.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "editor_report_file_issue",
        description: "Turn one report a person filed about the editor into the GitHub issue the loop \
                      reads: the seven sections in the order docs/loop/captures/ISSUE-FORMAT.md states \
                      them — the provenance read from the record, both pictures embedded on the \
                      repository's raw URLs, the note verbatim in a blockquote, the measured facts of \
                      every pick, then Current behaviour, Wanted and Acceptance — and the title. Give \
                      the report's stem (its folder name). Writes nothing and opens no issue: it \
                      answers the title and the body, so an agent can read it before anything is filed. \
                      A stem the folder does not hold is refused, naming it.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_project_feedback_list",
        description: "The reports the person filed about this project, newest first: each one's \
                      name, when it was taken, which screen and which project were up, the \
                      window's shape, each thing that was pointed at (a node of the interface \
                      with its chain of roles and text, a dragged area, the whole screen, or a \
                      point in the map with its cell and the piece there), the relation between \
                      every two of them worked out from their rectangles (contains, overlaps, \
                      touches or apart, the overlap in square pixels, and which is drawn in \
                      front), the note the person typed, and the editor's log tail. The files are \
                      in the project's target/feedback. Each entry names its whole picture and \
                      the same picture with every pick outlined and every overlap washed, and the \
                      newest picture comes back as an image. It reads files the editor wrote, so \
                      it needs no editor running and changes nothing. Returns how many reports \
                      there are, how many are shown, and each .json file in the folder that is not \
                      a report or has no picture, with the reason.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_style",
        description: "The style of one place, as an agent should read it before shaping that place: the \
                      game's style files first, then the region's, the level's and the area's that holds \
                      `at`, so the most specific place comes last. Each place gives its style.md and, \
                      when `topic` is asked for, its file for that topic; each file arrives under a \
                      heading naming its path. With no `map` you get the game's files alone. A style \
                      file is served only once the person has allowed that exact content (or trusted \
                      the project): one that has not been allowed is withheld and arrives as one line \
                      saying it is waiting for them, never as its text. The pictures the served text \
                      cites come back as images, each after a line with its path and its caption, at \
                      most 8 of at most 1 MiB each; one left out is named with its path, its caption \
                      and the reason. `map` must be a map of the project, `at` ([x, z] in map metres) \
                      must be inside it, and `topic` must be one the game has: anything else is refused \
                      with the reason. It changes nothing.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_style_propose",
        description: "Propose a change to a style page you may not write yourself: the game's \
                      (design/style.md and the game's topic files) or a region's. Fields: path, the \
                      page relative to the project root; edits, small exact edits in order, each \
                      {find, replace} with find exactly once in the page as the edit before it left \
                      it; why, one sentence on why the page should say it. The editor queues the \
                      proposal in the AGENT block, shown as the change to the page, and the person \
                      keeps or discards it: only their Keep writes, so this call writes nothing. It \
                      returns at once with the proposal's id and \"waiting\"; read blueprint_state's \
                      style_proposals for what became of it (\"kept\" or \"discarded\"). A find that \
                      is not exactly once, a page the person has not allowed (you cannot change what \
                      you have not been shown), a result over the style limits, a second proposal \
                      for a page that has one waiting, and a why past its limit are refused with the \
                      reason. A level's or an area's page is not proposed: change it with the \
                      operation style_edit.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_list_rules",
        description: "The block rules the project states for generating layouts, read from \
                      assets/blueprint/rules.yaml: for each block, the example map its grammar is learned from, the \
                      region descriptors that ask for a block, the cell size and block size in cells, the border \
                      piece, no_empty, the weight multipliers, the footprint rules, attempts and seed. Returns the \
                      blocks and the path of the file read. A project with no rules.yaml answers with no blocks, \
                      because an absent file means no rules -- not a broken project. A file that is present but \
                      does not parse, or states a version this program does not read or a number it cannot \
                      generate from (no attempts, a cell that is not a usable step, a footprint under 2x2, a yaw \
                      other than 0 or 180), is refused with its path and the reason, and nothing is written. It \
                      parses the file but does not check that the descriptor ids it names exist in the project's \
                      library -- the editor's own open does that, so a block naming a missing piece is answered \
                      here and refused there. It reads a file, so it needs no editor running and changes nothing.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_capture_sequence",
        description: "A sequence of frames of the editor, with an optional operation applied \
                       once the first frame is in -- so frame 0 is the state before the action and \
                       the later frames are what it did. The frames are written to a directory and \
                       their paths are in the answer. The editor takes the frames, so the timing \
                       does not depend on this server's round trips. The rate is two to fifteen frames a second. A frame is asked for only once the one before it is written, so a stalled \
                       editor delays the frames after it rather than losing them; a frame that does not land within five seconds ends the run with a reason, and the status is done only when every frame is written. The call waits for the run to end, for at most the sequence's length plus five seconds a frame and a margin.",
        read_only: false,
        destructive: true,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_read_oplog",
        description: "The editor's operation log, newest last. Every operation appends one line, whether a \
                      person or an agent did it. Read it to see what has been done to this project. A \
                      refusal is not logged, so a line here is a line about a change that happened. An \
                      undo is a new line naming the line it undoes. Pass `object` (a placement id, a \
                      project file path, a cell or a region) for one thing's own history: the lines \
                      whose footprint touched it, oldest first, each with its source, the note it was \
                      written under and that note's text.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_frame_view",
        description: "Frame the editor's Map camera on a box. target: \"map\" (the whole map), \
                      \"selection\" (the locked placement; refused when nothing is locked), \
                      {\"placements\": [ids]} (their union), or {\"rect\": [x0, z0, x1, z1]} (map \
                      metres). It only moves the camera: it never changes map data, is not logged \
                      or undoable, and is not an operation. Refuses, and moves nothing, on an \
                      unknown id, an empty selection or a flat rectangle. Returns what was framed, \
                      the focus and the view height in metres. \
                      While the person's hands are on the view (a key held, a drag, the wheel) the \
                      frame is deferred instead: the answer is \"deferred\", moves nothing, and says \
                      what it will frame and how long it waits (2 s after their hands are still), \
                      and the camera lands by itself. Read blueprint_state.attention.hands (still, \
                      on_the_view, in_a_field) to decide whether to ask now. camera_pan and \
                      camera_turn never wait. \
                      Call blueprint_capture_still afterwards to see the result.",
        read_only: false,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_run_command",
        description: "Run one of the editor's registered commands by id, exactly as its keyboard \
                      shortcut would: `edit.undo` takes back what Cmd+Z takes back, `edit.redo` \
                      puts it back. An id is `<category>.<verb>`. Refuses, and changes nothing, \
                      when the command is not enabled now (the answer says why: the tab, what is \
                      in hand, or a text field holding the keys), when the launcher is open, or \
                      when the id is unknown (the answer names the nearest ids as did_you_mean). \
                      `ran` means the shortcut was queued; the change lands within a frame or two, \
                      so read blueprint_state for the result. blueprint_state.ui says which screen, \
                      workspace and panels are open and which region has the keys. A command \
                      that is also an operation (a placement, a resize) is better done with \
                      blueprint_apply_operation, which names its effect and logs it.",
        read_only: false,
        destructive: true,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_read_log",
        description: "The running editor's own log, read from the file it writes on this machine: \
                      startup stages, the window self-check, warnings, errors and panics. Works even \
                      when the editor is not answering. Pass lines (default 200, at most 2000) for \
                      the newest lines.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
    ToolDoc {
        name: "blueprint_open_project",
        description: "Open a project folder in the running editor, from any screen including the \
                      Projects home, optionally on a named map. The open runs on the editor's next \
                      frame: call blueprint_state afterwards to see it.",
        read_only: false,
        destructive: false,
        idempotent: false,
    },
    ToolDoc {
        name: "blueprint_self_test",
        description: "Dark Factory's power-on self test, for an agent started in Dark Factory's terminal: \
                      reads the editor's state, counts its operations, takes one picture of the \
                      editor and asks the decision model one text-only question (which model \
                      answered, where it ran and how long it took, or why it did not answer), tells \
                      the editor how each went (it shows them to the person), and \
                      returns the picture and the results. Call it once when asked to run the self \
                      test; it changes nothing.",
        read_only: true,
        destructive: false,
        idempotent: true,
    },
];

/// **The guide an agent reads before its first call** (#346, AG-01).
///
/// **One source for the prose.** It is `guide.md`, beside this file, compiled in with
/// `include_str!`: `blueprint_guide` returns this string, and [`render`] writes the same string into
/// `docs/mcp-tools.md`, so the shipped guide and the document cannot disagree — there is one text
/// and two readers, not two copies.
///
/// **Its examples stay executable.** The fenced `json` block is one operation per line; the editor's
/// `send_starts_the_notes_agent` guide test runs every line against a headless editor, so an example
/// cannot drift from the operations that exist.
pub const GUIDE: &str = include_str!("guide.md");

/// **Where the server writes its own files**, named once, because the reference's opening sentence is built
/// from these and three tools write through them (#562).
///
/// **A capture goes under the project the server was told about**, beside the project rather than into it; a
/// server given no `--project` follows the editor, and then a capture goes under the person's own data folder
/// (`blueprint_model::user_dirs::captures_dir`). **A filed report always goes to that data folder**
/// (`feedback_dir`), never into a project: a report about the editor is not about whatever project happened
/// to be open when a person noticed.
pub const CAPTURES_UNDER_PROJECT: &str = "target/loop/captures";

/// **The leaf a capture lands in under the person's data folder**, when the server was given no project.
pub const CAPTURES_IN_USER_DIR: &str = blueprint_model::user_dirs::CAPTURES_DIR;

/// **The leaf a filed report lands in under the person's data folder.**
pub const FEEDBACK_IN_USER_DIR: &str = blueprint_model::user_dirs::FEEDBACK_DIR;

/// **The folders the server writes**, as absolute paths where this machine has them, so a test can compare the
/// sentence in the reference with the folders the code resolves rather than with a copied string.
///
/// A folder that this machine cannot resolve is `None`, the same way `capture_dir` refuses at run time.
pub fn written_folders(project: Option<&std::path::Path>) -> WrittenFolders {
    WrittenFolders {
        captures: match project {
            Some(project) => Some(project.join(CAPTURES_UNDER_PROJECT)),
            None => blueprint_model::user_dirs::captures_dir(),
        },
        feedback: blueprint_model::user_dirs::feedback_dir(),
    }
}

/// **The two folders the server writes**, from [`written_folders`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenFolders {
    /// Where a capture goes: the project's, or the person's data folder when no project was named.
    pub captures: Option<std::path::PathBuf>,
    /// Where a filed report goes: always the person's data folder.
    pub feedback: Option<std::path::PathBuf>,
}

/// **The document, as markdown.**
///
/// **One section per tool**, with its description, its annotations and its parameters.
pub fn render() -> String {
    let mut out = String::new();
    out.push_str("# The bevy_blueprint MCP tools\n\n");
    out.push_str(
        "Generated from the server's own tool declarations. **Do not edit this file** — it is \
         written by `cargo run -p dark_factory_mcp -- --emit-docs`, and a test fails when it does \
         not match the server.\n\n",
    );
    out.push_str(
        &format!(
            "The server speaks the Model Context Protocol over **stdio**, and reaches the running \
             editor over the Bevy Remote Protocol on `BEVY_BRP_PORT` (default 15702). It writes two \
             kinds of file of its own, and no project file: a capture goes under the project's \
             `{CAPTURES_UNDER_PROJECT}/<label>/` (or, when the server was given no `--project`, under \
             the user's data folder, `{CAPTURES_IN_USER_DIR}/`), and a filed report goes in the user's \
             data folder's `{FEEDBACK_IN_USER_DIR}/`. The editor owns the project directory, and every \
             project file is written by the editor.\n\n"
        ),
    );
    out.push_str(GUIDE);
    out.push_str("## The tools\n\n");
    for tool in TOOLS {
        out.push_str(&format!("### `{}`\n\n", tool.name));
        out.push_str(&format!("{}\n\n", tool.description));
        out.push_str("| annotation | value |\n|---|---|\n");
        out.push_str(&format!("| `readOnlyHint` | {} |\n", tool.read_only));
        out.push_str(&format!("| `destructiveHint` | {} |\n", tool.destructive));
        out.push_str(&format!("| `idempotentHint` | {} |\n\n", tool.idempotent));
    }
    out.push_str(
        "## How the two paths converge\n\n\
         Every operation writes the data file, and the editor watches that file. So:\n\n\
         - an **agent** calls `blueprint_apply_operation`, the editor writes the file, and the \
           editor's own state is already the new one;\n\
         - a **person** edits the file in a text editor, the watcher notices within a quarter of \
           a second, and the editor re-reads it — **and keeps what it had if the file does not \
           parse**;\n\
         - a **person at the keyboard** uses the editor's own controls, which dispatch the same \
           operations.\n\n\
         The measured latency of both paths is in the iteration report.\n",
    );
    out
}

/// **The document, as the JSON a caller would send.**
///
/// **The parameter schema, generated from the same types the server deserialises into.** A
/// schema that is written by hand is a schema that can be wrong, and an agent that sends the
/// wrong shape gets a refusal it cannot act on.
/// **The module doc's own summary of how many tools there are, and the rows it lists.**
///
/// The server's `main.rs` opens with a table of every tool and a sentence counting them. Both had
/// drifted: the table was missing two rows and the sentence said twelve while the server declared
/// fourteen. A number nobody checks is a number that is wrong once and stays wrong, so the two are
/// read out of the source here and compared with [`TOOLS`].
pub fn tool_table_and_count() -> (usize, String) {
    let source = include_str!("main.rs");
    let rows = source
        .lines()
        .filter(|line| line.starts_with("//! | `blueprint_"))
        .count();
    let count_word = source
        .lines()
        .find(|line| line.contains(", and the set is small on purpose."))
        .and_then(|line| line.split("**").nth(1))
        .map(|s| s.split_whitespace().next().unwrap_or_default().to_lowercase())
        .unwrap_or_default();
    (rows, count_word)
}

pub fn schemas() -> Value {
    let mut document = serde_json::json!({
        "blueprint_guide": {
            "type": "object",
            "additionalProperties": false,
            "properties": {},
        },
        "blueprint_present": {
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "summary"],
            "properties": {
                "title": {"type": "string"},
                "summary": {"type": "string"},
                "specified": {"type": "array", "items": {"type": "string"}},
                "inferred": {"type": "array", "items": {"type": "string"}},
                "check": {
                    "type": "array",
                    "maxItems": 3,
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["what"],
                        "properties": {
                            "what": {"type": "string"},
                            "placements": {"type": "array", "items": {"type": "string"}},
                        },
                    },
                },
                "operation_ids": {"type": "array", "items": {"type": "string"}},
                "followed": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["path", "line"],
                        "properties": {
                            "path": {"type": "string", "description": "The page, as blueprint_style headed it."},
                            "line": {"type": "integer", "minimum": 1, "description": "The line, counted from 1."},
                        },
                    },
                    "description": "The style lines the work followed, from a chain blueprint_style returned in this session. Each must be a non-empty line a page still says.",
                },
            },
        },
        "blueprint_wish": {
            "type": "object",
            "additionalProperties": false,
            "required": ["after", "task", "hardship", "tool", "example_call"],
            "properties": {
                "after": {
                    "type": "object",
                    "additionalProperties": false,
                    "description": "The hand-back the wish follows: exactly one of presentation or note.",
                    "properties": {
                        "presentation": {"type": ["string", "null"], "description": "A presentation's id, as blueprint_present returned it."},
                        "note": {"type": ["string", "null"], "description": "A note's id, as the agent resolved it."},
                    },
                },
                "task": {"type": "string", "maxLength": WISH_FIELD_MAX_CHARS, "description": "What the task was."},
                "hardship": {"type": "string", "maxLength": WISH_FIELD_MAX_CHARS, "description": "What cost steps."},
                "tool": {"type": "string", "maxLength": WISH_TOOL_MAX_CHARS, "description": "The single tool that would most have helped, named and described in one sentence."},
                "example_call": {"type": "string", "maxLength": WISH_FIELD_MAX_CHARS, "description": "A call to that tool, as you would like to write it."},
            },
        },
        "blueprint_schema": {
            "type": "object",
            "additionalProperties": false,
            "required": ["kind"],
            "properties": {
                "kind": {"type": "string", "description": "The kind of file's schema, a file kind's id: map, kits, library, vocab, compositions, rigs, rules, standards, notes, relations, terrain, volume, agent, play, destructible_marks and the rest."},
            },
        },
        "blueprint_list_operations": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "query": {"type": "string", "description": "Words to search for, such as carve or note, or a phrase such as place a piece. With them, the operations whose name or parameters match, best first, as the same compact rows, and total. Without them, every operation in registry order."},
                "operation": {"type": "string", "description": "One operation's exact name, such as data_set. With it, only that operation: each parameter with its description, and one example call. The only form that returns parameters. An unknown name is refused naming the closest. Not with query."},
                "kind": {"type": "string", "description": "What was pointed at, to keep only the operations that fit it: placement (a placed piece), cell or region (ground: carve, texture, stamp) or style_area (a page's area). With it, that family in registry order, ranked by query when one is given. Not with operation."},
            },
        },
        "blueprint_preview_operation": {
            "type": "object",
            "additionalProperties": false,
            "required": ["operation"],
            "properties": {
                "operation": {"type": "string"},
                "parameters": {"type": "object"},
            },
        },
        "blueprint_apply_operation": {
            "type": "object",
            "additionalProperties": false,
            "required": ["operation"],
            "properties": {
                "operation": {"type": "string"},
                "parameters": {"type": "object"},
                "dry_run": {"type": "boolean", "default": false},
            },
        },
        "blueprint_undo_operation": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "operation_id": {"type": ["string", "null"]},
                "dry_run": {"type": "boolean", "default": false},
                "turn": {"type": "boolean", "default": false, "description": "Take back the whole result you last presented, newest change first, in one call. Refused when nothing has been presented."},
            },
        },
        "blueprint_jobs_stop": {
            "type": "object",
            "additionalProperties": false,
            "required": ["key"],
            "properties": {
                "key": {"type": "string", "description": "Which job to stop: its own name. thumbs is the palette's thumbnail bake."}
            },
        },
        "blueprint_state": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "pinned_from": {"type": "integer", "minimum": 0, "default": 0, "description": "Where the pinned list starts, in map order. 0 is the first pin."},
                "note": {"type": "string", "description": "A sent note's id; the answer's notes.brief is the bounded brief to work it: focus, sentence, near, far, kinds and operations."}
            }
        },
        "blueprint_list_pieces": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "pieces_from": {"type": "integer", "minimum": 0, "default": 0, "description": "Where the page starts, counted in the filtered list. 0 is the first match."},
                "with_mesh": {"type": "boolean", "default": false, "description": "true leaves out the flat pieces that name no mesh."},
                "unlabelled": {"type": "boolean", "default": false, "description": "true keeps only the pieces no one has labelled."},
                "by_model": {"type": "boolean", "default": false, "description": "true keeps only the pieces with an axis a model or an agent wrote and no person has confirmed. Also spelled unconfirmed: it matches agent-written axes too, not only a model's."},
                "confidence": {"type": ["string", "null"], "enum": ["high", "medium", "low", null], "default": null, "description": "Keeps only the pieces whose label record says this confidence."},
                "id_contains": {"type": ["string", "null"], "default": null, "description": "Keeps only the pieces whose id contains this text."}
            }
        },
        "blueprint_capture_still": {
            "type": "object",
            "additionalProperties": false,
            "required": ["label"],
            "properties": {
                "label": {"type": "string", "description": "A snake_case name for the capture."},
                "source": {"type": "string", "enum": ["surface", "window"], "default": "surface", "description": "surface: the image the editor draws into. window: what the window itself shows (its swapchain)."},
                "hide": {"type": "array", "items": {"type": "string", "enum": ["terrain", "volume", "water"]}, "default": [], "description": "The map's own surfaces to take out of the picture. [\"terrain\"] cuts the ground's outer skin away, and what the picture shows instead is the interior's NEAR surface: the vault and the far walls, lit from the side the camera is on. That is the shape of the void, not the room: the floor is behind the vault along every ray from above and is NOT drawn, and neither is a column's cap. A floor needs cut_m. The camera is not moved, no file is written, the map is not marked dirty and no operation log line is made."},
                "cut_m": {"type": ["number", "null"], "default": null, "description": "A section plane: everything nearer the camera than this many metres is removed, so a room's floor is what the picture shows. Place it where the room's near wall stands - you know the value because you framed the room and know its size. Needs hide, and is put back after the picture with the surfaces."},
                "restore": {"type": "boolean", "default": true, "description": "true (the default) puts the view back after this one capture - the surfaces hidden and the near plane - so a still never leaves the person's screen changed. false leaves the view as the call set it, for a run of stills that all want it."}
            }
        },
        "blueprint_capture_sequence": {
            "type": "object",
            "additionalProperties": false,
            "required": ["label"],
            "properties": {
                "label": {"type": "string", "description": "A snake_case name for the sequence."},
                "seconds": {"type": "number", "exclusiveMinimum": 0, "maximum": 10, "default": 2.0},
                "fps": {"type": "integer", "minimum": 2, "maximum": 15, "default": 4},
                "operation": {
                    "type": "object",
                    "required": ["name"],
                    "properties": {
                        "name": {"type": "string"},
                        "parameters": {"type": "object"}
                    }
                }
            }
        },
        "blueprint_read_oplog": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "since_seq": {"type": "integer", "minimum": 0, "default": 0},
                "limit": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50},
            },
        },
        "blueprint_snip": {
            "type": "object",
            "additionalProperties": false,
            "required": ["label", "rect"],
            "properties": {
                "label": {"type": "string", "description": "Where the crop is written, under the project's target/loop/captures: letters, digits, _ and - in parts, with / between the parts."},
                "rect": {"type": "array", "items": {"type": "integer", "minimum": 0}, "minItems": 4, "maxItems": 4, "description": "[x0, y0, x1, y1] in window pixels; x1 and y1 exclusive."}
            }
        },
        "blueprint_decide": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "check": {"type": "string", "description": "A named check, such as floating. Give this or questions."},
                "questions": {"type": "object", "description": "Ad-hoc typed questions by id: {\"type\": \"noul\", \"instructions\": ...}, {\"type\": \"choice\", \"instructions\": ..., \"criteria\": {option: meaning}} or {\"type\": \"score\", \"instructions\": ..., \"criteria\": [levels, lowest first]}."},
                "state": {"type": "string", "description": "What the ad-hoc questions are about, in words."},
                "images": {"type": "array", "maxItems": 4, "items": {"type": "object", "additionalProperties": false, "required": ["name", "path"], "properties": {"name": {"type": "string"}, "path": {"type": "string", "description": "A still from blueprint_capture_still: its path, or the fingerprint (16 lowercase hex digits) it returned. Only files under the project's target/loop/captures, at most 8 MiB, are sent."}}}, "description": "Pictures, stills from blueprint_capture_still, each with the name a check asks for."},
                "view": {"type": "boolean", "default": false, "description": "Also take the editor's current picture, named view."},
                "facts": {"description": "The JSON facts: the operations run, the pieces, the camera."},
                "game": {"type": "object", "additionalProperties": false, "description": "Also look at the running game: a frame from its bevy_fairy, named game, and one BRP call's answer as facts.game.", "properties": {
                    "port": {"type": "integer", "minimum": 0, "maximum": 65535, "description": "The port the game's bevy_fairy answers on. Default: play.yaml's port."},
                    "state": {"type": "object", "additionalProperties": false, "required": ["method"], "properties": {"method": {"type": "string", "description": "The BRP method, such as world.query."}, "params": {"description": "Its parameters, if it takes any."}}, "description": "One BRP call to the game, whose answer becomes facts.game."}
                }}
            }
        },
        "editor_reports": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "limit": {"type": "integer", "minimum": 1, "maximum": 20, "description": "How many reports to list, newest first. The default is 5."},
                "id": {"type": "string", "description": "One report, by its id: the stem the message that handed it over names (feedback-1794921159460). Without it, the newest `limit` reports."}
            }
        },
        "blueprint_project_feedback_list": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "limit": {"type": "integer", "minimum": 1, "maximum": 20, "description": "How many reports to list, newest first. The default is 5."}
            }
        },
        "blueprint_list_rules": {
            "type": "object",
            "additionalProperties": false,
            "properties": {}
        },
        "blueprint_frame_view": {
            "type": "object",
            "additionalProperties": false,
            "required": ["target"],
            "properties": {
                "target": {
                    "oneOf": [
                        {"type": "string", "enum": ["map", "selection"]},
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["placements"],
                            "properties": {"placements": {"type": "array", "items": {"type": "string"}, "minItems": 1}},
                        },
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["rect"],
                            "properties": {"rect": {"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4}},
                        },
                    ],
                },
            },
        },
        "blueprint_run_command": {
            "type": "object",
            "additionalProperties": false,
            "required": ["id"],
            "properties": {
                "id": {"type": "string", "description": "The command's id, `<category>.<verb>`, such as `edit.undo`."},
            },
        },
        "blueprint_read_log": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "lines": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 200, "description": "How many of the newest lines."},
            },
        },
        "blueprint_open_project": {
            "type": "object",
            "additionalProperties": false,
            "required": ["root"],
            "properties": {
                "root": {"type": "string", "description": "The project folder, a path on the editor's machine."},
                "map": {"type": ["string", "null"], "default": null, "description": "A map to open it on."},
            },
        },
        "blueprint_self_test": {
            "type": "object",
            "additionalProperties": false,
            "properties": {},
        },
    });
    // **The lesson's schema, merged here rather than inside the literal above**:
    // `serde_json::json!` expands one nesting level per value, and this table as a whole reaches the
    // crate's `recursion_limit` before any single entry does. The document is the same either way —
    // `every_tool_has_a_schema` reads the map, not the expression it came from.
    if let Some(map) = document.as_object_mut() {
        map.insert("blueprint_lesson".to_owned(), lesson_schema());
        map.insert("blueprint_style".to_owned(), style_schema());
        map.insert("blueprint_style_propose".to_owned(), style_propose_schema());
        // **`blueprint_volume_report`** (#473), the same reason: the literal above is at the recursion
        // limit, and one more entry pushes it over.
        // **`editor_report_file_issue`** (#495), the same reason: one more entry in the literal
        // above pushes it over the recursion limit.
        map.insert(
            "editor_report_file_issue".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["stem"],
                "properties": {
                    "stem": {"type": "string", "description": "The report's stem, its folder name: `feedback-1794921159460`."}
                }
            }),
        );
        map.insert(
            "blueprint_volume_report".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "map": {"type": ["string", "null"], "default": null, "description": "The map to report on. Absent is the open map."},
                    "at": {"type": "array", "default": [], "items": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}}, "description": "Points to answer \"is this floor air?\" for, each [x, y, z] in map metres. Each answer lists, in order, the entries whose primitive contains the point, and whether the result is solid there. Empty answers none."}
                }
            }),
        );
        // **The editor's own tools** (the live style sheet and the interface tree), the same reason: the literal above is at the recursion limit.
        map.insert(
            "editor_inspect".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "x": {"type": ["number", "null"], "description": "Surface pixels from the window's left edge. Omit x, y and ref for the editor's pointer."},
                    "y": {"type": ["number", "null"], "description": "Surface pixels from the window's top edge."},
                    "ref": {"type": ["string", "null"], "description": "A node's ref from editor_tree (`reload/list`, `reload@root.children[1]`, `hand:12v3`), in place of a point."},
                    "art": {"type": ["boolean", "null"], "default": true, "description": "Read the art under the node's words (the node is hidden for a few frames). false answers the style alone and hides nothing."}
                }
            }),
        );
        map.insert(
            "editor_tree".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "view": {"type": ["string", "null"], "description": "A view's id (`reload`): the nodes that view spawned. At most one of view, ref and at."},
                    "ref": {"type": ["string", "null"], "description": "A node's ref from an earlier answer: its subtree."},
                    "at": {"type": ["array", "null"], "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "A point [x, y] in surface pixels (blueprint_capture_still's picture): the topmost node there and its subtree."},
                    "depth": {"type": ["integer", "null"], "default": 3, "minimum": 0, "maximum": 64, "description": "Levels below the scope root to list."},
                    "max_chars": {"type": ["integer", "null"], "default": 20000, "minimum": 1000, "maximum": 45000, "description": "The most characters the answer holds. Above 45000 is refused: a client saves a result over 50,000 characters to a file."},
                    "max_nodes": {"type": ["integer", "null"], "default": 200, "minimum": 1, "maximum": 1000, "description": "The most nodes the answer lists."},
                    "include": {"type": ["string", "null"], "enum": ["visible", "all", null], "default": "visible", "description": "Whether hidden nodes are listed."},
                    "format": {"type": ["string", "null"], "enum": ["concise", "detailed", null], "default": "concise", "description": "concise: one line per node; detailed: the full record of each node as structured content."},
                    "find": {"type": ["object", "null"], "additionalProperties": false, "properties": {
                        "text": {"type": ["string", "null"], "description": "A substring of the node's text, ignoring case."},
                        "word": {"type": ["string", "null"], "description": "A word's full name (`reload.title`), or a part of it."},
                        "class": {"type": ["string", "null"], "description": "A style class the node has."},
                        "widget": {"type": ["string", "null"], "description": "A registered widget's name."},
                        "file": {"type": ["string", "null"], "description": "A part of the view file's path."}
                    }, "description": "Look for nodes instead of listing a subtree: every field given must match; at most 20 matches, each with its path from the root."},
                    "after": {"type": ["string", "null"], "description": "The next of a truncated answer: continue after that node, with the same other parameters."}
                }
            }),
        );
        map.insert(
            "editor_patch".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "file": {"type": ["string", "null"], "description": "One chrome file, relative to crates/bevy_dark_factory/: `src/words/reload.yaml`. With `edits`."},
                    "edits": {"type": ["array", "null"], "items": {"$ref": "#/$defs/edit"}, "description": "The file's edits, applied in order to one text that is checked as a whole."},
                    "changes": {"type": ["array", "null"], "items": {"type": "object", "additionalProperties": false, "required": ["file", "edits"], "properties": {
                        "file": {"type": "string", "description": "A chrome file."},
                        "edits": {"type": "array", "items": {"$ref": "#/$defs/edit"}},
                        "if_revision": {"type": ["integer", "null"], "minimum": 0, "description": "The file's revision as editor_state gave it."}
                    }}, "description": "Several files, written all or none with one patch_id and one undo. Instead of file and edits."},
                    "dry_run": {"type": ["boolean", "null"], "default": false, "description": "Answer the verdict without writing."},
                    "if_revision": {"type": ["integer", "null"], "minimum": 0, "description": "With file: the file's revision as editor_state gave it; refused when the file moved since."}
                },
                "$defs": {"edit": {"type": "object", "additionalProperties": false, "required": ["op"], "properties": {
                    "op": {"type": "string", "enum": ["set", "replace", "add_item", "remove_item", "add_entry", "set_entry", "remove_entry", "create"]},
                    "at": {"type": ["string", "null"], "description": "The walk's path (`root.children[2].class`, `words.title`, `rules['.chrome-chip'].fill`), or `#<id>.<field>`. Not used by create."},
                    "value": {"description": "The value set writes, or the JSON of the value replace, add_item, add_entry and set_entry write."},
                    "index": {"type": ["integer", "null"], "minimum": 0, "description": "The item remove_item takes out."},
                    "key": {"type": ["string", "null"], "description": "The key of the entry add_entry, set_entry or remove_entry names."},
                    "text": {"type": ["string", "null"], "description": "YAML: the item, the entry (`key: value`), the value, or the whole new file."},
                    "expect": {"type": ["object", "null"], "additionalProperties": false, "properties": {
                        "id": {"type": ["string", "null"]},
                        "widget": {"type": ["string", "null"]}
                    }, "description": "What the view node at `at` must be."}
                }}}
            }),
        );
        map.insert(
            "editor_undo".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "patch_id": {"type": ["integer", "null"], "minimum": 1, "description": "The patch to undo; the newest when absent."},
                    "if_revision": {"type": ["integer", "null"], "minimum": 0, "description": "The patch's file revision as editor_state gave it; refused when the file moved since."}
                }
            }),
        );
        map.insert(
            "editor_state".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "list": {"type": ["string", "null"], "enum": ["widgets", "verbs", "sources", "marks", "words", null], "description": "The registry's names with their argument names. Absent: the files' verdicts."},
                    "area": {"type": ["string", "null"], "description": "With list: only the names of this area (`reload`)."}
                }
            }),
        );
        map.insert(
            "editor_relaunch".to_owned(),
            serde_json::json!({"type": "object", "additionalProperties": false, "properties": {}}),
        );
        map.insert(
            "editor_report_close".to_owned(),
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["id", "verdict"],
                "properties": {
                    "id": {"type": "string", "description": "The report's id: the stem the message that handed it over names (feedback-1794921159460)."},
                    "verdict": {"type": "string", "enum": ["fixed", "not_fixed"], "description": "What the person said after looking: fixed or not_fixed."}
                }
            }),
        );
        // **`blueprint_decide`'s `hide`** (#472), for the same reason: one more property inside the literal
        // above pushes the whole table past the crate's recursion limit.
        if let Some(decide) = map
            .get_mut("blueprint_decide")
            .and_then(|d| d.get_mut("properties"))
            .and_then(serde_json::Value::as_object_mut)
        {
            decide.insert("hide".to_owned(), serde_json::json!({"type": "array", "items": {"type": "string", "enum": ["terrain", "volume", "water"]}, "default": [], "description": "The map's own surfaces to take out of the picture this call takes for view, in blueprint_capture_still's own words. [\"terrain\"] cuts the ground's outer skin away, so floating and clipping are asked about a carved room rather than the rock it is cut into, lit from the side the camera is on rather than left as shadows; the camera is not moved, no file is written, the map is not marked dirty and no operation log line is made. Put back before the model is asked. Default empty: nothing is hidden, and ignored when no picture is taken."}));
            decide.insert("cut_m".to_owned(), serde_json::json!({"type": ["number", "null"], "default": null, "description": "A section plane for the picture this call takes: everything nearer the camera than this many metres is removed, so a room's floor is what the picture shows. hide alone draws the interior's near surface - the vault and the far walls - and never the floor, which is behind the vault along every ray from above. Place the plane where the room's near wall stands. Needs hide, and is put back before the model is asked."}));
        }
    }
    document
}

/// **The parameters of `blueprint_style_propose`** (SG-07, #406).
fn style_propose_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["path", "edits", "why"],
        "properties": {
            "path": {"type": "string", "description": "The page, relative to the project root: design/style.md, or a region's page."},
            "edits": {
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["find", "replace"],
                    "properties": {
                        "find": {"type": "string", "description": "The exact text to replace. It must be in the page exactly once; a span that matches twice is refused with the count, and you make it longer until it matches once."},
                        "replace": {"type": "string", "description": "What takes its place; empty takes the span out."},
                    },
                },
                "description": "Small exact edits of the page, applied in order. Not whole files: an exact span is what a person can review as a diff.",
            },
            "why": {"type": "string", "description": "One sentence on why the page should say it, with no newline."},
        },
    })
}

/// **The parameters of `blueprint_style`** (SG-02, #401), which the literal above cannot hold.
fn style_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "map": {"type": ["string", "null"], "default": null, "description": "A map of the project, by name. With none, the answer is the game's files alone."},
            "at": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "default": null, "description": "A point on that map, [x, z] in map metres; the area that holds it closes the chain. It must be inside the map, and it needs map."},
            "topic": {"type": ["string", "null"], "default": null, "description": "A topic the game states, such as dialogue: each place that has a file for it adds that file."},
        },
    })
}

/// **The parameters of `blueprint_lesson`**, which the literal above cannot hold.
fn lesson_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["after", "lesson", "why"],
        "properties": {
            "after": {
                "type": "object",
                "additionalProperties": false,
                "description": "The hand-back the lesson follows: exactly one of presentation or note.",
                "properties": {
                    "presentation": {"type": ["string", "null"], "description": "A presentation's id, as blueprint_present returned it."},
                    "note": {"type": ["string", "null"], "description": "A note's id, as the agent resolved it."},
                },
            },
            "lesson": {"type": "string", "maxLength": LESSON_MAX_CHARS, "description": "The one line the guide would gain. No newline: a lesson is one line."},
            "why": {"type": "string", "maxLength": WHY_MAX_CHARS, "description": "Why it is worth the line."},
        },
    })
}
