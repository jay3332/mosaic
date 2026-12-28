//! `provide` around views.

use super::super::infer::Given;
use super::super::{Body, Ret};
use super::block::is_path;
use crate::decl::Def;
use crate::types::Wanted;
use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{Code, Const, Expr, ExprKind, Provided, TyId, TypeTable, View};
use mosaic_syntax::ast::{self};

impl<'a> Body<'_, 'a> {
    pub(super) fn view_provide(
        &mut self,
        path: &'a ast::Path,
        value: &'a ast::Expr,
        block: &'a ast::Block,
        span: Span,
        out: &mut Vec<View>,
    ) {
        let entry = self.c.path_entry(path, self.env.module, Wanted::Need);
        let name = path.parts.last().map_or(span, |p| p.span);
        let def = entry.map_or(Def::Error, |e| e.def);
        let view = match def {
            Def::Context(id) => {
                let ty = self.c.program.contexts[id].ty;
                self.enter(Ret::Nothing, false);
                let value = self.apart(|b| b.context_value(value, ty, name));
                Some((id, self.end_code(value)))
            }
            _ => None,
        };
        let provided = match def {
            Def::Context(_) => None,
            Def::Service(service) => {
                self.c.implemented.push((name, service));
                self.provided(service, value, name)
            }
            Def::Error => {
                self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                None
            }
            other => {
                let what = self.c.what(other);
                let shown = self.c.text(name);
                let diagnostic = Diagnostic::error(
                    "service.not_a_service",
                    name,
                    format!("`{shown}` is {what}, not a service or context"),
                );
                self.report(diagnostic);
                self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                None
            }
        };
        if self.in_text {
            let word = Span::new(span.file, span.start, span.start + "provide".len() as u32);
            self.not_in_text(word, "`provide`");
        }
        let body = self.inner_block();
        self.fill(body, |b, out| b.views(block, out));
        if let Some((context, value)) = view {
            out.push(View::ProvideContext {
                context,
                value,
                body,
            });
        } else if let (Some(value), Def::Service(service)) = (provided, def) {
            out.push(View::ProvideService {
                service,
                value,
                body,
            });
        } else {
            // Something was reported. The views inside still count as those of this block.
            out.push(View::If {
                cond: Code::constant(Expr::new(
                    ExprKind::Const(Const::Bool(true)),
                    TypeTable::BOOL,
                    name,
                )),
                then: body,
                or_else: None,
                span: name,
            });
        }
    }

    /// The value for a context, which must have its type.
    pub(in crate::body) fn context_value(
        &mut self,
        value: &'a ast::Expr,
        ty: TyId,
        name: Span,
    ) -> Expr {
        let found = self.value(value, Some(ty));
        match self.try_convert(found, ty) {
            Ok(value) => value,
            Err(found) => {
                let (shown, wanted) = (self.show(found.ty), self.show(ty));
                let name = self.c.text(name);
                let diagnostic = Diagnostic::error(
                    "context.type",
                    value.span,
                    format!("the context `{name}` is a `{wanted}`, and this is a `{shown}`"),
                );
                self.report(diagnostic);
                self.error(value.span)
            }
        }
    }

    /// The implementation that a `provide` gives to the views inside.
    pub(super) fn provided(
        &mut self,
        service: mosaic_ir::ServiceId,
        value: &'a ast::Expr,
        name: Span,
    ) -> Option<Provided> {
        let mut inner = value;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let wanted = self.c.program.services[service].name;
        if let ast::ExprKind::Call(call) = &inner.kind
            && let ast::ExprKind::Name(name) = &call.callee.kind
            && let Some(sig) = self.c.services[service].made.clone()
            && let Some(entry) = self.c.lookup(self.env.module, *name)
            && entry.def == Def::Service(service)
        {
            // The implementation that the service has itself.
            let given = Given {
                type_args: &call.type_args,
                args: call.args.as_deref().unwrap_or(&[]),
                span: inner.span,
                name: call.callee.span,
                children: call.children.as_ref(),
                parens: call.args_span,
            };
            self.c.index.refer(call.callee.span, sig.def);
            let props = self.service_values(&sig, given);
            let comp = sig.comp()?;
            return Some(Provided { comp, props });
        }
        if let ast::ExprKind::Call(call) = &inner.kind
            && is_path(&call.callee)
        {
            self.enter(Ret::Nothing, false);
            let (target, given) = self.apart(|b| b.call_head(call, inner.span, None));
            self.leave();
            use super::super::members::Target;
            let id = match target {
                Target::Error => return None,
                Target::Other(id) if self.c.others[id].is_service() => Some(id),
                _ => None,
            };
            if let Some(id) = id {
                let sig = self.c.view_sig(id)?;
                let comp = sig.comp()?;
                let implements = self.c.program.comps[comp].implements.as_ref();
                let of = implements.map(|i| i.service);
                if of != Some(service) {
                    let of = of.map(|of| self.c.program.services[of].name);
                    let of = of.unwrap_or(Symbol::EMPTY);
                    self.quietly(given);
                    self.report(Diagnostic::error(
                        "service.not_a_service",
                        given.name,
                        format!(
                            "`{}` implements the service `{of}`, not `{wanted}`",
                            sig.sig.name
                        ),
                    ));
                    return None;
                }
                let props = self.service_values(&sig, given);
                return Some(Provided { comp, props });
            }
        }
        let _ = name;
        self.report(
            Diagnostic::error(
                "service.not_a_service",
                value.span,
                format!("`provide {wanted} = …` takes an implementation of the service"),
            )
            .note(format!(
                "`service Name for {wanted} {{ … }}` declares one, and `Name()` makes it"
            )),
        );
        None
    }
}
