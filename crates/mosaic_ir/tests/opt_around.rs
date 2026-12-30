//! What the optimizer knows of what is around an instance: contexts that nothing provides are constants, and tokens that are the same in every
//! theme that can be in force.

mod common;

use common::{ROOT, column, text_node};
use mosaic_abi::PropId;
use mosaic_base::{IndexVec, Span, Symbol};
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
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: None,
        fidelity: Fidelity::default(),
        optimize: Optimize::default(),
        windows: vec![Window {
            name: "Main".into(),
            comp: main,
            args: vec![],
            titles: vec![],
        }],
        routes: (routes.into_iter().enumerate())
            .map(|(i, comp)| Route {
                pattern: format!("/{i}"),
                places: vec![format!("/{i}")],
                comp,
                is_many: false,
                items: None,
            })
            .collect(),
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
            memory: vec![],
            keeps: vec![],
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

// Themes

/// Themes with a height each. The tokens are `height` and `look.dark`.
fn themes(heights: &[(&str, f64)]) -> Builder {
    let mut b = Builder::new();
    for (name, ty) in [("height", T::PX), ("look.dark", T::BOOL)] {
        b.program.tokens.push(Token {
            name: name.into(),
            ty,
            derived: None,
        });
    }
    for (name, height) in heights {
        b.program.themes.push(Theme {
            name: Symbol::new(name),
            values: [px(*height), boolean(name.ends_with("Dark"))]
                .into_iter()
                .collect(),
            spans: [Span::default(); 2].into_iter().collect(),
            span: Span::default(),
        });
    }
    b
}

const ALL: [(&str, f64); 5] = [
    ("Base", 36.0),
    ("BaseDark", 36.0),
    ("TerminalTheme", 16.0),
    ("TerminalThemeDark", 16.0),
    ("Dense", 28.0),
];

fn theme_ty(b: &mut Builder) -> TyId {
    let theme = b.program.opaques.push(Opaque {
        name: "Theme".into(),
        close: None,
        cancel: None,
        foreign: None,
    });
    b.ty(Ty::Opaque(theme))
}

/// `Text("low", pad_top: height)` in an app with the themes of [`ALL`], which has more themes for a terminal. `more` adds what else there is
/// in `Page`.
fn height_of(target: Option<&str>, more: impl FnOnce(&mut Builder, CompId)) -> String {
    let mut b = themes(&ALL);
    let page = b.component("Page");
    let mut low = text_node(Code::constant(string("low")));
    let height = make(ExprKind::Token(TokenId(0)), T::PX);
    low.attrs.push(Attr::constant(PropId::PadTop, height));
    b.view(page, ROOT, View::Node(Box::new(low)));
    more(&mut b, page);
    b.program.app = Some(App {
        dark_theme: ThemeId(1),
        terminal_theme: ThemeId(2),
        terminal_dark_theme: ThemeId(3),
        ..app(page, vec![])
    });
    let wanted = MonoOptions {
        target: target.map(Symbol::new),
        ..MonoOptions::app()
    };
    let text = print::program(&optimized_for(b.finish(), &wanted));
    let line = text.lines().find(|line| line.contains("pad_top = "));
    line.unwrap_or(&text).trim().to_owned()
}

const OPEN: &str = "pad_top = height";

/// `Dense` is in the program, but it is never shown.
#[test]
fn only_themes_in_use_count() {
    let nothing = |_: &mut Builder, _| {};
    assert_eq!(height_of(Some("web"), nothing), "pad_top = 36.0px");
    assert_eq!(height_of(Some("linux"), nothing), "pad_top = 36.0px");
    assert_eq!(height_of(Some("terminal"), nothing), "pad_top = 16.0px");
    // It can be shown in a window and in a terminal.
    assert_eq!(height_of(None, nothing), OPEN);
}

/// Any theme can be shown on any target, if the program names it.
#[test]
fn a_theme_that_is_named_counts() {
    for theme in [2, 4] {
        let as_view = |b: &mut Builder, page| {
            let ty = theme_ty(b);
            let maybe = b.optional(ty);
            let named = make(ExprKind::Const(Const::Int(theme)), ty);
            let named = make(ExprKind::Some(Box::new(named)), maybe);
            let mut part = column(vec![]);
            part.attrs.push(Attr::constant(PropId::Theme, named));
            b.view(page, ROOT, View::Node(Box::new(part)));
        };
        assert_eq!(height_of(Some("web"), as_view), OPEN, "{theme}");
        // In a constant that a function gives to another one, which does something with it.
        let as_value = |b: &mut Builder, page| {
            let ty = theme_ty(b);
            let named = b.global("chosen", make(ExprKind::Const(Const::Int(theme)), ty));
            let show = b.intrinsic("show", &[("theme", ty)], T::VOID);
            let id = b.method(page, ROOT, "choose", &[], T::VOID, |f| {
                f.call(show, vec![make(ExprKind::Global(named), ty)])
            });
            b.program.funcs[id].is_async = true;
            b.program.comps[page].mounts.push(id);
        };
        assert_eq!(height_of(Some("web"), as_value), OPEN, "{theme}");
    }
}

/// `chosen.dark`, of a theme that is only known while running, is none of those that the program has.
#[test]
fn a_form_that_is_made_while_running_counts() {
    let turned = |b: &mut Builder, page| {
        let ty = theme_ty(b);
        let maybe = b.optional(ty);
        let dark = b.intrinsic("theme.dark", &[("self", ty)], ty);
        let mut part = column(vec![]);
        let base = make(ExprKind::Const(Const::Int(0)), ty);
        let value = b.code(|f| make(ExprKind::Some(Box::new(f.call(dark, vec![base]))), maybe));
        part.attrs.push(Attr {
            prop: PropId::Theme,
            value,
        });
        b.view(page, ROOT, View::Node(Box::new(part)));
    };
    assert_eq!(height_of(Some("web"), turned), OPEN);
}

/// Somebody else says which themes such a program has.
#[test]
fn without_an_app_every_theme_counts() {
    let mut b = themes(&ALL);
    let page = b.component("Page");
    let mut low = text_node(Code::constant(string("low")));
    let height = make(ExprKind::Token(TokenId(0)), T::PX);
    low.attrs.push(Attr::constant(PropId::PadTop, height));
    b.view(page, ROOT, View::Node(Box::new(low)));
    let text = print::program(&optimized(b.finish()));
    assert!(text.contains(OPEN), "{text}");
}

/// How many themes a program for Linux has, and where those for more contrast begin. It has two, and only the first one is the theme of the app.
/// `color.line` is made from `look.high_contrast` in both, through a function, and `color.text` only in the second one, or in both if `in_text` says so.
fn contrast_of(in_text: bool, shown: impl Fn(&[TokenId; 3]) -> Expr) -> (usize, Option<u32>) {
    let mut b = Builder::new();
    let names = [
        ("look.high_contrast", T::BOOL),
        ("color.text", T::COLOR),
        ("color.line", T::COLOR),
    ];
    let tokens = names.map(|(name, ty)| {
        b.program.tokens.push(Token {
            name: name.into(),
            ty,
            derived: None,
        })
    });
    let strong = b.func("strong", &[], T::COLOR, |_| {
        let more = make(ExprKind::Token(tokens[0]), T::BOOL);
        if_else(more, color(0x0000_00ff), color(0x7777_77ff))
    });
    for (name, is_strong) in [("Plain", in_text), ("Other", true)] {
        let mut made = || b.code(|f| f.call(strong, vec![])).expr;
        let line = made();
        let text = if is_strong {
            made()
        } else {
            color(0x1111_11ff)
        };
        b.program.themes.push(Theme {
            name: name.into(),
            values: IndexVec::from_iter([boolean(false), text, line]),
            spans: IndexVec::from_iter([Span::default(); 3]),
            span: Span::default(),
        });
    }
    let page = b.component("Page");
    b.view(page, ROOT, show(shown(&tokens)));
    b.program.app = Some(App {
        contrast_themes: Some(0),
        ..app(page, vec![])
    });
    let wanted = MonoOptions {
        target: Some(Symbol::new("linux")),
        ..MonoOptions::app()
    };
    let program = optimized_for(b.finish(), &wanted);
    (program.themes.len(), program.contrast_themes())
}

#[test]
fn themes_for_more_contrast_are_only_there_if_something_reads_it() {
    let nothing = |_: &[TokenId; 3]| string("Hi");
    assert_eq!(contrast_of(false, nothing), (2, None));
    // Texts have the color of the theme, whether the program names it or not.
    assert_eq!(contrast_of(true, nothing), (4, Some(2)));
    let line = |tokens: &[TokenId; 3]| {
        let line = make(ExprKind::Token(tokens[2]), T::COLOR);
        if_else(eq(line, color(0x0000_00ff)), string("a"), string("b"))
    };
    assert_eq!(contrast_of(false, line), (4, Some(2)));
    let itself = |tokens: &[TokenId; 3]| {
        let more = make(ExprKind::Token(tokens[0]), T::BOOL);
        if_else(more, string("a"), string("b"))
    };
    assert_eq!(contrast_of(false, itself), (4, Some(2)));
}
