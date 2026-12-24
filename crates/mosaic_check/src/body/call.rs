//! Calls of everything that can be called.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Conversion, EnumId, Expr, ExprKind, FuncId, JsonOp, RefinedId, StmtKind, StructId, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast;

use super::infer::{Called, Callee, Defaults, Given};
use super::members::{Object, Target, known_types};
use super::{Body, Direct, Want};
use crate::checker::Mention;
use crate::decl::{Def, OtherId, ParamSig, Sig, Structural};
use crate::effects::EffectKind;
use crate::members::TypeOrName;
use crate::syms::sym;

impl<'a> Body<'_, 'a> {
    /// `f(a, b: c)`
    pub(super) fn call(&mut self, e: &'a ast::Expr, call: &'a ast::Call, want: Want) -> Expr {
        let callee = &call.callee;
        let given = Given {
            type_args: &call.type_args,
            args: call.args.as_deref().unwrap_or(&[]),
            span: e.span,
            name: name_span(callee),
            children: call.children.as_ref(),
            parens: call.args_span,
        };
        let target = match &callee.kind {
            ast::ExprKind::Name(name) => self.named(ast::Ident {
                name: *name,
                span: callee.span,
            }),
            ast::ExprKind::Member {
                object,
                name,
                optional,
            } if !optional || self.found_in_chain_is(callee) => self.member(callee, object, *name),
            ast::ExprKind::Implied(name) => {
                let want = want.or(self.implied);
                self.implied(*name, want)
            }
            _ => {
                let value = self.object(callee);
                Target::Value(value)
            }
        };
        self.call_target(target, given, want)
    }

    fn call_target(&mut self, target: Target<'a>, given: Given<'a>, want: Want) -> Expr {
        match target {
            Target::Error => {
                self.quietly(given);
                self.error(given.span)
            }
            Target::Value(value) => self.call_value(value, given, want),
            Target::Func { func, known, this } => self.call_func(func, known, this, given, want),
            Target::Several { funcs, this } => {
                let (func, known) = self.choose(&funcs, given);
                self.call_func(func, known, this, given, want)
            }
            Target::Mutating {
                func,
                known,
                this,
                object,
            } => self.call_mutating(func, known, *this, object, given, want),
            Target::Trait {
                of,
                args,
                method,
                on,
                this,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                let sig = self.c.sig(func);
                let outer = args.len();
                let callee = Callee {
                    defaults: Defaults::Func(func, u32::from(sig.this.is_some())),
                    sig,
                    known: args.iter().map(|a| Some(*a)).collect(),
                    this: Some(on),
                    direct: Direct::To(func),
                };
                let called = self.call_with(&callee, given, want);
                self.called(func, given);
                let mut values: Vec<Expr> = this.map(|t| *t).into_iter().collect();
                values.extend(called.values);
                self.add_contexts(func, &mut values, given.span);
                let expr = Expr::new(
                    ExprKind::CallTrait {
                        of,
                        args,
                        method,
                        self_ty: on,
                        type_args: called.type_args[outer..].to_vec(),
                        values,
                    },
                    called.ret,
                    given.span,
                );
                let expr = after(called.before, expr);
                self.maybe_task(expr, callee.sig.is_async, given)
            }
            Target::With(id, ty, value) => self.with(id, ty, *value, given),
            Target::Case(id, case, known) => self.make_case(id, case, known, given, want),
            Target::Type(TypeOrName::Type(ty)) => self.call_type(ty, given, want),
            Target::Type(TypeOrName::Name(def)) => self.call_type_name(def, given, want),
            Target::From(id) => self.refined_from(id, given),
            Target::Clamp(id) => self.refined_clamp(id, given),
            Target::Event(number, sig) => {
                let callee = Callee {
                    sig: sig.clone(),
                    known: Vec::new(),
                    this: None,
                    defaults: Defaults::None,
                    direct: Direct::No,
                };
                let called = self.call_with(&callee, given, None);
                self.effect(EffectKind::Emit(sig.name), given.name);
                let expr = Expr::new(
                    ExprKind::Emit(number, called.values),
                    TypeTable::VOID,
                    given.span,
                );
                after(called.before, expr)
            }
            Target::Service(id, method) => {
                let func = self.c.program.services[id].methods[method as usize];
                let sig = self.c.sig(func);
                let is_async = sig.is_async;
                let callee = Callee {
                    sig,
                    known: Vec::new(),
                    this: None,
                    defaults: Defaults::Func(func, 0),
                    direct: Direct::No,
                };
                let called = self.call_with(&callee, given, want);
                self.called(func, given);
                let expr = Expr::new(
                    ExprKind::CallService(id, method, called.values),
                    called.ret,
                    given.span,
                );
                let expr = after(called.before, expr);
                self.maybe_task(expr, is_async, given)
            }
            Target::Other(id) => self.call_other(id, given),
            Target::NotAValue(def) => {
                self.quietly(given);
                self.not_callable(def, given);
                self.error(given.span)
            }
        }
    }

    /// Checks arguments of something that is wrong itself, so that names in them count as used.
    fn quietly(&mut self, given: Given<'a>) {
        let marks = self.c.diagnostics.len();
        for arg in given.args {
            if let ast::ArgKind::Value { value, .. } = &arg.kind {
                self.expr(value, Some(TypeTable::ERROR));
            }
        }
        // What only follows from the missing function isn't worth a word, but unknown names are.
        let new = self.c.diagnostics.split_off(marks);
        let kept = new.into_iter().filter(|d| {
            matches!(d.code, "name.unknown" | "context.not_consumed" | "name.self")
        });
        self.c.diagnostics.extend(kept);
    }

    fn call_other(&mut self, id: OtherId, given: Given<'a>) -> Expr {
        self.quietly(given);
        let value = self.later(given.span);
        if self.c.others[id].is_view() {
            return Expr {
                ty: TypeTable::ERROR,
                ..value
            };
        }
        value
    }

    /// Notes that a function is called.
    fn called(&mut self, func: FuncId, given: Given<'a>) {
        self.effect(EffectKind::Call(func), given.name);
        self.mention(Mention::Func(func), given.name);
    }

    /// Values of contexts, which a function gets after its own arguments.
    pub(super) fn add_contexts(&mut self, func: FuncId, values: &mut Vec<Expr>, span: Span) {
        if self.c.funcs[func].needs.is_none() {
            return;
        }
        for context in self.c.funcs[func].contexts() {
            let value = self.context(context, span).unwrap_or_else(|| {
                // `needs.missing` says it.
                let ty = self.c.program.contexts[context].ty;
                Expr::new(ExprKind::Error, ty, span)
            });
            values.push(value);
        }
    }

    fn call_func(
        &mut self,
        func: FuncId,
        known: Vec<Option<TyId>>,
        this: Option<Box<Expr>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let sig = self.c.sig(func);
        if matches!(self.c.funcs[func].source, crate::decl::Source::Value(_)) && this.is_none() {
            // `List.empty()` for a constant: the parentheses are too much, or call what it is.
            let value = self.use_target(
                Target::Func {
                    func,
                    known,
                    this,
                },
                want,
                given.name,
            );
            return self.call_value(value, given, want);
        }
        let has_self = sig.this.is_some();
        let callee = Callee {
            defaults: Defaults::Func(func, u32::from(has_self)),
            sig,
            known,
            this: None,
            direct: Direct::To(func),
        };
        let called = self.call_with(&callee, given, want);
        self.called(func, given);
        self.finish_call(func, this, called, &callee.sig, given)
    }

    fn finish_call(
        &mut self,
        func: FuncId,
        this: Option<Box<Expr>>,
        called: Called,
        sig: &Sig,
        given: Given<'a>,
    ) -> Expr {
        let span = given.span;
        if self.c.lang.panic == Some(func) {
            let message = called.values.into_iter().next();
            let message = message.unwrap_or_else(|| self.error(span));
            let expr = Expr::new(ExprKind::Panic(Box::new(message)), TypeTable::NEVER, span);
            return after(called.before, expr);
        }
        if self.c.lang.print == Some(func) {
            self.frame().effects.push(crate::effects::Effect {
                kind: EffectKind::Print,
                span: given.name,
            });
        }
        let lang = &self.c.lang;
        let json = match () {
            () if lang.encode == Some(func) && called.given.get(1) != Some(&true) => {
                Some(JsonOp::Encode)
            }
            () if lang.decode == Some(func) => Some(JsonOp::Decode),
            () => None,
        };
        if lang.encode == Some(func) || lang.decode == Some(func) {
            self.must_be_codable(called.type_args[0], given);
        }
        if let Some(op) = json {
            let value = called.values.into_iter().next();
            let value = value.unwrap_or_else(|| self.error(span));
            let expr = Expr::new(ExprKind::Json(op, Box::new(value)), called.ret, span);
            return after(called.before, expr);
        }
        let mut before = Vec::new();
        let mut values: Vec<Expr> = Vec::with_capacity(called.values.len() + 1);
        if let Some(this) = this {
            // `self` is evaluated before arguments that were moved to the front.
            values.push(if called.before.is_empty() {
                *this
            } else {
                self.name_value(*this, &mut before)
            });
        }
        before.extend(called.before);
        values.extend(called.values);
        self.add_contexts(func, &mut values, span);
        let expr = Expr::new(
            ExprKind::Call(func, called.type_args, values),
            called.ret,
            span,
        );
        let expr = after(before, expr);
        self.maybe_task(expr, sig.is_async, given)
    }

    fn must_be_codable(&mut self, ty: TyId, given: Given<'a>) {
        if self.c.has_error(ty) || self.c.has(ty, Structural::Codable, &self.env) {
            return;
        }
        // The bound of the declaration, if it has one, has reported it.
        let marks = self.c.diagnostics.iter().rev();
        if marks
            .take(4)
            .any(|d| d.code == "generic.bound" && d.span == given.name)
        {
            return;
        }
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "generic.bound",
            given.name,
            format!("a `{shown}` can't be turned into JSON, because it isn't `Codable`"),
        );
        if let Some(part) = self.c.culprit(ty, Structural::Codable, &self.env) {
            diagnostic = diagnostic.note(format!("it holds a `{}`", self.show(part)));
        }
        self.report(diagnostic);
    }

    /// The type and effects of a call of an `async` function: it starts a task.
    fn maybe_task(&mut self, expr: Expr, is_async: bool, given: Given<'a>) -> Expr {
        if !is_async {
            return expr;
        }
        self.start_task(expr, given)
    }

    fn call_mutating(
        &mut self,
        func: FuncId,
        known: Vec<Option<TyId>>,
        this: Expr,
        object: Object<'a>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let sig = self.c.sig(func);
        let name = sig.name;
        let callee = Callee {
            sig,
            known,
            this: None,
            defaults: Defaults::Func(func, 1),
            direct: Direct::To(func),
        };
        let this_ty = this.ty;
        let place = self.place(this, object, super::place::Use::Mutate(name));
        let called = self.call_with(&callee, given, want);
        self.called(func, given);
        let Some(place) = place else {
            return Expr::new(ExprKind::Error, called.ret, given.span);
        };
        debug_assert_eq!(place.ty, this_ty);
        self.changed(&place, given.name);
        let expr = Expr::new(
            ExprKind::CallMut(func, called.type_args, Box::new(place), called.values),
            called.ret,
            given.span,
        );
        after(called.before, expr)
    }

    /// Calls a function value.
    fn call_value(&mut self, value: Expr, given: Given<'a>, want: Want) -> Expr {
        let kind = self.c.kind(value.ty).clone();
        let Ty::Func {
            is_async,
            params,
            ret,
        } = kind
        else {
            self.quietly(given);
            if value.ty == TypeTable::ERROR {
                return self.error(given.span);
            }
            let shown = self.show(value.ty);
            let text = self.shorten(given.name);
            let inner = self.c.below_optionals(value.ty);
            let diagnostic = if inner != value.ty && matches!(self.c.kind(inner), Ty::Func { .. }) {
                Diagnostic::error(
                    "type.optional",
                    given.name,
                    format!("`{text}` can be `none`, and then there is nothing to call"),
                )
                .note(format!("`if let f = {text} {{ f(…) }}` calls it if it is there"))
            } else {
                let diagnostic = Diagnostic::error(
                    "call.not_callable",
                    given.name,
                    format!("`{text}` is a `{shown}`, not a function"),
                );
                match given.parens {
                    Some(parens) if given.args.is_empty() && given.children.is_none() => diagnostic
                        .fix(FixStatus::Certain, "remove the parentheses", parens, ""),
                    _ => diagnostic,
                }
            };
            self.report(diagnostic);
            return self.error(given.span);
        };
        let name = Symbol::new(&self.shorten(given.name));
        let sig = Sig {
            name,
            generics: Vec::new(),
            params: params
                .iter()
                .map(|ty| ParamSig {
                    name: Symbol::EMPTY,
                    ty: *ty,
                    has_default: false,
                    span: given.name,
                })
                .collect(),
            this: None,
            ret,
            is_async,
        };
        let callee = Callee {
            sig: Rc::new(sig),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: if is_async || ret == TypeTable::VOID { Direct::No } else { Direct::Pure },
        };
        let called = self.call_with(&callee, given, want);
        if is_async || ret == TypeTable::VOID {
            self.effect(EffectKind::Action, given.name);
        }
        let expr = Expr::new(
            ExprKind::CallValue(Box::new(value), called.values),
            ret,
            given.span,
        );
        let expr = after(called.before, expr);
        self.maybe_task(expr, is_async, given)
    }

    /// Of functions with the same name, the one that the arguments are for.
    fn choose(
        &mut self,
        funcs: &[(FuncId, Vec<Option<TyId>>)],
        given: Given<'a>,
    ) -> (FuncId, Vec<Option<TyId>>) {
        let fits = |sig: &Sig| {
            let mut has = vec![false; sig.params.len()];
            let mut next = 0;
            for arg in given.args {
                let ast::ArgKind::Value { name, .. } = &arg.kind else {
                    continue;
                };
                let at = match name {
                    Some(name) => sig.params.iter().position(|p| p.name == name.name),
                    None => {
                        next += 1;
                        Some(next - 1)
                    }
                };
                match at {
                    Some(at) if at < has.len() && !has[at] => has[at] = true,
                    _ => return false,
                }
            }
            let mut params = sig.params.iter().zip(&has);
            params.all(|(p, has)| *has || p.has_default)
        };
        let found = funcs.iter().find(|(f, _)| fits(&self.c.sig(*f)));
        // With wrong arguments, one with a similar number of them is most likely meant.
        let found = found.or_else(|| {
            funcs
                .iter()
                .min_by_key(|(f, _)| self.c.sig(*f).params.len().abs_diff(given.args.len()))
        });
        let found = found.unwrap_or(&funcs[0]).clone();
        if let Some(def) = self.c.funcs[found.0].def {
            self.c.index.refer(given.name, def);
        }
        found
    }

    // Making values

    fn make_struct(
        &mut self,
        id: StructId,
        known: Vec<Option<TyId>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let callee = Callee {
            sig: self.c.struct_sig(id),
            known,
            this: None,
            defaults: Defaults::Struct(id),
            direct: Direct::Pure,
        };
        let called = self.call_with(&callee, given, want);
        let expr = Expr::new(ExprKind::Struct(called.values), called.ret, given.span);
        after(called.before, expr)
    }

    fn make_case(
        &mut self,
        id: EnumId,
        case: u32,
        known: Vec<Option<TyId>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let mut sig = self.c.case_sig(id, case);
        let mut known = known;
        known.resize(sig.generics.len(), None);
        // `.ok()` for a `Result<void, E>`: a part without a value isn't given.
        if let Some(want) = want {
            let below = self.c.below_optionals(want);
            let below = self.c.underlying(below);
            let mut found = known.clone();
            if self.c.unify(sig.ret, below, &mut found) {
                let args = known_types(&found);
                let types: Vec<TyId> = sig.params.iter().map(|p| p.ty).collect();
                let types = self.c.subst_all(&types, &args, None);
                if types.contains(&TypeTable::VOID) {
                    known = found;
                    let params = sig.params.iter().zip(&types);
                    let params = params.filter(|(_, ty)| **ty != TypeTable::VOID);
                    sig = Rc::new(Sig {
                        name: sig.name,
                        generics: sig.generics.clone(),
                        params: params.map(|(p, _)| p.clone()).collect(),
                        this: None,
                        ret: sig.ret,
                        is_async: false,
                    });
                }
            }
        }
        if sig.params.is_empty() && given.args.is_empty() && given.parens.is_some() {
            let declared = self.c.case_sig(id, case).params.len();
            if declared == 0 {
                let name = sig.name;
                self.report(
                    Diagnostic::error(
                        "call.not_callable",
                        given.name,
                        format!("the case `{name}` has no payload, so it takes no parentheses"),
                    )
                    .fix(
                        FixStatus::Certain,
                        "remove the parentheses",
                        given.parens.unwrap_or(given.name),
                        "",
                    ),
                );
            }
        }
        let callee = Callee {
            sig,
            known,
            this: None,
            defaults: Defaults::None,
            direct: Direct::Pure,
        };
        let called = self.call_with(&callee, given, want);
        let payload = self.c.program.enums[id].cases[case as usize].payload.len();
        let mut values = called.values.into_iter();
        let full = self.c.case_sig(id, case);
        let parts: Vec<Expr> = (0..payload)
            .map(|i| {
                let ty = self.c.subst(full.params[i].ty, &called.type_args, None);
                if ty == TypeTable::VOID {
                    self.void(given.span)
                } else {
                    values.next().unwrap_or_else(|| self.error(given.span))
                }
            })
            .collect();
        let expr = Expr::new(ExprKind::Variant(case, parts), called.ret, given.span);
        after(called.before, expr)
    }

    /// `value.with(name: "x")`
    fn with(&mut self, id: StructId, ty: TyId, value: Expr, given: Given<'a>) -> Expr {
        let declared = self.c.struct_sig(id);
        let Ty::Struct(_, args) = self.c.kind(ty).clone() else {
            return self.error(given.span);
        };
        for arg in given.args {
            if let ast::ArgKind::Value { name: None, .. } = &arg.kind {
                self.quietly(given);
                self.report(
                    Diagnostic::error(
                        "call.arguments",
                        arg.span,
                        "`with` changes fields by their names",
                    )
                    .note(format!("its parameters: {}", self.c.show_params(&declared))),
                );
                return Expr::new(ExprKind::Error, ty, given.span);
            }
        }
        let params: Vec<ParamSig> = declared
            .params
            .iter()
            .map(|p| ParamSig {
                name: p.name,
                ty: self.c.subst(p.ty, &args, None),
                has_default: true,
                span: p.span,
            })
            .collect();
        let callee = Callee {
            sig: Rc::new(Sig {
                name: sym().with,
                generics: Vec::new(),
                params,
                this: None,
                ret: ty,
                is_async: false,
            }),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::Pure,
        };
        let called = self.call_with(&callee, given, None);
        let mut before = Vec::new();
        let value = self.name_value(value, &mut before);
        before.extend(called.before);
        let mut fields = Vec::with_capacity(called.values.len());
        for (i, new) in called.values.into_iter().enumerate() {
            fields.push(if called.given[i] {
                new
            } else {
                let ty = callee.sig.params[i].ty;
                Expr::new(
                    ExprKind::Field(Box::new(value.clone()), i as u32),
                    ty,
                    given.name,
                )
            });
        }
        let expr = Expr::new(ExprKind::Struct(fields), ty, given.span);
        after(before, expr)
    }

    // Types

    fn call_type_name(
        &mut self,
        def: crate::decl::TypeDef,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        let def = match def {
            crate::decl::TypeDef::Alias(id) => match self.c.alias(id).1 {
                ty if matches!(self.c.kind(ty), Ty::Struct(..)) => match self.c.kind(ty) {
                    Ty::Struct(id, _) => crate::decl::TypeDef::Struct(*id),
                    _ => def,
                },
                _ => def,
            },
            other => other,
        };
        if let crate::decl::TypeDef::Struct(id) = def {
            return self.make_struct(id, Vec::new(), given, want);
        }
        self.quietly(given);
        self.no_such_call(None, given);
        self.error(given.span)
    }

    fn call_type(&mut self, ty: TyId, given: Given<'a>, want: Want) -> Expr {
        match self.c.kind(ty).clone() {
            Ty::Error => {
                self.quietly(given);
                self.error(given.span)
            }
            Ty::Struct(id, args) => {
                let known = args.iter().map(|a| Some(*a)).collect();
                self.make_struct(id, known, given, want)
            }
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => self.convert_call(ty, given, want),
            _ => {
                self.quietly(given);
                self.no_such_call(Some(ty), given);
                self.error(given.span)
            }
        }
    }

    /// A type that can't be called, with what makes values of it instead.
    fn no_such_call(&mut self, ty: Option<TyId>, given: Given<'a>) {
        let text = self.shorten(given.name);
        let mut diagnostic = Diagnostic::error(
            "call.not_callable",
            given.name,
            format!("`{text}` can't be called"),
        );
        match ty.map(|ty| self.c.kind(ty)) {
            Some(Ty::Refined(_)) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("`{text}(…)` doesn't say what happens if the value isn't allowed"),
                )
                .note(format!("`{text}.from(…)` gives `none` then, and `{text}.clamp(…)` the nearest value that is"));
            }
            Some(Ty::Enum(id, _)) => {
                let cases = self.c.program.enums[*id].cases.iter().take(4);
                let cases: Vec<String> = cases.map(|c| format!("{text}.{}", c.name)).collect();
                diagnostic = diagnostic.note(format!(
                    "a value of it is one of its cases: {}",
                    crate::text::list_of_names(cases.iter())
                ));
            }
            Some(Ty::Str) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    "a value becomes a text inside of one: `\"$value\"`",
                );
                if let [arg] = given.args
                    && let Some(parens) = given.parens
                {
                    let value = self.c.text(arg.span).to_string();
                    let plain = value.chars().all(|c| c.is_alphanumeric() || c == '_')
                        && value.starts_with(|c: char| c.is_lowercase());
                    let new = if plain { format!("\"${value}\"") } else { format!("\"${{{value}}}\"") };
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        "use an interpolation",
                        given.name.to(parens),
                        new,
                    );
                }
            }
            _ => {
                let has_from = matches!(text.as_str(), "Set");
                if has_from {
                    diagnostic = diagnostic.note("`Set.from(items)` makes a set of a list, and `[a, b]` is one where a set is expected");
                } else if matches!(text.as_str(), "List" | "Map") {
                    diagnostic = diagnostic.note("a list is written `[a, b]`, and a map `[key: value]`");
                }
            }
        }
        self.report(diagnostic);
    }

    fn not_callable(&mut self, def: Def, given: Given<'a>) {
        let what = self.c.what(def);
        let text = self.shorten(given.name);
        self.report(Diagnostic::error(
            "call.not_callable",
            given.name,
            format!("`{text}` is {what}, so it can't be called"),
        ));
    }

    /// The single argument of `float(x)` or `Percent.from(x)`.
    fn single(&mut self, given: Given<'a>, of: &str) -> Option<&'a ast::Expr> {
        if let [arg] = given.args
            && let ast::ArgKind::Value { name, value, .. } = &arg.kind
            && given.children.is_none()
        {
            if let Some(name) = name {
                self.report(Diagnostic::error(
                    "call.unknown_name",
                    name.span,
                    format!("`{of}` takes one value without a name"),
                ));
            }
            return Some(value);
        }
        self.quietly(given);
        self.report(Diagnostic::error(
            "call.arguments",
            given.parens.unwrap_or(given.name),
            format!("`{of}` takes one value"),
        ));
        None
    }

    /// `int64(n)`, `float(n)`, `px(x)`
    fn convert_call(&mut self, ty: TyId, given: Given<'a>, want: Want) -> Expr {
        let span = given.span;
        let name = self.show(ty);
        if matches!(ty, TypeTable::DURATION | TypeTable::RATIO | TypeTable::BYTES) {
            self.quietly(given);
            let unit = match ty {
                TypeTable::DURATION => "1ms",
                TypeTable::RATIO => "1x",
                _ => "1kb",
            };
            self.report(
                Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("`{name}(…)` doesn't say which unit is meant"),
                )
                .note(format!("multiply a number by the unit: `{unit} * n`")),
            );
            return self.error(span);
        }
        let Some(arg) = self.single(given, &name) else {
            return Expr::new(ExprKind::Error, ty, span);
        };
        let is_dimension = matches!(self.c.kind(ty), Ty::Dim(_));
        let through = if is_dimension { TypeTable::FLOAT } else { ty };
        let value = self.value(arg, Some(through));
        if value.ty == TypeTable::ERROR || value.ty == TypeTable::NEVER {
            return Expr { ty: if value.ty == TypeTable::NEVER { value.ty } else { ty }, ..value };
        }
        let value = self.to_base(value);
        let is_u32 = matches!(self.c.kind(value.ty), Ty::Int(mosaic_ir::IntTy::U32));
        let converted = if through == TypeTable::FLOAT && is_u32 {
            Ok(Expr::new(
                ExprKind::Convert(Conversion::IntToFloat, Box::new(value)),
                through,
                span,
            ))
        } else {
            self.try_convert(value, through)
        };
        match converted {
            Ok(value) if is_dimension => Expr::new(
                ExprKind::Convert(Conversion::Retag, Box::new(value)),
                ty,
                span,
            ),
            // `float(1.5)` changes nothing, but its place is the whole call.
            Ok(value) => Expr { span, ..value },
            Err(value) => {
                self.lossy(ty, &value, arg, given, want);
                Expr::new(ExprKind::Error, ty, span)
            }
        }
    }

    /// A conversion that could lose something.
    fn lossy(&mut self, ty: TyId, value: &Expr, arg: &'a ast::Expr, given: Given<'a>, want: Want) {
        // Where the number itself is needed, what is `none` needs another one.
        let needs_value = want.is_some_and(|w| !matches!(self.c.kind(w), Ty::Optional(_)));
        let (to, from) = (self.show(ty), self.show(value.ty));
        let text = self.c.text(arg.span).to_string();
        let simple = matches!(
            arg.kind,
            ast::ExprKind::Name(_)
                | ast::ExprKind::Member { .. }
                | ast::ExprKind::Call(_)
                | ast::ExprKind::Paren(_)
                | ast::ExprKind::Index(..)
        );
        let object = if simple { text.clone() } else { format!("({text})") };
        let whole = given.span;
        let mut diagnostic = Diagnostic::error(
            "type.conversion",
            given.name,
            format!("a `{from}` can't always become a `{to}` without losing something"),
        );
        let (a, b) = (self.c.kind(value.ty).clone(), self.c.kind(ty).clone());
        match (a, b) {
            (Ty::Float | Ty::Float32, Ty::Int(_)) if ty == TypeTable::INT => {
                diagnostic = diagnostic
                    .note("`round()`, `floor()`, `ceil()` and `truncate()` say how the fraction goes")
                    .fix(
                        FixStatus::Likely,
                        "round to the nearest whole number",
                        whole,
                        format!("{object}.round()"),
                    );
            }
            (Ty::Int(_), Ty::Float) => {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "take the nearest `float`",
                    whole,
                    format!("{object}.to_float()"),
                );
            }
            (Ty::Float | Ty::Float32 | Ty::Int(_), Ty::Int(_)) => {
                if let Some(new) = self.fallible(value.ty, ty, arg.span) {
                    diagnostic = diagnostic
                        .note(format!("`{new}` gives a `{to}?`, which is `none` for a number that doesn't fit"));
                    diagnostic = or_zero(diagnostic, new, whole, needs_value);
                }
            }
            (Ty::Dim(_), Ty::Float | Ty::Int(_)) => {
                let unit = unit_word(value.ty);
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` has a unit, so it isn't clear which number is meant"),
                )
                .fix(
                    FixStatus::Likely,
                    format!("divide by a unit: the number of `{}`", unit.trim_start_matches('1')),
                    whole,
                    format!("{object} / {unit}"),
                );
            }
            (Ty::Str, Ty::Int(_) | Ty::Float) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a text doesn't always hold a `{to}`"),
                )
                .note(format!("`{to}.parse({text})` gives a `{to}?`, which is `none` for other texts"));
                diagnostic = or_zero(diagnostic, format!("{to}.parse({text})"), whole, needs_value);
            }
            (Ty::Optional(_), _) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` can be `none`, which isn't a `{to}`"),
                )
                .note("`??` gives another value in that case");
            }
            _ => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` isn't a number, so it can't become a `{to}`"),
                );
            }
        }
        self.report(diagnostic);
    }

    /// `Percent.from(x)`
    fn refined_from(&mut self, id: RefinedId, given: Given<'a>) -> Expr {
        let name = self.c.program.refined[id].name;
        let ty = self.c.ty(Ty::Refined(id));
        let ret = self.c.optional(ty);
        let Some(arg) = self.single(given, &format!("{name}.from")) else {
            return Expr::new(ExprKind::Error, ret, given.span);
        };
        let base = self.c.program.refined[id].base;
        let value = self.check(arg, base);
        Expr::new(ExprKind::CheckRefined(id, Box::new(value)), ret, given.span)
    }

    /// `Percent.clamp(x)`, for conditions that are a range.
    fn refined_clamp(&mut self, id: RefinedId, given: Given<'a>) -> Expr {
        let name = self.c.program.refined[id].name;
        let ty = self.c.ty(Ty::Refined(id));
        let base = self.c.program.refined[id].base;
        let Some(arg) = self.single(given, &format!("{name}.clamp")) else {
            return Expr::new(ExprKind::Error, ty, given.span);
        };
        let value = self.check(arg, base);
        self.clamp_into(id, value, given)
    }
}

/// How the unit of a dimension is written, with the number 1.
pub(super) fn unit_word(ty: TyId) -> &'static str {
    match ty {
        TypeTable::PX => "1px",
        TypeTable::FR => "1fr",
        TypeTable::DEG => "1deg",
        TypeTable::DURATION => "1ms",
        TypeTable::RATIO => "1x",
        _ => "1kb",
    }
}

/// The name in what is called: `b` in `a.b(…)`.
fn name_span(callee: &ast::Expr) -> Span {
    match &callee.kind {
        ast::ExprKind::Member { name, .. } => name.span,
        _ => callee.span,
    }
}

/// Runs statements before an expression.
pub(super) fn after(before: Vec<mosaic_ir::Stmt>, value: Expr) -> Expr {
    if before.is_empty() {
        return value;
    }
    debug_assert!(before.iter().all(|s| matches!(s.kind, StmtKind::Let(..))));
    let (ty, span) = (value.ty, value.span);
    let kind = if ty == TypeTable::VOID || ty == TypeTable::NEVER {
        let mut stmts = before;
        stmts.push(mosaic_ir::Stmt {
            kind: StmtKind::Expr(value),
            span,
        });
        ExprKind::Block(stmts, None)
    } else {
        ExprKind::Block(before, Some(Box::new(value)))
    };
    Expr::new(kind, ty, span)
}

/// The fix for a conversion that can fail: `new`, whose value can be `none`.
fn or_zero(diagnostic: Diagnostic, new: String, whole: Span, needs_value: bool) -> Diagnostic {
    if needs_value {
        let title = "use 0 where there is no such number";
        diagnostic.fix(FixStatus::Likely, title, whole, format!("{new} ?? 0"))
    } else {
        let title = "use `none` where there is no such number";
        diagnostic.fix(FixStatus::Likely, title, whole, new)
    }
}
