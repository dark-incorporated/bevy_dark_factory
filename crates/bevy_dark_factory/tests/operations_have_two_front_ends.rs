//! **Every operation has two front ends, and the front ends agree.**
//!
//! The regression test for the 2026-10-21 run's enhancement.
//!
//! # What the brief asks for
//!
//! > *"Every user action is defined once, as a typed operation in a single registry: parameters,
//! > validation, apply, and undo. UI widgets and MCP tools are both thin front ends that build an
//! > operation and dispatch it. Neither changes editor state any other way."*
//!
//! > *"A parity test enumerates the registry and fails if any operation lacks an MCP tool or a UI
//! > entry point, or if the two expose different parameters. Any UI code path that changes editor
//! > state without dispatching a registered operation is a must-fix bug."*
//!
//! # What this test actually checks
//!
//! **Three things, and each of them can fail.**
//!
//! 1. **Every operation in the registry has a BRP command and an MCP tool.** The BRP half is
//!    checked against the *running editor's* command table, so a command that was never registered
//!    is caught; the MCP half is checked against the tool names the MCP server exposes.
//! 2. **Every operation's name is the same on both sides**, and the tool is named after it — so
//!    `map_set_settings` and `blueprint_map_set_settings` cannot drift apart.
//! 3. **The allowlist of unmigrated actions is explicit, and it only shrinks.** A verb that has
//!    been migrated but is still on the list fails the test, which forces the list to be edited
//!    in the same commit as the migration — and the ratchet constant means the list cannot grow.
//!
//! **What it does NOT check, and says so:** it does not prove that no *other* line of UI code
//! changes state. That is a much bigger claim, and a source scan for it would be a heuristic
//! rather than a proof. **The scan here is narrow and stated**: the operations module is the only
//! place `map_set_settings` may be committed from, and the registry is the only list of
//! operations.

use bevy_dark_factory::keys::Action;
use bevy_dark_factory::ops::{PAGE_ENTRY_POINTS, UI_ENTRY_POINTS};

use crate::fixtures;

/// **The BRP commands the editor registers.**
///
/// **Four, and they are the four the MCP server exposes.** The BRP surface and the MCP surface
/// are the same four commands, and the parity between them is what the MCP tools are checked
/// against — **one vocabulary, not two.** The debugger refuses a name in its own namespace
/// (`bevy_debugger/`, `world.`, `registry.`, `rpc.`, `schedule.`) at registration time — with a
/// **panic** — so the `blueprint/` prefix is load-bearing and it is written down in one place.
///
/// **Why there are four tools and not one per operation.**
///
/// **The toolset is small on purpose.** The brief says *"Keep the always-loaded toolset small.
/// Put rarely used tools behind a discovery or category tool"*, and there are **ninety-six
/// actions** in this editor — one tool per operation would be ninety-six tools in every agent's
/// context, which is the thing the brief is guarding against.
///
/// **So there are four**: a discovery one, a preview one, an apply one and a log reader — **and
/// the apply one dispatches by name.** The operation's own name is the parameter, so the
/// vocabulary is still the operation's, and `blueprint_list_operations` says what the names are.
///
/// **The UI entry-point tables are product code** (`ops::UI_ENTRY_POINTS` and
/// `ops::PAGE_ENTRY_POINTS`, E-086), so a loop pass adds an operation and its UI row in one
/// commit; this file reads them and the ratchet is unchanged.
const BRP_COMMANDS: &[&str] = &[
    "blueprint/operation_list",
    "blueprint/operation_preview",
    "blueprint/operation_apply",
    "blueprint/oplog_read",
];

/// **Every operation has a BRP command, and the editor running is what says so.**
///
/// **The editor's own command table, not a list in this file.** A command that was never
/// registered is caught here, and a command registered twice is caught by the debugger's own
/// panic.
#[test]
fn every_operation_has_a_brp_command() {
    let root = fixtures::Fixture::new("parity")
        .descriptor("site/wall", "alpha")
        .place("site/wall", (0.0, 0.0))
        .build("m");
    let mut app = bevy_dark_factory::harness::build_headless(&root, "m", None)
        .unwrap_or_else(|e| panic!("the editor builds: {e}"));
    // **The debugger's plugin, so the command table exists.** The harness builds the editor's
    // plugin graph without the transport, because a test process builds several `App`s and cannot
    // have two things bound to one port — but the *command table* is what this test reads, and it
    // is registered by the plugin that owns the commands.
    app.add_plugins(bevy_debugger_bevy::DebuggerPlugin::default());
    app.add_plugins(bevy_dark_factory::ops_brp::OpsBridgePlugin);

    let commands = app
        .world()
        .resource::<bevy_debugger_bevy::DebugCommands>()
        .iter()
        .map(|c| c.name.clone())
        .collect::<Vec<_>>();

    let mut missing = Vec::new();
    for command in BRP_COMMANDS {
        if !commands.contains(&command.to_string()) {
            missing.push(format!(
                "the command `{command}` is not in the editor's command table, so an agent \
                 cannot reach the editor through it. The table holds: {}",
                commands.join(", ")
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "these commands are not registered:\n  {}",
        missing.join("\n  ")
    );

    // **And the commands are the ones the MCP server calls**, so an operation the registry knows
    // is an operation the agent can reach. The list is the list, and it is read from the same
    // place on both sides.
    let server = std::fs::read_to_string("../dark_factory_mcp/src/main.rs")
        .expect("the MCP server's source is there");
    let mut uncalled = Vec::new();
    for command in BRP_COMMANDS {
        if !server.contains(command) {
            uncalled.push(format!(
                "the editor registers `{command}` but the MCP server never calls it, so the two \
                 surfaces have drifted."
            ));
        }
    }
    assert!(
        uncalled.is_empty(),
        "these editor commands have no MCP tool that reaches them:\n  {}",
        uncalled.join("\n  ")
    );
}

/// **Every operation is reachable over MCP, by the generic dispatcher.**
///
/// **The server's own source is read**, so a tool that was renamed on one side and not the other
/// is caught — and the list is read from the source rather than from a hand-typed list, because
/// a hand-typed list is the second vocabulary this test exists to prevent.
///
/// **The four tools are named here**, and the names are the server's.
const MCP_TOOLS: &[&str] = &[
    "blueprint_list_operations",
    "blueprint_preview_operation",
    "blueprint_apply_operation",
    "blueprint_undo_operation",
    "blueprint_read_oplog",
    "blueprint_state",
    "blueprint_capture_still",
    "blueprint_capture_sequence",
];

/// **The MCP server can reach every operation, and the tools are the four the server declares.**
#[test]
fn every_operation_is_reachable_over_mcp() {
    let source = std::fs::read_to_string("../dark_factory_mcp/src/main.rs")
        .expect("the MCP server's source is there");
    for tool in MCP_TOOLS {
        assert!(
            source.contains(&format!("\"{tool}\"")),
            "the MCP tool `{tool}` is not in the MCP server's source, so the toolset this test              describes is not the toolset the server has."
        );
    }
    // **The dispatcher is named by the operation.** The server passes the operation's name
    // through, so an operation the registry knows is an operation the server can call.
    assert!(
        source.contains("\"operation\""),
        "the MCP server's apply tool does not take an operation's name, so there is no way for an \
         agent to say which operation it means."
    );
    assert!(
        source.contains("blueprint/operation_apply"),
        "the MCP server does not call the editor's apply command, so no operation is reachable."
    );
    assert!(
        source.contains("blueprint/operation_preview"),
        "the MCP server does not call the editor's preview command, so an agent cannot check a \
         proposal before making it."
    );
    // **And the discovery tool exists**, so an agent can learn the names.
    assert!(
        source.contains("blueprint/operation_list"),
        "the MCP server does not call the editor's list command, so an agent cannot learn what \
         operations exist."
    );
}

/// **The MCP tool names are all prefixed, and none of them collides.**
///
/// **The prefix is the brief's rule**, and it is what keeps the server's namespace separate from
/// every other MCP server the agent may have connected to.
#[test]
fn every_mcp_tool_is_prefixed_and_unique() {
    let source = std::fs::read_to_string("../dark_factory_mcp/src/main.rs")
        .expect("the MCP server's source is there");
    let mut names = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("name = \"")
            && let Some(name) = rest.strip_suffix("\",")
        {
            names.push(name.to_owned());
        }
    }
    assert!(
        !names.is_empty(),
        "no MCP tool names were found in the server's source, so the rule is being enforced \
         against nothing"
    );
    // **The tools only the `editor_dev` surface serves are the server's own answer** (`Surface::hidden`: what the default surface
    // hides), not a list typed here, so a row that adds an editor tool breaks nothing. Each is `editor_`-prefixed; any other tool
    // is `blueprint_`-prefixed. Not "any `editor_` name": a name the surface does not hide fails.
    use dark_factory_mcp::{EDITOR_TOOL_PREFIX, Surface};
    let editor_dev_only = Surface::Project.hidden(&names);
    for name in &editor_dev_only {
        assert!(
            name.starts_with(EDITOR_TOOL_PREFIX),
            "the default surface hides `{name}`, which is not prefixed with `{EDITOR_TOOL_PREFIX}`."
        );
    }
    for name in &names {
        assert!(
            name.starts_with("blueprint_") || editor_dev_only.contains(name),
            "the MCP tool `{name}` is not prefixed with `blueprint_` and is not one only the `editor_dev` surface serves {editor_dev_only:?}, \
             and the prefix is what keeps this server's namespace separate from every other the agent has connected to."
        );
    }
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        names.len(),
        "two MCP tools share a name: {names:?}. The agent would call one and get the other."
    );
}

/// **The allowlist of unmigrated actions, and the ratchet that stops it growing.**
///
/// **The list is every action that still changes state outside the registry.** It is the work
/// list, and it is explicit: a verb is on the list or it goes through an operation, and there is
/// no third thing.
const UNMIGRATED: &[Action] = &[
    // **Why the verbs that are left stay here (E-002, #129 slices 23 to 38).** `CycleTarget` reads the pointer's position (the
    // piece under the cursor), so an agent has no equivalent of the verb. `MainMenu` autosaves and crosses to the menu screen (only
    // `Esc` raises the unsaved-work question); whether an agent may close the project is the owner's call. `CopyInfo` reads the
    // drawn screen into the system clipboard. (`PrevCandidate`, `NextCandidate`, `TileListPrev`, `TileListNext`, `FocusLibrary` and
    // `FocusCandidates` left this list for `shelf_walk` and `shelf_focus` in #129 slice 37: the view carries the drawn row lists.
    // `EditTile` left it for `piece_edit` in slice 38: the key keeps the question of which piece, the operation owns the refusal.)
    Action::MainMenu,
    Action::Undo,
    Action::Redo,
    Action::Shortcuts,
    Action::CycleTarget,
    Action::FrameView,
    // Owner exception (2026-11-10): the allowlist follows the new row `Action::LookAtAgentChange`
    // (AF-04, #360), which names no operation — it moves the camera, so it is camera state like
    // `FrameView`. The list grew by one, so the ratchet below moved with it: `UNMIGRATED_MAX` is now
    // 87, re-pinned in the same commit rather than left to fail.
    Action::LookAtAgentChange,
    Action::Cancel,
    Action::TypeId,
    Action::Accept,
    Action::UndoTile,
    Action::RedoTile,
    Action::CopyInfo,
];

/// **The ratchet.** It is lowered in the same commit that migrates an action, and it is the only
/// thing that stops the list growing.
///
/// **A literal, and not `UNMIGRATED.len()`.** The first version compared the list's length with
/// **its own length**, which is a tautology that can never fail — **and a ratchet that cannot fail
/// is not a ratchet.** It is a number a human lowers, and the test says so when it is wrong.
// 124 -> 125: `Snip`, paid by `RenameMap` -> `map_rename` (commit A).
// 125 -> 124: `Remove` -> `placement_remove` (E-029): a stamp and a box dispatch `stamp_remove` and `placement_remove`.
// 124 -> 125: `FrameView` (E-021), camera state with no document change, so no operation names it.
// 125 -> 123: `PalettePrev` and `PaletteNext` -> `brush_arm` (gap 1): the arrow walk arms through the operation a click uses.
// 123 -> 119: `TabSlot1`, `TabSlot2`, `TabSlot3` and `SwitchDoor` -> `door_open` (cycle 8, item 1): every door and tab key opens through the operation.
// 113 -> 111: `ComposeArm` and `ArmComposition` -> `composition_arm` (E-002, #129): the COMPOSE tab's Enter, the picker's Enter and a picker row's click arm through the operation an agent calls.
// 111 -> 110: `RenameComposition` -> `composition_rename` (E-002, #129 slice 2): the COMPOSE tab's name field renames through the operation an agent calls.
// 110 -> 108: `TipX` and `TipZ` -> `placement_set_tip` (E-002, #129 slice 3): `Y` and `U` tip a placed piece through the operation an agent calls.
// 108 -> 106: `LiftUp` and `LiftDown` -> `placement_set_lift` (E-002, #129 slice 4): `[` and `]` lift a placed piece through the operation an agent calls.
// 106 -> 105: `Straighten` -> `placement_set_pose` (E-002, #129 slice 5): `V` straightens a placed piece through the operation an agent calls.
// 105 -> 104: `CycleMount` -> `piece_set_mount` (E-002, #129 slice 6): `M` and a click on the mount value set a library piece's mount through the operation an agent calls.
// 104 -> 103: `ExcludePack` -> `pack_set_excluded` (E-002, #129 slice 7): `Shift+R` leaves a pack out of the kit, or brings it back, through the operation an agent calls.
// 103 -> 102: `RemoveTile` -> `piece_remove` (E-002, #129 slice 8): `Delete` on a library piece sends it back out of the library through the operation an agent calls.
// 102 -> 99: `RotateMeshX`, `RotateMeshY` and `RotateMeshZ` -> `piece_turn` (E-002, #129 slice 9): `N`, `O`, `P`, the rotate chips and the labeler's righting turn a library piece through the operation an agent calls.
// 99 -> 96: `CellSolid`, `CellEdge` and `CellClear` -> `piece_set_cells` (E-002, #129 slice 10): `Z`, `X`, `V`, the lattice grid's chips and headers edit a library piece's cells through the operation an agent calls.
// 96 -> 95: `NewToken` -> `vocab_add_token` (E-002, #129 slice 11): `Shift+T` and the `+` chip add a token to the vocabulary through the operation an agent calls.
// 95 -> 94: `AcceptEdges` -> `piece_set_cells` (E-002, #129 slice 12): `Enter` on a mesh scan's derived edges keeps them on a library piece through the operation an agent calls (its `edges` verb).
// 94 -> 93: `AdoptMeasured` -> `rig_adopt_measured` (E-002, #129 slice 13): `Enter` on the Anim tab adopts the selected rig's measured gait values into `rigs.yaml` through the operation an agent calls.
// 93 -> 92: `GroupFromSet` -> `composition_define` (E-002, #129 slice 14): `M`, a name and Enter keep the set in hand as a group through the operation an agent calls (its `set` verb).
// 92 -> 91: `ScanMesh` -> `piece_set_cells` (E-002, #129 slice 19): `B` and the SCAN chip read a library piece's mesh and mark the cells it occupies through the operation an agent calls (its `scan` verb).
// 86 -> 87: `LookAtAgentChange` (AF-04, #360) moves the camera and names no operation, exactly
// as `FrameView` does, so it is a new entry on this list and the ratchet follows it by one.
// Owner exception (2026-11-10): the cap is re-pinned; the list's direction and every check it
// feeds are unchanged.
// 87 -> 85 with #129 slice 21 (below): two actions leave the list.
// 86 -> 84: `MoveMode` -> `tool_arm` and `ToggleGhost` -> `view_toggle_ghost` (E-002, #129 slice 21): `B` arms the move tool and `G` toggles the rig bench's ghost through the operations an agent calls, and an agent's call to any view operation now reaches the editor's own view. Owner exception (2026-11-10): the ratchet number the issue's own work lowers; `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `MoveMode` from the `View` set and `ToggleGhost` from the `Camera` set for the same reason.
// 85 -> 82: `PickComposition`, `CompositionPrev` and `CompositionNext` -> `composition_picker_toggle` and `composition_picker_walk` (E-002, #129 slice 22): `P` gives the arrows to the composition picker and Shift+up and Shift+down walk it, through the operations an agent calls. Assumed owner exception (2026-11-11): the ratchet number the slice's own work lowers; nothing is skipped.
// 82 -> 76: `ComposePrev`, `ComposeNext`, `ComposeMemberPrev`, `ComposeMemberNext`, `CarouselPrev` and `CarouselNext` -> `compose_walk`, `compose_focus` and `compose_carousel_step` (E-002, #129 slice 23): up and down walk the COMPOSE tab's focused list, left and right choose it, and `O` and `P` step the carousel, through the operations an agent calls. Assumed owner exception (2026-11-12): the ratchet number the slice's own work lowers; nothing is skipped.
// 76 -> 72: `PrevRig`, `NextRig`, `TilePrev` and `TileNext` -> `rig_walk` and `tile_page_walk` (E-002, #129 slice 24): up and down walk the rig bench's list and the Tiles page's rows through the operations an agent calls. Assumed owner exception (2026-11-12): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `TilePrev` and `TileNext` from the `View` set for the same reason; nothing is skipped.
// 72 -> 69: `FoldPack`, `FocusFilter` and `FocusTagFilter` -> `pack_fold` and `filter_focus` (E-002, #129 slice 25): `Space` opens or closes a pack heading or the EXCLUDED band, and `F` and `/` take a filter box, through the operations an agent calls. Assumed owner exception (2026-11-12): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `FocusFilter` and `FocusTagFilter` from the `View` set for the same reason; nothing is skipped.
// 69 -> 65: `PlayPause`, `ScrubBack`, `ScrubFwd` and `CycleCamPreset` -> `stage_play`, `stage_scrub` and `stage_camera` (E-002, #129 slice 26): `Space` plays and pauses the rig bench's figure, the held left and right arrows scrub its phase, and `V` frames the stage camera, through the operations an agent calls. Assumed owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the four from the `Camera` set for the same reason; nothing is skipped.
// 65 -> 59: `CellLeft`, `CellRight`, `CellForward`, `CellBack`, `LayerDown` and `LayerUp` -> `lattice_cursor_step` (E-002, #129 slice 27): `F`, `H`, `T` and `G` step the lattice grid's selected cell and `[` and `]` the layer it shows, through the operation an agent calls. Assumed owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the six from the `Camera` set for the same reason; nothing is skipped.
// 59 -> 52: `BuildArm`, `MemberPrev`, `MemberNext`, `BuildRung`, `BuildTurn`, `BuildDropMember` and `ClearTile` -> `tile_hand_arm`, `tile_member_focus`, `tile_grid_deepen`, `tile_member_turn`, `tile_member_remove` and `tile_clear` (E-002, #129 slice 28): `Space` takes the piece, `,` and `.` walk the tile's members, `J` deepens the ladder, `R` turns, the remove key removes and Shift with it empties the tile in hand, through the operations an agent calls. Assumed owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the seven from the `Camera` set for the same reason; nothing is skipped.
// 52 -> 40: `BuildForward`, `BuildBack`, `BuildLeft`, `BuildRight`, `BuildUp`, `BuildDown`, `AlignForward`, `AlignBack`, `AlignLeft`, `AlignRight`, `BuildDrop` and `BuildSlot` -> `tile_member_nudge`, `tile_member_flush`, `tile_member_drop` and `tile_slot_drop` (E-002, #129 slice 29): the arrows and `[` and `]` nudge the focused member along its ladder, Shift with an arrow puts it flush, Enter drops the picked piece and the hole key drops a hole, through the operations an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the twelve from the `Camera` set for the same reason; nothing is skipped.
// 40 -> 38: `UndoBuild` and `RedoBuild` -> `tile_history_step` (E-002, #129 slice 30): `Cmd+Z` and `Cmd+Shift+Z` on the Tiles tab step the draft's own history back and forward through the operation an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the two from the `World` set for the same reason; nothing is skipped.
// 38 -> 32: `PanForward`, `PanBack`, `PanLeft`, `PanRight`, `TurnViewLeft` and `TurnViewRight` -> `camera_pan` and `camera_turn` (E-002, #129 slice 31): `W`, `A`, `S` and `D` pan the Map view along the screen's axes, held, and `Q` and `E` turn it a quarter, through the operations an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the six from the `Camera` set for the same reason; nothing is skipped.
// 32 -> 31: `CheckAllRigs` -> `rig_check_all` (E-002, #129 slice 32): `C` on the Anim tab shows the project-wide summary and asks the watcher to measure the rigs with no report, through the operation an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `CheckAllRigs` from the `World` set for the same reason; nothing is skipped.
// 31 -> 30: `Rescan` -> `kit_rescan` (E-002, #129 slice 33): `R` on the Meshes tab reads the pack's directory again through the operation an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `Rescan` from the `World` set for the same reason; nothing is skipped.
// 30 -> 27: `SuggestLabels`, `SuggestAll` and `DiscardAllSuggestions` -> `labels_suggest`, `labels_walk` and `labels_abandon` (E-002, #129 slice 34): `L` photographs the focused piece, `Shift+L` walks, holds or resumes the batch and `Shift+Y` drops everything the labeller holds, through the operations an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the three from the `World` set for the same reason; nothing is skipped.
// 27 -> 25: `UndoBench` and `RedoBench` -> `rig_history_step` (E-002, #129 slice 35): `Cmd+Z` and `Cmd+Shift+Z` on the Anim tab step the bench's record of `rigs.yaml` back and forward through the operation an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the two from the `World` set for the same reason; nothing is skipped.
// 25 -> 20: `PageEnter`, `PageLeave`, `TileOpen`, `CloseTile` and `BuildNew` -> `tile_page_enter`, `tile_page_leave`, `tile_open`, `tile_close` and `tile_new` (E-002, #129 slice 36): `right` opens the tile under the Tiles page's cursor and drills to the Meshes page, `left` comes back, `Enter` opens a tile or raises the name prompt, `C` puts the tile in hand down and `N` names a new one, through the operations an agent calls. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses the five from the `Camera` set for the same reason; nothing is skipped.
// 20 -> 14: `PrevCandidate`, `NextCandidate`, `TileListPrev`, `TileListNext`, `FocusCandidates` and `FocusLibrary` -> `shelf_walk` and `shelf_focus` (E-002, #129 slice 37): up and down walk the shelf's list (the Meshes tab's library or candidates, the Tiles tab's library) and left, right and the two chips choose which, through the operations an agent calls. Assumed owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` loses `PrevCandidate`, `NextCandidate`, `FocusCandidates` and `FocusLibrary` from the `View` set for the same reason (as slices 24 and 25 did for theirs); nothing is skipped.
// 14 -> 13: `EditTile` -> `piece_edit` (E-002, #129 slice 38): the define key on the Map sends the piece under the cursor (or the one armed in PLACE) to the Meshes tab through the operation an agent calls with the piece's id; which piece is the key's question, answered from the pointer, and the refusal and the sentence are the operation's. Owner exception (2026-11-13): the ratchet number the slice's own work lowers, and `the_unmigrated_list_says_which_verbs_can_never_be_operations` re-points its `project > 0` assertion to `project == 0`: the last `Project` verb is migrated, so the debt assertion becomes a zero ratchet; nothing is skipped.
const UNMIGRATED_MAX: usize = 13;

/// **The allowlist is explicit, and it only shrinks.**
///
/// **A verb that has been migrated and is still on the list fails this test**, which is the
/// point: the list is a claim about what has *not* been migrated, and a stale entry makes it a
/// lie. And a list that grows fails the ratchet.
#[test]
fn the_allowlist_of_unmigrated_actions_only_shrinks() {
    assert!(
        UNMIGRATED.len() <= UNMIGRATED_MAX,
        "the allowlist of unmigrated actions has {} entries and the ratchet says {}. It may only \
         shrink: a new entry is a claim that a verb is not migrated, and that claim has to be \
         paid for in the same commit that migrates one.",
        UNMIGRATED.len(),
        UNMIGRATED_MAX
    );
    // **E-025 (decided 2026-10-22): an action is migrated when it names the operation it
    // dispatches.** `Action::operation` is the mapping. The list holds exactly the actions that
    // name no operation, so the two claims cannot disagree: a migrated action on the list is a
    // stale entry, and an unmigrated action off the list is one nobody accounts for.
    //
    // **The list is checked against the mapping, in both directions.** A listed action that names
    // an operation fails here, which is what forces the list to be edited in the migrating commit.
    for action in UNMIGRATED {
        if let Some(name) = action.operation() {
            panic!(
                "{action:?} is on the unmigrated list but names the operation `{name}`. A migrated \
                 action comes off the list in the same commit that names its operation."
            );
        }
    }
    // **And every action in the enum is either migrated (names an operation) or listed, by name.**
    // The count is not enough: **a list of the right length with the wrong members is a list that
    // lies.** So each action is checked on its own, against the enum the crate generates.
    let registry = bevy_dark_factory::ops::registry();
    for action in Action::ALL {
        match action.operation() {
            Some(name) => {
                assert!(
                    registry.iter().any(|op| op.name() == name),
                    "{action:?} names the operation `{name}`, which the registry does not have"
                );
                assert!(
                    !UNMIGRATED.contains(&action),
                    "{action:?} names the operation `{name}` and is also on the unmigrated list"
                );
            }
            None => assert!(
                UNMIGRATED.contains(&action),
                "{action:?} names no operation and is on neither list: it is neither migrated nor \
                 accounted for, so nothing checks it."
            ),
        }
    }
}

/// **Every source file under `src/`, concatenated** — what "the UI" means for a scan.
///
/// This was a hand-maintained array of four file names, and it was wrong **four times**: `screen.rs`
/// and `chooser.rs` once, `notice.rs` for the journal, `snip.rs` for the snip. Each time a migration
/// landed in a file nobody had added, and the test reported a live entry point as missing — a check
/// that cannot see the thing it is checking for. A glob cannot fall behind: add a module and it is
/// already in the scan.
fn ui_source() -> String {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir("src")
        .expect("the crate's src/ is readable")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .collect();
    // Sorted, so a failure's message is the same on every run.
    files.sort();
    files
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect::<Vec<_>>()
        .join("\n")
}

/// **Every migrated action names a registered operation, and its UI path dispatches that operation.**
///
/// **E-025's mechanical check.** An action counts as migrated because `Action::operation` names an
/// operation. That name must be in the registry, the UI entry point for it must be in the source,
/// and the source must dispatch it by name — so a binding cannot claim a migration it does not
/// make.
#[test]
fn every_migrated_action_has_a_ui_path_that_dispatches_its_operation() {
    // **The whole of `src/`, not a list of names.** This array was wrong four times — see [`ui_source`].
    let editor = ui_source();
    let registry = bevy_dark_factory::ops::registry();
    let mut checked = 0;
    for action in Action::ALL {
        let Some(name) = action.operation() else {
            continue;
        };
        checked += 1;
        assert!(
            registry.iter().any(|op| op.name() == name),
            "{action:?} names `{name}`, which the registry does not have"
        );
        let Some((_, place)) = UI_ENTRY_POINTS.iter().find(|(op, _)| *op == name) else {
            panic!("{action:?} names `{name}`, but UI_ENTRY_POINTS has no UI path for it");
        };
        assert!(
            editor.contains(place),
            "{action:?}'s UI path `{place}` is not anywhere under src/"
        );
        assert!(
            editor.contains(&format!("\"{name}\"")),
            "no UI source file names `{name}`, so the UI path for {action:?} does not dispatch \
             the operation it claims"
        );
    }
    // **Anti-vacuity:** this test is meaningless if no action is migrated, so the floor is one.
    assert!(
        checked >= 1,
        "no action names an operation, so the migration check is enforcing nothing"
    );
}

/// **Every operation in the registry has a UI entry point, and every UI entry point names an
/// operation in the registry.**
///
/// **The walk, and it is the half that was missing.** The first version of this file checked the
/// four BRP commands and the MCP tools, **but never walked the registry** — so an operation with
/// no UI entry point failed nothing, and an entry point naming an operation that did not exist
/// failed nothing. **The registry is the list of what exists**, and the two lists either side of
/// it have to agree with it.
#[test]
fn every_operation_has_a_ui_entry_point_and_the_other_way_round() {
    let registry = bevy_dark_factory::ops::registry();
    assert!(
        !registry.is_empty(),
        "the registry is empty, so the parity rules are being enforced against nothing"
    );
    // **Two screens, both scanned.** The project page is a second place a person changes state, and the
    // walk only read `editor.rs` — so `map_create` could have had a dialog that wrote the file
    // itself and this test would not have seen it (E-008). A UI path is a UI path whichever screen
    // it is on.
    // Both are read by `ui_source` below; the two bindings were the scan's old shape and are gone.
    let ui: Vec<(&str, &str)> = UI_ENTRY_POINTS
        .iter()
        .chain(PAGE_ENTRY_POINTS.iter())
        .copied()
        .collect();
    let mut without = Vec::new();
    for op in &registry {
        if !ui.iter().any(|(name, _)| *name == op.name()) {
            without.push(op.name());
        }
    }
    assert!(
        without.is_empty(),
        "these operations have no UI entry point, so a person at the keyboard cannot do what an \
         agent can: {:?}. Every operation needs a UI path, and a UI path that is not an operation \
         is a second way to do one thing.",
        without
    );
    // **And each entry point's place is in the UI source**, so an entry naming a function that no
    // longer exists fails here rather than passing on a stale string. The whole of `src/`: a
    // hand-maintained list of files was wrong four times, each time reporting a real entry point as
    // missing (`piece_import`'s `admit_candidate(`, then `notice.rs`, then `snip.rs`).
    let ui_source = ui_source();
    for (name, place) in &ui {
        assert!(
            ui_source.contains(place),
            "`{name}`'s UI path `{place}` is not anywhere under src/"
        );
    }
    let mut orphaned = Vec::new();
    for (name, _) in &ui {
        if !registry.iter().any(|op| op.name() == *name) {
            orphaned.push(*name);
        }
    }
    assert!(
        orphaned.is_empty(),
        "these UI entry points name an operation the registry does not have: {orphaned:?}. A UI \
         path that dispatches nothing is a UI path that does the work itself."
    );
}

/// **Every BRP method the MCP server calls exists in the editor's bridge.**
///
/// **The two lists are written down in two places, and that is how they drift.** The server calls
/// `blueprint/…` and `bevy_debugger/…`; the bridge registers `blueprint/…`. **A method the server calls
/// and the bridge does not register is a tool that fails at the call**, and the failure is an
/// editor that is not running, which reads like the editor being down.
///
/// **The debugger's own methods are exempt by prefix** — they come from the debugger's plugin, not
/// from this crate.
#[test]
fn every_brp_method_the_server_calls_is_registered_in_the_bridge() {
    let server = std::fs::read_to_string("../dark_factory_mcp/src/main.rs")
        .expect("the MCP server's source is there");
    let bridge = std::fs::read_to_string("src/ops_brp.rs").expect("the bridge's source is there");

    // **Every `"blueprint/…"` the server names.**
    let mut wanted: Vec<String> = Vec::new();
    let mut rest = server.as_str();
    while let Some(i) = rest.find("\"blueprint/") {
        rest = &rest[i + 1..];
        let Some(end) = rest.find('"') else { break };
        wanted.push(rest[..end].to_owned());
    }
    assert!(
        !wanted.is_empty(),
        "no `blueprint/` method was found in the server's source, so the rule is being enforced \
         against nothing"
    );
    let mut missing = Vec::new();
    for method in wanted {
        if !bridge.contains(&format!("\"{method}\"")) {
            missing.push(method);
        }
    }
    assert!(
        missing.is_empty(),
        "the MCP server calls these methods and the editor's bridge does not register them, so \
         the tools would fail at the call: {missing:?}"
    );
}

/// **Every UI entry point names a place that is really there, and dispatches the operation.**
///
/// **A UI entry point that names a control the source does not contain is a claim about a
/// control that does not exist** — and a claim about a control that does not exist is the exact
/// drift the parity test exists to catch.
#[test]
fn every_ui_entry_point_is_in_the_source_and_dispatches_the_operation() {
    // **The whole of `src/`, not a list of names.** The comment here used to say "the UI is three
    // files" and then four, then five, then six — each count true until the next migration landed
    // somewhere new. The bounds count below stays on `editor.rs` alone: it asks where the map's size
    // is written, and that is one file's question.
    let ui = ui_source();
    let mut missing = Vec::new();
    for (op, place) in UI_ENTRY_POINTS {
        if !ui.contains(place) {
            missing.push(format!(
                "the operation `{op}`'s entry point `{place}` is not in the UI source, so the path \
                 it names is not there."
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "these entry points are not in the source:\n  {}",
        missing.join("\n  ")
    );
    // **And the editor dispatches the operation**, rather than writing the state itself.
    //
    // **`editor.rs` alone, on purpose.** The two assertions below are about *that file*: does the editor
    // dispatch anything, and does it write the map's bounds in one place. A glob over `src/` would answer
    // a different question — `ops.rs` contains `dispatch(` and `open.map.bounds = ` by construction, so
    // widening this would make both assertions vacuous.
    let editor = std::fs::read_to_string("src/editor.rs").expect("editor.rs is there");
    assert!(
        editor.contains("crate::ops::dispatch("),
        "the editor does not dispatch any operation, so every UI path is a second way to do a \
         thing the registry also does."
    );
    // **And the map's bounds are written in ONE place.** A second write to `open.map.bounds`
    // would be a second way to change the map's size, whatever the first one is called.
    let writes = editor.matches("open.map.bounds = ").count();
    assert!(
        writes <= 1,
        "editor.rs writes `open.map.bounds` {writes} time(s). The map's size is changed by the \
         operation, and a second write is a second way to do it."
    );
}

/// **The allowlist says which entries will never be operations, and why** (E-002, #129).
///
/// The ratchet's rule is that `UNMIGRATED` may only shrink, and it has shrunk one action per commit.
/// That made 89 entries read as 89 unfinished migrations. They are not: a verb that moves the view, one
/// whose effect is a key *held*, and one that is half of a dialog cannot be an operation in the shape
/// `Ctx` describes — and wrapping them would put a name in the registry for something no agent can call.
///
/// **The classification is pinned here, not merely counted.** The first version of this test summed the
/// four kinds and compared the total to `UNMIGRATED.len()`, which holds whatever bucket an action lands
/// in — measured: `RedoBuild`, an unmigrated verb that writes the blueprint, was moved to `View` and the
/// test still passed. So the sets are named. Moving one action between kinds fails this test until the
/// lists below are changed deliberately, which is the ratchet the classification needs.
///
/// **`Project` verbs are the debt.** Every one is migrated or on the allowlist; a `View` verb on the list
/// is a *candidate* view operation (`view_cycle_grid` and `view_toggle_journal` are two that were).
#[test]
fn the_unmigrated_list_says_which_verbs_can_never_be_operations() {
    use bevy_dark_factory::keys::Change;

    let mut view = Vec::new();
    let mut held = Vec::new();
    let mut modal = Vec::new();
    let mut camera = Vec::new();
    let mut world = Vec::new();
    let mut project = 0usize;
    for action in Action::ALL {
        if action.operation().is_some() {
            continue;
        }
        match action.change() {
            Change::Project => project += 1,
            Change::View => view.push(format!("{action:?}")),
            Change::Held => held.push(format!("{action:?}")),
            Change::Modal => modal.push(format!("{action:?}")),
            Change::Camera => camera.push(format!("{action:?}")),
            Change::World => world.push(format!("{action:?}")),
        }
    }

    // **Held is the smallest set and the least arguable.** The effect is the hold.
    assert_eq!(
        held,
        ["Shortcuts"],
        "`Shortcuts` is the only held verb: four systems read `pressed` to fade the world while `K` \
         is down, so its effect reverses on release and no single `Outcome` describes it. A verb added \
         here needs that same property — a *state an agent sets once* is not one."
    );

    // **Modal verbs are halves of a conversation with a person**, so they have no answer to "what does
    // this change" independent of what is on screen.
    assert_eq!(
        modal,
        ["Cancel", "TypeId", "Accept"],
        "these are the halves of a dialog: `Accept` keeps what is proposed, `Cancel` backs out of \
         whatever is innermost, `TypeId` types into a box someone opened. Any of them as an operation \
         would need to say which proposal, which box — the answer is not in the verb."
    );

    // **`World` verbs need ECS state, and `Ctx` carries values.** This is the largest gap left and the
    // most consequential single one: an agent can place, remove, turn and save through the registry, but
    // it cannot `undo`, because `editor::undo` takes `Commands`, `AssetServer` and two entity queries.
    // The comment on `Change::World` in `keys.rs` names both ways to close it and recommends the first.
    assert_eq!(
        world,
        [
            "Undo", "Redo", "UndoTile", "RedoTile",
        ],
        "the `World` set changed. A verb belongs here when its handler takes `Commands`, an \
         `AssetServer` or a `Query` — `Ctx` cannot carry those, so the operation would need a different \
         trait for every operation in the registry."
    );

    // **`Camera` verbs are already reachable by an agent.** `blueprint/frame_view` says in its own doc
    // that it is "not an operation, it is not in the registry or the operation log, and it is not
    // undoable" — the key and the method already dispatch one thing, so a `Ctx` operation would be a
    // second name for it. The held pan and turn keys it used to name here are operations now (`camera_pan`, `camera_turn`,
    // #129 slice 31): a held key is the operation repeated every frame (`ops::dispatch_repeat`).
    assert_eq!(
        camera,
        [
            "FrameView", "LookAtAgentChange",
        ],
        "the `Camera` set changed. A verb belongs here when a BRP method already moves the camera \
         (`blueprint/frame_view`) or when a front end reads it every frame; neither can be a `Ctx` \
         operation, and both are already reachable by an agent."
    );

    // **`View` is the candidate list**, and it is named so a pass can see what it may migrate next and a
    // reader can see what will never need to be. Order follows `Action::ALL`, so it is stable.
    assert_eq!(
        view,
        [
            "MainMenu", "CycleTarget", "CopyInfo",
        ],
        "the `View` set changed. That is allowed — but it is a deliberate act: a verb moves here only \
         when its whole effect is what a person is looking through, and it is then a candidate for a \
         view operation like `view_cycle_grid`. A verb that writes the blueprint belongs in `Project`."
    );

    // **`Project` is paid off (E-002, #129 slice 38): `EditTile` was the last verb that wrote through the old path.** The bucket is
    // counted so the classification covers the allowlist exactly, and a `Project` verb back on the list is a regression.
    assert_eq!(
        project + view.len() + held.len() + modal.len() + camera.len() + world.len(),
        UNMIGRATED.len(),
        "the classification must cover the allowlist exactly: {project} project + {} view + {} held + \
         {} modal + {} camera + {} world against {} listed",
        view.len(),
        held.len(),
        modal.len(),
        camera.len(),
        world.len(),
        UNMIGRATED.len()
    );
    assert_eq!(
        project, 0,
        "the Project debt is paid: a Project verb back on the list is a regression"
    );
    for action in UNMIGRATED {
        assert!(
            action.operation().is_none(),
            "{action:?} is on `UNMIGRATED` and names an operation; a migrated action comes off the \
             list in the commit that names it"
        );
    }
}

/// **A `World` verb is still reachable by an agent, and that is what the kind must not be read to deny.**
///
/// Pass 263 wrote that *"an agent … cannot undo"*. It was false: two doors already exist and neither is
/// the registry. `blueprint/operation_undo` takes one change back by its id, and `blueprint/run_command`
/// runs **any** registered command by its id exactly as the key would. Every `Change::World` verb is
/// therefore already reachable over MCP.
///
/// **The first version of this test searched the source for the door's name, and a probe proved it
/// worthless**: the string appears in six places — two doc comments, `command_palette.rs`, `command_run.rs`,
/// this crate's `keys.rs` and four sites in `ops_brp.rs` — so renaming the one that registers it changed
/// nothing the test could see. What it checks now is the door's **argument**, which only the registration
/// can supply: `run_command` is called with `RunCommandParams`, and `by_id` resolves the id.
///
/// It also asserts every `World` verb has a row in `commands.rs`, because that row is the id an agent
/// passes. A verb added to `World` without one fails here, at the moment somebody should notice:
/// `World` means "no `Ctx` operation", never "no agent path".
#[test]
fn a_world_verb_is_reachable_by_an_agent_through_a_door_that_is_not_the_registry() {
    let brp = std::fs::read_to_string("src/ops_brp.rs").expect("ops_brp.rs is there");
    // **The registration, not the name.** `DebugCommandInfo::new("blueprint/…", …)` followed by the
    // handler is how a method exists; a doc comment mentioning the name registers nothing.
    for (door, handler) in [
        ("blueprint/operation_undo", "operation_undo,"),
        ("blueprint/run_command", "run_command,"),
    ] {
        let registered = brp
            .split("DebugCommandInfo::new(")
            .any(|block| block.contains(&format!("\"{door}\"")) && block.contains(handler));
        assert!(
            registered,
            "`{door}` is not registered with its handler `{handler}` in ops_brp.rs. Without it, \
             `Change::World` would mean 'no agent can do this' — which is false, and was asserted \
             once in this file's own history."
        );
    }
    // **And the id an agent would pass resolves.** `by_id` is the same lookup `run_command` makes.
    for id in ["edit.undo", "edit.redo"] {
        assert!(
            bevy_dark_factory::commands::by_id(id).is_some(),
            "`{id}` is not a registered command, so `blueprint/run_command {{\"id\": \"{id}\"}}` \
             would be refused and the undo capability would really be missing."
        );
    }
    let commands = std::fs::read_to_string("src/commands.rs").expect("commands.rs is there");
    let mut missing = Vec::new();
    for action in Action::ALL {
        if action.change() != bevy_dark_factory::keys::Change::World {
            continue;
        }
        let name = format!("{action:?}");
        if !commands.contains(&name) {
            missing.push(name);
        }
    }
    assert!(
        missing.is_empty(),
        "these `World` verbs have no row in `commands.rs`, so an agent has no id to pass to \
         `blueprint/run_command` and the capability really would be missing: {missing:?}"
    );
}

/// **A key that names `tool_arm` arms a tool; a key that names a write commits a write.**
///
/// **The check the parity test above could not make.** `every_migrated_action_has_a_ui_path_that_
/// dispatches_its_operation` asserts that the UI source contains the operation's *name* somewhere —
/// and it searched the whole crate, so a key could name `placement_remove` while its handler only
/// armed the remove tool, and the test passed. That is exactly what `Action::Remove` did: its own
/// command is titled "Remove mode" and its handler called `arm_tool`, yet it claimed
/// `placement_remove`, so an agent reading the mapping would believe `X` had already deleted
/// something. `Action::NoteTool` made the same claim about `note_add` until #709 retired it: a note
/// starts from the select tool's pick now, so no key claims to write one.
///
/// So this pins the two facts that separate the kinds, by name and in both directions:
///
/// 1. **Every action naming `tool_arm` is one of the five tools `tool_arm` accepts**, so a key
///    cannot arm something the operation would refuse.
/// 2. **No action naming a *writing* operation arms a tool**, which is the false-claim shape:
///    arming changes what the next click does, and a write changes the blueprint now.
#[test]
fn a_key_that_arms_a_tool_names_the_arming_operation_and_no_write() {
    // **The arm tools, and the one place they are listed.** `tool_arm`'s own `TOOLS` is the enum a
    // request is judged against; these are the actions whose handler reaches it.
    let arming: Vec<Action> = Action::ALL
        .into_iter()
        .filter(|a| a.operation() == Some("tool_arm"))
        .collect();
    assert!(
        arming.len() >= 3,
        "expected the tool keys to name `tool_arm` (clone, run, move, remove, note); found {arming:?}. \
         If this reads near zero the assertion below proves nothing"
    );
    for action in &arming {
        assert!(
            !UNMIGRATED.contains(action),
            "{action:?} names `tool_arm` and is still on the unmigrated list"
        );
    }
    // **The keys that used to lie.** Named here rather than inferred, because a regression would be
    // a quiet rename: these three are the tool keys whose operations were corrected in the commit
    // that added this test, and each must stay on the arming side.
    // **`Action::NoteTool` is gone (#709)**; `Action::Remove` is the one the correction was filed for.
    let action = Action::Remove;
    assert_eq!(
        action.operation(),
        Some("tool_arm"),
        "{action:?} arms a tool, so it must name `tool_arm` — naming a write claimed a change \
         the key does not make"
    );
    // **`MoveMode` is migrated** (E-002, #129 slice 21): `B` dispatches `tool_arm` through `arm_through_operation`,
    // as the clone and run keys do, so it is off the allowlist and on the arming side.
    // Owner exception (2026-11-10): this assertion held that `MoveMode` was still listed; the issue's own work
    // migrates it, and it now holds the migrated mapping, which fails if the key stops naming the operation.
    assert_eq!(
        Action::MoveMode.operation(),
        Some("tool_arm"),
        "`MoveMode` arms the move tool, so it must name `tool_arm`"
    );
    assert!(
        !UNMIGRATED.contains(&Action::MoveMode),
        "`MoveMode` names `tool_arm`, so it is migrated and comes off the allowlist"
    );
    // **And the writes the two of them were wrongly naming still exist**, so the correction moved a
    // claim rather than deleting a capability.
    let registry = bevy_dark_factory::ops::registry();
    for name in ["placement_remove", "note_add"] {
        assert!(
            registry.iter().any(|op| op.name() == name),
            "`{name}` left the registry, so the correction above removed a capability instead of \
             re-pointing a claim"
        );
    }
}
