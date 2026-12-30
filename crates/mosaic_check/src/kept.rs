//! Which lambdas are used at once, and which can still be there when the variables that they have copied change.
//!
//! `xs.map(x => x * n)` uses its lambda and forgets it, so it doesn't matter that `n` changes later. The rule only looks at
//! the head of the function that is called, and at whether it is pure, so that a change of its code changes nothing for
//! those who call it. It is in *Lambdas* in chapter 5 of the specification.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Expr, ExprKind, FuncBody, LocalId, Program, Ty, TyId, TypeTable};

use crate::checker::Checker;
use crate::hash::Set;

/// A warning about a variable that gets another value after lambdas have copied it.
#[derive(Clone)]
pub(crate) struct PendingStale {
    /// The functions between the variable and the place that mentions it. `None` if one of them isn't a lambda, but runs later in
    /// any case, such as a handler.
    pub lambdas: Vec<Option<Span>>,
    pub diagnostic: Diagnostic,
}

impl Checker<'_> {
    /// Reports the warnings about lambdas that can be kept.
    pub fn stale_lambdas(&mut self) {
        let pending = std::mem::take(&mut self.pending_stale);
        if pending.is_empty() {
            return;
        }
        let mut finder = Finder {
            c: self,
            program: &self.program,
            found: Vec::new(),
            there: Set::default(),
        };
        read::walk_program(&mut finder, &self.program);
        // The others are in code with an error, which says nothing about what happens to them.
        let there = finder.there;
        let mut used_at_once: Set<Span> = Set::default();
        for Given { lambda, left } in finder.found {
            if !left.into_iter().any(|ty| self.holds_function(ty)) {
                used_at_once.insert(lambda);
            }
        }
        let is_strict = self.is_strict();
        for stale in pending {
            let is_there = |lambda: &Span| !is_strict || there.contains(lambda);
            let can_be_kept = |lambda: &Option<Span>| {
                lambda.is_none_or(|l| is_there(&l) && !used_at_once.contains(&l))
            };
            if stale.lambdas.iter().any(can_be_kept) {
                self.report(stale.diagnostic);
            }
        }
    }
}

/// A lambda that a pure function gets for a parameter with a function type.
struct Given {
    lambda: Span,
    /// The types of what is left after the call: its result, and for a mutating function the value that it is called on.
    left: Vec<TyId>,
}

struct Finder<'p> {
    c: &'p Checker<'p>,
    program: &'p Program,
    found: Vec<Given>,
    /// All lambdas of the program.
    there: Set<Span>,
}

impl Finder<'_> {
    fn call(&mut self, call: &Expr, is_awaited: bool) {
        let (func, first, values, left) = match &call.kind {
            ExprKind::Call(func, _, values) => (*func, 0, values, vec![call.ty]),
            ExprKind::CallMut(func, _, place, values) => {
                (*func, 1, values, vec![call.ty, place.ty])
            }
            // It is used once, with the values of the moment of the call.
            ExprKind::Background(..) => {
                self.lambda(call, &[]);
                return;
            }
            // The type of a function says that it is pure if it has a result and isn't `async`.
            ExprKind::CallValue(callee, values) if call.ty != TypeTable::VOID => {
                let ty = self.program.types.get(callee.ty);
                if matches!(
                    ty,
                    Ty::Func {
                        is_async: false,
                        ..
                    }
                ) {
                    for value in values {
                        self.lambda(value, &[call.ty]);
                    }
                }
                return;
            }
            _ => return,
        };
        let of = &self.program.funcs[func];
        // An async function without `needs` is pure too. Only the call has an effect, since it waits.
        let is_pure = if of.is_async {
            !matches!(of.body, FuncBody::Extern(..)) && self.c.must_be_pure(func)
        } else {
            !self.c.does[func.0 as usize].effects
        };
        // A task goes on while the code after it runs.
        if !is_pure || of.is_async && !is_awaited {
            return;
        }
        for (i, value) in values.iter().enumerate() {
            let param = of.locals.get(LocalId(of.captures + first + i as u32));
            // Something of the type `T` can go anywhere.
            if param.is_some_and(|p| matches!(self.program.types.get(p.ty), Ty::Func { .. })) {
                self.lambda(value, &left);
            }
        }
    }

    /// Notes an argument, if it is a lambda.
    fn lambda(&mut self, value: &Expr, left: &[TyId]) {
        match &value.kind {
            ExprKind::Closure(func, copies) | ExprKind::Background(func, copies) => {
                self.found.push(Given {
                    lambda: self.program.funcs[*func].span,
                    left: left.to_vec(),
                });
                // A function around another one, which gives it another type.
                for copy in copies {
                    self.lambda(copy, left);
                }
            }
            ExprKind::Convert(_, of) => self.lambda(of, left),
            _ => {}
        }
    }
}

impl Visitor for Finder<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Closure(func, _) | ExprKind::Background(func, _) = &e.kind {
            self.there.insert(self.program.funcs[*func].span);
        }
        match &e.kind {
            ExprKind::Await(tasks) => {
                let tasks = match &tasks.kind {
                    ExprKind::Tuple(tasks) => tasks.as_slice(),
                    _ => std::slice::from_ref(&**tasks),
                };
                for task in tasks {
                    self.call(task, true);
                    read::walk_expr(self, task);
                }
            }
            _ => {
                self.call(e, false);
                read::walk_expr(self, e);
            }
        }
    }
}
