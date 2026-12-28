//! Rules that never do anything, because their condition can't hold, because others always win or because their value is
//! `none`.
//!
//! This looks at what is written in one place: the arguments of a call, or the body of a template. That something there wins
//! over a template is what templates are for.

use std::sync::Arc;

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Attr, ExprKind, StyleCond, Ty};

use super::super::Body;
use super::conditions::{Cond, clash, follows, has_error};
use super::sheet::{Own, Sheet};
use super::style::Ranked;

/// What was written so far.
#[derive(Default)]
pub(in crate::body) struct Written {
    /// How many blocks are open. It starts when the first one opens.
    depth: usize,
    /// Which one of its block each open rule is.
    path: Vec<usize>,
    /// The conditions around the code.
    around: Vec<Around>,
    /// A condition around the code can't hold, which was reported.
    is_never: bool,
    said: Vec<Said>,
    next: usize,
}

/// A condition that stands around code.
#[derive(Clone)]
struct Around {
    /// All of them have to hold.
    parts: Arc<[Cond]>,
    at: Span,
}

/// One `set`.
struct Said {
    /// Orders everything by what wins: rules over the `set`s beside them, more specific names, and then later ones.
    strength: Vec<(usize, usize)>,
    around: Vec<Around>,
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
        let parts = self.parts(cond);
        // What is wrong with the condition was reported.
        self.written.is_never |= has_error(cond);
        if !self.written.is_never
            && let Some(why) = self.never(&parts)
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
        let parts = parts.into();
        self.written.around.push(Around { parts, at });
        outer
    }

    pub(super) fn close_rule(&mut self, outer: OpenRule) {
        self.written.path.pop();
        self.written.around.pop();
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
        for (of, attr) in ranked.since(&before.ranked) {
            if is_none(attr) {
                return self.set_to_none(attr, name, at, whole);
            }
            rank = of;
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
        let around = written.around.clone();
        written.said.push(Said {
            strength,
            around,
            keys,
            name,
            at,
            whole,
            can_be_none,
        });
    }

    /// Reports a `set` to `none`. What is weaker counts then, as it does without the `set`.
    fn set_to_none(&mut self, none: &Attr, name: Symbol, at: Span, whole: Span) {
        let mut diagnostic = gives_nothing(none, at);
        if diagnostic.fixes.is_empty() {
            let whole = self.with_separators(whole);
            diagnostic = diagnostic
                .note(format!("for `none` in some cases, write the condition where the value is given: `{name}: if … {{ none }} else {{ … }}`"))
                .fix(FixStatus::Likely, "leave it out", whole, "");
        }
        self.report(diagnostic);
    }

    /// Reports those of the [`nones`] of a call that one of its templates gives a value, and takes them out. `at` is where the
    /// template is named. A template of a theme isn't meant, because the theme may not be around the call.
    pub(super) fn none_over_template(
        &mut self,
        nones: &mut Vec<&Attr>,
        template: &Sheet,
        at: Span,
    ) {
        nones.retain(|none| {
            let gives = |a: &Attr| a.prop == none.prop && !is_none(a);
            let is_given = template.all().any(gives);
            if is_given {
                let why = format!("this gives `{}` a value, which counts", none.prop.name());
                self.report(gives_nothing(none, none.value.expr.span).label(at, why));
            }
            !is_given
        });
    }

    /// Reports each `set` that others always win over.
    fn overridden(&mut self, said: Vec<Said>) {
        for (index, one) in said.iter().enumerate() {
            let parts: Vec<&Cond> = one.around.iter().flat_map(|a| &a.parts[..]).collect();
            // The innermost conditions are the ones that differ.
            let holds_too = |by: &Said| {
                let mut around = by.around.iter().rev();
                around.all(|cond| cond.parts.iter().all(|part| follows(&parts, part)))
            };
            let mut winner = None;
            let is_hidden = one.keys.iter().all(|key| {
                let found = said.iter().enumerate().find(|(other, by)| {
                    *other != index
                        && by.strength > one.strength
                        && !by.can_be_none
                        && by.keys.contains(key)
                        && holds_too(by)
                });
                winner = winner.or(found.map(|(_, by)| by));
                found.is_some()
            });
            let Some(by) = winner.filter(|_| is_hidden) else {
                continue;
            };
            let places = |said: &Said| said.around.iter().map(|a| a.at).collect::<Vec<_>>();
            let same_place = places(by) == places(one);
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
                match (by.around.is_empty(), same_place) {
                    (_, true) if by.name != one.name => "this is more specific",
                    (_, true) => "this comes later",
                    (true, _) => "this always holds and wins",
                    _ => "this holds whenever the other one does, and wins",
                },
            );
            diagnostic = if same_place {
                let whole = self.with_separators(one.whole);
                diagnostic.fix(FixStatus::Likely, "leave it out", whole, "")
            } else {
                diagnostic.note(
                    "of two rules that hold, the later one wins, so the more special one goes last",
                )
            };
            self.report(diagnostic);
        }
    }

    /// Why a condition can't hold together with those around it.
    fn never(&self, parts: &[Cond]) -> Option<Why> {
        let parts: Vec<&Cond> = parts.iter().collect();
        if clash(&parts) {
            return Some(Why { around: None });
        }
        let around = self.written.around.iter().rev().find(|outer| {
            let mut with = parts.clone();
            with.extend(&outer.parts[..]);
            clash(&with)
        });
        around.map(|outer| Why {
            around: Some(outer.at),
        })
    }

    /// A `set` with what separates it from others: the space before it, and the `;` after it, or before it if it is the
    /// last on its line.
    fn with_separators(&self, span: Span) -> Span {
        let text = &self.c.project.sources().file(span.file).text;
        let before = text[..span.start as usize].trim_end();
        let has_end = text[span.end as usize..].starts_with(';');
        let start = if has_end {
            before
        } else {
            before.strip_suffix(';').unwrap_or(before)
        };
        Span::new(span.file, start.len() as u32, span.end + u32::from(has_end))
    }
}

/// What is said about a `none` without effect. `max_lines` has another value for what was meant, so that is the fix.
fn gives_nothing(none: &Attr, at: Span) -> Diagnostic {
    let message = "this never has an effect: a value that is `none` counts as not given";
    let diagnostic = Diagnostic::warning("style.none", at, message);
    if none.prop != PropId::MaxLines {
        return diagnostic;
    }
    let title = "write `0`, which is any number of lines";
    diagnostic.fix(FixStatus::Likely, title, none.value.expr.span, "0")
}

/// The arguments whose value is a `none` that is written out.
pub(super) fn nones(arguments: &Sheet) -> Vec<&Attr> {
    let all = arguments.attrs.iter();
    all.filter(|attr| is_none(attr)).collect()
}

fn is_none(attr: &Attr) -> bool {
    matches!(attr.value.expr.kind, ExprKind::None)
}

/// What [`Body::close_rule`] goes back to.
pub(super) struct OpenRule(bool);

struct Why {
    /// Where the condition around it is that it goes against, if it isn't itself.
    around: Option<Span>,
}
