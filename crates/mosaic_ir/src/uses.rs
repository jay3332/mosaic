//! How long values are needed, and what may change meanwhile. For backends in which values have owners.
//!
//! ```
//! # use mosaic_ir::{builder::*, uses::{Body, Calls, Uses}, *};
//! # let mut b = Builder::new();
//! # let f = b.func("f", &[], TypeTable::STR, |f| {
//! #     let (s, declare) = f.bind("s", string("a"));
//! #     block(vec![declare], f.get(s))
//! # });
//! # let program = b.finish();
//! let calls = Calls::of(&program); // once for the program
//! let uses = Uses::of(&calls, Body::Func(f)); // for each function and each code
//! # assert!(!uses.local(LocalId(0)).is_changed);
//! ```
//!
//! Codes of views have locals of their own and are bodies like functions: [`Body::Code`]. Handlers, `watch`es and `mount`s are
//! functions. Expressions are looked up by their address in the program.
//!
//! # Rules
//!
//! These say exactly what an answer means. Whatever isn't certain gets the answer that costs more and is always right, given
//! first.
//!
//! **Reads.** A local is read by [`ExprKind::Local`], and by every change of a part of it: a place with a path, `place += e` and
//! [`ExprKind::CallMut`]. A function value reads what it captures when it is made. The codes in a [`ExprKind::MakeView`] may read
//! at any time later. The last value of a parameter that is changed in place ([`crate::Func::inout_self`]) is read when the
//! function ends in any way. A `defer` reads when its block is left, which includes cancelling the task at an `await`.
//!
//! **[`Uses::is_last`]** `false`, or `true`: on every path from here, the value that the local has now isn't needed any more
//! once the operation that uses this read is done, and until then nobody else needs it:
//! - the local isn't read again before it gets another value or its scope ends, in later rounds of loops neither;
//! - no other local that [borrows](LocalUse::borrows) from it is read again;
//! - no operand that comes before it, of the same operation or of one around it, reads the local, as the first `x` in `f(x, x)`
//!   and in `f(x.count, g(x))` does. So a backend may evaluate operands late, or in any order. What a `for` around it goes
//!   through counts too. Numbers and the like have no owner, and this isn't said about them.
//!
//! So a backend may hand on the value together with its owner, if the local has one. It has none when the backend made it a
//! borrower, nor when it is a parameter that the caller keeps. A capture belongs to the function value, which can be called
//! again: never `true`. In a `defer` it is never `true` either. When a local that borrows is set from it, as in
//! `let y = x.name` or `match x { … }`, the value stays where it is for that local, also if `x` isn't used again.
//!
//! **[`LocalUse::borrows`]** `false`, or `true`: the local can point into the place where its value comes from, without an
//! owner of its own. From where it is set until its last read, and until the operation with that read and those around it have
//! all their operands and are done, nothing changes that place or anything that the place is a part of, and the owner isn't
//! given away. A call begins when all of its arguments are there, so a local that was declared in one of them in order to make a
//! number is done before the function changes anything. When the value is a new one, there is no such place, and the answer is
//! `false`; but the names of a `for` point into what it goes through, which the loop has to keep until it ends, also when that
//! is new.
//!
//! When it is `false`, the value has to be taken from its place where the local is set, also when it is a number: the place can
//! have another value when the local is read. This holds for the names in patterns too.
//!
//! **[`Uses::outlives`]** `true`, or `false`: this function value is gone when the operation it is made for is done, because it
//! is only called, or passed to functions that [don't keep](Calls::keeps) it.
//!
//! **[`Uses::changes`]** and **[`Uses::changes_of_call`]**: all that evaluating an expression, or its last step alone, may
//! change. What follows from a change is in it as well: with a `state`, the `computed` cells that read it, directly or through
//! others. A `let` in the expression isn't a change, as nobody could read the local before. These are the rules:
//!
//! - A function changes what its code changes, and what the functions that it calls change. A function of another instance changes
//!   the service that this instance implements.
//! - A call of a function of a service does what any implementation in the program does.
//! - Calling an action (a function value that gives nothing or is async) can change every cell, unless it is known which
//!   function it is. Other function values change nothing, with one exception in the language: a lambda that is written as an
//!   argument of a pure function. So such a call changes what the lambda changes, and inside of the function that gets it,
//!   calling the parameter can change every cell.
//! - An event, a foreign function that isn't pure, and making a service can change every cell of every instance.
//! - Properties, items, and what the scene and the platform set only change between turns, so only where something waits.
//!   Contexts can change with any service.
//! - Calling an async function runs it up to its first wait. Only `await` waits.

use std::collections::{BTreeSet, HashMap, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec};

use self::effect::{Effect, Look, Table};
use crate::{
    CellId, Code, CompId, Expr, FuncBody, FuncId, Local, LocalId, Program, ServiceId,
    visit::Visitor,
};

mod effect;
mod keep;
mod last;
mod origin;

/// Code with locals of its own.
#[derive(Clone, Copy, Debug)]
pub enum Body<'p> {
    /// A function written in Mosaic, with the instance that it runs in as [`crate::Func::owner`].
    Func(FuncId),
    /// A code of a component, or of none.
    Code(Option<CompId>, &'p Code),
}

/// What calling the functions of a program does to cells and arguments. Made once for a program.
pub struct Calls<'p> {
    table: Table<'p>,
}

impl<'p> Calls<'p> {
    /// Looks at every function of a program, which must be the result of [`crate::mono`].
    pub fn of(program: &'p Program) -> Self {
        Self {
            table: Table::of(program),
        }
    }

    /// Whether a function may keep a function value or a view that it gets, or something with one in it, after it returned:
    /// store it, return it, or give it to something that does. `param` counts from the first parameter after the captures. Of
    /// values that can't hold any, this says nothing.
    pub fn keeps(&self, func: FuncId, param: u32) -> bool {
        let f = &self.table.program.funcs[func];
        let keep = self.table.keeps[func.index()].get((f.captures + param) as usize);
        f.is_async || keep.is_none_or(|k| k.stores || k.returns || k.in_self)
    }

    /// What calling a function may change, whoever calls it with whatever function values. The cells are those of the component
    /// that the function belongs to, and an instance of any other sees `everything`. [`Uses::changes_of_call`] knows more about
    /// one call.
    pub fn changes(&self, func: FuncId) -> Changes {
        let program = self.table.program;
        let owner = program.funcs[func].owner.map(|(comp, _)| comp);
        let effect = self.table.effect(func);
        let mut changes = self.table.seen(effect, owner);
        let is_service = owner.is_some_and(|comp| program.comps[comp].implements.is_some());
        changes.everything |= !effect.services.is_empty() && owner.is_none()
            || !effect.cells.is_empty() && is_service;
        changes
    }
}

/// How one local of a body is used.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LocalUse {
    /// It may get another value, or one of its parts may, after it was set.
    pub is_changed: bool,
    /// A function value or view that may live longer than the operation it is made for has its value.
    pub is_captured: bool,
    /// It can point into the place where its value comes from. See the [rules](self#rules).
    pub borrows: bool,
}

/// What evaluating something may change.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Changes {
    /// Every cell of every instance, except that properties, items and the like only change when `waits` is set too.
    pub everything: bool,
    /// It waits, and other turns may run meanwhile, which change every cell and context.
    pub waits: bool,
    /// Cells of the instance that the code runs in: all of them, also with `everything`. Without a component, there are none.
    pub cells: BitSet,
    /// Locals of the body.
    pub locals: BitSet,
    /// Services whose functions may have changed their cells.
    pub services: BTreeSet<ServiceId>,
    /// With `everything`, the cells of the instance that change only when something waits.
    steady: BitSet,
}

impl Changes {
    /// The answer that is always right.
    pub fn everything() -> Self {
        Self {
            everything: true,
            waits: true,
            ..Self::default()
        }
    }
    /// Whether nothing changes.
    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }
    /// Whether this cell of the instance may change. For what [`Calls::changes`] gives, also where the function is called from.
    pub fn cell(&self, cell: CellId) -> bool {
        self.waits
            || self.cells.contains(cell.index())
            || self.everything && !self.steady.contains(cell.index())
    }
    /// Whether this local may change.
    pub fn local(&self, local: LocalId) -> bool {
        self.locals.contains(local.index())
    }
    /// Adds other changes.
    pub fn add(&mut self, other: &Self) {
        if other.everything {
            let is_steady = |i: &usize| !self.everything || self.steady.contains(*i);
            self.steady = other.steady.iter().filter(is_steady).collect();
        }
        self.everything |= other.everything;
        self.waits |= other.waits;
        self.cells.union_with(&other.cells);
        self.locals.union_with(&other.locals);
        self.services.extend(&other.services);
    }
    /// Whether contexts may have other values afterwards.
    pub fn contexts(&self) -> bool {
        self.everything || self.waits || !self.services.is_empty()
    }
}

/// Answers about one body. See the [module](self).
pub struct Uses<'a> {
    calls: &'a Calls<'a>,
    comp: Option<CompId>,
    declared: &'a IndexVec<LocalId, Local>,
    given: usize,
    locals: IndexVec<LocalId, LocalUse>,
    last: HashSet<*const Expr>,
    /// Function values that are gone when what they are made for is done.
    gone: HashSet<*const Expr>,
    /// What calling the locals does that are function values and never change.
    names: HashMap<LocalId, Effect>,
}

impl<'a> Uses<'a> {
    /// Looks at one body.
    pub fn of(calls: &'a Calls<'a>, body: Body<'a>) -> Self {
        let table = &calls.table;
        let (comp, declared, expr, captures, params, this) = match body {
            Body::Func(id) => {
                let f = &table.program.funcs[id];
                let expr = match &f.body {
                    FuncBody::Expr(e) => Some(e),
                    _ => None,
                };
                let comp = f.owner.map(|(comp, _)| comp);
                let this = f.inout_self.then_some(LocalId(f.captures));
                (comp, &f.locals, expr, f.captures, f.params, this)
            }
            Body::Code(comp, code) => (comp, &code.locals, Some(&code.expr), 0, 0, None),
        };
        let mut uses = Self {
            calls,
            comp,
            declared,
            given: (captures + params) as usize,
            locals: IndexVec::new(),
            last: HashSet::new(),
            gone: HashSet::new(),
            names: HashMap::new(),
        };
        let Some(expr) = expr else {
            uses.locals = (declared.iter()).map(|_| LocalUse::default()).collect();
            return uses;
        };
        let mut look = Look::new(table, comp, declared, uses.given);
        look.expr(expr);
        uses.names = look.into_names();
        let origins = origin::find(table, declared, uses.given, expr);
        let mut walk = last::Walk::new(last::About {
            table,
            comp,
            locals: declared,
            captures,
            given: uses.given,
            this,
            names: &uses.names,
            origins: &origins,
        });
        walk.body(expr);
        let (last, borrows) = (walk.last, walk.borrows);
        uses.last = last;
        let (gone, captured) =
            keep::Flow::new(table, declared.len(), this.map(|id| id.0)).body(expr);
        uses.gone = gone;
        uses.locals = (borrows.iter().enumerate())
            .map(|(i, borrows)| LocalUse {
                is_changed: origins.changed.contains(i),
                is_captured: captured.contains(i),
                borrows: *borrows,
            })
            .collect();
        uses
    }

    /// Whether this [`ExprKind::Local`](crate::ExprKind::Local) is the last use of the value that the local has. See the
    /// [rules](self#rules).
    pub fn is_last(&self, read: &Expr) -> bool {
        self.last.contains(&std::ptr::from_ref(read))
    }

    /// How a local is used.
    pub fn local(&self, id: LocalId) -> LocalUse {
        self.locals[id]
    }

    /// Whether this [`ExprKind::Closure`](crate::ExprKind::Closure) or [`ExprKind::ViewBlock`](crate::ExprKind::ViewBlock) may
    /// live longer than the operation that it is made for.
    pub fn outlives(&self, value: &Expr) -> bool {
        !self.gone.contains(&std::ptr::from_ref(value))
    }

    /// What evaluating a part of the body may change.
    pub fn changes(&self, e: &Expr) -> Changes {
        self.look(|look| look.expr(e))
    }

    /// What a call, or another operation, may change itself, once its operands are there. With what the function values do that
    /// it gets.
    pub fn changes_of_call(&self, e: &Expr) -> Changes {
        self.look(|look| look.node(e))
    }

    fn look(&self, go: impl FnOnce(&mut Look<'_, 'a>)) -> Changes {
        let table = &self.calls.table;
        let mut look =
            Look::new(table, self.comp, self.declared, self.given).with_names(&self.names);
        go(&mut look);
        let mut changes = table.seen(&look.effect, self.comp);
        changes.locals = look.changed;
        changes
    }
}
