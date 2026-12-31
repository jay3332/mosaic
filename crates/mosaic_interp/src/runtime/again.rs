//! Going on with a changed program, for whoever shows a program while it is written.

use std::rc::Rc;
use std::sync::atomic::Ordering;

use mosaic_ir::Program;
use mosaic_scene::Input;

use super::{Options, Restored, Runtime};
use crate::{Code, Trap};

/// How many steps old code may take to end. Nobody could do anything else meanwhile.
const LAST_STEPS: u64 = 20_000_000;

impl Runtime {
    /// Ends all code before the program goes on with other code: tasks are cancelled, handlers of `disappear` are called, and `defer`s run, as if
    /// everything was removed. So the state that the other code begins with has nothing of what was under way. The instances stay for a
    /// [snapshot](Self::snapshot), and nothing that is started now goes on after its first wait. No `watch` hears of what changes.
    ///
    /// Also after a stop. Gives why something has stopped here, which keeps nothing else from ending.
    pub(crate) fn end_all_code(&mut self) -> Vec<Trap> {
        let cause = "the end of the code before the change";
        let most = self.steps().saturating_add(LAST_STEPS);
        let limit = self.step_limit.replace(most);
        self.enter();
        self.begin_turn();
        self.stops = Some(Vec::new());
        let ended = self.end_scopes();
        let mut stops = self.stops.take().unwrap_or_default();
        self.stopped_in = None;
        self.now.end_code();
        self.is_in_turn = false;
        if self.is_traced() {
            self.trace_turn(cause);
        }
        self.step_limit = limit;
        // If somebody else interrupts it, the other code hears of that too.
        if let Err(trap) = ended
            && !self.cancel.load(Ordering::Relaxed)
        {
            let why = "what the old code does at its end takes too long";
            stops.push(
                trap.with_code(Code::TurnEndless)
                    .with_message(why.to_owned()),
            );
        }
        // Whoever shows them has no program any more to ask what is a password.
        let secrets = self.secrets();
        let stops = stops.into_iter();
        stops
            .map(|trap| trap.in_turn(|| cause.to_owned()))
            .map(|trap| trap.without(&|text| secrets.hide(text).into_owned()))
            .collect()
    }

    /// The program is going to be [changed](Self::change_program) while it runs. Say so before it starts: what is made without a name can't be found
    /// again.
    pub fn expect_changes(&mut self) {
        self.want_names();
    }

    /// Goes on with a changed program. State stays where a component with the same path has a state with the same name and type; what is lost
    /// is in the result. Everything else is made anew: what loads loads again, and `mount`s run again. What was under way ends before, with its
    /// `defer`s.
    ///
    /// The scenes are new ones, so that everything has to be painted. `size` gives the [`Input::Resize`] for each window.
    pub fn change_program(
        &mut self,
        program: Rc<Program>,
        size: &mut dyn FnMut(u32) -> Input,
    ) -> Restored {
        let stops = self.end_all_code();
        let snapshot = self.snapshot();
        let (now, numbers) = (self.time, self.numbers);
        let options = Options {
            fonts: self.fonts.clone(),
            step_limit: self.step_limit,
            pixel_limit: self.pixel_limit,
            before_act: self.before_act.clone(),
            counts: self.counter.as_ref().map(|counter| counter.is_own()),
            traces: self.recorder.is_some(),
            cancel: self.cancel.clone(),
            most_calls: self.most_calls,
            stack_limit: self.stack_limit,
            is_live: self.is_live,
            look: self.look,
            shaders: self.shader_runner,
            checks_proofs: self.facts.checks_proofs,
            spirv: self.spirv,
            places: self.places.clone(),
        };
        let mut next = Self::new(program, self.take_platform(), options);
        next.usual = std::mem::take(&mut self.usual);
        next.keep(&snapshot, false);
        next.take_seats(self.seats());
        next.count_from(numbers);
        next.go_on_hiding(self);
        next.start(None, now);
        // Lists make their rows when they know how much room there is.
        for window in next.windows().collect::<Vec<_>>() {
            next.input(window, size(window));
            next.frame(window, now);
        }
        let restored = Restored {
            stops,
            ..next.stop_keeping()
        };
        next.keep_places(&snapshot);
        *self = next;
        restored
    }
}
