//! Finding the function a call through a trait means.

use mosaic_base::{BitSet, Diagnostic, IndexVec, Span};

use super::{Args, Mono};
use crate::{
    Arm, BinaryOp, Const, Conversion, Dim, Expr, ExprKind, Func, FuncBody, FuncId, GenericParam,
    Local, LocalId, Origin, Pattern, TraitId, Ty, TyId, TypeTable, print,
};

/// An implementation by its place in [`crate::Program::impls`], with what its type parameters are.
pub(super) type Found = Option<(usize, Vec<TyId>)>;

/// Cases of the standard library's `Order`.
const LESS: u32 = 0;
const EQUAL: u32 = 1;
const GREATER: u32 = 2;

impl Mono<'_> {
    /// The function that implements a trait's function for a type, and the type whose implementation it is: `self_ty` or, for a
    /// refinement type, one it narrows.
    pub(super) fn implementation(
        &mut self,
        of: TraitId,
        args: &[TyId],
        method: u32,
        self_ty: TyId,
        type_args: &[TyId],
        at: Span,
    ) -> (FuncId, TyId) {
        if let Some(found) = self.find(of, args, self_ty) {
            let (index, mut params) = found;
            let declared = self.old.traits[of].methods[method as usize];
            let own = self.old.impls[index].methods[method as usize];
            let args = if own == declared {
                // The trait's default.
                Args {
                    params: args.iter().chain(type_args).copied().collect(),
                    self_ty: Some(self_ty),
                }
            } else {
                params.extend(type_args);
                Args {
                    params,
                    self_ty: None,
                }
            };
            return (self.func_id(own, &args, at), self_ty);
        }
        if self.is_binary(of)
            && let Some(made) = self.built_in(of, method, self_ty, at)
        {
            return (made, self_ty);
        }
        if let Ty::Refined(id) = self.new.types.get(self_ty) {
            let base = self.new.refined[*id].base;
            return self.implementation(of, args, method, base, type_args, at);
        }
        if let Some(made) = self.built_in(of, method, self_ty, at) {
            return (made, self_ty);
        }
        let name = self.old.traits[of].name;
        let ty = print::ty(&self.new, self_ty);
        self.fail(Diagnostic::error(
            "generic.missing",
            at,
            format!("`{ty}` doesn't implement `{name}`."),
        ));
        (FuncId(0), self_ty)
    }

    /// The implementation of a trait for a type, with what its type parameters are.
    fn find(&mut self, of: TraitId, args: &[TyId], ty: TyId) -> Found {
        let key = (of, args.to_vec(), ty);
        if let Some(found) = self.found.get(&key) {
            return found.clone();
        }
        let mut best: Found = None;
        for index in self.impls[of.0 as usize].clone() {
            let implementation = &self.old.impls[index];
            let (pattern, patterns) = (implementation.ty, implementation.args.clone());
            let generics = implementation.generics.clone();
            let bounds: Vec<_> = generics.iter().map(|g| g.bounds.clone()).collect();
            let mut bound = vec![None; bounds.len()];
            if !self.unify(pattern, ty, &mut bound) || !self.unify_all(&patterns, args, &mut bound)
            {
                continue;
            }
            self.fill_types(&generics, &mut bound);
            let Some(params) = bound.into_iter().collect::<Option<Vec<TyId>>>() else {
                continue;
            };
            let env = Args {
                params,
                self_ty: None,
            };
            let holds = env
                .params
                .clone()
                .iter()
                .zip(&bounds)
                .all(|(param, bounds)| {
                    bounds.iter().all(|(of, args)| {
                        let args: Vec<TyId> = args
                            .iter()
                            .map(|a| self.ty(*a, &env, Span::default()))
                            .collect();
                        self.implements(*of, &args, *param)
                    })
                });
            // `extend List<string>` is meant before `extend<T> List<T>`.
            if holds
                && best
                    .as_ref()
                    .is_none_or(|(_, b)| env.params.len() < b.len())
            {
                best = Some((index, env.params));
            }
        }
        self.found.insert(key, best.clone());
        best
    }

    /// Finds the type parameters for the types of traits, which follow from others: `S.Item` from `S`.
    fn fill_types(&mut self, generics: &[GenericParam], found: &mut [Option<TyId>]) {
        for (i, param) in generics.iter().enumerate() {
            if let (Origin::Of { param, of, index }, None) = (param.origin, found[i])
                && let Some(ty) = found[param as usize]
            {
                // The written type arguments say which one is meant if there are several.
                let bounds = &generics[param as usize].bounds;
                let bound = bounds.iter().find(|(id, args)| {
                    let own = args.get(index as usize).map(|a| self.old.types.get(*a));
                    *id == of && matches!(own, Some(Ty::Param(n, _)) if *n as usize == i)
                });
                let declared = &self.old.traits[of].generics;
                let written = declared.iter().filter(|g| g.is_written()).count();
                let mut wanted = Vec::new();
                if let Some((_, args)) = bound {
                    let env = Args {
                        params: found
                            .iter()
                            .map(|ty| ty.unwrap_or(TypeTable::ERROR))
                            .collect(),
                        self_ty: None,
                    };
                    let args = args[..written].to_vec();
                    wanted = args
                        .iter()
                        .map(|a| self.ty(*a, &env, Span::default()))
                        .collect();
                }
                found[i] = self.type_of_trait(of, &wanted, index, ty);
            }
        }
    }

    /// The type argument with a number that a type gives a trait, where the first ones are `wanted`.
    fn type_of_trait(
        &mut self,
        of: TraitId,
        wanted: &[TyId],
        index: u32,
        ty: TyId,
    ) -> Option<TyId> {
        for i in self.impls[of.0 as usize].clone() {
            let implementation = &self.old.impls[i];
            let (pattern, patterns) = (implementation.ty, implementation.args.clone());
            let generics = implementation.generics.clone();
            let mut bound = vec![None; generics.len()];
            if !self.unify(pattern, ty, &mut bound)
                || !self.unify_all(&patterns[..wanted.len()], wanted, &mut bound)
            {
                continue;
            }
            self.fill_types(&generics, &mut bound);
            let Some(params) = bound.into_iter().collect::<Option<Vec<TyId>>>() else {
                continue;
            };
            let env = Args {
                params,
                self_ty: None,
            };
            return Some(self.ty(patterns[index as usize], &env, Span::default()));
        }
        match self.new.types.get(ty) {
            Ty::Refined(id) => {
                let base = self.new.refined[*id].base;
                self.type_of_trait(of, wanted, index, base)
            }
            _ => None,
        }
    }

    fn implements(&mut self, of: TraitId, args: &[TyId], ty: TyId) -> bool {
        // Traits without functions, such as `Equatable`, hold for structures; the checker has made sure.
        if self.old.traits[of].methods.is_empty() || self.find(of, args, ty).is_some() {
            return true;
        }
        if self.is_binary(of) {
            return self.binary_size(ty, Span::default()).is_some();
        }
        // The checker has made sure of that too.
        if self.is_hashed(of) {
            return true;
        }
        match self.new.types.get(ty) {
            Ty::Refined(id) => {
                let base = self.new.refined[*id].base;
                self.implements(of, args, base)
            }
            Ty::Tuple(parts) if self.old.traits[of].name == "Comparable" => {
                let parts = parts.clone();
                parts.iter().all(|p| self.implements(of, args, *p))
            }
            ty => self.has_built_in(of, ty),
        }
    }

    fn has_built_in(&self, of: TraitId, ty: &Ty) -> bool {
        let known = matches!(
            self.old.traits[of].name.as_str(),
            "Comparable" | "Describable"
        );
        known
            && matches!(
                ty,
                Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Str | Ty::Char | Ty::Bool
            )
    }

    /// Makes `compare` or `describe` for a type that has it without an implementation.
    fn built_in(&mut self, of: TraitId, method: u32, ty: TyId, at: Span) -> Option<FuncId> {
        if let Some(made) = self.made.get(&(of, method, ty)) {
            return Some(*made);
        }
        if self.is_binary(of) {
            return self.binary(of, method, ty, at);
        }
        if self.is_hashed(of) {
            return Some(self.hashed(of, method, ty, at));
        }
        let declared = &self.old.traits[of];
        let name = declared.name;
        if declared.methods.len() != 1 || method != 0 {
            return None;
        }
        let actual = self.new.types.get(ty).clone();
        let compares = name == "Comparable";
        let tuple = matches!(actual, Ty::Tuple(_)) && compares;
        if !tuple && !self.has_built_in(of, &actual) {
            return None;
        }
        let old_ret = self.old.funcs[declared.methods[0]].ret;
        let ret = self.ty(old_ret, &Args::default(), at);
        let called = if compares { "compare" } else { "describe" };
        let id = self.new.funcs.push(Func {
            name: format!("{}.{called}", print::ty(&self.new, ty))
                .as_str()
                .into(),
            span: at,
            owner: None,
            generics: Vec::new(),
            locals: params(ty, if compares { 2 } else { 1 }, at),
            captures: 0,
            params: if compares { 2 } else { 1 },
            defaults: Vec::new(),
            inout_self: false,
            ret,
            is_async: false,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: true,
        });
        // A tuple never contains itself, but this also stops the search for the parts from starting over.
        self.made.insert((of, method, ty), id);
        let e = |kind, ty| Expr::new(kind, ty, at);
        let local = |i| e(ExprKind::Local(LocalId(i)), ty);
        let body = match (&actual, compares) {
            (_, false) => e(
                ExprKind::Convert(Conversion::ToString, Box::new(local(0))),
                TypeTable::STR,
            ),
            (Ty::Tuple(parts), true) => self.compare_parts(of, parts, ret, local, at)?,
            (Ty::Float32 | Ty::Dim(_), true) if actual != Ty::Dim(Dim::Bytes) => {
                // NaN has a place in the order, which only the implementation for `float` knows.
                let wide = |i| {
                    let value = Box::new(local(i));
                    let kind = if actual == Ty::Float32 {
                        ExprKind::Convert(Conversion::FloatToFloat, value)
                    } else {
                        let one = e(ExprKind::Const(Const::Float(1.0)), ty);
                        ExprKind::Binary(BinaryOp::Div, value, Box::new(one))
                    };
                    e(kind, TypeTable::FLOAT)
                };
                let (func, _) = self.implementation(of, &[], 0, TypeTable::FLOAT, &[], at);
                e(
                    ExprKind::Call(func, Vec::new(), vec![wide(0), wide(1)]),
                    ret,
                )
            }
            (_, true) => {
                let test = |op, then, or_else| {
                    let both = ExprKind::Binary(op, Box::new(local(0)), Box::new(local(1)));
                    let cond = Box::new(e(both, TypeTable::BOOL));
                    e(
                        ExprKind::If(cond, Box::new(then), Some(Box::new(or_else))),
                        ret,
                    )
                };
                let case = |i| e(ExprKind::Variant(i, Vec::new()), ret);
                let same_or_more = test(BinaryOp::Gt, case(GREATER), case(EQUAL));
                test(BinaryOp::Lt, case(LESS), same_or_more)
            }
        };
        self.new.funcs[id].body = FuncBody::Expr(body);
        Some(id)
    }

    /// Compares tuples by the first part that differs.
    fn compare_parts(
        &mut self,
        of: TraitId,
        parts: &[TyId],
        ret: TyId,
        whole: impl Fn(u32) -> Expr,
        at: Span,
    ) -> Option<Expr> {
        let e = |kind, ty| Expr::new(kind, ty, at);
        let mut body = e(ExprKind::Variant(EQUAL, Vec::new()), ret);
        for (i, part) in parts.iter().enumerate().rev() {
            let side = |n| e(ExprKind::Field(Box::new(whole(n)), i as u32), *part);
            let call = self.call_implementation(of, 0, *part, vec![side(0), side(1)], ret, at);
            if i + 1 == parts.len() {
                body = call;
                continue;
            }
            let arm = |case, body| Arm {
                pattern: Pattern::Variant(case, Vec::new()),
                guard: None,
                body,
            };
            let less = e(ExprKind::Variant(LESS, Vec::new()), ret);
            let greater = e(ExprKind::Variant(GREATER, Vec::new()), ret);
            let arms = vec![arm(LESS, less), arm(EQUAL, body), arm(GREATER, greater)];
            body = e(ExprKind::Match(Box::new(call), arms), ret);
        }
        self.error.is_none().then_some(body)
    }

    /// Calls a trait's function without type arguments whose values are all of the implementing type.
    pub(super) fn call_implementation(
        &mut self,
        of: TraitId,
        method: u32,
        ty: TyId,
        values: Vec<Expr>,
        ret: TyId,
        at: Span,
    ) -> Expr {
        let (func, found) = self.implementation(of, &[], method, ty, &[], at);
        let values = values
            .into_iter()
            .map(|v| self.unrefined(v, found))
            .collect();
        Expr::new(ExprKind::Call(func, Vec::new(), values), ret, at)
    }

    /// Converts a value of a refinement type to `base`, one of those it narrows.
    pub(super) fn unrefined(&self, mut value: Expr, base: TyId) -> Expr {
        while value.ty != base {
            let Ty::Refined(id) = self.new.types.get(value.ty) else {
                break;
            };
            let (ty, span) = (self.new.refined[*id].base, value.span);
            let kind = ExprKind::Convert(Conversion::Refine, Box::new(value));
            value = Expr::new(kind, ty, span);
        }
        value
    }
}

fn params(ty: TyId, count: usize, span: Span) -> IndexVec<LocalId, Local> {
    ["self", "other"][..count]
        .iter()
        .map(|name| Local {
            name: (*name).into(),
            ty,
            mutable: false,
            span,
        })
        .collect()
}
