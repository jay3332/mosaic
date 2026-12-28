//! What can be where views are written: the ends of all ways through branches, loops, slots and view values, and which of them exclude each other.

use std::collections::{HashMap, HashSet};

use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, Conversion, Expr, ExprKind, FuncBody, FuncId, Stmt,
    StmtKind, TyId, View,
};

use super::{Plan, What, address, loose};
use crate::css::{Choice, Count};

/// Something that can be in a view.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub what: What,
    /// How often it is in what is around it.
    pub count: Count,
    /// Each way on which it gets there, with the case of every choice on it. Empty if they aren't known. Two items are never there together if each two of
    /// their ways have other cases of the same choice.
    pub ways: Vec<Vec<Choice>>,
}

/// A step on the way to an item.
#[derive(Clone, Copy)]
struct Step {
    choice: Choice,
    /// It is the same for everything in one view. Each round of a loop decides for itself.
    is_common: bool,
}

/// What has a view, or gives one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Cell(CompId, CellId),
    Func(FuncId),
    /// The page.
    Routes,
}

/// A source that was found.
struct Found {
    /// The first step in it. What is in it is found only once, on the first way.
    choice: u32,
    ways: Vec<Vec<Step>>,
    /// It is a function that calls itself.
    is_endless: bool,
}

struct Search<'a, 'p> {
    plan: &'a Plan<'p>,
    way: Vec<Step>,
    /// How many loops the way goes through.
    loops: usize,
    /// How many choices there are.
    choices: u32,
    sources: HashMap<Source, Found>,
    /// The types of values that weren't followed.
    loose: Vec<TyId>,
    out: Vec<(What, Count, Vec<Step>)>,
}

/// More ways to the same view aren't followed.
const MOST: usize = 16;

/// All ways that a way stands for: in each source on it, `sources` by their choices, there are others. `None` if two of them can be taken at once, or there are
/// too many.
fn all_ways(way: &[Step], sources: &HashMap<u32, &Found>) -> Option<Vec<Vec<Step>>> {
    let is_source = |step: &Step| sources.contains_key(&step.choice.0);
    let Some(at) = way.iter().rposition(is_source) else {
        return Some(vec![way.to_vec()]);
    };
    let (_, rest) = way.split_at(at);
    let source = sources[&rest[0].choice.0];
    if source.is_endless || source.ways.len() > MOST {
        return None;
    }
    let mut all: Vec<Vec<Step>> = Vec::new();
    for to in &source.ways {
        for mut way in all_ways(to, sources)? {
            way.extend(rest);
            if all.len() == MOST || !all.iter().all(|other| are_apart(other, &way)) {
                return None;
            }
            all.push(way);
        }
    }
    Some(all)
}

/// Whether two ways are in different cases of a choice.
fn are_apart(a: &[Step], b: &[Step]) -> bool {
    a.iter().filter(|step| step.is_common).any(|a| {
        b.iter()
            .any(|b| b.is_common && a.choice.0 == b.choice.0 && a.choice.1 != b.choice.1)
    })
}

impl<'p> Plan<'p> {
    /// What can be where these views are written.
    pub(super) fn items(&self, comp: CompId, views: &[View], count: Count) -> Vec<Item> {
        let mut search = Search::new(self);
        search.views(comp, views, count);
        search.finish()
    }

    /// What a value can be, and the types of others that nobody follows and that it can be.
    pub(super) fn values(&self, comp: CompId, value: &Expr) -> (Vec<What>, Vec<TyId>) {
        let mut search = Search::new(self);
        search.value(comp, value, Count::Many);
        let views = search.out.into_iter().map(|(what, ..)| what);
        (views.collect(), search.loose)
    }

    /// `router.view`
    pub fn is_router(&self, id: FuncId) -> bool {
        matches!(&self.program.funcs[id].body, FuncBody::Intrinsic(name)
            if mosaic_ir::intrinsics::normalized(name.as_str()) == "router.view")
    }
}

impl<'a, 'p> Search<'a, 'p> {
    fn new(plan: &'a Plan<'p>) -> Self {
        Self {
            plan,
            way: Vec::new(),
            loops: 0,
            choices: 0,
            sources: HashMap::new(),
            loose: Vec::new(),
            out: Vec::new(),
        }
    }

    fn finish(self) -> Vec<Item> {
        // Only those that change anything.
        let sources = self.sources.values();
        let sources = sources.filter(|found| found.is_endless || found.ways.len() > 1);
        let sources = sources.map(|found| (found.choice, found)).collect();
        let choices = |way: Vec<Step>| {
            let common = way.into_iter().filter(|step| step.is_common);
            common.map(|step| step.choice).collect()
        };
        let item = |(what, count, way): (What, Count, Vec<Step>)| {
            let ways = all_ways(&way, &sources);
            Item {
                what,
                count: if ways.is_some() { count } else { Count::Many },
                ways: ways.into_iter().flatten().map(choices).collect(),
            }
        };
        self.out.into_iter().map(item).collect()
    }

    fn choice(&mut self) -> u32 {
        self.choices += 1;
        self.choices
    }

    fn add(&mut self, what: What, count: Count) {
        self.out.push((what, count, self.way.clone()));
    }

    /// A value that comes from somewhere else.
    fn add_loose(&mut self, value: &Expr) {
        let ty = loose::key(self.plan.program, value.ty);
        self.loose.push(ty);
        for what in self.plan.loose.get(&ty).into_iter().flatten() {
            self.add(*what, Count::Many);
        }
    }

    /// The number of the choice that a source is. `None` if what is in it was found already.
    fn source(&mut self, source: Source) -> Option<u32> {
        if let Some(found) = self.sources.get_mut(&source) {
            if !self.way.iter().any(|step| step.choice.0 == found.choice) {
                found.ways.push(self.way.clone());
            } else if matches!(source, Source::Func(_)) {
                found.is_endless = true;
            }
            return None;
        }
        let choice = self.choice();
        let found = Found {
            choice,
            ways: vec![self.way.clone()],
            is_endless: false,
        };
        self.sources.insert(source, found);
        Some(choice)
    }

    /// Goes on in one case of a choice.
    fn within(&mut self, choice: Choice, is_common: bool, go: impl FnOnce(&mut Self)) {
        self.way.push(Step { choice, is_common });
        go(self);
        self.way.pop();
    }

    /// Goes through the cases of a choice that the program makes here.
    fn each<T>(&mut self, cases: impl IntoIterator<Item = T>, mut go: impl FnMut(&mut Self, T)) {
        let choice = self.choice();
        for (case, of) in cases.into_iter().enumerate() {
            self.within((choice, case as u32), self.loops == 0, |s| go(s, of));
        }
    }

    fn block(&mut self, comp: CompId, id: BlockId, count: Count) {
        self.views(comp, &self.plan.program.comps[comp].blocks[id].views, count);
    }

    fn views(&mut self, comp: CompId, views: &[View], count: Count) {
        let waiting = |waits: bool| if waits { count.maybe() } else { count };
        let waits = |props: &[(CellId, Code)]| props.iter().any(|(_, code)| code.needs_size);
        for view in views {
            match view {
                View::Node(node) => self.add(What::Node(self.plan.node_at(node)), count),
                View::Comp(usage) => {
                    self.add(
                        What::Use(self.plan.use_at(usage)),
                        waiting(waits(&usage.props)),
                    );
                }
                View::If { then, or_else, .. } => {
                    self.each([Some(*then), *or_else].into_iter().flatten(), |s, id| {
                        s.block(comp, id, count.maybe());
                    });
                }
                View::Match { arms, .. } => {
                    self.each(arms, |s, arm| s.block(comp, arm.body, count.maybe()));
                }
                View::For { body, .. } => {
                    self.loops += 1;
                    self.block(comp, *body, Count::Many);
                    self.loops -= 1;
                }
                View::ProvideContext { value, body, .. } => {
                    self.block(comp, *body, waiting(value.needs_size));
                }
                View::ProvideService { value, body, .. } => {
                    self.block(comp, *body, waiting(waits(&value.props)));
                }
                View::Slot { value, .. } => self.value(comp, &value.expr, count.maybe()),
            }
        }
    }

    /// What a view value can be.
    fn value(&mut self, comp: CompId, value: &Expr, count: Count) {
        let plan = self.plan;
        match &value.kind {
            ExprKind::ViewBlock(id) => self.block(comp, *id, count),
            ExprKind::MakeView(usage) => {
                if let Some(id) = plan.uses_at.get(&address(&**usage)) {
                    self.add(What::Use(*id), count);
                }
            }
            ExprKind::Cell(id) => self.cell(comp, *id, value, count),
            ExprKind::CallValue(callee, _) => self.value(comp, callee, count),
            ExprKind::If(_, then, or_else) => {
                let cases = [Some(&**then), or_else.as_deref()];
                self.each(cases.into_iter().flatten(), |s, e| s.value(comp, e, count));
            }
            ExprKind::Match(_, arms) => {
                self.each(arms, |s, arm| s.value(comp, &arm.body, count));
            }
            ExprKind::Convert(Conversion::TextView, _) => self.add(What::Text, count),
            ExprKind::Some(value)
            | ExprKind::Convert(_, value)
            | ExprKind::Block(_, Some(value)) => self.value(comp, value, count),
            ExprKind::None => {}
            ExprKind::Call(id, _, _) if plan.is_router(*id) => self.routes(),
            ExprKind::Call(id, ..) | ExprKind::Closure(id, _)
                if matches!(plan.program.funcs[*id].body, FuncBody::Expr(_)) =>
            {
                self.func(comp, *id, count);
            }
            _ => {
                self.add(What::Text, count);
                self.add_loose(value);
            }
        }
    }

    fn cell(&mut self, comp: CompId, id: CellId, value: &Expr, count: Count) {
        let plan = self.plan;
        let of = &plan.program.comps[comp].cells[id].kind;
        let bound = plan.bound.get(&(comp, id));
        let is_known = match of {
            CellKind::Prop => plan.given.contains_key(&(comp, id)),
            CellKind::Computed(_) | CellKind::Let(_) => true,
            CellKind::Bound => bound.is_some(),
            CellKind::LastValue(of) => return self.cell(comp, *of, value, count),
            _ => false,
        };
        if !is_known {
            return self.add_loose(value);
        }
        let Some(choice) = self.source(Source::Cell(comp, id)) else {
            return;
        };
        match of {
            CellKind::Prop => {
                // An instance has it from one call, for all rounds of its loops.
                let given = plan.given.get(&(comp, id)).into_iter().flatten();
                for (case, (from, value)) in given.enumerate() {
                    self.within((choice, case as u32), true, |s| {
                        s.value(*from, value, count);
                    });
                }
            }
            CellKind::Computed(code) | CellKind::Let(code) => {
                self.within((choice, 0), true, |s| s.value(comp, &code.expr, count));
            }
            _ => {
                if let Some(value) = bound {
                    self.within((choice, 0), true, |s| s.value(comp, value, count));
                }
            }
        }
    }

    /// What a function gives: the value at its end, and those of each `return`.
    fn func(&mut self, comp: CompId, id: FuncId, count: Count) {
        let func = &self.plan.program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            return;
        };
        let Some(choice) = self.source(Source::Func(id)) else {
            return;
        };
        let comp = func.owner.map_or(comp, |(comp, _)| comp);
        let mut returns = Returns {
            search: self,
            comp,
            count,
            choice: (choice, 0),
        };
        returns.add(body);
        returns.expr(body);
    }

    /// The page. A route is shown without a call of its own.
    fn routes(&mut self) {
        let Some(choice) = self.source(Source::Routes) else {
            return;
        };
        let program = self.plan.program;
        let mut shown = HashSet::new();
        let routes = program.app.iter().flat_map(|app| &app.routes);
        for comp in routes.map(|route| &route.comp) {
            // Several addresses can lead to the same component.
            if shown.insert(*comp)
                && let Some(block) = program.comps[*comp].blocks.raw.first()
            {
                self.within((choice, comp.0), self.loops == 0, |s| {
                    s.views(*comp, &block.views, Count::Many);
                });
            }
        }
    }
}

/// The values that a function gives before its end.
struct Returns<'s, 'a, 'p> {
    search: &'s mut Search<'a, 'p>,
    comp: CompId,
    count: Count,
    /// That of the function, and how many values were found.
    choice: Choice,
}

impl Returns<'_, '_, '_> {
    fn add(&mut self, value: &Expr) {
        let (comp, count) = (self.comp, self.count);
        let is_common = self.search.loops == 0;
        self.search
            .within(self.choice, is_common, |s| s.value(comp, value, count));
        self.choice.1 += 1;
    }
}

impl Visitor for Returns<'_, '_, '_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Return(Some(value)) = &stmt.kind {
            self.add(value);
        }
        walk::walk_stmt(self, stmt);
    }
}
