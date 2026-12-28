//! How functions, lambdas, constants, components and tests get the locale.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    builder::*,
    intrinsics::normalized,
    locale::CURRENT,
    mono::{MonoOptions, mono, mono_with},
    print,
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// A program that is being made, with a function `text(n)` that needs the locale.
struct Made {
    b: Builder,
    /// `Locale`
    ty: TyId,
    current: FuncId,
    text: FuncId,
    /// The context `locale`.
    context: ContextId,
}

impl Made {
    fn new() -> Self {
        let mut b = Builder::new();
        let id = b.strukt("Locale", &[], &[("tag", T::STR)]);
        let ty = b.struct_ty(id);
        let current = b.intrinsic("Locale.current", &[], ty);
        let written = b.intrinsic("number_text", &[("n", T::INT), ("tag", T::STR)], T::STR);
        let text = b.func("text", &[("n", T::INT)], T::STR, |f| {
            let tag = f.field(f.call(current, vec![]), 0);
            f.call(written, vec![f.param(0), tag])
        });
        let context = b.program.contexts.push(Context {
            name: "locale".into(),
            ty,
            default: Code::constant(make(ExprKind::Call(current, vec![], vec![]), ty)),
            span: Span::default(),
        });
        Self {
            b,
            ty,
            current,
            text,
            context,
        }
    }

    /// `Locale("de")`
    fn german(&self) -> Expr {
        make(ExprKind::Struct(vec![string("de")]), self.ty)
    }

    /// `provide locale = value { … }` in a block, and the block inside.
    fn provide(&mut self, comp: CompId, block: BlockId, value: Code) -> BlockId {
        let body = self.b.block(comp, block);
        let context = self.context;
        self.b.view(
            comp,
            block,
            View::ProvideContext {
                context,
                value,
                body,
            },
        );
        body
    }

    /// Shows the result of a function of a whole number.
    fn show(&mut self, comp: CompId, block: BlockId, func: FuncId, n: i32) {
        let value = self.b.code(|f| f.call(func, vec![int(n)]));
        let text = Attr {
            prop: PropId::Text,
            value,
        };
        let View::Node(mut shown) = node(NodeKind::Text, vec![], vec![]) else {
            unreachable!()
        };
        shown.attrs.push(text);
        self.b.view(comp, block, View::Node(shown));
    }

    /// The program after [`mono`] as text, without the numbers of functions. It must be valid, and nothing in it asks for the locale any more.
    fn done(self) -> String {
        let p = mono(self.b.finish()).unwrap();
        assert_valid(&p, Stage::Mono);
        for f in &p.funcs {
            let asks =
                matches!(&f.body, FuncBody::Intrinsic(n) if normalized(n.as_str()) == CURRENT);
            assert!(!asks);
        }
        let text = print::program(&p);
        let mut parts = text.split('#');
        let first = parts.next().unwrap_or_default().to_owned();
        parts.fold(first, |text, part| {
            text + part.trim_start_matches(|c: char| c.is_ascii_digit())
        })
    }
}

/// Checks that all of these are in the text.
#[track_caller]
fn has(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(text.contains(line), "no `{line}` in\n{text}");
    }
}

#[test]
fn functions_hand_it_on() {
    let mut m = Made::new();
    let text = m.text;
    let params = [("a", T::INT)];
    let next =
        m.b.func("next", &params, T::INT, |f| add(f.param(0), int(1)));
    // A local comes after the parameters, so it gets another number.
    let twice = m.b.func("twice", &params, T::STR, |f| {
        let (id, set) = f.bind("more", f.call(next, vec![f.param(0)]));
        block(vec![set], f.call(text, vec![f.get(id)]))
    });
    let page = m.b.component("Page");
    m.show(page, ROOT, twice, 1);
    has(
        &m.done(),
        &[
            "(a: int) -> int pure = a + 1",
            "(a: int, locale: Locale) -> string pure = {\n  let more = next(a)",
            "(more, locale)",
            "(n: int, locale: Locale) -> string pure = number_text(n, locale.tag)",
            "environment @locale: Locale of locale",
            "(1, @locale) deps {@locale}",
        ],
    );
}

/// Tools call functions by their ids, with the arguments that were written.
#[test]
fn functions_stay_as_written_for_tools() {
    let mut m = Made::new();
    let text = m.text;
    let page = m.b.func("page", &[("n", T::INT)], T::STR, |f| {
        f.call(text, vec![f.param(0)])
    });
    let comp = m.b.component("Page");
    m.show(comp, ROOT, page, 1);
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(m.b.program, &options).expect("a program that ends");
    assert_valid(&program, Stage::Mono);
    for name in ["text", "page"] {
        let mut named = program.funcs.iter().filter(|f| f.name == name);
        assert_eq!(named.next().map(|f| f.params), Some(1), "{name}");
        assert_eq!(named.next().map(|f| f.params), Some(2), "{name}");
        assert!(named.next().is_none(), "{name}");
    }
    has(
        &print::program(&program),
        &[
            "let locale = Locale(tag: \"en\")",
            "(n: int, locale: Locale) -> string pure = text",
        ],
    );
}

#[test]
fn a_program_without_it_stays_as_it_is() {
    let mut m = Made::new();
    let page = m.b.component("Page");
    let same = m.b.func("same", &[("n", T::INT)], T::STR, |_| string("a"));
    m.show(page, ROOT, same, 1);
    let text = m.done();
    assert!(!text.contains("locale"), "{text}");
}

#[test]
fn lambdas_capture_it() {
    let mut m = Made::new();
    let (text, ty) = (m.text, m.b.func_ty(&[T::INT], T::STR));
    // One that captures something else too.
    let lambda = m.b.func(
        "page.lambda",
        &[("add", T::INT), ("n", T::INT)],
        T::STR,
        |f| f.call(text, vec![add(f.param(1), f.param(0))]),
    );
    m.b.program.funcs[lambda].captures = 1;
    m.b.program.funcs[lambda].params = 1;
    let run = m.b.func("run", &[("of", ty), ("n", T::INT)], T::STR, |f| {
        f.call_value(f.param(0), vec![f.param(1)])
    });
    let page = m.b.func("page", &[("n", T::INT)], T::STR, |f| {
        let of = f.closure(lambda, vec![int(7)]);
        f.call(run, vec![of, f.param(0)])
    });
    let comp = m.b.component("Page");
    m.show(comp, ROOT, page, 1);
    has(
        &m.done(),
        &[
            "page(n: int, locale: Locale)",
            "[7, locale]",
            // What only calls a lambda doesn't need it.
            "(of: (int) -> string, n: int) -> string",
        ],
    );
}

#[test]
fn functions_can_be_values_and_be_called() {
    let mut m = Made::new();
    let (text, ty) = (m.text, m.b.func_ty(&[T::INT], T::STR));
    let page = m.b.func("page", &[("n", T::INT)], T::STR, |f| {
        let (id, set) = f.bind("of", make(ExprKind::Closure(text, vec![]), ty));
        let parts = vec![
            f.call(text, vec![f.param(0)]),
            f.call_value(f.get(id), vec![int(2)]),
        ];
        block(vec![set], make(ExprKind::Concat(parts), T::STR))
    });
    let comp = m.b.component("Page");
    m.show(comp, ROOT, page, 1);
    let shown = m.done();
    has(
        &shown,
        &[
            "let of = closure text[locale]",
            "concat(text(n, locale), of(2))",
            "fn text[locale: Locale](n: int) -> string pure = text(n, locale)",
        ],
    );
}

#[test]
fn constants_have_a_value_for_each() {
    let mut m = Made::new();
    let text = m.text;
    let first = m.b.global(
        "first",
        make(ExprKind::Call(text, vec![], vec![int(1)]), T::STR),
    );
    let plain = m.b.global("plain", string("a"));
    let page = m.b.func("page", &[("n", T::INT)], T::STR, |_| {
        let parts = [first, plain].map(|g| make(ExprKind::Global(g), T::STR));
        make(ExprKind::Concat(parts.into()), T::STR)
    });
    let comp = m.b.component("Page");
    m.show(comp, ROOT, page, 1);
    has(
        &m.done(),
        &[
            "(locale: Locale) -> string pure = text(1, locale)",
            "concat(first(locale), plain)",
            "const plain: string = \"a\"",
        ],
    );
}

#[test]
fn what_is_provided_counts_inside() {
    let mut m = Made::new();
    let text = m.text;
    let page = m.b.component("Page");
    m.show(page, ROOT, text, 1);
    let german = Code::constant(m.german());
    let inside = m.provide(page, ROOT, german);
    m.show(page, inside, text, 2);
    // One in the other, whose value reads the outer one, and a slot, which belongs to where it is written.
    let current = m.current;
    let same = m.b.code(|f| f.call(current, vec![]));
    let innermost = m.provide(page, inside, same);
    m.show(page, innermost, text, 3);
    let slot = m.b.block(page, innermost);
    m.show(page, slot, text, 4);
    let value = Code::constant(make(ExprKind::ViewBlock(slot), T::VIEW));
    let span = Span::default();
    m.b.view(page, innermost, View::Slot { value, span });
    // A component elsewhere, whose instance can be in there.
    let other = m.b.component("Other");
    m.show(other, ROOT, text, 5);
    let shown = m.done();
    has(
        &shown,
        &[
            "context locale: Locale? = none",
            "let @locale.0: Locale in 0 = Locale(tag: \"de\")",
            "let @locale.1: Locale in 1 = @locale.0 ",
            "provide locale = some(@locale.0) deps {@locale.0} => block 1",
            "provide locale = some(@locale.1) deps {@locale.0, @locale.1} => block 2",
            "text(1, @locale.4)",
            "text(2, @locale.0)",
            "text(3, @locale.1)",
            "text(4, @locale.1)",
            // Each instance has what is provided where it is, or the language that the person has.
            "computed @locale.4: Locale = match @locale.2 {\n    some(locale) => locale\n    none => @locale.3\n  }",
            "text(5, @locale.2)",
        ],
    );
}

#[test]
fn tests_run_in_the_languages_of_the_program() {
    let mut m = Made::new();
    let text = m.text;
    m.b.program.languages = vec![Symbol::new("fr"), Symbol::new("de")];
    let add = |m: &mut Made, name: &str, contexts| {
        let func = m.b.func(name, &[], T::VOID, |f| {
            let (_, set) = f.bind("shown", f.call(text, vec![int(1)]));
            steps(vec![set])
        });
        m.b.program.funcs[func].is_async = true;
        m.b.program.tests.push(Test {
            name: name.into(),
            func,
            services: vec![],
            contexts,
            span: Span::default(),
        });
    };
    add(&mut m, "own", vec![]);
    let given = (m.context, Code::constant(m.german()));
    add(&mut m, "given", vec![given]);
    has(
        &m.done(),
        &[
            "own() -> void pure = {\n  let locale = Locale(tag: \"fr\")",
            "given() -> void pure = {\n  let locale = Locale(tag: \"de\")",
            "test \"given\" with locale = some(Locale(tag: \"de\")) given",
        ],
    );
}

/// The state of the fonts goes the same way as the locale, next to it. Nobody provides it, so tests and constants have the first one.
#[test]
fn fonts_are_handed_on_too() {
    let mut m = Made::new();
    let fonts = m.b.intrinsic("fonts_now", &[], T::INT);
    let params = [("text", T::STR), ("fonts", T::INT)];
    let size = m.b.intrinsic("text_size", &params, T::INT);
    let measure = m.b.func("measure", &[("n", T::INT)], T::INT, |f| {
        f.call(size, vec![string("a"), f.call(fonts, vec![])])
    });
    let (text, current) = (m.text, m.current);
    let both = m.b.func("both", &[("n", T::INT)], T::STR, |f| {
        f.call(text, vec![f.call(measure, vec![f.param(0)])])
    });
    let sized = make(ExprKind::Call(measure, vec![], vec![int(1)]), T::INT);
    let first = m.b.global("first", sized);
    let page = m.b.component("Page");
    m.show(page, ROOT, both, 1);
    let same = m.b.code(|f| f.call(current, vec![]));
    let inside = m.provide(page, ROOT, same);
    m.show(page, inside, both, 2);
    let func = m.b.func("a test", &[], T::VOID, |f| {
        let read = make(ExprKind::Global(first), T::INT);
        let sum = add(f.call(measure, vec![int(1)]), read);
        let (_, set) = f.bind("size", sum);
        steps(vec![set])
    });
    m.b.program.funcs[func].is_async = true;
    m.b.program.tests.push(Test {
        name: "a test".into(),
        func,
        services: vec![],
        contexts: vec![],
        span: Span::default(),
    });
    has(
        &m.done(),
        &[
            "(n: int, fonts: int) -> int pure = text_size(\"a\", fonts)",
            "(n: int, locale: Locale, fonts: int) -> string pure = text(measure(n, fonts), locale)",
            "environment @fonts: int of fonts",
            "(1, @locale.3, @fonts)",
            "(2, @locale.0, @fonts)",
            "(fonts: int) -> int pure = measure(1, fonts)",
            "let fonts = 0",
        ],
    );
}

/// Texts for cases that a program never makes are none of its words, unless they can come from elsewhere.
#[test]
fn words_are_those_that_can_be_reached() {
    let made = |decodes: bool| {
        let mut b = Builder::new();
        let id = b.enumeration("Measure", &[], &[("km", &[]), ("mi", &[]), ("kg", &[])]);
        let ty = b.enum_ty(id);
        let case = |i| Pattern::Variant(i, vec![]);
        let key = b.func("key", &[("m", ty)], T::STR, |f| {
            let arms = vec![
                (case(0), string("km")),
                (Pattern::Or(vec![case(1), case(2)]), string("mi or kg")),
                (Pattern::Any, string("other")),
            ];
            match_on(f.param(0), arms)
        });
        b.func("main", &[], T::STR, |f| {
            f.call(key, vec![make(ExprKind::Variant(0, vec![]), ty)])
        });
        if decodes {
            let list = b.list(ty);
            b.func("read", &[("text", T::STR)], list, |f| {
                make(ExprKind::Json(JsonOp::Decode, Box::new(f.param(0))), list)
            });
        }
        locale::words(&b.program)
    };
    assert_eq!(made(false).len(), 2);
    assert!(made(false).contains("km") && made(false).contains("other"));
    assert!(made(true).contains("mi or kg"));
}
