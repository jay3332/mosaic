//! macOS 11 and later, with AppKit.
//!
//! The system runs the loop and calls the program. A run loop source stands for everything that has to be done soon.

mod cursor;
mod dialog;
mod forms;
mod keys;
pub(super) mod link;
mod menu;
mod view;
mod window;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use block2::StackBlock;
use mosaic_abi::Tap;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{
    ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability, sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply, NSColor,
    NSColorSpace, NSEvent, NSEventModifierFlags, NSEventType, NSMenuItem, NSPasteboard,
    NSPasteboardTypeString, NSResponder, NSSystemColorsDidChangeNotification, NSWorkspace,
    NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSCopying, NSNotification, NSNotificationCenter, NSObject, NSPoint,
    NSProcessInfo, NSString, NSURL, ns_string,
};

use super::run_loop::{Timer, Wake};
use super::{language, notes};
use crate::app::App;
use crate::clipboard::{Board, Content, Form, Offer, Order};
use crate::event::{Appearance, Event, Notice, RequestId, WindowState};
use crate::geometry::{Metrics, Size};
use crate::options::{
    Cursor, Dialog, Edge, Options, Presentation, TextInput, WindowId, WindowOptions,
};
use crate::reactor::{self, Item};
use crate::shell::{Backend, Error, RawWindow, Shell, Waker};
use window::Window;

/// Everything about the running program that isn't the program.
struct State {
    mtm: MainThreadMarker,
    options: Options,
    wake: Arc<Wake>,
    /// Calls the program at the time it asked for.
    timer: Timer,
    /// Draws where there are no display links.
    frames: Timer,
    quit: Cell<bool>,
    session: Cell<Session>,
    next_window: Cell<u32>,
    windows: RefCell<Vec<Rc<Window>>>,
    /// Closed ones, which the system may still be using until it is done with the event.
    closed: RefCell<Vec<Rc<Window>>>,
    /// What takes the system longer, during which it may want to call the program.
    later: RefCell<Vec<(Rc<Window>, Later)>>,
    appearance: RefCell<Appearance>,
    /// The thread that has the clipboard, once the program has used it for more than text.
    board: RefCell<Option<Board>>,
    /// Waits for the start.
    app: RefCell<Option<Box<dyn App>>>,
}

/// What the program hears of the user's session.
#[derive(Clone, Copy, PartialEq)]
enum Session {
    /// It hasn't asked.
    Unwatched,
    Watched,
    /// It has heard that this ends.
    Ended,
}

/// Something to do when the program has returned.
enum Later {
    Move,
    Minimize,
    Maximized(bool),
    Fullscreen(bool),
}

thread_local! {
    static STATE: RefCell<Option<Rc<State>>> = const { RefCell::new(None) };
}

fn state() -> Option<Rc<State>> {
    STATE.with_borrow(Clone::clone)
}

declare_class!(
    struct Application;

    // SAFETY: the application is used on the main thread, and never freed.
    unsafe impl ClassType for Application {
        #[inherits(NSResponder, NSObject)]
        type Super = NSApplication;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicApplication";
    }

    impl DeclaredClass for Application {}

    // SAFETY: the type is that of the method that is replaced.
    unsafe impl Application {
        #[method(sendEvent:)]
        fn send_event(&self, event: &NSEvent) {
            // The system keeps releases of keys to itself while Command is held.
            // SAFETY: plain queries.
            let (kind, flags) = unsafe { (event.r#type(), event.modifierFlags()) };
            if kind == NSEventType::KeyUp
                && flags.contains(NSEventModifierFlags::NSEventModifierFlagCommand)
                && let Some(window) = self.keyWindow()
            {
                window.sendEvent(event);
                return;
            }
            if kind == NSEventType::LeftMouseUp
                && let Some(state) = state()
            {
                state.windows.borrow().iter().for_each(|w| w.end_drag());
            }
            // SAFETY: the method that is replaced.
            unsafe { msg_send![super(self), sendEvent: event] }
        }
    }
);

declare_class!(
    struct Delegate;

    // SAFETY: used on the main thread, and nothing is done when it is freed.
    unsafe impl ClassType for Delegate {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicDelegate";
    }

    impl DeclaredClass for Delegate {}

    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the types are those of the protocol.
    unsafe impl NSApplicationDelegate for Delegate {
        #[method(applicationDidFinishLaunching:)]
        fn did_finish_launching(&self, _: &NSNotification) {
            let Some(state) = state() else { return };
            // Programs that aren't in a bundle would stay behind the terminal.
            activate(state.mtm);
            let app = state.app.take();
            if let Some(app) = app {
                reactor::start(app, Shell::new(Box::new(Native(state.clone()))));
            }
            state.wake.post();
        }

        #[method(applicationShouldTerminate:)]
        fn should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            // The user leaves, and a program that has asked for it saves what matters now. No window can keep the user here then.
            if let Some(state) = state()
                && state.session.get() == Session::Watched
                && is_logout()
            {
                state.session.set(Session::Ended);
                reactor::post(Item::Notice(Notice::Ending));
                if reactor::peek(|_, _| ()).is_none() {
                    // It is busy, and hears of it when it is done.
                    state.wake.post();
                    return NSApplicationTerminateReply::NSTerminateLater;
                }
                reactor::end();
                return NSApplicationTerminateReply::NSTerminateNow;
            }
            // Closing the last window ends the program, if it agrees.
            let windows = state().map(|s| s.windows.borrow().clone()).unwrap_or_default();
            if windows.is_empty() {
                return NSApplicationTerminateReply::NSTerminateNow;
            }
            windows.iter().for_each(|w| w.event(Event::CloseRequested));
            if is_logout() && state().is_some_and(|s| s.is_done()) {
                // Anything else would keep the user from leaving. `run` doesn't return then.
                reactor::end();
                return NSApplicationTerminateReply::NSTerminateNow;
            }
            NSApplicationTerminateReply::NSTerminateCancel
        }

        #[method(applicationShouldTerminateAfterLastWindowClosed:)]
        fn should_terminate_after_last_window(&self, _: &NSApplication) -> bool {
            false
        }

        #[method(applicationSupportsSecureRestorableState:)]
        fn supports_secure_state(&self, _: &NSApplication) -> bool {
            true
        }

        #[method(application:openURLs:)]
        fn open_urls(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            // SAFETY: plain queries.
            let address = |url: &NSURL| unsafe {
                if url.isFileURL() { url.path() } else { url.absoluteString() }.map(|s| s.to_string())
            };
            reactor::post(Item::Notice(Notice::Open(urls.iter().filter_map(address).collect())));
        }
    }

    unsafe impl Delegate {
        #[method(mosaicMenu:)]
        fn chosen_in_menu(&self, item: &NSMenuItem) {
            // SAFETY: a plain query.
            let number = unsafe { item.tag() };
            reactor::post(Item::Notice(Notice::Menu(number as u32)));
        }

        #[method(mosaicSettings:)]
        fn settings_changed(&self, _: &NSNotification) {
            update_appearance();
        }

        // The computer sleeps when this returns, or after 30 seconds.
        #[method(mosaicSleep:)]
        fn sleeps(&self, _: &NSNotification) {
            reactor::post(Item::Notice(Notice::Sleep));
        }

        #[method(mosaicWake:)]
        fn wakes(&self, _: &NSNotification) {
            reactor::post(Item::Notice(Notice::Wake));
        }
    }
);

/// Whether the program is being asked to end because the user logs out or switches the computer off.
fn is_logout() -> bool {
    const REASON: u32 = u32::from_be_bytes(*b"why?");
    // SAFETY: the methods have these types.
    unsafe {
        let manager: Retained<NSObject> =
            msg_send_id![class!(NSAppleEventManager), sharedAppleEventManager];
        let event: Option<Retained<NSObject>> = msg_send_id![&manager, currentAppleEvent];
        event.is_some_and(|e| {
            let reason: Option<Retained<NSObject>> =
                msg_send_id![&e, attributeDescriptorForKeyword: REASON];
            reason.is_some()
        })
    }
}

fn application(mtm: MainThreadMarker) -> Retained<NSApplication> {
    NSApplication::sharedApplication(mtm)
}

/// Brings the program to the front.
fn activate(mtm: MainThreadMarker) {
    // Its replacement only exists from macOS 14 on, and doesn't work for programs that were started from a terminal.
    #[allow(deprecated)]
    application(mtm).activateIgnoringOtherApps(true);
}

fn is_key_down(event: &NSEvent) -> bool {
    // SAFETY: a plain query.
    unsafe { event.r#type() == NSEventType::KeyDown }
}

/// Whether an event is about a button or movement of the mouse.
fn is_mouse(event: &NSEvent) -> bool {
    // SAFETY: a plain query.
    let kind = unsafe { event.r#type() };
    // Buttons, movement, and dragging; and the same for the buttons after the second.
    (1..=7).contains(&kind.0) || (25..=27).contains(&kind.0)
}

fn read_appearance(mtm: MainThreadMarker) -> Appearance {
    let app = application(mtm);
    // SAFETY: constants of the system, and plain queries.
    unsafe {
        let names = NSArray::from_vec(vec![
            NSAppearanceNameAqua.copy(),
            NSAppearanceNameDarkAqua.copy(),
        ]);
        let look = app.effectiveAppearance();
        let best = look.bestMatchFromAppearancesWithNames(&names);
        let workspace = NSWorkspace::sharedWorkspace();
        Appearance {
            dark: best.is_some_and(|b| *b == *NSAppearanceNameDarkAqua),
            reduced_motion: msg_send![&workspace, accessibilityDisplayShouldReduceMotion],
            high_contrast: msg_send![&workspace, accessibilityDisplayShouldIncreaseContrast],
            language: language().unwrap_or_else(|| "en".into()),
            accent: accent(&look),
            // The system has no such setting for all programs.
            text_scale: 1.0,
            can_hover: true,
        }
    }
}

/// The accent color, which has another shade for each appearance.
fn accent(look: &NSAppearance) -> Option<[u8; 3]> {
    let found = Cell::new(None);
    let read = StackBlock::new(|| {
        // SAFETY: plain queries, and room for each part of the color.
        unsafe {
            let color =
                NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
            found.set(color.map(|color| {
                [
                    color.redComponent(),
                    color.greenComponent(),
                    color.blueComponent(),
                ]
                .map(|part| (part * 255.0).round() as u8)
            }));
        }
    });
    // SAFETY: calls the block before it returns.
    unsafe { look.performAsCurrentDrawingAppearance(&read) };
    found.get()
}

/// The user may have changed the settings.
fn update_appearance() {
    let Some(state) = state() else { return };
    let new = read_appearance(state.mtm);
    if state.appearance.replace(new.clone()) != new {
        reactor::post(Item::Notice(Notice::Appearance));
    }
}

/// Runs the program until its last window is closed.
pub(crate) fn run(options: Options, app: Box<dyn App>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or_else(|| Error::new("not on the main thread"))?;
    // SAFETY: the first use decides about the class of the application.
    let ns: Retained<NSApplication> =
        unsafe { msg_send_id![Application::class(), sharedApplication] };
    ns.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    menu::create(mtm, &ns, &options.name);
    // SAFETY: the initializer of `NSObject`.
    let delegate: Retained<Delegate> =
        unsafe { msg_send_id![super(mtm.alloc().set_ivars(())), init] };
    ns.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // SAFETY: the method exists and takes a notification, and the delegate lives as long as the program.
    unsafe {
        let changed = ns_string!("NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification");
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserver_selector_name_object(
                &delegate,
                sel!(mosaicSettings:),
                Some(changed),
                None,
            );
        // Another accent color doesn't always come with another appearance.
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &delegate,
            sel!(mosaicSettings:),
            Some(NSSystemColorsDidChangeNotification),
            None,
        );
    }
    let state = Rc::new(State {
        mtm,
        options,
        wake: Arc::new(Wake::new(turn)),
        timer: Timer::new(),
        frames: Timer::with(turn_for_timer),
        quit: Cell::new(false),
        session: Cell::new(Session::Unwatched),
        next_window: Cell::new(0),
        windows: RefCell::new(Vec::new()),
        closed: RefCell::new(Vec::new()),
        later: RefCell::new(Vec::new()),
        appearance: RefCell::new(read_appearance(mtm)),
        board: RefCell::new(None),
        app: RefCell::new(Some(app)),
    });
    STATE.set(Some(state.clone()));
    // SAFETY: on the main thread, and only once at a time. It returns after `end_loop`.
    unsafe { ns.run() };
    reactor::end();
    notes::finish();
    drop(state.board.take());
    let windows = state.windows.take();
    windows.iter().for_each(|w| w.close());
    state.timer.set(None);
    STATE.set(None);
    Ok(())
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

extern "C-unwind" fn turn(_: *mut std::ffi::c_void) {
    if let Some(state) = state() {
        state.turn();
    }
}

extern "C-unwind" fn turn_for_timer(_: *mut std::ffi::c_void, info: *mut std::ffi::c_void) {
    turn(info);
}

impl State {
    /// Everything that is to be done soon: wakes, frames that can't wait, and the end.
    fn turn(&self) {
        self.wake.collect();
        reactor::drain();
        if self.session.get() == Session::Ended {
            // It has heard of the end now, which the system waits for.
            reactor::end();
            drop(self.board.take());
            // SAFETY: a method with this type. It doesn't return.
            unsafe { msg_send![&application(self.mtm), replyToApplicationShouldTerminate: true] }
        }
        for (window, action) in self.later.take() {
            match action {
                Later::Move => window.start_move(),
                Later::Minimize => window.minimize(),
                Later::Maximized(on) => window.set_maximized(on),
                Later::Fullscreen(on) => window.set_fullscreen(on),
            }
        }
        self.closed.take();
        if self.is_done() {
            self.end_loop();
            return;
        }
        // Drawing one may close another.
        let windows = self.windows.borrow().clone();
        for window in &windows {
            #[cfg(feature = "accessibility")]
            window.complete_accessibility();
            if let Some(time) = window.asked() {
                window.on_frame(time);
            }
            if window.due().is_some_and(|t| t <= super::now()) {
                window.draw(None);
            }
        }
        // Without display links the others get a timer.
        let next = windows
            .iter()
            .filter_map(|w| w.due())
            .filter(|t| t.is_finite())
            .reduce(f64::min);
        self.frames.set(next);
    }

    /// Only from now on, the system waits for this program before it sleeps.
    fn watch_session(&self) {
        if self.session.get() != Session::Unwatched {
            return;
        }
        self.session.set(Session::Watched);
        // SAFETY: the methods exist and take a notification, and the delegate lives as long as the program.
        unsafe {
            let app = application(self.mtm);
            let delegate: Option<Retained<NSObject>> = msg_send_id![&app, delegate];
            let Some(delegate) = delegate else { return };
            let center = NSWorkspace::sharedWorkspace().notificationCenter();
            for (name, method) in [
                (NSWorkspaceWillSleepNotification, sel!(mosaicSleep:)),
                (NSWorkspaceDidWakeNotification, sel!(mosaicWake:)),
            ] {
                center.addObserver_selector_name_object(&delegate, method, Some(name), None);
            }
        }
    }

    fn is_done(&self) -> bool {
        let started = self.app.borrow().is_none();
        self.quit.get()
            || (started && !self.options.keep_running && self.windows.borrow().is_empty())
    }

    /// Makes `run` return.
    fn end_loop(&self) {
        let app = application(self.mtm);
        app.stop(None);
        // It looks whether it should only after an event.
        // SAFETY: an event that means nothing to anybody.
        let event = unsafe {
            NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::ApplicationDefined,
                NSPoint::new(0.0, 0.0),
                NSEventModifierFlags(0),
                0.0,
                0,
                None,
                0,
                0,
                0,
            )
        };
        if let Some(event) = event {
            app.postEvent_atStart(&event, true);
        }
    }

    fn window(&self, id: WindowId) -> Option<Rc<Window>> {
        self.windows.borrow().iter().find(|w| w.id == id).cloned()
    }
}

/// The name of the program for people.
pub(super) fn name() -> String {
    state().map(|s| s.options.name.clone()).unwrap_or_default()
}

pub(crate) fn watch_session(_: &mut dyn Backend) {
    if let Some(state) = state() {
        state.watch_session();
    }
}

thread_local! {
    /// What the system calls the time in which the screen stays on.
    static AWAKE: RefCell<Option<Retained<NSObject>>> = const { RefCell::new(None) };
}

/// The system does it while a finger is on the trackpad.
pub(crate) fn tap(tap: Tap) {
    /// `NSHapticFeedbackPattern`
    const GENERIC: isize = 0;
    const ALIGNMENT: isize = 1;
    /// `NSHapticFeedbackPerformanceTimeNow`
    const NOW: usize = 1;
    let pattern = if tap == Tap::Selection {
        ALIGNMENT
    } else {
        GENERIC
    };
    // SAFETY: the class always has a performer, and the method has these types.
    unsafe {
        let performer: Retained<NSObject> =
            msg_send_id![class!(NSHapticFeedbackManager), defaultPerformer];
        let _: () = msg_send![
            &performer,
            performFeedbackPattern: pattern,
            performanceTime: NOW
        ];
    }
}

pub(crate) fn set_menus(menus: &[crate::MenuEntry], window: Option<WindowId>) {
    if let Some(state) = state() {
        menu::set(state.mtm, &application(state.mtm), menus, window);
    }
}

pub(crate) fn keep_awake(_: &mut dyn Backend, on: bool) {
    /// `NSActivityIdleDisplaySleepDisabled` and `NSActivityIdleSystemSleepDisabled`
    const SCREEN_AND_COMPUTER: u64 = 1 << 40 | 1 << 20;
    let info = NSProcessInfo::processInfo();
    AWAKE.with_borrow_mut(|awake| {
        if !on {
            if let Some(activity) = awake.take() {
                // SAFETY: the method takes what the other one has given.
                let _: () = unsafe { msg_send![&info, endActivity: &*activity] };
            }
        } else if awake.is_none() {
            let why = NSString::from_str("Shows something");
            // SAFETY: the method has these types, and gives an object that is kept until the end.
            let activity: Retained<NSObject> = unsafe {
                msg_send_id![&info, beginActivityWithOptions: SCREEN_AND_COMPUTER, reason: &*why]
            };
            *awake = Some(activity);
        }
    });
}

/// What the program asks for.
pub(crate) struct Native(Rc<State>);

impl Native {
    fn later(&self, window: WindowId, action: Later) {
        if let Some(w) = self.0.window(window) {
            self.0.later.borrow_mut().push((w, action));
            self.0.wake.post();
        }
    }
}

impl Backend for Native {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        let id = WindowId(self.0.next_window.get() + 1);
        self.0.next_window.set(id.0);
        let parent = options.parent.and_then(|p| self.0.window(p));
        let window = Window::open(
            self.0.mtm,
            id,
            options,
            parent.as_deref(),
            self.0.wake.clone(),
        )?;
        self.0.windows.borrow_mut().push(window);
        // Its first frame.
        self.0.wake.post();
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) {
        let found = self.0.window(window);
        self.0.windows.borrow_mut().retain(|w| w.id != window);
        if let Some(window) = found {
            window.close();
            self.0.closed.borrow_mut().push(window);
        }
        // It may have been the last one.
        self.0.wake.post();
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
            w.set_title(title);
        }
    }

    fn set_size(&mut self, window: WindowId, size: Size) {
        if let Some(w) = self.0.window(window) {
            w.set_size(size);
        }
    }

    fn set_limits(&mut self, window: WindowId, min: Option<Size>, max: Option<Size>) {
        if let Some(w) = self.0.window(window) {
            w.set_limits(min, max);
            w.set_size(w.metrics.get().size);
        }
    }

    fn set_maximized(&mut self, window: WindowId, on: bool) {
        self.later(window, Later::Maximized(on));
    }

    fn set_fullscreen(&mut self, window: WindowId, on: bool) {
        self.later(window, Later::Fullscreen(on));
    }

    fn minimize(&mut self, window: WindowId) {
        self.later(window, Later::Minimize);
    }

    fn focus(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            w.focus();
        }
    }

    fn start_move(&mut self, window: WindowId) {
        self.later(window, Later::Move);
    }

    fn start_resize(&mut self, window: WindowId, edge: Edge) {
        if let Some(w) = self.0.window(window) {
            w.start_resize(edge);
        }
    }

    fn request_frame(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            w.request_frame();
        }
    }

    fn set_presentation(&mut self, window: WindowId, presentation: Presentation) {
        if let Some(w) = self.0.window(window) {
            w.set_presentation(presentation);
        }
    }

    fn raw_window(&self, window: WindowId) -> Option<RawWindow> {
        self.0.window(window).map(|w| w.raw())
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
        // SAFETY: a plain query.
        let board = unsafe { NSPasteboard::generalPasteboard() };
        let text = view::text(&board);
        reactor::queue(Item::Notice(Notice::Clipboard(request, text)));
    }

    fn write_clipboard(&mut self, text: &str) {
        let board = self.0.board.borrow().clone();
        if let Some(order) = board {
            return order(Order::Offer(vec![Content::Text(text.into()).into()]));
        }
        // SAFETY: a constant of the system, and text.
        unsafe {
            let board = NSPasteboard::generalPasteboard();
            board.clearContents();
            board.setString_forType(&NSString::from_str(text), NSPasteboardTypeString);
        }
    }

    fn open_url(&mut self, url: &str) -> bool {
        // SAFETY: a valid address, which was checked to be one that only opens a browser or the like.
        unsafe {
            NSURL::URLWithString(&NSString::from_str(url))
                .is_some_and(|u| NSWorkspace::sharedWorkspace().openURL(&u))
        }
    }

    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let owner = window.and_then(|w| self.0.window(w));
        dialog::open(self.0.mtm, owner.as_ref().map(|w| w.ns()), request, &dialog);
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
