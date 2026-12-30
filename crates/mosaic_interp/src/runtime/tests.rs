//! Running tests: what they render, their clock, and going on until nothing is left to do.

use std::cell::Cell;
use std::rc::Rc;

use mosaic_abi::EventId;
use mosaic_ir::{CellId, CompId, FuncId, ServiceId};
use mosaic_scene::{Scene, Size};

use super::remove::own_nodes;
use super::time::{TEST_FRAME, TestTime};
use super::windows::Look;
use super::{Runtime, turns::ROUNDS};
use crate::code::Render;
use crate::instance::{ContextCell, Entry, How, Level, Provided, Scope, service_in};
use crate::value::{Handle, Theme};
use crate::views::scopes_in;
use crate::{Code, Trap, Value};

/// How many frames in a row a test may need, and how often things may go on at one time of its clock.
const FRAMES: u32 = ROUNDS;
const MOMENTS: u32 = 10_000;
const ONE_AFTER_THE_OTHER: &str =
    "the program starts one operation after the other, without an end";

/// How long `settle` waits, in ms.
const SETTLES: f64 = 10_000.0;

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
    is_still: bool,
}

impl Runtime {
    /// Runs one of the tests of the program, which needs a new runtime for each. The platform should be one like
    /// [`Memory`](crate::platform::Memory), which has nothing outside.
    ///
    /// # Errors
    /// With the reason why the test failed.
    pub fn run_test(&mut self, test: usize) -> Result<(), Trap> {
        self.run_test_until_end(test);
        self.end();
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// The same without the end: what the test has rendered stays, as its last line has left it.
    pub(crate) fn run_test_until_end(&mut self, test: usize) {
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
        // The test lets them arrive, when nothing else is left.
        self.hold_works();
        let test = &program.tests[test];
        let done = self
            .provide_around(test)
            .and_then(|()| self.run_body(test.func))
            // What its last lines have changed is followed as well.
            .and_then(|()| self.leave_test())
            .map_err(|trap| trap.at(test.span));
        if let Err(trap) = done {
            self.stop(trap);
        }
    }

    /// What the test has written with `cli`, if it has a `TestCli`: the output, and what `complain` has written.
    pub(crate) fn written(&self) -> [String; 2] {
        let is_cli = |scope: &&Rc<Scope>| {
            self.program.comps[scope.plan.comp].name.as_str() == "TestCli" && scope.inst.is_some()
        };
        let Some(cli) = self.services.iter().find(is_cli) else {
            return Default::default();
        };
        let cells = &self.program.comps[cli.plan.comp].cells;
        ["written", "complaints"].map(|name| {
            let cell = cells
                .iter_enumerated()
                .find(|(_, cell)| cell.name.as_str() == name);
            let value =
                cell.map(|(id, _)| cli.cells[self.place_of(cli, id)].value.borrow().clone());
            match value {
                Some(Value::Str(text)) => text.as_str().to_owned(),
                _ => String::new(),
            }
        })
    }

    /// Whether this runtime runs a test.
    pub(crate) fn has_test(&self) -> bool {
        self.is_test
    }

    /// Whether something of the program runs when a test ends, which can fail then too: what `defer` has kept, tasks that are under way,
    /// and views that listen to `disappear`.
    pub(crate) fn has_last_words(&self) -> bool {
        let mut work = self.tops();
        while let Some(scope) = work.pop() {
            let is_busy = scope.inst.as_ref().is_some_and(|inst| {
                !inst.tasks.borrow().is_empty() || !inst.mounted.borrow().is_empty()
            });
            let mut nodes = Vec::new();
            let items = scope.contents.borrow();
            items.iter().for_each(|item| own_nodes(item, &mut nodes));
            if is_busy || nodes.iter().any(|node| node.listens(EventId::Disappear)) {
                return true;
            }
            work.extend(scopes_in(&scope));
        }
        !self.loose.is_empty()
    }

    /// Ends the test with a failure that came after its last line.
    pub(crate) fn fail_test(&mut self, trap: Trap) {
        self.stop(trap);
    }

    /// What the person prefers, but for what the test has said itself about a window: `with { dark: true }`.
    pub(super) fn look_in(&self, window: u32, look: Look) -> Look {
        let top = self.windows[window as usize].top.as_ref();
        let Some(top) = top.filter(|_| self.is_test) else {
            return look;
        };
        let given = |name: &str| {
            let mut contexts = self.program.contexts.iter_enumerated();
            let (context, _) = contexts.find(|(_, context)| context.name.as_str() == name)?;
            let cell = top.level.context(context)?;
            let value = cell.value.borrow().clone();
            Some(value)
        };
        let is_on = |name, usual| match given(name) {
            Some(Value::Bool(is_on)) => is_on,
            _ => usual,
        };
        Look {
            dark: is_on("dark", look.dark),
            reduced_motion: is_on("reduced_motion", look.reduced_motion),
            can_hover: is_on("can_hover", look.can_hover),
            text_size: look.text_size,
            high_contrast: look.high_contrast,
            rtl: match given("direction") {
                Some(Value::Enum(direction, _)) => Some(direction == 1),
                _ => look.rtl,
            },
        }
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
        let mut is_still = self.usual.is_still;
        for (context, code) in &test.contexts {
            let value = self.run_expr(None, &code.locals, &code.expr)?;
            entries.push(self.context_entry(*context, value, &mut look, &mut theme, &mut is_still));
        }
        (self.look, self.usual.theme) = (look, theme);
        self.usual.is_still = is_still;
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
        is_still: &mut bool,
    ) -> Entry {
        match (
            self.program.contexts[context].setting().unwrap_or(""),
            &value,
        ) {
            ("dark", Value::Bool(dark)) => look.dark = *dark,
            ("reduced_motion", Value::Bool(reduced)) => look.reduced_motion = *reduced,
            ("can_hover", Value::Bool(can)) => look.can_hover = *can,
            ("direction", Value::Enum(direction, _)) => look.rtl = Some(*direction == 1),
            ("theme", Value::Theme(given)) => *theme = Some(*given),
            ("motion", Value::Bool(motion)) => *is_still = !motion,
            _ => {}
        }
        let cell = ContextCell {
            value: value.into(),
            ..ContextCell::default()
        };
        Entry::Context(context, Rc::new(cell))
    }

    fn run_body(&mut self, func: FuncId) -> Result<(), Trap> {
        let program = self.program.clone();
        let of = &program.funcs[func];
        self.is_body = of.is_async;
        let mut stand_ins = Vec::with_capacity(of.params as usize);
        for param in of.locals.iter().take(of.params as usize) {
            if let mosaic_ir::Ty::Service(service, _) = *program.types.get(param.ty) {
                stand_ins.push(Value::Service(self.service_for(None, service)?));
            }
        }
        let Some(task) = self.call_func(func, None, &mut stand_ins)? else {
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
                None => self.do_what_is_left()? || self.let_test_go()?,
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

    /// Whether the code of a test has changed something that the program follows. What somebody waits for with `until` may be shown nowhere.
    fn has_news(&mut self) -> Result<bool, Trap> {
        if self.is_unsettled() {
            return Ok(true);
        }
        // As in the turn that would follow, where looking at a view changes nothing.
        let before = std::mem::replace(&mut self.is_in_turn, true);
        let may_go = self.may_let_one_go();
        self.is_in_turn = before;
        may_go
    }

    /// The code of a test is about to do something with the program, which first follows what that code has changed.
    pub(super) fn leave_test(&mut self) -> Result<(), Trap> {
        if self.is_in_turn {
            return Err(Trap::new(
                Code::Unsupported,
                "this can only be called by the code of a test itself",
            ));
        }
        if self.has_news()? {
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
                    return self.stop_endless(ONE_AFTER_THE_OTHER);
                }
                continue;
            }
            let open: Vec<u32> = self
                .windows()
                .filter(|window| self.needs_frame(*window))
                .collect();
            if open.is_empty() && !self.has_fresh() {
                // Works in the background arrive after everything else that is known at once, also `mount`.
                if self.go_on_with_work(None) {
                    answers += 1;
                    frames = 0;
                    if answers > MOMENTS {
                        return self.stop_endless(ONE_AFTER_THE_OTHER);
                    }
                    continue;
                }
                return Ok(frames + answers > 0);
            }
            frames += 1;
            if frames > FRAMES {
                return self
                    .stop_endless("the program needs one frame after the other, without an end");
            }
            if open.is_empty() {
                // Services can have a `mount` too.
                self.run_fresh();
            }
            for window in open {
                let time = self.window_time(window);
                let mut next = self.make_frame(window, time).next;
                self.last_frame = time;
                let state = &self.windows[window as usize];
                if state.is_moving || state.scene.scrolls_at_edge() {
                    next = self.with_host(window, |scene, host| scene.next_besides_motion(&*host));
                }
                let window = &mut self.windows[window as usize];
                (window.next, window.is_stale) = (next, false);
            }
        }
    }

    fn stop_endless<T>(&mut self, message: &str) -> Result<T, Trap> {
        let trap = self.endless(message);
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
    pub(crate) fn follow_test(&mut self) -> Result<(), Trap> {
        if self.is_in_turn || !self.has_news()? {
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

    /// The same, made now if nobody needed it yet. Nothing if the window has a clock that a test can't move.
    fn clock_of(&mut self, window: u32) -> Result<Option<Rc<Scope>>, Trap> {
        let top = self.windows[window as usize].top.clone();
        let (Some(service), Some(top)) = (self.clock_service, top) else {
            return Ok(None);
        };
        let clock = self.service_for(Some(&top), service)?;
        Ok(self.test_clock(Some(&clock)))
    }

    /// Looks at the window of a test with everything where it is without motion.
    pub(crate) fn look_at_rest<R>(
        &mut self,
        window: u32,
        look: impl FnOnce(&Scene) -> R,
    ) -> Result<R, Trap> {
        self.scene(window)?;
        if !self.windows[window as usize].is_moving {
            return Ok(look(self.scene_of(window)));
        }
        let result = self.at_rest(window, |scene| look(scene));
        self.stopped.clone().map_or(Ok(result), Err)
    }

    /// Lets time pass for a window of a test, in ms.
    pub(crate) fn pass_in(&mut self, window: u32, by: f64) -> Result<(), Trap> {
        self.leave_test()?;
        match self.clock_of(window)? {
            Some(clock) => self.advance(&clock, by),
            None => Err(Trap::new(
                Code::TestWaits,
                "no time can pass: the clock of this view isn't a `TestClock`",
            )),
        }
    }

    /// The same if the program asks for no clock, so that only motion takes time.
    pub(crate) fn pass_without_clock(&mut self, window: u32, by: f64) -> Result<(), Trap> {
        self.pass(by)?;
        self.need_frames(&[window]);
        self.run_until_idle()
    }

    /// Whether something in the program asks for a clock.
    pub(crate) fn has_clock(&self) -> bool {
        self.clock_service.is_some()
    }

    /// From now on, motion in a window takes time, also if a test has rendered it without.
    pub(crate) fn let_move(&mut self, window: u32) {
        self.scene_of(window).set_still(false);
        self.windows[window as usize].is_moving = true;
        if self.has_test() {
            // Without a clock it goes by the time of the runtime.
            let _ = self.clock_of(window);
        }
    }

    /// Lets time pass until nothing moves in a window of a test but what repeats forever.
    pub(crate) fn settle_window(&mut self, window: u32) -> Result<(), Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        let mut left = SETTLES;
        while self.scene_of(window).is_moving() {
            if left <= 0.0 {
                let scene = self.scene_of(window);
                let views: Vec<_> = scene.moving_views().collect();
                let mut names: Vec<_> = (views.iter())
                    .map(|view| crate::testing::name(scene, *view))
                    .collect();
                names.sort_unstable();
                names.dedup();
                let message = format!(
                    "after {}s, something still moves: {}",
                    SETTLES / 1000.0,
                    names.join(", ")
                );
                return Err(Trap::new(Code::TestWaits, message));
            }
            self.pass_in(window, TEST_FRAME)?;
            left -= TEST_FRAME;
        }
        Ok(())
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
        let mut is_still = self.usual.is_still;
        for (context, value) in plan.contexts.iter().zip(values.by_ref()) {
            entries.push(self.context_entry(*context, value, &mut look, &mut theme, &mut is_still));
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
            is_still,
        });
        let window = self.show_window(&rendered, size)?;
        Ok(Value::Handle(Rc::new(Handle::TestView(window.into()))))
    }

    /// `view.restart()`: closes the program and opens it again. The new window is as large as the old one was.
    pub(crate) fn restart(&mut self, view: &Cell<u32>) -> Result<(), Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        let old = &self.windows[view.get() as usize];
        let size = Size::new(old.around.width as f32, old.around.height as f32);
        let rendered = old.rendered.clone().expect("a test has rendered it");
        self.close_window(view.get());
        self.windows[view.get() as usize].heard = None;
        self.end_own_services(&rendered.level);
        self.stopped.clone().map_or(Ok(()), Err)?;
        view.set(self.show_window(&rendered, size)?);
        Ok(())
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
                self.turn("the end of a service", |rt| rt.end_service(&service));
            }
        }
    }

    /// Opens a window with what a test has rendered, and gives its number.
    fn show_window(&mut self, rendered: &Rc<Rendered>, size: Size) -> Result<u32, Trap> {
        let window = self.new_window(size, rendered.look, rendered.theme);
        self.scene_of(window).set_still(rendered.is_still);
        let state = &mut self.windows[window as usize];
        state.is_moving = !rendered.is_still;
        state.rendered = Some(rendered.clone());
        let resize = mosaic_scene::Input::Resize {
            size,
            scale: 1.0,
            insets: [0.0; 4],
        };
        self.with_host(window, |scene, host| scene.input(resize, host));
        self.turn("the start", |rt| {
            let level = rendered.level.clone();
            rt.fill_window(window, rendered.comp, &rendered.props, level, true)
        });
        if !rendered.is_still && self.stopped.is_none() {
            // Its time has to be known from the first frame on.
            self.clock_of(window)?;
        }
        self.run_until_idle()?;
        Ok(window)
    }

    /// Lets time pass on a `TestClock`, and runs everything that was waiting for it, in order.
    pub(crate) fn advance(&mut self, clock: &Rc<Scope>, by: f64) -> Result<(), Trap> {
        self.run_until_idle()?;
        let start = self.time_of(Some(clock));
        let target = start + if by.is_nan() { 0.0 } else { by.max(0.0) };
        let mut moments = 0;
        loop {
            let now = self.time_of(Some(clock));
            let moving = self.moving_by(clock, |scene| scene.is_moving());
            let picture = (!moving.is_empty()).then(|| {
                let at = start + (((now - start) / TEST_FRAME).floor() + 1.0) * TEST_FRAME;
                if at > now { at } else { at + TEST_FRAME }
            });
            let next = self.next_moment(clock).into_iter().chain(picture);
            let Some(next) = next.reduce(f64::min).filter(|next| *next <= target) else {
                break;
            };
            if picture == Some(next) {
                self.need_frames(&moving);
            }
            moments = if next <= now { moments + 1 } else { 0 };
            if moments > MOMENTS {
                return self.stop_endless("things that wait for no time come again and again");
            }
            self.set_time(clock, next.max(now));
            self.fire_timers(Some(clock));
            self.run_until_idle()?;
        }
        self.set_time(clock, target);
        // What repeats has no frames on the way: where it is follows from the time alone.
        let moving = self.moving_by(clock, |_| true);
        self.need_frames(&moving);
        self.run_until_idle()
    }

    /// Lets time pass on a `TestClock` in one step, as after a computer has slept. What was waiting goes on after it.
    pub(crate) fn skip(&mut self, clock: &Rc<Scope>, by: f64) -> Result<(), Trap> {
        self.run_until_idle()?;
        self.set_time(clock, self.time_of(Some(clock)) + by.max(0.0));
        self.advance(clock, 0.0)
    }

    /// The windows that go by a clock, have motion that takes time, and are what `is_wanted` says.
    fn moving_by(&self, clock: &Rc<Scope>, is_wanted: impl Fn(&Scene) -> bool) -> Vec<u32> {
        let moving = self.windows().filter(|window| {
            let state = &self.windows[*window as usize];
            (state.is_moving || state.scene.scrolls_at_edge()) && is_wanted(&state.scene)
        });
        moving
            .filter(|window| {
                let own = self.window_clock(*window);
                own.is_some_and(|own| Rc::ptr_eq(&own, clock))
            })
            .collect()
    }

    fn need_frames(&mut self, windows: &[u32]) {
        for window in windows {
            self.windows[*window as usize].is_stale = true;
        }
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

    /// In how many ms something happens by itself in a window of a test.
    pub(crate) fn next_moment_in(&mut self, window: u32) -> Option<f64> {
        let clock = self.clock_of(window).ok()??;
        let next = self.next_moment(&clock)?;
        Some(next - self.time_of(Some(&clock)))
    }

    /// The service that tells the time, if the program has one.
    pub(super) fn find_clock(program: &mosaic_ir::Program) -> (Option<ServiceId>, Option<CompId>) {
        let service = program.library_service("clock");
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
