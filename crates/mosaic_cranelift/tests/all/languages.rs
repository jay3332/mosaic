//! Arguments for functions about languages. Random texts would say little about them.

use mosaic_ir::{Const, Expr, ExprKind, Func, Local, Program, Ty};

use crate::common::show::Rng;

/// The languages of every program here.
pub const LANGUAGES: [&str; 12] = [
    "en", "de", "fr", "pl", "pt-PT", "ru", "ar", "fa", "hi", "ja", "zh-Hant", "my",
];

/// What fits a parameter with this name.
fn known(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "tag" => &[
            "en",
            "en-GB",
            "de-CH",
            "fr-CA",
            "pl",
            "pt-PT",
            "ru",
            "ar-EG",
            "fa",
            "hi",
            "ja",
            "zh-Hant-HK",
            "my",
            "en-US-u-hc-h23",
            "de-u-fw-sun",
            "es-MX",
            "no language",
        ],
        "number" => &[
            "0",
            "1",
            "2",
            "21",
            "1234.5",
            "-1234567.891",
            "0.07",
            "123456789012",
            "Infinity",
        ],
        "part" => &["0", "0.5", "-0.123", "12.3456"],
        "currency" => &["EUR", "USD", "JPY", "KWD", "XXX"],
        "unit" => &["km", "MB", "celsius", "km/h", "no unit"],
        "text" => &["1,234.5", "1.234,5", "1 234,5", "-12", "١٢٣", "12a", ""],
        _ => return None,
    })
}

fn is_locale(program: &Program, l: &Local) -> bool {
    matches!(program.types.get(l.ty), Ty::Struct(id, _) if program.structs[*id].name == "Locale")
}

/// Whether a function gets a locale.
pub fn is_about(program: &Program, f: &Func) -> bool {
    let mut params = f.locals.iter().take(f.params as usize);
    params.any(|l| l.name == "tag" || is_locale(program, l))
}

/// An argument for such a function, if any would do too little.
pub fn argument(rng: &mut Rng, program: &Program, l: &Local) -> Option<Expr> {
    let mut pick = |name| {
        let text = *rng.pick(known(name)?);
        Some(Expr::new(
            ExprKind::Const(Const::Str(text.into())),
            mosaic_ir::TypeTable::STR,
            l.span,
        ))
    };
    if is_locale(program, l) {
        return Some(Expr::new(
            ExprKind::Struct(vec![pick("tag")?]),
            l.ty,
            l.span,
        ));
    }
    match program.types.get(l.ty) {
        Ty::Str => pick(l.name.as_str()),
        _ => None,
    }
}
