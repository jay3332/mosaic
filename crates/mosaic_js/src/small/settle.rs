//! Variables that are set once more than they need.

use super::count::Counts;
use super::inline::Has;
use crate::js::tree::{Binary, Binding, Expr, Stmt, StmtKind, Var};
use crate::js::walk::Visit;

/// Declares variables where they get their first value, and gives values that are set right before a `return` directly. Says whether there was one.
/// `is_end`: nothing of the function runs after a `return`.
pub fn settle(stmts: &mut Vec<Stmt>, counts: &mut Counts, is_end: bool) -> bool {
    let mut has_changed = false;
    let mut i = 0;
    while i < stmts.len() {
        if let Some(var) = without_value(&stmts[i])
            && let Some(first) = first_value(&stmts[i + 1..], var)
        {
            let s = &mut stmts[i + 1 + first];
            let StmtKind::Expr(Expr::Assign(_, sides)) = &mut s.kind else {
                unreachable!("it was looked at");
            };
            let value = std::mem::replace(&mut sides.1, Expr::Undefined);
            s.kind = Stmt::variable(var, Some(value)).kind;
            stmts.remove(i);
            counts.less(var, true);
            has_changed = true;
        } else {
            i += 1;
        }
    }
    if is_end {
        while returned(stmts, counts) {
            has_changed = true;
        }
    }
    has_changed
}

/// `let a;`
fn without_value(s: &Stmt) -> Option<Var> {
    match &s.kind {
        StmtKind::Let(_, parts) => match &parts[..] {
            [(Binding::Var(var), None)] => Some(*var),
            _ => None,
        },
        _ => None,
    }
}

/// The statement that sets a variable, if nothing before mentions it.
fn first_value(stmts: &[Stmt], var: Var) -> Option<usize> {
    let mentions = |s: &Stmt| {
        let mut has = Has(var, false);
        has.stmt(s);
        has.1
    };
    let first = stmts.iter().position(mentions)?;
    let StmtKind::Expr(Expr::Assign(None, sides)) = &stmts[first].kind else {
        return None;
    };
    let mut has = Has(var, false);
    has.expr(&sides.1);
    (sides.0 == Expr::Var(var) && !has.1).then_some(first)
}

/// `a = b; return a;` is `return b;` if `a` is gone afterwards.
fn returned(stmts: &mut Vec<Stmt>, counts: &mut Counts) -> bool {
    let [.., set, last] = &mut stmts[..] else {
        return false;
    };
    let (StmtKind::Expr(set), StmtKind::Return(Some(Expr::Var(var)))) = (&mut set.kind, &last.kind)
    else {
        return false;
    };
    let var = *var;
    if !counts.is_local(var) {
        return false;
    }
    let value = match set {
        Expr::Assign(op, sides) if sides.0 == Expr::Var(var) => {
            let value = std::mem::replace(&mut sides.1, Expr::Undefined);
            match op {
                None => value,
                Some(op) => Expr::binary(*op, Expr::Var(var), value),
            }
        }
        Expr::Update { up, of, .. } if **of == Expr::Var(var) => {
            let op = if *up { Binary::Add } else { Binary::Sub };
            Expr::binary(op, Expr::Var(var), Expr::Num(1.0))
        }
        _ => return false,
    };
    let at = stmts[stmts.len() - 2].at;
    stmts.truncate(stmts.len() - 2);
    stmts.push(Stmt {
        kind: StmtKind::Return(Some(value)),
        at,
    });
    counts.less(var, false);
    counts.less(var, true);
    true
}
