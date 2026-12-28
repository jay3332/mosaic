//! Positions in lists and texts: any whole number is one.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, IntTy, Stmt, StmtKind, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::call::after;
use super::ops::written_number;
use crate::decl::Sig;
use crate::text::is_inside;

impl<'a> Body<'_, 'a> {
    /// `a[i]` and `xs[a..<b]`
    pub(super) fn index(&mut self, of: Expr, index: &'a ast::Expr, span: Span) -> Expr {
        let count = self.c.fixed_count(of.ty);
        if let (Some(count), Some(at)) = (count, index.whole_number())
            && !(0..count).contains(&at)
        {
            let shown = self.show(of.ty);
            let mut diagnostic = Diagnostic::error(
                "list.outside",
                index.span,
                format!("a `{shown}` has no item {at}"),
            );
            if count > 0 {
                let last = count - 1;
                diagnostic = diagnostic.note(format!("its items are 0 to {last}"));
                if at == count || at == -1 {
                    let title = format!("take the last one, {last}");
                    diagnostic =
                        diagnostic.fix(FixStatus::Likely, title, index.span, last.to_string());
                }
            }
            self.report(diagnostic);
            return self.error(span);
        }
        let of = self.without_refinement(of);
        if let ast::ExprKind::Range { .. } = index.kind {
            match *self.c.kind(of.ty) {
                Ty::List(item) => return self.part_of_list(of, item, index, span),
                Ty::Str => {
                    self.part_of_text(of.span, index, span);
                    return self.error(span);
                }
                _ => {}
            }
        }
        match *self.c.kind(of.ty) {
            Ty::List(item) => {
                let index = self.position(index, Some(of.span));
                let Some(func) = self.c.lang.list_at else {
                    return self.error(span);
                };
                Expr::new(
                    ExprKind::Call(func, vec![item], vec![of, index]),
                    item,
                    span,
                )
            }
            Ty::Map(k, v) => {
                let key = self.check(index, k);
                let ty = self.c.optional(v);
                let Some(func) = self.c.lang.map_get else {
                    return self.error(span);
                };
                Expr::new(ExprKind::Call(func, vec![k, v], vec![of, key]), ty, span)
            }
            Ty::Error | Ty::Never => {
                self.value(index, Some(TypeTable::ERROR));
                self.error(span)
            }
            Ty::Optional(_)
                if self.is_entry(&of) && self.assigning.is_some_and(|a| is_inside(span, a)) =>
            {
                self.value(index, None);
                self.change_in_entry(of.span, index.span);
                self.error(span)
            }
            Ty::Str if self.assigning.is_some_and(|a| is_inside(span, a)) => {
                self.value(index, None);
                self.report(
                    Diagnostic::error(
                        "assign.target",
                        span,
                        "a part of a text isn't a place, so nothing can be assigned to it",
                    )
                    .note("a new text can be made of the parts that `slice(a, b)` gives, and assigned to all of it"),
                );
                self.error(span)
            }
            _ => {
                self.value(index, None);
                let shown = self.show(of.ty);
                let mut diagnostic = Diagnostic::error(
                    "type.operator",
                    span,
                    format!("`[ ]` gives an item of a list or map, and this is a `{shown}`"),
                );
                diagnostic = match self.c.kind(of.ty) {
                    Ty::Str => diagnostic.note(
                        "`chars()` gives the characters, and `slice(a, b)` a part of the text",
                    ),
                    Ty::Optional(_) => {
                        diagnostic.note("`?.` or `if let` take care of `none` first")
                    }
                    Ty::Tuple(_) => {
                        diagnostic.note("the parts of a tuple are `.0`, `.1` and so on")
                    }
                    _ => diagnostic,
                };
                self.report(diagnostic);
                self.error(span)
            }
        }
    }

    /// `text[1..3]`
    fn part_of_text(&mut self, of: Span, index: &'a ast::Expr, span: Span) {
        self.value(index, None);
        let mut diagnostic = Diagnostic::error(
            "type.operator",
            index.span,
            "`[a..<b]` is for lists, and a part of a text comes from `slice`",
        );
        if let ast::ExprKind::Range {
            exclusive,
            start,
            end,
        } = &index.kind
        {
            let (start, end) = (self.c.text(start.span), self.c.text(end.span));
            let end = match (exclusive, end.parse::<u32>()) {
                (true, _) => end.to_owned(),
                (false, Ok(end)) => (u64::from(end) + 1).to_string(),
                (false, Err(_)) => format!("{end} + 1"),
            };
            let place = Span::new(span.file, of.end, span.end);
            diagnostic = diagnostic
                .note("`slice(a, b)` gives the part from `a` up to but not including `b`")
                .fix(
                    FixStatus::Certain,
                    "take the part with `slice`",
                    place,
                    format!(".slice({start}, {end})"),
                );
        }
        self.report(diagnostic);
    }

    /// Checks a position, and gives it as an `int`. One that no `int` holds becomes the nearest `int`, which is outside of
    /// every list as well. `of` is where the list stands, if that is known.
    pub(super) fn position(&mut self, e: &'a ast::Expr, of: Option<Span>) -> Expr {
        let value = self.value(e, Some(TypeTable::INT));
        let value = self.without_refinement(value);
        if let ast::ExprKind::Unary(ast::UnaryOp::Neg, distance) = &e.kind
            && matches!(distance.kind, ast::ExprKind::Number(_))
            && let Some(at @ ..=-1) = written_number(&value)
        {
            self.counted_from_the_end(e.span, distance.span, at, of);
        }
        let Ty::Int(from) = *self.c.kind(value.ty) else {
            return self.convert(value, TypeTable::INT, e.span);
        };
        let ((least, greatest), (low, high)) = (from.range(), IntTy::I32.range());
        if low <= least && greatest <= high {
            return self.convert(value, TypeTable::INT, e.span);
        }
        let span = e.span;
        let mut before: Vec<Stmt> = Vec::new();
        let value = self.name_value(value, &mut before);
        let ty = value.ty;
        let narrow = Conversion::IntToInt;
        let mut position = expr(
            ExprKind::Convert(narrow, Box::new(value.clone())),
            TypeTable::INT,
            span,
        );
        let ends = [
            (BinaryOp::Lt, low, least < low),
            (BinaryOp::Gt, high, high < greatest),
        ];
        for (op, end, is_possible) in ends {
            if !is_possible {
                continue;
            }
            let end = |ty| expr(ExprKind::Const(Const::Int(end)), ty, span);
            let is_outside = ExprKind::Binary(op, Box::new(value.clone()), Box::new(end(ty)));
            let choice = ExprKind::If(
                Box::new(expr(is_outside, TypeTable::BOOL, span)),
                Box::new(end(TypeTable::INT)),
                Some(Box::new(position)),
            );
            position = expr(choice, TypeTable::INT, span);
        }
        debug_assert!(before.iter().all(|s| matches!(s.kind, StmtKind::Let(..))));
        after(before, position)
    }

    /// `xs[-1]`, which is the last item in Python.
    fn counted_from_the_end(&mut self, span: Span, distance: Span, at: i128, of: Option<Span>) {
        let mut diagnostic = Diagnostic::warning(
            "list.negative",
            span,
            format!("positions are counted from 0 at the beginning, so nothing is at `{at}`"),
        );
        // What stands in front is written a second time, so it has to be short, and without a call.
        let list = of.map(|of| self.c.text(of)).filter(|text| {
            let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
            text.len() <= 40 && text.chars().all(is_plain)
        });
        match list {
            Some(list) => {
                let position = format!("{list}.count - {}", self.c.text(distance));
                diagnostic =
                    diagnostic.fix(FixStatus::Likely, "count from the end", span, position);
            }
            None => {
                diagnostic = diagnostic.note("the last one is at `count - 1`");
            }
        }
        if at == -1 {
            diagnostic = diagnostic.note("`last` gives the last one, or `none` if there is none");
        }
        self.report(diagnostic);
    }

    /// Checks an argument whose parameter has the type `ty`.
    pub(super) fn check_argument(
        &mut self,
        sig: &Sig,
        param: usize,
        e: &'a ast::Expr,
        ty: TyId,
    ) -> Expr {
        if self.is_position(sig, param) {
            self.position(e, None)
        } else {
            self.check(e, ty)
        }
    }

    /// Whether a parameter is a position in a list or text: those of `get`, `slice`, `insert` and `remove`.
    fn is_position(&self, sig: &Sig, param: usize) -> bool {
        let of = &sig.params[param];
        let is_named = matches!(of.name.as_str(), "index" | "start" | "end" | "at");
        is_named
            && of.ty == TypeTable::INT
            && self.c.project.is_std(of.span.file)
            && sig
                .this
                .is_some_and(|ty| matches!(self.c.kind(ty), Ty::List(_) | Ty::Str))
    }
}

fn expr(kind: ExprKind, ty: TyId, span: Span) -> Expr {
    Expr::new(kind, ty, span)
}
