//! Everything around the instructions of a function.

use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{CellId, CompId, ContextId, FuncId, JsonOp, ServiceId, TyId};

use super::{N, Op, Pc, Repr, V};
use crate::Value;
use crate::intrinsics::Intrinsic;
use crate::plan::UsePlan;

/// How a number is written as text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Text {
    Bool,
    Int,
    UInt64,
    Float,
    Float32,
    Char,
    Color,
    Px,
    Fr,
    Deg,
    Duration,
    Ratio,
    Bytes,
}

/// A step to a part of a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Field(u32),
    Index(N),
    Key(V),
}

/// Steps that follow each other.
#[derive(Default)]
pub(crate) struct Path {
    pub steps: Vec<Step>,
    /// Where each step is in the source, if that isn't the same for all.
    pub spans: Vec<Span>,
}

/// Compiled code.
#[derive(Default)]
pub(crate) struct Chunk {
    /// For people.
    pub name: String,
    pub ops: Vec<Op>,
    /// Where each instruction comes from.
    pub spans: Vec<Span>,
    pub numbers: Vec<u64>,
    pub values: Vec<Value>,
    pub paths: Vec<Path>,
    pub library: Vec<Library>,
    pub expects: Vec<Expect>,
    /// Service instances that it makes: of which component, and which cells get the values.
    pub services: Vec<(CompId, Vec<CellId>)>,
    /// Components that it makes as views.
    pub uses: Vec<Rc<UsePlan>>,
    pub renders: Vec<Render>,
    /// What is written or read, and its type.
    pub json: Vec<(JsonOp, TyId)>,
    /// How many registers it uses.
    pub size: Size,
    /// Where the parameters go.
    pub params: Vec<Repr>,
    /// Where the captured values go: these registers.
    pub captures: Vec<Register>,
    pub result: Repr,
    /// Which register the result goes to. It is the second one if the first has the changed `self`.
    pub result_at: u16,
    /// The first parameter is changed and given back, in front of the result.
    pub inout: bool,
    pub is_async: bool,
    /// For each place at which it can wait inside of a `defer`: where to go on when it is cancelled. Sorted.
    pub cleanups: Vec<(Pc, Pc)>,
}

/// Numbers of registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Size {
    pub numbers: u16,
    pub values: u16,
}

/// A register, or none for `void`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Register {
    None,
    N(N),
    V(V),
}

/// A library function that is called.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Library {
    pub func: FuncId,
    pub what: Intrinsic,
    pub mutating: bool,
}

/// What to tell when an `expect` fails.
#[derive(Clone, Debug)]
pub(crate) struct Expect {
    /// Both sides of a comparison, with their types, in registers that hold them.
    pub sides: Option<[(Register, TyId); 2]>,
    /// The items for which it had to hold, those of the outermost `forall` first.
    pub among: Vec<Among>,
    /// The list or set in which nothing fits, for `exists`.
    pub tried: Option<(V, TyId)>,
    /// The call that gave the wrong answer.
    pub asked: Option<Asking>,
}

/// A call in an `expect`: which function, and what it was given.
#[derive(Clone, Debug)]
pub(crate) struct Asking {
    pub func: FuncId,
    pub given: Vec<Giving>,
}

/// An argument of such a call.
#[derive(Clone, Debug)]
pub(crate) struct Giving {
    pub span: Span,
    pub ty: TyId,
    pub value: Register,
    pub is_constant: bool,
}

/// An item of `forall`, or of `list.all`.
#[derive(Clone, Debug)]
pub(crate) struct Among {
    /// Nothing if the program gives it no name.
    pub name: Option<Symbol>,
    pub ty: TyId,
    pub value: Register,
    /// Holds the position after it. Items of a set have none.
    pub next: Option<N>,
}

/// What replaces a service: a new instance of a component with values for these cells, or an instance that is there.
pub(crate) type Replaced = Option<(CompId, Vec<CellId>)>;

/// `render C(…) with { … } at (w, h)`. Its values follow each other in this order.
#[derive(Clone, Debug)]
pub(crate) struct Render {
    pub comp: CompId,
    pub props: Vec<CellId>,
    /// Services that are replaced.
    pub services: Vec<(ServiceId, Replaced)>,
    pub contexts: Vec<ContextId>,
    /// Width and height are given.
    pub sized: bool,
}

impl Render {
    /// How many registers have its values.
    pub(crate) fn values(&self) -> u16 {
        let services: usize = self
            .services
            .iter()
            .map(|(_, made)| made.as_ref().map_or(1, |(_, cells)| cells.len()))
            .sum();
        (self.props.len() + services + self.contexts.len()) as u16 + if self.sized { 2 } else { 0 }
    }
}

impl Chunk {
    /// Whether its end can be reached from a place. It can't in `while true { await clock.sleep(1s) }`. That it may stop doesn't count.
    pub(crate) fn can_end(&self, from: Pc) -> bool {
        let mut seen = vec![false; self.ops.len()];
        let mut work = vec![from as usize];
        while let Some(at) = work.pop() {
            let Some(op) = self.ops.get(at) else {
                return true;
            };
            if std::mem::replace(&mut seen[at], true) {
                continue;
            }
            match *op {
                Op::Ret | Op::RetN { .. } | Op::RetV { .. } | Op::Keep { .. } | Op::Cleaned => {
                    return true;
                }
                Op::Panic { .. } | Op::Broken { .. } => {}
                Op::Jump { to } | Op::Again { to } => work.push(to as usize),
                mut op => {
                    work.extend(op.target().map(|to| *to as usize));
                    work.push(at + 1);
                }
            }
        }
        false
    }

    /// Where to go on when the call is cancelled while it waits at `pc`.
    pub(crate) fn cleanup(&self, pc: Pc) -> Option<Pc> {
        let at = self.cleanups.binary_search_by_key(&pc, |c| c.0).ok()?;
        Some(self.cleanups[at].1)
    }

    /// The `defer` that runs after the one that begins at `pc`.
    pub(crate) fn defer_after(&self, pc: Pc) -> Option<Pc> {
        // Both of these are only at the end of one.
        self.ops[pc as usize..].iter().find_map(|op| match *op {
            Op::Keep { cleanup } => Some(Some(cleanup)),
            Op::Cleaned => Some(None),
            _ => None,
        })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small() {
        assert!(size_of::<Op>() <= 12, "{}", size_of::<Op>());
    }
}
