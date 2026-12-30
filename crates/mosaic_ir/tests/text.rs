//! What the text of a program decides is written down by `mono`, and stays when the optimizer takes the text away.

mod common;

use common::{ROOT, sample, text_node};
use mosaic_abi::EventId;
use mosaic_base::{Idx, Span};
use mosaic_ir::{
    builder::*,
    mono::mono,
    opt::{OptLevel, OptOptions, opt},
    validate::{Stage, assert_valid, validate},
    *,
};

type T = TypeTable;

const WIDTH: Sides = Sides {
    width: true,
    height: false,
};
const BOTH: Sides = Sides {
    width: true,
    height: true,
};

/// `if debug { self.width } else { 0px } > 100px`, where `debug` is always false.
fn never_wide(debug: CellId, width: CellId) -> Expr {
    let wide = if_else(cell(debug, T::BOOL), cell(width, T::PX), px(0.0));
    lt(px(100.0), wide)
}

/// A page that names its size only in branches that never run: its width in a condition, in what it gives to `Card` and in a computed value, and
/// its height in a function that nothing calls while a view is updated.
fn page() -> Program {
    let mut b = Builder::new();
    let card = b.component("Card");
    b.program.comps[card].exported = false;
    let unused = b.prop(card, "unused", T::BOOL, None);
    b.view(card, ROOT, text("card"));

    let page = b.component("Page");
    let debug = b.state(page, "debug", boolean(false));
    let count = b.state(page, "count", int(0));
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let height = b.cell(page, "self.height", T::PX, CellKind::SelfHeight);
    let is_wide = b.code(|_| never_wide(debug, width));
    let is_wide = b.cell(page, "is_wide", T::BOOL, CellKind::Computed(is_wide));
    let grow = b.method(page, ROOT, "grow", &[], T::VOID, |_| {
        let high = lt(px(5.0), cell(height, T::PX));
        let more = steps(vec![assign_cell(count, int(1))]);
        let is_high = make(
            ExprKind::And(Box::new(cell(debug, T::BOOL)), Box::new(high)),
            T::BOOL,
        );
        steps(vec![
            discard(if_only(is_high, more)),
            assign_cell(count, int(4)),
        ])
    });
    b.program.funcs[grow].is_async = true;
    b.program.comps[page].mounts.push(grow);
    for cond in [
        never_wide(debug, width),
        cell(is_wide, T::BOOL),
        lt(int(3), cell(count, T::INT)),
    ] {
        let then = b.block(page, ROOT);
        b.view(page, then, text("wide"));
        let view = View::If {
            cond: Code::constant(cond),
            then,
            or_else: None,
            span: Span::default(),
        };
        b.view(page, ROOT, view);
    }
    for value in [never_wide(debug, width), boolean(true)] {
        let usage = instance(card, vec![(unused, value)]);
        b.view(page, ROOT, View::Comp(Box::new(usage)));
    }
    mono(b.finish()).expect("nothing is generic")
}

fn text(words: &str) -> View {
    View::Node(Box::new(text_node(Code::constant(string(words)))))
}

fn comp<'p>(program: &'p Program, name: &str) -> &'p Component {
    let mut comps = program.comps.iter();
    comps.find(|c| c.name.as_str() == name).expect(name)
}

#[test]
fn what_waits_for_a_size_is_the_same_on_every_level() {
    let program = page();
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let options = OptOptions {
            level,
            ..OptOptions::default()
        };
        let after = opt(program.clone(), &options);
        assert_valid(&after, Stage::Mono);
        let page = comp(&after, "Page");
        let waits: Vec<bool> = page.blocks[ROOT].views.iter().map(View::waits).collect();
        assert_eq!(waits, [true, true, false, true, false], "{level:?}");
        assert_eq!(page.uses_size, Some(BOTH), "{level:?}");
        assert_eq!(comp(&after, "Card").uses_size, Some(Sides::default()));
        if level == OptLevel::Release {
            // Nothing is left that names it.
            let mut kinds = page.cells.iter().map(|cell| &cell.kind);
            assert!(!kinds.any(|kind| matches!(kind, CellKind::SelfWidth | CellKind::SelfHeight)));
        }
    }
}

/// `let card = Card(unused: self.width > 100px)`: the value of `unused` has a code of its own inside of the code of `card`.
#[test]
fn a_view_in_a_value_waits_for_a_size() {
    let mut b = Builder::new();
    let card = b.component("Card");
    let unused = b.prop(card, "unused", T::BOOL, None);
    b.view(card, ROOT, text("card"));
    let page = b.component("Page");
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let view = |value: Expr| {
        let usage = instance(card, vec![(unused, value)]);
        make(ExprKind::MakeView(Box::new(usage)), T::VIEW)
    };
    let wide = view(lt(px(100.0), cell(width, T::PX)));
    for value in [wide, view(boolean(true))] {
        let value = Code::constant(value);
        let span = Span::default();
        b.view(page, ROOT, View::Slot { value, span });
    }
    let program = mono(b.finish()).expect("nothing is generic");
    assert_valid(&program, Stage::Mono);
    let views = &comp(&program, "Page").blocks[ROOT].views;
    let inner = views.iter().map(|view| match view {
        View::Slot { value, .. } => match &value.expr.kind {
            ExprKind::MakeView(usage) => (value.needs_size, usage.props[0].1.needs_size),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    });
    assert_eq!(inner.collect::<Vec<_>>(), [(true, true), (false, false)]);
}

#[test]
fn inputs_stay_when_nothing_reads_them_anymore() {
    let program = mono(sample().program).expect("the sample is right");
    let load = |program: &Program| {
        let cells = &comp(program, "Page").cells;
        let mut kinds = cells.iter().map(|cell| &cell.kind);
        let found = kinds.find_map(|kind| match kind {
            CellKind::Async { text, .. } => text.clone(),
            _ => None,
        });
        let text = found.expect("it is written down");
        let names = text.inputs.iter().map(|id| cells[*id].name);
        names.collect::<Vec<_>>()
    };
    let before = load(&program);
    assert!(!before.is_empty());
    let after = opt(program, &OptOptions::release(Optimize::Balanced));
    assert_eq!(load(&after), before);
}

/// Gives a component an `async computed` that calls this function.
fn load(b: &mut Builder, comp: CompId, func: FuncId, args: Vec<Expr>) {
    b.program.funcs[func].is_async = true;
    let task = b.ty(Ty::Task(T::INT));
    let call = Code::constant(make(ExprKind::Call(func, vec![], args), task));
    let kind = CellKind::Async {
        call,
        fallible: false,
        text: None,
    };
    b.cell(comp, "loaded", T::INT, kind);
}

/// The names of the inputs of each `async computed` of a component, and of the cells that it names and can write.
fn inputs(program: &Program, comp: CompId) -> Vec<(Vec<&str>, Vec<&str>)> {
    let cells = &program.comps[comp].cells;
    let texts = cells.iter().filter_map(|cell| match &cell.kind {
        CellKind::Async { text, .. } => Some(text.as_ref().expect("it is written down")),
        _ => None,
    });
    let name = |id: CellId| cells[id].name.as_str();
    let names = texts.map(|text| {
        let inputs = text.inputs.iter().map(|id| name(*id)).collect();
        let written = text.written.iter().map(|id| name(CellId::new(id)));
        (inputs, written.collect())
    });
    names.collect()
}

/// `property b: int = a * 2` and `async computed loaded = load(b)`: `a` isn't an input, whether the caller gives a `b` or not.
#[test]
fn the_default_of_a_property_is_no_input() {
    let mut b = Builder::new();
    let func = b.func("load", &[("n", T::INT)], T::INT, |f| f.param(0));
    let page = b.component("Page");
    let a = b.prop(page, "a", T::INT, None);
    let double = mul(cell(a, T::INT), int(2));
    let given = b.prop(page, "b", T::INT, Some(double));
    load(&mut b, page, func, vec![cell(given, T::INT)]);
    let mut program = b.finish();
    text::record(&mut program);
    assert_eq!(inputs(&program, page), [(vec!["b"], vec![])]);
}

/// A computed value is an input itself. Only if the call can write something that it is made from, what it names counts in its place.
#[test]
fn a_computed_value_is_an_input_itself() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let state = |b: &mut Builder, name| cell(b.state(page, name, int(0)), T::INT);
    let (text, tries) = (state(&mut b, "text"), state(&mut b, "tries"));
    let computed = |b: &mut Builder, name, value| {
        let kind = CellKind::Computed(Code::constant(value));
        cell(b.cell(page, name, T::INT, kind), T::INT)
    };
    let query = computed(&mut b, "query", mul(text.clone(), int(2)));
    let next = computed(&mut b, "next", add(tries.clone(), text));
    let both = computed(&mut b, "both", add(next, query));
    let ExprKind::Cell(tries) = tries.kind else {
        panic!("it is a cell")
    };
    for is_counted in [false, true] {
        let search = b.method(page, ROOT, "search", &[], T::INT, |_| {
            let count = is_counted.then(|| assign_cell(tries, both.clone()));
            block(count.into_iter().collect(), both.clone())
        });
        load(&mut b, page, search, vec![]);
    }
    let mut program = b.finish();
    text::record(&mut program);
    let found = [
        (vec!["both"], vec![]),
        // `next` is made from `tries`, and `query` isn't.
        (vec!["text", "query"], vec!["tries"]),
    ];
    assert_eq!(inputs(&program, page), found);
}

/// `async func load() -> int needs { store } { return store.count }` is a function of a module, so the component has no cell for the value.
#[test]
fn what_a_function_of_a_module_reads_of_a_service_is_an_input() {
    let mut b = Builder::new();
    let store = b.program.services.push(Service {
        name: "store".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![],
        cells: vec![("name".into(), T::STR), ("count".into(), T::INT)],
        default: None,
    });
    let func = b.func("load", &[], T::INT, |_| {
        make(ExprKind::ServiceCell(store, 1), T::INT)
    });
    let page = b.component("Page");
    b.program.comps[page].consumes.push(store);
    load(&mut b, page, func, vec![]);
    let through = b.method(page, ROOT, "through", &[], T::INT, |f| f.call(func, vec![]));
    load(&mut b, page, through, vec![]);
    let mut program = b.finish();
    text::record(&mut program);
    let found = (vec!["store.count"], vec![]);
    assert_eq!(inputs(&program, page), [found.clone(), found]);
    let cells = &program.comps[page].cells;
    let of_store = cells
        .iter()
        .filter(|cell| matches!(cell.kind, CellKind::Service(..)));
    assert_eq!(of_store.count(), 1);
}

/// `let card = Card(is_wide: self.width > 100px)` as a value: the code around the call waits like the one in it.
#[test]
fn a_component_that_is_a_value_waits_as_a_whole() {
    let mut b = Builder::new();
    let card = b.component("Card");
    let is_wide = b.prop(card, "is_wide", T::BOOL, None);
    let shown = b.code(|_| convert(Conversion::ToString, cell(is_wide, T::BOOL), T::STR));
    b.view(card, ROOT, View::Node(Box::new(text_node(shown))));
    let page = b.component("Page");
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let usage = instance(card, vec![(is_wide, lt(px(100.0), cell(width, T::PX)))]);
    let value = make(ExprKind::MakeView(Box::new(usage)), T::VIEW);
    let slot = View::Slot {
        value: Code::constant(value),
        span: Span::default(),
    };
    b.view(page, ROOT, slot);
    let program = mono(b.finish()).expect("nothing is generic");
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let options = OptOptions {
            level,
            ..OptOptions::default()
        };
        let after = opt(program.clone(), &options);
        assert_valid(&after, Stage::Mono);
        let View::Slot { value, .. } = &comp(&after, "Page").blocks[ROOT].views[0] else {
            panic!("no slot on {level:?}")
        };
        assert!(value.needs_size, "{level:?}");
        let ExprKind::MakeView(usage) = &value.expr.kind else {
            panic!("no component on {level:?}")
        };
        assert!(usage.waits(), "{level:?}");
    }
}

/// The names of the `let`s that a component keeps.
fn kept(comp: &Component) -> Vec<&str> {
    let kept = comp.kept.iter().map(|i| comp.cells[CellId::new(i)].name);
    kept.map(|name| name.as_str()).collect()
}

/// Four `let`s of a block: a handler names `few` where that never runs, `few` is computed from `half`, a view shows `shown`, and another handler
/// names `many`. `few` can stop the program, so it stays even when nothing reads it anymore.
#[test]
fn a_let_that_a_function_names_is_kept_on_every_level() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let debug = b.state(page, "debug", boolean(false));
    let left = b.state(page, "left", int(5));
    let then = b.block(page, ROOT);
    let whole = |id: CellId| cell(id, T::INT);
    let name = |b: &mut Builder, name: &str, value: Expr| {
        let value = b.code(|_| value);
        b.block_cell(page, then, name, T::INT, CellKind::Let(value))
    };
    let half = name(&mut b, "half", binary(BinaryOp::Div, int(100), whole(left)));
    let few = name(&mut b, "few", binary(BinaryOp::Div, int(10), whole(half)));
    let shown = name(&mut b, "shown", add(whole(left), int(1)));
    let many = name(&mut b, "many", add(whole(left), int(2)));
    let refill = b.method(page, then, "refill", &[], T::VOID, |_| {
        let never = steps(vec![assign_cell(left, whole(few))]);
        steps(vec![
            discard(if_only(cell(debug, T::BOOL), never)),
            assign_cell(left, int(100)),
        ])
    });
    let more = b.method(page, then, "more", &[], T::VOID, |_| {
        steps(vec![assign_cell(left, whole(many))])
    });
    let words = b.code(|_| convert(Conversion::ToString, whole(shown), T::STR));
    let mut button = text_node(words);
    for (event, func) in [(EventId::Submit, refill), (EventId::Dismiss, more)] {
        button.handlers.push(Handler {
            event: HandlerEvent::Scene(event),
            func,
            span: Span::default(),
        });
    }
    b.view(page, then, View::Node(Box::new(button)));
    let view = View::If {
        cond: Code::constant(lt(whole(left), int(10))),
        then,
        or_else: None,
        span: Span::default(),
    };
    b.view(page, ROOT, view);
    let program = mono(b.finish()).expect("nothing is generic");
    assert_eq!(kept(comp(&program, "Page")), ["few", "many"]);
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let options = OptOptions {
            level,
            ..OptOptions::default()
        };
        let after = mono(opt(program.clone(), &options)).expect("nothing is generic");
        assert_valid(&after, Stage::Mono);
        assert_eq!(kept(comp(&after, "Page")), ["few", "many"], "{level:?}");
    }
}

/// Damages the sample after `mono` and expects a message.
#[track_caller]
fn broken(message: &str, damage: impl FnOnce(&mut Component)) {
    let mut program = mono(sample().program).expect("the sample is right");
    assert_valid(&program, Stage::Mono);
    let mut comps = program.comps.iter_mut();
    damage(comps.find(|c| c.name.as_str() == "Page").expect("a page"));
    let errors = validate(&program, Stage::Mono);
    assert!(
        errors.iter().any(|e| e.contains(message)),
        "expected {message:?} in {errors:#?}"
    );
}

fn text_of(comp: &mut Component) -> &mut LoadText {
    let mut cells = comp.cells.iter_mut();
    let found = cells.find_map(|cell| match &mut cell.kind {
        CellKind::Async { text, .. } => text.as_deref_mut(),
        _ => None,
    });
    found.expect("it is written down")
}

#[test]
fn the_validator_misses_what_is_not_written_down() {
    broken("isn't written down", |c| c.uses_size = None);
    broken("names `self.width` but is recorded as not using it", |c| {
        c.uses_size = Some(Sides::default());
    });
    broken("recorded as needing the size", |c| {
        c.uses_size = Some(Sides::default());
        c.watches[0].value.needs_size = true;
    });
    broken("needs the size but is recorded as not needing it", |c| {
        let is_width = |id: &CellId| matches!(c.cells[*id].kind, CellKind::SelfWidth);
        let width = c.cells.indices().find(is_width);
        c.uses_size = Some(WIDTH);
        c.watches[0].value = Code::constant(cell(width.expect("a width"), T::PX));
    });
    broken("are recorded", |c| text_of(c).inputs.clear());
    broken("isn't one", |c| _ = c.kept.insert(0));
    broken("is written by its call", |c| {
        let text = text_of(c);
        text.written = text.inputs.iter().map(|cell| cell.index()).collect();
    });
    broken("aren't in the order of the cells", |c| {
        let text = text_of(c);
        text.inputs.push(CellId(0));
    });
}

#[test]
fn what_a_view_as_a_value_gets_can_wait_for_a_size() {
    let mut b = Builder::new();
    let card = b.component("Card");
    let is_wide = b.prop(card, "is_wide", T::BOOL, None);
    b.view(card, ROOT, text("card"));
    let page = b.component("Page");
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let given = lt(px(100.0), cell(width, T::PX));
    let usage = instance(card, vec![(is_wide, given)]);
    let value = make(ExprKind::MakeView(Box::new(usage)), T::VIEW);
    let slot = View::Slot {
        value: Code::constant(value),
        span: Span::default(),
    };
    b.view(page, ROOT, slot);
    b.view(page, ROOT, text("after it"));

    let program = mono(b.finish()).expect("nothing is generic");
    assert_valid(&program, Stage::Mono);
    let views = &comp(&program, "Page").blocks[ROOT].views;
    let View::Slot { value, .. } = &views[0] else {
        panic!("another view");
    };
    let ExprKind::MakeView(usage) = &value.expr.kind else {
        panic!("another value");
    };
    assert!(value.needs_size);
    assert!(usage.props[0].1.needs_size);
    assert!(!views[1].waits());
}

/// `if is_so(wide) { … }` has the name of `wide` in it, which needs the size. With a lambda in its place, the name stands there itself.
#[test]
fn a_function_that_is_given_away_counts() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let width = b.cell(page, "self.width", T::PX, CellKind::SelfWidth);
    let ty = b.func_ty(&[], T::BOOL);
    let is_so = b.func("is_so", &[("test", ty)], T::BOOL, |f| {
        f.call_value(f.param(0), vec![])
    });
    for name in ["wide", "lambda"] {
        let func = b.method(page, ROOT, name, &[], T::BOOL, |_| {
            lt(px(100.0), cell(width, T::PX))
        });
        if name == "wide" {
            b.program.comps[page].funcs.push((name.into(), func));
        }
        let cond = b.code(|f| {
            let given = f.closure(func, vec![]);
            f.call(is_so, vec![given])
        });
        let then = b.block(page, ROOT);
        b.view(page, then, text(name));
        let view = View::If {
            cond,
            then,
            or_else: None,
            span: Span::default(),
        };
        b.view(page, ROOT, view);
    }
    let program = mono(b.finish()).expect("nothing is generic");
    assert_valid(&program, Stage::Mono);
    let views = &comp(&program, "Page").blocks[ROOT].views;
    assert_eq!([views[0].waits(), views[1].waits()], [true, true]);
}
