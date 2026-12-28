//! `Binary` of `std.binary` for structs, tuples and enums with numbers: the functions are made here, part by part. Numbers and `bool` have theirs from
//! the library.

use mosaic_base::{BitSet, Diagnostic, Span, Symbol};

use super::{Args, Mono};
use crate::{
    Arm, BinaryOp, Const, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, IntTy, Local,
    LocalId, Pattern, PatternVar, TraitId, Ty, TyId, TypeTable, print,
};

/// The functions of the trait, by their places in it.
const SIZE: u32 = 0;
const WRITE: u32 = 1;
const CHECK: u32 = 2;
const READ: u32 = 3;
const NO_SUCH_NUMBER: u32 = 4;
const WRITE_ITEMS: u32 = 5;
const CHECK_ITEMS: u32 = 6;
const READ_ITEMS: u32 = 7;
/// How many there are. Those from the fifth on have a body in the trait.
const COUNT: usize = 8;

/// What a type consists of.
enum Shape {
    /// A number or a `bool`, with its size.
    Simple(i128),
    /// The fields of a struct, with their names, or the parts of a tuple.
    Parts(Vec<(Option<Symbol>, TyId)>),
    /// `T[4]`: the type of its items, and how many there are.
    Items(TyId, u32),
    /// An enum: its name, the type of its numbers, and these.
    Numbers(Symbol, IntTy, Vec<i128>),
}

impl Mono<'_> {
    /// Whether this is the trait of the library. A program can have one with the same name.
    pub(super) fn is_binary(&self, of: TraitId) -> bool {
        let declared = &self.old.traits[of];
        declared.name == "Binary"
            && declared.methods.len() == COUNT
            && self.old.funcs[declared.methods[0]].name == "Binary.binary_size"
    }

    fn shape(&mut self, ty: TyId, at: Span) -> Option<Shape> {
        Some(match self.new.types.get(ty).clone() {
            Ty::Bool => Shape::Simple(1),
            Ty::Int(kind) => Shape::Simple(i128::from(kind.bits() / 8)),
            Ty::Float => Shape::Simple(8),
            Ty::Float32 => Shape::Simple(4),
            Ty::Tuple(parts) => Shape::Parts(parts.into_iter().map(|ty| (None, ty)).collect()),
            // The new struct may not have its fields yet.
            Ty::Struct(id, _) => {
                let (old, params, _) = self.origins.structs[id].clone();
                let args = Args {
                    params,
                    self_ty: None,
                };
                let fields = self.old.structs[old].fields.iter();
                let fields: Vec<_> = fields.map(|field| (field.name, field.ty)).collect();
                let parts = fields.into_iter();
                Shape::Parts(
                    parts
                        .map(|(name, ty)| (Some(name), self.ty(ty, &args, at)))
                        .collect(),
                )
            }
            Ty::Enum(id, _) => {
                let old = &self.old.enums[self.origins.enums[id].0];
                let (kind, numbers) = old.numbers.clone()?;
                Shape::Numbers(old.name, kind, numbers)
            }
            Ty::Refined(id) => {
                let refined = &self.new.refined[id];
                match (self.new.types.get(refined.base), refined.count) {
                    (Ty::List(item), Some(count)) => Shape::Items(*item, count),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// How many bytes a value of a type takes, if all values take the same. It counts up to one more than the largest `int`.
    pub(super) fn binary_size(&mut self, ty: TyId, at: Span) -> Option<i128> {
        let size = match self.shape(ty, at)? {
            Shape::Simple(size) => size,
            Shape::Numbers(_, kind, _) => i128::from(kind.bits() / 8),
            Shape::Items(item, count) => {
                let item = self.binary_size(item, at)?;
                item.saturating_mul(count.into())
            }
            Shape::Parts(parts) => {
                let mut all: i128 = 0;
                for (_, ty) in parts {
                    all = all.saturating_add(self.binary_size(ty, at)?);
                }
                all
            }
        };
        let (_, largest) = IntTy::I32.range();
        Some(size.min(largest + 1))
    }

    /// Whether some bytes are no value of a type. The others need no code that looks for it.
    fn can_be_wrong(&mut self, ty: TyId, at: Span) -> bool {
        match self.shape(ty, at) {
            Some(Shape::Simple(_)) => *self.new.types.get(ty) == Ty::Bool,
            Some(Shape::Parts(parts)) => parts.into_iter().any(|(_, ty)| self.can_be_wrong(ty, at)),
            Some(Shape::Items(item, _)) => self.can_be_wrong(item, at),
            Some(Shape::Numbers(..)) | None => true,
        }
    }

    /// Makes one of the functions for a type that isn't a number.
    pub(super) fn binary(
        &mut self,
        of: TraitId,
        method: u32,
        ty: TyId,
        at: Span,
    ) -> Option<FuncId> {
        let shape = self.shape(ty, at)?;
        let (_, largest) = IntTy::I32.range();
        if self.binary_size(ty, at)? > largest {
            // The checker says it of types that it knows. This one is made from type parameters.
            let shown = print::ty(&self.new, ty);
            self.fail(Diagnostic::error(
                "binary.type",
                at,
                format!("a value of `{shown}` takes more than {largest} bytes"),
            ));
        }
        let declared = self.old.traits[of].methods[method as usize];
        let args = Args {
            params: Vec::new(),
            self_ty: Some(ty),
        };
        if method >= NO_SUCH_NUMBER {
            return Some(self.func_id(declared, &args, at));
        }
        let old = &self.old.funcs[declared];
        let (old_ret, count) = (old.ret, old.params);
        let mut locals = old.locals.clone();
        locals.raw.truncate(count as usize);
        for local in &mut locals.raw {
            local.ty = self.ty(local.ty, &args, at);
            local.span = at;
        }
        let ret = self.ty(old_ret, &args, at);
        let name = old_name(&self.old.funcs[declared].name);
        let id = self.new.funcs.push(Func {
            name: format!("{}.{name}", print::ty(&self.new, ty))
                .as_str()
                .into(),
            span: at,
            owner: None,
            generics: Vec::new(),
            locals,
            captures: 0,
            params: count,
            defaults: Vec::new(),
            inout_self: false,
            ret,
            is_async: false,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: true,
        });
        self.made.insert((of, method, ty), id);
        let types = self.new.funcs[id].locals.iter().map(|local| local.ty);
        let make = Make {
            of,
            ty,
            ret,
            at,
            func: id,
            params: types.collect(),
        };
        let body = match method {
            SIZE => {
                let size = self.binary_size(ty, at)?;
                make.e(ExprKind::Const(Const::Int(size)), ret)
            }
            WRITE => self.write_binary(&make, shape),
            CHECK => self.check_binary(&make, shape),
            READ => self.read_binary(&make, shape),
            _ => return None,
        };
        self.new.funcs[id].body = FuncBody::Expr(body);
        Some(id)
    }

    /// `write_binary(self, out, order)`: each part writes behind what the parts before have written.
    fn write_binary(&mut self, make: &Make, shape: Shape) -> Expr {
        let mut out = make.param(1);
        let value = make.param(0);
        match shape {
            Shape::Simple(_) => {}
            Shape::Parts(parts) => {
                for (i, (_, ty)) in parts.into_iter().enumerate() {
                    let part = ExprKind::Field(Box::new(value.clone()), i as u32);
                    let values = vec![make.e(part, ty), out, make.param(2)];
                    out = self.binary_call(make, WRITE, ty, values, make.ret);
                }
            }
            Shape::Items(item, _) => {
                let base = self.new.types.intern(Ty::List(item));
                let values = vec![self.unrefined(value, base), out, make.param(2)];
                out = self.binary_call(make, WRITE_ITEMS, item, values, make.ret);
            }
            Shape::Numbers(_, kind, numbers) => {
                let ty = self.new.types.intern(Ty::Int(kind));
                let arms = numbers.into_iter().enumerate().map(|(i, number)| Arm {
                    pattern: Pattern::Variant(i as u32, Vec::new()),
                    guard: None,
                    body: make.e(ExprKind::Const(Const::Int(number)), ty),
                });
                let number = make.e(ExprKind::Match(Box::new(value), arms.collect()), ty);
                let values = vec![number, out, make.param(2)];
                out = self.binary_call(make, WRITE, ty, values, make.ret);
            }
        }
        out
    }

    /// `check_binary(name, data, at, order)`: the first mistake of a part.
    fn check_binary(&mut self, make: &Make, shape: Shape) -> Expr {
        let nothing = make.e(ExprKind::None, make.ret);
        match shape {
            Shape::Simple(_) => nothing,
            Shape::Items(item, _) if !self.can_be_wrong(item, make.at) => nothing,
            Shape::Items(item, count) => {
                let count = ExprKind::Const(Const::Int(count.into()));
                let mut values = vec![make.param(0), make.e(count, TypeTable::INT)];
                values.extend((1..4).map(|i| make.param(i)));
                self.binary_call(make, CHECK_ITEMS, item, values, make.ret)
            }
            Shape::Parts(parts) => {
                let mut places = Vec::new();
                let mut place = 0;
                for (name, ty) in parts {
                    if self.can_be_wrong(ty, make.at) {
                        places.push((name, ty, place));
                    }
                    place += self.binary_size(ty, make.at).unwrap_or(0);
                }
                let mut body = nothing;
                for (i, (name, ty, place)) in places.into_iter().rev().enumerate() {
                    let name = match name {
                        Some(name) => {
                            let name = Const::Str(Symbol::new(&format!("`{name}`")));
                            make.e(ExprKind::Const(name), TypeTable::STR)
                        }
                        None => make.param(0),
                    };
                    let values = vec![name, make.param(1), make.place(2, place), make.param(3)];
                    let call = self.binary_call(make, CHECK, ty, values, make.ret);
                    if i == 0 {
                        body = call;
                        continue;
                    }
                    let error = self.binary_local(make, "error", make.ret);
                    let found = make.e(ExprKind::Local(error), make.ret);
                    let arms = vec![
                        arm(Pattern::None, body),
                        arm(Pattern::Bind(PatternVar::Local(error)), found),
                    ];
                    body = make.e(ExprKind::Match(Box::new(call), arms), make.ret);
                }
                body
            }
            Shape::Numbers(name, kind, numbers) => {
                let ty = self.new.types.intern(Ty::Int(kind));
                let values = vec![make.param(1), make.param(2), make.param(3)];
                let read = self.binary_call(make, READ, ty, values, ty);
                let number = self.binary_local(make, "number", ty);
                let text = make.e(ExprKind::Local(number), ty);
                let text = ExprKind::Convert(Conversion::ToString, Box::new(text));
                let text = make.e(text, TypeTable::STR);
                let reason = Const::Str(Symbol::new(&format!("no `{name}` has this number")));
                let reason = make.e(ExprKind::Const(reason), TypeTable::STR);
                let values = vec![make.param(0), text, reason, make.param(2)];
                let error = self.binary_call(make, NO_SUCH_NUMBER, make.ty, values, make.ret);
                let known = numbers.into_iter().map(|n| Pattern::Const(Const::Int(n)));
                let arms = vec![
                    arm(Pattern::Or(known.collect()), nothing),
                    arm(Pattern::Bind(PatternVar::Local(number)), error),
                ];
                make.e(ExprKind::Match(Box::new(read), arms), make.ret)
            }
        }
    }

    /// `read_binary(data, at, order)`, after `check_binary` has found nothing.
    fn read_binary(&mut self, make: &Make, shape: Shape) -> Expr {
        match shape {
            Shape::Simple(_) => make.param(0),
            Shape::Parts(parts) => {
                let mut place = 0;
                let is_struct = matches!(self.new.types.get(make.ty), Ty::Struct(..));
                let mut values = Vec::with_capacity(parts.len());
                for (_, ty) in parts {
                    let from = vec![make.param(0), make.place(1, place), make.param(2)];
                    values.push(self.binary_call(make, READ, ty, from, ty));
                    place += self.binary_size(ty, make.at).unwrap_or(0);
                }
                let kind = match is_struct {
                    true => ExprKind::Struct(values),
                    false => ExprKind::Tuple(values),
                };
                make.e(kind, make.ty)
            }
            Shape::Items(item, count) => {
                let base = self.new.types.intern(Ty::List(item));
                let count = ExprKind::Const(Const::Int(count.into()));
                let mut values = vec![make.e(count, TypeTable::INT)];
                values.extend((0..3).map(|i| make.param(i)));
                let items = self.binary_call(make, READ_ITEMS, item, values, base);
                make.e(
                    ExprKind::Convert(Conversion::Refine, Box::new(items)),
                    make.ty,
                )
            }
            Shape::Numbers(_, kind, numbers) => {
                let ty = self.new.types.intern(Ty::Int(kind));
                let from = vec![make.param(0), make.param(1), make.param(2)];
                let read = self.binary_call(make, READ, ty, from, ty);
                let last = numbers.len() - 1;
                let arms = numbers.into_iter().enumerate().map(|(i, number)| {
                    let pattern = match i == last {
                        true => Pattern::Any,
                        false => Pattern::Const(Const::Int(number)),
                    };
                    arm(
                        pattern,
                        make.e(ExprKind::Variant(i as u32, Vec::new()), make.ty),
                    )
                });
                make.e(ExprKind::Match(Box::new(read), arms.collect()), make.ty)
            }
        }
    }

    fn binary_call(
        &mut self,
        make: &Make,
        method: u32,
        ty: TyId,
        values: Vec<Expr>,
        ret: TyId,
    ) -> Expr {
        let (func, _) = self.implementation(make.of, &[], method, ty, &[], make.at);
        make.e(ExprKind::Call(func, Vec::new(), values), ret)
    }

    fn binary_local(&mut self, make: &Make, name: &str, ty: TyId) -> LocalId {
        self.new.funcs[make.func].locals.push(Local {
            name: name.into(),
            ty,
            mutable: false,
            span: make.at,
        })
    }
}

/// The function being made.
struct Make {
    of: TraitId,
    ty: TyId,
    ret: TyId,
    at: Span,
    func: FuncId,
    params: Vec<TyId>,
}

impl Make {
    fn e(&self, kind: ExprKind, ty: TyId) -> Expr {
        Expr::new(kind, ty, self.at)
    }

    fn param(&self, index: usize) -> Expr {
        self.e(ExprKind::Local(LocalId(index as u32)), self.params[index])
    }

    /// So many bytes behind the place that a parameter holds.
    fn place(&self, index: usize, by: i128) -> Expr {
        let from = self.param(index);
        if by == 0 {
            return from;
        }
        let by = self.e(ExprKind::Const(Const::Int(by)), from.ty);
        let ty = from.ty;
        self.e(
            ExprKind::Binary(BinaryOp::Add, Box::new(from), Box::new(by)),
            ty,
        )
    }
}

fn arm(pattern: Pattern, body: Expr) -> Arm {
    Arm {
        pattern,
        guard: None,
        body,
    }
}

/// `binary_size` of `Binary.binary_size`.
fn old_name(name: &Symbol) -> &str {
    name.as_str().rsplit('.').next().unwrap_or_default()
}
