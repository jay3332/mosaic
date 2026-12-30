//! Turns: what happens after a cause until the program is at rest again.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_ir::FuncId;
use mosaic_scene::Str;

use super::Runtime;
use crate::instance::{Flags, Scope};
use crate::views::scopes_in;
use crate::{Code, Trap, Value};

/// How often a turn may go through watches, tasks and views, and how often a frame may lay out and run what follows from that.
pub(super) const ROUNDS: u32 = 100;

/// Rounds without any work are only there to clear flags. There can't be many.
const IDLE_ROUNDS: u32 = 10_000;

/// Anything that is left to do in a turn.
const LEFT: Flags = Flags::WATCHES
    .and(Flags::WATCHES_IN)
    .and(Flags::LOADS)
    .and(Flags::LOADS_IN)
    .and(Flags::BEGIN)
    .and(Flags::VIEWS_IN)
    .and(Flags::DUE);

/// What to do with an instance whose flag is set. True if it started something.
type Look = fn(&mut Runtime, &Rc<Scope>) -> Result<bool, Trap>;

/// Something that a turn has put off: see [`Runtime::put_off`].
pub(super) enum PutOff {
    /// A `watch`, and why its value can't be worked out.
    Watch(Trap),
    /// One of the `async computed` of an instance.
    Load(Rc<Scope>, usize),
}

/// Something that the program begins by itself, or because of what it has done itself.
#[derive(Clone, Copy)]
pub(super) struct Begun {
    /// What to say if it never ends.
    pub what: &'static str,
    /// Where it is written.
    pub at: Span,
}

impl Runtime {
    /// One turn: runs the code that is its cause, and finishes it. After a stop, nothing runs.
    pub(super) fn turn(&mut self, cause: &str, code: impl FnOnce(&mut Self) -> Result<(), Trap>) {
        if self.stopped.is_some() {
            return;
        }
        if self.is_in_turn {
            // Nothing in the runtime does this.
            self.stop(Trap::new(
                Code::Unsupported,
                "a turn began inside of another one",
            ));
            return;
        }
        self.begin_turn();
        self.do_in_turn(cause, code);
        self.finish_turn(cause);
    }

    pub(super) fn begin_turn(&mut self) {
        self.is_in_turn = true;
        self.begun = None;
        if self.is_traced() {
            self.watch.begin();
        }
        // Any window can depend on any service.
        self.windows
            .iter_mut()
            .for_each(|window| window.is_stale = true);
        self.now.begin_code();
    }

    /// Runs code of the turn that has begun.
    pub(super) fn do_in_turn(
        &mut self,
        cause: &str,
        code: impl FnOnce(&mut Self) -> Result<(), Trap>,
    ) {
        if self.stopped.is_some() {
            return;
        }
        if let Err(trap) = code(self) {
            self.stop(trap.in_turn(|| cause.to_owned()));
        }
    }

    pub(super) fn finish_turn(&mut self, cause: &str) {
        self.do_in_turn(cause, Self::settle);
        self.now.end_code();
        self.is_in_turn = false;
        if self.is_traced() {
            self.trace_turn(cause);
        }
        if self.stopped.is_none() {
            self.move_focus();
            self.sweep_removed();
        }
    }

    /// Stops the program. The first reason counts.
    pub(super) fn stop(&mut self, trap: Trap) {
        let is_first = self.stopped.is_none();
        if is_first {
            self.stopped = Some(self.stop_without_secrets(trap));
        }
        self.nothing_goes_on();
        if is_first && self.run_on_stop() {
            // What that has started doesn't go on either.
            self.nothing_goes_on();
        }
    }

    /// Runs `on stop` of the app, with everything as the code that stopped has left it. If that stops too, it is over.
    fn run_on_stop(&mut self) -> bool {
        let Some(func) = self.on_stop.take() else {
            return false;
        };
        let Some(trap) = &self.stopped else {
            return false;
        };
        // Whoever stops the program from outside wants no more of it.
        if matches!(trap.code(), Code::Interrupted | Code::Unsupported) {
            return false;
        }
        let place = self.places.as_ref().and_then(|places| {
            // What the library does comes from the program.
            let (span, _) = trap.places(|span| !places(span).starts_with("std/"))?;
            Some(places(span))
        });
        let place = place.unwrap_or_default();
        let texts = [trap.code().name(), trap.message(), &place];
        let problem = Value::structure(texts.map(|text| Value::Str(Str::new(text))));
        self.now.begin_code();
        // Nobody hears of another problem: the first one counts.
        drop(self.call_func(func, None, &mut [problem]));
        self.now.end_code();
        true
    }

    fn nothing_goes_on(&mut self) {
        self.ready.clear();
        self.ending.clear();
        self.ready_outside.clear();
        self.held.clear();
        self.timers.clear();
        self.known.clear();
        self.typed.clear();
        self.drop_works();
        self.frame_waiters.clear();
    }

    /// A handler is about to run.
    pub(super) fn begin_handler(&mut self, func: FuncId) {
        self.begun = Some(Begun {
            what: "this runs again and again, because what it changes leads to the same event",
            at: self.program.funcs[func].span,
        });
    }

    /// The stop of a program that doesn't come to an end. `message` is for one that has begun nothing by itself.
    pub(super) fn endless(&self, message: &str) -> Trap {
        match self.begun {
            Some(Begun { what, at }) => Trap::new(Code::TurnEndless, what).at(at),
            None => Trap::new(Code::TurnEndless, message),
        }
    }

    /// Something happens in this round of the turn, if it still may.
    pub(super) fn work(&mut self) -> Result<(), Trap> {
        if self.rounds_left == 0 {
            return Err(self.endless(
                "what the program does in this turn leads to more of the same, without an end",
            ));
        }
        self.has_worked = true;
        Ok(())
    }

    /// Leaves out a `watch` or `async computed` in this round, because code whose value it needs would stop the program. The views may be about to
    /// remove its instance. If they don't, it is looked at again, and when a round has had nothing else to do, the next one begins with it.
    pub(super) fn put_off(&mut self, scope: &Rc<Scope>, flag: Flags, what: PutOff) {
        scope.flag(flag);
        self.is_put_off.get_or_insert(what);
    }

    /// Starts what the last round has put off first. A `watch` stops the program.
    fn start_put_off(&mut self, what: PutOff) -> Result<(), Trap> {
        if self.rounds_left == ROUNDS {
            // The first round counts, also if it had nothing to do.
            self.rounds_left -= 1;
        }
        match what {
            PutOff::Watch(trap) => {
                self.work()?;
                Err(trap)
            }
            PutOff::Load(scope, at) => self.begin_load(&scope, at),
        }
    }

    /// Ends what was removed, and runs tasks, watches, `async computed` and views until nothing is out of date.
    fn settle(&mut self) -> Result<(), Trap> {
        self.rounds_left = ROUNDS;
        self.let_go = 0;
        self.is_put_off = None;
        for _ in 0..IDLE_ROUNDS {
            let has_worked = std::mem::take(&mut self.has_worked);
            if let Some(what) = self.is_put_off.take()
                && !has_worked
            {
                self.start_put_off(what)?;
            }
            self.round()?;
            if self.has_worked {
                self.rounds_left -= 1;
            }
            // What a `watch` has changed last may be what somebody waits for, though nothing shows it.
            if !self.is_unsettled() && !self.let_one_go()? {
                // What is made outside of a turn may take any number of steps.
                self.rounds_left = ROUNDS;
                return self.say_titles();
            }
        }
        Err(Trap::new(
            Code::Unsupported,
            "a turn doesn't end, though nothing is left to do",
        ))
    }

    fn round(&mut self) -> Result<(), Trap> {
        self.now.begin_code();
        if self.end_removed()? {
            self.work()?;
        }
        loop {
            while let Some(task) = self.ready.pop_front() {
                self.work()?;
                self.resume(&task, None)?;
            }
            if !self.let_one_go()? {
                break;
            }
        }
        let mut started = self.sweep(Flags::WATCHES, Flags::WATCHES_IN, Self::look_at_watches)?;
        started |= self.sweep(Flags::LOADS, Flags::LOADS_IN, Self::look_at_loads)?;
        self.now.end_code();
        if started { Ok(()) } else { self.update_all() }
    }

    /// Whether something may be left to do.
    pub(super) fn is_unsettled(&self) -> bool {
        !self.ready.is_empty()
            || !self.ending.is_empty()
            || self.tops().iter().any(|top| top.flags.get().has(LEFT))
    }

    /// The instances that aren't in others: services of the program, then what windows show.
    pub(super) fn tops(&self) -> Vec<Rc<Scope>> {
        self.services
            .iter()
            .chain(self.windows.iter().filter_map(|window| window.top.as_ref()))
            .cloned()
            .collect()
    }

    /// Goes to every instance with a flag, in the order of the tree.
    fn sweep(&mut self, own: Flags, inside: Flags, look: Look) -> Result<bool, Trap> {
        let mut started = false;
        for top in self.tops() {
            started |= self.sweep_in(&top, own, inside, look)?;
        }
        Ok(started)
    }

    fn sweep_in(
        &mut self,
        scope: &Rc<Scope>,
        own: Flags,
        inside: Flags,
        look: Look,
    ) -> Result<bool, Trap> {
        let flags = scope.flags.get();
        if scope.gone.get() || !flags.has(own.and(inside)) {
            return Ok(false);
        }
        // What is flagged from here on has another epoch.
        self.now.begin_code();
        scope.clear(own.and(inside));
        let mut started = flags.has(own) && scope.inst.is_some() && look(self, scope)?;
        if flags.has(inside) || scope.flags.get().has(inside) {
            for inner in scopes_in(scope) {
                started |= self.sweep_in(&inner, own, inside, look)?;
            }
        }
        Ok(started)
    }

    pub(super) fn has_fresh(&self) -> bool {
        self.tops()
            .iter()
            .any(|top| top.flags.get().has(Flags::FRESH.and(Flags::FRESH_IN)))
    }

    /// Runs what the last frame has shown for the first time: `mount`s and `appear` handlers, in the order of the tree. False if there is
    /// nothing.
    pub(super) fn run_fresh(&mut self) -> bool {
        if !self.has_fresh() {
            return false;
        }
        let is_command = self.program.app.as_ref().is_some_and(|app| app.is_command);
        let when = if is_command {
            "the start of the program"
        } else {
            "the first frame of a view"
        };
        self.turn(when, |rt| {
            let mut fresh = Vec::new();
            rt.tops()
                .iter()
                .for_each(|top| super::frames::find_fresh(top, &mut fresh));
            fresh.into_iter().try_for_each(|new| rt.greet(&new))
        });
        true
    }
}
