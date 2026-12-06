//! **The marks of a note's pill and card** (`docs/design/hot-chrome.md` C5, HC-28, #795).
//!
//! The pills and the card that opens at one are a view (`src/views/note_cards.yaml`). What a view cannot say is what a *node is*: a pill is a
//! focus region the keyboard walks into, a lease button is the editor's own [`crate::editor::NoteLeaseButton`] whose operation is a `&'static
//! str`, and a thumbnail is an image the editor decoded. A view carries words and numbers, never a `Handle<Image>` or a static, so each of these is a
//! data mark: the view names it with the value, and its hook inserts the real component. No host widget is registered here.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use serde::Deserialize;

use crate::editor::{NoteLeaseButton, REVIEW_THUMBNAIL_PX};
use crate::note_card::{NoteCaptures, NotePill, NotePillButton, PILL_PX};

use super::HostReason;

/// Why this file's marks are written in Rust (C4): they insert components a view's patch would lose, and one a view cannot express at all.
pub const HOST_REASON: HostReason = HostReason::State;

/// **A note's pill**: the note, and its accessible name. The node is a `placed` box the view drew, and `place_note_markers` writes where it stands.
#[derive(Component, Deserialize)]
#[component(on_add = join_the_keyboard, on_insert = name_the_pill)]
pub struct PillSpec {
    id: String,
    name: String,
}

/// **A pill is a focus region** (`F6` reaches it, `Tab` walks into the card's buttons), in the balloon's layer, and over the art, counted against it
/// (NS-25, #727): it stands on the map at its note's anchor, so `rects.art_share_net` subtracts it from the art's share.
fn join_the_keyboard(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        bevy_gooey::FocusRegion::navigate(),
        GlobalZIndex(crate::style::metrics().z.balloon),
        crate::chrome::Floats,
    ));
}

/// **The pill's note and its name**, again whenever the note's words change.
fn name_the_pill(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<PillSpec>(entity) else { return };
    let (id, name) = (spec.id.clone(), spec.name.clone());
    world.commands().entity(entity).insert((NotePill { id }, AccessibleLabel::new(name)));
}

/// **The button inside a pill**: the press that opens and closes the note's card, `PILL_PX` square at least (WCAG 2.2 SC 2.5.8).
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = size_the_pill_button)]
pub struct PillButtonSpec(String);

fn size_the_pill_button(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<PillButtonSpec>(entity) else { return };
    let id = spec.0.clone();
    world.commands().entity(entity).insert((
        bevy_gooey::Sizing { min_width: Some(bevy_gooey::Extent::Px(PILL_PX)), min_height: Some(bevy_gooey::Extent::Px(PILL_PX)), ..default() },
        NotePillButton { id },
    ));
}

/// **Which press a card button is.**
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LeaseKind {
    AnswerYes,
    AnswerNo,
    Pick,
    Widen,
    Claim,
    Renew,
    Stop,
    Keep,
    UndoWork,
}

/// **A button on a note's card, as its view names it**: the note and the press. Its hook inserts the editor's own [`NoteLeaseButton`], so a press
/// here and a press on the same word in the Inspector's row dispatch the same operation through `crate::editor::on_notes_click`, and an agent's
/// `apply` is the third door, unchanged.
#[derive(Component, Deserialize)]
#[component(on_add = become_a_lease_button)]
pub struct CardLease {
    id: String,
    kind: LeaseKind,
    #[serde(default)]
    pick: Option<usize>,
    #[serde(default)]
    pieces: Vec<String>,
}

fn become_a_lease_button(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<CardLease>(entity) else { return };
    let id = spec.id.as_str();
    let button = match spec.kind {
        LeaseKind::AnswerYes => NoteLeaseButton::of(id, "note_answer", "yes"),
        LeaseKind::AnswerNo => NoteLeaseButton::of(id, "note_answer", "no"),
        LeaseKind::Pick => match spec.pick {
            Some(at) => NoteLeaseButton::pick(id, at),
            None => {
                warn!("a card button asked to pick a candidate and named none: it is not a button");
                return;
            }
        },
        LeaseKind::Widen => NoteLeaseButton::widen(id, spec.pieces.clone()),
        LeaseKind::Claim => NoteLeaseButton::of(id, "note_claim", ""),
        LeaseKind::Renew => NoteLeaseButton::of(id, "note_renew", ""),
        LeaseKind::Stop => NoteLeaseButton::of(id, "note_stop", ""),
        LeaseKind::Keep => NoteLeaseButton::of(id, "note_keep", ""),
        LeaseKind::UndoWork => NoteLeaseButton::of(id, "note_undo_work", ""),
    };
    world.commands().entity(entity).insert(button);
}

/// **A before or after picture on a card**, by the path of its file: the picture [`NoteCaptures`] decoded, at the review size the Inspector's row draws it.
#[derive(Component, Deserialize)]
#[serde(transparent)]
#[component(on_add = draw_the_picture)]
pub struct CardThumb(String);

fn draw_the_picture(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(spec) = world.get::<CardThumb>(entity) else { return };
    let path = spec.0.clone();
    let Some(handle) = world.get_resource::<NoteCaptures>().and_then(|captures| captures.handle(&path)) else {
        warn!("a card named the picture {path} before it was decoded: it is not drawn");
        return;
    };
    world.commands().entity(entity).insert((
        bevy_gooey::sized(bevy_gooey::Sizing {
            width: Some(bevy_gooey::Extent::Px(REVIEW_THUMBNAIL_PX.x)),
            height: Some(bevy_gooey::Extent::Px(REVIEW_THUMBNAIL_PX.y)),
            ..default()
        }),
        ImageNode::new(handle),
    ));
}
