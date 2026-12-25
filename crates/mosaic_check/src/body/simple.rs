//! Default values of parameters and fields.
//!
//! A literal is put into each call that leaves the argument out. Anything else becomes a function without parameters, so that
//! it is checked and kept once.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{
    Code, EnumId, Expr, ExprKind, FuncBody, FuncId, GenericParam, StructId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::infer::is_inert;
use super::proof::has_errors;
use crate::checker::{Checker, Mention};
use crate::decl::{DefaultOf, Owner, TypeParams};
use crate::effects::EffectKind;
use crate::members::Env;

/// A default value that was checked.
#[derive(Clone, Debug)]
pub(crate) enum Default {
    /// It can be put into every call.
    Simple(Expr),
    /// This function gives it. It has the type parameters of the function or struct.
    Func(FuncId),
    /// Something in it was reported.
    Error,
}

/// How large an expression may be to be repeated in each call.
const SMALL: usize = 12;

impl<'a> Body<'_, 'a> {
    /// The value of an argument or field that isn't given.
    pub(super) fn use_default(
        &mut self,
        of: DefaultOf,
        type_args: &[TyId],
        ty: TyId,
        span: Span,
    ) -> Expr {
        match self.c.default_value(of) {
            Default::Simple(value) => {
                each_expr(&value, &mut |e| {
                    if let ExprKind::Global(id) = e.kind {
                        self.mention(Mention::Const(id), span);
                    }
                });
                // A text keeps its place, by which it gets its translations.
                match self.c.notes.is_on && value.ty == TypeTable::STR {
                    true => value,
                    false => Expr { span, ..value },
                }
            }
            Default::Func(func) => {
                self.effect(EffectKind::Call(func), span);
                self.mention(Mention::Func(func), span);
                let kind = ExprKind::Call(func, type_args.to_vec(), Vec::new());
                Expr::new(kind, ty, span)
            }
            Default::Error => Expr::new(ExprKind::Error, ty, span),
        }
    }
}

/// A default as it is written.
struct Written<'a> {
    value: &'a ast::Expr,
    ty: TyId,
    env: Env,
    names: TypeParams,
    generics: Vec<GenericParam>,
    this: Option<TyId>,
    name: Symbol,
}

impl<'a> Checker<'a> {
    fn written_default(&mut self, of: DefaultOf) -> Option<Written<'a>> {
        match of {
            DefaultOf::Param(func, param) => {
                let info = &self.funcs[func];
                let (owner, names) = (info.owner, info.names.clone());
                let params = info.source.params();
                let has_self = info.sig.as_ref().is_some_and(|s| s.this.is_some());
                let written = param.checked_sub(u32::from(has_self))?;
                let mut params = params.iter().filter(|p| !p.is_out);
                let value = params.nth(written as usize)?.default.as_ref()?;
                let program = &self.program.funcs[func];
                let generics = program.generics.clone();
                let local = &program.locals.raw[param as usize];
                let (ty, name) = (local.ty, format!("{}.{}", program.name, local.name));
                Some(Written {
                    value,
                    ty,
                    env: self.env_of(func, generics.clone().into()),
                    names,
                    generics,
                    this: self.this_of(owner),
                    name: Symbol::new(&name),
                })
            }
            DefaultOf::Field(id, field) => {
                let place = self.structs[id];
                let value = place.ast.fields.get(field as usize)?.default.as_ref()?;
                let program = &self.program.structs[id];
                let generics = program.generics.clone();
                let ty = program.fields[field as usize].ty;
                let name = format!("{}.{}", program.name, program.fields[field as usize].name);
                Some(Written {
                    value,
                    ty,
                    env: Env {
                        module: place.module,
                        generics: generics.clone().into(),
                        this_trait: None,
                    },
                    names: self.struct_names[id].clone(),
                    generics,
                    this: Some(self.struct_type(id)),
                    name: Symbol::new(&name),
                })
            }
            DefaultOf::Part(id, case, part) => {
                let place = self.enums[id];
                let ast = &place.ast?.cases.get(case as usize)?.payload;
                let value = ast.get(part as usize)?.default.as_ref()?;
                let program = &self.program.enums[id];
                let generics = program.generics.clone();
                let of = &program.cases[case as usize];
                let (label, ty) = of.payload[part as usize];
                let label = label.map_or_else(|| part.to_string(), |label| label.to_string());
                let name = format!("{}.{}.{label}", program.name, of.name);
                Some(Written {
                    value,
                    ty,
                    env: Env {
                        module: place.module,
                        generics: generics.clone().into(),
                        this_trait: None,
                    },
                    names: self.enum_names[id].clone(),
                    generics,
                    this: Some(self.enum_type(id)),
                    name: Symbol::new(&name),
                })
            }
        }
    }

    /// Checks a default, unless that has been done.
    pub(super) fn default_value(&mut self, of: DefaultOf) -> Default {
        if let Some(known) = self.defaults.get(&of) {
            return known.clone();
        }
        let Some(written) = self.written_default(of) else {
            return Default::Error;
        };
        let Written {
            value,
            ty,
            env,
            names,
            generics,
            this,
            name,
        } = written;
        let module = env.module;
        let mut made = None;
        if !is_literal(value) {
            // The function that has the default can be called in it.
            let id = self.synthesize(
                name,
                value.span,
                module,
                generics.clone(),
                names.clone(),
                ty,
            );
            self.defaults.insert(of, Default::Func(id));
            made = Some(id);
        }
        let (expr, frame) = self.default_code(of, value, ty, env, names.clone(), this);
        if self.depends_on_self(&expr) {
            self.report(
                Diagnostic::error(
                    "call.default",
                    value.span,
                    "the default of a function in a trait can't depend on `Self`",
                )
                .note("make it an optional with the default `none`, and choose the value inside"),
            );
            self.defaults.insert(of, Default::Error);
            return Default::Error;
        }
        if has_errors(&expr) {
            if let Some(id) = made {
                self.program.funcs[id].body = FuncBody::Expr(expr);
                self.program.funcs[id].locals = frame.locals;
            }
            self.defaults.insert(of, Default::Error);
            return Default::Error;
        }
        self.default_effects.push(frame.effects.clone());
        if self.can_repeat(&expr) {
            if let Some(id) = made {
                self.program.funcs[id].body = FuncBody::Expr(expr.clone());
            }
            let result = Default::Simple(expr);
            self.defaults.insert(of, result.clone());
            return result;
        }
        let id =
            made.unwrap_or_else(|| self.synthesize(name, value.span, module, generics, names, ty));
        let func = &mut self.program.funcs[id];
        func.locals = frame.locals;
        func.body = FuncBody::Expr(expr);
        let info = &mut self.funcs[id];
        info.effects = frame.effects;
        info.uses = frame.uses;
        info.closures = frame.closures;
        self.defaults.insert(of, Default::Func(id));
        Default::Func(id)
    }

    /// Whether a value is as easy to make as a call, and the same for all type arguments.
    fn can_repeat(&mut self, value: &Expr) -> bool {
        if !is_inert(value) {
            return false;
        }
        let mut types = Vec::new();
        each_expr(value, &mut |e| types.push(e.ty));
        types.len() <= SMALL && !types.into_iter().any(|t| self.has_params(t))
    }

    fn depends_on_self(&mut self, value: &Expr) -> bool {
        let mut types = Vec::new();
        each_expr(value, &mut |e| {
            types.push(e.ty);
            match &e.kind {
                ExprKind::Call(_, args, _) => types.extend(args),
                ExprKind::CallTrait { self_ty, .. } => types.push(*self_ty),
                _ => {}
            }
        });
        types.into_iter().any(|t| self.mentions_self(t))
    }

    fn mentions_self(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            Ty::SelfTy => true,
            other => {
                let mut found = false;
                crate::checker::each_part(other, &mut |part| found |= self.mentions_self(part));
                found
            }
        }
    }

    /// Checks all defaults, and puts them into the program.
    pub(super) fn all_defaults(&mut self) {
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            let info = &self.funcs[id];
            if matches!(info.owner, Owner::Made | Owner::Condition(_))
                || !self.is_code_looked_at(info.module, info.source.place())
                || self.func_waits(id)
            {
                continue;
            }
            let written = info.source.params();
            if written.iter().all(|p| p.default.is_none()) {
                continue;
            }
            let generics = self.program.funcs[id].generics.clone();
            let params = self.program.funcs[id].params;
            let first = info
                .sig
                .as_ref()
                .map_or(0, |s| usize::from(s.this.is_some()));
            let mut defaults: Vec<Option<Code>> = vec![None; params as usize];
            for (i, param) in written.iter().filter(|p| !p.is_out).enumerate() {
                if param.default.is_some() {
                    let at = first + i;
                    let ty = self.program.funcs[id].locals.raw[at].ty;
                    let of = DefaultOf::Param(id, at as u32);
                    defaults[at] = Some(self.default_as_code(of, &generics, ty, param.name.span));
                }
            }
            self.program.funcs[id].defaults = defaults;
        }
        // Those of types also count where nothing in the code uses them: for values out of JSON, and for made up ones.
        for id in (0..self.structs.len()).map(|i| StructId(i as u32)) {
            let place = self.structs[id];
            let name = Some(place.ast.name.span);
            if !self.is_code_looked_at(place.module, name) || self.is_of_library(place.module) {
                continue;
            }
            let generics = self.program.structs[id].generics.clone();
            for (i, field) in place.ast.fields.iter().enumerate() {
                if field.default.is_some() {
                    let ty = self.program.structs[id].fields[i].ty;
                    let of = DefaultOf::Field(id, i as u32);
                    let code = self.default_as_code(of, &generics, ty, field.name.span);
                    self.program.structs[id].fields[i].default = Some(code);
                }
            }
        }
        for id in (0..self.enums.len()).map(|i| EnumId(i as u32)) {
            let place = self.enums[id];
            let Some(ast) = place.ast else {
                continue;
            };
            let name = Some(ast.name.span);
            if !self.is_code_looked_at(place.module, name) || self.is_of_library(place.module) {
                continue;
            }
            let generics = self.program.enums[id].generics.clone();
            for (case, written) in ast.cases.iter().enumerate() {
                if written.payload.iter().all(|part| part.default.is_none()) {
                    continue;
                }
                let mut defaults = vec![None; written.payload.len()];
                for (i, part) in written.payload.iter().enumerate() {
                    if part.default.is_some() {
                        let ty = self.program.enums[id].cases[case].payload[i].1;
                        let of = DefaultOf::Part(id, case as u32, i as u32);
                        let span = part.name.map_or(part.ty.span, |name| name.span);
                        defaults[i] = Some(self.default_as_code(of, &generics, ty, span));
                    }
                }
                self.program.enums[id].cases[case].defaults = defaults;
            }
        }
    }

    fn default_as_code(
        &mut self,
        of: DefaultOf,
        generics: &[GenericParam],
        ty: TyId,
        span: Span,
    ) -> Code {
        Code::constant(match self.default_value(of) {
            Default::Simple(value) => value,
            Default::Func(func) => {
                let args = generics.iter().enumerate();
                let args = args
                    .map(|(i, g)| self.ty(Ty::Param(i as u32, g.name)))
                    .collect();
                Expr::new(ExprKind::Call(func, args, Vec::new()), ty, span)
            }
            Default::Error => Expr::new(ExprKind::Error, ty, span),
        })
    }
}

/// Whether an expression is one that nothing has to be called for.
pub(crate) fn is_literal(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Number(_) | K::Bool(_) | K::None | K::Char(_) | K::Color(_) => true,
        K::Str(parts) => parts.iter().all(|p| matches!(p, ast::StrPart::Text(_))),
        K::Paren(inner) | K::Unary(ast::UnaryOp::Neg, inner) => is_literal(inner),
        K::List(items) | K::Tuple(items) => items.iter().all(is_literal),
        _ => false,
    }
}
