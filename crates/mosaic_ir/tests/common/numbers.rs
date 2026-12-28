//! Random programs about numbers and positions in lists: loops that count, guards, early returns, helpers that clamp and search.
//! Most of what they do is right, and some of it isn't, which is what a proof has to tell apart.

use mosaic_ir::{builder::*, *};

use self::acting::{Acting, acting};
use self::library::{Library, Types, library};
use super::generate::Rng;

mod acting;
mod library;

type T = TypeTable;

/// A random program, with the functions to start and a component for their cells.
pub struct Numbers {
    pub program: Program,
    pub comp: CompId,
    pub starts: Vec<FuncId>,
}

#[derive(Clone, Copy)]
struct Var {
    id: LocalId,
    ty: TyId,
    is_mutable: bool,
}

struct Gen<'r, 'b> {
    rng: &'r mut Rng,
    f: &'r mut Body<'b>,
    lib: &'r Library,
    t: &'r Types,
    /// Functions made so far, all from `(int, int, List<int>)` to `int`.
    funcs: &'r [FuncId],
    cells: &'r [(CellId, TyId, bool)],
    /// What functions with cells can use besides.
    acting: Option<&'r Acting>,
    vars: Vec<Var>,
    loops: u32,
    /// What may still be made.
    budget: u32,
    ret: TyId,
}

pub fn numbers(seed: u64) -> Numbers {
    let mut rng = Rng::new(seed);
    let mut b = Builder::new();
    let ints = b.list(T::INT);
    let maybe = b.optional(T::INT);
    let pair = b.tuple(&[T::INT, T::INT]);
    let grid = b.strukt(
        "Grid",
        &[],
        &[("width", T::INT), ("height", T::INT), ("cells", ints)],
    );
    let step = b.enumeration(
        "Step",
        &[],
        &[
            ("stay", &[]),
            ("go", &[T::INT]),
            ("jump", &[T::INT, T::INT]),
        ],
    );
    let is_small = b.func("is_small", &[("x", T::INT)], T::BOOL, |f| {
        let is_inside = both(at_least(f.param(0), 0), lt(f.param(0), int(10)));
        if seed.is_multiple_of(2) {
            return is_inside;
        }
        // The same without 0, for which the condition stops.
        let rest = binary(BinaryOp::Rem, int(100), f.param(0));
        both(is_inside, lt(rest, int(60)))
    });
    let small = b.program.refined.push(Refined {
        name: "Small".into(),
        base: T::INT,
        condition: is_small,
        span: mosaic_base::Span::default(),
        count: None,
    });
    let small_ty = b.ty(Ty::Refined(small));
    let byte = b.ty(Ty::Int(IntTy::U8));
    let t = Types {
        ints,
        maybe,
        small: small_ty,
        maybe_small: b.optional(small_ty),
        maybe_byte: b.optional(byte),
        byte,
        grid: b.struct_ty(grid),
        step: b.enum_ty(step),
        pairs: b.list(pair),
    };
    let lib = library(&mut b, &t, small);
    let comp = b.component("C");
    let mut cells = vec![
        (b.state(comp, "count", int(0)), T::INT, true),
        (b.state(comp, "at", int(rng.below(3) as i32)), T::INT, true),
    ];
    let start = b.code(|f| f.list(T::INT, vec![int(1), int(2), int(3)]));
    cells.push((
        b.cell(comp, "items", ints, CellKind::State(start)),
        ints,
        true,
    ));
    let items = cells[2].0;
    let size = b.code(|f| f.call(lib.count, vec![cell(items, ints)]));
    cells.push((
        b.cell(comp, "size", T::INT, CellKind::Computed(size)),
        T::INT,
        false,
    ));
    let next = b.code(|f| f.call(lib.saturating, vec![cell(cells[0].0, T::INT), int(1)]));
    cells.push((
        b.cell(comp, "next", T::INT, CellKind::Computed(next)),
        T::INT,
        false,
    ));
    let acting = acting(&mut b, &lib, &t, comp, &cells);

    let mut funcs: Vec<FuncId> = Vec::new();
    let mut starts = Vec::new();
    for i in 0..5 {
        let params = [("a", T::INT), ("b", T::INT), ("xs", ints)];
        let ret = *rng.pick(&[T::INT, T::INT, T::INT, maybe, T::BOOL]);
        let id = b.declare(&format!("f{i}"), &params, ret);
        if i > 0 {
            b.program.funcs[id].owner = Some((comp, BlockId(0)));
        }
        let known = funcs.clone();
        let uses_cells = i > 0;
        b.define(id, |f| {
            let vars = (0..3).map(|i| Var {
                id: LocalId(i),
                ty: params[i as usize].1,
                is_mutable: false,
            });
            let mut g = Gen {
                rng: &mut rng,
                vars: vars.collect(),
                f,
                lib: &lib,
                t: &t,
                funcs: &known,
                cells: if uses_cells { &cells } else { &[] },
                acting: uses_cells.then_some(&acting),
                loops: 0,
                budget: 60,
                ret,
            };
            let stmts = g.some_steps(4);
            let last = g.value(ret, 2);
            block(stmts, last)
        });
        if ret == T::INT {
            funcs.push(id);
        }
        // Some are only called by others, so what they are given is known.
        if i > 1 || rng.chance(50) {
            starts.push(id);
        }
    }
    Numbers {
        program: b.finish(),
        comp,
        starts,
    }
}

fn at_least(a: Expr, least: i32) -> Expr {
    binary(BinaryOp::Ge, a, int(least))
}

fn both(a: Expr, b: Expr) -> Expr {
    make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL)
}

fn either(a: Expr, b: Expr) -> Expr {
    make(ExprKind::Or(Box::new(a), Box::new(b)), T::BOOL)
}

fn is(value: Expr, pattern: Pattern) -> Expr {
    make(ExprKind::Is(Box::new(value), Box::new(pattern)), T::BOOL)
}

fn some(name: LocalId) -> Pattern {
    Pattern::Some(Box::new(bound(name)))
}

fn number(value: i32) -> Const {
    Const::Int(value.into())
}

impl Gen<'_, '_> {
    fn small_int(&mut self) -> Expr {
        int(*self.rng.pick(&[0, 0, 1, 1, 2, 3, 5, 8, -1, -3]))
    }

    fn var_of(&mut self, ty: TyId, is_mutable: bool) -> Option<Var> {
        let found = self
            .vars
            .iter()
            .filter(|v| v.ty == ty && (v.is_mutable || !is_mutable));
        let found: Vec<Var> = found.copied().collect();
        // Mostly the latest ones, which are about what is going on.
        let count = found.len().min(4);
        (count > 0).then(|| found[found.len() - 1 - self.rng.below(count)])
    }

    fn cell_of(&mut self, ty: TyId) -> Option<Expr> {
        let found: Vec<_> = self.cells.iter().filter(|c| c.1 == ty).collect();
        (!found.is_empty()).then(|| cell(found[self.rng.below(found.len())].0, ty))
    }

    fn make_var(&mut self, value: Expr, is_mutable: bool) -> (LocalId, Stmt) {
        let ty = value.ty;
        let (id, declare) = if is_mutable {
            self.f.var("v", value)
        } else {
            self.f.bind("v", value)
        };
        self.vars.push(Var { id, ty, is_mutable });
        (id, declare)
    }

    fn name(&mut self, ty: TyId) -> LocalId {
        self.f.name("n", ty)
    }

    fn know(&mut self, id: LocalId, ty: TyId) {
        self.vars.push(Var {
            id,
            ty,
            is_mutable: false,
        });
    }

    fn list(&mut self) -> Expr {
        if self.rng.chance(20)
            && let Some(cell) = self.cell_of(self.t.ints)
        {
            return cell;
        }
        if self.rng.chance(12)
            && let Some(grid) = self.var_of(self.t.grid, false)
        {
            return self.f.field(self.f.get(grid.id), 2);
        }
        let v = self
            .var_of(self.t.ints, false)
            .expect("a list is a parameter");
        self.f.get(v.id)
    }

    fn count(&mut self, list: Expr) -> Expr {
        self.f.call(self.lib.count, vec![list])
    }

    fn value(&mut self, ty: TyId, depth: u32) -> Expr {
        if ty == T::INT {
            self.int(depth)
        } else if ty == T::BOOL {
            self.cond(depth)
        } else if ty == self.t.maybe {
            self.maybe(depth)
        } else {
            self.new_list(depth)
        }
    }

    fn maybe(&mut self, depth: u32) -> Expr {
        match self.rng.below(5) {
            0 => make(ExprKind::None, self.t.maybe),
            1 => {
                let (list, at) = (self.list(), self.int(depth));
                self.f.call(self.lib.get, vec![list, at])
            }
            2 => {
                let (list, item) = (self.list(), self.int(0));
                self.f.call(self.lib.index_of, vec![list, item])
            }
            _ => {
                let value = self.int(depth);
                self.f.some(value)
            }
        }
    }

    fn new_list(&mut self, depth: u32) -> Expr {
        match self.rng.below(5) {
            0 => {
                let n = self.int(depth);
                self.f.call(self.lib.fill, vec![n])
            }
            1 => {
                let (list, from) = (self.list(), self.int(0));
                let to = self.int(depth);
                self.f.call(self.lib.slice, vec![list, from, to])
            }
            2 => {
                let (a, b) = (self.list(), self.list());
                self.f.call(self.lib.concat, vec![a, b])
            }
            3 => self.list(),
            _ => {
                let items = (0..self.rng.below(4)).map(|_| self.int(0)).collect();
                self.f.list(T::INT, items)
            }
        }
    }

    fn int(&mut self, depth: u32) -> Expr {
        self.budget = self.budget.saturating_sub(1);
        if depth == 0 || self.budget == 0 {
            return match self.rng.below(6) {
                0 => self.small_int(),
                1 => {
                    let list = self.list();
                    self.count(list)
                }
                2 => match self.cell_of(T::INT) {
                    Some(cell) => cell,
                    None => self.small_int(),
                },
                _ => {
                    let v = self.var_of(T::INT, false).expect("numbers are parameters");
                    self.f.get(v.id)
                }
            };
        }
        let d = depth - 1;
        match self.rng.below(22) {
            0..=2 => add(self.int(d), self.small_int()),
            3 => sub(self.int(d), self.int(d)),
            4 => sub(self.int(d), self.small_int()),
            5 => add(self.int(d), self.int(d)),
            6 => {
                let op =
                    *self
                        .rng
                        .pick(&[BinaryOp::Mul, BinaryOp::Div, BinaryOp::Rem, BinaryOp::Rem]);
                let by = *self.rng.pick(&[2, 3, 7, 10, -2, 1]);
                binary(op, self.int(d), int(by))
            }
            7 => {
                let op = *self.rng.pick(&[
                    BinaryOp::BitAnd,
                    BinaryOp::BitOr,
                    BinaryOp::BitXor,
                    BinaryOp::Mul,
                    BinaryOp::Div,
                    BinaryOp::Rem,
                ]);
                let by = if self.rng.chance(50) { 0 } else { d };
                binary(op, self.int(d), self.int(by))
            }
            8 => {
                let op = *self.rng.pick(&[BinaryOp::Shl, BinaryOp::Shr]);
                let by = int(*self.rng.pick(&[1, 2, 4, 31]));
                let by = if self.rng.chance(30) { self.int(0) } else { by };
                binary(op, self.int(d), by)
            }
            9 => {
                let mask = *self.rng.pick(&[1, 7, 255, 0xFF00]);
                binary(BinaryOp::BitAnd, self.int(d), int(mask))
            }
            10 => {
                let (x, low, list) = (self.int(d), self.small_int(), self.list());
                let high = self.count(list);
                self.f.call(self.lib.clamp, vec![x, low, sub(high, int(1))])
            }
            11 => {
                let f = *self.rng.pick(&[
                    self.lib.min,
                    self.lib.max,
                    self.lib.saturating,
                    self.lib.wrapping,
                ]);
                let (a, b) = (self.int(d), self.int(d));
                self.f.call(f, vec![a, b])
            }
            12 | 13 => {
                let (list, at) = (self.list(), self.int(d));
                self.f.call(self.lib.at, vec![list, at])
            }
            14 => if_else(self.cond(d), self.int(d), self.int(d)),
            15 => {
                // `maybe ?? other`
                let value = self.maybe(d);
                let name = self.name(T::INT);
                let other = self.int(d);
                match_on(
                    value,
                    vec![(some(name), self.f.get(name)), (Pattern::None, other)],
                )
            }
            16 => {
                let byte = self.int(d);
                let byte = self.f.call(self.lib.clamped, vec![byte]);
                convert(Conversion::IntToInt, byte, T::INT)
            }
            17 if !self.funcs.is_empty() => {
                let f = *self.rng.pick(self.funcs);
                let args = vec![self.int(d), self.int(0), self.list()];
                self.f.call(f, args)
            }
            18 => unary(UnaryOp::Neg, self.int(d)),
            // Between two.
            21 => binary(BinaryOp::Div, add(self.int(0), self.int(0)), int(2)),
            19 => match self.var_of(self.t.grid, false) {
                Some(grid) => self.f.field(self.f.get(grid.id), self.rng.below(2) as u32),
                None => self.small_int(),
            },
            _ => match self.var_of(self.t.small, false) {
                Some(small) => convert(Conversion::Refine, self.f.get(small.id), T::INT),
                None => self.int(0),
            },
        }
    }

    fn cond(&mut self, depth: u32) -> Expr {
        let d = depth.saturating_sub(1);
        match self.rng.below(13) {
            0..=3 => {
                let ops = [
                    BinaryOp::Lt,
                    BinaryOp::Lt,
                    BinaryOp::Le,
                    BinaryOp::Gt,
                    BinaryOp::Ge,
                    BinaryOp::Eq,
                    BinaryOp::Ne,
                ];
                let op = *self.rng.pick(&ops);
                binary(op, self.int(d), self.int(0))
            }
            // Not this one number.
            12 => {
                let v = self.var_of(T::INT, false).expect("numbers are parameters");
                let other = if self.rng.chance(70) {
                    int(0)
                } else {
                    self.small_int()
                };
                binary(BinaryOp::Ne, self.f.get(v.id), other)
            }
            // Inside of a list.
            4..=6 => {
                let (x, list) = (self.int(0), self.list());
                let end = self.count(list);
                both(at_least(x.clone(), 0), lt(x, end))
            }
            7 if depth > 0 => either(self.cond(d), self.cond(d)),
            8 if depth > 0 => both(self.cond(d), self.cond(d)),
            9 if depth > 0 => unary(UnaryOp::Not, self.cond(d)),
            10 => {
                let (value, name) = (self.maybe(d), self.name(T::INT));
                let found = is(value, some(name));
                both(found, lt(self.f.get(name), self.small_int()))
            }
            _ => {
                let list = self.list();
                self.f.call(self.lib.is_empty, vec![list])
            }
        }
    }

    fn some_steps(&mut self, depth: u32) -> Vec<Stmt> {
        let known = self.vars.len();
        let count = 1 + self.rng.below(4);
        let mut out = Vec::new();
        for _ in 0..count {
            if self.budget > 0 {
                self.step(depth, &mut out);
            }
        }
        if depth < 4 {
            self.vars.truncate(known);
        }
        out
    }

    fn body(&mut self, depth: u32) -> Expr {
        steps(self.some_steps(depth - 1))
    }

    fn step(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        if depth == 0 {
            let value = self.int(1);
            out.push(self.make_var(value, false).1);
            return;
        }
        match self.rng.below(27) {
            0 | 1 => {
                let value = self.int(2);
                let is_mutable = self.rng.chance(60);
                out.push(self.make_var(value, is_mutable).1);
            }
            2 => {
                let value = self.new_list(1);
                out.push(self.make_var(value, true).1);
            }
            3 => {
                let parts = vec![self.int(1), self.int(1), self.new_list(1)];
                let grid = make(ExprKind::Struct(parts), self.t.grid);
                out.push(self.make_var(grid, true).1);
            }
            4..=6 => self.assign(out),
            7 | 8 => self.change_list(out),
            9 | 10 => {
                let cond = self.cond(2);
                let then = self.body(depth);
                let all = if self.rng.chance(50) {
                    let or_else = self.body(depth);
                    make(
                        ExprKind::If(Box::new(cond), Box::new(then), Some(Box::new(or_else))),
                        T::VOID,
                    )
                } else {
                    if_only(cond, then)
                };
                out.push(discard(all));
            }
            11 => {
                // Leaves early.
                let cond = self.cond(1);
                let value = self.value(self.ret, 1);
                let leave = match (self.loops, self.rng.below(3)) {
                    (1.., 0) => stmt(StmtKind::Break),
                    (1.., 1) => stmt(StmtKind::Continue),
                    _ => ret(value),
                };
                out.push(discard(if_only(cond, steps(vec![leave]))));
            }
            12 | 13 => self.while_loop(depth, out),
            14 | 15 => {
                let name = self.name(T::INT);
                let (start, end) = (self.int(0), self.int(1));
                self.looped(name, T::INT, depth, out, |body| {
                    for_range(name, start, end, body)
                });
            }
            16 => {
                let (name, list) = (self.name(T::INT), self.list());
                self.looped(name, T::INT, depth, out, |body| for_each(name, list, body));
            }
            17 => self.pairs(depth, out),
            18 => {
                let value = self.int(1);
                let arms = vec![
                    (Pattern::Range(number(0), number(3), true), self.body(depth)),
                    (
                        Pattern::Or(vec![Pattern::Const(number(-1)), Pattern::Const(number(7))]),
                        self.body(depth),
                    ),
                    (Pattern::Any, self.body(depth)),
                ];
                let mut all = match_on(value, arms);
                if let ExprKind::Match(_, arms) = &mut all.kind
                    && self.rng.chance(30)
                {
                    arms[0].guard = Some(self.cond(1));
                }
                all.ty = T::VOID;
                out.push(discard(all));
            }
            19 => {
                let (name, value) = (self.name(T::INT), self.maybe(1));
                let cond = is(value, some(name));
                let known = self.vars.len();
                self.know(name, T::INT);
                let then = self.body(depth);
                self.vars.truncate(known);
                out.push(discard(if_only(cond, then)));
            }
            20 => {
                let (name, value) = (self.name(T::INT), self.maybe(1));
                let other = self.value(self.ret, 1);
                let leave = steps(vec![ret(other)]);
                out.push(stmt(StmtKind::LetPattern(some(name), value, Some(leave))));
                self.know(name, T::INT);
            }
            21 => {
                let mut inner = Vec::new();
                self.assign(&mut inner);
                out.push(stmt(StmtKind::Defer(steps(inner))));
            }
            22 => self.refined(depth, out),
            23..=25 => self.act(out),
            _ => self.moves(depth, out),
        }
    }

    fn looped(
        &mut self,
        name: LocalId,
        ty: TyId,
        depth: u32,
        out: &mut Vec<Stmt>,
        make: impl FnOnce(Vec<Stmt>) -> Stmt,
    ) {
        let known = self.vars.len();
        self.know(name, ty);
        self.loops += 1;
        let body = self.some_steps(depth - 1);
        self.loops -= 1;
        self.vars.truncate(known);
        out.push(make(body));
    }

    /// `var i = a; while i < b { …; i += 1 }`, and other ways to count.
    fn while_loop(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        let start = self.int(0);
        let (i, declare) = self.make_var(start, true);
        out.push(declare);
        let end = self.int(0);
        let (cond, change) = match self.rng.below(6) {
            0 => (
                at_least(self.f.get(i), 0),
                assign_op(BinaryOp::Sub, i, int(1)),
            ),
            1 => (
                binary(BinaryOp::Gt, self.f.get(i), end),
                assign_op(BinaryOp::Sub, i, int(2)),
            ),
            2 => {
                let half = binary(BinaryOp::Div, self.f.get(i), int(2));
                (binary(BinaryOp::Gt, self.f.get(i), int(0)), assign(i, half))
            }
            3 => (
                lt(self.f.get(i), end),
                assign(i, add(self.f.get(i), int(3))),
            ),
            _ => (lt(self.f.get(i), end), assign_op(BinaryOp::Add, i, int(1))),
        };
        let cond = if self.rng.chance(25) {
            both(cond, self.cond(1))
        } else {
            cond
        };
        let is_first = self.rng.chance(30);
        self.loops += 1;
        let mut body = self.some_steps(depth - 1);
        self.loops -= 1;
        body.insert(if is_first { 0 } else { body.len() }, change);
        out.push(while_loop(cond, body));
    }

    /// Goes through pairs of position and item, made by a loop of their own.
    fn pairs(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        let list = self.list();
        let none = make(ExprKind::List(vec![]), self.t.pairs);
        let (pairs, declare) = self.f.var("pairs", none);
        let (i, x) = (self.name(T::INT), self.name(T::INT));
        let item = self.f.call(self.lib.at, vec![list.clone(), self.f.get(i)]);
        let pair = self.f.tuple(vec![self.f.get(i), item]);
        let one = self.f.list(pair.ty, vec![pair]);
        let more = make(
            ExprKind::Call(self.lib.concat_pairs, vec![], vec![self.f.get(pairs), one]),
            self.t.pairs,
        );
        let end = self.count(list);
        out.push(declare);
        out.push(for_range(i, int(0), end, vec![assign(pairs, more)]));
        let j = self.name(T::INT);
        let known = self.vars.len();
        self.know(j, T::INT);
        self.know(x, T::INT);
        self.loops += 1;
        let body = self.some_steps(depth - 1);
        self.loops -= 1;
        self.vars.truncate(known);
        out.push(stmt(StmtKind::For {
            pattern: Pattern::Tuple(vec![bound(j), bound(x)]),
            iter: Iter::Value(self.f.get(pairs)),
            body: steps(body),
        }));
    }

    fn refined(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        let value = self.int(1);
        let (name, pattern) = if self.rng.chance(50) {
            let name = self.name(self.t.small);
            let check = make(
                ExprKind::CheckRefined(self.lib.small, Box::new(value)),
                self.t.maybe_small,
            );
            (name, is(check, some(name)))
        } else {
            let name = self.name(self.t.byte);
            let byte = self.f.call(self.lib.byte, vec![value]);
            (name, is(byte, some(name)))
        };
        let ty = self.f.locals[name].ty;
        let known = self.vars.len();
        self.know(name, ty);
        let then = self.body(depth);
        self.vars.truncate(known);
        out.push(discard(if_only(pattern, then)));
    }

    /// Makes one of several cases and looks at it.
    fn moves(&mut self, depth: u32, out: &mut Vec<Stmt>) {
        let cases = [
            make(ExprKind::Variant(0, vec![]), self.t.step),
            make(ExprKind::Variant(1, vec![self.int(1)]), self.t.step),
            make(
                ExprKind::Variant(2, vec![self.int(0), self.int(1)]),
                self.t.step,
            ),
        ];
        let [stay, go, jump] = cases;
        let value = if_else(self.cond(1), if_else(self.cond(0), go, stay), jump);
        let (step, declare) = self.f.bind("step", value);
        out.push(declare);
        let (a, b, c) = (self.name(T::INT), self.name(T::INT), self.name(T::INT));
        let known = self.vars.len();
        self.know(a, T::INT);
        let first = self.body(depth);
        self.vars.truncate(known);
        self.know(b, T::INT);
        self.know(c, T::INT);
        let second = self.body(depth);
        self.vars.truncate(known);
        let arms = vec![
            (Pattern::Variant(1, vec![bound(a)]), first),
            (Pattern::Variant(2, vec![bound(b), bound(c)]), second),
            (Pattern::Any, steps(vec![])),
        ];
        let mut all = match_on(self.f.get(step), arms);
        all.ty = T::VOID;
        out.push(discard(all));
    }

    fn assign(&mut self, out: &mut Vec<Stmt>) {
        let value = self.int(1);
        if self.rng.chance(25) && !self.cells.is_empty() {
            let id = self.cells[self.rng.below(2)].0;
            let kind = if self.rng.chance(50) {
                return out.push(assign_cell(id, value));
            } else {
                let place = Place {
                    root: PlaceRoot::Cell(id),
                    path: vec![],
                    ty: T::INT,
                };
                StmtKind::AssignOp(BinaryOp::Add, place, self.small_int())
            };
            return out.push(stmt(kind));
        }
        if self.rng.chance(20)
            && let Some(grid) = self.var_of(self.t.grid, true)
        {
            let place = Place {
                root: PlaceRoot::Local(grid.id),
                path: vec![PlaceStep::Field(self.rng.below(2) as u32)],
                ty: T::INT,
            };
            return out.push(stmt(StmtKind::Assign(place, value)));
        }
        if let Some(v) = self.var_of(T::INT, true) {
            let op = *self
                .rng
                .pick(&[BinaryOp::Add, BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul]);
            out.push(match self.rng.below(3) {
                0 => assign(v.id, value),
                1 => assign_op(op, v.id, self.small_int()),
                _ => assign_op(op, v.id, value),
            });
        }
    }

    fn change_list(&mut self, out: &mut Vec<Stmt>) {
        let ints = self.t.ints;
        let local = self.var_of(ints, true).map(|v| Place {
            root: PlaceRoot::Local(v.id),
            path: vec![],
            ty: ints,
        });
        let grid = self.var_of(self.t.grid, true).map(|v| Place {
            root: PlaceRoot::Local(v.id),
            path: vec![PlaceStep::Field(2)],
            ty: ints,
        });
        let cell = self.cells.iter().find(|c| c.1 == ints).map(|c| Place {
            root: PlaceRoot::Cell(c.0),
            path: vec![],
            ty: ints,
        });
        let places: Vec<Place> = [local, grid, cell].into_iter().flatten().collect();
        if places.is_empty() {
            return;
        }
        let mut place = self.rng.pick(&places).clone();
        let (item, at) = (self.int(1), self.int(1));
        let (func, args) = match self.rng.below(7) {
            0 | 1 => (self.lib.push, vec![item]),
            2 => (self.lib.insert, vec![item, at]),
            3 => (self.lib.remove, vec![at]),
            4 => (self.lib.pop, vec![]),
            kind => {
                place.path.push(PlaceStep::Index(at));
                place.ty = T::INT;
                return out.push(stmt(if kind == 5 {
                    StmtKind::Assign(place, item)
                } else {
                    StmtKind::AssignOp(BinaryOp::Add, place, item)
                }));
            }
        };
        let ret = self.f.program.funcs[func].ret;
        out.push(discard(make(
            ExprKind::CallMut(func, vec![], Box::new(place), args),
            ret,
        )));
    }
}
