//! Which language of the program goes with a locale.

use mosaic_base::{Span, Symbol};
use mosaic_ir::builder::{int, make, match_on, string};
use mosaic_ir::locale::LANGUAGE_INDEX;
use mosaic_ir::{Const, Expr, ExprKind, Func, Local, LocalId, Pattern, TypeTable};
use mosaic_locale::compile::{Base, bases};

use super::numbers::{Library, made};

/// Makes a function that takes the tag of a locale, such as `de-AT-u-hc-h23`, and gives the place of its language in the list of the program.
/// Tags of the program's own language, and those that nobody has made for this program, have the place 0.
pub(super) fn language_index(library: &Library, languages: &[&str]) -> Func {
    let tag = || make(ExprKind::Local(LocalId(0)), TypeTable::STR);
    let part = |start: usize, end: usize| {
        let values = vec![tag(), int(start as i32), int(end as i32)];
        library.call("string.slice", values, TypeTable::STR)
    };
    let bases = bases(languages);
    let mut value = int(0);
    // Longer ones are asked for first: `zh-Hant` begins with `zh`.
    for same_length in bases.chunk_by(|a, b| a.base.len() == b.base.len()).rev() {
        let length = same_length[0].base.len();
        let mut arms: Vec<(Pattern, Expr)> = Vec::new();
        for base in same_length {
            let place = by_region(base, &part(length + 1, length + 3));
            if matches!(place.kind, ExprKind::Const(Const::Int(0)))
                && bases.len() == same_length.len()
            {
                continue;
            }
            let dashed = [&base.base, "-"].concat();
            arms.push((one_of([base.base.clone(), dashed]), place));
        }
        if !arms.is_empty() {
            arms.push((Pattern::Any, value));
            value = match_on(part(0, length + 1), arms);
        }
    }
    let tag = Local {
        name: Symbol::new("tag"),
        ty: TypeTable::STR,
        mutable: false,
        span: Span::default(),
    };
    made(LANGUAGE_INDEX, [tag].into_iter().collect(), value)
}

/// Two letters or digits are enough to know a region.
fn by_region(base: &Base, region: &Expr) -> Expr {
    let usual = int(base.usual as i32);
    if base.regions.is_empty() {
        return usual;
    }
    let short = |region: &String| region.chars().take(2).collect::<String>();
    let arms = base.regions.iter().map(|(index, regions)| {
        let regions = one_of(regions.iter().map(short));
        (regions, int(*index as i32))
    });
    match_on(
        region.clone(),
        arms.chain([(Pattern::Any, usual)]).collect(),
    )
}

fn one_of(texts: impl IntoIterator<Item = String>) -> Pattern {
    let text = |text: String| match string(&text).kind {
        ExprKind::Const(text) => Pattern::Const(text),
        _ => Pattern::Any,
    };
    let mut all: Vec<Pattern> = texts.into_iter().map(text).collect();
    match all.len() {
        1 => all.remove(0),
        _ => Pattern::Or(all),
    }
}
