//! Calls of everything that can be called.

use std::sync::Arc;

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, Expr, ExprKind, FuncId, JsonOp, StmtKind, StructId, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::infer::{Called, Callee, Class, Defaults, Given};
use super::lend::This;
use super::members::{Object, Target};
use super::private::without;
use super::target::known_types;
use super::view::Holds;
use super::{Body, Direct, Ret, VarKind, Want, dropped};
use crate::assets::Wanted;
use crate::checker::Mention;
use crate::comps::{Sort, ViewSig};
use crate::decl::{Def, OtherId, ParamSig, Sig, Structural};
use crate::effects::EffectKind;
use crate::members::TypeOrName;
use crate::syms::sym;
use crate::text::{is_inside, list_of_names};

impl<'a> Body<'_, 'a> {
    /// `f(a, b: c)`
    pub(super) fn call(&mut self, e: &'a ast::Expr, call: &'a ast::Call, want: Want) -> Expr {
        let marks = self.c.diagnostics.len();
        let (target, given) = self.call_head(call, e.span, want);
        let value = self.call_target(target, given, want);
        if self.c.diagnostics.len() > marks {
            self.call_of_hidden(call, e.span, marks);
            if self.list_before_dot(call, marks) {
                return self.error(e.span);
            }
        }
        value
    }

    /// What a call calls, and with what.
    pub(super) fn call_head(
        &mut self,
        call: &'a ast::Call,
        span: Span,
        want: Want,
    ) -> (Target<'a>, Given<'a>) {
        let callee = &call.callee;
        let given = Given {
            type_args: &call.type_args,
            args: call.args.as_deref().unwrap_or(&[]),
            span,
            name: name_span(callee),
            children: call.children.as_ref(),
            parens: call.args_span,
        };
        let target = match &callee.kind {
            ast::ExprKind::Name(name) => {
                let name = ast::Ident {
                    name: *name,
                    span: callee.span,
                };
                self.open_service(name)
                    .unwrap_or_else(|| self.named_in_call(name))
            }
            ast::ExprKind::Member {
                object,
                name,
                optional,
            } if !optional || self.found_in_chain_is(callee) => {
                let first = match optional {
                    true => None,
                    false => self.before_concat(object, *name, want),
                };
                match first {
                    Some(first) => self.value_member(first, object, *name),
                    None => self.member(callee, object, *name),
                }
            }
            ast::ExprKind::Implied(name) => {
                let want = want.or(self.implied);
                self.implied(*name, want)
            }
            _ => {
                let value = self.object(callee);
                Target::Value(value)
            }
        };
        (target, given)
    }

    pub(super) fn call_target(&mut self, target: Target<'a>, given: Given<'a>, want: Want) -> Expr {
        match target {
            Target::Error => {
                let marks = self.c.diagnostics.len();
                let unfound = self.unfound.take();
                let types = self.quietly(given);
                if let (Some(unfound), [Some(ty)]) = (unfound, &types[..]) {
                    self.sign_in_place_of(unfound, given, *ty);
                }
                self.called_on_first(given);
                let goes_on = self.frames.last().and_then(|f| f.goes_on);
                if goes_on.is_some_and(|name| is_inside(name, given.span)) {
                    // Names of the line above aren't known in itself.
                    self.c.diagnostics.truncate(marks);
                }
                self.error(given.span)
            }
            Target::Value(value) => self.call_value(value, given, want),
            Target::Func { func, known, this } => self.call_func(func, known, this, given, want),
            Target::Several {
                funcs,
                this,
                object,
                mutating,
            } => {
                let Some((func, known)) = self.choose(&funcs, given) else {
                    self.quietly(given);
                    return self.error(given.span);
                };
                match (this, object) {
                    (Some(this), Some(object)) if mutating.contains(&func) => {
                        self.call_mutating(func, known, *this, object, given, want)
                    }
                    (this, _) => self.call_func(func, known, this, given, want),
                }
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
                if self.asks_for_permission(id, func, given) {
                    return self.error(given.span);
                }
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
                self.address_given(id, func, given);
                self.message_given(id, given);
                let expr = Expr::new(
                    ExprKind::CallService(id, method, called.values),
                    called.ret,
                    given.span,
                );
                let expr = after(called.before, expr);
                self.maybe_task(expr, is_async, given)
            }
            Target::Other(id) => self.call_other(id, given),
            Target::Reload(cell) => {
                self.no_arguments("reload", given);
                self.reload(cell, given.span)
            }
            Target::Over(kernel, value) => self.call_over(kernel, *value, given, want),
            Target::Relation(value, name) => self.call_relation(*value, name, given),
            Target::NotAValue(crate::decl::Def::Service(id))
                if self.c.services[id].made.is_some() =>
            {
                match self.c.services[id].made.clone() {
                    Some(sig) => self.service_alone(&sig, given),
                    None => self.error(given.span),
                }
            }
            Target::NotAValue(def) => {
                self.quietly(given);
                self.not_callable(def, given);
                self.error(given.span)
            }
        }
    }

    /// Checks what is given to something that is wrong itself, so that names in it count as used. Gives the types of those that
    /// are values.
    pub(super) fn quietly(&mut self, given: Given<'a>) -> Vec<Option<TyId>> {
        let types = self.quiet_arguments(given.args);
        if let Some(block) = given.children {
            let (marks, holds) = (self.c.diagnostics.len(), self.holds);
            self.view_value(block.span, holds, |b, out| b.views(block, out));
            self.keep_missing_imports(marks);
        }
        types
    }

    fn quiet_arguments(&mut self, args: &'a [ast::Arg]) -> Vec<Option<TyId>> {
        let mut types = Vec::with_capacity(args.len());
        for arg in args {
            types.push(match &arg.kind {
                ast::ArgKind::Value { value, .. } => Some(self.quietly_expr(value).ty),
                ast::ArgKind::When(value, _) => {
                    self.quietly_expr(value);
                    None
                }
                ast::ArgKind::On(handler) => {
                    self.quietly_handler(handler);
                    None
                }
                ast::ArgKind::Use(used) => {
                    if self.c.is_strict() {
                        if let Some(first) = used.name.parts.first() {
                            self.c.lookup(self.env.module, first.name);
                        }
                        self.quiet_arguments(used.args.as_deref().unwrap_or_default());
                    }
                    None
                }
            });
        }
        types
    }

    /// Takes back what was said since `marks`, except which imports are missing: whoever writes one of them wants to write all.
    fn keep_missing_imports(&mut self, marks: usize) {
        let new = self.c.diagnostics.split_off(marks);
        if !self.c.is_strict() {
            return;
        }
        let is_missing = |d: &Diagnostic| {
            d.code == "name.unknown" && d.fixes.iter().any(|fix| fix.title.starts_with("import "))
        };
        self.c
            .diagnostics
            .extend(new.into_iter().filter(is_missing));
    }

    /// Checks a handler of an event that nothing has, so that the names in it are known. What it gets can be anything.
    pub(super) fn quietly_handler(&mut self, handler: &'a ast::Handler) {
        self.quietly_code(|b| {
            for param in &handler.params {
                let name = param.name;
                if name.name != sym().underscore {
                    let (var, _) = b.declare(name, TypeTable::ERROR, VarKind::LambdaParam);
                    b.vars[var].used = true;
                }
            }
            b.steps(&handler.body);
        });
    }

    /// Checks code in a wrong place as if it could stand there. What else is wrong in it is said when that is right.
    pub(super) fn quietly_code(&mut self, check: impl FnOnce(&mut Self)) {
        let marks = self.c.diagnostics.len();
        let facts = self.flow.fork();
        let proved = self.flow.proved.len();
        self.enter(Ret::Nothing, true);
        self.apart(|b| b.scoped(check));
        self.leave();
        self.flow.back(facts);
        self.flow.proved.truncate(proved);
        self.keep_missing_imports(marks);
    }

    /// Checks a value that stands in a wrong place, so that names in it count as used.
    pub(super) fn quietly_expr(&mut self, value: &'a ast::Expr) -> Expr {
        let marks = self.c.diagnostics.len();
        let proved = self.flow.proved.len();
        let checked = self.expr(value, Some(TypeTable::ERROR));
        self.flow.proved.truncate(proved);
        // What only follows from the missing function isn't worth a word, but unknown names are.
        let new = self.c.diagnostics.split_off(marks);
        let kept = new.into_iter().filter(|d| {
            matches!(
                d.code,
                "name.unknown" | "context.not_consumed" | "name.self" | "component.self"
            ) || !is_inside(d.span, value.span)
        });
        self.c.diagnostics.extend(kept);
        checked
    }

    fn call_other(&mut self, id: OtherId, given: Given<'a>) -> Expr {
        if self.c.others[id].is_view() {
            let marks = self.c.diagnostics.len();
            let kind = self.c.view_sig(id).map(|sig| sig.shows());
            let holds = Holds::of(kind.unwrap_or_default());
            let value =
                self.view_value(given.span, holds, |b, out| b.use_component(id, given, out));
            if self.is_for_package(id, given, marks) {
                return self.error(given.span);
            }
            return value;
        }
        if let ast::ItemKind::Service(_) = self.c.others[id].item.kind {
            return match self.c.view_sig(id) {
                Some(sig) => self.service_alone(&sig, given),
                None => {
                    self.quietly(given);
                    self.error(given.span)
                }
            };
        }
        self.quietly(given);
        self.not_a_value(Def::Other(id), given.name);
        self.error(given.span)
    }

    /// `let clock = TestClock()`: a service that belongs to no place of the program. Nothing runs its `mount` and nobody hears
    /// what it changes, so only tests and what they call can make one.
    fn service_alone(&mut self, sig: &Arc<ViewSig>, given: Given<'a>) -> Expr {
        if !self.is_of_program() {
            return self.make_service(sig, given);
        }
        self.quietly(given);
        let name = self.c.text(given.name);
        let mut diagnostic = Diagnostic::error(
            "name.not_a_value",
            given.name,
            format!("`{name}` can only make a service for a place of the program, or in a test"),
        );
        if let Some(note) = self.how_to_provide(sig, name) {
            diagnostic = diagnostic.note(note);
        }
        self.report(diagnostic);
        self.error(given.span)
    }

    /// Whether the code belongs to an instance of the program or is evaluated before it starts, and isn't a function that a
    /// test could call.
    pub(super) fn is_of_program(&self) -> bool {
        let sort = self.inside.map(|(comp, _)| self.c.comps[comp].sort);
        self.is_constant || matches!(sort, Some(Sort::Component | Sort::Service(_)))
    }

    /// How an implementation of a service gets its place, for messages.
    pub(super) fn how_to_provide(&self, sig: &ViewSig, name: &str) -> Option<String> {
        let implements = self.c.program.comps[sig.comp()?].implements.as_ref()?;
        let service = self.c.program.services[implements.service].name;
        Some(format!(
            "`provide {service} = {name}(…) {{ … }}` makes one for the views inside, and `app` one for the whole program"
        ))
    }

    /// Checks the arguments of something that takes none.
    fn no_arguments(&mut self, name: &str, given: Given<'a>) {
        let sig = Sig {
            name: Symbol::new(name),
            generics: Vec::new(),
            params: Vec::new(),
            this: None,
            ret: TypeTable::VOID,
            is_async: false,
        };
        let callee = Callee {
            sig: Arc::new(sig),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        self.call_with(&callee, given, None);
    }

    /// Notes that a function is called.
    pub(super) fn called(&mut self, func: FuncId, given: Given<'a>) {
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

    pub(super) fn call_func(
        &mut self,
        func: FuncId,
        known: Vec<Option<TyId>>,
        this: Option<Box<Expr>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        if self.has_no_answer(func, given, want) {
            return self.show_alone(given, want);
        }
        let sig = self.c.sig(func);
        if matches!(self.c.funcs[func].source, crate::decl::Source::Value(_)) && this.is_none() {
            // `List.empty()` for a constant: the parentheses are too much, or call what it is.
            let value = self.use_target(Target::Func { func, known, this }, want, given.name);
            return self.call_value(value, given, want);
        }
        if self.is_out_of_place(func, given.name) {
            return Expr::new(ExprKind::Error, sig.ret, given.span);
        }
        if self.c.lang.in_background == Some(func) {
            return self.in_background(func, sig, known, given, want);
        }
        if let Some(value) = &this
            && given.args.is_empty()
            && given.children.is_none()
            && let Some(needed) = sig.params.iter().find(|p| !p.has_default)
        {
            let name = ast::Ident {
                name: sig.name,
                span: given.name,
            };
            if let Some(lacks) = self.c.lacks_without_arguments(value.ty, name, &self.env) {
                let needed = format!("`{}({}: …)` works without it", sig.name, needed.name);
                self.report(lacks.note(needed));
                return self.error(given.span);
            }
        }
        let has_self = sig.this.is_some();
        let callee = Callee {
            defaults: Defaults::Func(func, u32::from(has_self)),
            sig,
            known,
            this: None,
            direct: Direct::To(func),
        };
        let is_map = self.is_optional_map(func);
        let want = match want {
            Some(want) if is_map => self.want_of_map(want, given),
            _ => want,
        };
        let called = self.call_with(&callee, given, want);
        if !self.gets_components(func, u32::from(has_self), &called.values) {
            return Expr::new(ExprKind::Error, called.ret, given.span);
        }
        self.called(func, given);
        if self.c.asks_foreign(func) {
            let mut given = called.values.iter();
            // It calls the functions that it gets.
            if self.c.may_call_back(func, &called.values)
                || given.any(|value| self.changes_of(value).states)
            {
                self.states_changed();
            }
        }
        if callee.sig.name == "types" {
            self.shortcut_given(called.ret, given);
        }
        if called.ret == TypeTable::VIEW {
            self.c.gives_types(&called.type_args);
        }
        let value = self.finish_call(func, this, called, &callee.sig, given);
        if is_map {
            self.joined_optional(value)
        } else {
            value
        }
    }

    /// `map` of an optional, which never gives an optional of an optional.
    fn is_optional_map(&self, func: FuncId) -> bool {
        self.c.program.funcs[func].name == sym().optional_map
            && self.c.modules[self.c.funcs[func].module].is_std
    }

    /// What is expected of `map` of an optional, before its two optionals become one. A lambda follows it. Any other function has a type of
    /// its own, with or without a `?` in its result.
    fn want_of_map(&mut self, want: TyId, given: Given<'a>) -> Want {
        let is_lambda = given.args.iter().any(|arg| match &arg.kind {
            ast::ArgKind::Value { value, .. } => self.class_of(value) == Class::Lambda,
            _ => false,
        });
        let is_optional = matches!(self.c.kind(want), Ty::Optional(_));
        (is_lambda && is_optional).then(|| self.c.optional(want))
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
        match self.takes_asset(func) {
            Some(Wanted::Texts) => return self.text_files(func, called, given),
            Some(wanted) => return self.asset(func, wanted, called, given),
            None => {}
        }
        if self.c.lang.print == Some(func) {
            self.frame().effects.push(crate::effects::Effect {
                kind: EffectKind::Print,
                span: given.name,
            });
        }
        if self.c.lang.claim == Some(func) && !self.claims(func, given.name) {
            return self.error(span);
        }
        let lang = &self.c.lang;
        let json = match () {
            // With more than the value, it is a call like others.
            () if called.given.iter().skip(1).any(|is_given| *is_given) => None,
            () if lang.encode == Some(func) => Some(JsonOp::Encode),
            () if lang.decode == Some(func) => Some(JsonOp::Decode),
            () => None,
        };
        if lang.encode == Some(func) || lang.decode == Some(func) {
            self.must_be_codable(called.type_args[0], given);
            // The last parameter of both.
            let names = called
                .values
                .last()
                .filter(|_| called.given.last() == Some(&true));
            let names = names.filter(|_| json.is_none());
            self.must_have_different_names(called.type_args[0], names);
        }
        if self.c.lang.cli_parse == Some(func) {
            self.must_be_options(called.type_args[0], given.name);
        }
        if self.c.lang.facts_is_open == Some(func)
            && let Some(zone) = called.values.get(1)
        {
            self.must_be_zone(zone);
        }
        if let Some(op) = json {
            let value = called.values.into_iter().next();
            let value = value.unwrap_or_else(|| self.error(span));
            let expr = Expr::new(ExprKind::Json(op, Box::new(value)), called.ret, span);
            return after(called.before, expr);
        }
        if self.c.is_by(func)
            && let Some(wrong) = self
                .c
                .wrong_by(this.as_deref(), called.type_args[0], given.name)
        {
            self.report(wrong);
        }
        if self.c.is_lending(func) {
            let this = this.map_or(This::None, |value| This::Value(*value));
            return self.call_lending(func, this, called, Vec::new(), span);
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
        let part = self.c.culprit(ty, Structural::Codable, &self.env);
        self.not_codable(ty, part, given.name, "turned into JSON");
    }

    /// Reports that a value of a type can't become something, because the type or a part of it isn't `Codable`.
    pub(super) fn not_codable(&mut self, ty: TyId, part: Option<TyId>, span: Span, what: &str) {
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "generic.bound",
            span,
            format!("a `{shown}` can't be {what}, because it isn't `Codable`"),
        );
        if let Some(part) = part {
            diagnostic = diagnostic.note(format!("it holds a `{}`", self.show(part)));
        }
        let part = part.unwrap_or(ty);
        diagnostic = match self.c.with_codable(diagnostic.clone(), part) {
            Some(diagnostic) => diagnostic,
            None => self.c.with_bound(diagnostic, part, "Codable", span),
        };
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
            this: Some(this.ty),
            defaults: Defaults::Func(func, 1),
            direct: Direct::To(func),
        };
        let this_ty = this.ty;
        let how = super::place::Use::Mutate {
            name,
            // A program can have a `swap` of its own.
            keeps_count: name == "swap" && self.c.is_std_func(func),
        };
        let whole = match object {
            Object::Written(e) => e.span,
            Object::SelfValue => this.span,
        };
        if self.c.is_lending(func) && self.is_behind(&this) {
            let read = this.clone();
            let place = self.place(this, object, how);
            let place = place.and_then(|p| Some((self.behind(&p, whole, how)??, p)));
            let called = self.call_with(&callee, given, want);
            self.called(func, given);
            let Some((behind, place)) = place else {
                return Expr::new(ExprKind::Error, called.ret, given.span);
            };
            return self.lend_behind(place, read, &behind, func, called, given.span);
        }
        if self.c.is_lending(func) {
            let mut before = Vec::new();
            let lent = self.lend(this, whole, name, &mut before);
            let called = self.call_with(&callee, given, want);
            self.called(func, given);
            let Some(lent) = lent else {
                return Expr::new(ExprKind::Error, called.ret, given.span);
            };
            return self.call_lending(func, This::Place(lent), called, before, given.span);
        }
        // Behind a `?.` it can be read once more.
        let read = (!self.chain.is_empty()).then(|| this.clone());
        if self.is_in_part(&this) {
            let (mut this, mut before) = (this, Vec::new());
            let parts = self.copies_of_parts(&mut this, whole, how, &mut before);
            let place = parts.and_then(|p| Some((self.place(this, object, how)?, p)));
            let called = self.call_with(&callee, given, want);
            self.called(func, given);
            let Some((place, parts)) = place else {
                return Expr::new(ExprKind::Error, called.ret, given.span);
            };
            return self.call_in_parts(func, place, parts, called, before, given.span);
        }
        let place = self.place(this, object, how);
        let place = place.and_then(|p| Some((self.behind(&p, whole, how)?, p)));
        let called = self.call_with(&callee, given, want);
        self.called(func, given);
        let Some((behind, place)) = place else {
            return Expr::new(ExprKind::Error, called.ret, given.span);
        };
        debug_assert_eq!(place.ty, this_ty);
        if let (Some(behind), Some(read)) = (behind, read) {
            return self.call_behind(place, read, &behind, func, called, given.span);
        }
        self.wrote(&place, given.name);
        self.mutated(&place, func, &called.values);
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
                .note(format!(
                    "`if let f = {text} {{ f(…) }}` calls it if it is there"
                ))
            } else {
                let diagnostic = Diagnostic::error(
                    "call.not_callable",
                    given.name,
                    format!("`{text}` is a `{shown}`, not a function"),
                );
                let copy = self.copy_with(&value, given, want);
                match given.parens {
                    _ if let Some(edits) = copy => diagnostic.fix_edits(
                        FixStatus::Likely,
                        "use `with`, which gives a changed copy",
                        edits,
                    ),
                    Some(parens) if given.args.is_empty() && given.children.is_none() => {
                        // Where something else is needed, that would only lead to the next mistake.
                        match self.stands_as(value.ty, given, want) {
                            true => {
                                let title = "remove the parentheses";
                                diagnostic.fix(FixStatus::Certain, title, parens, "")
                            }
                            false => diagnostic.note(format!(
                                "`{text}` without the parentheses gives the `{shown}`"
                            )),
                        }
                    }
                    _ if Some(value.ty) == self.c.theme_ty() => diagnostic.note(format!(
                        "a view takes its theme as an argument, and gives it to everything inside: `Column(theme: {text}) {{ … }}`"
                    )),
                    _ => diagnostic,
                }
            };
            self.report(diagnostic);
            return self.error(given.span);
        };
        let is_action = self.c.is_action(value.ty);
        let name = Symbol::new(&self.shorten(given.name));
        let sig = Sig {
            name,
            generics: Vec::new(),
            params: params
                .iter()
                .map(|ty| ParamSig {
                    name: Symbol::EMPTY,
                    ty: *ty,
                    is_mutating: false,
                    has_default: false,
                    span: given.name,
                })
                .collect(),
            this: None,
            ret,
            is_async,
        };
        let callee = Callee {
            sig: Arc::new(sig),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: if is_action { Direct::No } else { Direct::Pure },
        };
        let called = self.call_with(&callee, given, want);
        if is_action {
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

    /// The name of the member that is read of a call: `size` in `style.bold().size`.
    fn member_after(&self, given: Given<'a>) -> Option<Symbol> {
        let text = &self.c.project.sources.file(given.span.file).text;
        let after = text[given.span.end as usize..].trim_start();
        let after = after
            .strip_prefix("?.")
            .or_else(|| after.strip_prefix('.'))?;
        let end = after.find(|c: char| !c.is_alphanumeric() && c != '_');
        Some(Symbol::new(&after[..end.unwrap_or(after.len())]))
    }

    /// Whether a type is right where a call is written, as far as what is around it says.
    fn stands_as(&mut self, ty: TyId, given: Given<'a>, want: Want) -> bool {
        match self.member_after(given) {
            Some(name) => !self.c.value_members(ty, name, &self.env).is_empty(),
            None => want.is_none_or(|want| self.fits(ty, want)),
        }
    }

    /// `.fade.with(with_parent: true)` for `.fade.with_parent()`, and `style.with(size: 4)` for `style.size(4)`: a field of a
    /// struct is called as if it gave a changed one.
    fn copy_with(&mut self, value: &Expr, given: Given<'a>, want: Want) -> Option<Vec<Edit>> {
        let ExprKind::Field(object, at) = &value.kind else {
            return None;
        };
        let parens = given.parens?;
        let Ty::Struct(id, _) = *self.c.kind(object.ty) else {
            return None;
        };
        let field = self.c.program.structs[id].fields[*at as usize].name;
        // Not for `(style.size)(4)`.
        if self.c.text(given.name) != field.as_str() {
            return None;
        }
        let edit = |span: Span, text: String| Edit { span, text };
        let head = edit(given.name, "with".into());
        match given.args {
            _ if given.children.is_some() => None,
            [] if value.ty == TypeTable::BOOL
                && !self.stands_as(value.ty, given, want)
                && self.stands_as(object.ty, given, want) =>
            {
                Some(vec![head, edit(parens, format!("({field}: true)"))])
            }
            [only] if matches!(only.kind, ast::ArgKind::Value { name: None, .. }) => {
                let label = edit(only.span.at_start(), format!("{field}: "));
                Some(vec![head, label])
            }
            _ => None,
        }
    }

    /// Of functions with the same name, the one that the arguments are for. If only a label could say which one that is, and
    /// there is none, this is reported.
    fn choose(
        &mut self,
        funcs: &[(FuncId, Vec<Option<TyId>>)],
        given: Given<'a>,
    ) -> Option<(FuncId, Vec<Option<TyId>>)> {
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
        let sigs: Vec<Arc<Sig>> = funcs.iter().map(|(f, _)| self.c.sig(*f)).collect();
        let found = sigs.iter().position(|sig| fits(sig));
        if let Some(found) = found.filter(|_| sigs.len() > 1) {
            let labels = given.args.iter().filter_map(|arg| match &arg.kind {
                ast::ArgKind::Value { name, .. } => name.map(|name| name.name),
                _ => None,
            });
            let labels: Vec<Symbol> = labels.collect();
            let sig = &sigs[found];
            // Also if this one doesn't fit: a function that is added elsewhere must not change what a call means.
            let could_be = |other: &Arc<Sig>| {
                sig.takes_as_many(other)
                    && (sig.has_own_label(other) || other.has_own_label(sig) && fits(other))
                    && labels.iter().all(|label| other.has_label(*label))
            };
            if sigs.iter().any(could_be) {
                let meant = |s: &&Arc<Sig>| Arc::ptr_eq(*s, sig) || could_be(s);
                let meant: Vec<&Sig> = sigs.iter().filter(meant).map(|s| &**s).collect();
                let fitting = meant.iter().copied().filter(|sig| fits(sig)).collect();
                self.lacks_label(&meant, fitting, given);
                return None;
            }
        }
        // With wrong arguments, one with a similar number of them is most likely meant.
        let near = |sig: &Arc<Sig>| sig.params.len().abs_diff(given.args.len());
        let nearest = || (0..sigs.len()).min_by_key(|i| near(&sigs[*i]));
        let found = funcs[found.or_else(nearest).unwrap_or(0)].clone();
        if let Some(def) = self.c.funcs[found.0].def {
            self.c.index.refer(given.name, def);
        }
        Some(found)
    }

    /// Reports a call that could be meant for each of these functions, of which some fit.
    fn lacks_label(&mut self, meant: &[&Sig], fitting: Vec<&Sig>, given: Given<'a>) {
        let heads = meant.iter().map(|sig| self.c.show_head(sig));
        let mut diagnostic = Diagnostic::error(
            "call.arguments",
            given.name,
            format!(
                "there are {}, so this needs a label that says which one is meant",
                list_of_names(heads)
            ),
        );
        let status = match fitting.len() {
            1 => FixStatus::Certain,
            _ => FixStatus::Likely,
        };
        let is_unnamed =
            |arg: &&ast::Arg| matches!(&arg.kind, ast::ArgKind::Value { name: None, .. });
        for sig in fitting {
            let unnamed = given.args.iter().filter(is_unnamed);
            let edits = unnamed.zip(&sig.params).map(|(arg, param)| Edit {
                span: arg.span.at_start(),
                text: format!("{}: ", param.name),
            });
            let title = format!("call `{}`", self.c.show_head(sig));
            diagnostic = diagnostic.fix_edits(status, title, edits.collect());
        }
        self.report(diagnostic);
    }

    // Making values

    /// Makes a struct with its own signature, or with that of an alias.
    pub(super) fn make_struct(
        &mut self,
        id: StructId,
        sig: Arc<Sig>,
        known: Vec<Option<TyId>>,
        given: Given<'a>,
        want: Want,
    ) -> Expr {
        if self.c.hidden_fields(id, self.env.module).next().is_some() {
            return self.make_elsewhere(id, &sig, known, given, want);
        }
        let callee = Callee {
            sig,
            known,
            this: None,
            defaults: Defaults::Struct(id),
            direct: Direct::Pure,
        };
        let called = self.call_with(&callee, given, want);
        self.shortcut_given(called.ret, given);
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
        if given.args.len() == 2 && self.is_dropped_file(id, case) {
            self.quietly(given);
            self.report(
                Diagnostic::error("call.arguments", given.span, dropped::ONE_PART)
                    .note(dropped::MAKES),
            );
            return self.error(given.span);
        }
        let mut sig = self.c.case_sig(id, case);
        let mut known = known;
        known.resize(sig.generics.len(), None);
        let mut void = 0;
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
                    let bits = types.iter().take(64).enumerate();
                    void = bits.fold(0, |all, (i, ty)| {
                        all | u64::from(*ty == TypeTable::VOID) << i
                    });
                    let params = sig.params.iter().zip(&types);
                    let params = params.filter(|(_, ty)| **ty != TypeTable::VOID);
                    sig = Arc::new(Sig {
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
            defaults: Defaults::Case(id, case, void),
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
        if self.names_private_field(id, given) {
            return Expr::new(ExprKind::Error, ty, given.span);
        }
        let hidden = self.c.hidden_fields(id, self.env.module);
        let hidden: Vec<usize> = hidden.map(|(i, _)| i).collect();
        let declared = without(&declared, &hidden);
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
                is_mutating: false,
                has_default: true,
                span: p.span,
            })
            .collect();
        let callee = Callee {
            sig: Arc::new(Sig {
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
        let mut fields = Vec::with_capacity(called.values.len() + hidden.len());
        let mut called = called.values.into_iter().zip(called.given);
        for i in 0..self.c.program.structs[id].fields.len() {
            let new = match hidden.contains(&i) {
                true => None,
                false => called.next().and_then(|(new, given)| given.then_some(new)),
            };
            fields.push(new.unwrap_or_else(|| {
                let field = self.c.program.structs[id].fields[i].ty;
                let field = self.c.subst(field, &args, None);
                let value = Box::new(value.clone());
                Expr::new(ExprKind::Field(value, i as u32), field, given.name)
            }));
        }
        let expr = Expr::new(ExprKind::Struct(fields), ty, given.span);
        after(before, expr)
    }
}

/// How the unit of a dimension is written, with the number 1.
pub(crate) fn unit_word(ty: TyId) -> &'static str {
    match ty {
        TypeTable::PX => "1px",
        TypeTable::FR => "1fr",
        TypeTable::DEG => "1deg",
        TypeTable::DURATION => "1ms",
        TypeTable::RATIO => "1x",
        _ => "1b",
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
