//! Works in the background. The values of the interpreter can't go to another thread, so works run between turns, a slice at a time.
//!
//! A work has everything that it reads: it computes the same whenever it runs. So one runs after the other, in the order in which they were
//! started, and each arrives in a turn of its own as soon as it has ended. While a window is open, all of them together get only a part of the
//! time between two pictures. They have a stack of their own, on which the one that has begun stays until then.
//!
//! In a test, a work is done when the action returns that has started it. If its `TestClock` says how long works take, each arrives so much
//! later than it was started.

use std::rc::Rc;
use std::time::{Duration, Instant};

use mosaic_ir::FuncId;

use super::Runtime;
use super::time::{Timer, Wakes};
use crate::instance::Scope;
use crate::task::{Pending, State, Task};
use crate::{Fields, Trap, Value};

/// How long works may run for each picture.
const SLICE: Duration = Duration::from_millis(4);

/// What lets a work arrive, for people.
const CAUSE: &str = "work in the background";

/// A work that hasn't arrived.
pub(super) struct Work {
    /// Ends with it.
    task: Rc<Task>,
    func: FuncId,
    /// What it gets, until it begins.
    captures: Fields,
    has_begun: bool,
    /// A timer says when it arrives.
    is_timed: bool,
    /// What it has printed so far. Nobody sees that before it arrives.
    printed: Vec<String>,
}

impl Runtime {
    /// Notes a work that a task waits for. Nothing of it runs yet.
    pub(crate) fn begin_work(
        &mut self,
        task: &Rc<Task>,
        func: FuncId,
        captures: Fields,
        scope: Option<&Rc<Scope>>,
    ) -> Result<(), Trap> {
        let clock = self.clock_around(scope)?;
        let takes = clock
            .as_ref()
            .map_or(0.0, |clock| self.property(clock, "work").as_float());
        let number = self.numbers;
        self.numbers += 1;
        let is_timed = takes > 0.0;
        if is_timed {
            self.timers.insert(Timer {
                due: self.time_of(clock.as_ref()) + takes,
                number,
                clock,
                wakes: Wakes::Work,
            });
        }
        let work = Work {
            task: task.clone(),
            func,
            captures,
            has_begun: false,
            is_timed,
            printed: Vec::new(),
        };
        self.works.insert(number, work);
        task.pending.replace(Some(Pending::Work(number)));
        task.state.set(State::Waiting);
        self.check_owner(task)
    }

    /// Whether a work could run now.
    pub(super) fn has_work(&self) -> bool {
        self.works.values().any(|work| !work.is_timed)
    }

    /// Goes on with the first work, and lets it arrive if it ends before a moment, or at any time. False if none has arrived.
    pub(super) fn go_on_with_work(&mut self, until: Option<Instant>) -> bool {
        let mut works = self.works.iter();
        let first = works.find(|(_, work)| !work.is_timed);
        let Some(number) = first.map(|(number, _)| *number) else {
            return false;
        };
        self.go_on_with(number, until)
    }

    /// Works get the time that they have for one picture.
    pub(super) fn slice_works(&mut self) {
        if !self.has_work() {
            return;
        }
        self.sliced_at = self.time;
        let until = Instant::now() + SLICE;
        while self.go_on_with_work(Some(until)) && Instant::now() < until {}
    }

    /// Runs a work until it ends or a moment has come. If it has ended, it arrives.
    pub(super) fn go_on_with(&mut self, number: u64, until: Option<Instant>) -> bool {
        let Some(work) = self.works.get_mut(&number) else {
            return false;
        };
        let begins = (!work.has_begun).then(|| (work.func, std::mem::take(&mut work.captures)));
        work.has_begun = true;
        self.printed = Some(std::mem::take(&mut work.printed));
        self.work_until = until;
        std::mem::swap(&mut self.stack, &mut self.work_stack);
        let result = self.run_work(begins);
        std::mem::swap(&mut self.stack, &mut self.work_stack);
        self.work_until = None;
        let printed = self.printed.take().unwrap_or_default();
        let result = match result {
            Ok(Some(value)) => Ok(value),
            Ok(None) => {
                if let Some(work) = self.works.get_mut(&number) {
                    work.printed = printed;
                }
                return false;
            }
            Err(trap) => Err(trap),
        };
        if let Some(work) = self.works.remove(&number) {
            self.arrive(&work.task, &printed, result);
        }
        true
    }

    /// The turn in which others hear of what a work has given.
    fn arrive(&mut self, task: &Rc<Task>, printed: &[String], result: Result<Value, Trap>) {
        let arrive = |rt: &mut Self| {
            printed.iter().for_each(|line| rt.platform.print(line));
            task.pending.take();
            rt.finish(task, result?)
        };
        if !task.is_outside.get() {
            self.turn(CAUSE, arrive);
        } else if self.stopped.is_none()
            && let Err(trap) = arrive(self)
        {
            // The body of a test is outside of all turns.
            self.stop(trap);
        }
    }

    /// Nobody waits for a work any more. If it has begun, it doesn't go on.
    pub(super) fn drop_work(&mut self, number: u64) {
        self.timers.remove(number);
        if self
            .works
            .remove(&number)
            .is_some_and(|work| work.has_begun)
        {
            self.work_stack.unwind(0);
        }
    }

    /// Nothing runs any more.
    pub(super) fn drop_works(&mut self) {
        self.works.clear();
        self.work_stack.unwind(0);
    }

    /// Shows a line to whoever develops the program, at once or when the work arrives that prints it.
    pub(crate) fn print(&mut self, line: &str) {
        match &mut self.printed {
            Some(printed) => printed.push(line.to_owned()),
            None => self.platform.print(line),
        }
    }

    /// The `TestClock` that code goes by. Outside of tests there is none.
    pub(super) fn clock_around(
        &mut self,
        scope: Option<&Rc<Scope>>,
    ) -> Result<Option<Rc<Scope>>, Trap> {
        let service = self.clock_service.filter(|_| self.is_test);
        let (Some(service), Some(_)) = (service, self.test_clock_comp) else {
            return Ok(None);
        };
        let clock = self.service_for(scope, service)?;
        Ok(self.test_clock(Some(&clock)))
    }
}
