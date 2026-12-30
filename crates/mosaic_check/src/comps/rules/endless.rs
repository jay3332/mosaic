//! Components that always show themselves, directly or through others.

use std::collections::VecDeque;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, PatternVar,
    Program, ServiceId, Ty, View, ViewKind,
};

use super::walk::blocks_of;
use crate::checker::Checker;
use crate::comps::Sort;
use crate::hash::Map;

/// Something that shows views.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    Comp(CompId),
    /// A property that gets no value.
    Default(CompId, CellId),
    /// A `let`, a computed value, or a state with its first value.
    Cell(CompId, CellId),
    Func(FuncId),
}

/// What something shows in every case.
#[derive(Default)]
struct Shown {
    others: Vec<Step>,
    given: Given,
}

/// What comes from outside: properties of the component, and parameters of a function, where the copies that a function value
/// has of variables come first. Each has [`Step::is_apart`].
#[derive(Clone, Default)]
struct Given(Vec<(PatternVar, bool)>);

/// From something to what it shows.
#[derive(Clone, Copy)]
struct Step {
    to: usize,
    span: Span,
    /// There is another `router` around it than the one of the app.
    is_apart: bool,
}

/// Where code stands.
#[derive(Clone, Copy, Default)]
struct At {
    /// The component whose cells it can use.
    comp: Option<CompId>,
    /// The function whose variables it can use.
    func: Option<FuncId>,
    is_apart: bool,
}

struct Always<'p> {
    program: &'p Program,
    router: Option<ServiceId>,
    index: Map<Of, usize>,
    all: Vec<(Of, Shown)>,
    /// What was found again while it was being looked at. There is one in every circle.
    again: Vec<usize>,
    is_open: Vec<bool>,
}

impl Given {
    fn add(&mut self, var: PatternVar, is_apart: bool) {
        match self.0.iter_mut().find(|(known, _)| *known == var) {
            Some((_, known)) => *known &= is_apart,
            None => self.0.push((var, is_apart)),
        }
    }
}

impl Always<'_> {
    /// The number of something, whose steps are known then.
    fn of(&mut self, of: Of) -> usize {
        if let Some(i) = self.index.get(&of).copied() {
            if self.is_open[i] {
                self.again.push(i);
            }
            return i;
        }
        let i = self.all.len();
        self.index.insert(of, i);
        self.all.push((of, Shown::default()));
        self.is_open.push(true);
        self.all[i].1 = self.look(of);
        self.is_open[i] = false;
        i
    }

    fn look(&mut self, of: Of) -> Shown {
        let program = self.program;
        let mut shown = Shown::default();
        let member = |comp| At {
            comp: Some(comp),
            ..At::default()
        };
        match of {
            Of::Comp(id) => self.block(BlockId(0), member(id), &mut shown),
            Of::Default(id, cell) => {
                let prop = program.comps[id].props.iter().find(|p| p.cell == cell);
                if let Some(code) = prop.and_then(|p| p.default.as_ref()) {
                    self.code(code, member(id), &mut shown);
                }
            }
            Of::Cell(id, cell) => match &program.comps[id].cells[cell].kind {
                CellKind::Let(code) | CellKind::Computed(code) | CellKind::State(code) => {
                    self.code(code, member(id), &mut shown);
                }
                _ => {}
            },
            Of::Func(id) => {
                let func = &program.funcs[id];
                if let FuncBody::Expr(body) = &func.body {
                    let at = At {
                        comp: func.owner.map(|(comp, _)| comp),
                        func: Some(id),
                        is_apart: false,
                    };
                    self.value(body, at, &mut shown);
                }
            }
        }
        shown
    }

    fn block(&mut self, block: BlockId, at: At, shown: &mut Shown) {
        let block = at
            .comp
            .and_then(|id| self.program.comps[id].blocks.get(block));
        for view in block.into_iter().flat_map(|block| &block.views) {
            self.view(view, at, shown);
        }
    }

    fn view(&mut self, view: &View, at: At, shown: &mut Shown) {
        match view {
            View::Node(node) => (node.children.iter()).for_each(|view| self.view(view, at, shown)),
            View::Comp(usage) => self.usage(usage, at, shown),
            View::Slot { value, .. } => self.code(value, at, shown),
            _ => {
                let is_router = matches!(view, View::ProvideService { service, .. } if self.router == Some(*service));
                let is_apart = at.is_apart || is_router;
                blocks_of(view, &mut |block, is_certain| {
                    if is_certain {
                        self.block(block, At { is_apart, ..at }, shown);
                    }
                });
            }
        }
    }

    /// An instance, with what it always shows of the values of its properties.
    fn usage(&mut self, usage: &CompUse, at: At, shown: &mut Shown) {
        let i = self.step(Of::Comp(usage.comp), usage.span, at, shown);
        let mut given = self.all[i].1.given.clone();
        let mut next = 0;
        while let Some((var, is_apart)) = given.0.get(next).copied() {
            next += 1;
            let is_apart = at.is_apart || is_apart;
            let at = At { is_apart, ..at };
            let PatternVar::Cell(cell) = var else {
                continue;
            };
            if let Some((_, code)) = usage.props.iter().find(|(prop, _)| *prop == cell) {
                self.code(code, at, shown);
                continue;
            }
            let i = self.step(Of::Default(usage.comp, cell), usage.span, at, shown);
            for (var, is_other) in &self.all[i].1.given.0 {
                given.add(*var, is_apart || *is_other);
            }
        }
    }

    fn step(&mut self, of: Of, span: Span, at: At, shown: &mut Shown) -> usize {
        let to = self.of(of);
        shown.others.push(Step {
            to,
            span,
            is_apart: at.is_apart,
        });
        to
    }

    fn code(&mut self, code: &Code, at: At, shown: &mut Shown) {
        // Without variables of its own, it can use those of the function around it.
        let func = at.func.filter(|_| code.locals.is_empty());
        self.value(&code.expr, At { func, ..at }, shown);
    }

    /// A view, or a function that is called for one.
    fn value(&mut self, e: &Expr, at: At, shown: &mut Shown) {
        match &e.kind {
            ExprKind::ViewBlock(block) => self.block(*block, at, shown),
            ExprKind::MakeView(usage) => self.usage(usage, at, shown),
            ExprKind::Block(_, Some(value)) | ExprKind::CallValue(value, _) => {
                self.value(value, at, shown);
            }
            ExprKind::Call(func, _, values) | ExprKind::Closure(func, values) => {
                let i = self.step(Of::Func(*func), e.span, at, shown);
                for (var, is_apart) in self.all[i].1.given.clone().0 {
                    let is_apart = at.is_apart || is_apart;
                    match var {
                        PatternVar::Cell(_) => shown.given.add(var, is_apart),
                        PatternVar::Local(local) => {
                            if let Some(value) = values.get(local.0 as usize) {
                                self.value(value, At { is_apart, ..at }, shown);
                            }
                        }
                    }
                }
            }
            ExprKind::Cell(cell) => {
                let Some(comp) = at.comp else {
                    return;
                };
                if let CellKind::Prop = self.program.comps[comp].cells[*cell].kind {
                    shown.given.add(PatternVar::Cell(*cell), at.is_apart);
                    return;
                }
                let i = self.step(Of::Cell(comp, *cell), e.span, at, shown);
                for (var, is_apart) in &self.all[i].1.given.0 {
                    shown.given.add(*var, at.is_apart || *is_apart);
                }
            }
            ExprKind::Local(local) => {
                let func = at.func.map(|id| &self.program.funcs[id]);
                if func.is_some_and(|func| local.0 < func.captures + func.params) {
                    shown.given.add(PatternVar::Local(*local), at.is_apart);
                }
            }
            _ => {}
        }
    }

    /// The shortest ways to something, one for each that shows it.
    fn ways(&self, from: Vec<usize>, to: usize, with_apart: bool) -> Vec<Vec<Step>> {
        let mut before: Map<usize, Option<(usize, Step)>> = Map::default();
        before.extend(from.iter().map(|i| (*i, None)));
        let mut open = VecDeque::from(from);
        let mut found = Vec::new();
        while let Some(at) = open.pop_front() {
            let others = &self.all[at].1.others;
            let others = others.iter().filter(|step| with_apart || !step.is_apart);
            if let Some(last) = others.clone().find(|step| step.to == to) {
                let (mut start, mut way) = (at, vec![*last]);
                while let Some((earlier, step)) = before[&start] {
                    way.push(step);
                    start = earlier;
                }
                way.reverse();
                found.push(way);
            }
            for step in others {
                before.entry(step.to).or_insert_with(|| {
                    open.push_back(step.to);
                    Some((at, *step))
                });
            }
        }
        found
    }
}

impl Checker<'_> {
    pub(super) fn endless_views(&mut self) {
        let router = self.apps.router.map(|(router, _)| router);
        let program = &self.program;
        let mut always = Always {
            program,
            router: router.and_then(|id| program.comps[id].consumes.first().copied()),
            index: Map::default(),
            all: Vec::new(),
            again: Vec::new(),
            is_open: Vec::new(),
        };
        for (id, comp) in program.comps.iter_enumerated() {
            always.of(Of::Comp(id));
            for prop in comp.props.iter().filter(|p| p.default.is_some()) {
                let shows = match program.types.get(comp.cells[prop.cell].ty) {
                    Ty::Func { ret, .. } => *ret,
                    _ => comp.cells[prop.cell].ty,
                };
                if ViewKind::of(shows).is_some() {
                    always.of(Of::Default(id, prop.cell));
                }
            }
        }
        let mut problems = Vec::new();
        let mut is_told = vec![false; always.all.len()];
        for i in std::mem::take(&mut always.again) {
            if is_told[i] {
                continue;
            }
            let ways = always.ways(vec![i], i, true);
            let Some(way) = ways.into_iter().next() else {
                continue;
            };
            way.iter().for_each(|step| is_told[step.to] = true);
            let way = way.iter().map(|step| (always.all[step.to].0, step.span));
            problems.extend(self.endless(way.collect()));
        }
        if let (Some(router), Some(app)) = (router, &program.app) {
            let router = always.of(Of::Comp(router));
            let pages = app.routes.iter().map(|route| Of::Comp(route.comp));
            let pages = pages.map(|page| always.of(page)).collect();
            for way in always.ways(pages, router, false) {
                let way = way.iter().map(|step| (always.all[step.to].0, step.span));
                problems.extend(self.shown_by_route(way.collect()));
            }
        }
        problems.into_iter().for_each(|d| self.report(d));
    }

    /// The name that it has in messages. A value has none.
    fn name_of(&self, of: Of) -> Option<Symbol> {
        match of {
            Of::Comp(id) | Of::Default(id, _) => {
                let comp = &self.comps[id];
                (comp.sort != Sort::Made).then_some(comp.name)
            }
            Of::Func(id) => self.funcs[id].source.func().map(|_| self.func_name(id)),
            Of::Cell(..) => None,
        }
    }

    /// Something that comes back to itself. The last step leads to where the first one begins.
    fn endless(&self, mut way: Vec<(Of, Span)>) -> Option<Diagnostic> {
        way.retain(|(of, _)| self.name_of(*of).is_some());
        // It is told of a component if there is one that shows itself whatever it is given.
        let first = (0..way.len()).min_by_key(|i| match way[*i].0 {
            Of::Comp(id) => (0, id.0),
            Of::Default(id, _) => (1, id.0),
            Of::Func(id) => (2, id.0),
            Of::Cell(..) => (3, 0),
        })?;
        way.rotate_left(first + 1);
        let (start, _) = *way.last()?;
        let name = self.name_of(start)?;
        let without = match start {
            Of::Default(id, cell) => {
                let prop = self.program.comps[id].cells[cell].name;
                format!("without a value for `{prop}`, ")
            }
            _ => String::new(),
        };
        let message = format!("{without}`{name}` always shows itself, so this never ends");
        let problem = Diagnostic::error("component.endless", way[0].1, message);
        let problem = self.with_way(problem, name, &way);
        Some(problem.note("show it in an `if`, or in a `for` over what is left to show"))
    }

    /// A `Router` in the view of a route. As long as this is the route, it is what the `Router` shows.
    fn shown_by_route(&self, way: Vec<(Of, Span)>) -> Option<Diagnostic> {
        let (router, span) = *way.last()?;
        let name = self.name_of(router)?;
        let message = format!("`{name}` always shows itself, so this never ends");
        let problem = Diagnostic::error("component.endless", span, message);
        let problem = self.with_way(problem, name, &way);
        Some(problem.note(format!(
            "a `{name}` belongs to what a window shows, and not to what a `route` shows"
        )))
    }

    fn with_way(&self, problem: Diagnostic, start: Symbol, way: &[(Of, Span)]) -> Diagnostic {
        let names = way.iter().filter_map(|(of, _)| self.name_of(*of));
        let steps: Vec<String> = names.map(|name| format!("shows `{name}`")).collect();
        if steps.len() < 2 {
            return problem;
        }
        problem.note(format!("`{start}` {}", steps.join(", which ")))
    }
}
