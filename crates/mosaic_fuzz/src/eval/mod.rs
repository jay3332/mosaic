//! A second opinion on what programs do: an interpreter for the trees of this crate, written from the specification.
//!
//! It is made to be simple, not fast. What isn't in the specification, or depends on the target, it doesn't know; the
//! generator writes such things only into programs without a prediction.

pub mod json;
pub mod library;
pub mod ops;

use std::cmp::Ordering;
use std::rc::Rc;

use crate::ast::*;
use crate::machine::{Cells, Screen, Tasks};
use crate::program::{ERROR, LESS, LOAD, OK, ORDER, RESULT};
use crate::value::{FuncValue, Value};

/// Why code doesn't go on with the next step.
#[derive(Clone, Debug)]
pub enum Exit {
    /// The program stops, with this code.
    Stop(&'static str),
    /// `return`.
    Return(Value),
    /// `break`.
    Break,
    /// `continue`.
    Continue,
    /// A task waits. It runs again from the start, with what it got so far.
    Wait,
    /// A task that waits is cancelled: only its `defer`s run.
    Cancel,
    /// The program takes too long for this interpreter.
    Fuel,
}

/// A value, or something that leaves.
pub type Outcome = Result<Value, Exit>;

/// A stop.
pub fn stop<T>(code: &'static str) -> Result<T, Exit> {
    Err(Exit::Stop(code))
}

/// The names that a running function sees.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// Local names, the newest last.
    pub vars: Vec<(Id, Value)>,
    /// Type parameters.
    pub types: Vec<(Id, Type)>,
    /// The component or service whose code it is, or which called it.
    pub this: Option<usize>,
    /// The block of a view that it stands in.
    pub block: Option<usize>,
    /// The type of its result.
    pub result: Option<Type>,
}

impl Frame {
    /// The value of a local name.
    pub fn var(&self, id: Id) -> Option<&Value> {
        self.vars.iter().rev().find(|(name, _)| *name == id).map(|(_, v)| v)
    }
}

/// Calls inside each other. The language allows at least 1000.
const DEPTH: usize = 300;

/// Runs a program.
pub struct Eval<'p> {
    /// The program.
    pub program: &'p Program,
    /// What it has printed.
    pub output: Vec<String>,
    /// How many more steps it may do.
    pub fuel: u64,
    /// States, properties and computed values.
    pub cells: Cells<'p>,
    /// Tasks.
    pub tasks: Tasks<'p>,
    /// Instances and what they show.
    pub screen: Screen<'p>,
    depth: usize,
}

impl<'p> Eval<'p> {
    /// A program that hasn't started.
    pub fn new(program: &'p Program, fuel: u64) -> Self {
        let (cells, tasks, screen) = (Cells::default(), Tasks::default(), Screen::default());
        Self { program, output: Vec::new(), fuel, cells, tasks, screen, depth: 0 }
    }

    fn step(&mut self) -> Result<(), Exit> {
        if self.fuel == 0 {
            return Err(Exit::Fuel);
        }
        self.fuel -= 1;
        Ok(())
    }

    /// Pays for a value with so many items, so that small programs with huge values end, too.
    pub(crate) fn pay(&mut self, count: usize) -> Result<(), Exit> {
        let cost = count as u64 / 8;
        if self.fuel < cost {
            self.fuel = 0;
            return Err(Exit::Fuel);
        }
        self.fuel -= cost;
        Ok(())
    }

    fn paid(&mut self, value: Outcome) -> Outcome {
        let value = value?;
        self.pay(match &value {
            Value::Str(text) => text.len(),
            Value::List(items) | Value::Set(items) => items.len(),
            Value::Map(entries) => entries.len(),
            _ => 0,
        })?;
        Ok(value)
    }

    /// Pays for what some functions of the library make before it is made.
    fn pay_first(&mut self, name: &str, args: &[(Option<&'static str>, Value)], length: usize) -> Result<(), Exit> {
        if let ("repeated" | "filled" | "pad_start" | "pad_end" | "padded" | "fixed", Some((_, Value::Int(_, times)))) =
            (name, args.first())
        {
            let times = usize::try_from(*times).unwrap_or(0);
            self.pay(times.saturating_mul(length.max(8)))?;
        }
        Ok(())
    }

    /// The base of a refinement type.
    fn base(&self, ty: &Type) -> Option<Type> {
        match ty {
            Type::Named(def, _) => match &self.program.types[*def].shape {
                Shape::Refined(base, ..) => Some(base.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The value of an expression.
    pub fn eval(&mut self, f: &mut Frame, e: &Expr) -> Outcome {
        let value = self.value(f, e)?;
        debug_assert!(
            self.has_type(&value, &e.ty.with(&f.types)),
            "{} has the type {} and gives {value:?}",
            crate::print::expression(self.program, e),
            crate::print::ty(self.program, &e.ty)
        );
        Ok(value)
    }

    /// Whether a value can have a type. This finds mistakes of the generator, which says a type for every expression.
    fn has_type(&self, value: &Value, ty: &Type) -> bool {
        match (ty, value) {
            (Type::Param(_) | Type::Text(_) | Type::View, _) | (Type::Func(..), Value::Func(_)) => true,
            (Type::Optional(_), Value::None) => true,
            (Type::Optional(of), Value::Some(value)) => self.has_type(value, of),
            (Type::Optional(_), _) => false,
            (Type::Bool, Value::Bool(_)) | (Type::Float, Value::Float(_)) | (Type::Float32, Value::Float32(_)) => true,
            (Type::Bytes, Value::Bytes(_)) | (Type::Char, Value::Char(_)) | (Type::Str, Value::Str(_)) => true,
            (Type::Color, Value::Color(_)) => true,
            (Type::Int(kind), Value::Int(is, _)) => kind == is,
            (Type::Dim(dim), Value::Dim(is, _)) => dim == is,
            (Type::List(of), Value::List(items)) | (Type::Set(of), Value::Set(items)) => {
                items.iter().all(|item| self.has_type(item, of))
            }
            (Type::Map(key, of), Value::Map(all)) => all.iter().all(|(k, v)| self.has_type(k, key) && self.has_type(v, of)),
            (Type::Tuple(types), Value::Tuple(parts)) => {
                types.len() == parts.len() && types.iter().zip(&**parts).all(|(ty, part)| self.has_type(part, ty))
            }
            (Type::Named(def, _), Value::Struct(is, _) | Value::Enum(is, ..)) if def == is => true,
            (Type::Named(def, _), _) => match &self.program.types[*def].shape {
                Shape::Refined(base, ..) => self.has_type(value, base),
                _ => false,
            },
            // A call whose value nobody takes.
            (Type::Void, _) => true,
            _ => false,
        }
    }

    fn value(&mut self, f: &mut Frame, e: &Expr) -> Outcome {
        self.step()?;
        Ok(match &e.kind {
            Kind::Lit(value, _) => value.clone(),
            Kind::None => Value::None,
            Kind::Var(id) => match f.var(*id) {
                Some(value) => value.clone(),
                None => return self.block_var(f, *id),
            },
            Kind::Const(id) => {
                let program = self.program;
                let value = program.constant(*id).expect("the constant exists");
                self.eval(&mut Frame::default(), value)?
            }
            Kind::Member(id) => return self.member(f, *id),
            Kind::Consumed(part) => return self.consumed(f, *part),
            Kind::Shared(part, id) => return self.shared(f, *part, *id),
            Kind::Convert(inner) => {
                let value = self.eval(f, inner)?;
                ops::convert(value, &inner.ty, &e.ty, &|ty| self.base(ty))
            }
            Kind::Call { func, types, args, .. } => {
                let types = types.iter().map(|t| t.with(&f.types)).collect();
                let args = self.args(f, args, &self.program.funcs[*func].params)?;
                if self.program.funcs[*func].mode == Mode::Async {
                    return self.start_call(f, *func, args);
                }
                return self.call(f, *func, types, args, None);
            }
            Kind::Method { on, func, args } => return self.method(f, on, *func, args),
            Kind::TypeCall { of, func, args } => {
                let of = of.with(&f.types);
                let func = self.implementation(*func, |p, i| p.impls[i].ty == of);
                let args = self.args(f, args, &self.program.funcs[func].params)?;
                return self.call_with_self_type(f, func, args, of);
            }
            Kind::Library { on, name, args } => {
                if let (Kind::Member(id), Type::Named(LOAD, _)) = (&on.kind, &on.ty) {
                    return if *name == "reload" { self.reload(f, *id) } else { self.last_ready(f, *id) };
                }
                let value = self.eval(f, on)?;
                let args = self.lib_args(f, args.as_deref().unwrap_or(&[]))?;
                self.pay_first(name, &args, if let Value::Str(text) = &value { text.len() } else { 0 })?;
                let value = self.library(value, name, args, &e.ty);
                return self.paid(value);
            }
            Kind::LibraryStatic { of, name, args } => {
                let args = self.lib_args(f, args)?;
                let result = e.ty.with(&f.types);
                self.pay_first(name, &args, 0)?;
                let value = self.library_static(of.as_ref(), name, args, &result);
                return self.paid(value);
            }
            Kind::Field(on, field) => match self.eval(f, on)? {
                Value::Struct(_, fields) => fields[*field].clone(),
                other => panic!("a field of {other:?}"),
            },
            Kind::Computed(on, func) => {
                let value = self.eval(f, on)?;
                return self.call(f, *func, Vec::new(), Vec::new(), Some(value));
            }
            Kind::Part(on, part) => match self.eval(f, on)? {
                Value::Tuple(parts) => parts[*part].clone(),
                other => panic!("a part of {other:?}"),
            },
            Kind::Index(on, index) => {
                let on = self.eval(f, on)?;
                let index = self.eval(f, index)?;
                match on {
                    Value::Map(entries) => Value::optional(find_key(&entries, &index).map(|i| entries[i].1.clone())),
                    _ => match usize::try_from(index.as_int()).ok().and_then(|i| on.items().get(i).cloned()) {
                        Some(item) => item,
                        None => return stop("list.index"),
                    },
                }
            }
            Kind::Chain(on, hole, rest) => match self.eval(f, on)? {
                Value::None => {
                    if e.ty == Type::Void {
                        Value::Unit
                    } else {
                        Value::None
                    }
                }
                Value::Some(value) => {
                    f.vars.push((*hole, (*value).clone()));
                    let value = self.eval(f, rest)?;
                    f.vars.pop();
                    if matches!(rest.ty, Type::Optional(_) | Type::Void) { value } else { Value::optional(Some(value)) }
                }
                other => panic!("?. on {other:?}"),
            },
            Kind::Binary(op, a, b) => {
                let a = self.eval(f, a)?;
                let b = self.eval(f, b)?;
                let value = self.operator(*op, &a, &b);
                return self.paid(value);
            }
            Kind::Negate(a) => return ops::negate(&self.eval(f, a)?),
            Kind::Not(a) => ops::not(&self.eval(f, a)?),
            Kind::Both(a, b) => {
                if !self.eval(f, a)?.as_bool() {
                    return Ok(Value::Bool(false));
                }
                self.eval(f, b)?
            }
            Kind::Either(a, b) => {
                if self.eval(f, a)?.as_bool() {
                    return Ok(Value::Bool(true));
                }
                self.eval(f, b)?
            }
            Kind::Default(a, b) => match self.eval(f, a)? {
                Value::None => self.eval(f, b)?,
                // `T?? ?? T?` and `T? ?? T?` differ only in the type of the right side.
                Value::Some(value) if a.ty == e.ty => Value::Some(value),
                Value::Some(value) => (*value).clone(),
                other => panic!("?? on {other:?}"),
            },
            Kind::In(a, b) => {
                let a = self.eval(f, a)?;
                Value::Bool(match self.eval(f, b)? {
                    Value::List(items) => items.iter().any(|x| x.equals(&a)),
                    Value::Set(items) => items.iter().any(|x| x.same_key(&a)),
                    Value::Map(entries) => find_key(&entries, &a).is_some(),
                    other => panic!("in {other:?}"),
                })
            }
            Kind::Within(x, a, b, closed) => {
                let x = self.eval(f, x)?;
                let a = self.eval(f, a)?;
                let b = self.eval(f, b)?;
                let above = self.operator(Op::Le, &a, &x)?.as_bool();
                let below = self.operator(if *closed { Op::Le } else { Op::Lt }, &x, &b)?.as_bool();
                Value::Bool(above && below)
            }
            Kind::Is(a, pat) => {
                let value = self.eval(f, a)?;
                let count = f.vars.len();
                let is = self.matches_opened(f, pat, &value)?;
                f.vars.truncate(count);
                Value::Bool(is)
            }
            Kind::Range(a, b, closed) => {
                let a = self.eval(f, a)?;
                let b = self.eval(f, b)?;
                Value::list(self.range(&a, &b, *closed)?)
            }
            Kind::Quantifier { all, names, over, only, body } => {
                let items = self.eval(f, over)?.items().clone();
                Value::Bool(self.quantify(f, *all, names, &items, only.as_deref(), body)?)
            }
            Kind::If(choice) => {
                let count = f.vars.len();
                let holds = self.conds(f, &choice.conds)?;
                let value = if holds {
                    self.block(f, &choice.then)?
                } else {
                    f.vars.truncate(count);
                    match &choice.other {
                        Some(other) => self.block(f, other)?,
                        None => Value::Unit,
                    }
                };
                f.vars.truncate(count);
                value
            }
            Kind::Match(choice) => {
                let on = self.eval(f, &choice.on)?;
                for arm in &choice.arms {
                    let count = f.vars.len();
                    if self.matches_opened(f, &arm.pat, &on)?
                        && match &arm.guard {
                            Some(guard) => self.eval(f, guard)?.as_bool(),
                            None => true,
                        }
                    {
                        let value = self.block(f, &arm.body)?;
                        f.vars.truncate(count);
                        return Ok(value);
                    }
                    f.vars.truncate(count);
                }
                panic!("no arm for {on:?}")
            }
            Kind::List(items) => {
                let mut values = Vec::new();
                for item in items {
                    values.push(self.eval(f, item)?);
                }
                if matches!(e.ty, Type::Set(_)) { set(values) } else { Value::list(values) }
            }
            Kind::Map(entries) => {
                let mut all = Vec::new();
                for (key, value) in entries {
                    let key = self.eval(f, key)?;
                    let value = self.eval(f, value)?;
                    put(&mut all, key, value);
                }
                Value::Map(Rc::new(all))
            }
            Kind::Tuple(parts) => {
                let mut values = Vec::new();
                for part in parts {
                    values.push(self.eval(f, part)?);
                }
                Value::Tuple(Rc::new(values))
            }
            Kind::New(args) => {
                let Type::Named(def, _) = e.ty else { panic!("a new {:?}", e.ty) };
                let Shape::Struct(fields) = &self.program.types[def].shape else { panic!("not a struct") };
                Value::Struct(def, Rc::new(self.args(f, args, fields)?))
            }
            Kind::With(on, changed) => {
                let Value::Struct(def, fields) = self.eval(f, on)? else { panic!("with() of something else") };
                let mut fields = (*fields).clone();
                for (field, value) in changed {
                    fields[*field] = self.eval(f, value)?;
                }
                Value::Struct(def, Rc::new(fields))
            }
            Kind::Case { case, args, .. } => {
                let Type::Named(def, _) = e.ty else { panic!("a case of {:?}", e.ty) };
                let Shape::Enum(cases) = &self.program.types[def].shape else { panic!("not an enum") };
                Value::Enum(def, *case, Rc::new(self.args(f, args, &cases[*case].1)?))
            }
            Kind::Lambda(lambda) => Value::Func(Rc::new(FuncValue::Lambda {
                code: lambda.clone(),
                captured: match f.block {
                    Some(_) => self.block_names(f, &crate::walk::uses(e))?.into_iter().chain(f.vars.iter().cloned()).collect(),
                    None => f.vars.clone(),
                },
                types: f.types.clone(),
                this: f.this,
            })),
            Kind::Apply(on, args) => {
                let on = self.eval(f, on)?;
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval(f, arg)?);
                }
                return self.apply(&on, values);
            }
            Kind::Interpolation(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        Piece::Text(part) => text.push_str(part),
                        Piece::Value(part) => {
                            let value = self.eval(f, part)?;
                            text.push_str(&self.describe(&value)?);
                        }
                    }
                }
                self.pay(text.len())?;
                Value::Str(text.into())
            }
            Kind::Try(inner) => return self.try_(f, inner),
            Kind::FuncValue(func) => Value::Func(Rc::new(FuncValue::Named(*func, f.this))),
            Kind::Refine(def, value) => {
                let value = self.eval(f, value)?;
                Value::optional(self.fits(*def, &value).then_some(value))
            }
            Kind::Emit(event, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval(f, arg)?);
                }
                return self.emit(f, *event, values);
            }
            Kind::Await(inner) => return self.await_(f, inner),
            Kind::Spawn(inner) => return self.spawn(f, inner),
            Kind::Sleep(_) => panic!("a sleep that isn't awaited"),
            // Nobody knows its value.
            Kind::Raw(_) => return Err(Exit::Fuel),
        })
    }

    /// Whether a value fits the condition of a refinement type, and those of its bases.
    pub fn fits(&mut self, def: usize, value: &Value) -> bool {
        let program = self.program;
        let Shape::Refined(base, this, cond) = &program.types[def].shape else { return true };
        if let Type::Named(base, _) = base
            && !self.fits(*base, value)
        {
            return false;
        }
        let mut f = Frame { vars: vec![(*this, value.clone())], ..Frame::default() };
        matches!(self.eval(&mut f, cond), Ok(Value::Bool(true)))
    }

    fn quantify(
        &mut self,
        f: &mut Frame,
        all: bool,
        names: &[Id],
        items: &Rc<Vec<Value>>,
        only: Option<&Expr>,
        body: &Expr,
    ) -> Result<bool, Exit> {
        let Some((first, rest)) = names.split_first() else {
            if let Some(only) = only
                && !self.eval(f, only)?.as_bool()
            {
                return Ok(all);
            }
            return Ok(self.eval(f, body)?.as_bool());
        };
        for item in items.iter() {
            f.vars.push((*first, item.clone()));
            let holds = self.quantify(f, all, rest, items, only, body)?;
            f.vars.pop();
            if holds != all {
                return Ok(!all);
            }
        }
        Ok(all)
    }

    fn range(&mut self, a: &Value, b: &Value, closed: bool) -> Result<Vec<Value>, Exit> {
        let Value::Int(kind, low) = a else { panic!("a range of {a:?}") };
        let high = b.as_int() + i128::from(closed);
        if high - low > 10_000 {
            return Err(Exit::Fuel);
        }
        self.pay((high - low).max(0) as usize)?;
        Ok((*low..high).map(|n| Value::Int(*kind, n)).collect())
    }

    /// Evaluates arguments as they are written, then the defaults that are needed. Gives them in the order of the parameters.
    pub fn args(&mut self, f: &mut Frame, args: &[Arg], params: &[Field]) -> Result<Vec<Value>, Exit> {
        let mut values = vec![None; params.len()];
        for arg in args {
            values[arg.param] = Some(self.eval(f, &arg.value)?);
        }
        let mut all = Vec::new();
        for (value, param) in values.into_iter().zip(params) {
            all.push(match (value, &param.default) {
                (Some(value), _) => value,
                (None, Some(default)) => self.eval(&mut Frame::default(), default)?,
                (None, None) => panic!("an argument is missing"),
            });
        }
        Ok(all)
    }

    /// Evaluates arguments for a function of the program.
    pub fn arguments(&mut self, f: &mut Frame, args: &[Arg], func: usize) -> Result<Vec<Value>, Exit> {
        self.args(f, args, &self.program.funcs[func].params)
    }

    fn lib_args(&mut self, f: &mut Frame, args: &[LibArg]) -> Result<Vec<(Option<&'static str>, Value)>, Exit> {
        args.iter().map(|arg| Ok((arg.label, self.eval(f, &arg.value)?))).collect()
    }

    /// Calls a function of the program.
    pub fn call(&mut self, f: &Frame, func: usize, types: Vec<Type>, args: Vec<Value>, this: Option<Value>) -> Outcome {
        self.call_and_self(f, func, types, args, this).map(|(value, _)| value)
    }

    /// Calls a function. Also gives the value that `self` has at the end.
    fn call_and_self(
        &mut self,
        f: &Frame,
        func: usize,
        types: Vec<Type>,
        args: Vec<Value>,
        this: Option<Value>,
    ) -> Result<(Value, Option<Value>), Exit> {
        let func = &self.program.funcs[func];
        let mut frame = Frame {
            types: func.generics.iter().map(|(id, _)| *id).zip(types).collect(),
            this: f.this,
            result: Some(func.result.clone()),
            ..Frame::default()
        };
        frame.vars.extend(func.params.iter().map(|p| p.name.expect("parameters have names")).zip(args));
        let has_self = this.is_some();
        if let Some(this) = this {
            frame.vars.push((func.this, this));
        }
        let value = self.body(&mut frame, func.body.as_ref().expect("the function has a body"))?;
        Ok((value, if has_self { frame.var(func.this).cloned() } else { None }))
    }

    fn call_with_self_type(&mut self, f: &Frame, func: usize, args: Vec<Value>, _of: Type) -> Outcome {
        self.call(f, func, Vec::new(), args, None)
    }

    /// Runs the body of a function or lambda.
    pub fn body(&mut self, f: &mut Frame, body: &Body) -> Outcome {
        if self.depth >= DEPTH {
            return Err(Exit::Fuel);
        }
        self.depth += 1;
        let result = match body {
            Body::Expr(e) => self.eval(f, e),
            Body::Block(block) => self.block(f, block).map(|_| Value::Unit),
        };
        self.depth -= 1;
        match result {
            Err(Exit::Return(value)) => Ok(value),
            other => other,
        }
    }

    /// Calls a function value.
    pub fn apply(&mut self, func: &Value, args: Vec<Value>) -> Outcome {
        self.step()?;
        let Value::Func(func) = func else { panic!("a call of {func:?}") };
        match &**func {
            FuncValue::Named(func, this) => {
                let f = Frame { this: *this, ..Frame::default() };
                self.call(&f, *func, Vec::new(), args, None)
            }
            FuncValue::Lambda { code, captured, types, this } => {
                let mut f = Frame { vars: captured.clone(), types: types.clone(), this: *this, ..Frame::default() };
                f.vars.extend(code.params.iter().zip(args).filter_map(|((id, _), value)| Some(((*id)?, value))));
                f.result = None;
                self.body(&mut f, &code.body)
            }
        }
    }

    /// The function that a value has for one of a trait.
    fn implementation(&self, func: usize, fits: impl Fn(&Program, usize) -> bool) -> usize {
        let p = self.program;
        let Owner::Trait(of) = p.funcs[func].owner else { return func };
        let name = p.name(p.funcs[func].name);
        (0..p.impls.len())
            .find(|i| p.impls[*i].of == Bound::Trait(of) && fits(p, *i))
            .and_then(|i| p.impls[i].funcs.iter().copied().find(|g| p.name(p.funcs[*g].name) == name))
            .unwrap_or(func)
    }

    fn method(&mut self, f: &mut Frame, on: &Expr, func: usize, args: &[Arg]) -> Outcome {
        let program = self.program;
        if let Kind::Consumed(part) = on.kind
            && let crate::ui::PartKind::Service(_) = program.parts[part].kind
        {
            let args = self.args(f, args, &program.funcs[func].params)?;
            return self.call_service(f, part, func, args);
        }
        let value = self.eval(f, on)?;
        let args = self.args(f, args, &program.funcs[func].params)?;
        let func = self.implementation(func, |p, i| is_of(&value, &p.impls[i].ty));
        self.call(f, func, Vec::new(), args, Some(value))
    }

    fn try_(&mut self, f: &mut Frame, inner: &Expr) -> Outcome {
        match self.eval(f, inner)? {
            Value::None => Err(Exit::Return(Value::None)),
            Value::Some(value) => Ok((*value).clone()),
            Value::Enum(RESULT, OK, parts) => Ok(parts.first().cloned().unwrap_or(Value::Unit)),
            Value::Enum(RESULT, ERROR, parts) => {
                let error = parts[0].clone();
                let Type::Named(RESULT, from) = &inner.ty else { panic!("? on {:?}", inner.ty) };
                let error = match &f.result {
                    Some(Type::Named(RESULT, to)) if to[1] != from[1] => {
                        let Type::Named(def, _) = &to[1] else { panic!("no case for the error") };
                        let Shape::Enum(cases) = &self.program.types[*def].shape else { panic!("no case for the error") };
                        let case = (cases.iter())
                            .position(|(_, parts)| parts.len() == 1 && parts[0].ty == from[1])
                            .expect("a case for the error");
                        Value::Enum(*def, case, Rc::new(vec![error]))
                    }
                    _ => error,
                };
                Err(Exit::Return(Value::Enum(RESULT, ERROR, Rc::new(vec![error]))))
            }
            other => panic!("? on {other:?}"),
        }
    }

    /// The text of a value in an interpolation.
    pub fn describe(&mut self, value: &Value) -> Result<String, Exit> {
        if let Some(text) = value.describe() {
            return Ok(text);
        }
        let func = self.extended(Bound::Describable, value).expect("the type is Describable");
        self.step()?;
        let text = self.call(&Frame::default(), func, Vec::new(), Vec::new(), Some(value.clone()))?;
        Ok(text.as_str().to_string())
    }

    fn extended(&self, bound: Bound, value: &Value) -> Option<usize> {
        let of = self.program.impls.iter().find(|i| i.of == bound && is_of(value, &i.ty))?;
        Some(of.funcs[0])
    }

    /// `a.compare(b)`.
    pub fn compare(&mut self, a: &Value, b: &Value) -> Result<Ordering, Exit> {
        if let Some(order) = a.compare(b) {
            return Ok(order);
        }
        if let (Value::Tuple(a), Value::Tuple(b)) = (a, b) {
            for (a, b) in a.iter().zip(b.iter()) {
                let order = self.compare(a, b)?;
                if order != Ordering::Equal {
                    return Ok(order);
                }
            }
            return Ok(Ordering::Equal);
        }
        self.step()?;
        let func = self.extended(Bound::Comparable, a).unwrap_or_else(|| panic!("{a:?} has no order with {b:?}"));
        let order = self.call(&Frame::default(), func, Vec::new(), vec![b.clone()], Some(a.clone()))?;
        Ok(match order {
            Value::Enum(ORDER, case, _) => [Ordering::Less, Ordering::Equal, Ordering::Greater][case - LESS],
            other => panic!("compare() gave {other:?}"),
        })
    }

    /// `a op b`.
    pub fn operator(&mut self, op: Op, a: &Value, b: &Value) -> Outcome {
        let holds = match op {
            Op::Eq => a.equals(b),
            Op::Ne => !a.equals(b),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let is_number = matches!(a, Value::Float(_) | Value::Float32(_) | Value::Dim(..));
                if is_number && (a.as_float().is_nan() || b.as_float().is_nan()) {
                    false
                } else {
                    let order = self.compare(a, b)?;
                    match op {
                        Op::Lt => order.is_lt(),
                        Op::Le => order.is_le(),
                        Op::Gt => order.is_gt(),
                        _ => order.is_ge(),
                    }
                }
            }
            _ => {
                let value = ops::binary(op, a, b);
                return self.paid(value);
            }
        };
        Ok(Value::Bool(holds))
    }

    /// Whether conditions hold. Binds their names.
    pub fn conds(&mut self, f: &mut Frame, conds: &[Cond]) -> Result<bool, Exit> {
        for cond in conds {
            let holds = match cond {
                Cond::Test(e) => self.eval(f, e)?.as_bool(),
                Cond::Let(pat, e) => {
                    let value = self.eval(f, e)?;
                    self.matches_opened(f, pat, &value)?
                }
            };
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Matches a pattern where an optional is opened first. Binds its names.
    pub fn matches_opened(&mut self, f: &mut Frame, pat: &Pat, value: &Value) -> Result<bool, Exit> {
        match (pat, value) {
            (Pat::Any, _) | (Pat::None, Value::None) => Ok(true),
            (Pat::Or(all), _) => {
                for one in all {
                    let count = f.vars.len();
                    if self.matches_opened(f, one, value)? {
                        return Ok(true);
                    }
                    f.vars.truncate(count);
                }
                Ok(false)
            }
            (_, Value::None) | (Pat::None, _) => Ok(false),
            (_, Value::Some(inner)) => self.matches(f, pat, inner),
            _ => self.matches(f, pat, value),
        }
    }

    /// Matches a pattern and binds its names.
    pub fn matches(&mut self, f: &mut Frame, pat: &Pat, value: &Value) -> Result<bool, Exit> {
        // A name and `_` take an optional as it is. Everything else is for what is in it.
        let opened = match (pat, value) {
            (Pat::Any | Pat::Name(_) | Pat::None | Pat::Or(_), _) => None,
            (_, Value::None) => return Ok(false),
            (_, Value::Some(inner)) => Some((**inner).clone()),
            _ => None,
        };
        let value = opened.as_ref().unwrap_or(value);
        Ok(match pat {
            Pat::Any => true,
            Pat::Name(id) => {
                f.vars.push((*id, value.clone()));
                true
            }
            Pat::None => matches!(value, Value::None),
            Pat::Lit(e) => self.eval(f, e)?.equals(value),
            Pat::Range(a, b, closed) => {
                let a = self.eval(f, a)?;
                let b = self.eval(f, b)?;
                self.operator(Op::Le, &a, value)?.as_bool()
                    && self.operator(if *closed { Op::Le } else { Op::Lt }, value, &b)?.as_bool()
            }
            Pat::Case(_, case, parts) => {
                let Value::Enum(_, is, values) = value else { panic!("a case for {value:?}") };
                if is != case {
                    return Ok(false);
                }
                for (part, value) in parts.iter().flatten().zip(values.iter()) {
                    if !self.matches(f, part, value)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pat::Tuple(parts) => {
                let Value::Tuple(values) = value else { panic!("a tuple for {value:?}") };
                for (part, value) in parts.iter().zip(values.iter()) {
                    if !self.matches(f, part, value)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pat::Or(all) => {
                for one in all {
                    let count = f.vars.len();
                    if self.matches(f, one, value)? {
                        return Ok(true);
                    }
                    f.vars.truncate(count);
                }
                false
            }
        })
    }

    /// Runs a block, then its `defer`s. The value is that of its last statement, if this is an expression.
    pub fn block(&mut self, f: &mut Frame, block: &Block) -> Outcome {
        let count = f.vars.len();
        let mut defers = Vec::new();
        let result = self.statements(f, block, &mut defers);
        if !matches!(result, Err(Exit::Stop(_) | Exit::Fuel | Exit::Wait)) {
            self.run_defers(f, defers)?;
        }
        f.vars.truncate(count);
        result
    }

    /// Runs `defer`s, the last one first.
    pub fn run_defers(&mut self, f: &mut Frame, defers: Vec<&Block>) -> Result<(), Exit> {
        for block in defers.into_iter().rev() {
            self.block(f, block)?;
        }
        Ok(())
    }

    /// Runs statements, and notes the `defer`s that are reached.
    pub fn statements<'a>(&mut self, f: &mut Frame, block: &'a Block, defers: &mut Vec<&'a Block>) -> Outcome {
        let mut last = Value::Unit;
        for stmt in block {
            last = Value::Unit;
            match stmt {
                Stmt::Defer(block) => defers.push(block),
                Stmt::Expr(e) => last = self.eval(f, e)?,
                _ => self.stmt(f, stmt)?,
            }
        }
        Ok(last)
    }

    /// Runs one statement.
    pub fn stmt(&mut self, f: &mut Frame, stmt: &Stmt) -> Result<(), Exit> {
        self.step()?;
        match stmt {
            Stmt::Let { pat, value, other, .. } => {
                let value = self.eval(f, value)?;
                match other {
                    None => {
                        let does = self.matches(f, pat, &value)?;
                        assert!(does, "a pattern of `let` that doesn't match");
                    }
                    Some(other) => {
                        let count = f.vars.len();
                        if !self.matches_opened(f, pat, &value)? {
                            f.vars.truncate(count);
                            self.block(f, other)?;
                            panic!("the block after `else` goes on");
                        }
                    }
                }
            }
            Stmt::Assign(place, op, value) => {
                let steps = self.steps(f, place)?;
                let before = match op {
                    Some(_) => {
                        let whole = self.root(f, place.root)?;
                        Some(read(&whole, &steps)?)
                    }
                    None => None,
                };
                let mut value = self.eval(f, value)?;
                if let (Some(op), Some(before)) = (op, before) {
                    let result = self.operator(*op, &before, &value)?;
                    // The result of the operator fits the place by a conversion, as for `r += 0.5` on a float.
                    value = result;
                }
                let whole = self.root(f, place.root)?;
                self.set_root(f, place.root, write(&whole, &steps, value)?)?;
            }
            Stmt::Mutate { on, name, args, into } => {
                let steps = self.steps(f, on)?;
                let args = self.lib_args(f, args)?;
                let whole = self.root(f, on.root)?;
                let before = read(&whole, &steps)?;
                let (result, after) = self.library_mutating(before, name, args)?;
                let after = self.paid(Ok(after))?;
                let whole = self.root(f, on.root)?;
                self.set_root(f, on.root, write(&whole, &steps, after)?)?;
                if let Some((id, _)) = into {
                    f.vars.push((*id, result));
                }
            }
            Stmt::MutateOwn { on, func, args, into } => {
                let steps = self.steps(f, on)?;
                let args = self.args(f, args, &self.program.funcs[*func].params)?;
                let whole = self.root(f, on.root)?;
                let before = read(&whole, &steps)?;
                let (result, after) = self.call_and_self(f, *func, Vec::new(), args, Some(before))?;
                let whole = self.root(f, on.root)?;
                self.set_root(f, on.root, write(&whole, &steps, after.expect("self has a value"))?)?;
                if let Some((id, _)) = into {
                    f.vars.push((*id, result));
                }
            }
            Stmt::Expr(e) => {
                self.eval(f, e)?;
            }
            Stmt::Print(e) => {
                let text = self.eval(f, e)?;
                self.print(text.as_str())?;
            }
            Stmt::While(conds, body) => loop {
                self.step()?;
                let count = f.vars.len();
                let holds = self.conds(f, conds)?;
                let result = if holds { self.block(f, body).map(|_| ()) } else { Err(Exit::Break) };
                f.vars.truncate(count);
                match result {
                    Ok(()) | Err(Exit::Continue) => {}
                    Err(Exit::Break) => break,
                    Err(other) => return Err(other),
                }
            },
            Stmt::For(pat, over, body) => {
                let items = self.items(f, over)?;
                for item in items {
                    self.step()?;
                    let count = f.vars.len();
                    let does = self.matches(f, pat, &item)?;
                    assert!(does, "a pattern of `for` that doesn't match");
                    let result = self.block(f, body);
                    f.vars.truncate(count);
                    match result {
                        Ok(_) | Err(Exit::Continue) => {}
                        Err(Exit::Break) => break,
                        Err(other) => return Err(other),
                    }
                }
            }
            Stmt::Return(None) => return Err(Exit::Return(Value::Unit)),
            Stmt::Return(Some(e)) => {
                let value = self.eval(f, e)?;
                return Err(Exit::Return(value));
            }
            Stmt::Break => return Err(Exit::Break),
            Stmt::Continue => return Err(Exit::Continue),
            Stmt::Defer(_) => panic!("a `defer` that isn't in a block"),
            Stmt::Raw(_) => return Err(Exit::Fuel),
        }
        Ok(())
    }

    /// What `for` goes through.
    pub fn items(&mut self, f: &mut Frame, over: &Expr) -> Result<Vec<Value>, Exit> {
        if let Kind::Range(a, b, closed) = &over.kind {
            let a = self.eval(f, a)?;
            let b = self.eval(f, b)?;
            return self.range(&a, &b, *closed);
        }
        Ok(match self.eval(f, over)? {
            Value::List(items) | Value::Set(items) => (*items).clone(),
            Value::Map(entries) => {
                entries.iter().map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()]))).collect()
            }
            Value::Str(text) => text.chars().map(Value::Char).collect(),
            other => panic!("for in {other:?}"),
        })
    }

    /// The way to a place, with the values of the indexes.
    pub fn steps(&mut self, f: &mut Frame, place: &Place) -> Result<Vec<Value>, Exit> {
        place
            .path
            .iter()
            .map(|step| match step {
                Step::Field(_, n) | Step::Part(n) => Ok(Value::Int(IntKind::U64, *n as i128)),
                Step::Index(e) => self.eval(f, e),
            })
            .collect()
    }

    /// The value of a variable.
    pub fn root(&mut self, f: &mut Frame, root: Root) -> Outcome {
        match root {
            Root::Local(id) => Ok(f.var(id).cloned().expect("the variable exists")),
            Root::This => Ok(f.vars.iter().rev().find_map(|(id, v)| self.is_self(*id).then(|| v.clone())).expect("self")),
            Root::State(id) => self.member(f, id),
        }
    }

    fn is_self(&self, id: Id) -> bool {
        self.program.name(id) == "self"
    }

    /// Gives a variable another value.
    pub fn set_root(&mut self, f: &mut Frame, root: Root, value: Value) -> Result<(), Exit> {
        let program = self.program;
        let var = match root {
            Root::State(id) => return self.set_member(f, id, value),
            Root::Local(id) => f.vars.iter_mut().rev().find(|(name, _)| *name == id),
            Root::This => f.vars.iter_mut().rev().find(|(name, _)| program.name(*name) == "self"),
        };
        var.expect("the variable exists").1 = value;
        Ok(())
    }
}

/// Whether a value belongs to a type that has an implementation. Only what such types can be is told apart.
fn is_of(value: &Value, ty: &Type) -> bool {
    match (value, ty) {
        (Value::Struct(def, _) | Value::Enum(def, ..), Type::Named(of, _)) => def == of,
        (Value::Int(kind, _), Type::Int(of)) => kind == of,
        (Value::Float(_), Type::Float) | (Value::Str(_), Type::Str) | (Value::Bool(_), Type::Bool) => true,
        _ => false,
    }
}

/// The position of a key.
pub fn find_key(entries: &[(Value, Value)], key: &Value) -> Option<usize> {
    entries.iter().position(|(k, _)| k.same_key(key))
}

/// Adds or replaces an entry.
pub fn put(entries: &mut Vec<(Value, Value)>, key: Value, value: Value) {
    match find_key(entries, &key) {
        Some(i) => entries[i].1 = value,
        None => entries.push((key, value)),
    }
}

/// The set made by adding values in order.
pub fn set(values: Vec<Value>) -> Value {
    let mut items: Vec<Value> = Vec::new();
    for value in values {
        if !items.iter().any(|x| x.same_key(&value)) {
            items.push(value);
        }
    }
    Value::Set(Rc::new(items))
}

/// The value at the end of a path.
pub fn read(value: &Value, steps: &[Value]) -> Outcome {
    let Some((step, rest)) = steps.split_first() else { return Ok(value.clone()) };
    match value {
        Value::Struct(_, parts) | Value::Tuple(parts) => read(&parts[step.as_int() as usize], rest),
        Value::List(items) => match usize::try_from(step.as_int()).ok().and_then(|i| items.get(i)) {
            Some(item) => read(item, rest),
            None => stop("list.index"),
        },
        other => panic!("a step into {other:?}"),
    }
}

/// The value with another one at the end of a path.
pub fn write(value: &Value, steps: &[Value], new: Value) -> Outcome {
    let Some((step, rest)) = steps.split_first() else { return Ok(new) };
    let changed = |parts: &Rc<Vec<Value>>, i: usize| -> Result<Rc<Vec<Value>>, Exit> {
        let mut parts = (**parts).clone();
        parts[i] = write(&parts[i], rest, new.clone())?;
        Ok(Rc::new(parts))
    };
    Ok(match value {
        Value::Struct(def, parts) => Value::Struct(*def, changed(parts, step.as_int() as usize)?),
        Value::Tuple(parts) => Value::Tuple(changed(parts, step.as_int() as usize)?),
        Value::List(items) => match usize::try_from(step.as_int()) {
            Ok(i) if i < items.len() => Value::List(changed(items, i)?),
            _ => return stop("list.index"),
        },
        Value::Map(entries) => {
            assert!(rest.is_empty(), "a step behind an entry of a map");
            let mut entries = (**entries).clone();
            put(&mut entries, step.clone(), new);
            Value::Map(Rc::new(entries))
        }
        other => panic!("a step into {other:?}"),
    })
}
