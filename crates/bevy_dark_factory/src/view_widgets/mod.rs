//! **The editor's furniture, as widgets a view can name** (`docs/design/hot-chrome.md` C5, HC-09, #776).
//!
//! `chrome.rs` is the one place the editor's boxes, rows and texts are made, and a view is built from those same makers: each
//! `chrome::<fn>` that returns a bundle (or the entity commands of one, which are one bundle) is registered as `chrome_<fn>`,
//! with the arguments the function takes as the node's `props`. A function's colour arguments are `Ink` field names
//! (`InkName`) and not RGB, so a theme still moves them (`theme_ink`).
//!
//! **Not registered, with the reason:**
//!
//! - `spacing` returns a concrete component for a node that has a `Role` already; a view states a margin as a style rule.
//! - `held_box` has no call site outside `chrome.rs`: there is nothing to replace.
//! - `panel_root` spawns into a dock through `Frame`; its view form is `chrome_panel_root`, a panel's own box
//!   ([`crate::chrome::panel_bundle`]), and the dock a panel sits in is the `ViewRoot`'s parent (HC-10 moves each panel there).
//!
//! **Host widgets** (C5) are the other half of this module: a widget a view cannot say with the registry's catalogue, written in
//! Rust and kept small by `tests/the_host_widgets_stay_small.rs`. Each is a leaf or a wrapper, names why it exists
//! ([`HostReason`]) and stays under [`HOST_WIDGET_NODE_BUDGET`].

use bevy::ecs::system::EntityCommands;
use bevy::prelude::*;
use bevy_gooey::view::NoProps;
use bevy_gooey::{Sides, Space, ViewApp as _, ViewCall, ViewRegistry};
use serde::Deserialize;

use crate::chrome::{self, FieldWidth, Gap, text};
use crate::command_run::Chords;
use crate::keys::Live;

/// **The node a view is mounted in, when the mount takes a place in the layout** (Bevy's `Display` has no `contents`): a column that is never
/// squeezed, so the view's root, which is stretched across it, is laid out as it would be if it stood where the mount does. A mount that stands
/// only while its item is shown also carries [`bevy_gooey::Shown`], so it takes no gap in its band while the item is hidden.
pub fn mount_node() -> impl Bundle {
    bevy_gooey::column_with(0.0, bevy_gooey::RowLayout { shrink: Some(0.0), ..default() })
}

/// **The node a view is mounted in when the view covers its host**: gooey's placed node pinned at nought on every side, so it takes no room in the
/// host and lets the pointer through to what is under it.
pub fn cover_mount() -> impl Bundle {
    bevy_gooey::placed(UiRect::all(Val::Px(0.0)))
}

pub mod about;
pub mod anim;
pub mod badges;
pub mod compass;
pub mod design;
pub mod files;
pub mod help;
pub mod home;
pub mod kit;
pub mod map;
pub mod notes;
pub mod overlays;
pub mod pie;
pub mod project_page;
pub mod settings;
pub mod shell;
pub mod snip;
pub mod style_inspect;
pub mod terminal;
pub mod tiles;
pub mod tour;
pub mod world;

/// **Why a widget is written in Rust and not as a view** (C5): one of these closed reasons, or it is a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostReason {
    /// It draws what a node tree cannot: a curve, a texture, a meter's needle.
    Drawn,
    /// It reads input a node cannot: a drag over a canvas, a text caret.
    Input,
    /// It keeps a state one frame to the next that a view's patch would lose.
    State,
    /// The data it shows has no stable key, so a `for` cannot keep a row between frames.
    Unkeyed,
}

/// **The most nodes a host widget spawns**, counting its own: a leaf is 1 and a wrapper a few. A bigger one is a panel, and a
/// panel is a view (C5). `tests/the_host_widgets_stay_small.rs` counts each.
pub const HOST_WIDGET_NODE_BUDGET: usize = 12;

/// **The mount of a node that stands over the window at its edges**: gooey's `placed`, absolute, so it takes no room in the flow. The band that says the view is being
/// prepared (`loading_band.yaml`) is built in one.
pub fn placed_mount(inset: UiRect) -> impl Bundle {
    bevy_gooey::placed(inset)
}

/// **The mount of a block that stands in a column among its siblings**: gooey's column with the chrome's tight gap, which is what the hand-built block it replaces
/// was (the family crates' block in the Map's INSPECTOR, the Game UI preview panel). The view's root is its only child.
pub fn block_mount() -> impl Bundle {
    (bevy_gooey::column(0.0), chrome::Gap::Tight.class())
}

/// **The registry the editor builds views from**: gooey's catalogue, the furniture of `chrome.rs` and a verb per command.
pub fn register(app: &mut App) {
    {
        let mut registry = app.world_mut().get_resource_or_insert_with(ViewRegistry::gooey);
        furniture(&mut registry);
        // The About dialog's picture (`views/about.yaml`).
        about::register(&mut registry);
        // The project page's own host widgets and marks (HC-22, #789).
        project_page::register(&mut registry);
        // The Files workspace's trees (HC-33, #800).
        files::register(&mut registry);
        // The Map's host widgets (HC-19, #786).
        map::register(&mut registry);
        // The Tiles and Meshes tabs' own host widget (HC-21, #788).
        tiles::register(&mut registry);
        // The AGENT block's question pictures (`views/audit_view.yaml`).
        crate::audit_view::register(&mut registry);
        // The Projects home's host widgets and marks (HC-23, #790).
        home::register(&mut registry);
        // The rig bench's host widget and marks (HC-26, #793).
        anim::register(&mut registry);
        // The settings screen's tabs (HC-29, #796).
        settings::register(&mut registry);
        // The World and Sound panels' help button (HC-31, #798).
        world::register(&mut registry);
        // The navigation gizmo's arms and dots (HC-28, #795).
        compass::register(&mut registry);
        // The shell's mounts, marks and icon button (HC-27, #794).
        shell::register(&mut registry);
        // The Kit workspace's menu item and grid (HC-32, #799).
        kit::register(&mut registry);
        // The Design workspace's tree, page and card grid (HC-30, #797).
        design::register(&mut registry);
        // The terminal's grid (HC-35, #802).
        terminal::register(&mut registry);
    }
    // The light map section and the pool button, mounted from views (`light_overlay_section`, `ops_pool_section`).
    #[cfg(feature = "bevy_light_grid")]
    crate::light_overlay::register(app);
    #[cfg(feature = "bevy_lights")]
    crate::ops_pool::register(app);
    // **The words of modules that have no plugin of their own, or whose plugin a release does not add**, and the style inspector's view (development mode adds
    // the inspector, and every compiled view must find its sources).
    {
        use crate::words::WordsAppExt as _;
        crate::words::ensure(app);
        app.require_words(crate::anim_watch::REQUIRED_WORDS)
            .require_words(crate::build::REQUIRED_WORDS)
            .require_words(crate::chrome_files::REQUIRED_WORDS)
            .require_words(crate::family_host::REQUIRED_WORDS)
            .require_words(crate::notice::REQUIRED_WORDS);
        #[cfg(feature = "debugger")]
        app.require_words(crate::ops_brp::REQUIRED_WORDS);
        crate::style_inspect::register_the_view(app);
    }
    for command in crate::commands::all() {
        let verb = command_verb(command.id);
        app.add_view_verb(&verb, move |_: In<ViewCall>, mut chords: ResMut<Chords>, live: Res<Live>| {
            chords.queue(&command, *live);
            Ok(())
        });
    }
}

/// **A command's verb id**: `command_<id>` with the id's dots written `_` (`edit.undo` is `command_edit_undo`).
pub fn command_verb(id: &str) -> String {
    format!("{}{}", crate::view_host::COMMAND_VERB_PREFIX, id.replace('.', "_"))
}

/// A `chrome::Gap`, by name.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum GapName {
    Tight,
    Row,
    Group,
}

impl From<GapName> for Gap {
    fn from(name: GapName) -> Self {
        match name {
            GapName::Tight => Gap::Tight,
            GapName::Row => Gap::Row,
            GapName::Group => Gap::Group,
        }
    }
}

/// An `AlignItems`, by name.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AlignName {
    Start,
    End,
    #[default]
    Center,
    Stretch,
    Baseline,
}

impl From<AlignName> for AlignItems {
    fn from(name: AlignName) -> Self {
        match name {
            AlignName::Start => AlignItems::FlexStart,
            AlignName::End => AlignItems::FlexEnd,
            AlignName::Center => AlignItems::Center,
            AlignName::Stretch => AlignItems::Stretch,
            AlignName::Baseline => AlignItems::Baseline,
        }
    }
}

/// A `text::Role`, by name.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RoleName {
    Title,
    Tab,
    #[default]
    Body,
    Heading,
    Label,
    Control,
    Hint,
}

impl From<RoleName> for text::Role {
    fn from(name: RoleName) -> Self {
        match name {
            RoleName::Title => text::TITLE,
            RoleName::Tab => text::TAB,
            RoleName::Body => text::BODY,
            RoleName::Heading => text::HEADING,
            RoleName::Label => text::LABEL,
            RoleName::Control => text::CONTROL,
            RoleName::Hint => text::HINT,
        }
    }
}

/// **A colour of the editor's own ink, by the name of its field** (`chrome::Ink`): read when the node is built, and moved by the
/// theme afterwards like every other node that holds it.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InkName {
    #[default]
    Text,
    Dim,
    Accent,
    Key,
    Label,
    Danger,
    Muted,
    /// The ink of a piece that has been judged (`Ink::labeled`): a library row's id once a person or a model has answered for it.
    Labeled,
    /// The ink of a machine's proposal, a question and not an answer (`Ink::suggest`).
    Suggest,
    /// The ink of a label a model wrote and no person has confirmed (`Ink::unchecked`).
    Unchecked,
    RowBg,
    /// The fill of a chip or a row that is the one chosen (`Ink::row_selected`).
    RowSelected,
    PanelBg,
    /// The window's own chrome ground: the bar above the door strip, the band at its foot and the terminal's bar (`Ink::bar_bg`).
    BarBg,
    /// The hairline that ends any surface (`Ink::panel_edge`).
    PanelEdge,
    EdgeStrong,
    /// No colour at all: a transparent border or fill.
    Clear,
}

impl InkName {
    fn color(self) -> Color {
        let ink = chrome::ink();
        match self {
            InkName::Text => ink.text,
            InkName::Dim => ink.dim,
            InkName::Accent => ink.accent,
            InkName::Key => ink.key,
            InkName::Label => ink.label,
            InkName::Danger => ink.danger,
            InkName::Muted => ink.muted,
            InkName::Labeled => ink.labeled,
            InkName::Suggest => ink.suggest,
            InkName::Unchecked => ink.unchecked,
            InkName::RowBg => ink.row_bg,
            InkName::RowSelected => ink.row_selected,
            InkName::PanelBg => ink.panel_bg,
            InkName::BarBg => ink.bar_bg,
            InkName::PanelEdge => ink.panel_edge,
            InkName::EdgeStrong => ink.edge_strong,
            InkName::Clear => Color::NONE,
        }
    }
}

/// A `chrome::FieldWidth`, by name.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FieldWidthName {
    #[default]
    Hug,
    Fill,
    Number,
}

impl From<FieldWidthName> for FieldWidth {
    fn from(name: FieldWidthName) -> Self {
        match name {
            FieldWidthName::Hug => FieldWidth::Hug,
            FieldWidthName::Fill => FieldWidth::Fill,
            FieldWidthName::Number => FieldWidth::Number,
        }
    }
}

/// A `chrome::Side`, by name.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SideName {
    Left,
    Right,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextProps {
    #[serde(default)]
    ink: InkName,
    #[serde(default)]
    role: RoleName,
    /// How the text breaks its lines, when the text is to break them otherwise than the host's own text does; absent, the text keeps that.
    #[serde(default)]
    wrap: Option<WrapName>,
    /// The leading of wrapped prose, as a multiple of the font size, when it is not Bevy's 1.2.
    #[serde(default)]
    line_height: Option<f32>,
}

/// How a text breaks its lines: between words, or at a letter when one word is wider than its column (what `chrome::title` says, #692).
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrapName {
    #[default]
    Words,
    WordOrCharacter,
    /// One line, whatever its width: a label keeps its words together.
    NoWrap,
}

impl WrapName {
    fn layout(self) -> TextLayout {
        TextLayout::new(
            Justify::Left,
            match self {
                WrapName::Words => LineBreak::WordBoundary,
                WrapName::WordOrCharacter => LineBreak::WordOrCharacter,
                WrapName::NoWrap => LineBreak::NoWrap,
            },
        )
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpacedProps {
    #[serde(default)]
    ink: InkName,
    #[serde(default)]
    role: RoleName,
    #[serde(default)]
    margin: Sides<Space>,
    #[serde(default)]
    wrap: WrapName,
    /// The leading of wrapped prose, as a multiple of the font size, when it is not Bevy's 1.2.
    #[serde(default)]
    line_height: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RowProps {
    #[serde(default)]
    gap: Option<GapName>,
    #[serde(default)]
    margin: Sides<Space>,
    #[serde(default)]
    align: AlignName,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct GapProps {
    #[serde(default)]
    gap: Option<GapName>,
    #[serde(default)]
    align: AlignName,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GapCellProps {
    /// How wide the gap is, as a step of the skin's spacing scale.
    width: Space,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct EndRowProps {
    #[serde(default)]
    gap: Option<GapName>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectedProps {
    #[serde(default)]
    selected: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SmallBoxProps {
    class: String,
    #[serde(default)]
    border: Sides<f32>,
    #[serde(default)]
    edge: InkName,
    #[serde(default)]
    shrink: Option<f32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChipProps {
    #[serde(default)]
    role: RoleName,
    #[serde(default)]
    ink: InkName,
    #[serde(default = "chip_fill")]
    fill: InkName,
    #[serde(default = "chip_border")]
    border: InkName,
}

fn chip_fill() -> InkName {
    InkName::RowBg
}

fn chip_border() -> InkName {
    InkName::Muted
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextFieldProps {
    #[serde(default)]
    width: FieldWidthName,
    #[serde(default)]
    role: RoleName,
    #[serde(default)]
    ink: InkName,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RailProps {
    #[serde(default)]
    tint: InkName,
}

/// **A panel's width stated by the sheet's layout**, by the name of the metric: every left dock is `controls_w` wide and every right
/// one `list_w` (B-014), so a view that says which one it is follows the sheet and a person's edit of it.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WidthMetric {
    Controls,
    List,
}

impl WidthMetric {
    fn px(self) -> f32 {
        let layout = crate::style::metrics().layout;
        match self {
            WidthMetric::Controls => layout.controls_w,
            WidthMetric::List => layout.list_w,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPanelProps {
    side: SideName,
    #[serde(default)]
    width_px: Option<f32>,
    #[serde(default)]
    width_metric: Option<WidthMetric>,
    #[serde(default)]
    full_height: bool,
    #[serde(default)]
    hidden: bool,
}

/// **The props of `chrome_panel_root`**: which side, how wide (`width_px`, or `width_metric` to follow the sheet, and exactly one of them),
/// whether it takes the dock's height and whether it starts closed.
#[derive(Debug, Deserialize)]
#[serde(try_from = "RawPanelProps")]
struct PanelProps {
    side: SideName,
    width: PanelWidthSpec,
    full_height: bool,
    hidden: bool,
}

/// How a panel's width was stated.
#[derive(Clone, Copy, Debug)]
enum PanelWidthSpec {
    Px(f32),
    Metric(WidthMetric),
}

impl PanelWidthSpec {
    fn px(self) -> f32 {
        match self {
            PanelWidthSpec::Px(px) => px,
            PanelWidthSpec::Metric(metric) => metric.px(),
        }
    }
}

impl TryFrom<RawPanelProps> for PanelProps {
    type Error = String;

    fn try_from(raw: RawPanelProps) -> Result<Self, String> {
        let width = match (raw.width_px, raw.width_metric) {
            (Some(px), None) => PanelWidthSpec::Px(px),
            (None, Some(metric)) => PanelWidthSpec::Metric(metric),
            _ => return Err("a panel states its width by `width_px` or by `width_metric`, one of the two".to_owned()),
        };
        Ok(PanelProps { side: raw.side, width, full_height: raw.full_height, hidden: raw.hidden })
    }
}

/// **A text node**: its words in `ink` at `role`'s size, with whatever flow `flow` adds.
fn the_text(e: &mut EntityCommands, words: &str, props: &TextProps) {
    e.insert((Text::new(words.to_owned()), TextColor(props.ink.color()), chrome::typed(props.role.into())));
    if let Some(wrap) = props.wrap {
        e.insert(wrap.layout());
    }
    if let Some(factor) = props.line_height {
        e.insert(bevy::text::LineHeight::RelativeToFont(factor));
    }
}

/// **Every `chrome_<fn>` widget.**
fn furniture(r: &mut ViewRegistry) {
    r.text_widget("chrome_typed", |e, p: &TextProps, ctx| the_text(e, ctx.text(), p));
    r.text_widget("chrome_spaced", |e, p: &SpacedProps, ctx| {
        e.insert((Text::new(ctx.text().to_owned()), TextColor(p.ink.color()), chrome::typed(p.role.into())));
        if matches!(p.wrap, WrapName::WordOrCharacter) {
            e.insert(WrapName::WordOrCharacter.layout());
        }
        if let Some(factor) = p.line_height {
            e.insert(bevy::text::LineHeight::RelativeToFont(factor));
        }
        e.insert(chrome::spaced(p.margin));
    });
    r.text_widget("chrome_text_narrows", |e, p: &TextProps, ctx| {
        the_text(e, ctx.text(), p);
        e.insert(chrome::text_narrows());
    });
    r.text_widget("chrome_a_name_that_never_breaks_inside_a_word", |e, p: &TextProps, ctx| {
        the_text(e, ctx.text(), p);
        e.insert(chrome::a_name_that_never_breaks_inside_a_word());
    });
    r.text_widget("chrome_a_count_that_gives_way", |e, p: &TextProps, ctx| {
        the_text(e, ctx.text(), p);
        e.insert(chrome::a_count_that_gives_way());
    });
    r.text_widget("chrome_text_at_the_rows_end", |e, p: &TextProps, ctx| {
        the_text(e, ctx.text(), p);
        e.insert(chrome::text_at_the_rows_end());
    });
    r.text_widget("chrome_text_keeps_its_width", |e, p: &TextProps, ctx| {
        the_text(e, ctx.text(), p);
        e.insert(chrome::text_keeps_its_width());
    });
    r.text_widget("chrome_section", |e, _: &NoProps, ctx| {
        e.insert(chrome::section_bundle(ctx.text()));
    });
    r.text_widget("chrome_fill_text", |e, p: &TextProps, ctx| {
        e.insert(chrome::fill_text_bundle(ctx.text().to_owned(), p.ink.color(), p.role.into()));
    });
    r.text_widget("chrome_chip", |e, p: &ChipProps, ctx| {
        e.insert(chrome::chip_bundle(ctx.text(), p.fill.color(), p.border.color()));
        chrome::chip_words(e, p.role.into(), p.ink.color());
    });
    r.text_widget("chrome_text_field", |e, p: &TextFieldProps, ctx| {
        e.insert(chrome::text_field_box(p.width.into()));
        let (words, ink, role) = (ctx.text().to_owned(), p.ink.color(), p.role);
        e.with_children(|field| {
            field.spawn((Text::new(words), TextColor(ink), chrome::typed(role.into())));
        });
    });
    r.widget("chrome_spaced_row", |e, p: &RowProps, _| {
        e.insert(chrome::gapped_row_bundle(None, p.margin, p.align.into()));
    });
    r.widget("chrome_gapped_row", |e, p: &RowProps, _| {
        e.insert(chrome::gapped_row_bundle(p.gap.map(Gap::from), p.margin, p.align.into()));
    });
    r.widget("chrome_wrapping_row", |e, p: &RowProps, _| {
        e.insert(chrome::wrapping_row_bundle(p.gap.map(Gap::from), p.margin, p.align.into()));
    });
    r.widget("chrome_gap_cell", |e, p: &GapCellProps, _| {
        e.insert(chrome::gap_cell_bundle(chrome::space(p.width)));
    });
    r.widget("chrome_rigid_row", |e, p: &GapProps, _| {
        e.insert(chrome::rigid_row_bundle(p.gap.map(Gap::from), p.align.into()));
    });
    r.widget("chrome_end_row", |e, p: &EndRowProps, _| {
        e.insert(chrome::end_row_bundle(p.gap.map(Gap::from)));
    });
    r.widget("chrome_scroll_list", |e, _: &NoProps, _| {
        e.insert(chrome::scroll_list_bundle());
    });
    r.widget("chrome_small_box", |e, p: &SmallBoxProps, _| {
        e.insert((chrome::small_box(&p.class, p.border, p.edge.color(), p.shrink), BorderColor::all(p.edge.color())));
    });
    r.widget("chrome_list_row", |e, p: &SelectedProps, _| {
        e.insert(chrome::list_row_bundle());
        if p.selected {
            e.insert(bevy::ui::Selected);
        }
    });
    r.widget("chrome_quiet_row", |e, p: &SelectedProps, _| {
        e.insert(chrome::quiet_row_shape());
        if p.selected {
            e.insert(bevy::ui::Selected);
        }
    });
    r.widget("chrome_quiet_row_shape", |e, _: &NoProps, _| {
        e.insert(chrome::quiet_row_shape());
    });
    r.widget("chrome_clipped_one_line", |e, _: &NoProps, _| {
        e.insert(chrome::clipped_one_line());
    });
    r.widget("chrome_severity_rail", |e, p: &RailProps, _| {
        e.insert(chrome::severity_rail_bundle(p.tint.color()));
    });
    r.text_widget("chrome_panel_root", |e, p: &PanelProps, ctx| {
        let side = match p.side {
            SideName::Left => chrome::Side::Left,
            SideName::Right => chrome::Side::Right,
        };
        e.insert(chrome::panel_bundle(side, p.width.px(), p.full_height, ctx.text()));
        if p.hidden {
            e.insert(bevy_gooey::ShownFollow::closed());
        } else {
            e.insert(bevy_gooey::ShownFollow);
        }
    });
    // **A panel's heading and its "?"** (`help::give_the_view_headings_their_help`): the row the two share, with the heading's words in the node's `text`. A title
    // (the left docks') is `chrome::title`'s text with the gap under it moved to the row, which is what `help::mark_the_panel_headings` did to a hand-built one;
    // any other role (a right dock's `list_heading_in`) is a bare text.
    r.text_widget("chrome_panel_heading", |e, p: &TextProps, ctx| {
        e.insert((
            crate::help::PanelHeading,
            bevy_gooey::row_with(0.0, bevy_gooey::RowLayout { align: Some(AlignItems::Center), ..default() }),
            Gap::Tight.class(),
            Pickable::IGNORE,
            bevy_gooey::Spacing { margin: chrome::margin_bottom(chrome::STEP_ROW), padding: default() },
        ));
        let (words, ink, role, title) = (ctx.text().to_owned(), p.ink.color(), text::Role::from(p.role), matches!(p.role, RoleName::Title));
        e.with_children(|row| {
            if title {
                row.spawn((Text::new(words), TextLayout::new(Justify::Left, LineBreak::WordOrCharacter), TextColor(ink), chrome::typed(role), chrome::spaced(chrome::NO_MARGIN)));
            } else {
                row.spawn((Text::new(words), TextColor(ink), chrome::typed(role)));
            }
        });
    });
}
