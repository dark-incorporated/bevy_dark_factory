//! **bevy_dark_factory** — a standalone world-building editor.
//!
//! It opens a *project directory*, not a game: `blueprint/vocab.yaml` says what tokens exist,
//! `blueprint/library.yaml` says what can be placed, meshes resolve under the same root, and the map it
//! writes is `blueprint_model::map::Map` — which any engine can read, because the schema crate has no
//! engine in it. `crates/blueprint_model/tests/engine_free.rs` fails the build if that stops being true.
//!
//! ```text
//! bevy_dark_factory [project-dir] [map-name] [--kit <name>]
//! ```
//!
//! The second argument is a **name**, not a filename: `bevy_dark_factory . site_67` opens (or starts)
//! `assets/blueprint/site_67.map.yaml`. Names are snake_case and are *forced* into it rather than
//! checked, so there is no path through this program on which a map is called something the
//! filesystem and the schema disagree about. Both arguments default, so a bare
//! `cargo run -p bevy_dark_factory` from the workspace root opens the shipped library.
//!
//! # Why it is a separate binary and not a mode of the game
//!
//! `sim_harness.rs` is the precedent: the same plugin graph, a different entry point, *"not a second
//! code path"*. An editor welded into the game inherits the game's title screen, its save system, its
//! camera rules and its notion of what a level is — which is exactly how the F7 Site editor ended up
//! only able to edit one hub. The reusable part is the schema and the solvers, and those live in
//! `blueprint_model` where a second game can have them.
//!
//! # Before writing any Bevy here, read the vendored 0.20 source
//!
//! Not bevy.org, which tracks `main`. `CLAUDE.md` lists the traps this project has already paid for;
//! the two that bite an editor hardest are that **a `Single<.., With<Camera3d>>` silently skips its
//! system** when a second 3D camera exists, and that **every run condition is evaluated** — no
//! short-circuit — so a bare `Res<T>` in a `.run_if` panics whenever that resource is absent.

//! # A library as well as a binary
//!
//! **So the editor can be tested without a screen.** Every system here reads and writes resources,
//! which is exactly what an `App` in a test can drive — but a bin-only crate has nothing an
//! integration test can link against, so the only way to check a system was wired at all was to run
//! the editor and look at it. That meant taking over the machine's keyboard and display to answer
//! questions like "is this resource registered", which is both slow and rude.
//!
//! The game crate made the same split for the same reason, and the workspace's testing notes say so. `main.rs` keeps only
//! argument parsing and the app; everything else lives here, where `tests/` can reach it.

pub mod activity_bar;
pub mod agent_guide;
pub mod agent_marks;
pub mod anim_cache;
pub mod anim_plots;
pub mod anim_stage;
pub mod anim_tab;
pub mod anim_view;
pub mod anim_watch;
pub mod args;
#[cfg(feature = "asset_spike")]
pub mod asset_spike;
pub mod badges;
pub mod build;
pub mod build_view;
pub mod catalog;
pub mod checks;
pub mod chords;
// **The editor's own log, in the window** (#509).
pub mod console;
pub mod chrome;
// **The chrome files, read from one table** (HC-04, #771).
pub mod chrome_files;
// **A checked patch of the chrome files, with undo and a state to read the verdict from** (HC-11, #778).
pub mod chrome_patch;
// **The defaults, settings and dock layouts, read as chrome files** (HC-16, #783).
pub mod chrome_defaults;
pub mod chrome_keys;
// **The editor's faces, read as chrome files** (HC-17, #784).
pub mod chrome_fonts;
// **Monokai, Solarized and GitHub as gooey syntax themes**, for the Code colours row (#610).
pub mod code_palette;
pub mod command_palette;
pub mod crosslinks;
pub mod nav;
pub mod goto;
pub mod command_run;
pub mod hands;
pub mod commands;
pub mod compass;
pub mod compose;
pub mod compose_labels;
pub mod confirm;
#[cfg(all(feature = "bevy_orca", feature = "bevy_stigmergy"))]
pub mod crowd_preview;
pub mod decide_labels;
pub mod decision_model;
#[cfg(feature = "debugger")]
pub mod dev_brp;
// **Development mode** (HC-04, #771): the one thing `main` adds under `cfg!(feature = "editor_dev")`.
pub mod dev_mode;
// **The editor's development tools** (HC-06, #773): added by `DevModePlugin`, as `dev_brp` is.
pub mod dev_tools;
pub mod devshot;
pub mod editor;
pub mod editor_tree;
pub mod file_outline;
pub mod files;
pub mod files_lang;
pub mod files_lsp;
pub mod files_panel;
pub mod files_menu;
pub mod draft;
pub mod autosave;
pub mod files_search;
pub(crate) mod followed_files;
pub mod ops_files;
pub mod ops_files_verbs;
pub mod inspector_view;
pub mod night_shift;
pub mod outliner;
pub mod library_browser;
pub mod game_ui_preview;
pub mod game_view;
pub mod agent_view;
pub mod audit_view;
// **A hand-back the person kept becomes a benchmark task draft** (BM-07, #417).
pub mod bench_draft;
pub mod dock_float;
pub mod inspector_follow;
pub mod shell_rails;
pub mod shell_view;
pub mod app_verbs;
pub mod menu_bar;
pub mod one_line;
pub mod empty_state;
pub mod family_host;
#[cfg(feature = "bevy_elements")]
pub mod family_panel;
pub mod log_filter;
pub mod log_file;
pub mod startup_probe;
#[cfg(feature = "bevy_elements")]
pub mod environment;
pub mod fill;
pub mod follow;
pub mod marked;
pub mod declared_hold;
pub mod reveal;
pub mod filter;
pub mod exit_watchdog;
#[cfg(feature = "debugger")]
pub mod guided;
pub mod guide_template;
#[cfg(feature = "debugger")]
pub mod tour;
pub mod harness;
pub mod help;
pub mod icons;
pub mod keys;
pub mod launcher;
pub mod legacy;
pub mod label_booth;
pub mod label_suggestion;
pub mod labels;
pub mod marks;
pub mod new_project;
pub mod add_meshes;
pub mod picker;
pub mod picking;
pub mod notice;
pub mod jobs;
pub mod live;
pub mod loading;
pub mod looked;
pub mod present;
pub mod style;
pub mod art_under;
pub mod style_inspect;
pub mod style_proposals;
pub mod style_followed;
pub mod ops;
pub mod ops_help;
pub mod ops_view;
#[cfg(feature = "debugger")]
pub mod ops_brp;
pub mod ops_compose;
pub mod ops_kit;
pub mod ops_piece;
pub mod ops_stamp;
pub mod ops_plan;
pub mod ops_relations;
pub mod ops_repetition;
#[cfg(all(feature = "bevy_orca", feature = "bevy_stigmergy"))]
pub mod ops_crowd;
#[cfg(feature = "bevy_carnage")]
pub mod ops_destructible;
pub mod ops_data;
pub mod ops_label_vlm;
pub mod ops_labeller;
pub mod ops_tile_page;
#[cfg(feature = "bevy_speech_bubbles")]
pub mod ops_dialogue;
#[cfg(feature = "bevy_siren")]
pub mod audio_panel;
#[cfg(feature = "siren_semantic")]
pub mod semantic_library;
#[cfg(feature = "bevy_siren")]
pub mod semantic_panel;
pub mod balloon;
pub mod ops_family;
#[cfg(feature = "bevy_light_grid")]
pub mod light_overlay;
#[cfg(feature = "bevy_light_grid")]
pub mod ops_light;
#[cfg(feature = "bevy_lights")]
pub mod ops_pool;
#[cfg(feature = "bevy_lights")]
pub mod light_view;
#[cfg(feature = "bevy_lights")]
pub mod fixture;
pub mod layout_arrangements;
pub mod palette_menu;
pub mod pie;
pub mod piece_menu;
pub mod theme_ink;
pub mod ui;
pub mod ui_budget;
pub mod ui_skin;
pub mod ops_terrain;
pub mod ops_volume;
#[cfg(feature = "isomesh")]
pub mod volume_mesh;
pub mod map_files;
pub mod ops_forest;
#[cfg(all(feature = "bevy_flora", feature = "bevy_elements"))]
pub mod forest_season;
#[cfg(feature = "bevy_flora")]
pub mod forest_view;
pub mod ops_tree;
pub mod ops_water;
pub mod terrain_view;
pub mod note_card;
pub mod notes_view;
// **The brief an agent works a note from** (#715, NS-20): bounded, built at the reading and never stored.
pub mod note_brief;
pub mod checks_view;
pub mod problems_view;
pub mod oplog_index;
pub mod oplog_view;
pub mod data_view;
pub mod reference_view;
// **The editor relaunches itself on a new build, for the editor development agent** (`editor/relaunch`, development mode only).
pub mod relaunch;
pub mod reload_files;
pub mod restore_view;
pub mod loop_clock;
pub mod report;
pub mod report_inbox;
pub mod report_issue;
pub mod ops_play;
pub mod ops_notes;
pub mod ops_board;
pub mod ops_design;
pub mod design_areas;
pub mod design_templates;
pub mod design_view;
pub mod ops_people;
pub mod ops_scripts;
pub mod ops_runs;
pub mod profile;
pub mod project;
pub mod project_assets;
pub mod project_index;
pub mod project_page;
pub mod prose;
pub mod recent;
pub mod trusted;
pub mod scale_chords;
pub mod screen;
pub mod selection;
pub mod keymap_screen;
pub mod project_config;
pub mod setting_catalogue;
pub mod settings;
pub mod settings_screen;
pub mod sequencer;
pub mod session;
pub mod snip;
pub mod stage_panels;
pub mod after_edit;
// **A note's claim as the checks the after-edit runner asks** (#714, NS-19).
pub mod declared_turns;
// **Every agent turn as one record, for training the decision model** (DL-01, #460): the file format, and the editor's side of it.
pub mod turn_store;
pub mod turn_ledger;
// **The questions each turn carries** (DL-03, #462): worded in the decision model's own shapes, with the engine's answers beside them.
pub mod turn_questions;
// **Engine-made defects on kept scenes, and the turns that fixed what an assessor flagged** (DL-05, #464): negatives with known answers.
pub mod assess_fix;
pub mod perturb;
// **The assessor** (DL-04, #463): a model grades each turn's questions, in its own process.
pub mod turn_assess;
// **The training set** (DL-06, #465): the ledger's tiers resolved, as Valen's JSONL, split by scene so a scene is never on both sides.
pub mod turn_export;
// **The label report** (DL-08, #467): whether the set is worth training on, and what the assessor costs.
pub mod label_report;
pub mod steps;
// **A grouped agent turn, opened into its steps** (UX-08, #739): the three levels the history and the card draw,
// read off the log once when the hand-back groups the turn.
pub mod turn_steps;
// **The blocker table** (UX-09, #743): the changes an undo would take back or is refused by, one row each, with
// who made it — drawn under the history by a jump's own question, and shared with the agent's ask (UX-10).
pub mod history_blockers;
// **An agent asks before it takes back a person's change** (#744): `undo_ask` and `undo_answer`, the rule the two
// doors read, and the AGENT block's row that shows the question.
pub mod undo_ask;
pub mod undo_ask_view;
pub mod stages;
pub mod surface;
// **A shell in the editor's own window** (`Ctrl+\``): a PTY, a VTE parser and a compact dock.
// `terminal/` is the engine (no Bevy in `pty.rs`/`grid.rs` beyond a `Color`), `terminal_pane.rs` is the
// dock and `terminal_view.rs` is what draws it and swallows its keys; `terminal_agent.rs` is the agent a
// tab starts and its self test, and `agent_resume.rs` is the record of which session a project had running.
// See `terminal/mod.rs`.
pub mod agent_resume;
// **The MCP servers an agent session has** (#484): the editor's own plus whatever the project declares, as one set the
// card shows and the config carries. omp has no allow-list at v18.16.0, so scoping it is requested upstream
// (`can1357/oh-my-pi#19573`) and this module is the editor's side of the answer.
pub mod agent_servers;
pub mod terminal;
pub mod terminal_agent;
pub mod terminal_pane;
pub mod terminal_view;
pub mod thumbs;
pub mod map_thumbs;
pub mod tiles;
pub mod toolbar;
pub mod token_prompt;
pub mod update;
// **The GitHub connection** (#498): the account and repository the editor acts as, the token it holds or
// the stated reason it holds none, and a check that tells a missing token from a refused one from a
// repository it cannot reach. `github` is the value and the four answers; nothing here draws.
pub mod github;
// **An issue composed in the editor** (#499): six named sections, the Markdown composed from them, a
// preview that is the bytes filed, a draft that survives a restart, and one create through the
// connection above. `issue_compose` is the value and its filing; nothing here draws.
pub mod issue_compose;
// **The composer's dialog** (#499): six fields, the preview that is the bytes filed, Save draft, and
// File issue. `issue_compose` is the value and the filing; this is the panel that drives them.
pub mod issue_compose_panel;
pub mod view;
// **A view the Night Shift changed is a lease the person can end with one press** (UX-13, #742).
pub mod view_lease;
// **A panel is a view file** (HC-09, #776): `src/views/<view>.yaml` read through the chrome files, and the registry it is built from.
pub mod view_host;
pub mod view_widgets;
// **Every drawn word is data** (HC-07, #774): `src/words/<area>.yaml`, read through the chrome files.
pub mod words;
pub mod workspace;
pub mod watch;
pub mod window_frame;
pub mod wish_view;
pub mod workspace_panels;
pub mod world_lists;
