//! Goes through all functions, constants and defaults, and checks the code of each.

use std::sync::Arc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    Code, Const, ContextId, Expr, ExprKind, FuncBody, FuncId, GenericParam, GlobalId, Local,
    ThemeId, TokenId, TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::control::to_type;
use super::{Body, Frame, LocalName, Ret, Want};
use crate::checker::{Checker, GlobalInfo, GlobalState, Mention};
use crate::decl::{DefaultOf, FuncInfo, ModuleId, Owner, Source, TypeParams};
use crate::effects::Effect;
use crate::index::Meaning;
use crate::members::Env;
use crate::syms::sym;

impl<'a> Checker<'a> {
    /// Checks all code.
    pub fn bodies(&mut self) {
        // Conditions of refinement types first: proofs need them. Closures and defaults are added at the end while this
        // runs.
        for id in (0..self.refined.len()).map(|i| mosaic_ir::RefinedId(i as u32)) {
            self.function_body(self.program.refined[id].condition);
        }
        self.service_cells_without_types();
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            if self.is_stopped() {
                return;
            }
            let info = &self.funcs[id];
            if self.is_code_looked_at(info.module, info.source.place()) && !self.func_waits(id) {
                self.function_body(id);
            }
        }
        for id in (0..self.globals.len()).map(|i| GlobalId(i as u32)) {
            let GlobalInfo { module, ast, .. } = self.globals[id];
            let is_looked_at = self.is_code_looked_at(module, Some(ast.name.span));
            if is_looked_at && !self.is_known_right(module) {
                self.global(id);
            }
        }
        self.parameters_without_code();
        self.all_defaults();
        self.kernel_samples();
        for id in (0..self.contexts.len()).map(|i| mosaic_ir::ContextId(i as u32)) {
            let place = self.contexts[id];
            if !self.is_looked_at(place.module) {
                continue;
            }
            let ty = self.program.contexts[id].ty;
            let env = Env::module(place.module);
            let Some(default) = &place.ast.default else {
                let stop = stops_without(place.ast.name, ty);
                self.program.contexts[id].default = Code::constant(stop);
                continue;
            };
            let (code, effects, _) = self.constant_code(default, Some(ty), env, None);
            self.program.contexts[id].default = code;
            self.context_effects.push(effects);
        }
        self.private_types_of_constants();
        // Those of `int[4]` that were found in the code.
        for id in (0..self.refined.len()).map(|i| mosaic_ir::RefinedId(i as u32)) {
            self.function_body(self.program.refined[id].condition);
        }
    }

    /// Defines the parameters of functions that have no body here, for editors. Those of others are defined with their code.
    fn parameters_without_code(&mut self) {
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            let info = &self.funcs[id];
            let has_code = info.source.func().is_none_or(|ast| ast.body.is_some());
            if has_code || !self.is_code_looked_at(info.module, info.source.place()) {
                continue;
            }
            let Some(sig) = info.sig.clone() else {
                continue;
            };
            for param in &sig.params {
                self.index
                    .define_param(param.name, param.span, param.ty, None);
            }
        }
    }

    /// Finds the types of states and computed values of services whose types aren't written, for the code that uses them.
    fn service_cells_without_types(&mut self) {
        for id in (0..self.services.len()).map(|i| mosaic_ir::ServiceId(i as u32)) {
            if !self.is_looked_at(self.services[id].place.module) {
                continue;
            }
            for cell in 0..self.program.services[id].cells.len() as u32 {
                self.service_cell_type(id, cell, Span::default());
            }
        }
    }

    pub(crate) fn env_of(&self, func: FuncId, generics: Arc<[GenericParam]>) -> Env {
        let info = &self.funcs[func];
        Env {
            module: info.module,
            generics,
            this_trait: match info.owner {
                Owner::Trait(id) => Some(id),
                _ => None,
            },
        }
    }

    /// `Self` for the code of a function.
    pub(crate) fn this_of(&mut self, owner: Owner) -> Option<TyId> {
        match owner {
            Owner::Extend(id) => Some(self.extends[id].ty),
            Owner::Trait(_) => Some(self.ty(Ty::SelfTy)),
            _ => None,
        }
    }

    /// The trait whose types the code of a function can name alone.
    fn trait_of(&self, owner: Owner) -> Option<TraitId> {
        match owner {
            Owner::Extend(id) => self.extends[id].implements.as_ref().map(|(of, _)| *of),
            Owner::Trait(of) => Some(of),
            _ => None,
        }
    }

    /// Checks the code of a function, unless that has been done.
    pub(crate) fn function_body(&mut self, id: FuncId) {
        if !matches!(self.program.funcs[id].body, FuncBody::None) {
            return;
        }
        let info = &self.funcs[id];
        let (owner, module, source) = (info.owner, info.module, info.source);
        let quiet = info.quiet;
        let before = self.before();
        if let Owner::Condition(refined) = owner {
            self.condition_body(id, refined, module);
            return;
        }
        if matches!(owner, Owner::Service(_) | Owner::Made) {
            return;
        }
        let names = info.names.clone();
        let needs = info.needs.clone().unwrap_or_default();
        let generics: Arc<[GenericParam]> = self.program.funcs[id].generics.clone().into();
        let env = self.env_of(id, generics);
        let this = self.this_of(owner);
        let of = self.trait_of(owner);
        match source {
            Source::None | Source::Intrinsic | Source::Kernel(_) => {}
            Source::Version(kernel, code) => self.version_body(id, kernel, code),
            Source::Keep(condition) => self.keep_body(id, condition),
            Source::Value(value) => {
                let ret = self.program.funcs[id].ret;
                let mut body = Body::new(self, env, names, this);
                body.scope.of = of;
                body.func = Some(id);
                body.enter(Ret::Known(ret), false);
                if let Owner::Component(comp) = owner {
                    body.inside = Some((comp, mosaic_ir::BlockId(0)));
                }
                body.parameters(id);
                let expr = body.check(value, ret);
                body.finish(id, expr);
            }
            Source::Func(ast) => {
                let Some(code) = &ast.body else {
                    return;
                };
                let ret = self.program.funcs[id].ret;
                let mut body = Body::new(self, env, names, this);
                body.scope.of = of;
                body.func = Some(id);
                body.stating = body.c.stating_of(id);
                body.enter(Ret::Known(ret), ast.is_async);
                for (i, need) in needs.iter().enumerate() {
                    body.names.push((need.name.name, LocalName::Need(i)));
                }
                body.needs = needs;
                match owner {
                    Owner::Component(comp) => {
                        body.inside = Some((comp, mosaic_ir::BlockId(0)));
                        body.of_service = body.c.taken_from(comp, ast.name.span);
                    }
                    Owner::Theme(theme) => body.theme = Some(theme),
                    _ => {}
                }
                body.parameters(id);
                let expr = body.function_code(code, ret, ast);
                body.finish(id, expr);
            }
        }
        if let (true, Some(ast)) = (quiet, source.func()) {
            self.take_back(before, ast.span);
        }
    }

    fn condition_body(&mut self, id: FuncId, refined: mosaic_ir::RefinedId, module: ModuleId) {
        let place = self.refined[refined];
        let base = self.program.refined[refined].base;
        let func = &mut self.program.funcs[id];
        if func.params > 0 {
            // Its own condition makes values of the type.
            return;
        }
        let Some(condition) = &place.ast.condition else {
            return;
        };
        func.locals.push(Local {
            name: sym().self_,
            ty: base,
            mutable: false,
            span: place.ast.name.span,
        });
        func.params = 1;
        func.defaults = vec![None];
        func.ret = TypeTable::BOOL;
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.func = Some(id);
        body.enter(Ret::Known(TypeTable::BOOL), false);
        body.parameters(id);
        let expr = body.check(condition, TypeTable::BOOL);
        body.finish(id, expr);
    }

    /// Checks the value of a constant, unless that has been done.
    pub fn global(&mut self, id: GlobalId) {
        let info = &self.globals[id];
        if info.state != GlobalState::New {
            return;
        }
        let (ast, module, owner) = (info.ast, info.module, info.owner);
        let declared = ast.ty.is_some().then(|| self.program.globals[id].ty);
        self.globals[id].state = GlobalState::Open;
        let this = owner.map(|o| self.extends[o].ty);
        let env = Env::module(module);
        let (code, effects, uses) = self.constant_code(&ast.value, declared, env, this);
        let ty = code.expr.ty;
        let global = &mut self.program.globals[id];
        if global.ty == TypeTable::ERROR && declared.is_none() {
            global.ty = ty;
        }
        global.value = code;
        let ty = global.ty;
        self.const_type(id, ty);
        let info = &mut self.globals[id];
        info.state = GlobalState::Done;
        info.effects = effects;
        info.uses = uses;
        let def = info.def;
        self.index.definitions[def].meaning = Meaning::Type(ty);
    }

    /// Checks the value of a token, which can use tokens and the functions of its theme.
    pub fn token_code(
        &mut self,
        theme: ThemeId,
        token: TokenId,
        value: &'a ast::Expr,
        ty: Want,
    ) -> (Code, Vec<Effect>, Vec<FuncId>) {
        let outer = self.tokens.made.replace(token);
        let env = Env::module(self.themes.infos[theme].module);
        let mut body = Body::new(self, env, TypeParams::from([]), None);
        body.is_constant = true;
        body.theme = Some(theme);
        body.enter(Ret::Nothing, false);
        let expr = match ty {
            Some(ty) => body.check(value, ty),
            None => body.value(value, None),
        };
        let frame = body.leave();
        self.tokens.made = outer;
        let code = Code {
            locals: frame.locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        (code, frame.effects, frame.closures)
    }

    /// Checks an expression outside of functions.
    pub fn constant_code(
        &mut self,
        value: &'a ast::Expr,
        ty: Want,
        env: Env,
        this: Option<TyId>,
    ) -> (Code, Vec<Effect>, Vec<(Mention, Span)>) {
        self.constant_with(env, this, |body| match ty {
            Some(ty) => body.check(value, ty),
            None => body.value(value, None),
        })
    }

    /// The value that the app gives to a context.
    pub fn context_of_app(
        &mut self,
        id: ContextId,
        value: &'a ast::Expr,
        name: Span,
        env: Env,
    ) -> (Code, Vec<Effect>) {
        let ty = self.program.contexts[id].ty;
        let (code, effects, _) =
            self.constant_with(env, None, |body| body.context_value(value, ty, name));
        (code, effects)
    }

    fn constant_with(
        &mut self,
        env: Env,
        this: Option<TyId>,
        make: impl FnOnce(&mut Body<'_, 'a>) -> Expr,
    ) -> (Code, Vec<Effect>, Vec<(Mention, Span)>) {
        let mut body = Body::new(self, env, TypeParams::from([]), this);
        body.is_constant = true;
        body.enter(Ret::Nothing, false);
        let expr = make(&mut body);
        let frame = body.leave();
        let code = Code {
            locals: frame.locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        (code, frame.effects, frame.uses)
    }

    /// The expression of a default, checked in a place of its own.
    pub(super) fn default_code(
        &mut self,
        of: DefaultOf,
        value: &'a ast::Expr,
        ty: TyId,
        env: Env,
        names: TypeParams,
        this: Option<TyId>,
    ) -> (Expr, Frame) {
        let mut body = Body::new(self, env, names, this);
        body.default_of = Some(of);
        body.func = match of {
            DefaultOf::Param(func, _) => Some(func),
            DefaultOf::Field(..) | DefaultOf::Part(..) => None,
        };
        body.enter(Ret::Nothing, false);
        let expr = body.check(value, ty);
        let frame = body.leave();
        (expr, frame)
    }

    /// Makes a function for code that has none of its own.
    pub(super) fn synthesize(
        &mut self,
        name: Symbol,
        span: Span,
        module: ModuleId,
        generics: Vec<GenericParam>,
        names: TypeParams,
        ret: TyId,
    ) -> FuncId {
        let id = self.new_func(name, span, FuncInfo::made(module, Owner::Made, names));
        let func = &mut self.program.funcs[id];
        func.generics = generics;
        func.ret = ret;
        id
    }
}

/// The value of a context that has none and that nothing provides. The checker reports it, so a program gets here only by a way that it can't see.
fn stops_without(name: ast::Ident, ty: TyId) -> Expr {
    let text = format!("nothing provides the context `{}`", name.name);
    let text = Expr::new(
        ExprKind::Const(Const::Str(Symbol::new(&text))),
        TypeTable::STR,
        name.span,
    );
    let stop = ExprKind::Panic(Box::new(text));
    to_type(Expr::new(stop, TypeTable::NEVER, name.span), ty)
}
