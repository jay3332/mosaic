//! Running a program at a pace that somebody else sets: for tools, which have neither a display nor a clock of their own.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::{BlockId, CellId, CellKind, CompId, CompKind, ServiceId, TokenId, TyId};
use mosaic_scene::{Called, Host, Line, Scene, Size};

use super::Runtime;
use crate::instance::{GIVEN, Scope};
use crate::platform::{Answer, OperationId, PadAxes, PadNews, Platform};
use crate::value::{List, Theme};
use crate::views::scopes_in;
use crate::{Code, Trap, Value};

/// Gives a better name to a view that is the outermost one of components.
type Namer<'a> = &'a mut dyn FnMut(&[CompId]) -> Option<Called>;

/// The time between two pictures of a display, in ms.
const PICTURE: f64 = 1000.0 / 60.0;

/// How often things may go on at one time.
const MOMENTS: u32 = 10_000;

/// The same for a program that somebody uses, which then goes on between the pictures.
const LIVE_MOMENTS: u32 = 10;

/// The two of `PadButton` that are also in `PadAxes::triggers`.
const TRIGGERS: [i32; 2] = [6, 7];

/// What a tool holds of a gamepad.
#[derive(Default)]
pub(super) struct PadHeld {
    /// Its number.
    pub pad: i32,
    /// One bit for each button.
    pub buttons: i32,
}

/// What there is where neither the program nor a window says anything else.
#[derive(Default)]
pub(crate) struct Usual {
    /// Of windows that open.
    pub size: Size,
    /// Of windows that open, in place of the themes of the app.
    pub theme: Option<Theme>,
    /// Values of tokens in all themes, in place of their own.
    pub tokens: Vec<(TokenId, Value)>,
    /// Motion takes no time.
    pub is_still: bool,
}

impl Runtime {
    /// Changes what is usual, before anything is shown.
    pub(crate) fn set_usual(&mut self, usual: Usual) {
        self.usual = usual;
    }

    /// Uses an implementation for a service wherever the program doesn't provide one.
    pub(crate) fn stand_in(&mut self, service: ServiceId, comp: CompId) {
        self.stand_ins.push((service, comp));
    }

    /// Lets the program go on until there is nothing more to do at this time. If somebody uses it, some of that may be left.
    pub(crate) fn settle_now(&mut self) -> Result<(), Trap> {
        self.enter();
        if self.has_test() {
            // Its windows go by the clock of the test.
            return self.run_until_idle();
        }
        let most = if self.is_live { LIVE_MOMENTS } else { MOMENTS };
        for _ in 0..most {
            let mut went_on = self.go_on_with_known();
            went_on |= self.go_on_with_work(None);
            while let Some((id, answer)) = self.platform.finished() {
                self.finished(id, answer);
                went_on = true;
            }
            if self.timers.first(None).is_some_and(|due| due <= self.time) {
                self.fire_timers(None);
                went_on = true;
            }
            let stale: Vec<u32> = self
                .windows()
                .filter(|window| self.windows[*window as usize].is_stale)
                .collect();
            for window in stale {
                self.picture_of(window);
                went_on = true;
            }
            if self.has_fresh() && self.windows().next().is_none() {
                went_on |= self.run_fresh();
            }
            if let Some(trap) = &self.stopped {
                return Err(trap.clone());
            }
            if !went_on {
                return Ok(());
            }
        }
        if self.is_live {
            return Ok(());
        }
        let trap = self.endless("the program goes on and on without any time passing");
        self.stop(trap.clone());
        Err(trap)
    }

    fn picture_of(&mut self, window: u32) {
        let next = self.frame(window, self.time).next;
        self.windows[window as usize].next = next;
    }

    /// When something happens without a cause from outside. Nothing if the program waits for one.
    pub(crate) fn next_moment_at(&self) -> Option<f64> {
        let soon = self.time + PICTURE;
        let frames = self
            .windows()
            .filter_map(|window| self.windows[window as usize].next)
            .map(|next| if next <= self.time { soon } else { next });
        frames.chain(self.next_code_at()).reduce(f64::min)
    }

    /// When a task goes on that waits for some time to pass or for the next frame.
    pub(crate) fn next_code_at(&self) -> Option<f64> {
        let waiters = (!self.frame_waiters.is_empty()).then_some(self.time + PICTURE);
        let times = waiters.into_iter().chain(self.timers.first(None));
        times.reduce(f64::min)
    }

    /// Lets time pass, in ms. What is due meanwhile happens at its time.
    pub(crate) fn pass(&mut self, by: f64) -> Result<(), Trap> {
        let target = self.time + if by.is_nan() { 0.0 } else { by.max(0.0) };
        self.settle_now()?;
        // What is left of this time comes after it.
        let is_due = |now: f64, next: f64| now < next && next <= target;
        while let Some(next) = self
            .next_moment_at()
            .filter(|next| is_due(self.time, *next))
        {
            self.go_to(next)?;
        }
        if self.time < target {
            self.go_to(target)?;
        }
        Ok(())
    }

    fn go_to(&mut self, time: f64) -> Result<(), Trap> {
        self.pass_time(time);
        let waits = !self.frame_waiters.is_empty();
        for window in &mut self.windows {
            let is_due = window.next.is_some_and(|next| next <= time);
            window.is_stale |= window.top.is_some() && (is_due || waits);
        }
        self.settle_now()
    }

    /// The time, in ms.
    pub(crate) fn time_now(&self) -> f64 {
        self.time
    }

    /// Changes a property of what a window shows, as a component around it would.
    pub(crate) fn give_property(
        &mut self,
        window: u32,
        name: &str,
        value: Value,
    ) -> Result<(), Trap> {
        let Some(top) = self.windows[window as usize].top.clone() else {
            return Err(Trap::new(Code::TestGone, "the window is closed"));
        };
        let Some(prop) = self.property_of(top.plan.comp, name) else {
            return Err(Trap::new(
                Code::TestNotFound,
                self.no_property(top.plan.comp, name),
            ));
        };
        self.turn("a new value of a property", |rt| {
            let index = rt.place_of(&top, prop) as u16;
            if rt.replace(&top, index, value) {
                top.cells[index as usize].seen.set(GIVEN);
                rt.now.changed(&top, index);
            }
            Ok(())
        });
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// Presses a button of a gamepad and lets it go, as [`hold_pad`](Self::hold_pad) and [`release_pad`](Self::release_pad).
    pub(crate) fn press_pad(&mut self, button: i32) -> Result<(), Trap> {
        self.hold_pad(button)?;
        self.release_pad(button)
    }

    /// Presses a button of a gamepad that stays down. If there is none, one is connected before. The number is that of the case of `PadButton`.
    pub(crate) fn hold_pad(&mut self, button: i32) -> Result<(), Trap> {
        if self.waits_for_pad().is_none() {
            return Err(Trap::new(
                Code::TestNotFound,
                "nothing here listens to a gamepad: what is shown doesn't use `gamepad`, or another service takes its place"
                    .to_owned(),
            ));
        }
        if self.pad_held.buttons >> button & 1 == 1 {
            return Ok(());
        }
        if self.pads.is_empty() {
            self.tell_pad(PadNews::Came {
                pad: 1,
                kind: 0,
                name: "Xbox Wireless Controller".to_owned(),
                can_rumble: false,
            })?;
        }
        if self.pad_held.buttons == 0 {
            self.pad_held.pad = self.pads.first().copied().unwrap_or(1);
        }
        self.pad_held.buttons |= 1 << button;
        self.tell_pad(PadNews::Down(self.pad_held.pad, button))
    }

    /// Lets go of a button that [`hold_pad`](Self::hold_pad) holds.
    pub(crate) fn release_pad(&mut self, button: i32) -> Result<(), Trap> {
        if self.pad_held.buttons >> button & 1 == 0 {
            return Ok(());
        }
        self.pad_held.buttons &= !(1 << button);
        self.tell_pad(PadNews::Up(self.pad_held.pad, button))
    }

    /// Says something about a gamepad to whoever listens. The button before may have closed that.
    fn tell_pad(&mut self, news: PadNews) -> Result<(), Trap> {
        let Some(id) = self.waits_for_pad() else {
            return Ok(());
        };
        self.platform.cancel(id);
        self.finished(id, Answer::Pad(news));
        self.settle_now()
    }

    /// How a gamepad is held, by its person and by [`hold_pad`](Self::hold_pad).
    pub(crate) fn pad_axes(&mut self, pad: i32) -> PadAxes {
        let mut axes = self.platform.pad_axes(pad);
        if pad == self.pad_held.pad {
            let buttons = self.pad_held.buttons;
            axes.held |= buttons;
            for (trigger, button) in axes.triggers.iter_mut().zip(TRIGGERS) {
                if buttons >> button & 1 == 1 {
                    *trigger = 1.0;
                }
            }
        }
        axes
    }

    fn waits_for_pad(&self) -> Option<OperationId> {
        let mut operations = self.operations.iter();
        let (id, _) = operations.find(|(_, operation)| operation.hears_pads)?;
        Some(OperationId(*id))
    }

    /// A person goes back with the button or the gesture of a phone. False if there is nowhere to go, or the program can't go on.
    pub fn step_back(&mut self) -> bool {
        self.enter();
        self.go_back().is_ok()
    }

    /// Leaves the current place of the `router`, as the button of a phone or a browser does it.
    pub(crate) fn go_back(&mut self) -> Result<(), Trap> {
        let nowhere = |why: &str| {
            Err(Trap::new(
                Code::TestNotFound,
                format!("there is no place to go back to: {why}"),
            ))
        };
        let program = self.program.clone();
        let Some((router, _)) = program.library_service("router") else {
            return nowhere("the program doesn't use `router`");
        };
        // A program that never goes back doesn't have the function `back`.
        let router = self.service_for(None, router)?;
        let history = program.comps[router.plan.comp].member(Symbol::new("history"));
        let Some(history) = history else {
            return nowhere("the program has a `router` of its own");
        };
        let Value::List(places) = self.property(&router, "history") else {
            return nowhere("the program has a `router` of its own");
        };
        if places.len() < 2 {
            return nowhere("this is the first one");
        }
        let before: List = places.iter().take(places.len() - 1).collect();
        if self.call_from_outside(FromOutside::Visit, 0, &mut [Value::List(before.clone())]) {
            return self.stopped.clone().map_or(Ok(()), Err);
        }
        self.turn("going back", |rt| {
            let index = rt.place_of(&router, history) as u16;
            rt.now.write(&router, index, Value::List(before));
            Ok(())
        });
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// Where the `router` of the library is: `/message/1`. Nothing if the program doesn't use it.
    pub(crate) fn place(&self) -> Option<String> {
        let program = &self.program;
        let (router, _) = program.library_service("router")?;
        let is_router = |scope: &&Rc<Scope>| {
            let implements = program.comps[scope.plan.comp].implements.as_ref();
            implements.is_some_and(|implements| implements.service == router)
        };
        let router = self.services.iter().find(is_router)?;
        // One that the program has written itself may not have it.
        program.comps[router.plan.comp].member(Symbol::new("history"))?;
        let Value::List(places) = self.property(router, "history") else {
            return None;
        };
        match places.iter().next_back()? {
            Value::Str(place) => Some(place.to_string()),
            _ => None,
        }
    }

    /// Where a state is, by the path of its instance and its name, and what type it has.
    pub(crate) fn state_at(&self, path: &str, name: &str) -> Option<(Rc<Scope>, u16, TyId)> {
        let mut work = self.tops();
        while let Some(scope) = work.pop() {
            if scope.gone.get() {
                continue;
            }
            if scope.inst.is_none() || self.path_of(&scope) != path {
                work.extend(scopes_in(&scope));
                continue;
            }
            let comp = scope.plan.comp;
            let mut cells = self.program.comps[comp].cells.iter_enumerated();
            let (id, cell) = cells.find(|(id, cell)| {
                let block = self.facts.places[comp][*id].block;
                let is_in_block = block.is_some_and(|block| block != BlockId(0));
                let is_state = matches!(cell.kind, CellKind::State(_));
                is_state && !is_in_block && cell.name.as_str() == name
            })?;
            let index = self.place_of(&scope, id) as u16;
            return Some((scope, index, cell.ty));
        }
        None
    }

    /// Gives a state another value, as the code of the program would.
    pub(crate) fn write_state(
        &mut self,
        scope: &Rc<Scope>,
        index: u16,
        value: Value,
    ) -> Result<(), Trap> {
        self.turn("a new value of a state", |rt| {
            rt.now.write(scope, index, value);
            Ok(())
        });
        self.stopped.clone().map_or(Ok(()), Err)
    }

    /// The cell of a property with this name.
    pub(crate) fn property_of(&self, comp: CompId, name: &str) -> Option<CellId> {
        let comp = &self.program.comps[comp];
        let mut props = comp.props.iter().map(|prop| prop.cell);
        props.find(|cell| comp.cells[*cell].name.as_str() == name)
    }

    /// The value of a property of the component that a window shows, unless it is a default that nobody has needed yet.
    pub(crate) fn property_value(&self, window: u32, prop: CellId) -> Option<Value> {
        let top = self.windows.get(window as usize)?.top.as_ref()?;
        let cell = top.cells.get(self.place_of(top, prop))?;
        let value = cell.value.borrow().clone();
        (!matches!(value, Value::Void)).then_some(value)
    }

    /// Says which properties a component has instead of one that it doesn't have.
    pub(crate) fn no_property(&self, comp: CompId, name: &str) -> String {
        let comp = &self.program.comps[comp];
        let names: Vec<_> = comp
            .props
            .iter()
            .map(|prop| format!("`{}`", comp.cells[prop.cell].name))
            .collect();
        match names.is_empty() {
            true => format!("`{}` has no property `{name}`, and no other", comp.name),
            false => format!(
                "`{}` has no property `{name}`. It has {}",
                comp.name,
                names.join(", ")
            ),
        }
    }

    /// The component that a window shows.
    pub(crate) fn shown(&self, window: u32) -> Option<CompId> {
        let window = self.windows.get(window as usize)?;
        Some(window.top.as_ref()?.plan.comp)
    }

    /// The scene of a window, to look at.
    pub(crate) fn scene_ref(&self, window: u32) -> Option<&Scene> {
        self.windows
            .get(window as usize)
            .map(|window| &window.scene)
    }

    /// Lends the scene of a window to something that gives it input.
    pub(crate) fn lend(&mut self, window: u32, f: &mut dyn FnMut(&mut Scene, &mut dyn Host)) {
        self.enter();
        self.with_host(window, |scene, host| f(scene, host));
    }

    /// The number after those of all timers and operations. A runtime that goes on with the same platform counts on from there, so that
    /// late answers aren't taken for others.
    pub(crate) fn numbers(&self) -> u64 {
        self.numbers
    }

    /// See [`numbers`](Self::numbers).
    pub(crate) fn count_from(&mut self, number: u64) {
        self.numbers = number;
    }

    /// Takes the platform out, for another runtime that goes on in place of this one.
    pub(crate) fn take_platform(&mut self) -> Box<dyn Platform> {
        for id in std::mem::take(&mut self.operations).into_keys() {
            self.platform.cancel(crate::platform::OperationId(id));
        }
        // When the program goes back, no `defer` of the tasks from before comes to this, and the other runtime begins with the same numbers.
        for line in std::mem::take(&mut self.http_lines.open) {
            self.platform.close_http(line);
        }
        for line in std::mem::take(&mut self.sockets) {
            self.platform.close_socket(line);
        }
        std::mem::replace(
            &mut self.platform,
            Box::new(crate::platform::Nowhere::default()),
        )
    }

    /// The components whose outermost view this is, from the outermost to the innermost.
    fn components_at(&self, window: u32, node: mosaic_scene::NodeId) -> Vec<CompId> {
        let Some(view) = self.view_of(window, node) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for root in view.root.iter().flat_map(|root| root.chain()) {
            let instance = root.instance.borrow().upgrade();
            found.extend(instance.map(|scope| scope.plan.comp));
        }
        found.reverse();
        found
    }

    /// Where a view is in the source: the call of the component whose root view it is, if there is one. For a root view of several
    /// components, that is the outermost.
    pub(crate) fn span_of(
        &self,
        window: u32,
        node: mosaic_scene::NodeId,
    ) -> Option<mosaic_base::Span> {
        self.spans_of(window, node).pop()
    }

    /// All of these places, from the view itself to the outermost call.
    pub(crate) fn spans_of(
        &self,
        window: u32,
        node: mosaic_scene::NodeId,
    ) -> Vec<mosaic_base::Span> {
        let Some(view) = self.view_of(window, node) else {
            return Vec::new();
        };
        let calls = view.root.iter().flat_map(|root| root.chain());
        let calls = calls.filter_map(|root| Some(root.usage.as_ref()?.span));
        let itself = view.plan.as_ref().map(|plan| plan.span);
        itself.into_iter().chain(calls).collect()
    }

    /// Where the component is called that a view is written in, and those around these calls, the innermost first.
    pub(crate) fn users_of(
        &self,
        window: u32,
        node: mosaic_scene::NodeId,
    ) -> Vec<mosaic_base::Span> {
        let view = self.view_of(window, node);
        view.map_or(Vec::new(), |view| view.scope.calls())
    }

    /// The calls whose outermost view a node is, the innermost first, and the view itself: what is called, and where.
    pub fn calls_of(
        &self,
        window: u32,
        node: mosaic_scene::NodeId,
    ) -> (Vec<(CompId, mosaic_base::Span)>, Option<mosaic_base::Span>) {
        let Some(view) = self.view_of(window, node) else {
            return Default::default();
        };
        let calls = view.root.iter().flat_map(|root| root.chain());
        let calls = calls.filter_map(|root| root.usage.as_ref());
        let calls = calls.map(|usage| (usage.comp, usage.span)).collect();
        (calls, view.plan.as_ref().map(|plan| plan.span))
    }

    /// The value of a cell of the component in which a view, or a call whose outermost view it is, is written. For tools: what is selected in a
    /// password is hidden.
    pub fn cell_for(
        &mut self,
        window: u32,
        node: mosaic_scene::NodeId,
        comp: CompId,
        cell: mosaic_ir::CellId,
    ) -> Option<Value> {
        let view = self.view_of(window, node)?;
        let calls = view.root.iter().flat_map(|root| root.chain());
        let mut scopes = calls.filter_map(|root| root.site.as_ref());
        let is_it = |scope: &&std::rc::Rc<crate::instance::Scope>| scope.plan.comp == comp;
        let scope = Some(&view.scope).filter(is_it);
        let scope = scope.or_else(|| scopes.find(is_it))?;
        let value = self.read_cell(scope, cell).ok()?;
        Some(self.told(scope, cell, &value))
    }

    /// The value of code that belongs to nothing in the program, such as the lists of an `explore` block.
    pub(crate) fn evaluate_code(&mut self, code: &mosaic_ir::Code) -> Result<Value, Trap> {
        self.enter();
        self.run_expr(None, &code.locals, &code.expr)
    }

    /// What is on the screen as text: see [`Scene::dump`]. Components have their names.
    pub fn tree_of(&self, window: u32) -> String {
        let lines = self.lines_of(window, &mut |comps| {
            let names = comps
                .iter()
                .map(|comp| self.program.comps[*comp].name.as_str());
            let names: Vec<_> = names.collect();
            (!names.is_empty()).then(|| Called {
                name: mosaic_scene::Str::new(&names.join(" ")),
                closed: false,
            })
        });
        lines.iter().map(|line| format!("{line}\n")).collect()
    }

    /// The same as values: see [`Scene::dump_lines`]. `name` gets the components whose outermost view something is, from the
    /// outermost to the innermost.
    pub(crate) fn lines_of(&self, window: u32, name: Namer<'_>) -> Vec<Line> {
        let Some(scene) = self.scene_ref(window) else {
            return Vec::new();
        };
        scene.dump_lines(scene.root(), &mut |node| {
            let comps = self.components_at(window, node);
            if comps.is_empty() { None } else { name(&comps) }
        })
    }

    /// The same with everything where it comes to rest, and without what is on its way out: what a window says as soon as nothing moves.
    pub(crate) fn lines_at_rest(&mut self, window: u32, name: Namer<'_>) -> Vec<Line> {
        // While the scene is lent, nobody can ask which component a view belongs to.
        let mut names = HashMap::new();
        if let Some(scene) = self.scene_ref(window) {
            let mut work = vec![scene.root()];
            while let Some(node) = work.pop() {
                let comps = self.components_at(window, node);
                let called = (!comps.is_empty()).then(|| name(&comps)).flatten();
                names.extend(called.map(|called| (node, called)));
                work.extend(scene.children(node));
            }
        }
        let mut lines = self.at_rest(window, |scene| {
            scene.dump_lines(scene.root(), &mut |node| names.remove(&node))
        });
        lines.retain(|line| !line.states.contains(&"leaving"));
        lines
    }

    /// Calls `look` with the scene of a window while everything in it is where it comes to rest: see [`Scene::at_rest`].
    pub(crate) fn at_rest<R>(&mut self, window: u32, look: impl FnOnce(&mut Scene) -> R) -> R {
        self.enter();
        let is_stale = self.windows[window as usize].is_stale;
        let result = self.with_host(window, |scene, host| scene.at_rest(host, look));
        self.windows[window as usize].is_stale = is_stale;
        result
    }

    /// Whether a component has views, so that it can be shown.
    pub(crate) fn is_view(program: &mosaic_ir::Program, comp: CompId) -> bool {
        matches!(program.comps[comp].kind, CompKind::View)
    }
}
