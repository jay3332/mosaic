//! Numbers in texts, and which form of a text goes with them.

use mosaic_ir::{Const, Conversion, Expr, ExprKind, Program};

/// How a number stands in a text.
#[derive(Clone, Copy, Debug)]
pub(super) enum Number<'e> {
    /// Whole, with or without signs between the thousands.
    Whole(&'e Expr),
    /// With a certain number of digits after the point.
    Digits(&'e Expr, u32),
    /// Short: `1.2M`.
    Compact(&'e Expr),
}

impl<'e> Number<'e> {
    /// The number whose text an expression is.
    pub fn shown_by(program: &Program, text: &'e Expr) -> Option<Number<'e>> {
        match &text.kind {
            ExprKind::Convert(Conversion::ToString, number) => {
                let ty = program.types.get(number.ty);
                matches!(ty, mosaic_ir::Ty::Int(_)).then_some(Number::Whole(number))
            }
            ExprKind::Call(id, _, values) => match program.funcs[*id].name.as_str() {
                "int.text" => Some(Number::Whole(values.first()?)),
                "int.compact" | "float.compact" => Some(Number::Compact(values.first()?)),
                "float.text" | "float.fixed" => {
                    let [number, digits, ..] = &values[..] else {
                        return None;
                    };
                    let digits = match &digits.kind {
                        ExprKind::Some(digits) => digits,
                        ExprKind::Convert(Conversion::Wrap, digits) => digits,
                        _ => digits,
                    };
                    match digits.kind {
                        ExprKind::Const(Const::Int(digits)) if (0..=6).contains(&digits) => {
                            Some(Number::Digits(number, digits as u32))
                        }
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }
}
