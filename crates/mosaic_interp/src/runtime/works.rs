//! Works in the background. The values of the interpreter can't go to another thread, so works run between turns, a slice at a time.
//!
//! A work has everything that it reads: it computes the same whenever it runs. So one runs after the other, in the order in which they were
//! started, and each arrives in a turn of its own as soon as it has ended. While a window is open, all of them together get only a part of the
//! time between two pictures. They have a stack of their own, on which the one that has begun stays until then.
//!
//! In a test, a work is done when the action returns that has started it. If its `TestClock` says how long works take, each arrives so much
//! later than it was started.

use std::rc::Rc;

use mosaic_ir::FuncId;

use super::Runtime;
use super::time::{Timer, Wakes};
use crate::instance::Scope;
use crate::task::{Pending, State, Task};
use crate::{Fields, Trap, Value};

/// How long works may run for each picture.
#[cfg(not(target_family = "wasm"))]
const SLICE: std::time::Duration = std::time::Duration::from_millis(4);

/// In a browser, the interpreter has no clock. This is about as long there: how often the loop looks whether it should go on.
#[cfg(target_family = "wasm")]
const SLICE: u32 = 10;

/// What lets a work arrive, for people.
const CAUSE: &str = "work in the background";

/// The part of the time for a picture that works have.
#[derive(Clone, Copy)]
pub(crate) struct Slice {
    #[cfg(not(target_family = "wasm"))]
    until: std::time::Instant,
    #[cfg(target_family = "wasm")]
    left: u32,
}

impl Slice {
    fn new() -> Self {
        Self {
            #[cfg(not(target_family = "wasm"))]
            until: std::time::Instant::now() + SLICE,
            #[cfg(target_family = "wasm")]
            left: SLICE,
        }
    }

    /// Whether something else has to have its turn.
    pub(crate) fn is_over(&mut self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        let is_over = std::time::Instant::now() >= self.until;
        #[cfg(target_family = "wasm")]
        let is_over = {
            self.left = self.left.saturating_sub(1);
            self.left == 0
        };
        is_over
    }
}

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

impl Work {
    /// Who waits for it.
    pub(super) fn task(&self) -> &Rc<Task> {
        &self.task
    }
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
            let since = self.time_of(clock.as_ref());
            self.timers.insert(Timer {
                due: since + takes,
                since,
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
        !self.holds_works && self.works.values().any(|work| !work.is_timed)
    }

    /// From now on, works in the background run only with [`Self::finish_work`]. For tools that decide themselves what happens next.
    #[doc(hidden)]
    pub fn hold_works(&mut self) {
        self.holds_works = true;
    }

    /// Lets the work that was started first arrive. False if there is none.
    #[doc(hidden)]
    pub fn finish_work(&mut self) -> bool {
        self.enter();
        self.go_on_with_work(None)
    }

    /// Goes on with the first work, and lets it arrive if it ends in this slice. Without a slice, it runs to its end. False if none has
    /// arrived.
    pub(super) fn go_on_with_work(&mut self, slice: Option<&mut Slice>) -> bool {
        let mut works = self.works.iter();
        let first = works.find(|(_, work)| !work.is_timed);
        let Some(number) = first.map(|(number, _)| *number) else {
            return false;
        };
        self.go_on_with(number, slice)
    }

    /// Works get the time that they have for one picture.
    pub(super) fn slice_works(&mut self) {
        if !self.has_work() {
            return;
        }
        self.sliced_at = self.time;
        let mut slice = Slice::new();
        while self.go_on_with_work(Some(&mut slice)) && !slice.is_over() {}
    }

    /// Runs a work until it ends or its slice is over. If it has ended, it arrives.
    pub(super) fn go_on_with(&mut self, number: u64, slice: Option<&mut Slice>) -> bool {
        let Some(work) = self.works.get_mut(&number) else {
            return false;
        };
        let begins = (!work.has_begun).then(|| (work.func, std::mem::take(&mut work.captures)));
        work.has_begun = true;
        self.printed = Some(std::mem::take(&mut work.printed));
        self.slice = slice.as_deref().copied();
        std::mem::swap(&mut self.stack, &mut self.work_stack);
        let result = self.run_work(begins);
        std::mem::swap(&mut self.stack, &mut self.work_stack);
        if let (Some(slice), Some(left)) = (slice, self.slice.take()) {
            *slice = left;
        }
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
        let line = self.without_secrets(line);
        match &mut self.printed {
            Some(printed) => printed.push(line.into_owned()),
            None => self.platform.print(&line),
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
