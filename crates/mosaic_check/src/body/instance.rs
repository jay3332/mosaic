//! What names around code in a component or service mean.

use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::{BlockId, CellId, CompId, FuncId, TyId};

use crate::decl::{Needed, Sig};
use crate::hash::Map;
use crate::index::DefinitionId;

/// A component or service around code. Its members are found by their names, and `self` stands for it.
///
/// Whoever checks components makes one for each of them, with the types of all members, and hands it to the
/// [`super::Body`]s of its functions and expressions.
#[derive(Debug)]
pub(crate) struct Instance {
    /// The component and the innermost of its blocks around the code, which functions and lambdas in it belong to.
    pub owner: (CompId, BlockId),
    /// For messages.
    pub name: Symbol,
    pub members: Map<Symbol, InstanceName>,
    /// Services and contexts that it consumes, with the name that it gives them.
    pub consumed: Vec<(Symbol, Needed)>,
}

/// A member of an [`Instance`].
#[derive(Clone, Debug)]
pub(crate) struct InstanceName {
    pub def: DefinitionId,
    pub kind: InstanceKind,
}

/// The kinds of [`InstanceName`].
#[derive(Clone, Debug)]
pub(crate) enum InstanceKind {
    /// A property, `let` or anything else that code can only read.
    Cell(CellId, TyId, Change),
    /// A function.
    Func(FuncId),
    /// An event, with its number.
    Event(u32, Rc<Sig>),
}

/// How the value of a cell changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Change {
    /// Not as long as the instance lives.
    Never,
    /// With something that it is computed from, or by the parent.
    Derived,
    /// By assignments, which code can do. The word is what it is declared with: `state`.
    Assigned,
}
