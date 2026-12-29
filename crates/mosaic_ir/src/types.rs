//! Types.

use std::collections::HashMap;

use mosaic_base::index::IndexVec;
use mosaic_base::{Span, Symbol};

use crate::{
    Code, CompId, EnumId, FuncId, GenericParam, GlobalId, OpaqueId, RefinedId, ServiceId, StructId,
    TraitId, TyId,
};

/// A type. Compare [`TyId`]s, not `Ty`s: equal types have equal ids within one [`TypeTable`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    /// Something already reported as wrong; compatible with everything.
    Error,
    /// Doesn't return.
    Never,
    /// No value.
    Void,
    /// `bool`
    Bool,
    /// `char`
    Char,
    /// `string`
    Str,
    /// `Color`
    Color,
    /// Integers.
    Int(IntTy),
    /// `float32`
    Float32,
    /// `float`
    Float,
    /// Dimensions.
    Dim(Dim),
    /// `View`: a piece of interface with the instance it belongs to.
    View,
    /// `ScenePart`: the same for a thing in space. `mono` makes a [`Ty::View`] of it, because only checks tell the two apart.
    ScenePart,
    /// `T?`
    Optional(TyId),
    /// `(A, B)`
    Tuple(Vec<TyId>),
    /// `List<T>`
    List(TyId),
    /// `Map<K, V>`
    Map(TyId, TyId),
    /// `Set<T>`
    Set(TyId),
    /// A struct with its type arguments. No arguments after `mono`.
    Struct(StructId, Vec<TyId>),
    /// An enum with its type arguments. No arguments after `mono`.
    Enum(EnumId, Vec<TyId>),
    /// A refinement type.
    Refined(RefinedId),
    /// `(A) -> B`
    Func {
        /// `async`
        is_async: bool,
        /// Parameters.
        params: Vec<TyId>,
        /// Result.
        ret: TyId,
    },
    /// The result of `spawn`, or of calling an async function.
    Task(TyId),
    /// Something only its own functions can look into: extern handles, `image`, `Canvas`, …
    Opaque(OpaqueId),
    /// An instance implementing a service, as made by `FakePayments()`.
    Service(ServiceId, CompId),
    /// The result of `render`, which the library reads as a `TestView`.
    Rendered(CompId),
    /// A view inside a spec.
    ViewRef,
    /// A state of a component inside a spec.
    StateRef(CompId),
    /// A transition of a component inside a spec.
    TransitionRef(CompId),
    /// A type parameter of the function or type being checked, by position.
    Param(u32, Symbol),
    /// `Self` in a trait.
    SelfTy,
    /// Not known yet. Only while checking a body.
    Infer(u32),
}

impl Ty {
    /// Whether its values are views, of whichever [`ViewKind`](crate::ViewKind).
    pub const fn is_view(&self) -> bool {
        matches!(self, Self::View | Self::ScenePart)
    }
}

/// Integer types.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[allow(missing_docs)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
}

impl IntTy {
    /// Least and greatest value.
    pub const fn range(self) -> (i128, i128) {
        match self {
            Self::I8 => (i8::MIN as i128, i8::MAX as i128),
            Self::I16 => (i16::MIN as i128, i16::MAX as i128),
            Self::I32 => (i32::MIN as i128, i32::MAX as i128),
            Self::I64 => (i64::MIN as i128, i64::MAX as i128),
            Self::U8 => (0, u8::MAX as i128),
            Self::U16 => (0, u16::MAX as i128),
            Self::U32 => (0, u32::MAX as i128),
            Self::U64 => (0, u64::MAX as i128),
        }
    }
    /// Size in bits.
    pub const fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
        }
    }
    /// Can be negative.
    pub const fn signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64)
    }
    /// The name in source.
    pub const fn name(self) -> &'static str {
        match self {
            Self::I8 => "int8",
            Self::I16 => "int16",
            Self::I32 => "int",
            Self::I64 => "int64",
            Self::U8 => "uint8",
            Self::U16 => "uint16",
            Self::U32 => "uint32",
            Self::U64 => "uint64",
        }
    }
}

/// Dimensions. All are represented as `f64`, except [`Dim::Bytes`], which is an `i64` count.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Dim {
    /// Length.
    Px,
    /// Share of free space.
    Fr,
    /// Angle.
    Deg,
    /// Time, in milliseconds.
    Duration,
    /// `50%` is 0.5.
    Ratio,
    /// Memory.
    Bytes,
}

impl Dim {
    /// The name in source.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Fr => "fr",
            Self::Deg => "deg",
            Self::Duration => "Duration",
            Self::Ratio => "Ratio",
            Self::Bytes => "ByteSize",
        }
    }
}

/// Interned types.
#[derive(Clone, Debug)]
pub struct TypeTable {
    list: IndexVec<TyId, Ty>,
    ids: HashMap<Ty, TyId>,
}

macro_rules! common_types {
    ($($(#[$meta:meta])* $name:ident = $index:literal, $ty:expr;)*) => {
        impl TypeTable {
            $($(#[$meta])* pub const $name: TyId = TyId($index);)*
        }
        impl Default for TypeTable {
            fn default() -> Self {
                let mut table = Self { list: IndexVec::new(), ids: HashMap::new() };
                $(let id = table.intern($ty); assert_eq!(id, Self::$name);)*
                table
            }
        }
    };
}

common_types! {
    /// [`Ty::Error`]
    ERROR = 0, Ty::Error;
    /// [`Ty::Never`]
    NEVER = 1, Ty::Never;
    /// [`Ty::Void`]
    VOID = 2, Ty::Void;
    /// [`Ty::Bool`]
    BOOL = 3, Ty::Bool;
    /// [`Ty::Char`]
    CHAR = 4, Ty::Char;
    /// [`Ty::Str`]
    STR = 5, Ty::Str;
    /// [`Ty::Color`]
    COLOR = 6, Ty::Color;
    /// `int`
    INT = 7, Ty::Int(IntTy::I32);
    /// `int64`
    INT64 = 8, Ty::Int(IntTy::I64);
    /// [`Ty::Float`]
    FLOAT = 9, Ty::Float;
    /// [`Ty::Float32`]
    FLOAT32 = 10, Ty::Float32;
    /// [`Dim::Px`]
    PX = 11, Ty::Dim(Dim::Px);
    /// [`Dim::Fr`]
    FR = 12, Ty::Dim(Dim::Fr);
    /// [`Dim::Deg`]
    DEG = 13, Ty::Dim(Dim::Deg);
    /// [`Dim::Duration`]
    DURATION = 14, Ty::Dim(Dim::Duration);
    /// [`Dim::Ratio`]
    RATIO = 15, Ty::Dim(Dim::Ratio);
    /// [`Dim::Bytes`]
    BYTES = 16, Ty::Dim(Dim::Bytes);
    /// [`Ty::View`]
    VIEW = 17, Ty::View;
    /// [`Ty::ViewRef`]
    VIEW_REF = 18, Ty::ViewRef;
    /// `uint8`
    UINT8 = 19, Ty::Int(IntTy::U8);
    /// [`Ty::ScenePart`]
    SCENE_PART = 20, Ty::ScenePart;
}

impl TypeTable {
    /// The id of `ty`.
    pub fn intern(&mut self, ty: Ty) -> TyId {
        if let Some(id) = self.ids.get(&ty) {
            return *id;
        }
        let id = self.list.push(ty.clone());
        self.ids.insert(ty, id);
        id
    }
    /// The type with this id.
    pub fn get(&self, id: TyId) -> &Ty {
        &self.list[id]
    }
    /// The type inside of an optional, or the type itself.
    pub fn without_optional(&self, id: TyId) -> TyId {
        match self.get(id) {
            Ty::Optional(inner) => *inner,
            _ => id,
        }
    }
    /// Number of types.
    pub fn len(&self) -> usize {
        self.list.len()
    }
    /// Never true; there are always built-in types.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    /// Every type with its id.
    pub fn iter(&self) -> impl Iterator<Item = (TyId, &Ty)> {
        self.list.iter_enumerated()
    }
}

/// A struct declaration.
#[derive(Clone, Debug)]
pub struct Struct {
    /// Its name. After `mono`, includes the type arguments: `Pair<int, string>`.
    pub name: Symbol,
    /// Type parameters.
    pub generics: Vec<GenericParam>,
    /// Fields in order.
    pub fields: Vec<Field>,
    /// Where it is declared.
    pub span: Span,
}

/// A struct field.
#[derive(Clone, Debug)]
pub struct Field {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// Used when a construction leaves it out. Constructions in the IR always have every field.
    pub default: Option<Code>,
    /// Whether there is a default that isn't written as `none`. `mono` sets it, because it leaves out the defaults themselves where nothing
    /// is read from JSON.
    pub has_other_default: bool,
    /// Only the module of the struct can see it, so a value that is shown to people leaves it out.
    pub is_private: bool,
}

/// An enum declaration.
#[derive(Clone, Debug)]
pub struct Enum {
    /// Its name. After `mono`, includes the type arguments.
    pub name: Symbol,
    /// Type parameters.
    pub generics: Vec<GenericParam>,
    /// Cases in order.
    pub cases: Vec<Case>,
    /// The number of each case and their type, if they have some: `enum Kind: uint8 { case hello = 1 }`.
    pub numbers: Option<(IntTy, Vec<i128>)>,
    /// What it is in C, if it is declared in an `extern` block.
    pub foreign: Option<ForeignEnum>,
    /// Where it is declared.
    pub span: Span,
}

/// An enum of a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignEnum {
    /// Its type in C.
    pub ty: String,
    /// The names of the cases there, which can be macros.
    pub names: Vec<String>,
}

/// An enum case.
#[derive(Clone, Debug)]
pub struct Case {
    /// Its name.
    pub name: Symbol,
    /// Payload parts, with names where written.
    pub payload: Vec<(Option<Symbol>, TyId)>,
    /// What a part has that JSON leaves out: empty, or one for each part. Values in the IR always have every part.
    pub defaults: Vec<Option<Code>>,
}

impl Case {
    /// What a part has that JSON leaves out.
    pub fn default_of(&self, part: usize) -> Option<&Code> {
        self.defaults.get(part)?.as_ref()
    }
}

/// A refinement type.
#[derive(Clone, Debug)]
pub struct Refined {
    /// Its name.
    pub name: Symbol,
    /// The type it narrows.
    pub base: TyId,
    /// Condition: a pure function from the base type to `bool`.
    pub condition: FuncId,
    /// For `T[4]`, how many items there are. The condition says the same.
    pub count: Option<u32>,
    /// Where it is declared.
    pub span: Span,
}

/// An opaque type.
#[derive(Clone, Debug)]
pub struct Opaque {
    /// Its name.
    pub name: Symbol,
    /// Foreign spelling, such as `sqlite3*`.
    pub foreign: Option<String>,
    /// Frees a value that is no longer used.
    pub close: Option<FuncId>,
    /// Makes a call that has it, or one that needs it, end soon. It is called from another thread while that call runs, when nobody waits for it
    /// any more, and never by the program itself.
    pub cancel: Option<FuncId>,
}

/// A trait declaration.
#[derive(Clone, Debug)]
pub struct Trait {
    /// Its name.
    pub name: Symbol,
    /// Type parameters, besides `Self`.
    pub generics: Vec<GenericParam>,
    /// Functions. Those with a body are defaults. The first parameter is `self`.
    pub methods: Vec<FuncId>,
    /// Where it is declared.
    pub span: Span,
}

/// `extend T: Trait`
#[derive(Clone, Debug)]
pub struct Impl {
    /// The trait.
    pub of: TraitId,
    /// The trait's type arguments.
    pub args: Vec<TyId>,
    /// Type parameters of the implementation.
    pub generics: Vec<GenericParam>,
    /// The implementing type.
    pub ty: TyId,
    /// The function for each [`Trait::methods`] entry, taking the implementation's type parameters.
    pub methods: Vec<FuncId>,
}

/// Named constants reached through a type, as in `Point.zero`. Kept for tools.
#[derive(Clone, Debug)]
pub struct AssociatedConst {
    /// The type.
    pub ty: TyId,
    /// The name.
    pub name: Symbol,
    /// The value.
    pub global: GlobalId,
}
