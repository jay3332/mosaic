//! What assistive technology sees.
//!
//! The tree follows chapter 19 of the specification: an item for every view that means something, in the order in which
//! views are written, without what is hidden or behind a modal layer. [`Scene::access_tree`] makes it from scratch.
//! [`Scene::access_update`] says what is different since the last time, and costs nothing until it is called once: then
//! the scene starts to note what changes.
//!
//! An update goes through all views that are shown, but what they mean and what is written in them is only found out
//! again where something changed. `walk` makes the tree, `meaning` says what a view is by itself, `around` what others
//! say about it, `text` where the letters are, and `kit` turns all of it into updates for AccessKit.

mod around;
#[cfg(feature = "accesskit")]
mod kit;
mod meaning;
mod text;
#[cfg(feature = "accesskit")]
mod uikit;
mod walk;

use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{InputKind, Live, Role, Tristate};

use crate::{NodeId, Point, Rect, Scene, Str};

pub(crate) use meaning::{is_named_by_texts, paragraph};
pub(crate) use text::shown_text;
pub(crate) use walk::{front, is_in_front};

use walk::Known;

/// What can be done to a view with [`crate::AssistAction`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct AccessActions(u8);

impl AccessActions {
    /// Nothing.
    pub const NONE: Self = Self(0);
    /// Press it, as with a click.
    pub const PRESS: Self = Self(1);
    /// Give it the keyboard focus.
    pub const FOCUS: Self = Self(1 << 1);
    /// Go to the next value.
    pub const INCREMENT: Self = Self(1 << 2);
    /// Go to the previous value.
    pub const DECREMENT: Self = Self(1 << 3);
    /// Replace its text.
    pub const SET_TEXT: Self = Self(1 << 4);
    /// Scroll until it can be seen.
    pub const SCROLL_INTO_VIEW: Self = Self(1 << 5);
    /// Pick it up, to carry it to another place.
    pub const MOVE: Self = Self(1 << 6);

    /// All that are in one of the two.
    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether all of `other` can be done.
    pub const fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// The value of a slider or progress bar.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct AccessRange {
    /// Where it is.
    pub now: f32,
    /// The least it can be.
    pub min: f32,
    /// The greatest.
    pub max: f32,
}

/// What is special about a text field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AccessField {
    /// What it is for.
    pub kind: InputKind,
    /// Lines are allowed.
    pub multiline: bool,
    /// Shows a dot for every character. [`AccessNode::value`] has the dots, too.
    pub secure: bool,
    /// The text can't be changed.
    pub read_only: bool,
}

/// Text of a field, or of a `Text` with `selectable`, as it is on the screen.
#[derive(Clone, PartialEq, Debug)]
pub struct AccessText {
    /// Its pieces, in the order they are read in. At least one, which can be empty.
    pub runs: Rc<[AccessRun]>,
    /// Where the first line starts, in px of the window. Boxes of runs are relative to it.
    pub at: Point,
    /// Where the selection starts and where the caret is, in characters. They are the same if nothing is selected.
    /// Nothing for a view without the focus that nothing was ever selected in.
    pub selection: Option<(u32, u32)>,
}

/// Letters next to each other on one line that are read in one direction.
#[derive(Clone, PartialEq, Debug)]
pub struct AccessRun {
    /// Which characters it has, a line break at its end included.
    pub range: Range<u32>,
    /// Number of the line.
    pub line: u32,
    /// Its letters.
    pub text: Str,
    /// Its box in px, from [`AccessText::at`].
    pub rect: Rect,
    /// Read from the right.
    pub rtl: bool,
    /// For each thing that people see as one character, how many bytes of the text it has.
    pub letters: Rc<[u8]>,
    /// Where each of them starts and how wide it is, in px from the side where the run starts. Empty for lines far away
    /// from the caret, and for very long ones.
    pub places: Rc<[(f32, f32)]>,
    /// Numbers of the letters that words start with.
    pub words: Rc<[u8]>,
}

/// One item of the accessibility tree: a view, and what assistive technology says about it.
#[derive(Clone, PartialEq, Debug)]
pub struct AccessNode {
    /// The view.
    pub node: NodeId,
    /// The item around it. Only the outermost one has none.
    pub parent: Option<NodeId>,
    /// The items in it, in reading order.
    pub children: Vec<NodeId>,
    /// What it is. [`Role::None`] only for the outermost view of the window, which is always an item.
    pub role: Role,
    /// Its name.
    pub label: Str,
    /// What a control is set to, or the text of a text field.
    pub value: Str,
    /// More about it.
    pub hint: Str,
    /// The keys that do the same as a press on it, such as `Ctrl+S`.
    pub keys: Str,
    /// What an empty text field shows.
    pub placeholder: Str,
    /// Its `id`, for tests and tools.
    pub id: Str,
    /// Of a heading or an item of a tree, from 1. 0 for others.
    pub level: i32,
    /// Whether a checkbox or switch is on.
    pub checked: Tristate,
    /// Whether what it opens is open.
    pub expanded: Tristate,
    /// It is a list in which several entries can be chosen.
    pub several: bool,
    /// It is the chosen one.
    pub selected: bool,
    /// It, or something around it, can't be used.
    pub disabled: bool,
    /// It is a layer that everything else waits for.
    pub modal: bool,
    /// Whether changes in it are read out, by itself or because of a view around it.
    pub live: Live,
    /// The value of a slider or progress bar.
    pub range: Option<AccessRange>,
    /// What is special about a text field.
    pub field: Option<AccessField>,
    /// The part of it that can be seen, in px of the window. If that is nothing, a rectangle without a size at the edge
    /// where it went out of sight.
    pub bounds: Rect,
    /// What can be done to it.
    pub actions: AccessActions,
    /// The item that names it.
    pub labelled_by: Option<NodeId>,
    /// The item that says more about it.
    pub described_by: Option<NodeId>,
    /// The list that it is used to choose from.
    pub controls: Option<NodeId>,
    /// The item in that list that Enter would choose. It is what people work with while the focus stays here.
    pub active: Option<NodeId>,
    /// Which one it is among others like it, from 1, and how many there are, also those that a lazy container has no
    /// views for.
    pub position: Option<(u32, u32)>,
    /// How many of them there are in it, if it is a list of any kind.
    pub count: Option<u32>,
    /// Where its letters are.
    pub text: Option<AccessText>,
}

/// The accessibility tree of a window.
#[derive(Clone, Debug)]
pub struct AccessTree {
    /// The items, each before those in it. The first one is the outermost view of the window.
    pub items: Vec<AccessNode>,
    /// The item with the keyboard focus, or the first one.
    pub focus: NodeId,
    /// For each node by its index, the number of its item plus one.
    places: Vec<u32>,
}

impl AccessTree {
    fn empty(root: NodeId) -> Self {
        Self {
            items: Vec::new(),
            focus: root,
            places: Vec::new(),
        }
    }

    /// The item of a view, if it is one.
    pub fn get(&self, node: NodeId) -> Option<&AccessNode> {
        let item = self.items.get(number_at(&self.places, node)?)?;
        (item.node == node).then_some(item)
    }
}

/// The number of the item of a node, if it has one.
fn number_at(places: &[u32], node: NodeId) -> Option<usize> {
    let place = places.get(node.index() as usize)?;
    Some(place.checked_sub(1)? as usize)
}

impl PartialEq for AccessTree {
    fn eq(&self, other: &Self) -> bool {
        self.focus == other.focus && self.items == other.items
    }
}

/// What is different in an accessibility tree.
#[derive(Clone, PartialEq, Debug)]
pub struct AccessUpdate {
    /// Items that are new or in any way different, each before those in it. An item whose children are others is one.
    pub changed: Vec<AccessNode>,
    /// Views that aren't items anymore. Those around them are in `changed`.
    pub removed: Vec<NodeId>,
    /// The item with the keyboard focus, or the outermost one.
    pub focus: NodeId,
    /// Something to be read out at once, whatever has the focus.
    pub said: Option<Str>,
    /// Something to be read out as soon as there is time, one line for each text.
    pub aside: Option<Str>,
}

/// What is known about the accessibility tree.
#[derive(Default)]
pub(crate) struct AccessState {
    /// Nothing is noted until someone asks, which is most of the time.
    wanted: bool,
    /// Something may be different.
    pub(crate) stale: bool,
    known: Known,
    /// The tree as it was last given out.
    last: Option<AccessTree>,
    /// The scale of the window that AccessKit knows of.
    #[cfg(feature = "accesskit")]
    scale: f32,
    /// What AccessKit was told to read out last, when there is time and at once.
    #[cfg(feature = "accesskit")]
    voices: [Option<Str>; 2],
    /// AccessKit speaks to UIKit.
    #[cfg(feature = "accesskit")]
    pub(crate) uikit: bool,
    /// What was said, the last one at the end.
    said: Vec<Str>,
    /// What wasn't given out yet.
    now: Option<Str>,
    later: Vec<String>,
}

/// How many things that were said are kept.
const MOST_SAID: usize = 100;

/// What a view is called, as assistive technology says it. Nothing for a group without a label.
pub(crate) fn name_of(scene: &Scene, ix: u32) -> Str {
    let mut known = Known::default();
    let meaning = known.fact(scene, ix).meaning.clone();
    let label = meaning.as_ref().map_or(Str::default(), |m| m.label.clone());
    let is_named =
        scene.nodes[ix].carried() != 0 || meaning.is_some_and(|m| is_named_by_texts(m.role));
    match label.is_empty() && is_named {
        true => known.texts(scene, ix),
        false => label,
    }
}

/// Called when the meaning, the text, the size or the children of a node may have changed.
pub(crate) fn changed(scene: &mut Scene, ix: u32) {
    if scene.access.wanted {
        scene.access.stale = true;
        scene.access.known.forget(&scene.nodes, ix);
    }
}

/// Called when places on the screen, the focus or the window may have changed.
pub(crate) fn moved(scene: &mut Scene) {
    scene.access.stale = true;
}

impl Scene {
    /// The accessibility tree as of the last frame.
    pub fn access_tree(&self) -> AccessTree {
        walk::tree(self, &mut Known::default(), front(self))
    }

    /// The tree that the last [`access_update`](Self::access_update) told about.
    pub fn access_told(&self) -> Option<&AccessTree> {
        self.access.last.as_ref()
    }

    /// The same with what is behind a modal layer, for tools.
    pub(crate) fn access_tree_of_all(&self) -> AccessTree {
        walk::tree(self, &mut Known::default(), None)
    }

    /// What is different in the accessibility tree since the last call. Call it after a [`frame`](Self::frame). The first
    /// call gives all of it. Nothing if everything is the same.
    ///
    /// Assistive technology answers with [`crate::Input::Assist`].
    pub fn access_update(&mut self) -> Option<AccessUpdate> {
        let mut state = std::mem::take(&mut self.access);
        if state.wanted && !state.stale {
            self.access = state;
            return None;
        }
        state.wanted = true;
        state.stale = false;
        let new = walk::tree(self, &mut state.known, front(self));
        let old = state.last.take();
        let old = old.unwrap_or_else(|| AccessTree::empty(new.focus));
        let is_new = |item: &&AccessNode| old.get(item.node) != Some(item);
        let update = AccessUpdate {
            changed: new.items.iter().filter(is_new).cloned().collect(),
            removed: old
                .items
                .iter()
                .map(|item| item.node)
                .filter(|&node| new.get(node).is_none())
                .collect(),
            focus: new.focus,
            said: state.now.take(),
            aside: (!state.later.is_empty()).then(|| state.later.join("\n").into()),
        };
        state.later.clear();
        let same = update.changed.is_empty()
            && update.removed.is_empty()
            && update.said.is_none()
            && update.aside.is_none()
            && old.focus == new.focus;
        state.last = Some(new);
        self.access = state;
        (!same).then_some(update)
    }

    /// Nobody needs [`access_update`](Self::access_update) anymore. If it is called later, it gives the whole tree
    /// again.
    pub fn end_access(&mut self) {
        self.access = AccessState {
            said: std::mem::take(&mut self.access.said),
            #[cfg(feature = "accesskit")]
            uikit: self.access.uikit,
            ..AccessState::default()
        };
    }

    /// Has assistive technology read something out that isn't on the screen: as soon as there is time, or at once if it is urgent. Of several
    /// urgent texts in one frame, only the last one is.
    pub fn say(&mut self, words: Str, urgent: bool) {
        let state = &mut self.access;
        // Otherwise nobody is there to hear it.
        if state.wanted && urgent {
            state.now = Some(words.clone());
        } else if state.wanted {
            state.later.push(words.to_string());
        }
        if state.said.len() == MOST_SAID {
            state.said.remove(0);
        }
        state.said.push(words);
        moved(self);
    }

    /// What was said with [`say`](Self::say) and while something was carried with keys, the last at the end. Only the last hundred are
    /// kept.
    pub fn announced(&self) -> &[Str] {
        &self.access.said
    }
}
