//! `Lanes<T>`: working on many values at once.
//!
//! All lanes do the same and don't see each other, so the value of a `Lanes` is that of any one of its lanes.

use mosaic_ir::{BinaryOp, Func, IntTy};

use super::{Result, Tracer};
use crate::kernel::graph::Graph;
use crate::kernel::op::{self, Bits, Id, Op, RealOp};
use crate::kernel::value::Value;

impl Tracer<'_> {
    /// Calls `lanes.name`.
    pub(super) fn lanes(&mut self, name: &str, func: &Func, args: &[Value]) -> Result {
        match (name, args) {
            ("all" | "to_int" | "to_int16", [value]) => return Ok(value.clone()),
            ("select", [which, yes, no]) => {
                let which = self.num(which)?;
                return self.select(which, yes, no);
            }
            ("shift_left", _) => {
                let ty = self.lane_ty(func)?;
                return self.shifted(BinaryOp::Shl, ty, args);
            }
            ("shift_right", _) => {
                let ty = self.lane_ty(func)?;
                return self.shifted(BinaryOp::Shr, ty, args);
            }
            _ => {}
        }
        let value = match args {
            [a] => {
                let a = self.num(a)?;
                self.lane(name, a)
            }
            [a, b] => {
                let (a, b) = (self.num(a)?, self.num(b)?);
                if self.is_float(a) != self.is_float(b) {
                    return Err(self.gap("lanes of different types"));
                }
                match within(name) {
                    Some((op, is_wrapping)) => {
                        let ty = self.lane_ty(func)?;
                        Some(self.within(op, is_wrapping, ty, a, b))
                    }
                    None => self.lane_pair(name, a, b),
                }
            }
            _ => None,
        };
        match value {
            Some(value) => Ok(Value::Num(value)),
            None => Err(self.gap(format!("`Lanes.{name}`"))),
        }
    }

    fn lane(&mut self, name: &str, a: Id) -> Option<Id> {
        let g = &mut self.g;
        Some(match name {
            "abs" => abs(g, a),
            "not" => g.not(a),
            "sqrt" => {
                let root = g.push(Op::Sqrt(a));
                g.single(root)
            }
            "to_float32" => g.int_to_single(a),
            "to_int16_clamped" => g.clamp(a, IntTy::I16.range()),
            "to_uint8_clamped" => g.clamp(a, IntTy::U8.range()),
            "to_int_clamped" => g.call(op::Func::Nearest, &[a]),
            _ => return None,
        })
    }

    fn lane_pair(&mut self, name: &str, a: Id, b: Id) -> Option<Id> {
        let g = &mut self.g;
        let is_real = g.is_real(a);
        let mut real = |op| {
            let value = g.arith(op, a, b);
            g.single(value)
        };
        Some(match name {
            "add" => real(RealOp::Add),
            "sub" => real(RealOp::Sub),
            "mul" => real(RealOp::Mul),
            "div" => real(RealOp::Div),
            "and" => g.and(a, b),
            "or" => g.or(a, b),
            "bit_and" => g.and(a, b),
            "bit_or" => g.or(a, b),
            "bit_xor" => g.xor(a, b),
            "average" => {
                let (sum, one) = (g.add(a, b), g.int(1));
                let sum = g.add(sum, one);
                g.shr(sum, one)
            }
            "multiply_high" => {
                let (product, by) = (g.mul(a, b), g.int(16));
                g.shr(product, by)
            }
            "equals" if is_real => g.push(Op::RealEq(a, b)),
            "equals" => g.eq(a, b),
            "is_less" => less(g, a, b),
            // The first of two that are equal or can't be compared.
            "min" if is_real => {
                let is_less = less(g, b, a);
                g.select(is_less, b, a)
            }
            "max" if is_real => {
                let is_less = less(g, a, b);
                g.select(is_less, b, a)
            }
            "min" => g.min(a, b),
            "max" => g.max(a, b),
            _ => return None,
        })
    }

    /// Computes exactly, and then fits the result into the type of the lanes.
    fn within(&mut self, op: BinaryOp, is_wrapping: bool, ty: IntTy, a: Id, b: Id) -> Id {
        let g = &mut self.g;
        let value = match op {
            BinaryOp::Add => g.add(a, b),
            BinaryOp::Sub => g.sub(a, b),
            _ => g.mul(a, b),
        };
        if is_wrapping {
            g.wrap(value, Bits::of(ty))
        } else {
            g.clamp(value, ty.range())
        }
    }
}

fn within(name: &str) -> Option<(BinaryOp, bool)> {
    Some(match name {
        "wrapping_add" => (BinaryOp::Add, true),
        "wrapping_sub" => (BinaryOp::Sub, true),
        "wrapping_mul" => (BinaryOp::Mul, true),
        "saturating_add" => (BinaryOp::Add, false),
        "saturating_sub" => (BinaryOp::Sub, false),
        _ => return None,
    })
}

fn less(g: &mut Graph, a: Id, b: Id) -> Id {
    if g.is_real(a) {
        g.push(Op::RealLt(a, b))
    } else {
        g.lt(a, b)
    }
}

/// Without its sign: `-0` and what is below become positive.
fn abs(g: &mut Graph, a: Id) -> Id {
    // `0 - x` is 0 for both zeros, and `x + 0` turns -0 into 0.
    let zero = g.real(0.0);
    let is_below = g.push(Op::RealLt(a, zero));
    let (minus, plus) = (g.push(Op::Neg(a)), g.arith(RealOp::Add, a, zero));
    g.select(is_below, minus, plus)
}
