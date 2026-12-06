//! **The editor's side of the decision-model setting** (DM-03, #454).
//!
//! Which decision model is asked is one setting, `decision_model`: Local (d3-flash on the LAN) or Remote (Perplexity's, through
//! OpenRouter). Everything that asks one reads it through [`Source`], which reads the settings layers off disk with
//! [`bevy_oracle::Endpoints::resolve`], the same resolver the MCP server calls, so the editor and the agent cannot choose
//! two models. Nothing reads an endpoint from the process environment or a project's `.env`; the one environment variable left is
//! `OPENROUTER_API_KEY`, which is a key and not a setting.
//!
//! **The status LED.** The top bar, at its far end after the title, carries one LED with the model's name: [`LedState::Live`] when the last
//! request was answered, `Busy` while one is out, `Failed` with the reason in its tooltip, and `Off` when nothing has been asked
//! of the model that is chosen now. Every request the editor makes goes through a [`Tracked`] transport, which writes the
//! [`DecisionLink`] the LED reads, so the light is a record of round trips that happened, never a guess. Remote chosen with no key
//! is the one failure known without a request, and the LED says it at once.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_gooey::{Led, LedState, LedWord, Tooltip, ViewRoot};
use bevy_oracle::{Config, DecisionModel, Endpoints, Error, Live, REMOTE_WITHOUT_KEY, Request, Resolved, Response, Transport};

use crate::settings::{EditorSettings, UserSettingsFile};
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// What the last requests found out, shared by every thread that asks (a labeller's task, an after-edit check's thread).
#[derive(Clone, Debug, Default)]
pub struct DecisionLink(Arc<Mutex<LinkState>>);

#[derive(Debug, Default)]
struct LinkState {
    /// Requests out now.
    in_flight: usize,
    /// How the last one ended.
    last: Option<Outcome>,
}

#[derive(Clone, Debug, PartialEq)]
struct Outcome {
    /// The choice the request was made under; `None` when the choice itself could not be read.
    site: Option<DecisionModel>,
    /// The model the answer named.
    model: Option<String>,
    /// Why it failed, or `None` when it was answered.
    failure: Option<String>,
}

/// **What the light says now**, for the model chosen now.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub light: LedState,
    /// The model that last answered, when it answered.
    pub model: Option<String>,
    /// Why the last request failed.
    pub failure: Option<String>,
}

impl DecisionLink {
    fn state(&self) -> MutexGuard<'_, LinkState> {
        // A thread that panicked mid-request leaves the light as it was: poisoning is not a reason to stop painting it.
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A request goes out.
    pub fn begin(&self) {
        self.state().in_flight += 1;
    }

    /// The request was answered, by `model` when the answer named it.
    pub fn answered(&self, site: DecisionModel, model: Option<String>) {
        let mut s = self.state();
        s.in_flight = s.in_flight.saturating_sub(1);
        s.last = Some(Outcome { site: Some(site), model, failure: None });
    }

    /// The request ended without an answer, for `reason`.
    pub fn failed(&self, site: DecisionModel, reason: String) {
        let mut s = self.state();
        s.in_flight = s.in_flight.saturating_sub(1);
        s.last = Some(Outcome { site: Some(site), model: None, failure: Some(reason) });
    }

    /// A request was refused before it was made (no key, an unreadable settings file): no request to count.
    pub fn refused(&self, site: Option<DecisionModel>, reason: String) {
        self.state().last = Some(Outcome { site, model: None, failure: Some(reason) });
    }

    /// **The light for `chosen`**: busy while a request is out; otherwise how the last one ended, if it was made under
    /// this choice. After a switch from Local to Remote the light is `Off` until Remote has been asked, and never Local's
    /// answer.
    pub fn seen(&self, chosen: DecisionModel) -> Seen {
        let s = self.state();
        if s.in_flight > 0 {
            return Seen { light: LedState::Busy, model: None, failure: None };
        }
        match &s.last {
            Some(o) if o.site.is_none_or(|site| site == chosen) => match &o.failure {
                Some(why) => Seen { light: LedState::Failed, model: None, failure: Some(why.clone()) },
                None => Seen { light: LedState::Live, model: o.model.clone(), failure: None },
            },
            _ => Seen { light: LedState::Off, model: None, failure: None },
        }
    }
}

/// **The editor's decision state**: where each choice goes and the light. Inserted by `main` with the key from the environment; a
/// test's editor has the shipped endpoints and no key, or inserts its own (stand-in servers).
#[derive(Resource, Clone, Debug, Default)]
pub struct DecisionState {
    pub endpoints: Endpoints,
    pub link: DecisionLink,
}

/// **Everything a request needs to know which model to ask**, as a value a task or a thread can carry.
#[derive(Clone, Debug)]
pub struct Source {
    /// The person's settings file; `None` in a test's editor, which then has the built-in default (Local).
    pub user_file: Option<PathBuf>,
    pub endpoints: Endpoints,
    pub link: DecisionLink,
}

impl Source {
    /// **Which model is chosen for the project at `root`, and its configuration.** The refusal ([`Error::RemoteWithoutKey`] or
    /// an unreadable settings file) lights the LED as failed and is returned; it is never answered by the other model.
    pub fn resolve(&self, root: &Path) -> Result<Resolved, Error> {
        let resolved = self.endpoints.resolve(self.user_file.as_deref(), Some(&bevy_oracle::project_file(root)));
        if let Err(e) = &resolved {
            let site = matches!(e, Error::RemoteWithoutKey).then_some(DecisionModel::Remote);
            self.link.refused(site, e.to_string());
        }
        resolved
    }

    /// **The process's own source**: the person's real settings file, the shipped endpoints and the key in the environment, with
    /// a light of its own. What the binary builds; an operation dispatched with no editor in hand ([`crate::ops::Ctx::decisions`] is
    /// `None`) asks through it.
    pub fn process() -> Source {
        Source { user_file: crate::settings::user_file(), endpoints: Endpoints::from_env(), link: DecisionLink::default() }
    }

    /// The configuration for the project at `root`.
    pub fn config(&self, root: &Path) -> Result<Config, Error> {
        self.resolve(root).map(|r| r.config)
    }

    /// **A transport for the project at `root` that always works as a value**: [`Tracked`] when the choice can be asked, and one that
    /// refuses every request with the reason when it cannot (Remote with no key, a settings file that does not read). For a thread
    /// that runs a whole batch of checks and reports each one's own failure, instead of one error before any.
    pub fn asking(&self, root: &Path) -> Box<dyn Transport + Send> {
        match self.transport(root) {
            Ok(tracked) => Box::new(tracked),
            Err(e) => Box::new(Refusing(e)),
        }
    }

    /// **The transport for the project at `root`**: [`Live`] for the chosen model, writing the light as it goes.
    pub fn transport(&self, root: &Path) -> Result<Tracked, Error> {
        Ok(Tracked { inner: Live::new(self.config(root)?), link: self.link.clone() })
    }
}

/// A [`Live`] transport that writes the [`DecisionLink`]: busy when a request goes out, then answered or failed.
pub struct Tracked {
    inner: Live,
    link: DecisionLink,
}

impl Transport for Tracked {
    fn endpoint(&self) -> String {
        self.inner.endpoint()
    }

    fn site(&self) -> DecisionModel {
        self.inner.site()
    }

    fn send(&self, request: &Request) -> Result<Response, Error> {
        let site = self.inner.site();
        self.link.begin();
        let sent = self.inner.send(request);
        match &sent {
            Ok(response) => self.link.answered(site, response.model.clone()),
            Err(e) => self.link.failed(site, e.to_string()),
        }
        sent
    }
}

/// **A transport for a choice that cannot be asked**: every request is refused with the reason, and nothing is sent anywhere.
pub struct Refusing(Error);

impl Transport for Refusing {
    fn endpoint(&self) -> String {
        "the chosen decision model".to_owned()
    }

    fn send(&self, _: &Request) -> Result<Response, Error> {
        Err(match &self.0 {
            Error::RemoteWithoutKey => Error::RemoteWithoutKey,
            Error::Settings(problem) => Error::Settings(problem.clone()),
            other => Error::Invalid(other.to_string()),
        })
    }
}

/// **The source, for a system**: the state resource and the person's settings file, which a test's editor does not have.
#[derive(SystemParam)]
pub struct Decisions<'w> {
    state: Option<Res<'w, DecisionState>>,
    user: Option<Res<'w, UserSettingsFile>>,
}

impl Decisions<'_> {
    pub fn source(&self) -> Source {
        let state = self.state.as_deref().cloned().unwrap_or_default();
        Source { user_file: self.user.as_ref().map(|f| f.0.clone()), endpoints: state.endpoints, link: state.link }
    }
}

/// The word on the LED: the model that answered when one did (without its provider), else the chosen model's own name.
fn led_name(chosen: DecisionModel, seen: &Seen) -> String {
    match &seen.model {
        Some(model) => model.rsplit_once('/').map_or(model.as_str(), |(_, name)| name).to_owned(),
        None => chosen.name().to_owned(),
    }
}

/// **What the status LED shows**, from the person's choice, whether a key is set, and what the link saw.
#[derive(Clone, Debug, PartialEq)]
pub struct LedView {
    pub state: LedState,
    /// The model's name, the word beside the dot.
    pub name: String,
    /// Words for the hover: the state, where it runs and the reason a failure gives.
    pub tooltip: String,
}

/// The words the LED and its hover say (`words/decision_model.yaml`).
const TIP: Word = Word("decision_model.tip(name, chosen, said)");
const SAID_FAILED: Word = Word("decision_model.said_failed(reason)");
const SAID_BUSY: Word = Word("decision_model.said_busy");
const SAID_LIVE: Word = Word("decision_model.said_live");
const SAID_OFF: Word = Word("decision_model.said_off");
const NO_REASON: Word = Word("decision_model.no_reason");
/// The view the band's chip is, LED included (`views/decision_chip.yaml`).
const CHIP_VIEW: &str = "decision_chip";

/// The LED for `chosen`. **Remote chosen with no key is failed at once**, with the sentence a decision is refused with.
pub fn led_view(words: &Words, chosen: DecisionModel, key_set: bool, seen: &Seen) -> LedView {
    let name = led_name(chosen, seen);
    let (state, said) = if chosen == DecisionModel::Remote && !key_set {
        (LedState::Failed, words.format(SAID_FAILED, &[("reason", REMOTE_WITHOUT_KEY)]))
    } else {
        match seen.light {
            LedState::Busy => (LedState::Busy, words.text(SAID_BUSY).to_owned()),
            LedState::Live => (LedState::Live, words.text(SAID_LIVE).to_owned()),
            LedState::Failed => {
                let reason = seen.failure.as_deref().unwrap_or_else(|| words.text(NO_REASON));
                (LedState::Failed, words.format(SAID_FAILED, &[("reason", reason)]))
            }
            LedState::Off => (LedState::Off, words.text(SAID_OFF).to_owned()),
        }
    };
    let tooltip = words.format(TIP, &[("name", &name), ("chosen", &chosen.to_string()), ("said", &said)]);
    LedView { state, name, tooltip }
}

/// The LED's wrapper, which carries the tooltip: an LED itself takes no pointer. It is the mark `decision_chip` on the row of `views/decision_chip.yaml`,
/// whose hook gives the row its hover (empty until `paint_the_led` writes the chosen model's sentence, which it does on the next frame), the pointer and its name.
#[derive(Component, Default)]
#[component(on_add = dress_the_chip)]
pub struct DecisionLedChip;

fn dress_the_chip(mut world: bevy::ecs::world::DeferredWorld, bevy::ecs::lifecycle::HookContext { entity, .. }: bevy::ecs::lifecycle::HookContext) {
    world.commands().entity(entity).insert((Pickable::default(), Tooltip { text: String::new(), shortcut: None }, Name::new("decision model")));
}

/// **The status band's decision-model LED** (DM-03, #454; moved from the top bar by #514): [`Led`] on it, the model's name as its label. It is the mark
/// `decision_led` of `views/decision_chip.yaml`, and stands at the band's rung.
#[derive(Component, Default)]
#[component(on_add = size_the_led)]
pub struct DecisionLed;

fn size_the_led(mut world: bevy::ecs::world::DeferredWorld, bevy::ecs::lifecycle::HookContext { entity, .. }: bevy::ecs::lifecycle::HookContext) {
    world.commands().entity(entity).insert(bevy_gooey::LedSize(crate::chrome::BAND_LED_STEP));
}

/// Where the LED's chip is mounted in the band, named for the shipped default until [`paint_the_led`] reads the setting. Its view is mounted by `mount_the_chip` once
/// the editor's views are read: the band is built the frame the editor opens, which may be before they are. **The mount stands in the band's order at its own
/// width**: a bare `ViewRoot` fills its host and would stand on top of the Agent label before it.
pub fn chip() -> impl Bundle {
    (DecisionChipMount, crate::view_widgets::mount_node())
}

/// The mount the chip's view stands on.
#[derive(Component)]
pub struct DecisionChipMount;

/// **Mount the chip's view on each mount that has none**, after the views are read: gooey refuses a `ViewRoot` added while the definitions are empty.
fn mount_the_chip(mut commands: Commands, mounts: Query<Entity, (With<DecisionChipMount>, Without<ViewRoot>)>) {
    for mount in &mounts {
        commands.entity(mount).try_insert(ViewRoot { view: CHIP_VIEW.to_owned() });
    }
}

/// **Keep the LED what the setting and the link say**, each write only on a difference.
pub fn paint_the_led(
    settings: Option<Res<EditorSettings>>,
    state: Option<Res<DecisionState>>,
    wording: Res<Words>,
    mut chips: Query<&mut Tooltip, With<DecisionLedChip>>,
    mut leds: Query<(&mut Led, &Children), With<DecisionLed>>,
    mut words: Query<&mut Text, Without<LedWord>>,
) {
    let chosen = settings.map_or_else(DecisionModel::default, |s| s.decision_model);
    let fallback;
    let state = match state.as_deref() {
        Some(state) => state,
        None => {
            fallback = DecisionState::default();
            &fallback
        }
    };
    let view = led_view(&wording, chosen, state.endpoints.key.is_some(), &state.link.seen(chosen));
    for mut tip in &mut chips {
        if tip.text != view.tooltip {
            tip.text.clone_from(&view.tooltip);
        }
    }
    for (mut led, children) in &mut leds {
        if led.0 != view.state {
            led.0 = view.state;
        }
        for child in children.iter() {
            if let Ok(mut text) = words.get_mut(child)
                && text.0 != view.name
            {
                text.0.clone_from(&view.name);
            }
        }
    }
}

/// **The LED draws its dot and the model's name, not its state word**: the hover says the state in a sentence, and the bar beside it
/// has little room. The word stays in the world (hidden, not removed), so the LED keeps its accessible state name and a test reads it.
fn quiet_the_word(leds: Query<&Children, With<DecisionLed>>, mut words: Query<&mut Node, With<LedWord>>) {
    for children in &leds {
        for child in children.iter() {
            if let Ok(mut word) = words.get_mut(child)
                && word.display != Display::None
            {
                word.display = Display::None;
            }
        }
    }
}

/// Registers the state and paints the LED.
pub struct DecisionModelPlugin;

impl Plugin for DecisionModelPlugin {
    fn build(&self, app: &mut App) {
        crate::chrome_files::ensure(app);
        crate::view_host::ensure(app);
        crate::words::ensure(app);
        app.view_mark::<DecisionLed>("decision_led").view_mark::<DecisionLedChip>("decision_chip");
        app.require_words(&[TIP, SAID_FAILED, SAID_BUSY, SAID_LIVE, SAID_OFF, NO_REASON]);
        app.init_resource::<DecisionState>()
            .add_systems(
                Update,
                (
                    mount_the_chip.after(crate::view_host::sync_views),
                    paint_the_led.after(crate::settings::sync_settings),
                    quiet_the_word,
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// **A stand-in System One server that answers every request once**, and its URL.
    fn stand_in() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let url = format!("http://{}/v1/systemone", listener.local_addr().expect("an address"));
        std::thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut req = Vec::new();
            let mut buf = [0u8; 8192];
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                let Some(end) = req.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                let head = String::from_utf8_lossy(&req[..end]).to_ascii_lowercase();
                let len = head.lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
                if req.len() >= end + 4 + len {
                    break;
                }
            }
            let body = r#"{"model":"d3-flash","answers":{"ready":{"type":"noul","noul":0.9}}}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        });
        url
    }

    fn source(local: String) -> Source {
        Source { user_file: None, endpoints: Endpoints { local, ..Endpoints::default() }, link: DecisionLink::default() }
    }

    fn one_question() -> Request {
        Request::new("ready").with_question("ready", bevy_oracle::Question::noul("Answer yes."))
    }

    /// **The light is a record of round trips that happened**: nothing asked is `Off`; an answer from a stand-in server lights `Live` with
    /// the model the answer named; a closed port lights `Failed` with the transport's reason, naming the endpoint; and a light kept for
    /// Local says nothing about Remote.
    #[test]
    fn tracked_send_records_the_answer_and_the_closed_port() {
        let root = std::env::temp_dir();
        let answering = source(stand_in());
        assert_eq!(answering.link.seen(DecisionModel::Local).light, LedState::Off, "nothing has been asked yet");
        let transport = answering.transport(&root).expect("Local needs no key");
        transport.send(&one_question()).expect("the stand-in answers");
        let seen = answering.link.seen(DecisionModel::Local);
        assert_eq!((seen.light, seen.model.as_deref()), (LedState::Live, Some("d3-flash")), "{seen:?}");
        assert_eq!(answering.link.seen(DecisionModel::Remote).light, LedState::Off, "Local's answer is not Remote's");

        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
            l.local_addr().expect("an address").port()
        };
        let down = source(format!("http://127.0.0.1:{closed}/v1/systemone"));
        let transport = down.transport(&root).expect("Local needs no key");
        assert!(transport.send(&one_question()).is_err(), "nothing is listening");
        let seen = down.link.seen(DecisionModel::Local);
        assert_eq!(seen.light, LedState::Failed, "{seen:?}");
        assert!(seen.failure.as_deref().is_some_and(|why| why.contains(&closed.to_string())), "the reason names the endpoint: {seen:?}");
    }
}

#[cfg(test)]
mod remote_tests {
    /// **The Remote choice is not dialled by the labeller's preflight**, so a name that does not resolve is never reported as a
    /// machine "serving the model" (DM-03 review).
    #[test]
    fn a_remote_config_is_left_to_the_request() {
        let remote = bevy_oracle::Config {
            protocol: bevy_oracle::Protocol::OpenRouter,
            endpoint: "https://nowhere.invalid/api/alpha/decisions".into(),
            ..bevy_oracle::Config::default()
        };
        assert_eq!(crate::decide_labels::probe(&remote), crate::decide_labels::Reach::Ready);
    }
}
