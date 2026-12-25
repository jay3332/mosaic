//! What is in what: all views that the program can show, found before any code for them is written.
//!
//! Which classes and which element a view gets depends on the views around it and in it, whatever blocks, slots and components are between them. So the
//! plan goes through the program once, gives everything to [`crate::css`], and remembers what each view became.

mod elements;
mod search;
mod sizes;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Idx, IndexVec, define_index};
use mosaic_ir::style::{Layer, Style, Styles};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, CompKind, CompUse, Expr, ExprKind, FuncBody, Node, Pattern,
    PatternVar, Program, ThemeId, View,
};

use super::element::{Element, case, constant};
use crate::Options;
use crate::css::{self, Count, Css, Meaning, ViewCss, ViewId};
pub(in crate::code) use search::{is_view, outermost};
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
    loose: Vec<What>,
    /// What names stand for that an `if let` or `match` gives to a view that is there.
    bound: HashMap<(CompId, CellId), &'p Expr>,
    /// The view of a text.
    pub text: Option<ViewId>,
    pub views: IndexVec<ViewId, ViewCss>,
    pub sheet: String,
    /// Components that ask for their own size, and what they use of it.
    pub sized: HashMap<CompId, Sides>,
    /// The boxes that stand for the roots of components until their size is known.
    pub stand_ins: HashMap<CompId, ViewId>,
    /// Components that something else than a call shows: windows, routes and `render`.
    starts: Vec<CompId>,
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
                .flat_map(|app| app.routes.iter().map(|(_, comp)| *comp)),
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
            loose: Vec::new(),
            bound: HashMap::new(),
            text: None,
            views: IndexVec::new(),
            sheet: String::new(),
            sized: HashMap::new(),
            stand_ins: HashMap::new(),
            starts,
        };
        let mut styles = Styles::new(program);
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
        self.loose = self.find_loose();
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
        let comps: HashSet<CompId> = self.comps.iter().copied().collect();
        for func in &self.program.funcs {
            search.comp = func.owner.map(|(comp, _)| comp);
            if search
                .comp
                .is_none_or(|comp| comps.contains(&comp) || !self.is_shown(comp))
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
            // What `announce` makes.
            if constant(&of.style, PropId::Live).and_then(case) > Some(0) {
                sheet.element("away");
            }
            if of.layer.events.contains(EventId::Drag) {
                sheet.element("drag");
            }
        }
        let mut outer = self.uses.iter().filter_map(|of| of.outer.as_ref());
        if outer.any(|(layer, _)| layer.events.contains(EventId::Drag)) {
            sheet.element("drag");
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

enum ViewSource {
    Block(BlockId),
    Use(UseIx),
}
