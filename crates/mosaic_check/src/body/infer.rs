//! Matching arguments to parameters, and finding type arguments.
//!
//! Type arguments are found from the call alone. The parameters of the function that is called become unknowns
//! ([`Ty::Infer`]) while that goes on, so that they can't be mixed up with those of the code around the call.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{EnumId, Expr, ExprKind, FuncId, Stmt, StmtKind, StructId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident};

use super::flexible::{is_flexible, is_float_literal};
use super::order::Parts;
use super::raw::RAW_ELSEWHERE;
use super::unnamed::Matched;
use super::{Body, Direct, Part, Passing, Want};
use crate::checker::Checker;
use crate::decl::{DefaultOf, Sig};
use crate::effects::{EffectKind, Passed};

/// Something that takes arguments.
#[derive(Clone)]
pub(super) struct Callee {
    pub sig: Arc<Sig>,
    /// Type arguments that are known from what the function is a member of.
    pub known: Vec<Option<TyId>>,
    /// What `Self` is, for functions of traits.
    pub this: Option<TyId>,
    pub defaults: Defaults,
    pub direct: Direct,
}

/// Where the defaults of parameters are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Defaults {
    None,
    /// The number is that of the first parameter after `self`.
    Func(FuncId, u32),
    Struct(StructId),
    /// The number counts only the fields that others than its module know.
    Known(StructId),
    /// The number of a case, and a bit for each part that has the type `void` and so isn't a parameter.
    Case(EnumId, u32, u64),
}

/// The arguments of a call.
#[derive(Clone, Copy)]
pub(super) struct Given<'a> {
    pub type_args: &'a [ast::Type],
    pub args: &'a [ast::Arg],
    /// The whole call.
    pub span: Span,
    /// The name of what is called.
    pub name: Span,
    pub children: Option<&'a ast::Block>,
    /// The parentheses.
    pub parens: Option<Span>,
}

impl Given<'_> {
    /// The call without the block after it.
    pub(super) fn head(&self) -> Span {
        match self.parens {
            Some(parens) => self.name.to(parens),
            None if self.children.is_some() => self.name,
            None => self.span,
        }
    }
}

/// A call with everything found.
pub(super) struct Called {
    /// A value for each parameter.
    pub values: Vec<Expr>,
    /// Those of what is declared, also if an alias of it has others.
    pub type_args: Vec<TyId>,
    pub ret: TyId,
    /// Which parameters have an argument.
    pub given: Vec<bool>,
    /// The places for `mutating` parameters. `None` for one that was reported.
    pub lent: Vec<(usize, Option<super::lend::Lent>)>,
    /// What must run first, when the arguments aren't written in the order of the parameters.
    pub before: Vec<Stmt>,
}

/// What is known of an argument without its parameter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    Plain,
    Flexible,
    /// Flexible, for a parameter whose type belongs to another type argument: `List<T.Item>`.
    Behind,
    Lambda,
}

/// The arguments of a call, matched and converted, with the type arguments that they lead to.
pub(super) struct Inferred {
    /// The values that are written, for each parameter.
    pub values: Vec<Option<Expr>>,
    /// The parameters in the order of the arguments.
    pub order: Vec<usize>,
    pub type_args: Vec<TyId>,
    /// The types of the parameters, with the type arguments in them.
    pub types: Vec<TyId>,
    pub ret: TyId,
    /// Lambdas for parameters that take only functions without effects.
    pub lambdas: Vec<(usize, Span)>,
    pub failed: bool,
}

/// One written argument.
pub(super) struct Arg<'a> {
    pub name: Option<Ident>,
    pub value: &'a ast::Expr,
    pub span: Span,
    /// The parameter that it is for.
    pub param: Option<usize>,
    pub(super) class: Class,
    found: Option<Expr>,
    /// Its type fits the parameter already.
    done: bool,
    /// The `&` in front of it.
    pub lent: Option<Span>,
    /// It stands after `bind`, and whether the rest of that is right.
    bound: Option<bool>,
}

impl Arg<'_> {
    /// For `bind`: the value, which must have exactly the type of the parameter. `is_right` says whether nothing else about
    /// it was reported.
    pub fn bound(self, value: Expr, is_right: bool) -> Self {
        Self {
            class: Class::Plain,
            found: Some(value),
            bound: Some(is_right),
            ..self
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// Checks arguments against a signature.
    pub(super) fn call_with(&mut self, callee: &Callee, given: Given<'a>, want: Want) -> Called {
        let sig = callee.sig.clone();
        let declared = match callee.defaults {
            Defaults::None | Defaults::Case(..) => None,
            Defaults::Func(func, _) => Some(self.c.program.funcs[func].span),
            Defaults::Struct(id) | Defaults::Known(id) => {
                Some(self.c.index.definitions[self.c.structs[id].def].span)
            }
        };
        if let Some(declared) = declared {
            self.c.broken.used(declared, given.head());
        }
        let marks = self.c.diagnostics.len();
        let mut failed = false;
        let mut args = self.arguments(given, &mut failed);
        let filled = self.match_arguments(&sig, &mut args, given, &mut failed);
        self.signs(&sig, &mut args, &mut failed);
        let in_row = self.in_row;
        self.in_row |= self.is_row(callee.defaults, given.span);
        let mut found = self.infer(callee, args, given, want, failed);
        self.in_row = in_row;
        self.missed_names(
            Matched {
                sig: &sig,
                types: &found.types,
                defaults: callee.defaults,
                given,
                order: &found.order,
            },
            marks,
        );
        let type_args = match (callee.defaults, self.c.kind(found.ret)) {
            (Defaults::Struct(_) | Defaults::Known(_), Ty::Struct(_, args)) => args.clone(),
            _ => std::mem::take(&mut found.type_args),
        };
        // Beside a place that is lent, a lambda can go into a variable of its own.
        let lambdas = std::mem::take(&mut found.lambdas).into_iter();
        let lambdas = lambdas.filter_map(|(param, span)| {
            let func = closure_in(found.values[param].as_ref()?)?;
            Some((func, span))
        });
        let lambdas: Vec<(FuncId, Span)> = lambdas.collect();
        let mut before = Vec::new();
        let mut lent = Vec::new();
        if sig.params.iter().any(|param| param.is_mutating) {
            for param in std::mem::take(&mut found.order) {
                let Some(value) = found.values[param].take() else {
                    continue;
                };
                let of = &sig.params[param];
                if of.is_mutating {
                    let at = value.span;
                    lent.push((param, self.lend(value, at, of.name, &mut before)));
                } else {
                    found.values[param] = Some(self.name_value(value, &mut before));
                }
            }
        }
        self.keep_order(&mut found.values, &found.order, &mut before);
        let values = std::mem::take(&mut found.values).into_iter().enumerate();
        let values = values.map(|(i, value)| {
            value.unwrap_or_else(|| {
                let ty = found.types[i];
                if !filled[i] && sig.params[i].has_default {
                    self.default_for(callee.defaults, i as u32, &type_args, ty, given.span)
                } else {
                    Expr::new(ExprKind::Error, ty, given.span)
                }
            })
        });
        let values: Vec<Expr> = values.collect();
        // After a mistake in the arguments, what they say about the result may be wrong too.
        let known = callee.known.iter().flatten().count();
        let is_inferred = known < sig.generics.len() && self.c.has_params(sig.ret);
        // The effects of lambdas belong to the call, which comes after all arguments.
        if !lambdas.is_empty() {
            let left = self.left_after(callee, &type_args, &found.types, found.ret);
            for (func, span) in lambdas {
                self.lambda_runs(func, callee.direct, &left, span, given.name);
            }
        }
        Called {
            values,
            type_args,
            ret: if found.failed && (is_inferred || self.c.has_error(found.ret)) {
                TypeTable::ERROR
            } else {
                found.ret
            },
            given: filled,
            lent,
            before,
        }
    }

    /// Finds the type arguments of a call from its arguments, each of which knows its parameter, and converts them.
    pub(super) fn infer(
        &mut self,
        callee: &Callee,
        mut args: Vec<Arg<'a>>,
        given: Given<'a>,
        want: Want,
        mut failed: bool,
    ) -> Inferred {
        let sig = callee.sig.clone();
        let count = sig.generics.len();
        let mut known = callee.known.clone();
        known.resize(count, None);
        for slot in &mut known {
            // `.of(3)` where an `Opt<A>` is expected knows no more than that. The `A` is an unknown of the call around.
            *slot = slot.filter(|ty| !self.c.is_open(*ty));
        }
        self.written_type_args(&sig, &mut known, given, &mut failed);
        let fixed: Vec<bool> = known.iter().map(Option::is_some).collect();

        // The signature with unknowns.
        let unknowns: Vec<TyId> = (0..count).map(|i| self.c.ty(Ty::Infer(i as u32))).collect();
        let types: Vec<TyId> = sig
            .params
            .iter()
            .map(|p| self.c.subst(p.ty, &unknowns, callee.this))
            .collect();
        let ret = self.c.subst(sig.ret, &unknowns, callee.this);

        let marks = self.c.diagnostics.len();
        let from_want = self.use_expected(ret, want, &mut known);
        // A written `T` says what `T.Item` is.
        self.follow_in(&sig, &mut args, &types, &unknowns, &mut known, &fixed);
        let mut parts = self.parts_begin();
        self.plain_arguments(&sig, &mut args, &types, &mut known, &mut failed, &mut parts);
        self.follow_in(&sig, &mut args, &types, &unknowns, &mut known, &fixed);
        let mut without_none = None;
        if let (Ty::Infer(i), Some(below)) = (self.c.kind(ret), from_want) {
            let slot = &mut known[*i as usize];
            if slot.is_none() {
                *slot = Some(below);
                without_none = want.filter(|want| *want != below);
            }
        }
        let behind = self.behind_others(&sig, &mut args, &types, &known);
        self.flexible_arguments(&sig, &mut args, &types, &mut known, &mut failed, &mut parts);
        self.follow_in(&sig, &mut args, &types, &unknowns, &mut known, &fixed);
        if !behind.is_empty() {
            for i in behind {
                args[i].class = Class::Flexible;
            }
            self.flexible_arguments(&sig, &mut args, &types, &mut known, &mut failed, &mut parts);
            self.follow_in(&sig, &mut args, &types, &unknowns, &mut known, &fixed);
        }
        if self.quiet_implied
            || want.is_some_and(|ty| self.c.has_error(ty))
            || self.has_wrong_head(&sig)
        {
            // What doesn't exist there could have said what is unknown.
            for slot in &mut known {
                slot.get_or_insert(TypeTable::ERROR);
            }
        }
        self.below_bounds(&sig, &mut args, &types, &mut known, &fixed);
        let marks_of_lambdas = self.c.diagnostics.len();
        self.lambda_arguments(&sig, &mut args, &types, &mut known, &mut failed, &mut parts);
        self.follow_in(&sig, &mut args, &types, &unknowns, &mut known, &fixed);
        self.below_bounds(&sig, &mut args, &types, &mut known, &fixed);
        if let [Some(ty)] = known[..]
            && !fixed.contains(&true)
        {
            self.type_arg_with_none(ty, given, marks);
        }
        if let Some(want) = without_none {
            self.result_without_none(&sig, want, given, marks_of_lambdas);
        }

        for arg in &args {
            let bad = arg.found.as_ref().is_some_and(|e| self.c.has_error(e.ty));
            failed |= bad;
        }
        if let Some(missing) = known.iter().position(Option::is_none) {
            if !failed && !self.does_not_follow(&sig, missing, &known, given) {
                self.unknown_type_arg(&sig, missing, callee.direct, given);
            }
            failed = true;
        }
        let type_args: Vec<TyId> = known
            .iter()
            .map(|k| k.unwrap_or(TypeTable::ERROR))
            .collect();
        let found: Vec<Option<TyId>> = type_args.iter().map(|t| Some(*t)).collect();
        if !failed {
            self.check_bounds(&sig, &type_args, given);
            self.c.no_painter_from_action(given.name, ret, &type_args);
        }

        if self.c.diagnostics.len() >= marks + 2 {
            let types: Vec<TyId> = types.iter().map(|t| self.c.fill(*t, &found)).collect();
            self.other_order(&sig, &args, &types, marks);
            self.nothing_fits(&sig, &args, given.name, marks);
        }

        // Everything has its final type now.
        let mut values: Vec<Option<Expr>> = vec![None; sig.params.len()];
        let mut order: Vec<usize> = Vec::with_capacity(args.len());
        let mut lambdas = Vec::new();
        for arg in args {
            let (Some(param), Some(value)) = (arg.param, arg.found) else {
                continue;
            };
            let ty = self.c.fill(types[param], &found);
            if arg.class == Class::Lambda && must_be_pure(self.c, &sig, param) {
                lambdas.push((param, self.head_of_argument(arg.value)));
            }
            let value = if arg.done || value.ty == ty {
                value
            } else if arg.lent.is_some() {
                // What comes back has the type of the parameter, so nothing is converted.
                if !failed {
                    self.wrong_argument(&sig, param, types[param], &found, &value, arg.value);
                }
                Expr::new(ExprKind::Error, TypeTable::ERROR, arg.value.span)
            } else if let Some(is_right) = arg.bound {
                self.value_of_bind(value, sig.params[param].name, ty, is_right)
            } else {
                let at = arg.value.span;
                self.part_again(&mut parts, at, |b| b.convert(value, ty, at))
            };
            failed |= matches!(value.kind, ExprKind::Error);
            values[param] = Some(value);
            order.push(param);
        }
        self.parts_end(&parts);
        Inferred {
            values,
            order,
            type_args,
            types: types.iter().map(|t| self.c.fill(*t, &found)).collect(),
            ret: self.c.fill(ret, &found),
            lambdas,
            failed,
        }
    }

    /// Finds type arguments that follow from others. An argument whose parameter has another type by that isn't done.
    fn follow_in(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        unknowns: &[TyId],
        known: &mut [Option<TyId>],
        fixed: &[bool],
    ) {
        for changed in self.follow(&sig.generics, unknowns, known, fixed) {
            self.not_done(args, types, unknowns.len(), changed);
        }
    }

    /// The type argument with the number `changed`, of `count`, is another one than when the arguments were checked.
    pub(super) fn not_done(
        &mut self,
        args: &mut [Arg<'a>],
        types: &[TyId],
        count: usize,
        changed: usize,
    ) {
        let mut others = vec![Some(TypeTable::INT); count];
        others[changed] = None;
        for arg in args.iter_mut().filter(|arg| arg.done) {
            let ty = arg.param.map(|param| self.c.fill(types[param], &others));
            arg.done = !ty.is_some_and(|ty| self.c.is_open(ty));
        }
    }

    /// An argument for a parameter that is known.
    pub(super) fn argument(&mut self, value: &'a ast::Expr, param: usize) -> Arg<'a> {
        Arg {
            name: None,
            value,
            span: value.span,
            param: Some(param),
            class: self.class_of(value),
            found: None,
            done: false,
            lent: None,
            bound: None,
        }
    }

    /// The types of what is left after a call and could hold a lambda that it got: the result, and the places that the function changes.
    fn left_after(
        &mut self,
        callee: &Callee,
        type_args: &[TyId],
        types: &[TyId],
        ret: TyId,
    ) -> Vec<TyId> {
        let mut left = vec![ret];
        if let Direct::To(func) = callee.direct
            && self.c.program.funcs[func].inout_self
            && let Some(this) = callee.sig.this
        {
            left.push(self.c.subst(this, type_args, callee.this));
        }
        let params = callee.sig.params.iter().zip(types);
        left.extend(params.filter(|(p, _)| p.is_mutating).map(|(_, ty)| *ty));
        left
    }

    /// Says who is responsible for the effects of a lambda that is an argument for a parameter without effects. `left` are the types of
    /// what is there after the call.
    pub(super) fn lambda_runs(
        &mut self,
        func: FuncId,
        direct: Direct,
        left: &[TyId],
        span: Span,
        call: Span,
    ) {
        // It can't outlive the call if nothing there could hold it.
        let ends = !left.iter().any(|ty| self.c.holds_function(*ty));
        let directly_to = match direct {
            Direct::To(to) if ends => Some(to),
            Direct::Pure if ends => {
                self.effect(EffectKind::Closure(func), call);
                return;
            }
            _ => None,
        };
        if directly_to.is_some() {
            self.effect(EffectKind::Closure(func), call);
        }
        self.c.passed.push(Passed {
            func,
            span,
            whole: span,
            directly_to,
        });
    }

    /// The `&` in front of a value.
    pub(super) fn sign(&self, arg: Span, value: Span) -> Span {
        let text = self.c.text(Span::new(arg.file, arg.start, value.start));
        let start = arg.start + text.rfind('&').unwrap_or(0) as u32;
        Span::new(arg.file, start, start + 1)
    }

    fn head_of_argument(&self, e: &ast::Expr) -> Span {
        match &e.kind {
            ast::ExprKind::Paren(inner) => self.head_of_argument(inner),
            ast::ExprKind::Lambda(l) if matches!(l.body.kind, ast::ExprKind::Block(_)) => {
                self.head_of(l, e.span)
            }
            _ => e.span,
        }
    }

    /// The arguments that are values. Others belong to components.
    pub(super) fn arguments(&mut self, given: Given<'a>, failed: &mut bool) -> Vec<Arg<'a>> {
        self.arguments_with(given, false, failed)
    }

    /// The same for a template, where `raw` marks a literal that isn't from the theme on purpose.
    pub(super) fn arguments_with(
        &mut self,
        given: Given<'a>,
        takes_raw: bool,
        failed: &mut bool,
    ) -> Vec<Arg<'a>> {
        let mut args = Vec::with_capacity(given.args.len());
        for arg in given.args {
            let problem = match &arg.kind {
                ArgKind::Value { name, mode, value } => {
                    args.push(Arg {
                        name: *name,
                        value,
                        span: arg.span,
                        param: None,
                        class: match mode {
                            ArgMode::Lent => Class::Plain,
                            _ => self.class_of(value),
                        },
                        found: None,
                        done: false,
                        lent: (*mode == ArgMode::Lent).then(|| self.sign(arg.span, value.span)),
                        bound: None,
                    });
                    match mode {
                        ArgMode::Plain | ArgMode::Raw if takes_raw => {
                            if *mode == ArgMode::Raw {
                                self.c.notes.raw(value);
                            }
                            self.raw_in_branches(value);
                            continue;
                        }
                        ArgMode::Plain | ArgMode::Lent => continue,
                        ArgMode::Bind => {
                            "`bind` connects a property of a component to a state, and this isn't a component"
                        }
                        ArgMode::Raw => RAW_ELSEWHERE,
                    }
                }
                ArgKind::On(_) => "`on` handles events of components, and this isn't one",
                ArgKind::Use(_) => "`use` takes a template for a component, and this isn't one",
                ArgKind::When(..) => "`when` changes how a component looks, and this isn't one",
            };
            *failed = true;
            let mut diagnostic = Diagnostic::error("call.arguments", arg.span, problem);
            if let ArgKind::Value {
                mode: ArgMode::Raw,
                value,
                ..
            } = &arg.kind
            {
                let word = Span::new(
                    arg.span.file,
                    value.span.start - "raw ".len() as u32,
                    value.span.start,
                );
                diagnostic = diagnostic.note("it stands in front of the whole value of an argument: `border: raw Border(#ff0000)`");
                if self.c.text(word) == "raw " {
                    diagnostic = diagnostic.fix(FixStatus::Likely, "leave it out", word, "");
                }
            }
            self.report(diagnostic);
        }
        if let Some(children) = given.children {
            *failed = true;
            let brace = Span::new(
                children.span.file,
                children.span.start,
                children.span.start + 1,
            );
            self.report(Diagnostic::error(
                "call.arguments",
                brace,
                format!(
                    "`{}` isn't a component, so it takes no block",
                    self.c.text(given.name)
                ),
            ));
        }
        args
    }

    /// How much of the type of an argument is known without the parameter.
    pub(super) fn class_of(&mut self, value: &ast::Expr) -> Class {
        match &value.kind {
            ast::ExprKind::Paren(inner) | ast::ExprKind::Raw(inner) => self.class_of(inner),
            ast::ExprKind::Lambda(_) => Class::Lambda,
            _ if is_flexible(value) => Class::Flexible,
            _ => Class::Plain,
        }
    }

    /// Finds what the expected type says about the type arguments. Gives the expected type without what the result doesn't
    /// have anyway.
    fn use_expected(&mut self, ret: TyId, want: Want, known: &mut Vec<Option<TyId>>) -> Want {
        let mut want = want?;
        if want == TypeTable::ERROR || !self.c.is_open(ret) {
            return None;
        }
        if !matches!(self.c.kind(ret), Ty::Optional(_)) {
            want = match *self.c.kind(want) {
                // Only one `?`: `none` can be a value for an `int??`.
                Ty::Optional(inner) if matches!(self.c.kind(ret), Ty::Infer(_)) => inner,
                _ => self.c.below_optionals(want),
            };
        }
        want = self.c.underlying(want);
        if matches!(self.c.kind(ret), Ty::Infer(_)) {
            return Some(want).filter(|w| !self.c.is_open(*w));
        }
        let mut found = known.clone();
        if self.c.unify_call(ret, want, &mut found) {
            // Parts that are unknown in the call around say nothing here.
            for slot in &mut found {
                *slot = slot.filter(|ty| !self.c.is_open(*ty));
            }
            *known = found;
            if self.c.has_error(want) {
                self.unknown_after_mistake(ret, known);
            }
        }
        None
    }

    fn plain_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        failed: &mut bool,
        parts: &mut Parts,
    ) {
        let mut notes: Vec<Vec<Part>> = vec![Vec::new(); known.len()];
        let following = self.can_follow(sig);
        // Float literals come after the others, because they could be `float32`s.
        let mut order: Vec<usize> = (0..args.len()).collect();
        order.sort_by_key(|i| is_float_literal(args[*i].value));
        for i in order {
            let arg = &mut args[i];
            if arg.class != Class::Plain {
                continue;
            }
            let value = arg.value;
            let Some(param) = arg.param else {
                arg.found = Some(self.ordered(parts, value.span, |b| b.value(value, None)));
                continue;
            };
            let ty = self.c.fill(types[param], known);
            let is_open = self.c.is_open(ty);
            if arg.lent.is_some() {
                let found = self.ordered(parts, value.span, |b| b.lent_value(value));
                if is_open && !self.unify_argument(ty, found.ty, known) {
                    *failed = true;
                    self.wrong_argument(sig, param, types[param], known, &found, arg.value);
                }
                if is_open && self.c.has_error(found.ty) {
                    self.unknown_after_mistake(ty, known);
                }
                arg.found = Some(found);
                continue;
            }
            let found = arg.found.take();
            if let (Some(found), Some(is_right), false) = (&found, arg.bound, is_open) {
                let name = sig.params[param].name;
                arg.found = Some(self.value_of_bind(found.clone(), name, ty, is_right));
                arg.done = true;
                continue;
            }
            if found.is_none() && self.lacks_type(arg.value, Some(ty)) {
                arg.class = Class::Flexible;
                continue;
            }
            // `[1.5]` for a `T.Item` is a set if that is one, and only `T` says so.
            if found.is_none() && is_open {
                let unknowns = self.c.unknowns(ty);
                if unknowns.iter().any(|i| following[*i]) {
                    arg.class = Class::Flexible;
                    continue;
                }
            }
            self.passing = Some(Passing {
                must_be_pure: must_be_pure(self.c, sig, param),
                is_work: std::mem::take(&mut self.starts_work),
            });
            if !is_open {
                let found = self.ordered(parts, value.span, |b| {
                    b.check_argument(sig, param, value, ty)
                });
                arg.found = Some(found);
                arg.done = true;
                continue;
            }
            let unknown = match self.c.kind(ty) {
                Ty::Infer(i) => Some(*i),
                _ => None,
            };
            if let Some(i) = unknown
                && is_float_literal(arg.value)
                && self.is_all_float32(&notes[i as usize])
            {
                self.passing = None;
                arg.class = Class::Flexible;
                continue;
            }
            // The name of a function can be generic itself, so it needs to see what is expected.
            let found = match found {
                Some(found) => found,
                None => self.ordered(parts, value.span, |b| b.value(value, Some(ty))),
            };
            self.passing = None;
            match unknown {
                Some(i) => notes[i as usize].push(Part {
                    ty: found.ty,
                    span: arg.value.span,
                }),
                None if self.unify_argument(ty, found.ty, known) => {}
                None => {
                    *failed = true;
                    self.wrong_argument(sig, param, types[param], known, &found, arg.value);
                }
            }
            if unknown.is_none() && self.c.has_error(found.ty) {
                self.unknown_after_mistake(ty, known);
            }
            arg.found = Some(found);
        }
        for (slot, mut notes) in known.iter_mut().zip(notes) {
            if slot.is_none() && !notes.is_empty() {
                notes.sort_by_key(|p| p.span.start);
                let joined = self.join(&notes);
                *failed |= joined == TypeTable::ERROR;
                *slot = Some(joined);
            }
        }
    }

    fn wrong_argument(
        &mut self,
        sig: &Sig,
        param: usize,
        ty: TyId,
        known: &[Option<TyId>],
        found: &Expr,
        at: &ast::Expr,
    ) {
        if self.c.has_error(found.ty) {
            return;
        }
        let shown = self.show(found.ty);
        // What isn't known yet is shown by its name.
        let known: Vec<Option<TyId>> = known
            .iter()
            .zip(&sig.generics)
            .enumerate()
            .map(|(i, (known, generic))| {
                Some(known.unwrap_or_else(|| self.c.ty(Ty::Param(i as u32, generic.name))))
            })
            .collect();
        let wanted = self.c.fill(ty, &known);
        let wanted = self.show(wanted);
        let param = &sig.params[param];
        let name = if param.name == Symbol::EMPTY {
            "a value".to_string()
        } else {
            format!("`{}`", param.name)
        };
        self.report(
            Diagnostic::error(
                "type.mismatch",
                at.span,
                format!("{name} must be a `{wanted}`, and this is a `{shown}`"),
            )
            .label(param.span, "declared here"),
        );
    }

    /// Unifies the type of a parameter with that of an argument, which can be the value inside of an optional parameter, or
    /// have a refinement type.
    fn unify_argument(&mut self, ty: TyId, actual: TyId, known: &mut [Option<TyId>]) -> bool {
        let mut wanted = ty;
        if let Ty::Optional(inner) = *self.c.kind(ty)
            && !matches!(self.c.kind(actual), Ty::Optional(_))
        {
            wanted = inner;
        }
        let before = known.to_vec();
        if self.c.unify_call(wanted, actual, known) {
            return true;
        }
        known.copy_from_slice(&before);
        let base = self.c.underlying(actual);
        base != actual && self.c.unify_call(wanted, base, known)
    }

    /// Whether a function names types or traits that don't exist, so that nobody knows how its type parameters are found.
    pub(super) fn has_wrong_head(&mut self, sig: &Sig) -> bool {
        let of_bounds = sig.generics.iter().flat_map(|g| &g.bounds);
        let mut types = of_bounds
            .flat_map(|(_, args)| args.iter().copied())
            .chain(sig.params.iter().map(|p| p.ty));
        if types.any(|ty| self.c.has_error(ty)) {
            return true;
        }
        let Some(place) = sig.params.first() else {
            return false;
        };
        let mut unbound = self.c.unbound.iter();
        unbound.any(|(module, name)| {
            self.c.modules[*module].file == place.span.file
                && sig.generics.iter().any(|g| g.name == *name)
        })
    }

    /// What a wrong argument for `ty` would have said about type parameters isn't missing in the next ones: it was reported.
    fn unknown_after_mistake(&mut self, ty: TyId, known: &mut [Option<TyId>]) {
        for unknown in self.c.unknowns(ty) {
            known[unknown].get_or_insert(TypeTable::ERROR);
        }
    }

    /// Which type parameters can follow from the trait of another, as the types of `T` do, and `X` in `T: Kept<Item = X>`.
    fn can_follow(&mut self, sig: &Sig) -> Vec<bool> {
        let count = sig.generics.len();
        let mut following = vec![false; count];
        if count < 2 {
            return following;
        }
        let unknowns: Vec<TyId> = (0..count).map(|i| self.c.ty(Ty::Infer(i as u32))).collect();
        for (i, param) in sig.generics.iter().enumerate() {
            for (_, args) in &param.bounds {
                for arg in self.c.subst_all(args, &unknowns, None) {
                    for at in self.c.unknowns(arg) {
                        following[at] |= at != i;
                    }
                }
            }
        }
        following
    }

    /// Sets the literals aside whose type can follow from another, as in `Shelf(3, [])` with a `T` and a `List<T.Item>`. What `T` is may
    /// only be known after the other literals.
    fn behind_others(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &[Option<TyId>],
    ) -> Vec<usize> {
        let following = self.can_follow(sig);
        let is_behind = |at: usize| known[at].is_none() && following[at];
        if !(0..known.len()).any(is_behind) {
            return Vec::new();
        }
        // An unknown that follows from another one counts as open here, and the others don't.
        let others: Vec<Option<TyId>> = (0..known.len())
            .map(|at| (!is_behind(at)).then_some(TypeTable::INT))
            .collect();
        let mut behind = Vec::new();
        for (i, arg) in args.iter_mut().enumerate() {
            let Some(param) = arg.param.filter(|_| arg.class == Class::Flexible) else {
                continue;
            };
            let ty = self.c.fill(types[param], &others);
            if self.c.is_open(ty) {
                arg.class = Class::Behind;
                behind.push(i);
            }
        }
        behind
    }

    /// Those that have a type by themselves come first. The others follow as soon as they have one, with what is known by then.
    fn flexible_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        failed: &mut bool,
        parts: &mut Parts,
    ) {
        // Several for one unknown are joined like the items of a list.
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); known.len()];
        let mut waiting = Vec::new();
        for (i, arg) in args.iter_mut().enumerate() {
            if arg.class != Class::Flexible || arg.found.is_some() {
                continue;
            }
            let value = arg.value;
            let Some(param) = arg.param else {
                let found = self.ordered(parts, value.span, |b| {
                    b.value(value, Some(TypeTable::ERROR))
                });
                arg.found = Some(found);
                continue;
            };
            let ty = self.c.fill(types[param], known);
            if let Ty::Infer(x) = self.c.kind(ty) {
                groups[*x as usize].push(i);
            } else if self.lacks_type(value, Some(ty)) {
                waiting.push(i);
            } else {
                *failed |= !self.flexible_argument(sig, arg, param, types[param], known, parts);
            }
        }
        let mut last = Vec::new();
        for (x, group) in groups.into_iter().enumerate() {
            if group.iter().all(|i| self.lacks_type(args[*i].value, None)) {
                last.push((x, group));
            } else {
                *failed |= !self.flexible_group(args, group, x, known, parts);
            }
        }
        while !waiting.is_empty() {
            let mut next = 0;
            for (at, i) in waiting.iter().enumerate() {
                let arg = &args[*i];
                let Some(param) = arg.param else {
                    continue;
                };
                let ty = self.c.fill(types[param], known);
                if !self.lacks_type(arg.value, Some(ty)) {
                    next = at;
                    break;
                }
            }
            let arg = &mut args[waiting.remove(next)];
            if let Some(param) = arg.param {
                *failed |= !self.flexible_argument(sig, arg, param, types[param], known, parts);
            }
        }
        for (x, group) in last {
            let Some(ty) = known[x] else {
                *failed |= !group.is_empty() && !self.flexible_group(args, group, x, known, parts);
                continue;
            };
            for i in group {
                let arg = &mut args[i];
                if let Some(param) = arg.param {
                    let value = arg.value;
                    let found = self.ordered(parts, value.span, |b| {
                        b.check_argument(sig, param, value, ty)
                    });
                    arg.found = Some(found);
                    arg.done = true;
                }
            }
        }
    }

    /// A flexible argument for a parameter of the type `declared`. Gives false after a mistake.
    fn flexible_argument(
        &mut self,
        sig: &Sig,
        arg: &mut Arg<'a>,
        param: usize,
        declared: TyId,
        known: &mut [Option<TyId>],
        parts: &mut Parts,
    ) -> bool {
        let value = arg.value;
        let ty = self.c.fill(declared, known);
        if !self.c.is_open(ty) {
            let found = self.ordered(parts, value.span, |b| {
                b.check_argument(sig, param, value, ty)
            });
            arg.found = Some(found);
            arg.done = true;
            return true;
        }
        // What has a type by itself keeps it.
        let want = self.lacks_type(value, None).then_some(ty);
        let found = self.ordered(parts, value.span, |b| b.value(value, want));
        let fits = self.unify_argument(ty, found.ty, known);
        if !fits {
            self.wrong_argument(sig, param, declared, known, &found, value);
        }
        if self.c.has_error(found.ty) {
            self.unknown_after_mistake(ty, known);
        }
        arg.found = Some(found);
        fits
    }

    /// Flexible arguments whose type is that of the type parameter `x`. Gives false after a mistake.
    fn flexible_group(
        &mut self,
        args: &mut [Arg<'a>],
        group: Vec<usize>,
        x: usize,
        known: &mut [Option<TyId>],
        parts: &mut Parts,
    ) -> bool {
        let values: Vec<&'a ast::Expr> = group.iter().map(|i| args[*i].value).collect();
        let (found, ty) = self.joined_parts(&values, None, parts);
        for (i, found) in group.into_iter().zip(found) {
            args[i].found = Some(found);
        }
        known[x] = Some(ty);
        ty != TypeTable::ERROR
    }

    fn lambda_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        failed: &mut bool,
        parts: &mut Parts,
    ) {
        for arg in args.iter_mut().filter(|a| a.class == Class::Lambda) {
            let value = arg.value;
            let Some(param) = arg.param else {
                let found = self.ordered(parts, value.span, |b| {
                    b.value(value, Some(TypeTable::ERROR))
                });
                arg.found = Some(found);
                continue;
            };
            let ty = self.c.fill(types[param], known);
            self.passing = Some(Passing {
                must_be_pure: must_be_pure(self.c, sig, param),
                is_work: std::mem::take(&mut self.starts_work),
            });
            let found = self.ordered(parts, value.span, |b| b.value(value, Some(ty)));
            if !self.c.is_open(ty) {
                arg.found = Some(self.convert(found, ty, arg.value.span));
                arg.done = true;
                continue;
            }
            if found.ty != TypeTable::ERROR && !self.unify_argument(ty, found.ty, known) {
                *failed = true;
                if !self.c.has_error(found.ty) {
                    let shown = self.show(found.ty);
                    self.report(Diagnostic::error(
                        "type.mismatch",
                        arg.value.span,
                        format!("this lambda is a `{shown}`, which doesn't fit here"),
                    ));
                }
            }
            arg.found = Some(found);
        }
    }

    pub(super) fn default_for(
        &mut self,
        of: Defaults,
        param: u32,
        type_args: &[TyId],
        ty: TyId,
        span: Span,
    ) -> Expr {
        let of = match of {
            Defaults::None => return Expr::new(ExprKind::Error, ty, span),
            Defaults::Func(func, first) => DefaultOf::Param(func, first + param),
            Defaults::Struct(id) => DefaultOf::Field(id, param),
            Defaults::Known(id) => {
                let fields = self.c.structs[id].ast.fields.iter().enumerate();
                let mut known = fields.filter(|(_, field)| !field.is_private);
                let (field, _) = known.nth(param as usize).expect("a field for each one");
                DefaultOf::Field(id, field as u32)
            }
            Defaults::Case(id, case, void) => {
                let is_void = |part: &u32| void.checked_shr(*part).is_some_and(|v| v & 1 == 1);
                let mut parts = (0..).filter(|part| !is_void(part));
                DefaultOf::Part(id, case, parts.nth(param as usize).unwrap_or(param))
            }
        };
        self.use_default(of, type_args, ty, span)
    }

    /// Makes sure that parts are evaluated in the order in which they are written, `order`, and not in the one in which they
    /// are needed.
    pub(super) fn keep_order(
        &mut self,
        values: &mut [Option<Expr>],
        order: &[usize],
        before: &mut Vec<Stmt>,
    ) {
        let mut last = None;
        let mut in_order = true;
        for param in order {
            let Some(value) = &values[*param] else {
                continue;
            };
            if is_inert(value) {
                continue;
            }
            in_order &= last.is_none_or(|l| l < *param);
            last = Some(*param);
        }
        if in_order {
            return;
        }
        for param in order {
            if let Some(value) = values[*param].take() {
                values[*param] = Some(self.name_value(value, before));
            }
        }
    }

    /// Evaluates something now, and gives an expression for its value. Things that can be evaluated later just as well stay.
    pub(super) fn name_value(&mut self, value: Expr, before: &mut Vec<Stmt>) -> Expr {
        if is_inert(&value) || value.ty == TypeTable::NEVER {
            return value;
        }
        let (ty, span) = (value.ty, value.span);
        let local = self.temporary(ty, span);
        before.push(Stmt {
            kind: StmtKind::Let(local, value),
            span,
        });
        Expr::new(ExprKind::Local(local), ty, span)
    }
}

/// Whether a parameter is declared with a type of functions without effects.
fn must_be_pure(c: &Checker<'_>, sig: &Sig, param: usize) -> bool {
    let ty = c.below_optionals(sig.params[param].ty);
    matches!(c.kind(ty), Ty::Func { .. }) && !c.is_action(ty)
}

/// The function of a lambda that was converted to the type of its place.
pub(super) fn closure_in(value: &Expr) -> Option<FuncId> {
    match &value.kind {
        ExprKind::Closure(func, _) => Some(*func),
        ExprKind::Convert(_, value) => closure_in(value),
        _ => None,
    }
}

/// Whether nobody can tell when, or how often, an expression is evaluated.
pub(super) fn is_inert(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::None | ExprKind::Global(_) | ExprKind::Error => true,
        ExprKind::Convert(_, a) | ExprKind::Some(a) => is_inert(a),
        ExprKind::Tuple(parts)
        | ExprKind::Variant(_, parts)
        | ExprKind::Struct(parts)
        | ExprKind::List(parts) => parts.iter().all(is_inert),
        _ => false,
    }
}
