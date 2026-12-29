//! Parts of lists: `xs[a..<b]`. As a value it is a call of `List.part` in the library. Where it changes, its new items go back with
//! `List.set_part`:
//!
//! ```text
//! xs[a..<b] = ys            xs.set_part(a, b, ys)
//! xs[a..<b].swap(0, 1)      { var part = xs.part(a, b); part.swap(0, 1); xs.set_part(a, b, part) }
//! ```

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{
    BinaryOp, Const, Expr, ExprKind, FuncId, IntTy, LocalId, Place, PlaceRoot, Stmt, StmtKind,
    TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::behind::block;
use super::infer::Called;
use super::place::Use;
use crate::effects::EffectKind;

/// A part of a list that is changed as a copy, and then goes back.
pub(super) struct Part {
    /// The list.
    place: Place,
    from: Expr,
    to: Expr,
    /// What the copy starts with.
    value: Expr,
    copy: LocalId,
}

impl Part {
    pub fn place(&self) -> &Place {
        &self.place
    }
}

impl<'a> Body<'_, 'a> {
    /// `xs[a..<b]` and `xs[a..b]`, where `of` is a list.
    pub(super) fn part_of_list(
        &mut self,
        of: Expr,
        item: TyId,
        range: &'a ast::Expr,
        span: Span,
    ) -> Expr {
        let ast::ExprKind::Range {
            exclusive,
            start,
            end,
        } = &range.kind
        else {
            return self.error(span);
        };
        let from = self.position(start, Some(of.span));
        let mut to = self.position(end, Some(of.span));
        if !exclusive {
            to = self.position_behind(to);
        }
        let ty = of.ty;
        let Some(func) = self.c.func_named(ty, "part") else {
            return self.error(span);
        };
        self.effect(EffectKind::Call(func), span);
        let call = ExprKind::Call(func, vec![item], vec![of, from, to]);
        Expr::new(call, ty, span)
    }

    /// The position behind another one. The largest `int` stays as it is: no list has an item there, so `part` stops for it.
    fn position_behind(&mut self, last: Expr) -> Expr {
        let (ty, at) = (last.ty, last.span);
        let (_, largest) = IntTy::I32.range();
        let constant = |n| Expr::new(ExprKind::Const(Const::Int(n)), ty, at);
        if let ExprKind::Const(Const::Int(last)) = last.kind {
            return constant(largest.min(last + 1));
        }
        let last = match self.c.lang.min {
            Some(min) => {
                self.effect(EffectKind::Call(min), at);
                let values = vec![last, constant(largest - 1)];
                Expr::new(ExprKind::Call(min, vec![ty], values), ty, at)
            }
            None => last,
        };
        let next = ExprKind::Binary(BinaryOp::Add, Box::new(last), Box::new(constant(1)));
        Expr::new(next, ty, at)
    }

    /// Whether a value is `xs[a..<b]`.
    pub(super) fn is_part(&self, value: &Expr) -> bool {
        match &value.kind {
            ExprKind::Call(func, _, values) if values.len() == 3 => {
                self.c.func_named(values[0].ty, "part") == Some(*func)
            }
            _ => false,
        }
    }

    /// Whether a place is in a part of a list, or is one.
    pub(super) fn is_in_part(&self, read: &Expr) -> bool {
        match &read.kind {
            ExprKind::Field(of, _) | ExprKind::Convert(_, of) => self.is_in_part(of),
            ExprKind::Call(func, _, values)
                if [self.c.lang.list_at, self.c.lang.map_get].contains(&Some(*func)) =>
            {
                self.is_in_part(&values[0])
            }
            _ => self.is_part(read),
        }
    }

    /// Makes an expression that reads a place in a part of a list read it in a copy of the part. All positions are evaluated first,
    /// in `before`. Adds the parts from the outermost to the innermost, and gives `None` if one can't change, which is reported.
    pub(super) fn copies_of_parts(
        &mut self,
        read: &mut Expr,
        whole: Span,
        how: Use,
        before: &mut Vec<Stmt>,
    ) -> Option<Vec<Part>> {
        let mut parts = Vec::new();
        self.copies_in(read, whole, how, before, &mut parts)?;
        self.name_positions(read, before);
        Some(parts)
    }

    fn copies_in(
        &mut self,
        read: &mut Expr,
        whole: Span,
        how: Use,
        before: &mut Vec<Stmt>,
        parts: &mut Vec<Part>,
    ) -> Option<()> {
        let is_part = self.is_part(read);
        let (ty, span) = (read.ty, read.span);
        match &mut read.kind {
            ExprKind::Field(of, _) | ExprKind::Convert(_, of) => {
                self.copies_in(of, whole, how, before, parts)
            }
            ExprKind::Call(_, _, values) if is_part => {
                self.copies_in(&mut values[0], whole, how, before, parts)?;
                self.name_positions(&mut values[0], before);
                for position in &mut values[1..] {
                    let nothing = Expr::new(ExprKind::Error, position.ty, position.span);
                    let value = std::mem::replace(position, nothing);
                    *position = self.name_value(value, before);
                }
                let (list, from, to) = (values[0].clone(), values[1].clone(), values[2].clone());
                let place = self.list_of_part(list, whole, how)?;
                let copy = self.temporary(ty, span);
                self.frame().locals[copy].mutable = true;
                let value = std::mem::replace(read, Expr::new(ExprKind::Local(copy), ty, span));
                parts.push(Part {
                    place,
                    from,
                    to,
                    value,
                    copy,
                });
                Some(())
            }
            ExprKind::Call(func, _, values)
                if [self.c.lang.list_at, self.c.lang.map_get].contains(&Some(*func)) =>
            {
                self.copies_in(&mut values[0], whole, how, before, parts)
            }
            _ => Some(()),
        }
    }

    /// The place of a list, a part of which changes.
    fn list_of_part(&mut self, list: Expr, whole: Span, how: Use) -> Option<Place> {
        let place = self.place_with(list, whole, how, false)?;
        if self.behind(&place, whole, how)?.is_none() {
            return Some(place);
        }
        self.report(
            Diagnostic::error(
                "assign.target",
                whole,
                "a part of a list that is behind a `?.` can't be changed in its place",
            )
            .note("take the list out with `if let`, change it, and put it back"),
        );
        None
    }

    /// Takes the copies.
    pub(super) fn take_parts(&mut self, parts: &[Part], out: &mut Vec<Stmt>) {
        for part in parts {
            out.push(Stmt {
                span: part.value.span,
                kind: StmtKind::Let(part.copy, part.value.clone()),
            });
        }
    }

    /// Puts the copies back, the innermost first.
    pub(super) fn put_parts(&mut self, parts: Vec<Part>, span: Span, out: &mut Vec<Stmt>) {
        for part in parts.into_iter().rev() {
            let items = Expr::new(ExprKind::Local(part.copy), part.value.ty, span);
            out.extend(self.set_part(part.place, vec![part.from, part.to, items], span));
        }
    }

    /// `xs[a..<b] = items`: gives the items of a part of the list at a place, after its two positions.
    fn set_part(&mut self, place: Place, values: Vec<Expr>, span: Span) -> Option<Stmt> {
        let func = self.c.func_named(place.ty, "set_part")?;
        let item = self.item_type(place.ty)?;
        self.effect(EffectKind::Call(func), span);
        self.wrote(&place, span);
        self.mutated(&place, func, &values);
        let call = ExprKind::CallMut(func, vec![item], Box::new(place), values);
        Some(Stmt {
            kind: StmtKind::Expr(Expr::new(call, TypeTable::VOID, span)),
            span,
        })
    }

    /// `target = value`, where the target is a part of a list or in one.
    pub(super) fn assign_part(
        &mut self,
        mut read: Expr,
        target: &'a ast::Expr,
        value: &'a ast::Expr,
        span: Span,
    ) -> Vec<Stmt> {
        let is_whole = self.is_part(&read);
        let at = target.span;
        let mut out = Vec::new();
        // For the whole part nothing has to be copied: the new items go to their places.
        let mut positions = Vec::new();
        let found = match &mut read.kind {
            ExprKind::Call(_, _, values) if is_whole => {
                let parts = self.copies_of_parts(&mut values[0], at, Use::Assign, &mut out);
                for position in values.drain(1..) {
                    positions.push(self.name_value(position, &mut out));
                }
                let list = values.remove(0);
                parts.and_then(|p| Some((self.list_of_part(list, at, Use::Assign)?, p)))
            }
            _ => {
                let parts = self.copies_of_parts(&mut read, at, Use::Assign, &mut out);
                parts.and_then(|p| Some((self.place_with(read, at, Use::Assign, true)?, p)))
            }
        };
        let Some((place, parts)) = found else {
            self.expr(value, Some(TypeTable::ERROR));
            return Vec::new();
        };
        let value = self.check(value, place.ty);
        let value = self.name_value(value, &mut out);
        self.take_parts(&parts, &mut out);
        if is_whole {
            positions.push(value);
            out.extend(self.set_part(place, positions, span));
        } else {
            out.push(Stmt {
                kind: StmtKind::Assign(place, value),
                span,
            });
        }
        self.put_parts(parts, span, &mut out);
        out
    }

    /// `target += value`, where the target is in a part of a list.
    pub(super) fn change_in_part(
        &mut self,
        mut read: Expr,
        target: &'a ast::Expr,
        op: ast::BinaryOp,
        value: &'a ast::Expr,
        span: Span,
    ) -> Vec<Stmt> {
        let mut out = Vec::new();
        let is_whole = self.is_part(&read);
        let parts = self.copies_of_parts(&mut read, target.span, Use::Change, &mut out);
        let reported = self.c.diagnostics.len();
        let effects = self.frame().effects.len();
        let whole = self.binary_with(op, read.clone(), target, value, span);
        let has_effects = self.frame().effects.len() > effects;
        if is_whole {
            // What adds to a list would stop here.
            for diagnostic in &mut self.c.diagnostics[reported..] {
                diagnostic.fixes.clear();
                diagnostic
                    .notes
                    .push("a part of a list keeps its count; `insert_all` and `append` add items to the list".into());
            }
        }
        let mut value = self.convert(whole, read.ty, span);
        let Some(parts) = parts else {
            return Vec::new();
        };
        let Some(place) = self.place_with(read, target.span, Use::Change, false) else {
            return Vec::new();
        };
        self.take_parts(&parts, &mut out);
        if has_effects {
            // The new value was worked out with the old one from these copies, and may have changed the list meanwhile.
            value = self.name_value(value, &mut out);
            for part in &parts {
                let copy = Place {
                    root: PlaceRoot::Local(part.copy),
                    path: Vec::new(),
                    ty: part.value.ty,
                };
                out.push(Stmt {
                    kind: StmtKind::Assign(copy, part.value.clone()),
                    span: part.value.span,
                });
            }
        }
        out.push(Stmt {
            kind: StmtKind::Assign(place, value),
            span,
        });
        self.put_parts(parts, span, &mut out);
        out
    }

    /// A call of a mutating function on something in a part of a list. `before` has the positions.
    pub(super) fn call_in_parts(
        &mut self,
        func: FuncId,
        place: Place,
        parts: Vec<Part>,
        called: Called,
        mut before: Vec<Stmt>,
        span: Span,
    ) -> Expr {
        before.extend(called.before);
        let values = called.values.into_iter();
        let values = values.map(|v| self.name_value(v, &mut before)).collect();
        self.take_parts(&parts, &mut before);
        let kind = ExprKind::CallMut(func, called.type_args, Box::new(place), values);
        let ends = called.ret == TypeTable::NEVER;
        let value = self.done(Expr::new(kind, called.ret, span), span, &mut before);
        if !ends {
            self.put_parts(parts, span, &mut before);
        }
        let mut whole = block(before, value, span);
        whole.ty = called.ret;
        whole
    }
}
