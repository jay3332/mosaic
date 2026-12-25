//! What a C header declares.

use std::collections::{BTreeMap, HashMap};

use super::lexer::{At, Macro};

/// A type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Ty<'a> {
    pub kind: Kind<'a>,
    /// `const`, for the type itself: in `const char *p`, `char` is.
    pub is_const: bool,
    /// `volatile`, in the same way.
    pub is_volatile: bool,
}

/// The kinds of types.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Kind<'a> {
    Void,
    Bool,
    /// `char` without a sign, which can be a character, a text or a number.
    Char,
    /// A whole number with this many bits. The one with 64 is `long long`.
    Int {
        bits: u32,
        is_signed: bool,
    },
    /// `long` and `unsigned long`, whose size isn't the same everywhere. The bits are those of this target.
    Long {
        bits: u32,
        is_signed: bool,
    },
    /// `float` or `double`.
    Float {
        bits: u32,
    },
    Pointer(Box<Ty<'a>>),
    /// With its length, if that is known.
    Array(Box<Ty<'a>>, Option<i128>),
    Func(Box<Sig<'a>>),
    /// A struct or union, as an index of [`Header::records`].
    Record(usize),
    /// As an index of [`Header::enums`].
    Enum(usize),
    /// A name from a `typedef`, of [`Header::typedefs`].
    Named(&'a str),
    /// Something that Mosaic has nothing for: `long double`, `float _Complex`, a vector, `__builtin_va_list`.
    Other(&'a str),
}

impl<'a> Kind<'a> {
    pub(super) const fn plain(self) -> Ty<'a> {
        Ty {
            kind: self,
            is_const: false,
            is_volatile: false,
        }
    }
}

/// The type of a function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Sig<'a> {
    pub params: Vec<Param<'a>>,
    pub result: Ty<'a>,
    /// `...`
    pub is_variadic: bool,
    /// `()`, which says nothing about the parameters in C before 2023.
    pub is_unsaid: bool,
}

/// A parameter. Without a name, `name` is empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Param<'a> {
    pub name: &'a str,
    pub ty: Ty<'a>,
    /// Whether it can be `NULL`, if `_Nullable` or `_Nonnull` says it.
    pub can_be_null: Option<bool>,
}

/// `struct tag { … }`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Record<'a> {
    /// Empty without one.
    pub tag: &'a str,
    pub is_union: bool,
    /// `None` if the header doesn't say what is in it.
    pub fields: Option<Vec<Field<'a>>>,
    /// Whether there is something in it that this reader doesn't understand, so that a field is missing.
    pub is_broken: bool,
    pub at: At,
}

/// A field of a struct.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Field<'a> {
    pub name: &'a str,
    pub ty: Ty<'a>,
    /// `: 3`
    pub is_bits: bool,
    pub from: At,
    pub to: At,
}

/// `enum tag { … }`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Enum<'a> {
    /// Empty without one.
    pub tag: &'a str,
    /// `enum tag : uint8_t`
    pub base: Option<Ty<'a>>,
    pub constants: Vec<Constant<'a>>,
    pub at: At,
}

/// A constant of an enum.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Constant<'a> {
    pub name: &'a str,
    /// `None` if the value is something that this reader can't compute.
    pub value: Option<i128>,
    pub is_deprecated: bool,
    pub at: At,
}

/// What attributes say about a function.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Attributes<'a> {
    /// `const`: the result depends on the arguments only, and nothing is read or written.
    pub is_const: bool,
    /// `deprecated`, or `unavailable`.
    pub is_deprecated: bool,
    /// `nonnull(1, 2)`: these parameters can't be `NULL`. An empty list is for all of them.
    pub nonnull: Option<Vec<u32>>,
    /// `format(printf, 1, 2)`: the parameter with a pattern, from 1.
    pub format: Option<u32>,
    /// `access(write_only, 1, 2)`: what is done with the memory behind a parameter, and which one has its size.
    pub access: Vec<(Access, u32, Option<u32>)>,
    /// `malloc(close, 1)`: the function that ends what this one gives.
    pub ended_by: Option<&'a str>,
}

/// What a function does with the memory behind a pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Access {
    /// Neither reads nor writes it, or only reads it.
    Read,
    Write,
    ReadWrite,
}

/// A function that a header declares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Func<'a> {
    pub name: &'a str,
    pub sig: Sig<'a>,
    pub said: Attributes<'a>,
    /// Its first and its last line.
    pub from: At,
    pub to: At,
}

/// `extern const char version[];`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Variable<'a> {
    pub name: &'a str,
    pub ty: Ty<'a>,
    pub from: At,
    pub to: At,
}

/// Something that couldn't be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Unread<'a> {
    /// What it probably declares.
    pub name: &'a str,
    pub is_typedef: bool,
    /// A word that stands where a type has to be, and that no declaration before it makes one.
    pub no_type: Option<&'a str>,
    pub at: At,
}

/// What depends on the system that the header is read for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Sizes {
    /// The bits of `long`.
    pub long: u32,
    /// The bits of an address.
    pub pointer: u32,
    /// Whether `int64_t` is `long`, as on Linux, and not `long long`, as on macOS and Windows.
    pub is_int64_long: bool,
    /// Whether `char` has no sign, as on Linux for ARM.
    pub is_char_unsigned: bool,
}

/// Everything that a header and the ones that it includes declare.
#[derive(Clone, Debug)]
pub(super) struct Header<'a> {
    /// The functions, each once, in order.
    pub funcs: Vec<Func<'a>>,
    pub records: Vec<Record<'a>>,
    pub enums: Vec<Enum<'a>>,
    /// The names of types, and where each stands.
    pub typedefs: BTreeMap<&'a str, (Ty<'a>, At)>,
    pub variables: Vec<Variable<'a>>,
    pub macros: Vec<Macro<'a>>,
    /// The paths of the files.
    pub files: Vec<String>,
    /// Values of all constants of enums.
    pub values: HashMap<&'a str, i128>,
    pub sizes: Sizes,
    /// What couldn't be read.
    pub unread: Vec<Unread<'a>>,
    /// Words in declarations and structs that should be types, and aren't.
    pub no_types: Vec<(&'a str, At)>,
}

/// A type without names from `typedef` around it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bare<'t, 'a> {
    pub kind: &'t Kind<'a>,
    /// Whether it, or one of the names on the way, is `const`.
    pub is_const: bool,
}

impl<'a> Header<'a> {
    /// A type without names from `typedef` around it.
    pub(super) fn bare<'t>(&'t self, ty: &'t Ty<'a>) -> Bare<'t, 'a> {
        let mut is_const = ty.is_const;
        let mut kind = &ty.kind;
        while let Kind::Named(name) = kind {
            let Some((of, _)) = self.typedefs.get(name) else {
                break;
            };
            kind = &of.kind;
            is_const |= of.is_const;
        }
        Bare { kind, is_const }
    }

    /// What a pointer or an array points to, with its name.
    pub(super) fn inner<'t>(&'t self, ty: &'t Ty<'a>) -> Option<&'t Ty<'a>> {
        match self.bare(ty).kind {
            Kind::Pointer(of) | Kind::Array(of, _) => Some(of),
            _ => None,
        }
    }

    /// Whether two types are the same for C, whatever names they have. `const` and `volatile` don't count, neither do the
    /// names of parameters.
    pub(super) fn is_same(&self, a: &Ty<'a>, b: &Ty<'a>) -> bool {
        match (self.bare(a).kind, self.bare(b).kind) {
            (Kind::Pointer(a), Kind::Pointer(b)) => self.is_same(a, b),
            (Kind::Array(a, n), Kind::Array(b, m)) => n == m && self.is_same(a, b),
            (Kind::Func(a), Kind::Func(b)) => {
                a.is_variadic == b.is_variadic
                    && a.params.len() == b.params.len()
                    && self.is_same(&a.result, &b.result)
                    && (a.params.iter().zip(&b.params)).all(|(a, b)| self.is_same(&a.ty, &b.ty))
            }
            (a, b) => a == b,
        }
    }
}
