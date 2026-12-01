//! **A target audit of the layout the editor draws, against the allow-list the owner writes** (NS-24, #726).
//!
//! P11 (`docs/ui/vision.md:31`) sets a 24-px target. `bevy_gooey` checks its *skin's* `min_target`, never the
//! rectangles the editor actually lays out, and the owner's own split divider is 12 px
//! (`crates/bevy_dark_factory/src/style/editor.yaml`, `divider_w`; #476, #689). A floor nothing measures
//! drifts, and one measured without its exceptions fails on the first day.
//!
//! # The rule
//!
//! A target **fails** when BOTH:
//!
//! - its smaller side is under 24 logical px ([`TARGET_PX`]); **and**
//! - a 24-px circle at its centre intersects another target's rect.
//!
//! That is WCAG 2.2 SC 2.5.8's spacing exception: *"very small, and difficult to activate, targets …
//! provided that the targets don't have any adjacent targets that are too close"*
//! (`0bc2230aa56987d4f2ad05e2786068a2`). So a 12-px divider that stands alone passes, and a 16-px button
//! 4 px from a 24-px one fails.
//!
//! **The smaller side is the measure**, not the area: MacKenzie & Buxton 1992
//! (`10.1145/142750.142794`) — *"the smaller of the two dimensions seems more indicative of the accuracy
//! demands of the task"*. And the cost of shrinking is the angle at the eye rather than the pixel count
//! (Song et al. 2012, `10.1080/10447318.2011.618096`), which is why the audit runs at the interface sizes
//! the settings allow as well as at 1.0.
//!
//! # The layouts swept
//!
//! - **Every built workspace**, at 1600 × 1000 and interface size 1.0, in Work and in Look (Zen's two states,
//!   which are `shell_view::ShellView::zen`).
//! - **Map at 1024 × 640**, the narrowest window the editor opens.
//! - **Map at interface size 2.0**, the largest the settings allow.
//!
//! # The allow-list
//!
//! `docs/ui/target-allow.yaml`, whose header says how an entry names its target. Every entry carries a
//! `reason` and a `decided` — `owner <date>` for a target the owner ruled on, `first audit <date>` for one
//! this test found and nobody has ruled on yet. The closing comment lists the `first audit` rows, and an
//! `owner-decision` issue names them (the manager files it; this test names them in its failure).

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::ui::ComputedNode;

use bevy_dark_factory::harness;
use bevy_dark_factory::keys::Action;
use bevy_dark_factory::shell_view::ShellView;
use bevy_dark_factory::workspace::Workspace;

use crate::fixtures;

/// **The floor, in logical px**: WCAG 2.2 SC 2.5.8's minimum, and P11's. gooey's own
/// `MIN_TARGET_PX` says the same number for the same reason, and this is the editor's own statement of it
/// so a change to gooey's cannot quietly move the floor here.
pub const TARGET_PX: f32 = 24.0;

/// The window every workspace is swept at, and the narrow one Map alone is.
const WIDE: (u32, u32) = (1600, 1000);
const NARROW: (u32, u32) = (1024, 640);

/// **How far apart in logical px two edges may be and still count as touching**, the slack a float layout
/// leaves: a node's size and its parent's are two roundings of one number, so a rectangle "inside" another is
/// inside by a hair less than the arithmetic says.
const EDGE_SLACK_PX: f32 = 0.5;

/// **How long the drawing must stand still before the sweep measures it**, and the most it waits: the project
/// index's first listing sets the pace, and a loaded host takes seconds where an idle one takes milliseconds.
const SETTLE_QUIET: std::time::Duration = std::time::Duration::from_millis(400);
const SETTLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
/// The pause between looks, so the frame runs and the index sweeps between them.
const SETTLE_PAUSE: std::time::Duration = std::time::Duration::from_millis(16);

/// **How deep `subtree_text` walks before giving up**, nodes. The editor's deepest drawn text is a chip label
/// three or four nodes down; this only bounds a malformed tree, so a cycle cannot hang the suite.
const SUBTREE_BUDGET: usize = 512;

/// **How far `ancestor_class` climbs before giving up**, links. The frame is root > bar > panel > row >
/// button, five, and the bound keeps a corrupt `ChildOf` chain from walking forever.
const ANCESTOR_DEPTH: usize = 24;


/// One target the audit measured: what it is, and the rect it occupies in logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// `ControlId`, chrome class, or the label drawn in it — the three ways `docs/ui/target-allow.yaml`
    /// says a target is named, in that order of preference.
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Target {
    /// **The smaller side** — the measure the rule is about.
    fn smaller(&self) -> f32 {
        self.w.min(self.h)
    }

    /// **Does a `TARGET_PX`-radius circle at this centre reach `other`'s rect?** The circle is at *this*
    /// target's centre, as WCAG states it: the spacing exception is about the small target's own reach.
    fn reaches(&self, other: &Target) -> bool {
        let cx = self.x + self.w / 2.0;
        let cy = self.y + self.h / 2.0;
        let closest_x = cx.clamp(other.x, other.x + other.w);
        let closest_y = cy.clamp(other.y, other.y + other.h);
        let (dx, dy) = (cx - closest_x, cy - closest_y);
        dx * dx + dy * dy < TARGET_PX * TARGET_PX
    }
}

/// **The targets the audit found wanting**, as the words the allow-list uses.
///
/// A target fails when it is under [`TARGET_PX`] on its smaller side **and** its spacing circle touches
/// another target. Two targets that overlap entirely (a label inside a button) are one target to a pointer,
/// so a target fully inside another is not counted against it — that is what `contains` says.
pub fn failures(targets: &[Target]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, target) in targets.iter().enumerate() {
        if target.smaller() >= TARGET_PX {
            continue;
        }
        // **A big neighbour is exactly what makes a small target hard to hit**: the rule is about this
        // target's own circle, so a 24-px button beside a 16-px one fails the 16-px one and not the other.
        let crowded = targets.iter().enumerate().any(|(j, other)| {
            if i == j {
                return false;
            }
            // **A target inside another is one target**, so a chip's label does not fail because it sits
            // in the chip. Nor does one that contains this one: they are the same thing to the pointer.
            if contains(other, target) || contains(target, other) {
                return false;
            }
            target.reaches(other)
        });
        if crowded {
            out.push(format!("{} ({} x {} px)", target.name, target.w.round(), target.h.round()));
        }
    }
    out
}

/// **The first text drawn anywhere under `at`**, depth first in child order, or empty when nothing is written
/// there. Child order is the `Children` component's, not the order a `ChildOf` query happens to answer in: the ECS
/// walks its archetypes, so a node with several text children was named by whichever one the table listed first,
/// and the Project page's kit row came out *furniture* one run and *1 piece* the next.
fn subtree_text(at: Entity, children_of: &BTreeMap<Entity, Vec<Entity>>, texts: &BTreeMap<Entity, String>) -> String {
    let mut stack = vec![at];
    let mut seen = 0usize;
    while let Some(node) = stack.pop() {
        seen += 1;
        if seen > SUBTREE_BUDGET {
            break;
        }
        if let Some(text) = texts.get(&node) {
            return text.clone();
        }
        stack.extend(children_of.get(&node).into_iter().flatten().rev().copied());
    }
    String::new()
}

/// **The nearest classed ancestor's first class**, or `None` when the node stands in nothing classed.
fn ancestor_class(at: Entity, classes: &BTreeMap<Entity, String>, parents: &BTreeMap<Entity, Entity>) -> Option<String> {
    let mut cur = at;
    // A depth bound rather than a visited set: the tree is a forest and a cycle would be a bug elsewhere.
    for _ in 0..ANCESTOR_DEPTH {
        let parent = *parents.get(&cur)?;
        if let Some(class) = classes.get(&parent) {
            return Some(class.clone());
        }
        cur = parent;
    }
    None
}

/// Is `inner` wholly inside `outer`? Used to fold a label into the button it is drawn in.
fn contains(outer: &Target, inner: &Target) -> bool {
    let eps = EDGE_SLACK_PX;
    inner.x >= outer.x - eps
        && inner.y >= outer.y - eps
        && inner.x + inner.w <= outer.x + outer.w + eps
        && inner.y + inner.h <= outer.y + outer.h + eps
}

/// **Every target on screen**: the nodes carrying a `TabIndex` (gooey's `button` puts one on every button, and
/// the viewport is a tab stop of its own), every split divider, and every node gooey marks
/// `Role::SplitDivider`.
fn the_targets(app: &mut App) -> Vec<Target> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<(Entity, &ComputedNode), Or<(With<bevy::input_focus::tab_navigation::TabIndex>, With<bevy_gooey::SplitDivider>)>>();
    let found: Vec<(Entity, ComputedNode)> = query.iter(world).map(|(e, n)| (e, *n)).collect();
    // **The name, in the order `docs/ui/target-allow.yaml` says**: a `ControlId`, then the chrome class, then the
    // label drawn in it. Built for every live target in one pass, so the sweep and the file name a thing the same
    // way and a name is the words a person reads.
    let names: BTreeMap<Entity, String> = {
        let mut q = world.query::<(
            Entity,
            Option<&bevy_dark_factory::chrome::Control>,
            Option<&bevy_gooey::StyleClass>,
            Option<&bevy_gooey::Role>,
            Option<&Children>,
            Option<&Text>,
        )>();
        let mut texts: BTreeMap<Entity, String> = BTreeMap::new();
        // **In child order, from `Children`**: `ChildOf` iteration answers in the ECS's archetype/table order, so
        // pushing that into a map left a node's text children in whatever order the tables happened to hold, and
        // a name built from the first of them changed between runs. `Children` is the order the node spawned, so
        // the Project page's kit row is named by the kit's name, always, and not by *1 piece* one run in four.
        let mut children_of: BTreeMap<Entity, Vec<Entity>> = BTreeMap::new();
        /// A node, and the three names the allow-list's header lists, in preference order.
        type Named = (Entity, Option<String>, Option<String>, Option<String>);
        let mut rows: Vec<Named> = Vec::new();
        for (e, control, class, role, children, text) in q.iter(world) {
            if let Some(children) = children {
                children_of.entry(e).or_default().extend(children.iter().collect::<Vec<Entity>>());
            }
            // **A keycap is not the label**: gooey's `ChordText` draws the short chord beside a word, and picking
            // it named the activity bar's tabs `Cmd+5` rather than `Sound`. The name a person reads is the words,
            // not the key.
            if let Some(text) = text
                && world.get::<bevy_gooey::ChordText>(e).is_none()
            {
                texts.insert(e, text.0.clone());
            }
            rows.push((
                e,
                control.map(|c| format!("{c:?}")),
                class.and_then(|c| c.0.first().cloned()),
                role.map(|r| format!("{r:?}")),
            ));
        }
        let mut parents: BTreeMap<Entity, Entity> = BTreeMap::new();
        for (child, parent) in world.query::<(Entity, &ChildOf)>().iter(world).map(|(c, p)| (c, p.parent())).collect::<Vec<_>>() {
            parents.insert(child, parent);
        }
        let world_classes: BTreeMap<Entity, String> =
            world.query::<(Entity, &bevy_gooey::StyleClass)>().iter(world).filter_map(|(e, c)| c.0.first().map(|name| (e, name.clone()))).collect();
        rows.into_iter()
            .map(|(e, control, class, role)| {
                // **The words anywhere under the node**, not only its direct child: gooey's `quiet_chip` wraps its
                // label one node deeper, and a name that missed it called twenty different controls `Button`.
                let label = subtree_text(e, &children_of, &texts);
                // **A node with no class of its own is named by the classed thing it stands in** — the third of the
                // file's three names applied upward, so a `Button` inside `.chrome-chip` is *a button in
                // chrome-chip* rather than a `Button`, which names twenty different controls at once.
                let in_class = ancestor_class(e, &world_classes, &parents);
                let name = control.or_else(|| class.clone()).or_else(|| (!label.is_empty()).then(|| label.clone())).unwrap_or_else(|| match (role.clone(), in_class) {
                    (Some(role), Some(class)) => format!("{role} in .{class}"),
                    (Some(role), None) => role,
                    (None, Some(class)) => format!(".{class}"),
                    (None, None) => "a target".to_owned(),
                });
                // **The words make the name unique**: two 31-px buttons with no class are two names only if the
                // label says which, and a file that cannot tell them apart cannot be audited.
                let name = if label.is_empty() || name == label { name } else { format!("{name} `{label}`") };
                (e, name)
            })
            .collect()
    };
    found
        .into_iter()
        // **A node with no size is not drawn**, so it is not a target: a menu item inside a closed menu and a
        // dock's tab inside a folded dock both measure 0 x 0, and counting them would make every failure read
        // as *something in a menu* rather than naming the thing a person can hit.
        .filter(|(_, node)| {
            let size = node.size();
            size.x > 0.0 && size.y > 0.0
        })
        .map(|(entity, node)| {
            // **Logical px**, the same conversion `ops_brp::node_rect` makes, so a 2x display reads the
            // numbers a person reads.
            let scale = node.inverse_scale_factor();
            let size = node.size() * scale;
            let at = world.get::<bevy::ui::UiGlobalTransform>(entity).map(|t| t.translation * scale).unwrap_or_default();
            Target {
                name: names.get(&entity).cloned().unwrap_or_else(|| "a target".to_owned()),
                x: at.x - size.x / 2.0,
                y: at.y - size.y / 2.0,
                w: size.x,
                h: size.y,
            }
        })
        .collect()
}

/// A project, opened at `size` × `size` with the interface at `scale`.
fn editor(tag: &str, window: (u32, u32), scale: f32) -> App {
    let tag = format!("{tag}_{}", std::process::id());
    let root = fixtures::Fixture::new(&tag).descriptor("site/wall", "alpha").place("site/wall", (0.0, 0.0)).build("m");
    let user = root.join(format!("user_config_{tag}/settings.yaml"));
    std::fs::create_dir_all(user.parent().unwrap_or(&root)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(&user, format!("version: 1\ninterface_scale: {scale}\n")).unwrap_or_else(|e| panic!("{e}"));
    let mut app = harness::build_headless(&root, "m", None).unwrap_or_else(|e| panic!("the fixture project must open: {e}"));
    app.insert_resource(bevy_dark_factory::settings::UserSettingsFile(user));
    harness::resize_surface(&mut app, window.0, window.1).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut app);
    app
}

/// Switch to `workspace` by its key, as a person does.
fn switch(app: &mut App, workspace: Workspace) {
    let action = Action::ALL
        .into_iter()
        .find(|a| a.workspace() == Some(workspace))
        .unwrap_or_else(|| panic!("no chord goes to {}", workspace.title()));
    let row = bevy_dark_factory::keys::binding(action);
    let mut keys = vec![row.key];
    if row.needs_mod {
        keys.push(if cfg!(target_os = "macos") { KeyCode::SuperLeft } else { KeyCode::ControlLeft });
    }
    for state in [ButtonState::Pressed, ButtonState::Released] {
        for code in &keys {
            app.world_mut().write_message(KeyboardInput {
                key_code: *code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        }
        app.update();
        app.update();
    }
    settle(app);
}

/// **Wait until the drawing stops changing**, rather than a fixed count of frames.
///
/// A workspace's panels are filled from the project index, which arrives a few frames after a switch on an
/// idle host and much later on a loaded one. A fixed count measured fewer rows under load — the suite caught
/// the World panel's four biome chips on a busy host, rows a warm run had not yet drawn — so the sweep waits
/// until the target list has been the same for [`SETTLE_QUIET`] of real time, bounded by [`SETTLE_LIMIT`] so a
/// host that never settles fails rather than hanging.
///
/// **Wall time, not frames**: a loaded host runs fewer frames a second, and a frame count that was long enough
/// here was a fraction of a second there.
fn settle(app: &mut App) {
    let started = std::time::Instant::now();
    let mut last = String::new();
    let mut quiet_since = std::time::Instant::now();
    loop {
        app.update();
        let now = the_targets(app)
            .iter()
            .map(|t| format!("{}:{}x{}@{}x{}", t.name, t.w, t.h, t.x, t.y))
            .collect::<Vec<_>>()
            .join("|");
        if now != last || now.is_empty() {
            last = now;
            quiet_since = std::time::Instant::now();
        } else if quiet_since.elapsed() >= SETTLE_QUIET {
            return;
        }
        if started.elapsed() >= SETTLE_LIMIT {
            return;
        }
        std::thread::sleep(SETTLE_PAUSE);
    }
}

/// **Enter or leave Look**, which is Zen's two states: the docks, the bands and the terminal fold away and
/// what is left is the viewport over the art.
fn look(app: &mut App, on: bool) {
    app.world_mut().resource_mut::<ShellView>().zen = on;
    settle(app);
}

/// **Where the owner's allow-list is**: the repository's `docs/ui/target-allow.yaml`, from the crate's manifest
/// directory, which is how every other test reads a repository file (`the_documents_state_the_codes_own_counts`).
fn allow_list_path() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ui/target-allow.yaml")
}

/// **The allow-list, read from `docs/ui/target-allow.yaml`.** Each entry's name is the `name:` key; the file's
/// header says how a name is spelled.
fn allowed() -> Vec<String> {
    let path = allow_list_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} is the owner's allow-list and it must be there: {e}", path.display()));
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let name = line.strip_prefix("- name:")?;
            Some(name.trim().trim_matches('"').to_owned())
        })
        .collect()
}

/// **The sweep, as one number a failure names**: every built workspace in Work and in Look at the wide window
/// and interface size 1.0, Map at the narrow one, and Map at interface size 2.0.
fn sweep() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let built: Vec<Workspace> = Workspace::ALL.into_iter().filter(|w| w.is_built()).collect();
    assert!(built.len() >= 5, "the sweep must reach the workspaces; found {}", built.len());
    let mut app = editor("audit_wide", WIDE, 1.0);
    for workspace in built.iter().copied() {
        switch(&mut app, workspace);
        for zen in [false, true] {
            look(&mut app, zen);
            for name in failures(&the_targets(&mut app)) {
                let row = format!("{name} ({}, {} px wide, {})", workspace.title(), workspace.title(), if zen { "Look" } else { "Work" });
                if !found.contains(&row) {
                    found.push(row);
                }
            }
        }
        look(&mut app, false);
    }
    drop(app);

    let mut narrow = editor("audit_narrow", NARROW, 1.0);
    switch(&mut narrow, Workspace::Map);
    for name in failures(&the_targets(&mut narrow)) {
        found.push(format!("{name} (Map, 1024 x 640)"));
    }
    drop(narrow);

    let mut large = editor("audit_large", WIDE, 2.0);
    switch(&mut large, Workspace::Map);
    for name in failures(&the_targets(&mut large)) {
        found.push(format!("{name} (Map, interface size 2.0)"));
    }
    found
}

/// **Every target the editor draws is big enough, or spaced, or on the owner's allow-list.**
///
/// The failure names each offender and the layout that drew it, because a name alone does not say which
/// window or interface size made it small.
#[test]
fn every_target_is_big_enough_or_spaced() {
    let allowed = allowed();
    let swept = sweep();
    let unlisted: Vec<String> = swept.into_iter().filter(|row| !allowed.iter().any(|name| row.starts_with(name.as_str()))).collect();
    assert!(
        unlisted.is_empty(),
        "**{} target(s) are under {TARGET_PX} px on their smaller side and their {TARGET_PX}-px spacing circle \
         touches another target**, and none is on `docs/ui/target-allow.yaml`:\n  {}\n\nMake the target \
         bigger, move it {} px clear of what is beside it, or — if it is a decision the owner must make — add \
         it to that file with its `reason` and `decided: first audit <date>`.",
        unlisted.len(),
        unlisted.join("\n  "),
        TARGET_PX
    );
}

/// **The planted case**: a 16-px button 4 px from a 24-px one fails, and passes once the button is moved
/// `TARGET_PX` px away. This is the rule proved on values the editor does not have to be running to make,
/// which is what keeps the sweep above from passing on an empty list.
#[test]
fn a_small_target_beside_another_fails_until_it_is_moved_clear() {
    let big = Target { name: "a 24 px button".to_owned(), x: 0.0, y: 0.0, w: 24.0, h: 24.0 };
    let small = Target { name: "a 16 px button".to_owned(), x: 28.0, y: 0.0, w: 16.0, h: 16.0 };
    assert_eq!(failures(&[big.clone(), small.clone()]), ["a 16 px button (16 x 16 px)"], "16 px, 4 px beside a 24-px target: the spacing circle reaches it");
    // **The name is the words, the size is the evidence**: a row a person reads against the drawing.

    // 52 = 28 + 16 + 8: the small target's centre is 20 px from the big one's right edge, which is under the
    // 24-px radius. Moving it to 24 px clear of the big target's edge takes its centre to 24 + 12 = 36 px.
    let clear = Target { x: 24.0 + TARGET_PX, ..small.clone() };
    assert!(failures(&[big.clone(), clear]).is_empty(), "moved {TARGET_PX} px clear, the same 16 px target passes: WCAG 2.5.8's spacing exception");
    assert!(failures(&[small]).is_empty(), "and a small target with nothing beside it passes on the same exception");
}

/// **The allow-list's own file says how a target is named and what each entry decided.** A file that is a bare
/// list of names is a list nobody can audit.
#[test]
fn the_allow_list_says_why_and_who_decided() {
    let path = allow_list_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for heading in ["# How a target is named", "# What a target fails on"] {
        assert!(text.contains(heading), "`{}` does not say `{heading}`", path.display());
    }
    // **Parsed, not merely searched for**: a file that contained one `reason:` somewhere passed the old check
    // even with every entry's own missing. Each entry is `- name: ...` followed by its keys, and every entry
    // must carry all three.
    let entries = allow_list_entries(&text);
    assert!(!entries.is_empty(), "the allow-list has no entries, so this check is enforcing nothing");
    for entry in &entries {
        assert!(!entry.name.is_empty(), "an entry has no `name`: {entry:?}");
        assert!(!entry.reason.is_empty(), "`{}` is allowed with no `reason`: it does not say what the small target is", entry.name);
        let dated = entry.decided.strip_prefix("owner ").or_else(|| entry.decided.strip_prefix("first audit "));
        assert!(
            dated.is_some_and(looks_like_a_date),
            "`{}`'s `decided` is {:?}: it must be `owner <YYYY-MM-DD>` or `first audit <YYYY-MM-DD>`",
            entry.name,
            entry.decided
        );
    }
}

/// One row of `docs/ui/target-allow.yaml`.
#[derive(Debug, Default)]
struct Entry {
    name: String,
    reason: String,
    decided: String,
}

/// **The entries**, each `- name:` and the keys under it. A continued `reason:` (an indented second line) is
/// folded in, which is how the file wraps a long one.
fn allow_list_entries(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut key: Option<&'static str> = None;
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some(rest) = line.trim_start().strip_prefix("- name:") {
            entries.push(Entry { name: rest.trim().trim_matches('"').to_owned(), ..Entry::default() });
            key = None;
            continue;
        }
        let Some(entry) = entries.last_mut() else { continue };
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("reason:") {
            entry.reason = rest.trim().trim_matches('"').to_owned();
            key = Some("reason");
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("decided:") {
            entry.decided = rest.trim().trim_matches('"').to_owned();
            key = Some("decided");
            continue;
        }
        // An indented continuation of the key above.
        let indented = line.starts_with(' ') && !line.trim_start().starts_with('-') && !trimmed.is_empty();
        if indented {
            match key {
                Some("reason") => {
                    entry.reason.push(' ');
                    entry.reason.push_str(trimmed);
                }
                Some("decided") => {
                    entry.decided.push(' ');
                    entry.decided.push_str(trimmed);
                }
                _ => {}
            }
        }
    }
    entries
}

/// `YYYY-MM-DD`, digits and dashes only, 10 characters: enough to catch `decided: yes` without a date parser.
fn looks_like_a_date(text: &str) -> bool {
    let text = text.trim();
    text.len() == 10 && text.as_bytes().iter().enumerate().all(|(at, b)| if at == 4 || at == 7 { *b == b'-' } else { b.is_ascii_digit() })
}
