//! `items.map_async(change, at_once)`

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{Next, Runtime};
use crate::task::{Body, MapAsync, State, Task};
use crate::{Code, Trap, Value};

impl Runtime {
    /// Starts it, or takes the results if all is done. The list, the function and the number are in the value registers from `at` on.
    pub(super) fn map_async(&mut self, at: usize) -> Result<Next, Trap> {
        let task = self
            .stack
            .frames
            .last()
            .and_then(|frame| frame.task.clone());
        let task =
            task.ok_or_else(|| Trap::new(Code::Unsupported, "only `async` functions can wait"))?;
        let map = task.map.borrow().clone();
        let map = match map {
            Some(map) => map,
            None => self.start_map(&task, at)?,
        };
        let left = map
            .workers
            .borrow()
            .iter()
            .filter(|worker| !worker.is_done())
            .count();
        if left > 0 {
            for worker in map
                .workers
                .borrow()
                .iter()
                .filter(|worker| !worker.is_done())
            {
                worker.awaiters.borrow_mut().push(task.clone());
            }
            task.left.set(left as u32);
            // This instruction runs again when they are done.
            let pc = self.stack.frames.last().map_or(0, |frame| frame.pc) - 1;
            return self.pause(pc, None);
        }
        task.map.take();
        task.calls.borrow_mut().retain(|call| !call.is_done());
        self.stack.values[at] = Value::list(map.results.take());
        Ok(Next::Same)
    }

    fn start_map(&mut self, task: &Rc<Task>, at: usize) -> Result<Rc<MapAsync>, Trap> {
        let items = self.stack.values[at].take().as_list().clone();
        let Value::Func(change) = self.stack.values[at + 1].take() else {
            return Err(Trap::new(Code::Unsupported, "`map_async` needs a function"));
        };
        let at_once =
            usize::try_from(self.stack.values[at + 2].as_int().max(1)).unwrap_or(usize::MAX);
        let count = items.len();
        let map = Rc::new(MapAsync {
            workers: RefCell::default(),
            items,
            change,
            next: Cell::new(0),
            results: RefCell::new(vec![Value::Void; count]),
        });
        task.map.replace(Some(map.clone()));
        for _ in 0..at_once.min(count) {
            let worker = Task::new(task.owner.clone());
            worker.is_awaited.set(true);
            task.calls.borrow_mut().push(worker.clone());
            map.workers.borrow_mut().push(worker.clone());
            self.work_on_map(&worker, &map)?;
        }
        Ok(map)
    }

    /// Takes items until one has to be waited for, or none is left.
    fn work_on_map(&mut self, worker: &Rc<Task>, map: &Rc<MapAsync>) -> Result<(), Trap> {
        loop {
            let at = map.next.get();
            let Some(item) = map.items.get(at) else {
                return self.finish(worker, Value::Void);
            };
            map.next.set(at + 1);
            let value = match self.call_for(&map.change.clone(), &mut [item], worker)? {
                Ok(value) => value,
                Err(call) if call.is_done() => {
                    worker.calls.borrow_mut().clear();
                    call.value.borrow().clone()
                }
                Err(call) => {
                    call.awaiters.borrow_mut().push(worker.clone());
                    worker.left.set(1);
                    worker.state.set(State::Waiting);
                    worker.body.replace(Body::Worker(map.clone(), at, call));
                    return Ok(());
                }
            };
            map.results.borrow_mut()[at] = value;
        }
    }

    /// The call that a worker waited for has ended.
    pub(crate) fn go_on_with_map(
        &mut self,
        worker: &Rc<Task>,
        map: &Rc<MapAsync>,
        at: usize,
        call: &Rc<Task>,
    ) -> Result<(), Trap> {
        worker.calls.borrow_mut().clear();
        map.results.borrow_mut()[at] = call.value.borrow().clone();
        self.work_on_map(worker, map)
    }
}
