//! **The project page's host widgets and marks** (HC-22, #789; `docs/design/hot-chrome.md` C4).
//!
//! The page, its dialogs and its workspace panel are views (`src/views/project_*.yaml`). What a view cannot say is here, and it is small:
//!
//! - **`project_page_picture`** is a map card's picture: a texture, which a node tree cannot hold. It is the card's box for it and nothing
//!   else; the picture itself is put on it by `project_page::attach_the_pictures` from the page's own cache, so a card with no picture
//!   spawns no box (`when: item.has_picture`) and the frame the page opens on mints no texture of its own. **It is the page panel's one host widget.**
//! - **`project_page_menu`** is a context menu's panel (`context_menu`, not in the catalogue's registry); its rows are the view's `menu_item`s.
//!   Each menu is a view of its own (`project_map_menu.yaml`, `project_kit_menu.yaml`), an overlay and not a part of the page's panel, so
//!   the panel holds one host widget and each overlay holds one.
//! - **`project_page_source_choice`** is the New map dialog's *Uses pieces from*: a `choice` whose options are the project's own kit
//!   combinations, which a prop cannot carry (a prop that holds words holds none: `view_host::TEXT_PROPS`). It is the dialog's one host widget.
//!
//! Every widget below is a leaf or wraps what its view gives it, and holds no words of its own: its text is the node's `text`.
//!
//! # The marks
//!
//! A unit mark is a component a node is given by naming it in `mark`. These put on a node the pieces of a card's or a row's box that are
//! components and not widgets (a layout, a role, `Pickable::IGNORE`), each as the bundle the hand-built card carried, so a card looks as it did.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::EntityCommands;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{ButtonVariant, Role, RowLayout, ViewRegistry, ViewSpawnCtx};

use super::HostReason;

/// Why this file's widgets are written in Rust (C4): a map card's picture is a texture.
pub const HOST_REASON: HostReason = HostReason::Drawn;

/// **A card that is a button**: a column of its lines, stretched a card wide (the width is the sheet's `.project-page-card`).
#[derive(Component, Default)]
#[component(on_add = lay_the_card_out)]
pub struct CardColumn;

fn lay_the_card_out(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(RowLayout { direction: Some(FlexDirection::Column), align: Some(AlignItems::Stretch), ..default() });
}

/// **A card that is not a button** (a map that will not read): a column, with `Role::Card` over the role its box was made with, because a
/// bundle cannot carry two.
#[derive(Component, Default)]
#[component(on_add = lay_the_plain_card_out)]
pub struct CardBox;

fn lay_the_plain_card_out(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((RowLayout { direction: Some(FlexDirection::Column), ..default() }, Role::Card));
}

/// **A kit's row wraps**, because three counted things do not fit the panel (#516): the badge drops to a second line.
#[derive(Component, Default)]
#[component(on_add = lay_the_kit_row_out)]
pub struct KitRowLayout;

fn lay_the_kit_row_out(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(RowLayout { align: Some(AlignItems::Center), wrap: Some(FlexWrap::Wrap), ..default() });
}

/// **A line of a card, which a margin from the sheet can reach**: `Spacing` is written on a node with a `Role`, and a bare text has none.
#[derive(Component, Default)]
#[component(on_add = give_the_sized_role)]
pub struct SizedLine;

fn give_the_sized_role(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Role::Sized);
}

/// **A line the card's own click goes through**: the text is never the target, the card is.
#[derive(Component, Default)]
#[component(on_add = ignore_the_pointer)]
pub struct NoPick;

fn ignore_the_pointer(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Pickable::IGNORE);
}

/// **A line of muted words**: the skin's `text_muted`, painted by `launcher::paint_the_quiet_lines`.
#[derive(Component, Default)]
#[component(on_add = mark_the_line_quiet)]
pub struct QuietLine;

fn mark_the_line_quiet(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(crate::launcher::Quiet);
}

/// **A text that breaks at a word, and at a letter only for a single word wider than its line** (#494, #535).
#[derive(Component, Default)]
#[component(on_add = break_at_a_word)]
pub struct WrapsAtAWord;

fn break_at_a_word(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(TextLayout::new(Justify::Left, LineBreak::WordOrCharacter));
}

/// **A badge: a label's words that wrap at a word.** Its role is `Role::Label`, as the hand-built badge's was, and the width cap is the sheet's.
#[derive(Component, Default)]
#[component(on_add = give_the_badge_its_role)]
pub struct BadgeLine;

fn give_the_badge_its_role(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert((Role::Label, TextLayout::new(Justify::Left, LineBreak::WordOrCharacter)));
}

/// **A button that is the screen's main action** (`ui::submit_button`): gooey's `ButtonVariant::Submit`.
#[derive(Component, Default)]
#[component(on_add = draw_as_submit)]
pub struct SubmitButton;

fn draw_as_submit(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(ButtonVariant::Submit);
}

/// **The words of a card or a row that is a button's box and not a `button`**: a `label` in gooey's `Role::ButtonText`, which the skin inks as a button's
/// label (a `label` is `(Text, Role::Label)`, so the role is the whole of the difference; the catalogue has no widget for it, bevy_gooey#41).
#[derive(Component, Default)]
#[component(on_add = ink_as_a_button_label)]
pub struct ButtonTextLine;

fn ink_as_a_button_label(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Role::ButtonText);
}

/// **The mount of the Project workspace's panel, in the left dock**: gooey's fill region (a column that grows into what the dock leaves and may
/// narrow to nothing), which is what the panel's own `full_height` asked of it.
pub fn dock_mount() -> impl Bundle {
    (bevy_gooey::fill_region(), Pickable::IGNORE)
}

/// **The mount of a block that stands in a panel's column**: gooey's column with no gap, so the view's own root keeps the gap it asks for.
pub fn inline_mount() -> impl Bundle {
    bevy_gooey::column(0.0)
}

/// **Where a label that follows a point of the screen is put**: gooey's placed node at `left`, `top` in logical pixels.
pub fn placed_at_point(left: f32, top: f32) -> impl Bundle {
    bevy_gooey::placed_at(left, top)
}

/// **The mount of a context-menu overlay**: gooey's placed node with no side pinned, which takes no room in the column it stands in; the menu's
/// panel inside it is absolute and hidden until it is opened.
pub fn menu_mount() -> impl Bundle {
    bevy_gooey::placed(UiRect::all(Val::Auto))
}

/// **Register this file's widgets and marks.**
pub fn register(r: &mut ViewRegistry) {
    r.mark::<CardColumn>("project_page_card_column")
        .mark::<CardBox>("project_page_card_box")
        .mark::<KitRowLayout>("project_page_kit_row_layout")
        .mark::<SizedLine>("project_page_sized")
        .mark::<NoPick>("project_page_no_pick")
        .mark::<QuietLine>("project_page_quiet")
        .mark::<WrapsAtAWord>("project_page_wraps")
        .mark::<BadgeLine>("project_page_badge")
        .mark::<SubmitButton>("project_page_submit")
        .mark::<ButtonTextLine>("project_page_button_text");
    r.widget("project_page_picture", |e, _: &NoProps, _| {
        // The picture's box with no picture on it yet: `image_box` draws a handle, and the page has not said which one.
        e.insert(super::home::thumb_box(Handle::default()));
        e.remove::<ImageNode>();
    });
    r.widget("project_page_menu", |e, _: &NoProps, _| {
        e.insert(bevy_gooey::context_menu(()));
    });
    r.text_widget("project_page_source_choice", source_choice);
}

/// **The *Uses pieces from* choice**: *Every kit* and then each combination `kits.yaml` declares, read from the page when the dialog opens.
fn source_choice(e: &mut EntityCommands, _: &NoProps, ctx: &ViewSpawnCtx) {
    let (id, label) = (e.id(), ctx.text().to_owned());
    e.commands().queue(move |world: &mut World| {
        let every = world.resource::<crate::words::Words>().text(crate::project_page::EVERY_KIT).to_owned();
        let bashes = world.get_resource::<crate::project_page::ProjectPage>().map(|page| page.catalog.bashes.clone()).unwrap_or_default();
        let options: Vec<String> = std::iter::once(every).chain(bashes).collect();
        if let Ok(mut node) = world.get_entity_mut(id) {
            node.insert(bevy_gooey::choice(label, options, 0));
        }
    });
}
