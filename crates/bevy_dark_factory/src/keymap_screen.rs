//! **The keymap screen: every command with its shortcut, and a rebinding that refuses a clash** (UI-72, #250).
//!
//! Opened from the settings screen's *Keymap* button (and by [`OpenKeymap`]). One row per command of
//! [`crate::commands::all`]: its title and a `bevy_gooey` `binding` row that takes the next chord the
//! person presses. A search narrows the rows by title, id or chord.
//!
//! # A rebinding that clashes saves nothing
//!
//! A chord is **taken** when another command already answers to it where both can fire: the same context,
//! or either one live everywhere ([`overlaps`]). Binding a second command to `Ctrl+S` while Save has it
//! shows *"Ctrl+S is already Save"* on the screen, the row goes back to the chord it had, and **no file is
//! written**. The way through is the one the message names: rebind the other command first, or pick
//! another chord. Binding a command to the chord it already has, or to its default again, takes the key
//! out of the file.
//!
//! # Stored as `keymap`, per command
//!
//! A rebinding is one entry of the `keymap` table in the file being edited (`settings.yaml` or `editor.yaml`,
//! chosen as on the settings screen), keyed by the command's stable id (`file.save`), so it survives a
//! title being reworded. Per command the project's chord wins over the user's, which wins over the default.
//!
//! **The editor's key dispatcher follows the table** (UI-72b, #265): `keys::Live` carries the rebound
//! chords, so a rebound command answers to its new chord at once and no longer to the old one.

use std::collections::{BTreeMap, HashMap};

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::SystemParam;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use bevy_gooey::{Binding, BindingValue, Cancel, Shortcut, ValueChange, ViewApp as _, ViewCall, ViewRoot, ViewSet};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::commands::{self, Command};
use crate::keys::Context;
use crate::settings::{FileNews, Heard};
use crate::settings_screen::{Files, Layer, Scope, scopes};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// The view this screen is drawn from, by its file's stem.
const VIEW: &str = "keymap";

/// **The words the view draws through a `!Format`**, each with the arguments it is filled with (`tests/every_word_is_drawn_somewhere.rs` reads `!Word` in a
/// view and no other form).
const FORMAT_WORDS: &[Word] = &[Word("keymap.no_match(query)"), Word("keymap.modified(below)"), Word("keymap.reset(title)")];

/// **The words this module reads by name**: the options of the *Edit* choice, and the search field's hint, which a view names by a prop.
const PLAIN_WORDS: &[Word] = &[Word("keymap.scope_user"), Word("keymap.scope_project"), Word("keymap.search_hint")];

const SCOPE_USER: Word = Word("keymap.scope_user");
const SCOPE_PROJECT: Word = Word("keymap.scope_project");

/// Ask for the keymap screen.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct OpenKeymap;

/// The open screen's choices. It is on the mount of the screen's view.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct KeymapDialog {
    pub scope: Scope,
    pub query: String,
    /// A rebinding the screen refused, said at the top until the next one works.
    pub problem: Option<String>,
    /// Writes and refusals so far, so the rows are made again at once (a refused row goes back to its chord).
    pub touched: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    dialog: KeymapDialog,
    user: Layer,
    project: Layer,
    /// The words the rows were said in.
    words: u64,
    /// Development mode: a release lists no row for a chord nothing reads.
    dev: bool,
}

/// **What the view reads, and what a refused rebinding puts back**: the answer of `keymap_state`, and the chord each row shows now, by id.
#[derive(Resource, Default)]
struct Shown {
    snapshot: Option<Snapshot>,
    state: Json,
    chords: HashMap<String, Shortcut>,
}

/// **The chord a chord row shows**, which the source says: put on the row's `BindingValue` whenever it is inserted, so a refused rebinding, a hand edit of
/// the file and a Reset move the row where it stands.
#[derive(Component, Deserialize)]
#[component(on_insert = show_the_chord)]
#[serde(transparent)]
struct KeymapChord(Binding);

fn show_the_chord(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    let Some(&KeymapChord(chord)) = world.get::<KeymapChord>(entity) else { return };
    world.commands().entity(entity).insert(BindingValue(chord));
}

/// **The id of the command or fixed chord a chord row sets**, kept on the row so the change of its chord names what it rebinds.
#[derive(Component, Default, Deserialize)]
#[serde(transparent)]
struct KeymapCommand(String);

/// **Whether two commands can both fire on one chord**: they live in the same context, or either one is
/// live everywhere. (`Typing` is a suppressor, not a place a command lives.)
pub fn overlaps(a: Context, b: Context) -> bool {
    a == b || a == Context::Global || b == Context::Global
}

/// Every command with the chord it answers to now: its default, or the rebinding in `keymap`.
pub fn effective(keymap: &BTreeMap<String, Shortcut>) -> Vec<(Command, Shortcut)> {
    commands::all().into_iter().map(|c| (c, keymap.get(c.id).copied().unwrap_or(c.shortcut))).collect()
}

/// One command, or one of the editor's modal chords, that answers to a chord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taker {
    pub id: &'static str,
    pub title: &'static str,
}

/// **The fixed chords as `keymap` has them** ([`crate::chords::CHORDS`]): the palette's, the settings', the console's and
/// the profile's, the reports', the interface's size, the session's tabs, the shell's and the terminal's own. They answer
/// on every screen and in no tab, so each clashes with a command anywhere; a person rebinds one by its id, as a command.
pub fn fixed(keymap: &BTreeMap<String, Shortcut>) -> Vec<(Taker, Shortcut)> {
    crate::chords::CHORDS
        .iter()
        .map(|named| (Taker { id: named.id, title: named.title }, keymap.get(named.id).copied().unwrap_or_else(named.default)))
        .collect()
}

/// **What `id` is**: a command's or a fixed chord's title, its default chord, and where it is live.
fn rebindable(id: &str) -> Option<(&'static str, Shortcut, Context)> {
    match commands::by_id(id) {
        Some(command) => Some((command.title, command.shortcut, command.context)),
        None => crate::chords::by_id(id).map(|named| (named.title, (named.default)(), Context::Global)),
    }
}

/// **What already answers to `chord` where `id` would fire**, other than `id` itself.
pub fn taken_by(keymap: &BTreeMap<String, Shortcut>, id: &str, chord: Shortcut) -> Vec<Taker> {
    let Some((_, _, context)) = rebindable(id) else { return Vec::new() };
    let mut taken: Vec<Taker> = effective(keymap)
        .into_iter()
        .filter(|(c, now)| c.id != id && *now == chord && overlaps(c.context, context))
        .map(|(c, _)| Taker { id: c.id, title: c.title })
        .collect();
    taken.extend(fixed(keymap).into_iter().filter(|(taker, c)| taker.id != id && *c == chord).map(|(taker, _)| taker));
    taken.dedup();
    taken
}

/// The rebindings of both files as the editor lays them: the user's, then the project's over them.
fn resolved(user: &Layer, project: &Layer) -> BTreeMap<String, Shortcut> {
    let mut out = BTreeMap::new();
    for layer in [user, project] {
        if let Layer::Read(l) = layer {
            out.extend(l.keymap.iter().map(|(k, v)| (k.clone(), *v)));
        }
    }
    out
}

fn own_keymap(layer: &Layer) -> BTreeMap<String, Shortcut> {
    match layer {
        Layer::Read(l) => l.keymap.clone(),
        _ => BTreeMap::new(),
    }
}

/// **Rebinds `id` to `chord` in the file at `path`**, or takes the rebinding out with `None`, so the command
/// answers to what the layer below gives it: `below`, the chord a lower layer rebinds it to, else its
/// default. A chord another command has refuses and writes nothing, and so does a Reset that would hand a
/// command back a chord something else has taken since.
///
/// `settings` spells the chords the refusal quotes, through [`bevy_gooey::BindingSettings::chord`] — the same accessor
/// the dialog's rows and gooey's keycaps read (#553), so a refused chord is not named in one spelling here
/// and another on the row it was dragged from.
pub fn rebind(
    path: &std::path::Path,
    id: &str,
    chord: Option<Shortcut>,
    others: &BTreeMap<String, Shortcut>,
    below: Option<Shortcut>,
    settings: &bevy_gooey::BindingSettings,
) -> Result<(), String> {
    let Some((title, default, _)) = rebindable(id) else { return Err(format!("`{id}` is not a command or a fixed chord")) };
    let fallback = below.unwrap_or(default);
    let target = chord.unwrap_or(fallback);
    let clash = taken_by(others, id, target);
    if !clash.is_empty() {
        let who: Vec<String> = clash.iter().map(|c| format!("{} ({})", c.title, c.id)).collect();
        return Err(format!(
            "{} is already {}. Nothing was saved: rebind {} first, or choose another chord for {}.",
            settings.chord(target),
            who.join(" and "),
            if who.len() == 1 { "it" } else { "them" },
            title
        ));
    }
    crate::setting_catalogue::edit_layer(path, |layer| {
        // The chord the layer below already gives is no rebinding at all.
        if target == fallback {
            layer.keymap.remove(id);
        } else {
            layer.keymap.insert(id.to_owned(), target);
        }
        Ok(())
    })
}


#[derive(SystemParam)]
struct Writer<'w, 's> {
    dialog: Query<'w, 's, &'static mut KeymapDialog>,
    files: Files<'w>,
    /// Optional, like every resource a global observer's bundle holds: a closed door has none, and the writer then does nothing.
    words: Option<Res<'w, Words>>,
    /// How a refused chord is spelled (#553): the host's setting, as gooey's own keycaps read it. Optional
    /// because a headless harness with no `EditorUiPlugin` has no gooey plugin to insert it.
    settings: Option<Res<'w, bevy_gooey::BindingSettings>>,
}

impl Writer<'_, '_> {
    /// **Rebinds `id`, or takes its rebinding out**; whether the file took it. A refusal is said at the top and writes nothing.
    fn set(&mut self, id: &str, chord: Option<Shortcut>) -> bool {
        let (Ok(mut dialog), Some(words)) = (self.dialog.single_mut(), self.words.as_deref()) else { return false };
        let (user, project) = (Layer::of(self.files.user().as_ref()), Layer::of(self.files.project().as_ref()));
        // What every other command answers to: both layers, with the one being edited minus this command.
        let mut others = resolved(&user, &project);
        others.remove(id);
        // What the layer below the one being edited gives this command: the user's rebinding, for the project's file.
        let below = match dialog.scope {
            Scope::User => None,
            Scope::Project => own_keymap(&user).get(id).copied(),
        };
        let spelling = self.settings.as_deref().cloned().unwrap_or_else(crate::ui::editor_binding_settings);
        let outcome = match self.files.path(dialog.scope) {
            Some(path) => rebind(&path, id, chord, &others, below, &spelling),
            None => Err(words.text(crate::settings_screen::PROBLEM_NO_FILE).to_owned()),
        };
        let landed = outcome.is_ok();
        dialog.problem = outcome.err();
        dialog.touched += 1;
        landed
    }
}

pub struct KeymapScreenPlugin;

impl Plugin for KeymapScreenPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure(app);
        crate::project_index::ensure_outside(app);
        crate::view_host::ensure(app);
        app.require_words(FORMAT_WORDS).require_words(PLAIN_WORDS);
        app.init_resource::<Shown>();
        app.add_message::<OpenKeymap>()
            .add_observer(close_on_cancel)
            .add_observer(rebind_on_chord)
            .add_systems(Update, (open, refresh).chain().before(ViewSet::Bind));
        app.view_data_mark::<KeymapCommand>("keymap_command").view_data_mark::<KeymapChord>("keymap_chord");
        app.add_view_source("keymap_state", state_source);
        add_verbs(app);
    }
}

fn open(mut asks: MessageReader<OpenKeymap>, existing: Query<(), With<KeymapDialog>>, files: Files, mut commands: Commands) {
    if asks.read().count() == 0 || !existing.is_empty() {
        return;
    }
    let state = KeymapDialog { scope: scopes(&files).first().copied().unwrap_or_default(), ..default() };
    commands.spawn((ViewRoot { view: VIEW.to_owned() }, Name::new("keymap"), state, crate::project_page::dialog_mount()));
}

/// **Esc, or the pad's B, closes the screen**: the mount of the view the cancelled dialog is in leaves, as the dialog itself did.
fn close_on_cancel(cancel: On<Cancel>, parents: Query<&ChildOf>, dialogs: Query<(), With<KeymapDialog>>, mut keyboard: ResMut<ButtonInput<KeyCode>>, mut commands: Commands) {
    let Some(dialog) = std::iter::once(cancel.entity).chain(parents.iter_ancestors(cancel.entity)).find(|entity| dialogs.contains(*entity)) else { return };
    // **The `Esc` that closes this is this dialog's alone** (#286): taken, so the editor's
    // own `Esc` (back out, ask to leave) does not also read it in the same frame.
    crate::confirm::take(&mut keyboard, KeyCode::Escape);
    commands.entity(dialog).insert(bevy_gooey::Leave);
}

/// **A chord row took a chord**: rebind the command it names. A refusal puts the chord the row had back, because the source's answer does not change
/// and so would not move the row.
fn rebind_on_chord(change: On<ValueChange<Binding>>, commands_of_rows: Query<&KeymapCommand>, shown: Res<Shown>, mut writer: Writer, mut commands: Commands) {
    let Ok(KeymapCommand(id)) = commands_of_rows.get(change.source) else { return };
    let Binding::Chord(chosen) = change.value else { return };
    if !writer.set(id, Some(chosen))
        && let Some(had) = shown.chords.get(id)
    {
        commands.entity(change.source).insert(BindingValue(Binding::Chord(*had)));
    }
}

/// One row of the screen: a command, or a fixed chord, with the chord it answers to now and its default.
struct Row {
    id: &'static str,
    title: String,
    chord: Shortcut,
    default: Shortcut,
}

/// **What the rows are said in**: the words, development mode, and how the host spells a chord. One thing beside the files and the dialog `refresh` follows.
#[derive(SystemParam)]
struct Around<'w> {
    words: Res<'w, Words>,
    dev: Option<Res<'w, crate::dev_mode::DevMode>>,
    settings: Option<Res<'w, bevy_gooey::BindingSettings>>,
}

/// **Follow what the rows are made of**: the dialog, either file, the words, development mode.
fn refresh(mut news: FileNews, files: Files, around: Around, dialogs: Query<Ref<KeymapDialog>>, mut shown: ResMut<Shown>, mut heard: Local<Heard>) {
    let Around { words, dev, settings } = around;
    // **Read before the dialog is looked for**, so the cursor over the messages moves on while the screen is closed.
    let moved = news.moved(&mut heard, files.user().as_deref(), files.project().as_deref());
    let Ok(dialog) = dialogs.single() else {
        shown.snapshot = None;
        return;
    };
    if !moved.any() && !dialog.is_changed() && !words.is_changed() && shown.snapshot.is_some() {
        return;
    }
    let previous = shown.snapshot.as_ref().filter(|_| !dialog.is_changed());
    let snapshot = Snapshot {
        dialog: (*dialog).clone(),
        user: Layer::follow(files.user().as_ref(), previous.map(|s| &s.user), moved.user),
        project: Layer::follow(files.project().as_ref(), previous.map(|s| &s.project), moved.project),
        words: words.revision(),
        dev: dev.is_some(),
    };
    if shown.snapshot.as_ref() == Some(&snapshot) {
        return;
    }
    // **How this screen spells a chord** (#553): the host's setting, as gooey's own keycaps and its binding rows read it, so a row and the words
    // beside it cannot disagree about a key.
    let spelling = settings.as_deref().cloned().unwrap_or_else(crate::ui::editor_binding_settings);
    let (state, chords) = state_of(&words, &snapshot, &spelling, scopes(&files).len() > 1);
    shown.state = state;
    shown.chords = chords;
    shown.snapshot = Some(snapshot);
}

/// The answer of `keymap_state`.
fn state_source(shown: Res<Shown>) -> Json {
    shown.state.clone()
}

/// **The screen as data**: what `keymap_state` answers, and the chord each row shows, by id.
fn state_of(words: &Words, snapshot: &Snapshot, spelling: &bevy_gooey::BindingSettings, has_scopes: bool) -> (Json, HashMap<String, Shortcut>) {
    let dialog = &snapshot.dialog;
    let edited = match dialog.scope {
        Scope::User => &snapshot.user,
        Scope::Project => &snapshot.project,
    };
    let said = crate::settings_screen::problem_sentence(words, dialog.problem.as_deref(), edited);
    let now = resolved(&snapshot.user, &snapshot.project);
    let own = own_keymap(edited);
    let users = own_keymap(&snapshot.user);
    let query = dialog.query.to_lowercase();
    // **Every command, then every fixed chord** (`crate::chords`): one kind of row, found by the same words.
    let listed: Vec<Row> = effective(&now)
        .into_iter()
        .map(|(c, chord)| Row { id: c.id, title: commands::title_in(words, &c).to_owned(), chord, default: c.shortcut })
        .chain(crate::chords::CHORDS.iter().map(|named| Row {
            id: named.id,
            title: named.title.to_owned(),
            chord: now.get(named.id).copied().unwrap_or_else(named.default),
            default: (named.default)(),
        }))
        .filter(|row| snapshot.dev || !commands::is_dev_only(row.id))
        .filter(|row| {
            // **Both spellings find the row.** A search is a person typing what they read; the row draws the host's words (`Cmd+S`) and gooey's own
            // glyph spelling still has to find it for someone who met this key in another app's docs (`⌘S`).
            let spelled = spelling.chord(row.chord);
            let glyphs = row.chord.label();
            let hay = format!("{} {} {spelled} {glyphs}", row.title, row.id).to_lowercase();
            query.split_whitespace().all(|w| hay.contains(w))
        })
        .collect();
    let below = |row: &Row| match dialog.scope {
        Scope::User => row.default,
        Scope::Project => users.get(row.id).copied().unwrap_or(row.default),
    };
    let mut chords = HashMap::new();
    let mut rows = Vec::with_capacity(listed.len());
    for (slot, row) in listed.iter().enumerate() {
        let chord = match serde_json::to_value(Binding::Chord(row.chord)) {
            Ok(chord) => chord,
            Err(error) => {
                warn!("the keymap screen cannot say the chord of `{}`: {error}", row.id);
                continue;
            }
        };
        chords.insert(row.id.to_owned(), row.chord);
        rows.push(json!({
            "slot": slot.to_string(),
            "id": row.id,
            "title": row.title,
            "chord": chord,
            "is_modified": own.contains_key(row.id),
            "below": spelling.chord(below(row)),
        }));
    }
    let state = json!({
        "has_scopes": has_scopes,
        "scope_options": [words.text(SCOPE_USER), words.text(SCOPE_PROJECT)],
        "scope": dialog.scope.index(),
        "query": dialog.query.trim(),
        "problem": said,
        "has_rows": !rows.is_empty(),
        "is_empty": rows.is_empty(),
        "rows": rows,
    });
    (state, chords)
}

fn add_verbs(app: &mut App) {
    app.add_view_verb("keymap_scope", |call: In<ViewCall>, mut dialogs: Query<&mut KeymapDialog>| {
        let at = call.args.get("value").and_then(Json::as_u64).ok_or("the choice carried no place")?;
        if let Ok(mut dialog) = dialogs.single_mut() {
            dialog.scope = Scope::at(at);
            dialog.problem = None;
        }
        Ok(())
    });
    app.add_view_verb("keymap_search", |call: In<ViewCall>, mut dialogs: Query<&mut KeymapDialog>| {
        let query = call.args.get("value").and_then(Json::as_str).ok_or("the search carried no text")?;
        if let Ok(mut dialog) = dialogs.single_mut()
            && dialog.query != query
        {
            dialog.query = query.to_owned();
        }
        Ok(())
    });
    app.add_view_verb("keymap_reset", |call: In<ViewCall>, mut writer: Writer| {
        let id = call.args.get("id").and_then(Json::as_str).ok_or("the reset carried no command")?;
        writer.set(id, None);
        Ok(())
    });
    app.add_view_verb("keymap_close", |_: In<ViewCall>, dialogs: Query<Entity, With<KeymapDialog>>, mut commands: Commands| {
        for dialog in &dialogs {
            commands.entity(dialog).insert(bevy_gooey::Leave);
        }
        Ok(())
    });
}

/// Marker so a test can read the chord a row shows: the row's own state.
pub fn shown(world: &World, row: Entity) -> Option<Shortcut> {
    match world.get::<BindingValue>(row)?.0 {
        Binding::Chord(c) => Some(c),
        _ => None,
    }
}
