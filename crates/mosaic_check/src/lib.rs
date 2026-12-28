//! Name resolution, type checking and lowering to the Mosaic IR.
#![forbid(unsafe_code)]

mod again;
mod ahead;
pub mod allow;
mod apps;
mod assets;
mod background;
mod binary;
mod body;
mod bounds;
mod case_numbers;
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
mod icons;
mod idle;
mod imports;
mod index;
mod kept;
mod kernels;
mod lacking;
mod lang;
mod language;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;
mod lent;
mod library;
mod look;
mod lost;
mod lost_part;
mod member_blocks;
mod member_hints;
mod members;
mod misfits;
mod names;
mod needed;
pub mod package;
mod painters;
mod paths;
pub mod patterns;
mod primitives;
mod private;
mod problems;
mod project;
pub mod refine;
mod services;
mod shaders;
mod signatures;
mod signs;
mod standards;
pub mod suggest;
mod syms;
mod templates;
mod text;
mod themes;
mod tokens;
mod trait_consts;
mod trait_types;
mod traits;
mod types;
mod unheard;
mod unknown_member;
mod unmet;
mod unused;
mod used;

pub use apps::{Exports, exports, start};
pub use assets::{Asset, Seen, is_picture};
pub use checker::{Checked, check};
pub use index::{Definition, DefinitionId, DefinitionKind, Meaning, SemanticIndex};
pub use library::{Reach, reach};
pub use look::{
    Called, Choice, ChoiceKind, Here, LOOK_STACK, Look, Looked, Origin, Parameter, look,
    look_on_this_thread,
};
pub use package::load;
pub use project::{PackageId, Project};
pub use themes::list::{TokenEntry, TokenValue, token_values};
pub use used::{check_for, check_shown, diagnose};
