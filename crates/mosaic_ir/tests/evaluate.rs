//! What constant evaluation gives, and what it leaves to the program.

use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    opt::{
        OptOptions,
        evaluate::{Evaluator, Outcome},
        opt,
    },
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

/// Evaluates the constant that `make` returns, and shows what is left of it.
fn left(make: impl FnOnce(&mut Builder) -> Expr) -> String {
    let mut b = Builder::new();
    let value = make(&mut b);
    let value = b.code(|_| value);
    let id = b.global("x", value.expr.clone());
    b.program.globals[id].value = value;
    let program = b.finish();
    assert_valid(&program, Stage::Mono);
    let after = opt(program, &OptOptions::default());
    assert_valid(&after, Stage::Mono);
    let code = &after.globals[id].value;
    print::expr(&after, None, &code.locals, &code.expr)
}

#[track_caller]
fn gives(expected: &str, make: impl FnOnce(&mut Builder) -> Expr) {
    assert_eq!(left(make), expected);
}

fn number(value: i128, ty: TyId) -> Expr {
    make(ExprKind::Const(Const::Int(value)), ty)
}

/// Calls an intrinsic with these arguments.
fn intrinsic(b: &mut Builder, name: &str, args: Vec<Expr>, ret: TyId) -> Expr {
    let params: Vec<(&str, TyId)> = args.iter().map(|a| ("p", a.ty)).collect();
    let f = b.intrinsic(name, &params, ret);
    make(ExprKind::Call(f, vec![], args), ret)
}

#[test]
fn integers() {
    use BinaryOp::*;
    let check = |op, a, b, ty, expected| {
        // Bits are counted with an `int`.
        let amount = if matches!(op, Shl | Shr) { T::INT } else { ty };
        gives(expected, |_| binary(op, number(a, ty), number(b, amount)));
    };
    check(Rem, -7, 3, T::INT, "-1");
    check(Div, -7, 3, T::INT, "-2");
    check(Div, 1, 0, T::INT, "1 / 0");
    check(Div, i32::MIN.into(), -1, T::INT, "-2147483648 / -1");
    check(Rem, i32::MIN.into(), -1, T::INT, "0");
    check(Shl, 1, 31, T::INT, "-2147483648");
    check(Shl, 1, 32, T::INT, "1 << 32");
    check(Shr, -8, 1, T::INT, "-4");
    check(Add, i32::MAX.into(), 1, T::INT64, "2147483648:int64");
    check(
        Add,
        i64::MAX.into(),
        1,
        T::INT64,
        "9223372036854775807:int64 + 1:int64",
    );
    check(Add, 200, 55, T::UINT8, "255:uint8");
    check(Add, 200, 56, T::UINT8, "200:uint8 + 56:uint8");
    check(Sub, 0, 1, T::UINT8, "0:uint8 - 1:uint8");
    check(Shl, 0x81, 1, T::UINT8, "2:uint8");
    check(BitXor, -1, 5, T::INT, "-6");
    gives("-(-2147483648)", |_| unary(UnaryOp::Neg, int(i32::MIN)));
}

#[test]
fn numbers_that_fit() {
    let check = |name: &str, value: Expr, ty, expected: &str| {
        gives(expected, |b| {
            let maybe = b.optional(ty);
            intrinsic(b, name, vec![value], maybe)
        });
    };
    let long = |i: i64| number(i.into(), T::INT64);
    check("uint8.from", long(255), T::UINT8, "some(255:uint8)");
    check("uint8.from", long(256), T::UINT8, "none");
    check("uint8.from", long(-1), T::UINT8, "none");
    check(
        "int64.to_int",
        long(i32::MIN.into()),
        T::INT,
        "some(-2147483648)",
    );
    check("int64.to_int", long(1 << 31), T::INT, "none");
    check(
        "int64.from",
        float(-9_223_372_036_854_775_808.0),
        T::INT64,
        "some(-9223372036854775808:int64)",
    );
    // Not the greatest `int64`, but one more.
    check(
        "int64.from",
        float(9_223_372_036_854_775_807.0),
        T::INT64,
        "none",
    );
    check("int64.from", float(0.5), T::INT64, "none");
    check("int64.from", float(-0.0), T::INT64, "some(0:int64)");
    check("int64.from", float(f64::NAN), T::INT64, "none");
    check("int.from", float(f64::INFINITY), T::INT, "none");
}

#[test]
fn floats() {
    let single = |f: f32| make(ExprKind::Const(Const::Float(f.into())), T::FLOAT32);
    // Computed in single precision.
    gives(&format!("{:?}:float32", f64::from(0.1f32 + 0.2f32)), |_| {
        add(single(0.1), single(0.2))
    });
    gives("inf:float32", |_| mul(single(f32::MAX), single(2.0)));
    gives("NaN", |_| binary(BinaryOp::Rem, float(1.0), float(0.0)));
    gives("-0.0", |_| binary(BinaryOp::Rem, float(-4.0), float(2.0)));
    gives("16777216.0:float32", |_| {
        convert(Conversion::IntToFloat, int(16_777_217), T::FLOAT32)
    });
    gives("3", |b| {
        intrinsic(b, "float.round", vec![float(2.5)], T::INT)
    });
    gives("-3", |b| {
        intrinsic(b, "float.round", vec![float(-2.5)], T::INT)
    });
    // Too large for an `int`.
    assert!(
        left(|b| intrinsic(b, "float.round", vec![float(1e10)], T::INT)).contains("float.round")
    );
}

#[test]
fn text() {
    let count = |s: &'static str| {
        move |b: &mut Builder| intrinsic(b, "string.count", vec![string(s)], T::INT)
    };
    // Characters, not bytes.
    gives("4", count("é👩ab"));
    gives("\"👩a\"", |b| {
        intrinsic(
            b,
            "string.slice",
            vec![string("é👩ab"), int(1), int(3)],
            T::STR,
        )
    });
    gives("\"\"", |b| {
        intrinsic(
            b,
            "string.slice",
            vec![string("abc"), int(3), int(1)],
            T::STR,
        )
    });
    gives("\"ABC\"", |b| {
        intrinsic(b, "string.upper", vec![string("aBc")], T::STR)
    });
    // Depends on the version of Unicode, so every backend does it the same way while running.
    assert!(
        left(|b| intrinsic(b, "string.upper", vec![string("ß")], T::STR)).contains("string.upper")
    );
    gives("\"1.0 and 0.1\"", |_| {
        let show = |f| convert(Conversion::ToString, float(f), T::STR);
        make(
            ExprKind::Concat(vec![string(""), string("1.0 and "), show(0.1)]),
            T::STR,
        )
    });
}

#[test]
fn collections() {
    let list = |b: &mut Builder, items: &[i32]| {
        let ty = b.list(T::INT);
        make(ExprKind::List(items.iter().map(|i| int(*i)).collect()), ty)
    };
    gives("[1, 2, 3]", |b| {
        let (first, second) = (list(b, &[1]), list(b, &[2, 3]));
        let ty = first.ty;
        intrinsic(b, "list.concat", vec![first, second], ty)
    });
    gives("2", |b| {
        let xs = list(b, &[1, 2]);
        intrinsic(b, "list.at", vec![xs, int(1)], T::INT)
    });
    assert!(
        left(|b| {
            let xs = list(b, &[1, 2]);
            intrinsic(b, "list.at", vec![xs, int(2)], T::INT)
        })
        .contains("list.at")
    );
    // The last value of a key counts, in the place of the first.
    let map = |b: &mut Builder| {
        let ty = b.ty(Ty::Map(T::STR, T::INT));
        let entries = [("a", 1), ("b", 2), ("a", 3)].map(|(k, v)| (string(k), int(v)));
        make(ExprKind::Map(entries.into()), ty)
    };
    gives("[3, 2]", |b| {
        let (map, ints) = (map(b), b.list(T::INT));
        intrinsic(b, "map.values", vec![map], ints)
    });
    gives("some(2)", |b| {
        let (map, maybe) = (map(b), b.optional(T::INT));
        intrinsic(b, "map.get", vec![map, string("b")], maybe)
    });
    // The same in a literal of a set.
    gives("2", |b| {
        let mut set = list(b, &[2, 1, 2]);
        set.ty = b.ty(Ty::Set(T::INT));
        intrinsic(b, "set.count", vec![set], T::INT)
    });
    gives("[2, 1]", |b| {
        let (xs, set) = (list(b, &[2, 1, 2]), b.ty(Ty::Set(T::INT)));
        let set = intrinsic(b, "set.from", vec![xs], set);
        let ints = b.list(T::INT);
        intrinsic(b, "set.to_list", vec![set], ints)
    });
}

#[test]
fn refinements() {
    let check = |value: i32| {
        move |b: &mut Builder| {
            let small = b.func("small", &[("x", T::INT)], T::BOOL, |f| {
                lt(f.param(0), int(10))
            });
            let refined = b.program.refined.push(Refined {
                name: "Small".into(),
                base: T::INT,
                condition: small,
                span: Span::default(),
            });
            let ty = b.ty(Ty::Refined(refined));
            let maybe = b.optional(ty);
            make(ExprKind::CheckRefined(refined, Box::new(int(value))), maybe)
        }
    };
    gives("none", check(10));
    assert!(left(check(9)).starts_with("some(9"), "{}", left(check(9)));
}

#[test]
fn functions() {
    // Recursion, closures with captures, and a value changed in place.
    gives("55", |b| {
        let fib = b.declare("fib", &[("n", T::INT)], T::INT);
        b.define(fib, |f| {
            let before = |n| f.call(fib, vec![sub(f.param(0), int(n))]);
            if_else(
                lt(f.param(0), int(2)),
                f.param(0),
                add(before(1), before(2)),
            )
        });
        make(ExprKind::Call(fib, vec![], vec![int(10)]), T::INT)
    });
    // More than there is time for.
    assert!(
        left(|b| {
            let fib = b.declare("fib", &[("n", T::INT)], T::INT);
            b.define(fib, |f| {
                let before = |n| f.call(fib, vec![sub(f.param(0), int(n))]);
                if_else(
                    lt(f.param(0), int(2)),
                    f.param(0),
                    add(before(1), before(2)),
                )
            });
            make(ExprKind::Call(fib, vec![], vec![int(40)]), T::INT)
        })
        .contains("fib")
    );
    // No stack is large enough for this.
    assert!(
        left(|b| {
            let deep = b.declare("deep", &[("n", T::INT)], T::INT);
            b.define(deep, |f| {
                let next = f.call(deep, vec![add(f.param(0), int(1))]);
                add(int(1), next)
            });
            make(ExprKind::Call(deep, vec![], vec![int(0)]), T::INT)
        })
        .contains("deep")
    );
    gives("6", |b| {
        let ints = b.list(T::INT);
        let push = b.intrinsic("list.push", &[("self", ints), ("item", T::INT)], T::VOID);
        b.program.funcs[push].inout_self = true;
        let count = b.intrinsic("list.count", &[("self", ints)], T::INT);
        let f = b.func("f", &[], T::INT, |f| {
            let empty = f.list(T::INT, vec![]);
            let (xs, declare) = f.var("xs", empty);
            let i = f.name("i", T::INT);
            let push = f.call_mut(push, xs, vec![f.get(i)]);
            let fill = for_range(i, int(3), int(9), vec![discard(push)]);
            block(vec![declare, fill], f.call(count, vec![f.get(xs)]))
        });
        make(ExprKind::Call(f, vec![], vec![]), T::INT)
    });
}

#[test]
fn a_condition_can_be_asked_about_a_value_with_names_inside() {
    let mut b = Builder::new();
    let small = b.func("small", &[("n", T::INT)], T::BOOL, |f| {
        lt(f.param(0), int(6))
    });
    let value = |b: &mut Builder, n: i32| {
        b.code(|f| {
            let (x, set) = f.bind("x", int(n));
            block(vec![set], add(f.get(x), int(1)))
        })
    };
    let (yes, no) = (value(&mut b, 4), value(&mut b, 5));
    let program = b.finish();
    let mut evaluator = Evaluator::new(&program, 1000);
    assert_eq!(evaluator.holds(small, &yes.expr), (Outcome::Done, true));
    assert_eq!(evaluator.holds(small, &no.expr), (Outcome::Done, false));
}

/// The value is a piece of a function, which can have locals of its own and use others.
#[test]
fn conditions_of_values_with_locals() {
    let mut b = Builder::new();
    let is_small = b.func("Small.condition", &[("self", T::INT)], T::BOOL, |f| {
        lt(f.param(0), int(5))
    });
    let mut values = Vec::new();
    b.func("f", &[("n", T::INT)], T::INT, |f| {
        let (x, let_x) = f.bind("x", int(3));
        let y = f.name("y", T::INT);
        let twice = match_on(
            add(f.get(x), int(1)),
            vec![(bound(y), add(f.get(y), f.get(y)))],
        );
        let (z, var_z) = f.var("z", f.param(0));
        values = vec![
            block(vec![let_x.clone()], f.get(x)),
            block(vec![let_x], twice),
            block(vec![var_z, assign(z, int(1))], f.get(z)),
            f.param(0),
        ];
        int(0)
    });
    let program = b.finish();
    let mut evaluator = Evaluator::new(&program, 1000);
    let found = values.iter().map(|value| evaluator.holds(is_small, value));
    let unknown = (Outcome::Unknown, false);
    assert_eq!(
        found.collect::<Vec<_>>(),
        [
            (Outcome::Done, true),
            (Outcome::Done, false),
            unknown.clone(),
            unknown
        ]
    );
}
