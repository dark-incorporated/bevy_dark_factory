//! **Notes for agents, as registered operations** (#89): `note_add`, `note_edit`, `note_remove`.
//!
//! A note is data beside the map it marks (`blueprint_model::notes`, the `.notes.yaml` next to the
//! `.map.yaml`). These three operations are the only way the editor changes it, so a person's click
//! and an agent's `apply` are one change with one log line and one undo.
//!
//! Each operation's inverse is the same operation sent a parameter only an undo may send
//! (`take_back`, `put_back`), the way `placement_remove` puts a piece back. A plan is the commit run
//! on a copy that is never written, so a preview cannot disagree with what a dispatch does.

use blueprint_model::notes::{self, Note, Notes};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ops::{Ctx, Operation, Outcome, Refusal, Shown, Undo, shown_placements};

/// **A note put back where it stood**, for the undo of a removal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutBack {
    pub index: usize,
    pub note: Note,
}

fn notes_path(ctx: &Ctx) -> Result<std::path::PathBuf, Refusal> {
    let Some(open) = ctx.open.as_ref() else {
        return Err(Refusal::new("no map is open, so there is nowhere to leave a note."));
    };
    Ok(notes::path_for_map(&open.map_path))
}

/// **Say to the project index that the notes file is written** ([`crate::project_index::note_written`]), so the sign over a note and the
/// Notes panel show what the operation did in the next frame and not at the index's next sweep: the view that holds the notes
/// ([`crate::notes_view`]) reads them when the index says the file moved. A file outside the project root is one the index cannot
/// announce, which the view refuses and says.
fn announce_written(ctx: &Ctx, path: &std::path::Path) {
    let Some(project) = ctx.project.as_ref() else { return };
    if let Ok(rel) = path.strip_prefix(&project.root) {
        crate::project_index::note_written(&project.root, &rel.to_string_lossy().replace('\\', "/"));
    }
}

/// **The notes of the open map and the map's name**, which is the state an undo checks.
fn state_of_open(ctx: &Ctx) -> Option<serde_json::Value> {
    let open = ctx.open.as_ref()?;
    let notes = Notes::load(&notes::path_for_map(&open.map_path)).ok()?;
    Some(json!({"map": open.map.name, "notes": serde_json::to_value(&notes).ok()?}))
}

/// What one edit to the notes gives back: the receipt line, the inverse, and how many notes it touched.
struct Change {
    summary: String,
    inverse: serde_json::Value,
}

/// **Run one change on the open map's notes.** `write` false is the plan: the same code on the same
/// notes, and nothing is saved.
fn run(
    ctx: &mut Ctx,
    write: bool,
    change: impl FnOnce(&mut Notes, &blueprint_model::map::Map, &Ctx) -> Result<Change, Refusal>,
) -> Result<Option<Outcome>, Refusal> {
    let path = notes_path(ctx)?;
    let mut notes = Notes::load(&path).map_err(Refusal::new)?;
    let done = {
        let open = ctx.open.as_ref().expect("notes_path checked the map");
        change(&mut notes, &open.map, ctx)?
    };
    if !write {
        return Ok(None);
    }
    notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))?;
    announce_written(ctx, &path);
    Ok(Some(Outcome {
        summary: done.summary,
        affected: 1,
        saved: true,
        inverse: Some(done.inverse),
        after: state_of_open(ctx),
    }))
}

/// `by_add` says which operation is putting it back, because an inverse is dispatched under the
/// operation that logged it: `note_add` is undone with `take_back`, `note_remove` with `id`.
fn put_back(notes: &mut Notes, pb: &PutBack, by_add: bool) -> Result<Change, Refusal> {
    if notes.get(&pb.note.id).is_some() {
        return Err(Refusal::new(format!("note {} is already on the map, so it was not put back.", pb.note.id)));
    }
    let at = pb.index.min(notes.notes.len());
    let id = pb.note.id.clone();
    notes.notes.insert(at, pb.note.clone());
    let inverse = if by_add { json!({"take_back": id}) } else { json!({"id": id}) };
    Ok(Change { summary: format!("put back note {id}"), inverse })
}

fn take_out(notes: &mut Notes, id: &str, what: &str) -> Result<Change, Refusal> {
    let index = notes
        .notes
        .iter()
        .position(|n| n.id == id)
        .ok_or_else(|| Refusal::new(format!("no note {id} on this map, so nothing was {what}.")))?;
    let note = notes.remove(id).map_err(Refusal::new)?;
    Ok(Change { summary: format!("{what} note {id}"), inverse: json!({"put_back": PutBack { index, note }}) })
}

fn bad_params(what: &str, fields: &str, e: serde_json::Error) -> Refusal {
    Refusal::new(format!("these are not {what}: {e}. The fields are {fields}, and nothing else."))
}

// ---------------------------------------------------------------- note_add

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddParams {
    /// **What the note points at, each with a Change or Like role** (#705). The one way a note is about
    /// anything: a drag, a Shift-click, a right-click menu item and an agent's call all say it here.
    #[serde(default)]
    pub anchors: Vec<blueprint_model::notes::Anchor>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The camera pose when written: `[x, y, z, yaw, pitch]`. Zeros when the writer has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<[f32; 5]>,
    /// **The picture of the region the person snipped**, relative to the map file (#710). Omitted for a
    /// note made by a pick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Decide open choices yourself: the agent that takes the note may not ask about them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// Undo only: take a note this operation added back off the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take_back: Option<String>,
    /// Undo only: put a note this operation's undo took off back where it stood.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub put_back: Option<PutBack>,
}

impl AddParams {
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Leave a draft note on one or more anchors (a placement, a cell, a region, a style area or a library piece), each a Change to work or a Like to match, for an agent to work.",
            "required": ["text", "anchors"],
            "properties": {
                "anchors": {
                    "type": "array", "minItems": 1,
                    "description": "What the note points at, in order, each `{subject, role}`. A `change` anchor is the thing to work; a `like` anchor is the model the person is matching and no agent write may touch it.",
                    "items": {
                        "type": "object", "additionalProperties": false, "required": ["subject", "role"],
                        "properties": {
                            "subject": {
                                "description": "One of `{placement: id}`, `{cell: [x, z]}`, `{region: {rect: [x0, z0, x1, z1]}}` in map metres, `{style_area: path}`, or `{library_piece: id}` for a piece in the kit.",
                                "oneOf": [
                                    {"type": "object", "additionalProperties": false, "required": ["placement"], "properties": {"placement": {"type": "string"}}},
                                    {"type": "object", "additionalProperties": false, "required": ["cell"], "properties": {"cell": {"type": "array", "items": {"type": "integer"}, "minItems": 2, "maxItems": 2}}},
                                    {"type": "object", "additionalProperties": false, "required": ["region"], "properties": {"region": {"type": "object", "additionalProperties": false, "required": ["rect"], "properties": {"rect": {"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4}}}}},
                                    {"type": "object", "additionalProperties": false, "required": ["style_area"], "properties": {"style_area": {"type": "string"}}},
                                    {"type": "object", "additionalProperties": false, "required": ["library_piece"], "properties": {"library_piece": {"type": "string", "description": "The library piece's id, as the Kit's shelf and `library.yaml` name it."}}}
                                ]
                            },
                            "role": {"type": "string", "enum": ["change", "like"], "description": "`change` is the thing to act on; `like` is the model the person is matching, read and never written."}
                        }
                    }
                },
                "text": {"type": "string", "description": "The instruction, for an agent, about those things."},
                "picture": {"type": "string", "description": "The picture of the region snipped, relative to the map file. Omit it for a note made by a pick."},
                "camera": {
                    "type": "array", "items": {"type": "number"}, "minItems": 5, "maxItems": 5,
                    "description": "The camera pose when written: x, y, z, yaw, pitch. Optional."
                },
                "auto": {
                    "type": "boolean",
                    "description": "Decide open choices yourself this turn: the agent that takes the note may not ask the person about them and records its assumptions on resolving. Fenced changes are still refused. Omitted is false."
                }
            }
        })
    }

    pub fn parse(raw: &serde_json::Value) -> Result<AddParams, Refusal> {
        serde_json::from_value(raw.clone())
            .map_err(|e| bad_params("a note", "`anchors`, `text` and `camera`", e))
    }

    fn undo_only(&self) -> bool {
        self.take_back.is_some() || self.put_back.is_some()
    }
}

/// **Leave a note through the one model call that records its ground** ([`Notes::add_on`]), so a note made
/// by an agent and a note made by a gesture are written the same way (#705).
fn leave_note(
    notes: &mut Notes,
    map: &blueprint_model::map::Map,
    anchors: Vec<blueprint_model::notes::Anchor>,
    text: &str,
    camera: Option<[f32; 5]>,
) -> Result<String, String> {
    let c = camera.unwrap_or([0.0; 5]);
    notes.add_on(map, anchors, (c[0], c[1], c[2], c[3], c[4]), text)
}

/// **Leave a draft note on the anchors it is given**, each with a Change or Like role (#705).
pub struct NoteAdd;

impl NoteAdd {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p = AddParams::parse(params)?;
        run(ctx, write, |notes, map, _| {
            if let Some(id) = &p.take_back {
                return take_out(notes, id, "took back");
            }
            if let Some(pb) = &p.put_back {
                return put_back(notes, pb, true);
            }
            let id = leave_note(notes, map, p.anchors.clone(), &p.text, p.camera).map_err(Refusal::new)?;
            if let Some(picture) = &p.picture {
                notes.set_picture(&id, Some(picture.clone())).map_err(Refusal::new)?;
            }
            if p.auto {
                notes.set_auto(&id, true).map_err(Refusal::new)?;
            }
            Ok(Change { summary: format!("left note {id}"), inverse: json!({"take_back": id}) })
        })
    }
}

impl Operation for NoteAdd {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_add"
    }
    fn shows(&self, ctx: &Ctx, params: &serde_json::Value) -> Shown {
        // **The id is minted at commit**; the parameters name the anchors the note is drawn over.
        let Ok(p) = AddParams::parse(params) else { return Shown::MapWhole };
        let placements: Vec<String> = p.anchors.iter().filter_map(|a| a.subject.placement().map(str::to_owned)).collect();
        if let Some(rect) = p.anchors.iter().filter_map(|a| a.subject.rect()).fold(None, |r: Option<[f32; 4]>, r2| {
            Some(r.map_or(r2, |r| [r[0].min(r2[0]), r[1].min(r2[1]), r[2].max(r2[2]), r[3].max(r2[3])]))
        }) {
            return Shown::Map { rect, placements };
        }
        if !placements.is_empty() {
            return shown_placements(ctx, &placements);
        }
        match params.get("take_back").and_then(serde_json::Value::as_str) {
            Some(id) => Shown::Note { id: id.to_owned() },
            // A Like anchor on a style area alone names no ground this operation can show; the notes
            // file's own change is the whole map's answer.
            None => Shown::MapWhole,
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        AddParams::parse(params).is_ok_and(|p| p.undo_only())
    }
    fn schema(&self) -> serde_json::Value {
        AddParams::schema()
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

// --------------------------------------------------------------- note_edit

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditParams {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    /// **The anchors the note is to hold**, each with a Change or Like role. Omitted leaves the note's
    /// anchors as they are, so an edit of the text alone — the Notes panel's text area — says nothing
    /// about what the note points at (#705).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchors: Option<Vec<blueprint_model::notes::Anchor>>,
    /// **Who is editing**, when an agent does: an agent may not drop or change a Like anchor, and the
    /// refusal names it. A person leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Undo only: the note as it stood before the edit, put back whole so its history is not
    /// lengthened by the undo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Note>,
}

impl EditParams {
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Change the text of a draft or open note a person or agent is working.",
            "required": ["id", "text"],
            "properties": {
                "id": {"type": "string", "description": "The note's id."},
                "text": {"type": "string", "description": "The new text. A resolved note is a record and is not edited."},
                "anchors": {"type": "array", "minItems": 1, "description": "The anchors the note is to hold, each `{subject, role}` as `note_add` takes them. Omit it to leave the note's anchors as they are."},
                "agent": {"type": "string", "description": "Your name, when you are an agent: a Like anchor is the person's model and you may not change or drop it."}
            }
        })
    }

    pub fn parse(raw: &serde_json::Value) -> Result<EditParams, Refusal> {
        let p: EditParams = serde_json::from_value(raw.clone()).map_err(|e| bad_params("a note edit", "`id` and `text`", e))?;
        if p.restore.is_none() && (p.id.is_empty() || p.text.is_empty()) {
            return Err(Refusal::new("a note edit needs the note's `id` and its new `text`. Nothing was edited."));
        }
        Ok(p)
    }
}

/// **Change a draft or open note's text.**
pub struct NoteEdit;

impl NoteEdit {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p = EditParams::parse(params)?;
        let source = ctx.source;
        let agent = p.agent.clone().unwrap_or_else(|| "an agent".to_owned());
        run(ctx, write, |notes, _, _| {
            if let Some(old) = &p.restore {
                let at = notes
                    .notes
                    .iter()
                    .position(|n| n.id == old.id)
                    .ok_or_else(|| Refusal::new(format!("note {} is gone, so the edit was not taken back.", old.id)))?;
                notes.notes[at] = old.clone();
                return Ok(Change { summary: format!("took back the edit of note {}", old.id), inverse: json!({}) });
            }
            let before = notes.get(&p.id).ok_or_else(|| Refusal::new(format!("no note {} on this map, so nothing was edited.", p.id)))?.clone();
            notes.edit(&p.id, &p.text).map_err(Refusal::new)?;
            if let Some(anchors) = &p.anchors {
                let by = if source == crate::ops::Source::Agent { Some(agent.as_str()) } else { None };
                notes.set_anchors(&p.id, anchors.clone(), by).map_err(Refusal::new)?;
            }
            Ok(Change { summary: format!("edited note {}", p.id), inverse: json!({"restore": before}) })
        })
    }
}

impl Operation for NoteEdit {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_edit"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match EditParams::parse(params) {
            Ok(p) => Shown::Note { id: p.restore.map(|n| n.id).unwrap_or(p.id) },
            Err(_) => Shown::MapWhole,
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        EditParams::parse(params).is_ok_and(|p| p.restore.is_some())
    }
    fn schema(&self) -> serde_json::Value {
        EditParams::schema()
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

// ------------------------------------------------------------- note_remove

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Undo only: the note a removal took, and the place it held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub put_back: Option<PutBack>,
}

impl RemoveParams {
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Take a note off the map, so its sign and instructions go with it.",
            "required": ["id"],
            "properties": {"id": {"type": "string", "description": "The note's id. Its sign comes off the map."}}
        })
    }

    pub fn parse(raw: &serde_json::Value) -> Result<RemoveParams, Refusal> {
        let p: RemoveParams = serde_json::from_value(raw.clone())
            .map_err(|e| bad_params("a note removal", "`id`", e))?;
        if p.id.is_some() == p.put_back.is_some() {
            return Err(Refusal::new("a removal names one note by `id`. Nothing was removed."));
        }
        Ok(p)
    }
}

/// **Take a note off the map.**
pub struct NoteRemove;

impl NoteRemove {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p = RemoveParams::parse(params)?;
        run(ctx, write, |notes, _, _| match (&p.id, &p.put_back) {
            (Some(id), _) => take_out(notes, id, "removed"),
            (None, Some(pb)) => put_back(notes, pb, false),
            (None, None) => unreachable!("parse refused it"),
        })
    }
}

impl Operation for NoteRemove {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_remove"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match RemoveParams::parse(params) {
            Ok(p) => match p.put_back.map(|pb| pb.note.id).or(p.id) {
                Some(id) => Shown::Note { id },
                None => Shown::MapWhole,
            },
            Err(_) => Shown::MapWhole,
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        RemoveParams::parse(params).is_ok_and(|p| p.put_back.is_some())
    }
    fn schema(&self) -> serde_json::Value {
        RemoveParams::schema()
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

// --------------------------------------------------------------- note_send

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Undo only: the notes as they stood before the send, put back whole, history included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Vec<Note>>,
}

impl SendParams {
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Send one draft note, or every draft on the map, so an agent may claim them.",
            "properties": {"id": {"type": "string", "description": "The draft to send. Omit it to send every draft on the map."}}
        })
    }

    pub fn parse(raw: &serde_json::Value) -> Result<SendParams, Refusal> {
        serde_json::from_value(raw.clone()).map_err(|e| bad_params("a note send", "`id`, or nothing to send every draft", e))
    }
}

/// **Send one draft, or every draft, so an agent may claim them.** One undo step returns them to drafts.
pub struct NoteSend;

impl NoteSend {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p = SendParams::parse(params)?;
        run(ctx, write, |notes, _, _| {
            if let Some(before) = &p.restore {
                for old in before {
                    let at = notes
                        .notes
                        .iter()
                        .position(|n| n.id == old.id)
                        .ok_or_else(|| Refusal::new(format!("note {} is gone, so the send was not taken back.", old.id)))?;
                    notes.notes[at] = old.clone();
                }
                return Ok(Change { summary: "took back a send".to_owned(), inverse: json!({}) });
            }
            let sent = match &p.id {
                Some(id) => {
                    let before = notes.get(id).ok_or_else(|| Refusal::new(format!("no note {id} on this map, so nothing was sent.")))?.clone();
                    notes.send(id).map_err(Refusal::new)?;
                    (vec![before], vec![id.clone()])
                }
                None => {
                    let before: Vec<Note> = notes.notes.iter().filter(|n| n.is_draft()).cloned().collect();
                    let ids = notes.send_all().map_err(Refusal::new)?;
                    (before, ids)
                }
            };
            Ok(Change {
                summary: format!("sent {}", sent.1.join(", ")),
                inverse: json!({"restore": sent.0}),
            })
        })
    }
}

impl Operation for NoteSend {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_send"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match params.get("id").and_then(serde_json::Value::as_str) {
            Some(id) => Shown::Note { id: id.to_owned() },
            // **Every draft is sent at once**, which is the Notes panel's own list.
            None => Shown::Settings { section: "notes".to_owned() },
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        SendParams::parse(params).is_ok_and(|p| p.restore.is_some())
    }
    fn schema(&self) -> serde_json::Value {
        SendParams::schema()
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

// ------------------------------------------------- note_claim, note_renew, note_release (#91)

/// **What a lease operation is asked**, shared by `note_claim`, `note_renew` and `note_release`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaseParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Who holds, or is to hold, the lease. A person releasing a claim from the editor omits it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The call's time, in seconds since the Unix epoch. Omit it to use the clock; a replay or a
    /// test that must not wait out a lease names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Undo only: the notes as they stood before, put back whole, history included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Vec<Note>>,
    /// **`note_claim`: the placements this turn expects to touch** (#714, NS-19), by id as the map
    /// names them. The claim is the one moment before any write when the agent knows what it means to
    /// do; the resolve holds this against what it did. Omitted is a claim that declares no write set,
    /// which is every claim made before #714 and every ordinary one.
    #[serde(default)]
    pub writes: Vec<String>,
    /// **`note_claim`: what the finished result will hold**, in the agent's own words, each a
    /// declarative sentence the after-edit runner asks of the turn (`source: "declared"`). At most
    /// [`blueprint_model::notes::STATEMENTS_MAX`].
    #[serde(default)]
    pub statements: Vec<String>,
}

impl LeaseParams {
    pub fn schema(what: &str) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Hold, keep or hand back the lease on a sent note, so no other agent works it at the same time.",
            "required": ["id", "agent"],
            "properties": {
                "id": {"type": "string", "description": format!("The note to {what}.")},
                "agent": {"type": "string", "description": "Your name, which shows on the note while you hold it."},
                "at": {"type": "integer", "minimum": 0, "description": "The call's time in seconds since the Unix epoch. Omit it: the editor's clock is used."}
            }
        })
    }

    /// **The schema `note_claim` alone carries** (#714, NS-19): the lease's fields and the declaration,
    /// because the claim is the one moment there is something to declare. `note_renew` and
    /// `note_release` take the plain lease: a renewal promises nothing new, and a release ends the work.
    pub fn claim_schema() -> serde_json::Value {
        let mut out = Self::schema("claim");
        let Some(props) = out.get_mut("properties").and_then(serde_json::Value::as_object_mut) else {
            return out;
        };
        // **Both are bounded in the schema, with the same numbers `Declaration::validate` refuses**
        // (#714 review): a caller that reads the schema is told the bound before it is refused, and a
        // bound stated in two places that disagree is a bound in neither.
        props.insert("writes".to_owned(), json!({
            "type": "array", "items": {"type": "string"}, "maxItems": blueprint_model::notes::WRITES_MAX,
            "description": format!("The pieces this turn expects to touch, by placement id, at most {}. The editor holds them against what the turn actually wrote under the note, and the note's card shows the difference. Omit it to declare nothing: an undeclared write is not refused.", blueprint_model::notes::WRITES_MAX)
        }));
        props.insert("statements".to_owned(), json!({
            "type": "array", "items": {"type": "string", "maxLength": blueprint_model::notes::STATEMENT_CHARS_MAX}, "maxItems": blueprint_model::notes::STATEMENTS_MAX,
            "description": format!("What the finished result will hold, one declarative sentence each (\"the wall runs the full length of the gallery\"), at most {} and {} characters each. Each becomes one question the editor asks of the turn's after picture.", blueprint_model::notes::STATEMENTS_MAX, blueprint_model::notes::STATEMENT_CHARS_MAX)
        }));
        out
    }

    fn parse(raw: &serde_json::Value, what: &str) -> Result<LeaseParams, Refusal> {
        Self::parse_fields(raw, what, "`id`, `agent`, and `at`")
    }

    /// **Refuse the claim's own fields on a renewal or a release** (#714 review). They live on the shared
    /// parameters because the claim is a lease, and serde would accept them here and drop them: a caller
    /// told its declaration was taken would believe a promise the note never recorded. The claim itself
    /// passes through untouched.
    fn refuse_the_claims_fields(self, what: &str) -> Result<LeaseParams, Refusal> {
        if self.writes.is_empty() && self.statements.is_empty() {
            return Ok(self);
        }
        Err(Refusal::new(format!(
            "{what} takes no `writes` and no `statements`: a lease is declared on the claim and nowhere else, \
             so this call declared nothing. Claim the note again with them, or work it as it stands. \
             Nothing was changed."
        )))
    }

    /// **The parse, with the field list a refusal names**: the claim's refusal lists its two extras,
    /// because a caller who sent `statements` to a build that had no field for it needs to hear that
    /// it is there and spelled differently, not that `at` has the wrong type.
    fn parse_fields(raw: &serde_json::Value, what: &str, fields: &str) -> Result<LeaseParams, Refusal> {
        let p: LeaseParams = serde_json::from_value(raw.clone()).map_err(|e| bad_params(what, fields, e))?;
        if p.restore.is_none() && p.id.is_none() {
            return Err(Refusal::new(format!("{what} names the note by `id`. Nothing was changed.")));
        }
        Ok(p)
    }

    fn clock(&self) -> u64 {
        self.at.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()))
    }

    /// **The declaration these parameters make**, or `None` for a claim that declares nothing.
    fn declaration(&self) -> Option<blueprint_model::notes::Declaration> {
        let declared = blueprint_model::notes::Declaration { writes: self.writes.clone(), statements: self.statements.clone(), ..Default::default() };
        (!declared.is_empty()).then_some(declared)
    }
}

#[derive(Clone, Copy)]
enum Lease {
    Claim,
    Renew,
    Release,
}

impl Lease {
    fn name(self) -> &'static str {
        match self {
            Lease::Claim => "note_claim",
            Lease::Renew => "note_renew",
            Lease::Release => "note_release",
        }
    }
    fn what(self) -> &'static str {
        match self {
            Lease::Claim => "a note claim",
            Lease::Renew => "a note renewal",
            Lease::Release => "a note release",
        }
    }

    fn apply(self, ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        // **The claim names its own two fields in a refusal** (#714): a caller that sent `statements` is
        // told the claim takes them, rather than hearing about `at`.
        let p = LeaseParams::parse_fields(params, self.what(), if matches!(self, Lease::Claim) { "`id`, `agent`, `at`, `writes` and `statements`" } else { "`id`, `agent`, and `at`" })?;
        // **The claim is where a declaration lives** (#714 review): a renewal or a release that carried one
        // is refused rather than silently dropped, and the claim itself passes through untouched.
        let p = if matches!(self, Lease::Claim) { p } else { p.refuse_the_claims_fields(self.what())? };
        let source = ctx.source;
        run(ctx, write, |notes, _, _| {
            if let Some(before) = &p.restore {
                *notes = Notes { notes: before.clone(), ..notes.clone() };
                return Ok(Change { summary: format!("took back {}", self.what()), inverse: json!({}) });
            }
            let id = p.id.as_deref().expect("parse checked it");
            let now = p.clock();
            let before = notes.notes.clone();
            let agent = p.agent.as_deref();
            let said = match self {
                Lease::Claim => {
                    let by = agent.ok_or_else(|| Refusal::new("a claim names the agent making it in `agent`. Nothing was claimed."))?;
                    // **What it means to do, said before it does anything** (#714, NS-19): the write set
                    // and the statements go into the note's history with the claim, so the card draws
                    // them before the first write and the resolve measures the turn against them.
                    //
                    // **Checked before the lease is taken**, so a declaration the note refuses (more than
                    // `STATEMENTS_MAX` statements, an empty one) leaves the note exactly as it was: a
                    // claim that half applied would be a lease held for a promise never recorded.
                    if let Some(declaration) = p.declaration() {
                        notes::Declaration::validate(&declaration, id).map_err(Refusal::new)?;
                    }
                    let until = notes.claim(id, by, now).map_err(Refusal::new)?;
                    match p.declaration() {
                        Some(declaration) => {
                            notes.declare(id, by, declaration.clone(), now).map_err(Refusal::new)?;
                            format!("{by} claimed note {id} until {until}, to {}", declaration.said())
                        }
                        None => format!("{by} claimed note {id} until {until}"),
                    }
                }
                Lease::Renew => {
                    let by = agent.ok_or_else(|| Refusal::new("a renewal names the holder in `agent`. Nothing was renewed."))?;
                    let until = notes.renew(id, by, now).map_err(Refusal::new)?;
                    format!("{by} renewed note {id} until {until}")
                }
                Lease::Release => {
                    if agent.is_none() && source == crate::ops::Source::Agent {
                        return Err(Refusal::new("an agent releases a note it holds by naming itself in `agent`. Nothing was released."));
                    }
                    notes.release(id, agent, now).map_err(Refusal::new)?;
                    format!("released note {id}")
                }
            };
            Ok(Change { summary: said, inverse: json!({"restore": before}) })
        })
    }
}

macro_rules! lease_operation {
    ($(#[$doc:meta])* $ty:ident, $lease:expr, $what:literal) => {
        $(#[$doc])*
        pub struct $ty;

        impl Operation for $ty {
            fn name(&self) -> &'static str {
                $lease.name()
            }
            fn writes(&self) -> &'static [&'static str] {
                &["notes"]
            }
            /// **A note's state change lands in the notes file** (UX-06, #737), named by that file and
            /// by the anchor ids the line records — so two turns on one note refuse each other's undo
            /// and two on different notes do not.
            fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
                crate::ops::kind_footprint(line, "notes")
            }
            fn undo(&self) -> Undo {
                Undo::Inverse
            }
            fn only_as_undo(&self, params: &serde_json::Value) -> bool {
                LeaseParams::parse(params, $lease.what()).is_ok_and(|p| p.restore.is_some())
            }
            fn schema(&self) -> serde_json::Value {
                // **The claim is the one lease with something to declare** (#714): its schema carries
                // `writes` and `statements`; a renewal and a release take the plain lease.
                match $lease {
                    Lease::Claim => LeaseParams::claim_schema(),
                    _ => LeaseParams::schema($what),
                }
            }
            fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
                // **The note it is about**: a claim, a renewal and a release all say "this note is
                // mine now" or "no longer", and the Notes panel shows its state.
                match params.get("id").and_then(serde_json::Value::as_str) {
                    Some(id) => Shown::Note { id: id.to_owned() },
                    None => Shown::MapWhole,
                }
            }
            fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
                let mut scratch = Ctx { open: ctx.open.clone(), source: ctx.source, ..Ctx::default() };
                $lease.apply(&mut scratch, params, false)?;
                Ok(params.clone())
            }
            fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
                Ok($lease.apply(ctx, params, true)?.expect("a write returns its outcome"))
            }
        }
    };
}

lease_operation!(
    /// **Take the lease on a sent note.** Refused for a held note (naming the holder), one overlapping
    /// a held note, and one overlapping a note sent first. A lease not renewed in the project's lease
    /// length returns the note to the queue.
    NoteClaim, Lease::Claim, "claim"
);
lease_operation!(
    /// **Keep the lease while working**: it runs another lease length from now.
    NoteRenew, Lease::Renew, "renew"
);
lease_operation!(
    /// **Give a claimed note back to the queue**, the agent that holds it or the person.
    NoteRelease, Lease::Release, "release"
);

/// **What `note_ask`, `note_answer` and `note_resolve` are asked** (#92).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalkParams {
    pub id: Option<String>,
    /// `note_ask`, `note_resolve`: the holder's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// `note_ask`: the question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    /// `note_answer`: the person's answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// `note_resolve`: the one-line summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default)]
    pub assumptions: Vec<String>,
    /// `note_resolve`: `[before, after]` capture paths.
    #[serde(default)]
    pub captures: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Undo only: the notes as they stood before, put back whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Vec<Note>>,
    /// `note_ask`: **the changes offered as answers**, at most [`notes::CANDIDATES_MAX`] (UX-14, #745).
    /// Each is tried in a scratch copy before the question is asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<CandidateParam>,
    /// `note_answer`: **the candidate the person picks**; `0` leaves things as they are (UX-14, #745).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<usize>,
    /// Undo only: **the steps of a pick, taken back** by running each one's inverse, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpick: Vec<Step>,
    /// Undo only: **the steps of a pick, put back** by running each one's parameters again, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repick: Vec<Step>,
}

#[derive(Clone, Copy)]
enum Talk {
    Ask,
    Answer,
    Resolve,
    Keep,
}

impl Talk {
    fn name(self) -> &'static str {
        match self {
            Talk::Ask => "note_ask",
            Talk::Answer => "note_answer",
            Talk::Resolve => "note_resolve",
            Talk::Keep => "note_keep",
        }
    }

    fn schema(self) -> serde_json::Value {
        let (required, extra) = match self {
            Talk::Keep => (json!(["id"]), json!({})),
            Talk::Ask => (json!(["id", "agent", "question"]), json!({
                "agent": {"type": "string", "description": "Your name: the holder of the note."},
                "question": {"type": "string", "description": "What you need the person to decide. The note shows it as waiting for them."},
                "candidates": {
                    "type": "array",
                    "maxItems": notes::CANDIDATES_MAX,
                    "description": "Changes you offer as answers, at most three: the person chooses between results instead of writing another instruction. Each is tried in a scratch copy of the project before you ask, and nothing is written (the map and the log stay as they are) until the person picks one; a pick commits its operations as one undo step. The card always adds 'Leave as is' as candidate 0. Refused, naming the operation, when one is not a registered operation that declares the change it makes (a note's own bookkeeping, an undo's put-back and an operation that changes no project data are not), or when the trial refuses it.",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["operations"],
                        "properties": {
                            "label": {"type": "string", "description": "What the card calls this candidate. Absent is 'Option N'."},
                            "operations": {
                                "type": "array",
                                "minItems": 1,
                                "description": "The operations a pick runs, in this order, as one change.",
                                "items": {
                                    "type": "object",
                                    "additionalProperties": false,
                                    "required": ["operation"],
                                    "properties": {
                                        "operation": {"type": "string", "description": "A registered operation's name."},
                                        "parameters": {"type": "object", "description": "Its parameters, exactly as blueprint_apply would take them."}
                                    }
                                }
                            }
                        }
                    }
                }
            })),
            Talk::Answer => (json!(["id"]), json!({
                "answer": {"type": "string", "description": "The person's answer to the question standing on the note. Give `answer` or `pick`, not both."},
                "pick": {"type": "integer", "minimum": 0, "maximum": notes::CANDIDATES_MAX, "description": "The person's choice among the candidates the question offered: 1 to 3 commits that candidate's operations as one undo step, and 0 leaves things as they are. Only the person picks."}
            })),
            Talk::Resolve => (json!(["id", "agent", "summary", "captures"]), json!({
                "agent": {"type": "string", "description": "Your name: the holder of the note."},
                "summary": {"type": "string", "description": "One line: what you did. The operations that did it are read from the log by the note each write was stamped with, so there is nothing to list."},
                "assumptions": {"type": "array", "items": {"type": "string"}, "description": "What you assumed."},
                "captures": {"type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 2, "description": "[before, after]: paths of two pictures of the area."}
            })),
        };
        let mut props = json!({
            "id": {"type": "string", "description": "The note."},
            "at": {"type": "integer", "minimum": 0, "description": "The call's time in seconds since the Unix epoch. Omit it."}
        });
        props.as_object_mut().expect("object").extend(extra.as_object().expect("object").clone());
        json!({"type": "object", "additionalProperties": false,
            "description": "Carry a sent note through the exchange between the person and the agent, from asking to finishing and keeping.", "required": required, "properties": props})
    }

    fn apply(self, ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p: TalkParams = serde_json::from_value(params.clone())
            .map_err(|e| bad_params(self.name(), "`id`, `agent`, `question`, `candidates`, `answer`, `pick`, `summary`, `assumptions`, `captures`", e))?;
        let source = ctx.source;
        // **A pick, and the undo and redo of one, change the map as well as the notes** (UX-14, #745),
        // so they run on the context itself and not inside `run`'s notes-only closure.
        if matches!(self, Talk::Answer) {
            if p.pick.is_some() {
                return answer_by_pick(ctx, &p, write);
            }
            if p.restore.is_some() && (!p.unpick.is_empty() || !p.repick.is_empty()) {
                return replay_pick(ctx, &p, write);
            }
        }
        // **Every picture on any board of the project**: a note cites one by its path (`board picture <path>`).
        let on_boards: Vec<String> = ctx
            .root_or_project()
            .map(|root| {
                blueprint_model::board::places_with_a_board(&root)
                    .iter()
                    .filter_map(|place| blueprint_model::board::Board::of_place(&root, place).ok())
                    .flat_map(|b| b.pictures.into_iter().map(|e| e.path))
                    .collect()
            })
            .unwrap_or_default();
        run(ctx, write, |notes, _, ctx| {
            let before = notes.notes.clone();
            if let Some(before) = &p.restore {
                *notes = Notes { notes: before.clone(), ..notes.clone() };
                return Ok(Change { summary: format!("took back {}", self.name()), inverse: json!({}) });
            }
            let id = p.id.as_deref().ok_or_else(|| Refusal::new(format!("{} names the note by `id`. Nothing was changed.", self.name())))?;
            let now = p.at.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
            let need = |v: &Option<String>, what: &str| -> Result<String, Refusal> {
                v.clone().ok_or_else(|| Refusal::new(format!("{} needs `{what}`. Nothing was changed.", self.name())))
            };
            // **The holder is the lease, not the call** (#703, #706): the note's own claim says who
            // asked and who resolves, so the one word for "who is holding this" is the note's, not a
            // name the agent types beside the note it already claimed under that name.
            // **The holder is the lease, and a name that disagrees with it is not the holder** (#703,
            // #706): the note's own claim says who asked and who resolves, so a call that names
            // another agent is refused rather than allowed to speak for the one holding the note.
            let holder = notes.get(id).and_then(|n| n.holder()).map(str::to_owned);
            if let (Some(named), Some(held)) = (p.agent.as_deref(), holder.as_deref())
                && named != held
            {
                return Err(Refusal::new(format!(
                    "note {id} is held by {held}, not {named}, so {} cannot be sent for it. \
                     Nothing was changed.",
                    self.name()
                )));
            }
            let said = match self {
                Talk::Keep => {
                    notes.keep(id, now).map_err(Refusal::new)?;
                    format!("kept note {id}: its sign is gone")
                }
                Talk::Ask => {
                    let by = holder.or_else(|| p.agent.clone()).ok_or_else(|| Refusal::new(format!("{} needs a note you hold. Nothing was changed.", self.name())))?;
                    // **Each candidate is tried in a scratch copy first, and nothing is written** (UX-14, #745).
                    let candidates = try_candidates(ctx, &p.candidates)?;
                    notes.ask_with(id, &by, &need(&p.question, "question")?, candidates, now).map_err(Refusal::new)?;
                    format!("{by} asked on note {id}")
                }
                Talk::Answer => {
                    notes.answer(id, &need(&p.answer, "answer")?, now).map_err(Refusal::new)?;
                    format!("answered the question on note {id}")
                }
                Talk::Resolve => {
                    let by = holder.or_else(|| p.agent.clone()).ok_or_else(|| Refusal::new(format!("{} needs the note's holder. Nothing was changed.", self.name())))?;
                    let mut captures = p.captures.clone();
                    if captures.is_empty() && source != crate::ops::Source::Agent {
                        // A person finishing a note by hand has no pictures to name; the record says so.
                        captures = vec!["(none: resolved by a person)".to_owned(); 2];
                    }
                    let cited: Vec<String> = blueprint_model::board::citations(p.summary.iter().map(String::as_str).chain(p.assumptions.iter().map(String::as_str)))
                        .into_iter()
                        .filter(|path| !on_boards.contains(path))
                        .collect();
                    if !cited.is_empty() {
                        return Err(Refusal::new(format!("{} cites the board picture {} but no board of this project has it (see `board` in blueprint_state). Nothing was changed.", self.name(), cited.join(", "))));
                    }
                    // **The operations are the log's, not the caller's** (#703): the lines the agent
                    // wrote while stamped with this note, read from the project's own record.
                    let project = ctx.project.as_ref().ok_or_else(|| Refusal::new("no project is open, so there is no log to read the note's operations from. Nothing was changed."))?;
                    let ops = ops_of_note(project, id, "which operations you ran under the note")?;
                    // **What it said, against what it did** (#714, NS-19): a claim that declared a write
                    // set is measured here, from the same stamped lines, and the note's history keeps
                    // both halves. A note nobody declared anything on is not measured — its claim made no
                    // promise, and an empty account would read as one kept.
                    if notes.declaration(id).is_some() {
                        // **The map is passed, not assumed**: `notes_path` checked one at the top of this
                        // run, and a library that reaches into a context with `expect` is a panic waiting
                        // for the door that changes its mind (#714 review).
                        let Some(open) = ctx.open.as_ref() else {
                            return Err(Refusal::new("no map is open, so there is nothing to measure the note's work on. Nothing was changed."));
                        };
                        let touched = touched_of_note(project, id, open)?;
                        notes.measure(id, &by, touched, now).map_err(Refusal::new)?;
                    }
                    let record = notes::Resolution { summary: need(&p.summary, "summary")?, assumptions: p.assumptions.clone(), ops, captures };
                    notes.resolve_record(id, &by, record, now).map_err(Refusal::new)?;
                    format!("{by} resolved note {id}")
                }
            };
            Ok(Change { summary: said, inverse: json!({"restore": before}) })
        })
    }
}

macro_rules! talk_operation {
    ($(#[$doc:meta])* $ty:ident, $talk:expr) => {
        $(#[$doc])*
        pub struct $ty;

        impl Operation for $ty {
            fn name(&self) -> &'static str {
                $talk.name()
            }
            fn writes(&self) -> &'static [&'static str] {
                &["notes"]
            }
            /// **A note's state change lands in the notes file** (UX-06, #737), named by that file and
            /// by the anchor ids the line records — so two turns on one note refuse each other's undo
            /// and two on different notes do not.
            fn footprint(&self, line: &crate::ops::Entry, map: &blueprint_model::map::Map) -> crate::ops::Footprint {
                talk_footprint(line, map)
            }
            fn undo(&self) -> Undo {
                Undo::Inverse
            }
            fn only_as_undo(&self, params: &serde_json::Value) -> bool {
                params.get("restore").is_some()
            }
            fn schema(&self) -> serde_json::Value {
                $talk.schema()
            }
            fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
                // **The note the turn is about**: an ask, an answer, a resolution and a keep all
                // change one note's state, which the Notes panel and the map's marker both show.
                match params.get("id").and_then(serde_json::Value::as_str) {
                    Some(id) => Shown::Note { id: id.to_owned() },
                    None => Shown::MapWhole,
                }
            }
            fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
                let mut scratch = Ctx { open: ctx.open.clone(), project: ctx.project.clone(), root: ctx.root.clone(), source: ctx.source, ..Ctx::default() };
                $talk.apply(&mut scratch, params, false)?;
                Ok(params.clone())
            }
            fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
                Ok($talk.apply(ctx, params, true)?.expect("a write returns its outcome"))
            }
        }
    };
}

talk_operation!(
    /// **The holder asks the person a question** and waits; the note shows it (#92).
    NoteAsk, Talk::Ask
);
talk_operation!(
    /// **The person answers the question standing on a note** (#92).
    NoteAnswer, Talk::Answer
);
talk_operation!(
    /// **The holder finishes a note** with summary, assumptions, operation ids and two captures (#92).
    NoteResolve, Talk::Resolve
);

talk_operation!(
    /// **The person keeps a done note's work**: the note is archived and its sign goes away. Cmd+Z
    /// brings it back to done (#93).
    NoteKeep, Talk::Keep
);

/// **What `note_undo_work` is asked** (#93).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndoWorkParams {
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Undo only: the notes as they were, and the row changes that put the map back, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redo: Option<Redo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Redo {
    pub notes: Vec<Note>,
    /// Each line the walk took back, in the order it was made, so putting the work back runs the
    /// operations again through the registry rather than a second implementation of them.
    pub lines: Vec<RedoLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedoLine {
    pub op: String,
    pub params: serde_json::Value,
}

/// **The ground one logged line made, as the note walk compares it**: read from the line's own
/// [`crate::ops::Operation::footprint`], never re-derived here (#737).
///
/// **One declaration.** This helper used to rebuild ids and cells from `inverse` and the map on its
/// own, which is a second answer to the question the undo guard asks, and the two drifted: a note's
/// walk and Cmd+Z could disagree about the same line. A whole-map footprint is widened to the map's
/// rows, because a note walk cannot tell what such a line touched and must treat it as on any ground.
pub(crate) fn footprint(e: &crate::ops::Entry, map: &blueprint_model::map::Map) -> notes::Footprint {
    let Some(op) = crate::ops::find(&e.op) else {
        // **An operation this editor does not know is the whole map**: a line from a newer editor is
        // never assumed to have touched nothing.
        return notes::Footprint {
            op: e.operation_id.clone(),
            placements: map.placements.iter().map(|p| p.id.clone()).collect(),
            cells: Vec::new(),
            ..Default::default()
        };
    };
    let (mut placements, mut cells) = match op.footprint(e, map) {
        crate::ops::Footprint::Nothing => (Vec::new(), Vec::new()),
        crate::ops::Footprint::Named { rows, cells, .. } => (rows, cells),
        crate::ops::Footprint::Map => (map.placements.iter().map(|p| p.id.clone()).collect(), Vec::new()),
    };
    // **The piece a library change names is the row it declares** (#732, #737): a library piece has no
    // map row, so its only ground is the `library:<id>` row [`crate::ops::library_piece_footprint`] puts
    // in the line's own footprint. Reading it from there, and not from a second scope key, is what keeps
    // the note walk and the undo guard answering from one declaration.
    //
    // A `library:<id>` row is moved out of `placements` and into `library_pieces` with the prefix
    // stripped, because the note's two lists are two namespaces: `site/wall` the library piece is not
    // `site/wall` the map row.
    let mut library_pieces: Vec<String> = Vec::new();
    placements.retain(|row| match row.strip_prefix(crate::ops::LIBRARY_ROW_PREFIX) {
        Some(id) => {
            library_pieces.push(id.to_owned());
            false
        }
        None => true,
    });
    placements.sort();
    placements.dedup();
    cells.sort();
    cells.dedup();
    library_pieces.sort();
    library_pieces.dedup();
    notes::Footprint { op: e.operation_id.clone(), placements, cells, library_pieces }
}

fn state_with_rows(ctx: &Ctx) -> Option<serde_json::Value> {
    let open = ctx.open.as_ref()?;
    let notes = Notes::load(&notes::path_for_map(&open.map_path)).ok()?;
    let ids: Vec<&String> = open.map.placements.iter().map(|p| &p.id).collect();
    Some(json!({"map": open.map.name, "notes": serde_json::to_value(&notes).ok()?, "placements": ids}))
}

/// **What `note_undo_work` will take back, and the two sets the model's overlap check needs** (#704):
/// the note's own footprints, and the later ones that would be overwritten.
struct Walk {
    mine: Vec<crate::ops::Entry>,
    ids: Vec<String>,
    note_fps: Vec<notes::Footprint>,
    later_fps: Vec<notes::Footprint>,
}

pub struct NoteUndoWork;

impl NoteUndoWork {
    /// **Every line the note wrote, newest first, and the overlap check that says whether taking them
    /// back would overwrite someone else's later work** (#93, #704).
    fn plan_walk(ctx: &Ctx, id: &str) -> Result<Walk, Refusal> {
        let Some(project) = ctx.project.as_ref() else {
            return Err(Refusal::new("no project is open, so there is no operation log to undo from."));
        };
        let open = ctx.open.as_ref().ok_or_else(|| Refusal::new("no map is open, so there is nothing to undo."))?;
        let notes = Notes::load(&notes::path_for_map(&open.map_path)).map_err(Refusal::new)?;
        let note = notes.get(id).ok_or_else(|| Refusal::new(format!("no note {id} on this map. Nothing was changed.")))?;
        if !matches!(note.state, notes::State::Resolved { .. }) {
            return Err(Refusal::new(format!("note {id} is not done, so there is no work to undo. Nothing was changed.")));
        }
        let entries = crate::ops::read_entries_strict(project, "what was done after the note's work, or what is already undone")?;
        let undone: std::collections::HashSet<&str> = entries
            .iter()
            .filter(|e| e.outcome == "applied")
            .filter_map(|e| e.undoes.as_deref())
            .collect();
        // **The note's work is its stamped lines** (#703), not the list a resolve named.
        let mine: Vec<crate::ops::Entry> = entries
            .iter()
            .filter(|e| e.outcome == "applied" && e.note.as_deref() == Some(id) && e.undoes.is_none())
            .filter(|e| !e.op.starts_with("note_"))
            .filter(|e| !undone.contains(e.operation_id.as_str()))
            .cloned()
            .collect();
        // **The overlap check, unchanged**: a later operation that touched the note's placements or
        // cells would be overwritten by the walk, so it is refused, naming that operation.
        let first = mine.iter().map(|e| e.seq).min();
        let note_fps: Vec<notes::Footprint> = mine.iter().map(|e| footprint(e, &open.map)).collect();
        let later_fps: Vec<notes::Footprint> = entries
            .iter()
            .filter(|e| e.outcome == "applied" && first.is_some_and(|f| e.seq > f))
            .filter(|e| e.note.as_deref() != Some(id) && !e.op.starts_with("note_"))
            .filter(|e| e.undoes.as_deref().is_none_or(|u| !mine.iter().any(|m| m.operation_id == u)))
            .map(|e| footprint(e, &open.map))
            .collect();
        if let Some((op, what)) = notes::undo_blocker(&note_fps, &later_fps) {
            return Err(Refusal::new(format!(
                "note {id}'s work was not undone: later operation {op} touched {what}, which the note's work made, so undoing would overwrite it. Undo {op} first"
            )));
        }
        let ids: Vec<String> = mine.iter().rev().map(|e| e.operation_id.clone()).collect();
        // **Both sets go back to the model**, which enforces the same rule at the commit (#704): the
        // preview and the apply refuse a walk for one reason, found in one place.
        Ok(Walk { mine, ids, note_fps, later_fps })
    }

    /// **Put back the lines a refused walk already took back**, so the walk is all or nothing.
    ///
    /// The walk runs newest-first, so its own undo lines are put back oldest-first: an undo of an undo
    /// is a redo, and the log refuses a change while a newer one in the same scope is still in effect.
    fn put_the_walk_back(ctx: &mut Ctx, walked: &[String]) -> Result<(), Refusal> {
        for op in walked.iter().rev() {
            crate::ops::undo_under_its_own_guard(ctx, op)?;
        }
        Ok(())
    }

    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p: UndoWorkParams = serde_json::from_value(params.clone()).map_err(|e| bad_params("a note's work undone", "`id` and `at`", e))?;
        let path = notes_path(ctx)?;
        if ctx.project.is_none() {
            return Err(Refusal::new("no project is open, so there is no operation log to undo from."));
        }
        let mut notes = Notes::load(&path).map_err(Refusal::new)?;
        let before_notes = notes.notes.clone();
        let summary;
        let inverse;
        // **A stopped note's work is the person's to undo, not the stopped agent's** (#707). A walk
        // reopens the note — it is sent again, and `Notes::stopped` stops answering once its history
        // says `WorkUndone` — so an agent that called this on the note the person stopped would clear
        // the very stop that ended its work and go on writing. Every other walk is untouched: a note
        // no one stopped is undone by whoever asks for it, as it always was.
        //
        // **The walk is left to the person's own undo too** (`redo`, the inverse): a person's Cmd+Z
        // after Undo this note puts the work back, and a stopped note must let that press through or
        // Cmd+Z would silently do nothing.
        if p.redo.is_none()
            && ctx.source == crate::ops::Source::Agent
            && let Some(id) = p.id.as_deref()
            && Notes::load(&path).map_err(Refusal::new)?.stopped(id)
        {
            return Err(Refusal::new(format!(
                "the person stopped note {id}, and undoing its work is theirs: it would send the note \
                 again and reopen a stop you cannot lift. Nothing was changed."
            )));
        }
        if let Some(redo) = &p.redo {
            // **A note's undo put back**: the notes as they stood, and each operation it took back run
            // again from the parameters the log recorded.
            //
            // **The notes are written, not only held in memory** (#704's review): `notes.save` is the
            // one write the walk's undo made, and a redo that skipped it left the notes file saying a
            // note had been undone while the map was put back — two records that disagree, and the
            // next `note_undo_work` reading the stale one. The redo writes the map through each line's
            // own operation and the notes through this save, so both records move together.
            let mut restore = redo.notes.clone();
            std::mem::swap(&mut notes.notes, &mut restore);
            // **The inverse of a redo is the undo again**, from the lines the redo ran, in the order it
            // ran them. A second Cmd+Z therefore takes the note's work back once more instead of doing
            // nothing: an inverse of `{}` is an entry that cannot be repeated.
            for line in &redo.lines {
                // **Put back under the note's own stamp**, so the replay is the note's work again: a
                // replay through the plain dispatch would leave lines the note does not own, and the
                // next Undo this note would find nothing to walk.
                let applied = match p.id.as_deref() {
                    // **The agent's own entrance, so a re-made line carries the note it re-makes** (#704):
                    // the lease is held again by the time a redo runs, and `dispatch_for_agent` reads it.
                    Some(_note) => crate::ops::dispatch_for_agent(ctx, &line.op, &line.params),
                    None => crate::ops::dispatch(ctx, &line.op, &line.params),
                };
                if !matches!(applied, Ok(crate::ops::Applied::Done { .. })) {
                    return Err(Refusal::new(format!("`{}` was refused while putting a note's work back. Nothing was changed.", line.op)));
                }
            }
            notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))?;
            announce_written(ctx, &path);
            summary = "took back a note's undo".to_owned();
            // **The redo's own inverse puts the undone state back**, which is the notes as they stood
            // before this call (`restore`, after the swap), so a Cmd+Z after a Cmd+Z moves one step and
            // not two.
            inverse = json!({"id": p.id, "redo": Redo { notes: restore, lines: redo.lines.clone() }});
        } else {
            let id = p.id.as_deref().ok_or_else(|| Refusal::new("note_undo_work names the note by `id`. Nothing was changed."))?;
            let Walk { mine, ids, note_fps, later_fps } = Self::plan_walk(ctx, id)?;
            if !write {
                // **The plan is the overlap check and changes nothing.** The plan runs before a
                // dispatch commits anything, so the walk itself cannot run here: it would take the
                // work back twice. What a refusal would find — a later operation that overwrote the
                // note's work — is found here, before anything is written.
                return Ok(None);
            }
            // **The walk is the log's own undo, one line at a time** (#704): the same path Cmd+Z and
            // the hand-back's Undo all take, so a terrain stroke, a stamp and a placement all come
            // back by what they recorded rather than by a second implementation of "undo a piece".
            //
            // **All or nothing.** A line the log refuses mid-walk — a piece a hand edit moved after it,
            // a state `undo_target` no longer recognises — would leave half the note's work taken back
            // and the other half on the map, which is neither the note's result nor the map before it.
            // The lines it did take back are put back through their own recorded inverses before the
            // refusal is returned, so a refused walk changed nothing, as every other refusal does.
            let mut walked: Vec<String> = Vec::with_capacity(ids.len());
            for op in &ids {
                // **The plan's footprint check is this walk's guard** (#704): a line the check cleared
                // is taken back under it, not under `undo`'s map-wide newer-change guard, which would
                // refuse the note's work because a person placed something far away afterwards.
                match crate::ops::undo_under_its_own_guard(ctx, op) {
                    Ok((_, crate::ops::Applied::Done { .. })) => walked.push(op.clone()),
                    Ok((_, crate::ops::Applied::Refused(e))) => {
                        Self::put_the_walk_back(ctx, &walked)?;
                        return Err(e);
                    }
                    Err(e) => {
                        Self::put_the_walk_back(ctx, &walked)?;
                        return Err(e);
                    }
                }
            }
            // **What the person can put back**: each line as the log had it, in the order it was made.
            // Replaying them is the redo, and it goes through the registry like any other change.
            let redo_lines: Vec<RedoLine> = mine
                .iter()
                .map(|e| RedoLine { op: e.op.clone(), params: e.params.clone() })
                .collect();
            let now = p.at.unwrap_or_else(now_secs);
            notes = Notes::load(&path).map_err(Refusal::new)?;
            // **The overlap check is the model's** (#704): the walk hands in the note's footprints
            // and the later ones, so a note reopened after a hand edit is refused. The plan made the
            // same check before a line was taken back, and this second one is the model's own at the
            // commit; a refusal here still puts the lines back, so the walk stays all or nothing.
            if let Err(why) = notes.undo_work(id, &note_fps, &later_fps, now) {
                Self::put_the_walk_back(ctx, &walked)?;
                return Err(Refusal::new(why));
            }
            notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))?;
            announce_written(ctx, &path);
            // **The walk is one step on the history because it is one line in the log.** Each undo line
            // it wrote carries the note's stamp, so the record of the note's work is readable
            // (`ops_of_note`, `Resolved.ops`); the *step* the person presses Cmd+Z on is this
            // `note_undo_work` line, whose recorded inverse is the redo below — so one press puts the
            // whole note's work back however many operations the walk took, and no group has to be
            // built on the editor's stacks.
            summary = format!("undid note {id}'s work ({} operation(s)); the note is sent again", ids.len());
            // **The redo carries the note's id**, so its replay is stamped with the note and the next
            // Undo this note has lines to walk: an id-less redo would re-make the work as the person's
            // own lines, and the note would never own it again.
            inverse = json!({"id": id, "redo": Redo { notes: before_notes, lines: redo_lines }});
        }
        Ok(Some(Outcome {
            summary,
            affected: 1,
            saved: write,
            inverse: Some(inverse),
            after: state_with_rows(ctx),
        }))
    }
}

impl Operation for NoteUndoWork {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_undo_work"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match params.get("id").and_then(serde_json::Value::as_str) {
            Some(id) => Shown::Note { id: id.to_owned() },
            None => Shown::Settings { section: "notes".to_owned() },
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["map", "notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        params.get("redo").is_some()
    }
    fn schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Undo all the work a done note's operations did on the map, as one step, and send the note again.",
            "required": ["id"],
            "properties": {
                "id": {"type": "string", "description": "A done note whose work to undo: every operation it ran is reverted as one step and the note is sent again with its history. Refused, naming the later operation, when one touched the same placements or cells."},
                "at": {"type": "integer", "minimum": 0, "description": "The call's time in seconds since the Unix epoch. Omit it."}
            }
        })
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), project: ctx.project.clone(), source: ctx.source, ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

/// **What `note_stop` is asked** (#707).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopParams {
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Undo only: the notes as they stood before the stop, put back whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Vec<Note>>,
}

/// **The person stops a held note where it stands** (#707), keeping what was done.
///
/// A stop is not a release: a release hands the note back and lifts the fence, so an agent that keeps
/// going writes unfenced; a stop ends the work, keeps the operations already stamped with the note as
/// its result, and refuses the next write the stopped agent makes under it with one sentence. The note
/// becomes done, so Keep and Undo this note act on exactly the partial work — one reviewable record,
/// and the walk of #704 makes its undo one step.
///
/// Research: Horvitz 1999, 10.1145/302979.303030 — an agent should act, ask, or *end cleanly*, and the
/// cost of deferring is the person's attention, not the agent's momentum. Masson et al. 2023,
/// 10.1145/3613904.3642462 — a batch of changes a person set going is one revertible operation, which
/// is what Undo this note then is.
pub struct NoteStop;

impl NoteStop {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p: StopParams = serde_json::from_value(params.clone()).map_err(|e| bad_params("a note stopped", "`id` and `at`", e))?;
        let path = notes_path(ctx)?;
        let Some(project) = ctx.project.as_ref() else {
            return Err(Refusal::new("no project is open, so there is no log to read the note's work from. Nothing was changed."));
        };
        let mut notes = Notes::load(&path).map_err(Refusal::new)?;
        let before = notes.notes.clone();
        let summary;
        if let Some(restore) = &p.restore {
            notes.notes = restore.clone();
            summary = "took back a stop".to_owned();
        } else {
            let id = p.id.as_deref().ok_or_else(|| Refusal::new("note_stop names the note by `id`. Nothing was changed."))?;
            // **A stop is the person's word about the agent, so an agent's door may not say it**
            // (#707): the lease is the person's, and an operation is the same body whichever front end
            // sends it, so the refusal lives here and not in a door's own check.
            if ctx.source == crate::ops::Source::Agent {
                return Err(Refusal::new(format!(
                    "note_stop is the person's: it ends an agent's work on note {id}, so an agent cannot \
                     stop itself. Hand the note back with note_release. Nothing was changed."
                )));
            }
            let now = p.at.unwrap_or_else(now_secs);
            // **The work done so far is the log's**, stamped with this note: the person stops what the
            // agent actually did, and nothing it says it did.
            let ops = ops_of_note(project, id, "which operations the note ran before the stop")?;
            let done = ops.len();
            // **The stop takes the claim with it**: `Notes::stop` makes the note `Resolved`, so it has
            // no holder, and the agent that held it is named only by the `Claimed` line the stop
            // followed — which is what `stopped_note` reads to refuse that agent's next write.
            notes.stop(id, ops, now).map_err(Refusal::new)?;
            summary = format!("stopped note {id}: its {done} change(s) so far are kept for review");
        }
        if !write {
            return Ok(None);
        }
        notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))?;
        announce_written(ctx, &path);
        Ok(Some(Outcome {
            summary,
            affected: 1,
            saved: true,
            inverse: Some(json!({"restore": before})),
            after: state_with_rows(ctx),
        }))
    }
}

impl Operation for NoteStop {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_stop"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match params.get("id").and_then(serde_json::Value::as_str) {
            Some(id) => Shown::Note { id: id.to_owned() },
            None => Shown::Settings { section: "notes".to_owned() },
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        params.get("restore").is_some()
    }
    fn schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "description": "Stop a held note where it stands, keeping the work done so far and refusing the agent's next write under it.",
            "required": ["id"],
            "properties": {
                "id": {"type": "string", "description": "The held note to stop. Its stamps so far are kept as the note's work, the note becomes done, and the agent's next write under it is refused."},
                "at": {"type": "integer", "minimum": 0, "description": "The call's time in seconds since the Unix epoch. Omit it."}
            }
        })
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx { open: ctx.open.clone(), project: ctx.project.clone(), root: ctx.root.clone(), source: ctx.source, ..Ctx::default() };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

/// **What `note_widen` is asked** (#713): the note, and the pieces the person says it covers from now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidenParams {
    /// The note to widen. `None` only for the undo, which names the note inside [`Self::restore`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The pieces to add as Change anchors, by id as the map names them.
    #[serde(default)]
    pub pieces: Vec<String>,
    /// Undo only: what the note's anchors and site were before the widening, put back whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Box<Note>>,
}

/// **The person widens a note to the things a fence named** (#713).
///
/// A Night Shift that needs the piece beside the one the person pointed at has two bad answers today —
/// stop, or write past the note — and the fence can only refuse. This is the third: the refusal names
/// the pieces it overran, the note's card shows them, and the person's press adds exactly those as
/// Change anchors. The next identical write lands, because the note now covers what it touches.
///
/// **The person's verb, refused at the agent's door.** An agent holds the note; a widening it could send
/// itself would be a fence it lifts for itself, so the refusal lives in the operation and not in a
/// door's own check — the same shape `note_stop` has (#707). The card's and the Inspector's doors are
/// the person's and dispatch it as one.
///
/// Research: Chen et al. 2025, 10.1109/vr59515.2025.00045 — the scope a person pointed at is the scope,
/// and the way past it is the person's. Horvitz 1999, 10.1145/302979.303030 — an agent defers rather than
/// acting beyond what it was given.
pub struct NoteWiden;

impl NoteWiden {
    fn apply(ctx: &mut Ctx, params: &serde_json::Value, write: bool) -> Result<Option<Outcome>, Refusal> {
        let p: WidenParams = serde_json::from_value(params.clone())
            .map_err(|e| bad_params("a note widened", "`id` and `pieces`", e))?;
        let path = notes_path(ctx)?;
        let Some(open) = ctx.open.as_ref() else {
            return Err(Refusal::new("no map is open, so there is no note to widen. Nothing was changed."));
        };
        let mut notes = Notes::load(&path).map_err(Refusal::new)?;
        let summary;
        let inverse;
        if let Some(restore) = &p.restore {
            let at = notes
                .notes
                .iter()
                .position(|n| n.id == restore.id)
                .ok_or_else(|| Refusal::new(format!("note {} is gone, so the widening was not taken back.", restore.id)))?;
            let id = restore.id.clone();
            // **The redo is the widening itself**, so Cmd+Z on the undo puts it back: the inverse of
            // this dispatch is the note as the undo found it.
            let widened = notes.notes[at].clone();
            notes.notes[at] = (**restore).clone();
            summary = format!("took back the widening of note {id}");
            inverse = json!({"restore": widened});
        } else {
            // **Whose verb it is, first** (#713 review): an agent's call is refused for being an agent,
            // whether or not it filled in `id` — told about a missing parameter it would think a
            // corrected call was worth sending, and the answer it needs is that a person widens a note.
            if ctx.source == crate::ops::Source::Agent {
                return Err(Refusal::new(
                    "note_widen is the person's: a person widens a note to the things a fence refusal named, \
                     so an agent cannot widen the one it holds. Ask with note_ask and say what you need \
                     beside the note. Nothing was changed.",
                ));
            }
            let id = p.id.clone().ok_or_else(|| Refusal::new("note_widen names the note by `id`. Nothing was changed."))?;
            // **Each named piece must stand on this map**: a widening to an id nothing carries would
            // leave the note pointing at a thing nobody can work, and the fence would keep refusing.
            let mut pieces = Vec::with_capacity(p.pieces.len());
            for piece in &p.pieces {
                let cell = |v: f32| (v / blueprint_model::grid::TILE).floor() as i32;
                let Some(placed) = open.map.placements.iter().find(|x| &x.id == piece) else {
                    return Err(Refusal::new(format!(
                        "the map has no placement {piece}, so note {id} was not widened. Nothing was changed."
                    )));
                };
                pieces.push(notes::Outside { id: piece.clone(), cell: (cell(placed.at.0), cell(placed.at.1)) });
            }
            // **The note as it stands now**, read before the widening so Cmd+Z has something true to put
            // back: a note that is gone or done is refused here, by name, rather than by the
            // unserialisable inverse an `Option` arm would have written.
            let before = notes.get(&id).cloned().ok_or_else(|| {
                Refusal::new(format!("the notes file has no note {id}, so nothing was widened. Nothing was changed."))
            })?;
            let added = notes.widen(&id, pieces).map_err(Refusal::new)?;
            let count = added.len();
            summary = format!(
                "widened note {id} to {count} thing{}: {}",
                if count == 1 { "" } else { "s" },
                added.join(", ")
            );
            inverse = json!({"restore": before});
        }
        if !write {
            return Ok(None);
        }
        notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))?;
        announce_written(ctx, &path);
        Ok(Some(Outcome {
            summary,
            affected: 1,
            saved: true,
            inverse: Some(inverse),
            after: state_of_open(ctx),
        }))
    }
}

impl Operation for NoteWiden {
        /// **Where this change lands**, declared for the undo guard (UX-06, #737).
        fn footprint(&self, line: &crate::ops::Entry, _map: &blueprint_model::map::Map) -> crate::ops::Footprint {
            crate::ops::kind_footprint(line, "notes")
        }

    fn name(&self) -> &'static str {
        "note_widen"
    }
    fn shows(&self, _ctx: &Ctx, params: &serde_json::Value) -> Shown {
        match params.get("id").and_then(serde_json::Value::as_str) {
            Some(id) => Shown::Note { id: id.to_owned() },
            None => Shown::MapWhole,
        }
    }
    fn writes(&self) -> &'static [&'static str] {
        &["notes"]
    }
    fn undo(&self) -> Undo {
        Undo::Inverse
    }
    fn only_as_undo(&self, params: &serde_json::Value) -> bool {
        params.get("restore").is_some()
    }
    /// **The schema says what the reader accepts, and the top level says the ordinary call** (#713
    /// review): a widening is `id` and `pieces`; the undo is `restore`, the inverse the log carries and
    /// Cmd+Z dispatches, which names the note inside itself. **`required` is the ordinary call's**, so a
    /// reader that builds an example from it (the help's own `sample`) offers a call the operation
    /// accepts instead of `{}`. The undo form is `restore` alone, and the property's own description
    /// says so; a branch list that named it would only be a second way for the two to disagree.
    fn schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "pieces"],
            "description": "Widen a standing note to pieces a fence refusal named, so the write it refused lands. The person's verb: an agent's call is refused.",
            "properties": {
                "id": {"type": "string", "description": "The note to widen."},
                "pieces": {
                    "type": "array", "items": {"type": "string"},
                    "description": "The pieces the note now covers, by id as the map names them. Each becomes a change anchor."
                },
                "restore": {
                    "type": "object",
                    "description": "Undo only: the note as it stood before the widening, put back whole, in place of `id` and `pieces`. Dispatched by Cmd+Z; never sent by hand."
                }
            }
        })
    }
    fn plan(&self, ctx: &Ctx, params: &serde_json::Value) -> Result<serde_json::Value, Refusal> {
        let mut scratch = Ctx {
            open: ctx.open.clone(),
            project: ctx.project.clone(),
            root: ctx.root.clone(),
            source: ctx.source,
            ..Ctx::default()
        };
        Self::apply(&mut scratch, params, false)?;
        Ok(params.clone())
    }
    fn commit(&self, ctx: &mut Ctx, params: &serde_json::Value) -> Result<Outcome, Refusal> {
        Ok(Self::apply(ctx, params, true)?.expect("a write returns its outcome"))
    }
}

/// **What an agent reads to work a note** (#715, NS-20): a bounded brief, built at the reading and never
/// stored. [`crate::note_brief::of`] states what it holds and why — `focus`, `sentence`, `near`, `far` and
/// the kinds in place of the kit's whole palette — and every list in it is capped by a constant, so the
/// answer does not grow with the map. `None` when no such note stands.
///
/// `before` is the turn ledger's picture of the frame before the agent's first write ([`crate::note_brief`]
/// says why a claim is where it is taken); a caller with no ledger in hand passes `None`, and the brief then
/// carries no picture rather than a guessed one.
pub fn brief(open: &crate::project::OpenMap, notes: &Notes, id: &str, library: Option<&blueprint_model::library::Library>, before: Option<&serde_json::Value>) -> Option<serde_json::Value> {
    crate::note_brief::of(open, notes, id, library, before)
}


/// **The notes an agent can act on, for `blueprint/state`**: sent and claimed notes with their holder
/// and lease, oldest first, with `note` naming one to get its [`brief`]. Leases that ran out by
/// `now` show as sent again, as a claim would find them.
pub fn state_json<L: std::ops::Deref<Target = blueprint_model::library::Library>>(open: &crate::project::OpenMap, library: Option<&L>, want: Option<&str>, now: u64) -> serde_json::Value {
    // **The reading with no ledger in hand**, which is the model's own: a test that drives `ops::dispatch`
    // has no turn ledger to read, and the brief then carries no before picture. The editor's door passes the
    // ledger's, through [`state_json_with_before`].
    state_json_with_before(open, library, want, now, None)
}

/// **The same answer with the turn ledger's before picture in the brief** (#715, NS-20), for
/// `blueprint/state`: a claim opens a turn, and the picture the ledger asked for then is the note's before.
pub fn state_json_with_before<L: std::ops::Deref<Target = blueprint_model::library::Library>>(
    open: &crate::project::OpenMap,
    library: Option<&L>,
    want: Option<&str>,
    now: u64,
    before: Option<serde_json::Value>,
) -> serde_json::Value {
    let Ok(mut notes) = Notes::load(&notes::path_for_map(&open.map_path)) else {
        return json!({"error": "the notes file could not be read"});
    };
    notes.expire(now);
    let list: Vec<_> = notes
        .notes
        .iter()
        .filter(|n| matches!(n.state, notes::State::Open | notes::State::Claimed { .. }))
        .map(|n| {
            let until = if let notes::State::Claimed { until, .. } = n.state { Some(until) } else { None };
            json!({"id": n.id, "text": n.text, "status": n.status(), "holder": n.holder(), "lease_until": until})
        })
        .collect();
    json!({
        "lease_secs": notes.lease_secs,
        "sent": list,
        // **The brief, not the bundle** (#715, NS-20): bounded by its own constants, and built each time
        // because a stored one would describe a map that has since moved.
        "brief": want.map(|id| brief(open, &notes, id, library.map(|l| &**l), before.as_ref()).unwrap_or_else(|| json!({"error": format!("no note {id}")}))),
    })
}

/// **The operations a trial may not run, because running one is not reading** (#706).
///
/// **The fence tries every write against a copy of the project, and the copy is not a sandbox.**
/// An operation that starts a process, opens a socket or speaks the debug protocol reaches the
/// real machine whichever directory the copy points at, so it is refused a trial. A fenced write
/// that is not tried is refused outright where an agent holds a note it cannot be checked against,
/// rather than let through unchecked.
const UNTRIALLED: &[&str] = &[
    "play",
    "play_stop",
    "game_build",
    "labels_suggest",
    "labels_walk",
    "labels_abandon",
];

/// **The operations a trial refuses**, which
/// `a_write_without_the_agent_argument_is_still_fenced::every_untrialled_name_is_a_registered_operation`
/// holds to the registry so a name that no longer exists cannot rot in the list.
pub fn untrialled() -> &'static [&'static str] {
    UNTRIALLED
}

/// **Whether the fence may trial this operation**, given what the caller is doing with it.
///
/// **An undo is not trialled.** Its inverse was recorded from a change that was itself checked when
/// it was made, and the trial would have to re-record a write; so the fence passes it, and its own
/// inverse is what keeps the map where the log says. Everything else an agent writes is trialled
/// unless it is one of [`UNTRIALLED`] or a note's own bookkeeping (a resolve, an ask), which changes
/// no map data for the fence to measure.
fn trialled(op: &str) -> bool {
    !UNTRIALLED.contains(&op) && !op.starts_with("note_")
}

/// **The note an agent holds on the open map, and who holds it** (#703, #706).
///
/// **The lease is the identity.** With the `agent` field gone from apply, the door cannot be told who
/// is asking and must not guess from a name the call carries: the note the agent claimed *is* the claim
/// about who is writing. **The oldest claim wins** when one map has more than one — a note is a unit of
/// work, a write is about one of them, and the first claimed is the one being worked.
pub fn held_note(ctx: &Ctx) -> Option<(String, String)> {
    let open = ctx.open.as_ref()?;
    let mut notes = Notes::load(&notes::path_for_map(&open.map_path)).ok()?;
    notes.expire(now_secs());
    notes
        .notes
        .iter()
        .find_map(|n| n.holder().map(|by| (n.id.clone(), by.to_owned())))
}

/// **The note the person stopped, if that stop is still the answer to the agent's next write** (#707):
/// its sentence, naming the note, when the agent's next write must be refused.
///
/// **A stop is not a hand-back.** A release puts the note back in the queue and lifts the fence, so an
/// agent that keeps writing writes unfenced. A stop ends the work: the note is done, keeping what was
/// already stamped with it, and the agent that held it has no way to be told "enough" except here. The
/// claim is gone with the note (it is done), so the agent is the one whose own claim the stop followed,
/// and the refusal stands until it claims a note again.
pub fn stopped_note(ctx: &Ctx) -> Option<String> {
    let open = ctx.open.as_ref()?;
    let notes = Notes::load(&notes::path_for_map(&open.map_path)).ok()?;
    let note = notes.notes.iter().rev().find(|n| notes.stopped(&n.id))?;
    let stopped_at = note.history.iter().rposition(|e| e.what == notes::What::Stopped)?;
    // **Whose work it ended**: the claim the stop followed, over this note's own history.
    let holder = note.history[..stopped_at]
        .iter()
        .rev()
        .find_map(|e| match &e.what {
            notes::What::Claimed { .. } => Some(e.by.as_str()),
            _ => None,
        })?;
    // **A claim made after the stop is a different piece of work**, and it lifts this refusal as it
    // lifts every other one: the agent has taken up something the person has not stopped.
    let claimed_since = notes.notes.iter().any(|n| {
        n.history.iter().any(|e| {
            e.at > note.history[stopped_at].at && e.by == holder && matches!(e.what, notes::What::Claimed { .. })
        })
    });
    if claimed_since {
        return None;
    }
    // **A note the person has since undone is no longer stopped**: the walk sends it again, and
    // `Notes::stopped` says so from the note's own history, so there is nothing to refuse.
    //
    // **The sentence names the note even when no lease stands**: the agent that was stopped holds no
    // note any more (`Notes::stop` clears the claim), so the refusal cannot look for a held note to
    // name — it reads the stopped note's id from the stop's own record.
    Some(format!(
        "the person stopped note {}, so its work is finished and kept for their review; write \
         nothing more under it. Nothing was changed.",
        note.id
    ))
}

/// **The operations an agent ran under one note**, oldest first: its stamped lines in the log (#703).
///
/// **The editor's own record, not a list a caller typed.** A line the agent wrote under the note
/// carries `note: Some(id)`; a line its undo wrote carries the same, because an undo inherits the note
/// of the change it takes back. A line that was taken back is left out, so the record is the work that
/// stands.
pub fn ops_of_note(project: &crate::project::Project, id: &str, cannot_say: &str) -> Result<Vec<String>, crate::ops::Refusal> {
    Ok(lines_of_note(project, id, cannot_say)?.into_iter().map(|e| e.operation_id).collect())
}

/// **The log's lines a note stamped, oldest first**: applied, written under `id`, and not since taken
/// back (#703, #714).
///
/// **One reader for two questions.** `ops_of_note` names the operations and `touched_of_note` reads
/// their footprints; both are this set of lines, and a second copy of the filter is a second answer to
/// "what is this note's work" that can drift from the first (#714 review).
fn lines_of_note(project: &crate::project::Project, id: &str, cannot_say: &str) -> Result<Vec<crate::ops::Entry>, crate::ops::Refusal> {
    let entries = crate::ops::read_entries_strict(project, cannot_say)?;
    // **Owned, not borrowed**: the lines are moved out below, so the set cannot hold a reference into them.
    let undone: std::collections::HashSet<String> = entries
        .iter()
        .filter(|e| e.undoes.is_some())
        .filter_map(|e| e.undoes.clone())
        .collect();
    Ok(entries
        .into_iter()
        .filter(|e| e.outcome == "applied" && e.note.as_deref() == Some(id) && e.undoes.is_none())
        .filter(|e| !undone.contains(&e.operation_id))
        .collect())
}

/// **The placements the turn wrote under one note**, in the order the log made them (#714, NS-19).
///
/// **Measured from the log's own stamps, never from the agent's word.** The lines are the same ones
/// [`ops_of_note`] names — applied, stamped with the note, not since taken back — and each one's
/// footprint (`footprint`) is the placements it added, removed or moved. A placement that was written
/// and then moved again appears once, at the position its first write put it: the answer is *what the
/// turn touched*, and moving a piece twice touched it once.
pub fn touched_of_note(
    project: &crate::project::Project,
    id: &str,
    open: &crate::project::OpenMap,
) -> Result<Vec<String>, crate::ops::Refusal> {
    let mut touched: Vec<String> = Vec::new();
    for line in &lines_of_note(project, id, "which pieces the note's work touched")? {
        for placement in footprint(line, &open.map).placements {
            if !touched.contains(&placement) {
                touched.push(placement);
            }
        }
    }
    Ok(touched)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// **What a trial of a fenced operation changed on the map**, for [`notes::Notes::fence`].
///
/// `agent_made` is the set of ids the operation log credits to an agent; a removed id outside it is a
/// piece a person placed (or one the file had before the log began, which is a person's too).
fn measure(before: &blueprint_model::map::Map, after: &blueprint_model::map::Map, agent_made: &std::collections::HashSet<String>) -> notes::Change {
    use std::collections::HashMap;
    let cell = |v: f32| (v / blueprint_model::grid::TILE).floor() as i32;
    let mut change = notes::Change::default();
    let touch = |at: (f32, f32), change: &mut notes::Change| {
        let (x, z) = (cell(at.0), cell(at.1));
        change.cells = Some(change.cells.map_or((x, z, x, z), |r| (r.0.min(x), r.1.min(z), r.2.max(x), r.3.max(z))));
    };
    fn diff<'a, T: PartialEq>(
        before: &'a [T],
        after: &'a [T],
        id: impl Fn(&T) -> &str,
    ) -> (Vec<&'a T>, Vec<&'a T>) {
        let old: HashMap<&str, &T> = before.iter().map(|r| (id(r), r)).collect();
        let new: HashMap<&str, &T> = after.iter().map(|r| (id(r), r)).collect();
        let gone = before.iter().filter(|r| new.get(id(r)) != Some(r)).collect();
        let came = after.iter().filter(|r| old.get(id(r)) != Some(r)).collect();
        (gone, came)
    }
    let mut removed_ids: Vec<&str> = Vec::new();
    let (gone, came) = diff(&before.placements, &after.placements, |r| r.id.as_str());
    let still: std::collections::HashSet<&str> = after.placements.iter().map(|r| r.id.as_str()).collect();
    for r in &gone {
        touch(r.at, &mut change);
        if !still.contains(r.id.as_str()) {
            removed_ids.push(&r.id);
        }
    }
    for r in &came {
        touch(r.at, &mut change);
    }
    change.pieces += gone.len().max(came.len());
    change.placements.extend(gone.iter().map(|r| r.id.clone()));
    change.placements.extend(came.iter().map(|r| r.id.clone()));
    let (gone, came) = diff(&before.stamps, &after.stamps, |r| r.id.as_str());
    let still: std::collections::HashSet<&str> = after.stamps.iter().map(|r| r.id.as_str()).collect();
    for r in &gone {
        touch(r.at, &mut change);
        if !still.contains(r.id.as_str()) {
            removed_ids.push(&r.id);
        }
    }
    for r in &came {
        touch(r.at, &mut change);
    }
    change.pieces += gone.len().max(came.len());
    let (gone, came) = diff(&before.runs, &after.runs, |r| r.id.as_str());
    let still: std::collections::HashSet<&str> = after.runs.iter().map(|r| r.id.as_str()).collect();
    for r in gone.iter().chain(came.iter()) {
        touch(r.run.from, &mut change);
        touch(r.run.to, &mut change);
        for c in &r.run.corners {
            touch(c.at, &mut change);
        }
    }
    for r in &gone {
        if !still.contains(r.id.as_str()) {
            removed_ids.push(&r.id);
        }
    }
    change.pieces += gone.len().max(came.len());
    change.placements.extend(gone.iter().map(|r| r.id.clone()));
    let mut seen = std::collections::HashSet::new();
    change.placements.retain(|p| seen.insert(p.clone()));
    change.person_placed = removed_ids.into_iter().filter(|id| !agent_made.contains(*id)).map(str::to_owned).collect();
    change
}

/// **The ids the operation log credits to an agent**: what its applied, not-undone changes added,
/// read from each line's inverse (`delta.remove_placements`, `delta.remove_stamps`, `take_back`).
///
/// **An agent's change is one the editor stamped** (#703), whatever front end wrote it: the stamp is
/// the door's, so a line the person wrote under no note is a person's even if an agent is in the
/// room. The inverse still names the ids, because the log records the rows and not the ids alone.
///
/// **A log that does not read refuses** (#207): an agent line that cannot be read would make its
/// pieces a person's, and the fence exists to guard a person's work.
fn agent_made_ids(ctx: &Ctx) -> Result<std::collections::HashSet<String>, crate::ops::Refusal> {
    let mut ids = std::collections::HashSet::new();
    let Some(project) = ctx.project.as_ref() else { return Ok(ids) };
    for e in crate::ops::read_entries_strict(project, "which pieces an agent made")? {
        if e.source != crate::ops::Source::Agent || e.outcome != "applied" || e.undoes.is_some() {
            continue;
        }
        let Some(inv) = e.inverse.as_ref() else { continue };
        for key in ["remove_placements", "remove_stamps"] {
            if let Some(list) = inv.pointer(&format!("/delta/{key}")).and_then(|v| v.as_array()) {
                ids.extend(list.iter().filter_map(|v| v.as_str().map(str::to_owned)));
            }
        }
        if let Some(id) = inv.get("take_back").and_then(|v| v.as_str()) {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids)
}

/// **The fence on an agent's operation** (#92, #706): `Some(why)` when a note is held and the operation
/// an agent is applying would change something outside that note's area plus its margin, or something
/// that needs a question answered first. Nothing has been changed when this answers.
///
/// **The lease is what fences, not a field on the call.** Before #706 the fence ran only when the
/// apply carried an `agent` name, so an agent that left the field out wrote anywhere: the fence was
/// the caller's own claim about itself. The name is now found from the note the agent holds on this
/// map ([`held_note`]), so a write cannot escape it by omission. A word that widens a pointer past
/// the thing pointed at is the failure this guards (Chen et al. 2025,
/// 10.1109/vr59515.2025.00045: "change book to purple, but the system changed all the books"), and an
/// agent should defer to the person rather than act on ground it was not given (Horvitz 1999,
/// 10.1145/302979.303030).
///
/// **How it measures.** The trial runs the operation's own `commit` on a copy of the project whose
/// `root`, `blueprint_dir`, `maps_dir` and the copy's `map_path` all point into a scratch directory,
/// so the real map file, the terrain, the log and the editor's state are untouched; the two maps are
/// then compared (and, for a terrain stroke, the two terrain files). An operation the trial itself
/// refuses is left to the real dispatch, which gives its own reason. An operation the trial cannot
/// run safely (`UNTRIALLED`) is refused outright.
pub fn fence_refusal(ctx: &Ctx, agent: &str, op: &str, params: &serde_json::Value) -> Option<String> {
    fence_refusal_naming(ctx, agent, op, params).map(|(why, _)| why)
}

/// **[`fence_refusal`], and the pieces it found outside the note** (#713).
///
/// The card needs the ids, not only the sentence: *Widen to N things* names exactly what the refusal
/// refused. Empty when the refusal was not about ground beyond the note — a Like anchor, a write the
/// trial cannot measure, a question still waiting.
pub fn fence_refusal_naming(
    ctx: &Ctx,
    agent: &str,
    op: &str,
    params: &serde_json::Value,
) -> Option<(String, Vec<notes::Outside>)> {
    let open = ctx.open.as_ref()?;
    let project = ctx.project.as_ref()?;
    // **The note this agent holds**, if any: a note held by someone else is not this call's fence.
    let held = held_note(ctx).filter(|(_, by)| by == agent)?.0;
    let operation = crate::ops::find(op)?;
    // **A note's own bookkeeping is not ground** (#706): resolve, ask, keep and the note's undo are
    // the agent talking about its work under the lease it already holds, so there is nothing on the
    // map for the fence to measure, and refusing them would leave an agent holding a note unable to
    // hand it back. The fence is about where the writing lands, not about the note's own file.
    if op.starts_with("note_") {
        return None;
    }
    if !trialled(op) {
        // **A write the fence cannot try is a write it will not wave through.** The note is held, so
        // the agent is working within it; the only honest answer to a change no trial can measure is
        // to say so and change nothing.
        return Some((
            format!(
                "`{op}` cannot be checked against note {held} (it does not write ground the fence measures), \
                 so it was not done while you hold the note; hand the note back with note_release first, \
                 and the person will take the change up. Nothing was changed."
            ),
            Vec::new(),
        ));
    }
    let notes = Notes::load(&notes::path_for_map(&open.map_path)).ok()?;
    let Some(Trial { ctx: mut trial, root: scratch_root, blueprint_dir }) = open_trial(ctx, project, open) else {
        return Some((
            format!("the fence could not try `{op}` against note {held} (no scratch directory), so nothing was changed."),
            Vec::new(),
        ));
    };
    let ran = operation.commit(&mut trial, params);
    let after_open = trial.open.take();
    let agent_made = match agent_made_ids(ctx) {
        Ok(ids) => ids,
        Err(refusal) => {
            let _ = std::fs::remove_dir_all(&scratch_root);
            return Some((refusal.0, Vec::new()));
        }
    };
    let Some(after) = after_open.as_ref() else {
        let _ = std::fs::remove_dir_all(&scratch_root);
        return None;
    };
    let mut change = measure(&open.map, &after.map, &agent_made);
    // **The pieces the change touches that the note does not reach** (#713), named so the refusal can
    // say *which* things stand outside rather than only where the rectangle ends. Read from the map
    // after the trial's change, because a piece the change moved is at the place it moved to.
    if let Some(reach) = notes.get(&held).and_then(|n| n.area_cells()) {
        let cell = |v: f32| (v / blueprint_model::grid::TILE).floor() as i32;
        change.outside = change
            .placements
            .iter()
            .filter_map(|id| {
                let placed = after.map.placements.iter().find(|p| &p.id == id)?;
                let (x, z) = (cell(placed.at.0), cell(placed.at.1));
                let inside = x >= reach.0 && z >= reach.1 && x <= reach.2 && z <= reach.3;
                (!inside).then(|| notes::Outside { id: id.clone(), cell: (x, z) })
            })
            .collect();
    }
    // **A terrain stroke changes no map row, so it is measured from the two fields** (#706's widened
    // scope, kept to the fence's one meaning: ground, not rows).
    if let Some(touched) = terrain_change(ctx, &blueprint_dir) {
        change.cells = Some(change.cells.map_or(touched, |r| (r.0.min(touched.0), r.1.min(touched.1), r.2.max(touched.2), r.3.max(touched.3))));
    }
    // **A carve changes neither a row nor a cell** (#711): it writes `<blueprint_dir>/volume/<map>.yaml`,
    // and its ground is the box of each entry the trial added to that file. **The file the call names,
    // not the open map's** (director's review of #711): `volume_edit` and `volume_set` write the map
    // their parameters name, so measuring `open.map` would let an agent holding a note on `m` carve
    // `other` with nothing looked at — the hole #706 closed for the `agent` field. Every volume file
    // the trial wrote is compared with the real one, so whatever map a call named is measured.
    change.carves = carves_written(&project.blueprint_dir, &blueprint_dir);
    // **The library pieces the trial wrote** (#732, #737), read from the line's own declared
    // footprint — the same declaration the undo guard and the note's walk read, so the fence cannot
    // disagree with them about which piece a call touched. A library write changes no map row, so
    // without this the change would be an empty one and the fence would wave it through; the piece is
    // the `library:<id>` row `library_piece_footprint` names, and a family that writes no piece names
    // none, so a placement's `id` is never taken for one.
    if let Ok(outcome) = &ran
        && let Some(wrote) = crate::ops::find(op)
    {
        let line = crate::ops::line_for(op, params, outcome, None, ctx.source, &ctx.session);
        let ground = wrote.footprint(&line, &after.map);
        change.library_pieces.extend(
            ground
                .rows()
                .iter()
                .filter_map(|row| row.strip_prefix(crate::ops::LIBRARY_ROW_PREFIX))
                .map(str::to_owned),
        );
    }
    let _ = std::fs::remove_dir_all(&scratch_root);
    ran.ok()?;
    if change == notes::Change::default() {
        return None;
    }
    let outside = change.outside.clone();
    notes.fence(&held, agent, &change).err().map(|why| (why, outside))
}

/// **A scratch copy of the open project, and the context that runs against it** (#706, #745).
///
/// The fence ([`fence_refusal_naming`]) and a question's candidates ([`try_candidates`]) both try a
/// write on a copy and compare the maps: the copy's `root`, `blueprint_dir`, `maps_dir`, `project_dir`,
/// `library_path` and the open map's path all point into a scratch directory, so the real map file,
/// the terrain, the log and the editor's state are untouched. The caller removes `root` when it is done.
struct Trial {
    ctx: Ctx,
    root: std::path::PathBuf,
    blueprint_dir: std::path::PathBuf,
}

/// **Build the scratch copy**, or `None` when no scratch directory can be made.
fn open_trial(ctx: &Ctx, project: &crate::project::Project, open: &crate::project::OpenMap) -> Option<Trial> {
    let now = now_secs();
    // A counter, not the clock: two fences in the same second in one process shared a directory, and the first to finish deleted the other's.
    static FENCES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = FENCES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let scratch_root = std::env::temp_dir().join(format!("blueprint-fence-{}-{}-{}", std::process::id(), now, n));
    // **A whole project skeleton, because `root`, `blueprint_dir` and the log are all asked for.**
    let blueprint_dir = scratch_root.join("assets/blueprint");
    std::fs::create_dir_all(blueprint_dir.join("maps")).ok()?;
    let mut trial_project = project.clone();
    trial_project.root = scratch_root.clone();
    trial_project.blueprint_dir = blueprint_dir.clone();
    trial_project.maps_dir = blueprint_dir.join("maps");
    // **Every path the project carries, and not only the map's** (#706): `project_dir` is where
    // `rules_set` reads and writes `rules.yaml`, and `library_path` is where a piece operation
    // rewrites `library.yaml`. A trial that left either pointing at the real project wrote the real
    // file with nothing to show for it — a preview that changed the project, which is the one thing a
    // preview may not do.
    trial_project.project_dir = blueprint_dir.clone();
    trial_project.library_path = match project.library_path.file_name() {
        Some(name) => blueprint_dir.join(name),
        None => project.library_path.clone(),
    };
    let mut trial_open = open.clone();
    trial_open.map_path = trial_project.maps_dir.join(blueprint_model::naming::map_file_name(&trial_open.map.name));
    // **The log the trial reads is the real one**, copied in: `agent_made_ids` and an operation that
    // asks what the log credits must see the project's own lines, and a trial only ever appends a
    // line it is about to lose.
    copy_whole(&crate::ops::oplog_path(project), &crate::ops::oplog_path_at(&scratch_root));
    // **The files read beside the map**, so an operation that reads what stands there (`rules_set`'s
    // rewrite check, `volume_edit`'s carve, a stroke's ground) reads the same thing it would read for
    // real. Copied, never linked: the trial's writes land in the copy. The scratch's `blueprint_dir`
    // stands in for both the project's `assets/blueprint` (`rules.yaml` and its siblings) and the
    // kit's own folder (`library.yaml`, `project.yaml`), because a trial needs both in one place.
    let kit = project.blueprint_dir.clone();
    let _ = std::fs::create_dir_all(&blueprint_dir);
    mirror(&project.project_dir, &blueprint_dir);
    mirror(&kit, &blueprint_dir);
    for dir in ["terrain", "volume", "water"] {
        let _ = std::fs::create_dir_all(blueprint_dir.join(dir));
        mirror(&project.project_dir.join(dir), &blueprint_dir.join(dir));
        mirror(&kit.join(dir), &blueprint_dir.join(dir));
    }
    let trial = Ctx {
        trust_file: None,
        decisions: None,
        project: Some(trial_project),
        root: None,
        open: Some(trial_open),
        source: ctx.source,
        session: ctx.session.clone(),
        proposal: ctx.proposal.clone(),
        view: ctx.view.clone(),
    };
    Some(Trial { ctx: trial, root: scratch_root, blueprint_dir })
}

/// **The answer a pick of candidate zero records**: nothing was changed, and that was the choice.
const LEFT_AS_IS: &str = "left as it is (candidate 0)";

/// **A candidate as an agent asks for it**: an optional label and the operations a pick runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateParam {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub operations: Vec<notes::CandidateOp>,
}

/// **One operation a pick committed, as the log records it**: what ran, what puts it back and what it
/// left behind. Carried in a `note_answer` line's inverse and `after`, so Cmd+Z, its redo and the undo
/// guard's footprint all read the same record (UX-14, #745).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub operation: String,
    pub parameters: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inverse: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<serde_json::Value>,
}

/// **Try each candidate of a question in its own scratch copy, and write nothing** (UX-14, #745).
///
/// **One trial per candidate, from the same real map**: candidate 2 is tried against the map as it
/// stands, not against candidate 1's result, because the person will pick one. Each operation runs its
/// own `commit` on the copy, the way the fence tries a write ([`fence_refusal_naming`]), so a preview
/// cannot disagree with the pick that later runs the same operations; the real map file, the notes file
/// and the log are never opened for writing.
///
/// **A candidate may hold only an operation whose change is declared** (UX-06, #737): one the registry
/// does not know, one a trial may not run, one only an undo may make, one that records no inverse (a
/// pick must be one Cmd+Z) and one whose footprint says it changes nothing are all refused, naming the
/// first. Applying and undoing chains to compare candidates was rejected: it fights the append-only
/// log and its undo guard and pollutes the shared undo history.
///
/// Choosing is easier than instructing — suggestion acceptance was 0.55 with one suggestion and 0.74
/// with three (Dang et al. 2023, 10.1145/3544548.3580969).
fn try_candidates(ctx: &Ctx, asked: &[CandidateParam]) -> Result<Vec<notes::Candidate>, Refusal> {
    if asked.len() > notes::CANDIDATES_MAX {
        return Err(Refusal::new(format!(
            "a question offers at most {} candidates besides leaving things as they are, and this one offers {}. Nothing was changed.",
            notes::CANDIDATES_MAX,
            asked.len()
        )));
    }
    // **Names first, for every candidate**, so the first operation that cannot be a candidate is the
    // one the refusal names, whichever candidate it is in.
    for (at, candidate) in asked.iter().enumerate() {
        let number = at + 1;
        if candidate.operations.is_empty() {
            return Err(Refusal::new(format!(
                "candidate {number} has no operations, so picking it would change nothing; leaving things as they are is already candidate 0. Nothing was changed."
            )));
        }
        for named in &candidate.operations {
            let name = named.operation.as_str();
            let Some(op) = crate::ops::find(name) else {
                return Err(Refusal::new(format!(
                    "candidate {number} names `{name}`, which is not an operation this editor knows, so it declares no footprint and cannot be previewed. Nothing was changed."
                )));
            };
            if !trialled(name) {
                return Err(Refusal::new(format!(
                    "candidate {number} names `{name}`, which cannot be tried in a scratch copy (it is a note's own bookkeeping, or it reaches outside the project), so it cannot be previewed. Nothing was changed."
                )));
            }
            if op.only_as_undo(&named.parameters) {
                return Err(Refusal::new(format!(
                    "candidate {number} names `{name}` as an undo's put-back, which is not a change a person can pick. Nothing was changed."
                )));
            }
        }
    }
    let (Some(project), Some(open)) = (ctx.project.as_ref(), ctx.open.as_ref()) else {
        return Err(Refusal::new("no project and map are open, so candidates cannot be tried. Nothing was changed."));
    };
    let mut tried = Vec::with_capacity(asked.len());
    for (at, candidate) in asked.iter().enumerate() {
        let number = at + 1;
        let Some(mut trial) = open_trial(ctx, project, open) else {
            return Err(Refusal::new(format!("candidate {number} could not be tried (no scratch directory), so nothing was changed.")));
        };
        let result = (|| {
            for named in &candidate.operations {
                let name = named.operation.as_str();
                let Some(op) = crate::ops::find(name) else { continue };
                let outcome = op.commit(&mut trial.ctx, &named.parameters).map_err(|why| {
                    Refusal::new(format!("candidate {number}'s `{name}` was refused when tried in a scratch copy: {}. Nothing was changed.", why.0))
                })?;
                if outcome.inverse.is_none() {
                    return Err(Refusal::new(format!(
                        "candidate {number}'s `{name}` records no inverse, so one Cmd+Z could not take a pick of it back. Nothing was changed."
                    )));
                }
                let line = crate::ops::line_for(name, &named.parameters, &outcome, None, ctx.source, &ctx.session);
                let ground = match trial.ctx.open.as_ref() {
                    Some(after) => op.footprint(&line, &after.map),
                    None => op.footprint(&line, &open.map),
                };
                if ground.is_nothing() {
                    return Err(Refusal::new(format!(
                        "candidate {number} names `{name}`, which declares a footprint of nothing: it changes no project data, so a preview of it would show nothing. Nothing was changed."
                    )));
                }
            }
            Ok(())
        })();
        let after = trial.ctx.open.take();
        let _ = std::fs::remove_dir_all(&trial.root);
        result?;
        let change = match after.as_ref() {
            Some(after) => measure(&open.map, &after.map, &std::collections::HashSet::new()),
            None => notes::Change::default(),
        };
        tried.push(notes::Candidate {
            label: candidate.label.clone().unwrap_or_else(|| format!("Option {number}")),
            operations: candidate.operations.clone(),
            pieces: change.pieces,
            placements: change.placements,
        });
    }
    Ok(tried)
}

/// **The note-and-map state a pick leaves, with the steps it ran** for [`talk_footprint`].
fn after_of_pick(ctx: &Ctx, steps: &[Step]) -> Option<serde_json::Value> {
    let mut after = state_of_open(ctx)?;
    if !steps.is_empty() {
        after["picked"] = serde_json::to_value(steps).ok()?;
    }
    Some(after)
}

/// **The person picks a candidate** (UX-14, #745): `note_answer` with `pick`. `0` leaves things as they
/// are; `n` commits candidate `n`'s operations in order, each through its own `commit`, and answers the
/// question — all in this one operation, so the log holds one line and one Cmd+Z takes the whole list
/// back ([`replay_pick`] is that undo).
///
/// **The person's choice, so an agent's door may not make it**: the point of the card is that the
/// person chooses between results, and an agent that picked its own candidate would have answered its
/// own question. **All or nothing**: a step refused at the pick (the map moved since the trial) takes the
/// earlier steps back and changes nothing.
fn answer_by_pick(ctx: &mut Ctx, p: &TalkParams, write: bool) -> Result<Option<Outcome>, Refusal> {
    let pick = p.pick.unwrap_or(0);
    let id = p.id.as_deref().ok_or_else(|| Refusal::new("note_answer names the note by `id`. Nothing was changed."))?;
    if p.answer.is_some() {
        return Err(Refusal::new("note_answer takes `answer` or `pick`, not both. Nothing was changed."));
    }
    if ctx.source == crate::ops::Source::Agent {
        return Err(Refusal::new(format!(
            "the pick on note {id} is the person's: they choose between the candidates you offered, so an agent cannot answer its own question. Nothing was changed."
        )));
    }
    let path = notes_path(ctx)?;
    let notes = Notes::load(&path).map_err(Refusal::new)?;
    let before = notes.notes.clone();
    let note = notes.get(id).ok_or_else(|| Refusal::new(format!("no note {id} on this map. Nothing was changed.")))?;
    if note.pending_question().is_none() {
        return Err(Refusal::new(format!("note {id} has no question waiting, so there is nothing to pick. Nothing was changed.")));
    }
    let offered = note.pending_candidates();
    let chosen = match pick {
        0 => None,
        n => Some(offered.get(n - 1).cloned().ok_or_else(|| {
            Refusal::new(format!("note {id}'s question offers {} candidate(s) besides 0, which leaves things as they are, so there is no candidate {n}. Nothing was changed.", offered.len()))
        })?),
    };
    if let Some(candidate) = &chosen
        && let Some(unknown) = candidate.operations.iter().find(|o| crate::ops::find(&o.operation).is_none())
    {
        return Err(Refusal::new(format!("candidate {pick} names `{}`, which is not an operation this editor knows. Nothing was changed.", unknown.operation)));
    }
    if !write {
        return Ok(None);
    }
    let now = p.at.unwrap_or_else(now_secs);
    let steps = match &chosen {
        Some(candidate) => commit_steps(
            ctx,
            candidate.operations.iter().map(|o| (o.operation.clone(), o.parameters.clone())).collect(),
            &format!("candidate {pick}"),
        )?,
        None => Vec::new(),
    };
    let said = match &chosen {
        Some(candidate) => format!("picked candidate {pick}: {}", candidate.label),
        None => LEFT_AS_IS.to_owned(),
    };
    let written = Notes::load(&path).map_err(Refusal::new).and_then(|mut notes| {
        notes.answer(id, &said, now).map_err(Refusal::new)?;
        notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))
    });
    if let Err(refusal) = written {
        return Err(match take_steps_back(ctx, &steps) {
            Ok(()) => refusal,
            Err(stuck) => Refusal::new(format!("{} Taking back the pick's steps failed ({stuck}), so the map may differ from before.", refusal.0)),
        });
    }
    announce_written(ctx, &path);
    let inverse = if steps.is_empty() { json!({"id": id, "restore": before}) } else { json!({"id": id, "restore": before, "unpick": steps}) };
    Ok(Some(Outcome {
        summary: format!("{said} on note {id} ({} operation(s))", steps.len()),
        affected: steps.len().max(1),
        saved: true,
        inverse: Some(inverse),
        after: after_of_pick(ctx, &steps),
    }))
}

/// **A pick taken back, or put back** (UX-14, #745): the undo and the redo of [`answer_by_pick`].
///
/// `unpick` runs each step's recorded inverse, newest first; `repick` runs each step's parameters
/// again, oldest first; either way the notes go back to `restore` with it, so the map and the note
/// move together. Each answers with the other direction as its own inverse, so Cmd+Z then Cmd+Shift+Z
/// then Cmd+Z stays one step each.
fn replay_pick(ctx: &mut Ctx, p: &TalkParams, write: bool) -> Result<Option<Outcome>, Refusal> {
    let restore = p.restore.clone().ok_or_else(|| Refusal::new("a pick is taken back with the notes as they stood. Nothing was changed."))?;
    let path = notes_path(ctx)?;
    let before = Notes::load(&path).map_err(Refusal::new)?.notes;
    if !write {
        return Ok(None);
    }
    let (ran, picked, back) = if !p.unpick.is_empty() {
        let wanted = p
            .unpick
            .iter()
            .rev()
            .map(|step| {
                step.inverse
                    .clone()
                    .map(|inverse| (step.operation.clone(), inverse))
                    .ok_or_else(|| Refusal::new(format!("`{}` records no inverse, so its change cannot be taken back. Nothing was changed.", step.operation)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let ran = commit_steps(ctx, wanted, "taking the pick back")?;
        let again: Vec<Step> = p
            .unpick
            .iter()
            .map(|s| Step { operation: s.operation.clone(), parameters: s.parameters.clone(), inverse: None, after: None })
            .collect();
        (ran, p.unpick.clone(), json!({"repick": again}))
    } else {
        let wanted = p.repick.iter().map(|s| (s.operation.clone(), s.parameters.clone())).collect();
        let ran = commit_steps(ctx, wanted, "putting the pick back")?;
        let back = json!({"unpick": ran});
        (ran.clone(), ran, back)
    };
    let written = Notes::load(&path).map_err(Refusal::new).and_then(|mut notes| {
        notes.notes = restore;
        notes.save(&path).map_err(|e| Refusal::new(format!("the notes file refused the change, so nothing was written: {e}")))
    });
    if let Err(refusal) = written {
        return Err(match take_steps_back(ctx, &ran) {
            Ok(()) => refusal,
            Err(stuck) => Refusal::new(format!("{} Putting the steps back failed ({stuck}), so the map may differ from before.", refusal.0)),
        });
    }
    announce_written(ctx, &path);
    let mut inverse = json!({"id": p.id, "restore": before});
    if let (Some(into), Some(extra)) = (inverse.as_object_mut(), back.as_object()) {
        into.extend(extra.clone());
    }
    Ok(Some(Outcome {
        summary: format!("{} a pick ({} operation(s))", if p.unpick.is_empty() { "put back" } else { "took back" }, picked.len()),
        affected: picked.len().max(1),
        saved: true,
        inverse: Some(inverse),
        after: after_of_pick(ctx, &picked),
    }))
}

/// **Commit `wanted` in order, or none of it**: each step's own `commit`, and when one is refused the
/// steps already made are taken back through their recorded inverses (UX-14, #745).
///
/// The answer is the steps as they ran, each with the inverse and `after` its operation gave, which is
/// what makes the whole list one undo step.
fn commit_steps(ctx: &mut Ctx, wanted: Vec<(String, serde_json::Value)>, what: &str) -> Result<Vec<Step>, Refusal> {
    let mut done: Vec<Step> = Vec::with_capacity(wanted.len());
    for (operation, parameters) in wanted {
        let outcome = match crate::ops::find(&operation) {
            Some(op) => op.commit(ctx, &parameters),
            None => Err(Refusal::new(format!("`{operation}` is not an operation this editor knows"))),
        };
        let why = match outcome {
            Ok(outcome) if outcome.inverse.is_some() => {
                done.push(Step { operation, parameters, inverse: outcome.inverse, after: outcome.after });
                continue;
            }
            Ok(_) => format!("`{operation}` records no inverse, so its change stays in place"),
            Err(refusal) => format!("`{operation}` was refused: {}", refusal.0),
        };
        return Err(Refusal::new(match take_steps_back(ctx, &done) {
            Ok(()) => format!("{what}: {why}. Nothing was changed."),
            Err(stuck) => format!("{what}: {why}. Taking back the steps before it failed ({stuck}), so the map may differ from before."),
        }));
    }
    Ok(done)
}

/// **Put back steps through their own recorded inverses, newest first.**
fn take_steps_back(ctx: &mut Ctx, steps: &[Step]) -> Result<(), String> {
    for step in steps.iter().rev() {
        let (Some(op), Some(inverse)) = (crate::ops::find(&step.operation), step.inverse.as_ref()) else {
            return Err(format!("`{}` has no inverse to run", step.operation));
        };
        op.commit(ctx, inverse).map_err(|why| format!("`{}`: {}", step.operation, why.0))?;
    }
    Ok(())
}

/// **The ground of a `note_answer` line**: the notes file it rewrote, and every step a pick committed
/// (UX-14, #745), each read from its own operation's declaration over the recorded `params`, `inverse`
/// and `after` — so the undo guard sees a pick as the union of what its operations touched, and one
/// that touched the whole map as the whole map.
fn talk_footprint(line: &crate::ops::Entry, map: &blueprint_model::map::Map) -> crate::ops::Footprint {
    use crate::ops::Footprint;
    let notes_ground = crate::ops::kind_footprint(line, "notes");
    let Some(picked) = line.after.as_ref().and_then(|a| a.get("picked")).and_then(|p| p.as_array()) else {
        return notes_ground;
    };
    let (mut rows, mut cells, mut files) = match notes_ground {
        Footprint::Named { rows, cells, files } => (rows, cells, files),
        other => return other,
    };
    for step in picked {
        let Ok(step) = serde_json::from_value::<Step>(step.clone()) else { return Footprint::Map };
        // **A step this editor does not know is the whole map**: a line from a newer editor is never
        // assumed to have touched nothing.
        let Some(op) = crate::ops::find(&step.operation) else { return Footprint::Map };
        let outcome = Outcome { summary: String::new(), affected: 0, saved: true, inverse: step.inverse.clone(), after: step.after.clone() };
        let entry = crate::ops::line_for(&step.operation, &step.parameters, &outcome, None, line.source, &line.session);
        match op.footprint(&entry, map) {
            Footprint::Map => return Footprint::Map,
            Footprint::Nothing => {}
            Footprint::Named { rows: r, cells: c, files: f } => {
                rows.extend(r);
                cells.extend(c);
                files.extend(f);
            }
        }
    }
    rows.sort();
    rows.dedup();
    cells.sort();
    cells.dedup();
    files.sort();
    files.dedup();
    Footprint::named(rows, cells, files)
}

/// **A file at `from` copied to `to`, whole.** A trial that reads the project's log must read the
/// same lines the real change will, not a stale copy. Written through
/// [`blueprint_model::atomic_file::write`] like every other file the editor writes (H2, #199): the
/// trial's own copy is not a project file, but a second route to a file is a second route to be
/// wrong, and the scratch copy needs no exception.
fn copy_whole(from: &std::path::Path, to: &std::path::Path) {
    if let Ok(bytes) = std::fs::read(from) {
        let _ = blueprint_model::atomic_file::write(to, bytes);
    }
}

/// **The files of one project directory mirrored into the trial's**, so an operation that reads what
/// stands there (the terrain it is about to stroke, the volume it is about to carve) reads the same
/// thing it would read for real.
fn mirror(from: &std::path::Path, to: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(from) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
        {
            let _ = blueprint_model::atomic_file::write(&to.join(entry.file_name()), bytes);
        }
    }
}

/// **The cells a terrain change touched**, from the real field and the trial's, or `None` when the
/// trial wrote no terrain. A stroke's own inverse names the cells it replaced, but comparing the two
/// fields is the one measure that also catches a `create` — and it cannot be fooled by a stroke that
/// changed a cell back to its old height.
fn terrain_change(ctx: &Ctx, trial_blueprint: &std::path::Path) -> Option<(i32, i32, i32, i32)> {
    let open = ctx.open.as_ref()?;
    let project = ctx.project.as_ref()?;
    // **The map's name is the terrain file's stem**: `OpenMap::map.name` is the stem `map_open`
    // refuses to let hold a path, and `ops_terrain::path_of` writes `<stem>.yaml` under `terrain/`.
    let stem = blueprint_model::naming::map_file_name(&open.map.name);
    let stem = stem.trim_end_matches(".map.yaml");
    let file = format!("{stem}.yaml");
    let real = std::fs::read_to_string(project.blueprint_dir.join("terrain").join(&file)).ok();
    let trial = std::fs::read_to_string(trial_blueprint.join("terrain").join(&file)).ok();
    if real == trial {
        return None;
    }
    use blueprint_model::heightfield::Heightfield;
    let trial_field = trial.as_deref().and_then(|text| Heightfield::parse(text).ok());
    let real_field = real.as_deref().and_then(|text| Heightfield::parse(text).ok());
    let field = trial_field.as_ref().or(real_field.as_ref())?;
    // **The ground the stroke actually moved**, not the field it sits in (#706): a 16 m map is one
    // note's worth of cells only where the brush went, and a stroke at its corner is a stroke in the
    // corner. A created terrain with nothing before it is the whole field, because all of it is new.
    let cell = blueprint_model::grid::TILE;
    let to_cells = |x: f32, z: f32| ((x / cell).floor() as i32, (z / cell).floor() as i32);
    let mut a: Option<(i32, i32, i32, i32)> = None;
    for i in 0..field.heights.len() {
        let moved = match &real_field {
            Some(before) => before.heights.get(i) != field.heights.get(i),
            None => true,
        };
        if !moved {
            continue;
        }
        let (cx, cz) = ((i % field.width) as f32, (i / field.width) as f32);
        let (cx0, cz0) = to_cells(field.origin.0 + cx * field.cell_m, field.origin.1 + cz * field.cell_m);
        let (cx1, cz1) = to_cells(field.origin.0 + (cx + 1.0) * field.cell_m, field.origin.1 + (cz + 1.0) * field.cell_m);
        a = Some(match a {
            None => (cx0, cz0, cx1, cz1),
            Some((x0, z0, x1, z1)) => (x0.min(cx0), z0.min(cz0), x1.max(cx1), z1.max(cz1)),
        });
    }
    a
}

/// **The world box of every carve the trial wrote to any of the project's volume files** (#711), or
/// empty when it wrote none.
///
/// **A carve's ground has no other measure.** `volume_edit` and `volume_set` change no map row and no
/// terrain cell: they rewrite `<blueprint_dir>/volume/<map>.yaml`, a list of primitives, and the ground
/// comes from meshing that list. The fence cannot mesh it — that is the isomesh feature and a whole
/// field — so it reads the boxes of the entries the change put in the file and holds each to the note's
/// own rectangle.
///
/// **Every map, because the call names one** (director's review of #711): `volume_edit {"map": "other"}`
/// writes `other.yaml` whichever map is open, so reading only the open map's file would let that write
/// go unmeasured. The trial's whole `volume/` directory is compared with the real one file by file.
///
/// **What the change wrote, not what the file holds.** A map's volume may already carry a gallery dug
/// by somebody else before the note was made, and a fence that named it would refuse every carve on
/// that map. So each file's entries are compared **as a multiset**: an entry of the trial that the real
/// file does not hold is one this call wrote. A `remove` that renumbers the list (index 0 gone leaves
/// the outside carve at index 0) therefore does not credit the surviving carve to this call, which a
/// position-by-position comparison did (director's review of #711).
///
/// **Carves only.** An `Add` makes ground rather than taking it, so a box it writes is not a carve's
/// bite.
fn carves_written(real_blueprint: &std::path::Path, trial_blueprint: &std::path::Path) -> Vec<[f32; 6]> {
    use blueprint_model::volume::{Mode, Volume};
    let dir = |root: &std::path::Path| root.join("volume");
    let Ok(entries) = std::fs::read_dir(dir(trial_blueprint)) else { return Vec::new() };
    let mut names: Vec<std::ffi::OsString> = entries.flatten().map(|e| e.file_name()).collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let read = |root: &std::path::Path| {
            std::fs::read_to_string(dir(root).join(&name))
                .ok()
                .and_then(|text| Volume::parse(&text).ok())
                .map(|v| v.edits)
                .unwrap_or_default()
        };
        let mut before = read(real_blueprint);
        let after = read(trial_blueprint);
        for edit in &after {
            // **Taken out of what stood**, one entry at a time, so an entry the real file already held
            // is not this call's, however the list has shifted around it.
            let at = before.iter().position(|was| was == edit);
            match at {
                Some(i) => {
                    before.remove(i);
                }
                None => {
                    if edit.mode == Mode::Carve {
                        let b = edit.bounds();
                        out.push([b.min_m[0], b.min_m[1], b.min_m[2], b.max_m[0], b.max_m[1], b.max_m[2]]);
                    }
                }
            }
        }
    }
    out
}
