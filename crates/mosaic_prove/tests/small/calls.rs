//! Calls.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, FuncBody, FuncId, Stmt, StmtKind, Ty, TyId,
    TypeTable as T,
};
use mosaic_syntax::ast::{self, ExprKind as E, StmtKind as S};

use super::code::boxed;
use super::steps::place_of;
use super::{Callable, Env, Small, at};

impl Small {
    /// A function that every backend has.
    pub(super) fn intrinsic(&mut self, name: &str, params: &[TyId], ret: TyId) -> FuncId {
        let funcs = self.b.program.funcs.iter_enumerated();
        for (id, f) in funcs {
            let tys = f.locals.iter().map(|l| l.ty);
            let is_it = matches!(&f.body, FuncBody::Intrinsic(n) if *n == name);
            if is_it && tys.eq(params.iter().copied()) {
                return id;
            }
        }
        let params: Vec<_> = params.iter().map(|ty| ("it", *ty)).collect();
        self.b.intrinsic(name, &params, ret)
    }

    pub(super) fn call(
        &mut self,
        call: &ast::Call,
        want: Option<TyId>,
        env: &mut Env,
        span: Span,
    ) -> Expr {
        let args = call.args.as_deref().unwrap_or_default();
        match &call.callee.kind {
            E::Implied(name) => self.case(want.expect("a type"), name.name, Some(args), env, span),
            E::Name(name) => {
                let known = self.methods.get(name).or_else(|| self.funcs.get(name));
                if let Some(callable) = known.cloned() {
                    return self.call_of(&callable, args, env, span);
                }
                if let Some(ty) = self.types.get(name).copied() {
                    return self.construct(ty, args, env, span);
                }
                if let Some((comp, _)) = env.comp {
                    let mut events = self.b.program.comps[comp].events.iter();
                    if let Some(event) = events.position(|e| e.name == *name) {
                        let args = args.iter().map(|a| self.expr(value_of(a), None, env));
                        let args = args.collect();
                        return at(ExprKind::Emit(event as u32, args), T::VOID, span);
                    }
                    if self.comps.contains_key(name) {
                        let ast::Expr { span, .. } = call.callee;
                        let usage = self.usage(call, *name, env, span);
                        return at(ExprKind::MakeView(Box::new(usage)), T::VIEW, span);
                    }
                }
                match name.as_str() {
                    "panic" => {
                        let message = self.expr(value_of(&args[0]), Some(T::STR), env);
                        return at(ExprKind::Panic(boxed(message)), T::NEVER, span);
                    }
                    "float" => {
                        let value = self.expr(value_of(&args[0]), None, env);
                        let to = Conversion::IntToFloat;
                        return at(ExprKind::Convert(to, boxed(value)), T::FLOAT, span);
                    }
                    "round" => {
                        let value = self.expr(value_of(&args[0]), Some(T::FLOAT), env);
                        let round = self.intrinsic("float.round", &[T::FLOAT], T::INT);
                        let kind = ExprKind::Call(round, Vec::new(), vec![value]);
                        return at(kind, T::INT, span);
                    }
                    _ => {}
                }
                if let Some(callee) = self.variable(*name, env, span) {
                    let Ty::Func { params, ret, .. } = self.base(callee.ty).clone() else {
                        panic!("`{name}` can't be called")
                    };
                    let args = args.iter().zip(params);
                    let args = args.map(|(a, ty)| self.expr(value_of(a), Some(ty), env));
                    let args = args.collect();
                    return at(ExprKind::CallValue(boxed(callee), args), ret, span);
                }
                panic!("no function `{name}`")
            }
            E::Member { object, name, .. } => {
                if let E::Name(of) = object.kind
                    && let Some(ty) = self.types.get(&of).copied()
                {
                    return self.case(ty, name.name, Some(args), env, span);
                }
                let of = self.expr(object, None, env);
                self.call_on(of, name.name, args, env, span)
            }
            other => panic!("a call of {other:?}"),
        }
    }

    pub(super) fn call_on(
        &mut self,
        of: Expr,
        name: Symbol,
        args: &[ast::Arg],
        env: &mut Env,
        span: Span,
    ) -> Expr {
        match (self.base(of.ty).clone(), name.as_str()) {
            (Ty::ViewRef, "handles") => {
                let E::Name(event) = value_of(&args[0]).kind else {
                    panic!("the name of an event")
                };
                let event = at(ExprKind::Const(Const::Str(event)), T::STR, span);
                at(
                    ExprKind::SpecCall(boxed(of), name, vec![event]),
                    T::BOOL,
                    span,
                )
            }
            (Ty::ViewRef, _) => {
                let args = args.iter().map(|a| self.expr(value_of(a), None, env));
                let args = args.collect();
                at(ExprKind::SpecCall(boxed(of), name, args), T::BOOL, span)
            }
            (Ty::List(item), "push") => {
                let value = self.expr(value_of(&args[0]), Some(item), env);
                let push = self.intrinsic("list.push", &[of.ty, item], T::VOID);
                self.b.program.funcs[push].inout_self = true;
                let place = place_of(of);
                let kind = ExprKind::CallMut(push, Vec::new(), Box::new(place), vec![value]);
                at(kind, T::VOID, span)
            }
            (Ty::Int(_), "padded") => {
                let width = self.expr(value_of(&args[0]), Some(T::INT), env);
                self.padded(of, width, span)
            }
            (ty, name) => panic!("{ty:?}.{name}(…)"),
        }
    }

    /// `number.padded(width)` as the library writes it: zeros in front of the text of the number, as many as are missing.
    fn padded(&mut self, number: Expr, width: Expr, span: Span) -> Expr {
        let strings = self.b.list(T::STR);
        let count = self.intrinsic("string.count", &[T::STR], T::INT);
        let filled = self.intrinsic("list.filled", &[T::INT, T::STR], strings);
        let join = self.intrinsic("list.join", &[strings, T::STR], T::STR);
        let call = |func, args, ty| at(ExprKind::Call(func, Vec::new(), args), ty, span);
        let string = |text: &str| at(ExprKind::Const(Const::Str(text.into())), T::STR, span);
        let zero = at(ExprKind::Const(Const::Int(0)), T::INT, span);

        let to_text = ExprKind::Convert(Conversion::ToString, boxed(number));
        let text = at(to_text, T::STR, span);
        let digits = call(count, vec![text.clone()], T::INT);
        let missing = ExprKind::Binary(BinaryOp::Sub, boxed(width), boxed(digits));
        let missing = at(missing, T::INT, span);
        let is_short = ExprKind::Binary(BinaryOp::Gt, boxed(missing.clone()), boxed(zero));
        let is_short = at(is_short, T::BOOL, span);
        let zeros = call(filled, vec![missing, string("0")], strings);
        let zeros = call(join, vec![zeros, string("")], T::STR);
        let zeros = ExprKind::If(boxed(is_short), boxed(zeros), Some(boxed(string(""))));
        let zeros = at(zeros, T::STR, span);
        at(ExprKind::Concat(vec![zeros, text]), T::STR, span)
    }

    pub(super) fn call_of(
        &mut self,
        callable: &Callable,
        args: &[ast::Arg],
        env: &mut Env,
        span: Span,
    ) -> Expr {
        let func = &self.b.program.funcs[callable.id];
        let ret = func.ret;
        let tys: Vec<_> = func.locals.iter().map(|l| l.ty).collect();
        let given = in_order(
            args,
            |i| callable.params[i].name.name,
            callable.params.len(),
        );
        let params = callable.params.iter().zip(tys);
        let args = params.zip(given).map(|((param, ty), given)| {
            let value = given.or(param.default.as_ref());
            self.expr(value.expect("an argument"), Some(ty), env)
        });
        let args = args.collect();
        at(ExprKind::Call(callable.id, Vec::new(), args), ret, span)
    }

    pub(super) fn construct(
        &mut self,
        ty: TyId,
        args: &[ast::Arg],
        env: &mut Env,
        span: Span,
    ) -> Expr {
        let Ty::Struct(id, _) = *self.base(ty) else {
            panic!("{:?} can't be made like this", self.base(ty))
        };
        let fields = self.fields[&ty].clone();
        let tys: Vec<_> = self.b.program.structs[id]
            .fields
            .iter()
            .map(|f| f.ty)
            .collect();
        let given = in_order(args, |i| fields[i].name.name, fields.len());
        let parts = fields.iter().zip(tys).zip(given);
        let parts = parts.map(|((field, ty), given)| {
            let value = given.or(field.default.as_ref());
            let value = value.unwrap_or_else(|| panic!("no value for {}", field.name.name));
            self.expr(value, Some(ty), env)
        });
        let parts = parts.collect();
        at(ExprKind::Struct(parts), ty, span)
    }

    /// Statements. `is_step` if nobody uses the value of the last one, which is also what a wanted `void` means.
    pub(super) fn block(
        &mut self,
        block: &ast::Block,
        want: Option<TyId>,
        env: &mut Env,
        is_step: bool,
    ) -> Expr {
        let names = env.names.len();
        let mut stmts = Vec::new();
        let mut value = None;
        for (i, stmt) in block.stmts.iter().enumerate() {
            let is_last = i + 1 == block.stmts.len();
            if let S::Expr(e) = &stmt.kind
                && is_last
                && !is_step
            {
                value = Some(boxed(self.expr(e, want, env)));
                continue;
            }
            self.stmt(stmt, env, &mut stmts);
        }
        env.names.truncate(names);
        let leaves = |s: &Stmt| match &s.kind {
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => true,
            StmtKind::Expr(e) => e.ty == T::NEVER,
            _ => false,
        };
        let ty = match &value {
            Some(value) => value.ty,
            None if stmts.last().is_some_and(leaves) => T::NEVER,
            None => T::VOID,
        };
        if stmts.is_empty()
            && let Some(value) = value
        {
            return *value;
        }
        at(ExprKind::Block(stmts, value), ty, block.span)
    }
}

pub(super) fn value_of(arg: &ast::Arg) -> &ast::Expr {
    match &arg.kind {
        ast::ArgKind::Value { value, .. } => value,
        other => panic!("a value, not {other:?}"),
    }
}

/// Arguments by parameter: those without a name come first.
pub(super) fn in_order(
    args: &[ast::Arg],
    name: impl Fn(usize) -> Symbol,
    count: usize,
) -> Vec<Option<&ast::Expr>> {
    let mut all = vec![None; count];
    for (i, arg) in args.iter().enumerate() {
        let ast::ArgKind::Value {
            name: label, value, ..
        } = &arg.kind
        else {
            panic!("a value")
        };
        let index = match label {
            Some(label) => (0..count)
                .find(|i| name(*i) == label.name)
                .unwrap_or_else(|| panic!("no parameter {}", label.name)),
            None => i,
        };
        all[index] = Some(value);
    }
    all
}
