//! Values of constants go where they are used, if they are used once.

use std::collections::HashMap;

use super::count::{Class, Counts};
use super::expr;
use crate::js::tree::{Binding, Expr, Prop, Stmt, StmtKind, Var};
use crate::js::walk::{Visit, VisitMut, write};

/// The constant that a statement declares, if it declares one.
pub(super) fn constant<'a>(s: &'a Stmt, counts: &Counts) -> Option<(Var, &'a Expr)> {
    match &s.kind {
        StmtKind::Let(_, parts) => match &parts[..] {
            [(Binding::Var(var), Some(value))] if counts.is_fixed(*var) => Some((*var, value)),
            _ => None,
        },
        _ => None,
    }
}

/// Uses the original instead of other names for a constant, and short constants themselves.
pub fn copies(stmts: &mut Vec<Stmt>, counts: &mut Counts) {
    let mut values = Values(HashMap::new());
    stmts.retain_mut(|s| {
        if let StmtKind::Let(_, parts) = &mut s.kind {
            for value in parts.iter_mut().filter_map(|(_, value)| value.as_mut()) {
                // `h < 20`, after `h` was replaced by its number.
                if matches!(value, Expr::Binary(..)) {
                    values.expr(value);
                    expr::compared(value);
                }
            }
        }
        let Some((var, value)) = constant(s, counts) else {
            return true;
        };
        let value = values.last(value);
        match value {
            Expr::Var(of) if counts.is_fixed(*of) => counts.copy(var, *of),
            Expr::Undefined | Expr::Null | Expr::Bool(_) | Expr::Num(_) => {}
            _ => return true,
        }
        if *value != Expr::Var(var) {
            let value = value.clone();
            values.0.insert(var, value);
        }
        false
    });
    // All of them on one way through the list, which can have as many as statements. Functions that come before a constant can use it too, when they run
    // later.
    if !values.0.is_empty() {
        stmts.iter_mut().for_each(|s| values.stmt(s));
    }
}

/// What is used instead of variables.
struct Values(HashMap<Var, Expr>);

impl Values {
    /// What an expression becomes. The value of a variable can be another one.
    fn last<'e>(&'e self, mut e: &'e Expr) -> &'e Expr {
        while let Expr::Var(var) = e
            && let Some(value) = self.0.get(var)
        {
            e = value;
        }
        e
    }
}

impl VisitMut for Values {
    fn expr(&mut self, e: &mut Expr) {
        if !matches!(e, Expr::Var(_)) {
            return write::expr(self, e);
        }
        let value = self.last(e);
        if value != e {
            *e = value.clone();
        }
    }
}

/// Moves values into the statement after their declaration, and takes out those that nobody needs. From the end, so that several can go into the same one.
pub fn values(stmts: &mut Vec<Stmt>, counts: &mut Counts) {
    for i in (0..stmts.len()).rev() {
        let Some((var, value)) = constant(&stmts[i], counts) else {
            continue;
        };
        let class = counts.class(value);
        match counts.reads(var) {
            0 => {
                let StmtKind::Let(_, mut parts) =
                    std::mem::replace(&mut stmts[i].kind, StmtKind::Return(None))
                else {
                    unreachable!("it declares something");
                };
                let value = parts.pop().and_then(|(_, value)| value).expect("a value");
                if class == Class::Acts {
                    stmts[i].kind = StmtKind::Expr(value);
                } else {
                    counts.forget(&value);
                    stmts.remove(i);
                }
            }
            1 if i + 1 < stmts.len() => {
                let mut place = Place {
                    var,
                    value: Some(value.clone()),
                    class,
                    counts,
                    is_sure: true,
                };
                if place.stmt(&mut stmts[i + 1]) == Walk::Done {
                    stmts.remove(i);
                }
            }
            _ => {}
        }
    }
}

/// What happened on the way through what is evaluated.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// The variable hasn't come yet, and nothing in between minds.
    On,
    /// The value is where the variable was.
    Done,
    /// The value can't go any further.
    Stop,
}

/// Looks for the only use of a variable, in the order of evaluation.
struct Place<'a> {
    var: Var,
    value: Option<Expr>,
    class: Class,
    counts: &'a Counts,
    /// What comes now runs in any case.
    is_sure: bool,
}

macro_rules! go {
    ($walk:expr) => {
        match $walk {
            Walk::On => {}
            end => return end,
        }
    };
}

impl Place<'_> {
    fn stmt(&mut self, s: &mut Stmt) -> Walk {
        match &mut s.kind {
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) | StmtKind::Throw(e) => self.expr(e),
            StmtKind::If(test, ..) => self.expr(test),
            StmtKind::ForOf(f) => self.expr(&mut f.items),
            StmtKind::Let(_, parts) => {
                for (name, value) in parts {
                    if let Some(e) = value {
                        go!(self.expr(e));
                    }
                    if !matches!(name, Binding::Var(_)) {
                        return Walk::Stop;
                    }
                }
                Walk::Stop
            }
            _ => Walk::Stop,
        }
    }

    /// After something that the value may not be moved over, or may.
    fn over(&self, class: Class) -> Walk {
        let is_fine = match self.class {
            Class::Inert => true,
            Class::Reads => class <= Class::Reads,
            Class::Acts => class == Class::Inert,
        };
        if is_fine { Walk::On } else { Walk::Stop }
    }

    fn all<'e>(&mut self, all: impl IntoIterator<Item = &'e mut Expr>) -> Walk {
        for e in all {
            go!(self.expr(e));
        }
        Walk::On
    }

    /// Something that only runs sometimes.
    fn maybe(&mut self, e: &mut Expr) -> Walk {
        let was = std::mem::replace(&mut self.is_sure, false);
        let walk = self.expr(e);
        self.is_sure = was;
        walk
    }

    fn expr(&mut self, e: &mut Expr) -> Walk {
        match e {
            Expr::Var(var) if *var == self.var => {
                if !self.is_sure && self.class == Class::Acts {
                    return Walk::Stop;
                }
                *e = self.value.take().expect("it is there once");
                return Walk::Done;
            }
            Expr::Func(f) => {
                // It would run at another time, and maybe often.
                let mut has = Has(self.var, false);
                has.func(f);
                return if has.1 { Walk::Stop } else { Walk::On };
            }
            Expr::Binary(op, sides) => {
                go!(self.expr(&mut sides.0));
                go!(if op.is_short() {
                    self.maybe(&mut sides.1)
                } else {
                    self.expr(&mut sides.1)
                });
                return Walk::On;
            }
            Expr::Cond(parts) => {
                go!(self.expr(&mut parts.0));
                go!(self.maybe(&mut parts.1));
                go!(self.maybe(&mut parts.2));
                return Walk::On;
            }
            Expr::Assign(op, sides) => {
                match &mut sides.0 {
                    Expr::Var(_) => {}
                    Expr::Member(of, ..) => go!(self.expr(of)),
                    Expr::Index(target, _) => {
                        go!(self.expr(&mut target.0));
                        go!(self.expr(&mut target.1));
                    }
                    _ => return Walk::Stop,
                }
                if op.is_some() {
                    // The old value is read before the right side.
                    go!(self.over(self.counts.class(&sides.0).max(Class::Reads)));
                    if op.is_some_and(crate::js::tree::Binary::is_short) {
                        go!(self.maybe(&mut sides.1));
                        return self.over(Class::Acts);
                    }
                }
                go!(self.expr(&mut sides.1));
            }
            Expr::Update { of, .. } => match &mut **of {
                Expr::Member(of, ..) => go!(self.expr(of)),
                Expr::Index(target, _) => {
                    go!(self.expr(&mut target.0));
                    go!(self.expr(&mut target.1));
                }
                _ => {}
            },
            Expr::Call(call) | Expr::New(call) => {
                match &mut call.callee {
                    // `(0, a.b)()` isn't `a.b()`: a name that is called gets no method.
                    Expr::Var(var) if *var == self.var => {
                        let is_method = |e: &Expr| matches!(e, Expr::Member(..) | Expr::Index(..));
                        if self.value.as_ref().is_some_and(is_method) {
                            return Walk::Stop;
                        }
                    }
                    _ => {}
                }
                go!(self.expr(&mut call.callee));
                if call.optional {
                    return Walk::Stop;
                }
                go!(self.all(&mut call.args));
            }
            Expr::Array(items) | Expr::Seq(items) => go!(self.all(items)),
            Expr::Template(parts) => go!(self.all(&mut parts.1)),
            Expr::Object(props) => {
                for prop in props {
                    match prop {
                        Prop::Named(_, e) | Prop::Text(_, e) => go!(self.expr(e)),
                        _ => return Walk::Stop,
                    }
                }
                return Walk::On;
            }
            Expr::Member(of, _, optional) => {
                go!(self.expr(of));
                if *optional {
                    return Walk::Stop;
                }
            }
            Expr::Index(sides, optional) => {
                go!(self.expr(&mut sides.0));
                if *optional {
                    return Walk::Stop;
                }
                go!(self.expr(&mut sides.1));
            }
            Expr::Unary(_, a) | Expr::Spread(a) | Expr::Await(a) | Expr::YieldAll(a) => {
                go!(self.expr(a));
            }
            Expr::Yield(Some(a)) => go!(self.expr(a)),
            _ => {}
        }
        // Its parts let it through, so what matters now is what it does with them.
        self.over(match e {
            Expr::Array(items) if !items.iter().any(|e| matches!(e, Expr::Spread(_))) => {
                Class::Inert
            }
            Expr::Seq(_) | Expr::Template(_) => Class::Inert,
            Expr::Member(..) | Expr::Index(..) => Class::Reads,
            Expr::Unary(op, _) if *op != crate::js::tree::Unary::Delete => Class::Inert,
            _ => self.counts.class(e),
        })
    }
}

/// Whether something mentions a variable.
pub(super) struct Has(pub Var, pub bool);

impl Visit for Has {
    fn expr(&mut self, e: &Expr) {
        self.1 |= *e == Expr::Var(self.0);
        crate::js::walk::read::expr(self, e);
    }
}
