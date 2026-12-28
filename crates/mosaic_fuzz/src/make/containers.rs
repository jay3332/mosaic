//! Expressions for optionals, lists, sets and maps, from what the library has for them.

use std::rc::Rc;

use super::Gen;
use super::expr::boxed;
use crate::ast::*;
use crate::value::Value;

impl Gen {
    pub(super) fn optional_expr(&mut self, inner: &Type, ty: &Type, d: u32) -> Option<Expr> {
        let list_of = inner.clone().list();
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let l = has.lambdas;
        Some(
            match self.rng.weighted([
                8,
                6,
                n(l, 5),
                n(l, 4),
                n(has.keyed, 5),
                4,
                n(has.results, 3),
                n(l, 3),
                3,
                2,
            ]) {
                0 => {
                    let value = self.expr(inner, d);
                    self.convert(value, ty)
                }
                1 => {
                    let on = self.alone_of(&list_of, d);
                    match self.rng.below(3) {
                        0 => self.lib_value(on, "first", ty.clone()),
                        1 => self.lib_value(on, "last", ty.clone()),
                        _ => {
                            let at = self.expr(&INT, d.min(1));
                            self.lib(on, "get", vec![at], ty.clone())
                        }
                    }
                }
                2 => {
                    let on = self.alone_of(&list_of, d);
                    if self.chance(50) {
                        let test = self.test(inner, d);
                        self.lib(on, "find", vec![test], ty.clone())
                    } else {
                        let key = self.matching_type(|g, t| {
                            g.is_comparable(t) && !matches!(t, Type::Tuple(_) | Type::Float32)
                        });
                        let key = self.lambda(std::slice::from_ref(inner), &key, d, true);
                        let key = self.with_types(key);
                        self.lib_either(on, ["min_by", "max_by"], vec![key], ty.clone())
                    }
                }
                3 => {
                    let from = self.near_type(1);
                    let on = self.alone_of(&from.clone().optional(), d);
                    let change = self.lambda(&[from], inner, d, true);
                    // An optional that the function gives isn't put into another one.
                    let of = match inner {
                        Type::Optional(_) => inner,
                        _ => ty,
                    };
                    let mapped = self.lib(on, "map", vec![change], of.clone());
                    self.convert(mapped, ty)
                }
                4 => {
                    let key = self.key_type();
                    let on =
                        self.alone_of(&Type::Map(Rc::new(key.clone()), Rc::new(inner.clone())), d);
                    let key = self.expr(&key, d.min(1));
                    Expr::new(Kind::Index(boxed(on), boxed(key)), ty.clone())
                }
                5 => return self.chain(ty, d),
                6 => {
                    let error = self.plain_type();
                    let on = self.alone_of(&crate::program::result(inner.clone(), error), d);
                    self.lib_value(on, "value", ty.clone())
                }
                7 if *inner == INT => {
                    let (item, on) = self.any_list(d);
                    let test = self.test(&item, d);
                    self.lib(on, "find_index", vec![test], ty.clone())
                }
                8 if *inner == INT => {
                    let on = self.alone_of(&Type::Str, d);
                    let part = self.expr(&Type::Str, d.min(1));
                    self.lib(on, "index_of", vec![part], ty.clone())
                }
                _ => match inner {
                    Type::Int(IntKind::Int | IntKind::I64) | Type::Float => {
                        let text = self.expr(&Type::Str, d);
                        self.static_call(Some(inner.clone()), "parse", vec![text], ty.clone())
                    }
                    Type::Int(IntKind::U64) => return None,
                    Type::Int(_) => {
                        let value = self.expr(&Type::Int(IntKind::I64), d);
                        self.static_call(Some(inner.clone()), "from", vec![value], ty.clone())
                    }
                    Type::Str => {
                        let on = self.alone_of(&Type::Str, d);
                        let bytes =
                            self.lib(on, "to_bytes", Vec::new(), Type::Int(IntKind::U8).list());
                        let args = self.positions();
                        let cut = self.lib(bytes, "slice", args, Type::Int(IntKind::U8).list());
                        self.static_call(Some(Type::Str), "from_bytes", vec![cut], ty.clone())
                    }
                    _ => return None,
                },
            },
        )
    }

    /// `a?.b`, with more behind it.
    fn chain(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let hole = self.name();
        let Type::Optional(inner) = ty else {
            return None;
        };
        let of = self.near_type(2);
        let on = self.alone_of(&of.clone().optional(), d);
        let start = Expr::var(hole, of.clone());
        let mut rest = self.step(start, d)?;
        if matches!(&rest.kind, Kind::Index(on, _) if matches!(on.kind, Kind::Var(_))) {
            // After `?` a `[` would start something else.
            return None;
        }
        for _ in 0..2 {
            if rest.ty == **inner || rest.ty == *ty {
                break;
            }
            rest = self.step(rest, d)?;
        }
        (rest.ty == **inner && !matches!(rest.ty, Type::Optional(_)) || rest.ty == *ty)
            .then(|| Expr::new(Kind::Chain(boxed(on), hole, boxed(rest)), ty.clone()))
    }

    /// Something that comes after the `.` of a value.
    fn step(&mut self, on: Expr, d: u32) -> Option<Expr> {
        Some(match on.ty.clone() {
            Type::Str => match self.rng.below(4) {
                0 => self.lib_value(on, "count", INT),
                1 => self.lib(on, "upper", Vec::new(), Type::Str),
                2 => self
                    .lib(on, "is_empty", Vec::new(), Type::Bool)
                    .into_value(),
                _ => {
                    let args = self.positions();
                    self.lib(on, "slice", args, Type::Str)
                }
            },
            Type::List(item) => match self.rng.below(5) {
                0 => self.lib_value(on, "count", INT),
                1 => self.lib_value(on, "first", (*item).clone().optional()),
                2 => self.lib_value(on, "is_empty", Type::Bool),
                3 => Expr::new(Kind::Index(boxed(on), boxed(Expr::int(0))), (*item).clone()),
                _ => self.lib(on, "reversed", Vec::new(), Type::List(item)),
            },
            Type::Tuple(parts) => {
                let at = self.rng.below(parts.len());
                Expr::new(Kind::Part(boxed(on), at), parts[at].clone())
            }
            Type::Named(def, _) if let Some((item, count)) = self.fixed_list_of(def) => {
                match self.rng.below(5) {
                    0 => self.lib_value(on, "count", INT),
                    1 => self.lib_value(on, "last", item.optional()),
                    2 => self.lib(on, "reversed", Vec::new(), item.list()),
                    _ => {
                        let at = self.position_in(count, d);
                        Expr::new(Kind::Index(boxed(on), boxed(at)), item)
                    }
                }
            }
            Type::Named(def, args) => {
                let given: Vec<_> = self.p.types[def].params.iter().copied().zip(args).collect();
                match &self.p.types[def].shape {
                    Shape::Struct(fields) if !fields.is_empty() => {
                        let types: Vec<Type> = (fields.iter())
                            .map(|f| self.p.filled(&f.ty, &given))
                            .collect();
                        let at = self.rng.below(types.len());
                        Expr::new(Kind::Field(boxed(on), at), types[at].clone())
                    }
                    _ if self.is_plain_enum(def) && def >= crate::program::LIBRARY => {
                        self.lib_value(on, "name", Type::Str)
                    }
                    _ => return None,
                }
            }
            Type::Int(IntKind::Int) => match self.rng.below(2) {
                0 => {
                    let by = self.expr(&INT, d.min(1));
                    self.lib(on, "clamp", vec![Expr::int(-5), by], INT)
                }
                _ => self.lib(on, "sign", Vec::new(), INT),
            },
            _ => return None,
        })
    }

    /// The item and the count of a type that is a list with a fixed count.
    pub(super) fn fixed_list_of(&self, def: usize) -> Option<(Type, usize)> {
        let (item, count) = self.p.types[def].shape.fixed_list()?;
        Some((item.clone(), count))
    }

    /// The types of the lists with a fixed count, with their items.
    pub(super) fn fixed_lists(&self) -> Vec<(Type, Type)> {
        (0..self.p.types.len())
            .filter_map(|def| Some((Type::Named(def, Vec::new()), self.fixed_list_of(def)?.0)))
            .collect()
    }

    /// The position of an item in a list with a fixed count. What is known to lie outside is an error.
    pub(super) fn position_in(&mut self, count: usize, d: u32) -> Expr {
        if self.chance(70) {
            return Expr::int(self.rng.below(count) as i64);
        }
        let value = self.fixed_of(&INT, d.min(1));
        let rest = Expr::binary(Op::Rem, value, Expr::int(count as i64));
        self.lib(rest, "abs", Vec::new(), INT)
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn list_expr(&mut self, item: &Rc<Type>, ty: &Type, d: u32) -> Option<Expr> {
        let has = self.has;
        let mut fixed = self.fixed_lists();
        fixed.retain(|(_, of)| *of == **item);
        if !fixed.is_empty() && self.chance(20) {
            let of = self.rng.pick(&fixed).0.clone();
            return Some(self.fixed_of(&of, d).converted(ty.clone()));
        }
        if self.chance(25) {
            let count = self.rng.below(4) + 1;
            let items = (0..count).map(|_| self.expr(item, d)).collect();
            return Some(Expr::new(Kind::List(items), ty.clone()));
        }
        if has.parts && self.chance(7) {
            let on = self.alone_of(ty, d);
            let (range, _) = self.part_range();
            let part = Expr::new(Kind::Index(boxed(on), boxed(range)), ty.clone());
            return (!self.always_stops(&part)).then_some(part);
        }
        if self.chance(35) {
            let made = match &**item {
                Type::Int(kind) if self.chance(60) => {
                    let ty = Type::Int(*kind);
                    let low = self.rng.range(0, 3);
                    let a = self.fixed(Expr::lit(Value::Int(*kind, low.into()), ty.clone()));
                    let b = Expr::lit(
                        Value::Int(*kind, i128::from(low + self.rng.range(-1, 6))),
                        ty.clone(),
                    );
                    // Two literals would be of type `int`.
                    let a = if *kind == IntKind::Int && self.chance(70) {
                        Expr::int(low)
                    } else {
                        a
                    };
                    let b = if matches!(b.kind, Kind::Lit(Value::Int(_, n), _) if n < 0) {
                        a.clone()
                    } else {
                        b
                    };
                    Some(Expr::new(
                        Kind::Range(boxed(a), boxed(b), self.chance(50)),
                        ty.list(),
                    ))
                }
                Type::Int(IntKind::U8) => {
                    let on = self.alone_of(&Type::Str, d);
                    Some(self.lib(on, "to_bytes", Vec::new(), ty.clone()))
                }
                Type::Str => {
                    let on = self.alone_of(&Type::Str, d);
                    Some(match self.rng.below(4) {
                        0 => self.lib(on, "lines", Vec::new(), ty.clone()),
                        1 => self.lib(on, "words", Vec::new(), ty.clone()),
                        2 => self.lib(on, "graphemes", Vec::new(), ty.clone()),
                        _ => {
                            let by = self.expr(&Type::Str, 0);
                            self.lib(on, "split", vec![by], ty.clone())
                        }
                    })
                }
                Type::Char => {
                    let on = self.alone_of(&Type::Str, d);
                    Some(self.lib(on, "chars", Vec::new(), ty.clone()))
                }
                Type::List(inner) => {
                    let on = self.alone_of(&(**inner).clone().list(), d);
                    let size = Expr::int(self.rng.range(1, 4));
                    Some(self.lib(on, "chunked", vec![size], ty.clone()))
                }
                Type::Tuple(parts) if parts.len() == 2 => {
                    if parts[0] == INT && self.chance(50) {
                        let on = self.alone_of(&parts[1].clone().list(), d);
                        Some(self.lib(on, "enumerated", Vec::new(), ty.clone()))
                    } else {
                        let on = self.alone_of(&parts[0].clone().list(), d);
                        let other = self.fixed_of(&parts[1].clone().list(), d);
                        Some(self.lib(on, "zip", vec![other], ty.clone()))
                    }
                }
                Type::Named(def, _)
                    if self.is_plain_enum(*def) && *def >= crate::program::LIBRARY =>
                {
                    let cases = Kind::LibraryStatic {
                        of: Some((**item).clone()),
                        name: "cases",
                        args: Vec::new(),
                    };
                    Some(Expr::new(cases, ty.clone()))
                }
                _ => None,
            };
            if made.is_some() {
                return made;
            }
        }
        let l = has.lambdas;
        let n = |b: bool, w: u32| u32::from(b) * w;
        Some(
            match self.rng.weighted([
                n(l, 8),
                n(l, 6),
                n(l, 3),
                n(l, 3),
                5,
                n(l, 6),
                4,
                4,
                5,
                n(has.keyed, 4),
                2,
            ]) {
                0 => {
                    let (from, on) = self.any_list(d);
                    let change = self.lambda(&[from], item, d, true);
                    self.lib(on, "map", vec![change], ty.clone())
                }
                1 => {
                    let on = self.alone_of(ty, d);
                    let test = self.test(item, d);
                    self.lib(on, "filter", vec![test], ty.clone())
                }
                2 => {
                    let (from, on) = self.any_list(d);
                    let change = self.lambda(&[from], &(**item).clone().optional(), d, true);
                    self.lib(on, "compact_map", vec![change], ty.clone())
                }
                3 => {
                    let (from, on) = self.any_list(d);
                    let change = self.lambda(&[from], ty, d.min(1), true);
                    self.lib(on, "flat_map", vec![change], ty.clone())
                }
                4 => {
                    let (on, other) = (self.alone_of(ty, d), self.expr(ty, d));
                    self.lib(on, "concat", vec![other], ty.clone())
                }
                5 => {
                    let on = self.alone_of(ty, d);
                    if self.is_comparable(item)
                        && !matches!(**item, Type::Tuple(_) | Type::Float32)
                        && self.chance(30)
                    {
                        return Some(self.lib(on, "sorted", Vec::new(), ty.clone()));
                    }
                    let key = self.matching_type(|g, t| {
                        g.is_comparable(t) && !matches!(t, Type::Tuple(_) | Type::Float32)
                    });
                    if self.chance(70) {
                        let by = self.lambda(&[(**item).clone()], &key, d.min(1), true);
                        let by = self.with_types(by);
                        self.lib(on, "sorted", vec![by], ty.clone())
                    } else {
                        let order = Type::Named(crate::program::ORDER, Vec::new());
                        let by = self.lambda(
                            &[(**item).clone(), (**item).clone()],
                            &order,
                            d.min(2),
                            true,
                        );
                        self.lib(on, "sorted_with", vec![by], ty.clone())
                    }
                }
                6 => {
                    let on = self.alone_of(ty, d);
                    self.lib(on, "reversed", Vec::new(), ty.clone())
                }
                7 => {
                    let on = self.alone_of(ty, d);
                    if self.chance(50) {
                        let args = self.positions();
                        self.lib(on, "slice", args, ty.clone())
                    } else {
                        let count = Expr::int(self.rng.range(-1, 5));
                        self.lib_either(on, ["take", "drop"], vec![count], ty.clone())
                    }
                }
                8 => {
                    if !self.is_equatable(item) {
                        return None;
                    }
                    let on = self.alone_of(ty, d);
                    self.lib(on, "unique", Vec::new(), ty.clone())
                }
                9 => {
                    if self.chance(40) && self.is_hashable(item) {
                        let on = self.alone_of(&Type::Set(item.clone()), d);
                        self.lib(on, "to_list", Vec::new(), ty.clone())
                    } else if self.chance(50) && self.is_hashable(item) {
                        let value = self.random_type(0);
                        let on = self.alone_of(&Type::Map(item.clone(), Rc::new(value)), d);
                        self.lib_value(on, "keys", ty.clone())
                    } else {
                        let key = self.key_type();
                        let on = self.alone_of(&Type::Map(Rc::new(key), item.clone()), d);
                        self.lib_value(on, "values", ty.clone())
                    }
                }
                _ => {
                    let count = Expr::int(self.rng.range(-1, 4));
                    let value = self.fixed_of(item, d);
                    self.static_call(Some(ty.clone()), "filled", vec![count, value], ty.clone())
                }
            },
        )
    }

    pub(super) fn set_expr(&mut self, item: &Rc<Type>, ty: &Type, d: u32) -> Option<Expr> {
        Some(match self.rng.below(4) {
            0 => {
                let items = (0..self.rng.below(4)).map(|_| self.expr(item, d)).collect();
                Expr::new(Kind::List(items), ty.clone())
            }
            1 => {
                let list = self.fixed_of(&(**item).clone().list(), d);
                self.static_call(Some(ty.clone()), "from", vec![list], ty.clone())
            }
            n => {
                let on = self.fixed_of(ty, d);
                let other = self.expr(ty, d);
                self.lib(
                    on,
                    if n == 2 { "union" } else { "intersection" },
                    vec![other],
                    ty.clone(),
                )
            }
        })
    }

    pub(super) fn map_expr(
        &mut self,
        key: &Rc<Type>,
        value: &Rc<Type>,
        ty: &Type,
        d: u32,
    ) -> Option<Expr> {
        if self.chance(25) && self.has.lambdas {
            let from = self.random_type(0);
            let on = self.alone_of(&Type::Map(key.clone(), Rc::new(from.clone())), d);
            let change = self.lambda(&[from], value, d, true);
            return Some(self.lib(on, "map_values", vec![change], ty.clone()));
        }
        if let Type::List(item) = &**value
            && self.has.lambdas
            && self.chance(70)
        {
            let on = self.alone_of(value, d);
            let by = self.lambda(&[(**item).clone()], key, d, true);
            return Some(self.lib(on, "grouped", vec![by], ty.clone()));
        }
        let mut entries = (0..self.rng.below(4) + 1)
            .map(|_| (self.expr(key, d.min(1)), self.expr(value, d)))
            .collect();
        self.without_equal_keys(&mut entries);
        Some(Expr::new(Kind::Map(entries), ty.clone()))
    }
}
