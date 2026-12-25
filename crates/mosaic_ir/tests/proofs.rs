//! What must be proved about programs that people write, and what must stay open. For each function, the operations with a
//! check that a backend has to keep.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    proofs::{Proofs, Range},
    visit::{Visitor, read},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// The functions that all of them use.
struct Library {
    ints: TyId,
    maybe: TyId,
    count: FuncId,
    at: FuncId,
    push: FuncId,
    remove: FuncId,
    min: FuncId,
    clamp: FuncId,
    is_empty: FuncId,
    pop: FuncId,
    index_of: FuncId,
}

impl Library {
    fn at(&self, f: &Body<'_>, list: Expr, index: Expr) -> Expr {
        f.call(self.at, vec![list, index])
    }
    fn count(&self, f: &Body<'_>, list: Expr) -> Expr {
        f.call(self.count, vec![list])
    }
}

fn library(b: &mut Builder) -> Library {
    let ints = b.list(T::INT);
    let maybe = b.optional(T::INT);
    let list = ("self", ints);
    let count = b.intrinsic("list.count", &[list], T::INT);
    let at = b.intrinsic("list.at", &[list, ("index", T::INT)], T::INT);
    let push = b.intrinsic("list.push", &[list, ("item", T::INT)], T::VOID);
    let remove = b.intrinsic("list.remove", &[list, ("at", T::INT)], T::INT);
    let two = [("a", T::INT), ("b", T::INT)];
    let least =
        |f: &mut Body<'_>, op| if_else(binary(op, f.param(0), f.param(1)), f.param(0), f.param(1));
    let min = b.func("min", &two, T::INT, |f| least(f, BinaryOp::Lt));
    let max = b.func("max", &two, T::INT, |f| least(f, BinaryOp::Gt));
    let clamp = b.func(
        "clamp",
        &[("x", T::INT), ("low", T::INT), ("high", T::INT)],
        T::INT,
        |f| {
            let top = f.call(min, vec![f.param(0), f.param(2)]);
            f.call(max, vec![top, f.param(1)])
        },
    );
    let is_empty = b.func("is_empty", &[list], T::BOOL, |f| {
        eq(f.call(count, vec![f.param(0)]), int(0))
    });
    let pop = b.declare("pop", &[list], maybe);
    for f in [push, remove, pop] {
        b.program.funcs[f].inout_self = true;
    }
    b.define(pop, |f| {
        let last = sub(f.call(count, vec![f.param(0)]), int(1));
        let gone = f.call_mut(remove, LocalId(0), vec![last]);
        let gone = f.some(gone);
        if_else(
            f.call(is_empty, vec![f.param(0)]),
            make(ExprKind::None, maybe),
            gone,
        )
    });
    let index_of = b.func("index_of", &[list, ("item", T::INT)], maybe, |f| {
        let i = f.name("i", T::INT);
        let found = eq(f.call(at, vec![f.param(0), f.get(i)]), f.param(1));
        let some = f.some(f.get(i));
        let end = f.call(count, vec![f.param(0)]);
        let find = if_only(found, steps(vec![ret(some)]));
        block(
            vec![for_range(i, int(0), end, vec![discard(find)])],
            make(ExprKind::None, maybe),
        )
    });
    Library {
        ints,
        maybe,
        count,
        at,
        push,
        remove,
        min,
        clamp,
        is_empty,
        pop,
        index_of,
    }
}

/// Every operation that may stop the program, as text, in the order of the code.
struct Open<'p> {
    program: &'p Program,
    proofs: &'p Proofs<'p>,
    comp: Option<CompId>,
    locals: &'p mosaic_base::IndexVec<LocalId, Local>,
    out: Vec<String>,
}

impl Visitor for Open<'_> {
    fn expr(&mut self, e: &Expr) {
        read::walk_expr(self, e);
        let is_call = matches!(&e.kind, ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..)
            if !matches!(self.program.funcs[*func].body, FuncBody::Intrinsic(_)));
        if !is_call && !self.proofs.is_safe(e) {
            self.out
                .push(print::expr(self.program, self.comp, self.locals, e));
        }
    }
    fn stmt(&mut self, s: &Stmt) {
        read::walk_stmt(self, s);
        if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
            for step in &place.path {
                if let PlaceStep::Index(e) = step
                    && !self.proofs.is_index_safe(e)
                {
                    self.out.push(format!(
                        "[{}]",
                        print::expr(self.program, self.comp, self.locals, e)
                    ));
                }
            }
        }
        if matches!(s.kind, StmtKind::AssignOp(..)) && !self.proofs.is_update_safe(s) {
            self.out.push("update".into());
        }
    }
}

fn open(program: &Program, proofs: &Proofs<'_>, func: FuncId) -> Vec<String> {
    let f = &program.funcs[func];
    let FuncBody::Expr(body) = &f.body else {
        panic!("no body")
    };
    let comp = f.owner.map(|(comp, _)| comp);
    let mut open = Open {
        program,
        proofs,
        comp,
        locals: &f.locals,
        out: Vec::new(),
    };
    open.expr(body);
    open.out
}

fn at_least(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Ge, a, b)
}

fn both(a: Expr, b: Expr) -> Expr {
    make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL)
}

fn either(a: Expr, b: Expr) -> Expr {
    make(ExprKind::Or(Box::new(a), Box::new(b)), T::BOOL)
}

fn some(name: LocalId) -> Pattern {
    Pattern::Some(Box::new(bound(name)))
}

fn leave_if(cond: Expr, value: Expr) -> Stmt {
    discard(if_only(cond, steps(vec![ret(value)])))
}

/// `[0, 1, …]`
fn numbers(f: &mut Body<'_>, count: i32) -> Expr {
    f.list(T::INT, (0..count).map(int).collect())
}

/// `list[index] op= value`
fn update(list: LocalId, index: Expr, op: BinaryOp, value: Expr) -> Stmt {
    stmt(StmtKind::AssignOp(
        op,
        place_index(list, index, T::INT),
        value,
    ))
}

#[test]
fn positions_in_lists() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let ints = lib.ints;
    let params = [("xs", ints), ("a", T::INT), ("b", T::INT)];
    let mut list: Vec<(FuncId, &[&str])> = Vec::new();
    let mut add_func = |func, open| list.push((func, open));

    // The middle can't overflow either.
    let func = b.func("binary_search", &params, lib.maybe, |f| {
        let (lo, first) = f.var("lo", int(0));
        let (hi, second) = f.var("hi", lib.count(f, f.param(0)));
        let half = binary(BinaryOp::Div, sub(f.get(hi), f.get(lo)), int(2));
        let (mid, middle) = f.bind("mid", add(f.get(lo), half));
        let is_less = lt(lib.at(f, f.param(0), f.get(mid)), f.param(1));
        let go = if_else(
            is_less,
            steps(vec![assign(lo, add(f.get(mid), int(1)))]),
            steps(vec![assign(hi, f.get(mid))]),
        );
        let all = while_loop(lt(f.get(lo), f.get(hi)), vec![middle, discard(go)]);
        let is_found = both(
            lt(f.get(lo), lib.count(f, f.param(0))),
            eq(lib.at(f, f.param(0), f.get(lo)), f.param(1)),
        );
        let found = f.some(f.get(lo));
        block(
            vec![first, second, all],
            if_else(is_found, found, make(ExprKind::None, lib.maybe)),
        )
    });
    add_func(func, &[]);

    // (lo + hi) / 2 is below `hi` only when they are different. The sum can be too large.
    let halfway = |b: &mut Builder, op| {
        b.func("halfway", &params, T::INT, |f| {
            let (lo, hi) = (f.param(1), f.param(2));
            let mid = binary(BinaryOp::Div, add(lo.clone(), hi.clone()), int(2));
            let is_right = both(
                at_least(lo.clone(), int(0)),
                both(binary(op, lo, hi.clone()), {
                    binary(BinaryOp::Le, hi, lib.count(f, f.param(0)))
                }),
            );
            if_else(is_right, lib.at(f, f.param(0), mid), int(0))
        })
    };
    let func = halfway(&mut b, BinaryOp::Lt);
    add_func(func, &["a + b"]);
    let func = halfway(&mut b, BinaryOp::Le);
    add_func(func, &["a + b", "list.at#1(xs, (a + b) / 2)"]);

    let func = b.func("sum", &params, T::INT, |f| {
        let (sum, declare) = f.var("sum", int(0));
        let i = f.name("i", T::INT);
        let more = assign_op(BinaryOp::Add, sum, lib.at(f, f.param(0), f.get(i)));
        let all = for_range(i, int(0), lib.count(f, f.param(0)), vec![more]);
        block(vec![declare, all], f.get(sum))
    });
    add_func(func, &["update"]);

    // while i > 0 { i -= 1; … xs[i] }
    let func = b.func("backwards", &params, T::INT, |f| {
        let (i, first) = f.var("i", lib.count(f, f.param(0)));
        let (last, second) = f.var("last", int(0));
        let round = vec![
            assign_op(BinaryOp::Sub, i, int(1)),
            assign(last, lib.at(f, f.param(0), f.get(i))),
        ];
        block(
            vec![first, second, while_loop(lt(int(0), f.get(i)), round)],
            f.get(last),
        )
    });
    add_func(func, &[]);

    // Loops in loops: what each counts is known at any depth, and this doesn't take three times as long for every level. The
    // number that all of them change is only followed in the first few.
    let func = b.func("deep", &params, T::INT, |f| {
        let (sum, declare) = f.var("sum", int(0));
        let mut round: Vec<Stmt> = Vec::new();
        for _ in 0..14 {
            let i = f.name("i", T::INT);
            let item = lib.at(f, f.param(0), f.get(i));
            round.push(assign(sum, binary(BinaryOp::Rem, item, int(7))));
            round.push(assign(sum, add(f.get(sum), int(1))));
            round = vec![for_range(i, int(0), lib.count(f, f.param(0)), round)];
        }
        let all = std::iter::once(declare).chain(round);
        block(all.collect(), f.get(sum))
    });
    add_func(func, &[]);

    // Two ends that come together, and what is between them turned around.
    let func = b.func("reversed", &params, ints, |f| {
        let (ys, first) = f.var("ys", f.param(0));
        let (i, second) = f.var("i", int(0));
        let (j, third) = f.var("j", sub(lib.count(f, f.param(0)), int(1)));
        let (t, keep) = f.bind("t", lib.at(f, f.get(ys), f.get(i)));
        let set = |at, value| stmt(StmtKind::Assign(place_index(ys, at, T::INT), value));
        let round = vec![
            keep,
            set(f.get(i), lib.at(f, f.get(ys), f.get(j))),
            set(f.get(j), f.get(t)),
            assign_op(BinaryOp::Add, i, int(1)),
            assign_op(BinaryOp::Sub, j, int(1)),
        ];
        let all = while_loop(lt(f.get(i), f.get(j)), round);
        block(vec![first, second, third, all], f.get(ys))
    });
    add_func(func, &[]);

    let func = b.func("clamped", &params, T::INT, |f| {
        let leave = leave_if(f.call(lib.is_empty, vec![f.param(0)]), int(0));
        let end = sub(lib.count(f, f.param(0)), int(1));
        let i = f.call(lib.clamp, vec![f.param(1), int(0), end]);
        block(vec![leave], lib.at(f, f.param(0), i))
    });
    add_func(func, &[]);
    // An empty list has no position to clamp to.
    let func = b.func("clamped_too_far", &params, T::INT, |f| {
        let end = sub(lib.count(f, f.param(0)), int(1));
        let i = f.call(lib.clamp, vec![f.param(1), int(0), end]);
        lib.at(f, f.param(0), i)
    });
    add_func(
        func,
        &["list.at#1(xs, clamp#6(a, 0, list.count#0(xs) - 1))"],
    );

    let func = b.func("guarded", &params, T::INT, |f| {
        let outside = either(
            lt(f.param(1), int(0)),
            at_least(f.param(1), lib.count(f, f.param(0))),
        );
        block(
            vec![leave_if(outside, int(0))],
            lib.at(f, f.param(0), f.param(1)),
        )
    });
    add_func(func, &[]);

    // The first accesses stop, or the later ones are right.
    let func = b.func("swapped", &params, ints, |f| {
        let (ys, first) = f.var("ys", f.param(0));
        let (t, second) = f.bind("t", lib.at(f, f.get(ys), f.param(1)));
        let set = |at, value| stmt(StmtKind::Assign(place_index(ys, at, T::INT), value));
        let third = set(f.param(1), lib.at(f, f.get(ys), f.param(2)));
        let fourth = set(f.param(2), f.get(t));
        block(vec![first, second, third, fourth], f.get(ys))
    });
    add_func(func, &["list.at#1(ys, a)", "list.at#1(ys, b)"]);

    // if xs.index_of(a) is some(i) { xs[i] }
    let func = b.func("found", &params, T::INT, |f| {
        let i = f.name("i", T::INT);
        let found = f.call(lib.index_of, vec![f.param(0), f.param(1)]);
        match_on(
            found,
            vec![
                (some(i), lib.at(f, f.param(0), f.get(i))),
                (Pattern::None, int(-1)),
            ],
        )
    });
    add_func(func, &[]);

    // A loop whose list gets shorter in it, and one that starts from a longer list.
    let func = b.func("removed", &params, T::VOID, |f| {
        let (ys, declare) = f.var("ys", f.param(0));
        let i = f.name("i", T::INT);
        let round = vec![
            update(ys, f.get(i), BinaryOp::BitOr, int(1)),
            discard(f.call_mut(lib.remove, ys, vec![int(0)])),
        ];
        steps(vec![
            declare,
            for_range(i, int(0), lib.count(f, f.param(0)), round),
        ])
    });
    add_func(func, &["[i]"]);
    let func = b.func("grown", &params, T::VOID, |f| {
        let (ys, declare) = f.var("ys", f.param(0));
        let i = f.name("i", T::INT);
        let round = vec![
            discard(f.call_mut(lib.push, ys, vec![int(0)])),
            update(ys, f.get(i), BinaryOp::BitOr, int(1)),
        ];
        steps(vec![
            declare,
            for_range(i, int(0), lib.count(f, f.param(0)), round),
        ])
    });
    add_func(func, &[]);

    // for i in 0..<count { for j in 0..<i { xs[j], xs[i - j] } }
    let func = b.func("triangle", &params, T::INT, |f| {
        let (last, declare) = f.var("last", int(0));
        let (i, j) = (f.name("i", T::INT), f.name("j", T::INT));
        let round = vec![
            assign(last, lib.at(f, f.param(0), f.get(j))),
            assign(last, lib.at(f, f.param(0), sub(f.get(i), f.get(j)))),
        ];
        let inner = for_range(j, int(0), f.get(i), round);
        block(
            vec![
                declare,
                for_range(i, int(0), lib.count(f, f.param(0)), vec![inner]),
            ],
            f.get(last),
        )
    });
    add_func(func, &[]);

    let program = b.finish();
    let proofs = Proofs::of(&program);
    for (func, expected) in list {
        assert_eq!(
            open(&program, &proofs, func),
            expected,
            "{}",
            print::func(&program, func)
        );
    }
    // The library itself: nothing to check, whoever calls it.
    for func in [lib.pop, lib.index_of] {
        assert_eq!(open(&program, &proofs, func), [""; 0]);
    }
}

#[test]
fn arithmetic() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let params = [("xs", lib.ints), ("a", T::INT), ("b", T::INT)];
    let mut list: Vec<(FuncId, &[&str])> = Vec::new();
    let mut add_func = |func, open| list.push((func, open));

    // ((a % n) + n) % n is a position, although the sum can be too large.
    let func = b.func("around", &params, T::INT, |f| {
        let (n, declare) = f.bind("n", lib.count(f, f.param(0)));
        let rest = |a, b| binary(BinaryOp::Rem, a, b);
        let i = rest(add(rest(f.param(1), f.get(n)), f.get(n)), f.get(n));
        block(
            vec![declare, leave_if(eq(f.get(n), int(0)), int(0))],
            lib.at(f, f.param(0), i),
        )
    });
    add_func(func, &["(a % n) + n"]);

    // Bits: a digit is below 16, and a shift by `a & 31` is never too wide.
    let func = b.func("bits", &params, T::INT, |f| {
        let op = |op, a, b| binary(op, a, b);
        let digit = op(
            BinaryOp::BitAnd,
            op(BinaryOp::Shr, f.param(1), int(4)),
            int(15),
        );
        let shifted = op(
            BinaryOp::Shl,
            int(1),
            op(BinaryOp::BitAnd, f.param(2), int(31)),
        );
        let digits = numbers(f, 16);
        op(BinaryOp::BitXor, lib.at(f, digits, digit), shifted)
    });
    add_func(func, &[]);

    let func = b.func("divided", &params, T::INT, |f| {
        let half = binary(BinaryOp::Div, f.param(1), int(2));
        let negative = binary(BinaryOp::Div, f.param(1), int(-1));
        let unknown = binary(BinaryOp::Rem, half, f.param(2));
        let first = leave_if(eq(f.param(2), int(0)), negative);
        block(vec![first], unknown)
    });
    // The least `int` has no opposite, and -1 as a divisor of half of something is fine.
    add_func(func, &["a / -1"]);

    // match a { 0..<3 => three[a], n if n > 2 && n < 5 => five[n], 7 | 8 => 100 / (a - 6), _ => 0 }
    let func = b.func("matched", &params, T::INT, |f| {
        let n = f.name("n", T::INT);
        let (three, five) = (numbers(f, 3), numbers(f, 5));
        let number = |x: i32| Const::Int(x.into());
        let arms = vec![
            (
                Pattern::Range(number(0), number(3), true),
                lib.at(f, three, f.param(1)),
            ),
            (bound(n), lib.at(f, five, f.get(n))),
            (
                Pattern::Or(vec![Pattern::Const(number(7)), Pattern::Const(number(8))]),
                binary(BinaryOp::Div, int(100), sub(f.param(1), int(6))),
            ),
            (Pattern::Any, int(0)),
        ];
        let mut all = match_on(f.param(1), arms);
        if let ExprKind::Match(_, arms) = &mut all.kind {
            arms[1].guard = Some(both(lt(int(2), f.get(n)), lt(f.get(n), int(5))));
        }
        all
    });
    add_func(func, &[]);

    // while y != 0 { (x, y) = (y, x % y) }
    let func = b.func("divisor", &params, T::INT, |f| {
        let ((x, first), (y, second)) = (f.var("x", f.param(1)), f.var("y", f.param(2)));
        let (rest, third) = f.bind("rest", binary(BinaryOp::Rem, f.get(x), f.get(y)));
        let round = vec![third, assign(x, f.get(y)), assign(y, f.get(rest))];
        let all = while_loop(binary(BinaryOp::Ne, f.get(y), int(0)), round);
        block(vec![first, second, all], f.get(x))
    });
    add_func(func, &[]);

    // some = if b != 0 { b } else { 7 } is never 0, but if b != 0 { b } else { a } can be.
    let func = b.func("either_way", &params, T::INT, |f| {
        let is_first = binary(BinaryOp::Ne, f.param(2), int(0));
        let (some, first) = f.bind("some", if_else(is_first.clone(), f.param(2), int(7)));
        let (other, second) = f.bind("other", if_else(is_first, f.param(2), f.param(1)));
        let one = binary(BinaryOp::Rem, int(100), f.get(some));
        let two = binary(BinaryOp::Rem, int(100), f.get(other));
        block(vec![first, second], binary(BinaryOp::BitXor, one, two))
    });
    add_func(func, &["100 % other"]);

    // A sum that stays below a limit.
    let func = b.func("limited", &params, T::INT, |f| {
        let (sum, declare) = f.var("sum", int(0));
        let round = vec![assign_op(BinaryOp::Add, sum, int(3))];
        let all = while_loop(lt(f.get(sum), int(1000)), round);
        let more = add(f.get(sum), int(i32::MAX - 1002));
        block(vec![declare, all], more)
    });
    add_func(func, &[]);
    let program = b.finish();
    let proofs = Proofs::of(&program);
    for (func, expected) in list {
        assert_eq!(
            open(&program, &proofs, func),
            expected,
            "{}",
            print::func(&program, func)
        );
    }
    let FuncBody::Expr(Expr {
        kind: ExprKind::Block(_, Some(sum)),
        ..
    }) = &program.funcs[func].body
    else {
        panic!()
    };
    let ExprKind::Binary(_, sum, _) = &sum.kind else {
        panic!()
    };
    assert_eq!(
        proofs.range(sum),
        Some(Range {
            least: 1000,
            greatest: 1002
        })
    );
}

/// Facts that come from other functions and types.
#[test]
fn across_functions() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let ints = lib.ints;
    // struct Grid { width: int, cells: List<int> }: the only one who makes grids gives them 8 columns or 16.
    let grid = b.strukt("Grid", &[], &[("width", T::INT), ("cells", ints)]);
    let grid = b.struct_ty(grid);
    let new_grid = b.func("new_grid", &[("is_wide", T::BOOL)], grid, |f| {
        let cells = numbers(f, 4);
        make(
            ExprKind::Struct(vec![if_else(f.param(0), int(16), int(8)), cells]),
            grid,
        )
    });
    let row = b.func("row", &[("grid", grid), ("i", T::INT)], T::INT, |f| {
        binary(BinaryOp::Div, f.param(1), f.field(f.param(0), 0))
    });
    // depth(n) = if n <= 0 { 0 } else { min(depth(n - 1) + 1, 10) }
    let depth = b.declare("depth", &[("n", T::INT)], T::INT);
    b.define(depth, |f| {
        let deeper = f.call(depth, vec![sub(f.param(0), int(1))]);
        let limited = f.call(lib.min, vec![add(deeper, int(1)), int(10)]);
        if_else(binary(BinaryOp::Le, f.param(0), int(0)), int(0), limited)
    });
    // Only called with 1 and 5.
    let given = b.func("given", &[("n", T::INT)], T::INT, |f| {
        binary(BinaryOp::Div, int(100), f.param(0))
    });
    let is_small = b.func("is_small", &[("x", T::INT)], T::BOOL, |f| {
        both(at_least(f.param(0), int(0)), lt(f.param(0), int(10)))
    });
    let small = b.program.refined.push(Refined {
        name: "Small".into(),
        base: T::INT,
        condition: is_small,
        span: Span::default(),
    });
    let small = b.ty(Ty::Refined(small));
    // An export gets any `int`, but no `Small` that isn't one.
    let start = b.func("start", &[("n", T::INT), ("s", small)], T::INT, |f| {
        let new = f.call(new_grid, vec![lt(f.param(0), int(0))]);
        let (g, first) = f.bind("g", new);
        let ten = numbers(f, 11);
        let by_depth = lib.at(f, ten, f.call(depth, vec![f.param(0)]));
        let ten = numbers(f, 10);
        let by_small = lib.at(f, ten, convert(Conversion::Refine, f.param(1), T::INT));
        let all = [
            f.call(given, vec![int(1)]),
            f.call(given, vec![int(5)]),
            by_depth,
            by_small,
        ];
        let mut stmts = vec![first];
        stmts.extend(all.map(discard));
        block(stmts, f.call(row, vec![f.get(g), f.param(0)]))
    });
    // let ys = xs; ys.push(3); match ys.pop() { some(y) => y, none => panic("empty") }
    let popped = b.func("popped", &[("xs", ints)], T::INT, |f| {
        let (ys, first) = f.var("ys", f.param(0));
        let push = discard(f.call_mut(lib.push, ys, vec![int(3)]));
        let y = f.name("y", T::INT);
        let panic = make(ExprKind::Panic(Box::new(string("empty"))), T::NEVER);
        let arms = vec![(some(y), f.get(y)), (Pattern::None, panic)];
        block(
            vec![first, push],
            match_on(f.call_mut(lib.pop, ys, vec![]), arms),
        )
    });
    for func in [start, popped] {
        b.program.tests.push(Test {
            name: String::new(),
            func,
            services: Vec::new(),
            contexts: Vec::new(),
            span: Span::default(),
        });
    }
    let program = b.finish();
    let proofs = Proofs::of(&program);
    for func in [row, depth, given, start] {
        assert_eq!(
            open(&program, &proofs, func),
            [""; 0],
            "{}",
            print::func(&program, func)
        );
    }
    assert_eq!(open(&program, &proofs, popped), [""; 0]);
    let mut panics = 0;
    let FuncBody::Expr(body) = &program.funcs[popped].body else {
        panic!()
    };
    visit::each_expr(body, &mut |e| {
        if matches!(e.kind, ExprKind::Panic(_)) {
            assert!(!proofs.runs(e));
            panics += 1;
        }
    });
    assert_eq!(panics, 1);
}

/// Cells whose every change is known, read by views and handlers.
#[test]
fn components() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let c = b.component("Tabs");
    let page = b.state(c, "page", int(0));
    let given = b.prop(c, "given", T::INT, None);
    let zoom = b.state(c, "zoom", int(1));
    // Handlers: page = (page + 1) % 3, if page > 0 { page -= 1 }, zoom *= 2
    let next = b.method(c, ROOT, "next", &[], T::VOID, |_| {
        let next = binary(BinaryOp::Rem, add(cell(page, T::INT), int(1)), int(3));
        steps(vec![assign_cell(page, next)])
    });
    let change = |id, op, value| {
        stmt(StmtKind::AssignOp(
            op,
            Place {
                root: PlaceRoot::Cell(id),
                path: vec![],
                ty: T::INT,
            },
            value,
        ))
    };
    let back = b.method(c, ROOT, "back", &[], T::VOID, |_| {
        let back = steps(vec![change(page, BinaryOp::Sub, int(1))]);
        steps(vec![discard(if_only(lt(int(0), cell(page, T::INT)), back))])
    });
    let grow = b.method(c, ROOT, "grow", &[], T::VOID, |_| {
        steps(vec![change(zoom, BinaryOp::Mul, int(2))])
    });
    let text = |f: &mut Body<'_>, index| {
        let three = numbers(f, 3);
        convert(Conversion::ToString, lib.at(f, three, index), T::STR)
    };
    let shown = b.code(|f| text(f, cell(page, T::INT)));
    let unknown = b.code(|f| text(f, cell(given, T::INT)));
    let twice = b.code(|_| mul(cell(page, T::INT), int(2)));
    let twice = b.cell(c, "twice", T::INT, CellKind::Computed(twice));
    let five = b.code(|f| {
        let five = numbers(f, 5);
        convert(
            Conversion::ToString,
            lib.at(f, five, cell(twice, T::INT)),
            T::STR,
        )
    });
    for value in [shown, unknown, five] {
        let handlers = [next, back, grow].map(|func| Handler {
            event: HandlerEvent::Scene(EventId::Click),
            func,
            span: Span::default(),
        });
        b.view(
            c,
            ROOT,
            View::Node(Box::new(Node {
                kind: NodeKind::Text,
                comp: None,
                attrs: vec![Attr {
                    prop: PropId::Text,
                    value,
                }],
                rules: vec![],
                handlers: handlers.into(),
                gestures: vec![],
                is_root: true,
                children: vec![],
                span: Span::default(),
            })),
        );
    }
    let program = b.finish();
    let proofs = Proofs::of(&program);
    assert_eq!(open(&program, &proofs, next), [""; 0]);
    assert_eq!(open(&program, &proofs, back), [""; 0]);
    assert_eq!(open(&program, &proofs, grow), ["update"]);
    let open = program.comps[c].blocks[ROOT].views.iter().map(|view| {
        let View::Node(node) = view else { panic!() };
        let code = &node.attrs[0].value;
        let (program, proofs) = (&program, &proofs);
        let mut open = Open {
            program,
            proofs,
            comp: Some(c),
            locals: &code.locals,
            out: Vec::new(),
        };
        open.expr(&code.expr);
        open.out
    });
    let none: Vec<String> = Vec::new();
    assert_eq!(
        open.collect::<Vec<_>>(),
        [
            none.clone(),
            vec!["list.at#1([0, 1, 2], @given)".into()],
            none
        ]
    );
    let CellKind::Computed(code) = &program.comps[c].cells[twice].kind else {
        panic!()
    };
    assert_eq!(
        proofs.range(&code.expr),
        Some(Range {
            least: 0,
            greatest: 4
        })
    );
}
