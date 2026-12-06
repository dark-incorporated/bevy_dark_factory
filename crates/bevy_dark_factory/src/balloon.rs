//! **The speech balloon of a dialogue preview, over the piece that says it** (#106).
//!
//! `dialogue <conversation> [options]` walks a conversation through `dialogue_preview`; the lines it
//! reports are kept here and drawn as one balloon above the placed piece that carries that
//! conversation (`family["bevy_speech_bubbles"]` is its name), so an author sees the words where the
//! speaker stands. A measurement kept for drawing: nothing is saved, and an empty preview draws nothing.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{ViewApp as _, ViewRoot, ViewSet};
use blueprint_model::map::Map;

use crate::editor::Placement;
use crate::project::OpenMap;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// Balloon width, logical pixels.
const WIDTH: f32 = 220.0;
/// How far above the piece's origin the balloon's tail points, metres.
const LIFT: f32 = 2.2;

/// The lines the last `dialogue` walk said, and where they are said.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct BalloonPreview {
    /// The id of the placed piece carrying the conversation; `None` anchors at the map's origin.
    pub speaker: Option<String>,
    /// `(speaker name, text)` in order said.
    pub lines: Vec<(String, String)>,
}

impl BalloonPreview {
    /// Read the `lines` of a `dialogue_preview` outcome's `after`, anchored to the piece in `map`
    /// that carries `conversation`.
    pub fn from_after(after: &serde_json::Value, map: Option<&Map>, conversation: &str) -> BalloonPreview {
        let lines = after["lines"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|x| (x["speaker"].as_str().unwrap_or("").to_owned(), x["text"].as_str().unwrap_or("").to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        BalloonPreview { speaker: map.and_then(|m| speaker_of(m, conversation)).map(str::to_owned), lines }
    }
}

impl BalloonPreview {
    /// The words of the balloon: one row per line, drawn through `words`.
    pub fn text_in(&self, words: &Words) -> String {
        self.lines.iter().map(|(who, said)| words.format(LINE, &[("speaker", who), ("text", said)])).collect::<Vec<_>>().join("\n")
    }

    /// The words of the balloon as the compiled words file says them: what a caller with no world reads.
    pub fn text(&self) -> String {
        self.text_in(crate::anim_view::compiled_words())
    }
}

/// The first placed piece whose `bevy_speech_bubbles` value is the conversation's name (a YAML scalar).
pub fn speaker_of<'a>(map: &'a Map, conversation: &str) -> Option<&'a str> {
    map.placements
        .iter()
        .find(|p| {
            p.family
                .get("bevy_speech_bubbles")
                .and_then(|v| blueprint_model::yaml::from_str::<String>(v, "bevy_speech_bubbles").ok())
                .is_some_and(|name| name == conversation)
        })
        .map(|p| p.id.as_str())
}

/// **The one balloon's box**, the root node of `src/views/balloon.yaml`: a `placed` node the view spawns while there are lines to say and
/// takes down when there are none. It stands over the art, so it carries [`crate::chrome::Floats`] (NS-25, #727) and the sheet's `z.balloon`
/// layer, said once here and not on every call that draws one.
#[derive(Component, Clone, Copy, Default)]
#[require(crate::chrome::Floats)]
#[component(on_add = stand_in_the_balloon_layer)]
pub struct Balloon;

fn stand_in_the_balloon_layer(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(GlobalZIndex(crate::style::metrics().z.balloon));
}

/// The view's id: `src/views/balloon.yaml`.
pub const VIEW: &str = "balloon";

/// `{speaker}: {text}`, one row of the balloon.
const LINE: Word = Word("balloon.line(speaker,text)");

/// **Where the balloon stands and what it says this frame**, or `None` when it is owed nothing.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct BalloonShown(pub Option<(Vec2, String)>);

/// **Decide where the balloon is, and whether**: above its speaker, following the camera. The balloon is owed when there are lines to say and a
/// place to say them; its `left` and `bottom` are what `place_the_balloon` writes into the node the view draws.
fn track_the_balloon(
    preview: Res<BalloonPreview>,
    open: Option<Res<OpenMap>>,
    ui_scale: Res<UiScale>,
    words: Res<Words>,
    camera: Option<Single<(&Camera, &GlobalTransform), With<crate::view::MainCamera>>>,
    placed: Query<(&Placement, &GlobalTransform)>,
    mut shown: ResMut<BalloonShown>,
) {
    let text = preview.text_in(&words);
    let anchor = camera.as_ref().zip(open.as_ref()).and_then(|(camera, open)| {
        let (cam, cam_tf) = **camera;
        let vp = cam.logical_viewport_size().filter(|s| s.x > 0.0 && s.y > 0.0)?;
        let base = preview
            .speaker
            .as_ref()
            .and_then(|id| placed.iter().find(|(p, _)| &p.0 == id).map(|(_, t)| t.translation()))
            .unwrap_or(Vec3::new(open.map.origin.0, open.map.origin.1, open.map.origin.2));
        let p = cam.world_to_viewport(cam_tf, base + Vec3::Y * LIFT).ok()?;
        Some((p / ui_scale.0, vp / ui_scale.0))
    });
    let want = match (anchor, text.is_empty()) {
        (Some((at, vp)), false) => {
            let left = (at.x - WIDTH * 0.5).clamp(0.0, (vp.x - WIDTH).max(0.0));
            let bottom = (vp.y - at.y).max(0.0);
            Some((Vec2::new(left, bottom), text))
        }
        _ => None,
    };
    if shown.0 != want {
        shown.0 = want;
    }
}

/// **Write the balloon's place into the node the view drew**, the frame it is drawn and whenever the camera moves it. A balloon is anchored
/// to a piece projected through the camera, not a panel: it is `placed` at its left and bottom edges.
fn place_the_balloon(shown: Res<BalloonShown>, mut balloons: Query<&mut bevy_gooey::PlacedAt, With<Balloon>>) {
    let Some((at, _)) = shown.0.as_ref() else { return };
    for mut spot in &mut balloons {
        if spot.0.left != Val::Px(at.x) || spot.0.bottom != Val::Px(at.y) {
            spot.0.left = Val::Px(at.x);
            spot.0.bottom = Val::Px(at.y);
        }
    }
}

/// What the balloon's view reads: whether it is owed, and its words.
fn balloon_state(shown: Res<BalloonShown>) -> serde_json::Value {
    match shown.0.as_ref() {
        Some((_, text)) => serde_json::json!({ "shown": true, "text": text }),
        None => serde_json::json!({ "shown": false, "text": "" }),
    }
}

/// Asks for the balloon's mount once the editor is entered; [`mount_the_balloon`] spawns it after the views are read.
#[derive(Resource)]
struct MountBalloon;

fn ask_for_the_balloon(mut commands: Commands) {
    commands.insert_resource(MountBalloon);
}

/// **Mount the balloon's view**, the frame after the editor is entered (gooey builds a `ViewRoot` the frame it is spawned, and a stepped editor
/// enters before any view is read). The mount covers the window and answers no pointer, and the balloon inside it is the view's own root, `placed` at its left and bottom.
fn mount_the_balloon(mut commands: Commands, pending: Option<Res<MountBalloon>>) {
    if pending.is_none() {
        return;
    }
    commands.spawn((
        ViewRoot { view: VIEW.to_owned() },
        crate::view_widgets::overlays::mount_from_bottom(),
        Name::new("balloon"),
        DespawnOnExit(crate::screen::Screen::Editor),
    ));
    commands.remove_resource::<MountBalloon>();
}

/// **The speech balloon of a dialogue preview**: its words, its view and the systems that keep it over its speaker.
pub struct BalloonPlugin;

impl Plugin for BalloonPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        app.require_words(&[LINE]);
        app.init_resource::<BalloonPreview>().init_resource::<BalloonShown>().view_mark::<Balloon>("balloon_root");
        app.add_view_source("balloon_state", balloon_state);
        app.add_systems(OnEnter(crate::screen::Screen::Editor), ask_for_the_balloon).add_systems(
            Update,
            (
                mount_the_balloon.after(crate::view_host::sync_views).before(ViewSet::Bind),
                // **Where the balloon stands is decided before the view reads it**, and written into the node after the view drew it, so a balloon is
                // placed the frame it appears. It is a `placed` node: gooey's skin reads its `PlacedAt` the same frame.
                track_the_balloon
                    .before(ViewSet::Bind)
                    .run_if(in_state(crate::screen::Screen::Editor))
                    .run_if(crate::workspace::Workspace::map_is_open)
                    .run_if(crate::editor::in_map_mode),
                place_the_balloon
                    .after(ViewSet::Bind)
                    .before(bevy_gooey::GooeySystems::Style)
                    .run_if(in_state(crate::screen::Screen::Editor))
                    .run_if(crate::workspace::Workspace::map_is_open)
                    .run_if(crate::editor::in_map_mode),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blueprint_model::map::Placed;

    fn placed(id: &str, convo: Option<&str>) -> Placed {
        let mut p = Placed { id: id.to_owned(), descriptor: "npc".to_owned(), ..Default::default() };
        if let Some(c) = convo {
            p.family.insert("bevy_speech_bubbles".to_owned(), format!("{c:?}"));
        }
        p
    }

    #[test]
    fn the_balloon_stands_over_the_piece_that_carries_the_conversation() {
        let map = Map { placements: vec![placed("a", None), placed("b", Some("hello")), placed("c", Some("bye"))], ..Map::default() };
        let after = serde_json::json!({"lines": [{"node": "n", "speaker": "Ann", "text": "Hi"}, {"node": "m", "speaker": "Bo", "text": "Yo"}]});
        let b = BalloonPreview::from_after(&after, Some(&map), "bye");
        assert_eq!(b.speaker.as_deref(), Some("c"));
        assert_eq!(b.text(), "Ann: Hi\nBo: Yo");
        assert_eq!(BalloonPreview::from_after(&after, Some(&map), "nobody").speaker, None);
    }
}
