//! `on open` alone: a handler that calls the event of the same name of the component around it.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{Expr, ExprKind, LocalId, TyId, TypeTable};
use mosaic_syntax::ast;

use super::super::Body;
use super::super::members::Target;
use crate::comps::{EventSig, InstanceKind};
use crate::decl::Sig;
use crate::effects::EffectKind;

impl<'a> Body<'_, 'a> {
    /// The code of such a handler. `types` are what the event that arrives brings, which are the first locals.
    pub(super) fn pass_on(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        is_key: bool,
        ast: &'a ast::Handler,
    ) -> Expr {
        let name = ast.event;
        if is_key {
            self.report(
                Diagnostic::error(
                    "event.forward",
                    name.span,
                    "a handler for `key` answers whether the key is used, so it can't only pass it on",
                )
                .note("say what happens: `on key(k) => …`"),
            );
            return self.error(name.span);
        }
        let own = self.instance_name(name.name);
        let own = own.filter(|own| matches!(own.kind, InstanceKind::Event(..)));
        let Some(own) = own else {
            self.nowhere_to_pass(event, name);
            return self.error(name.span);
        };
        let Target::Event(number, sig) = self.instance_member(&own, name.span) else {
            return self.error(name.span);
        };
        let Some(values) = self.passed_values(event, types, &sig, name.span) else {
            return self.error(name.span);
        };
        self.effect(EffectKind::Emit(sig.name), name.span);
        Expr::new(ExprKind::Emit(number, values), TypeTable::VOID, name.span)
    }

    fn nowhere_to_pass(&mut self, event: &EventSig, name: ast::Ident) {
        let text = name.name;
        let message = match self.comp() {
            Some(comp) => format!(
                "`{}` has no event `{text}` to pass this on to",
                self.c.comps[comp].name
            ),
            None => format!("there is no component here with an event `{text}` to pass this on to"),
        };
        let params: Vec<&str> = event.sig.params.iter().map(|p| p.name.as_str()).collect();
        let params = match &params[..] {
            [] => String::new(),
            params => format!("({})", params.join(", ")),
        };
        self.report(
            Diagnostic::error("event.forward", name.span, message)
                .note(format!("say what happens: `on {text}{params} => …`")),
        );
    }

    /// What the event of the component gets: the first of the values that arrive.
    fn passed_values(
        &mut self,
        event: &EventSig,
        types: &[TyId],
        to: &Sig,
        span: Span,
    ) -> Option<Vec<Expr>> {
        let name = to.name;
        if to.params.len() > types.len() {
            let brings = match types.len() {
                0 => "brings nothing".to_owned(),
                1 => "only brings one value".to_owned(),
                n => format!("only brings {n} values"),
            };
            let missing = to.params[types.len()].name;
            self.report(
                Diagnostic::error(
                    "event.parameters",
                    span,
                    format!(
                        "this `{name}` {brings}, and the one of the component needs `{missing}` too"
                    ),
                )
                .note(format!(
                    "call it with all that it needs: `on {name} => {name}(…)`"
                )),
            );
            return None;
        }
        let mut values = Vec::new();
        for (i, param) in to.params.iter().enumerate() {
            let value = Expr::new(ExprKind::Local(LocalId(i as u32)), types[i], span);
            let reported = self.c.diagnostics.len();
            match self.try_convert(value, param.ty) {
                Ok(value) if self.c.diagnostics.len() == reported => values.push(value),
                _ => {
                    self.c.diagnostics.truncate(reported);
                    if self.c.has_error(types[i]) || self.c.has_error(param.ty) {
                        return None;
                    }
                    let (has, needs) = (self.show(types[i]), self.show(param.ty));
                    let brought = event.sig.params[i].name;
                    self.report(
                        Diagnostic::error(
                            "event.parameters",
                            span,
                            format!(
                                "this `{name}` brings a `{has}` as `{brought}`, and the one of the component takes a `{needs}`"
                            ),
                        )
                        .note(format!(
                            "convert it: `on {name}({brought}) => {name}(…)`"
                        )),
                    );
                    return None;
                }
            }
        }
        Some(values)
    }
}
