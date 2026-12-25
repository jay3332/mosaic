//! Functions outside of components that look at the theme. They get what is around the code that calls them.

use mosaic_ir::{Expr, ExprKind, FuncId, ServiceId, TokenId};

use super::Views;
use crate::code::Fun;
use crate::code::value::{Fx, Own, Val};
use crate::host::{Host, Instance};
use crate::items::{Item, Needs};

impl Views<'_, '_> {
    /// The value of a token for code that has `around` around it.
    pub(super) fn token(&self, fun: &mut Fun<'_, '_>, token: TokenId, around: &str) -> Val {
        fun.need(Item::Token(token));
        let own = if self
            .cx
            .layouts
            .get(self.cx.program.tokens[token].ty)
            .counted
        {
            Own::Static
        } else {
            Own::Plain
        };
        let name = &self.sheet.token_names[token];
        let fx = Fx {
            sees: true,
            ..Fx::NONE
        };
        Val::place(format!("{name}_values[{around}->now.theme]"), own, fx)
    }
}

/// The body of such a function.
pub(super) struct Themed<'v, 'c, 'p>(pub &'v Views<'c, 'p>);

impl Host for Themed<'_, '_, '_> {
    fn expr<'q>(&self, fun: &mut Fun<'_, 'q>, e: &'q Expr) -> Option<Val> {
        match &e.kind {
            ExprKind::Token(token) => Some(self.0.token(fun, *token, "around")),
            _ => self.0.expr(fun, e),
        }
    }

    fn instance(&self, _: &mut Fun<'_, '_>, func: FuncId) -> Option<String> {
        (self.0.cx.services.is_themed(func)).then(|| "around".into())
    }

    fn for_function(&self, func: FuncId) -> Option<Box<dyn Host + '_>> {
        self.0.for_function(func)
    }

    fn instance_of(&self, needs: &mut Needs, func: FuncId) -> Option<Instance> {
        self.0.instance_of(needs, func)
    }

    fn task_owner(&self, fun: &mut Fun<'_, '_>, call: &Expr) -> Option<String> {
        self.0.task_owner(fun, call)
    }

    fn start_service<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        service: ServiceId,
        method: u32,
        args: &'q [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        self.0.start_service(fun, service, method, args, out)
    }

    fn intrinsic<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        self.0.intrinsic(None, fun, name, args, e)
    }
}
