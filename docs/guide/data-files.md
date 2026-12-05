# Data files

This page lists the **authored** files in a bevy_blueprint project: the ones a person or the editor writes as project content, which is what a reader of this page is looking for. Each table says where the file lives, what it holds, who writes it, whether the editor reloads it when it changes, and which code reads it.

"Live reload" means the editor watches the file and reloads it when its content changes. A game reads the project when it starts, and reloads it when it changes only if it adds `BlueprintLivePlugin` ([your game](your-game.md)).

<!-- data-files:delegated -->
**Every other kind of file has no section here**, and each has a row in [the reload contract](reload-contract.md): the per-map, per-kit and shared files this page has no section for, and the generated ones — `checks`, `schema`, `data_registry`, `reference_images`, `plan`, `relations`, `terrain`, `water_plan`, `water_field`, `volume`, `people`, `scripts`, `scripts_rhai`, `family_list`, `agent`, `guide`, `play`, `destructible_marks`, `destructible_bake` and `game_data` — **20 kinds in all**, and that page says for each one what a change to it costs a running program.

## kits.yaml

| | |
|---|---|
| Where | `assets/blueprint/kits.yaml` |
| What it holds | The kit folders the project binds (`bind`), each as a namespace and a folder. Named groups of bound kits (`bash`). The lattice (optional, default `face_bands` 1 in the range 1 to 8, `snap_divisor` 3 in the range 2 to 8, `cell_height` 4.0 m). The `authoring` kit (optional). |
| Written by | The editor's kit chooser adds, removes and points bindings and `authoring`. Other fields are edited by hand. |
| Live reload | Yes. |
| Read by | The game's loader (`project_data::load`) and the editor. |
| Format version | 3 (`KITS_VERSION`) |

## vocab.yaml

| | |
|---|---|
| Where | `assets/blueprint/vocab.yaml` |
| What it holds | The token tables that every piece is described with. Each axis lists its tokens, up to 64 per axis. The axes are `kind`, `effects`, `look` and `surfaces`, and three optional axes: `capabilities` (what a person can do), `edge` (what a cell presents to its neighbour) and `slot` (what may fill a hole in a tile). |
| Written by | Edited by hand. The editor's labelling writes suggested tokens to `slop/llm/vocab_proposals.yaml`, which nothing loads. |
| Live reload | Yes. A change reloads the whole file or none of it. |
| Read by | The game's loader and the editor. Every token a piece uses must be in this file. |
| Format version | 1 (`VOCAB_VERSION`) |

## library.yaml

| | |
|---|---|
| Where | Each bound kit's folder, such as `assets/blueprint/<kit>/library.yaml` |
| What it holds | The pieces a kit defines, one entry per piece. Each entry carries the piece's id, mesh, footprint, extent, alignment and tokens. |
| Written by | The editor. Committing a piece in the kit door writes it, and measuring a mesh writes its measured values. |
| Live reload | Yes. |
| Read by | The game's loader and the editor, through the layered library. |
| Format version | 1 (`LIBRARY_VERSION`) |

## project.yaml

| | |
|---|---|
| Where | Each bound kit's folder, such as `assets/blueprint/<kit>/project.yaml` |
| What it holds | How this project uses the kit. `exclude` lists path prefixes the project does not use. `patches` are changes to a kit's pieces that apply to this project only. `note` is free text. |
| Written by | The editor's kit chooser (patches) and its exclude action: `Shift+R` on the Meshes tab, a switch under *Packs the kit leaves out* on the project configuration screen, or an agent's `pack_set_excluded`. |
| Live reload | Yes. |
| Read by | The game's loader and the editor, through the layered library. |
| Format version | 2 (`POLICY_VERSION`) |

## compositions.yaml

| | |
|---|---|
| Where | `assets/blueprint/compositions.yaml`. Optional: the game treats an absent file as no compositions. |
| What it holds | Named groups of pieces. A map stamps a composition, and the game expands the stamp into placements at load. |
| Written by | The editor, when a composition is saved or renamed. |
| Live reload | Yes. |
| Read by | The game's loader, which checks it against the bound library, and the editor. |
| Format version | 1 (`COMPOSITIONS_VERSION`) |

## rules.yaml

| | |
|---|---|
| Where | `assets/blueprint/rules.yaml`. Optional: an absent file means no rules. |
| What it holds | Rules the editor checks against the bound library. |
| Written by | The editor's rule operations. |
| Live reload | Yes. |
| Read by | The game's loader, which checks it against the bound library, and the editor. |
| Format version | 1 (`RULES_VERSION`) |

## standards.yaml

| | |
|---|---|
| Where | `assets/blueprint/standards.yaml`. Optional: an absent file means no standards. |
| What it holds | The project's kit standards: rules on a piece's width, depth or height (`min`, `max`, `multiple_of`), each for the pieces whose `kind` holds a token, or every piece. |
| Written by | Hand. |
| Live reload | Yes. The Meshes pane's `standards` row names the rules the selected piece breaks, and every pair of modules that do not nest where a rule covering that piece is one of the two; `blueprint_state.standards` lists every breach, every rule that covers no piece, and in `unnested` every pair of rules whose `multiple_of` modules do not nest (neither a whole multiple of the other, so a 2 m wall run and a 1.5 m fence run share a grid line only every 6 m; width and depth compare with each other, height with height), with where they meet again; `piece_import` reports a new piece's breaches. A breach is reported, not refused. |
| Read by | The editor. |
| Format version | 1 (`STANDARDS_VERSION`) |

## repetition.yaml

| | |
|---|---|
| Where | `assets/blueprint/repetition.yaml`. Optional: an absent file means the default rules (6 m, structure kinds `building-module`, `fence`, `tile`, `landmark`, `grave`, `door`, weight 0.1, no round kinds). |
| What it holds | What counts as a visible repeat and what it costs: `radius_m`, the `kind` tokens that make a piece `structure` (meant to repeat), `structure_weight` against clutter's 1.0, and `round`, the `kind` tokens of pieces that look the same at any yaw (a barrel, a pot): their copies repeat whatever their yaw, and `repetition_vary` never turns one but counts it as left. A field left out keeps its default. |
| Written by | Hand. |
| Live reload | Yes. `blueprint_state.repetition` reads it on every call and names a bad file in its `error`; the status bar's `REPEATS` line re-reads it when it changes. The `repetition_vary` operation (or the Terrain field line `repeats vary`) reads it on every run: it turns each clutter copy (never a round one) that looks like an earlier one in range by a half or quarter turn until none does, never turns structure, keeps the first copy's yaw, and one undo puts every turned row back. A piece whose floor footprint is longer one way than the other (a bench, a cart) gets the half turn only, since a quarter turn would swap its width and depth onto cells it never covered; a copy the half turn cannot end is counted as left. A bad file is refused, never replaced by the defaults. |
| Read by | The editor. |
| Format version | 1 (`REPETITION_VERSION`) |

## rigs.yaml

| | |
|---|---|
| Where | `assets/blueprint/rigs.yaml` |
| What it holds | The animation rigs: which clips a character plays and the timing values measured for them. |
| Written by | The editor's animation tab, when a person adopts measured values. The write replaces the whole file. |
| Live reload | Yes. Read when the animation tab loads, and again at once when the file changes: the tab takes a good edit (`applied`), measures its rigs again and keeps the rig the author was on selected by name; a file that does not read is `refused` with the file and the field and the tab keeps what it holds; a file that is gone is `needs_restart`, because the tab has no manifest to take in its place. |
| Read by | The editor's animation tab. |
| Format version | 3 (`RIGS_VERSION`) |

## maps/<name>.map.yaml

| | |
|---|---|
| Where | `assets/blueprint/maps/<name>.map.yaml`, one file per map |
| What it holds | One map: its name, its origin and bounds, its placements, its stamps, its locations and its `enclosure` wish. The file keeps each stamp as a stamp. The game expands stamps when it loads. |
| Written by | The editor, when a map is saved and when a new empty map is made. The save **checks** the map by expanding its stamps — the same `Map::expanded` the game uses, so the gate and the loader agree — and then writes the map **unexpanded**, so each stamp stays a stamp. |
| Live reload | Yes, for the map the editor has open. |
| Read by | The game's loader, which refuses a map whose `name` does not match its file, and the editor. |
| Format version | 9 (`MAP_VERSION`) |

### What a save leaves out

A placement is written without the fields that hold their defaults: `on`, `owned`, `owned_because`, `patch` and `note` are omitted when they are `None` or `false`. An absent field deserializes to exactly that value, so nothing is lost and the file says only what is true. On the town map this is 226,923 bytes down to 134,320 — **41 %** — and a second save is byte-identical, so a file no longer grows each time it is written.

A stated value is still written: `owned: true`, a `note`, a `patch`, a `paint` layer and `on:` all appear when they mean something. Only the map's own header `note` is written even when absent — it is one line per file, and having it visible is why the field exists.

### `enclosure`

How much of a generated region should close into rooms, and what that wish is worth:

```yaml
enclosure:
  wish: 0.25
  weight: 200
```

`wish` is a fraction, `0.0` to `1.0`, and only the **composition** source uses it — the learned and declared sources derive no interfaces, so they have no walls to close. The wish is *soft*: a region that cannot reach the target returns its best arrangement and says so, rather than refusing. `weight` is what the wish is worth against the other terms of the solve; any positive value makes it decisive, because it is the only soft constraint in play.

**Absent means those two numbers**, which is what the editor shipped before the field existed (E-005), so a map written earlier generates exactly as it did. Set it through `map_set_settings` (`enclosure_wish`, `enclosure_weight`) or by editing the file; both write the same field, and neither needs a rebuild.

### A placement's `bevy_lights` value

A placement carries one `bevy_lights` value in its `family` row (`placement_set_family`, with `bevy_lights` in `family.yaml`), and the value is the crate's own type, written as YAML. A value that names a field only `Fire` has (`kind`, `lumens`, `color`, `embers`, `smoke`, `tongues`, `bed`) is a `Fire`; any other is a `Flicker`.

```yaml
{kind: Campfire}                       # a whole fire: flame, pooled light, sparks, smoke
{kind: Brazier, lumens: 40.0}          # its own brightness, in the preview's exposure
{base: 900.0, phase: 1.3, depth: 0.15} # a bare light that breathes
```

A `Fire` standing on a placement draws the crate's flame and the light the pool hands it in the running editor (build with `--features bevy_lights`); the light map and `light_pool` read the lumens the crate sizes for its kind, or the `lumens` the value names. A kind the crate does not have, or a value that does not read, is refused and nothing is set; a misspelt field name is dropped without a word, because the crate's types ignore fields they do not know. YAML writes an `Option` as the value itself, or `null` for none.

## forest/<map>.yaml

| | |
|---|---|
| Where | `assets/blueprint/forest/<map>.yaml`, one file per map, beside its terrain. Needs the editor built with `--features bevy_flora`. |
| What it holds | The map's trees: each one's `id`, `species` (a `bevy_flora` preset name such as `oak`, or a `.tree.yaml` path under `assets/blueprint/` such as `trees/tall.tree.yaml`), its trunk's `at: (x, z)`, the `ground_m` it stands on, `yaw` (radians), `scale` and pool `variant`; a tree placed by hand also has `age_years` and `seed`. |
| Written by | `forest_scatter`: a `plant` stroke (`bevy_flora`'s own Scatter, kept only within `radius_m` of the stroke, on the terrain) or one `place`d tree; the Terrain field's `forest <x> <z> <radius_m> <spacing_m> <seed> <species>` line sends the same operation. Each is one undo step. |
| Live reload | Yes. The viewport draws every tree with `bevy_flora`'s plugin and redraws within half a second of a change to this file or to a `.tree.yaml` it names: a scattered tree is a `PooledTree` of its species' pool, built in the background, and a placed tree is a `ProceduralTree` grown from its species with its own seed and age, the tree the game grows. With `bevy_elements` too, the trees wear the map's date. |
| Read by | The editor. A game that lists `bevy_flora` reads it to spawn the same trees through the crate's pools. |
| Format version | 1 (`FOREST_VERSION`) |

## trees/<name>.tree.yaml

| | |
|---|---|
| Where | `assets/blueprint/trees/<name>.tree.yaml` |
| What it holds | One tree species: `bevy_flora`'s own `TreeParams`, in the format its asset loader reads. |
| Written by | `tree_edit` (`preset` starts it from a crate preset, `set` changes fields by dotted path, an unknown field is refused), or the Terrain field's `tree <name> [<preset>] [<field.path>=<value> ...]` line. One undo step per edit. |
| Live reload | Yes. Every drawn tree of this species regrows within half a second of an edit. |
| Read by | The editor and the game. |
| Format version | `bevy_flora`'s. |

## family/bevy_elements.yaml

| | |
|---|---|
| Where | `<project root>/family/bevy_elements.yaml`, beside `family.yaml`, which must list `bevy_elements`. Optional: an absent file means the editor's own light and plain ground. With the file, the sun and the moon are the key light and the editor's own key light is hidden, because the crate meters its exposure for the sky's physical light (a night is about ten stops of gain) and a fixed 6,000 lux light at that gain lights the whole viewport white; a lamp placed in the preview (`bevy_lights`) is judged against the same exposure, so a night lamp wants tens of lumens, not a thousand. |
| What it holds | A map's environment in `bevy_elements`' own serde types: `clock`, `location`, `climate`, `forced_weather`, and the crate's `snow`, `wetness`, `rocks` and `dust` settings. `volume_cover` is the crate's `SurfaceCover` (a `snow` and a `wetness` band: `amount`, `max_slope_deg`, `slope_soft_deg`, `min_height_m`, `max_height_m`, `height_soft_m`) that the carved ground wears whatever the weather is; `None`, the default, lets the weather decide. Every field but `clock` and `climate` may be left out and takes the crate's default. |
| Written by | `family_set` (the ENVIRONMENT buttons, the BEVY_ELEMENTS block of the Map workspace's INSPECTOR panel, the FAMILY SETTINGS field, an agent), one undo per change, or by hand. |
| Drawn as | The BEVY_ELEMENTS block draws the crate's own reflected settings types (`EnvironmentSetup`, `SurfaceSetup` and `TerrainSetup`): one row per field they carry, with the range and the note the crate gave it, so a field the crate adds is a row after the pin moves, with no change to the editor. An edit is a `family_set` at that field's own name, so it is one undo step. A field the file does not hold (the erosion, the waves, the terrain's extent) is drawn but refused with the reason on the status line, and the row goes back to the file's value: the file is the truth. The clock's hour is the exception: it holds the preview at that hour and writes nothing. `forced_weather` is a read-only row; the weather buttons set it. |
| Live reload | Yes, with `--features bevy_elements`. The preview's clock, climate, weather and ground cover follow the file. With `isomesh` too (`--features volume_snow` has both), the carved ground's chunks are drawn with the crate's `WeatheredMaterial` and wear `volume_cover` in the next frame, with no remesh. A file that does not parse is named on the status line and the previous values stay. |
| Read by | The editor; a game reads it with the same crate types. |
| Format version | 1 (`FAMILY_VERSION`) |

## The design folder

| | |
|---|---|
| Where | `design/` at the project root. It is outside `assets/`, so nothing in it ships with a game. |
| What it holds | The game's style, as Markdown, one folder per **place**: the whole game (`design/style.md`), a region (`design/regions/<region>/`), a level (`design/levels/<map>/`, or `design/regions/<region>/levels/<map>/`; its folder is named after its map) and an area of a level (`areas/<area>/` inside the level's folder). `style.md` is a place's overall feel; every other `<topic>.md` (`dialogue`, `interaction`, `sound`, `ui`, `names`) is a topic, and a topic below the game needs a file of the same name at the game level. An area's folder also holds `area.yaml` (`version: 1` and `rect: [x0, z0, x1, z1]` in map metres), and any place may hold a dream board, `board/board.yaml` (`version: 1` and `pictures`, each with a project-relative `path` and a `caption` saying what to take from it, and optionally `source`, `creator`, `licence` and `restricted`). |
| Written by | A person, in the Design workspace's page editor or the Files workspace; an agent through `style_edit` (a level's or an area's pages), `design_area_set` (`area.yaml`) and `board_set` (`board.yaml`), and by `blueprint_style_propose` for the game's and a region's pages, which wait for your Keep. A new project starts with `design/style.md`. |
| Live reload | Yes. Nothing holds the tree: it is read from the folder on every `blueprint_state` and `blueprint_style` call, so an edit is in the next answer. |
| Read by | `blueprint_model::design` (the tree and what is wrong with it) and `style` (the chain an agent is served), the editor's Design workspace, and an agent through `blueprint_style`. A game does not read it. |
| Reload kinds | `design` (the pages) and `board` (each place's `board/board.yaml`) |
| Limits | A file over 32 KiB is refused whole, and a topic whose chain of files is over 64 KiB is refused with the size of each file. A picture the text cites that is not there, two areas of one level that overlap, and a level with no map are listed as problems. Nothing is cut. |
| Format version | 1 (`AREA_VERSION`) for `area.yaml`, 1 (`BOARD_VERSION`) for `board.yaml`; Markdown has none. |

## maps/<name>.notes.yaml

| | |
|---|---|
| Where | `assets/blueprint/maps/<name>.notes.yaml`, beside the map it is about. |
| What it holds | The notes a person leaves for an agent. Each note has an `id` (`n1`, `n2`, …, never reused), its `anchors`, its `text`, its `state` and its `history`. **An anchor is a subject with a role**: `subject` is `{placement: <id>}`, `{cell: [x, z]}`, `{region: {rect: [x0, z0, x1, z1]}}` (map metres), `{style_area: design/levels/<map>/areas/<area>}` or `{library_piece: <id>}` (a piece in the bound kit's library — what the Kit's MESHES shelf and the PLACE palette list, `site/wall`), and `role` is `change` (the thing to work) or `like` (the model the person is matching, which an agent reads and never writes). |
| Written by | The editor, through `note_add`, `note_edit`, `note_remove` and the rest of the note operations: one line in the log and one Cmd+Z each. A person's click on the map and an agent's call write it the same way. |
| Live reload | Yes. The editor rereads it when the project index says its file moved, and keeps the last good notes when an edit does not read. The game has no reader. |
| Read by | The editor's notes view, the Notes panel and the sign over a note; an agent through `blueprint_state`'s notes section and `note=<id>` brief. A game does not read it. |
| Format version | 2 (`NOTES_VERSION`). **Version 1 had untyped `targets`** (a placement id or a cell, with no role); the reader refuses another version rather than migrating it, so a version-1 file says the project came from an older release. **A `history` entry's kind is additive, and does not bump it** (#714): `Stopped`, `!Widened`, `!Declared` and `!Measured` were each added to that list after version 2 shipped, and a note holding one reads in an older build only up to the entry — the older build says the file does not read and names the line, rather than guessing. A kind's data is a variant of a Rust enum (`What`), so an older reader cannot skip it, which is why the version stayed and the refusal is the honest answer. |

**A note's history entries, as the file spells them.** A variant with no data is a bare word (`Written`, `Sent`, `Stopped`, `WorkUndone`); only a variant that carries a value takes a `!` (`!Claimed`, `!Declared`, `!Measured`), the same way a piece's `mount: OnFloor` is bare and `mount: !OnSurface` is tagged. The casing is the variant's own, never lower-cased. The entries are `Written`, `Edited`, `Anchored`, `Pictured`, `Sent`, `!Claimed`, `!Renewed`, `Released`, `!Expired`, `!Asked`, `!Answered`, `Resolved`, `Kept`, `Unkept`, `WorkUndone`, `Stopped`, `!Widened`, and — #714 — `!Declared` and `!Measured`. **`Declared`** is what the claim said the turn would touch: `{ declaration: { writes: [<placement id>...], statements: ["<a declarative sentence>"] } }`, written when an agent claims a note and says what it means to do, at most 24 ids and 3 statements of 200 characters each (refused past that, never cut). **`Measured`** is the same claim beside what the turn actually wrote: `{ declaration: { writes, statements, touched: [...], undeclared: [...] } }`, written by the resolve from the log's own stamped lines, so `undeclared` is the editor's finding and not the agent's word. Neither event exists on a note nobody declared anything on, so an ordinary file is unchanged.

## oplog.jsonl

| | |
|---|---|
| Where | `assets/blueprint/oplog.jsonl` |
| What it holds | The editor's history of changes, one JSON object per line. It is only appended to. **A line an agent wrote while holding a note carries `note`, the note's id**; a person's line carries none, and an undo carries the note of the line it took back. |
| Written by | The editor, one line per operation. The note stamp is the editor's own finding from the agent's lease, never a field of the call. |
| Live reload | Yes. Appended by the dispatcher and read by the log tools, the undo walk and the steps feed; nothing holds it. The editor looks at it when its size or modification time moves and says in `blueprint_state.reloads` whether every line reads: a line that does not is named (`line 3.seq`), the readers skip it and an undo refuses until it is repaired. |
| Read by | The MCP server's oplog read tools. The game does not read it. |
| Format version | 1 (`OPLOG_VERSION`), on every line: the log is one JSON entry per line, so its version is a field of each. A line from before the field existed reads as the first. |

## A file the Files workspace makes, renames or deletes

| | |
|---|---|
| Where | Anywhere the tree lists, except the command files (`agent.yaml`, `play.yaml`), the guide, `oplog.jsonl` and what `.gitignore` names. |
| What it holds | Whatever the person or an agent gave it. A create never overwrites a path that is there. |
| Written by | `file_create`, `file_rename` and `file_delete`, from the Files tree's right-click or from an agent. Duplicate is a `file_create` with `copy_from`. |
| Live reload | A file kind the project reads reloads as any other write does. The tree shows the row in the next frame: the operation tells the project index which path it wrote, and the index publishes it at once rather than at its next sweep. |
| Read by | The game, for a kind it knows. |
| Format version | None: the file is the person's own bytes. |

**The guards are the reason these are operations rather than a shell.** A rename or delete of a file another file of the project names is refused, naming that file, so a moved file leaves no dead name behind. A delete of a map that places pieces is refused, naming them. A command file is refused in `file_edit`'s own words, so the menu cannot do what an edit may not.

## A draft of an unsaved buffer

| | |
|---|---|
| Where | `<data_dir>/Blueprint/drafts/<hash>.json`, **never inside a project**: a half-typed file in a project is a file an agent or a game could read. |
| What it holds | For each unsaved buffer: its path, its text, the text the file held when the buffer was read, and when the draft was taken. |
| Written by | The editor, a second after the unsaved set changes, and removed when nothing is unsaved. |
| Live reload | No. Read when a project opens, and offered with the file's name and the time it was taken. |
| Read by | The editor only. Taking a draft restores its text, unsaved; declining deletes it. |
| Format version | 1 (`DRAFTS_VERSION`). A draft of another version is ignored rather than refused, because a corrupt draft is not a reason to refuse a project. |

## Snip images

| | |
|---|---|
| Where | `assets/blueprint/maps/note-picture-<ms>.png`, beside the notes file of the map the snip was drawn over. **Nothing is written under `target/loop/captures/snips/`**: the snip is a note's picture now (#710). |
| What it holds | A crop of the editor's window, inside the rectangle the person dragged. It is named on that note's `picture` in `<map>.notes.yaml`. |
| Written by | The editor's snip (`Cmd+\`) and the MCP server's `blueprint_snip`, both through `dark_factory_snip`. Each file is created new, so an existing file is never replaced. |
| Live reload | No. |
| Read by | An agent, through `blueprint_state note=<id>`; the editor's notes list names it. The game does not read it. |
| Removed with the note? | **No.** A note removed by `note_remove` or by `Cmd+Z` of its own `note_add` leaves its picture where it is, so undoing a later edit that put the note back has the picture to put back with it. Nothing in the editor deletes these files; a person pruning the folder deletes only pictures no note names. |
| Format version | None. |

## Feedback reports about the project

| | |
|---|---|
| Where | `target/feedback/`, under the project root. One report is `feedback-<ms>.png` (the whole screen), `feedback-<ms>_picks.png` (the same screen with every pick outlined and every overlap between two washed), `feedback-<ms>.json` (the record) and, when the editor has a log, `feedback-<ms>.log` (its tail). |
| What it holds | Every thing a person pointed at, the relation between each two of them (contains, overlaps, touches or apart, the overlap in square pixels, and which is drawn in front), and what they said was wrong, taken with Cmd+Shift+D. |
| Written by | The editor, `create_new`, never overwritten. |
| Live reload | No. |
| Read by | `blueprint_project_feedback_list`, which needs `--project`. Nothing in the project. The game does not read it. |
| Format version | 2 (`FEEDBACK_VERSION`), in the record's `version`. A record from another version is named by the reader, not converted. |

## Feedback reports about the editor

| | |
|---|---|
| Where | `<data_dir>/Blueprint/feedback/`, the same four files under the same names. `~/.local/share/Blueprint/feedback/` on Linux, `~/Library/Application Support/Blueprint/feedback/` on macOS. |
| What it holds | Every thing a person pointed at, the relation between each two of them, and what they said was wrong about Dark Factory itself, taken with Cmd+D. |
| Written by | The editor, `create_new`, never overwritten. |
| Live reload | No. |
| Read by | `editor_reports`, which needs no `--project` and is served on the `editor_dev` surface only (`dark_factory_mcp --surface editor_dev`). |
| Format version | 2 (`FEEDBACK_VERSION`), in the record's `version`. A record from another version is named by the reader, not converted. |

## recent.yaml

Not a project file: one per user, so a project folder never carries where an author opened it from.

| | |
|---|---|
| Where | `<data_dir>/Blueprint/recent.yaml`: `~/.local/share` on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on Windows. |
| What it holds | The projects the editor has opened, most recent first: each one's `path`, whether it is `pinned`, and `last_opened` (seconds since the Unix epoch). A folder that has gone stays listed and is marked missing; `Recent::locate` points the entry at where it went. |
| Written by | The editor, each time a project is opened by the menu, the command line or an agent's `map_open`. Each write is atomic (`atomic_file::write`). |
| Live reload | No. |
| Read by | The editor only. |
| Format version | 1 (`RECENT_VERSION`). A file of another version is refused by name and left as it is, and the project still opens. |

## looked.yaml

Not a project file, and not a camera's: one per project per person, beside `session.yaml`, holding the one number the Night Shift cue counts.

| | |
|---|---|
| Where | `<data_dir>/Blueprint/projects/<hash of root>/looked.yaml`, the directory `session::path_for` gives (`~/.local/share` on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on Windows). |
| What it holds | `version: 1` and `seq`: **the oldest operation-log `seq` this person has not been shown**. `0` is the log's first line, so nothing shown reads as the first change unseen. |
| Written by | The editor, when a follow's ease lands on an agent's applied change and on every Look that frames one (or names a change that has no box to frame). `Looked::saw` only moves it forward. Each write is atomic (`atomic_file::write`). A write that fails — a read-only data directory, a full disk — is said once on the status line as `NOT SAVED: what you have looked at: <reason>`, the same shape `session.yaml`'s own failed write uses, and is not retried every frame. |
| Live reload | No. It is read when the project is opened and when it changes, and it is about one person's sitting: another window or another machine has its own. |
| Read by | The editor only (`looked::Looked`, read by `follow_the_chip` and `look_at_what_is_unseen`). |
| Format version | 1 (`LOOKED_VERSION`). A file of another version reads as nothing seen — a count that is too high shows a person something they have already looked at, which costs a glance; one that is too low hides what the agent wrote. |

## editor.yaml and settings.yaml

The editor's settings, in two files that are laid over the built-in defaults, key by key: the user's `settings.yaml` first, then the project's `editor.yaml`. A key set in both takes the project's; a key a file leaves out comes from the layer below.

| | |
|---|---|
| Where | The user's layer: `<config_dir>/Blueprint/settings.yaml` (`~/.config` on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on Windows). The project's layer: `assets/blueprint/editor.yaml`. |
| What it holds | Only the keys a file sets, each optional: `theme` (`ToolDark`, `Parchment` or `HighContrast`; it recolours the whole editor live, the terminal's text and ANSI colours included), `syntax_theme` (the Settings screen's **Code colours** row: a **palette** laid on the skin, not a skin, so the theme still decides the ground and the text. `skin` (the theme's own colours, the default), the named palettes `monokai`, `solarized` and `github` (those palettes' published hues, as light or dark as the theme lets them read), or gooey's `warm`, `cool`, `mono` and `separated`: the colours the code editor gives a key, a string, a number, a keyword, a reference, a function and a type in a file open in the Files workspace, applied live to every open editor; a comment, an operator and an error keep their colours in every palette, and gooey's contrast search still runs, so a palette chooses hue and never whether the bar is met), `text_scale` and `interface_scale` (0.5 to 3.0; 1.0 is as designed), `reduced_motion`, `show_grid` (draw the map's grid; on by default) and `grid_strength` (0.1 to 1.0; how strongly the grid is drawn); and the terminal's `terminal_text_scale` (0.5 to 3.0; 1.0 is the size it ships at, and the shell is told the rows and columns the new size leaves), `terminal_cursor` (`Block`, `Underline` or `Bar`: the caret when a program asks for none; a program that asks, as vim does, still gets its own), `terminal_cursor_blink` (on by default), `capture_issue` (off by default; on, a `Cmd+D` capture is copied into `capture_issue_repo`, committed on a branch of its own, pushed, and opened as a GitHub issue with its pictures, and an empty checkout means captures stay local), `terminal_scrollback` (100 to 100,000 lines each terminal keeps; 5,000 by default), `terminal_agent` and its `terminal_agent_command` ([agents](agents.md#start-an-agent-in-dark-factorys-terminal)), and `terminal_shell` with `terminal_shell_args` (the program a new terminal tab runs and its arguments, as VS Code's default profile; `$SHELL` when the key is left out, tabs already open keep the shell they started with, a shell named in the project's file brings its own arguments and not the person's, and no Settings row has them because the screen has no text field). Example: `version: 1`, `text_scale: 1.5` and `reduced_motion: true`, one to a line. Also `keymap`, a table from a command's id (`file.save`) to the chord that now runs it; the keymap screen writes it and refuses a chord another command has. The editor's key dispatcher follows it: a rebound command answers to its new chord and no longer to the old one, in the running editor, and the command palette, the `K` overlay and an agent's `run_command` name or press the new chord. A command the file leaves out keeps its default, and deleting the entry gives the default back. |
| Written by | A person, or the settings screen (`Cmd/Ctrl+,`), which sets or resets one key at a time and leaves the rest of the file as it is. A file that does not read is never written over. |
| Live reload | Yes, in the editor: it looks at both files while it runs, so an edit, a deleted key or a deleted file changes the running editor at once. A file that does not read (not YAML, an unknown key, a value out of range, another version) keeps that layer's last good content, is refused in `blueprint_state.reloads` with the file and the field, and is a problem on the status line. The game does not read it. |
| Read by | The editor only (`settings::sync_settings`, resource `EditorSettings`). |
| Format version | 1 (`SETTINGS_VERSION`). An old file with fewer keys still reads; a file of another version is refused by name. |

Three more keys, each optional:

- `view:` — the Map camera: `zoom_min` (the nearest it comes, metres of height; above 0, default 0.25), `zoom_max` (the furthest on an ordinary map, metres; above `zoom_min`, default 80), `zoom_step` (one wheel notch's factor, above 1, default 1.2), `pan_speed` (heights of the view a held pan key crosses a second, above 0, default 0.89) and `yaw_step_deg` (one turn of a piece, above 0 up to 90, default 15). A file that sets one is held to the defaults for the others. They apply at once.
- `keymap:` — besides every command's id, the editor's **fixed chords** take an id too, and a rebinding works at once: `app.quit`, `settings.open`, `goto.open`, `palette.open`, `palette.open_alt`, `console.open`, `profile.open`, `problems.show`, `issue.compose`, `report.developers`, `report.project`, `interface_scale.up`, `interface_scale.down`, `interface_scale.reset`, `session.close_tab`, `session.reopen_tab`, `session.next_tab`, `session.previous_tab`, `shell.left_panel`, `shell.zen`, `terminal.find`, `terminal.clear`, `terminal.close_tab`, `terminal.collapse`, `terminal.maximise`, `agent.editor_dev`, `files.toggle_comment`, `layout.save_arrangement` and `layout.swap_back`. The Keymap screen lists them as rows like the commands, and refuses a clash with either.
- `editor_source` — the user's file only: an absolute path to a `bevy_dark_factory` checkout. Read only in a build with the `editor_dev` feature (development mode): a release reads no checkout, whatever the setting names, lists no row for it in Settings, and the file reads the same in every build. There it names where the editor reads its own chrome files live and where the editor development agent works, and Settings has an **Editor source checkout** row that writes it. Absent, it is the checkout the binary was built from, when that is still on disk. A path with no checkout is said once and the chrome stays the compiled copy.

## The editor's style sheet

The editor's own look — colours, the spacing scale, type sizes, dock widths, stacking order and each class's box — is one compiled style sheet: a base, `crates/bevy_dark_factory/src/style/editor.yaml`, with the chosen theme's `theme_parchment.yaml` or `theme_high_contrast.yaml` laid over it, and the theme wins key by key.

**A person and a project never restyle the editor** (owner, 2026-12-04).
The person's `<config_dir>/Blueprint/style.yaml` and a project's `assets/blueprint/editor_style.yaml` are not read.
A file that is still there stays on disk, untouched.
The editor says once at start, on the status line, `<path> is no longer read: the editor's look is its own` for the person's file, and a project's file is listed in `blueprint_state.reloads` (kind `project`) and on the status line as `assets/blueprint/editor_style.yaml is no longer read: a project cannot restyle the editor`.
Person settings (theme, text and interface size, keymap, dock layouts, arrangements) and the project's `editor.yaml` settings layer stay.

| | |
|---|---|
| Where | The two files above, compiled into the editor. A release draws the compiled copies and reads no checkout; a build with `editor_dev` (development mode) reads them from the checkout, which `editor_source` in `settings.yaml` can name. |
| What it holds | `version: 1`, then any of `skin:` (gooey's skin fields: colours, the surface ladder, tones, `spacing`, `radii`, motion, or the three-colour `seed` below; its `syntax_theme` is the setting's to decide, so a layer that sets it is overwritten by `syntax_theme` in `settings.yaml`, as `text_scale` is), `metrics:` (`type` sizes per role, `layout` measures, `z` stacking, `ink` ladder steps) and `rules:` (`".chrome-chip": {padding: !Step 0}`, CSS-like selectors on the classes the editor's nodes carry). A layer states only what it changes. |
| Live reload | Only in an `editor_dev` build, through `chrome_files::ChromeFollowPlugin` (development mode): it follows the checkout's chrome folders every 100 ms and draws an edit about a quarter of a second after the save. A release draws its compiled copies and nothing can change them. A `layout` or `z` measure a panel reads where it is spawned rebuilds the open workspace's panels in place, except `bar_h` and `divider_w`: the chrome bar and status band rewrite their own height and the shell's split rewrites its thickness on the spot, so those two follow the file with no rebuild and the `Frame` entity is the one it was (#756). A base or theme sheet that does not read keeps its last good content and is refused in `chrome_files::ChromeVerdicts` and on the status line as `<path>:<line> refused: <reason>`. `Cmd/Ctrl+Alt+I` (`view.inspect_style`) and `blueprint_ui_style_inspect` name the rule and the line that styled the node under the pointer; a click on a rule copies its `path:line`. |
| Read by | The editor only (`style::apply_style`). |
| Format version | 1 (`STYLE_VERSION`). A layer of another version is refused by name. |

**A skin from three seeds** (`skin.seed`, #754). Instead of naming every colour, a layer may state `skin.seed: {background, text, accent}`, three opaque colours, and `bevy_gooey` derives the surfaces, the borders, the secondary text, the hover and press fills and the focus ring from them (Rune's `Kit::from_palette`). A seed states colours only: the sizes, the spacing, the motion and the editor's own tones (`key`, `label`, a grid line) stay the sheet's, and a seed that would leave a pair below WCAG 2.2's contrast floors is **refused by name** (`text on surface 3.9:1`) and the last good skin stays drawn, the way a layer that fails to read already does. `blueprint_state.skin` says which seed is drawn and lists the pairs a refused one named. The three shipped themes stay literal files: no seed expresses Parchment's warm hue or High contrast's 7:1.
