//! A `+` that never looks at a part of the other value: a sum of euros and dollars that is said to be in euros.

use mosaic_base::{Diagnostic, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, LocalId, Ty};
use mosaic_syntax::ast::is_sign;

use crate::body::has_errors;
use crate::checker::Checker;
use crate::text::list_of_names;

impl Checker<'_> {
    /// Warns about signs between two values of one struct whose result has a part of the first one, whatever the second one has there.
    pub fn lost_parts(&mut self) {
        let members = self.members.iter();
        let funcs: Vec<(FuncId, Symbol)> = members
            .filter(|m| is_sign(m.name.as_str()))
            .filter_map(|m| Some((m.kind.func()?, m.name)))
            .collect();
        for (func, sign) in funcs {
            let sig = self.sig(func);
            let ([operand], Some(this)) = (&sig.params[..], sig.this) else {
                continue;
            };
            if operand.ty != this || sig.ret != this {
                continue;
            }
            let &Ty::Struct(of, _) = self.kind(this) else {
                continue;
            };
            let made = &self.program.funcs[func];
            let FuncBody::Expr(code) = &made.body else {
                continue;
            };
            if has_errors(code) {
                continue;
            }
            let mut found = Found {
                own: LocalId(made.captures),
                other: LocalId(made.captures + 1),
                of_own: Vec::new(),
                of_other: Vec::new(),
                is_own_whole: false,
                is_other_whole: false,
            };
            found.expr(code);
            if found.is_other_whole || found.of_other.is_empty() {
                continue;
            }
            let fields = self.program.structs[of].fields.iter().enumerate();
            let lost: Vec<Symbol> = fields
                .filter(|(i, _)| {
                    let i = *i as u32;
                    let is_kept = found.is_own_whole || found.of_own.contains(&i);
                    is_kept && !found.of_other.contains(&i)
                })
                .map(|(_, field)| field.name)
                .collect();
            if lost.is_empty() {
                continue;
            }
            let Some(ast) = self.funcs[func].source.func() else {
                continue;
            };
            let at = ast.name.span;
            let that = if lost.len() == 1 { "that" } else { "those" };
            let names = list_of_names(lost.iter());
            let other = operand.name;
            self.report(
                Diagnostic::warning(
                    "operator.lost_part",
                    at,
                    format!(
                        "`{sign}` never looks at {names} of `{other}`, so the result silently has {that} of the left side"
                    ),
                )
                .note("compare them first, or give the function a name that says what happens"),
            );
        }
    }
}

/// What the code of a sign looks at.
struct Found {
    own: LocalId,
    other: LocalId,
    of_own: Vec<u32>,
    of_other: Vec<u32>,
    /// Also something else than its fields is used, such as the whole value as an argument.
    is_own_whole: bool,
    is_other_whole: bool,
}

impl Visitor for Found {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Field(of, field) = &e.kind
            && let ExprKind::Local(local) = of.kind
        {
            if local == self.own {
                self.of_own.push(*field);
                return;
            }
            if local == self.other {
                self.of_other.push(*field);
                return;
            }
        }
        read::walk_expr(self, e);
    }

    fn local(&mut self, local: &LocalId) {
        self.is_own_whole |= *local == self.own;
        self.is_other_whole |= *local == self.other;
    }
}
