//! What functions and expressions are compiled to: instructions for a machine with registers.
//!
//! Each call has a window of registers in two files. **Numbers** are 64 bits wide and hold what needs no counting of owners: `bool`,
//! integers, floats, dimensions, `char`, `Color`, and enums without any payload. **Values** hold everything else as a [`Value`]. The
//! compiler knows the type of every register, so numbers carry none.
//!
//! The parameters are the first registers of their file, then come the captured values and the other locals, then what is needed for
//! a moment. A call puts the arguments where the window of the called function begins, and finds the result in the first register there.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_ir::{BinaryOp, BlockId, CellId, CompId, ContextId, FuncId, IntTy, JsonOp, ServiceId, TyId};

use crate::Value;
use crate::intrinsics::Intrinsic;
use crate::plan::UsePlan;

/// A register with a number.
pub(crate) type N = u16;
/// A register with a value.
pub(crate) type V = u16;

/// How a type is kept in registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Repr {
    /// `void` and `never` need no register.
    #[default]
    Void,
    Number(Class),
    Value,
}

impl Repr {
    pub(crate) const fn is_number(self) -> bool {
        matches!(self, Self::Number(_))
    }
}

/// What the bits of a number mean, for making a [`Value`] of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Class {
    Bool,
    /// Integers with up to 64 bits and a sign, and `ByteSize`: an `i64`.
    Int,
    UInt64,
    /// All floats: an `f64`.
    Float,
    Char,
    Color,
    /// An enum without payloads.
    Case,
}

impl Class {
    #[inline]
    pub(crate) fn value(self, bits: u64) -> Value {
        match self {
            Self::Bool => Value::Bool(bits != 0),
            Self::Int => Value::Int(bits as i64),
            Self::UInt64 => Value::UInt64(bits),
            Self::Float => Value::Float(f64::from_bits(bits)),
            Self::Char => Value::Char(char::from_u32(bits as u32).unwrap_or('\u{fffd}')),
            Self::Color => Value::Color(bits as u32),
            Self::Case => Value::Enum(bits as u32, crate::Fields::default()),
        }
    }
}

/// The bits of a value that fits in a number register.
#[inline]
#[track_caller]
pub(crate) fn bits(value: &Value) -> u64 {
    match value {
        Value::Bool(v) => u64::from(*v),
        Value::Int(v) => *v as u64,
        Value::UInt64(v) => *v,
        Value::Float(v) => v.to_bits(),
        Value::Char(v) => u64::from(u32::from(*v)),
        Value::Color(v) => u64::from(*v),
        Value::Enum(case, _) => u64::from(*case),
        other => panic!("{} instead of a number", other.kind()),
    }
}

/// A place in the instructions.
pub(crate) type Pc = u32;

/// An instruction. `d` is where the result goes, `s`, `a` and `b` where things come from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    // Constants and moving.
    /// A small number.
    Int { d: N, k: i32 },
    /// One of [`Chunk::numbers`].
    Num { d: N, k: u32 },
    /// One of [`Chunk::values`].
    Val { d: V, k: u32 },
    CopyN { d: N, s: N },
    Copy { d: V, s: V },
    /// Leaves `s` empty.
    Move { d: V, s: V },
    Drop { s: V },
    Box { d: V, s: N, class: Class },
    Unbox { d: N, s: V },

    // `int`
    Add { d: N, a: N, b: N },
    Sub { d: N, a: N, b: N },
    Mul { d: N, a: N, b: N },
    AddK { d: N, a: N, k: i32 },
    MulK { d: N, a: N, k: i32 },
    /// Also for smaller integers and `int64`, except when the result can be out of range: see [`IntTy`] in the compiler.
    Div { d: N, a: N, b: N },
    Rem { d: N, a: N, b: N },
    Shl { d: N, a: N, b: N },
    Shr { d: N, a: N, b: N },
    // `int64`
    Add64 { d: N, a: N, b: N },
    Sub64 { d: N, a: N, b: N },
    Mul64 { d: N, a: N, b: N },
    // Every integer.
    And { d: N, a: N, b: N },
    Or { d: N, a: N, b: N },
    Xor { d: N, a: N, b: N },
    IntOp { op: BinaryOp, ty: IntTy, d: N, a: N, b: N },
    Neg { ty: IntTy, d: N, s: N },
    NotBits { ty: IntTy, d: N, s: N },
    // `wrapping_add` and the like.
    WrapAdd { d: N, a: N, b: N },
    WrapSub { d: N, a: N, b: N },
    WrapMul { d: N, a: N, b: N },
    /// Another operation on two `ByteSize`s.
    Bytes { op: BinaryOp, d: N, a: N, b: N },
    /// `ByteSize` times or divided by a `float`.
    BytesScale { op: BinaryOp, d: N, a: N, b: N },
    BytesRatio { d: N, a: N, b: N },

    // Floats
    AddF { d: N, a: N, b: N },
    SubF { d: N, a: N, b: N },
    MulF { d: N, a: N, b: N },
    DivF { d: N, a: N, b: N },
    RemF { d: N, a: N, b: N },
    NegF { d: N, s: N },
    /// Rounds to a `float32`.
    Narrow { d: N, s: N },
    /// An integer as `float`, or as `float32`.
    FromInt { d: N, s: N, narrow: bool },
    FromUInt64 { d: N, s: N, narrow: bool },

    // Tests
    Not { d: N, s: N },
    Lt { d: N, a: N, b: N },
    Le { d: N, a: N, b: N },
    LtU { d: N, a: N, b: N },
    LeU { d: N, a: N, b: N },
    LtF { d: N, a: N, b: N },
    LeF { d: N, a: N, b: N },
    Eq { d: N, a: N, b: N },
    Ne { d: N, a: N, b: N },
    EqF { d: N, a: N, b: N },
    NeF { d: N, a: N, b: N },
    EqV { d: N, a: V, b: V },
    /// Texts and tuples.
    Compare { op: BinaryOp, d: N, a: V, b: V },

    // Jumps
    Jump { to: Pc },
    /// Back to the start of a loop.
    Again { to: Pc },
    If { s: N, to: Pc },
    IfNot { s: N, to: Pc },
    IfLt { a: N, b: N, to: Pc },
    IfLe { a: N, b: N, to: Pc },
    IfEq { a: N, b: N, to: Pc },
    IfNe { a: N, b: N, to: Pc },
    IfLtK { a: N, k: i32, to: Pc },
    IfGeK { a: N, k: i32, to: Pc },
    IfEqK { a: N, k: i32, to: Pc },
    IfNeK { a: N, k: i32, to: Pc },
    IfLtF { a: N, b: N, to: Pc },
    IfLeF { a: N, b: N, to: Pc },
    IfNotLtF { a: N, b: N, to: Pc },
    IfNotLeF { a: N, b: N, to: Pc },
    IfNone { s: V, to: Pc },
    IfSome { s: V, to: Pc },
    /// The case of an enum.
    IfCase { s: V, case: u32, to: Pc },
    IfNotCase { s: V, case: u32, to: Pc },
    /// Adds 1 to `i`, and jumps if it is less than `end`.
    LoopLt { i: N, end: N, to: Pc },
    /// Jumps after adding 1 to `i` if it is less than `end`.
    LoopLe { i: N, end: N, to: Pc },
    /// The same two for `uint64`.
    LoopLtU { i: N, end: N, to: Pc },
    LoopLeU { i: N, end: N, to: Pc },

    // Parts
    /// Of the values from `at` on, which are left empty.
    Struct { d: V, at: V, n: u16 },
    Enum { d: V, at: V, n: u16, case: u32 },
    /// Puts more values into a list.
    List { d: V, at: V, n: u16 },
    Extend { list: V, at: V, n: u16 },
    SetAdd { set: V, at: V, n: u16 },
    /// `n` pairs.
    MapAdd { map: V, at: V, n: u16 },
    Concat { d: V, at: V, n: u16 },
    Field { d: V, s: V, i: u32 },
    FieldN { d: N, s: V, i: u32 },
    Payload { d: V, s: V, i: u32 },
    PayloadN { d: N, s: V, i: u32 },
    /// `some(…)` for an optional of an optional.
    Some { d: V, s: V },
    Unwrap { d: V, s: V },
    ToText { d: V, s: N, how: Text },
    TextView { d: V, s: V },

    // Collections
    Count { d: N, s: V },
    TextCount { d: N, s: V },
    Item { d: V, list: V, i: N },
    ItemN { d: N, list: V, i: N },
    Push { list: V, s: V },
    MapGet { d: V, map: V, key: V },
    /// The next item, or `to` when there is none.
    NextItem { d: V, list: V, i: N, to: Pc },
    NextItemN { d: N, list: V, i: N, to: Pc },
    /// Key and value go to `d` and `d + 1`.
    NextEntry { d: V, map: V, i: N, to: Pc },
    NextInSet { d: V, set: V, i: N, to: Pc },
    NextChar { d: N, text: V, i: N, to: Pc },

    // Places
    SetField { target: V, i: u32, s: V },
    SetItem { list: V, i: N, s: V },
    SetItemN { list: V, i: N, s: N, class: Class },
    /// Along one of [`Chunk::paths`].
    GetPath { d: V, s: V, path: u32 },
    SetPath { target: V, s: V, path: u32 },
    /// Leaves something empty where the value was.
    TakePath { d: V, target: V, path: u32 },

    // Cells, so many blocks further out
    Cell { d: V, hops: u8, i: u16 },
    CellN { d: N, hops: u8, i: u16 },
    SetCell { hops: u8, i: u16, s: V },
    SetCellN { hops: u8, i: u16, s: N, class: Class },
    /// Takes the value out for changing it.
    TakeCell { d: V, hops: u8, i: u16 },
    /// Any kind of cell.
    ReadCell { d: V, cell: CellId },
    /// Gives a name to something in a block that is about to be shown. Nothing depends on it yet.
    Bind { hops: u8, i: u16, s: V },
    Reload { cell: CellId },
    Global { d: V, id: u32 },
    Token { d: V, id: u32 },
    ReadService { d: V, service: ServiceId, cell: u16 },

    // Calls. Arguments and results are at `n` and `v`.
    Call { func: FuncId, hops: u8, n: N, v: V },
    CallAsync { func: FuncId, awaited: bool, n: N, v: V },
    CallValue { f: V, n: N, v: V, awaited: bool },
    CallService { service: u16, method: u16, n: N, v: V, awaited: bool },
    /// Calls a function of the service instance in `f`.
    CallIn { f: V, func: FuncId, n: N, v: V, awaited: bool },
    /// Reads a cell of the service instance in `s`.
    CellIn { d: V, s: V, cell: CellId },
    /// Every argument is a value. The result goes behind what a mutating function changed.
    Library { k: u32, v: V, n: u16 },
    /// The same for a function that waits.
    LibraryLater { k: u32, v: V, n: u16 },
    Foreign { func: FuncId, v: V, n: u16 },
    MapAsync { v: V },
    Emit { event: u32, v: V, n: u16 },
    /// The function belongs to the block that is `hops` further out.
    Closure { d: V, func: FuncId, at: V, n: u16, hops: u8 },
    /// With a hint what the place around is: the number of blocks to go out.
    Block { d: V, block: BlockId, hops: u8 },
    /// One of [`Chunk::uses`], with the values of its codes from `at` on.
    MakeView { d: V, k: u32, at: V },
    MakeService { d: V, k: u32, at: V },
    Render { d: V, k: u32, at: V },
    /// Writes or reads JSON, as one of [`Chunk::json`] says.
    Json { d: V, s: V, k: u32 },

    // Leaving
    Ret,
    RetN { s: N },
    RetV { s: V },
    /// The end of a `mount` whose `defer`s wait at this place.
    Keep { cleanup: Pc },
    /// The end of cleaning up.
    Cleaned,
    /// Waits for the tasks in the values from `at` on, and puts their results there.
    Await { at: V, n: u16 },
    Panic { s: V },
    Expect { s: N, k: u32 },
    /// Can't happen in a program that was checked. One of [`Chunk::values`] says what it is.
    Broken { k: u32 },
}

impl Op {
    /// Where it can jump to.
    pub(crate) fn target(&mut self) -> Option<&mut Pc> {
        match self {
            Self::Jump { to }
            | Self::Again { to }
            | Self::If { to, .. }
            | Self::IfNot { to, .. }
            | Self::IfLt { to, .. }
            | Self::IfLe { to, .. }
            | Self::IfEq { to, .. }
            | Self::IfNe { to, .. }
            | Self::IfLtK { to, .. }
            | Self::IfGeK { to, .. }
            | Self::IfEqK { to, .. }
            | Self::IfNeK { to, .. }
            | Self::IfLtF { to, .. }
            | Self::IfLeF { to, .. }
            | Self::IfNotLtF { to, .. }
            | Self::IfNotLeF { to, .. }
            | Self::IfNone { to, .. }
            | Self::IfSome { to, .. }
            | Self::IfCase { to, .. }
            | Self::IfNotCase { to, .. }
            | Self::LoopLt { to, .. }
            | Self::LoopLe { to, .. }
            | Self::LoopLtU { to, .. }
            | Self::LoopLeU { to, .. }
            | Self::NextItem { to, .. }
            | Self::NextItemN { to, .. }
            | Self::NextEntry { to, .. }
            | Self::NextInSet { to, .. }
            | Self::NextChar { to, .. }
            | Self::Keep { cleanup: to } => Some(to),
            _ => None,
        }
    }
}

/// How a number is written as text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Text {
    Bool,
    Int,
    UInt64,
    Float,
    Char,
    Color,
    Px,
    Fr,
    Deg,
    Duration,
    Ratio,
    Bytes,
}

/// A step to a part of a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Field(u32),
    Index(N),
    Key(V),
}

/// Compiled code.
#[derive(Default)]
pub(crate) struct Chunk {
    /// For people.
    pub name: String,
    pub ops: Vec<Op>,
    /// Where each instruction comes from.
    pub spans: Vec<Span>,
    pub numbers: Vec<u64>,
    pub values: Vec<Value>,
    pub paths: Vec<Vec<Step>>,
    pub library: Vec<Library>,
    pub expects: Vec<Expect>,
    /// Service instances that it makes: of which component, and which cells get the values.
    pub services: Vec<(CompId, Vec<CellId>)>,
    /// Components that it makes as views.
    pub uses: Vec<Rc<UsePlan>>,
    pub renders: Vec<Render>,
    /// What is written or read, and its type.
    pub json: Vec<(JsonOp, TyId)>,
    /// How many registers it uses.
    pub size: Size,
    /// Where the parameters go.
    pub params: Vec<Repr>,
    /// Where the captured values go: these registers.
    pub captures: Vec<Register>,
    pub result: Repr,
    /// Which register the result goes to. It is the second one if the first has the changed `self`.
    pub result_at: u16,
    /// The first parameter is changed and given back, in front of the result.
    pub inout: bool,
    pub is_async: bool,
    /// For each place at which it can wait inside of a `defer`: where to go on when it is cancelled. Sorted.
    pub cleanups: Vec<(Pc, Pc)>,
}

/// Numbers of registers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Size {
    pub numbers: u16,
    pub values: u16,
}

/// A register, or none for `void`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Register {
    None,
    N(N),
    V(V),
}

/// A library function that is called.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Library {
    pub func: FuncId,
    pub what: Intrinsic,
    pub mutating: bool,
}

/// What to tell when an `expect` fails.
#[derive(Clone, Debug)]
pub(crate) struct Expect {
    /// Both sides of a comparison, with their types, in registers that hold them.
    pub sides: Option<[(Register, TyId); 2]>,
}

/// `render C(…) with { … } at (w, h)`. Its values follow each other in this order.
#[derive(Clone, Debug)]
pub(crate) struct Render {
    pub comp: CompId,
    pub props: Vec<CellId>,
    /// Services that are replaced: by a new instance of a component with values for these cells, or by an instance that is there.
    pub services: Vec<(ServiceId, Option<(CompId, Vec<CellId>)>)>,
    pub contexts: Vec<ContextId>,
    /// Width and height are given.
    pub sized: bool,
}

impl Render {
    /// How many registers have its values.
    pub(crate) fn values(&self) -> u16 {
        let services: usize = self.services.iter().map(|(_, made)| made.as_ref().map_or(1, |(_, cells)| cells.len())).sum();
        (self.props.len() + services + self.contexts.len()) as u16 + if self.sized { 2 } else { 0 }
    }
}

impl Chunk {
    /// Where to go on when the call is cancelled while it waits at `pc`.
    pub(crate) fn cleanup(&self, pc: Pc) -> Option<Pc> {
        let at = self.cleanups.binary_search_by_key(&pc, |c| c.0).ok()?;
        Some(self.cleanups[at].1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small() {
        assert!(size_of::<Op>() <= 12, "{}", size_of::<Op>());
    }
}
