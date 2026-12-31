//! The start and end of a program, its windows, and what is around it.

use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::{BlockId, CellId, CompId, Expr};
use mosaic_scene::{Font, Host, Input, NodeId, Room, Ruler, Scene, Size, StyleId, TextSize};

use super::page::Titled;
use super::tests::Rendered;
use super::{Props, Runtime, open};
use crate::instance::{Entry, How, Inst, Level, Provided, Scope};
use crate::platform::{Answer, OperationId, PadNews, StorageProblem};
use crate::value::Theme;
use crate::views::{NodeView, Root};
use crate::{Code, Str, Trap, Value};

/// A window with what it shows.
pub(super) struct Window {
    pub scene: Scene,
    /// Nothing after it was closed, and when the program has stopped before.
    pub top: Option<Rc<Scope>>,
    pub is_closed: bool,
    /// The rendered component of a test, which is kept for its events.
    pub heard: Option<Rc<Scope>>,
    /// What a test has rendered here.
    pub rendered: Option<Rc<Rendered>>,
    /// Which view each node belongs to, by the place of the node in the scene.
    pub nodes: Vec<Option<Rc<NodeView>>>,
    /// The styles of the program that the scene knows.
    pub styles: Vec<Option<StyleId>>,
    pub text_style: Option<StyleId>,
    pub around: Around,
    pub ruler: Ruler,
    /// The state of its fonts that the program knows.
    pub generation: u32,
    /// Which window of the app it is.
    pub of_app: Option<usize>,
    /// The title that a component has given it, and which one and when that was.
    pub title: Option<Titled>,
    /// The time that a `TestClock` has to come to for the next frame.
    pub next: Option<f64>,
    /// Something has happened since the last frame.
    pub is_stale: bool,
    /// Motion takes time in this window of a test: `motion: true`. Then `next` leaves out what moves, which gets its
    /// frames while a test lets time pass.
    pub is_moving: bool,
}

/// What a program can know about a window and the system.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Around {
    pub width: f64,
    pub height: f64,
    pub dark: bool,
    pub reduced_motion: bool,
    pub can_hover: bool,
    pub rtl: bool,
    pub sight: Sight,
    /// How often the fonts have changed.
    pub fonts: i64,
    /// In place of the themes of the app.
    pub theme: Option<Theme>,
    /// When any of this changed last.
    pub changed: u64,
}

/// Whether somebody can see a window, and whether it has the keyboard, as far as the platform tells. A new one comes to the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sight {
    is_shown: bool,
    has_keyboard: bool,
    /// A field in it has the focus.
    pub is_typing: bool,
    /// It fills the screen: `window.full_screen`.
    pub is_full: bool,
}

impl Sight {
    pub const FRONT: Self = Self {
        is_shown: true,
        has_keyboard: true,
        is_typing: false,
        is_full: false,
    };

    /// `window.visible`
    pub fn is_visible(self) -> bool {
        self.is_shown
    }

    /// `window.active`, which nothing is that can't be seen.
    pub fn is_active(self) -> bool {
        self.is_shown && self.has_keyboard
    }
}

/// What is around a program when it starts, and what the person prefers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Dark colors are preferred.
    pub dark: bool,
    /// Less motion is preferred.
    pub reduced_motion: bool,
    /// More contrast is preferred. Terminals have colors of their own.
    pub high_contrast: bool,
    /// Whether the layout runs from right to left. `None` leaves that to the language of the program that is shown.
    pub rtl: Option<bool>,
    /// The main pointer can be over something without pressing it, as a mouse can and a finger can't.
    pub can_hover: bool,
    /// The size of text that the person wants, a step of [`mosaic_abi::TEXT_SIZES`]. A program with `text_scale = 1` doesn't follow it.
    pub text_size: u8,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            dark: false,
            reduced_motion: false,
            high_contrast: false,
            rtl: None,
            can_hover: true,
            text_size: 0,
        }
    }
}

/// What a window of the app keeps when a changed program goes on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seat {
    name: Symbol,
    size: Size,
    is_closed: bool,
    /// A component gives it its title.
    is_titled: bool,
    sight: Sight,
    /// The view that has the focus in this window.
    pub focus: Option<String>,
}

/// Facts about a window of the app, for whoever makes the real one.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    /// Its name in the app, or that of the component.
    pub name: Symbol,
    /// `title`, `width`, `min_width`, … with their values.
    pub args: Vec<(Symbol, Value)>,
}

impl Window {
    fn size(&self) -> Size {
        Size::new(self.around.width as f32, self.around.height as f32)
    }
}

/// Why values can't be stored: what the program knows, and what is so since it tried it last.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Storage {
    pub known: Option<StorageProblem>,
    now: Option<StorageProblem>,
}

impl Storage {
    fn is_known(&self) -> bool {
        self.known == self.now
    }
}

impl Runtime {
    /// Starts the program: provides the services of the app and opens its first window, or one with a component if there is no `app`. A stop is in
    /// [`stopped`](Self::stopped). In a terminal, there is only this window.
    ///
    /// Windows have no size until the first [`Input::Resize`]; send that before the first frame.
    pub fn start(&mut self, comp: Option<CompId>, now: f64) {
        self.enter();
        self.pass_time(now);
        let program = self.program.clone();
        let Some(app) = &program.app else {
            match comp.or_else(|| main_component(&program)) {
                Some(comp) => drop(self.open(comp, Vec::new())),
                None => self.stop(Trap::new(
                    Code::Unsupported,
                    "there is no `app` and no component to show",
                )),
            }
            return;
        };
        for (at, (service, _)) in app.provides.iter().enumerate() {
            let entry = Entry::Service(*service, Provided::new(How::App(at)));
            self.root.entries.borrow_mut().push(entry);
        }
        self.on_stop = app.on_stop;
        let most = if self.is_terminal { 1 } else { usize::MAX };
        for (at, window) in app.windows.iter().enumerate().take(most) {
            let seat = self.seat_of(at);
            let size = seat.map_or(self.usual.size, |seat| seat.size);
            // The others open when somebody asks for them. In a program for the command line the second is there for what it shows below the prompt.
            let is_closed = seat.map_or(at > 0 && !app.is_command, |seat| seat.is_closed);
            let was_titled = seat.is_some_and(|seat| seat.is_titled);
            let sight = seat.map_or(Sight::FRONT, |seat| seat.sight);
            // Also when the program has stopped: each window has its number then.
            let number = self.new_window(size, self.look, None);
            let state = &mut self.windows[number as usize];
            (state.of_app, state.is_closed) = (Some(at), is_closed);
            state.around.sight = sight;
            if !is_closed {
                self.show_in(number, window.comp, &[]);
                if was_titled {
                    self.give_title_back(number);
                }
            }
        }
        if app.windows.is_empty()
            && let Err(trap) = self.open_router()
        {
            self.stop(trap);
        }
    }

    /// Opens a window with a component. Gives its number, unless the program has stopped.
    pub fn open(&mut self, comp: CompId, props: Vec<(CellId, Value)>) -> Option<u32> {
        self.enter();
        if self.stopped.is_some() {
            return None;
        }
        let window = self.new_window(self.usual.size, self.look, None);
        self.show_in(window, comp, &props);
        self.stopped.is_none().then_some(window)
    }

    /// Opens a window of the app that isn't open, after [`Platform::open_window`](crate::Platform::open_window). False if it is open, or nothing
    /// can open any more. It has no size until the first [`Input::Resize`].
    pub fn open_window(&mut self, window: u32) -> bool {
        let program = self.program.clone();
        let of_app = program.app.as_ref();
        let Some(of_app) = of_app.and_then(|app| app.windows.get(window as usize)) else {
            return false;
        };
        let is_closed = |at: usize| self.windows.get(at).map(|window| window.is_closed);
        // Without the first one, the program has ended.
        let is_over = self.stopped.is_some() || is_closed(0) != Some(false);
        if is_over || is_closed(window as usize) != Some(true) {
            return false;
        }
        self.enter();
        self.new_window(self.usual.size, self.look, None);
        let new = self.windows.pop().expect("it was made");
        let place = &mut self.windows[window as usize];
        *place = new;
        place.of_app = Some(window as usize);
        self.show_in(window, of_app.comp, &[]);
        true
    }

    /// Makes what a new window shows, in a turn.
    fn show_in(&mut self, window: u32, comp: CompId, props: &[(CellId, Value)]) {
        let level = self.root.clone();
        self.turn("the start", |rt| {
            let given: Vec<CellId> = props.iter().map(|(cell, _)| *cell).collect();
            rt.needs_nothing_but(comp, &given)?;
            rt.fill_window(window, comp, props, level, false)
        });
    }

    /// What the windows of the app are now, for [`take_seats`](Self::take_seats).
    pub(crate) fn seats(&self) -> Vec<Seat> {
        let app = self.program.app.as_ref();
        let of_app = |window: &Window| {
            Some(Seat {
                name: app?.windows.get(window.of_app?)?.name,
                size: window.size(),
                is_closed: window.is_closed,
                is_titled: window.title.is_some(),
                sight: window.around.sight,
                focus: self.focus_in(window),
            })
        };
        self.windows.iter().filter_map(of_app).collect()
    }

    /// Has the windows of the program start as those with the same names were before it was changed: with their size, and closed if somebody has
    /// closed them. Say so before the start.
    pub(crate) fn take_seats(&mut self, seats: Vec<Seat>) {
        self.seats = seats;
    }

    /// What a window of the app was before the program was changed. The first window stays the first, whatever it is called.
    pub(super) fn seat_of(&self, at: usize) -> Option<&Seat> {
        if at == 0 {
            return self.seats.first();
        }
        let name = self.program.app.as_ref()?.windows.get(at)?.name;
        self.seats.iter().skip(1).find(|seat| seat.name == name)
    }

    /// How large a window is, as far as the program knows.
    pub(crate) fn window_size(&self, window: u32) -> Size {
        self.windows[window as usize].size()
    }

    /// Makes an empty window.
    pub(super) fn new_window(&mut self, size: Size, look: Look, theme: Option<Theme>) -> u32 {
        let mut scene = Scene::new((self.fonts)());
        let rtl = self.is_right_to_left(look);
        scene.set_reduced_motion(look.reduced_motion);
        scene.set_can_hover(look.can_hover);
        scene.set_rtl(rtl);
        scene.set_still(self.usual.is_still);
        let around = Around {
            width: size.width.into(),
            height: size.height.into(),
            dark: look.dark,
            reduced_motion: look.reduced_motion,
            can_hover: look.can_hover,
            rtl,
            sight: Sight::FRONT,
            fonts: 0,
            theme: theme.or(self.usual.theme),
            changed: self.now.now(),
        };
        let ruler = scene.ruler();
        self.windows.push(Window {
            generation: ruler.generation(),
            ruler,
            scene,
            top: None,
            is_closed: false,
            heard: None,
            rendered: None,
            nodes: Vec::new(),
            styles: Vec::new(),
            text_style: None,
            around,
            of_app: None,
            title: None,
            next: None,
            is_stale: true,
            is_moving: false,
        });
        self.windows.len() as u32 - 1
    }

    /// Makes the component that a window shows.
    pub(super) fn fill_window(
        &mut self,
        window: u32,
        comp: CompId,
        props: &[(CellId, Value)],
        level: Rc<Level>,
        is_heard: bool,
    ) -> Result<(), Trap> {
        self.look_everywhere();
        self.show_theme(window)?;
        let outermost = self.outermost.style();
        let scene = self.scene_of(window);
        let style = scene.define_style(outermost);
        scene.add_layer(scene.root(), style);
        let plan = self.plan(comp)?;
        let root = Root::new(None, None, None, None);
        let mut inst = Inst::new(window);
        inst.root = Some(root.clone());
        inst.heard = is_heard.then(Default::default);
        let cells = self.facts.sizes[comp].0;
        let top = Scope::new(plan, BlockId(0), cells, None, level, Some(Box::new(inst)));
        *root.instance.borrow_mut() = Rc::downgrade(&top);
        let place = &mut self.windows[window as usize];
        place.top = Some(top.clone());
        place.heard = is_heard.then(|| top.clone());
        self.create(&top, Props::Values(props), None)?;
        let parent = self.scene_of(window).root();
        self.order(window, parent, &top.contents.borrow());
        Ok(())
    }

    /// The numbers of the windows that are open.
    pub fn windows(&self) -> impl Iterator<Item = u32> + '_ {
        self.windows
            .iter()
            .enumerate()
            .filter(|(_, window)| !window.is_closed)
            .map(|(at, _)| at as u32)
    }

    /// Whether something has happened since the last [`frame`](Self::frame) of a window, in it or in the program, so that it may show something
    /// else now.
    ///
    /// # Panics
    /// When there was never a window with this number.
    pub fn is_stale(&self, window: u32) -> bool {
        self.windows[window as usize].is_stale
    }

    /// What the app says about a window.
    ///
    /// # Panics
    /// When there was never a window with this number.
    pub fn window_info(&mut self, window: u32) -> Result<WindowInfo, Trap> {
        let program = self.program.clone();
        let at = &self.windows[window as usize];
        let of_app = at
            .of_app
            .and_then(|at| program.app.as_ref()?.windows.get(at));
        let Some(of_app) = of_app else {
            let name = at
                .top
                .as_ref()
                .map_or(Symbol::new(""), |top| program.comps[top.plan.comp].name);
            return Ok(WindowInfo {
                name,
                args: Vec::new(),
            });
        };
        let value = |(name, expr): &(Symbol, Expr)| {
            Ok((*name, self.run_expr(None, &Default::default(), expr)?))
        };
        let args = of_app.args.iter().map(value).collect::<Result<_, Trap>>()?;
        Ok(WindowInfo {
            name: of_app.name,
            args,
        })
    }

    /// The scene of a window, for painting it and for what it asks of the system.
    ///
    /// # Panics
    /// When there was never a window with this number.
    pub fn window_scene(&mut self, window: u32) -> &mut Scene {
        self.scene_of(window)
    }

    pub(super) fn around(&self, window: u32) -> &Around {
        // Services outside of any window go by the first one.
        self.windows
            .get(window as usize)
            .or(self.windows.first())
            .map_or(&self.nowhere, |window| &window.around)
    }

    pub(super) fn environment_changed(&self, window: u32) -> u64 {
        self.around(window).changed
    }

    /// A window has another size.
    pub(super) fn window_resized(&mut self, window: u32, size: Size) {
        let (width, height) = (
            f64::from(size.width.max(0.0)),
            f64::from(size.height.max(0.0)),
        );
        if self.around(window).width == width && self.around(window).height == height {
            return;
        }
        self.turn("a new size of the window", |rt| {
            let around = &mut rt.windows[window as usize].around;
            (around.width, around.height) = (width, height);
            rt.environment_is_new(window);
            Ok(())
        });
    }

    /// A window has got or lost the keyboard. Only one can have it.
    pub(super) fn window_focused(&mut self, window: u32, has_keyboard: bool) {
        // Each view of a test is alone on its screen.
        let takes_it = has_keyboard && !self.is_test;
        if has_keyboard {
            self.last_used = window;
        }
        self.change_sight("a window that gets or loses the keyboard", |at, sight| {
            if at == window {
                sight.has_keyboard = has_keyboard;
            } else if takes_it {
                sight.has_keyboard = false;
            }
        });
    }

    /// The window that had the keyboard last, while none has it. If that one was closed, the first that is open.
    pub(crate) fn left_window(&self) -> Option<u32> {
        let open = || {
            (0..)
                .zip(&self.windows)
                .filter(|(_, window)| !window.is_closed)
        };
        if open().any(|(_, window)| window.around.sight.is_active()) {
            return None;
        }
        let last = open().find(|(at, _)| *at == self.last_used);
        last.or_else(|| open().next()).map(|(at, _)| at)
    }

    /// A window can be seen now, or it can't any more.
    pub(super) fn window_shown(&mut self, window: u32, is_shown: bool) {
        self.change_sight("a window that is shown or hidden", |at, sight| {
            if at == window {
                sight.is_shown = is_shown;
            }
        });
    }

    /// The focus has come to a field in a window, or has left it.
    pub(super) fn window_typing(&mut self, window: u32, is_typing: bool) {
        self.change_sight("a field that gets or loses the focus", |at, sight| {
            if at == window {
                sight.is_typing = is_typing;
            }
        });
    }

    /// A window fills the screen now, or it doesn't any more.
    pub(super) fn window_full(&mut self, window: u32, is_full: bool) {
        self.change_sight(
            "a window that fills the screen or ends that",
            |at, sight| {
                if at == window {
                    sight.is_full = is_full;
                }
            },
        );
    }

    fn change_sight(&mut self, cause: &str, change: impl Fn(u32, &mut Sight)) {
        let known = |sight: Sight| {
            let looks = (sight.is_visible(), sight.is_active());
            (looks, sight.is_typing, sight.is_full)
        };
        let mut changed = Vec::new();
        for (at, window) in (0..).zip(&mut self.windows) {
            let before = window.around.sight;
            change(at, &mut window.around.sight);
            if known(before) != known(window.around.sight) && !window.is_closed {
                changed.push(at);
            }
        }
        if changed.is_empty() {
            return;
        }
        self.turn(cause, |rt| {
            for window in changed {
                rt.environment_is_new(window);
            }
            rt.look_everywhere();
            Ok(())
        });
    }

    /// Lets the services follow whether any window can be seen, whether any has the keyboard, whether that one has the focus in a field, and whether any fills the screen. In a turn, after something about a window has
    /// changed. While no window is open, it stays as it was.
    fn look_everywhere(&mut self) {
        let mut open = self.windows.iter().filter(|window| !window.is_closed);
        let Some(first) = open.next() else {
            return;
        };
        let either = |a: Sight, b: &Window| {
            let b = b.around.sight;
            Sight {
                is_shown: a.is_visible() || b.is_visible(),
                has_keyboard: a.is_active() || b.is_active(),
                is_typing: match (a.is_active(), b.is_active()) {
                    (true, false) => a.is_typing,
                    (false, true) => b.is_typing,
                    _ => a.is_typing || b.is_typing,
                },
                is_full: a.is_full || b.is_full,
            }
        };
        let nothing = Sight {
            is_shown: false,
            has_keyboard: false,
            is_typing: false,
            is_full: false,
        };
        let anywhere = open.fold(either(nothing, first), either);
        if std::mem::replace(&mut self.nowhere.sight, anywhere) != anywhere {
            self.environments_are_new();
        }
    }

    /// Whether any window can be seen, and whether any has the keyboard, for services.
    pub(super) fn sight_anywhere(&self) -> Sight {
        self.nowhere.sight
    }

    /// The person prefers something else now, for all windows.
    pub fn set_look(&mut self, look: Look) {
        let is_step_as_before =
            (self.look.text_size, self.look.high_contrast) == (look.text_size, look.high_contrast);
        let rtl = self.is_right_to_left(look);
        // The language of the system can be another one now.
        let is_same = |window: &Window| window.around.rtl == rtl;
        if self.look == look && self.windows.iter().all(is_same) {
            return;
        }
        self.look = look;
        self.turn("a change in the settings of the system", |rt| {
            for window in 0..rt.windows.len() as u32 {
                let look = rt.look_in(window, look);
                let rtl = rt.is_right_to_left(look);
                let around = &mut rt.windows[window as usize].around;
                let was_dark = std::mem::replace(&mut around.dark, look.dark);
                (around.reduced_motion, around.rtl) = (look.reduced_motion, rtl);
                around.can_hover = look.can_hover;
                let scene = rt.scene_of(window);
                scene.set_reduced_motion(look.reduced_motion);
                scene.set_can_hover(look.can_hover);
                scene.set_rtl(rtl);
                if was_dark != look.dark || !is_step_as_before {
                    rt.show_theme(window)?;
                    rt.show_parts(window)?;
                    rt.theme_has_moved(window);
                }
                rt.environment_is_new(window);
            }
            Ok(())
        });
    }

    /// Whether the program is shown in a terminal, wherever it runs now.
    pub(crate) fn is_in_terminal(&self) -> bool {
        self.is_terminal
    }

    /// Whether a window has dark colors.
    pub(crate) fn is_dark_in(&self, window: u32) -> bool {
        self.windows[window as usize].around.dark
    }

    /// Lets the program follow if a window has other fonts than before, as a terminal has when it turns out how it shows text.
    pub(super) fn notice_fonts(&mut self, window: u32) {
        let place = &mut self.windows[window as usize];
        let generation = place.ruler.generation();
        if place.generation == generation {
            return;
        }
        place.generation = generation;
        self.turn("other fonts", |rt| {
            rt.windows[window as usize].around.fonts += 1;
            rt.environment_is_new(window);
            Ok(())
        });
    }

    /// `storage.set` and `storage.remove`.
    pub(crate) fn store(&mut self, key: &str, value: Option<&Str>) {
        self.platform.store(key, value);
        self.storage.now = self.platform.storage_problem();
    }

    /// Lets the program follow if storing values doesn't work any more, or works again. True if that was so.
    pub(super) fn notice_storage(&mut self) -> bool {
        if self.storage.is_known() {
            return false;
        }
        self.storage.known = self.storage.now;
        self.turn("a problem with storage", |rt| {
            rt.environments_are_new();
            Ok(())
        });
        true
    }

    /// Notes everything that depends on facts about any window.
    fn environments_are_new(&mut self) {
        let stamp = self.now.next();
        self.nowhere.changed = stamp;
        for window in &mut self.windows {
            window.around.changed = stamp;
        }
        // Services belong to every window, and are there without any.
        for window in 0..self.windows.len().max(1) as u32 {
            (self.tops().iter()).for_each(|top| mark_environment(top, window));
        }
    }

    /// How large a text is in the window of an instance, or in the first one for code outside of any.
    pub(crate) fn measure(
        &mut self,
        scope: Option<&Rc<Scope>>,
        text: &str,
        font: &Font,
        room: Room,
    ) -> TextSize {
        let window = scope.map_or(0, |scope| scope.inst().window as usize);
        let at = if window < self.windows.len() {
            window
        } else {
            0
        };
        let ruler = match self.windows.get_mut(at) {
            Some(window) => &mut window.ruler,
            None => (self.ruler).get_or_insert_with(|| Scene::new((self.fonts)()).ruler()),
        };
        ruler.measure(text, font, room)
    }

    /// Notes everything that depends on facts about a window.
    pub(super) fn environment_is_new(&mut self, window: u32) {
        let stamp = self.now.next();
        self.windows[window as usize].around.changed = stamp;
        for top in self.tops() {
            mark_environment(&top, window);
        }
    }

    /// Somebody wants to close a window. True if that may be done, with [`close`](Self::close). If not, something in it waits with
    /// `window.closing`, and has heard of it now. With the first window all others close too, so those count as well.
    ///
    /// `by_program` is for `window.close()`: the program doesn't ask itself about the window that it closes.
    pub fn may_close(&mut self, window: u32, by_program: bool) -> bool {
        let is_last = window == 0 || self.windows().all(|open| open == window);
        self.tell_closing(|of| (is_last || of == window) && !(by_program && of == window))
    }

    /// Lets go on what waits with `window.closing` in some of the windows, each in a turn. True if nothing did.
    fn tell_closing(&mut self, is_meant: impl Fn(u32) -> bool) -> bool {
        // After a stop, nobody can answer.
        if self.stopped.is_some() {
            return true;
        }
        let (told, others) = std::mem::take(&mut self.closing)
            .into_iter()
            .partition::<Vec<_>, _>(|(_, window)| is_meant(*window));
        self.closing = others;
        let is_free = told.is_empty();
        for (task, _) in told {
            // One that was told before may have ended it.
            if task.state.get() != crate::task::State::Cancelled {
                task.pending.take();
                self.go_on("somebody wants to close a window", &task, Value::Void);
            }
        }
        is_free
    }

    /// `view.close()` in a test.
    pub(crate) fn close_test(&mut self, window: u32) -> Result<bool, Trap> {
        self.leave_test()?;
        self.run_until_idle()?;
        let is_free = self.tell_closing(|of| of == window);
        self.run_until_idle()?;
        Ok(is_free)
    }

    /// Closes a window. When it was the first one, the whole program ends. True if it goes on.
    pub fn close(&mut self, window: u32) -> bool {
        if window == 0 || self.windows().all(|open| open == window) {
            self.end();
            return false;
        }
        self.close_window(window);
        // Also after a stop, when nothing runs any more.
        self.windows[window as usize].is_closed = true;
        true
    }

    pub(super) fn close_window(&mut self, window: u32) {
        self.turn("the end of a window", |rt| {
            rt.windows[window as usize].is_closed = true;
            rt.look_everywhere();
            let Some(top) = rt.windows[window as usize].top.clone() else {
                return Ok(());
            };
            let items = [crate::views::Item::Comp(top.clone())];
            rt.remove_items(&items, window);
            let done = rt.end_removed().map(drop);
            let window = &mut rt.windows[window as usize];
            (window.top, window.rendered) = (None, None);
            done
        });
    }

    /// Ends the program: windows from the last to the first, each in a turn, then all services from the last to the first in
    /// one. After a stop, all stay as they were.
    pub fn end(&mut self) {
        let open: Vec<u32> = self.windows().collect();
        open.into_iter()
            .rev()
            .for_each(|window| self.close_window(window));
        while self.stopped.is_none()
            && let Some(task) = self.loose.pop()
        {
            self.turn("the end of a test", |rt| rt.cancel(&task));
        }
        if self.services.is_empty() {
            return;
        }
        self.turn("the end of the services", |rt| {
            // One that is made by a `defer` here is the last then.
            while let Some(service) = rt.services.last().cloned() {
                rt.end_service(&service)?;
            }
            Ok(())
        });
    }

    pub(super) fn end_service(&mut self, service: &Rc<Scope>) -> Result<(), Trap> {
        self.remove_scope(service);
        // The others are still there for it.
        self.end_removed()?;
        self.services.retain(|other| !Rc::ptr_eq(other, service));
        Ok(())
    }

    // Time and answers

    /// When something is due without anything happening: call [`frame`](Self::frame) or [`wake`](Self::wake) then.
    pub fn wake_at(&self) -> Option<f64> {
        if self.waits_for_frame() {
            return Some(self.time);
        }
        self.wake_without_frame_at()
    }

    /// Whether the program waits for the next frame.
    pub fn waits_for_frame(&self) -> bool {
        !self.frame_waiters.is_empty()
    }

    /// When something is due that needs no frame.
    pub fn wake_without_frame_at(&self) -> Option<f64> {
        let waiting = !self.known.is_empty()
            || !self.typed.is_empty()
            || !self.storage.is_known()
            || self.has_work();
        let timer = self.timers.first(None);
        if waiting {
            Some(timer.map_or(self.time, |timer| timer.min(self.time)))
        } else {
            timer
        }
    }

    /// Lets everything go on that is due by a time in ms, without making a frame.
    pub fn wake(&mut self, now: f64) {
        self.pass_time(now);
        self.fire_timers(None);
        self.go_on_with_known();
        self.notice_storage();
        self.slice_works();
    }

    /// What was known at once goes on now.
    pub(super) fn go_on_with_known(&mut self) -> bool {
        let known = std::mem::take(&mut self.known);
        let some = !known.is_empty();
        for (_, task, value) in known {
            task.pending.take();
            self.go_on("a finished operation", &task, value);
        }
        self.type_keys() || some
    }

    /// Gives the window with the keyboard the keys that the program has for it. True if there were some.
    fn type_keys(&mut self) -> bool {
        let typed = std::mem::take(&mut self.typed);
        let some = !typed.is_empty();
        for (_, task, key, repeated) in typed {
            // Another key may have ended what waits for this one.
            if task.pending.take().is_none() {
                continue;
            }
            // Each view of a test has the keyboard. The last one is the one that it looks at.
            let front = self.windows.iter().rposition(|window| {
                !window.is_closed && window.top.is_some() && window.around.sight.is_active()
            });
            let is_used = front.is_some_and(|window| {
                let time = self.window_time(window as u32);
                self.with_host(window as u32, |scene, host| {
                    scene.press_for_pad(time, key, repeated, host)
                })
            });
            self.go_on("a key of a gamepad", &task, is_used.into());
        }
        some
    }

    /// An operation of the platform has finished. Nothing happens if nobody waits for it any more.
    pub fn finished(&mut self, id: OperationId, answer: Answer) {
        let Some(open::Operation { task, .. }) = self.operations.remove(&id.0) else {
            return;
        };
        match answer {
            Answer::Pad(PadNews::Came { pad, .. }) => self.pads.push(pad),
            Answer::Pad(PadNews::Gone(pad)) => {
                self.pads.retain(|other| *other != pad);
                if self.pad_held.pad == pad {
                    self.pad_held.buttons = 0;
                }
            }
            _ => {}
        }
        if let Some(at) = self.filling.iter().position(|(other, ..)| *other == id) {
            // The cell is new before the program goes on, whatever the platform tells first.
            let (_, window, on) = self.filling.remove(at);
            if answer == Answer::Agreed(true) {
                self.window_full(window, on);
            }
        }
        if task.is_outside.get() {
            if let Err(trap) = self.answer(&task, answer) {
                self.stop(trap);
            }
        } else {
            self.turn("a finished operation", |rt| rt.answer(&task, answer));
        }
    }

    /// Lets a task go on that waited for something outside of the program.
    pub(super) fn go_on(&mut self, cause: &str, task: &Rc<crate::task::Task>, value: Value) {
        if self.stopped.is_some() {
            return;
        }
        if task.is_outside.get() {
            // The body of a test is outside of all turns.
            if let Err(trap) = self.resume(task, Some(value)) {
                self.stop(trap);
            }
        } else {
            self.turn(cause, |rt| rt.resume(task, Some(value)));
        }
    }

    /// The scene of a window of a test. It shows what the test has changed before, such as the state of a service. In a turn, such as for an
    /// `until` that the test has spawned, it shows what the views were when they were updated last.
    pub(crate) fn scene(&mut self, window: u32) -> Result<&mut Scene, Trap> {
        self.follow_test()?;
        Ok(self.scene_of(window))
    }

    /// Does something with the window of a test, and lets the program run until it is idle.
    pub(crate) fn act(
        &mut self,
        window: u32,
        act: &mut dyn FnMut(&mut Scene, &mut dyn Host, f64),
    ) -> Result<(), Trap> {
        self.leave_test()?;
        if let Some(before_act) = &self.before_act {
            before_act(window, &self.windows[window as usize].scene);
        }
        let time = self.window_time(window);
        self.with_host(window, |scene, host| act(scene, host, time));
        self.run_until_idle()
    }

    /// Changes the size of the window of a test.
    pub(crate) fn resize_test(&mut self, window: u32, size: Size) -> Result<(), Trap> {
        self.leave_test()?;
        self.input_now(
            window,
            Input::Resize {
                size,
                scale: 1.0,
                insets: [0.0; 4],
            },
        );
        self.run_until_idle()
    }

    /// Has the window of a test hidden, as if it were in the background, or shown again with the keyboard.
    pub(crate) fn show_test(&mut self, window: u32, is_shown: bool) -> Result<(), Trap> {
        self.leave_test()?;
        self.input_now(window, Input::WindowShown(is_shown));
        self.run_until_idle()
    }

    /// The root node of what a window shows, for tools.
    pub fn root_node(&self, window: u32) -> Option<NodeId> {
        self.windows
            .get(window as usize)?
            .top
            .as_ref()?
            .inst()
            .root
            .as_ref()?
            .node
            .get()
    }
}

fn mark_environment(scope: &Rc<Scope>, window: u32) {
    if scope.inst().window == window || scope.inst().root.is_none() {
        if scope.inst.is_some() {
            super::changes::mark(scope, &scope.plan.environment_readers);
            if scope.plan.has_facts {
                super::changes::touch(scope);
            }
        }
    } else {
        return;
    }
    for inner in crate::views::scopes_in(scope) {
        mark_environment(&inner, window);
    }
}

/// What a program without an `app` shows: its only component, or the one called `App`.
fn main_component(program: &mosaic_ir::Program) -> Option<CompId> {
    let is_view = |comp: &mosaic_ir::Component| matches!(comp.kind, mosaic_ir::CompKind::View);
    let named = program
        .comps
        .iter_enumerated()
        .find(|(_, comp)| comp.name.as_str() == "App" && is_view(comp));
    named
        .or_else(|| {
            program
                .comps
                .iter_enumerated()
                .rev()
                .find(|(_, comp)| is_view(comp))
        })
        .map(|(id, _)| id)
}
