//! Name resolution, type checking and lowering to the Mosaic IR.
#![forbid(unsafe_code)]

mod again;
mod ahead;
mod apps;
mod assets;
mod body;
mod bounds;
mod checker;
mod circles;
pub mod codes;
mod collect;
mod comps;
mod consts;
mod decl;
mod declarations;
mod effects;
mod expansion;
mod exports;
mod externs;
mod finish;
mod finite;
mod functions;
mod hash;
mod heard;
mod idle;
mod index;
mod kept;
mod kernels;
mod lang;
mod language;
mod library;
mod look;
mod lost;
mod member_hints;
mod members;
mod misfits;
mod names;
mod needed;
pub mod package;
mod painters;
pub mod patterns;
mod primitives;
mod private;
mod problems;
mod project;
pub mod refine;
pub mod services;
mod shaders;
mod signatures;
pub mod suggest;
mod syms;
mod templates;
mod text;
mod themes;
mod tokens;
mod traits;
mod types;
mod unheard;
mod unused;
mod used;

pub use apps::{Exports, exports, start};
pub use assets::Asset;
pub use checker::{Checked, check};
pub use index::{Definition, DefinitionId, DefinitionKind, Meaning, SemanticIndex};
pub use library::get_ready;
pub use look::{
    Begun, Called, Choice, ChoiceKind, Here, LOOK_STACK, LibraryCode, Look, Looked, Origin,
    Parameter, begin_on_this_thread, look, look_on_this_thread,
};
pub use needed::{importers, is_same_outside};
pub use package::load;
pub use project::{PackageId, Project};
pub use themes::list::{TokenEntry, TokenValue, token_values};
pub use used::{check_for, diagnose};
