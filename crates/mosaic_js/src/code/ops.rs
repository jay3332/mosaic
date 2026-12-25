//! Arithmetic, comparisons and conversions, in the cheapest form that is right.

use mosaic_base::{Span, Symbol};
use mosaic_ir::const_intrinsics::{float_to_string, float32_to_string};
use mosaic_ir::proofs::Range;
use mosaic_ir::{BinaryOp, Conversion, Dim, Expr, IntTy, Ty, TyId, UnaryOp};

use super::{Gen, Want};
use crate::js;
use crate::js::tree::{Binary, Unary};

/// An operation with two sides, and what is known about it.
pub(super) struct Operation {
    pub op: BinaryOp,
    /// The type of the left side.
    pub left: TyId,
    /// The type of the right side.
    pub right: TyId,
    /// It can't stop.
    pub is_safe: bool,
    /// Bounds of the left side.
    pub a: Option<Range>,
    /// Bounds of the right side.
    pub b: Option<Range>,
    pub at: Span,
}

const fn never_below(range: Option<Range>, least: i128) -> bool {
    matches!(range, Some(range) if range.least >= least)
}

impl<'p> Gen<'p> {
    /// `a op b`, for what isn't short-circuited.
    pub(super) fn operate(&mut self, o: &Operation, a: js::Expr, b: js::Expr) -> js::Expr {
        use BinaryOp as B;
        match o.op {
            B::Eq => return self.equal(o.left, a, b),
            B::Ne => return self.equal(o.left, a, b).negated(),
            B::Lt | B::Le | B::Gt | B::Ge => return self.ordered(o.op, o.left, a, b),
            _ => {}
        }
        match (self.types.get(o.left), self.types.get(o.right)) {
            (Ty::Dim(Dim::Bytes), Ty::Dim(_)) if o.op == B::Div => {
                let number =
                    |x| js::Expr::call(js::Expr::global("Number"), vec![x], Span::default());
                js::Expr::binary(Binary::Div, number(a), number(b))
            }
            (Ty::Dim(Dim::Bytes), Ty::Float) => {
                let number = js::Expr::call(js::Expr::global("Number"), vec![a], Span::default());
                let op = if o.op == B::Mul {
                    Binary::Mul
                } else {
                    Binary::Div
                };
                self.call("scaleBytes", vec![js::Expr::binary(op, number, b)], o.at)
            }
            (Ty::Int(ty), _) => self.integers(*ty, o, a, b),
            (Ty::Dim(Dim::Bytes), _) => self.integers(IntTy::I64, o, a, b),
            (left, _) => {
                let result = js::Expr::binary(plain(o.op), a, b);
                if *left == Ty::Float32 {
                    fround(result)
                } else {
                    result
                }
            }
        }
    }

    fn integers(&mut self, ty: IntTy, o: &Operation, a: js::Expr, b: js::Expr) -> js::Expr {
        use BinaryOp as B;
        let at = o.at;
        let raw = |a, b| js::Expr::binary(plain(o.op), a, b);
        if ty.bits() == 64 {
            let signed = ty.signed();
            return match o.op {
                B::Add | B::Sub | B::Mul if o.is_safe => raw(a, b),
                B::Add | B::Sub | B::Mul => {
                    self.call(if signed { "int64" } else { "uint64" }, vec![raw(a, b)], at)
                }
                B::Div | B::Rem if o.is_safe => raw(a, b),
                B::Div if signed => self.call("div64", vec![a, b], at),
                B::Div => self.call("divUnsigned64", vec![a, b], at),
                B::Rem => self.call("rem64", vec![a, b], at),
                B::Shl if signed => self.call("shl64", vec![a, b], at),
                B::Shl => self.call("shlUnsigned64", vec![a, b], at),
                B::Shr => self.call("shr64", vec![a, b], at),
                _ => raw(a, b),
            };
        }
        let (least, greatest) = ty.range();
        let is_int = ty == IntTy::I32;
        let positive = never_below(o.a, 0) && never_below(o.b, 0);
        let whole = |e| js::Expr::binary(Binary::BitOr, e, js::Expr::int(0));
        match o.op {
            B::Add | B::Sub if o.is_safe => raw(a, b),
            // `0 * -1` is `-0`.
            B::Mul
                if o.is_safe
                    && (positive
                        || never_below(o.a, 1)
                        || never_below(o.b, 1) && never_below(o.a, 0)) =>
            {
                raw(a, b)
            }
            B::Mul if o.is_safe && ty != IntTy::U32 => whole(raw(a, b)),
            B::Add if is_int => self.call("add", vec![a, b], at),
            B::Sub if is_int => self.call("sub", vec![a, b], at),
            B::Mul if is_int => self.call("mul", vec![a, b], at),
            B::Add | B::Sub | B::Mul => {
                let limits = [least, greatest].map(|n| js::Expr::int(n as i64));
                let [least, greatest] = limits;
                self.call("fit", vec![raw(a, b), least, greatest], at)
            }
            B::Div if ty == IntTy::U32 => {
                let b = if o.is_safe { b } else { self.divisor(b, at) };
                let quotient = js::Expr::binary(Binary::Div, a, b);
                js::Expr::binary(Binary::UShr, quotient, js::Expr::int(0))
            }
            B::Div if o.is_safe => whole(raw(a, b)),
            B::Div if is_int => self.call("div", vec![a, b], at),
            B::Div if !ty.signed() => {
                let b = self.divisor(b, at);
                whole(raw(a, b))
            }
            B::Div => {
                let b = self.divisor(b, at);
                let quotient = whole(raw(a, b));
                let limits = [least, greatest].map(|n| js::Expr::int(n as i64));
                let [least, greatest] = limits;
                self.call("fit", vec![quotient, least, greatest], at)
            }
            // `-1 % 1` is `-0`.
            B::Rem if o.is_safe && (never_below(o.a, 0) || !ty.signed()) => raw(a, b),
            B::Rem if o.is_safe => whole(raw(a, b)),
            B::Rem if ty == IntTy::U32 => {
                let b = self.divisor(b, at);
                raw(a, b)
            }
            B::Rem => self.call("rem", vec![a, b], at),
            B::BitAnd | B::BitOr | B::BitXor => {
                let result = raw(a, b);
                if ty == IntTy::U32 {
                    js::Expr::binary(Binary::UShr, result, js::Expr::int(0))
                } else {
                    result
                }
            }
            B::Shl => {
                if is_int && !o.is_safe {
                    return self.call("shl", vec![a, b], at);
                }
                let b = self.amount(ty, o, b);
                let result = js::Expr::binary(Binary::Shl, a, b);
                self.wrapped(ty, result)
            }
            B::Shr => {
                if is_int && !o.is_safe {
                    return self.call("shr", vec![a, b], at);
                }
                let b = self.amount(ty, o, b);
                let op = if ty == IntTy::U32 {
                    Binary::UShr
                } else {
                    Binary::Shr
                };
                js::Expr::binary(op, a, b)
            }
            B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge => {
                unreachable!("comparisons are done before")
            }
        }
    }

    /// A divisor that isn't 0.
    fn divisor(&mut self, b: js::Expr, at: Span) -> js::Expr {
        match b {
            js::Expr::Num(x) if x != 0.0 => b,
            b => js::Expr::binary(Binary::Or, b, self.call("divByZero", Vec::new(), at)),
        }
    }

    /// An amount to shift by that is less than the number of bits.
    fn amount(&mut self, ty: IntTy, o: &Operation, b: js::Expr) -> js::Expr {
        if o.is_safe {
            b
        } else {
            self.call("bits", vec![b, js::Expr::int(ty.bits().into())], o.at)
        }
    }

    /// `a.wrapping_add(b)` and the others like it: the bits that fit, or the nearest number that does.
    pub(super) fn fitting(&mut self, name: &str, ty: IntTy, a: js::Expr, b: js::Expr) -> js::Expr {
        let (is_big, wraps) = (ty.bits() == 64, name.starts_with("wrapping"));
        let at = Span::default();
        match name {
            "saturating_add" if ty == IntTy::I32 => return self.call("satAdd", vec![a, b], at),
            "saturating_sub" if ty == IntTy::I32 => return self.call("satSub", vec![a, b], at),
            // Products of 32 bits have more digits than a number.
            "wrapping_mul" if !is_big => {
                let product = js::Expr::method(js::Expr::global("Math"), "imul", vec![a, b]);
                return self.wrapped(ty, product);
            }
            _ => {}
        }
        let op = match name {
            "wrapping_mul" => Binary::Mul,
            "wrapping_sub" | "saturating_sub" => Binary::Sub,
            _ => Binary::Add,
        };
        let exact = js::Expr::binary(op, a, b);
        if !wraps {
            let (least, greatest) = ty.range();
            let [least, greatest] = [least, greatest].map(|limit| match is_big {
                true => super::intrinsics::big(limit),
                false => js::Expr::int(limit as i64),
            });
            return self.call("saturate", vec![exact, least, greatest], at);
        }
        if is_big {
            let function = if ty.signed() { "asIntN" } else { "asUintN" };
            let args = vec![js::Expr::int(64), exact];
            return js::Expr::method(js::Expr::global("BigInt"), function, args);
        }
        if ty == IntTy::I32 {
            return js::Expr::binary(Binary::BitOr, exact, js::Expr::int(0));
        }
        self.wrapped(ty, exact)
    }

    /// The low bits of a number that fit into a type.
    fn wrapped(&mut self, ty: IntTy, a: js::Expr) -> js::Expr {
        let and = |a, mask| js::Expr::binary(Binary::BitAnd, a, js::Expr::int(mask));
        match ty {
            IntTy::I32 => a,
            IntTy::U32 => js::Expr::binary(Binary::UShr, a, js::Expr::int(0)),
            IntTy::U8 => and(a, 255),
            IntTy::U16 => and(a, 65535),
            IntTy::I8 => self.call("wrapSigned", vec![a, js::Expr::int(24)], Span::default()),
            IntTy::I16 => self.call("wrapSigned", vec![a, js::Expr::int(16)], Span::default()),
            IntTy::I64 | IntTy::U64 => unreachable!("BigInts have functions of their own"),
        }
    }

    /// `!a`, `-a`
    pub(super) fn unary(&mut self, op: UnaryOp, e: &'p Expr, a: &'p Expr) -> js::Expr {
        let value = self.value(a, Want::Read);
        let is_safe = self.facts.is_safe(e);
        let int = self.types.int(a.ty);
        match (op, int) {
            (UnaryOp::Not, None) => value.negated(),
            (UnaryOp::Not, Some(IntTy::U64)) => {
                let flipped = js::Expr::Unary(Unary::BitNot, Box::new(value));
                let sixty_four = js::Expr::int(64);
                js::Expr::method(
                    js::Expr::global("BigInt"),
                    "asUintN",
                    vec![sixty_four, flipped],
                )
            }
            (UnaryOp::Not, Some(IntTy::I64)) => js::Expr::Unary(Unary::BitNot, Box::new(value)),
            (UnaryOp::Not, Some(ty)) => {
                let flipped = js::Expr::Unary(Unary::BitNot, Box::new(value));
                // The upper bits of a signed number are its sign.
                if ty.signed() {
                    flipped
                } else {
                    self.wrapped(ty, flipped)
                }
            }
            (UnaryOp::Neg, None) => js::Expr::Unary(Unary::Neg, Box::new(value)),
            (UnaryOp::Neg, Some(ty)) if ty.bits() == 64 => {
                let negated = js::Expr::Unary(Unary::Neg, Box::new(value));
                let name = if ty.signed() { "int64" } else { "uint64" };
                if is_safe {
                    negated
                } else {
                    self.call(name, vec![negated], e.span)
                }
            }
            (UnaryOp::Neg, Some(ty)) => {
                if !is_safe && ty == IntTy::I32 {
                    return self.call("neg", vec![value], e.span);
                }
                // `-0` isn't one of the integers.
                let negated = js::Expr::binary(Binary::Sub, js::Expr::int(0), value);
                if is_safe {
                    return negated;
                }
                let (least, greatest) = ty.range();
                let limits = [least, greatest].map(|n| js::Expr::int(n as i64));
                let [least, greatest] = limits;
                self.call("fit", vec![negated, least, greatest], e.span)
            }
        }
    }

    /// `a < b` and the like.
    pub(super) fn ordered(&mut self, op: BinaryOp, ty: TyId, a: js::Expr, b: js::Expr) -> js::Expr {
        match self.types.get(ty) {
            Ty::Str => {
                // Without characters that take two units, the order of units is that of characters.
                let is_low = |e: &js::Expr| matches!(e, js::Expr::Str(text) if text.as_str().chars().all(|c| u32::from(c) < 0xd800));
                if is_low(&a) || is_low(&b) {
                    return js::Expr::binary(plain(op), a, b);
                }
                let order = self.call("compareText", vec![a, b], Span::default());
                js::Expr::binary(plain(op), order, js::Expr::int(0))
            }
            Ty::Tuple(_) => {
                let compare = self.comparer(ty);
                let order = js::Expr::call(compare.into(), vec![a, b], Span::default());
                js::Expr::binary(plain(op), order, js::Expr::int(0))
            }
            _ => js::Expr::binary(plain(op), a, b),
        }
    }

    /// A conversion of a value that is there already.
    pub(super) fn convert(
        &mut self,
        conversion: Conversion,
        value: js::Expr,
        from: TyId,
        to: TyId,
    ) -> js::Expr {
        match conversion {
            Conversion::IntToInt => match (self.types.is_big(from), self.types.is_big(to)) {
                (false, true) => big(value),
                (true, false) => {
                    js::Expr::call(js::Expr::global("Number"), vec![value], Span::default())
                }
                _ => value,
            },
            Conversion::IntToFloat => {
                let is_big = self.types.is_big(from);
                let is_narrow = *self.types.get(to) == Ty::Float32;
                // Rounding twice could give another number.
                if is_big && is_narrow {
                    return self.call("bigToFloat32", vec![value], Span::default());
                }
                let value = if is_big {
                    js::Expr::call(js::Expr::global("Number"), vec![value], Span::default())
                } else {
                    value
                };
                let fits = self.types.int(from).is_some_and(|ty| ty.bits() < 32);
                if is_narrow && !fits {
                    fround(value)
                } else {
                    value
                }
            }
            Conversion::FloatToFloat if *self.types.get(to) == Ty::Float32 => fround(value),
            Conversion::FloatToFloat
            | Conversion::Retag
            | Conversion::FromNever
            | Conversion::Refine => value,
            Conversion::ToString => self.text_of(value, from, false),
            Conversion::TextView => self.text_view(value),
            Conversion::Wrap => self.some(value, to),
        }
    }

    /// An optional that has this value.
    pub(super) fn some(&mut self, value: js::Expr, optional: TyId) -> js::Expr {
        if self.types.is_wrapped(optional) {
            js::Expr::Object(vec![js::tree::Prop::Named(js::Name::new("_v"), value)])
        } else {
            value
        }
    }

    /// What is in an optional that has a value.
    pub(super) fn inside(&mut self, optional: js::Expr, ty: TyId) -> js::Expr {
        if self.types.is_wrapped(ty) {
            optional.member("_v")
        } else {
            optional
        }
    }

    /// A value as text. With `is_part`, it stands next to a text or in a template, where numbers become text by themselves.
    pub(super) fn text_of(&mut self, value: js::Expr, ty: TyId, is_part: bool) -> js::Expr {
        let plain = |value: js::Expr| match value {
            _ if is_part => value,
            js::Expr::Num(x) => js::Expr::str(&float_to_string(x)),
            js::Expr::Big(digits) => js::Expr::Str(digits),
            value => js::Expr::binary(Binary::Add, js::Expr::str(""), value),
        };
        match self.types.get(ty) {
            Ty::Str => value,
            Ty::Char => match value {
                js::Expr::Num(x) if char::from_u32(x as u32).is_some() => {
                    let c = char::from_u32(x as u32).expect("it was looked at");
                    js::Expr::str(c.encode_utf8(&mut [0; 4]))
                }
                value => js::Expr::method(js::Expr::global("String"), "fromCodePoint", vec![value]),
            },
            Ty::Float32 => match value {
                js::Expr::Num(x) => js::Expr::str(&float32_to_string(x as f32)),
                value => self.call("float32Text", vec![value], Span::default()),
            },
            Ty::Color => self.call("hex", vec![value], Span::default()),
            Ty::Dim(Dim::Ratio) => self.call("percent", vec![value], Span::default()),
            Ty::Dim(dim) => {
                let unit = match dim {
                    Dim::Px => "px",
                    Dim::Fr => "fr",
                    Dim::Deg => "deg",
                    Dim::Duration => "ms",
                    Dim::Ratio | Dim::Bytes => "b",
                };
                js::Expr::binary(Binary::Add, value, js::Expr::str(unit))
            }
            _ => plain(value),
        }
    }
}

/// The operator of JavaScript that does the same when nothing special happens.
const fn plain(op: BinaryOp) -> Binary {
    match op {
        BinaryOp::Eq => Binary::Eq,
        BinaryOp::Ne => Binary::Ne,
        BinaryOp::Lt => Binary::Lt,
        BinaryOp::Le => Binary::Le,
        BinaryOp::Gt => Binary::Gt,
        BinaryOp::Ge => Binary::Ge,
        BinaryOp::Add => Binary::Add,
        BinaryOp::Sub => Binary::Sub,
        BinaryOp::Mul => Binary::Mul,
        BinaryOp::Div => Binary::Div,
        BinaryOp::Rem => Binary::Rem,
        BinaryOp::BitAnd => Binary::BitAnd,
        BinaryOp::BitOr => Binary::BitOr,
        BinaryOp::BitXor => Binary::BitXor,
        BinaryOp::Shl => Binary::Shl,
        BinaryOp::Shr => Binary::Shr,
    }
}

/// Rounds to a `float32`.
pub(super) fn fround(value: js::Expr) -> js::Expr {
    if let js::Expr::Num(x) = value {
        return js::Expr::Num(f64::from(x as f32));
    }
    js::Expr::method(js::Expr::global("Math"), "fround", vec![value])
}

/// An integer as a BigInt.
pub(super) fn big(value: js::Expr) -> js::Expr {
    if let js::Expr::Num(x) = value {
        return js::Expr::Big(Symbol::new(&(x as i64).to_string()));
    }
    js::Expr::call(js::Expr::global("BigInt"), vec![value], Span::default())
}
