//! The types of the low form. `docs/design/machine-code.md` says what they mean together.

use std::collections::HashMap;

use mosaic_base::{IndexVec, Symbol, define_index};
use mosaic_c::Target;
use mosaic_ir::{FuncId, IntTy};

use crate::core::Core;

define_index! {
    /// A [`Layout`].
    LayoutId;
    /// A piece of [`Data`].
    DataId;
    /// A function.
    FnId;
    /// A variable of a function.
    VarId;
}

/// Functions and data for one target.
pub struct Module {
    /// Where it will run.
    pub target: Target,
    /// Types in memory.
    pub layouts: IndexVec<LayoutId, Layout>,
    /// Bytes that are there from the start.
    pub data: IndexVec<DataId, Data>,
    /// Functions.
    pub funcs: IndexVec<FnId, Func>,
    /// Where the functions of the IR are. The others are made by the lowering, such as those that drop a type.
    pub of: HashMap<FuncId, FnId>,
}

/// Where the parts of a value are in memory.
#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// The name of the type.
    pub name: Symbol,
    /// Bytes.
    pub size: u32,
    /// The address can be divided by this.
    pub align: u32,
    /// Name, offset and type of each part. The parts of different cases of an enum lie over each other.
    pub parts: Vec<(Symbol, u32, Ty)>,
}

/// Bytes with addresses at some places in them.
#[derive(Clone, PartialEq, Debug)]
pub struct Data {
    /// No other data has it.
    pub name: Symbol,
    /// The address can be divided by this.
    pub align: u32,
    /// What is there at the start.
    pub bytes: Vec<u8>,
    /// Offsets, and whose address comes there. In increasing order.
    pub addresses: Vec<(u32, Name)>,
    /// The program writes to it.
    pub can_change: bool,
}

/// What a variable is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    /// In a register.
    Num(Num),
    /// The address of such a value, in a register.
    At(LayoutId),
    /// A piece of the stack for this many of them in a row, used by its address.
    In(LayoutId, u32),
}

/// What fits into a register. `bool` is an `I8` with 0 or 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Num {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Ptr,
}

impl Num {
    /// How many bytes it has. All targets have 64 bits.
    pub const fn size(self) -> u32 {
        match self {
            Self::I8 => 1,
            Self::I16 => 2,
            Self::I32 | Self::F32 => 4,
            Self::I64 | Self::F64 | Self::Ptr => 8,
        }
    }
    /// The number that an integer is stored as.
    pub const fn of(int: IntTy) -> Self {
        match int.bits() {
            8 => Self::I8,
            16 => Self::I16,
            32 => Self::I32,
            _ => Self::I64,
        }
    }
    /// A `float32` or `float`.
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
}

/// What a function takes and gives. A result that is no number is written to where the first parameter points.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Sign {
    /// Parameters.
    pub params: Vec<Pass>,
    /// The result.
    pub result: Option<Pass>,
}

/// One parameter or result.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Pass {
    /// Its type.
    pub num: Num,
    /// An integer below 32 bits becomes one of 32 bits by its sign.
    pub signed: bool,
    /// An owner goes along.
    pub owner: bool,
}

/// A function.
#[derive(Clone, PartialEq, Debug)]
pub struct Func {
    /// No other function has it, and it stays the same when something else changes.
    pub name: Symbol,
    /// Parameters and result.
    pub sign: Sign,
    /// The parameters come first.
    pub vars: IndexVec<VarId, Var>,
    /// Something outside of the module calls it.
    pub is_public: bool,
    /// What it does.
    pub body: Vec<Stmt>,
}

/// A variable.
#[derive(Clone, PartialEq, Debug)]
pub struct Var {
    /// Its name in the source.
    pub name: Option<Symbol>,
    /// What it is.
    pub ty: Ty,
    /// [`Ty::Num`]: it holds an owner of a block. [`Ty::At`] and [`Ty::In`]: the owners in that value are here. Either way they are given
    /// away or released on every path.
    pub owns: bool,
}

/// A statement.
#[derive(Clone, PartialEq, Debug)]
pub struct Stmt {
    /// The place in the source, as the core's `mos_at`.
    pub at: u32,
    /// What it does.
    pub kind: StmtKind,
}

/// The kinds of [`Stmt`].
#[derive(Clone, PartialEq, Debug)]
pub enum StmtKind {
    /// Gives a variable in a register its value.
    Set(VarId, Op),
    /// Writes a number to memory.
    Store(Num, Place, Arg),
    /// The bytes of a value, from one place to another. No owner changes.
    Copy {
        /// Where they go.
        to: Place,
        /// Where they are.
        from: Place,
        /// How many there are.
        of: LayoutId,
    },
    /// From here on, the variable has the owners of what it holds. Writes no code.
    Full(VarId),
    /// From here on, the variable has no owners. Writes no code.
    Empty(VarId),
    /// Calls a function that gives no number.
    Call(Call),
    /// Stops the program.
    Stop {
        /// If this is 1, or always.
        when: Option<Arg>,
        /// A function of the core that never returns.
        how: Call,
    },
    /// Ends an owner.
    Release {
        /// The variable that has it.
        block: VarId,
        /// It can be null, and then nothing happens.
        may_be_null: bool,
        /// Is called if it was the last owner. Here, the block is a plain argument.
        free: Call,
    },
    /// If the number is 1, the first statements, else the others.
    If(Arg, Vec<Stmt>, Vec<Stmt>),
    /// The statements behind the number that the argument is, or else the last ones.
    Switch(Arg, Num, Vec<(Vec<i64>, Vec<Stmt>)>, Vec<Stmt>),
    /// Runs until something leaves it.
    Loop {
        /// Each round.
        body: Vec<Stmt>,
        /// Runs after each round, also after `Continue`.
        next: Vec<Stmt>,
    },
    /// Statements of which `Leave` can skip the rest.
    Block(Vec<Stmt>),
    /// Leaves a loop or block: 0 is the innermost. `If` and `Switch` don't count.
    Leave(u32),
    /// Starts the next round of a loop, counted in the same way.
    Continue(u32),
    /// Leaves the function.
    Return(Option<Arg>),
}

/// What gives a number.
#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// The same number.
    Is(Arg),
    /// The address of a place.
    Address(Place),
    /// What is in memory. Into a variable that owns, the owner comes along, and the place has none any more.
    Load(Num, Place),
    /// Of floats.
    Unary(Unary, Num, Arg),
    /// Never stops: numbers wrap, and what divides was checked.
    Binary(Binary, Num, Arg, Arg),
    /// The exact result, or the program stops with `int.overflow`.
    Checked(Checked, IntTy, Arg, Arg),
    /// 1 or 0.
    Compare(Compare, Num, Arg, Arg),
    /// The second if the first is 1, else the third. Not for owners.
    Choose(Arg, Arg, Arg),
    /// From the first type to the second.
    Convert(Convert, Num, Num, Arg),
    /// One more owner of the same block.
    Keep {
        /// The block.
        block: Arg,
        /// It can be null, and then nothing happens.
        may_be_null: bool,
    },
    /// What a function gives.
    Call(Call),
    /// An address in the frame of this function, to compare with the end of the stack.
    Frame,
}

/// A call.
#[derive(Clone, PartialEq, Debug)]
pub struct Call {
    /// The function.
    pub to: Callee,
    /// One for each parameter.
    pub args: Vec<Arg>,
}

/// What is called.
#[derive(Clone, PartialEq, Debug)]
pub enum Callee {
    /// A function of this module.
    Func(FnId),
    /// A function of the core.
    Core(Core),
    /// The function at this address.
    Value(Arg, Sign),
}

/// Something with an address.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Name {
    /// A function of this module.
    Func(FnId),
    /// Data of this module.
    Data(DataId),
    /// A function or a variable of the core.
    Core(Core),
}

/// Constants have the type that is wanted where they stand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Arg {
    /// What is in a variable. Of a piece of the stack, the address.
    Var(VarId),
    /// The same, and the owner goes along. The variable has nothing afterwards.
    Give(VarId),
    /// The address of a piece that the call fills. It is full afterwards.
    Out(VarId),
    /// An integer, or the address 0.
    Int(i64),
    /// A float.
    Float(f64),
    /// An address.
    Of(Name),
    /// The place of this statement in the source.
    Here,
}

/// `base + at`, and `+ index * size`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    /// An address.
    pub base: Arg,
    /// Bytes behind it.
    pub at: i32,
    /// An `I32` that isn't negative, and the size of each item.
    pub index: Option<(Arg, u32)>,
}

impl Place {
    /// This many bytes behind an address.
    pub const fn new(base: Arg, at: i32) -> Self {
        Self {
            base,
            at,
            index: None,
        }
    }
    /// This many bytes further.
    pub const fn plus(self, bytes: u32) -> Self {
        Self {
            at: self.at + bytes as i32,
            ..self
        }
    }
}

/// Operations on one float.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Unary {
    Negate,
    Sqrt,
    Floor,
}

/// Operations on two numbers of one type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Divide,
    DivideUnsigned,
    Rest,
    RestUnsigned,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
    ShiftRightUnsigned,
}

/// Operations on integers that can stop the program.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Checked {
    Add,
    Sub,
    Mul,
}

/// With a NaN, only `NotEqual` is true.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Compare {
    Equal,
    NotEqual,
    Less,
    LessUnsigned,
    AtMost,
    AtMostUnsigned,
}

/// From one number to another.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Convert {
    /// To a wider integer, by the sign.
    Signed,
    /// To a wider integer, with zeros.
    Unsigned,
    /// To a narrower integer.
    Cut,
    /// From a signed integer to a float.
    FromSigned,
    /// From an unsigned integer to a float.
    FromUnsigned,
    /// Between the two floats.
    Float,
}
