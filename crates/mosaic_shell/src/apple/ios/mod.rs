//! iOS and iPadOS 14 and later, with UIKit.
//!
//! The system runs the program, and there is one window. With a scene manifest in `Info.plist` the system gives the program a scene for it, which
//! newer ones insist on; without one the window is made at the start.

mod dialog;
mod drop;
mod forms;
pub(super) mod link;
mod menu;
#[cfg(not(feature = "accessibility"))]
mod places;
mod text;
mod view;
mod window;

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void};
use std::rc::Rc;
use std::sync::Arc;

use mosaic_abi::Tap;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject};
use objc2::{
    ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability, sel,
};
use objc2_foundation::{
    CGRect, MainThreadMarker, NSBundle, NSDictionary, NSNotification, NSNotificationCenter,
    NSNumber, NSObject, NSSet, NSString, NSURL, ns_string,
};
use objc2_ui_kit::{
    UIApplication, UIApplicationDelegate, UIApplicationDidBecomeActiveNotification,
    UIApplicationDidEnterBackgroundNotification, UIApplicationDidReceiveMemoryWarningNotification,
    UIApplicationOpenURLOptionsKey, UIApplicationWillEnterForegroundNotification,
    UIApplicationWillResignActiveNotification, UICommand, UIFont, UIFontTextStyleBody,
    UIMenuBuilder, UIOpenURLContext, UIPasteboard, UIResponder, UIScene, UISceneConfiguration,
    UISceneConnectionOptions, UISceneDelegate, UISceneSession, UITraitEnvironment,
    UIUserInterfaceStyle, UIWindowScene, UIWindowSceneDelegate,
};

use super::language;
use super::run_loop::{Timer, Wake};
use crate::app::App;
use crate::clipboard::{Form, Offer};
use crate::event::{Appearance, Event, Key, Notice, RequestId, WindowState, text_scale};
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
    /// Repeats the key that is held.
    repeat: Timer,
    held: RefCell<Option<(WindowId, Key)>>,
    quit: Cell<bool>,
    next_window: Cell<u32>,
    window: RefCell<Option<Rc<Window>>>,
    /// What the system shows windows in, if the program can deal with it.
    scene: RefCell<Option<Retained<UIWindowScene>>>,
    pickers: RefCell<Vec<Retained<dialog::Picker>>>,
    /// In the background, as far as the program knows.
    suspended: Cell<bool>,
    appearance: RefCell<Appearance>,
    /// Waits for the start.
    app: RefCell<Option<Box<dyn App>>>,
}

thread_local! {
    static STATE: RefCell<Option<Rc<State>>> = const { RefCell::new(None) };
}

fn state() -> Option<Rc<State>> {
    STATE.with_borrow(Clone::clone)
}

declare_class!(
    struct Delegate;

    // SAFETY: used on the main thread, and nothing is done when it is freed.
    unsafe impl ClassType for Delegate {
        #[inherits(NSObject)]
        type Super = UIResponder;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicDelegate";
    }

    impl DeclaredClass for Delegate {}

    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the types are those of the protocol.
    unsafe impl UIApplicationDelegate for Delegate {
        #[method(application:didFinishLaunchingWithOptions:)]
        fn did_finish_launching(&self, _: &UIApplication, _: Option<&NSDictionary>) -> bool {
            self.observe();
            // SAFETY: a plain query.
            let manifest = unsafe {
                NSBundle::mainBundle().objectForInfoDictionaryKey(ns_string!("UIApplicationSceneManifest"))
            };
            if manifest.is_none()
                && let Some(state) = state()
            {
                state.start();
            }
            true
        }

        #[method_id(application:configurationForConnectingSceneSession:options:)]
        fn configuration(
            &self,
            _: &UIApplication,
            session: &UISceneSession,
            _: &UISceneConnectionOptions,
        ) -> Retained<UISceneConfiguration> {
            // SAFETY: the class implements the protocol for delegates of scenes.
            unsafe {
                let mtm = MainThreadMarker::from(self);
                let new = UISceneConfiguration::initWithName_sessionRole(mtm.alloc(), None, &session.role());
                new.setDelegateClass(Some(SceneDelegate::class()));
                new
            }
        }

        #[method(application:openURL:options:)]
        fn open_url(
            &self,
            _: &UIApplication,
            url: &NSURL,
            _: &NSDictionary<UIApplicationOpenURLOptionsKey, AnyObject>,
        ) -> bool {
            opened(vec![address(url)]);
            true
        }
    }

    unsafe impl Delegate {
        #[method(mosaicNotification:)]
        fn notified(&self, notification: &NSNotification) {
            if let Some(state) = state() {
                state.on_notification(notification);
            }
        }

        #[method(buildMenuWithBuilder:)]
        fn build_menu(&self, builder: &ProtocolObject<dyn UIMenuBuilder>) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), buildMenuWithBuilder: builder] };
            menu::build(MainThreadMarker::from(self), builder);
        }

        #[method(mosaicMenu:)]
        fn chosen_in_menu(&self, command: &UICommand) {
            // The program has heard the keys of it already, and done what they do.
            let is_heard = |state: Rc<State>| {
                let held = state.held.borrow();
                held.as_ref().is_some_and(|(_, key)| key.shortcut)
            };
            if state().is_some_and(is_heard) {
                return;
            }
            // SAFETY: `menu` puts a number there.
            let number: Option<Retained<NSNumber>> =
                unsafe { command.propertyList().map(|list| Retained::cast(list)) };
            if let Some(number) = number {
                reactor::post(Item::Notice(Notice::Menu(number.as_u32())));
            }
        }
    }
);

declare_class!(
    struct SceneDelegate;

    // SAFETY: as above.
    unsafe impl ClassType for SceneDelegate {
        #[inherits(NSObject)]
        type Super = UIResponder;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicSceneDelegate";
    }

    impl DeclaredClass for SceneDelegate {}

    unsafe impl NSObjectProtocol for SceneDelegate {}

    // SAFETY: the types are those of the protocol.
    unsafe impl UISceneDelegate for SceneDelegate {
        #[method(scene:willConnectToSession:options:)]
        fn will_connect(&self, scene: &UIScene, _: &UISceneSession, options: &UISceneConnectionOptions) {
            let Some(state) = state() else { return };
            if !scene.is_kind_of::<UIWindowScene>() {
                return;
            }
            // SAFETY: just checked. It is retained by the result.
            let scene = unsafe { Retained::retain(std::ptr::from_ref(scene).cast::<UIWindowScene>().cast_mut()) };
            state.scene.replace(scene.clone());
            let window = state.window.borrow().clone();
            match (window, scene) {
                // The system had taken it away to save memory.
                (Some(window), Some(scene)) => window.move_to(&scene),
                _ => state.start(),
            }
            // It is said to be always there, but without addresses it isn't.
            // SAFETY: a plain query with this type.
            let urls: Option<Retained<NSSet<UIOpenURLContext>>> =
                unsafe { msg_send_id![options, URLContexts] };
            if let Some(urls) = urls {
                open_contexts(&urls);
            }
            if let Some(hear) = super::notes::STARTED_FOR.get() {
                // SAFETY: the same.
                let response: Option<Retained<AnyObject>> =
                    unsafe { msg_send_id![options, notificationResponse] };
                if let Some(response) = response {
                    hear(&response);
                }
            }
        }

        #[method(sceneDidDisconnect:)]
        fn did_disconnect(&self, _: &UIScene) {
            if let Some(state) = state() {
                state.scene.take();
            }
        }

        #[method(scene:openURLContexts:)]
        fn open_urls(&self, _: &UIScene, urls: &NSSet<UIOpenURLContext>) {
            open_contexts(urls);
        }
    }

    // SAFETY: nothing of it is needed.
    unsafe impl UIWindowSceneDelegate for SceneDelegate {}
);

fn address(url: &NSURL) -> String {
    // SAFETY: plain queries.
    let text = unsafe {
        if url.isFileURL() {
            url.path()
        } else {
            url.absoluteString()
        }
    };
    text.map(|t| t.to_string()).unwrap_or_default()
}

fn open_contexts(contexts: &NSSet<UIOpenURLContext>) {
    // SAFETY: a plain query.
    let url = |c: &UIOpenURLContext| unsafe { c.URL() };
    opened(contexts.iter().map(|c| address(&url(c))).collect());
}

fn opened(addresses: Vec<String>) {
    if !addresses.is_empty() {
        reactor::post(Item::Notice(Notice::Open(addresses)));
    }
}

// These are functions rather than methods of a class.
unsafe extern "C-unwind" {
    fn UIApplicationMain(
        argc: c_int,
        argv: *mut *mut c_char,
        app: *const NSString,
        delegate: *const NSString,
    ) -> c_int;
    fn UIAccessibilityIsReduceMotionEnabled() -> Bool;
    fn UIAccessibilityDarkerSystemColorsEnabled() -> Bool;
}

impl Delegate {
    /// Asks to hear what happens to the program.
    fn observe(&self) {
        // SAFETY: names of notifications. The method exists and takes one, and this object is never freed.
        unsafe {
            let center = NSNotificationCenter::defaultCenter();
            for name in [
                UIApplicationDidEnterBackgroundNotification,
                UIApplicationWillEnterForegroundNotification,
                UIApplicationDidBecomeActiveNotification,
                UIApplicationWillResignActiveNotification,
                UIApplicationDidReceiveMemoryWarningNotification,
                ns_string!("UIKeyboardWillChangeFrameNotification"),
                ns_string!("UIKeyboardWillHideNotification"),
                ns_string!("UIAccessibilityReduceMotionStatusDidChangeNotification"),
                ns_string!("UIAccessibilityDarkerSystemColorsStatusDidChangeNotification"),
            ] {
                center.addObserver_selector_name_object(
                    self,
                    sel!(mosaicNotification:),
                    Some(name),
                    None,
                );
            }
        }
    }
}

/// Runs the program. Never returns.
pub(crate) fn run(options: Options, app: Box<dyn App>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or_else(|| Error::new("not on the main thread"))?;
    let state = Rc::new(State {
        mtm,
        options,
        wake: Arc::new(Wake::new(turn)),
        timer: Timer::new(),
        repeat: Timer::with(repeat_held),
        held: RefCell::new(None),
        quit: Cell::new(false),
        next_window: Cell::new(0),
        window: RefCell::new(None),
        scene: RefCell::new(None),
        pickers: RefCell::new(Vec::new()),
        suspended: Cell::new(false),
        appearance: RefCell::default(),
        app: RefCell::new(Some(app)),
    });
    STATE.set(Some(state));
    // The system finds it by its name.
    let delegate = NSString::from_str(Delegate::class().name());
    // SAFETY: on the main thread, and the class implements the protocol for delegates.
    unsafe {
        UIApplicationMain(
            0,
            std::ptr::null_mut(),
            std::ptr::null(),
            &raw const *delegate,
        )
    };
    Err(Error::new("the system didn't start the program"))
}

extern "C-unwind" fn turn(_: *mut c_void) {
    if let Some(state) = state() {
        state.turn();
    }
}

extern "C-unwind" fn repeat_held(_: *mut c_void, _: *mut c_void) {
    /// The time between two repetitions, in milliseconds.
    const INTERVAL: f64 = 1000.0 / 30.0;
    let Some(state) = state() else { return };
    let held = state.held.borrow().clone();
    if let Some((window, key)) = held {
        state.repeat.set(Some(super::now() + INTERVAL));
        let time = super::now();
        reactor::post(Item::Event(
            window,
            Event::Key(Key {
                repeat: true,
                time,
                ..key
            }),
        ));
    }
}

/// A key is held from now on, or none is. The system repeats only those that go to its text system.
fn repeat(held: Option<(WindowId, Key)>) {
    /// The time before the first repetition.
    const DELAY: f64 = 400.0;
    if let Some(state) = state() {
        state
            .repeat
            .set(held.as_ref().map(|_| super::now() + DELAY));
        state.held.replace(held);
    }
}

/// The user may have changed the settings.
fn update_appearance() {
    let Some(state) = state() else { return };
    let new = state.read_appearance();
    if state.appearance.replace(new.clone()) != new {
        reactor::post(Item::Notice(Notice::Appearance));
    }
}

fn forget_picker(picker: &dialog::Picker) {
    let Some(state) = state() else { return };
    let found = state
        .pickers
        .borrow()
        .iter()
        .position(|p| std::ptr::eq(&raw const **p, picker));
    if let Some(i) = found {
        // It is still being used, so it goes a little later.
        let picker = state.pickers.borrow_mut().swap_remove(i);
        let _ = Retained::autorelease_ptr(picker);
    }
}

impl State {
    fn start(self: &Rc<Self>) {
        self.appearance.replace(self.read_appearance());
        let app = self.app.take();
        if let Some(app) = app {
            reactor::start(app, Shell::new(Box::new(Native(self.clone()))));
        }
        // The first frame, before the system shows the window.
        self.turn();
    }

    /// Everything that is to be done soon: wakes, frames that can't wait, and the end.
    fn turn(&self) {
        self.wake.collect();
        drop::collect();
        reactor::drain();
        let started = self.app.borrow().is_none();
        let window = self.window.borrow().clone();
        if self.quit.get() || (started && window.is_none() && !self.options.keep_running) {
            // There is no other way.
            reactor::end();
            std::process::exit(0);
        }
        if let Some(window) = window {
            #[cfg(feature = "accessibility")]
            window.complete_accessibility();
            if window.is_due() {
                window.draw(None);
            }
        }
    }

    fn read_appearance(&self) -> Appearance {
        /// The size of text to read, unless the user has chosen another one.
        const USUAL: f64 = 17.0;
        // SAFETY: plain queries.
        unsafe {
            let window = self.window.borrow().clone();
            let traits = match &window {
                Some(window) => window.view.traitCollection(),
                None => {
                    #[allow(deprecated)]
                    let screen = objc2_ui_kit::UIScreen::mainScreen(self.mtm);
                    screen.traitCollection()
                }
            };
            let font = UIFont::preferredFontForTextStyle_compatibleWithTraitCollection(
                UIFontTextStyleBody,
                Some(&traits),
            );
            Appearance {
                dark: traits.userInterfaceStyle() == UIUserInterfaceStyle::Dark,
                reduced_motion: UIAccessibilityIsReduceMotionEnabled().as_bool(),
                high_contrast: UIAccessibilityDarkerSystemColorsEnabled().as_bool(),
                language: language().unwrap_or_else(|| "en".into()),
                // Each program has an accent color of its own.
                accent: None,
                text_scale: text_scale((font.pointSize() / USUAL) as f32),
                ..Appearance::default()
            }
        }
    }

    fn on_notification(&self, notification: &NSNotification) {
        // SAFETY: plain queries.
        let name = unsafe { notification.name() }.to_string();
        let window = self.window.borrow().clone();
        match name.as_str() {
            "UIApplicationDidEnterBackgroundNotification" => {
                if let Some(w) = window {
                    w.set_hidden(true);
                }
                self.suspended.set(true);
                reactor::post(Item::Notice(Notice::Suspended));
            }
            "UIApplicationWillEnterForegroundNotification" => {
                // It also comes when the program starts.
                if self.suspended.replace(false) {
                    reactor::post(Item::Notice(Notice::Resumed));
                }
                if let Some(w) = window {
                    w.set_hidden(false);
                }
                update_appearance();
            }
            "UIApplicationDidBecomeActiveNotification" => {
                if let Some(w) = window {
                    w.on_focus(true);
                }
            }
            "UIApplicationWillResignActiveNotification" => {
                if let Some(w) = window {
                    w.on_focus(false);
                }
            }
            "UIApplicationDidReceiveMemoryWarningNotification" => {
                reactor::post(Item::Notice(Notice::LowMemory))
            }
            "UIKeyboardWillHideNotification" => {
                if let Some(w) = window {
                    w.set_keyboard(None);
                }
            }
            "UIKeyboardWillChangeFrameNotification" => {
                // SAFETY: the value for this key is a rectangle.
                let place = unsafe {
                    let info = notification.userInfo();
                    let key = ns_string!("UIKeyboardFrameEndUserInfoKey");
                    let value: Option<Retained<AnyObject>> =
                        info.and_then(|i| msg_send_id![&i, objectForKey: key]);
                    value.map(|v| -> CGRect { msg_send![&v, CGRectValue] })
                };
                if let (Some(w), Some(place)) = (window, place) {
                    w.set_keyboard(Some(place));
                }
            }
            _ => update_appearance(),
        }
    }

    fn window(&self, id: WindowId) -> Option<Rc<Window>> {
        self.window.borrow().clone().filter(|w| w.id == id)
    }
}

/// The system tells nothing about it but what is `Suspended` here.
pub(crate) fn watch_session(_: &mut dyn Backend) {}

pub(crate) fn tap(tap: Tap) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    // SAFETY: the classes are there on every system that this runs on, `new` gives an object, and the methods have these types.
    unsafe {
        match tap {
            Tap::Selection => {
                let made: Retained<AnyObject> =
                    msg_send_id![class!(UISelectionFeedbackGenerator), new];
                let _: () = msg_send![&made, selectionChanged];
            }
            Tap::Impact => {
                let made: Retained<AnyObject> =
                    msg_send_id![class!(UIImpactFeedbackGenerator), new];
                let _: () = msg_send![&made, impactOccurred];
            }
            Tap::Success | Tap::Warning | Tap::Error => {
                let made: Retained<AnyObject> =
                    msg_send_id![class!(UINotificationFeedbackGenerator), new];
                // `UINotificationFeedbackType` has the three in this order, from 0 on.
                let kind = tap as isize - Tap::Success as isize;
                let _: () = msg_send![&made, notificationOccurred: kind];
            }
        }
    }
}

pub(crate) fn keep_awake(_: &mut dyn Backend, on: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = UIApplication::sharedApplication(mtm);
        // SAFETY: the method takes a boolean.
        let _: () = unsafe { msg_send![&app, setIdleTimerDisabled: Bool::new(on)] };
    }
}

pub(crate) fn offer_clipboard(_: &mut dyn Backend, offers: Vec<Offer>) {
    forms::offer(offers);
}

pub(crate) fn clipboard_forms(_: &mut dyn Backend, request: RequestId) {
    forms::list(request);
}

pub(crate) fn read_clipboard_as(_: &mut dyn Backend, request: RequestId, form: Form) {
    forms::read(request, form);
}

/// What the program asks for. What isn't here doesn't exist on these systems: sizes, positions, and the like are up to the user.
pub(crate) struct Native(Rc<State>);

impl Backend for Native {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        if self.0.window.borrow().is_some() {
            return Err(Error::new("there is only one window on this system"));
        }
        let id = WindowId(self.0.next_window.get() + 1);
        self.0.next_window.set(id.0);
        let scene = self.0.scene.borrow().clone();
        let window = Window::open(
            self.0.mtm,
            id,
            &options,
            scene.as_deref(),
            self.0.wake.clone(),
        );
        window.set_title(&options.title);
        window.set_limits(options.min_size, options.max_size);
        self.0.window.replace(Some(window));
        // Its first frame.
        self.0.wake.post();
        Ok(id)
    }

    fn close_window(&mut self, window: WindowId) {
        if let Some(w) = self.0.window(window) {
            self.0.window.take();
            w.close();
        }
        self.0.wake.post();
    }

    fn windows(&self) -> Vec<WindowId> {
        self.0.window.borrow().iter().map(|w| w.id).collect()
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

    fn set_size(&mut self, _: WindowId, _: Size) {}

    fn set_limits(&mut self, window: WindowId, min: Option<Size>, max: Option<Size>) {
        if let Some(w) = self.0.window(window) {
            w.set_limits(min, max);
        }
    }

    fn set_maximized(&mut self, _: WindowId, _: bool) {}

    fn set_fullscreen(&mut self, window: WindowId, on: bool) {
        if let Some(w) = self.0.window(window) {
            w.set_fullscreen(on);
        }
    }

    fn minimize(&mut self, _: WindowId) {}

    fn focus(&mut self, _: WindowId) {}

    fn start_move(&mut self, _: WindowId) {}

    fn start_resize(&mut self, _: WindowId, _: Edge) {}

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

    fn set_cursor(&mut self, _: WindowId, _: Cursor) {}

    fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>) {
        if let Some(w) = self.0.window(window) {
            w.set_text_input(input);
        }
    }

    fn read_clipboard(&mut self, request: RequestId) {
        // SAFETY: a plain query. The system may ask the user, and waits for that.
        let text = unsafe { UIPasteboard::generalPasteboard().string() }.map(|t| t.to_string());
        reactor::queue(Item::Notice(Notice::Clipboard(request, text)));
    }

    fn write_clipboard(&mut self, text: &str) {
        // SAFETY: plain text.
        unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(text))) };
    }

    fn open_url(&mut self, url: &str) -> bool {
        // SAFETY: a valid address, which was checked to be one that only opens a browser or the like.
        unsafe {
            let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
                return false;
            };
            let app = UIApplication::sharedApplication(self.0.mtm);
            app.openURL_options_completionHandler(&url, &NSDictionary::new(), None);
        }
        true
    }

    fn open_dialog(&mut self, _: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let window = self.0.window.borrow().clone();
        let picker = window.and_then(|w| dialog::open(self.0.mtm, &w.controller, request, &dialog));
        match picker {
            Some(picker) => self.0.pickers.borrow_mut().push(picker),
            None => reactor::queue(Item::Notice(Notice::Dialog(request, Vec::new()))),
        }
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

pub(crate) fn set_menus(menus: &[crate::MenuEntry], _: Option<WindowId>) {
    if let Some(state) = state() {
        menu::set(state.mtm, menus);
    }
}
