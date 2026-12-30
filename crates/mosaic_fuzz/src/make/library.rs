//! Expressions for the types of the library: operators, and calls of what the library has for them.

use std::rc::Rc;

use super::expr::boxed;
use super::{Gen, Trace};
use crate::ast::*;
use crate::value::Value;

const COMPARE: [Op; 4] = [Op::Lt, Op::Le, Op::Gt, Op::Ge];

impl Gen {
    pub(super) fn lib_either(
        &mut self,
        on: Expr,
        names: [&'static str; 2],
        args: Vec<Expr>,
        ty: Type,
    ) -> Expr {
        let name = *self.rng.pick(&names);
        self.lib(on, name, args, ty)
    }

    fn lib_value_either(&mut self, on: Expr, names: [&'static str; 2], ty: Type) -> Expr {
        let name = *self.rng.pick(&names);
        self.lib_value(on, name, ty)
    }

    /// A list with items of any type.
    pub(super) fn any_list(&mut self, d: u32) -> (Type, Expr) {
        let item = self.item_type();
        let list = self.alone_of(&item.clone().list(), d);
        (item, list)
    }

    pub(super) fn test(&mut self, item: &Type, d: u32) -> Expr {
        self.lambda(std::slice::from_ref(item), &Type::Bool, d, true)
    }

    pub(super) fn bool_expr(&mut self, d: u32) -> Expr {
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let bool = Type::Bool;
        let way = self.rng.weighted([
            10,
            10,
            4,
            6,
            5,
            3,
            n(has.matches, 5),
            n(has.quantifiers, 4),
            n(has.lambdas, 5),
            5,
            n(self.effects && self.trace.is_some(), 8),
            3,
            2,
        ]);
        match way {
            0 => {
                let ty = self.matching_open(Self::is_equatable);
                let mut a = self.fixed_of(&ty, d);
                let b = self.expr(&ty, d);
                // On its own, `Convert` has the type below, and the two still have one in common
                // only for optionals.
                let mut b = if matches!(super::own::own(&b), super::own::Own::Not) {
                    self.keep(b)
                } else {
                    b
                };
                if self.chance(30) {
                    std::mem::swap(&mut a, &mut b);
                }
                Expr::binary(*self.rng.pick(&[Op::Eq, Op::Ne]), a, b)
            }
            1 => {
                let ty =
                    self.matching_open(|g, t| g.is_comparable(t) && !matches!(t, Type::Float32));
                let a = self.fixed_of(&ty, d);
                let b = self.expr(&ty, d);
                let b = if matches!(super::own::own(&b), super::own::Own::Not) {
                    self.keep(b)
                } else {
                    b
                };
                Expr::binary(*self.rng.pick(&COMPARE), a, b)
            }
            2 => {
                let e = self.expr(&bool, d);
                Expr::new(Kind::Not(boxed(e)), bool)
            }
            3 => {
                let (a, b) = (self.expr(&bool, d), self.expr(&bool, d));
                let (a, b) = (boxed(a), boxed(b));
                Expr::new(
                    if self.chance(50) {
                        Kind::Both(a, b)
                    } else {
                        Kind::Either(a, b)
                    },
                    bool,
                )
            }
            4 => {
                let (item, list) = self.any_list(d);
                if !self.is_equatable(&item) {
                    return self.leaf(&bool);
                }
                let list = if self.chance(40) && has.keyed && self.is_hashable(&item) {
                    self.static_call(
                        Some(Type::Set(Rc::new(item.clone()))),
                        "from",
                        vec![list],
                        Type::Set(Rc::new(item.clone())),
                    )
                } else {
                    list
                };
                // It is checked against the type of the items, but has to share its own with the ends of a range, and numbers
                // in a list that is written there take on its type.
                let x = if matches!(list.kind, Kind::Range(..) | Kind::List(..)) {
                    self.alone_of(&item, d)
                } else {
                    self.expr(&item, d)
                };
                Expr::new(Kind::In(boxed(x), boxed(list)), bool)
            }
            5 => {
                let ty = self.matching_type(|g, t| {
                    g.is_comparable(t)
                        && !matches!(
                            t,
                            Type::Float32 | Type::Named(..) | Type::Bool | Type::Tuple(_)
                        )
                });
                let x = self.fixed_of(&ty, d);
                let (a, b) = (self.leaf(&ty), self.leaf(&ty));
                let is_fine = |e: &Expr| !matches!(super::own::own(e), super::own::Own::Not);
                let (a, b) = (
                    if is_fine(&a) { a } else { self.keep(a) },
                    if is_fine(&b) { b } else { self.keep(b) },
                );
                Expr::new(
                    Kind::Within(boxed(x), boxed(a), boxed(b), self.chance(60)),
                    bool,
                )
            }
            6 => {
                let ty = self.near_type(2);
                let x = self.alone_of(&ty, d);
                let pat = self.pat(&ty, 2, super::expr::At::Top, &mut None);
                Expr::new(Kind::Is(boxed(x), Box::new(pat)), bool)
            }
            7 => self.quantifier(d),
            8 => {
                let (item, list) = self.any_list(d);
                let test = self.test(&item, d);
                self.lib_either(list, ["any", "all"], vec![test], bool)
            }
            9 => {
                let text = self.alone_of(&Type::Str, d);
                match self.rng.below(5) {
                    0 => self.lib_value(text, "is_empty", bool),
                    n => {
                        let part = self.expr(&Type::Str, d.min(1));
                        self.lib(
                            text,
                            ["contains", "contains", "starts_with", "ends_with"][n - 1],
                            vec![part],
                            bool,
                        )
                    }
                }
            }
            10 => {
                let trace = self.trace.expect("there is one");
                let n = self.expr(&INT, 0);
                self.trace_call(trace, trace.yes, vec![n], bool)
            }
            11 => {
                let c = self.alone_of(&Type::Char, d);
                {
                    let name = *self.rng.pick(&["is_digit", "is_letter", "is_space"]);
                    self.lib(c, name, Vec::new(), bool)
                }
            }
            _ => {
                let (_, list) = self.any_list(d);
                self.lib_value(list, "is_empty", bool)
            }
        }
    }

    /// A call of one of the functions that show the order of steps.
    pub(crate) fn trace_call(
        &mut self,
        trace: Trace,
        func: usize,
        args: Vec<Expr>,
        ty: Type,
    ) -> Expr {
        match trace.part {
            Some(part) => self.service_call(part, func, args, ty),
            None => {
                let args = args
                    .into_iter()
                    .enumerate()
                    .map(|(param, value)| Arg {
                        param,
                        named: false,
                        value,
                    })
                    .collect();
                Expr::new(
                    Kind::Call {
                        func,
                        types: Vec::new(),
                        written: false,
                        args,
                    },
                    ty,
                )
            }
        }
    }

    /// A call of a function of a service that the component consumes.
    pub(crate) fn service_call(
        &mut self,
        part: usize,
        func: usize,
        args: Vec<Expr>,
        ty: Type,
    ) -> Expr {
        let on = boxed(Expr::new(Kind::Consumed(part), Type::Void));
        let args = args
            .into_iter()
            .enumerate()
            .map(|(param, value)| Arg {
                param,
                named: false,
                value,
            })
            .collect();
        Expr::new(Kind::Method { on, func, args }, ty)
    }

    fn quantifier(&mut self, d: u32) -> Expr {
        let (item, over) = self.any_list(d);
        let names: Vec<Id> = (0..if self.chance(25) { 2 } else { 1 })
            .map(|_| self.name())
            .collect();
        self.lambdas += 1;
        let effects = std::mem::replace(&mut self.effects, false);
        let (only, body) = self.scoped(|g| {
            for id in &names {
                g.bind(*id, item.clone(), false);
            }
            let only = g
                .chance(30)
                .then(|| Box::new(g.expr(&Type::Bool, d.min(1))));
            (only, boxed(g.expr(&Type::Bool, d)))
        });
        self.effects = effects;
        self.lambdas -= 1;
        let all = self.chance(50);
        Expr::new(
            Kind::Quantifier {
                all,
                names,
                over: boxed(over),
                only,
                body,
            },
            Type::Bool,
        )
    }

    /// `+` and the others on two values of the same type.
    pub(super) fn arithmetic(&mut self, ty: &Type, d: u32) -> Option<Expr> {
        let signs: &[Op] = match ty {
            Type::Int(IntKind::U8 | IntKind::U16 | IntKind::U32 | IntKind::U64) => &[
                Op::Add,
                Op::Sub,
                Op::Mul,
                Op::Div,
                Op::Rem,
                Op::Div,
                Op::Rem,
                Op::Add,
            ],
            Type::Bytes => &[Op::Add, Op::Sub, Op::Rem],
            _ => &[
                Op::Add,
                Op::Sub,
                Op::Mul,
                Op::Div,
                Op::Rem,
                Op::Add,
                Op::Sub,
            ],
        };
        let op = *self.rng.pick(signs);
        // The checker takes no `-` before a number that has no negative.
        let is_unsigned = matches!(ty, Type::Int(kind) if !kind.is_signed());
        if self.chance(6) && !is_unsigned {
            let e = self.fixed_of(ty, d);
            return Some(Expr::new(Kind::Negate(boxed(e)), ty.clone()));
        }
        let mut a = self.fixed_of(ty, d);
        let mut b = self.expr(ty, d);
        if matches!(op, Op::Div | Op::Rem) && matches!(ty, Type::Int(_)) && self.chance(85) {
            // Mostly by a number that isn't 0.
            b = self.simple(ty, 0)?;
            if matches!(b.kind, Kind::Lit(Value::Int(_, 0), _)) {
                return None;
            }
        }
        let is_literal = matches!(b.kind, Kind::Lit(..));
        if !is_literal && matches!(super::own::own(&b), super::own::Own::Not)
            || matches!(ty, Type::Float32)
        {
            b = self.fixed(b);
        }
        if self.chance(30) && !matches!(op, Op::Div | Op::Rem) {
            std::mem::swap(&mut a, &mut b);
        }
        Some(Expr::binary(op, a, b))
    }

    pub(super) fn int_expr(&mut self, kind: IntKind, d: u32) -> Option<Expr> {
        let ty = Type::Int(kind);
        if self.chance(35) {
            return self.arithmetic(&ty, d);
        }
        if self.chance(12) {
            let a = self.fixed_of(&ty, d);
            return Some(if self.chance(30) {
                Expr::new(Kind::Not(boxed(a)), ty)
            } else if self.chance(50) {
                let op = *self.rng.pick(&[Op::Shl, Op::Shr]);
                let by = Expr::int(self.rng.range(0, i64::from(kind.bits()) - 1));
                // A literal that is too large is an error, so only what is computed can be.
                let computed = if self.chance(10) {
                    let by = self.fixed_of(&INT, d);
                    let some = Expr::int(*self.rng.pick(&[7, 15, 31, 63]));
                    Some(Expr::binary(Op::And, by, some))
                } else {
                    None
                };
                match computed {
                    Some(computed) if !crate::walk::is_alone(&computed) => {
                        Expr::binary(op, a, computed)
                    }
                    _ => Expr::binary(op, a, by),
                }
            } else {
                let b = self.fixed_of(&ty, d);
                Expr::binary(*self.rng.pick(&[Op::And, Op::Or, Op::Xor]), a, b)
            });
        }
        if kind != IntKind::Int {
            return self.sized_expr(kind, d);
        }
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let way = self.rng.weighted([
            8,
            4,
            6,
            n(has.lambdas, 3),
            4,
            n(self.effects && self.trace.is_some(), 12),
            n(has.floats, 4),
            n(has.sizes, 2),
            3,
            2,
            2,
            n(has.colors, 2),
            3,
        ]);
        let optional = INT.optional();
        Some(match way {
            0 => {
                let on = match self.rng.below(if has.keyed { 4 } else { 2 }) {
                    0 => self.alone_of(&Type::Str, d),
                    1 => self.any_list(d).1,
                    2 => {
                        let ty = Type::Set(Rc::new(self.key_type()));
                        self.alone_of(&ty, d)
                    }
                    _ => {
                        let ty = Type::Map(Rc::new(self.key_type()), Rc::new(self.random_type(1)));
                        self.alone_of(&ty, d)
                    }
                };
                self.lib_value(on, "count", INT)
            }
            1 => {
                let on = self.fixed_of(&INT, d);
                self.lib_either(on, ["abs", "sign"], Vec::new(), INT)
            }
            2 => {
                match self.rng.below(3) {
                    0 => {
                        let (on, by) = (self.fixed_of(&INT, d), self.expr(&INT, 0));
                        self.lib(on, "modulo", vec![by], INT)
                    }
                    1 => {
                        let on = self.fixed_of(&INT, d);
                        let args = vec![self.expr(&INT, d.min(1)), self.expr(&INT, d.min(1))];
                        self.lib(on, "clamp", args, INT)
                    }
                    _ => {
                        // One that doesn't fit is a mistake if all of it is constant, and so is a number in front that stops.
                        // 215 to the power of 4 still fits.
                        let on = Expr::binary(Op::Rem, self.expr(&INT, 0), Expr::int(216));
                        let by = Expr::int(self.rng.range(0, 4));
                        self.lib(on, "pow", vec![by], INT)
                    }
                }
            }
            3 => {
                let (item, list) = self.any_list(d);
                let test = self.test(&item, d);
                self.lib(list, "count_where", vec![test], INT)
            }
            4 => {
                let (on, other) = (self.fixed_of(&INT, d), self.expr(&INT, d));
                let names = [
                    "wrapping_add",
                    "wrapping_sub",
                    "wrapping_mul",
                    "saturating_add",
                    "saturating_sub",
                ];
                let name = *self.rng.pick(&names);
                self.lib(on, name, vec![other], INT)
            }
            5 => {
                let trace = self.trace.expect("there is one");
                let n = self.expr(&INT, d.min(1));
                self.trace_call(trace, trace.at, vec![n], INT)
            }
            6 => {
                let x = self.fixed_of(&Type::Float, d);
                let name = *self.rng.pick(&["round", "floor", "ceil", "truncate"]);
                self.lib(x, name, Vec::new(), INT)
            }
            7 => {
                let from = Type::Int(*self.rng.pick(&[
                    IntKind::I8,
                    IntKind::I16,
                    IntKind::U8,
                    IntKind::U16,
                ]));
                let value = self.fixed_of(&from, d);
                if self.chance(50) && super::own::is_opaque(&value) {
                    // Where an `int` is expected, the smaller type fits. By itself it has another
                    // type.
                    return Some(value.converted(INT));
                }
                self.static_call(Some(INT), "", vec![value], INT)
            }
            8 => {
                let text = self.expr(&Type::Str, d);
                let parsed = self.static_call(Some(INT), "parse", vec![text], optional);
                let other = self.expr(&INT, 0);
                Expr::new(Kind::Default(boxed(parsed), boxed(other)), INT)
            }
            9 => {
                let c = self.alone_of(&Type::Char, d);
                self.lib_value(c, "code", INT)
            }
            10 => {
                let list = self.alone_of(&INT.list(), d);
                let list = if matches!(list.kind, Kind::List(_)) {
                    self.keep(list)
                } else {
                    list
                };
                let safe = self.lib(list, "take", vec![Expr::int(3)], INT.list());
                let joined = self.lib(
                    safe,
                    "concat",
                    vec![Expr::new(Kind::List(vec![Expr::int(1)]), INT.list())],
                    INT.list(),
                );
                {
                    let name = *self.rng.pick(&["sum", "min", "max"]);
                    self.lib(joined, name, Vec::new(), INT)
                }
            }
            11 => {
                let c = self.alone_of(&Type::Color, d);
                let part = *self.rng.pick(&["red", "green", "blue", "alpha"]);
                self.lib_value(c, part, INT)
            }
            _ => {
                let (item, list) = self.any_list(d);
                if !self.is_equatable(&item) {
                    return None;
                }
                let x = self.expr(&item, d);
                let found = self.lib(list, "index_of", vec![x], optional);
                let other = self.expr(&INT, 0);
                Expr::new(Kind::Default(boxed(found), boxed(other)), INT)
            }
        })
    }

    /// Whole numbers of other sizes than `int`.
    fn sized_expr(&mut self, kind: IntKind, d: u32) -> Option<Expr> {
        let ty = Type::Int(kind);
        let (low, high) = kind.range();
        let from: Vec<IntKind> = (IntKind::ALL.into_iter())
            .filter(|k| {
                *k != kind
                    && k.range().0 >= low
                    && k.range().1 <= high
                    && (self.has.sizes || *k == IntKind::Int)
            })
            .collect();
        if !from.is_empty() && self.chance(40) {
            let from = Type::Int(*self.rng.pick(&from));
            let value = self.fixed_of(&from, d);
            if self.chance(50) && super::own::is_opaque(&value) {
                return Some(value.converted(ty));
            }
            return Some(self.static_call(Some(ty.clone()), "", vec![value], ty));
        }
        if self.chance(25) {
            let name = *self.rng.pick(&[
                "wrapping_add",
                "wrapping_sub",
                "wrapping_mul",
                "saturating_add",
                "saturating_sub",
            ]);
            let on = self.fixed_of(&ty, d);
            let other = self.expr(&ty, d.min(1));
            return Some(self.lib(on, name, vec![other], ty));
        }
        if kind == IntKind::U8 && self.chance(50) {
            let value = self.expr(&INT, d);
            return Some(self.static_call(Some(ty.clone()), "clamped", vec![value], ty));
        }
        let tested = match kind {
            IntKind::I64 if self.chance(50) => {
                let value = self.fixed_of(&ty, d);
                return Some(self.lib(value, "abs", Vec::new(), ty));
            }
            IntKind::I64 if self.chance(50) => {
                let text = self.expr(&Type::Str, d);
                self.static_call(Some(ty.clone()), "parse", vec![text], ty.clone().optional())
            }
            IntKind::I64 => {
                let value = self.expr(&Type::Float, d);
                self.static_call(Some(ty.clone()), "from", vec![value], ty.clone().optional())
            }
            _ => {
                let value = self.expr(&Type::Int(IntKind::I64), d);
                self.static_call(Some(ty.clone()), "from", vec![value], ty.clone().optional())
            }
        };
        let other = self.expr(&ty, 0);
        Some(Expr::new(Kind::Default(boxed(tested), boxed(other)), ty))
    }

    pub(super) fn float_expr(&mut self, d: u32) -> Option<Expr> {
        let ty = Type::Float;
        if self.chance(40) {
            return self.arithmetic(&ty, d);
        }
        Some(match self.rng.below(11) {
            0 | 1 => {
                let from = Type::Int(*self.rng.pick(&[IntKind::Int, IntKind::I8, IntKind::U16]));
                let value = self.fixed_of(&from, d);
                if self.chance(50)
                    && super::own::is_opaque(&value)
                    && !super::own::has_lost_rest(&value)
                {
                    return Some(value.converted(ty));
                }
                // `float(if x { a / b } else { c })` expects a `float` in each branch, which is an error there.
                let has_branches = matches!(value.kind, Kind::If(_) | Kind::Match(_));
                let value = match has_branches && super::own::has_lost_rest(&value) {
                    true => self.keep(value),
                    false => value,
                };
                self.static_call(Some(ty.clone()), "", vec![value], ty)
            }
            2 => {
                let dim =
                    Type::Dim(
                        *self
                            .rng
                            .pick(&[Dim::Px, Dim::Fr, Dim::Deg, Dim::Time, Dim::Ratio]),
                    );
                let (a, b) = (self.fixed_of(&dim, d), self.fixed_of(&dim, d));
                Expr::new(Kind::Binary(Op::Div, boxed(a), boxed(b)), ty)
            }
            3 => {
                let on = self.alone_of(&ty, d);
                {
                    let name = *self.rng.pick(&["sqrt", "abs", "floored"]);
                    self.lib(on, name, Vec::new(), ty)
                }
            }
            4 => {
                let on = self.alone_of(&ty, d);
                let args = vec![self.expr(&ty, d), self.expr(&ty, d)];
                self.lib_either(on, ["clamp", "lerp"], args, ty)
            }
            5 => {
                // A ratio and a number.
                let (r, n) = (
                    self.fixed_of(&Type::Dim(Dim::Ratio), d),
                    self.fixed_of(&ty, d),
                );
                match self.rng.below(3) {
                    0 => Expr::new(Kind::Binary(Op::Div, boxed(n), boxed(r)), ty),
                    1 => Expr::new(
                        Kind::Binary(
                            *self.rng.pick(&[Op::Add, Op::Sub, Op::Rem]),
                            boxed(r),
                            boxed(n),
                        ),
                        ty,
                    ),
                    _ => Expr::new(
                        Kind::Binary(
                            *self.rng.pick(&[Op::Add, Op::Sub, Op::Rem]),
                            boxed(n),
                            boxed(r),
                        ),
                        ty,
                    ),
                }
            }
            6 => {
                let value = self.fixed_of(&Type::Dim(Dim::Ratio), d);
                if !super::own::is_opaque(&value) {
                    return None;
                }
                value.converted(ty)
            }
            7 => {
                let value = self.fixed_of(&Type::Float32, d);
                if !super::own::is_opaque(&value) {
                    return None;
                }
                value.converted(ty)
            }
            8 => {
                let text = self.expr(&Type::Str, d);
                let parsed =
                    self.static_call(Some(ty.clone()), "parse", vec![text], ty.clone().optional());
                let other = self.expr(&ty, 0);
                Expr::new(Kind::Default(boxed(parsed), boxed(other)), ty)
            }
            9 => {
                let value = self.alone_of(&Type::Int(IntKind::I64), d);
                let value = self.fixed(value);
                self.lib(value, "to_float", Vec::new(), ty)
            }
            _ => {
                let list = self.fixed_of(&ty.clone().list(), d);
                let one = Expr::new(
                    Kind::List(vec![Expr::lit(Value::Float(0.5), Type::Float)]),
                    ty.clone().list(),
                );
                let list = self.lib(list, "concat", vec![one], ty.clone().list());
                {
                    let name = *self.rng.pick(&["sum", "min", "max"]);
                    self.lib(list, name, Vec::new(), ty)
                }
            }
        })
    }

    pub(super) fn dim_expr(&mut self, dim: Dim, d: u32) -> Option<Expr> {
        let ty = Type::Dim(dim);
        Some(match self.rng.below(7) {
            0 | 1 => {
                let (a, b) = (self.fixed_of(&ty, d), self.fixed_of(&ty, d));
                Expr::binary(*self.rng.pick(&[Op::Add, Op::Sub, Op::Rem]), a, b)
            }
            2 | 3 => {
                let by = if self.chance(30) {
                    Type::Dim(Dim::Ratio)
                } else {
                    Type::Float
                };
                let (a, b) = (self.fixed_of(&ty, d), self.fixed_of(&by, d));
                match self.rng.below(3) {
                    0 => Expr::new(Kind::Binary(Op::Mul, boxed(b), boxed(a)), ty),
                    // A quotient of two ratios is a number.
                    1 if by != ty => Expr::new(Kind::Binary(Op::Div, boxed(a), boxed(b)), ty),
                    _ => Expr::new(Kind::Binary(Op::Mul, boxed(a), boxed(b)), ty),
                }
            }
            4 => {
                let a = self.fixed_of(&ty, d);
                Expr::new(Kind::Negate(boxed(a)), ty)
            }
            5 if matches!(dim, Dim::Px | Dim::Deg | Dim::Time) => {
                let a = self.fixed_of(&ty, d);
                match self.rng.below(3) {
                    0 if dim == Dim::Px => self.lib(a, "abs", Vec::new(), ty),
                    1 if dim != Dim::Deg => {
                        let args = vec![self.expr(&ty, d), self.expr(&ty, d)];
                        self.lib(a, "clamp", args, ty)
                    }
                    _ => {
                        let name = *self.rng.pick(&["floor", "ceil", "rounded"]);
                        let mut step = Vec::new();
                        if self.chance(50) {
                            step.push(self.expr(&ty, d));
                        }
                        self.lib(a, name, step, ty)
                    }
                }
            }
            _ => match dim {
                Dim::Px | Dim::Fr | Dim::Deg => {
                    let e = self.expr(&Type::Float, d);
                    self.static_call(Some(ty.clone()), "", vec![e], ty)
                }
                _ => return None,
            },
        })
    }

    pub(super) fn char_expr(&mut self, d: u32) -> Option<Expr> {
        let ty = Type::Char;
        let found = if self.chance(40) {
            let code = self.expr(&INT, d);
            self.static_call(
                Some(ty.clone()),
                "from_code",
                vec![code],
                ty.clone().optional(),
            )
        } else {
            let text = self.alone_of(&Type::Str, d);
            let chars = self.lib(text, "chars", Vec::new(), ty.clone().list());
            self.lib_value_either(chars, ["first", "last"], ty.clone().optional())
        };
        let other = self.expr(&ty, 0);
        Some(Expr::new(Kind::Default(boxed(found), boxed(other)), ty))
    }

    /// A string with values in it.
    pub(crate) fn interpolation(&mut self, d: u32) -> Expr {
        let mut parts = Vec::new();
        for _ in 0..self.rng.below(3) + 1 {
            if self.chance(70) {
                let text = self.text();
                if !text.is_empty() {
                    parts.push(Piece::Text(text));
                }
            }
            let ty = self.matching_open(Self::is_describable);
            let value = self.alone_of(&ty, d);
            parts.push(Piece::Value(value));
        }
        Expr::new(Kind::Interpolation(parts), Type::Str)
    }

    pub(super) fn text_expr(&mut self, d: u32) -> Option<Expr> {
        let ty = Type::Str;
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        Some(
            match self.rng.weighted([
                14,
                6,
                12,
                3,
                4,
                n(has.floats, 4),
                n(has.enums, 3),
                n(has.colors, 1),
                n(has.dimensions, 2),
                2,
                2,
                2,
            ]) {
                0 => self.interpolation(d),
                1 => {
                    let (a, b) = (self.alone_of(&ty, d), self.alone_of(&ty, d));
                    Expr::binary(Op::Add, a, b)
                }
                2 => {
                    let on = self.alone_of(&ty, d);
                    match self.rng.below(11) {
                        0 => self.lib(on, "upper", Vec::new(), ty),
                        1 => self.lib(on, "lower", Vec::new(), ty),
                        2 => self.lib(on, "trim", Vec::new(), ty),
                        3 => {
                            let args = vec![
                                self.expr(&Type::Str, d.min(1)),
                                self.expr(&Type::Str, d.min(1)),
                            ];
                            self.lib(on, "replace", args, ty)
                        }
                        4 => {
                            let args = self.positions();
                            self.lib(on, "slice", args, ty)
                        }
                        5 => {
                            let times = Expr::int(self.rng.range(-1, 4));
                            self.lib(on, "repeated", vec![times], ty)
                        }
                        6 => {
                            let width = Expr::int(self.rng.range(0, 9));
                            let mut args = vec![width];
                            if self.chance(50) {
                                args.push(self.expr(&Type::Char, 0));
                            }
                            self.lib_either(on, ["pad_start", "pad_end"], args, ty)
                        }
                        7 => self.lib(on, "capitalized", Vec::new(), ty),
                        8 => {
                            let args = if self.chance(50) {
                                vec![Expr::int(self.rng.range(0, 3))]
                            } else {
                                Vec::new()
                            };
                            self.lib(on, "initials", args, ty)
                        }
                        n => {
                            let part = self.expr(&Type::Str, d.min(1));
                            self.lib(
                                on,
                                if n == 9 { "trim_prefix" } else { "trim_suffix" },
                                vec![part],
                                ty,
                            )
                        }
                    }
                }
                3 => {
                    let on = self.alone_of(&ty.clone().list(), d);
                    let args = if self.chance(70) {
                        vec![self.expr(&Type::Str, 0)]
                    } else {
                        Vec::new()
                    };
                    self.lib(on, "join", args, ty)
                }
                4 => {
                    let on = self.fixed_of(&INT, d);
                    if self.chance(50) {
                        self.lib(on, "text", Vec::new(), ty)
                    } else {
                        let width = Expr::int(self.rng.range(0, 6));
                        self.lib(on, "padded", vec![width], ty)
                    }
                }
                5 => {
                    let on = self.alone_of(&Type::Float, d);
                    let digits = Expr::int(self.rng.range(0, 6));
                    self.lib(on, "fixed", vec![digits], ty)
                }
                6 => {
                    let all: Vec<usize> = (crate::program::LIBRARY..self.p.types.len())
                        .filter(|d| self.is_plain_enum(*d))
                        .collect();
                    if all.is_empty() {
                        return None;
                    }
                    let of = Type::Named(*self.rng.pick(&all), Vec::new());
                    let on = self.fixed_of(&of, d);
                    self.lib_value(on, "name", ty)
                }
                7 => {
                    let on = self.alone_of(&Type::Color, d);
                    self.lib(on, "hex", Vec::new(), ty)
                }
                8 => {
                    let on = self.alone_of(&Type::Dim(Dim::Time), d);
                    self.lib(on, "clock_text", Vec::new(), ty)
                }
                9 => {
                    let chars = self.expr(&Type::Char.list(), d);
                    self.static_call(Some(ty.clone()), "from_chars", vec![chars], ty)
                }
                10 if has.json => {
                    let of = self.matching_type(Self::is_codable);
                    let value = self.alone_of(&of, d);
                    let mut e = self.static_call(None, "json.encode", vec![value], ty);
                    // In a page, a field with one line leaves line breaks out.
                    if let Kind::LibraryStatic { args, .. } = &mut e.kind
                        && self.chance(20)
                        && self.set.measures
                    {
                        args.push(LibArg {
                            label: Some("pretty"),
                            value: Expr::lit(Value::Bool(true), Type::Bool),
                        });
                    }
                    e
                }
                _ => {
                    let on = self.alone_of(&Type::Char, d);
                    Expr::new(Kind::Interpolation(vec![Piece::Value(on)]), ty)
                }
            },
        )
    }

    /// Two positions for `slice`, or one.
    pub(super) fn positions(&mut self) -> Vec<Expr> {
        let mut args = vec![Expr::int(self.rng.range(-2, 5))];
        if self.chance(70) {
            args.push(Expr::int(self.rng.range(-1, 8)));
        }
        args
    }

    pub(super) fn color_expr(&mut self, d: u32) -> Option<Expr> {
        let ty = Type::Color;
        if self.chance(50) {
            let (a, b) = (self.alone_of(&ty, d), self.alone_of(&ty, d));
            return Some(self.lib(a, "covered", vec![b], ty));
        }
        let text = self.simple(&ty, 0)?;
        let text = self.lib(text, "hex", Vec::new(), Type::Str);
        let read = self.static_call(Some(ty.clone()), "parse", vec![text], ty.clone().optional());
        let other = self.expr(&ty, 0);
        Some(Expr::new(Kind::Default(boxed(read), boxed(other)), ty))
    }
}

impl Expr {
    /// A computed value of the library that was made like a function.
    pub(super) fn into_value(mut self) -> Self {
        if let Kind::Library { args, .. } = &mut self.kind {
            *args = None;
        }
        self
    }
}
