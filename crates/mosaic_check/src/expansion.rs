//! Generic code that needs itself with ever larger type arguments, so that no number of copies is enough:
//! `func f<T>(x: T) => f([x])`.
//!
//! Each type parameter leads to those of the functions that are called with it. A circle on which one of the steps puts the
//! parameter into a larger type never ends. Types with type parameters lead to those of their fields in the same way.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, CompUse, EnumId, Expr, ExprKind, FuncBody, FuncId, Program, StructId, Ty, TyId,
};

use crate::checker::Checker;
use crate::hash::{Map, Set};

/// Something with type parameters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Generic {
    Func(FuncId),
    Struct(StructId),
    Enum(EnumId),
    Comp(CompId),
}

/// One type parameter.
type Param = (Generic, u32);

/// The use of something generic in the code or the fields of something else.
struct Step {
    from: Param,
    to: Param,
    /// The type argument.
    arg: TyId,
    /// The argument is larger than the parameter.
    grows: bool,
    span: Span,
}

impl Checker<'_> {
    /// Reports generic code that would need infinitely many copies.
    pub fn endless_copies(&mut self) {
        let mut steps = Vec::new();
        for (id, func) in self.program.funcs.iter_enumerated() {
            // Lambdas are looked at as parts of the functions around them.
            if !func.generics.is_empty() && func.captures == 0 {
                let mut calls = Calls {
                    program: &self.program,
                    from: Generic::Func(id),
                    seen: Set::default(),
                    steps: &mut steps,
                };
                calls.func(id);
            }
        }
        for (id, of) in self.program.structs.iter_enumerated() {
            if !of.generics.is_empty() {
                for field in &of.fields {
                    types(
                        &self.program,
                        Generic::Struct(id),
                        field.ty,
                        of.span,
                        &mut steps,
                    );
                }
            }
        }
        for (id, of) in self.program.enums.iter_enumerated() {
            if !of.generics.is_empty() {
                for (_, ty) in of.cases.iter().flat_map(|c| &c.payload) {
                    types(&self.program, Generic::Enum(id), *ty, of.span, &mut steps);
                }
            }
        }
        for (id, of) in self.program.comps.iter_enumerated() {
            if !of.generics.is_empty() {
                let mut calls = Calls {
                    program: &self.program,
                    from: Generic::Comp(id),
                    seen: Set::default(),
                    steps: &mut steps,
                };
                calls.component(of);
            }
        }
        if !steps.iter().any(|s| s.grows) {
            return;
        }
        let mut next: Map<Param, Vec<Param>> = Map::default();
        for step in &steps {
            next.entry(step.from).or_default().push(step.to);
        }
        let mut reported: Set<Generic> = Set::default();
        for step in steps.iter().filter(|s| s.grows) {
            let Some(circle) = way(&next, step.to, step.from) else {
                continue;
            };
            if circle.iter().any(|(generic, _)| reported.contains(generic)) {
                continue;
            }
            reported.extend(circle.iter().map(|(generic, _)| *generic));
            let (name, params) = match step.from.0 {
                Generic::Func(id) => {
                    let func = &self.program.funcs[id];
                    (func.name, &func.generics)
                }
                Generic::Struct(id) => {
                    let of = &self.program.structs[id];
                    (of.name, &of.generics)
                }
                Generic::Enum(id) => {
                    let of = &self.program.enums[id];
                    (of.name, &of.generics)
                }
                Generic::Comp(id) => {
                    let of = &self.program.comps[id];
                    (of.name, &of.generics)
                }
            };
            let param = params[step.from.1 as usize].name;
            let shown = self.show(step.arg);
            let diagnostic = Diagnostic::error(
                "generic.infinite",
                step.span,
                format!(
                    "`{name}` needs itself with ever larger types: with `{shown}` for `{param}`, and so on"
                ),
            );
            self.report(diagnostic.note(
                "generic code is copied for each type that it is used with, so it can only use itself with the same types, or a fixed set of them",
            ));
        }
    }
}

/// The parameters on a way from one to another.
fn way(next: &Map<Param, Vec<Param>>, from: Param, to: Param) -> Option<Vec<Param>> {
    let mut before: Map<Param, Param> = Map::default();
    let mut open = vec![from];
    while let Some(at) = open.pop() {
        if at == to {
            let mut path = vec![at];
            let mut at = at;
            while at != from {
                at = before[&at];
                path.push(at);
            }
            return Some(path);
        }
        for further in next.get(&at).into_iter().flatten() {
            if *further != from && !before.contains_key(further) {
                before.insert(*further, at);
                open.push(*further);
            }
        }
    }
    None
}

/// The type parameters that occur in a type.
fn params_in(program: &Program, ty: TyId, found: &mut Vec<u32>) {
    match program.types.get(ty) {
        Ty::Param(i, _) => found.push(*i),
        Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => params_in(program, *t, found),
        Ty::Map(k, v) => {
            params_in(program, *k, found);
            params_in(program, *v, found);
        }
        Ty::Tuple(parts) | Ty::Struct(_, parts) | Ty::Enum(_, parts) => {
            for part in parts {
                params_in(program, *part, found);
            }
        }
        Ty::Func { params, ret, .. } => {
            for part in params.iter().chain([ret]) {
                params_in(program, *part, found);
            }
        }
        _ => {}
    }
}

/// The steps that come from type arguments.
fn arguments(
    program: &Program,
    from: Generic,
    to: Generic,
    args: &[TyId],
    span: Span,
    steps: &mut Vec<Step>,
) {
    for (i, arg) in args.iter().enumerate() {
        let mut params = Vec::new();
        params_in(program, *arg, &mut params);
        params.sort_unstable();
        params.dedup();
        let grows = !matches!(program.types.get(*arg), Ty::Param(..));
        steps.extend(params.into_iter().map(|param| Step {
            from: (from, param),
            to: (to, i as u32),
            arg: *arg,
            grows,
            span,
        }));
    }
}

/// The steps from the parameters of a type to those of the types in a field.
fn types(program: &Program, from: Generic, ty: TyId, span: Span, steps: &mut Vec<Step>) {
    match program.types.get(ty) {
        Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => {
            types(program, from, *t, span, steps)
        }
        Ty::Map(k, v) => {
            types(program, from, *k, span, steps);
            types(program, from, *v, span, steps);
        }
        Ty::Tuple(parts) => {
            for part in parts {
                types(program, from, *part, span, steps);
            }
        }
        Ty::Struct(id, args) => {
            arguments(program, from, Generic::Struct(*id), args, span, steps);
            for arg in args {
                types(program, from, *arg, span, steps);
            }
        }
        Ty::Enum(id, args) => {
            arguments(program, from, Generic::Enum(*id), args, span, steps);
            for arg in args {
                types(program, from, *arg, span, steps);
            }
        }
        Ty::Func { params, ret, .. } => {
            for part in params.iter().chain([ret]) {
                types(program, from, *part, span, steps);
            }
        }
        _ => {}
    }
}

/// Collects calls in the code of a function and its lambdas, or in the views and other code of a component.
struct Calls<'p> {
    program: &'p Program,
    from: Generic,
    seen: Set<FuncId>,
    steps: &'p mut Vec<Step>,
}

impl Calls<'_> {
    fn func(&mut self, id: FuncId) {
        if !self.seen.insert(id) {
            return;
        }
        if let FuncBody::Expr(body) = &self.program.funcs[id].body {
            self.expr(body);
        }
    }

    fn call(&mut self, func: FuncId, args: &[TyId], span: Span) {
        arguments(
            self.program,
            self.from,
            Generic::Func(func),
            args,
            span,
            self.steps,
        );
    }
}

impl Visitor for Calls<'_> {
    fn comp_use(&mut self, usage: &CompUse) {
        let to = Generic::Comp(usage.comp);
        arguments(
            self.program,
            self.from,
            to,
            &usage.type_args,
            usage.span,
            self.steps,
        );
        read::walk_comp_use(self, usage);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, args, _) | ExprKind::CallMut(func, args, ..) => {
                self.call(*func, args, e.span);
            }
            ExprKind::Closure(func, _) | ExprKind::Background(func, _) => self.func(*func),
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
