//! Which views something can come, go or change its place beside. Only for those does the runtime have to look where they were before a change, so that
//! `animate` moves them from there.
//!
//! It finds that out for lists of views as they are written, and follows slots and components from there: a view in one of the views of a list moves when
//! something changes in another. What can't be decided counts as a change.

use std::collections::{HashMap, HashSet};

use mosaic_base::{Idx, Span};
use mosaic_ir::{BlockId, CellId, CellKind, Code, CompId, Conversion, Expr, ExprKind, View};

use super::super::Gen;
use super::super::facts::{Facts, reads_locals_from};
use super::super::place;
use super::{NodeIx, Plan, UseIx, What, address};
use crate::code::calls::{Calls, cells_of_expr};

/// The views that have such a place beside them, and where one of these places is written.
#[derive(Default)]
pub(in crate::code) struct Beside {
    /// Where the view itself is written, or a slot that shows it.
    direct: HashMap<What, Span>,
    /// The same, and what a call that has one can be.
    all: HashMap<What, Span>,
}

/// What some views are.
#[derive(Clone, Default)]
struct Near {
    /// Their outermost ones.
    items: Vec<What>,
    /// A place among them where something comes, goes or changes its place.
    changes: Option<Span>,
}

struct Search<'a, 'p> {
    plan: &'a Plan<'p>,
    facts: &'a Facts,
    services: &'a Calls,
    /// Some list only makes what is near, so it changes when it is scrolled.
    has_lazy: bool,
    /// Whether something changes among the outermost views of a component. Not known yet if there is nothing.
    comps: HashMap<CompId, Option<Option<Span>>>,
    /// What cells with views show.
    cells: HashMap<(CompId, CellId), Near>,
    /// Those that are being looked at.
    open: HashSet<(CompId, CellId)>,
    found: HashMap<What, Span>,
}

impl Beside {
    /// Looks at everything that can be shown.
    pub fn of(plan: &Plan<'_>, facts: &Facts, services: &Calls) -> Self {
        let mut search = Search {
            plan,
            facts,
            services,
            has_lazy: plan.nodes.iter().any(|of| place::is_lazy(&of.style)),
            comps: HashMap::new(),
            cells: HashMap::new(),
            open: HashSet::new(),
            found: HashMap::new(),
        };
        for comp in &plan.comps {
            for block in &plan.program.comps[*comp].blocks {
                search.views(*comp, &block.views);
            }
        }
        for of in &plan.nodes {
            search.views(of.comp, &of.node.children);
        }
        let direct = search.found;
        let mut all = direct.clone();
        let mut next: Vec<(What, Span)> = direct.iter().map(|(what, at)| (*what, *at)).collect();
        while let Some((what, at)) = next.pop() {
            let What::Use(id) = what else { continue };
            let roots = plan.roots.get(&plan.uses[id].usage.comp);
            for item in roots.into_iter().flatten() {
                all.entry(item.what).or_insert_with(|| {
                    next.push((item.what, at));
                    at
                });
            }
        }
        Self { direct, all }
    }

    /// A place beside a node, wherever its component is used.
    pub fn node(&self, id: NodeIx) -> Option<Span> {
        self.all.get(&What::Node(id)).copied()
    }

    /// The same for one of the nodes that the root of a call can be.
    pub fn usage(&self, plan: &Plan<'_>, id: UseIx, node: NodeIx) -> Option<Span> {
        let inside = plan.calls_inside(plan.uses[id].usage.comp, node);
        let inside = inside.into_iter().map(What::Use);
        let mut inside = inside.chain([What::Node(node)]);
        let around = self.all.get(&What::Use(id));
        around
            .or_else(|| inside.find_map(|what| self.direct.get(&what)))
            .copied()
    }
}

impl Search<'_, '_> {
    /// Views next to each other.
    fn views(&mut self, comp: CompId, views: &[View]) -> Near {
        let each: Vec<Near> = views.iter().map(|view| self.view(comp, view)).collect();
        let first = each.iter().position(|near| near.changes.is_some());
        let last = each.iter().rposition(|near| near.changes.is_some());
        let mut out = Near::default();
        for (i, near) in each.iter().enumerate() {
            let other = [first, last].into_iter().flatten().find(|at| *at != i);
            if let Some(at) = other.and_then(|at| each[at].changes) {
                self.mark(&near.items, at);
            }
            out.items.extend(&near.items);
            out.changes = out.changes.or(near.changes);
        }
        out
    }

    fn mark(&mut self, items: &[What], at: Span) {
        for item in items {
            self.found.entry(*item).or_insert(at);
        }
    }

    fn block(&mut self, comp: CompId, id: BlockId) -> Near {
        self.views(comp, &self.plan.program.comps[comp].blocks[id].views)
    }

    /// Several of which one is there at a time.
    fn one_of(&mut self, comp: CompId, blocks: impl IntoIterator<Item = BlockId>) -> Near {
        let mut out = Near::default();
        for id in blocks {
            out.add(self.block(comp, id));
        }
        out
    }

    fn view(&mut self, comp: CompId, view: &View) -> Near {
        let mut near = match view {
            View::Node(node) => {
                let id = self.plan.node_at(node);
                let is_hint = Gen::is_hint(&self.plan.nodes[id].style);
                Near {
                    items: vec![What::Node(id)],
                    changes: is_hint.then_some(node.span),
                }
            }
            View::Comp(usage) => self.call(self.plan.use_at(usage)),
            View::If {
                cond,
                then,
                or_else,
                span,
            } => {
                let mut near = self.one_of(comp, [Some(*then), *or_else].into_iter().flatten());
                near.changes_if(self.can_change(comp, cond), *span);
                near
            }
            View::Match { value, arms, span } => {
                let mut near = self.one_of(comp, arms.iter().map(|arm| arm.body));
                let mut guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
                let changes = self.can_change(comp, value)
                    || guards.any(|guard| self.can_change(comp, guard));
                near.changes_if(changes, *span);
                near
            }
            View::For {
                iter,
                pattern,
                key,
                body,
                span,
                ..
            } => {
                let mut near = self.block(comp, *body);
                let own = |key: &Code| {
                    let mut bound = Vec::new();
                    place::cells_of(pattern, &mut bound);
                    let read = cells_of_expr(self.plan.program, &key.expr);
                    read.iter().all(|id| bound.contains(&CellId::new(id)))
                };
                let changes = self.has_lazy
                    || self.can_change(comp, iter)
                    || key
                        .as_ref()
                        .is_some_and(|key| !own(key) && self.can_change(comp, key));
                near.changes_if(changes, *span);
                // The other rounds are beside each.
                if let Some(at) = near.changes {
                    self.mark(&near.items, at);
                }
                near
            }
            View::Slot { value, .. } => self.value(comp, &value.expr),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.block(comp, *body)
            }
        };
        // It comes when the size of the component is known.
        near.changes_if(view.waits(), span_of(view));
        near
    }

    fn call(&mut self, id: UseIx) -> Near {
        let usage = self.plan.uses[id].usage;
        Near {
            items: vec![What::Use(id)],
            changes: self.comp(usage.comp).map(|_| usage.span),
        }
    }

    /// Whether something changes among the outermost views of a component.
    fn comp(&mut self, comp: CompId) -> Option<Span> {
        let of = &self.plan.program.comps[comp];
        if let Some(known) = self.comps.get(&comp) {
            return known.unwrap_or(Some(of.span));
        }
        self.comps.insert(comp, None);
        let changes = (of.blocks.raw.first()).and_then(|block| {
            let near = self.views(comp, &block.views);
            near.changes
        });
        self.comps.insert(comp, Some(changes));
        changes
    }

    /// What a view value shows. It changes when it is another value, and not with what is in it.
    fn value(&mut self, comp: CompId, value: &Expr) -> Near {
        match &value.kind {
            ExprKind::ViewBlock(id) => self.block(comp, *id),
            ExprKind::MakeView(usage) => match self.plan.uses_at.get(&address(&**usage)) {
                Some(id) => self.call(*id),
                None => self.anything(comp, value),
            },
            ExprKind::Cell(id) => self.cell(comp, *id, value),
            ExprKind::CallValue(callee, _) => self.value(comp, callee),
            ExprKind::If(cond, then, or_else) => {
                let mut near = self.value(comp, then);
                if let Some(or_else) = or_else {
                    let other = self.value(comp, or_else);
                    near.add(other);
                }
                near.changes_if(self.can_change_in(comp, cond), value.span);
                near
            }
            ExprKind::Match(of, arms) => {
                let mut near = Near::default();
                let mut changes = self.can_change_in(comp, of);
                for arm in arms {
                    let guard = arm.guard.as_ref();
                    changes |= guard.is_some_and(|guard| self.can_change_in(comp, guard));
                    let other = self.value(comp, &arm.body);
                    near.add(other);
                }
                near.changes_if(changes, value.span);
                near
            }
            ExprKind::Convert(Conversion::TextView, _) | ExprKind::None => Near::default(),
            ExprKind::Some(inner)
            | ExprKind::Convert(_, inner)
            | ExprKind::Block(_, Some(inner)) => self.value(comp, inner),
            _ => self.anything(comp, value),
        }
    }

    fn cell(&mut self, comp: CompId, id: CellId, value: &Expr) -> Near {
        let plan = self.plan;
        if let Some(near) = self.cells.get(&(comp, id)) {
            return near.clone();
        }
        let given = plan.given.get(&(comp, id));
        let bound = plan.bound.get(&(comp, id));
        let kind = &plan.program.comps[comp].cells[id].kind;
        let is_known = match kind {
            CellKind::Prop => given.is_some(),
            CellKind::Computed(_) | CellKind::Let(_) => true,
            CellKind::Bound => bound.is_some(),
            _ => false,
        };
        if !is_known || !self.open.insert((comp, id)) {
            return self.anything(comp, value);
        }
        let near = match kind {
            CellKind::Computed(code) | CellKind::Let(code) => self.value(comp, &code.expr),
            CellKind::Bound => match bound {
                Some(value) => self.value(comp, value),
                None => Near::default(),
            },
            _ => {
                // An instance has it from one call.
                let mut near = Near::default();
                for (from, value) in given.into_iter().flatten() {
                    near.add(self.value(*from, value));
                }
                near
            }
        };
        self.open.remove(&(comp, id));
        self.cells.insert((comp, id), near.clone());
        near
    }

    /// A value that nobody follows can be another one at any time.
    fn anything(&mut self, comp: CompId, value: &Expr) -> Near {
        Near {
            items: self.plan.values(comp, value).0,
            changes: Some(value.span),
        }
    }

    fn can_change(&self, comp: CompId, code: &Code) -> bool {
        self.reads_changing(comp, &code.expr)
    }

    /// The same for a part of a code, whose locals can be anything.
    fn can_change_in(&self, comp: CompId, e: &Expr) -> bool {
        reads_locals_from(e, 0) || self.reads_changing(comp, e)
    }

    fn reads_changing(&self, comp: CompId, e: &Expr) -> bool {
        (self.facts).can_change_expr(self.plan.program, self.services, comp, e)
    }
}

impl Near {
    fn add(&mut self, other: Self) {
        self.items.extend(other.items);
        self.changes = self.changes.or(other.changes);
    }

    fn changes_if(&mut self, does: bool, at: Span) {
        self.changes = self.changes.or(does.then_some(at));
    }
}

/// Where a view is written.
fn span_of(view: &View) -> Span {
    match view {
        View::Node(node) => node.span,
        View::Comp(usage) => usage.span,
        View::If { span, .. }
        | View::Match { span, .. }
        | View::For { span, .. }
        | View::Slot { span, .. } => *span,
        View::ProvideContext { value, .. } => value.expr.span,
        View::ProvideService { value, .. } => {
            let first = value.props.first();
            first.map_or_else(Span::default, |(_, code)| code.expr.span)
        }
    }
}
