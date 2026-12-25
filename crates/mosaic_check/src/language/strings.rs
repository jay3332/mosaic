//! The strings of a program, and what stands in them.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{Const, Conversion, Expr, ExprKind, Ty, TyId};
use mosaic_syntax::ast::StrPart;

use super::flow::{Flow, Found, Hole, Role, To};
use super::mark::Mark;
use super::numbers::Number;

impl<'c> Flow<'c, '_> {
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
        let mut holes = Vec::new();
        if let ExprKind::Concat(values) = &e.kind {
            for value in values {
                holes.push(self.hole(value));
                // What is between the holes has the place of the whole.
                if value.span != e.span {
                    self.give(value, &wanted);
                }
            }
        }
        let Some(parts) = written.filter(|_| wanted.role != Role::Nothing) else {
            return;
        };
        let has_letters = parts.iter().any(|part| match part {
            StrPart::Text(text) => text.chars().any(char::is_alphabetic),
            StrPart::Expr(_) => false,
        });
        if to.mark == Mark::Words {
            // `"$count ${unit}"`
            let is_counted = holes.contains(&Hole::Number)
                && parts.iter().all(|part| match part {
                    StrPart::Text(text) => text.trim().is_empty(),
                    StrPart::Expr(_) => true,
                });
            let is_sentence = has_letters || is_counted;
            if !is_sentence && !holes.contains(&Hole::Plain) {
                return;
            }
            let found = Found {
                is_sentence,
                parts,
                role: to.role.clone(),
                inside: self.inside.clone(),
                cases: to.cases.clone(),
                holes,
            };
            self.found.entry(e.span).or_insert(found);
        } else if has_letters && let Some(place) = to.place {
            let all = self.plain.entry(place).or_default();
            if !all.contains(&e.span) {
                all.push(e.span);
            }
        }
    }

    pub fn hole(&self, value: &Expr) -> Hole {
        let name = |id: TyId| match self.c.kind(id) {
            Ty::Struct(id, _) => self.program.structs[*id].name,
            _ => Symbol::EMPTY,
        };
        match &value.kind {
            ExprKind::Convert(Conversion::ToString, number) => match self.c.kind(number.ty) {
                Ty::Int(_) => Hole::Number,
                Ty::Float | Ty::Float32 | Ty::Dim(mosaic_ir::Dim::Duration) => Hole::Plain,
                _ => Hole::Any,
            },
            ExprKind::CallTrait { self_ty, .. }
                if matches!(name(*self_ty).as_str(), "Date" | "Time" | "DateTime") =>
            {
                Hole::Plain
            }
            _ => match Number::shown_by(self.program, value) {
                Some(_) => Hole::Number,
                None => Hole::Any,
            },
        }
    }
}
