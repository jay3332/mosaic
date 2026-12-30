//! What the optimizer achieves, and what it leaves alone.

mod common;

use common::{ROOT, column, sample, text_node};
use mosaic_abi::{Interaction, NodeKind, PropId};
use mosaic_base::{Idx, Span};
use mosaic_ir::{
    builder::*,
    mono::mono,
    opt::{OptLevel, OptOptions, opt},
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

fn release() -> OptOptions {
    OptOptions::release(Optimize::Balanced)
}

/// The same, for functions that nothing calls.
fn keeping() -> OptOptions {
    OptOptions {
        keep_unused: true,
        ..release()
    }
}

/// Optimizes and checks the result.
#[track_caller]
fn run(mut program: Program, options: &OptOptions) -> Program {
    text::record(&mut program);
    assert_valid(&program, Stage::Mono);
    let after = opt(program, options);
    assert_valid(&after, Stage::Mono);
    after
}

/// The body of a function as text, after everything that is still there has been found by name.
#[track_caller]
fn body(program: &Program, name: &str) -> String {
    let found = program.funcs.iter().find(|f| f.name.as_str() == name);
    let func = found.unwrap_or_else(|| panic!("no {name} in\n{}", print::program(program)));
    match &func.body {
        FuncBody::Expr(e) => print::expr(program, func.owner.map(|(c, _)| c), &func.locals, e),
        other => format!("{other:?}"),
    }
}

/// Optimizes one function and shows its body.
#[track_caller]
fn check(
    params: &[(&str, TyId)],
    ret: TyId,
    expected: &str,
    make: impl FnOnce(&mut Body<'_>) -> Expr,
) {
    let mut b = Builder::new();
    b.func("f", params, ret, make);
    assert_eq!(body(&run(b.finish(), &keeping()), "f"), expected);
}

/// The parts of a standard library that tests need, specialized for `int`.
struct Std {
    ints: TyId,
    map: FuncId,
    filter: FuncId,
}

fn std(b: &mut Builder) -> Std {
    let ints = b.list(T::INT);
    let push = b.intrinsic("list.push", &[("self", ints), ("item", T::INT)], T::VOID);
    b.program.funcs[push].inout_self = true;
    let change = b.func_ty(&[T::INT], T::INT);
    let map = b.func(
        "List.map",
        &[("self", ints), ("change", change)],
        ints,
        |f| {
            let empty = make(ExprKind::List(vec![]), ints);
            let (out, declare) = f.var("out", empty);
            let x = f.name("x", T::INT);
            let changed = f.call_value(f.param(1), vec![f.get(x)]);
            let push = f.call_mut(push, out, vec![changed]);
            block(
                vec![declare, for_each(x, f.param(0), vec![discard(push)])],
                f.get(out),
            )
        },
    );
    let test = b.func_ty(&[T::INT], T::BOOL);
    let filter = b.func(
        "List.filter",
        &[("self", ints), ("keep", test)],
        ints,
        |f| {
            let empty = make(ExprKind::List(vec![]), ints);
            let (out, declare) = f.var("out", empty);
            let x = f.name("x", T::INT);
            let kept = f.call_value(f.param(1), vec![f.get(x)]);
            let push = f.call_mut(push, out, vec![f.get(x)]);
            let body = if_only(kept, steps(vec![discard(push)]));
            block(
                vec![declare, for_each(x, f.param(0), vec![discard(body)])],
                f.get(out),
            )
        },
    );
    Std { ints, map, filter }
}

/// A function made for a closure: its first parameters are captured.
fn lambda(
    b: &mut Builder,
    captures: u32,
    params: &[(&str, TyId)],
    ret: TyId,
    body: impl FnOnce(&mut Body<'_>) -> Expr,
) -> FuncId {
    let id = b.func("closure", params, ret, body);
    let func = &mut b.program.funcs[id];
    func.captures = captures;
    func.params -= captures;
    id
}

// Functions

#[test]
fn closures_of_small_loops_disappear() {
    let mut b = Builder::new();
    let std = std(&mut b);
    let scaled = lambda(&mut b, 1, &[("n", T::INT), ("x", T::INT)], T::INT, |f| {
        mul(f.param(1), f.param(0))
    });
    let positive = lambda(&mut b, 0, &[("x", T::INT)], T::BOOL, |f| {
        lt(int(0), f.param(0))
    });
    b.func("f", &[("xs", std.ints), ("n", T::INT)], std.ints, |f| {
        let positive = f.closure(positive, vec![]);
        let scaled = f.closure(scaled, vec![f.param(1)]);
        let some = f.call(std.filter, vec![f.param(0), positive]);
        f.call(std.map, vec![some, scaled])
    });
    let after = run(b.finish(), &keeping());
    assert_eq!(
        body(&after, "f"),
        "{
  var out.2 = []
  for x.3 in xs {
    if 0 < x.3 then {
      list.push#0(inout out.2, x.3)
    }
  }
  var out.4 = []
  for x.5 in out.2 {
    list.push#0(inout out.4, x.5 * n)
  }
  out.4
}"
    );
}

#[test]
fn small_functions_become_part_of_their_callers() {
    let mut b = Builder::new();
    let square = b.func("square", &[("x", T::INT)], T::INT, |f| {
        mul(f.param(0), f.param(0))
    });
    let absolute = b.func("absolute", &[("x", T::INT)], T::INT, |f| {
        let negative = lt(f.param(0), int(0));
        let leave = steps(vec![ret(unary(UnaryOp::Neg, f.param(0)))]);
        block(vec![discard(if_only(negative, leave))], f.param(0))
    });
    b.func("f", &[("a", T::INT), ("b", T::INT)], T::INT, |f| {
        let sum = add(f.param(0), f.param(1));
        add(
            f.call(square, vec![sum]),
            f.call(absolute, vec![f.param(1)]),
        )
    });
    assert_eq!(
        body(&run(b.finish(), &keeping()), "f"),
        "{
  let x = a + b
  (x * x) + (if b < 0 then -b else b)
}"
    );
}

/// What a `mount` itself defers waits until the instance is removed. What a function defers doesn't, also as a part of a `mount`.
#[test]
fn a_function_in_a_mount_keeps_its_end() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let busy = b.state(page, "busy", int(1));
    let ready = b.state(page, "ready", int(0));
    let text = b.code(|_| {
        let both = add(cell(busy, T::INT), cell(ready, T::INT));
        convert(Conversion::ToString, both, T::STR)
    });
    b.view(page, ROOT, View::Node(Box::new(text_node(text))));
    let load = b.method(page, ROOT, "load", &[], T::VOID, |_| {
        let end = Stmt {
            kind: StmtKind::Defer(steps(vec![assign_cell(busy, int(0))])),
            span: Span::default(),
        };
        steps(vec![end, assign_cell(ready, int(1))])
    });
    let mount = b.method(page, ROOT, "mount", &[], T::VOID, |f| f.call(load, vec![]));
    b.program.funcs[mount].is_async = true;
    b.program.comps[page].mounts.push(mount);
    assert_eq!(
        body(&run(b.finish(), &keeping()), "mount"),
        "{
  {
    defer {
      @busy = 0
    }
    @ready = 1
  }
}"
    );
}

#[test]
fn options_and_variants_that_are_only_looked_into_are_never_made() {
    let mut b = Builder::new();
    let maybe = b.optional(T::INT);
    let half = b.func("half", &[("x", T::INT)], maybe, |f| {
        let even = eq(binary(BinaryOp::Rem, f.param(0), int(2)), int(0));
        let half = f.some(binary(BinaryOp::Div, f.param(0), int(2)));
        if_else(even, half, make(ExprKind::None, maybe))
    });
    b.func("f", &[("x", T::INT)], T::INT, |f| {
        let n = f.name("n", T::INT);
        let value = f.call(half, vec![f.param(0)]);
        let found = make(
            ExprKind::Is(Box::new(value), Box::new(Pattern::Some(Box::new(bound(n))))),
            T::BOOL,
        );
        if_else(found, f.get(n), int(-1))
    });
    assert_eq!(
        body(&run(b.finish(), &keeping()), "f"),
        "if (x % 2) == 0 then x / 2 else -1"
    );
}

#[test]
fn structs_that_stay_inside_are_split() {
    let mut b = Builder::new();
    let point = b.strukt("Point", &[], &[("x", T::INT), ("y", T::INT)]);
    let point = b.struct_ty(point);
    let moved = b.func("moved", &[("p", point), ("by", T::INT)], point, |f| {
        let x = add(f.field(f.param(0), 0), f.param(1));
        let y = add(f.field(f.param(0), 1), f.param(1));
        make(ExprKind::Struct(vec![x, y]), point)
    });
    b.func("f", &[("a", T::INT), ("b", T::INT)], T::INT, |f| {
        let start = make(ExprKind::Struct(vec![f.param(0), f.param(1)]), point);
        let (p, first) = f.bind("p", f.call(moved, vec![start, int(1)]));
        let (q, second) = f.bind("q", f.call(moved, vec![f.get(p), int(2)]));
        block(
            vec![first, second],
            sub(f.field(f.get(q), 0), f.field(f.get(q), 1)),
        )
    });
    assert_eq!(
        body(&run(b.finish(), &keeping()), "f"),
        "{
  let p.2 = a + 1
  let p.3 = b + 1
  (p.2 + 2) - (p.3 + 2)
}"
    );
}

/// A program that makes columns as tables have them, `f` that asks whether one can sort, and `g` that asks it of the first.
fn columns(orders: &[Option<i32>], more: impl FnOnce(&mut Builder, TyId)) -> Program {
    let mut b = Builder::new();
    let words = b.func_ty(&[T::INT], T::STR);
    let maybe = b.optional(T::INT);
    let column = b.strukt("Column", &[], &[("text", words), ("order", maybe)]);
    let column = b.struct_ty(column);
    let list = b.list(column);
    let is_some = |f: &Body<'_>, of: Expr| {
        make(
            ExprKind::Is(
                Box::new(f.field(of, 1)),
                Box::new(Pattern::Some(Box::new(Pattern::Any))),
            ),
            T::BOOL,
        )
    };
    let test = b.func_ty(&[column], T::BOOL);
    let any = b.func(
        "List.any",
        &[("self", list), ("test", test)],
        T::BOOL,
        |f| {
            let x = f.name("x", column);
            let found = f.call_value(f.param(1), vec![f.get(x)]);
            let body = if_only(found, steps(vec![ret(boolean(true))]));
            let each = for_each(x, f.param(0), vec![discard(body)]);
            block(vec![each], boolean(false))
        },
    );
    let sorts = lambda(&mut b, 0, &[("c", column)], T::BOOL, |f| {
        is_some(f, f.param(0))
    });
    b.func("f", &[("columns", list)], T::BOOL, |f| {
        let sorts = f.closure(sorts, vec![]);
        f.call(any, vec![f.param(0), sorts])
    });
    let at = b.intrinsic("list.at", &[("self", list), ("index", T::INT)], column);
    b.func("g", &[("columns", list)], T::BOOL, |f| {
        let first = f.call(at, vec![f.param(0), int(0)]);
        is_some(f, first)
    });
    let empty = lambda(&mut b, 0, &[("n", T::INT)], T::STR, |f| {
        convert(Conversion::ToString, f.param(0), T::STR)
    });
    b.func("columns", &[], list, |f| {
        let made = orders.iter().map(|order| {
            let text = f.closure(empty, vec![]);
            let order = match order {
                Some(n) => f.some(int(*n)),
                None => make(ExprKind::None, maybe),
            };
            make(ExprKind::Struct(vec![text, order]), column)
        });
        let made = made.collect();
        f.list(column, made)
    });
    more(&mut b, column);
    b.finish()
}

/// Nobody has made a column that can sort, so nothing asks whether there is one, however the list came about.
#[test]
fn a_field_that_is_the_same_everywhere_is_a_constant() {
    let after = run(columns(&[None, None], |_, _| {}), &keeping());
    assert_eq!(body(&after, "f"), "false");
    // There may be no first one.
    assert_eq!(body(&after, "g"), "{\n  list.at#3(columns, 0)\n  false\n}");
}

#[test]
fn a_field_that_differs_somewhere_is_none() {
    let is_asked = |after: &Program| {
        assert_ne!(body(after, "f"), "false");
        let first = body(after, "g");
        assert!(first.contains(".order is some(_)"), "{first}");
    };
    is_asked(&run(columns(&[None, Some(3)], |_, _| {}), &keeping()));
    let after = run(
        columns(&[None], |b, column| {
            let maybe = b.optional(T::INT);
            b.func("sorting", &[("c", column)], column, |f| {
                let (c, first) = f.var("c", f.param(0));
                let mut order = place(c, maybe);
                order.path.push(PlaceStep::Field(1));
                let set = stmt(StmtKind::Assign(order, f.some(int(1))));
                block(vec![first, set], f.get(c))
            });
        }),
        &keeping(),
    );
    is_asked(&after);
}

#[test]
fn what_could_stop_the_program_stays() {
    // An unused division, and an unused sum that may overflow.
    let ab: &[(&str, TyId)] = &[("a", T::INT), ("b", T::INT)];
    check(
        ab,
        T::INT,
        "{
  a / b
  a + b
  1
}",
        |f| {
            let (_, first) = f.bind("x", binary(BinaryOp::Div, f.param(0), f.param(1)));
            let (_, second) = f.bind("y", binary(BinaryOp::BitAnd, f.param(0), f.param(1)));
            let (_, third) = f.bind("z", add(f.param(0), f.param(1)));
            block(vec![first, second, third], int(1))
        },
    );
    check(&[], T::INT, "1 / 0", |_| {
        binary(BinaryOp::Div, int(1), int(0))
    });
    check(&[], T::INT, "2147483647 + 1", |_| {
        add(int(i32::MAX), int(1))
    });
    check(&[], T::INT, "-2147483648 - 1", |f| {
        let ints = f.list(T::INT, vec![int(1), int(2)]);
        make(
            ExprKind::Match(
                Box::new(ints),
                vec![Arm {
                    pattern: Pattern::Any,
                    guard: None,
                    body: sub(int(i32::MIN), int(1)),
                }],
            ),
            T::INT,
        )
    });
}

/// A component has cells of its own for what it reads of services and contexts, and reading these can stop the program too.
#[test]
fn what_stops_in_a_service_or_context_stays() {
    let mut b = Builder::new();
    let default = b.component("Sizes");
    let sizes = b.program.services.push(Service {
        name: "sizes".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![],
        cells: vec![("near".into(), T::INT), ("far".into(), T::INT)],
        default: Some(default),
    });
    let one = b.state(default, "one", int(1));
    let change = b.method(default, ROOT, "change", &[], T::VOID, |_| {
        steps(vec![assign_cell(one, int(2))])
    });
    b.program.funcs[change].is_async = true;
    b.program.comps[default].mounts.push(change);
    let computed = |b: &mut Builder, name, op, by| {
        let code = b.code(|_| binary(op, cell(one, T::INT), int(by)));
        b.cell(default, name, T::INT, CellKind::Computed(code))
    };
    let cells = vec![
        computed(&mut b, "near", BinaryOp::BitAnd, 3),
        computed(&mut b, "far", BinaryOp::Shl, 64),
    ];
    b.program.comps[default].kind = CompKind::Service;
    b.program.comps[default].implements = Some(Implements {
        service: sizes,
        methods: vec![],
        cells,
    });
    let mut context = |name: &str, by| {
        b.program.contexts.push(Context {
            name: name.into(),
            ty: T::INT,
            default: Code::constant(binary(BinaryOp::Div, int(1), int(by))),
            span: Span::default(),
        })
    };
    let (whole, share) = (context("whole", 1), context("share", 0));

    let page = b.component("Page");
    b.program.comps[page].consumes = vec![sizes];
    let mut reads = Vec::new();
    for (name, kind) in [
        ("near", CellKind::Service(sizes, 0)),
        ("far", CellKind::Service(sizes, 1)),
        ("whole", CellKind::Context(whole)),
        ("share", CellKind::Context(share)),
    ] {
        reads.push(discard(cell(b.cell(page, name, T::INT, kind), T::INT)));
    }
    b.method(page, ROOT, "read", &[], T::VOID, |_| steps(reads));
    b.view(
        page,
        ROOT,
        View::Node(Box::new(text_node(Code::constant(string("x"))))),
    );
    assert_eq!(
        body(&run(b.finish(), &keeping()), "read"),
        "{
  @far
  @share
}"
    );
}

#[test]
fn floats_keep_every_bit() {
    let a: &[(&str, TyId)] = &[("a", T::FLOAT)];
    check(a, T::FLOAT, "a + 0.0", |f| add(f.param(0), float(0.0)));
    check(a, T::FLOAT, "a", |f| sub(f.param(0), float(0.0)));
    check(a, T::FLOAT, "a - -0.0", |f| sub(f.param(0), float(-0.0)));
    check(a, T::FLOAT, "a", |f| mul(f.param(0), float(1.0)));
    check(a, T::FLOAT, "a * 0.0", |f| mul(f.param(0), float(0.0)));
    check(a, T::BOOL, "a == a", |f| eq(f.param(0), f.param(0)));
    check(a, T::FLOAT, "a + (a + 1.0)", |f| {
        add(f.param(0), add(f.param(0), float(1.0)))
    });
    check(&[], T::FLOAT, "0.30000000000000004", |_| {
        add(float(0.1), float(0.2))
    });
    check(&[], T::BOOL, "false", |_| {
        let nan = || binary(BinaryOp::Div, float(0.0), float(0.0));
        eq(nan(), nan())
    });
    check(&[], T::FLOAT, "-inf", |_| {
        binary(BinaryOp::Div, float(1.0), unary(UnaryOp::Neg, float(0.0)))
    });
}

#[test]
fn evaluation_has_a_limit() {
    let mut b = Builder::new();
    let forever = b.func("forever", &[("n", T::INT)], T::INT, |f| {
        let (i, declare) = f.var("i", f.param(0));
        let more = lt(int(0), f.get(i));
        block(
            vec![declare, while_loop(more, vec![assign(i, int(1))])],
            f.get(i),
        )
    });
    let deep = b.declare("deep", &[("n", T::INT)], T::INT);
    b.define(deep, |f| f.call(deep, vec![sub(f.param(0), int(0))]));
    let sum = b.func("sum", &[("n", T::INT)], T::INT, |f| {
        let (total, declare) = f.var("total", int(0));
        let i = f.name("i", T::INT);
        let add_up = assign_op(BinaryOp::Add, total, f.get(i));
        block(
            vec![declare, for_range(i, int(0), f.param(0), vec![add_up])],
            f.get(total),
        )
    });
    b.func("f", &[], T::INT, |f| f.call(forever, vec![int(3)]));
    b.func("g", &[], T::INT, |f| f.call(deep, vec![int(3)]));
    b.func("h", &[], T::INT, |f| f.call(sum, vec![int(1000)]));
    let after = run(b.finish(), &keeping());
    assert_eq!(body(&after, "h"), "499500");
    assert_ne!(body(&after, "f"), "1");
    assert!(body(&after, "g").contains("deep"));
}

// Constants, tokens and styles

/// A component with one text node, with this color and size.
fn styled(b: &mut Builder, name: &str, attrs: Vec<Attr>) -> CompId {
    let comp = b.component(name);
    let mut node = text_node(Code::constant(string("Hi")));
    node.is_root = true;
    node.attrs.extend(attrs);
    b.view(comp, ROOT, View::Node(Box::new(node)));
    comp
}

fn attrs(program: &Program, comp: CompId) -> Vec<String> {
    let View::Node(node) = &program.comps[comp].blocks[ROOT].views[0] else {
        panic!("no node")
    };
    let show = |a: &Attr| {
        format!(
            "{:?}: {}",
            a.prop,
            print::expr(program, Some(comp), &a.value.locals, &a.value.expr)
        )
    };
    node.attrs.iter().map(show).collect()
}

/// Tokens `accent` and `space` in two themes, and a function that makes colors lighter.
fn themed(b: &mut Builder) -> (TokenId, TokenId, FuncId) {
    let accent = b.program.tokens.push(Token {
        name: "color.accent".into(),
        ty: T::COLOR,
        derived: None,
    });
    let space = b.program.tokens.push(Token {
        name: "space.small".into(),
        ty: T::PX,
        derived: None,
    });
    let mix = b.intrinsic(
        "color.mix",
        &[
            ("self", T::COLOR),
            ("other", T::COLOR),
            ("amount", T::RATIO),
        ],
        T::COLOR,
    );
    let lighter = b.func("lighter", &[("color", T::COLOR)], T::COLOR, |f| {
        let half = make(ExprKind::Const(Const::Float(0.5)), T::RATIO);
        f.call(mix, vec![f.param(0), color(0xffff_ffff), half])
    });
    for (name, value) in [("Light", 0x2060_c0ff), ("Dark", 0x80b0_ffff)] {
        b.program.themes.push(Theme {
            name: name.into(),
            values: [color(value), add(px(2.0), px(2.0))].into_iter().collect(),
            spans: [Span::default(); 2].into_iter().collect(),
            span: Span::default(),
        });
    }
    (accent, space, lighter)
}

#[test]
fn static_styles_are_constants() {
    for options in [OptOptions::default(), release()] {
        let mut b = Builder::new();
        let (accent, space, lighter) = themed(&mut b);
        let base = b.global("base", mul(px(2.0), float(2.0)));
        let token = |id, ty| make(ExprKind::Token(id), ty);
        let light = make(
            ExprKind::Call(lighter, vec![], vec![token(accent, T::COLOR)]),
            T::COLOR,
        );
        let white = make(
            ExprKind::Call(lighter, vec![], vec![color(0x0000_00ff)]),
            T::COLOR,
        );
        let size = add(make(ExprKind::Global(base), T::PX), px(12.0));
        let first = styled(
            &mut b,
            "A",
            vec![
                Attr::constant(PropId::Color, light.clone()),
                Attr::constant(PropId::PadTop, size),
                Attr::constant(PropId::PadStart, token(space, T::PX)),
            ],
        );
        let second = styled(
            &mut b,
            "B",
            vec![
                Attr::constant(PropId::Color, light),
                Attr::constant(PropId::BorderTopColor, white),
            ],
        );
        let after = run(b.finish(), &options);
        // The same color is only derived once, and has a constant in every theme.
        assert_eq!(after.tokens.len(), 3);
        assert_eq!(after.tokens[TokenId(2)].name.as_str(), "derived.2");
        assert!(after.tokens[TokenId(2)].derived.is_some());
        for theme in &after.themes {
            assert!(
                theme
                    .values
                    .iter()
                    .all(|v| matches!(v.kind, ExprKind::Const(_))),
                "{theme:?}"
            );
            assert_eq!(theme.values.len(), theme.spans.len());
        }
        let space = if options.level == OptLevel::Release {
            "PadStart: 4.0px"
        } else {
            "PadStart: space.small"
        };
        assert_eq!(
            attrs(&after, first),
            ["Text: \"Hi\"", "Color: derived.2", "PadTop: 16.0px", space]
        );
        assert_eq!(
            attrs(&after, second),
            [
                "Text: \"Hi\"",
                "Color: derived.2",
                "BorderTopColor: #636363ff"
            ]
        );
    }
}

#[test]
fn a_theme_that_is_also_the_dark_one_has_no_other_form() {
    let mut b = mono(sample().program).unwrap();
    let dark = make(ExprKind::Token(TokenId(b.tokens.len() as u32)), T::BOOL);
    let accent = if_else(dark, color(0xffff_ffff), color(0x0000_00ff));
    let values = [
        ("look.dark", T::BOOL, boolean(false)),
        ("look.accent", T::COLOR, accent),
    ];
    for (name, ty, value) in values {
        b.tokens.push(Token {
            name: name.into(),
            ty,
            derived: None,
        });
        for theme in b.themes.iter_mut() {
            theme.values.push(value.clone());
            theme.spans.push(Span::default());
        }
    }
    let app = b.app.as_mut().expect("an app");
    app.dark_theme = app.theme;
    let count = b.themes.len();
    let accent = TokenId(b.tokens.len() as u32 - 1);
    for options in [OptOptions::default(), release()] {
        let after = run(b.clone(), &options);
        let app = after.app.as_ref().expect("an app");
        assert_eq!(after.themes.len(), count);
        assert_eq!(app.dark_theme, app.theme);
        let value = &after.themes[app.theme].values[accent];
        assert!(matches!(
            value.kind,
            ExprKind::Const(Const::Color(0x0000_00ff))
        ));
    }
}

#[test]
fn explorations_can_change_tokens() {
    let mut b = Builder::new();
    let (_, space, _) = themed(&mut b);
    let comp = styled(
        &mut b,
        "A",
        vec![Attr::constant(
            PropId::PadStart,
            make(ExprKind::Token(space), T::PX),
        )],
    );
    b.program.explores.push(Explore {
        comp,
        vary: vec![],
        across: vec![],
        judge: vec![],
        span: Span::default(),
    });
    let after = run(b.finish(), &release());
    assert_eq!(attrs(&after, comp)[1], "PadStart: space.small");
}

#[test]
fn tokens_that_need_each_other_in_a_circle_do_not_hang() {
    let mut b = Builder::new();
    let one = b.program.tokens.push(Token {
        name: "one".into(),
        ty: T::PX,
        derived: None,
    });
    let two = b.program.tokens.push(Token {
        name: "two".into(),
        ty: T::PX,
        derived: None,
    });
    let token = |id| add(make(ExprKind::Token(id), T::PX), px(1.0));
    b.program.themes.push(Theme {
        name: "Loop".into(),
        values: [token(two), token(one)].into_iter().collect(),
        spans: [Span::default(); 2].into_iter().collect(),
        span: Span::default(),
    });
    let comp = styled(
        &mut b,
        "A",
        vec![Attr::constant(PropId::PadStart, token(one))],
    );
    // The validator would complain; an editor may still ask for a preview.
    let after = opt(b.finish(), &OptOptions::default());
    assert_eq!(attrs(&after, comp)[1], "PadStart: one + 1.0px");
}

#[test]
fn constants_wait_for_those_they_need() {
    let mut b = Builder::new();
    // `a` uses `b` through a function.
    let first = b.global("a", int(0));
    let second = b.global("b", mul(int(6), int(7)));
    let next = b.func("next", &[], T::INT, |_| {
        add(make(ExprKind::Global(second), T::INT), int(1))
    });
    let value = b.code(|f| f.call(next, vec![]));
    b.program.globals[first].value = value;
    let comp = b.component("A");
    b.state(comp, "s", make(ExprKind::Global(first), T::INT));
    let after = run(b.finish(), &OptOptions::default());
    let text = print::program(&after);
    assert!(text.contains(": int = 43"), "{text}");
    assert!(text.contains("state @s: int = 43"), "{text}");
}

/// A picture is written as the call that gives it, and is no reason to compute a constant only when the program runs.
#[test]
fn constants_with_pictures() {
    let mut b = Builder::new();
    let image = b.program.opaques.push(Opaque {
        name: "image".into(),
        foreign: None,
        close: None,
        cancel: None,
    });
    let image = b.ty(Ty::Opaque(image));
    let asset = b.intrinsic("asset", &[("path", T::STR)], image);
    let titled = b.ty(Ty::Tuple(vec![T::STR, image]));
    let name = make(ExprKind::Concat(vec![string("a"), string(".png")]), T::STR);
    let title = b.global("title", name);
    let title = || make(ExprKind::Global(title), T::STR);
    let picture = b.code(|f| f.call(asset, vec![string("a.png")])).expr;
    let both = make(ExprKind::Tuple(vec![title(), picture]), titled);
    let both = b.global("both", both);
    let pick = make(
        ExprKind::Field(Box::new(make(ExprKind::Global(both), titled)), 1),
        image,
    );
    let again = make(ExprKind::Tuple(vec![title(), pick]), titled);
    let again = b.global("again", again);
    let comp = b.component("A");
    b.state(comp, "s", make(ExprKind::Global(again), titled));
    let text = print::program(&run(b.finish(), &OptOptions::default()));
    assert!(
        text.contains("again#2: (string, image) = (\"a.png\", asset#0(\"a.png\"))"),
        "{text}"
    );
}

#[test]
fn a_large_constant_is_data_if_it_was_as_large_before() {
    let mut b = Builder::new();
    let long = "a page of a book ".repeat(60_000);
    let half = b.global("half", string(&long));
    let read = || make(ExprKind::Global(half), T::STR);
    let joined = |a, b| make(ExprKind::Concat(vec![a, b]), T::STR);
    let twice = b.global("twice", joined(read(), read()));
    let whole = b.global("whole", joined(string(&long), string(&long)));
    let comp = b.component("A");
    for id in [twice, whole] {
        b.state(comp, "s", make(ExprKind::Global(id), T::STR));
    }
    let after = run(b.finish(), &OptOptions::default());
    let is_data = |name: &str| {
        let mut globals = after.globals.iter();
        let found = globals.find(|global| global.name.as_str() == name);
        matches!(found.unwrap().value.expr.kind, ExprKind::Const(_))
    };
    assert!(is_data("whole"));
    // The program would be larger with it.
    assert!(!is_data("twice"));
}

// Components

#[test]
fn cells_and_properties_that_nothing_reads_are_gone() {
    let mut b = Builder::new();
    let child = b.component("Child");
    b.program.comps[child].exported = false;
    let title = b.prop(child, "title", T::STR, None);
    let size = b.prop(child, "size", T::INT, Some(int(3)));
    let unused = b.prop(child, "unused", T::INT, Some(int(1)));
    let risky = b.prop(child, "risky", T::INT, None);
    let label = b.code(|_| {
        let parts = vec![
            cell(title, T::STR),
            convert(Conversion::ToString, cell(size, T::INT), T::STR),
        ];
        make(ExprKind::Concat(parts), T::STR)
    });
    b.view(child, ROOT, View::Node(Box::new(text_node(label))));

    let page = b.component("Page");
    let ghost = b.state(page, "ghost", int(5));
    let count = b.state(page, "count", int(2));
    let fixed = b.state(page, "fixed", string("Title"));
    let doubled = b.code(|_| add(cell(ghost, T::INT), int(1)));
    b.cell(page, "doubled", T::INT, CellKind::Computed(doubled));
    let grow = b.method(page, ROOT, "grow", &[], T::VOID, |_| {
        steps(vec![assign_cell(count, add(cell(count, T::INT), int(1)))])
    });
    b.program.funcs[grow].is_async = true;
    b.program.comps[page].mounts.push(grow);
    let usage = |size_of: Option<Expr>| {
        let mut usage = instance(
            child,
            vec![
                (title, cell(fixed, T::STR)),
                (unused, cell(count, T::INT)),
                // May overflow, so it has to be computed.
                (risky, mul(cell(count, T::INT), int(1000))),
            ],
        );
        usage
            .props
            .extend(size_of.map(|e| (size, Code::constant(e))));
        View::Comp(Box::new(usage))
    };
    let views = vec![usage(None), usage(Some(int(3)))];
    b.view(page, ROOT, View::Node(Box::new(column(views))));
    let after = run(b.finish(), &release());
    let text = |id: CompId| print::component(&after, id);
    let find = |name: &str| {
        after
            .comps
            .iter_enumerated()
            .find(|(_, c)| c.name.as_str() == name)
            .unwrap()
            .0
    };
    assert_eq!(
        text(find("Child")),
        r#"component Child {
  property @risky: int
  block 0() {
    Text {
      text = "Title3"
    }
  }
}
"#
    );
    assert_eq!(
        text(find("Page")),
        "component Page export {
  state @count: int = 2
  mount grow#0
  block 0() {
    Column {
      Child {
        @risky: @count * 1000 deps {@count}
      }
      Child {
        @risky: @count * 1000 deps {@count}
      }
    }
  }
}
"
    );
}

/// A property that is always the same decides about cells and components further inside, and what only they needed is gone with them: here a
/// handler for an event that is never sent, the state that it changes, and the `watch` of that.
#[test]
fn what_follows_from_a_constant_property_is_constant_too() {
    let mut b = Builder::new();
    let title = b.component("Title");
    let sortable = b.prop(title, "sortable", T::BOOL, None);
    b.program.comps[title].events.push(Event {
        name: "sort".into(),
        params: vec![],
        optional: false,
        span: Span::default(),
    });
    let pointer = b.strukt("Pointer", &[], &[("x", T::PX), ("y", T::PX)]);
    let pointer = b.struct_ty(pointer);
    let press = b.method(title, ROOT, "press", &[("p", pointer)], T::VOID, |_| {
        steps(vec![discard(make(ExprKind::Emit(0, vec![]), T::VOID))])
    });
    let button = b.block(title, ROOT);
    let mut pressed = text_node(Code::constant(string("Sort")));
    pressed.handlers.push(Handler {
        event: HandlerEvent::Scene(mosaic_abi::EventId::Click),
        func: press,
        span: Span::default(),
    });
    b.view(title, button, View::Node(Box::new(pressed)));
    let branch = View::If {
        cond: Code::constant(cell(sortable, T::BOOL)),
        then: button,
        or_else: None,
        span: Span::default(),
    };
    b.view(title, ROOT, branch);

    let table = b.component("Table");
    let sorts = b.prop(table, "sorts", T::BOOL, Some(boolean(false)));
    let not_sorted = Code::constant(unary(UnaryOp::Not, cell(sorts, T::BOOL)));
    let plain = b.cell(table, "plain", T::BOOL, CellKind::Computed(not_sorted));
    let can = Code::constant(unary(UnaryOp::Not, cell(plain, T::BOOL)));
    let can = b.cell(table, "can", T::BOOL, CellKind::Computed(can));
    let order = b.state(table, "order", int(0));
    let sort = b.method(table, ROOT, "sort", &[], T::VOID, |_| {
        steps(vec![assign_cell(order, int(1))])
    });
    let told = b.state(table, "told", int(0));
    let tell = b.method(table, ROOT, "tell", &[], T::VOID, |_| {
        steps(vec![assign_cell(told, cell(order, T::INT))])
    });
    b.program.funcs[tell].is_async = true;
    b.program.comps[table].watches.push(Watch {
        value: Code::constant(cell(order, T::INT)),
        func: tell,
    });
    let mut head = instance(title, vec![(sortable, cell(can, T::BOOL))]);
    head.handlers.push(Handler {
        event: HandlerEvent::Comp(0),
        func: sort,
        span: Span::default(),
    });
    let shown = convert(Conversion::ToString, cell(told, T::INT), T::STR);
    let shown = View::Node(Box::new(text_node(Code::constant(shown))));
    let root = column(vec![View::Comp(Box::new(head)), shown]);
    b.view(table, ROOT, View::Node(Box::new(root)));

    for comp in [title, table] {
        b.program.comps[comp].exported = false;
    }
    let page = b.component("Page");
    let usage = View::Comp(Box::new(instance(table, vec![])));
    b.view(page, ROOT, usage);
    let after = run(b.finish(), &release());
    let text = print::program(&after);
    // The event is still declared, which costs nothing.
    for gone in ["Sort", "fn ", "emit", "state", "watch", "computed"] {
        assert!(!text.contains(gone), "{gone} in\n{text}");
    }
    assert!(text.contains("\"0\""), "{text}");
}

/// A component `Table` that shows "many" where its rows are more than 200. It gets those of `Page`, a state that begins with three, in the
/// order that `List.sorted` gives. `change` says what `Page` does with them, with `rows`, `List.push` and the type of the list.
fn with_rows(change: impl FnOnce(&mut Builder, CellId, FuncId, TyId) -> Option<Stmt>) -> String {
    let mut b = Builder::new();
    let list = b.list(T::INT);
    let count = b.intrinsic("list.count", &[("self", list)], T::INT);
    // It calls itself, so that the call isn't replaced by what it does.
    let sorted = b.declare("List.sorted", &[("self", list)], list);
    b.define(sorted, |f| {
        let is_short = lt(f.call(count, vec![f.param(0)]), int(100));
        let again = f.call(sorted, vec![f.param(0)]);
        if_else(is_short, f.param(0), again)
    });
    let push = b.intrinsic("list.push", &[("self", list), ("item", T::INT)], T::VOID);
    b.program.funcs[push].inout_self = true;
    let table = b.component("Table");
    b.program.comps[table].exported = false;
    let rows = b.prop(table, "rows", list, None);
    let many = b.block(table, ROOT);
    let text = |e: Expr| View::Node(Box::new(text_node(Code::constant(e))));
    b.view(table, many, text(string("many")));
    let of = make(
        ExprKind::Call(count, vec![], vec![cell(rows, list)]),
        T::INT,
    );
    let is_long = View::If {
        cond: Code::constant(binary(BinaryOp::Gt, of.clone(), int(200))),
        then: many,
        or_else: None,
        span: Span::default(),
    };
    let shown = text(convert(Conversion::ToString, of, T::STR));
    let root = column(vec![is_long, shown]);
    b.view(table, ROOT, View::Node(Box::new(root)));

    let page = b.component("Page");
    let three = make(ExprKind::List(vec![int(1), int(2), int(3)]), list);
    let own = b.state(page, "rows", three);
    if let Some(change) = change(&mut b, own, push, list) {
        let press = b.method(page, ROOT, "press", &[], T::VOID, |_| steps(vec![change]));
        b.program.funcs[press].is_async = true;
        b.program.comps[page].mounts.push(press);
    }
    let given = ExprKind::Call(sorted, vec![], vec![cell(own, list)]);
    let usage = instance(table, vec![(rows, make(given, list))]);
    b.view(page, ROOT, View::Comp(Box::new(usage)));
    let text = print::program(&run(b.finish(), &release()));
    // It is still the list that this gives.
    assert!(text.contains("@rows: List.sorted"), "{text}");
    text
}

/// What a table has for many rows goes where the program says that there are few, and stays as soon as something could be put into the list.
#[test]
fn a_list_that_never_gets_long_has_no_part_for_many() {
    let few = |list| make(ExprKind::List(vec![int(4), int(5)]), list);
    let text = with_rows(|_, rows, _, list| Some(assign_cell(rows, few(list))));
    assert!(!text.contains("many"), "{text}");
    let text = with_rows(|_, rows, push, list| {
        let rows = Place {
            root: PlaceRoot::Cell(rows),
            path: vec![],
            ty: list,
        };
        let add = ExprKind::CallMut(push, vec![], Box::new(rows), vec![int(4)]);
        Some(discard(make(add, T::VOID)))
    });
    assert!(text.contains("many"), "{text}");
    let text = with_rows(|b, rows, _, list| {
        let load = b.intrinsic("load", &[], list);
        let loaded = make(ExprKind::Call(load, vec![], vec![]), list);
        Some(assign_cell(rows, loaded))
    });
    assert!(text.contains("many"), "{text}");
}

#[test]
fn views_with_constant_conditions() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let debug = b.state(page, "debug", boolean(false));
    let count = b.state(page, "count", int(0));
    let grow = b.method(page, ROOT, "grow", &[], T::VOID, |_| {
        steps(vec![assign_cell(count, int(9))])
    });
    b.program.funcs[grow].is_async = true;
    b.program.comps[page].mounts.push(grow);
    let text = |e: Expr| View::Node(Box::new(text_node(Code::constant(e))));
    let (yes, no) = (b.block(page, ROOT), b.block(page, ROOT));
    let inner = b.block(page, no);
    let shown = b.code(|_| {
        convert(
            Conversion::ToString,
            add(cell(count, T::INT), int(1)),
            T::STR,
        )
    });
    let shown = b.block_cell(page, no, "shown", T::STR, CellKind::Let(shown));
    b.view(page, yes, text(string("debugging")));
    b.view(page, inner, text(cell(shown, T::STR)));
    let positive = Code::constant(lt(int(0), cell(count, T::INT)));
    b.view(
        page,
        no,
        View::If {
            cond: positive,
            then: inner,
            or_else: None,
            span: Span::default(),
        },
    );
    let mut root = column(vec![
        text(string("first")),
        View::If {
            cond: Code::constant(cell(debug, T::BOOL)),
            then: yes,
            or_else: Some(no),
            span: Span::default(),
        },
        text(string("last")),
    ]);
    root.attrs.push(Attr::constant(PropId::PadTop, px(1.0)));
    let rule = |cond, prop, value: f64| Rule {
        cond,
        attrs: vec![Attr::constant(prop, px(value))],
    };
    let is_debug = || StyleCond::Code(Code::constant(cell(debug, T::BOOL)));
    let hovered = || StyleCond::Interaction(Interaction::Hovered);
    root.rules = vec![
        rule(is_debug(), PropId::PadTop, 2.0),
        rule(StyleCond::Not(Box::new(is_debug())), PropId::PadTop, 3.0),
        rule(
            StyleCond::All(vec![hovered(), StyleCond::Not(Box::new(is_debug()))]),
            PropId::PadStart,
            4.0,
        ),
        // Comes after one that sets the same, so it has to stay a rule.
        rule(StyleCond::Not(Box::new(is_debug())), PropId::PadStart, 5.0),
        rule(
            StyleCond::Any(vec![is_debug(), hovered()]),
            PropId::PadBottom,
            6.0,
        ),
    ];
    b.view(page, ROOT, View::Node(Box::new(root)));
    let watched = b.code(|_| if_else(cell(debug, T::BOOL), cell(count, T::INT), int(0)));
    let react = b.method(page, ROOT, "react", &[], T::VOID, |_| {
        steps(vec![assign_cell(count, int(1))])
    });
    b.program.funcs[react].is_async = true;
    b.program.comps[page].watches.push(Watch {
        value: watched,
        func: react,
    });
    let after = run(b.finish(), &release());
    assert_eq!(
        print::component(&after, CompId(0)),
        r#"component Page export {
  state @count: int = 0
  let @shown: string in 0 = text(@count + 1) deps {@count}
  mount grow#0
  block 0() let @shown {
    Column {
      pad_top = 3.0px
      when hovered {
        pad_start = 4.0px
      }
      when true {
        pad_start = 5.0px
      }
      when hovered {
        pad_bottom = 6.0px
      }
      Text {
        text = "first"
      }
      if 0 < @count deps {@count} => block 1
      Text {
        text = "last"
      }
    }
  }
  block 1 in 0() {
    Text {
      text = @shown deps {@count, @shown}
    }
  }
}
"#
    );
}

// Everything

#[test]
fn the_sample_stays_correct() {
    let program = mono(sample().program).unwrap();
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        for favor in [
            Optimize::Balanced,
            Optimize::Speed,
            Optimize::Size,
            Optimize::Memory,
        ] {
            let options = OptOptions {
                level,
                favor,
                ..OptOptions::default()
            };
            let once = run(program.clone(), &options);
            assert_eq!(
                print::program(&once),
                print::program(&run(program.clone(), &options))
            );
            run(once, &options);
        }
    }
}

#[test]
fn generic_programs_and_no_level_change_nothing() {
    let program = sample().program;
    let before = print::program(&program);
    assert_eq!(print::program(&opt(program, &release())), before);
    let program = mono(sample().program).unwrap();
    let before = print::program(&program);
    let none = OptOptions {
        level: OptLevel::None,
        ..release()
    };
    assert_eq!(print::program(&opt(program, &none)), before);
}

#[test]
fn unused_functions_stay_when_asked_for() {
    let make_program = || {
        let mut b = Builder::new();
        b.func("unused", &[], T::INT, |_| int(1));
        b.finish()
    };
    let names = |p: Program| {
        p.funcs
            .iter()
            .map(|f| f.name.to_string())
            .collect::<Vec<_>>()
    };
    assert!(names(opt(make_program(), &release())).is_empty());
    let keep = OptOptions {
        keep_unused: true,
        ..release()
    };
    assert_eq!(names(opt(make_program(), &keep)), ["unused"]);
}

/// Another instance has cells of its own, which its functions change.
#[test]
fn reads_of_a_service_stay_in_order() {
    let mut b = Builder::new();
    // service Clock { state time: int; func advance() { time += 1 }; computed inverse = 1 / time }
    let advance = b.declare("clock.advance", &[], T::VOID);
    let service = b.program.services.push(Service {
        name: "clock".into(),
        span: Span::default(),
        is_library: true,
        methods: vec![advance],
        cells: vec![],
        default: Some(CompId(0)),
    });
    let comp = b.component("Clock");
    // Nobody reads this one, so the others get new numbers.
    b.state(comp, "unused", int(0));
    let time = b.state(comp, "time", int(0));
    let inverse = b.code(|_| binary(BinaryOp::Div, int(1), cell(time, T::INT)));
    b.cell(comp, "inverse", T::INT, CellKind::Computed(inverse));
    let advance = b.method(comp, ROOT, "advance", &[], T::VOID, |_| {
        steps(vec![assign_cell(time, add(cell(time, T::INT), int(1)))])
    });
    b.program.comps[comp].kind = CompKind::Service;
    b.program.comps[comp].implements = Some(Implements {
        service,
        methods: vec![advance],
        cells: vec![],
    });
    let clock = b.ty(Ty::Service(service, comp));
    let made = || make(ExprKind::MakeService(comp, vec![]), clock);
    let read = |of: Expr, i| make(ExprKind::Field(Box::new(of), i), T::INT);
    let call = |of: Expr| make(ExprKind::Call(advance, vec![], vec![of]), T::VOID);

    b.func("directly", &[], T::INT, |f| {
        let (clock, start) = f.bind("clock", made());
        let (before, bind) = f.bind("before", read(f.get(clock), 1));
        block(
            vec![start, bind, discard(call(f.get(clock)))],
            f.get(before),
        )
    });
    // The same through a function that is too large to be put in place.
    let get = b.func("get", &[("clock", clock)], T::INT, |f| {
        let mut stmts = vec![];
        let (sum, declare) = f.var("sum", int(0));
        stmts.push(declare);
        for _ in 0..200 {
            stmts.push(assign_op(BinaryOp::Add, sum, read(f.param(0), 1)));
        }
        block(stmts, f.get(sum))
    });
    b.func("through", &[], T::INT, |f| {
        let (clock, start) = f.bind("clock", made());
        let (before, bind) = f.bind("before", f.call(get, vec![f.get(clock)]));
        block(
            vec![start, bind, discard(call(f.get(clock)))],
            f.get(before),
        )
    });
    // Nobody wants the value, but the division stops the program.
    b.func("stops", &[], T::VOID, |f| {
        let (clock, start) = f.bind("clock", made());
        steps(vec![
            start,
            discard(read(f.get(clock), 2)),
            discard(read(f.get(clock), 1)),
        ])
    });
    let after = run(b.finish(), &keeping());
    assert_eq!(
        body(&after, "directly"),
        "{\n  let clock = make Clock()\n  let before = clock.0\n  advance#1(clock)\n  before\n}"
    );
    assert_eq!(
        body(&after, "through"),
        "{\n  let clock = make Clock()\n  let before = get#3(clock)\n  advance#1(clock)\n  before\n}"
    );
    assert_eq!(body(&after, "stops"), "{\n  make Clock().1\n}");
}

/// The computed value of a service can stop the program, also when it is read through a cell of a component.
#[test]
fn what_a_service_computes_can_stop() {
    let mut b = Builder::new();
    let service = b.program.services.push(Service {
        name: "sum".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![],
        cells: vec![("total".into(), T::INT), ("half".into(), T::INT)],
        default: Some(CompId(0)),
    });
    let comp = b.component("Sum");
    let start = b.prop(comp, "start", T::INT, Some(int(1)));
    let total = b.code(|_| add(cell(start, T::INT), int(1)));
    let total = b.cell(comp, "total", T::INT, CellKind::Computed(total));
    let half = b.code(|_| binary(BinaryOp::BitAnd, cell(start, T::INT), int(1)));
    let half = b.cell(comp, "half", T::INT, CellKind::Computed(half));
    b.program.comps[comp].kind = CompKind::Service;
    b.program.comps[comp].implements = Some(Implements {
        service,
        methods: vec![],
        cells: vec![total, half],
    });
    let ignore = b.func("ignore", &[("x", T::INT)], T::STR, |_| string("ignored"));
    let page = b.component("Page");
    let texts = ["total", "half"].into_iter().enumerate().map(|(i, name)| {
        let read = b.cell(page, name, T::INT, CellKind::Service(service, i as u32));
        let call = ExprKind::Call(ignore, vec![], vec![cell(read, T::INT)]);
        View::Node(Box::new(text_node(Code::constant(make(call, T::STR)))))
    });
    let texts = column(texts.collect());
    b.view(page, ROOT, View::Node(Box::new(texts)));
    let after = run(b.finish(), &release());
    let page = print::component(&after, page);
    assert!(page.contains("@total") && !page.contains("@half"), "{page}");
}

/// What a service computes and nobody reads isn't there, with all that only it needed. The others keep their values. State stays, as others may hear of it.
#[test]
fn what_nobody_reads_of_a_service_goes() {
    let mut b = Builder::new();
    let film = b.declare("tape.picture", &[("line", T::INT)], T::INT);
    b.program.funcs[film].body = FuncBody::Intrinsic("tape.picture".into());
    let service = b.program.services.push(Service {
        name: "player".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![],
        cells: ["picture", "line", "place"]
            .map(|name| (name.into(), T::INT))
            .to_vec(),
        default: Some(CompId(0)),
    });
    let comp = b.component("Player");
    let line = b.state(comp, "line", int(1));
    let picture = b.code(|_| {
        make(
            ExprKind::Call(film, vec![], vec![cell(line, T::INT)]),
            T::INT,
        )
    });
    let picture = b.cell(comp, "picture", T::INT, CellKind::Computed(picture));
    let start = b.prop(comp, "start", T::INT, Some(int(1)));
    let place = b.code(|_| add(cell(start, T::INT), int(1)));
    let place = b.cell(comp, "place", T::INT, CellKind::Computed(place));
    b.program.comps[comp].kind = CompKind::Service;
    b.program.comps[comp].implements = Some(Implements {
        service,
        methods: vec![],
        cells: vec![picture, line, place],
    });
    let page = b.component("Page");
    let read = b.cell(page, "place", T::INT, CellKind::Service(service, 2));
    let shown = b.declare("weekday_text", &[("x", T::INT)], T::STR);
    b.program.funcs[shown].body = FuncBody::Intrinsic("weekday_text".into());
    let call = ExprKind::Call(shown, vec![], vec![cell(read, T::INT)]);
    let text = text_node(Code::constant(make(call, T::STR)));
    b.view(page, ROOT, View::Node(Box::new(text)));
    let program = b.finish();
    let names = |p: &Program| -> Vec<String> {
        let cells = p.services.iter().flat_map(|of| &of.cells);
        cells.map(|(name, _)| name.to_string()).collect()
    };
    let after = run(program.clone(), &release());
    assert_eq!(names(&after), ["line", "place"]);
    assert!(print::component(&after, page).contains("of player.place"));
    assert!(
        !after
            .funcs
            .iter()
            .any(|f| f.name.as_str() == "tape.picture")
    );
    assert_eq!(names(&run(program, &keeping())).len(), 3);
}

/// What `TestClock(at: …)` is given is read by its functions, which are parts of the runtimes.
#[test]
fn intrinsics_of_a_service_keep_its_properties() {
    let mut b = Builder::new();
    let now = b.declare("clock.now", &[], T::INT);
    let service = b.program.services.push(Service {
        name: "clock".into(),
        span: Span::default(),
        is_library: true,
        methods: vec![now],
        cells: vec![],
        default: Some(CompId(0)),
    });
    let comp = b.component("TestClock");
    let at = b.prop(comp, "at", T::INT, Some(int(0)));
    let now = b.method(comp, ROOT, "now", &[], T::INT, |_| int(0));
    b.program.funcs[now].body = FuncBody::Intrinsic("testclock.now".into());
    b.program.comps[comp].kind = CompKind::Service;
    b.program.comps[comp].implements = Some(Implements {
        service,
        methods: vec![now],
        cells: vec![],
    });
    let clock = b.ty(Ty::Service(service, comp));
    b.func("main", &[], T::INT, |_| {
        let made = make(ExprKind::MakeService(comp, vec![(at, int(5))]), clock);
        make(ExprKind::Call(now, vec![], vec![made]), T::INT)
    });
    let after = run(b.finish(), &keeping());
    assert_eq!(body(&after, "main"), "now#1(make TestClock(@at: 5))");
}

/// Deep nesting must not make anything take quadratic time or more.
#[test]
fn long_code_is_fast_enough() {
    let mut b = Builder::new();
    b.func("f", &[("x", T::INT), ("on", T::BOOL)], T::INT, |f| {
        let (total, declare) = f.var("total", int(0));
        let mut stmts = vec![declare];
        for i in 0..3000 {
            let (y, bind) = f.bind("y", binary(BinaryOp::BitXor, f.param(0), int(i)));
            stmts.push(bind);
            stmts.push(assign_op(BinaryOp::Add, total, f.get(y)));
            let set = steps(vec![assign(total, int(i))]);
            stmts.push(discard(if_only(f.param(1), set)));
        }
        block(stmts, f.get(total))
    });
    let start = std::time::Instant::now();
    run(b.finish(), &keeping());
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn nothing_of_a_node_is_lost() {
    // Kinds of nodes that only have attributes keep them all.
    let mut b = Builder::new();
    let comp = b.component("A");
    let view = node(
        NodeKind::Row,
        vec![(PropId::PadTop, px(1.0)), (PropId::Opacity, float(0.5))],
        vec![],
    );
    b.view(comp, ROOT, view);
    let after = run(b.finish(), &release());
    assert_eq!(attrs(&after, CompId::new(0)).len(), 2);
}

#[test]
fn a_block_whose_names_nothing_sets_is_empty() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let count = b.state(page, "count", int(1));
    let grow = b.method(page, ROOT, "grow", &[], T::VOID, |_| {
        steps(vec![assign_cell(count, int(9))])
    });
    b.program.funcs[grow].is_async = true;
    b.program.comps[page].mounts.push(grow);
    let shown = b.block(page, ROOT);
    let n = b.block_cell(page, shown, "n", T::INT, CellKind::Item);
    let text = |id| {
        let text = convert(Conversion::ToString, cell(id, T::INT), T::STR);
        View::Node(Box::new(text_node(Code::constant(text))))
    };
    b.view(page, shown, text(n));
    // As a lambda in the block that nothing calls anymore. It goes too, also where unused functions stay.
    b.method(page, shown, "read", &[], T::INT, |_| cell(n, T::INT));
    // The sum may be too large, so it stays. But nothing sets `n` after it.
    let maybe = b.optional(T::INT);
    let names = Pattern::Some(Box::new(Pattern::Bind(PatternVar::Cell(n))));
    let never = make(
        ExprKind::Is(Box::new(make(ExprKind::None, maybe)), Box::new(names)),
        T::BOOL,
    );
    let two = eq(add(cell(count, T::INT), cell(count, T::INT)), int(2));
    let branch = View::If {
        cond: Code::constant(make(ExprKind::And(Box::new(two), Box::new(never)), T::BOOL)),
        then: shown,
        or_else: None,
        span: Span::default(),
    };
    let root = column(vec![branch, text(count)]);
    b.view(page, ROOT, View::Node(Box::new(root)));
    let after = run(b.finish(), &keeping());
    assert_eq!(
        print::component(&after, CompId(0)),
        r#"component Page export {
  state @count: int = 1
  mount grow#0
  block 0() {
    Column {
      if ((@count + @count) == 2) && false deps {@count} => block 1
      Text {
        text = text(@count) deps {@count}
      }
    }
  }
  block 1 in 0() {}
}
"#
    );
}

#[test]
fn steps_before_a_test_with_names_stay_there() {
    let mut b = Builder::new();
    let maybe = b.optional(T::INT);
    let params: &[(&str, TyId)] = &[("a", T::INT), ("x", maybe)];
    b.func("f", params, T::INT, |f| {
        let n = f.name("n", T::INT);
        let is = make(
            ExprKind::Is(
                Box::new(f.param(1)),
                Box::new(Pattern::Some(Box::new(bound(n)))),
            ),
            T::BOOL,
        );
        let and = |a, b| make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL);
        let may_stop = discard(binary(BinaryOp::Div, int(1), f.param(0)));
        let inner = and(block(vec![may_stop], lt(f.param(0), int(9))), is);
        if_else(and(lt(int(-9), f.param(0)), inner), f.get(n), int(0))
    });
    assert_eq!(
        body(&run(b.finish(), &keeping()), "f"),
        "if (-9 < a) && ({
  1 / a
  a < 9
} && (x is some(n))) then n else 0"
    );
}

/// A `defer` that stands directly in a `mount` runs when the instance goes away, and every other one at the end of its block. So the
/// block of a function that a `mount` calls can't take the place of the block of the `mount`.
#[test]
fn a_defer_of_a_block_in_a_mount_ends_with_the_block() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let count = b.state(page, "count", int(1));
    let grow = |by: i32| steps(vec![assign_cell(count, add(cell(count, T::INT), int(by)))]);
    let later = |by: i32| stmt(StmtKind::Defer(grow(by)));
    let inner = b.method(page, ROOT, "inner", &[], T::VOID, |_| steps(vec![later(1)]));
    let calls = b.method(page, ROOT, "calls", &[], T::VOID, |f| {
        steps(vec![discard(f.call(inner, vec![]))])
    });
    let branch = b.method(page, ROOT, "branch", &[], T::VOID, |_| {
        steps(vec![discard(if_only(boolean(true), steps(vec![later(2)])))])
    });
    let direct = b.method(page, ROOT, "direct", &[], T::VOID, |_| {
        steps(vec![later(3)])
    });
    for mount in [calls, branch, direct] {
        b.program.funcs[mount].is_async = true;
        b.program.comps[page].mounts.push(mount);
    }
    let shown = convert(Conversion::ToString, cell(count, T::INT), T::STR);
    b.view(
        page,
        ROOT,
        View::Node(Box::new(text_node(Code::constant(shown)))),
    );
    let after = run(b.finish(), &release());
    // What stands directly in the block of each.
    let direct = after.comps[CompId(0)].mounts.iter().map(|mount| {
        let FuncBody::Expr(body) = &after.funcs[*mount].body else {
            panic!("a mount without a body")
        };
        let ExprKind::Block(stmts, _) = &body.kind else {
            panic!("{body:?}")
        };
        stmts.iter().any(|s| matches!(s.kind, StmtKind::Defer(_)))
    });
    assert_eq!(direct.collect::<Vec<_>>(), [false, false, true]);
}

/// A kernel with an `int` for each parameter, and its `over` with these lists.
fn kernel(
    b: &mut Builder,
    name: &str,
    lists: &[bool],
    make: impl FnOnce(&mut Body<'_>) -> Expr,
) -> (FuncId, FuncId) {
    let names = ["x", "y", "z"];
    let params: Vec<_> = names[..lists.len()].iter().map(|n| (*n, T::INT)).collect();
    let reference = b.func(&format!("{name}.reference"), &params, T::INT, make);
    let func = b.declare(name, &params, T::INT);
    let id = b.program.kernels.push(Kernel {
        func,
        reference,
        impls: Vec::new(),
        card: None,
        verify: Verify::Exhaustive,
        keep: None,
    });
    b.program.funcs[func].body = FuncBody::Kernel(id);
    let ints = b.list(T::INT);
    let ty = b.func_ty(&vec![T::INT; lists.len()], T::INT);
    let mut all = vec![("kernel", ty)];
    let of = |is_list: bool| if is_list { ints } else { T::INT };
    all.extend(
        names
            .iter()
            .zip(lists)
            .map(|(n, is_list)| (*n, of(*is_list))),
    );
    let over = b.intrinsic("kernel.over", &all, ints);
    (func, over)
}

fn over(b: &mut Body<'_>, (func, over): (FuncId, FuncId), args: Vec<Expr>) -> Expr {
    let mut all = vec![b.closure(func, Vec::new())];
    all.extend(args);
    b.call(over, all)
}

fn half(b: &mut Body<'_>) -> Expr {
    binary(BinaryOp::Div, b.param(0), int(2))
}

/// How many times `f` goes through lists, after `make` with two that can't stop and one that can.
fn loops(
    options: &OptOptions,
    make: impl FnOnce(&mut Body<'_>, [(FuncId, FuncId); 4]) -> Expr,
) -> usize {
    let mut b = Builder::new();
    let halve = kernel(&mut b, "halve", &[true], half);
    let smaller = kernel(&mut b, "smaller", &[true, true], |b| {
        if_else(lt(b.param(0), b.param(1)), b.param(0), b.param(1))
    });
    let more = kernel(&mut b, "more", &[true], |b| add(b.param(0), int(1)));
    let sum = kernel(&mut b, "sum", &[true, true], |b| {
        add(b.param(0), b.param(1))
    });
    let ints = b.list(T::INT);
    b.func("f", &[("xs", ints), ("ys", ints)], ints, |b| {
        make(b, [halve, smaller, more, sum])
    });
    let program = run(b.finish(), options);
    body(&program, "f").matches(".over").count()
}

#[test]
fn kernels_in_a_row_are_one() {
    let mut b = Builder::new();
    let halve = kernel(&mut b, "halve", &[true], half);
    let more = kernel(&mut b, "more", &[true], |b| add(b.param(0), int(1)));
    let ints = b.list(T::INT);
    b.func("f", &[("xs", ints)], ints, |b| {
        let first = over(b, halve, vec![b.param(0)]);
        over(b, more, vec![first])
    });
    let program = run(b.finish(), &keeping());
    let made = program.kernels.iter().last().expect("a kernel");
    assert_eq!(program.kernels.len(), 3);
    assert_eq!(program.funcs[made.func].name, "halve_more");
    assert_eq!(
        body(&program, "f"),
        "halve_more.over#9(closure halve_more#8[], xs)"
    );
}

#[test]
fn kernels_in_a_row_stop_as_before() {
    let count = |make: fn(&mut Body<'_>, [(FuncId, FuncId); 4]) -> Expr| loops(&keeping(), make);
    let one = count(|b, [halve, ..]| over(b, halve, vec![b.param(0)]));
    assert_ne!(one, 0);
    // One of the two can stop.
    let made = count(|b, [halve, _, more, _]| {
        let first = over(b, more, vec![b.param(0)]);
        over(b, halve, vec![first])
    });
    assert_eq!(made, one);
    // Both can.
    let made = count(|b, [_, _, more, sum]| {
        let first = over(b, more, vec![b.param(0)]);
        over(b, sum, vec![first, b.param(1)])
    });
    assert_eq!(made, 2 * one);
    // The counts are compared before anything, and after a kernel that can't stop.
    let made = count(|b, [halve, smaller, ..]| {
        let first = over(b, halve, vec![b.param(0)]);
        over(b, smaller, vec![first, b.param(1)])
    });
    assert_eq!(made, one);
    // The first one stops before the counts of the second are compared.
    let made = count(|b, [_, smaller, more, _]| {
        let first = over(b, more, vec![b.param(0)]);
        over(b, smaller, vec![first, b.param(1)])
    });
    assert_eq!(made, 2 * one);
    // Unless the other list is one of its own.
    let made = count(|b, [_, smaller, more, _]| {
        let first = over(b, more, vec![b.param(0)]);
        over(b, smaller, vec![first, b.param(0)])
    });
    assert_eq!(made, one);
    // With a name for the list in between, which nothing else reads.
    let made = count(|b, [halve, _, more, _]| {
        let first = over(b, halve, vec![b.param(0)]);
        let (name, first) = b.bind("first", first);
        let second = over(b, more, vec![b.get(name)]);
        make(
            ExprKind::Block(vec![first], Some(Box::new(second.clone()))),
            second.ty,
        )
    });
    assert_eq!(made, one);
    let made = count(|b, [halve, smaller, ..]| {
        let first = over(b, halve, vec![b.param(0)]);
        let (name, first) = b.bind("first", first);
        let second = over(b, smaller, vec![b.get(name), b.get(name)]);
        make(
            ExprKind::Block(vec![first], Some(Box::new(second.clone()))),
            second.ty,
        )
    });
    assert_eq!(made, 2 * one);
}
