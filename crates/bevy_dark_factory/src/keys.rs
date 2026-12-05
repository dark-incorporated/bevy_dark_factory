//! **The key census** — every binding this editor has, in one table, with a test.
//!
//! The reason is unambiguous: key allocation in the game used to live in *five*
//! hand-written prose censuses, and *"all five of which had drifted to the same wrong answer — every
//! one named `T` as taken, long after the `T` hotkey was deleted."* The remedy there was to make
//! every binding data and add `the_key_space_has_no_collisions`. This is the same move for the
//! editor, made while it has twenty bindings rather than after it has sixty.
//!
//! # Some collisions are legal, so context is part of the model
//!
//! `M` steps the mount in tile configuration and means nothing on the map; `F` floods the map and
//! means nothing in tile configuration. Two actions may share a key when their contexts can never be
//! live at once — the rule the census exists for, and the reason it gives: a flat uniqueness rule
//! *"would force a worse binding"*.
//!
//! [`Context::Typing`] is the one that overlaps everything. While a name or an id is being typed the
//! keyboard belongs to that text, and every other action is suppressed — the focus guard
//! has one home, because `research_room::editor` found the alternative the hard way when one `Space` both
//! clicked a focused button and toggled the pause.
//!
//! # Every key is stated where it is used
//!
//! Cockburn, Gutwin, Scarr & Malacria 2014 (`10.1145/2659796`) document the intermodal-transition
//! failure: offering a fast path beside a slow one *does not work on its own*, and users plateau on
//! the slow one. So a binding carries its own label and the panel renders it next to the thing it
//! does — a verb chip is clickable and keyed, and each chip states its key.
//!
//! # Routing is by CONTEXT, not by focus — settled 2026-08-18
//!
//! A scroll-and-tab widgets survey assumes the other model: it
//! routes keyboard paging to *"the scroll view that currently owns focus"*. **This editor does not
//! route a key by focus and is not going to.** `just_pressed(&ButtonInput, Live, Action)` is a *pull*
//! helper each consumer polls, and `Live(Context, Stance, Holder::Tab)` is an ambient pair — **no
//! binding here is chosen by who holds focus**.
//!
//! **What does hold focus is Bevy's text entry, not this census.** `InputFocus` is in six files
//! (`audit_view`, `files_panel`, `launcher`, `report`, `settings_screen`, `terminal_pane`), where a
//! text field takes it so the keyboard reaches the field, and `TabIndex` in two: `chrome`'s viewport
//! focus region and `report`'s modal `TabGroup`, which records *why* it reopened the decision
//! (FOCUS-DECISION-REOPENED at `report.rs`). None of those is a second routing model: the holder that
//! decides a binding is [`Holder`], set from a widget's own state, and
//! `the_keys_doc_states_the_focus_machinery_the_crate_actually_has` counts both from `src/` so this
//! sentence cannot go stale again.
//!
//! Introducing focus *as a second routing model* was the alternative and it is the one thing this
//! crate's rules forbid outright: two paths to "who gets this key", disagreeing on the day somebody
//! clicks a row and then presses a verb. `Live` is decided **once** per frame in `Phase::Sense`
//! precisely so no system sees a keyboard that changed owner mid-frame, and that guarantee is not
//! available to a model where a click can move ownership. So focus is used for the **a11y tree**
//! (`Role::TabList`/`Tab` on the strip), for **text entry**, and for a visible **focus ring** — the
//! three things it is actually for — and never to decide which binding fires.
//!
//! **The paging keys the design wanted are therefore not built either**, and that is the better
//! outcome rather than a consolation. Every list here is walked with the arrows, and
//! `chrome::Follow` scrolls the selection into view — so `PageUp`/`PageDown`/`Home`/`End` would be
//! four more rows in every context's list (`no_context_gains_a_key` ratchets the count), buying a
//! second way to do what the
//! arrows already do. The finding behind that rule is that a fast path beside a slow one does not
//! work on its own; a fast path beside an *equivalent* one is worse.
//!
//! Held to ~12 per context, which Zheng et al. 2018 (`10.1145/3173574.3173823`) found is learnable to
//! recall in about thirty minutes.

use bevy::prelude::*;
use bevy_gooey::{Modifiers, Shortcut};

/// When an action can fire. Two actions may share a key iff their contexts never overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// Live in every tab — the frame around the editor.
    Global,
    /// The map tab.
    Map,
    /// The mesh tab — bring art in, measure it, say what it is.
    Meshes,
    /// The animation bench.
    Anim,
    /// The composition tab — reusable groups, their derived interface, and what is stale.
    Compose,
    /// **The Tiles tab** — assembling a cell-sized tile out of meshes.
    ///
    /// This was `Build`, a second context on the mesh tab reached by a mode key. It is a tab of its
    /// own now (FVS-R-21): every other level of the kit hierarchy had one, and the per-context key
    /// budget (`no_context_gains_a_key` ratchets it) is what made two of them affordable in the first
    /// place — not a limit to route around, since
    /// Liapis names *"too many options"* as a cause of the user fatigue this is all shaped to avoid.
    Tiles,
    /// **The World tab** (NV-08, #385): terrain, the environment and the lights. It has no key of its
    /// own yet, so only the `Global` ones are live there — which is exactly the point of its being a
    /// context at all: a Map verb must not fire on a tab that is not the Map.
    World,
    /// **The Sound tab** (NV-08, #385): the audio panel. No keys of its own, like [`Context::World`].
    Sound,
    /// **The Game tab** (NV-09, #386): the running game's panel. No keys of its own, like [`Context::World`]: Play and Stop
    /// are buttons and the commands they already are.
    Game,
    /// **The Agent tab** (NV-10, #387): the Night Shift's panel. No keys of its own, like [`Context::World`].
    Agent,
    /// **The Files tab** (GD-11, #373): the file tree and the code editor. It has no key of its own, so only the
    /// `Global` ones are live there, which is the point of its being a context at all: a Map verb must not
    /// fire on a tab that is not the Map, and the code editor's own keys are gooey's (it holds `TextEditing`).
    Files,
    /// **The Project tab** (NV-08, #385): the project's page — its maps, its kits and the agent guide. It has no key of its own, like
    /// [`Context::World`]: a Map verb must not fire on the page, and the page's actions are buttons and the commands they already are.
    Project,
    /// A text field is taking raw keys. Overlaps everything, and suppresses everything.
    ///
    /// **A filter box sets this too**, and says so a second way: `Live.2` carries
    /// [`Holder::Filter`], which is what keeps the box's own list walking. There is no `Filter`
    /// context — there was, and it threw the tab away, firing every tab's walk on one arrow.
    Typing,
}

impl Context {
    /// **Every context a binding could be judged against**, in one place for the same reason
    /// [`Stance::ALL`] is: the badge tests sweep it, and a seventh context therefore costs one
    /// edit here rather than a hand-written list in each test that silently stops reaching it.
    pub const ALL: [Context; 13] = [
        Context::Global,
        Context::Map,
        Context::Meshes,
        Context::Anim,
        Context::Compose,
        Context::Tiles,
        Context::World,
        Context::Sound,
        Context::Game,
        Context::Agent,
        Context::Files,
        Context::Project,
        Context::Typing,
    ];

    /// Can these two be live at the same moment?
    pub fn overlaps(self, other: Context) -> bool {
        use Context::*;
        match (self, other) {
            // Typing shadows every other context by construction — that is what makes it the guard.
            (Typing, _) | (_, Typing) => true,
            (Global, _) | (_, Global) => true,
            // **A tab overlaps only itself.** Five arms rather than a `self == other` catch-all,
            // because the catch-all would also make a *new* context overlap only itself by default —
            // and the whole point of this table is that adding one costs a decision here.
            (Map, Map)
            | (Meshes, Meshes)
            | (Tiles, Tiles)
            | (Anim, Anim)
            | (Compose, Compose)
            | (World, World)
            | (Sound, Sound)
            | (Game, Game)
            | (Agent, Agent)
            | (Files, Files)
            | (Project, Project) => true,
            // **The tabs are never live together**, which is what lets them reuse each other's
            // letters freely: the Tiles tab walks a lattice with `T`/`F`/`G`/`H` and so does Meshes,
            // one tab over. `the_key_space_has_no_collisions` polices that they only do so here.
            _ => false,
        }
    }
}

/// **What the author has in hand** — the second axis of who owns the keyboard.
///
/// # Why this is in the census rather than in a handler's `if`
///
/// [`Context::Typing`] was already a *phase* wearing a context's clothes: it is not a tab, it is a
/// state the editor passes through, and modelling it here is what gave the focus guard one home. The
/// second phase is holding something, and it was never modelled — so it went where an unmodelled
/// phase always goes, into a handler's own state. `build.rs` said so plainly: *"the census forbids two
/// actions on one key in one context, so the key is single and the **state** decides which job it
/// does."*
///
/// That is the second census the rule exists to prevent, and it cost exactly what a second census costs:
/// the arrows walk a list in three tabs and **move geometry** in a fourth, and the held-`K` overlay
/// could not say which — it rendered one row, `"list / nudge the mesh / Shift: flush it"`, whatever
/// was actually live. An author reading the key list got no answer to the only question a modal
/// grammar raises, *what do the arrows do right now*. (The overlay is badges on the controls now,
/// and the stance decides their [`Home`] as well as their text — so the arrows' badge is on the list
/// when they walk it and on the piece when they move it.)
///
/// With the phase in the table, one key carries two actions the way [`Binding::needs_shift`] already
/// lets it carry two: they are exclusive by construction, the collision test knows it, and `rows`
/// shows the one that is live.
///
/// **This does not make the mode safe on its own, and the corpus cannot settle whether it is.**
/// The corpus cannot close the gap — Raskin has never been
/// ingested, so there is no mode-error literature here to appeal to. The standing argument is
/// `build.rs`'s: the mode is acceptable *because it is drawn*, a ghost standing on the grid. This adds
/// a second place it is stated, which strictly improves on that; it does not replace it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    /// Nothing in hand. The arrows walk a list.
    Idle,
    /// A piece is held — taken with `Space` in the tile assembler, picked up with `B` on the map. The
    /// arrows move *it*.
    Holding,
    /// **A generated layout is waiting to be accepted or thrown away.**
    ///
    /// The third phase, and the one that pays for itself. Alvarez et al. 2018 (FDG,
    /// `10.1145/3235765.3235815`) added a two-step commit to the Evolutionary Dungeon Designer
    /// *because* apply-on-click was **"occasionally causing work loss due to accidental
    /// replacements"** — and `G` here rewrote the map on the keypress.
    ///
    /// Modelling it as a stance rather than as a flag is what made the door affordable: the four
    /// region-fills are `Idle`, so their row leaves the list while a proposal is up and the door's row
    /// takes its place. The Map context's row count is the same either way, and an author cannot start a
    /// second generate on top of an answer they have not looked at yet.
    Proposed,
    /// **The Tiles page is live** — the arrows walk the tiles already authored, not the meshes.
    ///
    /// The fourth phase, and it exists because the Tiles tab could make tiles and never show them.
    /// An author finished four and could not see the kit, could not reopen one to correct it, and had
    /// no way to notice they had built the same thing twice. The one that was wrong — a low wall
    /// sitting in the middle of its floor instead of flush — was only fixable by editing
    /// `compositions.yaml` by hand.
    ///
    /// It is a stance rather than a flag for the same reason `Proposed` is: the arrows and `Enter`
    /// mean something different while it is on, and a key list that did not say so would be lying.
    /// **It costs no new key.** `left`/`right` were unused on this tab at `Idle`, and
    /// The tab's own old rule was exactly that — *"There is one list on this tab, so there
    /// is nothing to switch between."* There are two pages now, so the reservation is spent.
    Browsing,
    /// **The composition picker has the arrows** — they walk the compositions, not the palette.
    ///
    /// The fifth phase, and it exists because the Map door's picker would otherwise be **mouse
    /// only**, which in this editor is not a route at all. The editor's own brief says it: *"this
    /// should be done by the keyboard, as key strokes are faster"*, and the crate's own palette
    /// test drives the palette from the keyboard for the same reason.
    ///
    /// It is a stance rather than a flag for the same reason `Proposed` and `Browsing` are: while it
    /// is on, **the arrows mean something different**, and a key list that did not say so would be
    /// lying. The `Map` context's arrows are `PalettePrev`/`PaletteNext` at
    /// [`Stance::Idle`], so they can be re-bound to the picker at this stance without a second key
    /// and without a collision.
    Picking,
}

impl Stance {
    /// **Every stance a binding could be judged against**, in one place because two things read it:
    /// [`Stances::overlaps`] asks whether two requirements can ever hold together, and the badge
    /// tests sweep it. A fifth stance therefore costs one edit here rather than two that must agree.
    pub const ALL: [Stance; 5] = [
        Stance::Idle,
        Stance::Holding,
        Stance::Proposed,
        Stance::Browsing,
        Stance::Picking,
    ];

    /// Can these two be live at the same moment? A stance is exactly one thing at a time, so this is
    /// equality — stated as a method anyway, so the collision test reads the same for both axes and a
    /// future third stance costs a decision here rather than a silent `==`.
    pub fn overlaps(self, other: Stance) -> bool {
        self == other
    }
}

/// **What a binding asks of the [`Stance`]**, and why it is three answers rather than two.
///
/// It was `Option<Stance>` — `None` for "the axis does not apply", `Some(s)` for "only in `s`" — on
/// exactly [`Binding::needs_shift`]'s shape. That was enough while every stance-fussy row wanted
/// *one* stance, and it could not say the thing the Tiles tab needed: **a tile verb belongs to every
/// stance except [`Stance::Browsing`]**. `Space` takes the piece at `Idle` and puts it back at
/// `Holding`, so `Only` is too narrow for it; `Any` is what it had, and `Any` is what let `Del`
/// empty a tile that was not on screen and `Space` print *"placing — arrows move the tile"* while the
/// arrows walked the tile list (the 2026-09-03 review's T4). A handler guard would have fixed the
/// key and left the badge overlay still offering the verb, which is the half of the defect the census
/// exists to own.
///
/// So the axis grew the one answer it was missing. `AnyBut` is not a fourth state to reason about:
/// [`Stances::allows`] answers all three the same way, and [`Stances::overlaps`] decides
/// exclusiveness by asking [`Stance::ALL`] rather than by case analysis, so a fifth stance cannot
/// make it quietly wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stances {
    /// The stance is not part of this binding; it fires whatever is in hand. What almost every row
    /// wants, and what every row wanted before this axis existed.
    Any,
    /// Fires only in this stance. Two rows on one key asking for different stances can never both be
    /// satisfied, which is what lets the arrows walk a list *and* move a piece without the handler
    /// deciding.
    Only(Stance),
    /// Fires in every stance but this one — *"the page you can see owns the keys"*, said in the
    /// table. See [`Stance::Browsing`].
    AnyBut(Stance),
}

impl Stances {
    /// Does this requirement hold at `live`?
    pub fn allows(self, live: Stance) -> bool {
        match self {
            Stances::Any => true,
            Stances::Only(want) => want.overlaps(live),
            Stances::AnyBut(never) => !never.overlaps(live),
        }
    }

    /// **Can two requirements ever hold at the same moment?** By enumeration rather than by cases:
    /// `AnyBut(a)` and `AnyBut(b)` overlap on every *other* stance, which is a fact about how many
    /// there are — so the answer reads [`Stance::ALL`] instead of encoding the count in an arm that
    /// a fifth stance would silently falsify.
    pub fn overlaps(self, other: Stances) -> bool {
        Stance::ALL
            .iter()
            .any(|s| self.allows(*s) && other.allows(*s))
    }
}

/// **Where a verb's badge is drawn while [`Action::Shortcuts`] is held.**
///
/// Two answers, and the second is what the first is not. There was a third — `Subject`, on the piece
/// in the world a verb acts on — and it was removed after being looked at rather than reasoned about:
/// the Map's subject is the *armed ghost*, which follows the pointer, so the block chased the mouse
/// across the viewport and parked on top of the legend. A location that moves with the cursor also
/// teaches nothing, which is the one thing this placement existed for — ExposeHK's third goal is
/// hotkeys at the **spatial** location of the thing they act through, and a moving spot has none.
/// A piece of geometry is not a control; by the same rule as everything else, its verbs say
/// themselves in the legend.
///
/// # Why this is a field of the census rather than a table beside it
///
/// The badge overlay replaced a centred two-column list of every chord, and the reason it could is
/// that a chord drawn *on the thing it acts on* is read by looking at the thing rather than by
/// mapping a phrase back onto it. That only works if **every** binding has somewhere to be drawn:
/// one row with no home is one verb that silently vanishes from the only place it was ever
/// announced, which is the failure this whole change is about (`R` and `Shift+Delete` were bound for
/// two sessions and invisible on a collapsed row).
///
/// So it is a field, and [`Draft::at`] is the only way to make a [`Binding`] — the compiler refuses a
/// row that has not said where it lives. That is stronger than a test, and it is the reason this cost
/// a suffix on every row of the census rather than a defaulted argument: `needs_shift: None` is an honest answer
/// ("this axis does not apply to me"), and `home: None` is not.
///
/// Malacria, Bailly, Harrison, Cockburn & Gutwin 2013, *Promoting Hotkey Use through Rehearsal with
/// ExposeHK* (`10.1145/2470654.2470735`), is the measured form of the design and its third goal is
/// exactly this field: *"EHK leverages human spatial memory by ensuring that hotkeys are displayed at
/// the spatial location of the underlying visual control."*
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Home {
    /// On the control this verb acts through.
    Control(ControlId),
    /// **In the legend**, for a verb that acts on neither.
    ///
    /// `Esc` backs out; there is nothing on screen it backs out *of* in particular. Pan turns the
    /// camera, whose one honest anchor — the compass — stands down while `K` is held; the region
    /// fills paint ground that is not a widget. About a fifth of this editor's vocabulary has no
    /// subject and no control, and pretending otherwise means drawing a chord on something it does
    /// not control.
    ///
    /// So they are drawn together, in a column over empty ground, **each with its description beside
    /// its chord**. That is the one place a badge is allowed to carry prose: everywhere else the
    /// thing under the badge already says what it is, and here there is no thing.
    ///
    /// It is not a leftovers bin. It is a stable spatial home — the same corner every time, in
    /// declaration order — which is what a hand learns. ExposeHK's third goal
    /// (`10.1145/2470654.2470735`) is that a chord sits somewhere the eye can go straight to; for a
    /// verb with no control, "the legend, third row" is that somewhere.
    Legend,
}

/// **Declare an enum and the array of every one of its variants, from one list.**
///
/// The variants are written once and both the type and `ALL` come out of them, so a variant with no
/// place in `ALL` is not a thing an author can write — there is nowhere to leave one out.
///
/// # It used to be two hand-written lists, and a test carried a third
///
/// [`ControlId::ALL`] was a typed-out `[ControlId; 19]` beside a typed-out enum, and
/// `crate::tiles::Mode`'s enumeration was not in the crate at all: `tests/headless.rs` carried
/// `const TABS: [Mode; 5]`. Both compiled with a new variant missing from them. A twentieth control
/// would simply never reach the badge census's paint order or any of the four ratchets that walk
/// `ALL`; a sixth panel would be dropped from the eleven tests that loop the tabs **and** make every
/// `checked >= TABS.len()` anti-vacuity floor easier to clear at the same time — a new panel making
/// the suite weaker and saying nothing.
///
/// [`ControlId::in_a_band`]'s exhaustive `match` was the only thing forcing an author's hand, and it
/// forces the classification rather than the list. This forces the list.
///
/// The length is `[$(stringify!($variant)),*].len()`, which is a `const` expression over an array of
/// `&str` — so `ALL` keeps the type `[$name; N]` its readers index and `into_iter()` by value,
/// rather than becoming a slice that would hand them `&$name` instead.
///
/// It lives here because [`ControlId`] does, and `crate::tiles` reaches it by path — one mechanism
/// with two users rather than a copy per module, which is the second census this module exists to
/// refuse, one level down.
macro_rules! enumerated {
    (
        $(#[$outer:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$variant_doc:meta])* $variant:ident ),* $(,)?
        }
        $(#[$all_doc:meta])*
        ALL;
    ) => {
        $(#[$outer])*
        $vis enum $name {
            $( $(#[$variant_doc])* $variant, )*
        }

        impl $name {
            $(#[$all_doc])*
            pub const ALL: [$name; [$(stringify!($variant)),*].len()] =
                [$($name::$variant),*];
        }
    };
}
pub(crate) use enumerated;

enumerated! {
    /// **A control the census can name.**
    ///
    /// Symbolic on purpose: `keys.rs` must not learn what a palette is, and a badge system querying
    /// fourteen domain markers (`PaletteRow`, `TagChip`, `CellButton`, …) would be the second census
    /// this module exists to delete. A panel attaches `crate::chrome::Control(id)` to the node it
    /// spawns, and the join is by id.
    ///
    /// **The rule that keeps this list honest:** a `ControlId` may only name a node that is on screen
    /// for the *whole* of every `(Context, Stance)` in which some binding homes to it. A pane that
    /// renders nothing until something is selected is not a home — its badge would vanish exactly
    /// when a new author needs it. `every_control_the_census_homes_a_verb_at_is_on_screen` in
    /// `tests/headless.rs` is what holds that, and it runs against an empty project as well as a
    /// populated one for precisely this reason.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum ControlId {
        /// The strip of panel chips — `1`, `2`, `3` — which also names the workspace you are in.
        WorkspaceStrip,
        /// Where you are: the kit and map name in the chrome bar.
        Title,
        /// The way out, to kits and maps.
        Back,
        /// The line in the status band that says to hold the shortcuts key. Holding it puts that key's
        /// own badge on the line that told you about it, which is the rehearsal loop closing on itself.
        Hint,
        /// The tab's own text pane — the Map's status block, the Meshes/Tiles detail pane, the anim
        /// bench's slots, the Compose body. Exactly one is ever laid out, because the others' panels are
        /// `Display::None`.
        ///
        /// **For a verb whose readout is the pane itself** — `Cmd+C`, the commit door on a derivation,
        /// each tab's undo pair (what undo changes is what the pane reports), the anim bench's
        /// scrub/play/ghost, the Compose carousel. Not a bin: it was briefly the home
        /// of seven unrelated groups — `I`, `M`, `T F G H [ ]`, `Z X V`, `B N O P`, `L …` — and that was
        /// the mistake this whole overlay exists to avoid: a container is not an anchor, so eleven bare
        /// chords piled against a pane's edge with nothing under them saying what any of them did. Each
        /// of those has a row of its own, and each now names it.
        Detail,
        /// The id headline of the piece being defined — the thing `I` types.
        IdField,
        /// **The COMPOSE tab's list of composition names** — the thing its `I` renames.
        ///
        /// **Its own id, and the ratchet is why.** The Meshes tab's `I` badge is on `IdField`, and
        /// `every_control_the_census_homes_a_verb_at_is_on_screen` **fails on two visible nodes
        /// claiming one id** — so the COMPOSE tab's badge cannot share it. The names are where the
        /// name being renamed is, so the badge belongs on them.
        ComposeNames,
        /// The `mount` row, which `M` cycles.
        Mount,
        /// The subgrid's own lattice of cells: what the cell cursor walks and what solid/edge/clear
        /// paints.
        CellGrid,
        /// The block of tag chips, and so the labels the VLM proposes into it.
        Tags,
        /// The scan button — the mesh as measured, which is what rescanning and turning act on.
        Mesh,
        /// The Map's PLACE list.
        Palette,
        /// The candidate/library/kit list the Meshes and Tiles tabs share.
        Pieces,
        /// The filter box above whichever list has one.
        Filter,
        /// The animation bench's rig list.
        Rigs,
        /// The Map's YAW row — the facing the turn cluster writes.
        Yaw,
        /// The Map's UNDER row — the piece under the cursor, which the piece-verbs act on and the row
        /// exists to name. Home is bound here for where it sits on the Map, not for that piece:
        /// `FrameView` frames the locked placement or the whole map and never reads the piece under
        /// the cursor.
        Under,
        /// The TILE card in the Tiles pane — the tile being assembled, open or not: its heading is on
        /// screen in every branch, including the one that says "press N to start one".
        Tile,
        /// The MEMBERS list of the open tile — the focus the member-verbs move. On screen whenever a
        /// verb homed here is live: every one is `Stance::Holding`, and Holding means an open tile
        /// with a focused member (`editor::sense_context`).
        Members,
        /// The GRID section of the open tile — the rung and layer its verbs walk. Absent with no tile
        /// open, and `badges::resolve` sends its verbs to the legend for exactly that state; with a
        /// tile open, the line that says "J for thirds" is the line `J` lands on.
        Grid,
    }
    /// Every one, so a ratchet can enumerate. A `ControlId` nothing homes to is a word with no
    /// meaning, and a `ControlId` no panel attaches is a badge that never appears.
    ///
    /// Generated with the enum by `enumerated!`, so the count and the list cannot disagree and a
    /// twentieth variant cannot be left out of it.
    ALL;
}

impl ControlId {
    /// **The id a guide names**, from its own `Debug` spelling — `"Palette"`, `"Title"`.
    ///
    /// A guide's `controls` block is written by a person, so it names a control the way a person would: the variant's own name.
    /// Resolving through [`Self::ALL`] rather than a hand-written table is the same rule the enum itself follows — one list, so a
    /// control added later is nameable with nothing else to edit. `None` is a guide naming a control this editor does not have,
    /// which `every_control_a_shipped_guide_names_resolves_to_exactly_one_rect` refuses and the running tour reports.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| format!("{id:?}") == name)
    }

    // A static `in_a_pane` table lived here once, with a headless validator holding it to the real
    // tree. It classified where a paned control's badge could go — and then the rails rework made
    // that a runtime question (`badges::fold_of` walks the actual `ScrollArea` ancestry), so the
    // table decided nothing and its validator guarded a behaviour that no longer existed. Deleted
    // rather than kept as documentation: a maintained parallel model of the UI tree is exactly the
    // second census this module exists to refuse.

    /// **Is this control in one of the frame's fixed-height bands?**
    ///
    /// It decides the badge's *shape*. A dock has room for a column, so every badge there is one row
    /// of a vertical list — the chord on the left, what it does on the right, the same shape as the
    /// legend. A band is twenty-six pixels of chrome and holds no column at all, so a badge there is
    /// the bare chord beside a control whose own words are already the verb: `‹ kits & maps`,
    /// `1 MESHES 2 TILES 3 COMPOSE`, the map's name, the hint line.
    ///
    /// One shape for the docks was asked for outright — *"put the z v in x labels in a vertical
    /// flexbox, and then the key legend to the right of it… I'd like to standard this across all of
    /// the UI on the left and right."* Before it, a dock could carry a bare letter on a row, a
    /// labelled column beside a list, and a keypad drawn as a cross, all at once.
    ///
    /// `a_control_in_a_band_really_is_in_one` checks this against the real tree.
    pub const fn in_a_band(self) -> bool {
        match self {
            ControlId::WorkspaceStrip | ControlId::Title | ControlId::Back | ControlId::Hint => true,
            ControlId::Detail
            | ControlId::IdField
            | ControlId::ComposeNames
            | ControlId::Mount
            | ControlId::CellGrid
            | ControlId::Tags
            | ControlId::Mesh
            | ControlId::Palette
            | ControlId::Pieces
            | ControlId::Filter
            | ControlId::Rigs
            | ControlId::Yaw
            | ControlId::Under
            | ControlId::Tile
            | ControlId::Members
            | ControlId::Grid => false,
        }
    }
}

enumerated! {
    /// Everything the editor can be asked to do.
    ///
    /// **Generated with the enum by `enumerated!`, so the count and the list cannot disagree** —
    /// the same mechanism `ControlId` uses, and for the same reason: a hand-typed list of a
    /// hundred-and-twenty-eight variants is a list that goes stale. **The parity test needs `ALL`**
    /// to say that every action is either migrated or on the unmigrated list, and a list that
    /// cannot be checked against the enum is a list that is not checked.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Action {
    // ── The workspaces (NV-02, #379) ──────────────────────────────────────────
    //
    // **Nine rows, and they replace four.** `view.switch_door` and `view.panel_1` to `view.panel_3`
    // are gone (their ids live on in `commands::RETIRED`, so a saved keymap that names one still
    // reads): a workspace *is* where you are, so switching to one and opening a panel of one are the
    // same act. `Cmd`/`Ctrl`+`1`…`9` is the owner's choice (2026-11-09, recorded on the issue), in
    // the fixed order `Workspace::ALL` gives, so a person's fingers keep their meaning across
    // releases. The budget (`no_context_gains_a_key`) is raised by exactly five in this commit,
    // naming this issue.
    //
    // **A bare digit is free again.** `1`, `2` and `3` were the panel slots of the open workspace and
    // `=` was "the other workspace"; with the chords on `Cmd`/`Ctrl` those four keys bind nothing.
    WorkspaceProject,
    WorkspaceMap,
    WorkspaceWorld,
    WorkspaceKit,
    WorkspaceAnimation,
    WorkspaceSound,
    WorkspaceFiles,
    WorkspaceGame,
    WorkspaceAgent,
    WorkspaceDesign,
    // ── Global ───────────────────────────────────────────────────────────────
    /// Walk the composition list.
    ComposePrev,
    ComposeNext,
    /// Arm the selected composition on the map, so a click stamps it.
    ComposeArm,
    /// **Rename the composition this tab is showing** — type a new name, and every map that stamps
    /// it follows.
    ///
    /// The same verb as [`Action::TypeId`], on a different subject: *"say what this thing is
    /// called"*. The Meshes tab's `I` renames a *candidate*'s id; this renames a *composition*'s.
    /// **One verb, two subjects, two contexts** — and the contexts never overlap, so the same key
    /// serves both. Enter dispatches `composition_rename`, the operation an agent calls.
    RenameComposition,
    /// **Take the arrows to the composition picker** — the Map door's list of compositions.
    ///
    /// A `Stance` and not a context, because the picker is a *list on the Map tab* rather than a tab
    /// of its own, and the arrows are already bound on the Map tab — to the palette. See
    /// [`Stance::Picking`].
    PickComposition,
    /// Walk the composition picker: the previous composition, or the next.
    CompositionPrev,
    CompositionNext,
    /// **Arm the composition the picker is on** — the Map door's half of the arm.
    ///
    /// The same verb as [`Action::ComposeArm`] and a different action, because the census allows one
    /// binding per action and the two doors' contexts never overlap. One operation underneath:
    /// `composition_arm`.
    ArmComposition,
    /// Walk the selected group's members. A second cursor, under the one that walks the groups.
    ComposeMemberPrev,
    ComposeMemberNext,
    /// Step the Compose carousel — the previous or next composition becomes the focal one. Its own
    /// keys rather than the arrows, which belong to whichever of the three lists has focus.
    CarouselPrev,
    CarouselNext,
    Save,
    /// **Snip an area of the editor** — arm it, drag a rectangle over the window, type a one-line
    /// note, and Enter saves a crop of that area with a file of what was under it. Escape cancels.
    ///
    /// It is a **capture**, not a registry operation: its output is a file a person and an agent
    /// read, and it changes no map, so it has no operation name. See `snip`.
    Snip,
    /// **Close the project** — leave this map for the project page and pick another.
    ///
    /// `Cmd+O` because "open something else" is what every editor binds it to, and this screen has
    /// no other opening verb to confuse it with. It is a **screen** change, not a tab: the editor is
    /// one state of the application (`screen.rs`), which is why the action lives here and the
    /// mechanism lives in `editor::back_to_the_menu`. File → Close project is this row.
    MainMenu,
    Undo,
    Redo,
    /// **Show every refusal this session has raised**, in a panel that is not on screen until asked
    /// for. See `chrome::Journal`.
    ShowErrors,
    /// Hold to label the interface: every live key, drawn on the thing it acts on. See
    /// `crate::badges`, and [`Home`] for how a verb knows where that is.
    Shortcuts,
    /// **Inspect the style under the pointer**: the editor's devtools for its own chrome, an overlay naming the
    /// classes, the style sheet rules and the lines that wrote them (`crate::style_inspect`).
    InspectStyle,
    /// Open the Tiles tab on the descriptor of the piece under the cursor.
    EditTile,
    // ── Map ──────────────────────────────────────────────────────────────────
    /// **Turn the thing being steered** — the ghost while a brush or a composition is armed, the
    /// placement under the cursor when the cursor is clear.
    ///
    /// One cluster, not two. `Z`/`C` used to aim the brush while these turned what was underneath,
    /// and the split was reported from the keyboard 2026-08-14: *"it felt weird to have a mesh
    /// selected and use R and T to rotate not my ghosted selection, but the mesh underneath it."*
    /// The subject now follows what is armed, the same rule `editor::cursor_is_clear` gives the
    /// click.
    TurnPieceLeft,
    TurnPieceRight,
    /// Cycle which piece of the stack under the cursor the piece-verbs act on — coincident
    /// pieces made "the placement under the cursor" ambiguous, and a nudge aimed at a header
    /// moved the wall under it. Each press names the next piece, bottom to top; Esc releases.
    CycleTarget,
    /// **Walk the palette — choose what to place, from the keyboard.**
    ///
    /// This did not exist. `EditorState::brush` had exactly one writer, the `on_row_click` mouse
    /// observer, so on the tab the code itself calls *"the job"* the most frequent act in the editor
    /// could only be done with the pointer. The author's brief was the opposite: *"this should be
    /// done by the keyboard, as key strokes are faster."*
    PalettePrev,
    PaletteNext,
    /// A quarter turn tipping the piece under the cursor about the map's X axis — set dressing;
    /// see `Placed::tip` for why quarter turns and why a hosting piece refuses. A placed piece tips
    /// through `placement_set_tip`, the operation an agent calls.
    TipX,
    /// The same quarter turn about Z.
    TipZ,
    /// Raise the piece under the cursor by one subgrid unit (`grid::SNAP / divisions`) — the
    /// authored `Placed::lift`, layered over the resolved height so stacking still follows. A placed
    /// piece lifts through `placement_set_lift`, the operation an agent calls.
    LiftUp,
    /// And back down.
    LiftDown,
    Fill,
    Remove,
    /// Frame the view: the locked placement when there is one, otherwise the whole map. Camera
    /// state, not a document change, so it has no operation.
    FrameView,
    /// **Show what the agent changed, now** (AF-04, #360) — the third route to Look, beside the look
    /// chip's button and the AGENT block's.
    ///
    /// The follow waits for a person who is using the view, and the chip disappears once the change
    /// has been shown; this is the way back to it for someone who has the *follow* switched off and no
    /// chip on screen, and the way an agent asks for it, because `blueprint/run_command` runs exactly
    /// what this chord runs. It moves the camera and clears the follow's own clocks, and it writes
    /// nothing: camera state, like [`Action::FrameView`], so it has no operation.
    ///
    /// **`Cmd+Shift+L`, and no tab owns it.** The issue's Decisions ask for a command with no default
    /// chord, which this cannot be: a [`Binding`] is a key by construction, so the chord is chosen to
    /// cost nothing a person has to learn — `L` is spoken for on the Map (the rule seed) and on Meshes
    /// (the labeler), and no context has this chord. A person who wants it on a key of their own
    /// rebinds it in the keymap screen, which is what the issue's "a person can bind it" means.
    LookAtAgentChange,
    /// Arm the move tool: click a piece to pick it up, click again to put it down.
    MoveMode,
    RenameMap,
    /// **Set the open map's rule seed**, the person's half of `rules_set` (E-081). `K` opens a
    /// one-number field; Enter dispatches the operation, so a person tuning a rule and an agent
    /// calling `rules_set` are one change with one undo.
    SetRule,
    /// Put the steered thing back to the rotation and tip it was authored at — same subject as
    /// [`Action::TurnPieceLeft`]. A placed piece straightens through `placement_set_pose`, the
    /// operation an agent calls, with yaw 0 and an upright tip.
    Straighten,
    /// Leave the removal mode without removing anything.
    Cancel,
    OwnToggle,
    Generate,
    /// Fill from what the kit's tiles DECLARE, rather than from what the map already shows.
    GenerateDeclared,
    /// Fill from the kit's COMPOSITIONS — whole tiles, laid as stamps rather than as placements.
    GenerateComposed,
    /// **Step the rung the map places on** — and therefore the grid it draws, because they are the
    /// same number. See `editor::Rung`, whose note records the two-mechanism arrangement this
    /// replaced.
    CycleGrid,
    /// **Keep the edge tokens read off the mesh.** The other half of the door is `Cancel`.
    /// See `tiles::DerivedEdges` and `blueprint_model::adjacency::derive_edges`.
    AcceptEdges,
    /// **Keep the generated layout.** The other half of the door is `Cancel`, which throws it away.
    /// See `editor::Proposal`.
    AcceptProposal,
    /// Keep the set in hand as a reusable group — see `editor::composition_from_set`.
    GroupFromSet,
    /// **Drill from the Tiles page into the Meshes page** — `right` on the tile list, the descend
    /// half of the column browser. The tile under the cursor stays selected and the next `Enter`
    /// drops the picked mesh into it.
    PageEnter,
    /// **Ascend back to the Tiles page** — `left` at idle on the Meshes page, mirroring
    /// [`Action::PageEnter`].
    PageLeave,
    /// **Reopen the selected tile for editing** from the Tiles page — `Enter` on the tile list,
    /// the verb the tab never had: every tile was a new blank one, so a tile saved wrong stayed
    /// wrong.
    TileOpen,
    /// **Walk the authored tiles on the Tiles page** — the `up`/`down` pair that moves the tile
    /// cursor, exactly as the library's own pair moves the mesh cursor.
    TilePrev,
    TileNext,
    /// **Put the open tile down** — `C` on the Tiles tab, and the verb whose absence bricked the
    /// tab.
    ///
    /// "No tile open" was a state you could only *fall* into: the arrival seed, an `Enter` on a row
    /// the kit had nothing for, or opening a composition the assembler cannot edit — and with
    /// every verb behind a size guard that returned in silence, the only escape was opening a
    /// different tile (the 2026-09-03 review's T1/T2). A door needs both directions, so this is the
    /// other one: the tile is put down and the Tiles page comes back, deliberately.
    ///
    /// `C` for close, and it is free on this tab — bare `C` is bound only in `Context::Compose`, and
    /// `Cmd+C` (copy this tab's text) is legal beside it on the rule `S`/`Cmd+S` already follows.
    /// It is also the letter this tab retired when the mode key went away, which is the one thing an
    /// author's hand may already associate with "the Tiles tab, but different".
    CloseTile,
    /// **Put the cursor in the filter box.** The box was reachable only by mouse, on a tab whose
    /// whole argument is that keystrokes are faster.
    FocusFilter,
    /// **Put the cursor in the tag box** — the same verb, one panel over, on the block that holds the
    /// project's whole vocabulary.
    ///
    /// Its own action rather than a second context for [`Action::FocusFilter`], because the two boxes
    /// are on screen **at the same moment**: the candidate list down the right, the tag block in the
    /// detail pane on the left. One key cannot mean both without asking which one the author meant,
    /// and a key that guesses is the thing this census exists to prevent.
    FocusTagFilter,
    /// **Add a token to the vocabulary** — the keyboard half of the tag block's `+` chip.
    ///
    /// The block draws the project's whole vocabulary and every chip was a mouse target and nothing
    /// else, so growing the vocabulary was a hand edit to `vocab.yaml` — the one file in the project
    /// whose comments are content. `Shift+T` opens the prompt with the axis on `kind`, cycled
    /// left/right; the `+` chip on an axis row opens it with that axis preset. Both go through
    /// `token_prompt`, one code path.
    NewToken,
    PanForward,
    PanBack,
    PanLeft,
    PanRight,
    TurnViewLeft,
    TurnViewRight,
    // ── Tiles ────────────────────────────────────────────────────────────────
    PrevCandidate,
    NextCandidate,
    TypeId,
    CycleMount,
    Accept,
    FoldPack,
    Rescan,
    /// **Send a library mesh back to `NOT IMPORTED`**, stripped, and land the cursor on it there.
    ///
    /// One verb since 2026-08-20. `DemoteTile` sat beside it on the shifted chord and named the same
    /// act — the candidate list *is* "meshes on disk not in the library", so taking an entry out
    /// always sends its mesh back; only the rescan and the cursor differed. See `tiles::remove_tile`.
    RemoveTile,
    /// Arm the clone tool: drag a box to take a copy of every placement inside it, then click to
    /// stamp the whole set somewhere else — as many times as it is held.
    CloneMode,
    /// Arm the run tool: drag a line and the armed piece repeats along it, at its own pitch.
    ///
    /// The fourth verb on the `B` family, and the one the other three could not be. A flood lays a
    /// grid — one piece, one yaw, one pitch, over a region — so it cannot draw a fence that turns
    /// and cannot draw one with a gap in it, and the grid's pitch is the *project's* lattice rather
    /// than the piece's.
    RunMode,
    /// The Tiles tab's own history. Separate from [`Action::Undo`] because the two stacks are
    /// separate — see `ImportState::undo`.
    UndoTile,
    RedoTile,
    // ── Tiles: the lattice ───────────────────────────────────────────────────
    // The subgrid was mouse-only, against `docs/ui/vision.md` P11's rule that everything reachable by mouse is
    // reachable by keyboard — a rule `tiles.rs` quotes at itself and then did not follow.
    CellLeft,
    CellRight,
    CellForward,
    CellBack,
    LayerDown,
    LayerUp,
    CellSolid,
    // ── Build (the Tiles tab's other half) ───────────────────────────────────
    /// **Walk the library list on the Tiles tab, with nothing in hand.**
    ///
    /// Two actions rather than reusing [`Action::BuildForward`] for both jobs, which is what this tab
    /// did until the census learned about [`Stance`]. The old arrangement could not be written down:
    /// one binding, two behaviours, and a key list that had to describe both at once — it read
    /// *"list / nudge the mesh / Shift: flush it"* whatever was actually happening.
    TileListPrev,
    TileListNext,
    BuildForward,
    /// The other two of the four. Added when the author said the arrows were not intuitive: two of
    /// four directions moved the piece and the other two walked the member list, so an isometric view
    /// offered NE/SW and nothing else. All four move it now, and `,`/`.` walk the members.
    BuildLeft,
    BuildRight,
    BuildBack,
    /// **Step to the previous / next member of the tile.**
    ///
    /// The missing primitive, reported 2026-08-12: *"once I place mesh down, and I place the second
    /// mesh down, how do I switch between two meshes to edit its placement?"* You could not.
    /// `Build::focus` is what `R`, `Delete`, the arrows and the flush all act on, and it is drawn in
    /// amber — and nothing an author could press moved it. A drop set it, removal and undo clamped
    /// it, and that was every writer there was.
    ///
    /// Left/right because **Compose already binds exactly this verb to them**, one level up: walking
    /// the members of the group in hand. Same key, same job, one level down — and it fills the arrow
    /// pair that did nothing on this tab.
    MemberPrev,
    MemberNext,
    BuildDown,
    BuildUp,
    BuildDrop,
    BuildSlot,
    /// **Take the piece in hand**, so the arrows steer the tile instead of the library list.
    /// `Esc` puts it back. See [`crate::build::Build::placing`].
    BuildArm,
    /// Step the tile assembler's own history back, and forward. See [`crate::build::TileHistory`].
    UndoBuild,
    RedoBuild,
    /// Put the focused mesh flush against that side of the tile. See [`crate::build::aligned`].
    AlignForward,
    AlignBack,
    AlignLeft,
    AlignRight,
    BuildNew,
    BuildDropMember,
    /// **Empty the tile** — the shifted form of removing one member, on the `RemoveTile`/`DemoteTile`
    /// precedent. One undo step, so it is recoverable.
    ClearTile,
    BuildTurn,
    BuildRung,
    CellEdge,
    CellClear,
    /// Mark every cell the mesh's geometry reaches. See `tiles::scan_mesh`.
    ScanMesh,
    /// Turn the mesh a quarter turn about one axis and re-measure it. See `tiles::rotate_mesh`.
    RotateMeshX,
    RotateMeshY,
    RotateMeshZ,
    /// Point the arrows at the candidate list.
    FocusCandidates,
    /// Copy the detail pane's text — top to bottom, as it reads — into the system clipboard.
    CopyInfo,
    /// Point them at the library list.
    FocusLibrary,
    /// Photograph the focused piece and ask the VLM for labels.
    SuggestLabels,
    /// Walk every piece missing judgement fields through the labeler — or cancel a running walk.
    SuggestAll,
    /// **Exclude the highlighted pack from this kit, or put it back.** One key, one concept — a
    /// separate restore verb would be a second way to say the same thing, and the row already says
    /// which state it is in.
    ExcludePack,
    /// Drop EVERY pending suggestion, cancel the batch, and abandon in-flight requests — the
    /// one-key way out of a labeling run that went wrong.
    DiscardAllSuggestions,
    // ── Anim ─────────────────────────────────────────────────────────────────
    PrevRig,
    NextRig,
    AdoptMeasured,
    UndoBench,
    RedoBench,
    ScrubBack,
    ScrubFwd,
    PlayPause,
    CheckAllRigs,
    /// Stage a translucent second figure playing the MEASURED gait numbers over the declared one.
    ToggleGhost,
    /// The stage camera's framing: figure / feet / side / ground.
    CycleCamPreset,
    /// **Show the rig bench's list, or put it away** (#522, `feedback-1795094222660`: *"I'd rather this not show by default, but a
    /// keyboard shortcut (Cmd+some key) to show here so it may be opened quickly"*).
    ///
    /// The list — the filter box and the scrolling bench — is `Display::None` when the workspace opens, so the Animation workspace
    /// arrives with the rig being inspected and no 264 px column the owner did not ask for. `Cmd`/`Ctrl`+`R` opens it and closes it, and
    /// the right dock's heading states the chord beside itself while the list is away, since a control that can vanish has to say how it
    /// comes back.
    ///
    /// **A view change, not a project one**, so it owes no operation: nothing about `rigs.yaml` changes, which is the same line
    /// [`Action::FrameView`] and the journal's key sit on. It is `Context::Anim` because it is the bench's own panel, and the chord is free
    /// on every tab, so nothing else fires with it.
    ToggleRigs,
    }
    /// Every action, so a ratchet can enumerate them.
    ALL;
}

/// **What a verb changes** (E-002, #129), the answer that decides whether it can be an operation.
///
/// The editor's rule is that a user action is a registered operation with both front ends dispatching
/// it. That rule has an edge the allowlist never named: an operation in `ops` takes a `Ctx` and returns
/// an `Outcome`, which is something that **happened** — a map saved, a piece turned. A verb that only
/// moves what you are looking through, or that lasts exactly as long as you hold a key, is not that, and
/// wrapping it would be a lie told in the registry.
///
/// So the classification is written down, and the parity test uses it: every `Project` verb owes an
/// operation, and a `View`/`Held`/`Modal` verb may stay a key with its reason in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Writes the blueprint: a map, a kit, a rig, a composition. **Owes an operation.**
    Project,
    /// Changes what a person is looking through — the grid rung, the journal, a camera, a page.
    /// A candidate view operation, the shape `view_cycle_grid` proved.
    View,
    /// Its effect *is* the hold: the shortcut overlay, a live pick, a world faded back.
    Held,
    /// One half of a conversation with a person: a cancel, an accept, a typed id.
    Modal,
    /// **Needs the World** — `Commands`, an `AssetServer`, or a `Query` over entities.
    ///
    /// `Ctx` carries *values* by clone, and its own doc says why: a trait with a lifetime on its methods
    /// cannot be a `dyn`, and the registry must be a `dyn` because operations are looked up by name. So a
    /// verb whose handler takes `&mut Commands` or a `Query<(Entity, &Placement)>` cannot become an
    /// operation without changing that trait for every operation there is.
    ///
    /// **It is not a gap in what an agent can do.** Pass 263 claimed an agent could not `undo`; that was
    /// wrong. `blueprint/operation_undo` takes a change back by id, and `blueprint/run_command` runs every
    /// registered command by id exactly as its key would — so all thirteen of these are already reachable
    /// over MCP, through the door that fits them rather than through the registry.
    ///
    /// **What is missing is narrower and worth stating**: none of them has a `Ctx` operation, so none is
    /// *logged* the way `placement_add` is, and an undo of an undo (`Redo`) or a per-panel history
    /// (`UndoTile`, `UndoBuild`, `UndoBench`) has no id an agent can cite. Closing that means a
    /// `Ctx::deferred` action — the shape `layout_propose`/`layout_accept` uses for a proposal — and it is
    /// an improvement in *symmetry*, not in *reach*. Nobody should build it expecting to unlock a
    /// capability; the capability is there.
    World,
    /// **Camera state only** — already reachable by an agent through a BRP method that says so.
    ///
    /// `blueprint/frame_view` moves the Map camera and is **not an operation**: its own doc says *"it
    /// moves the view, not the map: it is not an operation, it is not in the registry or the operation
    /// log, and it is not undoable."* The key and the method therefore already dispatch one thing — a
    /// `Ctx` operation would be a second name for it, which is the wrapper this issue exists to refuse.
    /// The same holds of the continuous pan and orbit arrows, which a front end reads every frame.
    Camera,
}

impl Action {
    /// **Is this verb offered right now?** Only a chord for a workspace that is not built answers
    /// no: **a workspace that is not built is refused, so its chord is not advertised.** The overlay
    /// drawing `Cmd+6` against a screen that answers "arrives with NV-09" would be the overlay
    /// claiming a key the editor refuses. The command and the palette still list it, and say why it
    /// does nothing.
    ///
    /// It was `fires_in_a_workspace_of(panels)` while the slot keys `1`, `2` and `3` were
    /// `Context::Global` and the thing they acted on was per workspace; those keys are gone (#379), so
    /// the panel count no longer decides anything.
    pub fn is_offered(self) -> bool {
        self.is_offered_in(&crate::workspace::WAITING)
    }

    /// **[`Self::is_offered`] against a table of unbuilt workspaces** — the seam a test fills (every real workspace is built).
    pub fn is_offered_in(self, waiting: &[(crate::workspace::Workspace, &'static str)]) -> bool {
        self.workspace().is_none_or(|w| crate::workspace::waiting_reason(waiting, w).is_none())
    }

    /// **The workspace this chord goes to**, or `None` for every other verb.
    ///
    /// It is read off the variant's own name rather than kept in a second table, so the chord, the
    /// command id and the destination are one fact: adding a workspace is one arm here and one row
    /// in [`BINDINGS`].
    pub fn workspace(self) -> Option<crate::workspace::Workspace> {
        use crate::workspace::Workspace;
        match self {
            Action::WorkspaceProject => Some(Workspace::Project),
            Action::WorkspaceMap => Some(Workspace::Map),
            Action::WorkspaceWorld => Some(Workspace::World),
            Action::WorkspaceKit => Some(Workspace::Kit),
            Action::WorkspaceAnimation => Some(Workspace::Animation),
            Action::WorkspaceSound => Some(Workspace::Sound),
            Action::WorkspaceFiles => Some(Workspace::Files),
            Action::WorkspaceGame => Some(Workspace::Game),
            Action::WorkspaceAgent => Some(Workspace::Agent),
            Action::WorkspaceDesign => Some(Workspace::Design),
            _ => None,
        }
    }

    /// **What kind of thing this verb changes**, so `UNMIGRATED` is a to-do list rather than a count.
    ///
    /// The allowlist's rule is that it may only shrink, and it has shrunk one action at a time — which
    /// made 89 entries look like 89 unfinished migrations. They are not. A verb that only *moves the
    /// view* has no project state to write, and one that is a key **held** for its whole effect
    /// reverses when released, so neither can be an operation in the shape `Ctx` describes. Naming
    /// that here is what turns "89 to go" into "this many, and this many that will never be".
    ///
    /// **`Project` is the only kind that owes an operation.** The parity test requires every `Project`
    /// verb to be either migrated or on `UNMIGRATED`, so the classification cannot be used to hide one.
    pub fn change(self) -> Change {
        match self {
            // **No project state: what a person is looking through.** These are candidate view
            // operations, the shape `view_cycle_grid` and `view_toggle_journal` proved.
            Action::CycleGrid
            | Action::ShowErrors
            | Action::MoveMode
            | Action::CycleTarget
            | Action::MainMenu
            | Action::TilePrev
            | Action::TileNext
            | Action::FocusFilter
            | Action::FocusTagFilter
            | Action::FocusLibrary
            | Action::FocusCandidates
            | Action::PrevCandidate
            | Action::NextCandidate
            | Action::CopyInfo
            // **The composition picker's cursor and its hold on the arrows** (E-002, #129 slice 22): view state, and
            // migrated to `composition_picker_toggle` and `composition_picker_walk`.
            | Action::PickComposition
            | Action::CompositionPrev
            | Action::CompositionNext
            // **The COMPOSE tab's cursors** (E-002, #129 slice 23): view state, migrated to `compose_walk`, `compose_focus`
            // and `compose_carousel_step`.
            | Action::ComposePrev
            | Action::ComposeNext
            | Action::ComposeMemberPrev
            | Action::ComposeMemberNext
            | Action::CarouselPrev
            | Action::CarouselNext
            // **The rig bench's list** (E-002, #129 slice 24): view state, migrated to `rig_walk`.
            | Action::PrevRig
            | Action::NextRig
            // **The candidate list's fold** (E-002, #129 slice 25): view state, migrated to `pack_fold`.
            | Action::FoldPack
            // **The rig bench's stage** (E-002, #129 slice 26): whether the figure plays, the phase a scrub holds and the
            // camera framing are what a person is looking at, migrated to `stage_play`, `stage_scrub` and `stage_camera`.
            | Action::PlayPause
            | Action::ScrubBack
            | Action::ScrubFwd
            | Action::CycleCamPreset
            // **The lattice grid's cursor** (E-002, #129 slice 27): the cell and layer a person is looking at, migrated to
            // `lattice_cursor_step`.
            | Action::CellLeft
            | Action::CellRight
            | Action::CellForward
            | Action::CellBack
            | Action::LayerDown
            | Action::LayerUp
            // **The tile in hand** (E-002, #129 slice 28): the draft on the Tiles tab, its focus, its ladder and whether the
            // piece is taken are session state until `Cmd+S` saves it; migrated to the `tile_*` operations.
            | Action::BuildArm
            | Action::MemberPrev
            | Action::MemberNext
            | Action::BuildRung
            | Action::BuildTurn
            | Action::BuildDropMember
            | Action::ClearTile
            // **The tile's arrows, flush, drop and hole keys** (E-002, #129 slice 29): they edit the draft on the Tiles
            // tab, session state until `Cmd+S` saves it (`Cmd+Z` there takes each back); migrated to the `tile_*` operations.
            | Action::BuildForward
            | Action::BuildBack
            | Action::BuildLeft
            | Action::BuildRight
            | Action::BuildUp
            | Action::BuildDown
            | Action::AlignForward
            | Action::AlignBack
            | Action::AlignLeft
            | Action::AlignRight
            | Action::BuildDrop
            | Action::BuildSlot
            // **The Tiles tab's own history** (E-002, #129 slice 30): `Cmd+Z` and `Cmd+Shift+Z` step the draft's record of
            // itself, session state like the draft; migrated to `tile_history_step`.
            | Action::UndoBuild
            | Action::RedoBuild
            // **The Map camera** (E-002, #129 slice 31): where the view looks and how it is turned are what a person is looking
            // through, session state; migrated to `camera_pan` and `camera_turn`. A held pan is the operation repeated every
            // frame (`ops::dispatch_repeat`), which is the model `ScrubBack` and `ScrubFwd` already follow.
            | Action::PanForward
            | Action::PanBack
            | Action::PanLeft
            | Action::PanRight
            | Action::TurnViewLeft
            | Action::TurnViewRight
            // **The Anim tab's project-wide check** (E-002, #129 slice 32): the summary face and a request to measure what has no
            // report yet, session state; migrated to `rig_check_all`.
            | Action::CheckAllRigs
            // **The Meshes tab's rescan** (E-002, #129 slice 33): the candidate list a person is looking at, read from the pack's
            // directory again; migrated to `kit_rescan`.
            | Action::Rescan
            // **The labeller's three requests** (E-002, #129 slice 34): photograph the focused piece, walk or hold the batch, and
            // drop everything the labeller holds. Requests to a background worker, not document changes (the labels that arrive
            // land through their own undoable write); migrated to `labels_suggest`, `labels_walk` and `labels_abandon`.
            | Action::SuggestLabels
            | Action::SuggestAll
            | Action::DiscardAllSuggestions
            // **The Tiles tab's page keys** (E-002, #129 slice 36): which page is up, the tile in hand opened or put down and the name
            // prompt, session state until `Cmd+S` saves the tile. They were classified `Camera` on a note that they were "read with
            // `pressed`, every frame": the `pressed` in `build::build_keys` is `just_pressed`, so each is a one-shot; migrated to
            // `tile_page_enter`, `tile_page_leave`, `tile_open`, `tile_close` and `tile_new`.
            | Action::BuildNew
            | Action::CloseTile
            | Action::PageEnter
            | Action::PageLeave
            | Action::TileOpen
            // **The rig bench's list shown or put away** (#522): a `Display` on the workspace's own column. Nothing in `rigs.yaml`
            // changes, so it is view state and owes no operation, the same line the journal's key and the outliner's row sit on.
            | Action::ToggleRigs
            // **The style inspector is an overlay over the chrome** (`crate::style_inspect`): what is shown, never what is
            // saved. `editor/inspect` is the agent's read of the same thing.
            | Action::InspectStyle => Change::View,

            // **Held, not pressed.** The effect is the hold: things fade, a pick is live, the overlay is
            // up. An operation whose effect reverses when a key is released is not a value an agent can
            // set once, so these stay keys. `Shortcuts` is the clearest: four systems read `pressed`.
            Action::FrameView
            | Action::LookAtAgentChange
            | Action::ToggleGhost => Change::Camera,

            Action::Shortcuts => Change::Held,

            // **A modal or a peel.** `Cancel` backs out of whatever is innermost — a proposal, a note box,
            // the journal — so it has no single answer to "what does this change"; `Accept` and `TypeId`
            // are the other half of a dialog's conversation with a person.
            Action::Cancel | Action::Accept | Action::TypeId => Change::Modal,

            Action::Undo
            | Action::Redo
            | Action::UndoTile
            | Action::RedoTile => Change::World,
            // (`UndoBench` and `RedoBench` left this list for `rig_history_step`: they write `rigs.yaml`, so they are `Project`.)

            // Everything else writes the blueprint and owes an operation.
            _ => Change::Project,
        }
    }

    /// **The registered operation this action dispatches, or `None` if it has not been migrated.**
    ///
    /// **An action that names an operation is migrated** (E-025, decided 2026-10-22): its key
    /// dispatches a registered operation, so an agent can do the same thing. The parity test checks
    /// each name against the registry and checks that the UI path dispatches it. The action stays
    /// in this enum, so the Typing guard still applies to it.
    pub fn operation(self) -> Option<&'static str> {
        match self {
            Action::OwnToggle => Some("placement_set_pin"),
            Action::TurnPieceLeft | Action::TurnPieceRight => Some("placement_set_yaw"),
            Action::TipX | Action::TipZ => Some("placement_set_tip"),
            Action::LiftUp | Action::LiftDown => Some("placement_set_lift"),
            // **The grid rung is view state, and `Ctx::view` is how an operation reaches one**
            // (E-002, #129). The key dispatches the same operation an agent calls.
            Action::CycleGrid => Some("view_cycle_grid"),
            // **The journal is a panel, and which panel is up is view state** (E-002, #129).
            Action::ShowErrors => Some("view_toggle_journal"),
            // **The style inspector is an overlay, so view state** (`crate::style_inspect`): `Cmd+Alt+I` dispatches the operation an
            // agent calls, the shape the journal's key set.
            Action::InspectStyle => Some("view_toggle_style_inspector"),
            // **The composition picker's cursor is view state** (E-002, #129 slice 22): `P` gives the arrows to the picker
            // and Shift+up and Shift+down walk it, through the operations an agent calls.
            Action::PickComposition => Some("composition_picker_toggle"),
            Action::CompositionPrev | Action::CompositionNext => Some("composition_picker_walk"),
            // **The COMPOSE tab's cursors are view state** (E-002, #129 slice 23): up and down walk the focused list, left and
            // right choose it, and `O` and `P` step the carousel, through the operations an agent calls.
            Action::ComposePrev | Action::ComposeNext => Some("compose_walk"),
            Action::ComposeMemberPrev | Action::ComposeMemberNext => Some("compose_focus"),
            Action::CarouselPrev | Action::CarouselNext => Some("compose_carousel_step"),
            // **The rig list and the Tiles page's rows are cursors, so view state** (E-002, #129 slice 24): up and down walk
            // them through the operations an agent calls.
            Action::PrevRig | Action::NextRig => Some("rig_walk"),
            Action::TilePrev | Action::TileNext => Some("tile_page_walk"),
            // **A fold and the filter boxes' keyboard are view state** (E-002, #129 slice 25): `Space` folds, `F` and `/`
            // take a box, through the operations an agent calls.
            Action::FoldPack => Some("pack_fold"),
            Action::FocusFilter | Action::FocusTagFilter => Some("filter_focus"),
            // **The rig bench's stage is view state** (E-002, #129 slice 26): `Space` plays and pauses, the held left and right
            // arrows scrub the paused figure's phase and `V` frames the camera, through the operations an agent calls.
            Action::PlayPause => Some("stage_play"),
            Action::ScrubBack | Action::ScrubFwd => Some("stage_scrub"),
            Action::CycleCamPreset => Some("stage_camera"),
            // **The rig bench's list shown or put away** (#522) is view state, and like the journal's key it dispatches the
            // operation an agent calls, so the chord and an MCP call decide "toggle" in one place.
            Action::ToggleRigs => Some("view_toggle_rigs"),
            // **The lattice grid's cursor is view state** (E-002, #129 slice 27): `F`, `H`, `T` and `G` step the selected cell
            // and `[` and `]` the layer, through the operation an agent calls.
            Action::CellLeft
            | Action::CellRight
            | Action::CellForward
            | Action::CellBack
            | Action::LayerDown
            | Action::LayerUp => Some("lattice_cursor_step"),
            // **The tile in hand is session state** (E-002, #129 slice 28): `Space` takes the piece, `,` and `.` walk the
            // members, `J` deepens the ladder, `R` turns, the remove key removes and Shift with it empties, through the
            // operations an agent calls.
            Action::BuildArm => Some("tile_hand_arm"),
            Action::MemberPrev | Action::MemberNext => Some("tile_member_focus"),
            Action::BuildRung => Some("tile_grid_deepen"),
            Action::BuildTurn => Some("tile_member_turn"),
            Action::BuildDropMember => Some("tile_member_remove"),
            Action::ClearTile => Some("tile_clear"),
            // **The tile's arrows and what they do to a piece** (E-002, #129 slice 29): the four arrows and `[` and `]` nudge
            // the focused member along its ladder, Shift with an arrow puts it flush, Enter drops the picked piece and the
            // hole key drops a hole, through the operations an agent calls.
            Action::BuildForward
            | Action::BuildBack
            | Action::BuildLeft
            | Action::BuildRight
            | Action::BuildUp
            | Action::BuildDown => Some("tile_member_nudge"),
            Action::AlignForward | Action::AlignBack | Action::AlignLeft | Action::AlignRight => Some("tile_member_flush"),
            Action::BuildDrop => Some("tile_member_drop"),
            Action::BuildSlot => Some("tile_slot_drop"),
            // **The tab's history** (E-002, #129 slice 30): `Cmd+Z` and `Cmd+Shift+Z` on the Tiles tab step it back and forward,
            // through the operation an agent calls.
            Action::UndoBuild | Action::RedoBuild => Some("tile_history_step"),
            // **The Map camera is view state** (E-002, #129 slice 31): `W`, `A`, `S` and `D` pan the view, held, and `Q` and `E`
            // turn it a quarter, through the operations an agent calls.
            Action::PanForward | Action::PanBack | Action::PanLeft | Action::PanRight => Some("camera_pan"),
            Action::TurnViewLeft | Action::TurnViewRight => Some("camera_turn"),
            // **The Anim tab's project-wide check is view state and a request to the watcher** (E-002, #129 slice 32): `C` shows
            // the summary and queues what has no report, through the operation an agent calls.
            Action::CheckAllRigs => Some("rig_check_all"),
            // **The Meshes tab's rescan is a request to read the pack's directory again** (E-002, #129 slice 33): `R` asks for it
            // through the operation an agent calls.
            Action::Rescan => Some("kit_rescan"),
            // **The labeller's three requests** (E-002, #129 slice 34): `L`, `Shift+L` and `Shift+Y` ask the labeller through the
            // operations an agent calls.
            Action::SuggestLabels => Some("labels_suggest"),
            Action::SuggestAll => Some("labels_walk"),
            Action::DiscardAllSuggestions => Some("labels_abandon"),
            // **The rig bench's history** (E-002, #129 slice 35): `Cmd+Z` and `Cmd+Shift+Z` on the Anim tab step the bench's record
            // of `rigs.yaml` back and forward through the operation an agent calls.
            Action::UndoBench | Action::RedoBench => Some("rig_history_step"),
            // **The Tiles tab's page keys** (E-002, #129 slice 36): `right`, `left`, `Enter`, `C` and `N` move between the pages, open
            // and close the tile in hand and name a new one, through the operations an agent calls.
            Action::PageEnter => Some("tile_page_enter"),
            Action::PageLeave => Some("tile_page_leave"),
            Action::TileOpen => Some("tile_open"),
            Action::CloseTile => Some("tile_close"),
            Action::BuildNew => Some("tile_new"),
            // **The shelf's arrows and its two lists** (E-002, #129 slice 37): `up` and `down` walk the list that has the arrows (the
            // Meshes tab's library or candidates, the Tiles tab's library) and `left` and `right` choose which, through the operations
            // an agent calls.
            Action::PrevCandidate | Action::NextCandidate | Action::TileListPrev | Action::TileListNext => Some("shelf_walk"),
            Action::FocusCandidates | Action::FocusLibrary => Some("shelf_focus"),
            // **The define key** (E-002, #129 slice 38): `Cmd+Delete` on the Map sends a piece to the Meshes tab through `piece_edit`.
            Action::EditTile => Some("piece_edit"),
            // **The tool keys** (E-002, #129): `B`, `Shift+B` and the run chord arm a tool through `tool_arm`.
            // **`Remove` arms a tool, so it names the arming operation** (E-002, #129). It named
            // `placement_remove`, a write the key does not make: its handler calls `arm_tool`, and
            // its own command is titled "Remove mode". **`NoteTool` was the other, and is gone**:
            // #709 gives the note gesture to the select tool, so there is no mode to arm.
            Action::MoveMode | Action::CloneMode | Action::RunMode | Action::Remove => Some("tool_arm"),
            // **The bench's ghost is an overlay, which is view state** (E-002, #129): `G` and the chip toggle it
            // through `view_toggle_ghost`, the operation an agent calls.
            Action::ToggleGhost => Some("view_toggle_ghost"),
            // **The snip is view state too** (E-002, #129): `Cmd+\` arms a capture, and the same key
            // puts it away. The file a *completed* rectangle writes is the drag's own path.
            Action::Snip => Some("snip_arm"),
            Action::Straighten => Some("placement_set_pose"),
            Action::PalettePrev | Action::PaletteNext => Some("brush_arm"),
            Action::ArmComposition | Action::ComposeArm => Some("composition_arm"),
            Action::RenameComposition => Some("composition_rename"),
            Action::CycleMount => Some("piece_set_mount"),
            Action::ExcludePack => Some("pack_set_excluded"),
            Action::RemoveTile => Some("piece_remove"),
            Action::RotateMeshX | Action::RotateMeshY | Action::RotateMeshZ => Some("piece_turn"),
            Action::CellSolid
            | Action::CellEdge
            | Action::CellClear
            | Action::AcceptEdges
            | Action::ScanMesh => {
                Some("piece_set_cells")
            }
            Action::NewToken => Some("vocab_add_token"),
            Action::AdoptMeasured => Some("rig_adopt_measured"),
            Action::GroupFromSet => Some("composition_define"),
            Action::RenameMap => Some("map_rename"),
            Action::SetRule => Some("rules_set"),
            // **Each workspace chord is `door_open` with its own workspace**, which is the same
            // operation the menu, the palette and an agent call (P1). `Action::workspace()` is what
            // the handler reads, so the chord and the id cannot disagree.
            Action::WorkspaceProject
            | Action::WorkspaceMap
            | Action::WorkspaceWorld
            | Action::WorkspaceKit
            | Action::WorkspaceAnimation
            | Action::WorkspaceSound
            | Action::WorkspaceFiles
            | Action::WorkspaceGame
            | Action::WorkspaceAgent
            | Action::WorkspaceDesign => Some("door_open"),
            // **The three generate sources and the commit door** (S-001). Each key dispatches the
            // same operation an agent calls: `propose_layout` for the three, `accept_layout` for
            // Enter. `Action::Cancel` stays unmigrated — it peels several things.
            Action::Generate | Action::GenerateDeclared | Action::GenerateComposed => {
                Some("layout_propose")
            }
            Action::AcceptProposal => Some("layout_accept"),
            Action::Fill => Some("fill"),
            Action::Save => Some("map_save"),
            _ => None,
        }
    }
}

/// One binding: the key, when it is live, and how to say it.
pub struct Binding {
    pub action: Action,
    pub key: KeyCode,
    /// Whether the platform command modifier ([`MOD_KEYS`]) must be held. `false` is the bare key.
    pub needs_mod: bool,
    /// **What this binding asks of Shift**, and why it is three states rather than two.
    ///
    /// `None` — Shift is not part of this binding, and holding it changes nothing. This is what every
    /// row wants by default, and making it mean *"Shift must be up"* would have broken the one place
    /// that already reads Shift: `tiles::rotate_mesh` takes `Shift` as the override that turns a piece
    /// anyway and reports how many lattice cells it cleared, and it gets there through
    /// `just_pressed(RotateMeshX)`. A strict rule would have stopped `Shift+N` firing at all, deleting
    /// a documented escape hatch as a side effect of adding redo.
    ///
    /// `Some(true)` — Shift must be held. `Some(false)` — Shift must be up.
    ///
    /// Those two exist so `Cmd+Z` and `Shift+Cmd+Z` are different bindings rather than one that fires
    /// twice: undo declares `Some(false)`, redo `Some(true)`, and the collision test below knows they
    /// can never both be satisfied.
    pub needs_shift: Option<bool>,
    /// **Whether Alt (Option on a Mac) must be held.** `false` is indifferent, which is what every row was before
    /// one asked for it: the census's rows do not look at Alt. A row that asks for it is a third chord on its key,
    /// beside the bare key and the modifier's, for a verb a person reaches deliberately (the style inspector's
    /// `Cmd+Alt+I`, the devtools chord). The collision test still treats an Alt row as sharing its key and
    /// modifier with any other row on them, because an indifferent row fires with Alt held.
    pub needs_alt: bool,
    /// **What this binding asks of the [`Stance`]**, on exactly the rule [`Binding::needs_shift`]
    /// follows — and with the third answer that rule does not need. [`Stances`] carries the whole
    /// argument: `Any` is the default that changed no row when the axis arrived, `Only` is what
    /// keeps the arrows from walking a list and moving a piece at once, and `AnyBut` is how a verb
    /// says it belongs to the tile rather than to the page that hides it.
    pub needs_stance: Stances,
    pub context: Context,
    /// How the BARE key reads in the panel — `S`, `Z`, `up`. The modifier is **not** written here:
    /// `rows` prepends [`MOD_NAME`] when `needs_mod`, so the one panel that shows this list says
    /// `Cmd+S` on a Mac and `Ctrl+S` elsewhere without a second census to keep in step.
    pub chord: &'static str,
    /// What it does, in the fewest words that stay true.
    pub does: &'static str,
    /// **Where this verb's badge is drawn.** See [`Home`], and [`Draft::at`] for why there is no
    /// default.
    pub home: Home,
    /// **The one deliberate hole in the filter focus guard.**
    ///
    /// `false` for every row except the list walks ([`Draft::also_filtered`]); while
    /// [`Holder::Filter`] is standing over the tab, only these fire — and only on the tab they belong
    /// to. Everything else — `Enter`, `Esc`, `Space`, letters, the tab chords, `Cmd+S` — stays
    /// suppressed exactly as it is while [`Context::Typing`] holds the keyboard, and
    /// `only_the_list_walks_fire_while_a_filter_box_holds_the_keys` polices that over the whole
    /// table.
    pub while_filtering: bool,
    /// **The journal panel's own keys.**
    ///
    /// `false` for every row except the three the panel names in its footer
    /// ([`Draft::also_journal`]); while [`Holder::Journal`] is up, only these fire, and the tab is
    /// not consulted. This is what stopped one `Esc` closing the journal *and* peeling a map layer
    /// *and* leaving the Tiles page *and* discarding an edge proposal.
    pub while_journal: bool,
}

/// **A binding that has not said where it lives yet.**
///
/// The four constructors below return one of these, and [`Draft::at`] is the only way out — so a row
/// cannot reach [`BINDINGS`] without a [`Home`], and *"nothing falls off the badge overlay"* is the
/// compiler's answer rather than a test's.
pub struct Draft {
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    needs_shift: Option<bool>,
    needs_alt: bool,
    needs_stance: Stances,
    context: Context,
    while_filtering: bool,
    while_journal: bool,
    chord: &'static str,
    does: &'static str,
}

impl Draft {
    /// Say where this verb's badge goes, and become a [`Binding`].
    pub const fn at(self, home: Home) -> Binding {
        Binding {
            action: self.action,
            key: self.key,
            needs_mod: self.needs_mod,
            needs_shift: self.needs_shift,
            needs_alt: self.needs_alt,
            needs_stance: self.needs_stance,
            context: self.context,
            while_filtering: self.while_filtering,
            while_journal: self.while_journal,
            chord: self.chord,
            does: self.does,
            home,
        }
    }

    /// **A list-walk row stays live while the filter box owns the keyboard.**
    ///
    /// Names exactly what it buys: the walk whose rows the box narrows. Chainable before
    /// [`Draft::at`], and deliberately not a constructor parameter — a row has to say it is a list
    /// walk to get the exemption, and a new walk forgotten here is a dead key while filtering, which
    /// is the defect the exemption was built to close.
    ///
    /// It does **not** cross tabs: `allowed` also requires the row's own context to overlap the
    /// live tab, so the Rigs box narrowing the rig list cannot walk the Meshes list.
    pub const fn also_filtered(mut self) -> Draft {
        self.while_filtering = true;
        self
    }

    /// **A row the open journal answers to.** Chainable before [`Draft::at`], and deliberately not a
    /// constructor parameter — a row has to say the journal is a surface it belongs to, and a row
    /// forgotten here is simply quiet while the panel is up, which is the correct default.
    pub const fn also_journal(mut self) -> Draft {
        self.while_journal = true;
        self
    }

    /// **A verb the page you can see owns** — live in every stance but this one.
    ///
    /// Chainable before [`Draft::at`], and a modifier rather than a constructor parameter for
    /// [`Draft::also_filtered`]'s reason: exclusion is a claim a row has to make. Every tile-editing
    /// verb on the Tiles tab makes it about [`Stance::Browsing`] — `Del`, `Shift+Del`, `R`, `Space`,
    /// `[`, `]`, `J` and the tile's own undo pair were all `Stances::Any`, so they fired on the tile
    /// the Tiles *page* was hiding: `Shift+Del` emptied an off-screen tile and `Space` announced
    /// *"placing — arrows move the tile"* while the arrows walked the tile list.
    ///
    /// Stated here rather than as an `if build.browsing.is_some()` in the handler, because the badge
    /// overlay reads the census: a guard would have made the key quiet and left the row still
    /// offering the verb, which is the lie [`Stance`] exists to prevent.
    pub const fn unless(mut self, stance: Stance) -> Draft {
        self.needs_stance = Stances::AnyBut(stance);
        self
    }

    /// **A row that asks for Alt as well** ([`Binding::needs_alt`]). Chainable before [`Draft::at`], a claim a row
    /// makes rather than a constructor parameter, for [`Draft::also_filtered`]'s reason.
    pub const fn with_alt(mut self) -> Draft {
        self.needs_alt = true;
        self
    }
}

/// The command modifier, per platform. **Cmd on a Mac, Ctrl everywhere else** — an editor that wanted
/// Ctrl+S on macOS would be the only application on the machine that did, and `Cmd+Z` silently doing
/// nothing is exactly how a working undo stack gets reported as broken.
#[cfg(target_os = "macos")]
pub const MOD_KEYS: [KeyCode; 2] = [KeyCode::SuperLeft, KeyCode::SuperRight];
#[cfg(not(target_os = "macos"))]
pub const MOD_KEYS: [KeyCode; 2] = [KeyCode::ControlLeft, KeyCode::ControlRight];

/// Shift, either side. Not platform-dependent — unlike [`MOD_KEYS`], Shift is Shift everywhere.
pub const SHIFT_KEYS: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];

/// Alt/Option, either side — **free placement while placing**, and nothing else.
///
/// It has its own modifier so that [`shift_held`] can mean exactly one thing. Free placement used to
/// live on [`MOD_KEYS`], which made Shift read as "one rung finer" from bare and "back onto a
/// lattice" from the modifier — a modifier whose meaning inverts depending on another modifier does
/// not get learned.
pub const ALT_KEYS: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::AltRight];

/// What [`MOD_KEYS`] is called in writing. The panel and every status line take the name from here so
/// no string in this crate can claim a modifier the build does not read.
#[cfg(target_os = "macos")]
pub const MOD_NAME: &str = "Cmd";
#[cfg(not(target_os = "macos"))]
pub const MOD_NAME: &str = "Ctrl";

/// What [`ALT_KEYS`] is called in writing, on the same rule as [`MOD_NAME`]: the key's own label.
#[cfg(target_os = "macos")]
pub const ALT_NAME: &str = "Option";
#[cfg(not(target_os = "macos"))]
pub const ALT_NAME: &str = "Alt";

/// The delete key, per platform. A Mac keyboard's `delete` sends **Backspace**; the key winit calls
/// `Delete` is the one macOS keyboards label `fn+delete` and most do not have at all — so binding
/// `Delete` there is binding a key the author cannot press.
///
/// **Tiles only.** The map's removal moved to `X` so the whole map vocabulary — pan, turn, aim,
/// remove — sits under the left hand without reaching. Removing a tile from the library is a rarer
/// and more destructive act in a tab whose letters are nearly all spoken for, and it keeps the key
/// whose name says what it does.
#[cfg(target_os = "macos")]
pub const REMOVE_KEY: KeyCode = KeyCode::Backspace;
#[cfg(not(target_os = "macos"))]
pub const REMOVE_KEY: KeyCode = KeyCode::Delete;

/// What [`REMOVE_KEY`] is called in writing, on the same rule as [`MOD_NAME`].
#[cfg(target_os = "macos")]
pub const REMOVE_NAME: &str = "Delete";
#[cfg(not(target_os = "macos"))]
pub const REMOVE_NAME: &str = "Del";

/// **The commands that exist only in development mode** (`docs/design/hot-chrome.md` C1, C7; HC-06, #773): the editor's devtools for
/// its own chrome. They stay rows of the census and of the registry, because a settings file may rebind one by id and a release reads
/// that file the same way; what a release lacks is everything that acts on them. Without [`crate::dev_mode::DevMode`] the matcher
/// has no system that reads one, and the palette, the menus, the keymap screen and the key badges leave it out
/// ([`crate::commands::is_dev_only`]).
pub const DEV_ONLY_ACTIONS: &[Action] = &[Action::InspectStyle];

/// **The census.** Adding a binding means adding a row here; nothing else in this crate is allowed to
/// name a `KeyCode` for an action.
pub const BINDINGS: &[Binding] = &[
    // **The workspaces, on `Cmd`/`Ctrl`+`1` to `9`** (NV-02, #379). One row per workspace, in the
    // order `Workspace::ALL` gives, so the chord, the command id and the registry cannot disagree
    // about which workspace is second. They are `Global` because where you are is not a property of
    // a panel.
    //
    // **A modified digit and a bare one are two keys**, on the rule `S`/`Cmd+S` and `Z`/`Cmd+Z`
    // already follow: `just_pressed` refuses a bare binding while the modifier is down and a
    // modified one while it is not. So `Cmd`+`2` goes to the Map workspace and `2` opens the second
    // panel of whichever workspace is open — the same digit, two meanings, told apart by the
    // modifier the way every other pair in this census is.
    //
    // **A workspace that is not built is still bound, and still answers.** Its command's `enabled`
    // names the issue that brings it, which is the rule every other disabled verb keeps; a chord
    // that did nothing at all would be a dead key with no explanation.
    //
    // **The keys do not move with what is built.** `Cmd`+`1` is Project in this release, when
    // Project is not registered, and it is still Project when NV-08 lands — a chord that walked to
    // whatever happened to be built would renumber a person's fingers on every release.
    //
    // **The chord is spelled `Ctrl+2`, not `Ctrl+Digit2`** (GD-11, #373): the strip's one badge lists every offered workspace chord on one
    // line, and with Files registered the longer spelling grew the badge until it was drawn over the strip's own "Switch to" mark.
    //
    // **One `does` for all nine**, so the census collapses them into one badge on the strip, the
    // way the three panel slots once were (`badges` joins neighbours that share a home and a `does`).
    // Nine separate badges on one control would break `no_home_carries_more_than_it_can_show`.
    b(
        Action::WorkspaceProject,
        KeyCode::Digit1,
        true,
        Context::Global,
        "1",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceMap,
        KeyCode::Digit2,
        true,
        Context::Global,
        "2",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceWorld,
        KeyCode::Digit3,
        true,
        Context::Global,
        "3",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceKit,
        KeyCode::Digit4,
        true,
        Context::Global,
        "4",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceAnimation,
        KeyCode::Digit5,
        true,
        Context::Global,
        "5",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceSound,
        KeyCode::Digit6,
        true,
        Context::Global,
        "6",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceFiles,
        KeyCode::Digit7,
        true,
        Context::Global,
        "7",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceGame,
        KeyCode::Digit8,
        true,
        Context::Global,
        "8",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    b(
        Action::WorkspaceAgent,
        KeyCode::Digit9,
        true,
        Context::Global,
        "9",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    // **`Cmd`/`Ctrl`+`0` is the tenth workspace, Design** (SG-05, #404), appended so no chord changes meaning.
    //
    // **Shift must be up**, because `Cmd+Shift+0` is the interface size's reset
    // (`chords::Fixed::ScaleReset`, `feedback-1794783912982`). A row indifferent to Shift would fire
    // the workspace *and* the reset on one press, which is the collision the scale issue's own note
    // says to settle rather than shadow; `Shift` is the whole difference between the two chords, so
    // stating it here is what keeps them two.
    bs(
        Action::WorkspaceDesign,
        KeyCode::Digit0,
        true,
        false,
        Context::Global,
        "0",
        "workspace 1 to 0",
    )
    .at(Home::Control(ControlId::WorkspaceStrip)),
    // **`Cmd`+remove, not `Cmd`+a tab key.**
    // **`Cmd`+remove opens the piece under the cursor for editing.** It was `Cmd`+the tab key, on the
    // argument that one key could carry both "the Tiles tab" and "the Tiles tab, about this piece".
    // That was tidy and it was not what an author reached for: asked what should happen when they
    // press a chord on a piece they got wrong, the answer was "open it for editing", and the chord
    // they reached for was the remove key with the command modifier — "get this out of my way and
    // let me fix it". The bare remove key is unbound on the Map, so this pairs with nothing and
    // collides with nothing.
    // **One question, with an ordered answer**: the piece under the cursor, and failing that the
    // PLACE selection. It reached only pieces standing on the map, so a piece selected in PLACE —
    // which the author is looking straight at — answered "nothing here to edit". The first fix keyed
    // on whether the pointer was over the interface, which made the answer depend on where the mouse
    // happened to be resting; ordering it does not.
    b(
        Action::EditTile,
        REMOVE_KEY,
        true,
        Context::Global,
        REMOVE_NAME,
        "define this piece",
    )
    .at(Home::Legend),
    // **Held, not toggled**, and read with `keys::pressed`. The list is a thing you glance at with a
    // thumb down, not a mode you enter and have to leave — and a modal you can forget you opened is a
    // modal that eats the next keystroke.
    b(
        Action::Shortcuts,
        KeyCode::KeyK,
        false,
        Context::Global,
        "K",
        "hold: every key lands on what it does",
    )
    .at(Home::Control(ControlId::Hint)),
    b(
        Action::Save,
        KeyCode::KeyS,
        true,
        Context::Global,
        "S",
        "save",
    )
    .at(Home::Control(ControlId::Title)),
    b(
        Action::Snip,
        KeyCode::Backslash,
        true,
        Context::Global,
        "\\",
        "snip an area",
    )
    .at(Home::Control(ControlId::Title)),
    b(
        Action::MainMenu,
        KeyCode::KeyO,
        true,
        Context::Global,
        "O",
        "back to the menu",
    )
    .at(Home::Control(ControlId::Back)),
    // **`Cmd+E` for the errors, and the legend is where it lives** — the panel it opens is not on
    // screen to carry a badge, which is exactly the case `Home::Legend` is for.
    //
    // Legal against the bare `E` (turn view) on the rule `S`/`Cmd+S` and `Z`/`Cmd+Z` already follow:
    // `just_pressed` refuses a bare binding while the modifier is down and a modified one while it
    // is not. The mnemonic is the word, not the neighbour.
    // Shift up: `Cmd+Shift+E` is the console's chord (`chords.rs`), and a Shift-indifferent row fired on it too.
    bs(
        Action::ShowErrors,
        KeyCode::KeyE,
        true,
        false,
        Context::Global,
        "E",
        "notifications this session",
    )
    .also_journal()
    .at(Home::Legend),
    // **The agent's read-out, and it is Global because a problem is.**
    //
    // It was `Context::Meshes`, copying that tab's detail pane. Every tab can now refuse, and a refusal
    // an agent cannot get out of the window is one that has to be retyped from a screenshot — bevy_ui
    // has no selectable text. So the verb follows the thing it is for: on any tab this copies what
    // that tab is showing, with the problem first. Leaving Tiles also gives that context back the row
    // it was over, which is what made `Esc` affordable below.
    //
    // Legal against the three bare `C` bindings (aim right, cell anchor, check all rigs) on the same
    // rule as `S`/`Cmd+S`: `just_pressed` refuses a bare binding while the modifier is down.
    b(
        Action::CopyInfo,
        KeyCode::KeyC,
        true,
        Context::Global,
        "C",
        "copy this tab's text",
    )
    .also_journal()
    .at(Home::Control(ControlId::Detail)),
    // **The devtools chord, `Cmd+Alt+I`** (a browser's own): the style inspector, the editor's devtools for its own
    // chrome. Alt makes it a third chord on `I`, beside the Meshes tab's bare `I` and the COMPOSE tab's, which never
    // fire with the modifier down. Its badge stands on the title with `Save`'s: the status band has no room for a second
    // chord beside `K`'s in a 1280 px window (`no_badge_cluster_draws_through_another` measured it covering the band's ink).
    b(
        Action::InspectStyle,
        KeyCode::KeyI,
        true,
        Context::Global,
        "I",
        "inspect the style under the pointer",
    )
    .with_alt()
    .at(Home::Control(ControlId::Title)),
    // **One key for "not that", now on every tab** — and the problem banner is its outermost layer.
    //
    // It was `Context::Map`, where it peeled back one layer per press: a piece in hand, then the armed
    // tool, then the armed piece. A problem now sits outside all three, because a message that sticks
    // until something clears it needs something to clear it, and on the other three tabs there was no
    // key that meant "I have read that" at all.
    //
    // **Global, not four bindings.** `Action` must resolve to exactly one row
    // (`every_action_has_exactly_one_binding`), so a per-tab dismiss would be three more actions
    // spelling one idea. The map keeps its peel by handling the banner first and returning — the
    // layering the census promises, with one more layer on top.
    b(
        Action::Cancel,
        KeyCode::Escape,
        false,
        Context::Global,
        "Esc",
        "back out",
    )
    .also_journal()
    .at(Home::Legend),
    // **Undo is the MAP's.** It was `Global`, and `keys` had lost its `in_map_mode` run condition, so
    // `Cmd+Z` on the Tiles tab silently despawned a flood fill — up to ~1,400 placements — while every
    // `MapRoot` panel was `Display::None` and nothing on screen changed. An undo you cannot see the
    // effect of is not an undo. Lattice edits go straight to `library.yaml` and have no undo of their
    // own, which is exactly why the key is reached for there.
    // **One row, two chords.** A shared `does` collapses them the way `W, A, S, D` collapses, so
    // adding redo costs no row — which matters, because the Map context has none to give.
    bs(
        Action::Undo,
        KeyCode::KeyZ,
        true,
        false,
        Context::Map,
        "Z",
        "undo / redo",
    )
    .at(Home::Control(ControlId::Detail)),
    bs(
        Action::Redo,
        KeyCode::KeyZ,
        true,
        true,
        Context::Map,
        "Z",
        "undo / redo",
    )
    .at(Home::Control(ControlId::Detail)),
    // **Z and C turn the brush; X puts it back.** They sit under the left hand already resting on
    // WASD, which the brackets never did — and `Z` is free as a bare key precisely because the
    // modifier check above keeps `Cmd+Z` (undo) and `Z` (aim) apart rather than letting the chord
    // shadow the letter.
    // One ROW, deliberately: a shared `does` collapses the pair the way `W, A, S, D` collapses, and
    // the Map context's key count is ratcheted (`no_context_gains_a_key`) with the removal mode's
    // `Esc` now in it. The label carries the direction so nothing is lost by sharing the line.
    // **`H` picks WHICH piece of a stack the piece-verbs mean.** A floor tile, a wall and its
    // header legally share a cell (different layers), and "the placement under the cursor" cannot
    // name one of three. Each press steps up the stack, the status names the target, and the
    // verbs above act on it until the cursor leaves the cell or Esc releases.
    b(
        Action::CycleTarget,
        KeyCode::KeyH,
        false,
        Context::Map,
        "H",
        "target the stack",
    )
    .at(Home::Control(ControlId::Under)),
    // **The arrows, on the tab that had none.** `Stance::Idle` because a piece already in hand is
    // being placed, not chosen — and the same two keys are then free to mean something else, which is
    // what the axis is for. Indifferent to Shift on purpose: `Shift` is the five-row stride here, the
    // same as every other list in the editor.
    bp(
        Action::PalettePrev,
        KeyCode::ArrowUp,
        false,
        Stance::Idle,
        Context::Map,
        "up",
        "walk the palette / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Palette)),
    bp(
        Action::PaletteNext,
        KeyCode::ArrowDown,
        false,
        Stance::Idle,
        Context::Map,
        "down",
        "walk the palette / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Palette)),
    // **The composition picker, and the arrows it takes.**
    //
    // `P` is free on the Map tab — it belongs to Meshes (`RotateMeshZ`) and Compose
    // (`CarouselNext`), and neither of those contexts ever overlaps Map. The two arrow rows walk the
    // picker on **Shift**+arrow (#299): they were the palette's own bare arrows re-bound at
    // [`Stance::Picking`], and the Map menu then showed Up and Down on two rows each. The palette
    // keeps the bare arrows, so no chord in this context means two things.
    //
    // **A keyboard route is not a convenience here — it is the route.** `bevy_picking` reads the
    // mouse from the `WindowEvent` stream (`bevy_picking-0.20.0/src/input.rs:153`), and the editor's
    // own brief says the work is to be done *"by the keyboard, as key strokes are faster"* — so a
    // picker that could only be reached with the pointer would be a picker the editor's own
    // doctrine rejects.
    bp(
        Action::PickComposition,
        KeyCode::KeyP,
        false,
        Stance::Idle,
        Context::Map,
        "P",
        "take the arrows to the compositions",
    )
    .at(Home::Control(ControlId::Detail)),
    bsp(
        Action::CompositionPrev,
        KeyCode::ArrowUp,
        false,
        true,
        Stance::Picking,
        Context::Map,
        "up",
        "walk the compositions",
    )
    .at(Home::Control(ControlId::Detail)),
    bsp(
        Action::CompositionNext,
        KeyCode::ArrowDown,
        false,
        true,
        Stance::Picking,
        Context::Map,
        "down",
        "walk the compositions",
    )
    .at(Home::Control(ControlId::Detail)),
    // **A separate cluster from the aim keys, on purpose.** `Z`/`C` turn the BRUSH and must keep
    // doing only that: binding them to the selection is what made rotation feel broken before,
    // because placing selects, so the next press turned the piece just put down while the ghost —
    // the only thing on screen showing a facing — sat still. These turn what is under the cursor,
    // which is the other half nobody had.
    //
    // **One row, four chords, reading left to right on the keyboard**: `R T` yaw the piece the way
    // they always did, `Y U` tip it over — a quarter turn about X and about Z per press
    // (`Placed::tip`). Sharing a `does` collapses them the way `W, A, S, D` collapses, which is what
    // buys the lift row below inside the Map context's key budget.
    b(
        Action::TurnPieceLeft,
        KeyCode::KeyR,
        false,
        Context::Map,
        "R",
        "turn L / turn R / tip x / tip z / straight",
    )
    .at(Home::Control(ControlId::Yaw)),
    b(
        Action::TurnPieceRight,
        KeyCode::KeyT,
        false,
        Context::Map,
        "T",
        "turn L / turn R / tip x / tip z / straight",
    )
    .at(Home::Control(ControlId::Yaw)),
    b(
        Action::TipX,
        KeyCode::KeyY,
        false,
        Context::Map,
        "Y",
        "turn L / turn R / tip x / tip z / straight",
    )
    .at(Home::Control(ControlId::Yaw)),
    b(
        Action::TipZ,
        KeyCode::KeyU,
        false,
        Context::Map,
        "U",
        "turn L / turn R / tip x / tip z / straight",
    )
    .at(Home::Control(ControlId::Yaw)),
    b(
        Action::Straighten,
        KeyCode::KeyV,
        false,
        Context::Map,
        "V",
        "turn L / turn R / tip x / tip z / straight",
    )
    .at(Home::Control(ControlId::Yaw)),
    // **The brackets lift.** Free in this context (the Tiles tab's layer pair is never live with
    // the Map), and vertically suggestive in a way no letter is. One subgrid unit per press, held
    // repeat for a long ride up; the authored offset is `Placed::lift`, the one amendment to
    // "height is never the author's".
    // **`J` steps the rung — the same job it does on the Tiles tab.** The only free letter under the
    // right hand, beside `H`, which is the other key about how you are reading the map.
    //
    // It used to step a *drawn* grid through `[0.5, 1, 2, 4]` m while the lattice a piece landed on
    // was a held modifier — one key, two tabs, two meanings, and the Map's meaning was the one that
    // decided nothing. Two of its four steps were lines no piece could ever sit on. FVS-R-19.
    //
    // The description names metres rather than rung names because the pitch is what an author is
    // deciding between, and it depends on the project's `snap_divisor` — so the row says the shape
    // and the status line, written by `cycle_grid`, says the number.
    b(
        Action::CycleGrid,
        KeyCode::KeyJ,
        false,
        Context::Map,
        "J",
        "grid rung: tile / fine / finer",
    )
    .at(Home::Legend),
    b(
        Action::LiftDown,
        KeyCode::BracketLeft,
        false,
        Context::Map,
        "[",
        "lift / lower this",
    )
    .at(Home::Control(ControlId::Under)),
    b(
        Action::LiftUp,
        KeyCode::BracketRight,
        false,
        Context::Map,
        "]",
        "lift / lower this",
    )
    .at(Home::Control(ControlId::Under)),
    // **The delete key arms a tool; it does not delete.** Removing on the keypress meant the only
    // preview of what was about to go was the author's memory of where the cursor was.
    b(
        Action::Remove,
        KeyCode::KeyX,
        false,
        Context::Map,
        "X",
        "removal mode",
    )
    .at(Home::Control(ControlId::Under)),
    // **Home frames the view.** The locked placement when there is one, otherwise the whole map —
    // the same framing `blueprint_frame_view` uses. It is camera state, not a document change: it has
    // no operation, so it is one of the unmigrated actions (E-025), and it writes no undo entry.
    b(
        Action::FrameView,
        KeyCode::Home,
        false,
        Context::Map,
        "Home",
        "frame the view",
    )
    .at(Home::Control(ControlId::Under)),
    // **Look, and it costs the Map context one key rather than a new one to learn**: `Cmd+Shift+L`
    // is bound in no context (`L` bare is the rule seed here and the labeler on Meshes; the modified
    // and shifted form was free), and the verb is the same one the chip's button and the AGENT
    // block's Look perform — all three call `Following::look_now`, so a click, a button and a chord
    // cannot wait on different things (AF-04, #360).
    //
    // `Context::Map` because the camera it moves is the Map door's: an off-map change is opened by
    // `reveal`, not framed. The issue's Decisions ask for a command a person can bind, and every
    // command is a row in the keymap screen, so a person who wants this on another chord rebinds it.
    bs(
        Action::LookAtAgentChange,
        KeyCode::KeyL,
        true,
        true,
        Context::Map,
        "L",
        "look at the agent's change",
    )
    // **Its home is the pane that reports the change**, not the legend: `Detail` is the Map's status
    // block, which is where the receipt naming what the Night Shift did is drawn — the same pane every
    // tab's readout verb lives on (`Cmd+C`, each tab's undo pair). The legend already carries the
    // Map's eight, and `no_home_carries_more_than_it_can_show` is right that a ninth chord piled on
    // that anchor is one nobody reads.
    .at(Home::Control(ControlId::Detail)),
    // **`B` is the last free key under the left hand.** The cluster an author's hand already rests on
    // is `Q W E R T / A S D F G / Z X C V B`, and every other letter in it is spoken for — pan, turn
    // view, aim, aim-reset, turn-piece, fill, remove. `B` is bound in the Tiles tab too (`ScanMesh`),
    // which is legal and is exactly the case `Context` exists to model: the two tabs are never live
    // together.
    //
    // **The Map context's key count is ratcheted (`no_context_gains_a_key`).** There is little headroom; the next verb
    // here has to share a `does` with a neighbour or take something else's key — which is exactly
    // what the clone tool does: the Cmd+Z shape, one key, the shifted form for the sibling verb.
    bs(
        Action::MoveMode,
        KeyCode::KeyB,
        false,
        false,
        Context::Map,
        "B",
        "move / Shift: clone / Shift+Cmd: run / M: keep as a composition",
    )
    .at(Home::Legend),
    bs(
        Action::CloneMode,
        KeyCode::KeyB,
        false,
        true,
        Context::Map,
        "B",
        "move / Shift: clone / Shift+Cmd: run / M: keep as a composition",
    )
    .at(Home::Legend),
    // **The fourth verb on the family, and the one the other three could not be.**
    //
    // `Shift+Cmd+B` arms the run tool: drag a line and the armed piece repeats along it, at its own
    // pitch. It shares the family's `does`, so `rows()` still collapses the four into one line —
    // the Map context's key budget is tight and this costs **no row**.
    //
    // **The modifiers, not another letter.** `B` is the last free key under the left hand (the
    // row above says why), the cluster is full, and the run needs the *command* modifier anyway
    // because the plain `B` is a gesture the author reaches for while moving things around — the
    // run is a deliberate act, and `Cmd` is the modifier the editor already uses for the
    // deliberate ones (`Cmd+S` saves, `Cmd+Z` undoes, `Cmd+Delete` edits a piece).
    //
    // **`Shift+Cmd+B`, since 2026-11-08, and not `Cmd+B`** (feedback-1794146831022): `Cmd+B` is the
    // platform's, and VS Code's, toggle for the left side bar, which the owner asked this editor's
    // left panel to answer to (`shell_view`). `Shift+Cmd` is how `Redo` already spells the shifted
    // form of a Cmd chord.
    bs(
        Action::RunMode,
        KeyCode::KeyB,
        true,
        true,
        Context::Map,
        "B",
        "move / Shift: clone / Shift+Cmd: run / M: keep as a composition",
    )
    .at(Home::Legend),
    // **A third verb on a state that already exists.** `Shift+B` drags a box and leaves a set in
    // hand; this keeps that set as a reusable group instead of stamping it. Declared adjacent to the
    // pair above and sharing their `does`, so `rows()` collapses all three into one line — the Map
    // context's key count is ratcheted by `no_context_gains_a_key`. `M` for module; it is one of four
    // letters this context has left.
    b(
        Action::GroupFromSet,
        KeyCode::KeyM,
        false,
        Context::Map,
        "M",
        "move / Shift: clone / Shift+Cmd: run / M: keep as a composition",
    )
    .at(Home::Legend),
    bs(
        Action::RenameMap,
        KeyCode::KeyN,
        false,
        false,
        Context::Map,
        "N",
        "rename map",
    )
    .at(Home::Control(ControlId::Title)),
    b(
        Action::SetRule,
        KeyCode::KeyL,
        false,
        Context::Map,
        "L",
        "set the rule seed",
    )
    .at(Home::Control(ControlId::Title)),
    b(
        Action::OwnToggle,
        KeyCode::KeyO,
        false,
        Context::Map,
        "O",
        "pin / unpin",
    )
    .at(Home::Control(ControlId::Under)),
    // **Four ways to cover a region, on one row, each named by its own chord.**
    //
    // `F` was a row of its own reading "flood fill" and the three `G`s shared a row reading
    // *"continue the layout: from the map, the kit's tokens, or its compositions"* — three chords,
    // three sources, and **no way to tell which chord took which source**. That is the collapse rule
    // being used to buy row count with vagueness rather than to state one idea, and it is exactly
    // what a row-count ceiling would have measured instead of key count.
    //
    // These four *are* one idea at the altitude that matters — take a region, fill it — and they
    // differ only in where the content comes from: the armed brush, or a grammar learned from the
    // map, declared by the kit's tokens, or composed from its tiles. Stated in chord order so a
    // reader can pair them off, which the old row could not support at any length.
    //
    // They must stay adjacent and keep the same string: `rows()` collapses by `does`, and splitting
    // them buys rows the Map context has not got.
    // **All four are `Stance::Idle`**, so the row leaves the list while a proposal is waiting — see
    // [`Stance::Proposed`]. That is not decoration: it is what stops a second generate landing on top
    // of an answer nobody has looked at, and it is what buys the door's row inside the Map key budget.
    bp(
        Action::Fill,
        KeyCode::KeyF,
        false,
        Stance::Idle,
        Context::Map,
        "F",
        "fill: brush / learned / declared / composed",
    )
    .at(Home::Legend),
    bsp(
        Action::Generate,
        KeyCode::KeyG,
        false,
        false,
        Stance::Idle,
        Context::Map,
        "G",
        "fill: brush / learned / declared / composed",
    )
    .at(Home::Legend),
    bsp(
        Action::GenerateDeclared,
        KeyCode::KeyG,
        false,
        true,
        Stance::Idle,
        Context::Map,
        "G",
        "fill: brush / learned / declared / composed",
    )
    .at(Home::Legend),
    bsp(
        Action::GenerateComposed,
        KeyCode::KeyG,
        true,
        false,
        Stance::Idle,
        Context::Map,
        "G",
        "fill: brush / learned / declared / composed",
    )
    .at(Home::Legend),
    // **The commit door.** `Enter` is free on this tab and taken on every other one, which is the
    // case `Context` exists for. `Esc` is the Global cancel and discards it — stated in the row,
    // because a door with only one visible half reads as a trap.
    bp(
        Action::AcceptProposal,
        KeyCode::Enter,
        false,
        Stance::Proposed,
        Context::Map,
        "Enter",
        "keep this layout / Esc throws it away",
    )
    .at(Home::Legend),
    // **The Map door's own `Enter` — arm the composition the picker is on.**
    //
    // The COMPOSE tab's arm is `Action::ComposeArm` on `Enter` in `Context::Compose`. This is the
    // **same verb on the Map door**, and it is a *different action* because the census allows one
    // binding per action and the two contexts never overlap. Two actions, one meaning, one
    // operation: both dispatch `composition_arm`, so there is one answer to "what is armed".
    //
    // **`Enter` is free here**, and it is free *because of the stance*: `AcceptProposal` holds `Enter`
    // at `Stance::Proposed` and the picker holds it at `Stance::Picking`, and those two stances
    // never hold together. The collision test is what says so.
    bp(
        Action::ArmComposition,
        KeyCode::Enter,
        false,
        Stance::Picking,
        Context::Map,
        "Enter",
        "arm this composition for the map",
    )
    .at(Home::Control(ControlId::Detail)),
    // **The camera is Global — pan included.** This briefly moved to `Context::Map` to free
    // `W, A, S, D` for the Tiles lattice cursor, on the argument that panning off a staged tile has
    // no way back. That argument was wrong in practice: an author on any tab reaches for these keys
    // to move the view, and a tab where they silently do something else is a tab where the camera
    // feels broken. The lattice cursor moved instead — see its row.
    //
    // Declared W, A, S, D rather than W, S, A, D: the displayed row is these chords in order, and
    // "W, A, S, D" is how the shape is named everywhere. The census's order IS the reading order.
    b(
        Action::PanForward,
        KeyCode::KeyW,
        false,
        Context::Global,
        "W",
        "pan",
    )
    .at(Home::Legend),
    b(
        Action::PanLeft,
        KeyCode::KeyA,
        false,
        Context::Global,
        "A",
        "pan",
    )
    .at(Home::Legend),
    b(
        Action::PanBack,
        KeyCode::KeyS,
        false,
        Context::Global,
        "S",
        "pan",
    )
    .at(Home::Legend),
    b(
        Action::PanRight,
        KeyCode::KeyD,
        false,
        Context::Global,
        "D",
        "pan",
    )
    .at(Home::Legend),
    b(
        Action::TurnViewLeft,
        KeyCode::KeyQ,
        false,
        Context::Global,
        "Q",
        "turn view",
    )
    .at(Home::Legend),
    b(
        Action::TurnViewRight,
        KeyCode::KeyE,
        false,
        Context::Global,
        "E",
        "turn view",
    )
    .at(Home::Legend),
    // **One row for the whole arrow cluster** — up/down walk, left/right switch which list, and
    // holding Shift jumps five at a time. Four bindings sharing one `does` collapse the way
    // `W, A, S, D` collapses, which is what bought the copy row below inside the key budget.
    b(
        Action::PrevCandidate,
        KeyCode::ArrowUp,
        false,
        Context::Meshes,
        "up",
        "walk the lists / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::NextCandidate,
        KeyCode::ArrowDown,
        false,
        Context::Meshes,
        "down",
        "walk the lists / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::FocusCandidates,
        KeyCode::ArrowLeft,
        false,
        Context::Meshes,
        "left",
        "walk the lists / Shift: x5",
    )
    // **Alive while a filter box holds the keys**, like its up/down siblings. All four collapse to
    // ONE badge row promising "up/down walk, left/right switch which list", and only two of them
    // survived `Holder::Filter` — so half the row a reader was looking at was inert with nothing
    // saying so (the 2026-09-03 review's M13). Filtering a list and then switching to the other one
    // is the ordinary motion this tab is for.
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::FocusLibrary,
        KeyCode::ArrowRight,
        false,
        Context::Meshes,
        "right",
        "walk the lists / Shift: x5",
    )
    // **Alive while a filter box holds the keys**, like its up/down siblings. All four collapse to
    // ONE badge row promising "up/down walk, left/right switch which list", and only two of them
    // survived `Holder::Filter` — so half the row a reader was looking at was inert with nothing
    // saying so (the 2026-09-03 review's M13). Filtering a list and then switching to the other one
    // is the ordinary motion this tab is for.
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::TypeId,
        KeyCode::KeyI,
        false,
        Context::Meshes,
        "I",
        "type an id",
    )
    .at(Home::Control(ControlId::IdField)),
    // **"mount", not "layer".** It cycles `Descriptor::mount` — what the piece stands on — and the
    // subgrid below has its own `layer y` picker for the lattice slice. One panel said "layer" twice
    // and meant two different things.
    b(
        Action::CycleMount,
        KeyCode::KeyM,
        false,
        Context::Meshes,
        "M",
        "mount",
    )
    .at(Home::Control(ControlId::Mount)),
    // **One verb, two states of a tile.** It read "add to library", which named half of what it
    // does and made the other half look like a refusal: Enter on a piece already in the library
    // answered "already in the library", to an author who had just edited it.
    // **`Stance::Idle`, so `Enter` can be the derivation's door while one is staged.** Adding a tile
    // and answering a proposal about the tile you are looking at are two answers to one key, and the
    // proposal is the one that has to be resolved first — it describes the very lattice an Accept
    // would write.
    bp(
        Action::Accept,
        KeyCode::Enter,
        false,
        Stance::Idle,
        Context::Meshes,
        "Enter",
        "add / update this tile",
    )
    .at(Home::Control(ControlId::Pieces)),
    // **Space opens and closes a heading, and does nothing anywhere else.**
    //
    // Asked for at the keyboard, 2026-08-18: Space on a collapsed pack did nothing, because it is
    // bound in Tiles (take the piece) and Anim (play) but was never bound here. `Enter` already
    // toggled a heading — the row the cursor is on decides what committing means — so this is a
    // second key for that one meaning, not a second meaning.
    //
    // It is worth a row because a folded list is walked with the arrows and opened with the thumb,
    // and reaching for `Enter` mid-scroll is the reach for the mouse that `commit_candidate`'s own
    // note is about. Deliberately inert off a heading: Space must never commit a tile, which is why
    // this is its own action rather than a second key on `Accept`.
    // **Every stance but `Holding`**, since 2026-09-04. It was `Stance::Idle`, so it died at
    // `Stance::Proposed` while the mouse kept folding — a staged derivation stopped `Space` on a
    // heading it had nothing to do with (the audit's M12). Off a held piece it stays: a piece in
    // hand is the one state where the list under the cursor is not what the author is acting on.
    b(
        Action::FoldPack,
        KeyCode::Space,
        false,
        Context::Meshes,
        "Space",
        "open / close the pack",
    )
    .unless(Stance::Holding)
    .at(Home::Control(ControlId::Pieces)),
    bp(
        Action::AcceptEdges,
        KeyCode::Enter,
        false,
        Stance::Proposed,
        Context::Meshes,
        "Enter",
        "keep the derived edges / Esc throws them away",
    )
    .at(Home::Control(ControlId::Detail)),
    // **One row, one idea: what this list offers.** `R` looks at the folders again; `Shift+R` says
    // a folder is not what this kit is built from. The shifted form for the wider act, the same
    // shape `L`/`Shift+L` uses one row down — and sharing the row is what keeps the Meshes tab
    // inside its key budget, which `no_context_gains_a_key` polices.
    bs(
        Action::Rescan,
        KeyCode::KeyR,
        false,
        false,
        Context::Meshes,
        "R",
        "rescan / exclude",
    )
    .at(Home::Control(ControlId::Pieces)),
    bs(
        Action::ExcludePack,
        KeyCode::KeyR,
        false,
        true,
        Context::Meshes,
        // **The BARE key**, like every other row. [`chord_text`] prepends `Shift+` when
        // `needs_shift` is `Some(true)`, so writing it here too rendered `Shift+Shift+R` — invisible
        // for as long as the key list was a table nobody could read, and glaring the moment the
        // chord went on the control it belongs to.
        "R",
        "rescan / exclude",
    )
    .at(Home::Control(ControlId::Pieces)),
    // One verb since 2026-08-20: bare Delete does the whole trip — out of the library, rescanned,
    // stripped, the cursor left on the reborn row. Its shifted sibling `DemoteTile` retired into it
    // (the candidate list IS "meshes on disk not in the library", so taking an entry out always
    // sends its mesh back), and the shifted chord is deliberately refused rather than aliased.
    bs(
        Action::RemoveTile,
        REMOVE_KEY,
        false,
        false,
        Context::Meshes,
        REMOVE_NAME,
        "send back to NOT IMPORTED",
    )
    .at(Home::Control(ControlId::Pieces)),
    // **This tab's own history**, on the same chords and for the reason `keys.rs`'s undo comment
    // records: an undo you cannot see the effect of is not an undo, so the map's stack is not reachable
    // from here and this one is not reachable from there. Neither is cleared by changing tabs.
    bs(
        Action::UndoTile,
        KeyCode::KeyZ,
        true,
        false,
        Context::Meshes,
        "Z",
        "undo / redo",
    )
    .at(Home::Control(ControlId::Detail)),
    bs(
        Action::RedoTile,
        KeyCode::KeyZ,
        true,
        true,
        Context::Meshes,
        "Z",
        "undo / redo",
    )
    .at(Home::Control(ControlId::Detail)),
    // **The lattice, by keyboard.** Two rows, which is what the key budget leaves once the
    // seven above and the labels row are counted — the cursor and the layer share one row (they are
    // one idea: where in the lattice), each reading its chords in order, the `W, A, S, D  pan` shape.
    //
    // **`T F G H` is an inverted T, one column left of the usual one.** The cursor cannot have
    // `W A S D` (the camera's, on every tab), nor the arrows (they walk the two lists), nor `H J K L`
    // (`K` is the shortcuts overlay). This is the nearest remaining cluster with the right *shape* —
    // T above, F left, G below, H right — and shape is what the hand remembers.
    // **`bs`, both of them.** A bare binding is indifferent to Shift and would swallow the shifted
    // chord — the collision the census exists to catch, and the precedent `Rescan`/`ExcludePack`
    // set on this same tab.
    bs(
        Action::CellForward,
        KeyCode::KeyT,
        false,
        false,
        Context::Meshes,
        "T",
        "cell forward",
    )
    .at(Home::Control(ControlId::CellGrid)),
    b(
        Action::CellLeft,
        KeyCode::KeyF,
        false,
        Context::Meshes,
        "F",
        "cell left",
    )
    .at(Home::Control(ControlId::CellGrid)),
    b(
        Action::CellBack,
        KeyCode::KeyG,
        false,
        Context::Meshes,
        "G",
        "cell back",
    )
    .at(Home::Control(ControlId::CellGrid)),
    b(
        Action::CellRight,
        KeyCode::KeyH,
        false,
        Context::Meshes,
        "H",
        "cell right",
    )
    .at(Home::Control(ControlId::CellGrid)),
    // **`Shift+T` adds a vocabulary token** — the keyboard half of the tag block's `+` chip.
    //
    // `Shift+N` was the first choice and is deliberately not: bare `N` is `RotateMeshX` with
    // `needs_shift: None`, so `Shift+N` is the documented escape hatch that forces a turn past
    // authored cells (`rotate_mesh`'s `force`). A `Some(true)` binding on `N` would collide with it
    // — the collision test only treats two `Some` as exclusive — and deleting the escape hatch to
    // free the chord is the wrong trade. `Shift+T` is free, and the shifted form of the cell cursor
    // is the same shape `Shift+R` (rescan/exclude) and `Shift+L` (suggest/all) already use: one key,
    // the shifted form for the wider act. Costs no row — it shares `CellForward`'s.
    bs(
        Action::NewToken,
        KeyCode::KeyT,
        false,
        true,
        Context::Meshes,
        "T",
        "add a vocabulary token",
    )
    .at(Home::Control(ControlId::Tags)),
    b(
        Action::LayerDown,
        KeyCode::BracketLeft,
        false,
        Context::Meshes,
        "[",
        "previous layer",
    )
    .at(Home::Control(ControlId::CellGrid)),
    b(
        Action::LayerUp,
        KeyCode::BracketRight,
        false,
        Context::Meshes,
        "]",
        "next layer",
    )
    .at(Home::Control(ControlId::CellGrid)),
    b(
        Action::CellSolid,
        KeyCode::KeyZ,
        false,
        Context::Meshes,
        "Z",
        "solid this cell",
    )
    .at(Home::Control(ControlId::Mesh)),
    b(
        Action::CellEdge,
        KeyCode::KeyX,
        false,
        Context::Meshes,
        "X",
        "edge this cell",
    )
    .at(Home::Control(ControlId::Mesh)),
    b(
        Action::CellClear,
        KeyCode::KeyV,
        false,
        Context::Meshes,
        "V",
        "clear this cell",
    )
    .at(Home::Control(ControlId::Mesh)),
    // ── BUILD: assembling a tile ─────────────────────────────────────────────────────────────
    //
    // The cursor keeps `T F G H` and `[ ]` — the same inverted T walking the same kind of lattice one
    // tab over, so the hand does not relearn a shape it already has. It is legal because two tabs
    // are never live together, which is the case `Context` exists to model.
    //
    // **There is no door key.** It was `C`, flipping a mode on the mesh tab; the tab strip is the
    // door now, and a strip is a mode nobody can forget — Raskin's condition, met by construction
    // rather than by an indicator (FVS-R-21).
    // **The arrows, and they do two jobs — which is now stated here rather than inside a handler.**
    //
    // `T F G H` held these before and the author's verdict on them was "gross". The replacement put
    // both jobs on one key and let `Build::placing` pick between them, because the census had no way
    // to say "these two can never both fire". It has one now — [`Stance`] — so the split is written
    // down: with nothing in hand the arrows walk the library, with a piece in hand they move *it*.
    // `Space` is the door, the ghost shows which side you are on, and the key list now shows it too.
    //
    // **What that bought, concretely.** One row saying `"list / nudge the mesh / Shift: flush it"` —
    // eight bindings, three ideas, and no way for a reader to tell which was live — becomes three
    // rows of which at most two are ever shown at once. Each is true when it is on screen.
    //
    // **The list walk is `bp`, not `bsp`.** It is *indifferent* to Shift on purpose: `Shift`+arrow is
    // the five-row stride the Meshes tab already uses, and the same shared system serves both tabs.
    // The tile-moving pair is `bsp` because bare and shifted are genuinely different verbs there.
    // **The pages, and they cost no new keys.** `left`/`right` were the tab's one unbound pair at
    // `Idle`, reserved by the contract against there being a second list — and the Tiles page and
    // the Meshes page are that second list, split the way the shelf strip was.
    //
    // The Tiles page owns `TilePrev`/`TileNext` (walk the authored tiles), `TileOpen` (open the
    // tile under the cursor) and `PageEnter` (drill to the Meshes page, where the library and the
    // un-imported candidates are picked from). The Meshes page owns `PageLeave` (ascend back).
    // `Esc` backs out of either, the tab's global "not that".
    //
    // **`Enter` means one thing per page, and the stance axis says which.** `TileOpen` is bound at
    // `Stance::Browsing`; `BuildDrop`/`BuildSlot` at `Stance::Idle` — so on the Tiles page Enter
    // opens the tile, and on the Meshes page it drops the picked mesh. One key, two pages, no
    // collision, which is the reason the stance axis exists at all.
    bp(
        Action::TilePrev,
        KeyCode::ArrowUp,
        false,
        Stance::Browsing,
        Context::Tiles,
        "up",
        "walk the tiles / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    bp(
        Action::TileNext,
        KeyCode::ArrowDown,
        false,
        Stance::Browsing,
        Context::Tiles,
        "down",
        "walk the tiles / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    // **`right` descends** into the Meshes page, where a tile's members are picked — the drill the
    // author asked for. `left` ascends on the other side (`PageLeave`); `Esc` backs out of either.
    bp(
        Action::PageEnter,
        KeyCode::ArrowRight,
        false,
        Stance::Browsing,
        Context::Tiles,
        "right",
        "to the meshes / left goes back",
    )
    .at(Home::Control(ControlId::Pieces)),
    // **`left` ascends, because a column browser is symmetric.** From the Meshes page, `left`
    // returns to the Tiles page, which is what the strip promised. `Esc` still backs out of
    // everything. Costs no row: it shares `PageEnter`'s.
    bp(
        Action::PageLeave,
        KeyCode::ArrowLeft,
        false,
        Stance::Idle,
        Context::Tiles,
        "left",
        "back to the tiles",
    )
    .at(Home::Control(ControlId::Pieces)),
    bp(
        Action::TileOpen,
        KeyCode::Enter,
        false,
        Stance::Browsing,
        Context::Tiles,
        "Enter",
        "open this tile",
    )
    .at(Home::Control(ControlId::Pieces)),
    // **`F` finds.** The filter box had one writer — a mouse click — on the tab that argues
    // keystrokes are faster, so narrowing a 45-piece library meant leaving the keyboard. `F` is free
    // in this context (`Fill` is the Map's and the lattice cursor's `F` is the Meshes tab's, and the
    // two are never live together, which is the case `Context` exists to model). Asked for at the
    // keyboard, 2026-08-15. `Enter` and `Esc` both leave the box, which `filter::keys` already owned.
    //
    // **Not on the Tiles page** (`Stance::Browsing`): the box narrows `library_rows` and the
    // candidate packs, and that page draws neither — so `F` narrowed a list nobody could see and
    // swallowed the keyboard when typed into (N16). `tiles::hide_filter_on_the_tiles_page` hides
    // the box itself for the same reason.
    // **`Cmd+F` finds, on every tab.**
    //
    // It was `F` on the Tiles tab only, which left the Map tab's PLACE palette and the Rigs
    // tab's rig list with a filter box **no keyboard could reach** — and a box the author cannot
    // reach by keyboard is a box they will miss, and a click that misses it falls through to the
    // map and *edits the level*. Measured on Sanctuary's project: reaching one row in a
    // 211-descriptor palette took **~90 keystrokes** of `Shift+Down`, and the walk wraps — the
    // fence is in `KIT · FENCE` and the `town` kit's groups come after it, so an over-long walk
    // lands in the wrong kit.
    //
    // **`Cmd+F` and not `F`.** `F` is the Map's *fill* and the Tiles tab's *cell cursor*, and both
    // are spoken for. `Cmd+F` is the platform's own "find" chord, it is free on every tab, and it
    // is free on every tab because it is the same idea everywhere: **narrow the list you are
    // looking at.** The tab decides *which* box, and the chord is the same — one key, one idea,
    // three lists.
    //
    // **Global, because the box is on every tab.** A per-tab row would have cost three keys and
    // taught three chords for one idea.
    // Shift up: `Cmd+Shift+F` is the frame profile's chord, and a Shift-indifferent row put a filter box in charge of
    // the keyboard every time the profile was toggled, refusing every workspace switch after it (#678).
    bs(
        Action::FocusFilter,
        KeyCode::KeyF,
        true,
        false,
        Context::Global,
        "F",
        "filter the list",
    )
    .at(Home::Control(ControlId::Filter)),
    bp(
        Action::TileListPrev,
        KeyCode::ArrowUp,
        false,
        Stance::Idle,
        Context::Tiles,
        "up",
        "walk the library / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    bp(
        Action::TileListNext,
        KeyCode::ArrowDown,
        false,
        Stance::Idle,
        Context::Tiles,
        "down",
        "walk the library / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Pieces)),
    bsp(
        Action::BuildForward,
        KeyCode::ArrowUp,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        "up",
        "move the piece",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::BuildBack,
        KeyCode::ArrowDown,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        "down",
        "move the piece",
    )
    .at(Home::Control(ControlId::Members)),
    // **Left/right walk the members, and that is a trade made deliberately.** They used to nudge on
    // the X axis; the cost of taking them is that sideways is reached by turning the view (`Q`/`E`
    // step quarter detents and `step_in_view` maps the arrows through the yaw) or by `Shift`+arrow
    // to the edge. The gain is that the focus can be moved at all — see [`Action::MemberPrev`].
    // **All four arrows move the piece**, mapped through the camera yaw by `step_in_view` -- so on
    // this isometric view `up` is north-east and `left` is north-west, which is what the screen
    // shows. Two of them used to walk the member list instead, which meant the arrows offered half
    // the directions and the missing half did something unrelated.
    bsp(
        Action::BuildLeft,
        KeyCode::ArrowLeft,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        "left",
        "move the piece",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::BuildRight,
        KeyCode::ArrowRight,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        "right",
        "move the piece",
    )
    .at(Home::Control(ControlId::Members)),
    // The member walk moved here to free them. A prev/next pair, no modifier, under the fingers.
    bsp(
        Action::MemberPrev,
        KeyCode::Comma,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        ",",
        "step to the previous / next member",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::MemberNext,
        KeyCode::Period,
        false,
        false,
        Stance::Holding,
        Context::Tiles,
        ".",
        "step to the previous / next member",
    )
    .at(Home::Control(ControlId::Members)),
    // **Flush is its own verb, not a finer rung.** The author's word for it was *"left aligned"*,
    // and it is what a wall needs: a 0.1 m panel sits flush at -0.45 in a 1 m tile, and no rung of
    // any divisor lands on -0.45 — the position is a function of the piece's own width.
    bsp(
        Action::AlignForward,
        KeyCode::ArrowUp,
        false,
        true,
        Stance::Holding,
        Context::Tiles,
        "up",
        "flush it to that side",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::AlignBack,
        KeyCode::ArrowDown,
        false,
        true,
        Stance::Holding,
        Context::Tiles,
        "down",
        "flush it to that side",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::AlignLeft,
        KeyCode::ArrowLeft,
        false,
        true,
        Stance::Holding,
        Context::Tiles,
        "left",
        "flush it to that side",
    )
    .at(Home::Control(ControlId::Members)),
    bsp(
        Action::AlignRight,
        KeyCode::ArrowRight,
        false,
        true,
        Stance::Holding,
        Context::Tiles,
        "right",
        "flush it to that side",
    )
    .at(Home::Control(ControlId::Members)),
    // **The tile's own verbs decline the Tiles page**, every one of them, with [`Draft::unless`].
    //
    // They were `Stances::Any`, which on this tab means *"including while the right panel is
    // showing the tile list instead of the tile"* — so `Shift+Del` emptied a tile that was not on
    // screen, `R` turned a member nobody could see, and `Space` answered *"placing — arrows move
    // the tile"* while the arrows went on walking the tile list (the 2026-09-03 review's T4).
    //
    // `AnyBut` rather than `Only`: `Space` is the door between `Idle` and `Holding` and has to fire
    // on both sides of it, and `[`/`]`/`J`/`R`/`Del` all act on the focused member whether or not a
    // piece is in hand. What they have in common is not a stance — it is that the thing they act on
    // has to be the thing on screen.
    b(
        Action::BuildArm,
        KeyCode::Space,
        false,
        Context::Tiles,
        "Space",
        "take the piece / Esc puts it back",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::BuildDown,
        KeyCode::BracketLeft,
        false,
        Context::Tiles,
        "[",
        "layer",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Grid)),
    b(
        Action::BuildUp,
        KeyCode::BracketRight,
        false,
        Context::Tiles,
        "]",
        "layer",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Grid)),
    // **`J` cycles the rung, latched.** The same key the Map cycles its drawn grid with, and the same
    // argument: Bier's snap-dragging latches every one of its modal commands, and StickyLines'
    // designers avoid held modifiers because menus and modifiers *"make them lose focus"*. Safe to
    // latch because the drawn grid shows which rung is live.
    b(
        Action::BuildRung,
        KeyCode::KeyJ,
        false,
        Context::Tiles,
        "J",
        "grid deeper by thirds, wrapping",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Grid)),
    // **Both stated with `bs`.** A bare `b` is *indifferent* to Shift by design, so it would swallow
    // the shifted chord rather than sit beside it — the same pair `RemoveTile`/`DemoteTile` makes.
    // A hole rather than a piece is the rarer of the two, so it takes the modifier.
    // **`bsp`, both of them.** `Enter` on the Meshes page drops the picked piece into the open
    // tile — and `Enter` on the Tiles page opens the tile under the cursor (`TileOpen`). The two
    // are one key with two jobs, so the stance axis says which: dropping is what `Idle` does, and
    // a tile list walk is `Browsing`. The old rows were stance-less, which the census could not
    // tell from the table.
    bsp(
        Action::BuildDrop,
        KeyCode::Enter,
        false,
        false,
        Stance::Idle,
        Context::Tiles,
        "Enter",
        "drop the piece / Shift: a slot",
    )
    .at(Home::Control(ControlId::Pieces)),
    bsp(
        Action::BuildSlot,
        KeyCode::Enter,
        false,
        true,
        Stance::Idle,
        Context::Tiles,
        "Enter",
        "drop the piece / Shift: a slot",
    )
    .at(Home::Control(ControlId::Pieces)),
    b(
        Action::BuildTurn,
        KeyCode::KeyR,
        false,
        Context::Tiles,
        "R",
        "turn / remove this / Shift: empty the tile",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Tile)),
    // **`bs`, both of them.** A bare binding is indifferent to Shift and would swallow the shifted
    // chord — the collision the census exists to catch, and the precedent `RemoveTile`/`DemoteTile`
    // set on the Meshes tab.
    bs(
        Action::BuildDropMember,
        REMOVE_KEY,
        false,
        false,
        Context::Tiles,
        REMOVE_NAME,
        "turn / remove this / Shift: empty the tile",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Tile)),
    bs(
        Action::ClearTile,
        REMOVE_KEY,
        false,
        true,
        Context::Tiles,
        REMOVE_NAME,
        "turn / remove this / Shift: empty the tile",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Tile)),
    // **No save key here, on purpose.** `Cmd+S` is Global and already means *save what is open*; a
    // second one in this context would collide with it, and the collision is the census pointing out
    // that they are the same verb. The handler asks which mode is live.
    b(
        Action::BuildNew,
        KeyCode::KeyN,
        false,
        Context::Tiles,
        "N",
        "name a new tile",
    )
    .at(Home::Control(ControlId::Tile)),
    // **The other direction of the same door.** `N` names a tile into existence and this puts one
    // down; between them, "no tile open" is a state an author chooses rather than one they fall
    // into. It is a **new key to learn** and it is charged knowingly — see [`Action::CloseTile`] for
    // the state it exists to make escapable, and `no_context_gains_a_key` for the pin it moves.
    //
    // Live on the Tiles page as well (`Stances::Any`), unlike the tile-editing verbs above: closing
    // is a fact about the *tab*, not an edit to a tile nobody can see, and the page is exactly where
    // an author who has finished with a tile is standing.
    b(
        Action::CloseTile,
        KeyCode::KeyC,
        false,
        Context::Tiles,
        "C",
        "close the tile",
    )
    .at(Home::Control(ControlId::Tile)),
    // **Its own stack, like every other tab's.** `UndoTile` is the *mesh* tab's, over library edits;
    // this one is over the tile in hand. Two tabs editing different files through one stack would
    // make "undo" mean whichever thing was touched last, which is the shape `Action::UndoTile`'s own
    // note already argues against.
    //
    // **And it declines the Tiles page, on this pair's own argument.** `Action::Undo`'s row already
    // says why the map's undo is not Global: *"An undo you cannot see the effect of is not an
    // undo."* A tile's undo pressed while the right panel is showing the tile *list* is the same
    // sentence one level down — it steps a document that is not on screen, and reports the step in
    // a status line beside a panel that cannot show it.
    bs(
        Action::UndoBuild,
        KeyCode::KeyZ,
        true,
        false,
        Context::Tiles,
        "Z",
        "undo / redo",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Detail)),
    bs(
        Action::RedoBuild,
        KeyCode::KeyZ,
        true,
        true,
        Context::Tiles,
        "Z",
        "undo / redo",
    )
    .unless(Stance::Browsing)
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::ScanMesh,
        KeyCode::KeyB,
        false,
        Context::Meshes,
        "B",
        "rescan solid / turn x / y / z",
    )
    .at(Home::Control(ControlId::Mesh)),
    b(
        Action::RotateMeshX,
        KeyCode::KeyN,
        false,
        Context::Meshes,
        "N",
        "rescan solid / turn x / y / z",
    )
    .at(Home::Control(ControlId::Mesh)),
    b(
        Action::RotateMeshY,
        KeyCode::KeyO,
        false,
        Context::Meshes,
        "O",
        "rescan solid / turn x / y / z",
    )
    .at(Home::Control(ControlId::Mesh)),
    b(
        Action::RotateMeshZ,
        KeyCode::KeyP,
        false,
        Context::Meshes,
        "P",
        "rescan solid / turn x / y / z",
    )
    .at(Home::Control(ControlId::Mesh)),
    // **The VLM labeler's cluster** — one row, three verbs. `L` photographs the focused piece and
    // asks the model; `Shift+L` walks everything missing judgement fields (and cancels a running
    // walk); `Shift+Y` abandons the batch. A label applies on arrival, so there is no per-label
    // confirm verb to bind. `L` is unbound in Tiles and Global; the L pair is the Cmd+Z shape — one
    // key, the shifted form for the bigger sweep.
    bs(
        Action::SuggestLabels,
        KeyCode::KeyL,
        false,
        false,
        Context::Meshes,
        "L",
        "suggest / all / abandon",
    )
    .at(Home::Control(ControlId::Tags)),
    bs(
        Action::SuggestAll,
        KeyCode::KeyL,
        false,
        true,
        Context::Meshes,
        "L",
        "suggest / all / abandon",
    )
    .at(Home::Control(ControlId::Tags)),
    bs(
        Action::DiscardAllSuggestions,
        KeyCode::KeyY,
        false,
        true,
        Context::Meshes,
        "Y",
        "suggest / all / abandon",
    )
    .at(Home::Control(ControlId::Tags)),
    // **`/` narrows the tag block, and it is this context's only mouse-shaped hole.**
    //
    // The block draws the project's whole vocabulary — 55 chips on the shipped kit, of which a piece
    // holds three to six — and every one of them was a mouse target and nothing else: `on_tag_chip`
    // was their only writer, which is a defect rather than a
    // preference: everything reachable by mouse is reachable by keyboard and vice versa.
    //
    // **A row this context pays for, deliberately.** `no_context_gains_a_key` is a ratchet and
    // not one to route around — but the alternative was leaving
    // the largest control in the pane keyboard-unreachable, which is a worse answer than one more
    // chord. `/` because it is what "search here" has meant for forty years, and because Meshes has
    // no symbol keys at all: `[`/`]` walk layers and nothing else in this context is punctuation.
    //
    // Homed on the block rather than on the box: `chrome::Control(ControlId::Tags)` is the column,
    // the box is its first row, and `filter::spawn` deliberately brings no control of its own for
    // exactly this reason — two `Control`s in one subtree is the badge system with two answers.
    b(
        Action::FocusTagFilter,
        KeyCode::Slash,
        false,
        Context::Meshes,
        "/",
        "filter the tags",
    )
    .at(Home::Control(ControlId::Tags)),
    // The arrows are the Tiles tab's too. Legal, and the reason the census models context at all:
    // the two tabs are never live together, so the same key means one thing in each.
    //
    // **`.also_filtered()`, because `anim_tab` spawns a filter box over this list** (`Pane::Rigs`).
    // The four other list walks had the exemption and these two were missed, so clicking the Rigs box
    // killed the rig walk — the exact defect the exemption exists to close, on the fourth pane.
    b(
        Action::PrevRig,
        KeyCode::ArrowUp,
        false,
        Context::Anim,
        "up",
        "walk the rigs / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Rigs)),
    b(
        Action::NextRig,
        KeyCode::ArrowDown,
        false,
        Context::Anim,
        "down",
        "walk the rigs / Shift: x5",
    )
    .also_filtered()
    .at(Home::Control(ControlId::Rigs)),
    // Enter is the Tiles tab's Accept too — same legal cross-context share as the arrows above.
    b(
        Action::AdoptMeasured,
        KeyCode::Enter,
        false,
        Context::Anim,
        "Enter",
        "adopt measured values into rigs.yaml",
    )
    .at(Home::Control(ControlId::Detail)),
    // ── Compose ──────────────────────────────────────────────────────────────────────────────────
    //
    // **Deliberately reusing Tiles' and Anim's letters.** The three tabs are never live at once, and
    // `Context::overlaps` says so, so `up`/`down`/`Enter` mean walk-walk-commit in all three rather
    // than being three arbitrary triples an author has to learn apart. A flat uniqueness rule would
    // force a worse binding here, which is the whole reason contexts exist.
    b(
        Action::ComposePrev,
        KeyCode::ArrowUp,
        false,
        Context::Compose,
        "up",
        "walk the focused list / Shift: x5",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::ComposeNext,
        KeyCode::ArrowDown,
        false,
        Context::Compose,
        "down",
        "walk the focused list / Shift: x5",
    )
    .at(Home::Control(ControlId::Detail)),
    // **The arm, and it stays in `Context::Compose` — the census says a `Global` row would
    // collide seven ways.**
    //
    // The Map door's own picker arms a composition too, and the obvious answer was to make this row
    // `Global` so one row served both. The census refused it: `Enter` is bound in *every* tab
    // context (`Accept` on Meshes, `TileOpen` and `BuildDrop` on Tiles, `AdoptMeasured` on Anim,
    // `AcceptProposal` on Map), and `Context::Global` overlaps all of them, so the row would have
    // taken `Enter` away from six other verbs. **The census was right and the plan was wrong.**
    //
    // So the Map door's picker reads `Enter` off the **message stream** instead — the same shape
    // `crate::tiles::take_the_one_match` uses for the tag block, and for the same reason: a
    // *narrowed* list's `Enter` takes the one match rather than committing a walk, and the census
    // has no way to say that. One writer, in `compose::Armed::toggle`.
    b(
        Action::ComposeArm,
        KeyCode::Enter,
        false,
        Context::Compose,
        "Enter",
        "arm this composition for the map",
    )
    .at(Home::Control(ControlId::Detail)),
    // **The rename, on `I` — the same key as the Meshes tab's id field.**
    //
    // **One verb, two subjects.** `I` says *"say what this thing is called"*, and the Meshes tab
    // already owns it for a *candidate*'s id. A composition is the same kind of thing to name, and
    // the two contexts — `Meshes` and `Compose` — never overlap, so the same key serves both
    // without a collision.
    //
    // **The home is the COMPOSE tab's own list**, and the badge is on the name it renames. The
    // Meshes tab's `I` badge is on `ControlId::IdField` — the line it types into — and a second
    // visible node claiming one id is a bug: `every_control_the_census_homes_a_verb_at_is_on_screen`
    // fails on it. So the COMPOSE tab's badge needs a home of its own, and the list is where the
    // name is.
    b(
        Action::RenameComposition,
        KeyCode::KeyI,
        false,
        Context::Compose,
        "I",
        "rename this composition",
    )
    .at(Home::Control(ControlId::ComposeNames)),
    // Symmetric with the pair above: `up`/`down` walk the groups, `left`/`right` walk the members of
    // the one you are on. Costs no letter, and the two cursors read as one idea.
    b(
        Action::ComposeMemberPrev,
        KeyCode::ArrowLeft,
        false,
        Context::Compose,
        "left",
        "which list the arrows walk",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::ComposeMemberNext,
        KeyCode::ArrowRight,
        false,
        Context::Compose,
        "right",
        "which list the arrows walk",
    )
    .at(Home::Control(ControlId::Detail)),
    // **The Tiles lattice cluster, on the other lattice.** `Context` overlaps by design, so one hand
    // shape means one thing on both surfaces rather than colliding. Declared adjacent to `[` and `]`
    // and sharing their `does`, so `rows()` collapses all six into one row.
    // **Flush to a face, which is the verb a wall actually wants.**
    //
    // Step 4 measured why: `site/wall` is 0.1 m thick, so seating it flush inside a 1 m tile puts it
    // at 0.45 — not a multiple of `grid::SNAP`, and so unreachable by the lattice keys above however
    // many times you press them. A uniform grid is the right primitive for furniture and the wrong
    // one for architecture; this is the relative split value to those absolute ones (Muller et al.,
    // CGA Shape, 10.1145/1179352.1141931), and Tutenel's "snapping to the nearest valid location".
    //
    // Its own row rather than the seat row's: ten chords collapsed into one line stops being a row
    // and starts being a paragraph.
    // **A quarter bare, 15° on Shift — and that order is the argument, not a preference.**
    //
    // A group is a tile. `adjacency::quarter_turns` refuses a yaw that is not a multiple of 90 and
    // names the piece, so a member carrying edge tokens turned 45° makes the whole group's interface
    // underivable. It only bites a tokened member — `interface` skips the rest — so 15° stays
    // reachable for a chair drawn up to a table, behind a modifier where it cannot be hit by accident.
    //
    // `Y`/`U` rather than the Map's `R`/`T`, which are both spoken for here — `R` records and `T`
    // seats. They keep the whole surface under one hand (`T F G H` seat, `Y U` turn, `[ ]` raise), and
    // the Map's own row for `Y`/`U` is "turn left / turn right / tip x / tip z", so the family is the same one.
    //
    // **`,` and `.` are legal chords since 2026-09-04.** `chord_column` used to join a collapsed
    // row's chords with `", "`, so a chord that *is* a comma came out as `, , .` and could not be
    // read back — `collapsing_rows_loses_nothing` failed on exactly that, twice, and `,`/`.` were
    // kept off turn here because of it. The separator is a mid-dot now (` · `), so the constraint
    // that decided this row is gone; `Y`/`U` stay because they are already learned.
    // **The two verbs this tab was missing.** It could refine a group and not make one, so every
    // group had to be captured on the Map first — which is a fine way to work and a bad only way.
    // **The carousel, and this tab's TWELFTH row — the last one it has.** The focal composition stands
    // full size with its neighbours either side as miniatures; these step the strip.
    //
    // Its own pair rather than the arrows, because the arrows belong to whichever of the three lists
    // has focus: stepping to the next group while editing a member would otherwise cost
    // `left left up right right`.
    //
    // `O`/`P` are adjacent and free — `Context::Compose` overlaps nothing but `Global` (see
    // `Context::overlaps`), so the Map's own `O` is no obstacle. After this row,
    // `no_context_gains_a_key` pins this context's count: a new
    // Compose verb now costs a merge or a removal, not an addition.
    b(
        Action::CarouselPrev,
        KeyCode::KeyO,
        false,
        Context::Compose,
        "O",
        "previous / next composition",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::CarouselNext,
        KeyCode::KeyP,
        false,
        Context::Compose,
        "P",
        "previous / next composition",
    )
    .at(Home::Control(ControlId::Detail)),
    // One row, two chords — the Map, Tiles and Anim pairs again.
    // One row, two chords, same as the Map and Tiles undo pairs.
    bs(
        Action::UndoBench,
        KeyCode::KeyZ,
        true,
        false,
        Context::Anim,
        "Z",
        "undo / redo the last write",
    )
    .at(Home::Control(ControlId::Detail)),
    bs(
        Action::RedoBench,
        KeyCode::KeyZ,
        true,
        true,
        Context::Anim,
        "Z",
        "undo / redo the last write",
    )
    .at(Home::Control(ControlId::Detail)),
    // The staged figure's phase scrub. Left/Right are held keys (`pressed`, like panning), Shift
    // slows the sweep — read in the handler, the `rotate_mesh` precedent, so `needs_shift` stays
    // `None` and the escape hatch keeps working.
    b(
        Action::ScrubBack,
        KeyCode::ArrowLeft,
        false,
        Context::Anim,
        "left",
        "scrub phase (Shift: fine)",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::ScrubFwd,
        KeyCode::ArrowRight,
        false,
        Context::Anim,
        "right",
        "scrub phase (Shift: fine)",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::PlayPause,
        KeyCode::Space,
        false,
        Context::Anim,
        "Space",
        "play / scrub",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::CheckAllRigs,
        KeyCode::KeyC,
        false,
        Context::Anim,
        "C",
        "check all rigs",
    )
    .at(Home::Control(ControlId::Rigs)),
    // G is the Map tab's Generate and a Tiles cell-cursor key — the same legal cross-context
    // share as the arrows above. V is the Map tab's Straighten and a Tiles lattice key.
    b(
        Action::ToggleGhost,
        KeyCode::KeyG,
        false,
        Context::Anim,
        "G",
        "ghost: measured over declared",
    )
    .at(Home::Control(ControlId::Detail)),
    b(
        Action::CycleCamPreset,
        KeyCode::KeyV,
        false,
        Context::Anim,
        "V",
        "view: figure / feet / side / ground",
    )
    .at(Home::Legend),
    // **The rig bench's list on a chord** (#522): `Cmd`/`Ctrl`+`R` shows it and puts it away, and the workspace opens without it.
    //
    // **Why a chord and not a bare key.** Every letter the bench could reach from its list is spoken for, and a bare `R` is the Map's
    // turn and the Tiles tab's turn — the cross-context shares this table already allows, but none of them is free *on this tab* while
    // the list has the arrows. `Cmd+R` is bound in no context (`the_key_space_has_no_collisions` says so over the whole table), it is
    // not one of the chords `keymap_screen::reserved` gives the terminal, the palette, the settings or the interface scale, and
    // `R` already means "act on the list you are looking at" here (`rig_check_all`), so the modifier carries the same word.
    //
    // **The badge goes on the heading, not the list.** The list is `Display::None` until the chord is pressed, and `badges::anchor`
    // resolves an id to the unique node with a non-zero box — so a badge homed on a hidden list would be a chord that named itself on
    // nothing. The heading is drawn in both states, which is also where the chord's own words are printed.
    b(
        Action::ToggleRigs,
        KeyCode::KeyR,
        true,
        Context::Anim,
        "R",
        "show or hide the rig list",
    )
    .at(Home::Control(ControlId::Rigs)),
];

/// **Every field stated.** The three constructors below are all this one with defaults filled in, so a
/// new axis is added here once rather than in each of them — which is what let `needs_stance` arrive
/// without touching a single existing row.
///
/// **[`Home`] is the one axis that could not arrive that way**, and the difference is worth stating:
/// a default is only honest when "not stated" is a real answer. `Stances::Any` means *this binding
/// does not care what is in hand*; there is no corresponding `home: None`, because a verb
/// with nowhere to be drawn is a verb that vanishes from the only surface that announces it. So the
/// constructors stop one field short and [`Draft::at`] finishes the row.
#[allow(clippy::too_many_arguments)]
const fn full(
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    needs_shift: Option<bool>,
    needs_stance: Stances,
    context: Context,
    chord: &'static str,
    does: &'static str,
) -> Draft {
    Draft {
        action,
        key,
        needs_mod,
        needs_shift,
        needs_alt: false,
        needs_stance,
        context,
        while_filtering: false,
        while_journal: false,
        chord,
        does,
    }
}
const fn b(
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    context: Context,
    chord: &'static str,
    does: &'static str,
) -> Draft {
    // Indifferent to Shift and to what is in hand — see [`Binding::needs_shift`] and
    // [`Binding::needs_stance`] for why those are the defaults. A row that wants every stance
    // *except* one says so with [`Draft::unless`], which is a claim rather than a default.
    full(
        action,
        key,
        needs_mod,
        None,
        Stances::Any,
        context,
        chord,
        does,
    )
}

/// A row that cares about Shift. `shift` is `true` for "must be held", `false` for "must be up".
const fn bs(
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    shift: bool,
    context: Context,
    chord: &'static str,
    does: &'static str,
) -> Draft {
    full(
        action,
        key,
        needs_mod,
        Some(shift),
        Stances::Any,
        context,
        chord,
        does,
    )
}

/// A row that cares what is in hand, and not about Shift.
const fn bp(
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    stance: Stance,
    context: Context,
    chord: &'static str,
    does: &'static str,
) -> Draft {
    full(
        action,
        key,
        needs_mod,
        None,
        Stances::Only(stance),
        context,
        chord,
        does,
    )
}

/// A row that cares about both — `Shift`+arrow while holding a piece is the case that needs it.
#[allow(clippy::too_many_arguments)]
const fn bsp(
    action: Action,
    key: KeyCode,
    needs_mod: bool,
    shift: bool,
    stance: Stance,
    context: Context,
    chord: &'static str,
    does: &'static str,
) -> Draft {
    full(
        action,
        key,
        needs_mod,
        Some(shift),
        Stances::Only(stance),
        context,
        chord,
        does,
    )
}

/// The binding for an action.
///
/// # The last resort is a real row, so only a test can tell you it was reached
///
/// There is no infallible way to write this: `Action` has no derive that enumerates it, so the lookup
/// can miss, and returning `Option` would push a "what do I show instead" decision onto every label
/// in the editor. It therefore returns `BINDINGS[0]` — Tab — and **that is indistinguishable from a
/// correct answer by looking at the chord or the description**, which is exactly how a missing row
/// went unnoticed: `every_action_resolves_to_its_own_binding_at_runtime` asserted that the returned
/// row had a non-empty chord and description, and `BINDINGS[0]` has both.
///
/// The only field that gives it away is `action`, so both guards now compare that: the test above
/// per action, and `every_action_has_exactly_one_binding` below over the whole table.
pub fn binding(action: Action) -> &'static Binding {
    BINDINGS
        .iter()
        .find(|b| b.action == action)
        .unwrap_or(&BINDINGS[0])
}

/// **The chord for an action, rendered** — for putting next to the control that does it.
///
/// Goes through [`chord_text`], which is the one place a chord becomes text. It used to return the
/// bare `chord` field, which **silently drops the modifier**: every message about `Cmd+2` came out
/// saying "2 edits it in place", and an author reading that reasonably concluded the tool was
/// broken. Two live callers were wrong that way and neither could be spotted by reading them.
///
/// The deleted `rows()` carried the same note for the same reason — it pushed `b.chord` and
/// collapsed `Cmd+Z` and `Shift+Cmd+Z` into "Cmd+Z, Z", naming a key that does not do that. The
/// badge rows render through `chord_column`, the same single path. One renderer, no exceptions.
pub fn chord(action: Action) -> String {
    chord_text(binding(action))
}

/// Everything live in one context, in declaration order — never sorted, never reordered by use.
///
/// Samp 2011: a menu's cost is paid at first sight, so **fix item positions
/// permanently and never reorder by recency**. A key list that rearranges itself is one nobody can
/// build a memory of.
/// **What is live in one context, in one [`Stance`]** — declaration order, never sorted.
///
/// A row that declares no stance is live in both, so an `Idle` list and a `Holding` list share
/// everything except the handful of keys the phase actually changes. That is the property that makes
/// the two lists readable as one vocabulary with a variant, rather than two vocabularies.
pub fn in_context(context: Context, stance: Stance) -> impl Iterator<Item = &'static Binding> {
    BINDINGS
        .iter()
        .filter(move |b| b.context == context && stance_ok(b, stance))
}

/// How a binding READS: the bare key, or the platform modifier joined to it.
///
/// **The only place a chord becomes text.** The panel, the verb chips and the tests all come through
/// here, so `Cmd+S` cannot appear in one and `Ctrl+S` in another — the drift that rule is about
/// is exactly this, a second place that renders the same fact.
pub fn chord_text(b: &Binding) -> String {
    let alt = if b.needs_alt { format!("{ALT_NAME}+") } else { String::new() };
    let base = if b.needs_mod {
        format!("{MOD_NAME}+{alt}{}", b.chord)
    } else {
        format!("{alt}{}", b.chord)
    };
    // Only a *required* Shift is written. `Some(false)` is a rule about what must not be held, which
    // is not something a key list should ask a reader to carry.
    if b.needs_shift == Some(true) {
        format!("Shift+{base}")
    } else {
        base
    }
}

/// **The chord for an action as `rebound` has it**: the settings' chord, spelled by the host's own
/// [`bevy_gooey::BindingSettings`], or else [`chord`]'s.
///
/// A rebound chord is a [`Shortcut`], and the one place a `Shortcut` becomes words is
/// [`BindingSettings::chord`](bevy_gooey::BindingSettings::chord) — the accessor gooey's own keycaps,
/// menu rows and palette read. Spelling it with `Shortcut::label` instead asked for Apple's `⌘⌃⌥`
/// whatever the host had said, and the editor ships Fira Mono, which maps none of them: the owner
/// twice reported the `?` that drew.
///
/// The census's own default needs no spelling: [`chord_text`] wrote it in words already (`Cmd+Z`, `up`,
/// `Esc`), so it carries no `Shortcut` and no glyph.
pub fn chord_in(action: Action, rebound: &Rebound, settings: &bevy_gooey::BindingSettings) -> String {
    rebound.chord(action).map_or_else(|| chord(action), |chord| settings.chord(chord))
}

/// Is Shift down?
pub fn alt_held(keys: &ButtonInput<KeyCode>) -> bool {
    ALT_KEYS.iter().any(|k| keys.pressed(*k))
}

pub fn shift_held(keys: &ButtonInput<KeyCode>) -> bool {
    SHIFT_KEYS.iter().any(|k| keys.pressed(*k))
}

/// Does this binding's Shift requirement hold right now? `None` is always satisfied.
fn shift_ok(b: &Binding, keys: &ButtonInput<KeyCode>) -> bool {
    match b.needs_shift {
        None => true,
        Some(want) => want == shift_held(keys),
    }
}

/// **One badge: the chords that share a home, what they do, and which actions they are.**
///
/// The rendered form of a [`Home`]. Carries its actions rather than its chord text so the thing that
/// draws it can ask [`pressed`] whether one of them is firing right now — a chord is a *rendering*,
/// and re-parsing `Shift+Cmd+Z` from a string would be a second parser for a question the census
/// already answers.
#[derive(Debug)]
pub struct Badge {
    pub home: Home,
    pub chord: String,
    pub does: &'static str,
    pub actions: Vec<Action>,
}

impl Badge {
    /// **The same badge with the chords the editor does not offer taken out of it**, or `None` if
    /// that is all of them.
    ///
    /// One badge can be several chords, and the nine workspace chords are exactly that case: they
    /// share a `does` and collapse into one row. While only three workspaces are built, `Cmd+1` still
    /// names a workspace the editor refuses, so the badge is trimmed rather than kept or dropped whole,
    /// and its column is re-rendered through `chord_column`, the same function that wrote it.
    ///
    /// See [`Action::is_offered`] for why the census cannot answer this on its own.
    pub fn offered(mut self) -> Option<Badge> {
        let before = self.actions.len();
        self.actions.retain(|a| a.is_offered());
        if self.actions.is_empty() {
            return None;
        }
        if self.actions.len() != before {
            self.chord = chord_column(&self.actions, chord);
        }
        Some(self)
    }

    /// **The same badge without the development-only chords** ([`DEV_ONLY_ACTIONS`]) when `development` is false, or `None` if that is
    /// all of them: a release draws no badge for a chord nothing reads (HC-06, #773). Trimmed as [`Badge::offered`] is.
    pub fn in_mode(mut self, development: bool) -> Option<Badge> {
        if development {
            return Some(self);
        }
        let before = self.actions.len();
        self.actions.retain(|a| !DEV_ONLY_ACTIONS.contains(a));
        if self.actions.is_empty() {
            return None;
        }
        if self.actions.len() != before {
            self.chord = chord_column(&self.actions, chord);
        }
        Some(self)
    }
}

/// **The key list as it should be SEEN** — `rows`, split along its bindings' homes.
///
/// Exactly `rows`'s collapse with one more condition: two adjacent bindings join only if they agree
/// about *where* as well as about *what*. So `R, T, Y, U, V` stays one badge on the piece it turns,
/// and a row whose bindings disagreed would split rather than pick one of them — which is the honest
/// answer and not a special case.
///
/// Declaration order, never sorted, for the reason `rows` gives: Samp 2011, a
/// list that rearranges itself is one nobody can build a memory of. That matters more here than it did
/// there, because a badge's *position* is half of what is being learned — ExposeHK's third goal
/// (`10.1145/2470654.2470735`) is that hotkeys sit at the spatial location of the control they act
/// through, and Schramm, Gutwin & Cockburn 2016 measured spatial-memory shortcuts 700 ms faster than
/// visually-guided ones.
///
/// The chords are the census's own until [`Badge::rebound`] names the settings' — its default is what
/// a caller with no app (a test of the table) reads.
pub fn badges(context: Context, stance: Stance) -> Vec<Badge> {
    let mut out: Vec<Badge> = Vec::new();
    for b in in_context(context, stance) {
        match out.last_mut() {
            Some(last) if last.does == b.does && last.home == b.home => last.actions.push(b.action),
            _ => out.push(Badge {
                home: b.home,
                chord: String::new(),
                does: b.does,
                actions: vec![b.action],
            }),
        }
    }
    // **The column is rendered once, from the actions, after the collapse.** It used to be built
    // during it, appending as each binding joined — which meant a badge that later *lost* a chord
    // had no way to say so but to re-render it somewhere else, and two renderers of one column is
    // how `Cmd+` goes missing from exactly one of them. See [`Badge::offered`].
    for b in &mut out {
        b.chord = chord_column(&b.actions, chord);
    }
    out
}

/// **How a badge's chords read**, and the only place that decides. `spell` is `keys::chord` for the
/// census's own words and [`chord_in`] for a setting's.
///
/// Joined with a mid-dot rather than a comma, since 2026-09-04: the member walk is `,` and `.`,
/// and a comma separator rendered that badge as `",, ."` (N15). The codepoint is one this UI
/// already draws — the status line's bullets in `chrome.rs`.
fn chord_column(actions: &[Action], spell: impl Fn(Action) -> String) -> String {
    actions.iter().map(|a| spell(*a)).collect::<Vec<_>>().join(" · ")
}

impl Badge {
    /// **The same badge, naming the chords the settings gave its commands** (UI-72b). A chord nobody
    /// rebound reads as it always did, and a rebound one is spelled by the host's `settings` — the
    /// same accessor gooey's own keycaps read, so a badge and a tooltip cannot disagree.
    pub fn rebound(mut self, rebound: &Rebound, settings: &bevy_gooey::BindingSettings) -> Badge {
        self.chord = chord_column(&self.actions, |a| chord_in(a, rebound, settings));
        self
    }
}

/// **Sense who owns the keyboard, let the fields have it, then dispatch** — in that order, once a
/// frame.
///
/// Two measured defects shaped this, and they pull in opposite directions.
///
/// **The one that wrote to disk.** `tiles::cell_keys` and `tiles::commit_candidate` both took
/// `ResMut<ImportState>` in one *unordered* tuple, so Bevy was free to run the text field first. It
/// called `edit.active.take()`, the `not_typing` run condition re-evaluated to **true** in the same
/// frame, `Enter` was still `just_pressed`, and finishing an edge token *also* imported the candidate
/// into `assets/blueprint/library.yaml`. Six descriptors arrived there that way, and
/// the handoff note for the mapper blamed stray automation. The fix is [`Live`]: decided
/// **once**, in [`Phase::Sense`], so no system can observe a keyboard that changed owner halfway
/// through its own frame. It is what makes `Enter` safe regardless of the order below.
///
/// **The one that typed a letter nobody meant.** With the fields running *after* the dispatchers, the
/// `X` that opened the edge token field was still in that frame's `KeyboardInput` stream when the
/// now-open field read it — the first authored token in this repo came out as `xseam`. So the fields
/// go **first**: on the frame a key opens one, the field is still shut when it drains the stream, and
/// the keystroke that opened it is discarded rather than entered. Which is also what
/// [`Context::Typing`] means in words — the text has the keyboard before anything else does.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Decide who owns the keyboard.
    Sense,
    /// Feed raw keystrokes to whichever field owns them.
    Text,
    /// Dispatch census actions.
    Act,
}

/// Installs [`Live`] and orders the three phases. **Added first**, because a missing `Res<T>` panics
/// its system in Bevy 0.20 rather than skipping it (`CLAUDE.md`), and `Live` is read from three
/// plugins — so no one of them can be its owner.
pub struct KeysPlugin;

impl Plugin for KeysPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Live>()
            .init_resource::<Repeat>()
            // `chain()` makes the sets run in the order listed
            // (Bevy's `ecs_guide` example, `configure_sets` section).
            .configure_sets(
                Update,
                (
                    (Phase::Sense, Phase::Text, Phase::Act).chain(),
                    // **The verbs run after gooey's `Navigate`** (#286), where a dialog that closes on
                    // `Esc` takes the press (`confirm::take`). Sensed *before* it, so a palette's own
                    // field still owns the key on the frame it goes; acting *after* it, so a key that
                    // closed a dialog is not also a verb on the tab behind in the same frame.
                    Phase::Act.after(bevy_gooey::GooeySystems::Navigate),
                ),
            )
            .add_systems(
                Update,
                // **Before gooey's `Navigate`**, where the command palette closes itself on Esc and
                // Enter: sensed after it, the palette is already gone and the same keypress would
                // reach the tab behind it (Esc is the global Cancel).
                (crate::editor::sense_context
                    .in_set(Phase::Sense)
                    .before(bevy_gooey::GooeySystems::Navigate))
                .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}

/// Who owns the keyboard this frame, what is in hand, and what is standing over the tab. Written
/// once, in [`Phase::Sense`], and read everywhere else.
///
/// **A tuple struct with the context still at `.0`** so the places that compare it to a `Context`
/// directly (`live.0 == Context::Tiles`) read the way they always did. The dispatch functions take
/// the whole thing, because a binding that declares a [`Stance`] cannot be judged from the context
/// alone, and because the [`Holder`] decides which gate the context goes through at all.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Live(pub Context, pub Stance, pub Holder, pub Rebound);

impl Default for Live {
    fn default() -> Self {
        // The tab the editor opens on — `tiles::Mode::default()` is `Map`. Stated rather than
        // derived, because `Context`'s own first variant is `Global`, which is not a tab.
        Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE)
    }
}

/// **The chords the settings gave to commands, by action** (UI-72b, #265). It travels in [`Live`], so
/// it belongs to the app that read the settings: tests share one process and build many apps, and a
/// process-wide table would let one rebinding change every other test's keys.
///
/// A command with a chord here answers to that chord alone and no longer to the census's
/// ([`binding`]); every other command is untouched. A slot per [`Action`], indexed by the variant, so
/// the table is `Copy` — [`Live`] is passed by value to every dispatch call — and a lookup is one
/// index, with nothing to own or free.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Rebound([Option<Shortcut>; Action::ALL.len()]);

impl std::fmt::Debug for Rebound {
    /// Only what is rebound: the table is two hundred slots and nearly all of them empty.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(Action::ALL.into_iter().filter_map(|a| self.chord(a).map(|c| (a, c))))
            .finish()
    }
}

impl Default for Rebound {
    fn default() -> Self {
        Rebound::NONE
    }
}

impl Rebound {
    /// No command is rebound: every chord is the census's.
    pub const NONE: Rebound = Rebound([None; Action::ALL.len()]);

    /// The table for these rebindings.
    pub fn of(chords: impl IntoIterator<Item = (Action, Shortcut)>) -> Rebound {
        let mut table = Rebound::NONE;
        for (action, chord) in chords {
            table.0[action as usize] = Some(chord);
        }
        table
    }

    /// The chord `action` now answers to, or `None` when it keeps the census's.
    pub fn chord(&self, action: Action) -> Option<Shortcut> {
        self.0[action as usize]
    }

    /// **Is a rebound chord down on `key` right now?** A census row on that key yields to it: the
    /// census's bare rows do not look at Alt or Meta, and a row indifferent to Shift fires with it held,
    /// so a person who moved Save to `Alt+W` would otherwise save *and* pan on one press. Asked after
    /// the census row's own key test, so it costs nothing on a frame the key is up.
    fn shadows(&self, key: KeyCode, keys: &ButtonInput<KeyCode>) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|chord| chord.key == key && Modifiers::held(keys) == chord.modifiers)
    }
}

/// **What is holding the keyboard on top of the tab.**
///
/// The tab never goes away — that was the bug. `Context::Filter` was a *phase* wearing a [`Context`]'s
/// clothes, and putting it in `Live.0` collapsed the four-tab axis to one bit: every
/// [`Draft::also_filtered`] row in every tab fired on one arrow, `tiles::move_selection` (gated on
/// nothing but the screen) walked the Meshes list while the author was filtering the Map palette, and
/// every `live.0 == Context::X` reader in `guided.rs` and `editor.rs` answered `false` whenever any
/// box had focus. The tab stays in `Live.0` and this says who is standing over it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Holder {
    /// Nothing is over the tab; the tab's own bindings fire.
    #[default]
    Tab,
    /// A [`crate::filter::Pane`] box has focus. A row fires only if it opted in with
    /// [`Draft::also_filtered`] **and** belongs to the live tab — a list walk is a fact about one
    /// pane, and there are four panes.
    Filter,
    /// The session journal is up. A row fires only if it opted in with [`Draft::also_journal`], and
    /// the tab is deliberately not consulted: the journal is a panel over the whole viewport and its
    /// three keys ([`Action::Cancel`], [`Action::CopyInfo`], [`Action::ShowErrors`]) are the panel's
    /// own, named in its footer by `chrome::notifications_overlay`.
    Journal,
    /// **A terminal has the keyboard** ([`crate::terminal_pane::TerminalFocus`]). No census row
    /// fires, which `Context::Typing` at `.0` already said; this says *why*, because a shell's hold
    /// and a text field's are not the same thing to the chords read outside the census.
    ///
    /// A field's keys are only ever the field's. A shell's are not: the shell's own chords are read
    /// before it hears anything (`terminal_view::type_keys` drops them), and the window keeps a
    /// named few that a shell never receives (`chords::the_window_keeps`). Without this variant
    /// `shell_view` could not tell a shell from a name being typed, so Zen and the left panel were
    /// refused with the terminal raised at a quarter — measured, both were no-ops in exactly that
    /// state and worked with it collapsed (#667).
    Terminal,
}

/// Who owns the keyboard: the live tab, unless a field is taking raw keys — plus what is in hand and
/// what is standing over the tab.
///
/// **Typing keeps whatever stance the tab had.** The stance was cleared to [`Stance::Idle`] while the
/// old `Typing`-for-everything reigned, because every action was suppressed anyway and a live
/// `Holding` beside it would have been a second state that decided nothing. [`Holder::Filter`]
/// changed that: the list walks stay live while the box holds the keys, and two of them — the Tiles
/// page's `TilePrev`/`TileNext` — are bound at [`Stance::Browsing`], so blanking the stance to Idle
/// would kill exactly the walk the exemption exists to keep. The stance survives, and the suppression
/// is stated where it decides: `allowed` refuses every binding that did not opt in.
///
/// **`typing` and `holder` are separate answers.** A filter box is a field taking raw keys, so it
/// sets both — `Context::Typing` at `.0` and [`Holder::Filter`] at `.2` — and the tab is preserved
/// through `Holder::Filter`'s own `b.context.overlaps` clause rather than through `.0`.
pub fn live(tab: Context, typing: bool, stance: Stance, holder: Holder) -> Live {
    Live(if typing { Context::Typing } else { tab }, stance, holder, Rebound::NONE)
}

/// May an action bound to `want` fire, given who owns the keyboard?
///
/// **[`Context::overlaps`] alone is the wrong predicate for dispatch.** Its `(Typing, _) => true` arm
/// says Typing is live *alongside* everything — which is what makes it the right answer for the
/// collision test, and the exact inverse of what dispatch needs. Used naively, every binding in the
/// census would fire *while* you type. So the suppression is stated once, here, and `overlaps` keeps
/// doing only the tab-exclusion half it was written for.
///
/// Only asked of [`Holder::Tab`]: the other two holders have their own clause in `allowed`.
pub fn fires_in(want: Context, live: Context) -> bool {
    live != Context::Typing && want.overlaps(live)
}

/// Does this binding's [`Stance`] requirement hold right now? [`Stances::Any`] is always satisfied —
/// the same shape as [`shift_ok`], and for the same reason: an axis a row does not mention must not
/// gate it. The three answers live on [`Stances`] rather than here, so the collision test and the
/// dispatcher cannot come to different conclusions about the same row.
fn stance_ok(b: &Binding, live: Stance) -> bool {
    b.needs_stance.allows(live)
}

/// **Where and when a binding is live**, whatever chord it answers to: the holder, the tab and the
/// stance.
fn gate(b: &Binding, live: Live) -> bool {
    // **The two exemptions, named where the guard lives.** A holder over the tab suppresses the
    // keyboard the way [`Context::Typing`] does, with a per-row hole: the list walks keep firing
    // while the box that narrows them holds the keys, and the journal's own three keys keep firing
    // while it is up. Everything else is refused, so each exemption is exactly the rows that opted
    // in and nothing else.
    let context_ok = match live.2 {
        Holder::Tab => fires_in(b.context, live.0),
        // **The tab is still consulted, and that is the fix.** A filtered walk is one pane's list.
        // While this was a `Context` in `live.0` the tab was thrown away, so one `ArrowUp` fired
        // `PalettePrev`, `PrevCandidate` *and* `TileListPrev` together — and `tiles::move_selection`
        // is gated on nothing but the screen, so filtering the Map palette walked the Meshes list.
        Holder::Filter => b.while_filtering && b.context.overlaps(live.0),
        // The tab is deliberately NOT consulted here: the journal is a panel over the whole viewport
        // and its three keys are the panel's own, named in its own footer.
        Holder::Journal => b.while_journal,
        // **No row fires while a shell types**: a command typed into a terminal is not also a
        // command in the editor, which is the whole point of the terminal being a text field.
        Holder::Terminal => false,
    };
    context_ok && stance_ok(b, live.1)
}

/// Every gate a binding must pass except the key itself, in one place so the three entry points below
/// cannot drift from each other. A command the settings gave another chord ([`Rebound`]) passes
/// [`gate`] and then its own chord; every other command passes this one, the census's chord.
fn allowed(b: &Binding, keys: &ButtonInput<KeyCode>, live: Live) -> bool {
    gate(b, live)
        // A bare binding must not fire while the modifier is held, or `Cmd+S` would also pan the
        // camera back — and `Cmd+Z` would turn the brush as well as undo, now that `Z` aims.
        && b.needs_mod == mod_held(keys)
        && shift_ok(b, keys)
        // A row that asks for Alt fires only with it held; every other row is indifferent to it.
        && (!b.needs_alt || alt_held(keys))
}

/// Is the command modifier down?
///
/// **One modifier per platform, not two that both work.** A build accepting Ctrl *and* Cmd would give
/// every chord two spellings, and the panel could only name one of them — so the key list would be
/// wrong for whichever half of the users pressed the other. This is the same one-path rule the rest of
/// the project holds to: the modifier IS `MOD_KEYS`, and [`MOD_NAME`] is what it is called.
pub fn mod_held(keys: &ButtonInput<KeyCode>) -> bool {
    MOD_KEYS.iter().any(|k| keys.pressed(*k))
}

/// The keyboard and the live context, as one system parameter. A system that gates a key on
/// [`just_pressed`] takes this rather than the two resources, so the pair cannot be wired apart.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct KeyInput<'w> {
    pub(crate) keyboard: Res<'w, ButtonInput<KeyCode>>,
    pub(crate) live: Res<'w, Live>,
}

/// Was this action just pressed, in a context where it is allowed to fire?
///
/// The one place a `KeyCode` meets `ButtonInput`. Callers name an `Action` and pass the live context,
/// which is what stops the census drifting from the code the way the game's five prose censuses drifted
/// five ways at once.
///
/// **The context is a parameter rather than a run condition** so that there is exactly one gate. A
/// system gated from outside still has to be gated correctly by every future caller; a function that
/// cannot answer without being told who owns the keyboard cannot be called wrongly. The five
/// `if *mode != Mode::Meshes` early returns this replaced were that second census.
pub fn just_pressed(keys: &ButtonInput<KeyCode>, live: Live, action: Action) -> bool {
    let b = binding(action);
    match live.3.chord(action) {
        Some(chord) => gate(b, live) && chord.just_pressed(keys),
        None => allowed(b, keys, live) && keys.just_pressed(b.key) && !live.3.shadows(b.key, keys),
    }
}

/// Is this action's key held? For the continuous ones — panning.
pub fn pressed(keys: &ButtonInput<KeyCode>, live: Live, action: Action) -> bool {
    let b = binding(action);
    match live.3.chord(action) {
        Some(chord) => gate(b, live) && keys.pressed(chord.key) && Modifiers::held(keys) == chord.modifiers,
        None => allowed(b, keys, live) && keys.pressed(b.key) && !live.3.shadows(b.key, keys),
    }
}

/// **How long a held key waits before firing again**, and then between repeats.
///
/// **One number for the whole application**, chosen at the keyboard 2026-08-18 — walking a
/// 300-candidate list was too slow at the old 0.150 s, and the answer to "which surface" was
/// "all of them". So every repeating key moved together rather than the lists growing a constant
/// of their own: two cadences would be two answers to how fast a held key goes, and an author who
/// learned the lists would have been wrong about the turn keys.
///
/// **Walked back a third on 2026-08-18**, the same day it was halved: 0.150 → 0.075 → 0.100. The
/// halving was right about the direction and overshot, which is what tuning a cadence by feel looks
/// like — 75 ms is about seven rows a second and the selection outran the eye reading it. This is
/// still a third faster than the original.
///
/// At the default 15 degree turn (`view.yaw_step_deg`) this sweeps a full turn in about 2.4 s.
///
/// **The known cost, stated rather than discovered.** The first repeat lands one interval after the
/// press, so a deliberate tap much over 100 ms fires *twice* — the hazard the original 0.150 was
/// picked to avoid, since a tap is rarely under about 120 ms. The margin is thinner than it was and
/// this is the value to suspect if tapping starts double-stepping. The fix then is not a slower
/// number: it is the split every OS keyboard makes, a long delay before the first repeat and a
/// short interval after it. That is one constant and one line in `countdown` away, and
/// deliberately not taken yet — nobody has reported a double step.
pub const REPEAT_SECS: f32 = 0.100;

/// **The fastest a held key will ever go**, reached after [`REPEAT_RAMP_SECS`] of holding.
///
/// A single number could not serve both jobs a held arrow has. Stepping two rows to read them wants
/// about 100 ms; switching 300 candidates to reach the one you are thinking of wants a number that
/// would be unreadable if you got it immediately — which is exactly what 0.075 felt like, and why
/// it was walked back the same day it landed. An acceleration curve is not a compromise between
/// the two, it is both: the key starts at [`REPEAT_SECS`] and only becomes a traversal tool once
/// you have held it long enough to have meant it.
///
/// This is the shape every OS keyboard and every DCC scrubber uses, for the same reason.
pub const REPEAT_FAST_SECS: f32 = 0.030;

/// **How long a key must be held before it reaches [`REPEAT_FAST_SECS`].**
///
/// Long enough that a two-or-three-row nudge never sees any of the ramp — at 100 ms a step, three
/// quarters of a second is seven rows, and by then an author walking a list rather than reading one
/// has made that obvious. All three of these numbers are by feel and meant to be tuned; they are
/// named and separate so that tuning one does not mean rediscovering what the others were for.
pub const REPEAT_RAMP_SECS: f32 = 0.75;

/// **The gap before the next repeat, given how long the key has already been down.**
///
/// Linear from [`REPEAT_SECS`] to [`REPEAT_FAST_SECS`] across [`REPEAT_RAMP_SECS`], then flat.
/// Linear rather than eased on purpose: an author tuning this reads two endpoints and a duration
/// and can predict the middle, which an easing curve takes away for a difference nobody has asked
/// for.
pub fn interval_after(held: f32) -> f32 {
    let t = (held / REPEAT_RAMP_SECS).clamp(0.0, 1.0);
    REPEAT_SECS + (REPEAT_FAST_SECS - REPEAT_SECS) * t
}

/// **What a countdown belongs to.**
///
/// Two, because the editor and the menu name a key differently and neither should be made to speak
/// the other's vocabulary. Inside the editor a repeat belongs to an [`Action`], which is what
/// carries the context and stance rules that decide whether the key is even live. The chooser runs
/// before any of that exists — it reads raw [`KeyCode`], deliberately, being the screen you arrive
/// at — so its repeats are keyed by the key.
///
/// One enum rather than two resources: the countdown arithmetic is written once, in `countdown`,
/// and a second store would be a second place for the cadence to drift.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepeatId {
    /// A binding in the editor's census.
    Action(Action),
    /// A raw key, for a screen that has no census — see [`repeating_key`].
    Key(KeyCode),
}

/// One key that is currently down: what it is, how long until its next repeat, and how long it has
/// been held — the last of which is what [`interval_after`] reads to accelerate.
struct Countdown {
    id: RepeatId,
    left: f32,
    held: f32,
}

/// Per-key countdown to the next repeat, for [`repeating`] and [`repeating_key`].
///
/// A `Vec` rather than a map because [`Action`] is `Eq` but not `Hash`, and because the list only
/// ever holds the keys actually down — at most a couple.
#[derive(Resource, Default)]
pub struct Repeat(Vec<Countdown>);

/// **Fires on the press, then every [`REPEAT_SECS`] for as long as the key is held.**
///
/// The press always fires immediately, so tapping behaves exactly as [`just_pressed`] did and only
/// holding is new. That ordering matters: an author who taps is not waiting on a timer, and one who
/// holds gets the first step at once and the rest at a readable pace.
///
/// A key held across a change of context does **not** resume repeating — it has no countdown, so it
/// waits for a fresh press. Otherwise switching tabs with a finger down would fire an action in a
/// context the author never pressed it in.
pub fn repeating(
    keys: &ButtonInput<KeyCode>,
    live: Live,
    action: Action,
    repeat: &mut Repeat,
    dt: f32,
) -> bool {
    repeating_fire(keys, live, action, repeat, dt).is_some()
}

/// **Whether a held key fired, and whether this was the press or one of its repeats.**
///
/// [`repeating`] answers "did it fire" for every list walk. The three list walks that go through an operation need the
/// second half as well, and for a reason the log cares about: a press is one change a person made, and the twenty steps
/// before they let go are the same change continuing. `ops::dispatch_repeat` writes no log line, so which of the two this
/// frame is decides whether the project's log grows — see [`crate::ops::dispatch_repeat`].
pub fn repeating_fire(
    keys: &ButtonInput<KeyCode>,
    live: Live,
    action: Action,
    repeat: &mut Repeat,
    dt: f32,
) -> Option<Fire> {
    let fired = countdown(
        repeat,
        RepeatId::Action(action),
        pressed(keys, live, action),
        just_pressed(keys, live, action),
        dt,
    );
    // **`countdown` is the only thing that knows**, and it already distinguishes the two: a fresh press is the branch
    // that starts the countdown, every other `true` is a repeat off it.
    fired.then(|| if just_pressed(keys, live, action) { Fire::Press } else { Fire::Repeat })
}

/// **One fire of a held key**: the press, or a repeat off it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fire {
    /// The key went down this frame: one change, logged as one.
    Press,
    /// The key is still down and its countdown came round: the same change again, not a second line in the log.
    Repeat,
}

/// **The same cadence, for a screen with no key census.**
///
/// The chooser reads raw [`KeyCode`] on purpose — it is the door, and the editor's contexts and
/// stances do not exist yet there. This gives its arrows the repeat every list inside the editor
/// has, off the one [`REPEAT_SECS`], so "hold to walk a long list" means the same thing on both
/// sides of the door.
pub fn repeating_key(
    keys: &ButtonInput<KeyCode>,
    key: KeyCode,
    repeat: &mut Repeat,
    dt: f32,
) -> bool {
    countdown(
        repeat,
        RepeatId::Key(key),
        keys.pressed(key),
        keys.just_pressed(key),
        dt,
    )
}

/// **The countdown itself, written once.**
///
/// `held` and `fresh` are the caller's answer to "is this down" and "did it arrive this frame",
/// because that is the only part the editor and the menu disagree about.
fn countdown(repeat: &mut Repeat, id: RepeatId, down: bool, fresh: bool, dt: f32) -> bool {
    if !down {
        // **Releasing forgets the ramp**, which is what makes acceleration safe to have at all: a
        // key let go and pressed again starts slow, so tapping never inherits the speed of the
        // hold before it.
        repeat.0.retain(|c| c.id != id);
        return false;
    }
    if fresh {
        repeat.0.retain(|c| c.id != id);
        repeat.0.push(Countdown {
            id,
            left: REPEAT_SECS,
            held: 0.0,
        });
        return true;
    }
    let Some(c) = repeat.0.iter_mut().find(|c| c.id == id) else {
        return false;
    };
    c.held += dt;
    c.left -= dt;
    if c.left <= 0.0 {
        // Add rather than reset, so a long frame does not silently swallow the overshoot and drift
        // the cadence slower than it says it is.
        c.left += interval_after(c.held);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The census is complete.** Every `Action` has exactly one row, so `binding` cannot silently
    /// fall through to the wrong one.
    #[test]
    fn every_action_has_exactly_one_binding() {
        let actions = [
            Action::ComposePrev,
            Action::ComposeNext,
            Action::ComposeArm,
            Action::RenameComposition,
            Action::PickComposition,
            Action::CompositionPrev,
            Action::CompositionNext,
            Action::ArmComposition,
            Action::ComposeMemberPrev,
            Action::ComposeMemberNext,
            Action::CarouselPrev,
            Action::CarouselNext,
            Action::Save,
            Action::MainMenu,
            Action::WorkspaceProject,
            Action::WorkspaceMap,
            Action::WorkspaceWorld,
            Action::WorkspaceKit,
            Action::WorkspaceAnimation,
            Action::WorkspaceSound,
            Action::WorkspaceFiles,
            Action::WorkspaceGame,
            Action::WorkspaceAgent,
            Action::WorkspaceDesign,
            Action::Undo,
            Action::Redo,
            Action::Shortcuts,
            Action::EditTile,
            Action::Straighten,
            Action::Cancel,
            Action::Fill,
            Action::Remove,
            Action::MoveMode,
            Action::CloneMode,
            Action::RunMode,
            Action::RenameMap,
            Action::OwnToggle,
            Action::Generate,
            Action::GenerateDeclared,
            Action::GenerateComposed,
            Action::CycleGrid,
            Action::GroupFromSet,
            Action::PanForward,
            Action::PanBack,
            Action::PanLeft,
            Action::PanRight,
            Action::TurnViewLeft,
            Action::TurnViewRight,
            Action::PrevCandidate,
            Action::NextCandidate,
            Action::TypeId,
            Action::CycleMount,
            Action::Accept,
            Action::FoldPack,
            Action::AcceptEdges,
            Action::Rescan,
            Action::RemoveTile,
            Action::UndoTile,
            Action::RedoTile,
            Action::CellLeft,
            Action::CellRight,
            Action::CellForward,
            Action::CellBack,
            Action::LayerDown,
            Action::LayerUp,
            Action::CellSolid,
            Action::CellEdge,
            Action::CellClear,
            Action::ScanMesh,
            Action::RotateMeshX,
            Action::RotateMeshY,
            Action::RotateMeshZ,
            Action::FocusCandidates,
            Action::FocusLibrary,
            Action::CopyInfo,
            Action::SuggestLabels,
            Action::SuggestAll,
            Action::ExcludePack,
            Action::DiscardAllSuggestions,
            Action::NewToken,
            Action::PrevRig,
            Action::NextRig,
            Action::AdoptMeasured,
            Action::UndoBench,
            Action::RedoBench,
            Action::ScrubBack,
            Action::ScrubFwd,
            Action::PlayPause,
            Action::CheckAllRigs,
            Action::ToggleGhost,
            Action::CycleCamPreset,
            Action::ToggleRigs,
            Action::TurnPieceLeft,
            Action::TurnPieceRight,
            Action::TipX,
            Action::TipZ,
            Action::LiftUp,
            Action::LiftDown,
            Action::CycleTarget,
            Action::PalettePrev,
            Action::PaletteNext,
            Action::AcceptProposal,
            // The Tiles tab's verbs. `Build*` rather than `Tile*` because they name the act, not the
            // tab — dropping and turning are building whatever the strip calls the place it happens.
            Action::TileListPrev,
            Action::TileListNext,
            Action::BuildForward,
            Action::BuildBack,
            Action::BuildLeft,
            Action::BuildRight,
            Action::MemberPrev,
            Action::MemberNext,
            Action::BuildDown,
            Action::BuildUp,
            Action::BuildRung,
            Action::BuildDrop,
            Action::BuildSlot,
            Action::BuildArm,
            Action::BuildNew,
            Action::UndoBuild,
            Action::RedoBuild,
            Action::AlignForward,
            Action::AlignBack,
            Action::AlignLeft,
            Action::AlignRight,
            Action::BuildTurn,
            Action::BuildDropMember,
            Action::ClearTile,
            Action::PageEnter,
            Action::PageLeave,
            Action::TileOpen,
            Action::TilePrev,
            Action::TileNext,
            Action::CloseTile,
            Action::FocusFilter,
            Action::FocusTagFilter,
            Action::ShowErrors,
            Action::Snip,
            Action::FrameView,
            // Owner exception (2026-11-10): the hand-written action list follows the new row
            // `Action::LookAtAgentChange`, which AF-04 (#360) adds. The assertion it feeds —
            // `actions.len() == BINDINGS.len()` — is unchanged.
            Action::LookAtAgentChange,
            Action::SetRule,
            // Assumed owner exception (2026-11-22): the hand-written action list follows the new row `Action::InspectStyle`, the
            // style inspector's `Cmd+Alt+I`. The assertion it feeds — `actions.len() == BINDINGS.len()` — is unchanged.
            Action::InspectStyle,
        ];
        assert_eq!(
            actions.len(),
            BINDINGS.len(),
            "the action list and the binding table disagree — one of them gained a row alone"
        );
        // **Every row is reachable through `binding`.** A duplicate row is shadowed by `find`, which
        // returns the first match — so the count check above can pass while half the table is dead.
        for b in BINDINGS {
            assert_eq!(
                binding(b.action).action,
                b.action,
                "`{}` ({}) is in the table but `binding` does not return it",
                b.chord,
                b.does
            );
        }
        for a in actions {
            assert_eq!(
                BINDINGS.iter().filter(|b| b.action == a).count(),
                1,
                "{a:?} does not have exactly one binding"
            );
        }
    }

    /// **The key space has no collisions**: two actions may
    /// share a key only when their contexts can never be live together.
    ///
    /// This is the test whose absence let five prose censuses drift to the same wrong answer.
    #[test]
    fn the_key_space_has_no_collisions() {
        let mut clashes = Vec::new();
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in BINDINGS.iter().skip(i + 1) {
                // Two rows that ask opposite things of Shift can never both fire, so they are not a
                // collision — that is what makes `Cmd+Z` and `Shift+Cmd+Z` two bindings on one key.
                let shift_exclusive = matches!(
                    (a.needs_shift, b.needs_shift),
                    (Some(x), Some(y)) if x != y
                );
                // **And the same for the stance**, on the identical rule: two rows that can never
                // be live in the same stance can never both fire, which is what lets the arrows
                // walk a list and move a piece on one key without a handler deciding between them.
                // Asked of [`Stances`] rather than case-analysed here, so `AnyBut` — the answer
                // that says a verb belongs to the tile and not to the page hiding it — is judged by
                // the same rule the dispatcher uses.
                let stance_exclusive = !a.needs_stance.overlaps(b.needs_stance);
                if a.key == b.key
                    && a.needs_mod == b.needs_mod
                    && !shift_exclusive
                    && !stance_exclusive
                    && a.context.overlaps(b.context)
                {
                    clashes.push(format!(
                        "{:?} ({:?}, {:?}) and {:?} ({:?}, {:?}) both take `{}`",
                        a.action,
                        a.context,
                        a.needs_stance,
                        b.action,
                        b.context,
                        b.needs_stance,
                        a.chord
                    ));
                }
            }
        }
        assert!(
            clashes.is_empty(),
            "{} key collision(s):\n  {}",
            clashes.len(),
            clashes.join("\n  ")
        );
    }

    /// **One key, two jobs, and only one of them fires** — the property the whole [`Stance`] axis
    /// exists to give, asserted on the pair that motivated it.
    ///
    /// Before this, `ArrowUp` on the Tiles tab was a single action whose meaning `build::Build::placing`
    /// decided inside a handler. A test could not reach that decision without building an `App`, so
    /// the only thing standing between "walk the list" and "move the piece" was an `if` nobody could
    /// see from the key table.
    #[test]
    fn the_arrows_walk_a_list_or_move_a_piece_but_never_both() {
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(KeyCode::ArrowUp);

        let idle = Live(Context::Tiles, Stance::Idle, Holder::Tab, Rebound::NONE);
        assert!(
            just_pressed(&input, idle, Action::TileListPrev),
            "with nothing in hand, up walks the library"
        );
        assert!(
            !just_pressed(&input, idle, Action::BuildForward),
            "with nothing in hand, up must not move a piece there is none of"
        );

        let holding = Live(Context::Tiles, Stance::Holding, Holder::Tab, Rebound::NONE);
        assert!(
            just_pressed(&input, holding, Action::BuildForward),
            "with a piece in hand, up moves it"
        );
        assert!(
            !just_pressed(&input, holding, Action::TileListPrev),
            "with a piece in hand, up must not also walk the library out from under it"
        );
    }

    /// **The key list answers `what do the arrows do right now`**, which is the only question a modal
    /// grammar raises and the one the old single row could not answer.
    ///
    /// Asserted on the rendered rows rather than the bindings, because the rows are what an author
    /// reads — and the failure being fixed was a row that stayed true by being vague.
    #[test]
    fn the_tiles_key_list_changes_when_a_piece_is_picked_up() {
        let idle = badges(Context::Tiles, Stance::Idle);
        let holding = badges(Context::Tiles, Stance::Holding);

        let says = |rs: &[Badge], want: &str| rs.iter().any(|r| r.does.contains(want));

        assert!(says(&idle, "library"), "idle rows: {idle:?}");
        assert!(
            !says(&idle, "move the piece"),
            "the idle list must not offer a verb that cannot fire: {idle:?}"
        );

        assert!(
            says(&holding, "move the piece"),
            "holding rows: {holding:?}"
        );
        assert!(says(&holding, "flush"), "holding rows: {holding:?}");
        assert!(
            !says(&holding, "library"),
            "the holding list must not offer a verb that cannot fire: {holding:?}"
        );

        // **The whole arrow cluster moves the piece, and the member walk is elsewhere.**
        //
        // This asserted the opposite until 2026-08-13: up/down moved and left/right walked the
        // members. The author's report was that the arrows were not intuitive, and they were right in
        // a way the split made invisible — `step_in_view` maps a wish through the camera yaw, so on
        // an isometric view the arrows point at the four diagonals the screen shows, and offering two
        // of them while the other two did something unrelated is exactly what "not intuitive" means.
        //
        // The walk still has to exist: `Build::focus` is drawn and acted on by five verbs, and was
        // unreachable before it (reported 2026-08-12: *"how do I switch between two meshes to edit
        // its placement?"*). It is `,` and `.` now. Both halves are checked together, because an edit
        // that quietly took the arrows back would either strand the focus again or halve the
        // directions again, and the pair is what says which.
        let moving = holding
            .iter()
            .find(|r| r.does == "move the piece")
            .unwrap_or_else(|| panic!("no row for moving the piece: {holding:?}"));
        assert_eq!(
            moving.chord.split(" · ").count(),
            4,
            "all four arrows move the piece, and it reads `{}`",
            moving.chord
        );
        let walking = holding
            .iter()
            .find(|r| r.does.contains("member"))
            .unwrap_or_else(|| panic!("no row walks the members: {holding:?}"));
        assert_eq!(
            walking.chord.split(" · ").count(),
            2,
            "a prev/next pair walks the members, and it reads `{}`",
            walking.chord
        );
        assert!(
            !walking.chord.contains("left") && !walking.chord.contains("right"),
            "the walk must not take an arrow back: `{}`",
            walking.chord
        );
    }

    /// The legal collisions, asserted directly so nobody "fixes" them: `S` pans the map and the
    /// modified `S` saves; `Z` marks a lattice cell solid on the Meshes tab and the modified `Z`
    /// undoes. Different chords rather than clashes — and the second pair is what makes `Z` safe to
    /// bind at all. (It read `AimLeft` until the aim keys retired into the turn cluster, 2026-08-14;
    /// the rule it guards is the same.)
    #[test]
    fn a_bare_key_and_its_modified_chord_are_different_bindings() {
        for (bare, modified) in [
            (Action::PanBack, Action::Save),
            (Action::CellSolid, Action::Undo),
        ] {
            let bare = binding(bare);
            let modified = binding(modified);
            assert_eq!(bare.key, modified.key);
            assert!(!bare.needs_mod && modified.needs_mod);
        }
    }

    /// **The composition verb names its own key**, because it was reported missing twice while on
    /// screen.
    ///
    /// `Context::Map` is at the row ceiling the test below enforces, so `B`, `Shift+B` and `M` share
    /// one `does` and collapse into a single line. That line read `move / clone a set / keep as a
    /// composition` — three chords and three phrases paired only by position, one of which (`M`) has
    /// no relationship to the other two. An author with the overlay open asked twice how to keep a
    /// selection as a composition.
    ///
    /// **Deliberately about this row rather than a general rule**, and that is the finding. Two
    /// attempts at a lint over every collapsed row both flagged prose that is fine: `Cmd+Z,
    /// Shift+Cmd+Z / undo / redo` and `[, ] / lift / lower` pair by a convention older than this
    /// editor, and `Z, X, C, V / solid / edge / anchor / clear` is a contiguous run read as a keypad,
    /// like `W, A, S, D`. A lint that forces `Shift:` into those makes the panel worse to satisfy
    /// itself. What was actually wrong here is one unrelated key hiding in a family row.
    #[test]
    fn the_composition_verb_names_its_key_in_the_map_census() {
        // **The row that keeps a selection as a composition** — named by its action, not by a word
        // in its prose. The Map census has more than one row that mentions a composition now (the
        // picker's own row says "take the arrows to the compositions"), and a search by prose finds
        // whichever comes first in the table, which is not the row this test is about.
        let row = badges(Context::Map, Stance::Idle)
            .into_iter()
            .find(|r| r.actions.contains(&Action::GroupFromSet))
            .unwrap_or_else(|| panic!("the Map census no longer offers a composition verb at all"));
        let chord = chord_text(binding(Action::GroupFromSet));
        assert!(
            row.chord.split(" · ").any(|c| c == chord),
            "the row's chord column must list `{chord}`, and it reads `{}`",
            row.chord
        );
        assert!(
            row.does.contains(&format!("{chord}:")),
            "`{chord}` is one of {} chords on this row, so the phrase has to name it — it reads `{}`",
            row.chord.split(" · ").count(),
            row.does
        );
    }

    /// **Every context, so a tab cannot escape the ceiling by not being listed.**
    ///
    /// `Context::Tiles` was absent, exactly as `Context::Compose` had been before it — and the note
    /// below records that lesson being learned once already. A tab missing from the test that polices
    /// the tabs is a tab the policing does not reach, and the Tiles tab is the one with an author's
    /// "those keys are gross" against it.
    ///
    /// **Both stances, because both are things a reader looks at.** A list that fits only while
    /// nothing is in hand is not a list that fits.
    pub const POLICED: [Context; 6] = [
        Context::Global,
        Context::Map,
        Context::Meshes,
        Context::Tiles,
        Context::Anim,
        // **Compose was missing from both of these lists**, so the fourth tab's rows were
        // neither counted against the ceiling nor checked for surviving the collapse. A tab
        // absent from the test that polices the tabs is a tab the policing does not reach.
        Context::Compose,
    ];

    /// The ceiling is retired: a renderer of `keys::rows` that comes back is caught when the crate
    /// builds, so the test below has nothing left to check at run time.
    const _: () = assert!(
        crate::badges::RENDERS_NO_ROWS,
        "if something renders `keys::rows` again, this ceiling has to come back with it"
    );

    /// **Retired, and this is the record of why.**
    ///
    /// It capped a context at ~12 *rows* — Zheng et al. 2018 on a vocabulary of about a dozen being
    /// learnable in three ten-minute sessions — because a centred table of every chord was what an
    /// author read. That table is gone. `rows()` renders nowhere; `badges()` is what is drawn, and it
    /// is drawn **on the controls**, where ExposeHK (`10.1145/2470654.2470735`) measured 72 at once
    /// with the lowest workload of its conditions. Capping the drawn count is the wrong axis.
    ///
    /// What the ceiling actually protected is still guarded, in the two places it is now real:
    /// [`no_home_carries_more_than_it_can_show`] caps what has to be read **at one anchor** and pins
    /// the legend — the one place that *is* still a list — and [`no_context_gains_a_key`] ratchets the
    /// vocabulary itself, which is what a hand learns.
    ///
    /// It is left here as a comment rather than deleted because the number came from a paper, and a
    /// ratchet that vanishes without a reason gets reinvented at the wrong value.
    #[test]
    fn the_row_ceiling_has_no_rendering_left_to_guard() {
        // The check is a `const` above this item, so it is made when the crate is built: a
        // renderer of `keys::rows` that comes back fails the build, not this test.
    }

    /// **A collapsed row must name what each of its chords does.**
    ///
    /// # The row cap was measuring the wrong thing, and this is the other half of it
    ///
    /// `rows()` collapses adjacent bindings that share a `does`, and the test above counts the
    /// result. So the cheapest way to stay under the ceiling was never to remove a key — it was to
    /// give more keys the *same, vaguer* description, and that is what happened. `T F G H [ ]` read
    /// `"cell cursor / layer"`: six keys, two phrases, and nothing pairing them. `G / Shift+G /
    /// Cmd+G` read `"continue the layout: from the map, the kit's tokens, or its compositions"` —
    /// three chords, three sources, no mapping. Both rows were *true*. Neither could teach the tab.
    ///
    /// Goodhart, in a key table: the guard was satisfied while the thing it guarded got worse.
    ///
    /// # Why this rule and not the two that were tried
    ///
    /// `the_composition_verb_names_its_key_in_the_map_census` records two earlier attempts at a
    /// general lint, both abandoned because they flagged prose that is fine. This one does not flag
    /// any of the three cases named there — `Cmd+Z, Shift+Cmd+Z / undo / redo`, `[, ] / lift / lower`
    /// and the `Z, X, C, V` keypad run all have as many phrases as chords already.
    ///
    /// The rule is only about **slash-separated** descriptions, because a slash is what this table
    /// uses to mean "and these are the parts". A single phrase covering several chords is a family
    /// row — `W, A, S, D / pan` — and is left alone.
    ///
    /// # Two things it deliberately does not catch, so nobody reads it as more than it is
    ///
    /// **The annotation form is exempt.** `"walk the lists / Shift: x5"` is four arrows and one idea
    /// with a note about a modifier, not four ideas; `"move / Shift: clone / M: keep as a
    /// composition"` names its chords outright. Both put a `chord:` prefix on the trailing phrase,
    /// and that prefix *is* the pairing — so a phrase after the first containing a colon exempts the
    /// row. Without this the rule flags exactly the prose the two abandoned attempts flagged.
    ///
    /// **A single phrase over many chords is not checked at all**, and one such row was genuinely
    /// bad: `G / Shift+G / Cmd+G` reading *"continue the layout: from the map, the kit's tokens, or
    /// its compositions"* is one phrase, so it would pass. It was fixed by hand rather than by rule,
    /// because no mechanical test can tell `W, A, S, D / pan` from that — the difference is whether
    /// the chords do the same thing, which only a reader knows. This catches the arithmetic case;
    /// the judgement case stays a judgement.
    #[test]
    fn a_collapsed_row_names_each_of_its_chords() {
        let mut vague = Vec::new();
        for (context, stance) in POLICED
            .into_iter()
            .flat_map(|c| [(c, Stance::Idle), (c, Stance::Holding)])
        {
            for row in badges(context, stance) {
                let chords = row.chord.split(" · ").count();
                let phrases: Vec<&str> = row.does.split(" / ").collect();
                // The annotation form names its own chord; see the note above.
                if phrases.iter().skip(1).any(|p| p.contains(':')) {
                    continue;
                }
                let phrases = phrases.len();
                if chords > 1 && phrases > 1 && chords != phrases {
                    vague.push(format!(
                        "{context:?}/{stance:?}: `{}` has {chords} chords but {phrases} phrases — \
                         `{}`",
                        row.chord, row.does
                    ));
                }
            }
        }
        assert!(
            vague.is_empty(),
            "{} row(s) collapse more chords than they explain. Either name each chord, or give the \
             row one phrase that honestly covers all of them:\n  {}",
            vague.len(),
            vague.join("\n  ")
        );
    }

    /// **Every stance a context can be in.** The row tests police two because those are the two a
    /// *reader* compares; the badge tests police four, because a badge is not read — it is looked at,
    /// and an author holding the shortcut key mid-generate is looking at `Proposed`.
    ///
    /// [`Stance::ALL`] rather than a copy of it: `Stances::overlaps` decides key collisions by
    /// enumerating the same list, and two lists of the stances is exactly the drift that would let a
    /// fifth one be exclusive to the collision test and invisible to the badges.
    const STANCES: [Stance; 5] = Stance::ALL;

    /// **Nothing falls off the badge overlay.**
    ///
    /// The arithmetic half of the guarantee [`Draft::at`] makes structurally: the compiler says every
    /// binding named a home, and this says [`badges`] then hands every one of them to something that
    /// will draw it — exactly once, never twice. Without it a slip in the split would drop a verb
    /// silently, which is the failure the whole overlay exists to end.
    #[test]
    fn every_live_binding_gets_exactly_one_badge() {
        for (context, stance) in POLICED.into_iter().flat_map(|c| STANCES.map(|s| (c, s))) {
            let mut drawn: Vec<Action> = badges(context, stance)
                .into_iter()
                .flat_map(|b| b.actions)
                .collect();
            let mut live: Vec<Action> = in_context(context, stance).map(|b| b.action).collect();
            // Compared as ordered lists, not as sets: `badges` promises declaration order, and a
            // reordering would move every badge on screen at once.
            assert_eq!(
                format!("{drawn:?}"),
                format!("{live:?}"),
                "{context:?}/{stance:?}: the badges do not cover exactly what is live"
            );
            drawn.sort_by_key(|a| format!("{a:?}"));
            live.sort_by_key(|a| format!("{a:?}"));
            drawn.dedup();
            assert_eq!(
                drawn.len(),
                live.len(),
                "{context:?}/{stance:?}: a badge repeats an action"
            );
        }
    }

    /// **A badge is one place**, so the thing that draws it never has to choose between two.
    ///
    /// Guards the one extra condition [`badges`] adds to [`rows`]'s collapse. If it were dropped, a
    /// row whose bindings disagreed would silently take the first one's home and the rest would be
    /// drawn somewhere they do not act.
    #[test]
    fn a_badge_never_joins_two_homes() {
        for (context, stance) in POLICED.into_iter().flat_map(|c| STANCES.map(|s| (c, s))) {
            for badge in badges(context, stance) {
                for action in &badge.actions {
                    assert_eq!(
                        binding(*action).home,
                        badge.home,
                        "{context:?}/{stance:?}: `{}` puts {action:?} at {:?}, but its binding says \
                         {:?}",
                        badge.chord,
                        badge.home,
                        binding(*action).home
                    );
                }
            }
        }
    }

    /// **A cluster is a label, not a table** — pinned, going down only.
    ///
    /// Badges sharing a home stack at that home, and past a handful the stack stops being something
    /// you glance at and becomes the centred list this overlay replaced. The number is **measured, not
    /// chosen** — the same honesty [`no_context_gains_a_key`] states: there is no citable threshold
    /// for badges-per-anchor, and inventing one would be the mistake of measuring rows and calling it
    /// learnability. Lowering it is free; raising it belongs in a commit message.
    ///
    /// The count that *is* sourced is the total on screen, and it is not this one: ExposeHK
    /// (`10.1145/2470654.2470735`) posted **72 badges at once** and measured 99% hotkey use with the
    /// lowest workload of its conditions, because a reader locates the control they already half-know
    /// and reads the one badge on it rather than searching all of them. This caps what has to be read
    /// *in one place*, which is the number that argument does not cover.
    ///
    /// **Fifteen was what the Meshes tab owed**, and it is a number to bring *down*: every row in it
    /// is a verb with no control to sit on, so the way to shrink the legend is to give those verbs
    /// somewhere to be — not to hide them.
    ///
    /// **Sixteen since 2026-08-19, and here is the commit message this doc asks for.** `Cmd+E` opens
    /// the session journal (`chrome::Journal`), a panel that is not on screen until it is pressed —
    /// which is precisely the case `Home::Legend` exists for, and the one home it cannot be given
    /// instead is a control that does not exist yet. It arrived in the same change that deleted four
    /// per-panel problem logs, so the *screen* got quieter by more than this row costs.
    ///
    /// **Eight since 2026-08-21, and the commit message again.** The legend was drained onto
    /// readouts: the Map's piece-verbs moved to the rows that display what they change (`YAW`,
    /// `UNDER`), the tile-verbs to the TILE card and the MEMBERS list, take/drop to the piece
    /// list, save to the document's name in the chrome bar, and every tab's undo pair to its own
    /// text pane. The Tiles grid verbs followed on the same day the leaders landed: with a tile
    /// open, GRID's own line is what they walk, and with none, `badges::resolve` returns them
    /// here — which is the legend's job, not a third home. What remains is the set with no honest
    /// control: `Esc`, the journal, `Cmd+Delete`, the camera (whose anchor — the compass — stands
    /// down while `K` is held), the tool-armers whose subject is a future click, the generate row,
    /// and Map's own grid rung. Map's worst stance is the eight.
    #[test]
    fn no_home_carries_more_than_it_can_show() {
        const CAP: usize = 8;
        const LEGEND: usize = 8;
        let mut over = Vec::new();
        for (context, stance) in POLICED.into_iter().flat_map(|c| STANCES.map(|s| (c, s))) {
            // The frame's badges are on screen at the same time as the tab's, so they are counted
            // together — a home is a place on the window, not a place in a context.
            let mut live = badges(context, stance);
            if context != Context::Global {
                live.extend(badges(Context::Global, stance));
            }
            for home in ControlId::ALL.map(Home::Control) {
                let n = live.iter().filter(|b| b.home == home).count();
                if n > CAP {
                    over.push(format!("{context:?}/{stance:?} {home:?}: {n}"));
                }
            }
            // **The legend is exempt from the cap and pinned instead**, because it is the one place
            // that is *supposed* to be a list: a verb with no control and no subject has nowhere
            // better to be, and capping it would only push one back onto something it does not act
            // on. Ratchet rather than ceiling, the shape `no_context_gains_a_key` uses — measured,
            // lowerable for free, raising it a decision that belongs in a commit message.
            let legend = live.iter().filter(|b| b.home == Home::Legend).count();
            if legend > LEGEND {
                over.push(format!(
                    "{context:?}/{stance:?} legend: {legend} (pinned at {LEGEND})"
                ));
            }
        }
        assert!(
            over.is_empty(),
            "these anchors carry more badges than a glance can take ({CAP}). Move a verb, or admit \
             the anchor is two anchors:\n  {}",
            over.join("\n  ")
        );
    }

    /// **A `ControlId` nothing homes to is a word with no meaning.**
    ///
    /// The other half is `tests/every_key_has_a_home.rs`, which checks that every id is *attached* to
    /// a node by some panel. Between them: the census cannot name a control nobody marks, and no
    /// panel marks a control the census never asks for.
    #[test]
    fn every_control_id_is_named_by_a_binding() {
        for id in ControlId::ALL {
            assert!(
                BINDINGS.iter().any(|b| b.home == Home::Control(id)),
                "{id:?} is in the census's vocabulary and no binding lives there"
            );
        }
    }

    /// **The live key vocabulary can shrink and cannot grow.**
    ///
    /// The ceiling above counts *rows*, which is what a reader sees — and that is the right thing to
    /// measure for a cheat sheet. It is the wrong thing to measure for a **hand**: the fingers learn
    /// keys, not rows, and four arrows on one row are still four keys.
    ///
    /// The gap between those numbers is where this editor grew. At the time this ratchet was written
    /// the Meshes tab showed 10 rows and bound 30 keys, and its author had to hold `K` to use it.
    ///
    /// So this pins the count per context, going down only. It is deliberately **not** a cap with a
    /// principled number attached — there isn't one to cite, and inventing one would be the same
    /// mistake as measuring rows and calling it learnability. It is a ratchet: adding a key to a tab
    /// costs a deliberate edit here, and removing one is free.
    #[test]
    fn no_context_gains_a_key() {
        // (context, keys) — measured, not chosen. Lower these when a key goes; raising one is a
        // decision, and it belongs in a commit message.
        let pinned = [
            // 17 -> 18: `MainMenu`. `Cmd+O` leaves this map for the chooser, and it is Global
            // because "I am on the wrong map" is true on every tab — the state an author was in
            // when they opened the wrong kit three times in one afternoon, with no way back but
            // quitting the process. Costs a row it shares with `Save`.
            // 18 -> 16: measured 2026-08-21, not derived. The assertion is one-directional, so this
            // pin sat stale-high while the six per-panel tab keys (`MapTab` … `NextTab`) collapsed
            // into the three door-relative slots (`1`/`2`/`3`, "the kit stops being the project")
            // and `ShowErrors` arrived. Two keys of headroom nobody granted, closed on the day it
            // was noticed.
            // 17 -> 18: `SwitchDoor`, on the backquote. The Kit door and the Map door are one
            // application and one project, and there was no way to cross between them except the
            // menu: `Cmd+O`, walk a column, `Enter` — three keystrokes and a **full project
            // reload** each way, re-reading `kits.yaml`, `vocab.yaml` and `rules.yaml`, re-validating
            // 332 library descriptors and 16 compositions, and **re-measuring every GLB's triangle
            // count** from its JSON chunk. Nothing in any of that changes when the author walks from
            // one door to the other to look at the thing they just made.
            //
            // The `Ownership` table already says the project is *"reloaded when the kit is not"*;
            // this is the switching that obeys the table.
            //
            // **It is `Global` because it must work from both doors**, and `Context::Map` is only
            // live on the Map door — so a `Map` row would leave the Kit door with no way back. That
            // costs this one row in every context's budget, which is what the pin is for.
            //
            // **The backquote, and why that key.** It is the industry's cue for "the other place"
            // (`Cmd+\`` is VS Code's *toggle terminal*, `Ctrl+\`` is Blender's *toggle console*, and
            // `` ` `` is Emacs's *other window*), and it is the only free bare key that is not a
            // letter: every letter is bare-bound in some tab, and `Global` overlaps every tab.
            // 18 -> 19: `Snip`, on `Cmd+\`. **A snip is the person's gesture from either door**: a
            // crop of the Kit door is as much a snip as one of the Map door, so it is `Global`, like
            // Save. `Backslash` is bound in no context, so the chord is free everywhere it is live.
            //
            // 19 -> 24: **the nine workspaces, NV-02 (#379)**, on `Cmd`/`Ctrl`+`1` to `9`, and the
            // four `view.*` bindings they replace gone: +9 − 4 = +5. `docs/ui/vision.md` §4 makes the
            // workspace the navigation axis, so "go to Kit" and "go to Map" are nine verbs rather than
            // one `=` that walks between two doors and three bare digits that walk a strip. The owner
            // chose the chords on 2026-11-09 and that is the exception recorded on the issue.
            // Owner exception (2026-11-11): `no_context_gains_a_key` Global 19 -> 24 (+5), as the
            // issue says; `view.switch_door` and `view.panel_1` to `view.panel_3` are removed, and the
            // protected tests that pinned them are re-pinned to the workspace commands (listed in the
            // commit that did it).
            // 24 -> 25: `WorkspaceDesign`, the tenth workspace on `Cmd`/`Ctrl`+`0` (SG-05, #404).
            // Owner exception (2026-11-13): keys.rs::no_context_gains_a_key: Global 24 -> 25 (+1), the literal count following the tenth workspace
            // the issue's own decision appends; the assertion's direction is unchanged.
            // 25 -> 26: `InspectStyle`, the style inspector on `Cmd`/`Ctrl`+`Alt`+`I`, the editor's devtools for its own chrome.
            // Assumed owner exception (2026-11-22): keys.rs::no_context_gains_a_key: Global 25 -> 26 (+1), the literal count following
            // the one verb the live style sheet's plan adds; the assertion's direction is unchanged.
            (Context::Global, 26),
            // 16 -> 17: `FocusFilter`, on `Cmd+F`. **The filter box was mouse-only on every tab
            // but one.** `FocusFilter` was `Context::Tiles`, so the Map tab's PLACE palette and the
            // Rigs tab's rig list had no keyboard route to their own filter at all — and a box the
            // author cannot reach by keyboard is a box they will miss, and a click that misses it
            // falls through to the map and *edits the level*. Measured on Sanctuary's project:
            // reaching one row in a 211-descriptor palette took **~90 keystrokes** of `Shift+Down`,
            // and the walk wraps — the fence is in `KIT · FENCE` and the `town` kit's groups come
            // after it, so an over-long walk lands in the wrong kit.
            //
            // `Cmd+F` is the platform's own "find" chord, and it is free on every tab — which is
            // what makes one Global row the right shape: the tab decides *which* box, and the
            // chord is the same everywhere. A per-tab row would have cost three keys and taught
            // three chords for one idea.
            // 25 -> 26: `AcceptProposal`, the generate commit door. Bought deliberately, and it
            // costs no *row* — the four region-fills are `Stance::Idle` and this is
            // `Stance::Proposed`, so the two never share a list. See [`Stance::Proposed`].
            // 26 -> 24: measured 2026-08-21. The 26 was an increment stated on a count that was
            // never re-measured — with `AcceptProposal` in, the table holds 24 `Context::Map` rows.
            // A one-directional assert cannot catch a stale-high pin, so this one is corrected by
            // counting rather than by arithmetic on its predecessor.
            //
            // **24 -> 25: `RunMode`, on `Cmd+B`.** The run tool — drag a line and the armed piece
            // repeats along it at **its own pitch**. It is the fourth placement gesture, and the
            // other three could not be it: a flood lays a *grid*, so it cannot draw a fence that
            // turns and cannot draw one with a gap in it, and the grid's pitch is the *project's*
            // lattice rather than the piece's — Sanctuary's fence posts stand 2.032 m apart and
            // the lattice's rungs are 1.000, 0.333 and 0.111 m, so a fill lays them 3.000, 2.333
            // or 2.111 m apart, never 2.032.
            //
            // It **costs no *row*** — it shares the `B` family's `does`, so the badge shows one
            // line — but the ratchet counts *bindings*, and a family of four is four keys. So the
            // count goes up by one, deliberately, with the reason here.
            // 25 -> 28: `PickComposition`, `CompositionPrev`/`CompositionNext` and
            // `ArmComposition` — the composition picker's four rows. The Map door's picker is the
            // only way to arm a composition *on the Map door*, and it was mouse-only, which in this
            // editor is not a route: `bevy_picking` reads the mouse from the `WindowEvent` stream
            // (`bevy_picking-0.20.0/src/input.rs:153`) and the editor's own brief says the work is to
            // be done *"by the keyboard, as key strokes are faster"*. The crate's own palette test
            // drives the palette from the keyboard for the same reason.
            //
            // **Three of the four cost no new key.** `P` is free on the Map tab (it belongs to
            // Meshes and Compose, which never overlap Map), and the two arrow rows are the palette's
            // own, re-bound at `Stance::Picking` — the same two keys, meaning something different
            // while the picker has them. `Enter` is likewise free, because `AcceptProposal` holds it
            // at `Stance::Proposed` and the two stances never hold together.
            //
            // 29 -> 30: `FrameView`, on Home. It is camera state with no document change, so it has
            // no operation, and E-025 counts it unmigrated (with `LiftUp`, `Fill` and `MoveMode`, which
            // are unmigrated for their own reasons). It frames the
            // locked placement, or the whole map, through the `resolve_frame` + `apply_frame` that
            // `blueprint/frame_view` uses, and it writes no undo entry. Home is bound on the Control's
            // anchor, not the legend, which already carries eight badges.
            // **One new key, deliberately:** `P`.
            // 30 -> 31: `SetRule` (E-081), on `L`. An agent could change a rule and a person could
            // not, which the parity test refuses by name; `L` was bound in no context, and the
            // collision ratchet is what found that `K` was already taken by a `Global` Shortcuts
            // row. `L` sits on the Control anchor beside `N` (rename) and `P` (frame), which are the
            // three verbs about the whole map rather than the piece under the cursor.
            // 31 -> 32: `NoteTool` (#89, owner exception), on `Shift+N`. **Retired by #709**: the key
            // and the mode are deleted and the gesture is the select tool's modifier-click, so the
            // count is back to 32 below. The history line is kept because the ratchet's own history
            // is what a later pass reads.
            // 32 -> 33: `LookAtAgentChange`, on `Cmd+Shift+L` (AF-04, #360). The issue asks for a
            // command a person can bind, and a `Binding` is a key by construction, so it costs this
            // context one. Owner exception (2026-11-10): the count is re-pinned, and it is the only
            // assertion moved — the ratchet's direction and everything it guards are unchanged.
            (Context::Map, 32),
            // 31 -> 32: `ExcludePack`. The importer scans every `.glb` under `assets/`, which is
            // right for finding art and wrong for offering it — a labelling batch spent its tenth
            // call of 778 describing `characters/cipher_field`, a character rig that could not be
            // a tile under any circumstances. `Shift+R` says a folder is not what this kit is
            // built from; `Policy::exclude` remembers it.
            //
            // **Costs no row**: it shares `Rescan`'s, which is the same idea one step wider —
            // what this list offers. That sharing is what keeps this tab inside its twelve.
            //
            // 30 -> 31: `AcceptEdges`, the door on the geometric socket derivation (FVS-R-26).
            // Costs no row — `Accept` is `Stance::Idle` and this is `Stance::Proposed`, so the
            // two never share a list.
            //
            // 32 -> 33: `FoldPack`. Space on a collapsed pack heading did nothing on this tab —
            // it is bound in Tiles and Anim and was never bound here — so a list walked with the
            // arrows had to be opened with `Enter`, which is the reach this tab keeps trying to
            // remove. **No new key to learn**: Space already means "the obvious thing to this row"
            // on two other tabs, and it is inert off a heading by construction rather than by
            // prose, since making it a second key on `Accept` would have let Space commit a tile.
            // 32 -> 31: `DemoteTile` retired on 2026-08-20 into `RemoveTile`, which now does the
            // whole trip — out of the library, rescanned, and the cursor left on the reborn row.
            // 34 -> 32: `ApplySuggestion` and `DiscardSuggestion` retired on 2026-08-20 — a label
            // no longer waits to be confirmed, so `U` and `Y` named a state that cannot occur. The
            // number goes DOWN here, which the assertion below does not police (it catches growth);
            // stated anyway, because a count nobody updated is a count nobody can trust.
            // 33 -> 34: `FocusTagFilter`. The tag block draws the project's whole vocabulary — 55
            // chips on the shipped kit — and every one of them was a mouse target and nothing else:
            // `tiles::on_tag_chip` was their only writer, on the tab whose argument is that
            // keystrokes are faster. `/` is a **new key to learn**, which the two rows above this one
            // were each able to avoid; it is charged knowingly, because the alternative was leaving
            // the largest control in the pane keyboard-unreachable.
            // 34 -> 35: `NewToken`. `Shift+T` grows the vocabulary from the tag block — the `+`
            // chip's keyboard half. Costs no row: it shares `CellForward`'s, the same shape
            // `Shift+R`/`Shift+L` already use.
            (Context::Meshes, 32),
            // 21 -> 22: `ClearTile`. `MemberPrev`/`MemberNext` replace the X nudge rather than
            // adding to it, so the walk costs nothing here.
            // 22 -> 26: the KIT shelf (FVS: the tab could author tiles and never show them).
            // `right` opened it, `up`/`down` walked it, `right` again reopened the selected tile —
            // the four keys this next entry retires.
            // 26 -> 28: `,` and `.` for the member walk, freeing `left`/`right` so that all four
            // arrows move the piece. The author's report was that two of four directions moved it
            // and the other two did something unrelated, which on an isometric view is exactly what
            // it looks like.
            //
            // bindings, and **no new key to learn**: every one is an arrow this tab already used,
            // kept out of each other's lists by the stance. `Esc` backs out, which the tab already
            // promised ("Esc always returns to Choosing").
            // 29 -> 30: `FocusFilter`. The filter box was mouse-only; see its binding.
            // 28 -> 29: `KitLeave`. `left` at `Stance::Browsing` was unbound while the KIT shelf
            // told authors it went back — the census cannot see prose, so the lie survived until
            // somebody pressed it. Costs no row: it shares `KitOpen`'s.
            // 30 -> 30: the KIT shelf became the TILES page (2026-08-23). `KitEnter/KitPrev/
            // KitNext/KitOpen/KitLeave` retired; `PageEnter/PageLeave/TileOpen/TilePrev/TileNext`
            // took their place — the same five keys, the same context, and the drill is now the
            // page pair the author asked for (`right` into Meshes, `left` back to Tiles).
            // 30 -> 31: `CloseTile`. `C` puts the open tile down, which is a **new key to learn**
            // and the first this tab has charged since the page pair. It is charged because "no
            // tile open" was a state with no way out but opening another tile: every verb below
            // `build_keys`'s size guard returned in silence, so a tile the assembler cannot edit —
            // an `Anchored` composition captured on the Map — took the whole tab with it (the
            // 2026-09-03 review's T1 and T2). A door with one direction is what cost the row.
            //
            // Costs no *badge* row it shares: `Home::Control(ControlId::Tile)` already carries the
            // turn/remove/empty row and `N`, and three badges is well inside the eight
            // `no_home_carries_more_than_it_can_show` allows.
            (Context::Tiles, 31),
            // **11 -> 12: `ToggleRigs`, on `Cmd`/`Ctrl`+`R` (#522).** The owner's capture asks that the rig bench's list not show by
            // default and be reachable by a chord, so one key is bought: the chord that brings the list back. It costs one binding and
            // no row of its own beyond it — the panel's heading states the chord, which is where a person reads it.
            (Context::Anim, 12),
            // 7 -> 8: `RenameComposition`, on `I`. The COMPOSE tab could *read* a group in rich
            // detail and *write* a new one, and it could not change a group's **name** — which is the
            // one edit every author needs, and the one the file's own format makes trivial (one
            // line). `I` is the same key as the Meshes tab's id field, and it is the same verb: *"say
            // what this thing is called"*. The two contexts never overlap, so one key serves both
            // and no new letter is learned.
            (Context::Compose, 8),
        ];
        let mut grown = Vec::new();
        for (context, was) in pinned {
            let now = BINDINGS.iter().filter(|b| b.context == context).count();
            if now > was {
                grown.push(format!("{context:?}: {was} -> {now}"));
            }
        }
        assert!(
            grown.is_empty(),
            "a context gained keys. The row ceiling will not catch this — a row can hold six keys \
             — so state the new number here on purpose:\n  {}",
            grown.join("\n  ")
        );
    }

    /// **A rendered chord carries its modifier**, or a message names a key that does something else.
    ///
    /// `chord` returned the bare field, so `Cmd+2` printed as "2" — and the refusal that told an
    /// author to press it read as nonsense. Asserted against a binding that HAS a modifier, because
    /// that is the only case the old version got wrong.
    #[test]
    fn a_rendered_chord_includes_the_modifier() {
        let send = binding(Action::EditTile);
        assert!(send.needs_mod, "this test is about a modified binding");
        let text = chord(Action::EditTile);
        assert!(
            text.contains(MOD_NAME),
            "a chord an author is told to press has to name the modifier: got `{text}`"
        );
        assert!(
            text.ends_with(send.chord),
            "and still end in the key itself: got `{text}`"
        );
    }

    /// Four keys, one idea. The displayed list collapses them rather than repeating the word.
    ///
    /// The camera's two collapsed rows are Global, so they read the same on every tab.
    #[test]
    fn keys_that_do_one_thing_share_a_row() {
        let map = badges(Context::Map, Stance::Idle);
        let global = badges(Context::Global, Stance::Idle);
        let pan = global
            .iter()
            .find(|r| r.does == "pan")
            .unwrap_or_else(|| panic!("no pan row"));
        assert_eq!(pan.chord, "W · A · S · D");
        assert_eq!(global.iter().filter(|r| r.does == "pan").count(), 1);

        let turn = badges(Context::Global, Stance::Idle)
            .into_iter()
            .find(|r| r.does == "turn view")
            .unwrap_or_else(|| panic!("no turn row"));
        assert_eq!(turn.chord, "Q · E");

        // **The whole rotate cluster on one row.** It was two rows and two subjects — `Z, C, V`
        // aimed the brush while `R, T, Y, U` turned what was under the cursor — until the split was
        // reported from the keyboard (2026-08-14). One row now, because it is one idea: turn the
        // thing you are steering. Five chords, five phrases, which
        // `a_collapsed_row_names_each_of_its_chords` is what enforces.
        let turn_piece = map
            .iter()
            .find(|r| r.does == "turn L / turn R / tip x / tip z / straight")
            .unwrap_or_else(|| panic!("no turn row"));
        assert_eq!(turn_piece.chord, "R · T · Y · U · V");
        assert!(
            !map.iter().any(|r| r.does.starts_with("aim ")),
            "the aim row retired into the turn cluster; two rows would be two subjects again"
        );

        // **The lattice cursor is six chords and six things, and it says so.**
        //
        // They were one collapsed row — `T, F, G, H, [, ]  cell fwd / left / back / right / layer
        // down / up` — six chords paired to six phrases by counting, which is exactly what got
        // reported: *"what does t f g h open bracket, closed bracket, z x v even do."* They were
        // collapsed to fit a twelve-row ceiling on a centred table, and that table is gone; nothing
        // renders `rows` any more. One chord, one thing.
        for (action, does) in [
            (Action::CellForward, "cell forward"),
            (Action::CellLeft, "cell left"),
            (Action::CellBack, "cell back"),
            (Action::CellRight, "cell right"),
            (Action::LayerDown, "previous layer"),
            (Action::LayerUp, "next layer"),
        ] {
            let one = badges(Context::Meshes, Stance::Idle)
                .into_iter()
                .find(|r| r.actions == vec![action])
                .unwrap_or_else(|| panic!("{action:?} shares a badge with something else"));
            assert_eq!(one.does, does);
        }

        // And the three cell verbs are three chips, so each is its own badge on the button its key
        // replaces clicking.
        for (action, does) in [
            (Action::CellSolid, "solid this cell"),
            (Action::CellEdge, "edge this cell"),
            (Action::CellClear, "clear this cell"),
        ] {
            let one = badges(Context::Meshes, Stance::Idle)
                .into_iter()
                .find(|r| r.actions == vec![action])
                .unwrap_or_else(|| panic!("{action:?} shares a badge with something else"));
            assert_eq!(one.does, does);
        }

        // **The labeler's three verbs read as one row**, the shifted forms rendered as such. It was
        // five until 2026-08-20, when `U` and `Y` retired: a label applies on arrival, so "apply
        // this one" and "discard this one" named a state that no longer occurs. What is left is ask
        // about this piece, ask about everything, and abandon a walk in progress.
        let labels = badges(Context::Meshes, Stance::Idle)
            .into_iter()
            .find(|r| r.does == "suggest / all / abandon")
            .unwrap_or_else(|| panic!("no labels row"));
        assert_eq!(labels.chord, "L · Shift+L · Shift+Y");
    }

    /// **The overlay key is held, not tapped.** `pressed` must answer for it while it is down —
    /// `just_pressed` is true for one frame, which would make the list flicker rather than show.
    #[test]
    fn the_shortcuts_key_reads_as_held() {
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(binding(Action::Shortcuts).key);
        for tab in [Context::Map, Context::Meshes, Context::Anim] {
            assert!(
                pressed(
                    &input,
                    Live(tab, Stance::Idle, Holder::Tab, Rebound::NONE),
                    Action::Shortcuts
                ),
                "the shortcuts overlay must be reachable from {tab:?}"
            );
        }
        assert!(
            !pressed(
                &input,
                Live(Context::Typing, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Shortcuts
            ),
            "and must not open while a field is taking keys"
        );
    }

    /// Collapsing must not lose a binding — every one still appears in exactly one row.
    ///
    /// **Every context × every stance.** It swept five contexts at `Stance::Idle`, which is how
    /// the `Only(Holding)` member walk in `Context::Tiles` rendered as `",, ."` for weeks with a
    /// test named for exactly that defect passing (N15).
    #[test]
    fn collapsing_rows_loses_nothing() {
        for context in Context::ALL {
            for stance in Stance::ALL {
                let chords: String = badges(context, stance)
                    .iter()
                    .map(|r| r.chord.clone())
                    .collect::<Vec<_>>()
                    .join(" ");
                for b in in_context(context, stance) {
                    // Against the RENDERED chord, not the bare field: a modified binding reads as
                    // one token (`Cmd+S`), and splitting it back apart would be this test inventing
                    // a second rendering rule to disagree with `chord_text`.
                    //
                    // Split on whitespace only: with ` · ` as the separator, splitting on `','`
                    // would tear a chord that IS a comma back apart — the bug this exists to catch.
                    let want = chord_text(b);
                    assert!(
                        chords.split_whitespace().any(|c| c == want),
                        "{:?}'s chord `{want}` vanished when rows collapsed in {context:?} at \
                         {stance:?}",
                        b.action
                    );
                }
            }
        }
    }

    /// **The lookup actually resolves.** Everything above tests the table; this tests the function
    /// the systems call, which is where a refactor can quietly break every key at once.
    ///
    /// It used to press `Tab` and the digits, because those were the tab keys. There are no tab keys
    /// — a door shows one thing and is chosen on the way in — so it presses two surviving `Global`
    /// bindings instead. What it is checking has not changed: that a pressed key reaches its own
    /// action and no other.
    #[test]
    fn pressing_a_bound_key_fires_its_action() {
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(KeyCode::KeyK);
        assert!(
            just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Shortcuts
            ),
            "K did not fire Shortcuts"
        );
        assert!(
            !just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Cancel
            ),
            "K fired an unrelated action"
        );

        let mut input = ButtonInput::<KeyCode>::default();
        input.press(KeyCode::Escape);
        assert!(
            just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Cancel
            ),
            "Escape did not fire Cancel"
        );
    }

    /// **The bug that put six descriptors in `library.yaml`.** While a field owns the keyboard, no
    /// census action may fire — including `Enter`, which is both "commit this token" and "add to
    /// library". Asserted over the WHOLE census rather than the one binding that hurt, because the
    /// next one to hurt will be a different row.
    #[test]
    fn no_action_fires_while_a_field_is_taking_keys() {
        let mut input = ButtonInput::<KeyCode>::default();
        for b in BINDINGS {
            input.press(b.key);
        }
        for k in MOD_KEYS {
            input.press(k);
        }
        for b in BINDINGS {
            assert!(
                !just_pressed(
                    &input,
                    Live(Context::Typing, Stance::Idle, Holder::Tab, Rebound::NONE),
                    b.action
                ),
                "{:?} fired while a text field owned the keyboard",
                b.action
            );
            assert!(
                !pressed(
                    &input,
                    Live(Context::Typing, Stance::Idle, Holder::Tab, Rebound::NONE),
                    b.action
                ),
                "{:?} read as held while a text field owned the keyboard",
                b.action
            );
        }
    }

    /// **The filter box keeps its own tab's list walks and suppresses everything else.**
    ///
    /// [`Holder::Filter`] is the one deliberate hole in the focus guard: while a filter box owns the
    /// keyboard, the rows it narrows must keep walking. Asserted over the WHOLE census, the same
    /// shape as [`no_action_fires_while_a_field_is_taking_keys`] — exactly the bindings that called
    /// [`Draft::also_filtered`] fire, and nothing else does, so a row added later without the opt-in
    /// is a dead key while filtering and this test names it.
    ///
    /// # It used to name no tab, and asserted the cross-tab multi-fire AS the contract
    ///
    /// `want` was `b.while_filtering && stance_ok(..)`, with the holder living in `Live.0` where the
    /// tab used to be. So at `Stance::Idle` one `ArrowUp` was *expected* to fire `PalettePrev` (Map),
    /// `PrevCandidate` (Meshes) **and** `TileListPrev` (Tiles) together — and `tiles::move_selection`
    /// is gated on nothing but the screen, so filtering the Map palette really did walk the Meshes
    /// list. The tab is named on every rung now, once per tab, which is what makes the assertion the
    /// contract rather than a description of the bug.
    #[test]
    fn only_the_list_walks_fire_while_a_filter_box_holds_the_keys() {
        let mut input = ButtonInput::<KeyCode>::default();
        for b in BINDINGS {
            input.press(b.key);
        }
        // The walks are bare keys, so the modifier must be UP for them to pass `allowed` — the
        // Typing census above presses MOD_KEYS because it asserts nothing fires either way; here
        // the flagged rows must actually fire, so the modifier stays out of it.
        for tab in [
            Context::Map,
            Context::Meshes,
            Context::Tiles,
            Context::Anim,
            Context::Compose,
        ] {
            for b in BINDINGS {
                let live = Live(tab, Stance::Idle, Holder::Filter, Rebound::NONE);
                let fires = just_pressed(&input, live, b.action);
                // Three axes, all still live while filtering: the opt-in, the tab, and the stance. A
                // walk bound at another stance (the Tiles page's pair is `Stance::Browsing`) is
                // correctly quiet at Idle, and a walk belonging to another tab is correctly quiet
                // here — only the *context gate* loosened, and only for its own tab.
                let want =
                    b.while_filtering && b.context.overlaps(tab) && stance_ok(b, Stance::Idle);
                assert_eq!(
                    fires,
                    want,
                    "{:?} {} while a filter box owned the keyboard on {tab:?} — a row that did not \
                     call `Draft::also_filtered` must stay suppressed, a walk that did must stay \
                     live, and neither may reach across tabs",
                    b.action,
                    if want { "must fire" } else { "must not fire" }
                );
            }
        }
        // The stance survives: the Tiles page's walk is bound at `Stance::Browsing`, and a holder
        // that blanked the stance to Idle would kill exactly the walk it exists to keep. Same shape
        // as the loop above, but with the arrow pressed fresh (the loop's press set is cleared so
        // `just_pressed` sees a real transition) and the Browsing stance.
        let mut walked = ButtonInput::<KeyCode>::default();
        walked.press(KeyCode::ArrowUp);
        assert!(
            just_pressed(
                &walked,
                Live(Context::Tiles, Stance::Browsing, Holder::Filter, Rebound::NONE),
                Action::TilePrev
            ),
            "the Tiles page walk must fire while its filter box is open, at its own stance"
        );
        assert!(
            !just_pressed(
                &walked,
                Live(Context::Tiles, Stance::Idle, Holder::Filter, Rebound::NONE),
                Action::TilePrev
            ),
            "and the same key must not fire at Idle — the stance axis still applies while filtering"
        );
        assert!(
            !just_pressed(
                &walked,
                Live(Context::Map, Stance::Browsing, Holder::Filter, Rebound::NONE),
                Action::TilePrev
            ),
            "and it must not fire from the MAP's filter box — a list walk is one pane's fact, and \
             `tiles::move_selection` is gated on nothing but the screen"
        );
    }

    /// **The open journal answers to three keys and nothing else.**
    ///
    /// While the panel is up it owns the keyboard, and the exemption is exactly the rows that called
    /// [`Draft::also_journal`]. Asserted over the WHOLE census, so a row added later without the
    /// opt-in is quiet while the journal is up — and, more to the point, a row added WITH it is a
    /// deliberate decision rather than a leak.
    ///
    /// This is what stopped one `Esc` closing the journal *and* peeling a map layer *and* leaving the
    /// Tiles page *and* discarding an edge proposal: four consumers of one `Context::Global` row.
    #[test]
    fn only_the_journal_s_own_keys_fire_while_the_journal_is_up() {
        let mut input = ButtonInput::<KeyCode>::default();
        for b in BINDINGS {
            input.press(b.key);
        }
        // `ShowErrors` and `CopyInfo` are modified rows and `Cancel` is bare, so no single modifier
        // state fires all three — which is why `want` carries `b.needs_mod` and the bare `Esc` is
        // asserted separately below.
        for k in MOD_KEYS {
            input.press(k);
        }
        for b in BINDINGS {
            let live = Live(Context::Map, Stance::Idle, Holder::Journal, Rebound::NONE);
            let fires = just_pressed(&input, live, b.action);
            let want = b.while_journal && b.needs_mod && stance_ok(b, Stance::Idle);
            assert_eq!(
                fires,
                want,
                "{:?} must {}fire while the journal owned the keyboard",
                b.action,
                if want { "" } else { "not " }
            );
        }
        let mut esc = ButtonInput::<KeyCode>::default();
        esc.press(KeyCode::Escape);
        assert!(
            just_pressed(
                &esc,
                Live(Context::Map, Stance::Idle, Holder::Journal, Rebound::NONE),
                Action::Cancel
            ),
            "`Esc` is the key that closes the journal — it must reach `notice::dismiss`"
        );
    }

    /// **Every pane with a filter box keeps its own list walking.**
    ///
    /// The census census: `crate::filter::Pane::walk` names the rows each box's list answers to, and
    /// every one of them must have called [`Draft::also_filtered`]. Two facts have to agree and
    /// neither can see the other — one is a fact about a pane, the other a flag on a binding — so
    /// nothing but a test can hold them together.
    ///
    /// This is exactly the check that was missing. Four panes spawn a box; the first three had the
    /// exemption and `Pane::Rigs` did not, so clicking the Rigs box killed the rig walk — a dead key
    /// with nothing on screen to say why, shipped, and invisible to every other test in this module
    /// because they all iterate `BINDINGS` and `BINDINGS` had nothing to say about panes.
    #[test]
    fn every_filtered_pane_keeps_its_own_walk() {
        let mut missing: Vec<String> = Vec::new();
        for pane in crate::filter::Pane::ALL {
            for action in pane.walk() {
                if !binding(*action).while_filtering {
                    missing.push(format!("{pane:?}'s {action:?}"));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "these list walks go dead the moment their own filter box takes the keyboard, because \
             the row never called `Draft::also_filtered`: {}",
            missing.join(", ")
        );
        // Anti-vacuity: `Pane::Tags` narrows a grid and names no walk, so an empty table would pass
        // the loop above in silence.
        let named = crate::filter::Pane::ALL
            .into_iter()
            .map(|p| p.walk().len())
            .sum::<usize>();
        assert!(
            named >= 8,
            "only {named} walk row(s) are claimed by a pane; three panes walk lists and one of them \
             serves two tabs, so the table has stopped describing the editor"
        );
    }

    /// A modified chord fires only with the modifier, and the bare key only without — `S` pans and
    /// the modified `S` saves. Driven through `MOD_KEYS` rather than a named `ControlLeft`, so the
    /// test proves the binding the BUILD reads instead of the one this file was first written for.
    #[test]
    fn modified_chords_and_bare_keys_do_not_shadow_each_other() {
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(KeyCode::KeyS);
        assert!(just_pressed(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::PanBack
        ));
        assert!(
            !just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Save
            ),
            "bare S must not save"
        );

        // A FRESH input, not `clear()`: `clear` keeps the pressed state, so pressing an
        // already-held key never re-registers as just-pressed and the assertion below would fail for
        // a reason that has nothing to do with the chord.
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(MOD_KEYS[0]);
        input.press(KeyCode::KeyS);
        assert!(
            just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Save
            ),
            "{MOD_NAME}+S must save"
        );
        assert!(
            !just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::PanBack
            ),
            "{MOD_NAME}+S must not also pan"
        );
    }

    /// **The chord that made undo look broken.** `Cmd+Z` on a Mac had been checked against Ctrl, so
    /// it did nothing at all — a flood fill could not be taken back and the undo stack looked empty.
    ///
    /// Both halves of the `Z` pair are still asserted, on the Meshes tab, which is where the bare
    /// letter now lives: `Z` marks a lattice cell solid and `Cmd+Z` steps that tab's history. On the
    /// Map the bare letter is free — it aimed the brush until the aim keys retired into the turn
    /// cluster (2026-08-14) — and a modifier check that is wrong there is exactly as silent as it
    /// ever was, which is why the Map half is asserted too.
    #[test]
    fn the_platform_modifier_undoes_and_the_bare_key_does_not() {
        let mut input = ButtonInput::<KeyCode>::default();
        input.press(MOD_KEYS[0]);
        input.press(KeyCode::KeyZ);
        assert!(
            just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Undo
            ),
            "{MOD_NAME}+Z must undo"
        );
        assert!(
            !just_pressed(
                &input,
                Live(Context::Meshes, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::CellSolid
            ),
            "{MOD_NAME}+Z must not also mark a cell solid"
        );

        let mut input = ButtonInput::<KeyCode>::default();
        input.press(KeyCode::KeyZ);
        assert!(
            just_pressed(
                &input,
                Live(Context::Meshes, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::CellSolid
            ),
            "bare Z must mark the lattice cell solid"
        );
        assert!(
            !just_pressed(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::Undo
            ),
            "bare Z must not undo"
        );
    }

    /// **Three sources on one key, and none of them shadows another.**
    ///
    /// `G` is bound three times — bare, Shift, and the platform modifier — and the dispatcher runs all
    /// three checks in a row with no `return` between them. That is only safe because `just_pressed`
    /// requires the modifier state to match *exactly*, so this is the assertion the dispatcher's lack
    /// of ordering rests on. Written when the third arm landed; the pairwise tests above cover other
    /// keys but say nothing about a triple.
    #[test]
    fn the_three_generate_sources_do_not_shadow_each_other() {
        let cases = [
            (vec![], Action::Generate, "bare G"),
            (vec![SHIFT_KEYS[0]], Action::GenerateDeclared, "Shift+G"),
            (vec![MOD_KEYS[0]], Action::GenerateComposed, "modified G"),
        ];
        for (mods, wanted, name) in cases {
            // A fresh input each time: `clear()` keeps the pressed state, so a key already held never
            // registers as just-pressed again.
            let mut input = ButtonInput::<KeyCode>::default();
            for m in &mods {
                input.press(*m);
            }
            input.press(KeyCode::KeyG);
            for other in [
                Action::Generate,
                Action::GenerateDeclared,
                Action::GenerateComposed,
            ] {
                let fired =
                    just_pressed(&input, Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE), other);
                assert_eq!(
                    fired,
                    other == wanted,
                    "{name} must fire {wanted:?} and nothing else, but {other:?} answered {fired}"
                );
            }
        }
    }

    /// **The four region-fills share one row, and the row pairs each chord with its source.**
    ///
    /// The collapse is what keeps the Map context inside the ceiling
    /// `no_context_gains_a_key` enforces — they collapse only while they
    /// are adjacent and carry the same `does`, so this pins both.
    ///
    /// **The second assertion is the one that was missing.** The row used to read *"continue the
    /// layout: from the map, the kit's tokens, or its compositions"* against three chords, and this
    /// test was satisfied: three chords, one row, all present. What it could not see is that a reader
    /// had no way to tell which chord took which source — the count was right and the row taught
    /// nothing. Counting the slash-separated phrases against the chords is what makes that a failure.
    #[test]
    fn the_region_fills_collapse_into_one_row_that_names_each_source() {
        let rows = badges(Context::Map, Stance::Idle);
        let fills: Vec<&Badge> = rows
            .iter()
            .filter(|r| r.chord.split(" · ").any(|c| c.ends_with('G')))
            .collect();
        assert_eq!(fills.len(), 1, "four bindings, one row: {fills:?}");
        let chords: Vec<&str> = fills[0].chord.split(" · ").collect();
        assert_eq!(chords.len(), 4, "all four chords are on it: {:?}", fills[0]);
        assert!(chords.contains(&"F"), "{chords:?}");
        assert!(chords.contains(&"G"), "{chords:?}");
        assert!(chords.iter().any(|c| c.starts_with("Shift")), "{chords:?}");
        assert!(chords.iter().any(|c| c.starts_with(MOD_NAME)), "{chords:?}");

        // One phrase per chord, so the pairing is readable off the row.
        let phrases = fills[0].does.split(" / ").count();
        assert_eq!(
            phrases,
            chords.len(),
            "a collapsed row must name what each of its chords does — `{}` has {} chords and {} \
             phrases",
            fills[0].does,
            chords.len(),
            phrases
        );
    }

    /// Every binding can be rendered next to the thing it does, which is the whole point of carrying
    /// the label in the census — see the module note on Cockburn et al. 2014.
    #[test]
    fn every_binding_states_itself() {
        for b in BINDINGS {
            assert!(!b.chord.is_empty(), "{:?} has no chord label", b.action);
            assert!(
                !b.does.is_empty(),
                "{:?} does not say what it does",
                b.action
            );
            assert!(
                b.chord.len() <= 8,
                "{:?}'s chord `{}` is too long for a key column",
                b.action,
                b.chord
            );
        }
    }
    /// **A tap is one step, exactly as it was.** The repeat must not change the thing every author
    /// already does — a press fires immediately, and nothing else fires until the key is held past
    /// the interval.
    #[test]
    fn a_press_fires_at_once_and_then_waits() {
        let mut input = ButtonInput::<KeyCode>::default();
        let mut repeat = Repeat::default();
        input.press(binding(Action::TurnPieceRight).key);

        assert!(
            repeating(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::TurnPieceRight,
                &mut repeat,
                0.0
            ),
            "the press itself must fire without waiting on a timer"
        );

        // Held, but `just_pressed` no longer reports it — this is what a second frame looks like.
        input.clear();
        input.press(binding(Action::TurnPieceRight).key);
        input.clear_just_pressed(binding(Action::TurnPieceRight).key);
        // Just under the interval, in ten equal steps: nothing more may fire.
        let step = REPEAT_SECS / 10.0;
        let mut fired = 0;
        for _ in 0..9 {
            if repeating(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::TurnPieceRight,
                &mut repeat,
                step,
            ) {
                fired += 1;
            }
        }
        assert_eq!(
            fired, 0,
            "9/10 of the {REPEAT_SECS} s interval must not fire"
        );

        // Switching it fires exactly once.
        assert!(repeating(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            step * 2.0
        ));
        assert!(!repeating(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            0.0
        ));
    }

    /// The floor is faster than the opening interval, or the ramp has nothing to ramp down to. A
    /// constant, so it is checked when the crate is built rather than when the test runs.
    const _: () = assert!(
        REPEAT_FAST_SECS < REPEAT_SECS,
        "the floor must be faster than the opening interval, or there is no ramp"
    );

    /// **The ramp runs from [`REPEAT_SECS`] to [`REPEAT_FAST_SECS`] and never turns back.**
    ///
    /// The behavioural test below can only ever measure the curve through sixty frames of
    /// integration; this reads it directly, so "acceleration is switched on" is pinned exactly
    /// rather than statistically.
    #[test]
    fn the_ramp_only_ever_speeds_up() {
        // Approximate, because the lerp lands a float ULP off its endpoint (0.030000001 vs 0.03)
        // and pinning that would be pinning f32 rounding rather than the curve.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(
            near(interval_after(0.0), REPEAT_SECS),
            "a fresh hold starts at the slow end, not {}",
            interval_after(0.0)
        );
        assert!(
            near(interval_after(REPEAT_RAMP_SECS), REPEAT_FAST_SECS),
            "the ramp must actually reach the floor, not {}",
            interval_after(REPEAT_RAMP_SECS)
        );
        assert!(
            near(interval_after(REPEAT_RAMP_SECS * 10.0), REPEAT_FAST_SECS),
            "past the ramp it is flat, never faster, not {}",
            interval_after(REPEAT_RAMP_SECS * 10.0)
        );
        // Monotone, and strictly so inside the ramp.
        let mut prev = interval_after(0.0);
        for i in 1..=100 {
            let now = interval_after(REPEAT_RAMP_SECS * i as f32 / 100.0);
            assert!(
                now <= prev,
                "the interval grew at step {i}: {prev} -> {now}"
            );
            prev = now;
        }
    }

    /// **A held key speeds up, and a released one forgets it had.**
    ///
    /// Two properties rather than a rate, because the rate is now a function of time and pinning a
    /// count would pin the tuning — the three constants are explicitly by-feel. What must not
    /// change without somebody meaning it is that holding accelerates, and that letting go resets,
    /// which is the whole reason acceleration is safe to have on keys that also nudge one step.
    #[test]
    fn holding_accelerates_and_releasing_forgets() {
        let key = binding(Action::TurnPieceLeft).key;
        let live = Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE);
        let mut input = ButtonInput::<KeyCode>::default();
        let mut repeat = Repeat::default();

        // Count fires over one second of holding, split into two half-seconds.
        input.press(key);
        assert!(
            repeating(&input, live, Action::TurnPieceLeft, &mut repeat, 0.0),
            "the press itself always fires"
        );
        input.clear_just_pressed(key);
        let mut half = [0usize; 2];
        for frame in 0..60 {
            if repeating(&input, live, Action::TurnPieceLeft, &mut repeat, 1.0 / 60.0) {
                half[usize::from(frame >= 30)] += 1;
            }
        }
        // **Twice, not merely more.** `half[1] > half[0]` was the first version of this line and it
        // was vacuous: with acceleration switched off entirely the halves come out 4 and 5, because
        // the first interval is spent before any repeat lands. Measured with the ramp on it is 6 and
        // 14, so the doubling is what actually distinguishes the two — found by turning
        // REPEAT_FAST_SECS up to REPEAT_SECS and watching the test stay green.
        assert!(
            half[1] >= half[0] * 2,
            "holding must accelerate: {} fires in the first half-second, {} in the second — a flat \
             cadence gives roughly equal halves",
            half[0],
            half[1]
        );

        // The floor is a floor — a second half-second cannot exceed what REPEAT_FAST_SECS allows.
        let ceiling = (0.5 / REPEAT_FAST_SECS).ceil() as usize + 1;
        assert!(
            half[1] <= ceiling,
            "{} fires in half a second is past the {REPEAT_FAST_SECS}s floor (max {ceiling})",
            half[1]
        );

        // **Release, press again: back to the slow end.** Without this, a fast hold would leave the
        // next tap running at traversal speed.
        input.release(key);
        repeating(&input, live, Action::TurnPieceLeft, &mut repeat, 1.0 / 60.0);
        input.clear_just_released(key);
        input.press(key);
        assert!(repeating(
            &input,
            live,
            Action::TurnPieceLeft,
            &mut repeat,
            0.0
        ));
        input.clear_just_pressed(key);
        let mut after = 0usize;
        for _ in 0..30 {
            if repeating(&input, live, Action::TurnPieceLeft, &mut repeat, 1.0 / 60.0) {
                after += 1;
            }
        }
        assert!(
            after <= half[0] + 1,
            "a fresh press fired {after} times in half a second — it inherited the previous \
             hold's ramp instead of starting at REPEAT_SECS ({} from cold)",
            half[0]
        );
    }

    /// Releasing forgets the countdown, so the next tap is immediate rather than owing the remainder
    /// of an interval nobody is waiting through.
    #[test]
    fn releasing_resets_the_countdown() {
        let mut input = ButtonInput::<KeyCode>::default();
        let mut repeat = Repeat::default();
        let key = binding(Action::TurnPieceRight).key;

        input.press(key);
        assert!(repeating(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            0.0
        ));
        input.clear_just_pressed(key);
        // Part of the way to the next repeat, then let go.
        repeating(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            REPEAT_SECS * 0.8,
        );
        input.release(key);
        assert!(!repeating(
            &input,
            Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            0.0
        ));

        input.clear();
        input.press(key);
        assert!(
            repeating(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::TurnPieceRight,
                &mut repeat,
                0.0
            ),
            "a fresh press fires at once, not after the remainder of an interval"
        );
    }

    /// **A key held across a tab change does not resume.** Otherwise switching tabs with a finger
    /// down would fire an action in a context the author never pressed it in — the same class of
    /// defect `Phase` exists for.
    #[test]
    fn a_key_held_into_a_new_context_waits_for_a_fresh_press() {
        let mut input = ButtonInput::<KeyCode>::default();
        let mut repeat = Repeat::default();
        let key = binding(Action::TurnPieceRight).key;

        // Held down while the Tiles tab owns the keyboard: nothing accrues.
        input.press(key);
        input.clear_just_pressed(key);
        assert!(!repeating(
            &input,
            Live(Context::Meshes, Stance::Idle, Holder::Tab, Rebound::NONE),
            Action::TurnPieceRight,
            &mut repeat,
            5.0
        ));

        // Now the Map tab is live and the key is still down, but was never pressed here.
        assert!(
            !repeating(
                &input,
                Live(Context::Map, Stance::Idle, Holder::Tab, Rebound::NONE),
                Action::TurnPieceRight,
                &mut repeat,
                5.0
            ),
            "a key that was already down must not start repeating on a context change"
        );
    }
}
