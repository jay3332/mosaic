//! JavaScript: a tree, a reader and a printer.

pub mod names;
pub mod print;
pub mod read;
pub mod scope;
pub mod tree;
pub mod walk;
pub mod write;

use mosaic_base::Symbol;

pub use tree::{Expr, Func, Item, Name, Stmt, Var, Vars};

/// A module, ready to be written.
#[derive(Clone, Debug, Default)]
pub struct Script {
    /// All variables.
    pub vars: Vars,
    /// `import * as a from "…"`: variables and where they come from.
    pub imports: Vec<(Var, Symbol)>,
    /// Functions and constants. Each comes after those that it needs right away.
    pub items: Vec<Item>,
    /// How many of the items, from the first, belong to the runtime.
    pub of_runtime: usize,
    /// What runs when the module is loaded, after that.
    pub start: Vec<Stmt>,
    /// Variables that others can import, and the names for them.
    pub exports: Vec<(Var, Symbol)>,
    /// The script for workers, if some works of the program run there.
    pub worker: Option<Box<Script>>,
}
