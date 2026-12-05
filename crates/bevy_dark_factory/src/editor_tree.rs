//! **The editor's interface as a tree an agent can read** (`docs/design/hot-chrome.md` C7, HC-10, #777).
//!
//! `editor/tree` answers what the editor draws as a bounded tree: each node by a **ref** that names it (not by an index that a
//! later edit shifts), the view, path and line that spawned it, its classes, its words, and where it stands. It is the second half
//! of an inspector: [`crate::style_inspect`] answers *why a pixel looks as it does*, this answers *what is on the screen*.
//!
//! # Refs are names
//!
//! | ref | names |
//! |---|---|
//! | `<view>/<id>` | the node with that `id` in the view (survives an edit that moves it in the file) |
//! | `<view>/<id>[<key>]` | the same node repeated for the item with that key by a `for` |
//! | `<view>@<path>` | a node with no `id`: `reload@root.children[1]` (a path shifts when an earlier sibling is added) |
//! | `hand:<index>v<generation>` | a node no view spawned |
//!
//! A ref that names nothing now (the node is gone, or the file moved it out of the id) is refused with the instruction to read the
//! tree again. Never a guess.
//!
//! # Bounded, and says what it cut (FocusAgent)
//!
//! The answer is cut by depth first (`depth`, default [`DEFAULT_DEPTH`]), then by `max_nodes` and `max_chars`
//! (10.48550/arxiv.2412.05467: an accessibility tree of a page is over 100,000 tokens; 10.48550/arxiv.2404.07972: "we filter the
//! accessibility tree nodes by their tags, visibilities, availabilities"; 10.48550/arxiv.2510.03204: keep the bid and role of the
//! lines that are dropped, so the agent can ask for them). **A client saves a result longer than 50,000 characters to a file**, so
//! `max_chars` is refused above [`MAX_CHARS_CAP`] and the whole answer, serialised, never exceeds it:
//!
//! - **a node cut by depth** leaves one line that names its parent ref, how many children it has and the first
//!   [`CUT_NAMED_CHILDREN`] of them, so the subtree is asked for by name;
//! - **a hand-built subtree with no view in it** collapses to one line with its node count (most of the editor is hand-built until
//!   the migration is far along), and a hand-built node with a view below it is listed so the way to the view stays on screen;
//! - **the last line says `shown N of M`**, and a truncated answer's `next` is the cursor (`after`) that continues it.
//!
//! A scope root (`view`, `ref` or `at`) is never collapsed: it is the node the agent asked about.
//!
//! # `find`
//!
//! `find: {text?, word?, class?, widget?, file?}` returns at most [`FIND_MAX_MATCHES`] matches, each with its path from the root, over
//! the whole scope whatever its depth. Every field given must match.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy_gooey::{StyleClass, ViewDef, ViewDefs, ViewNode, ViewNodeOrigin, ViewRoot, ViewText};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::view_host::{VIEWS_DIR, ViewHost};
use crate::words::{WordText, Words};

/// **How many levels below the scope root an answer lists** unless `depth` says otherwise.
pub const DEFAULT_DEPTH: usize = 3;
/// **The deepest `depth` that is accepted**, in levels.
pub const MAX_DEPTH: usize = 64;
/// **The characters an answer may hold** unless `max_chars` says otherwise.
pub const DEFAULT_MAX_CHARS: usize = 20_000;
/// **The most `max_chars` that is accepted**, in characters. A client saves a result over 50,000 characters to a file
/// (Claude Code's `MAX_MCP_OUTPUT_TOKENS` rule, 25,000 tokens, and its 50,000-character threshold), so the cap is under it.
pub const MAX_CHARS_CAP: usize = 45_000;
/// **The least `max_chars` that is accepted**, in characters: room for one line and the footer.
pub const MIN_MAX_CHARS: usize = 1_000;
/// **The nodes an answer may list** unless `max_nodes` says otherwise.
pub const DEFAULT_MAX_NODES: usize = 200;
/// **The most `max_nodes` that is accepted**, in nodes.
pub const MAX_NODES_CAP: usize = 1_000;
/// **The most matches a `find` returns**.
pub const FIND_MAX_MATCHES: usize = 20;
/// **How many children of a node cut by depth are named** on its cut line.
pub const CUT_NAMED_CHILDREN: usize = 3;
/// **The characters of a node's text a concise line shows**, before an ellipsis.
pub const LINE_TEXT_CLIP_CHARS: usize = 48;
/// **The children a detailed record lists by ref**; a node with more says its `child_count`.
pub const CHILDREN_LISTED: usize = 20;
/// **The characters kept back from `max_chars` for what wraps the lines**: the keys of the envelope and the footer.
pub const ENVELOPE_CHARS: usize = 300;
/// What stands after a view node's `file:line` in its route: how soon a saved edit reaches the screen.
pub const ROUTE_VIEW_SUFFIX: &str = ", about 1 s in development mode";
/// The route of a node no view spawned.
pub const ROUTE_RUST: &str = "Rust: build and relaunch";

/// **Which nodes the tree lists.**
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Include {
    /// Nodes that are shown now (the default).
    #[default]
    Visible,
    /// Every node, hidden or not.
    All,
}

/// **How a node is written.**
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// One line per node (the default).
    #[default]
    Concise,
    /// The full record of each node as JSON.
    Detailed,
}

/// **What `find` looks for**: every field given must match.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// A substring of the node's text, ignoring case.
    #[serde(default)]
    pub text: Option<String>,
    /// A word's full name (`reload.title`), or a part of it.
    #[serde(default)]
    pub word: Option<String>,
    /// A class the node has.
    #[serde(default)]
    pub class: Option<String>,
    /// A registered widget's name.
    #[serde(default)]
    pub widget: Option<String>,
    /// A part of the view file's path.
    #[serde(default)]
    pub file: Option<String>,
}

impl Find {
    fn is_empty(&self) -> bool {
        self.text.is_none() && self.word.is_none() && self.class.is_none() && self.widget.is_none() && self.file.is_none()
    }
}

/// **The parameters of `editor/tree`.** At most one of `view`, `ref` and `at` scopes it; none is the whole interface.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeParams {
    /// A view's id: the nodes that view spawned (every mount of it).
    #[serde(default)]
    pub view: Option<String>,
    /// A node's ref, from an earlier answer.
    #[serde(default, rename = "ref")]
    pub node: Option<String>,
    /// A point in surface pixels: the topmost node there.
    #[serde(default)]
    pub at: Option<[f32; 2]>,
    /// Levels below the scope root to list. Absent is [`DEFAULT_DEPTH`].
    #[serde(default)]
    pub depth: Option<usize>,
    /// The most characters the answer holds. Absent is [`DEFAULT_MAX_CHARS`]; above [`MAX_CHARS_CAP`] is refused.
    #[serde(default)]
    pub max_chars: Option<usize>,
    /// The most nodes the answer lists. Absent is [`DEFAULT_MAX_NODES`]; above [`MAX_NODES_CAP`] is refused.
    #[serde(default)]
    pub max_nodes: Option<usize>,
    /// Which nodes are listed. Absent is `visible`.
    #[serde(default)]
    pub include: Option<Include>,
    /// How a node is written. Absent is `concise`.
    #[serde(default)]
    pub format: Option<Format>,
    /// Look for nodes instead of listing a subtree.
    #[serde(default)]
    pub find: Option<Find>,
    /// The `next` of a truncated answer: continue after that node, with the same other parameters.
    #[serde(default)]
    pub after: Option<String>,
}

/// **What a node says.**
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextFacts {
    /// `word` (a words file's text), `bind` (a source's), `format` (a word with arguments), `glyph`, or `text` (a hand-built node's).
    pub kind: &'static str,
    /// The word's full name, or the bound path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// What is drawn now.
    pub value: String,
}

/// **A word a node draws, and where the words file writes it.**
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WordFacts {
    /// The word's full name, `reload.title`.
    pub key: String,
    /// The words file, `src/words/reload.yaml`.
    pub file: String,
    /// The line the word is written on, from 1.
    pub line: usize,
}

/// **Everything the tree knows of one node.** A key that is `None` is left out of the JSON.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NodeFacts {
    /// The node's name: see the module's table.
    #[serde(rename = "ref")]
    pub reference: String,
    /// The view that spawned it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// Where the node is in its view: `root.children[2]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The node's `id` in the view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The registered widget that built it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget: Option<String>,
    /// The `Name` of a hand-built node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The view this node is the mount point of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mounts: Option<String>,
    /// Its style classes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// The unit marks the view put on it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<String>,
    /// What it says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<TextFacts>,
    /// `[x, y, width, height]` in surface pixels (the picture of `blueprint_capture_still`), whole pixels.
    pub rect: [i32; 4],
    /// Whether it is shown now.
    pub visible: bool,
    /// The view file it was spawned from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The line of that file the node is written on, from 1, in the file as it is in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// **True for a node no view spawned.**
    #[serde(skip_serializing_if = "is_false")]
    pub hand_built: bool,
}

/// serde's `skip_serializing_if` takes a reference.
fn is_false(flag: &bool) -> bool {
    !*flag
}

impl NodeFacts {
    /// `file:line`, or `file` when the line is unknown, or `None` for a node no view spawned.
    pub fn place(&self) -> Option<String> {
        let file = self.file.as_deref()?;
        Some(match self.line {
            Some(line) => format!("{file}:{line}"),
            None => file.to_owned(),
        })
    }

    /// **How an edit reaches this node**: the file and line and the time it takes for a view node, a rebuild for a hand-built one.
    pub fn route(&self) -> String {
        match self.place() {
            Some(place) => format!("{place}{ROUTE_VIEW_SUFFIX}"),
            None => ROUTE_RUST.to_owned(),
        }
    }
}

/// **Reads the facts of a node from the world**: the views, the live lines of their files and the words.
pub struct Reader<'w> {
    world: &'w World,
    defs: Option<&'w ViewDefs>,
    host: Option<&'w ViewHost>,
    words: Option<&'w Words>,
}

impl<'w> Reader<'w> {
    /// A reader over `world`. A world with no views (a release before they are read) reads every node as hand-built.
    pub fn new(world: &'w World) -> Self {
        Reader { world, defs: world.get_resource::<ViewDefs>(), host: world.get_resource::<ViewHost>(), words: world.get_resource::<Words>() }
    }

    /// The world the reader reads.
    pub fn world(&self) -> &'w World {
        self.world
    }

    /// **The definition of the view node `entity` was spawned from**, or `None` for a node no view spawned.
    pub fn def_of(&self, entity: Entity) -> Option<&'w ViewNode> {
        let origin = self.world.get::<ViewNodeOrigin>(entity)?;
        node_at(self.defs?.0.get(&origin.view)?, &origin.path)
    }

    /// **The node's ref**: its name.
    pub fn reference(&self, entity: Entity) -> String {
        match self.world.get::<ViewNodeOrigin>(entity) {
            Some(ViewNodeOrigin { view, id: Some(id), item_key: Some(key), .. }) => format!("{view}/{id}[{key}]"),
            Some(ViewNodeOrigin { view, id: Some(id), item_key: None, .. }) => format!("{view}/{id}"),
            Some(ViewNodeOrigin { view, path, item_key: Some(key), .. }) => format!("{view}@{path}[{key}]"),
            Some(ViewNodeOrigin { view, path, item_key: None, .. }) => format!("{view}@{path}"),
            None => format!("hand:{entity}"),
        }
    }

    /// **Whether the node is shown now**: visible in the hierarchy and with a size.
    pub fn visible(&self, entity: Entity) -> bool {
        let shown = self.world.get::<InheritedVisibility>(entity).is_none_or(|v| v.get());
        shown && self.world.get::<ComputedNode>(entity).is_some_and(|node| node.size().x > 0.0 && node.size().y > 0.0)
    }

    /// **`[x, y, width, height]` in surface pixels**, whole pixels.
    pub fn rect(&self, entity: Entity) -> [i32; 4] {
        let (Some(node), Some(at)) = (self.world.get::<ComputedNode>(entity), self.world.get::<UiGlobalTransform>(entity)) else {
            return [0; 4];
        };
        let size = node.size();
        let centre = at.translation;
        [(centre.x - size.x / 2.0).round() as i32, (centre.y - size.y / 2.0).round() as i32, size.x.round() as i32, size.y.round() as i32]
    }

    /// **The text drawn at the node**: its own `Text`, else the first below it that no view spawned (the target gooey patches).
    pub fn drawn_text(&self, entity: Entity) -> Option<String> {
        if let Some(text) = self.world.get::<Text>(entity) {
            return Some(text.0.clone());
        }
        self.world
            .get::<Children>(entity)?
            .iter()
            .filter(|child| self.world.get::<ViewNodeOrigin>(*child).is_none())
            .find_map(|child| self.drawn_text(child))
    }

    /// **The word a node draws**, and the line of its words file, or `None`.
    pub fn word_of(&self, entity: Entity) -> Option<WordFacts> {
        let key = match (self.def_of(entity).and_then(|def| def.text.as_ref()), self.world.get::<WordText>(entity)) {
            (Some(ViewText::Word(key)), _) => key.clone(),
            (Some(ViewText::Format { word, .. }), _) => word.clone(),
            (None, Some(word_text)) => word_text.word.name().to_owned(),
            _ => return None,
        };
        let (file, line) = self.words?.origin(&key)?;
        Some(WordFacts { key, file: file.to_owned(), line })
    }

    /// **What the node says.**
    pub fn text_facts(&self, entity: Entity) -> Option<TextFacts> {
        let value = self.drawn_text(entity);
        match self.def_of(entity) {
            Some(def) => match def.text.as_ref()? {
                ViewText::Word(key) => Some(TextFacts { kind: "word", key: Some(key.clone()), value: value.unwrap_or_default() }),
                ViewText::Bind(path) => Some(TextFacts { kind: "bind", key: Some(path.clone()), value: value.unwrap_or_default() }),
                ViewText::Format { word, .. } => Some(TextFacts { kind: "format", key: Some(word.clone()), value: value.unwrap_or_default() }),
                ViewText::Glyph(glyph) => Some(TextFacts { kind: "glyph", key: None, value: glyph.clone() }),
            },
            None => {
                let value = value?;
                Some(match self.world.get::<WordText>(entity) {
                    Some(word_text) => TextFacts { kind: "word", key: Some(word_text.word.name().to_owned()), value },
                    None => TextFacts { kind: "text", key: None, value },
                })
            }
        }
    }

    /// **The view file of a node and the line it stands on** in the file as it is in use.
    pub fn place_of(&self, entity: Entity) -> (Option<String>, Option<usize>) {
        let Some(origin) = self.world.get::<ViewNodeOrigin>(entity) else { return (None, None) };
        let file = view_file(&origin.view);
        let line = self.host.and_then(|host| host.line_of(&file, &origin.path));
        (Some(file), line)
    }

    /// **Everything known of one node.**
    pub fn facts(&self, entity: Entity) -> NodeFacts {
        let origin = self.world.get::<ViewNodeOrigin>(entity);
        let def = self.def_of(entity);
        let (file, line) = self.place_of(entity);
        NodeFacts {
            reference: self.reference(entity),
            view: origin.map(|o| o.view.clone()),
            path: origin.map(|o| o.path.clone()),
            id: origin.and_then(|o| o.id.clone()),
            widget: def.map(|d| d.widget.clone()),
            name: if origin.is_none() { self.world.get::<Name>(entity).map(|n| n.as_str().to_owned()) } else { None },
            mounts: self.world.get::<ViewRoot>(entity).map(|root| root.view.clone()),
            classes: self.world.get::<StyleClass>(entity).map(|c| c.0.clone()).unwrap_or_default(),
            marks: def.map(|d| d.mark.clone()).unwrap_or_default(),
            text: self.text_facts(entity),
            rect: self.rect(entity),
            visible: self.visible(entity),
            file,
            line,
            hand_built: origin.is_none(),
        }
    }

    /// **The UI children of a node**, in order.
    pub fn children(&self, entity: Entity) -> Vec<Entity> {
        self.world.get::<Children>(entity).map(|c| c.iter().filter(|child| self.world.get::<Node>(*child).is_some()).collect()).unwrap_or_default()
    }

    /// **The node and its ancestors that stand under no UI parent**: the node's chain from the root, root first.
    pub fn chain_from_root(&self, entity: Entity) -> Vec<Entity> {
        let mut chain = vec![entity];
        let mut at = entity;
        while let Some(parent) = self.world.get::<ChildOf>(at).map(ChildOf::parent) {
            if self.world.get::<Node>(parent).is_none() {
                break;
            }
            chain.push(parent);
            at = parent;
        }
        chain.reverse();
        chain
    }

    /// **The nearest node, the node itself first and then its ancestors, that a view spawned.**
    pub fn view_node_of(&self, entity: Entity) -> Option<Entity> {
        self.chain_from_root(entity).into_iter().rev().find(|e| self.world.get::<ViewNodeOrigin>(*e).is_some())
    }

    /// **The nearest node with a style class**, the node itself first and then its ancestors.
    pub fn classed_node_of(&self, entity: Entity) -> Option<Entity> {
        self.chain_from_root(entity).into_iter().rev().find(|e| self.world.get::<StyleClass>(*e).is_some_and(|c| !c.0.is_empty()))
    }

    /// **How many nodes draw the same word**: the nodes that name it in a view and the hand-built ones that carry it.
    pub fn drawn_by(&self, word: &str) -> usize {
        let mut count = 0;
        for entity in self.world.iter_entities() {
            let id = entity.id();
            if self.world.get::<Node>(id).is_none() {
                continue;
            }
            let named = match self.def_of(id).and_then(|def| def.text.as_ref()) {
                Some(ViewText::Word(key)) => key == word,
                Some(ViewText::Format { word: key, .. }) => key == word,
                _ => false,
            };
            if named || self.world.get::<WordText>(id).is_some_and(|w| w.word.name() == word) {
                count += 1;
            }
        }
        count
    }

    /// **How many live nodes were spawned from the view node at `path` of `view`**: a node a `for` repeats is that many.
    pub fn instances_of(&self, view: &str, path: &str) -> usize {
        self.world.iter_entities().filter(|e| e.get::<ViewNodeOrigin>().is_some_and(|o| o.view == view && o.path == path)).count()
    }
}

/// **The view file of a view id**: `src/views/<view>.yaml`.
pub fn view_file(view: &str) -> String {
    format!("{VIEWS_DIR}/{view}.yaml")
}

/// **The node of `def` at `path`** (`root`, `root.children[2]`), or `None`.
pub fn node_at<'a>(def: &'a ViewDef, path: &str) -> Option<&'a ViewNode> {
    let mut node = &def.root;
    let mut rest = path.strip_prefix("root")?;
    while !rest.is_empty() {
        let (index, tail) = rest.strip_prefix(".children[")?.split_once(']')?;
        node = node.children.get(index.parse::<usize>().ok()?)?;
        rest = tail;
    }
    Some(node)
}

/// **A ref that names nothing now**, with what to do about it.
fn stale(reference: &str) -> String {
    format!("`{reference}` names no node now: the tree has changed since it was read, so call editor_tree again for the current refs")
}

/// **The node a ref names**, or why it names none (module table).
pub fn resolve(world: &World, reference: &str) -> Result<Entity, String> {
    let nodes = || world.iter_entities().filter(|e| e.contains::<Node>());
    if let Some(entity) = reference.strip_prefix("hand:") {
        return nodes().map(|e| e.id()).find(|id| id.to_string() == entity).ok_or_else(|| stale(reference));
    }
    let origin_of = |e: &EntityRef| e.get::<ViewNodeOrigin>().cloned();
    let matches: Vec<Entity> = if let Some((view, rest)) = reference.split_once('@') {
        // `root.children[0]` or `root.children[0][3]`: a trailing `[key]` counts only when what is left is still a node path.
        let (path, key) = match rest.rsplit_once('[') {
            Some((path, key)) if (path == "root" || path.ends_with(']')) && key.ends_with(']') => (path, Some(&key[..key.len() - 1])),
            _ => (rest, None),
        };
        nodes()
            .filter(|e| origin_of(e).is_some_and(|o| o.view == view && o.path == path && o.id.is_none() && o.item_key.as_deref() == key))
            .map(|e| e.id())
            .collect()
    } else if let Some((view, rest)) = reference.split_once('/') {
        let (id, key) = match rest.split_once('[') {
            Some((id, key)) => (id, key.strip_suffix(']')),
            None => (rest, None),
        };
        nodes().filter(|e| origin_of(e).is_some_and(|o| o.view == view && o.id.as_deref() == Some(id) && o.item_key.as_deref() == key)).map(|e| e.id()).collect()
    } else {
        return Err(format!("`{reference}` is not a ref: a ref is `<view>/<id>`, `<view>/<id>[<key>]`, `<view>@<path>` or `hand:<index>v<generation>`"));
    };
    match matches.as_slice() {
        [] => Err(stale(reference)),
        [one] => Ok(*one),
        many => Err(format!("`{reference}` names {} nodes (the view is mounted more than once): scope by `at` instead", many.len())),
    }
}

/// **The nodes of the interface that stand under no UI parent**, in entity order.
pub fn roots(world: &World) -> Vec<Entity> {
    let mut found: Vec<Entity> = world
        .iter_entities()
        .filter(|e| e.contains::<Node>())
        .filter(|e| e.get::<ChildOf>().is_none_or(|parent| world.get::<Node>(parent.parent()).is_none()))
        .map(|e| e.id())
        .collect();
    found.sort();
    found
}

/// **What the answer says of how it was cut**: one node cut by depth.
struct Cut {
    /// How many children the node has.
    count: usize,
    /// How many nodes are below it, all levels.
    hidden: usize,
    /// The first of them.
    first: Vec<Entity>,
}

/// **One line of the answer.**
struct Entry {
    entity: Entity,
    depth: usize,
    /// A hand-built subtree with no view in it, written as this one line: the nodes below it.
    collapsed: Option<usize>,
    cut: Option<Cut>,
    /// A `find` match's chain from the root, root first.
    via: Vec<Entity>,
}

/// **The walk that decides which nodes are lines.**
struct Walk<'a, 'w> {
    reader: &'a Reader<'w>,
    include: Include,
    depth: usize,
    has_view: HashMap<Entity, bool>,
    entries: Vec<Entry>,
    /// Every node in the scope that passes `include`, listed or not.
    total: usize,
}

impl Walk<'_, '_> {
    fn passes(&self, entity: Entity) -> bool {
        self.include == Include::All || self.reader.visible(entity)
    }

    fn kids(&self, entity: Entity) -> Vec<Entity> {
        self.reader.children(entity).into_iter().filter(|child| self.passes(*child)).collect()
    }

    fn subtree_size(&self, entity: Entity) -> usize {
        1 + self.kids(entity).into_iter().map(|child| self.subtree_size(child)).sum::<usize>()
    }

    /// Whether a view node or a mount is at or below `entity`.
    fn holds_view(&mut self, entity: Entity) -> bool {
        if let Some(known) = self.has_view.get(&entity) {
            return *known;
        }
        let world = self.reader.world();
        let mut found = world.get::<ViewNodeOrigin>(entity).is_some() || world.get::<ViewRoot>(entity).is_some();
        if !found {
            for child in self.reader.children(entity) {
                if self.holds_view(child) {
                    found = true;
                    break;
                }
            }
        }
        self.has_view.insert(entity, found);
        found
    }

    fn walk(&mut self, entity: Entity, depth: usize, scope_root: bool) {
        if !scope_root && !self.holds_view(entity) {
            let size = self.subtree_size(entity);
            self.total += size;
            self.entries.push(Entry { entity, depth, collapsed: Some(size - 1), cut: None, via: Vec::new() });
            return;
        }
        self.total += 1;
        let kids = self.kids(entity);
        if depth >= self.depth && !kids.is_empty() {
            let hidden = kids.iter().map(|kid| self.subtree_size(*kid)).sum::<usize>();
            self.total += hidden;
            let cut = Cut { count: kids.len(), hidden, first: kids.iter().take(CUT_NAMED_CHILDREN).copied().collect() };
            self.entries.push(Entry { entity, depth, collapsed: None, cut: Some(cut), via: Vec::new() });
            return;
        }
        self.entries.push(Entry { entity, depth, collapsed: None, cut: None, via: Vec::new() });
        for kid in kids {
            self.walk(kid, depth + 1, false);
        }
    }
}

/// Whether `facts` is what `find` looks for.
fn matches(find: &Find, facts: &NodeFacts, word: Option<&WordFacts>) -> bool {
    let has = |wanted: &Option<String>, ok: &dyn Fn(&str) -> bool| wanted.as_deref().is_none_or(ok);
    has(&find.text, &|t| facts.text.as_ref().is_some_and(|x| x.value.to_lowercase().contains(&t.to_lowercase())))
        && has(&find.word, &|w| word.is_some_and(|x| x.key.contains(w)) || facts.text.as_ref().is_some_and(|t| t.kind == "word" && t.key.as_deref().is_some_and(|k| k.contains(w))))
        && has(&find.class, &|c| facts.classes.iter().any(|class| class == c))
        && has(&find.widget, &|w| facts.widget.as_deref() == Some(w))
        && has(&find.file, &|f| facts.file.as_deref().is_some_and(|file| file.contains(f)))
}

/// **Every node in the scope that `find` matches**, with its chain from the root, and how many there are in all.
fn find_entries(reader: &Reader, scope: &[Entity], include: Include, find: &Find) -> (Vec<Entry>, usize) {
    let mut entries = Vec::new();
    let mut total = 0;
    let mut stack: Vec<(Entity, Vec<Entity>)> = scope.iter().rev().map(|root| (*root, reader.chain_from_root(*root))).collect();
    while let Some((entity, chain)) = stack.pop() {
        if include == Include::Visible && !reader.visible(entity) {
            continue;
        }
        let facts = reader.facts(entity);
        let word = reader.word_of(entity);
        if matches(find, &facts, word.as_ref()) {
            total += 1;
            if entries.len() < FIND_MAX_MATCHES {
                entries.push(Entry { entity, depth: 0, collapsed: None, cut: None, via: chain.clone() });
            }
        }
        for child in reader.children(entity).into_iter().rev() {
            let mut next = chain.clone();
            next.push(child);
            stack.push((child, next));
        }
    }
    (entries, total)
}

/// One node's text, clipped to a line.
fn clipped(text: &str) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if flat.chars().count() <= LINE_TEXT_CLIP_CHARS {
        return flat;
    }
    let mut kept: String = flat.chars().take(LINE_TEXT_CLIP_CHARS).collect();
    kept.push('…');
    kept
}

/// **One node as a concise line**: `ref  widget .classes  "text"  [x,y,w,h]  file:line`, indented by depth.
fn concise_line(entry: &Entry, facts: &NodeFacts) -> String {
    let indent = "  ".repeat(entry.depth);
    let [x, y, w, h] = facts.rect;
    let mut line = format!("{indent}{}  ", facts.reference);
    match (&facts.widget, entry.collapsed) {
        (Some(widget), _) => line.push_str(widget),
        (None, Some(below)) => {
            line.push_str("hand-built");
            if let Some(name) = &facts.name {
                line.push_str(&format!(" {name}"));
            }
            line.push_str(&match below {
                0 => String::new(),
                n => format!(" +{n} nodes"),
            });
        }
        (None, None) => {
            line.push_str("hand-built");
            if let Some(name) = &facts.name {
                line.push_str(&format!(" {name}"));
            }
            if let Some(view) = &facts.mounts {
                line.push_str(&format!(" mounts {view}"));
            }
        }
    }
    for class in &facts.classes {
        line.push_str(&format!(" .{class}"));
    }
    if let Some(text) = &facts.text {
        line.push_str(&format!("  \"{}\"", clipped(&text.value)));
    }
    line.push_str(&format!("  [{x},{y},{w},{h}]"));
    if !facts.visible {
        line.push_str("  hidden");
    }
    if let Some(place) = facts.place() {
        line.push_str(&format!("  {place}"));
    }
    line
}

/// **The line that says what a node cut by depth hides**: its parent ref, how many children, the first few of them.
fn cut_line(reader: &Reader, entry: &Entry, cut: &Cut) -> String {
    let indent = "  ".repeat(entry.depth + 1);
    let first: Vec<String> = cut.first.iter().map(|child| reader.reference(*child)).collect();
    let more = if cut.count > first.len() { ", …" } else { "" };
    format!(
        "{indent}↳ {}: {} children cut by depth ({} nodes below): {}{more}",
        reader.reference(entry.entity),
        cut.count,
        cut.hidden,
        first.join(", ")
    )
}

/// What the answer cost, in the characters of its serialised form.
fn cost(text: &str) -> usize {
    serde_json::to_string(text).map_or(text.len() + 2, |quoted| quoted.len()) + 1
}

/// **The scope roots of a request**, and what to call the scope.
fn scope_of(world: &mut World, p: &TreeParams) -> Result<(Vec<Entity>, bool, Value), String> {
    let given = [p.view.is_some(), p.node.is_some(), p.at.is_some()].into_iter().filter(|g| *g).count();
    if given > 1 {
        return Err("pass at most one of view, ref and at: each scopes the tree on its own".to_owned());
    }
    if let Some(view) = &p.view {
        let mounts: Vec<Entity> = world.iter_entities().filter(|e| e.get::<ViewRoot>().is_some_and(|root| &root.view == view)).map(|e| e.id()).collect();
        let reader = Reader::new(world);
        let mut nodes: Vec<Entity> = mounts.iter().flat_map(|mount| reader.children(*mount)).filter(|child| world.get::<ViewNodeOrigin>(*child).is_some()).collect();
        nodes.sort();
        if nodes.is_empty() {
            let mut mounted: Vec<String> = world.iter_entities().filter_map(|e| e.get::<ViewRoot>().map(|root| root.view.clone())).collect();
            mounted.sort();
            mounted.dedup();
            return Err(format!("no view `{view}` is mounted: the mounted views are {}", mounted.join(", ")));
        }
        return Ok((nodes, true, json!({"view": view})));
    }
    if let Some(reference) = &p.node {
        let entity = resolve(world, reference)?;
        return Ok((vec![entity], true, json!({"ref": reference})));
    }
    if let Some([x, y]) = p.at {
        let entity = crate::style_inspect::node_at_any(world, Vec2::new(x, y)).ok_or_else(|| format!("no node is under ({x:.0}, {y:.0})"))?;
        let reader = Reader::new(world);
        let ancestors: Vec<String> = reader.chain_from_root(entity).iter().map(|e| reader.reference(*e)).collect();
        return Ok((vec![entity], true, json!({"at": [x, y], "ref": reader.reference(entity), "from_root": ancestors})));
    }
    Ok((roots(world), false, json!({"root": true})))
}

/// **`editor/tree`**: the interface as a bounded tree, or what `find` matches in it.
pub fn tree(world: &mut World, p: &TreeParams) -> Result<Value, String> {
    let max_chars = p.max_chars.unwrap_or(DEFAULT_MAX_CHARS);
    if !(MIN_MAX_CHARS..=MAX_CHARS_CAP).contains(&max_chars) {
        return Err(format!(
            "max_chars {max_chars} is outside {MIN_MAX_CHARS}..={MAX_CHARS_CAP}: a client saves a result longer than 50,000 characters to a file, so the cap is {MAX_CHARS_CAP}"
        ));
    }
    let max_nodes = p.max_nodes.unwrap_or(DEFAULT_MAX_NODES);
    if !(1..=MAX_NODES_CAP).contains(&max_nodes) {
        return Err(format!("max_nodes {max_nodes} is outside 1..={MAX_NODES_CAP}"));
    }
    let depth = p.depth.unwrap_or(DEFAULT_DEPTH);
    if depth > MAX_DEPTH {
        return Err(format!("depth {depth} is above {MAX_DEPTH}"));
    }
    if let Some(find) = &p.find
        && find.is_empty()
    {
        return Err("find names nothing: give at least one of text, word, class, widget and file".to_owned());
    }
    if p.find.is_some() && p.after.is_some() {
        return Err("a find has no cursor: narrow it with more fields instead".to_owned());
    }
    let include = p.include.unwrap_or_default();
    let format = p.format.unwrap_or_default();
    let (scope, scope_root, scope_json) = scope_of(world, p)?;

    let reader = Reader::new(world);
    let (entries, total) = match &p.find {
        Some(find) => find_entries(&reader, &scope, include, find),
        None => {
            let mut walk = Walk { reader: &reader, include, depth, has_view: HashMap::new(), entries: Vec::new(), total: 0 };
            for root in &scope {
                if include == Include::Visible && !reader.visible(*root) && !scope_root {
                    continue;
                }
                walk.walk(*root, 0, scope_root);
            }
            (walk.entries, walk.total)
        }
    };

    let start = match &p.after {
        None => 0,
        Some(cursor) => {
            let entity = resolve(world, cursor).map_err(|why| format!("the cursor {why}"))?;
            entries
                .iter()
                .position(|entry| entry.entity == entity)
                .map(|at| at + 1)
                .ok_or_else(|| format!("`{cursor}` is not in this answer's tree: continue with the same view, ref, at, depth and include as the answer that gave it"))?
        }
    };

    let budget = max_chars.saturating_sub(ENVELOPE_CHARS + scope_json.to_string().len());
    let mut spent = 0;
    let mut lines: Vec<String> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();
    let mut shown = 0;
    let mut last: Option<Entity> = None;
    let mut truncated = false;
    for entry in &entries[start..] {
        let facts = reader.facts(entry.entity);
        let (piece, cost_of) = match format {
            Format::Concise => {
                let mut piece = vec![concise_line(entry, &facts)];
                if let Some(cut) = &entry.cut {
                    piece.push(cut_line(&reader, entry, cut));
                }
                if !entry.via.is_empty() {
                    let via: Vec<String> = entry.via.iter().map(|e| reader.reference(*e)).collect();
                    piece.push(format!("    via {}", via.join(" > ")));
                }
                let cost_of = piece.iter().map(|line| cost(line)).sum::<usize>();
                (Piece::Lines(piece), cost_of)
            }
            Format::Detailed => {
                let mut record = serde_json::to_value(&facts).map_err(|e| format!("a node did not serialise: {e}"))?;
                if let Some(fields) = record.as_object_mut() {
                    let kids = reader.children(entry.entity);
                    fields.insert("children".to_owned(), json!(kids.iter().take(CHILDREN_LISTED).map(|k| reader.reference(*k)).collect::<Vec<_>>()));
                    if kids.len() > CHILDREN_LISTED {
                        fields.insert("child_count".to_owned(), json!(kids.len()));
                    }
                    if let Some(below) = entry.collapsed {
                        fields.insert("collapsed_nodes".to_owned(), json!(below));
                    }
                    if let Some(cut) = &entry.cut {
                        fields.insert(
                            "cut".to_owned(),
                            json!({"children": cut.count, "nodes_below": cut.hidden, "first": cut.first.iter().map(|k| reader.reference(*k)).collect::<Vec<_>>()}),
                        );
                    }
                    if !entry.via.is_empty() {
                        fields.insert("from_root".to_owned(), json!(entry.via.iter().map(|e| reader.reference(*e)).collect::<Vec<_>>()));
                    }
                }
                let cost_of = serde_json::to_string(&record).map_or(0, |s| s.len()) + 1;
                (Piece::Record(record), cost_of)
            }
        };
        if shown > 0 && (shown >= max_nodes || spent + cost_of > budget) {
            truncated = true;
            break;
        }
        spent += cost_of;
        shown += 1;
        last = Some(entry.entity);
        match piece {
            Piece::Lines(piece) => lines.extend(piece),
            Piece::Record(record) => nodes.push(record),
        }
    }
    let truncated = truncated || start + shown < entries.len();
    let cut_by_find = p.find.is_some() && total > shown;
    let next = if truncated && p.find.is_none() { last.map(|entity| reader.reference(entity)) } else { None };
    let what = if p.find.is_some() { "matches" } else { "nodes" };
    let footer = match (&next, cut_by_find) {
        (Some(next), _) => format!("shown {shown} of {total} {what}; cut by the limits, continue with after={next}"),
        (None, true) => format!("shown {shown} of {total} {what}; narrow the find to see the rest"),
        (None, false) => format!("shown {shown} of {total} {what}"),
    };
    let mut answer = json!({"scope": scope_json, "shown": shown, "total": total, "truncated": truncated || cut_by_find, "next": next});
    if let Some(fields) = answer.as_object_mut() {
        match format {
            Format::Concise => {
                lines.push(footer);
                fields.insert("text".to_owned(), json!(lines.join("\n")));
            }
            Format::Detailed => {
                fields.insert("nodes".to_owned(), json!(nodes));
                fields.insert("summary".to_owned(), json!(footer));
            }
        }
    }
    Ok(answer)
}

/// One entry as it is written.
enum Piece {
    Lines(Vec<String>),
    Record(Value),
}
