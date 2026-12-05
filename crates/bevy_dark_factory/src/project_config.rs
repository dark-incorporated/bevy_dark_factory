//! **The project configuration screen: which family crates the project uses, with the verdict of the
//! file that says so** (UI-74, #252).
//!
//! Opened from the settings screen's *Project configuration* button (and by [`OpenProjectConfig`]) in a
//! project that is open. It lists every crate the editor can host (`family_host::KNOWN`), one switch each,
//! on while the project's `family.yaml` names it. A switch rewrites `family.yaml` atomically with the crate
//! added or taken out, every other crate in the order the file has them, and then reads the file back
//! through the reload contract's own check (`reload_check::check`, kind `family_list`) and records the
//! verdict where `blueprint_state.reloads` and the reload panel read it. The screen shows that verdict
//! under the switches: *applied*, or the refusal with the file and the field.
//!
//! # Validation, in the words of `Family::problems`
//!
//! A crate the project lists that this build was compiled without is a problem the file can carry (the
//! game may use it; the editor cannot host its panel), so it is shown on the crate's own line, in the
//! words the status line uses (`family_host::problems_with`), and the switch still works. A `family.yaml`
//! that does not read is shown and **never written over**: the switches wait until it reads.
//!
//! The kits the project binds are listed under the switches, the one being authored marked. Under them
//! is the kit's **policy**: every folder directly under `assets/` and every pack `project.yaml` already
//! leaves out, one switch each, on while the pack is left out. A switch is the operation
//! `pack_set_excluded` (the one `Shift+R` on the Meshes tab and an agent's `apply` dispatch), so the
//! file's prose stays, a refusal is shown under the switches, and one log line names the change. Kit
//! edits stay the operations `kit_create` and `kit_set_authoring` and are not on this screen yet.
//!
//! # The screen is a view (HC-22, #789; `docs/design/hot-chrome.md` C4)
//!
//! What is drawn is `src/views/project_config.yaml`, with its words in `src/words/project_config.yaml`. It reads the source
//! `project_config_state`, whose lines this module decides (`refresh`), and calls the verbs `project_config_set_family`,
//! `project_config_leave_out` and `project_config_close`. **The column of lines is one keyed `for`, keyed by the revision the lines were
//! read at**, so a change to the file, the verdict or a pack draws every line again: a switch the file refused is drawn as the file says, and not
//! as the click left it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use blueprint_model::family::{self, Family};
use blueprint_model::live::KindVerdict;
use blueprint_model::reload_check::{self, Check};
use bevy_gooey::{Cancel, ViewApp as _, ViewCall, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::family_host;
use crate::live::EditorReloads;
use crate::project::Project;
use crate::tiles::ImportState;
use crate::words::{Word, WordsAppExt as _};

/// The view this screen is drawn from, by its file's stem.
const VIEW: &str = "project_config";

/// **The words the view draws through a `!Format`**, named here because `tests/every_word_is_drawn_somewhere.rs` reads `!Word` in a view and
/// no other form; each with the arguments the view fills.
const FORMAT_WORDS: &[Word] = &[
    Word("project_config.family_broken(why)"),
    Word("project_config.not_built_here(name)"),
    Word("project_config.verdict(said)"),
    Word("project_config.kit_line(dir,namespace)"),
    Word("project_config.kit_line_authoring(dir,namespace)"),
];

/// The reload-contract kind `family.yaml` is.
pub const KIND: &str = "family_list";

/// The file's name as a verdict names it.
pub const FILE: &str = "family.yaml";

/// Ask for the project configuration screen.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct OpenProjectConfig;

/// The open screen, and how many writes it has made (so it is built again at once after one).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ProjectConfigDialog {
    pub writes: u32,
    /// A write the screen could not make.
    pub problem: Option<String>,
}

/// What the lines were last built from.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    dialog: ProjectConfigDialog,
    family: Result<Vec<String>, String>,
    verdict: Option<String>,
    /// The packs the policy leaves out.
    left_out: Vec<String>,
}

/// **The lines the screen draws**, and what they were read from. Reset when no screen is open, so the next one reads the file.
#[derive(Resource, Default)]
struct ConfigShown {
    built: Option<Snapshot>,
    /// How many times the lines were read: each line's key, so a read is a new column.
    revision: u64,
    lines: Vec<Value>,
}

#[derive(SystemParam)]
struct Writer<'w, 's> {
    dialog: Query<'w, 's, &'static mut ProjectConfigDialog>,
    project: Option<ResMut<'w, Project>>,
    import: Option<ResMut<'w, ImportState>>,
    reloads: Option<ResMut<'w, EditorReloads>>,
}

impl Writer<'_, '_> {
    /// Lists `krate` in `family.yaml` when `on`, takes it out otherwise, and records what the reload contract
    /// makes of the file it wrote.
    fn set(&mut self, krate: &str, on: bool) {
        let Some(project) = self.project.as_deref() else { return };
        let outcome = write_family(&project.root, krate, on);
        if let Some(reloads) = self.reloads.as_deref_mut() {
            reloads.decide(vec![verdict_of(&project.root)]);
        }
        if let Ok(mut dialog) = self.dialog.single_mut() {
            dialog.problem = outcome.err();
            dialog.writes += 1;
        }
    }

    /// Leaves `pack` out of the kit when `excluded`, brings it back otherwise, through the operation
    /// `pack_set_excluded`; what it refused is shown under the switches.
    fn leave_out(&mut self, pack: &str, excluded: bool) {
        let (Some(project), Some(import)) = (self.project.as_deref_mut(), self.import.as_deref_mut()) else { return };
        let landed = crate::editor::set_pack_excluded(import, project, pack, excluded);
        let problem = (!landed).then(|| import.status.problem_text().to_owned());
        if let Ok(mut dialog) = self.dialog.single_mut() {
            dialog.problem = problem;
            dialog.writes += 1;
        }
    }
}

/// **Rewrites `<root>/family.yaml` with `krate` listed or not**, atomically; a file that does not read is
/// refused and left as it is. Other crates keep the file's order and a crate is never listed twice.
pub fn write_family(root: &std::path::Path, krate: &str, on: bool) -> Result<(), String> {
    let mut family = Family::load(root).map_err(|e| format!("{e}; not changed"))?;
    let listed = family.crates.iter().any(|c| c == krate);
    match (on, listed) {
        (true, false) => family.crates.push(krate.to_owned()),
        (false, true) => family.crates.retain(|c| c != krate),
        _ => return Ok(()),
    }
    let text = blueprint_model::yaml::to_string(&family).map_err(|p| p.line())?;
    blueprint_model::atomic_file::write(&family::path_for_project(root), text).map_err(|e| format!("{FILE}: {e}"))
}

/// **The reload contract's verdict on the project's `family.yaml`** as it is on disk now: applied when it
/// reads, the refusal (file and field) when it does not.
pub fn verdict_of(root: &std::path::Path) -> KindVerdict {
    let path = family::path_for_project(root);
    let Some(kind) = blueprint_model::reload::kind_by_id(KIND) else {
        return KindVerdict::refused(KIND, FILE, None, "the reload contract has no family_list kind");
    };
    match std::fs::read_to_string(&path) {
        // No file is the empty list: a project that uses no family crate.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => KindVerdict::applied(KIND, FILE),
        Err(e) => KindVerdict::refused(KIND, FILE, None, e.to_string()),
        Ok(text) => match reload_check::check(kind, FILE, &text) {
            Check::Refused(r) => KindVerdict::refused(KIND, FILE, r.field, r.reason),
            _ => KindVerdict::applied(KIND, FILE),
        },
    }
}

pub struct ProjectConfigPlugin;

impl Plugin for ProjectConfigPlugin {
    fn build(&self, app: &mut App) {
        crate::view_host::ensure(app);
        app.require_words(FORMAT_WORDS);
        app.init_resource::<ConfigShown>();
        app.add_message::<OpenProjectConfig>()
            .add_observer(close_on_cancel)
            .add_systems(Update, (open, refresh).chain().before(ViewSet::Bind));
        app.add_view_source("project_config_state", config_state);
        app.add_view_verb("project_config_set_family", |call: In<ViewCall>, mut writer: Writer| {
            let (name, on) = change_of(&call)?;
            writer.set(&name, on);
            Ok(())
        });
        app.add_view_verb("project_config_leave_out", |call: In<ViewCall>, mut writer: Writer| {
            let (name, on) = change_of(&call)?;
            writer.leave_out(&name, on);
            Ok(())
        });
        app.add_view_verb("project_config_close", |_: In<ViewCall>, dialogs: Query<Entity, With<ProjectConfigDialog>>, mut commands: Commands| {
            for dialog in &dialogs {
                commands.entity(dialog).insert(bevy_gooey::Leave);
            }
            Ok(())
        });
    }
}

/// A switch's change: the crate or pack its row named and what it was switched to.
fn change_of(call: &ViewCall) -> Result<(String, bool), String> {
    let name = call.args.get("name").and_then(Value::as_str).ok_or("the switch named nothing")?;
    let on = call.args.get("value").and_then(Value::as_bool).ok_or("the switch carried no state")?;
    Ok((name.to_owned(), on))
}

/// Esc, or the pad's B, closes the screen: the mount of the view the cancelled dialog is in leaves, as the dialog itself did.
fn close_on_cancel(cancel: On<Cancel>, parents: Query<&ChildOf>, dialogs: Query<(), With<ProjectConfigDialog>>, mut commands: Commands) {
    let Some(dialog) = std::iter::once(cancel.entity).chain(parents.iter_ancestors(cancel.entity)).find(|entity| dialogs.contains(*entity)) else { return };
    commands.entity(dialog).insert(bevy_gooey::Leave);
}

fn open(
    mut asks: MessageReader<OpenProjectConfig>,
    existing: Query<(), With<ProjectConfigDialog>>,
    project: Option<Res<Project>>,
    mut commands: Commands,
) {
    if asks.read().count() == 0 || !existing.is_empty() || project.is_none() {
        return;
    }
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, Name::new("project configuration"), ProjectConfigDialog::default(), crate::project_page::dialog_mount()));
}

/// **`project_config_state`**: `{ lines: [...] }`, each line one of the screen's parts with every flag the view's `when`s name.
fn config_state(shown: Res<ConfigShown>) -> Value {
    json!({ "lines": shown.lines })
}

fn refresh(
    mut seen: Local<Option<Option<(std::time::SystemTime, u64)>>>,
    project: Option<Res<Project>>,
    reloads: Option<Res<EditorReloads>>,
    dialogs: Query<Ref<ProjectConfigDialog>>,
    mut shown: ResMut<ConfigShown>,
) {
    let (Ok(dialog), Some(project)) = (dialogs.single(), project) else {
        // No screen is open: the next one reads the file.
        if shown.built.is_some() {
            let revision = shown.revision;
            *shown = ConfigShown { revision, ..default() };
        }
        *seen = None;
        return;
    };
    // The file is read when its size or modification time moved, the screen changed, or it was never read:
    // a `stat` a frame, not a parse a frame.
    let stat = std::fs::metadata(family::path_for_project(&project.root)).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    if *seen == Some(stat) && !dialog.is_changed() && !project.is_changed() && shown.built.is_some() {
        return;
    }
    *seen = Some(stat);
    let family = Family::load(&project.root).map(|f| f.crates);
    let verdict = reloads
        .as_deref()
        .and_then(|r| r.kinds().iter().find(|k| k.kind == KIND && k.file == FILE))
        .map(|v| match v.outcome {
            blueprint_model::live::Outcome::Applied => v.outcome.word().to_owned(),
            _ => format!("{}: {}", v.outcome.word(), v.sentence()),
        });
    let left_out = project.policy.exclude.iter().map(|e| e.trim_end_matches('/').to_owned()).collect::<Vec<_>>();
    let snapshot = Snapshot { dialog: (*dialog).clone(), family, verdict, left_out };
    if shown.built.as_ref() == Some(&snapshot) {
        return;
    }
    shown.revision += 1;
    shown.lines = lines_of(shown.revision, &snapshot, &project);
    shown.built = Some(snapshot);
}

/// One line of the screen: its key (the revision and its place), with every flag false until the line says which part it is.
fn line(revision: u64, place: usize) -> serde_json::Map<String, Value> {
    let Value::Object(line) = json!({
        "key": format!("{revision}:{place}"), "text": "", "namespace": "", "crates": [], "packs": [],
        "is_family_heading": false, "is_family_intro": false, "is_family_broken": false, "is_family_list": false, "is_family_problem": false,
        "is_verdict": false, "is_no_verdict": false, "is_write_problem": false, "is_kits_heading": false, "is_kit": false,
        "is_kit_authoring": false, "is_packs_heading": false, "is_packs_intro": false, "is_pack_list": false,
    }) else {
        unreachable!("a json object literal is an object")
    };
    line
}

/// **The screen's lines** for what was read: the family heading and its switches (or why there are none), what is wrong with the file, the
/// verdict, the kits and the packs the kit leaves out, in the order they stand.
fn lines_of(revision: u64, snapshot: &Snapshot, project: &Project) -> Vec<Value> {
    let mut lines: Vec<serde_json::Map<String, Value>> = Vec::new();
    let mut add = |flag: &str, set: &dyn Fn(&mut serde_json::Map<String, Value>)| {
        let mut line = line(revision, lines.len());
        line.insert(flag.to_owned(), json!(true));
        set(&mut line);
        lines.push(line);
    };
    add("is_family_heading", &|_| {});
    add("is_family_intro", &|_| {});
    match &snapshot.family {
        Err(why) => add("is_family_broken", &|line| {
            line.insert("text".to_owned(), json!(why));
        }),
        Ok(listed) => {
            // A list, so the nine switches scroll in a window of any height; a crate this build lacks says so on its own switch.
            let built_in = family_host::built();
            let crates: Vec<Value> = family_host::KNOWN
                .iter()
                .map(|krate| {
                    let built = built_in.contains(krate);
                    json!({ "name": krate, "on": listed.iter().any(|c| c == krate), "built": built, "unbuilt": !built })
                })
                .collect();
            add("is_family_list", &|line| {
                line.insert("crates".to_owned(), json!(crates));
            });
            // What is wrong with what the file lists, in the status line's own words.
            for problem in family_host::problems_with(&project.root, &built_in) {
                add("is_family_problem", &|line| {
                    line.insert("text".to_owned(), json!(problem));
                });
            }
        }
    }
    match &snapshot.verdict {
        Some(said) => add("is_verdict", &|line| {
            line.insert("text".to_owned(), json!(said));
        }),
        None => add("is_no_verdict", &|_| {}),
    }
    if let Some(problem) = &snapshot.dialog.problem {
        add("is_write_problem", &|line| {
            line.insert("text".to_owned(), json!(problem));
        });
    }
    add("is_kits_heading", &|_| {});
    for kit in project.kits.iter() {
        let dir = kit.dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let flag = if kit.dir == project.blueprint_dir { "is_kit_authoring" } else { "is_kit" };
        add(flag, &|line| {
            line.insert("text".to_owned(), json!(dir));
            line.insert("namespace".to_owned(), json!(kit.namespace));
        });
    }
    add("is_packs_heading", &|_| {});
    add("is_packs_intro", &|_| {});
    let assets = project.root.join("assets");
    let mut folders: Vec<String> = std::fs::read_dir(&assets)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && !project.kits.iter().any(|k| k.dir.starts_with(e.path())))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.extend(snapshot.left_out.iter().cloned());
    folders.sort();
    folders.dedup();
    let packs: Vec<Value> = folders.into_iter().map(|pack| json!({ "name": pack, "on": snapshot.left_out.contains(&pack) })).collect();
    add("is_pack_list", &|line| {
        line.insert("packs".to_owned(), json!(packs));
    });
    lines.into_iter().map(Value::Object).collect()
}
