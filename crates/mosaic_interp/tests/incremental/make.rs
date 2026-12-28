//! Random programs, whose views follow from the state that the outermost component is given.
//!
//! The app takes the first value of each state as a property, so that the same program can also be started in any state that it has reached.
//! Everything else that instances keep is a copy of something that follows from that state.

use mosaic_base::{BitSet, IndexVec, Span};
use mosaic_ir::builder::*;
use mosaic_ir::{
    BinaryOp, BlockId, CellId, CellKind, Code, CompId, CompKind, Const, Context, ContextId,
    Conversion, Event, Expr, ExprKind, FuncBody, FuncId, Implements, Local, LocalId, Pattern,
    PatternVar, Program, Provided, Service, ServiceId, Ty, TyId, TypeTable as T, View, Watch,
};

use crate::choices::Choices;
use crate::exprs::json;

/// The types of the program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Of {
    Int,
    Bool,
    Str,
    /// `List<int>`
    Ints,
    /// `int?`
    Maybe,
    Shape,
    /// `(int) -> int`
    Map,
    View,
    /// `(int) -> View`
    Shown,
    /// `() -> void`
    Action,
    /// `Load<int, never>`
    Load,
}

/// What can be compared and written down.
pub const DATA: [Of; 6] = [Of::Int, Of::Str, Of::Ints, Of::Bool, Of::Maybe, Of::Shape];

/// A program and how to start it.
pub struct Made {
    pub program: Program,
    pub app: CompId,
    /// The properties of the app that give the first value of each state.
    pub start: Vec<(CellId, Of)>,
}

pub struct Types {
    pub ints: TyId,
    pub maybe: TyId,
    pub shape: TyId,
    pub map: TyId,
    pub shown: TyId,
    pub action: TyId,
    pub load: TyId,
    pub extent: TyId,
    pub paint: TyId,
    pub pointer: TyId,
    pub maybe_str: TyId,
    task: TyId,
}

/// Functions that every program has.
pub struct Helpers {
    pub count: FuncId,
    pub total: FuncId,
    /// The first item.
    pub first: FuncId,
    /// With another item, unless there are many.
    pub with: FuncId,
    /// With the first item at the end.
    pub turned: FuncId,
    /// The numbers below one.
    pub upto: FuncId,
    pub shape: FuncId,
    pub quick: FuncId,
    pub slow: FuncId,
}

/// A component that others can use.
pub struct Comp {
    pub id: CompId,
    pub props: Vec<(Of, CellId)>,
    /// It has an event with a number.
    pub tells: bool,
    pub contexts: Vec<ContextId>,
    pub has_service: bool,
}

/// The names that code can use.
#[derive(Clone)]
pub struct Scope {
    pub comp: CompId,
    pub block: BlockId,
    pub cells: Vec<(Of, CellId)>,
    pub locals: Vec<(Of, LocalId)>,
    /// Pure functions of the component that take a number.
    pub methods: Vec<(Of, FuncId)>,
    pub states: Vec<(Of, CellId)>,
    pub has_service: bool,
    pub tells: bool,
    /// Some of the names have no value yet when the states get their first ones.
    pub has_late: bool,
}

pub struct Make<'a> {
    pub c: &'a mut Choices,
    pub b: Builder,
    pub t: Types,
    pub helpers: Helpers,
    /// Of the function or code that is being made.
    pub locals: IndexVec<LocalId, Local>,
    pub comps: Vec<Comp>,
    pub contexts: Vec<(Of, ContextId)>,
    pub shared: ServiceId,
    /// Implementations of the service that can be provided anywhere, with their property.
    pub others: Vec<(CompId, CellId)>,
    /// How much may still be made.
    pub fuel: usize,
    names: usize,
    copies: bool,
}

/// Makes a program. Without `copies`, all state is that of the outermost component and the service.
pub fn program(c: &mut Choices, copies: bool) -> Made {
    let mut b = Builder::new();
    let t = types(&mut b);
    let clock = clock(&mut b);
    let helpers = helpers(&mut b, &t, clock);
    let mut make = Make {
        c,
        b,
        t,
        helpers,
        locals: IndexVec::new(),
        comps: Vec::new(),
        contexts: Vec::new(),
        shared: ServiceId(0),
        others: Vec::new(),
        fuel: 0,
        names: 0,
        copies,
    };
    make.whole()
}

fn types(b: &mut Builder) -> Types {
    let ints = b.list(T::INT);
    let shape = b.enumeration(
        "Shape",
        &[],
        &[
            ("dot", &[]),
            ("line", &[T::INT]),
            ("pair", &[T::INT, T::STR]),
        ],
    );
    let load = b.enumeration(
        "Load",
        &[],
        &[
            ("loading", &[]),
            ("failed", &[T::NEVER]),
            ("ready", &[T::INT]),
        ],
    );
    let extent = b.enumeration(
        "Extent",
        &[],
        &[
            ("auto", &[]),
            ("hug", &[]),
            ("weight", &[T::FR]),
            ("length", &[T::PX]),
            ("part", &[T::RATIO]),
        ],
    );
    let paint = b.enumeration("Paint", &[], &[("solid", &[T::COLOR])]);
    let pointer = b.strukt("Pointer", &[], &[]);
    Types {
        ints,
        maybe: b.optional(T::INT),
        shape: b.enum_ty(shape),
        map: b.func_ty(&[T::INT], T::INT),
        shown: b.func_ty(&[T::INT], T::VIEW),
        action: b.func_ty(&[], T::VOID),
        load: b.enum_ty(load),
        extent: b.enum_ty(extent),
        paint: b.enum_ty(paint),
        pointer: b.struct_ty(pointer),
        maybe_str: b.optional(T::STR),
        task: b.ty(Ty::Task(T::INT)),
    }
}

fn clock(b: &mut Builder) -> ServiceId {
    let name = "clock.sleep";
    let interface = b.declare(name, &[("time", T::DURATION)], T::VOID);
    let comp = b.component("clock");
    let sleep = b.intrinsic(name, &[("time", T::DURATION)], T::VOID);
    for func in [interface, sleep] {
        b.program.funcs[func].is_async = true;
    }
    b.program.funcs[sleep].owner = Some((comp, BlockId(0)));
    let service = b.program.services.push(Service {
        name: "clock".into(),
        span: Span::default(),
        is_library: true,
        methods: vec![interface],
        cells: Vec::new(),
        default: Some(comp),
    });
    b.program.comps[comp].kind = CompKind::Service;
    b.program.comps[comp].implements = Some(Implements {
        service,
        methods: vec![sleep],
        cells: Vec::new(),
    });
    service
}

/// Keeps numbers small.
pub fn small(e: Expr) -> Expr {
    binary(BinaryOp::Rem, e, int(10))
}

fn helpers(b: &mut Builder, t: &Types, clock: ServiceId) -> Helpers {
    let ints = t.ints;
    let list = |items: Vec<Expr>| make(ExprKind::List(items), ints);
    let count = b.intrinsic("list.count", &[("self", ints)], T::INT);
    let get = b.intrinsic("list.get", &[("self", ints), ("index", T::INT)], t.maybe);
    let concat = b.intrinsic("list.concat", &[("self", ints), ("other", ints)], ints);
    let slice = b.intrinsic(
        "list.slice",
        &[("self", ints), ("start", T::INT), ("end", T::INT)],
        ints,
    );
    let total = b.func("total", &[("xs", ints)], T::INT, |f| {
        let (sum, start) = f.var("sum", int(0));
        let x = f.name("x", T::INT);
        let add = assign(sum, small(add(f.get(sum), f.get(x))));
        let each = for_each(x, f.param(0), vec![add]);
        block(vec![start, each], f.get(sum))
    });
    let first = b.func("first", &[("xs", ints)], t.maybe, |f| {
        f.call(get, vec![f.param(0), int(0)])
    });
    let with = b.func("with", &[("xs", ints), ("x", T::INT)], ints, |f| {
        if_else(
            lt(f.call(count, vec![f.param(0)]), int(5)),
            f.call(concat, vec![f.param(0), list(vec![f.param(1)])]),
            list(Vec::new()),
        )
    });
    let turned = b.func("turned", &[("xs", ints)], ints, |f| {
        let rest = f.call(slice, vec![f.param(0), int(1), int(100)]);
        let start = f.call(slice, vec![f.param(0), int(0), int(1)]);
        f.call(concat, vec![rest, start])
    });
    let upto = b.func("upto", &[("n", T::INT)], ints, |f| {
        let (all, start) = f.var("all", list(Vec::new()));
        let i = f.name("i", T::INT);
        let one = f.call(concat, vec![f.get(all), list(vec![f.get(i)])]);
        let each = for_range(i, int(0), f.param(0), vec![assign(all, one)]);
        block(vec![start, each], f.get(all))
    });
    let shape_ty = t.shape;
    let shape = b.func("shape", &[("n", T::INT)], shape_ty, |f| {
        let case = |case, parts| make(ExprKind::Variant(case, parts), shape_ty);
        let kind = |k| eq(binary(BinaryOp::Rem, f.param(0), int(3)), int(k));
        let text = convert(Conversion::ToString, f.param(0), T::STR);
        if_else(
            kind(0),
            case(0, vec![]),
            if_else(
                kind(1),
                case(1, vec![f.param(0)]),
                case(2, vec![f.param(0), text]),
            ),
        )
    });
    let quick = b.func("quick", &[("n", T::INT)], T::INT, |f| {
        small(add(f.param(0), int(1)))
    });
    let nothing = b.ty(Ty::Task(T::VOID));
    let slow = b.func("slow", &[("n", T::INT)], T::INT, |f| {
        let time = if_else(
            lt(f.param(0), int(5)),
            make(ExprKind::Const(Const::Float(30.0)), T::DURATION),
            make(ExprKind::Const(Const::Float(50.0)), T::DURATION),
        );
        let sleep = make(ExprKind::CallService(clock, 0, vec![time]), nothing);
        let wait = make(ExprKind::Await(Box::new(sleep)), T::VOID);
        block(vec![discard(wait)], small(add(f.param(0), int(2))))
    });
    for func in [quick, slow] {
        b.program.funcs[func].is_async = true;
    }
    Helpers {
        count,
        total,
        first,
        with,
        turned,
        upto,
        shape,
        quick,
        slow,
    }
}

impl Scope {
    pub fn new(comp: CompId) -> Self {
        Self {
            comp,
            block: BlockId(0),
            cells: Vec::new(),
            locals: Vec::new(),
            methods: Vec::new(),
            states: Vec::new(),
            has_service: false,
            tells: false,
            has_late: false,
        }
    }

    /// Without what reads cells that the text of an `async computed` doesn't name. A change of those starts nothing.
    fn seen(&self) -> Self {
        let mut seen = self.clone();
        seen.has_service = false;
        seen.methods.clear();
        seen.cells.retain(|(of, _)| *of != Of::Map);
        seen
    }

    /// The names in a block inside.
    pub fn inside(&self, block: BlockId, bound: &[(Of, CellId)]) -> Self {
        let mut inner = self.clone();
        inner.block = block;
        inner.cells.extend(bound);
        inner
    }
}

impl Make<'_> {
    pub fn ty(&self, of: Of) -> TyId {
        match of {
            Of::Int => T::INT,
            Of::Bool => T::BOOL,
            Of::Str => T::STR,
            Of::Ints => self.t.ints,
            Of::Maybe => self.t.maybe,
            Of::Shape => self.t.shape,
            Of::Map => self.t.map,
            Of::View => T::VIEW,
            Of::Shown => self.t.shown,
            Of::Action => self.t.action,
            Of::Load => self.t.load,
        }
    }

    pub fn name(&mut self, start: &str) -> String {
        self.names += 1;
        format!("{start}{}", self.names)
    }

    /// Code of its own.
    pub fn code(&mut self, f: impl FnOnce(&mut Self) -> Expr) -> Code {
        let outer = std::mem::take(&mut self.locals);
        let expr = f(self);
        Code {
            expr,
            locals: std::mem::replace(&mut self.locals, outer),
            deps: BitSet::new(),
            needs_size: false,
        }
    }

    pub fn local(&mut self, ty: TyId, mutable: bool) -> LocalId {
        let name = self.name("v");
        self.locals.push(Local {
            name: name.as_str().into(),
            ty,
            mutable,
            span: Span::default(),
        })
    }

    /// A function in the instance. It is given what `captured` are, then its parameters.
    pub fn func(
        &mut self,
        s: &Scope,
        captured: &[(Of, LocalId)],
        params: &[TyId],
        ret: TyId,
        body: impl FnOnce(&mut Self, &Scope, &[LocalId]) -> Expr,
    ) -> FuncId {
        let outer = std::mem::take(&mut self.locals);
        let mut inner = s.clone();
        inner.locals.clear();
        for (of, _) in captured {
            let ty = self.ty(*of);
            let local = self.local(ty, false);
            inner.locals.push((*of, local));
        }
        let given: Vec<LocalId> = params.iter().map(|ty| self.local(*ty, false)).collect();
        for (ty, local) in params.iter().zip(&given) {
            if *ty == T::INT {
                inner.locals.push((Of::Int, *local));
            }
        }
        let body = body(self, &inner, &given);
        let name = self.name("f");
        let id = self.b.declare(&name, &[], ret);
        let locals = std::mem::replace(&mut self.locals, outer);
        let func = &mut self.b.program.funcs[id];
        func.locals = locals;
        func.captures = captured.len() as u32;
        func.params = params.len() as u32;
        func.defaults = vec![None; params.len()];
        func.owner = Some((s.comp, s.block));
        func.body = FuncBody::Expr(body);
        id
    }

    pub fn call(&self, func: FuncId, args: Vec<Expr>) -> Expr {
        let ret = self.b.program.funcs[func].ret;
        make(ExprKind::Call(func, Vec::new(), args), ret)
    }

    // Declarations

    fn whole(&mut self) -> Made {
        self.contexts();
        self.shared = self.service();
        for _ in 0..self.c.below(4) {
            self.fuel = 6;
            self.component();
        }
        self.fuel = 14;
        self.app()
    }

    fn contexts(&mut self) {
        for of in [Of::Int, Of::Map] {
            let default = self.code(|make| make.plain(of));
            let (name, ty) = (self.name("context"), self.ty(of));
            let context = self.b.program.contexts.push(Context {
                name: name.as_str().into(),
                ty,
                default,
                span: Span::default(),
            });
            self.contexts.push((of, context));
        }
    }

    /// The service with its implementations. The first one has state, and is only provided once.
    fn service(&mut self) -> ServiceId {
        let ints = self.t.ints;
        let id = self.b.program.services.next_id();
        let methods = vec![
            self.b.declare("shared.get", &[("n", T::INT)], T::INT),
            self.b.declare("shared.add", &[("n", T::INT)], T::VOID),
        ];
        self.b.program.services.push(Service {
            name: "shared".into(),
            span: Span::default(),
            is_library: false,
            methods,
            cells: vec![
                ("count".into(), T::INT),
                ("items".into(), ints),
                ("double".into(), T::INT),
            ],
            default: None,
        });
        let twice = |cell_: CellId| {
            CellKind::Computed(Code::constant(small(add(
                cell(cell_, T::INT),
                cell(cell_, T::INT),
            ))))
        };

        let store = self.implementation(id, "Store");
        let start = [
            self.b.prop(store, "start", T::INT, None),
            self.b.prop(store, "first", ints, None),
        ];
        let count = self.b.state(store, "count", cell(start[0], T::INT));
        let items = self.b.state(store, "items", cell(start[1], ints));
        let double = self.b.cell(store, "double", T::INT, twice(count));
        let n = [("n", T::INT)];
        let get = self
            .b
            .method(store, BlockId(0), "Store.get", &n, T::INT, |f| {
                small(add(f.param(0), cell(count, T::INT)))
            });
        let with = self.helpers.with;
        let add_ = self
            .b
            .method(store, BlockId(0), "Store.add", &n, T::VOID, |f| {
                steps(vec![
                    assign_cell(count, small(add(cell(count, T::INT), f.param(0)))),
                    assign_cell(items, f.call(with, vec![cell(items, ints), f.param(0)])),
                ])
            });
        self.implements(store, id, vec![get, add_], vec![count, items, double]);

        let shift = self.implementation(id, "Shift");
        let by = self.b.prop(shift, "by", T::INT, None);
        self.b.program.comps[shift].consumes.push(id);
        let outer = self
            .b
            .cell(shift, "outer_count", T::INT, CellKind::Service(id, 0));
        let items = self
            .b
            .cell(shift, "outer_items", ints, CellKind::Service(id, 1));
        // Its function reads what is provided where it is provided itself.
        let context = CellKind::Context(self.contexts[0].1);
        let around = self.b.cell(shift, "around", T::INT, context);
        let sum = small(add(cell(outer, T::INT), cell(by, T::INT)));
        let count = self.b.cell(
            shift,
            "count",
            T::INT,
            CellKind::Computed(Code::constant(sum)),
        );
        let double = self.b.cell(shift, "double", T::INT, twice(count));
        let get = self
            .b
            .method(shift, BlockId(0), "Shift.get", &n, T::INT, |f| {
                let n = small(add(f.param(0), cell(by, T::INT)));
                let given = make(ExprKind::CallService(id, 0, vec![n]), T::INT);
                small(add(given, cell(around, T::INT)))
            });
        let add_ = self
            .b
            .method(shift, BlockId(0), "Shift.add", &n, T::VOID, |f| {
                let call = ExprKind::CallService(id, 1, vec![f.param(0)]);
                steps(vec![discard(make(call, T::VOID))])
            });
        self.implements(shift, id, vec![get, add_], vec![count, items, double]);

        let fixed = self.implementation(id, "Fixed");
        let at = self.b.prop(fixed, "at", T::INT, Some(int(0)));
        let count = self.b.cell(
            fixed,
            "count",
            T::INT,
            CellKind::Computed(Code::constant(cell(at, T::INT))),
        );
        let upto = self.helpers.upto;
        let all = self.call(upto, vec![cell(at, T::INT)]);
        let items = self.b.cell(
            fixed,
            "items",
            ints,
            CellKind::Computed(Code::constant(all)),
        );
        let double = self.b.cell(fixed, "double", T::INT, twice(count));
        let get = self
            .b
            .method(fixed, BlockId(0), "Fixed.get", &n, T::INT, |f| {
                small(mul(f.param(0), cell(at, T::INT)))
            });
        let add_ = self
            .b
            .method(fixed, BlockId(0), "Fixed.add", &n, T::VOID, |_| {
                steps(Vec::new())
            });
        self.implements(fixed, id, vec![get, add_], vec![count, items, double]);
        self.b.program.services[id].default = Some(fixed);
        self.others = vec![(shift, by), (fixed, at)];
        id
    }

    fn implementation(&mut self, _of: ServiceId, name: &str) -> CompId {
        let comp = self.b.component(name);
        self.b.program.comps[comp].kind = CompKind::Service;
        comp
    }

    fn implements(
        &mut self,
        comp: CompId,
        service: ServiceId,
        methods: Vec<FuncId>,
        cells: Vec<CellId>,
    ) {
        self.b.program.comps[comp].implements = Some(Implements {
            service,
            methods,
            cells,
        });
    }

    /// A component that the ones made after it can use.
    fn component(&mut self) {
        let name = self.name("Part");
        let id = self.b.component(&name);
        let mut s = Scope::new(id);
        let mut props = Vec::new();
        const KINDS: [Of; 11] = [
            Of::Int,
            Of::View,
            Of::Map,
            Of::Str,
            Of::Ints,
            Of::Action,
            Of::Shown,
            Of::Int,
            Of::Maybe,
            Of::Shape,
            Of::Bool,
        ];
        for _ in 0..1 + self.c.below(3) {
            let of = KINDS[self.c.below(KINDS.len())];
            let name = self.name("prop");
            let ty = self.ty(of);
            let cell = self.b.prop(id, &name, ty, None);
            props.push((of, cell));
            s.cells.push((of, cell));
        }
        if self.c.once_in(2) {
            self.b.program.comps[id].events.push(Event {
                name: "tell".into(),
                params: vec![("n".into(), T::INT)],
                optional: true,
                span: Span::default(),
            });
            s.tells = true;
        }
        if self.c.once_in(2) {
            self.consume(&mut s);
            if self.c.once_in(2) {
                self.asked(&mut s);
            }
        }
        let mut contexts = Vec::new();
        for at in 0..self.contexts.len() {
            if self.c.once_in(2) {
                let (of, context) = self.contexts[at];
                contexts.push(context);
                let ty = self.ty(of);
                let name = self.name("consumed");
                let cell = self.b.cell(id, &name, ty, CellKind::Context(context));
                s.cells.push((of, cell));
            }
        }
        self.members(&mut s);
        self.width(&mut s);
        self.root(&mut s);
        self.comps.push(Comp {
            id,
            props,
            tells: s.tells,
            contexts,
            has_service: s.has_service,
        });
    }

    fn consume(&mut self, s: &mut Scope) {
        self.b.program.comps[s.comp].consumes.push(self.shared);
        for (at, of) in [Of::Int, Of::Ints, Of::Int].into_iter().enumerate() {
            let name = self.name("shared");
            let kind = CellKind::Service(self.shared, at as u32);
            let ty = self.ty(of);
            let cell = self.b.cell(s.comp, &name, ty, kind);
            s.cells.push((of, cell));
        }
        s.has_service = true;
    }

    /// The answer of a function of the service, as a computed value.
    fn asked(&mut self, s: &mut Scope) {
        let value = self.code(|make| {
            let n = make.expr(Of::Int, s, 1);
            mosaic_ir::builder::make(ExprKind::CallService(make.shared, 0, vec![n]), T::INT)
        });
        let name = self.name("asked");
        let kind = CellKind::Computed(value);
        let cell = self.b.cell(s.comp, &name, T::INT, kind);
        s.cells.push((Of::Int, cell));
    }

    /// Computed values, functions, copies that a `watch` keeps up to date, and what is loaded.
    fn members(&mut self, s: &mut Scope) {
        for _ in 0..self.c.below(5) {
            match self.c.below(6) {
                0 | 1 => {
                    let of = match self.c.below(DATA.len() + 1) {
                        at if at < DATA.len() => DATA[at],
                        _ => Of::Map,
                    };
                    self.computed(of, s);
                }
                2 | 3 => {
                    let of = [Of::Int, Of::Bool, Of::Str, Of::Ints, Of::Maybe, Of::View]
                        [self.c.below(6)];
                    let ret = self.ty(of);
                    let func = self.func(s, &[], &[T::INT], ret, |make, s, _| make.expr(of, s, 2));
                    s.methods.push((of, func));
                }
                4 if self.copies && !s.has_late => self.copy(s),
                _ => self.load(s),
            }
        }
    }

    pub fn computed(&mut self, of: Of, s: &mut Scope) {
        let value = self.code(|make| make.expr(of, s, 2));
        let name = self.name("computed");
        let ty = self.ty(of);
        let cell = self.b.cell(s.comp, &name, ty, CellKind::Computed(value));
        s.cells.push((of, cell));
    }

    /// A state that always has the value of something else at the end of a turn.
    fn copy(&mut self, s: &mut Scope) {
        let of = DATA[self.c.below(DATA.len())];
        let value = self.code(|make| make.expr(of, s, 2));
        let name = self.name("copy");
        let ty = self.ty(of);
        let kind = CellKind::State(value.clone());
        let state = self.b.cell(s.comp, &name, ty, kind);
        let name = self.name("watch");
        let func = self.b.declare(&name, &[], T::VOID);
        let f = &mut self.b.program.funcs[func];
        f.owner = Some((s.comp, BlockId(0)));
        f.is_async = true;
        f.locals = value.locals.clone();
        f.body = FuncBody::Expr(steps(vec![assign_cell(state, value.expr.clone())]));
        self.b.program.comps[s.comp]
            .watches
            .push(Watch { value, func });
        s.cells.push((of, state));
    }

    fn load(&mut self, s: &mut Scope) {
        s.has_late = true;
        let func = [self.helpers.quick, self.helpers.slow][self.c.below(2)];
        let task = self.t.task;
        if self.c.once_in(2) {
            self.computed(Of::Int, s);
        }
        let seen = s.seen();
        let call = self.code(|build| {
            let n = build.expr(Of::Int, &seen, 2);
            make(ExprKind::Call(func, vec![], vec![n]), task)
        });
        let kind = CellKind::Async {
            call,
            fallible: false,
            text: None,
        };
        let name = self.name("load");
        let load = self.b.cell(s.comp, &name, self.t.load, kind);
        let last = CellKind::LastValue(load);
        let last = self
            .b
            .cell(s.comp, &format!("{name}.value"), self.t.maybe, last);
        s.cells.extend([(Of::Load, load), (Of::Maybe, last)]);
    }

    /// Something that depends on the size of the instance.
    fn width(&mut self, s: &mut Scope) {
        if !self.c.once_in(4) {
            return;
        }
        let comp = s.comp;
        let width = self.b.cell(comp, "self.width", T::PX, CellKind::SelfWidth);
        let most = [150.0, 250.0, 450.0][self.c.below(3)];
        let is_small = lt(cell(width, T::PX), px(most));
        let kind = CellKind::Computed(Code::constant(is_small));
        let is_small = self.b.cell(comp, "is_small", T::BOOL, kind);
        s.cells.push((Of::Bool, is_small));
        if self.c.once_in(3) {
            self.load(s);
        }
    }

    fn app(&mut self) -> Made {
        let kinds = [Of::Int, Of::Ints, Of::Str, Of::Maybe, Of::Bool, Of::Int];
        let count = 2 + self.c.below(kinds.len() - 1);
        let kinds = &kinds[..count];
        let main = self.b.component("Main");
        let mut s = Scope::new(main);
        let given: Vec<(Of, CellId)> = kinds
            .iter()
            .enumerate()
            .map(|(at, of)| {
                let ty = self.ty(*of);
                (*of, self.b.prop(main, &format!("start{at}"), ty, None))
            })
            .collect();
        for (at, (of, start)) in given.iter().enumerate() {
            let start = cell(*start, self.ty(*of));
            let state = self.b.state(main, &format!("state{at}"), start);
            s.states.push((*of, state));
            s.cells.push((*of, state));
        }
        self.consume(&mut s);
        let service: Vec<CellId> = s.cells[s.cells.len() - 3..]
            .iter()
            .map(|(_, cell)| *cell)
            .collect();
        self.members(&mut s);
        self.width(&mut s);
        // All state, for the test.
        let mut parts = Vec::new();
        let shown = s.states.iter().map(|(of, state)| (*of, *state));
        let shown = shown.chain([(Of::Int, service[0]), (Of::Ints, service[1])]);
        for (of, state) in shown.collect::<Vec<_>>() {
            parts.push(json(cell(state, self.ty(of))));
            parts.push(string("|"));
        }
        let all = make(ExprKind::Concat(parts), T::STR);
        self.main(&mut s, all);

        let app = self.b.component("App");
        let kinds = kinds.iter().copied().chain([Of::Int, Of::Ints]);
        let start: Vec<(CellId, Of)> = kinds
            .enumerate()
            .map(|(at, of)| {
                let ty = self.ty(of);
                (self.b.prop(app, &format!("p{at}"), ty, None), of)
            })
            .collect();
        let pass = |make_: &Self, (own, of): (CellId, Of)| cell(own, make_.ty(of));
        let (own, of_store) = start.split_at(given.len());
        let props = given
            .iter()
            .zip(own)
            .map(|((_, prop), own)| (*prop, pass(self, *own)));
        let usage = instance(main, props.collect());
        let inside = self.b.block(app, BlockId(0));
        self.b.view(app, inside, View::Comp(Box::new(usage)));
        let store = self.b.program.comps.iter_enumerated();
        let (store, decl) = store
            .into_iter()
            .find(|(_, comp)| comp.name.as_str() == "Store")
            .expect("it was made first");
        let props: Vec<CellId> = decl.props.iter().map(|prop| prop.cell).collect();
        let props = props
            .into_iter()
            .zip(of_store)
            .map(|(prop, own)| (prop, Code::constant(pass(self, *own))));
        let value = Provided {
            comp: store,
            props: props.collect(),
        };
        let provide = View::ProvideService {
            service: self.shared,
            value,
            body: inside,
        };
        self.b.view(app, BlockId(0), provide);
        let program = std::mem::take(&mut self.b).finish();
        Made {
            program,
            app,
            start,
        }
    }

    /// A pattern for a view, whose names are cells of a block.
    pub fn bind(&mut self, of: Of, s: &Scope, block: BlockId, kind: CellKind) -> (Pattern, CellId) {
        let name = self.name("item");
        let ty = self.ty(of);
        let cell = self.b.block_cell(s.comp, block, &name, ty, kind);
        (Pattern::Bind(PatternVar::Cell(cell)), cell)
    }
}
