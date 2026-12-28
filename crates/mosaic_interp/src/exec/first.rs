//! `first(a, b)` of `std.tasks`

use std::rc::Rc;

use super::{Next, Runtime};
use crate::task::{First, State, Task};
use crate::{Code, Trap, Value};

impl Runtime {
    /// Starts the works, or takes the result of the one that has won. The list of them is in the value register `at`.
    pub(super) fn first_of(&mut self, at: usize) -> Result<Next, Trap> {
        let task = self
            .stack
            .frames
            .last()
            .and_then(|frame| frame.task.clone());
        let task =
            task.ok_or_else(|| Trap::new(Code::Unsupported, "only `async` functions can wait"))?;
        if let First::Won(value) = task.first.take() {
            self.stack.values[at] = value;
            return Ok(Next::Same);
        }
        let works = self.stack.values[at].take().as_list().clone();
        let mut calls = Vec::new();
        for i in 0..works.len() {
            let Some(Value::Func(work)) = works.get(i) else {
                return Err(Trap::new(Code::Unsupported, "`first` needs functions"));
            };
            let value = match self.call_for(&work, &mut [], &task)? {
                Ok(value) => value,
                Err(call) if call.is_done() => call.value.borrow().clone(),
                Err(call) => {
                    calls.push(call);
                    continue;
                }
            };
            // Those after it never start.
            self.cancel_calls(&task)?;
            self.stack.values[at] = value;
            return Ok(Next::Same);
        }
        for call in calls {
            call.awaiters.borrow_mut().push(task.clone());
        }
        task.first.replace(First::Waits);
        task.left.set(1);
        // This instruction runs again when one is done.
        let pc = self.stack.frames.last().map_or(0, |frame| frame.pc) - 1;
        self.pause(pc, None)
    }

    /// Cancels what a task waits for, the last one that was started first.
    pub(crate) fn cancel_calls(&mut self, task: &Rc<Task>) -> Result<(), Trap> {
        loop {
            let last = task.calls.borrow_mut().pop();
            let Some(call) = last else { return Ok(()) };
            self.cancel(&call)?;
        }
    }

    /// One of the works of a `first` has ended, which goes on now. The others are cancelled at once, before anything else runs.
    pub(crate) fn win(&mut self, waiting: Rc<Task>, value: Value) -> Result<(), Trap> {
        if waiting.state.get() != State::Waiting {
            return Ok(());
        }
        waiting.first.replace(First::Won(value));
        waiting.left.set(0);
        let losers = waiting.calls.take();
        self.make_ready(waiting);
        for call in losers.iter().rev() {
            self.cancel(call)?;
        }
        Ok(())
    }
}
