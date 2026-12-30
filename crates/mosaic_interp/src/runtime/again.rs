//! Going on with a changed program, for whoever shows a program while it is written.

use std::rc::Rc;

use mosaic_ir::Program;
use mosaic_scene::Input;

use super::{Options, Restored, Runtime};

impl Runtime {
    /// The program is going to be [changed](Self::change_program) while it runs. Say so before it starts: what is made without a name can't be found
    /// again.
    pub fn expect_changes(&mut self) {
        self.want_names();
    }

    /// Goes on with a changed program. State stays where a component with the same path has a state with the same name and type; what is lost
    /// is in the result. Everything else is made anew: what loads loads again, and `mount`s run again.
    ///
    /// The scenes are new ones, so that everything has to be painted. `size` gives the [`Input::Resize`] for each window.
    pub fn change_program(
        &mut self,
        program: Rc<Program>,
        size: &mut dyn FnMut(u32) -> Input,
    ) -> Restored {
        let snapshot = self.snapshot();
        let (now, numbers) = (self.time, self.numbers);
        let options = Options {
            fonts: self.fonts.clone(),
            step_limit: self.step_limit,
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
        let restored = next.stop_keeping();
        next.keep_places(&snapshot);
        *self = next;
        restored
    }
}
