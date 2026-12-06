//! **In-app help: the written guide, reachable from the editor** (UI-91, #257).
//!
//! `docs/guide/` is the guide, one page a subject. This module is the one list of what it holds — an id, a title and the file —
//! so three surfaces read it instead of each naming pages for itself:
//!
//! - **Help ▸ a page**: every page is a row of the Help menu ([`crate::menu_bar`], `AppVerb::GuidePage`).
//! - **A panel header's "?"**: the page that covers what the panel holds ([`page_for_panel`]), so the question a person has
//!   while looking at the panel is one click from its answer instead of a browser search.
//! - **The guide's own index** (`docs/guide/README.md`), which `the_panel_headers_link_their_guide_page` keeps in step.
//!
//! A page that is not in [`PAGES`] cannot be opened, and a heading no page names gets no "?"; the test fails on both, so the
//! catalog cannot go stale in either direction.
//!
//! # Why the button is gooey's `icon_button`
//!
//! The interface's own tests count every `Role::ButtonText` in the world (a question's two answers are the whole list), so a
//! panel header cannot hold a worded `button`. `icon_button` is a button with a picture and a tooltip and no `ButtonText`, which
//! is what a "?" is, and the glyph is in the editor's own atlas as `panel.help`. It is spawned as the heading row's own child, at its own size: a
//! view's mount fills its host, which made the "?" a wide box, so it is not a view. The heading row is a host widget (`view_widgets::help`).

use bevy::prelude::*;
use bevy_gooey::{Activate, IconSource, Tooltip, icon_button};

use crate::app_verbs::{AppVerb, open_link};
use crate::chrome::PanelGround;
use crate::words::{Word, Words, WordsAppExt as _};

/// One page of the written guide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuidePage {
    /// The page's id, as a settings file or a link names it (`building-maps`).
    pub id: &'static str,
    /// What the menu row and the tooltip say.
    pub title: &'static str,
    /// The file under `docs/guide/`.
    pub file: &'static str,
}

/// **The guide, in the order it reads.** `docs/guide/README.md` lists the same pages, in the same order, and
/// `the_panel_headers_link_their_guide_page` fails when the two disagree.
pub const PAGES: &[GuidePage] = &[
    GuidePage { id: "getting-started", title: "Getting started", file: "getting-started.md" },
    GuidePage { id: "building-maps", title: "Building maps", file: "building-maps.md" },
    GuidePage { id: "kits-and-labels", title: "Kits and labels", file: "kits-and-labels.md" },
    GuidePage { id: "agents", title: "Agents", file: "agents.md" },
    GuidePage { id: "your-game", title: "Your game", file: "your-game.md" },
    GuidePage { id: "keys", title: "Keys", file: "keys.md" },
    GuidePage { id: "data-files", title: "Data files", file: "data-files.md" },
    GuidePage { id: "behaviours", title: "Behaviours", file: "behaviours.md" },
    GuidePage { id: "scripts", title: "Scripts", file: "scripts.md" },
    GuidePage { id: "reload-contract", title: "The reload contract", file: "reload-contract.md" },
    GuidePage { id: "loop", title: "The development loop", file: "loop.md" },
];

/// **The page with this id**, if the guide has one.
pub fn page(id: &str) -> Option<&'static GuidePage> {
    PAGES.iter().find(|page| page.id == id)
}

/// **The address a page opens at**, built from [`crate::launcher::GUIDE_URL`] so the guide has one address to keep.
///
/// "Getting started guide" already opens that page elsewhere, and the editor's links have been one string for the whole
/// guide since UI-10: a second copy of the prefix here is two places to change when the repository moves. The page's own
/// file replaces the one the constant names.
pub fn url(page: &GuidePage) -> String {
    let published = crate::launcher::guide_dir_url();
    format!("{published}{}", page.file)
}

/// **The page that covers what a panel holds**, by the heading the panel draws (`INSPECTOR`, `PLACE`, `PIECES`, `RIGS`,
/// `COMPOSE`).
///
/// Three headings name a job rather than a door (`INSPECTOR` is the Map's, the Kit's and the Anim door's), and the job is what
/// the page is about, so the same answer serves all three.
pub fn page_for_panel(heading: &str) -> Option<&'static GuidePage> {
    let id = match heading {
        // The Map door: what is being placed, and where to look at what is there.
        "INSPECTOR" | "PLACE" => "building-maps",
        // The Kit door's panels and the rig bench's: pieces, groups and the clips they carry are one subject, which is
        // the page that walks kit → tile → composition → rig.
        "PIECES" | "TILES" | "CONTROLS" | "RIGS" | "COMPOSE" => "kits-and-labels",
        "AGENT" => "agents",
        _ => return None,
    };
    page(id)
}

/// **The "?" a panel header carries**: the page it opens.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelHelp {
    /// The page's id.
    pub page: &'static str,
}

/// The row a panel's heading and its "?" share.
#[derive(Component)]
pub struct PanelHeading;

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::words::ensure(app);
        app.require_words(&[GUIDE_TIP]);
        app.add_observer(on_panel_help_activate).add_systems(Update, (mark_the_panel_headings, give_the_view_headings_their_help));
    }
}

fn on_panel_help_activate(activate: On<Activate>, helps: Query<&PanelHelp>, mut commands: Commands) {
    let Ok(help) = helps.get(activate.entity) else { return };
    let Some(page) = page(help.page) else { return };
    let url = url(page);
    commands.queue(move |world: &mut World| open_link(world, &url));
}

/// **A heading the editor draws at the top of a panel is that panel's title row**, and gets the "?" beside it.
///
/// The heading is a `Text` whose words are the panel's own accessible label — `chrome::panel_root` was handed the same string —
/// so the panel is found by what it says rather than by a second list of ids in this module. A heading with no page is left
/// alone (`page_for_panel` is the one answer), and a row already marked is not marked twice.
fn mark_the_panel_headings(
    mut commands: Commands,
    atlas: Option<Res<crate::toolbar::ToolbarAtlas>>,
    panels: Query<(Entity, &AccessibleLabel, &Children), With<PanelGround>>,
    texts: Query<&Text>,
    parents: Query<&ChildOf>,
    rowed: Query<(), With<PanelHeading>>,
    words: Res<Words>,
) {
    let Some(atlas) = atlas else { return };
    let Some(index) = crate::icons::index(HELP_ICON) else { return };
    for (panel, name, children) in &panels {
        let Some(page) = page_for_panel(&name.0) else { continue };
        // The heading is the panel's child drawn in the panel's own words: `chrome::title` and
        // `chrome::list_heading_in` put it there, and `panel_root` was handed the same string as its
        // accessible label, so a panel is found by what it says rather than by a list of ids here.
        let Some((at, heading)) = children
            .iter()
            .enumerate()
            .find(|(_, child)| texts.get(*child).is_ok_and(|text| text.0 == name.0))
        else {
            continue;
        };
        if parents.get(heading).is_ok_and(|parent| rowed.get(parent.parent()).is_ok()) {
            continue;
        }
        // **The heading and its "?" are one row**, so the button sits beside the words rather than
        // inside the text run. The row takes the heading's place in the panel, which keeps the title
        // at the top of it.
        //
        // **The heading gives up the gap under itself, and that is the fix for its own centre line**
        // (#487). `chrome::title` carries `spaced(margin_bottom(STEP_ROW))` — 4 px of air between the
        // panel's name and the rows below it, which is right when the title stands alone in the
        // column. In a row aligned `Center` it is instead 4 px of box under the words with nothing
        // above them, so the *box* centres 2 px low and the words sit 2 px high of the pill the row
        // centred on the box. Measured on the capture's 2.4 and here at 1.0 and 1.6: the word at
        // 242.0 against its pill at 246.0 — a 4.5 px spread across three centres.
        //
        // The air is not deleted, it is moved to the row: the gap the column needed is still between
        // this row and what follows it, and the three things in the row now share one centre line
        // because none of them carries a margin of its own.
        let row = commands.spawn((PanelHeading, crate::view_widgets::help::heading_row(), bevy::picking::Pickable::IGNORE)).id();
        commands.entity(panel).insert_children(at, &[row]);
        // The heading keeps its `Spacing` bundle (`spaced` writes `Role::Sized` too), so the margin is
        // cleared on it rather than bundled a second time.
        commands.entity(heading).insert(bevy_gooey::Spacing { margin: crate::chrome::NO_MARGIN, padding: Default::default() });
        commands.entity(row).add_child(heading);
        spawn_the_help_button(&mut commands, row, page, &words, &atlas, index);
    }
}

/// **A heading row a view drew (`chrome_panel_heading`) gets its "?" the frame the editor's atlas is there.** The row holds the heading's words, and its page is the one
/// those words name (`page_for_panel`), as for a heading [`mark_the_panel_headings`] wraps. The button is the row's child and the view does not own it: a view
/// that held the heading and the button as its own children would put the button first, since gooey keeps a holder's other children before its own.
fn give_the_view_headings_their_help(
    mut commands: Commands,
    atlas: Option<Res<crate::toolbar::ToolbarAtlas>>,
    words: Res<Words>,
    rows: Query<(Entity, &Children), With<PanelHeading>>,
    texts: Query<&Text>,
    helps: Query<(), With<PanelHelp>>,
) {
    let Some(atlas) = atlas else { return };
    let Some(index) = crate::icons::index(HELP_ICON) else { return };
    for (row, kids) in &rows {
        if kids.iter().any(|kid| helps.contains(kid)) {
            continue;
        }
        let Some(page) = kids.iter().find_map(|kid| texts.get(kid).ok()).and_then(|text| page_for_panel(&text.0)) else { continue };
        spawn_the_help_button(&mut commands, row, page, &words, &atlas, index);
    }
}

/// **The "?" of a heading row**: gooey's icon button over the atlas, opening `page`, with the guide's words as its tooltip.
fn spawn_the_help_button(commands: &mut Commands, row: Entity, page: &GuidePage, words: &Words, atlas: &crate::toolbar::ToolbarAtlas, index: usize) {
    let tip = Tooltip { text: words.format(GUIDE_TIP, &[("title", page.title)]), shortcut: None };
    commands.entity(row).with_child((PanelHelp { page: page.id }, icon_button(IconSource::Atlas { image: atlas.image.clone(), layout: atlas.layout.clone(), index }, tip)));
}

/// The glyph a panel's "?" draws, from the editor's own atlas.
pub const HELP_ICON: &str = "panel.help";

/// The "?"'s tooltip: the guide page it opens, by its title.
const GUIDE_TIP: Word = Word("help.guide_tip(title)");

/// The Help menu's rows: the guide's pages first, then what the editor's own verbs offer.
pub fn menu_rows() -> Vec<AppVerb> {
    PAGES.iter().map(|page| AppVerb::GuidePage(page.id)).collect()
}
