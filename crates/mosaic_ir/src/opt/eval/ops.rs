//! Operators and conversions while compiling.

use super::{Eval, Result, Stop};
use crate::opt::evaluate::Why;
use crate::opt::value::Value;
use crate::{
    BinaryOp, Const, Conversion, Dim, IntTy, Program, Ty, TyId, UnaryOp, const_intrinsics as c,
    types_util::underlying,
};

impl Eval<'_> {
    pub(super) fn binary(&mut self, op: BinaryOp, ty: TyId, a: &Value, b: &Value) -> Result {
        use BinaryOp::*;
        let program = self.program;
        match op {
            Eq | Ne => {
                if let (Value::List(a), Value::List(b)) = (a, b) {
                    self.go_through(a.len().min(b.len()))?;
                }
                self.whole(a)?;
                self.whole(b)?;
                return Ok(Value::Bool(a.equals(b) == (op == Eq)));
            }
            Lt | Le | Gt | Ge => {
                return Value::compares(op, a, b)
                    .map(Value::Bool)
                    .ok_or(Stop::Unknown);
            }
            _ => {}
        }
        let is_zero = matches!(b, Value::Int(0));
        let why = &mut self.why;
        let mut trap = |r: std::result::Result<i128, c::Stop>| {
            r.map(Value::Int).map_err(|_| {
                let is_division = matches!(op, Div | Rem) && is_zero;
                *why = Some(if is_division {
                    Why::DividesByZero
                } else {
                    Why::Overflow
                });
                Stop::Trap
            })
        };
        match (a, b, program.types.get(ty)) {
            (Value::Int(a), Value::Int(b), Ty::Int(ty)) => trap(c::int_op(op, *ty, *a, *b)),
            (Value::Int(a), Value::Int(b), Ty::Dim(Dim::Bytes)) => match op {
                Div => Ok(Value::Float(c::bytes_ratio(*a, *b))),
                _ => trap(c::bytes_op(op, *a, *b)),
            },
            (Value::Int(a), Value::Float(b), Ty::Dim(Dim::Bytes)) => {
                trap(c::bytes_scale(op, *a, *b))
            }
            (Value::Float(a), Value::Float(b), Ty::Float32) => {
                Ok(Value::Float(f64::from(c::float_op(op, *a, *b) as f32)))
            }
            (Value::Float(a), Value::Float(b), _) => Ok(Value::Float(c::float_op(op, *a, *b))),
            _ => Err(Stop::Unknown),
        }
    }
}

/// The value of a constant in a pattern. Its type isn't written down, so one that `float32` would round isn't known.
pub(super) fn pattern_const(c: &Const) -> Result {
    Ok(match c {
        Const::Bool(b) => Value::Bool(*b),
        Const::Int(i) => Value::Int(*i),
        Const::Float(f) if f64::from(*f as f32) == *f => Value::Float(*f),
        Const::Float(_) => return Err(Stop::Unknown),
        Const::Char(c) => Value::Char(*c),
        Const::Str(s) => Value::text(s.as_str()),
        Const::Color(c) => Value::Color(*c),
        Const::Void => Value::Void,
        Const::Bytes(bytes) => Value::bytes(bytes),
    })
}

pub(super) fn unary(program: &Program, op: UnaryOp, ty: TyId, a: &Value) -> Result {
    Ok(match (op, a, program.types.get(ty)) {
        (UnaryOp::Not, Value::Bool(b), _) => Value::Bool(!b),
        (UnaryOp::Not, Value::Int(i), Ty::Int(ty)) => Value::Int(c::int_not(*ty, *i)),
        (UnaryOp::Neg, Value::Int(i), Ty::Int(ty)) => {
            Value::Int(c::int_negate(*ty, *i).map_err(|_| Stop::Trap)?)
        }
        (UnaryOp::Neg, Value::Int(i), Ty::Dim(Dim::Bytes)) => {
            Value::Int(c::int_negate(IntTy::I64, *i).map_err(|_| Stop::Trap)?)
        }
        (UnaryOp::Neg, Value::Float(f), _) => Value::Float(-f),
        _ => return Err(Stop::Unknown),
    })
}

pub(super) fn convert(
    program: &Program,
    conversion: Conversion,
    from: TyId,
    to: TyId,
    value: Value,
) -> Result {
    let from = underlying(program, from);
    Ok(match (conversion, value) {
        (Conversion::IntToInt, Value::Int(i)) => match program.types.get(to) {
            // The checker only converts what fits.
            Ty::Int(ty) if (ty.range().0..=ty.range().1).contains(&i) => Value::Int(i),
            _ => return Err(Stop::Unknown),
        },
        (Conversion::IntToFloat, Value::Int(i)) => match program.types.get(to) {
            Ty::Float32 => Value::Float(f64::from(i as f32)),
            _ => Value::Float(i as f64),
        },
        (Conversion::FloatToFloat, Value::Float(f)) => match program.types.get(to) {
            Ty::Float32 => Value::Float(f64::from(f as f32)),
            _ => Value::Float(f),
        },
        (Conversion::Retag | Conversion::Refine, value) => value,
        (Conversion::Wrap, value) => Value::Some(std::sync::Arc::new(value)),
        (Conversion::ToString, value) => Value::text(match (value, program.types.get(from)) {
            (Value::Bool(b), _) => b.to_string(),
            (Value::Char(ch), _) => ch.to_string(),
            (Value::Str(s), _) => return Ok(Value::Str(s)),
            (Value::Color(color), _) => c::color_hex(color),
            (Value::Int(i), Ty::Dim(dim)) => c::dimension_to_string(*dim, i as f64),
            (Value::Int(i), _) => i.to_string(),
            (Value::Float(f), Ty::Dim(dim)) => c::dimension_to_string(*dim, f),
            (Value::Float(f), Ty::Float32) => c::float32_to_string(f as f32),
            (Value::Float(f), _) => c::float_to_string(f),
            _ => return Err(Stop::Unknown),
        }),
        _ => return Err(Stop::Unknown),
    })
}
