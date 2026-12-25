//! How views depend on each other: what the content of each does, and which elements it needs for that.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{Axis, NodeKind, Overflow, PropId};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::CompId;

use super::form::{
    Form, asks_cell, follows_wide, has_own_height, has_own_size, has_plain_height,
    has_width_limits, is_plain_column,
};
use super::layout::{Main, as_child, axis, has_ratio, main_axis, of_content};
use super::look::needs_helper;
use super::state::{Columns, Inside, Reader, Size, State};
use super::view::{Block, Change, View, ViewId};
use super::when::{When, together};

/// A view in another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Child {
    pub view: ViewId,
    /// It is there exactly once whenever the other one is.
    pub always: bool,
}

/// When children fill something or hold a scroll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Content {
    pub fills_x: When,
    pub fills_y: When,
    pub holds_scroll: When,
}

impl Default for Content {
    fn default() -> Self {
        Self {
            fills_x: When::never(),
            fills_y: When::never(),
            holds_scroll: When::never(),
        }
    }
}

/// More conditions of one view than this aren't combined.
const MOST: usize = 12;

const SIZE: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::Aspect,
    PropId::Columns,
    PropId::Axis,
];

/// What the size of a picture in a cell depends on.
const CELL: &[PropId] = &[
    PropId::Width,
    PropId::Height,
    PropId::Fill,
    PropId::MaxHeight,
];

/// All views with what is known about them. Lists by view are by [`View::node`] where calls make no difference.
pub(crate) struct Web<'a, 'p> {
    pub read: &'a Reader<'p>,
    pub views: &'a IndexVec<ViewId, View>,
    /// By node.
    pub children: &'a HashMap<ViewId, Vec<Child>>,
    /// Views that are directly in the window.
    pub window: &'a [ViewId],
    /// The views that are the roots of components.
    pub roots: &'a [(CompId, ViewId)],
    /// What each view adds to the one it is made of.
    pub blocks: Vec<Vec<Block>>,
    /// By node.
    pub content: HashMap<ViewId, Content>,
    /// By node.
    pub forms: HashMap<ViewId, Form>,
    /// Icons whose height is a padding that follows from the width, in some state. By node.
    pub padded: HashSet<ViewId>,
    /// The only `Column` in a scroll that stands for what holds the children, with the scroll.
    pub merged: HashMap<ViewId, ViewId>,
    /// The nodes in which a view is.
    pub parents: HashMap<ViewId, Vec<ViewId>>,
    /// By node: it, and what calls make of it.
    pub group: HashMap<ViewId, Vec<ViewId>>,
}

/// A component whose width the browser can't be asked for.
pub(crate) struct AsksItself(pub CompId);

impl<'a, 'p> Web<'a, 'p> {
    pub fn new(
        read: &'a Reader<'p>,
        views: &'a IndexVec<ViewId, View>,
        children: &'a HashMap<ViewId, Vec<Child>>,
        window: &'a [ViewId],
        roots: &'a [(CompId, ViewId)],
        blocks: Vec<Vec<Block>>,
    ) -> Self {
        let mut parents: HashMap<ViewId, Vec<ViewId>> = HashMap::new();
        for node in views.indices() {
            for child in children.get(&node).into_iter().flatten() {
                let list = parents.entry(child.view).or_default();
                if !list.contains(&node) {
                    list.push(node);
                }
            }
        }
        let mut group: HashMap<ViewId, Vec<ViewId>> = HashMap::new();
        for (id, view) in views.iter_enumerated() {
            group.entry(view.node).or_default().push(id);
        }
        Self {
            read,
            views,
            children,
            window,
            roots,
            blocks,
            content: HashMap::new(),
            forms: HashMap::new(),
            padded: HashSet::new(),
            merged: HashMap::new(),
            parents,
            group,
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
        let all = [
            (&content.fills_x, Change::FillsX),
            (&content.fills_y, Change::FillsY),
            (&content.holds_scroll, Change::HoldsScroll),
        ];
        let some = all.into_iter().filter(|(when, _)| !when.is_never());
        some.map(|(when, change)| Block::change(when.clone(), change))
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
            match block.change {
                Some(Change::FillsX) => children.fills_x = true,
                Some(Change::FillsY) => children.fills_y = true,
                Some(Change::HoldsScroll) => children.holds_scroll = true,
                _ => {}
            }
            for (prop, val) in &block.values {
                state.set(*prop, val.as_ref());
            }
        }
        state.children_fill_y = children.fills_y;
        state.inside = of_content(self.kind(view), &state, children);
        state
    }

    /// The blocks of a view, and the conditions that matter for these properties.
    fn conditions(&self, view: ViewId, props: &[PropId]) -> (Vec<Block>, Vec<When>) {
        let blocks = self.blocks_of(view);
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
        (blocks, whens)
    }

    /// Every combination of conditions that matter for these properties, and what is true with it. `None` for one that can't be.
    fn table<T>(
        &self,
        view: ViewId,
        props: &[PropId],
        what: &dyn Fn(&State<'_, 'p>) -> T,
    ) -> (Vec<When>, Vec<Option<T>>) {
        let (blocks, mut whens) = self.conditions(view, props);
        whens.truncate(MOST);
        // Each row has one condition more than an earlier one.
        let mut together = vec![When::always()];
        for when in &whens {
            let more: Vec<When> = together
                .iter()
                .map(|other| other.clone().and(when))
                .collect();
            together.extend(more);
        }
        let rows = together.iter().enumerate().map(|(row, together)| {
            let on = |i: usize| row >> i & 1 == 1;
            if together.is_never() {
                return None;
            }
            let applies = |block: &&Block| match &block.when {
                None => true,
                Some(when) => whens.iter().position(|w| w == when).is_some_and(on),
            };
            Some(what(&self.state(view, blocks.iter().filter(applies))))
        });
        let rows = rows.collect();
        (whens, rows)
    }

    /// Whether something can be true of a view.
    pub fn can(
        &self,
        view: ViewId,
        props: &[PropId],
        is_true: &dyn Fn(&State<'_, 'p>) -> bool,
    ) -> bool {
        let (blocks, whens) = self.conditions(view, props);
        // Most views are always the same.
        let sets = together(&whens, &|_, _| true);
        sets.iter().any(|(on, _)| {
            let applies = |block: &&Block| match &block.when {
                None => true,
                Some(when) => whens
                    .iter()
                    .position(|w| w == when)
                    .is_some_and(|i| on.contains(&i)),
            };
            is_true(&self.state(view, blocks.iter().filter(applies)))
        })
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
                    let asks_itself = |comp| {
                        let is_root =
                            |(c, view): &(CompId, ViewId)| c.0 == comp && self.node(*view) == node;
                        self.roots.iter().any(is_root)
                    };
                    let marker = child.view.marker();
                    let has_theme = self.has_theme(self.node(child.view));
                    let pairs = [
                        (&does.fills_x, &mut content.fills_x),
                        (&does.fills_y, &mut content.fills_y),
                        (&does.holds_scroll, &mut content.holds_scroll),
                    ];
                    for (when, all) in pairs {
                        let Some(seen) =
                            when.seen_around(marker, child.always, has_theme, &asks_itself)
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
        let (whens, rows) = self.table(view, SIZE, &|state| as_child(kind, state, main));
        let decide = |get: fn(Inside) -> bool| {
            let rows: Vec<Option<bool>> = rows.iter().map(|row| row.map(get)).collect();
            shortest(&whens, &rows)
        };
        Content {
            fills_x: decide(|does| does.fills_x),
            fills_y: decide(|does| does.fills_y),
            holds_scroll: decide(|does| does.holds_scroll),
        }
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
                            && self.group_can(node, CELL, &asks_cell);
                    if is_over { Form::Over } else { Form::One }
                }
                NodeKind::Image => {
                    let in_grid = |kind: &Option<NodeKind>| *kind == Some(NodeKind::Grid);
                    let is_over = self.around(node).iter().all(in_grid)
                        && self.group_can(node, CELL, &asks_cell)
                        && !self.group_can(node, CELL, &has_own_size);
                    if is_over { Form::Over } else { Form::One }
                }
                NodeKind::Icon => {
                    if self.group_can(node, SIZE, &|state| !has_plain_height(state)) {
                        if self.is_padded(node) {
                            self.padded.insert(node);
                        }
                        Form::Over
                    } else {
                        Form::One
                    }
                }
                NodeKind::Text => self.form_of_text(node),
                NodeKind::Grid => {
                    let props = [
                        PropId::Columns,
                        PropId::Aspect,
                        PropId::MinWidth,
                        PropId::MaxWidth,
                        PropId::MinHeight,
                        PropId::MaxHeight,
                    ];
                    let is_limited = |state: &State<'_, 'p>| {
                        let columns = state.columns().map(|(_, columns)| columns);
                        columns == Some(Columns::Fit) && has_width_limits(state)
                    };
                    if self.group_can(node, &props, &is_limited) {
                        Form::Limited
                    } else {
                        Form::One
                    }
                }
                NodeKind::Scroll => self.form_of_scroll(node),
                _ => Form::One,
            };
            if form.is_around() {
                self.merged.insert(self.children[&node][0].view, node);
            }
            self.forms.insert(node, form);
        }
    }

    /// Whether the height of an icon follows from its width in some state, where that isn't just a length.
    fn is_padded(&self, node: ViewId) -> bool {
        let around = self.group[&node].iter().filter_map(|v| self.parents.get(v));
        let in_row = around.flatten().any(|v| self.main(*v) == Main::X);
        self.group_can(node, SIZE, &|state| {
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
        self.group[&node]
            .iter()
            .any(|view| self.views[*view].meaning.has_theme)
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

    fn form_of_text(&self, node: ViewId) -> Form {
        let cuts = |state: &State<'_, 'p>| {
            state
                .case(PropId::Overflow)
                .is_some_and(|case| case != Overflow::Wrap as u8)
        };
        if self.group_can(node, &[PropId::Overflow], &cuts) {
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
            PropId::MaxHeight,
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
        let by_height = || {
            let mut path = HashSet::new();
            let mut asks = |child: &Child| self.asks_height(child.view, Main::Y, true, &mut path);
            children.iter().any(&mut asks)
        };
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
                let props = [PropId::AlignSelf, PropId::MinWidth];
                children.len() > 1
                    || children
                        .iter()
                        .any(|child| !child.always || self.can(child.view, &props, &is_placed))
                    || by_height()
                    || by_width()
            }
        };
        if scrolls_itself {
            let props = [SIZE, &[PropId::AlignSelf, PropId::MinWidth, PropId::Sticky]].concat();
            let is_wide = |child: &Child| {
                let kind = self.kind(child.view);
                child.always && !self.can(child.view, &props, &|state| !follows_wide(kind, state))
            };
            return match children {
                [child] if axis == Axis::Both && is_wide(child) => Form::ScrollBoxed,
                _ => Form::ScrollSelf,
            };
        }
        let sticks = |state: &State<'_, 'p>| state.case(PropId::Sticky).unwrap_or(0) != 0;
        let has_least = |state: &State<'_, 'p>| {
            state.limit(PropId::MinHeight).is_some() && state.children_fill_y
        };
        let has_most = |state: &State<'_, 'p>| state.limit(PropId::MaxWidth).is_some();
        let is_short = axis == Axis::Vertical
            && !children.is_empty()
            && !self.group_can(node, &[PropId::Sticky], &sticks)
            && !self.group_can(node, &[PropId::MinHeight], &has_least)
            && self.around(node).iter().all(|kind| match kind {
                None | Some(NodeKind::Column | NodeKind::Layer) => true,
                Some(NodeKind::Row | NodeKind::Flow) => {
                    !self.group_can(node, &[PropId::MaxWidth], &has_most)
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
            && matches!(children, [child] if child.always && self.can_be_content(child.view));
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
            PropId::MaxWidth,
            PropId::MinHeight,
            PropId::MaxHeight,
            PropId::Fill,
            PropId::Aspect,
            PropId::AlignSelf,
            PropId::Sticky,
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
                .any(|child| self.asks_height(child.view, Main::Y, true, &mut HashSet::new()))
    }

    /// Whether a view in a scroll, or in a row, column or flow in it, has a height that a browser only finds when the height of the scroll is
    /// known. `direct` says that the scroll is the parent.
    fn asks_height(
        &self,
        view: ViewId,
        main: Main,
        direct: bool,
        path: &mut HashSet<ViewId>,
    ) -> bool {
        if !path.insert(view) {
            return false;
        }
        let kind = self.kind(view);
        let children = self.children_of(view);
        let is_loose = |view: ViewId| {
            let has_least = |state: &State<'_, 'p>| state.limit(PropId::MinHeight).is_some();
            self.kind(view) == NodeKind::Icon || self.can(view, &[PropId::MinHeight], &has_least)
        };
        let has_loose = is_loose(view)
            || kind == NodeKind::Box && children.iter().any(|child| is_loose(child.view));
        let mut deeper = |main| {
            let mut asks = |child: &Child| self.asks_height(child.view, main, false, path);
            children.iter().any(&mut asks)
        };
        let asks_inside = match kind {
            NodeKind::Column => self.shares_height(children) || deeper(Main::Y),
            NodeKind::Row | NodeKind::Flow => deeper(Main::X),
            _ => false,
        };
        path.remove(&view);
        self.can(view, SIZE, &|state| {
            let filled = state.is_positive(PropId::Fill) && main != Main::X;
            let height = state.size(PropId::Height);
            if matches!(height, Size::Part(..)) && !filled {
                return true;
            }
            if direct && has_loose && as_child(kind, state, main).fills_y {
                return true;
            }
            let given = !filled && (matches!(height, Size::Px(_)) || has_ratio(kind, state));
            !given && asks_inside
        })
    }

    /// Whether several views in a column fill its height, or one that doesn't fill all of it.
    fn shares_height(&self, children: &[Child]) -> bool {
        let mut count = 0;
        for child in children {
            let kind = self.kind(child.view);
            let fills = |state: &State<'_, 'p>| as_child(kind, state, Main::Y).fills_y;
            if !self.can(child.view, SIZE, &fills) {
                continue;
            }
            count += if child.always { 1 } else { 2 };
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
        let props = [SIZE, &[PropId::MinWidth]].concat();
        self.can(view, &props, &|state| {
            let filled = state.is_positive(PropId::Fill) && main == Main::X;
            let is_part = matches!(state.size(PropId::Width), Size::Part(..));
            let has_least = state.limit(PropId::MinWidth).is_some();
            is_part && !filled || has_least && as_child(kind, state, main).fills_x
        })
    }

    /// Whether a view is in a component's element for which browsers can be asked for the width: nothing around it asks how wide it wants to be.
    pub fn has_given_width(&self, view: ViewId) -> bool {
        self.is_given(self.node(view), &mut HashSet::new())
    }

    fn is_given(&self, node: ViewId, path: &mut HashSet<ViewId>) -> bool {
        if !path.insert(node) {
            // It is in itself, so there is no first one.
            return false;
        }
        let kind = self.kind(node);
        let is_px = |state: &State<'_, 'p>| matches!(state.size(PropId::Width), Size::Px(_));
        let is_free = |state: &State<'_, 'p>| {
            state.size(PropId::Width) == Size::Hug
                || state.has(PropId::AlignSelf)
                || has_ratio(kind, state)
        };
        let props = [SIZE, &[PropId::AlignSelf]].concat();
        let given = if !self.group_can(node, &props, &|state| !is_px(state)) {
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
                    stretches && self.is_given(parent, path)
                })
        };
        path.remove(&node);
        given
    }

    /// Whether there is a view for which this is true in a view, at any depth.
    pub fn has_inside(&self, node: ViewId, is_it: &dyn Fn(ViewId) -> bool) -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            for child in self.children.get(&node).into_iter().flatten() {
                if is_it(child.view) {
                    return true;
                }
                let node = self.node(child.view);
                if seen.insert(node) {
                    stack.push(node);
                }
            }
        }
        false
    }
}

/// The shortest condition that holds in the rows with `true`, and not in those with `false`.
fn shortest(whens: &[When], rows: &[Option<bool>]) -> When {
    if !rows.contains(&Some(true)) {
        return When::never();
    }
    if !rows.contains(&Some(false)) {
        return When::always();
    }
    // Most conditions change nothing. Without them there is much less to look at.
    let without = |i: usize| -> Option<Vec<Option<bool>>> {
        let bit = 1 << i;
        let both = (0..rows.len() / 2).map(|row| {
            let low = row & (bit - 1) | (row & !(bit - 1)) << 1;
            match (rows[low], rows[low | bit]) {
                (Some(a), Some(b)) if a != b => None,
                (a, b) => Some(a.or(b)),
            }
        });
        both.collect()
    };
    if let Some((i, fewer)) = (0..whens.len()).rev().find_map(|i| Some((i, without(i)?))) {
        let mut rest = whens.to_vec();
        rest.remove(i);
        return shortest(&rest, &fewer);
    }
    // Terms as bits: which conditions count, and which of these hold.
    let every = rows.len() - 1;
    let mut terms: HashSet<(usize, usize)> = (0..rows.len())
        .filter(|row| rows[*row] != Some(false))
        .map(|row| (every, row))
        .collect();
    let mut prime: Vec<(usize, usize)> = Vec::new();
    while !terms.is_empty() {
        let mut next = HashSet::new();
        for &(counts, holds) in &terms {
            let mut is_prime = true;
            for bit in (0..whens.len())
                .map(|i| 1 << i)
                .filter(|bit| counts & bit != 0)
            {
                if terms.contains(&(counts, holds ^ bit)) {
                    next.insert((counts & !bit, holds & !bit));
                    is_prime = false;
                }
            }
            if is_prime {
                prime.push((counts, holds));
            }
        }
        terms = next;
    }
    // Few and positive ones first.
    prime.sort_by_key(|(counts, holds)| {
        (
            counts.count_ones(),
            (counts & !holds).count_ones(),
            *counts,
            *holds,
        )
    });
    let mut left: Vec<usize> = (0..rows.len())
        .filter(|row| rows[*row] == Some(true))
        .collect();
    let mut out = When::never();
    while !left.is_empty() {
        let covers = |(counts, holds): &(usize, usize), row: usize| row & counts == *holds;
        let best = prime
            .iter()
            .rev()
            .max_by_key(|term| left.iter().filter(|row| covers(term, **row)).count());
        let Some(&(counts, holds)) = best else {
            break;
        };
        left.retain(|row| !covers(&(counts, holds), *row));
        let mut when = When::always();
        for (i, part) in whens.iter().enumerate() {
            match (counts >> i & 1, holds >> i & 1) {
                (0, _) => {}
                (_, 1) => when = when.and(part),
                _ => when = when.and(&part.not()),
            }
        }
        out = out.or(when);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::when::Fact;
    use super::*;

    #[test]
    fn conditions_are_short() {
        let of = |name: &str| When::fact(Fact::Page(name.into()));
        let [a, b, c] = ["a", "b", "c"].map(of);
        let whens = [a.clone(), b.clone(), c];
        let table =
            |f: fn(usize) -> Option<bool>| shortest(&whens, &(0..8).map(f).collect::<Vec<_>>());
        assert!(table(|_| Some(true)).is_always());
        assert!(table(|_| Some(false)).is_never());
        assert_eq!(table(|row| Some(row & 1 != 0)), a);
        assert_eq!(table(|row| Some(row & 3 == 3)), a.clone().and(&b));
        assert_eq!(table(|row| Some(row & 3 != 0)), a.clone().or(b.clone()));
        assert_eq!(
            table(|row| Some(row & 1 != 0 && row & 2 == 0)),
            a.clone().and(&b.not())
        );
        // What can't be doesn't make it longer.
        assert_eq!(table(|row| (row & 3 != 3).then_some(row & 1 != 0)), a);
    }
}
