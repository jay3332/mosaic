//! Calls: of functions, methods, services, values and types, and functions as values.

use mosaic_base::{IndexVec, Symbol};
use mosaic_ir::builder::{self, discard, make};
use mosaic_ir::{
    BinaryOp, CellKind, Const, ContextId, Expr, ExprKind, FuncId, LocalId, Render, ServiceId,
    StmtKind, Ty, TyId, TypeTable as T,
};
use mosaic_syntax::ast::{self, ArgKind};

use super::lower::{Env, Lower};

type With = Vec<(ast::Ident, Option<ast::Expr>)>;
type Codes<Id> = Vec<(Id, mosaic_ir::Code)>;

/// The names and values that a call is given.
pub type Args<'a> = Vec<(Option<Symbol>, &'a ast::Expr)>;

fn plain(args: Option<&Vec<ast::Arg>>) -> Args<'_> {
    let value = |arg: &'_ ast::Arg| match &arg.kind {
        ArgKind::Value { name, .. } => name.map(|name| name.name),
        other => panic!("not a value: {other:?}"),
    };
    let args = args.into_iter().flatten();
    args.map(|arg| match &arg.kind {
        ArgKind::Value { value: e, .. } => (value(arg), e),
        _ => unreachable!(),
    })
    .collect()
}

impl Lower {
    pub(super) fn task(&mut self, ty: TyId, is_async: bool) -> TyId {
        if is_async {
            self.b.ty(Ty::Task(ty))
        } else {
            ty
        }
    }

    /// Values for parameters, in their order.
    pub(super) fn arguments(
        &mut self,
        env: &mut Env,
        args: &Args<'_>,
        params: &[(Symbol, TyId)],
    ) -> Vec<Expr> {
        let place = |i: usize, name: Symbol| {
            args.iter()
                .position(|(given, _)| *given == Some(name))
                .or_else(|| args.get(i).filter(|(given, _)| given.is_none()).map(|_| i))
        };
        let given = params
            .iter()
            .enumerate()
            .filter_map(|(i, (name, ty))| Some((args[place(i, *name)?].1, *ty)));
        given.map(|(e, ty)| self.expr(env, e, Some(ty))).collect()
    }

    pub(super) fn call_func(
        &mut self,
        env: &mut Env,
        func: mosaic_ir::FuncId,
        args: &Args<'_>,
    ) -> Expr {
        let f = self.func(func);
        let params: Vec<(Symbol, TyId)> = f
            .locals
            .iter()
            .take(f.params as usize)
            .map(|local| (local.name, local.ty))
            .collect();
        let (ret, is_async) = (f.ret, f.is_async);
        let args = self.arguments(env, args, &params);
        let ty = self.task(ret, is_async);
        make(ExprKind::Call(func, vec![], args), ty)
    }

    pub(super) fn call(&mut self, env: &mut Env, call: &ast::Call, want: Option<TyId>) -> Expr {
        let args = plain(call.args.as_ref());
        match &call.callee.kind {
            // What `mono` makes of it in the service of the library.
            ast::ExprKind::Name(name) if name.as_str() == "storage_problem" => {
                let (comp, ty) = (env.comp.expect("a service"), want.expect("a type"));
                let cell = self.special(comp, name.as_str(), ty, CellKind::Environment(*name));
                make(ExprKind::Cell(cell), ty)
            }
            ast::ExprKind::Name(name) => {
                if let Some(value) = self.name(env, *name) {
                    // A function that is there by name is called directly.
                    if let ExprKind::Closure(func, _) = value.kind {
                        return self.call_func(env, func, &args);
                    }
                    return self.call_value(env, value, &args);
                }
                if let Some(comp) = env.comp
                    && let Some(event) = self
                        .comp(comp)
                        .events
                        .iter()
                        .position(|event| event.name == *name)
                {
                    let params = self.comp(comp).events[event].params.clone();
                    let args = self.arguments(env, &args, &params);
                    return make(ExprKind::Emit(event as u32, args), T::VOID);
                }
                match name.as_str() {
                    "print" => {
                        let print = self.library("print", &[T::STR], T::VOID);
                        let args = self.arguments(env, &args, &[("".into(), T::STR)]);
                        return make(ExprKind::Call(print, vec![], args), T::VOID);
                    }
                    "panic" => {
                        let panic = self.library("panic", &[T::STR], T::NEVER);
                        let args = self.arguments(env, &args, &[("".into(), T::STR)]);
                        return make(ExprKind::Call(panic, vec![], args), T::NEVER);
                    }
                    "claim" => {
                        let claim = self.library("claim", &[], T::VOID);
                        return make(ExprKind::Call(claim, vec![], vec![]), T::VOID);
                    }
                    _ => {}
                }
                if let Some(comp) = self.comps.get(name).copied() {
                    let service = self
                        .comp(comp)
                        .implements
                        .as_ref()
                        .expect("a service")
                        .service;
                    let mut props = Vec::new();
                    for (i, (name, cell)) in self.infos[comp].props.clone().into_iter().enumerate()
                    {
                        let ty = self.comp(comp).cells[cell].ty;
                        let given = self.arguments(
                            env,
                            &args.iter().skip(i).copied().collect(),
                            &[(name, ty)],
                        );
                        let default = || {
                            self.comp(comp).props[i]
                                .default
                                .clone()
                                .expect("a value")
                                .expr
                        };
                        props.push((cell, given.into_iter().next().unwrap_or_else(default)));
                    }
                    let ty = self.b.ty(Ty::Service(service, comp));
                    return make(ExprKind::MakeService(comp, props), ty);
                }
                self.make_struct(env, *name, &args)
            }
            ast::ExprKind::Implied(case) => {
                let ty = want.unwrap_or_else(|| panic!("a type for .{}", case.name));
                let number = self.case_number(ty, case.name);
                let Ty::Enum(id, _) = self.kind(ty) else {
                    unreachable!()
                };
                let payload = self.b.program.enums[id].cases[number as usize]
                    .payload
                    .clone();
                let params: Vec<(Symbol, TyId)> = payload
                    .iter()
                    .map(|(name, ty)| (name.unwrap_or("".into()), *ty))
                    .collect();
                let parts = self.arguments(env, &args, &params);
                make(ExprKind::Variant(number, parts), ty)
            }
            ast::ExprKind::Member { object, name, .. } => {
                self.method(env, object, name.name, &args)
            }
            _ => {
                let callee = self.expr(env, &call.callee, None);
                self.call_value(env, callee, &args)
            }
        }
    }

    pub(super) fn call_value(&mut self, env: &mut Env, callee: Expr, args: &Args<'_>) -> Expr {
        let Ty::Func {
            is_async,
            params,
            ret,
        } = self.kind(callee.ty)
        else {
            panic!("not a function: {:?}", self.kind(callee.ty))
        };
        let params: Vec<(Symbol, TyId)> = params.iter().map(|ty| ("".into(), *ty)).collect();
        let args = self.arguments(env, args, &params);
        let ty = self.task(ret, is_async);
        make(ExprKind::CallValue(Box::new(callee), args), ty)
    }

    pub(super) fn make_struct(&mut self, env: &mut Env, name: Symbol, args: &Args<'_>) -> Expr {
        let ty = *self.types.get(&name).unwrap_or_else(|| panic!("no {name}"));
        let Ty::Struct(id, _) = self.kind(ty) else {
            panic!("{name} can't be called")
        };
        let fields = self.b.program.structs[id].fields.clone();
        let fields = fields.iter().enumerate().map(|(i, field)| {
            let given = args
                .iter()
                .find(|(name, _)| *name == Some(field.name))
                .or_else(|| args.get(i).filter(|(name, _)| name.is_none()));
            match given {
                Some((_, value)) => self.expr(env, value, Some(field.ty)),
                None => {
                    let default = self.defaults[&(name, i)].clone();
                    self.expr(&mut Env::new(None, T::VOID), &default, Some(field.ty))
                }
            }
        });
        make(ExprKind::Struct(fields.collect()), ty)
    }

    /// The service that a name stands for: one that the component consumes, or any in the code of a test.
    pub(super) fn service_named(&self, env: &Env, name: Symbol) -> Option<ServiceId> {
        let known = match env.comp {
            Some(comp) => self.infos[comp].consumes.contains(&name),
            None => !env.visible.iter().any(|(local, _)| *local == name),
        };
        self.services.get(&name).copied().filter(|_| known)
    }

    pub(super) fn method(
        &mut self,
        env: &mut Env,
        object: &ast::Expr,
        name: Symbol,
        args: &Args<'_>,
    ) -> Expr {
        if let ast::ExprKind::Name(object) = object.kind
            && !env.visible.iter().any(|(local, _)| *local == object)
        {
            if let Some(service) = self.service_named(env, object) {
                let methods = self.b.program.services[service].methods.clone();
                let short = |lower: &mut Self, func| {
                    lower
                        .func(func)
                        .name
                        .as_str()
                        .rsplit('.')
                        .next()
                        .map(Symbol::from)
                };
                let method = methods
                    .iter()
                    .position(|func| short(self, *func) == Some(name))
                    .unwrap_or_else(|| panic!("no {object}.{name}"));
                let called = self.call_func(env, methods[method], args);
                let ExprKind::Call(_, _, args) = called.kind else {
                    unreachable!()
                };
                return make(
                    ExprKind::CallService(service, method as u32, args),
                    called.ty,
                );
            }
            if name.as_str() == "reload"
                && let Some(comp) = env.comp
            {
                return make(ExprKind::Reload(self.infos[comp].cells[&object]), T::VOID);
            }
        }
        if matches!(name.as_str(), "push" | "insert" | "remove") {
            let place = self.place(env, object);
            let Ty::List(item) = self.kind(place.ty) else {
                panic!("only lists")
            };
            let (params, ret) = match name.as_str() {
                "push" => (vec![item], T::VOID),
                "insert" => (vec![item, T::INT], T::VOID),
                _ => (vec![T::INT], item),
            };
            let types: Vec<TyId> = [place.ty].into_iter().chain(params.clone()).collect();
            let func = self.library(&format!("list.{name}"), &types, ret);
            self.func(func).inout_self = true;
            let params: Vec<(Symbol, TyId)> =
                params.into_iter().map(|ty| ("".into(), ty)).collect();
            let args = self.arguments(env, args, &params);
            return make(ExprKind::CallMut(func, vec![], Box::new(place), args), ret);
        }
        if name.as_str() == "pop" {
            let place = self.place(env, object);
            let (func, ret) = self.pop(place.ty);
            return make(
                ExprKind::CallMut(func, vec![], Box::new(place), vec![]),
                ret,
            );
        }
        let value = self.expr(env, object, None);
        let of = value.ty;
        match (self.kind(of), name.as_str()) {
            (Ty::Str, "contains") => {
                let index = self.built_in(of, "index_of".into()).expect("it is there");
                let found = self.call_built_in(env, &index, value, args);
                let none = make(ExprKind::None, found.ty);
                builder::binary(BinaryOp::Ne, found, none)
            }
            (Ty::List(_), "enumerated") => self.enumerated(value),
            (Ty::List(T::INT), "sum") => self.sum(value),
            (Ty::List(item), "map") => {
                let ast::ExprKind::Lambda(lambda) = &args[0].1.kind else {
                    panic!("a lambda")
                };
                let change = self.lambda(env, lambda, &[item], None);
                self.mapped(value, change)
            }
            (Ty::List(item), "map_async") => {
                let ast::ExprKind::Lambda(lambda) = &args[0].1.kind else {
                    panic!("a lambda")
                };
                let change = self.lambda(env, lambda, &[item], None);
                let Ty::Func { ret, .. } = self.kind(change.ty) else {
                    unreachable!()
                };
                let results = self.b.list(ret);
                let at_once = args
                    .get(1)
                    .map_or(builder::int(16), |(_, e)| self.expr(env, e, Some(T::INT)));
                let func = self.library("list.map_async", &[of, change.ty, T::INT], results);
                self.func(func).is_async = true;
                let ty = self.task(results, true);
                make(
                    ExprKind::Call(func, vec![], vec![value, change, at_once]),
                    ty,
                )
            }
            // `later.since(earlier)` of two `Instant`s, as in the standard library.
            (Ty::Struct(..), "since") => {
                let [(_, earlier)] = args[..] else {
                    panic!("one argument")
                };
                let earlier = self.expr(env, earlier, Some(of));
                let (at, ty) = self.field_of(of, "ms".into());
                let ms = |instant| make(ExprKind::Field(Box::new(instant), at), ty);
                let between = builder::binary(BinaryOp::Sub, ms(value), ms(earlier));
                let ms = make(ExprKind::Const(Const::Float(1.0)), self.named("Duration"));
                builder::binary(BinaryOp::Mul, ms, between)
            }
            (Ty::Service(_, comp), _) => {
                let func = self.infos[comp].funcs[&name];
                let mut called = self.call_func(env, func, args);
                if let ExprKind::Call(_, _, args) = &mut called.kind {
                    args.insert(0, value);
                }
                called
            }
            (kind, _) => {
                let built_in = self
                    .built_in(of, name)
                    .unwrap_or_else(|| panic!("no {name} of {kind:?}"));
                self.call_built_in(env, &built_in, value, args)
            }
        }
    }

    /// `list.enumerated()`, as in the standard library.
    pub(super) fn enumerated(&mut self, list: Expr) -> Expr {
        let Ty::List(item) = self.kind(list.ty) else {
            unreachable!()
        };
        let pair = self.b.tuple(&[T::INT, item]);
        let pairs = self.b.list(pair);
        let key = format!("enumerated {item:?}");
        let id = self.made.get(&key).copied().map(FuncId);
        let id = id.unwrap_or_else(|| {
            let push = self.library("list.push", &[pairs, pair], T::VOID);
            self.func(push).inout_self = true;
            let id = self.b.func("enumerated", &[("self", list.ty)], pairs, |f| {
                let (out, make_out) = f.var("out", make(ExprKind::List(vec![]), pairs));
                let (i, make_i) = f.var("i", builder::int(0));
                let x = f.name("x", item);
                let next = f.tuple(vec![f.get(i), f.get(x)]);
                let body = vec![
                    discard(f.call_mut(push, out, vec![next])),
                    builder::assign_op(BinaryOp::Add, i, builder::int(1)),
                ];
                builder::block(
                    vec![make_out, make_i, builder::for_each(x, f.param(0), body)],
                    f.get(out),
                )
            });
            self.made.insert(key, id.0);
            id
        });
        make(ExprKind::Call(id, vec![], vec![list]), pairs)
    }

    /// `list.pop()`, as in the standard library, and what it gives.
    fn pop(&mut self, list: TyId) -> (FuncId, TyId) {
        let Ty::List(item) = self.kind(list) else {
            panic!("only lists")
        };
        let found = self.b.optional(item);
        let key = format!("pop {item:?}");
        if let Some(id) = self.made.get(&key) {
            return (FuncId(*id), found);
        }
        let count = self.library("list.count", &[list], T::INT);
        let remove = self.library("list.remove", &[list, T::INT], item);
        self.func(remove).inout_self = true;
        let id = self.b.func("pop", &[("self", list)], found, |f| {
            let (left, count) = f.bind("left", f.call(count, vec![f.param(0)]));
            let last = builder::sub(f.get(left), builder::int(1));
            let item = f.call_mut(remove, LocalId(0), vec![last]);
            let item = f.some(item);
            let is_empty = builder::eq(f.get(left), builder::int(0));
            let value = builder::if_else(is_empty, make(ExprKind::None, found), item);
            builder::block(vec![count], value)
        });
        self.func(id).inout_self = true;
        self.made.insert(key, id.0);
        (id, found)
    }

    /// `list.sum()` of whole numbers, as in the standard library.
    fn sum(&mut self, list: Expr) -> Expr {
        let id = self.made.get("sum").copied().map(FuncId);
        let id = id.unwrap_or_else(|| {
            let id = self.b.func("sum", &[("self", list.ty)], T::INT, |f| {
                let (out, make_out) = f.var("out", builder::int(0));
                let x = f.name("x", T::INT);
                let body = vec![builder::assign_op(BinaryOp::Add, out, f.get(x))];
                let add_all = builder::for_each(x, f.param(0), body);
                builder::block(vec![make_out, add_all], f.get(out))
            });
            self.made.insert("sum".to_owned(), id.0);
            id
        });
        make(ExprKind::Call(id, vec![], vec![list]), T::INT)
    }

    /// `list.map(change)`, as in the standard library.
    fn mapped(&mut self, list: Expr, change: Expr) -> Expr {
        let (Ty::List(item), Ty::Func { ret, .. }) = (self.kind(list.ty), self.kind(change.ty))
        else {
            unreachable!()
        };
        let results = self.b.list(ret);
        let key = format!("map {item:?} {ret:?}");
        let id = self.made.get(&key).copied().map(FuncId);
        let id = id.unwrap_or_else(|| {
            let push = self.library("list.push", &[results, ret], T::VOID);
            self.func(push).inout_self = true;
            let params = [("self", list.ty), ("change", change.ty)];
            let id = self.b.func("map", &params, results, |f| {
                let (out, make_out) = f.var("out", make(ExprKind::List(vec![]), results));
                let x = f.name("x", item);
                let changed = f.call_value(f.param(1), vec![f.get(x)]);
                let body = vec![discard(f.call_mut(push, out, vec![changed]))];
                builder::block(
                    vec![make_out, builder::for_each(x, f.param(0), body)],
                    f.get(out),
                )
            });
            self.made.insert(key, id.0);
            id
        });
        make(ExprKind::Call(id, vec![], vec![list, change]), results)
    }

    /// A lambda whose parameters have these types, unless it says something else.
    pub(super) fn lambda(
        &mut self,
        env: &mut Env,
        lambda: &ast::Lambda,
        types: &[TyId],
        ret: Option<TyId>,
    ) -> Expr {
        // Everything that can be seen is captured.
        let mut inner = Env {
            locals: IndexVec::new(),
            visible: Vec::new(),
            ret: ret.unwrap_or(T::VOID),
            ..env.clone()
        };
        let mut captures = Vec::new();
        for (name, id) in env.visible.clone() {
            let local = env.locals[id].clone();
            captures.push(make(ExprKind::Local(id), local.ty));
            inner.local(name, local.ty, false);
        }
        for (i, param) in lambda.params.iter().enumerate() {
            let ty = param
                .ty
                .as_ref()
                .map(|ty| self.ty(ty))
                .unwrap_or_else(|| types[i]);
            inner.local(param.name.name, ty, false);
        }
        let (params, all) = (lambda.params.len() as u32, inner.locals.len() as u32);
        let id = self.b.declare("closure", &[], T::VOID);
        let body = match (&lambda.body.kind, ret) {
            (ast::ExprKind::Block(block), Some(_)) => self.block(&mut inner, block, ret),
            (ast::ExprKind::Block(block), None) => {
                // The result is that of the first `return`.
                let mut trial = inner.clone();
                let body = self.block(&mut trial, block, None);
                inner.ret = returned(&body).unwrap_or(T::VOID);
                self.block(&mut inner, block, None)
            }
            _ => self.expr(&mut inner, &lambda.body, ret),
        };
        let ret = ret.unwrap_or(match body.ty {
            T::NEVER => inner.ret,
            ty => ty,
        });
        let func = self.func(id);
        func.captures = all - params;
        func.params = params;
        func.defaults = vec![None; params as usize];
        func.ret = ret;
        func.owner = env.comp.map(|comp| (comp, env.block));
        self.set_body(id, inner, body, lambda.is_async);
        let mut made = builder::Body {
            program: &mut self.b.program,
            locals: IndexVec::new(),
        };
        made.closure(id, captures)
    }

    /// What a test has after `with`.
    pub(super) fn given_with(&mut self, with: &With) -> (Codes<ServiceId>, Codes<ContextId>) {
        let (mut services, mut contexts) = (Vec::new(), Vec::new());
        for (name, value) in with {
            let mut env = Env::new(None, T::VOID);
            let value = value.as_ref().expect("nothing is known by its name here");
            let context = self.contexts.get(&name.name).copied();
            let ty = context.map(|context| self.b.program.contexts[context].ty);
            let code = self.code(&mut env, value, ty);
            match context {
                Some(context) => contexts.push((context, code)),
                None => services.push((self.services[&name.name], code)),
            }
        }
        (services, contexts)
    }

    pub(super) fn render(&mut self, env: &mut Env, render: &ast::Render) -> Expr {
        let ast::ExprKind::Call(call) = &render.view.kind else {
            panic!("a call")
        };
        let ast::ExprKind::Name(name) = call.callee.kind else {
            panic!("a name")
        };
        let comp = self.comps[&name];
        let args = plain(call.args.as_ref());
        let mut props = Vec::new();
        for (i, (name, cell)) in self.infos[comp].props.clone().into_iter().enumerate() {
            let ty = self.comp(comp).cells[cell].ty;
            let given = args
                .iter()
                .find(|(given, _)| *given == Some(name))
                .or_else(|| args.get(i).filter(|(given, _)| given.is_none()));
            let value = match given {
                Some((_, value)) => self.expr(env, value, Some(ty)),
                None => {
                    self.comp(comp).props[i]
                        .default
                        .clone()
                        .expect("a value")
                        .expr
                }
            };
            props.push((cell, value));
        }
        let (mut services, mut contexts) = (Vec::new(), Vec::new());
        for (name, value) in &render.with {
            let own = ast::Expr {
                kind: ast::ExprKind::Name(name.name),
                span: name.span,
            };
            let value = value.as_ref().unwrap_or(&own);
            if let Some(context) = self.contexts.get(&name.name).copied() {
                let ty = self.b.program.contexts[context].ty;
                contexts.push((context, self.expr(env, value, Some(ty))));
            } else {
                services.push((self.services[&name.name], self.expr(env, value, None)));
            }
        }
        let size = render.at.as_ref().map(|at| {
            let ast::ExprKind::Tuple(sides) = &at.kind else {
                panic!("a size")
            };
            let px = self.named("px");
            (
                self.expr(env, &sides[0], Some(px)),
                self.expr(env, &sides[1], Some(px)),
            )
        });
        let ty = self.b.ty(Ty::Rendered(comp));
        make(
            ExprKind::Render(Box::new(Render {
                comp,
                props,
                services,
                contexts,
                size,
            })),
            ty,
        )
    }
}

/// The type of the first `return` directly in a block.
fn returned(body: &Expr) -> Option<TyId> {
    let ExprKind::Block(stmts, _) = &body.kind else {
        return None;
    };
    stmts.iter().find_map(|s| match &s.kind {
        StmtKind::Return(Some(value)) => Some(value.ty),
        _ => None,
    })
}
