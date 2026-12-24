//! How often variables are read and changed.

use crate::js::tree::{Expr, Unary, Var};
use crate::js::walk::{Visit, read};

/// Reads and changes of every variable. A declaration isn't a change.
pub struct Counts {
    reads: Vec<u32>,
    writes: Vec<u32>,
    /// What is looked at is taken out.
    takes_out: bool,
}

/// What evaluating an expression means for others.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Class {
    /// Always the same, whenever it is evaluated.
    Inert,
    /// Changes nothing, but depends on what others change.
    Reads,
    /// Changes something, or can stop the program.
    Acts,
}

impl Counts {
    pub fn new(vars: usize) -> Self {
        Self {
            reads: vec![0; vars],
            writes: vec![0; vars],
            takes_out: false,
        }
    }

    pub fn read(&mut self, var: Var) {
        let reads = &mut self.reads[var.0 as usize];
        *reads = reads.wrapping_add_signed(if self.takes_out { -1 } else { 1 });
    }

    fn written(&mut self, var: Var) {
        let writes = &mut self.writes[var.0 as usize];
        *writes = writes.wrapping_add_signed(if self.takes_out { -1 } else { 1 });
    }

    pub fn reads(&self, var: Var) -> u32 {
        self.reads[var.0 as usize]
    }

    /// Whether it always has the value of its declaration.
    pub fn is_fixed(&self, var: Var) -> bool {
        self.writes[var.0 as usize] == 0
    }

    /// Every read of `from` becomes one of `to`, besides one of `to` that goes away.
    pub fn copy(&mut self, from: Var, to: Var) {
        let count = std::mem::take(&mut self.reads[from.0 as usize]);
        self.reads[to.0 as usize] += count;
        self.reads[to.0 as usize] -= 1;
    }

    /// A part of the program is gone.
    pub fn forget(&mut self, e: &Expr) {
        self.takes_out = true;
        self.expr(e);
        self.takes_out = false;
    }

    pub fn class(&self, e: &Expr) -> Class {
        let all = |all: &[Expr]| all.iter().map(|e| self.class(e)).max();
        match e {
            Expr::Undefined
            | Expr::Null
            | Expr::Bool(_)
            | Expr::Num(_)
            | Expr::Big(_)
            | Expr::Str(_)
            | Expr::Regex(_)
            | Expr::Global(_)
            | Expr::This
            | Expr::Hole
            | Expr::Func(_) => Class::Inert,
            Expr::Var(var) if self.is_fixed(*var) => Class::Inert,
            Expr::Var(_) => Class::Reads,
            Expr::Member(of, ..) => self.class(of).max(Class::Reads),
            Expr::Index(sides, _) => {
                let of = self.class(&sides.0).max(self.class(&sides.1));
                of.max(Class::Reads)
            }
            Expr::Unary(op, a) if *op != Unary::Delete => self.class(a),
            Expr::Binary(_, sides) => self.class(&sides.0).max(self.class(&sides.1)),
            Expr::Cond(parts) => {
                let sides = self.class(&parts.1).max(self.class(&parts.2));
                self.class(&parts.0).max(sides)
            }
            Expr::Array(items) if !items.iter().any(|e| matches!(e, Expr::Spread(_))) => {
                all(items).unwrap_or(Class::Inert)
            }
            Expr::Template(parts) => all(&parts.1).unwrap_or(Class::Inert),
            _ => Class::Acts,
        }
    }
}

impl Visit for Counts {
    fn expr(&mut self, e: &Expr) {
        let target = match e {
            Expr::Var(var) => {
                self.read(*var);
                return;
            }
            Expr::Assign(op, sides) => match &sides.0 {
                Expr::Var(var) => {
                    if op.is_some() {
                        self.read(*var);
                    }
                    self.written(*var);
                    self.expr(&sides.1);
                    return;
                }
                // `[a, b] = …`
                target @ (Expr::Array(_) | Expr::Object(_)) => target,
                _ => return read::expr(self, e),
            },
            Expr::Update { of, .. } => of,
            _ => return read::expr(self, e),
        };
        Targets(self).expr(target);
        read::expr(self, e);
    }
}

/// All variables in there may be changed.
struct Targets<'a>(&'a mut Counts);

impl Visit for Targets<'_> {
    fn expr(&mut self, e: &Expr) {
        if let Expr::Var(var) = e {
            self.0.written(*var);
        }
        read::expr(self, e);
    }
}
