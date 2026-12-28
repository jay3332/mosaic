//! Places that a function changes for its caller: `soften(row, into: &next)`.
//!
//! In the intermediate representation a function changes only its first parameter in place. So a function with one `mutating`
//! parameter has that one in front, and with several they are the parts of a tuple. [`Checker::join_lent`] does the
//! same for the functions.
//!
//! ```text
//! sort(&names)              sort(inout names)
//! mix(&left, &right, 2)     { var both = (left, right); mix(inout both, 2); left = both.0; right = both.1 }
//! ```
//!
//! [`Checker::join_lent`]: crate::checker::Checker::join_lent

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Expr, ExprKind, FuncId, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TypeTable,
};
use mosaic_syntax::ast;

use super::Body;
use super::behind::block;
use super::infer::{Arg, Called};
use super::parts::Part;
use super::place::Use;
use crate::decl::Sig;

/// A place that a call lends.
pub(super) struct Lent {
    /// Reads it. Its positions have names already.
    pub read: Expr,
    pub place: Place,
    /// If it is in a part of a list.
    pub parts: Vec<Part>,
}

impl Lent {
    /// The place in the variable, and not in the copy of a part.
    fn outermost(&self) -> &Place {
        self.parts.first().map_or(&self.place, |part| part.place())
    }
}

impl<'a> Body<'_, 'a> {
    /// Compares the `&` in front of arguments with the parameters.
    pub(super) fn signs(&mut self, sig: &Sig, args: &mut [Arg<'a>], failed: &mut bool) {
        for arg in args {
            let Some(param) = arg.param.and_then(|param| sig.params.get(param)) else {
                continue;
            };
            let name = param.name;
            match (param.is_mutating, arg.lent) {
                (true, None) => {
                    let at = arg.value.span;
                    let diagnostic = if is_place(arg.value) {
                        Diagnostic::error(
                            "lend.missing",
                            at,
                            format!(
                                "`{name}` changes what it is given, so the call has to say `&`"
                            ),
                        )
                        .fix(
                            FixStatus::Certain,
                            "write `&`",
                            at.at_start(),
                            "&",
                        )
                    } else {
                        *failed = true;
                        Diagnostic::error(
                            "lend.place",
                            at,
                            format!("`{name}` changes a place of the caller, and this is a new value"),
                        )
                        .note("put it into a `var` before the call, and write `&` in front of its name")
                    };
                    self.report(diagnostic.label(param.span, "declared here"));
                    arg.lent = Some(at);
                }
                (false, Some(sign)) => {
                    // The parameters of function values and the parts of cases can be without names.
                    let message = match name.as_str() {
                        "" => "this value is only read, so there is no `&`".to_owned(),
                        name => format!("`{name}` only reads what it is given, so there is no `&`"),
                    };
                    self.report(
                        Diagnostic::error("lend.needless", sign, message)
                            .label(param.span, "declared here")
                            .fix(FixStatus::Certain, "remove `&`", sign, ""),
                    );
                    arg.lent = None;
                }
                _ => {}
            }
        }
    }

    /// Reads the place after a `&`.
    pub(super) fn lent_value(&mut self, value: &'a ast::Expr) -> Expr {
        let outer = self.assigning.replace(value.span);
        let read = self.expr(value, None);
        self.assigning = outer;
        read
    }

    /// Finds the place of an argument for a `mutating` parameter. The positions in it are evaluated now.
    pub(super) fn lend(
        &mut self,
        mut read: Expr,
        at: Span,
        name: Symbol,
        before: &mut Vec<Stmt>,
    ) -> Option<Lent> {
        // `signs` has said it when even the `&` was missing.
        let mut known = self.c.diagnostics.iter();
        let is_reported = known.any(|d| d.code == "lend.place" && d.span == at);
        if is_reported || self.c.has_error(read.ty) {
            return None;
        }
        let how = Use::Lend(name);
        let parts = self.copies_of_parts(&mut read, at, how, before)?;
        let place = self.place_with(read.clone(), at, how, false)?;
        if self.behind(&place, at, how)?.is_some() {
            self.report(
                Diagnostic::error("lend.place", at, "a place behind a `?.` can't be lent")
                    .note("take the value out with `if let`, lend that, and put it back"),
            );
            return None;
        }
        Some(Lent { read, place, parts })
    }

    /// Reports two places of a call that may be the same.
    fn places_meet(&mut self, all: &[Lent]) -> bool {
        for (i, one) in all.iter().enumerate() {
            for other in &all[i + 1..] {
                if meet(one.outermost(), other.outermost()) {
                    let (first, second) = (self.lent_text(one), self.lent_text(other));
                    self.lent_twice((one.read.span, first), (other.read.span, second));
                    return true;
                }
            }
        }
        false
    }

    /// Reports a place among the arguments of a call that may be in the optional in which the place at `read` is.
    pub(super) fn meets_lent(
        &mut self,
        optional: &Place,
        read: Span,
        lent: &[(usize, Option<Lent>)],
    ) -> bool {
        let mut lent = lent.iter().filter_map(|(_, lent)| lent.as_ref());
        let Some(other) = lent.find(|lent| meet(optional, lent.outermost())) else {
            return false;
        };
        let texts = (self.c.text(read).to_owned(), self.lent_text(other));
        self.lent_twice((read, texts.0), (other.read.span, texts.1));
        true
    }

    /// How a place is written. A call such as `grow(&items)` in a type lends `self` without saying it.
    fn lent_text(&self, lent: &Lent) -> String {
        let text = self.c.text(lent.read.span);
        let frame = self.frames.last().expect("code is in a function");
        match lent.place.root {
            PlaceRoot::Local(local)
                if lent.place.path.is_empty() && frame.locals[local].name == "self" =>
            {
                "self".to_owned()
            }
            _ => text.to_owned(),
        }
    }

    fn lent_twice(&mut self, (first, one): (Span, String), (second, other): (Span, String)) {
        let message = if one == other {
            format!("`{one}` is lent twice in one call")
        } else {
            format!("`{one}` and `{other}` may be the same place")
        };
        self.report(
            Diagnostic::error("lend.twice", second, message)
                .label(first, "lent here too")
                .note("change one after the other; two items change places with `xs.swap(i, j)`"),
        );
    }

    /// Calls a function that has `mutating` parameters. `this` is what it is called on: a value, or a place that it changes
    /// too. `before` has the positions of that place.
    pub(super) fn call_lending(
        &mut self,
        func: FuncId,
        this: This,
        mut called: Called,
        mut before: Vec<Stmt>,
        span: Span,
    ) -> Expr {
        let ret = called.ret;
        let mut all = Vec::new();
        let mut others = Vec::new();
        match this {
            This::None => {}
            This::Value(value) => others.push(self.name_value(value, &mut before)),
            This::Place(lent) => all.push(lent),
        }
        before.append(&mut called.before);
        let count = called.values.len();
        let is_lent = |i: usize| called.lent.iter().any(|(param, _)| *param == i);
        let values = std::mem::take(&mut called.values).into_iter().enumerate();
        let plain = values.filter(|(i, _)| !is_lent(*i)).map(|(_, value)| value);
        let plain: Vec<Expr> = plain.collect();
        debug_assert!(plain.len() <= count);
        for value in plain {
            others.push(self.name_value(value, &mut before));
        }
        self.add_contexts(func, &mut others, span);
        // They were read in the order of the call.
        called.lent.sort_by_key(|(param, _)| *param);
        for (_, lent) in called.lent {
            let Some(lent) = lent else {
                return Expr::new(ExprKind::Error, ret, span);
            };
            all.push(lent);
        }
        if self.places_meet(&all) {
            return Expr::new(ExprKind::Error, ret, span);
        }
        for lent in &all {
            if let PlaceRoot::Cell(cell) = lent.outermost().root {
                self.c.lent_states.push((func, cell, self.comp(), span));
            }
            self.take_parts(&lent.parts, &mut before);
        }
        let ends = ret == TypeTable::NEVER;
        let mut after = Vec::new();
        let place = if let [one] = &all[..] {
            let place = one.place.clone();
            self.changed(&place, span);
            place
        } else {
            // The copies are the parts of a tuple, and go back one after the other.
            let ty = Ty::Tuple(all.iter().map(|lent| lent.read.ty).collect());
            let ty = self.c.ty(ty);
            let local = self.temporary(ty, span);
            self.frame().locals[local].mutable = true;
            let reads = all.iter().map(|lent| lent.read.clone()).collect();
            before.push(Stmt {
                kind: StmtKind::Let(local, Expr::new(ExprKind::Tuple(reads), ty, span)),
                span,
            });
            for (i, lent) in all.iter().enumerate() {
                let whole = Expr::new(ExprKind::Local(local), ty, span);
                let part = ExprKind::Field(Box::new(whole), i as u32);
                let part = Expr::new(part, lent.read.ty, span);
                self.changed(&lent.place, span);
                after.push(Stmt {
                    kind: StmtKind::Assign(lent.place.clone(), part),
                    span,
                });
            }
            Place {
                root: PlaceRoot::Local(local),
                path: Vec::new(),
                ty,
            }
        };
        let kind = ExprKind::CallMut(func, called.type_args, Box::new(place), others);
        let value = self.done(Expr::new(kind, ret, span), span, &mut before);
        if !ends {
            before.append(&mut after);
            for lent in all {
                self.put_parts(lent.parts, span, &mut before);
            }
        }
        let mut whole = block(before, value, span);
        whole.ty = ret;
        whole
    }

    /// Reports a function with a `mutating` parameter that is used as a value.
    pub(super) fn is_lending(&mut self, func: FuncId, span: Span) -> bool {
        let is_lending = self.c.is_lending(func);
        if is_lending {
            let name = self.c.sig(func).name;
            self.report(
                Diagnostic::error(
                    "lend.value",
                    span,
                    format!(
                        "`{name}` changes a parameter, so it can only be called and not passed on"
                    ),
                )
                .note("pass a function that takes the value and gives the new one"),
            );
        }
        is_lending
    }
}

/// What a function is called on.
pub(super) enum This {
    None,
    Value(Expr),
    Place(Lent),
}

/// Whether something can be a place, by the way it is written.
fn is_place(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Name(_) | ast::ExprKind::SelfValue => true,
        ast::ExprKind::Member { object, .. } | ast::ExprKind::Index(object, _) => is_place(object),
        _ => false,
    }
}

/// Whether two places can be the same, or one a part of the other.
fn meet(one: &Place, other: &Place) -> bool {
    let differ = |a: &PlaceStep, b: &PlaceStep| match (a, b) {
        (PlaceStep::Field(a), PlaceStep::Field(b)) => a != b,
        (PlaceStep::Index(a), PlaceStep::Index(b)) | (PlaceStep::Key(a), PlaceStep::Key(b)) => {
            matches!((&a.kind, &b.kind), (ExprKind::Const(a), ExprKind::Const(b)) if a != b)
        }
        _ => false,
    };
    one.root == other.root && !one.path.iter().zip(&other.path).any(|(a, b)| differ(a, b))
}
