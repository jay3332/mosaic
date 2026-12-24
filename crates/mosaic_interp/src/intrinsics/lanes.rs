//! `Lanes<T>`: working on many values at once.
//!
//! A `Lanes` is a list with one value per lane. How many there are is decided by whoever calls the body, in [`crate::kernel`]. `Lanes.all`
//! doesn't know, so it gives a list with one value, which stands for the same value in every lane.

use std::cmp::Ordering;

use mosaic_ir::const_intrinsics::int_op;
use mosaic_ir::{BinaryOp, IntTy, Ty};

use super::Intrinsic::Now;
use super::Table;
use crate::value::{compare, equal};
use crate::{Code, Cx, List, Trap, Value};

type Result<T = Value> = std::result::Result<T, Trap>;

pub(super) const TABLE: &Table = &[
    ("lanes.abs", Now(|_, a| each(a, |x| float(x).abs().into()))),
    (
        "lanes.add",
        Now(|_, a| pairs(a, |x, y| single(float(x) + float(y)))),
    ),
    ("lanes.all", Now(|_, a| Ok(Value::list(vec![a[0].take()])))),
    (
        "lanes.and",
        Now(|_, a| pairs(a, |x, y| (x.as_bool() && y.as_bool()).into())),
    ),
    (
        "lanes.average",
        Now(|_, a| ints(a, |x, y| (x + y + 1) >> 1)),
    ),
    ("lanes.bit_and", Now(|_, a| ints(a, |x, y| x & y))),
    ("lanes.bit_or", Now(|_, a| ints(a, |x, y| x | y))),
    ("lanes.bit_xor", Now(|_, a| ints(a, |x, y| x ^ y))),
    (
        "lanes.div",
        Now(|_, a| pairs(a, |x, y| single(float(x) / float(y)))),
    ),
    (
        "lanes.equals",
        Now(|_, a| pairs(a, |x, y| equal(x, y).into())),
    ),
    (
        "lanes.is_less",
        Now(|_, a| pairs(a, |x, y| less(x, y).into())),
    ),
    (
        "lanes.max",
        Now(|_, a| pairs(a, |x, y| if less(x, y) { y } else { x }.clone())),
    ),
    (
        "lanes.min",
        Now(|_, a| pairs(a, |x, y| if less(y, x) { y } else { x }.clone())),
    ),
    (
        "lanes.mul",
        Now(|_, a| pairs(a, |x, y| single(float(x) * float(y)))),
    ),
    (
        "lanes.multiply_high",
        Now(|_, a| ints(a, |x, y| (x * y) >> 16)),
    ),
    ("lanes.not", Now(|_, a| each(a, |x| (!x.as_bool()).into()))),
    (
        "lanes.or",
        Now(|_, a| pairs(a, |x, y| (x.as_bool() || y.as_bool()).into())),
    ),
    (
        "lanes.saturating_add",
        Now(|cx, a| within(cx, a, |x, y| x + y, clamped)),
    ),
    (
        "lanes.saturating_sub",
        Now(|cx, a| within(cx, a, |x, y| x - y, clamped)),
    ),
    ("lanes.select", Now(select)),
    ("lanes.shift_left", Now(|cx, a| shift(cx, a, BinaryOp::Shl))),
    (
        "lanes.shift_right",
        Now(|cx, a| shift(cx, a, BinaryOp::Shr)),
    ),
    (
        "lanes.sqrt",
        Now(|_, a| each(a, |x| single(float(x).sqrt()))),
    ),
    (
        "lanes.sub",
        Now(|_, a| pairs(a, |x, y| single(float(x) - float(y)))),
    ),
    (
        "lanes.to_float32",
        Now(|_, a| each(a, |x| single(x.as_int() as f64))),
    ),
    ("lanes.to_int", Now(|_, a| Ok(a[0].take()))),
    ("lanes.to_int16", Now(|_, a| Ok(a[0].take()))),
    (
        "lanes.to_int16_clamped",
        Now(|_, a| each(a, |x| clamped(IntTy::I16, x.as_int()))),
    ),
    (
        "lanes.to_int_clamped",
        Now(|_, a| each(a, |x| to_int(float(x)))),
    ),
    (
        "lanes.to_uint8_clamped",
        Now(|_, a| each(a, |x| clamped(IntTy::U8, x.as_int()))),
    ),
    (
        "lanes.wrapping_add",
        Now(|cx, a| within(cx, a, |x, y| x + y, wrapped)),
    ),
    (
        "lanes.wrapping_mul",
        Now(|cx, a| within(cx, a, |x, y| x * y, wrapped)),
    ),
    (
        "lanes.wrapping_sub",
        Now(|cx, a| within(cx, a, |x, y| x - y, wrapped)),
    ),
];

/// The values in the lanes.
fn lanes(value: &Value) -> &[Value] {
    value
        .as_list()
        .as_values()
        .expect("lanes aren't kept as bytes")
}

/// The value in one lane, where one value stands for all.
fn lane(lanes: &[Value], at: usize) -> &Value {
    if let [all] = lanes { all } else { &lanes[at] }
}

fn each(args: &[Value], f: impl Fn(&Value) -> Value) -> Result {
    Ok(lanes(&args[0]).iter().map(f).collect::<List>().into())
}

fn pairs(args: &[Value], f: impl Fn(&Value, &Value) -> Value) -> Result {
    let (a, b) = (lanes(&args[0]), lanes(&args[1]));
    let count = a.len().max(b.len());
    Ok((0..count)
        .map(|i| f(lane(a, i), lane(b, i)))
        .collect::<List>()
        .into())
}

fn select(_: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let [which, yes, no] = [&args[0], &args[1], &args[2]].map(lanes);
    let count = which.len().max(yes.len()).max(no.len());
    let chosen = |i| lane(if lane(which, i).as_bool() { yes } else { no }, i).clone();
    Ok((0..count).map(chosen).collect::<List>().into())
}

fn less(a: &Value, b: &Value) -> bool {
    compare(a, b) == Some(Ordering::Less)
}

/// For results that are always in range.
fn ints(args: &[Value], f: fn(i64, i64) -> i64) -> Result {
    pairs(args, |x, y| f(x.as_int(), y.as_int()).into())
}

/// Computes exactly, and then fits the result into the type of the lanes.
fn within(
    cx: &Cx<'_>,
    args: &[Value],
    f: fn(i64, i64) -> i64,
    fit: fn(IntTy, i64) -> Value,
) -> Result {
    let ty = int_type(cx)?;
    pairs(args, |x, y| fit(ty, f(x.as_int(), y.as_int())))
}

fn wrapped(ty: IntTy, value: i64) -> Value {
    Value::Int(match ty {
        IntTy::U8 => i64::from(value as u8),
        IntTy::I16 => i64::from(value as i16),
        _ => i64::from(value as i32),
    })
}

fn clamped(ty: IntTy, value: i64) -> Value {
    let (least, greatest) = ty.range();
    Value::Int(i128::from(value).clamp(least, greatest) as i64)
}

fn shift(cx: &Cx<'_>, args: &[Value], op: BinaryOp) -> Result {
    let ty = int_type(cx)?;
    let by = args[1].as_int().into();
    let shifted = lanes(&args[0])
        .iter()
        .map(|x| Ok(Value::Int(int_op(op, ty, x.as_int().into(), by)? as i64)));
    Ok(shifted.collect::<Result<List>>()?.into())
}

fn float(value: &Value) -> f64 {
    value.as_float()
}

/// Rounds to a `float32`. For one operation that is the same as computing with `float32`.
fn single(value: f64) -> Value {
    Value::Float(f64::from(value as f32))
}

/// The nearest whole number in the range of `int`, the even one of two.
fn to_int(value: f64) -> Value {
    // This conversion moves to the nearest end, and gives 0 for NaN.
    Value::from(value.round_ties_even() as i32)
}

/// The type of the integers in the lanes of `self`. After `mono`, a type with arguments has them in its name: `Lanes<int16>`.
fn int_type(cx: &Cx<'_>) -> Result<IntTy> {
    let named = |name: &str| {
        let inner = name.strip_prefix("Lanes<")?.strip_suffix('>')?;
        [IntTy::U8, IntTy::I16, IntTy::I32]
            .into_iter()
            .find(|ty| ty.name() == inner)
    };
    let found = match cx.ty(cx.param(0)) {
        Ty::Opaque(id) => named(cx.program().opaques[*id].name.as_str()),
        Ty::List(item) => match cx.ty(*item) {
            Ty::Int(ty) => Some(*ty),
            _ => None,
        },
        _ => None,
    };
    found.ok_or_else(|| Trap::new(Code::Unsupported, "lanes of an unknown type"))
}
