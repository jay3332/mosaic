//! Functions as values.

use mosaic_ir::{Expr, FuncBody, FuncId, TyId};

use super::Fun;
use super::args::Want;
use super::value::{Fx, Own, Stops, Val, prec};
use crate::context::Cx;
use crate::items::Item;

impl Cx<'_> {
    /// What calling a value of this function type can do: what the functions do that become such a value.
    pub fn value_fx(&self, ty: TyId) -> Fx {
        let base = self.layouts.base(ty);
        self.values_fx.get(&base).copied().unwrap_or(Fx::NONE)
    }
}

/// The same for all types, looked at once.
pub(crate) fn values_fx(cx: &Cx) -> std::collections::HashMap<TyId, Fx> {
    let mut all = std::collections::HashMap::new();
    for (func, ty) in &cx.analysis.values {
        let fx = fx_of(cx, *func);
        all.entry(cx.layouts.base(*ty))
            .and_modify(|known: &mut Fx| *known = known.and(fx))
            .or_insert(fx);
    }
    all
}

/// What calling a function does, besides what its arguments do.
pub(crate) fn fx_of(cx: &Cx, func: FuncId) -> Fx {
    let func = crate::analysis::target(cx.program, func);
    let summary = cx.effects.func(func);
    let f = &cx.program.funcs[func];
    // An async function that starts can run anything until it waits, and others go on when it is awaited.
    let waits = f.is_async;
    let is_foreign = matches!(f.body, FuncBody::Extern(..)) && !f.is_pure;
    Fx {
        stops: if cx.analysis.stops[func] {
            Stops::Any
        } else {
            Stops::No
        },
        acts: waits
            || is_foreign
            || summary.impure
            || summary.prints
            || summary.acts
            || !summary.needs.is_empty(),
        sees: waits
            || is_foreign
            || summary.impure
            || !summary.reads.is_empty()
            || !summary.needs.is_empty()
            || !summary.service_reads.is_empty(),
        changes: waits
            || is_foreign
            || summary.impure
            || summary.acts
            || !summary.writes.is_empty()
            || !summary.needs.is_empty(),
        relies: cx.analysis.relies[func],
        reads: 0,
        writes: 0,
    }
}

impl<'p> Fun<'_, 'p> {
    /// What calling a function does, besides what its arguments do.
    pub(crate) fn fx_of(&self, func: FuncId) -> Fx {
        fx_of(self.cx, func)
    }

    /// `(x) => x + n`
    pub(crate) fn closure(&mut self, func: FuncId, captures: &'p [Expr], e: &'p Expr) -> Val {
        if self.cx.has_instance(func) {
            let host = self.host;
            return match host.closure(self, func, captures, e) {
                Some(val) => val,
                None => {
                    self.problem(e.span, "this needs a component");
                    Val::constant("NULL", Own::Static)
                }
            };
        }
        if captures.is_empty() {
            return Val::constant(self.cx.func_value(&mut self.needs, e.ty, func), Own::Static);
        }
        let on_stack = self.on_stack.take().is_some_and(|arg| std::ptr::eq(arg, e));
        let is_async = self.cx.program.funcs[func].is_async;
        let keeps = !on_stack || is_async || self.task.is_some() || self.uses.outlives(e);
        let wants: Vec<_> = captures
            .iter()
            .map(|c| (c, if keeps { Want::Own } else { Want::Lent }))
            .collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return Val::constant("NULL", Own::Static);
        }
        self.need(Item::Closure(func));
        if keeps {
            self.need(Item::ClosureKind(func));
        }
        self.need(Item::Func(func));
        let fx = vals.iter().fold(Fx::NONE, |fx, v| fx.and(v.fx));
        let parts: Vec<&str> = vals.iter().map(|v| v.text.as_str()).collect();
        let name = self.cx.funcs[func].clone();
        let ty = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let head = if keeps {
            format!("MOS_FN_OWNED(&{name}_kind)")
        } else {
            "MOS_FN_BORROWED".to_owned()
        };
        let (data, _) = self.temp();
        self.declared += 1;
        self.stmt(
            &format!(
                "{name}_data {data} = {{{{{head}, {name}}}, {}}}",
                parts.join(", ")
            ),
            fx,
        );
        if keeps {
            return Val::given(format!("({ty})mos_fn_new(&{data}.fn.head)"), Fx::NONE);
        }
        // It is only called until the statement ends, and nothing that it borrows changes before that.
        let fx = Fx {
            reads: fx.reads,
            sees: fx.sees,
            ..Fx::NONE
        };
        Val {
            own: Own::Static,
            fx,
            ..Val::new(format!("&{data}.fn"), prec::UNARY, Fx::NONE)
        }
    }
}
