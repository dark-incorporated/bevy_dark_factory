//! **A family crate's own settings, as a panel** (UI-57, #243; reflected in UX-18, #746).
//!
//! `docs/ui/vision.md` §4 and §8 make the panels gooey widgets and the family crates the editor's data,
//! and this is the pair meeting: the settings of each crate the project lists, drawn from that crate's
//! own file and edited in place.
//!
//! # The crate owns its schema, and the panel draws it
//!
//! A project's `family.yaml` lists the family crates it uses; each one's settings are its own serde types
//! written as YAML in `<project>/family/<crate>.yaml` — the file `family_set` writes (`ops_family.rs`) and
//! a running game's copy of the plugin reads. `bevy_elements`' settings types are `Reflect`, with the
//! ranges the crate put on them (`bevy_elements#57`): [`EnvironmentSetup`], [`SurfaceSetup`] and
//! [`TerrainSetup`] are reflected resources, so the panel points `bevy_gooey::inspector` at them and
//! draws **every field they carry**, with the bounds and the doc comments the crate wrote. This editor
//! names none of those fields: a field the crate adds is a row in the next build that moves the pin, with
//! no change here.
//!
//! **The first cut mirrored twelve of them** in a hand-written reflected struct and a table from each to its
//! `family_set` dot-path (#243). Every field the mirror did not name — the snow, the wetness, the rocks, the
//! dust — was reachable only through the typed `family_set` line, and a new field needed an editor change
//! before anyone could see it. The mirror is gone; the family's rule is "configure, don't fork".
//!
//! # The file is the editor's truth, and `family_set` is the one writer
//!
//! [`FamilyRoot`] is one reflected resource the panel draws, with the function that puts the crate's file
//! into it. **The resource is the inspector's state, never the editor's truth**: it is rewritten from the
//! file's text whenever that changes, and read *back* only when gooey reports an edit. The edit becomes
//! `family_set` at the field's own reflect path (`snow.settle_days`, `clock.date.month`) — the file's
//! YAML value surgery, its refusal of a value the type will not read, its atomic write, its log line and its
//! inverse are unchanged, and a person's edit is one undo step.
//!
//! **Where the crate's types and the file disagree, the file wins.** The editor's file
//! ([`ElementsSettings`]) holds the crate's clock, place, climate, forced weather, snow, wetness, rocks and
//! dust; the setups also carry fields it does not (the erosion, the waves, the terrain's extent). Those rows
//! are drawn, because the crate's schema is the crate's, but `family_set` finds no such field in the file and
//! refuses the edit — `family_set`'s own words go to the status line — and the row goes back to the file's
//! value. Nothing is written that the file's reader would then refuse.
//!
//! # The hour is camera-style state, and everything else is an operation
//!
//! **Every setting but one is `family_set`**: one dispatch, one undo step, one log line, the file on disk.
//!
//! **The hour is a scrub** ([`ClockScrub`]), which is what the Environment panel's four hour buttons have
//! done since #98: turning the clock to look at dusk is not an edit to the project, so it writes no file
//! and leaves no undo step. It is also the one field whose *file* edits are walked rather than jumped
//! (#271): `bevy_elements` adapts the camera's exposure to the sky with a 1.5 s time constant
//! (`EXPOSURE_TAU_S`), so a file edit of the hour ramps there over a second and the sky is not at the new
//! hour in the next frame. A panel field that dispatched `family_set` would inherit that ramp, and the
//! acceptance for this issue is that the sky *follows within one frame*. A [`FamilyRoot`] names the one field
//! of its type that is a scrub ([`Scrub`]), so the rule stays the panel's and not the type's.
//!
//! **And the held hour is the hour this panel shows**, not the file's: while a scrub holds one, that is
//! the hour the sky is drawn at, so a field showing the file's noon beside a midnight sky would be the
//! panel disagreeing with the thing it edits. It also has to be, or the panel undoes its own edit: the hour
//! is written by a scrub, the file never changes, and a rebuild that read the hour out of the file would put
//! the file's hour back on the next frame.
//!
//! # Read when something changed, never once per frame
//!
//! The panel is derived from three facts — the open [`Project`] (which `family.yaml` names, and the root
//! its settings live under), [`FamilySettings`] (the text the watch last saw good), and the preview's
//! held [`ClockScrub`] for the hour — so it re-reads on a change in one of those and on nothing else.
//!
//! **The first cut did not.** It loaded `family.yaml`, read every `family/<crate>.yaml` and parsed its YAML
//! every frame, and it read from disk even when [`FamilySettings`] already held the text: sixty file
//! reads a second to be told what the panel was already showing (`#243` review). A settled panel now
//! costs one comparison, and the disk is the *fallback* for the first frames before the watch has polled
//! and for a file the crate's own type refused.
//!
//! # The read-only block follows its file
//!
//! A crate this build has no fields for is drawn as its settings text, which is one `Text` — and the
//! first cut wrote it once, at spawn, so a `family_set` line left the block showing the settings it had
//! before the edit. It carries its crate ([`FamilyFile`]) and is rewritten when the text changes, which
//! is the same rule the fields follow, one widget over.
//!
//! # A crate this build has no type for
//!
//! It gets a block that shows its file's YAML text and no fields: the editor will not invent a schema for
//! another crate's settings, and it will not draw an empty panel as if the crate had none. That is the
//! two-way street's own answer — a settings type that wants fields here needs `Reflect` in its own crate,
//! filed there (`consumer:bevy_dark_factory`), and a [`FamilyRoot`] added for it, rather than worked around.
//!
//! # A resource is in the world before it is targeted
//!
//! gooey builds an inspector's rows in the frame it is added and finds nothing to draw for a resource that
//! is not there yet. The crate inserts none of its setups, so `read_the_files` puts each into the world
//! (from the file) and only then does `mirror_the_blocks` spawn the inspector over it — the two are
//! chained, with the deferred writes applied between them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::reflect::ReflectComponent;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy::reflect::{GetPath, PartialReflect, ReflectRef};
use bevy_elements::{EnvironmentSetup, SurfaceSetup, TerrainSetup};
use bevy_gooey::{InspectTarget, Inspector, InspectorChange, ViewApp as _, ViewRoot, ViewSet};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editor::{EditorState, MapControlsPane};
use crate::environment::{ClockScrub, ElementsSettings};
use crate::family_host::FamilySettings;
use crate::project::Project;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words};

/// The crate whose settings this panel can build fields from: the one settings type this build holds.
pub const CRATE: &str = crate::environment::CRATE;

/// One hour is this many hours of the day, and the clock's hour is always inside `[0, 24)`.
const HOURS_IN_A_DAY: f64 = 24.0;

/// **The one field of a [`FamilyRoot`]'s type that is camera-style state**, not a write to the file.
///
/// `path` is the field's reflect path; `hold` is what an edit of it does to the preview, given the number
/// the person set. See the module note on the hour.
#[derive(Clone, Copy)]
pub struct Scrub {
    /// The field's reflect path from the root (`clock.hour`).
    pub path: &'static str,
    /// Holds the preview at the value, without touching the file.
    pub hold: fn(&mut World, f64),
}

/// **One reflected resource the panel draws for a crate**, and how the crate's file is put into it.
///
/// The panel knows nothing of the type's fields: it spawns gooey's inspector over [`target`](Self::target)
/// and gooey draws what reflection finds. A crate with a settings type adds one per resource its settings
/// are drawn from ([`FamilyRoots::add`]); the three of `bevy_elements` are added by [`FamilyPanelPlugin`].
#[derive(Clone, Copy)]
pub struct FamilyRoot {
    /// The crate whose block draws this resource, as `family.yaml` names it.
    pub krate: &'static str,
    /// The resource the inspector edits.
    pub target: InspectTarget,
    /// **Puts the crate's settings text into the resource**, inserting it when it is not in the world.
    /// Takes the hour a [`ClockScrub`] holds, if one does. An `Err` is a file the crate's type will not
    /// read, and the crate is then drawn as its file's text.
    pub fill: fn(text: &str, held_hour: Option<f64>, world: &mut World) -> Result<(), String>,
    /// The field that is a scrub rather than a write, if the type has one.
    pub scrub: Option<Scrub>,
}

impl FamilyRoot {
    /// The root of the resource `T` for `krate`.
    pub fn new<T: Resource + Reflect>(krate: &'static str, fill: fn(&str, Option<f64>, &mut World) -> Result<(), String>) -> Self {
        FamilyRoot { krate, target: InspectTarget::resource::<T>(), fill, scrub: None }
    }

    /// This root with a field that is a scrub.
    #[must_use]
    pub fn with_scrub(mut self, scrub: Scrub) -> Self {
        self.scrub = Some(scrub);
        self
    }
}

/// **Every reflected resource the panel draws**, per crate. A crate with none is drawn as its file's text.
#[derive(Resource, Default, Clone)]
pub struct FamilyRoots(Vec<FamilyRoot>);

impl FamilyRoots {
    /// Draws `root` in its crate's block.
    pub fn add(&mut self, root: FamilyRoot) {
        self.0.push(root);
    }

    /// The resources `krate`'s block draws, in the order they were added.
    pub fn of<'a>(&'a self, krate: &'a str) -> impl Iterator<Item = &'a FamilyRoot> {
        self.0.iter().filter(move |r| r.krate == krate)
    }

    /// The root an inspector over `target` belongs to; `None` for any other inspector (the pose's, say).
    fn of_target(&self, target: InspectTarget) -> Option<FamilyRoot> {
        self.0.iter().find(|r| r.target == target).copied()
    }
}

/// **Which family crates this project draws a block for**, and the settings text the last read saw.
///
/// A crate is offered when the project's `family.yaml` lists it, this build was compiled with it, and its
/// settings file is on disk. The list is what a person sees as blocks, and a test can read it without
/// hunting the screen.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct FamilyPanel {
    /// The crates with a block, in `family.yaml`'s order.
    crates: Vec<String>,
    /// The crates whose fields this build can draw; the others show their file's YAML text.
    fields: Vec<String>,
    /// The project root the list was read for, so another project re-reads.
    root: Option<PathBuf>,
    /// Each crate's settings text as last read, so a settled panel costs one comparison.
    text: BTreeMap<String, String>,
    /// **How many times this panel has gone to its files**: one per frame in which one of its inputs
    /// moved, and none in the frames between.
    ///
    /// A count of reads rather than of frames, on purpose. The first cut read `family.yaml` and every
    /// `family/<crate>.yaml` sixty times a second to be told what it already showed (`#243` review), and
    /// a number that only goes up on a read is the cheapest thing that can hold it to *"a settled panel
    /// reads nothing"* — `a_settled_panel_reads_nothing` is the test.
    reads: u64,
    /// **An edit the file refused**: the resources hold the person's value and the file does not, so the
    /// next frame reads the file into them again. Taken by the reader.
    refill: bool,
}

impl FamilyPanel {
    /// The crates the panel draws, in the project's own order.
    pub fn crates(&self) -> impl Iterator<Item = &str> {
        self.crates.iter().map(String::as_str)
    }

    /// Whether the panel draws `krate`'s fields (rather than its file's YAML text).
    pub fn has_fields(&self, krate: &str) -> bool {
        self.fields.iter().any(|c| c == krate)
    }

    /// The settings text the panel last read for `krate`, if it draws that crate.
    pub fn text_of(&self, krate: &str) -> Option<&str> {
        self.text.get(krate).map(String::as_str)
    }

    /// How many times the panel has read its files (see the field's note).
    pub fn reads(&self) -> u64 {
        self.reads
    }
}

/// **The block in the INSPECTOR panel**: a heading and, under it, the crate's fields or its file's YAML text. The mark of the block's node
/// (`src/views/family_panel.yaml`), set from the block the source says.
#[derive(Component, Debug, Clone, Deserialize)]
pub struct FamilyBlock {
    /// The crate the block draws.
    pub krate: String,
    /// Whether the block draws the crate's reflected fields (`true`) or its file's text (`false`), so a
    /// crate whose file stops reading, or starts to, is redrawn the other way.
    pub fields: bool,
}

/// **gooey's reflect inspector over one of a crate's settings resources.** An edit made in it arrives as
/// an `InspectorChange` on this entity.
#[derive(Component, Default)]
pub struct FamilyWidget;

/// **The node that becomes gooey's inspector over the `root`th of a crate's settings resources** (`FamilyRoots::of(krate)`, in the order they were added).
/// A view cannot name a resource, so the leaf is a node the view marks with the crate and the place, and the inspector is put on it the frame the mark lands:
/// the one host-side half of the panel, a single leaf, which draws what reflection finds and holds no words of its own.
#[derive(Component, Debug, Clone, Deserialize)]
#[component(on_add = become_the_inspector)]
pub struct FamilyInspector {
    /// The crate whose resource it draws.
    pub krate: String,
    /// The resource's place among the crate's.
    pub root: usize,
}

fn become_the_inspector(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(FamilyInspector { krate, root }) = world.get::<FamilyInspector>(entity).cloned() else { return };
    let Some(target) = world.get_resource::<FamilyRoots>().and_then(|roots| roots.of(&krate).nth(root).map(|r| r.target)) else {
        warn!("the panel has no resource number {root} for {krate}'s block");
        return;
    };
    world.commands().entity(entity).insert((FamilyWidget, Name::new(format!("family inspector {krate}")), bevy_gooey::inspector(target)));
}

/// **The settings file of a crate this build has no fields for, as it is shown**: one text under that
/// crate's heading, carrying the crate whose text it is.
#[derive(Component, Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FamilyFile {
    /// The crate the text is read from.
    pub krate: String,
}

/// The view the blocks are drawn from (`src/views/family_panel.yaml`).
const VIEW: &str = "family_panel";

/// What the panel says in Rust: the note an edit of the hour makes, and the one a field with no value makes.
const PREVIEW_AT: Word = Word("family_panel.preview_at(hour)");
const NO_VALUE: Word = Word("family_panel.no_value(path)");

pub struct FamilyPanelPlugin;

impl Plugin for FamilyPanelPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        // **Registered here too**, not only by `bevy_elements`' own plugin: gooey draws a resource it can
        // find in the type registry, and the panel must not depend on which plugin was added first.
        app.register_type::<EnvironmentSetup>()
            .register_type::<SurfaceSetup>()
            .register_type::<TerrainSetup>()
            .init_resource::<FamilyPanel>()
            .init_resource::<FamilyRoots>()
            .view_data_mark::<FamilyBlock>("family_panel_block")
            .view_data_mark::<FamilyInspector>("family_panel_inspector")
            .view_data_mark::<FamilyFile>("family_panel_file")
            .add_view_source("family_panel_state", blocks_source)
            .add_systems(Update, (read_the_files, mount_the_blocks).chain().after(crate::view_host::sync_views).before(ViewSet::Bind))
            .add_systems(Update, keep_the_blocks_last.after(ViewSet::Bind))
            .add_observer(an_edit_is_the_operation);
        let mut roots = app.world_mut().resource_mut::<FamilyRoots>();
        roots.add(
            FamilyRoot::new::<EnvironmentSetup>(CRATE, fill_environment)
                .with_scrub(Scrub { path: HOUR_PATH, hold: hold_the_hour }),
        );
        roots.add(FamilyRoot::new::<SurfaceSetup>(CRATE, fill_surface));
        roots.add(FamilyRoot::new::<TerrainSetup>(CRATE, fill_terrain));
    }
}

/// The reflect path of the clock's hour in [`EnvironmentSetup`].
const HOUR_PATH: &str = "clock.hour";

/// Puts `want` in the world, unless the world already holds exactly it: a settled panel writes nothing, so
/// gooey's rows are not rebuilt and no change tick moves for a value that did not.
fn put<T: Resource + Reflect>(world: &mut World, want: T) {
    if world.get_resource::<T>().is_some_and(|have| have.reflect_partial_eq(want.as_partial_reflect()) == Some(true)) {
        return;
    }
    world.insert_resource(want);
}

/// `bevy_elements`' sky and weather settings, from the file's clock, place, climate and forced weather.
/// The clock's hour is the preview's while a scrub holds one.
fn fill_environment(text: &str, held_hour: Option<f64>, world: &mut World) -> Result<(), String> {
    let settings = ElementsSettings::from_yaml(text)?;
    let mut clock = settings.clock;
    clock.hour = held_hour.filter(|h| h.is_finite()).unwrap_or(clock.hour).rem_euclid(HOURS_IN_A_DAY);
    put(
        world,
        EnvironmentSetup {
            clock,
            location: settings.location,
            climate: settings.climate,
            forced_weather: settings.forced_weather,
            ..EnvironmentSetup::default()
        },
    );
    Ok(())
}

/// `bevy_elements`' surface settings: the file's snow, wetness, rocks and dust, and the crate's own
/// defaults for what the file does not hold.
fn fill_surface(text: &str, _held_hour: Option<f64>, world: &mut World) -> Result<(), String> {
    let settings = ElementsSettings::from_yaml(text)?;
    put(
        world,
        SurfaceSetup {
            snow: settings.snow,
            wetness: settings.wetness,
            rocks: settings.rocks,
            dust: settings.dust,
            ..SurfaceSetup::default()
        },
    );
    Ok(())
}

/// `bevy_elements`' terrain setup: the file holds none of it, so it is the crate's own defaults, drawn so a
/// person sees what the crate lets a host configure.
fn fill_terrain(text: &str, _held_hour: Option<f64>, world: &mut World) -> Result<(), String> {
    ElementsSettings::from_yaml(text)?;
    put(world, TerrainSetup::default());
    Ok(())
}

/// Holds the preview's clock at `hour`: the scrub of [`EnvironmentSetup`]'s `clock.hour`.
fn hold_the_hour(world: &mut World, hour: f64) {
    if let Some(mut scrub) = world.get_resource_mut::<ClockScrub>() {
        scrub.set(hour);
    }
}

/// **`family.yaml`'s size and modification time.**
///
/// **A `stat` a frame, not a parse a frame** — the shape `project_config::refresh` uses for this same
/// file. A crate listed or taken out is a write to `family.yaml`, and the project configuration's
/// switches write it without touching [`Project`], so the panel has to watch the file itself or a crate
/// switched on would have no block until the next restart.
type Stamp = (std::time::SystemTime, u64);

/// **What the panel last saw of `family.yaml`.**
///
/// The inner `Option` is the file's own answer (`None` for a project that lists no crate at all, which is
/// an ordinary project rather than an error); the outer one is *"the panel has not looked yet"*, which has
/// to be a read even when the file is absent, or a project without the file would be read every frame.
type SeenListed = Option<Option<Stamp>>;

fn listed_stamp(root: &std::path::Path) -> Option<Stamp> {
    let meta = std::fs::metadata(blueprint_model::family::path_for_project(root)).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// **Which crates get a block, and what their resources hold**, read from the project's files.
///
/// # Read when an input moved, and never otherwise
///
/// The panel is derived from four facts: the [`Project`] (which `family.yaml` names, and the root the
/// settings live under), `family.yaml` itself (the switches write it without touching the project),
/// [`FamilySettings`] (the text the watch last took as good), and the preview's held [`ClockScrub`]
/// (the hour); and from the set of [`FamilyRoots`], which a crate adds to. A frame in which none of them
/// moved returns here on one `stat` and a few change ticks — the first cut loaded `family.yaml`, read every
/// `family/<crate>.yaml` and parsed its YAML on **every** frame, sixty times a second, to be told what the
/// panel already showed.
///
/// # The text, and where it comes from
///
/// [`FamilySettings`] first — that is the watch's job, so the panel and the preview read one text — and
/// the file **only when the host holds nothing for that crate** (`or_else`, which reads the disk lazily;
/// the first cut was `or`, which read every file every frame whether the host had the text or not). The
/// fallback is the first frames before the watch has polled, and a file the crate's own type refused at
/// launch — and a refused file stays refused, so the last text the crate would read is what is shown,
/// which is what a game would read too.
///
/// # The hour is the preview's, not the file's
///
/// While a [`ClockScrub`] holds an hour that is the hour the sky is drawn at, so it is the hour the
/// [`EnvironmentSetup`] shows — and it has to be, or the panel would undo its own edit one frame later by
/// refilling it from a file the hour never reaches.
fn read_the_files(
    project: Option<Res<Project>>,
    held: Option<Res<FamilySettings>>,
    scrub: Option<Res<ClockScrub>>,
    roots: Res<FamilyRoots>,
    mut panel: ResMut<FamilyPanel>,
    mut commands: Commands,
    mut seen: Local<SeenListed>,
) {
    let Some(project) = project else {
        if !panel.crates.is_empty() {
            *panel = FamilyPanel::default();
        }
        return;
    };
    let stamp = listed_stamp(&project.root);
    let moved = seen.as_ref() != Some(&stamp)
        || panel.root.as_deref() != Some(project.root.as_path())
        || panel.refill
        || roots.is_changed()
        || held.as_ref().is_some_and(|h| h.is_changed())
        || scrub.as_ref().is_some_and(|s| s.is_changed());
    if !moved {
        return;
    }
    *seen = Some(stamp);
    panel.reads = panel.reads.saturating_add(1);
    panel.refill = false;

    let built = crate::family_host::built();
    let listed = blueprint_model::family::Family::load(&project.root)
        .map(|f| f.active(&built).into_iter().map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    let settings_dir = blueprint_model::family::settings_dir(&project.root);
    let hour = scrub.as_ref().and_then(|s| s.0);
    let (mut crates, mut fields, mut text) = (Vec::new(), Vec::new(), BTreeMap::new());
    let mut to_fill: Vec<(String, String)> = Vec::new();
    for krate in listed {
        let from_host = held.as_ref().and_then(|h| h.text.get(&krate).cloned());
        let Some(settings_text) = from_host.or_else(|| std::fs::read_to_string(settings_dir.join(format!("{krate}.yaml"))).ok()) else {
            continue;
        };
        if roots.of(&krate).next().is_some() {
            to_fill.push((krate.clone(), settings_text.clone()));
            fields.push(krate.clone());
        }
        crates.push(krate.clone());
        text.insert(krate, settings_text);
    }
    // **The resources are filled at the next sync point**, before `mirror_the_blocks` spawns an inspector
    // over them. A crate whose file one of its roots cannot read is taken out of `fields` there, and is
    // drawn as its file's text.
    let roots_now = roots.clone();
    commands.queue(move |world: &mut World| {
        for (krate, settings_text) in to_fill {
            let filled = roots_now.of(&krate).all(|root| match (root.fill)(&settings_text, hour, world) {
                Ok(()) => true,
                Err(problem) => {
                    warn!("the panel cannot draw {krate}'s fields from its file: {problem}");
                    false
                }
            });
            if !filled {
                world.resource_mut::<FamilyPanel>().fields.retain(|c| *c != krate);
            }
        }
    });
    if panel.root.as_deref() == Some(project.root.as_path()) && panel.crates == crates && panel.text == text && panel.fields == fields {
        return;
    }
    panel.root = Some(project.root.clone());
    panel.crates = crates;
    panel.fields = fields;
    panel.text = text;
}

/// **What the view draws: a block per crate**, in the order the project lists them, each with its heading and either the crate's inspectors or its file.
///
/// A gooey inspector is a set of entities, and its number rows carry `TextHint`, which is how this editor's screens find "the one search box"
/// (`outliner.rs` says the same of its tree and its search field): a block is spawned only for a crate the project lists, and goes when the crate does.
///
/// **A block whose crate has no fields shows the settings text, and it follows its file.** It is one text ([`FamilyFile`]) under a heading that stays
/// put, because that is what a person is watching: the first cut wrote it once at spawn, so a `family_set` line left the block showing the settings from
/// before the edit. The view patches the text in place when it changes, and a settled panel writes nothing (`no_system_writes_every_frame.rs`).
///
/// **A block is kept by its crate and how it is drawn** (`key`): a crate whose file stops reading is drawn the other way, as its own block.
fn blocks_source(panel: Res<FamilyPanel>, roots: Res<FamilyRoots>) -> Value {
    let blocks: Vec<Value> = panel
        .crates()
        .map(|krate| {
            let fields = panel.has_fields(krate);
            let inspectors: Vec<Value> = if fields {
                roots.of(krate).enumerate().map(|(root, _)| json!({ "key": root, "inspector": { "krate": krate, "root": root } })).collect()
            } else {
                Vec::new()
            };
            json!({
                "key": format!("{krate}:{}", if fields { "fields" } else { "file" }),
                "heading": krate.to_uppercase(),
                "block": { "krate": krate, "fields": fields },
                "fields": fields,
                "inspectors": inspectors,
                "plain": !fields,
                "file": { "krate": krate },
                "text": panel.text_of(krate).unwrap_or_default(),
            })
        })
        .collect();
    json!({ "blocks": blocks })
}

/// **The mount of the blocks' view**, at the foot of the Map door's INSPECTOR.
#[derive(Component, Default)]
struct FamilyMount;

/// **The blocks' view is mounted at the end of the Map door's pane while the project lists a crate**, and goes when none is listed. At the end of the
/// panel, not above what is selected: the pose inspector and the outliner are about the piece in hand, which is what a person looked at first. A pane
/// that is spawned again takes its mount with it and is given another here.
fn mount_the_blocks(
    mut commands: Commands,
    panel: Res<FamilyPanel>,
    panes: Query<Entity, With<MapControlsPane>>,
    mounts: Query<(Entity, &ChildOf), With<FamilyMount>>,
) {
    let Ok(pane) = panes.single() else { return };
    let wanted = panel.crates().next().is_some();
    let mounted = mounts.iter().any(|(_, parent)| parent.parent() == pane);
    match (wanted, mounted) {
        (true, false) => {
            commands.spawn((ViewRoot { view: VIEW.to_owned() }, FamilyMount, Name::new("family blocks"), crate::view_widgets::block_mount(), ChildOf(pane)));
        }
        (false, true) => {
            for (mount, _) in &mounts {
                commands.entity(mount).despawn();
            }
        }
        _ => {}
    }
}

/// **The blocks stand last in the pane, whichever frame the pane's own sections were built in.** The mount is spawned before the views are bound, and a
/// pane that has no sections yet takes the mount as its first child: the sections the Map's view builds then follow it, and the blocks stand at the head of the
/// INSPECTOR instead of its foot. That is not only the wrong place: the COMPOSITIONS rows' names measure taller than they are laid out (a letter wide, a letter
/// a line), and what stands after the COMPOSITIONS covers that overhang, while a pane whose last section is the COMPOSITIONS scrolls over it, so the pane's
/// content was taller than main's (`the_map_inspector_is_as_tall_as_it_was.rs`). Taken to the end here once the view has built; a mount that already stands
/// last costs one comparison.
fn keep_the_blocks_last(mut commands: Commands, panes: Query<(Entity, &Children), With<MapControlsPane>>, mounts: Query<Entity, With<FamilyMount>>) {
    for (pane, children) in &panes {
        for mount in &mounts {
            if children.contains(&mount) && children.last() != Some(&mount) {
                commands.entity(pane).add_child(mount);
            }
        }
    }
}

/// **The value of the field at `path` of the resource `target` names**, as `f` reads it; `None` when the
/// resource is not in the world, is not reflected, or has no such field.
///
/// The lookup gooey's own `read` makes: a resource is an entity's component, found through the type
/// registry's `ReflectComponent`.
fn reflected_at<R>(world: &World, target: InspectTarget, path: &str, f: impl FnOnce(&dyn PartialReflect) -> Option<R>) -> Option<R> {
    let InspectTarget::Resource { type_id } = target else { return None };
    let registry = world.resource::<AppTypeRegistry>().read();
    let reflect = registry.get(type_id)?.data::<ReflectComponent>()?;
    let id = world.components().get_id(type_id)?;
    let entity = world.get_entity(world.resource_entities().get(id)?).ok()?;
    let value = reflect.reflect(entity)?;
    let field = value.reflect_path(format!(".{path}").as_str()).ok()?;
    f(field)
}

/// **The YAML text `family_set` is given for a reflected field**: a number with its point (`0.0`, never
/// `0`, so the file keeps the field's type), a toggle, or the name of a unit variant. `None` for anything
/// else, and for a number that is not finite — YAML has no value to put there.
fn yaml_of(value: &dyn PartialReflect) -> Option<String> {
    macro_rules! integers {
        ($($t:ty),*) => { $(if let Some(n) = value.try_downcast_ref::<$t>() { return Some(n.to_string()); })* };
    }
    if let Some(n) = value.try_downcast_ref::<f32>() {
        return n.is_finite().then(|| format!("{n:?}"));
    }
    if let Some(n) = value.try_downcast_ref::<f64>() {
        return n.is_finite().then(|| format!("{n:?}"));
    }
    if let Some(b) = value.try_downcast_ref::<bool>() {
        return Some(b.to_string());
    }
    integers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);
    match value.reflect_ref() {
        ReflectRef::Enum(e) if e.field_len() == 0 => Some(e.variant_name().to_owned()),
        _ => None,
    }
}

/// **A number the inspector holds at `path`**, for a scrub.
fn number_of(value: &dyn PartialReflect) -> Option<f64> {
    value.try_downcast_ref::<f64>().copied().or_else(|| value.try_downcast_ref::<f32>().map(|n| f64::from(*n)))
}

/// **An edit of a field is the write that owns that field**, exactly as the typed `family_set` line is.
///
/// gooey has already written the person's value into the resource and triggers this on the inspector, with
/// the field's reflect path. The path is the dot-path `family_set` takes: the crate's own field names, so the
/// panel holds no table of them. The hour (a root's [`Scrub`]) is camera-style state ([`ClockScrub`]); every
/// other field is `family_set`, whose outcome is one undo step and one log line. The settings text the
/// write produced is put into [`FamilySettings`] at once, so the preview is drawn at the new value in this
/// frame rather than waiting out the watch's poll — the same text the watch would have delivered, only sooner.
///
/// **An inspector that is not one of the panel's is none of its business**: the pose inspector's edits come
/// here too, and are left alone.
fn an_edit_is_the_operation(change: On<InspectorChange>, mut commands: Commands) {
    let (inspector, path) = (change.entity, change.path.clone());
    commands.queue(move |world: &mut World| write_the_edit(world, inspector, &path));
}

fn write_the_edit(world: &mut World, inspector: Entity, path: &str) {
    let Some(target) = world.get::<Inspector>(inspector).map(|i| i.target) else { return };
    let Some(root) = world.resource::<FamilyRoots>().of_target(target) else { return };
    if !world.contains_resource::<EditorState>() {
        return;
    }
    if let Some(scrub) = root.scrub.filter(|s| s.path == path) {
        let Some(hour) = reflected_at(world, target, path, number_of) else { return };
        (scrub.hold)(world, hour);
        let said = world.resource::<Words>().format(PREVIEW_AT, &[("hour", &format!("{hour:.2}"))]);
        if let Some(mut state) = world.get_resource_mut::<EditorState>() {
            state.status.note(said);
        }
        return;
    }
    let Some(value) = reflected_at(world, target, path, yaml_of) else {
        let said = world.resource::<Words>().format(NO_VALUE, &[("path", path)]);
        if let Some(mut state) = world.get_resource_mut::<EditorState>() {
            state.status.problem(said);
        }
        return;
    };
    let project = world.get_resource::<Project>().cloned();
    let mut ctx = crate::ops::Ctx {
        project,
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        ..crate::ops::Ctx::default()
    };
    let krate = root.krate;
    let params = serde_json::json!({ "crate": krate, "field": path, "value": value });
    match crate::ops::dispatch(&mut ctx, "family_set", &params) {
        Ok(crate::ops::Applied::Done { outcome, operation_id, .. }) => {
            if let Some(mut state) = world.get_resource_mut::<EditorState>() {
                state.status.note(outcome.summary.clone());
                state.record_logged(operation_id, outcome.summary, false);
            }
            // **The preview is drawn at the new value this frame.** The file is the truth and the watch
            // delivers it within a tenth of a second; the panel does not make a person wait for that.
            if let Some(root) = ctx.project.as_ref().map(|p| p.root.clone())
                && let Ok(text) = std::fs::read_to_string(blueprint_model::family::settings_dir(&root).join(format!("{krate}.yaml")))
                && let Some(mut settings) = world.get_resource_mut::<FamilySettings>()
            {
                settings.text.insert(krate.to_owned(), text);
            }
        }
        // **A refusal leaves the file as it was, so the resource goes back to the file** — a row that kept the
        // refused value would show a setting nothing holds.
        Ok(crate::ops::Applied::Refused(e)) | Err(e) => {
            if let Some(mut state) = world.get_resource_mut::<EditorState>() {
                state.status.problem(e.0);
            }
            world.resource_mut::<FamilyPanel>().refill = true;
        }
    }
}
