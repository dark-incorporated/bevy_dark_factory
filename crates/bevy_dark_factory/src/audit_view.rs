//! **The person's audit: a few of the questions, answered in one press, as the human holdout** (DL-07, #466; series labels from use, #459).
//!
//! Keep and Undo label a whole turn, but a student is graded per question, and the assessor (DL-04) can only be graded against a person. So the
//! Agent workspace offers an **Audit** row: one turn's before and after pictures and one of its questions, answered **Y**es, **N**o or **S**kip.
//!
//! # What it is
//!
//! - **Never a pop-up.** The row waits in the AGENT block with a count ("AUDIT 7 of 20 this week, 13 waiting"). The weekly target
//!   ([`WEEKLY_TARGET`]) is shown, never enforced.
//! - **A stratified sample.** [`SPLIT_SHARE`] of what is offered is where the assessor's votes split or were refused, the questions a person's answer
//!   teaches the most; the rest is random, so the holdout is not only hard cases. A question is offered once: an answered one, a skipped one (recorded as
//!   `skip`, never as a no), and one the person has already been asked, leave the pool for good.
//! - **The answers are gold, per question, and marked `holdout`** ([`crate::turn_store::Label::holdout`]). A holdout answer is never trained on: DL-06
//!   writes them to their own file and DL-08 grades every model, the assessor included, against them. [`crate::turn_store::Read::holdout`] is the one
//!   place that says which lines they are.
//! - **Only yes/no questions** are offered: Y, N and S are the whole keyboard of the row.
//! - **Off is off.** With collection off there is no ledger to audit and no row.
//! - **The report's line rides on the same read** (DL-08, #467): one line above the question, saying what the ledger holds — turns, answers, the
//!   labels per tier, the holdout, and the assessor's agreement against the bar — so the count a person acts on and the report they read are made
//!   from one reading of one file. [`crate::label_report::line`] is the words.
//! - **The ledger is read when the project index says it moved** (#501), not on a five-second clock. The ledger lives in the user's labels folder, not
//!   in the project, so it is followed through the index's second root (`crate::project_index::OutsideFiles`): the index stamps the one file (its size
//!   and modification time) and the row reads the ledger again only when that stamp moved. **The index's first listing publishes no message**, so the
//!   row's first read of a folder is direct and the first listing after it reads once more; **an answer asks for a read at once**, so a key is never one
//!   that did nothing. A line another process appends (the assessor) reaches the row after the index's sweep and debounce, which is up to about a
//!   second, and one appended without a pause for longer than the index's hold reaches it every `MAX_HOLD`. When the index cannot follow the folder
//!   the failure is said once and the ledger is read only when the row asks.
//!
//! The keys are read raw, as the hand-back's own `Y`/`N` are ([`crate::confirm`]): the row is not a tab's verb, and the Agent tab has no keys of
//! its own. They answer only while the Agent workspace is open, no question card is up, no text field has the keyboard and no modifier is held (so
//! Ctrl/Cmd+S still saves).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::input::ButtonInput;
use bevy::prelude::*;
use bevy::ecs::system::EntityCommands;
use bevy_gooey::view::NoProps;
use bevy_gooey::{ViewApp as _, ViewCall, ViewRegistry, ViewRoot, ViewSet};
use serde_json::{Value, json};

use crate::project_index::{FileStamp, OutsideFiles};
use crate::turn_ledger::TurnLedger;
use crate::turn_store::{ImageRef, LEDGER_FILE, Read, Store};
use crate::words::{Word, Words, WordsAppExt as _};
use crate::view_host::ViewHostAppExt as _;

/// **The week's target**, shown with the count and never enforced (#466).
pub const WEEKLY_TARGET: usize = 20;

/// **The share of what is offered that comes from disagreement**: the assessor's votes split or were refused. The rest is random.
pub const SPLIT_SHARE: f32 = 0.7;

/// How big a picture is drawn in the row, in logical pixels.
const PICTURE: Vec2 = Vec2::new(240.0, 150.0);

const WEEK_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// **Why a question is offered.**
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The assessor's votes split, or one was refused.
    Split,
    /// Chosen at random.
    Random,
}

impl Why {
    /// The word the ledger keeps.
    pub fn word(self) -> &'static str {
        match self {
            Why::Split => "split",
            Why::Random => "random",
        }
    }
}

/// **One question offered to the person**, with what they look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub turn: String,
    pub question: String,
    /// The question's words, as the record stores them.
    pub text: String,
    pub before: Option<ImageRef>,
    pub after: Option<ImageRef>,
    pub why: Why,
}

impl Offer {
    fn is(&self, other: &Offer) -> bool {
        self.turn == other.turn && self.question == other.question
    }
}

/// **How many questions the person has answered in the week before `now_ms`**, a skip counted: it was looked at.
pub fn answered_this_week(read: &Read, now_ms: u64) -> usize {
    read.audits().filter(|a| a.at_unix_ms + WEEK_MS >= now_ms).count()
}

/// **A turn's yes/no questions the person has not been asked**, in the ledger's order, each with how unsure the assessor was (0 = a coin toss, `None` =
/// it was sure, or never looked).
fn candidates(read: &Read) -> Vec<(Offer, Option<f64>)> {
    let asked: BTreeSet<(&str, &str)> = read.audits().filter_map(|a| Some((a.turn.as_str(), a.question.as_deref()?))).collect();
    let mut out = Vec::new();
    for turn in read.turns() {
        if turn.before.image.is_none() && turn.after.image.is_none() {
            continue;
        }
        // The newest assessment of the turn, if any.
        let assessment = read.assessments().filter(|a| a.turn == turn.id).last();
        for item in &turn.questions.items {
            if asked.contains(&(turn.id.as_str(), item.id.as_str())) || item.question["type"] != "noul" {
                continue;
            }
            let Some(text) = item.question["instructions"].as_str() else { continue };
            let graded = assessment.and_then(|a| a.answers.iter().find(|answer| answer.id == item.id));
            // A refused vote is as unsure as a split; a fraction nearer 0.5 is more so.
            let unsure = graded.and_then(|g| match g.yes_fraction {
                _ if g.refused > 0 => Some(0.0),
                Some(fraction) if fraction > 0.0 && fraction < 1.0 => Some((fraction - 0.5).abs()),
                _ => None,
            });
            out.push((
                Offer {
                    turn: turn.id.clone(),
                    question: item.id.clone(),
                    text: text.to_owned(),
                    before: turn.before.image.clone(),
                    after: turn.after.image.clone(),
                    why: if unsure.is_some() { Why::Split } else { Why::Random },
                },
                unsure,
            ));
        }
    }
    out
}

/// **A small deterministic shuffle**, so a test (and a person reading the same ledger twice) sees the same sample for the same seed.
fn shuffled<T>(mut items: Vec<T>, seed: u64) -> Vec<T> {
    let mut state = seed | 1;
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(i, (state % (i as u64 + 1)) as usize);
    }
    items
}

/// **Choose what to offer**: up to `count` questions, [`SPLIT_SHARE`] of them from the assessor's disagreement (the most split first) and the rest at
/// random (a disagreement that did not fill its share leaves room for the random part).
pub fn pick(read: &Read, count: usize, seed: u64) -> Vec<Offer> {
    let (mut split, random): (Vec<_>, Vec<_>) = candidates(read).into_iter().partition(|(_, unsure)| unsure.is_some());
    split.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let want = ((count as f32 * SPLIT_SHARE).ceil() as usize).min(count);
    let mut offers: Vec<Offer> = split.drain(..want.min(split.len())).map(|(offer, _)| offer).collect();
    // What disagreement did not take is random like the rest.
    let rest: Vec<Offer> = split.into_iter().chain(random).map(|(offer, _)| offer).collect();
    offers.extend(shuffled(rest, seed).into_iter().take(count.saturating_sub(offers.len())));
    offers
}

/// **The audit's state**: what is waiting, and how the week stands.
#[derive(Resource, Default)]
pub struct Audit {
    /// The questions waiting, the one being asked first.
    pub offers: Vec<Offer>,
    /// How many were answered in the week, as of the last read.
    pub this_week: usize,
    /// **The folder the project index is following for the ledger** (`OutsideFiles`): the labels folder, which is the user's and not the
    /// project's, so the project's own index does not list it.
    followed: Option<PathBuf>,
    /// The index generation of that folder last looked at.
    generation: u64,
    /// The index's stamp of the ledger when it was last read: it is read again only when the index says it moved.
    read_stamp: Option<FileStamp>,
    /// Whether the ledger has been read since this folder was followed (or since an answer asked for the next question at once). **The one read
    /// that does not wait for the index**: the index's first listing publishes no message, so the row's first read is direct, and the first
    /// listing after it reads once more for a line written in between.
    direct_done: bool,
    /// Why the ledger could not be read, or the index could not answer, as last said, so one failure is one line and not one a frame.
    refused: Option<String>,
    /// **The report's line** (DL-08, #467), from the same read: what the ledger holds, in the words `report.md` uses.
    pub line: String,
}

/// **The block's container**, spawned empty by the AGENT block; its one child is this module's view.
#[derive(Component)]
pub struct AuditRows;

/// **The view's mount**, under the container while the container is there: the view's one root.
#[derive(Component)]
struct AuditMount;

/// The question's column (mark `audit_row` in `views/audit_view.yaml`).
#[derive(Component, Default)]
pub struct AuditRow;

/// **The report's line** (DL-08, #467): a column of its own above the question's, so its words are written into the view rather than rebuilt (a
/// rebuild re-reads and decodes the question's two pictures).
#[derive(Component, Default)]
pub struct ReportLine;

/// **What the view shows**: the question on screen, read when the ledger moves, with its pictures decoded (the `audit_view_state` source).
#[derive(Resource, Default)]
pub struct AuditShown {
    /// The question the store was read for, or `None` while the container is not there.
    key: Option<(String, String, usize, usize)>,
    /// The question on screen, when its ledger folder could be read.
    shown: Option<Shown>,
}

/// **The question on screen**, as the view reads it.
struct Shown {
    header: String,
    why: String,
    text: String,
    before: Option<Handle<Image>>,
    after: Option<Handle<Image>>,
}

/// Which picture a host widget draws.
#[derive(Clone, Copy)]
enum Side {
    Before,
    After,
}

/// **A picture's box**, found by `fill_the_pictures` to set its image.
#[derive(Component)]
struct AuditPicture(Side);

/// **An answer's button**: which answer it gives. The view names it by its word, in its `audit_button` mark.
#[derive(Component, serde::Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AuditButton {
    Yes,
    No,
    Skip,
}

impl AuditButton {
    fn word(self) -> &'static str {
        match self {
            AuditButton::Yes => "yes",
            AuditButton::No => "no",
            AuditButton::Skip => "skip",
        }
    }
}

/// **Answers pressed, waiting to be written**: by the buttons and the keys alike, so the two are one path.
#[derive(Resource, Default)]
pub struct Answers(pub Vec<AuditButton>);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// **Read the ledger at `path`**: `Ok(None)` when there is none (a ledger nobody has written is not an empty one to count), an error naming
/// the file when it cannot be read.
fn read_ledger(path: &Path) -> Result<Option<Read>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(crate::turn_store::read_text(&text))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// **Say once that the audit could not look**, so a failure that lasts is one line and not one a frame.
fn refuse(audit: &mut Audit, why: String) {
    if audit.refused.as_deref() != Some(why.as_str()) {
        warn!("audit: {why}");
        audit.refused = Some(why);
    }
}

/// **Read the ledger for what to offer**, while the AGENT block is on screen, and **only when the project index says it moved** (a stamp
/// of its size and modification time, from `OutsideFiles`: the ledger is in the user's labels folder, not the project). There is no clock.
/// The first read of a folder is direct, then once more when the index's first listing is in; an answer asks for a read at once.
fn look_at_the_ledger(
    ledger: Option<Res<TurnLedger>>,
    mut outside: ResMut<OutsideFiles>,
    mut audit: ResMut<Audit>,
    containers: Query<(), With<AuditRows>>,
) {
    if containers.is_empty() {
        return;
    }
    let Some(folder) = ledger.as_deref().and_then(TurnLedger::folder) else {
        // Off is off: nothing to audit, and no report line either — a count of a ledger nobody is collecting is not a report of anything.
        if audit.followed.is_some() || !audit.offers.is_empty() || !audit.line.is_empty() {
            if let Some(old) = audit.followed.take() {
                outside.unfollow(&old);
            }
            audit.offers.clear();
            audit.line.clear();
            audit.direct_done = false;
            audit.read_stamp = None;
            audit.generation = 0;
        }
        return;
    };
    if audit.followed.as_deref() != Some(folder) {
        if let Some(old) = audit.followed.take() {
            outside.unfollow(&old);
        }
        outside.follow(folder, &[LEDGER_FILE]);
        audit.followed = Some(folder.to_path_buf());
        audit.direct_done = false;
        audit.read_stamp = None;
        audit.generation = 0;
    }
    let generation = outside.generation(folder);
    if generation == 0
        && let Some(why) = outside.failure(folder)
    {
        refuse(&mut audit, format!("the project index cannot follow {}: {why}; the ledger is read only when the row asks", folder.display()));
    }
    if audit.direct_done && (generation == 0 || generation == audit.generation) {
        return;
    }
    let stamp = outside
        .snapshot(folder)
        .and_then(|listing| listing.files.iter().find(|(name, _)| name == LEDGER_FILE).map(|(_, stamp)| *stamp))
        .filter(|_| generation != 0);
    if audit.direct_done && stamp == audit.read_stamp {
        audit.generation = generation;
        return;
    }
    let path = Store::new(folder.to_path_buf()).ledger_path();
    let read = match read_ledger(&path) {
        Ok(Some(read)) => read,
        Ok(None) => {
            audit.direct_done = true;
            audit.generation = generation;
            audit.read_stamp = stamp;
            return;
        }
        Err(why) => {
            refuse(&mut audit, why);
            // Not recorded as read, so the next move of the index reads it again.
            audit.direct_done = true;
            audit.generation = generation;
            audit.read_stamp = None;
            return;
        }
    };
    audit.refused = None;
    audit.direct_done = true;
    audit.generation = generation;
    audit.read_stamp = stamp;
    audit.this_week = answered_this_week(&read, now_ms());
    // **The same reading makes the report's line** (DL-08, #467), so the count on screen and the count in `report.md` cannot differ.
    audit.line = crate::label_report::line(&crate::label_report::summary(&read));
    let waiting = WEEKLY_TARGET.saturating_sub(audit.this_week).max(1);
    let mut offers = pick(&read, waiting, read.lines.len() as u64);
    // The question on screen stays first: a new look must not take it from under the person's hand.
    if let Some(first) = audit.offers.first().cloned()
        && offers.iter().any(|o| o.is(&first))
    {
        offers.retain(|o| !o.is(&first));
        offers.insert(0, first);
    }
    audit.offers = offers;
}

/// **A stored picture as an image**, or `None` when it cannot be read.
fn picture(images: &mut Assets<Image>, folder: &Path, image: &ImageRef) -> Option<Handle<Image>> {
    let bytes = std::fs::read(Store::new(folder.to_path_buf()).image_path(&image.sha256)).ok()?;
    let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    let (width, height) = decoded.dimensions();
    let mut picture = Image::new(
        bevy::render::render_resource::Extent3d { width, height, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        decoded.into_raw(),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    picture.sampler = ImageSampler::linear();
    Some(images.add(picture))
}

/// **Words the view reads**, in `words/audit_view.yaml`: the question's header, why it was asked, the pictures' names, the answers and the report's label.
const VIEW: &str = "audit_view";
const HEADER: Word = Word("audit_view.header(done,target,waiting)");
const WHY_SPLIT: Word = Word("audit_view.why_split");
const WHY_RANDOM: Word = Word("audit_view.why_random");
const BEFORE: Word = Word("audit_view.before");
const AFTER: Word = Word("audit_view.after");
const NO_PICTURE: Word = Word("audit_view.no_picture(side)");
const LABELS: Word = Word("audit_view.labels");
const YES: Word = Word("audit_view.yes");
const NO: Word = Word("audit_view.no");
const SKIP: Word = Word("audit_view.skip");
const REQUIRED_WORDS: &[Word] = &[HEADER, WHY_SPLIT, WHY_RANDOM, BEFORE, AFTER, NO_PICTURE, LABELS, YES, NO, SKIP];

/// **The question on screen follows the ledger**, read again when the question, its place in the queue or the week's count moves. The pictures are
/// decoded only while the container is there, as the row was built only then: a decode is 128 ms a frame measured on this Mac.
fn follow_the_audit(
    ledger: Option<Res<TurnLedger>>,
    mut images: ResMut<Assets<Image>>,
    audit: Res<Audit>,
    mut store: ResMut<AuditShown>,
    words: Res<Words>,
    containers: Query<(), With<AuditRows>>,
) {
    let now = audit.offers.first().map(|o| (o.turn.clone(), o.question.clone(), audit.offers.len(), audit.this_week));
    let wanted = if containers.is_empty() { None } else { now };
    if store.key == wanted {
        return;
    }
    store.key = wanted.clone();
    store.shown = None;
    if wanted.is_none() {
        return;
    }
    let (Some(offer), Some(folder)) = (audit.offers.first().cloned(), ledger.as_deref().and_then(TurnLedger::folder)) else {
        return;
    };
    let before = offer.before.as_ref().and_then(|image| picture(&mut images, folder, image));
    let after = offer.after.as_ref().and_then(|image| picture(&mut images, folder, image));
    let (done, target, waiting) = (audit.this_week.to_string(), WEEKLY_TARGET.to_string(), audit.offers.len().to_string());
    let header = words.format(HEADER, &[("done", done.as_str()), ("target", target.as_str()), ("waiting", waiting.as_str())]);
    let why = match offer.why {
        Why::Split => WHY_SPLIT,
        Why::Random => WHY_RANDOM,
    };
    store.shown = Some(Shown { header, why: words.text(why).to_owned(), text: offer.text.clone(), before, after });
}

/// **The view is mounted under the container while the container is there**, and only then: the view's one root, the container's one child.
fn mount_the_audit(mut commands: Commands, containers: Query<Entity, With<AuditRows>>, mounts: Query<(), With<AuditMount>>) {
    if !mounts.is_empty() {
        return;
    }
    let Ok(container) = containers.single() else {
        return;
    };
    commands.spawn((
        ViewRoot { view: VIEW.to_owned() },
        AuditMount,
        crate::view_widgets::mount_node(),
        ChildOf(container),
    ));
}

/// **A picture takes its image** once the question has one, set once per question and not again.
fn fill_the_pictures(store: Res<AuditShown>, mut pictures: Query<(&AuditPicture, &mut ImageNode)>) {
    let Some(shown) = store.shown.as_ref() else {
        return;
    };
    for (slot, mut node) in &mut pictures {
        let handle = match slot.0 {
            Side::Before => shown.before.as_ref(),
            Side::After => shown.after.as_ref(),
        };
        let Some(handle) = handle else {
            continue;
        };
        if node.image.id() != handle.id() {
            node.image = handle.clone();
        }
    }
}

/// **The view's state**: the question on screen, the report's line, and the three answers with their words.
fn audit_view_state(audit: Res<Audit>, store: Res<AuditShown>, words: Res<Words>) -> Value {
    let answers: Vec<Value> = [(AuditButton::Yes, YES), (AuditButton::No, NO), (AuditButton::Skip, SKIP)]
        .into_iter()
        .map(|(kind, word)| json!({"answer": kind.word(), "label": words.text(word)}))
        .collect();
    let now = store.shown.as_ref();
    let before = now.and_then(|s| s.before.as_ref());
    let after = now.and_then(|s| s.after.as_ref());
    json!({
        "shown": now.is_some(),
        "header": now.map_or("", |s| s.header.as_str()),
        "why": now.map_or("", |s| s.why.as_str()),
        "text": now.map_or("", |s| s.text.as_str()),
        "has_before": before.is_some(),
        "has_after": after.is_some(),
        "before_label": side_label(&words, BEFORE, before),
        "after_label": side_label(&words, AFTER, after),
        "has_line": !audit.line.is_empty(),
        "line": audit.line.as_str(),
        "answers": answers,
    })
}

/// The side's name, with "no picture" beside it when the question has none.
fn side_label(words: &Words, side: Word, picture: Option<&Handle<Image>>) -> String {
    match picture {
        Some(_) => words.text(side).to_owned(),
        None => words.format(NO_PICTURE, &[("side", words.text(side))]),
    }
}

/// **An answer's press**: the pressed button's answer, on the same path the keys take.
fn audit_view_answer(call: In<ViewCall>, buttons: Query<&AuditButton>, mut answers: ResMut<Answers>) -> Result<(), String> {
    let kind = buttons.get(call.node).map_err(|_| "audit_view_answer: the pressed node is not an answer".to_owned())?;
    answers.0.push(*kind);
    Ok(())
}

/// **The view's marks, data mark, source, verb and words**, registered once by `AuditPlugin`.
fn register_the_view(app: &mut App) {
    app.view_mark::<AuditRow>("audit_row");
    app.view_mark::<ReportLine>("audit_report_line");
    app.view_data_mark::<AuditButton>("audit_button");
    app.add_view_source("audit_view_state", audit_view_state);
    app.add_view_verb("audit_view_answer", audit_view_answer);
    app.require_words(REQUIRED_WORDS);
}

/// The host widgets of the view's two pictures, registered by `view_widgets::register`.
pub fn register(r: &mut ViewRegistry) {
    r.widget("audit_before_picture", |e, _: &NoProps, _| put_the_picture_on(e, Side::Before));
    r.widget("audit_after_picture", |e, _: &NoProps, _| put_the_picture_on(e, Side::After));
}

/// **A picture's box**: blank until `fill_the_pictures` sets its image.
fn put_the_picture_on(e: &mut EntityCommands, side: Side) {
    e.insert((bevy_gooey::image_box(Handle::default(), PICTURE), AuditPicture(side)));
}

/// **`Y`, `N` and `S` answer the question on screen** under the conditions in the module's words.
fn answer_on_the_keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    workspace: Option<Res<crate::workspace::Workspace>>,
    confirm: Option<Res<crate::confirm::Confirm>>,
    focus: Option<Res<bevy::input_focus::InputFocus>>,
    windows: Query<(), With<bevy::window::PrimaryWindow>>,
    audit: Res<Audit>,
    mut answers: ResMut<Answers>,
) {
    // **A window is not a text field** (#466). Bevy's input dispatch puts the primary window in `InputFocus` at
    // startup and leaves it there, so the plain `f.get().is_some()` guard refused every answer for the whole
    // session on a real editor — measured on big's gate build (2026-11-16): arriving by `Ctrl+9` or a command left
    // `current_focus` as the window and `Y`, `N` and `S` wrote nothing, while arriving by a click (which clears the
    // focus) wrote all three. The guard is about a text field having the keyboard, so only a focused **element**
    // counts: the window means nobody in particular does.
    let element_has_the_keyboard = focus
        .as_deref()
        .and_then(bevy::input_focus::InputFocus::get)
        .is_some_and(|focused| !windows.contains(focused));
    if workspace.is_none_or(|w| *w != crate::workspace::Workspace::Agent)
        || audit.offers.is_empty()
        || confirm.is_some_and(|c| c.is_open())
        || element_has_the_keyboard
        || keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight, KeyCode::AltLeft, KeyCode::AltRight])
    {
        return;
    }
    for (code, kind) in [(KeyCode::KeyY, AuditButton::Yes), (KeyCode::KeyN, AuditButton::No), (KeyCode::KeyS, AuditButton::Skip)] {
        if crate::confirm::take(&mut keys, code) {
            answers.0.push(kind);
        }
    }
}

/// **Write the answers**, in order: each is a line in the ledger, and the next question follows.
fn write_the_answers(mut answers: ResMut<Answers>, mut audit: ResMut<Audit>, mut ledger: Option<ResMut<TurnLedger>>) {
    for kind in std::mem::take(&mut answers.0) {
        if audit.offers.is_empty() {
            break;
        }
        let offer = audit.offers.remove(0);
        if let Some(ledger) = ledger.as_deref_mut() {
            ledger.audit_answered(&offer.turn, &offer.question, kind.word(), offer.why.word());
        }
        audit.this_week += 1;
        // **The next question follows the answer** (#466), not the index's next listing of the ledger: the read is owed at once, so the
        // person's key is never a key that did nothing. (Measured at 15 fps under the old five-second clock: answering three questions in a
        // row left the row on each question for up to five seconds.) The index then reads the ledger once more when it has seen the line.
        audit.direct_done = false;
    }
}

/// **The audit's plugin.**
pub struct AuditPlugin;

impl Plugin for AuditPlugin {
    fn build(&self, app: &mut App) {
        crate::project_index::ensure_outside(app);
        app.init_resource::<Audit>().init_resource::<Answers>().init_resource::<AuditShown>();
        register_the_view(app);
        app.add_systems(
            Update,
            (
                answer_on_the_keys.after(crate::confirm::ConfirmKeys).before(crate::keys::Phase::Sense),
                (write_the_answers, look_at_the_ledger).chain(),
            ),
        );
        app.add_systems(Update, follow_the_audit.after(look_at_the_ledger).before(ViewSet::Bind));
        app.add_systems(Update, mount_the_audit.after(crate::view_host::sync_views).before(ViewSet::Bind));
        app.add_systems(Update, fill_the_pictures.after(ViewSet::Bind));
    }
}
