//! Functions: their start, calls, and functions as values.

use mosaic_c::Param;
use mosaic_ir::{
    Cell, CellKind, CompId, Component, Expr, ExprKind, FuncBody, FuncId, LocalId, Place as Path,
    ServiceId, Ty as IrTy, TyId, TypeTable,
};

use super::fun::{At, Fun, Home, Own, Val};
use super::{Made, Res};
use crate::core::Core;
use crate::form::{Arg, Callee, Name, Num, Op, Place, StmtKind, Ty};

impl<'p> Fun<'_, 'p> {
    /// Writes a function of the program.
    pub fn function(&mut self, func: FuncId) -> Res<()> {
        let program = self.low.cx.program;
        let f = &program.funcs[func];
        self.go_to(f.span);
        if f.is_async {
            return self.missing("async functions");
        }
        if self.low.cx.has_instance(func) {
            return self.missing("functions of components");
        }
        let body = match &f.body {
            FuncBody::Expr(body) => body,
            FuncBody::Intrinsic(name) => {
                return self.missing(format!("the function `{name}` of the library"));
            }
            FuncBody::Extern(..) => return self.missing("functions of a foreign library"),
            _ => return self.missing("a function without a body"),
        };
        self.locals = Some(&f.locals);
        self.known(f.ret)?;
        for i in 0..f.captures + f.params {
            self.known(f.locals[LocalId(i)].ty)?;
        }
        self.result_param(f.ret);
        if f.captures > 0 {
            let value = self.param(Ty::Num(Num::Ptr), false, TypeTable::VOID);
            for (i, (_, at)) in self.low.captures(func).0.into_iter().enumerate() {
                let place = Place::new(Arg::Var(value), at as i32);
                self.set_home(LocalId(i as u32), Home::Place(place));
            }
        }
        let params = self.low.params(func);
        for (i, how) in params.iter().enumerate() {
            self.local_param(LocalId(f.captures + i as u32), *how);
        }
        if self.low.cx.analysis.recursive[func] {
            self.check_depth();
        }
        let all = (0..f.captures).map(|_| Param::Lent).chain(params);
        for (i, how) in all.enumerate() {
            self.own_param(LocalId(i as u32), how);
        }
        self.body(body, f.ret)
    }

    /// A parameter that the function changes for itself gets a variable of its own.
    fn own_param(&mut self, id: LocalId, how: Param) {
        let ty = self.local_ty(id);
        let is_large = self.low.types.num(ty).is_none();
        let is_own = match how {
            Param::Changed => true,
            Param::Given => self.low.types.counted(ty) || !is_large,
            Param::Lent | Param::Part => {
                !is_large && !self.low.types.counted(ty) && self.is_var(id)
            }
        };
        if is_own || !self.local_use(id).is_changed {
            return;
        }
        let val = match self.home(id) {
            Home::Var(var) => Val {
                own: Own::Lent,
                ..self.fresh(var)
            },
            Home::Place(place) => self.read(place, ty, Own::Lent),
        };
        let var = self.declare(id, 0);
        self.fill_var(var, val, ty);
    }

    fn is_var(&self, id: LocalId) -> bool {
        matches!(self.home(id), Home::Var(_))
    }

    /// How a value is given to a function.
    pub fn pass(&mut self, val: Val, ty: TyId, how: Param) -> Arg {
        if how != Param::Given || !self.low.types.counted(ty) {
            return self.lent_arg(val);
        }
        if let At::Num(_) = val.at {
            return self.take(val, ty);
        }
        let whole = match val.own {
            Own::Has(var) if self.fresh(var).at == val.at => val,
            _ => self.hold(val, ty),
        };
        let Own::Has(var) = whole.own else {
            unreachable!("a value in a variable of its own")
        };
        self.give(var)
    }

    /// `f(a, b)`
    pub fn call(&mut self, func: FuncId, args: &'p [Expr], e: &'p Expr) -> Res<Val> {
        if let FuncBody::Intrinsic(name) = &self.low.cx.program.funcs[func].body {
            return self.intrinsic(name.as_str(), args, e);
        }
        let params = self.low.params(self.low.target(func));
        let wants: Vec<_> = (args.iter().zip(&params))
            .map(|(a, how)| (a, *how == Param::Given))
            .collect();
        let vals = self.operands(&wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let passed = (vals.into_iter().zip(args).zip(params))
            .map(|((val, arg), how)| self.pass(val, arg.ty, how))
            .collect();
        let to = Callee::Func(self.low.func(func));
        Ok(self.called(to, passed, e.ty))
    }

    /// The component that a service is everywhere in the program.
    fn service(&self, service: ServiceId) -> Option<CompId> {
        let cx = self.low.cx;
        match cx.services.implementations(cx.program, service)[..] {
            [comp] => Some(comp),
            _ => None,
        }
    }

    /// The function behind `cli.print`, if it needs no instance of the service. Such a one is called like any other.
    pub fn service_method(&self, service: ServiceId, method: u32) -> Option<FuncId> {
        let cx = self.low.cx;
        let comp = &cx.program.comps[self.service(service)?];
        if !is_quiet(comp, cx.program.services[service].is_library) {
            return None;
        }
        let implements = comp.implements.as_ref()?;
        let func = implements.methods[method as usize];
        (!cx.has_instance(func) && !cx.program.funcs[func].is_async).then_some(func)
    }

    /// `cli.arguments`: a computed value that only calls functions which need no instance. There is none that could keep it, so it is computed each
    /// time. It is pure, and what it asks the system stays the same.
    pub fn service_cell(&mut self, service: ServiceId, cell: u32, ty: TyId) -> Res<Val> {
        let program = self.low.cx.program;
        let comp = self.service(service);
        let cell = comp.and_then(|comp| {
            let cell = program.comps[comp].implements.as_ref()?.cells[cell as usize];
            let is_computed = matches!(program.comps[comp].cells[cell].kind, CellKind::Computed(_));
            (program.services[service].is_library && is_computed).then_some((comp, cell))
        });
        let Some((comp, cell)) = cell else {
            return self.missing("services with a state");
        };
        self.known(ty)?;
        let room = self.new_room(ty);
        let call = self.made(Made::Computed(comp, cell), vec![Arg::Var(room)]);
        self.push(StmtKind::Call(call));
        Ok(self.moved_out(Place::new(Arg::Var(room), 0), ty))
    }

    /// `place.change(a)`: a function that changes its `self`.
    pub fn call_mut(
        &mut self,
        func: FuncId,
        place: &'p Path,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Res<Val> {
        self.known(place.ty)?;
        if let FuncBody::Intrinsic(name) = &self.low.cx.program.funcs[func].body {
            return self.intrinsic_mut(name.as_str(), place, args, e);
        }
        let params = self.low.params(self.low.target(func)).split_off(1);
        let wants: Vec<_> = (args.iter().zip(&params))
            .map(|(a, how)| (a, *how == Param::Given))
            .collect();
        let (target, vals) = self.target(place, &wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let vals = self.all_apart(vals, args, target.root);
        let mut passed: Vec<_> = (vals.into_iter().zip(args).zip(params))
            .map(|((val, arg), how)| self.pass(val, arg.ty, how))
            .collect();
        let to = Callee::Func(self.low.func(func));
        self.changing(&target, |f, address, _| {
            passed.insert(0, address);
            Ok(f.called(to, passed, e.ty))
        })
    }

    /// The function changes a place while it borrows these values, so they can't be parts of it.
    pub fn all_apart(&mut self, vals: Vec<Val>, args: &[Expr], root: LocalId) -> Vec<Val> {
        (vals.into_iter().zip(args))
            .map(|(val, arg)| self.apart(val, arg.ty, root))
            .collect()
    }

    /// `f(a)` where `f` is a value.
    pub fn call_value(&mut self, callee: &'p Expr, args: &'p [Expr], e: &'p Expr) -> Res<Val> {
        let mut wants = vec![(callee, false)];
        wants.extend(args.iter().map(|a| (a, false)));
        let mut vals = self.operands(&wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let func = Self::number(vals.remove(0));
        let base = self.low.cx.layouts.base(callee.ty);
        let IrTy::Func { params, ret, .. } = self.low.cx.program.types.get(base) else {
            return self.missing("this function value");
        };
        let sign = self.low.value_sign(params, *ret);
        let mut passed = vec![func];
        passed.extend(vals.into_iter().map(|val| self.lent_arg(val)));
        let code = self.load(Num::Ptr, Place::new(func, 16));
        Ok(self.called(Callee::Value(code, sign), passed, e.ty))
    }

    /// `(x) => x + n`
    pub fn closure(&mut self, func: FuncId, captures: &'p [Expr], e: &'p Expr) -> Res<Val> {
        if self.low.cx.has_instance(func) {
            return self.missing("functions of components");
        }
        if captures.is_empty() {
            return Ok(Val::num(Self::data(self.low.value_of(func, e.ty))));
        }
        let keeps = self.outlives(e);
        let wants: Vec<_> = captures.iter().map(|c| (c, keeps)).collect();
        let vals = self.operands(&wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let layout = self.low.closure_layout(func);
        let piece = self.piece_of(layout, 1, false, TypeTable::VOID);
        let place = Place::new(Arg::Var(piece), 0);
        let kind = if keeps {
            Self::data(self.low.closure_kind(func))
        } else {
            Arg::Int(0)
        };
        let code = Arg::Of(Name::Func(self.low.func(func)));
        self.store(Num::I32, place, Arg::Int(1));
        self.store(Num::Ptr, place.plus(8), kind);
        self.store(Num::Ptr, place.plus(16), code);
        let mut borrowed = Vec::new();
        for ((ty, at), val) in self.low.captures(func).0.into_iter().zip(vals) {
            let to = place.plus(at);
            if !keeps && val.root.is_some() && val.own == Own::Lent {
                borrowed.push((val, ty));
            }
            match (keeps, val.at) {
                (true, _) => self.put(to, val, ty),
                // It is only called until this operation is done. What it borrows can change before that, see `keep_captures`.
                (false, At::Num(arg)) => {
                    let num = self.low.types.num(ty).expect("a number");
                    self.store(num, to, arg);
                }
                (false, At::Mem(from)) => {
                    let of = self.low.types.of(ty);
                    self.push(StmtKind::Copy { to, from, of });
                }
            }
        }
        if !keeps {
            self.borrowed.insert(piece, borrowed);
            return Ok(Val::num(Arg::Var(piece)));
        }
        let call = Self::core(Core::mosc_fn_new, vec![Arg::Var(piece)]);
        let value = self.owned(e.ty, Op::Call(call));
        Ok(self.fresh(value))
    }

    /// Gives a second owner to what a function value on the stack borrows from locals that change while it is used. Otherwise a list would be
    /// changed in place, and the function would see that, though it has the values from before.
    pub fn keep_captures(&mut self, val: Val, changes: impl Fn(&Self, LocalId) -> bool) {
        let At::Num(Arg::Var(piece)) = val.at else {
            return;
        };
        let Some(borrowed) = self.borrowed.remove(&piece) else {
            return;
        };
        let (change, stay): (Vec<_>, Vec<_>) = (borrowed.into_iter())
            .partition(|(val, _)| val.root.is_some_and(|root| changes(self, root)));
        self.borrowed.insert(piece, stay);
        for (val, ty) in change {
            self.hold(val, ty);
        }
    }
}

/// Whether nobody can tell that a service was never made: nothing in it runs by itself, neither at its start nor later. Those of the library have
/// first values that say nothing and never stop.
fn is_quiet(comp: &Component, is_library: bool) -> bool {
    let is_quiet = |cell: &Cell| match &cell.kind {
        CellKind::State(first) => is_library || matches!(first.expr.kind, ExprKind::Const(_)),
        CellKind::Async { .. } | CellKind::LastValue(_) => false,
        _ => true,
    };
    comp.watches.is_empty() && comp.mounts.is_empty() && comp.cells.iter().all(is_quiet)
}
