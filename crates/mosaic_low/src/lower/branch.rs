//! Blocks, conditions, `if`, and `match`.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{Arm, BinaryOp, Const, Expr, ExprKind, Pattern, Stmt, StmtKind as Kind, TyId};

use super::Res;
use super::fun::{At, Dest, Fun, Own, Val};
use super::pattern::always;
use crate::form::{Arg, Op};
use crate::layout::Parts;

/// Whether a condition is a single test without names, which gives a number.
fn is_plain(e: &Expr) -> bool {
    !matches!(e.kind, ExprKind::And(..) | ExprKind::Is(..))
}

impl<'p> Fun<'_, 'p> {
    /// The value of a block, an `if`, a `match`, or something that is decided like them.
    pub fn branching(&mut self, e: &'p Expr) -> Res<Val> {
        if self.low.result(e.ty).is_none() {
            self.branch_to(e, Dest::Drop)?;
            return Ok(Val::num(Arg::Int(0)));
        }
        let var = self.new_var(e.ty);
        self.branch_to(e, Dest::Var(var))?;
        Ok(self.fresh(var))
    }

    /// The same for a value that goes to a place.
    pub fn branch_to(&mut self, e: &'p Expr, dest: Dest) -> Res<()> {
        match &e.kind {
            ExprKind::Block(stmts, value) => self.scoped(|f| {
                f.stmts(stmts)?;
                match value {
                    Some(value) => f.eval_to(value, dest),
                    None => Ok(()),
                }
            }),
            ExprKind::If(test, a, b) => self.choice(
                test,
                |f| f.eval_to(a, dest),
                |f| match b {
                    Some(b) => f.eval_to(b, dest),
                    None => Ok(()),
                },
            ),
            ExprKind::Match(value, arms) => self.match_(value, arms, dest),
            ExprKind::Or(a, b) => self.choice(
                a,
                |f| {
                    f.deliver(Val::num(Arg::Int(1)), e.ty, dest);
                    Ok(())
                },
                |f| f.eval_to(b, dest),
            ),
            _ => {
                let give = |value| {
                    move |f: &mut Self| {
                        f.deliver(Val::num(Arg::Int(value)), e.ty, dest);
                        Ok(())
                    }
                };
                self.choice(e, give(1), give(0))
            }
        }
    }

    /// Runs one of two branches. The first one has the names that the condition gives.
    fn choice(
        &mut self,
        test: &'p Expr,
        a: impl FnOnce(&mut Self) -> Res<()>,
        b: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        if is_plain(test) {
            let test = self.scoped(|f| f.expr(test))?;
            if self.is_dead {
                return Ok(());
            }
            return self.if_else(Self::number(test), a, b);
        }
        self.block(|f, done| {
            f.block(|f, other| {
                f.scoped(|f| {
                    f.condition(test, other)?;
                    if f.is_dead { Ok(()) } else { a(f) }
                })?;
                f.leave(done)
            })?;
            if f.is_dead { Ok(()) } else { b(f) }
        })
    }

    /// Goes to the end of the block `other` unless a condition holds. What it names is there until the scope ends.
    pub fn condition(&mut self, test: &'p Expr, other: usize) -> Res<()> {
        match &test.kind {
            ExprKind::And(a, b) => {
                self.condition(a, other)?;
                self.condition(b, other)
            }
            ExprKind::Is(value, pattern) => {
                let val = self.expr(value)?;
                if self.is_dead {
                    return Ok(());
                }
                let scope = self.innermost();
                self.test(val, value.ty, pattern, Some(other), scope)?;
                self.name_parts(val, value.ty, pattern, scope, val.root.is_some())
            }
            ExprKind::Const(Const::Bool(true)) => Ok(()),
            _ => {
                let test = self.scoped(|f| f.expr(test))?;
                if self.is_dead {
                    return Ok(());
                }
                self.unless(Self::number(test), other)
            }
        }
    }

    fn stmts(&mut self, stmts: &'p [Stmt]) -> Res<()> {
        for stmt in stmts {
            if self.is_dead {
                break;
            }
            let at = self.go_to(stmt.span);
            self.scoped(|f| f.stmt(stmt))?;
            self.at = at;
        }
        Ok(())
    }

    fn stmt(&mut self, stmt: &'p Stmt) -> Res<()> {
        match &stmt.kind {
            Kind::Let(id, e) => {
                let val = self.expr(e)?;
                if !self.is_dead {
                    self.bind(*id, val, self.around(), val.root.is_some());
                }
                Ok(())
            }
            Kind::LetPattern(pattern, e, or_else) => {
                let val = self.expr(e)?;
                if self.is_dead {
                    return Ok(());
                }
                let (scope, stays) = (self.around(), val.root.is_some());
                let Some(or_else) = or_else.as_ref().filter(|_| !always(pattern)) else {
                    self.test(val, e.ty, pattern, None, scope)?;
                    return self.name_parts(val, e.ty, pattern, scope, stays);
                };
                self.block(|f, done| {
                    f.block(|f, other| {
                        f.test(val, e.ty, pattern, Some(other), scope)?;
                        f.name_parts(val, e.ty, pattern, scope, stays)?;
                        f.leave(done)
                    })?;
                    f.eval_to(or_else, Dest::Drop)
                })
            }
            Kind::Assign(place, e) => self.assign(place, e),
            Kind::AssignOp(op, place, e) => self.assign_op(*op, place, e),
            Kind::Expr(e) => self.eval_to(e, Dest::Drop),
            Kind::Return(value) => {
                let Some(value) = value else {
                    return self.give_back(None);
                };
                match self.result {
                    None => {
                        self.eval_to(value, Dest::Drop)?;
                        self.return_val(Val::num(Arg::Int(0)), value.ty)
                    }
                    Some((_, Some(place))) => {
                        self.eval_to(value, Dest::Place(place))?;
                        if self.is_dead {
                            return Ok(());
                        }
                        self.give_back(None)
                    }
                    Some((ty, None)) => {
                        let val = self.expr(value)?;
                        self.return_val(val, ty)
                    }
                }
            }
            Kind::Break => self.break_loop(),
            Kind::Continue => self.next_round(),
            Kind::While(test, body) => self.repeat(
                |f, end| {
                    f.scoped(|f| {
                        f.condition(test, end)?;
                        f.eval_to(body, Dest::Drop)
                    })
                },
                |_| Ok(()),
            ),
            Kind::For {
                pattern,
                iter,
                body,
            } => self.for_(pattern, iter, body),
            Kind::Defer(e) => {
                self.defer(e);
                Ok(())
            }
            Kind::Expect(_) => self.missing("specs and tests"),
        }
    }

    fn match_(&mut self, value: &'p Expr, arms: &'p [Arm], dest: Dest) -> Res<()> {
        self.scoped(|f| {
            let val = f.expr(value)?;
            if f.is_dead {
                return Ok(());
            }
            let is_changed = val.root.is_some_and(|root| {
                let mut guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
                guards.any(|guard| f.changes(guard).local(root))
            });
            let val = if is_changed {
                f.hold(val, value.ty)
            } else {
                val
            };
            if f.table(val, value.ty, arms, dest)? {
                return Ok(());
            }
            f.block(|f, done| {
                for (i, arm) in arms.iter().enumerate() {
                    if f.is_dead {
                        break;
                    }
                    if i + 1 == arms.len() && arm.guard.is_none() {
                        // It matches, because the others didn't.
                        return f.arm(val, value.ty, arm, None, dest);
                    }
                    f.block(|f, next| {
                        f.arm(val, value.ty, arm, Some(next), dest)?;
                        f.leave(done)
                    })?;
                }
                if f.is_dead {
                    return Ok(());
                }
                f.missing("a `match` that doesn't say what happens to every value")
            })
        })
    }

    fn arm(
        &mut self,
        val: Val,
        ty: TyId,
        arm: &'p Arm,
        next: Option<usize>,
        dest: Dest,
    ) -> Res<()> {
        self.scoped(|f| {
            let stays = val.root.is_some();
            // The arms after this one still need the value if the guard doesn't hold.
            let val = match (&arm.guard, val.own) {
                (Some(_), Own::Has(_)) => Val {
                    own: Own::Lent,
                    ..val
                },
                _ => val,
            };
            let scope = f.innermost();
            f.test(val, ty, &arm.pattern, next, scope)?;
            f.name_parts(val, ty, &arm.pattern, scope, stays)?;
            if let (Some(guard), Some(next)) = (&arm.guard, next) {
                f.condition(guard, next)?;
            }
            f.eval_to(&arm.body, dest)
        })
    }

    /// The numbers that a pattern stands for, if it asks for nothing else.
    fn numbers(&self, pattern: &Pattern, ty: TyId, out: &mut Vec<i64>) -> bool {
        match pattern {
            Pattern::Variant(case, parts) => {
                out.push(i64::from(*case));
                parts.iter().all(always)
            }
            Pattern::Const(value) => {
                let is_float = self.low.types.num(ty).is_none_or(|num| num.is_float());
                match self.low.integer(value) {
                    Some(number) if !is_float => {
                        out.push(number);
                        true
                    }
                    _ => false,
                }
            }
            Pattern::Or(all) => {
                let has_names = all.iter().any(super::pattern::has_names);
                !has_names && all.iter().all(|p| self.numbers(p, ty, out))
            }
            _ => false,
        }
    }

    /// A `match` that is decided by one number. False if this one isn't.
    fn table(&mut self, val: Val, ty: TyId, arms: &'p [Arm], dest: Dest) -> Res<bool> {
        if arms.len() < 3 || arms.iter().any(|arm| arm.guard.is_some()) {
            return Ok(false);
        }
        let last = arms.len() - 1;
        let (mut cases, mut seen) = (Vec::new(), Vec::new());
        for arm in &arms[..last] {
            let mut numbers = Vec::new();
            if !self.numbers(&arm.pattern, ty, &mut numbers) {
                return Ok(false);
            }
            numbers.retain(|n| {
                let is_new = !seen.contains(n);
                if is_new {
                    seen.push(*n);
                }
                is_new
            });
            cases.push(numbers);
        }
        if !always(&arms[last].pattern) && !self.numbers(&arms[last].pattern, ty, &mut Vec::new()) {
            return Ok(false);
        }
        let (on, num) = match val.at {
            At::Num(arg) => (arg, self.low.types.num(ty).expect("a number")),
            At::Mem(place) => {
                let Parts::Cases(tag, _) = self.low.types.parts(ty) else {
                    return Ok(false);
                };
                (self.load(tag, place), tag)
            }
        };
        let mut branches = Vec::new();
        for (numbers, arm) in cases.into_iter().zip(arms) {
            if !numbers.is_empty() {
                let branch = self.branch(|f| f.arm(val, ty, arm, None, dest))?;
                branches.push((numbers, branch));
            }
        }
        let other = self.branch(|f| f.arm(val, ty, &arms[last], None, dest))?;
        self.switch(on, num, branches, other);
        Ok(true)
    }

    /// Whether a value is the constant in a pattern.
    pub fn is_constant(&mut self, val: Val, ty: TyId, value: &Const) -> Res<Arg> {
        let constant = self.constant(ty, value);
        match (self.low.types.repr(ty), value) {
            (Repr::Bool, Const::Bool(true)) => Ok(Self::number(val)),
            (Repr::Bool, _) => {
                let number = Self::number(val);
                Ok(self.not(number))
            }
            _ => {
                let equal = self.calculate(BinaryOp::Eq, val, ty, constant, ty)?;
                Ok(Self::number(equal))
            }
        }
    }

    /// A register that starts with a number.
    pub fn counter(&mut self, num: crate::form::Num, start: Arg) -> crate::form::VarId {
        let var = self.register(num);
        self.set(var, Op::Is(start));
        var
    }
}
