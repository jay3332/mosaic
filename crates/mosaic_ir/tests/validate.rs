//! The validator accepts correct programs and finds every kind of damage.

mod common;

use common::{ROOT, Sample, column, sample, space, text_node};
use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    validate::{Stage, assert_valid, validate},
    *,
};

type T = TypeTable;

#[test]
fn accepts_the_sample() {
    assert_valid(&sample().program, Stage::Checked);
}

#[test]
fn generic_programs_are_not_specialized() {
    let errors = validate(&sample().program, Stage::Mono);
    assert!(errors.iter().any(|e| e.contains("still")), "{errors:?}");
}

/// Damages the sample and expects a message.
#[track_caller]
fn broken(message: &str, damage: impl FnOnce(&mut Sample)) {
    let mut s = sample();
    damage(&mut s);
    let errors = validate(&s.program, Stage::Checked);
    assert!(
        errors.iter().any(|e| e.contains(message)),
        "expected {message:?} in {errors:#?}"
    );
}

/// A function with this body must be refused.
#[track_caller]
fn bad_body(message: &str, ret: TyId, body: impl FnOnce(&mut Body<'_>) -> Expr) {
    let mut b = Builder::new();
    b.func("f", &[("n", T::INT), ("s", T::STR)], ret, body);
    let program = b.finish();
    let errors = validate(&program, Stage::Mono);
    assert!(
        errors.iter().any(|e| e.contains(message)),
        "expected {message:?} in {errors:#?}"
    );
}

/// A function with this body must be accepted.
#[track_caller]
fn good_body(ret: TyId, body: impl FnOnce(&mut Body<'_>) -> Expr) {
    let mut b = Builder::new();
    b.func("f", &[("n", T::INT), ("s", T::STR)], ret, body);
    assert_valid(&b.finish(), Stage::Mono);
}

#[test]
fn ids_out_of_range() {
    broken("mentions number 99", |s| {
        s.program.funcs[s.label].ret = TyId(99999)
    });
    bad_body("mentions number 99 of 2 locals", T::INT, |_| {
        make(ExprKind::Local(LocalId(99)), T::INT)
    });
    bad_body("mentions number 7 of 0 globals", T::INT, |_| {
        make(ExprKind::Global(GlobalId(7)), T::INT)
    });
    bad_body("cells", T::INT, |_| cell(CellId(0), T::INT));
    broken("blocks", |s| {
        s.program.comps[s.page].blocks[BlockId(1)].parent = Some(BlockId(77))
    });
}

#[test]
fn types_of_operators() {
    bad_body("no `+` for `int` and `string`", T::INT, |f| {
        add(f.param(0), f.param(1))
    });
    bad_body("no `*` for `float` and `px`", T::PX, |_| {
        mul(float(1.0), px(1.0))
    });
    bad_body("no `*` for `px` and `px`", T::PX, |_| mul(px(1.0), px(1.0)));
    bad_body("no `+` for `string` and `string`", T::STR, |f| {
        add(f.param(1), f.param(1))
    });
    bad_body("no `<<`", T::INT64, |_| {
        let big = make(ExprKind::Const(Const::Int(1)), T::INT64);
        binary(BinaryOp::Shl, big.clone(), big)
    });
    bad_body("recorded as `px` instead of `float`", T::PX, |_| {
        make(
            ExprKind::Binary(BinaryOp::Div, Box::new(px(1.0)), Box::new(px(2.0))),
            T::PX,
        )
    });
    good_body(T::FLOAT, |_| binary(BinaryOp::Div, px(1.0), px(2.0)));
    good_body(T::PX, |_| mul(px(1.0), float(2.0)));
    bad_body("no `Not` for `float`", T::FLOAT, |_| {
        unary(UnaryOp::Not, float(1.0))
    });
    bad_body("no `==`", T::BOOL, |f| {
        let ty = f.program.types.intern(Ty::Func {
            is_async: false,
            params: vec![],
            ret: T::INT,
        });
        let view = make(
            ExprKind::MakeView(Box::new(instance(CompId(0), vec![]))),
            T::VIEW,
        );
        let _ = ty;
        f.program.comps.push(sample().program.comps.raw[1].clone());
        f.program.comps.raw[0] = Builder::new().tap_component();
        eq(view.clone(), view)
    });
}

trait Tap {
    fn tap_component(self) -> Component;
}
impl Tap for Builder {
    fn tap_component(mut self) -> Component {
        let id = self.component("Empty");
        self.program.comps[id].clone()
    }
}

#[test]
fn conversions() {
    bad_body("IntToFloat doesn't go from `string`", T::FLOAT, |f| {
        convert(Conversion::IntToFloat, f.param(1), T::FLOAT)
    });
    bad_body("Retag doesn't go from `ByteSize`", T::FLOAT, |_| {
        convert(
            Conversion::Retag,
            make(ExprKind::Const(Const::Int(1)), T::BYTES),
            T::FLOAT,
        )
    });
    good_body(T::PX, |_| convert(Conversion::Retag, float(1.0), T::PX));
}

#[test]
fn constants() {
    bad_body("not a constant of type `int`", T::INT, |_| {
        make(ExprKind::Const(Const::Int(1 << 40)), T::INT)
    });
    bad_body("not a constant of type `int`", T::INT, |_| {
        make(ExprKind::Const(Const::Float(1.0)), T::INT)
    });
    bad_body("not a constant of type `float32`", T::FLOAT32, |_| {
        make(ExprKind::Const(Const::Float(0.1)), T::FLOAT32)
    });
}

#[test]
fn locals_are_set_before_use() {
    bad_body("`x.2` is read where it may not be set", T::INT, |f| {
        let (x, set) = f.bind("x", int(1));
        block(
            vec![
                discard(if_only(boolean(true), steps(vec![]))),
                discard(if_only(lt(f.param(0), int(3)), steps(vec![set]))),
            ],
            f.get(x),
        )
    });
    bad_body("`y.2` is read where it may not be set", T::INT, |f| {
        let y = f.name("y", T::INT);
        let some = f.some(f.param(0));
        let is = make(
            ExprKind::Is(Box::new(some), Box::new(Pattern::Some(Box::new(bound(y))))),
            T::BOOL,
        );
        if_else(is, int(0), f.get(y))
    });
    good_body(T::INT, |f| {
        let y = f.name("y", T::INT);
        let some = f.some(f.param(0));
        let is = make(
            ExprKind::Is(Box::new(some), Box::new(Pattern::Some(Box::new(bound(y))))),
            T::BOOL,
        );
        let both = make(
            ExprKind::And(Box::new(is), Box::new(lt(f.get(y), int(5)))),
            T::BOOL,
        );
        let not = unary(UnaryOp::Not, both);
        if_else(not, int(0), f.get(y))
    });
    bad_body("`x.2` is introduced more than once", T::INT, |f| {
        let (x, set) = f.bind("x", int(1));
        block(vec![set.clone(), set], f.get(x))
    });
    bad_body("is changed but isn't `var`", T::VOID, |f| {
        let (x, set) = f.bind("x", int(1));
        steps(vec![set, assign(x, int(2))])
    });
    // A loop body may not run.
    bad_body("may not be set", T::INT, |f| {
        let (x, set) = f.bind("x", int(1));
        block(
            vec![while_loop(lt(f.param(0), int(3)), vec![set])],
            f.get(x),
        )
    });
    // An endless loop is only left with `break`.
    good_body(T::INT, |f| {
        let (x, set) = f.bind("x", int(1));
        block(
            vec![while_loop(boolean(true), vec![set, stmt(StmtKind::Break)])],
            f.get(x),
        )
    });
}

#[test]
fn control_flow() {
    bad_body("this block can end", T::INT, |_| {
        make(ExprKind::Block(vec![], None), T::NEVER)
    });
    good_body(T::INT, |_| {
        make(ExprKind::Block(vec![ret(int(1))], None), T::NEVER)
    });
    bad_body("outside of a loop", T::VOID, |_| {
        steps(vec![stmt(StmtKind::Break)])
    });
    bad_body("returns nothing", T::INT, |_| {
        make(
            ExprKind::Block(vec![stmt(StmtKind::Return(None))], None),
            T::NEVER,
        )
    });
    bad_body("`else` of a `let` must leave", T::INT, |f| {
        let some = f.some(int(1));
        let x = f.name("x", T::INT);
        let bind = stmt(StmtKind::LetPattern(
            Pattern::Some(Box::new(bound(x))),
            some,
            Some(steps(vec![])),
        ));
        block(vec![bind], f.get(x))
    });
    bad_body("`return` in `defer`", T::VOID, |_| {
        steps(vec![stmt(StmtKind::Defer(steps(vec![stmt(
            StmtKind::Return(None),
        )])))])
    });
    bad_body("`await` outside of an async function", T::INT, |f| {
        let task = f.program.types.intern(Ty::Task(T::INT));
        let mut b = Builder {
            program: std::mem::take(f.program),
        };
        let work = b.func("work", &[], T::INT, |_| int(1));
        b.program.funcs[work].is_async = true;
        *f.program = b.program;
        make(
            ExprKind::Await(Box::new(make(ExprKind::Call(work, vec![], vec![]), task))),
            T::INT,
        )
    });
}

#[test]
fn patterns() {
    bad_body("doesn't fit `int`", T::INT, |f| {
        match_on(
            f.param(0),
            vec![(Pattern::None, int(1)), (Pattern::Any, int(2))],
        )
    });
    bad_body("don't bind the same names", T::INT, |f| {
        let x = f.name("x", T::INT);
        let some = f.some(f.param(0));
        let either = Pattern::Or(vec![Pattern::Some(Box::new(bound(x))), Pattern::None]);
        match_on(some, vec![(either, int(1))])
    });
    good_body(T::INT, |f| {
        let x = f.name("x", T::INT);
        let pair = f.tuple(vec![f.param(0), f.param(0)]);
        let one = || Pattern::Const(Const::Int(1));
        let either = Pattern::Or(vec![
            Pattern::Tuple(vec![one(), bound(x)]),
            Pattern::Tuple(vec![bound(x), one()]),
        ]);
        match_on(pair, vec![(either, f.get(x)), (Pattern::Any, int(0))])
    });
}

#[test]
fn structs_and_calls() {
    broken("1 fields instead of 2", |s| {
        let track = s.track;
        let ty = s.program.types.intern(Ty::Struct(track, vec![]));
        s.program.globals.push(Global {
            name: "g".into(),
            ty,
            value: Code::constant(make(ExprKind::Struct(vec![int(1)]), ty)),
            span: Default::default(),
        });
    });
    broken("0 arguments instead of 1", |s| {
        let call = make(ExprKind::Call(s.label, vec![], vec![]), T::STR);
        s.program.contexts.raw[0].default = Code::constant(call);
    });
    broken("wrong number of type arguments", |s| {
        let ints = s.program.types.intern(Ty::List(T::INT));
        let maybe = s.program.types.intern(Ty::Optional(T::INT));
        let list = make(ExprKind::List(vec![]), ints);
        let call = make(ExprKind::Call(s.first, vec![], vec![list]), maybe);
        s.program.globals.push(Global {
            name: "g".into(),
            ty: maybe,
            value: Code::constant(call),
            span: Default::default(),
        });
    });
    broken("the result is `string` instead of `T?`", |s| {
        let ints = s.program.types.intern(Ty::List(T::INT));
        let list = make(ExprKind::List(vec![]), ints);
        let call = make(ExprKind::Call(s.first, vec![T::INT], vec![list]), T::STR);
        s.program.globals.push(Global {
            name: "g".into(),
            ty: T::STR,
            value: Code::constant(call),
            span: Default::default(),
        });
    });
}

#[test]
fn cells_and_scopes() {
    broken("this cell can't be used here", |s| {
        // The item of the `for`, used outside of it.
        let page = &mut s.program.comps[s.page];
        let item = page.blocks[BlockId(1)].params[0];
        let ty = page.cells[item].ty;
        page.watches[0].value = Code::constant(cell(item, ty));
    });
    broken("isn't `state`", |s| {
        let row = s.row;
        let handler = s
            .program
            .funcs
            .iter()
            .position(|f| f.name == "Row.on_click")
            .unwrap();
        s.program.funcs.raw[handler].body =
            FuncBody::Expr(steps(vec![assign_cell(CellId(1), int(3))]));
        let _ = row;
    });
    broken("belongs to another instance", |s| {
        let load = s
            .program
            .funcs
            .iter()
            .position(|f| f.name == "load")
            .unwrap();
        let task = s.program.funcs.raw[load].ret;
        let task = s.program.types.intern(Ty::Task(task));
        s.program.comps[s.row].watches.push(Watch {
            value: Code::constant(make(
                ExprKind::Call(FuncId(load as u32), vec![], vec![int(1)]),
                task,
            )),
            func: FuncId(load as u32),
        });
    });
    broken("nested in itself", |s| {
        let blocks = &mut s.program.comps[s.page].blocks;
        blocks[BlockId(1)].parent = Some(BlockId(2));
        blocks[BlockId(2)].parent = Some(BlockId(1));
    });
    broken("has no value yet", |s| {
        let page = &mut s.program.comps[s.page];
        let CellKind::State(code) = &mut page.cells.raw[1].kind else {
            panic!()
        };
        code.deps.insert(4);
        let CellKind::State(code) = &mut page.cells.raw[0].kind else {
            panic!()
        };
        code.deps.insert(1);
    });
}

#[test]
fn views() {
    broken("needs property `title`", |s| {
        let View::Comp(usage) = &mut s.program.comps[s.page].blocks[BlockId(1)].views[0] else {
            panic!()
        };
        usage.props.remove(0);
    });
    broken("needs a handler for `play`", |s| {
        let View::Comp(usage) = &mut s.program.comps[s.page].blocks[BlockId(1)].views[0] else {
            panic!()
        };
        usage.handlers.clear();
    });
    broken("`opacity` is given twice", |s| {
        let View::Comp(usage) = &mut s.program.comps[s.page].blocks[BlockId(1)].views[0] else {
            panic!()
        };
        usage
            .outer
            .push(Attr::constant(PropId::Opacity, float(1.0)));
    });
    broken("`opacity` is given a `string`", |s| {
        let View::Comp(usage) = &mut s.program.comps[s.page].blocks[BlockId(1)].views[0] else {
            panic!()
        };
        usage.outer[0].value = Code::constant(string("half"));
    });
    broken("are set", |s| {
        let View::Node(root) = &mut s.program.comps[s.page].blocks[ROOT].views[0] else {
            panic!()
        };
        let View::For { pattern, .. } = &mut root.children[1] else {
            panic!()
        };
        *pattern = Pattern::Any;
    });
    broken("shown outside of the block", |s| {
        let View::Node(root) = &mut s.program.comps[s.page].blocks[ROOT].views[0] else {
            panic!()
        };
        let View::If { then, .. } = &mut root.children[2] else {
            panic!()
        };
        *then = BlockId(2);
    });
}

#[test]
fn things_in_space() {
    assert_valid(&space().0, Stage::Checked);
    let wrong = |message: &str, damage: &dyn Fn(&mut Program, CompId, CompId)| {
        let (mut p, bar, chart) = space();
        damage(&mut p, bar, chart);
        let errors = validate(&p, Stage::Checked);
        assert!(
            errors.iter().any(|e| e.contains(message)),
            "expected {message:?} in {errors:#?}"
        );
    };
    wrong("isn't of the kind Flat", &|p, bar, _| {
        p.comps[bar].shows = ViewKind::Flat;
    });
    wrong(
        "a `SceneView` with children of another kind",
        &|p, _, chart| {
            let View::Node(scene) = &mut p.comps[chart].blocks[ROOT].views[0] else {
                panic!()
            };
            scene.children = vec![View::Node(Box::new(column(vec![])))];
        },
    );
    wrong(
        "a `Column` with children of another kind",
        &|p, _, chart| {
            let View::Node(scene) = &mut p.comps[chart].blocks[ROOT].views[0] else {
                panic!()
            };
            scene.kind = NodeKind::Column;
        },
    );
    wrong("stand side by side", &|p, _, chart| {
        let flat = View::Node(Box::new(column(vec![])));
        p.comps[chart].blocks[BlockId(1)].views.push(flat);
    });
    wrong("the type isn't that of the view block", &|p, _, chart| {
        p.comps[chart].blocks[BlockId(1)].views = vec![View::Node(Box::new(column(vec![])))];
    });
    // Its shape can be anything in which there are only numbers.
    let shaped = |value: Expr| {
        let (mut p, _, chart) = space();
        let View::Node(mesh) = &mut p.comps[chart].blocks[BlockId(1)].views[0] else {
            panic!()
        };
        mesh.attrs.push(Attr::constant(PropId::Shape, value));
        validate(&p, Stage::Checked)
    };
    assert_eq!(shaped(float(1.0)), [""; 0]);
    let words = shaped(string("round"));
    assert!(words[0].contains("`shape`"), "{words:?}");
}

#[test]
fn effects_and_dependencies() {
    broken("is recorded as depending on {}", |s| {
        let View::Node(root) = &mut s.program.comps[s.page].blocks[ROOT].views[0] else {
            panic!()
        };
        let View::Node(text) = &mut root.children[0] else {
            panic!()
        };
        text.attrs[0].value.deps.clear();
    });
    broken("writes {start.1} but is recorded as {}", |s| {
        for f in s.program.funcs.iter_mut() {
            f.writes.clear();
        }
    });
    broken("is_pure is recorded as false", |s| {
        s.program.funcs[s.label].is_pure = false
    });
    broken("has effects where only pure code can be", |s| {
        let print = s.program.funcs.push(Func {
            is_async: true,
            ..s.program.funcs[s.label].clone()
        });
        let task = s.program.types.intern(Ty::Task(T::STR));
        let call = make(ExprKind::Call(print, vec![], vec![int(1)]), task);
        s.program.comps[s.page].watches[0].value = Code::constant(call);
    });
}

#[test]
fn circles() {
    let mut b = Builder::new();
    let c = b.component("C");
    let a = CellId(0);
    let first = b.code(|_| add(cell(CellId(1), T::INT), int(1)));
    b.cell(c, "a", T::INT, CellKind::Computed(first));
    let second = b.code(|_| cell(a, T::INT));
    b.cell(c, "b", T::INT, CellKind::Computed(second));
    let errors = validate(&b.finish(), Stage::Mono);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("cell `a` depends on itself")),
        "{errors:?}"
    );

    let mut b = Builder::new();
    let f = b.func("f", &[], T::INT, |_| {
        make(ExprKind::Global(GlobalId(0)), T::INT)
    });
    let call = make(ExprKind::Call(f, vec![], vec![]), T::INT);
    b.global("g", call);
    b.global("fine", make(ExprKind::Const(Const::Int(1)), T::INT));
    let errors = validate(&b.finish(), Stage::Mono);
    assert!(
        errors.iter().any(|e| e.contains("made from themselves: g")),
        "{errors:?}"
    );

    broken("token `color.accent` is made from itself", |s| {
        s.program.themes[ThemeId(0)].values[TokenId(0)] =
            make(ExprKind::Token(TokenId(1)), T::COLOR);
    });
}

#[test]
fn around_tests() {
    broken("the value", |s| {
        s.program.tests[0].contexts[0].1 = Code::constant(int(1));
    });
    broken("isn't an implementation of the service", |s| {
        let code = Code::constant(string("clock"));
        s.program.tests[0].services = vec![(ServiceId(0), code)];
    });
    broken("mentions number 99", |s| {
        s.program.tests[0].contexts[0].0 = ContextId(99);
    });
}

#[test]
fn views_go_through_ranges_of_every_integer_type() {
    let shown = |start: Expr, end: Expr| {
        let mut b = Builder::new();
        let page = b.component("Page");
        let each = b.block(page, ROOT);
        let item = b.block_cell(page, each, "item", start.ty, CellKind::Item);
        let text = convert(Conversion::ToString, cell(item, start.ty), T::STR);
        b.view(
            page,
            each,
            View::Node(Box::new(text_node(Code::constant(text)))),
        );
        let ends = b.code(|f| f.tuple(vec![start, end]));
        let items = View::For {
            iter: ends,
            range: Some(true),
            pattern: Pattern::Bind(PatternVar::Cell(item)),
            key: None,
            body: each,
            span: Span::default(),
        };
        b.view(page, ROOT, View::Node(Box::new(column(vec![items]))));
        validate(&b.finish(), Stage::Mono)
    };
    let number = |value, ty| make(ExprKind::Const(Const::Int(value)), ty);
    for ty in [T::INT, T::INT64, T::UINT8] {
        assert!(shown(number(1, ty), number(5, ty)).is_empty());
    }
    assert!(!shown(float(1.0), float(5.0)).is_empty());
}

#[test]
fn paths_of_files_are_known() {
    let check = |func: &str, path: fn(&mut Body<'_>) -> Expr| {
        let mut b = Builder::new();
        let opens = b.intrinsic(func, &[("path", T::STR)], T::STR);
        b.func("f", &[("s", T::STR)], T::STR, |f| {
            let path = path(f);
            make(ExprKind::Call(opens, Vec::new(), vec![path]), T::STR)
        });
        validate(&b.finish(), Stage::Mono)
    };
    assert_eq!(check("asset", |_| string("logo.png")), Vec::<String>::new());
    for errors in [
        check("asset", |f| f.param(0)),
        check("text", |_| string("notes.md")),
        check("names", |f| f.param(0)),
    ] {
        let message = "a file is opened with a path that isn't known";
        assert!(errors.iter().any(|e| e.contains(message)), "{errors:?}");
    }
}
