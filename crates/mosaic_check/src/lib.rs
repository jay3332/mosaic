//! Name resolution, type checking and lowering to the Mosaic IR.
#![forbid(unsafe_code)]

mod body;
mod bounds;
mod checker;
pub mod codes;
mod collect;
mod comps;
mod consts;
mod decl;
mod declarations;
mod effects;
mod expansion;
mod exports;
mod finish;
mod functions;
mod hash;
mod index;
mod kept;
mod lang;
mod look;
mod lost;
mod members;
mod names;
mod needed;
pub mod package;
pub mod patterns;
mod primitives;
mod project;
pub mod refine;
pub mod services;
mod signatures;
pub mod suggest;
mod syms;
mod text;
mod tokens;
mod traits;
mod types;
mod used;

pub use checker::{Checked, check};
pub use index::{Definition, DefinitionId, DefinitionKind, Meaning, SemanticIndex};
pub use look::{Called, Choice, ChoiceKind, Here, Look, Looked, Origin, Parameter, look};
pub use package::load;
pub use project::{PackageId, Project};
pub use used::{check_for, diagnose};
