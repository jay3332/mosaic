//! Functions outside of components that look at the theme, and get what is around the code that calls them, and those that need the instance that
//! calls them.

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
        self.token_value(token, around)
    }

    /// The same for somebody who needs the token already.
    pub(super) fn token_value(&self, token: TokenId, around: &str) -> Val {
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
        self.0.cx.services.is_themed(func).then(|| "around".into())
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

/// The body of a function that gets the instance that calls it, as `user`.
pub(super) struct Placed<'v, 'c, 'p>(pub &'v Views<'c, 'p>);

/// What is around such an instance.
const AROUND: &str = "mos_around_at(&user->frame)";

impl Placed<'_, '_, '_> {
    fn service(&self, needs: &mut Needs, service: ServiceId) -> Option<String> {
        self.0
            .found(needs, service, "user->frame.up, user->frame.pos")
    }
}

impl Host for Placed<'_, '_, '_> {
    fn expr<'q>(&self, fun: &mut Fun<'_, 'q>, e: &'q Expr) -> Option<Val> {
        match &e.kind {
            ExprKind::Token(token) => Some(self.0.token(fun, *token, AROUND)),
            ExprKind::ServiceCell(service, n) => {
                let pointer = self.service(&mut fun.needs, *service)?;
                Some((self.0).service_cell(&mut fun.needs, *service, *n, e.ty, &pointer))
            }
            ExprKind::CallService(service, method, args) => {
                let pointer = self.service(&mut fun.needs, *service)?;
                let user = Some("user");
                let (text, fx) =
                    (self.0).service_call(fun, *service, *method, args, None, &pointer, user)?;
                Some(fun.called(text, e.ty, fx))
            }
            _ => self.0.expr(fun, e),
        }
    }

    fn instance(&self, _: &mut Fun<'_, '_>, func: FuncId) -> Option<String> {
        let services = &self.0.cx.services;
        let around = || services.is_themed(func).then(|| AROUND.into());
        (services.is_placed(func))
            .then(|| "user".into())
            .or_else(around)
    }

    fn for_function(&self, func: FuncId) -> Option<Box<dyn Host + '_>> {
        self.0.for_function(func)
    }

    fn instance_of(&self, needs: &mut Needs, func: FuncId) -> Option<Instance> {
        self.0.instance_of(needs, func)
    }

    fn task_owner(&self, fun: &mut Fun<'_, '_>, call: &Expr) -> Option<String> {
        // The task of a function of a service belongs to that service.
        if let ExprKind::CallService(service, method, _) = &call.kind
            && (self.0.cx.services)
                .function(self.0.cx.program, *service, *method)
                .is_none()
        {
            let pointer = self.service(&mut fun.needs, *service)?;
            return Some(format!("&{pointer}->inst"));
        }
        Some("user".into())
    }

    fn start_service<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        service: ServiceId,
        method: u32,
        args: &'q [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let pointer = self.service(&mut fun.needs, service)?;
        (self.0).service_call(
            fun,
            service,
            method,
            args,
            Some(out.unwrap_or("")),
            &pointer,
            Some("user"),
        )
    }

    fn intrinsic<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        if let Some(done) = super::gesture::of_instance("user", fun, name, args, e) {
            return Some(done);
        }
        self.0.intrinsic(None, fun, name, args, e)
    }
}
