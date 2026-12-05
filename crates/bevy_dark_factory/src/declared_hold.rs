//! **A note in someone's hand rings what it declares it will write, and says who holds it** (UX-32,
//! #753, the viewport-first shell's idea I2).
//!
//! # Why the art, and why the declaration
//!
//! Nothing on the art said where the agent was working or what it was about to touch; the only live
//! mark was the ring drawn *after* a write landed. The editor already has the information: a claim
//! declares up to [`blueprint_model::notes::WRITES_MAX`] writes (`notes::Declaration`), and the note
//! card lists them, but nothing drew them on the art. Lehmann et al. 2026 (10.1145/3772318.3790648)
//! measured agent work that started away from where anyone was looking as accepted far less often and
//! reported as overwhelming, and name an in-document presence indicator as their next step;
//! Piumsomboon et al. 2019 (10.3389/frobt.2019.00005) measured that a cue which **ends on the object**
//! beat one that describes the person — *"the gaze ray indicated a precise location of where the user
//! was looking"*.
//!
//! # One ring, borrowed
//!
//! The ring is [`crate::follow`]'s own — the same `gizmos.rect` at the same lift and minimum size, in
//! `chrome::ink().suggest`, the tone this editor already paints what a model proposes. A second ring
//! that looked different would be a second vocabulary about the same thing: the follow's ring says
//! *the Night Shift changed this*, and this one says *the Night Shift is about to*.
//!
//! # The chip, and what it costs the art
//!
//! One small chip naming the holder, carried by [`crate::chrome::Floats`] like every other chip over
//! the map, so `rects.art_share_net` subtracts it — **as a union with the compass, not a sum**:
//! [`crate::ops_brp::art_share_net`] unions every floating rect before subtracting, and the chip stands
//! inside the compass's own 84 x 84 corner rect, so the art loses no room it had.
//!
//! # The notes are read from the file, with their verdict
//!
//! The lease and the declaration are read from the open map's own notes file by
//! [`blueprint_model::notes::Notes::load`] — the same reader `ops_notes::brief` and
//! `blueprint_state.notes` use, so the ring, the card and the state cannot disagree about which note is
//! leased or what it promised. The read is keyed on the file's size and modification time, so a frame
//! that changes nothing costs one `stat`.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::project::OpenMap;
use crate::project::Project;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// **How far above a piece's centre the ring is drawn**, metres: [`crate::follow`]'s `OUTLINE_LIFT_M`,
/// so the two rings sit on one plane and a piece carrying both reads as one mark rather than two.
const RING_LIFT_M: f32 = 0.02;

/// **The smallest ring drawn**, metres: [`crate::follow`]'s `OUTLINE_MIN_M`, for its reason — a piece
/// too small to measure still reads as a mark rather than as a few pixels of line.
const RING_MIN_M: f32 = 0.5;

/// **The chip's smaller side**, px. Above WCAG 2.5.8's 24 px target floor, and inside the compass's own
/// 84 x 84 rect, so the chip's union with the compass costs the art nothing.
const CHIP_SIZE_PX: f32 = 24.0;

/// **A note somebody holds, and what its claim said it will write** (UX-32, #753).
///
/// **A `Session` resource**: a note is the map's, but its lease is a conversation's — an agent holding
/// a note holds it across whatever door the person is on, and the ring must be there when they look
/// back at the Map.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct DeclaredHold {
    /// The placements the claim declared, in the declaration's own order, each one the map still has.
    ids: Vec<String>,
    /// Who holds the note, as the claim named itself.
    holder: Option<String>,
    /// **What the ring was filled from**, so a frame that changes nothing costs one comparison: the notes
    /// file's own stamp, the map's path and the map's stamp. **The file is not read every frame** — a
    /// `Notes::load` per frame is a filesystem read on the frame's own thread, which is what
    /// `no_function_gates_filesystem_work_on_a_clock` and the one-watcher rule exist to stop.
    key: Option<Key>,
}

/// **The inputs the ring was read from**: the notes file and the open map, both by path and stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Key {
    notes: (std::path::PathBuf, u64, Option<std::time::SystemTime>),
    map: Option<(std::path::PathBuf, u64, Option<std::time::SystemTime>)>,
}

fn stamp_of(path: &std::path::Path) -> (u64, Option<std::time::SystemTime>) {
    std::fs::metadata(path).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

impl DeclaredHold {
    /// **The placements the held note's claim declared**, as the ring draws them.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// **Who holds the note**, when one is held and its claim declared a write set.
    pub fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }

    /// **Read the held note's declaration**, from the open map's notes.
    ///
    /// **One note at a time**: a person reads the art for the agent they are watching, and two rings in
    /// two places are the clutter Park et al. 2026 (10.1145/3772318.3790793) measured. Where two agents
    /// hold two notes, the first in the file's own order wins, and the note's card still names both.
    ///
    /// **A declared id the map no longer has is not ringed**: the claim was written before the piece
    /// moved or went, and a ring at a place the map does not know is worse than no ring.
    ///
    /// **The file is read here, and only when it moved**: [`Self::refresh`] takes the open map and reads
    /// `notes.yaml` through the same `Notes::load` `blueprint_state.notes` uses, keyed on the file's size
    /// and modification time. A frame that changes nothing costs one `stat`.
    pub fn refresh(&mut self, open: Option<&OpenMap>) {
        // **`holder()` reads the lease, not the history**: a released note has no holder, so the ring
        // comes down the frame the release lands, and a renewal leaves it exactly where it was.
        let Some(open) = open else {
            self.clear();
            return;
        };
        let notes_path = blueprint_model::notes::path_for_map(&open.map_path);
        let (size, modified) = stamp_of(&notes_path);
        let key = Key {
            notes: (notes_path.clone(), size, modified),
            map: Some((open.map_path.clone(), stamp_of(&open.map_path).0, stamp_of(&open.map_path).1)),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let notes = blueprint_model::notes::Notes::load(&notes_path).unwrap_or_default();
        let on_the_map: std::collections::BTreeSet<&str> = open.map.placements.iter().map(|p| p.id.as_str()).collect();
        for note in &notes.notes {
            let Some(holder) = note.holder() else { continue };
            let Some(declaration) = note.declaration() else { continue };
            let ids: Vec<String> = declaration.writes.iter().filter(|id| on_the_map.contains(id.as_str())).cloned().collect();
            if ids.is_empty() {
                continue;
            }
            self.ids = ids;
            self.holder = Some(holder.to_owned());
            return;
        }
        self.ids.clear();
        self.holder = None;
    }

    fn clear(&mut self) {
        self.ids.clear();
        self.holder = None;
        self.key = None;
    }
}

/// **The chip naming the holder** (UX-32, #753): `None` when no note is held.
///
/// It holds the sentence the chip says, made from the word [`CHIP_WORD`] (`src/words/declared_hold.yaml`), so what a test reads
/// and what the view draws are one text.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct HolderChip(Option<String>);

impl HolderChip {
    /// **What the chip says**, or `None` when there is no chip. The words name the holder and nothing
    /// else: the ring already says what the note will touch.
    pub fn words(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

/// **The chip's word**: `{holder} holds a note`.
const CHIP_WORD: Word = Word("declared_hold.chip(holder)");

/// **Every word this module makes in Rust**, which the load refuses to start without.
const REQUIRED_WORDS: &[Word] = &[CHIP_WORD];

/// **Keep the ring and the chip equal to the held note**, compared before writing so a settled frame
/// costs a comparison and dirties nothing.
fn follow_the_held_note(mut held: ResMut<DeclaredHold>, mut chip: ResMut<HolderChip>, open: Option<Res<OpenMap>>, words: Res<Words>) {
    held.refresh(open.as_deref());
    let want = held.holder().map(|holder| words.format(CHIP_WORD, &[("holder", holder)]));
    if chip.0 != want {
        chip.0 = want;
    }
}

/// **Ring each placement the held note's claim declares**, in the ink reserved for what a model
/// proposes.
fn draw_the_declared_writes(held: Res<DeclaredHold>, project: Option<Res<Project>>, open: Option<Res<OpenMap>>, mut gizmos: Gizmos) {
    if held.ids.is_empty() {
        return;
    }
    let (Some(project), Some(open)) = (project.as_deref(), open.as_deref()) else {
        return;
    };
    // **The proposal ink**, for `draw_the_follow_outline`'s reason: `Ink::suggest` is what this editor
    // already paints a model's suggestion, so the ring reads as a promise rather than as a change.
    let ink = crate::chrome::ink().suggest;
    for id in &held.ids {
        let Some(index) = open.map.placements.iter().position(|p| &p.id == id) else {
            continue;
        };
        // **The piece's own drawn box, measured the way every other ring measures it**, so this ring
        // and the follow's cannot disagree about where a piece is.
        let Some((centre, size)) = crate::editor::placement_bounds(project, open, index) else {
            continue;
        };
        gizmos.rect(
            Isometry3d::new(
                centre + Vec3::Y * RING_LIFT_M,
                Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            ),
            Vec2::new(size.x, size.z).max(Vec2::splat(RING_MIN_M)),
            ink,
        );
    }
}

/// The chip's root node, while one is drawn.
#[derive(Component, Default)]
pub struct HolderChipNode;

/// **The chip's box**: the pieces of it that are components and not widgets, each as the hand-built chip carried them. A mark of the view
/// `declared_hold`'s root node; the box's classes, its words and its place in the tree are the view's.
///
/// **Inside the compass's own rect**, centred in it: the chip is a child-sized thing standing where the compass already stands, so
/// `art_share_net`'s union is the compass's area and the art loses nothing it had. A chip placed beside the compass would cost its own
/// 24 px of art, which is the sum the issue's Proposal forbids (NS-25, #727).
#[derive(Component, Default)]
#[component(on_add = give_the_chip_its_box)]
struct ChipBox;

fn give_the_chip_its_box(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let pad = crate::chrome::space(crate::chrome::STEP_PAD);
    let inside = (crate::compass::SIZE - CHIP_SIZE_PX) * 0.5;
    world.commands().entity(entity).insert((
        HolderChipNode,
        crate::chrome::Floats,
        bevy_gooey::PlacedAt(UiRect { left: Val::Px(pad + inside), bottom: Val::Px(pad + inside), ..UiRect::all(Val::Auto) }),
        bevy_gooey::Sizing {
            width: Some(bevy_gooey::Extent::Px(CHIP_SIZE_PX)),
            height: Some(bevy_gooey::Extent::Px(CHIP_SIZE_PX)),
            ..default()
        },
        bevy_gooey::Shape { radius: Some(bevy_gooey::Radius::Full), ..default() },
        BackgroundColor(crate::chrome::ink().panel_bg.with_alpha(0.72)),
        GlobalZIndex(crate::style::metrics().z.compass),
    ));
}

/// **The chip's words**: in the ink reserved for what a model proposes, and never the pointer's target.
#[derive(Component, Default)]
#[component(on_add = ink_the_chip_words)]
struct ChipWords;

fn ink_the_chip_words(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((TextColor(crate::chrome::ink().suggest), bevy::picking::Pickable::IGNORE));
}

/// **Where the chip's view is mounted**: a node over the window that takes no room and no pointer, standing while a note is held.
#[derive(Component)]
struct ChipMount;

/// The view the chip is drawn from (`src/views/declared_hold.yaml`).
const CHIP_VIEW: &str = "declared_hold";

/// **Mount the chip's view while a note is held, and take it down when the lease goes.** Mounted from `Update` after the views are read
/// (`view_host::sync_views`), because a root spawned before any view is read is never built.
fn mount_the_chip(mut commands: Commands, chip: Res<HolderChip>, mounts: Query<Entity, With<ChipMount>>) {
    match (chip.words().is_some(), mounts.is_empty()) {
        (true, true) => {
            commands.spawn((
                ChipMount,
                ViewRoot { view: CHIP_VIEW.to_owned() },
                Node { position_type: PositionType::Absolute, width: percent(100.0), height: percent(100.0), ..default() },
                bevy::picking::Pickable::IGNORE,
            ));
        }
        (false, false) => {
            for mount in &mounts {
                commands.entity(mount).despawn();
            }
        }
        _ => {}
    }
}

/// **What the chip's view reads**: the sentence it says.
fn chip_state(chip: Res<HolderChip>) -> Value {
    json!({ "words": chip.words().unwrap_or_default() })
}

/// Registers the held note's ring and its chip.
pub struct DeclaredHoldPlugin;

impl Plugin for DeclaredHoldPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(REQUIRED_WORDS);
        app.view_mark::<ChipBox>("declared_hold_box").view_mark::<ChipWords>("declared_hold_words");
        app.add_view_source("declared_hold_chip", chip_state);
        app.init_resource::<DeclaredHold>()
            .init_resource::<HolderChip>()
            .add_systems(
                Update,
                (
                    follow_the_held_note,
                    draw_the_declared_writes.after(follow_the_held_note),
                    mount_the_chip.after(follow_the_held_note).after(crate::view_host::sync_views).before(ViewSet::Bind),
                )
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}
