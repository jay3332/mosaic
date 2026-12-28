//! Expressions that could be constants: they read nothing that is around them, everything that they
//! call is pure, and they don't stop.

use std::collections::BTreeSet;

use crate::ast::*;
use crate::eval::{Eval, Frame};
use crate::value::Value;
use crate::walk::{Visit, local_names, uses};

/// What code does or mentions.
#[derive(Debug, Default)]
struct Look {
    /// It may do something besides giving a value, or need something that a constant can't have.
    is_tied: bool,
    /// It leaves what is around it, or a loop, which can be outside of it.
    leaves: bool,
    /// Functions, also as values.
    funcs: BTreeSet<usize>,
    /// Functions of the library.
    library: BTreeSet<&'static str>,
    /// Values are compared or described, which can call a function of their type.
    compares: bool,
    /// Names for what is in the middle of a `?.`.
    holes: BTreeSet<Id>,
    /// A type that only a generic function knows, or one without values that stay the same.
    is_generic: bool,
}

fn has_param(ty: &Type) -> bool {
    ty.any(&Type::is_open)
}

impl Visit for Look {
    fn expr(&mut self, e: &Expr) {
        self.is_generic |= has_param(&e.ty);
        match &e.kind {
            Kind::Member(_)
            | Kind::Consumed(_)
            | Kind::Shared(..)
            | Kind::Emit(..)
            | Kind::Await(_)
            | Kind::Spawn(_)
            | Kind::Sleep(_)
            | Kind::Background(_)
            | Kind::Raw(_) => self.is_tied = true,
            Kind::Lend(place) => self.is_tied |= matches!(place.root, Root::State(_)),
            Kind::Try(_) => self.leaves = true,
            Kind::Call { func, types, .. } => {
                self.is_generic |= types.iter().any(has_param);
                self.funcs.insert(*func);
            }
            Kind::TypeCall { of, func, .. } => {
                self.is_generic |= has_param(of);
                self.funcs.insert(*func);
            }
            Kind::Method { func, .. } | Kind::Computed(_, func) | Kind::FuncValue(func) => {
                self.funcs.insert(*func);
            }
            Kind::Chain(_, hole, _) => {
                self.holes.insert(*hole);
            }
            Kind::Binary(..) | Kind::Within(..) | Kind::Interpolation(_) => self.compares = true,
            Kind::Library { name, .. } | Kind::LibraryStatic { name, .. } => {
                self.compares = true;
                self.library.insert(name);
            }
            _ => {}
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Assign(on, ..) | Stmt::Mutate { on, .. } | Stmt::MutateOwn { on, .. } = stmt {
            self.is_tied |= matches!(on.root, Root::State(_));
        }
        match stmt {
            Stmt::Print(_) | Stmt::Raw(_) => self.is_tied = true,
            Stmt::Return(_) | Stmt::Break | Stmt::Continue => self.leaves = true,
            // The state of a component or service.
            Stmt::Assign(on, ..) | Stmt::Mutate { on, .. } if matches!(on.root, Root::State(_)) => {
                self.is_tied = true;
            }
            Stmt::MutateOwn { on, func, .. } => {
                self.is_tied |= matches!(on.root, Root::State(_));
                self.funcs.insert(*func);
            }
            _ => {}
        }
    }
}

/// Finds them in a program.
#[derive(Debug)]
pub struct Closed<'p> {
    program: &'p Program,
    /// What each function does and mentions.
    looks: Vec<Look>,
    /// Functions that may do something.
    tied: BTreeSet<usize>,
    /// Whether one of those can be called where values are compared or described.
    is_tied_to_order: bool,
}

impl<'p> Closed<'p> {
    /// Looks at all functions of a program.
    pub fn new(program: &'p Program) -> Self {
        let looks: Vec<Look> = (program.funcs.iter())
            .map(|func| {
                let mut look = Look {
                    // Only what is around a function of a component knows its name.
                    is_tied: func.mode == Mode::Async
                        || func.needs.is_some()
                        || matches!(func.owner, Owner::Part(_)),
                    ..Look::default()
                };
                for value in func.params.iter().filter_map(|p| p.default.as_ref()) {
                    look.walk_expr(value);
                }
                match &func.body {
                    Some(Body::Expr(e)) => look.walk_expr(e),
                    Some(Body::Block(block)) => look.walk_block(block),
                    None => {}
                }
                look
            })
            .collect();
        let name = |func: usize| program.name(program.funcs[func].name);
        let is_of_order = |func: usize| matches!(name(func), "compare" | "describe");
        let mut tied: BTreeSet<usize> = BTreeSet::new();
        loop {
            let is_tied_to_order = tied.iter().any(|func| is_of_order(*func));
            // A function of a trait stands for those of all types.
            let names: BTreeSet<&str> = tied.iter().map(|func| name(*func)).collect();
            let more = looks.iter().enumerate().filter(|(i, look)| {
                look.is_tied
                    || (look.compares && is_tied_to_order)
                    || (look.funcs.iter()).any(|func| names.contains(name(*func)))
                    || (program.funcs[*i].body.is_none() && names.contains(name(*i)))
            });
            let more: BTreeSet<usize> = more.map(|(i, _)| i).collect();
            if more == tied {
                return Self {
                    program,
                    looks,
                    tied,
                    is_tied_to_order,
                };
            }
            tied = more;
        }
    }

    /// Whether an expression could be a constant, as far as its text says.
    pub fn is_closed(&self, e: &Expr) -> bool {
        let is_data = !e.ty.any(&|t| {
            matches!(
                t,
                Type::Func(..)
                    | Type::Void
                    | Type::View
                    | Type::Text(_)
                    | Type::Param(_)
                    | Type::Of(..)
            )
        });
        // What is written there already, or can only stand in a loop.
        if !is_data
            || matches!(
                e.kind,
                Kind::Lit(..) | Kind::None | Kind::Const(_) | Kind::Range(..)
            )
        {
            return false;
        }
        let mut look = Look::default();
        look.walk_expr(e);
        if look.is_tied
            || look.leaves
            || look.is_generic
            || (look.compares && self.is_tied_to_order)
            || look.funcs.iter().any(|func| self.tied.contains(func))
        {
            return false;
        }
        let alone = Program {
            items: vec![Item::Const(0, None, e.clone())],
            ..Program::default()
        };
        let bound = local_names(&alone);
        uses(e)
            .iter()
            .all(|id| bound.contains(id) || look.holes.contains(id))
    }

    /// Whether an expression calls one of these functions of the library, or a function that does.
    pub fn calls(&self, e: &Expr, library: &[&str]) -> bool {
        let mut look = Look::default();
        look.walk_expr(e);
        let is_wanted = |look: &Look| library.iter().any(|name| look.library.contains(name));
        let name = |func: usize| self.program.name(self.program.funcs[func].name);
        let (mut called, mut next) = (BTreeSet::new(), vec![&look]);
        while let Some(look) = next.pop() {
            if is_wanted(look) {
                return true;
            }
            // A function of a trait stands for those of all types.
            for (i, inner) in self.looks.iter().enumerate() {
                let is_called = look.funcs.iter().any(|func| name(*func) == name(i))
                    || look.compares && matches!(name(i), "compare" | "describe");
                if is_called && called.insert(i) {
                    next.push(inner);
                }
            }
        }
        false
    }

    /// The value of such an expression, if it has one soon.
    pub fn value(&self, e: &Expr) -> Option<Value> {
        let mut eval = Eval::new(self.program, 20_000);
        eval.eval(&mut Frame::default(), e).ok()
    }
}
