//! Calls of functions of the program and of the library.

use std::rc::Rc;

use super::Gen;
use super::expr::*;
use super::own::*;
use crate::ast::*;

impl Gen {
    /// A call of a function of the program that gives this type.
    pub(crate) fn call_of(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let mut fitting = Vec::new();
        for func in &self.callable {
            let f = &self.p.funcs[*func];
            if f.needs.is_some() && !self.effects {
                continue;
            }
            let params: Vec<Id> = f.generics.iter().map(|(id, _)| *id).collect();
            let mut found = Vec::new();
            if unify(&f.result, ty, &params, &mut found) {
                fitting.push((*func, found));
            }
        }
        if fitting.is_empty() {
            return None;
        }
        let (func, found) = self.rng.pick(&fitting).clone();
        self.call(func, found, ty, d)
    }

    /// A call of a function. Some of its type arguments may be known already.
    pub(crate) fn call(
        &mut self,
        func: usize,
        mut found: Vec<(Id, Type)>,
        ty: &Type,
        d: u32,
    ) -> Option<Expr> {
        let generics = self.p.funcs[func].generics.clone();
        let is_rich = |(id, _): &(Id, Option<Bound>)| self.p.asks.iter().any(|(of, _)| of == id);
        if generics.iter().any(is_rich) {
            found = self.instance(func, &found)?;
        }
        for (id, bound) in &generics {
            let given = match found.iter().find(|(x, _)| x == id) {
                Some((_, ty)) => ty.clone(),
                None => {
                    let ty = self.type_with(*bound)?;
                    found.push((*id, ty.clone()));
                    ty
                }
            };
            if !self.meets(&given, *bound) {
                return None;
            }
        }
        let params = self.p.funcs[func].params.clone();
        let mut written = !generics.is_empty() && self.chance(30);
        let mut args = self.args(&params, &found, !generics.is_empty() && !written, d);
        self.arrange(&mut args, &params);
        let types: Vec<Type> = generics
            .iter()
            .map(|(id, _)| {
                found
                    .iter()
                    .find(|(x, _)| x == id)
                    .expect("found")
                    .1
                    .clone()
            })
            .collect();
        let result = self.p.filled(&self.p.funcs[func].result, &found);
        let make = |written, args| {
            Expr::new(
                Kind::Call {
                    func,
                    types: types.clone(),
                    written,
                    args,
                },
                result.clone(),
            )
        };
        let call = make(written, args.clone());
        written |= own(&call) != Own::Fixed;
        // Such a result is expected without its `?`, and a lambda that gives it is looked at after
        // that.
        let is_changed = matches!(ty, Type::Optional(_)) || self.base_of(ty) != *ty;
        written |= is_changed && matches!(self.p.funcs[func].result, Type::Param(_));
        debug_assert_eq!(result, *ty);
        Some(make(written, args))
    }

    /// Arguments for parameters. If the types have to be found from them, they have theirs by
    /// themselves.
    pub(crate) fn args(
        &mut self,
        params: &[Field],
        given: &[(Id, Type)],
        is_open: bool,
        d: u32,
    ) -> Vec<Arg> {
        let mut args = Vec::new();
        for (param, field) in params.iter().enumerate() {
            if field.lent || field.default.is_some() && self.chance(50) {
                continue;
            }
            let ty = self.p.filled(&field.ty, given);
            let is_given = |id: &Id| given.iter().any(|(x, _)| x == id);
            let is_param = field.ty.any(&|t| match t {
                Type::Param(id) => is_given(id),
                Type::Of(..) => true,
                _ => false,
            });
            let value = match &ty {
                Type::Func(from, to) => {
                    let value = self.lambda(from, to, d, false);
                    if is_param && is_open {
                        self.with_types(value)
                    } else {
                        value
                    }
                }
                _ if is_param && is_open => self.fixed_of(&ty, d),
                _ => self.expr(&ty, d),
            };
            args.push(Arg {
                param,
                named: false,
                value,
            });
        }
        args
    }

    /// A lambda whose result has its type by itself.
    pub(crate) fn with_types(&mut self, mut e: Expr) -> Expr {
        if let Kind::Lambda(lambda) = &e.kind {
            let mut lambda = (**lambda).clone();
            lambda.body = match lambda.body {
                Body::Expr(body) => Body::Expr(self.alone(body)),
                Body::Block(mut block) => {
                    for stmt in &mut block {
                        match stmt {
                            Stmt::Return(Some(value)) => *value = self.fixed(value.clone()),
                            Stmt::Expr(Expr {
                                kind: Kind::If(choice),
                                ..
                            }) => {
                                if let Some(Stmt::Return(Some(value))) = choice.then.last_mut() {
                                    *value = self.fixed(value.clone());
                                }
                            }
                            _ => {}
                        }
                    }
                    Body::Block(block)
                }
            };
            e.kind = Kind::Lambda(Rc::new(lambda));
        }
        e
    }

    pub(crate) fn meets(&self, ty: &Type, bound: Option<Bound>) -> bool {
        match bound {
            None => true,
            Some(Bound::Equatable) => self.is_equatable(ty),
            Some(Bound::Hashable) => self.is_hashable(ty),
            Some(Bound::Comparable) => self.is_comparable(ty),
            Some(Bound::Describable) => self.is_describable(ty),
            Some(Bound::Trait(of)) => self.p.has_trait(ty, of),
        }
    }

    pub(super) fn type_with(&mut self, bound: Option<Bound>) -> Option<Type> {
        if let Some(Bound::Trait(_)) = bound {
            let all: Vec<Type> = self
                .p
                .impls
                .iter()
                .filter(|i| Some(i.of) == bound && i.params.is_empty())
                .map(|i| i.ty.clone())
                .collect();
            return (!all.is_empty()).then(|| self.rng.pick(&all).clone());
        }
        Some(self.matching_type(|g, t| g.meets(t, bound)))
    }

    /// A function or computed value of a type of the program that gives this type.
    pub(super) fn method_of(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let mut fitting = Vec::new();
        for (func, f) in self.p.funcs.iter().enumerate() {
            if !matches!(f.mode, Mode::Plain | Mode::Computed | Mode::Static)
                || f.body.is_none() && !matches!(f.owner, Owner::Trait(_))
            {
                continue;
            }
            match f.owner {
                Owner::Type(def) if self.p.types[def].members.contains(&func) => {
                    let mut found = Vec::new();
                    if unify(&f.result, ty, &self.p.types[def].params, &mut found)
                        && self.may_stand(&found)
                    {
                        fitting.push((func, def, found, None));
                    }
                }
                // What only a type parameter or a type of a trait can say is written in `by_trait`.
                Owner::Impl(i)
                    if f.mode == Mode::Plain
                        && f.result == *ty
                        && self.p.impls.get(i).is_some_and(|i| {
                            i.funcs.contains(&func) && i.params.is_empty() && i.types.is_empty()
                        })
                        && !f.params.iter().any(|param| param.ty.any(&Type::is_open)) =>
                {
                    fitting.push((func, 0, Vec::new(), Some(self.p.impls[i].ty.clone())));
                }
                _ => {}
            }
        }
        if fitting.is_empty() {
            return None;
        }
        let (func, def, mut found, of) = self.rng.pick(&fitting).clone();
        let of = match of {
            Some(of) => of,
            None => {
                for id in self.p.types[def].params.clone() {
                    if !found.iter().any(|(x, _)| *x == id) {
                        let asks = self.p.asked(id);
                        let ty = if asks.is_empty() {
                            self.plain_type()
                        } else {
                            self.type_that_has(&asks, &found, 1)?
                        };
                        found.push((id, ty));
                    }
                }
                let args = self.p.types[def].params.iter().map(|id| {
                    found
                        .iter()
                        .find(|(x, _)| x == id)
                        .expect("found")
                        .1
                        .clone()
                });
                Type::Named(def, args.collect())
            }
        };
        let params = self.p.funcs[func].params.clone();
        let (mode, result) = (
            self.p.funcs[func].mode,
            self.p.filled(&self.p.funcs[func].result, &found),
        );
        // Another member of the same type can give a type of a trait, which doesn't say what the type parameter is.
        if result != *ty {
            return None;
        }
        if mode == Mode::Static {
            let generics = self.p.types[def].params.clone();
            let is_open = !generics.is_empty() && self.chance(50);
            // The types can't be written, so they come from the arguments or the result.
            let of_result = self.p.funcs[func].result.clone();
            let says = |id: &Id| {
                of_result.any(&|t| *t == Type::Param(*id)) && !matches!(of_result, Type::Param(_))
            };
            if !is_open && !generics.iter().all(says) {
                return None;
            }
            let mut args = self.args(&params, &found, is_open, d);
            self.arrange(&mut args, &params);
            let call = Expr::new(Kind::TypeCall { of, func, args }, result);
            return (!is_open || own(&call) == Own::Fixed).then_some(call);
        }
        let on = boxed(self.alone_of(&of, d));
        if mode == Mode::Computed {
            return Some(Expr::new(Kind::Computed(on, func), result));
        }
        let mut args = self.args(&params, &found, false, d);
        self.arrange(&mut args, &params);
        Some(Expr::new(Kind::Method { on, func, args }, result))
    }

    /// A call of a function of the library on a value.
    pub(crate) fn lib(&mut self, on: Expr, name: &'static str, args: Vec<Expr>, ty: Type) -> Expr {
        let args = args
            .into_iter()
            .map(|value| LibArg { label: None, value })
            .collect();
        Expr::new(
            Kind::Library {
                on: boxed(on),
                name,
                args: Some(args),
            },
            ty,
        )
    }

    /// A computed value of the library.
    pub(crate) fn lib_value(&mut self, on: Expr, name: &'static str, ty: Type) -> Expr {
        Expr::new(
            Kind::Library {
                on: boxed(on),
                name,
                args: None,
            },
            ty,
        )
    }

    pub(crate) fn static_call(
        &mut self,
        of: Option<Type>,
        name: &'static str,
        args: Vec<Expr>,
        ty: Type,
    ) -> Expr {
        let args = args
            .into_iter()
            .map(|value| LibArg { label: None, value })
            .collect();
        Expr::new(Kind::LibraryStatic { of, name, args }, ty)
    }
}
