//! What constant evaluation gives, and what it leaves to the program.

use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    opt::{
        OptOptions,
        evaluate::{Evaluator, MOST_WORK, Outcome, Why},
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
    gives("\"STRASSE ÉŸ ЖЁ ΛΣ Ა\"", |b| {
        intrinsic(b, "string.upper", vec![string("straße éÿ жё λς ა")], T::STR)
    });
    gives("\"GRÖSSE – CƠM, ভ, 日本 🧑\"", |b| {
        let text = string("Größe – cơm, ভ, 日本 🧑");
        intrinsic(b, "string.upper", vec![text], T::STR)
    });
    // Depends on the version of Unicode, so every backend does it the same way while running.
    assert!(
        left(|b| intrinsic(b, "string.upper", vec![string("ƛ")], T::STR)).contains("string.upper")
    );
    gives("\"λ\"", |b| {
        intrinsic(b, "string.lower", vec![string("Λ")], T::STR)
    });
    gives("\"σ\"", |b| {
        intrinsic(b, "string.lower", vec![string("Σ")], T::STR)
    });
    // Whether it is `σ` or `ς` depends on what else belongs to a word.
    assert!(
        left(|b| intrinsic(b, "string.lower", vec![string("ΑΣ")], T::STR)).contains("string.lower")
    );
    let bytes = |b: &mut Builder, bytes: &[u8]| {
        let ty = b.list(T::UINT8);
        make(ExprKind::Const(Const::Bytes(bytes.into())), ty)
    };
    let text_of = |b: &mut Builder, bytes: Expr| {
        let maybe = b.optional(T::STR);
        intrinsic(b, "string.from_bytes", vec![bytes], maybe)
    };
    gives("some(\"é\")", |b| {
        let ty = b.list(T::UINT8);
        let bytes = intrinsic(b, "string.to_bytes", vec![string("é")], ty);
        text_of(b, bytes)
    });
    gives("none", |b| {
        let half = bytes(b, &[0xc3]);
        text_of(b, half)
    });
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
    let check = |value: i32, condition: fn(Expr) -> Expr| {
        move |b: &mut Builder| {
            let condition = b.func("condition", &[("x", T::INT)], T::BOOL, |f| {
                condition(f.param(0))
            });
            let refined = b.program.refined.push(Refined {
                name: "Refined".into(),
                base: T::INT,
                condition,
                span: Span::default(),
                count: None,
            });
            let ty = b.ty(Ty::Refined(refined));
            let maybe = b.optional(ty);
            make(ExprKind::CheckRefined(refined, Box::new(int(value))), maybe)
        }
    };
    let small = |x| lt(x, int(10));
    gives("none", check(10, small));
    let nine = left(check(9, small));
    assert!(nine.starts_with("some(9"), "{nine}");
    // A condition that stops isn't true.
    let far = |x| lt(int(1), binary(BinaryOp::Div, int(10), x));
    gives("none", check(0, far));
    let three = left(check(3, far));
    assert!(three.starts_with("some(3"), "{three}");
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

/// What the checker hears about the constant that `make` returns.
fn outcome(make: impl FnOnce(&mut Builder) -> Expr) -> Outcome {
    let mut b = Builder::new();
    let value = make(&mut b);
    let id = b.global("x", value);
    let program = b.finish();
    assert_valid(&program, Stage::Mono);
    let found = Evaluator::new(&program, MOST_WORK).globals([id]);
    found.into_iter().find(|(of, _)| *of == id).unwrap().1
}

#[track_caller]
fn stops(expected: Why, make: impl FnOnce(&mut Builder) -> Expr) {
    match outcome(make) {
        Outcome::Stops(_, why) => assert_eq!(why, expected),
        other => panic!("{other:?}"),
    }
}

/// `[k1: 1, k2: 2, …]`
fn numbered(b: &mut Builder, keys: Vec<Expr>) -> Expr {
    let ty = b.ty(Ty::Map(keys[0].ty, T::INT));
    let entries = keys.into_iter().zip((1..).map(int)).collect();
    make(ExprKind::Map(entries), ty)
}

/// Everything that has `==` can be a key: lists, floats, maps and sets too.
#[test]
fn every_kind_of_key() {
    let list = |b: &mut Builder, items: Vec<Expr>| {
        let ty = b.list(items[0].ty);
        make(ExprKind::List(items), ty)
    };
    // `values` of a map with these keys, which says which of them are the same.
    let values = |b: &mut Builder, keys: Vec<Expr>| {
        let (map, result) = (numbered(b, keys), b.list(T::INT));
        intrinsic(b, "map.values", vec![map], result)
    };
    gives("[3, 2]", |b| {
        let keys = [&[1][..], &[1, 2], &[1]].map(|k| k.iter().map(|i| int(*i)).collect());
        let keys = keys.map(|items| list(b, items)).into();
        values(b, keys)
    });
    // NaN is the same key as itself, and so are both zeros.
    gives("[4, 2, 5]", |b| {
        let keys = [f64::NAN, 0.0, 1.0, f64::NAN, 1.0].map(float).into();
        values(b, keys)
    });
    gives("[2, 4]", |b| {
        let keys = [0.0, -0.0, f64::NAN, -f64::NAN].map(|f| list(b, vec![float(f)]));
        values(b, keys.into())
    });
    // The order of a set doesn't count.
    gives("[2, 3]", |b| {
        let keys = [[1, 2], [2, 1], [2, 3]].map(|items| {
            let mut set = list(b, items.map(int).into());
            set.ty = b.ty(Ty::Set(T::INT));
            set
        });
        values(b, keys.into())
    });
}

#[test]
fn equality_of_collections() {
    let map = |b: &mut Builder, entries: [(i32, f64); 2]| {
        let ty = b.ty(Ty::Map(T::INT, T::FLOAT));
        let entries = entries.map(|(k, v)| (int(k), float(v)));
        make(ExprKind::Map(entries.into()), ty)
    };
    let same = |a, b| move |by: &mut Builder| eq(map(by, a), map(by, b));
    gives("true", same([(1, 0.0), (2, 2.0)], [(2, 2.0), (1, -0.0)]));
    gives("false", same([(1, 1.0), (2, 2.0)], [(1, 1.0), (3, 2.0)]));
    let nan = [(1, f64::NAN), (2, 2.0)];
    gives("false", same(nan, nan));
}

/// A `list.push` that a body can use.
fn push(b: &mut Builder, item: TyId) -> FuncId {
    let items = b.list(item);
    let push = b.intrinsic("list.push", &[("self", items), ("item", item)], T::VOID);
    b.program.funcs[push].inout_self = true;
    push
}

/// What a block defers happens after its value is known, the last first, however it is left.
#[test]
fn defer() {
    let deferred = |b: &mut Builder, leave: bool| {
        let (push, ints) = (push(b, T::INT), b.list(T::INT));
        let f = b.func("f", &[], ints, |f| {
            let empty = f.list(T::INT, vec![]);
            let (xs, declare) = f.var("xs", empty);
            let i = f.name("i", T::INT);
            let add = |f: &Body<'_>, i| discard(f.call_mut(push, xs, vec![i]));
            let later = |f: &Body<'_>, i| {
                stmt(StmtKind::Defer(steps(vec![add(f, mul(f.get(i), int(10)))])))
            };
            let round = vec![
                later(f, i),
                discard(if_only(
                    lt(int(1), f.get(i)),
                    steps(vec![stmt(StmtKind::Continue)]),
                )),
                add(f, f.get(i)),
            ];
            let rounds = for_range(i, int(1), int(4), round);
            // Too late for the value.
            let first = stmt(StmtKind::Defer(steps(vec![add(f, int(7))])));
            let left = leave.then(|| ret(f.get(xs)));
            let stmts = [declare, first, rounds].into_iter().chain(left).collect();
            block(stmts, f.get(xs))
        });
        make(ExprKind::Call(f, vec![], vec![]), ints)
    };
    gives("[1, 10, 20, 30]", |b| deferred(b, false));
    gives("[1, 10, 20, 30]", |b| deferred(b, true));
}

#[test]
fn constants_that_stop_say_why() {
    let panics = |b: &mut Builder| {
        let message = Box::new(string("no"));
        let f = b.func("f", &[], T::INT, |_| {
            make(ExprKind::Panic(message), T::NEVER)
        });
        make(ExprKind::Call(f, vec![], vec![]), T::INT)
    };
    stops(Why::Panic("no".into()), panics);
    // Also behind something that is seldom a key.
    stops(Why::Panic("no".into()), |b| {
        let keys = [1.0, 2.0].map(|f| {
            let ty = b.list(T::FLOAT);
            make(ExprKind::List(vec![float(f)]), ty)
        });
        let map = numbered(b, keys.into());
        let count = intrinsic(b, "map.count", vec![map], T::INT);
        add(count, panics(b))
    });
    // Behind much work.
    stops(Why::DividesByZero, |b| {
        let slow = b.func("slow", &[], T::INT, |f| {
            let (sum, declare) = f.var("sum", int(0));
            let i = f.name("i", T::INT);
            let odd = binary(BinaryOp::BitAnd, f.get(i), int(1));
            let step = assign(sum, binary(BinaryOp::BitXor, f.get(sum), odd));
            let rounds = for_range(i, int(0), int(1_000_000), vec![step]);
            block(vec![declare, rounds], f.get(sum))
        });
        let slow = make(ExprKind::Call(slow, vec![], vec![]), T::INT);
        binary(BinaryOp::Div, int(1), slow)
    });
}

/// As many calls inside each other as a program can have when it runs, and no more.
#[test]
fn deep_calls() {
    let down = |calls: i32| {
        move |b: &mut Builder| {
            let down = b.declare("down", &[("n", T::INT)], T::INT);
            b.define(down, |f| {
                let next = f.call(down, vec![sub(f.param(0), int(1))]);
                if_else(lt(f.param(0), int(1)), int(0), add(int(1), next))
            });
            make(ExprKind::Call(down, vec![], vec![int(calls)]), T::INT)
        }
    };
    gives("9999", down(9_999));
    stops(Why::TooDeep, down(10_000));
    stops(Why::TooDeep, down(i32::MAX));
}

#[test]
fn quantifiers() {
    // The names, all of the type of the items, and what `where` and the braces say.
    type Parts = fn(&[Expr]) -> (Option<Expr>, Expr);
    let quantifier = |exists, items: &[i32], count: u32, parts: Parts| {
        let items = items.to_vec();
        move |b: &mut Builder| {
            let f = b.func("f", &[], T::BOOL, |f| {
                let names: Vec<_> = (0..count).map(|_| f.name("n", T::INT)).collect();
                let values: Vec<_> = names.iter().map(|name| f.get(*name)).collect();
                let (filter, body) = parts(&values);
                let domain = f.list(T::INT, items.iter().map(|i| int(*i)).collect());
                let q = Quantifier {
                    exists,
                    names,
                    domain,
                    filter,
                    body,
                };
                make(ExprKind::Quantifier(Box::new(q)), T::BOOL)
            });
            make(ExprKind::Call(f, vec![], vec![]), T::BOOL)
        }
    };
    let less: Parts = |n| (None, lt(n[0].clone(), int(3)));
    gives("true", quantifier(false, &[], 1, less));
    gives("false", quantifier(true, &[], 1, less));
    gives("true", quantifier(false, &[1, 2], 1, less));
    gives("false", quantifier(false, &[1, 3], 1, less));
    gives("true", quantifier(true, &[3, 1], 1, less));
    gives("false", quantifier(true, &[3, 4], 1, less));
    let nothing: Parts = |_| (Some(boolean(false)), boolean(true));
    gives("true", quantifier(false, &[5], 2, nothing));
    gives("false", quantifier(true, &[5], 2, nothing));
    // Every pair of two that aren't the same: 4 - 1 is the only one that divides by zero, and comes after 1 - 4.
    let pairs: Parts = |n| {
        let (a, b) = (n[0].clone(), n[1].clone());
        let differs = binary(BinaryOp::Ne, a.clone(), b.clone());
        let part = binary(BinaryOp::Div, int(1), sub(sub(a, b), int(3)));
        (Some(differs), lt(part, int(1)))
    };
    gives("true", quantifier(true, &[1, 4], 2, pairs));
    stops(Why::DividesByZero, quantifier(false, &[1, 4], 2, pairs));
}

/// `json.encode(value, pretty)`.
fn encoded(b: &mut Builder, value: Expr, pretty: bool) -> Expr {
    intrinsic(b, "json.encode", vec![value, boolean(pretty)], T::STR)
}

#[test]
fn json() {
    let some = |value: Expr, ty| make(ExprKind::Some(Box::new(value)), ty);
    let thing = |b: &mut Builder, pretty| {
        let maybe = b.optional(T::INT);
        let twice = b.optional(maybe);
        let kind = b.enumeration(
            "Kind",
            &[],
            &[
                ("plain", &[]),
                ("one", &[T::FLOAT]),
                ("named", &[T::INT, T::CHAR]),
            ],
        );
        b.program.enums[kind].cases[2].payload[0].0 = Some("a".into());
        let kind = b.enum_ty(kind);
        let kinds = b.list(kind);
        let map = b.ty(Ty::Map(T::INT, twice));
        let fields = [
            ("left_out", maybe),
            ("text", T::STR),
            ("kinds", kinds),
            ("map", map),
            ("color", T::COLOR),
            ("wide", T::PX),
        ];
        let id = b.strukt("Thing", &[], &fields);
        let variant = |case, parts| make(ExprKind::Variant(case, parts), kind);
        let letter = make(ExprKind::Const(Const::Char('é')), T::CHAR);
        let all = vec![
            variant(0, vec![]),
            variant(1, vec![float(0.1)]),
            variant(2, vec![int(7), letter]),
        ];
        let nothing = || make(ExprKind::None, maybe);
        let entries = vec![
            (int(3), some(nothing(), twice)),
            (int(-1), some(some(int(4), maybe), twice)),
        ];
        let fields = vec![
            nothing(),
            string("\"\\\n\u{1}/"),
            make(ExprKind::List(all), kinds),
            make(ExprKind::Map(entries), map),
            color(0xff80_00ff),
            px(f64::INFINITY),
        ];
        let ty = b.struct_ty(id);
        let value = make(ExprKind::Struct(fields), ty);
        encoded(b, value, pretty)
    };
    let text = r##"{"text":"\"\\\n\u0001/","kinds":["plain",{"one":0.1},{"named":{"a":7,"1":"é"}}],"map":{"3":null,"-1":4},"color":"#ff8000","wide":null}"##;
    gives(&format!("{text:?}"), |b| thing(b, false));
    gives(r#""[\n  1,\n  []\n]""#, |b| {
        let empty = b.list(T::INT);
        let ty = b.tuple(&[T::INT, empty]);
        let value = ExprKind::Tuple(vec![int(1), make(ExprKind::List(vec![]), empty)]);
        encoded(b, make(value, ty), true)
    });
}

/// A struct of the library that is a text in JSON.
fn moment(b: &mut Builder, name: &str, parts: &[(&str, TyId)]) -> TyId {
    let id = b.strukt(name, &[], parts);
    b.program.lang.structs.push((name.into(), id));
    b.struct_ty(id)
}

fn instant(b: &mut Builder) -> TyId {
    moment(b, "Instant", &[("ms", T::FLOAT)])
}

fn date(b: &mut Builder) -> TyId {
    let parts = [("year", T::INT), ("month", T::INT), ("day", T::INT)];
    moment(b, "Date", &parts)
}

fn time(b: &mut Builder) -> TyId {
    let parts = [("hour", T::INT), ("minute", T::INT), ("second", T::INT)];
    moment(b, "Time", &parts)
}

/// `Json` of the library.
fn any(b: &mut Builder) -> TyId {
    let id = b.enumeration("Json", &[], &[("null", &[])]);
    let ty = b.enum_ty(id);
    let (list, map) = (b.list(ty), b.ty(Ty::Map(T::STR, ty)));
    let cases = [
        ("bool", T::BOOL),
        ("number", T::FLOAT),
        ("text", T::STR),
        ("list", list),
        ("object", map),
    ];
    let cases = cases.map(|(name, ty)| Case {
        name: name.into(),
        payload: vec![(None, ty)],
        ..b.program.enums[id].cases[0].clone()
    });
    b.program.enums[id].cases.extend(cases);
    b.program.lang.enums.push(("Json".into(), id));
    ty
}

/// `Rest` of the library, and `Json`.
fn rest(b: &mut Builder) -> (TyId, TyId) {
    let any = any(b);
    let map = b.ty(Ty::Map(T::STR, any));
    (moment(b, "Rest", &[("values", map)]), any)
}

/// What stands in JSON in a way of its own does that in a constant too.
#[test]
fn json_of_moments() {
    let made = |ty: fn(&mut Builder) -> TyId, parts: Vec<Expr>| {
        move |b: &mut Builder| {
            let ty = ty(b);
            encoded(b, make(ExprKind::Struct(parts), ty), false)
        }
    };
    let day = made(date, vec![int(2024), int(2), int(29)]);
    gives(r#""\"2024-02-29\"""#, day);
    let at = made(time, vec![int(9), int(30), int(0)]);
    gives(r#""\"09:30:00\"""#, at);
    let moment = made(instant, vec![float(-1.0)]);
    gives(r#""\"1969-12-31T23:59:59.999Z\"""#, moment);
}

/// The `Result` that decoding gives.
fn result_of(b: &mut Builder, ty: TyId) -> TyId {
    let id = b.enumeration("Result", &[], &[("ok", &[ty]), ("error", &[T::STR])]);
    b.program.lang.enums.push(("Result".into(), id));
    b.enum_ty(id)
}

/// Reads a text as a `ty`, and writes the `Result` as JSON again.
fn read_again(
    text: &str,
    ty: impl FnOnce(&mut Builder) -> TyId,
) -> impl FnOnce(&mut Builder) -> Expr {
    move |b: &mut Builder| {
        let ty = ty(b);
        let result = result_of(b, ty);
        let read = ExprKind::Json(JsonOp::Decode, Box::new(string(text)));
        encoded(b, make(read, result), false)
    }
}

#[test]
fn json_is_read() {
    let gives_again = |text: &str, ty: fn(&mut Builder) -> TyId, expected: &str| {
        let expected = format!(r#"{{"ok":{expected}}}"#);
        gives(&format!("{expected:?}"), read_again(text, ty));
    };
    let is_left = |text: &str, ty: fn(&mut Builder) -> TyId| {
        assert_eq!(outcome(read_again(text, ty)), Outcome::Unknown, "{text}");
    };
    gives_again(" 1e3 ", |_| T::INT, "1000");
    gives_again("-5.0", |_| T::INT, "-5");
    is_left("null", |_| T::FLOAT);
    gives_again("0.1", |_| T::FLOAT32, "0.1");
    gives_again(r#""a\u00e9\ud83d\ude00\/\n""#, |_| T::STR, r#""aé😀/\n""#);
    gives_again(r##""#FF8000""##, |_| T::COLOR, r##""#ff8000""##);
    gives_again("[true, false]", |b| b.list(T::BOOL), "[true,false]");
    gives_again("[2, 1, 2]", |b| b.ty(Ty::Set(T::INT)), "[2,1]");
    gives_again(
        "[1, \"a\", {}]",
        |b| b.tuple(&[T::INT, T::STR]),
        "[1,\"a\"]",
    );
    let map: fn(&mut Builder) -> TyId = |b| {
        let maybe = b.optional(T::INT);
        b.ty(Ty::Map(T::STR, maybe))
    };
    // The last entry counts, where the first one is.
    gives_again(
        r#"{"a": "x", "b": null, "a": 2}"#,
        map,
        r#"{"a":2,"b":null}"#,
    );
    let kind: fn(&mut Builder) -> TyId = |b| {
        let cases: [(&str, &[TyId]); 3] = [
            ("plain", &[]),
            ("one", &[T::INT]),
            ("two", &[T::INT, T::STR]),
        ];
        let kind = b.enumeration("Kind", &[], &cases);
        b.program.enums[kind].cases[2].payload[1].0 = Some("name".into());
        b.enum_ty(kind)
    };
    gives_again(r#""plain""#, kind, r#""plain""#);
    gives_again(r#"{"one": 1, "x": 2, "one": 3}"#, kind, r#"{"one":3}"#);
    let two = r#"{"two":{"0":1,"name":"n"}}"#;
    gives_again(r#"{"two": {"name": "n", "0": 1}}"#, kind, two);
    // The default of a part, also of one that could be `none`.
    let with_default: fn(&mut Builder) -> TyId = |b| {
        let maybe = b.optional(T::INT);
        let id = b.enumeration("Kind", &[], &[("one", &[T::STR, maybe])]);
        let default = make(ExprKind::Some(Box::new(int(7))), maybe);
        b.program.enums[id].cases[0].defaults = vec![None, Some(Code::constant(default))];
        b.enum_ty(id)
    };
    let whole = r#"{"one":{"0":"a","1":7}}"#;
    gives_again(r#"{"one": {"0": "a"}}"#, with_default, whole);
    let thing: fn(&mut Builder) -> TyId = |b| {
        let maybe = b.optional(T::INT);
        let fields = [("a", T::INT), ("b", maybe), ("c", T::INT)];
        let id = b.strukt("Thing", &[], &fields);
        b.program.structs[id].fields[2].default = Some(Code::constant(add(int(3), int(4))));
        b.struct_ty(id)
    };
    gives_again(r#"{"x": [{}], "a": 1}"#, thing, r#"{"a":1,"c":7}"#);

    // What stands in JSON in a way of its own. A text is never the name of a case of `Json`.
    gives_again(r#""2024-02-29""#, date, r#""2024-02-29""#);
    gives_again(r#""09:30""#, time, r#""09:30:00""#);
    let moment = r#""2026-12-25T10:30:00.250+01:00""#;
    gives_again(moment, instant, r#""2026-12-25T09:30:00.250Z""#);
    for text in [
        "null",
        r#""null""#,
        r#"{"bool":true}"#,
        r#"[1,"text",{"list":[],"b":null}]"#,
    ] {
        gives_again(text, any, text);
    }
    // `null` for a `Json?` is a value, which is written again.
    let with_any: fn(&mut Builder) -> TyId = |b| {
        let any = any(b);
        let fields = [("a", b.optional(any)), ("b", b.optional(any))];
        let id = b.strukt("Thing", &[], &fields);
        b.struct_ty(id)
    };
    gives_again(r#"{"a": null}"#, with_any, r#"{"a":null}"#);
    is_left(r#""2024-02-30""#, date);
    is_left(r#"{"year": 2024, "month": 2, "day": 29}"#, date);
    is_left(r#"["\ud83d"]"#, any);

    // How errors are worded is up to the program that runs.
    for text in [
        "",
        "1.5",
        "2147483648",
        "01",
        "1 2",
        "null",
        "\"1\"",
        "[1,]",
        "-",
        "+1",
    ] {
        is_left(text, |_| T::INT);
    }
    for text in [
        r#""\ud83d""#,
        r#""\ude00""#,
        r#""\ud83d\u0061""#,
        "\"\n\"",
        r#""\x""#,
        "\"a",
    ] {
        is_left(text, |_| T::STR);
    }
    for text in ["{}", r#"{"b": 1}"#, r#"{"a": 1, "a": "x"}"#, r#"{"a": 1"#] {
        is_left(text, thing);
    }
    for text in [r#""one""#, r#"{"plain": 1}"#, r#"{"x": 1, "one": 1}"#, "{}"] {
        is_left(text, kind);
    }
}

/// `struct Thing { a: int, rest: Rest, b: int? }`, `Rest` and `Json`.
fn with_rest(b: &mut Builder) -> [TyId; 3] {
    let (rest, any) = rest(b);
    let maybe = b.optional(T::INT);
    let id = b.strukt("Thing", &[], &[("a", T::INT), ("rest", rest), ("b", maybe)]);
    [b.struct_ty(id), rest, any]
}

#[test]
fn json_with_a_rest() {
    let thing: fn(&mut Builder) -> TyId = |b| with_rest(b)[0];
    let alone: fn(&mut Builder) -> TyId = |b| with_rest(b)[1];
    let gives_again = |text: &str, ty: fn(&mut Builder) -> TyId, expected: &str| {
        let expected = format!(r#"{{"ok":{expected}}}"#);
        gives(&format!("{expected:?}"), read_again(text, ty));
    };
    // The names of the text, each where it comes first and with its last value, behind the fields.
    gives_again(
        r#"{"x": [1], "2": {"a": 1}, "b": 3, "a": 1, "rest": null, "x": 1e1, "__proto__": {}}"#,
        thing,
        r#"{"a":1,"b":3,"x":10,"2":{"a":1},"rest":null,"__proto__":{}}"#,
    );
    gives_again(r#"{"a": 1}"#, thing, r#"{"a":1}"#);
    gives_again(r#"{"b": 1, "a": null}"#, alone, r#"{"b":1,"a":null}"#);
    for text in [
        r#"{"x": 1}"#,
        r#"{"a": 1, "x": "\ud83d"}"#,
        r#"{"a": 1, "\ud83d": 1}"#,
        "[]",
        r#""a""#,
    ] {
        assert_eq!(outcome(read_again(text, thing)), Outcome::Unknown, "{text}");
    }
    assert_eq!(outcome(read_again("[]", alone)), Outcome::Unknown);
    // The field counts, also when it is left out.
    gives(r#""{\"a\":1,\"c\":null}""#, |b| {
        let [thing, rest, any] = with_rest(b);
        let maybe = b.optional(T::INT);
        let map = b.ty(Ty::Map(T::STR, any));
        let null = || make(ExprKind::Variant(0, vec![]), any);
        let entries = ["b", "a", "c"].map(|name| (string(name), null()));
        let entries = make(ExprKind::Map(entries.into()), map);
        let rest = make(ExprKind::Struct(vec![entries]), rest);
        let parts = vec![int(1), rest, make(ExprKind::None, maybe)];
        encoded(b, make(ExprKind::Struct(parts), thing), false)
    });
}

/// `json.encode` of an enum that is so deep in itself.
fn nested(calls: i32) -> impl FnOnce(&mut Builder) -> Expr {
    move |b: &mut Builder| {
        let id = b.enumeration("Deep", &[], &[("end", &[]), ("more", &[T::VOID])]);
        let ty = b.enum_ty(id);
        b.program.enums[id].cases[1].payload[0].1 = ty;
        let f = b.func("f", &[], ty, |f| {
            let (deep, declare) = f.var("deep", make(ExprKind::Variant(0, vec![]), ty));
            let (i, count) = f.var("i", int(0));
            let more = make(ExprKind::Variant(1, vec![f.get(deep)]), ty);
            let steps = vec![assign(deep, more), assign(i, add(f.get(i), int(1)))];
            let until = lt(f.get(i), int(calls));
            block(vec![declare, count, while_loop(until, steps)], f.get(deep))
        });
        let value = make(ExprKind::Call(f, vec![], vec![]), ty);
        let text = encoded(b, value, false);
        intrinsic(b, "string.count", vec![text], T::INT)
    }
}

#[test]
fn deep_json() {
    let ends = |calls| assert_eq!(outcome(nested(calls)), Outcome::Done, "{calls}");
    ends(10);
    ends(1000);
    stops(Why::TooDeep, nested(1001));
}

#[test]
fn deep_json_is_read() {
    // `[[[…]]]`, whose type is an enum that has itself in it.
    let nested = |deep: usize| {
        let text = format!("{}\"end\"{}", r#"{"more":"#.repeat(deep), "}".repeat(deep));
        move |b: &mut Builder| {
            let id = b.enumeration("Deep", &[], &[("end", &[]), ("more", &[T::VOID])]);
            let ty = b.enum_ty(id);
            b.program.enums[id].cases[1].payload[0].1 = ty;
            let result = result_of(b, ty);
            let read = make(
                ExprKind::Json(JsonOp::Decode, Box::new(string(&text))),
                result,
            );
            let f = b.func("f", &[], T::BOOL, |_| {
                let ok = Pattern::Variant(0, vec![Pattern::Any]);
                make(ExprKind::Is(Box::new(read), Box::new(ok)), T::BOOL)
            });
            make(ExprKind::Call(f, vec![], vec![]), T::BOOL)
        }
    };
    gives("true", nested(10));
    gives("true", nested(1000));
    assert_eq!(outcome(nested(1001)), Outcome::Unknown);
}

/// Nothing gets stuck at a loop without an end, and all that the specification asks for is done.
#[test]
fn much_work() {
    let rounds = |count: i32| {
        move |b: &mut Builder| {
            let f = b.func("f", &[], T::INT, |f| {
                let (i, declare) = f.var("i", int(0));
                let more = binary(BinaryOp::Ne, f.get(i), int(count));
                let step = assign(i, add(f.get(i), int(1)));
                block(vec![declare, while_loop(more, vec![step])], f.get(i))
            });
            make(ExprKind::Call(f, vec![], vec![]), T::INT)
        }
    };
    // One of them is the call.
    gives("1999999", rounds(1_999_999));
    assert_eq!(outcome(rounds(2_000_000)), Outcome::TooMuch);
}
