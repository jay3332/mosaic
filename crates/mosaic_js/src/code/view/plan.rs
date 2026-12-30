//! What is in what: all views that the program can show, found before any code for them is written.
//!
//! Which classes and which element a view gets depends on the views around it and in it, whatever blocks, slots and components are between them. So the
//! plan goes through the program once, gives everything to [`crate::css`], and remembers what each view became.

mod beside;
mod elements;
mod items;
mod loose;
mod search;
mod sizes;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Idx, IndexVec, Span, define_index};
use mosaic_ir::style::{Layer, Style, Styles};
use mosaic_ir::{
    CellId, CompId, CompKind, CompUse, Expr, ExprKind, Node, Pattern, PatternVar, Program, ThemeId,
    View,
};

use super::element::{Element, boolean, case, constant, has};
use super::space;
use crate::Options;
use crate::css::{self, Choice, Count, Css, Meaning, ViewCss, ViewId};
pub(in crate::code) use beside::Beside;
use items::Item;
use loose::Loose;
pub(in crate::code) use search::is_view;
pub(crate) use search::outermost;
use search::{reachable, readable, values_of_calls};

define_index! {
    /// A node of a component that the program can show.
    NodeIx;
}
define_index! {
    /// A call of a component in a view, or as a value.
    UseIx;
}

/// The address of a part of the program, which stays where it is.
pub(in crate::code) fn address<T>(of: &T) -> usize {
    std::ptr::from_ref(of) as usize
}

/// A node, and what is known about it.
pub(in crate::code) struct NodePlan<'p> {
    pub comp: CompId,
    pub node: &'p Node,
    pub layer: Layer<'p>,
    pub style: Style,
    pub view: ViewId,
    pub element: Element,
    /// What can be directly in it, through blocks, slots and components.
    children: Vec<Item>,
    /// Everything that calls add to it, if it is a root.
    calls: Vec<UseIx>,
}

/// A call of a component.
pub(in crate::code) struct UsePlan<'p> {
    pub comp: CompId,
    pub usage: &'p CompUse,
    /// What it adds to the root, if anything.
    pub outer: Option<(Layer<'p>, Style)>,
    /// What became of each root, in the order of [`Plan::roots`].
    pub views: Vec<(NodeIx, ViewId)>,
    /// When each of them is there: a component can be empty, or show one of several things.
    there: Vec<There>,
    /// How many choices decide that.
    choices: u32,
}

/// How often a view is in what is around it, and in which cases: see [`Item::ways`].
#[derive(Clone, Debug)]
struct There {
    count: Count,
    ways: Vec<Vec<Choice>>,
}

/// If a view can be there in more ways than this, only what is around its component counts.
const MOST_WAYS: usize = 64;

impl There {
    fn of(item: &Item) -> Self {
        Self {
            count: item.count,
            ways: item.ways.clone(),
        }
    }

    /// The same for the root of a component that an item calls, whose own choices get the numbers from `free` on.
    fn inside(&self, around: &Item, free: u32) -> Self {
        let count = match (around.count, self.count) {
            (Count::One, count) | (count, Count::One) => count,
            (Count::Maybe, Count::Maybe) => Count::Maybe,
            _ => Count::Many,
        };
        // Each of many decides for itself.
        let is_known = around.count != Count::Many
            && !self.ways.is_empty()
            && around.ways.len() * self.ways.len() <= MOST_WAYS;
        if !is_known {
            let ways = around.ways.clone();
            return Self { count, ways };
        }
        let own = |way: &Vec<Choice>| -> Vec<Choice> {
            way.iter()
                .map(|(choice, case)| (free + choice, *case))
                .collect()
        };
        let own: Vec<_> = self.ways.iter().map(own).collect();
        let each = |around: &Vec<Choice>| -> Vec<Vec<Choice>> {
            own.iter()
                .map(|own| [around.as_slice(), own].concat())
                .collect()
        };
        Self {
            count,
            ways: around.ways.iter().flat_map(each).collect(),
        }
    }
}

/// The first number that no choice of these items has.
fn free_choice(items: &[Item]) -> u32 {
    let choices = items.iter().flat_map(|item| item.ways.iter().flatten());
    choices.map(|(choice, _)| choice + 1).max().unwrap_or(0)
}

/// Something that can be in a place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::code) enum What {
    Node(NodeIx),
    Use(UseIx),
    /// A text that is used as a view.
    Text,
}

/// The nodes that can be the root of a component.
pub(in crate::code) struct Roots {
    /// Each with the calls between it and the component, from the inside out.
    pub all: Vec<(NodeIx, Vec<UseIx>)>,
    /// The first that is this view of the component, or that of this call in it.
    first_of: HashMap<What, usize>,
    /// The first way to each node.
    way_to: HashMap<NodeIx, usize>,
}

/// What a component uses of its own size. A change of the other side is nothing to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::code) struct Sides {
    pub width: bool,
    pub height: bool,
}

/// Everything about the views of a program.
pub(in crate::code) struct Plan<'p> {
    pub program: &'p Program,
    pub nodes: IndexVec<NodeIx, NodePlan<'p>>,
    pub uses: IndexVec<UseIx, UsePlan<'p>>,
    nodes_at: HashMap<usize, NodeIx>,
    uses_at: HashMap<usize, UseIx>,
    /// The calls of each component.
    uses_of: HashMap<CompId, Vec<UseIx>>,
    /// The components that can be shown.
    pub comps: Vec<CompId>,
    /// The elements that each can be.
    roots: HashMap<CompId, Vec<Item>>,
    /// The same as a set.
    is_root: HashSet<(CompId, What)>,
    /// What [`Self::roots`] has found.
    known_roots: RefCell<HashMap<CompId, Rc<Roots>>>,
    /// Values for properties that are views.
    given: HashMap<(CompId, CellId), Vec<(CompId, &'p Expr)>>,
    /// Views that go through something else than properties, so that they can be anywhere.
    loose: Loose,
    /// What names stand for that an `if let` or `match` gives to a view that is there.
    bound: HashMap<(CompId, CellId), &'p Expr>,
    /// The view of a text.
    pub text: Option<ViewId>,
    pub views: IndexVec<ViewId, ViewCss>,
    pub sheet: String,
    /// Views whose style has more conditions at once than a sheet can say.
    pub too_much: Vec<Span>,
    /// Views whose style depends on what no selector can say.
    pub unsaid: Vec<Span>,
    /// Components that ask for their own size, and what they use of it.
    pub sized: HashMap<CompId, Sides>,
    /// The boxes that stand for the roots of components until their size is known.
    pub stand_ins: HashMap<CompId, ViewId>,
    /// Components that something else than a call shows: windows, routes and `render`.
    starts: Vec<CompId>,
    /// What can be dropped between items: the numbers of its type and of theirs, and each type also with itself, for finding what was dropped.
    pub dropped: Vec<(i32, i32)>,
}

/// What is asked for before the plan begins.
pub(in crate::code) struct Wanted {
    pub themes: Vec<ThemeId>,
    pub sets_dark: bool,
    pub can_claim: bool,
    pub can_mirror: bool,
    /// Something shows a text as a view.
    pub has_text: bool,
    /// Classes and elements that the runtime uses.
    pub elements: Vec<&'static str>,
}

impl<'p> Plan<'p> {
    /// Looks at everything that can be shown.
    pub fn of(program: &'p Program, options: &Options, wanted: Wanted) -> Self {
        let comps = reachable(program, &options.entry);
        let mut starts = outermost(program, &options.entry);
        starts.extend(
            program
                .app
                .iter()
                .flat_map(|app| app.routes.iter().map(|route| route.comp)),
        );
        let mut plan = Self {
            program,
            nodes: IndexVec::new(),
            uses: IndexVec::new(),
            nodes_at: HashMap::new(),
            uses_at: HashMap::new(),
            uses_of: HashMap::new(),
            comps,
            roots: HashMap::new(),
            is_root: HashSet::new(),
            known_roots: RefCell::default(),
            given: HashMap::new(),
            loose: Loose::new(),
            bound: HashMap::new(),
            text: None,
            views: IndexVec::new(),
            sheet: String::new(),
            too_much: Vec::new(),
            unsaid: Vec::new(),
            sized: HashMap::new(),
            stand_ins: HashMap::new(),
            starts,
            dropped: Vec::new(),
        };
        let mut styles = Styles::for_queries(program);
        plan.collect(&mut styles);
        for comp in program
            .comps
            .indices()
            .filter(|comp| styles.uses_size(*comp))
        {
            let sides = Sides {
                width: styles.uses_width(comp),
                height: styles.uses_height(comp),
            };
            plan.sized.insert(comp, sides);
        }
        plan.connect();
        plan.dropped = plan.find_dropped();
        // In a test nothing moves.
        plan.decide_elements(&match options.entry {
            crate::Entry::Tests => HashSet::new(),
            _ => super::live::found(program),
        });
        plan.write_styles(options, &wanted);
        plan
    }

    fn find_dropped(&self) -> Vec<(i32, i32)> {
        let nodes = self.nodes.iter().flat_map(|of| &of.node.handlers);
        let calls = self.uses.iter().flat_map(|of| &of.usage.outer_handlers);
        let mut found = std::collections::BTreeSet::new();
        for handler in nodes.chain(calls) {
            if self.program.is_for_carried(handler) {
                let (what, before) = self.program.numbers(handler.func);
                found.insert((what, what));
                if before != 0 {
                    found.insert((what, before));
                }
            }
        }
        found.into_iter().collect()
    }

    pub fn node_at(&self, node: &Node) -> NodeIx {
        self.nodes_at[&address(node)]
    }

    pub fn use_at(&self, usage: &CompUse) -> UseIx {
        let id = self.uses_at.get(&address(usage)).copied();
        id.unwrap_or_else(|| {
            let name = self.program.comps[usage.comp].name.as_str();
            panic!("the plan knows every call, but not this one of `{name}`")
        })
    }

    /// Whether a node, or a call that has it as its root, says `shared`.
    pub fn is_shared(&self, id: NodeIx) -> bool {
        let of = &self.nodes[id];
        let calls = of.calls.iter();
        let calls = calls.filter_map(|call| self.uses[*call].outer.as_ref());
        let mut styles = calls.map(|(_, style)| style).chain([&of.style]);
        styles.any(|style| has(style, PropId::Shared))
    }

    /// The nodes that can be the root of a component.
    pub fn roots(&self, comp: CompId) -> Rc<Roots> {
        if let Some(known) = self.known_roots.borrow().get(&comp) {
            return known.clone();
        }
        let mut all = Vec::new();
        self.add_roots(comp, &mut Vec::new(), &mut all);
        let (mut first_of, mut way_to) = (HashMap::new(), HashMap::new());
        for (i, (node, calls)) in all.iter().enumerate() {
            let what = calls.last().map_or(What::Node(*node), |id| What::Use(*id));
            first_of.entry(what).or_insert(i);
            way_to.entry(*node).or_insert(i);
        }
        let roots = Rc::new(Roots {
            all,
            first_of,
            way_to,
        });
        self.known_roots.borrow_mut().insert(comp, roots.clone());
        roots
    }

    /// Whether something is one of the outermost views of a component.
    pub fn is_root(&self, comp: CompId, what: What) -> bool {
        self.is_root.contains(&(comp, what))
    }

    /// The components that calls in this one make its root.
    pub fn comps_at_root(&self, comp: CompId) -> impl Iterator<Item = CompId> + '_ {
        let items = self.roots.get(&comp).into_iter().flatten();
        items.filter_map(move |item| match item.what {
            What::Use(id) if self.uses[id].comp == comp => Some(self.uses[id].usage.comp),
            _ => None,
        })
    }

    /// Whether any of these views of a component can be one of its outermost ones.
    pub fn has_root(&self, comp: CompId, views: &'p [View]) -> bool {
        let items = self.items(comp, views, Count::One);
        items.iter().any(|item| self.is_root(comp, item.what))
    }

    /// The number of the first of [`Self::roots`] that is a view of a component, or that of a call in it.
    pub fn root_index(&self, comp: CompId, what: What) -> Option<usize> {
        self.roots(comp).first_of.get(&what).copied()
    }

    /// The calls between the root of a component and one of the nodes that it can be.
    pub fn calls_inside(&self, comp: CompId, node: NodeIx) -> Vec<UseIx> {
        let roots = self.roots(comp);
        let way = roots.way_to.get(&node);
        way.map_or_else(Vec::new, |i| roots.all[*i].1.clone())
    }

    fn add_roots(
        &self,
        comp: CompId,
        around: &mut Vec<UseIx>,
        out: &mut Vec<(NodeIx, Vec<UseIx>)>,
    ) {
        for item in self.roots.get(&comp).into_iter().flatten() {
            match item.what {
                What::Node(id) => {
                    let calls = around.iter().rev().copied().collect();
                    out.push((id, calls));
                }
                What::Use(id) if !around.contains(&id) => {
                    around.push(id);
                    self.add_roots(self.uses[id].usage.comp, around, out);
                    around.pop();
                }
                What::Use(_) | What::Text => {}
            }
        }
    }

    // Finding everything

    fn collect(&mut self, styles: &mut Styles) {
        let program = self.program;
        for comp in self.comps.clone() {
            let of = &program.comps[comp];
            for prop in &of.props {
                if let Some(default) = &prop.default
                    && is_view(program, of.cells[prop.cell].ty)
                {
                    self.given
                        .entry((comp, prop.cell))
                        .or_default()
                        .push((comp, &default.expr));
                }
            }
            for block in &of.blocks {
                self.collect_views(comp, &block.views, styles);
                self.collect_names(comp, &block.views);
            }
        }
        // Calls that are values, in any code.
        let (calls, renders) = values_of_calls(program, &self.comps);
        for (comp, usage) in calls {
            self.add_use(comp, usage, styles);
        }
        for (comp, render) in renders {
            for (cell, value) in &render.props {
                if is_view(program, program.comps[render.comp].cells[*cell].ty) {
                    let given = self.given.entry((render.comp, *cell)).or_default();
                    given.push((comp, value));
                }
            }
        }
    }

    /// Remembers what the names in `if let view = value` and `match value { case view? => … }` stand for.
    fn collect_names(&mut self, comp: CompId, views: &'p [View]) {
        let mut found: Vec<(&'p Expr, &'p Pattern)> = Vec::new();
        for view in views {
            match view {
                View::If { cond, .. } => {
                    let mut next = vec![&cond.expr];
                    while let Some(e) = next.pop() {
                        match &e.kind {
                            ExprKind::Is(value, pattern) => found.push((&**value, &**pattern)),
                            ExprKind::And(a, b) => next.extend([&**a, &**b]),
                            _ => {}
                        }
                    }
                }
                View::Match { value, arms, .. } => {
                    found.extend(arms.iter().map(|arm| (&value.expr, &arm.pattern)));
                }
                View::Node(node) => self.collect_names(comp, &node.children),
                _ => {}
            }
        }
        for (value, pattern) in found {
            let inner = match pattern {
                Pattern::Some(inner) => inner,
                other => other,
            };
            if let Pattern::Bind(PatternVar::Cell(cell)) = inner {
                self.bound.insert((comp, *cell), value);
            }
        }
    }

    fn collect_views(&mut self, comp: CompId, views: &'p [View], styles: &mut Styles) {
        for view in views {
            match view {
                View::Node(node) => {
                    let layer = styles
                        .node(self.program, node)
                        .expect("the checker counts slots");
                    let style = styles[layer.style].clone();
                    let id = self.nodes.push(NodePlan {
                        comp,
                        node,
                        layer,
                        style,
                        view: ViewId::new(0),
                        element: Element::default(),
                        children: Vec::new(),
                        calls: Vec::new(),
                    });
                    self.nodes_at.insert(address(&**node), id);
                    self.collect_views(comp, &node.children, styles);
                }
                View::Comp(usage) => self.add_use(comp, usage, styles),
                _ => {}
            }
        }
    }

    fn add_use(&mut self, comp: CompId, usage: &'p CompUse, styles: &mut Styles) {
        let program = self.program;
        let outer = styles
            .outer(program, usage)
            .expect("the checker counts slots")
            .map(|layer| {
                let style = styles[layer.style].clone();
                (layer, style)
            });
        let id = self.uses.push(UsePlan {
            comp,
            usage,
            outer,
            views: Vec::new(),
            there: Vec::new(),
            choices: 0,
        });
        self.uses_at.insert(address(usage), id);
        self.uses_of.entry(usage.comp).or_default().push(id);
        for (cell, code) in &usage.props {
            if is_view(program, program.comps[usage.comp].cells[*cell].ty) {
                self.given
                    .entry((usage.comp, *cell))
                    .or_default()
                    .push((comp, &code.expr));
            }
        }
    }

    /// Finds out what can be directly in what.
    fn connect(&mut self) {
        self.loose = loose::find(self);
        for comp in self.comps.clone() {
            if let Some(block) = self.program.comps[comp].blocks.raw.first() {
                let items = self.items(comp, &block.views, Count::One);
                self.is_root
                    .extend(items.iter().map(|item| (comp, item.what)));
                self.roots.insert(comp, items);
            }
        }
        for id in self.nodes.indices() {
            let (comp, node) = (self.nodes[id].comp, self.nodes[id].node);
            self.nodes[id].children = self.items(comp, &node.children, Count::One);
        }
        for (id, usage) in self.uses.iter_enumerated() {
            if usage.outer.is_none() {
                continue;
            }
            for (node, _) in &self.roots(usage.usage.comp).all {
                self.nodes[*node].calls.push(id);
            }
        }
    }

    fn is_shown(&self, comp: CompId) -> bool {
        matches!(self.program.comps[comp].kind, CompKind::View)
    }

    /// The nodes that items stand for.
    fn flat(&self, items: &[Item]) -> Vec<NodeIx> {
        let mut out = Vec::new();
        for item in items {
            match item.what {
                What::Node(id) => out.push(id),
                What::Use(id) => {
                    let roots = self.roots(self.uses[id].usage.comp);
                    out.extend(roots.all.iter().map(|(node, _)| *node));
                }
                What::Text => {}
            }
        }
        out
    }

    // Styles

    fn write_styles(&mut self, options: &Options, wanted: &Wanted) {
        let program = self.program;
        let picks = self.nodes.iter().any(|of| of.element.picks > 0);
        let mut sheet = Css::new(
            program,
            css::Options {
                is_readable: options.is_dev,
                can_mirror: wanted.can_mirror,
                sets_dark: wanted.sets_dark,
                themes: wanted.themes.clone(),
                can_claim: wanted.can_claim || picks,
                is_part: matches!(options.entry, crate::Entry::Parts(_)),
                address: std::rc::Rc::new(crate::output::asset_address),
            },
        );
        for id in self.nodes.indices() {
            let of = &self.nodes[id];
            let name = readable(program, of);
            let kind = of.node.kind;
            let own = space::is_in_space(kind).then(|| space::flat(kind, &of.style));
            let view = sheet.view(
                space::flat_kind(kind),
                (own.as_ref().unwrap_or(&of.style), &of.layer.slots),
                Some(of.comp),
                of.element.meaning(of.node),
                &name,
            );
            self.nodes[id].view = view;
        }
        if wanted.has_text {
            let style = Style::default();
            let view = sheet.view(
                NodeKind::Text,
                (&style, &[]),
                None,
                Meaning::default(),
                "text",
            );
            self.text = Some(view);
        }
        for comp in &self.comps {
            if !self.sized.contains_key(comp) {
                continue;
            }
            let style = Style {
                base: self.root_sizes(*comp),
                ..Style::default()
            };
            let name = program.comps[*comp].name.as_str();
            let view = sheet.view(
                NodeKind::Box,
                (&style, &[]),
                Some(*comp),
                Meaning::default(),
                name,
            );
            self.stand_ins.insert(*comp, view);
        }
        // Calls add something to what their roots are, from the inside out.
        for id in self.uses.indices() {
            self.view_of_use(id, &mut sheet);
        }
        for id in self.nodes.indices() {
            let kind = self.nodes[id].node.kind;
            if kind == NodeKind::SceneView || kind.is_thing() && !kind.is_laid_out_alone() {
                // Things have no place in the page.
                continue;
            }
            let parent = self.nodes[id].view;
            let mut free = free_choice(&self.nodes[id].children);
            for item in &self.nodes[id].children {
                for (view, there) in self.shown(item, &mut free) {
                    sheet.put_where(parent, view, there.count, &there.ways);
                }
            }
        }
        for comp in &self.comps {
            for view in self.views_of_comp(*comp) {
                sheet.root(*comp, view);
            }
        }
        for usage in &self.uses {
            for (_, view) in &usage.views {
                sheet.root(usage.usage.comp, *view);
            }
        }
        for comp in outermost(program, &options.entry) {
            for view in self.views_of_comp(comp) {
                sheet.put_in_window(view);
            }
        }
        for of in &self.nodes {
            for name in of.element.names(of.node) {
                sheet.element(name);
            }
            if of.node.kind == NodeKind::SceneView {
                sheet.element("scene");
                sheet.element("canvas");
            }
            if of.element.can_be_empty {
                sheet.element("e");
            }
            // What `announce` makes.
            if constant(&of.style, PropId::Live).and_then(case) > Some(0) {
                sheet.element("away");
            }
            if of.layer.events.contains(EventId::Drag) {
                sheet.element("drag");
            }
            let stays = |style: &Style| {
                let is_set = |prop| {
                    has(style, prop)
                        && constant(style, prop)
                            .is_none_or(|e| case(e) != Some(0) && boolean(e) != Some(false))
                };
                is_set(PropId::Selected)
                    || (of.element.sets_role
                        || of.element.tag == "button" && of.element.role.is_none())
                        && is_set(PropId::Checked)
            };
            let mut calls = of
                .calls
                .iter()
                .filter_map(|id| self.uses[*id].outer.as_ref());
            if stays(&of.style) || calls.any(|(_, style)| stays(style)) {
                sheet.element("chosen");
            }
            // Keys that carry something have its places announced.
            if of.element.picks > 0 {
                sheet.element("carry");
                sheet.element("away");
            }
        }
        let mut outer = self.uses.iter().filter_map(|of| of.outer.as_ref());
        if outer.any(|(layer, _)| layer.events.contains(EventId::Drag)) {
            sheet.element("drag");
        }
        if wanted.has_text {
            sheet.element("p");
            sheet.element("e");
        }
        for name in &wanted.elements {
            sheet.element(name);
        }
        let sheet = sheet.finish();
        let places = |views: &[ViewId]| {
            let place = |view: &ViewId| self.place_of(*view).unwrap_or_default();
            views.iter().map(place).collect()
        };
        let (too_much, unsaid) = (places(&sheet.too_much), places(&sheet.unsaid));
        (self.too_much, self.unsaid) = (too_much, unsaid);
        self.views = sheet.views;
        self.sheet = sheet.text;
    }

    /// Where a view is written.
    fn place_of(&self, view: ViewId) -> Option<Span> {
        let node = self.nodes.iter().find(|of| of.view == view);
        let usage = || {
            let is_it = |of: &&UsePlan<'_>| of.views.iter().any(|(_, own)| *own == view);
            self.uses.iter().find(is_it)
        };
        node.map(|of| of.node.span)
            .or_else(|| usage().map(|of| of.usage.span))
    }

    /// Makes the views of a call, after those of the calls that its component is made of.
    fn view_of_use(&mut self, id: UseIx, sheet: &mut Css<'p>) {
        if !self.uses[id].views.is_empty() {
            return;
        }
        let comp = self.uses[id].usage.comp;
        let items = self.roots.get(&comp).cloned().unwrap_or_default();
        let mut roots: Vec<(NodeIx, ViewId)> = Vec::new();
        let (mut there, mut free) = (Vec::new(), free_choice(&items));
        for item in items {
            match item.what {
                What::Node(node) => {
                    roots.push((node, self.nodes[node].view));
                    there.push(There::of(&item));
                }
                What::Use(inner) if inner != id => {
                    self.view_of_use(inner, sheet);
                    let inner = &self.uses[inner];
                    roots.extend(inner.views.iter().copied());
                    there.extend(inner.there.iter().map(|there| there.inside(&item, free)));
                    free += inner.choices;
                }
                What::Use(_) | What::Text => {}
            }
        }
        let of = &self.uses[id];
        if let Some((layer, style)) = &of.outer {
            for (node, view) in &mut roots {
                let plan = &self.nodes[*node];
                let kind = plan.node.kind;
                let own = space::is_in_space(kind).then(|| space::flat(kind, style));
                *view = sheet.call(
                    *view,
                    (own.as_ref().unwrap_or(style), &layer.slots),
                    Some(of.comp),
                    plan.element.meaning(plan.node),
                    self.program.comps[comp].name.as_str(),
                );
            }
        }
        self.uses[id].views = roots;
        self.uses[id].there = there;
        self.uses[id].choices = free;
    }

    /// The views that an item can stand for, and when each of them is there. `free` is the first number that no choice around it has.
    fn shown(&self, item: &Item, free: &mut u32) -> Vec<(ViewId, There)> {
        let mut out = Vec::new();
        if let What::Use(id) = item.what {
            let of = &self.uses[id];
            let each = of.views.iter().zip(&of.there);
            out.extend(each.map(|((_, view), there)| (*view, there.inside(item, *free))));
            *free += of.choices;
        }
        for view in self.views_of(item.what) {
            if !out.iter().any(|(known, _)| *known == view) {
                out.push((view, There::of(item)));
            }
        }
        out
    }

    fn views_of(&self, what: What) -> Vec<ViewId> {
        match what {
            What::Node(id) => vec![self.nodes[id].view],
            What::Use(id) => {
                let mut out: Vec<ViewId> =
                    self.uses[id].views.iter().map(|(_, view)| *view).collect();
                self.add_stand_ins(self.uses[id].usage.comp, &mut out);
                out
            }
            What::Text => self.text.into_iter().collect(),
        }
    }

    fn views_of_comp(&self, comp: CompId) -> Vec<ViewId> {
        let items = self.roots.get(&comp).into_iter().flatten();
        let mut out: Vec<ViewId> = items.flat_map(|item| self.views_of(item.what)).collect();
        out.extend(self.stand_ins.get(&comp));
        out
    }

    /// The boxes that can be there before the size of a component, or of one that is its root, is known.
    fn add_stand_ins(&self, comp: CompId, out: &mut Vec<ViewId>) {
        if let Some(view) = self.stand_ins.get(&comp) {
            if out.contains(view) {
                return;
            }
            out.push(*view);
        }
        for item in self.roots.get(&comp).into_iter().flatten() {
            if let What::Use(id) = item.what
                && self.uses[id].usage.comp != comp
            {
                self.add_stand_ins(self.uses[id].usage.comp, out);
            }
        }
    }

    /// Whether the root of a component is always the same element.
    pub fn is_fixed(&self, comp: CompId) -> bool {
        let mut comp = comp;
        for _ in 0..self.comps.len() + 1 {
            match self.roots.get(&comp).map(Vec::as_slice) {
                Some([item]) if item.count == Count::One => match &item.what {
                    What::Node(_) => return true,
                    What::Use(id) => comp = self.uses[*id].usage.comp,
                    What::Text => return false,
                },
                _ => return false,
            }
        }
        false
    }
}
