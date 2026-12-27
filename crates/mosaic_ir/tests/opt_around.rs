//! What the optimizer knows of what is around an instance: contexts that nothing provides are constants.

mod common;

use common::{ROOT, column, text_node};
use mosaic_base::{IndexVec, Span};
use mosaic_ir::{
    builder::*,
    mono::{MonoOptions, mono_with},
    opt::{OptOptions, opt},
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

fn optimized(program: Program) -> Program {
    optimized_for(program, &MonoOptions::default())
}

/// Leaves what is wanted of a program and optimizes it for release.
#[track_caller]
fn optimized_for(program: Program, wanted: &MonoOptions) -> Program {
    let program = mono_with(program, wanted).expect("a program that ends");
    assert_valid(&program, Stage::Mono);
    let after = opt(program, &OptOptions::release(Optimize::Balanced));
    assert_valid(&after, Stage::Mono);
    after
}

fn show(e: Expr) -> View {
    View::Node(Box::new(text_node(Code::constant(e))))
}

// Contexts

/// A program that is being made, with the context `dense`.
struct Dense {
    b: Builder,
    dense: ContextId,
    /// Shows "dense" or "wide".
    label: CompId,
}

impl Dense {
    fn new() -> Self {
        Self::with(boolean(false))
    }

    fn with(default: Expr) -> Self {
        let mut b = Builder::new();
        let dense = b.program.contexts.push(Context {
            name: "dense".into(),
            ty: T::BOOL,
            default: Code::constant(default),
            span: Span::default(),
        });
        let label = b.component("Label");
        let read = b.cell(label, "dense", T::BOOL, CellKind::Context(dense));
        let shown = b.code(|_| if_else(cell(read, T::BOOL), string("dense"), string("wide")));
        b.view(label, ROOT, View::Node(Box::new(text_node(shown))));
        Self { b, dense, label }
    }

    fn shown(&self) -> View {
        View::Comp(Box::new(instance(self.label, vec![])))
    }

    /// `provide dense = value { Label() }`
    fn provide(&mut self, comp: CompId, around: BlockId, value: Expr) -> View {
        let body = self.b.block(comp, around);
        let shown = self.shown();
        self.b.view(comp, body, shown);
        View::ProvideContext {
            context: self.dense,
            value: Code::constant(value),
            body,
        }
    }

    /// The whole program, optimized, as text.
    #[track_caller]
    fn text(self) -> String {
        print::program(&optimized(self.b.finish()))
    }
}

/// Nothing asks for the context, and the branch that it would lead to is gone.
#[track_caller]
fn is_constant(text: &str) {
    assert!(text.contains("\"wide\""), "{text}");
    assert!(!text.contains("\"dense\""), "{text}");
    assert!(!text.contains("context"), "{text}");
}

/// It can still be both.
#[track_caller]
fn is_open(text: &str) {
    assert!(text.contains("@dense"), "{text}");
    assert!(text.contains("\"wide\""), "{text}");
    assert!(text.contains("\"dense\""), "{text}");
}

#[test]
fn a_context_that_nothing_provides_is_a_constant() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let shown = p.shown();
    p.b.view(page, ROOT, shown);
    is_constant(&p.text());
}

/// `provide dense = false`, as a row does for what is inside of it.
#[test]
fn a_provide_of_the_same_value_changes_nothing() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let shown = p.shown();
    let same = p.provide(page, ROOT, boolean(false));
    p.b.view(page, ROOT, View::Node(Box::new(column(vec![shown, same]))));
    let text = p.text();
    is_constant(&text);
    assert!(!text.contains("provide"), "{text}");
}

#[test]
fn another_value_anywhere_keeps_it() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let shown = p.shown();
    let same = p.provide(page, ROOT, boolean(false));
    let other = p.provide(page, ROOT, boolean(true));
    let views = vec![shown, same, other];
    p.b.view(page, ROOT, View::Node(Box::new(column(views))));
    is_open(&p.text());
}

#[test]
fn a_provide_behind_an_if_counts() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let open = p.b.state(page, "open", boolean(false));
    let toggle = p.b.method(page, ROOT, "toggle", &[], T::VOID, |_| {
        steps(vec![assign_cell(open, boolean(true))])
    });
    p.b.program.funcs[toggle].is_async = true;
    p.b.program.comps[page].mounts.push(toggle);
    let then = p.b.block(page, ROOT);
    let other = p.provide(page, then, boolean(true));
    p.b.view(page, then, other);
    let shown = p.shown();
    let branch = View::If {
        cond: p.b.code(|_| cell(open, T::BOOL)),
        then,
        or_else: None,
        span: Span::default(),
    };
    p.b.view(
        page,
        ROOT,
        View::Node(Box::new(column(vec![shown, branch]))),
    );
    is_open(&p.text());
}

/// Nobody ever gets there.
#[test]
fn a_provide_that_is_never_shown_does_not_count() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let then = p.b.block(page, ROOT);
    let other = p.provide(page, then, boolean(true));
    p.b.view(page, then, other);
    let shown = p.shown();
    let branch = View::If {
        cond: Code::constant(lt(int(2), int(1))),
        then,
        or_else: None,
        span: Span::default(),
    };
    p.b.view(
        page,
        ROOT,
        View::Node(Box::new(column(vec![shown, branch]))),
    );
    is_constant(&p.text());
}

/// A program with two routes, of which the second one shows something in a `provide`.
fn with_routes(value: bool) -> Program {
    let mut p = Dense::new();
    let home = p.b.component("Home");
    let shown = p.shown();
    p.b.view(home, ROOT, shown);
    let settings = p.b.component("Settings");
    let group = p.provide(settings, ROOT, boolean(value));
    p.b.view(settings, ROOT, group);
    let main = p.b.component("Main");
    p.b.view(main, ROOT, show(string("Both")));
    p.b.program.app = Some(app(main, vec![home, settings]));
    p.b.finish()
}

fn app(main: CompId, routes: Vec<CompId>) -> App {
    let theme = ThemeId(0);
    App {
        name: "Test".into(),
        id: "test".into(),
        title: "Test".into(),
        titles: vec![],
        version: String::new(),
        icon: None,
        targets: vec![],
        theme,
        dark_theme: theme,
        terminal_theme: theme,
        terminal_dark_theme: theme,
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: vec![Window {
            name: "Main".into(),
            comp: main,
            args: vec![],
            titles: vec![],
        }],
        routes: (routes.into_iter().enumerate())
            .map(|(i, comp)| (format!("/{i}"), comp))
            .collect(),
        provides: vec![],
        on_stop: None,
        span: Span::default(),
    }
}

#[test]
fn a_provide_on_another_route_counts() {
    let text = |value| {
        let mut program = with_routes(value);
        program.themes.push(Theme {
            name: "Base".into(),
            values: IndexVec::new(),
            spans: IndexVec::new(),
            span: Span::default(),
        });
        print::program(&optimized_for(program, &MonoOptions::app()))
    };
    is_open(&text(true));
    is_constant(&text(false));
}

#[test]
fn a_value_that_can_change_keeps_it() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let own = p.b.prop(page, "own", T::BOOL, Some(boolean(false)));
    let shown = p.shown();
    let given = p.provide(page, ROOT, cell(own, T::BOOL));
    p.b.view(page, ROOT, View::Node(Box::new(column(vec![shown, given]))));
    is_open(&p.text());
}

/// The value of the declaration depends on more than the program.
#[test]
fn a_default_that_is_not_constant_keeps_it() {
    let mut p = Dense::with(boolean(false));
    let asked = p.b.declare("is_small", &[], T::BOOL);
    p.b.program.externs.push(Extern {
        lang: "js".into(),
        source: "sizes".into(),
        options: vec![],
        funcs: vec![ExternFunc {
            func: asked,
            foreign: None,
            outs: vec![],
            is_const: false,
        }],
        span: Span::default(),
    });
    p.b.program.funcs[asked].body = FuncBody::Extern(ExternId(0), 0);
    let default = make(ExprKind::Call(asked, vec![], vec![]), T::BOOL);
    p.b.program.contexts[p.dense].default = Code::constant(default);
    let page = p.b.component("Page");
    let shown = p.shown();
    p.b.view(page, ROOT, shown);
    is_open(&p.text());
}

/// Without a `provide` it is the default, whatever has to be worked out for that.
#[test]
fn a_default_can_be_worked_out() {
    let mut p = Dense::with(lt(int(2), int(1)));
    let page = p.b.component("Page");
    let shown = p.shown();
    p.b.view(page, ROOT, shown);
    is_constant(&p.text());
}

/// Functions are only good where they were made, so a context with one is asked.
#[test]
fn a_function_as_the_default_stays_there() {
    let mut b = Builder::new();
    let ty = b.func_ty(&[T::INT], T::INT);
    let double = b.func("double", &[("x", T::INT)], T::INT, |f| {
        mul(f.param(0), int(2))
    });
    let change = b.program.contexts.push(Context {
        name: "change".into(),
        ty,
        default: Code::constant(make(ExprKind::Closure(double, vec![]), ty)),
        span: Span::default(),
    });
    let page = b.component("Page");
    let read = b.cell(page, "change", ty, CellKind::Context(change));
    let count = b.prop(page, "count", T::INT, None);
    let shown = b.code(|f| {
        let changed = f.call_value(cell(read, ty), vec![cell(count, T::INT)]);
        convert(Conversion::ToString, changed, T::STR)
    });
    b.view(page, ROOT, View::Node(Box::new(text_node(shown))));
    let text = print::program(&optimized(b.finish()));
    assert!(text.contains("context @change"), "{text}");
}

/// Adds a test that does this.
fn test(p: &mut Dense, contexts: Vec<(ContextId, Code)>, body: Expr) {
    let func = p.b.func("test", &[], T::VOID, |_| body);
    p.b.program.funcs[func].is_async = true;
    p.b.program.tests.push(Test {
        name: "test".into(),
        func,
        services: vec![],
        contexts,
        span: Span::default(),
    });
}

/// `render Label() with { dense: value }`
fn render(p: &mut Dense, contexts: Vec<(ContextId, Expr)>) -> Expr {
    let view = p.b.ty(Ty::Rendered(p.label));
    let render = Render {
        comp: p.label,
        props: vec![],
        services: vec![],
        contexts,
        size: None,
    };
    steps(vec![discard(make(
        ExprKind::Render(Box::new(render)),
        view,
    ))])
}

#[test]
fn a_test_can_provide_it() {
    for (value, is_other) in [(true, true), (false, false)] {
        // For all that the test renders, and for one thing.
        for is_whole in [false, true] {
            let mut p = Dense::new();
            let value = (p.dense, boolean(value));
            let (whole, own) = if is_whole {
                (vec![(value.0, Code::constant(value.1))], vec![])
            } else {
                (vec![], vec![value])
            };
            let body = render(&mut p, own);
            test(&mut p, whole, body);
            let text = p.text();
            if is_other {
                is_open(&text);
            } else {
                assert!(!text.contains("\"dense\""), "{text}");
            }
        }
    }
}

/// Tests aren't a part of a finished program.
#[test]
fn what_only_tests_provide_does_not_count_without_them() {
    let mut p = Dense::new();
    let value = (p.dense, boolean(true));
    let body = render(&mut p, vec![value]);
    test(&mut p, vec![], body);
    let page = p.b.component("Page");
    let shown = p.shown();
    p.b.view(page, ROOT, shown);
    let path = p.b.program.comps[page].path;
    let wanted = MonoOptions {
        roots: vec![path],
        ..MonoOptions::app()
    };
    is_constant(&print::program(&optimized_for(p.b.finish(), &wanted)));
}

/// It gets properties from outside of the program, and nothing else.
#[test]
fn who_shows_an_exported_component_provides_nothing() {
    let mut p = Dense::new();
    p.b.program.comps[p.label].exported = true;
    is_constant(&p.text());
}

/// While somebody works on a program, new code can come that provides it.
#[test]
fn nothing_is_known_while_developing() {
    let mut p = Dense::new();
    let page = p.b.component("Page");
    let shown = p.shown();
    p.b.view(page, ROOT, shown);
    let program = mono_with(p.b.finish(), &MonoOptions::default()).expect("a program that ends");
    is_open(&print::program(&opt(program, &OptOptions::default())));
}
