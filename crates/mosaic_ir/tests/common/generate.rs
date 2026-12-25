//! Random programs that are always well typed and always end.

use mosaic_base::{BitSet, IndexVec, Span};
use mosaic_ir::{builder::*, visit::VisitorMut, *};

mod library;
mod statements;
mod views;

use library::{Std, library};

type T = TypeTable;

/// xorshift64*
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) % n as u64) as usize
    }
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    pub fn pick<'a, X>(&mut self, xs: &'a [X]) -> &'a X {
        &xs[self.below(xs.len())]
    }
}

/// A random program and what tests need to know about it.
pub struct Random {
    pub program: Program,
    /// Has cells, and runs `starts` when it is made.
    pub comp: CompId,
    /// Functions that can be called with values of their parameters' types.
    pub funcs: Vec<FuncId>,
    /// Functions without parameters, which are the mounts of `comp`.
    pub starts: Vec<FuncId>,
}

/// Types used in random programs.
struct Types {
    ints: TyId,
    maybe: TyId,
    pair: TyId,
    point: TyId,
    choice: TyId,
    change: TyId,
}

struct Scope {
    locals: IndexVec<LocalId, Local>,
    /// Locals that are set here, and whether they can be changed.
    visible: Vec<(LocalId, bool)>,
    /// Loops around that can be left or continued.
    loops: u32,
    ret: Option<TyId>,
    /// Can use the cells of the component.
    owned: bool,
    /// May have effects.
    effects: bool,
}

struct Gen {
    rng: Rng,
    b: Builder,
    t: Types,
    comp: CompId,
    /// The block that code is made for.
    block: BlockId,
    cells: Vec<(CellId, TyId, bool)>,
    globals: Vec<(GlobalId, TyId)>,
    /// Functions that can be called from here on.
    funcs: Vec<Callable>,
    std: Std,
    budget: i32,
}

#[derive(Clone)]
struct Callable {
    id: FuncId,
    params: Vec<TyId>,
    ret: TyId,
    owned: bool,
    effects: bool,
    /// Changes its first parameter.
    mutating: bool,
}

pub fn random(seed: u64) -> Random {
    let mut b = Builder::new();
    let ints = b.list(T::INT);
    let maybe = b.optional(T::INT);
    let pair = b.tuple(&[T::INT, T::FLOAT]);
    let point = b.strukt(
        "Point",
        &[],
        &[("x", T::INT), ("name", T::STR), ("items", ints)],
    );
    let point = b.struct_ty(point);
    let choice = b.enumeration(
        "Choice",
        &[],
        &[("a", &[]), ("b", &[T::INT]), ("c", &[T::BOOL, maybe])],
    );
    let choice = b.enum_ty(choice);
    let change = b.func_ty(&[T::INT], T::INT);
    let t = Types {
        ints,
        maybe,
        pair,
        point,
        choice,
        change,
    };
    let std = library(&mut b, &t);
    let comp = b.component("C");
    let mut g = Gen {
        rng: Rng::new(seed),
        b,
        t,
        comp,
        block: BlockId(0),
        cells: Vec::new(),
        globals: Vec::new(),
        funcs: Vec::new(),
        std,
        budget: 0,
    };
    g.library_calls();
    for i in 0..3 {
        let ty = g.data_type();
        let value = g.code(ty);
        let id = g.b.global(&format!("g{i}"), value.0);
        g.b.program.globals[id].value.locals = value.1;
        g.globals.push((id, ty));
    }
    for i in 0..4 {
        let ty = *g
            .rng
            .pick(&[T::INT, T::INT, T::BOOL, g.t.ints, g.t.point, g.t.maybe]);
        let value = g.constant(ty);
        let id = g.b.state(comp, &format!("s{i}"), value);
        g.cells.push((id, ty, true));
    }
    let mut starts = Vec::new();
    let mut funcs = Vec::new();
    let count = 3 + g.rng.below(5);
    for i in 0..count {
        let f = g.function(i);
        funcs.push(f);
        if i == 1 {
            let ty = *g.rng.pick(&[T::INT, T::STR]);
            let (expr, locals) = g.owned_code(ty);
            let code = Code {
                locals,
                expr,
                deps: BitSet::new(),
                needs_size: false,
            };
            let id = g.b.cell(comp, "computed", ty, CellKind::Computed(code));
            g.cells.push((id, ty, false));
        }
    }
    for f in &funcs {
        let start = g.start(*f);
        g.b.program.funcs[start].is_async = true;
        g.b.program.comps[comp].mounts.push(start);
        starts.push(start);
    }
    g.views_of_all();
    let mut program = g.b.finish();
    mark(&mut program);
    Random {
        program,
        comp,
        funcs,
        starts,
    }
}

fn steps_with_return(mut stmts: Vec<Stmt>, value: Expr) -> Expr {
    stmts.push(ret(value));
    make(ExprKind::Block(stmts, None), T::NEVER)
}

/// Gives every expression and statement a place of its own, so that tests can tell which one stopped the program.
fn mark(program: &mut Program) {
    struct Mark(u32);
    impl Mark {
        fn next(&mut self) -> Span {
            self.0 += 1;
            Span {
                start: self.0,
                end: self.0 + 1,
                ..Span::default()
            }
        }
    }
    impl VisitorMut for Mark {
        fn expr(&mut self, e: &mut Expr) {
            e.span = self.next();
            visit::write::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &mut Stmt) {
            s.span = self.next();
            visit::write::walk_stmt(self, s);
        }
    }
    visit::write::walk_program(&mut Mark(0), program);
}

impl Gen {
    fn data_type(&mut self) -> TyId {
        let t = &self.t;
        *self.rng.pick(&[
            T::INT,
            T::INT,
            T::INT,
            T::UINT8,
            T::FLOAT,
            T::BOOL,
            T::BOOL,
            T::STR,
            t.ints,
            t.maybe,
            t.pair,
            t.point,
            t.choice,
        ])
    }

    /// A pure expression without parameters or cells.
    fn code(&mut self, ty: TyId) -> (Expr, IndexVec<LocalId, Local>) {
        self.budget = 25;
        let mut scope = Scope {
            locals: IndexVec::new(),
            visible: vec![],
            loops: 0,
            ret: None,
            owned: false,
            effects: false,
        };
        let e = self.expr(ty, 3, &mut scope);
        (e, scope.locals)
    }

    fn owned_code(&mut self, ty: TyId) -> (Expr, IndexVec<LocalId, Local>) {
        self.budget = 25;
        let mut scope = Scope {
            locals: IndexVec::new(),
            visible: vec![],
            loops: 0,
            ret: None,
            owned: true,
            effects: false,
        };
        let e = self.expr(ty, 3, &mut scope);
        (e, scope.locals)
    }

    fn function(&mut self, i: usize) -> FuncId {
        let count = self.rng.below(4);
        let mut params: Vec<TyId> = (0..count).map(|_| self.data_type()).collect();
        let mut ret = self.data_type();
        let mutating = self.rng.chance(20);
        if mutating {
            params.insert(0, *self.rng.pick(&[self.t.ints, self.t.point, T::INT]));
            if self.rng.chance(50) {
                ret = T::VOID;
            }
        }
        let (owned, effects) = (self.rng.chance(50), self.rng.chance(60));
        let named: Vec<(&str, TyId)> = params.iter().map(|ty| ("p", *ty)).collect();
        let id = if owned {
            let comp = self.comp;
            self.b
                .method(comp, BlockId(0), &format!("f{i}"), &named, ret, |_| {
                    steps(vec![])
                })
        } else {
            self.b.declare(&format!("f{i}"), &named, ret)
        };
        self.b.program.funcs[id].inout_self = mutating;
        let locals = self.b.program.funcs[id].locals.clone();
        self.budget = 20 + self.rng.below(80) as i32;
        let visible = locals
            .indices()
            .map(|id| (id, mutating && id.0 == 0))
            .collect();
        let mut scope = Scope {
            locals,
            visible,
            loops: 0,
            ret: Some(ret),
            owned,
            effects,
        };
        let body = self.block(ret, 4, &mut scope);
        let f = &mut self.b.program.funcs[id];
        f.locals = scope.locals;
        f.body = FuncBody::Expr(body);
        self.funcs.push(Callable {
            id,
            params,
            ret,
            owned,
            effects,
            mutating,
        });
        id
    }

    /// A function that calls another one with constants and prints what comes out of it.
    fn start(&mut self, f: FuncId) -> FuncId {
        let c = self.funcs.iter().find(|c| c.id == f).cloned().unwrap();
        let args: Vec<Expr> = c.params.iter().map(|ty| self.constant(*ty)).collect();
        let print = self.std.print;
        let count = self.std.count;
        let (comp, ints) = (self.comp, self.t.ints);
        self.b.method(comp, BlockId(0), "start", &[], T::VOID, |b| {
            let mut args = args.into_iter();
            let mut out = Vec::new();
            let call = if c.mutating {
                let (this, declare) = b.var("this", args.next().unwrap());
                out.push(declare);
                b.call_mut(f, this, args.collect())
            } else {
                b.call(f, args.collect())
            };
            let text = match call.ty {
                T::INT | T::FLOAT | T::BOOL | T::UINT8 => {
                    convert(Conversion::ToString, call, T::STR)
                }
                T::STR => call,
                ty if ty == ints => {
                    convert(Conversion::ToString, b.call(count, vec![call]), T::STR)
                }
                _ => {
                    out.push(discard(call));
                    string("done")
                }
            };
            out.push(discard(b.call(print, vec![text])));
            steps(out)
        })
    }

    pub fn constant(&mut self, ty: TyId) -> Expr {
        let rng = &mut self.rng;
        match ty {
            T::INT => int(match rng.below(12) {
                0 => i32::MAX,
                1 => i32::MIN,
                2 => -1,
                3 => 100,
                n => n as i32 - 4,
            }),
            T::UINT8 => make(
                ExprKind::Const(Const::Int(*rng.pick(&[0, 1, 2, 7, 200, 255]))),
                ty,
            ),
            T::FLOAT => float(*rng.pick(&[
                0.0,
                -0.0,
                1.0,
                0.5,
                -3.25,
                1e300,
                f64::NAN,
                f64::INFINITY,
                3e9,
            ])),
            T::BOOL => boolean(rng.chance(50)),
            T::STR => string(rng.pick(&["", "a", "é👩b", "hello"])),
            T::VOID => make(ExprKind::Const(Const::Void), ty),
            _ if ty == self.t.ints => {
                let n = rng.below(4);
                let items = (0..n).map(|_| self.constant(T::INT)).collect();
                make(ExprKind::List(items), ty)
            }
            _ if ty == self.t.maybe => {
                if rng.chance(40) {
                    make(ExprKind::None, ty)
                } else {
                    let inner = self.constant(T::INT);
                    make(ExprKind::Some(Box::new(inner)), ty)
                }
            }
            _ if ty == self.t.pair => {
                let parts = vec![self.constant(T::INT), self.constant(T::FLOAT)];
                make(ExprKind::Tuple(parts), ty)
            }
            _ if ty == self.t.point => {
                let parts = vec![
                    self.constant(T::INT),
                    self.constant(T::STR),
                    self.constant(self.t.ints),
                ];
                make(ExprKind::Struct(parts), ty)
            }
            _ if ty == self.t.choice => {
                let case = rng.below(3) as u32;
                let parts = match case {
                    0 => vec![],
                    1 => vec![self.constant(T::INT)],
                    _ => vec![self.constant(T::BOOL), self.constant(self.t.maybe)],
                };
                make(ExprKind::Variant(case, parts), ty)
            }
            _ => panic!("no constants of {ty:?}"),
        }
    }

    fn fresh(&mut self, ty: TyId, mutable: bool, scope: &mut Scope) -> LocalId {
        scope.locals.push(Local {
            name: "l".into(),
            ty,
            mutable,
            span: Span::default(),
        })
    }

    /// Something that is already there.
    fn leaf(&mut self, ty: TyId, scope: &Scope) -> Expr {
        let mut found: Vec<Expr> = (scope.visible.iter())
            .filter(|(id, _)| scope.locals[*id].ty == ty)
            .map(|(id, _)| make(ExprKind::Local(*id), ty))
            .collect();
        if scope.owned {
            let cells = self.cells.iter().filter(|c| c.1 == ty);
            found.extend(cells.map(|(id, ..)| cell(*id, ty)));
        }
        let globals = self.globals.iter().filter(|g| g.1 == ty);
        found.extend(globals.map(|(id, _)| make(ExprKind::Global(*id), ty)));
        if found.is_empty() || self.rng.chance(25) {
            self.constant(ty)
        } else {
            self.rng.pick(&found).clone()
        }
    }

    pub fn expr(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        self.budget -= 1;
        if depth == 0 || self.budget <= 0 || self.rng.chance(15) {
            return self.leaf(ty, scope);
        }
        let d = depth - 1;
        match self.rng.below(12) {
            0 => {
                let cond = self.condition(d, scope);
                self.with_condition(cond, scope, |g, scope, _| g.expr(ty, d, scope), ty)
            }
            1 => self.block(ty, d, scope),
            2 | 3 => self.call(ty, d, scope),
            4 => self.cases(ty, d, scope),
            5 => self.projection(ty, d, scope),
            _ => self.make(ty, d, scope),
        }
    }

    /// An expression that does give a value, for places that look into it.
    fn whole(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        let e = self.expr(ty, depth, scope);
        if e.ty == T::NEVER {
            self.leaf(ty, scope)
        } else {
            e
        }
    }

    /// An `if` whose branches see what the condition binds.
    fn with_condition(
        &mut self,
        (cond, bound): (Expr, Vec<LocalId>),
        scope: &mut Scope,
        branch: impl Fn(&mut Self, &mut Scope, bool) -> Expr,
        ty: TyId,
    ) -> Expr {
        let visible = scope.visible.len();
        scope
            .visible
            .extend(bound.into_iter().map(|id| (id, false)));
        let then = branch(self, scope, true);
        scope.visible.truncate(visible);
        let or_else = branch(self, scope, false);
        make(
            ExprKind::If(Box::new(cond), Box::new(then), Some(Box::new(or_else))),
            ty,
        )
    }

    fn condition(&mut self, depth: u32, scope: &mut Scope) -> (Expr, Vec<LocalId>) {
        if depth == 0 || self.rng.chance(60) {
            return (self.expr(T::BOOL, depth, scope), vec![]);
        }
        if self.rng.chance(30) {
            let (first, mut names) = self.condition(depth - 1, scope);
            let visible = scope.visible.len();
            scope.visible.extend(names.iter().map(|id| (*id, false)));
            let (second, more) = self.condition(depth - 1, scope);
            scope.visible.truncate(visible);
            names.extend(more);
            return (
                make(ExprKind::And(Box::new(first), Box::new(second)), T::BOOL),
                names,
            );
        }
        let ty = *self.rng.pick(&[self.t.maybe, self.t.choice]);
        let value = self.whole(ty, depth, scope);
        let mut names = Vec::new();
        let pattern = self.pattern(ty, 2, scope, &mut names);
        (
            make(ExprKind::Is(Box::new(value), Box::new(pattern)), T::BOOL),
            names,
        )
    }

    fn pattern(
        &mut self,
        ty: TyId,
        depth: u32,
        scope: &mut Scope,
        names: &mut Vec<LocalId>,
    ) -> Pattern {
        if depth == 0 || self.rng.chance(35) {
            if self.rng.chance(40) {
                return Pattern::Any;
            }
            let id = self.fresh(ty, false, scope);
            names.push(id);
            return bound(id);
        }
        let d = depth - 1;
        match ty {
            T::INT => match self.rng.below(3) {
                0 => Pattern::Const(Const::Int(self.rng.below(4) as i128)),
                1 => Pattern::Or(vec![
                    Pattern::Const(Const::Int(0)),
                    Pattern::Const(Const::Int(-1)),
                ]),
                _ => Pattern::Range(
                    Const::Int(-2),
                    Const::Int(self.rng.below(5) as i128),
                    self.rng.chance(50),
                ),
            },
            T::BOOL => Pattern::Const(Const::Bool(self.rng.chance(50))),
            _ if ty == self.t.maybe => {
                if self.rng.chance(30) {
                    Pattern::None
                } else {
                    Pattern::Some(Box::new(self.pattern(T::INT, d, scope, names)))
                }
            }
            _ if ty == self.t.pair => {
                let a = self.pattern(T::INT, d, scope, names);
                let b = self.pattern(T::FLOAT, 0, scope, names);
                Pattern::Tuple(vec![a, b])
            }
            _ if ty == self.t.choice => match self.rng.below(3) {
                0 => Pattern::Variant(0, vec![]),
                1 => Pattern::Variant(1, vec![self.pattern(T::INT, d, scope, names)]),
                _ => {
                    let a = self.pattern(T::BOOL, d, scope, names);
                    let b = self.pattern(self.t.maybe, d, scope, names);
                    Pattern::Variant(2, vec![a, b])
                }
            },
            _ => Pattern::Any,
        }
    }

    fn cases(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        let on = *self
            .rng
            .pick(&[self.t.maybe, self.t.choice, self.t.pair, T::INT]);
        let value = self.whole(on, depth, scope);
        let mut arms = Vec::new();
        for i in 0..=1 + self.rng.below(3) {
            let last = i == 3 || (i > 0 && self.rng.chance(40));
            let mut names = Vec::new();
            let pattern = if last {
                Pattern::Any
            } else {
                self.pattern(on, 2, scope, &mut names)
            };
            let visible = scope.visible.len();
            scope
                .visible
                .extend(names.into_iter().map(|id| (id, false)));
            let guard =
                (!last && self.rng.chance(20)).then(|| self.expr(T::BOOL, depth.min(1), scope));
            let body = self.expr(ty, depth, scope);
            scope.visible.truncate(visible);
            arms.push(Arm {
                pattern,
                guard,
                body,
            });
            if last {
                break;
            }
        }
        if !matches!(
            arms.last(),
            Some(Arm {
                pattern: Pattern::Any,
                guard: None,
                ..
            })
        ) {
            let body = self.leaf(ty, scope);
            arms.push(Arm {
                pattern: Pattern::Any,
                guard: None,
                body,
            });
        }
        make(ExprKind::Match(Box::new(value), arms), ty)
    }

    fn projection(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        let (of, i) = match ty {
            T::INT if self.rng.chance(50) => (self.t.pair, 0),
            T::INT => (self.t.point, 0),
            T::FLOAT => (self.t.pair, 1),
            T::STR => (self.t.point, 1),
            _ if ty == self.t.ints => (self.t.point, 2),
            _ => return self.make(ty, depth, scope),
        };
        let value = self.expr(of, depth, scope);
        make(ExprKind::Field(Box::new(value), i), ty)
    }

    fn closure(&mut self, params: usize, scope: &mut Scope) -> Expr {
        // Captures keep the values that the locals have now.
        let mut captured: Vec<LocalId> = scope.visible.iter().map(|(id, _)| *id).collect();
        while captured.len() > 2 {
            let i = self.rng.below(captured.len());
            captured.swap_remove(i);
        }
        let mut locals: IndexVec<LocalId, Local> = IndexVec::new();
        for id in &captured {
            locals.push(Local {
                mutable: false,
                ..scope.locals[*id].clone()
            });
        }
        for _ in 0..params {
            locals.push(Local {
                name: "x".into(),
                ty: T::INT,
                mutable: false,
                span: Span::default(),
            });
        }
        let visible = locals.indices().map(|id| (id, false)).collect();
        let mut inner = Scope {
            locals,
            visible,
            loops: 0,
            ret: Some(T::INT),
            owned: scope.owned,
            effects: scope.effects,
        };
        let budget = std::mem::replace(&mut self.budget, 12);
        let body = self.expr(T::INT, 2, &mut inner);
        self.budget = budget;
        let id = self.b.declare("closure", &[], T::INT);
        let f = &mut self.b.program.funcs[id];
        f.captures = captured.len() as u32;
        f.params = params as u32;
        f.locals = inner.locals;
        f.body = FuncBody::Expr(body);
        f.owner = scope.owned.then_some((self.comp, self.block));
        let captures = captured
            .iter()
            .map(|id| make(ExprKind::Local(*id), scope.locals[*id].ty))
            .collect();
        let ty = self.b.func_ty(&vec![T::INT; params], T::INT);
        make(ExprKind::Closure(id, captures), ty)
    }

    fn call(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        if ty == self.t.ints && self.rng.chance(50) {
            let list = self.expr(ty, depth, scope);
            let change = self.closure(1, scope);
            return make(ExprKind::Call(self.std.map, vec![], vec![list, change]), ty);
        }
        if ty == T::INT && scope.ret == Some(self.t.maybe) && self.rng.chance(30) {
            let value = self.whole(self.t.maybe, depth, scope);
            return make(
                ExprKind::Try {
                    value: Box::new(value),
                    wrap: None,
                },
                ty,
            );
        }
        if ty == T::INT && self.rng.chance(30) {
            let (f, args) = if self.rng.chance(50) {
                let list = self.expr(self.t.ints, depth, scope);
                let start = self.expr(T::INT, depth, scope);
                (self.std.fold, vec![list, start, self.closure(2, scope)])
            } else {
                let change = self.closure(1, scope);
                (
                    self.std.apply,
                    vec![change, self.expr(T::INT, depth, scope)],
                )
            };
            return make(ExprKind::Call(f, vec![], args), ty);
        }
        let fits = |c: &&Callable| {
            c.ret == ty && !c.mutating && (scope.owned || !c.owned) && (scope.effects || !c.effects)
        };
        let found: Vec<Callable> = self.funcs.iter().filter(fits).cloned().collect();
        if found.is_empty() {
            return self.make(ty, depth, scope);
        }
        let f = self.rng.pick(&found).clone();
        let args = f
            .params
            .iter()
            .map(|p| self.expr(*p, depth, scope))
            .collect();
        make(ExprKind::Call(f.id, vec![], args), ty)
    }

    /// Puts a value together, or computes it.
    fn make(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        use BinaryOp::*;
        let mut e = |g: &mut Self, ty| g.expr(ty, depth, scope);
        match ty {
            T::INT | T::UINT8 => {
                let op = *self
                    .rng
                    .pick(&[Add, Add, Sub, Mul, Div, Rem, BitAnd, BitOr, BitXor]);
                if self.rng.chance(10) && ty == T::INT {
                    return unary(UnaryOp::Neg, e(self, ty));
                }
                if self.rng.chance(10) && ty == T::INT {
                    return convert(Conversion::IntToInt, e(self, T::UINT8), ty);
                }
                let left = e(self, ty);
                binary(op, left, e(self, ty))
            }
            T::FLOAT => {
                if self.rng.chance(20) {
                    return convert(Conversion::IntToFloat, e(self, T::INT), ty);
                }
                if self.rng.chance(15) {
                    return unary(UnaryOp::Neg, e(self, ty));
                }
                let op = *self.rng.pick(&[Add, Sub, Mul, Div, Rem]);
                let left = e(self, ty);
                binary(op, left, e(self, ty))
            }
            T::BOOL => match self.rng.below(6) {
                0 => unary(UnaryOp::Not, e(self, ty)),
                1 => make(
                    ExprKind::And(Box::new(e(self, ty)), Box::new(e(self, ty))),
                    ty,
                ),
                2 => make(
                    ExprKind::Or(Box::new(e(self, ty)), Box::new(e(self, ty))),
                    ty,
                ),
                3 => {
                    let of = self.data_type();
                    let op = *self.rng.pick(&[Eq, Ne]);
                    let left = e(self, of);
                    binary(op, left, e(self, of))
                }
                _ => {
                    let of = *self.rng.pick(&[T::INT, T::FLOAT, T::STR]);
                    let op = *self.rng.pick(&[Lt, Le, Gt, Ge]);
                    let left = e(self, of);
                    binary(op, left, e(self, of))
                }
            },
            T::STR => {
                let parts = (0..1 + self.rng.below(3)).map(|_| {
                    let of = *self.rng.pick(&[T::INT, T::BOOL, T::FLOAT, T::STR]);
                    let part = e(self, of);
                    if of == T::STR {
                        part
                    } else {
                        convert(Conversion::ToString, part, T::STR)
                    }
                });
                let parts = parts.collect();
                make(ExprKind::Concat(parts), ty)
            }
            T::VOID => make(ExprKind::Const(Const::Void), ty),
            _ if ty == self.t.ints => {
                let items = (0..self.rng.below(4)).map(|_| e(self, T::INT)).collect();
                make(ExprKind::List(items), ty)
            }
            _ if ty == self.t.maybe => match self.rng.below(4) {
                0 => make(ExprKind::None, ty),
                1 => convert(Conversion::Wrap, e(self, T::INT), ty),
                _ => make(ExprKind::Some(Box::new(e(self, T::INT))), ty),
            },
            _ if ty == self.t.pair => {
                let parts = vec![e(self, T::INT), e(self, T::FLOAT)];
                make(ExprKind::Tuple(parts), ty)
            }
            _ if ty == self.t.point => {
                let parts = vec![e(self, T::INT), e(self, T::STR), e(self, self.t.ints)];
                make(ExprKind::Struct(parts), ty)
            }
            _ if ty == self.t.choice => {
                let case = self.rng.below(3) as u32;
                let parts = match case {
                    0 => vec![],
                    1 => vec![e(self, T::INT)],
                    _ => vec![e(self, T::BOOL), e(self, self.t.maybe)],
                };
                make(ExprKind::Variant(case, parts), ty)
            }
            _ => panic!("can't make {ty:?}"),
        }
    }
}

/// Random arguments as constants.
pub fn arguments(seed: u64, program: &Program, params: &[TyId]) -> Vec<Expr> {
    // Only the constants of a generator are needed, whose types have the same ids in every random program.
    let mut rng = Rng::new(seed);
    params
        .iter()
        .map(|ty| any(&mut rng, program, *ty))
        .collect()
}

fn any(rng: &mut Rng, program: &Program, ty: TyId) -> Expr {
    let kind = match program.types.get(ty) {
        Ty::Int(IntTy::U8) => ExprKind::Const(Const::Int(*rng.pick(&[0, 1, 5, 128, 255]))),
        Ty::Int(_) => {
            let i = *rng.pick(&[0, 1, 2, 3, -1, -7, 40, 1 << 20, i32::MAX, i32::MIN]);
            ExprKind::Const(Const::Int(i.into()))
        }
        Ty::Float => ExprKind::Const(Const::Float(*rng.pick(&[
            0.0,
            -0.0,
            1.5,
            -2.0,
            f64::NAN,
            1e18,
            f64::NEG_INFINITY,
        ]))),
        Ty::Bool => ExprKind::Const(Const::Bool(rng.chance(50))),
        Ty::Str => ExprKind::Const(Const::Str(
            (*rng.pick(&["", "x", "áb", "long text"])).into(),
        )),
        Ty::Void => ExprKind::Const(Const::Void),
        Ty::List(item) => ExprKind::List(
            (0..rng.below(4))
                .map(|_| any(rng, program, *item))
                .collect(),
        ),
        Ty::Optional(inner) => {
            if rng.chance(30) {
                ExprKind::None
            } else {
                ExprKind::Some(Box::new(any(rng, program, *inner)))
            }
        }
        Ty::Tuple(parts) => ExprKind::Tuple(parts.iter().map(|p| any(rng, program, *p)).collect()),
        Ty::Struct(id, _) => {
            let fields = &program.structs[*id].fields;
            ExprKind::Struct(fields.iter().map(|f| any(rng, program, f.ty)).collect())
        }
        Ty::Enum(id, _) => {
            let case = rng.below(program.enums[*id].cases.len());
            let payload = &program.enums[*id].cases[case].payload;
            ExprKind::Variant(
                case as u32,
                payload
                    .iter()
                    .map(|(_, ty)| any(rng, program, *ty))
                    .collect(),
            )
        }
        other => panic!("no values of {other:?}"),
    };
    make(kind, ty)
}
