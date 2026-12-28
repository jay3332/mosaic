//! Functions of numbers.
//!
//! What they give is defined by [`mosaic_ir::const_intrinsics`], which the compiler uses for constants, so both always agree.

use mosaic_ir::{IntTy, Ty, const_intrinsics as c, math};

use super::Intrinsic::{self, Now};
use super::Table;
use crate::{Code, Cx, Trap, Value};

macro_rules! math {
    ($name:ident) => {
        Now(|_, a| Ok(math::$name(a[0].as_float()).into()))
    };
    ($name:ident, 2) => {
        Now(|_, a| Ok(math::$name(a[0].as_float(), a[1].as_float()).into()))
    };
}

/// `math.mos` in Rust, by the names of its functions. `mul_add` rounds once, but for Windows with MinGW, which this isn't built for.
const MATH: &Table = &[
    ("deg.cos", math!(cos_degrees)),
    ("deg.sin", math!(sin_degrees)),
    ("float.cbrt", math!(cbrt)),
    ("float.cos", math!(cos)),
    ("float.exp", math!(exp)),
    ("float.hypot", math!(hypot, 2)),
    ("float.ln", math!(ln)),
    ("float.log10", math!(log10)),
    ("float.log2", math!(log2)),
    (
        "float.multiply_add",
        Now(|_, a| {
            Ok(a[0]
                .as_float()
                .mul_add(a[1].as_float(), a[2].as_float())
                .into())
        }),
    ),
    ("float.pow", math!(pow, 2)),
    ("float.sin", math!(sin)),
    ("float.tan", math!(tan)),
    ("float32.exp", math!(exp_float32)),
    (
        "float32.multiply_add",
        Now(|_, a| {
            let [x, y, z] = [0, 1, 2].map(|i| a[i].as_float() as f32);
            Ok(f64::from(x.mul_add(y, z)).into())
        }),
    ),
    ("float32.pow", math!(pow_float32, 2)),
    ("float32.sin", math!(sin_float32)),
];

/// The version of a function of `math.mos` in Rust, which gives the same bits.
pub(crate) fn quick_math(name: &str) -> Option<Intrinsic> {
    let entry = MATH.iter().find(|(known, _)| *known == name)?;
    Some(entry.1)
}

pub(super) const TABLE: &Table = &[
    (
        "date_iso",
        Now(|_, a| Ok(c::date_iso(small(&a[0]), small(&a[1]), small(&a[2])).into())),
    ),
    (
        "date_parse",
        Now(|_, a| Ok(c::parse_day(a[0].as_str()).map(Value::from).into())),
    ),
    ("float.ceil", Now(|_, a| whole(c::ceil, "ceil", &a[0]))),
    (
        "float.fixed",
        Now(|_, a| fixed(a[0].as_float(), a[1].as_int())),
    ),
    ("float.floor", Now(|_, a| whole(c::floor, "floor", &a[0]))),
    (
        "float.floored",
        Now(|_, a| Ok(a[0].as_float().floor().into())),
    ),
    (
        "float.from_bits",
        Now(|_, a| Ok(f64::from_bits(a[0].as_uint64()).into())),
    ),
    (
        "float.parse",
        Now(|_, a| Ok(c::parse_float(a[0].as_str()).map(Value::Float).into())),
    ),
    ("float.round", Now(|_, a| whole(c::round, "round", &a[0]))),
    ("float.sqrt", Now(|_, a| Ok(a[0].as_float().sqrt().into()))),
    (
        "float.to_bits",
        Now(|_, a| Ok(Value::UInt64(c::float_bits(a[0].as_float())))),
    ),
    (
        "float.to_float32",
        Now(|_, a| Ok(f64::from(a[0].as_float() as f32).into())),
    ),
    (
        "float32.from_bits",
        Now(|_, a| Ok(f64::from(f32::from_bits(a[0].as_int() as u32)).into())),
    ),
    (
        "float32.to_bits",
        Now(|_, a| Ok(Value::Int(c::float32_bits(a[0].as_float() as f32).into()))),
    ),
    (
        "float.truncate",
        Now(|_, a| whole(c::truncate, "truncate", &a[0])),
    ),
    (
        "instant_iso",
        Now(|_, a| Ok(c::instant_iso(a[0].as_float()).into())),
    ),
    (
        "instant_parse",
        Now(|_, a| Ok(c::parse_instant(a[0].as_str()).map(Value::Float).into())),
    ),
    (
        "int.from",
        Now(|_, a| Ok(c::int_from_float(a[0].as_float()).map(Value::from).into())),
    ),
    (
        "int.parse",
        Now(|_, a| Ok(parse(&a[0], i32::MIN.into(), i32::MAX.into()))),
    ),
    ("int16.from", Now(|_, a| Ok(narrowed(IntTy::I16, &a[0])))),
    (
        "int64.from",
        Now(|_, a| Ok(c::int64_from_float(a[0].as_float()).map(Value::Int).into())),
    ),
    (
        "int64.parse",
        Now(|_, a| Ok(parse(&a[0], i64::MIN, i64::MAX))),
    ),
    (
        "int64.to_float",
        Now(|_, a| Ok((a[0].as_int() as f64).into())),
    ),
    ("int64.to_int", Now(|_, a| Ok(narrowed(IntTy::I32, &a[0])))),
    ("int8.from", Now(|_, a| Ok(narrowed(IntTy::I8, &a[0])))),
    (
        "saturating_add",
        Now(|cx, a| Ok(saturated(cx, a, |a, b| a + b))),
    ),
    (
        "saturating_sub",
        Now(|cx, a| Ok(saturated(cx, a, |a, b| a - b))),
    ),
    ("uint16.from", Now(|_, a| Ok(narrowed(IntTy::U16, &a[0])))),
    ("uint32.from", Now(|_, a| Ok(narrowed(IntTy::U32, &a[0])))),
    (
        "uint64.from",
        Now(|_, a| Ok(u64::try_from(a[0].as_int()).ok().map(Value::UInt64).into())),
    ),
    (
        "uint64.to_int64",
        Now(|_, a| Ok(i64::try_from(a[0].as_uint64()).ok().map(Value::Int).into())),
    ),
    (
        "uint8.clamped",
        Now(|_, a| Ok(a[0].as_int().clamp(0, 255).into())),
    ),
    ("uint8.from", Now(|_, a| Ok(narrowed(IntTy::U8, &a[0])))),
    (
        "wrapping_add",
        Now(|cx, a| Ok(wrapped(cx, a, |a, b| a + b))),
    ),
    (
        "wrapping_mul",
        Now(|cx, a| Ok(wrapped(cx, a, |a, b| a.wrapping_mul(b)))),
    ),
    (
        "wrapping_sub",
        Now(|cx, a| Ok(wrapped(cx, a, |a, b| a - b))),
    ),
    (
        "time_iso",
        Now(|_, a| Ok(c::time_iso(small(&a[0]), small(&a[1]), small(&a[2])).into())),
    ),
    (
        "time_parse",
        Now(|_, a| Ok(c::parse_time(a[0].as_str()).map(Value::from).into())),
    ),
];

/// The number in an `int`.
fn small(value: &Value) -> i32 {
    value.as_int() as i32
}

/// Rounds in some way to an `int`, or stops.
fn whole(round: fn(f64) -> Option<i32>, name: &str, value: &Value) -> Result<Value, Trap> {
    let value = value.as_float();
    round(value).map(Value::from).ok_or_else(|| {
        let text = c::float_to_string(value);
        Trap::new(
            Code::FloatToInt,
            format!("`{name}` of {text} isn't an `int`"),
        )
    })
}

fn fixed(value: f64, digits: i64) -> Result<Value, Trap> {
    // Every `int` fits.
    match c::fixed(value, digits as i32) {
        Some(text) => Ok(text.into()),
        None => Err(Trap::new(
            Code::FloatDigits,
            format!("a number can be written with 0 to 100 decimals, not with {digits}"),
        )),
    }
}

fn parse(text: &Value, least: i64, greatest: i64) -> Value {
    c::parse_int(text.as_str(), least, greatest)
        .map(Value::Int)
        .into()
}

fn narrowed(ty: IntTy, value: &Value) -> Value {
    let value = value.as_int();
    let (least, greatest) = ty.range();
    let fits = (least..=greatest).contains(&i128::from(value));
    fits.then_some(Value::Int(value)).into()
}

/// The `int` with the same low bits. Sums and products of two `int`s are exact in an `i64`.
/// The type of the result, which is that of both numbers, and what `exact` gives for them.
fn of_two(cx: &Cx<'_>, args: &[Value], exact: fn(i128, i128) -> i128) -> (IntTy, i128) {
    let Ty::Int(ty) = *cx.ty(cx.func().ret) else {
        unreachable!("only whole numbers have it");
    };
    let number = |value: &Value| match value {
        Value::UInt64(value) => i128::from(*value),
        value => i128::from(value.as_int()),
    };
    (ty, exact(number(&args[0]), number(&args[1])))
}

fn number(ty: IntTy, value: i128) -> Value {
    if ty == IntTy::U64 {
        Value::UInt64(value as u64)
    } else {
        Value::Int(value as i64)
    }
}

fn wrapped(cx: &Cx<'_>, args: &[Value], exact: fn(i128, i128) -> i128) -> Value {
    let (ty, exact) = of_two(cx, args, exact);
    number(ty, c::arithmetic::wrap(ty, exact))
}

fn saturated(cx: &Cx<'_>, args: &[Value], exact: fn(i128, i128) -> i128) -> Value {
    let (ty, exact) = of_two(cx, args, exact);
    let (least, greatest) = ty.range();
    number(ty, exact.clamp(least, greatest))
}
