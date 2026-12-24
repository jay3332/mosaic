//! Functions and views as values.

use std::rc::Rc;

use mosaic_ir::{BlockId, FuncId};
use mosaic_scene::Str;

use super::Fields;
use crate::instance::Scope;
use crate::views::Made;

/// A function value. Call it with [`crate::Cx::call`].
#[derive(Clone)]
pub struct Closure {
    /// What it runs.
    pub callee: Callee,
    /// Values it took along, which come before its parameters.
    pub captures: Fields,
    /// Where it was made, if it uses cells of a component.
    pub scope: Option<Rc<Scope>>,
}

/// What a [`Closure`] runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Callee {
    /// A function.
    Func(FuncId),
    /// A view block with parameters. Calling it gives a [`View::Block`].
    Block(BlockId),
}

/// A `View` value. It is only a description: views are made where it is shown.
#[derive(Clone)]
pub enum View {
    /// Text.
    Text(Str),
    /// A view block.
    Block(Block),
    /// A component with its properties.
    Comp(Rc<Made>),
}

/// A view block together with the place whose cells it uses.
#[derive(Clone)]
pub struct Block {
    /// Which block of the component of `scope`.
    pub block: BlockId,
    /// The block instance around it in the source.
    pub scope: Rc<Scope>,
    /// Its parameters.
    pub args: Fields,
}
