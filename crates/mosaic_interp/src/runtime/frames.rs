//! Frames: what the scene asks of the program while it lays out and draws.

use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, Tap};
use mosaic_ir::outside::FromOutside;
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Frame, Host, ImageRef, Input, Items, NodeId, Scene, Size,
};

use super::Runtime;
use super::turns::ROUNDS;
use crate::context::Outside;
use crate::instance::{Flags, Scope};
use crate::platform::enlarged;
use crate::task::Pending;
use crate::value::{ChildHandle, Handle, Image};
use crate::views::{Item, NodeView, Shown};
use crate::{Code, Trap, Value};

/// Something that is on the screen for the first time.
pub(super) enum Fresh {
    /// It has `mount`s.
    Instance(Rc<Scope>),
    /// It wants to know that it appears.
    Node(Rc<NodeView>),
}

/// Finds what is new in an instance or block, in the order of the tree.
pub(super) fn find_fresh(scope: &Rc<Scope>, found: &mut Vec<Fresh>) {
    let wanted = Flags::FRESH.and(Flags::FRESH_IN);
    if scope.gone.get() || !scope.flags.get().has(wanted) {
        return;
    }
    scope.clear(wanted);
    if scope
        .inst
        .as_ref()
        .is_some_and(|inst| inst.is_fresh.replace(false))
    {
        found.push(Fresh::Instance(scope.clone()));
    }
    scope
        .contents
        .borrow()
        .iter()
        .for_each(|item| fresh_in(item, found));
}

fn fresh_in(item: &Item, found: &mut Vec<Fresh>) {
    let (Item::Node(node) | Item::StandIn(node) | Item::Slot(Shown::Text(node))) = item else {
        item.scopes(&mut |scope| find_fresh(scope, found));
        return;
    };
    if node.is_fresh.replace(false) {
        found.push(Fresh::Node(node.clone()));
    }
    node.inner.iter().for_each(|inner| find_fresh(inner, found));
    node.all_gestures()
        .iter()
        .for_each(|gesture| find_fresh(gesture, found));
    node.children
        .borrow()
        .iter()
        .for_each(|child| fresh_in(child, found));
}

impl Runtime {
    /// Makes one frame of a window: brings the layout up to date for a time in ms, runs what depends on it, and says what to paint with
    /// [`Scene::paint`].
    pub fn frame(&mut self, window: u32, now: f64) -> Frame {
        self.enter();
        self.pass_time(now);
        self.last_frame = self.time;
        // These are the start of a frame for the program. What they start waits for the next one, and that of another window at the same time
        // isn't the next one.
        for task in std::mem::take(&mut self.frame_waiters) {
            let Some(Pending::Frame { since, last }) = *task.pending.borrow() else {
                continue;
            };
            if last < self.time {
                task.pending.take();
                self.go_on("a frame", &task, Value::Float(self.time - since));
            } else {
                self.frame_waiters.push(task);
            }
        }
        self.fire_timers(None);
        self.go_on_with_known();
        if self.sliced_at < self.time {
            self.slice_works();
        }
        let frame = self.make_frame(window, self.time);
        self.windows[window as usize].is_stale = false;
        frame
    }

    /// The time of the platform's clock has come this far. It never goes back. [`finished`](Self::finished) is told no time, so what brings it
    /// answers calls this before: a turn has the time of its cause.
    pub fn pass_time(&mut self, now: f64) {
        if now > self.time {
            self.time = now;
        }
    }

    /// Makes a frame of a window at a time of its own clock.
    pub(super) fn make_frame(&mut self, window: u32, time: f64) -> Frame {
        self.frame_rounds = 0;
        self.frame_count += 1;
        self.notice_storage();
        self.notice_fonts(window);
        let frame = self.with_host(window, |scene, host| scene.frame(time, host));
        let goes_on = |rt: &Self| rt.has_fresh() || frame.next.is_some_and(|next| next <= time);
        if self.frame_rounds >= ROUNDS && goes_on(self) {
            let message =
                "what the program does after a layout leads to another layout, without an end";
            let trap = self.endless(message);
            self.stop(trap.in_turn(|| "a frame".to_owned()));
        }
        if self.images.are_many() {
            self.forget_pictures();
        }
        frame
    }

    /// Frees the pictures that the program has made and that no window shows any more.
    fn forget_pictures(&mut self) {
        let mut shown = std::collections::HashSet::new();
        for window in &self.windows {
            window.scene.each_image(&mut |image| {
                shown.insert(image);
            });
        }
        for image in self.images.forget(&shown) {
            for window in &mut self.windows {
                window.scene.set_image(image, None);
            }
        }
    }

    /// Something happened to a window, such as a key press. False if nothing in it had a use for this.
    pub fn input(&mut self, window: u32, input: Input) -> bool {
        self.enter();
        self.input_now(window, input)
    }

    pub(super) fn input_now(&mut self, window: u32, input: Input) -> bool {
        if let Input::Pointer { time, .. }
        | Input::Wheel { time, .. }
        | Input::Key { time, .. }
        | Input::KeyUp { time, .. } = &input
        {
            self.pass_time(*time);
        }
        if let Input::Resize { size, .. } = &input {
            self.window_resized(window, *size);
        }
        match input {
            Input::WindowFocus(on) => self.window_focused(window, on),
            Input::WindowShown(on) => self.window_shown(window, on),
            Input::WindowFull(on) => self.window_full(window, on),
            _ => {}
        }
        self.with_host(window, |scene, host| scene.input(input, host))
    }

    /// A key that nothing in another window has used, for the menus of the first one: see [`Scene::leaves_to_menus`].
    pub fn key_for_menus(&mut self, key: &mosaic_scene::Key) -> bool {
        self.enter();
        self.with_host(0, |scene, host| scene.key_for_menus(key, host))
    }

    /// Lends a scene and the program to something that needs both.
    pub(super) fn with_host<R>(
        &mut self,
        window: u32,
        f: impl FnOnce(&mut Scene, &mut Self) -> R,
    ) -> R {
        let spare = self
            .spare
            .take()
            .unwrap_or_else(|| Scene::new(mosaic_text::FontDb::new()));
        let mut scene = std::mem::replace(self.scene_of(window), spare);
        let before = self.lent.replace(window);
        self.windows[window as usize].is_stale = true;
        let result = f(&mut scene, self);
        self.lent = before;
        let places = scene.take_places();
        self.spare = Some(std::mem::replace(self.scene_of(window), scene));
        for place in places {
            self.call_from_outside(FromOutside::Push, window, &mut [Value::Str(place)]);
        }
        result
    }

    /// Puts the scene that is lent back into its window while `f` runs.
    fn with_scene<R>(&mut self, scene: &mut Scene, f: impl FnOnce(&mut Self, u32) -> R) -> R {
        let window = self.lent.expect("the scene calls only while it was called");
        std::mem::swap(self.scene_of(window), scene);
        let result = f(self, window);
        std::mem::swap(self.scene_of(window), scene);
        result
    }

    /// Runs the `mount`s of an instance, or tells a node that it appears.
    pub(super) fn greet(&mut self, new: &Fresh) -> Result<(), Trap> {
        match new {
            Fresh::Instance(scope) => {
                let plan = scope.plan.clone();
                for func in &plan.mounts {
                    if !scope.gone.get() {
                        let chunk = self.compiled_mount(*func)?;
                        self.start_task(
                            chunk,
                            Some(scope.clone()),
                            &[],
                            &mut [],
                            Some(scope.clone()),
                        )?;
                    }
                }
                Ok(())
            }
            Fresh::Node(node) if node.listens(EventId::Appear) => {
                self.tell(node, EventId::Appear, &mut [])
            }
            Fresh::Node(_) => Ok(()),
        }
    }

    /// The turn in which instances and handlers hear of new sizes begins with the first of them.
    fn begin_sizes(&mut self) {
        if !self.is_sizing && self.stopped.is_none() {
            self.is_sizing = true;
            self.begin_turn();
        }
    }

    /// Ends that turn, if it runs. Whatever else the scene tells is another one: a field with the focus can go with the space for it.
    fn end_sizes(&mut self) {
        if self.is_sizing {
            self.take_values();
            self.is_sizing = false;
            self.finish_turn("a new size");
            self.frame_rounds += 1;
        }
    }

    /// Instances whose size has just become known: their watches remember their values.
    fn take_values(&mut self) {
        for scope in std::mem::take(&mut self.just_sized) {
            self.do_in_turn("a new size", |rt| rt.watch_sizes(&scope));
        }
    }

    /// An instance has a new size in a direction that it uses.
    fn sized(&mut self, scope: &Rc<Scope>, size: Size) {
        let inst = scope.inst();
        let size = (f64::from(size.width), f64::from(size.height));
        let is_first = !inst.is_sized.replace(true);
        inst.size.set(size);
        inst.size_changed.set(self.now.next());
        super::changes::mark(scope, &scope.plan.size_readers);
        if is_first {
            if scope.plan.loads.iter().any(|load| load.waits) {
                scope.flag(Flags::LOADS);
            }
            self.just_sized.push(scope.clone());
        } else {
            inst.resized_in.set(self.frame_count);
        }
    }

    /// The pointer, a press or the focus came to the root view of these instances or left it.
    fn set_states(&mut self, asking: &[Rc<Scope>], state: u8) {
        self.turn("the pointer, a press or the focus", |rt| {
            for scope in asking {
                scope.inst().state.set(state);
                scope.inst().state_changed.set(rt.now.next());
                super::changes::mark(scope, &scope.plan.state_readers);
            }
            Ok(())
        });
    }

    /// Tells the instances that have no root view any more that nothing is done in it. False if there are none.
    fn tell_rootless(&mut self) -> bool {
        let lost = std::mem::take(&mut self.rootless);
        let asking: Vec<Rc<Scope>> = (lost.iter().filter_map(std::rc::Weak::upgrade))
            .filter(|scope| {
                let inst = scope.inst();
                let has_root = inst.root.as_ref().is_some_and(|r| r.node.get().is_some());
                !scope.gone.get() && !has_root && inst.state.get() != 0
            })
            .collect();
        if asking.is_empty() {
            return false;
        }
        self.set_states(&asking, 0);
        true
    }

    /// Runs the code of a `draw` or `layout`.
    fn run_look(
        &mut self,
        view: &NodeView,
        args: &mut [Value],
        outside: &mut Outside<'_>,
    ) -> Result<Value, Trap> {
        let nothing = || Trap::new(Code::Unsupported, "nothing draws or places this view");
        let inner = view.inner.clone().ok_or_else(nothing)?;
        let func = inner.plan.look.as_ref().ok_or_else(nothing)?.0;
        inner.inst().looked.set(self.now.now());
        let chunk = self.compiled(func)?;
        self.call_chunk(chunk, Some(inner), &[], args, outside)
    }
}

impl Host for Runtime {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        self.with_scene(scene, |rt, window| {
            let Some(view) = rt.view_of(window, node) else {
                return false;
            };
            if event == EventId::Resize {
                rt.begin_sizes();
                rt.take_values();
                let mut args = super::events::arguments(data);
                rt.do_in_turn("resize", |rt| rt.tell(&view, event, &mut args));
                return false;
            }
            rt.end_sizes();
            rt.event_for(&view, event, data)
        })
    }

    fn came_loose(&mut self) {
        self.platform.tap(Tap::Impact);
    }

    fn may_drop(
        &mut self,
        scene: &mut Scene,
        target: NodeId,
        handler: usize,
        from: Option<NodeId>,
    ) -> bool {
        self.with_scene(scene, |rt, window| {
            rt.about_target(window, target, |rt, view| {
                rt.would_take(window, view, handler, from)
            })
        })
    }

    fn drop_items(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<Items> {
        self.with_scene(scene, |rt, window| {
            let view = rt.view_of(window, target)?;
            rt.places_in(window, &view, handler)
        })
    }

    fn dropped(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<NodeId> {
        self.with_scene(scene, |rt, window| {
            rt.about_target(window, target, |rt, view| {
                rt.shows_let_go(window, view, handler)
            })
        })
    }

    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size {
        let Some(view) = self.lent.and_then(|window| self.view_of(window, node)) else {
            return Size::default();
        };
        if self.stopped.is_some() {
            return Size::default();
        }
        let child = |at: usize| {
            Handle::Child(ChildHandle {
                index: at as u32,
                size: std::cell::Cell::default(),
            })
        };
        let children = (0..cx.len())
            .map(|at| Value::Handle(Rc::new(child(at))))
            .collect();
        let side = |side: f32| Value::Float(f64::from(side));
        let mut args = [
            Value::list(children),
            Value::structure([side(limits.width), side(limits.height)]),
        ];
        match self.run_look(&view, &mut args, &mut Outside::Children(cx)) {
            Ok(size) => {
                let parts = size.as_struct();
                Size::new(parts[0].as_float() as f32, parts[1].as_float() as f32)
            }
            Err(trap) => {
                self.stop(trap.in_turn(|| "a layout".to_owned()));
                Size::default()
            }
        }
    }

    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size) {
        let Some(view) = self.lent.and_then(|window| self.view_of(window, node)) else {
            return;
        };
        if self.stopped.is_some() {
            return;
        }
        let pixels = match &view.inner {
            Some(inner) => self.pixels(inner, size),
            None => Ok(None),
        };
        match pixels {
            Ok(Some(pixels)) => return canvas.pixels(pixels),
            Ok(None) => {}
            Err(trap) => return self.stop(trap.in_turn(|| "a drawing".to_owned())),
        }
        let side = |side: f32| Value::Float(f64::from(side));
        let mut args = [
            Value::Handle(Rc::new(Handle::Canvas)),
            Value::structure([side(size.width), side(size.height)]),
        ];
        if let Err(trap) = self.run_look(&view, &mut args, &mut Outside::Canvas(canvas)) {
            self.stop(trap.in_turn(|| "a drawing".to_owned()));
        }
    }

    fn resized(&mut self, scene: &mut Scene, node: NodeId, watcher: usize, size: Size) {
        self.with_scene(scene, |rt, window| {
            let Some(view) = rt.view_of(window, node) else {
                return;
            };
            let instance = view.sized.borrow().get(watcher).cloned();
            if let Some(instance) = instance.filter(|instance| !instance.gone.get()) {
                rt.begin_sizes();
                rt.sized(&instance, size);
            }
        });
    }

    fn state_changed(&mut self, scene: &mut Scene, node: NodeId) {
        let states = [
            Interaction::Hovered,
            Interaction::Pressed,
            Interaction::Focused,
        ];
        let holding = states.iter().filter(|what| scene.is(node, **what));
        let state = holding.fold(0, |all, what| all | 1 << *what as u8);
        self.with_scene(scene, |rt, window| {
            rt.end_sizes();
            let Some(view) = rt.view_of(window, node) else {
                return;
            };
            let asking: Vec<Rc<Scope>> = (view.asking.borrow().iter())
                .filter(|asking| !asking.gone.get() && asking.inst().state.get() != state)
                .cloned()
                .collect();
            if asking.is_empty() {
                return;
            }
            rt.set_states(&asking, state);
        });
    }

    fn typing_changed(&mut self, scene: &mut Scene, is_typing: bool) {
        self.with_scene(scene, |rt, window| {
            rt.end_sizes();
            rt.window_typing(window, is_typing);
        });
    }

    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[std::ops::Range<u32>]) {
        self.with_scene(scene, |rt, window| {
            let Some(view) = rt.view_of(window, node) else {
                return;
            };
            rt.end_sizes();
            rt.turn("scrolling", |rt| rt.lazy_ranges(&view, ranges, window));
        });
    }

    fn settle(&mut self, scene: &mut Scene, _: f64) {
        self.with_scene(scene, |rt, _| rt.end_sizes());
    }

    fn mounted(&mut self, scene: &mut Scene, _: f64) {
        self.with_scene(scene, |rt, _| {
            if rt.stopped.is_none() && rt.run_fresh() {
                rt.frame_rounds += 1;
            }
            if rt.stopped.is_none() && rt.tell_rootless() {
                rt.frame_rounds += 1;
            }
        });
    }

    fn wake_at(&self) -> Option<f64> {
        self.wake_at()
    }

    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        let source: Option<Rc<Image>> = self.images.get(image).cloned();
        let Some(source) = source else { return };
        match self.platform.picture(image, &source) {
            Some(picture) => {
                scene.set_image(image, Some(picture));
            }
            // Only those from the network, of videos and of cameras can come later.
            None if !matches!(*source, Image::Url(_) | Image::Live(_)) => scene.no_image(image),
            None => {}
        }
    }

    fn larger_image_wanted(&mut self, scene: &mut Scene, image: ImageRef, width: u32, height: u32) {
        let picture = scene.image(image);
        if let Some(picture) = picture.and_then(|own| enlarged(own, (width, height))) {
            scene.set_image(image, Some(picture));
        }
    }
}
