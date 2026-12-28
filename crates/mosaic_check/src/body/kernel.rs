//! Code of kernels, and running one on whole lists with `f.over(…)`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, KernelId, Local, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident};

use super::infer::{Defaults, Given};
use super::members::Target;
use super::unnamed::Matched;
use super::{Body, Ret, Want};
use crate::checker::{Checker, Mention};
use crate::decl::{FuncInfo, Owner, ParamSig, Sig, Source, TypeDef, TypeParams};
use crate::effects::EffectKind;
use crate::members::{Env, TypeOrName};
use crate::syms::sym;

impl<'a> Checker<'a> {
    /// Checks the `reference` or an `impl` of a kernel.
    pub(super) fn version_body(&mut self, id: FuncId, kernel: KernelId, code: &'a ast::FuncBody) {
        let info = &self.kernels.all[kernel];
        let (module, name) = (info.module, info.ast.name.name);
        let ret = self.program.funcs[id].ret;
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.func = Some(id);
        body.enter(Ret::Known(ret), false);
        body.parameters_of_kernel(id, kernel);
        let expr = match code {
            ast::FuncBody::Expr(e) => body.check(e, ret),
            ast::FuncBody::Block(block) => body.function_block(block, ret, Some(name)),
        };
        body.finish(id, expr);
    }

    /// Checks the condition after `keep if`.
    pub(super) fn keep_body(&mut self, id: FuncId, condition: &'a ast::Expr) {
        let module = self.funcs[id].module;
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.func = Some(id);
        body.enter(Ret::Known(TypeTable::BOOL), false);
        body.parameters(id);
        let value = body.value(condition, Some(TypeTable::BOOL));
        let value = match body.try_convert(value, TypeTable::BOOL) {
            Ok(value) => value,
            Err(value) => {
                body.keeps_what(&value, condition);
                body.error(condition.span)
            }
        };
        body.finish(id, value);
    }

    /// The function behind `f.over(…)`, where `is_list` says which parameters get a list.
    fn over(&mut self, kernel: KernelId, func_ty: TyId, is_list: Vec<bool>) -> FuncId {
        if let Some(known) = self.kernels.overs.get(&(kernel, is_list.clone())) {
            return *known;
        }
        let func = self.program.kernels[kernel].func;
        let of = &self.program.funcs[func];
        let (name, span, ret) = (of.name, of.span, of.ret);
        let mut locals = vec![Local {
            name: Symbol::new("kernel"),
            ty: func_ty,
            mutable: false,
            span,
        }];
        for (param, is_list) in of.locals.raw.clone().into_iter().zip(&is_list) {
            let ty = if *is_list {
                self.list(param.ty)
            } else {
                param.ty
            };
            locals.push(Local { ty, ..param });
        }
        let ret = self.list(ret);
        let module = self.kernels.all[kernel].module;
        let info = FuncInfo::made(module, Owner::Made, TypeParams::from([]));
        let id = self.new_func(Symbol::new(&format!("{name}.over")), span, info);
        let made = &mut self.program.funcs[id];
        made.params = locals.len() as u32;
        made.defaults = vec![None; locals.len()];
        made.locals = locals.into_iter().collect();
        made.ret = ret;
        made.body = FuncBody::Intrinsic(Symbol::new("kernel.over"));
        self.kernels.overs.insert((kernel, is_list), id);
        id
    }
}

impl<'a> Body<'_, 'a> {
    /// Gives the parameters of a kernel names in the code of a version. Their definitions are those of the kernel.
    fn parameters_of_kernel(&mut self, id: FuncId, kernel: KernelId) {
        let index = &self.c.index;
        let (definitions, references) = (index.definitions.len(), index.references.len());
        self.parameters(id);
        let index = &mut self.c.index;
        index.definitions.raw.truncate(definitions);
        index.references.truncate(references);
        let own = &self.c.kernels.all[kernel].params;
        for (var, def) in self.vars.iter_mut().zip(own) {
            var.def = *def;
        }
    }

    // `keep if`

    /// Whether the code is the condition after `keep if`.
    pub(super) fn is_keep(&self) -> bool {
        let source = self.func.map(|func| self.c.funcs[func].source);
        matches!(source, Some(Source::Keep(_)))
    }

    /// `self.speedup` in the condition after `keep if`.
    pub(super) fn speedup(&mut self, object: &ast::Expr, name: Ident) -> Option<Target<'a>> {
        if !matches!(object.kind, ast::ExprKind::SelfValue) || !self.is_keep() {
            return None;
        }
        if name.name == "speedup" {
            let var = self.self_var?;
            return Some(Target::Value(self.read(var, object.span.to(name.span))));
        }
        if name.name != Symbol::EMPTY {
            self.report(
                Diagnostic::error(
                    "kernel.keep",
                    name.span,
                    format!("nothing measures `{}` of a kernel", name.name),
                )
                .fix(FixStatus::Likely, "use `speedup`", name.span, "speedup"),
            );
        }
        Some(Target::Error)
    }

    /// Reports `self` by itself in the condition after `keep if`.
    pub(super) fn whole_kernel(&mut self, span: Span) -> bool {
        if !self.is_keep() {
            return false;
        }
        self.report(
            Diagnostic::error("kernel.keep", span, "`self` has no value by itself here").fix(
                FixStatus::Likely,
                "ask for the speedup",
                span,
                "self.speedup >= 1.2x",
            ),
        );
        true
    }

    /// Reports a value after `keep if` that is no condition.
    fn keeps_what(&mut self, value: &Expr, written: &ast::Expr) {
        let shown = self.show(value.ty);
        let diagnostic = Diagnostic::error(
            "kernel.keep",
            written.span,
            format!("`keep if` needs a condition, and this is a `{shown}`"),
        );
        let is_speedup = matches!(value.kind, ExprKind::Local(_));
        self.report(match is_speedup {
            true => diagnostic.fix(
                FixStatus::Likely,
                "keep what is at least a fifth faster",
                written.span.at_end(),
                " >= 1.2x",
            ),
            false => diagnostic.note("such as `keep if self.speedup >= 1.2x`"),
        });
    }

    // `f.over(…)`

    /// `over` of a value, if that is a kernel.
    pub(super) fn over_of(&mut self, value: &Expr, name: Ident) -> Option<Target<'a>> {
        let ExprKind::Closure(func, _) = value.kind else {
            return None;
        };
        let FuncBody::Kernel(kernel) = self.c.program.funcs[func].body else {
            return None;
        };
        (name.name == sym().over).then(|| Target::Over(kernel, Box::new(value.clone())))
    }

    /// Reports `f.over` that isn't called.
    pub(super) fn over_as_value(&mut self, kernel: KernelId, span: Span) -> Expr {
        let name = self.c.kernels.all[kernel].ast.name.name;
        self.report(
            Diagnostic::error(
                "kernel.over",
                span,
                format!("`{name}.over` can only be called"),
            )
            .note(format!(
                "a lambda can call it: `values => {name}.over(values)`"
            )),
        );
        self.error(span)
    }

    /// `f.over(…)`: each argument is a list, or one value for all.
    pub(super) fn call_over(
        &mut self,
        kernel: KernelId,
        value: Expr,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let span = given.span;
        let func = self.c.program.kernels[kernel].func;
        let one = self.c.sig(func);
        let params = one.params.iter().map(|p| ParamSig {
            ty: self.c.list(p.ty),
            ..p.clone()
        });
        let many = Sig {
            name: sym().over,
            params: params.collect(),
            generics: Vec::new(),
            this: None,
            ret: self.c.list(one.ret),
            is_async: false,
        };
        let mut failed = false;
        if let Some(first) = given.type_args.first() {
            failed = true;
            self.report(Diagnostic::error(
                "type.arguments",
                first.span,
                "`over` has no type parameters",
            ));
        }
        let marks = self.c.diagnostics.len();
        let mut args = self.arguments(given, &mut failed);
        self.match_arguments(&many, &mut args, given, &mut failed);
        let mut is_list = vec![false; one.params.len()];
        let mut values: Vec<Option<Expr>> = vec![None; one.params.len()];
        let mut order = Vec::with_capacity(args.len());
        for arg in &args {
            let Some(param) = arg.param else {
                self.value(arg.value, Some(TypeTable::ERROR));
                continue;
            };
            let (value, is_many) =
                self.one_or_many(&many.params[param], one.params[param].ty, arg.value);
            failed |= value.ty == TypeTable::ERROR;
            is_list[param] = is_many;
            values[param] = Some(value);
            order.push(param);
        }
        if !failed && !is_list.contains(&true) {
            let needs_list = want.is_some_and(|want| {
                let want = self.c.underlying(self.c.below_optionals(want));
                matches!(self.c.kind(want), Ty::List(_))
            });
            self.no_list(one.name, given, needs_list);
            // A list may not be what is needed here.
            return self.error(span);
        }
        self.effect(EffectKind::Call(func), given.name);
        self.mention(Mention::Func(func), given.name);
        if failed || value.ty == TypeTable::ERROR {
            return Expr::new(ExprKind::Error, many.ret, span);
        }
        let types: Vec<TyId> = many.params.iter().map(|p| p.ty).collect();
        self.missed_names(
            Matched {
                sig: &one,
                types: &types,
                defaults: Defaults::Func(func, 0),
                given,
                order: &order,
            },
            marks,
        );
        let mut before = Vec::new();
        self.keep_order(&mut values, &order, &mut before);
        let func_ty = value.ty;
        let mut all = vec![value];
        for (i, value) in values.into_iter().enumerate() {
            all.push(value.unwrap_or_else(|| {
                let ty = one.params[i].ty;
                self.default_for(Defaults::Func(func, 0), i as u32, &[], ty, span)
            }));
        }
        let over = self.c.over(kernel, func_ty, is_list);
        let call = Expr::new(ExprKind::Call(over, Vec::new(), all), many.ret, span);
        super::call::after(before, call)
    }

    /// An argument of `over`, and whether it is a list with a value for each time.
    fn one_or_many(&mut self, param: &ParamSig, one: TyId, e: &'a ast::Expr) -> (Expr, bool) {
        let many = param.ty;
        if self.c.has_error(one) {
            return (self.value(e, Some(TypeTable::ERROR)), true);
        }
        if self.is_flexible(e) || matches!(e.kind, ast::ExprKind::List(_)) {
            let is_many = self.gives_list(e, one);
            let ty = if is_many { many } else { one };
            return (self.check(e, ty), is_many);
        }
        // The branches of these take on the expected type, and nobody knows yet which one that is.
        let has_branches = matches!(
            e.kind,
            ast::ExprKind::If(_) | ast::ExprKind::Match(_) | ast::ExprKind::Block(_)
        );
        let value = self.value(e, (!has_branches).then_some(many));
        if self.fits(value.ty, many) {
            return (self.convert(value, many, e.span), true);
        }
        if self.fits(value.ty, one) {
            return (self.convert(value, one, e.span), false);
        }
        let (shown, many, one) = (self.show(value.ty), self.show(many), self.show(one));
        self.report(
            Diagnostic::error(
                "type.mismatch",
                e.span,
                format!(
                    "`{}` must be a `{many}`, or a `{one}` for all of them, and this is a `{shown}`",
                    param.name
                ),
            )
            .label(param.span, "declared here"),
        );
        (self.error(e.span), true)
    }

    /// Whether an expression that takes on the type of its place is a list of values of a type, and not one value.
    fn gives_list(&mut self, e: &'a ast::Expr, one: TyId) -> bool {
        use ast::ExprKind as K;
        match &e.kind {
            K::Paren(inner) => self.gives_list(inner, one),
            K::List(items) => items.iter().all(|item| self.could_be(item, one)),
            K::Implied(name) => {
                let list = TypeOrName::Name(TypeDef::List);
                let found = self.c.type_members(list, name.name, &self.env);
                !found.is_empty()
            }
            K::Member { object, .. } | K::Index(object, _) => self.gives_list(object, one),
            K::Call(call) => self.gives_list(&call.callee, one),
            K::If(i) => last(&i.then).is_some_and(|e| self.gives_list(e, one)),
            K::Match(m) => {
                let first = m.arms.first().and_then(|arm| last(&arm.body));
                first.is_some_and(|e| self.gives_list(e, one))
            }
            K::Block(block) => last(block).is_some_and(|e| self.gives_list(e, one)),
            _ => false,
        }
    }

    /// Whether an item of a list can have a type. Only lists of lists leave a doubt.
    fn could_be(&mut self, item: &'a ast::Expr, ty: TyId) -> bool {
        let below = self.c.below_optionals(ty);
        let below = self.c.underlying(below);
        let (Ty::List(part) | Ty::Set(part)) = *self.c.kind(below) else {
            return true;
        };
        match &item.kind {
            ast::ExprKind::Paren(inner) => self.could_be(inner, ty),
            ast::ExprKind::List(items) => items.iter().all(|item| self.could_be(item, part)),
            _ if self.is_flexible(item) => self.gives_list(item, part),
            _ => {
                let before = self.c.before();
                let found = self.value(item, None);
                self.c.take_back(before, item.span);
                self.fits(found.ty, ty)
            }
        }
    }

    fn no_list(&mut self, name: Symbol, given: Given<'a>, needs_list: bool) {
        let mut diagnostic = Diagnostic::error(
            "kernel.over",
            given.name,
            format!("`over` runs `{name}` for every item of a list, and none is given"),
        )
        .note(format!("for one set of values, call `{name}(…)` itself"));
        if let [only] = given.args
            && let ast::ArgKind::Value { value, .. } = &only.kind
        {
            // With the dot.
            let over = Span::new(
                given.name.file,
                given.name.start.saturating_sub(1),
                given.name.end,
            );
            if needs_list {
                let new = format!("[{}]", self.c.text(value.span));
                diagnostic = diagnostic.fix(FixStatus::Likely, "make it a list", value.span, new);
            } else if self.c.text(over).starts_with('.') {
                diagnostic = diagnostic.fix(FixStatus::Likely, "remove `over`", over, "");
            }
        }
        self.report(diagnostic);
    }
}

/// The expression that gives the value of a block.
fn last(block: &ast::Block) -> Option<&ast::Expr> {
    match block.stmts.last().map(|s| &s.kind) {
        Some(ast::StmtKind::Expr(e)) => Some(e),
        _ => None,
    }
}
