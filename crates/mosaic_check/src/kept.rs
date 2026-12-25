//! Which lambdas are still there after the expression that they stand in.
//!
//! `xs.map(x => x * n)` uses its lambda and forgets it, so it doesn't matter that `n` changes later. A lambda that gets a
//! name, that is a part of a value or a result, or that is given to a function that does one of these with it, is kept.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, LocalId, Program, Ty};

use crate::checker::Checker;
use crate::hash::{Map, Set};

/// A warning about a variable that gets another value after lambdas have copied it.
pub(crate) struct PendingStale {
    /// The functions between the variable and the place that mentions it. `None` if one of them isn't a lambda, but runs later in
    /// any case, such as a handler.
    pub lambdas: Vec<Option<Span>>,
    pub diagnostic: Diagnostic,
}

impl Checker<'_> {
    /// Reports the warnings about lambdas that are kept.
    pub fn stale_lambdas(&mut self) {
        let pending = std::mem::take(&mut self.pending_stale);
        if pending.is_empty() {
            return;
        }
        let mut finder = Finder {
            program: &self.program,
            keeps: Map::default(),
            forgotten: Set::default(),
        };
        read::walk_program(&mut finder, &self.program);
        let forgotten = finder.forgotten;
        for stale in pending {
            let is_kept = |lambda: &Option<Span>| lambda.is_none_or(|l| !forgotten.contains(&l));
            if stale.lambdas.iter().any(is_kept) {
                self.report(stale.diagnostic);
            }
        }
    }
}

struct Finder<'p> {
    program: &'p Program,
    /// Whether a function keeps what it gets in a local.
    keeps: Map<(FuncId, LocalId), bool>,
    /// The lambdas that nothing keeps.
    forgotten: Set<Span>,
}

impl Finder<'_> {
    /// Whether a function keeps the value of a parameter, counted from 0 without its captures.
    fn keeps_param(&mut self, func: FuncId, param: usize) -> bool {
        let of = &self.program.funcs[func];
        self.keeps(func, LocalId(of.captures + param as u32))
    }

    fn keeps(&mut self, func: FuncId, local: LocalId) -> bool {
        if let Some(known) = self.keeps.get(&(func, local)) {
            return *known;
        }
        // A function that only gives it to itself doesn't keep it.
        self.keeps.insert((func, local), false);
        let of = &self.program.funcs[func];
        let keeps = match &of.body {
            FuncBody::Expr(code) => {
                let mut uses = Uses {
                    finder: self,
                    local,
                    is_kept: false,
                };
                uses.expr(code);
                uses.is_kept
            }
            // What a list gets is in it, but what it calls isn't.
            FuncBody::Intrinsic(_) => {
                let ty = of.locals.get(local).map(|l| self.program.types.get(l.ty));
                !matches!(ty, Some(Ty::Func { .. }))
            }
            FuncBody::Extern(..) | FuncBody::Kernel(_) | FuncBody::None => true,
        };
        self.keeps.insert((func, local), keeps);
        keeps
    }

    /// Notes the lambdas that a value consists of, if the place that it gets to doesn't keep it.
    fn given(&mut self, value: &Expr, is_kept: bool) {
        if is_kept {
            return;
        }
        match &value.kind {
            ExprKind::Closure(func, copies) => {
                self.forgotten.insert(self.program.funcs[*func].span);
                // A function around another one, which gives it another type.
                for (i, copy) in copies.iter().enumerate() {
                    if let ExprKind::Closure(..) = copy.kind {
                        let is_kept = self.keeps(*func, LocalId(i as u32));
                        self.given(copy, is_kept);
                    }
                }
            }
            ExprKind::Convert(_, of) | ExprKind::Some(of) => self.given(of, false),
            ExprKind::Block(_, Some(of)) => self.given(of, false),
            ExprKind::If(_, then, or_else) => {
                self.given(then, false);
                if let Some(or_else) = or_else {
                    self.given(or_else, false);
                }
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.given(&arm.body, false);
                }
            }
            _ => {}
        }
    }

    /// The arguments of a call, with whether the function keeps each of them.
    fn arguments<'e>(&mut self, call: &'e Expr) -> Vec<(&'e Expr, bool)> {
        let (func, values, first) = match &call.kind {
            ExprKind::Call(func, _, values) => (*func, values, 0),
            ExprKind::CallMut(func, _, _, values) => (*func, values, 1),
            _ => return Vec::new(),
        };
        let values = values.iter().enumerate();
        values
            .map(|(i, value)| (value, self.keeps_param(func, first + i)))
            .collect()
    }
}

impl Visitor for Finder<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            // A task goes on while the code after it runs.
            ExprKind::Spawn(call) => {
                for (value, _) in self.arguments(call) {
                    read::walk_expr(self, value);
                }
                return;
            }
            ExprKind::CallValue(callee, _) => self.given(callee, false),
            _ => {
                for (value, is_kept) in self.arguments(e) {
                    self.given(value, is_kept);
                }
            }
        }
        read::walk_expr(self, e);
    }
}

/// Finds out whether code keeps the function in a local.
struct Uses<'f, 'p> {
    finder: &'f mut Finder<'p>,
    local: LocalId,
    is_kept: bool,
}

impl Uses<'_, '_> {
    fn is_it(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::Local(local) if local == self.local)
    }
}

impl Visitor for Uses<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        if self.is_kept {
            return;
        }
        match &e.kind {
            ExprKind::Local(_) => self.is_kept |= self.is_it(e),
            ExprKind::CallValue(callee, values) => {
                if !self.is_it(callee) {
                    self.expr(callee);
                }
                for value in values {
                    self.expr(value);
                }
            }
            ExprKind::Call(..) | ExprKind::CallMut(..) => {
                if let ExprKind::CallMut(_, _, place, _) = &e.kind {
                    self.place(place);
                }
                for (value, is_kept) in self.finder.arguments(e) {
                    match &value.kind {
                        _ if is_kept => self.expr(value),
                        ExprKind::Local(_) => {}
                        // The function that gets this lambda forgets it, so what counts is what the lambda does with its copy.
                        ExprKind::Closure(func, copies) => {
                            for (i, copy) in copies.iter().enumerate() {
                                if !self.is_it(copy) {
                                    self.expr(copy);
                                } else if self.finder.keeps(*func, LocalId(i as u32)) {
                                    self.is_kept = true;
                                }
                            }
                        }
                        _ => self.expr(value),
                    }
                }
            }
            // A task goes on while the code after it runs.
            ExprKind::Spawn(call) => read::walk_expr(self, call),
            _ => read::walk_expr(self, e),
        }
    }
}
