//! Expressions.

use mosaic_base::Span;
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, FuncBody, IntTy, Program, Ty, TyId, UnaryOp,
    intrinsics,
};

use super::What;
use super::body::{Body, Known, Val};
use super::ops::not;
use crate::Source;
use crate::shape::Shape;

/// A `float` as a constant.
pub(super) fn float(value: f64) -> Val {
    let short = value as f32;
    let text = if short.is_nan() {
        "mo_float(2143289344u)".into()
    } else if short.is_infinite()
        || short.is_subnormal()
        // Its shortest decimal is above it, which is infinite for some compilers and a mistake for others.
        || short.abs() == f32::MAX
        || (short == 0.0 && short.is_sign_negative())
    {
        format!("mo_float({}u)", short.to_bits())
    } else if short < 0.0 {
        format!("({short:?})")
    } else {
        format!("{short:?}")
    };
    Val {
        known: Some(Known::Float(value)),
        ..Val::new(text, Shape::Float)
    }
}

/// The same with all digits of 64 bits, for a helper of CUDA that has a use for them.
pub(super) fn with_all_digits(value: f64) -> Val {
    let short = float(value);
    if !(value as f32).is_normal() || f64::from(value as f32) == value {
        return short;
    }
    Val {
        text: if value < 0.0 {
            format!("({value:?}d)")
        } else {
            format!("{value:?}d")
        },
        ..short
    }
}

/// What a number made of constants is on the processor. [`Body::expr`] finds the same.
pub(crate) fn known_float(program: &Program, e: &Expr) -> Option<f64> {
    let known = |e: &Expr| known_float(program, e);
    let value = match &e.kind {
        ExprKind::Const(Const::Float(value)) => *value,
        ExprKind::Global(id) => known(&program.globals[*id].value.expr)?,
        ExprKind::Unary(UnaryOp::Neg, a) => -known(a)?,
        ExprKind::Binary(op, a, b) => arithmetic(*op, known(a)?, known(b)?)?,
        ExprKind::Convert(Conversion::FloatToFloat | Conversion::Retag | Conversion::Refine, a) => {
            known(a)?
        }
        ExprKind::Call(func, _, args) => match &program.funcs[*func].body {
            FuncBody::Intrinsic(name)
                if intrinsics::normalized(name.as_str()) == "float.to_float32" =>
            {
                known(&args[0])?
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(rounded_to(program, e.ty, value))
}

/// What a value of this type keeps of a number. For `float32`, rounding after each step with 64 bits gives what steps with 32 bits give.
fn rounded_to(program: &Program, ty: TyId, value: f64) -> f64 {
    match program.types.get(ty) {
        Ty::Float32 => f64::from(value as f32),
        Ty::Refined(id) => rounded_to(program, program.refined[*id].base, value),
        _ => value,
    }
}

/// `a op b`, if that is a number.
fn arithmetic(op: BinaryOp, a: f64, b: f64) -> Option<f64> {
    Some(match op {
        BinaryOp::Add => a + b,
        BinaryOp::Sub => a - b,
        BinaryOp::Mul => a * b,
        BinaryOp::Div => a / b,
        BinaryOp::Rem => a % b,
        _ => return None,
    })
}

/// An integer as a constant.
pub(super) fn int(value: i64, ty: IntTy) -> Val {
    let text = if ty == IntTy::U32 {
        format!("{value}u")
    } else if value == i64::from(i32::MIN) {
        // The number without its sign is no `int`.
        "(-2147483647 - 1)".into()
    } else if value < 0 {
        format!("({value})")
    } else {
        value.to_string()
    };
    Val {
        known: Some(Known::Int(value)),
        is_data: true,
        ..Val::new(text, Shape::Int(ty))
    }
}

impl<'a> Body<'a, '_> {
    pub fn expr(&mut self, e: &'a Expr) -> Val {
        let outer = self.span;
        if e.span != Span::default() {
            self.span = e.span;
        }
        let mut value = self.kind(e);
        if let Some(Known::Float(known)) = &mut value.known {
            *known = rounded_to(self.cx.program, e.ty, *known);
        }
        if self.dead {
            // Nothing after this happens, whatever it is.
            value = Val {
                shape: if value.shape == Shape::Error {
                    Shape::Error
                } else {
                    Shape::Never
                },
                ..value
            };
        }
        self.span = outer;
        value
    }

    pub fn unsupported(&mut self, what: &str, why: &str) -> Val {
        let span = self.span;
        self.cx.problem(span, what, why);
        Val::error()
    }

    fn kind(&mut self, e: &'a Expr) -> Val {
        const NO_TEXT: &str = "It has no memory for texts, and nothing that could show them.";
        const NO_TESTS: &str = "It belongs to tests and specs.";
        const NO_SERVICE: &str = "It can only compute.";
        const NO_WAIT: &str = "It can't wait for anything.";
        const NO_OPTIONAL: &str = "Shaders have numbers, `bool`, `Color`, structs and tuples of these, and lists of a fixed length.";
        const NO_VIEW: &str = "Views belong to the processor.";
        match &e.kind {
            ExprKind::Const(value) => self.constant(value, e.ty),
            ExprKind::Local(id) => match self.shapes[*id] {
                Some(shape) => Val {
                    varies: self.locals[*id].mutable,
                    known: self.known[*id],
                    is_data: self.data[*id] && !self.locals[*id].mutable,
                    ..Val::new(self.name(*id), shape)
                },
                // It would have had its value from something that was reported.
                None => Val::error(),
            },
            ExprKind::Cell(cell) => match self.owner {
                Some(owner) => self.input(Source::Cell(owner, *cell)),
                None => Val::error(),
            },
            ExprKind::Token(token) => self.input(Source::Token(*token)),
            ExprKind::Global(id) => self.global(*id),
            ExprKind::Unary(op, a) => {
                let a = self.expr(a);
                self.unary(*op, a)
            }
            ExprKind::Binary(op, a, b) => {
                let [a, b] = self.two(a, b);
                self.binary(*op, a, b)
            }
            ExprKind::And(a, b) => self.either(a, b, true),
            ExprKind::Or(a, b) => self.either(a, b, false),
            ExprKind::Convert(conversion, a) => self.convert(*conversion, a, e.ty),
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                let values = self.operands(&parts.iter().collect::<Vec<_>>());
                self.structure(e.ty, values)
            }
            ExprKind::Field(value, index) => {
                let value = self.expr(value);
                match self.cx.shapes.field(value.shape, *index) {
                    Some((name, shape)) => Val {
                        is_data: value.is_data,
                        ..Val::of(format!("{}.{name}", value.text), shape, &[&value])
                    },
                    None => value_without(value),
                }
            }
            ExprKind::Variant(case, parts) => {
                let shape = self.shape(e.ty);
                if shape != Shape::Case || !parts.is_empty() {
                    return Val::error();
                }
                Val::new(format!("{case}u"), shape)
            }
            ExprKind::List(items) => self.list(items, e.ty),
            ExprKind::Call(func, _, args) => self.call(*func, args),
            ExprKind::CallMut(func, _, place, args) => self.call_mut(*func, place, args),
            ExprKind::Block(stmts, value) => {
                for stmt in stmts {
                    self.stmt(stmt);
                }
                match value {
                    Some(value) => self.expr(value),
                    None => Val::void(),
                }
            }
            ExprKind::If(cond, then, or_else) => self.condition(cond, then, or_else.as_deref()),
            ExprKind::Match(value, arms) => self.cases(value, arms),
            ExprKind::Is(value, pattern) => self.is(value, pattern),
            ExprKind::Panic(message) => self.panic(message),
            ExprKind::Error => Val::error(),

            ExprKind::None | ExprKind::Some(_) | ExprKind::CheckRefined(..) => {
                self.unsupported("an optional", NO_OPTIONAL)
            }
            ExprKind::Try { .. } => self.unsupported("`?`", NO_OPTIONAL),
            ExprKind::Map(_) => self.unsupported("a `Map`", "It has no memory that grows."),
            ExprKind::Concat(_) | ExprKind::Json(..) => self.unsupported("text", NO_TEXT),
            ExprKind::CallValue(..) | ExprKind::Closure(..) => self.unsupported(
                "a function value",
                "Every call has to be known when the program is built.",
            ),
            ExprKind::CallTrait { .. } => {
                self.unsupported("a function of a trait", "Its type isn't known yet.")
            }
            ExprKind::CallService(..) | ExprKind::ServiceCell(..) | ExprKind::MakeService(..) => {
                self.unsupported("a service", NO_SERVICE)
            }
            ExprKind::Emit(..) => self.unsupported("an event", NO_SERVICE),
            ExprKind::Reload(_) => self.unsupported("`reload`", NO_WAIT),
            ExprKind::Await(_) => self.unsupported("`await`", NO_WAIT),
            ExprKind::Spawn(_) => self.unsupported("`spawn`", NO_WAIT),
            ExprKind::Background(..) | ExprKind::Known(_) => {
                self.unsupported("`in_background`", NO_WAIT)
            }
            ExprKind::ViewBlock(_) | ExprKind::MakeView(_) => self.unsupported("a `View`", NO_VIEW),
            ExprKind::Render(_) => self.unsupported("`render`", NO_TESTS),
            ExprKind::Quantifier(_) => self.unsupported("`forall` and `exists`", NO_TESTS),
            ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..) => self.unsupported("a part of a spec", NO_TESTS),
        }
    }

    pub fn shape(&mut self, ty: TyId) -> Shape {
        let span = self.span;
        self.cx.shape(ty, span)
    }

    fn constant(&mut self, value: &Const, ty: TyId) -> Val {
        let shape = self.shape(ty);
        match (value, shape) {
            (_, Shape::Error) => Val::error(),
            (Const::Void, _) => Val::void(),
            (Const::Bool(value), _) => Val::new(if *value { "true" } else { "false" }, shape),
            (Const::Int(value), Shape::Int(int_ty)) => int(*value as i64, int_ty),
            (Const::Float(value), _) => float(*value),
            (Const::Color(value), _) => Val::new(format!("{value}u"), shape),
            _ => Val::error(),
        }
    }

    fn input(&mut self, source: Source) -> Val {
        let span = self.span;
        let (name, shape) = self.cx.input(source, span);
        if shape == Shape::Error {
            Val::error()
        } else {
            Val::new(format!("run.{name}"), shape)
        }
    }

    fn global(&mut self, id: mosaic_ir::GlobalId) -> Val {
        let global = &self.cx.program.globals[id];
        if let ExprKind::Const(value) = &global.value.expr.kind {
            return self.constant(value, global.ty);
        }
        if let Some(value) = known_float(self.cx.program, &global.value.expr) {
            return self.constant(&Const::Float(value), global.ty);
        }
        let span = self.span;
        let Some(made) = self.cx.instance(What::Global(id), Vec::new(), span) else {
            return Val::error();
        };
        if made.uses_run || !matches!(made.ret, Shape::Made(_)) {
            return self.call_made(&made, Vec::new());
        }
        // Made once, and not for each item that is read.
        if let Some((_, name)) = self.constants.iter().find(|(func, _)| *func == made.name) {
            return Val::new(name.clone(), made.ret);
        }
        let name = self.temp();
        let ty = self.cx.shapes.name(made.ret).to_owned();
        self.top += &format!("{ty} {name} = {}();\n", made.name);
        self.loops.most = self.loops.most.saturating_add(made.loops.most);
        self.for_constants = self.for_constants.saturating_add(made.loops.always);
        self.constants.push((made.name.clone(), name.clone()));
        Val::new(name, made.ret)
    }

    fn two(&mut self, a: &'a Expr, b: &'a Expr) -> [Val; 2] {
        let mut values = self.operands(&[a, b]).into_iter();
        [(); 2].map(|()| values.next().expect("one for each"))
    }

    /// `&&` and `||`: the right side only happens if the left one doesn't decide.
    fn either(&mut self, a: &'a Expr, b: &'a Expr, and: bool) -> Val {
        let left = self.expr(a);
        let before = self.dead;
        let (steps, ends, right) = self.apart(|s| s.expr(b));
        if !left.is_there() || right.shape == Shape::Error || before {
            return if right.shape == Shape::Error {
                right
            } else {
                left
            };
        }
        if steps.is_empty() && !ends {
            let op = if and { "&&" } else { "||" };
            let text = format!("({} {op} {})", left.text, right.text);
            return Val::of(text, Shape::Bool, &[&left, &right]);
        }
        let result = self.pin(left);
        let not = if and { "" } else { "!" };
        self.emit(&format!("if ({not}{}) {{", result.text));
        self.out += &steps;
        if !ends {
            self.emit(&format!("{} = {};", result.text, right.text));
        }
        self.emit("}");
        result
    }

    /// Puts fields together.
    pub fn structure(&mut self, ty: TyId, values: Vec<Val>) -> Val {
        if let Some(bad) = values.iter().find(|v| !v.is_there()) {
            return bad.clone();
        }
        let span = self.span;
        if values.iter().any(|v| self.cx.is_no_part(v.shape, span)) {
            return Val::error();
        }
        let shapes = values.iter().map(|v| v.shape);
        let program = self.cx.program;
        let shape = match program.types.get(ty) {
            Ty::Struct(id, _) => {
                let decl = &program.structs[*id];
                let names = decl.fields.iter().map(|f| f.name.as_str());
                self.cx
                    .shapes
                    .strukt(*id, decl.name.as_str(), names.zip(shapes).collect())
            }
            _ => self.cx.shapes.tuple(shapes.collect()),
        };
        let texts: Vec<_> = values.iter().map(|v| self.given(v)).collect();
        let text = format!("make_{}({})", self.cx.shapes.name(shape), texts.join(", "));
        Val {
            is_data: values.iter().all(|v| v.is_data),
            ..Val::of(text, shape, &values.iter().collect::<Vec<_>>())
        }
    }

    fn list(&mut self, items: &'a [Expr], ty: TyId) -> Val {
        let program = self.cx.program;
        let Ty::List(item) = program.types.get(ty) else {
            // A set.
            self.shape(ty);
            return Val::error();
        };
        let values = self.operands(&items.iter().collect::<Vec<_>>());
        if let Some(bad) = values.iter().find(|v| !v.is_there()) {
            return bad.clone();
        }
        let item = match values.first() {
            Some(first) => values
                .iter()
                .fold(first.shape, |a, b| self.same(a, b.shape)),
            None => self.shape(*item),
        };
        let span = self.span;
        if self.cx.is_no_part(item, span) {
            return Val::error();
        }
        let shape = self.cx.shapes.list(item, values.len() as u32);
        let name = self.temp();
        let ty = self.cx.shapes.name(shape).to_owned();
        if values.is_empty() {
            let zero = self.cx.shapes.zero(shape);
            self.declare(&name, &Val::new(zero, shape));
        } else {
            self.emit(&format!("{ty} {name};"));
        }
        for (i, value) in values.iter().enumerate() {
            let text = self.copied(value, value.varies);
            self.emit(&format!("{name}.at[{i}] = {text};"));
        }
        Val::new(name, shape)
    }

    fn unary(&mut self, op: UnaryOp, a: Val) -> Val {
        match (op, a.shape) {
            (UnaryOp::Not, Shape::Bool) => Val::of(not(&a.text), Shape::Bool, &[&a]),
            (UnaryOp::Not, Shape::Int(ty)) => {
                if let Some(Known::Int(value)) = a.known {
                    return int(low_bits(!value, ty), ty);
                }
                let text = format!("(~{})", a.text);
                self.wrapped(Val::of(text, a.shape, &[&a]), ty)
            }
            (UnaryOp::Neg, Shape::Float) => match a.known {
                Some(Known::Float(value)) => float(-value),
                _ => Val::of(format!("(-{})", a.text), Shape::Float, &[&a]),
            },
            (UnaryOp::Neg, Shape::Int(ty)) => self.binary(BinaryOp::Sub, int(0, ty), a),
            _ => value_without(a),
        }
    }

    /// Keeps the bits of small types, whose values have 32 bits in shaders.
    pub(super) fn wrapped(&mut self, value: Val, ty: IntTy) -> Val {
        let unused = 32 - ty.bits();
        let text = match ty {
            _ if unused == 0 => return value,
            _ if ty.signed() => format!("(int(uint({}) << {unused}u) >> {unused}u)", value.text),
            _ => format!("({} & {})", value.text, ty.range().1),
        };
        Val { text, ..value }
    }

    /// `a op b`, for values in the order of their computation.
    pub fn binary(&mut self, op: BinaryOp, a: Val, b: Val) -> Val {
        if let Some(bad) = [&a, &b].into_iter().find(|v| !v.is_there()) {
            return bad.clone();
        }
        if let (Some(Known::Float(x)), Some(Known::Float(y))) = (a.known, b.known) {
            // The processor computes with 64 bits. WGSL also refuses constants such as `1.0 / 0.0`.
            if let Some(value) = arithmetic(op, x, y) {
                return float(value);
            }
            let is = match op {
                BinaryOp::Eq => x == y,
                BinaryOp::Ne => x != y,
                BinaryOp::Lt => x < y,
                BinaryOp::Le => x <= y,
                BinaryOp::Gt => x > y,
                _ => x >= y,
            };
            return Val::new(if is { "true" } else { "false" }, Shape::Bool);
        }
        let symbol = match op {
            BinaryOp::Eq | BinaryOp::Ne => {
                let equal = self.equal(&a, &b);
                let text = if op == BinaryOp::Ne {
                    not(&equal)
                } else {
                    equal
                };
                return Val::of(text, Shape::Bool, &[&a, &b]);
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let text = self.ordered(op, &a, &b);
                return Val::of(text, Shape::Bool, &[&a, &b]);
            }
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitOr => "|",
            BinaryOp::BitXor => "^",
            BinaryOp::Shl | BinaryOp::Shr => return self.shift(op, a, b),
        };
        match a.shape {
            Shape::Float => {
                let text = match op {
                    BinaryOp::Rem => format!("mo_rem_float({}, {})", a.text, b.text),
                    _ => format!("({} {symbol} {})", a.text, b.text),
                };
                Val::of(text, Shape::Float, &[&a, &b])
            }
            Shape::Int(ty) => {
                let name = match op {
                    BinaryOp::Add => "add",
                    BinaryOp::Sub => "sub",
                    BinaryOp::Mul => "mul",
                    BinaryOp::Div => "div",
                    BinaryOp::Rem => "rem",
                    _ => {
                        if let (Some(Known::Int(x)), Some(Known::Int(y))) = (a.known, b.known) {
                            return int(
                                match op {
                                    BinaryOp::BitAnd => x & y,
                                    BinaryOp::BitOr => x | y,
                                    _ => x ^ y,
                                },
                                ty,
                            );
                        }
                        let text = format!("({} {symbol} {})", a.text, b.text);
                        return Val {
                            is_data: op == BinaryOp::BitAnd && a.is_data && b.is_data,
                            ..Val::of(text, a.shape, &[&a, &b])
                        };
                    }
                };
                let kind = if ty == IntTy::U32 { "uint" } else { "int" };
                let [a, b] = match op {
                    BinaryOp::Mul => self.factors(&a, &b),
                    _ => [a, b],
                };
                let site = self.site(None);
                let text = format!("mo_{name}_{kind}(RUN, {}, {}, {site})", a.text, b.text);
                let result = self.pin(Val {
                    is_data: op == BinaryOp::Mul && a.is_data && b.is_data,
                    ..Val::new(text, a.shape)
                });
                if ty.bits() == 32 {
                    return result;
                }
                let (least, most) = ty.range();
                let text = format!("mo_fit(RUN, {}, {least}, {most}, {site})", result.text);
                self.pin(Val::new(text, a.shape))
            }
            _ => value_without(a),
        }
    }

    fn shift(&mut self, op: BinaryOp, a: Val, amount: Val) -> Val {
        let Shape::Int(ty) = a.shape else {
            return value_without(a);
        };
        if let (Some(Known::Int(x)), Some(Known::Int(by))) = (a.known, amount.known)
            && (0..i64::from(ty.bits())).contains(&by)
        {
            // WGSL refuses constants that lose bits.
            return if op == BinaryOp::Shr {
                int(x >> by, ty)
            } else {
                int(low_bits(x << by, ty), ty)
            };
        }
        let by = match amount.known {
            Some(Known::Int(by)) if (0..i64::from(ty.bits())).contains(&by) => format!("{by}u"),
            _ => {
                let site = self.site(None);
                let text = format!("mo_amount(RUN, {}, {}, {site})", amount.text, ty.bits());
                self.pin(Val::new(text, Shape::Int(IntTy::U32))).text
            }
        };
        let of = |text: String| Val {
            is_data: a.is_data,
            ..Val::of(text, a.shape, &[&a])
        };
        if op == BinaryOp::Shr {
            // In HLSL, a number would take the type of the amount, and lose its sign.
            let text = match a.known {
                Some(_) if ty != IntTy::U32 => format!("(int({}) >> {by})", a.text),
                _ => format!("({} >> {by})", a.text),
            };
            return of(text);
        }
        let text = if ty == IntTy::U32 {
            format!("({} << {by})", a.text)
        } else {
            format!("int(uint({}) << {by})", a.text)
        };
        self.wrapped(of(text), ty)
    }

    fn convert(&mut self, conversion: Conversion, a: &'a Expr, ty: TyId) -> Val {
        let value = self.expr(a);
        if !value.is_there() {
            return value;
        }
        // Says that there is no such type, if so.
        let shape = self.shape(ty);
        match (conversion, value.shape, shape) {
            (_, _, Shape::Error) => Val::error(),
            (Conversion::IntToInt, Shape::Int(from), Shape::Int(to)) => match value.known {
                Some(Known::Int(known)) => int(known, to),
                _ if (from == IntTy::U32) == (to == IntTy::U32) => Val { shape, ..value },
                _ => Val {
                    is_data: value.is_data,
                    ..Val::of(
                        format!("{}({})", self.cx.shapes.name(shape), value.text),
                        shape,
                        &[&value],
                    )
                },
            },
            (Conversion::IntToFloat, Shape::Int(_), _) => match value.known {
                Some(Known::Int(known)) => float(known as f64),
                _ => Val::of(format!("float({})", value.text), shape, &[&value]),
            },
            (Conversion::FloatToFloat | Conversion::Retag, ..) => value,
            (Conversion::Refine, ..) => value,
            _ => value_without(value),
        }
    }

    fn condition(&mut self, cond: &'a Expr, then: &'a Expr, or_else: Option<&'a Expr>) -> Val {
        let cond = self.expr(cond);
        let (yes, yes_ends, a) = self.apart(|s| s.expr(then));
        let (no, no_ends, b) = match or_else {
            Some(or_else) => self.apart(|s| s.expr(or_else)),
            None => (String::new(), false, Val::void()),
        };
        if !cond.is_there() {
            return cond;
        }
        let shape = if or_else.is_none() {
            Shape::Void
        } else {
            self.same(a.shape, b.shape)
        };
        let result = self.room(shape);
        self.emit(&format!("if ({}) {{", cond.text));
        self.branch(&yes, yes_ends, &a, result.as_ref());
        if !no.is_empty() || (result.is_some() && !no_ends) {
            self.emit("} else {");
            self.branch(&no, no_ends, &b, result.as_ref());
        }
        self.emit("}");
        if yes_ends && no_ends {
            self.dead = true;
            return Val::never();
        }
        result.unwrap_or(Val {
            shape,
            ..Val::void()
        })
    }

    /// A variable for a value that several branches can give. Nothing if there is no value.
    pub fn room(&mut self, shape: Shape) -> Option<Val> {
        if matches!(shape, Shape::Void | Shape::Never | Shape::Error) {
            return None;
        }
        let name = self.temp();
        let ty = self.cx.shapes.name(shape).to_owned();
        self.emit(&format!("{ty} {name};"));
        Some(Val::new(name, shape))
    }

    /// Writes what a branch does, and puts its value into the variable for it.
    pub fn branch(&mut self, steps: &str, ends: bool, value: &Val, result: Option<&Val>) {
        if self.dead {
            return;
        }
        self.out += steps;
        if let Some(result) = result
            && !ends
        {
            let text = self.copied(value, value.varies);
            self.emit(&format!("{} = {text};", result.text));
        }
    }

    pub fn panic(&mut self, message: &'a Expr) -> Val {
        // Only what is known can be told later. Whatever else is a text is reported.
        let text = match &message.kind {
            ExprKind::Const(Const::Str(text)) => Some(*text),
            _ => {
                self.expr(message);
                None
            }
        };
        let site = self.site(text);
        self.emit(&format!("mo_stop(RUN, {site} + 6u);"));
        self.leave_stopped();
        Val::never()
    }

    /// Writes a call of a translated function.
    pub fn call_made(&mut self, made: &super::Instance, args: Vec<Val>) -> Val {
        self.loops.vary |= made.loops.vary;
        if made.loops.most > 0 {
            self.last_loop = Some(self.span);
            self.loops.most = self.loops.most.saturating_add(made.loops.most);
            self.go_on(made.loops.unseen);
            self.count(made.loops.always);
        }
        let run = made.uses_run.then_some("RUN");
        let texts: Vec<_> = run
            .into_iter()
            .chain(args.iter().map(|a| a.text.as_str()))
            .filter(|t| !t.is_empty())
            .collect();
        let text = format!("{}({})", made.name, texts.join(", "));
        let value = Val::of(text, made.whole, &args.iter().collect::<Vec<_>>());
        if made.whole == Shape::Never {
            self.emit(&format!("{};", value.text));
            self.leave_stopped();
            return Val::never();
        }
        // It can stop, so it has to happen now.
        if made.uses_run || made.whole == Shape::Void {
            self.pin(value)
        } else {
            value
        }
    }
}

/// For what a finished program can't have: an operation on something of the wrong type.
pub(super) fn value_without(value: Val) -> Val {
    if value.is_there() {
        Val::error()
    } else {
        value
    }
}

/// The value that the low bits of a number have in a type.
fn low_bits(value: i64, ty: IntTy) -> i64 {
    let unused = 64 - ty.bits();
    if ty.signed() {
        value << unused >> unused
    } else {
        (value.cast_unsigned() << unused >> unused).cast_signed()
    }
}
