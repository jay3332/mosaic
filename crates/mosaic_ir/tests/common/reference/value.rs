//! Values while a program runs, and what patterns do with them.

use mosaic_base::Idx;
use mosaic_ir::*;

/// A value.
#[derive(Clone, Debug)]
pub enum V {
    Void,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Parts(Vec<V>),
    Variant(u32, Vec<V>),
    None,
    Some(Box<V>),
    List(Vec<V>),
    Func(FuncId, Vec<V>),
}

impl V {
    /// The same bits. Function values are only compared by what they do elsewhere.
    pub fn same(&self, other: &Self) -> bool {
        let all =
            |a: &[Self], b: &[Self]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b));
        match (self, other) {
            (Self::Void, Self::Void)
            | (Self::None, Self::None)
            | (Self::Func(..), Self::Func(..)) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => {
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
            }
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => a == b && all(p, q),
            (Self::Some(a), Self::Some(b)) => a.same(b),
            _ => false,
        }
    }

    pub(super) fn equals(&self, other: &Self) -> bool {
        let all = |a: &[Self], b: &[Self]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.equals(b))
        };
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => a == b && all(p, q),
            (Self::Some(a), Self::Some(b)) => a.equals(b),
            _ => self.same(other),
        }
    }

    pub(super) fn int(&self) -> i64 {
        match self {
            Self::Int(i) => *i,
            other => panic!("not an integer: {other:?}"),
        }
    }
    pub(super) fn float(&self) -> f64 {
        match self {
            Self::Float(f) => *f,
            other => panic!("not a float: {other:?}"),
        }
    }
    pub(super) fn truth(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            other => panic!("not a bool: {other:?}"),
        }
    }
    pub(super) fn text(&self) -> &str {
        match self {
            Self::Str(s) => s,
            other => panic!("not text: {other:?}"),
        }
    }
    pub(super) fn items(&self) -> &[Self] {
        match self {
            Self::List(items) => items,
            other => panic!("not a list: {other:?}"),
        }
    }
}

pub(super) fn constant(c: &Const) -> V {
    match c {
        Const::Bool(b) => V::Bool(*b),
        Const::Int(i) => V::Int(*i as i64),
        Const::Float(f) => V::Float(*f),
        Const::Str(s) => V::Str(s.to_string()),
        Const::Void => V::Void,
        other => panic!("{other:?} isn't tested"),
    }
}

pub(super) fn each_name(p: &Pattern, out: &mut Vec<LocalId>) {
    match p {
        Pattern::Bind(PatternVar::Local(id)) => out.push(*id),
        Pattern::Some(p) => each_name(p, out),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) => ps.iter().for_each(|p| each_name(p, out)),
        // All of them have the same names.
        Pattern::Or(ps) => ps.iter().take(1).for_each(|p| each_name(p, out)),
        _ => {}
    }
}

pub(super) fn matches(
    p: &Pattern,
    v: &V,
    locals: &mut Vec<Option<V>>,
    cells: &mut Vec<Option<V>>,
) -> bool {
    match (p, v) {
        (Pattern::Any, _) => true,
        (Pattern::Bind(PatternVar::Local(id)), v) => {
            locals[id.index()] = Some(v.clone());
            true
        }
        (Pattern::Bind(PatternVar::Cell(id)), v) => {
            cells[id.index()] = Some(v.clone());
            true
        }
        (Pattern::Const(c), v) => v.equals(&constant(c)),
        (Pattern::Range(a, b, exclusive), V::Int(i)) => {
            let (a, b) = (constant(a).int(), constant(b).int());
            a <= *i && (*i < b || (*i == b && !exclusive))
        }
        (Pattern::Variant(case, ps), V::Variant(actual, vs)) => {
            case == actual && ps.iter().zip(vs).all(|(p, v)| matches(p, v, locals, cells))
        }
        (Pattern::None, V::None) => true,
        (Pattern::None, V::Some(_)) | (Pattern::Some(_), V::None) => false,
        (Pattern::Some(p), V::Some(v)) => matches(p, v, locals, cells),
        (Pattern::Tuple(ps), V::Parts(vs)) => {
            ps.iter().zip(vs).all(|(p, v)| matches(p, v, locals, cells))
        }
        (Pattern::Or(ps), v) => ps.iter().any(|p| matches(p, v, locals, cells)),
        _ => panic!("{p:?} against {v:?}"),
    }
}
