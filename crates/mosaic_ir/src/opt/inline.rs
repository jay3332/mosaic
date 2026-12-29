//! Decides which calls are replaced by the function's body.

use mosaic_base::IndexVec;

use super::simplify::Body;
use super::tail::{can_be_part, without_returns};
use crate::{Expr, FuncBody, FuncId, Local, LocalId};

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
