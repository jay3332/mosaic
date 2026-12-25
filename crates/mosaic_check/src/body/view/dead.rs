//! Rules that never do anything, because their condition can't hold or because others always win.
//!
//! This looks at what is written in one place: the arguments of a call, or the body of a template. That something there wins
//! over a template is what templates are for.

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Const, ExprKind, StyleCond, Ty, UnaryOp, print};

use super::super::Body;
use super::sheet::{Own, alone};
use super::style::Ranked;

/// What was written so far.
#[derive(Default)]
pub(in crate::body) struct Written {
    /// How many blocks are open. It starts when the first one opens.
    depth: usize,
    /// Which one of its block each open rule is.
    path: Vec<usize>,
    /// The conditions around the code, each with its place.
    conds: Vec<(StyleCond, Span)>,
    /// A condition around the code can't hold, which was reported.
    is_never: bool,
    said: Vec<Said>,
    next: usize,
}

/// One `set`.
struct Said {
    /// Orders everything by what wins: rules over the `set`s beside them, more specific names, and then later ones.
    strength: Vec<(usize, usize)>,
    conds: Vec<(StyleCond, Span)>,
    keys: Vec<Key>,
    name: Symbol,
    at: Span,
    /// All of it, with its value.
    whole: Span,
    /// Where its value is `none`, others still count.
    can_be_none: bool,
}

/// What a `set` changes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Node(PropId),
    Own(usize),
}

/// How much was said before a `set`.
pub(super) struct Before {
    ranked: [usize; super::style::RANKS],
    own: usize,
}

impl Before {
    pub fn of(ranked: &Ranked, own: &[Own]) -> Self {
        Self {
            ranked: ranked.counts(),
            own: own.len(),
        }
    }
}

/// The first number of a [`Said::strength`] step.
const SETS: usize = 0;
const RULES: usize = 1;

impl Body<'_, '_> {
    /// Rules follow that are looked at together.
    pub(super) fn open_rules(&mut self) {
        self.written.depth += 1;
    }

    /// All were looked at.
    pub(super) fn close_rules(&mut self) {
        self.written.depth -= 1;
        if self.written.depth == 0 {
            let said = std::mem::take(&mut self.written).said;
            self.overridden(said);
        }
    }

    /// The code after this belongs to a rule.
    pub(super) fn open_rule(&mut self, cond: &StyleCond, at: Span) -> OpenRule {
        self.written.next += 1;
        self.written.path.push(self.written.next);
        let outer = OpenRule(self.written.is_never);
        // What is wrong with the condition was reported.
        self.written.is_never |= has_error(cond);
        if !self.written.is_never
            && let Some(why) = self.never(cond)
        {
            let mut diagnostic = Diagnostic::warning(
                "style.never",
                at,
                "this rule can never apply, because its condition can't hold",
            );
            if let Some(around) = why.around {
                diagnostic = diagnostic.label(around, "this has to hold too");
            }
            self.report(diagnostic);
            self.written.is_never = true;
        }
        self.written.conds.push((cond.clone(), at));
        outer
    }

    pub(super) fn close_rule(&mut self, outer: OpenRule) {
        self.written.path.pop();
        self.written.conds.pop();
        self.written.is_never = outer.0;
    }

    /// Notes what a `set` added.
    pub(super) fn wrote_style(
        &mut self,
        (name, at, whole): (Symbol, Span, Span),
        before: &Before,
        ranked: &Ranked,
        own: &[Own],
    ) {
        if self.written.is_never {
            return;
        }
        let mut keys = Vec::new();
        let mut rank = 0;
        let mut can_be_none = false;
        for (at, attr) in ranked.since(&before.ranked) {
            rank = at;
            keys.push(Key::Node(attr.prop));
            can_be_none |= matches!(self.c.kind(attr.value.expr.ty), Ty::Optional(_));
        }
        keys.extend(own[before.own..].iter().map(|own| Key::Own(own.prop)));
        if keys.is_empty() {
            return;
        }
        let written = &mut self.written;
        written.next += 1;
        let mut strength: Vec<(usize, usize)> =
            written.path.iter().map(|rule| (RULES, *rule)).collect();
        strength.push((SETS, rank));
        strength.push((SETS, written.next));
        let conds = written.conds.clone();
        written.said.push(Said {
            strength,
            conds,
            keys,
            name,
            at,
            whole,
            can_be_none,
        });
    }

    /// Reports each `set` that others always win over.
    fn overridden(&mut self, said: Vec<Said>) {
        for (index, one) in said.iter().enumerate() {
            let mut winner = None;
            let is_hidden = one.keys.iter().all(|key| {
                let found = said.iter().enumerate().find(|(other, by)| {
                    *other != index
                        && by.strength > one.strength
                        && !by.can_be_none
                        && by.keys.contains(key)
                        && by
                            .conds
                            .iter()
                            .all(|(cond, _)| self.implies(&one.conds, cond))
                });
                winner = winner.or(found.map(|(_, by)| by));
                found.is_some()
            });
            let Some(by) = winner.filter(|_| is_hidden) else {
                continue;
            };
            let same_place = by.conds.len() == one.conds.len()
                && by.conds.iter().zip(&one.conds).all(|(a, b)| a.1 == b.1);
            let mut diagnostic = Diagnostic::warning(
                "style.overridden",
                one.at,
                format!(
                    "this never has an effect: `{}` is always set again",
                    one.name
                ),
            );
            diagnostic = diagnostic.label(
                by.at,
                match (by.conds.is_empty(), same_place) {
                    (_, true) if by.name != one.name => "this is more specific",
                    (_, true) => "this comes later",
                    (true, _) => "this always holds and wins",
                    _ => "this holds whenever the other one does, and wins",
                },
            );
            diagnostic = if same_place {
                let whole = self.with_space_before(one.whole);
                diagnostic.fix(FixStatus::Likely, "leave it out", whole, "")
            } else {
                diagnostic.note(
                    "of two rules that hold, the later one wins, so the more special one goes last",
                )
            };
            self.report(diagnostic);
        }
    }

    /// Whether a condition always holds when all of some others do.
    fn implies(&self, all: &[(StyleCond, Span)], one: &StyleCond) -> bool {
        let mut parts = Vec::new();
        for (cond, _) in all {
            flat(cond, &mut parts);
        }
        self.follows(&parts, one)
    }

    fn follows(&self, all: &[StyleCond], one: &StyleCond) -> bool {
        if all.iter().any(|cond| self.same(cond, one)) {
            return true;
        }
        match one {
            StyleCond::All(parts) => parts.iter().all(|part| self.follows(all, part)),
            StyleCond::Any(parts) => parts.iter().any(|part| self.follows(all, part)),
            _ => match range(one) {
                Some((of, wanted)) => inside(together(all, of), wanted),
                None => false,
            },
        }
    }

    /// Why a condition can't hold together with those around it.
    fn never(&self, cond: &StyleCond) -> Option<Why> {
        let mut parts = Vec::new();
        flat(cond, &mut parts);
        if self.clash(&parts) {
            return Some(Why { around: None });
        }
        let around = self.written.conds.iter().rev().find(|(outer, _)| {
            let mut with = parts.clone();
            flat(outer, &mut with);
            self.clash(&with)
        });
        around.map(|(_, at)| Why { around: Some(*at) })
    }

    /// Whether conditions can't hold at the same time.
    fn clash(&self, all: &[StyleCond]) -> bool {
        let is_empty = |of| matches!(together(all, of), (Some(from), Some(below)) if from >= below);
        is_empty(Size::Own)
            || is_empty(Size::Window)
            || all.iter().any(|cond| match cond {
                StyleCond::Any(parts) => {
                    // Without itself, or this would never end.
                    let others = all.iter().filter(|other| !std::ptr::eq(*other, cond));
                    let others: Vec<StyleCond> = others.cloned().collect();
                    parts.iter().all(|part| {
                        let mut with = others.clone();
                        flat(part, &mut with);
                        self.clash(&with)
                    })
                }
                StyleCond::Not(inner) => self.follows(all, inner),
                StyleCond::Code(code) => match &code.expr.kind {
                    ExprKind::Const(Const::Bool(holds)) => !holds,
                    ExprKind::Unary(UnaryOp::Not, inner) => {
                        let inner = alone(&code.locals, (**inner).clone());
                        let inner = StyleCond::Code(inner);
                        all.iter().any(|cond| self.same(cond, &inner))
                    }
                    _ => super::fit::truth(&code.expr) == Some(false),
                },
                _ => false,
            })
    }

    fn same(&self, a: &StyleCond, b: &StyleCond) -> bool {
        let all = |xs: &[StyleCond], ys: &[StyleCond]| {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.same(x, y))
        };
        match (a, b) {
            (StyleCond::Interaction(a), StyleCond::Interaction(b)) => a == b,
            (StyleCond::Dark, StyleCond::Dark)
            | (StyleCond::ReducedMotion, StyleCond::ReducedMotion) => true,
            (StyleCond::SelfWidth(a, x), StyleCond::SelfWidth(b, y))
            | (StyleCond::WindowWidth(a, x), StyleCond::WindowWidth(b, y)) => a == b && x == y,
            (StyleCond::Code(a), StyleCond::Code(b)) => {
                let shown = |code: &mosaic_ir::Code| {
                    let comp = self.inside.map(|(comp, _)| comp);
                    print::expr(&self.c.program, comp, &code.locals, &code.expr)
                };
                shown(a) == shown(b)
            }
            (StyleCond::Not(a), StyleCond::Not(b)) => self.same(a, b),
            (StyleCond::All(a), StyleCond::All(b)) | (StyleCond::Any(a), StyleCond::Any(b)) => {
                all(a, b)
            }
            _ => false,
        }
    }

    /// A place with the space that separates it from what stands before.
    fn with_space_before(&self, span: Span) -> Span {
        let text = &self.c.project.sources().file(span.file).text;
        let before = &text[..span.start as usize];
        let start = before.trim_end().len() as u32;
        Span::new(span.file, start, span.end)
    }
}

/// What [`Body::close_rule`] goes back to.
pub(super) struct OpenRule(bool);

struct Why {
    /// Where the condition around it is that it goes against, if it isn't itself.
    around: Option<Span>,
}

fn has_error(cond: &StyleCond) -> bool {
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
fn flat(cond: &StyleCond, out: &mut Vec<StyleCond>) {
    match cond {
        StyleCond::All(parts) => parts.iter().for_each(|part| flat(part, out)),
        StyleCond::Code(code) => match &code.expr.kind {
            ExprKind::And(a, b) => {
                for part in [a, b] {
                    flat(&StyleCond::Code(alone(&code.locals, (**part).clone())), out);
                }
            }
            _ => out.push(cond.clone()),
        },
        _ => out.push(cond.clone()),
    }
}

// Sizes

/// Whose width a condition is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Own,
    Window,
}

/// From, and below. `None` is no limit.
type Range = (Option<f64>, Option<f64>);

fn range(cond: &StyleCond) -> Option<(Size, Range)> {
    match cond {
        StyleCond::SelfWidth(from, below) => Some((Size::Own, (*from, *below))),
        StyleCond::WindowWidth(from, below) => Some((Size::Window, (*from, *below))),
        StyleCond::Not(inner) => match range(inner)? {
            (of, (Some(from), None)) => Some((of, (None, Some(from)))),
            (of, (None, Some(below))) => Some((of, (Some(below), None))),
            _ => None,
        },
        _ => None,
    }
}

/// The widths for which all conditions about them hold.
fn together(all: &[StyleCond], of: Size) -> Range {
    let ranges = all.iter().filter_map(range);
    let ranges = ranges.filter(|(about, _)| *about == of);
    ranges.fold((None, None), |(from, below), (_, (more, less))| {
        let from = match (from, more) {
            (Some(a), Some(b)) => Some(f64::max(a, b)),
            (a, b) => a.or(b),
        };
        let below = match (below, less) {
            (Some(a), Some(b)) => Some(f64::min(a, b)),
            (a, b) => a.or(b),
        };
        (from, below)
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
