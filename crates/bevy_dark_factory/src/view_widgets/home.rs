//! **The Projects home's host widgets and marks** (HC-23, #790; `docs/design/hot-chrome.md` C4).
//!
//! The home's shell, its pages, its card menu and the new-project form are views (`src/views/launcher*.yaml`, `new_project.yaml`). What a view cannot say is
//! here, and it is small:
//!
//! - **`launcher_picture`** is a picture: a texture, which a node tree cannot hold. Its `kind` says which box it is: a card's or a news entry's thumbnail, the
//!   sidebar's splash or the welcome column's. It is the box and nothing else; a thumbnail's picture is put on it by `launcher::attach_the_pictures` from the
//!   home's own cache, so a card with no picture spawns no box (`when: item.has_picture`). **It is the home panel's one host widget.**
//! - The form's *Template* is gooey's `choice` with its options bound from a source, the card menu is gooey's `context_menu`, a card is `button_box_with`, a card's
//!   name is a `label` with the role `ButtonText` and the filter's hint is `text_input`'s `hint` (bevy_gooey#140): none of them is written here.
//!
//! Every widget below is a leaf or wraps what its view gives it, and holds no words of its own: its text is the node's `text`.
//!
//! # The marks
//!
//! A unit mark is a component a node is given by naming it in `mark`. These put on a node the pieces of the home that are components and not widgets: a
//! split's width and least widths, a page's place in the sidebar's choice, a card's press scale, a line's wrapping and its prose face.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::EntityCommands;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{Extent, Shown, Sizing, SplitFraction, SplitMin, TextFlow, ViewRegistry};
use serde::Deserialize;

use super::HostReason;
use crate::launcher::{HomeContent, HomePage, HomeTab, NavTab, NewsScroll, ProjectGrid, SidebarRoot, VersionLine};

/// Why this file's widgets are written in Rust (C4): a picture is a texture; the template choice's options are words.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **The mount of the home's and the page's window**: gooey's `screen`, a column the window's size, which the shell's view is built in.
pub fn shell_mount() -> impl Bundle {
    bevy_gooey::screen()
}

/// **The mount of a card menu's overlay**: gooey's placed node with no side pinned, which takes no room in the window it stands in.
pub fn menu_mount() -> impl Bundle {
    bevy_gooey::placed(UiRect::all(Val::Auto))
}

/// **A picture's box inside a card**: gooey's `image_box`, so it holds its room while the picture loads. A cropped picture is put over it:
/// `project_picture` chose the middle band that fits the box and put it on the `ImageNode`'s `rect`, and `image_box` alone would draw the whole image squeezed
/// into the box.
pub(crate) fn thumb_box(image: Handle<Image>) -> impl Bundle {
    (
        bevy_gooey::image_box(image, crate::launcher::THUMB),
        // **A picture is as wide as the card it stands in, and never wider** (#515). gooey's
        // `image_box` is a fixed size with `flex_shrink: 0.0` — right for a dialog, wrong for a card
        // a wrapping row can narrow: measured at the capture's window (2176 x 1406, `ui_scale` 2.4,
        // the page's panel 381 physical px), the card came out **282 px** wide and the picture
        // **384**, so the picture was drawn to `x=550` — **126 px past the card's right edge 424**.
        //
        // `max_width: 100%` caps the box at the card's content width, and `height: Auto` lets
        // Bevy's image measure give the height back at the picture's own shape, so the 16:9 band
        // `project_picture` cropped is drawn 16:9 rather than stretched. Measured on the same
        // window after this: the box is **236 x 133**, ending at `x=402` inside the card.
        Sizing { max_width: Some(Extent::Percent(100.0)), height: Some(Extent::Auto), ..default() },
    )
}

/// Which box a [`launcher_picture`](register) is.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PictureKind {
    /// A card's or a news entry's picture, put on by `launcher::attach_the_pictures`.
    Thumb,
    /// The splash at the sidebar's content width.
    SidebarSplash,
    /// The splash at the welcome column's scale.
    WelcomeSplash,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PictureProps {
    kind: PictureKind,
}

/// **Put the splash the home keeps on the node `e`**, drawn as `draw` says; nothing when the home has no splash (its view does not name the box then).
fn put_the_splash_on(e: &mut EntityCommands, name: &'static str, draw: fn(&mut EntityWorldMut, Handle<Image>, Vec2)) {
    let id = e.id();
    e.commands().queue(move |world: &mut World| {
        let Some((handle, size)) = world.get_resource::<crate::launcher::SplashArt>().and_then(|splash| splash.0.clone()) else { return };
        if let Ok(mut node) = world.get_entity_mut(id) {
            draw(&mut node, handle, size);
            node.insert(Name::new(name));
        }
    });
}

/// **The sidebar's split**: a fixed sidebar and a page, which takes what the terminal leaves.
///
/// `SplitMin` holds the sidebar at its width and the divider is not drawn (`launcher::hide_the_divider`): the sidebar is not a thing to resize. gooey's split is 100%
/// tall, and beside a docked pane that would push the pane off the bottom, so it is a filling split (G-88): the window wide, as tall as its content asks and growing into
/// what the pane leaves, with no least height.
#[derive(Component, Default)]
#[component(on_add = size_the_split)]
pub struct ShellSplit;

fn size_the_split(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((
        SplitFraction(0.0),
        SplitMin::new(crate::launcher::SIDEBAR_PX, crate::launcher::PAGE_MIN_PX),
        Sizing { width: Some(Extent::Percent(100.0)), height: Some(Extent::Auto), min_height: Some(Extent::Px(0.0)), ..default() },
        TextFlow { grow: Some(1.0), ..default() },
    ));
}

/// **The sidebar's surface**, which the page's sidebar and the home's share.
#[derive(Component, Default)]
#[component(on_add = be_the_sidebar)]
pub struct SidebarMark;

fn be_the_sidebar(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(SidebarRoot);
}

/// **The page's surface**, which a view of a page is mounted in, and which may be nothing tall.
#[derive(Component, Default)]
#[component(on_add = be_the_content)]
pub struct ContentMark;

fn be_the_content(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((HomeContent, Sizing { min_height: Some(Extent::Px(0.0)), ..default() }));
}

macro_rules! tab_mark {
    ($nav:ident, $nav_hook:ident, $page:ident, $page_hook:ident, $tab:expr) => {
        /// A sidebar row for one page.
        #[derive(Component, Default)]
        #[component(on_add = $nav_hook)]
        pub struct $nav;

        fn $nav_hook(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
            world.commands().entity(entity).insert(NavTab($tab));
        }

        /// One page of the home; only the sidebar's choice is shown.
        #[derive(Component, Default)]
        #[component(on_add = $page_hook)]
        pub struct $page;

        fn $page_hook(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
            world.commands().entity(entity).insert((HomePage($tab), Shown($tab == HomeTab::Projects)));
        }
    };
}

tab_mark!(NavProjects, be_the_projects_tab, PageProjects, be_the_projects_page, HomeTab::Projects);
tab_mark!(NavLearn, be_the_learn_tab, PageLearn, be_the_learn_page, HomeTab::Learn);
tab_mark!(NavNews, be_the_news_tab, PageNews, be_the_news_page, HomeTab::WhatsNew);

/// **The cards' scrolling box**: a group, so typing a project's first letters moves to it, as it does in a list (UI-R04, #334).
///
/// FOLLOW-OK: the cards are a grid of focusable buttons, not a list with a highlight of its own: gooey's focus navigation scrolls a focused card into view, and the
/// wheel scrolls the rest.
#[derive(Component, Default)]
#[component(on_add = be_the_grid)]
pub struct GridMark;

fn be_the_grid(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((ProjectGrid, bevy_gooey::TypeSelectGroup));
}

/// **The What's new page's scroll area** (`feedback-1793905912313`), so a test can find the box the page scrolls in.
///
/// FOLLOW-OK: the entries are focusable buttons in a column, not a list with a highlight of its own — gooey's focus navigation scrolls a focused entry into view and the
/// wheel scrolls the rest. There is no selection here for anything to follow: the page exists so its rows can be read to the end.
#[derive(Component, Default)]
#[component(on_add = be_the_news_scroll)]
pub struct NewsScrollMark;

fn be_the_news_scroll(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(NewsScroll);
}

/// **A sentence is read, so it is drawn in the proportional face** (#469) through its own `TextFace`, which gooey honours where it writes the role's face.
#[derive(Component, Default)]
#[component(on_add = be_prose)]
pub struct ProseLine;

fn be_prose(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().queue(move |world: &mut World| {
        let Some(face) = world.get_resource::<crate::prose::ProseFont>().map(crate::prose::face) else {
            warn!("a prose line was drawn with no prose face to read it in");
            return;
        };
        if let Ok(mut line) = world.get_entity_mut(entity) {
            line.insert((crate::prose::Prose, face));
        }
    });
}

/// **A text that breaks at a word**, left-aligned.
#[derive(Component, Default)]
#[component(on_add = break_at_words)]
pub struct BreaksAtWords;

fn break_at_words(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextLayout::new(Justify::Left, LineBreak::WordBoundary));
}

/// **A card is drawn a little smaller under the press** (UI-R04, #334), as gooey's own card cells are: a card here is a button holding a picture, not gooey's
/// `CardCell`, so it asks for the scale itself.
#[derive(Component, Default)]
#[component(on_add = shrink_under_the_press)]
pub struct CardPress;

fn shrink_under_the_press(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::PressScale(crate::launcher::CARD_PRESS_SCALE));
}

/// **The card menu's overlay**, which the cards name as theirs.
#[derive(Component, Default)]
#[component(on_add = be_the_card_menu)]
pub struct CardMenuMark;

fn be_the_card_menu(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::launcher::CardMenu);
}

/// **The version line**, which the updater's answer moves.
#[derive(Component, Default)]
#[component(on_add = be_the_version_line)]
pub struct VersionMark;

fn be_the_version_line(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(VersionLine);
}

/// **Register this file's widgets and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<ShellSplit>("launcher_split")
        .mark::<SidebarMark>("launcher_sidebar")
        .mark::<ContentMark>("launcher_content")
        .mark::<NavProjects>("launcher_tab_projects")
        .mark::<NavLearn>("launcher_tab_learn")
        .mark::<NavNews>("launcher_tab_news")
        .mark::<PageProjects>("launcher_page_projects")
        .mark::<PageLearn>("launcher_page_learn")
        .mark::<PageNews>("launcher_page_news")
        .mark::<GridMark>("launcher_grid")
        .mark::<NewsScrollMark>("launcher_news_scroll")
        .mark::<ProseLine>("launcher_prose")
        .mark::<BreaksAtWords>("launcher_breaks_at_words")
        .mark::<CardPress>("launcher_card_press")
        .mark::<CardMenuMark>("launcher_card_menu_root")
        .mark::<VersionMark>("launcher_version_line");
    r.widget("launcher_picture", |e, p: &PictureProps, _| match p.kind {
        PictureKind::Thumb => {
            // The picture's box with no picture on it yet: `image_box` draws a handle, and the home has not said which one.
            e.insert(thumb_box(Handle::default()));
            e.remove::<ImageNode>();
        }
        PictureKind::SidebarSplash => put_the_splash_on(e, "sidebar splash", |node, handle, _| {
            // **The box is the sidebar's content width**, not its outer width, and the height follows the art's own 256 x 80 so the picture is never stretched
            // (`feedback-1793905798698`).
            node.insert(bevy_gooey::image_box(handle, crate::launcher::sidebar_splash()));
        }),
        PictureKind::WelcomeSplash => put_the_splash_on(e, "welcome splash", |node, handle, size| {
            node.insert(bevy_gooey::aspect_image(handle, size.x * crate::launcher::WELCOME_SPLASH_SCALE, size.x / size.y));
        }),
    });
}
