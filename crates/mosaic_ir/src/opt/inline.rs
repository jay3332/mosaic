//! Decides which calls are replaced by the function's body.

use mosaic_base::{Idx, IndexVec};

use super::shape::block;
use super::simplify::Body;
use super::tail::{can_be_part, without_returns};
use super::value::is_scalar;
use crate::{
    Expr, ExprKind, FuncBody, FuncId, Local, LocalId, Stmt, StmtKind,
    visit::{VisitorMut, write},
};

/// How many functions may be inlined into each other.
const DEEPEST: u32 = 8;

/// The body of a function, ready to become part of another. The first locals are its captures and parameters.
pub(super) struct Inlined {
    pub locals: IndexVec<LocalId, Local>,
    pub body: Expr,
}

impl Body<'_> {
    /// The body of `func` if a call with these arguments should be replaced by it. `is_value` when a known function value is called.
    pub fn inlined(&mut self, func: FuncId, args: &[Expr], is_value: bool) -> Option<Inlined> {
        let (budget, facts) = (&self.cx.budget, self.cx.facts.funcs[func]);
        let f = &self.cx.program.funcs[func];
        let FuncBody::Expr(body) = &f.body else {
            return None;
        };
        if f.is_async
            || f.inout_self
            || self.cx.stays(f)
            || facts.recursive
            || facts.on_cards
            || (f.captures > 0 && !is_value)
            || self.depth >= DEEPEST
            || facts.size > self.room
        {
            return None;
        }
        // A call costs about as much as its arguments, so something that isn't larger is always worth it.
        let most = if is_value {
            budget.higher
        } else {
            budget.small + args.len() as u32
        };
        let fits = facts.size <= most
            || (facts.mentions == 1 && facts.size <= budget.once)
            || (facts.size <= budget.higher && self.removes_closure(args));
        if !fits {
            return None;
        }
        let body = without_returns(body.clone(), f.ret)?;
        self.room -= facts.size;
        Some(Inlined {
            locals: f.locals.clone(),
            body,
        })
    }

    /// What a call gives whatever else its arguments are, because a function value among them always gives the same: `false` for
    /// `xs.any(x => false)`.
    pub fn always(&self, func: FuncId, args: &[Expr]) -> Option<Expr> {
        let (f, facts) = (&self.cx.program.funcs[func], self.cx.facts.funcs[func]);
        let FuncBody::Expr(body) = &f.body else {
            return None;
        };
        let same: Vec<_> = args.iter().map(|arg| self.same_result(arg)).collect();
        if same.iter().all(Option::is_none)
            || f.owner.is_some()
            || !facts.pure
            || facts.recursive
            || facts.on_cards
            || facts.size > self.cx.budget.higher
            || !args.iter().all(|arg| self.droppable(arg))
        {
            return None;
        }
        let (mut locals, mut body) = (f.locals.clone(), body.clone());
        Same(&same).expr(&mut body);
        super::run_body(self.cx, &mut locals, args.len(), None, &mut body);
        without_returns(body, f.ret).filter(is_scalar)
    }

    /// The constant that a function value gives whenever it is called.
    fn same_result(&self, e: &Expr) -> Option<Expr> {
        match &self.cx.program.funcs[self.closure(e)?].body {
            FuncBody::Expr(body) if is_scalar(body) => Some(body.clone()),
            _ => None,
        }
    }

    /// Whether an argument is a function value whose call can be replaced by its body in turn.
    fn removes_closure(&self, args: &[Expr]) -> bool {
        args.iter().filter_map(|a| self.closure(a)).any(|func| {
            let (f, facts) = (&self.cx.program.funcs[func], self.cx.facts.funcs[func]);
            !f.is_async
                && !facts.recursive
                && facts.size <= self.cx.budget.higher
                && can_be_part(&f.body)
        })
    }
}

/// Puts constants in place of the calls of parameters, by their numbers.
struct Same<'a>(&'a [Option<Expr>]);

impl VisitorMut for Same<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let ExprKind::CallValue(callee, args) = &mut e.kind else {
            return;
        };
        let ExprKind::Local(id) = callee.kind else {
            return;
        };
        let Some(Some(value)) = self.0.get(id.index()) else {
            return;
        };
        let steps = std::mem::take(args).into_iter().map(|arg| Stmt {
            span: arg.span,
            kind: StmtKind::Expr(arg),
        });
        *e = block(steps.collect(), Some(value.clone()), e.ty, e.span);
    }
}
