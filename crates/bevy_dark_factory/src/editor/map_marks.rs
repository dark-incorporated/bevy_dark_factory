//! **The marks of the Map inspector's view** (`src/views/map.yaml`, HC-19, #786; `docs/design/hot-chrome.md` C4).
//!
//! A view names a component by a unit mark (`mark: [map_field_name]`), and a unit mark is a component with a `Default`. The inspector's
//! rows carry components with a value (`Field::Name`, `SizeField(Axis::X)`, `Control(ControlId::Yaw)`), so each of those is a unit type
//! that *requires* the valued component: the mark in the file puts the valued one on the node, and every system that queries it is
//! unchanged. The marks are plain components, so a mark that is not on a node is a node a system does not find, never a default.

use bevy::prelude::*;

use super::{Axis, Field};
use crate::chrome::Control;
use crate::keys::ControlId;

/// **The readout block**: the node the whole readout is found by, the pane `Cmd+C` copies the Map's text from, and the Detail control's badge home.
#[derive(Component, Default)]
#[require(super::StatusBlock, crate::notice::CopyPane = crate::notice::CopyPane(&[crate::tiles::Mode::Map]), Control = Control(ControlId::Detail))]
pub(super) struct MapStatusBlock;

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

/// A row that is a badge home: `YAW` carries the turn cluster and `UNDER CURSOR` the piece-verbs (`Field::control`).
#[derive(Component, Default)]
#[require(Control = Control(ControlId::Yaw))]
pub(super) struct MapControlYaw;

/// See [`MapControlYaw`].
#[derive(Component, Default)]
#[require(Control = Control(ControlId::Under))]
pub(super) struct MapControlUnder;

/// One axis of the map-size row: the field a click focuses, and the readout inside it.
macro_rules! axis_marks {
    ($($field:ident, $readout:ident => $axis:ident),+ $(,)?) => {
        $(
            #[derive(Component, Default)]
            #[require(super::SizeField = super::SizeField(Axis::$axis))]
            pub(super) struct $field;

            #[derive(Component, Default)]
            #[require(super::SizeReadout = super::SizeReadout(Axis::$axis))]
            pub(super) struct $readout;
        )+
    };
}

axis_marks! {
    MapSizeFieldX, MapSizeReadoutX => X,
    MapSizeFieldY, MapSizeReadoutY => Y,
    MapSizeFieldZ, MapSizeReadoutZ => Z,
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

/// **Register every mark of the Map view** in the plugin that owns the panel.
pub(super) fn register(app: &mut App) {
    use crate::view_host::ViewHostAppExt as _;
    app.view_mark::<super::MapControlsPane>("map_controls_pane")
        .view_mark::<MapStatusBlock>("map_status_block")
        .view_mark::<super::ReceiptLabel>("map_receipt_label")
        .view_mark::<super::AnchorChipSlot>("map_anchor_chip_slot")
        .view_mark::<MapControlYaw>("map_control_yaw")
        .view_mark::<MapControlUnder>("map_control_under")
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
        .view_mark::<MapSizeReadoutX>("map_size_readout_x")
        .view_mark::<MapSizeReadoutY>("map_size_readout_y")
        .view_mark::<MapSizeReadoutZ>("map_size_readout_z")
        .view_mark::<super::FamilyField>("map_family_field")
        .view_mark::<super::FamilyReadout>("map_family_readout")
        .view_mark::<super::CrowdField>("map_crowd_field")
        .view_mark::<super::CrowdReadout>("map_crowd_readout")
        .view_mark::<super::DataField>("map_data_field")
        .view_mark::<super::DataReadout>("map_data_readout")
        .view_mark::<super::DataList>("map_data_list")
        .view_mark::<super::DataCellEditor>("map_data_cell_editor")
        .view_mark::<super::ScriptsList>("map_scripts_list")
        .view_mark::<super::NotesList>("map_notes_list")
        .view_mark::<super::NotesEditor>("map_notes_editor")
        .view_mark::<super::PlanList>("map_plan_list")
        .view_mark::<crate::problems_view::ProblemsList>("map_problems_list")
        .view_mark::<crate::compose::picker::PickerBody>("map_picker_body")
        .view_mark::<MapSectionFamily>("map_section_family")
        .view_mark::<MapSectionData>("map_section_data")
        .view_mark::<MapSectionNotes>("map_section_notes")
        .view_mark::<MapSectionProblems>("map_section_problems");
}
