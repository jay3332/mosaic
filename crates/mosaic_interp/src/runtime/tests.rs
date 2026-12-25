//! Running tests: what they render, their clock, and going on until nothing is left to do.

use std::cell::Cell;
use std::rc::Rc;

use mosaic_ir::{CellId, CompId, FuncId, ServiceId};
use mosaic_scene::Size;

use super::time::TestTime;
use super::windows::Look;
use super::{Runtime, turns::ROUNDS};
use crate::code::Render;
use crate::instance::{ContextCell, Entry, How, Level, Provided, Scope, service_in};
use crate::value::{Handle, Theme};
use crate::{Code, Trap, Value};

/// How many frames in a row a test may need, and how often things may go on at one time of its clock.
const FRAMES: u32 = ROUNDS;
const MOMENTS: u32 = 10_000;

/// The size of what a test renders, without `at`.
const USUAL: Size = Size::new(1280.0, 800.0);

/// What test programs have in place of built-in services: the name of the service and of the implementation.
const STAND_INS: [(&str, &str); 2] = [("clock", "TestClock"), ("random", "TestRandom")];

/// What `render` was given, for a `restart`.
pub(super) struct Rendered {
    comp: CompId,
    props: Vec<(CellId, Value)>,
    level: Rc<Level>,
    look: Look,
    theme: Option<Theme>,
}

impl Runtime {
    /// Runs one of the tests of the program, which needs a new runtime for each. The platform should be one like
    /// [`Memory`](crate::platform::Memory), which has nothing outside.
    ///
    /// # Errors
    /// With the reason why the test failed.
    pub fn run_test(&mut self, test: usize) -> Result<(), Trap> {
        self.enter();
        let program = self.program.clone();
        for (service, stand_in) in STAND_INS {
            let service = program
                .services
                .iter_enumerated()
                .find(|(_, s)| s.name.as_str() == service);
            let comp = program.comps.iter_enumerated().find(|(_, comp)| {
                let implemented = comp.implements.as_ref().map(|i| i.service);
                comp.name.as_str() == stand_in
                    && implemented.is_some()
                    && implemented == service.map(|(id, _)| id)
            });
            if let (Some((service, _)), Some((comp, _))) = (service, comp) {
                self.stand_ins.push((service, comp));
            }
        }
        self.look = Look::default();
        self.usual.is_still = true;
        self.is_test = true;
        let test = &program.tests[test];
        let done = self
            .provide_around(test)
            .and_then(|()| self.run_body(test.func))
            .map_err(|trap| trap.at(test.span));
        if let Err(trap) = done {
            self.stop(trap);
        }
        self.end();
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// Evaluates what a test has after `with`. It is around everything that the test does.
    fn provide_around(&mut self, test: &mosaic_ir::Test) -> Result<(), Trap> {
        let mut entries = Vec::new();
        for (service, code) in &test.services {
            let provided = match &code.expr.kind {
                mosaic_ir::ExprKind::MakeService(comp, props) => {
                    let mut values = Vec::with_capacity(props.len());
                    for (cell, value) in props {
                        values.push((*cell, self.run_expr(None, &code.locals, value)?));
                    }
                    Provided::new(How::Values(*comp, values))
                }
                _ => given_service(Some(self.run_expr(None, &code.locals, &code.expr)?)),
            };
            entries.push(Entry::Service(*service, provided));
        }
        let (mut look, mut theme) = (self.look, self.usual.theme);
        for (context, code) in &test.contexts {
            let value = self.run_expr(None, &code.locals, &code.expr)?;
            entries.push(self.context_entry(*context, value, &mut look, &mut theme));
        }
        (self.look, self.usual.theme) = (look, theme);
        if !entries.is_empty() {
            self.root = Level::outermost(Some(self.root.clone()), entries);
        }
        Ok(())
    }

    /// A context for what is rendered. Facts about the window are given like contexts, with these names.
    fn context_entry(
        &self,
        context: mosaic_ir::ContextId,
        value: Value,
        look: &mut Look,
        theme: &mut Option<Theme>,
    ) -> Entry {
        match (self.program.contexts[context].name.as_str(), &value) {
            ("dark", Value::Bool(dark)) => look.dark = *dark,
            ("reduced_motion", Value::Bool(reduced)) => look.reduced_motion = *reduced,
            ("direction", Value::Enum(direction, _)) => look.rtl = *direction == 1,
            ("theme", Value::Theme(given)) => *theme = Some(*given),
            _ => {}
        }
        let cell = ContextCell {
            value: value.into(),
            ..ContextCell::default()
        };
        Entry::Context(context, Rc::new(cell))
    }

    fn run_body(&mut self, func: FuncId) -> Result<(), Trap> {
        self.is_body = self.program.funcs[func].is_async;
        let Some(task) = self.call_func(func, None, &mut [])? else {
            return Ok(());
        };
        while !task.is_done() {
            if let Some(trap) = &self.stopped {
                return Err(trap.clone());
            }
            let went_on = match self.ready_outside.pop_front() {
                Some(task) => {
                    self.resume(&task, None)?;
                    true
                }
                None => self.do_what_is_left()?,
            };
            if !went_on && !task.is_done() && self.ready_outside.is_empty() {
                return Err(Trap::new(
                    Code::TestWaits,
                    "the test waits for something that never happens",
                ));
            }
        }
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// The code of a test is about to do something with the program, which first follows what that code has changed.
    pub(super) fn leave_test(&mut self) -> Result<(), Trap> {
        if self.is_in_turn {
            return Err(Trap::new(
                Code::Unsupported,
                "this can only be called by the code of a test itself",
            ));
        }
        if self.is_unsettled() {
            self.turn("the code of a test", |_| Ok(()));
        }
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// Lets the program go on until it has nothing to do. True if there was something.
    fn do_what_is_left(&mut self) -> Result<bool, Trap> {
        let (mut frames, mut answers) = (0, 0);
        loop {
            self.leave_test()?;
            let answered = self.notice_storage() || self.go_on_with_known() || {
                let finished = self.platform.finished();
                finished.is_some_and(|(id, answer)| {
                    self.finished(id, answer);
                    true
                })
            };
            if answered {
                answers += 1;
                frames = 0;
                if answers > MOMENTS {
                    return self.endless(
                        "the program starts one operation after the other, without an end",
                    );
                }
                continue;
            }
            let open: Vec<u32> = self
                .windows()
                .filter(|window| self.needs_frame(*window))
                .collect();
            if open.is_empty() && !self.has_fresh() {
                return Ok(frames + answers > 0);
            }
            frames += 1;
            if frames > FRAMES {
                return self.endless("the program needs one frame after the other, without an end");
            }
            if open.is_empty() {
                // Services can have a `mount` too.
                self.run_fresh();
            }
            for window in open {
                let time = self.window_time(window);
                let frame = self.make_frame(window, time);
                self.last_frame = time;
                let window = &mut self.windows[window as usize];
                (window.next, window.is_stale) = (frame.next, false);
            }
        }
    }

    fn endless<T>(&mut self, message: &str) -> Result<T, Trap> {
        let trap = Trap::new(Code::TurnEndless, message);
        self.stop(trap.clone());
        Err(trap)
    }

    fn needs_frame(&self, window: u32) -> bool {
        let state = &self.windows[window as usize];
        state.is_stale
            || state
                .next
                .is_some_and(|next| next <= self.window_time(window))
    }

    /// Lets the program run until it is idle, as it does after everything that a test does.
    pub(super) fn run_until_idle(&mut self) -> Result<(), Trap> {
        self.do_what_is_left().map(drop)
    }

    /// A test looks at the program, which first follows what the test has changed itself, such as the state of a service.
    pub(super) fn follow_test(&mut self) -> Result<(), Trap> {
        if self.is_in_turn || !self.is_unsettled() {
            return Ok(());
        }
        self.run_until_idle()
    }

    /// The time of the clock that a window of a test has.
    pub(super) fn window_time(&self, window: u32) -> f64 {
        self.window_clock(window)
            .map_or(self.time, |clock| self.time_of(Some(&clock)))
    }

    /// The `TestClock` that a window of a test goes by, once somebody needed it.
    fn window_clock(&self, window: u32) -> Option<Rc<Scope>> {
        let service = self.clock_service?;
        let top = self.windows[window as usize].top.as_ref()?;
        let provided = match top.level.service(service) {
            Some((provided, _)) => provided,
            None => service_in(&top.level.defaults().1.borrow(), service)?,
        };
        self.test_clock(provided.instance.get())
    }

    /// `render C(…) with { … } at (w, h)`: `values` has what the plan lists, in this order.
    pub(crate) fn render(
        &mut self,
        plan: &Render,
        values: Vec<Value>,
        scope: Option<&Rc<Scope>>,
    ) -> Result<Value, Trap> {
        self.leave_test()?;
        let mut values = values.into_iter();
        let props: Vec<_> = plan.props.iter().copied().zip(values.by_ref()).collect();
        let mut entries = Vec::new();
        for (service, made) in &plan.services {
            let provided = match made {
                Some((comp, cells)) => Provided::new(How::Values(
                    *comp,
                    cells.iter().copied().zip(values.by_ref()).collect(),
                )),
                None => given_service(values.next()),
            };
            entries.push(Entry::Service(*service, provided));
        }
        let (mut look, mut theme) = (self.look, None);
        for (context, value) in plan.contexts.iter().zip(values.by_ref()) {
            entries.push(self.context_entry(*context, value, &mut look, &mut theme));
        }
        let size = match (values.next(), values.next()) {
            (Some(width), Some(height)) => {
                Size::new(width.as_float() as f32, height.as_float() as f32)
            }
            _ => USUAL,
        };
        let around = scope.map_or(&self.root, |scope| &scope.level).clone();
        let level = if entries.is_empty() {
            around
        } else {
            Level::outermost(Some(around), entries)
        };
        let rendered = Rc::new(Rendered {
            comp: plan.comp,
            props,
            level,
            look,
            theme,
        });
        let window = self.new_rendered_window(size, &rendered);
        self.start_rendered(window, &rendered);
        self.run_until_idle()?;
        Ok(Value::Handle(Rc::new(Handle::TestView(window.into()))))
    }

    /// `view.restart()`: closes the program and opens it again. The new window is as large as the old one was.
    pub(crate) fn restart(&mut self, view: &Cell<u32>) -> Result<(), Trap> {
        self.run_until_idle()?;
        let old = &self.windows[view.get() as usize];
        let size = Size::new(old.around.width as f32, old.around.height as f32);
        let rendered = old.rendered.clone().expect("a test has rendered it");
        self.close_window(view.get());
        self.windows[view.get() as usize].heard = None;
        self.end_own_services(&rendered.level);
        self.stopped.clone().map_or(Ok(()), Err)?;
        view.set(self.new_rendered_window(size, &rendered));
        self.start_rendered(view.get(), &rendered);
        self.run_until_idle()
    }

    /// Removes the services that the program has for itself and that nothing on another screen uses, the last made first. What the test has given
    /// belongs to the test, and so do the clock and the random numbers.
    fn end_own_services(&mut self, level: &Rc<Level>) {
        let (_, defaults) = level.defaults();
        for service in self.services.clone().into_iter().rev() {
            let at = defaults.borrow().iter().position(|entry| match entry {
                Entry::Service(of, provided) => {
                    let is_it = provided.instance.get();
                    is_it.is_some_and(|instance| Rc::ptr_eq(instance, &service))
                        && self.stand_ins.iter().all(|(stand_in, _)| stand_in != of)
                }
                Entry::Context(..) => false,
            });
            let Some(at) = at else { continue };
            let is_used = !service.inst().users.living().is_empty();
            if self.stopped.is_none() && !is_used {
                defaults.borrow_mut().remove(at);
                self.end_service(&service);
            }
        }
    }

    fn new_rendered_window(&mut self, size: Size, rendered: &Rc<Rendered>) -> u32 {
        let window = self.new_window(size, rendered.look, rendered.theme);
        self.windows[window as usize].rendered = Some(rendered.clone());
        let resize = mosaic_scene::Input::Resize {
            size,
            scale: 1.0,
            insets: [0.0; 4],
        };
        self.with_host(window, |scene, host| scene.input(resize, host));
        window
    }

    fn start_rendered(&mut self, window: u32, rendered: &Rendered) {
        self.turn("the start", |rt| {
            let level = rendered.level.clone();
            rt.fill_window(window, rendered.comp, &rendered.props, level, true)
        });
    }

    /// Lets time pass on a `TestClock`, and runs everything that was waiting for it, in order.
    pub(crate) fn advance(&mut self, clock: &Rc<Scope>, by: f64) -> Result<(), Trap> {
        self.run_until_idle()?;
        let target = self.later(clock, by);
        self.go_on_until(clock, target)
    }

    /// Lets time pass on a `TestClock` in one step, as after a computer has slept. What was waiting goes on after it.
    pub(crate) fn skip(&mut self, clock: &Rc<Scope>, by: f64) -> Result<(), Trap> {
        self.run_until_idle()?;
        let target = self.later(clock, by);
        self.set_time(clock, target);
        self.go_on_until(clock, target)
    }

    fn later(&self, clock: &Rc<Scope>, by: f64) -> f64 {
        self.time_of(Some(clock)) + if by.is_nan() { 0.0 } else { by.max(0.0) }
    }

    fn go_on_until(&mut self, clock: &Rc<Scope>, target: f64) -> Result<(), Trap> {
        let mut moments = 0;
        loop {
            let now = self.time_of(Some(clock));
            let Some(next) = self.next_moment(clock).filter(|next| *next <= target) else {
                break;
            };
            moments = if next <= now { moments + 1 } else { 0 };
            if moments > MOMENTS {
                return self.endless("things that wait for no time come again and again");
            }
            self.set_time(clock, next.max(now));
            self.fire_timers(Some(clock));
            self.run_until_idle()?;
        }
        self.set_time(clock, target);
        self.run_until_idle()
    }

    fn set_time(&self, clock: &Rc<Scope>, time: f64) {
        clock.native(|own: &mut TestTime| own.now = Some(time));
    }

    /// When the next timer of a clock is due, or the next change in a window that goes by it.
    fn next_moment(&self, clock: &Rc<Scope>) -> Option<f64> {
        let timer = self.timers.first(Some(clock));
        let frames = self.windows().filter_map(|window| {
            let next = self.windows[window as usize].next?;
            let own = self.window_clock(window)?;
            Rc::ptr_eq(&own, clock).then_some(next)
        });
        frames.chain(timer).reduce(f64::min)
    }

    /// The service that tells the time, if the program has one.
    pub(super) fn find_clock(program: &mosaic_ir::Program) -> (Option<ServiceId>, Option<CompId>) {
        let service = program
            .services
            .iter_enumerated()
            .find(|(_, service)| service.name.as_str() == "clock");
        let stand_in = program
            .comps
            .iter_enumerated()
            .find(|(_, comp)| comp.name.as_str() == "TestClock" && comp.implements.is_some());
        (service.map(|(id, _)| id), stand_in.map(|(id, _)| id))
    }
}

fn given_service(value: Option<Value>) -> Rc<Provided> {
    let provided = Provided::new(How::Made);
    if let Some(Value::Service(instance)) = value {
        let _ = provided.instance.set(instance);
    }
    provided
}
