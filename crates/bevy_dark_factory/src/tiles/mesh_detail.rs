//! **The mesh in hand, as the view `tiles_mesh_detail` reads it** (HC-21, #788; `docs/design/hot-chrome.md` C4, C5).
//!
//! The Meshes tab's detail pane was one function that spawned about eighty nodes. It is a view now (`src/views/tiles_mesh_detail.yaml`), its words are
//! `src/words/tiles.yaml`, and what is left here is the decision of what the pane says: [`describe_mesh_detail`] reads the piece in focus, its proposal, the
//! tag filter and the grid's cursor, and writes the state the source `tiles_mesh_detail_state` hands the view. It runs when one of those changes and before the
//! views are bound, so the pane says the new piece in the frame it was picked.
//!
//! **What the view does not own.** The three typed fields' readouts and the cell grid's glyphs, selection and the line under it keep being repainted in place by
//! [`super::refresh_cells`], which runs every frame: a caret must not wait for a rebuild. The state carries their words as they stand when it is written, so a node
//! the view spawns is right at once and the repaint only moves what moved since.
//!
//! **The glyph buttons' names** are sentences about the cell each stands for ("Cell 1, 2 of layer 0"), and a view's props hold no literal text, so
//! [`name_the_glyph_buttons`] puts them on, with the marks the cell's text carries for the repaint, once the view has bound the cell's coordinates.

use super::*;
use bevy::ecs::schedule::common_conditions::{any_match_filter, resource_exists_and_changed};
use crate::view_host::ViewHostAppExt as _;
use bevy_gooey::ViewApp as _;
use serde::Serialize;
use serde_json::{Value, json};

/// The view of the mesh in hand, mounted in the detail pane on the Meshes tab.
pub(super) const MESH_DETAIL_VIEW: &str = "tiles_mesh_detail";

// The words this file says through `Words::format`: every one is a key of `src/words/tiles.yaml`, named with its arguments so a file that lacks one, or has other
// placeholders, refuses the load.
const ID: Word = Word("tiles.mesh_id(id,used)");
const ID_TYPING: Word = Word("tiles.mesh_id_typing(raw)");
const PROPOSED_HEADER: Word = Word("tiles.proposed_header(date,attempts,confidence)");
const PROPOSED_ATTEMPTS: Word = Word("tiles.proposed_attempts(n)");
const PROPOSED_TURN: Word = Word("tiles.proposed_turn(axis,key,why)");
const PROPOSED_TOKEN: Word = Word("tiles.proposed_token(token,axis,why)");
const SIZE_NOTE: Word = Word("tiles.size_note(depth,tall,cx,cz,scaled,turned)");
const SIZE_TALL: Word = Word("tiles.size_tall(height)");
const SIZE_SCALED: Word = Word("tiles.size_scaled(scale)");
const SIZE_TURNED: Word = Word("tiles.size_turned(x,y,z)");
const SIZE_NONE: Word = Word("tiles.size_none");
const HEIGHT_NOTE: Word = Word("tiles.height_note");
const STANDARDS_UNREAD: Word = Word("tiles.standards_unread(why)");
const STANDARDS_BREACH: Word = Word("tiles.standards_breach(rule,dim,found,why)");
const STANDARDS_FOUND: Word = Word("tiles.standards_found(value)");
const STANDARDS_WIDTH: Word = Word("tiles.standards_width");
const STANDARDS_DEPTH: Word = Word("tiles.standards_depth");
const STANDARDS_HEIGHT: Word = Word("tiles.standards_height");
const STANDARDS_UNMEASURED: Word = Word("tiles.standards_unmeasured");
const STANDARDS_BELOW: Word = Word("tiles.standards_below(value)");
const STANDARDS_ABOVE: Word = Word("tiles.standards_above(value)");
const STANDARDS_MULTIPLE: Word = Word("tiles.standards_multiple(value)");
const DEAD_END: Word = Word("tiles.dead_end(dir,face,near)");
const DEAD_NEAR: Word = Word("tiles.dead_near(piece,degrees,off)");
const FRONT_FACE: Word = Word("tiles.front_face(face)");
const FRONT_NONE: Word = Word("tiles.front_none");
const MESH_ABSENT: Word = Word("tiles.mesh_absent");
const LABELS_NONE: Word = Word("tiles.labels_none");
const LABELS_CONFIDENCE: Word = Word("tiles.labels_confidence(confidence)");
const LABELS_CHECKED: Word = Word("tiles.labels_checked(at)");
const LABELS_BY_HAND: Word = Word("tiles.labels_by_hand");
const LABELS_AGENT_SET: Word = Word("tiles.labels_agent_set(axes)");
const LABELS_HAND_SET: Word = Word("tiles.labels_hand_set(axes)");
const LABELS_JOIN: Word = Word("tiles.labels_join");
const TAG_NOTHING: Word = Word("tiles.tag_nothing(needle)");
const TAG_ONE: Word = Word("tiles.tag_one(total)");
const TAG_MANY: Word = Word("tiles.tag_many(n,total)");
const AXIS_KIND: Word = Word("tiles.axis_kind");
const AXIS_EFFECTS: Word = Word("tiles.axis_effects");
const AXIS_LOOK: Word = Word("tiles.axis_look");
const AXIS_SURFACES: Word = Word("tiles.axis_surfaces");
const PLACEMENT_NONE: Word = Word("tiles.placement_none");
const SEVERITY_BLOCKING: Word = Word("tiles.severity_blocking");
const SEVERITY_WARN: Word = Word("tiles.severity_warn");
const SEVERITY_NOTE: Word = Word("tiles.severity_note");
const SUBGRID_CELLS: Word = Word("tiles.subgrid_cells(dx,dy,dz,mm)");
const SUBGRID_MARKED: Word = Word("tiles.subgrid_marked(marked,volume,bands,snap)");
const LAYER_ONLY: Word = Word("tiles.layer_only");
const LAYER_BOTTOM: Word = Word("tiles.layer_bottom");
const LAYER_TOP: Word = Word("tiles.layer_top");
const LAYER_MIDDLE: Word = Word("tiles.layer_middle");
const LAYER_Y: Word = Word("tiles.layer_y(y)");
const CELL_NAME: Word = Word("tiles.cell_name(x,z,y)");
const FILL_LAYER: Word = Word("tiles.fill_layer");
const FILL_COLUMN: Word = Word("tiles.fill_column(x)");
const FILL_ROW: Word = Word("tiles.fill_row(z)");
const CELL_NONE: Word = Word("tiles.cell_none");
const CELL_TYPING: Word = Word("tiles.cell_typing(x,y,z,raw)");
const CELL_IS: Word = Word("tiles.cell_is(x,y,z,what)");
pub(super) const CELL_SOLID: Word = Word("tiles.cell_solid");
pub(super) const CELL_EDGE: Word = Word("tiles.cell_edge(edge)");
pub(super) const CELL_OPEN: Word = Word("tiles.cell_open");
pub(super) const CELL_JOIN: Word = Word("tiles.cell_join");
const VERB_SOLID: Word = Word("tiles.verb_solid");
const VERB_EDGE: Word = Word("tiles.verb_edge");
const VERB_CLEAR: Word = Word("tiles.verb_clear");
const TURN_X: Word = Word("tiles.turn_x");
const TURN_Y: Word = Word("tiles.turn_y");
const TURN_Z: Word = Word("tiles.turn_z");
const TRIS: Word = Word("tiles.tris(count)");
pub(super) const NOTE_FIELD_EMPTY: Word = Word("tiles.note_field_empty");

/// Every word above, for the plugin's `require_words`: the view names the words it draws itself, and these are the ones Rust says.
const MESH_WORDS: &[Word] = &[
    ID,
    ID_TYPING,
    PROPOSED_HEADER,
    PROPOSED_ATTEMPTS,
    PROPOSED_TURN,
    PROPOSED_TOKEN,
    SIZE_NOTE,
    SIZE_TALL,
    SIZE_SCALED,
    SIZE_TURNED,
    SIZE_NONE,
    HEIGHT_NOTE,
    STANDARDS_UNREAD,
    STANDARDS_BREACH,
    STANDARDS_FOUND,
    STANDARDS_WIDTH,
    STANDARDS_DEPTH,
    STANDARDS_HEIGHT,
    STANDARDS_UNMEASURED,
    STANDARDS_BELOW,
    STANDARDS_ABOVE,
    STANDARDS_MULTIPLE,
    DEAD_END,
    DEAD_NEAR,
    FRONT_FACE,
    FRONT_NONE,
    MESH_ABSENT,
    LABELS_NONE,
    LABELS_CONFIDENCE,
    LABELS_CHECKED,
    LABELS_BY_HAND,
    LABELS_AGENT_SET,
    LABELS_HAND_SET,
    LABELS_JOIN,
    TAG_NOTHING,
    TAG_ONE,
    TAG_MANY,
    AXIS_KIND,
    AXIS_EFFECTS,
    AXIS_LOOK,
    AXIS_SURFACES,
    PLACEMENT_NONE,
    SEVERITY_BLOCKING,
    SEVERITY_WARN,
    SEVERITY_NOTE,
    SUBGRID_CELLS,
    SUBGRID_MARKED,
    LAYER_ONLY,
    LAYER_BOTTOM,
    LAYER_TOP,
    LAYER_MIDDLE,
    LAYER_Y,
    CELL_NAME,
    FILL_LAYER,
    FILL_COLUMN,
    FILL_ROW,
    CELL_NONE,
    CELL_TYPING,
    CELL_IS,
    CELL_SOLID,
    CELL_EDGE,
    CELL_OPEN,
    CELL_JOIN,
    VERB_SOLID,
    VERB_EDGE,
    VERB_CLEAR,
    TURN_X,
    TURN_Y,
    TURN_Z,
    TRIS,
    NOTE_FIELD_EMPTY,
];

/// The names of the six axes of a label's provenance, as the schema writes them: data, not words.
const AXES: [(blueprint_model::descriptor::Axis, &str); 6] = [
    (blueprint_model::descriptor::Axis::Kind, "kind"),
    (blueprint_model::descriptor::Axis::Effects, "effects"),
    (blueprint_model::descriptor::Axis::Look, "look"),
    (blueprint_model::descriptor::Axis::Surfaces, "surfaces"),
    (blueprint_model::descriptor::Axis::Mount, "mount"),
    (blueprint_model::descriptor::Axis::Note, "note"),
];

/// **The leading of the importer's findings** is the view's (`line_height: 1.35`); the severity's rail and word are chosen by these flags.
#[derive(Serialize, Default)]
struct Finding {
    key: String,
    blocking: bool,
    warn: bool,
    note: bool,
    word: String,
    message: String,
    has_fix: bool,
    fix: String,
}

/// **One ink a line is drawn in**, the flag the view picks its node by: the text and one of the five inks the pane uses.
#[derive(Serialize, Default)]
struct Tone {
    text: String,
    plain: bool,
    label: bool,
    suggest: bool,
    unchecked: bool,
    accent: bool,
}

/// Which ink a [`Tone`] is.
#[derive(Clone, Copy)]
enum Ink {
    Plain,
    Label,
    Suggest,
    Unchecked,
    Accent,
}

impl Tone {
    fn new(text: impl Into<String>, ink: Ink) -> Tone {
        Tone {
            text: text.into(),
            plain: matches!(ink, Ink::Plain),
            label: matches!(ink, Ink::Label),
            suggest: matches!(ink, Ink::Suggest),
            unchecked: matches!(ink, Ink::Unchecked),
            accent: matches!(ink, Ink::Accent),
        }
    }
}

/// One line of a list: its identity and its words.
#[derive(Serialize, Default)]
struct Line {
    key: usize,
    text: String,
}

/// **One item of the tag block's list**: the filter box, the count line, an axis's heading or an axis's row of chips; a flag says which, and the rest is what that
/// one draws.
#[derive(Serialize, Default)]
struct TagRow {
    key: String,
    filter: bool,
    count: bool,
    heading: bool,
    chips_row: bool,
    label: String,
    chips: Vec<TagItem>,
}

/// **One item of an axis's row**: the dash an emptied axis says, a chip in one of its four states, or the `+` that adds a token.
#[derive(Serialize, Default)]
struct TagItem {
    key: String,
    dash: bool,
    plus: bool,
    held_unchecked: bool,
    held: bool,
    ghost: bool,
    rest: bool,
    name: String,
    chip: Value,
}

/// **One layer of the lattice**, drawn as a column of lines.
#[derive(Serialize, Default)]
struct Layer {
    key: String,
    lines: Vec<GridLine>,
}

/// **One line of a layer's column**: its label, its row of headers, or one row of cells.
#[derive(Serialize, Default)]
struct GridLine {
    key: String,
    label_line: bool,
    head_line: bool,
    cells_line: bool,
    label: String,
    buttons: Vec<GridButton>,
}

/// **One button of a line**: a header (it carries what it fills) or a cell (it carries where it is).
#[derive(Serialize, Default)]
struct GridButton {
    key: String,
    header: bool,
    cell: bool,
    glyph: String,
    fill: Value,
    at: Value,
    layer: Value,
}

/// **One item of the chips row under the grid**: a cell verb, a turn, the rescan or the triangle count.
#[derive(Serialize, Default)]
struct Action {
    key: String,
    verb_plain: bool,
    verb_danger: bool,
    turn_first: bool,
    turn: bool,
    rescan: bool,
    tris: bool,
    label: String,
    verb: Value,
    axis: Value,
}

/// **What the view reads**: every path it names is here in every state, so a state a piece is not in draws nothing and no path resolves to a stub.
#[derive(Serialize, Default)]
struct MeshDetailJson {
    empty: bool,
    some: bool,
    id: Tone,
    proposal: bool,
    proposal_text: String,
    turn: bool,
    turn_text: String,
    has_wants: bool,
    wants: Vec<Line>,
    size_note: String,
    has_standards: bool,
    standards: Vec<Line>,
    has_dead: bool,
    dead: Vec<Line>,
    mount: Tone,
    front: Tone,
    mesh: Tone,
    labels: Tone,
    has_height: bool,
    height_note: String,
    tag_rows: Vec<TagRow>,
    has_placement: bool,
    has_rooms: bool,
    rooms: Tone,
    has_group: bool,
    group: Tone,
    has_findings: bool,
    findings: Vec<Finding>,
    subgrid_why: bool,
    subgrid_why_text: String,
    grid: bool,
    div_text: String,
    marked_text: String,
    layers: Vec<Layer>,
    cell_line: String,
    actions: Vec<Action>,
}

/// **The mesh detail's state, as the source hands it** (`tiles_mesh_detail_state`): written by [`describe_mesh_detail`], read every frame by the bind, which patches
/// what changed in the nodes of the view.
#[derive(Resource)]
pub(crate) struct MeshDetail(Value);

impl Default for MeshDetail {
    fn default() -> Self {
        MeshDetail(serde_json::to_value(MeshDetailJson::default()).unwrap_or(Value::Null))
    }
}

/// The source of the view: the state as it stands.
fn tiles_mesh_detail_state(detail: Res<MeshDetail>) -> Value {
    detail.0.clone()
}

/// **What a layer is called.** Bottom, top, and the numbers in between — a three-layer lattice reads as words, and a nine-layer one has to read as numbers.
fn layer_label(words: &Words, y: u32, dy: u32) -> String {
    match (y, dy) {
        (_, 1) => words.text(LAYER_ONLY).to_owned(),
        (0, _) => words.text(LAYER_BOTTOM).to_owned(),
        (y, dy) if y + 1 == dy => words.text(LAYER_TOP).to_owned(),
        (1, 3) => words.text(LAYER_MIDDLE).to_owned(),
        (y, _) => words.format(LAYER_Y, &[("y", y.to_string().as_str())]),
    }
}

/// **What the line under the grid says**: what the selected cell holds, the token being typed into it, or that none is picked. Read by [`describe_mesh_detail`] for the
/// state and by [`super::refresh_cells`] for the repaint, so the two cannot disagree.
pub(super) fn cell_line(words: &Words, cell_edit: &CellEdit, grid: &blueprint_model::descriptor::Subgrid) -> String {
    let Some(at) = cell_edit.at else {
        return words.text(CELL_NONE).to_owned();
    };
    let (x, y, z) = (at.0.to_string(), at.1.to_string(), at.2.to_string());
    match &cell_edit.active {
        Some(raw) => words.format(CELL_TYPING, &[("x", &x), ("y", &y), ("z", &z), ("raw", raw.as_str())]),
        None => {
            let what = grid.at(at).map_or_else(|| words.text(CELL_OPEN).to_owned(), |cell| describe_cell(words, cell));
            words.format(CELL_IS, &[("x", &x), ("y", &y), ("z", &z), ("what", &what)])
        }
    }
}

/// **What the Meshes pane says about `piece` and the project's standards** (#138 slice 4): one line per breach, `rule: dim found m, why bound m`, in file order; then
/// one line per pair of sub-kit modules that do not nest where a rule covering the piece is one of the two (#168 slice 3), in `blueprint_state`'s words; or one line
/// naming the file when it does not parse. Empty when the piece breaks no rule, is in no such pair, or there is no `standards.yaml`.
fn standards_lines(words: &Words, piece: &Descriptor, project_dir: &std::path::Path) -> Vec<String> {
    use blueprint_model::standards::{Dim, Why};
    let standards = match crate::ops_brp::load_standards(project_dir) {
        Ok(s) => s,
        Err(e) => return vec![words.format(STANDARDS_UNREAD, &[("why", e.to_string().as_str())])],
    };
    let metres = |v: f32| format!("{v:.2}");
    let mut lines: Vec<String> = crate::ops_brp::piece_breaches(piece, &standards)
        .iter()
        .map(|b| {
            let dim = words.text(match b.dim {
                Dim::Width => STANDARDS_WIDTH,
                Dim::Depth => STANDARDS_DEPTH,
                Dim::Height => STANDARDS_HEIGHT,
            });
            let found = b.found.map(|v| words.format(STANDARDS_FOUND, &[("value", metres(v).as_str())])).unwrap_or_default();
            let why = match b.why {
                Why::Unmeasured => words.text(STANDARDS_UNMEASURED).to_owned(),
                Why::BelowMin(v) => words.format(STANDARDS_BELOW, &[("value", metres(v).as_str())]),
                Why::AboveMax(v) => words.format(STANDARDS_ABOVE, &[("value", metres(v).as_str())]),
                Why::NotMultipleOf(v) => words.format(STANDARDS_MULTIPLE, &[("value", metres(v).as_str())]),
            };
            words.format(STANDARDS_BREACH, &[("rule", b.rule.as_str()), ("dim", dim), ("found", &found), ("why", &why)])
        })
        .collect();
    lines.extend(crate::ops_brp::piece_unnested(piece, &standards).iter().map(crate::ops_brp::unnested_message));
    lines
}

fn numbered(lines: Vec<String>) -> Vec<Line> {
    lines.into_iter().enumerate().map(|(key, text)| Line { key, text }).collect()
}

impl Axis {
    /// The word an axis's heading says.
    fn word(self) -> Word {
        match self {
            Axis::Kind => AXIS_KIND,
            Axis::Effects => AXIS_EFFECTS,
            Axis::Look => AXIS_LOOK,
            Axis::Surfaces => AXIS_SURFACES,
        }
    }

    /// The name the data marks of a chip give the axis (`TagChip`'s own).
    fn key(self) -> &'static str {
        match self {
            Axis::Kind => "Kind",
            Axis::Effects => "Effects",
            Axis::Look => "Look",
            Axis::Surfaces => "Surfaces",
        }
    }
}

/// **The tag block**: the box, the line that says what `Enter` will do, then each axis as a heading over a row of chips, with the chips' four states decided here.
fn tag_rows(
    words: &Words,
    filters: &crate::filter::Filters,
    project: &Project,
    d: &Descriptor,
    proposal: Option<&crate::labels::Entry>,
) -> Vec<TagRow> {
    // **What survives the filter, worked out before anything is drawn.** The count line has to stand *under the box* and above the axes — a count printed after the
    // block it describes is a footnote, and the thing it answers ("is `Enter` going to take one, or am I still narrowing?") is wanted before the eye moves.
    //
    // Vocabulary order is untouched by all of this. Narrowing removes; it never promotes, sorts or re-ranks — Sears & Shneiderman 1994 (`10.1145/174630.174632`)
    // measured users slower on menus whose items moved, and preferring the ones that did not.
    let needle = filters.text(crate::filter::Pane::Tags).to_owned();
    type Surviving = Vec<(Axis, usize, Vec<(usize, String)>)>;
    let surviving: Surviving = [Axis::Kind, Axis::Effects, Axis::Look, Axis::Surfaces]
        .into_iter()
        .filter_map(|axis| {
            let vocab = axis.tokens(&project.vocab);
            if vocab.tokens.is_empty() {
                return None;
            }
            let kept: Vec<(usize, String)> = vocab.names().enumerate().filter(|(_, n)| filters.keeps(crate::filter::Pane::Tags, n)).map(|(i, n)| (i, n.to_owned())).collect();
            Some((axis, vocab.tokens.len(), kept))
        })
        .collect();
    let total: usize = surviving.iter().map(|(_, all, _)| all).sum();
    let shown: usize = surviving.iter().map(|(_, _, kept)| kept.len()).sum();
    let mut rows = vec![TagRow { key: "filter".to_owned(), filter: true, ..TagRow::default() }];
    // **What `Enter` will do, said before it is pressed** — and nothing at all while the box is empty, where `55 of 55` would be a line that never changes and never helps.
    if !needle.is_empty() {
        let label = match shown {
            0 => words.format(TAG_NOTHING, &[("needle", needle.as_str())]),
            1 => words.format(TAG_ONE, &[("total", total.to_string().as_str())]),
            n => words.format(TAG_MANY, &[("n", n.to_string().as_str()), ("total", total.to_string().as_str())]),
        };
        rows.push(TagRow { key: "count".to_owned(), count: true, label, ..TagRow::default() });
    }
    // The three states of a chip that is not the rest one are read once per axis: a property of the axis, not asked 21 times for `KIND`.
    for (axis, _, kept) in &surviving {
        let axis = *axis;
        let held: &[String] = match axis {
            Axis::Kind => &d.kind,
            Axis::Effects => &d.effects,
            Axis::Look => &d.look,
            Axis::Surfaces => &d.offers.surfaces,
        };
        // **What applying would actually write** — the chips' third state. For every axis but `effects` that is the model's answer verbatim. `effects` has a derived
        // half the model is deliberately never asked for (`implies` on a `kind` token in `vocab.yaml`), so ghosting the raw answer meant a bed's proposal read
        // `effects: []` while applying it wrote `stamina-recharge`.
        let proposed: Vec<String> = proposal
            .map(|e| match axis {
                Axis::Kind => e.suggestion.kind.clone(),
                Axis::Effects => crate::labels::settled_effects(&e.suggestion.kind, &e.suggestion.effects, &project.vocab),
                Axis::Look => e.suggestion.look.clone(),
                Axis::Surfaces => e.suggestion.offers_surfaces.clone(),
            })
            .unwrap_or_default();
        // **Has a PERSON checked this axis?** Anything else is unchecked: `None` — no provenance record at all — is a third answer, and only `Human` clears the doubt.
        let unchecked = d.labels.as_ref().and_then(|l| l.by.get(axis.origin())) != Some(blueprint_model::descriptor::By::Human);
        rows.push(TagRow { key: format!("{}:head", axis.key()), heading: true, label: words.text(axis.word()).to_owned(), ..TagRow::default() });
        // **An axis the filter emptied keeps its heading, says `-`, and still offers `+`**: dropping the whole axis would move the three below it every time a letter
        // is typed, which is the moving-menu cost the filter exists to avoid.
        let mut chips = Vec::new();
        if kept.is_empty() {
            chips.push(TagItem { key: "dash".to_owned(), dash: true, ..TagItem::default() });
        }
        for (ix, name) in kept {
            let on = held.iter().any(|h| h == name);
            // Proposed-but-not-held is ghost-lit with a hairline border, visibly a question and not a selection; a token both held and proposed is simply held.
            let ghost = !on && proposed.iter().any(|t| t == name);
            chips.push(TagItem {
                key: format!("{ix}"),
                held_unchecked: on && unchecked,
                held: on && !unchecked,
                ghost,
                rest: !on && !ghost,
                name: name.clone(),
                chip: json!({"axis": axis.key(), "token": ix}),
                ..TagItem::default()
            });
        }
        // **The `+` chip — the mouse half of the vocabulary prompt**: it opens the same prompt `Shift+T` does, with the axis preset to this row's.
        chips.push(TagItem { key: "plus".to_owned(), plus: true, chip: json!({"axis": axis.key()}), ..TagItem::default() });
        rows.push(TagRow { key: format!("{}:chips", axis.key()), chips_row: true, chips, ..TagRow::default() });
    }
    rows
}

/// **Who wrote the labels, and when.** `None` means no record at all — a manifest-generated descriptor — which is a different fact from "by hand".
fn labels_tone(words: &Words, d: &Descriptor) -> Tone {
    let Some(l) = &d.labels else {
        return Tone::new(words.text(LABELS_NONE), Ink::Label);
    };
    // **How sure the model said it was**, read first on the row, so the word a person scans for is the part a long model name cannot push past the panel's edge. A
    // hand-written record carries no confidence, so it has none to show.
    let sure = l.confidence.map(|c| words.format(LABELS_CONFIDENCE, &[("confidence", c.to_string().as_str())]));
    // **Who wrote each axis, by name.** A model's name and date belong only to the axes it still owns. An agent's or a person's write is named by its axis and carries
    // no date: the record's `at` is the latest write of any source, and it cannot say which source that was.
    let named = |by: blueprint_model::descriptor::By| AXES.iter().filter(|(axis, _)| l.by.get(*axis) == Some(by)).map(|(_, name)| *name).collect::<Vec<_>>().join(", ");
    // The row's parts, in reading order, joined with the one separator the row uses.
    let joined = |parts: &[Option<String>]| parts.iter().flatten().map(String::as_str).collect::<Vec<_>>().join(words.text(LABELS_JOIN));
    if !l.by.any_unconfirmed() {
        // **Every axis is confirmed**: the row says when a person checked it.
        return match &l.model {
            Some(m) => {
                let short = crate::labels::model_short(m).to_owned();
                Tone::new(joined(&[sure, Some(short), Some(words.format(LABELS_CHECKED, &[("at", l.at.as_str())]))]), Ink::Plain)
            }
            None => Tone::new(joined(&[Some(words.text(LABELS_BY_HAND).to_owned()), Some(l.at.clone())]), Ink::Plain),
        };
    }
    // **Some axis is unconfirmed**: the unchecked colour. The model's name and date appear only while the model still owns an axis, then the agent's and the person's
    // axes follow, each named with its own verb.
    let model_axes = named(blueprint_model::descriptor::By::Model);
    let agent_axes = named(blueprint_model::descriptor::By::Agent);
    let human_axes = named(blueprint_model::descriptor::By::Human);
    let mut parts: Vec<Option<String>> = Vec::new();
    if let (Some(m), false) = (&l.model, model_axes.is_empty()) {
        parts.push(sure);
        parts.push(Some(crate::labels::model_short(m).to_owned()));
        parts.push(Some(l.model_date().unwrap_or(&l.at).to_owned()));
    }
    if !agent_axes.is_empty() {
        parts.push(Some(words.format(LABELS_AGENT_SET, &[("axes", agent_axes.as_str())])));
    }
    if !human_axes.is_empty() {
        parts.push(Some(words.format(LABELS_HAND_SET, &[("axes", human_axes.as_str())])));
    }
    Tone::new(joined(&parts), Ink::Unchecked)
}

/// **The rooms and the group**, each one value: a pending proposal is simply what the row says, in the suggestion ink, until `apply_what_arrives` settles it.
fn placement_tone(words: &Words, now: String, proposed: Option<String>) -> Tone {
    match (proposed, now.is_empty()) {
        (Some(p), _) => Tone::new(p, Ink::Suggest),
        (None, false) => Tone::new(now, Ink::Plain),
        (None, true) => Tone::new(words.text(PLACEMENT_NONE), Ink::Label),
    }
}

/// **What the importer noticed**, one block per finding.
fn findings_of(words: &Words, cand: Option<&Candidate>) -> Vec<Finding> {
    cand.iter()
        .flat_map(|c| c.findings.iter())
        .enumerate()
        .map(|(key, f)| Finding {
            key: format!("{key}"),
            blocking: matches!(f.severity, Severity::Blocking),
            warn: matches!(f.severity, Severity::Warn),
            note: matches!(f.severity, Severity::Note),
            word: words
                .text(match f.severity {
                    Severity::Blocking => SEVERITY_BLOCKING,
                    Severity::Warn => SEVERITY_WARN,
                    Severity::Note => SEVERITY_NOTE,
                })
                .to_owned(),
            message: f.message.clone(),
            has_fix: f.fix.is_some(),
            fix: f.fix.clone().unwrap_or_default(),
        })
        .collect()
}

/// **The lattice's layers**, every layer at once, side by side, bottom on the left: a picker showed one slice and hid the other two, and a lattice is a 3D shape,
/// which is the one thing a single slice cannot show. Each is its label, the row of column headers with the layer header in the corner (the spreadsheet arrangement),
/// and a row of cells for each z.
fn layers_of(words: &Words, grid: &blueprint_model::descriptor::Subgrid, (dx, dy, dz): (u32, u32, u32)) -> Vec<Layer> {
    let header = |key: String, layer: u32, span: Value, glyph: String| GridButton { key, header: true, glyph, fill: json!({"layer": layer, "span": span}), ..GridButton::default() };
    (0..dy)
        .map(|y| {
            let mut lines = vec![GridLine { key: "label".to_owned(), label_line: true, label: layer_label(words, y, dy), ..GridLine::default() }];
            // The corner fills the layer, a column header the column and a row header the row; the marks are characters from the shipped face (#493,
            // `docs/design/icon-vocabulary.md`): `↓` and `→` say what pressing the header does, where a letter read as text.
            let mut head = vec![header("corner".to_owned(), y, json!("Layer"), '*'.to_string())];
            head.extend((0..dx).map(|x| header(format!("c{x}"), y, json!({"Column": x}), crate::marks::FILL_COLUMN.to_string())));
            lines.push(GridLine { key: "head".to_owned(), head_line: true, buttons: head, ..GridLine::default() });
            for z in 0..dz {
                let mut buttons = vec![header("row".to_owned(), y, json!({"Row": z}), crate::marks::FILL_ROW.to_string())];
                buttons.extend((0..dx).map(|x| GridButton {
                    key: format!("c{x}"),
                    cell: true,
                    glyph: cell_glyph(grid.at((x, y, z))).to_owned(),
                    at: json!([x, z]),
                    layer: json!(y),
                    ..GridButton::default()
                }));
                lines.push(GridLine { key: format!("z{z}"), cells_line: true, buttons, ..GridLine::default() });
            }
            Layer { key: format!("y{y}"), lines }
        })
        .collect()
}

/// **The verbs of the selected cell, the turns of the mesh and the rescan**, in one row, and the triangle count beside the mesh it counts.
fn actions_of(words: &Words, cand: Option<&Candidate>) -> Vec<Action> {
    // **A command, so a button.** The cell verbs, the tag chips and `rescan mesh` were one grey box in one panel until 2026-09-03, told apart only by an ink that also
    // meant three other things. Shape carries kind now — a toggle is a `chip`, a command is a `button` — and only `clear` is red, because red is destructive.
    let mut actions: Vec<Action> = [(CellVerb::Solid, VERB_SOLID, "Solid"), (CellVerb::Edge, VERB_EDGE, "Edge"), (CellVerb::Clear, VERB_CLEAR, "Clear")]
        .into_iter()
        .map(|(verb, word, name)| Action {
            key: name.to_owned(),
            verb_plain: verb != CellVerb::Clear,
            verb_danger: verb == CellVerb::Clear,
            label: words.text(word).to_owned(),
            verb: json!(name),
            ..Action::default()
        })
        .collect();
    // **Turning the mesh sits beside the lattice, because it reshapes it.** A quarter turn about X or Z swaps the piece's height with a floor axis, so the grid above
    // changes shape. A group gap before the first, none between them: the three turns are one block.
    actions.extend([(RotateAxis::X, TURN_X, "X"), (RotateAxis::Y, TURN_Y, "Y"), (RotateAxis::Z, TURN_Z, "Z")].into_iter().enumerate().map(|(i, (_, word, name))| Action {
        key: format!("turn{name}"),
        turn_first: i == 0,
        turn: i != 0,
        label: words.text(word).to_owned(),
        axis: json!(name),
        ..Action::default()
    }));
    // **Occupancy from the mesh, on its own button**: nobody hand-marks a lattice this size, but this is a command and never runs on import, because it overwrites
    // hand-authored cells.
    actions.push(Action { key: "rescan".to_owned(), rescan: true, ..Action::default() });
    // **The triangle count, beside the mesh it counts.** Candidates only, because a library entry carries no measurement.
    if let Some(c) = cand {
        actions.push(Action { key: "tris".to_owned(), tris: true, label: words.format(TRIS, &[("count", c.triangles.to_string().as_str())]), ..Action::default() });
    }
    actions
}

/// **Decide what the Meshes pane says about the piece in focus**, and write it where the source reads it.
///
/// It runs when the piece, its measurement, the proposals or the tag filter change — the conditions the pane was rebuilt on — and before the views are bound. The
/// selection and the carets are repainted in place by [`super::refresh_cells`]; rebuilding the state for them is the bounce.
#[allow(clippy::too_many_arguments)]
fn describe_mesh_detail(
    state: Res<ImportState>,
    cell_edit: Res<CellEdit>,
    suggestions: Option<Res<crate::labels::Suggestions>>,
    project: Res<Project>,
    mode: Res<Mode>,
    filters: Res<crate::filter::Filters>,
    words: Option<Res<Words>>,
    mut detail: ResMut<MeshDetail>,
) {
    // The Tiles tab draws the tile, from a source of its own; the state it leaves behind is the one the mesh was last drawn from.
    if *mode != Mode::Meshes {
        return;
    }
    let Some(words) = words else {
        return;
    };
    let mut json = MeshDetailJson::default();
    // **The pane follows the focus, not the candidate list.** `d` is the measurement — the size row is about exactly that, and the id and note it displays are the ones
    // an edit would be written back to. `placed` is the same piece as it will stand, which is the only honest source for the lattice's shape: see [`ImportState::placed`].
    // They are `Some` together or `None` together — the layered library is derived from the measurements and `Policy::apply` patches entries without renaming them.
    // **The empty case reads.** The populated pane is headed by the id itself, so the section heading is the empty arm's alone.
    let (Some(d), Some(placed)) = (state.editing(&project.measured), state.placed(&project)) else {
        json.empty = true;
        write(&mut detail, &json);
        return;
    };
    json.some = true;
    // The candidate behind the focus, when the focus IS a candidate. The findings and the triangle count are import measurement — a library entry has no such thing,
    // and showing an empty finding for one would be inventing a fact.
    let cand = match state.selected_library_id {
        Some(_) => None,
        None => state.current(),
    };
    // The VLM's pending proposal for this piece, if one exists AND still describes this mesh — a re-import under the same id must not wear another mesh's labels.
    let proposal = pending_proposal(&state, suggestions.as_deref(), d);

    // **The id, showing what is being typed when it is being typed** — with a caret, so an empty field reads as "waiting for you" rather than as the id having been
    // wiped. **One value per line, never two joined by a middle dot** (#519): the piece's id and the maps that place it, in one text node because the detail's controls
    // are placed by a packer with no give-up arm: a row added here is a row the badges can be packed through.
    json.id = match &state.renaming {
        Some(raw) => Tone::new(words.format(ID_TYPING, &[("raw", blueprint_model::naming::to_snake_case(&raw.raw).as_str())]), Ink::Accent),
        None => {
            let used = crate::crosslinks::used_by_line(&project, &d.id).unwrap_or_else(|why| why);
            Tone::new(words.format(ID, &[("id", d.id.as_str()), ("used", used.as_str())]), Ink::Plain)
        }
    };

    // **The proposal header** — machine-proposed, human-unconfirmed, and it says so with its provenance. It no longer names the model: which model is answering is a
    // property of the connection, not of each description, so it is stated once, in the status band, by `labels::Labeler`.
    if let Some(entry) = &proposal {
        let (s, p) = (&entry.suggestion, &entry.provenance);
        let attempts = if p.attempts > 1 { words.format(PROPOSED_ATTEMPTS, &[("n", p.attempts.to_string().as_str())]) } else { String::new() };
        json.proposal = true;
        json.proposal_text = words.format(
            PROPOSED_HEADER,
            &[("date", p.date.to_string().as_str()), ("attempts", attempts.as_str()), ("confidence", s.confidence.to_string().as_str())],
        );
        // A righting turn changes what U does: it turns the piece (the same re-measure the N/P keys run) and re-asks the model, because labels judged from a sideways
        // render describe the wrong orientation.
        if let Some(turn) = &s.needs_turn {
            let key = if turn.axis == "x" { "N" } else { "P" };
            json.turn = true;
            json.turn_text = words.format(PROPOSED_TURN, &[("axis", turn.axis.to_uppercase().as_str()), ("key", key), ("why", turn.why.as_str())]);
        }
        // Vocabulary the model wanted and could not have — a human's decision, elsewhere. Still in the suggestion ink: it is no less a proposal for pointing at a
        // different door.
        json.wants = numbered(
            s.token_proposals
                .iter()
                .map(|t| words.format(PROPOSED_TOKEN, &[("token", t.token.as_str()), ("axis", t.axis.to_string().as_str()), ("why", t.why.as_str())]))
                .collect(),
        );
        json.has_wants = !json.wants.is_empty();
    }

    // **How big it is, on one line** — the width is typed in the box, the sentence beside it says the depth, the height and the cells it fills. Wickens & Carswell 1995
    // (`10.1518/001872095779049408`), the proximity compatibility principle: "is this the right size, and does it fit a tile?" is ONE integration task answered from
    // `w`, `d`, `h` and `cells`. Kalyuga, Chandler & Sweller 2004 (`10.1518/hfes.46.3.567.50405`), the redundancy effect: `0.51` in the field and `0.51 w` in the note
    // beside it interfered, on every piece. Read off `d`, the measurement layer, which is the layer the field writes to.
    //
    // **The cells come off the same footprint the row shows**, so the two cannot disagree: a rotation is baked into the extent at import and the raw measurement is
    // pre-rotation, so a barrel on its side reported `1 x 1` while occupying `1 x 2`.
    json.size_note = match blueprint_model::descriptor::placed_footprint(d) {
        Some((w, dep)) => {
            let tall = blueprint_model::descriptor::placed_height(d).map(|h| words.format(SIZE_TALL, &[("height", format!("{h:.2}").as_str())])).unwrap_or_default();
            let (cells_x, _) = blueprint_model::grid::cells(w);
            let (cells_z, _) = blueprint_model::grid::cells(dep);
            // The two facts that are not the size and are not always there: what a resize baked, and which way a turn left the piece. Clauses of the size's own sentence
            // (#519), not rows of their own.
            let scaled = d.align.scale.map(|s| words.format(SIZE_SCALED, &[("scale", format!("{s:.3}").as_str())])).unwrap_or_default();
            let turned = d
                .align
                .rotate
                .map(|(x, y, z)| words.format(SIZE_TURNED, &[("x", x.to_string().as_str()), ("y", y.to_string().as_str()), ("z", z.to_string().as_str())]))
                .unwrap_or_default();
            words.format(
                SIZE_NOTE,
                &[
                    ("depth", format!("{dep:.2}").as_str()),
                    ("tall", tall.as_str()),
                    ("cx", cells_x.to_string().as_str()),
                    ("cz", cells_z.to_string().as_str()),
                    ("scaled", scaled.as_str()),
                    ("turned", turned.as_str()),
                ],
            )
        }
        None => words.text(SIZE_NONE).to_owned(),
    };

    // **The project standards this piece breaks** (#138 slice 4), one line per breach, off `placed`, the layered piece, because that is what a map places and what
    // `blueprint_state.standards` checks. Read from `standards.yaml` on each rebuild, and `watch` rebuilds the pane when that file changes; a file that does not parse
    // is named, never read as no rules. Nothing to report, no row.
    json.standards = numbered(standards_lines(&words, placed, &project.project_dir));
    json.has_standards = !json.standards.is_empty();

    // **The faces of this piece nothing in the kit meets** (#142 slice 2), one line per side, off the layered library and the project's divisions, the same call
    // `blueprint_state.dead_ends` makes. No dead face, no row.
    json.dead = numbered(
        blueprint_model::adjacency::dead_ends(&project.library, project.lattice.face_bands)
            .into_iter()
            .filter(|e| e.piece == placed.id)
            .map(|e| {
                let face: Vec<&str> = e.face.iter().map(|t| t.as_deref().unwrap_or("-")).collect();
                // The piece nearest to closing it (#145), so the author knows what to fix.
                let near = e.closest.as_ref().map_or(String::new(), |c| {
                    words.format(DEAD_NEAR, &[("piece", c.piece.as_str()), ("degrees", (u32::from(c.turn) * 90).to_string().as_str()), ("off", c.misses.len().to_string().as_str())])
                });
                words.format(DEAD_END, &[("dir", blueprint_model::adjacency::dir_name(e.dir)), ("face", face.join(" ").as_str()), ("near", near.as_str())])
            })
            .collect(),
    );
    json.has_dead = !json.dead.is_empty();

    // **How this piece sits, on one line.** One value, and it is a button: a pending proposal simply *is* what the chip says, in the suggestion ink, until
    // `apply_what_arrives` settles it. Clicking steps the mount, which is what `M` does. The front is one value the same way: the proposal shown in its place.
    let proposed_mount = proposal.as_ref().and_then(|e| e.suggestion.mount.as_ref()).filter(|m| d.mount.as_ref() != Some(*m));
    json.mount = match (proposed_mount, d.mount.as_ref()) {
        (Some(m), _) => Tone::new(mount_label(Some(m)), Ink::Suggest),
        (None, Some(m)) => Tone::new(mount_label(Some(m)), Ink::Plain),
        (None, None) => Tone::new(mount_label(None), Ink::Accent),
    };
    let proposed_front = proposal.as_ref().and_then(|e| e.suggestion.front).filter(|f| d.align.front != Some(*f));
    json.front = match (proposed_front, d.align.front) {
        (Some(f), _) => Tone::new(words.format(FRONT_FACE, &[("face", f.label())]), Ink::Suggest),
        (None, Some(f)) => Tone::new(words.format(FRONT_FACE, &[("face", f.label())]), Ink::Plain),
        (None, None) => Tone::new(words.text(FRONT_NONE), Ink::Label),
    };

    // **The mesh behind this piece, and where its labels came from.** A descriptor with no mesh is legal — `remove_blockers` reasons about exactly that case — so the
    // row reads as an absence, not an error.
    json.mesh = match d.mesh.as_deref() {
        Some(path) => Tone::new(path, Ink::Plain),
        None => Tone::new(words.text(MESH_ABSENT), Ink::Label),
    };
    json.labels = labels_tone(&words, d);

    // **How far up, for the two mounts that have an up.** Drawn only when the mount carries a height — `mount_height` is the one place that decides which those are, so
    // this cannot drift from the schema. A dead field beside `on floor` would be the panel asking a question with no answer.
    json.has_height = d.mount.as_ref().and_then(blueprint_model::descriptor::mount_height).is_some();
    json.height_note = words.text(HEIGHT_NOTE).to_owned();

    json.tag_rows = tag_rows(&words, &filters, &project, d, proposal);

    // **Rooms and group** — read-only: apply writes them, and hand-editing free text stays a `library.yaml` edit.
    let p_rooms = proposal.map(|e| e.suggestion.rooms.clone()).unwrap_or_default();
    let p_group = proposal.and_then(|e| e.suggestion.group.clone());
    json.has_rooms = !d.placement.rooms.is_empty() || !p_rooms.is_empty();
    json.has_group = d.placement.group.is_some() || p_group.is_some();
    json.has_placement = json.has_rooms || json.has_group;
    json.rooms = placement_tone(&words, d.placement.rooms.join(", "), (!p_rooms.is_empty() && p_rooms != d.placement.rooms).then(|| p_rooms.join(", ")));
    json.group = placement_tone(&words, d.placement.group.clone().unwrap_or_default(), p_group.filter(|g| Some(g) != d.placement.group.as_ref()));

    // **What the importer noticed**, one block per finding: a coloured rail groups a message with its own remedy, the severity is a *word* rather than only a hue, and
    // the prose is plain text — colour locates the thing, it does not shout it.
    json.findings = findings_of(&words, cand);
    json.has_findings = !json.findings.is_empty();

    // **The lattice, last.** It sits at the foot of the pane because it is derived and rarely touched — the divisions come from the piece's own size and the project's
    // `face_bands`. A piece whose size is not measured yet has no derivable lattice, and the honest thing is to say which piece and why rather than draw an empty grid
    // that looks authored.
    match project.divisions_of(placed) {
        Err(why) => {
            json.subgrid_why = true;
            json.subgrid_why_text = why;
        }
        Ok(div) => {
            let (dx, dy, dz) = div;
            let empty = blueprint_model::descriptor::Subgrid::default();
            let grid = d.subgrid.as_ref().unwrap_or(&empty);
            // **Derived, so it reads rather than edits.** The subunit's size in millimetres is there because that is the number an author placing a token actually needs;
            // `from the map`, not `from project.yaml`: the setting moved on 2026-08-16.
            let subunit_mm = blueprint_model::grid::SNAP / project.lattice.face_bands as f32 * 1000.0;
            json.grid = true;
            json.div_text = words.format(
                SUBGRID_CELLS,
                &[("dx", dx.to_string().as_str()), ("dy", dy.to_string().as_str()), ("dz", dz.to_string().as_str()), ("mm", format!("{subunit_mm:.0}").as_str())],
            );
            json.marked_text = words.format(
                SUBGRID_MARKED,
                &[
                    ("marked", grid.cells.len().to_string().as_str()),
                    ("volume", blueprint_model::descriptor::Subgrid::volume(div).to_string().as_str()),
                    ("bands", project.lattice.face_bands.to_string().as_str()),
                    ("snap", format!("{:.1}", blueprint_model::grid::SNAP).as_str()),
                ],
            );
            json.layers = layers_of(&words, grid, div);
            json.cell_line = cell_line(&words, &cell_edit, grid);
            json.actions = actions_of(&words, cand);
        }
    }
    write(&mut detail, &json);
}

/// Put `json` where the source reads it. A value that cannot be said is refused loudly and the state stays as it was.
fn write(detail: &mut MeshDetail, json: &MeshDetailJson) {
    match serde_json::to_value(json) {
        Ok(value) => detail.0 = value,
        Err(e) => error!("the mesh detail's state cannot be said as a view's source: {e}"),
    }
}

/// **Name the glyph buttons the view drew, and mark the words of each cell.**
///
/// A cell's name is a sentence about it ("Cell 1, 2 of layer 0": its tooltip and its accessible label) and a header's says what pressing it fills; a view's props hold no
/// literal text, so the names are put on here once the view has bound what each button is. The cell's glyph text carries the marks [`super::refresh_cells`] repaints it
/// by, because a view's node is the button and the text is gooey's, inside it.
fn name_the_glyph_buttons(
    mut commands: Commands,
    words: Option<Res<Words>>,
    cells: Query<(Entity, &CellButton, &CellLayer), Added<CellButton>>,
    headers: Query<(Entity, &FillHeader), Added<FillHeader>>,
    children: Query<&Children>,
    texts: Query<(), With<Text>>,
) {
    let Some(words) = words else {
        return;
    };
    for (button, at, layer) in &cells {
        let name = words.format(CELL_NAME, &[("x", at.0.to_string().as_str()), ("z", at.1.to_string().as_str()), ("y", layer.0.to_string().as_str())]);
        name_one(&mut commands, button, name);
        // The first text among the button's children is the one gooey made.
        if let Some(glyph) = children.get(button).ok().and_then(|kids| kids.iter().find(|kid| texts.contains(*kid))) {
            commands.entity(glyph).try_insert((CellGlyph(at.0, at.1), CellLayer(layer.0)));
        }
    }
    for (button, header) in &headers {
        let name = match header.span {
            Span::Layer => words.text(FILL_LAYER).to_owned(),
            Span::Column(x) => words.format(FILL_COLUMN, &[("x", x.to_string().as_str())]),
            Span::Row(z) => words.format(FILL_ROW, &[("z", z.to_string().as_str())]),
        };
        name_one(&mut commands, button, name);
    }
}

/// Its tooltip and its accessible label: what a screen reader says and what a pointer resting on it reads.
fn name_one(commands: &mut Commands, button: Entity, name: String) {
    crate::view_widgets::tiles::name_the_button(commands, button, name);
}

/// **Register the mesh detail**: its marks, its source and the systems that write and name it.
pub(super) fn register(app: &mut App) {
    use crate::words::WordsAppExt as _;
    app.view_mark::<MountChip>("tiles_mount_chip")
        .view_mark::<DivReadout>("tiles_div_readout")
        .view_mark::<SelectedCellLine>("tiles_selected_cell_line")
        .view_mark::<ScanMeshButton>("tiles_scan_mesh")
        .view_mark::<DangerButton>("tiles_danger")
        .view_data_mark::<TagChip>("tiles_tag_chip")
        .view_data_mark::<NewTokenChip>("tiles_new_token_chip")
        .view_data_mark::<CellButton>("tiles_cell_button")
        .view_data_mark::<CellLayer>("tiles_cell_layer")
        .view_data_mark::<FillHeader>("tiles_fill_header")
        .view_data_mark::<CellVerb>("tiles_cell_verb")
        .view_data_mark::<RotateAxis>("tiles_rotate_axis")
        .view_mark::<IdFieldControl>("tiles_control_id_field")
        .view_mark::<MountControl>("tiles_control_mount")
        .view_mark::<TagsControl>("tiles_control_tags")
        .view_mark::<CellGridControl>("tiles_control_cell_grid")
        .view_mark::<MeshControl>("tiles_control_mesh");
    app.init_resource::<MeshDetail>();
    app.add_view_source("tiles_mesh_detail_state", tiles_mesh_detail_state);
    app.require_words(MESH_WORDS);
    app.add_systems(
        Update,
        (
            // **When the piece, its measurement, the proposals or the tag filter change** — what the pane was rebuilt on. Before the views are bound, so the pane says
            // the new piece in the frame it was picked.
            describe_mesh_detail
                .run_if(
                    resource_changed::<ImportState>
                        .or_else(resource_changed::<crate::labels::LabelGeneration>)
                        .or_else(resource_exists_and_changed::<Mode>)
                        // `build_detail` reads `Project` — the members' descriptors, the cell size — and the pane was not rebuilt for them (T10). **`exists_and_changed`,
                        // not `changed`.** The door's teardown drops the `Project`, and a bare `Res<Project>` in a condition panics on the first frame after it: `Cmd+O`
                        // and `‹ kits & maps` killed the editor (`leaving_a_door_survives_the_frames_after_it`).
                        .or_else(resource_exists_and_changed::<Project>)
                        // **A respawned pane is empty** (HC-21, #788): a saved view file builds the pane's node again, and what was bound into the old one went with it,
                        // so the state is said again.
                        .or_else(any_match_filter::<Added<DetailPane>>)
                        // **The tag filter, and only the tag filter.** Not `resource_changed::<Filters>`: one resource holds all four boxes, so that condition would say
                        // the pane again on every keystroke typed into the *candidate* list beside it. See `tag_filter_changed`. **`or_eager`, because
                        // `tag_filter_changed` holds a `Local`:** `or_else` short-circuits, so on any frame one of the conditions above already answered true this one
                        // never ran and its remembered needle went stale (`take_the_one_match` writes the descriptor *and* clears the box in the same frame).
                        .or_eager(tag_filter_changed),
                )
                .before(bevy_gooey::ViewSet::Bind),
            name_the_glyph_buttons.after(bevy_gooey::ViewSet::Bind),
        )
            .run_if(in_state(crate::screen::Screen::Editor)),
    );
}

/// **A button that is red because it is destructive**, and nothing else is: the mark the view puts on `clear`.
#[derive(Component, Default)]
#[component(on_add = make_it_danger)]
pub(super) struct DangerButton;

fn make_it_danger(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::ButtonVariant::Danger);
}
