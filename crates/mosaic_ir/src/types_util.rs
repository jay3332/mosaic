//! Relations between types that several passes need.

use std::collections::HashSet;

use crate::effects::acts;
use crate::visit::{Visitor, read};
use crate::{BinaryOp, Conversion, Dim, OpaqueId, Program, Ty, TyId, TypeTable};

/// What type parameters stand for at a use of something generic, as seen from the code that uses it.
///
/// The type parameters of a function start with those of what it is declared in: the component that owns it, the type or
/// implementation it is a method of. Code inside of the same declaration may leave those out, in which case they stand for
/// themselves.
#[derive(Clone, Copy)]
pub(crate) struct Env<'a> {
    /// This many parameters stand for themselves.
    pub same: u32,
    /// Types for the parameters after those.
    pub args: &'a [TyId],
    /// The type that `Self` stands for, unless it is itself.
    pub self_ty: Option<TyId>,
}

impl<'a> Env<'a> {
    /// Everything stands for itself.
    pub const SAME: Env<'static> = Env {
        same: u32::MAX,
        args: &[],
        self_ty: None,
    };

    /// Type arguments for all parameters.
    pub const fn of(args: &'a [TyId]) -> Self {
        Self {
            same: 0,
            args,
            self_ty: None,
        }
    }

    /// The environment for using something with `declared` parameters from code with `enclosing` ones, or `None` when the number of
    /// arguments is wrong.
    pub fn for_use(declared: usize, args: &'a [TyId], enclosing: usize) -> Option<Self> {
        let left_out = declared.checked_sub(args.len())?;
        (left_out <= enclosing).then_some(Self {
            same: left_out as u32,
            args,
            self_ty: None,
        })
    }
}

/// Whether a type says something about type parameters.
pub(crate) fn is_generic(types: &TypeTable, ty: TyId) -> bool {
    struct Generic<'a>(&'a TypeTable, bool);
    impl Visitor for Generic<'_> {
        fn ty(&mut self, ty: &TyId) {
            let ty = self.0.get(*ty);
            self.1 |= matches!(ty, Ty::Param(..) | Ty::SelfTy | Ty::Infer(_));
            read::walk_ty(self, ty);
        }
    }
    let mut generic = Generic(types, false);
    generic.ty(&ty);
    generic.1
}

/// Whether `actual` is the type that `pattern` is in `env`.
pub(crate) fn matches(program: &Program, pattern: TyId, env: Env<'_>, actual: TyId) -> bool {
    let all = |a: &[TyId], b: &[TyId]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| matches(program, *a, env, *b))
    };
    let actual_ty = program.types.get(actual);
    match program.types.get(pattern) {
        Ty::Param(i, _) if *i < env.same => matches!(actual_ty, Ty::Param(j, _) if i == j),
        Ty::Param(i, _) => env.args.get((*i - env.same) as usize) == Some(&actual),
        Ty::SelfTy => match env.self_ty {
            Some(ty) => ty == actual,
            None => pattern == actual,
        },
        Ty::Optional(a) => matches!(actual_ty, Ty::Optional(b) if matches(program, *a, env, *b)),
        Ty::List(a) => matches!(actual_ty, Ty::List(b) if matches(program, *a, env, *b)),
        Ty::Set(a) => matches!(actual_ty, Ty::Set(b) if matches(program, *a, env, *b)),
        Ty::Task(a) => matches!(actual_ty, Ty::Task(b) if matches(program, *a, env, *b)),
        Ty::Map(k, v) => {
            matches!(actual_ty, Ty::Map(l, w) if matches(program, *k, env, *l) && matches(program, *v, env, *w))
        }
        Ty::Tuple(a) => matches!(actual_ty, Ty::Tuple(b) if all(a, b)),
        Ty::Struct(id, a) => matches!(actual_ty, Ty::Struct(other, b) if id == other && all(a, b)),
        Ty::Enum(id, a) => matches!(actual_ty, Ty::Enum(other, b) if id == other && all(a, b)),
        Ty::Func {
            is_async,
            params,
            ret,
        } => {
            matches!(actual_ty, Ty::Func { is_async: b, params: q, ret: r }
                if is_async == b && all(params, q) && matches(program, *ret, env, *r))
        }
        // Their type arguments are only in their names, where `mono` doesn't replace parameters.
        Ty::Opaque(a) => matches!(actual_ty, Ty::Opaque(b)
            if a == b || base_name(program, *a).is_some_and(|name| Some(name) == base_name(program, *b))),
        _ => pattern == actual,
    }
}

/// `Lanes` for `Lanes<T>`.
fn base_name(program: &Program, id: OpaqueId) -> Option<&str> {
    let name = program.opaques[id].name.as_str();
    name.split_once('<').map(|(name, _)| name)
}

/// The type below any refinements.
pub(crate) fn underlying(program: &Program, mut ty: TyId) -> TyId {
    // A refinement of itself is reported by the validator and must not hang here.
    for _ in 0..=program.refined.len() {
        match program.types.get(ty) {
            Ty::Refined(id) => ty = program.refined[*id].base,
            _ => break,
        }
    }
    ty
}

/// Whether `==` works on values of this type: it holds no functions, views or handles.
pub(crate) fn equatable(program: &Program, ty: TyId) -> bool {
    fn go(program: &Program, ty: TyId, seen: &mut Vec<TyId>) -> bool {
        if seen.contains(&ty) {
            return true;
        }
        seen.push(ty);
        match program.types.get(ty) {
            Ty::Func { .. } | Ty::View | Ty::Task(_) | Ty::Service(..) | Ty::Rendered(_) => false,
            // Pictures compare by where they come from. Other handles have no equality, but there is no way to tell from the IR.
            Ty::Opaque(_) => true,
            Ty::Optional(a) | Ty::List(a) | Ty::Set(a) => go(program, *a, seen),
            Ty::Map(a, b) => go(program, *a, seen) && go(program, *b, seen),
            Ty::Tuple(parts) => parts.iter().all(|p| go(program, *p, seen)),
            Ty::Struct(id, args) => {
                args.iter().all(|a| go(program, *a, seen))
                    && program.structs[*id]
                        .fields
                        .iter()
                        .all(|f| go(program, f.ty, seen))
            }
            Ty::Enum(id, args) => {
                args.iter().all(|a| go(program, *a, seen))
                    && program.enums[*id]
                        .cases
                        .iter()
                        .flat_map(|c| &c.payload)
                        .all(|(_, p)| go(program, *p, seen))
            }
            Ty::Refined(id) => go(program, program.refined[*id].base, seen),
            _ => true,
        }
    }
    go(program, ty, &mut Vec::new())
}

impl Program {
    /// Whether a value of this type can be a function, or have one somewhere inside.
    pub fn can_hold_functions(&self, ty: TyId) -> bool {
        self.holds(ty, &mut |ty| matches!(self.types.get(ty), Ty::Func { .. }))
    }

    /// Whether two values of this type can be found to be the same: functions and views never are, nor anything that has some inside.
    pub fn can_be_compared(&self, ty: TyId) -> bool {
        !self.holds(ty, &mut |ty| {
            matches!(self.types.get(ty), Ty::Func { .. } | Ty::View)
        })
    }

    /// Whether there can be a function in a value of this type that does more than compute: only the types `(…) -> void` and `async (…) -> T`
    /// allow effects, and a function that gives a view gives its handlers with it.
    pub fn can_hold_actions(&self, ty: TyId) -> bool {
        self.holds(ty, &mut |ty| {
            acts(self, ty) || *self.types.get(ty) == Ty::View
        })
    }

    /// Whether a value of this type can have one of a type in it that is `wanted`. What a function gives counts as in it.
    pub(crate) fn holds(&self, ty: TyId, wanted: &mut dyn FnMut(TyId) -> bool) -> bool {
        let mut open = vec![ty];
        let mut seen = HashSet::new();
        while let Some(ty) = open.pop() {
            if !seen.insert(ty) {
                continue;
            }
            if wanted(ty) {
                return true;
            }
            match self.types.get(ty) {
                Ty::Func { ret, .. } => open.push(*ret),
                Ty::Optional(inner) | Ty::List(inner) | Ty::Set(inner) => open.push(*inner),
                Ty::Map(key, value) => open.extend([key, value]),
                Ty::Tuple(parts) => open.extend(parts),
                Ty::Struct(id, args) => {
                    open.extend(args);
                    open.extend(self.structs[*id].fields.iter().map(|field| field.ty));
                }
                Ty::Enum(id, args) => {
                    open.extend(args);
                    let cases = self.enums[*id].cases.iter();
                    open.extend(cases.flat_map(|case| &case.payload).map(|(_, ty)| *ty));
                }
                Ty::Refined(id) => open.push(self.refined[*id].base),
                _ => {}
            }
        }
        false
    }
}

/// Whether `<` works on values of this type without a trait.
pub(crate) fn ordered(program: &Program, ty: TyId) -> bool {
    match program.types.get(underlying(program, ty)) {
        Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char | Ty::Str | Ty::Bool => true,
        Ty::Tuple(parts) => parts.iter().all(|p| ordered(program, *p)),
        _ => false,
    }
}

/// The type of `a op b`, or `None` when the operator doesn't work on these types.
pub(crate) fn binary_type(program: &Program, op: BinaryOp, a: TyId, b: TyId) -> Option<TyId> {
    use BinaryOp::*;
    let ty = program.types.get(a);
    let int = matches!(ty, Ty::Int(_));
    let float = matches!(ty, Ty::Float | Ty::Float32);
    let dim = matches!(ty, Ty::Dim(_));
    match op {
        Eq | Ne => (a == b && equatable(program, a)).then_some(TypeTable::BOOL),
        Lt | Le | Gt | Ge => (a == b && ordered(program, a)).then_some(TypeTable::BOOL),
        Add | Sub | Rem => (a == b && (int || float || dim)).then_some(a),
        Mul | Div if a == b && (int || float) => Some(a),
        Mul | Div if dim && b == TypeTable::FLOAT => Some(a),
        Div if dim && a == b => Some(TypeTable::FLOAT),
        Mul | Div => None,
        BitAnd | BitOr | BitXor => (a == b && int).then_some(a),
        Shl | Shr => (int && b == TypeTable::INT).then_some(a),
    }
}

/// Whether this conversion goes from `from` to `to`.
pub(crate) fn converts(program: &Program, c: Conversion, from: TyId, to: TyId) -> bool {
    let (a, b) = (program.types.get(from), program.types.get(to));
    let plain_dim = |ty: &Ty| matches!(ty, Ty::Dim(d) if *d != Dim::Bytes);
    match c {
        Conversion::IntToInt => matches!((a, b), (Ty::Int(_), Ty::Int(_))),
        Conversion::IntToFloat => matches!((a, b), (Ty::Int(_), Ty::Float | Ty::Float32)),
        Conversion::FloatToFloat => {
            matches!((a, b), (Ty::Float, Ty::Float32) | (Ty::Float32, Ty::Float))
        }
        Conversion::Retag => {
            let is_view = |ty: &Ty| {
                matches!(ty, Ty::Opaque(id)
                    if program.opaques[*id].name.as_str().starts_with("TestView<"))
            };
            (plain_dim(a) && *b == Ty::Float)
                || (*a == Ty::Float && plain_dim(b))
                || (matches!(a, Ty::Rendered(_)) && is_view(b))
        }
        Conversion::FromNever => *a == Ty::Never,
        Conversion::Refine => {
            matches!(a, Ty::Refined(id) if program.refined[*id].base == to)
                || matches!(b, Ty::Refined(id) if program.refined[*id].base == from)
        }
        Conversion::ToString => {
            to == TypeTable::STR
                && matches!(
                    program.types.get(underlying(program, from)),
                    Ty::Bool
                        | Ty::Char
                        | Ty::Str
                        | Ty::Color
                        | Ty::Int(_)
                        | Ty::Float
                        | Ty::Float32
                        | Ty::Dim(_)
                )
        }
        Conversion::TextView => from == TypeTable::STR && to == TypeTable::VIEW,
        Conversion::Wrap => matches!(b, Ty::Optional(inner) if *inner == from),
    }
}
