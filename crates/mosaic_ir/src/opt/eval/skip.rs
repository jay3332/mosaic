//! Leaves out what is too much work, where only the files that code opens are wanted.
//!
//! `names.map(name => markdown.parse(asset.text("docs/$name")))` opens a file for each name, whatever `parse` makes of the texts. So a call
//! that opens nothing itself gets a little work only, and if that isn't enough, its value is [`Value::Skipped`]. Values go on from there as
//! always. Whoever has to know a skipped one, such as an `if`, is skipped as well, or gives up if it has something in it that opens files.

use super::{Eval, Locals, Result, Stop};
use crate::opt::paths::Reach;
use crate::opt::value::Value;
use crate::{Expr, FuncBody, FuncId, TyId};

/// What part of the work for calls that open nothing is given to a single one.
const SHARE: u64 = 64;

/// How many calls and rounds of loops each of them has at least.
const LITTLE: u64 = 1_000;

/// What that many cost, in calls and rounds, however much is left for them.
const PRICE: u64 = 20;

/// What evaluation needs to know to skip something.
pub(in crate::opt) struct Skip<'a> {
    /// What can open files. Nothing while a call is running that can't.
    reach: Option<&'a Reach<'a>>,
    /// The work that is left for calls which open nothing.
    spare: u64,
}

impl<'a> Skip<'a> {
    pub fn new(reach: &'a Reach<'a>, spare: u64) -> Self {
        let reach = Some(reach);
        Self { reach, spare }
    }

    /// The work that is left for what opens nothing.
    pub fn spare(&self) -> u64 {
        self.spare
    }
}

impl<'a> Eval<'a> {
    /// Whether an expression without a value can be skipped: it opens no file, changes nothing outside of it, and holds nothing that opens one.
    pub(super) fn can_skip(&mut self, e: &Expr, locals: &Locals) -> bool {
        let Some(reach) = self.reach() else {
            return false;
        };
        let Some(used) = reach.used(e) else {
            return false;
        };
        let locals = used.locals.iter().map(|id| locals.get(id.0 as usize));
        let cells = used.cells.iter().map(|id| self.cells.get(id.0 as usize));
        let values: Option<Vec<Value>> = locals
            .chain(cells)
            .map(|value| value.cloned().flatten())
            .collect();
        values.is_some_and(|values| matches!(self.opens(&values), Ok(false)))
    }

    /// Whether one of these values holds a function that can open files.
    pub(super) fn opens(&mut self, values: &[Value]) -> Result<bool> {
        let Some(reach) = self.reach() else {
            return Ok(false);
        };
        let mut seen = 0;
        let mut opens = |value: &Value| {
            seen += 1;
            matches!(value, Value::Func(id, ..) if reach.opens(*id))
        };
        let found = values.iter().any(|value| value.has(&mut opens));
        self.go_through(seen)?;
        Ok(found)
    }

    /// What an operator gives that can't say it for these values.
    pub(super) fn or_skipped(&self, result: Result) -> Result {
        match (result, &self.skip) {
            (Err(Stop::Unknown), Some(_)) => Ok(Value::Skipped),
            (result, _) => result,
        }
    }

    /// Fails if a value isn't known in all its parts, for whatever compares it.
    pub(in crate::opt) fn whole(&self, value: &Value) -> Result<()> {
        let is_skipped = &mut |value: &Value| matches!(value, Value::Skipped);
        match self.skip.is_some() && value.has(is_skipped) {
            true => Err(Stop::Unknown),
            false => Ok(()),
        }
    }

    /// Calls a function with `call`. If it opens nothing, not even through its arguments, it gets a little work only.
    pub(super) fn call_or_skip(
        &mut self,
        func: FuncId,
        args: Vec<Value>,
        call: impl FnOnce(&mut Self, Vec<Value>) -> Result,
    ) -> Result {
        let Some(reach) = self.reach() else {
            return call(self, args);
        };
        if self.is_intrinsic(func) {
            let given = args.clone();
            let result = call(self, args);
            return match result {
                Err(Stop::Unknown) if !self.opens(&given)? => Ok(Value::Skipped),
                result => result,
            };
        }
        if reach.opens(func) || self.opens(&args)? {
            return call(self, args);
        }
        let result = self.with_little(|eval| call(eval, args));
        self.or_skipped(result)
    }

    /// The same for a function that changes its first argument. Gives that and the result.
    pub(super) fn change_or_skip(
        &mut self,
        func: FuncId,
        types: Vec<Option<TyId>>,
        args: Vec<Value>,
    ) -> Result<(Value, Value)> {
        let Some(reach) = self.reach() else {
            return self.change(func, types, args);
        };
        // This is for each item of long lists, and looks at none of them.
        let is_push = self.is_intrinsic(func) && matches!(args[..], [Value::List(_), ..]);
        if is_push || reach.opens(func) || self.opens(&args)? {
            return self.change(func, types, args);
        }
        match self.with_little(|eval| eval.change(func, types, args)) {
            Err(Stop::Unknown) => Ok((Value::Skipped, Value::Skipped)),
            result => result,
        }
    }

    fn is_intrinsic(&self, func: FuncId) -> bool {
        matches!(self.program.funcs[func].body, FuncBody::Intrinsic(_))
    }

    /// What can open files, unless nothing is skipped here.
    fn reach(&self) -> Option<&'a Reach<'a>> {
        self.skip.as_ref()?.reach
    }

    /// Does something that opens no file with a part of the work that is left for that.
    fn with_little<T>(&mut self, call: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let Some(Skip { reach, spare }) = self.skip.take() else {
            return call(self);
        };
        let limit = (spare / SHARE).max(LITTLE);
        self.skip = Some(Skip { reach: None, spare });
        let left = std::mem::replace(&mut self.rounds, limit);
        let result = call(self);
        let used = limit - self.rounds;
        self.rounds = left.saturating_sub(used / PRICE);
        let spare = spare.saturating_sub(used);
        self.skip = Some(Skip { reach, spare });
        result
    }
}
