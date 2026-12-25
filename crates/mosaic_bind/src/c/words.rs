//! The words of C that make types.

use super::tree::{Kind, Sizes};

/// Words that say nothing about types.
pub(super) const IGNORED: &[&str] = &[
    "extern",
    "static",
    "register",
    "auto",
    "restrict",
    "__restrict",
    "__restrict__",
    "__extension__",
    "inline",
    "__inline",
    "__inline__",
    "__forceinline",
    "_Noreturn",
    "noreturn",
    "__cdecl",
    "__stdcall",
    "__fastcall",
    "__thiscall",
    "__vectorcall",
    "__ptr64",
    "__ptr32",
    "__unaligned",
    "_Null_unspecified",
    "_Thread_local",
    "thread_local",
    "__thread",
    "constexpr",
    "__w64",
    "__sptr",
    "__uptr",
];

/// Words with something in parentheses behind them.
pub(super) const WITH_PARENTHESES: &[&str] = &[
    "__attribute__",
    "__attribute",
    "__declspec",
    "_Alignas",
    "alignas",
    "__asm__",
    "__asm",
    "asm",
    "__pragma",
];

/// Whether a word begins a type.
pub(super) fn begins_type(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "__signed__"
            | "unsigned"
            | "_Bool"
            | "bool"
            | "_Complex"
            | "struct"
            | "union"
            | "enum"
            | "const"
            | "volatile"
            | "typedef"
            | "__int64"
            | "__int128"
            | "_Atomic"
            | "_BitInt"
            | "typeof"
            | "__typeof__"
    ) || IGNORED.contains(&word)
}

/// The words of a type, in any order: `long unsigned int`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Specifier<'a> {
    pub base: Option<Kind<'a>>,
    is_signed: Option<bool>,
    shorts: u32,
    longs: u32,
    /// `_Complex`
    strange: Option<&'static str>,
}

impl<'a> Specifier<'a> {
    /// Whether there is nothing yet that says which type it is.
    pub(super) fn is_empty(&self) -> bool {
        self.base.is_none() && self.is_signed.is_none() && self.shorts + self.longs == 0
    }

    /// Adds a word. `false` if it isn't one of a type.
    pub(super) fn add(&mut self, word: &str) -> bool {
        let whole = |bits| Kind::Int {
            bits,
            is_signed: true,
        };
        let base = match word {
            "signed" | "__signed" | "__signed__" => {
                self.is_signed = Some(true);
                return true;
            }
            "unsigned" => {
                self.is_signed = Some(false);
                return true;
            }
            "short" => {
                self.shorts += 1;
                return true;
            }
            "long" => {
                self.longs += 1;
                return true;
            }
            "_Complex" | "__complex__" | "_Imaginary" => {
                self.strange = Some("_Complex");
                return true;
            }
            "_Atomic" => {
                self.strange = Some("_Atomic");
                return true;
            }
            // `short int` is a `short`.
            "int" if self.shorts + self.longs > 0 => return true,
            "int" => whole(32),
            "char" => Kind::Char,
            "void" => Kind::Void,
            "_Bool" | "bool" => Kind::Bool,
            "float" => Kind::Float { bits: 32 },
            "double" => Kind::Float { bits: 64 },
            "__int8" => whole(8),
            "__int16" => whole(16),
            "__int32" => whole(32),
            "__int64" => whole(64),
            "__int128" | "__int128_t" => whole(128),
            "__uint128_t" => {
                self.is_signed = Some(false);
                whole(128)
            }
            _ => return false,
        };
        // A word such as `_Foo` before it was no type.
        if !matches!(self.base, None | Some(Kind::Other(_))) {
            return false;
        }
        self.base = Some(base);
        true
    }

    /// The type that the words make. `None` if they make none.
    pub(super) fn kind(self, sizes: Sizes) -> Option<Kind<'a>> {
        let is_empty = self.is_empty();
        let is_signed = self.is_signed.unwrap_or(true);
        if let Some(strange) = self.strange {
            return Some(Kind::Other(strange));
        }
        Some(match self.base {
            Some(Kind::Char) => match self.is_signed {
                Some(is_signed) => Kind::Int { bits: 8, is_signed },
                None => Kind::Char,
            },
            Some(Kind::Float { bits: 64 }) if self.longs > 0 => Kind::Other("long double"),
            // `int` before `long`, too.
            None | Some(Kind::Int { bits: 32, .. }) if !is_empty => match (self.shorts, self.longs)
            {
                (0, 0) => Kind::Int {
                    bits: 32,
                    is_signed,
                },
                (0, 1) => Kind::Long {
                    bits: sizes.long,
                    is_signed,
                },
                (0, _) => Kind::Int {
                    bits: 64,
                    is_signed,
                },
                _ => Kind::Int {
                    bits: 16,
                    is_signed,
                },
            },
            Some(Kind::Int { bits, .. }) => Kind::Int { bits, is_signed },
            Some(other) => other,
            None => return None,
        })
    }
}
