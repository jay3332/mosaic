//! Arithmetic that is too rare or too large for the loop. What it means is defined in [`mosaic_ir::const_intrinsics`], which the optimizer
//! uses too.

use mosaic_ir::const_intrinsics::{self as shared, Stop};
use mosaic_ir::{BinaryOp, IntTy};

use crate::Trap;

fn wide(ty: IntTy, bits: u64) -> i128 {
    if ty == IntTy::U64 {
        i128::from(bits)
    } else {
        i128::from(bits as i64)
    }
}

#[inline(never)]
pub(super) fn int_op(op: BinaryOp, ty: IntTy, a: u64, b: u64) -> Result<u64, Stop> {
    // The amount of a shift is an `int`, whatever is shifted.
    let right = if matches!(op, BinaryOp::Shl | BinaryOp::Shr) {
        i128::from(b as i64)
    } else {
        wide(ty, b)
    };
    shared::int_op(op, ty, wide(ty, a), right).map(|v| v as u64)
}

pub(super) fn negate(ty: IntTy, a: u64) -> Result<u64, Stop> {
    shared::int_negate(ty, wide(ty, a)).map(|v| v as u64)
}

pub(super) fn not(ty: IntTy, a: u64) -> u64 {
    shared::int_not(ty, wide(ty, a)) as u64
}

pub(super) fn bytes_op(op: BinaryOp, a: i64, b: i64) -> Result<i64, Stop> {
    shared::bytes_op(op, a.into(), b.into()).map(|v| v as i64)
}

pub(super) fn bytes_scale(op: BinaryOp, a: i64, b: f64) -> Result<i64, Stop> {
    shared::bytes_scale(op, a.into(), b).map(|v| v as i64)
}

pub(super) fn bytes_ratio(a: i64, b: i64) -> f64 {
    shared::bytes_ratio(a.into(), b.into())
}

pub(super) fn float(op: BinaryOp, a: f64, b: f64) -> f64 {
    shared::float_op(op, a, b)
}

#[cold]
#[inline(never)]
pub(super) fn overflow() -> Trap {
    Trap::arithmetic(Stop::Overflow)
}

#[cold]
#[inline(never)]
pub(super) fn zero() -> Trap {
    Trap::arithmetic(Stop::DivisionByZero)
}

#[cold]
#[inline(never)]
pub(super) fn shift() -> Trap {
    Trap::arithmetic(Stop::ShiftAmount)
}
