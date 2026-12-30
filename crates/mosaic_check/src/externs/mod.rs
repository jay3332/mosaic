//! `extern` blocks: types, constants and functions of libraries in other languages.
//!
//! What a block declares belongs to the module like everything else, so its names, structs and functions go through the same
//! code as others. Here is what only foreign ones have: options, `out`, `keep`, `close:`, `cancel:`, `count:`, `free:`, and
//! types that must be able to cross the border, which is in [`border`].

mod block;
pub(crate) mod border;
mod called;
mod memory;
mod options;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{EnumId, FuncId, StructId, TyId};
use mosaic_syntax::ast::{self, Ident};

use crate::decl::{ModuleId, OpaqueDeclId};

/// What is known of an `extern` block, next to [`mosaic_ir::Extern`].
#[derive(Clone)]
pub(crate) struct ExternInfo<'a> {
    pub ast: &'a ast::Extern,
    pub module: ModuleId,
    /// `None` if there is no such language, which was reported.
    pub lang: Option<Lang>,
    /// Handles, with the functions after `close:` and `cancel:`.
    pub types: Vec<(OpaqueDeclId, [Option<Ident>; 2])>,
    pub structs: Vec<StructId>,
    pub enums: Vec<EnumId>,
    /// Its functions, and those that read its constants.
    pub funcs: Vec<(FuncId, Declared<'a>)>,
    /// What stands in the signatures of its functions, without those with type parameters.
    pub heads: Vec<Head<'a>>,
}

impl ExternInfo<'_> {
    /// The types that the library knows.
    pub fn known(&self) -> border::Own<'_> {
        border::Own {
            structs: &self.structs,
            enums: &self.enums,
        }
    }
}

/// What a foreign function takes and gives.
#[derive(Clone)]
pub(crate) struct Head<'a> {
    pub ast: &'a ast::Func,
    /// Its place in the library.
    pub index: u32,
    /// The types of all parameters, also of `out` ones.
    pub params: Vec<TyId>,
    /// The result, if there is one, and the `out` parameters: each type with its place and what stands behind it.
    pub gives: Vec<(TyId, Span, Option<&'a ast::Given>)>,
}

/// What a foreign function was declared as.
#[derive(Clone, Copy)]
pub(crate) enum Declared<'a> {
    Func(&'a ast::Func, Option<&'a ast::StrLit>),
    Const(Ident, &'a ast::Type),
}

/// The languages of foreign code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lang {
    C,
    Rust,
    Js,
    Swift,
    Kotlin,
    Wasm,
}

impl Lang {
    pub const ALL: [Self; 6] = [
        Self::C,
        Self::Js,
        Self::Rust,
        Self::Swift,
        Self::Kotlin,
        Self::Wasm,
    ];

    /// The word after `extern`.
    pub fn word(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Rust => "rust",
            Self::Js => "js",
            Self::Swift => "swift",
            Self::Kotlin => "kotlin",
            Self::Wasm => "wasm",
        }
    }

    /// What people call it.
    pub fn name(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::Rust => "Rust",
            Self::Js => "JavaScript",
            Self::Swift => "Swift",
            Self::Kotlin => "Kotlin",
            Self::Wasm => "WebAssembly",
        }
    }

    /// The targets that its libraries run on.
    pub fn targets(self) -> &'static [&'static str] {
        match self {
            Self::C => &["macos", "windows", "linux", "ios", "android", "terminal"],
            Self::Js | Self::Rust | Self::Wasm => &[
                "web", "macos", "windows", "linux", "ios", "android", "terminal",
            ],
            Self::Swift => &["macos", "ios"],
            Self::Kotlin => &["android"],
        }
    }

    pub fn from_word(word: Symbol) -> Option<Self> {
        Self::ALL.into_iter().find(|lang| word == lang.word())
    }
}

/// The place of a word at the start of something.
fn word_at(span: Span, word: &str) -> Span {
    Span::new(span.file, span.start, span.start + word.len() as u32)
}
