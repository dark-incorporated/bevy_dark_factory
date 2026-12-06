//! **One command registry.** Every [`Action`] is a command with a stable id, a title, a category
//! and a default shortcut (UI-04, issue #212; `docs/ui/vision.md` §2 and §7).
//!
//! # Why the registry wraps the census instead of replacing it
//!
//! [`keys::bindings`] is the one table (`src/defaults/keys.yaml`) that says which key does what, in which context and in which
//! stance, and a dozen tests police it. A second table of shortcuts would be the second census this
//! crate refuses, so a [`Command`] *reads* its shortcut from the binding row and adds only what the
//! row does not carry: an id that does not change when the variant is renamed or the key moves, and a
//! title that is one thing where the binding's `does` text is the shared caption of a whole group of
//! keys ("turn L / turn R / tip x / tip z / straight").
//!
//! The title is not in the row either: it is a word of `src/words/commands.yaml`, keyed by the id (HC-18, #785).
//!
//! The menus, the command palette, the toolbar, context menus and MCP all dispatch by id through
//! here, so a verb appears once and every surface shows the same words and the same chord.
//!
//! # The id is `<category>.<verb>`
//!
//! The category is the part before the dot and is what a menu and the palette group by. [`identity`]
//! is an exhaustive `match` ([`id_of`]): adding an [`Action`] without naming it does not compile, and
//! `tests/every_action_is_a_command.rs` checks that no two ids and no two titles are alike.

use std::collections::HashMap;
use std::sync::LazyLock;

use bevy_gooey::model::shortcut_conflicts;
use bevy_gooey::{Modifiers, Shortcut};

use crate::chrome_files::ChromeFiles;
use crate::keys::{self, Action, Binding, Context, Live, Stance, Stances};
use crate::words::{Word, Words};

/// One verb the editor can be asked to do, as a menu, the palette or an agent names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// The action this command dispatches; the keys, the menus and the palette all end here.
    pub action: Action,
    /// `<category>.<verb>`, stable: a saved keymap, a script and an MCP call may name it.
    pub id: &'static str,
    /// What a menu or the palette shows, in sentence case: the compiled word `commands.<id>` of `src/words/commands.yaml`
    /// ([`identity`]). A reader with the world asks [`title_in`], which is the word as the files say it now.
    pub title: &'static str,
    /// The default shortcut, as the editor spells it (`ui::editor_binding_settings`): `Ctrl+S` here and `Cmd+S` on a mac.
    pub shortcut: Shortcut,
    /// Where the binding is live. `Global` is every tab.
    pub context: Context,
    /// What the binding asks of the stance (what the author has in hand).
    pub stances: Stances,
}

/// **A chord for a workspace that is not built is refused with the sentence that says which issue brings it** (the series' own words,
/// `Workspace::missing`), before any live-context rule is asked. A pure function of that sentence, so the refusal is proved on a workspace
/// that is waiting even while every real one is built (`an_unbuilt_workspace_is_refused_with_its_reason.rs`).
pub fn workspace_refusal(missing: Option<&'static str>) -> Result<(), &'static str> {
    missing.map_or(Ok(()), Err)
}

impl Command {
    /// The part of the id before the dot: what a menu groups this command under.
    pub fn category(&self) -> &'static str {
        self.id.split_once('.').map_or(self.id, |(category, _)| category)
    }

    /// **The chord this command answers to in `live`**: the one the settings gave it, else its default
    /// (UI-72b). The palette, a menu and the keys panel say this one.
    pub fn shortcut_in(&self, live: Live) -> Shortcut {
        live.3.chord(self.action).unwrap_or(self.shortcut)
    }

    /// **Can it run now, and if not, why not** — a menu greys the item and a tooltip says the reason.
    ///
    /// Judged by the rules the dispatcher uses ([`keys::fires_in`], [`Stances::allows`]), so a menu
    /// never offers what the key would refuse.
    pub fn enabled(&self, live: Live) -> Result<(), &'static str> {
        self.enabled_in(&crate::workspace::WAITING, live)
    }

    /// **[`Self::enabled`] against a table of unbuilt workspaces** — the seam a test fills, because every real workspace is built and the
    /// refusal would otherwise be reachable only from a table that is empty.
    pub fn enabled_in(&self, waiting: &[(crate::workspace::Workspace, &'static str)], live: Live) -> Result<(), &'static str> {
        // **A workspace whose part is not built says which issue brings it.** Checked before the
        // live-context rules, because *that* is the reason a person pressing `Cmd`+`1` learns
        // nothing: the workspace does not exist yet, not that a field has the keys. Its own words
        // are the issue's, so the refusal and the roadmap cannot disagree.
        workspace_refusal(self.action.workspace().and_then(|w| crate::workspace::waiting_reason(waiting, w)))?;
        if live.0 == Context::Typing {
            return Err("A text field is taking the keys");
        }
        match live.2 {
            keys::Holder::Tab => {}
            keys::Holder::Filter => return Err("A filter box is taking the keys"),
            keys::Holder::Journal => return Err("The journal is taking the keys"),
            // **A shell's keys are the shell's** (#667): no census verb fires while it types, which
            // is what a command offered from the palette must say before it is greyed.
            keys::Holder::Terminal => return Err("The terminal is taking the keys"),
        }
        if !keys::fires_in(self.context, live.0) {
            return Err("Not on this tab");
        }
        if !self.stances.allows(live.1) {
            return Err(match self.stances {
                Stances::Only(Stance::Holding) => "Only while holding a piece",
                Stances::Only(Stance::Proposed) => "Only while a layout is proposed",
                Stances::Only(Stance::Browsing) => "Only while browsing the library",
                Stances::Only(Stance::Picking) => "Only while picking a composition",
                Stances::Only(Stance::Idle) => "Only with nothing in hand",
                Stances::AnyBut(_) | Stances::Any => "Not in this state",
            });
        }
        Ok(())
    }
}

/// **The area of the words files that holds every command's title**: `src/words/commands.yaml`, one word per command id.
pub const TITLE_AREA: &str = "commands";

/// **The compiled words**, read once from the files this binary was built with: what a caller with no world reads, the
/// precedent of `style.rs`' `COMPILED` and [`crate::chrome_defaults::compiled`]. A compiled file that does not read is a build
/// that cannot be made, which `tests/every_compiled_chrome_file_reads_clean.rs` catches.
pub(crate) static COMPILED_WORDS: LazyLock<Words> = LazyLock::new(|| {
    Words::load(&ChromeFiles::default(), &[]).unwrap_or_else(|refusals| {
        let said: Vec<String> = refusals.iter().map(crate::words::WordsRefusal::sentence).collect();
        panic!("the compiled words are refused:\n{}", said.join("\n"))
    })
});

/// **The word that holds each command's title**, by command id. The names are leaked once: a [`Word`] holds `&'static str`.
static TITLE_WORDS: LazyLock<HashMap<&'static str, Word>> = LazyLock::new(|| {
    Action::ALL
        .into_iter()
        .map(id_of)
        .map(|id| (id, Word(Box::leak(format!("{TITLE_AREA}.{id}").into_boxed_str()))))
        .collect()
});

/// **The compiled title of each command**, by id, read once from [`COMPILED_WORDS`]. A command with no word is a build that
/// cannot be made: there is no default text.
static COMPILED_TITLES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    TITLE_WORDS
        .iter()
        .map(|(id, word)| {
            let title = COMPILED_WORDS
                .get(word.name())
                .unwrap_or_else(|| panic!("the compiled words have no `{}`: add `{id}` to src/words/commands.yaml", word.name()));
            (*id, title)
        })
        .collect()
});

/// **Every command's title word**, for [`crate::words::WordsAppExt::require_words`]: a title missing from the files refuses the
/// load, naming it.
pub fn title_words() -> Vec<Word> {
    Action::ALL.into_iter().map(|action| TITLE_WORDS[id_of(action)]).collect()
}

/// **The title of `command` as `words` says it now**: the same word as [`Command::title`], read from the running editor's
/// [`Words`], so an edit to `src/words/commands.yaml` in development mode reaches every reader that holds the resource.
pub fn title_in<'a>(words: &'a Words, command: &Command) -> &'a str {
    TITLE_WORDS.get(command.id).map_or(command.title, |word| words.text(*word))
}

/// **Every command's title as `words` says it now**, by command id: what a bar that draws a row or a tooltip for many commands at once reads in one pass ([`title_in`] for one).
pub fn titles_in(words: &Words) -> HashMap<&'static str, String> {
    TITLE_WORDS.iter().map(|(id, word)| (*id, words.text(*word).to_owned())).collect()
}

/// **The id and the compiled title of every action.**
///
/// Titles are verb-first sentence case and say what the key does in this action's own words, not the group's shared caption:
/// `Undo a mesh edit` and `Undo a rig edit` are two commands with two histories behind them.
pub fn identity(action: Action) -> (&'static str, &'static str) {
    let id = id_of(action);
    (id, COMPILED_TITLES[id])
}

/// The command for one action.
pub fn command(action: Action) -> Command {
    let binding = keys::binding(action);
    let (id, title) = identity(action);
    Command {
        action,
        id,
        title,
        shortcut: shortcut_of(binding),
        context: binding.context,
        stances: binding.needs_stance,
    }
}

/// Every command, in the order the actions are declared.
pub fn all() -> Vec<Command> {
    Action::ALL.into_iter().map(command).collect()
}

/// **Does `id` name a command or a fixed chord that exists only in development mode?** (`keys::DEV_ONLY_ACTIONS`,
/// `chords::DEV_ONLY_CHORDS`; HC-06, #773.) The one answer every reader of the registry asks: a reader that has a
/// [`crate::dev_mode::DevMode`] in hand lists the id only when it is there.
pub fn is_dev_only(id: &str) -> bool {
    crate::chords::DEV_ONLY_CHORDS.contains(&id) || crate::keys::DEV_ONLY_ACTIONS.iter().any(|action| id_of(*action) == id)
}

/// **[`all`] as a person sees it**: every command, less the development-only ones when `development` is false.
pub fn all_in(development: bool) -> Vec<Command> {
    all().into_iter().filter(|command| development || !is_dev_only(command.id)).collect()
}

/// The command with this id, if there is one.
pub fn by_id(id: &str) -> Option<Command> {
    Action::ALL
        .into_iter()
        .find(|a| id_of(*a) == id)
        .map(command)
}

/// **One id, resolved against both vocabularies** — the registry `blueprint/run_command` reads (#668).
///
/// The editor names 141 verbs as [`Command`]s and 27 more controls as [`crate::chords::Fixed`] chords
/// the census does not carry (the terminal's, Zen, the left panel, the palette, settings, the
/// console). A person reaches all 168; an agent reached 141, because the two registries shared no
/// ids at all. This is the one place an id is resolved, so the door and the key cannot disagree about
/// what an id names.
///
/// **A command wins a shared id.** None shares one today (`chords::tests::every_fixed_chord_has_one_row`
/// refuses a duplicate), and resolving commands first keeps `edit.undo` answering as it always has if
/// one ever is.
#[derive(Clone, Copy)]
pub enum Registered {
    /// A census verb: it has a `Binding`, a stance, a live context and a refusal.
    Command(Command),
    /// A fixed chord: its keys are the whole of how it is reached.
    Chord(&'static crate::chords::NamedChord),
}

impl Registered {
    /// The id a caller named, spelled as the registry spells it.
    pub fn id(&self) -> &'static str {
        match self {
            Registered::Command(command) => command.id,
            Registered::Chord(named) => named.id,
        }
    }

    /// The words a menu, the palette or a receipt shows.
    pub fn title(&self) -> &'static str {
        match self {
            Registered::Command(command) => command.title,
            Registered::Chord(named) => named.title,
        }
    }
}

/// **What `id` names, a command or a fixed chord**, or `None` when it names nothing (#668).
pub fn registered(id: &str) -> Option<Registered> {
    by_id(id)
        .map(Registered::Command)
        .or_else(|| crate::chords::by_id(id).map(Registered::Chord))
}

/// **Every id the agent's door answers to**, in one list: the commands', then the chords'. What an
/// unknown id is measured against, so a typo of a chord's id finds the chord.
pub fn registered_ids() -> Vec<&'static str> {
    let commands = Action::ALL.into_iter().map(id_of);
    commands.chain(crate::chords::CHORDS.iter().map(|named| named.id)).collect()
}

/// **The command ids that went away with the doors** (#379), as a saved keymap spells them.
///
/// A person's `settings.yaml` may still rebind one, and a file is not refused for naming a command that
/// no longer exists: `settings` reads past these, drops the entry, and binds nothing. Every other
/// unknown id is still refused, so a typo is caught — only an id that *was* a command is forgiven. An
/// id joins this list in the commit that removes its action, and never leaves it.
pub const RETIRED: [&str; 4] = ["view.switch_door", "view.panel_1", "view.panel_2", "view.panel_3"];

/// Whether this id named a command that has since been removed ([`RETIRED`]).
pub fn is_retired(id: &str) -> bool {
    RETIRED.contains(&id)
}

/// A binding's default shortcut. Shift is part of it only where the row requires it; the platform's
/// own modifier is gooey's `PRIMARY`, so `Cmd+S` on a mac is `Ctrl+S` elsewhere, as [`keys::MOD_KEYS`]
/// already says.
pub fn shortcut_of(binding: &Binding) -> Shortcut {
    let mut modifiers = Modifiers::NONE;
    if binding.needs_mod {
        modifiers = modifiers | Modifiers::PRIMARY;
    }
    if binding.needs_shift == Some(true) {
        modifiers = modifiers | Modifiers::SHIFT;
    }
    if binding.needs_alt {
        modifiers = modifiers | Modifiers::ALT;
    }
    Shortcut::new(modifiers, binding.key)
}

/// Every chord a binding answers to: a row that is indifferent to Shift fires with it held too, and a row that does
/// not ask for Alt fires with it held as well.
fn chords(binding: &Binding) -> Vec<Shortcut> {
    let plain = shortcut_of(binding);
    let shifted = Shortcut::new(plain.modifiers | Modifiers::SHIFT, plain.key);
    let mut out = match binding.needs_shift {
        Some(true) => vec![shifted],
        Some(false) => vec![plain],
        None => vec![plain, shifted],
    };
    if !binding.needs_alt {
        let with_alt: Vec<Shortcut> = out.iter().map(|chord| Shortcut::new(chord.modifiers | Modifiers::ALT, chord.key)).collect();
        out.extend(with_alt);
    }
    out
}

/// Two commands that would both fire on one chord in one live state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub first: &'static str,
    pub second: &'static str,
    /// The tab on which they are both live.
    pub tab: Context,
    /// The stance in which they are both live.
    pub stance: Stance,
}

/// The tabs a person can be on: every context but `Global` (the frame around them) and `Typing`
/// (which suppresses everything).
fn tabs() -> impl Iterator<Item = Context> {
    Context::ALL
        .into_iter()
        .filter(|c| !matches!(c, Context::Global | Context::Typing))
}

/// The commands live on `tab` while the author holds `stance`, each with the chords it answers to.
pub fn keymap(tab: Context, stance: Stance) -> Vec<(&'static str, Shortcut)> {
    keymap_of(keys::bindings(), tab, stance)
}

/// **[`keymap`] over `rows`**: the census as a file says it, before it is put in use, so a file whose commands would collide is
/// refused without ever being live ([`crate::chrome_keys::read`]).
pub fn keymap_of(rows: &[Binding], tab: Context, stance: Stance) -> Vec<(&'static str, Shortcut)> {
    rows.iter()
        .filter(|b| keys::fires_in(b.context, tab) && b.needs_stance.allows(stance))
        .flat_map(|b| {
            let id = id_of(b.action);
            chords(b).into_iter().map(move |chord| (id, chord))
        })
        .collect()
}

/// **Every pair of commands that share a chord in a state where both are live.** Empty is the rule:
/// gooey's [`shortcut_conflicts`] decides what a clash is, over the commands live on each tab in
/// each stance, because a key is allowed to mean one thing on the Map and another on the Anim bench.
pub fn conflicts() -> Vec<Clash> {
    conflicts_of(keys::bindings())
}

/// **[`conflicts`] over `rows`.**
pub fn conflicts_of(rows: &[Binding]) -> Vec<Clash> {
    let mut found: Vec<Clash> = Vec::new();
    for tab in tabs() {
        for stance in Stance::ALL {
            let map = keymap_of(rows, tab, stance);
            for (first, second) in shortcut_conflicts(&map) {
                // A row indifferent to Shift is listed twice, so one pair can be reported twice.
                if first == second {
                    continue;
                }
                let first = id_named(&first);
                let second = id_named(&second);
                let clash = Clash { first, second, tab, stance };
                if !found.contains(&clash) {
                    found.push(clash);
                }
            }
        }
    }
    found
}

fn id_named(id: &str) -> &'static str {
    Action::ALL
        .into_iter()
        .map(id_of)
        .find(|candidate| *candidate == id)
        .unwrap_or("?")
}

/// **The stable id of every action.** Exhaustive on purpose.
///
/// The title of a command is not here: it is a word of `src/words/commands.yaml`, keyed by this id (`docs/design/hot-chrome.md` C5;
/// HC-18, #785), so a person or an agent changes what a menu says by editing a file. [`identity`] pairs the two.
pub fn id_of(action: Action) -> &'static str {
    match action {
        // ── The frame around every tab ───────────────────────────────────────
        // **`workspace.<id>`, every one of them**, so the chord, the menu, the palette an agent
        // names and the command's own refusal all spell the workspace the same way
        // (`Workspace::id`).
        Action::WorkspaceProject => "workspace.project",
        Action::WorkspaceMap => "workspace.map",
        Action::WorkspaceWorld => "workspace.world",
        Action::WorkspaceKit => "workspace.kit",
        Action::WorkspaceAnimation => "workspace.animation",
        Action::WorkspaceSound => "workspace.sound",
        Action::WorkspaceFiles => "workspace.files",
        Action::WorkspaceGame => "workspace.game",
        Action::WorkspaceAgent => "workspace.agent",
        Action::WorkspaceDesign => "workspace.design",
        Action::EditTile => "meshes.define_piece",
        Action::Shortcuts => "help.show_keys",
        Action::Save => "file.save",
        Action::Snip => "tools.snip",
        Action::MainMenu => "file.main_menu",
        Action::ShowErrors => "view.show_errors",
        Action::InspectStyle => "view.inspect_style",
        Action::CopyInfo => "edit.copy_tab_text",
        Action::Cancel => "edit.cancel",
        Action::FrameView => "view.frame",
        Action::LookAtAgentChange => "view.look_at_agent_change",
        Action::PanForward => "view.pan_forward",
        Action::PanLeft => "view.pan_left",
        Action::PanBack => "view.pan_back",
        Action::PanRight => "view.pan_right",
        Action::TurnViewLeft => "view.turn_left",
        Action::TurnViewRight => "view.turn_right",
        Action::FocusFilter => "view.focus_filter",
        // ── Map ──────────────────────────────────────────────────────────────
        Action::Undo => "edit.undo",
        Action::Redo => "edit.redo",
        Action::CycleTarget => "map.cycle_target",
        Action::PalettePrev => "map.palette_prev",
        Action::PaletteNext => "map.palette_next",
        Action::PickComposition => "map.pick_composition",
        Action::CompositionPrev => "map.composition_prev",
        Action::CompositionNext => "map.composition_next",
        Action::TurnPieceLeft => "map.turn_left",
        Action::TurnPieceRight => "map.turn_right",
        Action::TipX => "map.tip_x",
        Action::TipZ => "map.tip_z",
        Action::Straighten => "map.straighten",
        Action::CycleGrid => "map.cycle_grid",
        Action::LiftDown => "map.lower",
        Action::LiftUp => "map.lift",
        Action::Remove => "map.remove_mode",
        Action::MoveMode => "map.move_mode",
        Action::CloneMode => "map.clone_mode",
        Action::RunMode => "map.run_mode",
        Action::GroupFromSet => "map.keep_as_composition",
        Action::RenameMap => "map.rename",
        Action::SetRule => "map.set_rule",
        Action::OwnToggle => "map.pin",
        Action::Fill => "map.fill",
        Action::Generate => "map.generate",
        Action::GenerateDeclared => "map.generate_declared",
        Action::GenerateComposed => "map.generate_composed",
        Action::AcceptProposal => "map.accept_layout",
        Action::ArmComposition => "map.arm_composition",
        // ── Meshes ───────────────────────────────────────────────────────────
        Action::PrevCandidate => "meshes.candidate_prev",
        Action::NextCandidate => "meshes.candidate_next",
        Action::FocusCandidates => "meshes.focus_candidates",
        Action::FocusLibrary => "meshes.focus_library",
        Action::TypeId => "meshes.type_id",
        Action::CycleMount => "meshes.cycle_mount",
        Action::Accept => "meshes.accept",
        Action::FoldPack => "meshes.fold_pack",
        Action::AcceptEdges => "meshes.accept_edges",
        Action::Rescan => "meshes.rescan",
        Action::ExcludePack => "meshes.exclude_pack",
        Action::RemoveTile => "meshes.remove_piece",
        Action::UndoTile => "meshes.undo",
        Action::RedoTile => "meshes.redo",
        Action::CellForward => "meshes.cell_forward",
        Action::CellLeft => "meshes.cell_left",
        Action::CellBack => "meshes.cell_back",
        Action::CellRight => "meshes.cell_right",
        Action::NewToken => "meshes.new_token",
        Action::LayerDown => "meshes.layer_down",
        Action::LayerUp => "meshes.layer_up",
        Action::CellSolid => "meshes.cell_solid",
        Action::CellEdge => "meshes.cell_edge",
        Action::CellClear => "meshes.cell_clear",
        Action::ScanMesh => "meshes.scan_solid",
        Action::RotateMeshX => "meshes.rotate_x",
        Action::RotateMeshY => "meshes.rotate_y",
        Action::RotateMeshZ => "meshes.rotate_z",
        Action::SuggestLabels => "meshes.suggest_labels",
        Action::SuggestAll => "meshes.suggest_all",
        Action::DiscardAllSuggestions => "meshes.discard_suggestions",Action::FocusTagFilter => "meshes.filter_tags",
        // ── Tiles ────────────────────────────────────────────────────────────
        Action::TilePrev => "tiles.tile_prev",
        Action::TileNext => "tiles.tile_next",
        Action::PageEnter => "tiles.page_enter",
        Action::PageLeave => "tiles.page_leave",
        Action::TileOpen => "tiles.open",
        Action::TileListPrev => "tiles.library_prev",
        Action::TileListNext => "tiles.library_next",
        Action::BuildForward => "tiles.move_forward",
        Action::BuildBack => "tiles.move_back",
        Action::BuildLeft => "tiles.move_left",
        Action::BuildRight => "tiles.move_right",
        Action::MemberPrev => "tiles.member_prev",
        Action::MemberNext => "tiles.member_next",
        Action::AlignForward => "tiles.align_forward",
        Action::AlignBack => "tiles.align_back",
        Action::AlignLeft => "tiles.align_left",
        Action::AlignRight => "tiles.align_right",
        Action::BuildArm => "tiles.take_piece",
        Action::BuildDown => "tiles.layer_down",
        Action::BuildUp => "tiles.layer_up",
        Action::BuildRung => "tiles.grid_deeper",
        Action::BuildDrop => "tiles.drop_piece",
        Action::BuildSlot => "tiles.drop_slot",
        Action::BuildTurn => "tiles.turn_piece",
        Action::BuildDropMember => "tiles.remove_member",
        Action::ClearTile => "tiles.clear",
        Action::BuildNew => "tiles.new",
        Action::CloseTile => "tiles.close",
        Action::UndoBuild => "tiles.undo",
        Action::RedoBuild => "tiles.redo",
        // ── Compose ──────────────────────────────────────────────────────────
        Action::ComposePrev => "compose.prev",
        Action::ComposeNext => "compose.next",
        Action::ComposeArm => "compose.arm",
        Action::RenameComposition => "compose.rename",
        Action::ComposeMemberPrev => "compose.list_prev",
        Action::ComposeMemberNext => "compose.list_next",
        Action::CarouselPrev => "compose.carousel_prev",
        Action::CarouselNext => "compose.carousel_next",
        // ── Rigs ─────────────────────────────────────────────────────────────
        Action::PrevRig => "rigs.prev",
        Action::NextRig => "rigs.next",
        Action::AdoptMeasured => "rigs.adopt_measured",
        Action::UndoBench => "rigs.undo",
        Action::RedoBench => "rigs.redo",
        Action::ScrubBack => "rigs.scrub_back",
        Action::ScrubFwd => "rigs.scrub_forward",
        Action::PlayPause => "rigs.play_pause",
        Action::CheckAllRigs => "rigs.check_all",
        Action::ToggleGhost => "rigs.toggle_ghost",
        Action::CycleCamPreset => "rigs.cycle_camera",
        Action::ToggleRigs => "rigs.toggle_list",
    }
}
