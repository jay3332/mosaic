//! Matching arguments to parameters, and finding type arguments.
//!
//! Type arguments are found from the call alone. The parameters of the function that is called become unknowns
//! ([`Ty::Infer`]) while that goes on, so that they can't be mixed up with those of the code around the call.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, FuncId, Stmt, StmtKind, StructId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident};

use super::{Body, Direct, Part, Passing, Want};
use crate::checker::Checker;
use crate::decl::{DefaultOf, ParamSig, Sig};
use crate::effects::{EffectKind, Passed};
use crate::text::{count_of, similar};

/// Something that takes arguments.
#[derive(Clone)]
pub(super) struct Callee {
    pub sig: Rc<Sig>,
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

/// A call with everything found.
pub(super) struct Called {
    /// A value for each parameter.
    pub values: Vec<Expr>,
    pub type_args: Vec<TyId>,
    pub ret: TyId,
    /// Which parameters have an argument.
    pub given: Vec<bool>,
    /// What must run first, when the arguments aren't written in the order of the parameters.
    pub before: Vec<Stmt>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Plain,
    Flexible,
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
    name: Option<Ident>,
    value: &'a ast::Expr,
    span: Span,
    param: Option<usize>,
    class: Class,
    found: Option<Expr>,
    /// Its type fits the parameter already.
    done: bool,
}

impl<'a> Body<'_, 'a> {
    /// Checks arguments against a signature.
    pub(super) fn call_with(&mut self, callee: &Callee, given: Given<'a>, want: Want) -> Called {
        let sig = callee.sig.clone();
        let mut failed = false;
        let mut args = self.arguments(given, &mut failed);
        let filled = self.match_arguments(&sig, &mut args, given, &mut failed);
        let mut found = self.infer(callee, args, given, want, failed);
        let mut before = Vec::new();
        self.keep_order(&mut found.values, &found.order, &mut before);
        let values = std::mem::take(&mut found.values).into_iter().enumerate();
        let values = values.map(|(i, value)| {
            value.unwrap_or_else(|| {
                let ty = found.types[i];
                if !filled[i] && sig.params[i].has_default {
                    self.default_for(callee.defaults, i as u32, &found.type_args, ty, given.span)
                } else {
                    Expr::new(ExprKind::Error, ty, given.span)
                }
            })
        });
        let values: Vec<Expr> = values.collect();
        // The effects of lambdas belong to the call, which comes after all arguments.
        for (param, span) in found.lambdas {
            if let Some(func) = closure_in(&values[param]) {
                self.lambda_runs(func, callee.direct, found.ret, span, given.name);
            }
        }
        Called {
            values,
            type_args: found.type_args,
            ret: if found.failed && self.c.has_error(found.ret) {
                TypeTable::ERROR
            } else {
                found.ret
            },
            given: filled,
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
        self.written_type_args(&sig, &mut known, given, &mut failed);

        // The signature with unknowns.
        let unknowns: Vec<TyId> = (0..count).map(|i| self.c.ty(Ty::Infer(i as u32))).collect();
        let types: Vec<TyId> = sig
            .params
            .iter()
            .map(|p| self.c.subst(p.ty, &unknowns, callee.this))
            .collect();
        let ret = self.c.subst(sig.ret, &unknowns, callee.this);

        let from_want = self.use_expected(ret, want, &mut known);
        self.plain_arguments(&sig, &mut args, &types, &mut known, &mut failed);
        if let (Ty::Infer(i), Some(want)) = (self.c.kind(ret), from_want) {
            let slot = &mut known[*i as usize];
            if slot.is_none() {
                *slot = Some(want);
            }
        }
        self.flexible_arguments(&mut args, &types, &mut known, &mut failed);
        self.lambda_arguments(&sig, &mut args, &types, &mut known, &mut failed);

        for arg in &args {
            let bad = arg.found.as_ref().is_some_and(|e| self.c.has_error(e.ty));
            failed |= bad;
        }
        if let Some(missing) = known.iter().position(Option::is_none) {
            if !failed {
                self.unknown_type_arg(&sig, missing, given);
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
            } else {
                self.convert(value, ty, arg.value.span)
            };
            values[param] = Some(value);
            order.push(param);
        }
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
        }
    }

    /// Says who is responsible for the effects of a lambda that is an argument for a parameter without effects.
    pub(super) fn lambda_runs(&mut self, func: FuncId, direct: Direct, ret: TyId, span: Span, call: Span) {
        // It can't outlive the call if nothing in the result could hold it.
        let ends = !self.c.holds_function(ret);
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
            directly_to,
        });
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
    fn arguments(&mut self, given: Given<'a>, failed: &mut bool) -> Vec<Arg<'a>> {
        let mut args = Vec::with_capacity(given.args.len());
        for arg in given.args {
            let problem = match &arg.kind {
                ArgKind::Value { name, mode, value } => {
                    args.push(Arg {
                        name: *name,
                        value,
                        span: arg.span,
                        param: None,
                        class: self.class_of(value),
                        found: None,
                        done: false,
                    });
                    match mode {
                        ArgMode::Plain => continue,
                        ArgMode::Bind => {
                            "`bind` connects a property of a component to a state, and this isn't a component"
                        }
                        ArgMode::Raw => {
                            "`raw` is for the arguments of components, and this isn't one"
                        }
                    }
                }
                ArgKind::On(_) => "`on` handles events of components, and this isn't one",
                ArgKind::Use(_) => "`use` takes a template for a component, and this isn't one",
                ArgKind::When(..) => "`when` changes how a component looks, and this isn't one",
            };
            *failed = true;
            self.report(Diagnostic::error("call.arguments", arg.span, problem));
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

    fn class_of(&mut self, value: &ast::Expr) -> Class {
        match &value.kind {
            ast::ExprKind::Paren(inner) => self.class_of(inner),
            ast::ExprKind::Lambda(_) => Class::Lambda,
            _ if is_flexible(value) => Class::Flexible,
            _ => Class::Plain,
        }
    }

    /// Finds the parameter of each argument, and gives which parameters have one.
    fn match_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        given: Given<'a>,
        failed: &mut bool,
    ) -> Vec<bool> {
        let mut by: Vec<Option<Span>> = vec![None; sig.params.len()];
        let mut next = 0;
        let mut named = false;
        let mut too_many = Vec::new();
        for arg in args.iter_mut() {
            let param = match arg.name {
                Some(name) => {
                    named = true;
                    let found = sig.params.iter().position(|p| p.name == name.name);
                    let Some(found) = found else {
                        *failed = true;
                        self.unknown_argument(sig, name, &by);
                        continue;
                    };
                    found
                }
                None if named => {
                    *failed = true;
                    let mut diagnostic = Diagnostic::error(
                        "call.order",
                        arg.span,
                        "an argument without a name can't follow one with a name",
                    );
                    if let Some(free) = by.iter().position(Option::is_none)
                        && sig.params[free].name != Symbol::EMPTY
                    {
                        let name = sig.params[free].name;
                        diagnostic = diagnostic.fix(
                            FixStatus::Likely,
                            format!("name it `{name}`"),
                            arg.span.at_start(),
                            format!("{name}: "),
                        );
                    }
                    self.report(diagnostic);
                    continue;
                }
                None => {
                    next += 1;
                    if next > sig.params.len() {
                        too_many.push(arg.span);
                        continue;
                    }
                    next - 1
                }
            };
            if let Some(first) = by[param] {
                *failed = true;
                let name = sig.params[param].name;
                self.report(
                    Diagnostic::error(
                        "call.arguments",
                        arg.span,
                        format!("`{name}` is given twice"),
                    )
                    .label(first, "the first time here"),
                );
                continue;
            }
            by[param] = Some(arg.span);
            arg.param = Some(param);
        }
        if let (Some(first), Some(last)) = (too_many.first(), too_many.last()) {
            *failed = true;
            let takes = count_of(sig.params.len(), "argument");
            let mut diagnostic = Diagnostic::error(
                "call.arguments",
                first.to(*last),
                format!("`{}` takes {takes}, and is given {}", sig.name, args.len()),
            );
            if !sig.params.is_empty() {
                diagnostic =
                    diagnostic.note(format!("its parameters: {}", self.c.show_params(sig)));
            }
            self.report(diagnostic);
        }
        let missing: Vec<&ParamSig> = sig
            .params
            .iter()
            .zip(&by)
            .filter(|(p, by)| by.is_none() && !p.has_default)
            .map(|(p, _)| p)
            .collect();
        // An argument with a wrong name is most likely one of those.
        if !missing.is_empty() && !*failed {
            *failed = true;
            let shown: Vec<String> = missing
                .iter()
                .map(|p| {
                    let ty = self.show(p.ty);
                    if p.name == Symbol::EMPTY {
                        format!("a `{ty}`")
                    } else {
                        format!("`{}: {ty}`", p.name)
                    }
                })
                .collect();
            let shown = match &shown[..] {
                [one] => one.clone(),
                [first @ .., last] => format!("{} and {last}", first.join(", ")),
                [] => String::new(),
            };
            let at = match given.parens {
                Some(parens) => Span::new(
                    parens.file,
                    parens.end.saturating_sub(1).max(parens.start),
                    parens.end,
                ),
                None => given.name,
            };
            self.report(
                Diagnostic::error(
                    "call.arguments",
                    at,
                    format!("`{}` also needs {shown}", sig.name),
                )
                .label(missing[0].span, "declared here"),
            );
        }
        by.iter().map(Option::is_some).collect()
    }

    fn unknown_argument(&mut self, sig: &Sig, name: Ident, given: &[Option<Span>]) {
        let free = sig.params.iter().zip(given).filter(|(_, g)| g.is_none());
        let free: Vec<&str> = free
            .map(|(p, _)| p.name.as_str())
            .filter(|n| !n.is_empty())
            .collect();
        let mut diagnostic = Diagnostic::error(
            "call.unknown_name",
            name.span,
            format!("`{}` has no parameter `{}`", sig.name, name.name),
        );
        let better = similar(name.name.as_str(), free.iter().copied());
        match (better, &free[..]) {
            (Some(better), _) => {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    name.span,
                    better,
                );
            }
            (None, [one]) => {
                diagnostic = diagnostic.note(format!("the one that isn't given yet is `{one}`"));
            }
            _ if sig.params.is_empty() => diagnostic = diagnostic.note("it has no parameters"),
            _ => {
                diagnostic =
                    diagnostic.note(format!("its parameters: {}", self.c.show_params(sig)));
            }
        }
        self.report(diagnostic);
    }

    /// `decode<List<Track>>(…)`
    fn written_type_args(
        &mut self,
        sig: &Sig,
        known: &mut [Option<TyId>],
        given: Given<'a>,
        failed: &mut bool,
    ) {
        if given.type_args.is_empty() {
            return;
        }
        let written: Vec<TyId> = given.type_args.iter().map(|t| self.written(t)).collect();
        let free: Vec<usize> = (0..known.len()).filter(|i| known[*i].is_none()).collect();
        if free.len() != written.len() {
            *failed = true;
            let first = given.type_args[0].span;
            let last = given.type_args[given.type_args.len() - 1].span;
            self.report(Diagnostic::error(
                "type.arguments",
                first.to(last),
                format!(
                    "`{}` has {}, and is given {}",
                    sig.name,
                    count_of(free.len(), "type parameter"),
                    written.len()
                ),
            ));
            return;
        }
        for (slot, ty) in free.into_iter().zip(written) {
            known[slot] = Some(ty);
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
            want = self.c.below_optionals(want);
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
    ) {
        let mut notes: Vec<Vec<Part>> = vec![Vec::new(); known.len()];
        for arg in args.iter_mut().filter(|a| a.class == Class::Plain) {
            let Some(param) = arg.param else {
                arg.found = Some(self.value(arg.value, None));
                continue;
            };
            self.passing = Some(Passing {
                must_be_pure: must_be_pure(self.c, sig, param),
            });
            let ty = self.c.fill(types[param], known);
            if !self.c.is_open(ty) {
                arg.found = Some(self.check(arg.value, ty));
                arg.done = true;
                continue;
            }
            let unknown = match self.c.kind(ty) {
                Ty::Infer(i) => Some(*i),
                _ => None,
            };
            // The name of a function can be generic itself, so it needs to see what is expected.
            let found = self.value(arg.value, Some(ty));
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
            arg.found = Some(found);
        }
        for (slot, notes) in known.iter_mut().zip(notes) {
            if slot.is_none() && !notes.is_empty() {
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

    fn flexible_arguments(
        &mut self,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        failed: &mut bool,
    ) {
        // Several for one unknown are joined like the items of a list.
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); known.len()];
        for (i, arg) in args.iter_mut().enumerate() {
            if arg.class != Class::Flexible {
                continue;
            }
            let value = arg.value;
            let Some(param) = arg.param else {
                arg.found = Some(self.value(value, Some(TypeTable::ERROR)));
                continue;
            };
            let ty = self.c.fill(types[param], known);
            if !self.c.is_open(ty) {
                arg.found = Some(self.check(value, ty));
                arg.done = true;
                continue;
            }
            if let Ty::Infer(x) = self.c.kind(ty) {
                groups[*x as usize].push(i);
                continue;
            }
            let found = self.value(value, None);
            if !self.unify_argument(ty, found.ty, known) {
                *failed = true;
            }
            arg.found = Some(found);
        }
        for (x, group) in groups.into_iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let values: Vec<&'a ast::Expr> = group.iter().map(|i| args[*i].value).collect();
            let (found, ty) = self.joined(&values, None);
            for (i, found) in group.into_iter().zip(found) {
                args[i].found = Some(found);
            }
            *failed |= ty == TypeTable::ERROR;
            known[x] = Some(ty);
        }
    }

    fn lambda_arguments(
        &mut self,
        sig: &Sig,
        args: &mut [Arg<'a>],
        types: &[TyId],
        known: &mut [Option<TyId>],
        failed: &mut bool,
    ) {
        for arg in args.iter_mut().filter(|a| a.class == Class::Lambda) {
            let Some(param) = arg.param else {
                arg.found = Some(self.value(arg.value, Some(TypeTable::ERROR)));
                continue;
            };
            let ty = self.c.fill(types[param], known);
            self.passing = Some(Passing {
                must_be_pure: must_be_pure(self.c, sig, param),
            });
            let found = self.value(arg.value, Some(ty));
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

    fn unknown_type_arg(&mut self, sig: &Sig, missing: usize, given: Given<'a>) {
        let name = sig.generics[missing].name;
        let mut diagnostic = Diagnostic::error(
            "type.unknown",
            given.name,
            format!("nothing in this call says what `{name}` is"),
        );
        diagnostic = diagnostic.note(if given.type_args.is_empty() && given.args.is_empty() {
            format!(
                "write it in `< >`, or give the result a type: `let x: … = {}(…)`",
                sig.name
            )
        } else {
            format!(
                "a value with a type for `{name}` does, or a type for the result: `let x: … = …`"
            )
        });
        self.report(diagnostic);
    }

    fn check_bounds(&mut self, sig: &Sig, type_args: &[TyId], given: Given<'a>) {
        for (param, arg) in sig.generics.iter().zip(type_args) {
            for (of, args) in &param.bounds {
                let args = self.c.subst_all(args, type_args, None);
                if self.c.implements(*arg, *of, &args, &self.env) {
                    continue;
                }
                let shown = self.show(*arg);
                let name = self.c.show_trait(*of, &args);
                let diagnostic = Diagnostic::error(
                    "generic.bound",
                    given.name,
                    format!(
                        "`{}` needs a type with the trait `{name}` for `{}`, and `{shown}` doesn't have it",
                        sig.name, param.name
                    ),
                );
                let how = self
                    .c
                    .with_trait(diagnostic, *arg, *of, given.name, &self.env);
                self.report(how);
                return;
            }
        }
    }

    fn default_for(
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
        };
        self.use_default(of, type_args, ty, span)
    }

    /// Makes sure that parts are evaluated in the order in which they are written, `order`, and not in the one in which they
    /// are needed.
    fn keep_order(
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
    matches!(c.kind(ty), Ty::Func { is_async: false, ret, .. } if *ret != TypeTable::VOID)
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

/// Whether an expression has no type of its own, or takes on another easily.
pub(super) fn is_flexible(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Number(n) => n.unit.is_none() && matches!(n.value, ast::NumberValue::Int(_)),
        K::None | K::Implied(_) => true,
        K::Paren(a) | K::Unary(ast::UnaryOp::Neg, a) => is_flexible(a),
        K::Binary(op, a, b) => {
            use ast::BinaryOp as O;
            matches!(op, O::Add | O::Sub | O::Mul | O::Div | O::Rem)
                && is_int_arithmetic(a)
                && is_int_arithmetic(b)
        }
        K::Member { object, .. } | K::Index(object, _) => is_chain_flexible(object),
        K::Call(call) => is_chain_flexible(&call.callee),
        K::List(items) | K::Tuple(items) => items.iter().all(is_flexible),
        K::Map(entries) => entries
            .iter()
            .all(|(k, v)| is_flexible(k) && is_flexible(v)),
        K::If(i) => i
            .or_else
            .as_ref()
            .is_some_and(|e| is_block_flexible(e) && is_block_flexible(&i.then)),
        K::Match(m) => m.arms.iter().all(|a| is_block_flexible(&a.body)),
        K::Block(block) => is_block_flexible(block),
        _ => false,
    }
}

/// A whole number without a unit, or arithmetic made only of them.
pub(super) fn is_int_arithmetic(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Number(_) => is_flexible(e),
        ast::ExprKind::Paren(a) | ast::ExprKind::Unary(ast::UnaryOp::Neg, a) => {
            is_int_arithmetic(a)
        }
        ast::ExprKind::Binary(..) => is_flexible(e),
        _ => false,
    }
}

/// `.a`, `.a.b`, `.a(x).b`
fn is_chain_flexible(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Implied(_) => true,
        K::Member { object, .. } | K::Index(object, _) => is_chain_flexible(object),
        K::Call(call) => is_chain_flexible(&call.callee),
        _ => false,
    }
}

fn is_block_flexible(block: &ast::Block) -> bool {
    match block.stmts.last().map(|s| &s.kind) {
        Some(ast::StmtKind::Expr(e)) => is_flexible(e),
        _ => false,
    }
}
