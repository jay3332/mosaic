//! Runs pure code while compiling.
//!
//! This is not where behavior is defined: whatever can't be evaluated with certainty here, or would stop the program, is left for the
//! program to do.

use std::rc::Rc;

use mosaic_base::Span;

use super::evaluate::Why;
use super::intrinsic;
use super::value::{Value, from_const, is_set};
use crate::{
    BinaryOp, Const, Conversion, Dim, Expr, ExprKind, Func, FuncBody, FuncId, IntTy, Iter, LocalId,
    Pattern, PatternVar, Place, PlaceRoot, PlaceStep, Program, Stmt, StmtKind, TraitId, Ty, TyId,
    UnaryOp, const_intrinsics as c,
    types_util::{is_generic, underlying},
};

/// Why there is no value.
#[derive(Clone, Debug)]
pub(super) enum Stop {
    /// It depends on something only known at run time, isn't pure, or is too much work.
    Unknown,
    /// The program would stop here.
    Trap,
    /// `return`
    Return(Value),
    /// `break`
    Break,
    /// `continue`
    Continue,
}

pub(super) type Result<T = Value> = std::result::Result<T, Stop>;

/// How deep calls may be nested.
const MOST_CALLS: u32 = 64;

/// What evaluation can look up.
pub(super) struct Eval<'a> {
    pub program: &'a Program,
    /// Values of constants that are known, by [`crate::GlobalId`].
    pub globals: &'a [Option<Value>],
    /// Values of cells of the component that never change, by [`crate::CellId`].
    pub cells: &'a [Option<Value>],
    /// Values of the tokens of the theme in use, when there is one.
    pub tokens: Option<&'a dyn Fn(crate::TokenId) -> Option<Value>>,
    /// The tag of the language that is read, if that is known.
    pub language: Option<&'a str>,
    /// Work that may still be done.
    pub fuel: u64,
    /// After [`Stop::Trap`], where the program would stop, and what that is in, innermost first.
    pub trap: Vec<Span>,
    /// Why it would.
    pub why: Option<Why>,
    /// Something was left because it depends on type arguments.
    pub generic: bool,
    calls: u32,
    /// What the type parameters of the function that is running are, as far as that is known.
    types: Vec<Option<TyId>>,
}

/// Values of locals.
pub(super) type Locals = Vec<Option<Value>>;

/// Gives a local its value. A piece of a function is evaluated without a place for each of its locals.
fn bind(locals: &mut Locals, id: LocalId, value: Value) {
    let at = id.0 as usize;
    if at >= locals.len() {
        locals.resize(at + 1, None);
    }
    locals[at] = Some(value);
}

impl<'a> Eval<'a> {
    pub fn new(program: &'a Program, globals: &'a [Option<Value>], fuel: u64) -> Self {
        Self {
            program,
            globals,
            cells: &[],
            tokens: None,
            language: None,
            fuel,
            trap: Vec::new(),
            why: None,
            generic: false,
            calls: 0,
            types: Vec::new(),
        }
    }

    /// Uses up fuel.
    pub fn work(&mut self, amount: usize) -> Result<()> {
        match self.fuel.checked_sub(amount as u64) {
            Some(left) => {
                self.fuel = left;
                Ok(())
            }
            None => {
                self.fuel = 0;
                Err(Stop::Unknown)
            }
        }
    }

    /// Evaluates an expression that may use these locals.
    pub fn run(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        self.expr(e, locals)
    }

    /// Calls a function.
    pub fn call(&mut self, id: FuncId, args: Vec<Value>) -> Result {
        self.call_generic(id, Vec::new(), args)
    }

    /// Calls a function with type arguments.
    fn call_generic(&mut self, id: FuncId, types: Vec<Option<TyId>>, args: Vec<Value>) -> Result {
        let around = std::mem::replace(&mut self.types, types);
        let result = self.call_with(id, &[], args);
        self.types = around;
        result
    }

    /// What the type parameters of a function are when it is called with these. Those that are left out are the ones of the
    /// function that is running.
    fn types_inside(&self, id: FuncId, given: &[TyId]) -> Vec<Option<TyId>> {
        let left_out = self.program.funcs[id]
            .generics
            .len()
            .saturating_sub(given.len());
        let around = self.types.iter().copied().chain(std::iter::repeat(None));
        let given = given.iter().map(|ty| self.known(*ty));
        around.take(left_out).chain(given).collect()
    }

    /// A type in the function that is running, if it says nothing about unknown type parameters.
    fn known(&self, ty: TyId) -> Option<TyId> {
        match self.program.types.get(ty) {
            Ty::Param(index, _) => self.types.get(*index as usize).copied().flatten(),
            _ => (!is_generic(&self.program.types, ty)).then_some(ty),
        }
    }

    /// The function that a type has for a trait. `None` where [`crate::mono`] has more to think about.
    fn implementation(&self, of: TraitId, method: u32, ty: TyId) -> Option<FuncId> {
        let ty = self.known(ty)?;
        let mut all = self.program.impls.iter();
        let found = all.find(|one| one.of == of && one.ty == ty && one.generics.is_empty())?;
        let func = found.methods[method as usize];
        // The one that the trait has itself needs to know what `Self` is.
        (func != self.program.traits[of].methods[method as usize]).then_some(func)
    }

    fn call_with(&mut self, id: FuncId, captures: &[Value], args: Vec<Value>) -> Result {
        let func = &self.program.funcs[id];
        if func.is_async || func.inout_self {
            return Err(Stop::Unknown);
        }
        match &func.body {
            FuncBody::Intrinsic(name)
                if let Some(tag) = self.language
                    && crate::intrinsics::normalized(name.as_str()) == crate::locale::CURRENT =>
            {
                Ok(Value::Parts(Rc::new(vec![Value::Str(tag.into())])))
            }
            FuncBody::Intrinsic(name) => {
                let result =
                    intrinsic::call(self, name.as_str(), args, self.program.types.get(func.ret));
                self.explain(name.as_str(), result)
            }
            FuncBody::Kernel(kernel) => self.call(self.program.kernels[*kernel].reference, args),
            FuncBody::Expr(body) => {
                let mut locals = self.enter(func, captures, args)?;
                let result = self.body(body, &mut locals);
                self.calls -= 1;
                result
            }
            _ => Err(Stop::Unknown),
        }
    }

    /// Notes why a function of the library stops.
    fn explain<T>(&mut self, name: &str, result: Result<T>) -> Result<T> {
        if let Err(Stop::Trap) = result {
            let is_list = name.starts_with("list.") || name.starts_with("List.");
            self.why = Some(if is_list { Why::Outside } else { Why::Overflow });
        }
        result
    }

    fn enter(&mut self, func: &Func, captures: &[Value], args: Vec<Value>) -> Result<Locals> {
        if self.calls == MOST_CALLS {
            return Err(Stop::Unknown);
        }
        self.work(func.locals.len())?;
        self.calls += 1;
        let mut locals: Locals = captures.iter().cloned().map(Some).collect();
        locals.extend(args.into_iter().map(Some));
        locals.resize(func.locals.len(), None);
        Ok(locals)
    }

    fn body(&mut self, body: &Expr, locals: &mut Locals) -> Result {
        match self.expr(body, locals) {
            Err(Stop::Return(value)) => Ok(value),
            other => other,
        }
    }

    pub fn call_value(&mut self, callee: &Value, args: Vec<Value>) -> Result {
        match callee {
            Value::Func(id, captures) => {
                let around = std::mem::take(&mut self.types);
                let result = self.call_with(*id, captures, args);
                self.types = around;
                result
            }
            _ => Err(Stop::Unknown),
        }
    }

    fn all(&mut self, es: &[Expr], locals: &mut Locals) -> Result<Vec<Value>> {
        es.iter().map(|e| self.expr(e, locals)).collect()
    }

    fn truth(&mut self, e: &Expr, locals: &mut Locals) -> Result<bool> {
        match self.expr(e, locals)? {
            Value::Bool(b) => Ok(b),
            _ => Err(Stop::Unknown),
        }
    }

    fn expr(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        let result = self.value(e, locals);
        if let Err(Stop::Trap) = result {
            self.trap.push(e.span);
        }
        result
    }

    fn value(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        self.work(1)?;
        let program = self.program;
        Ok(match &e.kind {
            ExprKind::Const(c) => from_const(program, c, e.ty),
            ExprKind::Local(id) => {
                let value = locals.get(id.0 as usize).cloned().flatten();
                value.ok_or(Stop::Unknown)?
            }
            ExprKind::Global(id) => {
                let value = self.globals.get(id.0 as usize).cloned().flatten();
                value.ok_or(Stop::Unknown)?
            }
            ExprKind::Cell(id) => {
                let value = self.cells.get(id.0 as usize).cloned().flatten();
                value.ok_or(Stop::Unknown)?
            }
            ExprKind::Token(id) => {
                let tokens = self.tokens.ok_or(Stop::Unknown)?;
                tokens(*id).ok_or(Stop::Unknown)?
            }
            ExprKind::Unary(op, a) => {
                let a = self.expr(a, locals)?;
                unary(program, *op, e.ty, &a)?
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.expr(a, locals)?;
                let right = self.expr(b, locals)?;
                self.binary(*op, a.ty, &left, &right)?
            }
            ExprKind::And(a, b) => Value::Bool(self.truth(a, locals)? && self.truth(b, locals)?),
            ExprKind::Or(a, b) => Value::Bool(self.truth(a, locals)? || self.truth(b, locals)?),
            ExprKind::Convert(conversion, a) => {
                let value = self.expr(a, locals)?;
                convert(program, *conversion, a.ty, e.ty, value)?
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                Value::Parts(Rc::new(self.all(parts, locals)?))
            }
            ExprKind::Variant(case, parts) => {
                Value::Variant(*case, Rc::new(self.all(parts, locals)?))
            }
            ExprKind::Field(a, i) => match self.expr(a, locals)? {
                Value::Parts(parts) => parts.get(*i as usize).cloned().ok_or(Stop::Unknown)?,
                _ => return Err(Stop::Unknown),
            },
            ExprKind::None => Value::None,
            ExprKind::Some(a) => Value::Some(Rc::new(self.expr(a, locals)?)),
            ExprKind::List(items) => {
                let items = self.all(items, locals)?;
                if is_set(program, e.ty) {
                    self.set(items)?
                } else {
                    Value::list(items)
                }
            }
            ExprKind::Map(entries) => {
                let mut map = Vec::with_capacity(entries.len());
                for (k, v) in entries {
                    let key = self.expr(k, locals)?;
                    let value = self.expr(v, locals)?;
                    match self.find_key(&map, &key)? {
                        Some(known) => map[known].1 = value,
                        None => map.push((key, value)),
                    }
                }
                Value::Map(Rc::new(map))
            }
            ExprKind::Concat(parts) => {
                let mut text = String::new();
                for part in parts {
                    match self.expr(part, locals)? {
                        Value::Str(s) => text.push_str(&s),
                        _ => return Err(Stop::Unknown),
                    }
                }
                self.work(text.len() / 16)?;
                Value::text(text)
            }
            ExprKind::Call(func, types, args) => {
                let args = self.all(args, locals)?;
                let inside = self.types_inside(*func, types);
                self.call_generic(*func, inside, args)?
            }
            ExprKind::CallMut(func, types, place, args) => {
                let inside = self.types_inside(*func, types);
                self.call_mut(*func, inside, place, args, locals)?
            }
            ExprKind::CallValue(callee, args) => {
                let callee = self.expr(callee, locals)?;
                let args = self.all(args, locals)?;
                self.call_value(&callee, args)?
            }
            ExprKind::Closure(func, captures) => {
                Value::Func(*func, Rc::new(self.all(captures, locals)?))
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
                if self.truth(cond, locals)? {
                    self.expr(then, locals)?
                } else if let Some(or_else) = or_else {
                    self.expr(or_else, locals)?
                } else {
                    Value::Void
                }
            }
            ExprKind::Match(value, arms) => {
                let value = self.expr(value, locals)?;
                for arm in arms {
                    if self.pattern(&arm.pattern, &value, locals)?
                        && match &arm.guard {
                            Some(guard) => self.truth(guard, locals)?,
                            None => true,
                        }
                    {
                        return self.expr(&arm.body, locals);
                    }
                }
                return Err(Stop::Unknown);
            }
            ExprKind::Is(value, pattern) => {
                let value = self.expr(value, locals)?;
                Value::Bool(self.pattern(pattern, &value, locals)?)
            }
            ExprKind::Try { value, wrap } => match (self.expr(value, locals)?, wrap) {
                (Value::Some(v), None) => (*v).clone(),
                (Value::None, None) => return Err(Stop::Return(Value::None)),
                (Value::Variant(0, parts), _) if parts.len() == 1 => parts[0].clone(),
                (Value::Variant(1, parts), wrap) if parts.len() == 1 => {
                    let error = match wrap {
                        Some(case) => Value::Variant(*case, parts),
                        None => parts[0].clone(),
                    };
                    return Err(Stop::Return(Value::Variant(1, Rc::new(vec![error]))));
                }
                _ => return Err(Stop::Unknown),
            },
            ExprKind::CheckRefined(id, a) => {
                let value = self.expr(a, locals)?;
                match self.call(program.refined[*id].condition, vec![value.clone()])? {
                    Value::Bool(fits) => Value::option(fits.then_some(value)),
                    _ => return Err(Stop::Unknown),
                }
            }
            ExprKind::Panic(message) => {
                let message = self.expr(message, locals)?;
                self.why = Some(match message {
                    Value::Str(message) => Why::Panic(message.to_string()),
                    _ => Why::Panic(String::new()),
                });
                return Err(Stop::Trap);
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                let is_plain = args.is_empty() && type_args.is_empty();
                let found = is_plain.then(|| self.implementation(*of, *method, *self_ty));
                let Some(func) = found.flatten() else {
                    self.generic = true;
                    return Err(Stop::Unknown);
                };
                let values = self.all(values, locals)?;
                self.call(func, values)?
            }
            _ => return Err(Stop::Unknown),
        })
    }

    pub fn binary(&mut self, op: BinaryOp, ty: TyId, a: &Value, b: &Value) -> Result {
        use BinaryOp::*;
        let program = self.program;
        match op {
            Eq | Ne => {
                self.work(a.size(1 << 16).ok_or(Stop::Unknown)? / 4)?;
                if !in_order(program, ty, &mut Vec::new()) {
                    return Err(Stop::Unknown);
                }
                let same = a.equals(b).ok_or(Stop::Unknown)?;
                return Ok(Value::Bool(same == (op == Eq)));
            }
            Lt | Le | Gt | Ge => {
                return Value::compares(op, a, b)
                    .map(Value::Bool)
                    .ok_or(Stop::Unknown);
            }
            _ => {}
        }
        let is_zero = matches!(b, Value::Int(0));
        let why = &mut self.why;
        let mut trap = |r: std::result::Result<i128, c::Stop>| {
            r.map(Value::Int).map_err(|_| {
                let is_division = matches!(op, Div | Rem) && is_zero;
                *why = Some(if is_division {
                    Why::DividesByZero
                } else {
                    Why::Overflow
                });
                Stop::Trap
            })
        };
        match (a, b, program.types.get(ty)) {
            (Value::Int(a), Value::Int(b), Ty::Int(ty)) => trap(c::int_op(op, *ty, *a, *b)),
            (Value::Int(a), Value::Int(b), Ty::Dim(Dim::Bytes)) => match op {
                Div => Ok(Value::Float(c::bytes_ratio(*a, *b))),
                _ => trap(c::bytes_op(op, *a, *b)),
            },
            (Value::Int(a), Value::Float(b), Ty::Dim(Dim::Bytes)) => {
                trap(c::bytes_scale(op, *a, *b))
            }
            (Value::Float(a), Value::Float(b), Ty::Float32) => {
                Ok(Value::Float(f64::from(c::float_op(op, *a, *b) as f32)))
            }
            (Value::Float(a), Value::Float(b), _) => Ok(Value::Float(c::float_op(op, *a, *b))),
            _ => Err(Stop::Unknown),
        }
    }

    // Maps and sets

    /// Position of a key.
    pub fn find_key(&mut self, map: &[(Value, Value)], key: &Value) -> Result<Option<usize>> {
        self.find(map.iter().map(|(k, _)| k), key)
    }

    /// Position of an item of a set or a key of a map.
    pub fn find<'v>(
        &mut self,
        mut items: impl ExactSizeIterator<Item = &'v Value>,
        key: &Value,
    ) -> Result<Option<usize>> {
        self.work(items.len() / 4)?;
        if !key.is_plain_key() {
            return Err(Stop::Unknown);
        }
        Ok(items.position(|item| item.equals(key) == Some(true)))
    }

    /// The different items, in the order of their first appearance.
    pub fn set(&mut self, items: Vec<Value>) -> Result {
        let mut set: Vec<Value> = Vec::with_capacity(items.len());
        for item in items {
            if self.find(set.iter(), &item)?.is_none() {
                set.push(item);
            }
        }
        Ok(Value::list(set))
    }

    // Statements and patterns

    fn stmt(&mut self, s: &Stmt, locals: &mut Locals) -> Result<()> {
        match &s.kind {
            StmtKind::Let(id, value) => {
                let value = self.expr(value, locals)?;
                bind(locals, *id, value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let value = self.expr(value, locals)?;
                if !self.pattern(pattern, &value, locals)? {
                    if let Some(or_else) = or_else {
                        self.expr(or_else, locals)?;
                    }
                    return Err(Stop::Unknown);
                }
            }
            StmtKind::Assign(place, value) => {
                let path = self.path(place, locals)?;
                let value = self.expr(value, locals)?;
                *self.target(place, &path, true, locals)? = value;
            }
            StmtKind::AssignOp(op, place, value) => {
                let path = self.path(place, locals)?;
                let old = self.target(place, &path, false, locals)?.clone();
                let right = self.expr(value, locals)?;
                let new = self.binary(*op, place.ty, &old, &right);
                if let Err(Stop::Trap) = new {
                    self.trap.push(s.span);
                }
                let new = new?;
                *self.target(place, &path, false, locals)? = new;
            }
            StmtKind::Expr(e) => {
                self.expr(e, locals)?;
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => self.expr(value, locals)?,
                    None => Value::Void,
                };
                return Err(Stop::Return(value));
            }
            StmtKind::Break => return Err(Stop::Break),
            StmtKind::Continue => return Err(Stop::Continue),
            StmtKind::While(cond, body) => {
                while self.truth(cond, locals)? {
                    if !self.round(body, locals)? {
                        break;
                    }
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => self.each(pattern, iter, body, locals)?,
            StmtKind::Defer(_) | StmtKind::Expect(_) => return Err(Stop::Unknown),
        }
        Ok(())
    }

    /// Runs the body of a loop once. False after `break`.
    fn round(&mut self, body: &Expr, locals: &mut Locals) -> Result<bool> {
        match self.expr(body, locals) {
            Ok(_) | Err(Stop::Continue) => Ok(true),
            Err(Stop::Break) => Ok(false),
            Err(other) => Err(other),
        }
    }

    fn each(
        &mut self,
        pattern: &Pattern,
        iter: &Iter,
        body: &Expr,
        locals: &mut Locals,
    ) -> Result<()> {
        let run = |eval: &mut Self, item: Value, locals: &mut Locals| {
            if !eval.pattern(pattern, &item, locals)? {
                return Err(Stop::Unknown);
            }
            eval.round(body, locals)
        };
        match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let (Value::Int(start), Value::Int(end)) =
                    (self.expr(start, locals)?, self.expr(end, locals)?)
                else {
                    return Err(Stop::Unknown);
                };
                let mut at = start;
                while at < end || (at == end && !exclusive) {
                    if !run(self, Value::Int(at), locals)? {
                        break;
                    }
                    at += 1;
                }
            }
            Iter::Value(value) => {
                let items: Vec<Value> = match self.expr(value, locals)? {
                    Value::List(items) => items.to_vec(),
                    Value::Str(s) => s.chars().map(Value::Char).collect(),
                    Value::Map(map) => map
                        .iter()
                        .map(|(k, v)| Value::Parts(Rc::new(vec![k.clone(), v.clone()])))
                        .collect(),
                    _ => return Err(Stop::Unknown),
                };
                self.work(items.len())?;
                for item in items {
                    if !run(self, item, locals)? {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Tests a pattern and sets the names in it.
    pub fn pattern(&mut self, p: &Pattern, value: &Value, locals: &mut Locals) -> Result<bool> {
        self.work(1)?;
        Ok(match (p, value) {
            (Pattern::Any, _) => true,
            (Pattern::Bind(PatternVar::Local(id)), value) => {
                bind(locals, *id, value.clone());
                true
            }
            (Pattern::Bind(PatternVar::Cell(_)), _) => return Err(Stop::Unknown),
            (Pattern::Const(c), value) => {
                let constant = pattern_const(c)?;
                value.equals(&constant).ok_or(Stop::Unknown)?
            }
            (Pattern::Range(low, high, exclusive), value) => {
                let below = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                let low = Value::compares(BinaryOp::Le, &pattern_const(low)?, value);
                let high = Value::compares(below, value, &pattern_const(high)?);
                low.zip(high).map(|(a, b)| a && b).ok_or(Stop::Unknown)?
            }
            (Pattern::Variant(case, parts), Value::Variant(actual, values)) => {
                case == actual && self.patterns(parts, values, locals)?
            }
            (Pattern::None, Value::None) => true,
            (Pattern::None, Value::Some(_)) | (Pattern::Some(_), Value::None) => false,
            (Pattern::Some(part), Value::Some(value)) => self.pattern(part, value, locals)?,
            (Pattern::Tuple(parts), Value::Parts(values)) => {
                self.patterns(parts, values, locals)?
            }
            (Pattern::Or(parts), value) => {
                for part in parts {
                    if self.pattern(part, value, locals)? {
                        return Ok(true);
                    }
                }
                false
            }
            _ => return Err(Stop::Unknown),
        })
    }

    fn patterns(&mut self, ps: &[Pattern], values: &[Value], locals: &mut Locals) -> Result<bool> {
        for (p, value) in ps.iter().zip(values) {
            if !self.pattern(p, value, locals)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // Places

    /// Evaluates the indexes and keys in a path. Fields have none.
    fn path(&mut self, place: &Place, locals: &mut Locals) -> Result<Vec<Value>> {
        let steps = place.path.iter().map(|step| match step {
            PlaceStep::Field(_) => Ok(Value::Void),
            PlaceStep::Index(e) | PlaceStep::Key(e) => self.expr(e, locals),
        });
        steps.collect()
    }

    /// The value in a place. With `insert`, a last step to a missing key of a map makes an entry.
    fn target<'l>(
        &mut self,
        place: &Place,
        path: &[Value],
        insert: bool,
        locals: &'l mut Locals,
    ) -> Result<&'l mut Value> {
        let PlaceRoot::Local(root) = place.root else {
            return Err(Stop::Unknown);
        };
        let known = locals.get_mut(root.0 as usize).and_then(Option::as_mut);
        let mut at = known.ok_or(Stop::Unknown)?;
        for (i, (step, value)) in place.path.iter().zip(path).enumerate() {
            at = match (step, at, value) {
                (PlaceStep::Field(i), Value::Parts(parts), _) => {
                    self.own(parts)?;
                    &mut Rc::make_mut(parts)[*i as usize]
                }
                (PlaceStep::Index(_), Value::List(items), Value::Int(index)) => {
                    self.own(items)?;
                    let index = usize::try_from(*index).map_err(|_| Stop::Trap)?;
                    Rc::make_mut(items).get_mut(index).ok_or(Stop::Trap)?
                }
                (PlaceStep::Key(_), Value::Map(map), key) => {
                    let known = self.find_key(map, key)?;
                    self.own(map)?;
                    let map = Rc::make_mut(map);
                    let index = match known {
                        Some(index) => index,
                        None if insert && i + 1 == place.path.len() => {
                            map.push((key.clone(), Value::Void));
                            map.len() - 1
                        }
                        None => return Err(Stop::Unknown),
                    };
                    &mut map[index].1
                }
                _ => return Err(Stop::Unknown),
            };
        }
        Ok(at)
    }

    /// Counts the work of copying something shared before it is changed.
    pub fn own<T>(&mut self, items: &Rc<Vec<T>>) -> Result<()> {
        if Rc::strong_count(items) > 1 {
            self.work(items.len())?;
        }
        Ok(())
    }

    fn call_mut(
        &mut self,
        id: FuncId,
        types: Vec<Option<TyId>>,
        place: &Place,
        args: &[Expr],
        locals: &mut Locals,
    ) -> Result {
        let path = self.path(place, locals)?;
        let args = self.all(args, locals)?;
        // Taken out while the function runs, so that changing it doesn't copy it.
        let this = std::mem::replace(self.target(place, &path, false, locals)?, Value::Void);
        let func = &self.program.funcs[id];
        if func.is_async || !func.inout_self {
            return Err(Stop::Unknown);
        }
        let (this, result) = match &func.body {
            FuncBody::Intrinsic(name) => {
                let result = intrinsic::call_mut(self, name.as_str(), this, args);
                self.explain(name.as_str(), result)?
            }
            FuncBody::Expr(body) => {
                let mut all = vec![this];
                all.extend(args);
                let mut own = self.enter(func, &[], all)?;
                let around = std::mem::replace(&mut self.types, types);
                let result = self.body(body, &mut own);
                self.types = around;
                self.calls -= 1;
                let result = result?;
                (own[0].take().ok_or(Stop::Unknown)?, result)
            }
            _ => return Err(Stop::Unknown),
        };
        *self.target(place, &path, false, locals)? = this;
        Ok(result)
    }
}

/// Whether equality of values of this type is that of their parts in order: they hold no maps, sets or functions.
fn in_order(program: &Program, ty: TyId, seen: &mut Vec<TyId>) -> bool {
    if seen.contains(&ty) {
        return true;
    }
    let parts: Vec<TyId> = match program.types.get(ty) {
        Ty::Map(..) | Ty::Set(_) | Ty::Func { .. } => return false,
        Ty::Optional(t) | Ty::List(t) => vec![*t],
        Ty::Tuple(ts) => ts.clone(),
        Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
        Ty::Enum(id, _) => {
            let cases = &program.enums[*id].cases;
            cases
                .iter()
                .flat_map(|c| &c.payload)
                .map(|(_, ty)| *ty)
                .collect()
        }
        Ty::Refined(id) => vec![program.refined[*id].base],
        _ => return true,
    };
    seen.push(ty);
    parts.into_iter().all(|part| in_order(program, part, seen))
}

/// The value of a constant in a pattern. Its type isn't written down, so one that `float32` would round isn't known.
fn pattern_const(c: &Const) -> Result {
    Ok(match c {
        Const::Bool(b) => Value::Bool(*b),
        Const::Int(i) => Value::Int(*i),
        Const::Float(f) if f64::from(*f as f32) == *f => Value::Float(*f),
        Const::Float(_) => return Err(Stop::Unknown),
        Const::Char(c) => Value::Char(*c),
        Const::Str(s) => Value::text(s.as_str()),
        Const::Color(c) => Value::Color(*c),
        Const::Void => Value::Void,
    })
}

pub(super) fn unary(program: &Program, op: UnaryOp, ty: TyId, a: &Value) -> Result {
    Ok(match (op, a, program.types.get(ty)) {
        (UnaryOp::Not, Value::Bool(b), _) => Value::Bool(!b),
        (UnaryOp::Not, Value::Int(i), Ty::Int(ty)) => Value::Int(c::int_not(*ty, *i)),
        (UnaryOp::Neg, Value::Int(i), Ty::Int(ty)) => {
            Value::Int(c::int_negate(*ty, *i).map_err(|_| Stop::Trap)?)
        }
        (UnaryOp::Neg, Value::Int(i), Ty::Dim(Dim::Bytes)) => {
            Value::Int(c::int_negate(IntTy::I64, *i).map_err(|_| Stop::Trap)?)
        }
        (UnaryOp::Neg, Value::Float(f), _) => Value::Float(-f),
        _ => return Err(Stop::Unknown),
    })
}

pub(super) fn convert(
    program: &Program,
    conversion: Conversion,
    from: TyId,
    to: TyId,
    value: Value,
) -> Result {
    let from = underlying(program, from);
    Ok(match (conversion, value) {
        (Conversion::IntToInt, Value::Int(i)) => match program.types.get(to) {
            // The checker only converts what fits.
            Ty::Int(ty) if (ty.range().0..=ty.range().1).contains(&i) => Value::Int(i),
            _ => return Err(Stop::Unknown),
        },
        (Conversion::IntToFloat, Value::Int(i)) => match program.types.get(to) {
            Ty::Float32 => Value::Float(f64::from(i as f32)),
            _ => Value::Float(i as f64),
        },
        (Conversion::FloatToFloat, Value::Float(f)) => match program.types.get(to) {
            Ty::Float32 => Value::Float(f64::from(f as f32)),
            _ => Value::Float(f),
        },
        (Conversion::Retag | Conversion::Refine, value) => value,
        (Conversion::Wrap, value) => Value::Some(Rc::new(value)),
        (Conversion::ToString, value) => Value::text(match (value, program.types.get(from)) {
            (Value::Bool(b), _) => b.to_string(),
            (Value::Char(ch), _) => ch.to_string(),
            (Value::Str(s), _) => return Ok(Value::Str(s)),
            (Value::Color(color), _) => c::color_hex(color),
            (Value::Int(i), Ty::Dim(dim)) => c::dimension_to_string(*dim, i as f64),
            (Value::Int(i), _) => i.to_string(),
            (Value::Float(f), Ty::Dim(dim)) => c::dimension_to_string(*dim, f),
            (Value::Float(f), Ty::Float32) => c::float32_to_string(f as f32),
            (Value::Float(f), _) => c::float_to_string(f),
            _ => return Err(Stop::Unknown),
        }),
        _ => return Err(Stop::Unknown),
    })
}
