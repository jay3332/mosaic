//! Calls and function values.

use mosaic_base::{Idx, Span};
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, TyId};

use super::expr::{Held, Want};
use super::{Gen, Slot};
use crate::js;

impl<'p> Gen<'p> {
    /// A call of a function of the program. An async one gives its steps.
    pub(super) fn call_func(
        &mut self,
        e: &'p Expr,
        id: FuncId,
        args: &'p [Expr],
        want: Want,
    ) -> js::Expr {
        let func = &self.program.funcs[id];
        let at = self.at;
        if super::members::is_member_call(self.program, id, args)
            && let [instance, args @ ..] = args
        {
            // A function of an instance that code holds in its hands, such as a service in a test.
            let mut parts = vec![(instance, Want::Read)];
            parts.extend(args.iter().map(|arg| (arg, Want::Read)));
            let mut values = self.values(&parts);
            let args = values.split_off(1);
            let instance = values.pop().expect("the instance");
            let value = self.call_member(instance, id, args);
            return self.own(value, e.ty, Held::Moved, want);
        }
        if let FuncBody::Intrinsic(name) = &func.body {
            let value = self.call_intrinsic(e, name.as_str(), args);
            let held = self.intrinsic_held(name.as_str());
            return self.own(value, e.ty, held, want);
        }
        let parts = self.arguments(id, args);
        let values = self.values(&parts);
        let value = self.call_with(id, values, e.ty, at);
        self.own(value, e.ty, Held::Moved, want)
    }

    /// How the arguments of a call are given. One that the function could change through a cell is kept.
    pub(super) fn arguments(&mut self, id: FuncId, args: &'p [Expr]) -> Vec<(&'p Expr, Want)> {
        let mut changes = None;
        (args.iter())
            .map(|arg| {
                let mut want = Want::Read;
                if self.types.owns(arg.ty) {
                    let changes = changes.get_or_insert_with(|| self.facts.calls.changes(id));
                    if !changes.is_nothing() && self.is_from(arg, changes) {
                        want = Want::Keep;
                    }
                }
                (arg, want)
            })
            .collect()
    }

    /// Calls a function with values that are there already. An async one gives its steps.
    pub(super) fn call_with(
        &mut self,
        id: FuncId,
        mut args: Vec<js::Expr>,
        ret: TyId,
        at: Span,
    ) -> js::Expr {
        let func = &self.program.funcs[id];
        match &func.body {
            FuncBody::Intrinsic(name) => {
                let types: Vec<TyId> =
                    (func.locals.iter().take(args.len()).map(|local| local.ty)).collect();
                self.intrinsic(
                    name.as_str(),
                    args,
                    &types,
                    ret,
                    super::intrinsics::Known::NOTHING,
                    at,
                )
            }
            FuncBody::Kernel(kernel) => {
                let reference = self.program.kernels[*kernel].reference;
                self.call_with(reference, args, ret, at)
            }
            _ => {
                if self.tasks.needs_owner(id) {
                    let owner = self.owner();
                    args.insert(0, owner);
                }
                let callee = self.func_var(id);
                js::Expr::call(callee.into(), args, at)
            }
        }
    }

    /// A function value.
    pub(super) fn closure(&mut self, e: &'p Expr, id: FuncId, captures: &'p [Expr]) -> js::Expr {
        let made = self.function_value(e, id, captures);
        if self.tasks.is_owned(&self.program.funcs[id]) {
            let owner = self.owner();
            return self.call("owned", vec![owner, made], self.at);
        }
        made
    }

    fn function_value(&mut self, e: &'p Expr, id: FuncId, captures: &'p [Expr]) -> js::Expr {
        let outlives = self.body.uses.as_ref().is_none_or(|uses| uses.outlives(e));
        self.function_with(id, captures, outlives)
    }

    /// A function value that somebody keeps for later.
    pub(super) fn kept_function(&mut self, id: FuncId, captures: &'p [Expr]) -> js::Expr {
        self.function_with(id, captures, true)
    }

    fn function_with(&mut self, id: FuncId, captures: &'p [Expr], outlives: bool) -> js::Expr {
        let func = &self.program.funcs[id];
        let needs_owner = self.tasks.needs_owner(id);
        if self.reads_block(id) {
            // It uses names that a view has bound, so it belongs to the place where it is written.
            let mut slots = Vec::with_capacity(captures.len());
            for (i, capture) in captures.iter().enumerate() {
                let value = self.value(capture, Want::Keep);
                let value = self.stable(func.locals.raw[i].name.as_str(), value);
                slots.push(Slot { value, owns: false });
            }
            let owner = Some(self.owner());
            return self.function(id, &slots, owner).into();
        }
        if captures.is_empty() {
            if !needs_owner && matches!(func.body, FuncBody::Expr(_)) {
                return match outlives && self.reads_changing(id) {
                    true => self.wrapper(id).into(),
                    false => self.func_var(id).into(),
                };
            }
            if matches!(func.body, FuncBody::Extern(..)) {
                return self.func_var(id).into();
            }
            if !matches!(func.body, FuncBody::Expr(_)) {
                return self.wrapper(id).into();
            }
        }
        let mut slots = Vec::with_capacity(captures.len());
        for (i, capture) in captures.iter().enumerate() {
            let is_own = matches!(capture.kind, ExprKind::Local(id)
                if self.body.locals[id.index()].owns && !self.is_changed(id));
            // It has the value from before while the call changes that in place: `board.each(job => … board.jobs …)`.
            let is_changing = self.types.owns(capture.ty)
                && (self.in_call.as_ref()).is_some_and(|all| self.is_from(capture, all));
            // Nobody can change what an immutable variable has for itself.
            let want = if is_changing || outlives && !is_own {
                Want::Keep
            } else {
                Want::Read
            };
            let value = self.value(capture, want);
            let name = func.locals.raw[i].name.as_str();
            let value = self.stable(name, value);
            slots.push(Slot { value, owns: false });
        }
        if !matches!(func.body, FuncBody::Expr(_)) {
            unreachable!("only functions with a body capture something");
        }
        // One of a component is written where its instance is known.
        let owner = (needs_owner || func.owner.is_some()).then(|| self.owner());
        let in_call = self.in_call.take();
        let made = self.function(id, &slots, owner);
        self.in_call = in_call;
        made.into()
    }

    /// Whether a function of the current instance reads names that views bind.
    fn reads_block(&self, id: FuncId) -> bool {
        let func = &self.program.funcs[id];
        let comp = self.body.cells.comp();
        func.owner.is_some_and(|(owner, _)| {
            let cells = &self.program.comps[owner].cells;
            let mut read = func.reads.iter();
            Some(owner) == comp && read.any(|i| cells[mosaic_base::Idx::new(i)].block.is_some())
        })
    }

    /// Whether a function of the current instance reads cells that can change. Whoever keeps such a function has to get another one then,
    /// or nobody would see that it says something else.
    fn reads_changing(&self, id: FuncId) -> bool {
        let func = &self.program.funcs[id];
        let cells = &self.body.cells;
        func.owner
            .is_some_and(|(owner, _)| Some(owner) == cells.comp())
            && (func.reads.iter()).any(|i| cells.bits(mosaic_base::Idx::new(i)).is_some())
    }

    /// The type `Theme`, if the program has it.
    pub(super) fn theme_type(&self) -> mosaic_ir::OpaqueId {
        let found = (self.program.opaques.iter_enumerated())
            .find(|(_, opaque)| opaque.name.as_str() == "Theme");
        found.map_or(mosaic_ir::OpaqueId(u32::MAX), |(id, _)| id)
    }
}
