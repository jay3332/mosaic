//! Values known while compiling.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use mosaic_base::{Span, Symbol};

use crate::{
    BinaryOp, Const, Conversion, Expr, ExprKind, FuncId, Program, Ty, TyId, TypeTable,
    const_intrinsics::int_compare, types_util::underlying,
};

/// A value. Types are known from the outside, so values of refinement types look like those of the type below.
#[derive(Clone, Debug)]
pub(super) enum Value {
    Void,
    Bool(bool),
    Int(i128),
    /// `float`, `float32` and dimensions.
    Float(f64),
    Char(char),
    Str(Rc<str>),
    Color(u32),
    /// A struct or tuple.
    Parts(Rc<Vec<Value>>),
    Variant(u32, Rc<Vec<Value>>),
    None,
    Some(Rc<Value>),
    /// A list, or a set in the order its items were added.
    List(Rc<Vec<Value>>),
    /// In the order keys were added.
    Map(Rc<Vec<(Value, Value)>>),
    Func(FuncId, Rc<Vec<Value>>),
}

impl Value {
    pub fn text(text: impl AsRef<str>) -> Self {
        Self::Str(text.as_ref().into())
    }

    pub fn list(items: Vec<Self>) -> Self {
        Self::List(Rc::new(items))
    }

    pub fn option(value: Option<Self>) -> Self {
        value.map_or(Self::None, |v| Self::Some(Rc::new(v)))
    }

    /// Structural equality, or `None` for values that have none that is certain here: the order of maps and sets, and functions.
    pub fn equals(&self, other: &Self) -> Option<bool> {
        let all = |a: &[Self], b: &[Self]| {
            if a.len() != b.len() {
                return Some(false);
            }
            // An uncertain part must not hide behind a difference found earlier, or the answer would depend on the order.
            let parts: Option<Vec<bool>> = a.iter().zip(b).map(|(a, b)| a.equals(b)).collect();
            Some(parts?.into_iter().all(|same| same))
        };
        match (self, other) {
            (Self::Void, Self::Void) | (Self::None, Self::None) => Some(true),
            (Self::Bool(a), Self::Bool(b)) => Some(a == b),
            (Self::Int(a), Self::Int(b)) => Some(a == b),
            (Self::Float(a), Self::Float(b)) => Some(a == b),
            (Self::Char(a), Self::Char(b)) => Some(a == b),
            (Self::Str(a), Self::Str(b)) => Some(a == b),
            (Self::Color(a), Self::Color(b)) => Some(a == b),
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => {
                if a == b {
                    all(p, q)
                } else {
                    Some(false)
                }
            }
            (Self::Some(a), Self::Some(b)) => a.equals(b),
            (Self::Some(_), Self::None) | (Self::None, Self::Some(_)) => Some(false),
            _ => None,
        }
    }

    /// Whether these can't be told apart, not even by the sign of a zero.
    pub fn same(&self, other: &Self) -> bool {
        let all =
            |a: &[Self], b: &[Self]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b));
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => a == b && all(p, q),
            (Self::Func(a, p), Self::Func(b, q)) => a == b && all(p, q),
            (Self::Some(a), Self::Some(b)) => a.same(b),
            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(a, b)| a.0.same(&b.0) && a.1.same(&b.1))
            }
            _ => self.equals(other) == Some(true),
        }
    }

    /// Whether it holds no function values, and so means the same everywhere.
    pub fn is_data(&self) -> bool {
        match self {
            Self::Func(..) => false,
            Self::Parts(parts) | Self::Variant(_, parts) | Self::List(parts) => {
                parts.iter().all(Self::is_data)
            }
            Self::Some(v) => v.is_data(),
            Self::Map(entries) => entries.iter().all(|(k, v)| k.is_data() && v.is_data()),
            _ => true,
        }
    }

    /// `a op b` for the comparisons that order values, or `None` for types whose order isn't built in.
    pub fn compares(op: BinaryOp, a: &Self, b: &Self) -> Option<bool> {
        let order = match (a, b) {
            (Self::Int(a), Self::Int(b)) => Some(a.cmp(b)),
            (Self::Float(a), Self::Float(b)) => a.partial_cmp(b),
            (Self::Char(a), Self::Char(b)) => Some(a.cmp(b)),
            // UTF-8 keeps the order of scalar values.
            (Self::Str(a), Self::Str(b)) => Some(a.cmp(b)),
            (Self::Bool(a), Self::Bool(b)) => Some(a.cmp(b)),
            _ => return None,
        };
        Some(int_compare(op, order))
    }

    /// Whether this can be a key of a map or an item of a set with no doubt about which keys are the same.
    pub fn is_plain_key(&self) -> bool {
        match self {
            Self::Bool(_) | Self::Int(_) | Self::Char(_) | Self::Str(_) | Self::Color(_) => true,
            Self::Parts(parts) | Self::Variant(_, parts) => parts.iter().all(Self::is_plain_key),
            Self::None => true,
            Self::Some(v) => v.is_plain_key(),
            _ => false,
        }
    }

    /// Hashes a plain key, the same for equal ones. Says whether it is one.
    fn hash_plain(&self, hasher: &mut DefaultHasher) -> bool {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Bool(b) => b.hash(hasher),
            Self::Int(i) => i.hash(hasher),
            Self::Char(c) => c.hash(hasher),
            Self::Str(s) => s.hash(hasher),
            Self::Color(c) => c.hash(hasher),
            Self::None => {}
            Self::Some(v) => return v.hash_plain(hasher),
            Self::Parts(parts) => return parts.iter().all(|p| p.hash_plain(hasher)),
            Self::Variant(case, parts) => {
                case.hash(hasher);
                return parts.iter().all(|p| p.hash_plain(hasher));
            }
            _ => return false,
        }
        true
    }

    /// How many expressions it takes to write this down, or `None` when it's more than `most`.
    pub fn size(&self, most: usize) -> Option<usize> {
        let mut left = most;
        self.count(&mut left).then(|| most - left)
    }

    fn count(&self, left: &mut usize) -> bool {
        let own = match self {
            Self::Str(s) => 1 + s.len() / 32,
            _ => 1,
        };
        let Some(rest) = left.checked_sub(own) else {
            return false;
        };
        *left = rest;
        match self {
            Self::Parts(parts)
            | Self::Variant(_, parts)
            | Self::List(parts)
            | Self::Func(_, parts) => parts.iter().all(|p| p.count(left)),
            Self::Some(v) => v.count(left),
            Self::Map(entries) => entries.iter().all(|(k, v)| k.count(left) && v.count(left)),
            _ => true,
        }
    }
}

/// The value of an expression made only of constants and function values.
pub(super) fn from_expr(program: &Program, e: &Expr) -> Option<Value> {
    let from_expr = |e: &Expr| from_expr(program, e);
    let all = |es: &[Expr]| es.iter().map(from_expr).collect::<Option<Vec<_>>>();
    Some(match &e.kind {
        ExprKind::Const(c) => from_const(program, c, e.ty),
        ExprKind::None => Value::None,
        ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v) => {
            Value::Some(Rc::new(from_expr(v)?))
        }
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) => Value::Parts(Rc::new(all(parts)?)),
        ExprKind::Variant(case, parts) => Value::Variant(*case, Rc::new(all(parts)?)),
        ExprKind::Convert(Conversion::Refine, v) => from_expr(v)?,
        ExprKind::Closure(func, captures) => Value::Func(*func, Rc::new(all(captures)?)),
        ExprKind::List(items) => {
            let items = all(items)?;
            if is_set(program, e.ty) {
                let firsts = firsts(&items)?;
                let items = items.into_iter().zip(firsts).enumerate();
                let kept = items.filter(|(i, (_, first))| i == first);
                return Some(Value::list(kept.map(|(_, (item, _))| item).collect()));
            }
            Value::list(items)
        }
        ExprKind::Map(entries) => {
            let keys: Vec<Value> =
                (entries.iter().map(|(k, _)| from_expr(k))).collect::<Option<_>>()?;
            let firsts = firsts(&keys)?;
            // Where each one ended up.
            let mut places = Vec::with_capacity(keys.len());
            let mut map: Vec<(Value, Value)> = Vec::with_capacity(keys.len());
            for (i, (key, (_, value))) in keys.into_iter().zip(entries).enumerate() {
                let value = from_expr(value)?;
                if firsts[i] == i {
                    places.push(map.len());
                    map.push((key, value));
                } else {
                    let place = places[firsts[i]];
                    places.push(place);
                    map[place].1 = value;
                }
            }
            Value::Map(Rc::new(map))
        }
        _ => return None,
    })
}

/// For each key of a map or item of a set, the position of the first one equal to it. `None` when there is doubt about some.
fn firsts(keys: &[Value]) -> Option<Vec<usize>> {
    let mut known: HashMap<u64, Vec<usize>> = HashMap::with_capacity(keys.len());
    let mut firsts = Vec::with_capacity(keys.len());
    for (i, key) in keys.iter().enumerate() {
        let mut hasher = DefaultHasher::new();
        if !key.hash_plain(&mut hasher) {
            return None;
        }
        let candidates = known.entry(hasher.finish()).or_default();
        let first = candidates
            .iter()
            .find(|c| keys[**c].equals(key) == Some(true));
        firsts.push(first.copied().unwrap_or(i));
        if first.is_none() {
            candidates.push(i);
        }
    }
    Some(firsts)
}

pub(super) fn from_const(program: &Program, c: &Const, ty: TyId) -> Value {
    match c {
        Const::Bool(b) => Value::Bool(*b),
        Const::Int(i) => Value::Int(*i),
        Const::Float(f) if underlying(program, ty) == TypeTable::FLOAT32 => {
            Value::Float(f64::from(*f as f32))
        }
        Const::Float(f) => Value::Float(*f),
        Const::Char(c) => Value::Char(*c),
        Const::Str(s) => Value::text(s.as_str()),
        Const::Color(c) => Value::Color(*c),
        Const::Void => Value::Void,
    }
}

/// Writes a value down as an expression of type `ty`.
pub(super) fn to_expr(program: &Program, value: &Value, ty: TyId, span: Span) -> Option<Expr> {
    let e = |kind| Some(Expr::new(kind, ty, span));
    let each = |values: &[Value], types: &mut dyn Iterator<Item = TyId>| {
        values
            .iter()
            .zip(types)
            .map(|(v, ty)| to_expr(program, v, ty, span))
            .collect::<Option<Vec<Expr>>>()
    };
    match (value, program.types.get(ty)) {
        (value, Ty::Refined(id)) => {
            let base = to_expr(program, value, program.refined[*id].base, span)?;
            e(ExprKind::Convert(Conversion::Refine, Box::new(base)))
        }
        (Value::Void, Ty::Void) => e(ExprKind::Const(Const::Void)),
        (Value::Bool(b), Ty::Bool) => e(ExprKind::Const(Const::Bool(*b))),
        (Value::Int(i), Ty::Int(_) | Ty::Dim(_)) => e(ExprKind::Const(Const::Int(*i))),
        (Value::Float(f), Ty::Float | Ty::Float32 | Ty::Dim(_)) => {
            e(ExprKind::Const(Const::Float(*f)))
        }
        (Value::Char(c), Ty::Char) => e(ExprKind::Const(Const::Char(*c))),
        (Value::Str(s), Ty::Str) => e(ExprKind::Const(Const::Str(Symbol::new(s)))),
        (Value::Color(c), Ty::Color) => e(ExprKind::Const(Const::Color(*c))),
        (Value::Parts(parts), Ty::Tuple(types)) => {
            e(ExprKind::Tuple(each(parts, &mut types.iter().copied())?))
        }
        (Value::Parts(parts), Ty::Struct(id, _)) => {
            let fields = &program.structs[*id].fields;
            e(ExprKind::Struct(each(
                parts,
                &mut fields.iter().map(|f| f.ty),
            )?))
        }
        (Value::Variant(case, parts), Ty::Enum(id, _)) => {
            let payload = &program.enums[*id].cases[*case as usize].payload;
            let parts = each(parts, &mut payload.iter().map(|(_, ty)| *ty))?;
            e(ExprKind::Variant(*case, parts))
        }
        (Value::None, Ty::Optional(_)) => e(ExprKind::None),
        (Value::Some(v), Ty::Optional(inner)) => {
            let inner = to_expr(program, v, *inner, span)?;
            e(ExprKind::Some(Box::new(inner)))
        }
        (Value::List(items), Ty::List(item) | Ty::Set(item)) => {
            e(ExprKind::List(each(items, &mut std::iter::repeat(*item))?))
        }
        (Value::Map(entries), Ty::Map(key, item)) => {
            let entries = entries
                .iter()
                .map(|(k, v)| {
                    let key = to_expr(program, k, *key, span)?;
                    Some((key, to_expr(program, v, *item, span)?))
                })
                .collect::<Option<Vec<_>>>()?;
            e(ExprKind::Map(entries))
        }
        (Value::Func(func, captures), Ty::Func { .. }) => {
            let locals = &program.funcs[*func].locals.raw;
            if locals.len() < captures.len() {
                return None;
            }
            let captures = each(captures, &mut locals.iter().map(|l| l.ty))?;
            e(ExprKind::Closure(*func, captures))
        }
        _ => None,
    }
}

/// Whether this is a constant that costs nothing to repeat.
pub(super) fn is_scalar(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::None => true,
        ExprKind::Convert(Conversion::Refine, v) => is_scalar(v),
        ExprKind::Variant(_, parts) => parts.is_empty(),
        _ => false,
    }
}

/// Whether an expression is made only of constants.
pub(super) fn is_constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::None => true,
        ExprKind::Some(v) | ExprKind::Convert(Conversion::Refine, v) => is_constant(v),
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

/// Whether values of this type are written with [`ExprKind::List`] but may not repeat.
pub(super) fn is_set(program: &Program, ty: TyId) -> bool {
    matches!(program.types.get(ty), Ty::Set(_))
}
