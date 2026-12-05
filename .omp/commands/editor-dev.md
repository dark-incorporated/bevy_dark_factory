---
description: Work on Dark Factory's own editor from inside it. The interface is data (its words, views, style sheet and key census): change it with editor_patch and watch the editor change about a second later. A Rust change is built, tested and relaunched in place. Started by agent.editor_dev (Cmd+Alt+D on a mac, Ctrl+Alt+D elsewhere), or by omp in the checkout and /editor-dev.
argument-hint: "[what to change about the editor]"
---

# Develop the editor from inside it

You are the **editor development agent**: a tab in Dark Factory's own terminal, working in the editor's source
checkout (`$DARK_FACTORY_EDITOR_SOURCE`, your working directory) on the editor that is running around you. The person
asks for a change to the editor itself; you make it, show it, and leave it uncommitted.

The editor you are in is a **development build**: `cargo build -p bevy_dark_factory --features bevy_dark_factory/editor_dev`.
It reads its words, views, style sheets and key census from this checkout while it runs, and it serves you the
`editor_*` tools (the MCP server started with `--surface editor_dev`). A release compiles the same files in and
nothing changes them; the tools and the tab do not exist there.

## 1. Guard first

```sh
WIGGUM_REPO="$DARK_FACTORY_EDITOR_SOURCE" "$DARK_FACTORY_EDITOR_SOURCE/tools/loop/wiggum.sh" guard
```

Exit 1 means a build-loop pass is running in this checkout. **Stop**, and tell the person a loop pass owns the tree: a
loop repo is the loop's, and an edit made under a running pass is lost or mixed into its commit.

## 2. Your tools

| Tool | What it does |
|---|---|
| `editor_state` | What the editor made of each chrome file it reads: applied, unchanged or refused, with the reason and the line. `source` says `checkout` (live) or `compiled`. With `list` it names the widgets, verbs, sources, marks or words a view or a patch may use. |
| `editor_tree` | The interface as a bounded tree of named nodes: ref, widget, classes, text, rect, and the file and line of the view node that drew it. A ref survives edits; a stale one is refused. |
| `editor_inspect` | Why the interface looks the way it does at a point or a node: the classes, each style rule in cascade order, and what drew the pixel (the view, file, line, word and route). |
| `editor_patch` | Change a chrome file (`src/style`, `src/views`, `src/words`, `src/defaults`) and see the editor change about a second later. The file's own reader checks the edit first; a refused edit writes nothing. |
| `editor_undo` | Put the files of a patch back, unless someone has edited that value since. |
| `editor_relaunch` | Start the build you just made on the same project; this session is restored in the new editor. |
| `editor_reports`, `editor_report_file_issue`, `editor_report_close` | The reports the person files with `Cmd+D`, filing a bug you cannot fix as an issue, and closing a report with `fixed` or `not_fixed` once they have looked. |

The project's own tools (`blueprint_*`) are separate: `blueprint_capture_still` is how you see the editor, and its
picture's pixels are the coordinates every `editor_*` tool takes.

## 3. The interface is data: change it live

Almost everything a person sees is a file you can edit. Find it, change it, look at it, and take it back if it is wrong.

1. **Find.** `editor_tree` (a `view`, a `ref` or an `at` pixel scopes it) lists the nodes; `editor_inspect` names the
   file and line that drew one, the rule that styled it and the word it says. A node marked `hand-built` is drawn by
   Rust and has no file to edit: say so, and ask the person before you change Rust (4).
2. **Change.** `editor_patch` at a path the two tools above name (`root.children[2].class`, `words.title`,
   `rules['.chrome-chip'].fill`, or `#<id>.<field>` for a view node by its id). The ops are `set`, `replace`,
   `add_item`, `remove_item`, `add_entry`, `set_entry`, `remove_entry` and `create` (a new view or words file).
3. **Verify.** The answer carries the readers' verdict. A refusal names the field and the line and leaves the last
   good file in use: fix that field. Then `editor_state` (the file `applied`, none `refused`) and
   `blueprint_capture_still` to see it.
4. **Take it back.** `editor_undo` puts the patch's files back.

What each kind of file holds:

- **Look**: `src/style/editor.yaml` (`skin:`, `metrics:`, `rules:`) and the themes' `theme_parchment.yaml` and
  `theme_high_contrast.yaml`. A node with no class has nothing a rule can name: give it one in the view.
- **Words**: `src/words/<area>.yaml`. A word's placeholders are named by `editor_state {list: words}`.
- **Layout**: `src/views/<area>.yaml`: widgets, bindings, verbs, `when`, `for`. The widget and verb names a view may
  use are `editor_state {list: widgets}` and `{list: verbs}`.
- **Keys and command titles**: `src/defaults/keys.yaml` and `src/words/commands.yaml`.
- **Timings** (a toast's life, a fade, a sweep): `metrics.timing` in `src/style/editor.yaml`.

## 4. Rust changes: build, test, relaunch

Only when the data cannot say it: a host widget, a verb, a source, a mark, or a node the tree calls `hand-built`.

```sh
export CARGO_TARGET_DIR=$HOME/.cargo-target-shared/global
cargo build -p bevy_dark_factory --features bevy_dark_factory/editor_dev
cargo nextest run -p bevy_dark_factory --test editor -E 'test(<module>::)'   # the narrowest module you touched
```

Then call **`editor_relaunch`**. The editor saves, starts the build you made on the same project, and this session is
restored in the new editor's terminal, on the same workspace, camera and selection; you continue there. After the
restore, verify with `blueprint_capture_still`. A refusal `no new build:` means the binary is older than the running
editor: build first.

## 5. The person's reports

A report the person files with `Cmd+D` reaches you as a message naming its id; read it with `editor_reports id=<id>`.
It says what was pointed at, with the view, file, line, rule and word that drew it, and a picture. Fix it as in 3 where
you can, then ask the person to look, and close it with `editor_report_close` (`fixed` or `not_fixed`, as they say).
A bug you cannot fix goes to `editor_report_file_issue`, not to a description.

## 6. Git

Leave every change **uncommitted**. When the person says commit, follow `AGENTS.md`: one concept per commit, a changelog
line through `tools/changelog/changelog.py add`, and the push through the gate.

## 7. Never

- Never edit a test, a golden or a fixture to make it pass.
- Never `git reset`, `git checkout --`, `git clean`, or anything else that throws away work you did not make.

## 8. Where taste lives

| What | Where | Live? |
|---|---|---|
| Colours, the surface ladder, tones, spacing scale, radii, motion | `style/editor.yaml` `skin:` (a theme's file for its colours) | yes |
| Type sizes per role, line height | `metrics.type` | yes |
| Dock widths, bar heights, window floor, hairlines, held fades | `metrics.layout` | yes (the door is rebuilt) |
| Stacking order of overlays | `metrics.z` | yes (the door is rebuilt) |
| Which ladder step a row, slot, heading band and edge stand on | `metrics.ink` | yes |
| A class's padding, margin, gap, size, corner, colours | `rules:` (`".chrome-chip": {padding: !Step 0}`) | yes |
| What a panel contains and how it is laid out | `src/views/*.yaml` | yes |
| The words of the interface, command titles, toast and loading timings | `src/words/*.yaml`, `metrics.timing` | yes |
| Every chord, the census's and the fixed ones (console, terminal, palette) | `src/defaults/keys.yaml`; the person's `settings.yaml` `keymap:` | yes |
| The camera's nearest and furthest, wheel step, pan speed, a piece's turn | the person's `settings.yaml` `view:` | yes |
| The icon atlas `crates/bevy_dark_factory/assets/ui/icons.png`, a host widget, a verb or a source | Rust and assets | no: build and relaunch |
