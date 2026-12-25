//! What is in what: all views that the program can show, found before any code for them is written.
//!
//! Which classes and which element a view gets depends on the views around it and in it, whatever blocks, slots and components are between them. So the
//! plan goes through the program once, gives everything to [`crate::css`], and remembers what each view became.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_base::{Idx, IndexVec, define_index};
use mosaic_ir::style::{Layer, Style, StyleValue, Styles};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, CompKind, CompUse, Expr, ExprKind, FuncBody, Node, Pattern,
    PatternVar, Program, ThemeId, TypeTable, View,
};

use super::element::{self, Element};
use crate::css::{self, Count, Css, Meaning, ViewCss, ViewId};
use crate::{Entry, Options};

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
}

/// Something that can be in a place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(in crate::code) enum What {
    Node(NodeIx),
    Use(UseIx),
    /// A text that is used as a view.
    Text,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    what: What,
    /// How often it is in what is around it.
    count: Count,
}

/// Everything about the views of a program.
pub(in crate::code) struct Plan<'p> {
    pub program: &'p Program,
    pub nodes: IndexVec<NodeIx, NodePlan<'p>>,
    pub uses: IndexVec<UseIx, UsePlan<'p>>,
    nodes_at: HashMap<usize, NodeIx>,
    uses_at: HashMap<usize, UseIx>,
    /// The components that can be shown.
    pub comps: Vec<CompId>,
    /// The elements that each can be.
    roots: HashMap<CompId, Vec<Item>>,
    /// Values for properties that are views.
    given: HashMap<(CompId, CellId), Vec<(CompId, &'p Expr)>>,
    /// Views that go through something else than properties, so that they can be anywhere.
    loose: Vec<What>,
    /// What names stand for that an `if let` or `match` gives to a view that is there.
    bound: HashMap<(CompId, CellId), &'p Expr>,
    /// The view of a text.
    pub text: Option<ViewId>,
    pub views: IndexVec<ViewId, ViewCss>,
    pub sheet: String,
    /// Themes that are set with `theme:`, or by a test.
    pub themes: Vec<ThemeId>,
    /// Components that ask for their own size.
    pub sized: HashSet<CompId>,
    /// The boxes that stand for the roots of components until their size is known.
    pub stand_ins: HashMap<CompId, ViewId>,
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
        let mut plan = Self {
            program,
            nodes: IndexVec::new(),
            uses: IndexVec::new(),
            nodes_at: HashMap::new(),
            uses_at: HashMap::new(),
            comps,
            roots: HashMap::new(),
            given: HashMap::new(),
            loose: Vec::new(),
            bound: HashMap::new(),
            text: None,
            views: IndexVec::new(),
            sheet: String::new(),
            themes: wanted.themes.clone(),
            sized: HashSet::new(),
            stand_ins: HashMap::new(),
        };
        let mut styles = Styles::new(program);
        plan.collect(&mut styles);
        for comp in &plan.comps {
            if styles.uses_size(*comp) {
                plan.sized.insert(*comp);
            }
        }
        plan.connect();
        plan.decide_elements();
        plan.write_styles(options, &wanted);
        plan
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

    /// The nodes that can be the root of a component, with the calls between it and them, from the inside out.
    pub fn roots(&self, comp: CompId) -> Vec<(NodeIx, Vec<UseIx>)> {
        let mut out = Vec::new();
        self.add_roots(comp, &mut Vec::new(), &mut out);
        out
    }

    /// Whether something is one of the outermost views of a component.
    pub fn is_root(&self, comp: CompId, what: What) -> bool {
        self.roots
            .get(&comp)
            .is_some_and(|items| items.iter().any(|item| item.what == what))
    }

    /// Whether any of these views of a component can be one of its outermost ones.
    pub fn has_root(&self, comp: CompId, views: &'p [View]) -> bool {
        let items = self.items(comp, views, Count::One);
        items.iter().any(|item| self.is_root(comp, item.what))
    }

    /// The number of the first of [`Self::roots`] that is a view of a component, or that of a call in it.
    pub fn root_index(&self, comp: CompId, what: What) -> Option<usize> {
        let roots = self.roots(comp);
        roots.iter().position(|(node, calls)| match what {
            What::Node(id) => *node == id && calls.is_empty(),
            What::Use(id) => calls.last() == Some(&id),
            What::Text => false,
        })
    }

    /// The calls between the root of a component and one of the nodes that it can be.
    pub fn calls_inside(&self, comp: CompId, node: NodeIx) -> Vec<UseIx> {
        let found = self.roots(comp).into_iter().find(|(id, _)| *id == node);
        found.map_or_else(Vec::new, |(_, calls)| calls)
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
        let calls = values_of_calls(program, &self.comps);
        for (comp, usage) in calls {
            self.add_use(comp, usage, styles);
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
        });
        self.uses_at.insert(address(usage), id);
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
        self.loose = self.find_loose();
        for comp in self.comps.clone() {
            if let Some(block) = self.program.comps[comp].blocks.raw.first() {
                let items = self.items(comp, &block.views, Count::One);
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
            for (node, _) in self.roots(usage.usage.comp) {
                self.nodes[node].calls.push(id);
            }
        }
    }

    /// Views that are values in places where nobody follows them: in a list, a state, the result of a function.
    fn find_loose(&self) -> Vec<What> {
        struct Search<'a, 'p> {
            plan: &'a Plan<'p>,
            comp: Option<CompId>,
            found: Vec<(Option<CompId>, ViewSource)>,
        }
        impl Visitor for Search<'_, '_> {
            fn expr(&mut self, e: &Expr) {
                match &e.kind {
                    ExprKind::ViewBlock(id) => {
                        self.found.push((self.comp, ViewSource::Block(*id)));
                    }
                    ExprKind::MakeView(usage) => {
                        if let Some(id) = self.plan.uses_at.get(&address(&**usage)) {
                            self.found.push((None, ViewSource::Use(*id)));
                        }
                    }
                    _ => {}
                }
                walk::walk_expr(self, e);
            }
        }
        let mut search = Search {
            plan: self,
            comp: None,
            found: Vec::new(),
        };
        for func in &self.program.funcs {
            search.comp = func.owner.map(|(comp, _)| comp);
            if search
                .comp
                .is_none_or(|comp| self.comps.contains(&comp) || !self.is_shown(comp))
            {
                walk::walk_func(&mut search, func);
            }
        }
        for comp in &self.comps {
            search.comp = Some(*comp);
            for cell in &self.program.comps[*comp].cells {
                search.cell_decl(cell);
            }
        }
        let mut out = Vec::new();
        for (comp, source) in search.found {
            match (comp, source) {
                (_, ViewSource::Use(id)) => out.push(What::Use(id)),
                (Some(comp), ViewSource::Block(id)) => {
                    let views = &self.program.comps[comp].blocks[id].views;
                    out.extend(
                        self.items(comp, views, Count::Many)
                            .iter()
                            .map(|item| item.what),
                    );
                }
                (None, ViewSource::Block(_)) => {}
            }
        }
        out
    }

    fn is_shown(&self, comp: CompId) -> bool {
        matches!(self.program.comps[comp].kind, CompKind::View)
    }

    /// What can be where these views are written.
    fn items(&self, comp: CompId, views: &'p [View], count: Count) -> Vec<Item> {
        let mut out = Vec::new();
        self.add_items(comp, views, count, &mut HashSet::new(), &mut out);
        out
    }

    fn add_items(
        &self,
        comp: CompId,
        views: &'p [View],
        count: Count,
        seen: &mut HashSet<(CompId, CellId)>,
        out: &mut Vec<Item>,
    ) {
        let block = |id: BlockId| &self.program.comps[comp].blocks[id].views;
        for view in views {
            match view {
                View::Node(node) => out.push(Item {
                    what: What::Node(self.node_at(node)),
                    count,
                }),
                View::Comp(usage) => out.push(Item {
                    what: What::Use(self.use_at(usage)),
                    count: if usage.props.iter().any(|(_, code)| code.needs_size) {
                        count.maybe()
                    } else {
                        count
                    },
                }),
                View::If { then, or_else, .. } => {
                    for id in [Some(*then), *or_else].into_iter().flatten() {
                        self.add_items(comp, block(id), count.maybe(), seen, out);
                    }
                }
                View::Match { arms, .. } => {
                    for arm in arms {
                        self.add_items(comp, block(arm.body), count.maybe(), seen, out);
                    }
                }
                View::For { body, .. } => {
                    self.add_items(comp, block(*body), Count::Many, seen, out);
                }
                View::ProvideContext { value, body, .. } => {
                    let waits = value.needs_size;
                    let count = if waits { count.maybe() } else { count };
                    self.add_items(comp, block(*body), count, seen, out);
                }
                View::ProvideService { value, body, .. } => {
                    let waits = value.props.iter().any(|(_, code)| code.needs_size);
                    let count = if waits { count.maybe() } else { count };
                    self.add_items(comp, block(*body), count, seen, out);
                }
                View::Slot { value, .. } => {
                    self.add_values(comp, &value.expr, count.maybe(), seen, out)
                }
            }
        }
    }

    /// What a view value can be.
    fn add_values(
        &self,
        comp: CompId,
        value: &'p Expr,
        count: Count,
        seen: &mut HashSet<(CompId, CellId)>,
        out: &mut Vec<Item>,
    ) {
        let any = |what: &What| Item {
            what: *what,
            count: Count::Many,
        };
        let one = |what| Item { what, count };
        match &value.kind {
            ExprKind::ViewBlock(id) => {
                let views = &self.program.comps[comp].blocks[*id].views;
                self.add_items(comp, views, count, seen, out);
            }
            ExprKind::MakeView(usage) => {
                if let Some(id) = self.uses_at.get(&address(&**usage)) {
                    out.push(one(What::Use(*id)));
                }
            }
            ExprKind::Cell(id) => match &self.program.comps[comp].cells[*id].kind {
                CellKind::Prop => {
                    if seen.insert((comp, *id)) {
                        for (from, value) in self.given.get(&(comp, *id)).into_iter().flatten() {
                            self.add_values(*from, value, count, seen, out);
                        }
                    }
                }
                CellKind::Computed(code) | CellKind::Let(code) => {
                    if seen.insert((comp, *id)) {
                        self.add_values(comp, &code.expr, count, seen, out);
                    }
                }
                CellKind::Bound if self.bound.contains_key(&(comp, *id)) => {
                    if seen.insert((comp, *id)) {
                        self.add_values(comp, self.bound[&(comp, *id)], count, seen, out);
                    }
                }
                _ => out.extend(self.loose.iter().map(any)),
            },
            ExprKind::CallValue(callee, _) => self.add_values(comp, callee, count, seen, out),
            ExprKind::If(_, then, or_else) => {
                self.add_values(comp, then, count, seen, out);
                if let Some(or_else) = or_else {
                    self.add_values(comp, or_else, count, seen, out);
                }
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.add_values(comp, &arm.body, count, seen, out);
                }
            }
            ExprKind::Some(value) => self.add_values(comp, value, count, seen, out),
            ExprKind::Convert(mosaic_ir::Conversion::TextView, _) => out.push(one(What::Text)),
            ExprKind::Convert(_, value) => self.add_values(comp, value, count, seen, out),
            ExprKind::Block(_, Some(value)) => self.add_values(comp, value, count, seen, out),
            ExprKind::None => {}
            ExprKind::Call(id, _, _) if self.is_router(*id) => {
                let routes = self.program.app.iter().flat_map(|app| &app.routes);
                for (_, comp) in routes {
                    for item in self.roots_of_route(*comp) {
                        out.push(item);
                    }
                }
            }
            _ => {
                out.push(one(What::Text));
                out.extend(self.loose.iter().map(any));
            }
        }
    }

    /// A route is shown without a call of its own.
    fn roots_of_route(&self, comp: CompId) -> Vec<Item> {
        let Some(block) = self.program.comps[comp].blocks.raw.first() else {
            return Vec::new();
        };
        self.items(comp, &block.views, Count::Many)
    }

    /// `router.view`
    pub fn is_router(&self, id: mosaic_ir::FuncId) -> bool {
        matches!(&self.program.funcs[id].body, FuncBody::Intrinsic(name)
            if mosaic_ir::intrinsics::normalized(name.as_str()) == "router.view")
    }

    /// The nodes that items stand for.
    fn flat(&self, items: &[Item]) -> Vec<NodeIx> {
        let mut out = Vec::new();
        for item in items {
            match item.what {
                What::Node(id) => out.push(id),
                What::Use(id) => {
                    out.extend(self.roots(self.uses[id].usage.comp).iter().map(|r| r.0));
                }
                What::Text => {}
            }
        }
        out
    }

    // Elements

    fn decide_elements(&mut self) {
        let mut facts = IndexVec::new();
        for of in &self.nodes {
            let calls = of
                .calls
                .iter()
                .filter_map(|id| self.uses[*id].outer.as_ref());
            let calls: Vec<_> = calls.map(|(layer, style)| (layer, style)).collect();
            facts.push(element::Facts::new(
                self.program,
                of.node,
                &of.layer,
                &of.style,
                &calls,
            ));
        }
        let children: IndexVec<NodeIx, Vec<NodeIx>> = self
            .nodes
            .iter()
            .map(|of| self.flat(&of.children))
            .collect();
        // What is anywhere in it.
        let mut has_focus = vec![false; self.nodes.len()];
        let mut has_layer = vec![false; self.nodes.len()];
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            for id in self.nodes.indices() {
                let i = id.index();
                let focus = (children[id].iter())
                    .any(|child| facts[*child].takes_focus || has_focus[child.index()]);
                let layer = (children[id].iter())
                    .any(|child| facts[*child].is_layer || has_layer[child.index()]);
                goes_on |= focus != has_focus[i] || layer != has_layer[i];
                has_focus[i] = focus;
                has_layer[i] = layer;
            }
        }
        let is_role = |id: &NodeIx, role: Role| facts[*id].role == Some(role);
        for id in self.nodes.indices() {
            let is_list = is_role(&id, Role::List)
                && !children[id].is_empty()
                && children[id]
                    .iter()
                    .all(|child| is_role(child, Role::ListItem));
            let inside = element::Inside {
                has_focus: has_focus[id.index()],
                has_layer: has_layer[id.index()],
                is_list,
            };
            self.nodes[id].element = Element::new(&facts[id], &inside);
        }
        // Items of a list are `<li>` only where every list around them is one.
        let mut elsewhere = HashSet::new();
        for id in self.nodes.indices() {
            if self.nodes[id].element.tag != "ul" {
                elsewhere.extend(children[id].iter().copied());
            }
        }
        for id in self.nodes.indices() {
            let is_item = is_role(&id, Role::ListItem)
                && !elsewhere.contains(&id)
                && self
                    .nodes
                    .indices()
                    .any(|list| children[list].contains(&id));
            if is_item && self.nodes[id].element.can_be_item {
                self.nodes[id].element.make_item();
            }
        }
        // In a paragraph, a button or a heading there is only text for HTML.
        let mut waiting: Vec<NodeIx> = (self.nodes.indices())
            .filter(|id| self.nodes[*id].element.is_phrasing())
            .flat_map(|id| children[id].iter().copied())
            .collect();
        let mut seen = HashSet::new();
        while let Some(id) = waiting.pop() {
            if seen.insert(id) {
                self.nodes[id].element.make_phrasing();
                waiting.extend(children[id].iter().copied());
            }
        }
        // Views that can't be used because something around them can't.
        let mut disabled: Vec<NodeIx> = (self.nodes.indices())
            .filter(|id| facts[*id].can_be_disabled)
            .flat_map(|id| children[id].iter().copied())
            .collect();
        while let Some(id) = disabled.pop() {
            if !std::mem::replace(&mut self.nodes[id].element.disabled_around, true) {
                disabled.extend(children[id].iter().copied());
            }
        }
        for id in self.nodes.indices() {
            let element = &mut self.nodes[id].element;
            element.focus_inside = has_focus[id.index()];
            element.has_leaving = (children[id].iter()).any(|child| facts[*child].has_exit);
        }
    }

    // Styles

    fn write_styles(&mut self, options: &Options, wanted: &Wanted) {
        let program = self.program;
        let mut sheet = Css::new(
            program,
            css::Options {
                is_readable: options.is_dev,
                can_mirror: wanted.can_mirror,
                sets_dark: wanted.sets_dark,
                themes: wanted.themes.clone(),
                can_claim: wanted.can_claim,
                address: std::rc::Rc::new(crate::output::asset_address),
            },
        );
        for id in self.nodes.indices() {
            let of = &self.nodes[id];
            let name = readable(program, of);
            let view = sheet.view(
                of.node.kind,
                (&of.style, &of.layer.slots),
                Some(of.comp),
                of.element.meaning(of.node, &of.layer),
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
            if !self.sized.contains(comp) && !asks_size(program, *comp) {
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
            let parent = self.nodes[id].view;
            for item in &self.nodes[id].children {
                for view in self.views_of(item.what) {
                    sheet.put(parent, view, item.count);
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
        }
        if wanted.has_text {
            sheet.element("p");
        }
        for name in &wanted.elements {
            sheet.element(name);
        }
        let sheet = sheet.finish();
        self.views = sheet.views;
        self.sheet = sheet.text;
    }

    /// Makes the views of a call, after those of the calls that its component is made of.
    fn view_of_use(&mut self, id: UseIx, sheet: &mut Css<'p>) {
        if !self.uses[id].views.is_empty() {
            return;
        }
        let comp = self.uses[id].usage.comp;
        let items = self.roots.get(&comp).cloned().unwrap_or_default();
        let mut roots: Vec<(NodeIx, ViewId)> = Vec::new();
        for item in items {
            match item.what {
                What::Node(node) => roots.push((node, self.nodes[node].view)),
                What::Use(inner) if inner != id => {
                    self.view_of_use(inner, sheet);
                    roots.extend(self.uses[inner].views.iter().copied());
                }
                What::Use(_) | What::Text => {}
            }
        }
        let of = &self.uses[id];
        if let Some((layer, style)) = &of.outer {
            for (node, view) in &mut roots {
                let plan = &self.nodes[*node];
                *view = sheet.call(
                    *view,
                    (style, &layer.slots),
                    Some(of.comp),
                    plan.element.meaning(plan.node, &plan.layer),
                    self.program.comps[comp].name.as_str(),
                );
            }
        }
        self.uses[id].views = roots;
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

    /// What all views that can be the root of a component say about their size, if it doesn't depend on the program.
    fn root_sizes(&self, comp: CompId) -> Vec<(PropId, StyleValue)> {
        let sizes = |style: &Style| -> Vec<(PropId, StyleValue)> {
            let known = style.base.iter().filter(|(prop, value)| {
                SIZES.contains(prop) && !matches!(value, StyleValue::Slot(_))
            });
            known.cloned().collect()
        };
        let mut found = self.roots(comp).into_iter().map(|(node, calls)| {
            let mut out = sizes(&self.nodes[node].style);
            for (_, style) in calls.iter().filter_map(|id| self.uses[*id].outer.as_ref()) {
                for (prop, value) in sizes(style) {
                    out.retain(|(other, _)| *other != prop);
                    out.push((prop, value));
                }
            }
            out
        });
        let mut base = found.next().unwrap_or_default();
        for other in found {
            base.retain(|entry| other.contains(entry));
        }
        base.sort_by_key(|(prop, _)| *prop);
        base
    }

    /// Whether the root of a component is always the same element.
    pub fn is_fixed(&self, comp: CompId) -> bool {
        let mut comp = comp;
        for _ in 0..self.comps.len() + 1 {
            match self.roots.get(&comp).map(Vec::as_slice) {
                Some(
                    [
                        Item {
                            what,
                            count: Count::One,
                        },
                    ],
                ) => match what {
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

/// What says how large a view is.
const SIZES: [PropId; 6] = [
    PropId::Width,
    PropId::Height,
    PropId::MinWidth,
    PropId::MaxWidth,
    PropId::MinHeight,
    PropId::MaxHeight,
];

/// Whether code of a component reads its size.
fn asks_size(program: &Program, comp: CompId) -> bool {
    let is_size =
        |cell: &mosaic_ir::Cell| matches!(cell.kind, CellKind::SelfWidth | CellKind::SelfHeight);
    program.comps[comp].cells.iter().any(is_size)
}

enum ViewSource {
    Block(BlockId),
    Use(UseIx),
}

/// Whether a type is that of views, or of functions that give them.
pub(in crate::code) fn is_view(program: &Program, ty: mosaic_ir::TyId) -> bool {
    match program.types.get(ty) {
        mosaic_ir::Ty::Optional(inner) => is_view(program, *inner),
        mosaic_ir::Ty::Func { ret, .. } => is_view(program, *ret),
        _ => ty == TypeTable::VIEW,
    }
}

/// A word for the class of a view.
fn readable(program: &Program, of: &NodePlan<'_>) -> String {
    let comp = program.comps[of.comp].name.as_str();
    if of.node.is_root {
        return comp.to_owned();
    }
    let id = of.style.base.iter().find(|(prop, _)| *prop == PropId::Id);
    if let Some((_, StyleValue::Const(id))) = id
        && let ExprKind::Const(mosaic_ir::Const::Str(id)) = &id.expr().kind
        && !id.as_str().is_empty()
    {
        return id.as_str().to_owned();
    }
    format!("{comp}-{}", of.node.kind.name().to_lowercase())
}

/// The components that nothing is around.
pub(in crate::code) fn outermost(program: &Program, entry: &Entry) -> Vec<CompId> {
    let mut out = Vec::new();
    match entry {
        Entry::App => {
            if let Some(app) = &program.app {
                out.extend(app.windows.iter().map(|window| window.comp));
                if app.windows.is_empty() {
                    let router = program.comps.iter_enumerated();
                    let mut router = router.filter(|(_, comp)| comp.name.as_str() == "Router");
                    out.extend(router.next().map(|(id, _)| id));
                }
            }
        }
        Entry::Tests => {
            struct Renders(Vec<CompId>);
            impl Visitor for Renders {
                fn expr(&mut self, e: &Expr) {
                    if let ExprKind::Render(render) = &e.kind {
                        self.0.push(render.comp);
                    }
                    walk::walk_expr(self, e);
                }
            }
            let mut renders = Renders(Vec::new());
            walk::walk_program(&mut renders, program);
            for comp in renders.0 {
                if !out.contains(&comp) {
                    out.push(comp);
                }
            }
        }
        Entry::Functions(_) => {}
    }
    out
}

/// The components that can be shown, starting from those that nothing is around.
fn reachable(program: &Program, entry: &Entry) -> Vec<CompId> {
    struct Search<'p> {
        program: &'p Program,
        found: Vec<CompId>,
        uses_router: bool,
        funcs: HashSet<mosaic_ir::FuncId>,
        next_funcs: Vec<mosaic_ir::FuncId>,
    }
    impl Search<'_> {
        fn add(&mut self, comp: CompId) {
            if !self.found.contains(&comp) {
                self.found.push(comp);
            }
        }
    }
    impl Visitor for Search<'_> {
        fn comp_use(&mut self, usage: &CompUse) {
            if matches!(self.program.comps[usage.comp].kind, CompKind::View) {
                self.add(usage.comp);
            }
            walk::walk_comp_use(self, usage);
        }
        fn func_id(&mut self, id: &mosaic_ir::FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
            if self.funcs.insert(*id) {
                self.next_funcs.push(*id);
            }
        }
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Call(id, ..) = &e.kind
                && let FuncBody::Intrinsic(name) = &self.program.funcs[*id].body
                && mosaic_ir::intrinsics::normalized(name.as_str()) == "router.view"
            {
                self.uses_router = true;
            }
            walk::walk_expr(self, e);
        }
    }
    let mut search = Search {
        program,
        found: outermost(program, entry),
        uses_router: false,
        funcs: HashSet::new(),
        next_funcs: Vec::new(),
    };
    // Services and tests can hold views too.
    for comp in &program.comps {
        if matches!(comp.kind, CompKind::Service) {
            walk::walk_component(&mut search, comp);
        }
    }
    if *entry == Entry::Tests {
        for test in &program.tests {
            search.func_id(&test.func, None);
            let given = test.services.iter().map(|(_, code)| code);
            for code in given.chain(test.contexts.iter().map(|(_, code)| code)) {
                walk::walk_expr(&mut search, &code.expr);
            }
        }
    }
    let mut at = 0;
    loop {
        if let Some(id) = search.next_funcs.pop() {
            walk::walk_func(&mut search, &program.funcs[id]);
        } else if at < search.found.len() {
            let comp = search.found[at];
            at += 1;
            walk::walk_component(&mut search, &program.comps[comp]);
        } else if std::mem::take(&mut search.uses_router) {
            for (_, comp) in program.app.iter().flat_map(|app| &app.routes) {
                search.add(*comp);
            }
        } else {
            return search.found;
        }
    }
}

/// Calls of components that are values, with the component whose cells they can use.
fn values_of_calls<'p>(program: &'p Program, comps: &[CompId]) -> Vec<(CompId, &'p CompUse)> {
    let mut out = Vec::new();
    let mut add = |comp: CompId, e: &'p Expr| {
        let mut parts = vec![e];
        while let Some(e) = parts.pop() {
            if let ExprKind::MakeView(usage) = &e.kind {
                out.push((comp, &**usage));
                parts.extend(usage.props.iter().map(|(_, code)| &code.expr));
            }
            super::parts::of_expr(e, &mut parts);
        }
    };
    let none = CompId(u32::MAX);
    for func in &program.funcs {
        if let FuncBody::Expr(body) = &func.body {
            add(func.owner.map_or(none, |(comp, _)| comp), body);
        }
    }
    for global in &program.globals {
        add(none, &global.value.expr);
    }
    for id in comps {
        let comp = &program.comps[*id];
        for cell in &comp.cells {
            match &cell.kind {
                CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
                    add(*id, &code.expr);
                }
                CellKind::Async { call, .. } => add(*id, &call.expr),
                _ => {}
            }
        }
        for prop in &comp.props {
            if let Some(default) = &prop.default {
                add(*id, &default.expr);
            }
        }
        for block in &comp.blocks {
            views_codes(&block.views, &mut |e| add(*id, e));
        }
    }
    out
}

/// Calls `f` with the values in views where a view can be given: properties and slots.
fn views_codes<'p>(views: &'p [View], f: &mut dyn FnMut(&'p Expr)) {
    for view in views {
        match view {
            View::Node(node) => views_codes(&node.children, f),
            View::Comp(usage) => usage.props.iter().for_each(|(_, code)| f(&code.expr)),
            View::Slot { value, .. } => f(&value.expr),
            _ => {}
        }
    }
}
