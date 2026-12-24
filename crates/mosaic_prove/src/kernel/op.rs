//! What a node of a [`Graph`](super::graph::Graph) computes.
//!
//! Integers are exact. `+`, `-` and `*` don't overflow, and whatever a program does to stay in a type is an operation of its own: [`Op::Wrap`],
//! [`Op::Min`]. `bool`, `char` and `Color` are integers too, and a condition is 0 or 1. All kinds of `float` are 64-bit numbers, and
//! [`Op::Single`] rounds to `float32`.
//!
//! Every operation has a value for all operands, also where the program would stop: the graph computes that condition separately.

use mosaic_ir::const_intrinsics as c;

/// A node of a graph. Operands have smaller numbers than what uses them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Id(pub u32);

impl Id {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// The integers with a number of bits, from 1 to 64.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Bits {
    pub count: u8,
    pub is_signed: bool,
}

impl Bits {
    pub const fn unsigned(count: u8) -> Self {
        Self {
            count,
            is_signed: false,
        }
    }

    pub const fn of(ty: mosaic_ir::IntTy) -> Self {
        Self {
            count: ty.bits() as u8,
            is_signed: ty.signed(),
        }
    }

    /// Least and greatest number.
    pub const fn range(self) -> (i128, i128) {
        if self.is_signed {
            let half = 1i128 << (self.count - 1);
            (-half, half - 1)
        } else {
            (0, (1i128 << self.count) - 1)
        }
    }

    /// The number with the same low bits.
    pub const fn wrap(self, value: i128) -> i128 {
        let unused = 128 - self.count as u32;
        if self.is_signed {
            value << unused >> unused
        } else {
            ((value as u128) << unused >> unused) as i128
        }
    }
}

/// Arithmetic of `float`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RealOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

/// Functions of numbers that are computed one by one.
///
/// Where one of the language stops or gives `none`, there are two: whether it has a result, and the result, which is 0 where there is none.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Func {
    HasRound,
    Round,
    HasFloor,
    Floor,
    HasCeil,
    Ceil,
    HasTruncate,
    Truncate,
    /// `int.from`
    IsInt,
    Int,
    /// `int64.from`
    IsInt64,
    Int64,
    /// `Lanes.to_int_clamped`
    Nearest,
    /// `ByteSize * float` and `ByteSize / float`
    HasBytesTimes,
    BytesTimes,
    HasBytesOver,
    BytesOver,
    /// `ByteSize / ByteSize`
    BytesRatio,
    Oklch,
    Mix,
    Covered,
    Lightness,
    Chroma,
    Hue,
    Contrast,
    IsSpace,
}

/// See the [module](self).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Op {
    /// An input by its number.
    Input(u32),
    Int(i128),
    /// The bits of a `float`. There is one NaN.
    Real(u64),

    Add(Id, Id),
    Sub(Id, Id),
    Mul(Id, Id),
    /// Toward zero. 0 where the right side is.
    Div(Id, Id),
    /// With the sign of the left side. 0 where the right side is.
    Rem(Id, Id),
    /// On integers with endless bits: those above a negative number are ones.
    BitAnd(Id, Id),
    BitOr(Id, Id),
    BitXor(Id, Id),
    /// Moves bits up and keeps those that fit. An amount outside of 0 to 63 counts as 0.
    Shl(Id, Id, Bits),
    /// Moves bits down, and so rounds down. An amount outside of 0 to 63 counts as 0.
    Shr(Id, Id),
    /// `Wrap(Mul(a, b))` for a product that may need more than 127 bits.
    MulLow(Id, Id, Bits),
    /// Whether such a product isn't in this range.
    MulOver(Id, Id, Bits),
    /// Keeps the low bits.
    Wrap(Id, Bits),
    Min(Id, Id),
    Max(Id, Id),
    Eq(Id, Id),
    Lt(Id, Id),
    /// The second where the first is 1, and otherwise the third.
    If(Id, Id, Id),
    /// An item of a constant list by its position. 0 outside of the list.
    Item(u32, Id),

    Arith(RealOp, Id, Id),
    Neg(Id),
    Sqrt(Id),
    /// Down to a whole number.
    Floored(Id),
    /// To the nearest `float32`.
    Single(Id),
    /// Integers to the nearest `float`, and to the nearest `float32`.
    ToReal(Id),
    ToSingle(Id),
    RealEq(Id, Id),
    RealLt(Id, Id),
    RealLe(Id, Id),
    /// Whether they can't be told apart: the same bits, or both NaN.
    Same(Id, Id),

    /// A function, with [`Func::count`] arguments. The others are repetitions of the last one.
    Call(Func, [Id; 4]),
}

/// A number.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Scalar {
    Int(i128),
    Real(f64),
}

impl Scalar {
    pub fn int(self) -> i128 {
        match self {
            Self::Int(value) => value,
            Self::Real(value) => unreachable!("{value} isn't an integer"),
        }
    }

    pub fn real(self) -> f64 {
        match self {
            Self::Real(value) => value,
            Self::Int(value) => unreachable!("{value} isn't a float"),
        }
    }

    /// Can't be told apart by a program.
    pub fn is_same(self, other: Self) -> bool {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Real(a), Self::Real(b)) => same(a, b),
            _ => false,
        }
    }
}

pub(crate) fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

/// The bits by which a `float` is kept. Programs can't tell one NaN from another.
pub(crate) fn real_bits(value: f64) -> u64 {
    if value.is_nan() {
        f64::NAN.to_bits()
    } else {
        value.to_bits()
    }
}

/// How far a shift goes.
pub(crate) fn amount(by: i128) -> u32 {
    if (0..64).contains(&by) { by as u32 } else { 0 }
}

impl RealOp {
    pub fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a * b,
            Self::Div => a / b,
            Self::Rem => a % b,
        }
    }
}

impl Func {
    /// How many arguments it takes.
    pub fn count(self) -> usize {
        match self {
            Self::Oklch => 4,
            Self::Mix => 3,
            Self::HasBytesTimes
            | Self::BytesTimes
            | Self::HasBytesOver
            | Self::BytesOver
            | Self::BytesRatio
            | Self::Covered
            | Self::Contrast => 2,
            _ => 1,
        }
    }

    /// The range of the result, or `None` if it is a `float`.
    pub fn range(self) -> Option<(i128, i128)> {
        Some(match self {
            Self::HasRound
            | Self::HasFloor
            | Self::HasCeil
            | Self::HasTruncate
            | Self::IsInt
            | Self::IsInt64
            | Self::HasBytesTimes
            | Self::HasBytesOver
            | Self::IsSpace => (0, 1),
            Self::Round | Self::Floor | Self::Ceil | Self::Truncate | Self::Int | Self::Nearest => {
                (i32::MIN.into(), i32::MAX.into())
            }
            Self::Int64 | Self::BytesTimes | Self::BytesOver => (i64::MIN.into(), i64::MAX.into()),
            Self::Oklch | Self::Mix | Self::Covered => (0, u32::MAX.into()),
            Self::BytesRatio | Self::Lightness | Self::Chroma | Self::Hue | Self::Contrast => {
                return None;
            }
        })
    }

    /// Computes it. All functions are those of [`mosaic_ir::const_intrinsics`], which define what programs do.
    pub fn apply(self, args: &[Scalar]) -> Scalar {
        use mosaic_ir::BinaryOp::{Div, Mul};
        let real = |i: usize| args[i].real();
        let color = |i: usize| args[i].int() as u32;
        let truth = |v: bool| Scalar::Int(v.into());
        let whole = |v: Option<i32>| Scalar::Int(v.unwrap_or(0).into());
        let scaled = |op| c::bytes_scale(op, args[0].int(), real(1));
        match self {
            Self::HasRound => truth(c::round(real(0)).is_some()),
            Self::Round => whole(c::round(real(0))),
            Self::HasFloor => truth(c::floor(real(0)).is_some()),
            Self::Floor => whole(c::floor(real(0))),
            Self::HasCeil => truth(c::ceil(real(0)).is_some()),
            Self::Ceil => whole(c::ceil(real(0))),
            Self::HasTruncate => truth(c::truncate(real(0)).is_some()),
            Self::Truncate => whole(c::truncate(real(0))),
            Self::IsInt => truth(c::int_from_float(real(0)).is_some()),
            Self::Int => whole(c::int_from_float(real(0))),
            Self::IsInt64 => truth(c::int64_from_float(real(0)).is_some()),
            Self::Int64 => Scalar::Int(c::int64_from_float(real(0)).unwrap_or(0).into()),
            // This conversion goes to the nearest end, and gives 0 for NaN.
            Self::Nearest => Scalar::Int((real(0).round_ties_even() as i32).into()),
            Self::HasBytesTimes => truth(scaled(Mul).is_ok()),
            Self::BytesTimes => Scalar::Int(scaled(Mul).unwrap_or(0)),
            Self::HasBytesOver => truth(scaled(Div).is_ok()),
            Self::BytesOver => Scalar::Int(scaled(Div).unwrap_or(0)),
            Self::BytesRatio => Scalar::Real(c::bytes_ratio(args[0].int(), args[1].int())),
            Self::Oklch => Scalar::Int(c::oklch(real(0), real(1), real(2), real(3)).into()),
            Self::Mix => Scalar::Int(c::mix(color(0), color(1), real(2)).into()),
            Self::Covered => Scalar::Int(c::covered(color(0), color(1)).into()),
            Self::Lightness => Scalar::Real(c::lightness(color(0))),
            Self::Chroma => Scalar::Real(c::chroma(color(0))),
            Self::Hue => Scalar::Real(c::hue(color(0))),
            Self::Contrast => Scalar::Real(c::contrast(color(0), color(1))),
            Self::IsSpace => truth(char::from_u32(color(0)).is_some_and(c::is_space)),
        }
    }
}

impl Op {
    /// Calls `f` with every operand, from first to last.
    pub fn operands(&self, mut f: impl FnMut(Id)) {
        match *self {
            Self::Input(_) | Self::Int(_) | Self::Real(_) => {}
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Rem(a, b)
            | Self::BitAnd(a, b)
            | Self::BitOr(a, b)
            | Self::BitXor(a, b)
            | Self::Shl(a, b, _)
            | Self::Shr(a, b)
            | Self::MulLow(a, b, _)
            | Self::MulOver(a, b, _)
            | Self::Min(a, b)
            | Self::Max(a, b)
            | Self::Eq(a, b)
            | Self::Lt(a, b)
            | Self::Arith(_, a, b)
            | Self::RealEq(a, b)
            | Self::RealLt(a, b)
            | Self::RealLe(a, b)
            | Self::Same(a, b) => {
                f(a);
                f(b);
            }
            Self::Wrap(a, _)
            | Self::Item(_, a)
            | Self::Neg(a)
            | Self::Sqrt(a)
            | Self::Floored(a)
            | Self::Single(a)
            | Self::ToReal(a)
            | Self::ToSingle(a) => f(a),
            Self::If(a, b, c) => {
                f(a);
                f(b);
                f(c);
            }
            Self::Call(func, args) => args[..func.count()].iter().for_each(|arg| f(*arg)),
        }
    }

    /// Computes it on numbers. `item` looks into a table.
    ///
    /// This says what an operation means. The other ways to compute one, on columns and with circuits, are tested against it.
    pub fn apply(
        &self,
        input: impl Fn(u32) -> Scalar,
        get: impl Fn(Id) -> Scalar,
        item: impl Fn(u32, i128) -> Scalar,
    ) -> Scalar {
        let int = |id: Id| get(id).int();
        let real = |id: Id| get(id).real();
        let truth = |v: bool| Scalar::Int(v.into());
        let whole = Scalar::Int;
        match *self {
            Self::Input(i) => input(i),
            Self::Int(value) => whole(value),
            Self::Real(bits) => Scalar::Real(f64::from_bits(bits)),
            Self::Add(a, b) => whole(int(a) + int(b)),
            Self::Sub(a, b) => whole(int(a) - int(b)),
            Self::Mul(a, b) => whole(int(a) * int(b)),
            Self::Div(a, b) => whole(int(a).checked_div(int(b)).unwrap_or(0)),
            Self::Rem(a, b) => whole(int(a).checked_rem(int(b)).unwrap_or(0)),
            Self::BitAnd(a, b) => whole(int(a) & int(b)),
            Self::BitOr(a, b) => whole(int(a) | int(b)),
            Self::BitXor(a, b) => whole(int(a) ^ int(b)),
            Self::Shl(a, b, bits) => whole(bits.wrap(int(a) << amount(int(b)))),
            Self::Shr(a, b) => whole(int(a) >> amount(int(b))),
            Self::MulLow(a, b, bits) => whole(bits.wrap(int(a).wrapping_mul(int(b)))),
            Self::MulOver(a, b, bits) => {
                let (least, most) = bits.range();
                let product = int(a).checked_mul(int(b));
                truth(product.is_none_or(|p| p < least || p > most))
            }
            Self::Wrap(a, bits) => whole(bits.wrap(int(a))),
            Self::Min(a, b) => whole(int(a).min(int(b))),
            Self::Max(a, b) => whole(int(a).max(int(b))),
            Self::Eq(a, b) => truth(int(a) == int(b)),
            Self::Lt(a, b) => truth(int(a) < int(b)),
            Self::If(c, a, b) => get(if int(c) != 0 { a } else { b }),
            Self::Item(table, at) => item(table, int(at)),
            Self::Arith(op, a, b) => Scalar::Real(op.apply(real(a), real(b))),
            Self::Neg(a) => Scalar::Real(-real(a)),
            Self::Sqrt(a) => Scalar::Real(real(a).sqrt()),
            Self::Floored(a) => Scalar::Real(real(a).floor()),
            Self::Single(a) => Scalar::Real(f64::from(real(a) as f32)),
            Self::ToReal(a) => Scalar::Real(int(a) as f64),
            Self::ToSingle(a) => Scalar::Real(f64::from(int(a) as f32)),
            Self::RealEq(a, b) => truth(real(a) == real(b)),
            Self::RealLt(a, b) => truth(real(a) < real(b)),
            Self::RealLe(a, b) => truth(real(a) <= real(b)),
            Self::Same(a, b) => truth(same(real(a), real(b))),
            Self::Call(func, args) => {
                let args = args.map(&get);
                func.apply(&args[..func.count()])
            }
        }
    }
}
