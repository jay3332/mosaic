//! Values of tokens in a theme, and generic code before it has been copied for its types.

use mosaic_base::Span;
use mosaic_ir::builder::*;
use mosaic_ir::opt::evaluate::{Evaluator, Outcome};
use mosaic_ir::*;

type T = TypeTable;

fn token(id: TokenId, ty: TyId) -> Expr {
    make(ExprKind::Token(id), ty)
}

fn declare(b: &mut Builder, name: &str, ty: TyId) -> TokenId {
    b.program.tokens.push(Token {
        name: name.into(),
        ty,
        derived: None,
    })
}

fn shown(program: &Program, found: (Outcome, Option<Expr>)) -> String {
    match found {
        (Outcome::Done, Some(value)) => print::expr(program, None, &Default::default(), &value),
        (outcome, _) => format!("{outcome:?}"),
    }
}

#[test]
fn tokens_are_made_from_others_of_their_theme() {
    let mut b = Builder::new();
    let dark = declare(&mut b, "look.dark", T::BOOL);
    let line = declare(&mut b, "color.line", T::COLOR);
    let large = declare(&mut b, "space.large", T::PX);
    let small = declare(&mut b, "space.small", T::PX);
    let round = declare(&mut b, "space.round", T::PX);
    let nothing = declare(&mut b, "space.nothing", T::PX);
    let twice = b.func("twice", &[("size", T::PX)], T::PX, |f| {
        add(f.param(0), f.param(0))
    });
    let unit = b.global("unit", px(4.0));
    let made = b.code(|f| f.call(twice, vec![token(small, T::PX)]));
    let light: Vec<Option<Expr>> = vec![
        Some(boolean(false)),
        Some(if_else(
            token(dark, T::BOOL),
            color(0xffff_ffff),
            color(0x0000_00ff),
        )),
        Some(made.expr),
        Some(make(ExprKind::Global(unit), T::PX)),
        Some(token(round, T::PX)),
        None,
    ];
    let mut night = light.clone();
    night[0] = Some(boolean(true));
    night[3] = Some(px(3.0));
    let program = b.finish();

    let mut evaluator = Evaluator::new(&program, 1000);
    let mut values = |theme: &[Option<Expr>]| evaluator.tokens(|id| theme[id.0 as usize].as_ref());
    let (light, night) = (values(&light), values(&night));
    assert_eq!(
        (light.bool(dark), night.bool(dark)),
        (Some(false), Some(true))
    );
    assert_eq!(light.color(line), Some(0x0000_00ff));
    assert_eq!(night.color(line), Some(0xffff_ffff));
    // Something else than what was asked for.
    assert_eq!((light.color(dark), light.bool(line)), (None, None));
    let written = |values, id| {
        let value = evaluator.written(values, id, Span::default());
        value.map(|e| print::expr(&program, None, &Default::default(), &e))
    };
    assert_eq!(written(&light, large).as_deref(), Some("8.0px"));
    assert_eq!(written(&night, large).as_deref(), Some("6.0px"));
    // One that needs itself, and one without a value.
    for id in [round, nothing] {
        assert_eq!(*light.outcome(id), Outcome::Unknown);
        assert_eq!(written(&light, id), None);
    }

    let sum = add(token(large, T::PX), token(small, T::PX));
    assert_eq!(shown(&program, evaluator.in_theme(&light, &sum)), "12.0px");
    assert_eq!(shown(&program, evaluator.in_theme(&night, &sum)), "9.0px");
    let unknown = add(token(large, T::PX), token(nothing, T::PX));
    let found = evaluator.in_theme(&light, &unknown);
    assert_eq!(shown(&program, found), "Unknown");
}

/// `trait Ranked { func is_before(other: Self) -> bool }` for `int` and `string`, `first<A: Ranked>(a, b)`, and
/// `first_of<A: Ranked>(a, b, c)`, which uses it.
fn ranked(b: &mut Builder) -> FuncId {
    let this = b.ty(Ty::SelfTy);
    let is_before = b.declare(
        "Ranked.is_before",
        &[("self", this), ("other", this)],
        T::BOOL,
    );
    let of = b.program.traits.push(Trait {
        name: "Ranked".into(),
        generics: vec![],
        methods: vec![is_before],
        span: Span::default(),
    });
    for ty in [T::INT, T::PX] {
        let own = b.func("is_before", &[("self", ty), ("other", ty)], T::BOOL, |f| {
            lt(f.param(0), f.param(1))
        });
        b.program.impls.push(Impl {
            of,
            args: vec![],
            generics: vec![],
            ty,
            methods: vec![own],
        });
    }
    let a = b.param(0, "A");
    let first = b.func("first", &[("a", a), ("b", a)], a, |f| {
        let kind = ExprKind::CallTrait {
            of,
            args: vec![],
            method: 0,
            self_ty: a,
            type_args: vec![],
            values: vec![f.param(0), f.param(1)],
        };
        if_else(make(kind, T::BOOL), f.param(0), f.param(1))
    });
    b.generics(first, &["A"]);
    let first_of = b.func("first_of", &[("a", a), ("b", a), ("c", a)], a, |f| {
        let call = |x, y| make(ExprKind::Call(first, vec![a], vec![x, y]), a);
        call(call(f.param(0), f.param(1)), f.param(2))
    });
    b.generics(first_of, &["A"]);
    first_of
}

#[test]
fn generic_functions_with_known_types() {
    let mut b = Builder::new();
    let first_of = ranked(&mut b);
    let program = b.finish();
    let mut evaluator = Evaluator::new(&program, 1000);
    let none = evaluator.tokens(|_| None);
    let found = |ty, values: Vec<Expr>| {
        let call = make(ExprKind::Call(first_of, vec![ty], values), ty);
        shown(&program, evaluator.in_theme(&none, &call))
    };
    assert_eq!(found(T::INT, vec![int(4), int(2), int(3)]), "2");
    assert_eq!(found(T::PX, vec![px(4.0), px(2.5), px(1.5)]), "1.5px");
    // No implementation.
    let texts = ["b", "a", "c"].map(string).to_vec();
    assert_eq!(found(T::STR, texts), "Generic");
}
