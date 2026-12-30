//! Windows 10 and later, with the Win32 API.
//!
//! One loop waits for messages and for a timer, which paces frames and wakes the program. While the user moves or resizes a window the system runs a
//! loop of its own; a window timer does the work then.

mod clipboard;
mod com;
mod dialog;
mod drop;
mod forms;
mod handler;
mod input;
mod keyboard;
mod location;
mod messages;
mod notes;
mod pacing;
mod picture;
mod places;
mod session;
mod settings;
mod single;
mod surface;
#[cfg(test)]
mod tests;
mod text;
mod window;

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use mosaic_abi::Tap;
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::App;
use crate::clipboard::{Board, Content, Form, Offer, Order};
use crate::event::{Appearance, NotAwake, Notice, RequestId, WindowState};
use crate::geometry::{Metrics, Size};
use crate::options::{
    Cursor, Dialog, Edge, Notification, Options, Presentation, TextInput, WindowId, WindowOptions,
};
use crate::reactor::{self, Item};
use crate::shell::{Backend, Error, RawWindow, Shell, Waker};
use window::Window;

/// Posted by other threads to the hidden window.
const WAKE: u32 = WM_APP;

/// What other threads have for the main one.
enum Delivery {
    Notice(Notice),
    #[cfg(feature = "accessibility")]
    Action(WindowId, Box<accesskit::ActionRequest>),
}

/// Reaches the main thread from others.
pub(crate) struct Wake {
    /// The hidden window. Handles may be used by any thread.
    window: usize,
    /// Whether the message is on its way.
    posted: AtomicBool,
    /// Whether the program asked for this call, not only the shell.
    program: AtomicBool,
    deliveries: Mutex<Vec<Delivery>>,
}

impl Wake {
    pub(crate) fn wake(&self) {
        self.program.store(true, Ordering::Release);
        self.post();
    }

    fn deliver(&self, delivery: Delivery) {
        self.deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(delivery);
        self.post();
    }

    fn post(&self) {
        if !self.posted.swap(true, Ordering::AcqRel) {
            // SAFETY: no pointers. If the window is gone it fails.
            unsafe { PostMessageW(self.window as HWND, WAKE, 0, 0) };
        }
    }

    /// Hands over what has arrived.
    fn collect(&self) {
        self.posted.store(false, Ordering::Release);
        let deliveries = std::mem::take(
            &mut *self
                .deliveries
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for delivery in deliveries {
            reactor::queue(match delivery {
                Delivery::Notice(notice) => Item::Notice(notice),
                #[cfg(feature = "accessibility")]
                Delivery::Action(window, request) => {
                    Item::Event(window, crate::Event::Accessibility(request))
                }
            });
        }
        if self.program.swap(false, Ordering::AcqRel) {
            reactor::queue(Item::Wake);
        }
    }
}

/// Everything about the running program that isn't the program. It is shared between requests of the program and calls from the system, which
/// can be nested, so nothing stays borrowed while a function of the system runs.
struct State {
    /// For what was started at its first use. Programs that never use it don't have the code to end it, either.
    finish: Cell<Option<fn()>>,
    /// The thread that has the clipboard, once the program has used it for more than text.
    board: RefCell<Option<Board>>,
    options: Options,
    wake: Arc<Wake>,
    wake_at: Cell<Option<f64>>,
    quit: Cell<bool>,
    next_window: Cell<u32>,
    windows: RefCell<Vec<Rc<Window>>>,
    appearance: RefCell<Appearance>,
    keyboard: RefCell<keyboard::Keyboard>,
}

thread_local! {
    static STATE: RefCell<Option<Rc<State>>> = const { RefCell::new(None) };
}

fn state() -> Option<Rc<State>> {
    STATE.with_borrow(Clone::clone)
}

/// Text for the system.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().filter(|&c| c != 0).chain([0]).collect()
}

/// Text from the system, up to a zero.
fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// The user's first language.
pub(crate) fn language() -> Option<String> {
    settings::language()
}

/// Milliseconds on the performance counter.
pub(crate) fn now() -> f64 {
    from_counter(counter())
}

fn counter() -> i64 {
    let mut count = 0;
    // SAFETY: valid for writing. It can't fail since Windows XP.
    unsafe { QueryPerformanceCounter(&raw mut count) };
    count
}

fn from_counter(count: i64) -> f64 {
    count as f64 / frequency() * 1000.0
}

/// Counts per second.
fn frequency() -> f64 {
    static FREQUENCY: OnceLock<f64> = OnceLock::new();
    *FREQUENCY.get_or_init(|| {
        let mut frequency = 0;
        // SAFETY: as for the counter.
        unsafe { QueryPerformanceFrequency(&raw mut frequency) };
        (frequency as f64).max(1.0)
    })
}

/// When the message that is being handled was sent.
fn message_time() -> f64 {
    // SAFETY: no arguments.
    let (sent, tick) = unsafe { (GetMessageTime() as u32, GetTickCount()) };
    let age = tick.wrapping_sub(sent);
    // Messages that were sent by a function have the time of an earlier one, or none.
    now() - if age < 10_000 { f64::from(age) } else { 0.0 }
}

/// Runs the program until its last window is closed.
pub(crate) fn run(options: Options, app: Box<dyn App>) -> Result<(), Error> {
    // SAFETY: called before there are windows. Fails when the manifest has decided already.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if !options.id.is_empty() {
        // SAFETY: a string that ends with zero.
        unsafe { SetCurrentProcessExplicitAppUserModelID(wide(&options.id).as_ptr()) };
    }
    if single::is_elsewhere(&options) {
        return Ok(());
    }
    window::register()?;
    let helper = create_helper()?;
    let state = Rc::new(State {
        finish: Cell::new(None),
        board: RefCell::new(None),
        options,
        wake: Arc::new(Wake {
            window: helper as usize,
            posted: AtomicBool::new(false),
            program: AtomicBool::new(false),
            deliveries: Mutex::new(Vec::new()),
        }),
        wake_at: Cell::new(None),
        quit: Cell::new(false),
        next_window: Cell::new(0),
        windows: RefCell::new(Vec::new()),
        appearance: RefCell::new(settings::appearance()),
        keyboard: RefCell::new(keyboard::Keyboard::default()),
    });
    STATE.set(Some(state.clone()));
    reactor::start(app, Shell::new(Box::new(Native(state.clone()))));
    single::listen(&state.options);
    turn_until_done(&state);
    single::end();
    reactor::end();
    if let Some(finish) = state.finish.take() {
        finish();
    }
    drop(state.board.take());
    let windows = state.windows.take();
    windows.iter().for_each(|w| w.destroy());
    // SAFETY: our window, on its thread.
    unsafe { DestroyWindow(helper) };
    STATE.set(None);
    Ok(())
}

fn turn_until_done(state: &Rc<State>) {
    let timer = create_timer();
    loop {
        // SAFETY: a message is plain data, and valid for writing.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
        state.turn();
        if state.quit.get() || (!state.options.keep_running && state.windows.borrow().is_empty()) {
            return;
        }
        let deadline = state.deadline();
        let count = u32::from(deadline.is_some());
        if let Some(deadline) = deadline {
            // Relative, in steps of 100 ns.
            let due = -(((deadline - now()) * 10_000.0) as i64).max(1);
            // SAFETY: the timer is ours and the time valid for reading.
            unsafe { SetWaitableTimer(timer, &raw const due, 0, None, null(), 0) };
        }
        // SAFETY: the timer is valid and only counted when it is set. Messages that were seen but not handled end the wait, too.
        unsafe {
            MsgWaitForMultipleObjectsEx(
                count,
                &raw const timer,
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
    }
}

/// A timer that is exact enough for frames, if the system has one (since 2018).
fn create_timer() -> HANDLE {
    // SAFETY: no pointers but the empty ones.
    unsafe {
        let timer = CreateWaitableTimerExW(
            null(),
            null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        );
        if timer.is_null() {
            CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS)
        } else {
            timer
        }
    }
}

impl State {
    /// Everything that is due apart from messages: the program's timer, and frames.
    fn turn(&self) {
        if self.wake_at.get().is_some_and(|t| t <= now()) {
            self.wake_at.set(None);
            reactor::queue(Item::Wake);
        }
        reactor::drain();
        // Drawing one may close another.
        let windows = self.windows.borrow().clone();
        for window in windows {
            #[cfg(feature = "accessibility")]
            window.complete_accessibility();
            if window.frame_time().is_some_and(|t| t <= now()) {
                window.draw();
            }
        }
    }

    /// When something is due next.
    fn deadline(&self) -> Option<f64> {
        let windows = self.windows.borrow();
        let frames = windows.iter().filter_map(|w| w.frame_time());
        frames.chain(self.wake_at.get()).reduce(f64::min)
    }

    fn window(&self, id: WindowId) -> Option<Rc<Window>> {
        self.windows.borrow().iter().find(|w| w.id == id).cloned()
    }

    /// The user may have changed the settings.
    fn update_appearance(&self) {
        let new = settings::appearance();
        if *self.appearance.borrow() != new {
            let dark = new.dark;
            *self.appearance.borrow_mut() = new;
            let windows = self.windows.borrow().clone();
            windows.iter().for_each(|w| w.set_dark(dark));
            reactor::post(Item::Notice(Notice::Appearance));
        }
    }
}

/// The hidden window that messages for the whole program go to.
fn create_helper() -> Result<HWND, Error> {
    create_hidden("MosaicHelper", helper_procedure, HWND_MESSAGE)
}

/// A window that nobody sees.
fn create_hidden(
    class: &str,
    procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    parent: HWND,
) -> Result<HWND, Error> {
    let name = wide(class);
    // SAFETY: the class and the strings are valid, and the procedure has the right type.
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&raw const class);
        CreateWindowExW(
            0,
            name.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(last_error("no window can be created"));
    }
    Ok(window)
}

/// # Safety
/// Only for the system to call.
unsafe extern "system" fn helper_procedure(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if message == WAKE {
        if let Some(state) = state() {
            state.wake.collect();
            reactor::drain();
        }
        return 0;
    }
    // SAFETY: the arguments are the system's own.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn last_error(what: &str) -> Error {
    Error::new(format!("{what}: {}", std::io::Error::last_os_error()))
}

pub(crate) fn watch_session(_: &mut dyn Backend) {
    session::watch();
}

/// There is nothing for it.
pub(crate) fn tap(_: Tap) {}

pub(crate) fn keep_awake(_: &mut dyn Backend, on: bool) {
    let wanted = if on {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: only flags. It holds for this thread, which lives as long as the program.
    let before = unsafe { SetThreadExecutionState(wanted) };
    if on && before == 0 {
        reactor::queue(Item::Notice(Notice::NotAwake(NotAwake::Refused)));
    }
}

/// The system has no place for the reason.
pub(crate) fn ask_location(_: &mut dyn Backend, _exact: bool, _: &str) {
    location::ask();
}

pub(crate) fn locate(_: &mut dyn Backend, exact: Option<bool>) {
    location::locate(exact);
}

/// Shows it, or shows it instead of the one that has the number already.
pub(crate) fn show_notification(
    _: &mut dyn Backend,
    request: RequestId,
    notification: Notification,
) {
    notes::show(request, notification);
}

pub(crate) fn withdraw_notification(_: &mut dyn Backend, request: RequestId) {
    notes::withdraw(request);
}

pub(crate) fn plan_notification(
    _: &mut dyn Backend,
    request: RequestId,
    name: &str,
    at: std::time::SystemTime,
    notification: Notification,
) {
    notes::plan(request, name, at, notification);
}

pub(crate) fn withdraw_planned(_: &mut dyn Backend, name: &str) {
    notes::withdraw_planned(name);
}

pub(crate) fn hear_places(_: &mut dyn Backend) {
    notes::hear_places();
}

pub(crate) fn offer_clipboard(_: &mut dyn Backend, offers: Vec<Offer>) {
    order(Order::Offer(offers));
}

pub(crate) fn clipboard_forms(_: &mut dyn Backend, request: RequestId) {
    order(Order::Forms(request));
}

pub(crate) fn read_clipboard_as(_: &mut dyn Backend, request: RequestId, form: Form) {
    order(Order::Read(request, form));
}

fn order(order: Order) {
    if let Some(state) = state() {
        forms::order(&state, order);
    }
}

/// What the program asks for.
pub(crate) struct Native(Rc<State>);

impl Backend for Native {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        let id = WindowId(self.0.next_window.get() + 1);
        self.0.next_window.set(id.0);
        let parent = options.parent.and_then(|p| self.0.window(p));
        let dark = self.0.appearance.borrow().dark;
        let window = Window::open(id, options, parent.as_deref(), dark)?;
        self.0.windows.borrow_mut().push(window.clone());
        window.prepare();
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) {
        let found = self.0.window(window);
        self.0.windows.borrow_mut().retain(|w| w.id != window);
        if let Some(window) = found {
            window.destroy();
        }
    }

    fn windows(&self) -> Vec<WindowId> {
        self.0.windows.borrow().iter().map(|w| w.id).collect()
    }

    fn metrics(&self, window: WindowId) -> Option<Metrics> {
        self.0.window(window).map(|w| w.metrics.get())
    }

    fn state(&self, window: WindowId) -> WindowState {
        self.0
            .window(window)
            .map(|w| w.state.get())
            .unwrap_or_default()
    }

    fn set_title(&mut self, window: WindowId, title: &str) {
        if let Some(w) = self.0.window(window) {
            // SAFETY: the string ends with zero.
            unsafe { SetWindowTextW(w.handle, wide(title).as_ptr()) };
        }
    }

    fn set_size(&mut self, window: WindowId, size: Size) {
        if let Some(w) = self.0.window(window) {
            w.set_size(size);
        }
    }

    fn set_limits(&mut self, window: WindowId, min: Option<Size>, max: Option<Size>) {
        if let Some(w) = self.0.window(window) {
            w.limits.set((min, max));
            // The system asks for the limits again when it is moved.
            w.set_size(w.metrics.get().size);
        }
    }

    fn set_maximized(&mut self, window: WindowId, on: bool) {
        if let Some(w) = self.0.window(window) {
            w.set_maximized(on);
        }
    }

    fn set_fullscreen(&mut self, window: WindowId, on: bool) {
        if let Some(w) = self.0.window(window) {
            w.set_fullscreen(on);
        }
    }

    fn minimize(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            // SAFETY: the window exists.
            unsafe { ShowWindow(w.handle, SW_MINIMIZE) };
        }
    }

    fn focus(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            // SAFETY: the window exists. Unless we are in front, the button in the task bar flashes instead.
            unsafe {
                if IsIconic(w.handle) != 0 {
                    ShowWindow(w.handle, SW_RESTORE);
                }
                SetForegroundWindow(w.handle);
            }
        }
    }

    fn start_move(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            w.drag(SC_MOVE | HTCAPTION);
        }
    }

    fn start_resize(&mut self, window: WindowId, edge: Edge) {
        let which = match edge {
            Edge::Left => WMSZ_LEFT,
            Edge::Right => WMSZ_RIGHT,
            Edge::Top => WMSZ_TOP,
            Edge::TopLeft => WMSZ_TOPLEFT,
            Edge::TopRight => WMSZ_TOPRIGHT,
            Edge::Bottom => WMSZ_BOTTOM,
            Edge::BottomLeft => WMSZ_BOTTOMLEFT,
            Edge::BottomRight => WMSZ_BOTTOMRIGHT,
        };
        if let Some(w) = self.0.window(window) {
            w.drag(SC_SIZE | which);
        }
    }

    fn request_frame(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            w.wants_frame.set(true);
        }
    }

    fn set_presentation(&mut self, window: WindowId, presentation: Presentation) {
        if let Some(w) = self.0.window(window) {
            w.set_presentation(presentation);
        }
    }

    fn raw_window(&self, window: WindowId) -> Option<RawWindow> {
        self.0.window(window)?.raw()
    }

    fn wake_at(&mut self, time: Option<f64>) {
        self.0.wake_at.set(time);
    }

    fn waker(&self) -> Waker {
        Waker(self.0.wake.clone())
    }

    fn quit(&mut self) {
        self.0.quit.set(true);
        // Ends the wait, and a loop of the system's.
        self.0.wake.post();
    }

    fn set_cursor(&mut self, window: WindowId, cursor: Cursor) {
        if let Some(w) = self.0.window(window) {
            w.set_cursor(cursor);
        }
    }

    fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>) {
        if let Some(w) = self.0.window(window) {
            w.set_text_input(input);
        }
    }

    fn read_clipboard(&mut self, request: RequestId) {
        let board = self.0.board.borrow().clone();
        if let Some(order) = board {
            return order(Order::Text(request));
        }
        let text = clipboard::read(self.0.wake.window as HWND);
        reactor::queue(Item::Notice(Notice::Clipboard(request, text)));
    }

    fn write_clipboard(&mut self, text: &str) {
        let board = self.0.board.borrow().clone();
        if let Some(order) = board {
            return order(Order::Offer(vec![Content::Text(text.into()).into()]));
        }
        clipboard::write(self.0.wake.window as HWND, text);
    }

    fn open_url(&mut self, url: &str) -> bool {
        // SAFETY: strings that end with zero. The address was checked to be one that only opens a browser or the like.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                wide("open").as_ptr(),
                wide(url).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        result as usize > 32
    }

    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let owner = window
            .and_then(|w| self.0.window(w))
            .map_or(0, |w| w.handle as usize);
        let wake = self.0.wake.clone();
        std::thread::spawn(move || {
            let files = dialog::run(owner as HWND, &dialog);
            wake.deliver(Delivery::Notice(Notice::Dialog(request, files)));
        });
    }

    fn appearance(&self) -> Appearance {
        self.0.appearance.borrow().clone()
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
            w.update_accessibility(update);
        }
    }
}
