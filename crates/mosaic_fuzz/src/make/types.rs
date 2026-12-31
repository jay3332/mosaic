//! Types: which there are, what they can do, and values of them as literals.

use std::rc::Rc;

use super::Gen;
use super::own::own;
use crate::ast::*;
use crate::program::{LIBRARY, ORDER, REST, RESULT};
use crate::value::Value;
use crate::walk::uses;

impl Gen {
    /// A type of values. Deeper ones have parts.
    pub(crate) fn random_type(&mut self, depth: u32) -> Type {
        let has = self.has;
        if depth == 0 || self.chance(45) {
            return self.plain_type();
        }
        let named = u32::from(has.structs || has.enums) * 8;
        match self.rng.weighted([
            6,
            u32::from(has.optionals) * 5,
            u32::from(has.tuples) * 4,
            u32::from(has.keyed) * 2,
            u32::from(has.keyed) * 3,
            named,
            u32::from(has.results) * 2,
            // Pages have them as another kind of list.
            u32::from(has.sizes) * 3,
        ]) {
            0 => self.random_type(depth - 1).list(),
            1 => self.random_type(depth - 1).optional(),
            2 => {
                let count = self.rng.below(2) + 2;
                Type::Tuple((0..count).map(|_| self.random_type(depth - 1)).collect())
            }
            3 => Type::Set(Rc::new(self.key_type())),
            4 => Type::Map(
                Rc::new(self.key_type()),
                Rc::new(self.random_type(depth - 1)),
            ),
            5 => self.named_type(depth - 1).unwrap_or(INT),
            6 => crate::program::result(self.random_type(depth - 1), self.plain_type()),
            _ => Type::Int(IntKind::U8).list(),
        }
    }

    /// A type that the program declares, with arguments.
    pub(crate) fn named_type(&mut self, depth: u32) -> Option<Type> {
        // Lists with a fixed count are only for fields.
        let all: Vec<usize> = (LIBRARY..self.p.types.len())
            .filter(|def| self.p.types[*def].shape.fixed_list().is_none())
            .collect();
        if all.is_empty() {
            return None;
        }
        let def = *self.rng.pick(&all);
        let mut given: Vec<(Id, Type)> = Vec::new();
        for id in self.p.types[def].params.clone() {
            let asks = self.p.asked(id);
            let ty = if asks.is_empty() {
                self.random_type(depth)
            } else {
                self.type_that_has(&asks, &given, depth)?
            };
            given.push((id, ty));
        }
        let args = given.into_iter().map(|(_, ty)| ty).collect();
        Some(Type::Named(def, args))
    }

    /// A type without parts.
    pub(crate) fn plain_type(&mut self) -> Type {
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        match self.rng.weighted([
            14,
            8,
            6,
            n(has.floats, 6),
            n(has.sizes, 6),
            n(has.dimensions, 5),
            3,
            1,
            1,
            1,
        ]) {
            0 => INT,
            1 => Type::Str,
            2 => Type::Bool,
            3 => Type::Float,
            4 => Type::Int(*self.rng.pick(&IntKind::ALL)),
            5 => Type::Dim(
                *self
                    .rng
                    .pick(&[Dim::Px, Dim::Fr, Dim::Deg, Dim::Time, Dim::Ratio]),
            ),
            6 => Type::Char,
            7 if has.floats => Type::Float32,
            8 if has.dimensions => Type::Bytes,
            9 if has.colors => Type::Color,
            _ => INT,
        }
    }

    /// A type for keys, whose values are easy to tell apart.
    pub(crate) fn key_type(&mut self) -> Type {
        let enums: Vec<usize> = (LIBRARY..self.p.types.len())
            .filter(|d| self.is_plain_enum(*d))
            .collect();
        match self.rng.below(6) {
            0 | 1 => Type::Str,
            2 | 3 => INT,
            4 if !enums.is_empty() => Type::Named(*self.rng.pick(&enums), Vec::new()),
            5 if self.has.floats => Type::Float,
            4 => Type::Char,
            _ => Type::Bool,
        }
    }

    /// Whether a type is an enum whose cases have no parts.
    pub(crate) fn is_plain_enum(&self, def: usize) -> bool {
        matches!(&self.p.types[def].shape, Shape::Enum(cases) if cases.iter().all(|(_, parts)| parts.is_empty()))
    }

    /// Whether values can be ordered with `<`.
    pub(crate) fn is_comparable(&self, ty: &Type) -> bool {
        match ty {
            Type::Bool
            | Type::Int(_)
            | Type::Float
            | Type::Dim(_)
            | Type::Bytes
            | Type::Char
            | Type::Str => true,
            Type::Tuple(parts) => parts.iter().all(|t| self.is_comparable(t)),
            Type::Named(def, _) => {
                self.p.impls.iter().any(|i| {
                    i.of == Bound::Comparable && matches!(i.ty, Type::Named(d, _) if d == *def)
                }) || matches!(&self.p.types[*def].shape, Shape::Refined(base, ..) if self.is_comparable(base))
            }
            Type::Param(_) | Type::Of(..) => self.has_bound(ty, Bound::Comparable),
            _ => false,
        }
    }

    /// Whether values can stand in an interpolation.
    pub(crate) fn is_describable(&self, ty: &Type) -> bool {
        match ty {
            Type::Bool
            | Type::Int(_)
            | Type::Float
            | Type::Float32
            | Type::Dim(_)
            | Type::Bytes
            | Type::Char
            | Type::Str => true,
            Type::Named(def, _) => {
                self.p.impls.iter().any(|i| {
                    i.of == Bound::Describable && matches!(i.ty, Type::Named(d, _) if d == *def)
                }) || matches!(&self.p.types[*def].shape, Shape::Refined(base, ..) if self.is_describable(base))
            }
            Type::Param(_) | Type::Of(..) => self.has_bound(ty, Bound::Describable),
            _ => false,
        }
    }

    /// Whether a test holds for a type or anything that its values can contain.
    fn any_part(&self, ty: &Type, test: &dyn Fn(&Type) -> bool) -> bool {
        fn visit(
            p: &Program,
            ty: &Type,
            test: &dyn Fn(&Type) -> bool,
            seen: &mut Vec<Type>,
        ) -> bool {
            let mut inside = Vec::new();
            if test(ty) {
                return true;
            }
            match ty {
                Type::Optional(t) | Type::List(t) | Type::Set(t) => inside.push((**t).clone()),
                Type::Map(k, v) => inside.extend([(**k).clone(), (**v).clone()]),
                Type::Tuple(ts) => inside.extend(ts.iter().cloned()),
                Type::Named(def, args) if !seen.contains(ty) => {
                    seen.push(ty.clone());
                    let def = &p.types[*def];
                    let given: Vec<_> = def
                        .params
                        .iter()
                        .copied()
                        .zip(args.iter().cloned())
                        .collect();
                    match &def.shape {
                        Shape::Struct(fields) => {
                            inside.extend(fields.iter().map(|f| p.filled(&f.ty, &given)));
                        }
                        Shape::Enum(cases) => {
                            inside.extend(
                                cases
                                    .iter()
                                    .flat_map(|c| &c.1)
                                    .map(|f| p.filled(&f.ty, &given)),
                            );
                        }
                        Shape::Refined(base, ..) => inside.push(base.clone()),
                    }
                }
                _ => {}
            }
            inside.iter().any(|t| visit(p, t, test, seen))
        }
        visit(&self.p, ty, test, &mut Vec::new())
    }

    /// Whether `==` works.
    pub(crate) fn is_equatable(&self, ty: &Type) -> bool {
        !self.any_part(ty, &|t| match t {
            Type::Func(..) | Type::View => true,
            Type::Param(_) | Type::Of(..) => !self.has_bound(t, Bound::Equatable),
            _ => false,
        })
    }

    /// Whether values can be keys.
    pub(crate) fn is_hashable(&self, ty: &Type) -> bool {
        !self.any_part(ty, &|t| match t {
            Type::Func(..) | Type::View => true,
            Type::Param(_) | Type::Of(..) => !self.has_bound(t, Bound::Hashable),
            _ => false,
        })
    }

    /// Whether `json.encode` works.
    pub(crate) fn is_codable(&self, ty: &Type) -> bool {
        !self.any_part(ty, &|t| match t {
            Type::Func(..) | Type::View | Type::Param(_) | Type::Of(..) => true,
            Type::Named(def, args) => {
                matches!(*def, RESULT | ORDER | crate::program::JSON_ERROR)
                    || self.has_two_rests(*def, args)
            }
            Type::Map(key, _) => match &**key {
                Type::Str | Type::Int(_) => false,
                Type::Named(def, _) => !self.is_plain_enum(*def),
                _ => true,
            },
            _ => false,
        })
    }

    /// Whether two fields of a struct would get what the others don't know in JSON, which the checker refuses.
    fn has_two_rests(&self, def: usize, args: &[Type]) -> bool {
        let def = &self.p.types[def];
        let Shape::Struct(fields) = &def.shape else {
            return false;
        };
        let given: Vec<_> = def
            .params
            .iter()
            .copied()
            .zip(args.iter().cloned())
            .collect();
        let types = fields.iter().map(|f| self.p.filled(&f.ty, &given));
        types
            .filter(|ty| matches!(ty, Type::Named(REST, _)))
            .count()
            > 1
    }

    fn has_bound(&self, ty: &Type, bound: Bound) -> bool {
        self.p.known(ty).iter().any(|ask| ask.of == bound)
    }

    /// Whether every value of the type is known to be made without another one of it.
    pub(crate) fn base_of(&self, ty: &Type) -> Type {
        if let Type::Named(def, _) = ty
            && let Shape::Refined(base, ..) = &self.p.types[*def].shape
        {
            return self.base_of(base);
        }
        ty.clone()
    }

    /// A number, mostly small, sometimes at the end of its range.
    pub(crate) fn whole(&mut self, kind: IntKind) -> i128 {
        let (low, high) = kind.range();
        let n = if self.has.limits && self.chance(12) {
            *self.rng.pick(&[
                low,
                high,
                low + 1,
                high - 1,
                high / 2,
                high / 2 + 1,
                i128::from(i32::MAX),
                65536,
                255,
                1 << 53,
            ])
        } else if self.chance(70) {
            i128::from(self.rng.range(-3, 9))
        } else {
            i128::from(self.rng.range(-120, 120))
        };
        n.clamp(low, high)
    }

    pub(crate) fn real(&mut self) -> f64 {
        if self.has.limits && self.chance(10) {
            return *self.rng.pick(&[
                1e300,
                5e-324,
                2_147_483_647.5,
                -2_147_483_648.5,
                0.1,
                1e21,
                1e-7,
                123_456_789_012_345_680.0,
                0.3,
                1.005,
                f64::MAX,
                f64::EPSILON,
                4_503_599_627_370_497.5,
            ]);
        }
        let n = self.rng.range(-40, 90);
        n as f64 / *self.rng.pick(&[1.0, 2.0, 4.0, 8.0, 10.0, 3.0])
    }

    fn character(&mut self) -> char {
        const PLAIN: &[char] = &['a', 'b', 'c', 'x', 'Z', '0', '7', ' ', '-', '.', 'q'];
        const OTHER: &[char] = &[
            '\n',
            '\t',
            '"',
            '\'',
            '\\',
            '$',
            '{',
            '}',
            'é',
            'ß',
            '\u{301}',
            'İ',
            '日',
            '\u{1f600}',
            '\u{200d}',
            '\u{0}',
            '\r',
            '\u{a0}',
            'ﬁ',
            '\u{1f1e9}',
            '\u{1f1ea}',
            '\u{7f}',
            '\u{2028}',
            'Σ',
            '\u{ffff}',
            '\u{10ffff}',
        ];
        if self.has.unicode && self.chance(20) {
            let c = *self.rng.pick(OTHER);
            // In a page, a field with one line leaves these out, and HTML can't have the last.
            let is_lost = matches!(c, '\n' | '\r' | '\0');
            if self.set.measures || !is_lost {
                c
            } else {
                ' '
            }
        } else {
            *self.rng.pick(PLAIN)
        }
    }

    pub(crate) fn text(&mut self) -> String {
        const WORDS: &[&str] = &[
            "red", "green", "blue", "one two", "a,b,,c", "12", "-7", "Hello", "", "a", "x=1",
            "true", "aa",
        ];
        if self.chance(60) {
            return self.rng.pick(WORDS).to_string();
        }
        let count = self.rng.below(6);
        (0..count).map(|_| self.character()).collect()
    }

    /// A literal, or the shortest way to write some value of a type. `None` for a type parameter
    /// without a name for one.
    pub(crate) fn simple(&mut self, ty: &Type, depth: u32) -> Option<Expr> {
        let lit = |value| Some(Expr::lit(value, ty.clone()));
        match ty {
            Type::Bool => lit(Value::Bool(self.chance(50))),
            Type::Int(kind) => {
                let n = self.whole(*kind);
                let text = (n >= 0 && self.chance(8)).then(|| match self.rng.below(3) {
                    0 => format!("0x{n:x}").into(),
                    1 => format!("0b{n:b}").into(),
                    _ => spaced(n).into(),
                });
                Some(Expr::new(Kind::Lit(Value::Int(*kind, n), text), ty.clone()))
            }
            Type::Float => {
                if self.has.limits && self.chance(6) {
                    return Some(self.special_float());
                }
                let x = self.real();
                lit(Value::Float(x))
            }
            Type::Float32 => {
                let x = self.real() as f32;
                lit(Value::Float32(if x.is_finite() { x } else { 1.5 }))
            }
            Type::Dim(dim) => {
                if *dim == Dim::Time && self.chance(40) {
                    let (unit, by) =
                        *self
                            .rng
                            .pick(&[("s", 1000.0), ("min", 60_000.0), ("h", 3_600_000.0)]);
                    let n = self.rng.range(0, 5) as f64;
                    return Some(Expr::new(
                        Kind::Lit(Value::Dim(*dim, n * by), Some(format!("{n}{unit}").into())),
                        ty.clone(),
                    ));
                }
                let x = self.rng.range(-20, 200) as f64 / *self.rng.pick(&[1.0, 1.0, 2.0, 4.0]);
                if *dim == Dim::Ratio {
                    // In percent, so that the text gives this value again.
                    let text = format!("{x:?}");
                    let text = format!("{}%", text.strip_suffix(".0").unwrap_or(&text));
                    return Some(Expr::new(
                        Kind::Lit(Value::Dim(*dim, x / 100.0), Some(text.into())),
                        ty.clone(),
                    ));
                }
                lit(Value::Dim(*dim, x))
            }
            Type::Bytes => {
                let one = if self.chance(50) { 1000 } else { 1 };
                lit(Value::Bytes(self.rng.range(0, 40) * one))
            }
            Type::Char => {
                let c = self.character();
                lit(Value::Char(c))
            }
            Type::Str => {
                let text = self.text();
                Some(Expr::text(&text))
            }
            Type::Color => {
                let n = self.rng.bits() as u32;
                let alpha = if self.chance(70) { 0xff } else { n & 0xff };
                lit(Value::Color(n & 0xffff_ff00 | alpha))
            }
            Type::Optional(inner) => {
                if depth == 0 || self.chance(35) {
                    return Some(Expr::new(Kind::None, ty.clone()));
                }
                let value = self.simple(inner, depth - 1)?;
                Some(self.convert(value, ty))
            }
            Type::List(inner) | Type::Set(inner) => {
                let count = if depth == 0 { 0 } else { self.rng.below(5) };
                let items = (0..count)
                    .map(|_| self.simple(inner, depth - 1))
                    .collect::<Option<Vec<_>>>()?;
                Some(Expr::new(Kind::List(items), ty.clone()))
            }
            Type::Map(key, value) => {
                let count = if depth == 0 { 0 } else { self.rng.below(4) };
                let mut entries: Vec<(Expr, Expr)> = Vec::new();
                for _ in 0..count {
                    let key = self.simple(key, 0)?;
                    entries.push((key, self.simple(value, depth - 1)?));
                }
                self.without_equal_keys(&mut entries);
                Some(Expr::new(Kind::Map(entries), ty.clone()))
            }
            Type::Tuple(parts) => {
                let parts = parts
                    .iter()
                    .map(|t| self.simple(t, depth.saturating_sub(1)))
                    .collect::<Option<_>>()?;
                Some(Expr::new(Kind::Tuple(parts), ty.clone()))
            }
            Type::Named(def, args) => self.simple_named(*def, args, ty, depth),
            Type::Func(params, result) => {
                let count = params.len();
                let body = self.simple(result, depth.saturating_sub(1))?;
                let lambda = Lambda {
                    params: vec![(None, None); count],
                    body: Body::Expr(body),
                };
                Some(Expr::new(Kind::Lambda(Rc::new(lambda)), ty.clone()))
            }
            Type::Param(_) | Type::Of(..) => {
                let all = self.locals_of(ty);
                let local = if all.is_empty() {
                    None
                } else {
                    Some(self.rng.pick(&all).clone())
                };
                match local {
                    Some(l) => Some(self.read(&l)),
                    None => (0..5)
                        .find_map(|_| self.path_to(ty))
                        .or_else(|| self.by_trait(ty, 0)),
                }
            }
            Type::Void | Type::View | Type::Text(_) => None,
        }
    }

    /// NaN, an infinity or `-0.0`, which no literal is.
    fn special_float(&mut self) -> Expr {
        let float = |x: f64| Expr::lit(Value::Float(x), Type::Float);
        match self.rng.below(4) {
            0 => Expr::binary(Op::Div, float(0.0), float(0.0)),
            1 => Expr::binary(Op::Div, float(1.0), float(0.0)),
            2 => Expr::binary(Op::Div, float(-1.0), float(0.0)),
            _ => Expr::new(Kind::Negate(Box::new(float(0.0))), Type::Float),
        }
    }

    fn simple_named(&mut self, def: usize, args: &[Type], ty: &Type, depth: u32) -> Option<Expr> {
        let given: Vec<_> = self.p.types[def]
            .params
            .iter()
            .copied()
            .zip(args.iter().cloned())
            .collect();
        match self.p.types[def].shape.clone() {
            Shape::Struct(fields) if def == REST && depth > 0 && self.chance(60) => {
                let value = Type::Named(crate::program::JSON, Vec::new());
                // Some have the name of a field, or one that is special on pages.
                let names = self.p.types[LIBRARY..]
                    .iter()
                    .flat_map(|of| match &of.shape {
                        Shape::Struct(fields) => {
                            fields.iter().filter_map(|f| f.name).collect::<Vec<_>>()
                        }
                        _ => Vec::new(),
                    });
                let mut names: Vec<String> = names.map(|id| self.p.name(id).to_string()).collect();
                names.extend(["__proto__", "2", "1"].map(String::from));
                let mut entries = Vec::new();
                for _ in 0..self.rng.below(4) + 1 {
                    let name = Expr::text(self.rng.pick(&names));
                    entries.push((name, self.simple(&value, depth - 1)?));
                }
                self.without_equal_keys(&mut entries);
                let value = Expr::new(Kind::Map(entries), fields[0].ty.clone());
                let mut args = vec![Arg {
                    param: 0,
                    named: false,
                    value,
                }];
                self.arrange(&mut args, &fields);
                Some(Expr::new(Kind::New(args), ty.clone()))
            }
            Shape::Struct(fields) => {
                let args = self.simple_args(&fields, &given, depth)?;
                Some(Expr::new(Kind::New(args), ty.clone()))
            }
            Shape::Enum(cases) => {
                // A case that has none of its own type inside comes first.
                let case = if depth == 0 {
                    0
                } else {
                    self.rng.below(cases.len())
                };
                let args = self.simple_args(&cases[case].1, &given, depth)?;
                let implied = !matches!(def, RESULT | ORDER) && self.chance(30);
                Some(Expr::new(
                    Kind::Case {
                        case,
                        args,
                        implied: !implied,
                    },
                    ty.clone(),
                ))
            }
            Shape::Refined(..) if let Some((item, count)) = self.fixed_list_of(def) => {
                let items = (0..count).map(|_| self.simple(&item, depth.saturating_sub(1)));
                let items = items.collect::<Option<Vec<Expr>>>()?;
                Some(Expr::new(Kind::List(items), item.list()).converted(ty.clone()))
            }
            Shape::Refined(base, ..) => {
                for _ in 0..20 {
                    let value = self.simple(&base, 0)?;
                    if self.is_fitting(def, &value) {
                        return Some(self.convert(value, ty));
                    }
                }
                let value = self.fitting_value(def)?;
                Some(self.convert(value, ty))
            }
        }
    }

    fn simple_args(
        &mut self,
        fields: &[Field],
        given: &[(Id, Type)],
        depth: u32,
    ) -> Option<Vec<Arg>> {
        let mut args = Vec::new();
        for (param, field) in fields.iter().enumerate() {
            if field.default.is_some() && (depth == 0 || self.chance(40)) {
                continue;
            }
            let value = self.simple(&self.p.filled(&field.ty, given), depth.saturating_sub(1))?;
            args.push(Arg {
                param,
                named: false,
                value,
            });
        }
        self.arrange(&mut args, fields);
        Some(args)
    }

    /// Writes names where they are needed, and sometimes elsewhere, and changes the order of the
    /// named ones.
    pub(crate) fn arrange(&mut self, args: &mut [Arg], params: &[Field]) {
        let has_names = params.iter().all(|p| p.name.is_some());
        let first = args
            .iter()
            .enumerate()
            .take_while(|(i, a)| *i == a.param)
            .count();
        let from = if has_names {
            self.rng
                .below(first + 1)
                .max(usize::from(self.chance(60)) * first)
        } else {
            first
        };
        if from < args.len() {
            for arg in &mut args[from..] {
                arg.named = true;
            }
            if self.chance(50) {
                self.rng.shuffle(&mut args[from..]);
            }
        }
    }

    /// Leaves out entries whose keys are literals that are there already: that is a warning.
    pub(crate) fn without_equal_keys(&self, entries: &mut Vec<(Expr, Expr)>) {
        let mut seen: Vec<Value> = Vec::new();
        entries.retain(|(key, _)| match self.constant_value(key) {
            Some(value) if seen.iter().any(|v| v.same_key(&value)) => false,
            Some(value) => {
                seen.push(value);
                true
            }
            None => true,
        });
    }

    /// The value of an expression that needs no names.
    pub(crate) fn constant_value(&self, e: &Expr) -> Option<Value> {
        if !crate::walk::is_alone(e) || super::items::expr_uses_services(&self.p, e) {
            return None;
        }
        crate::eval::Eval::new(&self.p, 1000)
            .eval(&mut crate::eval::Frame::default(), e)
            .ok()
    }

    /// Whether an expression needs no names and stops the program, which the checker says already.
    pub(crate) fn always_stops(&self, e: &Expr) -> bool {
        crate::walk::is_alone(e)
            && !super::items::expr_uses_services(&self.p, e)
            && self.constant_value(e).is_none()
    }

    fn is_fitting(&self, def: usize, value: &Expr) -> bool {
        self.constant_value(value)
            .is_some_and(|v| crate::eval::Eval::new(&self.p, 1000).fits(def, &v))
    }

    /// A literal that a refinement type takes, found by looking at the numbers in its condition.
    fn fitting_value(&mut self, def: usize) -> Option<Expr> {
        let Shape::Refined(base, _, cond) = self.p.types[def].shape.clone() else {
            return None;
        };
        let mut found: Vec<Expr> = Vec::new();
        collect_literals(&cond, &mut found);
        let base = self.base_of(&base);
        found.retain(|e| e.ty == base && self.is_fitting(def, e));
        if found.is_empty() {
            None
        } else {
            Some(found[self.rng.below(found.len())].clone())
        }
    }

    /// The expression where a type is expected that it converts to. If this type could change what
    /// it means, it is given its own type first.
    pub(crate) fn convert(&mut self, e: Expr, ty: &Type) -> Expr {
        if e.ty == *ty {
            return e;
        }
        let is_wrapping = matches!(ty, Type::Optional(inner) if **inner == e.ty && !matches!(e.ty, Type::Optional(_)));
        let is_literal = matches!(e.kind, Kind::Lit(..));
        if is_wrapping && !matches!(e.kind, Kind::Convert(_))
            || is_literal && !matches!(e.ty, Type::Int(_))
        {
            return e.converted(ty.clone());
        }
        let refined = matches!(ty, Type::Named(def, _) if matches!(self.p.types[*def].shape, Shape::Refined(..)));
        if refined && is_literal || super::own::is_opaque(&e) && !self.is_lost(&e, ty) {
            return e.converted(ty.clone());
        }
        self.keep(e).converted(ty.clone())
    }

    /// Whether a whole number without its rest stands where a `float` is expected, which is an error.
    fn is_lost(&self, e: &Expr, mut ty: &Type) -> bool {
        while let Type::Optional(inner) = ty {
            ty = inner;
        }
        matches!(e.ty, Type::Int(_))
            && matches!(self.base_of(ty), Type::Float | Type::Float32)
            && super::own::has_lost_rest(e)
    }

    /// The expression with a type that it has by itself: a call of `same<T>(value: T) -> T`.
    pub(crate) fn keep(&mut self, e: Expr) -> Expr {
        let same = match self.same {
            Some(same) => same,
            None => {
                let (name, param, value) = (self.name(), self.upper_name(), self.name());
                let field = Field {
                    lent: false,
                    name: Some(value),
                    ty: Type::Param(param),
                    default: None,
                };
                let func = Func {
                    name,
                    owner: Owner::Module,
                    mode: Mode::Plain,
                    generics: vec![(param, None)],
                    params: vec![field],
                    result: Type::Param(param),
                    needs: None,
                    this: crate::program::SELF,
                    body: Some(Body::Expr(Expr::var(value, Type::Param(param)))),
                };
                self.p.funcs.push(func);
                let same = self.p.funcs.len() - 1;
                self.p.items.push(Item::Func(same));
                self.learn();
                self.same = Some(same);
                same
            }
        };
        let ty = e.ty.clone();
        let args = vec![Arg {
            param: 0,
            named: false,
            value: e,
        }];
        Expr::new(
            Kind::Call {
                func: same,
                types: vec![ty.clone()],
                written: true,
                args,
            },
            ty,
        )
    }

    /// The expression, so that its type is found where none is expected.
    pub(crate) fn alone(&mut self, e: Expr) -> Expr {
        match own(&e) {
            _ if self.is_matched(&e) => self.keep(e),
            super::own::Own::Fixed | super::own::Own::Flexible(true) => e,
            _ => self.keep(e),
        }
    }

    /// The expression, so that it has its type by itself and doesn't take on another one.
    pub(crate) fn fixed(&mut self, e: Expr) -> Expr {
        if own(&e) == super::own::Own::Fixed && !self.is_matched(&e) {
            e
        } else {
            self.keep(e)
        }
    }

    /// Whether something in it may have another type here than where its name was made.
    fn is_matched(&self, e: &Expr) -> bool {
        if self.matched.is_empty() {
            return false;
        }
        let all = uses(e);
        self.matched.iter().any(|id| all.contains(id))
    }
}

fn collect_literals(e: &Expr, all: &mut Vec<Expr>) {
    match &e.kind {
        Kind::Lit(..) => all.push(e.clone()),
        Kind::Binary(_, a, b) | Kind::Both(a, b) | Kind::Either(a, b) => {
            collect_literals(a, all);
            collect_literals(b, all);
        }
        Kind::Within(a, b, c, _) => [a, b, c].into_iter().for_each(|e| collect_literals(e, all)),
        _ => {}
    }
}

/// `1234567` as `1_234_567`.
fn spaced(n: i128) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    out
}
