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
//! Codes of views have locals of their own and are bodies like functions: [`Body::Code`]. Handlers, `watch`es and `mount`s are functions.
//! Expressions are looked up by their address in the program.
//!
//! # Rules
//!
//! These say exactly what an answer means. Whatever isn't certain gets the answer that costs more and is always right, given first.
//!
//! **Reads.** A local is read by [`ExprKind::Local`], and by every change of a part of it: a place with a path, `place += e` and
//! [`ExprKind::CallMut`]. A function value reads what it captures when it is made. The codes in a [`ExprKind::MakeView`] may read
//! at any time later. The last value of a parameter that is changed in place ([`crate::Func::inout_self`]) is read when the
//! function ends in any way. A `defer` reads when its block is left, which includes cancelling the task at an `await`.
//!
//! **[`Uses::is_last`]** `false`, or `true`: on every path from here, the value that the local has now isn't needed any more once the
//! operation that uses this read is done, and until then nobody else needs it:
//! - the local isn't read again before it gets another value or its scope ends, in later rounds of loops neither;
//! - no other local that [borrows](LocalUse::borrows) from it is read again;
//! - no operand that was evaluated before, of the same operation or one around it, may still hold the value or a part of it, as the
//!   first `x` in `f(x, x)` does; nor does a `for` or `match` around it go through this value.
//!
//! So a backend may hand on the value together with its owner, if the local has one. It has none when the backend made it a borrower,
//! nor when it is a parameter that the caller keeps, or a capture, which belongs to the function value.
//!
//! **[`LocalUse::borrows`]** `false`, or `true`: the local can point into the place where its value comes from, without an owner of its own.
//! From where it is set until its last read, nothing changes that place, or anything that the place is a part of. When the value
//! is a new one, there is no such place, and the answer is `false`.
//!
//! **[`Uses::outlives`]** `true`, or `false`: this function value is gone when the operation it is made for is done, because it is only
//! called, or passed to functions that [don't keep](Calls::keeps) it.
//!
//! **[`Uses::changes`]** everything, or a [`Changes`] with all that evaluating an expression may change. What it changes and what can
//! follow from that are both in it: with a `state`, the `computed` cells that read it, directly or through others.

use std::collections::BTreeSet;

use mosaic_base::{BitSet, Idx, IndexVec};

use crate::{
    CellId, Code, CompId, Expr, ExprKind, FuncId, Local, LocalId, Program, ServiceId,
    visit::{Visitor, read},
};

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
    program: &'p Program,
}

impl<'p> Calls<'p> {
    /// Looks at every function of a program, which must be the result of [`crate::mono`].
    pub fn of(program: &'p Program) -> Self {
        Self { program }
    }

    /// Whether a function may keep an argument after it returned: store it, return it as a part of its result, or give it to something
    /// that does. `param` counts from the first parameter after the captures. Of numbers and the like it doesn't matter.
    pub fn keeps(&self, _func: FuncId, _param: u32) -> bool {
        true
    }

    /// What calling a function may change, as seen by the instance that it runs in. Without the locals of the caller.
    pub fn changes(&self, _func: FuncId) -> Changes {
        Changes::everything()
    }
}

/// How one local of a body is used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
    /// Every cell of every instance, except that properties and items only change when `waits` is set too.
    pub everything: bool,
    /// It waits, and other turns may run meanwhile, which change every cell and context.
    pub waits: bool,
    /// Cells of the instance.
    pub cells: BitSet,
    /// Locals of the body.
    pub locals: BitSet,
    /// Services whose functions may have changed their cells.
    pub services: BTreeSet<ServiceId>,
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
    /// Whether this cell of the instance may change.
    pub fn cell(&self, cell: CellId) -> bool {
        self.everything || self.waits || self.cells.contains(cell.index())
    }
    /// Whether this local may change.
    pub fn local(&self, local: LocalId) -> bool {
        self.locals.contains(local.index())
    }
    /// Whether contexts may have other values afterwards.
    pub fn contexts(&self) -> bool {
        self.everything || self.waits || !self.services.is_empty()
    }
}

/// Answers about one body. See the [module](self).
pub struct Uses<'a> {
    calls: &'a Calls<'a>,
    locals: IndexVec<LocalId, LocalUse>,
}

impl<'a> Uses<'a> {
    /// Looks at one body.
    pub fn of(calls: &'a Calls<'a>, body: Body<'a>) -> Self {
        let none = IndexVec::new();
        let locals: &IndexVec<LocalId, Local> = match body {
            Body::Func(id) => &calls.program.funcs[id].locals,
            Body::Code(_, code) => &code.locals,
        };
        let _ = none as IndexVec<LocalId, Local>;
        let locals = locals.iter().map(|local| LocalUse {
            is_changed: local.mutable,
            is_captured: true,
            borrows: false,
        });
        Self {
            calls,
            locals: locals.collect(),
        }
    }

    /// Whether this [`ExprKind::Local`] is the last use of the value that the local has. See the [rules](self#rules).
    pub fn is_last(&self, _read: &Expr) -> bool {
        false
    }

    /// How a local is used.
    pub fn local(&self, id: LocalId) -> LocalUse {
        self.locals[id]
    }

    /// Whether this [`ExprKind::Closure`] or [`ExprKind::ViewBlock`] may live longer than the operation that it is made for.
    pub fn outlives(&self, _value: &Expr) -> bool {
        true
    }

    /// What evaluating a part of the body may change.
    pub fn changes(&self, e: &Expr) -> Changes {
        struct Locals(BitSet);
        impl Visitor for Locals {
            fn expr(&mut self, e: &Expr) {
                read::walk_expr(self, e);
            }
            fn local(&mut self, id: &LocalId) {
                self.0.insert(id.index());
            }
        }
        let _ = self.calls;
        if matches!(e.kind, ExprKind::Const(_) | ExprKind::Local(_)) {
            return Changes::default();
        }
        let mut locals = Locals(BitSet::new());
        locals.expr(e);
        Changes {
            locals: locals.0,
            ..Changes::everything()
        }
    }
}
