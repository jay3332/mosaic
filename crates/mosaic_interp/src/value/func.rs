//! Functions and views as values.

use std::rc::Rc;

use mosaic_ir::{BlockId, FuncId};
use mosaic_scene::Str;

use super::{Fields, Value};
use crate::instance::Scope;
use crate::task::{Task, Told};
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

impl std::fmt::Debug for Closure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a function")
    }
}

/// What a [`Closure`] runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Callee {
    /// A function.
    Func(FuncId),
    /// A view block with parameters. Calling it gives a [`View::Block`].
    Block(BlockId),
    /// A function that is worked out when it is called for the first time, and gives the same value from then on.
    Once,
}

impl Closure {
    /// A function without parameters that calls another one at most once.
    pub(crate) fn once(func: Value) -> Self {
        // A task keeps the value.
        let known = Task::new(None);
        known.told.set(Told::Once);
        Self {
            callee: Callee::Once,
            captures: Fields::from(vec![func, Value::Task(known)]),
            scope: None,
        }
    }

    /// The function that one with [`Callee::Once`] calls, and what keeps its value.
    pub(crate) fn as_once(&self) -> (&Rc<Self>, &Rc<Task>) {
        (self.captures[0].as_func(), self.captures[1].as_task())
    }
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
