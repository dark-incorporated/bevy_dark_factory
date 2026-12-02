# The editor's UI: vision, principles and architecture

Status: owner-directed series, 2026-11-01. The work is tracked by the issue labelled `ui` titled "UI-00: The editor's UI, on bevy_gooey — the series". Every widget the editor needs comes from `bevy_gooey` ([`dark-incorporated/bevy_gooey`](https://github.com/dark-incorporated/bevy_gooey)); a missing widget is a `G-NN` request filed there, never code written here.

## 1. What the UI is for

The Dark Factory is a **mixed-initiative authoring tool**: a person and the Night Shift (the agent) edit one project through the same commands. Horvitz (1999, "Principles of mixed-initiative user interfaces", [10.1145/302979.303030](https://doi.org/10.1145/302979.303030)) asks that an agent add genuine value over direct manipulation, reason about the uncertainty of the user's goal, and time its interruptions to the user's attention. *Procedural Content Generation in Games*, chapter 11, makes the same case for content creation: the human steers, the generator proposes, and both see the same artefact.

So the UI has three jobs:

1. Let a person author a map, a kit or a rig quickly, with the keyboard or the pointer.
2. Show what the Night Shift is doing, let the person stop, correct or undo it, and say why it did it.
3. Make the project's files the truth: nothing is only in memory, and every setting is a file that can be read, diffed and committed.

At the start of the series (2026-11-01) the UI was hand-built on `bevy_ui` in `crates/bevy_dark_factory/src/` (`chrome.rs` was 3,531 lines, and the crate had 168 raw `Node {` constructions), with `bevy_gooey` an optional feature used only to preview a game's skin. Today the editor has no raw `Node` left outside the viewport surface (`surface.rs`, `view.rs`): `the_editor_keeps_its_raw_nodes_counted` counts them per file, the count may only fall, and it is 0 (UI-99, #260). The series continues with one skin, one command registry and one settings system.

## 2. Principles

Each principle is one rule and its source.

- **P1 One command, many doors.** The menu, the command palette, a shortcut, the toolbar, a context menu and MCP all dispatch one registered command. A thing that can be clicked can be pressed, searched and called by the agent. Sources: [Bevy editor design paradigms](https://bevyengine.github.io/bevy_editor_prototypes/); [VS Code UX guidelines](https://code.visualstudio.com/api/ux-guidelines/overview).
- **P2 Non-overlapping unless the person floats one, non-blocking, non-modal.** Regions do not overlap unless the person has floated one: a dock is Docked, Floating over the room, or Folded to its rail, and a Floating dock is never under half opaque (the sheet's `metrics.layout.float_alpha`, 0.88; a value under 0.5 is refused by name) (UX-43, #765; Blender's region overlap; Harrison et al. 1995, [10.1145/215585.215669](https://doi.org/10.1145/215585.215669)). A card or mark at an object may always overlap. Work goes on while something loads, and a dialog is for a question only the user can answer. An anchored card is the exception the rule names itself: a note's card opens at the note it is about, over the viewport, takes no focus of its own and closes on a press outside (NS-12, #708). Sources: Bevy editor design paradigms; [Blender Human Interface Guidelines](https://developer.blender.org/docs/features/interface/human_interface_guideline/).
- **P3 Every menu option is also a setting in a file, and the files are the truth.** A choice the user makes in the UI is written to the user or project file, and a change to the file shows in the UI live. Source: Bevy editor design paradigms.
- **P4 Novice to expert.** Menus and tooltips show the shortcut, and holding `K` shows a badge on every widget that has a chord, so the pointer user learns the keyboard without leaving the task. ExposeHK tested a held modifier, and the editor holds a letter key (owner, 2026-11-30). Sources: Cockburn, Gutwin, Scarr and Malacria, "Supporting Novice to Expert Transitions in User Interfaces", ACM Computing Surveys 47(2), 2014 ([10.1145/2659796](https://doi.org/10.1145/2659796)); Malacria, Bailly, Harrison, Cockburn and Gutwin, "ExposeHK", CHI 2013 ([10.1145/2470654.2470735](https://doi.org/10.1145/2470654.2470735)).
- **P5 Stable order.** A menu never reorders itself by recent use; recent items live in their own labelled section. Experts rely on position. Sources: Sears and Shneiderman, "Split menus", ACM TOCHI 1994 ([10.1145/174630.174632](https://doi.org/10.1145/174630.174632)); Malacria et al. 2013.
- **P6 Response time.** Under 0.1 s needs no indicator and feels instant. From 1 s, show feedback that something is happening: a looped indicator for 2 to 10 s, a percent-done bar for 10 s or more. A bar moves at constant speed and is never static. Sources: Nielsen Norman Group, "Response Times: The 3 Important Limits"; arXiv [2211.13909](https://arxiv.org/abs/2211.13909) (a constant-speed progress bar is perceived as faster than non-constant ones).
- **P7 A message says what, where, why and how to fix.** It uses the user's own words, names the file and the field, and links the docs. Sources: Czaplicki, "Compiler Errors for Humans" (Elm); Blender Human Interface Guidelines, writing style.
- **P8 Notifications respect attention.** Few, combined when identical, and low-priority progress goes to the status bar. An error that needs action stays until dismissed. Source: VS Code UX guidelines (notifications, status bar). **And an agent's question waits for the person's gesture to end**: while the person is working the view, a hand-back is held rather than put up, and asked on the first frame they are idle. Iqbal and Bailey (2006, [10.1145/1124772.1124882](https://doi.org/10.1145/1124772.1124882)) measured a task interrupted at a random moment as up to 30% longer to resume with up to twice the errors; their 2008 work ([10.1145/1357054.1357070](https://doi.org/10.1145/1357054.1357070)) found scheduling at a breakpoint reduces frustration and reaction time; Horvitz (1999, [10.1145/302979.303030](https://doi.org/10.1145/302979.303030)) states the rule: weigh deferring an action to a time when it is less distracting.
- **P9 Agent work is visible, dismissible, correctable and explained.** The UI says whether an agent is connected and what it is doing, attributes every change to a person or to the Night Shift, offers Undo on it, and has a global switch that pauses agent writes. Sources: Amershi et al., "Guidelines for Human-AI Interaction", CHI 2019 ([10.1145/3290605.3300233](https://doi.org/10.1145/3290605.3300233)): G1 make clear what the system can do, G2 how well, G7 efficient dismissal, G8 efficient correction, G9 scope services when in doubt, G10 explain, G11 make clear why, G17 global controls, G18 notify about changes. **In Look, one cue says it**: the mark that survives the art states one thing at a time, most urgent first — a question the agent is waiting on (`Asks:`, with Answer), writes this pause refused (`Refused:`, with Resume writes and Hide), then what changed (`— Look`). Nothing in it animates, and it is absent when it has nothing to say.
- **P10 One design system.** Every colour, size, spacing and elevation comes from the gooey skin's semantic roles; no widget picks its own. The elevation ladder is measured (adjacent surfaces differ by at least ΔL* 2) and text meets WCAG 2.2. Sources: gooey's `GooeySkin::problems()`; W3C Design Tokens Format Module 2025.10 (primitive, then semantic, then component tokens).
- **P11 Accessible by default.** Everything is reachable by keyboard, focus is always visible, and a target is at least 24 px in compact density (WCAG 2.2 SC 2.5.8) **or is spaced so that a 24 px circle on it touches no other target** (SC 2.5.8's spacing exception), measured by `tests/every_target_is_big_enough_or_spaced.rs`; an exception the owner allows is in `docs/ui/target-allow.yaml` with its reason. Text size, interface size, contrast and reduced motion are settings, and the smallest type's angle in arc minutes at a stated viewing distance is printed under Interface size (Ayama et al. 2007, [10.1007/s10043-007-0048-7](https://doi.org/10.1007/s10043-007-0048-7): 25 arc minutes is the target, and `docs/design/text-roles.md` carries the measure).
- **P12 Developer experience is flow and control.** Fast feedback, no lost work, and an undo for everything. Source: Fagerholm, Ikonen, Kettunen, Munch, Roto and Abrahamsson, "Flow, Intrinsic Motivation, and Developer Experience in Software Engineering" ([10.1007/978-3-319-33515-5_9](https://doi.org/10.1007/978-3-319-33515-5_9)): sense of control and flow predict developers' experience of an IDE.
- **P13 Prose is proportional; keys, ids and columns are monospace.** A sentence meant to be read draws in Fira Sans, and everything else keeps FiraMono, so keycaps, ids, paths, tables, the Inspector's columns and the terminal stay on their grid while a page of sentences stops reading like terminal output. Fira Sans is the same family and the same SIL OFL 1.1 licence as the shipped FiraMono (`crates/bevy_dark_factory/assets/fonts/`, licence text beside the face). Decided on 2026-11-15 as option 2 of `feedback-1794024825941` (*recommend, record, proceed*; the owner may still choose option 1, FiraMono everywhere, or option 3, a setting). The contrast rules (P10, P11) are unchanged. Which texts are prose: "Prose and code" in section 9.

Fukaya et al. (2026, [10.1080/10447318.2026.2632170](https://doi.org/10.1080/10447318.2026.2632170)) propose heuristics for AI asset-generation tools; P9 and the Night Shift panel (UI-60) are checked against them.

## 3. The three screens

```mermaid
flowchart LR
    L[Launcher] -- open project --> D[Loader]
    D -- loaded --> W[Workbench]
    D -- cancel --> L
    W -- close project --> L
    L -- Cmd/Ctrl+, --> S[Settings]
    W -- Cmd/Ctrl+, --> S
```

- **Launcher** (replaces `Screen::Menu` and the kit/map lists of `chooser.rs`): recent projects with name, path, last opened and thumbnail, with a filter; **Open folder…** (the system's chooser), **New project**, Settings, and what is new since the user last opened Blueprint. On a first run it is a welcome with **Open the example**, which the Learn page also has.
- **Loader** (a new `Screen::Loading`): the project open as named stages: read project, kits, measure meshes, thumbnails, family crates, maps. Under 1 s nothing shows; from 1 s a spinner; once the stage count is known and 10 s have passed, a percent-done bar with "N of M: stage". Cancel returns to the launcher and writes nothing. When it ends, a report card lists every refused file with its problem.
- **Workbench** (replaces `Screen::Editor`): where the work happens (section 4). It holds **ten workspaces**, and moving between them is not a screen change: the project, the open map and the selection stay where they are.
- **Settings** is a workbench tab, opened with Cmd/Ctrl+, and from the launcher.

## 4. Workbench anatomy

**Two axes.** Since NV-02 (#379) the editor's navigation is two independent axes, and keeping them
independent is what makes moving around cheap:

- **The workspace** is the *job*: Project, Map, World, Kit, Animation, Sound, Files, Game, Agent, Design. It is
  a fixed list in a fixed order, so `Cmd`/`Ctrl`+`1` is Project today and Project in five releases (`0` is Design).
- **The layout** is *what is on screen*: a `DockLayout` tree, saved per workspace. A divider moved in
  Map is where it was left in Map, and has moved nothing in Kit.

They replaced the **doors**, which welded the two together: the Kit door was the meshes, the tiles and
the compositions, so crossing between jobs meant a full teardown and a project reload. Now a switch
changes which panels are drawn and nothing else — **one viewport is shared by every workspace that
shows the world** (Map, World, Kit, Animation), so switching never reloads a map or drops a selection.

**A workspace whose part is not built is not registered.** Such a workspace has its chord and its command, and the command says which
issue brings it (`workspace::WAITING` is that table, empty since the Project workspace). All ten are built now: the Project workspace (NV-08, #385) draws the project's page
inside the workbench, while `Screen::Project` stays the page of a project with no door open (a project chosen on the launcher, Close project), reached by
Cmd/Ctrl+O. There are no placeholder screens: a workspace either does its job or says what it is waiting for.

Regions, top to bottom and left to right:

```text
+--------------------------------------------------------------+
| menu bar                                                     |
+--------------------------------------------------------------+
| workspace strip: the workspace, its panels, and the other one|
+---------+--------------------------------------+-------------+
| left    |                                      | right dock  |
| dock    |            viewport                  | inspector   |
| outliner|                                      |             |
| library |                                      |             |
+---------+--------------------------------------+-------------+
| bottom dock: history · problems · notes · log                |
+--------------------------------------------------------------+
| status bar                                                   |
```

**One line of chrome while the bands are folded** (UX-46, #768). `ShellView::bands_hidden` folds the menu bar, the chrome bar, the toolbar and the status band, and puts one line, the target floor (24 px) tall, at the top of the window in their place (`one_line`). It is the three bars' words in one row, left to right: the editor's name, whose menu holds every menu of the full bar as a submenu (the first control, and the one `F10` reaches); the project, the map, the workspace and what is selected; the Night Shift's cue as words (the chip with its buttons stays the one cue to act on); the Art control; the problems and jobs counts, which are never behind the overflow; and one glyph with a tooltip for the live link, the reloads and the key hint. The line exists only while the bands are folded, so Classic, with the bands standing, is the three bars as they were.

**The toolbar** — the map's tool modes, Fill, undo, redo, save and the view helpers — stands under the chrome bar on
Map, World and Kit, and on no other workspace (#690): a workspace without the map's tools draws no bar, and its panels
have the room. A control is enabled where its key works, so on World and Kit only Save and the snip can be pressed and
no tool is drawn lit. Undo, redo and save stayed on the bar rather than moving: the menus and the keys reach them on
every workspace, as before.

**The workspace strip is a row only where a workspace has more than one panel** — the Kit's Meshes, Tiles and Compose
(#670). A workspace with one panel folds its tab, and the way to the other workspace, into the chrome bar after the way
out, so no row stands between the bars and the body; the bar's far end then names the subject alone (`bedroom`, not
`MAP: bedroom`), because the tab beside it names the workspace. While the shortcuts key is held the strip stands in its
row again, because the bar's one row cannot hold the way out's, the strip's and the title's badges side by side; on
release it folds back and the body has its exact rect again.

**The editor opens Compact** (UX-42, #764). The shipped default folds the four bands (the menu bar, the chrome bar, the toolbar and the status band: the scope of `Option+Cmd+B`) and puts both docks on **rails**: a column about 43 px wide at the window's edge holding the icon of the dock it stands for. The art has the rest of the window, 0.85 of it or more at 1280 x 720 on Map where the full layout gives it 0.42. The Art control and the Night Shift's cue stay, floated out of the folded status band. A rail is the way back to what is folded: the pointer resting on it floats the dock over the art (the art's rect does not move, so P2 holds as it does for every floated card), and a click on its icon docks it. **Classic** is the full layout the editor had, one chord away (`Option+Cmd+L`, `shell.classic`; View, Classic layout) and the same chord returns to Compact; a first-run toast says so once. A layout a person saved is the one the editor opens in, and Window, Reset layout returns Compact. Look and Zen keep their meaning. Sources: McGrenere, Baecker and Booth 2002, [10.1145/503376.503406](https://doi.org/10.1145/503376.503406) (14 of 19 participants lived in the small layer, with the toggle rated 4.5 of 5); Cockburn et al. 2014, [10.1145/2659796](https://doi.org/10.1145/2659796) (what folding hides is what goes unfound, which is why a rail carries its dock's icon). The layouts below are the dock arrangements both layouts share.

The **default layout of each workspace**, and every one is a different arrangement on purpose — a
person who moves a divider in one workspace and finds it where they left it in the next has proof the
layouts are per workspace rather than one shared one:

| Workspace | Default | Panels |
|---|---|---|
| Project | the page takes the centre (#694) | the project page: maps, kits and the agent guide, inside the workbench (NV-08, #385). `Screen::Project` stays the page of a project with no door open (chosen on the launcher, or Close project) |
| Map | inspector 22%, viewport, library | viewport, outliner, inspector, place, notes, checks. **A note is a pill at its anchor that opens a card there** (NS-12, #708): the NOTES section stays as the index, and its rows frame the anchor and open the card. A refusal that names pieces outside a note puts **Widen to N things** on that card, which adds them as Change anchors — the person's answer to a fence, and the one note verb an agent may not call (NS-13, #713) |
| World | viewport over the inspector | terrain, and the environment, lights and light map in a build that has those crates (NV-08, #385). `WATER` and `FOREST` list what the map's plan and forest files hold; they are placed on the terrain line (NV-11, #393, #394) |
| Kit | inspector 30%, viewport, library | Meshes, Tiles, Compose, and the library browser (UI-52), asked for by View ▸ Show library, which is offered only in Kit and no longer toggles a section of the Map's inspector (NV-08, #385) |
| Animation | inspector 28%, viewport, library | the rig bench |
| Sound | the panel takes the centre (#694) | the audio panel (`bevy_siren`; a build without it says so, NV-08, #385) |
| Files | inspector and viewport | the file tree (GD-11) |
| Game | the panel takes the centre (#694): the game has its own window | Play, Stop, Build, the build's errors, the game's log, a read-only view of its state over BRP, frame time and memory, Show window; a crash stays on screen and badges the icon (NV-09, #386) |
| Agent | the panel takes the centre (#694) | the AGENT block at full size with the waiting wishes and lessons, and the agent's recent changes with Look and Undo (NV-10, #387); the compact block stays a toggle of Map |
| Design | design tree, rendered page, board | the game's style (SG-05, #404): the tree of places on the left, the selected page rendered with its pictures in the middle (Edit swaps it for the file editor) and the place's dream board as cards on the right |

**Document tabs** (NV-04, #381) are the third thing, beside the workspace and the layout: *what you are
working on*. Inside a workspace the things you open are tabs: maps in Map and World, files in Files,
meshes, tiles and compositions in Kit, rigs and clips in Animation, cue tables and music scores in Sound.
A tab shows the thing's name, a dot while it has unsaved edits and a close button, and the strip is drawn
from two tabs up (one document is the title the chrome already prints). `Cmd/Ctrl+W` closes the active
tab, `Cmd/Ctrl+Shift+T` reopens the last one closed, and `Ctrl+Tab` (with Shift, backwards) cycles.

- **One map is live at a time.** Choosing another map's tab opens that map, as the project page does; a map
  with unsaved edits asks first, with the question the workspace switch already asks. The active map tab is
  always the open map, and nothing else chooses it.
- **Session state is the person's, not the project's.** The open tabs are saved in
  `<data_dir>/Blueprint/projects/<hash of root>/session.yaml`, so committing a project never commits
  somebody's tabs, and they come back when the project is opened again. `looked.yaml` sits beside it: the
  oldest of the Night Shift's changes this person has not been shown, which is what the one cue's
  `<n> changes since you looked` counts (NS-16, #724).
- **A tab whose thing no longer exists** (a file deleted outside the editor) closes, and the status line
  names it.

- The **viewport** is the `surface.rs` image and is a *host* focus region: arrow keys and Enter act on
  the map, as today. F6 and Shift+F6 cycle regions, Esc returns to the viewport.
- The docks hold **panels**. Each panel has an id, a title and a spawn function in a `PanelRegistry`.
  The layout of a dock is data (`DockLayout`: a tree of splits and tab groups), saved in settings under
  the workspace's id. There are no floating windows: a Floating dock (UX-43, #765) is a dock drawn over the room, Compact's third
  state beside Docked and Folded, and not a window. Unpinning it (the `Unpin` button at its corner) is the person's, kept per workspace in their
  settings (`dock_floats`); `Pin` docks it, `Fold` sends it to its rail, and the pointer on a Folded dock's rail peeks it. Classic never floats.
  **The right dock follows the selection** (UX-44, #766; Figma UI3: *"Once all objects are deselected, the right sidebar minimizes again."*): in Compact, a person's selection of a piece, a note or a library piece floats the right dock open over the room in the frame after it, and an empty selection sends it back to its rail. It moves in no other case: a dock the person pinned, opened from its rail or opened from the menu stays open when nothing is selected, a dock they folded stays folded when something is, a selection the Night Shift makes (an agent's `piece_select`, a pointer it forwards) moves nothing in either direction, and Classic and Zen are left alone. The `Inspector follows the selection` setting (on by default, in Settings and the settings file as `inspector_follows`) switches it off; off, the dock keeps whatever state the person left.
- **A panel lives in one workspace by default.** The default says where it belongs; it is not a cage, and the
  layout is the person's to arrange.
- **Reset layout** (View ▸ Reset layout) restores the *current* workspace's default and takes that one key out of the file,
  leaving the others alone.
- **Arrangements** (NS-27, #729): the layout can be kept by name in the person's file, listed under
  View ▸ Arrangements and brought back with one row; the layout it replaces waits in a swap-back slot, and
  `layout.swap_back` trades the two. **A project's layout applies only to a workspace the person's file does
  not state** (owner, 2026-11-30) — Reset layout is what lets a project's apply — and the Night Shift
  proposes none. Sources: McGrenere, Baecker and Booth 2002 ([10.1145/503376.503406](https://doi.org/10.1145/503376.503406)),
  Park et al. 2007 ([10.1016/j.ergon.2007.04.006](https://doi.org/10.1016/j.ergon.2007.04.006)).
- The **status bar** left side shows the project, map, workspace and selection count. The right side
  shows the live link, the reload state, background jobs and the problems count.
- The **activity bar** (NV-03, #380) is a vertical bar at the window's far left with one icon per
  *registered* workspace, in the registry's order. The sliding selection indicator is on the open workspace,
  its tooltip gives the workspace's name and shortcut, and a badge says what needs a person: the problems
  count on **Map alone** (`Files` answers zero on purpose, GD-11, #373 — the count is the reloads a file's
  edit did not take, and a second tab saying the same number would be two places for one fact), and the
  waiting wishes and lessons on Agent. A workspace with no source draws no badge. It is a focus region (F6 cycles to it) and its tabs are gooey's vertical `TabList`, so the arrows move down it. **View ▸ Show activity bar**
  and Zen mode take it away entirely (it is spawned on demand, never hidden) and the choice is saved in the user's
  settings. Agent's badge replaces the status band's wishes chip.

## 5. Commands

There is one registry. A command has an `id` (`map.place`, `edit.undo`), a title, a category, a default shortcut and an enabled-or-why answer (a disabled command says why). Every `keys::Action` becomes a command.

- Keys, menus, the palette, the toolbar, context menus and MCP (`blueprint_run_command { id }`) all dispatch through it.
- **The pie at the pointer** (UX-45, #767) is one more front end, not another set of verbs. A right-press on a piece, a note's pill or a library row opens `bevy_gooey`'s radial of at most eight verbs at the pointer after 250 ms, or a flick chooses one before it is drawn. The eight places are fixed (move, turn, scale, note, copy, delete, frame, more, clockwise from the top) and a verb that does not apply is shown disabled in its place, never moved: "The same item should always appear at the same position." (Blender's pie guideline). Each verb is the operation a key, a menu entry and MCP already run (`placement_set_yaw`, `placement_remove`, ...), so the pie adds no operation and every choice is one undo; *more* opens the piece's context menu. The toolbar and the menu bar keep every button. Source: Beaudouin-Lafon 2000, [10.1145/332040.332473](https://doi.org/10.1145/332040.332473); Kurtenbach and Buxton 1994, [10.1145/191666.191759](https://doi.org/10.1145/191666.191759).
- The menu bar is generated from the categories (`menu_bar::MENUS`): File, Edit, View, Workspace, Map, Meshes, Tiles, Compose, Rigs, Tools and Help. Every command appears in exactly one menu.
- The palette (Cmd/Ctrl+Shift+P and Cmd/Ctrl+K) lists every command, recently run first, then by fuzzy score; Cmd/Ctrl+P is the same box over everything the project names (maps, pieces, rigs, cues, scripts, files, notes), and a leading `>` returns to commands.
- A test proves every command has a unique id and title, and that no two default shortcuts conflict.

## 6. Settings layers

1. Built-in defaults.
2. The user file, `<config_dir>/Blueprint/settings.yaml`.
3. The project file, `<root>/assets/blueprint/editor.yaml`.

Precedence is per key, and the later layer wins. `EditorSettings` is versioned and has `#[serde(default)]`, so an old file still reads. It is registered in the reload contract as **Live**: editing a file changes the running editor. A file that does not read keeps the last good value and reports a problem. Recent projects live apart, in `<data_dir>/Blueprint/recent.yaml`.

The settings screen is searchable with categories as tabs. Each setting shows its default, a description and a modified marker, and has Reset, which removes the key from the file. A User and Project switch chooses the layer being edited. The keymap editor stores its bindings as `keymap` in `settings.yaml` and refuses to save a conflict.

## 7. Component inventory

What the editor needs, which gooey widget provides it, and the gooey request that asks for it. A request is `G-NN` in its title on `dark-incorporated/bevy_gooey`, labelled `blueprint-ui`; the tracking issue maps each id to its number.

| Editor need | gooey widget | Request |
|---|---|---|
| A skin per subtree: game UI preview beside editor chrome | `SkinScope` | G-01 |
| Compact density, 24 px targets | `Density::Compact`, `SkinPreset::Tool` | G-02 |
| Spacing, radius, type scale, elevation ladder as tokens | `GooeySkin` token fields, `Role::Surface` | G-03 |
| Popovers anchored to a widget | `popover` | G-04 |
| Menu bar and dropdown menus | `menu_bar`, `menu_item`, `submenu` | G-05 |
| Context menus on UI and world entities | `ContextMenu` | G-06 |
| Command palette | `command_palette`, `CommandList` | G-07 |
| Chords, platform labels, conflicts | `Shortcut` | G-08 |
| Resizable panes | `split` | G-09 |
| Dockable panels, layout as data | `DockLayout`, `PanelRegistry`, `dock` | G-10 |
| Outliner | `tree` | G-11 |
| History, data and library lists | `table` (virtualized) | G-12 |
| Scrubbing numbers, vectors, colours | `number_field`, `vec_field`, `color_field` | G-13 |
| Inspector from reflection | `inspector` (feature `reflect`) | G-14 |
| Collapsible sections | `section` | G-15 |
| Searchable select | `select` | G-16 |
| Progress and spinner | `progress`, `spinner` | G-17 |
| Toasts with actions, sticky errors, log | `toast(..).action`, `ToastLog`, `notification_center` | G-18 |
| Status bar | `status_bar`, `status_item` | G-19 |
| Toolbar, icon buttons, toggle groups | `toolbar`, `icon_button`, `toggle_group` | G-20 |
| Icons | `icon` | G-21 |
| Drag a library piece onto the world | `DragPayload`, `DropTarget`, `DroppedOnWorld` | G-22 |
| The viewport keeps its keys | `FocusRegion` | G-23 |
| Multiline notes | `text_area` | G-24 |
| Inline field problems | `FieldProblem` | G-25 |
| Shortcut badges | `ShortcutBadges` | G-26 |
| Headless UI tests by label | `gooey::testing` | G-27 |
| Screen readers | AccessKit nodes | G-28 |

New third-party dependencies, each logged because no family crate does the job: `rfd` for the native folder dialog (UI-10) and `dirs` for the platform's config and data directories (UI-11).

## 8. Migration map

| Today | Replaced by |
|---|---|
| `chrome.rs` colours and ladder | the gooey skin (UI-02); widget builders deleted (UI-99) |
| `chrome.rs` `Status` | the one `Problem` shape and gooey toasts (UI-05, UI-39) |
| `notice.rs` | toasts with actions and the notification centre (UI-39) |
| `confirm.rs`, `token_prompt.rs` | gooey `dialog` (UI-40) |
| `badges.rs` | gooey `ShortcutBadges` (UI-41) |
| `keys.rs` `Action` | the command registry (UI-04); the palette (UI-32); the menus (UI-31) |
| `chooser.rs`, `Screen::Menu` | the launcher (UI-10) |
| `screen.rs` | launcher, loader, workbench (UI-10, UI-20, UI-30) |
| ~~`tiles.rs` `Door`, `Mode`~~ | **done in NV-02 (#379)**: `Door` is `workspace::Workspace`; `Mode` stays as the panel axis |
| `oplog_view.rs` | the history panel (UI-53) |
| `checks_view.rs` | the problems panel (UI-54) |
| `notes_view.rs` | the notes panel (UI-55) |
| `data_view.rs` | the data table (UI-56) |
| `anim_tab.rs`, `anim_plots.rs` | the rig bench on gooey (UI-58) |
| `present.rs` | the Night Shift panel (UI-60) |
| `ui_skin.rs`, `family_host.rs` | the game UI preview under a scoped skin (UI-03); the family settings panels (UI-57) |
| `args.rs` | the launcher and the command line agree (UI-13) |

## 9. Writing style

For every user-facing string:

- Sentence case. A button is a verb ("Open folder…", "Delete 3 pieces").
- No abbreviations: "vertices", not "verts"; "location", not "loc". The refused list, which `tests/every_label_follows_the_writing_style.rs` checks over every command title, is `verts`, `loc`, `rot`, `fac`, `obj`, `cfg` and `info`.
- No implementation terms in labels: no "RON", "entity" or "struct".
- No contractions.
- A message names the file and the field, and says what to do next.
- An empty state says what to do next and offers the action.

### Prose and code

A text is **prose** when it is a sentence or more that a person reads as language: not a label, a key, an id, a path or a value. A prose text is spawned with the marker `prose::Prose`; `prose::ProsePlugin` then puts Fira Sans on it after gooey's style pass (gooey writes every label's face from the one `GooeyFonts::body`, so setting that would turn the keycaps and the Inspector proportional too). The text keeps everything else its gooey role gives it: the ink that follows a button's state, the person's text size, the skin's contrast.

- **Prose today:** each entry's sentence on the launcher's What's new page, that page's empty line, and the Learn page's introduction.
- **Never prose:** headings (they keep FiraMono at their size), buttons and menu items, keycaps and chords, ids, paths and file names, tables and the Inspector, the terminal and the code editor.
- **Prose by this rule, not yet marked:** the Design workspace's pages (gooey's Markdown view), the hand-back cards and the Notifications bodies. Their text is spawned inside gooey widgets, so the editor cannot put `Prose` on it at spawn; marking it is a system that finds those texts, which waits for the owner to ask for those surfaces (the What's new page was the capture).
- **The face is an asset of its own**, not the one installed over Bevy's default id, so a project's own `assets/fonts/FiraMono-Regular.ttf` replaces the monospace face and leaves the prose face alone. It adds 457 KB to the binary (FiraMono is 175 KB).
- **Proved by** `tests/the_whats_new_page_reads_in_a_proportional_face.rs`: every sentence resolves to the prose face and is drawn, at 75 characters a line or fewer; every other text, in the launcher and in the editor, resolves to FiraMono; every character of every changelog "For you" sentence is in the prose face's `cmap`.

## 9a. Marks: a glyph vocabulary, not a bigger atlas

**The recommendation #493 asks for**, written down before the atlas grows again: `docs/design/icon-vocabulary.md`. The
short form, so this document carries the rule where a person writing UI copy will meet it.

- **A mark in a text run or beside text** (a fold's disclosure, a direction, a fill arrow, a close cross) **is a character
  from the shipped face**. It sizes with the text and takes the role's ink for free. Its whole risk is a face without the
  glyph, so the character must be one the face's `cmap` maps:
  `tests/every_character_a_mark_draws_is_in_its_face.rs` reads every text every built workspace draws and resolves each
  character in the face that text names.
- **A mark in a fixed square on its own** (a toolbar command, a panel's tab) **is a cell of the 16 px atlas**
  (`crates/bevy_dark_factory/src/icons.rs`), where a fixed square is the right shape. It keeps its own check,
  `tests/every_toolbar_command_has_an_icon.rs`, which reads the PNG back.
- **Measured**: the shipped FiraMono maps `▼` (U+25BC) and `►` (U+25BA) and **not** the half-quadrant chevrons `▾`
  (U+25BE) and `▸` (U+25B8), so the fold's disclosure is the small solid triangle. The atlas is 128 × 48 px, 24 cells of
  16 px, 976 bytes, and full.
- **Chosen: Unicode characters in the shipped face** (option 1 of #493), with that constraint. An embedded icon font
  (option 2) is the answer for a mark the face cannot draw and is not needed for any mark the editor draws today; growing
  the raster atlas (option 3) is the worst fit for a text-flow mark. The three options, their licence and coverage cost,
  and the measurements are in `docs/design/icon-vocabulary.md`.
- **Proved by** `tests/a_fold_chevron_is_the_control_that_folds.rs` (the chevron is a chevron, and a press at its own rect
  folds the group) and `tests/every_character_a_mark_draws_is_in_its_face.rs` (the coverage check).

## 10. Research gaps

The HomeStill corpus (2026-11-01) had no indexed papers on docking, inspectors, settings UIs or design systems. That is out of date for layout and settings: it now holds ORC layout ([10.1145/3290605.3300643](https://doi.org/10.1145/3290605.3300643)), multi-layer interfaces ([10.1145/957205.957206](https://doi.org/10.1145/957205.957206)), a personal interface one toggle away from the full one ([10.1145/503376.503406](https://doi.org/10.1145/503376.503406)) and constant information density ([10.1145/948496.948505](https://doi.org/10.1145/948496.948505)), read in the research documents [diminutive chrome](https://github.com/dark-incorporated/.github/blob/main/docs/research/2026-11-29-diminutive-ui-design-in-game-editor.md) and [point and note](https://github.com/dark-incorporated/.github/blob/main/docs/research/2026-11-28-point-and-note-agentic-editor-ui.md). Docking, inspectors and design systems still rest on the cited industry guidelines (Bevy editor design, Blender, VS Code, Nielsen Norman Group, W3C), not on studies. The studies that were found support P4, P5, P6, P9 and P12, and are cited where used.
