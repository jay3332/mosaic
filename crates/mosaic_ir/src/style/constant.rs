//! Constant values in styles, and which expressions are the same.

use std::hash::{Hash, Hasher};

use crate::{Const, Conversion, Expr, ExprKind, UnaryOp};

/// A value known while compiling, as an expression that only has constants, structs, tuples, enum cases, optionals, lists and maps in it.
///
/// Two are equal if they have the same type and no program can tell them apart. Where they were written doesn't matter.
#[derive(Clone, Debug)]
pub struct Constant(Expr);

impl Constant {
    /// An expression as a constant, if it is one.
    pub fn new(expr: &Expr) -> Option<Self> {
        is_constant(expr).then(|| Self(expr.clone()))
    }

    /// The expression.
    pub const fn expr(&self) -> &Expr {
        &self.0
    }
}

impl PartialEq for Constant {
    fn eq(&self, other: &Self) -> bool {
        repeats(&self.0, &other.0)
    }
}

impl Eq for Constant {}

impl Hash for Constant {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash(&self.0, state);
    }
}

fn is_constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::None => true,
        ExprKind::Some(v) | ExprKind::Convert(Conversion::Refine | Conversion::Wrap, v) => {
            is_constant(v)
        }
        ExprKind::Struct(parts)
        | ExprKind::Tuple(parts)
        | ExprKind::Variant(_, parts)
        | ExprKind::List(parts) => parts.iter().all(is_constant),
        ExprKind::Map(entries) => entries
            .iter()
            .all(|(k, v)| is_constant(k) && is_constant(v)),
        _ => false,
    }
}

fn hash(e: &Expr, state: &mut impl Hasher) {
    e.ty.hash(state);
    std::mem::discriminant(&e.kind).hash(state);
    let all = |parts: &[Expr], state: &mut _| {
        parts.len().hash(state);
        parts.iter().for_each(|e| hash(e, state));
    };
    match &e.kind {
        ExprKind::Const(c) => match c {
            Const::Bool(b) => b.hash(state),
            Const::Int(i) => i.hash(state),
            Const::Float(f) => f.to_bits().hash(state),
            Const::Char(c) => c.hash(state),
            Const::Str(s) => s.hash(state),
            Const::Color(c) => c.hash(state),
            Const::Bytes(bytes) => bytes.hash(state),
            Const::Void => {}
        },
        ExprKind::Some(v) | ExprKind::Convert(_, v) => hash(v, state),
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) | ExprKind::List(parts) => {
            all(parts, state);
        }
        ExprKind::Variant(case, parts) => {
            case.hash(state);
            all(parts, state);
        }
        ExprKind::Map(entries) => {
            for (k, v) in entries {
                hash(k, state);
                hash(v, state);
            }
        }
        _ => {}
    }
}

/// Whether evaluating `b` right after `a` surely gives the same value and does nothing else. False for all that has locals or calls something.
pub(super) fn repeats(a: &Expr, b: &Expr) -> bool {
    use ExprKind as E;
    let all =
        |a: &[Expr], b: &[Expr]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| repeats(a, b));
    a.ty == b.ty
        && match (&a.kind, &b.kind) {
            // As bits, so that a NaN is like itself and a zero isn't like the negative one.
            (E::Const(Const::Float(a)), E::Const(Const::Float(b))) => a.to_bits() == b.to_bits(),
            (E::Const(a), E::Const(b)) => a == b,
            (E::None, E::None) => true,
            (E::Cell(a), E::Cell(b)) => a == b,
            (E::Token(a), E::Token(b)) => a == b,
            (E::Global(a), E::Global(b)) => a == b,
            (E::Some(a), E::Some(b)) => repeats(a, b),
            (E::Convert(c, a), E::Convert(d, b)) => c == d && repeats(a, b),
            (E::Field(a, i), E::Field(b, j)) => i == j && repeats(a, b),
            (E::Unary(UnaryOp::Not, a), E::Unary(UnaryOp::Not, b)) => repeats(a, b),
            (E::Binary(o, a, c), E::Binary(p, b, d)) => o == p && repeats(a, b) && repeats(c, d),
            (E::And(a, c), E::And(b, d)) | (E::Or(a, c), E::Or(b, d)) => {
                repeats(a, b) && repeats(c, d)
            }
            (E::Struct(a), E::Struct(b))
            | (E::Tuple(a), E::Tuple(b))
            | (E::List(a), E::List(b)) => all(a, b),
            (E::Variant(c, a), E::Variant(d, b)) => c == d && all(a, b),
            (E::Map(a), E::Map(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|(a, b)| repeats(&a.0, &b.0) && repeats(&a.1, &b.1))
            }
            _ => false,
        }
}
