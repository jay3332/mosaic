//! What is certain about the numbers of a program: which checks can't fail, and between which bounds an integer is.
//!
//! ```
//! # use mosaic_ir::{builder::*, proofs::Proofs, *};
//! # let mut b = Builder::new();
//! # let f = b.func("f", &[("x", TypeTable::INT)], TypeTable::INT, |f| add(f.param(0), int(1)));
//! # let program = b.finish();
//! let proofs = Proofs::of(&program);
//! let FuncBody::Expr(sum) = &program.funcs[f].body else { panic!() };
//! assert!(!proofs.is_safe(sum)); // `x + 1` stops for the greatest `int`
//! ```
//!
//! # Asking
//!
//! Everything is looked up by the address of a part of the program that the proofs were made from, so ask before the program is
//! changed, which the borrow makes sure of. About a copy of an expression nothing is known. The answers are for every time that
//! this part of the program runs, in every run.
//!
//! | Question | Answer |
//! |---|---|
//! | [`Proofs::is_safe`] | the operation that an expression is can't stop the program |
//! | [`Proofs::is_index_safe`] | an index in the path of a [`crate::Place`] is in its list |
//! | [`Proofs::is_update_safe`] | the arithmetic of `place += e` can't stop |
//! | [`Proofs::range`], [`Proofs::updated`] | bounds of an integer |
//! | [`Proofs::count`] | bounds of the number of items or characters |
//! | [`Proofs::truth`], [`Proofs::is_some`] | a `bool` or an optional is always the same |
//! | [`Proofs::runs`] | false for code that never runs, such as the `panic` in `xs.first ?? panic("empty")` after `xs.push(x)` |
//!
//! # What a proof stands on
//!
//! A proof may use a check that comes before it: after `xs[i]`, a second `xs[i]` needs no check, because the program would have
//! stopped at the first. So a backend that leaves out checks has to keep all others, and in their order. That is what the
//! language wants anyway.
//!
//! It may also use that only this program writes to its fields and cells. When state is kept while the program is exchanged for
//! another one, as in hot reload, or comes from outside in some other way, the proofs about the new program don't hold for it.
//! Then ask nothing. Properties of exported components, results of foreign functions and decoded values are known to come from
//! outside.
//!
//! Codes and functions of a component are looked at each on its own, with what its cells can hold at any time. What a `for`, a
//! `match` or an `if let` in a view gives a name to is known as well, but not the conditions of the views around a code: in
//! `if n > 0 { Text("{12 / n}") }`, the division keeps its check.

mod arith;
mod calls;
mod changed;
mod cond;
mod eval;
mod facts;
mod join;
mod known;
mod record;
mod scan;
mod steps;
mod value;
mod views;
mod whole;
mod widen;

use record::{Check, Finding, Record};

use crate::{
    BinaryOp, Const, Dim, Expr, ExprKind, FuncBody, IntTy, Program, Stmt, StmtKind, Ty, TyId,
    UnaryOp, intrinsics, types_util::underlying,
};

/// Least and greatest value of an integer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Range {
    /// It is never below this.
    pub least: i128,
    /// It is never above this.
    pub greatest: i128,
}

impl Range {
    /// Every number of a type.
    pub const fn of(ty: IntTy) -> Self {
        let (least, greatest) = ty.range();
        Self { least, greatest }
    }
    /// Whether all of these numbers are from `least` to `greatest`.
    pub const fn is_within(self, least: i128, greatest: i128) -> bool {
        least <= self.least && self.greatest <= greatest
    }
    /// The only number there is, if there is one.
    pub const fn single(self) -> Option<i128> {
        if self.least == self.greatest {
            Some(self.least)
        } else {
            None
        }
    }
}

/// What is certain about the parts of one program. See the [module](self).
pub struct Proofs<'p> {
    program: &'p Program,
    record: Record<'p>,
}

impl<'p> Proofs<'p> {
    /// Finds out what it can about a whole program, which must be the result of [`crate::mono`].
    pub fn of(program: &'p Program) -> Self {
        Self {
            program,
            record: whole::analyze(program),
        }
    }

    /// Whether the operation that `e` itself is can't stop the program: arithmetic, a shift, `-`, a conversion, or a call of
    /// a function of the library that checks something, such as `list.at` (`xs[i]`), `list.remove`, `float.fixed`.
    /// What its operands do is another question, and so is what the code of a cell does when it is read here. False for calls of
    /// everything else that can stop. True for operations that never stop, and for code that [never runs](Self::runs).
    /// For `/` and `%`, this includes that the divisor isn't 0, which its [range](Self::range) can't always say. The least
    /// number of a type `% -1` is 0 in the language and doesn't stop.
    pub fn is_safe(&self, e: &Expr) -> bool {
        let is_integer = |e: &Expr| self.of_type(e.ty).is_some();
        let is_checked = match &e.kind {
            ExprKind::Unary(UnaryOp::Neg, _) => is_integer(e),
            ExprKind::Binary(
                BinaryOp::Add
                | BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Rem
                | BinaryOp::Shl
                | BinaryOp::Shr,
                a,
                b,
            ) => is_integer(e) || (is_integer(a) && is_integer(b)),
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => {
                match &self.program.funcs[*func].body {
                    FuncBody::Intrinsic(name) => intrinsics::info(name.as_str()).stops,
                    _ => true,
                }
            }
            ExprKind::CallValue(..)
            | ExprKind::CallTrait { .. }
            | ExprKind::CallService(..)
            | ExprKind::CheckRefined(..)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::Emit(..)
            | ExprKind::Panic(_)
            | ExprKind::Render(_)
            | ExprKind::SpecCall(..)
            | ExprKind::Error => true,
            _ => false,
        };
        !is_checked || self.find(e).is_some_and(|f| f.check == Check::Safe) || !self.runs(e)
    }

    /// Whether the index of a [`crate::PlaceStep::Index`] is in its list at the moment when the place is followed.
    pub fn is_index_safe(&self, index: &Expr) -> bool {
        self.find(index).is_some_and(|f| f.index == Check::Safe) || !self.runs(index)
    }

    /// Whether the arithmetic of a [`crate::StmtKind::AssignOp`] can't stop the program.
    pub fn is_update_safe(&self, s: &Stmt) -> bool {
        let found = self.record.of_step(s);
        found.is_some_and(|f| f.check == Check::Safe)
            || matches!(&s.kind, StmtKind::AssignOp(_, _, value) if !self.runs(value))
    }

    /// Bounds of the value of an expression whose type is an integer, a refinement of one, or [`Dim::Bytes`]. `None` for other
    /// types.
    pub fn range(&self, e: &Expr) -> Option<Range> {
        let all = self.of_type(e.ty)?;
        if let ExprKind::Const(Const::Int(value)) = e.kind {
            return Some(Range {
                least: value,
                greatest: value,
            });
        }
        Some(within(self.find(e), all))
    }

    /// Bounds of what a [`crate::StmtKind::AssignOp`] on an integer stores.
    pub fn updated(&self, s: &Stmt) -> Option<Range> {
        match &s.kind {
            StmtKind::AssignOp(_, place, _) => {
                Some(within(self.record.of_step(s), self.of_type(place.ty)?))
            }
            _ => None,
        }
    }

    /// Bounds of the number of items of a list, map or set, or of characters of a string.
    pub fn count(&self, e: &Expr) -> Option<Range> {
        let ty = self.program.types.get(underlying(self.program, e.ty));
        if !matches!(ty, Ty::List(_) | Ty::Set(_) | Ty::Map(..) | Ty::Str) {
            return None;
        }
        let all = match &e.kind {
            ExprKind::Const(Const::Str(s)) => {
                let count = s.as_str().chars().count() as i128;
                Range {
                    least: count,
                    greatest: count,
                }
            }
            _ => Range {
                least: 0,
                greatest: IntTy::I32.range().1,
            },
        };
        Some(within(self.find(e), all))
    }

    /// The value of a `bool` that is always the same.
    pub fn truth(&self, e: &Expr) -> Option<bool> {
        if let ExprKind::Const(Const::Bool(value)) = e.kind {
            return Some(value);
        }
        self.choice(e, Ty::Bool)
    }

    /// Whether an optional always has a value (`Some(true)`) or never (`Some(false)`).
    pub fn is_some(&self, e: &Expr) -> Option<bool> {
        let ty = self.program.types.get(e.ty);
        self.choice(e, ty.clone())
            .filter(|_| matches!(ty, Ty::Optional(_)))
    }

    /// False when this expression is never evaluated.
    pub fn runs(&self, e: &Expr) -> bool {
        !self.record.is_never(e)
    }

    fn choice(&self, e: &Expr, ty: Ty) -> Option<bool> {
        if *self.program.types.get(underlying(self.program, e.ty)) != ty {
            return None;
        }
        match self.find(e)?.choices {
            (false, true) => Some(true),
            (true, false) => Some(false),
            _ => None,
        }
    }

    fn find(&self, e: &Expr) -> Option<&Finding> {
        self.record.of(e)
    }

    fn of_type(&self, ty: TyId) -> Option<Range> {
        match self.program.types.get(underlying(self.program, ty)) {
            Ty::Int(ty) => Some(Range::of(*ty)),
            Ty::Dim(Dim::Bytes) => Some(Range::of(IntTy::I64)),
            _ => None,
        }
    }
}

fn within(found: Option<&Finding>, all: Range) -> Range {
    match found.map(|f| f.range) {
        Some((least, greatest)) if least <= greatest => Range {
            least: least.max(all.least),
            greatest: greatest.min(all.greatest),
        },
        _ => all,
    }
}
