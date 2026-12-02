//! **A game's tuning files, as one registered operation** (#86): `data_set`.
//!
//! The files are the ones `<blueprint_dir>/data.yaml` registers (`blueprint_model::data_files`). The
//! operation sets one scalar leaf and writes at once: data files have no dirty state. Its inverse is
//! this operation with the old value and the old token's exact text (`restore`, which only an undo may
//! send), so one undo leaves the file byte-identical even where `1.50` was rewritten as `1.5`.

use blueprint_model::data_files::{self, DataFiles};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ops::{Ctx, Operation, Outcome, Refusal, Shown, Undo, shown_file};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// The registry id of the file, as listed in `data.yaml`.
    pub file: String,
    /// Dotted leaf path inside the file.
    pub path: String,
    /// The new scalar. A number stays a number, a string a string.
    pub value: serde_json::Value,
    /// **The undo's own form**: the old token's exact text, put back verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<String>,
}

impl Params {
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Set one scalar leaf of a registered data file, leaving the rest of the file as it is.",
            "required": ["file", "path", "value"],
            "properties": {
                "file": {"type": "string", "description": "The registry id of the data file, as listed in data.yaml (blueprint_state project.data_files)."},
                "path": {"type": "string", "description": "Dotted path of one scalar leaf, e.g. mob.speed or rooms[2].weight."},
                "value": {"description": "The new scalar as JSON: a number, string or bool of the kind the leaf already holds."}
            }
        })
    }

    pub fn parse(raw: &serde_json::Value) -> Result<Params, Refusal> {
        serde_json::from_value(raw.clone()).map_err(|e| {
            Refusal::new(format!("these are not a data edit: {e}. The fields are `file`, `path` and `value`, and nothing else."))
        })
    }
}

fn registry(ctx: &Ctx) -> Result<DataFiles, Refusal> {
    let Some(project) = ctx.project.as_ref() else {
        return Err(Refusal::new("no project is open, so there are no data files to change."));
    };
    let dir = &project.blueprint_dir;
    DataFiles::load(dir).map_err(Refusal::new)?.ok_or_else(|| {
        Refusal::new(format!("{} has no data.yaml, so no data file is registered. Nothing was changed.", dir.display()))
    })
}

fn path_of(ctx: &Ctx, file: &str) -> Result<(std::path::PathBuf, data_files::DataFile), Refusal> {
    let reg = registry(ctx)?;
    let f = reg.get(file).cloned().ok_or_else(|| {
        let ids: Vec<&str> = reg.files.iter().map(|f| f.id.as_str()).collect();
        Refusal::new(format!("`{file}` is not a registered data file; the registered ones are {}.", ids.join(", ")))
    })?;
    Ok((reg.resolve(&f), f))
}

/// **Set one leaf of a registered data file.**
pub struct DataSet;

impl DataSet {
    fn apply(ctx: &Ctx, params: &serde_json::Value, write: bool) -> Result<Outcome, Refusal> {
        let p = Params::parse(params)?;
        let (path, f) = path_of(ctx, &p.file)?;
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Refusal::new(format!("{} cannot be read, so nothing was changed: {e}", path.display())))?;
        let shown = ctx.project.as_ref().map_or_else(|| path.display().to_string(), |p| crate::map_files::file_name(p, &path));
        let old = data_files::read(&shown, &text)
            .map_err(|r| Refusal::new(format!("{}. The file is left as it is: fix it, then try again. Nothing was changed.", r.sentence())))?
            .into_iter()
            .find(|(l, _)| *l == p.path)
            .map(|(_, t)| t);
        let new = match &p.restore {
            Some(token) => data_files::restore_leaf(&text, &p.path, token),
            None => data_files::set_leaf(&text, &p.path, &p.value, f.bounds.get(&p.path)),
        }
        .map_err(Refusal::new)?;
        let old = old.expect("set_leaf succeeded, so the leaf exists");
        if write {
            blueprint_model::atomic_file::write(&path, &new)
                .map_err(|e| Refusal::new(format!("{} refused the change, so nothing was written: {e}", path.display())))?;
        }
        Ok(Outcome {
            summary: format!("{}: {} = {}", p.file, p.path, p.value),
            affected: 1,
            saved: write,
            inverse: Some(json!({
                "file": p.file,
                "path": p.path,
                "value": data_files::leaf_json(&old).unwrap_or(serde_json::Value::Null),
                "restore": old,
            })),
            // **The file it wrote, by the path its footprint names**, so the ground an undo compares is
            // the file on disk: a hand edit between the change and its undo is caught by the same
            // generic check every other operation's ground gets (`ground_of`, #737's regressions).
            after: Some(json!({"file": p.file, "path": shown, "text": new})),
        })
    }
}

impl Operation for DataSet {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::file_footprint(line)
        }

    fn name(&self) -> &'static str {
        "data_set"
    }
    fn shows(&self, ctx: &Ctx, params: &serde_json::Value) -> Shown {
        // **A data file's own path**, when the registry knows it; the id it was asked for when it does not.
        match ctx.project.as_ref().and_then(|p| {
            blueprint_model::data_files::DataFiles::load(&p.blueprint_dir)
                .ok()
                .flatten()
                .and_then(|reg| reg.get(params.get("file")?.as_str()?).cloned().map(|f| reg.resolve(&f)))
        }) {
            Some(path) => shown_file(ctx, &path, None),
            None => Shown::Settings {
                section: params.get("file").and_then(serde_json::Value::as_str).unwrap_or("data").to_owned(),
            },
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["game_data"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        Params::parse(params).map(|p| p.restore.is_some()).unwrap_or(false)
    }
    fn schema(&self) -> serde_json::Value {
        Params::schema()
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let p = Params::parse(params)?;
        let o = Self::apply(ctx, params, false)?;
        let from = o.inverse.as_ref().and_then(|i| i.get("value")).cloned().unwrap_or_default();
        Ok(json!({"file": p.file, "path": p.path, "from": from, "to": p.value}))
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Self::apply(ctx, params, true)
    }
}

/// One leaf of a registered data file, as the Data panel lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafRow {
    pub file: String,
    pub path: String,
    /// The leaf's current token, exactly as written in the file.
    pub value: String,
}

/// **Every leaf of every registered file**, in registry then file order, **and why any file was
/// left out** (#631).
///
/// The rows alone could not say the difference between three unlike states: no registry at all, a
/// registry this build refuses, and a registry whose files are all unreadable. All three drew the
/// same "no data files registered", so a game whose `data.yaml` was present and valid — but whose
/// *entry* named a file that was not there — looked exactly like a project that had never had one.
/// The measured consequence: a review saw `data_files: []` beside a valid `data.yaml` naming
/// `../data/tuning.yaml` (2,002 lines) and could not learn which of the three it was.
///
/// A refusal is now a sentence the panel draws, naming the registry or the entry and the fault, the
/// way every other loader in the editor does. `data_set` still names its own reason on use.
pub fn listing(blueprint_dir: &std::path::Path) -> (Vec<LeafRow>, Option<String>) {
    let reg = match DataFiles::load(blueprint_dir) {
        Ok(Some(reg)) => reg,
        // No registry is not a fault: a project with no data files is a project with no data files.
        Ok(None) => return (Vec::new(), None),
        Err(why) => return (Vec::new(), Some(why)),
    };
    let mut rows = Vec::new();
    let mut refusals: Vec<String> = Vec::new();
    for f in &reg.files {
        let path = reg.resolve(f);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                refusals.push(format!("`{}` ({}): {e}", f.id, path.display()));
                continue;
            }
        };
        match data_files::leaves(&text) {
            Ok(leaves) => {
                rows.extend(leaves.into_iter().map(|(path, value)| LeafRow { file: f.id.clone(), path, value }))
            }
            Err(why) => refusals.push(format!("`{}` ({}): {why}", f.id, path.display())),
        }
    }
    let refusal = (!refusals.is_empty()).then(|| format!("{} could not be read: {}", refusals.len(), refusals.join("; ")));
    (rows, refusal)
}
