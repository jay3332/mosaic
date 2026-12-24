//! What the operators do to values.

use super::{Exit, Outcome, stop};
use crate::ast::{Dim, IntKind, Op, Type};
use crate::value::Value;

/// A whole number of this kind, or a stop.
pub fn int(kind: IntKind, exact: i128) -> Outcome {
    let (low, high) = kind.range();
    if (low..=high).contains(&exact) {
        Ok(Value::Int(kind, exact))
    } else {
        stop("int.overflow")
    }
}

fn bytes(exact: f64) -> Outcome {
    let whole = exact.round();
    // 2^63 is a `float`, and just too large.
    if (-(2f64.powi(63))..2f64.powi(63)).contains(&whole) {
        Ok(Value::Bytes(whole as i64))
    } else {
        stop("int.overflow")
    }
}

fn float(op: Op, a: f64, b: f64) -> f64 {
    match op {
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
        Op::Rem => a % b,
        _ => panic!("{op:?} isn't for floats"),
    }
}

/// `a op b`, for everything but comparisons.
///
/// # Panics
///
/// If the types are ones that the operator doesn't take.
pub fn binary(op: Op, a: &Value, b: &Value) -> Outcome {
    use Value as V;
    Ok(match (a, b) {
        (V::Int(kind, x), V::Int(_, y)) => return whole(op, *kind, *x, *y),
        (V::Float(x), V::Float(y)) => V::Float(float(op, *x, *y)),
        (V::Float32(x), V::Float32(y)) => V::Float32(float(op, (*x).into(), (*y).into()) as f32),
        (V::Str(x), V::Str(y)) => V::Str(format!("{x}{y}").into()),
        (V::Bytes(x), V::Bytes(y)) => match op {
            Op::Add => return size(i128::from(*x) + i128::from(*y)),
            Op::Sub => return size(i128::from(*x) - i128::from(*y)),
            Op::Rem if *y == 0 => return stop("int.divide_by_zero"),
            Op::Rem => V::Bytes(x.wrapping_rem(*y)),
            _ => V::Float(*x as f64 / *y as f64),
        },
        (V::Bytes(x), n) => return bytes(float(op, *x as f64, n.as_float())),
        (n, V::Bytes(x)) => return bytes(float(op, n.as_float(), *x as f64)),
        (V::Dim(Dim::Ratio, x), V::Dim(Dim::Ratio, y)) => match op {
            Op::Div => V::Float(x / y),
            _ => V::Dim(Dim::Ratio, float(op, *x, *y)),
        },
        (V::Dim(Dim::Ratio, x), V::Dim(dim, y)) => V::Dim(*dim, float(op, *x, *y)),
        (V::Dim(dim, x), V::Dim(Dim::Ratio, y)) => V::Dim(*dim, float(op, *x, *y)),
        (V::Dim(_, x), V::Dim(_, y)) if op == Op::Div => V::Float(x / y),
        (V::Dim(dim, x), V::Dim(_, y)) => V::Dim(*dim, float(op, *x, *y)),
        (V::Dim(Dim::Ratio, x), n) if matches!(op, Op::Add | Op::Sub | Op::Rem) => {
            V::Float(float(op, *x, n.as_float()))
        }
        (V::Dim(dim, x), n) => V::Dim(*dim, float(op, *x, n.as_float())),
        (n, V::Dim(Dim::Ratio, y)) if op != Op::Mul => V::Float(float(op, n.as_float(), *y)),
        (n, V::Dim(dim, y)) => V::Dim(*dim, float(op, n.as_float(), *y)),
        _ => panic!("{a:?} {} {b:?}", op.sign()),
    })
}

fn size(exact: i128) -> Outcome {
    i64::try_from(exact)
        .map(Value::Bytes)
        .or(stop("int.overflow"))
}

fn whole(op: Op, kind: IntKind, x: i128, y: i128) -> Outcome {
    let shift = || match u32::try_from(y) {
        Ok(n) if n < kind.bits() => Ok(n),
        _ => Err(Exit::Stop("int.shift")),
    };
    match op {
        Op::Add => int(kind, x + y),
        Op::Sub => int(kind, x - y),
        Op::Mul => x
            .checked_mul(y)
            .map_or_else(|| stop("int.overflow"), |exact| int(kind, exact)),
        Op::Div | Op::Rem if y == 0 => stop("int.divide_by_zero"),
        Op::Div => int(kind, x / y),
        Op::Rem => int(kind, x % y),
        Op::And => Ok(Value::Int(kind, x & y)),
        Op::Or => Ok(Value::Int(kind, x | y)),
        Op::Xor => Ok(Value::Int(kind, x ^ y)),
        Op::Shl => Ok(Value::Int(kind, wrap(kind, x << shift()?))),
        Op::Shr => Ok(Value::Int(kind, x >> shift()?)),
        _ => panic!("{op:?} is a comparison"),
    }
}

/// The number of this kind that has the same last bits.
pub fn wrap(kind: IntKind, exact: i128) -> i128 {
    let count = 1i128 << kind.bits();
    let below = exact.rem_euclid(count);
    if kind.is_signed() && below >= count / 2 {
        below - count
    } else {
        below
    }
}

/// `-a`.
pub fn negate(a: &Value) -> Outcome {
    Ok(match a {
        Value::Int(kind, n) => return int(*kind, -n),
        Value::Float(x) => Value::Float(-x),
        Value::Float32(x) => Value::Float32(-x),
        Value::Dim(dim, x) => Value::Dim(*dim, -x),
        Value::Bytes(n) => return size(-i128::from(*n)),
        _ => panic!("-{a:?}"),
    })
}

/// `!a`.
pub fn not(a: &Value) -> Value {
    match a {
        Value::Bool(b) => Value::Bool(!b),
        Value::Int(kind, n) => Value::Int(*kind, wrap(*kind, !n)),
        _ => panic!("!{a:?}"),
    }
}

/// An implicit conversion, or one that is written as the call of a type.
pub fn convert(
    value: Value,
    from: &Type,
    to: &Type,
    base: &dyn Fn(&Type) -> Option<Type>,
) -> Value {
    if from == to {
        return value;
    }
    if let Type::Optional(inner) = to {
        return Value::Some(std::rc::Rc::new(convert(value, from, inner, base)));
    }
    if let Some(to) = base(to) {
        return convert(value, from, &to, base);
    }
    if let Some(from) = base(from) {
        return convert(value, &from, to, base);
    }
    match (&value, to) {
        (Value::Int(_, n), Type::Int(kind)) => Value::Int(*kind, *n),
        (_, Type::Float) => Value::Float(value.as_float()),
        (_, Type::Float32) => Value::Float32(value.as_float() as f32),
        (_, Type::Dim(dim)) => Value::Dim(*dim, value.as_float()),
        _ => value,
    }
}
