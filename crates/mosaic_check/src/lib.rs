//! Name resolution, type checking and lowering to the Mosaic IR.
#![forbid(unsafe_code)]

mod body;
mod checker;
pub mod codes;
mod collect;
mod consts;
mod decl;
mod declarations;
mod effects;
mod expansion;
mod finish;
mod hash;
mod index;
mod lang;
mod members;
mod names;
pub mod package;
pub mod patterns;
mod project;
pub mod refine;
mod signatures;
pub mod suggest;
mod syms;
mod text;
mod traits;
mod types;

pub use checker::{Checked, check};
pub use index::{Definition, DefinitionId, DefinitionKind, Meaning, SemanticIndex};
pub use package::load;
pub use project::{PackageId, Project};
