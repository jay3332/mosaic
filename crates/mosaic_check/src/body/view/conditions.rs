//! What is known about conditions of rules by looking at them: which ones follow from others, and which can't hold together.

use std::sync::Arc;

use mosaic_abi::Interaction;
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Code, ExprKind, StyleCond, UnaryOp, print};

use super::super::Body;
use super::sheet::alone;

/// A condition in a form that is quick to compare.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Cond {
    Interaction(Interaction),
    Dark,
    ReducedMotion,
    CanHover,
    /// The width is at least the first and below the second.
    Width(Size, Range),
    /// Any other code, as it is printed.
    Code(Arc<str>),
    /// What never holds.
    Never,
    Not(Box<Cond>),
    All(Vec<Cond>),
    Any(Vec<Cond>),
}

/// Whose width a condition is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Size {
    Own,
    Window,
}

/// From, and below. `None` is no limit.
type Range = (Option<f64>, Option<f64>);

impl Body<'_, '_> {
    /// The parts of a condition that all have to hold.
    pub(super) fn parts(&self, cond: &StyleCond) -> Vec<Cond> {
        let mut parts = Vec::new();
        flat(self.compact(cond), &mut parts);
        parts
    }

    /// A condition in the form for comparing.
    fn compact(&self, cond: &StyleCond) -> Cond {
        let all = |parts: &[StyleCond]| parts.iter().map(|part| self.compact(part)).collect();
        match cond {
            StyleCond::Interaction(what) => Cond::Interaction(*what),
            StyleCond::Dark => Cond::Dark,
            StyleCond::ReducedMotion => Cond::ReducedMotion,
            StyleCond::CanHover => Cond::CanHover,
            StyleCond::SelfWidth(from, below) => Cond::Width(Size::Own, (*from, *below)),
            StyleCond::WindowWidth(from, below) => Cond::Width(Size::Window, (*from, *below)),
            StyleCond::Code(code) => self.compact_code(code),
            StyleCond::Not(inner) => not(self.compact(inner)),
            StyleCond::All(parts) => Cond::All(all(parts)),
            StyleCond::Any(parts) => Cond::Any(all(parts)),
        }
    }

    fn compact_code(&self, code: &Code) -> Cond {
        // Each part gets locals of its own, so that equal ones look the same wherever they stand.
        let part = |e: &mosaic_ir::Expr| self.compact_code(&alone(&code.locals, e.clone()));
        match &code.expr.kind {
            _ if super::fit::truth(&code.expr) == Some(false) => Cond::Never,
            ExprKind::And(a, b) => Cond::All(vec![part(a), part(b)]),
            ExprKind::Unary(UnaryOp::Not, inner) => not(part(inner)),
            _ => {
                let comp = self.inside.map(|(comp, _)| comp);
                let shown = print::expr(&self.c.program, comp, &code.locals, &code.expr);
                Cond::Code(shown.into())
            }
        }
    }
}

fn not(cond: Cond) -> Cond {
    match cond {
        Cond::Width(of, (Some(from), None)) => Cond::Width(of, (None, Some(from))),
        Cond::Width(of, (None, Some(below))) => Cond::Width(of, (Some(below), None)),
        Cond::Not(inner) => *inner,
        cond => Cond::Not(Box::new(cond)),
    }
}

/// Whether something in a condition was reported.
pub(super) fn has_error(cond: &StyleCond) -> bool {
    match cond {
        StyleCond::Not(inner) => has_error(inner),
        StyleCond::All(parts) | StyleCond::Any(parts) => parts.iter().any(has_error),
        StyleCond::Code(code) => {
            let mut has_error = false;
            each_expr(&code.expr, &mut |e| {
                has_error |= matches!(e.kind, ExprKind::Error)
            });
            has_error
        }
        _ => false,
    }
}

/// The parts that all have to hold.
fn flat(cond: Cond, out: &mut Vec<Cond>) {
    match cond {
        Cond::All(parts) => parts.into_iter().for_each(|part| flat(part, out)),
        cond => out.push(cond),
    }
}

/// Whether a condition holds whenever all of some others do.
pub(super) fn follows(all: &[&Cond], one: &Cond) -> bool {
    if all.contains(&one) {
        return true;
    }
    match one {
        Cond::All(parts) => parts.iter().all(|part| follows(all, part)),
        Cond::Any(parts) => parts.iter().any(|part| follows(all, part)),
        Cond::Width(of, wanted) => inside(together(all, *of), *wanted),
        _ => false,
    }
}

/// Whether conditions can't hold at the same time.
pub(super) fn clash(all: &[&Cond]) -> bool {
    let is_empty = |of| matches!(together(all, of), (Some(from), Some(below)) if from >= below);
    is_empty(Size::Own)
        || is_empty(Size::Window)
        || all.iter().enumerate().any(|(index, cond)| match cond {
            Cond::Any(parts) => {
                // Without itself, or this would never end.
                let mut others = all.to_vec();
                others.remove(index);
                parts.iter().all(|part| {
                    let mut own = Vec::new();
                    flat(part.clone(), &mut own);
                    let mut with = others.clone();
                    with.extend(&own);
                    clash(&with)
                })
            }
            Cond::Not(inner) => follows(all, inner),
            Cond::Never => true,
            _ => false,
        })
}

/// The widths for which all conditions about them hold.
fn together(all: &[&Cond], of: Size) -> Range {
    let ranges = all.iter().filter_map(|cond| match cond {
        Cond::Width(about, range) if *about == of => Some(*range),
        _ => None,
    });
    ranges.fold((None, None), |(from, below), (more, less)| {
        let both = |a: Option<f64>, b: Option<f64>, pick: fn(f64, f64) -> f64| match (a, b) {
            (Some(a), Some(b)) => Some(pick(a, b)),
            (a, b) => a.or(b),
        };
        (both(from, more, f64::max), both(below, less, f64::min))
    })
}

fn inside(range: Range, wanted: Range) -> bool {
    let from = wanted
        .0
        .is_none_or(|wanted| range.0.is_some_and(|from| from >= wanted));
    let below = wanted
        .1
        .is_none_or(|wanted| range.1.is_some_and(|below| below <= wanted));
    from && below
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(from: f64) -> Cond {
        Cond::Width(Size::Own, (Some(from), None))
    }

    fn code(text: &str) -> Cond {
        Cond::Code(text.into())
    }

    #[test]
    fn a_wider_one_follows() {
        assert!(follows(&[&wide(600.0)], &wide(400.0)));
        assert!(!follows(&[&wide(400.0)], &wide(600.0)));
        assert!(!follows(
            &[&wide(600.0)],
            &Cond::Width(Size::Window, (Some(400.0), None))
        ));
        let either = Cond::Any(vec![Cond::Dark, wide(400.0)]);
        assert!(follows(&[&wide(600.0)], &either));
    }

    #[test]
    fn what_goes_against_itself() {
        assert!(clash(&[&wide(600.0), &not(wide(400.0))]));
        assert!(!clash(&[&wide(400.0), &not(wide(600.0))]));
        assert!(clash(&[&code("a"), &not(code("a"))]));
        assert!(clash(&[&Cond::Never]));
        // Neither of the two is left.
        let either = Cond::Any(vec![code("a"), code("b")]);
        assert!(clash(&[&either, &not(code("a")), &not(code("b"))]));
        assert!(!clash(&[&either, &not(code("a"))]));
    }
}
