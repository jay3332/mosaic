//! Arguments without a name where the call doesn't show what they are for.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind};

use super::Body;
use super::arguments::name_them;
use super::background::without_parens;
use super::infer::{Defaults, Given};
use crate::decl::Sig;

/// A call whose arguments have found their parameters.
pub(super) struct Matched<'s, 'a> {
    pub sig: &'s Sig,
    /// The types of the parameters in this call.
    pub types: &'s [TyId],
    pub defaults: Defaults,
    pub given: Given<'a>,
    /// The parameter of each argument.
    pub order: &'s [usize],
}

/// An argument without a name.
#[derive(Clone, Copy)]
pub(super) struct Unnamed<'a> {
    pub span: Span,
    pub value: &'a ast::Expr,
    pub param: usize,
}

impl<'a> Body<'_, 'a> {
    /// Remembers which calls stand directly in a list or map that is written out.
    pub(super) fn note_items(&mut self, items: impl Iterator<Item = &'a ast::Expr>) {
        let items = items.map(without_parens);
        let calls = items.filter(|item| matches!(item.kind, ast::ExprKind::Call(_)));
        self.items.extend(calls.map(|call| call.span));
    }

    /// Whether a call makes a row of a table: a struct or a case that is an item itself, or stands in the arguments of one. The
    /// declaration is the head of the table, so nobody needs the names in it.
    pub(super) fn is_row(&self, defaults: Defaults, call: Span) -> bool {
        use Defaults as D;
        let makes = matches!(defaults, D::Struct(_) | D::Known(_) | D::Case(..));
        makes && (self.in_row || self.items.contains(&call))
    }

    /// Warns about arguments that are right, but whose names are missed. What was said about them starts at `marks`.
    pub(super) fn missed_names(&mut self, call: Matched<'_, 'a>, marks: usize) {
        if call.order.len() < 2 || !self.c.is_own(self.env.module) {
            return;
        }
        let said = self.c.diagnostics.get(marks..).unwrap_or_default();
        if said.iter().any(Diagnostic::is_error) {
            return;
        }
        let unnamed = call.given.args.iter().zip(call.order);
        let unnamed = unnamed.map_while(|(arg, param)| match &arg.kind {
            ArgKind::Value {
                name: None, value, ..
            } => Some(Unnamed {
                span: arg.span,
                value,
                param: *param,
            }),
            _ => None,
        });
        let unnamed: Vec<Unnamed<'a>> = unnamed.collect();
        if !self.is_row(call.defaults, call.given.span) {
            self.bare_bools(call.sig, &unnamed);
        }
        self.crosswise(&call, &unnamed);
    }

    /// `save("a", true)`: nobody sees what is true.
    fn bare_bools(&mut self, sig: &Sig, unnamed: &[Unnamed<'a>]) {
        let is_bool = |param: usize| match *self.c.kind(sig.params[param].ty) {
            Ty::Optional(inner) => inner == TypeTable::BOOL,
            _ => sig.params[param].ty == TypeTable::BOOL,
        };
        let bare = |arg: &Unnamed| match without_parens(arg.value).kind {
            ast::ExprKind::Bool(value) if is_bool(arg.param) => Some(value),
            _ => None,
        };
        let Some(first) = unnamed.iter().position(|arg| bare(arg).is_some()) else {
            return;
        };
        let unnamed = &unnamed[first..];
        let Some(names) = names_of(sig, unnamed) else {
            return;
        };
        let all = unnamed.iter().filter_map(|arg| Some((bare(arg)?, arg)));
        let all = all.map(|(value, arg)| format!("`{value}` is `{}`", sig.params[arg.param].name));
        let message = format!("nobody sees here that {}", listed(&all.collect::<Vec<_>>()));
        let diagnostic = Diagnostic::warning("call.unnamed", unnamed[0].value.span, message);
        self.report(name_them(diagnostic, FixStatus::Certain, &names));
    }
}

/// The places of arguments with the names that they could have. `None` if one of the parameters has no name.
pub(super) fn names_of(sig: &Sig, unnamed: &[Unnamed]) -> Option<Vec<(Span, Symbol)>> {
    let names = unnamed.iter().map(|arg| {
        let name = sig.params[arg.param].name;
        (name != Symbol::EMPTY).then_some((arg.span, name))
    });
    names.collect()
}

/// `a, b and c`
fn listed(parts: &[String]) -> String {
    match parts {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => parts.concat(),
    }
}
