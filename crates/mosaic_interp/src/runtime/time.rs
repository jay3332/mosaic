//! Clocks and timers.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use super::Runtime;
use crate::Value;
use crate::instance::Scope;
use crate::task::Task;

/// Time between two frames of a `TestClock`, in ms.
pub(super) const TEST_FRAME: f64 = 16.0;

/// What a `TestClock` keeps: where it was moved to. Before that, it is where its property says.
#[derive(Default)]
pub(crate) struct TestTime {
    pub now: Option<f64>,
}

/// Something that waits for a time.
pub(super) struct Timer {
    pub due: f64,
    /// When the wait began, by the same clock.
    pub since: f64,
    /// Those that are due at the same time go on in this order.
    pub number: u64,
    /// The `TestClock` that has to come to this time, or the clock of the platform.
    pub clock: Option<Rc<Scope>>,
    pub wakes: Wakes,
}

/// What happens when the time has come.
pub(super) enum Wakes {
    /// A task goes on, and gets this.
    Task(Rc<Task>, Value),
    /// A task goes on that waits for the next frame, and gets the time that has passed.
    Frame(Rc<Task>),
    /// The work in the background with the number of the timer arrives.
    Work,
    /// The run of the `async computed` at this place of an instance has been out of date for too long.
    Load(Weak<Scope>, usize),
}

/// Everything that waits for a time, in order.
#[derive(Default)]
pub(super) struct Timers {
    list: BTreeMap<(Order, u64), Timer>,
    due: BTreeMap<u64, f64>,
}

/// Puts numbers in the order of [`f64::total_cmp`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Order(i64);

impl Order {
    fn of(value: f64) -> Self {
        let bits = value.to_bits() as i64;
        Self(bits ^ (((bits >> 63) as u64) >> 1) as i64)
    }
}

fn is_of(timer: &Timer, clock: Option<&Rc<Scope>>) -> bool {
    match (&timer.clock, clock) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl Timers {
    pub(super) fn insert(&mut self, timer: Timer) {
        self.due.insert(timer.number, timer.due);
        self.list
            .insert((Order::of(timer.due), timer.number), timer);
    }

    pub(super) fn remove(&mut self, number: u64) {
        self.take(number);
    }

    pub(super) fn take(&mut self, number: u64) -> Option<Timer> {
        let due = self.due.remove(&number)?;
        self.list.remove(&(Order::of(due), number))
    }

    /// When the first timer of a clock is due, unless that is never.
    pub(super) fn first(&self, clock: Option<&Rc<Scope>>) -> Option<f64> {
        self.list
            .values()
            .find(|timer| is_of(timer, clock))
            .map(|timer| timer.due)
            .filter(|due| *due < f64::INFINITY)
    }

    /// The timers of a clock that are due by a time, in order.
    pub(super) fn due(&self, clock: Option<&Rc<Scope>>, by: f64) -> Vec<u64> {
        let due = self.list.values().take_while(|timer| timer.due <= by);
        due.filter(|timer| is_of(timer, clock))
            .map(|timer| timer.number)
            .collect()
    }

    /// Those of the clock of the platform, in order.
    pub(super) fn of_platform(&self) -> impl Iterator<Item = &Timer> {
        self.list.values().filter(|timer| timer.clock.is_none())
    }

    pub(super) fn clear(&mut self) {
        self.list.clear();
        self.due.clear();
    }
}

impl Runtime {
    /// The instance, if it is a `TestClock`.
    pub(crate) fn test_clock(&self, scope: Option<&Rc<Scope>>) -> Option<Rc<Scope>> {
        let clock = scope?.instance();
        (Some(clock.plan.comp) == self.test_clock_comp).then(|| clock.clone())
    }

    /// What time it is in ms, by a `TestClock` or by the clock of the platform, which stands still during a turn.
    pub(crate) fn time_of(&self, clock: Option<&Rc<Scope>>) -> f64 {
        match clock {
            Some(clock) => {
                let moved = clock.native(|time: &mut TestTime| time.now);
                moved.unwrap_or_else(|| self.property(clock, "at").as_struct()[0].as_float())
            }
            None => self.time,
        }
    }

    /// Lets the timers go on that are due by the clock. Each is a turn. Those that these turns add wait.
    pub(super) fn fire_timers(&mut self, clock: Option<&Rc<Scope>>) {
        let now = self.time_of(clock);
        for number in self.timers.due(clock, now) {
            if self.stopped.is_some() {
                return;
            }
            let Some(timer) = self.timers.take(number) else {
                continue;
            };
            match timer.wakes {
                Wakes::Task(task, gives) => {
                    task.pending.take();
                    self.go_on("a timer", &task, gives);
                }
                Wakes::Frame(task) => {
                    task.pending.take();
                    let gives = Value::Float(now - timer.due + TEST_FRAME);
                    self.go_on("a timer", &task, gives);
                }
                Wakes::Work => {
                    self.go_on_with(number, None);
                }
                Wakes::Load(scope, at) => {
                    if let Some(scope) = scope.upgrade() {
                        self.turn("a timer", |rt| {
                            rt.load_is_late(&scope, at);
                            Ok(())
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers_have_an_order() {
        let mut timers = Timers::default();
        for (number, due) in [(1, 5.0), (2, -1.0), (3, 5.0), (4, 0.0), (5, f64::INFINITY)] {
            timers.insert(Timer {
                due,
                since: due,
                number,
                clock: None,
                wakes: Wakes::Task(Task::new(None), Value::Void),
            });
        }
        assert_eq!(timers.first(None), Some(-1.0));
        assert_eq!(timers.due(None, 5.0), [2, 4, 1, 3]);
        timers.remove(1);
        assert!(timers.take(2).is_some() && timers.take(2).is_none());
        assert_eq!(timers.due(None, 1e300), [4, 3]);
        timers.remove(4);
        timers.remove(3);
        assert_eq!(timers.first(None), None);
    }
}
