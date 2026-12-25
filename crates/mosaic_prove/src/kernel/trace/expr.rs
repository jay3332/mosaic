//! Expressions and patterns.

use mosaic_ir::{
    Arm, BinaryOp, Const, Conversion, Dim, Expr, ExprKind, IntTy, Pattern, PatternVar, Ty, TyId,
    UnaryOp, const_intrinsics as c,
};

use super::{Locals, Result, Tracer};
use crate::kernel::op::{Bits, Func, Id, Op, RealOp, Scalar};
use crate::kernel::value::Value;

impl Tracer<'_> {
    pub(super) fn all(&mut self, es: &[Expr], locals: &mut Locals) -> Result<Vec<Value>> {
        es.iter().map(|e| self.expr(e, locals)).collect()
    }

    /// The value of a condition.
    pub(super) fn truth(&mut self, e: &Expr, locals: &mut Locals) -> Result<Id> {
        let value = self.expr(e, locals)?;
        self.num(&value)
    }

    pub(super) fn expr(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        let outer = std::mem::replace(&mut self.span, e.span);
        let result = self.value(e, locals);
        self.span = outer;
        result
    }

    fn value(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        self.step()?;
        Ok(match &e.kind {
            ExprKind::Const(constant) => self.constant(constant, e.ty)?,
            ExprKind::Local(id) => match &locals[id.0 as usize] {
                Some(value) => value.clone(),
                None => {
                    return Err(self.gap("a choice between lists or texts of different lengths"));
                }
            },
            ExprKind::Global(id) => self.global(*id)?,
            ExprKind::Unary(op, a) => {
                let a = self.expr(a, locals)?;
                self.unary(*op, e.ty, &a)?
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.expr(a, locals)?;
                let right = self.expr(b, locals)?;
                self.binary(*op, a.ty, &left, &right)?
            }
            ExprKind::And(a, b) => {
                let when = self.truth(a, locals)?;
                Value::Num(self.and_then(when, locals, |t, locals| t.truth(b, locals))?)
            }
            ExprKind::Or(a, b) => {
                let when = self.truth(a, locals)?;
                self.either(
                    when,
                    locals,
                    |t, _| Ok(Value::Num(t.g.truth(true))),
                    |t, locals| Ok(Value::Num(t.truth(b, locals)?)),
                )?
            }
            ExprKind::Convert(conversion, a) => {
                let value = self.expr(a, locals)?;
                self.convert(*conversion, a.ty, e.ty, value)?
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                Value::parts(self.all(parts, locals)?)
            }
            ExprKind::Variant(case, parts) => {
                let parts = self.all(parts, locals)?;
                let count = self.cases(e.ty);
                Value::case(&mut self.g, count, *case, parts)
            }
            ExprKind::Field(a, i) => match self.expr(a, locals)? {
                Value::Parts(parts) if (*i as usize) < parts.len() => parts[*i as usize].clone(),
                _ => return Err(self.gap("a part of something that isn't followed")),
            },
            ExprKind::None => Value::none(&mut self.g),
            ExprKind::Some(a) => {
                let value = self.expr(a, locals)?;
                Value::some(&mut self.g, value)
            }
            ExprKind::List(items) => {
                let items = self.all(items, locals)?;
                if matches!(self.ty(e.ty), Ty::Set(_)) {
                    self.set(items)?
                } else {
                    Value::list(items)
                }
            }
            ExprKind::Map(entries) => {
                let mut map: Vec<(Value, Value)> = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    let key = self.expr(key, locals)?;
                    let value = self.expr(value, locals)?;
                    match self.find(map.iter().map(|(k, _)| k), &key)? {
                        Some(at) => map[at].1 = value,
                        None => map.push((key, value)),
                    }
                }
                Value::Map(map.into())
            }
            ExprKind::Concat(parts) => {
                let mut text = String::new();
                for part in parts {
                    let part = self.expr(part, locals)?;
                    match self.known_text(&part) {
                        Some(part) => text.push_str(&part),
                        None => return Err(self.gap("a text that depends on the input")),
                    }
                    self.work(text.len() / 16)?;
                }
                Value::text(text)
            }
            ExprKind::Call(func, _, args) => {
                let args = self.all(args, locals)?;
                self.call(*func, &[], args)?
            }
            ExprKind::CallMut(func, _, place, args) => self.call_mut(*func, place, args, locals)?,
            ExprKind::CallValue(callee, args) => {
                let callee = self.expr(callee, locals)?;
                let args = self.all(args, locals)?;
                self.call_value(&callee, args)?
            }
            ExprKind::Closure(func, captures) => {
                Value::Func(*func, self.all(captures, locals)?.into())
            }
            ExprKind::Block(stmts, value) => {
                for stmt in stmts {
                    self.stmt(stmt, locals)?;
                }
                match value {
                    Some(value) => self.expr(value, locals)?,
                    None => Value::Void,
                }
            }
            ExprKind::If(cond, then, or_else) => {
                let when = self.truth(cond, locals)?;
                self.either(
                    when,
                    locals,
                    |t, locals| t.expr(then, locals),
                    |t, locals| match or_else {
                        Some(or_else) => t.expr(or_else, locals),
                        None => Ok(Value::Void),
                    },
                )?
            }
            ExprKind::Match(value, arms) => {
                let value = self.expr(value, locals)?;
                self.arms(&value, arms, locals)?
            }
            ExprKind::Is(value, pattern) => {
                let value = self.expr(value, locals)?;
                Value::Num(self.pattern(pattern, &value, locals)?)
            }
            ExprKind::Try { value, wrap } => {
                let value = self.expr(value, locals)?;
                self.inside(&value, *wrap, locals)?
            }
            ExprKind::CheckRefined(id, a) => {
                let value = self.expr(a, locals)?;
                let condition = self.program.refined[*id].condition;
                let holds = self.call(condition, &[], vec![value.clone()])?;
                Value::Option(self.num(&holds)?, Some(value.into()))
            }
            ExprKind::Panic(message) => {
                let message = self.expr(message, locals)?;
                let message = self.known_text(&message);
                let yes = self.g.truth(true);
                let result = self.stop_if(yes, || match message {
                    Some(message) => message.to_string(),
                    None => "`panic`".into(),
                });
                return Err(self.must_leave(result));
            }
            other => return Err(self.gap(name_of(other))),
        })
    }

    /// The value of `yes` or `no`, depending on the condition.
    pub(super) fn either(
        &mut self,
        when: Id,
        locals: &mut Locals,
        yes: impl FnOnce(&mut Self, &mut Locals) -> Result,
        no: impl FnOnce(&mut Self, &mut Locals) -> Result,
    ) -> Result {
        if self.g.is_true(when) {
            return yes(self, locals);
        }
        if self.g.is_false(when) {
            return no(self, locals);
        }
        let (before, mark) = (self.scope.path, self.mark());
        let mut other = locals.clone();
        let first = self.narrow_path(when, true);
        let first = first.and_then(|()| yes(self, locals));
        self.scope.path = before;
        let second = self.narrow_path(when, false);
        let second = second.and_then(|()| no(self, &mut other));
        self.join(before, mark)?;
        match (first, second) {
            (Ok(a), Ok(b)) => {
                *locals = self.select_locals(when, std::mem::take(locals), other)?;
                self.select(when, &a, &b)
            }
            (Ok(a), Err(_)) => Ok(a),
            (Err(_), Ok(b)) => {
                *locals = other;
                Ok(b)
            }
            (Err(_), Err(_)) => Err(self.leave()),
        }
    }

    /// `when && f()`
    pub(super) fn and_then(
        &mut self,
        when: Id,
        locals: &mut Locals,
        f: impl FnOnce(&mut Self, &mut Locals) -> Result<Id>,
    ) -> Result<Id> {
        let value = self.either(
            when,
            locals,
            |t, locals| Ok(Value::Num(f(t, locals)?)),
            |t, _| Ok(Value::Num(t.g.truth(false))),
        )?;
        self.num(&value)
    }

    fn arms(&mut self, value: &Value, arms: &[Arm], locals: &mut Locals) -> Result {
        let Some((arm, rest)) = arms.split_first() else {
            return Err(self.gap("a `match` without an arm for a value"));
        };
        let mut when = self.pattern(&arm.pattern, value, locals)?;
        if let Some(guard) = &arm.guard {
            when = self.and_then(when, locals, |t, locals| t.truth(guard, locals))?;
        }
        self.either(
            when,
            locals,
            |t, locals| t.expr(&arm.body, locals),
            |t, locals| t.arms(value, rest, locals),
        )
    }

    /// `e?`
    fn inside(&mut self, value: &Value, wrap: Option<u32>, locals: &Locals) -> Result {
        match value {
            Value::Option(has, inner) => {
                let is_none = self.g.not(*has);
                let none = Value::none(&mut self.g);
                self.return_if(is_none, none, locals)?;
                match inner {
                    Some(inner) => Ok((**inner).clone()),
                    None => Err(self.leave()),
                }
            }
            Value::Case(case, parts) if parts.len() == 2 => {
                let zero = self.g.int(0);
                let is_error = self.g.ne(*case, zero);
                if let Some([error]) = parts[1].as_deref() {
                    let mut error = error.clone();
                    if let Some(wrap) = wrap {
                        error = Value::case(&mut self.g, 0, wrap, vec![error]);
                    }
                    let result = Value::case(&mut self.g, 2, 1, vec![error]);
                    self.return_if(is_error, result, locals)?;
                }
                match parts[0].as_deref() {
                    Some([value]) => Ok(value.clone()),
                    _ => Err(self.gap("`?` on something else")),
                }
            }
            _ => Err(self.gap("`?` on something else")),
        }
    }

    /// How many cases an enum has.
    fn cases(&self, ty: TyId) -> usize {
        match self.ty(ty) {
            Ty::Enum(id, _) => self.program.enums[*id].cases.len(),
            _ => 0,
        }
    }

    fn constant(&mut self, constant: &Const, ty: TyId) -> Result {
        Ok(match constant {
            Const::Bool(b) => Value::Num(self.g.truth(*b)),
            Const::Int(i) => Value::Num(self.g.int(*i)),
            Const::Float(f) if self.is_single(ty) => Value::Num(self.g.real(f64::from(*f as f32))),
            Const::Float(f) => Value::Num(self.g.real(*f)),
            Const::Char(ch) => Value::Num(self.g.int(u32::from(*ch).into())),
            Const::Str(s) => Value::text(s.as_str()),
            Const::Color(color) => Value::Num(self.g.int((*color).into())),
            Const::Void => Value::Void,
            Const::Bytes(_) => return Err(self.gap("the bytes of a file")),
        })
    }

    fn unary(&mut self, op: UnaryOp, ty: TyId, a: &Value) -> Result {
        let a = self.num(a)?;
        let g = &mut self.g;
        Ok(Value::Num(match (op, self.program.types.get(ty)) {
            (UnaryOp::Not, Ty::Bool) => g.not(a),
            (UnaryOp::Not, Ty::Int(ty)) => {
                let ones = g.int(if ty.signed() { -1 } else { ty.range().1 });
                g.xor(a, ones)
            }
            (UnaryOp::Neg, _) if g.is_real(a) => g.push(Op::Neg(a)),
            (UnaryOp::Neg, _) => match self.int_ty(ty) {
                Some(ty) => {
                    let zero = self.g.int(0);
                    let value = self.g.sub(zero, a);
                    self.fitted(value, ty)?
                }
                None => return Err(self.gap("`-` on something else")),
            },
            (UnaryOp::Not, _) => return Err(self.gap("`!` on something else")),
        }))
    }

    /// `ty` is the type of the left side.
    pub(super) fn binary(&mut self, op: BinaryOp, ty: TyId, a: &Value, b: &Value) -> Result {
        use BinaryOp::{Add, Div, Eq, Mul, Ne, Rem, Sub};
        if matches!(op, Eq | Ne) {
            let same = self.equals(ty, a, b)?;
            return Ok(Value::Num(if op == Eq { same } else { self.g.not(same) }));
        }
        if matches!(
            op,
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
        ) {
            return Ok(Value::Num(self.compare(op, a, b)?));
        }
        let (a, b) = (self.num(a)?, self.num(b)?);
        let is_bytes = matches!(self.ty(ty), Ty::Dim(Dim::Bytes));
        if self.g.is_real(a) {
            let op = match op {
                Add => RealOp::Add,
                Sub => RealOp::Sub,
                Mul => RealOp::Mul,
                Div => RealOp::Div,
                Rem => RealOp::Rem,
                _ => return Err(self.gap("bits of a float")),
            };
            let is_single = self.is_single(ty);
            return Ok(Value::Num(self.real(op, a, b, is_single)));
        }
        if is_bytes && self.g.is_real(b) {
            let (has, get) = if op == Mul {
                (Func::HasBytesTimes, Func::BytesTimes)
            } else {
                (Func::HasBytesOver, Func::BytesOver)
            };
            return self.checked(has, get, &[a, b], "`ByteSize`");
        }
        if is_bytes && op == Div {
            return Ok(Value::Num(self.g.call(Func::BytesRatio, &[a, b])));
        }
        match self.int_ty(ty) {
            Some(ty) => Ok(Value::Num(self.integers(op, ty, a, b)?)),
            None => Err(self.gap("arithmetic on something else")),
        }
    }

    pub(super) fn integers(&mut self, op: BinaryOp, ty: IntTy, a: Id, b: Id) -> Result<Id> {
        use BinaryOp::{Add, BitAnd, BitOr, BitXor, Div, Mul, Rem, Shl, Shr, Sub};
        match op {
            Add => {
                let sum = self.g.add(a, b);
                self.fitted(sum, ty)
            }
            Sub => {
                let difference = self.g.sub(a, b);
                self.fitted(difference, ty)
            }
            Mul => self.product(a, b, ty),
            Div | Rem => {
                let zero = self.g.int(0);
                let is_zero = self.g.eq(b, zero);
                self.stop_if(is_zero, || "a division by zero".into())?;
                if op == Div {
                    let value = self.g.div(a, b);
                    self.fitted(value, ty)
                } else {
                    Ok(self.g.rem(a, b))
                }
            }
            BitAnd => Ok(self.g.and(a, b)),
            BitOr => Ok(self.g.or(a, b)),
            BitXor => Ok(self.g.xor(a, b)),
            Shl | Shr => {
                let is_wrong = self.g.is_outside(b, (0, i128::from(ty.bits()) - 1));
                self.stop_if(is_wrong, || {
                    format!("a shift by this much isn't possible for `{}`", ty.name())
                })?;
                Ok(if op == Shl {
                    self.g.shl(a, b, Bits::of(ty))
                } else {
                    self.g.shr(a, b)
                })
            }
            _ => Err(self.gap("a comparison")),
        }
    }

    /// A function that doesn't have a result for every argument.
    pub(super) fn checked(&mut self, has: Func, get: Func, args: &[Id], what: &str) -> Result {
        let has = self.g.call(has, args);
        let is_missing = self.g.not(has);
        self.stop_if(is_missing, || format!("the result doesn't fit into {what}"))?;
        Ok(Value::Num(self.g.call(get, args)))
    }

    pub(super) fn equals(&mut self, ty: TyId, a: &Value, b: &Value) -> Result<Id> {
        if !self.is_in_order(ty, &mut Vec::new()) {
            return Err(self.gap("whether two sets, maps or functions are equal"));
        }
        match a.equals(&mut self.g, b) {
            Ok(same) => Ok(same),
            Err(_) => Err(self.gap("whether these are equal")),
        }
    }

    pub(super) fn compare(&mut self, op: BinaryOp, a: &Value, b: &Value) -> Result<Id> {
        if let (Value::Str(a), Value::Str(b)) = (a, b) {
            // UTF-8 keeps the order of characters.
            return Ok(self.g.truth(c::int_compare(op, Some(a.cmp(b)))));
        }
        let (a, b) = (self.num(a)?, self.num(b)?);
        let g = &mut self.g;
        let (low, high, is_strict) = match op {
            BinaryOp::Lt => (a, b, true),
            BinaryOp::Le => (a, b, false),
            BinaryOp::Gt => (b, a, true),
            _ => (b, a, false),
        };
        Ok(match (g.is_real(a), is_strict) {
            (true, true) => g.push(Op::RealLt(low, high)),
            (true, false) => g.push(Op::RealLe(low, high)),
            (false, true) => g.lt(low, high),
            (false, false) => g.le(low, high),
        })
    }

    /// Whether equal values of a type have equal parts in the same order.
    fn is_in_order(&self, ty: TyId, seen: &mut Vec<TyId>) -> bool {
        if seen.contains(&ty) {
            return true;
        }
        seen.push(ty);
        let program = self.program;
        let parts: Vec<TyId> = match self.ty(ty) {
            Ty::Map(..) | Ty::Set(_) | Ty::Func { .. } => return false,
            Ty::Optional(t) | Ty::List(t) => vec![*t],
            Ty::Tuple(ts) => ts.clone(),
            Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
            Ty::Enum(id, _) => {
                let parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                parts.map(|(_, ty)| *ty).collect()
            }
            _ => return true,
        };
        parts.into_iter().all(|ty| self.is_in_order(ty, seen))
    }

    fn convert(&mut self, conversion: Conversion, from: TyId, to: TyId, value: Value) -> Result {
        Ok(match conversion {
            Conversion::IntToInt => {
                let value = self.num(&value)?;
                let Some(ty) = self.int_ty(to) else {
                    return Err(self.gap("a conversion"));
                };
                // The checker has shown that it fits.
                let outside = self.g.is_outside(value, ty.range());
                self.gap_if(outside, "a conversion of a number that doesn't fit")?;
                Value::Num(self.g.wrap(value, Bits::of(ty)))
            }
            Conversion::IntToFloat => {
                let value = self.num(&value)?;
                Value::Num(if self.is_single(to) {
                    self.g.int_to_single(value)
                } else {
                    self.g.push(Op::ToReal(value))
                })
            }
            Conversion::FloatToFloat if self.is_single(to) => {
                let value = self.num(&value)?;
                Value::Num(self.g.single(value))
            }
            Conversion::FloatToFloat | Conversion::Retag | Conversion::Refine => value,
            Conversion::Wrap => Value::some(&mut self.g, value),
            Conversion::ToString => self.text_of(from, &value)?,
            Conversion::FromNever => return Err(self.gap("a value of type `never`")),
            Conversion::TextView => return Err(self.gap("a view")),
        })
    }

    fn text_of(&mut self, ty: TyId, value: &Value) -> Result {
        let number = match value {
            Value::Str(_) => return Ok(value.clone()),
            Value::Num(id) => self.known(*id),
            _ => None,
        };
        let text = match (number, self.ty(ty)) {
            (Some(Scalar::Int(b)), Ty::Bool) => (b != 0).to_string(),
            (Some(Scalar::Int(ch)), Ty::Char) => {
                char::from_u32(ch as u32).unwrap_or_default().to_string()
            }
            (Some(Scalar::Int(color)), Ty::Color) => c::color_hex(color as u32),
            (Some(Scalar::Int(i)), Ty::Dim(dim)) => c::dimension_to_string(*dim, i as f64),
            (Some(Scalar::Int(i)), _) => i.to_string(),
            (Some(Scalar::Real(f)), Ty::Dim(dim)) => c::dimension_to_string(*dim, f),
            (Some(Scalar::Real(f)), Ty::Float32) => c::float32_to_string(f as f32),
            (Some(Scalar::Real(f)), _) => c::float_to_string(f),
            (None, _) => return Err(self.gap("a text that depends on the input")),
        };
        Ok(Value::text(text))
    }

    /// Whether a value matches, and sets the names in the pattern to what they are if it does.
    pub(super) fn pattern(
        &mut self,
        p: &Pattern,
        value: &Value,
        locals: &mut Locals,
    ) -> Result<Id> {
        self.step()?;
        Ok(match (p, value) {
            (Pattern::Any, _) => self.g.truth(true),
            (Pattern::Bind(PatternVar::Local(id)), value) => {
                locals[id.0 as usize] = Some(value.clone());
                self.g.truth(true)
            }
            (Pattern::Bind(PatternVar::Cell(_)), _) => return Err(self.gap("a view")),
            (Pattern::Const(constant), value) => {
                let constant = self.pattern_const(constant)?;
                match value.equals(&mut self.g, &constant) {
                    Ok(same) => same,
                    Err(_) => return Err(self.gap("a pattern of another kind")),
                }
            }
            (Pattern::Range(low, high, exclusive), value) => {
                let below = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                let (low, high) = (self.pattern_const(low)?, self.pattern_const(high)?);
                let low = self.compare(BinaryOp::Le, &low, value)?;
                let high = self.compare(below, value, &high)?;
                self.g.and(low, high)
            }
            (Pattern::Variant(case, parts), Value::Case(actual, values)) => {
                let wanted = self.g.int((*case).into());
                let is_case = self.g.eq(*actual, wanted);
                match values.get(*case as usize) {
                    Some(Some(values)) => self.patterns(is_case, parts, values, locals)?,
                    _ => self.g.truth(false),
                }
            }
            (Pattern::None, Value::Option(has, _)) => self.g.not(*has),
            (Pattern::Some(_), Value::Option(_, None)) => self.g.truth(false),
            (Pattern::Some(part), Value::Option(has, Some(value))) => {
                let inner = self.pattern(part, value, locals)?;
                self.g.and(*has, inner)
            }
            (Pattern::Tuple(parts), Value::Parts(values)) => {
                let yes = self.g.truth(true);
                self.patterns(yes, parts, values, locals)?
            }
            (Pattern::Or(parts), value) => {
                let mut result = self.g.truth(false);
                for part in parts {
                    if self.g.is_true(result) {
                        break;
                    }
                    let mut own = locals.clone();
                    let matches = self.pattern(part, value, &mut own)?;
                    if self.g.is_false(matches) {
                        continue;
                    }
                    *locals = self.select_locals(result, std::mem::take(locals), own)?;
                    result = self.g.or(result, matches);
                }
                result
            }
            _ => return Err(self.gap("a pattern of another kind")),
        })
    }

    fn patterns(
        &mut self,
        mut result: Id,
        ps: &[Pattern],
        values: &[Value],
        locals: &mut Locals,
    ) -> Result<Id> {
        for (p, value) in ps.iter().zip(values) {
            if self.g.is_false(result) {
                break;
            }
            let matches = self.pattern(p, value, locals)?;
            result = self.g.and(result, matches);
        }
        Ok(result)
    }

    fn pattern_const(&mut self, constant: &Const) -> Result {
        // The type isn't known, so it isn't known how such a number is rounded.
        if let Const::Float(f) = constant
            && f64::from(*f as f32) != *f
        {
            return Err(self.gap("a pattern with a fraction"));
        }
        self.constant(constant, mosaic_ir::TypeTable::FLOAT)
    }
}

/// Names what isn't followed.
fn name_of(kind: &ExprKind) -> &'static str {
    match kind {
        ExprKind::Cell(_) | ExprKind::Known(_) | ExprKind::ServiceCell(..) => {
            "a value of a component"
        }
        ExprKind::Token(_) => "a value of the theme",
        ExprKind::CallService(..) => "a call of a service",
        ExprKind::Emit(..) => "an event",
        ExprKind::Await(_) | ExprKind::Spawn(_) | ExprKind::Background(..) => "a task",
        ExprKind::Json(..) => "JSON",
        _ => "an expression of this kind",
    }
}
