//! Runs pure code while compiling.
//!
//! This is not where behavior is defined: whatever can't be evaluated with certainty here, or would stop the program, is left for the
//! program to do.

mod ops;
mod place;
mod skip;
mod stmt;

use std::sync::Arc;

use mosaic_base::Span;

use super::evaluate::{Files, Opening, Why};
use super::value::{Keyed, Value, from_const, from_file, is_set};
use super::{intrinsic, json};
use crate::{
    CellId, Expr, ExprKind, Func, FuncBody, FuncId, JsonOp, LocalId, Program, Quantifier, TokenId,
    TraitId, Ty, TyId, intrinsics::normalized, types_util::is_generic,
};
use ops::{convert, unary};
pub(super) use skip::Skip;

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

/// How many calls may be inside each other on the stack of whoever compiles.
const FEW_CALLS: u32 = 64;

/// How many calls may be inside each other in a constant: as many as the interpreter allows a running program.
const MOST_CALLS: u32 = 10_000;

/// The stack for those. Only what is used of it takes memory.
const STACK: usize = if usize::BITS == 64 { 1 << 30 } else { 1 << 26 };

/// What must be left of it for the parts of an expression and a function of the library.
const SPARE: usize = 16 << 20;

/// Values of tokens, for code in a theme.
pub(super) type Tokens<'a> = &'a (dyn Fn(TokenId) -> Option<Value> + Sync);

/// What evaluation can look up.
pub(super) struct Eval<'a> {
    pub program: &'a Program,
    /// Values of constants that are known, by [`crate::GlobalId`].
    pub globals: &'a [Option<Value>],
    /// Values of cells of the component that never change, by [`crate::CellId`].
    pub cells: &'a [Option<Value>],
    /// Values of the tokens of the theme in use, when there is one.
    pub tokens: Option<Tokens<'a>>,
    /// The tag of the language that is read, if that is known.
    pub language: Option<&'a str>,
    /// Who opens files whose path is computed, and the calls that are running, which are only kept for that.
    pub files: Option<&'a dyn Files>,
    pub running: Vec<Span>,
    /// A file couldn't be opened.
    pub is_missing: bool,
    /// The language that is read was asked for, and isn't known.
    pub asks_language: bool,
    /// What can be skipped, if only the files are wanted.
    pub skip: Option<Skip<'a>>,
    /// Whether a picture can be a part of the result. It is written down as the call that gives it.
    pub has_pictures: bool,
    /// Where a pattern puts what it binds to cells. Without this, one that does isn't evaluated.
    pub bound: Option<Vec<(CellId, Value)>>,
    /// Work that may still be done, in steps of about one expression each.
    pub fuel: u64,
    /// Calls and rounds of loops that may still be done.
    pub rounds: u64,
    /// After [`Stop::Trap`], where the program would stop, and what that is in, innermost first.
    pub trap: Vec<Span>,
    /// Why it would.
    pub why: Option<Why>,
    /// Something was left because it depends on type arguments.
    pub generic: bool,
    /// Something was left because it needs more calls and rounds of loops than it may do.
    pub too_much: bool,
    /// How many calls are running, and how many may be.
    calls: u32,
    most_calls: u32,
    /// Something was left because there were too many calls inside each other for this stack.
    is_too_deep: bool,
    /// Where this stack began, and how much of it may be used.
    stack: (usize, usize),
    /// What the type parameters of the function that is running are, as far as that is known.
    pub types: Vec<Option<TyId>>,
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

/// About where the stack is now.
fn stack_place() -> usize {
    let here = 0u8;
    std::ptr::from_ref(&here).addr()
}

impl<'a> Eval<'a> {
    /// Evaluates a part of a program as long as there is fuel.
    pub fn new(program: &'a Program, globals: &'a [Option<Value>], fuel: u64) -> Self {
        Self {
            program,
            globals,
            cells: &[],
            tokens: None,
            language: None,
            files: None,
            running: Vec::new(),
            is_missing: false,
            asks_language: false,
            skip: None,
            has_pictures: false,
            bound: None,
            fuel,
            rounds: u64::MAX,
            trap: Vec::new(),
            why: None,
            generic: false,
            too_much: false,
            calls: 0,
            most_calls: FEW_CALLS,
            is_too_deep: false,
            stack: (stack_place(), usize::MAX),
            types: Vec::new(),
        }
    }

    /// Evaluates a constant with at most so many calls and rounds of loops, and as many calls inside each other as a running program may
    /// have. `prepare` can say more about what may be looked up, and `run` may run twice.
    pub fn constant(
        program: &'a Program,
        globals: &'a [Option<Value>],
        rounds: u64,
        prepare: impl Fn(&mut Self) + Sync,
        run: impl Fn(&mut Self) -> Result + Sync,
    ) -> (Self, Result) {
        let new = || {
            let mut eval = Self::new(program, globals, u64::MAX);
            eval.rounds = rounds;
            prepare(&mut eval);
            eval
        };
        let mut eval = new();
        let result = run(&mut eval);
        if !eval.is_too_deep || !matches!(result, Err(Stop::Unknown)) {
            return (eval, result);
        }
        let again = || {
            let mut eval = new();
            eval.most_calls = MOST_CALLS;
            eval.stack = (stack_place(), STACK - SPARE);
            let result = run(&mut eval);
            (eval, result)
        };
        std::thread::scope(|scope| {
            let thread = std::thread::Builder::new().stack_size(STACK);
            match thread.spawn_scoped(scope, again) {
                Ok(thread) => thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                // Not every system has threads, or room for this one.
                Err(_) => (eval, result),
            }
        })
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

    /// Counts a call or a round of a loop.
    fn round(&mut self) -> Result<()> {
        self.rounds_of(1)
    }

    fn rounds_of(&mut self, count: u64) -> Result<()> {
        let Some(left) = self.rounds.checked_sub(count) else {
            self.rounds = 0;
            self.too_much = true;
            return Err(Stop::Unknown);
        };
        self.rounds = left;
        Ok(())
    }

    /// Counts what a function of the library does with each of so many items.
    pub fn go_through(&mut self, items: usize) -> Result<()> {
        // A round of a loop takes much longer than copying an item.
        self.rounds_of(items as u64 / 4)?;
        self.work(items)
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
    pub(super) fn types_inside(&self, id: FuncId, given: &[TyId]) -> Vec<Option<TyId>> {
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
        self.round()?;
        match &func.body {
            FuncBody::Intrinsic(name)
                if let Some(tag) = self.language
                    && crate::intrinsics::normalized(name.as_str()) == crate::locale::CURRENT =>
            {
                Ok(Value::Parts(vec![Value::Str(tag.into())].into()))
            }
            FuncBody::Intrinsic(name) => {
                let ret = self.program.types.get(func.ret);
                let result = match (normalized(name.as_str()).as_str(), args.as_slice()) {
                    // What it writes depends on the type.
                    ("json.encode", [value, Value::Bool(pretty)]) => {
                        self.json(func.locals.raw[0].ty, value, *pretty)
                    }
                    ("json.decode", [Value::Str(text)]) => self.read_json(func.ret, text),
                    ("asset" | "image.url", [Value::Str(name)]) if self.has_pictures => {
                        Ok(Value::File(id, name.clone()))
                    }
                    (name, _) => {
                        let result = intrinsic::call(self, name, args, ret);
                        self.asks_language |= result.is_err() && name == crate::locale::CURRENT;
                        result
                    }
                };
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

    /// Whether one of the combinations of items for these names decides the result of a quantifier.
    fn decides(
        &mut self,
        q: &Quantifier,
        items: &[Value],
        names: &[LocalId],
        locals: &mut Locals,
    ) -> Result<bool> {
        let Some((name, others)) = names.split_first() else {
            self.round()?;
            if let Some(filter) = &q.filter
                && !self.truth(filter, locals)?
            {
                return Ok(false);
            }
            return Ok(self.truth(&q.body, locals)? == q.exists);
        };
        for item in items {
            bind(locals, *name, item.clone());
            if self.decides(q, items, others, locals)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// How deep lists and objects in JSON may be nested here, and whether that is as deep as in a running program: what reads and
    /// writes them calls itself, so the larger stack is needed for that.
    fn depth_of_json(&self) -> (usize, bool) {
        if self.most_calls == MOST_CALLS {
            (json::DEEPEST, true)
        } else {
            (FEW_CALLS as usize, false)
        }
    }

    /// The `Result<T, JsonError>` of reading a text, which has the type `result`.
    fn read_json(&mut self, result: TyId, text: &str) -> Result {
        let Ty::Enum(id, args) = self.program.types.get(result) else {
            return Err(Stop::Unknown);
        };
        // `mono` has put the type arguments into the cases.
        let ok = || self.program.enums[*id].cases.first()?.payload.first();
        let ty = args.first().or_else(|| ok().map(|(_, ty)| ty));
        let Some(ty) = ty.and_then(|ty| self.known(*ty)) else {
            self.generic = true;
            return Err(Stop::Unknown);
        };
        let (deepest, has_room) = self.depth_of_json();
        match json::decode(self, ty, text, deepest)? {
            Some(value) => Ok(Value::Variant(0, vec![value].into())),
            None => {
                self.is_too_deep |= !has_room;
                Err(Stop::Unknown)
            }
        }
    }

    /// A value of the type `ty` as JSON.
    fn json(&mut self, ty: TyId, value: &Value, pretty: bool) -> Result {
        let Some(ty) = self.known(ty) else {
            self.generic = true;
            return Err(Stop::Unknown);
        };
        let (deepest, has_room) = self.depth_of_json();
        let longest = intrinsic::LONGEST;
        match json::encode(self.program, ty, value, pretty, deepest, longest) {
            Ok(text) => {
                self.go_through(text.len() / 16)?;
                Ok(Value::text(text))
            }
            Err(json::Failure::TooDeep) if has_room => {
                self.why = Some(Why::TooDeep);
                Err(Stop::Trap)
            }
            Err(failure) => {
                self.is_too_deep |= failure == json::Failure::TooDeep;
                Err(Stop::Unknown)
            }
        }
    }

    /// Notes why a function of the library stops.
    fn explain<T>(&mut self, name: &str, result: Result<T>) -> Result<T> {
        if let Err(Stop::Trap) = result
            && self.why.is_none()
        {
            let is_list = name.starts_with("list.") || name.starts_with("List.");
            self.why = Some(if is_list { Why::Outside } else { Why::Overflow });
        }
        result
    }

    fn enter(&mut self, func: &Func, captures: &[Value], args: Vec<Value>) -> Result<Locals> {
        if self.calls == self.most_calls {
            if self.most_calls == MOST_CALLS {
                self.why = Some(Why::TooDeep);
                return Err(Stop::Trap);
            }
            self.is_too_deep = true;
            return Err(Stop::Unknown);
        }
        let (start, most) = self.stack;
        if start.abs_diff(stack_place()) > most {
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
            Value::Func(id, captures, types) => {
                let call = |eval: &mut Self, args| {
                    let around = std::mem::replace(&mut eval.types, types.to_vec());
                    let result = eval.call_with(*id, captures, args);
                    eval.types = around;
                    result
                };
                if self.opens(captures)? {
                    return call(self, args);
                }
                self.call_or_skip(*id, args, call)
            }
            _ => Err(Stop::Unknown),
        }
    }

    fn all(&mut self, es: &[Expr], locals: &mut Locals) -> Result<Vec<Value>> {
        es.iter().map(|e| self.expr(e, locals)).collect()
    }

    /// Whether the condition of a refinement type is true for a value. It isn't if it stops.
    pub fn holds(&mut self, condition: FuncId, value: Value) -> Result<bool> {
        let places = self.trap.len();
        match self.call(condition, vec![value]) {
            Ok(Value::Bool(holds)) => Ok(holds),
            Ok(_) => Err(Stop::Unknown),
            Err(Stop::Trap) => {
                self.trap.truncate(places);
                self.why = None;
                Ok(false)
            }
            Err(stop) => Err(stop),
        }
    }

    fn truth(&mut self, e: &Expr, locals: &mut Locals) -> Result<bool> {
        match self.expr(e, locals)? {
            Value::Bool(b) => Ok(b),
            _ => Err(Stop::Unknown),
        }
    }

    /// What a file gives, if this is a call that opens one.
    fn open(&mut self, e: &Expr, func: FuncId, args: &[Value]) -> Option<Result> {
        let files = self.files.filter(|files| files.opens(func))?;
        let [Value::Str(path)] = args else {
            return Some(Err(Stop::Unknown));
        };
        if !files.is_computed(e.span) {
            return Some(Ok(Value::File(func, path.clone())));
        }
        // The last one is the call itself.
        let calls = self
            .running
            .split_last()
            .map_or(&[][..], |(_, calls)| calls);
        let opening = Opening {
            func,
            path,
            span: e.span,
            calls,
        };
        let found = files.open(&opening);
        let found = found.and_then(|found| from_file(self.program, &found));
        self.is_missing |= found.is_none();
        // Where only the files are wanted, the others are still opened.
        Some(self.or_skipped(found.ok_or(Stop::Unknown)))
    }

    fn expr(&mut self, e: &Expr, locals: &mut Locals) -> Result {
        let is_call = self.files.is_some()
            && matches!(
                e.kind,
                ExprKind::Call(..)
                    | ExprKind::CallMut(..)
                    | ExprKind::CallTrait { .. }
                    | ExprKind::CallValue(..)
            );
        if is_call {
            self.running.push(e.span);
        }
        let result = self.value(e, locals);
        if is_call {
            self.running.pop();
        }
        match result {
            Err(Stop::Trap) => {
                self.trap.push(e.span);
                result
            }
            Err(Stop::Unknown) if self.can_skip(e, locals) => Ok(Value::Skipped),
            result => result,
        }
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
                let result = unary(program, *op, e.ty, &a);
                if let Err(Stop::Trap) = result {
                    self.why = Some(Why::Overflow);
                }
                self.or_skipped(result)?
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.expr(a, locals)?;
                let right = self.expr(b, locals)?;
                let result = self.binary(*op, a.ty, &left, &right);
                self.or_skipped(result)?
            }
            ExprKind::And(a, b) => Value::Bool(self.truth(a, locals)? && self.truth(b, locals)?),
            ExprKind::Or(a, b) => Value::Bool(self.truth(a, locals)? || self.truth(b, locals)?),
            ExprKind::Convert(conversion, a) => {
                let value = self.expr(a, locals)?;
                self.or_skipped(convert(program, *conversion, a.ty, e.ty, value))?
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                Value::Parts(self.all(parts, locals)?.into())
            }
            ExprKind::Variant(case, parts) => {
                Value::Variant(*case, self.all(parts, locals)?.into())
            }
            ExprKind::Field(a, i) => match self.expr(a, locals)? {
                Value::Parts(parts) => parts.get(*i as usize).cloned().ok_or(Stop::Unknown)?,
                Value::Skipped => Value::Skipped,
                _ => return Err(Stop::Unknown),
            },
            ExprKind::None => Value::None,
            ExprKind::Some(a) => Value::Some(Arc::new(self.expr(a, locals)?)),
            ExprKind::List(items) => {
                let items = self.all(items, locals)?;
                if is_set(program, e.ty) {
                    items.iter().try_for_each(|item| self.whole(item))?;
                    Value::set(items)
                } else {
                    Value::list(items)
                }
            }
            ExprKind::Map(entries) => {
                let mut map = Keyed::default();
                for (k, v) in entries {
                    let key = self.expr(k, locals)?;
                    self.whole(&key)?;
                    map.insert(key, self.expr(v, locals)?);
                }
                Value::Map(Arc::new(map))
            }
            ExprKind::Concat(parts) => {
                let mut text = String::new();
                for part in self.all(parts, locals)? {
                    match part {
                        Value::Str(s) => text.push_str(&s),
                        _ => return self.or_skipped(Err(Stop::Unknown)),
                    }
                }
                self.go_through(text.len() / 16)?;
                if text.len() > intrinsic::LONGEST {
                    return Err(Stop::Unknown);
                }
                Value::text(text)
            }
            ExprKind::Call(func, types, args) => {
                let args = self.all(args, locals)?;
                if let Some(opened) = self.open(e, *func, &args) {
                    return opened;
                }
                let inside = self.types_inside(*func, types);
                self.call_or_skip(*func, args, |eval, args| {
                    eval.call_generic(*func, inside, args)
                })?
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
                let captures = self.all(captures, locals)?;
                let types = self.types_inside(*func, &[]);
                Value::Func(*func, captures.into(), types.into())
            }
            ExprKind::Block(stmts, value) => self.block(stmts, value.as_deref(), locals)?,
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
                    return Err(Stop::Return(Value::Variant(1, vec![error].into())));
                }
                _ => return Err(Stop::Unknown),
            },
            ExprKind::CheckRefined(id, a) => {
                let value = self.expr(a, locals)?;
                let holds = self.holds(program.refined[*id].condition, value.clone())?;
                Value::option(holds.then_some(value))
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
                self.call_or_skip(func, values, |eval, values| eval.call(func, values))?
            }
            ExprKind::Quantifier(q) => {
                let items: Vec<Value> = match self.expr(&q.domain, locals)? {
                    Value::List(items) => items.to_vec(),
                    Value::Set(items) => items.iter().map(|(item, ())| item.clone()).collect(),
                    _ => return Err(Stop::Unknown),
                };
                self.go_through(items.len())?;
                let is_decided = self.decides(q, &items, &q.names, locals)?;
                Value::Bool(is_decided == q.exists)
            }
            ExprKind::Json(JsonOp::Encode, a) => {
                let value = self.expr(a, locals)?;
                self.json(a.ty, &value, false)?
            }
            ExprKind::Json(JsonOp::Decode, a) => match self.expr(a, locals)? {
                Value::Str(text) => self.read_json(e.ty, &text)?,
                _ => return Err(Stop::Unknown),
            },
            _ => return Err(Stop::Unknown),
        })
    }
}
