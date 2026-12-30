//! Lambdas, and functions that are used as values.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::{
    BlockId, Cell, CellKind, Expr, ExprKind, FuncBody, FuncId, LocalId, Stmt, StmtKind, Ty, TyId,
    TypeTable, ViewKind,
};
use mosaic_syntax::ast;

use super::instance::Waits;
use super::view::Holds;
use super::{Body, Brings, Frame, Part, Ret, Returned, VarKind, Want};
use crate::checker::Mention;
use crate::comps::CellInfo;
use crate::decl::{Def, FuncInfo, Owner, TypeDef};
use crate::effects::{EffectKind, Passed};
use crate::hash::Set;
use crate::text::count_of;

/// Why a lambda can't wait in some places.
pub(super) const ONLY_ASYNC: &str = "only a function that takes an `async` one waits for it, as `map_async` does for the items of a list";

/// What the place of a lambda says about it.
struct Shape {
    params: Vec<TyId>,
    /// `(i, name) => …` where a function of one tuple is expected: the types of its parts. There is one parameter then.
    parts: Option<Vec<TyId>>,
    /// The result, if it is known.
    ret: Want,
    is_async: bool,
    /// `i => load(i)` for `async i => await load(i)`
    is_short: bool,
    /// Something about it was reported.
    is_wrong: bool,
    /// A function that isn't `async` is expected.
    sync_wanted: bool,
    /// It runs in the background.
    is_work: bool,
}

impl<'a> Body<'_, 'a> {
    /// `x => e`. `want` is the type that is expected, which can have unknowns.
    pub(super) fn lambda(&mut self, l: &'a ast::Lambda, span: Span, want: Want) -> Expr {
        self.attempts.enter(span);
        let value = self.lambda_value(l, span, want);
        self.attempts.leave();
        value
    }

    fn lambda_value(&mut self, l: &'a ast::Lambda, span: Span, want: Want) -> Expr {
        let passing = self.passing.take();
        let mut shape = self.shape_of(l, span, want);
        shape.is_work = passing.is_some_and(|p| p.is_work);
        let block = match &l.body.kind {
            ast::ExprKind::Block(block) => Some(block),
            _ => None,
        };
        let is_known = shape.ret.is_some_and(|ret| !self.c.is_open(ret));
        let mark = self.mark();
        let known = if is_known { shape.ret } else { None };
        let (mut frame, mut code) = self.lambda_code(l, &shape, known, span);
        let ret = match known {
            Some(ret) => ret,
            None => {
                let end = code.ty == TypeTable::VOID;
                let (found, again) = match (block, std::mem::replace(&mut frame.ret, Ret::Nothing))
                {
                    (Some(_), Ret::Open(returned)) => self.result_of(&returned, frame.returns_none),
                    _ => {
                        let is_never = code.ty == TypeTable::NEVER;
                        let ty = if is_never { TypeTable::VOID } else { code.ty };
                        self.maybe_none(ty, frame.returns_none)
                    }
                };
                let wants_some = shape
                    .ret
                    .is_some_and(|ret| matches!(self.c.kind(ret), Ty::Optional(_)));
                let (found, again) = if wants_some && self.can_be_some(found) {
                    // `x => x` for a `(T) -> K?`
                    let whole = self.c.optional(found);
                    if block.is_none() {
                        code = self.convert(code, whole, l.body.span);
                    }
                    (whole, block.is_some())
                } else {
                    (found, again)
                };
                if again && self.attempts.can_repeat(span) {
                    self.undo(mark, span, &frame.closures);
                    (frame, code) = self.lambda_code(l, &shape, Some(found), span);
                } else if again {
                    self.unknown_type(
                        span,
                        "the result of this lambda has",
                        "`let f: (int) -> int = …`",
                    );
                    return self.error(span);
                } else if let Some(block) = block
                    && end
                {
                    code = self.block_ends(block, code, found, None);
                }
                found
            }
        };
        if shape.parts.is_some() {
            code = taken_apart(l, &frame, code);
        }
        let is_wrong = shape.is_wrong
            || frame.is_wrong
            || ret == TypeTable::ERROR
            || shape.params.iter().any(|p| self.c.has_error(*p));
        let value = self.closure(frame, code, ret, &shape, span);
        if is_wrong {
            return self.error(span);
        }
        if !self.c.is_action(value.ty)
            && !passing.is_some_and(|p| p.must_be_pure)
            && let ExprKind::Closure(func, _) = &value.kind
        {
            let at = if block.is_some() {
                self.head_of(l, span)
            } else {
                span
            };
            self.c.passed.push(Passed {
                func: *func,
                span: at,
                whole: span,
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
            parts: None,
            ret: None,
            is_async: l.is_async,
            is_short: false,
            is_wrong: false,
            sync_wanted: false,
            is_work: false,
        };
        let mut wanted = None;
        let mut is_apart = false;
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
                } else if let Some(parts) = self.parts_for(l, &params) {
                    wanted = Some(parts);
                    is_apart = true;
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
                        format!(
                            "this lambda is `async`, and the type that is expected isn't: `{shown}`"
                        ),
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
            self.c.no_lending(param, "a lambda");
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
                                FixStatus::Likely,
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
                    if !shape.is_wrong && !self.quiet_implied {
                        self.unknown_param(l, param, wanted.is_some());
                    }
                    shape.is_wrong = true;
                    TypeTable::ERROR
                }
            };
            shape.params.push(ty);
        }
        if is_apart {
            let whole = self.c.ty(Ty::Tuple(shape.params.clone()));
            shape.parts = Some(std::mem::replace(&mut shape.params, vec![whole]));
        }
        shape
    }

    /// The parts of the one tuple that a lambda gets, if it has a parameter for each of them.
    fn parts_for(&self, l: &ast::Lambda, params: &[TyId]) -> Option<Vec<TyId>> {
        let [one] = params else {
            return None;
        };
        match self.c.kind(*one) {
            Ty::Tuple(parts) if parts.len() == l.params.len() => Some(parts.clone()),
            _ => None,
        }
    }

    fn unknown_param(&mut self, l: &ast::Lambda, param: &ast::Param, in_call: bool) {
        let name = param.name.name;
        let mut diagnostic = Diagnostic::error(
            "type.unknown",
            param.name.span,
            format!("nothing here says which type `{name}` has"),
        );
        if let Some(meant) = self.type_with_what_is_read(l, name) {
            let mut edits = Vec::new();
            for param in l.params.iter().filter(|param| param.ty.is_none()) {
                let name = param.name.name;
                let Some(meant) = self.type_with_what_is_read(l, name) else {
                    edits.clear();
                    break;
                };
                let after = &self.c.project.sources.file(param.name.span.file).text
                    [param.name.span.end as usize..];
                edits.push(Edit {
                    span: param.name.span,
                    // `p => …` has no parentheses.
                    text: match after.trim_start().starts_with("=>") {
                        true => format!("({name}: {meant})"),
                        false => format!("{name}: {meant}"),
                    },
                });
            }
            diagnostic = diagnostic.note(format!(
                "`{meant}` has everything that is read from it here"
            ));
            if !edits.is_empty() {
                let new: Vec<&str> = edits.iter().map(|edit| &edit.text[..]).collect();
                let title = format!("write `{}`", new.join(", "));
                diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
            }
            self.report(diagnostic);
            return;
        }
        diagnostic = diagnostic.note(if in_call {
            format!("nothing else in this call says it, so write it: `({name}: int) => …`")
        } else {
            format!("write it: `({name}: int) => …`")
        });
        self.report(diagnostic);
    }

    /// The only struct that the module knows and that has all fields that a lambda reads from its parameter.
    fn type_with_what_is_read(&mut self, l: &ast::Lambda, param: Symbol) -> Option<Symbol> {
        let text = self.c.text(l.body.span);
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let mut read = Vec::new();
        for (at, found) in text.match_indices(param.as_str()) {
            let after = text[at + found.len()..].strip_prefix('.');
            let Some(after) = after.filter(|_| !text[..at].ends_with(|c| is_word(c) || c == '.'))
            else {
                continue;
            };
            let end = after.find(|c| !is_word(c)).unwrap_or(after.len());
            // What a function gives isn't looked up.
            if end > 0 && !after[end..].starts_with('(') {
                read.push(Symbol::new(&after[..end]));
            }
        }
        if read.is_empty() {
            return None;
        }
        let names = self.c.modules[self.env.module].names.iter();
        let structs = names.filter_map(|(name, entry)| match entry.def {
            Def::Type(TypeDef::Struct(id)) => Some((*name, id)),
            _ => None,
        });
        let structs: Vec<_> = structs.collect();
        let mut fits = structs.into_iter().filter(|(_, id)| {
            let sig = self.c.struct_sig(*id);
            sig.generics.is_empty()
                && read
                    .iter()
                    .all(|name| sig.params.iter().any(|field| field.name == *name))
        });
        match (fits.next(), fits.next()) {
            (Some((name, _)), None) => Some(name),
            _ => None,
        }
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
                if wanted == 0 {
                    "none".to_string()
                } else {
                    wanted.to_string()
                }
            ),
        );
        if let [one] = params
            && let Ty::Tuple(parts) = self.c.kind(*one)
        {
            let parts = parts.len();
            diagnostic = diagnostic.note(format!(
                "it gets one tuple with {parts} parts, and {parts} parameters take it apart"
            ));
        } else if given == 2 && wanted == 1 {
            diagnostic = self.sorted_by_two(diagnostic, l, span);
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
            // Of several, another one may be meant than the first.
            let status = if given == 0 {
                FixStatus::Certain
            } else {
                FixStatus::Likely
            };
            diagnostic = diagnostic.fix(
                status,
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
        frame.is_work = shape.is_work;
        frame.params = shape.params.len() as u32;
        self.begins_later();
        let code = self.scoped(|b| {
            if shape.parts.is_some() {
                b.temporary(shape.params[0], span);
            }
            let types = shape.parts.as_ref().unwrap_or(&shape.params);
            for (param, ty) in l.params.iter().zip(types) {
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

    /// Code that waits, as an `async` function without parameters. `handler` says what the handler gets that it belongs to.
    pub(super) fn waiting_code(&mut self, block: &'a ast::Block, handler: Brings) -> Expr {
        let shape = Shape {
            params: Vec::new(),
            parts: None,
            ret: Some(TypeTable::VOID),
            is_async: true,
            is_short: false,
            is_wrong: false,
            sync_wanted: false,
            is_work: false,
        };
        let facts = self.flow.fork();
        self.enter(Ret::Known(TypeTable::VOID), true);
        let frame = self.frame();
        frame.lambda = Some(block.span);
        frame.handler = Some(handler);
        frame.must_wait = Waits::of(block).waits;
        self.begins_later();
        let code = self.steps(block);
        self.flow.back(facts);
        let frame = self.leave();
        self.closure(frame, code, TypeTable::VOID, &shape, block.span)
    }

    fn lambda_body(&mut self, l: &'a ast::Lambda, shape: &Shape, known: Want) -> Expr {
        self.note_lambda(l);
        let body = &l.body;
        if let ast::ExprKind::Block(block) = &body.kind {
            return match known.map(|ret| (ret, ViewKind::of(ret))) {
                Some((_, Some(kind))) => {
                    let holds = Holds::of(kind);
                    self.view_value(block.span, holds, |b, out| b.views(block, out))
                }
                Some((ret, None)) => self.function_block(block, ret, None),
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
                if value.ty == TypeTable::VOID {
                    value
                } else {
                    self.as_value(value, body)
                }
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

    /// Whether a value of this type becomes one of an optional where that is expected.
    fn can_be_some(&self, ty: TyId) -> bool {
        !matches!(ty, TypeTable::ERROR | TypeTable::VOID | TypeTable::NEVER)
            && !matches!(self.c.kind(ty), Ty::Optional(_))
    }

    fn maybe_none(&mut self, ty: TyId, returns_none: Option<Span>) -> (TyId, bool) {
        let Some(mark) = returns_none else {
            return (ty, false);
        };
        if ty == TypeTable::ERROR || matches!(self.c.kind(ty), Ty::Optional(_)) {
            return (ty, false);
        }
        if ty == TypeTable::VOID {
            self.nothing_to_leave_with(mark);
            return (ty, false);
        }
        (self.c.optional(ty), true)
    }

    /// The type of what is returned, and whether the code has to be checked again now that it is known.
    fn result_of(&mut self, returned: &[Returned], returns_none: Option<Span>) -> (TyId, bool) {
        let parts = |is_wanted: fn(&Returned) -> bool| -> Vec<Part> {
            let fixed = returned.iter().filter(|r| r.has_type && !r.is_flexible);
            fixed.filter(|r| is_wanted(r)).map(|r| r.part).collect()
        };
        let mut fixed = parts(|r| !r.is_float_literal);
        if !self.is_all_float32(&fixed) {
            fixed = parts(|_| true);
        }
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
                    "the result of this lambda has",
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
        if let Some(mark) = returns_none
            && ty == TypeTable::VOID
        {
            self.nothing_to_leave_with(mark);
        } else if (returns_none.is_some() || returned.iter().any(|r| r.can_be_none))
            && ty != TypeTable::VOID
            && !matches!(self.c.kind(ty), Ty::Optional(_))
        {
            ty = self.c.optional(ty);
        }
        let again = returned.iter().any(|r| {
            r.is_flexible
                || !r.has_type
                || !matches!(r.part.ty, t if t == ty || t == TypeTable::NEVER)
        });
        (ty, again)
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
        // Without parameters a block is a view, and no function that gives one.
        if captures == 0
            && params > 0
            && ViewKind::of(ret).is_some()
            && !shape.is_async
            && let Some(block) = self.only_views(&frame, &code)
        {
            let ty = self.c.ty(Ty::Func {
                is_async: false,
                params: shape.params.clone(),
                ret,
            });
            return Expr::new(ExprKind::ViewBlock(block), ty, span);
        }
        let count = frame.locals.len();
        let mut locals = frame.locals;
        if captures > 0 {
            // Copies of variables come first, then parameters, then the rest.
            let mut order: Vec<LocalId> = frame.captures.iter().map(|(_, l)| *l).collect();
            let copies: Set<LocalId> = order.iter().copied().collect();
            order.extend(
                (0..count as u32)
                    .map(LocalId)
                    .filter(|l| !copies.contains(l)),
            );
            let mut new = vec![LocalId(0); count];
            for (i, old) in order.iter().enumerate() {
                new[old.0 as usize] = LocalId(i as u32);
            }
            locals.raw = order.iter().map(|old| locals[*old].clone()).collect();
            Renumber(&new).expr(&mut code);
        }
        let outer = self.frames.len() - 1;
        let copies = frame.captures.iter();
        let values: Vec<Expr> = copies.map(|(v, _)| self.copied(*v, outer, span)).collect();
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

    /// For a lambda that only gives views: their block, which gets the parameters of the lambda.
    fn only_views(&mut self, frame: &Frame, code: &Expr) -> Option<BlockId> {
        let (comp, _) = self.inside?;
        let none = Vec::new();
        let (block, args) = match &code.kind {
            ExprKind::ViewBlock(block) => (*block, &none),
            ExprKind::CallValue(callee, args) => match callee.kind {
                ExprKind::ViewBlock(block) => (block, args),
                _ => return None,
            },
            _ => return None,
        };
        let args = args.iter().map(|arg| match arg.kind {
            ExprKind::Local(local) if local.0 < frame.params => Some(local),
            _ => None,
        });
        let args: Vec<LocalId> = args.collect::<Option<_>>()?;
        let known = std::mem::take(&mut self.c.program.comps[comp].blocks[block].params);
        let params = (0..frame.params).map(LocalId).map(|param| {
            if let Some(at) = args.iter().position(|arg| *arg == param) {
                return known[at];
            }
            let local = &frame.locals[param];
            let cell = Cell {
                name: local.name,
                ty: local.ty,
                kind: CellKind::SlotParam,
                block: Some(block),
                span: local.span,
            };
            self.c.new_cell(comp, cell, CellInfo::done(self.env.module))
        });
        let params = params.collect();
        self.c.program.comps[comp].blocks[block].params = params;
        Some(block)
    }

    /// Makes room for a function that is made in the code around it.
    pub(super) fn new_closure(&mut self, span: Span) -> FuncId {
        let outer = self.func.map(|f| self.c.program.funcs[f].name);
        let name = match outer {
            Some(outer) => Symbol::new(&format!("{outer}.lambda")),
            None => Symbol::new("lambda"),
        };
        let info = FuncInfo::made(self.env.module, Owner::Made, self.scope.names.clone());
        let id = self.c.new_func(name, span, info);
        let func = &mut self.c.program.funcs[id];
        func.generics = self.env.generics.to_vec();
        func.owner = self.inside;
        let frame = self.frame();
        frame.closures.push(id);
        frame.uses.push((Mention::Func(id), span));
        id
    }
}

/// The code of a lambda that gets one tuple, with its parts in the variables that come after it.
fn taken_apart(l: &ast::Lambda, frame: &Frame, code: Expr) -> Expr {
    let (whole, span) = (&frame.locals[LocalId(0)], code.span);
    let mut stmts = Vec::with_capacity(l.params.len() + 1);
    for (i, param) in l.params.iter().enumerate() {
        if param.name.name == crate::syms::sym().underscore {
            continue;
        }
        let part = LocalId(i as u32 + 1);
        let at = param.name.span;
        let tuple = Expr::new(ExprKind::Local(LocalId(0)), whole.ty, at);
        let kind = ExprKind::Field(Box::new(tuple), i as u32);
        let value = Expr::new(kind, frame.locals[part].ty, at);
        stmts.push(Stmt {
            kind: StmtKind::Let(part, value),
            span: at,
        });
    }
    let ty = code.ty;
    let value = if ty == TypeTable::VOID {
        stmts.push(Stmt {
            kind: StmtKind::Expr(code),
            span,
        });
        None
    } else {
        Some(Box::new(code))
    };
    Expr::new(ExprKind::Block(stmts, value), ty, span)
}

/// Gives locals their new numbers.
struct Renumber<'n>(&'n [LocalId]);

impl VisitorMut for Renumber<'_> {
    fn local(&mut self, id: &mut LocalId) {
        *id = self.0[id.0 as usize];
    }
}
