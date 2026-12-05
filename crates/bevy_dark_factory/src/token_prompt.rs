//! **The vocabulary prompt** — one modal, two entry points, one code path.
//!
//! The tag block draws the project's whole vocabulary and every chip was a mouse target and nothing
//! else, so growing the vocabulary was a hand edit to `vocab.yaml` — the one file in the project
//! whose comments are content. This is the editor's half of [`blueprint_model::vocab::append_token`]:
//! a centred prompt asking for a name and a note, committing through the comment-preserving splice
//! and then re-reading the file so the running editor adopts the new token.
//!
//! # Two ways in, one code path
//!
//! - **Mouse:** a `+` chip on each of the four axis rows in the tag block opens the prompt with
//!   that axis preset.
//! - **Keyboard:** `Shift+T` (`Action::NewToken`) opens it with the axis on `kind`, cycled
//!   left/right.
//!
//! Both set [`TokenPrompt::open`] and nothing else; the keys system and the paint read the same
//! resource, so the two entries cannot drift into two behaviours.
//!
//! # The typing guard is the load-bearing half
//!
//! While the prompt is open, the Meshes tab's own key handlers must not act — or typing a name
//! containing `n` would rotate the mesh. [`TokenPrompt`] is named in `editor::not_typing` and its
//! mirror `sense_context`, the one list every field in this crate is added to, so the context reads
//! `Typing` and every tab verb stands down.
//!
//! # A refusal keeps you in the field
//!
//! `Enter` on the NOTE field commits; a refusal from `append_token` or `reload_vocab` sets
//! [`Draft::problem`] and keeps the prompt open with the text intact — the chooser's rule that a
//! refusal keeps you in the field. `Esc` closes without writing.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy_gooey::{ViewApp as _, ViewRoot};
use serde_json::{Value, json};

use crate::keys;
use crate::project::Project;
use crate::words::{Word, Words};

/// **The four axes the tag block draws.** `capabilities`, `edge` and `slot` are drawn by no UI and
/// stay hand-authored, which is why they are not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Kind,
    Effects,
    Look,
    Surfaces,
}

impl Axis {
    pub const ALL: [Axis; 4] = [Axis::Kind, Axis::Effects, Axis::Look, Axis::Surfaces];

    /// The heading the tag block uses, so the prompt and the block agree about what an axis is
    /// called.
    pub fn label(self) -> &'static str {
        match self {
            Axis::Kind => "KIND",
            Axis::Effects => "DOES",
            Axis::Look => "LOOKS",
            Axis::Surfaces => "OFFERS",
        }
    }

    /// The field name in `vocab.yaml` — what [`blueprint_model::vocab::append_token`] splices into.
    pub fn name(self) -> &'static str {
        match self {
            Axis::Kind => "kind",
            Axis::Effects => "effects",
            Axis::Look => "look",
            Axis::Surfaces => "surfaces",
        }
    }

    pub fn next(self) -> Axis {
        match self {
            Axis::Kind => Axis::Effects,
            Axis::Effects => Axis::Look,
            Axis::Look => Axis::Surfaces,
            Axis::Surfaces => Axis::Kind,
        }
    }

    pub fn prev(self) -> Axis {
        match self {
            Axis::Kind => Axis::Surfaces,
            Axis::Effects => Axis::Kind,
            Axis::Look => Axis::Effects,
            Axis::Surfaces => Axis::Look,
        }
    }
}

/// Which of the two fields the arrows are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Note,
}

/// What is being typed, before it is committed.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub axis: Axis,
    pub name: String,
    pub note: String,
    pub field: Field,
    /// A refusal from the last commit attempt, shown until the next keystroke. Never a substituted
    /// value — the text stays exactly as typed.
    pub problem: Option<String>,
}

/// The prompt's state. `open: None` is the normal state; the modal is hidden and the keys system
/// drains the stream, the `xseam` guard every field in this crate carries.
#[derive(Resource, Default)]
pub struct TokenPrompt {
    pub open: Option<Draft>,
}

/// Open the prompt on `axis`. The one entry point both the `+` chip and `Shift+T` call.
pub fn open(prompt: &mut TokenPrompt, axis: Axis) {
    prompt.open = Some(Draft {
        axis,
        name: String::new(),
        note: String::new(),
        field: Field::Name,
        problem: None,
    });
}

// ---------------------------------------------------------------------------------------------
// The modal
// ---------------------------------------------------------------------------------------------

/// **The words of the dialog the view does not name**: the three lines that are the draft. The title and the hint are `!Word`s of
/// `src/views/token_prompt.yaml`; these are filled from the draft and so are named here.
const AXIS_LINE: Word = Word("token_prompt.axis_line(axis)");
const NAME_LINE: Word = Word("token_prompt.name_line(text,caret)");
/// The status line that says a token was added: what the chip appearing in the detail list is the repaint of.
const ADDED_NOTE: Word = Word("token_prompt.added(name,axis)");
const NOTE_LINE: Word = Word("token_prompt.note_line(text,caret)");

/// The words this module draws through Rust.
const REQUIRED_WORDS: &[Word] = &[AXIS_LINE, NAME_LINE, NOTE_LINE, ADDED_NOTE];

/// The view the prompt is drawn from, `src/views/token_prompt.yaml`.
const PROMPT_VIEW: &str = "token_prompt";

/// The caret a field that has the keyboard shows after its text.
const CARET: &str = "_";

/// The mount of the dialog's view while the prompt is open: gooey's `dialog`, mounted when the prompt opens and taken down when it closes
/// (UI-40, #234).
#[derive(Component)]
struct TokenPromptRoot;

/// **The dialog's scrim stands at the sheet's `z.modal`**, in front of every panel (gooey's own is 100, behind the editor's panels' overlays).
#[derive(Component, Default)]
#[component(on_add = stand_at_modal_height)]
struct Scrim;

fn stand_at_modal_height(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(GlobalZIndex(crate::style::metrics().z.modal));
}

/// **The card carries `Hovered`**, so "is the pointer over UI" still answers yes over an open dialog; without it, scrolling on a visible prompt
/// zoomed the world behind it.
#[derive(Component, Default)]
#[component(on_add = answer_hovered)]
struct Card;

fn answer_hovered(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Hovered::default());
}

/// **`token_prompt_state`**: the three lines of the dialog that are the draft as it stands, and the refusal under them.
fn prompt_state(prompt: Option<Res<TokenPrompt>>, words: Res<Words>) -> Value {
    let Some(draft) = prompt.as_deref().and_then(|prompt| prompt.open.as_ref()) else {
        return json!({"axis": "", "name": "", "note": "", "problem": ""});
    };
    let caret = |field: Field| if draft.field == field { CARET } else { "" };
    json!({
        "axis": words.format(AXIS_LINE, &[("axis", draft.axis.label())]),
        "name": words.format(NAME_LINE, &[("text", draft.name.as_str()), ("caret", caret(Field::Name))]),
        "note": words.format(NOTE_LINE, &[("text", draft.note.as_str()), ("caret", caret(Field::Note))]),
        "problem": draft.problem.clone().unwrap_or_default(),
    })
}

/// **One dialog while the prompt is open, none otherwise**; its lines are the view's, read from [`prompt_state`]. Guarded, because it runs every
/// frame. The view is mounted here, in `Update` after the views are read: a root spawned while the definitions are empty is refused.
///
/// What stays the editor's own is what made it a question rather than a floating box:
///
/// - **The scrim eats the click.** A click reaching the map underneath and placing a piece nobody asked for, in the one moment the keyboard is
///   captured, is precisely the bug the typing guard (`editor::not_typing`) exists to prevent, and gooey's scrim is pickable.
/// - **The card carries `Hovered`** ([`Card`]), so "is the pointer over UI" still answers yes over an open dialog.
/// - **The z-order is the sheet's `z.modal`** ([`Scrim`]), in front of every panel.
///
/// The keys are not gooey's: this editor owns the arrows, `Enter` and `Esc` ([`token_keys`]), and gooey's `Cancel` on `Esc` is not observed.
fn mount_the_prompt(mut commands: Commands, prompt: Res<TokenPrompt>, standing: Query<Entity, With<TokenPromptRoot>>) {
    if prompt.open.is_none() {
        for entity in &standing {
            commands.entity(entity).try_despawn();
        }
    } else if standing.is_empty() {
        commands.spawn((ViewRoot { view: PROMPT_VIEW.to_owned() }, TokenPromptRoot, crate::project_page::dialog_mount()));
    }
}

/// **Register the prompt's marks, its source and its words.** Added by the editor whether or not the prompt's keys are, because the view is
/// compiled with the rest and every compiled view must find its marks and sources.
fn register_the_view(app: &mut App) {
    use crate::view_host::ViewHostAppExt as _;
    use crate::words::WordsAppExt as _;
    app.view_mark::<Scrim>("token_prompt_scrim").view_mark::<Card>("token_prompt_card");
    app.add_view_source("token_prompt_state", prompt_state);
    app.require_words(REQUIRED_WORDS);
}

/// The registration of [`register_the_view`], once, from whichever plugin comes first.
pub struct TokenPromptViewPlugin;

impl Plugin for TokenPromptViewPlugin {
    fn build(&self, app: &mut App) {
        register_the_view(app);
    }
}

/// **Add [`TokenPromptViewPlugin`] once.**
pub fn ensure_the_view(app: &mut App) {
    if !app.is_plugin_added::<TokenPromptViewPlugin>() {
        app.add_plugins(TokenPromptViewPlugin);
    }
}

// ---------------------------------------------------------------------------------------------
// The keys
// ---------------------------------------------------------------------------------------------

/// **The keystrokes of the prompt.**
///
/// `Phase::Text`, and it drains the stream when the prompt is shut — the `xseam` guard every field
/// in this crate carries, so the `Shift+T` that opens the prompt cannot become its first character.
///
/// `Enter` on the NOTE field commits: `append_token`, then `Project::reload_vocab`, then close. A
/// refusal from either sets `Draft::problem` and keeps the prompt open with the text intact. `Esc`
/// closes without writing. Left/right cycle the axis; up/down move between the fields.
fn token_keys(
    mut events: MessageReader<KeyboardInput>,
    mut prompt: ResMut<TokenPrompt>,
    mut project: ResMut<Project>,
    mut state: ResMut<crate::tiles::ImportState>,
    words: Res<Words>,
) {
    if prompt.open.is_none() {
        events.clear();
        return;
    }
    for event in events.read() {
        if !event.state.is_pressed() {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                // **Enter on the NOTE field commits.** On the NAME field it moves down, the same
                // shape the chooser's settings use — a commit that also moved would be the same
                // key doing two jobs.
                let Some(draft) = prompt.open.clone() else {
                    return;
                };
                if draft.field != Field::Note {
                    if let Some(d) = prompt.open.as_mut() {
                        d.field = Field::Note;
                    }
                    return;
                }
                let name = draft.name.trim().to_owned();
                let note = draft.note.trim().to_owned();
                // **The addition is the `vocab_add_token` operation** (E-002, #129 slice 11), the one an
                // agent calls: its refusals are the draft's problem, the text stays as typed.
                match crate::editor::add_vocab_token(&mut project, draft.axis.name(), &name, &note) {
                    Ok(_) => {
                        // **The status write is the repaint.** `rebuild_detail` is gated on
                        // `resource_changed::<ImportState>`, and `state.status` is a field of
                        // it — so this one line is what makes the new chip appear.
                        state.status.note(words.format(ADDED_NOTE, &[("name", name.as_str()), ("axis", draft.axis.label())]));
                        prompt.open = None;
                    }
                    Err(e) => {
                        if let Some(d) = prompt.open.as_mut() {
                            d.problem = Some(e);
                        }
                    }
                }
            }
            Key::Escape => {
                prompt.open = None;
            }
            Key::Backspace => {
                if let Some(d) = prompt.open.as_mut() {
                    match d.field {
                        Field::Name => {
                            d.name.pop();
                        }
                        Field::Note => {
                            d.note.pop();
                        }
                    }
                }
            }
            Key::ArrowLeft => {
                if let Some(d) = prompt.open.as_mut() {
                    d.axis = d.axis.prev();
                }
            }
            Key::ArrowRight => {
                if let Some(d) = prompt.open.as_mut() {
                    d.axis = d.axis.next();
                }
            }
            Key::ArrowUp => {
                if let Some(d) = prompt.open.as_mut() {
                    d.field = Field::Name;
                }
            }
            Key::ArrowDown => {
                if let Some(d) = prompt.open.as_mut() {
                    d.field = Field::Note;
                }
            }
            Key::Character(c) => {
                if let Some(d) = prompt.open.as_mut() {
                    match d.field {
                        Field::Name => d.name.push_str(c),
                        Field::Note => d.note.push_str(c),
                    }
                }
            }
            _ => {}
        }
    }
}

/// **The keyboard entry point** — `Shift+T` opens the prompt with the axis on `kind`.
///
/// `Phase::Act`, so it runs before the text fields; the prompt is not open yet, so the same
/// frame's keystroke is drained by `token_keys` rather than typed.
fn open_token_prompt(
    keyboard: Res<ButtonInput<KeyCode>>,
    live: Res<keys::Live>,
    mut prompt: ResMut<TokenPrompt>,
) {
    if keys::just_pressed(&keyboard, *live, keys::Action::NewToken) {
        open(&mut prompt, Axis::Kind);
    }
}

pub struct TokenPromptPlugin;

impl Plugin for TokenPromptPlugin {
    fn build(&self, app: &mut App) {
        ensure_the_view(app);
        app.init_resource::<TokenPrompt>()
            .add_systems(
                Update,
                (open_token_prompt.in_set(keys::Phase::Act))
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            .add_systems(
                Update,
                (token_keys.in_set(keys::Phase::Text))
                    .run_if(in_state(crate::screen::Screen::Editor)),
            )
            // After `Phase::Text`, so the field's keystroke is already in the draft when the dialog
            // is filled in — the same ordering `chrome::paint_name_box` states.
            .add_systems(
                Update,
                (mount_the_prompt.after(keys::Phase::Text).after(crate::view_host::sync_views).before(bevy_gooey::ViewSet::Bind))
                    .run_if(in_state(crate::screen::Screen::Editor)),
            );
    }
}
