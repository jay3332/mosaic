//! A program that uses most of the IR, for tests of passes.
#![allow(dead_code)]

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};
use mosaic_base::{BitSet, IndexVec, Span, Symbol};
use mosaic_ir::{builder::*, *};

pub mod generate;
pub mod numbers;
pub mod owners;
pub mod reference;

type T = TypeTable;
pub const ROOT: BlockId = BlockId(0);

/// Things in [`sample`] that tests refer to.
pub struct Sample {
    pub program: Program,
    pub page: CompId,
    pub row: CompId,
    pub picker: CompId,
    pub label: FuncId,
    pub sum: FuncId,
    pub map: FuncId,
    pub first: FuncId,
    pub track: StructId,
    pub result: EnumId,
}

pub fn text_node(value: Code) -> Node {
    Node {
        kind: NodeKind::Text,
        comp: None,
        attrs: vec![Attr {
            prop: PropId::Text,
            value,
        }],
        rules: vec![],
        handlers: vec![],
        gestures: vec![],
        is_root: false,
        children: vec![],
        span: Span::default(),
    }
}

pub fn column(children: Vec<View>) -> Node {
    Node {
        kind: NodeKind::Column,
        attrs: vec![],
        children,
        ..text_node(Code::constant(string("")))
    }
}

/// A thing in space, or the scene around them.
pub fn space_node(kind: NodeKind, children: Vec<View>) -> View {
    View::Node(Box::new(Node {
        kind,
        ..column(children)
    }))
}

/// `Bar`, a thing that shows what it is given, and `Chart`, a scene with one.
pub fn space() -> (Program, CompId, CompId) {
    let mut b = Builder::new();
    let bar = b.component("Bar");
    b.program.comps[bar].shows = ViewKind::Thing;
    let children = b.prop(bar, "children", T::SCENE_PART, None);
    let slot = View::Slot {
        value: Code::constant(cell(children, T::SCENE_PART)),
        span: Span::default(),
    };
    b.view(bar, ROOT, space_node(NodeKind::Group, vec![slot]));
    let chart = b.component("Chart");
    let inside = b.block(chart, ROOT);
    b.view(chart, inside, space_node(NodeKind::Mesh, vec![]));
    let given = make(ExprKind::ViewBlock(inside), T::SCENE_PART);
    let usage = instance(bar, vec![(children, given)]);
    let shown = View::Comp(Box::new(usage));
    b.view(chart, ROOT, space_node(NodeKind::SceneView, vec![shown]));
    (b.finish(), bar, chart)
}

fn to_text(e: Expr) -> Expr {
    convert(Conversion::ToString, e, T::STR)
}

pub fn sample() -> Sample {
    let mut b = Builder::new();
    let s = Span::default();

    // Types
    let (t0, t1) = (b.param(0, "T"), b.param(1, "E"));
    let result = b.enumeration("Result", &["T", "E"], &[("ok", &[t0]), ("error", &[t1])]);
    let load = b.enumeration(
        "Load",
        &["T", "E"],
        &[("loading", &[]), ("failed", &[t1]), ("ready", &[t0])],
    );
    b.program.lang.enums = vec![("Result".into(), result), ("Load".into(), load)];
    let pointer = b.strukt("Pointer", &[], &[("x", T::PX), ("y", T::PX)]);
    b.program.lang.structs = vec![("Pointer".into(), pointer)];
    let pointer_ty = b.struct_ty(pointer);
    let track = b.strukt("Track", &[], &[("id", T::INT), ("title", T::STR)]);
    let track_ty = b.struct_ty(track);
    let tracks_ty = b.list(track_ty);
    let maybe_track = b.optional(track_ty);
    let ints = b.list(T::INT);
    let strings = b.list(T::STR);
    let int_result = b.ty(Ty::Enum(result, vec![T::INT, T::STR]));
    let str_result = b.ty(Ty::Enum(result, vec![T::STR, T::STR]));
    let int_load = b.ty(Ty::Enum(load, vec![T::INT, T::STR]));
    let maybe_int = b.optional(T::INT);
    let pair = b.strukt("Pair", &["A", "B"], &[("a", t0), ("b", t1)]);

    // Trait Describable, for int, List<T: Describable> and Track
    let self_ty = b.ty(Ty::SelfTy);
    let describe = b.declare("Describable.describe", &[("self", self_ty)], T::STR);
    let shout = b.declare("Describable.shout", &[("self", self_ty)], T::STR);
    let describable = b.program.traits.push(Trait {
        name: "Describable".into(),
        generics: vec![],
        methods: vec![describe, shout],
        span: s,
    });
    let call_describe = |value: Expr| {
        let self_ty = value.ty;
        make(
            ExprKind::CallTrait {
                of: describable,
                args: vec![],
                method: 0,
                self_ty,
                type_args: vec![],
                values: vec![value],
            },
            T::STR,
        )
    };
    b.define(shout, |f| {
        make(
            ExprKind::Concat(vec![call_describe(f.param(0)), string("!")]),
            T::STR,
        )
    });
    let describe_int = b.func("int.describe", &[("self", T::INT)], T::STR, |f| {
        to_text(f.param(0))
    });
    let describe_track = b.func("Track.describe", &[("self", track_ty)], T::STR, |f| {
        f.field(f.param(0), 1)
    });
    let shout_track = b.func("Track.shout", &[("self", track_ty)], T::STR, |f| {
        make(
            ExprKind::Concat(vec![f.field(f.param(0), 1), string("!!")]),
            T::STR,
        )
    });
    let list_t = b.list(t0);
    let bound = GenericParam::written("T".into(), vec![(describable, vec![])]);
    let join = b.intrinsic(
        "list.join",
        &[("self", strings), ("separator", T::STR)],
        T::STR,
    );
    // func map<T, U>(self: List<T>, change: (T) -> U) -> List<U>
    let list_u = b.list(t1);
    let change_ty = b.func_ty(&[t0], t1);
    let push = b.intrinsic("list.push", &[("self", list_t), ("item", t0)], T::VOID);
    b.generics(push, &["T"]);
    b.program.funcs[push].inout_self = true;
    let map = b.func(
        "List.map",
        &[("self", list_t), ("change", change_ty)],
        list_u,
        |f| {
            let empty = f.list(t1, vec![]);
            let (out, declare) = f.var("out", empty);
            let x = f.name("x", t0);
            let changed = f.call_value(f.param(1), vec![f.get(x)]);
            let call = make(
                ExprKind::CallMut(push, vec![t1], Box::new(place(out, list_u)), vec![changed]),
                T::VOID,
            );
            block(
                vec![declare, for_each(x, f.param(0), vec![discard(call)])],
                f.get(out),
            )
        },
    );
    b.generics(map, &["T", "U"]);
    let describe_item = b.func("List.describe.item", &[("x", t0)], T::STR, |f| {
        call_describe(f.param(0))
    });
    b.program.funcs[describe_item].generics = vec![bound.clone()];
    let describe_list = b.func("List.describe", &[("self", list_t)], T::STR, |f| {
        let each = f.closure(describe_item, vec![]);
        let parts = make(
            ExprKind::Call(map, vec![t0, T::STR], vec![f.param(0), each]),
            strings,
        );
        f.call(join, vec![parts, string(", ")])
    });
    b.program.funcs[describe_list].generics = vec![bound.clone()];
    b.program.impls = vec![
        Impl {
            of: describable,
            args: vec![],
            generics: vec![],
            ty: T::INT,
            methods: vec![describe_int, shout],
        },
        Impl {
            of: describable,
            args: vec![],
            generics: vec![],
            ty: track_ty,
            methods: vec![describe_track, shout_track],
        },
        Impl {
            of: describable,
            args: vec![],
            generics: vec![bound.clone()],
            ty: list_t,
            methods: vec![describe_list, shout],
        },
    ];

    // Functions
    let maybe_t = b.optional(t0);
    let get = b.intrinsic("list.get", &[("self", list_t), ("index", T::INT)], maybe_t);
    b.generics(get, &["T"]);
    let count = b.intrinsic("list.count", &[("self", list_t)], T::INT);
    b.generics(count, &["T"]);
    let first = b.func("List.first", &[("self", list_t)], maybe_t, |f| {
        make(
            ExprKind::Call(get, vec![t0], vec![f.param(0), int(0)]),
            maybe_t,
        )
    });
    b.generics(first, &["T"]);
    let label = b.func("label", &[("n", T::INT)], T::STR, |f| {
        let n = f.name("m", T::INT);
        let one = Pattern::Const(Const::Int(1));
        let few = Pattern::Range(Const::Int(2), Const::Int(5), false);
        let many = make(
            ExprKind::Concat(vec![to_text(f.get(n)), string(" tracks")]),
            T::STR,
        );
        match_on(
            f.param(0),
            vec![
                (one, string("one track")),
                (few, string("a few tracks")),
                (Pattern::Bind(PatternVar::Local(n)), many),
            ],
        )
    });
    let sum = b.func("sum", &[("xs", ints)], T::INT, |f| {
        let (total, declare) = f.var("total", int(0));
        let x = f.name("x", T::INT);
        let body = vec![assign_op(BinaryOp::Add, total, f.get(x))];
        block(vec![declare, for_each(x, f.param(0), body)], f.get(total))
    });
    let parse = b.intrinsic("int.parse", &[("text", T::STR)], maybe_int);
    let read = b.func("read", &[("text", T::STR)], int_result, |f| {
        let n = f.name("n", T::INT);
        let parsed = f.call(parse, vec![f.param(0)]);
        let failed = make(
            ExprKind::Variant(1, vec![string("not a number")]),
            int_result,
        );
        let leave = make(ExprKind::Block(vec![ret(failed)], None), T::NEVER);
        let found = stmt(StmtKind::LetPattern(
            Pattern::Some(Box::new(mosaic_ir::builder::bound(n))),
            parsed,
            Some(leave),
        ));
        block(
            vec![found],
            make(ExprKind::Variant(0, vec![f.get(n)]), int_result),
        )
    });
    let read_twice = b.func("read_twice", &[("text", T::STR)], str_result, |f| {
        let value = f.call(read, vec![f.param(0)]);
        let value = make(
            ExprKind::Try {
                value: Box::new(value),
                wrap: None,
            },
            T::INT,
        );
        make(ExprKind::Variant(0, vec![to_text(value)]), str_result)
    });
    b.global(
        "greeting",
        make(
            ExprKind::Concat(vec![string("Hello, "), string("world")]),
            T::STR,
        ),
    );

    // Tokens and themes
    let accent = b.program.tokens.push(Token {
        name: "color.accent".into(),
        ty: T::COLOR,
        derived: None,
    });
    let faded = b.program.tokens.push(Token {
        name: "color.faded".into(),
        ty: T::COLOR,
        derived: None,
    });
    let accent_value = || make(ExprKind::Token(accent), T::COLOR);
    let fade = b.func("fade", &[("color", T::COLOR)], T::COLOR, |f| f.param(0));
    for (name, value) in [("Light", 0x2060_c0ff), ("Dark", 0x80b0_ffff)] {
        let faded = make(ExprKind::Call(fade, vec![], vec![accent_value()]), T::COLOR);
        b.program.themes.push(Theme {
            name: name.into(),
            values: [color(value), faded].into_iter().collect(),
            spans: [s, s].into_iter().collect(),
            span: s,
        });
    }

    // service clock, with an implementation
    let ticks = b.declare("clock.ticks", &[("scale", T::INT)], T::INT);
    let sleep = b.declare("clock.sleep", &[("time", T::DURATION)], T::VOID);
    b.program.funcs[sleep].is_async = true;
    let clock = ServiceId(0);
    let clock_comp = b.component("Clock");
    b.program.services.push(Service {
        name: "clock".into(),
        span: s,
        is_library: true,
        methods: vec![ticks, sleep],
        cells: vec![("paused".into(), T::BOOL)],
        default: Some(clock_comp),
    });
    let paused = b.state(clock_comp, "paused", boolean(false));
    let start = b.state(clock_comp, "start", int(1));
    let own_ticks = b.method(
        clock_comp,
        ROOT,
        "ticks",
        &[("scale", T::INT)],
        T::INT,
        |f| mul(cell(start, T::INT), f.param(0)),
    );
    let own_sleep = b.method(
        clock_comp,
        ROOT,
        "sleep",
        &[("time", T::DURATION)],
        T::VOID,
        |_| steps(vec![assign_cell(start, add(cell(start, T::INT), int(1)))]),
    );
    b.program.funcs[own_sleep].is_async = true;
    let decl = &mut b.program.comps[clock_comp];
    decl.kind = CompKind::Service;
    decl.implements = Some(Implements {
        service: clock,
        methods: vec![own_ticks, own_sleep],
        cells: vec![paused],
    });

    // context locale
    let locale = b.program.contexts.push(Context {
        name: "locale".into(),
        ty: T::STR,
        default: Code::constant(string("en")),
        span: s,
    });

    // component Row
    let row = b.component("Row");
    let title = b.prop(row, "title", T::STR, None);
    let index = b.prop(row, "index", T::INT, Some(int(0)));
    let children = b.prop(row, "children", T::VIEW, None);
    b.program.comps[row].events = vec![
        Event {
            name: "play".into(),
            params: vec![("index".into(), T::INT)],
            optional: false,
            span: s,
        },
        Event {
            name: "share".into(),
            params: vec![],
            optional: true,
            span: s,
        },
    ];
    let on_click = b.method(
        row,
        ROOT,
        "Row.on_click",
        &[("p", pointer_ty)],
        T::VOID,
        |_| {
            steps(vec![
                discard(make(ExprKind::Emit(0, vec![cell(index, T::INT)]), T::VOID)),
                discard(make(ExprKind::Emit(1, vec![]), T::VOID)),
            ])
        },
    );
    let mut root = column(vec![
        View::Node(Box::new(text_node(Code::constant(cell(title, T::STR))))),
        View::Slot {
            value: Code::constant(cell(children, T::VIEW)),
            span: s,
        },
    ]);
    root.is_root = true;
    root.attrs.push(Attr::constant(PropId::PadTop, px(8.0)));
    root.attrs.push(Attr::constant(
        PropId::BorderTopColor,
        make(ExprKind::Token(faded), T::COLOR),
    ));
    root.rules.push(Rule {
        cond: StyleCond::Any(vec![
            StyleCond::Interaction(Interaction::Hovered),
            StyleCond::Code(Code::constant(lt(int(10), cell(index, T::INT)))),
        ]),
        attrs: vec![Attr::constant(PropId::PadTop, px(12.0))],
    });
    root.handlers.push(Handler {
        event: HandlerEvent::Scene(EventId::Click),
        func: on_click,
        span: s,
    });
    b.view(row, ROOT, View::Node(Box::new(root)));

    // component Picker<T: Describable> { property options: List<T> }
    let picker = b.component("Picker");
    b.program.comps[picker].generics = vec![bound.clone()];
    let options = b.prop(picker, "options", list_t, None);
    let list = b.block(picker, ROOT);
    let option = b.block_cell(picker, list, "option", t0, CellKind::Item);
    let mut option_text = text_node(Code::constant(call_describe(cell(option, t0))));
    let picked = b.method(
        picker,
        list,
        "Picker.on_click",
        &[("p", pointer_ty)],
        T::VOID,
        |f| {
            let (_, stmt) = f.bind("text", call_describe(cell(option, t0)));
            steps(vec![stmt])
        },
    );
    b.program.funcs[picked].generics = vec![bound.clone()];
    option_text.handlers.push(Handler {
        event: HandlerEvent::Scene(EventId::Click),
        func: picked,
        span: s,
    });
    b.view(picker, list, View::Node(Box::new(option_text)));
    b.view(
        picker,
        ROOT,
        View::Node(Box::new(column(vec![View::For {
            iter: Code::constant(cell(options, list_t)),
            range: None,
            pattern: Pattern::Bind(PatternVar::Cell(option)),
            key: None,
            body: list,
            span: s,
        }]))),
    );

    // component Page
    let page = b.component("Page");
    let new_track =
        |id: i32, title: &str| make(ExprKind::Struct(vec![int(id), string(title)]), track_ty);
    let all = make(
        ExprKind::List(vec![new_track(1, "Intro"), new_track(2, "Outro")]),
        tracks_ty,
    );
    let tracks = b.state(page, "tracks", all);
    let selected = b.state(page, "selected", make(ExprKind::None, maybe_track));
    let shown = b.code(|_| {
        make(
            ExprKind::Call(count, vec![track_ty], vec![cell(tracks, tracks_ty)]),
            T::INT,
        )
    });
    let shown = b.cell(page, "shown", T::INT, CellKind::Computed(shown));
    let load_func = b.method(page, ROOT, "load", &[("n", T::INT)], int_result, |f| {
        let task = Ty::Task(T::VOID);
        let task = f.program.types.intern(task);
        let nap = make(
            ExprKind::CallService(
                clock,
                1,
                vec![make(ExprKind::Const(Const::Float(300.0)), T::DURATION)],
            ),
            task,
        );
        let nap = make(ExprKind::Await(Box::new(nap)), T::VOID);
        block(
            vec![discard(nap)],
            make(ExprKind::Variant(0, vec![f.param(0)]), int_result),
        )
    });
    b.program.funcs[load_func].is_async = true;
    let task = b.ty(Ty::Task(int_result));
    let call = b.code(|_| {
        make(
            ExprKind::Call(load_func, vec![], vec![cell(shown, T::INT)]),
            task,
        )
    });
    let loaded = b.cell(
        page,
        "loaded",
        int_load,
        CellKind::Async {
            call,
            fallible: true,
            text: None,
        },
    );
    let last = b.cell(page, "loaded.value", maybe_int, CellKind::LastValue(loaded));
    let is_paused = b.cell(page, "paused", T::BOOL, CellKind::Service(clock, 0));
    let language = b.cell(page, "locale", T::STR, CellKind::Context(locale));
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let dark = b.cell(page, "dark", T::BOOL, CellKind::Environment("dark".into()));
    b.program.comps[page].consumes = vec![clock];

    let each = b.block(page, ROOT);
    let item = b.block_cell(page, each, "track", track_ty, CellKind::Item);
    let upper = b.code(|f| f.field(cell(item, track_ty), 1));
    let upper = b.block_cell(page, each, "heading", T::STR, CellKind::Let(upper));
    let inside = b.block(page, each);
    b.view(
        page,
        inside,
        View::Node(Box::new(text_node(Code::constant(cell(upper, T::STR))))),
    );
    let play = b.method(
        page,
        each,
        "Page.on_play",
        &[("index", T::INT)],
        T::VOID,
        |f| {
            let track = f.some(cell(item, track_ty));
            steps(vec![assign_cell(selected, track)])
        },
    );
    let id = b.code(|f| f.field(cell(item, track_ty), 0));
    let mut use_row = instance(
        row,
        vec![
            (title, cell(upper, T::STR)),
            (children, make(ExprKind::ViewBlock(inside), T::VIEW)),
        ],
    );
    use_row.props.push((index, id.clone()));
    use_row.handlers.push(Handler {
        event: HandlerEvent::Comp(0),
        func: play,
        span: s,
    });
    use_row
        .outer
        .push(Attr::constant(PropId::Opacity, float(0.5)));
    b.view(page, each, View::Comp(Box::new(use_row)));

    let chosen = b.block(page, ROOT);
    let current = b.block_cell(page, chosen, "current", track_ty, CellKind::Bound);
    let title_code = b.code(|f| f.field(cell(current, track_ty), 1));
    b.view(page, chosen, View::Node(Box::new(text_node(title_code))));
    let nothing = b.block(page, ROOT);
    b.view(
        page,
        nothing,
        View::Node(Box::new(text_node(Code::constant(cell(language, T::STR))))),
    );

    let mut arms = Vec::new();
    for case in 0..3u32 {
        let body = b.block(page, ROOT);
        let (pattern, text) = match case {
            0 => (Pattern::Variant(0, vec![]), string("Loading")),
            1 => {
                let e = b.block_cell(page, body, "e", T::STR, CellKind::Bound);
                (
                    Pattern::Variant(1, vec![Pattern::Bind(PatternVar::Cell(e))]),
                    cell(e, T::STR),
                )
            }
            _ => (Pattern::Any, to_text(cell(shown, T::INT))),
        };
        b.view(
            page,
            body,
            View::Node(Box::new(text_node(Code::constant(text)))),
        );
        arms.push(ViewArm {
            pattern,
            guard: None,
            body,
        });
    }
    let scoped = b.block(page, ROOT);
    let numbers = b.code(|f| f.list(T::INT, vec![int(1), int(2)]));
    let mut pick = instance(picker, vec![]);
    pick.type_args = vec![T::INT];
    pick.props.push((options, numbers));
    b.view(page, scoped, View::Comp(Box::new(pick)));
    let mut pick = instance(picker, vec![(options, cell(tracks, tracks_ty))]);
    pick.type_args = vec![track_ty];
    b.view(page, scoped, View::Comp(Box::new(pick)));

    let cond = make(
        ExprKind::Is(
            Box::new(cell(selected, maybe_track)),
            Box::new(Pattern::Some(Box::new(Pattern::Bind(PatternVar::Cell(
                current,
            ))))),
        ),
        T::BOOL,
    );
    let heading = b.code(|f| f.call(label, vec![cell(shown, T::INT)]));
    let mut heading = text_node(heading);
    let accent_or = if_else(cell(dark, T::BOOL), accent_value(), color(0xff00_00ff));
    heading.attrs.push(Attr::constant(PropId::Color, accent_or));
    let mut root = column(vec![
        View::Node(Box::new(heading)),
        View::For {
            iter: Code::constant(cell(tracks, tracks_ty)),
            range: None,
            pattern: Pattern::Bind(PatternVar::Cell(item)),
            key: Some(id),
            body: each,
            span: s,
        },
        View::If {
            cond: Code::constant(cond),
            then: chosen,
            or_else: Some(nothing),
            span: s,
        },
        View::Match {
            value: Code::constant(cell(loaded, int_load)),
            arms,
            span: s,
        },
        View::ProvideContext {
            context: locale,
            value: Code::constant(string("de")),
            body: scoped,
        },
    ]);
    root.is_root = true;
    b.view(page, ROOT, View::Node(Box::new(root)));

    let watcher = b.method(page, ROOT, "Page.watch", &[], T::VOID, |f| {
        // Uses the rest: a generic struct, closures with captures, traits, functions with early exits.
        let pair_ty = f
            .program
            .types
            .intern(Ty::Struct(pair, vec![T::INT, T::STR]));
        let (p, make_pair) = f.bind(
            "pair",
            make(
                ExprKind::Struct(vec![cell(shown, T::INT), string("x")]),
                pair_ty,
            ),
        );
        let (_, a) = f.bind("a", make(ExprKind::Field(Box::new(f.get(p)), 0), T::INT));
        let one = f.call(sum, vec![make(ExprKind::List(vec![int(1), int(2)]), ints)]);
        let (_, one) = f.bind("one", one);
        let (_, described) = f.bind("described", call_describe(cell(tracks, tracks_ty)));
        let loud = |value: Expr| {
            let self_ty = value.ty;
            make(
                ExprKind::CallTrait {
                    of: describable,
                    args: vec![],
                    method: 1,
                    self_ty,
                    type_args: vec![],
                    values: vec![value],
                },
                T::STR,
            )
        };
        let (_, louder) = f.bind("louder", loud(cell(tracks, tracks_ty)));
        let (_, loudest) = f.bind("loudest", loud(new_track(3, "Coda")));
        let value = f.call(read_twice, vec![string("12")]);
        let (_, twice) = f.bind("twice", value);
        let head = make(
            ExprKind::Call(first, vec![track_ty], vec![cell(tracks, tracks_ty)]),
            maybe_track,
        );
        steps(vec![
            make_pair,
            a,
            one,
            described,
            louder,
            loudest,
            twice,
            assign_cell(selected, head),
        ])
    });
    b.program.funcs[watcher].is_async = true;
    let watched = b.code(|_| {
        let ticks = make(ExprKind::CallService(clock, 0, vec![int(2)]), T::INT);
        let wide = lt(px(600.0), cell(width, T::PX));
        if_else(
            make(
                ExprKind::And(Box::new(cell(is_paused, T::BOOL)), Box::new(wide)),
                T::BOOL,
            ),
            ticks,
            int(0),
        )
    });
    b.program.comps[page].watches.push(Watch {
        value: watched,
        func: watcher,
    });
    let mounted = b.method(page, ROOT, "Page.mount", &[], T::VOID, |_| {
        steps(vec![discard(make(ExprKind::Reload(loaded), T::VOID))])
    });
    b.program.funcs[mounted].is_async = true;
    b.program.comps[page].mounts.push(mounted);
    let _ = last;

    // test
    let test = b.func("test.1", &[], T::VOID, |f| {
        let ty = f.program.types.intern(Ty::Rendered(row));
        let render = Render {
            comp: row,
            props: vec![
                (title, string("Hi")),
                (
                    children,
                    make(
                        ExprKind::Convert(Conversion::TextView, Box::new(string("child"))),
                        T::VIEW,
                    ),
                ),
            ],
            services: vec![],
            contexts: vec![(locale, string("fr"))],
            size: Some((px(320.0), px(200.0))),
        };
        let (_, view) = f.bind("view", make(ExprKind::Render(Box::new(render)), ty));
        let same = eq(f.call(label, vec![int(1)]), string("one track"));
        steps(vec![view, stmt(StmtKind::Expect(same))])
    });
    b.program.funcs[test].is_async = true;
    b.program.tests.push(Test {
        name: "shows a title".into(),
        func: test,
        services: Vec::new(),
        contexts: vec![(locale, Code::constant(string("nl")))],
        span: s,
    });

    b.program.app = Some(App {
        titles: Vec::new(),
        name: "Demo".into(),
        id: "com.example.demo".into(),
        title: "Demo".into(),
        version: "1.0".into(),
        icon: None,
        targets: vec![],
        theme: ThemeId(0),
        dark_theme: ThemeId(1),
        terminal_theme: ThemeId(0),
        terminal_dark_theme: ThemeId(0),
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: None,
        fidelity: Fidelity::Balanced,
        optimize: Optimize::Balanced,
        windows: vec![Window {
            titles: Vec::new(),
            name: "Main".into(),
            comp: page,
            args: vec![("title".into(), string("Demo"))],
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
        contexts: vec![],
        on_stop: None,
        is_command: false,
        span: s,
    });
    for comp in b.program.comps.iter_mut() {
        comp.exported = false;
    }
    Sample {
        program: b.finish(),
        page,
        row,
        picker,
        label,
        sum,
        map,
        first,
        track,
        result,
    }
}

pub fn local_ids(set: &BitSet) -> Vec<usize> {
    set.iter().collect()
}

pub fn no_locals() -> IndexVec<LocalId, Local> {
    IndexVec::new()
}

pub fn find(program: &Program, name: &str) -> Vec<FuncId> {
    let name = Symbol::new(name);
    program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| f.name == name)
        .map(|(id, _)| id)
        .collect()
}
