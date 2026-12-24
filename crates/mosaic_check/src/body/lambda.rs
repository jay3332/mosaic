//! Lambdas, and functions that are used as values.

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::{
    Conversion, Expr, ExprKind, FuncBody, FuncId, JsonOp, Local, LocalId,
    ServiceId, TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::members::known_types;
use super::{Body, Frame, Part, Passing, Ret, Returned, VarKind, Want};
use crate::checker::Mention;
use crate::decl::{FuncInfo, Owner, Structural};
use crate::effects::{Effect, EffectKind, Passed};
use crate::hash::Set;
use crate::text::count_of;

/// How often lambdas with an unknown result can be inside of each other. Each of them may have to be checked twice.
const DEEP: u32 = 6;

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

/// Why a lambda can't wait in some places.
pub(super) const ONLY_ASYNC: &str =
    "only a function that takes an `async` one waits for it, as `map_async` does for the items of a list";

/// What the place of a lambda says about it.
struct Shape {
    params: Vec<TyId>,
    /// The result, if it is known.
    ret: Want,
    is_async: bool,
    /// `i => load(i)` for `async i => await load(i)`
    is_short: bool,
    /// Something about it was reported.
    is_wrong: bool,
    /// A function that isn't `async` is expected.
    sync_wanted: bool,
}

/// What was there before a lambda was checked for the first time.
struct Mark {
    diagnostics: usize,
    references: usize,
    types: usize,
    definitions: usize,
    unused: usize,
    passed: usize,
    proofs: usize,
    unknown: Set<Symbol>,
    needs_wrong: bool,
}

impl<'a> Body<'_, 'a> {
    /// `x => e`. `want` is the type that is expected, which can have unknowns.
    pub(super) fn lambda(&mut self, l: &'a ast::Lambda, span: Span, want: Want) -> Expr {
        let passing = self.passing.take();
        let shape = self.shape_of(l, span, want);
        let block = match &l.body.kind {
            ast::ExprKind::Block(block) => Some(block),
            _ => None,
        };
        if shape.ret == Some(TypeTable::VIEW) && block.is_some() {
            return self.later(span);
        }
        let is_known = shape.ret.is_some_and(|ret| !self.c.is_open(ret));
        let mark = self.mark();
        let known = if is_known { shape.ret } else { None };
        let (mut frame, mut code) = self.lambda_code(l, &shape, known, span);
        let ret = match known {
            Some(ret) => ret,
            None => {
                let end = code.ty == TypeTable::VOID;
                let (found, again) = match (block, std::mem::replace(&mut frame.ret, Ret::Nothing)) {
                    (Some(_), Ret::Open(returned)) => {
                        self.result_of(&returned, frame.returns_none)
                    }
                    _ => {
                        let is_never = code.ty == TypeTable::NEVER;
                        let ty = if is_never { TypeTable::VOID } else { code.ty };
                        self.maybe_none(ty, frame.returns_none)
                    }
                };
                if again && self.reruns < DEEP {
                    self.undo(mark, span, &frame);
                    self.reruns += 1;
                    (frame, code) = self.lambda_code(l, &shape, Some(found), span);
                    self.reruns -= 1;
                } else if again {
                    self.unknown_type(span, "the result of this lambda", "`let f: (int) -> int = …`");
                    return self.error(span);
                } else if let Some(block) = block
                    && end
                {
                    code = self.block_ends(block, code, found, None);
                }
                found
            }
        };
        let is_wrong = shape.is_wrong
            || frame.is_wrong
            || ret == TypeTable::ERROR
            || shape.params.iter().any(|p| self.c.has_error(*p));
        let value = self.closure(frame, code, ret, &shape, span);
        if is_wrong {
            return self.error(span);
        }
        let hides = !shape.is_async && ret != TypeTable::VOID;
        if hides
            && !passing.is_some_and(|p| p.must_be_pure)
            && let ExprKind::Closure(func, _) = &value.kind
        {
            let at = if block.is_some() { self.head_of(l, span) } else { span };
            self.c.passed.push(Passed {
                func: *func,
                span: at,
                directly_to: None,
            });
        }
        value
    }

    /// `x =>`, without the code.
    pub(super) fn head_of(&self, l: &ast::Lambda, span: Span) -> Span {
        let from = l.params.last().map_or(span.start, |p| {
            p.ty.as_ref().map_or(p.name.span.end, |t| t.span.end)
        });
        let text = self.c.text(Span::new(span.file, from, span.end));
        match text.find("=>") {
            Some(at) => Span::new(span.file, span.start, from + at as u32 + 2),
            None => span,
        }
    }

    /// Where a lambda starts, after `async`.
    fn start_of(&self, l: &ast::Lambda, span: Span) -> u32 {
        let text = self.c.text(span);
        let rest = text.strip_prefix("async").filter(|_| l.is_async);
        rest.map_or(span.start, |rest| span.end - rest.trim_start().len() as u32)
    }

    /// Holds a lambda against the type that is expected.
    fn shape_of(&mut self, l: &'a ast::Lambda, span: Span, want: Want) -> Shape {
        let expected = want.map(|w| self.c.kind(w).clone());
        let mut shape = Shape {
            params: Vec::with_capacity(l.params.len()),
            ret: None,
            is_async: l.is_async,
            is_short: false,
            is_wrong: false,
            sync_wanted: false,
        };
        let mut wanted = None;
        match expected {
            Some(Ty::Func {
                is_async,
                params,
                ret,
            }) => {
                shape.sync_wanted = !is_async;
                shape.ret = Some(ret).filter(|r| !matches!(self.c.kind(*r), Ty::Infer(_)));
                if params.len() == l.params.len() {
                    wanted = Some(params);
                } else {
                    shape.is_wrong = true;
                    self.wrong_count(l, &params, span);
                }
                if is_async && !l.is_async {
                    let mut body = &l.body;
                    while let ast::ExprKind::Paren(inner) = &body.kind {
                        body = inner;
                    }
                    shape.is_async = true;
                    shape.is_short = matches!(body.kind, ast::ExprKind::Call(_));
                    if !shape.is_short {
                        shape.is_wrong = true;
                        self.not_async(span);
                    }
                } else if !is_async && l.is_async {
                    shape.is_wrong = true;
                    let shown = want.map(|w| self.show(w)).unwrap_or_default();
                    let word = Span::new(span.file, span.start, self.start_of(l, span));
                    let diagnostic = Diagnostic::error(
                        "type.mismatch",
                        Span::new(span.file, span.start, span.start + 5),
                        format!("this lambda is `async`, and the type that is expected isn't: `{shown}`"),
                    );
                    self.report(if self.c.text(l.body.span).contains("await") {
                        diagnostic.note(ONLY_ASYNC)
                    } else {
                        diagnostic.fix(FixStatus::Likely, "remove `async`", word, "")
                    });
                }
            }
            Some(Ty::Error) => {
                shape.is_wrong = true;
            }
            Some(Ty::Infer(_)) | None => {}
            Some(_) => {
                shape.is_wrong = true;
                let shown = want.map(|w| self.show(w)).unwrap_or_default();
                let at = self.head_of(l, span);
                self.report(Diagnostic::error(
                    "type.mismatch",
                    at,
                    format!("this is a function, and a `{shown}` is expected"),
                ));
            }
        }
        for (i, param) in l.params.iter().enumerate() {
            let wanted = wanted.as_ref().map(|w| w[i]);
            let closed = wanted.filter(|w| !self.c.is_open(*w));
            let ty = match (&param.ty, closed) {
                (Some(written), closed) => {
                    let ty = self.written(written);
                    if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
                        self.c.no_value(written.span, ty, "a parameter");
                        shape.is_wrong = true;
                    }
                    if let Some(closed) = closed
                        && closed != ty
                        && !self.c.has_error(closed)
                        && !self.c.has_error(ty)
                    {
                        shape.is_wrong = true;
                        let shown = self.show(closed);
                        self.report(
                            Diagnostic::error(
                                "type.mismatch",
                                written.span,
                                format!("this parameter is a `{shown}` here"),
                            )
                            .fix(
                                FixStatus::Certain,
                                format!("write `{shown}`"),
                                written.span,
                                shown,
                            ),
                        );
                        closed
                    } else {
                        ty
                    }
                }
                (None, Some(closed)) => closed,
                (None, None) => {
                    if !shape.is_wrong {
                        self.unknown_param(param, wanted.is_some());
                    }
                    shape.is_wrong = true;
                    TypeTable::ERROR
                }
            };
            shape.params.push(ty);
        }
        shape
    }

    fn unknown_param(&mut self, param: &ast::Param, in_call: bool) {
        let name = param.name.name;
        let mut diagnostic = Diagnostic::error(
            "type.unknown",
            param.name.span,
            format!("nothing here says which type `{name}` has"),
        );
        diagnostic = diagnostic.note(if in_call {
            format!("nothing else in this call says it, so write it: `({name}: int) => …`")
        } else {
            format!("write it: `({name}: int) => …`")
        });
        self.report(diagnostic);
    }

    fn not_async(&mut self, span: Span) {
        self.report(
            Diagnostic::error(
                "type.mismatch",
                span,
                "an `async` function is expected here, and this lambda isn't one",
            )
            .fix(
                FixStatus::Likely,
                "make it `async`",
                span.at_start(),
                "async ",
            ),
        );
    }

    fn wrong_count(&mut self, l: &'a ast::Lambda, params: &[TyId], span: Span) {
        let wanted = params.len();
        let head = self.head_of(l, span);
        let given = l.params.len();
        let mut diagnostic = Diagnostic::error(
            "type.parameters",
            head,
            format!(
                "this lambda has {}, and the function that is expected here has {}",
                count_of(given, "parameter"),
                if wanted == 0 { "none".to_string() } else { wanted.to_string() }
            ),
        );
        if let [one] = params
            && let Ty::Tuple(parts) = self.c.kind(*one)
            && parts.len() == given
        {
            let names: Vec<&str> = l.params.iter().map(|p| p.name.name.as_str()).collect();
            let names = names.join(", ");
            let old = self.c.text(l.body.span);
            let start = format!("pair => {{ let ({names}) = pair");
            let body = match (&l.body.kind, old.strip_prefix('{')) {
                (ast::ExprKind::Block(_), Some(rest)) => format!("{start};{rest}"),
                _ => format!("{start}; return {old} }}"),
            };
            diagnostic = diagnostic
                .note(format!("it gets one tuple with {given} parts, and `let ({names}) = pair` takes it apart"))
                .fix(FixStatus::Certain, "take one tuple", span, body);
        } else if given < wanted {
            let mut names: Vec<&str> = l
                .params
                .iter()
                .map(|p| {
                    let end = p.ty.as_ref().map_or(p.name.span, |t| t.span);
                    self.c.text(p.name.span.to(end))
                })
                .collect();
            names.resize(wanted, "_");
            let new = match &names[..] {
                [one] if l.params.is_empty() => (*one).to_string(),
                _ => format!("({})", names.join(", ")),
            };
            let place = Span::new(span.file, self.start_of(l, span), head.end - 2);
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                "add `_` for what isn't used",
                place,
                format!("{new} "),
            );
        }
        self.report(diagnostic);
    }

    /// Checks the code of a lambda, in a function of its own.
    fn lambda_code(
        &mut self,
        l: &'a ast::Lambda,
        shape: &Shape,
        known: Want,
        span: Span,
    ) -> (Frame, Expr) {
        let facts = self.flow.fork();
        let ret = known.map_or(Ret::Open(Vec::new()), Ret::Known);
        self.enter(ret, shape.is_async);
        let frame = self.frame();
        frame.lambda = Some(span);
        frame.sync_wanted = shape.sync_wanted;
        frame.params = l.params.len() as u32;
        // It runs later, when states can have other values. Variables keep theirs.
        self.states_changed();
        let code = self.scoped(|b| {
            for (param, ty) in l.params.iter().zip(&shape.params) {
                if param.name.name == crate::syms::sym().underscore {
                    b.temporary(*ty, param.name.span);
                } else {
                    let (var, _) = b.declare(param.name, *ty, VarKind::LambdaParam);
                    // Nobody knows which one is too much.
                    b.vars[var].used = shape.is_wrong;
                }
            }
            b.scoped(|b| b.lambda_body(l, shape, known))
        });
        self.flow.back(facts);
        (self.leave(), code)
    }

    fn lambda_body(&mut self, l: &'a ast::Lambda, shape: &Shape, known: Want) -> Expr {
        let body = &l.body;
        if let ast::ExprKind::Block(block) = &body.kind {
            return match known {
                Some(ret) => self.function_block(block, ret, None),
                None => self.steps(block),
            };
        }
        if shape.is_short {
            return self.short_body(body, shape.ret, known);
        }
        match known {
            Some(TypeTable::VOID) => {
                let value = self.run(body);
                self.dropped(value)
            }
            Some(ty) => self.check(body, ty),
            None => {
                let value = self.expr(body, shape.ret);
                if value.ty == TypeTable::VOID { value } else { self.as_value(value, body) }
            }
        }
    }

    /// The body of `i => load(i)` where an `async` function is expected.
    fn short_body(&mut self, body: &'a ast::Expr, want: Want, known: Want) -> Expr {
        let outer = std::mem::replace(&mut self.task_ok, true);
        let value = self.expr(body, known.or(want));
        self.task_ok = outer;
        let result = match *self.c.kind(value.ty) {
            Ty::Task(result) => result,
            Ty::Error => return value,
            _ => {
                if let Some(span) = self.frame().lambda {
                    self.not_async(span);
                }
                return self.error(body.span);
            }
        };
        self.effect(EffectKind::Wait, body.span);
        let value = Expr::new(ExprKind::Await(Box::new(value)), result, body.span);
        match known {
            Some(TypeTable::VOID) => self.dropped(value),
            Some(ty) => self.convert(value, ty, body.span),
            None => value,
        }
    }

    // Results that nobody has said

    fn maybe_none(&mut self, ty: TyId, returns_none: bool) -> (TyId, bool) {
        if !returns_none || ty == TypeTable::ERROR || matches!(self.c.kind(ty), Ty::Optional(_)) {
            return (ty, false);
        }
        if ty == TypeTable::VOID {
            return (ty, false);
        }
        (self.c.optional(ty), true)
    }

    /// The type of what is returned, and whether the code has to be checked again now that it is known.
    fn result_of(
        &mut self,
        returned: &[Returned],
        returns_none: bool,
    ) -> (TyId, bool) {
        let fixed: Vec<Part> = returned
            .iter()
            .filter(|r| r.has_type && !r.is_flexible)
            .map(|r| r.part)
            .collect();
        let void = fixed.iter().find(|p| p.ty == TypeTable::VOID).copied();
        let value = fixed.iter().find(|p| p.ty != TypeTable::VOID).copied();
        if let (Some(void), Some(value)) = (void, value)
            && value.ty != TypeTable::ERROR
        {
            let shown = self.show(value.ty);
            self.report(
                Diagnostic::error(
                    "statement.return",
                    void.span,
                    format!("this returns nothing, and another `return` of this lambda gives a `{shown}`"),
                )
                .label(value.span, "here"),
            );
            return (TypeTable::ERROR, false);
        }
        let mut ty = self.join(&fixed);
        if ty == TypeTable::NEVER {
            let first = returned.iter().find(|r| r.has_type && r.is_flexible);
            if let Some(first) = first {
                ty = first.part.ty;
            } else if let Some(none) = returned.iter().find(|r| !r.has_type) {
                self.unknown_type(
                    none.part.span,
                    "the result of this lambda",
                    "`let f: (int) -> int? = …`",
                );
                return (TypeTable::ERROR, false);
            } else {
                ty = TypeTable::VOID;
            }
        }
        if ty == TypeTable::ERROR {
            return (ty, false);
        }
        if (returns_none || returned.iter().any(|r| r.can_be_none))
            && ty != TypeTable::VOID
            && !matches!(self.c.kind(ty), Ty::Optional(_))
        {
            ty = self.c.optional(ty);
        }
        let again = returned
            .iter()
            .any(|r| r.is_flexible || !r.has_type || !matches!(r.part.ty, t if t == ty || t == TypeTable::NEVER));
        (ty, again)
    }

    fn mark(&self) -> Mark {
        Mark {
            diagnostics: self.c.diagnostics.len(),
            references: self.c.index.references.len(),
            types: self.c.index.types.len(),
            definitions: self.c.index.definitions.len(),
            unused: self.c.pending_unused.len(),
            passed: self.c.passed.len(),
            proofs: self.c.pending_proofs.len(),
            unknown: self.unknown.clone(),
            needs_wrong: self.needs_wrong,
        }
    }

    /// Takes back everything that was found in a lambda. What was found elsewhere meanwhile, in constants that it mentions,
    /// stays.
    fn undo(&mut self, mark: Mark, span: Span, frame: &Frame) {
        fn keep<T>(all: &mut Vec<T>, from: usize, stays: impl Fn(&T) -> bool) {
            let new = all.split_off(from);
            all.extend(new.into_iter().filter(stays));
        }
        let inside = |s: Span| s.file == span.file && span.start <= s.start && s.end <= span.end;
        let c = &mut *self.c;
        keep(&mut c.diagnostics, mark.diagnostics, |d| !inside(d.span));
        keep(&mut c.index.references, mark.references, |(s, _)| !inside(*s));
        keep(&mut c.index.types, mark.types, |(s, _)| !inside(*s));
        keep(&mut c.pending_unused, mark.unused, |p| !inside(p.diagnostic.span));
        keep(&mut c.passed, mark.passed, |p| !inside(p.span));
        keep(&mut c.pending_proofs, mark.proofs, |p| !inside(p.value.span));
        let definitions = &mut c.index.definitions.raw;
        if definitions[mark.definitions..].iter().all(|d| inside(d.span)) {
            definitions.truncate(mark.definitions);
        }
        self.unknown = mark.unknown;
        self.needs_wrong = mark.needs_wrong;
        for func in &frame.closures {
            self.forget_closure(*func);
        }
    }

    /// Empties a function that nothing refers to.
    fn forget_closure(&mut self, id: FuncId) {
        let info = &mut self.c.funcs[id];
        info.effects.clear();
        info.uses.clear();
        let inner = std::mem::take(&mut info.closures);
        let span = self.c.program.funcs[id].span;
        let nothing = self.void(span);
        let func = &mut self.c.program.funcs[id];
        func.locals = IndexVec::new();
        func.captures = 0;
        func.params = 0;
        func.defaults.clear();
        func.ret = TypeTable::VOID;
        func.is_async = false;
        func.body = FuncBody::Expr(nothing);
        for id in inner {
            self.forget_closure(id);
        }
    }

    // Making functions

    /// The function value for code in a frame that was left.
    fn closure(
        &mut self,
        frame: Frame,
        mut code: Expr,
        ret: TyId,
        shape: &Shape,
        span: Span,
    ) -> Expr {
        let params = frame.params as usize;
        let captures = frame.captures.len();
        let count = frame.locals.len();
        let mut locals = frame.locals;
        if captures > 0 {
            // Copies of variables come first, then parameters, then the rest.
            let mut order: Vec<LocalId> = frame.captures.iter().map(|(_, l)| *l).collect();
            let copies: Set<LocalId> = order.iter().copied().collect();
            order.extend((0..count as u32).map(LocalId).filter(|l| !copies.contains(l)));
            let mut new = vec![LocalId(0); count];
            for (i, old) in order.iter().enumerate() {
                new[old.0 as usize] = LocalId(i as u32);
            }
            locals.raw = order.iter().map(|old| locals[*old].clone()).collect();
            Renumber(&new).expr(&mut code);
        }
        let outer = self.frames.len() - 1;
        let values = frame.captures.iter().map(|(var, _)| {
            let ty = self.vars[*var].ty;
            let local = self.local_in(*var, outer);
            Expr::new(ExprKind::Local(local), ty, span)
        });
        let values: Vec<Expr> = values.collect();
        let id = self.new_closure(span);
        let func = &mut self.c.program.funcs[id];
        func.locals = locals;
        func.captures = captures as u32;
        func.params = params as u32;
        func.defaults = vec![None; params];
        func.ret = ret;
        func.is_async = shape.is_async;
        func.body = FuncBody::Expr(code);
        let info = &mut self.c.funcs[id];
        info.effects = frame.effects;
        info.uses = frame.uses;
        info.closures = frame.closures;
        let ty = self.c.ty(Ty::Func {
            is_async: shape.is_async,
            params: shape.params.clone(),
            ret,
        });
        Expr::new(ExprKind::Closure(id, values), ty, span)
    }

    /// Makes room for a function that is made in the code around it.
    fn new_closure(&mut self, span: Span) -> FuncId {
        let outer = self.func.map(|f| self.c.program.funcs[f].name);
        let name = match outer {
            Some(outer) => Symbol::new(&format!("{outer}.lambda")),
            None => Symbol::new("lambda"),
        };
        let info = FuncInfo::made(self.env.module, Owner::Made, self.scope.names.clone());
        let id = self.c.new_func(name, span, info);
        let func = &mut self.c.program.funcs[id];
        func.generics = self.env.generics.to_vec();
        func.owner = self.instance.as_ref().map(|i| i.owner);
        let frame = self.frame();
        frame.closures.push(id);
        frame.uses.push((Mention::Func(id), span));
        id
    }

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
            Named::Trait { of, method, on, .. } => {
                (self.c.program.traits[*of].methods[*method as usize], Some(*on))
            }
            Named::Service(id, method) => {
                (self.c.program.services[*id].methods[*method as usize], None)
            }
        };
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
                    self.report(
                        Diagnostic::error(
                            "generic.bound",
                            span,
                            format!(
                                "`{}` needs a type with the trait `{wanted}` for `{}`, and `{shown}` doesn't have it",
                                sig.name, param.name
                            ),
                        )
                        .note(self.c.how_to_get(arg, *of)),
                    );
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
            ret = wanted.filter(|r| !self.c.is_open(*r)).unwrap_or(TypeTable::VOID);
        }
        if self.c.has_error(ret) || params.iter().any(|p| self.c.has_error(*p)) {
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Func {
            is_async: sig.is_async,
            params: params.clone(),
            ret,
        });
        if passing.is_some_and(|p| p.must_be_pure) || !sig.is_async && ret != TypeTable::VOID {
            self.c.passed.push(Passed {
                func,
                span,
                directly_to: None,
            });
        }
        let has_code = match self.c.funcs[func].source {
            crate::decl::Source::Func(ast) => ast.body.is_some(),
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

    /// A function that calls something which can't be a value by itself.
    fn wrapper(&mut self, call: Wrapped, this: Option<Box<Expr>>, ty: TyId, span: Span) -> Expr {
        // What it takes along: the object, and values of contexts.
        let mut kept: Vec<Expr> = this.map(|t| *t).into_iter().collect();
        let of_self = kept.len();
        self.add_contexts(call.func, &mut kept, span);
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
        values.extend(captured);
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
        let info = &mut self.c.funcs[id];
        info.uses.push((Mention::Func(call.func), span));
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
                if is_json && !self.c.has(call.type_args[0], Structural::Codable, &self.env) {
                    let shown = self.show(call.type_args[0]);
                    self.report(Diagnostic::error(
                        "generic.bound",
                        span,
                        format!("a `{shown}` can't be turned into JSON, because it isn't `Codable`"),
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

/// Gives locals their new numbers.
struct Renumber<'n>(&'n [LocalId]);

impl VisitorMut for Renumber<'_> {
    fn local(&mut self, id: &mut LocalId) {
        *id = self.0[id.0 as usize];
    }
}
