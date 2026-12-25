//! `"$name added a photo".by(person.gender)`: a language can have a form of the text for each case.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{Expr, ExprKind, FuncId, Ty, TyId, TypeTable};

use crate::checker::Checker;
use crate::syms::sym;

const CODE: &str = "language.by";

impl Checker<'_> {
    /// Whether a function is `string.by`.
    pub(crate) fn is_by(&self, id: FuncId) -> bool {
        self.program.funcs[id].name == sym().by && self.modules[self.funcs[id].module].is_std
    }

    /// The names that `by` chooses from: the cases of an enum without values, or those of `bool`.
    pub(super) fn cases_of(&self, ty: TyId) -> Option<Vec<String>> {
        match self.kind(ty) {
            Ty::Bool => Some(vec!["false".into(), "true".into()]),
            Ty::Enum(id, _) => {
                let cases = &self.program.enums[*id].cases;
                let is_plain = cases.iter().all(|case| case.payload.is_empty());
                is_plain.then(|| cases.iter().map(|case| case.name.to_string()).collect())
            }
            _ => None,
        }
    }

    /// What is wrong with a call of `by`: a `choice` without names, or a `text` that has no translations.
    pub(crate) fn wrong_by(
        &mut self,
        text: Option<&Expr>,
        choice: TyId,
        at: Span,
    ) -> Option<Diagnostic> {
        let is_written = |text: &Expr| {
            matches!(
                text.kind,
                ExprKind::Const(_) | ExprKind::Concat(_) | ExprKind::Error
            )
        };
        if text.is_some_and(|text| !is_written(text)) {
            let message = "`by` gives a translation something to choose by, so it stands directly after a text in quotes";
            return Some(Diagnostic::error(CODE, at, message));
        }
        if self.has_error(choice) || choice == TypeTable::NEVER || self.cases_of(choice).is_some() {
            return None;
        }
        let shown = self.show(choice);
        let message = format!("a text can't have a form for each `{shown}`");
        let wrong = Diagnostic::error(CODE, at, message);
        Some(match self.kind(choice) {
            Ty::Int(_) => wrong.note(
                "translations have forms for the numbers in a text anyway: `\"$count files\"`",
            ),
            _ => wrong.note("`by` takes an enum whose cases have no values, or a `bool`"),
        })
    }
}
