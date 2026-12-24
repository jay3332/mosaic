//! What a C header declares.

use std::collections::{BTreeMap, HashMap};

use super::lexer::{At, Macro};

/// A type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Ty {
    pub kind: Kind,
    /// `const`, for the type itself: in `const char *p`, `char` is.
    pub is_const: bool,
}

/// The kinds of types.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Void,
    Bool,
    /// `char` without a sign, which can be a character, a text or a number.
    Char,
    /// A whole number with this many bits.
    Int {
        bits: u32,
        is_signed: bool,
    },
    /// `long` and `unsigned long`, whose size isn't the same everywhere. The bits are those of this target.
    Long {
        bits: u32,
        is_signed: bool,
    },
    /// `float`, `double`, or `long double` with 128 bits.
    Float {
        bits: u32,
    },
    Pointer(Box<Ty>),
    Array(Box<Ty>, Option<i128>),
    Func(Box<Sig>),
    /// A struct or union, as an index of [`Header::records`].
    Record(usize),
    /// As an index of [`Header::enums`].
    Enum(usize),
    /// A name from a `typedef`, of [`Header::typedefs`].
    Named(String),
    /// Something that this reader doesn't know, such as a vector.
    Unknown(String),
}

impl Kind {
    pub(super) const fn plain(self) -> Ty {
        Ty {
            kind: self,
            is_const: false,
        }
    }
}

/// The type of a function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Sig {
    pub params: Vec<Param>,
    pub result: Ty,
    /// `...`
    pub is_variadic: bool,
}

/// A parameter. Without a name, `name` is empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Param {
    pub name: String,
    pub ty: Ty,
}

/// `struct tag { … }`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Record {
    /// Empty without one.
    pub tag: String,
    pub is_union: bool,
    /// `None` if the header doesn't say what is in it.
    pub fields: Option<Vec<Field>>,
}

/// A field of a struct.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Field {
    pub name: String,
    pub ty: Ty,
    /// `: 3`
    pub is_bits: bool,
    pub at: At,
}

/// `enum tag { … }`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Enum {
    /// Empty without one.
    pub tag: String,
    pub constants: Vec<Constant>,
}

/// A constant of an enum.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Constant {
    pub name: String,
    /// `None` if the value is something that this reader can't compute.
    pub value: Option<i128>,
    pub at: At,
}

/// A function that a header declares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Func {
    pub name: String,
    pub sig: Sig,
    /// `__attribute__((const))`: the result depends on the arguments only, and nothing is read or written.
    pub is_const: bool,
    /// Its first and its last line.
    pub from: At,
    pub to: At,
}

/// Everything that a header and the ones that it includes declare.
#[derive(Clone, Debug, Default)]
pub(super) struct Header<'a> {
    /// The functions, each once, in order.
    pub funcs: Vec<Func>,
    pub records: Vec<Record>,
    pub enums: Vec<Enum>,
    /// The names of types, and where each stands.
    pub typedefs: BTreeMap<String, (Ty, At)>,
    /// `extern int count;`
    pub variables: Vec<(String, Ty, At)>,
    pub macros: Vec<Macro<'a>>,
    /// The paths of the files.
    pub files: Vec<String>,
    /// Values of all constants of enums.
    pub values: HashMap<String, i128>,
    /// The bits of `long`.
    pub long: u32,
    /// Whether `int64_t` is `long`, as on Linux, and not `long long`, as on macOS and Windows.
    pub int64_is_long: bool,
    /// What couldn't be read, by its first line.
    pub unread: Vec<At>,
}

impl Header<'_> {
    /// A type without names from `typedef` around it. `const` of the names on the way counts.
    pub(super) fn resolve<'t>(&'t self, ty: &'t Ty) -> Ty {
        let mut is_const = ty.is_const;
        let mut ty = ty;
        while let Kind::Named(name) = &ty.kind {
            let Some((of, _)) = self.typedefs.get(name) else {
                break;
            };
            ty = of;
            is_const |= ty.is_const;
        }
        Ty {
            kind: ty.kind.clone(),
            is_const,
        }
    }
}
