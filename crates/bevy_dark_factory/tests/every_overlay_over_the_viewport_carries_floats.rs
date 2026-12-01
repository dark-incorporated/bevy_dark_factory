//! **Every node drawn out of the flow over the viewport carries `chrome::Floats`** (NS-25, #727).
//!
//! `rects.art_share_net` is the art less the union of the nodes marked `Floats`, so a chip that draws over the map and
//! forgets the marker makes the editor report more art than the person can see. The Proposal says the marker is on
//! *every* node drawn out of flow over the viewport, and "every later overlay", so this audit holds the rule rather
//! than the four spawns it happened to be written against.
//!
//! **What it does**: boots the editor, in Work and in Look, and opens what it can open — the journal, the console and
//! the profile — then walks every node under the viewport (and every root) with `PositionType::Absolute` and a laid-out
//! area intersecting the viewport, and fails naming each one that lacks `Floats`.
//!
//! **The exceptions are named, with their reason**: a node drawn over the viewport on purpose and not counted against
//! the art. Each is a `(marker name, why)` pair below; a new absolute node over the art fails until someone either marks
//! it or writes its reason here, which is the point.
//!
//! **What the walk tests is `PositionType::Absolute`**, which is what `bevy_gooey::placed` and every hand-written
//! overlay are; a `GlobalZIndex` is how a node is *ordered* once it is out of the flow, not a second way of being out
//! of it, so this audit does not test it. A node that is absolute, laid out over the art and neither marked nor
//! excused below is what fails.
//!
//! **Two skips, both stated**: a marked chip's own descendants (counted once, through the chip), and a node whose box
//! lies **inside a docked panel's box** — a docked panel does not overlap the viewport, and gooey's `panel()` sets no
//! `Overflow`, so a child that *spills* past its panel is drawn over the art and is **not** skipped: the test is the
//! geometry, not the ancestry.

use bevy::prelude::*;
use bevy::ui::ComputedNode;

use bevy_dark_factory::chrome::{Floats, Frame, PanelWidth};
use bevy_dark_factory::follow::LookChipNode;
use bevy_dark_factory::shell_view::ShellView;

use crate::fixtures;

/// How many frames a door, an overlay or a fold is given to lay out.
const SETTLE_FRAMES: usize = 14;

/// **A node drawn over the art that is not counted against it**, by the name a reader sees, with why.
///
/// Each entry is a decision, not an oversight: the marker means "this covers the art, so the art's net share is
/// smaller", and a node that is a *pointer* (a caret, a drag ghost) or *the map itself* is not a thing a person loses
/// art to.
#[derive(Clone, Copy)]
enum Excused {
    /// `chrome::ArrangementDock`: the map's own drop surface.
    ArrangementDock,
}

/// **The nodes drawn over the art that are not counted against it**, each a component the walk can see and a reason a
/// reader can weigh. `unmarked` **consults every entry**, so a name in this table is a name the audit skips; the audit's
/// own green therefore cannot hide a node behind an entry nobody reads.
const NOT_COUNTED: [(Excused, &str); 1] = [(
    Excused::ArrangementDock,
    "it covers the viewport because it is the map's own drop surface — a piece let go on the art lands on it, so it is the art rather than a chip over it",
)];

/// **Is this node excused, and by which entry?**
fn excused(app: &App, entity: Entity) -> Option<&'static str> {
    let carries = |entry: Excused| match entry {
        Excused::ArrangementDock => app.world().get::<bevy_dark_factory::chrome::ArrangementDock>(entity).is_some(),
    };
    NOT_COUNTED.iter().find(|(entry, _)| carries(*entry)).map(|(_, why)| *why)
}

fn room(tag: &str) -> std::path::PathBuf {
    fixtures::Fixture::new(&format!("floats_{tag}"))
        .side(16.0)
        .descriptor("site/wall", "alpha")
        .place("site/wall", (1.5, 1.5))
        .build("m")
}

fn editor(root: &std::path::Path) -> App {
    let mut app = bevy_dark_factory::harness::build_headless(root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    let scale = bevy_dark_factory::style::metrics().layout.ui_scale;
    bevy_dark_factory::harness::resize_surface(&mut app, (1600.0 * scale) as u32, (1000.0 * scale) as u32)
        .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    app
}

/// A node's rect in logical px, `None` when it has no area.
fn rect(app: &App, entity: Entity) -> Option<Rect> {
    let node = app.world().get::<ComputedNode>(entity)?;
    let at = app.world().get::<bevy::ui::UiGlobalTransform>(entity)?;
    let scale = node.inverse_scale_factor();
    let size = node.size() * scale;
    (size.x > 0.0 && size.y > 0.0).then(|| Rect::from_center_size(at.translation * scale, size))
}

/// **What a node is called in a failure**: its accessible name, or its first text, or its marker's type name.
fn name_of(app: &App, entity: Entity) -> String {
    if let Some(label) = app.world().get::<AccessibleLabel>(entity) {
        return format!("`{}`", label.0);
    }
    let mut queue = std::collections::VecDeque::from([entity]);
    let mut seen = 0;
    while let Some(at) = queue.pop_front() {
        seen += 1;
        if seen > 8 {
            break;
        }
        if let Some(text) = app.world().get::<Text>(at)
            && !text.0.trim().is_empty()
        {
            let words: String = text.0.chars().take(48).collect();
            return format!("“{words}”");
        }
        if let Some(kids) = app.world().get::<Children>(at) {
            queue.extend(kids.iter());
        }
    }
    let short = format!("{entity:?}");
    if app.world().get::<LookChipNode>(entity).is_some() {
        return "the Night Shift cue".to_owned();
    }
    format!("a node {short}")
}

/// **The absolute nodes over the art with no `Floats`** — the audit's whole answer, so the sweep and the test read one
/// rule.
fn unmarked(app: &mut App) -> Vec<String> {
    let frame = app.world().resource::<Frame>();
    let (viewport_entity, root) = (frame.viewport, frame.root);
    // **The viewport is laid out, or there is nothing to audit.** A fallback rect would compare every node against a
    // window nobody measured and pass vacuously; the failure names the cell instead.
    let viewport = rect(app, viewport_entity).unwrap_or_else(|| {
        panic!("the frame's `ViewportSlot` laid out to nothing, so no node can be compared with the art")
    });
    // **Every node in the tree**, then narrowed: a viewport descendant or a root that is drawn over the art.
    let all: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<Node>>();
        q.iter(world).collect()
    };
    let mut out = Vec::new();
    for entity in all {
        let Some(node) = app.world().get::<Node>(entity) else { continue };
        // **Out of the flow**: an absolute node, which is what `bevy_gooey::placed` and every hand-written overlay is.
        if node.position_type != PositionType::Absolute || node.display == Display::None {
            continue;
        }
        // **Hidden is not drawing**: a closed journal's `Shown(false)` writes `Display::None`, caught above, and a
        // `Visibility::Hidden` node covers nothing.
        if app.world().get::<Visibility>(entity).is_some_and(|v| *v == Visibility::Hidden) {
            continue;
        }
        let Some(r) = rect(app, entity) else { continue };
        let cut = viewport.intersect(r);
        if cut.width() <= 0.0 || cut.height() <= 0.0 {
            continue;
        }
        if app.world().get::<Floats>(entity).is_some() {
            continue;
        }
        // **The first thing up the tree decides where the node stands**: a marked chip (so its words and buttons are
        // that chip's content, already counted once), a panel (see below), the viewport (over the art), or the frame's
        // root (a shell overlay).
        let mut at = entity;
        let mut verdict: Option<&'static str> = None;
        let mut panel: Option<Entity> = None;
        while let Some(parent) = app.world().get::<ChildOf>(at).map(ChildOf::parent) {
            if app.world().get::<Floats>(parent).is_some() {
                verdict = Some("chip");
                break;
            }
            if app.world().get::<PanelWidth>(parent).is_some() {
                verdict = Some("panel");
                panel = Some(parent);
                break;
            }
            if parent == viewport_entity {
                verdict = Some("art");
                break;
            }
            if parent == root {
                verdict = Some("shell");
                break;
            }
            at = parent;
        }
        // **A panel's content is excused only when it is inside the panel.** A docked panel does not overlap the
        // viewport, so its rows are not over the art — but gooey's `panel()` states no `Overflow`, so a child that
        // spills past its panel *is* drawn over the art, and that is a chip this audit must name. So the test is
        // geometric: the node's own box inside its panel's box. A panel that is itself over the art is not excused
        // here either, because no `PanelWidth` node is in the viewport's subtree; if one ever is, it is held.
        if verdict == Some("panel")
            && let Some(panel) = panel
            && let (Some(inner), Some(outer)) = (rect(app, entity), rect(app, panel))
        {
            let contained = inner.min.x >= outer.min.x - 0.5
                && inner.min.y >= outer.min.y - 0.5
                && inner.max.x <= outer.max.x + 0.5
                && inner.max.y <= outer.max.y + 0.5;
            if contained {
                continue;
            }
        }
        // **A marked chip's own content is counted through the chip.**
        if verdict == Some("chip") {
            continue;
        }
        // **The named exceptions, consulted rather than merely listed**: each entry carries the component a reader can
        // look up, and the reason it is not counted.
        if excused(app, entity).is_some() {
            continue;
        }
        // **The frame's own root and the viewport are the shell, not an overlay**: the root is the window and the
        // viewport is the hole the art is drawn through.
        if entity == root || entity == viewport_entity {
            continue;
        }
        out.push(name_of(app, entity));
    }
    out
}

/// **A chord, as the keyboard sends one**: the binding's modifiers first, then its key, pressed for a frame and
/// released — the shape `a_scale_chord_steps_the_whole_interface.rs` presses its chords with.
fn send_chord(app: &mut App, action: bevy_dark_factory::keys::Action) {
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::ButtonState;
    let binding = bevy_dark_factory::keys::binding(action);
    let mut down: Vec<KeyCode> = Vec::new();
    if binding.needs_mod {
        down.push(bevy_dark_factory::keys::MOD_KEYS[0]);
    }
    if binding.needs_shift == Some(true) {
        down.push(KeyCode::ShiftLeft);
    }
    if binding.needs_alt {
        down.push(bevy_dark_factory::keys::ALT_KEYS[0]);
    }
    down.push(binding.key);
    for key in &down {
        app.world_mut().write_message(KeyboardInput {
            key_code: *key,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    app.update();
    for key in &down {
        app.world_mut().write_message(KeyboardInput {
            key_code: *key,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Released,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **Open the overlays the test can open**: the journal, the console and the profile, each through its own chord.
fn open_every_overlay(app: &mut App) {
    for fixed in [bevy_dark_factory::chords::Fixed::ConsoleToggle, bevy_dark_factory::chords::Fixed::ProfileToggle] {
        app.world_mut()
            .resource_mut::<bevy_dark_factory::command_run::Chords>()
            .queue_fixed(fixed, bevy_dark_factory::ops::Source::Human);
        for _ in 0..SETTLE_FRAMES {
            app.update();
        }
    }
    // **The journal**, which is `Cmd+E`'s own edge (`notice::toggle_journal` behind `Action::ShowErrors`): the key is
    // written as the keyboard sends it, so the overlay is opened by the route a person has rather than by a resource
    // the operation needs a front end to hand it.
    send_chord(app, bevy_dark_factory::keys::Action::ShowErrors);
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
}

/// **In Work and in Look, with the overlays open, no absolute node drawn over the art lacks the marker.**
#[test]
fn every_overlay_over_the_viewport_carries_floats() {
    let root = room("audit");
    let mut app = editor(&root);

    // **Work first, then Look**, then the overlays: each is a state the marker has to hold in, and the overlays are
    // what the first cut of #727 missed.
    let mut failures = unmarked(&mut app);
    open_every_overlay(&mut app);
    failures.extend(unmarked(&mut app));
    app.world_mut().resource_mut::<ShellView>().zen = true;
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    failures.extend(unmarked(&mut app));
    failures.sort();
    failures.dedup();

    assert!(
        failures.is_empty(),
        "{} node(s) draw over the art with no `chrome::Floats`, so `rects.art_share_net` reports more art than a \
         person sees: {failures:?}. Mark each at its spawn, or add it to NOT_COUNTED here with its reason ({} are \
         named there)",
        failures.len(),
        NOT_COUNTED.len()
    );
}

/// **The audit can see a missing marker** — the lever: the same walk with one spawn's marker taken off. Without it the
/// green above could be a green that could never have been red, and #727's first cut is exactly that case (the compass,
/// the balloon, the toast layer, the journal, the console and the profile all drew over the art unmarked, and the first
/// sweep passed).
#[test]
fn the_audit_sees_a_chip_that_forgot_its_marker() {
    let root = room("lever");
    let mut app = editor(&root);
    // **Every marked node, unmarked**: the walk must name them, so the assertion is on a real set of nodes rather than
    // one type the test happens to know.
    let marked: Vec<Entity> = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<Floats>>();
        q.iter(world).collect()
    };
    assert!(!marked.is_empty(), "the editor draws floating chips in Work, and the lever needs one to strip");
    assert_eq!(unmarked(&mut app), Vec::<String>::new(), "the shipped editor's overlays all carry the marker");
    for entity in &marked {
        app.world_mut().entity_mut(*entity).remove::<Floats>();
    }
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    let failures = unmarked(&mut app);
    assert!(
        !failures.is_empty(),
        "with {} markers taken off, the audit must name what it can no longer account for",
        marked.len()
    );
}

/// **The list of exceptions is decisions, not a dumping ground**: each entry names the component the walk looks for
/// and says why in a sentence, and no entry is a chip the marker exists for.
#[test]
fn the_not_counted_list_says_why() {
    for (entry, why) in NOT_COUNTED {
        let what = match entry {
            Excused::ArrangementDock => "the arrangement dock",
        };
        assert!(!what.trim().is_empty(), "an exception names the node it excuses");
        assert!(why.split_whitespace().count() >= 4, "the exception for `{what}` says why in a sentence: {why:?}");
        // **The floating chip a person reads is never excused**: the Art control, the cue and a note's pill are things
        // the marker exists for, and a name in this list would be the audit refusing to look at what it is for.
        for owed in ["art", "cue", "pill", "balloon", "compass", "journal", "console", "profile", "toast", "snip"] {
            assert!(!what.to_lowercase().contains(owed), "`{what}` is a floating chip the marker is for: {why}");
        }
    }
    // **Every entry is reachable**: the walk must match the component each one names, or the entry is dead and the
    // audit skips nothing by it. The arrangement dock is spawned by the frame, so the shipped editor has one.
    let root = room("excused");
    let mut app = editor(&root);
    let dock = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<Entity, With<bevy_dark_factory::chrome::ArrangementDock>>();
        q.iter(world).next()
    }
    .expect("the frame spawns the arrangement dock");
    assert!(
        excused(&app, dock).is_some(),
        "the arrangement dock's own entry matches it, so `unmarked` consults the list rather than carrying it"
    );
}

/// **The audit can fail**: an absolute node laid out over the art with no marker is named by the walk, which is the half
/// a green could never prove.
#[test]
fn an_unmarked_node_over_the_art_is_named() {
    let root = room("names");
    let mut app = editor(&root);
    assert_eq!(unmarked(&mut app), Vec::<String>::new(), "the shipped editor's overlays all carry the marker");
    let viewport = app.world().resource::<Frame>().viewport;
    app.world_mut().spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(8.0),
            top: Val::Px(8.0),
            width: Val::Px(120.0),
            height: Val::Px(40.0),
            ..default()
        },
        ChildOf(viewport),
    ));
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }
    let failures = unmarked(&mut app);
    assert!(
        !failures.is_empty(),
        "an absolute node laid out over the art with no `Floats` must be named, and the walk found nothing"
    );
}
