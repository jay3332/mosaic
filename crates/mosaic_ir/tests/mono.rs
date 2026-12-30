//! Specialization of hand-made programs.

mod common;

use common::{ROOT, column, find, sample};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    mono::{MonoOptions, mono, mono_with},
    print,
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

#[test]
fn the_sample() {
    let p = mono(sample().program).unwrap();
    assert_valid(&p, Stage::Mono);
    let paths: Vec<&str> = p.comps.iter().map(|c| c.path.as_str()).collect();
    for path in ["Page", "Row", "Picker<int>", "Picker<Track>", "Clock"] {
        assert!(paths.contains(&path), "{path} in {paths:?}");
    }
    assert_eq!(paths.len(), 5);
    // Handlers of generic components are specialized with them.
    let clicks: Vec<&str> = p
        .funcs
        .iter()
        .filter(|f| f.name.as_str().starts_with("Picker.on_click"))
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(clicks.len(), 2, "{clicks:?}");
    let enums: Vec<&str> = p.enums.iter().map(|e| e.name.as_str()).collect();
    for name in [
        "Result<int, string>",
        "Result<string, string>",
        "Load<int, string>",
    ] {
        assert!(enums.contains(&name), "{name} in {enums:?}");
    }
    assert!(p.structs.iter().any(|s| s.name == "Pair<int, string>"));
    assert_eq!(
        p.lang
            .enums
            .iter()
            .filter(|(name, _)| *name == "Result")
            .count(),
        2
    );
    assert!(p.traits.is_empty() && p.impls.is_empty());
}

#[test]
fn traits_are_resolved() {
    let p = mono(sample().program).unwrap();
    let body = |name: &str| {
        let ids = find(&p, name);
        assert_eq!(ids.len(), 1, "{name}");
        print::func(&p, ids[0])
    };
    // The default function runs the implementation of the list, whose closure runs that of its items.
    assert!(
        body("Describable.shout").contains("concat(List.describe<Track>#"),
        "{}",
        body("Describable.shout")
    );
    assert!(body("List.describe.item<Track>").contains("Track.describe#"));
    // Another type has its own.
    assert_eq!(find(&p, "Track.shout").len(), 1);
}

#[test]
fn leaves_out_what_is_not_used() {
    let mut b = Builder::new();
    let one = b.func("one", &[], T::INT, |_| int(1));
    let two = b.func("two", &[], T::INT, |f| add(f.call(one, vec![]), int(1)));
    b.func("unused", &[], T::INT, |f| f.call(two, vec![]));
    b.global("unused", int(3));
    let used = b.global("used", int(4));
    let shown = b.component("Shown");
    b.state(shown, "x", make(ExprKind::Global(used), T::INT));
    let helper = b.method(shown, BlockId(0), "helper", &[], T::INT, |f| {
        f.call(one, vec![])
    });
    let unused = b.method(shown, BlockId(0), "unused_member", &[], T::INT, |f| {
        f.call(two, vec![])
    });
    let value = b.code(|f| f.call(helper, vec![]));
    b.cell(shown, "y", T::INT, CellKind::Computed(value));
    b.program.comps[shown].funcs =
        vec![("helper".into(), helper), ("unused_member".into(), unused)];
    let hidden = b.component("Hidden");
    b.program.comps[hidden].exported = false;
    b.strukt("Unused", &[], &[("x", T::INT)]);
    let program = b.finish();

    let p = mono(program.clone()).unwrap();
    assert_valid(&p, Stage::Mono);
    let names = |p: &Program| {
        let mut names: Vec<String> = p.funcs.iter().map(|f| f.name.to_string()).collect();
        names.sort();
        names
    };
    assert_eq!(names(&p), ["helper", "one"]);
    assert_eq!(p.comps.len(), 1);
    assert_eq!(p.comps.raw[0].funcs.len(), 1);
    assert_eq!(p.globals.len(), 1);
    assert!(p.structs.is_empty());

    let all = mono_with(
        program.clone(),
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .unwrap();
    assert_valid(&all, Stage::Mono);
    assert_eq!(
        names(&all),
        ["helper", "one", "two", "unused", "unused_member"]
    );
    assert_eq!(
        (all.comps.len(), all.globals.len(), all.structs.len()),
        (2, 2, 1)
    );

    // Without an app or exports, only what is asked for by name.
    let options = MonoOptions {
        roots: vec!["Hidden".into()],
        ..MonoOptions::app()
    };
    let p = mono_with(program, &options).unwrap();
    assert_eq!(p.comps.len(), 1);
    assert_eq!(p.comps.raw[0].path, "Hidden");
    assert!(p.comps.raw[0].exported);
}

#[test]
fn app_builds_leave_out_tests() {
    let p = mono_with(sample().program, &MonoOptions::app()).unwrap();
    assert_valid(&p, Stage::Mono);
    assert!(p.tests.is_empty());
    assert!(find(&p, "test.1").is_empty());
    assert!(!find(&p, "label").is_empty());
}

#[test]
fn the_result_is_deterministic_and_stable() {
    let first = mono(sample().program).unwrap();
    let text = print::program(&first);
    assert_eq!(print::program(&mono(sample().program).unwrap()), text);
    // Specializing again only removes nothing and renames nothing.
    let again = mono(first).unwrap();
    assert_valid(&again, Stage::Mono);
    let count = |t: &str| t.lines().count();
    assert_eq!(count(&print::program(&again)), count(&text));
}

#[track_caller]
fn infinite(b: Builder) {
    let start = std::time::Instant::now();
    let error = mono(b.finish()).unwrap_err();
    assert_eq!(error.code, "generic.infinite");
    assert!(start.elapsed().as_secs() < 2);
}

#[test]
fn ever_larger_types_are_an_error() {
    // func f<T>(x: T) { f([x]); f((x, x)) }: twice as many copies at every step.
    let mut b = Builder::new();
    let t = b.param(0, "T");
    let list = b.list(t);
    let pair = b.tuple(&[t, t]);
    let f = b.declare("f", &[("x", t)], T::VOID);
    b.generics(f, &["T"]);
    b.define(f, |f_| {
        let x = f_.param(0);
        let listed = make(ExprKind::List(vec![x.clone()]), list);
        let twice = make(ExprKind::Tuple(vec![x.clone(), x]), pair);
        steps(vec![
            discard(make(ExprKind::Call(f, vec![list], vec![listed]), T::VOID)),
            discard(make(ExprKind::Call(f, vec![pair], vec![twice]), T::VOID)),
        ])
    });
    let c = b.component("C");
    let start = b.method(c, BlockId(0), "start", &[], T::VOID, |_| {
        steps(vec![discard(make(
            ExprKind::Call(f, vec![T::INT], vec![int(1)]),
            T::VOID,
        ))])
    });
    b.program.funcs[start].is_async = true;
    b.program.comps[c].mounts.push(start);
    infinite(b);

    // struct S<T> { next: S<List<T>>? }
    let mut b = Builder::new();
    let t = b.param(0, "T");
    let list = b.list(t);
    let larger = b.ty(Ty::Struct(StructId(0), vec![list]));
    let next = b.optional(larger);
    let s = b.strukt("S", &["T"], &[("next", next)]);
    let ty = b.ty(Ty::Struct(s, vec![T::INT]));
    let c = b.component("C");
    b.prop(c, "s", ty, None);
    infinite(b);
}

#[test]
fn recursion_with_the_same_types_is_fine() {
    // struct Tree<T> { value: T, children: List<Tree<T>> }; func depth<T>(t: Tree<T>) -> int
    let mut b = Builder::new();
    let t = b.param(0, "T");
    let tree_t = b.ty(Ty::Struct(StructId(0), vec![t]));
    let children = b.list(tree_t);
    let tree = b.strukt("Tree", &["T"], &[("value", t), ("children", children)]);
    let depth = b.declare("depth", &[("tree", tree_t)], T::INT);
    b.generics(depth, &["T"]);
    b.define(depth, |f| {
        let child = f.name("child", tree_t);
        let (most, declare) = f.var("most", int(0));
        let items = make(ExprKind::Field(Box::new(f.param(0)), 1), children);
        let deeper = make(ExprKind::Call(depth, vec![t], vec![f.get(child)]), T::INT);
        block(
            vec![declare, for_each(child, items, vec![assign(most, deeper)])],
            add(f.get(most), int(1)),
        )
    });
    let c = b.component("C");
    let tree_int = b.ty(Ty::Struct(tree, vec![T::INT]));
    let prop = b.prop(c, "tree", tree_int, None);
    let value = b.code(|_| {
        make(
            ExprKind::Call(depth, vec![T::INT], vec![cell(prop, tree_int)]),
            T::INT,
        )
    });
    b.cell(c, "depth", T::INT, CellKind::Computed(value));
    let p = mono(b.finish()).unwrap();
    assert_valid(&p, Stage::Mono);
    assert_eq!(p.structs.len(), 1);
    assert_eq!(p.funcs.len(), 1);
}

/// `Comparable` with an implementation for `int` and `float`, as in the standard library.
fn comparable(b: &mut Builder) -> (TraitId, TyId) {
    let order = b.enumeration(
        "Order",
        &[],
        &[("less", &[]), ("equal", &[]), ("greater", &[])],
    );
    let order = b.enum_ty(order);
    let this = b.ty(Ty::SelfTy);
    let compare = b.declare(
        "Comparable.compare",
        &[("self", this), ("other", this)],
        order,
    );
    let of = b.program.traits.push(Trait {
        name: "Comparable".into(),
        generics: vec![],
        methods: vec![compare],
        span: Span::default(),
    });
    for ty in [T::INT, T::FLOAT] {
        let own = b.func("compare", &[("self", ty), ("other", ty)], order, |f| {
            let case = |i| make(ExprKind::Variant(i, vec![]), order);
            if_else(lt(f.param(0), f.param(1)), case(0), case(2))
        });
        b.program.impls.push(Impl {
            of,
            args: vec![],
            generics: vec![],
            ty,
            methods: vec![own],
        });
    }
    (of, order)
}

#[test]
fn tuples_and_refined_types_can_be_compared() {
    let mut b = Builder::new();
    let (of, order) = comparable(&mut b);
    let positive = b.func("positive", &[("self", T::INT)], T::BOOL, |f| {
        lt(int(0), f.param(0))
    });
    let percent = b.program.refined.push(Refined {
        name: "Percent".into(),
        base: T::INT,
        condition: positive,
        span: Span::default(),
        count: None,
    });
    let percent = b.ty(Ty::Refined(percent));
    let byte = b.ty(Ty::Int(IntTy::U16));
    let tuple = b.tuple(&[percent, T::FLOAT32, byte]);
    let nested = b.tuple(&[tuple, T::INT]);
    let c = b.component("C");
    let x = b.prop(c, "x", nested, None);
    let value = b.code(|_| {
        let kind = ExprKind::CallTrait {
            of,
            args: vec![],
            method: 0,
            self_ty: nested,
            type_args: vec![],
            values: vec![cell(x, nested), cell(x, nested)],
        };
        make(kind, order)
    });
    b.cell(c, "order", order, CellKind::Computed(value));
    let p = b.finish();
    assert_valid(&p, Stage::Checked);
    let p = mono(p).unwrap();
    assert_valid(&p, Stage::Mono);
    let ids = find(&p, "(Percent, float32, uint16).compare");
    assert_eq!(ids.len(), 1);
    let text = print::func(&p, ids[0]);
    assert!(
        text.contains("compare#") && text.contains("(self.0 as int, other.0 as int)"),
        "{text}"
    );

    // A number with a unit is compared as a `float`, for which NaN has a place. `ByteSize` is a whole number.
    let mut b = Builder::new();
    let (of, order) = comparable(&mut b);
    for (name, dim) in [("time", Dim::Duration), ("size", Dim::Bytes)] {
        let ty = b.ty(Ty::Dim(dim));
        b.func(name, &[("a", ty)], order, |f| {
            let kind = ExprKind::CallTrait {
                of,
                args: vec![],
                method: 0,
                self_ty: ty,
                type_args: vec![],
                values: vec![f.param(0), f.param(0)],
            };
            make(kind, order)
        });
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let p = mono_with(b.finish(), &options).unwrap();
    assert_valid(&p, Stage::Mono);
    let text = |name: &str| print::func(&p, find(&p, name)[0]);
    assert!(text("Duration.compare").contains("compare#"));
    assert!(text("ByteSize.compare").contains("if self < other"));

    // Views can't be compared.
    let mut b = Builder::new();
    let (of, order) = comparable(&mut b);
    let c = b.component("C");
    let x = b.prop(c, "x", T::VIEW, None);
    let value = b.code(|_| {
        let kind = ExprKind::CallTrait {
            of,
            args: vec![],
            method: 0,
            self_ty: T::VIEW,
            type_args: vec![],
            values: vec![cell(x, T::VIEW), cell(x, T::VIEW)],
        };
        make(kind, order)
    });
    b.cell(c, "order", order, CellKind::Computed(value));
    assert_eq!(mono(b.finish()).unwrap_err().code, "generic.missing");
}

#[test]
fn rendering_a_generic_component() {
    let mut b = Builder::new();
    let t = b.param(0, "T");
    let c = b.component("Box");
    b.program.comps[c].generics = vec![GenericParam::written("T".into(), vec![])];
    let value = b.prop(c, "value", t, None);
    let rendered = b.ty(Ty::Rendered(c));
    let test = b.func("test", &[], T::VOID, |f| {
        let render = Render {
            comp: c,
            props: vec![(value, int(1))],
            services: vec![],
            contexts: vec![],
            size: None,
        };
        let (view, set) = f.bind("view", make(ExprKind::Render(Box::new(render)), rendered));
        let (_, copy) = f.bind("copy", f.get(view));
        steps(vec![set, copy])
    });
    b.program.funcs[test].is_async = true;
    b.program.tests.push(Test {
        name: "t".into(),
        func: test,
        services: Vec::new(),
        contexts: Vec::new(),
        span: Span::default(),
    });
    let p = mono(b.finish()).unwrap();
    assert_valid(&p, Stage::Mono);
    assert_eq!(p.comps.raw[0].path, "Box<int>");
}

/// What the app provides counts everywhere but in tests, which have the declared value or their own.
#[test]
fn contexts_of_the_app() {
    let mut b = Builder::new();
    let context = b.program.contexts.push(Context {
        name: "size".into(),
        ty: T::INT,
        default: Code::constant(int(1)),
        span: Span::default(),
    });
    let shown = b.component("Shown");
    b.cell(shown, "size", T::INT, CellKind::Context(context));
    let rendered = b.ty(Ty::Rendered(shown));
    let given = [vec![], vec![(context, Code::constant(int(2)))]];
    for contexts in given {
        let test = b.func("test", &[], T::VOID, |f| {
            let render = Render {
                comp: shown,
                props: vec![],
                services: vec![],
                contexts: vec![],
                size: None,
            };
            let (_, set) = f.bind("view", make(ExprKind::Render(Box::new(render)), rendered));
            steps(vec![set])
        });
        b.program.funcs[test].is_async = true;
        b.program.tests.push(Test {
            name: "t".into(),
            func: test,
            services: Vec::new(),
            contexts,
            span: Span::default(),
        });
    }
    let theme = ThemeId(0);
    b.program.app = Some(App {
        name: "Small".into(),
        id: "small".into(),
        title: "Small".into(),
        titles: vec![],
        version: String::new(),
        icon: None,
        targets: vec![],
        theme,
        dark_theme: theme,
        terminal_theme: theme,
        terminal_dark_theme: theme,
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: None,
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: vec![Window {
            name: "Main".into(),
            comp: shown,
            args: vec![],
            titles: vec![],
        }],
        routes: vec![],
        files: vec![],
        own_answer: None,
        site: None,
        schemes: Vec::new(),
        file_types: Vec::new(),
        once: None,
        reasons: Vec::new(),
        provides: vec![],
        contexts: vec![(context, Code::constant(int(3)))],
        on_stop: None,
        is_command: false,
        span: Span::default(),
    });
    let p = mono(b.finish()).unwrap();
    let value = |code: &Code| match code.expr.kind {
        ExprKind::Const(Const::Int(value)) => value,
        _ => panic!("{:?}", code.expr),
    };
    assert!(p.app.as_ref().unwrap().contexts.is_empty());
    assert_eq!(value(&p.contexts.raw[0].default), 3);
    let in_tests = p.tests.iter().map(|test| value(&test.contexts[0].1));
    assert_eq!(in_tests.collect::<Vec<_>>(), [1, 2]);
}

/// Behind this pass, nothing has to know that views have two types.
#[test]
fn things_in_space_become_views() {
    let (program, ..) = common::space();
    let p = mono(program).unwrap();
    assert_valid(&p, Stage::Mono);
    let bar = p.comps.iter().find(|c| c.name == "Bar").unwrap();
    assert_eq!(bar.shows, ViewKind::Thing);
    assert_eq!(bar.cells.raw[0].ty, T::VIEW);
}

/// A backend that can't paint a scene says where the program calls it, and not where the library has it.
#[test]
fn the_first_scene_is_where_it_is_called() {
    let (mut program, bar, chart) = common::space();
    let at = |start| Span::new(mosaic_base::FileId(1), start, start + 1);
    // Nobody calls the component with the scene.
    assert_eq!(first_scene(&program), None);
    let caller = |name: &str, comp, span| {
        let mut usage = instance(comp, Vec::new());
        usage.span = span;
        let shown = View::Comp(Box::new(usage));
        let mut around = program.comps[chart].clone();
        around.name = name.into();
        around.blocks.raw.truncate(1);
        around.blocks[ROOT].views = vec![View::Node(Box::new(column(vec![shown])))];
        around
    };
    let callers = [
        caller("Late", chart, at(20)),
        caller("Early", chart, at(10)),
        caller("Other", bar, at(5)),
    ];
    let [late, early, other] = callers;
    program.comps.push(other);
    assert_eq!(first_scene(&program), None);
    program.comps.push(late);
    program.comps.push(early);
    assert_eq!(first_scene(&program), Some(at(10)));
}

/// So does one that can't look into the file of a model.
#[test]
fn the_first_model_is_where_it_is_read() {
    let mut b = Builder::new();
    let about = b.intrinsic("about_model", &[], T::STR);
    let at = |e: Expr, start| Expr {
        span: Span::new(mosaic_base::FileId(1), start, start + 1),
        ..e
    };
    let read = b.func("read", &[], T::STR, |b| at(b.call(about, vec![]), 3));
    assert_eq!(first_scene(&b.program), None);
    b.func("asks", &[], T::STR, |b| at(b.call(read, vec![]), 30));
    let found = first_scene(&b.program).expect("a place");
    assert_eq!(found.start, 30);
}

/// Tests use `TestClock` in the place of the clock, also when they don't name it.
#[test]
fn tests_keep_what_stands_in_for_the_platform() {
    let mut b = Builder::new();
    let service = b.program.services.push(Service {
        name: "clock".into(),
        span: Span::default(),
        is_library: true,
        methods: vec![],
        cells: vec![],
        default: None,
    });
    for name in ["TestClock", "SlowClock"] {
        let comp = b.component(name);
        b.program.comps[comp].kind = CompKind::Service;
        b.program.comps[comp].implements = Some(Implements {
            service,
            methods: vec![],
            cells: vec![],
        });
    }
    let without = b.finish();
    let mut with = without.clone();
    let mut b = Builder::new();
    b.program = without.clone();
    let test = b.func("test", &[], T::VOID, |_| steps(vec![]));
    with.funcs = b.finish().funcs;
    with.tests.push(Test {
        name: "t".into(),
        func: test,
        services: Vec::new(),
        contexts: Vec::new(),
        span: Span::default(),
    });
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    for (program, kept) in [(without, &[][..]), (with, &["TestClock"])] {
        let p = mono_with(program, &options).unwrap();
        let names: Vec<&str> = p.comps.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, kept);
    }
}

/// Opaque types have their arguments only in their names. What generic code calls `Lanes<T>` is the `Lanes<int>` of the code around it.
#[test]
fn opaque_types_of_generic_code() {
    let mut b = Builder::new();
    let mut lanes = |name: &str| {
        let id = b.program.opaques.push(Opaque {
            name: name.into(),
            foreign: None,
            close: None,
            cancel: None,
        });
        b.ty(Ty::Opaque(id))
    };
    let [general, ints, floats] = ["Lanes<T>", "Lanes<int>", "Lanes<float32>"].map(&mut lanes);
    let least = b.intrinsic("lanes.min", &[("a", general), ("b", general)], general);
    b.generics(least, &["K", "T"]);
    let params = vec![b.param(0, "K"), b.param(1, "T")];
    let call = |func, types, a: Expr, ty| {
        Expr::new(
            ExprKind::Call(func, types, vec![a.clone(), a]),
            ty,
            Span::default(),
        )
    };
    let twice = b.func("twice", &[("a", general), ("b", general)], general, |f| {
        call(least, params, f.param(0), general)
    });
    b.generics(twice, &["K", "T"]);
    b.func("main", &[("a", ints), ("b", floats)], ints, |f| {
        let of_floats = call(twice, vec![T::BOOL, T::FLOAT32], f.param(1), floats);
        let of_ints = call(twice, vec![T::BOOL, T::INT], f.param(0), ints);
        block(vec![discard(of_floats)], of_ints)
    });
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let p = mono_with(b.finish(), &options).unwrap();
    let mut types: Vec<String> = p
        .funcs
        .iter()
        .map(|f| format!("{}: {}", f.name, print::ty(&p, f.ret)))
        .collect();
    types.sort();
    let expected = [
        "lanes.min<bool, float32>: Lanes<float32>",
        "lanes.min<bool, int>: Lanes<int>",
        "main: Lanes<int>",
        "twice<bool, float32>: Lanes<float32>",
        "twice<bool, int>: Lanes<int>",
    ];
    assert_eq!(types, expected);
}

/// A drawing with `pixel`, and one with a function that sees what is behind.
fn drawings() -> Program {
    let mut b = Builder::new();
    let fields = |x, y| [(x, T::PX), (y, T::PX)];
    let point = b.strukt("Point", &[], &fields("x", "y"));
    let point = b.struct_ty(point);
    let size = b.strukt("Size", &[], &fields("width", "height"));
    let size = b.struct_ty(size);
    let canvas = opaque(&mut b, "Canvas");
    let layer = opaque(&mut b, "Layer");
    for (name, behind) in [("Clouds", None), ("Glass", Some(layer))] {
        let comp = b.component(name);
        let params = [("canvas", canvas), ("size", size)];
        let paint = b.method(comp, BlockId(0), "paint", &params, T::VOID, |_| {
            steps(vec![])
        });
        let mut params = vec![("at", point), ("size", size)];
        params.extend(behind.map(|ty| ("behind", ty)));
        let pixel = b.method(comp, BlockId(0), "pixel", &params, T::COLOR, |_| {
            color(0x1020_30ff)
        });
        b.program.comps[comp].kind = CompKind::Draw(paint);
        b.program.comps[comp].pixel = Some(Pixel {
            func: pixel,
            behind: behind.is_some(),
        });
    }
    b.finish()
}

fn opaque(b: &mut Builder, name: &str) -> TyId {
    let id = b.program.opaques.push(Opaque {
        name: name.into(),
        foreign: None,
        close: None,
        cancel: None,
    });
    b.ty(Ty::Opaque(id))
}

#[test]
fn drawings_keep_their_pixels() {
    let program = drawings();
    assert_valid(&program, Stage::Checked);
    let p = mono(program).unwrap();
    assert_valid(&p, Stage::Mono);
    let text = print::program(&p);
    for (name, behind, word) in [("Clouds", false, "pixel"), ("Glass", true, "effect")] {
        let comp = p.comps.iter().find(|c| c.name.as_str() == name).unwrap();
        let pixel = comp.pixel.expect("it has one");
        assert_eq!(pixel.behind, behind);
        assert_eq!(p.funcs[pixel.func].params, 2 + u32::from(behind));
        let head = text
            .lines()
            .find(|l| l.starts_with(&format!("component {name}")));
        assert!(head.unwrap().contains(&format!(" {word} ")), "{head:?}");
    }
    let optimized = opt::opt(p, &opt::OptOptions::release(Optimize::Speed));
    assert_valid(&optimized, Stage::Mono);
    assert!(optimized.comps.iter().all(|comp| comp.pixel.is_some()));
}

#[test]
fn pixels_have_the_right_type() {
    type Damage = fn(&mut Program, CompId);
    let damages: [(Damage, &str); 4] = [
        (
            |p, comp| p.comps[comp].pixel.as_mut().unwrap().behind ^= true,
            "from a position",
        ),
        (
            |p, comp| {
                let func = p.comps[comp].pixel.unwrap().func;
                p.funcs[func].is_async = true;
            },
            "from a position",
        ),
        (
            |p, comp| p.comps[comp].kind = CompKind::View,
            "only a drawing",
        ),
        (
            |p, comp| {
                let other = p.comps.indices().find(|id| *id != comp).unwrap();
                p.comps[comp].pixel = p.comps[other].pixel;
            },
            "belongs elsewhere",
        ),
    ];
    for (damage, message) in damages {
        for comp in [CompId(0), CompId(1)] {
            let mut program = drawings();
            damage(&mut program, comp);
            let errors = validate::validate(&program, Stage::Checked);
            assert!(errors.iter().any(|e| e.contains(message)), "{errors:?}");
        }
    }
}

/// `pressed(1)`, where `pressed` changes a value of a type parameter through a function of a trait. `refined` gives it a
/// value of a refinement type.
fn pressed(refined: bool) -> Result<Program, Box<mosaic_base::Diagnostic>> {
    let mut b = Builder::new();
    let this = b.ty(Ty::SelfTy);
    let press = b.declare("Hand.press", &[("self", this), ("n", T::INT)], T::VOID);
    b.program.funcs[press].inout_self = true;
    let of = b.program.traits.push(Trait {
        name: "Hand".into(),
        generics: vec![],
        methods: vec![press],
        span: Span::default(),
    });
    let own = b.declare("press", &[("self", T::INT), ("n", T::INT)], T::VOID);
    b.program.funcs[own].inout_self = true;
    b.program.funcs[own].locals[LocalId(0)].mutable = true;
    b.define(own, |f| {
        steps(vec![assign(LocalId(0), add(f.param(0), f.param(1)))])
    });
    b.program.impls.push(Impl {
        of,
        args: vec![],
        generics: vec![],
        ty: T::INT,
        methods: vec![own],
    });
    let u = b.param(0, "U");
    let pressed = b.func("pressed", &[("start", u)], u, |f| {
        let (hand, start) = f.var("hand", f.param(0));
        let change = f.call_mut(press, hand, vec![int(2)]);
        let change = Expr {
            ty: T::VOID,
            ..change
        };
        block(vec![start, discard(change)], f.get(hand))
    });
    b.generics(pressed, &["U"]);
    b.program.funcs[pressed].generics[0].bounds = vec![(of, vec![])];
    let mut ty = T::INT;
    if refined {
        let small = b.func("small", &[("self", T::INT)], T::BOOL, |f| {
            lt(f.param(0), int(2))
        });
        let small = b.program.refined.push(Refined {
            name: "Small".into(),
            base: T::INT,
            condition: small,
            span: Span::default(),
            count: None,
        });
        ty = b.ty(Ty::Refined(small));
    }
    let c = b.component("C");
    let x = b.prop(c, "x", ty, None);
    let value = b.code(|_| {
        let kind = ExprKind::Call(pressed, vec![ty], vec![cell(x, ty)]);
        make(kind, ty)
    });
    b.cell(c, "y", ty, CellKind::Computed(value));
    let p = b.finish();
    assert_valid(&p, Stage::Checked);
    mono(p)
}

#[test]
fn changes_through_a_type_parameter_stay() {
    let p = pressed(false).unwrap();
    assert_valid(&p, Stage::Mono);
    let text = print::func(&p, find(&p, "pressed<int>")[0]);
    assert!(text.contains("press#"), "{text}");
    // `int` knows nothing about the condition of a type that narrows it.
    assert_eq!(pressed(true).unwrap_err().code, "generic.missing");
}
