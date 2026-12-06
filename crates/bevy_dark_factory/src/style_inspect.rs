//! **The style inspector**: the editor's devtools for its own chrome.
//!
//! [`Action::InspectStyle`](crate::keys::Action::InspectStyle) (`view.inspect_style`) toggles an overlay that
//! names the topmost classed node under the pointer ([`crate::view::Pointer`], never the window's cursor, so
//! an agent's pointer is inspected the same way): its classes, each style sheet rule that matches it in
//! cascade order with the layer and the line that wrote it, and what the rules add up to.
//!
//! A click on a rule copies its `path:line` to the clipboard: every rule is written in a chrome file of the editor's checkout
//! (`src/style/editor.yaml` or a theme), which is outside the project the file editor holds, and a project and a person never
//! restyle the editor. `editor/inspect`, a development-only BRP command, answers the same question for an agent, at a point it names.
//!
//! **Under the words** (UX-37): once the pointer has rested on a node with words for [`crate::art_under::DWELL_FRAMES`], the
//! overlay adds the art behind the text block, read from one frame taken with the node hidden ([`crate::art_under`]):
//! luminance at the 1st and 99th percentile, the mean, a texture figure and whether the words read over it. The overlay
//! holds what it shows while that picture is in flight, and a node with no words, or an editor that draws no frames, says so.
//!
//! While the pointer is over the overlay itself, the overlay keeps showing what it showed, so a rule can be
//! reached and clicked.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy_gooey::{ViewApp as _, ViewRoot};

use crate::chrome;
use crate::style::StyleLines;
use crate::view_host::ViewHostAppExt as _;
use crate::words::{Word, Words, WordsAppExt as _};

/// **Whether the inspector is up**, and what it last drew.
#[derive(Resource, Default)]
pub struct StyleInspector {
    /// Shown or not; the action flips it.
    pub on: bool,
    /// What the overlay shows now (the node's style and the art under its words), so it is rebuilt only when the answer changes.
    shown: Option<(Result<Inspection, String>, Option<crate::art_under::ArtState>)>,
    /// The art reading the overlay asks for, once the pointer has rested on a node.
    watch: ArtWatch,
}

/// **The overlay's own bookkeeping of the art under the node it names**: which node, how long the pointer has rested on
/// it, and the reading it started. It keeps its own copy of the answer, so another caller's reading cannot make it ask
/// again (and blink the node) for ever.
#[derive(Default)]
struct ArtWatch {
    entity: Option<Entity>,
    frames: u32,
    job: Option<u64>,
    settled: Option<crate::art_under::ArtState>,
}

impl ArtWatch {
    /// Move one frame on with the pointer on `entity` (or on nothing): the state the overlay shows for it.
    fn step(&mut self, world: &mut World, entity: Option<Entity>) -> Option<crate::art_under::ArtState> {
        use crate::art_under::{ArtState, DWELL_FRAMES, begin, state_of};
        if self.entity != entity {
            *self = ArtWatch { entity, ..ArtWatch::default() };
        }
        let entity = entity?;
        self.frames += 1;
        if let Some(state) = &self.settled {
            return Some(state.clone());
        }
        if let Some(job) = self.job {
            return match state_of(world, job) {
                Some((_, reading @ ArtState::Reading { .. })) => Some(reading),
                Some((_, done)) => {
                    self.settled = Some(done.clone());
                    Some(done)
                }
                // Another reading replaced ours before the overlay read it: ask again.
                None => {
                    self.job = None;
                    None
                }
            };
        }
        if self.frames < DWELL_FRAMES {
            return None;
        }
        let started = begin(world, entity);
        match &started {
            ArtState::Reading { job, .. } => self.job = Some(*job),
            // Another reading holds the hidden node: ask again on the next frame.
            ArtState::Busy { .. } => {}
            settled => self.settled = Some(settled.clone()),
        }
        Some(started)
    }
}

/// The overlay's root.
#[derive(Component)]
pub struct StyleInspectorRoot;

/// **One rule row of the overlay**: the place a click copies, from the view's `style_inspect_rule` mark. The mark's hook makes the row
/// pickable and answers its click off the `Activate` bus (`chrome::quiet_row_shape`), so the inspector answers over every screen, the launcher too.
#[derive(Component, Deserialize)]
#[component(on_add = answer_the_click)]
struct RuleCopy(String);

/// Make a rule row pickable and open the rule on its click.
fn answer_the_click(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    world.commands().entity(entity).insert(Pickable::default()).observe(open_the_rule);
}

/// **One rule that styles the node**, as the inspector and `editor/inspect` report it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InspectedRule {
    /// The selector as written, `.chrome-panel`.
    pub selector: String,
    /// The layer it was read from: `src/style/editor.yaml` or a theme's file.
    pub layer: String,
    /// The layer's file on disk, when it has one (a compiled layer has none).
    pub path: Option<PathBuf>,
    /// The line its selector stands on, from 1.
    pub line: Option<usize>,
    /// The specificity it matched with: a higher one wins a property, a tie goes to the later rule.
    pub specificity: u32,
    /// What it declares, as the sheet's own keys.
    pub sets: serde_json::Value,
}

/// **Why a node looks the way the style sheet makes it.**
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Inspection {
    /// The entity, `123v4`.
    pub entity: String,
    /// Its `Name`, when it has one.
    pub name: Option<String>,
    /// Its classes.
    pub classes: Vec<String>,
    /// Its laid-out size, logical px.
    pub size_px: [f32; 2],
    /// The rules that match it, lowest specificity first: the last one that sets a property wins it.
    pub rules: Vec<InspectedRule>,
    /// Every matching declaration laid over the last.
    pub resolved: serde_json::Value,
}

/// **The topmost classed node under `point`** (surface pixels, [`crate::view::Pointer`]'s), the inspector's own
/// overlay excepted. Topmost is the one drawn last: the later in Bevy's back-to-front [`bevy::ui::UiStack`].
pub fn classed_node_at(world: &mut World, point: Vec2) -> Option<Entity> {
    let mut nodes = world.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform, &InheritedVisibility), (
        With<bevy_gooey::StyleClass>,
        Without<StyleInspectorRoot>,
    )>();
    let under: Vec<Entity> =
        nodes.iter(world).filter(|(_, node, at, shown)| shown.get() && node.contains_point(**at, point)).map(|(entity, ..)| entity).collect();
    topmost(world, &under)
}

/// **The topmost node of any kind under `point`** (surface pixels), with a class or without, the inspector's own overlay excepted:
/// what drew the pixel, which a classed ancestor may only have framed.
pub fn node_at_any(world: &mut World, point: Vec2) -> Option<Entity> {
    let mut nodes = world.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform, &InheritedVisibility), Without<StyleInspectorRoot>>();
    let under: Vec<Entity> =
        nodes.iter(world).filter(|(_, node, at, shown)| shown.get() && node.contains_point(**at, point)).map(|(entity, ..)| entity).collect();
    topmost(world, &under)
}

/// The one of `under` drawn last: the latest in Bevy's back-to-front stack.
fn topmost(world: &World, under: &[Entity]) -> Option<Entity> {
    let stack = world.get_resource::<bevy::ui::UiStack>()?;
    stack.uinodes.iter().rev().find(|entity| under.contains(entity)).copied()
}

/// **What the style sheet does to `entity`**, with the line each rule was written on; refused with the reason
/// when it has no class or there is no sheet.
pub fn inspect(world: &World, entity: Entity) -> Result<Inspection, String> {
    let explained = bevy_gooey::explain(world, entity).ok_or_else(|| format!("{entity} has no style class, or no style sheet is running"))?;
    let lines = world.get_resource::<StyleLines>();
    let mut rules = Vec::with_capacity(explained.matched.len());
    for rule in explained.matched {
        let line = lines.and_then(|l| l.lines.get(&(rule.source.clone(), rule.selector.clone())).copied());
        let path = lines.and_then(|l| l.paths.get(&rule.source).cloned());
        rules.push(InspectedRule {
            sets: declared(&rule.decl)?,
            selector: rule.selector,
            layer: rule.source,
            path,
            line,
            specificity: rule.specificity,
        });
    }
    let size_px = world.get::<ComputedNode>(entity).map_or([0.0, 0.0], |node| (node.size() * node.inverse_scale_factor()).to_array());
    Ok(Inspection {
        entity: entity.to_string(),
        name: world.get::<Name>(entity).map(|name| name.as_str().to_owned()),
        classes: explained.classes,
        size_px,
        rules,
        resolved: declared(&explained.resolved)?,
    })
}

/// **The topmost classed node at `point`**, or why there is none.
pub fn node_at(world: &mut World, point: Vec2) -> Result<Entity, String> {
    classed_node_at(world, point).ok_or_else(|| format!("no node with a style class is under ({:.0}, {:.0})", point.x, point.y))
}

/// **The parameters of `editor/inspect`**: a point in surface pixels (neither coordinate for the pointer's own), or the `ref` of a node
/// from `editor/tree`, or the `job` of a reading of the art under the words that an earlier call started.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectParams {
    /// Surface pixels from the window's left edge.
    #[serde(default)]
    pub x: Option<f32>,
    /// Surface pixels from the window's top edge.
    #[serde(default)]
    pub y: Option<f32>,
    /// A node's ref (`editor/tree`), in place of a point.
    #[serde(default, rename = "ref")]
    pub node: Option<String>,
    /// Read the art under the node's words: `false` answers the style alone. Absent is `true`.
    #[serde(default)]
    pub art: Option<bool>,
    /// The `art.job` an earlier call answered `reading` with: ask again for that reading. Alone.
    #[serde(default)]
    pub job: Option<u64>,
}

/// **What `editor/inspect` answers**: the style of the classed node at the point (or the ref), and **every source of what is drawn
/// there** (`docs/design/hot-chrome.md` C7): the view, path, id, file, line, word and route of the node that drew it, and the
/// candidates an edit could go to.
///
/// **Two nodes, said apart.** The topmost node of any kind at a point is what drew the pixel (`ref`, `rect`, `hand_built`); the topmost
/// classed node is whose style rules apply (`entity`, `classes`, `rules`, `resolved`, `art`: the answer of before). They are one node
/// for a classed label and two for a bare one, and an unclassed node answers with `nearest_classed_ancestor` and no rules of its own.
pub fn editor_inspect(In(p): In<InspectParams>, world: &mut World) -> Result<Value, String> {
    if let Some(job) = p.job {
        if p.x.is_some() || p.y.is_some() || p.art.is_some() || p.node.is_some() {
            return Err("pass a job, or a point or a ref: a reading is asked for by its job alone".to_owned());
        }
        let (entity, state) = crate::art_under::state_of(world, job)
            .ok_or_else(|| format!("no reading {job}: it is not the one in flight or the last to finish; ask again at the point"))?;
        let mut answer = crate::ops_brp::inspect_answer(world, entity, Some(state), false)?;
        extend(world, &mut answer, entity, Some(entity))?;
        return Ok(answer);
    }
    let (picked, classed) = match &p.node {
        Some(reference) => {
            if p.x.is_some() || p.y.is_some() {
                return Err("pass a ref or a point, not both".to_owned());
            }
            let entity = crate::editor_tree::resolve(world, reference)?;
            let classed = world.get::<bevy_gooey::StyleClass>(entity).is_some_and(|c| !c.0.is_empty()).then_some(entity);
            (entity, classed)
        }
        None => {
            let at = crate::ops_brp::inspect_point(world, p.x, p.y)?;
            match (node_at_any(world, at), classed_node_at(world, at)) {
                (Some(picked), classed) => (picked, classed),
                (None, _) => return Err(format!("no node with a style class is under ({:.0}, {:.0})", at.x, at.y)),
            }
        }
    };
    let mut answer = match classed {
        Some(classed) => crate::ops_brp::inspect_answer(world, classed, None, p.art.unwrap_or(true))?,
        None => unclassed_answer(world, picked)?,
    };
    extend(world, &mut answer, picked, classed)?;
    Ok(answer)
}

/// **The answer for a node with no style class**: its entity and size, no rules, and the nearest classed ancestor's own inspection.
fn unclassed_answer(world: &World, picked: Entity) -> Result<Value, String> {
    let reader = crate::editor_tree::Reader::new(world);
    let ancestor = reader.chain_from_root(picked).into_iter().rev().skip(1).find(|e| world.get::<bevy_gooey::StyleClass>(*e).is_some_and(|c| !c.0.is_empty()));
    let size_px = world.get::<ComputedNode>(picked).map_or([0.0, 0.0], |node| (node.size() * node.inverse_scale_factor()).to_array());
    let mut answer = serde_json::json!({
        "entity": picked.to_string(),
        "name": world.get::<Name>(picked).map(|name| name.as_str()),
        "classes": Vec::<String>::new(),
        "size_px": size_px,
        "rules": Vec::<InspectedRule>::new(),
        "unclassed": true,
    });
    if let (Some(ancestor), Some(fields)) = (ancestor, answer.as_object_mut()) {
        let inspection = inspect(world, ancestor)?;
        let mut nearest = serde_json::to_value(&inspection).map_err(|e| format!("the answer did not serialise: {e}"))?;
        if let Some(nearest) = nearest.as_object_mut() {
            nearest.insert("ref".to_owned(), serde_json::json!(reader.reference(ancestor)));
        }
        fields.insert("nearest_classed_ancestor".to_owned(), nearest);
    }
    Ok(answer)
}

/// **The edit that changes what a candidate is**: the file, the place in it (the surgery's path) and the value there now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CandidateEdit {
    /// The chrome file, relative to `crates/bevy_dark_factory/`.
    pub file: String,
    /// Where in the file: `root.children[1]`, `words.title`, `rules['.chrome-panel']`.
    pub at: String,
    /// What stands there now.
    pub value_now: Value,
}

/// **One place an edit could change what is drawn**: a node of a view, a style rule, a word, or Rust.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    /// `view_node`, `rule`, `word`, `host_widget` or `hand_built`.
    pub kind: &'static str,
    /// The file the edit goes to, or `None` where only Rust draws it.
    pub file: Option<String>,
    /// The line in that file, from 1.
    pub line: Option<usize>,
    /// The edit, when the source is a chrome file.
    pub edit: Option<CandidateEdit>,
    /// How many other things an edit there changes with this one: the nodes a rule styles, the nodes that draw a word, the nodes a
    /// `for` repeats a view node into.
    pub shared_by: Option<usize>,
}

/// **A selector as the surgery names it**: `rules['.chrome-panel']`, because a key with a dot is bracket-quoted (C7).
fn rule_path(selector: &str) -> String {
    blueprint_model::yaml::key_path("rules", selector)
}

/// **How many nodes carry the class a plain `.class` selector names**, or `None` for a selector that is more than one class.
fn styled_by(world: &World, selector: &str) -> Option<usize> {
    let class = selector.strip_prefix('.')?;
    if class.is_empty() || !class.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return None;
    }
    Some(world.iter_entities().filter(|e| e.get::<bevy_gooey::StyleClass>().is_some_and(|c| c.has(class))).count())
}

/// **Every source of what `picked` draws**, in the order an edit is most likely to go: the view node, the word, the rules, or Rust.
pub fn candidates(world: &World, picked: Entity, classed: Option<Entity>) -> Result<Vec<Candidate>, String> {
    let reader = crate::editor_tree::Reader::new(world);
    let source = reader.view_node_of(picked);
    let mut found = Vec::new();
    match source {
        Some(node) => {
            let (file, line) = reader.place_of(node);
            let origin = world.get::<bevy_gooey::ViewNodeOrigin>(node);
            let def = reader.def_of(node);
            let kind = if node != picked && def.is_some_and(|d| d.widget.starts_with("chrome_")) { "host_widget" } else { "view_node" };
            if let (Some(file), Some(origin)) = (file, origin) {
                found.push(Candidate {
                    kind,
                    edit: Some(CandidateEdit {
                        file: file.clone(),
                        at: origin.path.clone(),
                        value_now: def.map_or(Value::Null, |d| serde_json::to_value(d).unwrap_or(Value::Null)),
                    }),
                    file: Some(file),
                    line,
                    shared_by: Some(reader.instances_of(&origin.view, &origin.path)),
                });
            }
        }
        None => found.push(Candidate { kind: "hand_built", file: None, line: None, edit: None, shared_by: None }),
    }
    if let Some(word) = reader.word_of(source.unwrap_or(picked)).or_else(|| reader.word_of(picked)) {
        found.push(Candidate {
            kind: "word",
            edit: Some(CandidateEdit {
                file: word.file.clone(),
                at: blueprint_model::yaml::key_path("words", word.key.split_once('.').map_or(word.key.as_str(), |(_, key)| key)),
                value_now: world.get_resource::<crate::words::Words>().and_then(|words| words.get(&word.key)).map_or(Value::Null, |text| Value::String(text.to_owned())),
            }),
            file: Some(word.file),
            line: Some(word.line),
            shared_by: Some(reader.drawn_by(&word.key)),
        });
    }
    if let Some(classed) = classed {
        for rule in inspect(world, classed)?.rules {
            found.push(Candidate {
                kind: "rule",
                edit: Some(CandidateEdit { file: rule.layer.clone(), at: rule_path(&rule.selector), value_now: rule.sets }),
                shared_by: styled_by(world, &rule.selector),
                file: Some(rule.layer),
                line: rule.line,
            });
        }
    }
    Ok(found)
}

/// **Add to an answer what drew the node**: its ref, rect and whether any view spawned it, then (of the view node that did, or the
/// node itself) the view, path, id, widget, file, line, word and route, and the candidates.
fn extend(world: &World, answer: &mut Value, picked: Entity, classed: Option<Entity>) -> Result<(), String> {
    let reader = crate::editor_tree::Reader::new(world);
    let source = reader.view_node_of(picked);
    let facts = reader.facts(source.unwrap_or(picked));
    let candidates = candidates(world, picked, classed)?;
    let word = reader.word_of(source.unwrap_or(picked)).or_else(|| reader.word_of(picked));
    let Some(fields) = answer.as_object_mut() else { return Ok(()) };
    fields.insert("ref".to_owned(), serde_json::json!(reader.reference(picked)));
    fields.insert("rect".to_owned(), serde_json::json!(reader.rect(picked)));
    fields.insert("hand_built".to_owned(), serde_json::json!(world.get::<bevy_gooey::ViewNodeOrigin>(picked).is_none()));
    if let Some(source) = source {
        fields.insert("source_ref".to_owned(), serde_json::json!(reader.reference(source)));
        fields.insert("view".to_owned(), serde_json::json!(facts.view));
        fields.insert("path".to_owned(), serde_json::json!(facts.path));
        fields.insert("id".to_owned(), serde_json::json!(facts.id));
        fields.insert("widget".to_owned(), serde_json::json!(facts.widget));
        fields.insert("file".to_owned(), serde_json::json!(facts.file));
        fields.insert("line".to_owned(), serde_json::json!(facts.line));
    }
    fields.insert("word".to_owned(), serde_json::to_value(word).map_err(|e| format!("the word did not serialise: {e}"))?);
    fields.insert("route".to_owned(), serde_json::json!(facts.route()));
    fields.insert("candidates".to_owned(), serde_json::to_value(candidates).map_err(|e| format!("the candidates did not serialise: {e}"))?);
    Ok(())
}

/// **What drew `entity`, as a report records it** (HC-12, #779): the view file and line of the node a view spawned (or that the node lies
/// inside), the classes and style sheet rules of its nearest classed node, the word it draws and the route an edit takes. **`None` for a
/// node no view is at or above**: the report then writes no `chrome` key, and a build that does not know the key still reads it.
///
/// **The file and line are those of the text in use**, with the SHA-256 and the revision the verdict ring holds for it, so a line
/// never comes from a text that was refused after it (`ChromeVerdicts`; `ViewHost`).
pub fn chrome_origin(world: &World, entity: Entity) -> Option<blueprint_model::feedback::ChromeOrigin> {
    use blueprint_model::feedback::{ChromeOrigin, ChromeRule, ChromeWord};
    let reader = crate::editor_tree::Reader::new(world);
    let source = reader.view_node_of(entity)?;
    let facts = reader.facts(source);
    let (view, path, file) = (facts.view.clone()?, facts.path.clone()?, facts.file.clone()?);
    let host = world.get_resource::<crate::view_host::ViewHost>()?;
    let live_sha = host.live_sha(&file)?.to_owned();
    let revision = world
        .get_resource::<crate::chrome_files::ChromeVerdicts>()
        .and_then(|verdicts| {
            verdicts
                .ring(&file)
                .filter(|v| v.live_sha == live_sha && !matches!(v.outcome, crate::chrome_files::ChromeOutcome::Refused { .. }))
                .map(|v| v.revision)
                .last()
        })
        .unwrap_or(crate::chrome_files::COMPILED_REVISION);
    let classed = reader.classed_node_of(entity);
    let classes = classed.and_then(|c| world.get::<bevy_gooey::StyleClass>(c)).map(|c| c.0.clone()).unwrap_or_default();
    // A world with no style sheet running has no rules to name; the classes are still the node's.
    let rules = classed
        .and_then(|c| inspect(world, c).ok())
        .map(|inspection| inspection.rules.into_iter().map(|rule| ChromeRule { selector: rule.selector, file: rule.layer, line: rule.line }).collect())
        .unwrap_or_default();
    let word = reader.word_of(entity).or_else(|| reader.word_of(source)).map(|w| ChromeWord { key: w.key, file: w.file, line: w.line });
    Some(ChromeOrigin { view, path, file, line: facts.line, classes, rules, word, route: facts.route(), live_sha, revision })
}

/// A declaration as the sheet's own keys, the way a person would write it back.
fn declared(decl: &bevy_gooey::StyleDecl) -> Result<serde_json::Value, String> {
    serde_json::to_value(decl).map_err(|e| format!("a declaration did not serialise: {e}"))
}

/// **Flip the inspector** — the action's whole effect.
pub fn toggle_the_inspector(keyboard: Res<ButtonInput<KeyCode>>, live: Res<crate::keys::Live>, mut inspector: ResMut<StyleInspector>) {
    if !crate::keys::just_pressed(&keyboard, *live, crate::keys::Action::InspectStyle) {
        return;
    }
    // **The key dispatches the operation an agent calls** (E-002, #129), the shape `notice::toggle_journal` set: up or away is
    // the operation's answer, read from the inspector and written back after it.
    let mut ctx = crate::ops::Ctx {
        source: crate::ops::Source::Human,
        session: crate::ops::session_id(),
        view: Some(crate::ops_view::View { style_inspector_open: inspector.on, ..Default::default() }),
        ..crate::ops::Ctx::default()
    };
    let outcome = crate::ops::dispatch(&mut ctx, "view_toggle_style_inspector", &serde_json::json!({}));
    let _ = outcome;
    let on = ctx.view.map_or(inspector.on, |view| view.style_inspector_open);
    if inspector.on != on {
        inspector.on = on;
    }
}

/// **Keep the overlay showing the node under the pointer**, rebuilt only when the answer changes. The pointer over
/// the overlay keeps the last answer, so a rule row can be clicked; **so does a reading of the art under the node**
/// (`crate::art_under`), which hides the node for a few frames and would otherwise make the pointer name what is under it.
pub fn draw_the_inspector(world: &mut World) {
    let on = world.get_resource::<StyleInspector>().is_some_and(|inspector| inspector.on);
    let root = world.query_filtered::<Entity, With<StyleInspectorRoot>>().iter(world).next();
    if !on {
        if let Some(root) = root {
            world.entity_mut(root).despawn();
        }
        if let Some(mut inspector) = world.get_resource_mut::<StyleInspector>() {
            inspector.shown = None;
            inspector.watch = ArtWatch::default();
        }
        return;
    }
    if world.get_resource::<crate::art_under::ArtUnder>().is_some_and(crate::art_under::ArtUnder::is_reading) {
        return;
    }
    let pointer = world.get_resource::<crate::view::Pointer>().and_then(|pointer| pointer.0);
    let over_overlay = match (root, pointer) {
        (Some(root), Some(at)) => {
            let laid = world.get::<ComputedNode>(root).zip(world.get::<UiGlobalTransform>(root));
            laid.is_some_and(|(node, transform)| node.contains_point(*transform, at))
        }
        _ => false,
    };
    if over_overlay && root.is_some() {
        return;
    }
    let node = match pointer {
        Some(at) => node_at(world, at),
        None => Err("the pointer is not over the window".to_owned()),
    };
    let answer = node.clone().and_then(|entity| inspect(world, entity));
    let art = world.resource_scope(|world, mut inspector: Mut<StyleInspector>| inspector.watch.step(world, node.ok()));
    let unchanged = world.get_resource::<StyleInspector>().is_some_and(|inspector| {
        inspector.shown.as_ref().is_some_and(|(shown, shown_art)| *shown == answer && *shown_art == art)
    });
    if unchanged && root.is_some() {
        return;
    }
    // The overlay is mounted once, and its view reads `shown`, so a change of answer needs no rebuild.
    if root.is_none() {
        mount_the_inspector(world);
    }
    if let Some(mut inspector) = world.get_resource_mut::<StyleInspector>() {
        inspector.shown = Some((answer, art));
    }
}

/// The view the overlay is mounted from; `views/style_inspect.yaml` says what it shows.
const VIEW: &str = "style_inspect";

const ENTITY: Word = Word("style_inspect.entity(entity,name,classes,width,height)");
const RULE: Word = Word("style_inspect.rule(selector,place,specificity,sets)");
const RESOLVED: Word = Word("style_inspect.resolved(resolved)");
const COPIED: Word = Word("style_inspect.copied(place)");
const NOT_COPIED: Word = Word("style_inspect.not_copied(why)");
/// The words this module draws through Rust.
const REQUIRED_WORDS: &[Word] = &[ENTITY, RULE, RESOLVED, COPIED, NOT_COPIED];

/// **Mount the overlay's view** at the window's top right, where the hand-built panel stood. A root spawned before the views are read is
/// refused, so it waits here until they are, and `draw_the_inspector` tries again while the overlay is wanted.
fn mount_the_inspector(world: &mut World) {
    let ready = world.get_resource::<bevy_gooey::ViewDefs>().is_some_and(|defs| defs.0.contains_key(VIEW));
    if !ready {
        return;
    }
    let ink = chrome::ink();
    let inset = chrome::space(chrome::STEP_PAD);
    world.spawn((
        ViewRoot { view: VIEW.to_owned() },
        StyleInspectorRoot,
        Name::new("style inspector"),
        crate::view_widgets::style_inspect::mount(inset),
        GlobalZIndex(crate::style::metrics().z.report),
        BackgroundColor(ink.overlay_bg),
        bevy_gooey::InkFollow,
    ));
}

/// **The overlay's state**, which the view reads: the why line when the node cannot be inspected, the entity line, a row per rule with the
/// place a click copies, what the rules resolve to, and the art under the node's words.
fn style_inspect_state(inspector: Res<StyleInspector>, words: Res<Words>) -> Value {
    let mut state = json!({
        "failed": false, "why": "", "inspected": false, "entity": "", "rules": [], "no_rules": false,
        "resolved": "", "art": [], "no_art": false,
    });
    let Some((answer, art)) = inspector.shown.as_ref() else {
        return state;
    };
    match answer {
        Err(why) => {
            state["failed"] = json!(true);
            state["why"] = json!(why);
        }
        Ok(inspection) => {
            let name = inspection.name.as_deref().map_or_else(String::new, |name| format!(" {name}"));
            let classes = inspection.classes.join(".");
            let width = format!("{:.0}", inspection.size_px[0]);
            let height = format!("{:.0}", inspection.size_px[1]);
            let entity = inspection.entity.to_string();
            state["inspected"] = json!(true);
            state["entity"] = json!(words.format(
                ENTITY,
                &[
                    ("entity", entity.as_str()),
                    ("name", name.as_str()),
                    ("classes", classes.as_str()),
                    ("width", width.as_str()),
                    ("height", height.as_str()),
                ],
            ));
            state["no_rules"] = json!(inspection.rules.is_empty());
            let rules: Vec<Value> = inspection
                .rules
                .iter()
                .enumerate()
                .map(|(index, rule)| {
                    let place = match (&rule.path, rule.line) {
                        (Some(path), Some(line)) => format!("{}:{line}", path.display()),
                        (None, Some(line)) => format!("{}:{line} (compiled)", rule.layer),
                        (_, None) => rule.layer.clone(),
                    };
                    let selector = rule.selector.to_string();
                    let specificity = rule.specificity.to_string();
                    let sets = rule.sets.to_string();
                    let line = words.format(
                        RULE,
                        &[
                            ("selector", selector.as_str()),
                            ("place", place.as_str()),
                            ("specificity", specificity.as_str()),
                            ("sets", sets.as_str()),
                        ],
                    );
                    json!({"index": index, "line": line, "copy": copy_of(rule)})
                })
                .collect();
            state["rules"] = json!(rules);
            let resolved = inspection.resolved.to_string();
            state["resolved"] = json!(words.format(RESOLVED, &[("resolved", resolved.as_str())]));
            match art {
                Some(art) => {
                    let lines: Vec<Value> = crate::art_under::lines(art)
                        .into_iter()
                        .enumerate()
                        .map(|(index, text)| json!({"index": index, "text": text}))
                        .collect();
                    state["art"] = json!(lines);
                }
                None => state["no_art"] = json!(true),
            }
        }
    }
    state
}

/// The place a click on a rule copies: its file and line, without the "compiled" note.
fn copy_of(rule: &InspectedRule) -> String {
    let file = rule.path.as_ref().map_or_else(|| rule.layer.clone(), |path| path.display().to_string());
    rule.line.map_or_else(|| file.clone(), |line| format!("{file}:{line}"))
}

/// **A click on a rule row**: put the rule's place on the clipboard, and say so in the status line.
fn open_the_rule(click: On<bevy::picking::events::PointerClick>, rows: Query<&RuleCopy>, mut commands: Commands) {
    let Ok(row) = rows.get(click.entity) else { return };
    let place = row.0.clone();
    commands.queue(move |world: &mut World| {
        let said = copy_the_place(&place);
        let Some(text) = world.get_resource::<Words>().map(|words| match &said {
            Ok(()) => words.format(COPIED, &[("place", place.as_str())]),
            Err(why) => words.format(NOT_COPIED, &[("why", why.as_str())]),
        }) else {
            return;
        };
        if let Some(mut state) = world.get_resource_mut::<crate::editor::EditorState>() {
            if said.is_ok() {
                state.status.note(text);
            } else {
                state.status.problem(text);
            }
        }
    });
}

/// Put a rule's place on the clipboard.
fn copy_the_place(place: &str) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(place.to_owned())).map_err(|e| e.to_string())
}

/// **The inspector's view, its mark, its source and its words**, registered by `view_widgets::register` whatever the build: the view is compiled with
/// the rest and every compiled view must find its sources, while the inspector itself is added in development mode only.
pub(crate) fn register_the_view(app: &mut App) {
    app.view_data_mark::<RuleCopy>("style_inspect_rule");
    app.add_view_source("style_inspect_state", style_inspect_state);
    app.require_words(REQUIRED_WORDS);
}

/// The inspector's resource, its key and its overlay.
pub struct StyleInspectPlugin;

impl Plugin for StyleInspectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StyleInspector>()
            .init_resource::<crate::art_under::ArtUnder>()
            .add_systems(Update, (toggle_the_inspector, crate::art_under::drive_the_art_reads, draw_the_inspector).chain());
    }
}
