//! How views depend on each other: what the content of each does, and which elements it needs for that.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{Axis, NodeKind, Overflow, PropId};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::CompId;

use super::cases::{Case, Conditions, Says};
use super::form::{
    Form, asks_cell, follows_wide, has_own_height, has_own_size, has_plain_height,
    has_width_limits, is_as_large_as_it_is, is_plain_column,
};
use super::height::Placed;
use super::layout::{Main, as_child, axis, has_ratio, main_axis, of_content};
use super::look::needs_helper;
use super::rules::{Classes, Place};
use super::shortest::shortest;
use super::slot::Test;
use super::state::{Columns, Inside, Limit, Reader, Size, State, Val};
use super::view::{Block, Change, View, ViewId};
use super::when::{Beside, Marker, Set, When, can_meet, choices, is_cut, sets, take_lost};

type C = Classes;

/// For a node and a view that is directly in it, which of its children that is.
pub(crate) type Places = HashMap<(ViewId, ViewId), usize>;

/// Conditions, and for each the bits that it has in common with those that it matters for.
type Joined = (Vec<When>, Vec<u128>);

/// A view in another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Child {
    pub view: ViewId,
    pub count: Count,
    /// See `Css::put_where`.
    pub ways: Vec<Vec<Choice>>,
}

/// The number of something that goes one of several ways, and of the way.
pub type Choice = (u32, u32);

impl Child {
    /// Whether this one and the other one are never there together.
    pub fn is_apart(&self, other: &Self) -> bool {
        let is_other = |a: &Choice, b: &Choice| a.0 == b.0 && a.1 != b.1;
        let are_other =
            |a: &Vec<Choice>, b: &Vec<Choice>| a.iter().any(|a| b.iter().any(|b| is_other(a, b)));
        !self.ways.is_empty()
            && !other.ways.is_empty()
            && self
                .ways
                .iter()
                .all(|a| other.ways.iter().all(|b| are_other(a, b)))
    }
}

/// How often a view is directly in another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// Exactly once whenever the other one is there.
    One,
    /// Once or not at all.
    Maybe,
    /// Any number of times.
    Many,
}

impl Count {
    /// The same for something that isn't always shown.
    #[must_use]
    pub const fn maybe(self) -> Self {
        match self {
            Self::One | Self::Maybe => Self::Maybe,
            Self::Many => Self::Many,
        }
    }
}

/// A fact about children: how it is read and set, and what a block with it says.
type Fact = (fn(&mut Inside) -> &mut bool, Change);

const FACTS: [Fact; 7] = [
    (|inside| &mut inside.fills_x, Change::FillsX),
    (|inside| &mut inside.fills_y, Change::FillsY),
    (|inside| &mut inside.holds_scroll, Change::HoldsScroll),
    (|inside| &mut inside.cut_short, Change::CutShort),
    (|inside| &mut inside.cut_stretched, Change::CutStretched),
    (|inside| &mut inside.others_x, Change::OthersX),
    (|inside| &mut inside.others_y, Change::OthersY),
];

/// When each of the [`FACTS`] is true of a child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Content([When; FACTS.len()]);

impl Default for Content {
    fn default() -> Self {
        Self(std::array::from_fn(|_| When::never()))
    }
}

impl Content {
    fn get(&self, change: Change) -> &When {
        let at = FACTS.iter().position(|(_, says)| *says == change);
        &self.0[at.unwrap_or(0)]
    }

    /// Leaves out what makes no difference for a view of this kind.
    fn shortened(mut self, kind: NodeKind) -> Self {
        for (fills, others) in [
            (Change::FillsX, Change::OthersX),
            (Change::FillsY, Change::OthersY),
        ] {
            if kind != NodeKind::Box || self.get(fills).is_never() {
                let at = FACTS.iter().position(|(_, says)| *says == others);
                self.0[at.unwrap_or(0)] = When::never();
            }
        }
        self
    }
}

/// Of up to so many conditions of one view, every choice is written down. For more there are [`super::cases`].
const MOST: usize = 12;

pub(super) const SIZE: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::Aspect,
    PropId::Columns,
    PropId::Rows,
    PropId::Axis,
    PropId::Clip,
    PropId::Multiline,
];

/// What [`has_plain_height`] depends on.
const ICON: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::Aspect,
    PropId::MinWidth,
    PropId::MinWidthSize,
    PropId::MaxWidth,
    PropId::MaxWidthSize,
];

/// The conditions of blocks that matter for these properties.
fn whens_of(blocks: &[Block], props: &[PropId]) -> Vec<When> {
    let matters = |block: &&Block| {
        block.change.is_some() || block.values.iter().any(|(prop, _)| props.contains(prop))
    };
    let mut whens: Vec<When> = Vec::new();
    for when in blocks
        .iter()
        .filter(matters)
        .filter_map(|block| block.when.as_ref())
    {
        if !whens.contains(when) {
            whens.push(when.clone());
        }
    }
    whens
}

/// What conditions say about each of these properties, and about what children do. Values that are the `same` count as one.
fn says<T: PartialEq>(
    blocks: &[Block],
    whens: &[When],
    props: &[PropId],
    same: &dyn Fn(PropId, Option<&Val>) -> T,
) -> Vec<Says> {
    let number = |block: &Block| {
        let when = block.when.as_ref()?;
        whens.iter().position(|w| w == when)
    };
    let of_props = props.iter().map(|prop| {
        let mut known = vec![same(*prop, None)];
        let mut says: Says = vec![(None, 0)];
        for block in blocks {
            for (_, val) in block.values.iter().filter(|(p, _)| p == prop) {
                let what = same(*prop, val.as_ref());
                let at = known.iter().position(|other| *other == what);
                if at.is_none() {
                    known.push(what);
                }
                says.push((number(block), at.unwrap_or(known.len() - 1)));
            }
        }
        says
    });
    let of_children = FACTS.iter().map(|(_, change)| {
        let some = blocks.iter().filter(|b| b.change == Some(*change));
        let some = some.map(|block| (number(block), 1));
        [(None, 0)].into_iter().chain(some).collect::<Says>()
    });
    let changes = |says: &Says| says.iter().any(|(condition, _)| condition.is_some());
    of_props.chain(of_children).filter(changes).collect()
}

/// What [`is_as_large_as_it_is`] looks at.
const OWN: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::Aspect,
    PropId::MinWidth,
    PropId::MinWidthSize,
    PropId::MaxWidth,
    PropId::MaxWidthSize,
    PropId::MinHeight,
    PropId::MinHeightSize,
    PropId::MaxHeight,
    PropId::MaxHeightSize,
];

/// What the size of a picture in a cell depends on.
const CELL: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::MinHeight,
    PropId::MinHeightSize,
    PropId::MaxHeight,
    PropId::MaxHeightSize,
    PropId::PadTop,
    PropId::PadBottom,
    PropId::BorderTop,
    PropId::BorderBottom,
];

/// All views with what is known about them. Lists by view are by [`View::node`] where calls make no difference.
pub(crate) struct Web<'a, 'p> {
    pub read: &'a Reader<'p>,
    pub views: &'a IndexVec<ViewId, View>,
    /// By node.
    pub children: &'a HashMap<ViewId, Vec<Child>>,
    /// Where a view is among those in a node.
    places: &'a Places,
    /// Views that are directly in the window.
    pub window: &'a HashSet<ViewId>,
    /// The nodes that can be the root of each component.
    pub roots: &'a BTreeSet<(CompId, ViewId)>,
    /// By node: the roots of components that use their own width, and those that use their own height. What is in them has no say in it.
    pub by_size: [HashSet<ViewId>; 2],
    /// What each view adds to the one it is made of.
    pub blocks: Vec<Vec<Block>>,
    /// By node.
    pub content: HashMap<ViewId, Content>,
    /// By node.
    pub forms: HashMap<ViewId, Form>,
    /// What [`Self::asks_height`] says, once somebody asks.
    pub(super) asking: OnceCell<HashSet<Placed>>,
    /// What [`Self::has_given_width`] said, by node.
    given: RefCell<HashMap<ViewId, bool>>,
    /// What calls add directly to each view.
    pub calls: HashMap<ViewId, Vec<ViewId>>,
    /// Icons whose height is a padding that follows from the width, in some state. By node.
    pub padded: HashSet<ViewId>,
    /// Views with an element of their own around them. Not by node: where a view is depends on the call.
    pub boxed: HashSet<ViewId>,
    /// The only `Column` in a scroll that stands for what holds the children, with the scroll.
    pub merged: HashMap<ViewId, ViewId>,
    /// The nodes in which a view is.
    pub parents: HashMap<ViewId, Vec<ViewId>>,
    /// By node: it, and what calls make of it.
    pub group: HashMap<ViewId, Vec<ViewId>>,
    /// Views with more conditions than anybody can write rules for. What is said about them isn't right.
    pub too_much: RefCell<BTreeSet<ViewId>>,
    /// Views for which some rules are missing, because there are so many ways in which something in them can be there.
    pub lost: RefCell<BTreeSet<ViewId>>,
    /// Views with a condition that no selector can say.
    pub unsaid: RefCell<BTreeSet<ViewId>>,
    /// Nodes that can have another theme than what is around them.
    themed: HashSet<ViewId>,
    /// Nodes that are directly in a `Scroll` somewhere.
    in_scrolls: HashSet<ViewId>,
    /// What [`Self::sets`] said.
    sets: RefCell<HashMap<Joined, Rc<[Set]>>>,
}

/// A component whose width the browser can't be asked for.
pub(crate) struct AsksItself(pub CompId);

impl<'a, 'p> Web<'a, 'p> {
    pub fn new(
        read: &'a Reader<'p>,
        views: &'a IndexVec<ViewId, View>,
        (children, places): (&'a HashMap<ViewId, Vec<Child>>, &'a Places),
        window: &'a HashSet<ViewId>,
        roots: &'a BTreeSet<(CompId, ViewId)>,
        uses_size: &dyn Fn(CompId) -> [bool; 2],
        blocks: Vec<Vec<Block>>,
    ) -> Self {
        let by_size = [0, 1].map(|side| {
            let by_it = roots.iter().filter(|(comp, _)| uses_size(*comp)[side]);
            by_it.map(|(_, node)| *node).collect()
        });
        let mut parents: HashMap<ViewId, Vec<ViewId>> = HashMap::new();
        for node in views.indices() {
            for child in children.get(&node).into_iter().flatten() {
                let list = parents.entry(child.view).or_default();
                // They come in order.
                if list.last() != Some(&node) {
                    list.push(node);
                }
            }
        }
        let is_scroll = |node: &ViewId| views[*node].kind == NodeKind::Scroll;
        let in_scrolls = parents
            .iter()
            .filter(|(_, nodes)| nodes.iter().any(is_scroll));
        let in_scrolls = in_scrolls.map(|(view, _)| views[*view].node).collect();
        let mut group: HashMap<ViewId, Vec<ViewId>> = HashMap::new();
        let mut calls: HashMap<ViewId, Vec<ViewId>> = HashMap::new();
        let mut themed = HashSet::new();
        for (id, view) in views.iter_enumerated() {
            group.entry(view.node).or_default().push(id);
            if view.meaning.has_theme {
                themed.insert(view.node);
            }
            if let Some(base) = view.base {
                calls.entry(base).or_default().push(id);
            }
        }
        Self {
            read,
            views,
            children,
            places,
            window,
            roots,
            by_size,
            blocks,
            content: HashMap::new(),
            forms: HashMap::new(),
            asking: OnceCell::new(),
            given: RefCell::default(),
            calls,
            padded: HashSet::new(),
            boxed: HashSet::new(),
            merged: HashMap::new(),
            parents,
            group,
            too_much: RefCell::default(),
            lost: RefCell::default(),
            unsaid: RefCell::default(),
            themed,
            in_scrolls,
            sets: RefCell::default(),
        }
    }

    /// Says that no right rules can be written for a view.
    pub fn give_up(&self, view: ViewId) {
        self.too_much.borrow_mut().insert(view);
    }

    /// Says that a view has a condition that no selector can say, so that it has no rule.
    pub fn leave_unsaid(&self, view: ViewId) {
        self.unsaid.borrow_mut().insert(self.node(view));
    }

    /// Says that views may have fewer rules than they need, if a condition had too many ways to hold since this was asked last.
    pub fn give_up_if_lost(&self, views: &[ViewId]) {
        if take_lost() {
            self.lost.borrow_mut().extend(views);
        }
    }

    pub fn kind(&self, view: ViewId) -> NodeKind {
        self.views[view].kind
    }

    pub fn node(&self, view: ViewId) -> ViewId {
        self.views[view].node
    }

    pub fn children_of(&self, view: ViewId) -> &'a [Child] {
        self.children
            .get(&self.node(view))
            .map_or(&[], Vec::as_slice)
    }

    /// What is said of a view that is directly in another one.
    fn child(&self, parent: ViewId, view: ViewId) -> Option<&'a Child> {
        let place = self.places.get(&(self.node(parent), view))?;
        self.children_of(parent).get(*place)
    }

    /// A condition of a view without what can't be.
    pub fn possible(&self, view: ViewId, when: &When) -> When {
        when.possible(view.marker(), &|parent, a, b| {
            let find = |id: Marker| self.child(ViewId(parent), ViewId(id));
            find(a).is_some_and(|a| find(b).is_some_and(|b| a.is_apart(b)))
        })
    }

    /// What a node, with all that calls make of it, knows of some of the others in a view.
    pub fn beside(&self, parent: ViewId, node: ViewId, others: &[Marker]) -> Beside {
        if others.is_empty() {
            return Beside::default();
        }
        let (children, group) = (self.children_of(parent), &self.group[&node]);
        let own: Vec<&Child> = if group.len() < children.len() {
            let own = group.iter();
            own.filter_map(|view| self.child(parent, *view)).collect()
        } else {
            let own = children.iter().filter(|c| self.node(c.view) == node);
            own.collect()
        };
        let is_apart = |id: &Marker| {
            let other = self.child(parent, ViewId(*id));
            other.is_some_and(|other| !own.is_empty() && own.iter().all(|own| own.is_apart(other)))
        };
        Beside {
            own: match own.as_slice() {
                [own] if own.count != Count::Many => Some(own.view.marker()),
                _ => None,
            },
            apart: others.iter().copied().filter(is_apart).collect(),
        }
    }

    pub fn form(&self, view: ViewId) -> Form {
        self.forms
            .get(&self.node(view))
            .copied()
            .unwrap_or_default()
    }

    /// The view and those it is made of, the innermost first.
    pub fn chain(&self, view: ViewId) -> Vec<ViewId> {
        let mut chain = vec![view];
        while let Some(base) = self.views[chain[chain.len() - 1]].base {
            chain.push(base);
        }
        chain.reverse();
        chain
    }

    /// Blocks for what the content does.
    pub fn content_blocks(&self, view: ViewId) -> Vec<Block> {
        let Some(content) = self.content.get(&self.node(view)) else {
            return Vec::new();
        };
        let all = content.0.iter().zip(FACTS);
        let some = all.filter(|(when, _)| !when.is_never());
        some.map(|(when, (_, change))| Block::change(when.clone(), change))
            .collect()
    }

    /// What applies to a view, the weakest first.
    pub fn blocks_of(&self, view: ViewId) -> Vec<Block> {
        let mut blocks = self.content_blocks(view);
        for id in self.chain(view) {
            blocks.extend(self.blocks[id.index()].iter().cloned());
        }
        blocks
    }

    /// The state in which these blocks apply.
    pub fn state<'s>(&self, view: ViewId, blocks: impl Iterator<Item = &'s Block>) -> State<'s, 'p>
    where
        'a: 's,
    {
        let mut state = State::new(self.read);
        let mut children = Inside::default();
        for block in blocks {
            for (get, _) in FACTS.iter().filter(|(_, says)| block.change == Some(*says)) {
                *get(&mut children) = true;
            }
            for (prop, val) in &block.values {
                state.set(*prop, val.as_ref());
            }
        }
        state.children_fill_y = children.fills_y;
        state.children_cut_stretched = children.cut_stretched;
        state.inside = of_content(self.kind(view), &state, children);
        let [width, height] = &self.by_size;
        state.by_width = width.contains(&self.node(view));
        state.inside.fills_x |= state.by_width;
        state.by_height = height.contains(&self.node(view));
        state.is_empty = self.kind(view) == NodeKind::Box && self.children_of(view).is_empty();
        state.inside.cut_short |= state.by_height;
        state
    }

    /// The blocks of a view, and the conditions that matter for these properties.
    fn conditions(&self, view: ViewId, props: &[PropId]) -> (Vec<Block>, Vec<When>) {
        let blocks = self.blocks_of(view);
        let whens = whens_of(&blocks, props);
        (blocks, whens)
    }

    /// Every combination of conditions, and what is true with it. `None` for one that can't be.
    fn table<T>(
        &self,
        view: ViewId,
        (blocks, whens): (&[Block], &[When]),
        what: &dyn Fn(&State<'_, 'p>) -> T,
    ) -> Vec<Option<T>> {
        let rows = choices(whens);
        let rows = rows.into_iter().enumerate().map(|(row, can_be)| {
            can_be.then(|| what(&self.state_if(view, blocks, whens, &|i| row >> i & 1 == 1)))
        });
        rows.collect()
    }

    /// The state in which some of these conditions hold.
    fn state_if<'s>(
        &self,
        view: ViewId,
        blocks: &'s [Block],
        whens: &[When],
        on: &dyn Fn(usize) -> bool,
    ) -> State<'s, 'p>
    where
        'a: 's,
    {
        let applies = |block: &&Block| match &block.when {
            None => true,
            Some(when) => whens.iter().position(|w| w == when).is_some_and(on),
        };
        self.state(view, blocks.iter().filter(applies))
    }

    /// The sets of conditions that can hold together, where those matter for each other that have a common bit. `None` is that all do.
    ///
    /// The answers are kept: many views have the same conditions, above all those that calls make of one node.
    pub fn sets(&self, whens: &[When], joint: Option<&[u128]>) -> Rc<[Set]> {
        if whens.len() < 2 {
            return sets(whens, &|_, _| true).into();
        }
        let joint = joint.map_or_else(|| vec![1; whens.len()], <[u128]>::to_vec);
        let key = (whens.to_vec(), joint);
        if let Some(known) = self.sets.borrow().get(&key) {
            return known.clone();
        }
        let is_next = |on: &[usize], i: usize| on.iter().any(|j| key.1[i] & key.1[*j] != 0);
        let found: Rc<[Set]> = sets(whens, &is_next).into();
        self.sets.borrow_mut().insert(key, found.clone());
        found
    }

    /// Whether something can be true of a view.
    pub fn can(
        &self,
        view: ViewId,
        props: &[PropId],
        is_true: &dyn Fn(&State<'_, 'p>) -> bool,
    ) -> bool {
        let (blocks, whens) = self.conditions(view, props);
        let is_true =
            |on: &dyn Fn(usize) -> bool| is_true(&self.state_if(view, &blocks, &whens, on));
        // Most views are always the same.
        let sets = self.sets(&whens, None);
        let mut each = sets.iter();
        if each.any(|Set { on, .. }| is_true(&|i| on.contains(&i))) {
            return true;
        }
        if !is_cut(&sets) {
            return false;
        }
        let same = |_: PropId, val: Option<&Val>| val.cloned();
        let says = says(&blocks, &whens, props, &same);
        let cases = Conditions::new(&whens).and_then(|all| all.cases(&says));
        if let Some(cases) = cases {
            return cases.iter().any(|case| is_true(&|i| case.is_on(i)));
        }
        self.give_up(view);
        false
    }

    /// The same for a view and all that calls make of it.
    fn group_can(
        &self,
        node: ViewId,
        props: &[PropId],
        is_true: &dyn Fn(&State<'_, 'p>) -> bool,
    ) -> bool {
        self.group[&node]
            .iter()
            .any(|view| self.can(*view, props, is_true))
    }

    fn main(&self, node: ViewId) -> Main {
        let blocks = self.blocks_of(node);
        let state = self.state(node, blocks.iter().filter(|block| block.is_always()));
        main_axis(self.kind(node), &state)
    }

    /// Finds out what the content of every view does.
    pub fn find_content(&mut self) -> Result<(), AsksItself> {
        let nodes: Vec<ViewId> = self
            .views
            .indices()
            .filter(|id| self.children.contains_key(id))
            .collect();
        let main: HashMap<ViewId, Main> =
            nodes.iter().map(|node| (*node, self.main(*node))).collect();
        let mut known: HashMap<(ViewId, Main), Content> = HashMap::new();
        let mut changed: HashSet<ViewId> = nodes.iter().copied().collect();
        // Those inside usually come later.
        for _ in 0..nodes.len().min(24) + 2 {
            for &node in nodes.iter().rev() {
                if !changed.remove(&node) {
                    continue;
                }
                let kind = self.kind(node);
                if matches!(kind, NodeKind::Custom | NodeKind::Text | NodeKind::Platform) {
                    continue;
                }
                let mut content = Content::default();
                for child in &self.children[&node] {
                    let main = main[&node];
                    let does = known
                        .entry((child.view, main))
                        .or_insert_with(|| self.does(child.view, main));
                    let asks_itself = |comp| self.roots.contains(&(CompId(comp), node));
                    let marker = child.view.marker();
                    let has_theme = self.has_theme(self.node(child.view));
                    for (when, all) in does.0.iter().zip(&mut content.0) {
                        let Some(seen) =
                            when.seen_around(marker, child.count, has_theme, &asks_itself)
                        else {
                            let comp = when.facts().find_map(|fact| match fact {
                                super::when::Fact::Container(comp, _) => Some(CompId(*comp)),
                                _ => None,
                            });
                            return Err(AsksItself(comp.unwrap_or(CompId(0))));
                        };
                        *all = std::mem::replace(all, When::never()).or(seen);
                    }
                }
                let mut content = content.shortened(kind);
                for when in &mut content.0 {
                    *when = self.possible(node, when);
                }
                self.give_up_if_lost(&[node]);
                if self.content.get(&node) != Some(&content) {
                    self.content.insert(node, content);
                    for view in &self.group[&node] {
                        for main in [Main::X, Main::Y, Main::Both] {
                            known.remove(&(*view, main));
                        }
                        let around = self.parents.get(view).into_iter().flatten();
                        changed.extend(around.map(|parent| self.node(*parent)));
                    }
                }
            }
            if changed.is_empty() {
                break;
            }
        }
        Ok(())
    }

    /// What a view does for a container with this main axis.
    fn does(&self, view: ViewId, main: Main) -> Content {
        let kind = self.kind(view);
        // Where a view is aligned matters only if it can be cut short.
        let props = [SIZE, &[PropId::Align, PropId::AlignSelf]].concat();
        let cuts = |state: &State<'_, 'p>| {
            let does = as_child(kind, state, Main::Y);
            does.cut_short || state.children_cut_stretched
        };
        let props = if self.can(view, SIZE, &cuts) {
            &props
        } else {
            SIZE
        };
        let does = |state: &State<'_, 'p>| as_child(kind, state, main);
        // Whoever asks whether something is cut when it is stretched also asks whether it is cut in any case. To leave it open there makes
        // the condition much shorter: without that, it says of everything inside that it doesn't fill the height.
        let is_open = |does: &Inside, says| says == Change::CutStretched && does.cut_short;
        let (mut blocks, mut whens) = self.conditions(view, props);
        if whens.len() > MOST {
            blocks = self.joined(blocks, props);
            whens = whens_of(&blocks, props);
        }
        let content = if whens.len() <= MOST {
            let rows = self.table(view, (&blocks, &whens), &does);
            Content(FACTS.map(|(get, says)| {
                let rows = rows.iter().map(|row| {
                    row.filter(|does| !is_open(does, says))
                        .map(|mut does| *get(&mut does))
                });
                shortest(&whens, &rows.collect::<Vec<_>>())
            }))
        } else {
            let same = |prop: PropId, val: Option<&Val>| self.kind_of(prop, val);
            let says = says(&blocks, &whens, props, &same);
            let all = Conditions::new(&whens);
            let cases = all.as_ref().and_then(|all| all.cases(&says));
            let (Some(all), Some(cases)) = (all, cases) else {
                self.give_up(view);
                return Content::default();
            };
            let state = |case: Case| self.state_if(view, &blocks, &whens, &|i| case.is_on(i));
            let rows: Vec<(Case, Inside)> = cases
                .into_iter()
                .map(|case| (case, does(&state(case))))
                .collect();
            Content(FACTS.map(|(get, says)| {
                let rows = rows.iter().map(|(case, does)| {
                    let mut does = *does;
                    (*case, (!is_open(&does, says)).then(|| *get(&mut does)))
                });
                all.short(&rows.collect::<Vec<_>>())
            }))
        };
        self.give_up_if_lost(&[view]);
        content
    }

    /// What a value of one of the properties in [`SIZE`] says to [`as_child`]. How long a length is makes no difference there.
    fn kind_of(&self, prop: PropId, val: Option<&Val>) -> (Option<Test>, bool) {
        let mut state = State::new(self.read);
        state.set(prop, val);
        (state.test(prop), state.columns_fill())
    }

    /// The same blocks with fewer conditions, for somebody who asks [`as_child`]: those that say the same there become one.
    fn joined(&self, blocks: Vec<Block>, props: &[PropId]) -> Vec<Block> {
        let says = |block: &Block| {
            let mut says: Vec<(PropId, (Option<Test>, bool))> = Vec::new();
            for (prop, val) in block.values.iter().filter(|(prop, _)| props.contains(prop)) {
                says.retain(|(other, _)| other != prop);
                says.push((*prop, self.kind_of(*prop, val.as_ref())));
            }
            says.sort_unstable_by_key(|(prop, _)| *prop as usize);
            says
        };
        let mut out: Vec<(Block, Vec<_>)> = Vec::new();
        for block in blocks {
            let own = says(&block);
            let is_same = |(other, says): &(Block, Vec<_>)| {
                !other.is_always() && (other.change, says) == (block.change, &own)
            };
            // It can go to an earlier one if nothing between them says something else at the same time.
            let is_against = |(other, says): &(Block, Vec<(PropId, _)>)| {
                let about = |(prop, what)| own.iter().any(|(p, own)| p == prop && own != what);
                says.iter().map(|(prop, what)| (prop, what)).any(about)
                    && can_meet([&other.when(), &block.when()])
            };
            let earlier = out
                .iter()
                .rposition(|other| is_same(other) || is_against(other));
            match (earlier.map(|at| &mut out[at]), &block.when) {
                (Some(other), Some(when)) if is_same(other) && other.0.when().can_take(when) => {
                    other.0.when = Some(other.0.when().or(when.clone()));
                }
                _ => out.push((block, own)),
            }
        }
        out.into_iter().map(|(block, _)| block).collect()
    }

    /// Finds out which elements every view needs. That never changes while the program runs.
    pub fn find_forms(&mut self) {
        let nodes: Vec<ViewId> = self
            .views
            .indices()
            .filter(|id| self.node(*id) == *id)
            .collect();
        for node in nodes {
            let form = match self.kind(node) {
                NodeKind::TextInput => Form::Field,
                NodeKind::Canvas => {
                    let has_aspect = |state: &State<'_, 'p>| state.is_positive(PropId::Aspect);
                    let is_over = self.group_can(node, SIZE, &has_aspect)
                        || self.has_helper(node)
                        || self.around(node).contains(&Some(NodeKind::Grid))
                            && self.asks_cell(node);
                    if is_over { Form::Over } else { Form::One }
                }
                // What has the frames is put into an element that stays, or painted if only the picture knows how large it is.
                NodeKind::Image if self.views[node].meaning.is_live => {
                    let is_over = !self.group_can(node, OWN, &is_as_large_as_it_is);
                    if is_over { Form::Over } else { Form::One }
                }
                NodeKind::Image => {
                    let in_grid = |kind: &Option<NodeKind>| *kind == Some(NodeKind::Grid);
                    let is_over = self.around(node).iter().all(in_grid)
                        && self.asks_cell(node)
                        && !self.group_can(node, CELL, &has_own_size);
                    if is_over { Form::Over } else { Form::One }
                }
                NodeKind::Icon => {
                    if self.group_can(node, ICON, &|state| !has_plain_height(state)) {
                        if self.is_padded(node) {
                            self.padded.insert(node);
                        }
                        Form::Over
                    } else {
                        Form::One
                    }
                }
                NodeKind::Text => self.form_of_text(node),
                NodeKind::Grid if self.has_own_columns(node) => Form::Limited,
                NodeKind::Row | NodeKind::Column | NodeKind::Flow | NodeKind::Grid
                    if self.needs_cut(node) =>
                {
                    Form::Limited
                }
                NodeKind::Scroll => self.form_of_scroll(node),
                _ => Form::One,
            };
            if form.is_around() {
                self.merged.insert(self.children[&node][0].view, node);
            }
            self.forms.insert(node, form);
        }
        self.find_boxes();
    }

    /// Whether the height of a picture or canvas comes from a cell, but isn't just that of the cell.
    fn asks_cell(&self, node: ViewId) -> bool {
        let has_rows = self.in_grid(node, PropId::Rows, &|state| state.rows().is_some());
        self.group_can(node, CELL, &|state| asks_cell(state, has_rows))
    }

    /// Whether something can be true for a grid around a view, which depends on one of its properties.
    fn in_grid(
        &self,
        node: ViewId,
        prop: PropId,
        is_true: &dyn Fn(&State<'_, 'p>) -> bool,
    ) -> bool {
        let around = self.group[&node].iter().filter_map(|v| self.parents.get(v));
        around.flatten().any(|parent| {
            self.kind(*parent) == NodeKind::Grid
                && self.group_can(self.node(*parent), &[prop], is_true)
        })
    }

    /// Finds the views in scrolls for both axes whose height follows from their width. Safari finds the height before it makes such a view as wide as its
    /// content, unless it is in an element of its own.
    fn find_boxes(&mut self) {
        let props = [
            SIZE,
            &[
                PropId::AlignSelf,
                PropId::MinWidth,
                PropId::MinWidthSize,
                PropId::Sticky,
            ],
        ]
        .concat();
        let is_wide = |node: &ViewId| {
            let blocks = self.blocks_of(*node);
            let usual = self.state(*node, blocks.iter().filter(|block| block.is_always()));
            self.form(*node) == Form::ScrollSelf && axis(&usual) == Axis::Both
        };
        let boxed = self.parents.iter().filter(|(view, parents)| {
            let kind = self.kind(**view);
            parents.iter().all(is_wide)
                && !self.window.contains(view)
                && !self.can(**view, &props, &|state| !follows_wide(kind, state))
        });
        self.boxed = boxed.map(|(view, _)| *view).collect();
    }

    /// How many elements are between that of a view around this one that holds the children, and that of this view.
    pub fn steps_to(&self, around: ViewId, view: ViewId) -> usize {
        self.form(around).content() + usize::from(self.boxed.contains(&view))
    }

    /// Whether the height of an icon follows from its width in some state, where that isn't just a length.
    fn is_padded(&self, node: ViewId) -> bool {
        let around = self.group[&node].iter().filter_map(|v| self.parents.get(v));
        let in_row = around.flatten().any(|v| self.main(*v) == Main::X);
        self.group_can(node, ICON, &|state| {
            let by_width = in_row || !state.is_positive(PropId::Fill);
            state.size(PropId::Height).is_own() && by_width && !has_plain_height(state)
        })
    }

    /// Whether a node needs an element of its own for a gradient that goes outward.
    pub fn has_helper(&self, node: ViewId) -> bool {
        let props = [PropId::Background, PropId::Width, PropId::Height];
        let kind = self.kind(node);
        self.group_can(node, &props, &|state| needs_helper(kind, state))
    }

    /// Whether a node can have another theme than what is around it.
    pub fn has_theme(&self, node: ViewId) -> bool {
        self.themed.contains(&node)
    }

    /// The kinds of what a node is in. `None` is the window.
    fn around(&self, node: ViewId) -> Vec<Option<NodeKind>> {
        let mut kinds = Vec::new();
        for view in &self.group[&node] {
            let parents = self.parents.get(view).into_iter().flatten();
            kinds.extend(parents.map(|parent| Some(self.kind(*parent))));
            if self.window.contains(view) {
                kinds.push(None);
            }
        }
        kinds
    }

    /// Whether a view with this place is directly in a `Scroll`, and not in a column that stands for what holds the children of one.
    pub fn is_in_scroll(&self, view: ViewId, place: Place) -> bool {
        let is_content = place.parent.has(C::X) || place.parent.has(C::Y);
        is_content && self.in_scrolls.contains(&self.node(view))
    }

    /// Whether a view can have `clip`.
    fn can_clip(&self, node: ViewId) -> bool {
        self.group_can(node, &[PropId::Clip], &|state| state.flag(PropId::Clip))
    }

    /// Whether the columns of a grid need an element in that of the view. A browser would look at limits of the width too early to find as many as
    /// fit. And a number of columns that the program knows would hide that of the grid around it, from which some are covered.
    fn has_own_columns(&self, node: ViewId) -> bool {
        let number = |state: &State<'_, 'p>| state.columns().map(|(_, number)| number);
        let is_unknown = |state: &State<'_, 'p>| number(state) == Some(Columns::Unknown);
        let limits = [
            PropId::Columns,
            PropId::Aspect,
            PropId::MinWidth,
            PropId::MinWidthSize,
            PropId::MaxWidth,
            PropId::MaxWidthSize,
            PropId::MinHeight,
            PropId::MinHeightSize,
            PropId::MaxHeight,
            PropId::MaxHeightSize,
        ];
        self.group_can(node, &limits, &|state| {
            number(state) == Some(Columns::Fit) && has_width_limits(state)
        }) || self.group_can(node, &[PropId::Columns, PropId::ColumnSpan], &|state| {
            is_unknown(state) && state.is_wide()
        }) && self.in_grid(node, PropId::Columns, &is_unknown)
    }

    /// Whether a container cuts what is in it, and something around it would see how narrow that can be. An element around the container hides that, but it
    /// also hides the height of the view from what is in it.
    fn needs_cut(&self, node: ViewId) -> bool {
        let children = self.children_of(node);
        if children.is_empty() || !self.can_clip(node) {
            return false;
        }
        let asks_height = match self.kind(node) {
            NodeKind::Column => self.asks_inside(children, Main::Y),
            NodeKind::Row | NodeKind::Flow => self.asks_inside(children, Main::X),
            _ => false,
        };
        let is_hidden = || {
            let parents = self.group[&node].iter().filter_map(|v| self.parents.get(v));
            let mut parents = parents.flatten().peekable();
            let in_window = self.group[&node].iter().any(|v| self.window.contains(v));
            let in_rows = parents.peek().is_some()
                && !in_window
                && parents.all(|v| {
                    matches!(self.kind(*v), NodeKind::Row | NodeKind::Flow)
                        && self.has_given_width(*v)
                });
            in_rows || self.has_given_width(node)
        };
        // Such a view asks for the least width of its content itself.
        let sizes = [PropId::MinWidthSize, PropId::MaxWidthSize];
        let hugs = |state: &State<'_, 'p>| {
            [PropId::MinWidth, PropId::MaxWidth]
                .iter()
                .any(|prop| state.limit(*prop) == Some(Limit::Hug))
        };
        !asks_height && (self.group_can(node, &sizes, &hugs) || !is_hidden())
    }

    /// Whether a view in a row or column has a height that follows from that of the row or column.
    fn asks_inside(&self, children: &[Child], main: Main) -> bool {
        let mut each = children.iter();
        main == Main::Y && self.shares_height(children)
            || each.any(|child| self.asks_height(child.view, main))
    }

    fn form_of_text(&self, node: ViewId) -> Form {
        let cuts = |state: &State<'_, 'p>| {
            let overflow = state.case(PropId::Overflow);
            overflow.is_some_and(|case| case != Overflow::Wrap as u8)
                || state.flag(PropId::Clip)
                || state.case(PropId::TextDirection).is_some()
        };
        let props = [PropId::Overflow, PropId::Clip, PropId::TextDirection];
        if self.group_can(node, &props, &cuts) {
            return Form::Cut;
        }
        let has_most = |state: &State<'_, 'p>| state.is_positive(PropId::MaxLines);
        if !self.group_can(node, &[PropId::MaxLines], &has_most) {
            return Form::One;
        }
        let height = [
            PropId::Height,
            PropId::Fill,
            PropId::Aspect,
            PropId::MinHeight,
            PropId::MinHeightSize,
            PropId::MaxHeight,
            PropId::MaxHeightSize,
        ];
        let in_columns = self
            .around(node)
            .iter()
            .all(|kind| matches!(kind, None | Some(NodeKind::Column | NodeKind::Layer)));
        if in_columns && !self.group_can(node, &height, &has_own_height) {
            Form::One
        } else {
            Form::Cut
        }
    }

    fn form_of_scroll(&self, node: ViewId) -> Form {
        let children = self.children_of(node);
        let blocks = self.blocks_of(node);
        let usual = self.state(node, blocks.iter().filter(|block| block.is_always()));
        let axis = axis(&usual);
        let by_height = || children.iter().any(|child| self.asks_scroll(child.view));
        let main = main_axis(NodeKind::Scroll, &usual);
        let by_width = || {
            children
                .iter()
                .any(|child| self.asks_width(child.view, main))
        };
        let scrolls_itself = match axis {
            Axis::Vertical => by_height(),
            Axis::Horizontal => by_width(),
            Axis::Both => {
                let is_placed = |state: &State<'_, 'p>| {
                    state.has(PropId::AlignSelf) || state.limit(PropId::MinWidth).is_some()
                };
                let props = [PropId::AlignSelf, PropId::MinWidth, PropId::MinWidthSize];
                children.len() > 1
                    || children.iter().any(|child| {
                        child.count != Count::One || self.can(child.view, &props, &is_placed)
                    })
                    || by_height()
                    || by_width()
            }
        };
        if scrolls_itself {
            return Form::ScrollSelf;
        }
        let sticks = |state: &State<'_, 'p>| state.case(PropId::Sticky).unwrap_or(0) != 0;
        let has_least = |state: &State<'_, 'p>| {
            state.limit(PropId::MinHeight).is_some() && state.children_fill_y
        };
        let has_most = |state: &State<'_, 'p>| state.limit(PropId::MaxWidth).is_some();
        let is_short = axis == Axis::Vertical
            && !self.can_clip(node)
            && !children.is_empty()
            && !self.group_can(node, &[PropId::Sticky], &sticks)
            && !self.group_can(
                node,
                &[PropId::MinHeight, PropId::MinHeightSize],
                &has_least,
            )
            && self.around(node).iter().all(|kind| match kind {
                None | Some(NodeKind::Column | NodeKind::Layer) => true,
                Some(NodeKind::Row | NodeKind::Flow) => {
                    !self.group_can(node, &[PropId::MaxWidth, PropId::MaxWidthSize], &has_most)
                }
                _ => false,
            });
        let pads = [
            PropId::PadTop,
            PropId::PadEnd,
            PropId::PadBottom,
            PropId::PadStart,
        ];
        let is_padded =
            |state: &State<'_, 'p>| pads.iter().any(|pad| !state.length(*pad).is_zero());
        let is_around = axis == Axis::Vertical
            && !self.group_can(node, &pads, &is_padded)
            && matches!(children, [child] if child.count == Count::One && self.can_be_content(child.view));
        match (is_short, is_around) {
            (true, true) => Form::Around2,
            (true, false) => Form::Scroll2,
            (false, true) => Form::Around3,
            (false, false) => Form::Scroll3,
        }
    }

    /// Whether a view, which is the only one in a scroll, can stand for what holds the children.
    fn can_be_content(&self, view: ViewId) -> bool {
        let props = [
            PropId::Width,
            PropId::Height,
            PropId::MinWidth,
            PropId::MinWidthSize,
            PropId::MaxWidth,
            PropId::MaxWidthSize,
            PropId::MinHeight,
            PropId::MinHeightSize,
            PropId::MaxHeight,
            PropId::MaxHeightSize,
            PropId::Fill,
            PropId::Aspect,
            PropId::AlignSelf,
            PropId::Sticky,
            PropId::Clip,
        ];
        let kind = self.kind(view);
        self.group[&self.node(view)].len() == 1
            && self
                .parents
                .get(&view)
                .is_some_and(|parents| parents.len() == 1)
            && !self.window.contains(&view)
            && !self.can(view, &props, &|state| !is_plain_column(kind, state))
            && !self
                .children_of(view)
                .iter()
                .any(|child| self.asks_scroll(child.view))
    }

    /// Whether several views in a column fill its height, or one that doesn't fill all of it.
    pub(super) fn shares_height(&self, children: &[Child]) -> bool {
        let mut count = 0;
        for child in children {
            let kind = self.kind(child.view);
            let fills = |state: &State<'_, 'p>| as_child(kind, state, Main::Y).fills_y;
            if !self.can(child.view, SIZE, &fills) {
                continue;
            }
            count += if child.count == Count::One { 1 } else { 2 };
            let takes_less = |state: &State<'_, 'p>| {
                let weight = match state.size(PropId::Height) {
                    _ if state.is_positive(PropId::Fill) => state.number(PropId::Fill),
                    Size::Fill(weight) => Some(weight),
                    _ => return false,
                };
                fills(state) && weight.and_then(|w| w.known()).is_none_or(|w| w < 1.0)
            };
            if count > 1 || self.can(child.view, SIZE, &takes_less) {
                return true;
            }
        }
        false
    }

    /// The same for the width of a view directly in a scroll that scrolls sideways.
    fn asks_width(&self, view: ViewId, main: Main) -> bool {
        let kind = self.kind(view);
        let limits = [
            PropId::MinWidth,
            PropId::MinWidthSize,
            PropId::MaxWidth,
            PropId::MaxWidthSize,
        ];
        self.can(view, &[SIZE, &limits].concat(), &|state| {
            let filled = state.is_positive(PropId::Fill) && main == Main::X;
            let is_part = matches!(state.size(PropId::Width), Size::Part(..));
            let least = state.limit(PropId::MinWidth);
            // A limit of `.hug` goes by how much room there is too.
            let has_part = [&least, &state.limit(PropId::MaxWidth)]
                .into_iter()
                .any(|limit| matches!(limit, Some(Limit::Part(..) | Limit::Hug)));
            has_part || is_part && !filled || least.is_some() && as_child(kind, state, main).fills_x
        })
    }

    /// Whether a view is in a component's element for which browsers can be asked for the width: nothing around it asks how wide it wants to be.
    pub fn has_given_width(&self, view: ViewId) -> bool {
        let node = self.node(view);
        if let Some(known) = self.given.borrow().get(&node) {
            return *known;
        }
        // If it is in itself, there is no first one, and nothing between has a given width either.
        self.given.borrow_mut().insert(node, false);
        let is_given = self.finds_given_width(node);
        self.given.borrow_mut().insert(node, is_given);
        is_given
    }

    /// The same for everything that a view is directly in.
    pub fn is_in_given_width(&self, view: ViewId) -> bool {
        self.parents
            .get(&view)
            .is_some_and(|parents| parents.iter().all(|parent| self.has_given_width(*parent)))
    }

    fn finds_given_width(&self, node: ViewId) -> bool {
        let kind = self.kind(node);
        // In a row `fill` wins over `width`.
        let in_rows = self.group[&node].iter().any(|view| {
            let mut parents = self.parents.get(view).into_iter().flatten();
            parents.any(|parent| self.main(*parent) == Main::X)
        });
        let is_px = |state: &State<'_, 'p>| {
            matches!(state.size(PropId::Width), Size::Px(_))
                && !(in_rows && state.is_positive(PropId::Fill))
        };
        let is_free = |state: &State<'_, 'p>| {
            state.size(PropId::Width) == Size::Hug
                || state.has(PropId::AlignSelf)
                || has_ratio(kind, state)
        };
        let props = [SIZE, &[PropId::AlignSelf]].concat();
        if !self.group_can(node, &props, &|state| !is_px(state)) {
            true
        } else if kind == NodeKind::Layer || self.group_can(node, &props, &is_free) {
            false
        } else {
            let in_window = self.group[&node]
                .iter()
                .any(|view| self.window.contains(view));
            let parents: HashSet<ViewId> = self.group[&node]
                .iter()
                .flat_map(|view| self.parents.get(view).into_iter().flatten().copied())
                .collect();
            let aligns = |state: &State<'_, 'p>| {
                let align = state.case(PropId::Align);
                align.is_some_and(|align| align != mosaic_abi::Align::Stretch as u8)
            };
            (in_window || !parents.is_empty())
                && parents.into_iter().all(|parent| {
                    let stretches = match self.kind(parent) {
                        NodeKind::Column | NodeKind::Box => {
                            !self.group_can(parent, &[PropId::Align], &aligns)
                        }
                        NodeKind::Scroll => {
                            self.main(parent) == Main::Y && {
                                let sideways = |s: &State<'_, 'p>| axis(s) != Axis::Vertical;
                                !self.group_can(parent, &[PropId::Axis], &sideways)
                            }
                        }
                        _ => false,
                    };
                    stretches && self.has_given_width(parent)
                })
        }
    }

    /// The nodes that have one of these views in them, at any depth.
    pub fn nodes_around(&self, views: impl Iterator<Item = ViewId>) -> HashSet<ViewId> {
        let mut found = HashSet::new();
        let mut next: Vec<ViewId> = views.collect();
        while let Some(view) = next.pop() {
            for &node in self.parents.get(&view).into_iter().flatten() {
                if found.insert(node) {
                    next.extend(&self.group[&node]);
                }
            }
        }
        found
    }
}
