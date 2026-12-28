//! What must be proved about programs that people write, and what must stay open. For each function, the operations with a
//! check that a backend has to keep.

#[path = "common/open.rs"]
mod common;

use common::{at_least, both, either, leave_if, library, numbers, open, some, update};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    proofs::{Proofs, Range},
    *,
};

type T = TypeTable;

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
        count: None,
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
    // Where the letters of `query` are in `letters`, in order. Only called with two letters, so there is a bound at once that no
    // round changes: from there, nothing may go on to the end of the type.
    let score = b.func(
        "score",
        &[("letters", ints), ("query", ints)],
        T::INT,
        |f| {
            let (from, first) = f.var("from", int(0));
            let (previous, second) = f.var("previous", int(-2));
            let wanted = f.name("wanted", T::INT);
            let (at, third) = f.var("at", f.get(from));
            let is_other = binary(
                BinaryOp::Ne,
                lib.at(f, f.param(0), f.get(at)),
                f.get(wanted),
            );
            let go = both(lt(f.get(at), lib.count(f, f.param(0))), is_other);
            let is_over = eq(f.get(at), lib.count(f, f.param(0)));
            let round = vec![
                third,
                while_loop(go, vec![assign_op(BinaryOp::Add, at, int(1))]),
                leave_if(is_over, int(-1)),
                discard(eq(f.get(at), add(f.get(previous), int(1)))),
                assign(previous, f.get(at)),
                assign(from, add(f.get(at), int(1))),
            ];
            let all = for_each(wanted, f.param(1), round);
            block(vec![first, second, all], f.get(previous))
        },
    );
    let scored = b.func("scored", &[("n", T::INT)], T::INT, |f| {
        let [letters, query] = [(); 2].map(|()| f.list(T::INT, vec![int(1), f.param(0)]));
        f.call(score, vec![letters, query])
    });
    for func in [start, popped, scored] {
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
    for func in [row, depth, given, start, score] {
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

/// `for (i, x) in xs.enumerated() { most = i }`, then `most + 1`: what is in a list is below its count while the loop that makes
/// it goes on, and stays below the greatest count there is.
#[test]
fn items_of_lists() {
    let mut b = Builder::new();
    let lib = library(&mut b);
    let pair = b.tuple(&[T::INT, T::INT]);
    let pairs = b.list(pair);
    let item = ("item", pair);
    let push = b.intrinsic("list.push", &[("self", pairs), item], T::VOID);
    b.program.funcs[push].inout_self = true;
    let params = [("xs", lib.ints)];
    let enumerated = b.func("enumerated", &params, pairs, |f| {
        let empty = make(ExprKind::List(vec![]), pairs);
        let (out, first) = f.var("out", empty);
        let i = f.name("i", T::INT);
        let item = lib.at(f, f.param(0), f.get(i));
        let both = make(ExprKind::Tuple(vec![f.get(i), item]), pair);
        let more = discard(f.call_mut(push, out, vec![both]));
        let all = for_range(i, int(0), lib.count(f, f.param(0)), vec![more]);
        block(vec![first, all], f.get(out))
    });
    let last = b.func("last", &params, T::INT, |f| {
        let (most, first) = f.var("most", int(0));
        let i = f.name("i", T::INT);
        let each = stmt(StmtKind::For {
            pattern: Pattern::Tuple(vec![bound(i), Pattern::Any]),
            iter: Iter::Value(f.call(enumerated, vec![f.param(0)])),
            body: steps(vec![assign(most, f.get(i))]),
        });
        block(vec![first, each], add(f.get(most), int(1)))
    });
    let program = b.finish();
    let proofs = Proofs::of(&program);
    for func in [enumerated, last] {
        assert_eq!(open(&program, &proofs, func), [""; 0]);
    }
}

/// `for i in 0..<xs.count { xs[i]; open = [.a(open), .b(open), …] }` with `enum Block { a(List<Block>) b(List<Block>) … }`, as in a reader of texts
/// with quotes and lists in each other. What is known about `open` would be six times as much after each round. It has to end, and not to forget
/// what has nothing to do with it.
#[test]
fn values_inside_of_themselves() {
    let mut b = Builder::new();
    let lib = library(&mut b);
    let names = ["a", "b", "c", "d", "e", "f"];
    let id = b.enumeration("Block", &[], &names.map(|name| (name, &[][..])));
    let ty = b.enum_ty(id);
    let blocks = b.list(ty);
    for case in &mut b.program.enums[id].cases {
        case.payload = vec![(None, blocks)];
    }
    let func = b.func("nest", &[("xs", lib.ints)], blocks, |f| {
        let empty = make(ExprKind::List(vec![]), blocks);
        let (open, first) = f.var("open", empty);
        let i = f.name("i", T::INT);
        let item = discard(lib.at(f, f.param(0), f.get(i)));
        let cases = (0..6).map(|case| make(ExprKind::Variant(case, vec![f.get(open)]), ty));
        let next = make(ExprKind::List(cases.collect()), blocks);
        let count = lib.count(f, f.param(0));
        let all = for_range(i, int(0), count, vec![item, assign(open, next)]);
        block(vec![first, all], f.get(open))
    });
    let program = b.finish();
    let proofs = Proofs::of(&program);
    assert_eq!(open(&program, &proofs, func), [""; 0]);
}
