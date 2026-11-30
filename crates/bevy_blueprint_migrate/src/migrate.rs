//! **Moving a project's files from RON to YAML, losslessly** (GD-03, #365).
//!
//! A project used to be RON (`kits.ron`, `maps/town.map.ron`, `editor.ron`, …). [`migrate`] turns one
//! into YAML, and [`leftover`] is the refusal an open raises when a project has not been converted.
//!
//! # Every kind, one command
//!
//! Nothing reads RON now, so [`migrate_as`] converts every file a kind names: a kind whose type this crate has is read as
//! that type, any other (the editor's, the checks', a family crate's, a game's own data) is converted by value
//! ([`convert_value`]). [`leftover`] refuses an open on any of them.
//!
//! # Two rules, and neither is a suggestion
//!
//! - **Lossless.** Each file is read with the type's own RON reader, written with the one YAML writer
//!   ([`yaml::to_string`]), **its comments placed in that text**, and then **the commented text is
//!   read back with that same type's YAML reader** ([`yaml::from_str`]). A read that fails, or a
//!   value that writes differently than it read, stops the whole migration, names the file, and **writes
//!   nothing at all** — not that file, not the ones before it. A half-migrated project is the one outcome
//!   a person cannot repair by hand.
//! - **Loud.** A RON comment is carried over as a YAML comment above the same key wherever its place
//!   can be found — a `//` line, a trailing `//` after a value, and a `/* … */` block, which keeps its
//!   own lines. One that cannot be placed is listed in the [`Report`], never dropped quietly.
//!
//! **A game's own data files are walked too.** `game_data` states no pattern (it is "the files a game
//! registers in `data.yaml`"), so `registered_data_files` reads each registry, converts the `.ron`
//! files it names by value alongside it, and rewrites the registered path to `.yaml` in the same pass.
//! A registered file outside the project is refused rather than moved: the migration moves only what it
//! was pointed at.
//!
//! # The old files are moved, not deleted
//!
//! Every converted file is moved to [`ARCHIVE_DIR`] (`<root>/.dark_factory/migrated-ron/`), keeping its
//! path under the project, so a person can diff what the migration did and go back if they must. The
//! archive is inside the project, where the project's own `.gitignore` already keeps
//! `.dark_factory/schema/` — so it is one folder a person can find and one they can delete.
//!
//! # Why the check is typed, and why it cannot be a text comparison
//!
//! RON and YAML do not agree about how a value is spelled: `Some("x")` is a RON constructor and a YAML
//! plain scalar; a RON enum variant is `Near(to: "desk@1")` and a YAML tag (`!Near`). So comparing the
//! two texts, or even their scalar leaves, reports a difference for every file that holds an `Option`
//! or an enum — measured: `ron::Value` reads `(version: 1)` back as a *different* value once it has
//! been through YAML. The value, read by the type, is the only thing that can be compared, and that is
//! what [`convert`] does.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use blueprint_model::problem::{Detail, Location, Problem};
use blueprint_model::reload::{Base, FileKind, KINDS, Lifetime, ReloadClass};
use blueprint_model::{composition::Compositions, destructible::{Bake, Marks}, family::Family, heightfield::Heightfield,
    kits::Kits, library::Library, map::Map, note_agent::AgentSettings, notes::Notes, plan::Plan,
    play::PlayConfig, policy::Policy, relations::Relations,
    repetition::RepetitionRules, rigs::Rigs, rules::Rules, standards::Standards, vocab::Vocabularies,
    volume::Volume, water::{WaterField, WaterPlan}, data_files::DataFiles, yaml, board::{self, Board, Entry}};

/// **The extension a project file carries now.** A project file's name ends in this, where it used to
/// end in [`RON_EXT`].
pub const YAML_EXT: &str = "yaml";

/// **The extension a project used to be written in**, and the one [`migrate`] converts away from.
pub const RON_EXT: &str = "ron";

/// **Where the old files go**, under the project root: `<root>/.dark_factory/migrated-ron/`.
pub const ARCHIVE_DIR: &str = ".dark_factory/migrated-ron";

/// **The shape of the line that fixes a project still holding RON files**, for a caller that has no
/// program name of its own — a test, or a library whose binary somebody else names.
///
/// **The program's own name is not this crate's to spell.** It is `bevy_dark_factory`, and
/// `tests/engine_free.rs` refuses that identifier in this crate's sources; a refusal naming a command a
/// person cannot run is worse than one naming no command at all. So every entry point takes the line as
/// an argument ([`migrate`], [`migrate_as`], [`leftover`]), the editor passes `args::PROGRAM` — the
/// name of the binary it is built as — and this constant is only what an engine-free caller gets.
pub const COMMAND: &str = "<the editor> migrate <project folder>";

/// The page of the guide that explains the move: "Moving a project to YAML" in it.
const DOCS: &str = "docs/guide/your-game.md";

/// **Where a project's own files live**, under the game's root: what a [`Base::Blueprint`] pattern is
/// relative to. The same folder `project_data::migrate_legacy_data_dir` settled on.
pub const BLUEPRINT_DIR: &str = "assets/blueprint";

/// **The folders never walked**, by name: the ones no project file lives under. A walk that descended
/// into `target/` would migrate a build. [`ARCHIVE_DIR`] is not here — it is a path, and a walk compares
/// one folder name — it is skipped by [`is_archived`] instead.
const SKIP_DIRS: [&str; 3] = [".git", "target", ".live"];

/// **Whether a project-relative path is already inside the archive** this module writes, so a second run
/// never converts its own output back.
fn is_archived(rel: &str) -> bool {
    rel.starts_with(&format!("{ARCHIVE_DIR}/"))
}

/// **One file converted**: the text to write, and what became of its comments.
///
/// The text is the *checked* text — read back as its type and compared with the RON value by [`convert`] —
/// so the caller writes bytes that were verified rather than bytes assembled after the check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    /// The file as the project named it before, with `/`: filled in by [`migrate`], empty in [`convert`].
    pub rom: String,
    /// The file as it is named now: filled in by [`migrate`], empty in [`convert`].
    pub yaml: String,
    /// The [`FileKind::id`] it is: filled in by [`migrate`]'s caller path, empty in [`convert`].
    pub kind: &'static str,
    /// How many RON comments were carried into the YAML file.
    pub comments_carried: usize,
    /// The RON comments that had no place in it, listed so none is dropped quietly.
    pub unplaced: Vec<Unplaced>,
    /// **The YAML text, comments and all**, as it will be written and as it was read back.
    pub text: String,
}

/// **A RON comment the migration could not put above its key**, listed so it is never dropped quietly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unplaced {
    /// The file the comment was in, as the project named it.
    pub file: String,
    /// The comment's text, exactly as the RON held it, without the `//`.
    pub comment: String,
    /// Why it has no place in the YAML file: the key it preceded is not one the writer emits, or it
    /// stood outside any key (a file header), which YAML has no node to hang it from.
    pub why: String,
}

/// **What a migration did**, which is also what `dark_factory migrate` prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Every file converted, in the order it was walked.
    pub converted: Vec<Converted>,
    /// Every RON comment that had no place in its YAML file.
    pub unplaced: Vec<Unplaced>,
    /// Where the old files were moved to, relative to the project root ([`ARCHIVE_DIR`]).
    pub archived_at: String,
    /// **Every folder the walk could not list**, as `folder (why)`. A folder that cannot be read is not fatal — an
    /// unmigrated project's whole worth is that it still opens — so its files are not part of the plan and this says which
    /// folder that was. It is here rather than on stderr because the migration is a library and this is its report.
    pub unread: Vec<String>,
}

impl Report {
    /// **The report as a person reads it**, one line per file, then the unplaced comments, then where
    /// the old ones went.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.converted {
            out.push(format!(
                "{} -> {} ({}), {} comment(s) carried",
                c.rom, c.yaml, c.kind, c.comments_carried
            ));
        }
        for u in &self.unplaced {
            out.push(format!("{}: comment not placed ({}): {}", u.file, u.why, u.comment));
        }
        for folder in &self.unread {
            out.push(format!("{folder} could not be listed, so its files are not part of this migration"));
        }
        if !self.converted.is_empty() {
            out.push(format!("{} file(s); the RON originals are in {}", self.converted.len(), self.archived_at));
        }
        out
    }
}

/// **The path a project file is written at now**, from the path it had: `kits.ron` → `kits.yaml`.
/// `None` for a path that does not end in [`RON_EXT`], which is not a project file this converts.
pub fn yaml_path(rom: &Path) -> Option<PathBuf> {
    let name = rom.file_name()?.to_str()?;
    let stem = name.strip_suffix(&format!(".{RON_EXT}"))?;
    Some(rom.with_file_name(format!("{stem}.{YAML_EXT}")))
}

/// **One file a migration has work for**: its path on disk, its path relative to the project root with `/`, and the kind it is.
pub type Planned = (PathBuf, String, &'static FileKind);

/// **What a plan answers**: the files, and the folders the walk could not list (as `folder (why)`), because a folder that cannot be
/// read is reported rather than fatal — an unmigrated project's whole worth is that it still opens.
pub type PlanList = (Vec<Planned>, Vec<String>);

/// **Every RON file under `root` that a [`FileKind`] names**, as `(path on disk, path relative to the
/// root with `/`, the kind)`. Sorted, so a report and a refusal are the same on every run.
///
/// A `.ron` file no kind names (a game's own `oplog` neighbour, a stray note) is not a project file and
/// is left alone: this walks what the registry states, not every file that happens to be RON.
#[allow(clippy::result_large_err)]
pub fn plan(root: &Path) -> Result<Vec<Planned>, Problem> {
    plan_and_unread(root).map(|(planned, _)| planned)
}

/// **[`plan`], and the folders the walk could not read**, each as `folder (why)`.
///
/// A library does not print: the migration's own report is where a person looks, so the folders that could not be listed travel
/// with the answer and [`migrate_as`] puts them in it. [`plan`] is this without them, for a caller that only wants the files.
#[allow(clippy::result_large_err)]
pub fn plan_and_unread(root: &Path) -> Result<PlanList, Problem> {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    walk(root, root, &mut out, &mut Vec::new(), &mut skipped)?;
    let unread = skipped.iter().map(|(dir, why)| format!("{} ({why})", dir.display())).collect();
    out.sort();
    let planned = out
        .into_iter()
        .filter_map(|rel| {
            if is_archived(&rel) {
                return None;
            }
            let kind = kind_of_rel(&rel)?;
            // **A kind's own files are the `.ron` ones** (its `.yaml` is the answer, not the work); the references file of a
            // map is the one kind that has work in either spelling, because both move to the level's board.
            if !rel.ends_with(&format!(".{RON_EXT}")) && kind.id != LEGACY_REFERENCES.id {
                return None;
            }
            Some((root.join(&rel), rel, kind))
        })
        .collect();
    Ok((planned, unread))
}

/// **[`plan_and_unread`] plus every `.ron` file a registry names**, sorted — **everything a migration would convert and an open
/// refuses on**.
///
/// This is the one list. `leftover` refuses on it, `migrate_as` converts it, and a caller that offers a person the migration
/// (`bevy_dark_factory::loading::migrate_offer`) decides on it: a project refused only because a `data.yaml` names `mob.ron` is a
/// project the command has work for, and listing `plan` alone made that refusal offer nothing.
#[allow(clippy::result_large_err)]
pub fn plan_all(root: &Path) -> Result<PlanList, Problem> {
    let (mut planned, unread) = plan_and_unread(root)?;
    planned.extend(registered_data_files(root)?);
    planned.sort_by(|a, b| a.1.cmp(&b.1));
    Ok((planned, unread))
}

/// The kind of a project file named relative to the project root, which is where both bases hang from.
///
/// **A kind matches its old spelling too** (GD-03, #365). The table states a kind's path as it is today
/// (`play.yaml`), so a file still written the way it was before the cutover (`play.ron`) matches nothing
/// by its pattern alone — and the refusal an open raises, and the migration that converts it, both have
/// to find exactly those files. So a second spelling is tried: the pattern with its `.yaml` ending put
/// back to `.ron`, which is the only extension the cutover moved.
fn kind_of_rel(rel: &str) -> Option<&'static FileKind> {
    // `Base::Blueprint` paths are relative to `assets/blueprint`; a root file to the root itself.
    KINDS.iter().find(|k| {
        let under = match k.base {
            Base::Blueprint => rel.strip_prefix(BLUEPRINT_DIR).and_then(|rest| rest.strip_prefix('/')),
            Base::Root => Some(rel),
        };
        let before = ron_spelling_of(k.pattern);
        under.is_some_and(|rest| k.matches(rest) || blueprint_model::reload::matches_pattern(&before, rest))
    })
    .or_else(|| {
        let rest = rel.strip_prefix(BLUEPRINT_DIR)?.strip_prefix('/')?;
        let before = ron_spelling_of(LEGACY_REFERENCES.pattern);
        (LEGACY_REFERENCES.matches(rest) || blueprint_model::reload::matches_pattern(&before, rest)).then_some(&LEGACY_REFERENCES)
    })
}

/// **The reference images of a map, as they were kept before the dream board** (SG-03, #402): `maps/<map>.references.ron`,
/// or `.references.yaml` once the cutover had reached it.
///
/// **Not a kind of the registry any more**: nothing reads or writes it, and the registry lists what the editor reads. It is
/// here because a project made before the board has the file, and "moves through `migrate`" is the whole of how it leaves:
/// each becomes the board of the map's level, with the same captions in the same order.
pub static LEGACY_REFERENCES: FileKind = FileKind {
    id: "references",
    base: Base::Blueprint,
    pattern: "maps/<name>.references.yaml",
    parses_to: "the reference images of a map",
    class: ReloadClass::Live,
    lifetime: Lifetime::PerMap,
    other_writers: "",
    note: "Replaced by the level's board (`board`).",
};

/// **One reference of the file this replaced**: the id and the counter are what the board does without.
#[derive(serde::Deserialize)]
struct LegacyReference {
    path: String,
    caption: String,
}

/// **`maps/<map>.references.<ron|yaml>` as it was written**, read for its pictures and their order.
#[derive(serde::Deserialize)]
struct LegacyReferences {
    version: u32,
    refs: Vec<LegacyReference>,
}

/// The version of a references file this build moves.
const LEGACY_REFERENCES_VERSION: u32 = 1;

/// **The map a legacy references file belongs to**: `maps/yard.references.ron` → `yard`.
fn legacy_map_of(rel: &str) -> Option<&str> {
    let name = rel.rsplit('/').next()?;
    name.strip_suffix(&format!(".references.{RON_EXT}")).or_else(|| name.strip_suffix(&format!(".references.{YAML_EXT}")))
}

/// **A legacy references file as the board it becomes**, its comments carried where they have a field, or a refusal naming the file.
///
/// The pictures keep their order and their captions word for word, **and an empty caption stays empty**: the board's reader lists
/// a picture with none (`blueprint_state.board`) rather than the migration inventing a sentence for it. The result is read back as
/// a [`Board`] and compared with what the file held, so a picture lost or reordered stops the migration.
#[allow(clippy::result_large_err)]
fn convert_references(text: &str, rel: &str, command: &str) -> Result<Converted, Problem> {
    let refuse = |what: String, because: String| {
        Problem::with(what, Detail::default().at(Location::file(rel.to_owned())).because(because).fix(format!("a file this old is read by the build that wrote it; `{command}` refuses rather than guessing")).docs(DOCS))
    };
    let old: LegacyReferences = if rel.ends_with(&format!(".{RON_EXT}")) {
        ron::from_str(text).map_err(|e| refuse(format!("{rel} did not read as RON, so nothing was migrated"), e.to_string()))?
    } else {
        yaml::from_str(text, rel).map_err(|p| Problem::with(format!("{rel} did not read, so nothing was migrated"), p.detail()))?
    };
    if old.version != LEGACY_REFERENCES_VERSION {
        return Err(refuse(format!("{rel} is version {}, so nothing was migrated", old.version), format!("this build moves version {LEGACY_REFERENCES_VERSION} of a references file")));
    }
    let mut board = Board::default();
    for r in &old.refs {
        let path = board::normalise(&r.path).map_err(|e| refuse(format!("{rel} lists a picture that cannot be on a board, so nothing was migrated"), e))?;
        board.pictures.push(Entry::new(&path, &r.caption));
    }
    let plain = board.to_yaml().map_err(|e| refuse(format!("{rel} did not write as a board, so nothing was migrated"), e))?;
    let (written, comments_carried, unplaced) = if rel.ends_with(&format!(".{RON_EXT}")) { carry_comments(text, &plain, rel) } else { (plain.clone(), 0, Vec::new()) };
    let back = Board::parse(&written).map_err(|e| refuse(format!("{rel} wrote as a board and did not read back, so nothing was migrated"), e))?;
    let same = back.pictures.len() == old.refs.len()
        && back.pictures.iter().zip(&old.refs).all(|(b, o)| b.path == o.path.trim_start_matches("./") && b.caption == o.caption);
    if !same {
        return Err(refuse(format!("{rel} would change what it holds as a board, so nothing was migrated"), "a picture or a caption read back different from the file".to_owned()));
    }
    Ok(Converted { rom: String::new(), yaml: String::new(), kind: "", comments_carried, unplaced, text: written })
}

/// **Where a file the migration converts is written**: its name with `.yaml` for `.ron`, and for a references file the board of its
/// map's level.
#[allow(clippy::result_large_err)]
fn target_of(root: &Path, path: &Path, rel: &str, kind: &FileKind) -> Result<(PathBuf, String), Problem> {
    if kind.id == LEGACY_REFERENCES.id {
        let map = legacy_map_of(rel).ok_or_else(|| Problem::new(format!("{rel} is not a references file of a map")))?;
        let target_rel = board::file_of(&board::level_place(root, map));
        return Ok((root.join(&target_rel), target_rel));
    }
    let target = yaml_path(path).ok_or_else(|| {
        Problem::new(format!("{rel} ends in `.{RON_EXT}` and has no stub to build a `.{YAML_EXT}` name from"))
    })?;
    // The project's own spelling of the target, for the report and the refusal.
    let target_rel = rel
        .strip_suffix(&format!(".{RON_EXT}"))
        .map(|stem| format!("{stem}.{YAML_EXT}"))
        .unwrap_or_else(|| target.display().to_string());
    Ok((target, target_rel))
}

/// **A kind's path pattern as the cutover left it**: `play.yaml` → `play.ron`, `maps/<name>.map.yaml` →
/// `maps/<name>.map.yaml`.
///
/// A file the cutover has not converted yet is named the way it always was, so a pattern that only says
/// `.yaml` matches nothing on that project. A pattern holding no `.yaml` (an `oplog.jsonl`, a
/// `references/<file>`) is answered unchanged, so it still matches only what it says.
fn ron_spelling_of(pattern: &str) -> String {
    match pattern.rsplit_once('.') {
        Some((stem, YAML_EXT)) => format!("{stem}.{RON_EXT}"),
        _ => pattern.to_owned(),
    }
}

/// **Every file under `dir`, as a path relative to `root` with `/`**, depth-first, skipping [`SKIP_DIRS`].
///
/// **The walk never leaves the project.** A symlinked folder — or a symlinked file — is skipped outright:
/// following one would convert a RON file *outside* the project, write its YAML out there and move its
/// original out of that folder into the archive, which is a migration of somebody else's directory. A
/// project that really wants a file from elsewhere copies it in.
#[allow(clippy::result_large_err)]
fn walk(
    root: &Path,
    dir: &Path,
    out: &mut Vec<String>,
    seen: &mut Vec<PathBuf>,
    skipped: &mut Vec<(PathBuf, std::io::Error)>,
) -> Result<(), Problem> {
    // A symlinked directory that points at one of its own parents would walk forever.
    let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if seen.contains(&real) {
        return Ok(());
    }
    seen.push(real);
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            // The project's own root failing is the caller's business; a subfolder is not.
            if dir == root {
                return Err(io_problem(dir, e));
            }
            skipped.push((dir.to_path_buf(), e));
            return Ok(());
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                // One unreadable name does not make the folder unreadable.
                skipped.push((dir.to_path_buf(), e));
                continue;
            }
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        // **`symlink_metadata` reads the link, not what it points at**, so a link is recognised before it
        // is followed — and it is never followed.
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk(root, &path, out, seen, skipped)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// One filesystem refusal, naming the folder and why.
fn io_problem(path: &Path, e: std::io::Error) -> Problem {
    Problem::with(
        "a project folder did not read".to_owned(),
        Detail::default()
            .at(Location::file(path.display().to_string()))
            .because(e.to_string())
            .fix("check that the folder is in the project and can be read".to_owned())
            .docs(DOCS),
    )
}

/// **A note's target before #705**: a placement id or a cell, and no role.
///
/// A notes file of `NOTES_VERSION` 1 states these, and a note made of them is migrated into the typed
/// anchors the editor writes now. Frozen here rather than in `blueprint_model`, because the current
/// reader refuses the old shape on purpose (`Notes::parse` is strict): this crate is the one that has to
/// read what a release wrote.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
enum TargetV1 {
    Placement(String),
    Cell(i32, i32),
}

/// A note of a version-1 notes file.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct NoteV1 {
    id: String,
    targets: Vec<TargetV1>,
    text: String,
    state: blueprint_model::notes::State,
    #[serde(default)]
    site: Option<blueprint_model::notes::Site>,
    #[serde(default)]
    history: Vec<blueprint_model::notes::Event>,
}

/// **A version-1 notes file**, as a release wrote it.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct NotesV1 {
    version: u32,
    notes: Vec<NoteV1>,
    #[serde(default = "default_lease")]
    lease_secs: u64,
}

fn default_lease() -> u64 {
    blueprint_model::notes::DEFAULT_LEASE_SECS
}

/// **A notes file as the current `Notes`**, a version-1 file migrated (#705).
///
/// Version 1 named a note's things as `targets`, with no role: each becomes an anchor of
/// [`blueprint_model::notes::Role::Change`], because a person pointing at one thing meant "this is what
/// to work". A version-2 file has nothing to migrate and is written as it stands. A file of any other
/// version is refused by the current reader, and this conversion says so through it rather than guessing.
///
/// **The frozen file is never edited**: `tests/old_data/core-0.3.0/notes.ron` is read as it was written,
/// converted here, and the converted text is what the round-trip tests compare.
#[allow(clippy::result_large_err)]
fn convert_notes(text: &str, file: &str, command: &str) -> Result<Converted, Problem> {
    use blueprint_model::notes::{Anchor, Role, Subject};
    let Ok(v1) = ron::from_str::<NotesV1>(text) else {
        return convert::<Notes>(text, file, command);
    };
    if v1.version != 1 {
        return convert::<Notes>(text, file, command);
    }
    let migrated = Notes {
        version: blueprint_model::notes::NOTES_VERSION,
        notes: v1
            .notes
            .into_iter()
            .map(|n| blueprint_model::notes::Note {
                id: n.id,
                anchors: n
                    .targets
                    .into_iter()
                    .map(|t| Anchor {
                        subject: match t {
                            TargetV1::Placement(p) => Subject::Placement(p),
                            TargetV1::Cell(x, z) => Subject::Cell(x, z),
                        },
                        role: Role::Change,
                    })
                    .collect(),
                text: n.text,
                state: n.state,
                site: n.site,
                picture: None,
                history: n.history,
                auto: false,
            })
            .collect(),
        lease_secs: v1.lease_secs,
    };
    let plain = yaml::to_string(&migrated).map_err(|p| {
        Problem::with(format!("{file} did not write as YAML, so nothing was migrated"), p.detail())
    })?;
    let (written, comments_carried, unplaced) = carry_comments(text, &plain, file);
    let back: Notes = yaml::from_str(&written, file).map_err(|p| {
        Problem::with(
            format!("{file} wrote as YAML and did not read back, so nothing was migrated"),
            p.detail(),
        )
    })?;
    let again = yaml::to_string(&back).map_err(|p| {
        Problem::with(format!("{file} did not write again as YAML, so nothing was migrated"), p.detail())
    })?;
    if again != plain {
        return Err(Problem::with(
            format!("{file} would change value if it were written as YAML, so nothing was migrated"),
            Detail::default()
                .at(Location::file(file.to_owned()))
                .because(first_difference(&plain, &again))
                .fix("a file this build cannot round-trip is left as it is; report it, do not hand-edit it".to_owned())
                .docs(DOCS),
        ));
    }
    Ok(Converted { rom: String::new(), yaml: String::new(), kind: "", comments_carried, unplaced, text: written })
}

/// **The YAML text `text` becomes, its comments placed, or a refusal that says the value would change.**
///
/// The one conversion, and the one place a comment is allowed to touch a file:
///
/// 1. read `text` with the type's RON reader;
/// 2. write it with the one YAML writer;
/// 3. **place the RON comments in that text** (`carry_comments`);
/// 4. **read the commented text back with the type's YAML reader and compare it with the RON value** — so
///    the text that goes to disk, comments and all, is the text that was verified, and a comment that
///    landed inside a value is caught here rather than by a person months later.
///
/// A difference at either step refuses, and the caller writes nothing. `file` is only what a refusal
/// names.
#[allow(clippy::result_large_err)]
pub fn convert<T>(text: &str, file: &str, command: &str) -> Result<Converted, Problem>
where
    T: Serialize + DeserializeOwned,
{
    convert_with::<T>(text, file, command, |_| {})
}

/// **[`convert`], with a change made to the value between the read and the write**: the registry's `path: mob.ron` entries become
/// `mob.yaml` here, so the YAML the registry is written as names the YAML its files are written as. The faithfulness check
/// compares what was written with what was read *after* the change.
#[allow(clippy::result_large_err)]
fn convert_with<T>(text: &str, file: &str, command: &str, fix: impl Fn(&mut T)) -> Result<Converted, Problem>
where
    T: Serialize + DeserializeOwned,
{
    let mut value: T = ron::from_str(text).map_err(|e| {
        Problem::with(
            format!("{file} did not read as RON, so nothing was migrated"),
            Detail::default()
                .at(Location::file(file.to_owned()))
                .because(e.to_string())
                .fix(format!("a file this old is read by the build that wrote it; `{command}` refuses rather than guessing"))
                .docs(DOCS),
        )
    })?;
    fix(&mut value);
    let plain = yaml::to_string(&value).map_err(|p| {
        Problem::with(format!("{file} did not write as YAML, so nothing was migrated"), p.detail())
    })?;
    // **The comments are placed before the check, not after it**, so the bytes that land on disk are the
    // bytes that were compared.
    let (written, comments_carried, unplaced) = carry_comments(text, &plain, file);
    // **Reading the written text is the check a comment cannot pass.** A comment put inside a `|-` block
    // scalar's body becomes part of the string, so this read either refuses the file or answers a value
    // the next step compares.
    let back: T = yaml::from_str(&written, file).map_err(|p| {
        Problem::with(
            format!("{file} wrote as YAML and did not read back, so nothing was migrated"),
            p.detail(),
        )
    })?;
    // **The faithfulness check is a second write, compared with the first.** `PartialEq` is the wrong
    // question for a float: a `NaN` writes out as `.nan` and reads back as the same not-a-number while
    // comparing unequal to itself, so a `!=` would refuse a file that loses nothing. The one writer's own
    // output is deterministic and in the type's field order, so two equal texts mean the same value —
    // and a field lost, a number re-spelled or a tag changed shows up as two different texts.
    let again = yaml::to_string(&back).map_err(|p| {
        Problem::with(format!("{file} did not write again as YAML, so nothing was migrated"), p.detail())
    })?;
    if again != plain {
        return Err(Problem::with(
            format!("{file} would change value if it were written as YAML, so nothing was migrated"),
            Detail::default()
                .at(Location::file(file.to_owned()))
                .because(first_difference(&plain, &again))
                .fix("a file this build cannot round-trip is left as it is; report it, do not hand-edit it".to_owned())
                .docs(DOCS),
        ));
    }
    Ok(Converted { rom: String::new(), yaml: String::new(), kind: "", comments_carried, unplaced, text: written })
}

/// **Where two written texts first disagree**, as a sentence naming the line.
///
/// Both texts are the one writer's output for the same type, so they agree line for line until the field
/// that differs — which means the first line that differs names that field, and nothing here ever slices
/// a string at a byte offset (a window inside a multi-byte character panics).
fn first_difference(before: &str, after: &str) -> String {
    for (n, (a, b)) in before.lines().zip(after.lines()).enumerate() {
        if a != b {
            return format!("line {}: the RON holds `{}` and the YAML reads `{}`", n + 1, a.trim(), b.trim());
        }
    }
    format!(
        "the two texts have {} and {} lines, so a value is missing",
        before.lines().count(),
        after.lines().count()
    )
}

/// **Convert a file by value**: RON into a [`crate::ron_tree::Tree`], written as YAML, the YAML read back and compared.
///
/// For a kind whose type is another crate's, and for a game's own data file (which has no type here at all). A difference
/// refuses, naming the file, and the caller writes nothing.
#[allow(clippy::result_large_err)]
pub fn convert_value(text: &str, file: &str, command: &str) -> Result<Converted, Problem> {
    let tree = crate::ron_tree::parse(text).map_err(|e| {
        Problem::with(
            format!("{file} did not read as RON, so nothing was migrated"),
            Detail::default()
                .at(Location::file(file.to_owned()))
                .because(e)
                .fix(format!("a file this old is read by the build that wrote it; `{command}` refuses rather than guessing"))
                .docs(DOCS),
        )
    })?;
    let plain = yaml::to_string(&tree.to_yaml())
        .map_err(|p| Problem::with(format!("{file} did not write as YAML, so nothing was migrated"), p.detail()))?;
    let (written, comments_carried, unplaced) = carry_comments(text, &plain, file);
    let back = yaml::to_json(&written, file)
        .map_err(|p| Problem::with(format!("{file} wrote as YAML and did not read back, so nothing was migrated"), p.detail()))?;
    if back != tree.to_json() {
        return Err(Problem::with(
            format!("{file} would change value if it were written as YAML, so nothing was migrated"),
            Detail::default()
                .at(Location::file(file.to_owned()))
                .because("the YAML reads to a different value than the RON held".to_owned())
                .fix("the file is not changed; report it with the file".to_owned())
                .docs(DOCS),
        ));
    }
    Ok(Converted { rom: String::new(), yaml: String::new(), kind: "", comments_carried, unplaced, text: written })
}

/// **The YAML text a project file of `kind` becomes**, or a refusal naming the file.
///
/// One arm per kind this crate owns a type for. A kind whose type lives above this crate is refused here
/// rather than guessed at: a mapper's forest, an editor settings file and a game's own data file are read
/// by the crate that declares them, and only that crate can say whether the YAML holds the same value.
#[allow(clippy::result_large_err)]
fn write_kind(kind: &FileKind, text: &str, file: &str, command: &str) -> Result<Converted, Problem> {
    match kind.id {
        "kits" => convert::<Kits>(text, file, command),
        "vocab" => convert::<Vocabularies>(text, file, command),
        "library" => convert::<Library>(text, file, command),
        "policy" => convert::<Policy>(text, file, command),
        "rules" => convert::<Rules>(text, file, command),
        "compositions" => convert::<Compositions>(text, file, command),
        "standards" => convert::<Standards>(text, file, command),
        "repetition" => convert::<RepetitionRules>(text, file, command),
        "rigs" => convert::<Rigs>(text, file, command),
        "notes" => convert_notes(text, file, command),
        "plan" => convert::<Plan>(text, file, command),
        "references" => convert_references(text, file, command),
        "relations" => convert::<Relations>(text, file, command),
        "map" => convert::<Map>(text, file, command),
        "terrain" => convert::<Heightfield>(text, file, command),
        "water_plan" => convert::<WaterPlan>(text, file, command),
        "water_field" => convert::<WaterField>(text, file, command),
        "volume" => convert::<Volume>(text, file, command),
        "data_registry" => convert_with::<DataFiles>(text, file, command, |registry| {
            for entry in &mut registry.files {
                if let Some(stem) = entry.path.strip_suffix(&format!(".{RON_EXT}")) {
                    entry.path = format!("{stem}.{YAML_EXT}");
                }
            }
        }),
        "family_list" => convert::<Family>(text, file, command),
        "agent" => convert::<AgentSettings>(text, file, command),
        "play" => convert::<PlayConfig>(text, file, command),
        "destructible_marks" => convert::<Marks>(text, file, command),
        "destructible_bake" => convert::<Bake>(text, file, command),
        // **A kind whose type lives above this crate is converted by value** ([`crate::ron_tree`]): the YAML is read back and
        // compared with what the RON held, which is the check no type is needed for.
        _ => convert_value(text, file, command),
    }
}

/// **Convert `root`'s project files to YAML**, or refuse and change nothing.
///
/// Every conversion is computed in memory first. Only when all of them are lossless is a single file
/// written; then the RON originals are moved into [`ARCHIVE_DIR`]. So a refusal leaves the project
/// byte for byte as it was, and a success leaves no `.ron` project file behind.
///
/// **Every kind is converted**: one whose type this crate has as that type, any other by value ([`convert_value`]).
#[allow(clippy::result_large_err)]
pub fn migrate(root: &Path) -> Result<Report, Problem> {
    migrate_as(root, COMMAND)
}

/// **The same, naming `command` in what it says**: what `bevy_dark_factory migrate <folder>` runs.
#[allow(clippy::result_large_err)]
pub fn migrate_as(root: &Path, command: &str) -> Result<Report, Problem> {
    migrate_where(root, command, |_| true)
}

/// **`root` as the filesystem spells it**, so every containment test compares like with like.
///
/// A caller may hand this the path a person typed — `bevy_dark_factory migrate .` is the natural way to run it from inside a
/// project — and `Path::starts_with` is a plain component comparison: a registered file's canonical path does not start with `.`,
/// so every file a `data.yaml` names looked "outside the project" and the command refused a project it should have converted.
/// The root is resolved once, in `migrate_where`, and every path compared against it is resolved the same way.
fn resolved(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

/// **Every registry in `root` names the `.ron` files it registers**, whatever spelling the registry itself is in.
///
/// A registry the cutover has not reached is RON (`<kit>/data.ron`); one it has is YAML (`data.yaml`) and may still name a `.ron`
/// file, which is what a person half-migrating by hand leaves behind. Both are read, because the question a refusal and a
/// conversion both ask is "does this registry name a file that is still RON", and a registry's own spelling cannot answer it.
///
/// A registry that does not read at all names nothing: its own reader says so, and this is not the place to report it a second
/// time.
fn registries(dirs: &[PathBuf]) -> Vec<DataFiles> {
    let mut out = Vec::new();
    for dir in dirs {
        for name in [format!("data.{YAML_EXT}"), format!("data.{RON_EXT}")] {
            let Ok(text) = std::fs::read_to_string(dir.join(&name)) else { continue };
            // **The path each entry names is what this is for**, so a registry whose registry-level version is not this
            // build's is still read for its paths: a version bump must not hide a file that is about to be orphaned.
            let Ok(files) = blueprint_model::yaml::from_str::<DataFiles>(&text, &name).or_else(|_| ron::from_str::<DataFiles>(&text)) else {
                continue;
            };
            out.push(files);
        }
    }
    out
}

/// The folder every registry of a project lives in: `<root>/assets/blueprint` and each kit under it.
fn registry_dirs(root: &Path) -> Vec<PathBuf> {
    let blueprint = root.join(BLUEPRINT_DIR);
    let mut dirs = vec![blueprint.clone()];
    if let Ok(entries) = std::fs::read_dir(&blueprint) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && !SKIP_DIRS.contains(&entry.file_name().to_string_lossy().as_ref()) {
                dirs.push(path);
            }
        }
    }
    dirs.sort();
    dirs
}

/// **The game's own data files that a registry registers and that are still RON**, as plan entries of kind `game_data`.
///
/// A registry (`<kit>/data.ron`, or its `data.yaml`) lists tuning files by a path relative to itself. Each `.ron` one is converted
/// by value with its registry, so the registry and its files move together; a file that does not exist is skipped (the registry's
/// own load names it), and one that lies outside the project is refused rather than moved from somewhere this migration was not
/// pointed at.
#[allow(clippy::result_large_err)]
pub(crate) fn registered_data_files(root: &Path) -> Result<Vec<Planned>, Problem> {
    let Some(kind) = KINDS.iter().find(|k| k.id == "game_data") else { return Ok(Vec::new()) };
    let mut out: Vec<Planned> = Vec::new();
    for dir in registry_dirs(root) {
        for files in registries(std::slice::from_ref(&dir)) {
            for entry in &files.files {
                if !entry.path.ends_with(&format!(".{RON_EXT}")) {
                    continue;
                }
                let joined = dir.join(&entry.path);
                // **`root` is resolved by `migrate_where` and `leftover`**, and so is the target, so `migrate .` and
                // `migrate /abs/path` decide the same thing.
                let Some(target) = normalised(&joined).map(|t| resolved(&t)).filter(|t| t.starts_with(root)) else {
                    return Err(outside_problem(&dir, &entry.path));
                };
                // **A symlinked file is skipped, not followed**: the walk refuses to leave the project that way, and a
                // registered path that is a link out of it would convert a file in somebody else's directory and move the link's
                // original into this project's archive.
                if std::fs::symlink_metadata(&joined).is_ok_and(|m| m.file_type().is_symlink()) {
                    continue;
                }
                if !target.is_file() || out.iter().any(|(p, _, _)| *p == target) {
                    continue;
                }
                let shown = target.strip_prefix(root).unwrap_or(&target).to_string_lossy().replace('\\', "/");
                out.push((target, shown, kind));
            }
        }
    }
    Ok(out)
}

/// The refusal a registered file outside the project gets, naming the registry and the path it holds.
fn outside_problem(dir: &Path, path: &str) -> Problem {
    Problem::with(
        format!("{} registers `{path}`, which is outside the project, so nothing was migrated", dir.display()),
        Detail::default()
            .at(Location::file(dir.display().to_string()))
            .because("a migration moves only the files inside the project it was pointed at".to_owned())
            .fix("convert that file by hand and point the registry at the YAML".to_owned())
            .docs(DOCS),
    )
}

/// **`problem`, said about `path`**: the YAML reader names the file it was given, which for a registry's rewrite is the leaf
/// path it is relative to, not the registry on disk a person has to go and open.
fn rewrap(problem: Problem, path: &Path) -> Problem {
    let mut detail = problem.detail();
    detail.where_ = Some(Location::file(path.display().to_string()));
    Problem::with(problem.what.clone(), detail)
}

/// **A registry already written as YAML whose `path:` lines still say `.ron`**, rewritten to name the YAML its files become.
///
/// The RON registry converts through its type, which is where its paths are rewritten. A registry the cutover has already
/// reached is `data.yaml`, and [`plan`] never sees it — nothing about it is RON — so a person's half-migrated project (or a
/// hand-written registry) would keep naming a file the migration is about to move. This is the same rewrite by the one YAML
/// surgery every leaf edit goes through, so the registry's comments and layout survive, and the result is read back as
/// [`DataFiles`] and compared with what was intended before it is written.
///
/// Answers `(path on disk, path relative to the root, new text)` for each registry that needed one.
#[allow(clippy::result_large_err)]
fn rewritten_registries(root: &Path, command: &str) -> Result<Vec<(PathBuf, String, String)>, Problem> {
    let mut out = Vec::new();
    for dir in registry_dirs(root) {
        let path = dir.join(format!("data.{YAML_EXT}"));
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(before) = blueprint_model::yaml::from_str::<DataFiles>(&text, &format!("data.{YAML_EXT}")) else { continue };
        if !before.files.iter().any(|f| f.path.ends_with(&format!(".{RON_EXT}"))) {
            continue;
        }
        // **Every path is rewritten in the text, not in the value**, so a registry's comments and its `bounds` blocks are the
        // bytes they were. Each leaf is found by the walk that names it (`files[3].path`), which is what `set_leaf` uses.
        let mut rewrite = std::borrow::Cow::Borrowed(text.as_str());
        for (leaf, token) in blueprint_model::yaml::leaves(&text) {
            if !leaf.ends_with(".path") || !token.trim_matches('"').ends_with(&format!(".{RON_EXT}")) {
                continue;
            }
            let stem = token.trim_matches('"').trim_end_matches(&format!(".{RON_EXT}"));
            let yaml = format!("{stem}.{YAML_EXT}");
            let changed = blueprint_model::yaml_surgery::set(&rewrite, &leaf, blueprint_model::yaml_surgery::Value::Str(yaml.clone()), None)
                .map_err(|p| rewrap(p, &path))?;
            rewrite = std::borrow::Cow::Owned(changed);
        }
        // **The rewrite is read back and compared**, the same check every converted file gets: a registry whose paths do not
        // say what this wrote is refused rather than landing.
        let after = blueprint_model::yaml::from_str::<DataFiles>(&rewrite, &format!("data.{YAML_EXT}")).map_err(|p| rewrap(p, &path))?;
        for (was, now) in before.files.iter().zip(&after.files) {
            let expected = was.path.strip_suffix(&format!(".{RON_EXT}")).map_or_else(|| was.path.clone(), |stem| format!("{stem}.{YAML_EXT}"));
            if now.path != expected || now.id != was.id {
                return Err(Problem::with(
                    format!("{} would change the registry it names files in, so nothing was migrated", path.display()),
                    Detail::default()
                        .at(Location::file(path.display().to_string()))
                        .because(format!("`{}` became `{}` where `{expected}` was meant", was.path, now.path))
                        .fix(format!("write the registry's `path:` lines as `.{YAML_EXT}` by hand, then run `{command}` again"))
                        .docs(DOCS),
                ));
            }
        }
        if after.files.len() != before.files.len() {
            return Err(Problem::with(
                format!("{} lost an entry when its paths were rewritten, so nothing was migrated", path.display()),
                Detail::default().at(Location::file(path.display().to_string())).because(format!("{} entries became {}", before.files.len(), after.files.len())).docs(DOCS),
            ));
        }
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        out.push((path, rel, rewrite.into_owned()));
    }
    Ok(out)
}

/// **A path with its `.` and `..` resolved by name**, without touching the disk; `None` when it climbs above its start.
fn normalised(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// **The one migration body**: every file `wants` accepts, converted or nothing written at all.
#[allow(clippy::result_large_err)]
fn migrate_where(
    root: &Path,
    command: &str,
    wants: impl Fn(&FileKind) -> bool,
) -> Result<Report, Problem> {
    // **The root as the filesystem spells it**, so `migrate .` and `migrate /abs/path` decide the same thing, and so a path a
    // registry names is compared with the project it is really in.
    let root = resolved(root);
    let root = root.as_path();
    let (planned, unread) = plan_all(root)?;
    let plan: Vec<_> = planned.into_iter().filter(|(_, _, kind)| wants(kind)).collect();
    let mut converted: Vec<Converted> = Vec::new();
    let mut pending: Vec<(PathBuf, String, PathBuf)> = Vec::new();
    let mut unplaced = Vec::new();
    for (path, rel, kind) in &plan {
        let (target, target_rel) = target_of(root, path, rel, kind)?;
        let text = std::fs::read_to_string(path).map_err(|e| io_problem(path, e))?;
        let mut done = write_kind(kind, &text, rel, command)?;
        // **Nothing is replaced.** A `kits.yaml` already beside its RON is a file a person made, and the
        // migration refuses rather than writing over it.
        if target.exists() {
            return Err(Problem::with(
                format!("{} already exists, so nothing was migrated", target_rel),
                Detail::default()
                    .at(Location::file(target_rel.clone()))
                    .because(format!("`{rel}` converts to a name a file is already at"))
                    .fix("move or delete the existing file, then run the migration again".to_owned())
                    .docs(DOCS),
            ));
        }
        // **Two files that become one board are refused**: a map's references in both spellings would write one file twice.
        if let Some(first) = converted.iter().find(|c| c.yaml == target_rel) {
            return Err(Problem::with(
                format!("{rel} and {} both become {target_rel}, so nothing was migrated", first.rom),
                Detail::default()
                    .at(Location::file(target_rel.clone()))
                    .because("a map's level has one board".to_owned())
                    .fix("keep the references file that is right, move the other out of the project, then run the migration again".to_owned())
                    .docs(DOCS),
            ));
        }
        unplaced.append(&mut done.unplaced);
        done.rom = rel.clone();
        done.yaml = target_rel;
        done.kind = kind.id;
        pending.push((path.clone(), done.text.clone(), target));
        converted.push(done);
    }

    // **A registry already in YAML is rewritten too**, for the `.ron` paths it still names: a project half migrated by hand
    // would otherwise convert its tuning files and leave the registry pointing at names that are no longer there.
    let rewritten = rewritten_registries(root, command)?;
    // **Nothing is written until every file has converted.** Past this line a conversion that failed is
    // impossible, so the writes cannot leave a project half in one spelling.
    let mut written: Vec<&PathBuf> = Vec::new();
    for (_, yaml_text, target) in &pending {
        let step = match target.parent() {
            Some(parent) => std::fs::create_dir_all(parent).map_err(|e| io_problem(parent, e)),
            None => Ok(()),
        }
        .and_then(|()| blueprint_model::atomic_file::write_new(target, yaml_text).map_err(|e| io_problem(target, e)));
        if let Err(problem) = step {
            // **A write that fails midway takes back the YAML already written**, so a rerun is not refused with "already exists".
            for done in written {
                let _ = std::fs::remove_file(done);
            }
            return Err(problem);
        }
        written.push(target);
    }
    // **A registry that is rewritten is restored if a later step fails**, the same rule the new YAML files are: these are the only
    // files the command replaces rather than creates, so they are the only ones that need their old text kept. Read before the first
    // write, so a rollback puts back what was there and not what this run made.
    let mut originals: Vec<(&PathBuf, String)> = Vec::new();
    for (path, _, _) in &rewritten {
        match std::fs::read_to_string(path) {
            Ok(text) => originals.push((path, text)),
            Err(e) => {
                let problem = io_problem(path, e);
                for done in &written {
                    let _ = std::fs::remove_file(done);
                }
                return Err(problem);
            }
        }
    }
    for (path, _, text) in &rewritten {
        // The registry keeps its name: it is replaced, not created, and its text was read back and compared above.
        if let Err(problem) = blueprint_model::atomic_file::write(path, text).map_err(|e| io_problem(path, e)) {
            // **Both halves come back**: the new YAML this run wrote, and every registry it had already rewritten.
            for done in &written {
                let _ = std::fs::remove_file(done);
            }
            for (path, original) in &originals {
                let _ = blueprint_model::atomic_file::write(path, original);
            }
            return Err(problem);
        }
    }
    let archive = root.join(ARCHIVE_DIR);
    for (path, _, _) in &pending {
        let rel = path.strip_prefix(root).unwrap_or(path);
        let into = archive.join(rel);
        if let Some(parent) = into.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_problem(parent, e))?;
        }
        // A second migration of a project that already has an archive keeps the newer copy beside the
        // older one rather than replacing what a person may still want to diff.
        let into = unique_path(&into)?;
        // **Copied whole, then removed**, never renamed: the archive copy is a complete file (written beside
        // its final name and renamed into it by `atomic_file`) before the original is touched, so a failure
        // at any point leaves the original in place.
        // **A failure here is after every file is written and every registry rewritten**, so both are put back: a project left half
        // migrated is the one outcome a person cannot repair by hand, and a registry naming a `.yaml` whose `.ron` is still beside it
        // would read as a project this build refuses.
        let archived = std::fs::read(path)
            .map_err(|e| io_problem(path, e))
            .and_then(|bytes| blueprint_model::atomic_file::write_new(&into, bytes).map_err(|e| io_problem(&into, e)))
            .and_then(|()| std::fs::remove_file(path).map_err(|e| io_problem(path, e)));
        if let Err(problem) = archived {
            for (path, original) in &originals {
                let _ = blueprint_model::atomic_file::write(path, original);
            }
            return Err(problem);
        }
    }
    // **A rewritten registry is reported among the converted files**: it changed, and a report that left it out would make a
    // person diff the project to find out what the command did. It is not archived — it was YAML already, so there is no
    // original to keep — which is what `rom` being empty says.
    for (path, rel, _) in &rewritten {
        converted.push(Converted { rom: String::new(), yaml: rel.clone(), kind: "data_registry", comments_carried: 0, unplaced: Vec::new(), text: std::fs::read_to_string(path).unwrap_or_default() });
    }
    Ok(Report { converted, unplaced, archived_at: ARCHIVE_DIR.to_owned(), unread })
}

/// `path`, or `path.1`, `path.2`, … — the first name beside it that is not taken.
///
/// Answers a `Result` rather than panicking on an exhausted search: a folder with every one of
/// [`ARCHIVE_COPIES`] names taken is a refusal a person can act on, not a crash.
#[allow(clippy::result_large_err)]
fn unique_path(path: &Path) -> Result<PathBuf, Problem> {
    if !path.exists() {
        return Ok(path.to_path_buf());
    }
    for n in 1..=ARCHIVE_COPIES {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return Err(Problem::new(format!("{} has no file name to archive under", path.display())));
        };
        let candidate = path.with_file_name(format!("{name}.{n}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(Problem::with(
        format!("{} already has {ARCHIVE_COPIES} archived copies", path.display()),
        Detail::default()
            .at(Location::file(path.display().to_string()))
            .because("every name the archive could take beside it is used")
            .fix("move the older copies out of the archive, then run the migration again".to_owned())
            .docs(DOCS),
    ))
}

/// **How many copies of one file the archive keeps beside each other.** A migration run more than this
/// many times over the same project is a mistake to fix rather than a name to invent.
const ARCHIVE_COPIES: usize = 99;

/// **`written`, with each RON comment `text` holds placed above the line it was written about**; and the
/// comments that had no place, with why.
///
/// **A comment can only go where a YAML parser will not read it as content**, so the lines a comment may
/// sit above are first narrowed to the ones that open a field or an item: a line inside a `|-` block
/// scalar is the *body of a string*, and inserting `# …` there changes the string's value. That is what
/// [`content_lines`] answers, and it is why the caller reads the commented text back as the type before
/// anything is written.
///
/// Both texts are walked **in field order**, with a cursor that only moves forward: a type names its
/// fields once at each level, so a comment above a RON field means the next YAML line that opens a field
/// of that name — never one further down that happens to repeat the word.
fn carry_comments(text: &str, written: &str, file: &str) -> (String, usize, Vec<Unplaced>) {
    let lines: Vec<String> = written.lines().map(str::to_owned).collect();
    let openable = content_lines(&lines);
    let mut placements: Vec<(usize, Vec<String>)> = Vec::new();
    // **Headers go above everything**, gathered separately: an insertion at index 0 is displaced by any
    // other insertion at 0.
    let mut headers: Vec<String> = Vec::new();
    let mut unplaced = Vec::new();
    // **The cursor**, so the walk is in field order and never looks back.
    let mut cursor = 0usize;
    for comment in ron_comments(text) {
        let Some(key) = comment.key else {
            if comment.header {
                headers.extend(comment.lines.iter().map(|l| format!("# {}", l.trim_end())));
            } else if let Some(name) = comment.item_name.as_deref().and_then(|n| item_line(&lines, &openable, n)) {
                let indent: String = lines[name].chars().take_while(|c| *c == ' ').collect();
                placements.push((name, comment.lines.iter().map(|l| format!("{indent}# {}", l.trim_end())).collect()));
                cursor = name;
            } else if comment.above_an_element {
                unplaced.push(Unplaced {
                    file: file.to_owned(),
                    comment: comment.lines.join(" "),
                    why: "it stands above a list item or a closing bracket rather than a field, and YAML \
                          has no field at that place to put it above"
                        .to_owned(),
                });
            } else {
                unplaced.push(Unplaced {
                    file: file.to_owned(),
                    comment: comment.lines.join(" "),
                    why: "it stands after the file's last field, so there is nothing to hang it above"
                        .to_owned(),
                });
            }
            continue;
        };
        match opening_line(&lines, &openable, &key, cursor) {
            Some(at) => {
                let indent: String = lines[at].chars().take_while(|c| *c == ' ').collect();
                placements.push((at, comment.lines.iter().map(|l| format!("{indent}# {}", l.trim_end())).collect()));
                cursor = at;
            }
            None => unplaced.push(Unplaced {
                file: file.to_owned(),
                comment: comment.lines.join(" "),
                why: format!("the YAML the writer emits has no `{key}` field to put it above"),
            }),
        }
    }
    // **Every comment that found a place**: a header is one, so it counts here and not only above a field.
    let carried = placements.len() + usize::from(!headers.is_empty());
    // Reversed first, so two comments above one line keep the order they were written in once both are inserted.
    placements.reverse();
    placements.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut lines: Vec<String> = lines;
    for (at, block) in placements {
        for (n, line) in block.into_iter().enumerate() {
            lines.insert(at + n, line);
        }
    }
    // The header is the file's first block, in the order the RON wrote it.
    for (n, line) in headers.into_iter().enumerate() {
        lines.insert(n, line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    (out, carried, unplaced)
}

/// **The indices of the lines a comment may be inserted above**: every line that is not the body of a
/// block scalar.
///
/// The YAML writer puts a multi-line string in a `|-` (or `|`, `>`) block, whose body is the string's own
/// text — so a body line that reads `status: done` is content, and a `# …` inserted above it would become
/// part of the string. A block opens on a line whose value ends in a block indicator, and its body is the
/// run of following lines indented deeper than it; the first line that is not deeper ends the block.
fn content_lines(lines: &[String]) -> Vec<usize> {
    let mut openable = Vec::with_capacity(lines.len());
    let mut block: Option<usize> = None;
    for (at, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if let Some(owner) = block {
            // **A blank line inside a block is still content**, and a deeper one is too.
            if trimmed.is_empty() || indent > owner {
                continue;
            }
            block = None;
        }
        if opens_a_block(trimmed) {
            block = Some(indent);
        }
        openable.push(at);
    }
    openable
}

/// **Whether this line's value starts a block scalar**: `note: |-`, `note: >-`, `note:` `|`.
fn opens_a_block(trimmed: &str) -> bool {
    let Some((_, value)) = trimmed.split_once(':') else { return false };
    let value = value.trim();
    matches!(value, "|" | "|-" | "|+" | ">" | ">-" | ">+")
        || value.split_whitespace().next().is_some_and(|v| matches!(v, "|" | "|-" | "|+" | ">" | ">-" | ">+"))
}

/// **The index of the list item named `name`**: the first line in `openable` that opens an item with
/// exactly that name. **`- name: wall` is not `- name: wall_module`** — a prefix match confuses the two,
/// and the file still reads, so nothing else would catch it.
fn item_line(lines: &[String], openable: &[usize], name: &str) -> Option<usize> {
    let opening = format!("- name: {name}");
    openable.iter().copied().find(|at| {
        let trimmed = lines[*at].trim_start();
        trimmed == opening || trimmed.starts_with(&format!("{opening} "))
    })
}

/// **The index of the line that opens the field `key`**, or `None` when the writer emitted no such field.
///
/// Two cases, because a project file nests:
///
/// - **`key` occurs once** — `scp1048_ear` names one rig — so the line is that one, whatever the cursor
///   says. A single monotonic cursor would otherwise fail here: a comment above a `slots:` list moves the
///   cursor into that rig's body, and the next sibling rig opens *before* where the search had reached.
/// - **`key` occurs more than once** — `slots:` under every rig — so the walk is in field order: the first
///   occurrence at or after `from`, which is what makes a repeated field name land on the next one and
///   never on an earlier one.
///
/// Only a line [`content_lines`] kept is considered, so a `status:` inside a block scalar's body is never
/// mistaken for a field.
fn opening_line(lines: &[String], openable: &[usize], key: &str, from: usize) -> Option<usize> {
    let opening = format!("{key}:");
    let opens = |at: usize| {
        let trimmed = lines[at].trim_start();
        trimmed.strip_prefix("- ").unwrap_or(trimmed).starts_with(&opening)
    };
    let all: Vec<usize> = openable.iter().copied().filter(|at| opens(*at)).collect();
    match all.len() {
        0 => None,
        1 => all.first().copied(),
        _ => all.iter().copied().find(|at| *at >= from),
    }
}

/// **One RON comment, and where it stands relative to the file's fields.**
///
/// RON puts a comment in only four positions, and the YAML writer can carry the first two:
///
/// - **above a field** (`// the lattice` over `patches:`) — carried above that field;
/// - **before the file's first field** (a header describing the whole file) — carried at the top;
/// - **above a list item or a closer** — YAML has no field there, so it is listed as unplaced;
/// - **after the file's last field** — nothing to hang it from, so it is listed as unplaced.
pub struct Comment {
    /// The comment's lines, each already trimmed of its `//`. A blank `//` line stays as an empty
    /// string, so a paragraph break survives into the YAML exactly where the author put it.
    pub lines: Vec<String>,
    /// The field name the next line opens (`patches`), or `None` when the next line opens no field.
    pub key: Option<String>,
    /// **Whether it describes the whole file**: it stands before the file's first field, above the
    /// struct's `(`. That is a header, and it goes at the top of the YAML, which means the same thing.
    pub header: bool,
    /// **Whether it stands above a list item or a closer** (`( …` inside `patches: [`, or `]`). An item
    /// that names itself (`( name: "marking", … )`) can still be found in the YAML, by that name; a
    /// closer, and an item with no name, cannot, and is listed instead of being guessed at.
    pub above_an_element: bool,
    /// **The `name` of the list item it stands above**, when the item declares one: `marking` for
    /// `( name: "marking", note: … )`. This is what lets a comment above a list item find its item in
    /// the YAML, where the item is `- name: marking`.
    pub item_name: Option<String>,
}

fn ron_comments(text: &str) -> Vec<Comment> {
    let all: Vec<&str> = text.lines().collect();
    let mut out: Vec<Comment> = Vec::new();
    // **The comment run being read**, as its lines. A run ends at the first line that is not a comment.
    let mut run: Option<Vec<String>> = None;
    let mut pending_block = false;
    // **Whether a field has been opened yet**, which is what tells a header from a footer.
    let mut seen_field = false;

    // One run, standing above `all[at]` (or above nothing, at the file's end).
    let flush = |run: &mut Option<Vec<String>>, at: Option<usize>, seen_field: bool, out: &mut Vec<Comment>| {
        let Some(lines) = run.take() else { return };
        if lines.iter().all(|l| l.is_empty()) {
            return;
        }
        let (key, header, above_an_element, item_name) = match at {
            Some(at) => {
                let line = all[at].trim_start();
                match field_name(line) {
                    Some(key) => (Some(key), false, false, None),
                    None if !seen_field && line.starts_with('(') => (None, true, false, None),
                    None => (None, false, true, item_name_from(&all, at)),
                }
            }
            None => (None, !seen_field, false, None),
        };
        out.push(Comment { lines, key, header, above_an_element, item_name });
    };

    for (at, line) in all.iter().enumerate() {
        let mut trimmed = line.trim_start();
        // **A block comment is a comment** (review M4): its lines join the run above the next field, a one-line `/* x */` ends on
        // its own line, and whatever follows the `*/` on that line is read as code.
        if pending_block {
            let (inside, ended) = match trimmed.find("*/") {
                Some(i) => (&trimmed[..i], true),
                None => (trimmed, false),
            };
            run.get_or_insert_with(Vec::new).push(inside.trim_start_matches('*').trim().to_owned());
            if !ended {
                continue;
            }
            pending_block = false;
            trimmed = trimmed[trimmed.find("*/").map_or(0, |i| i + 2)..].trim_start();
            if trimmed.is_empty() {
                continue;
            }
        } else if let Some(body) = trimmed.strip_prefix("/*") {
            match body.find("*/") {
                Some(i) => {
                    run.get_or_insert_with(Vec::new).push(body[..i].trim().to_owned());
                    trimmed = body[i + 2..].trim_start();
                    if trimmed.is_empty() {
                        continue;
                    }
                }
                None => {
                    run.get_or_insert_with(Vec::new).push(body.trim_start_matches('*').trim().to_owned());
                    pending_block = true;
                    continue;
                }
            }
        }
        if let Some(rest) = trimmed.strip_prefix("//") {
            run.get_or_insert_with(Vec::new).push(rest.trim().to_owned());
            continue;
        }
        // **A blank line does not end a run.** A comment separated from its field by a blank line is an
        // ordinary style, and treating it as the end is what reported a field's own comment as a footer.
        if trimmed.is_empty() {
            continue;
        }
        let trailing = trailing_comment(trimmed);
        let code = trailing.map_or(trimmed, |(code, _)| code);
        let key = field_name(code);
        if key.is_some() {
            seen_field = true;
        }
        flush(&mut run, Some(at), seen_field, &mut out);
        // **A trailing same-line comment** (`scale: 2.0, // metres`) stands above the field it was written beside; one beside no
        // field (a closer, a list item) is listed rather than dropped.
        if let Some((_, comment)) = trailing {
            let lines = vec![comment.trim().to_owned()];
            out.push(match key {
                Some(key) => Comment { lines, key: Some(key), header: false, above_an_element: false, item_name: None },
                None => Comment { lines, key: None, header: false, above_an_element: true, item_name: item_name_from(&all, at) },
            });
        }
    }
    flush(&mut run, None, seen_field, &mut out);
    out
}

/// **Split a code line at a `//` that is not inside a string**: `(code, comment)`, or `None` when the line has no trailing comment.
fn trailing_comment(line: &str) -> Option<(&str, &str)> {
    let mut in_string = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if in_string {
            match (escaped, *b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
        } else if *b == b'"' {
            in_string = true;
        } else if *b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            let code = line[..i].trim_end();
            return (!code.is_empty()).then(|| (code, &line[i + 2..]));
        } else if *b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            // **A block comment after code** (`scale: 2.0, /* metres */`) is a comment too: it is carried above its field like a
            // trailing `//`, and one that never closes gives back everything after the `/*` so the migration lists it rather than
            // dropping it. Before this the `/*` was taken for part of the code and the comment was lost.
            let code = line[..i].trim_end();
            let rest = &line[i + 2..];
            let body = rest.strip_suffix("*/").unwrap_or(rest).trim();
            return (!code.is_empty()).then_some((code, body));
        }
    }
    None
}

/// **The field name a RON line opens**, or `None` for a line that opens no field.
///
/// `patches: [` opens `patches`. A constructor's argument list (`Some("x")`) and a tuple field
/// (`of: "chair@1"`) both read as `name:`, which is why only a name of letters, digits and underscores
/// counts: `Some("x")` opens nothing, `of: "chair@1"` opens `of`.
fn field_name(trimmed: &str) -> Option<String> {
    let (name, _) = trimmed.split_once(':')?;
    let name = name.trim();
    // **A map key is quoted in RON and plain in YAML**: `"researcher": (` becomes `researcher:`. Both
    // spellings name the same field, so both are read here or a rig's own comment is taken for a
    // comment above a list item.
    let name = match name.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(inner) => inner,
        None => name,
    };
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !matches!(name, "true" | "false");
    ok.then(|| name.to_owned())
}

/// **The `name` the list item opening at `all[at]` declares**, or `None` for an item that names nothing.
///
/// A RON item's name may be on the line that opens it (`( name: "marking", … )`) or the next one
/// (`(`, then `name: "marking",`), which is how a long token is written. So the item's own lines —
/// those before its `)` — are searched for the first `name:`.
fn item_name_from(all: &[&str], at: usize) -> Option<String> {
    let opening = all.get(at)?.trim_start();
    if !opening.starts_with('(') {
        return None;
    }
    // The name is in the item's own lines: those before the line that closes it.
    for line in &all[at..] {
        let line = line.trim_start();
        if line != opening && line.starts_with(')') {
            break;
        }
        if let Some(value) = line.strip_prefix("( name:").or_else(|| line.strip_prefix("name:")) {
            let quoted = value.trim_start().strip_prefix('"')?;
            let (text, _) = quoted.split_once('"')?;
            return (!text.is_empty()).then(|| text.to_owned());
        }
    }
    None
}

/// **Read `text` as a `T` from the RON an earlier release wrote**, which is what a frozen fixture is.
///
/// The migration's own reader, exposed so a test that holds a release's file can say what value it held
/// before comparing it with the YAML the migration wrote. It is the only reader of the old spelling left
/// in the workspace, and it lives here for the reason this crate exists: nothing in a running program
/// reads RON any more, and a fixture is not a running program.
pub fn read_ron<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    ron::from_str(text).map_err(|e: ron::error::SpannedError| e.to_string())
}

/// **Whether `text` also reads as a RON document**, which after the cutover nothing should.
///
/// The cutover's whole claim is one spelling per file, and a reader that took both would be the second
/// path it exists to remove. So a test can write what this build writes and ask this whether the old
/// reader would have taken it too: a YAML document that also reads as RON means a kind kept its old
/// reader beside its new one.
pub fn reads_as_ron(text: &str) -> bool {
    ron::from_str::<ron::Value>(text).is_ok()
}

/// **One project file's text, as YAML, from the RON it was written in** — the conversion [`migrate`] runs,
/// for one file a caller already holds in memory.
///
/// Answers the text and the name it would be written at (`kits.ron` → `kits.yaml`), or a refusal naming
/// the file. This exists for the two callers that are not a folder walk: the frozen fixtures a release
/// wrote (`tests/old_data.rs`), which are checked as the type reads them *today*, and a game's own data
/// file, whose type lives above this crate and which is therefore refused by name rather than guessed at.
///
/// **A file whose kind this crate cannot read is refused, not passed through.** The conversion is the
/// same one [`migrate`] runs, so a value that would change here is a value that would change there.
#[allow(clippy::result_large_err)]
pub fn written_as_yaml(rel: &str, text: &str, command: &str) -> Result<(String, String), Problem> {
    // **The name a frozen fixture carries is the project-relative one** (`kits.yaml`, `site/library.yaml`),
    // and a [`Base::Blueprint`] pattern hangs from `assets/blueprint`, so both spellings are tried. The root
    // itself is the other base, whose patterns are already project-relative.
    let kind = kind_of_rel(rel)
        .or_else(|| kind_of_rel(&format!("{BLUEPRINT_DIR}/{rel}")))
        .or_else(|| kind_of_rel(rel.trim_start_matches(&format!("{BLUEPRINT_DIR}/"))))
        .ok_or_else(|| {
        Problem::with(
            format!("{rel} is not a project file this build names"),
            Detail::default()
                .at(Location::file(rel.to_owned()))
                .because("no kind's path pattern matches it, so its type is unknown".to_owned())
                .fix(format!("run `{command}`, which converts what it knows and names what it does not"))
                .docs(DOCS),
        )
    })?;
    let done = write_kind(kind, text, rel, command)?;
    // A references file is written as the board of its map's level, wherever the map's level will be: no project folder is in hand here,
    // so it is the level in no region.
    let yaml = if kind.id == LEGACY_REFERENCES.id {
        let map = legacy_map_of(rel).ok_or_else(|| Problem::new(format!("{rel} is not a references file of a map")))?;
        board::file_of(&format!("{}/{}/{map}", blueprint_model::design::DESIGN_DIR, blueprint_model::design::LEVELS_DIR))
    } else {
        rel.strip_suffix(&format!(".{RON_EXT}"))
            .map(|stem| format!("{stem}.{YAML_EXT}"))
            .unwrap_or_else(|| rel.to_owned())
    };
    Ok((yaml, done.text))
}

/// **The refusal an open raises when `root` still holds a RON project file**: the file, and the command
/// that fixes it. `None` for a project that is already YAML.
///
/// This is the one decision, so the editor, the command line and an agent cannot disagree about what an
/// old project is.
///
/// **`command` is the caller's**, because the layer that reads the refusal is the layer that knows what
/// binary a person types: this crate must not name an engine crate (`tests/engine_free.rs`), and a
/// refusal naming a command that does not exist is a worse answer than one naming none.
///
/// **A folder that cannot be read does not hide the project.** The walk answers a refusal for a folder it
/// cannot list, and an unmigrated project's whole worth is that it still opens: so an unreadable
/// subfolder is *skipped* here and the other files still decide. A project with nothing readable is no
/// project, and the open that follows says why with its own words.
#[allow(clippy::result_large_err)]
pub fn leftover(root: &Path, command: &str) -> Result<Option<Problem>, Problem> {
    let root = resolved(root);
    // **The one list**: a kind's own files plus the ones a `data.yaml` names, so a project whose registry holds `mob.ron` refuses
    // the open naming that file rather than opening and failing later in `data_set`.
    let plan = plan_all(&root)?.0;
    // **Every kind refuses an open**: nothing reads RON any more, so a `.ron` file a kind names is a file no reader will take.
    let Some((_, rel, _)) = plan.first() else { return Ok(None) };
    let rel = rel.clone();
    Ok(Some(Problem::with(
        format!("{rel} is still RON, so this project has not been migrated"),
        Detail::default()
            .at(Location::file(rel.clone()))
            .because(format!(
                "the editor reads and writes YAML now, and a project holding `.{RON_EXT}` files is the spelling it no longer reads"
            ))
            .fix(format!("run `{command}`, then open it again"))
            .docs(DOCS),
    )))
}
