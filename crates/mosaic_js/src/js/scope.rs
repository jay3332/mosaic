//! Finds out which variable each name in a text means.

use std::collections::HashMap;

use mosaic_base::Symbol;

use super::tree::{Binding, Expr, Func, Stmt, StmtKind, Var, Vars};
use super::walk::{VisitMut, declared, write};

/// Replaces names by variables, with `top` for what isn't declared in the expression itself. What is left are names of the browser.
pub fn resolve(e: &mut Expr, top: &HashMap<Symbol, Var>, vars: &Vars) {
    let mut resolver = Resolver {
        top,
        vars,
        scopes: Vec::new(),
    };
    resolver.expr(e);
}

struct Resolver<'a> {
    top: &'a HashMap<Symbol, Var>,
    vars: &'a Vars,
    /// Names from the outermost scope to the innermost. Scopes are small, so looking through them is fast.
    scopes: Vec<(Symbol, Var)>,
}

impl Resolver<'_> {
    fn declare(&mut self, b: &Binding) {
        let (vars, scopes) = (self.vars, &mut self.scopes);
        declared(b, &mut |var| scopes.push((vars.name(var), var)));
    }

    /// Names are known in the whole scope, also before their declaration.
    fn declare_all(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            if let StmtKind::Let(_, parts) = &s.kind {
                for (name, _) in parts {
                    self.declare(name);
                }
            }
        }
    }
}

impl VisitMut for Resolver<'_> {
    fn expr(&mut self, e: &mut Expr) {
        if let Expr::Global(name) = e {
            let found = self.scopes.iter().rev().find(|(n, _)| n == name);
            if let Some(var) = found.map(|(_, var)| var).or_else(|| self.top.get(name)) {
                *e = Expr::Var(*var);
            }
            return;
        }
        write::expr(self, e);
    }

    fn stmts(&mut self, stmts: &mut Vec<Stmt>) {
        let outside = self.scopes.len();
        self.declare_all(stmts);
        write::stmts(self, stmts);
        self.scopes.truncate(outside);
    }

    fn stmt(&mut self, s: &mut Stmt) {
        let outside = self.scopes.len();
        match &mut s.kind {
            StmtKind::For(f) => {
                if let Some(first) = &f.first {
                    self.declare_all(std::slice::from_ref(first));
                }
                write::stmt(self, s);
            }
            StmtKind::ForOf(f) => {
                self.expr(&mut f.items);
                self.declare(&f.item);
                self.binding(&mut f.item);
                self.stmts(&mut f.body);
            }
            StmtKind::Try(t) => {
                self.stmts(&mut t.body);
                if let Some((name, body)) = &mut t.catch {
                    if let Some(name) = name {
                        self.declare(name);
                        self.binding(name);
                    }
                    self.stmts(body);
                    self.scopes.truncate(outside);
                }
                if let Some(body) = &mut t.finally {
                    self.stmts(body);
                }
            }
            _ => write::stmt(self, s),
        }
        self.scopes.truncate(outside);
    }

    fn func(&mut self, f: &mut Func) {
        let outside = self.scopes.len();
        for (name, _) in &f.params {
            self.declare(name);
        }
        if let Some(rest) = f.rest {
            self.scopes.push((self.vars.name(rest), rest));
        }
        write::func(self, f);
        self.scopes.truncate(outside);
    }
}
