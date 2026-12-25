//! The strings of a program, and what stands in them.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Span, Symbol};
use mosaic_ir::{Code, Const, Conversion, Expr, ExprKind, Node, Ty, TyId, View};
use mosaic_locale::files::Shown;
use mosaic_syntax::ast::StrPart;

use super::flow::{Flow, Found, Hole, Piece, Role, To};
use super::mark::Mark;
use super::numbers::number_in;

impl<'c, 'a> Flow<'c, 'a> {
    /// Whether a string is the same in every language.
    pub fn is_raw(&self, span: Span) -> bool {
        let mut all = self.c.notes.raw.iter();
        all.any(|raw| raw.file == span.file && raw.start <= span.start && span.end <= raw.end)
    }

    /// `"Delete " + name`
    pub fn sum(&mut self, span: Span, values: &'c [Expr], to: &To) {
        let mut strings: Vec<Span> = Vec::new();
        for value in values {
            let is_literal = matches!(&value.kind, ExprKind::Const(Const::Str(text))
                if text.as_str().chars().any(char::is_alphabetic));
            if is_literal && !self.is_raw(value.span) && !strings.contains(&value.span) {
                strings.push(value.span);
            } else {
                self.give(value, &To::default());
            }
        }
        if to.mark == Mark::Words && !strings.is_empty() {
            self.pieces.insert(span, strings);
        }
    }

    pub fn string(&mut self, e: &'c Expr, to: &To) {
        let written = self.c.notes.strings.get(&e.span).copied();
        if let (None, ExprKind::Concat(values)) = (written, &e.kind) {
            return self.sum(e.span, values, to);
        }
        let wanted = if written.is_none() || self.is_raw(e.span) {
            To::default()
        } else {
            To {
                role: Role::Hole(e.span),
                cases: None,
                ..to.clone()
            }
        };
        let parts = self.pieces_of(e, written.unwrap_or_default(), &wanted);
        if wanted.role == Role::Nothing {
            return;
        }
        if to.mark == Mark::Words {
            self.add(e.span, parts, to);
        } else if has_letters(&parts)
            && let Some(place) = to.place
        {
            let all = self.plain.entry(place).or_default();
            if !all.contains(&e.span) {
                all.push(e.span);
            }
        }
    }

    /// The parts of a string. What is in its holes is `wanted` to go somewhere.
    fn pieces_of(&mut self, e: &'c Expr, written: &'a [StrPart], wanted: &To) -> Vec<Piece<'a>> {
        let values = match &e.kind {
            ExprKind::Concat(values) => &values[..],
            _ => std::slice::from_ref(e),
        };
        let mut parts = Vec::with_capacity(written.len());
        for (value, part) in values.iter().zip(written) {
            parts.push(match part {
                StrPart::Text(text) => Piece::Text(text),
                StrPart::Expr(code) => Piece::Hole {
                    at: code.span,
                    code: Some(code),
                    kind: self.hole(value),
                },
            });
        }
        for value in values {
            // What is between the holes has the place of the whole.
            if value.span != e.span {
                self.give(value, wanted);
            }
        }
        parts
    }

    /// Remembers a text that people read, if there is something to translate or to say about it.
    fn add(&mut self, at: Span, parts: Vec<Piece<'a>>, to: &To) {
        let is = |wanted: fn(&Hole) -> bool| {
            let mut parts = parts.iter();
            parts.any(|part| matches!(part, Piece::Hole { kind, .. } if wanted(kind)))
        };
        // `"$count ${unit}"`
        let is_counted = is(|kind| matches!(kind, Hole::Number(_)))
            && parts.iter().all(|part| match part {
                Piece::Text(text) => text.trim().is_empty(),
                _ => true,
            });
        let is_sentence = has_letters(&parts) || is_counted;
        if !is_sentence && !is(|kind| *kind == Hole::Plain) {
            return;
        }
        let found = Found {
            is_sentence,
            parts,
            role: to.role.clone(),
            inside: self.inside.clone(),
            cases: to.cases.clone(),
        };
        self.found.entry(at).or_insert(found);
    }

    /// `Text { "Read the " Span("terms", font: font.body.bold) }` is one text, so that its parts can change places. False if this isn't such
    /// a text, so its strings are looked at one by one.
    pub fn marked(&mut self, node: &'c Node) -> bool {
        let Some(spans) = spans_of(node) else {
            return false;
        };
        let mut parts = Vec::new();
        let to = To::words(Role::Attr(PropId::Text));
        let wanted = To::words(Role::Hole(node.span));
        for Marked { text, mark, .. } in spans {
            let outer = self.enter(&text.locals);
            let text = &text.expr;
            parts.extend(mark.map(Piece::Open));
            let written = self.c.notes.strings.get(&text.span).copied();
            if let Some(written) = written {
                parts.extend(self.pieces_of(text, written, &wanted));
            } else {
                parts.push(Piece::Hole {
                    at: text.span,
                    code: None,
                    kind: self.hole(text),
                });
                self.give(text, &wanted);
            }
            parts.extend(mark.map(Piece::Close));
            self.locals = outer;
        }
        self.add(node.span, parts, &to);
        true
    }

    pub fn hole(&self, value: &Expr) -> Hole {
        let name = |id: TyId| match self.c.kind(id) {
            Ty::Struct(id, _) => self.program.structs[*id].name,
            _ => Symbol::EMPTY,
        };
        match &value.kind {
            ExprKind::Convert(Conversion::ToString, number) => match self.c.kind(number.ty) {
                Ty::Int(_) => Hole::Number(Shown::Whole),
                Ty::Float | Ty::Float32 | Ty::Dim(mosaic_ir::Dim::Duration) => Hole::Plain,
                _ => Hole::Any,
            },
            ExprKind::CallTrait { self_ty, .. }
                if matches!(name(*self_ty).as_str(), "Date" | "Time" | "DateTime") =>
            {
                Hole::Plain
            }
            _ => match number_in(&self.program.types, |id| self.program.funcs[id].name, value) {
                Some((_, shown)) => Hole::Number(shown),
                None => Hole::Any,
            },
        }
    }
}

/// Whether there is something to translate.
fn has_letters(parts: &[Piece]) -> bool {
    parts.iter().any(|part| match part {
        Piece::Text(text) => text.chars().any(char::is_alphabetic),
        _ => false,
    })
}

/// A `Span` or string in a `Text`.
pub(super) struct Marked<'c> {
    pub node: &'c Node,
    pub text: &'c Code,
    /// The number that stands for its style, if it has one.
    pub mark: Option<u32>,
}

/// The parts of a `Text`, if all of them are always there.
pub(super) fn spans_of(node: &Node) -> Option<Vec<Marked<'_>>> {
    if node.kind != NodeKind::Text || node.children.len() < 2 {
        return None;
    }
    let mut spans = Vec::with_capacity(node.children.len());
    let mut last = 0;
    for child in &node.children {
        let View::Node(span) = child else {
            return None;
        };
        let text = span.attrs.iter().find(|attr| attr.prop == PropId::Text)?;
        let is_plain = span.attrs.len() == 1
            && span.rules.is_empty()
            && span.handlers.is_empty()
            && span.gestures.is_empty();
        last += u32::from(!is_plain);
        spans.push(Marked {
            node: span,
            text: &text.value,
            mark: (!is_plain).then_some(last),
        });
    }
    Some(spans)
}
