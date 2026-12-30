//! Types with their members, and implementations of traits.

use super::Gen;
use crate::ast::*;
use crate::program::*;
use crate::value::Value;

impl Gen {
    fn type_params(&mut self) -> Vec<Id> {
        if !self.has.generics || self.chance(65) {
            return Vec::new();
        }
        (0..self.rng.below(2) + 1)
            .map(|_| self.upper_name())
            .collect()
    }

    fn part_type(&mut self, params: &[Id]) -> Type {
        if !params.is_empty() && self.chance(60) {
            let ty = Type::Param(*self.rng.pick(params));
            return match self.rng.below(5) {
                0 => ty.list(),
                1 if self.has.optionals => ty.optional(),
                _ => ty,
            };
        }
        self.random_type(1)
    }

    pub(super) fn new_type(&mut self, name: Id, params: Vec<Id>, shape: Shape) -> usize {
        self.p.types.push(TypeDef {
            name,
            params,
            shape,
            is_library: false,
            members: Vec::new(),
        });
        let def = self.p.types.len() - 1;
        self.p.items.push(Item::Type(def));
        self.learn();
        def
    }

    pub(super) fn add_struct(&mut self) {
        let (name, params) = (self.upper_name(), self.type_params());
        let mut fields = Vec::new();
        for i in 0..self.rng.below(4) + 1 {
            let ty = match params.get(i) {
                Some(id) => Type::Param(*id),
                None if self.has.refinements && self.chance(20) => self.fixed_list(),
                None => self.part_type(&params),
            };
            let mut field = self.field(ty);
            if self.chance(30) && !field.ty.any(&|t| matches!(t, Type::Param(_))) {
                field.default = Some(self.pure_value(&field.ty.clone()));
            }
            fields.push(field);
        }
        // Looks ahead for the choice, so that all other programs stay what they were.
        if self.has.json && params.is_empty() && self.rng.clone().below(6) == 0 {
            let rest = Type::Named(REST, Vec::new());
            let mut field = self.field(rest.clone());
            if self.chance(60) {
                field.default = Some(Expr::new(Kind::New(Vec::new()), rest));
            }
            let place = self.rng.below(fields.len() + 1);
            fields.insert(place, field);
        }
        let def = self.new_type(name, params, Shape::Struct(fields));
        self.add_members(def);
    }

    /// A list with a fixed count, for a field. In C some of them lie in the struct, and others are lists.
    fn fixed_list(&mut self) -> Type {
        let known: Vec<usize> = (LIBRARY..self.p.types.len())
            .filter(|def| self.p.types[*def].shape.fixed_list().is_some())
            .collect();
        if !known.is_empty() && self.chance(40) {
            return Type::Named(*self.rng.pick(&known), Vec::new());
        }
        let item = match self.rng.below(8) {
            0 if !known.is_empty() => Type::Named(*self.rng.pick(&known), Vec::new()),
            1 | 2 => self.random_type(1),
            3 if self.has.optionals => self.plain_type().optional(),
            _ => self.plain_type(),
        };
        let name = self.upper_name();
        let this = Expr::var(SELF, item.clone().list());
        let count = self.lib_value(this, "count", INT);
        let cond = Expr::binary(Op::Eq, count, Expr::int(self.rng.range(1, 4)));
        let def = self.new_type(name, Vec::new(), Shape::Refined(item.list(), SELF, cond));
        Type::Named(def, Vec::new())
    }

    pub(super) fn add_enum(&mut self, plain: bool) {
        let name = self.upper_name();
        let params = if plain {
            Vec::new()
        } else {
            self.type_params()
        };
        let count = self.rng.below(4) + 1;
        let mut cases = Vec::new();
        for i in 0..count.max(params.len()) {
            let parts = match params.get(i) {
                Some(id) => vec![Field {
                    lent: false,
                    name: None,
                    ty: Type::Param(*id),
                    default: None,
                }],
                None if plain || self.chance(35) => Vec::new(),
                None => {
                    let named = self.chance(40);
                    (0..self.rng.below(2) + 1)
                        .map(|_| {
                            let ty = self.part_type(&params);
                            let mut field = self.field(ty);
                            if !named {
                                field.name = None;
                            }
                            field
                        })
                        .collect()
                }
            };
            cases.push((self.name(), parts));
        }
        let def = self.new_type(name, params, Shape::Enum(cases));
        self.add_members(def);
    }

    pub(super) fn add_refined(&mut self) {
        let (name, this) = (self.upper_name(), SELF);
        let read = |ty: &Type| Expr::var(this, ty.clone());
        let (base, cond) = match self.rng.below(6) {
            0 if self.has.floats => {
                let float = |x: f64| Expr::lit(Value::Float(x), Type::Float);
                let high = Expr::binary(Op::Le, read(&Type::Float), float(1.5));
                (
                    Type::Float,
                    and(Expr::binary(Op::Ge, read(&Type::Float), float(0.0)), high),
                )
            }
            1 => {
                let mut count = |op, n| {
                    let count = self.lib_value(read(&Type::Str), "count", INT);
                    Expr::binary(op, count, Expr::int(n))
                };
                let cond = and(count(Op::Ge, 1), count(Op::Lt, 6));
                (Type::Str, cond)
            }
            2 => {
                let rest = Expr::binary(Op::Rem, read(&INT), Expr::int(self.rng.range(2, 4)));
                (INT, Expr::binary(Op::Eq, rest, Expr::int(0)))
            }
            // Stops for 0, which isn't in the type then.
            3 => {
                let part = Expr::binary(Op::Div, Expr::int(100), read(&INT));
                let least = Expr::int(self.rng.range(1, 5));
                (INT, Expr::binary(Op::Gt, part, least))
            }
            _ => {
                let low = self.rng.range(-5, 2);
                let high = low + self.rng.range(1, 100);
                let cond = and(
                    Expr::binary(Op::Ge, read(&INT), Expr::int(low)),
                    Expr::binary(Op::Le, read(&INT), Expr::int(high)),
                );
                (INT, cond)
            }
        };
        self.new_type(name, Vec::new(), Shape::Refined(base, this, cond));
    }

    /// Functions and computed values of a type.
    fn add_members(&mut self, def: usize) {
        let params = self.p.types[def].params.clone();
        let this_type = Type::Named(def, params.iter().map(|id| Type::Param(*id)).collect());
        let count = self.rng.below(3);
        for _ in 0..count {
            let mode = match self.rng.weighted([5, 3, 3, 2]) {
                0 => Mode::Plain,
                1 => Mode::Computed,
                2 if matches!(self.p.types[def].shape, Shape::Struct(_)) => Mode::Mutating,
                3 => Mode::Static,
                _ => Mode::Plain,
            };
            let func = self.member_func(Owner::Type(def), mode, &this_type);
            self.p.types[def].members.push(func);
        }
        if params.is_empty() && self.chance(35) {
            self.add_describe(this_type.clone());
        }
        if params.is_empty() && self.chance(35) {
            self.add_compare(def, this_type);
        }
    }

    fn member_func(&mut self, owner: Owner, mode: Mode, this: &Type) -> usize {
        let count = if mode == Mode::Computed {
            0
        } else {
            self.rng.below(3)
        };
        let params: Vec<Field> = (0..count)
            .map(|_| {
                let ty = self.random_type(1);
                let mut field = self.field(ty);
                field.lent = mode == Mode::Mutating && self.has.lent && self.chance(35);
                field
            })
            .collect();
        let is_open = this.any(&|t| matches!(t, Type::Param(_)));
        let result = match this {
            _ if mode == Mode::Mutating && self.chance(50) => Type::Void,
            Type::Named(..) if self.chance(25) && mode != Mode::Static => this.clone(),
            Type::Named(..) if self.chance(50) && mode == Mode::Static && !is_open => this.clone(),
            _ => self.random_type(1),
        };
        self.func(
            owner,
            mode,
            Vec::new(),
            params,
            result,
            Some(this.clone()),
            None,
        )
    }

    pub(super) fn add_impl(&mut self, of: Bound, ty: Type, funcs: Vec<usize>) {
        self.p.impls.push(Impl {
            of,
            ty,
            params: Vec::new(),
            types: Vec::new(),
            funcs,
        });
        self.p.items.push(Item::Impl(self.p.impls.len() - 1));
    }

    fn trait_func(&mut self, name: &str, params: Vec<Field>, result: Type, this: Type) -> usize {
        let at = self.p.impls.len();
        let func = self.func(
            Owner::Impl(at),
            Mode::Plain,
            Vec::new(),
            params,
            result,
            Some(this),
            None,
        );
        let name = self.p.add_name(name);
        self.p.funcs[func].name = name;
        func
    }

    fn add_describe(&mut self, ty: Type) {
        let func = self.trait_func("describe", Vec::new(), Type::Str, ty.clone());
        self.add_impl(Bound::Describable, ty, vec![func]);
    }

    /// An order by a number that comes from the value.
    fn add_compare(&mut self, def: usize, ty: Type) {
        let other = self.p.add_name("other");
        let param = Field {
            lent: false,
            name: Some(other),
            ty: ty.clone(),
            default: None,
        };
        let func = self.trait_func(
            "compare",
            vec![param],
            Type::Named(ORDER, Vec::new()),
            ty.clone(),
        );
        let read = |id| Expr::var(id, ty.clone());
        let key = |g: &mut Self, on: Expr| -> Option<Expr> {
            match g.p.types[def].shape.clone() {
                Shape::Struct(fields) => {
                    let at = fields.iter().position(|f| {
                        matches!(f.ty, Type::Int(IntKind::Int) | Type::Str | Type::Char)
                    })?;
                    Some(Expr::new(
                        Kind::Field(Box::new(on), at),
                        fields[at].ty.clone(),
                    ))
                }
                Shape::Enum(cases) => {
                    // The position of the case.
                    let arms = (0..cases.len())
                        .map(|i| Arm {
                            pat: Pat::Case(def, i, None),
                            guard: None,
                            body: vec![Stmt::Expr(Expr::int(i as i64))],
                        })
                        .collect();
                    Some(Expr::new(Kind::Match(Box::new(Match { on, arms })), INT))
                }
                Shape::Refined(..) => None,
            }
        };
        if let (Some(a), Some(b)) = (key(self, read(SELF)), key(self, read(other))) {
            let (a, b) = (self.fixed(a), self.fixed(b));
            let body = self.lib(a, "compare", vec![b], Type::Named(ORDER, Vec::new()));
            self.p.funcs[func].body = Some(Body::Expr(body));
        }
        self.add_impl(Bound::Comparable, ty, vec![func]);
    }
}

pub(super) fn and(a: Expr, b: Expr) -> Expr {
    Expr::new(Kind::Both(Box::new(a), Box::new(b)), Type::Bool)
}
