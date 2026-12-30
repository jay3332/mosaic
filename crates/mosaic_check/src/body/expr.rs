//! Expressions, except for those with a file of their own.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Dim, Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, NumberValue, Unit};
use mosaic_syntax::lexer::whole_bytes;

use super::assigned::Assigned;
use super::control::last_value;
use super::flexible::{is_flexible, is_float_literal, is_int_arithmetic};
use super::ops::is_test;
use super::order::Parts;
use super::{Body, Part, Want};
use crate::comps::CodeRole;
use crate::decl::Def;
use crate::text::is_inside;

impl<'a> Body<'_, 'a> {
    /// An expression whose value is used. `want` is the type that its place expects; the result can still have another
    /// one.
    pub(crate) fn value(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        let outer = std::mem::replace(&mut self.task_ok, false);
        let value = self.expr(e, want);
        self.task_ok = outer;
        if let Ty::Task(_) = self.c.kind(value.ty)
            && self.takes_work(want)
        {
            return self.started_too_early(&value, e);
        }
        self.as_value(value, e)
    }

    /// Whether a place expects an `async` function without parameters.
    fn takes_work(&self, want: Want) -> bool {
        let want = want.map(|ty| self.c.kind(self.c.below_optionals(ty)));
        matches!(want, Some(Ty::Func { is_async: true, params, .. }) if params.is_empty())
    }

    /// `within(5s, load(1))`: the call has started its task before the function could.
    fn started_too_early(&mut self, value: &Expr, e: &'a ast::Expr) -> Expr {
        let diagnostic = Diagnostic::error(
            "async.task_value",
            e.span,
            "a function is expected that starts the work, and this has started already",
        );
        self.report(if let ExprKind::Local(_) = value.kind {
            diagnostic
                .note("this task goes on, whatever happens to the one that waits for it")
                .fix(
                    FixStatus::Likely,
                    "wait for it in a function",
                    e.span.at_start(),
                    "async () => await ",
                )
        } else {
            diagnostic.fix(
                FixStatus::Certain,
                "write the call as a function",
                e.span.at_start(),
                "() => ",
            )
        });
        self.error(e.span)
    }

    /// Reports an `if` without `else` whose value is needed.
    pub(super) fn missing_else(&mut self, e: &ast::Expr) -> Expr {
        // Its value was dropped, or has no type, only because of this.
        let follows = |d: &Diagnostic| {
            matches!(d.code, "statement.unused" | "type.unknown") && is_inside(d.span, e.span)
        };
        self.c.diagnostics.retain(|d| !follows(d));
        self.c.pending_unused.retain(|p| !follows(&p.diagnostic));
        let diagnostic = Diagnostic::error(
            "type.missing_else",
            e.span,
            "without `else`, this `if` has no value when its condition is false",
        );
        self.report(if self.may_show_nothing(e) {
            let edits = vec![
                Edit {
                    span: e.span.at_start(),
                    text: "run(() => { ".into(),
                },
                Edit {
                    span: e.span.at_end(),
                    text: " })".into(),
                },
            ];
            diagnostic
                .note("a function that shows views needs no `else`")
                .fix_edits(FixStatus::Likely, "show nothing then", edits)
        } else {
            diagnostic.note("add `else { … }` with the value for that case")
        });
        self.error(e.span)
    }

    /// Whether an `if` gives a component, so that it can show nothing.
    fn may_show_nothing(&self, e: &ast::Expr) -> bool {
        let ast::ExprKind::If(choice) = &e.kind else {
            return false;
        };
        let Some(ast::ExprKind::Call(call)) = last_value(&choice.then).map(|e| &e.kind) else {
            return false;
        };
        let ast::ExprKind::Name(name) = call.callee.kind else {
            return false;
        };
        let module = self.env.module;
        let own = self.c.modules[module].names.get(&name);
        let found = own.or_else(|| self.c.known_in(module).get(&name));
        found.is_some_and(|entry| match entry.def {
            Def::Other(id) => self.c.others[id].is_view(),
            _ => false,
        })
    }

    /// Makes sure that something has a value.
    pub(super) fn as_value(&mut self, value: Expr, e: &'a ast::Expr) -> Expr {
        match *self.c.kind(value.ty) {
            Ty::Void => {
                if lacks_else(e) {
                    return self.missing_else(e);
                }
                let message = match &e.kind {
                    ast::ExprKind::Call(call) => {
                        format!("`{}` doesn't give a value", self.shorten(call.callee.span))
                    }
                    _ => "this has no value".to_string(),
                };
                self.report(Diagnostic::error("type.void", e.span, message));
                self.error(e.span)
            }
            Ty::Task(_) if let Some(whole) = self.async_computed() => self.more_than_a_call(whole),
            Ty::Task(result) => {
                let diagnostic = Diagnostic::error(
                    "async.task_value",
                    e.span,
                    "a task can only be named, awaited or left alone, not used as a value",
                );
                let diagnostic = match called_by_name(e) {
                    Some(name) => self.with_hidden(diagnostic, name),
                    None => diagnostic,
                };
                let diagnostic = if !diagnostic.notes.is_empty() {
                    // With `await`, a function that hides another one often calls itself for ever.
                    diagnostic
                } else if self.could_wait() {
                    self.with_await(diagnostic, e, result)
                } else if let Some(edit) = self.to_async_computed(e.span) {
                    let title = "load it with `async computed`";
                    diagnostic.fix_edits(FixStatus::Likely, title, vec![edit])
                } else if self.frames.last().is_some_and(|f| f.handler.is_some()) {
                    diagnostic.note(format!(
                        "its result, a `{}`, is there after `await`, and this handler can't wait; an `async` function that it calls can",
                        self.show(result)
                    ))
                } else {
                    diagnostic.note(format!(
                        "its result, a `{}`, is there after `await`, which `async` functions and handlers can do",
                        self.show(result)
                    ))
                };
                self.report(diagnostic);
                self.error(e.span)
            }
            _ => value,
        }
    }

    /// What makes a `computed` or `state` without a type an `async computed`, if an expression is all of its value.
    pub(super) fn to_async_computed(&self, value: Span) -> Option<Edit> {
        let (word, left, new) = match self.role {
            Some(CodeRole::Computed) => ("computed ", 0, "async "),
            Some(CodeRole::State) => ("state ", "state".len(), "async computed"),
            _ => return None,
        };
        if self.frames.len() > 1 {
            return None;
        }
        let text = &self.c.project.sources.file(value.file).text;
        let start = text[..value.start as usize].rfind(word)?;
        let between = &text[start + word.len()..value.start as usize];
        let name = between.trim_end().strip_suffix('=')?.trim();
        let is_name = name.chars().all(|c| c.is_alphanumeric() || c == '_');
        let after = text[value.end as usize..].trim_start_matches(' ');
        let is_all = after.is_empty() || after.starts_with(['\n', '\r', ';', '}', '/']);
        (is_name && !name.is_empty() && is_all).then(|| Edit {
            span: Span::new(value.file, start as u32, (start + left) as u32),
            text: new.into(),
        })
    }

    /// The text of a place, if it is short.
    pub(super) fn shorten(&self, span: Span) -> String {
        let text = self.c.text(span);
        let line = text.lines().next().unwrap_or("");
        if line.len() == text.len() && line.chars().count() <= 40 {
            return line.to_string();
        }
        let start: String = line.chars().take(30).collect();
        format!("{start}…")
    }

    /// An expression that must have a type, after conversion.
    pub(crate) fn check(&mut self, e: &'a ast::Expr, ty: TyId) -> Expr {
        let value = self.value(e, Some(ty));
        self.convert(value, ty, e.span)
    }

    /// Any expression. The result can have the type `void`, or that of a task where [`Body::task_ok`] says so.
    pub(super) fn expr(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        let passing = self.passing.take();
        // Something around it was reported, so nobody needs to hear that its type isn't known.
        let outer_quiet = self.quiet_implied;
        self.quiet_implied |= want == Some(TypeTable::ERROR);
        let want = want.filter(|w| *w != TypeTable::ERROR);
        let implied = std::mem::replace(&mut self.implied, want);
        let value = match &e.kind {
            ast::ExprKind::Member { .. } | ast::ExprKind::Call(_) | ast::ExprKind::Index(..) => {
                self.passing = passing;
                self.chain(e, want)
            }
            ast::ExprKind::Name(_)
            | ast::ExprKind::Implied(_)
            | ast::ExprKind::Lambda(_)
            | ast::ExprKind::Paren(_) => {
                self.passing = passing;
                self.kind(e, want)
            }
            _ => self.kind(e, want),
        };
        self.c.report_too_large(e.span);
        self.passing = None;
        self.implied = implied;
        self.quiet_implied = outer_quiet;
        self.c.index.types.push((e.span, value.ty));
        value
    }

    /// The left side of a `.`, `( )` or `[ ]`, which belongs to the same chain.
    pub(super) fn object(&mut self, e: &'a ast::Expr) -> Expr {
        let outer = std::mem::replace(&mut self.task_ok, false);
        let value = match &e.kind {
            ast::ExprKind::Member { .. } | ast::ExprKind::Call(_) | ast::ExprKind::Index(..) => {
                self.link(e, None)
            }
            ast::ExprKind::Implied(_) => self.kind(e, self.implied),
            _ => {
                self.task_ok = outer;
                return self.value(e, None);
            }
        };
        self.task_ok = outer;
        self.c.report_too_large(e.span);
        self.c.index.types.push((e.span, value.ty));
        self.as_value(value, e)
    }

    /// The expected type if nothing in it is unknown.
    fn closed(&mut self, want: Want) -> Want {
        want.filter(|w| !self.c.is_open(*w))
    }

    fn kind(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        use ast::ExprKind as K;
        let span = e.span;
        let constant = |c, ty| Expr::new(ExprKind::Const(c), ty, span);
        match &e.kind {
            K::Error => self.error(span),
            K::Number(number) => self.number(number, span, false, span, want),
            K::Bool(b) => constant(Const::Bool(*b), TypeTable::BOOL),
            K::Char(c) => constant(Const::Char(*c), TypeTable::CHAR),
            K::Color(c) => constant(Const::Color(*c), TypeTable::COLOR),
            K::None => {
                let want = self.closed(want);
                self.none(span, want)
            }
            K::Str(parts) => self.string(parts, span),
            K::Raw(text) if matches!(text.kind, K::Str(_)) => {
                self.c.notes.raw(text);
                self.expr(text, want)
            }
            K::Name(name) => {
                let name = Ident { name: *name, span };
                let target = self.named(name);
                self.use_target(target, want, span)
            }
            K::SelfValue => self.self_value(span),
            K::Implied(name) => {
                let target = self.implied(*name, want);
                self.use_target(target, want, span)
            }
            K::Paren(inner) => self.expr_in_parens(inner, want),
            K::List(items) => self.list(items, span, want),
            K::Map(entries) => self.map(entries, span, want),
            K::Tuple(parts) => self.tuple(parts, span, want),
            K::Unary(op, operand) => self.unary(*op, operand, span, want),
            K::Binary(op, a, b) => {
                if is_test(*op) {
                    self.not_first(a, span);
                }
                self.binary(*op, a, b, span, want)
            }
            K::Range {
                exclusive,
                start,
                end,
            } => self.range_list(*exclusive, start, end, span, want),
            K::Is(value, pattern) => {
                self.not_first(value, span);
                self.is(value, pattern, span)
            }
            K::Member { .. } | K::Call(_) | K::Index(..) => self.link(e, want),
            K::Try(value) => self.try_(value, span),
            K::Await(value) => self.await_(value, span, want),
            K::Spawn(value) => self.spawn(value, span),
            K::Lambda(lambda) => {
                let want = want.map(|w| self.c.below_optionals(w));
                self.lambda(lambda, span, want)
            }
            K::If(i) => {
                let want = self.closed(want);
                self.if_value(i, span, want)
            }
            K::Match(m) => {
                let want = self.closed(want);
                self.match_value(m, span, want)
            }
            K::Block(block) => {
                let want = self.closed(want);
                self.block_value(block, want)
            }
            K::Views(block) => self.braces_as_argument(block, want),
            K::Quantifier(q) => self.quantifier(q, span),
            K::Render(render) => self.render(render, span),
            K::Raw(inner) => {
                self.c.notes.raw(inner);
                self.raw_belongs(e, inner);
                self.expr(inner, want)
            }
        }
    }

    /// Parentheses change nothing, except that `(await f())` can be a value and the one who waits doesn't see them.
    fn expr_in_parens(&mut self, inner: &'a ast::Expr, want: Want) -> Expr {
        self.expr(inner, want)
    }

    fn self_value(&mut self, span: Span) -> Expr {
        if self.whole_kernel(span) {
            return self.error(span);
        }
        if let Some(var) = self.self_var {
            if self.default_of.is_some() {
                self.default_uses(Ident {
                    name: crate::syms::sym().self_,
                    span,
                });
                return self.error(span);
            }
            return self.read(var, span);
        }
        if let Some(whole) = self.whole_component(span) {
            return whole;
        }
        if let Some(comp) = self.comp() {
            let name = self.c.comps[comp].name;
            self.report(Diagnostic::error(
                "component.self",
                span,
                format!(
                    "`self` stands for the instance of `{name}` and isn't a value; use its members, as in `self.name`",
                ),
            ));
            return self.error(span);
        }
        if self.default_of.is_some() {
            self.default_uses(Ident {
                name: crate::syms::sym().self_,
                span,
            });
            return self.error(span);
        }
        if self.is_first_unknown(crate::syms::sym().self_) {
            let message = if self.scope.this.is_some() {
                "there is no `self` here: static functions and constants belong to the type, not to a value"
            } else {
                "there is no `self` here, because this isn't part of a type"
            };
            self.report(Diagnostic::error("name.self", span, message));
        }
        self.error(span)
    }

    // Literals

    /// A number with its sign, for the type that is expected. Without the sign it stands at `at`.
    pub(super) fn number(
        &mut self,
        number: &ast::Number,
        at: Span,
        negative: bool,
        span: Span,
        want: Want,
    ) -> Expr {
        let make = |c, ty| Expr::new(ExprKind::Const(c), ty, span);
        let sign = if negative { -1.0 } else { 1.0 };
        let as_float = match number.value {
            NumberValue::Int(n) => n as f64,
            NumberValue::Float(f) => f,
        };
        if let Some(unit) = number.unit {
            let (ty, one) = unit_of(unit);
            if ty == TypeTable::BYTES {
                // Exact, also where a `float` isn't. The lexer has made sure that it is a whole number of bytes.
                let bytes = match number.value {
                    NumberValue::Int(n) => i128::from(n) * one as i128,
                    NumberValue::Float(_) => whole_bytes(self.c.text(at)),
                };
                let bytes = if negative { -bytes } else { bytes };
                return self.whole_number(bytes, IntTy::I64, ty, span);
            }
            let value = match unit {
                // `50%` is the number that is nearest to 0.5, not a product.
                Unit::Percent => as_float / 100.0,
                _ => as_float * one,
            };
            if value.is_infinite() {
                let message = format!(
                    "`{}` is too large for a `{}`",
                    self.c.text(span),
                    self.show(ty)
                );
                self.report(Diagnostic::error("number.range", span, message));
                return Expr::new(ExprKind::Error, ty, span);
            }
            return make(Const::Float(value * sign), ty);
        }
        let want = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        match number.value {
            NumberValue::Float(value) => {
                if want == Some(TypeTable::FLOAT32) {
                    let narrow = (value * sign) as f32;
                    return make(Const::Float(f64::from(narrow)), TypeTable::FLOAT32);
                }
                make(Const::Float(value * sign), TypeTable::FLOAT)
            }
            NumberValue::Int(n) => {
                let value = if negative {
                    -i128::from(n)
                } else {
                    i128::from(n)
                };
                match want.map(|w| self.c.kind(w)) {
                    Some(Ty::Float) => make(
                        Const::Float(value as f64 * zero(value, sign)),
                        TypeTable::FLOAT,
                    ),
                    Some(Ty::Float32) => make(
                        Const::Float(f64::from(value as f32) * zero(value, sign)),
                        TypeTable::FLOAT32,
                    ),
                    Some(Ty::Int(int)) => {
                        let int = *int;
                        self.whole_number(value, int, want.unwrap_or(TypeTable::INT), span)
                    }
                    _ => self.whole_number(value, IntTy::I32, TypeTable::INT, span),
                }
            }
        }
    }

    fn whole_number(&mut self, value: i128, int: IntTy, ty: TyId, span: Span) -> Expr {
        if value < int.range().0 || value > int.range().1 {
            let shown = self.show(ty);
            let mut diagnostic = Diagnostic::error(
                "number.range",
                span,
                format!(
                    "`{}` doesn't fit in `{shown}`, which goes from {} to {}",
                    self.c.text(span),
                    int.range().0,
                    int.range().1
                ),
            );
            if int == IntTy::I32 {
                // Bits, as in a checksum or a color, are written like this.
                let is_bits = ["0x", "0b"]
                    .iter()
                    .any(|b| self.c.text(span).starts_with(b));
                diagnostic = diagnostic.note(if is_bits && value <= IntTy::U32.range().1 {
                    "`uint32` holds 32 bits: `let bits: uint32 = …`"
                } else {
                    "`int64` holds larger numbers: `let n: int64 = …`"
                });
            }
            self.report(diagnostic);
            return Expr::new(ExprKind::Error, ty, span);
        }
        Expr::new(ExprKind::Const(Const::Int(value)), ty, span)
    }

    fn none(&mut self, span: Span, want: Want) -> Expr {
        match want {
            Some(want) if matches!(self.c.kind(want), Ty::Optional(_)) => {
                Expr::new(ExprKind::None, want, span)
            }
            Some(want) => {
                if !self.c.has_error(want) {
                    let shown = self.show(want);
                    let diagnostic = Diagnostic::error(
                        "type.mismatch",
                        span,
                        format!("a `{shown}` is always there, so it can't be `none`"),
                    );
                    let like = self.constant_like(want, "none");
                    self.report(match like {
                        Some(new) => {
                            diagnostic.fix(FixStatus::Certain, format!("use `{new}`"), span, new)
                        }
                        None => diagnostic
                            .note(format!("`{shown}?` is the type of a `{shown}` or `none`")),
                    });
                }
                self.error(span)
            }
            None => {
                self.unknown_type(span, "`none` has", "`let x: int? = none`");
                self.error(span)
            }
        }
    }

    /// Reports that nothing says which type something has. `what` ends with "has" or "have".
    pub(super) fn unknown_type(&mut self, span: Span, what: &str, example: &str) {
        if self.quiet_implied {
            return;
        }
        self.report(
            Diagnostic::error(
                "type.unknown",
                span,
                format!("nothing here says which type {what}"),
            )
            .note(format!(
                "write the type where the value goes, as in {example}"
            )),
        );
    }

    /// Whether an expression takes on the type of its place.
    pub(super) fn is_flexible(&self, e: &ast::Expr) -> bool {
        is_flexible(e)
    }

    // Finding one type for several expressions

    /// The join of some types, or an error after a report.
    pub(super) fn join(&mut self, parts: &[Part]) -> TyId {
        if parts.iter().any(|p| p.ty == TypeTable::ERROR) {
            return TypeTable::ERROR;
        }
        let mut result: Option<TyId> = None;
        for part in parts.iter().filter(|p| p.ty != TypeTable::NEVER) {
            result = match result {
                None => Some(part.ty),
                Some(so_far) => match self.join_two(so_far, part.ty) {
                    Some(joined) => Some(joined),
                    None => {
                        let first = parts.iter().find(|p| p.ty != TypeTable::NEVER);
                        let first = first.map_or(part.span, |p| p.span);
                        let (a, b) = (self.show(so_far), self.show(part.ty));
                        let is_known = self.c.has_error(so_far)
                            || self.c.has_error(part.ty)
                            || self.is_there_twice(&a, &b);
                        if !is_known {
                            let diagnostic = Diagnostic::error(
                                "type.no_join",
                                part.span,
                                format!("this is a `{b}`, and the values before it are a `{a}`"),
                            )
                            .label(first, format!("a `{a}`"));
                            self.report(match self.limit_of_size(parts) {
                                Some((call, side, new)) => {
                                    let title = format!("write `{side}: {new}`");
                                    diagnostic.fix(FixStatus::Likely, title, call, new)
                                }
                                None => diagnostic.note(
                                    "if both fit one type, write that type where the value goes",
                                ),
                            });
                        }
                        return TypeTable::ERROR;
                    }
                },
            };
        }
        result.unwrap_or(TypeTable::NEVER)
    }

    /// Whether there are `float32`s and nothing else, so that a float literal beside them is one as well.
    pub(super) fn is_all_float32(&self, parts: &[Part]) -> bool {
        let mut types = parts
            .iter()
            .map(|p| p.ty)
            .filter(|ty| *ty != TypeTable::NEVER)
            .peekable();
        types.peek().is_some()
            && types.all(|ty| self.c.underlying(self.c.below_optionals(ty)) == TypeTable::FLOAT32)
    }

    /// Whether a number literal can become a value of a type, or the literal decides the type.
    pub(super) fn takes_numbers(&mut self, ty: TyId) -> bool {
        let below = self.c.below_optionals(ty);
        let base = self.c.underlying(below);
        let kind = self.c.kind(base);
        matches!(
            kind,
            Ty::Int(_)
                | Ty::Float
                | Ty::Float32
                | Ty::Dim(_)
                | Ty::Error
                | Ty::Never
                | Ty::Infer(_)
        )
    }

    /// The type that values of two types have in common.
    pub(super) fn join_two(&mut self, a: TyId, b: TyId) -> Option<TyId> {
        if a == b {
            return Some(a);
        }
        let (x, y) = (self.c.underlying(a), self.c.underlying(b));
        if x == y {
            return Some(x);
        }
        let inner = |c: &Self, ty: TyId| match c.c.kind(ty) {
            Ty::Optional(inner) => Some(*inner),
            _ => None,
        };
        match (inner(self, a), inner(self, b)) {
            (None, None) => None,
            (p, q) => {
                let joined = self.join_two(p.unwrap_or(a), q.unwrap_or(b))?;
                Some(self.c.optional(joined))
            }
        }
    }

    /// Expressions that together make one value, all with the same type in the end: that of `want`, or their join.
    pub(super) fn joined(&mut self, values: &[&'a ast::Expr], want: Want) -> (Vec<Expr>, TyId) {
        if let Some(ty) = want {
            return (values.iter().map(|v| self.check(v, ty)).collect(), ty);
        }
        self.joined_in(values, None)
    }

    /// Their join, where `place` is what is known of the type that is expected. Only those without a type of their own look
    /// at it.
    pub(super) fn joined_in(&mut self, values: &[&'a ast::Expr], place: Want) -> (Vec<Expr>, TyId) {
        let mut parts = self.parts_begin();
        let joined = self.joined_parts(values, place, &mut parts);
        self.parts_end(&parts);
        joined
    }

    /// The same where they are not all parts of the expression around them.
    pub(super) fn joined_parts(
        &mut self,
        values: &[&'a ast::Expr],
        place: Want,
        order: &mut Parts,
    ) -> (Vec<Expr>, TyId) {
        let mut found: Vec<Option<Expr>> = Vec::with_capacity(values.len());
        let mut parts = Vec::new();
        for value in values {
            if is_flexible(value) || is_float_literal(value) || self.lacks_type(value, place) {
                found.push(None);
                continue;
            }
            let want = place.filter(|_| self.lacks_type(value, None));
            let expr = self.ordered(order, value.span, |b| b.value(value, want));
            parts.push(Part {
                ty: expr.ty,
                span: value.span,
            });
            found.push(Some(expr));
        }
        if !self.is_all_float32(&parts) {
            for (value, found) in values.iter().zip(&mut found) {
                if is_float_literal(value) {
                    let expr = self.ordered(order, value.span, |b| b.value(value, None));
                    parts.push(Part {
                        ty: expr.ty,
                        span: value.span,
                    });
                    *found = Some(expr);
                }
            }
            parts.sort_by_key(|p| p.span.start);
        }
        let mut ty = self.join(&parts);
        if !self.takes_numbers(ty) && values.iter().any(|v| is_int_arithmetic(v)) {
            let all: Vec<Part> = values
                .iter()
                .zip(&found)
                .filter_map(|(value, found)| {
                    let ty = match found {
                        Some(expr) => expr.ty,
                        None => is_int_arithmetic(value).then_some(TypeTable::INT)?,
                    };
                    Some(Part {
                        ty,
                        span: value.span,
                    })
                })
                .collect();
            ty = self.join(&all);
        }
        if parts.iter().all(|p| p.ty == TypeTable::NEVER) {
            // Only flexible ones: the first that has a type by itself decides.
            let mut left = (0..values.len()).filter(|i| found[*i].is_none());
            let own = left.clone().find(|i| !self.lacks_type(values[*i], place));
            if let Some(i) = own.or_else(|| left.find(|i| !is_only_none(values[*i]))) {
                let want = place.filter(|_| self.lacks_type(values[i], None));
                let expr = self.ordered(order, values[i].span, |b| b.value(values[i], want));
                ty = expr.ty;
                found[i] = Some(expr);
            }
            if ty == TypeTable::NEVER
                && let Some(value) = values.iter().find(|v| is_only_none(v))
            {
                self.value(value, None);
                ty = TypeTable::ERROR;
            }
        }
        let has_none = values.iter().any(|v| can_be_none(v));
        if has_none && ty != TypeTable::ERROR && !matches!(self.c.kind(ty), Ty::Optional(_)) {
            ty = self.c.optional(ty);
        }
        let result = values.iter().zip(found).map(|(value, found)| match found {
            Some(expr) if ty == TypeTable::ERROR => expr,
            Some(expr) => self.part_again(order, value.span, |b| {
                let expr = b.below_optional(expr, ty);
                b.convert(expr, ty, value.span)
            }),
            None if ty == TypeTable::ERROR => self.error(value.span),
            None => self.ordered(order, value.span, |b| b.check(value, ty)),
        });
        (result.collect(), ty)
    }

    /// `forall`, `exists`
    fn quantifier(&mut self, q: &'a ast::Quantifier, span: Span) -> Expr {
        let domain = self.value(&q.domain, None);
        let item = match self.c.kind(self.c.underlying(domain.ty)) {
            Ty::List(item) | Ty::Set(item) => *item,
            Ty::Error => TypeTable::ERROR,
            _ => {
                let shown = self.show(domain.ty);
                let is_map = matches!(self.c.kind(self.c.underlying(domain.ty)), Ty::Map(..));
                let mut diagnostic = Diagnostic::error(
                    "type.not_iterable",
                    q.domain.span,
                    format!(
                        "`{}` goes through a list or a set, and this is a `{shown}`",
                        if q.exists { "exists" } else { "forall" }
                    ),
                );
                if is_map {
                    diagnostic = diagnostic.note("`map.keys` and `map.values` are lists");
                }
                self.report(diagnostic);
                TypeTable::ERROR
            }
        };
        let domain = self.without_refinement(domain);
        let around = self.flow.is_on().then(|| {
            // They run once for each item, like the body of a loop, so what they assign is unknown from their start on.
            let mut assigned = Assigned::default();
            if let Some(filter) = &q.filter {
                assigned.expr(filter, &self.c.mutating);
            }
            assigned.expr(&q.body, &self.c.mutating);
            self.begin_loop(&assigned)
        });
        let effects = self.frame().effects.len();
        let begin = self.begins();
        let outer = std::mem::replace(&mut self.quantified_from, self.vars.next_id());
        let whole = self.scoped(|b| {
            let names = q
                .names
                .iter()
                .map(|name| b.declare(*name, item, super::VarKind::Pattern).1)
                .collect();
            let before = b.flow.fork();
            let filter = q.filter.as_ref().map(|f| {
                let filter = b.check(f, TypeTable::BOOL);
                b.assume(&filter, true);
                filter
            });
            let body = b.check(&q.body, TypeTable::BOOL);
            b.flow.back(before);
            let quantifier = mosaic_ir::Quantifier {
                exists: q.exists,
                names,
                domain,
                filter,
                body,
            };
            Expr::new(
                ExprKind::Quantifier(Box::new(quantifier)),
                TypeTable::BOOL,
                span,
            )
        });
        self.quantified_from = outer;
        self.end_loop(around);
        if self.flow.is_on()
            && let ExprKind::Quantifier(q) = &whole.kind
        {
            let mut changes = self.changes_of(&q.body);
            if let Some(filter) = &q.filter {
                changes.add(self.changes_of(filter));
            }
            self.repeats(&begin, &changes);
        }
        let effects = self.frame().effects[effects..].to_vec();
        if !effects.is_empty() {
            self.c.quantified.push(effects);
        }
        whole
    }

    /// A type of the library by its name.
    pub(super) fn lang_enum(&mut self, name: &str) -> Option<TyId> {
        let id = *self.c.lang.enums.get(&Symbol::new(name))?;
        Some(self.c.ty(Ty::Enum(id, Vec::new())))
    }

    pub(super) fn is_lang_enum(&mut self, ty: Want, name: &str) -> bool {
        ty.is_some() && self.lang_enum(name) == ty
    }
}

/// `-0` where a `float` is expected is the negative zero.
fn zero(value: i128, sign: f64) -> f64 {
    if value == 0 { sign } else { 1.0 }
}

/// Whether an expression has no type by itself: `none`, `[]`, `.a`.
pub(super) fn is_only_none(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::None | K::Implied(_) => true,
        K::Paren(inner) => is_only_none(inner),
        K::List(items) => items.is_empty(),
        K::Map(entries) => entries.is_empty(),
        K::Member { object, .. } | K::Index(object, _) => is_only_none(object),
        K::Call(call) => is_only_none(&call.callee),
        _ => false,
    }
}

/// Whether an expression is `none`, or a choice with `none` in a branch.
pub(super) fn can_be_none(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::None => true,
        K::Paren(inner) => can_be_none(inner),
        K::If(i) if is_flexible(e) => {
            block_can_be_none(&i.then) || i.or_else.as_ref().is_some_and(block_can_be_none)
        }
        K::Match(m) if is_flexible(e) => m.arms.iter().any(|a| block_can_be_none(&a.body)),
        K::Block(block) => block_can_be_none(block),
        _ => false,
    }
}

fn block_can_be_none(block: &ast::Block) -> bool {
    match block.stmts.last().map(|s| &s.kind) {
        Some(ast::StmtKind::Expr(e)) => can_be_none(e),
        _ => false,
    }
}

/// The type of a unit, and how much of the stored number one is.
fn unit_of(unit: Unit) -> (TyId, f64) {
    match unit {
        Unit::Px => (TypeTable::PX, 1.0),
        Unit::Fr => (TypeTable::FR, 1.0),
        Unit::Deg => (TypeTable::DEG, 1.0),
        Unit::Ms => (TypeTable::DURATION, 1.0),
        Unit::S => (TypeTable::DURATION, 1000.0),
        Unit::Min => (TypeTable::DURATION, 60_000.0),
        Unit::H => (TypeTable::DURATION, 3_600_000.0),
        Unit::Percent => (TypeTable::RATIO, 0.01),
        Unit::Times => (TypeTable::RATIO, 1.0),
        Unit::B => (TypeTable::BYTES, 1.0),
        Unit::Kb => (TypeTable::BYTES, 1000.0),
        Unit::Mb => (TypeTable::BYTES, 1_000_000.0),
        Unit::Gb => (TypeTable::BYTES, 1_000_000_000.0),
    }
}

/// The dimension that the unit of a written number has.
pub(super) fn unit_in(e: &ast::Expr) -> Option<Dim> {
    match &e.kind {
        ast::ExprKind::Number(n) => match unit_of(n.unit?).0 {
            TypeTable::PX => Some(Dim::Px),
            TypeTable::FR => Some(Dim::Fr),
            TypeTable::DEG => Some(Dim::Deg),
            TypeTable::DURATION => Some(Dim::Duration),
            TypeTable::BYTES => Some(Dim::Bytes),
            _ => Some(Dim::Ratio),
        },
        ast::ExprKind::Unary(_, e) | ast::ExprKind::Paren(e) => unit_in(e),
        _ => None,
    }
}

/// The dimension of a type.
pub(super) fn dimension(ty: &Ty) -> Option<Dim> {
    match ty {
        Ty::Dim(dim) => Some(*dim),
        _ => None,
    }
}

/// Whether something is an `if` without `else`, perhaps in parentheses.
pub(super) fn lacks_else(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Paren(inner) => lacks_else(inner),
        ast::ExprKind::If(i) => i.or_else.is_none(),
        _ => false,
    }
}

/// The name in `login(name)`.
pub(super) fn called_by_name(e: &ast::Expr) -> Option<ast::Ident> {
    let ast::ExprKind::Call(call) = &e.kind else {
        return None;
    };
    match call.callee.kind {
        ast::ExprKind::Name(name) => Some(ast::Ident {
            name,
            span: call.callee.span,
        }),
        _ => None,
    }
}
