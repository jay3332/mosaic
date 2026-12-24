//! Random blocks and statements.

use super::*;

impl Gen {
    pub(super) fn block(&mut self, ty: TyId, depth: u32, scope: &mut Scope) -> Expr {
        let visible = scope.visible.len();
        let mut stmts = Vec::new();
        for _ in 0..self.rng.below(5) {
            self.stmt(depth, scope, &mut stmts);
        }
        let e = if ty == T::VOID {
            steps(stmts)
        } else {
            let value = self.expr(ty, depth, scope);
            if scope.ret == Some(ty) && self.rng.chance(10) {
                steps_with_return(stmts, value)
            } else {
                block(stmts, value)
            }
        };
        scope.visible.truncate(visible);
        e
    }

    /// A place that can be changed, and the root's type.
    pub(super) fn place(&mut self, scope: &mut Scope, depth: u32) -> Option<Place> {
        let mut roots: Vec<(PlaceRoot, TyId)> = (scope.visible.iter())
            .filter(|(_, mutable)| *mutable)
            .map(|(id, _)| (PlaceRoot::Local(*id), scope.locals[*id].ty))
            .collect();
        if scope.owned && scope.effects {
            let cells = self.cells.iter().filter(|c| c.2);
            roots.extend(cells.map(|(id, ty, _)| (PlaceRoot::Cell(*id), *ty)));
        }
        if roots.is_empty() {
            return None;
        }
        let (root, mut ty) = *self.rng.pick(&roots);
        let mut path = Vec::new();
        if ty == self.t.point && self.rng.chance(70) {
            let i = self.rng.below(3) as u32;
            path.push(PlaceStep::Field(i));
            ty = [T::INT, T::STR, self.t.ints][i as usize];
        }
        if ty == self.t.ints && self.rng.chance(40) {
            path.push(PlaceStep::Index(self.expr(T::INT, depth.min(1), scope)));
            ty = T::INT;
        }
        Some(Place { root, path, ty })
    }

    pub(super) fn stmt(&mut self, depth: u32, scope: &mut Scope, out: &mut Vec<Stmt>) {
        self.budget -= 1;
        if self.budget <= 0 {
            return;
        }
        let d = depth.saturating_sub(1);
        match self.rng.below(16) {
            0..=3 => {
                let ty = self.data_type();
                let value = self.expr(ty, d, scope);
                let mutable = self.rng.chance(50);
                let id = self.fresh(ty, mutable, scope);
                scope.visible.push((id, mutable));
                out.push(stmt(StmtKind::Let(id, value)));
            }
            4..=6 => {
                let Some(place) = self.place(scope, d) else {
                    return;
                };
                let value = self.expr(place.ty, d, scope);
                let kind = if matches!(place.ty, T::INT | T::FLOAT) && self.rng.chance(50) {
                    let op = *self
                        .rng
                        .pick(&[BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul]);
                    StmtKind::AssignOp(op, place, value)
                } else {
                    StmtKind::Assign(place, value)
                };
                out.push(stmt(kind));
            }
            7 | 8 => {
                let Some(place) = self.place(scope, d) else {
                    return;
                };
                let fits = |c: &&Callable| {
                    c.mutating
                        && c.params[0] == place.ty
                        && (scope.owned || !c.owned)
                        && (scope.effects || !c.effects)
                };
                let found: Vec<Callable> = self.funcs.iter().filter(fits).cloned().collect();
                if found.is_empty() {
                    return;
                }
                let f = self.rng.pick(&found).clone();
                let args = f.params[1..]
                    .iter()
                    .map(|p| self.expr(*p, d, scope))
                    .collect();
                let call = make(
                    ExprKind::CallMut(f.id, vec![], Box::new(place), args),
                    f.ret,
                );
                if f.ret != T::VOID && self.rng.chance(50) {
                    let id = self.fresh(f.ret, false, scope);
                    scope.visible.push((id, false));
                    out.push(stmt(StmtKind::Let(id, call)));
                } else {
                    out.push(discard(call));
                }
            }
            9 | 10 if scope.effects => {
                let text = self.expr(T::STR, d, scope);
                let call = make(ExprKind::Call(self.std.print, vec![], vec![text]), T::VOID);
                out.push(discard(call));
            }
            11 => {
                let cond = self.condition(d, scope);
                let inner = self.with_condition(
                    cond,
                    scope,
                    |g, scope, yes| {
                        if !yes && g.rng.chance(50) {
                            return steps(vec![]);
                        }
                        let visible = scope.visible.len();
                        let mut stmts = Vec::new();
                        for _ in 0..1 + g.rng.below(3) {
                            g.stmt(d, scope, &mut stmts);
                        }
                        g.maybe_leave(scope, &mut stmts);
                        scope.visible.truncate(visible);
                        steps(stmts)
                    },
                    T::VOID,
                );
                out.push(discard(inner));
            }
            12 | 13 => self.repeat(d, scope, out),
            14 if self.rng.chance(30) => {
                // It can't leave the block that it waits for.
                let (loops, ret) = (std::mem::take(&mut scope.loops), scope.ret.take());
                let visible = scope.visible.len();
                let mut later = Vec::new();
                for _ in 0..1 + self.rng.below(2) {
                    self.stmt(d.min(1), scope, &mut later);
                }
                scope.visible.truncate(visible);
                (scope.loops, scope.ret) = (loops, ret);
                out.push(stmt(StmtKind::Defer(steps(later))));
            }
            14 if scope.ret.is_some() => {
                // guard let some(x) = … else { return … }
                let value = self.whole(self.t.maybe, d, scope);
                let id = self.fresh(T::INT, false, scope);
                let mut leave = Vec::new();
                let result = scope.ret.map(|ty| self.leaf(ty, scope)).unwrap();
                leave.push(ret(result));
                let or_else = make(ExprKind::Block(leave, None), T::NEVER);
                out.push(stmt(StmtKind::LetPattern(
                    Pattern::Some(Box::new(bound(id))),
                    value,
                    Some(or_else),
                )));
                scope.visible.push((id, false));
            }
            _ => {
                let ty = self.data_type();
                let e = self.expr(ty, d, scope);
                out.push(discard(e));
            }
        }
    }

    pub(super) fn maybe_leave(&mut self, scope: &Scope, out: &mut Vec<Stmt>) {
        if scope.loops > 0 && self.rng.chance(20) {
            out.push(stmt(if self.rng.chance(50) {
                StmtKind::Break
            } else {
                StmtKind::Continue
            }));
        } else if let Some(ty) = scope.ret
            && self.rng.chance(20)
        {
            out.push(ret(self.leaf(ty, scope)));
        }
    }

    pub(super) fn repeat(&mut self, depth: u32, scope: &mut Scope, out: &mut Vec<Stmt>) {
        let visible = scope.visible.len();
        let name = self.fresh(T::INT, false, scope);
        let list = self.rng.chance(50);
        let iter = if list {
            Iter::Value(self.whole(self.t.ints, depth, scope))
        } else {
            let end = if self.rng.chance(70) {
                int(self.rng.below(5) as i32)
            } else {
                self.expr(T::INT, depth, scope)
            };
            Iter::Range {
                start: int(self.rng.below(3) as i32),
                end,
                exclusive: self.rng.chance(50),
            }
        };
        let counter = self.rng.chance(20).then(|| self.fresh(T::INT, true, scope));
        scope.loops += 1;
        let mut stmts = Vec::new();
        if let Some(counter) = counter {
            // while counter > 0 { counter -= 1 … }
            stmts.push(assign_op(BinaryOp::Sub, counter, int(1)));
            scope.visible.push((counter, false));
        } else {
            scope.visible.push((name, false));
        }
        for _ in 0..1 + self.rng.below(3) {
            self.stmt(depth, scope, &mut stmts);
        }
        self.maybe_leave(scope, &mut stmts);
        scope.loops -= 1;
        scope.visible.truncate(visible);
        match counter {
            Some(counter) => {
                out.push(stmt(StmtKind::Let(counter, int(self.rng.below(5) as i32))));
                let more = lt(int(0), make(ExprKind::Local(counter), T::INT));
                out.push(while_loop(more, stmts));
            }
            None => out.push(stmt(StmtKind::For {
                pattern: bound(name),
                iter,
                body: steps(stmts),
            })),
        }
    }
}
