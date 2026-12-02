//! **Notes for agents: the data, its file beside the map, and the rules that keep it honest.**
//!
//! A person marks tiles or placed meshes with a note; an agent lists the open ones, does the work
//! through ordinary operations and resolves the note. This module is the engine-free half of that:
//! what a note is, where it is written, and the four changes a note can undergo. The operations
//! that make those changes undoable and reachable from the UI and MCP are built on top of it.
//!
//! # Where it lives
//!
//! One file per map, **beside the map**: `maps/town.map.yaml` has `maps/town.notes.yaml`. It is
//! written through [`crate::save::save_atomic`] like the map is, and its extension is `ron`,
//! so a [`crate::live::FileWatch`] over the project already sees it change and a running game or
//! editor reloads it with the rest.
//!
//! # What a note keeps
//!
//! An id (`n1`, `n2`, … never reused: a resolved note stays on record, so its id is spoken for),
//! its anchors (each a subject — a placement id, a cell, a world rectangle or a style area — with a
//! role, Change or Like), its text, and its state. Resolving records the ids of the operations the
//! agent ran and one line of what changed, so a resolved note answers "what was done about this".
//!
//! # A Like anchor is read, not written
//!
//! A person pointing at two things ("make this match that") needs to say which is to change and which
//! is the model. [`Role::Like`] is the model: an agent working the note may not write an anchor of
//! that role, and [`Notes::fence`] refuses a change that would (10.1145/3706598.3713822, Code Shaping:
//! arrows in sketches were read two ways, and a quarter of the sketches needed rework).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

/// The file format's version, written first so a later change can be migrated.
///
/// **2 since #705**: a note's targets became typed [`Anchor`]s, each with a [`Role`]. The reader is
/// strict (it refuses another version rather than guessing). A version-1 file is migrated, not read
/// here: `bevy_blueprint_migrate`'s `convert_notes` gives each old `target` a [`Role::Change`] and writes
/// the current shape, so a project written by an older release still opens.
pub const NOTES_VERSION: u32 = 2;

/// **The kind of thing an anchor points at** (#725, NS-21), without the thing itself.
///
/// A note says *this piece*, *this cell*, *this ground*; an agent asking "which operations apply to what I was
/// given" needs the kind alone. `Subject` carries the id or the rectangle and cannot be compared to a prefix
/// table; this is the key that table is indexed by.
///
/// **One variant per `Subject` variant, named after it**, so a new subject kind is a compile error in every
/// `match` here rather than a silently unmapped anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    /// A placed mesh ([`Subject::Placement`]).
    Placement,
    /// A tile ([`Subject::Cell`]).
    Cell,
    /// A rectangle of ground ([`Subject::Region`]).
    Region,
    /// A style area of the design tree ([`Subject::StyleArea`]).
    StyleArea,
    /// A library piece, which is what a Kit row shows ([`Subject::LibraryPiece`]).
    ///
    /// **Spelled `library_piece` in the file**, the same reason `style_area` is: `rename_all` lowercases a
    /// variant's whole name, and a snake_case key is what the tool schema and the docs say.
    LibraryPiece,
}

impl AnchorKind {
    /// **The kind a subject is**, which is the anchor's answer without its id.
    pub fn of(subject: &Subject) -> AnchorKind {
        match subject {
            Subject::Placement(_) => AnchorKind::Placement,
            Subject::Cell(..) => AnchorKind::Cell,
            Subject::Region { .. } => AnchorKind::Region,
            Subject::StyleArea(_) => AnchorKind::StyleArea,
            Subject::LibraryPiece(_) => AnchorKind::LibraryPiece,
        }
    }

    /// **The word a caller writes**, which is the variant's name in the file's own spelling: `placement`,
    /// `cell`, `region`, `style_area`. It is what `blueprint_list_operations kind=` and a brief's rows take.
    pub fn id(self) -> &'static str {
        match self {
            AnchorKind::Placement => "placement",
            AnchorKind::Cell => "cell",
            AnchorKind::Region => "region",
            AnchorKind::StyleArea => "style_area",
            AnchorKind::LibraryPiece => "library_piece",
        }
    }

    /// The kind a caller's word names, or `None` for a word that is not one of the four.
    pub fn named(word: &str) -> Option<AnchorKind> {
        AnchorKind::ALL.into_iter()
            .find(|k| k.id() == word)
    }

    /// **Every kind, in the order a refusal lists them.**
    ///
    /// **`of` is the authority, and it is an exhaustive match with no `_` arm**: a `Subject` variant added later
    /// fails to compile there rather than being classed as some other kind. `ALL` is the list a refusal prints and
    /// a test walks, and `every_kind_is_in_all_and_round_trips_through_its_word` in
    /// `operations_fit_what_was_pointed_at` holds it to `of`: every variant's `of` is a member of `ALL`, and every
    /// member's `id` names it back (#725 review, item 4).
    pub const ALL: [AnchorKind; 5] = [
        AnchorKind::Placement,
        AnchorKind::Cell,
        AnchorKind::Region,
        AnchorKind::StyleArea,
        AnchorKind::LibraryPiece,
    ];
}

/// **What an anchor points at.**
///
/// A person points at a placed piece, a tile, a rectangle of ground or a style area. The subject is
/// *one* of these, because a note names each of them the way the map names it: a placement by its
/// id, a cell by its coordinates, a region by its world rectangle, an area by the folder its design
/// tree gives it.
///
/// **No anchor for a volume carve or an editor UI node**, deliberately (the issue's Critic): a carve
/// has no id to name it by, and a UI role path does not resolve back to a node. Lights are
/// placements already, so they need no variant of their own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    /// A placed mesh, by [`crate::map::Placed::id`]. **An id inside this project's map files, not a
    /// value of another file's kind**, so it carries no `x-dark-factory-ref`.
    Placement(String),
    /// A tile, by grid cell.
    Cell(i32, i32),
    /// **A rectangle of ground**, `[x0, z0, x1, z1]` in map metres: a drag on the ground, or a snip's
    /// rectangle. Not the cells it covers — a drag is in metres, and the cells a rectangle covers
    /// depend on the lattice it was drawn over.
    Region { rect: [f32; 4] },
    /// **A style area of the map's design tree**, by the area's folder path relative to the project
    /// root (`design/levels/yard/areas/docks`), which is what `blueprint_model::design` names it by.
    ///
    /// **Named `style_area` in the file**, not the variant's own `stylearea`: `rename_all` lowercases a
    /// variant's whole name, and a snake_case key is what the tool schema, the bundle and the docs say.
    #[serde(rename = "style_area")]
    StyleArea(String),
    /// **A library piece, by the id the library names it by**, as [`crate::library::Library::get`] does.
    ///
    /// This is what a **Kit row shows** (#732): the shelf lists the pieces a kit can place, and a person
    /// pointing at one is pointing at the piece's own definition — its mesh, its width, its description —
    /// and not at any one placement of it. Adding `LibraryPiece` left every other variant untouched, so the
    /// notes file's `version` stays 2; an older build meets the key and refuses the file by name rather
    /// than guessing, which `docs/guide/data-files.md` records.
    #[serde(rename = "library_piece")]
    LibraryPiece(String),
}

/// **What the person wants done with an anchor.**
///
/// One pointer used to be enough because a note named one thing; with two, an arrow between them
/// says nothing about which end is the model and which is to change. Code Shaping measured the cost:
/// arrows in people's sketches "were used inconsistently, sometimes indicating context and other
/// times denoting targets of changes", and 23.2% of sketches needed rework (10.1145/3706598.3713822).
///
/// - [`Role::Change`] — the thing to act on, and the only ground an agent working the note may write.
/// - [`Role::Like`] — the model the person is matching. It is read, never written: changing it changes
///   the thing the person asked to match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Change,
    Like,
}

/// **One thing a note points at, and what to do with it** (#705): the subject and its role.
///
/// The pair, not a subject with a flag on the note, because a note has *several* anchors and each may
/// be either: "make this match that" is two anchors of the same note with different roles, and a
/// role on the note could say only one of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub subject: Subject,
    pub role: Role,
}

impl Anchor {
    pub fn change(subject: Subject) -> Anchor {
        Anchor { subject, role: Role::Change }
    }

    /// This anchor in words, for a status line or a refusal: the role first, so a reader hears whether
    /// the thing is to be changed or matched before hearing which thing it is.
    pub fn said(&self) -> String {
        let what = match &self.subject {
            Subject::Placement(p) => format!("placement {p}"),
            Subject::Cell(x, z) => format!("cell ({x},{z})"),
            Subject::Region { rect } => format!("region [{}, {}, {}, {}]", rect[0], rect[1], rect[2], rect[3]),
            Subject::StyleArea(a) => format!("style area {a}"),
            Subject::LibraryPiece(p) => format!("library piece {p}"),
        };
        match self.role {
            Role::Change => format!("change {what}"),
            Role::Like => format!("like {what}"),
        }
    }
}

impl Subject {
    /// The map-space rectangle `[x0, z0, x1, z1]` in metres this subject covers, in cells for a cell and
    /// in its own metres for a region. A style area's rectangle is its `area.yaml`'s, which this crate
    /// reads through [`crate::design::areas_of_level`], so it has none here; a placement has none
    /// because the caller frames it by id.
    pub fn rect(&self) -> Option<[f32; 4]> {
        match self {
            Subject::Cell(x, z) => {
                let t = crate::grid::TILE;
                let (x0, z0) = (*x as f32 * t, *z as f32 * t);
                Some([x0, z0, x0 + t, z0 + t])
            }
            Subject::Region { rect } => Some(*rect),
            // A library piece is a definition in the kit, not ground: it stands nowhere until it is placed.
            Subject::StyleArea(_) | Subject::Placement(_) | Subject::LibraryPiece(_) => None,
        }
    }

    /// The placement id this subject names, when it names one.
    pub fn placement(&self) -> Option<&str> {
        match self {
            Subject::Placement(p) => Some(p),
            _ => None,
        }
    }

    /// **The library piece id this subject names**, when it names one (#732), which is what the fence holds
    /// an agent's library write against.
    pub fn library_piece(&self) -> Option<&str> {
        match self {
            Subject::LibraryPiece(p) => Some(p),
            _ => None,
        }
    }
}

/// Where a note stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum State {
    /// Written by a person and not yet sent: no agent sees it, the sign stands on the map.
    Draft,
    Open,
    /// An agent holds a lease on it (#91). The lease runs to `until` (seconds since the Unix epoch) and
    /// is renewed while the agent works; one not renewed in time expires and the note is `Open` again.
    Claimed { by: String, until: u64 },
    /// Worked. `ops` names the operations the agent ran; `summary` is one line of what changed.
    Resolved {
        ops: Vec<String>,
        summary: String,
        /// What the agent assumed where the note did not say (#92). Empty for a note resolved by hand.
        #[serde(default)]
        assumptions: Vec<String>,
        /// Capture paths of the area before the work and after it (#92); empty for a note resolved by hand.
        #[serde(default)]
        captures: Vec<String>,
    },
    /// The person reviewed the work and kept it (#93): archived, its sign gone. Carries the record
    /// [`State::Resolved`] held, so Cmd+Z on Keep brings the note back to done with nothing lost.
    Kept {
        ops: Vec<String>,
        summary: String,
        #[serde(default)]
        assumptions: Vec<String>,
        #[serde(default)]
        captures: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub id: String,
    pub anchors: Vec<Anchor>,
    pub text: String,
    pub state: State,
    /// Where the person drew it and what stood there; `None` for a note made from targets alone.
    #[serde(default)]
    pub site: Option<Site>,
    /// **The picture of the region the person snipped, relative to the map file** (#710): set when the
    /// note was made by a snip, `None` for one made by a pick. The path is where the PNG went, so an
    /// agent reads it from the note and needs no second tool to find it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// What happened to this note, oldest first. Append-only: an edit keeps the text it replaced.
    #[serde(default)]
    pub history: Vec<Event>,
    /// The person said "decide these yourself": the holder may not ask about open choices (a wall
    /// height, a colour), it states what it assumed in its resolution. The fence is unchanged, so a
    /// change that would need the person's answer is refused rather than asked about (E-070).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
}

/// One thing that happened to a note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// Seconds since the Unix epoch.
    pub at: u64,
    /// Who did it: `person` for the editor's own user.
    pub by: String,
    pub what: What,
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum What {
    Written,
    /// The text was changed; `old` is the text it replaced.
    Edited { old: String },
    /// **The anchors were changed** (#705): what the note points at, or what role each thing has.
    Anchored,
    /// **A picture was attached to the note, or taken away** (#710).
    Pictured,
    /// A draft was sent, so an agent may now claim it.
    Sent,
    /// An agent took the lease, to `until`.
    Claimed { until: u64 },
    /// The holder renewed the lease, to `until`.
    Renewed { until: u64 },
    /// The holder, or the person, gave the note back.
    Released,
    /// The lease ran out unrenewed, so the note went back to the queue.
    Expired,
    /// The holder asked the person something before going on (#92). `candidates` are the changes it
    /// offers as answers, each already tried in a scratch copy of the project (UX-14, #745); empty
    /// for a plain question, and for every question asked before candidates existed.
    Asked {
        question: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        candidates: Vec<Candidate>,
    },
    /// The person answered the latest question.
    Answered { answer: String },
    /// The holder resolved the note.
    Resolved,
    /// The person kept the work: the note is archived (#93).
    Kept,
    /// The person took Keep back (Cmd+Z): the note is done again, awaiting review.
    Unkept,
    /// The person undid the note's work as one step; the note is open again with its history intact.
    WorkUndone,
    /// **The person stopped the note's work where it stood** (#707), keeping what was already done.
    ///
    /// Unlike [`What::Released`] — the agent handing the note back, or a lease let go — a stop ends
    /// the note: the work done so far is kept for review, and the next write the stopped agent makes
    /// under this note is refused (Horvitz 1999, 10.1145/302979.303030: an agent should end its work
    /// cleanly, at a word from the person, rather than keep acting).
    Stopped,
    /// **The person widened the note to pieces it did not point at** (#713), naming them.
    ///
    /// The answer to a fence refusal that named things outside: each becomes a Change anchor and the
    /// note's ground grows to where they stand, so the same write lands on the next try.
    Widened { pieces: Vec<String> },
    /// **The holder said what the turn would touch, when it claimed the note** (#714, NS-19): the
    /// write set and up to [`STATEMENTS_MAX`] statements of what the result will hold.
    Declared { declaration: Declaration },
    /// **The note was resolved, and the editor measured the turn against its declaration** (#714): the
    /// placements the turn wrote under the note, and everything in them the claim did not name. Its
    /// `touched` and `undeclared` are the measurement; `writes` and `statements` are the claim's own,
    /// kept so the record says both halves in one event.
    Measured { declaration: Declaration },
}

/// **How many candidates one question may offer**, not counting candidate zero, "leave as is" (UX-14,
/// #745). Three is the number the research measured: suggestion acceptance was 0.55 with one
/// suggestion and 0.74 with three (Dang et al. 2023, 10.1145/3544548.3580969), and a card past three
/// rows is a list to read rather than a choice to make.
pub const CANDIDATES_MAX: usize = 3;

/// **One operation of a candidate**, as `blueprint/operation_apply` names it (UX-14, #745).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CandidateOp {
    /// The operation's registered name.
    pub operation: String,
    /// Its parameters, exactly as they would be applied.
    #[serde(default)]
    pub parameters: serde_json::Value,
}

/// **One change a question offers, and what trying it in a scratch copy showed** (UX-14, #745).
///
/// The operations are the whole candidate: picking it runs exactly this list, in this order, as one
/// undo step. `pieces` and `placements` are the trial's measurement of the map rows the list would
/// add, remove or move — the editor wrote them while it tried the list, and the card shows them so
/// the person chooses between results, not between descriptions. Candidate zero, leaving the map as
/// it is, is not stored: it is always there and is no list.
///
/// Choosing from alternatives is easier than instructing: BlenderAlchemy's loss of the ability to
/// revert a hypothesis made the result diverge from the text description over several edits
/// (Huang et al. 2024, 10.48550/arXiv.2404.17672), and showing design alternatives reduced the burden
/// of prompting (Choi et al. 2025, 10.1145/3706598.3713502).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    /// What the card calls it.
    pub label: String,
    /// The operations a pick commits, oldest first.
    pub operations: Vec<CandidateOp>,
    /// How many map rows the trial changed: the larger of the rows it removed or moved and the rows it
    /// added, which is the count the fence keeps for a write (a replacement of one by two is two).
    #[serde(default)]
    pub pieces: usize,
    /// The placements the trial touched, by id.
    #[serde(default)]
    pub placements: Vec<String>,
}

/// **What a claim says the turn will touch, kept so it can be held against what it did** (#714, NS-19).
///
/// The claim is the one moment an agent knows what it means to do and has done nothing yet, so it is
/// where the declaration is made; the resolve is the one moment the turn is over, so it is where the
/// measurement is taken. **Nothing is refused for going undeclared**: the fence already refuses ground
/// the person never gave, and a write refused for being unannounced would be a second fence with a
/// second rule. This is the quieter account — *said* beside *done* — kept for the card and the turn's
/// questions. Research: feedforward of the inferred action raised commits by 32.4% (Yen et al. 2025,
/// 10.1145/3706598.3713822: *"After viewing the interpretation, participants pressed the 'Commit'
/// button 32.4% more frequently in the third stage compared to that in the second."*), and a turn is
/// one unit to compare against (Masson et al. 2023, 10.1145/3613904.3642462: *"if the user selects five
/// elements and applies a prompt to them all at once, then this whole interaction is considered as one
/// revertible operation"*).
///
/// # It lives in the history, and the history is additive
///
/// **Not a field of [`Note`]** (which eight protected `Note { .. }` literals construct whole), so a
/// declaration and its measurement are two [`What`] events of the note's own append-only record. That
/// is the shape change the history now carries: an older build reading this file meets `what: !Declared`
/// and says so by name — the file's version is unchanged because every variant added to [`What`] before
/// it (Stopped, Widened) landed the same way, and `docs/guide/data-files.md` records the policy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    /// The placements the claim said it expected to touch, by id as the map names them. Empty for a
    /// claim that declared none, which is every claim made before #714.
    #[serde(default)]
    pub writes: Vec<String>,
    /// **What the finished result will hold**, in the agent's own words, at most [`STATEMENTS_MAX`].
    /// Each becomes one `noul` the after-edit runner asks of the turn.
    #[serde(default)]
    pub statements: Vec<String>,
    /// The placements the turn wrote under this note, measured by the editor from the log's stamped
    /// lines when the note is resolved. Empty until then, and for a note nobody claimed with a write set.
    #[serde(default)]
    pub touched: Vec<String>,
    /// **What it touched that it did not say it would**: `touched` minus `writes`, by id. Never a
    /// refusal, and never empty of meaning: a piece here is one the person did not know was coming.
    #[serde(default)]
    pub undeclared: Vec<String>,
}

/// **How many declarative statements one claim may carry** (#714). Two statements are a shape and a
/// material; three is the whole of a small change, and past that a claim is a second note.
pub const STATEMENTS_MAX: usize = 3;

/// **How many placements one claim may declare it will touch**, in ids (#714). The note's brief promises
/// an answer that does not grow with the map, and a declaration is written into that answer, so it is
/// bounded like every other list there: a work area is a handful of cells plus a margin, and a claim
/// naming more pieces than this is a claim about a room, which is a note the person should widen rather
/// than a list the brief should carry. Stated in ids, and refused rather than cut, so a claim never
/// means less than it said.
pub const WRITES_MAX: usize = 24;

/// **The longest one declarative statement may be**, in characters (#714). A statement becomes one
/// question of the turn, and [`crate::notes`]'s sibling question wording refuses a line past 240 (a
/// paragraph is not a yes/no); a statement is held to the shorter bound here so the claim's own refusal
/// names it rather than the turn record skipping it later. Refused, never trimmed: a question about
/// half of what was declared is not about what was declared.
pub const STATEMENT_CHARS_MAX: usize = 200;

impl Declaration {
    /// What this declaration says in one line, for a receipt: the write set and the statements, both
    /// counted when long, so a claim of forty pieces is one number and not forty ids.
    pub fn said(&self) -> String {
        let writes = match self.writes.len() {
            0 => "no write set".to_owned(),
            1..=3 => format!("touch {}", self.writes.join(", ")),
            n => format!("touch {n} placements"),
        };
        // **The count only**: the card draws every statement on its own behind this line, so naming one
        // here would print it twice (#714 review, item 3's test caught it).
        match self.statements.len() {
            0 => writes,
            1 => format!("{writes}, 1 statement"),
            n => format!("{writes}, {n} statements"),
        }
    }

    /// **Whether this declaration may be made on note `id`**, and why not: it must say something (a
    /// write set or a statement), it may carry at most [`WRITES_MAX`] placements and [`STATEMENTS_MAX`]
    /// statements, and no statement may be blank or past [`STATEMENT_CHARS_MAX`]. Checked by the claim
    /// *before* it takes the lease and by [`Notes::declare`] for a caller that writes one directly, so
    /// the two doors refuse the same declaration in the same words.
    ///
    /// **Every limit is a constant with its unit in the name**, and each is refused rather than cut:
    /// the declaration is what the card draws and what the turn asks, so a shortened one would be a
    /// promise nobody made (and the brief's byte bound, which the declaration is written into, needs the
    /// bound to be real rather than hoped for).
    pub fn validate(&self, id: &str) -> Result<(), String> {
        if self.writes.is_empty() && self.statements.is_empty() {
            return Err(format!("notes: {id}'s claim names neither a write set nor a statement, so there is nothing to declare"));
        }
        if self.writes.len() > WRITES_MAX {
            return Err(format!(
                "notes: {id}'s claim says it will touch {} placements, and a claim names at most {WRITES_MAX}; \
                 a change that broad is a note the person should widen, not a write set. Nothing was changed.",
                self.writes.len()
            ));
        }
        if self.statements.len() > STATEMENTS_MAX {
            return Err(format!(
                "notes: {id}'s claim carries {} statements, and a claim carries at most {STATEMENTS_MAX}",
                self.statements.len()
            ));
        }
        for (at, statement) in self.statements.iter().enumerate() {
            if statement.trim().is_empty() {
                return Err(format!("notes: {id}'s statement {} is empty, so it says nothing to check", at + 1));
            }
            let length = statement.chars().count();
            if length > STATEMENT_CHARS_MAX {
                return Err(format!(
                    "notes: {id}'s statement {} is {length} characters, and a statement is at most \
                     {STATEMENT_CHARS_MAX}; it is never trimmed, because a question about half of it is not \
                     about what was declared. Nothing was changed.",
                    at + 1
                ));
            }
        }
        Ok(())
    }

    /// Whether this declaration says nothing: a claim with neither a write set nor a statement, which
    /// is written to the note's history not at all.
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.statements.is_empty()
    }

    /// **The measurement of a turn's work against the declaration**: `touched` in the order the log
    /// made them, and everything in it the declaration did not name.
    ///
    /// A declaration with no write set measures nothing as undeclared: a turn that promised nothing
    /// cannot break a promise, and a claim that named no write set says nothing about where its work
    /// would land.
    pub fn measured(&self, touched: Vec<String>) -> Declaration {
        let undeclared = if self.writes.is_empty() {
            Vec::new()
        } else {
            touched.iter().filter(|id| !self.writes.contains(id)).cloned().collect()
        };
        Declaration { writes: self.writes.clone(), statements: self.statements.clone(), touched, undeclared }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Note {
    /// Appends to the history, by the editor's own user.
    fn log(&mut self, what: What) {
        self.log_at(now(), "person", what);
    }

    fn log_at(&mut self, at: u64, by: &str, what: What) {
        self.history.push(Event { at, by: by.to_owned(), what });
    }
}

/// The place a note was written about, as it was when written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Site {
    /// Inclusive cell rectangle `(min_x, min_z, max_x, max_z)`.
    pub cells: (i32, i32, i32, i32),
    /// World bounds `(min_x, min_z, max_x, max_z)` in metres.
    pub world: (f32, f32, f32, f32),
    /// Ids of the placements inside the area when the note was written.
    pub pieces: Vec<String>,
    /// Cells around the area an agent may also touch.
    pub margin: i32,
    /// Camera when written: `(x, y, z, yaw, pitch)`.
    pub camera: (f32, f32, f32, f32, f32),
}

/// An agent works a note within one cell of its area.
/// The statuses a filter may name, in the order the panel cycles them.
pub const STATUSES: [&str; 3] = ["draft", "sent", "done"];

pub const DEFAULT_MARGIN: i32 = 1;

/// More pieces than this in one note's work must be asked about first (#92).
pub const LARGE_CHANGE: usize = 10;

/// **What a stopped note's result says**: the person's word, in the note's own record, so a reviewer
/// reads why the work ends where it does rather than mistaking it for the agent's completion.
pub const STOPPED_BY_THE_PERSON: &str = "stopped by the person";

/// What an agent's change would do, for [`Notes::fence`].
///
/// **`PartialEq` and not `Eq`** (#711): a carve's box is a float rectangle, and it is compared whole
/// on purpose — the fence asks "did this call write that entry", and the answer is the file's own
/// numbers, not a rounded restatement of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    /// Inclusive cell rectangle the change touches; `None` for one that touches no ground.
    pub cells: Option<(i32, i32, i32, i32)>,
    /// **Every placement id the change adds, removes or moves.** A [`Role::Like`] anchor naming one of
    /// these is the model the person is matching, so the change is refused: moving the model breaks the
    /// thing it was going to be matched against.
    pub placements: Vec<String>,
    /// How many pieces it adds, removes or moves.
    pub pieces: usize,
    /// **The library pieces it writes**, by id (#732): the `id` a `piece_*` or `label_*` change records
    /// its state with — the operations `ops::families` names for `library_piece`, which is the same list
    /// the fence asks. A note that points at a library piece admits a write to it and refuses a write to
    /// any other, so this is the library half of the same account `cells` and `placements` keep for the map.
    pub library_pieces: Vec<String>,
    /// Ids of pieces it removes that a person placed (the operation log's author says so).
    pub person_placed: Vec<String>,
    /// What the note asks for that the kit cannot supply, when the agent found something.
    pub needs_unmapped: Option<String>,
    /// **The world box of every carve the change wrote**, `[x0, y0, z0, x1, y1, z1]` in map metres
    /// (#711). A carve changes no map row and no terrain cell, so its ground is measured from the
    /// volume file the trial wrote. A carve that reaches outside the note's area plus its margin is one
    /// the person did not give the agent.
    pub carves: Vec<[f32; 6]>,
    /// **The pieces the change touches that stand beyond the note's reach** (#713), by id and cell.
    ///
    /// A refusal that named only the cell rectangle left the agent nothing to point at: a person
    /// widens a note to *things*, and the things are pieces. Measured by the editor, which is the only
    /// place that holds both the map and the note.
    pub outside: Vec<Outside>,
}

/// **One piece a change touches that the note does not reach** (#713): what the fence names, and what
/// the person may widen the note to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    pub id: String,
    /// The piece's own cell, for a reader that has no map in hand.
    pub cell: (i32, i32),
}

/// **How many of a refusal's outside pieces are named by id**, the rest counted. A stamp or a run can
/// put forty pieces past the note, and forty ids in one sentence is the agent's context and the status
/// line spent on names nobody reads to the end; the count is the fact, and the ids are the example.
/// The number is [`LARGE_CHANGE`], the size at which a change already has to be asked about.
pub const OUTSIDE_NAMED: usize = LARGE_CHANGE;

/// **The outside pieces as one sentence names them**: each id, up to [`OUTSIDE_NAMED`], then the count
/// of the rest. A list that fits is the whole list, so a refusal about one piece reads as one name.
fn named(outside: &[Outside]) -> String {
    let shown: Vec<&str> = outside.iter().take(OUTSIDE_NAMED).map(|o| o.id.as_str()).collect();
    let rest = outside.len().saturating_sub(shown.len());
    if rest == 0 {
        shown.join(", ")
    } else {
        format!("{} and {rest} more", shown.join(", "))
    }
}

/// What the holder records when it resolves a note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolution {
    pub summary: String,
    pub assumptions: Vec<String>,
    pub ops: Vec<String>,
    /// `[before, after]` capture paths.
    pub captures: Vec<String>,
}

/// What one logged operation touched: the placement ids and the grid cells, read from the operation
/// log by the editor (#93). Engine-free, so the review rule is provable here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Footprint {
    /// The operation's id, as the log names it.
    pub op: String,
    pub placements: Vec<String>,
    pub cells: Vec<(i32, i32)>,
    /// **The library pieces the operation wrote**, by id (#732), read from the `library:<id>` rows of
    /// the line's own declared footprint (#737) — the same declaration the undo guard reads. A note's
    /// work on a piece blocks a later change to the same piece, which the placement and cell lists
    /// cannot see: a `piece_set_width` names no placement at all.
    pub library_pieces: Vec<String>,
}

impl Footprint {
    fn shares_with(&self, other: &Footprint) -> Option<String> {
        if let Some(p) = self.placements.iter().find(|p| other.placements.contains(p)) {
            return Some(format!("placement {p}"));
        }
        // **A library piece shares with a library change and nothing else** (#732): a placement's own
        // `after["id"]` is a placement id, so its `pieces` is empty by construction (the footprint asks
        // the registry), and the two lists are never mistaken for each other.
        if let Some(p) = self.library_pieces.iter().find(|p| other.library_pieces.contains(p)) {
            return Some(format!("library piece {p}"));
        }
        self.cells.iter().find(|c| other.cells.contains(c)).map(|(x, z)| format!("cell ({x},{z})"))
    }
}

/// The first later operation that depends on the work of `note_ops`: one that touched a placement id
/// or a cell they touched (#93's "depends on"). `later` is every operation logged after the note's
/// first one that is not one of the note's own. Returns `(later op id, what it shares)`.
pub fn undo_blocker(note_ops: &[Footprint], later: &[Footprint]) -> Option<(String, String)> {
    later
        .iter()
        .filter(|l| !note_ops.iter().any(|n| n.op == l.op))
        .find_map(|l| note_ops.iter().find_map(|n| l.shares_with(n)).map(|s| (l.op.clone(), s)))
}

impl Site {
    /// The cell rectangle an agent may work: the area grown by the margin.
    pub fn reach(&self) -> (i32, i32, i32, i32) {
        let (a, b, c, d) = self.cells;
        (a - self.margin, b - self.margin, c + self.margin, d + self.margin)
    }
}

impl Note {
    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    /// The agent holding the lease, if any.
    pub fn holder(&self) -> Option<&str> {
        match &self.state {
            State::Claimed { by, .. } => Some(by),
            _ => None,
        }
    }

    /// When this note was sent, for send order: the time of its last `Sent` event.
    fn sent_at(&self) -> u64 {
        self.history.iter().rev().find(|e| e.what == What::Sent).map_or(0, |e| e.at)
    }

    /// The anchors whose role is [`Role::Change`]: the only ones an agent working the note may write.
    pub fn change_anchors(&self) -> impl Iterator<Item = &Anchor> {
        self.anchors.iter().filter(|a| a.role == Role::Change)
    }

    /// The anchors whose role is [`Role::Like`]: the model the person is matching, which no agent
    /// write may touch.
    pub fn like_anchors(&self) -> impl Iterator<Item = &Anchor> {
        self.anchors.iter().filter(|a| a.role == Role::Like)
    }

    /// The map-space rectangle `[x0, z0, x1, z1]` in metres an agent may work: the drawn area grown
    /// by its margin, else the [`Role::Change`] anchors' own ground, grown by the default margin.
    /// `None` for a note whose Change anchors are placements only, which claim no ground.
    ///
    /// **Only Change anchors**, because `reach_rect` is the work area: a Like anchor is the model, and
    /// the ground it stands on is read, not written.
    pub fn reach_rect(&self) -> Option<[f32; 4]> {
        let t = crate::grid::TILE;
        if let Some(s) = &self.site {
            let (a, b, c, d) = s.reach();
            return Some([a as f32 * t, b as f32 * t, (c + 1) as f32 * t, (d + 1) as f32 * t]);
        }
        let m = DEFAULT_MARGIN as f32 * t;
        self.change_frame_rect().map(|r| [r[0] - m, r[1] - m, r[2] + m, r[3] + m])
    }

    fn require_holder(&self, id: &str, by: &str, did: &str) -> Result<(), String> {
        match self.holder() {
            Some(h) if h == by => Ok(()),
            Some(h) => Err(format!("notes: {id} is claimed by {h}, not {by}, so it was not {did}")),
            None => Err(format!("notes: {id} is not claimed by {by}, so it was not {did}")),
        }
    }

    /// The question the person has not answered yet, if one stands.
    pub fn pending_question(&self) -> Option<&str> {
        self.history
            .iter()
            .rev()
            .find_map(|e| match &e.what {
                What::Asked { question, .. } => Some(Some(question.as_str())),
                What::Answered { .. } => Some(None),
                _ => None,
            })
            .flatten()
    }

    /// **The changes the standing question offers** (UX-14, #745), empty when none stands or the
    /// question offered none. Candidate zero, leaving things as they are, is not in the list.
    pub fn pending_candidates(&self) -> &[Candidate] {
        self.history
            .iter()
            .rev()
            .find_map(|e| match &e.what {
                What::Asked { candidates, .. } => Some(candidates.as_slice()),
                What::Answered { .. } => Some(&[][..]),
                _ => None,
            })
            .unwrap_or(&[])
    }

    /// Whether the person has answered a question since the agent last claimed the note.
    fn answered_since_claim(&self) -> bool {
        let claim = self.history.iter().rposition(|e| matches!(e.what, What::Claimed { .. })).unwrap_or(0);
        self.history[claim..].iter().any(|e| matches!(e.what, What::Answered { .. }))
    }

    /// The inclusive cell rectangle the person marked: where it was drawn, else the ground the Change
    /// anchors cover — a cell's tile, or a region's own rectangle in cells.
    pub fn area_cells(&self) -> Option<(i32, i32, i32, i32)> {
        if let Some(s) = &self.site {
            return Some(s.cells);
        }
        let t = crate::grid::TILE;
        let cell = |v: f32| (v / t).floor() as i32;
        self.change_anchors()
            .filter_map(|a| match a.subject {
                Subject::Cell(x, z) => Some((x, z, x, z)),
                Subject::Region { rect } => {
                    Some((cell(rect[0]), cell(rect[1]), cell(rect[2]).max(cell(rect[0])), cell(rect[3]).max(cell(rect[1]))))
                }
                _ => None,
            })
            .fold(None, |r: Option<(i32, i32, i32, i32)>, c| {
                Some(r.map_or(c, |r| (r.0.min(c.0), r.1.min(c.1), r.2.max(c.2), r.3.max(c.3))))
            })
    }

    /// [`Note::area_cells`] grown by the margin: the ground an agent may work.
    pub fn reach_cells(&self) -> Option<(i32, i32, i32, i32)> {
        let m = self.site.as_ref().map_or(DEFAULT_MARGIN, |s| s.margin);
        self.area_cells().map(|(a, b, c, d)| (a - m, b - m, c + m, d + m))
    }

    pub fn is_draft(&self) -> bool {
        self.state == State::Draft
    }

    /// The word the Notes panel shows and filters by. The set grows as agents claim, ask and are
    /// reviewed (#91–#93); today a note is a draft, sent, or done.
    pub fn status(&self) -> &'static str {
        match self.state {
            State::Draft => "draft",
            State::Open => "sent",
            State::Claimed { .. } => "claimed",
            State::Resolved { .. } => "done",
            State::Kept { .. } => "kept",
        }
    }

    /// The map-space rectangle `[x0, z0, x1, z1]` in metres a camera should frame to show this
    /// note: where it was drawn, else every anchor's own ground, Change and Like alike. `None` when
    /// it names placements only, which the caller frames by id.
    pub fn frame_rect(&self) -> Option<[f32; 4]> {
        if let Some(s) = &self.site {
            return Some([s.world.0, s.world.1, s.world.2, s.world.3]);
        }
        self.anchors.iter().filter_map(|a| a.subject.rect()).fold(None, |r: Option<[f32; 4]>, r2| {
            Some(r.map_or(r2, |r| [r[0].min(r2[0]), r[1].min(r2[1]), r[2].max(r2[2]), r[3].max(r2[3])]))
        })
    }

    /// [`Note::frame_rect`] over the [`Role::Change`] anchors only: the ground the note asks an agent
    /// to work.
    fn change_frame_rect(&self) -> Option<[f32; 4]> {
        self.change_anchors().filter_map(|a| a.subject.rect()).fold(None, |r: Option<[f32; 4]>, r2| {
            Some(r.map_or(r2, |r| [r[0].min(r2[0]), r[1].min(r2[1]), r[2].max(r2[2]), r[3].max(r2[3])]))
        })
    }

    /// A sign stands over it: a draft or an open note, not a resolved one.
    pub fn stands(&self) -> bool {
        !matches!(self.state, State::Resolved { .. } | State::Kept { .. })
    }

    /// **The declaration the note is being worked under now**, with the measurement once the turn is
    /// over (#714, NS-19): the newest [`What::Measured`] if the note is resolved, else the newest
    /// [`What::Declared`]. `None` for a note whose claim declared nothing, and for one worked with no
    /// declaration at all.
    ///
    /// **The search stops at the newest [`What::Claimed`]**: a lease begun with no declaration starts a
    /// turn that promised nothing, so it must not inherit the statement a previous agent declared before
    /// the note was reopened (`note_undo_work` sends it again) or another one worked it. Reading past the
    /// claim would ask the new turn the old turn's sentence, which is a question about work nobody
    /// promised.
    ///
    /// **The measurement is still read over the whole history**: it is written by the resolve, which
    /// can follow a claim at any point, and the note is done when it lands, so it is this note's account
    /// and not an earlier turn's.
    pub fn declaration(&self) -> Option<Declaration> {
        // **Both searches stop at the newest claim** (#714 review, item 5b): a claim that declared nothing
        // starts a turn that promised nothing, and the measurement belongs to the turn that promised —
        // so neither the previous turn's statement nor its `touched` is this turn's.
        let in_this_turn = || {
            self.history
                .iter()
                .rev()
                .take_while(|e| !matches!(e.what, What::Claimed { .. }))
        };
        let measured = in_this_turn().find_map(|e| match &e.what {
            What::Measured { declaration } => Some(declaration.clone()),
            _ => None,
        });
        if measured.is_some() {
            return measured;
        }
        in_this_turn().find_map(|e| match &e.what {
            What::Declared { declaration } => Some(declaration.clone()),
            _ => None,
        })
    }

}

/// Every note of one map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Notes {
    pub version: u32,
    pub notes: Vec<Note>,
    /// How long an agent's lease on a note lasts before it must renew, in seconds. A project setting:
    /// edit the file and the next claim uses it.
    #[serde(default = "default_lease")]
    pub lease_secs: u64,
}

/// Five minutes.
pub const DEFAULT_LEASE_SECS: u64 = 300;

fn default_lease() -> u64 {
    DEFAULT_LEASE_SECS
}

impl Default for Notes {
    fn default() -> Self {
        Notes { version: NOTES_VERSION, notes: Vec::new(), lease_secs: DEFAULT_LEASE_SECS }
    }
}

/// The notes file that belongs to a map file: `town.map.yaml` → `town.notes.yaml`, in the same
/// directory. A map path that does not end `.map.yaml` gets `.notes.yaml` appended to its stem.
pub fn path_for_map(map_path: &Path) -> PathBuf {
    let name = map_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = name
        .strip_suffix(crate::map::MAP_SUFFIX)
        .or_else(|| name.strip_suffix(".yaml"))
        .unwrap_or(&name);
    map_path.with_file_name(format!("{stem}.notes.yaml"))
}

impl Notes {
    pub fn parse(text: &str) -> Result<Notes, String> {
        let notes: Notes =
            crate::yaml::from_str(text, "notes").map_err(|p| format!("notes: parse: {}", p.line()))?;
        if notes.version != NOTES_VERSION {
            return Err(format!(
                "notes: version {} is not the {NOTES_VERSION} this build reads",
                notes.version
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for n in &notes.notes {
            if !seen.insert(n.id.as_str()) {
                return Err(format!("notes: id {} appears twice", n.id));
            }
        }
        Ok(notes)
    }

    /// **The file as the one YAML writer writes it**, which ends with a newline already.
    pub fn to_yaml(&self) -> Result<String, String> {
        crate::yaml::to_string(self).map_err(|p| format!("notes: {}", p.line()))
    }

    /// Reads the notes file; a file that is not there is no notes, not an error.
    pub fn load(path: &Path) -> Result<Notes, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Notes::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Notes::default()),
            Err(e) => Err(format!("notes: {}: {e}", path.display())),
        }
    }

    /// Writes the notes file atomically. No notes and no file writes nothing, so a map that never
    /// had a note never grows one.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if self.notes.is_empty() && !path.exists() {
            return Ok(());
        }
        crate::yaml::save(path, &self.to_yaml()?)
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// The notes an agent still has to work, in the order they were left.
    /// Every note, newest first (ids are never reused, so file order is writing order), or only
    /// those whose [`Note::status`] is `status`. Resolved notes are listed like any other.
    pub fn listing(&self, status: Option<&str>) -> Vec<&Note> {
        self.notes.iter().rev().filter(|n| status.is_none_or(|s| n.status() == s)).collect()
    }

    pub fn open(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|n| n.is_open())
    }

    pub fn resolved(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|n| !n.stands())
    }

    fn next_id(&self) -> String {
        let top = self
            .notes
            .iter()
            .filter_map(|n| n.id.strip_prefix('n')?.parse::<u64>().ok())
            .max()
            .unwrap_or(0);
        format!("n{}", top + 1)
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Note, String> {
        self.notes.iter_mut().find(|n| n.id == id).ok_or_else(|| format!("notes: no note {id}"))
    }

    /// Leaves a note. A note needs an anchor and some text.
    pub fn add(&mut self, anchors: Vec<Anchor>, text: &str) -> Result<String, String> {
        if anchors.is_empty() {
            return Err("notes: a note needs at least one anchor".to_owned());
        }
        if text.trim().is_empty() {
            return Err("notes: a note needs some text".to_owned());
        }
        let id = self.next_id();
        self.notes.push(Note { id: id.clone(), anchors, text: text.to_owned(),
            state: State::Open,
            site: None,
            picture: None,
            history: Vec::new(),
            auto: false,
        });
        self.get_mut(&id)?.log(What::Written);
        Ok(id)
    }

    /// **Leaves a draft note on anchors, recording the ground they cover** — the one way a note is made,
    /// so a drag, a Shift-click, a menu item and an agent's call differ only in the anchors they name
    /// (#705).
    ///
    /// `Site::pieces` is the placements inside the area the [`Role::Change`] anchors cover; when it holds
    /// none they are the Change anchors' own placements. `Site::cells` and `Site::world` are
    /// [`Note::area_cells`] and the `rect` around it, so the sign over the note and the ground an agent
    /// may work are the same rectangle. **A note whose every anchor is [`Role::Like`] gets no `Site`**: it
    /// is all model, and it asks for no work.
    pub fn add_on(
        &mut self,
        map: &crate::map::Map,
        anchors: Vec<Anchor>,
        camera: (f32, f32, f32, f32, f32),
        text: &str,
    ) -> Result<String, String> {
        // **A placement anchor must name a piece the map holds**, refused before anything is written:
        // a note left on an id the map does not have would be a note nobody can work, and the old
        // `add_pieces` refused it. [`Notes::dangling`] is the later question — a note that outlived the
        // piece it marked — and is a report, not a load error.
        for anchor in &anchors {
            let Some(piece) = anchor.subject.placement() else { continue };
            if !map.placements.iter().any(|p| p.id == piece) {
                return Err(format!("notes: the map has no placement {piece}, so the note was not left"));
            }
        }
        let cell = |v: f32| (v / crate::grid::TILE).floor() as i32;
        let id = self.add(anchors, text)?;
        let note = self.get_mut(&id)?;
        note.state = State::Draft;
        // **Ground the change anchors name, else the ground their placements stand on.** A note on a
        // piece claims that piece's tile, which is what the fence measures a change against; a note of
        // Like anchors alone names no change and so claims nothing.
        let cells = note.area_cells().or_else(|| {
            let mut r: Option<(i32, i32, i32, i32)> = None;
            for a in note.change_anchors().filter_map(|a| a.subject.placement()) {
                // Unreachable: every placement anchor was checked against `map` above. A `filter_map`
                // rather than a panic, because this crate panics nowhere.
                let Some(p) = map.placements.iter().find(|p| p.id == a) else { continue };
                let (x, z) = (cell(p.at.0), cell(p.at.1));
                r = Some(r.map_or((x, z, x, z), |r| (r.0.min(x), r.1.min(z), r.2.max(x), r.3.max(z))));
            }
            r
        });
        if let Some((x0, z0, x1, z1)) = cells {
            let world = [
                x0 as f32 * crate::grid::TILE,
                z0 as f32 * crate::grid::TILE,
                (x1 + 1) as f32 * crate::grid::TILE,
                (z1 + 1) as f32 * crate::grid::TILE,
            ];
            let inside = |p: &crate::map::Placed| {
                let (x, z) = (p.at.0, p.at.1);
                x >= world[0] && x < world[2] && z >= world[1] && z < world[3]
            };
            let mut pieces: Vec<String> = map.placements.iter().filter(|p| inside(p)).map(|p| p.id.clone()).collect();
            if pieces.is_empty() {
                pieces = note.change_anchors().filter_map(|a| a.subject.placement().map(str::to_owned)).collect();
            }
            note.site = Some(Site {
                cells: (x0, z0, x1, z1),
                world: (world[0], world[1], world[2], world[3]),
                pieces,
                margin: DEFAULT_MARGIN,
                camera,
            });
        }
        Ok(id)
    }

    /// Takes a note off the map. Its id stays spoken for only while other notes still hold a
    /// higher one, so removing the newest note frees its id.
    pub fn remove(&mut self, id: &str) -> Result<Note, String> {
        let at = self.notes.iter().position(|n| n.id == id).ok_or_else(|| format!("notes: no note {id}"))?;
        Ok(self.notes.remove(at))
    }

    /// Changes a draft or open note's text. A resolved note is a record and is not edited.
    pub fn edit(&mut self, id: &str, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Err("notes: a note needs some text".to_owned());
        }
        let note = self.get_mut(id)?;
        if !note.stands() {
            return Err(format!("notes: {id} is resolved; reopen it to edit"));
        }
        let old = std::mem::replace(&mut note.text, text.to_owned());
        note.log(What::Edited { old });
        Ok(())
    }

    /// Says whether the holder decides open choices itself instead of asking (E-070). Only on a
    /// note that still stands; a resolved note is a record.
    pub fn set_auto(&mut self, id: &str, auto: bool) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if !note.stands() {
            return Err(format!("notes: {id} is resolved; reopen it to change it"));
        }
        note.auto = auto;
        Ok(())
    }

    /// **Attach a picture to a standing note**, by the path under the map's file. Only on a note that
    /// still stands; a resolved note is a record, and its own `captures` are the pictures of its work.
    pub fn set_picture(&mut self, id: &str, picture: Option<String>) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if !note.stands() {
            return Err(format!("notes: {id} is resolved; reopen it to change it"));
        }
        if picture.as_deref().is_some_and(|p| p.trim().is_empty()) {
            return Err("notes: a picture path is not empty".to_owned());
        }
        note.picture = picture;
        note.log(What::Pictured);
        Ok(())
    }

    /// **Replaces a standing note's anchors**, keeping the ones it already had where the new list still
    /// names them. Only on a note that still stands; a resolved note is a record.
    ///
    /// `by` is who asks: **an agent (a name) may not touch a [`Role::Like`] anchor**, and a note that
    /// already holds one keeps it — the Like is the model the person is matching, and the agent working
    /// the note only ever sees the note after the person sent it. `None` is the person, who may change
    /// anything a standing note holds.
    pub fn set_anchors(&mut self, id: &str, anchors: Vec<Anchor>, by: Option<&str>) -> Result<(), String> {
        if anchors.is_empty() {
            return Err("notes: a note needs at least one anchor".to_owned());
        }
        let note = self.get_mut(id)?;
        if !note.stands() {
            return Err(format!("notes: {id} is resolved; reopen it to change it"));
        }
        if let Some(agent) = by {
            let dropped = note
                .like_anchors()
                .filter(|old| !anchors.iter().any(|new| new == *old))
                .map(Anchor::said)
                .collect::<Vec<_>>();
            if let Some(first) = dropped.first() {
                return Err(format!(
                    "notes: {id}: {first} is a Like anchor, the model the person is matching, so {agent} may not change it; nothing was changed"
                ));
            }
        }
        note.anchors = anchors;
        note.log(What::Anchored);
        Ok(())
    }

    /// **The person widens a standing note to pieces it did not point at** (#713).
    ///
    /// The fence refuses a write that reaches beyond the note's area plus its margin and names the
    /// pieces it overran. This is the person's answer to that refusal: each named piece becomes a
    /// [`Role::Change`] anchor of the note — the same anchor kind a pick leaves, so a widened note is
    /// an ordinary note and a later fence measures the grown ground without a second rule — and the
    /// ground they stand on widens the note's own rectangle, so the write the fence refused lands.
    ///
    /// **The person's verb.** An agent holds the note; letting it widen its own fence would let it lift
    /// the refusal it was given, so a caller that is not the person is refused by name (the door's own
    /// check, as `note_stop`'s is). A note that no longer stands is a record and is not widened.
    pub fn widen(&mut self, id: &str, pieces: Vec<Outside>) -> Result<Vec<String>, String> {
        if pieces.is_empty() {
            return Err("notes: a widening names at least one piece".to_owned());
        }
        let note = self.get_mut(id)?;
        if !note.stands() {
            return Err(format!("notes: {id} is done, so it cannot be widened; leave a new note for more work"));
        }
        let mut added = Vec::new();
        for piece in &pieces {
            if note.anchors.iter().any(|a| a.subject.placement() == Some(piece.id.as_str()) && a.role == Role::Change) {
                continue;
            }
            note.anchors.push(Anchor::change(Subject::Placement(piece.id.clone())));
            added.push(piece.id.clone());
        }
        if added.is_empty() {
            return Err(format!("notes: {id} already points at every piece named, so it was not widened"));
        }
        // **The ground grows with the pieces**, so the note's own rectangle — the one the sign is drawn
        // over and the fence measures against — covers where they stand. `Site::pieces` grows too: it is
        // what the note says stood there, and the list is read by the card and the bundle.
        let reach: (i32, i32) = pieces
            .iter()
            .fold((pieces[0].cell.0, pieces[0].cell.1), |r, p| (r.0.min(p.cell.0), r.1.min(p.cell.1)));
        let far: (i32, i32) = pieces
            .iter()
            .fold((pieces[0].cell.0, pieces[0].cell.1), |r, p| (r.0.max(p.cell.0), r.1.max(p.cell.1)));
        let t = crate::grid::TILE;
        match note.site.as_mut() {
            Some(site) => {
                site.cells = (site.cells.0.min(reach.0), site.cells.1.min(reach.1), site.cells.2.max(far.0), site.cells.3.max(far.1));
                site.world = (
                    site.cells.0 as f32 * t,
                    site.cells.1 as f32 * t,
                    (site.cells.2 + 1) as f32 * t,
                    (site.cells.3 + 1) as f32 * t,
                );
                for piece in &pieces {
                    if !site.pieces.contains(&piece.id) {
                        site.pieces.push(piece.id.clone());
                    }
                }
            }
            // A note made from anchors alone carried no site; the widened one names ground now, so it
            // gets the rectangle its anchors cover and a margin like any other.
            None => {
                let cells = (reach.0.min(far.0), reach.1.min(far.1), reach.0.max(far.0), reach.1.max(far.1));
                note.site = Some(Site {
                    cells,
                    world: (cells.0 as f32 * t, cells.1 as f32 * t, (cells.2 + 1) as f32 * t, (cells.3 + 1) as f32 * t),
                    pieces: pieces.iter().map(|p| p.id.clone()).collect(),
                    margin: DEFAULT_MARGIN,
                    camera: (0.0, 0.0, 0.0, 0.0, 0.0),
                });
            }
        }
        note.log(What::Widened { pieces: added.clone() });
        Ok(added)
    }

    /// Sends one draft: an agent may claim it from now on.
    pub fn send(&mut self, id: &str) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if !note.is_draft() {
            return Err(format!("notes: {id} is not a draft, so it was not sent"));
        }
        note.state = State::Open;
        note.log(What::Sent);
        Ok(())
    }

    /// Sends every draft, in the order they were written, and returns their ids. No drafts is an
    /// error, so a button that does nothing says so.
    pub fn send_all(&mut self) -> Result<Vec<String>, String> {
        let ids: Vec<String> = self.notes.iter().filter(|n| n.is_draft()).map(|n| n.id.clone()).collect();
        if ids.is_empty() {
            return Err("notes: there are no drafts to send".to_owned());
        }
        for id in &ids {
            self.send(id)?;
        }
        Ok(ids)
    }

    /// Returns every note whose lease ran out by `now` to the queue, and says which.
    pub fn expire(&mut self, now: u64) -> Vec<String> {
        let mut gone = Vec::new();
        for n in &mut self.notes {
            if let State::Claimed { until, .. } = n.state
                && until <= now
            {
                n.state = State::Open;
                n.log_at(until, "lease", What::Expired);
                gone.push(n.id.clone());
            }
        }
        gone
    }

    /// An agent takes the lease on a sent note, for [`Notes::lease_secs`]; returns when it ends.
    /// Refused for a note that is not sent, one another agent holds (naming it), one whose reach
    /// overlaps a claimed note (until that resolves), and one whose reach overlaps a note sent
    /// earlier and still waiting (overlapping notes are worked in send order). Leases that ran out
    /// by `now` are given back first, so the clock is the caller's.
    pub fn claim(&mut self, id: &str, by: &str, now: u64) -> Result<u64, String> {
        if by.trim().is_empty() {
            return Err("notes: a claim names the agent making it".to_owned());
        }
        self.expire(now);
        let note = self.get(id).ok_or_else(|| format!("notes: no note {id}"))?;
        match &note.state {
            State::Claimed { by: holder, until } => {
                return Err(format!("notes: {id} is claimed by {holder} until {until}, so it was not claimed"));
            }
            State::Draft => return Err(format!("notes: {id} is a draft, not sent, so it was not claimed")),
            State::Resolved { .. } | State::Kept { .. } => {
                return Err(format!("notes: {id} is already resolved, so it was not claimed"));
            }
            State::Open => {}
        }
        if let Some(mine) = note.reach_rect() {
            let key = (note.sent_at(), self.notes.iter().position(|n| n.id == id));
            for (i, other) in self.notes.iter().enumerate() {
                if other.id == id || !other.reach_rect().is_some_and(|r| rects_overlap(mine, r)) {
                    continue;
                }
                match &other.state {
                    State::Claimed { by: holder, .. } => {
                        return Err(format!(
                            "notes: {id} overlaps {}, which {holder} is working, so it waits until that resolves",
                            other.id
                        ));
                    }
                    State::Open if (other.sent_at(), Some(i)) < key => {
                        return Err(format!(
                            "notes: {id} overlaps {}, which was sent first, so {} is worked first",
                            other.id, other.id
                        ));
                    }
                    _ => {}
                }
            }
        }
        let until = now + self.lease_secs;
        let note = self.get_mut(id)?;
        note.state = State::Claimed { by: by.to_owned(), until };
        note.log_at(now, by, What::Claimed { until });
        Ok(until)
    }

    /// The holder keeps working: the lease runs another [`Notes::lease_secs`] from `now`. A lease
    /// that already ran out is gone and cannot be renewed; claim again.
    pub fn renew(&mut self, id: &str, by: &str, now: u64) -> Result<u64, String> {
        self.expire(now);
        let lease = self.lease_secs;
        let note = self.get_mut(id)?;
        match &note.state {
            State::Claimed { by: holder, .. } if holder == by => {}
            State::Claimed { by: holder, .. } => {
                return Err(format!("notes: {id} is claimed by {holder}, not {by}, so it was not renewed"));
            }
            _ => return Err(format!("notes: {id} is not claimed by {by} (its lease may have expired), so it was not renewed")),
        }
        let until = now + lease;
        note.state = State::Claimed { by: by.to_owned(), until };
        note.log_at(now, by, What::Renewed { until });
        Ok(until)
    }

    /// Gives a claimed note back to the queue. `by` is the agent releasing it, who must hold it;
    /// `None` is the person, who may release any claim.
    pub fn release(&mut self, id: &str, by: Option<&str>, now: u64) -> Result<(), String> {
        self.expire(now);
        let note = self.get_mut(id)?;
        let State::Claimed { by: holder, .. } = &note.state else {
            return Err(format!("notes: {id} is not claimed, so there is nothing to release"));
        };
        if by.is_some_and(|b| b != holder) {
            return Err(format!("notes: {id} is claimed by {holder}, so only {holder} or the person may release it"));
        }
        note.state = State::Open;
        note.log_at(now, by.unwrap_or("person"), What::Released);
        Ok(())
    }

    /// Resolves an open note, naming the operations that did the work and what they changed.
    pub fn resolve(&mut self, id: &str, ops: Vec<String>, summary: &str) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if !note.is_open() && note.holder().is_none() {
            return Err(format!("notes: {id} is already resolved"));
        }
        note.state = State::Resolved { ops, summary: summary.to_owned(), assumptions: Vec::new(), captures: Vec::new() };
        Ok(())
    }

    /// The holder asks the person a question and waits. Only the holder may ask, and one question
    /// stands at a time: it must be answered first.
    pub fn ask(&mut self, id: &str, by: &str, question: &str, now: u64) -> Result<(), String> {
        self.ask_with(id, by, question, Vec::new(), now)
    }

    /// **[`Notes::ask`] offering changes as the answers** (UX-14, #745): at most [`CANDIDATES_MAX`],
    /// each with at least one operation.
    pub fn ask_with(&mut self, id: &str, by: &str, question: &str, candidates: Vec<Candidate>, now: u64) -> Result<(), String> {
        self.expire(now);
        if candidates.len() > CANDIDATES_MAX {
            return Err(format!("notes: a question offers at most {CANDIDATES_MAX} candidates besides leaving things as they are, and this one offers {}", candidates.len()));
        }
        if let Some(at) = candidates.iter().position(|c| c.operations.is_empty()) {
            return Err(format!("notes: candidate {} has no operations, so picking it would change nothing; leaving things as they are is already candidate 0", at + 1));
        }
        if question.trim().is_empty() {
            return Err("notes: a question needs text".to_owned());
        }
        let note = self.get_mut(id)?;
        note.require_holder(id, by, "asked")?;
        if note.auto {
            return Err(format!(
                "notes: {id} is auto: the person asked you to decide open choices yourself, so do not ask. State what you assumed when you resolve it"
            ));
        }
        if note.pending_question().is_some() {
            return Err(format!("notes: {id} already has a question waiting for the person's answer"));
        }
        note.log_at(now, by, What::Asked { question: question.to_owned(), candidates });
        Ok(())
    }

    /// The person answers the question that stands on a note.
    pub fn answer(&mut self, id: &str, answer: &str, now: u64) -> Result<(), String> {
        if answer.trim().is_empty() {
            return Err("notes: an answer needs text".to_owned());
        }
        let note = self.get_mut(id)?;
        if note.pending_question().is_none() {
            return Err(format!("notes: {id} has no question waiting, so there is nothing to answer"));
        }
        note.log_at(now, "person", What::Answered { answer: answer.to_owned() });
        Ok(())
    }

    /// **The holder said what its turn would touch, as it took the lease** (#714, NS-19).
    ///
    /// Refused for a claim that names neither a write set nor a statement (there is nothing to
    /// declare), for more than [`STATEMENTS_MAX`] statements, for a statement that is empty, and for a
    /// note the caller does not hold. `declaration`'s `touched` and `undeclared` are the measurement's
    /// and are ignored here: a claim says what it means to do, not what it did.
    pub fn declare(&mut self, id: &str, by: &str, declaration: Declaration, now: u64) -> Result<(), String> {
        declaration.validate(id)?;
        let note = self.get_mut(id)?;
        note.require_holder(id, by, "declared")?;
        let said = Declaration { writes: declaration.writes, statements: declaration.statements, touched: Vec::new(), undeclared: Vec::new() };
        note.log_at(now, by, What::Declared { declaration: said });
        Ok(())
    }

    /// **The declaration a standing note's claim made**, with its measurement if it has one: the last
    /// [`What::Declared`] and, after it, the last [`What::Measured`].
    ///
    /// `Measured`'s `writes` and `statements` are the claim's own (it carries both halves), so the note's
    /// record says the whole account in one event once the turn is over, and the earlier `Declared` is
    /// the same promise as it was made.
    pub fn declaration(&self, id: &str) -> Option<Declaration> {
        self.get(id)?.declaration()
    }

    /// **Measure the turn against the note's declaration, as the note is resolved** (#714, NS-19).
    ///
    /// `touched` is the placements the turn wrote under this note, in the order the log made them,
    /// which the editor reads from the log's own stamps (`ops_of_note`). Nothing is refused and nothing
    /// is undone: a write the person did not expect is a fact for the card, and the fence already
    /// decided whether the write was allowed at all. Called before [`Notes::resolve_record`], so the
    /// measurement is in the note's history by the time the note is done.
    pub fn measure(&mut self, id: &str, by: &str, touched: Vec<String>, now: u64) -> Result<(), String> {
        let declaration = self.declaration(id).ok_or_else(|| format!("notes: {id}'s claim declared nothing, so there is nothing to measure against"))?;
        let note = self.get_mut(id)?;
        note.require_holder(id, by, "measured")?;
        let measured = declaration.measured(touched);
        note.log_at(now, by, What::Measured { declaration: measured });
        Ok(())
    }

    /// The holder finishes the note with the record the person reviews (#92): a one-line summary,
    /// the assumptions it made, the operation ids it ran, and the pictures of the area before and
    /// after. Refused with no summary, with fewer or more than two captures, or while a question
    /// is unanswered. The note becomes `done`, awaiting review.
    pub fn resolve_record(&mut self, id: &str, by: &str, record: Resolution, now: u64) -> Result<(), String> {
        self.expire(now);
        if record.summary.trim().is_empty() {
            return Err("notes: a resolve needs a one-line summary".to_owned());
        }
        if record.captures.len() != 2 || record.captures.iter().any(|c| c.trim().is_empty()) {
            return Err("notes: a resolve names two captures, the area before the work and after it".to_owned());
        }
        let note = self.get_mut(id)?;
        note.require_holder(id, by, "resolved")?;
        if note.pending_question().is_some() {
            return Err(format!("notes: {id} has a question the person has not answered, so it was not resolved"));
        }
        note.state = State::Resolved {
            ops: record.ops,
            summary: record.summary,
            assumptions: record.assumptions,
            captures: record.captures,
        };
        note.log_at(now, by, What::Resolved);
        Ok(())
    }

    /// Whether `change`, made by `by`, may go ahead under note `id`, and why not if it may not
    /// (#92). **The editor enforces this; it does not trust the agent.**
    ///
    /// - The agent must hold the note.
    /// - **A write that touches a [`Role::Like`] anchor is refused, whatever was asked, and no answer
    ///   to a question lifts it** (#705): the Like is the model, and changing it changes the thing the
    ///   person asked to match. This is the one refusal a question cannot clear.
    /// - Ground outside the area plus its margin is refused, whatever was asked.
    /// - A change that must be asked about is refused until the person has answered a question the
    ///   holder asked since it claimed the note: more than [`LARGE_CHANGE`] pieces, any ground in
    ///   the margin, a piece a person placed removed (`person_placed`), or a piece the kit
    ///   cannot supply (`needs_unmapped`).
    pub fn fence(&self, id: &str, by: &str, change: &Change) -> Result<(), String> {
        let note = self.get(id).ok_or_else(|| format!("notes: no note {id}"))?;
        note.require_holder(id, by, "changed")?;
        if let Some(anchor) = touched_like(note, change) {
            return Err(format!(
                "notes: {id}: {anchor} is a Like anchor, the model the person is matching, so it is read and not written; nothing was changed"
            ));
        }
        // **A library write's ground is the piece it names** (#732), and it has none of the map's: a
        // `piece_set_note` changes no row, no cell and no carve, so without this the fence would read an
        // empty `Change` and wave the write through while the note names some other piece. Every piece
        // the change writes must be a `Change` anchor on this note; one the note does not name is outside
        // it, the same way a placement standing past the margin is.
        if let Some(why) = library_outside(id, note, &change.library_pieces) {
            return Err(why);
        }
        let reach = note.reach_cells();
        if let (Some((x0, z0, x1, z1)), Some((rx0, rz0, rx1, rz1))) = (change.cells, reach)
            && (x0 < rx0 || z0 < rz0 || x1 > rx1 || z1 > rz1)
        {
            // **A refusal names the things, not only the ground** (#713): a person widens a note to
            // pieces, so the sentence says how many stand beyond the reach and which ones. The cell
            // rectangle stays in it, because an agent that moved no piece still has to see what it
            // overran.
            let outside = if change.outside.is_empty() {
                String::new()
            } else {
                let count = change.outside.len();
                format!(
                    " It touches {count} thing{} outside it: {}. A person widens the note to them with note_widen.",
                    if count == 1 { "" } else { "s" },
                    named(&change.outside)
                )
            };
            return Err(format!(
                "notes: the change reaches cells ({x0},{z0})..({x1},{z1}), outside note {id}'s area plus its margin ({rx0},{rz0})..({rx1},{rz1}); nothing was changed.{outside}"
            ));
        }
        // **A carve is ground the same way a cell is** (#711). It changes no map row and no terrain
        // cell, so the cell rectangle above never sees it; its own world box is where it bites, and a
        // box that leaves the note's reach is a bite the person did not give the agent
        // (10.1145/3613904.3642462: one change is one revertible thing, and ground outside it is not
        // part of the change).
        if let Some(why) = carves_outside(id, note, &change.carves) {
            return Err(why);
        }
        let mut why = Vec::new();
        if change.pieces > LARGE_CHANGE {
            why.push(format!("it changes {} pieces, more than {LARGE_CHANGE}", change.pieces));
        }
        if let (Some((x0, z0, x1, z1)), Some((ax0, az0, ax1, az1))) = (change.cells, note.area_cells())
            && (x0 < ax0 || z0 < az0 || x1 > ax1 || z1 > az1)
        {
            if change.outside.is_empty() {
                why.push("it touches the margin around the area".to_owned());
            } else {
                let count = change.outside.len();
                why.push(format!(
                    "it touches the margin around the area, on {count} thing{} outside it: {}",
                    if count == 1 { "" } else { "s" },
                    named(&change.outside)
                ));
            }
        }
        if !change.person_placed.is_empty() {
            why.push(format!("it removes {}, placed by a person", change.person_placed.join(", ")));
        }
        if let Some(what) = &change.needs_unmapped {
            why.push(format!("the kit has nothing for \"{what}\""));
        }
        if why.is_empty() || note.answered_since_claim() {
            return Ok(());
        }
        if note.auto {
            return Err(format!(
                "notes: {id} is auto, so it cannot ask, and {}; narrow the change or release the note for the person; nothing was changed",
                why.join("; ")
            ));
        }
        let waiting = if note.pending_question().is_some() { " (a question is waiting for the person)" } else { "" };
        Err(format!(
            "notes: {id}: {}, so ask the person first with note_ask and go on once they answer{waiting}; nothing was changed",
            why.join("; ")
        ))
    }

    /// **The person stops a held note where it stands** (#707): the work done so far is kept as the
    /// note's result, its stamped operations become the record Keep and Undo this note act on, and the
    /// note is done. The holder's next write is refused, naming this note.
    ///
    /// **The person's own verb.** An agent hands a note back with [`Self::release`] when it is
    /// finished; a stop is a person ending work the agent has not finished, so there is no `by`
    /// argument a caller could supply to stop someone else's note under their name.
    pub fn stop(&mut self, id: &str, ops: Vec<String>, now: u64) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if note.holder().is_none() {
            return Err(format!("notes: {id} is not held by an agent, so there is no work to stop"));
        }
        let summary = STOPPED_BY_THE_PERSON.to_owned();
        note.state = State::Resolved { ops, summary, assumptions: Vec::new(), captures: Vec::new() };
        note.log_at(now, "person", What::Stopped);
        Ok(())
    }

    /// **Whether the note was stopped by the person and no agent has written under it since.**
    ///
    /// A stop is a word the person said and the agent has not yet heard. It holds until the note
    /// itself moves on — an undo of the stop's work sends it again, which reopens it for the next
    /// agent — so the word is read from the note's own history and not from a flag beside it.
    pub fn stopped(&self, id: &str) -> bool {
        let Some(note) = self.get(id) else { return false };
        let stopped_at = note.history.iter().rposition(|e| e.what == What::Stopped);
        let resumed_at = note
            .history
            .iter()
            .rposition(|e| matches!(e.what, What::WorkUndone | What::Sent | What::Claimed { .. }));
        match (stopped_at, resumed_at) {
            (Some(s), Some(r)) => s > r,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// Puts a resolved note back to open (the undo of a resolve).
    pub fn reopen(&mut self, id: &str) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if note.stands() {
            return Err(format!("notes: {id} is already open"));
        }
        note.state = State::Open;
        Ok(())
    }

    /// Placement anchors that no longer exist in the map, as `(note id, placement id)`. A note
    /// outlives the placement it marked (an agent may delete it while working the note), so this
    /// is a report, never a load error.
    pub fn dangling(&self, map: &crate::map::Map) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for n in &self.notes {
            for a in &n.anchors {
                if let Some(p) = a.subject.placement()
                    && !map.placements.iter().any(|x| x.id == p)
                {
                    out.push((n.id.clone(), p.to_owned()));
                }
            }
        }
        out
    }

    /// The person keeps a done note's work: it is archived and its sign goes away (#93).
    pub fn keep(&mut self, id: &str, now: u64) -> Result<(), String> {
        let note = self.get_mut(id)?;
        let State::Resolved { ops, summary, assumptions, captures } = &note.state else {
            return Err(format!("notes: {id} is not done, so there is no work to keep"));
        };
        note.state = State::Kept {
            ops: ops.clone(),
            summary: summary.clone(),
            assumptions: assumptions.clone(),
            captures: captures.clone(),
        };
        note.log_at(now, "person", What::Kept);
        Ok(())
    }

    /// Cmd+Z after Keep: the note is done again.
    pub fn unkeep(&mut self, id: &str, now: u64) -> Result<(), String> {
        let note = self.get_mut(id)?;
        let State::Kept { ops, summary, assumptions, captures } = &note.state else {
            return Err(format!("notes: {id} is not kept"));
        };
        note.state = State::Resolved {
            ops: ops.clone(),
            summary: summary.clone(),
            assumptions: assumptions.clone(),
            captures: captures.clone(),
        };
        note.log_at(now, "person", What::Unkept);
        Ok(())
    }

    /// **The person undoes a done note's work**: the note is `sent` again (its sign back), with its
    /// whole history and a `WorkUndone` event.
    ///
    /// **The overlap check is the model's own** (#704), because it is a rule about the note, not about
    /// the editor that reads the log: the caller hands in the note's footprints and the later ones it
    /// found, and this refuses with [`undo_blocker`] before anything is walked.
    pub fn undo_work(&mut self, id: &str, note_ops: &[Footprint], later: &[Footprint], now: u64) -> Result<(), String> {
        let note = self.get_mut(id)?;
        if !matches!(note.state, State::Resolved { .. }) {
            return Err(format!("notes: {id} is not done, so there is no work to undo"));
        }
        if let Some((op, what)) = undo_blocker(note_ops, later) {
            return Err(format!(
                "notes: {id}'s work was not undone: later operation {op} touched {what}, which the note's work made, so undoing would overwrite it. Undo {op} first"
            ));
        }
        note.state = State::Open;
        note.log_at(now, "person", What::WorkUndone);
        Ok(())
    }
}

/// Whether two map-space rectangles `[x0, z0, x1, z1]` share ground; touching edges do not.
fn rects_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// **The refusal, in one sentence, when a carve of `change` bites ground outside note `id`'s area plus
/// its margin** (#711), or `None` when every carve stays inside it — or when the note claims no ground,
/// a note of placements only, where there is no rectangle a carve could leave.
///
/// **The floor-plan box only.** A carve is a box in three dimensions and a note is a rectangle on the
/// ground, so the reach the fence holds it to is the note's cells in x and z: a vault dug above or a
/// cellar dug below the gallery is still a carve under the gallery, and a note that said how high it
/// reached would be a second thing to keep in step with the person's rectangle. The vertical extent
/// is what the carve's own box carries and what a history row shows.
fn carves_outside(id: &str, note: &Note, carves: &[[f32; 6]]) -> Option<String> {
    let (rx0, rz0, rx1, rz1) = note.reach_cells()?;
    let t = crate::grid::TILE;
    // The reach's own world rectangle, in metres, with the far edges one more cell out: a carve that
    // stops on the boundary of the last cell the note reaches did not leave it.
    let reach = [rx0 as f32 * t, rz0 as f32 * t, (rx1 + 1) as f32 * t, (rz1 + 1) as f32 * t];
    for box_m in carves {
        let ground = [box_m[0], box_m[2], box_m[3], box_m[5]];
        let inside = ground[0] >= reach[0] && ground[2] <= reach[2] && ground[1] >= reach[1] && ground[3] <= reach[3];
        if !inside {
            return Some(format!(
                "notes: a carve reaches x {}..{} and z {}..{}, outside note {id}'s area plus its margin ({}..{} and {}..{}); nothing was changed",
                ground[0], ground[2], ground[1], ground[3], reach[0], reach[2], reach[1], reach[3]
            ));
        }
    }
    None
}

/// **The refusal when a library write names a piece the note does not give it** (#732), or `None` when
/// every piece the change writes is a [`Role::Change`] anchor of the note.
///
/// A note that names no library piece refuses every library write, because the note gave the agent
/// something else: a person who marked a wall on the map did not hand over the kit. A note that names one
/// admits writes to that one and no other — the kit is bigger than the thing the person pointed at.
fn library_outside(id: &str, note: &Note, written: &[String]) -> Option<String> {
    let given: Vec<&str> = note.change_anchors().filter_map(|a| a.subject.library_piece()).collect();
    let outside: Vec<&str> =
        written.iter().map(String::as_str).filter(|p| !given.iter().any(|g| g == p)).collect();
    if outside.is_empty() {
        return None;
    }
    let named = if given.is_empty() {
        "the note names no library piece".to_owned()
    } else {
        format!("the note names {}", given.join(", "))
    };
    Some(format!(
        "notes: {id} does not give this write {}: {named}, so it is outside the note; nothing was changed. \
         A person points a note at a library piece from a Kit row, or widens it to one.",
        outside.join(", ")
    ))
}

/// **The [`Role::Like`] anchor a change would write, in words** (#705), or `None` when it touches none.
///
/// A Like anchor is touched three ways, and the first that matches is named:
///
/// - **A placement** it names, in `change.placements`.
/// - **A region** it names, when the change's own cell rectangle reaches into it.
///
/// A Like on a bare cell is a subject a person does not point at with a role in practice, but the check
/// covers it through the same region path: a cell is a one-cell rectangle.
fn touched_like(note: &Note, change: &Change) -> Option<String> {
    for anchor in note.like_anchors() {
        match &anchor.subject {
            Subject::Placement(p) if change.placements.iter().any(|q| q == p) => {
                return Some(anchor.said());
            }
            Subject::Cell(x, z) if change.cells.is_some_and(|c| c.0 <= *x && *x <= c.2 && c.1 <= *z && *z <= c.3) => {
                return Some(anchor.said());
            }
            Subject::Region { rect } => {
                if let Some((x0, z0, x1, z1)) = change.cells {
                    let r = [rect[0], rect[1], rect[2], rect[3]];
                    if x0 as f32 <= r[2] && r[0] <= (x1 + 1) as f32 && z0 as f32 <= r[3] && r[1] <= (z1 + 1) as f32 {
                        return Some(anchor.said());
                    }
                }
            }
            // **A library piece is a Like when a library write names it** (#732): the model is the piece
            // the person is matching, and changing its mesh or its width changes the thing to be matched.
            Subject::LibraryPiece(p) if change.library_pieces.iter().any(|q| q == p) => {
                return Some(anchor.said());
            }
            // **A style area is named but not yet measured**: its rectangle is its `area.yaml` in the
            // design tree, and no operation that writes one is fenced here (the fence covers the map's
            // own writes). #711 measures style pages; until then a note may name an area and an agent
            // may not be held to it.
            _ => {}
        }
    }
    None
}
