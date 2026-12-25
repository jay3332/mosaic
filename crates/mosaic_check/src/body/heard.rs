//! `back != none`: whether somebody handles an optional event.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Expr, ExprKind, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use super::members::Target;
use crate::comps::{InstanceKind, InstanceName};
use crate::effects::EffectKind;

impl<'a> Body<'_, 'a> {
    /// Whether an event is handled, if this names one of the component around the code.
    pub(super) fn is_handled(&mut self, value: &'a ast::Expr) -> Option<Expr> {
        let (event, span) = self.event_named(value)?;
        let wrong = Expr::new(ExprKind::Error, TypeTable::BOOL, value.span);
        let Target::Event(number, sig) = self.instance_member(&event, span) else {
            return Some(wrong);
        };
        let comp = self.comp()?;
        if self.c.program.comps[comp].events[number as usize].optional {
            let cell = self.c.heard_cell(comp, number);
            self.effect(EffectKind::Read(sig.name), span);
            return Some(Expr::new(ExprKind::Cell(cell), TypeTable::BOOL, value.span));
        }
        let (name, of) = (sig.name, self.c.comps[comp].name);
        let declared = self.c.index.definitions[event.def].span;
        self.report(
            Diagnostic::error(
                "type.not_optional",
                value.span,
                format!("whoever uses `{of}` has to handle `{name}`, so it is never `none`"),
            )
            .label(declared, "declared here")
            .fix(
                FixStatus::Likely,
                format!("make it optional: `{name}?`"),
                declared.at_end(),
                "?",
            ),
        );
        Some(wrong)
    }

    /// Whether this names an optional event of the component around the code.
    pub(super) fn is_optional_event(&mut self, value: &ast::Expr) -> bool {
        let Some((event, _)) = self.event_named(value) else {
            return false;
        };
        let (InstanceKind::Event(number, _), Some(comp)) = (event.kind, self.comp()) else {
            return false;
        };
        self.c.program.comps[comp].events[number as usize].optional
    }

    /// `back`, `self.back` or `(back)`, if it is an event.
    fn event_named(&mut self, value: &ast::Expr) -> Option<(InstanceName, Span)> {
        let (found, span) = match &value.kind {
            ast::ExprKind::Paren(inner) => return self.event_named(inner),
            ast::ExprKind::Name(name) => (self.member_here(*name)?, value.span),
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } if matches!(object.kind, ast::ExprKind::SelfValue) && self.self_var.is_none() => {
                (self.instance_name(name.name)?, name.span)
            }
            _ => return None,
        };
        matches!(found.kind, InstanceKind::Event(..)).then_some((found, span))
    }
}
