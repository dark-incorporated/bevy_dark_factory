//! **The marks of the Map's views** (`src/views/map*.yaml`, HC-19, #786; `docs/design/hot-chrome.md` C4).
//!
//! A view names a component by a unit mark (`mark: [map_field_name]`), and a unit mark is a component with a `Default`. The inspector's
//! rows carry components with a value (`Field::Name`, `SizeField(Axis::X)`, `Control(ControlId::Yaw)`), so each of those is a unit type
//! that *requires* the valued component: the mark in the file puts the valued one on the node, and every system that queries it is
//! unchanged. A value the source carries (a row's index, a note's id) is a **data mark**, read from the node's `mark_bind` path by the
//! type's own `Deserialize`, and the type puts the component the systems query on its node.
//!
//! The marks are plain components, so a mark that is not on a node is a node a system does not find, never a default.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use serde::Deserialize;

use super::{Axis, Field};

/// One of the readout's value cells: the unit type that requires `Field::$field`.
macro_rules! field_marks {
    ($($mark:ident => $field:ident),+ $(,)?) => {
        $(
            #[derive(Component, Default)]
            #[require(Field = Field::$field)]
            pub(super) struct $mark;
        )+
    };
}

field_marks! {
    MapFieldName => Name,
    MapFieldRule => Rule,
    MapFieldBrush => Brush,
    MapFieldYaw => Yaw,
    MapFieldMap => Map,
    MapFieldUnder => Under,
    MapFieldLast => Last,
    MapFieldUndo => Undo,
    MapFieldRedo => Redo,
    MapFieldEdges => Edges,
    MapFieldRepeats => Repeats,
    MapFieldRelations => Relations,
    MapFieldAutoSave => AutoSave,
}

/// **A readout row**: a row of its label and its value, the cells at the row's middle.
#[derive(Component, Default)]
#[require(bevy_gooey::RowLayout = bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), align: Some(AlignItems::Center), ..default() })]
pub(super) struct MapReadoutRow;

/// **The receipt's row**: its cells start at the top (the receipt starts under the row above it, not floating mid-box when it is one line inside its two-line room).
#[derive(Component, Default)]
#[require(bevy_gooey::RowLayout = bevy_gooey::RowLayout { direction: Some(FlexDirection::Row), align: Some(AlignItems::FlexStart), ..default() })]
pub(super) struct MapReceiptRow;

/// A text that never wraps (a row's label, which keeps its words on one line).
#[derive(Component, Default)]
#[require(TextLayout = TextLayout::new(Justify::Left, LineBreak::NoWrap))]
pub(super) struct MapNoWrap;

/// A text that breaks at a word, and at a letter only for a single word wider than its line (#535).
#[derive(Component, Default)]
#[require(TextLayout = TextLayout::new(Justify::Left, LineBreak::WordOrCharacter))]
pub(super) struct MapWrapsAtALetter;

/// A text that breaks only between its words (`UNDER CURSOR` stands on two lines inside its column, #302).
#[derive(Component, Default)]
#[require(TextLayout = TextLayout::new(Justify::Left, LineBreak::WordBoundary))]
pub(super) struct MapWrapsAtAWord;

/// One axis of the map-size row: the field a click focuses, and the readout inside it (tagged by [`super::map_view::tag_the_readouts`]).
macro_rules! axis_marks {
    ($($field:ident => $axis:ident),+ $(,)?) => {
        $(
            #[derive(Component, Default)]
            #[require(super::SizeField = super::SizeField(Axis::$axis))]
            pub(super) struct $field;
        )+
    };
}

axis_marks! {
    MapSizeFieldX => X,
    MapSizeFieldY => Y,
    MapSizeFieldZ => Z,
}

/// One inspector section's heading, named for the reveal (`crate::reveal`): the show-problems chord scrolls it on screen.
macro_rules! section_marks {
    ($($mark:ident => $section:ident),+ $(,)?) => {
        $(
            #[derive(Component, Default)]
            #[require(crate::reveal::Section = crate::reveal::Section(crate::reveal::InspectorSection::$section))]
            pub(super) struct $mark;
        )+
    };
}

section_marks! {
    MapSectionFamily => Family,
    MapSectionData => Data,
    MapSectionNotes => Notes,
    MapSectionProblems => Problems,
}

/// **The notes' send-all button and the palette's, the screen's main action** (`ui::submit_button`): gooey's `ButtonVariant::Submit`.
#[derive(Component, Default)]
#[require(bevy_gooey::ButtonVariant = bevy_gooey::ButtonVariant::Submit)]
pub(super) struct MapSubmitButton;

/// The Notes list's filter button.
#[derive(Component, Default)]
#[require(super::NotesFilterButton)]
pub(super) struct MapNotesFilterButton;

/// The Notes list's *Send all drafts* button.
#[derive(Component, Default)]
#[require(super::NotesSendAll)]
pub(super) struct MapNotesSendAll;

/// **The reserved column of the triangle count in the chrome bar** (`cost_col`): at least that wide, the digits flush right so `tris drawn` holds still, the bar's
/// inset either side and a tight step above and below. Nothing in it is clickable, and a readout that eats clicks steals whatever is underneath it. It is
/// the Map's, so `tiles::apply_mode` hides it with the rest of the tab.
#[derive(Component, Default)]
#[component(on_add = size_the_cost_column)]
pub(super) struct MapCostColumn;

fn size_the_cost_column(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        crate::tiles::MapRoot,
        bevy_gooey::Sizing { min_width: Some(bevy_gooey::Extent::Px(super::cost_col())), ..default() },
        bevy_gooey::Spacing {
            padding: bevy_gooey::Sides {
                top: Some(crate::chrome::STEP_TIGHT),
                right: Some(bevy_gooey::Space::Px(super::COST_PAD_X)),
                bottom: Some(crate::chrome::STEP_TIGHT),
                left: Some(bevy_gooey::Space::Px(super::COST_PAD_X)),
            },
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// The triangle count's words.
#[derive(Component, Default)]
#[require(super::TriangleTotal)]
pub(super) struct MapTriangleTotal;

// ── data marks: a value the source carries ─────────────────────────────────────────────────────────────────────────────────────────────

/// **An anchor's chip**: the index of the anchor it flips.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_anchor_chip)]
pub(super) struct MapAnchorChip(usize);

fn put_the_anchor_chip(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(at) = world.get::<MapAnchorChip>(entity).map(|chip| chip.0) else { return };
    world.commands().entity(entity).insert(super::AnchorChip(at));
}

/// A script row: the terrain line that rewrites its trigger.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_script_row)]
pub(super) struct MapScriptRow(String);

fn put_the_script_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(line) = world.get::<MapScriptRow>(entity).map(|row| row.0.clone()) else { return };
    world.commands().entity(entity).insert(super::ScriptRow { line });
}

/// A note's row: the note's id.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_note_row)]
pub(super) struct MapNoteRow(String);

fn put_the_note_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(id) = world.get::<MapNoteRow>(entity).map(|row| row.0.clone()) else { return };
    world.commands().entity(entity).insert(super::NoteRow { id });
}

/// A note's Edit button: the note's id.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_note_edit)]
pub(super) struct MapNoteEdit(String);

fn put_the_note_edit(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(id) = world.get::<MapNoteEdit>(entity).map(|row| row.0.clone()) else { return };
    world.commands().entity(entity).insert(super::NoteEditButton { id });
}

/// An operation button of a done note: the operation it ran.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_note_op)]
pub(super) struct MapNoteOp(String);

fn put_the_note_op(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(op) = world.get::<MapNoteOp>(entity).map(|row| row.0.clone()) else { return };
    world.commands().entity(entity).insert(super::NoteOpButton { op });
}

/// **A lease button of a note** (`NoteLeaseButton::of`): the note, the operation it runs, and the text that operation carries. The operation and its text are
/// the closed set the Inspector's rows offer, each a `&'static str` of the button's own, so a file that names another is refused by name.
#[derive(Component, Deserialize)]
#[serde(try_from = "RawLease")]
#[component(on_add = put_the_lease)]
pub(super) struct MapNoteLease {
    id: String,
    /// Which of [`LEASES`] the button is.
    which: usize,
}

#[derive(Deserialize)]
struct RawLease {
    id: String,
    op: String,
    #[serde(default)]
    text: String,
}

/// The operations and texts a note's row offers, as the strings the button carries.
const LEASES: [(&str, &str); 9] = [
    ("note_claim", ""),
    ("note_answer", "yes"),
    ("note_answer", "no"),
    ("note_stop", ""),
    ("note_renew", ""),
    ("note_ask", "Is this what you meant me to do?"),
    ("note_resolve", "finished by hand"),
    ("note_keep", ""),
    ("note_undo_work", ""),
];

impl TryFrom<RawLease> for MapNoteLease {
    type Error = String;

    fn try_from(raw: RawLease) -> Result<Self, String> {
        LEASES
            .iter()
            .position(|(op, text)| *op == raw.op && *text == raw.text)
            .map(|which| MapNoteLease { id: raw.id.clone(), which })
            .ok_or_else(|| format!("a note row offers no button for `{}` with the text `{}`", raw.op, raw.text))
    }
}

fn put_the_lease(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(lease) = world.get::<MapNoteLease>(entity).and_then(|lease| LEASES.get(lease.which).map(|(op, text)| super::NoteLeaseButton::of(&lease.id, op, text))) else { return };
    world.commands().entity(entity).insert(lease);
}

/// **A review picture's box**: the path of the capture it shows, which `give_the_review_pictures` reads and draws.
#[derive(Component, Deserialize)]
#[serde(transparent)]
pub(super) struct MapReviewPicture(pub(super) String);

// ── the PLACE palette ─────────────────────────────────────────────────────────────────────────────────────────────────────────────────

/// **The sentence over the list** (#486): a bare text takes a layout role for its margin and padding to apply, the full width of its panel and the rail's lane
/// on its right, wrapping between words.
#[derive(Component, Default)]
#[component(on_add = lay_the_rule_out)]
pub(super) struct MapPaletteRuleBox;

fn lay_the_rule_out(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        bevy_gooey::Role::Sized,
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        bevy_gooey::Spacing {
            padding: bevy_gooey::Sides { right: Some(bevy_gooey::Space::Px(crate::chrome::scroll_gutter())), ..default() },
            ..default()
        },
        TextLayout::new(Justify::Left, LineBreak::WordBoundary),
    ));
}

/// The words of the rule, for the test that reads the one sentence.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_rule)]
pub(super) struct MapPaletteRule(String);

fn put_the_rule(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(words) = world.get::<MapPaletteRule>(entity).map(|rule| rule.0.clone()) else { return };
    world.commands().entity(entity).insert(crate::chrome::PaletteRule(words));
}

/// **The *Add meshes…* button** of an empty library.
#[derive(Component, Default)]
#[component(on_add = put_the_add_meshes_button)]
pub(super) struct MapAddMeshesButton;

fn put_the_add_meshes_button(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::add_meshes::AddMeshesButton);
}

/// **A category's band**: a signpost over rows rather than one of them, so it keeps the header fill, and `RowRest` lets the shared repainter give it the five states
/// every row and chip has (it sensed `Hovered` and nothing repainted it).
#[derive(Component, Default)]
#[component(on_add = shape_the_band)]
pub(super) struct MapPaletteBand;

fn shape_the_band(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        bevy::ui_widgets::Button,
        Hovered::default(),
        crate::chrome::RowRest(crate::chrome::ink().header_bg),
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Percent(100.0)), ..default() },
        BackgroundColor(crate::chrome::ink().header_bg),
    ));
}

/// A band's category: the name a press folds.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_category)]
pub(super) struct MapPaletteCategory(String);

fn put_the_category(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(name) = world.get::<MapPaletteCategory>(entity).map(|c| c.0.clone()) else { return };
    world.commands().entity(entity).insert(super::CategoryHeader(name));
}

/// **A palette row's cells start at its top** (#486): `Center` centres a box, so a one-line triangle count beside a name that wrapped to three lines landed on the
/// middle line, 14.0 px below the name's first.
#[derive(Component, Default)]
#[require(bevy_gooey::RowLayout = bevy_gooey::RowLayout { align: Some(AlignItems::FlexStart), ..default() })]
pub(super) struct MapPaletteRowShape;

/// A palette row's index into the library.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_row)]
pub(super) struct MapPaletteRow(usize);

fn put_the_row(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(ix) = world.get::<MapPaletteRow>(entity).map(|row| row.0) else { return };
    world.commands().entity(entity).insert(super::PaletteRow(ix));
}

/// **The id and the count's unit, where a person can find them** (#289): the row's tooltip.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_tooltip)]
pub(super) struct MapPaletteTooltip(String);

fn put_the_tooltip(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(text) = world.get::<MapPaletteTooltip>(entity).map(|t| t.0.clone()) else { return };
    world.commands().entity(entity).insert(bevy_gooey::Tooltip { text, shortcut: None });
}

/// **A library piece can be carried to the map** (UI-52, #238): the row is a drag source whose payload is the descriptor's id.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_payload)]
pub(super) struct MapPaletteDrag(String);

fn put_the_payload(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(id) = world.get::<MapPaletteDrag>(entity).map(|d| d.0.clone()) else { return };
    world.commands().entity(entity).insert(bevy_gooey::DragPayload(super::PieceDrag(id)));
}

/// **A row's portrait slot**: a box that never shrinks, the sheet's thumbnail size, a step off the cells beside it, on the slot ground.
#[derive(Component, Default)]
#[component(on_add = size_the_slot)]
pub(super) struct MapPaletteThumbSlot;

fn size_the_slot(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let slot = crate::style::metrics().layout.thumb_slot;
    world.commands().entity(entity).insert((
        bevy_gooey::Sizing { width: Some(bevy_gooey::Extent::Px(slot)), height: Some(bevy_gooey::Extent::Px(slot)), ..default() },
        crate::chrome::spacing(crate::chrome::margin_right(crate::chrome::STEP_ROW)),
        BackgroundColor(crate::chrome::ink().slot_bg),
    ));
}

/// **The piece a slot shows**: its id, which `give_the_portraits` looks up in the booth's portraits by id and not by index (the library grows on Accept and shrinks
/// on remove, and an index into a portrait list sized at startup showed a blank tile in the first case and the neighbour's picture in the second).
#[derive(Component, Deserialize)]
#[serde(transparent)]
pub(super) struct MapPaletteThumb(pub(super) String);

/// **The armed mark's column** (#486): a lane of its own, laid out whether or not the row is the armed one.
#[derive(Component, Default)]
#[require(super::PaletteArmedMark)]
pub(super) struct MapPaletteArmedMark;

/// The words inside the armed column: the mark's size is the name's, so with the row on `FlexStart` the cells start at the same line.
#[derive(Component, Default)]
#[require(super::PaletteArmedWords, TextLayout = TextLayout::new(Justify::Left, LineBreak::NoWrap))]
pub(super) struct MapPaletteArmedWords;

/// **The name's cell**: the full name a long word is cut from (`fit_the_place_names`).
#[derive(Component, Deserialize)]
#[serde(from = "String")]
#[component(on_add = put_the_place_name)]
pub(super) struct MapPlaceName(String);

impl From<String> for MapPlaceName {
    fn from(full: String) -> Self {
        MapPlaceName(full)
    }
}

fn put_the_place_name(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(full) = world.get::<MapPlaceName>(entity).map(|n| n.0.clone()) else { return };
    world.commands().entity(entity).insert((super::PaletteName, super::PlaceNameFit::new(full)));
}

/// The cost cell stands a row step off the name.
#[derive(Component, Default)]
#[component(on_add = stand_the_cost_off)]
pub(super) struct MapPaletteCostMargin;

fn stand_the_cost_off(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::chrome::spacing(crate::chrome::margin_left(crate::chrome::STEP_ROW)));
}

/// The triangles a row costs: what `ink_the_cost_on_the_armed_row` inks it by.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = put_the_cost)]
pub(super) struct MapPaletteCost(usize);

fn put_the_cost(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(tris) = world.get::<MapPaletteCost>(entity).map(|c| c.0) else { return };
    world.commands().entity(entity).insert(super::PaletteCost(tris));
}

/// **The section's list of the relations the open map breaks** (UI-54): filled by `problems_view`, which finds it by [`crate::problems_view::ProblemsList`].
#[derive(Component, Default)]
#[component(on_add = put_the_problems_list)]
pub(super) struct MapProblemsList;

fn put_the_problems_list(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::problems_view::ProblemsList);
}

/// **The composition picker's body**, which `compose::picker` fills: the Map door's own way to arm a composition.
#[derive(Component, Default)]
#[component(on_add = put_the_picker_body)]
pub(super) struct MapPickerBody;

fn put_the_picker_body(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::compose::picker::PickerBody);
}

/// **A box that takes the keyboard when it appears**: the note's text area and the data cell's field are typed into the moment they open.
#[derive(Component, Default)]
#[require(bevy::input_focus::AutoFocus)]
pub(super) struct MapTakesTheKeys;

/// **Register every mark of the Map's views** in the plugin that owns them.
pub(super) fn register(app: &mut App) {
    use crate::view_host::ViewHostAppExt as _;
    app.view_mark::<super::MapControlsPane>("map_controls_pane")
        .view_mark::<super::MapStatusBlock>("map_status_block")
        .view_mark::<super::ReceiptLabel>("map_receipt_label")
        .view_mark::<super::AnchorChipSlot>("map_anchor_chip_slot")
        .view_mark::<super::AnchorChipRow>("map_anchor_chip_row")
        .view_data_mark::<MapAnchorChip>("map_anchor_chip")
        .view_mark::<super::MapControlYaw>("map_control_yaw")
        .view_mark::<super::MapControlUnder>("map_control_under")
        .view_mark::<MapReadoutRow>("map_readout_row")
        .view_mark::<MapReceiptRow>("map_receipt_row")
        .view_mark::<MapNoWrap>("map_no_wrap")
        .view_mark::<MapWrapsAtALetter>("map_wraps_at_a_letter")
        .view_mark::<MapWrapsAtAWord>("map_wraps_at_a_word")
        .view_mark::<MapFieldName>("map_field_name")
        .view_mark::<MapFieldRule>("map_field_rule")
        .view_mark::<MapFieldBrush>("map_field_brush")
        .view_mark::<MapFieldYaw>("map_field_yaw")
        .view_mark::<MapFieldMap>("map_field_map")
        .view_mark::<MapFieldUnder>("map_field_under")
        .view_mark::<MapFieldLast>("map_field_last")
        .view_mark::<MapFieldUndo>("map_field_undo")
        .view_mark::<MapFieldRedo>("map_field_redo")
        .view_mark::<MapFieldEdges>("map_field_edges")
        .view_mark::<MapFieldRepeats>("map_field_repeats")
        .view_mark::<MapFieldRelations>("map_field_relations")
        .view_mark::<MapFieldAutoSave>("map_field_auto_save")
        .view_mark::<MapSizeFieldX>("map_size_field_x")
        .view_mark::<MapSizeFieldY>("map_size_field_y")
        .view_mark::<MapSizeFieldZ>("map_size_field_z")
        .view_mark::<super::FamilyField>("map_family_field")
        .view_mark::<super::CrowdField>("map_crowd_field")
        .view_mark::<super::DataField>("map_data_field")
        .view_mark::<super::TerrainField>("map_terrain_field")
        .view_mark::<super::DataList>("map_data_list")
        .view_mark::<super::DataTableSlot>("map_data_table_slot")
        .view_mark::<super::DataCellEditor>("map_data_cell_editor")
        .view_mark::<super::ScriptsList>("map_scripts_list")
        .view_data_mark::<MapScriptRow>("map_script_row")
        .view_mark::<super::NotesList>("map_notes_list")
        .view_mark::<super::NotesEditor>("map_notes_editor")
        .view_mark::<MapTakesTheKeys>("map_takes_the_keys")
        .view_mark::<MapSubmitButton>("map_submit_button")
        .view_mark::<MapNotesFilterButton>("map_notes_filter_button")
        .view_mark::<MapNotesSendAll>("map_notes_send_all")
        .view_data_mark::<MapNoteRow>("map_note_row")
        .view_data_mark::<MapNoteEdit>("map_note_edit")
        .view_data_mark::<MapNoteOp>("map_note_op")
        .view_data_mark::<MapNoteLease>("map_note_lease")
        .view_data_mark::<MapReviewPicture>("map_review_picture")
        .view_mark::<super::PlanList>("map_plan_list")
        .view_mark::<MapProblemsList>("map_problems_list")
        .view_mark::<MapPickerBody>("map_picker_body")
        .view_mark::<MapSectionFamily>("map_section_family")
        .view_mark::<MapSectionData>("map_section_data")
        .view_mark::<MapSectionNotes>("map_section_notes")
        .view_mark::<MapSectionProblems>("map_section_problems")
        .view_mark::<MapCostColumn>("map_cost_column")
        .view_mark::<MapTriangleTotal>("map_triangle_total")
        .view_mark::<super::MapPaletteList>("map_palette_list")
        .view_mark::<MapPaletteRuleBox>("map_palette_rule_box")
        .view_data_mark::<MapPaletteRule>("map_palette_rule")
        .view_mark::<MapAddMeshesButton>("map_add_meshes_button")
        .view_mark::<MapPaletteBand>("map_palette_band")
        .view_data_mark::<MapPaletteCategory>("map_palette_category")
        .view_mark::<MapPaletteRowShape>("map_palette_row_shape")
        .view_data_mark::<MapPaletteRow>("map_palette_row")
        .view_data_mark::<MapPaletteTooltip>("map_palette_tooltip")
        .view_data_mark::<MapPaletteDrag>("map_palette_drag")
        .view_mark::<MapPaletteThumbSlot>("map_palette_thumb_slot")
        .view_data_mark::<MapPaletteThumb>("map_palette_thumb")
        .view_mark::<MapPaletteArmedMark>("map_palette_armed_mark")
        .view_mark::<MapPaletteArmedWords>("map_palette_armed_words")
        .view_data_mark::<MapPlaceName>("map_place_name")
        .view_mark::<MapPaletteCostMargin>("map_palette_cost_margin")
        .view_data_mark::<MapPaletteCost>("map_palette_cost");
}
