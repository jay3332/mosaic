//! Functions that are used as values: `xs.map(double)`.

use mosaic_base::{Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::{
    CellId, Conversion, Expr, ExprKind, FuncBody, FuncId, JsonOp, Local, LocalId, ServiceId,
    TraitId, Ty, TyId, TypeTable,
};

use super::target::known_types;
use super::{Body, Passing, Want};
use crate::checker::Mention;
use crate::decl::{Sig, Structural};
use crate::effects::{Effect, EffectKind, Passed};

/// Something with a name that can be called, and is used without a call.
#[derive(Clone, Debug)]
pub(super) enum Named {
    Func(FuncId),
    /// A function of a trait, for a type whose own function isn't known here.
    Trait {
        of: TraitId,
        args: Vec<TyId>,
        method: u32,
        on: TyId,
    },
    Service(ServiceId, u32),
}

impl<'a> Body<'_, 'a> {
    /// A function that is used as a value.
    pub(super) fn func_value(
        &mut self,
        named: Named,
        mut known: Vec<Option<TyId>>,
        this: Option<Box<Expr>>,
        function: Want,
        passing: Option<Passing>,
        span: Span,
    ) -> Expr {
        let (func, on) = match &named {
            Named::Func(func) => (*func, None),
            Named::Trait { of, method, on, .. } => (
                self.c.program.traits[*of].methods[*method as usize],
                Some(*on),
            ),
            Named::Service(id, method) => {
                (self.c.program.services[*id].methods[*method as usize], None)
            }
        };
        if self.c.lang.claim == Some(func) {
            return self.claim_as_value(span, function);
        }
        if let Some(wanted) = self.takes_asset(func) {
            let is_expected = function.is_some();
            self.report(super::asset::not_called(wanted, is_expected, span));
            return self.error(span);
        }
        if self.c.lang.in_background == Some(func) {
            return self.in_background_as_value(span);
        }
        let sig = self.c.sig(func);
        self.mention(Mention::Func(func), span);
        known.resize(sig.generics.len(), None);
        let expected = match function.map(|f| self.c.kind(f).clone()) {
            Some(Ty::Func { params, ret, .. }) => Some((params, ret)),
            _ => None,
        };
        let unknowns: Vec<TyId> = (0..known.len())
            .map(|i| self.c.ty(Ty::Infer(i as u32)))
            .collect();
        let types: Vec<TyId> = sig.params.iter().map(|p| p.ty).collect();
        let types = self.c.subst_all(&types, &unknowns, on);
        let ret = self.c.subst(sig.ret, &unknowns, on);
        if let Some((params, result)) = &expected
            && params.len() == types.len()
        {
            let pairs = types.iter().zip(params).chain([(&ret, result)]);
            for (own, wanted) in pairs {
                if self.c.is_open(*own) && !self.c.is_open(*wanted) {
                    let mut found = known.clone();
                    if self.c.unify_call(*own, *wanted, &mut found) {
                        known = found;
                    }
                }
            }
        }
        let fixed: Vec<bool> = known.iter().map(Option::is_some).collect();
        self.follow(&sig.generics, &unknowns, &mut known, &fixed);
        let is_wrong = function.is_some_and(|f| self.c.has_error(f));
        if known.contains(&None) && (is_wrong || self.quiet_implied || self.has_wrong_head(&sig)) {
            return self.error(span);
        }
        if let Some(missing) = known.iter().position(Option::is_none) {
            let name = sig.generics[missing].name;
            self.report(
                Diagnostic::error(
                    "type.unknown",
                    span,
                    format!("nothing here says what `{name}` is for `{}`", sig.name),
                )
                .note(format!("its parameters: {}", self.c.show_params(&sig)))
                .note("a lambda whose parameters have types says it"),
            );
            return self.error(span);
        }
        for (param, arg) in sig.generics.iter().zip(&known) {
            let args = known_types(&known);
            let arg = arg.unwrap_or(TypeTable::ERROR);
            for (of, trait_args) in &param.bounds {
                let trait_args = self.c.subst_all(trait_args, &args, None);
                if !self.c.implements(arg, *of, &trait_args, &self.env) {
                    let shown = self.show(arg);
                    let wanted = self.c.show_trait(*of, &trait_args);
                    let diagnostic = Diagnostic::error(
                        "generic.bound",
                        span,
                        format!(
                            "`{}` needs a type with the trait `{wanted}` for `{}`, and `{shown}` doesn't have it",
                            sig.name, param.name
                        ),
                    );
                    let how =
                        self.c
                            .how_to_have(diagnostic, arg, (*of, &trait_args), span, &self.env);
                    self.report(how);
                    return self.error(span);
                }
                if Structural::of(*of) == Some(Structural::Codable)
                    && !self.must_have_one_rest(arg, span)
                {
                    return self.error(span);
                }
            }
        }
        let params: Vec<TyId> = types.iter().map(|t| self.c.fill(*t, &known)).collect();
        let mut ret = self.c.fill(ret, &known);
        // `panic` fits every result.
        let never = ret == TypeTable::NEVER;
        if never {
            let wanted = expected.map(|(_, ret)| ret);
            ret = wanted
                .filter(|r| !self.c.is_open(*r))
                .unwrap_or(TypeTable::VOID);
        }
        if self.c.has_error(ret) || params.iter().any(|p| self.c.has_error(*p)) {
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Func {
            is_async: sig.is_async,
            params: params.clone(),
            ret,
        });
        if passing.is_some_and(|p| p.must_be_pure) || !self.c.is_action(ty) {
            self.c.passed.push(Passed {
                func,
                span,
                whole: span,
                directly_to: None,
            });
        }
        let has_code = match self.c.funcs[func].source {
            crate::decl::Source::Func(ast) => ast.body.is_some(),
            crate::decl::Source::Kernel(_) => true,
            _ => false,
        };
        let is_itself = has_code
            && !never
            && matches!(named, Named::Func(_))
            && this.is_none()
            && sig.generics.is_empty()
            && self.c.funcs[func].needs.as_ref().is_none_or(Vec::is_empty);
        if is_itself {
            return Expr::new(ExprKind::Closure(func, Vec::new()), ty, span);
        }
        let call = Wrapped {
            named,
            func,
            type_args: known_types(&known),
            is_async: sig.is_async,
            params,
            ret,
            declared: if never { TypeTable::NEVER } else { ret },
        };
        self.wrapper(call, this, ty, span)
    }

    /// An event of the component around as a function: `Button(on click => retry)` hands it on.
    pub(super) fn event_value(&mut self, number: u32, sig: &Sig, span: Span) -> Expr {
        let params: Vec<TyId> = sig.params.iter().map(|p| p.ty).collect();
        let effect = EffectKind::Emit(sig.name);
        self.small_closure(params, effect, span, |args| ExprKind::Emit(number, args))
    }

    /// `x.reload` as a function.
    pub(super) fn reload_value(&mut self, cell: CellId, span: Span) -> Expr {
        self.small_closure(Vec::new(), EffectKind::Action, span, |_| {
            ExprKind::Reload(cell)
        })
    }

    /// A function that only does one thing and gives nothing.
    fn small_closure(
        &mut self,
        params: Vec<TyId>,
        effect: EffectKind,
        span: Span,
        code: impl FnOnce(Vec<Expr>) -> ExprKind,
    ) -> Expr {
        let id = self.new_closure(span);
        let func = &mut self.c.program.funcs[id];
        let args = params.iter().map(|ty| {
            let local = func.locals.push(Local {
                name: Symbol::EMPTY,
                ty: *ty,
                mutable: false,
                span,
            });
            Expr::new(ExprKind::Local(local), *ty, span)
        });
        let kind = code(args.collect());
        func.params = params.len() as u32;
        func.defaults = vec![None; params.len()];
        func.ret = TypeTable::VOID;
        func.body = FuncBody::Expr(Expr::new(kind, TypeTable::VOID, span));
        self.c.funcs[id].effects.push(Effect { kind: effect, span });
        let ty = self.c.ty(Ty::Func {
            is_async: false,
            params,
            ret: TypeTable::VOID,
        });
        if !self.c.is_action(ty) {
            self.c.passed.push(Passed {
                func: id,
                span,
                whole: span,
                directly_to: None,
            });
        }
        Expr::new(ExprKind::Closure(id, Vec::new()), ty, span)
    }

    /// A function that calls something which can't be a value by itself.
    fn wrapper(&mut self, call: Wrapped, this: Option<Box<Expr>>, ty: TyId, span: Span) -> Expr {
        // What it takes along: the object, and values of contexts. A context that the component has is read when the function
        // runs, as in a lambda that calls it.
        let mut kept: Vec<Expr> = this.map(|t| *t).into_iter().collect();
        let of_self = kept.len();
        let mut contexts = Vec::new();
        let before = self.frame().effects.len();
        self.add_contexts(call.func, &mut contexts, span);
        let reads = self.frame().effects.split_off(before);
        let values = contexts
            .iter()
            .filter(|c| !matches!(c.kind, ExprKind::Cell(_)));
        kept.extend(values.cloned());
        let id = self.new_closure(span);
        let mut locals: IndexVec<LocalId, Local> = IndexVec::new();
        let mut local = |ty: TyId| {
            let id = locals.push(Local {
                name: Symbol::EMPTY,
                ty,
                mutable: false,
                span,
            });
            Expr::new(ExprKind::Local(id), ty, span)
        };
        let captured: Vec<Expr> = kept.iter().map(|k| local(k.ty)).collect();
        let args: Vec<Expr> = call.params.iter().map(|p| local(*p)).collect();
        let mut captured = captured.into_iter();
        let mut values: Vec<Expr> = captured.by_ref().take(of_self).collect();
        values.extend(args);
        for context in contexts {
            match context.kind {
                ExprKind::Cell(_) => values.push(context),
                _ => values.extend(captured.next()),
            }
        }
        let kind = self.wrapped(&call, values, span);
        let mut code = Expr::new(kind, call.declared, span);
        if call.is_async {
            code.ty = self.c.ty(Ty::Task(call.declared));
            code = Expr::new(ExprKind::Await(Box::new(code)), call.declared, span);
        }
        if call.declared == TypeTable::NEVER && call.ret != TypeTable::VOID {
            code = Expr::new(
                ExprKind::Convert(Conversion::FromNever, Box::new(code)),
                call.ret,
                span,
            );
        }
        let func = &mut self.c.program.funcs[id];
        func.locals = locals;
        func.captures = kept.len() as u32;
        func.params = call.params.len() as u32;
        func.defaults = vec![None; call.params.len()];
        func.ret = call.ret;
        func.is_async = call.is_async;
        func.body = FuncBody::Expr(code);
        self.c.uses(Mention::Func(call.func));
        let info = &mut self.c.funcs[id];
        info.uses.push((Mention::Func(call.func), span));
        info.effects.extend(reads);
        info.effects.push(Effect {
            kind: EffectKind::Call(call.func),
            span,
        });
        if call.is_async {
            info.effects.push(Effect {
                kind: EffectKind::Wait,
                span,
            });
        }
        Expr::new(ExprKind::Closure(id, kept), ty, span)
    }

    fn wrapped(&mut self, call: &Wrapped, mut values: Vec<Expr>, span: Span) -> ExprKind {
        match &call.named {
            Named::Service(id, method) => ExprKind::CallService(*id, *method, values),
            Named::Trait {
                of,
                args,
                method,
                on,
            } => ExprKind::CallTrait {
                of: *of,
                args: args.clone(),
                method: *method,
                self_ty: *on,
                type_args: call.type_args[args.len()..].to_vec(),
                values,
            },
            Named::Func(func) => {
                let lang = &self.c.lang;
                let is_json = lang.decode == Some(*func) || lang.encode == Some(*func);
                if lang.panic == Some(*func)
                    && let Some(message) = values.pop()
                {
                    return ExprKind::Panic(Box::new(message));
                }
                let is_decode = lang.decode == Some(*func);
                if is_json
                    && !self
                        .c
                        .has(call.type_args[0], Structural::Codable, &self.env)
                {
                    let shown = self.show(call.type_args[0]);
                    self.report(Diagnostic::error(
                        "generic.bound",
                        span,
                        format!(
                            "a `{shown}` can't be turned into JSON, because it isn't `Codable`"
                        ),
                    ));
                }
                if is_decode
                    && values.len() == 1
                    && let Some(text) = values.pop()
                {
                    return ExprKind::Json(JsonOp::Decode, Box::new(text));
                }
                ExprKind::Call(*func, call.type_args.clone(), values)
            }
        }
    }
}

/// A call that is put into a function of its own.
struct Wrapped {
    named: Named,
    func: FuncId,
    type_args: Vec<TyId>,
    is_async: bool,
    params: Vec<TyId>,
    /// The result of the function value.
    ret: TyId,
    /// The result of the call.
    declared: TyId,
}
