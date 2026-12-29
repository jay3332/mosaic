//! What functions and expressions are compiled to: instructions for a machine with registers.
//!
//! Each call has a window of registers in two files. **Numbers** are 64 bits wide and hold what needs no counting of owners: `bool`,
//! integers, floats, dimensions, `char`, `Color`, and enums without any payload. **Values** hold everything else as a [`Value`]. The
//! compiler knows the type of every register, so numbers carry none.
//!
//! The parameters are the first registers of their file, then come the captured values and the other locals, then what is needed for
//! a moment. A call puts the arguments where the window of the called function begins, and finds the result in the first register there.

mod chunk;

use mosaic_ir::{BinaryOp, BlockId, CellId, FuncId, IntTy, ServiceId, TyId};

use crate::Value;

pub(crate) use chunk::{
    Among, Asking, Chunk, Expect, Giving, Library, Path, Register, Render, Size, Step, Text,
};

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

    /// Writes a number over a value. A place has one type, so what is there is a number of the same kind, unless it was taken out.
    #[inline]
    pub(crate) fn write(self, bits: u64, place: &mut Value) {
        debug_assert!(
            matches!(place, Value::Void)
                || std::mem::discriminant(place) == std::mem::discriminant(&self.value(bits)),
            "{} instead of a number of the same kind",
            place.kind()
        );
        if is_wide(place) {
            match place {
                Value::Int(old) => return *old = bits as i64,
                Value::UInt64(old) => return *old = bits,
                Value::Float(old) => return *old = f64::from_bits(bits),
                _ => {}
            }
        }
        match place {
            Value::Bool(old) => *old = bits != 0,
            other => self.write_other(bits, other),
        }
    }

    #[inline(never)]
    fn write_other(self, bits: u64, place: &mut Value) {
        place.put(self.value(bits));
    }
}

/// The bits of a value that fits in a number register.
#[inline]
#[track_caller]
pub(crate) fn bits(value: &Value) -> u64 {
    // Asked for on its own, this is one test instead of three.
    if is_wide(value) {
        match value {
            Value::Int(v) => return *v as u64,
            Value::UInt64(v) => return *v,
            Value::Float(v) => return v.to_bits(),
            _ => {}
        }
    }
    match value {
        Value::Bool(v) => u64::from(*v),
        other => other_bits(other),
    }
}

/// Whether a value is a number with 64 bits.
#[inline]
fn is_wide(value: &Value) -> bool {
    matches!(value, Value::Int(_) | Value::UInt64(_) | Value::Float(_))
}

/// The same for what is rare.
#[inline(never)]
#[track_caller]
fn other_bits(value: &Value) -> u64 {
    match value {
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
    Int {
        d: N,
        k: i32,
    },
    /// One of [`Chunk::numbers`].
    Num {
        d: N,
        k: u32,
    },
    /// So many of [`Chunk::numbers`]: what a loop needs again and again.
    Nums {
        d: N,
        n: u16,
        k: u32,
    },
    /// One of [`Chunk::values`].
    Val {
        d: V,
        k: u32,
    },
    CopyN {
        d: N,
        s: N,
    },
    Copy {
        d: V,
        s: V,
    },
    /// Leaves `s` empty.
    Move {
        d: V,
        s: V,
    },
    Drop {
        s: V,
    },
    Box {
        d: V,
        s: N,
        class: Class,
    },
    Unbox {
        d: N,
        s: V,
    },

    // `int`
    Add {
        d: N,
        a: N,
        b: N,
    },
    Sub {
        d: N,
        a: N,
        b: N,
    },
    Mul {
        d: N,
        a: N,
        b: N,
    },
    AddK {
        d: N,
        a: N,
        k: i32,
    },
    MulK {
        d: N,
        a: N,
        k: i32,
    },
    /// Also for smaller integers and `int64`, except when the result can be out of range: see [`IntTy`] in the compiler.
    Div {
        d: N,
        a: N,
        b: N,
    },
    Rem {
        d: N,
        a: N,
        b: N,
    },
    Shl {
        d: N,
        a: N,
        b: N,
    },
    Shr {
        d: N,
        a: N,
        b: N,
    },
    // `int64`
    Add64 {
        d: N,
        a: N,
        b: N,
    },
    Sub64 {
        d: N,
        a: N,
        b: N,
    },
    Mul64 {
        d: N,
        a: N,
        b: N,
    },
    // Every integer.
    And {
        d: N,
        a: N,
        b: N,
    },
    Or {
        d: N,
        a: N,
        b: N,
    },
    Xor {
        d: N,
        a: N,
        b: N,
    },
    Integer {
        op: BinaryOp,
        ty: IntTy,
        d: N,
        a: N,
        b: N,
    },
    Neg {
        ty: IntTy,
        d: N,
        s: N,
    },
    NotBits {
        ty: IntTy,
        d: N,
        s: N,
    },
    // `wrapping_add` and the like.
    WrapAdd {
        d: N,
        a: N,
        b: N,
    },
    WrapSub {
        d: N,
        a: N,
        b: N,
    },
    WrapMul {
        d: N,
        a: N,
        b: N,
    },
    /// Another operation on two `ByteSize`s.
    Bytes {
        op: BinaryOp,
        d: N,
        a: N,
        b: N,
    },
    /// `ByteSize` times or divided by a `float`.
    BytesScale {
        op: BinaryOp,
        d: N,
        a: N,
        b: N,
    },
    BytesRatio {
        d: N,
        a: N,
        b: N,
    },

    // Floats
    AddF {
        d: N,
        a: N,
        b: N,
    },
    SubF {
        d: N,
        a: N,
        b: N,
    },
    MulF {
        d: N,
        a: N,
        b: N,
    },
    DivF {
        d: N,
        a: N,
        b: N,
    },
    RemF {
        d: N,
        a: N,
        b: N,
    },
    /// `a + b * c`, where both results are rounded.
    AddMulF {
        d: N,
        a: N,
        b: N,
        c: N,
    },
    /// `a - b * c`
    SubMulF {
        d: N,
        a: N,
        b: N,
        c: N,
    },
    /// `b * c - a`
    MulSubF {
        d: N,
        a: N,
        b: N,
        c: N,
    },
    NegF {
        d: N,
        s: N,
    },
    /// Rounds to a `float32`.
    Narrow {
        d: N,
        s: N,
    },
    /// An integer as `float`, or as `float32`.
    FromInt {
        d: N,
        s: N,
        narrow: bool,
    },
    FromUInt64 {
        d: N,
        s: N,
        narrow: bool,
    },

    // Tests
    Not {
        d: N,
        s: N,
    },
    Lt {
        d: N,
        a: N,
        b: N,
    },
    Le {
        d: N,
        a: N,
        b: N,
    },
    LtU {
        d: N,
        a: N,
        b: N,
    },
    LeU {
        d: N,
        a: N,
        b: N,
    },
    LtF {
        d: N,
        a: N,
        b: N,
    },
    LeF {
        d: N,
        a: N,
        b: N,
    },
    Eq {
        d: N,
        a: N,
        b: N,
    },
    Ne {
        d: N,
        a: N,
        b: N,
    },
    EqF {
        d: N,
        a: N,
        b: N,
    },
    NeF {
        d: N,
        a: N,
        b: N,
    },
    EqV {
        d: N,
        a: V,
        b: V,
        /// What shares its memory is equal, for this type.
        by_memory: bool,
    },
    /// Texts and tuples.
    Compare {
        op: BinaryOp,
        d: N,
        a: V,
        b: V,
    },

    // Jumps
    Jump {
        to: Pc,
    },
    /// Back to the start of a loop.
    Again {
        to: Pc,
    },
    If {
        s: N,
        to: Pc,
    },
    IfNot {
        s: N,
        to: Pc,
    },
    IfLt {
        a: N,
        b: N,
        to: Pc,
    },
    IfLe {
        a: N,
        b: N,
        to: Pc,
    },
    IfEq {
        a: N,
        b: N,
        to: Pc,
    },
    IfNe {
        a: N,
        b: N,
        to: Pc,
    },
    IfLtK {
        a: N,
        k: i32,
        to: Pc,
    },
    IfGeK {
        a: N,
        k: i32,
        to: Pc,
    },
    IfEqK {
        a: N,
        k: i32,
        to: Pc,
    },
    IfNeK {
        a: N,
        k: i32,
        to: Pc,
    },
    IfLtF {
        a: N,
        b: N,
        to: Pc,
    },
    IfLeF {
        a: N,
        b: N,
        to: Pc,
    },
    IfNotLtF {
        a: N,
        b: N,
        to: Pc,
    },
    IfNotLeF {
        a: N,
        b: N,
        to: Pc,
    },
    IfNone {
        s: V,
        to: Pc,
    },
    IfSome {
        s: V,
        to: Pc,
    },
    /// The case of an enum.
    IfCase {
        s: V,
        case: u32,
        to: Pc,
    },
    IfNotCase {
        s: V,
        case: u32,
        to: Pc,
    },
    /// Adds 1 to `i`, and jumps if it is less than `end`.
    LoopLt {
        i: N,
        end: N,
        to: Pc,
    },
    /// Jumps after adding 1 to `i` if it is less than `end`.
    LoopLe {
        i: N,
        end: N,
        to: Pc,
    },
    /// The same two for `uint64`.
    LoopLtU {
        i: N,
        end: N,
        to: Pc,
    },
    LoopLeU {
        i: N,
        end: N,
        to: Pc,
    },

    // Parts
    /// Of the values from `at` on, which are left empty.
    Struct {
        d: V,
        at: V,
        n: u16,
    },
    Enum {
        d: V,
        at: V,
        n: u16,
        case: u32,
    },
    /// Puts more values into a list.
    List {
        d: V,
        at: V,
        n: u16,
    },
    Extend {
        list: V,
        at: V,
        n: u16,
    },
    SetAdd {
        set: V,
        at: V,
        n: u16,
    },
    /// `n` pairs.
    MapAdd {
        map: V,
        at: V,
        n: u16,
    },
    Concat {
        d: V,
        at: V,
        n: u16,
    },
    Field {
        d: V,
        s: V,
        i: u32,
    },
    FieldN {
        d: N,
        s: V,
        i: u32,
    },
    Payload {
        d: V,
        s: V,
        i: u32,
    },
    PayloadN {
        d: N,
        s: V,
        i: u32,
    },
    /// `some(…)` for an optional of an optional.
    Some {
        d: V,
        s: V,
    },
    Unwrap {
        d: V,
        s: V,
    },
    ToText {
        d: V,
        s: N,
        how: Text,
    },
    TextView {
        d: V,
        s: V,
    },

    // Collections
    Count {
        d: N,
        s: V,
    },
    TextCount {
        d: N,
        s: V,
    },
    Item {
        d: V,
        list: V,
        i: N,
    },
    ItemN {
        d: N,
        list: V,
        i: N,
    },
    /// A field of an item.
    ItemField {
        d: V,
        list: V,
        i: N,
        field: u16,
    },
    ItemFieldN {
        d: N,
        list: V,
        i: N,
        field: u16,
    },
    Push {
        list: V,
        s: V,
    },
    /// Two of them at once.
    ItemFieldsN {
        d: N,
        e: N,
        list: V,
        i: N,
        fields: [u8; 2],
    },
    PushN {
        list: V,
        s: N,
        class: Class,
    },
    MapGet {
        d: V,
        map: V,
        key: V,
    },
    /// The next item, or `to` when there is none.
    NextItem {
        d: V,
        list: V,
        i: N,
        to: Pc,
    },
    NextItemN {
        d: N,
        list: V,
        i: N,
        to: Pc,
    },
    /// Key and value go to `d` and `d + 1`.
    NextEntry {
        d: V,
        map: V,
        i: N,
        to: Pc,
    },
    NextInSet {
        d: V,
        set: V,
        i: N,
        to: Pc,
    },
    NextChar {
        d: N,
        text: V,
        i: N,
        to: Pc,
    },

    // Places
    SetField {
        target: V,
        i: u32,
        s: V,
    },
    SetFieldN {
        target: V,
        i: u32,
        s: N,
        class: Class,
    },
    SetItem {
        list: V,
        i: N,
        s: V,
    },
    SetItemN {
        list: V,
        i: N,
        s: N,
        class: Class,
    },
    SetItemField {
        list: V,
        i: N,
        field: u16,
        s: V,
    },
    SetItemFieldN {
        list: V,
        i: N,
        field: u16,
        s: N,
        class: Class,
    },
    /// Two of them at once.
    SetItemFieldsN {
        list: V,
        i: N,
        fields: [u8; 2],
        s: N,
        t: N,
        class: Class,
    },
    /// Along one of [`Chunk::paths`].
    GetPath {
        d: V,
        s: V,
        path: u32,
    },
    GetPathN {
        d: N,
        s: V,
        path: u32,
    },
    SetPath {
        target: V,
        s: V,
        path: u32,
    },
    SetPathN {
        target: V,
        s: N,
        class: Class,
        path: u32,
    },
    /// Leaves something empty where the value was.
    TakePath {
        d: V,
        target: V,
        path: u32,
    },

    // Cells, so many blocks further out
    Cell {
        d: V,
        hops: u8,
        i: u16,
    },
    CellN {
        d: N,
        hops: u8,
        i: u16,
    },
    SetCell {
        hops: u8,
        i: u16,
        s: V,
    },
    SetCellN {
        hops: u8,
        i: u16,
        s: N,
        class: Class,
    },
    /// Takes the value out for changing it.
    TakeCell {
        d: V,
        hops: u8,
        i: u16,
    },
    /// Any kind of cell.
    ReadCell {
        d: V,
        cell: CellId,
    },
    /// The value of a computed cell if it is up to date, and `none` otherwise.
    Known {
        d: V,
        cell: CellId,
    },
    /// Gives a name to something in a block that is about to be shown. Nothing depends on it yet.
    Bind {
        hops: u8,
        i: u16,
        s: V,
    },
    Reload {
        cell: CellId,
    },
    Global {
        d: V,
        id: u32,
    },
    Token {
        d: V,
        id: u32,
    },
    ReadService {
        d: V,
        service: ServiceId,
        cell: u16,
    },

    // Calls. Arguments and results are at `n` and `v`.
    Call {
        func: FuncId,
        hops: u8,
        n: N,
        v: V,
    },
    CallAsync {
        func: FuncId,
        awaited: bool,
        n: N,
        v: V,
    },
    CallValue {
        f: V,
        n: N,
        v: V,
        awaited: bool,
    },
    CallService {
        service: u16,
        method: u16,
        n: N,
        v: V,
        awaited: bool,
    },
    /// Calls a function of the service instance in `f`.
    CallIn {
        f: V,
        func: FuncId,
        n: N,
        v: V,
        awaited: bool,
    },
    /// Reads a cell of the service instance in `s`.
    CellIn {
        d: V,
        s: V,
        cell: CellId,
    },
    /// Every argument is a value. The result goes behind what a mutating function changed.
    Library {
        k: u32,
        v: V,
        n: u16,
    },
    /// The same for a function that waits.
    LibraryLater {
        k: u32,
        v: V,
        n: u16,
    },
    Foreign {
        func: FuncId,
        v: V,
        n: u16,
    },
    MapAsync {
        v: V,
    },
    First {
        v: V,
    },
    Emit {
        event: u32,
        v: V,
        n: u16,
    },
    /// The function belongs to the block that is `hops` further out.
    Closure {
        d: V,
        func: FuncId,
        at: V,
        n: u16,
        hops: u8,
    },
    /// Starts a work in the background, with what it captures. Gives its task.
    Background {
        d: V,
        func: FuncId,
        at: V,
        n: u16,
        awaited: bool,
    },
    /// With a hint what the place around is: the number of blocks to go out. With `is_view` it is a view, otherwise a function that gives one.
    Block {
        d: V,
        block: BlockId,
        hops: u8,
        is_view: bool,
    },
    /// One of [`Chunk::uses`], with the values of its codes from `at` on.
    MakeView {
        d: V,
        k: u32,
        at: V,
    },
    MakeService {
        d: V,
        k: u32,
        at: V,
    },
    Render {
        d: V,
        k: u32,
        at: V,
    },
    /// Writes or reads JSON, as one of [`Chunk::json`] says.
    Json {
        d: V,
        s: V,
        k: u32,
    },
    /// Whether the condition of a refinement type is true for a value, for one that could stop the program.
    Holds {
        d: N,
        s: V,
        condition: FuncId,
    },

    // Leaving
    Ret,
    RetN {
        s: N,
    },
    RetV {
        s: V,
    },
    /// The end of a `mount` whose `defer`s wait at this place.
    Keep {
        cleanup: Pc,
    },
    /// The end of cleaning up.
    Cleaned,
    /// Waits for the tasks in the values from `at` on, and puts their results there.
    Await {
        at: V,
        n: u16,
    },
    Panic {
        s: V,
    },
    Expect {
        s: N,
        k: u32,
    },
    /// Looks at the conditions of the refinement types in a type, though the checker has proved them. Only with
    /// [`Options::checks_proofs`](crate::Options::checks_proofs).
    Proved {
        s: V,
        ty: TyId,
    },
    /// Can't happen in a program that was checked. One of [`Chunk::values`] says what it is.
    Broken {
        k: u32,
    },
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
