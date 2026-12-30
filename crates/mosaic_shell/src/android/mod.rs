//! Android 6 and later.
//!
//! The system starts an activity, which is written in Java, because input methods, dialogs and the clipboard can only be reached from there. It is in
//! `android/java` and has to be part of the program's package. It loads the program's library and calls `main` in it, which leaves the program here
//! until the activity is ready. Everything happens on the main thread. When the activity ends the program does, too, but the process may live on and
//! start another one.

mod activity;
mod forms;
pub(crate) mod input;
mod looper;
mod natives;
mod surface;
mod text;
mod window;

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_int, c_void};
use std::rc::Rc;
use std::sync::Arc;

use activity::Activity;
pub(crate) use looper::Wake;
use looper::{Timer, Watch};
pub use natives::android_start;
use surface::{Picture, Surface};
use window::Window;

use mosaic_abi::{NoLocation, Tap};

use crate::app::App;
use crate::clipboard::{Form, Offer};
use crate::event::{Appearance, Event, Notice, NotificationEvent, RequestId, WindowState};
use crate::geometry::{Metrics, Size};
use crate::options::{
    Cursor, Dialog, DialogKind, Edge, Notification, Options, TextInput, WindowId, WindowOptions,
};
use crate::reactor::{self, Item};
use crate::shell::{Backend, Error, RawWindow, Shell, Waker};

/// Milliseconds on the clock that events and frames use, too.
pub(crate) fn now() -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: there is room for the time.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut time) };
    time.tv_sec as f64 * 1e3 + time.tv_nsec as f64 / 1e6
}

/// Writes to the log of the system.
fn log(text: &str) {
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const ERROR: c_int = 6;
    if let Ok(text) = CString::new(text.replace('\0', " ")) {
        // SAFETY: valid strings.
        unsafe { __android_log_write(ERROR, c"mosaic".as_ptr(), text.as_ptr()) };
    }
}

/// Everything about the running program that isn't the program.
struct State {
    options: Options,
    activity: Activity,
    /// Before what they watch, so that they end first.
    _watches: [Watch; 2],
    wake: Arc<Wake>,
    /// Calls the program at the time it asked for.
    timer: Timer,
    quit: Cell<bool>,
    /// The activity has been told to end.
    finishing: Cell<bool>,
    /// The program knows that nobody sees it.
    suspended: Cell<bool>,
    /// The activity is on the screen.
    started: Cell<bool>,
    next_window: Cell<u32>,
    window: RefCell<Option<Rc<Window>>>,
    metrics: Cell<Metrics>,
    surface: RefCell<Option<Surface>>,
    picture: RefCell<Picture>,
}

thread_local! {
    static STATE: RefCell<Option<Rc<State>>> = const { RefCell::new(None) };
    /// Waits for the activity.
    static PROGRAM: RefCell<Option<(Options, Box<dyn App>)>> = const { RefCell::new(None) };
    /// The activity knows it before there is a program.
    static APPEARANCE: RefCell<Appearance> = RefCell::default();
}

fn state() -> Option<Rc<State>> {
    STATE.with_borrow(Clone::clone)
}

/// Leaves the program for the activity that is starting.
pub(crate) fn run(options: Options, app: Box<dyn App>) -> Result<(), Error> {
    // The last activity may still be on its way out.
    end();
    PROGRAM.set(Some((options, app)));
    Ok(())
}

/// Starts the program that waits.
fn start(activity: Activity, metrics: Metrics) -> Result<(), Error> {
    let Some((options, app)) = PROGRAM.take() else {
        return Err(Error::new("main didn't call run"));
    };
    let wake = Arc::new(Wake::new()?);
    let timer = Timer::new()?;
    let state = Rc::new(State {
        options,
        activity,
        _watches: Watch::both(&wake, &timer, turn)?,
        wake,
        timer,
        quit: Cell::new(false),
        finishing: Cell::new(false),
        suspended: Cell::new(false),
        started: Cell::new(true),
        next_window: Cell::new(0),
        window: RefCell::new(None),
        metrics: Cell::new(metrics),
        surface: RefCell::new(None),
        picture: RefCell::default(),
    });
    STATE.set(Some(state.clone()));
    // Without a window the end follows with the first turn.
    state.wake.post();
    reactor::start(app, Shell::new(Box::new(Native(state))));
    Ok(())
}

/// Ends the program. Its parts are freed, and what the system says from now on doesn't reach it.
fn end() {
    reactor::end();
    drop(STATE.take());
}

/// The looper calls this for the timer and for wakes.
extern "C" fn turn(_: c_int, _: c_int, _: *mut c_void) -> c_int {
    if let Some(state) = state() {
        state.turn();
    }
    // Goes on listening.
    1
}

impl State {
    fn window(&self, id: WindowId) -> Option<Rc<Window>> {
        self.window.borrow().clone().filter(|w| w.id == id)
    }

    fn any_window(&self) -> Option<Rc<Window>> {
        self.window.borrow().clone()
    }

    /// Everything that is to be done soon: wakes and the end.
    fn turn(&self) {
        let (timer, woken) = (self.timer.take(), self.wake.take());
        if timer || woken {
            reactor::queue(Item::Wake);
        }
        self.wake.work_off();
        reactor::drain();
        let window = self.any_window();
        if self.quit.get() || (window.is_none() && !self.options.keep_running) {
            if !self.finishing.replace(true) {
                self.activity.finish();
            }
        } else if let Some(window) = window {
            window.turn(self);
        }
    }

    /// The program is seen again, or not anymore. It learns of it while the surface is still there.
    fn update_suspended(&self) {
        let suspended = !self.started.get();
        if self.suspended.replace(suspended) != suspended {
            let notice = if suspended {
                Notice::Suspended
            } else {
                Notice::Resumed
            };
            reactor::post(Item::Notice(notice));
        }
        // What was asked for meanwhile.
        if let Some(window) = self.any_window() {
            window.schedule(self);
        }
    }

    fn set_metrics(&self, new: Metrics) {
        if self.metrics.replace(new) == new {
            return;
        }
        if let Some(window) = self.any_window() {
            window.event(Event::Resized(new));
            window.request_frame(self);
        }
    }
}

/// The system tells nothing about it but what is `Suspended` here.
pub(crate) fn watch_session(_: &mut dyn Backend) {}

pub(crate) fn tap(tap: Tap) {
    if let Some(state) = state() {
        state.activity.tap(tap as i32);
    }
}

pub(crate) fn keep_awake(_: &mut dyn Backend, on: bool) {
    if let Some(state) = state() {
        state.activity.keep_awake(on);
    }
}

pub(crate) fn ask_location(_: &mut dyn Backend, exact: bool, reason: &str) {
    if !state().is_some_and(|state| state.activity.ask_location(exact, reason)) {
        let answer = Err(NoLocation::Unsupported);
        reactor::queue(Item::Notice(Notice::LocationAllowed(answer)));
    }
}

pub(crate) fn locate(_: &mut dyn Backend, exact: Option<bool>) {
    let is_done = state().is_some_and(|state| state.activity.locate(exact));
    if !is_done && exact.is_some() {
        let answer = Err(NoLocation::Unsupported);
        reactor::queue(Item::Notice(Notice::Location(answer)));
    }
}

/// Shows it, or shows it instead of the one that has the number already.
pub(crate) fn show_notification(_: &mut dyn Backend, request: RequestId, new: Notification) {
    let shown = state().is_some_and(|s| s.activity.show_notification(request.0 as i32, &new));
    if !shown {
        let notice = Notice::Notification(request, NotificationEvent::Refused);
        reactor::queue(Item::Notice(notice));
    }
}

pub(crate) fn plan_notification(
    _: &mut dyn Backend,
    request: RequestId,
    name: &str,
    at: std::time::SystemTime,
    new: Notification,
) {
    let since = at.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (number, time) = (request.0 as i32, since.as_millis() as i64);
    let is_asked = state().is_some_and(|state| {
        let activity = &state.activity;
        activity.plan_notification(number, name, time, &new)
    });
    if !is_asked {
        let notice = Notice::Notification(request, NotificationEvent::Refused);
        reactor::queue(Item::Notice(notice));
    }
}

pub(crate) fn withdraw_planned(_: &mut dyn Backend, name: &str) {
    if let Some(state) = state() {
        state.activity.withdraw_planned(name);
    }
}

/// The activity always tells of them.
pub(crate) fn hear_places(_: &mut dyn Backend) {}

pub(crate) fn withdraw_notification(_: &mut dyn Backend, request: RequestId) {
    if let Some(state) = state() {
        state.activity.withdraw_notification(request.0 as i32);
    }
}

pub(crate) fn offer_clipboard(_: &mut dyn Backend, offers: Vec<Offer>) {
    if let Some(state) = state() {
        forms::offer(&state, offers);
    }
}

pub(crate) fn clipboard_forms(_: &mut dyn Backend, request: RequestId) {
    if let Some(state) = state() {
        forms::list(&state, request);
    }
}

pub(crate) fn read_clipboard_as(_: &mut dyn Backend, request: RequestId, form: Form) {
    if let Some(state) = state() {
        forms::read(&state, request, form);
    }
}

/// What the program asks for. What isn't here doesn't exist on this system: sizes, positions, and the like are up to the user.
pub(crate) struct Native(Rc<State>);

impl Backend for Native {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        let state = &self.0;
        if state.window.borrow().is_some() {
            return Err(Error::new("there is only one window on this system"));
        }
        let id = WindowId(state.next_window.get() + 1);
        state.next_window.set(id.0);
        let window = Rc::new(Window::new(id, &options, !state.started.get()));
        state.window.replace(Some(window.clone()));
        state.picture.borrow_mut().invalidate();
        if options.transparent {
            state.activity.set_transparent();
        }
        if options.fullscreen {
            state.activity.set_fullscreen(true);
        }
        if !options.title.is_empty() {
            state.activity.set_title(&options.title);
        }
        window.request_frame(state);
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) {
        if self.0.window(window).is_some() {
            self.0.window.take();
            self.0.activity.stop_field();
        }
        self.0.wake.post();
    }

    fn windows(&self) -> Vec<WindowId> {
        self.0.window.borrow().iter().map(|w| w.id).collect()
    }

    fn metrics(&self, window: WindowId) -> Option<Metrics> {
        self.0.window(window).map(|_| self.0.metrics.get())
    }

    fn state(&self, window: WindowId) -> WindowState {
        self.0
            .window(window)
            .map(|w| w.state.get())
            .unwrap_or_default()
    }

    fn set_title(&mut self, window: WindowId, title: &str) {
        if self.0.window(window).is_some() {
            self.0.activity.set_title(title);
        }
    }

    fn set_size(&mut self, _: WindowId, _: Size) {}

    fn set_limits(&mut self, _: WindowId, _: Option<Size>, _: Option<Size>) {}

    fn set_maximized(&mut self, _: WindowId, _: bool) {}

    fn set_fullscreen(&mut self, window: WindowId, on: bool) {
        if let Some(w) = self.0.window(window) {
            self.0.activity.set_fullscreen(on);
            w.change_state(|s| s.fullscreen = on);
        }
    }

    fn minimize(&mut self, window: WindowId) {
        if self.0.window(window).is_some() {
            self.0.activity.to_back();
        }
    }

    fn focus(&mut self, _: WindowId) {}

    fn start_move(&mut self, _: WindowId) {}

    fn start_resize(&mut self, _: WindowId, _: Edge) {}

    fn request_frame(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            w.request_frame(&self.0);
        }
    }

    fn raw_window(&self, window: WindowId) -> Option<RawWindow> {
        self.0.window(window)?;
        self.0.surface.borrow().as_ref().map(Surface::raw)
    }

    fn wake_at(&mut self, time: Option<f64>) {
        self.0.timer.set(time);
    }

    fn waker(&self) -> Waker {
        Waker(self.0.wake.clone())
    }

    fn quit(&mut self) {
        self.0.quit.set(true);
        self.0.wake.post();
    }

    fn set_cursor(&mut self, _: WindowId, cursor: Cursor) {
        self.0.activity.set_pointer(input::cursor(cursor));
    }

    fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>) {
        if let Some(w) = self.0.window(window) {
            let events = w
                .text
                .set(&self.0.activity, input, self.0.metrics.get().scale);
            for event in events {
                reactor::queue(Item::Event(window, Event::Ime(event)));
            }
        }
    }

    fn read_clipboard(&mut self, request: RequestId) {
        if !self.0.activity.paste(request.0 as i32) {
            reactor::queue(Item::Notice(Notice::Clipboard(request, None)));
        }
    }

    fn write_clipboard(&mut self, text: &str) {
        forms::forget();
        self.0.activity.copy(text);
    }

    fn open_url(&mut self, url: &str) -> bool {
        self.0.activity.open(url)
    }

    fn open_dialog(&mut self, _: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let extensions: Vec<String> = dialog.filters.into_iter().flat_map(|f| f.1).collect();
        let (save, many) = (
            dialog.kind == DialogKind::Save,
            dialog.kind == DialogKind::OpenMany,
        );
        // Folders of others have no paths here.
        let shown = dialog.kind != DialogKind::Folder
            && self
                .0
                .activity
                .choose(request.0 as i32, save, many, &extensions, &dialog.name);
        if !shown {
            reactor::queue(Item::Notice(Notice::Dialog(request, Vec::new())));
        }
    }

    fn appearance(&self) -> Appearance {
        APPEARANCE.with_borrow(Clone::clone)
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_active(&self, window: WindowId) -> bool {
        self.0
            .window(window)
            .is_some_and(|w| w.accessible.get() == crate::assist::Status::Used)
    }

    #[cfg(feature = "accessibility")]
    fn update_accessibility(&mut self, window: WindowId, update: accesskit::TreeUpdate) {
        if let Some(w) = self.0.window(window) {
            w.update_accessibility(&self.0, update);
        }
    }
}
