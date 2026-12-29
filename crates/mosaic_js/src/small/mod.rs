//! Makes scripts for release builds smaller without changing what they do: values that are used once go where they are used, statements become
//! expressions, and what nobody needs goes away. What programs do better in other ways was done by the passes of `mosaic_ir` before.
//!
//! Every call keeps its place in the source, so a program still says where it stopped.

mod count;
mod expr;
mod inline;
mod join;
mod known;
mod settle;

use crate::js::Script;
use crate::js::tree::{Expr, Func, Stmt, StmtKind, Vars};
use crate::js::walk::{Visit, VisitMut, write};
use count::Counts;

/// Makes a script smaller.
pub fn make_small(script: &mut Script) {
    if let Some(worker) = &mut script.worker {
        make_small(worker);
    }
    let mut counts = Counts::new(script.vars.len());
    for item in &script.items {
        counts.shared(item.var);
        counts.expr(&item.value);
    }
    counts.stmts(&script.start);
    for (var, _) in &script.exports {
        counts.read(*var);
    }
    let mut pass = Pass {
        counts,
        vars: &mut script.vars,
        finally: 0,
    };
    for item in &mut script.items {
        pass.expr(&mut item.value);
    }
    pass.stmts(&mut script.start);
}

struct Pass<'a> {
    counts: Counts,
    vars: &'a mut Vars,
    /// How many `finally` run after a `return`.
    finally: u32,
}

impl VisitMut for Pass<'_> {
    fn stmts(&mut self, stmts: &mut Vec<Stmt>) {
        flatten(stmts);
        inline::copies(stmts, &mut self.counts);
        write::stmts(self, stmts);
        if decide(stmts) {
            flatten(stmts);
        }
        stmts.iter_mut().for_each(join::branches);
        without_else(stmts);
        let places = known::take_apart(stmts, &mut self.counts, self.vars);
        for i in &places {
            if let StmtKind::If(_, then, or_else) = &mut stmts[*i].kind {
                self.stmts(then);
                self.stmts(or_else);
            }
        }
        if !places.is_empty() {
            inline::copies(stmts, &mut self.counts);
        }
        if settle::settle(stmts, &mut self.counts, self.finally == 0) {
            inline::copies(stmts, &mut self.counts);
        }
        inline::values(stmts, &mut self.counts);
        join::join(stmts);
    }

    fn stmt(&mut self, s: &mut Stmt) {
        if let StmtKind::Try(t) = &mut s.kind
            && t.finally.is_some()
        {
            self.finally += 1;
            write::stmt(self, s);
            self.finally -= 1;
            return;
        }
        write::stmt(self, s);
        match &mut s.kind {
            StmtKind::Expr(e) => expr::without_value(e),
            StmtKind::For(f) => {
                if let Some(e) = &mut f.next {
                    expr::without_value(e);
                }
            }
            _ => {}
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        write::expr(self, e);
        expr::simplify(e);
    }

    fn func(&mut self, f: &mut Func) {
        let outer = std::mem::take(&mut self.finally);
        write::func(self, f);
        self.finally = outer;
        // Nothing comes after the last `return;`.
        while let Some(StmtKind::Return(None)) = f.body.last().map(|s| &s.kind) {
            f.body.pop();
        }
    }
}

/// Takes out blocks that declare nothing, and what comes after the end of a list of statements.
fn flatten(stmts: &mut Vec<Stmt>) {
    let is_plain = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Block(body)
            if body.iter().all(|s| !matches!(s.kind, StmtKind::Let(..))))
    };
    while let Some(i) = stmts.iter().position(is_plain) {
        let StmtKind::Block(body) = std::mem::replace(&mut stmts[i].kind, StmtKind::Break(None))
        else {
            unreachable!("it is a block");
        };
        stmts.splice(i..=i, body);
    }
    if let Some(end) = stmts.iter().position(leaves) {
        // Functions are values here, so that nothing in the rest is known before it.
        stmts.truncate(end + 1);
    }
}

/// Puts the part that runs in the place of an `if` that always does the same. Says whether there was one.
fn decide(stmts: &mut [Stmt]) -> bool {
    let mut has_changed = false;
    for s in stmts {
        if let StmtKind::If(Expr::Bool(test), then, or_else) = &mut s.kind {
            let part = if *test { then } else { or_else };
            s.kind = StmtKind::Block(std::mem::take(part));
            has_changed = true;
        }
    }
    has_changed
}

/// `if (a) return b; else c;` is `if (a) return b; c;`.
fn without_else(stmts: &mut Vec<Stmt>) {
    let mut i = 0;
    while i < stmts.len() {
        if let StmtKind::If(test, then, or_else) = &mut stmts[i].kind
            && !or_else.is_empty()
        {
            if !then.last().is_some_and(leaves) && or_else.last().is_some_and(leaves) {
                *test = std::mem::replace(test, Expr::Undefined).negated();
                std::mem::swap(then, or_else);
            }
            if then.last().is_some_and(leaves) {
                let rest = std::mem::take(or_else);
                let ends = rest.last().is_some_and(leaves);
                stmts.splice(i + 1..i + 1, rest);
                if ends {
                    let end = stmts.iter().skip(i + 1).position(leaves);
                    stmts.truncate(i + 2 + end.expect("the last one leaves"));
                }
            }
        }
        i += 1;
    }
}

/// Whether nothing after a statement runs.
fn leaves(s: &Stmt) -> bool {
    matches!(
        s.kind,
        StmtKind::Return(_) | StmtKind::Throw(_) | StmtKind::Break(_) | StmtKind::Continue(_)
    )
}

#[cfg(test)]
mod tests;
