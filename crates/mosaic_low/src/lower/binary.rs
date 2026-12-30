//! Arithmetic and comparisons.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{BinaryOp, Dim, Expr, IntTy, Ty as IrTy, TyId, UnaryOp};

use super::Res;
use super::fun::{At, Fun, Val};
use super::made::How;
use crate::core::Core;
use crate::form::{Arg, Binary, Checked, Compare, Convert, Num, Op, Unary};

impl<'p> Fun<'_, 'p> {
    /// The number that a value is.
    pub fn number(val: Val) -> Arg {
        match val.at {
            At::Num(arg) => arg,
            At::Mem(_) => unreachable!("only numbers are calculated with"),
        }
    }

    pub fn unary(&mut self, op: UnaryOp, a: &'p Expr) -> Res<Val> {
        let val = self.expr(a)?;
        let num = self.low.types.num(a.ty).expect("a number");
        let a_num = Self::number(val);
        Ok(Val::num(match (op, self.low.types.repr(a.ty)) {
            (UnaryOp::Not, Repr::Bool) => self.not(a_num),
            (UnaryOp::Not, _) => self.binary(Binary::Xor, num, a_num, Arg::Int(-1)),
            (UnaryOp::Neg, Repr::Int(int)) => {
                self.get(num, Op::Checked(Checked::Sub, *int, Arg::Int(0), a_num))
            }
            (UnaryOp::Neg, _) => self.get(num, Op::Unary(Unary::Negate, num, a_num)),
        }))
    }

    pub fn both_sides(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr) -> Res<Val> {
        let vals = self.operands(&[(a, false), (b, false)])?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        self.calculate(op, vals[0], a.ty, vals[1], b.ty)
    }

    /// `a op b` for values that are there.
    pub fn calculate(&mut self, op: BinaryOp, a: Val, ty: TyId, b: Val, right: TyId) -> Res<Val> {
        use BinaryOp as B;
        let result = match op {
            B::Eq => self.equal(a, b, ty, How::Equal),
            B::Ne => {
                let num = self.low.types.num(ty);
                match num {
                    Some(num) if !self.low.types.counted(ty) => {
                        self.compare(Compare::NotEqual, num, Self::number(a), Self::number(b))
                    }
                    _ => {
                        let equal = self.equal(a, b, ty, How::Equal);
                        self.not(equal)
                    }
                }
            }
            B::Lt | B::Le | B::Gt | B::Ge => self.ordered(op, a, b, ty),
            _ => return self.arithmetic(op, Self::number(a), ty, Self::number(b), right),
        };
        Ok(Val::num(result))
    }

    fn ordered(&mut self, op: BinaryOp, a: Val, b: Val, ty: TyId) -> Arg {
        use BinaryOp as B;
        let is_plain = !self.low.types.counted(ty);
        if let (Some(num), true) = (self.low.types.num(ty), is_plain) {
            let less = self.less(ty);
            let at_most = match less {
                Compare::Less => Compare::AtMost,
                _ => Compare::AtMostUnsigned,
            };
            let (a, b) = (Self::number(a), Self::number(b));
            return match op {
                B::Lt => self.compare(less, num, a, b),
                B::Le => self.compare(at_most, num, a, b),
                B::Gt => self.compare(less, num, b, a),
                _ => self.compare(at_most, num, b, a),
            };
        }
        // 2 is neither before nor after.
        let order = self.order(a, b, ty);
        match op {
            B::Lt => self.compare(Compare::Less, Num::I32, order, Arg::Int(0)),
            B::Le => self.compare(Compare::AtMost, Num::I32, order, Arg::Int(0)),
            B::Gt => self.compare(Compare::Equal, Num::I32, order, Arg::Int(1)),
            _ => self.compare(Compare::AtMostUnsigned, Num::I32, order, Arg::Int(1)),
        }
    }

    fn arithmetic(&mut self, op: BinaryOp, a: Arg, ty: TyId, b: Arg, right: TyId) -> Res<Val> {
        use BinaryOp as B;
        let base = self.low.cx.layouts.base(ty);
        let is_bytes = matches!(self.low.cx.program.types.get(base), IrTy::Dim(Dim::Bytes));
        let num = self.low.types.num(ty).expect("a number");
        let result = match *self.low.types.repr(ty) {
            Repr::Int(_) if is_bytes && !matches!(self.low.types.repr(right), Repr::Int(_)) => {
                let right = self.low.types.num(right).expect("a number");
                let by = self.widen_float(right, b);
                let divides = Arg::Int(i64::from(op == B::Div));
                self.ask(Core::mos_bytes_scale, vec![a, by, divides, Arg::Here])
            }
            Repr::Int(_) if is_bytes && op == B::Div => {
                let a = self.convert(Convert::FromSigned, Num::I64, Num::F64, a);
                let b = self.convert(Convert::FromSigned, Num::I64, Num::F64, b);
                self.binary(Binary::Divide, Num::F64, a, b)
            }
            Repr::Int(int) => return self.integers(op, int, num, a, b).map(Val::num),
            Repr::F32 | Repr::F64 => match op {
                B::Add => self.binary(Binary::Add, num, a, b),
                B::Sub => self.binary(Binary::Sub, num, a, b),
                B::Mul => self.binary(Binary::Mul, num, a, b),
                B::Div => self.binary(Binary::Divide, num, a, b),
                B::Rem => {
                    let (a, b) = (self.widen_float(num, a), self.widen_float(num, b));
                    let rest = self.ask(Core::mosc_fmod, vec![a, b]);
                    if num == Num::F32 {
                        self.convert(Convert::Float, Num::F64, Num::F32, rest)
                    } else {
                        rest
                    }
                }
                _ => return self.missing("bits of floats"),
            },
            Repr::Bool => match op {
                B::BitAnd => self.binary(Binary::And, num, a, b),
                B::BitOr => self.binary(Binary::Or, num, a, b),
                B::BitXor => self.binary(Binary::Xor, num, a, b),
                _ => return self.missing("arithmetic with this type"),
            },
            _ => return self.missing("arithmetic with this type"),
        };
        Ok(Val::num(result))
    }

    fn integers(&mut self, op: BinaryOp, int: IntTy, num: Num, a: Arg, b: Arg) -> Res<Arg> {
        use BinaryOp as B;
        let signed = int.signed();
        Ok(match op {
            B::Add => self.get(num, Op::Checked(Checked::Add, int, a, b)),
            B::Sub => self.get(num, Op::Checked(Checked::Sub, int, a, b)),
            B::Mul => self.get(num, Op::Checked(Checked::Mul, int, a, b)),
            B::Div | B::Rem => {
                if !matches!(b, Arg::Int(by) if by != 0) {
                    let is_zero = self.compare(Compare::Equal, num, b, Arg::Int(0));
                    self.stop(Some(is_zero), Core::mos_stop_zero, vec![Arg::Here]);
                }
                // The least number divided by -1 doesn't fit, but its rest is 0.
                if op == B::Div && signed && !matches!(b, Arg::Int(by) if by != -1) {
                    let least = Arg::Int(int.range().0 as i64);
                    let by_one = self.compare(Compare::Equal, num, b, Arg::Int(-1));
                    let is_least = self.compare(Compare::Equal, num, a, least);
                    let both = self.binary(Binary::And, Num::I8, by_one, is_least);
                    self.stop(Some(both), Core::mos_stop_overflow, vec![Arg::Here]);
                }
                let how = match (op, signed) {
                    (B::Div, true) => Binary::Divide,
                    (B::Div, false) => Binary::DivideUnsigned,
                    (_, true) => Binary::Rest,
                    (_, false) => Binary::RestUnsigned,
                };
                self.binary(how, num, a, b)
            }
            B::BitAnd => self.binary(Binary::And, num, a, b),
            B::BitOr => self.binary(Binary::Or, num, a, b),
            B::BitXor => self.binary(Binary::Xor, num, a, b),
            B::Shl | B::Shr => {
                let bits = i64::from(int.bits());
                if !matches!(b, Arg::Int(by) if (0..bits).contains(&by)) {
                    let fits = self.compare(Compare::LessUnsigned, Num::I32, b, Arg::Int(bits));
                    let is_wrong = self.not(fits);
                    self.stop(Some(is_wrong), Core::mos_stop_shift, vec![Arg::Here]);
                }
                // The amount has the type of what is shifted.
                let by = match (num, b) {
                    (_, Arg::Int(_)) | (Num::I32, _) => b,
                    (Num::I64, _) => self.convert(Convert::Unsigned, Num::I32, num, b),
                    _ => self.convert(Convert::Cut, Num::I32, num, b),
                };
                let how = match (op, signed) {
                    (B::Shl, _) => Binary::ShiftLeft,
                    (_, true) => Binary::ShiftRight,
                    (_, false) => Binary::ShiftRightUnsigned,
                };
                self.binary(how, num, a, by)
            }
            _ => unreachable!("comparisons are somewhere else"),
        })
    }
}
