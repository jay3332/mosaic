//! Optionals: `a?.b`, `a ?? b` and `e?`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_ir::{
    Arm, Conversion, EnumId, Expr, ExprKind, LocalId, Pattern, PatternVar, Stmt, StmtKind, Ty,
    TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::behind::{Held, Link};
use super::call::after;
use super::ops::is_test;
use super::proof::has_errors;
use super::{Body, Ret, Want};
use crate::text::is_inside;

pub(super) const VALUE_OF: &str = "use the value, which is `none` after an error";

/// A member behind `?.`, what stands before that, and the name.
pub(super) type First<'a> = (*const ast::Expr, &'a ast::Expr, Span);

impl<'a> Body<'_, 'a> {
    /// Takes refinements away below `?`, for a value that meets others of the type `joined`: `Short.from(s) == "abc"`. An
    /// implicit conversion leaves what is inside of a value as it is.
    pub(super) fn below_optional(&mut self, value: Expr, joined: TyId) -> Expr {
        let (Ty::Optional(from), Ty::Optional(to)) = (self.c.kind(value.ty), self.c.kind(joined))
        else {
            return value;
        };
        let (from, to) = (*from, *to);
        if from == to || self.c.has_error(from) || self.c.has_error(to) {
            return value;
        }
        let span = value.span;
        let local = self.temporary(from, span);
        let inner = Expr::new(ExprKind::Local(local), from, span);
        let inner = self.below_optional(inner, to);
        let Ok(inner) = self.try_convert(inner, to) else {
            return value;
        };
        let some = Expr::new(ExprKind::Some(Box::new(inner)), joined, span);
        let none = Expr::new(ExprKind::None, joined, span);
        choose(value, local, some, none, joined, span)
    }

    /// The optional in an optional, or `none` without one.
    pub(super) fn joined_optional(&mut self, value: Expr) -> Expr {
        let Ty::Optional(ty) = *self.c.kind(value.ty) else {
            return value;
        };
        if !matches!(self.c.kind(ty), Ty::Optional(_)) {
            return value;
        }
        let span = value.span;
        let local = self.temporary(ty, span);
        let some = Expr::new(ExprKind::Local(local), ty, span);
        let none = Expr::new(ExprKind::None, ty, span);
        choose(value, local, some, none, ty, span)
    }

    /// A chain of `.`, `( )` and `[ ]`. What follows a `?.` in it is only evaluated if there is a value.
    pub(super) fn chain(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        let Some(first) = self.first_optional(e) else {
            return self.link(e, want);
        };
        let task_ok = self.task_ok;
        let link = self.optional_link(first);
        let is_error = self.c.has_error(link.value.ty);
        let (rest, held) = self.behind_link(link, |this| {
            this.chain(e, if is_error { None } else { want })
        });
        if is_error {
            return self.error(e.span);
        }
        let Some((local, held)) = held else {
            return rest;
        };
        if self.skipping.0 != e.span {
            self.skipping = (e.span, Vec::new());
        }
        self.skipping.1.push(held.found.span.end);
        let rest = match held.again {
            Some((again, result)) => self.if_present(again, result, rest, e, task_ok),
            None => rest,
        };
        let value = self.if_present(held.found, local, rest, e, task_ok);
        after(held.before, value)
    }

    /// `a?.b = value` and `a?.b += value`, from the first `?.` on that wasn't looked at yet.
    pub(super) fn assign_optional(
        &mut self,
        first: First<'a>,
        target: &'a ast::Expr,
        op: Option<ast::BinaryOp>,
        value: &'a ast::Expr,
        span: Span,
    ) -> Vec<Stmt> {
        let link = self.optional_link(first);
        let (rest, held) = self.behind_link(link, |this| this.assign(target, op, value, span));
        let Some((local, held)) = held else {
            return rest;
        };
        let some = Expr::new(ExprKind::Block(rest, None), TypeTable::VOID, span);
        let whole = choose(
            held.found,
            local,
            some,
            self.void(span),
            TypeTable::VOID,
            span,
        );
        let mut stmts = held.before;
        stmts.push(Stmt {
            kind: StmtKind::Expr(whole),
            span,
        });
        stmts
    }

    /// Evaluates what stands before a `?.`.
    fn optional_link(&mut self, (part, object, name): First<'a>) -> Link {
        // The value of the chain isn't that of its last link.
        self.passing = None;
        let found = self.object(object);
        let mut found = self.without_refinement(found);
        let always = |value| Link {
            part,
            value,
            held: None,
        };
        if self.c.has_error(found.ty) {
            return always(self.error(object.span));
        }
        if !matches!(self.c.kind(found.ty), Ty::Optional(_) | Ty::Never) {
            let question = Span::new(name.file, object.span.end, name.start);
            found = self.never_none(found, object.span, question);
        }
        let Ty::Optional(inner) = *self.c.kind(found.ty) else {
            return always(found);
        };
        let local = self.temporary(inner, object.span);
        let effects = self.frame().effects.len();
        Link {
            part,
            value: Expr::new(ExprKind::Local(local), inner, object.span),
            held: Some(Held::new(local, self.frames.len(), effects, found)),
        }
    }

    /// Checks what follows a `?.`, and gives the optional back with the local that has its value.
    fn behind_link<T>(
        &mut self,
        link: Link,
        rest: impl FnOnce(&mut Self) -> T,
    ) -> (T, Option<(LocalId, Held)>) {
        let before = link.held.is_some().then(|| self.flow.fork());
        self.chain.push(link);
        let rest = rest(self);
        let link = self.chain.pop().expect("pushed above");
        if let Some(before) = before {
            let after = self.flow.fork();
            self.flow.join(before.clone(), &[before, after]);
        }
        (rest, link.held.map(|held| (held.local, held)))
    }

    /// `(a?).b` for a chain `a?.b` that was checked last, if a `?` there can return `none`.
    pub(super) fn leaving_instead(&mut self, chain: Span) -> Option<String> {
        if self.skipping.0 != chain || self.frame().in_defer {
            return None;
        }
        let returns_none = match self.frame().ret {
            Ret::Known(ret) => matches!(self.c.kind(ret), Ty::Optional(_)),
            Ret::Open(_) => true,
            Ret::Nothing => false,
        };
        let mut text = self.c.text(chain).to_owned();
        if !returns_none || text.contains('\n') {
            return None;
        }
        // From the back, so that the places before stay where they are.
        let mut ends = self.skipping.1.clone();
        ends.sort_unstable_by(|a, b| b.cmp(a));
        for end in &ends {
            let at = (end - chain.start) as usize;
            text.replace_range(at..text[at..].find('?')? + at + 1, "?)");
        }
        text.insert_str(0, &"(".repeat(ends.len()));
        Some(text)
    }

    /// `none` if `found` is, and otherwise `rest`, in which `local` is the value.
    fn if_present(
        &mut self,
        found: Expr,
        local: LocalId,
        rest: Expr,
        e: &'a ast::Expr,
        task_ok: bool,
    ) -> Expr {
        let span = e.span;
        let (ty, some, none) = match *self.c.kind(rest.ty) {
            Ty::Error => return self.error(span),
            Ty::Void | Ty::Never => {
                let rest = self.discarded(rest);
                (TypeTable::VOID, rest, self.void(span))
            }
            Ty::Task(_) if task_ok => {
                let rest = self.discarded(rest);
                (TypeTable::VOID, rest, self.void(span))
            }
            Ty::Task(_) => {
                self.report(self.no_task_without_value(span));
                return self.error(span);
            }
            Ty::Optional(_) => (
                rest.ty,
                rest.clone(),
                Expr::new(ExprKind::None, rest.ty, span),
            ),
            _ => {
                let ty = self.c.optional(rest.ty);
                let some = Expr::new(
                    ExprKind::Convert(Conversion::Wrap, Box::new(rest)),
                    ty,
                    span,
                );
                (ty, some, Expr::new(ExprKind::None, ty, span))
            }
        };
        choose(found, local, some, none, ty, span)
    }

    /// What to say about waiting for a task that may not be started.
    pub(super) fn no_task_without_value(&self, span: Span) -> Diagnostic {
        Diagnostic::error(
            "async.task_value",
            span,
            "this only starts a task if there is a value before `?.`, so nothing can wait for it",
        )
        .note("`if let x = … { await x.load() }` waits in that case")
    }

    /// Evaluates something for what it does.
    pub(super) fn discarded(&mut self, value: Expr) -> Expr {
        let span = value.span;
        if value.ty == TypeTable::VOID {
            return value;
        }
        if value.ty == TypeTable::NEVER {
            return Expr::new(
                ExprKind::Convert(Conversion::FromNever, Box::new(value)),
                TypeTable::VOID,
                span,
            );
        }
        let stmt = Stmt {
            kind: StmtKind::Expr(value),
            span,
        };
        Expr::new(ExprKind::Block(vec![stmt], None), TypeTable::VOID, span)
    }

    /// `?.` on something that is never `none`, where `question` contains the `?`. Gives what was probably meant, with
    /// which the chain goes on.
    fn never_none(&mut self, value: Expr, span: Span, question: Span) -> Expr {
        let shown = self.show(value.ty);
        let message = format!("this is a `{shown}`, which is never `none`");
        let diagnostic = Diagnostic::error("type.not_optional", span, message);
        let place = self.c.text(question).find('?').map(|at| {
            let start = question.start + at as u32;
            Span::new(question.file, start, start + 1)
        });
        if let Some(way) = self.item_or_none(&value) {
            self.report(way.told(diagnostic));
            let ty = self.c.optional(value.ty);
            return Expr::new(ExprKind::Error, ty, span);
        }
        let Some(place) = place else {
            self.report(diagnostic);
            return value;
        };
        let Some((ok, error)) = self.result_parts(value.ty) else {
            self.report(diagnostic.fix(FixStatus::Certain, "use `.` alone", place, ""));
            return value;
        };
        let (diagnostic, ty) = if self.passes_on(Some(error)) {
            // `read()?.sum()` passes the error on in Rust. Here, the `?` needs parentheses for that.
            let name = self.c.text(span);
            let shown = if name.contains('\n') || name.len() > 40 {
                "(…?)".to_owned()
            } else {
                format!("({name}?)")
            };
            let edits = vec![
                Edit {
                    span: span.at_start(),
                    text: "(".into(),
                },
                Edit {
                    span: Span::new(span.file, span.end, place.end),
                    text: "?)".into(),
                },
            ];
            let diagnostic = diagnostic
                .note("`?.` goes on if there is a value, and `?` alone passes an error on")
                .fix_edits(FixStatus::Certain, format!("write `{shown}`"), edits);
            (diagnostic, ok)
        } else {
            let new = format!("{}.value", self.as_object(span));
            let fixed = diagnostic.fix(FixStatus::Likely, VALUE_OF, span, new);
            (fixed, self.c.optional(ok))
        };
        self.report(diagnostic);
        Expr::new(ExprKind::Error, ty, span)
    }

    /// The types of the value and of the error, if a type is a `Result`.
    fn result_parts(&self, ty: TyId) -> Option<(TyId, TyId)> {
        match self.c.kind(ty) {
            Ty::Enum(id, args) if Some(*id) == self.c.lang.result => Some((args[0], args[1])),
            _ => None,
        }
    }

    /// Whether `?` can return `none`, or an error of a type, where the code is.
    fn passes_on(&mut self, error: Option<TyId>) -> bool {
        if self.frame().in_defer {
            return false;
        }
        let ret = match self.frame().ret {
            // Whether `none` or an error fits a refinement type is another question.
            Ret::Known(ret) => self.c.kind(ret).clone(),
            Ret::Open(_) => return error.is_none(),
            Ret::Nothing => return false,
        };
        match (ret, error) {
            (Ty::Optional(_), None) => true,
            (Ty::Enum(id, args), Some(error)) if Some(id) == self.c.lang.result => {
                args[1] == error
                    || matches!(self.c.kind(args[1]).clone(), Ty::Enum(id, args)
                        if self.wrapping_case(id, &args, error).is_some())
            }
            _ => false,
        }
    }

    /// For a value that stops the program where there is nothing, what is `none` then: `.get(i)` for `items[i]`, and
    /// `.max_by(x => x)` for `items.max()`.
    fn item_or_none(&self, value: &Expr) -> Option<OrNone> {
        let ExprKind::Call(func, _, args) = &value.kind else {
            return None;
        };
        if let [of] = &args[..] {
            let of_list = matches!(self.c.kind(self.c.underlying(of.ty)), Ty::List(_));
            let place = Span::new(value.span.file, of.span.end, value.span.end);
            let name = self
                .c
                .text(place)
                .trim()
                .strip_prefix('.')?
                .strip_suffix("()")?;
            let is_std = self.c.project.is_std(self.c.program.funcs[*func].span.file);
            return (of_list && is_std && matches!(name, "max" | "min")).then(|| OrNone {
                edit: Edit {
                    span: place,
                    text: format!(".{name}_by(x => x)"),
                },
                note: format!(
                    "`{name}()` stops the program if the list is empty, and `{name}_by(x => x)` is `none` then"
                ),
            });
        }
        let [of, index] = &args[..] else {
            return None;
        };
        if Some(*func) != self.c.lang.list_at {
            return None;
        }
        let place = Span::new(value.span.file, of.span.end, value.span.end);
        let text = self.c.text(place).trim_start();
        let index = self.c.text(index.span);
        (text.starts_with('[') && text.ends_with(']')).then(|| OrNone {
            edit: Edit {
                span: place,
                text: format!(".get({index})"),
            },
            note: "`items[i]` stops the program if there is no such place, and `items.get(i)` is `none` then".into(),
        })
    }

    /// A message about something that is never `none`, with the way out if it is an item of a list. Otherwise it gets a
    /// fix by `other`.
    pub(super) fn is_never_none(
        &self,
        diagnostic: Diagnostic,
        value: &Expr,
        other: impl FnOnce(Diagnostic) -> Diagnostic,
    ) -> Diagnostic {
        match self.item_or_none(value) {
            Some(way) => way.told(diagnostic),
            None => other(diagnostic),
        }
    }

    /// For `a?.b ?? c` where `a` is never `none`: what was reported for the `?.` says it all, if its fix removes the `??` too.
    fn without_other_value(&mut self, chain: Span, whole: Span) -> bool {
        let last = self.c.diagnostics.iter_mut().rev().find(|d| {
            d.code == "type.not_optional" && d.span.start == chain.start && is_inside(d.span, chain)
        });
        let Some(fix) = last.and_then(|d| d.fixes.first_mut()) else {
            return false;
        };
        fix.title.push_str(" and no `??`");
        fix.edits.push(Edit {
            span: Span::new(whole.file, chain.end, whole.end),
            text: String::new(),
        });
        true
    }

    /// The first `?.` in a chain whose left side wasn't evaluated yet, with that side and the name after it.
    pub(super) fn first_optional(&self, e: &'a ast::Expr) -> Option<First<'a>> {
        let mut found = None;
        let mut at = e;
        loop {
            at = match &at.kind {
                ast::ExprKind::Member {
                    object,
                    name,
                    optional,
                } => {
                    if self.found_in_chain_is(at) {
                        return found;
                    }
                    if *optional {
                        found = Some((std::ptr::from_ref(at), &**object, name.span));
                    }
                    object
                }
                ast::ExprKind::Call(call) => &call.callee,
                ast::ExprKind::Index(object, _) => object,
                _ => return found,
            };
        }
    }

    /// One `.name`, `( )` or `[ ]`, with what stands before it.
    pub(super) fn link(&mut self, e: &'a ast::Expr, want: Want) -> Expr {
        let needs_value = want.is_some_and(|w| {
            !matches!(self.c.kind(w), Ty::Optional(_)) && !self.c.is_open(w) && !self.c.has_error(w)
        });
        if needs_value {
            self.needs_value = match &e.kind {
                ast::ExprKind::Call(call) => call.callee.span,
                _ => e.span,
            };
        }
        let passing = self.passing.take();
        match &e.kind {
            ast::ExprKind::Member { object, name, .. } => {
                let target = self.member(e, object, *name);
                self.passing = passing;
                self.use_target(target, want, e.span)
            }
            ast::ExprKind::Call(call) => self.call(e, call, want),
            ast::ExprKind::Index(object, index) => {
                let of = self.object(object);
                self.index(of, index, e.span)
            }
            _ => self.value(e, want),
        }
    }

    /// The value before the `?.` of a member, if the chain around it has evaluated it.
    pub(super) fn found_in_chain(&self, e: &ast::Expr) -> Option<Expr> {
        let found = self.chain.iter().rev();
        let mut found = found.filter(|link| std::ptr::eq(link.part, e));
        found.next().map(|link| link.value.clone())
    }

    pub(super) fn found_in_chain_is(&self, e: &ast::Expr) -> bool {
        self.chain.iter().any(|link| std::ptr::eq(link.part, e))
    }

    /// `a ?? b`
    pub(super) fn or_else(
        &mut self,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        // The type of the left side is its own, and only what has none takes it from the place.
        let left = match want.filter(|w| !self.c.has_error(*w)) {
            Some(want) => {
                let optional = match self.c.kind(want) {
                    Ty::Optional(_) => want,
                    _ => self.c.optional(want),
                };
                self.first_right(
                    a.span,
                    &[&|b| b.value(a, None), &|b| b.value(a, Some(optional))],
                )
            }
            None => self.value(a, want),
        };
        let left = self.without_refinement(left);
        if self.c.has_error(left.ty) {
            self.value(b, Some(TypeTable::ERROR));
            return self.error(span);
        }
        let Ty::Optional(inner) = *self.c.kind(left.ty) else {
            let shown = self.show(left.ty);
            let is_never = left.ty == TypeTable::NEVER;
            let result = self.result_parts(left.ty);
            let ty = result.map_or(left.ty, |(ok, _)| ok);
            let before = self.flow.fork();
            let other = self.value(b, (!is_never).then_some(ty));
            self.flow.back(before);
            if self.is_load(left.ty) {
                self.none_while_loading(left.ty, a.span);
                return self.error(span);
            }
            if !is_never && !self.without_other_value(a.span, span) {
                let text = self.c.text(a.span).to_string();
                let message = format!(
                    "this is a `{shown}`, which is never `none`, so `??` has nothing to replace"
                );
                let diagnostic = Diagnostic::error("type.not_optional", a.span, message);
                let value = format!("{}.value", self.as_object(a.span));
                self.report(self.is_never_none(diagnostic, &left, |d| match result {
                    Some(_) => d.fix(FixStatus::Likely, VALUE_OF, a.span, value),
                    None => d.fix(FixStatus::Likely, "remove the other value", span, text),
                }));
            }
            // With an optional after it, another `??` is right.
            let ty = match *self.c.kind(other.ty) {
                Ty::Optional(inner) if inner == ty => other.ty,
                _ => ty,
            };
            if ty != left.ty {
                return Expr::new(ExprKind::Error, ty, span);
            }
            return left;
        };
        let before = self.flow.fork();
        // With a value that is optional itself, `none` can be one.
        let is_double = matches!(self.c.kind(inner), Ty::Optional(_));
        // Only all branches together say whether an `if` or `match` is an optional itself.
        let is_choice = !self.is_flexible(b) && has_branches(b);
        let first = if is_choice || super::expr::can_be_none(b) && !is_double {
            left.ty
        } else {
            inner
        };
        // `some(1)` is an `int?` by itself, and a `float?` where that is expected.
        let as_inner = |this: &mut Self| {
            let value = this.value(b, Some(inner));
            match this.fits(value.ty, inner) || this.fits(value.ty, left.ty) {
                true => value,
                false => this.convert(value, inner, b.span),
            }
        };
        let mut right = match first == inner {
            // One of the branches can have an optional, or a lambda can give one, which is only seen there.
            true => self.first_right(
                b.span,
                &[&as_inner, &|this| this.value(b, Some(left.ty)), &|this| {
                    this.value(b, Some(inner))
                }],
            ),
            // `none` is a value of both here, so the branches don't say which one is meant.
            false if is_double => {
                self.first_right(b.span, &[&as_inner, &|this| this.value(b, Some(first))])
            }
            false => self.value(b, Some(first)),
        };
        // What is wrong there may have been an optional or not, so nothing is known about all of it.
        if has_errors(&right) {
            return self.error(span);
        }
        if let Some(tested) = tested_first(b)
            && self.c.underlying(right.ty) == TypeTable::BOOL
            && !self.fits(right.ty, inner)
        {
            self.report(coalesced_last(a, b, tested, &self.show(inner)));
            return self.error(span);
        }
        if self.c.has_error(right.ty) {
            // Whether the whole is an optional depends on it.
            return self.error(span);
        }
        let mut is_inner = right.ty == inner || first == inner;
        if is_choice && !is_inner && has_value(&right, is_double) {
            take_value(&mut right, inner);
            is_inner = true;
        }
        let (right, ty) = if is_inner && self.fits(right.ty, inner) {
            (self.convert(right, inner, b.span), inner)
        } else if self.fits(right.ty, left.ty) {
            (self.convert(right, left.ty, b.span), left.ty)
        } else {
            (self.convert(right, inner, b.span), inner)
        };
        let after = self.flow.fork();
        let is_never = matches!(right.kind, ExprKind::Convert(Conversion::FromNever, _));
        if is_never {
            self.flow.back(before);
        } else {
            self.flow.join(before.clone(), &[before, after]);
        }
        let local = self.temporary(inner, a.span);
        let value = Expr::new(ExprKind::Local(local), inner, a.span);
        let some = if ty == inner {
            value
        } else {
            Expr::new(
                ExprKind::Convert(Conversion::Wrap, Box::new(value)),
                ty,
                a.span,
            )
        };
        choose(left, local, some, right, ty, span)
    }

    /// `e?`
    pub(super) fn try_(&mut self, value: &'a ast::Expr, span: Span) -> Expr {
        let found = self.value(value, None);
        let found = self.without_refinement(found);
        let ty = found.ty;
        let mark = Span::new(span.file, span.end - 1, span.end);
        if self.c.has_error(ty) || ty == TypeTable::NEVER {
            return found;
        }
        if self.frame().in_defer {
            self.report(Diagnostic::error(
                "defer.leaves",
                mark,
                "code after `defer` can't leave the function, which `?` does if there is no value",
            ));
            return self.error(span);
        }
        let result = match (self.c.kind(ty), self.c.lang.result) {
            (Ty::Optional(inner), _) => (*inner, None),
            (Ty::Enum(id, args), Some(result)) if *id == result => (args[0], Some(args[1])),
            _ => {
                let shown = self.show(ty);
                let message = format!(
                    "this is a `{shown}`, which always has its value, so `?` has nothing to do"
                );
                let diagnostic = Diagnostic::error("try.type", mark, message);
                let passes_on = self.passes_on(None);
                let (status, way) = match self.item_or_none(&found) {
                    Some(way) => (FixStatus::Likely, passes_on.then_some(way)),
                    None => (FixStatus::Certain, None),
                };
                self.report(match way {
                    Some(way) => way.told(diagnostic),
                    None => diagnostic.fix(status, "remove the `?`", mark, ""),
                });
                return found;
            }
        };
        let (inner, error) = result;
        let Some(wrap) = self.leave_with(error, ty, mark) else {
            return Expr::new(ExprKind::Error, inner, span);
        };
        Expr::new(
            ExprKind::Try {
                value: Box::new(found),
                wrap,
            },
            inner,
            span,
        )
    }

    /// How the innermost function returns `none` or an error of a type: the case that wraps the error, if one does.
    fn leave_with(&mut self, error: Option<TyId>, ty: TyId, mark: Span) -> Option<Option<u32>> {
        let ret = match &self.frame().ret {
            Ret::Known(ret) => *ret,
            Ret::Open(_) if error.is_none() => {
                self.frame().returns_none.get_or_insert(mark);
                return Some(None);
            }
            Ret::Open(_) => {
                self.report(
                    Diagnostic::error(
                        "try.type",
                        mark,
                        "nothing says what this lambda returns, so `?` can't return the error",
                    )
                    .note("write the type where the lambda goes: `let load: () -> Result<int, string> = …`"),
                );
                return None;
            }
            Ret::Nothing => {
                self.report(Diagnostic::error(
                    "try.type",
                    mark,
                    "`?` returns from a function if there is no value, and this isn't in one",
                ));
                return None;
            }
        };
        if self.c.has_error(ret) {
            return None;
        }
        let returned = self.c.kind(self.c.underlying(ret)).clone();
        match (error, returned) {
            (None, Ty::Optional(_)) => {
                self.prove_left(None, ret, mark);
                return Some(None);
            }
            (Some(error), Ty::Enum(id, args)) if Some(id) == self.c.lang.result => {
                let wanted = args[1];
                if wanted == error {
                    self.prove_left(Some((error, wanted, None)), ret, mark);
                    return Some(None);
                }
                if let Ty::Enum(id, args) = self.c.kind(wanted).clone()
                    && let Some(case) = self.wrapping_case(id, &args, error)
                {
                    self.prove_left(Some((error, wanted, Some(case))), ret, mark);
                    return Some(Some(case));
                }
                // A type that isn't known could be the one.
                if let Ty::Enum(id, _) = *self.c.kind(wanted)
                    && self.has_unknown_case(id)
                {
                    return None;
                }
                let (from, to) = (self.show(error), self.show(wanted));
                self.report(
                    Diagnostic::error(
                        "try.type",
                        mark,
                        format!("`?` would return a `{from}` as the error, and the function gives a `{to}`"),
                    )
                    .note(if matches!(self.c.kind(wanted), Ty::Enum(..)) {
                        format!("exactly one case of `{to}` with a single `{from}` would take it")
                    } else {
                        format!("`map_error` makes a `{to}` of it first")
                    }),
                );
                return None;
            }
            _ => {}
        }
        let (from, to) = (self.show(ty), self.show(ret));
        let what = if error.is_none() {
            "`none`"
        } else {
            "the error"
        };
        let place = self.lambda_or_function();
        let message = if ret == TypeTable::VOID {
            format!("`?` returns {what}, and {place} has no result")
        } else {
            format!("`?` returns {what} of the `{from}`, and {place} gives a `{to}`")
        };
        let diagnostic = Diagnostic::error("try.type", mark, message);
        self.report(diagnostic.note(if error.is_none() {
            "`let x = … else { … }` says what happens without a value"
        } else {
            "`match` says what happens with an error"
        }));
        None
    }

    fn lambda_or_function(&self) -> &'static str {
        if self.frames.len() > 1 {
            "this lambda"
        } else {
            "this function"
        }
    }

    /// Reports it if what `?` returns isn't known to fit the refinement type `ret`, as at a `return`. An error comes with the type of
    /// errors that is returned, and the case of that which wraps it.
    fn prove_left(&mut self, error: Option<(TyId, TyId, Option<u32>)>, ret: TyId, mark: Span) {
        let Ty::Refined(id) = *self.c.kind(ret) else {
            return;
        };
        let base = self.c.underlying(ret);
        let (left, what) = match error {
            None => (Expr::new(ExprKind::None, base, mark), "`none`"),
            Some((error, wanted, wrap)) => {
                let mut value =
                    Expr::new(ExprKind::Local(self.temporary(error, mark)), error, mark);
                if let Some(case) = wrap {
                    value = Expr::new(ExprKind::Variant(case, vec![value]), wanted, mark);
                }
                let case = self.c.case_number(base, "error").unwrap_or(1);
                let left = Expr::new(ExprKind::Variant(case, vec![value]), base, mark);
                (left, "the error")
            }
        };
        let (reported, pending) = (self.c.diagnostics.len(), self.c.pending_proofs.len());
        self.convert(left, ret, mark);
        // What is returned isn't written anywhere, so the usual message has nothing to show.
        let name = self.c.program.refined[id].name;
        let condition = self.c.condition_text(id);
        let message = format!(
            "`?` returns {what}, and {} gives a `{name}`, which is only for `{condition}`",
            self.lambda_or_function()
        );
        for diagnostic in &mut self.c.diagnostics[reported..] {
            *diagnostic = Diagnostic::error(diagnostic.code, mark, message.clone());
        }
        for proof in &mut self.c.pending_proofs[pending..] {
            proof.otherwise = Diagnostic::error(proof.otherwise.code, mark, message.clone());
            proof.wrong.clone_from(&message);
        }
    }

    /// Reports the first `?` of a lambda that turns out to have no result.
    pub(super) fn nothing_to_leave_with(&mut self, mark: Span) {
        self.report(
            Diagnostic::error(
                "try.type",
                mark,
                "`?` returns `none`, and this lambda has no result",
            )
            .note("`let x = … else { … }` says what happens without a value"),
        );
    }

    /// Whether a case of an enum holds something of a type that isn't known.
    fn has_unknown_case(&mut self, id: EnumId) -> bool {
        let cases = self.c.program.enums[id].cases.clone();
        let mut parts = cases.iter().flat_map(|case| &case.payload);
        parts.any(|(_, ty)| self.c.is_unclear(*ty))
    }

    /// The only case with a single part of a type.
    fn wrapping_case(&mut self, id: EnumId, args: &[TyId], error: TyId) -> Option<u32> {
        let cases = self.c.program.enums[id].cases.clone();
        let mut found = None;
        for (i, case) in cases.iter().enumerate() {
            let [(_, ty)] = case.payload[..] else {
                continue;
            };
            if self.c.subst(ty, args, None) == error {
                if found.is_some() {
                    return None;
                }
                found = Some(i as u32);
            }
        }
        found
    }
}

/// What is `none` where something else stops the program.
struct OrNone {
    edit: Edit,
    note: String,
}

impl OrNone {
    fn told(self, diagnostic: Diagnostic) -> Diagnostic {
        let title = format!("use `{}`", self.edit.text);
        let diagnostic = diagnostic.note(self.note);
        diagnostic.fix_edits(FixStatus::Certain, title, vec![self.edit])
    }
}

/// `match found { case let x => some, case none => none }`
pub(super) fn choose(
    found: Expr,
    local: LocalId,
    some: Expr,
    none: Expr,
    ty: TyId,
    span: Span,
) -> Expr {
    let arms = vec![
        Arm {
            pattern: Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(local)))),
            guard: None,
            body: some,
        },
        Arm {
            pattern: Pattern::None,
            guard: None,
            body: none,
        },
    ];
    Expr::new(ExprKind::Match(Box::new(found), arms), ty, span)
}

/// Whether an expression has branches with values.
fn has_branches(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Paren(inner) => has_branches(inner),
        ast::ExprKind::If(_) | ast::ExprKind::Match(_) | ast::ExprKind::Block(_) => true,
        _ => false,
    }
}

/// Whether every branch of an optional is a value that was made an optional only because one is expected. In an optional of an optional,
/// `none` can be such a value.
fn has_value(e: &Expr, is_double: bool) -> bool {
    match &e.kind {
        ExprKind::Convert(Conversion::Wrap | Conversion::FromNever, _) => true,
        ExprKind::None => is_double,
        ExprKind::Block(_, Some(value)) => has_value(value, is_double),
        ExprKind::If(_, then, Some(other)) => {
            has_value(then, is_double) && has_value(other, is_double)
        }
        ExprKind::Match(_, arms) => arms.iter().all(|arm| has_value(&arm.body, is_double)),
        _ => e.ty == TypeTable::NEVER,
    }
}

/// Makes such an optional the value itself, which has the type `ty`.
fn take_value(e: &mut Expr, ty: TyId) {
    if e.ty == TypeTable::NEVER {
        return;
    }
    e.ty = ty;
    match &mut e.kind {
        ExprKind::Convert(Conversion::Wrap, value) => {
            let value = std::mem::replace(&mut **value, Expr::new(ExprKind::Error, ty, e.span));
            *e = value;
        }
        ExprKind::Block(_, Some(value)) => take_value(value, ty),
        ExprKind::If(_, then, Some(other)) => {
            take_value(then, ty);
            take_value(other, ty);
        }
        ExprKind::Match(_, arms) => {
            for arm in arms {
                take_value(&mut arm.body, ty);
            }
        }
        _ => {}
    }
}

/// What a test starts with that isn't in parentheses: `b` in `b > 3 && c`.
fn tested_first(e: &ast::Expr) -> Option<Span> {
    let mut first = e;
    while let ast::ExprKind::Is(a, _) | ast::ExprKind::Binary(_, a, _) = &first.kind {
        if let ast::ExprKind::Binary(op, ..) = &first.kind
            && !is_test(*op)
            && !matches!(op, ast::BinaryOp::And | ast::BinaryOp::Or)
        {
            break;
        }
        first = a;
    }
    (first.span != e.span).then_some(first.span)
}

/// `a ?? b > 3`, where `(a ?? b) > 3` is meant.
fn coalesced_last(a: &ast::Expr, b: &ast::Expr, tested: Span, inner: &str) -> Diagnostic {
    let edits = vec![
        Edit {
            span: a.span.at_start(),
            text: "(".into(),
        },
        Edit {
            span: tested.at_end(),
            text: ")".into(),
        },
    ];
    Diagnostic::error(
        "type.mismatch",
        b.span,
        format!("`??` takes all of this as the other value, which is a `bool` and not a `{inner}`"),
    )
    .fix_edits(FixStatus::Certain, "replace `none` first", edits)
}
