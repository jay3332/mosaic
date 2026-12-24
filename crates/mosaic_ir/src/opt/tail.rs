//! Rewrites the body of a function so that it ends with its value instead of leaving early, which it must before it can become part of
//! another function.

use crate::{
    Expr, ExprKind, FuncBody, Stmt, StmtKind, TyId, TypeTable,
    visit::{Visitor, read},
};

use super::shape::{has_defer, void};

/// Whether something in this expression leaves the function.
pub(super) fn leaves(e: &Expr) -> bool {
    struct Leaves(bool);
    impl Visitor for Leaves {
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(e.kind, ExprKind::Try { .. });
            if !self.0 {
                read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &Stmt) {
            self.0 |= matches!(s.kind, StmtKind::Return(_));
            if !self.0 {
                read::walk_stmt(self, s);
            }
        }
    }
    let mut finder = Leaves(false);
    finder.expr(e);
    finder.0
}

fn stmt_leaves(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Return(_) => true,
        StmtKind::Let(_, e) | StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => {
            leaves(e)
        }
        _ => leaves(&Expr::new(
            ExprKind::Block(vec![s.clone()], None),
            TypeTable::VOID,
            s.span,
        )),
    }
}

/// Whether [`without_returns`] can work: the function has a body that doesn't wait for its end.
pub(super) fn can_be_part(body: &FuncBody) -> bool {
    match body {
        FuncBody::Expr(body) => !leaves(body) || without_returns(body.clone(), body.ty).is_some(),
        _ => false,
    }
}

/// The body of a function with the result type `ret`, with every `return` turned into the value of a branch. `None` when one is in a
/// loop or somewhere else where that isn't possible without repeating code.
pub(super) fn without_returns(body: Expr, ret: TyId) -> Option<Expr> {
    if leaves(&body) {
        tail(body, ret)
    } else {
        Some(body)
    }
}

/// Rewrites something in the place of the result.
fn tail(e: Expr, ret: TyId) -> Option<Expr> {
    if !leaves(&e) {
        return Some(e);
    }
    let span = e.span;
    match e.kind {
        ExprKind::Block(stmts, value) => {
            if has_defer(&stmts) {
                return None;
            }
            sequence(stmts, value.map(|v| *v), ret, span)
        }
        ExprKind::If(cond, then, or_else) => {
            if leaves(&cond) {
                return None;
            }
            let then = tail(*then, ret)?;
            let or_else = match or_else {
                Some(e) => Some(Box::new(tail(*e, ret)?)),
                None => None,
            };
            Some(Expr::new(
                ExprKind::If(cond, Box::new(then), or_else),
                ret,
                span,
            ))
        }
        ExprKind::Match(value, mut arms) => {
            if leaves(&value) || arms.iter().any(|a| a.guard.as_ref().is_some_and(leaves)) {
                return None;
            }
            for arm in &mut arms {
                let body = std::mem::replace(&mut arm.body, void(span));
                arm.body = tail(body, ret)?;
            }
            Some(Expr::new(ExprKind::Match(value, arms), ret, span))
        }
        _ => None,
    }
}

/// Rewrites statements followed by the result.
fn sequence(
    mut stmts: Vec<Stmt>,
    value: Option<Expr>,
    ret: TyId,
    span: mosaic_base::Span,
) -> Option<Expr> {
    let block = |stmts, value: Option<Expr>| Some(super::shape::block(stmts, value, ret, span));
    let Some(first) = stmts.iter().position(stmt_leaves) else {
        let value = match value {
            Some(value) => Some(tail(value, ret)?),
            None => None,
        };
        return block(stmts, value);
    };
    let rest = stmts.split_off(first + 1);
    let leaving = stmts.pop()?;
    let at = leaving.span;
    match leaving.kind {
        StmtKind::Return(value) => {
            let value = match value {
                Some(value) if leaves(&value) => return None,
                other => other,
            };
            block(stmts, value)
        }
        StmtKind::Expr(e) => {
            // Everything after it moves into the branch that goes on; more than one would need it twice.
            let ExprKind::If(cond, then, or_else) = e.kind else {
                return match e.kind {
                    ExprKind::Match(..) if e.ty == TypeTable::NEVER => {
                        let e = tail(Expr::new(e.kind, ret, at), ret)?;
                        block(stmts, Some(e))
                    }
                    _ => None,
                };
            };
            if leaves(&cond) {
                return None;
            }
            let or_else = or_else.map_or_else(|| void(at), |e| *e);
            let (then, or_else) = if never_goes_on(&then) {
                let mut after = vec![Stmt {
                    kind: StmtKind::Expr(or_else),
                    span: at,
                }];
                after.extend(rest);
                (tail(*then, ret)?, sequence(after, value, ret, span)?)
            } else if never_goes_on(&or_else) {
                let mut after = vec![Stmt {
                    kind: StmtKind::Expr(*then),
                    span: at,
                }];
                after.extend(rest);
                (sequence(after, value, ret, span)?, tail(or_else, ret)?)
            } else {
                return None;
            };
            let kind = ExprKind::If(cond, Box::new(then), Some(Box::new(or_else)));
            block(stmts, Some(Expr::new(kind, ret, at)))
        }
        _ => None,
    }
}

/// Whether nothing after this is reached.
pub(super) fn never_goes_on(e: &Expr) -> bool {
    match &e.kind {
        _ if e.ty == TypeTable::NEVER => true,
        ExprKind::Block(stmts, value) => {
            stmts.iter().any(stmt_never_goes_on) || value.as_ref().is_some_and(|v| never_goes_on(v))
        }
        ExprKind::If(cond, then, or_else) => {
            never_goes_on(cond)
                || (never_goes_on(then) && or_else.as_ref().is_some_and(|e| never_goes_on(e)))
        }
        _ => false,
    }
}

/// Whether nothing after this statement is reached.
pub(super) fn stmt_never_goes_on(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => true,
        StmtKind::Let(_, e) | StmtKind::Expr(e) => never_goes_on(e),
        _ => false,
    }
}
