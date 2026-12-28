//! Which values a list of patterns matches: "Useful" of the chapter on expressions.

use crate::ast::*;
use crate::value::Value;

/// One way in which values of a type are made.
#[derive(Clone, Debug)]
enum Maker {
    /// A case of an enum, and the types of its parts.
    Case(usize, Vec<Type>),
    None,
    Some(Type),
    Bool(bool),
    Tuple(Vec<Type>),
    /// All numbers from this one to the next one that a pattern mentions. For `float`, numbers are
    /// doubled and those between are odd.
    Numbers(i128),
    /// NaN.
    Nan,
    Text(String),
    /// Everything that has no pattern.
    Rest,
}

impl Maker {
    fn parts(&self) -> Vec<Type> {
        match self {
            Self::Case(_, parts) | Self::Tuple(parts) => parts.clone(),
            Self::Some(ty) => vec![ty.clone()],
            _ => Vec::new(),
        }
    }
}

/// The literals and ends of ranges in a column, in order, for types where they are real numbers.
fn numbers(p: &Program, column: &[&Pat], ty: &Type) -> Vec<f64> {
    let mut all = Vec::new();
    fn add(pat: &Pat, all: &mut Vec<f64>) {
        match pat {
            Pat::Lit(e) => all.extend(real(e)),
            Pat::Range(a, b, _) => all.extend(real(a).into_iter().chain(real(b))),
            Pat::Or(pats) => pats.iter().for_each(|p| add(p, all)),
            _ => {}
        }
    }
    let _ = (p, ty);
    column.iter().for_each(|pat| add(pat, &mut all));
    all.sort_by(f64::total_cmp);
    all.dedup();
    all
}

fn real(e: &Expr) -> Option<f64> {
    match &e.kind {
        Kind::Lit(value @ (Value::Float(_) | Value::Float32(_) | Value::Dim(..)), _) => {
            Some(value.as_float() + 0.0)
        }
        _ => None,
    }
}

fn whole(e: &Expr) -> Option<i128> {
    match &e.kind {
        Kind::Lit(Value::Int(_, n), _) => Some(*n),
        Kind::Lit(Value::Char(c), _) => Some(i128::from(u32::from(*c))),
        _ => None,
    }
}

fn makers(p: &Program, column: &[&Pat], ty: &Type) -> Vec<Maker> {
    match ty {
        Type::Named(def, args) => {
            let def = &p.types[*def];
            let given: Vec<_> = def
                .params
                .iter()
                .copied()
                .zip(args.iter().cloned())
                .collect();
            match &def.shape {
                Shape::Enum(cases) => (cases.iter().enumerate())
                    .map(|(i, (_, parts))| {
                        Maker::Case(i, parts.iter().map(|f| p.filled(&f.ty, &given)).collect())
                    })
                    .collect(),
                Shape::Refined(base, ..) => makers(p, column, base),
                Shape::Struct(_) => vec![Maker::Rest],
            }
        }
        Type::Optional(inner) => vec![Maker::None, Maker::Some((**inner).clone())],
        Type::Bool => vec![Maker::Bool(true), Maker::Bool(false)],
        Type::Tuple(parts) => vec![Maker::Tuple(parts.clone())],
        Type::Int(_) | Type::Char => {
            let ranges: &[(i128, i128)] = if let Type::Int(kind) = ty {
                &[kind.range()]
            } else {
                &[(0, 0xd7ff), (0xe000, 0x10_ffff)]
            };
            let mut starts: Vec<i128> = ranges.iter().map(|r| r.0).collect();
            fn add(pat: &Pat, starts: &mut Vec<i128>) {
                match pat {
                    Pat::Lit(e) => starts.extend(whole(e).into_iter().flat_map(|n| [n, n + 1])),
                    Pat::Range(a, b, closed) => {
                        starts.extend(whole(a));
                        starts.extend(whole(b).map(|n| n + i128::from(*closed)));
                    }
                    Pat::Or(pats) => pats.iter().for_each(|p| add(p, starts)),
                    _ => {}
                }
            }
            column.iter().for_each(|pat| add(pat, &mut starts));
            starts.sort_unstable();
            starts.dedup();
            let mut all = Vec::new();
            for (i, start) in starts.iter().enumerate() {
                for (low, high) in ranges {
                    let end = starts.get(i + 1).map_or(*high, |n| n - 1).min(*high);
                    if start >= low && *start <= end {
                        all.push(Maker::Numbers(*start));
                    }
                }
            }
            all
        }
        Type::Float | Type::Float32 | Type::Dim(_) => {
            // Each number `i` stands at `2 * i + 1`, and what is between two numbers has the even
            // positions around.
            let count = numbers(p, column, ty).len() as i128;
            (0..=2 * count)
                .map(Maker::Numbers)
                .chain([Maker::Nan])
                .collect()
        }
        Type::Str => {
            let mut all = Vec::new();
            fn add(pat: &Pat, all: &mut Vec<String>) {
                match pat {
                    Pat::Lit(Expr {
                        kind: Kind::Lit(Value::Str(s), _),
                        ..
                    }) => all.push(s.to_string()),
                    Pat::Or(pats) => pats.iter().for_each(|p| add(p, all)),
                    _ => {}
                }
            }
            column.iter().for_each(|pat| add(pat, &mut all));
            all.sort();
            all.dedup();
            all.into_iter()
                .map(Maker::Text)
                .chain([Maker::Rest])
                .collect()
        }
        _ => vec![Maker::Rest],
    }
}

/// The patterns for the parts of a maker, if the pattern can match what it makes.
fn inside(pat: &Pat, maker: &Maker, reals: &[f64]) -> Option<Vec<Pat>> {
    let any = || Some(vec![Pat::Any; maker.parts().len()]);
    match (pat, maker) {
        (Pat::Any | Pat::Name(_), _) => any(),
        (Pat::None, Maker::None) => Some(Vec::new()),
        (Pat::None, _) => None,
        (_, Maker::None) => None,
        (_, Maker::Some(_)) => Some(vec![pat.clone()]),
        (Pat::Case(_, case, parts), Maker::Case(of, _)) => {
            if case != of {
                return None;
            }
            parts.clone().map_or_else(any, Some)
        }
        (Pat::Tuple(parts), Maker::Tuple(_)) => Some(parts.clone()),
        (Pat::Lit(e), Maker::Bool(b)) => {
            (matches!(&e.kind, Kind::Lit(Value::Bool(x), _) if x == b)).then(Vec::new)
        }
        (Pat::Lit(e), Maker::Text(t)) => {
            (matches!(&e.kind, Kind::Lit(Value::Str(x), _) if **x == **t)).then(Vec::new)
        }
        (Pat::Lit(e), Maker::Numbers(low)) => {
            let at = |x: f64| 2 * reals.iter().position(|r| *r == x).map_or(-1, |i| i as i128) + 1;
            (whole(e).or_else(|| real(e).map(at)) == Some(*low)).then(Vec::new)
        }
        (Pat::Range(a, b, closed), Maker::Numbers(low)) => {
            let at = |x: f64| 2 * reals.iter().position(|r| *r == x).map_or(-1, |i| i as i128) + 1;
            let a = whole(a).or_else(|| real(a).map(at))?;
            let b = whole(b).or_else(|| real(b).map(at))?;
            (a <= *low && (*low < b || *closed && *low == b)).then(Vec::new)
        }
        _ => None,
    }
}

/// Whether some value matches a row of patterns and none of the rows before it.
fn useful(p: &Program, rows: &[Vec<Pat>], row: &[Pat], types: &[Type]) -> bool {
    let Some((first, rest)) = row.split_first() else {
        return rows.is_empty();
    };
    if let Pat::Or(all) = first {
        return all.iter().any(|one| {
            let mut row = vec![one.clone()];
            row.extend_from_slice(rest);
            useful(p, rows, &row, types)
        });
    }
    let mut open = Vec::new();
    for row in rows {
        fn alternatives(pat: &Pat, rest: &[Pat], open: &mut Vec<Vec<Pat>>) {
            if let Pat::Or(all) = pat {
                all.iter().for_each(|one| alternatives(one, rest, open));
            } else {
                open.push(
                    std::iter::once(pat.clone())
                        .chain(rest.iter().cloned())
                        .collect(),
                );
            }
        }
        alternatives(&row[0], &row[1..], &mut open);
    }
    let mut column: Vec<&Pat> = open.iter().map(|row| &row[0]).collect();
    column.push(first);
    let mut base = &types[0];
    while let Type::Named(def, _) = base
        && let Shape::Refined(of, ..) = &p.types[*def].shape
    {
        base = of;
    }
    let reals = numbers(p, &column, base);
    makers(p, &column, base).iter().any(|maker| {
        let Some(mut inner) = inside(first, maker, &reals) else {
            return false;
        };
        inner.extend_from_slice(rest);
        let rows: Vec<Vec<Pat>> = (open.iter())
            .filter_map(|row| {
                let mut inner = inside(&row[0], maker, &reals)?;
                inner.extend_from_slice(&row[1..]);
                Some(inner)
            })
            .collect();
        let mut inner_types = maker.parts();
        inner_types.extend_from_slice(&types[1..]);
        useful(p, &rows, &inner, &inner_types)
    })
}

/// The alternatives of patterns, each on its own.
fn alternatives(pats: &[Pat]) -> Vec<&Pat> {
    pats.iter()
        .flat_map(|pat| {
            if let Pat::Or(all) = pat {
                alternatives(all)
            } else {
                vec![pat]
            }
        })
        .collect()
}

/// Whether a pattern matches a value that none of the patterns before it matches. In each
/// alternative, too.
pub fn is_reached(p: &Program, before: &[Pat], pat: &Pat, ty: &Type) -> bool {
    let mut before = alternatives(before);
    alternatives(std::slice::from_ref(pat))
        .into_iter()
        .all(|one| {
            let is = is_new(p, &before, one, ty);
            before.push(one);
            is
        })
}

/// As [`useful`], for patterns that open an optional first, as those of arms do.
fn is_new(p: &Program, before: &[&Pat], pat: &Pat, ty: &Type) -> bool {
    let Type::Optional(inner) = ty else {
        let rows: Vec<Vec<Pat>> = before.iter().map(|pat| vec![(*pat).clone()]).collect();
        return useful(
            p,
            &rows,
            std::slice::from_ref(pat),
            std::slice::from_ref(ty),
        );
    };
    let has_none = |pat: &Pat| matches!(pat, Pat::Any | Pat::None);
    if has_none(pat) && !before.iter().any(|pat| has_none(pat)) {
        return true;
    }
    let rows: Vec<Vec<Pat>> = before
        .iter()
        .filter(|pat| !matches!(pat, Pat::None))
        .map(|pat| vec![(*pat).clone()])
        .collect();
    !matches!(pat, Pat::None)
        && useful(
            p,
            &rows,
            std::slice::from_ref(pat),
            std::slice::from_ref(inner),
        )
}

/// Whether the patterns match every value of a type.
pub fn is_complete(p: &Program, pats: &[Pat], ty: &Type) -> bool {
    !is_reached(p, pats, &Pat::Any, ty)
}
