//! Tasks: starting, waiting, going on, ending and cancelling them, and what they do for `watch` and `async computed`.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_ir::{CellId, FuncId, OUTDATED_FOR};

use super::Runtime;
use super::open::Operation;
use super::time::{Timer, Wakes};
use super::turns::{Begun, PutOff};
use crate::code::Chunk;
use crate::context::{Cx, Outside};
use crate::instance::{Flags, Outdated, Scope};
use crate::intrinsics::Wait;
use crate::platform::{Answer, OperationId, Request, SocketCall};
use crate::stack::Saved;
use crate::task::{Body, First, Pending, State, Task, Told};
use crate::value::{identical_in, unchanged};
use crate::{Closure, Code, Trap, Value};

/// How many tasks may go on in one turn because their `until` holds.
const MOST_LET_GO: u32 = 10_000;

impl Runtime {
    /// Calls an `async` function that nobody awaits. It runs until it ends or waits.
    pub(crate) fn start_task(
        &mut self,
        chunk: Rc<Chunk>,
        scope: Option<Rc<Scope>>,
        captures: &[Value],
        args: &mut [Value],
        owner: Option<Rc<Scope>>,
    ) -> Result<Rc<Task>, Trap> {
        let task = Task::new(owner);
        task.is_outside.set(std::mem::take(&mut self.is_body));
        self.give_owner(&task);
        self.run_task(&task, chunk, scope, captures, args)?;
        self.check_owner(&task)?;
        Ok(task)
    }

    /// Lets a task end with what it belongs to.
    pub(crate) fn give_owner(&mut self, task: &Rc<Task>) {
        match &task.owner {
            Some(owner) => owner.inst().tasks.borrow_mut().push(task.clone()),
            None if task.is_outside.get() => {}
            None => self.loose.push(task.clone()),
        }
    }

    /// Calls a function value for a task that awaits it. Gives the result if it isn't `async`.
    pub(crate) fn call_for(
        &mut self,
        closure: &Closure,
        args: &mut [Value],
        caller: &Rc<Task>,
    ) -> Result<Result<Value, Rc<Task>>, Trap> {
        let crate::value::Callee::Func(func) = closure.callee else {
            return self
                .call_closure(closure, args, &mut Outside::Nothing)
                .map(Ok);
        };
        let chunk = self.compiled(func)?;
        if !chunk.is_async {
            return match self.call_closure(closure, args, &mut Outside::Nothing)? {
                // `i => load(i)` gives a task, which isn't one of these calls but means the same.
                Value::Task(task) => Ok(Err(task)),
                value => Ok(Ok(value)),
            };
        }
        let task = Task::call_of(caller);
        self.run_task(&task, chunk, closure.scope.clone(), &closure.captures, args)?;
        Ok(Err(task))
    }

    /// A task of an instance that is removed is cancelled as soon as it waits, and so is any while all code ends.
    pub(crate) fn check_owner(&mut self, task: &Rc<Task>) -> Result<(), Trap> {
        let is_gone = task.owner.as_ref().is_some_and(|owner| owner.gone.get());
        let is_late = is_gone || self.stops.is_some();
        if is_late && task.state.get() == State::Waiting && !task.is_awaited.get() {
            return self.cancel(task);
        }
        Ok(())
    }

    /// The end of a task.
    pub(crate) fn finish(&mut self, task: &Rc<Task>, value: Value) -> Result<(), Trap> {
        if task.state.get() == State::Cancelled {
            // It was cancelled while its `defer`s ran, or by them.
            return Ok(());
        }
        task.state.set(State::Done);
        task.value.replace(value.clone());
        self.leave_owner(task);
        if let (Told::Load(at), Some(owner)) = (task.told.get(), &task.owner) {
            self.load_ended(&owner.clone(), at as usize, value)?;
        }
        for waiting in task.awaiters.take() {
            if matches!(*waiting.first.borrow(), First::Waits) {
                self.win(waiting, task.value.borrow().clone())?;
                continue;
            }
            waiting.left.set(waiting.left.get().saturating_sub(1));
            if waiting.left.get() == 0 && waiting.state.get() == State::Waiting {
                self.make_ready(waiting);
            }
        }
        Ok(())
    }

    /// Puts a task into the queue of those that go on.
    pub(crate) fn make_ready(&mut self, task: Rc<Task>) {
        task.state.set(State::Ready);
        let queue = if task.is_outside.get() {
            &mut self.ready_outside
        } else {
            &mut self.ready
        };
        queue.push_back(task);
    }

    fn leave_owner(&self, task: &Rc<Task>) {
        if let Some(owner) = task.owner.as_ref().filter(|_| !task.is_awaited.get()) {
            let mut tasks = owner.inst().tasks.borrow_mut();
            // The newest are the most likely to end.
            if let Some(at) = tasks.iter().rposition(|other| Rc::ptr_eq(other, task)) {
                tasks.remove(at);
            }
        }
    }

    /// Cancels a task from the inside out. Its `defer`s run.
    pub(crate) fn cancel(&mut self, task: &Rc<Task>) -> Result<(), Trap> {
        if !self.begin_cancel(task) {
            return Ok(());
        }
        // Calls can be some thousand deep, so this doesn't call itself: the stack of the machine is small.
        let mut open = vec![task.clone()];
        while let Some(task) = open.pop() {
            let last = task.calls.borrow_mut().pop();
            if let Some(call) = last {
                open.push(task);
                if self.begin_cancel(&call) {
                    open.push(call);
                }
                continue;
            }
            let ended = self.end_cancel(&task);
            if open.is_empty() {
                return ended;
            }
            self.has_ended(ended)?;
        }
        Ok(())
    }

    /// From here on the task doesn't go on. False if it was over already.
    fn begin_cancel(&mut self, task: &Rc<Task>) -> bool {
        match task.state.replace(State::Cancelled) {
            old @ (State::Done | State::Cancelled) => {
                task.state.set(old);
                self.leave_owner(task);
                return false;
            }
            State::Ready => {
                self.ready.retain(|other| !Rc::ptr_eq(other, task));
                self.ready_outside.retain(|other| !Rc::ptr_eq(other, task));
            }
            State::Running | State::Waiting => {}
        }
        self.leave_owner(task);
        true
    }

    /// The rest, once all of its calls are cancelled.
    fn end_cancel(&mut self, task: &Rc<Task>) -> Result<(), Trap> {
        task.map.take();
        task.first.take();
        task.awaiters.take();
        if let Some(pending) = task.pending.take() {
            self.drop_pending(&pending);
        }
        if let Body::Code(mut saved) = task.body.take()
            && let Some(cleanup) = saved.chunk.cleanup(saved.pc)
        {
            saved.pc = cleanup;
            self.run_defers(task, saved)?;
        }
        Ok(())
    }

    /// Runs the `defer`s of a call that is over, from the one at which `saved` goes on. While all code ends, one that stops keeps no other from running.
    pub(super) fn run_defers(&mut self, task: &Rc<Task>, saved: Saved) -> Result<(), Trap> {
        let mut next = Some(saved);
        while let Some(saved) = next {
            let after = match self.stops {
                Some(_) => saved.after_next(),
                None => None,
            };
            self.stopped_in = None;
            self.stack.restore(saved, Some(task.clone()));
            let ended = self.run(&mut Outside::Nothing);
            next = match (&ended, task.body.take()) {
                (Ok(()), Body::Defers(saved)) => Some(saved),
                (Ok(()), _) => None,
                (Err(_), _) => after.map(|after| match self.stopped_in.take() {
                    Some(stopped) => after.with_variables(stopped),
                    None => after,
                }),
            };
            self.has_ended(ended)?;
        }
        Ok(())
    }

    /// Lets a task go on. `result` is what it was waiting for outside of the program.
    pub(super) fn resume(&mut self, task: &Rc<Task>, result: Option<Value>) -> Result<(), Trap> {
        if matches!(task.state.get(), State::Done | State::Cancelled) {
            return Ok(());
        }
        task.state.set(State::Running);
        match task.body.take() {
            Body::Code(saved) => {
                self.stack.restore(saved, Some(task.clone()));
                if let Some(result) = result {
                    let frame = self.stack.frames.last().expect("just restored");
                    let at = frame.v as usize + task.result_at.get() as usize;
                    self.stack.values[at] = result;
                }
                self.run(&mut Outside::Nothing)?;
            }
            Body::Worker(map, at, call) => self.go_on_with_map(task, &map, at, &call)?,
            Body::Nothing | Body::Defers(_) => {}
        }
        self.check_owner(task)
    }

    /// The place in `held` of the task that has waited longest of those whose `until` holds: of the program, or of the code of a test, which
    /// isn't asked in a turn, because what it waits for can be about views.
    fn next_to_go(&mut self, of_test: bool) -> Result<Option<usize>, Trap> {
        for at in 0..self.held.len() {
            if self.held[at].is_outside.get() != of_test {
                continue;
            }
            let holds = match &*self.held[at].pending.borrow() {
                Some(Pending::Until(holds)) => holds.clone(),
                _ => continue,
            };
            if self
                .call_closure(&holds, &mut [], &mut Outside::Nothing)?
                .as_bool()
            {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// Whether [`Self::let_one_go`] would find one.
    pub(super) fn may_let_one_go(&mut self) -> Result<bool, Trap> {
        Ok(self.next_to_go(false)?.is_some())
    }

    /// Lets the task go on that has waited longest of those whose `until` holds. False if there is none.
    pub(super) fn let_one_go(&mut self) -> Result<bool, Trap> {
        let Some(at) = self.next_to_go(false)? else {
            return Ok(false);
        };
        if self.let_go == MOST_LET_GO {
            return Err(
                self.endless("tasks that wait with `until` let each other go on, again and again")
            );
        }
        self.let_go += 1;
        self.has_worked = true;
        self.end_until(at)?;
        Ok(true)
    }

    /// The same for the code of a test itself, once the program has nothing to do.
    pub(super) fn let_test_go(&mut self) -> Result<bool, Trap> {
        let Some(at) = self.next_to_go(true)? else {
            return Ok(false);
        };
        self.end_until(at)?;
        Ok(true)
    }

    fn end_until(&mut self, at: usize) -> Result<(), Trap> {
        let task = self.held.remove(at);
        task.pending.take();
        self.resume(&task, Some(Value::Void))
    }

    /// Notes what a task waits for outside of the program.
    pub(crate) fn begin_waiting(
        &mut self,
        task: &Rc<Task>,
        wait: Wait,
        func: FuncId,
        scope: Option<&Rc<Scope>>,
    ) -> Result<Pending, Trap> {
        let number = self.numbers;
        self.numbers += 1;
        Ok(match wait {
            // Even what is known at once comes in a later turn.
            Wait::Done(value) => {
                self.known.push_back((number, task.clone(), value));
                Pending::Known(number)
            }
            Wait::Sleep(ms) => {
                let clock = self.test_clock(scope);
                let since = self.time_of(clock.as_ref());
                let due = since + if ms.is_nan() { 0.0 } else { ms.max(0.0) };
                self.timers.insert(Timer {
                    due,
                    since,
                    number,
                    clock,
                    wakes: Wakes::Task(task.clone(), Value::Void),
                });
                Pending::Timer(number)
            }
            Wait::Frame => match self.test_clock(scope) {
                Some(clock) => {
                    let since = self.time_of(Some(&clock));
                    self.timers.insert(Timer {
                        due: since + super::time::TEST_FRAME,
                        since,
                        number,
                        clock: Some(clock),
                        wakes: Wakes::Frame(task.clone()),
                    });
                    Pending::Timer(number)
                }
                None => {
                    self.frame_waiters.push(task.clone());
                    Pending::Frame {
                        since: self.time,
                        last: self.last_frame,
                    }
                }
            },
            Wait::Until(holds) => {
                self.held.push(task.clone());
                Pending::Until(holds)
            }
            Wait::Key(key, repeated) => {
                self.typed.push_back((number, task.clone(), key, repeated));
                Pending::Known(number)
            }
            Wait::Closing => {
                let window = self.window_of_caller();
                self.closing.push((task.clone(), window));
                Pending::Closing
            }
            Wait::Operation(request, finish) => {
                let id = OperationId(number);
                if let Request::FullScreen { window, on } = &request {
                    self.filling.push((id, *window, *on));
                }
                let listens = matches!(
                    request,
                    Request::FileChanged(_)
                        | Request::FileDiffers(..)
                        | Request::StoredChanged(_)
                        | Request::Socket(SocketCall::Receive(_) | SocketCall::Online)
                        | Request::Pad
                        | Request::Hear(_)
                        // It only has an answer if it can't.
                        | Request::KeepAwake { .. }
                );
                let hears_pads = matches!(request, Request::Pad);
                self.platform.start(id, request)?;
                let task = task.clone();
                let operation = Operation {
                    task,
                    listens,
                    hears_pads,
                };
                self.operations.insert(id.0, operation);
                Pending::Operation(id, finish, func)
            }
        })
    }

    fn drop_pending(&mut self, pending: &Pending) {
        match pending {
            Pending::Timer(number) => self.timers.remove(*number),
            Pending::Work(number) => self.drop_work(*number),
            Pending::Known(number) => {
                self.known.retain(|(other, ..)| other != number);
                self.typed.retain(|(other, ..)| other != number);
            }
            Pending::Until(_) => self
                .held
                .retain(|task| task.state.get() != State::Cancelled),
            Pending::Closing => self
                .closing
                .retain(|(task, _)| task.state.get() != State::Cancelled),
            Pending::Frame { .. } => self
                .frame_waiters
                .retain(|task| task.state.get() != State::Cancelled),
            Pending::Operation(id, ..) => {
                self.operations.remove(&id.0);
                self.filling.retain(|(other, ..)| other != id);
                self.platform.cancel(*id);
            }
        }
    }

    /// Lets the task go on that waits for an operation.
    pub(super) fn answer(&mut self, task: &Rc<Task>, answer: Answer) -> Result<(), Trap> {
        let Some(Pending::Operation(_, finish, func)) = task.pending.take() else {
            return Ok(());
        };
        let (scope, span) = match &*task.body.borrow() {
            Body::Code(Saved {
                scope, chunk, pc, ..
            }) => (
                scope.clone(),
                chunk
                    .spans
                    .get((*pc as usize).wrapping_sub(1))
                    .copied()
                    .unwrap_or_default(),
            ),
            _ => (None, Span::default()),
        };
        let mut cx = Cx {
            runtime: self,
            outside: Outside::Nothing,
            scope: scope.as_ref(),
            func,
            span,
        };
        let value = finish(&mut cx, answer).map_err(|trap| trap.at(span))?;
        self.resume(task, Some(value))
    }

    // Watches

    /// Starts those watches of an instance whose value is another one, one after the other.
    pub(super) fn look_at_watches(&mut self, scope: &Rc<Scope>) -> Result<bool, Trap> {
        let plan = scope.plan.clone();
        let mut started = false;
        for (at, watch) in plan.watches.iter().enumerate() {
            let seen = match scope.inst().watches.borrow().get(at) {
                Some(state) if state.seen != 0 => state.seen,
                _ => continue,
            };
            if !self.has_changed(scope, &watch.value.deps, seen)? {
                continue;
            }
            let value = match self.evaluate(&watch.value.code, scope) {
                Ok(value) => value,
                Err(trap) if trap.code() == Code::Interrupted => return Err(trap),
                Err(trap) => {
                    self.put_off(scope, Flags::WATCHES, PutOff::Watch(trap));
                    continue;
                }
            };
            let run = {
                let mut watches = scope.inst().watches.borrow_mut();
                let state = &mut watches[at];
                state.seen = self.now.now();
                if identical_in(watch.is_opaque, &state.known, &value) {
                    continue;
                }
                state.known = value;
                state.run.take()
            };
            self.begun = Some(Begun {
                what: "this `watch` starts again and again, because what it changes leads back to what it watches",
                at: watch.span,
            });
            self.work()?;
            started = true;
            self.now.begin_code();
            if let Some(run) = run {
                self.cancel(&run)?;
            }
            let run = self.call_func(watch.func, Some(scope), &mut [])?;
            self.now.end_code();
            if let Some(state) = scope.inst().watches.borrow_mut().get_mut(at) {
                state.run = run.filter(|run| !run.is_done());
            }
        }
        Ok(started)
    }

    /// Watches that need the size of the instance remember their value now that it is known.
    pub(super) fn watch_sizes(&mut self, scope: &Rc<Scope>) -> Result<(), Trap> {
        let plan = scope.plan.clone();
        for (at, watch) in plan.watches.iter().enumerate() {
            let waits = scope
                .inst()
                .watches
                .borrow()
                .get(at)
                .is_some_and(|state| state.seen == 0);
            if waits {
                let value = self.evaluate(&watch.value.code, scope)?;
                let mut watches = scope.inst().watches.borrow_mut();
                watches[at].known = value;
                watches[at].seen = self.now.now();
            }
        }
        Ok(())
    }

    // Async computed

    /// Starts those `async computed` of an instance that are due.
    pub(super) fn look_at_loads(&mut self, scope: &Rc<Scope>) -> Result<bool, Trap> {
        let mut started = false;
        for at in 0..scope.plan.loads.len() {
            if !self.load_is_due(scope, at)? {
                self.load_is_current(scope, at);
                continue;
            }
            if self.load_may_go_on(scope, at)? {
                continue;
            }
            if self.load_has_all(scope, at)? {
                self.begin_load(scope, at)?;
                started = true;
            } else {
                self.put_off(scope, Flags::LOADS, PutOff::Load(scope.clone(), at));
            }
        }
        Ok(started)
    }

    /// Starts an `async computed` that is due.
    pub(super) fn begin_load(&mut self, scope: &Rc<Scope>, at: usize) -> Result<(), Trap> {
        self.begun = Some(Begun {
            what: "this `async computed` starts again and again, because what it leads to changes what it uses",
            at: scope.plan.loads[at].span,
        });
        self.work()?;
        self.now.begin_code();
        self.start_load(scope, at)?;
        self.now.end_code();
        Ok(())
    }

    /// The value of an input of an `async computed`, or nothing if its code would stop the program. The call may be able to do without it.
    pub(super) fn input_of_load(
        &mut self,
        scope: &Rc<Scope>,
        cell: CellId,
    ) -> Result<Option<Value>, Trap> {
        match self.read_cell(scope, cell) {
            Ok(value) => Ok(Some(value)),
            Err(trap) if trap.code() == Code::Interrupted => Err(trap),
            Err(_) => Ok(None),
        }
    }

    /// Whether the inputs of an `async computed` and the arguments of its call have a value now.
    fn load_has_all(&mut self, scope: &Rc<Scope>, at: usize) -> Result<bool, Trap> {
        let plan = scope.plan.clone();
        for cell in &plan.loads[at].inputs {
            if self.input_of_load(scope, *cell)?.is_none() {
                return Ok(false);
            }
        }
        match (plan.loads[at].args.as_ref()).map(|args| self.evaluate(args, scope)) {
            Some(Err(trap)) if trap.code() == Code::Interrupted => Err(trap),
            Some(Err(_)) => Ok(false),
            _ => Ok(true),
        }
    }

    fn load_is_due(&mut self, scope: &Rc<Scope>, at: usize) -> Result<bool, Trap> {
        let plan = scope.plan.clone();
        let old = match scope.inst().loads.borrow().get(at) {
            // It is new, or waits for the size.
            Some(load) if load.inputs.is_none() => {
                return Ok(!plan.loads[at].waits || scope.inst().is_sized.get());
            }
            Some(load) if load.asked => return Ok(true),
            Some(load) => load.inputs.clone().unwrap_or_default(),
            None => return Ok(false),
        };
        for (cell, old) in plan.loads[at].inputs.iter().zip(&old) {
            let is_same = match (old, self.input_of_load(scope, *cell)?) {
                (Some(old), Some(new)) => unchanged(old, &new),
                (old, new) => old.is_none() && new.is_none(),
            };
            if !is_same {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the run of an `async computed` may go on though it is out of date. If it only computes, it may for a while: otherwise a value
    /// that changes all the time would never have a result.
    fn load_may_go_on(&mut self, scope: &Rc<Scope>, at: usize) -> Result<bool, Trap> {
        let outdated = match scope.inst().loads.borrow().get(at) {
            Some(load) if scope.plan.loads[at].only_computes => {
                if load.asked || load.run.is_none() {
                    return Ok(false);
                }
                load.outdated
            }
            _ => return Ok(false),
        };
        match outdated {
            Outdated::Since(_) => return Ok(true),
            Outdated::TooLong => return Ok(false),
            Outdated::No => {}
        }
        let clock = self.clock_around(Some(scope))?;
        let number = self.numbers;
        self.numbers += 1;
        let since = self.time_of(clock.as_ref());
        self.timers.insert(Timer {
            due: since + OUTDATED_FOR,
            since,
            number,
            clock,
            wakes: Wakes::Load(Rc::downgrade(scope), at),
        });
        if let Some(load) = scope.inst().loads.borrow_mut().get_mut(at) {
            load.outdated = Outdated::Since(number);
        }
        Ok(true)
    }

    /// The run of an `async computed` isn't out of date, or there is none any more.
    fn load_is_current(&mut self, scope: &Rc<Scope>, at: usize) {
        let mut loads = scope.inst().loads.borrow_mut();
        let old = loads
            .get_mut(at)
            .map(|load| std::mem::take(&mut load.outdated));
        if let Some(Outdated::Since(number)) = old {
            self.timers.remove(number);
        }
    }

    /// The run of an `async computed` has been out of date for as long as it may.
    pub(super) fn load_is_late(&mut self, scope: &Rc<Scope>, at: usize) {
        if scope.gone.get() {
            return;
        }
        if let Some(load) = scope.inst().loads.borrow_mut().get_mut(at) {
            load.outdated = Outdated::TooLong;
        }
        scope.flag(Flags::LOADS);
    }

    /// Starts an `async computed`, in place of the run before.
    pub(super) fn start_load(&mut self, scope: &Rc<Scope>, at: usize) -> Result<(), Trap> {
        let plan = scope.plan.clone();
        let load = &plan.loads[at];
        self.load_is_current(scope, at);
        let run = {
            let mut loads = scope.inst().loads.borrow_mut();
            loads[at].asked = false;
            loads[at].run.take()
        };
        if let Some(run) = run {
            self.cancel(&run)?;
        }
        self.now.write(scope, load.cell, Value::case(0, []));
        let inputs = load
            .inputs
            .iter()
            .map(|cell| self.input_of_load(scope, *cell))
            .collect::<Result<Vec<_>, _>>()?;
        scope.inst().loads.borrow_mut()[at].inputs = Some(inputs);
        let Value::Task(task) = self
            .evaluate(&load.call, scope)
            .map_err(|trap| trap.at(load.span))?
        else {
            return Err(Trap::new(
                crate::Code::Unsupported,
                "an `async computed` calls something that isn't `async`",
            )
            .at(load.span));
        };
        if task.is_done() {
            let value = task.value.borrow().clone();
            self.load_ended(scope, at, value)?;
        } else {
            task.told.set(Told::Load(at as u32));
            scope.inst().loads.borrow_mut()[at].run = Some(task);
        }
        Ok(())
    }

    fn load_ended(&mut self, scope: &Rc<Scope>, at: usize, value: Value) -> Result<(), Trap> {
        let plan = scope.plan.clone();
        let load = &plan.loads[at];
        self.load_is_current(scope, at);
        let is_outdated = load.only_computes && self.load_is_due(scope, at)?;
        if let Some(state) = scope.inst().loads.borrow_mut().get_mut(at) {
            state.run = None;
        }
        let ready = match value {
            Value::Enum(case, mut parts) if load.fallible => {
                let part = parts
                    .make_mut()
                    .first_mut()
                    .map(Value::take)
                    .unwrap_or_default();
                if case == 0 { Ok(part) } else { Err(part) }
            }
            value => Ok(value),
        };
        if is_outdated {
            // It is still loading, for what its inputs are now.
            if let (Ok(value), Some(last)) = (ready, load.last) {
                self.now.write(scope, last, Value::some(value));
            }
            scope.flag(Flags::LOADS);
            return Ok(());
        }
        match ready {
            Ok(value) => {
                self.now
                    .write(scope, load.cell, Value::case(2, [value.clone()]));
                if let Some(last) = load.last {
                    self.now.write(scope, last, Value::some(value));
                }
            }
            Err(error) => self.now.write(scope, load.cell, Value::case(1, [error])),
        }
        Ok(())
    }
}
