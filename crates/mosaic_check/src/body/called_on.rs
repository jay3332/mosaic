//! Functions that are called with the value that has them: `sqrt(x)` and `Math.abs(x)` for `x.sqrt()` and `x.abs()`.

use mosaic_base::{FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use super::infer::Given;
use crate::decl::MemberKind;
use crate::members::Candidate;
use crate::suggest::{Use, foreign};

impl Body<'_, '_> {
    /// Adds how a function is called whose name isn't known, if the first of its arguments has a function with that name.
    pub(super) fn called_on_first(&mut self, given: Given<'_>) {
        let head = Span::new(given.span.file, given.span.start, given.name.end);
        let is_it = |code: &str, span: Span| {
            code == "name.unknown" && span.start == head.start && span.end <= head.end
        };
        let Some(at) = self
            .c
            .diagnostics
            .iter()
            .rposition(|d| is_it(d.code, d.span))
        else {
            return;
        };
        let has_better = |fix: &mosaic_base::Fix| fix.status == FixStatus::Certain;
        if self.c.diagnostics[at].fixes.iter().any(has_better) {
            return;
        }
        let mut values = Vec::with_capacity(given.args.len());
        for arg in given.args {
            match &arg.kind {
                ast::ArgKind::Value {
                    name: None, value, ..
                } => values.push(value),
                _ => return,
            }
        }
        let Some((first, rest)) = values.split_first() else {
            return;
        };
        let Some(ty) = self.type_at(first.span) else {
            return;
        };
        let called = self.c.text(given.name).to_owned();
        let mut name = &*called;
        let mut object = self.as_object(first.span);
        let mut found = self.function_of(ty, name, rest.len());
        if found.is_none()
            && let Some(foreign) = foreign(&called, Use::Member)
            && !foreign.write.is_empty()
        {
            name = foreign.write.trim_end_matches("()");
            found = self.function_of(ty, name, rest.len());
        }
        // `sqrt(2)`: whole numbers have no roots.
        if found.is_none() && matches!(self.c.kind(ty), Ty::Int(_)) {
            found = self.function_of(TypeTable::FLOAT, name, rest.len());
            object = format!("float({})", self.c.text(first.span));
        }
        let new = match found {
            Some(Found::Value) if rest.is_empty() => format!("{object}.{name}"),
            Some(Found::Function) => {
                let rest: Vec<&str> = rest.iter().map(|e| self.c.text(e.span)).collect();
                format!("{object}.{name}({})", rest.join(", "))
            }
            _ => return,
        };
        let shown = self.show(ty);
        let diagnostic = &mut self.c.diagnostics[at];
        diagnostic.fixes.clear();
        let title = format!("call it on the `{shown}`");
        *diagnostic = diagnostic
            .clone()
            .fix(FixStatus::Likely, title, given.span, new);
    }

    /// What values of a type have under a name that fits a number of arguments.
    fn function_of(&mut self, ty: TyId, name: &str, given: usize) -> Option<Found> {
        if ty == TypeTable::ERROR {
            return None;
        }
        let members = self.c.value_members(ty, Symbol::new(name), &self.env);
        members.into_iter().find_map(|member| {
            let Candidate::Member { id, .. } = member else {
                return None;
            };
            match self.c.members[id].kind {
                MemberKind::Field(_) | MemberKind::Computed(_) => Some(Found::Value),
                MemberKind::Func(func) => {
                    let sig = self.c.sig(func);
                    let needed = sig.params.iter().filter(|p| !p.has_default).count();
                    (needed..=sig.params.len())
                        .contains(&given)
                        .then_some(Found::Function)
                }
                _ => None,
            }
        })
    }
}

/// How something of a value is used.
enum Found {
    /// `text.count`
    Value,
    /// `x.pow(2.0)`
    Function,
}
