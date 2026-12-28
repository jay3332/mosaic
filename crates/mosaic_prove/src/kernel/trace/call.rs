//! Calls of functions, and constants of modules.

use mosaic_ir::{FuncBody, FuncId, GlobalId};

use super::{DEPTH, Left, Locals, Result, Scope, Tracer};
use crate::kernel::op::Id;
use crate::kernel::value::Value;

impl Tracer<'_> {
    pub(super) fn call(&mut self, id: FuncId, captures: &[Value], args: Vec<Value>) -> Result {
        Ok(self.call_with(id, captures, args)?.0)
    }

    /// Calls a function. Also gives the last value of its first parameter, if it changes that.
    pub(super) fn call_with(
        &mut self,
        id: FuncId,
        captures: &[Value],
        args: Vec<Value>,
    ) -> Result<(Value, Option<Value>)> {
        let func = &self.program.funcs[id];
        if func.is_async {
            return Err(self.gap(format!("`{}`, which waits for something", func.name)));
        }
        let body = match &func.body {
            FuncBody::Expr(body) => body,
            FuncBody::Kernel(kernel) => {
                let reference = self.program.kernels[*kernel].reference;
                return self.call_with(reference, captures, args);
            }
            FuncBody::Intrinsic(name) => {
                return if func.inout_self {
                    self.intrinsic_mut(name.as_str(), args)
                } else {
                    Ok((self.intrinsic(name.as_str(), func, args)?, None))
                };
            }
            FuncBody::Extern(..) | FuncBody::None => {
                return Err(self.gap(format!("`{}`, which isn't written in Mosaic", func.name)));
            }
        };
        if self.depth == DEPTH {
            return Err(self.gap(format!("`{}` inside of {DEPTH} other calls", func.name)));
        }
        self.work(func.locals.len())?;
        let span = self.span;
        let own = func.inout_self.then_some(captures.len());
        let caller = std::mem::replace(&mut self.first, own);
        self.depth += 1;
        let (end, scope) = self.scoped(|t| -> Result<_> {
            let mut locals: Locals = captures.iter().cloned().map(Some).collect();
            locals.extend(args.into_iter().map(Some));
            locals.resize(func.locals.len(), None);
            let value = t.expr(body, &mut locals)?;
            let first = own.and_then(|at| locals[at].take());
            Ok((value, first))
        });
        self.depth -= 1;
        self.first = caller;
        self.span = span;
        self.finish(end.ok(), scope)
    }

    /// Whether the condition of a refinement type is true for a value. It isn't where it stops, and the program goes on.
    pub(super) fn holds(&mut self, condition: FuncId, value: Value) -> Result<Id> {
        let (stops, gaps) = (self.stops.len(), self.gaps.len());
        let (result, scope) = self.scoped(|t| t.call(condition, &[], vec![value]));
        if self.gaps.len() > gaps {
            return Err(self.gap("a condition with something that isn't followed"));
        }
        self.stops.truncate(stops);
        let mut holds = match result {
            Ok(value) => self.num(&value)?,
            Err(Left) => self.g.truth(false),
        };
        for when in scope.dead {
            let goes_on = self.g.not(when);
            holds = self.g.and(holds, goes_on);
        }
        Ok(holds)
    }

    /// Goes on after a call, with what it gives.
    fn finish(
        &mut self,
        end: Option<(Value, Option<Value>)>,
        scope: Scope,
    ) -> Result<(Value, Option<Value>)> {
        self.leave_scope(&scope.dead);
        for when in scope.dead {
            self.narrow_path(when, false)?;
        }
        let mut result = end;
        // The ways out exclude each other.
        for (when, value, first) in scope.returned.into_iter().rev() {
            result = Some(match result {
                None => (value, first),
                Some((other, other_first)) => {
                    let value = self.select(when, &value, &other)?;
                    let first = match (first, other_first) {
                        (Some(a), Some(b)) => Some(self.select(when, &a, &b)?),
                        _ => None,
                    };
                    (value, first)
                }
            });
        }
        result.ok_or_else(|| self.leave())
    }

    /// The value of a module constant. It is the same wherever it is used.
    pub(super) fn global(&mut self, id: GlobalId) -> Result {
        if let Some(known) = self.globals.get(&id) {
            return known.clone().map_err(|why| self.gap(why));
        }
        self.globals
            .insert(id, Err("a constant that needs itself".into()));
        let program = self.program;
        let code = &program.globals[id].value;
        let yes = self.g.truth(true);
        let outer = std::mem::replace(&mut self.scope, Scope::new(yes, yes));
        let (span, open, stops, gaps) = (self.span, self.open, self.stops.len(), self.gaps.len());
        let first = self.first.take();
        let mut locals: Locals = vec![None; code.locals.len()];
        let value = self.expr(&code.expr, &mut locals);
        let is_known = self.scope.dead.is_empty() && self.scope.returned.is_empty();
        self.scope = outer;
        let why = match self.gaps.get(gaps) {
            Some(gap) => format!("a constant with {}", gap.what),
            None => "a constant that stops".into(),
        };
        self.stops.truncate(stops);
        self.gaps.truncate(gaps);
        (self.span, self.open, self.first) = (span, open, first);
        let value = value.ok().filter(|_| is_known).ok_or(why);
        self.globals.insert(id, value.clone());
        value.map_err(|why| self.gap(why))
    }

    /// Leaves the function with a value where `when` holds.
    pub(super) fn return_if(&mut self, when: Id, value: Value, locals: &Locals) -> Result<()> {
        let path = self.scope.path;
        let here = self.g.and(path, when);
        if self.g.is_false(here) {
            return Ok(());
        }
        let first = self.first.and_then(|at| locals[at].clone());
        self.scope.returned.push((here, value, first));
        self.narrow_path(when, false)
    }

    pub(super) fn call_value(&mut self, callee: &Value, args: Vec<Value>) -> Result {
        match callee {
            Value::Func(id, captures) => self.call(*id, captures, args),
            _ => Err(self.gap("a call of a function that isn't known")),
        }
    }

    /// Takes the only outcome of code that leaves.
    pub(super) fn must_leave<T>(&mut self, result: Result<T>) -> Left {
        match result {
            Err(left) => left,
            Ok(_) => self.gap("code that should have left"),
        }
    }
}
