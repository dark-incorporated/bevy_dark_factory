//! **One question, asked the same way everywhere.**
//!
//! # Why this module exists
//!
//! The editor grew three prompts independently and each invented its own vocabulary. Measured
//! 2026-08-19, before this:
//!
//! | asked by | agree | refuse | third answer |
//! |---|---|---|---|
//! | `chooser` delete / quit | `Y` | `Esc` | — |
//! | `editor` leaving a dirty map | `S` | `Esc` | `D` discards |
//! | `labels` re-label judged pieces | `Enter` | `Esc` | — |
//!
//! Three questions, three agree keys, and `Enter` meaning "yes" in one place while another
//! deliberately refuses to answer to it. An author cannot learn that; they can only read each
//! prompt every time. Reported at the keyboard: *"our prompts keep prompting with all sorts of
//! different keys ... we need to make these uniform."*
//!
//! **`Y` proceeds and `N` stops, everywhere.** `Esc` also refuses, because backing out is what
//! `Esc` means in every other layer of this editor and a modal that ignored it would be the one
//! place it did not work — but `Esc` is a synonym for `N`, never a third outcome.
//!
//! **One question is the exception, and it is a hand-back** (NS-07, #719): its affirmative takes a
//! turn of work back, and on the Map `Y` is *tip about x*, so `Y` answers nothing there and the
//! destructive answer is the button alone. Everything else keeps the rule above.
//!
//! # It is modal, and centred
//!
//! The old prompts were a line of text in the status bar at the bottom-left, which is where this
//! editor puts *commentary*. A question that blocks progress rendered in the same place, in the
//! same colour, as "baked 82 palette thumbnails" is a question an author walks past. This is a
//! gooey `dialog` over the whole window (UI-40, #234): a veil, a card in the middle, and the
//! question as the only thing to answer. It was drawn by hand on the old `chrome::modal_card`, the shell
//! the three modals shared; the card and the scrim are the library's now.
//!
//! # The mouse answers it too
//!
//! Both buttons are clickable. `docs/ui/vision.md`'s P11 wants everything reachable by mouse reachable by
//! keyboard; this is the same rule read the other way, and it is the rule the chooser broke by
//! being keyboard-*only* rather than keyboard-first.
//!
//! # How a caller uses it
//!
//! Asking and answering are deliberately separate frames, and the answer is addressed:
//!
//! ```ignore
//! // somewhere a destructive verb is pressed
//! confirm.ask(Asked::DeleteEntry, format!("Delete `{name}`?"), "This cannot be undone.", "Delete", "Keep");
//!
//! // in that feature's own system, every frame
//! if let Some(true) = confirm.answer(Asked::DeleteEntry) { /* do it */ }
//! ```
//!
//! [`Asked`] is a census of every question the application can raise — the same shape
//! `keys::Action` takes, and for the same reason: a question that is not in the list cannot be
//! asked, so the audit is a `match` rather than a search.

use bevy::input_focus::AutoFocus;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy_gooey::{ViewApp as _, ViewRoot};

use crate::words::{Word, WordsAppExt};
use serde_json::Value;

/// **The key line of a hand-back**: `Y` answers nothing on it, and the answer that throws a turn away says where it is.
pub const KEYS_PRESENTATION: Word = Word("confirm.keys_presentation");
/// **The key line of a question with a middle answer**: `Y` the affirmative, the middle answer's key, `N` the refusal.
pub const KEYS_WITH_ALT: Word = Word("confirm.keys_with_alt(yes,key,alt,no)");
/// **The key line of a question with two answers.**
pub const KEYS_YES_OR_NO: Word = Word("confirm.keys_yes_or_no");
/// **The key line of a note**, whose one answer is `N`.
pub const KEYS_NO_ONLY: Word = Word("confirm.keys_no_only");

/// **Every question this application can raise.**
///
/// A census rather than a free-form string, so "which prompts exist" is answerable by reading one
/// enum, and so the answer can be routed back to exactly the feature that asked without that
/// feature and this module sharing anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The chooser is about to delete the highlighted kit or map.
    DeleteEntry,
    /// The application is about to quit with a map's unsaved edits (`app_verbs.rs`): save and quit, discard, or stay.
    QuitApp,
    /// The editor is leaving a map with unsaved edits.
    LeaveMap,
    /// **The editor is switching to the other door with unsaved edits.**
    ///
    /// A question of its own rather than a reuse of [`Asked::LeaveMap`], because the two answers
    /// go to **different places**: leaving goes to the menu, and switching goes to the other door.
    /// One question with two destinations would need the answer to know which question it was
    /// answering, and the panel does not know that.
    SwitchDoor,
    /// A labelling walk found pieces in scope that already carry labels.
    RelabelJudged,
    /// **The agent has finished a turn and is handing the result back** (S1.7).
    ///
    /// Its answers are the two the brief asks for: **Keep** (the default, and what `Esc` gives) or
    /// **Undo all** (every operation the presentation listed, newest first). The affirmative is the
    /// destructive one, so the button is red and `Enter` deliberately answers nothing — the same
    /// rule the leave question follows, because a turn's worth of changes must not be discarded by
    /// reflex.
    Presentation,
    /// **A project's `agent.yaml` or `play.yaml` wants to start a program no person has allowed.**
    ///
    /// The one question with three answers: **allow this command** (the exact program, arguments and
    /// directory; an edit to any of them asks again), **trust the whole project**, or **not now**. The
    /// answer is a person's alone: nothing an agent can call reaches `Confirm::settle_choice`.
    TrustCommand,
    /// **The open project's `.dark_factory/AGENTS.md` is being given to an agent, and no person has
    /// allowed that text** (AG-03, #348).
    ///
    /// The same three answers as [`Asked::TrustCommand`], because it is the same question about a
    /// different subject: **allow this guide** (that exact content), **trust this project** (every guide
    /// in it, from now on), or **not now**. The question shows the file's text, since the text is what is
    /// being allowed.
    TrustGuide,
    /// **A link in a page of the game's style names a web address** (SG-05, #404): the page is the project's text, so the system browser is
    /// started only when the person says so. Nothing is thrown away by yes.
    OpenAddress,
    /// **A file the editor holds was changed on disk under unsaved edits, and the policy is `Prompt`** (#502): the two
    /// answers name their act — *Keep mine* keeps the person's text and lets a save overwrite the file, *Take the file*
    /// drops the person's text and reads the file. The middle answer, so the question is asked with
    /// [`Confirm::ask_three`]; **the affirmative is the safe one**, and `Enter` answers neither.
    TakeTheFile,
}

impl Asked {
    /// **Does this question own the keyboard while it is up?** When it does, the census is quiet, like an
    /// open text field, so the keys that answer it are not also verbs on the tab behind it *while it is
    /// up* (the trust question's `Y`, `P` and `N` are all census keys).
    ///
    /// **Only the trust question, because it is the only one whose answer must not have a side effect
    /// on any frame it is up.** The others are left as they were: the agent's presentation lets Cmd+Z
    /// through by design (a person may take the turn back while the card is up). The *answering* press
    /// is a different matter and is every question's: [`take`] consumes it, so no verb behind a
    /// question reads the `N` that settled it (#286).
    pub fn owns_keyboard(self) -> bool {
        matches!(self, Asked::TrustCommand | Asked::TrustGuide)
    }

    /// **Does saying yes throw work away?** The only thing the affirmative button's severity
    /// depends on, and the only place this application decides what red means (`chrome::ink().danger`:
    /// *"destructive, and only destructive"*).
    ///
    /// Every question used to render its agreeing button filled `Ink::danger`, whichever question it
    /// was — so `Quit bevy_dark_factory?`, whose own body says *"anything already saved stays
    /// saved"*, was as red as deleting a kit directory. That is how an author learns to ignore red.
    fn destructive(self) -> bool {
        match self {
            // The whole kit directory, or the map file.
            Asked::DeleteEntry | Asked::Presentation => true,
            // **Yes overwrites labels a human confirmed** with what a model proposes. Nothing is
            // deleted from disk, and judgement is work: the affirmative here is `All 732`, which
            // is the one keystroke in the labelling walk that cannot be got back.
            Asked::RelabelJudged => true,
            // Quitting keeps everything saved; leaving a map saves it on the way out. Both are
            // ordinary, and the affirmative is simply the obvious thing to do.
            //
            // **And switching saves the map on the way out too** — the same rule, the same reason:
            // nothing is thrown away, so the affirmative is not destructive and must not look it.
            Asked::QuitApp | Asked::LeaveMap | Asked::SwitchDoor | Asked::TrustCommand | Asked::TrustGuide | Asked::OpenAddress => false,
            // **The affirmative keeps the person's text** (`Keep mine`), so nothing is thrown away by yes; the answer that
            // drops their work is the middle one, and it is the un-focused, un-defaulted press (#502).
            Asked::TakeTheFile => false,
        }
    }
}

/// **Which button answered.** `Alt` exists only for a question asked with [`Confirm::ask_three`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Yes,
    Alt,
    No,
}

/// **The middle answer of a three-way question**: its button's words and the key that answers it.
struct Alt {
    label: String,
    /// Answered by this key, as `Y` and `N` answer the other two. A key per question rather than one
    /// for all, because the middle answer means a different thing in each (the trust question's whole
    /// project is `P`, the leave question's discard is `D`).
    key: KeyCode,
}

/// The question on screen, if there is one.
struct Question {
    of: Asked,
    /// Which asking this is, so a dialog knows whether it shows this question or the last one.
    serial: u64,
    title: String,
    body: String,
    /// **`None` for a note**, which has no affirming answer at all: `Y` does nothing, no affirmative
    /// button is drawn, and the only answer is [`Question::no`]. A question whose yes would grant something
    /// the person has not read is a note, because every modal's affirmative is `Y` and `Y` is a reflex.
    yes: Option<String>,
    /// The middle button of a three-way question.
    alt: Option<Alt>,
    no: String,
}

/// **The one prompt, and the one answer.**
///
/// `answer` is read by the feature that asked and cleared by the read, so an answer is delivered
/// exactly once — a question answered `yes` twice would run a destructive verb twice, which is the
/// failure the chooser's own `Pending` was built to prevent.
#[derive(Resource, Default)]
pub struct Confirm {
    question: Option<Question>,
    answer: Option<(Asked, Choice)>,
    /// Questions asked so far; the next one's `Question::serial`.
    serial: u64,
    /// **A question that owns the keyboard was answered in this frame.** It still owns it until the
    /// frame ends, so the key that answered it is not also a verb whichever of the answer and the census
    /// runs first. Cleared in `Last`.
    owner_answered: bool,
}

impl Confirm {
    /// **Raise a question.** A second `ask` while one is up is refused rather than stacked: two
    /// modals cannot both be the only thing to answer, and the one underneath would be answered by
    /// a keystroke aimed at the one on top.
    pub fn ask(
        &mut self,
        of: Asked,
        title: impl Into<String>,
        body: impl Into<String>,
        yes: impl Into<String>,
        no: impl Into<String>,
    ) {
        self.raise(of, title.into(), body.into(), Some(yes.into()), None, no.into());
    }

    /// **Raise a note: something to read, with one answer.**
    ///
    /// The dialog has no affirmative button and `Y` answers nothing, so a note can never grant, delete or
    /// start anything by reflex. For a question where every available grant is one the person cannot be
    /// shown the evidence for — a guide too long to display, say — the honest shape is a note that sends
    /// them somewhere they can read it, not a question with a yes.
    pub fn note(
        &mut self,
        of: Asked,
        title: impl Into<String>,
        body: impl Into<String>,
        dismiss: impl Into<String>,
    ) {
        self.raise(of, title.into(), body.into(), None, None, dismiss.into());
    }

    /// **Raise a question with a middle answer**, `alt_key` or its button: yes, alt or no.
    #[allow(clippy::too_many_arguments)]
    pub fn ask_three(
        &mut self,
        of: Asked,
        title: impl Into<String>,
        body: impl Into<String>,
        yes: impl Into<String>,
        alt: impl Into<String>,
        alt_key: KeyCode,
        no: impl Into<String>,
    ) {
        let alt = Alt { label: alt.into(), key: alt_key };
        self.raise(of, title.into(), body.into(), Some(yes.into()), Some(alt), no.into());
    }

    fn raise(&mut self, of: Asked, title: String, body: String, yes: Option<String>, alt: Option<Alt>, no: String) {
        if self.question.is_some() {
            return;
        }
        self.serial += 1;
        self.question = Some(Question { of, serial: self.serial, title, body, yes, alt, no });
    }

    /// Is this question the one on screen?
    pub fn asking(&self, of: Asked) -> bool {
        self.question.as_ref().is_some_and(|q| q.of == of)
    }

    /// Is the question on screen one that owns the keyboard ([`Asked::owns_keyboard`])?
    pub fn owns_keyboard(&self) -> bool {
        self.owner_answered || self.question.as_ref().is_some_and(|q| q.of.owns_keyboard())
    }

    /// Is any question on screen? Callers gate their own keyboard on this, the way they used to
    /// gate on their own `leaving`/`ask` flag.
    pub fn is_open(&self) -> bool {
        self.question.is_some()
    }

    /// **Take this question's answer, once.** `Some(true)` agreed, `Some(false)` refused. A [`Confirm::note`]
    /// has nothing to agree to, so it answers `Some(false)` or nothing.
    pub fn answer(&mut self, of: Asked) -> Option<bool> {
        match self.answer {
            Some((asked, choice)) if asked == of => {
                self.answer = None;
                Some(choice == Choice::Yes)
            }
            _ => None,
        }
    }

    /// **Take this question's answer, once, with the middle button told apart.** For a question asked
    /// with [`Confirm::ask_three`].
    pub fn answer_choice(&mut self, of: Asked) -> Option<Choice> {
        match self.answer {
            Some((asked, choice)) if asked == of => {
                self.answer = None;
                Some(choice)
            }
            _ => None,
        }
    }

    /// Answer whatever is up. Used by the keys and the buttons, and by nothing else.
    fn settle(&mut self, yes: bool) {
        self.settle_choice(if yes { Choice::Yes } else { Choice::No });
    }

    /// The same, for any of the three. An `Alt` answer to a question with no middle button is dropped:
    /// it cannot happen from the keys or the buttons, which only offer what the question has. **A `Yes` to
    /// a note is dropped too**: a note has no affirmative, and dropping it here is what makes `Y` do
    /// nothing rather than something nobody described.
    fn settle_choice(&mut self, choice: Choice) {
        if let Some(q) = self.question.as_ref() {
            if choice == Choice::Alt && q.alt.is_none() {
                return;
            }
            if choice == Choice::Yes && q.yes.is_none() {
                return;
            }
        }
        if let Some(q) = self.question.take() {
            self.owner_answered |= q.of.owns_keyboard();
            self.answer = Some((q.of, choice));
        }
    }
}

/// The two answers, as gooey buttons in the dialog. `true` is the affirmative.
#[derive(Component, Clone, Copy)]
struct ConfirmButton(Choice);

/// **The answer a view button gives**: its mark puts the `ConfirmButton` on it, so [`answer_by_activate`] reads a view's button as it read the
/// hand-built one.
#[derive(Component, Default)]
#[require(ConfirmButton = ConfirmButton(Choice::Yes))]
struct AnswerYes;

/// The middle answer (see [`Question::alt`]).
#[derive(Component, Default)]
#[require(ConfirmButton = ConfirmButton(Choice::Alt))]
struct AnswerAlt;

/// The refusal, `N`.
#[derive(Component, Default)]
#[require(ConfirmButton = ConfirmButton(Choice::No))]
struct AnswerNo;

/// **The danger colour** for a destructive question's yes (UI-R03, #333). The safe answer takes focus instead.
#[derive(Component, Default)]
#[component(on_add = paint_danger)]
struct DangerAnswer;

fn paint_danger(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::ButtonVariant::Danger);
}

/// **The answer that takes focus**: the least destructive one, or a note's only one.
#[derive(Component, Default)]
#[component(on_add = take_focus)]
struct FocusAnswer;

fn take_focus(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(AutoFocus);
}

/// **The scrim stands at the sheet's `z.modal`**, in front of every panel (gooey's own is 100).
#[derive(Component, Default)]
#[component(on_add = stand_at_modal_height)]
struct ConfirmScrim;

fn stand_at_modal_height(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(GlobalZIndex(crate::style::metrics().z.modal));
}

/// **The card carries `Hovered`**, so "is the pointer over UI" still answers yes over an open question.
#[derive(Component, Default)]
#[component(on_add = answer_hovered)]
struct ConfirmCard;

fn answer_hovered(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Hovered::default());
}

/// **A picture is being taken of the editor's result, so the question must not stand on it** (DL-01, #471).
///
/// The turn ledger takes its after picture once the view has settled, which is after `blueprint/present` has asked the person Keep or Undo — and the
/// question is drawn centred over the viewport, so the picture was partly of the dialog. `ask`ing for the picture sets this, and the dialog is then
/// `Visibility::Hidden` for exactly one frame: the frame whose readback copies the surface.
///
/// **Why a flag and not the ledger's own hide.** The frame a readback copies is chosen by the renderer, not by a system, so the hide has to span the
/// whole of a frame: set before the readback is spawned, honoured by `sync_dialog`, and cleared at the top of the next frame. A flag the ledger wrote
/// and the dialog read would be two crates' systems racing for one frame's worth of draw; one resource, written by one side and read by the other, is
/// one order to reason about.
#[derive(Resource, Default, Debug)]
pub struct PictureWithoutTheQuestion {
    /// Set by the ledger in the frame it spawns a readback that must not hold the question; cleared in that frame's `Last`. A question **built**
    /// while this is up is born hidden, so one that arrives in the same frame as the picture is not on it either.
    pub asked: bool,
}

/// **The dialog on screen, and the question it was built for.** The serial is `Question::serial`:
/// a question asked in the frame after another was answered can carry the same [`Asked`] and other
/// words, and a dialog keyed by `Asked` would go on showing the old ones.
///
/// **Public, because the ledger has to take it out of the frame it photographs** (#471): hiding this root hides the scrim, the card and every button,
/// and it is the one handle on "the whole question" that is not a walk of the UI tree.
#[derive(Component)]
pub struct QuestionDialog(pub u64);

/// **The system that reads the answer keys.** A reader of [`Confirm::answer`] that must see the answer
/// in the frame the key was pressed orders itself `.after(ConfirmKeys)`; left unordered, the executor
/// chose, and an answer arrived a frame late on the runs that chose wrong.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConfirmKeys;

pub struct ConfirmPlugin;

impl Plugin for ConfirmPlugin {
    fn build(&self, app: &mut App) {
        // **The key line is four words** (HC-07, #774): `src/words/confirm.yaml`, redrawn when the file is saved.
        crate::words::ensure(app);
        app.require_words(&[KEYS_PRESENTATION, KEYS_WITH_ALT, KEYS_YES_OR_NO, KEYS_NO_ONLY]);
        register_the_view(app);
        app.init_resource::<Confirm>()
            .init_resource::<PictureWithoutTheQuestion>()
            // **Before every phase of the keys** (`Sense`, `Text`, `Act`), so the frame a question is
            // answered is not also a frame in which the answer key does its ordinary job. `Y` is not
            // bound in the editor's census today, but `N` is `RotateMeshX` on the Meshes tab and
            // `RenameMap` on the Map tab (a `Phase::Text` field opens on it) — so without this
            // ordering, refusing a prompt would also turn the focused mesh or open the name field.
            // `Before(Act)` alone left the text fields unordered against the answer: a race the
            // multithreaded executor lost about one frame in three (#286).
            .add_systems(
                Update,
                (answer_by_key.in_set(ConfirmKeys), sync_dialog)
                    .chain()
                    .after(crate::view_host::sync_views)
                    .before(crate::keys::Phase::Sense),
            )
            .add_systems(Last, |mut confirm: ResMut<Confirm>, mut kept_off: ResMut<PictureWithoutTheQuestion>, mut questions: Query<&mut bevy::camera::visibility::InheritedVisibility, With<QuestionDialog>>| {
                confirm.owner_answered = false;
                // **The picture's frame is over, so the question is drawn again** (#471). The ledger hid it in the frame its readback copied; the
                // dialog's root goes back to visible here, in that frame's `Last`, so there is no frame in which the person sees it gone.
                if kept_off.asked {
                    for mut shown in &mut questions {
                        *shown = bevy::camera::visibility::InheritedVisibility::VISIBLE;
                    }
                    kept_off.asked = false;
                }
            })
            .add_observer(answer_by_activate);
    }
}

/// **The question's view, `confirm`**: its marks and its source, registered once by the plugin.
fn register_the_view(app: &mut App) {
    use crate::view_host::ViewHostAppExt as _;
    app.view_mark::<ConfirmScrim>("confirm_scrim")
        .view_mark::<ConfirmCard>("confirm_card")
        .view_mark::<AnswerYes>("confirm_answer_yes")
        .view_mark::<AnswerAlt>("confirm_answer_alt")
        .view_mark::<AnswerNo>("confirm_answer_no")
        .view_mark::<DangerAnswer>("confirm_danger")
        .view_mark::<FocusAnswer>("confirm_focus");
    app.add_view_source("confirm_state", confirm_state);
}

/// **`Y` proceeds, `N` stops, `Esc` is a synonym for `N` — except on a hand-back, where `Y` answers nothing** (#719).
///
/// Read raw rather than through `keys::just_pressed`: this is not a tab's verb and it must answer
/// identically on the menu, where the editor's key census does not exist at all. gooey's navigation
/// plugin is added (menus need it, UI-36) and sends the dialog a `Cancel` on `Esc`, which nothing here
/// observes; `Esc` is read here too, and is the answer.
///
/// **The key that answers is taken, not only read** (#286). `just_pressed` stays true for the whole
/// frame, and the editor's verbs read the same `ButtonInput` later in it: measured at the keyboard,
/// `N` to stay on a map also opened *Rename the map* (`N`), and `Esc` to refuse also reached whatever
/// `Esc` backs out of. [`take`] clears the press, and this runs before `keys::Phase::Act`, so the verbs
/// that run after see a key nobody pressed.
fn answer_by_key(mut keyboard: ResMut<ButtonInput<KeyCode>>, mut confirm: ResMut<Confirm>) {
    if confirm.question.is_none() {
        return;
    }
    let alt_key = confirm.question.as_ref().and_then(|q| q.alt.as_ref()).map(|alt| alt.key);
    // **`Y` on a note is taken and does nothing.** Left unread, it would be read by whatever verb follows —
    // a note owns the keyboard like any other question — and a key that answered nothing would still turn
    // a mesh or open a field behind the card.
    //
    // **And `Y` on a hand-back too** (NS-07, #719): its affirmative is `Undo N operations`, and on the Map
    // `Y` is *tip about x* for the piece under the pointer. A person tipping a piece as the question opens
    // must not take the Night Shift's whole turn back, which is the accident Price reported at the keyboard
    // (2024, *How to improve Blender's UI*, Blender Conference): a barely tapped flick in a pie menu turned
    // an option on and finding out how was a mystery. Undo stays on the red button — the pointer, or `Tab`
    // to it and `Space`/`Enter` — so the one answer that throws a turn away is a deliberate act. Every other
    // [`Asked`] keeps `Y`.
    let y_answers = confirm
        .question
        .as_ref()
        .is_some_and(|q| q.yes.is_some() && q.of != Asked::Presentation);
    if take(&mut keyboard, KeyCode::KeyY) {
        if y_answers {
            confirm.settle(true);
        }
    } else if alt_key.is_some_and(|key| take(&mut keyboard, key)) {
        confirm.settle_choice(Choice::Alt);
    } else if take(&mut keyboard, KeyCode::KeyN) | take(&mut keyboard, KeyCode::Escape) {
        confirm.settle(false);
    }
}

/// **Was `key` pressed this frame? If so, nobody else sees it pressed.** One name for the rule every
/// modal that closes on a key follows, so "read" and "consumed" cannot drift apart.
pub fn take(keyboard: &mut ButtonInput<KeyCode>, key: KeyCode) -> bool {
    let pressed = keyboard.just_pressed(key);
    if pressed {
        keyboard.clear_just_pressed(key);
    }
    pressed
}

/// **The letter a letter key is printed as**, for the line that names the keys. A question's middle
/// answer is a letter key (`P`, `D`); anything else names itself by its `Debug` spelling, which is
/// still the key's own name and not a blank.
fn key_letter(key: KeyCode) -> String {
    let name = format!("{key:?}");
    match name.strip_prefix("Key") {
        Some(letter) => letter.to_owned(),
        None => name,
    }
}

/// The same two answers, by pointer, by Enter or Space on the focused button, or by the pad: a
/// gooey button says so with an `Activate`.
fn answer_by_activate(
    activate: On<Activate>,
    buttons: Query<&ConfirmButton>,
    mut confirm: ResMut<Confirm>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    confirm.settle_choice(button.0);
}

/// **One dialog while a question is up, and none otherwise.** It is built when the question is
/// asked, from the question's own words, and taken down when the question is gone (answered, or the
/// screen's sweep took it, in which case a question still waiting gets a new one).
///
/// # What the dialog is
///
/// gooey's [`dialog`]: the scrim, the centring, the opaque framed card and the modal tab group are
/// the library's, in the skin's colours. The card used to be `chrome::modal_card`, which the modals
/// shared so that none of them could dim, pad or stack differently; gooey's `dialog` is that one
/// contract now, and the editor's skin (`src/style/editor.yaml`) is what colours it. Only the z-order
/// is the editor's own: the style sheet's `metrics.z.modal`, in front of every panel, which gooey's default
/// of 100 is not.
///
/// **The card carries `Hovered`**, as the old `modal_card`'s did, so the question "is the pointer over UI"
/// still answers yes over an open dialog: without it, scrolling over a visible question zoomed the
/// world behind it.
///
/// **The least destructive answer is focused.** A question whose yes throws work away
/// ([`Asked::destructive`]) focuses `no`; any other focuses `yes`. A destructive button names what
/// goes (`Delete map `x``, never `Yes`), because the label is all of the warning a reflex key leaves
/// time to read.
fn sync_dialog(
    mut commands: Commands,
    confirm: Res<Confirm>,
    kept_off: ResMut<PictureWithoutTheQuestion>,
    mut standing: Query<(Entity, &QuestionDialog, &mut bevy::camera::visibility::InheritedVisibility)>,
) {
    // **The picture's frame draws no question** (#471). The ledger hides the dialog itself, in the frame whose readback it spawns, because main-world
    // visibility is what the render world extracts and a hide written later is a frame after the picture. This system's job is the other half: the
    // frame's own `Last` draws it again (see the plugin), and a dialog **built** while the flag is up is born hidden so a question that arrived in the
    // same frame as the picture is not on it either.
    let hide = kept_off.asked;
    let want = confirm.question.as_ref();
    let mut built = false;
    for (entity, dialog, mut shown) in &mut standing {
        if want.is_some_and(|q| q.serial == dialog.0) {
            built = true;
            // **Only written when it differs**: `InheritedVisibility` is change-detected, and a UI tree rewritten every frame is a tree relaid out
            // every frame.
            let want_visible = if hide { bevy::camera::visibility::InheritedVisibility::HIDDEN } else { bevy::camera::visibility::InheritedVisibility::VISIBLE };
            if *shown != want_visible {
                *shown = want_visible;
            }
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    let Some(q) = want else {
        return;
    };
    if built {
        return;
    }
    // **The view mounts on its own window-sized root**, the one the dialog's scrim fills and the pointer does not stop at.
    let root = commands.spawn((ViewRoot { view: CONFIRM_VIEW.to_owned() }, QuestionDialog(q.serial), crate::project_page::dialog_mount())).id();
    // **Born out of the picture**, where the flag is up: the person still has the question, one frame later than the dialog would have been drawn.
    if hide {
        commands.entity(root).insert(bevy::camera::visibility::InheritedVisibility::HIDDEN);
    }
}

/// The view that draws the question: `src/views/confirm.yaml`.
const CONFIRM_VIEW: &str = "confirm";

/// **The lines of the question on screen**, as the view `confirm` reads them. Which answers and which key line show is decided here from the
/// question's kind; the words are the view's.
///
/// **A destructive answer says so** (UI-R03, #333): its yes takes the danger colour and the safe answer is focused. **A note's one answer is the
/// focused one**, since there is nothing else to press. **A hand-back says what `N` does and where the undo is** (NS-07, #719): `Y` answers nothing on
/// it, so the key line does not offer it.
#[derive(serde::Serialize, Default)]
struct ConfirmLines {
    title: String,
    body: String,
    has_body: bool,
    yes: String,
    alt: String,
    alt_key: String,
    no: String,
    yes_danger: bool,
    yes_safe: bool,
    has_alt: bool,
    no_focus: bool,
    no_plain: bool,
    keys_presentation: bool,
    keys_with_alt: bool,
    keys_yes_or_no: bool,
    keys_no_only: bool,
}

/// **`confirm_state`**: the question on screen, or empty lines when none is up.
fn confirm_state(confirm: Res<Confirm>) -> Value {
    let lines = confirm.question.as_ref().map(question_lines).unwrap_or_default();
    serde_json::to_value(lines).unwrap_or_default()
}

fn question_lines(q: &Question) -> ConfirmLines {
    let destructive = q.of.destructive();
    let has_yes = q.yes.is_some();
    let has_alt = q.alt.is_some();
    let no_focus = destructive || !has_yes;
    ConfirmLines {
        title: q.title.clone(),
        body: q.body.clone(),
        has_body: !q.body.is_empty(),
        yes: q.yes.clone().unwrap_or_default(),
        alt: q.alt.as_ref().map(|alt| alt.label.clone()).unwrap_or_default(),
        alt_key: q.alt.as_ref().map(|alt| key_letter(alt.key)).unwrap_or_default(),
        no: q.no.clone(),
        yes_danger: has_yes && destructive,
        yes_safe: has_yes && !destructive,
        has_alt,
        no_focus,
        no_plain: !no_focus,
        keys_presentation: has_yes && !has_alt && q.of == Asked::Presentation,
        keys_with_alt: has_yes && has_alt,
        keys_yes_or_no: has_yes && !has_alt && q.of != Asked::Presentation,
        keys_no_only: !has_yes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **An answer is delivered once, and only to the question that asked.**
    #[test]
    fn an_answer_is_addressed_and_taken_once() {
        let mut c = Confirm::default();
        c.ask(Asked::DeleteEntry, "Delete?", "gone for good", "Delete", "Keep");
        assert!(c.is_open() && c.asking(Asked::DeleteEntry));

        c.settle(true);
        assert_eq!(
            c.answer(Asked::LeaveMap),
            None,
            "another feature must not be able to read an answer meant for the one that asked"
        );
        assert_eq!(c.answer(Asked::DeleteEntry), Some(true));
        assert_eq!(
            c.answer(Asked::DeleteEntry),
            None,
            "taken once — a destructive verb read twice would run twice, which is what `Pending` \
             exists to stop"
        );
        assert!(!c.is_open(), "settling takes the question down");
    }

    /// **A second question does not stack on the first.**
    #[test]
    fn one_question_at_a_time() {
        let mut c = Confirm::default();
        c.ask(Asked::DeleteEntry, "first", "", "yes", "no");
        c.ask(Asked::QuitApp, "second", "", "yes", "no");
        assert!(
            c.asking(Asked::DeleteEntry) && !c.asking(Asked::QuitApp),
            "the first question owns the screen until it is answered; two modals cannot both be \
             the only thing to answer, and the one underneath would be answered by a keystroke \
             aimed at the one on top"
        );
    }
}
