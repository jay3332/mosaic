//! Calls of functions.

use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, PlaceStep, TyId};

use super::Fun;
use super::args::Want;
use super::place::{Step, Target};
use super::value::{Fx, Own, Val};
use crate::analysis::target;
use crate::context::Param;
use crate::items::Item;
use crate::services::is_test_service;
use crate::types::layout::Repr;
use crate::types::owners::address;

/// How a parameter wants its argument.
pub(crate) const fn want(param: Param) -> Want {
    match param {
        Param::Given => Want::Own,
        Param::Lent | Param::Changed => Want::Pass,
    }
}

impl<'p> Fun<'_, 'p> {
    /// `f(a, b)`
    pub(crate) fn call(&mut self, func: FuncId, args: &'p [Expr], e: &'p Expr) -> Val {
        if args.len() > self.cx.program.funcs[func].params as usize {
            return match self.call_of_value(func, args, None) {
                Some((text, fx)) => self.called(text, e.ty, fx),
                None => Val::constant("0", Own::Plain),
            };
        }
        match &self.cx.program.funcs[func].body {
            FuncBody::Intrinsic(name) if !is_test_service(name.as_str()) => {
                return self.intrinsic(name.as_str(), args, e);
            }
            FuncBody::Extern(library, index) => return self.call_extern(*library, *index, args, e),
            _ => {}
        }
        let callee = target(self.cx.program, func);
        let params = self.cx.params(callee);
        let wants: Vec<_> = args
            .iter()
            .zip(params)
            .map(|(a, p)| (a, want(*p)))
            .collect();
        let vals = self.operands(&wants);
        let fx = self.fx_of(callee);
        self.finish_call(callee, params, vals, args, fx, e.ty)
    }

    /// Calls a function of an instance of a component, given the pointer to it. For an async one, which only starts, `out` is where the result goes,
    /// or empty.
    pub(crate) fn call_on(
        &mut self,
        func: FuncId,
        instance: Option<String>,
        args: &'p [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let callee = target(self.cx.program, func);
        let params = self.cx.params(callee);
        let wants: Vec<_> = (args.iter().zip(params))
            .map(|(a, p)| (a, want(*p)))
            .collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let fx = self.fx_of(callee);
        let (texts, args_fx) = self.arguments(params, vals, args, fx);
        self.need(Item::Func(callee));
        let out = out.filter(|out| !out.is_empty()).map(str::to_owned);
        let all: Vec<String> = instance.into_iter().chain(texts).chain(out).collect();
        let text = format!("{}({})", self.cx.funcs[callee], all.join(", "));
        Some((text, args_fx.and(fx)))
    }

    /// The same for a function that borrows all of its arguments, given its name.
    pub(crate) fn call_text(
        &mut self,
        callee: &str,
        instance: Option<String>,
        args: &'p [Expr],
        out: Option<&str>,
        fx: Fx,
    ) -> Option<(String, Fx)> {
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Pass)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let params = vec![Param::Lent; args.len()];
        let (texts, args_fx) = self.arguments(&params, vals, args, fx);
        let out = out.filter(|out| !out.is_empty()).map(str::to_owned);
        let all: Vec<String> = instance.into_iter().chain(texts).chain(out).collect();
        Some((format!("{callee}({})", all.join(", ")), args_fx.and(fx)))
    }

    fn finish_call(
        &mut self,
        callee: FuncId,
        params: &[Param],
        vals: Vec<Val>,
        args: &[Expr],
        fx: Fx,
        ty: TyId,
    ) -> Val {
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let (texts, args_fx) = self.arguments(params, vals, args, fx);
        let mut all = Vec::new();
        if self.cx.has_instance(callee) {
            let host = self.host;
            all.extend(host.instance(self, callee));
        }
        all.extend(texts);
        self.need(Item::Func(callee));
        let text = format!("{}({})", self.cx.funcs[callee], all.join(", "));
        self.called(text, ty, args_fx.and(fx))
    }

    /// The texts of arguments that were evaluated. What a function borrows from a place that it can change gets an owner first.
    pub(crate) fn arguments(
        &mut self,
        params: &[Param],
        vals: Vec<Val>,
        args: &[Expr],
        callee: Fx,
    ) -> (Vec<String>, Fx) {
        let mut fx = Fx::NONE;
        let mut texts = Vec::new();
        for ((val, arg), param) in vals.into_iter().zip(args).zip(params) {
            let val = if *param == Param::Lent {
                self.kept_from(val, arg.ty, callee)
            } else {
                val
            };
            fx = fx.and(val.fx);
            texts.push(if *param == Param::Given {
                val.text
            } else {
                self.passed(&val, arg.ty)
            });
        }
        (texts, fx)
    }

    /// Makes sure that what `later` does can't take the value away while it is used.
    pub(crate) fn kept_from(&mut self, val: Val, ty: TyId, later: Fx) -> Val {
        if later.moves(val.fx) {
            self.keep_captures(&val.text, later);
        }
        let layout = self.cx.layouts.get(ty);
        let points = layout.by_pointer() || layout.is_pointer();
        if !points || !later.moves(val.fx) || !matches!(val.own, Own::Lent | Own::Plain) {
            return val;
        }
        let held = self.hold(val, ty, false);
        Val {
            own: if held.own == Own::Plain {
                Own::Plain
            } else {
                Own::Lent
            },
            ..held
        }
    }

    /// What a call gives. A call that gives nothing is a statement.
    pub(crate) fn called(&mut self, text: String, ty: TyId, fx: Fx) -> Val {
        if self.cx.is_unit(ty) || self.cx.is_never(ty) {
            self.stmt(&text, fx);
            self.is_dead |= self.cx.is_never(ty);
            return Val::constant("0", Own::Plain);
        }
        if self.cx.layouts.get(ty).counted {
            Val::given(text, fx)
        } else {
            Val::one(text, fx)
        }
    }

    /// `place.change(a)`: a function that changes its `self`.
    pub(crate) fn call_mut(
        &mut self,
        func: FuncId,
        place: &'p Place,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Val {
        if let FuncBody::Intrinsic(name) = &self.cx.program.funcs[func].body {
            return self.intrinsic_mut(name.as_str(), place, args, e);
        }
        let callee = target(self.cx.program, func);
        let params = &self.cx.params(callee)[1..];
        let wants: Vec<_> = args
            .iter()
            .zip(params)
            .map(|(a, p)| (a, want(*p)))
            .collect();
        let (mut to, vals) = self.target(place, &wants);
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        if self.cx.layouts.is_held(to.ty) {
            // The way to it is gone twice.
            self.settle_steps(&mut to, place);
        }
        let fx = self.fx_of(callee);
        let root = Self::root_fx(place.root);
        let (at, way) = self.follow(&to, true);
        // The function changes the place while it borrows these.
        let mut ready = Vec::new();
        for ((val, arg), param) in vals.into_iter().zip(args).zip(params) {
            let val = if *param == Param::Lent {
                self.kept_from(val, arg.ty, root.and(fx))
            } else {
                val
            };
            ready.push(self.before_way(val, arg.ty, &to, way));
        }
        let is_cell = matches!(place.root, PlaceRoot::Cell(_));
        let held = self.cx.layouts.is_held(to.ty).then_some(to.ty);
        let (texts, args_fx) = self.arguments(params, ready, args, Fx::NONE);
        let mut all = Vec::new();
        if self.cx.has_instance(callee) {
            let host = self.host;
            all.extend(host.instance(self, callee));
        }
        self.need(Item::Func(callee));
        let name = self.cx.funcs[callee].clone();
        let whole_fx = to.fx.and(args_fx).and(way).and(fx).and(root);
        if held.is_some() || is_cell && (fx.changes || fx.sees) {
            // What it calls can see the cell, which has its old value until the function returns. A list that lies in a struct is a list of
            // its own for the function.
            let ty = place.ty;
            let is_counted = self.cx.layouts.get(ty).counted;
            let val = Val::place(
                at.clone(),
                if held.is_none() && is_counted {
                    Own::Lent
                } else {
                    Own::Plain
                },
                way,
            );
            let val = held.map_or_else(|| val.clone(), |held| self.listed(&val, held));
            let own = self.hold(val, ty, false);
            all.push(address(&own.text));
            all.extend(texts);
            let result = self.called(format!("{name}({})", all.join(", ")), e.ty, whole_fx);
            let result = if self.gives_nothing(e.ty) || self.is_dead {
                result
            } else {
                self.spill(result, e.ty)
            };
            let own = self.owned(own, ty);
            let own = held.map_or_else(|| own.clone(), |held| self.taken(&own, held));
            self.write(&to, own);
            return result;
        }
        all.push(address(&at));
        all.extend(texts);
        let result = self.called(format!("{name}({})", all.join(", ")), e.ty, whole_fx);
        if !is_cell || self.is_dead {
            return result;
        }
        let result = if self.gives_nothing(e.ty) {
            result
        } else {
            self.spill(result, e.ty)
        };
        self.changed(place.root, &to);
        result
    }

    /// Writes indexes and keys that do something into variables.
    fn settle_steps(&mut self, to: &mut Target<'p>, place: &'p Place) {
        for (step, from) in to.steps.iter_mut().zip(&place.path) {
            if let Step::Index(val, _) | Step::Key(val, _) = step
                && let PlaceStep::Index(e) | PlaceStep::Key(e) = from
                && val.fx.is_active()
            {
                *val = self.spill(val.clone(), e.ty);
            }
        }
    }

    /// `f(a)` where `f` is a value.
    pub(crate) fn call_value(&mut self, callee: &'p Expr, args: &'p [Expr], e: &'p Expr) -> Val {
        if matches!(callee.kind, ExprKind::ViewBlock(_)) {
            // A block of views with its values, which needs no function value.
            return self.host_expr(e);
        }
        let (text, fx) = match self.value_call(callee, args, None) {
            Some(call) => call,
            None => return Val::constant("0", Own::Plain),
        };
        self.called(text, e.ty, fx)
    }

    /// The text of such a call, for an async function with the place of its result.
    pub(crate) fn value_call(
        &mut self,
        callee: &'p Expr,
        args: &'p [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let mut wants = vec![(callee, Want::Lent)];
        wants.extend(args.iter().map(|a| (a, Want::Pass)));
        let mut vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let fx = self.cx.value_fx(callee.ty);
        let func = vals.remove(0);
        let func = self.kept_from(func, callee.ty, fx);
        let is_name = func
            .text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'>'));
        let func = if is_name {
            func
        } else {
            self.spill(func, callee.ty)
        };
        let params = vec![Param::Lent; args.len()];
        let (mut texts, args_fx) = self.arguments(&params, vals, args, fx);
        texts.insert(0, func.text.clone());
        texts.extend(out.map(str::to_owned));
        Some((
            format!("{}->call({})", func.text, texts.join(", ")),
            func.fx.and(args_fx).and(fx),
        ))
    }

    /// Makes sure that a value is evaluated before the way down to a place, which C could do first.
    pub(crate) fn before_way(&mut self, val: Val, ty: TyId, to: &Target<'p>, way: Fx) -> Val {
        let has_index = to.steps.iter().any(|s| !matches!(s, Step::Field(_)));
        let reads_root = Self::root_fx(to.root).moves(val.fx);
        let is_there = val.is_place && matches!(self.cx.layouts.get(ty).repr, Repr::Unit);
        if !is_there && (val.fx.conflicts(way) || (has_index && reads_root)) {
            self.spill(val, ty)
        } else {
            val
        }
    }
}
