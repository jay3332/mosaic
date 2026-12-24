//! Expressions, except for those with a file of their own.

use mosaic_base::diagnostic::Label;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Dim, Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, NumberValue, Unit};

use super::infer::{is_flexible, is_int_arithmetic};
use super::{Body, Part, Want};
use crate::decl::Structural;
use crate::text::is_inside;

impl<'a> Body<'_, 'a> {
    /// An expression whose value is used. `want` is the type that its place expects; the result can still have another
    /// one.
    pub(crate) fn value(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        let outer = std::mem::replace(&mut self.task_ok, false);
        let value = self.expr(e, want);
        self.task_ok = outer;
        self.as_value(value, e)
    }

    /// Makes sure that something has a value.
    pub(super) fn as_value(&mut self, value: Expr, e: &'a ast::Expr) -> Expr {
        match *self.c.kind(value.ty) {
            Ty::Void => {
                let mut inner = e;
                while let ast::ExprKind::Paren(e) = &inner.kind {
                    inner = e;
                }
                if let ast::ExprKind::If(i) = &inner.kind
                    && i.or_else.is_none()
                {
                    // Its value was dropped only because of this.
                    self.c
                        .diagnostics
                        .retain(|d| d.code != "statement.unused" || !is_inside(d.span, e.span));
                    self.report(
                        Diagnostic::error(
                            "type.missing_else",
                            e.span,
                            "without `else`, this `if` has no value when its condition is false",
                        )
                        .note("add `else { … }` with the value for that case"),
                    );
                    return self.error(e.span);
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
            Ty::Task(result) => {
                let shown = self.show(result);
                let mut diagnostic = Diagnostic::error(
                    "async.task_value",
                    e.span,
                    "a task can only be named, awaited or left alone, not used as a value",
                );
                if self.can_wait() {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("wait for its result, a `{shown}`"),
                        e.span.at_start(),
                        "await ",
                    );
                } else {
                    diagnostic = diagnostic.note(format!(
                        "its result, a `{shown}`, is there after `await`, which `async` functions and handlers can do"
                    ));
                }
                self.report(diagnostic);
                self.error(e.span)
            }
            _ => value,
        }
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
            K::Number(number) => self.number(number, false, span, want),
            K::Bool(b) => constant(Const::Bool(*b), TypeTable::BOOL),
            K::Char(c) => constant(Const::Char(*c), TypeTable::CHAR),
            K::Color(c) => constant(Const::Color(*c), TypeTable::COLOR),
            K::None => self.none(span, want),
            K::Str(parts) => self.string(parts, span),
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
            K::Binary(op, a, b) => self.binary(*op, a, b, span, want),
            K::Range {
                exclusive,
                start,
                end,
            } => self.range_list(*exclusive, start, end, span, want),
            K::Is(value, pattern) => self.is(value, pattern, span),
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
            K::Quantifier(q) => self.quantifier(q, span),
            K::Render(_) => self.later(span),
        }
    }

    /// Parentheses change nothing, except that `(await f())` can be a value and the one who waits doesn't see them.
    fn expr_in_parens(&mut self, inner: &'a ast::Expr, want: Want) -> Expr {
        self.expr(inner, want)
    }

    /// Something that belongs to components, views, tests or the app. Those who check them replace this.
    pub(super) fn later(&mut self, span: Span) -> Expr {
        self.c.partial.insert(self.env.module);
        self.error(span)
    }

    fn self_value(&mut self, span: Span) -> Expr {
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
        if self.unknown.insert(crate::syms::sym().self_) {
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

    /// A number with its sign, for the type that is expected.
    pub(super) fn number(
        &mut self,
        number: &ast::Number,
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
                let bytes = (as_float * one).round() * sign;
                return make(Const::Int(bytes as i128), ty);
            }
            let value = match unit {
                // `50%` is the number that is nearest to 0.5, not a product.
                Unit::Percent => as_float / 100.0,
                _ => as_float * one,
            };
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
                diagnostic = diagnostic.note("`int64` holds larger numbers: `let n: int64 = …`");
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
                if !self.c.has_error(want) && !self.c.is_open(want) {
                    let shown = self.show(want);
                    self.report(
                        Diagnostic::error(
                            "type.mismatch",
                            span,
                            format!("a `{shown}` is always there, so it can't be `none`"),
                        )
                        .note(format!("`{shown}?` is the type of a `{shown}` or `none`")),
                    );
                }
                self.error(span)
            }
            None => {
                self.unknown_type(span, "`none`", "`let x: int? = none`");
                self.error(span)
            }
        }
    }

    /// Reports that nothing says which type something has.
    pub(super) fn unknown_type(&mut self, span: Span, what: &str, example: &str) {
        if self.quiet_implied {
            return;
        }
        self.report(
            Diagnostic::error(
                "type.unknown",
                span,
                format!("nothing here says which type {what} has"),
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

    // Collections

    fn list(&mut self, items: &'a [ast::Expr], span: Span, want: Want) -> Expr {
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        let kind = expected.map(|w| self.c.kind(w).clone());
        let (item, is_set) = match kind {
            Some(Ty::List(item)) => (Some(item), false),
            Some(Ty::Set(item)) => (Some(item), true),
            // `[1fr, 200px]` where the tracks of a grid are expected.
            Some(Ty::Enum(..)) if self.is_lang_enum(expected, "Tracks") => {
                (self.lang_enum("Extent"), false)
            }
            Some(Ty::Infer(_)) | None => (None, false),
            Some(_) => (None, false),
        };
        let item = item.filter(|i| !self.c.is_open(*i));
        if let Some(item) = item {
            let reported = self.c.diagnostics.len();
            let values = items.iter().map(|i| self.check(i, item)).collect();
            self.merge_same(reported, items);
            let ty = if is_set {
                self.c.ty(Ty::Set(item))
            } else {
                self.c.list(item)
            };
            return Expr::new(ExprKind::List(values), ty, span);
        }
        if items.is_empty() {
            match expected {
                Some(w) if !self.c.is_open(w) => {
                    // The place expects something else, which the conversion reports.
                    let shown = self.show(w);
                    if !self.c.has_error(w) {
                        self.report(Diagnostic::error(
                            "type.mismatch",
                            span,
                            format!("this is an empty list, and a `{shown}` is expected"),
                        ));
                    }
                }
                _ => self.unknown_type(span, "the items of `[]`", "`let names: List<string> = []`"),
            }
            return self.error(span);
        }
        let all: Vec<&'a ast::Expr> = items.iter().collect();
        let (values, item) = self.joined(&all, None);
        if item == TypeTable::ERROR {
            return self.error(span);
        }
        let ty = if is_set {
            self.c.ty(Ty::Set(item))
        } else {
            self.c.list(item)
        };
        Expr::new(ExprKind::List(values), ty, span)
    }

    /// Makes one diagnostic of those that say the same about several items, after the first `reported`.
    fn merge_same(&mut self, reported: usize, items: &[ast::Expr]) {
        if self.c.diagnostics.len() < reported + 2 {
            return;
        }
        let new = self.c.diagnostics.split_off(reported);
        let mut merged: Vec<Diagnostic> = Vec::with_capacity(new.len());
        for mut d in new {
            let is_item = items.iter().any(|i| i.span == d.span);
            let same = merged.iter_mut().find(|m| {
                let (a, b) = (m.fixes.first(), d.fixes.first());
                is_item
                    && (m.code, &m.message) == (d.code, &d.message)
                    && items.iter().any(|i| i.span == m.span)
                    && a.map(|f| (f.status, &f.title)) == b.map(|f| (f.status, &f.title))
            });
            match same {
                Some(first) => {
                    let label = "here too".to_owned();
                    first.labels.push(Label {
                        span: d.span,
                        message: label,
                    });
                    first.fixes.truncate(1);
                    if let (Some(fix), Some(more)) = (first.fixes.first_mut(), d.fixes.first_mut())
                    {
                        fix.edits.append(&mut more.edits);
                    }
                }
                None => merged.push(d),
            }
        }
        self.c.diagnostics.append(&mut merged);
    }

    fn map(&mut self, entries: &'a [(ast::Expr, ast::Expr)], span: Span, want: Want) -> Expr {
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        self.duplicate_keys(entries);
        let known = match expected.map(|w| self.c.kind(w).clone()) {
            Some(Ty::Map(k, v)) if !self.c.is_open(k) && !self.c.is_open(v) => Some((k, v)),
            _ => None,
        };
        if let Some((k, v)) = known {
            let mut values = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                let key = self.check(key, k);
                values.push((key, self.check(value, v)));
            }
            let ty = self.c.ty(Ty::Map(k, v));
            return Expr::new(ExprKind::Map(values), ty, span);
        }
        if entries.is_empty() {
            match expected {
                Some(w) if !self.c.is_open(w) => {
                    let shown = self.show(w);
                    if !self.c.has_error(w) {
                        self.report(Diagnostic::error(
                            "type.mismatch",
                            span,
                            format!("this is an empty map, and a `{shown}` is expected"),
                        ));
                    }
                }
                _ => self.unknown_type(
                    span,
                    "the entries of `[:]`",
                    "`let ages: Map<string, int> = [:]`",
                ),
            }
            return self.error(span);
        }
        // Keys and values each are joined, but evaluated in the order of the entries, which has no influence on types.
        let keys: Vec<&'a ast::Expr> = entries.iter().map(|(k, _)| k).collect();
        let items: Vec<&'a ast::Expr> = entries.iter().map(|(_, v)| v).collect();
        let (keys, k) = self.joined(&keys, None);
        let (items, v) = self.joined(&items, None);
        if k == TypeTable::ERROR || v == TypeTable::ERROR {
            return self.error(span);
        }
        if !self.c.has(k, Structural::Hashable, &self.env) {
            let shown = self.show(k);
            let at = entries[0].0.span;
            let diagnostic = Diagnostic::error(
                "generic.missing",
                at,
                format!("a `{shown}` can't be the key of a map, because it isn't `Hashable`"),
            );
            let part = self.c.culprit(k, Structural::Hashable, &self.env);
            let part = part.unwrap_or(k);
            let how = self.c.with_bound(diagnostic, part, "Hashable", at);
            self.report(how);
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Map(k, v));
        Expr::new(
            ExprKind::Map(keys.into_iter().zip(items).collect()),
            ty,
            span,
        )
    }

    fn duplicate_keys(&mut self, entries: &[(ast::Expr, ast::Expr)]) {
        let mut seen: Vec<(String, Span)> = Vec::new();
        for (key, _) in entries {
            let text = match &key.kind {
                ast::ExprKind::Str(parts) => match &parts[..] {
                    [] => String::from("\""),
                    [ast::StrPart::Text(text)] => format!("\"{text}"),
                    _ => continue,
                },
                ast::ExprKind::Number(n) => match (n.value, n.unit) {
                    (NumberValue::Int(n), unit) => format!("{n}{unit:?}"),
                    (NumberValue::Float(f), unit) => format!("{f}{unit:?}"),
                },
                ast::ExprKind::Bool(b) => b.to_string(),
                ast::ExprKind::Char(c) => format!("'{c}"),
                ast::ExprKind::Implied(name) => format!(".{}", name.name),
                _ => continue,
            };
            if let Some((_, first)) = seen.iter().find(|(t, _)| *t == text) {
                let first = *first;
                self.report(
                    Diagnostic::warning(
                        "map.duplicate_key",
                        key.span,
                        format!(
                            "the key `{}` is given twice, and only this value counts",
                            self.c.text(key.span)
                        ),
                    )
                    .label(first, "the first time here"),
                );
            } else {
                seen.push((text, key.span));
            }
        }
    }

    fn tuple(&mut self, parts: &'a [ast::Expr], span: Span, want: Want) -> Expr {
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        let wanted = match expected.map(|w| self.c.kind(w).clone()) {
            Some(Ty::Tuple(wanted)) if wanted.len() == parts.len() => Some(wanted),
            _ => None,
        };
        let mut values = Vec::with_capacity(parts.len());
        for (i, part) in parts.iter().enumerate() {
            let want = wanted.as_ref().map(|w| w[i]);
            values.push(match want {
                Some(ty) if !self.c.is_open(ty) => self.check(part, ty),
                other => self.value(part, other),
            });
        }
        let types: Vec<TyId> = values.iter().map(|v| v.ty).collect();
        if types.contains(&TypeTable::ERROR) {
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Tuple(types));
        Expr::new(ExprKind::Tuple(values), ty, span)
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
                Some(so_far) => {
                    match self.join_two(so_far, part.ty) {
                        Some(joined) => Some(joined),
                        None => {
                            let first = parts.iter().find(|p| p.ty != TypeTable::NEVER);
                            let first = first.map_or(part.span, |p| p.span);
                            let (a, b) = (self.show(so_far), self.show(part.ty));
                            if !self.c.has_error(so_far) && !self.c.has_error(part.ty) {
                                self.report(
                                Diagnostic::error(
                                    "type.no_join",
                                    part.span,
                                    format!("this is a `{b}`, and the values before it are a `{a}`"),
                                )
                                .label(first, format!("a `{a}`"))
                                .note("if both fit one type, write that type where the value goes"),
                            );
                            }
                            return TypeTable::ERROR;
                        }
                    }
                }
            };
        }
        result.unwrap_or(TypeTable::NEVER)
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
        let mut found: Vec<Option<Expr>> = Vec::with_capacity(values.len());
        let mut parts = Vec::new();
        for value in values {
            if is_flexible(value) {
                found.push(None);
                continue;
            }
            let expr = self.value(value, None);
            parts.push(Part {
                ty: expr.ty,
                span: value.span,
            });
            found.push(Some(expr));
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
            let own = values
                .iter()
                .zip(&mut found)
                .find(|(v, f)| f.is_none() && !is_only_none(v));
            if let Some((value, slot)) = own {
                let expr = self.value(value, None);
                ty = expr.ty;
                *slot = Some(expr);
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
            Some(expr) => self.convert(expr, ty, value.span),
            None if ty == TypeTable::ERROR => self.error(value.span),
            None => self.check(value, ty),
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
                self.report(Diagnostic::error(
                    "type.not_iterable",
                    q.domain.span,
                    format!(
                        "`{}` goes through a list or a set, and this is a `{shown}`",
                        if q.exists { "exists" } else { "forall" }
                    ),
                ));
                TypeTable::ERROR
            }
        };
        let domain = self.without_refinement(domain);
        self.scoped(|b| {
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
        })
    }

    /// A type of the library by its name.
    pub(super) fn lang_enum(&mut self, name: &str) -> Option<TyId> {
        let id = *self.c.lang.enums.get(&Symbol::new(name))?;
        Some(self.c.ty(Ty::Enum(id, Vec::new())))
    }

    fn is_lang_enum(&mut self, ty: Want, name: &str) -> bool {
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
        Unit::Kb => (TypeTable::BYTES, 1000.0),
        Unit::Mb => (TypeTable::BYTES, 1_000_000.0),
    }
}

/// The dimension of a type.
pub(super) fn dimension(ty: &Ty) -> Option<Dim> {
    match ty {
        Ty::Dim(dim) => Some(*dim),
        _ => None,
    }
}
