//! What a program can ask the system for.

use std::fmt;

use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::event::{Appearance, RequestId, WindowState};
use crate::geometry::{Metrics, Size};
use crate::options::{Cursor, Dialog, Edge, Presentation, TextInput, WindowId, WindowOptions};
use crate::platform;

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
    fn set_presentation(&mut self, window: WindowId, presentation: Presentation) {
        // Phones and Macs decide this when the window opens.
        let _ = (window, presentation);
    }
    fn wake_at(&mut self, time: Option<f64>);
    fn waker(&self) -> Waker;
    fn quit(&mut self);
    fn set_cursor(&mut self, window: WindowId, cursor: Cursor);
    fn set_text_input(&mut self, window: WindowId, input: Option<TextInput>);
    fn read_clipboard(&mut self, request: RequestId);
    fn write_clipboard(&mut self, text: &str);
    fn open_url(&mut self, url: &str) -> bool;
    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog);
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

    /// Changes how the window's pixels get onto the screen, beginning with the next frame, which this asks for. For programs that find out that
    /// their GPU library doesn't work here. The library must have let go of the window. Linux, BSD and Windows only; a transparent window without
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

    /// Opens an address in the program the user prefers for it. Only `http`, `https`, `mailto`, `tel` and `sms` are allowed, because content may
    /// choose the address. False when it isn't or nothing can open it.
    pub fn open_url(&mut self, url: &str) -> bool {
        is_harmless_url(url) && self.backend.open_url(url)
    }

    /// Lets the user choose files. The answer is [`Notice::Dialog`](crate::Notice::Dialog).
    pub fn open_dialog(&mut self, window: Option<WindowId>, dialog: Dialog) -> RequestId {
        let request = self.request();
        self.backend.open_dialog(window, request, dialog);
        request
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

fn is_harmless_url(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, rest)| {
        ["http", "https", "mailto", "tel", "sms"]
            .iter()
            .any(|s| scheme.eq_ignore_ascii_case(s))
            && !rest.is_empty()
    }) && !url.chars().any(|c| c.is_control() || c == ' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_addresses_are_opened() {
        assert!(is_harmless_url("https://example.org/a?b=c#d"));
        assert!(is_harmless_url("MAILTO:someone@example.org"));
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "/bin/sh",
            "https:",
            "",
            "http://a b",
            "http://a\n",
        ] {
            assert!(!is_harmless_url(bad), "{bad:?}");
        }
    }
}
