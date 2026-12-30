//! Tests as native code: what a program needs besides its components to run its `test` blocks.
//!
//! Each `render C(…) with { … }` becomes a component of its own, which has the values as properties, provides the contexts, and hears the
//! events. What a test has after `with` becomes one too. So nothing in the rest of the generator has to know of tests. Services stay outside of
//! this: those given in a test see each other, and are removed after all windows, so the core finds them by the [`Level`] of a window.

use mosaic_base::{BitSet, Idx, IndexVec, Span, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    Block, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Component, ContextId,
    Conversion, Expr, ExprKind, Func, FuncBody, FuncId, Handler, HandlerEvent, Local, LocalId,
    OpaqueId, Place, PlaceRoot, Program, Prop, Render, ServiceId, Stmt, StmtKind, Ty, TyId,
    TypeTable, View, effects, intrinsics,
};

use crate::maps::HashMap;

/// The services that a test program has in place of those of the system.
const STAND_INS: [(&str, &str); 2] = [("clock", "TestClock"), ("random", "TestRandom")];

/// Contexts that are facts about a window.
pub const FACTS: [&str; 6] = [
    "dark",
    "reduced_motion",
    "direction",
    "can_hover",
    "motion",
    "theme",
];

/// The tests of a program.
#[derive(Clone, Debug, Default)]
pub struct Tests {
    /// In the order of the source.
    pub all: Vec<Test>,
    /// What the components that were made for a `render` or a `with` give.
    pub levels: HashMap<CompId, Level>,
    /// For the functions that make a service which is given: its number.
    pub makers: HashMap<FuncId, ServiceId>,
    /// The service that tells the time, and the implementation that a test moves.
    pub clock: Option<(ServiceId, CompId)>,
}

/// A test.
#[derive(Clone, Debug)]
pub struct Test {
    /// Its name.
    pub name: String,
    /// The function without parameters that it is.
    pub func: FuncId,
    /// Where it is.
    pub span: Span,
    /// The function that evaluates what is after `with`: a `render` of a component that [`Level::is_around`].
    pub around: Option<FuncId>,
}

/// What a component gives that was made for a `render` or a `with`.
#[derive(Clone, Debug, Default)]
pub struct Level {
    /// The services after `with`.
    pub gives: Vec<Given>,
    /// The list of the events that were heard.
    pub events: Option<CellId>,
    /// There was a `with`: services that nobody gives are made once for it.
    pub is_own: bool,
    /// For all of a test, which has no views.
    pub is_around: bool,
}

/// A service that a component gives.
#[derive(Clone, Copy, Debug)]
pub struct Given {
    /// What it is an implementation of.
    pub service: ServiceId,
    /// The function of the component that makes it when it is first needed, or gives the one that is there.
    pub make: FuncId,
    /// It is there from the start, because the test has made it.
    pub is_there: bool,
}

/// Changes a program without type parameters so that its tests can be translated.
pub fn prepare(program: &mut Program) -> Tests {
    let mut tests = Tests::default();
    stand_in(program, &mut tests);
    let mut find = Find {
        program,
        views: HashMap::default(),
    };
    read::walk_program(&mut find, program);
    let views = find.views;
    let lists = event_lists(program);
    let mut funcs = std::mem::take(&mut program.funcs);
    let first_new = funcs.len();
    let mut maker = Maker {
        program,
        views: &views,
        lists: &lists,
        funcs: Vec::new(),
        first_new,
        tests: &mut tests,
    };
    for func in funcs.iter_mut() {
        if let FuncBody::Expr(body) = &mut func.body {
            maker.expr(body);
        }
    }
    for test in std::mem::take(&mut maker.program.tests) {
        maker.test(test);
    }
    for func in maker.funcs {
        funcs.push(func);
    }
    program.funcs = funcs;
    effects::compute(program);
    tests
}

/// Tests have a clock that they move, and random numbers that are the same every time.
fn stand_in(program: &mut Program, tests: &mut Tests) {
    for (service, comp) in STAND_INS {
        let named = program.library_service(service);
        let Some(id) = named.map(|(id, _)| id) else {
            continue;
        };
        let implements =
            |comp: &Component| comp.implements.as_ref().is_some_and(|i| i.service == id);
        let found = program
            .comps
            .iter()
            .position(|c| c.name == comp && implements(c));
        let Some(comp) = found.map(CompId::new) else {
            continue;
        };
        program.services[id].default = Some(comp);
        if service == "clock" {
            tests.clock = Some((id, comp));
        }
    }
}

/// Finds out which type of the library stands for what a component gives when it is rendered.
struct Find<'p> {
    program: &'p Program,
    views: HashMap<CompId, OpaqueId>,
}

impl Visitor for Find<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Convert(Conversion::Retag, of) = &e.kind
            && let Ty::Rendered(comp) = self.program.types.get(of.ty)
            && let Ty::Opaque(view) = self.program.types.get(e.ty)
        {
            self.views.insert(*comp, *view);
        }
        read::walk_expr(self, e);
    }
}

/// The type of `view.events` for each type of rendered components whose events somebody asks for.
fn event_lists(program: &Program) -> HashMap<OpaqueId, TyId> {
    let asks = program.funcs.iter().filter(|func| {
        matches!(&func.body, FuncBody::Intrinsic(name) if intrinsics::normalized(name.as_str()) == "testview.events")
    });
    asks.filter_map(
        |func| match program.types.get(func.locals[LocalId::new(0)].ty) {
            Ty::Opaque(view) => Some((*view, func.ret)),
            _ => None,
        },
    )
    .collect()
}

struct Maker<'a> {
    /// Without its functions.
    program: &'a mut Program,
    views: &'a HashMap<CompId, OpaqueId>,
    lists: &'a HashMap<OpaqueId, TyId>,
    funcs: Vec<Func>,
    first_new: usize,
    tests: &'a mut Tests,
}

impl VisitorMut for Maker<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        if let ExprKind::Render(render) = &mut e.kind {
            self.render(render, e.span);
            e.ty = self.program.types.intern(Ty::Rendered(render.comp));
        }
    }
}

/// A component that is being made.
struct NewComp {
    id: CompId,
    cells: IndexVec<CellId, Cell>,
    props: Vec<Prop>,
    level: Level,
    span: Span,
}

/// Contexts, each with the cell that has its value.
type Provided = Vec<(ContextId, CellId)>;

impl NewComp {
    fn new(id: CompId, span: Span) -> Self {
        Self {
            id,
            cells: IndexVec::new(),
            props: Vec::new(),
            level: Level::default(),
            span,
        }
    }

    /// Adds a property without a default.
    fn prop(&mut self, name: Symbol, ty: TyId) -> CellId {
        let cell = self.cells.push(Cell {
            name,
            ty,
            kind: CellKind::Prop,
            block: None,
            span: self.span,
        });
        self.props.push(Prop {
            cell,
            default: None,
        });
        cell
    }

    fn read(&self, cell: CellId) -> Expr {
        Expr::new(ExprKind::Cell(cell), self.cells[cell].ty, self.span)
    }

    fn value(&self, cell: CellId) -> Code {
        Code {
            deps: [cell.index()].into_iter().collect(),
            ..Code::constant(self.read(cell))
        }
    }
}

impl Maker<'_> {
    fn is_fact(&self, context: ContextId) -> bool {
        self.program.contexts[context].setting().is_some()
    }

    fn next(&self, span: Span) -> NewComp {
        NewComp::new(CompId::new(self.program.comps.len()), span)
    }

    /// Takes a service that is given. Its values become properties, which are added to `values`.
    fn service(
        &mut self,
        new: &mut NewComp,
        service: ServiceId,
        value: Expr,
        values: &mut Vec<(CellId, Expr)>,
    ) {
        let name = self.program.services[service].name;
        let ty = value.ty;
        let is_there = !matches!(value.kind, ExprKind::MakeService(..));
        let body = match value.kind {
            ExprKind::MakeService(comp, props) => {
                let mut own = Vec::new();
                for (of, value) in props {
                    let cell = self.program.comps[comp].cells[of].name;
                    let cell = new.prop(Symbol::new(&format!("{name}_{cell}")), value.ty);
                    own.push((of, new.read(cell)));
                    values.push((cell, value));
                }
                Expr::new(ExprKind::MakeService(comp, own), ty, value.span)
            }
            _ => {
                let cell = new.prop(name, ty);
                values.push((cell, value));
                new.read(cell)
            }
        };
        let owner = Some((new.id, BlockId::new(0)));
        let make = function(
            &format!("gives_{name}"),
            owner,
            &[],
            FuncBody::Expr(body),
            new.span,
        );
        let make = self.func(Func { ret: ty, ..make });
        self.tests.makers.insert(make, service);
        new.level.gives.push(Given {
            service,
            make,
            is_there,
        });
        new.level.is_own = true;
    }

    /// Takes the contexts. Facts stay as they are.
    fn contexts(
        &self,
        new: &mut NewComp,
        contexts: Vec<(ContextId, Expr)>,
        values: &mut Vec<(CellId, Expr)>,
    ) -> (Provided, Vec<(ContextId, Expr)>) {
        let (mut own, mut facts) = (Vec::new(), Vec::new());
        for (context, value) in contexts {
            new.level.is_own = true;
            if self.is_fact(context) {
                facts.push((context, value));
                continue;
            }
            let cell = new.prop(self.program.contexts[context].name, value.ty);
            own.push((context, cell));
            values.push((cell, value));
        }
        (own, facts)
    }

    /// Makes the component of a `render`, which then only has values and facts.
    fn render(&mut self, render: &mut Render, span: Span) {
        let shown = render.comp;
        let mut new = self.next(span);
        let mut values = Vec::new();
        let mut props = Vec::new();
        for (of, value) in std::mem::take(&mut render.props) {
            let cell = new.prop(self.program.comps[shown].cells[of].name, value.ty);
            props.push((of, new.value(cell)));
            values.push((cell, value));
        }
        for (service, value) in std::mem::take(&mut render.services) {
            self.service(&mut new, service, value, &mut values);
        }
        let contexts = std::mem::take(&mut render.contexts);
        let (contexts, facts) = self.contexts(&mut new, contexts, &mut values);
        render.contexts = facts;
        let list = self
            .views
            .get(&shown)
            .and_then(|view| self.lists.get(view))
            .copied();
        let handlers = list.map_or(Vec::new(), |list| self.hear(&mut new, shown, list));
        let usage = CompUse {
            comp: shown,
            type_args: Vec::new(),
            props,
            handlers,
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span,
        };
        let name = format!("Rendered{}", self.program.comps[shown].name);
        render.comp = self.component(new, &name, &contexts, Some(usage));
        render.props = values;
    }

    /// A list of the events of a component, and handlers that add to it.
    fn hear(&mut self, new: &mut NewComp, shown: CompId, list: TyId) -> Vec<Handler> {
        let Ty::List(item) = *self.program.types.get(list) else {
            return Vec::new();
        };
        let span = new.span;
        let events: Vec<Vec<TyId>> = (self.program.comps[shown].events.iter())
            .map(|event| event.params.iter().map(|(_, ty)| *ty).collect())
            .collect();
        if events.is_empty() {
            return Vec::new();
        }
        let empty = Expr::new(ExprKind::List(Vec::new()), list, span);
        let cell = new.cells.push(Cell {
            name: Symbol::new("events"),
            ty: list,
            kind: CellKind::State(Code::constant(empty)),
            block: None,
            span,
        });
        new.level.events = Some(cell);
        let push = function(
            "list.push",
            None,
            &[list, item],
            FuncBody::Intrinsic(Symbol::new("list.push")),
            span,
        );
        let push = self.func(Func {
            inout_self: true,
            ..push
        });
        let handler = |(number, params): (usize, Vec<TyId>)| {
            let args = params.iter().enumerate();
            let args = args.map(|(at, ty)| Expr::new(ExprKind::Local(LocalId::new(at)), *ty, span));
            let event = Expr::new(ExprKind::Variant(number as u32, args.collect()), item, span);
            let place = Place {
                root: PlaceRoot::Cell(cell),
                path: Vec::new(),
                ty: list,
            };
            let call = ExprKind::CallMut(push, Vec::new(), Box::new(place), vec![event]);
            let add = Stmt {
                kind: StmtKind::Expr(Expr::new(call, TypeTable::VOID, span)),
                span,
            };
            let body = Expr::new(ExprKind::Block(vec![add], None), TypeTable::VOID, span);
            let owner = Some((new.id, BlockId::new(0)));
            let func = function("hears", owner, &params, FuncBody::Expr(body), span);
            Handler {
                event: HandlerEvent::Comp(number as u32),
                func: self.func(func),
                span,
            }
        };
        events.into_iter().enumerate().map(handler).collect()
    }

    fn func(&mut self, func: Func) -> FuncId {
        self.funcs.push(func);
        FuncId::new(self.first_new + self.funcs.len() - 1)
    }

    /// Adds the component, with `shown` inside of the contexts.
    fn component(
        &mut self,
        new: NewComp,
        name: &str,
        contexts: &[(ContextId, CellId)],
        shown: Option<CompUse>,
    ) -> CompId {
        let mut blocks: IndexVec<BlockId, Block> = IndexVec::new();
        let count = contexts.len();
        for (at, inner) in contexts.iter().map(Some).chain([None]).enumerate() {
            let views = match inner {
                Some((context, cell)) => vec![View::ProvideContext {
                    context: *context,
                    value: new.value(*cell),
                    body: BlockId::new(at + 1),
                }],
                None => Vec::new(),
            };
            blocks.push(Block {
                parent: at.checked_sub(1).map(BlockId::new),
                params: Vec::new(),
                lets: Vec::new(),
                views,
            });
        }
        blocks[BlockId::new(count)]
            .views
            .extend(shown.map(|usage| View::Comp(Box::new(usage))));
        let gives = new
            .level
            .gives
            .iter()
            .map(|given| (Symbol::EMPTY, given.make))
            .collect();
        let id = self.program.comps.push(Component {
            name: Symbol::new(name),
            path: Symbol::new(&format!("test.{name}{}", self.program.comps.len())),
            kind: CompKind::View,
            shows: mosaic_ir::ViewKind::Flat,
            exported: false,
            generics: Vec::new(),
            cells: new.cells,
            props: new.props,
            events: Vec::new(),
            consumes: Vec::new(),
            funcs: gives,
            watches: Vec::new(),
            mounts: Vec::new(),
            page: Vec::new(),
            blocks,
            implements: None,
            specs: Vec::new(),
            pixel: None,
            uses_size: None,
            kept: BitSet::new(),
            span: new.span,
        });
        self.tests.levels.insert(id, new.level);
        id
    }

    /// The value of a `with` in code of its own: a call of a function when it has local variables.
    fn code(&mut self, code: Code) -> Expr {
        let Code { locals, expr, .. } = code;
        if locals.is_empty() {
            return expr;
        }
        let (ty, span) = (expr.ty, expr.span);
        let func = self.func(Func {
            ret: ty,
            locals,
            ..function("given", None, &[], FuncBody::Expr(expr), span)
        });
        Expr::new(ExprKind::Call(func, Vec::new(), Vec::new()), ty, span)
    }

    fn test(&mut self, test: mosaic_ir::Test) {
        let around = (!test.services.is_empty() || !test.contexts.is_empty()).then(|| {
            let mut new = self.next(test.span);
            new.level.is_around = true;
            let mut values = Vec::new();
            for (service, code) in test.services {
                // The values of a service are evaluated at the start, and the service is made when it is first needed.
                let value = match code.expr.kind {
                    ExprKind::MakeService(comp, props) => {
                        let mut own = Vec::new();
                        for (cell, expr) in props {
                            let code = Code {
                                locals: code.locals.clone(),
                                ..Code::constant(expr)
                            };
                            own.push((cell, self.code(code)));
                        }
                        Expr::new(
                            ExprKind::MakeService(comp, own),
                            code.expr.ty,
                            code.expr.span,
                        )
                    }
                    _ => self.code(code),
                };
                self.service(&mut new, service, value, &mut values);
            }
            let contexts = test
                .contexts
                .into_iter()
                .map(|(context, code)| (context, self.code(code)));
            let contexts = contexts.collect();
            let (contexts, facts) = self.contexts(&mut new, contexts, &mut values);
            let comp = self.component(new, "Around", &contexts, None);
            let render = Render {
                comp,
                props: values,
                services: Vec::new(),
                contexts: facts,
                size: None,
            };
            let ty = self.program.types.intern(Ty::Rendered(comp));
            let render = Expr::new(ExprKind::Render(Box::new(render)), ty, test.span);
            let stmt = Stmt {
                kind: StmtKind::Expr(render),
                span: test.span,
            };
            let body = Expr::new(
                ExprKind::Block(vec![stmt], None),
                TypeTable::VOID,
                test.span,
            );
            self.func(function(
                "around",
                None,
                &[],
                FuncBody::Expr(body),
                test.span,
            ))
        });
        self.tests.all.push(Test {
            name: test.name,
            func: test.func,
            span: test.span,
            around,
        });
    }
}

/// A function that gives nothing.
fn function(
    name: &str,
    owner: Option<(CompId, BlockId)>,
    params: &[TyId],
    body: FuncBody,
    span: Span,
) -> Func {
    let local = |ty: &TyId| Local {
        name: Symbol::EMPTY,
        ty: *ty,
        mutable: false,
        span,
    };
    Func {
        name: Symbol::new(name),
        span,
        owner,
        generics: Vec::new(),
        locals: params.iter().map(local).collect(),
        captures: 0,
        params: params.len() as u32,
        defaults: vec![None; params.len()],
        inout_self: false,
        ret: TypeTable::VOID,
        is_async: false,
        body,
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: false,
    }
}
