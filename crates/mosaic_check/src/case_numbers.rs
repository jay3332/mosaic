//! The rules for the numbers of cases, `enum Kind: uint8 { case hello = 1, case bye = 2 }`. The parser writes the members
//! `number` and `from` for them.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{IntTy, Ty, TyId};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::hash::Map;

impl Checker<'_> {
    /// The type and the numbers of the cases, if all have one that is right.
    pub(crate) fn numbers_of(
        &self,
        of: &ast::Enum,
        ty: Option<TyId>,
    ) -> Option<(IntTy, Vec<i128>)> {
        let kind = match ty.map(|ty| self.kind(self.underlying(ty))) {
            None => IntTy::I32,
            Some(Ty::Int(kind)) => *kind,
            Some(_) => return None,
        };
        let numbers: Option<Vec<i128>> = of.cases.iter().map(value_of).collect();
        numbers
            .filter(|numbers| !numbers.is_empty())
            .map(|numbers| (kind, numbers))
    }

    /// Reports numbers that some cases lack, that stand twice, or that a case with a payload has. `number` is their type.
    pub(crate) fn case_numbers(&mut self, of: &ast::Enum, number: Option<TyId>) {
        let numbered = of.cases.iter().find(|case| case.number.is_some());
        let error = |span: Span, message: String| Diagnostic::error("enum.number", span, message);
        if let (Some(ty), Some(number)) = (&of.number_type, number)
            // An unknown name is reported as one.
            && !matches!(self.kind(self.underlying(number)), Ty::Int(_) | Ty::Error)
        {
            let message = format!(
                "the numbers of cases are whole, so `{}` can't be their type",
                self.text(ty.span)
            );
            self.report(error(ty.span, message).note("write `int`, `uint8`, `uint16` or the like"));
            return;
        }
        let Some(first) = numbered else {
            let Some(ty) = &of.number_type else {
                return;
            };
            let shown = self.text(ty.span);
            let report = if let Some(case) = of.cases.first() {
                let name = case.name.name;
                error(case.name.span, format!("`{name}` has no number")).note(format!(
                    "`: {shown}` says that every case has one, like `case {name} = 0`"
                ))
            } else {
                let message = format!(
                    "`{shown}` is the type of the numbers of cases, and `{}` has no cases",
                    of.name.name
                );
                error(ty.span, message).note("write a case with a number, like `case first = 0`")
            };
            self.report(report);
            return;
        };
        let kind = number.map(|number| self.kind(self.underlying(number)));
        let greatest = match kind {
            Some(Ty::Int(kind)) => kind.range().1,
            _ => IntTy::I32.range().1,
        };
        let mut seen: Map<i128, &ast::Case> = Map::default();
        let mut before = None;
        for case in &of.cases {
            let name = case.name.name;
            let Some(number) = &case.number else {
                let has = first.name.name;
                let mut report = error(
                    case.name.span,
                    format!("`{name}` has no number, and `{has}` has one"),
                )
                .note("nothing is counted on, because a new case in the middle would change all numbers behind it");
                if let Some(next) = before.map(|value: i128| value + 1)
                    && case.payload.is_empty()
                    && next <= greatest
                    && !of.cases.iter().any(|c| value_of(c) == Some(next))
                {
                    let end = case.name.span.at_end();
                    let title = format!("write `{name} = {next}`");
                    report = report.fix(FixStatus::Likely, title, end, format!(" = {next}"));
                    before = Some(next);
                } else {
                    before = None;
                }
                self.report(report);
                continue;
            };
            if let Some(part) = case.payload.first() {
                self.report(
                    error(
                        number.span,
                        "a case that holds something can't have a number".to_owned(),
                    )
                    .label(part.ty.span, "it holds this")
                    .note("a number alone couldn't be turned back into such a case"),
                );
            }
            let Some(value) = value_of(case) else {
                before = None;
                continue;
            };
            before = Some(value);
            if let Some(other) = seen.get(&value) {
                let at = other.number.as_ref().map_or(other.name.span, |n| n.span);
                self.report(
                    error(
                        number.span,
                        format!("`{}` and `{name}` are both {value}", other.name.name),
                    )
                    .label(at, "the first one is here")
                    .note(format!(
                        "for a second name, write `const {name}: {} = .{}` in the enum",
                        of.name.name, other.name.name
                    )),
                );
            } else {
                seen.insert(value, case);
            }
        }
    }
}

fn value_of(case: &ast::Case) -> Option<i128> {
    case.number.as_ref().and_then(ast::Expr::whole_number)
}
