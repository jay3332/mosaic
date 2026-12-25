//! Statements that become one.

use super::expr::{simplify, without_value};
use crate::js::tree::{Binary, Expr, Stmt, StmtKind};

/// Joins the statements of a list.
pub fn join(stmts: &mut Vec<Stmt>) {
    let mut out: Vec<Stmt> = Vec::with_capacity(stmts.len());
    for mut s in stmts.drain(..) {
        branches(&mut s);
        push(&mut out, s);
    }
    // `if (a) return b; return c;`, from the end.
    while let [.., first, last] = &mut out[..]
        && let StmtKind::If(test, then, or_else) = &mut first.kind
        && or_else.is_empty()
        && let [only] = &mut then[..]
        && let StmtKind::Return(Some(a)) = &mut only.kind
        && let StmtKind::Return(Some(b)) = &mut last.kind
    {
        let mut value = Expr::cond(take(test), take(a), take(b));
        simplify(&mut value);
        out.truncate(out.len() - 2);
        push(&mut out, Stmt::new(StmtKind::Return(Some(value))));
    }
    *stmts = out;
}

fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, Expr::Undefined)
}

/// `first, e`
fn after(first: Expr, e: Expr) -> Expr {
    let mut parts = match first {
        Expr::Seq(parts) => parts,
        other => vec![other],
    };
    match e {
        Expr::Seq(more) => parts.extend(more),
        other => parts.push(other),
    }
    Expr::Seq(parts)
}

/// Adds a statement, which may become a part of the one before.
fn push(out: &mut Vec<Stmt>, mut s: Stmt) {
    if let Some(last) = out.last_mut() {
        match (&mut last.kind, &mut s.kind) {
            (
                StmtKind::Expr(a),
                StmtKind::Expr(e)
                | StmtKind::Return(Some(e))
                | StmtKind::Throw(e)
                | StmtKind::If(e, ..),
            ) => {
                *e = after(take(a), take(e));
                *last = s;
                return;
            }
            (StmtKind::Expr(a), StmtKind::For(f)) if f.first.is_none() => {
                f.first = Some(Stmt::expr(take(a)));
                *last = s;
                return;
            }
            // How they are declared makes no difference in a short script.
            (StmtKind::Let(_, parts), StmtKind::Let(_, more)) => {
                parts.append(more);
                return;
            }
            _ => {}
        }
    }
    out.push(s);
}

/// The only statement, if it is an expression.
fn only(stmts: &mut [Stmt]) -> Option<&mut Expr> {
    match stmts {
        [
            Stmt {
                kind: StmtKind::Expr(e),
                ..
            },
        ] => Some(e),
        _ => None,
    }
}

/// `if` as an expression.
pub fn branches(s: &mut Stmt) {
    let StmtKind::If(test, then, or_else) = &mut s.kind else {
        return;
    };
    if then.is_empty() {
        std::mem::swap(then, or_else);
        *test = take(test).negated();
    }
    if then.is_empty() {
        s.kind = StmtKind::Expr(take(test));
        return;
    }
    if let (Expr::Unary(crate::js::tree::Unary::Not, of), false) = (&mut *test, or_else.is_empty())
    {
        *test = take(of);
        std::mem::swap(then, or_else);
    }
    if or_else.is_empty() {
        if let Some(then) = only(then) {
            let mut e = Expr::binary(Binary::And, take(test), take(then));
            without_value(&mut e);
            s.kind = StmtKind::Expr(e);
        }
        return;
    }
    if let (Some(a), Some(b)) = (only(then), only(or_else)) {
        // `a ? x = b : x = c` is `x = a ? b : c`, if finding the place does nothing.
        let mut e = match (a, b) {
            (Expr::Assign(op, a), Expr::Assign(same, b))
                if op == same && a.0 == b.0 && matches!(a.0, Expr::Var(_)) && op.is_none() =>
            {
                let mut value = Expr::cond(take(test), take(&mut a.1), take(&mut b.1));
                simplify(&mut value);
                Expr::assign(take(&mut a.0), value)
            }
            (a, b) => Expr::cond(take(test), take(a), take(b)),
        };
        simplify(&mut e);
        without_value(&mut e);
        s.kind = StmtKind::Expr(e);
        return;
    }
    if let ([a], [b]) = (&mut then[..], &mut or_else[..])
        && let (StmtKind::Return(Some(a)), StmtKind::Return(Some(b))) = (&mut a.kind, &mut b.kind)
    {
        let mut value = Expr::cond(take(test), take(a), take(b));
        simplify(&mut value);
        s.kind = StmtKind::Return(Some(value));
    }
}
