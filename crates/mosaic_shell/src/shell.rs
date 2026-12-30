//! What a program can ask the system for.

use std::fmt;

use mosaic_abi::Address;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::clipboard::{Form, Offer};
#[cfg(any(windows, target_vendor = "apple", target_os = "android"))]
use crate::event::Notice;
use crate::event::{Appearance, RequestId, WindowState};
use crate::geometry::{Metrics, Size};
use crate::options::{
    Cursor, Dialog, Edge, Notification, Presentation, TextInput, WindowId, WindowOptions,
};
use crate::platform;
#[cfg(any(windows, target_vendor = "apple", target_os = "android"))]
use crate::reactor::{self, Item};

/// Why something didn't work, in words for a log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub(crate) String);

impl Error {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A window as a GPU library wants it. It is valid until the window is closed, and on phones until
/// [`Notice::Suspended`](crate::Notice::Suspended).
#[derive(Clone, Copy, Debug)]
pub struct RawWindow {
    /// The window.
    pub window: RawWindowHandle,
    /// The connection to the display.
    pub display: RawDisplayHandle,
}

/// Wakes the program from any thread: [`App::wake`](crate::App::wake) is called soon after. Several uses before that count as one.
#[derive(Clone)]
pub struct Waker(pub(crate) std::sync::Arc<platform::Wake>);

impl Waker {
    /// Wakes the program. Does nothing when it has ended.
    pub fn wake(&self) {
        self.0.wake();
    }
}

impl fmt::Debug for Waker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Waker")
    }
}

/// What each platform implements. The documentation is with the methods of [`Shell`].
pub(crate) trait Backend {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error>;
    fn close_window(&mut self, window: WindowId);
    fn windows(&self) -> Vec<WindowId>;
    fn metrics(&self, window: WindowId) -> Option<Metrics>;
    fn state(&self, window: WindowId) -> WindowState;
    fn set_title(&mut self, window: WindowId, title: &str);
    fn set_size(&mut self, window: WindowId, size: Size);
    fn set_limits(&mut self, window: WindowId, min: Option<Size>, max: Option<Size>);
    fn set_maximized(&mut self, window: WindowId, on: bool);
    fn set_fullscreen(&mut self, window: WindowId, on: bool);
    fn minimize(&mut self, window: WindowId);
    fn focus(&mut self, window: WindowId);
    fn start_move(&mut self, window: WindowId);
    fn start_resize(&mut self, window: WindowId, edge: Edge);
    fn request_frame(&mut self, window: WindowId);
    fn raw_window(&self, window: WindowId) -> Option<RawWindow>;
    /// Whether windows are those of Wayland. Where there may be both, others are those of X11.
    #[cfg(feature = "gpu")]
    fn is_wayland(&self) -> bool {
        false
    }
    fn set_presentation(&mut self, window: WindowId, presentation: Presentation) {
        // Android decides this when the window opens.
        let _ = (window, presentation);
    }
    fn wake_at(&mut self, time: Option<f64>);
    fn waker(&self) -> Waker;
    fn quit(&mut self);
    fn set_cursor(&mut self, window: WindowId, cursor: Cursor);
    fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>);
    fn read_clipboard(&mut self, request: RequestId);
    fn write_clipboard(&mut self, text: &str);
    /// Only X11 and Wayland have this and the next one.
    fn read_primary(&mut self, request: RequestId) {
        #[cfg(any(windows, target_vendor = "apple", target_os = "android"))]
        reactor::queue(Item::Notice(Notice::Clipboard(request, None)));
        let _ = request;
    }
    fn write_primary(&mut self, _text: &str) {}
    fn open_url(&mut self, url: &str) -> bool;
    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog);
    /// For what isn't a method here: `platform` has functions for notifications and the session, so that programs that never call them don't have
    /// their code.
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    fn common(&mut self) -> &mut platform::Common;
    fn appearance(&self) -> Appearance;
    #[cfg(feature = "accessibility")]
    fn accessibility_active(&self, window: WindowId) -> bool;
    #[cfg(feature = "accessibility")]
    fn update_accessibility(&mut self, window: WindowId, update: accesskit::TreeUpdate);
}

/// The system, as given to every method of an [`App`](crate::App). Requests for windows that are closed do nothing.
pub struct Shell {
    pub(crate) backend: Box<platform::Native>,
    requests: u32,
}

impl Shell {
    pub(crate) fn new(backend: Box<platform::Native>) -> Self {
        Self {
            backend,
            requests: 0,
        }
    }

    fn request(&mut self) -> RequestId {
        self.requests = self.requests.wrapping_add(1);
        RequestId(self.requests)
    }

    /// Opens a window. It appears with its first frame.
    ///
    /// # Errors
    /// When the system refuses. On phones there is one window, so opening a second fails.
    pub fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        self.backend.open_window(options)
    }

    /// Closes a window.
    pub fn close_window(&mut self, window: WindowId) {
        self.backend.close_window(window);
    }

    /// The open windows, oldest first.
    pub fn windows(&self) -> Vec<WindowId> {
        self.backend.windows()
    }

    /// Size and scale of a window. Zero when it is closed.
    pub fn metrics(&self, window: WindowId) -> Metrics {
        self.backend.metrics(window).unwrap_or_default()
    }

    /// How a window is shown.
    pub fn window_state(&self, window: WindowId) -> WindowState {
        self.backend.state(window)
    }

    /// Changes the title.
    pub fn set_title(&mut self, window: WindowId, title: &str) {
        self.backend.set_title(window, title);
    }

    /// Asks for another size of the content. The answer is [`Event::Resized`](crate::Event::Resized).
    pub fn set_size(&mut self, window: WindowId, size: Size) {
        self.backend.set_size(window, size);
    }

    /// Changes the smallest and largest size.
    pub fn set_limits(&mut self, window: WindowId, min: Option<Size>, max: Option<Size>) {
        self.backend.set_limits(window, min, max);
    }

    /// Makes a window as large as the desktop allows, or restores it.
    pub fn set_maximized(&mut self, window: WindowId, on: bool) {
        self.backend.set_maximized(window, on);
    }

    /// Enters or leaves full screen.
    pub fn set_fullscreen(&mut self, window: WindowId, on: bool) {
        self.backend.set_fullscreen(window, on);
    }

    /// Minimizes a window.
    pub fn minimize(&mut self, window: WindowId) {
        self.backend.minimize(window);
    }

    /// Asks for the keyboard focus. The system may only draw attention to the window instead.
    pub fn focus_window(&mut self, window: WindowId) {
        self.backend.focus(window);
    }

    /// Lets the user move the window with the pointer that is held down: for title bars drawn by the program.
    pub fn start_move(&mut self, window: WindowId) {
        self.backend.start_move(window);
    }

    /// Lets the user resize the window with the pointer that is held down.
    pub fn start_resize(&mut self, window: WindowId, edge: Edge) {
        self.backend.start_resize(window, edge);
    }

    /// Asks for a call to [`App::frame`](crate::App::frame) when the display is ready for the next picture. Asking inside `frame` continues an
    /// animation. Hidden windows get theirs when they are visible again.
    pub fn request_frame(&mut self, window: WindowId) {
        self.backend.request_frame(window);
    }

    /// The window for a GPU renderer, or none while it has no surface.
    pub fn raw_window(&self, window: WindowId) -> Option<RawWindow> {
        self.backend.raw_window(window)
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn is_wayland(&self) -> bool {
        self.backend.is_wayland()
    }

    /// Changes how the window's pixels get onto the screen, beginning with the next frame, which this asks for. For programs that find out that
    /// their GPU library doesn't work here. The library must have let go of the window. Does nothing on Android; a transparent window without
    /// decorations on Windows doesn't become transparent again.
    pub fn set_presentation(&mut self, window: WindowId, presentation: Presentation) {
        self.backend.set_presentation(window, presentation);
    }

    /// Milliseconds on a clock that never goes back. Its zero is arbitrary.
    pub fn now(&self) -> f64 {
        platform::now()
    }

    /// Calls [`App::wake`](crate::App::wake) at this time, once. A new time replaces the old one, and none cancels it.
    pub fn wake_at(&mut self, time: Option<f64>) {
        self.backend.wake_at(time);
    }

    /// A handle for other threads.
    pub fn waker(&self) -> Waker {
        self.backend.waker()
    }

    /// Closes all windows and ends the program after this call. On iOS the process ends at once, which users take for a crash.
    pub fn quit(&mut self) {
        self.backend.quit();
    }

    /// Changes the pointer shape over a window.
    pub fn set_cursor(&mut self, window: WindowId, cursor: Cursor) {
        self.backend.set_cursor(window, cursor);
    }

    /// Says which text field has the focus. Repeat it when the caret, the text or the selection changed, and when the user touches the field, which
    /// brings back a keyboard that was put away. None when there is no field: then keys never go to an input method, and phones hide the keyboard.
    pub fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>) {
        self.backend.set_text_input(window, input);
    }

    /// Asks for the text on the clipboard. It arrives as [`Notice::Clipboard`](crate::Notice::Clipboard), because the program that owns it may take a
    /// while.
    pub fn read_clipboard(&mut self) -> RequestId {
        let request = self.request();
        self.backend.read_clipboard(request);
        request
    }

    /// Puts text on the clipboard.
    pub fn write_clipboard(&mut self, text: &str) {
        self.backend.write_clipboard(text);
    }

    /// Puts something on the clipboard in several forms at once, the best first. Each program takes the one that it can use, so text is usually one of
    /// them. What is large can be made when somebody wants it: see [`Offer::later`]. An empty list does nothing.
    ///
    /// ```
    /// use mosaic_shell::{Content, Form, Offer, Shell};
    ///
    /// fn copy(cx: &mut Shell, cells: Vec<String>, draw: fn(&[String]) -> Vec<u8>) {
    ///     cx.offer_clipboard(vec![
    ///         Content::Html(format!("<td>{}</td>", cells.join("</td><td>"))).into(),
    ///         Content::Text(cells.join("\t")).into(),
    ///         Offer::later(Form::Png, move || Some(Content::Png(draw(&cells)))),
    ///     ]);
    /// }
    /// ```
    ///
    /// On Android, forms other than text and HTML need an entry in the manifest of the program, which the README of this crate has.
    pub fn offer_clipboard(&mut self, mut offers: Vec<Offer>) {
        offers.retain(|offer| offer.form.is_usable());
        if !offers.is_empty() {
            platform::offer_clipboard(&mut *self.backend, offers);
        }
    }

    /// Asks in which forms something is on the clipboard. The answer is [`Notice::ClipboardForms`](crate::Notice::ClipboardForms). This doesn't read what
    /// is there, so phones show nothing to the user.
    pub fn clipboard_forms(&mut self) -> RequestId {
        let request = self.request();
        platform::clipboard_forms(&mut *self.backend, request);
        request
    }

    /// Asks for what is on the clipboard in this form. It arrives as [`Notice::ClipboardContent`](crate::Notice::ClipboardContent), at the latest when
    /// the patience with the other program ends. Phones tell the user that the program reads it, or ask first, so do this only when the user pastes.
    pub fn read_clipboard_as(&mut self, form: Form) -> RequestId {
        let request = self.request();
        platform::read_clipboard_as(&mut *self.backend, request, form);
        request
    }

    /// Asks for the text that was selected last, in this program or another one: what the middle button of the mouse pastes on Linux, for programs
    /// with [`Options::primary_selection`](crate::Options::primary_selection). It arrives as [`Notice::Clipboard`](crate::Notice::Clipboard).
    ///
    /// The text is none when nothing is selected, when the user has it turned off (GNOME, from 50 on unless somebody turns it on), in Wayland also when none of the program's windows has
    /// the keyboard, and always on other systems.
    pub fn read_primary_selection(&mut self) -> RequestId {
        let request = self.request();
        self.backend.read_primary(request);
        request
    }

    /// Lets the middle button of the mouse paste this text, on Linux, for programs with
    /// [`Options::primary_selection`](crate::Options::primary_selection). They call it when the user has selected something: once, when the button is
    /// released, or when a key has changed the selection. What is on the clipboard stays.
    ///
    /// An empty text does nothing: when nothing is selected any more, programs leave what was there.
    pub fn write_primary_selection(&mut self, text: &str) {
        if !text.is_empty() {
            self.backend.write_primary(text);
        }
    }

    /// Opens an address in the program the user prefers for it. Only `http`, `https`, `mailto`, `tel` and `sms` are allowed, because content may
    /// choose the address: see [`mosaic_abi::Address`]. False when it isn't or nothing can open it.
    pub fn open_url(&mut self, url: &str) -> bool {
        let Some(Address::Outside(url)) = Address::read(url) else {
            return false;
        };
        self.backend.open_url(&url.replace(' ', "%20"))
    }

    /// Lets the user choose files. The answer is [`Notice::Dialog`](crate::Notice::Dialog).
    pub fn open_dialog(&mut self, window: Option<WindowId>, dialog: Dialog) -> RequestId {
        let request = self.request();
        self.backend.open_dialog(window, request, dialog);
        request
    }

    /// Shows a message of the system, and returns its number. What happens to it arrives as [`Notice::Notification`](crate::Notice::Notification) with
    /// that number, as long as the program runs.
    ///
    /// The first one makes the system ask the user for the permission, where it wants one (macOS, iOS, Android from 13 on). It waits for the answer.
    pub fn show_notification(&mut self, notification: Notification) -> RequestId {
        let request = self.request();
        self.replace_notification(request, notification);
        request
    }

    /// Shows another message in the place of this one. If that is gone already, it comes back with the new content and the same number.
    pub fn replace_notification(&mut self, request: RequestId, notification: Notification) {
        platform::show_notification(&mut *self.backend, request, notification);
    }

    /// Takes a notification away. Nothing more comes for its number, except what had happened already.
    pub fn withdraw_notification(&mut self, request: RequestId) {
        platform::withdraw_notification(&mut *self.backend, request);
    }

    /// Has the system show a message at a time, also when the program has ended by then, and in the place of what was planned with this name before. The
    /// answer comes at once with the number that this returns: `Planned`, `Unplanned`, or `Refused`. A time that has passed is now.
    ///
    /// The name is the program's own, and the same in every run. Windows and macOS (for a program in a bundle), iOS and Android have something for it.
    /// On Android the manifest needs a receiver, or else it is `Unplanned`.
    pub fn plan_notification(
        &mut self,
        name: &str,
        at: std::time::SystemTime,
        notification: Notification,
    ) -> RequestId {
        let request = self.request();
        platform::plan_notification(&mut *self.backend, request, name, at, notification);
        request
    }

    /// Takes back what was planned with this name, in this run or an earlier one, and takes it away if it has been shown.
    pub fn withdraw_planned(&mut self, name: &str) {
        platform::withdraw_planned(&mut *self.backend, name);
    }

    /// From now on, tells the program with [`Notice::Place`](crate::Notice::Place) when the user clicks a notification with a place that isn't one of
    /// this run. Such a click starts the program where the system can do that: on phones, and for a program that is installed on Windows or macOS. To hear
    /// of the click that has started it, call this in [`App::start`](crate::App::start).
    ///
    /// On Windows, whoever installs the program writes into the registry how to start it. For a program with the id `org.example.tea`, that is in
    /// `HKEY_CURRENT_USER` or `HKEY_LOCAL_MACHINE`:
    ///
    /// - `Software\Classes\AppUserModelId\org.example.tea`, with the value `CustomActivator`, a GUID that belongs to the program, and `DisplayName`
    /// - `Software\Classes\CLSID\{the GUID}\LocalServer32`, with the path of the program, in quotation marks
    pub fn hear_places(&mut self) {
        platform::hear_places(&mut *self.backend);
    }

    /// From now on, tells the program with [`Notice::Sleep`](crate::Notice::Sleep) and [`Notice::Wake`](crate::Notice::Wake) before the computer sleeps
    /// and when it is awake again, and with [`Notice::Ending`](crate::Notice::Ending) before the user's session ends. The system waits a moment for the
    /// program then. Without this, nothing listens and nobody waits.
    ///
    /// It does nothing on phones, which say [`Notice::Suspended`](crate::Notice::Suspended).
    pub fn watch_session(&mut self) {
        platform::watch_session(&mut *self.backend);
    }

    /// Whether the system has one bar with the menus of the program that is in front.
    pub const HAS_MENU_BAR: bool = cfg!(target_os = "macos");

    /// Puts menus into the bar of the system in place of those from before, between the menu with the name of the program and the one for windows.
    /// [`Notice::Menu`](crate::Notice::Menu) tells what is chosen. It does nothing where there is no such bar. An iPad with a keyboard shows them too, so there a program calls it
    /// besides showing them itself.
    ///
    /// The window that they belong to hears their keys itself. While another one is in front, the bar takes them, as if somebody had chosen the item.
    pub fn set_menus(&mut self, menus: &[crate::MenuEntry], window: Option<WindowId>) {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        platform::set_menus(menus, window);
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        let _ = (menus, window);
    }

    /// Keeps the screen on, although nobody touches anything, or doesn't any more. [`Notice::NotAwake`](crate::Notice::NotAwake) tells when that isn't
    /// possible. It ends with the program at the latest.
    ///
    /// It holds whether a window can be seen or not, so let go of it with the last one that shows something.
    pub fn keep_awake(&mut self, on: bool) {
        platform::keep_awake(&mut *self.backend, on);
    }

    /// Asks the person whether the program may know where the device is, if nobody has asked yet and the system asks at all.
    /// [`Notice::LocationAllowed`](crate::Notice::LocationAllowed) is the answer. Only one question at a time.
    ///
    /// Without `exact`, a few kilometers are enough. `reason` says why the program wants it. Android shows it to somebody who has said no before; Apple's
    /// systems take theirs from the bundle, and others have no place for it.
    pub fn ask_location(&mut self, exact: bool, reason: &str) {
        platform::ask_location(&mut *self.backend, exact, reason);
    }

    /// Lets the device measure where it is, exactly or not, or doesn't any more. [`Notice::Location`](crate::Notice::Location) tells what it finds.
    ///
    /// It needs a yes after [`ask_location`](Self::ask_location), and costs a phone much of its battery, so end it when nobody can see the program.
    pub fn locate(&mut self, exact: Option<bool>) {
        platform::locate(&mut *self.backend, exact);
    }

    /// What the user prefers. [`Notice::Appearance`](crate::Notice::Appearance) tells when it changes.
    pub fn appearance(&self) -> Appearance {
        self.backend.appearance()
    }

    /// Whether an assistive program is reading this window.
    #[cfg(feature = "accessibility")]
    pub fn accessibility_active(&self, window: WindowId) -> bool {
        self.backend.accessibility_active(window)
    }

    /// Tells assistive programs what changed. `build` is only called when one is there.
    #[cfg(feature = "accessibility")]
    pub fn update_accessibility(
        &mut self,
        window: WindowId,
        build: impl FnOnce() -> accesskit::TreeUpdate,
    ) {
        if self.backend.accessibility_active(window) {
            self.backend.update_accessibility(window, build());
        }
    }
}
