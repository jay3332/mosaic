//! Values known while compiling.

mod keyed;
mod relate;

use std::sync::Arc;

use mosaic_base::{Span, Symbol};

use crate::{
    BinaryOp, Const, Conversion, Expr, ExprKind, FuncBody, FuncId, Program, Ty, TyId, TypeTable,
    const_intrinsics::int_compare, types_util::underlying,
};
pub(super) use keyed::Keyed;

/// A value. Types are known from the outside, so values of refinement types look like those of the type below.
#[derive(Clone, Debug)]
pub(super) enum Value {
    Void,
    Bool(bool),
    Int(i128),
    /// `float`, `float32` and dimensions.
    Float(f64),
    Char(char),
    Str(Arc<str>),
    Color(u32),
    /// A struct or tuple.
    Parts(Many),
    Variant(u32, Many),
    None,
    Some(Arc<Value>),
    List(Many),
    Set(Arc<Keyed<()>>),
    Map(Arc<Keyed<Value>>),
    /// With what it has captured, and what the type parameters of the code around it are.
    Func(FuncId, Many, Arc<Vec<Option<TyId>>>),
    /// A picture or a file of the package that only the running program can open: the function that does, and the address or path.
    File(FuncId, Arc<str>),
    /// Something that opens no file, where only the files are wanted. It is only there while [`super::eval::skip`] is at work, and never holds a
    /// function that opens files.
    Skipped,
}

/// Values next to each other, shared and copied when changed.
#[derive(Clone, Debug, Default)]
pub(super) struct Many(Arc<Vec<Value>>);

impl std::ops::Deref for Many {
    type Target = Vec<Value>;
    fn deref(&self) -> &Vec<Value> {
        &self.0
    }
}

impl From<Vec<Value>> for Many {
    fn from(values: Vec<Value>) -> Self {
        Self(Arc::new(values))
    }
}

impl Many {
    /// Whether changing it copies it first.
    pub fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    pub fn change(&mut self) -> &mut Vec<Value> {
        Arc::make_mut(&mut self.0)
    }
}

/// A program can put values into each other as deep as it likes, and letting go of one inside of the other would use up the stack.
impl Drop for Many {
    fn drop(&mut self) {
        let Some(values) = Arc::get_mut(&mut self.0) else {
            return;
        };
        if !values.iter().any(Value::holds_others) {
            return;
        }
        let mut open = std::mem::take(values);
        while let Some(value) = open.pop() {
            value.take_apart(&mut open);
        }
    }
}

/// Values further inside than this are not written down, because no pass expects expressions like that.
const DEEPEST: u32 = 100;

impl Value {
    pub fn text(text: impl AsRef<str>) -> Self {
        Self::Str(text.as_ref().into())
    }

    pub fn list(items: Vec<Self>) -> Self {
        Self::List(items.into())
    }

    pub fn bytes(bytes: &[u8]) -> Self {
        Self::list(bytes.iter().map(|byte| Self::Int((*byte).into())).collect())
    }

    /// The items of a set, of which equal ones count once.
    pub fn set(items: impl IntoIterator<Item = Self>) -> Self {
        let mut set = Keyed::default();
        for item in items {
            if set.find(&item).is_none() {
                set.insert(item, ());
            }
        }
        Self::Set(Arc::new(set))
    }

    /// What a `for` goes through.
    pub fn items(&self) -> Option<Vec<Self>> {
        Some(match self {
            Self::List(items) => items.to_vec(),
            Self::Set(items) => items.iter().map(|(item, ())| item.clone()).collect(),
            Self::Str(text) => text.chars().map(Self::Char).collect(),
            Self::Map(map) => {
                let pairs = map.iter();
                let pairs = pairs.map(|(k, v)| Self::Parts(vec![k.clone(), v.clone()].into()));
                pairs.collect()
            }
            _ => return None,
        })
    }

    pub fn option(value: Option<Self>) -> Self {
        value.map_or(Self::None, |v| Self::Some(Arc::new(v)))
    }

    fn holds_others(&self) -> bool {
        matches!(
            self,
            Self::Parts(_)
                | Self::Variant(..)
                | Self::Some(_)
                | Self::List(_)
                | Self::Set(_)
                | Self::Map(_)
                | Self::Func(..)
        )
    }

    /// Lets go of a value. Those in it that nobody else has are left in `open`.
    fn take_apart(mut self, open: &mut Vec<Self>) {
        match &mut self {
            Self::Parts(many)
            | Self::Variant(_, many)
            | Self::List(many)
            | Self::Func(_, many, _) => {
                if let Some(values) = Arc::get_mut(&mut many.0) {
                    open.append(values);
                }
            }
            Self::Set(set) => {
                if let Some(set) = Arc::get_mut(set) {
                    open.extend(set.take().into_iter().map(|(key, ())| key));
                }
            }
            Self::Map(map) => {
                if let Some(map) = Arc::get_mut(map) {
                    open.extend(map.take().into_iter().flat_map(|(key, value)| [key, value]));
                }
            }
            Self::Some(value) => {
                if let Some(value) = Arc::get_mut(value) {
                    open.push(std::mem::replace(value, Self::Void));
                }
            }
            _ => {}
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
            // Functions can't be keys.
            Self::Map(entries) => entries.iter().all(|(_, v)| v.is_data()),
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

    /// Whether `test` is true for this value or one in it.
    pub fn has(&self, test: &mut dyn FnMut(&Self) -> bool) -> bool {
        let mut open = vec![self];
        while let Some(value) = open.pop() {
            if test(value) {
                return true;
            }
            match value {
                Self::Parts(parts)
                | Self::Variant(_, parts)
                | Self::List(parts)
                | Self::Func(_, parts, _) => open.extend(parts.iter()),
                Self::Some(value) => open.push(value),
                Self::Set(items) => open.extend(items.iter().map(|(item, ())| item)),
                Self::Map(entries) => {
                    open.extend(entries.iter().flat_map(|(key, value)| [key, value]));
                }
                _ => {}
            }
        }
        false
    }

    /// How many expressions it takes to write this down, or `None` when it's more than `most` or they would be too deep inside each other.
    pub fn size(&self, most: usize) -> Option<usize> {
        let mut left = most;
        self.count(&mut left, DEEPEST).then(|| most - left)
    }

    fn count(&self, left: &mut usize, deep: u32) -> bool {
        let own = match self {
            Self::Str(s) => size_of_text(s),
            _ => 1,
        };
        let (Some(rest), Some(deep)) = (left.checked_sub(own), deep.checked_sub(1)) else {
            return false;
        };
        *left = rest;
        match self {
            Self::Parts(parts)
            | Self::Variant(_, parts)
            | Self::List(parts)
            | Self::Func(_, parts, _) => parts.iter().all(|p| p.count(left, deep)),
            Self::Some(v) => v.count(left, deep),
            Self::Set(items) => items.iter().all(|(k, ())| k.count(left, deep)),
            Self::Map(entries) => entries
                .iter()
                .all(|(k, v)| k.count(left, deep) && v.count(left, deep)),
            _ => true,
        }
    }
}

/// What a text counts in the size of a value.
pub(super) fn size_of_text(text: &str) -> usize {
    1 + text.len() / 32
}

/// The value of an expression made only of constants and function values.
pub(super) fn from_expr(program: &Program, e: &Expr) -> Option<Value> {
    from_expr_with(program, e, &|_| None)
}

/// The value of what a file gives, which can also have calls in it that open others, or that give the address of a picture.
pub(super) fn from_file(program: &Program, e: &Expr) -> Option<Value> {
    let is_address = |func: FuncId| match &program.funcs[func].body {
        FuncBody::Intrinsic(name) => name.as_str() == "asset_address",
        _ => false,
    };
    from_expr_with(program, e, &|e| match &e.kind {
        ExprKind::Call(func, types, args) if types.is_empty() => match &args[..] {
            [path] => match &path.kind {
                ExprKind::Const(Const::Str(path)) if is_address(*func) => {
                    Some(Value::Str(path.as_str().into()))
                }
                ExprKind::Const(Const::Str(path)) => Some(Value::File(*func, path.as_str().into())),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

/// `other` gives the value of an expression that isn't a constant.
fn from_expr_with(
    program: &Program,
    e: &Expr,
    other: &dyn Fn(&Expr) -> Option<Value>,
) -> Option<Value> {
    let from_expr = |e: &Expr| from_expr_with(program, e, other);
    let all = |es: &[Expr]| es.iter().map(from_expr).collect::<Option<Vec<_>>>();
    Some(match &e.kind {
        ExprKind::Const(c) => from_const(program, c, e.ty),
        ExprKind::None => Value::None,
        ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v) => {
            Value::Some(Arc::new(from_expr(v)?))
        }
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) => Value::Parts(all(parts)?.into()),
        ExprKind::Variant(case, parts) => Value::Variant(*case, all(parts)?.into()),
        ExprKind::Convert(Conversion::Refine, v) => from_expr(v)?,
        ExprKind::Closure(func, captures) => {
            Value::Func(*func, all(captures)?.into(), Arc::default())
        }
        ExprKind::List(items) if is_set(program, e.ty) => Value::set(all(items)?),
        ExprKind::List(items) => Value::list(all(items)?),
        ExprKind::Map(entries) => {
            let entries = entries
                .iter()
                .map(|(k, v)| Some((from_expr(k)?, from_expr(v)?)));
            Value::Map(Arc::new(entries.collect::<Option<_>>()?))
        }
        _ => return other(e),
    })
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
        Const::Bytes(bytes) => Value::bytes(bytes),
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
        (Value::List(items), Ty::List(item)) => {
            e(ExprKind::List(each(items, &mut std::iter::repeat(*item))?))
        }
        (Value::Set(items), Ty::Set(item)) => {
            let items = items
                .iter()
                .map(|(k, ())| to_expr(program, k, *item, span))
                .collect::<Option<_>>()?;
            e(ExprKind::List(items))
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
        // One from generic code can't say what the type parameters are there.
        (Value::Func(func, captures, types), Ty::Func { .. }) if types.is_empty() => {
            let locals = &program.funcs[*func].locals.raw;
            if locals.len() < captures.len() {
                return None;
            }
            let captures = each(captures, &mut locals.iter().map(|l| l.ty))?;
            e(ExprKind::Closure(*func, captures))
        }
        (Value::File(func, path), Ty::Opaque(_)) => {
            let path = ExprKind::Const(Const::Str(Symbol::new(path)));
            let path = Expr::new(path, TypeTable::STR, span);
            e(ExprKind::Call(*func, Vec::new(), vec![path]))
        }
        _ => None,
    }
}

/// Whether this is a constant that costs nothing to repeat.
pub(super) fn is_scalar(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(Const::Bytes(_)) => false,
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
