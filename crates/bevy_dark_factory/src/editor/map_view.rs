//! **The Map's views: their sources, their verbs and what mounts them** (HC-19, #786, #787; `docs/design/hot-chrome.md` C4, C5).
//!
//! The INSPECTOR (`src/views/map.yaml`), the PLACE palette (`src/views/map_palette.yaml`), the triangle count in the chrome bar (`src/views/map_cost.yaml`) and the
//! TERRAIN section of the World workspace (`src/views/map_terrain.yaml`) are views. This module is what they ask of Rust: the **sources** that decide what a list's
//! rows are (`map_scripts`, `map_data`, `map_notes`, `map_plan`, `map_chips`, `map_palette_state`, `map_cost`, `map_features`), the one **verb** a node needs
//! (`map_anchor_chip`), the **words** the Rust side draws, and the systems that put on a node what a view cannot say: a portrait on a slot, a picture on a review
//! box, a table in the DATA list's slot, and the readout's marker on the text inside each field.
//!
//! **A source is the system that used to fill a list**, with its clock and its comparison kept: `refresh_scripts_list` read the files twice a second and drew the rows
//! again only when they changed, and `map_scripts` answers the same value until they do, so the view patches nothing on a frame that changed nothing.
//!
//! **The views are mounted in `Update`, after the views are read** (`view_host::sync_views`), and not in `OnEnter`: a stepped editor runs its first state transition before
//! any view is read, and gooey refuses a `ViewRoot` spawned while `ViewDefs` is empty and never builds it (`project_page::mount_the_page`'s lesson). `OnEnter` spawns only
//! the box a view is mounted in ([`MountView`]).

use bevy_gooey::{ViewApp as _, ViewCall, ViewSet};
use serde_json::{Value, json};

use super::*;
use crate::words::{Word, Words};

/// The views' ids: the file stems of `src/views/`.
pub(super) const MAP_VIEW: &str = "map";
pub(super) const PALETTE_VIEW: &str = "map_palette";
pub(super) const COST_VIEW: &str = "map_cost";
pub(super) const TERRAIN_VIEW: &str = "map_terrain";

/// How often the lists that read a file look at it again, in seconds: twice a second, as they always did.
const LIST_LOOK_S: f32 = 0.5;

// ── the words the Rust side draws ───────────────────────────────────────────────────────────────────────────────────────────────────

pub(super) const MAP_TITLE: Word = Word("map.panel_title");
pub(super) const PALETTE_TITLE: Word = Word("map_palette.panel_title");
pub(super) const FIELD_LAST: Word = Word("map.field_last");
pub(super) const FIELD_HINT: Word = Word("map.field_hint");
pub(super) const FAMILY_IDLE: Word = Word("map.family_idle");
pub(super) const CROWD_IDLE: Word = Word("map.crowd_idle");
pub(super) const DATA_IDLE: Word = Word("map.data_idle");
pub(super) const TERRAIN_IDLE: Word = Word("map_terrain.idle");
const TRIGGER_LINE: Word = Word("map.trigger_line(id,on,who)");
const TRIGGER_PEOPLE: Word = Word("map.trigger_people(people)");
const TRIGGER_FACTION: Word = Word("map.trigger_faction(faction)");
const TRIGGER_AREA: Word = Word("map.trigger_area");
pub(super) const DATA_COLUMN_FILE: Word = Word("map.data_column_file");
pub(super) const DATA_COLUMN_PATH: Word = Word("map.data_column_path");
pub(super) const DATA_COLUMN_VALUE: Word = Word("map.data_column_value");
const NOTES_SHOW: Word = Word("map.notes_show(status)");
const NOTES_SHOW_ALL: Word = Word("map.notes_show_all");
const NOTE_LINE: Word = Word("map.note_line(id,status,text)");
const NOTE_HELD: Word = Word("map.note_held(text,by)");
const NOTE_HELD_WAITING: Word = Word("map.note_held_waiting(text,by,question)");
const NOTE_SUMMARY: Word = Word("map.note_summary(summary)");
const NOTE_ASSUMED: Word = Word("map.note_assumed(assumption)");
const NOTE_BEFORE: Word = Word("map.note_before(capture)");
const NOTE_AFTER: Word = Word("map.note_after(capture)");
const NOTE_CLAIM: Word = Word("map.note_claim");
const NOTE_YES: Word = Word("map.note_yes");
const NOTE_NO: Word = Word("map.note_no");
const NOTE_STOP: Word = Word("map.note_stop");
const NOTE_RENEW: Word = Word("map.note_renew");
const NOTE_ASK: Word = Word("map.note_ask");
const NOTE_DONE: Word = Word("map.note_done");
const NOTE_KEEP: Word = Word("map.note_keep");
const NOTE_UNDO: Word = Word("map.note_undo");
pub(super) const NOTE_EDITING: Word = Word("map.note_editing(id)");
pub(super) const NOTE_FRAMED_OPS: Word = Word("map.note_framed_ops(count,op)");
pub(super) const NOTE_FRAMED: Word = Word("map.note_framed(id,status)");
const CHIP_FLIPPED: Word = Word("map.chip_flipped(said)");
pub(super) const NOTE_EDITOR_LABEL: Word = Word("map.note_editor_label(id)");
pub(super) const CELL_EDITOR_LABEL: Word = Word("map.cell_editor_label(file,path)");
const CHANGE_CHIP: Word = Word("map.change_chip(what)");
const LIKE_CHIP: Word = Word("map.like_chip(what)");
const RULE: Word = Word("map_palette.rule(mark)");
const DRAWN: Word = Word("map_cost.drawn(count)");

/// **Every word the Rust side of the Map's views draws**: a word missing from the files refuses the load, naming it.
const REQUIRED: &[Word] = &[
    MAP_TITLE,
    PALETTE_TITLE,
    FIELD_LAST,
    FIELD_HINT,
    FAMILY_IDLE,
    CROWD_IDLE,
    DATA_IDLE,
    TERRAIN_IDLE,
    TRIGGER_LINE,
    TRIGGER_PEOPLE,
    TRIGGER_FACTION,
    TRIGGER_AREA,
    DATA_COLUMN_FILE,
    DATA_COLUMN_PATH,
    DATA_COLUMN_VALUE,
    NOTES_SHOW,
    NOTES_SHOW_ALL,
    NOTE_LINE,
    NOTE_HELD,
    NOTE_HELD_WAITING,
    NOTE_SUMMARY,
    NOTE_ASSUMED,
    NOTE_BEFORE,
    NOTE_AFTER,
    NOTE_CLAIM,
    NOTE_YES,
    NOTE_NO,
    NOTE_STOP,
    NOTE_RENEW,
    NOTE_ASK,
    NOTE_DONE,
    NOTE_KEEP,
    NOTE_UNDO,
    NOTE_EDITING,
    NOTE_FRAMED_OPS,
    NOTE_FRAMED,
    NOTE_EDITOR_LABEL,
    CELL_EDITOR_LABEL,
    CHIP_FLIPPED,
    CHANGE_CHIP,
    LIKE_CHIP,
    RULE,
    DRAWN,
];

// ── mounting ───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// **The box a view is mounted in, until the views are read**: [`mount_the_views`] gives it its `ViewRoot` in `Update`, after `sync_views`.
#[derive(Component)]
pub(super) struct MountView(pub(super) &'static str);

/// **Mount each view whose box was spawned**, the frame after the views are read (see the module's note).
fn mount_the_views(mut commands: Commands, added: Query<(Entity, &MountView), Added<MountView>>) {
    for (mount, view) in &added {
        commands.entity(mount).insert(bevy_gooey::ViewRoot { view: view.0.to_owned() });
    }
}

/// **The Map door's furniture, as the boxes its views are mounted in**: the INSPECTOR in the left dock, the PLACE palette in the right and the triangle count in the
/// chrome bar, spawned where the hand-built panels were, on the same entry to the door. The panels and the readout carry `MapRoot` so `tiles::apply_mode` hides them
/// with the rest of the Map tab: a triangle count is a fact about the map, not about the application.
pub(super) fn spawn_the_map_views(mut commands: Commands, frame: Res<crate::chrome::Frame>, words: Res<Words>) {
    let _timed = crate::profile::door_span("editor::spawn_the_map_views");
    commands.spawn((MountView(MAP_VIEW), crate::tiles::MapRoot, crate::view_widgets::map::panel_mount(crate::chrome::Side::Left, words.text(MAP_TITLE)), ChildOf(frame.left)));
    commands.spawn((MountView(PALETTE_VIEW), crate::tiles::MapRoot, crate::view_widgets::map::panel_mount(crate::chrome::Side::Right, words.text(PALETTE_TITLE)), ChildOf(frame.right)));
    commands.spawn((MountView(COST_VIEW), crate::view_widgets::map::bar_mount(), ChildOf(frame.chrome_bar)));
}

/// **The TERRAIN section** (#99, NV-08 #385): one line, `<brush> <x> <z> <radius_m> <strength>`, e.g. `raise 12 8 6 2`; Enter sculpts the open map's ground through
/// `terrain_stroke`. **In the World workspace, not in the Map's INSPECTOR**: terrain is the ground under the level, and the world's panels are one job
/// (`docs/ui/vision.md` §4); the field is the same node with the same observers, so only where it is spawned moved. `p` is where the section goes; the view is
/// mounted there once the views are read.
pub(crate) fn spawn_terrain_section(p: &mut ChildSpawnerCommands) {
    p.spawn((MountView(TERRAIN_VIEW), crate::view_widgets::map::slot_mount()));
}

// ── the sources ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// **`map_features`**: what this build has, for a section that exists only where its crates are built.
fn map_features() -> Value {
    json!({ "crowd": cfg!(all(feature = "bevy_orca", feature = "bevy_stigmergy")) })
}

/// **`map_chips`**: one chip per anchor of the open note box, showing its role (#709). The row is there only while the box holds anchors.
fn map_chips(note_box: Option<Res<NoteBox>>, words: Res<Words>) -> Value {
    let anchors = note_box.as_deref().and_then(|b| b.draft.as_ref()).map(|d| d.anchors.as_slice()).filter(|a| !a.is_empty());
    let chips: Vec<Value> = anchors
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(at, anchor)| {
            let word = match anchor.role {
                blueprint_model::notes::Role::Change => CHANGE_CHIP,
                blueprint_model::notes::Role::Like => LIKE_CHIP,
            };
            json!({ "at": at, "words": words.format(word, &[("what", &anchor.said())]) })
        })
        .collect();
    json!({ "shown": !chips.is_empty(), "chips": chips })
}

/// **An anchor's chip was pressed** (verb `map_anchor_chip`): flip its role, and say so. A chip whose index no longer names an anchor does nothing rather than
/// flipping its neighbour.
fn anchor_chip_pressed(call: In<ViewCall>, words: Res<Words>, note_box: Option<ResMut<NoteBox>>, state: Option<ResMut<EditorState>>) -> Result<(), String> {
    // `Option`, because a verb runs wherever its view is: a missing resource panics at param validation rather than skipping.
    let (Some(mut note_box), Some(mut state)) = (note_box, state) else { return Ok(()) };
    let at = call.args.get("at").and_then(Value::as_u64).ok_or("a chip names the anchor it flips")? as usize;
    let Some(draft) = note_box.draft.as_mut() else { return Ok(()) };
    if !draft.flip_role(at) {
        return Ok(());
    }
    let said = draft.anchors.get(at).map(blueprint_model::notes::Anchor::said).unwrap_or_default();
    state.status.note(words.format(CHIP_FLIPPED, &[("said", &said)]));
    Ok(())
}

/// **`map_scripts`**: one row per trigger of the open map, or the one line that says there is none. The items are flat, so the rows and the line stand as siblings
/// under the list. Read twice a second, answered from memory in between.
fn map_scripts(time: Res<Time>, words: Res<Words>, project: Option<Res<Project>>, open: Option<Res<OpenMap>>, mut shown: Local<(Option<Value>, f32)>) -> Value {
    let (last, since) = &mut *shown;
    *since += time.delta_secs();
    if let Some(last) = last.as_ref()
        && *since < LIST_LOOK_S
    {
        return last.clone();
    }
    *since = 0.0;
    let triggers = match (project, open) {
        (Some(p), Some(o)) => crate::ops_scripts::scripts_of(&p, &o.map.name).triggers,
        _ => Vec::new(),
    };
    let mut items: Vec<Value> = triggers
        .iter()
        .map(|t| {
            let who = if !t.bind.people.is_empty() {
                words.format(TRIGGER_PEOPLE, &[("people", &t.bind.people.join(", "))])
            } else if let Some(f) = &t.bind.faction {
                words.format(TRIGGER_FACTION, &[("faction", f)])
            } else if t.bind.area.is_some() {
                words.text(TRIGGER_AREA).to_owned()
            } else {
                String::new()
            };
            json!({ "key": t.id, "none": false, "row": true, "line": words.format(TRIGGER_LINE, &[("id", &t.id), ("on", &t.on), ("who", &who)]), "edit": crate::ops_scripts::trigger_line(t) })
        })
        .collect();
    if items.is_empty() {
        items.push(json!({ "key": "none", "none": true, "row": false, "line": "", "edit": "" }));
    }
    let now = json!({ "items": items });
    *last = Some(now.clone());
    now
}

/// **What the DATA list last read**: the leaves of every registered file, and the refusal of a registry the loader would not read. A resource, so the source and the
/// table the slot holds read one answer.
#[derive(Resource, Default, Clone, PartialEq)]
pub(crate) struct DataListed {
    rows: Vec<crate::ops_data::LeafRow>,
    refusal: Option<String>,
    read: bool,
}

/// **Read the registered files' leaves twice a second**, and write them only when they changed. **The refusal is part of what was last drawn**, not only the rows (#631):
/// a registry that was refused and is then fixed draws the same empty list, so comparing rows alone would leave the refusal's sentence on screen after the fault was
/// gone.
fn read_the_data_listing(time: Res<Time>, project: Option<Res<Project>>, mut listed: ResMut<DataListed>, mut since: Local<f32>) {
    *since += time.delta_secs();
    if listed.read && *since < LIST_LOOK_S {
        return;
    }
    *since = 0.0;
    let (rows, refusal) = project.map(|p| crate::ops_data::listing(&p.blueprint_dir)).unwrap_or_default();
    let now = DataListed { rows, refusal, read: true };
    if *listed != now {
        *listed = now;
    }
}

/// **`map_data`**: which of the three the DATA list says: no file registered, a registry the loader refused (and why), or the table of leaves.
fn map_data(listed: Res<DataListed>) -> Value {
    let empty = listed.rows.is_empty();
    json!({
        "none": empty && listed.refusal.is_none(),
        "refused": empty && listed.refusal.is_some(),
        "refusal": listed.refusal.clone().unwrap_or_default(),
        "rows": !empty,
    })
}

/// **Where the DATA table is, once its slot exists**: a gooey table of file, path and value, whose rows are handed to the table that is there (it keeps its scroll and
/// its sort) and spawned only while there are rows (`data_table_slot` is `when: map_data.rows`), which keeps its header cells (gooey draws them as buttons) out of
/// screens that count every button in the world.
fn fill_the_data_table(
    mut commands: Commands,
    words: Res<Words>,
    listed: Res<DataListed>,
    slots: Query<Entity, Added<DataTableSlot>>,
    mut tables: Query<&mut bevy_gooey::Table, With<DataTable>>,
) {
    for slot in &slots {
        commands.entity(slot).with_children(|p| {
            p.spawn((
                bevy_gooey::table(
                    [
                        // **Every column wraps at its edge** (`bevy_gooey::Column::wrap`, #536): a long path or value breaks onto a second line inside its column.
                        bevy_gooey::Column::new(words.text(DATA_COLUMN_FILE)).width(DATA_COLUMN_FILE_W).wrap(),
                        bevy_gooey::Column::new(words.text(DATA_COLUMN_PATH)).width(DATA_COLUMN_PATH_W).wrap(),
                        bevy_gooey::Column::new(words.text(DATA_COLUMN_VALUE)).width(DATA_COLUMN_VALUE_W).wrap(),
                    ],
                    DataRows(listed.rows.clone()),
                ),
                DataTable,
                bevy_gooey::TableRows(DATA_TABLE_ROWS),
                bevy_gooey::observe(open_the_cell),
            ));
        });
    }
    if listed.is_changed()
        && !listed.rows.is_empty()
        && slots.is_empty()
        && let Ok(mut table) = tables.single_mut()
    {
        table.set_source(DataRows(listed.rows.clone()));
    }
}

/// **`map_plan`**: a count, then `<n> [<status>] <text>` per step in the agent's order, or "no plan". Read twice a second, like the notes, so a `plan_set`, its undo
/// and a hand edit of the file all show. The first item is the heading line and the rest are the steps, each in the tone of its status.
fn map_plan(time: Res<Time>, open: Option<Res<OpenMap>>, mut shown: Local<(Option<(blueprint_model::plan::Plan, Value)>, f32)>) -> Value {
    use blueprint_model::plan::{self, Plan, Status};
    let (last, since) = &mut *shown;
    *since += time.delta_secs();
    if let Some((_, value)) = last.as_ref()
        && *since < LIST_LOOK_S
    {
        return value.clone();
    }
    *since = 0.0;
    let now = open.and_then(|o| Plan::load(&plan::path_for_map(&o.map_path)).ok()).unwrap_or_default();
    if let Some((plan, value)) = last.as_ref()
        && *plan == now
    {
        return value.clone();
    }
    let text = crate::ops_plan::plan_text(&now);
    let mut lines = text.iter().cloned();
    let head = if now.items.is_empty() { text.join("\n") } else { lines.next().unwrap_or_default() };
    let mut items = vec![json!({ "key": "head", "head": true, "pending": false, "doing": false, "done": false, "line": head })];
    if !now.items.is_empty() {
        items.extend(now.items.iter().zip(lines).enumerate().map(|(n, (item, line))| {
            json!({
                "key": format!("step{n}"),
                "head": false,
                "line": line,
                "pending": item.status == Status::Pending,
                "doing": item.status == Status::Doing,
                "done": matches!(item.status, Status::Done | Status::Skipped),
            })
        }));
    }
    let value = json!({ "items": items });
    *last = Some((now, value.clone()));
    value
}

/// **What the Notes list is built from besides its rows**: the open map's notes and the note a reveal selected. One parameter because the source is at clippy's
/// argument cap, and these two are the same subject.
#[derive(bevy::ecs::system::SystemParam)]
struct NoteSelection<'w, 's> {
    view: Res<'w, crate::notes_view::NotesView>,
    /// Read so the bundle's lifetime parameters are used; nothing walks it.
    _marker: std::marker::PhantomData<&'s ()>,
}

/// **One flat item of the Notes list**: every flag a node of the list's `when`s reads is present, `false` unless the item is that kind.
fn note_item(key: String, kind: &str, extra: Value) -> Value {
    let mut item = json!({
        "key": key,
        "bar": false,
        "none": false,
        "note": false,
        "review": false,
        "pictures_row": false,
        "ops_row": false,
        "buttons_row": false,
    });
    if let (Some(flags), Some(extra)) = (item.as_object_mut(), extra.as_object()) {
        if let Some(flag) = flags.get_mut(kind) {
            *flag = Value::Bool(true);
        }
        flags.extend(extra.iter().map(|(name, value)| (name.clone(), value.clone())));
    }
    item
}

/// One note's items, as the view reads them: its row, the lines of its review, the pictures of its capture, the operations it ran and its buttons. A row is only
/// the row; the others follow it as siblings, as they stood under the list before.
fn note_items(words: &Words, id: &str, status: &'static str, text: &str, waiting: bool, auto: bool, review: &NoteReview) -> Vec<Value> {
    let mut items = vec![note_item(format!("{id}:note"), "note", json!({ "id": id, "line": words.format(NOTE_LINE, &[("id", id), ("status", status), ("text", text)]), "auto": auto }))];
    for (n, line) in review.lines.iter().enumerate() {
        items.push(note_item(format!("{id}:review:{n}"), "review", json!({ "text": line })));
    }
    if !review.pictures.is_empty() {
        let pictures: Vec<Value> = review.pictures.iter().enumerate().map(|(n, path)| json!({ "n": n, "path": path })).collect();
        items.push(note_item(format!("{id}:pictures"), "pictures_row", json!({ "pictures": pictures })));
    }
    if !review.ops.is_empty() {
        let ops: Vec<Value> = review.ops.iter().enumerate().map(|(n, op)| json!({ "n": n, "op": op })).collect();
        items.push(note_item(format!("{id}:ops"), "ops_row", json!({ "ops": ops })));
    }
    // **Edit is on every note**, whatever its status: the text is the person's to correct. The rest follow the note's status.
    let offered: &[(&str, Word, &str)] = match (status, waiting) {
        ("sent", _) => &[("note_claim", NOTE_CLAIM, "")],
        ("claimed", true) => &[("note_answer", NOTE_YES, "yes"), ("note_answer", NOTE_NO, "no"), ("note_stop", NOTE_STOP, "")],
        ("claimed", false) => &[
            ("note_renew", NOTE_RENEW, ""),
            // **Stop, not Release** (#707): a release hands the note back and lifts the fence, so an agent that keeps going writes unfenced; a stop ends its work
            // where it stands and keeps what was done for review.
            ("note_stop", NOTE_STOP, ""),
            ("note_ask", NOTE_ASK, "Is this what you meant me to do?"),
            ("note_resolve", NOTE_DONE, "finished by hand"),
        ],
        ("done", _) => &[("note_keep", NOTE_KEEP, ""), ("note_undo_work", NOTE_UNDO, "")],
        _ => &[],
    };
    let mut buttons = vec![json!({ "n": 0, "is_edit": true, "is_lease": false, "id": id, "label": "", "lease": Value::Null })];
    buttons.extend(offered.iter().enumerate().map(|(n, (op, label, text))| {
        json!({ "n": n + 1, "is_edit": false, "is_lease": true, "id": id, "label": words.text(*label), "lease": { "id": id, "op": op, "text": text } })
    }));
    items.push(note_item(format!("{id}:buttons"), "buttons_row", json!({ "buttons": buttons })));
    items
}

/// What the Notes list last said, under which filter, and how long ago it looked.
type NotesShown = (Option<(Option<&'static str>, Value)>, f32);

/// **`map_notes`**: the open map's notes under the current filter, newest first, every status, resolved notes included. Read twice a second; answered from memory
/// while what it says is the same. The first item is the bar of the two buttons, then the line that says there are no notes or each note's items.
fn map_notes(
    time: Res<Time>,
    words: Res<Words>,
    filter: Res<NotesFilter>,
    inputs: NoteSelection<'_, '_>,
    mut local: Local<NotesShown>,
) -> Value {
    let (shown, since) = &mut *local;
    *since += time.delta_secs();
    if let Some((last_filter, value)) = shown.as_ref()
        && *since < LIST_LOOK_S
        && *last_filter == filter.0
    {
        return value.clone();
    }
    *since = 0.0;
    let all = inputs.view.notes();
    let listing = all.listing(filter.0);
    let status = filter.0.map_or_else(|| words.text(NOTES_SHOW_ALL).to_owned(), str::to_owned);
    let mut items = vec![note_item("bar".to_owned(), "bar", json!({ "filter": words.format(NOTES_SHOW, &[("status", &status)]) }))];
    if listing.is_empty() {
        items.push(note_item("none".to_owned(), "none", json!({})));
    }
    for n in listing {
        let waiting = n.pending_question();
        let text = match (n.holder(), waiting) {
            (Some(by), Some(q)) => words.format(NOTE_HELD_WAITING, &[("text", &n.text), ("by", by), ("question", q)]),
            (Some(by), None) => words.format(NOTE_HELD, &[("text", &n.text), ("by", by)]),
            (None, _) => n.text.clone(),
        };
        let review = match &n.state {
            blueprint_model::notes::State::Resolved { ops, summary, assumptions, captures } => {
                let mut lines = vec![words.format(NOTE_SUMMARY, &[("summary", summary)])];
                lines.extend(assumptions.iter().map(|a| words.format(NOTE_ASSUMED, &[("assumption", a)])));
                if let [before, after] = captures.as_slice() {
                    lines.push(words.format(NOTE_BEFORE, &[("capture", before)]));
                    lines.push(words.format(NOTE_AFTER, &[("capture", after)]));
                }
                let pictures = if captures.len() == 2 { captures.clone() } else { Vec::new() };
                NoteReview { lines, ops: ops.clone(), pictures }
            }
            _ => NoteReview::default(),
        };
        items.extend(note_items(&words, &n.id, n.status(), &text, waiting.is_some(), n.auto, &review));
    }
    let value = json!({ "items": items });
    *shown = Some((filter.0, value.clone()));
    value
}

/// **The revealed note is drawn selected** (review of #359, M3/M2): `SelectedNote` is what a reveal writes, and the row it names is the row a person's eye lands on.
/// Writes only when a row's selection moves.
fn select_the_revealed_note(selected: Option<Res<SelectedNote>>, rows: Query<(Entity, &NoteRow, Has<bevy::ui::Selected>)>, mut commands: Commands) {
    let revealed = selected.as_deref().and_then(|s| s.0.as_deref());
    for (entity, row, chosen) in &rows {
        let want = revealed == Some(row.id.as_str());
        if want && !chosen {
            commands.entity(entity).try_insert(bevy::ui::Selected);
        } else if !want && chosen {
            commands.entity(entity).try_remove::<bevy::ui::Selected>();
        }
    }
}

/// **A review's picture is drawn when the capture file decodes**: a fixed 4:3 thumbnail, a `sized` box that keeps `ImageNode`'s own mode. A file that is gone or will
/// not decode leaves the box empty.
fn give_the_review_pictures(mut commands: Commands, mut images: ResMut<Assets<Image>>, added: Query<(Entity, &map_marks::MapReviewPicture), Added<map_marks::MapReviewPicture>>) {
    for (entity, picture) in &added {
        let Some(bytes) = std::fs::read(&picture.0).ok() else { continue };
        let Ok(image) = Image::from_buffer(
            &bytes,
            bevy::image::ImageType::Extension("png"),
            bevy::image::CompressedImageFormats::NONE,
            true,
            bevy::image::ImageSampler::default(),
            bevy::asset::RenderAssetUsages::default(),
        ) else {
            continue;
        };
        commands.entity(entity).insert(ImageNode::new(images.add(image)));
    }
}

/// **`map_cost`**: the triangle count, **behind View → Show statistics** (#302): a count the author did not ask for is the first thing a newcomer reads at the top of
/// the window, so while it is off the line is empty and the sum over every visible mesh is not taken. Visible entities, not resident ones: a culled mesh costs memory,
/// not frame time. **A mesh the render world took is not counted** (#193): `try_indices_option` skips it instead of panicking.
fn map_cost(
    drawn: Query<(&ViewVisibility, &Mesh3d)>,
    meshes: Res<Assets<Mesh>>,
    settings: Option<Res<crate::settings::EditorSettings>>,
    words: Res<Words>,
) -> Value {
    if !settings.is_some_and(|s| s.show_statistics) {
        return json!({ "line": "", "dim": true, "busy": false, "heavy": false });
    }
    let total: usize = drawn
        .iter()
        .filter(|(v, _)| v.get())
        .filter_map(|(_, m)| meshes.get(&m.0))
        .filter_map(|m| match m.try_indices_option() {
            Ok(Some(i)) => Some(i.len() / 3),
            Ok(None) => Some(m.count_vertices() / 3),
            Err(_) => None,
        })
        .sum();
    let (heavy, busy) = (total > HEAVY_SCENE, total > BUSY_SCENE);
    json!({ "line": words.format(DRAWN, &[("count", &with_thousands(total))]), "dim": !heavy && !busy, "busy": busy && !heavy, "heavy": heavy })
}

/// **What the palette was last built from**: the answer, and the clocks it was built at.
#[derive(Default)]
struct PaletteBuilt {
    value: Option<Value>,
}

/// **`map_palette_state`**: the library grouped by its primary `kind`, in vocabulary order, filtered, with a folded group drawing its band alone.
///
/// Rebuilt when the project, the folds, the filter's *text* or the portraits changed, and the sentence that says what arms a row is rebuilt with it. **Which row is
/// armed is not here**: arming a brush must not draw a hundred and eighty rows again. **The booth bakes what the palette shows, in the order it shows it**, so the
/// rows an author is looking at fill in before the ones under a folded heading: written here and only here.
#[allow(clippy::too_many_arguments)]
fn map_palette_state(
    project: Option<Res<Project>>,
    open: Option<Res<OpenMap>>,
    filters: Option<Res<crate::filter::Filters>>,
    fold: Option<Res<Folded>>,
    words: Res<Words>,
    generation: Option<Res<crate::thumbs::ThumbGeneration>>,
    order: Option<ResMut<crate::thumbs::ThumbOrder>>,
    mut built: Local<PaletteBuilt>,
    mut last_text: Local<Option<FilterTexts>>,
    mut ran: Local<bool>,
) -> Value {
    let (Some(project), Some(open), Some(filters), Some(fold)) = (project, open, filters, fold) else { return built.value.clone().unwrap_or(Value::Null) };
    // **Did the filter's *text* change, or only which box has the keyboard?** (#278) `on_row_click` blurs the box after arming, and `blur` writes `Filters`.
    let text_now = crate::filter::filter_texts(&filters);
    let text_moved = last_text.as_ref() != Some(&text_now);
    let changed = project.is_changed() || fold.is_changed() || (filters.is_changed() && text_moved) || generation.is_some_and(|g| g.is_changed());
    if built.value.is_some() && *ran && !changed {
        return built.value.clone().unwrap_or(Value::Null);
    }
    *ran = true;
    *last_text = Some(text_now);
    if let Some(mut order) = order {
        order.0 = palette_indices(&project, &open, &fold, &filters).into_iter().filter_map(|ix| project.library.descriptors.get(ix).map(|d| d.id.clone())).collect();
    }
    // One flat list, so a group's band and its rows stand as siblings under the palette's list, as they always did. Every flag a node's `when` reads is on every item.
    let item = |key: String, kind: &str, extra: Value| {
        let mut item = json!({ "key": key, "empty": false, "band": false, "row": false });
        if let (Some(flags), Some(extra)) = (item.as_object_mut(), extra.as_object()) {
            if let Some(flag) = flags.get_mut(kind) {
                *flag = Value::Bool(true);
            }
            flags.extend(extra.iter().map(|(name, value)| (name.clone(), value.clone())));
        }
        item
    };
    let mut items: Vec<Value> = Vec::new();
    // **A library with no pieces says so, and where to get some** (#301): the one **Add meshes…** on the map's door, here in the right dock, so the map stays clear.
    if project.library.descriptors.is_empty() {
        items.push(item("empty".to_owned(), "empty", json!({ "no_pieces": crate::add_meshes::NO_PIECES, "add_meshes": crate::add_meshes::ACTION })));
    }
    for (category, members) in palette_categories(&project, &open, &filters) {
        let folded = fold.0.contains(&category);
        items.push(item(
            format!("band:{category}"),
            "band",
            json!({
                "category": category,
                "title": category.to_uppercase(),
                "count": format!("{}", members.len()),
                "fold_mark": crate::marks::fold_glyph(folded).to_string(),
            }),
        ));
        if folded {
            continue;
        }
        for ix in members {
            let Some(d) = project.library.descriptors.get(ix) else { continue };
            let tris = project.triangles.get(ix).copied().unwrap_or(0);
            items.push(item(
                format!("row:{}", d.id),
                "row",
                json!({
                    "index": ix,
                    "id": d.id,
                    "name": blueprint_model::naming::display_name(&d.id),
                    "tooltip": palette_tooltip(&d.id, tris),
                    "triangles": tris,
                    "cost": brief_count(tris),
                }),
            ));
        }
    }
    let value = json!({ "rule": words.format(RULE, &[("mark", &crate::marks::ARMED_MARK.to_string())]), "items": items });
    built.value = Some(value.clone());
    value
}

/// **A row's portrait**, by id: the booth's picture of the piece, put on the slot the frame it appears and again when the portraits moved (`ThumbGeneration`).
/// **By id, not by index**: the library grows on Accept and shrinks on remove, and an index into a portrait list sized at startup showed a blank tile in the first
/// case and the neighbour's picture in the second.
fn give_the_portraits(
    mut commands: Commands,
    thumbs: Option<Res<crate::thumbs::Thumbnails>>,
    generation: Option<Res<crate::thumbs::ThumbGeneration>>,
    slots: Query<(Entity, &map_marks::MapPaletteThumb)>,
    fresh: Query<Entity, Added<map_marks::MapPaletteThumb>>,
) {
    let moved = generation.is_some_and(|g| g.is_changed());
    if !moved && fresh.is_empty() {
        return;
    }
    let Some(thumbs) = thumbs else { return };
    for (slot, thumb) in &slots {
        if let Some(image) = thumbs.image(&thumb.0) {
            commands.entity(slot).insert(ImageNode::new(image));
        }
    }
}

/// **A field's readout is the text inside it**: the box a view draws holds its words as its one child, and this puts on that child the marker the field's own
/// system finds it by (`SizeReadout`, `FamilyReadout`, `CrowdReadout`, `DataReadout`, `TerrainReadout`). Once, the frame the box has its child.
#[derive(Component)]
struct ReadoutTagged;

#[allow(clippy::type_complexity)]
fn tag_the_readouts(
    mut commands: Commands,
    fields: Query<
        (Entity, &Children, Option<&SizeField>, Has<FamilyField>, Has<CrowdField>, Has<DataField>, Has<TerrainField>),
        (Without<ReadoutTagged>, Or<(With<SizeField>, With<FamilyField>, With<CrowdField>, With<DataField>, With<TerrainField>)>),
    >,
    texts: Query<(), With<Text>>,
) {
    for (field, kids, size, family, crowd, data, terrain) in &fields {
        let Some(readout) = kids.iter().find(|k| texts.contains(*k)) else { continue };
        let mut readout = commands.entity(readout);
        if let Some(size) = size {
            readout.insert(SizeReadout(size.0));
        } else if family {
            readout.insert(FamilyReadout);
        } else if crowd {
            readout.insert(CrowdReadout);
        } else if data {
            readout.insert(DataReadout);
        } else if terrain {
            readout.insert(TerrainReadout);
        }
        commands.entity(field).insert(ReadoutTagged);
    }
}


// ── the two editors that open over a row ─────────────────────────────────────────────────────────────────────────────────────────────

/// **The note a person is correcting in the Notes list** (UI-55, #241): which note, what its text was when the area opened and what is typed now. `None` while no area
/// is open; the view draws its text area only while there is one (`when: map_note_editing.open`).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub(crate) struct NoteBeingEdited(pub(super) Option<NoteBody>);

/// What the Notes list's text area holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NoteBody {
    pub(super) id: String,
    pub(super) was: String,
    pub(super) text: String,
}

/// **The data leaf a person is correcting in the DATA table** (UI-56, #242): which leaf, its value when the field opened and what is typed now.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub(crate) struct CellBeingEdited(pub(super) Option<CellValue>);

/// What the DATA table's text field holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CellValue {
    pub(super) file: String,
    pub(super) path: String,
    pub(super) was: String,
    pub(super) text: String,
}

/// **`map_note_editing`**: whether the note area is open, and what it is called and holds.
fn map_note_editing(editing: Res<NoteBeingEdited>, words: Res<Words>) -> Value {
    match &editing.0 {
        Some(body) => json!({ "open": true, "label": words.format(NOTE_EDITOR_LABEL, &[("id", &body.id)]), "text": body.text }),
        None => json!({ "open": false, "label": "", "text": "" }),
    }
}

/// **`map_cell_editing`**: whether the cell's field is open, and what it is called and holds.
fn map_cell_editing(editing: Res<CellBeingEdited>, words: Res<Words>) -> Value {
    match &editing.0 {
        Some(cell) => json!({ "open": true, "label": words.format(CELL_EDITOR_LABEL, &[("file", &cell.file), ("path", &cell.path)]), "text": cell.text }),
        None => json!({ "open": false, "label": "", "text": "" }),
    }
}

/// **The value a verb's `on_change` carries**, and whether it is the last change (`is_final`: the focus left the box, or a chord said so).
fn change_of(call: &ViewCall) -> Result<(String, bool), String> {
    let value = call.args.get("value").and_then(Value::as_str).ok_or("a text box's change carries its text")?.to_owned();
    let is_final = call.args.get("is_final").and_then(Value::as_bool).ok_or("a change says whether it is the last")?;
    Ok((value, is_final))
}

/// **The Notes panel's text area changed** (verb `map_note_body_changed`): every change is what the area holds now; **the final change** (Ctrl+Enter or Cmd+Enter, or
/// the field losing the keys) goes through `note_edit`, as the ground note box's Enter does, or `note_remove` when it was emptied. Text the same as when the area
/// opened writes nothing. The area goes either way; the list shows the saved note on its next read.
fn note_body_changed(
    call: In<ViewCall>,
    mut editing: ResMut<NoteBeingEdited>,
    project: Option<ResMut<Project>>,
    open: Option<ResMut<OpenMap>>,
    state: Option<ResMut<EditorState>>,
) -> Result<(), String> {
    let (value, is_final) = change_of(&call)?;
    let Some(body) = editing.0.as_mut() else { return Ok(()) };
    if !is_final {
        body.text = value;
        return Ok(());
    }
    let Some(body) = editing.0.take() else { return Ok(()) };
    let (Some(mut open), Some(mut state)) = (open, state) else { return Ok(()) };
    let mut project = project;
    if value == body.was {
        return Ok(());
    }
    if value.trim().is_empty() {
        remove_note(project.as_deref_mut(), &mut open, &mut state, &body.id);
    } else {
        edit_note(project.as_deref_mut(), &mut open, &mut state, &body.id, &value);
    }
    Ok(())
}

/// **The DATA cell's field changed** (verb `map_cell_changed`): the final change (Enter, or the field losing the keys) writes the value through `data_set`, the same
/// operation, parse and refusals the DATA field's Enter uses (`write_data_leaf`). Text left as it was writes nothing. The field goes either way.
fn cell_changed(call: In<ViewCall>, mut editing: ResMut<CellBeingEdited>, project: Option<Res<Project>>, state: Option<ResMut<EditorState>>) -> Result<(), String> {
    let (value, is_final) = change_of(&call)?;
    let Some(cell) = editing.0.as_mut() else { return Ok(()) };
    if !is_final {
        cell.text = value;
        return Ok(());
    }
    let Some(cell) = editing.0.take() else { return Ok(()) };
    let Some(mut state) = state else { return Ok(()) };
    if value.trim() == cell.was {
        return Ok(());
    }
    write_data_leaf(project.as_deref(), &mut state, &cell.file, &cell.path, value.trim());
    Ok(())
}

/// How far above its viewport a scroll rail and an edge fade stand among the viewport's siblings: one step.
const SCROLL_OVERLAY_Z: i32 = 1;

/// **A rail and an edge fade gooey spawned are drawn above the viewport they belong to.** gooey spawns them as children of the viewport's parent, after the viewport,
/// so they are painted over it. A parent a view draws keeps the children the view does not own *before* the ones it does (`put_in_order`), which would put them under
/// the viewport and hide them; their `ZIndex` keeps them on top wherever the order puts them.
fn lift_the_scroll_overlays(mut commands: Commands, rails: Query<Entity, Added<bevy_gooey::ScrollRailOf>>, fades: Query<Entity, Added<bevy_gooey::ScrollFade>>) {
    for overlay in rails.iter().chain(fades.iter()) {
        commands.entity(overlay).insert(ZIndex(SCROLL_OVERLAY_Z));
    }
}

/// **Register the Map's views**: their marks, sources, verbs and systems, and the words the Rust side draws.
pub(super) fn register(app: &mut App) {
    crate::view_host::ensure(app);
    app.require_words(REQUIRED);
    map_marks::register(app);
    app.init_resource::<DataListed>().init_resource::<NoteBeingEdited>().init_resource::<CellBeingEdited>()
        .add_view_source("map_features", map_features)
        .add_view_source("map_chips", map_chips)
        .add_view_source("map_scripts", map_scripts)
        .add_view_source("map_data", map_data)
        .add_view_source("map_plan", map_plan)
        .add_view_source("map_notes", map_notes)
        .add_view_source("map_cost_state", map_cost)
        .add_view_source("map_note_editing", map_note_editing)
        .add_view_source("map_cell_editing", map_cell_editing)
        .add_view_verb("map_note_body_changed", note_body_changed)
        .add_view_verb("map_cell_changed", cell_changed)
        .add_view_source("map_palette_state", map_palette_state)
        .add_view_verb("map_anchor_chip", anchor_chip_pressed)
        .add_systems(Update, mount_the_views.after(crate::view_host::sync_views).before(ViewSet::Bind))
        .add_systems(Update, lift_the_scroll_overlays)
        .add_systems(Update, (read_the_data_listing.before(ViewSet::Bind).run_if(crate::workspace::Workspace::map_is_open), (fill_the_data_table, give_the_review_pictures, give_the_portraits, select_the_revealed_note, tag_the_readouts).after(ViewSet::Bind)));
}
